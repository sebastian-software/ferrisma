/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

//! Thin C-ABI DSP shims for 10/12-bit scalar loop restoration (`src/looprestoration_tmpl.c`).
//!
//! All scalar Wiener and SGR logic lives in `crate::looprestoration` under
//! `#![forbid(unsafe_code)]`.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use super::types::*;
use crate::looprestoration::{self, LrPixel, LrSurface, RowInput, SrcRow};
use crate::types::*;

struct RawLrSurface16 {
    p: *mut pixel,
    px_stride: isize,
    left: *const [pixel; 4],
    lpf: *const pixel,
    lpf_bottom: *const pixel,
    w: usize,
    edges: LrEdgeFlags,
    left_margin: usize,
    right_margin: usize,
}

impl RawLrSurface16 {
    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn new(
        p: *mut pixel,
        stride: isize,
        left: *const [pixel; 4],
        lpf: *const pixel,
        w: usize,
        edges: LrEdgeFlags,
        left_margin: usize,
        right_margin: usize,
    ) -> Self {
        let px_stride = pixel::px_stride(stride);
        // Use `wrapping_offset` because `lpf` may point 4 rows before the start
        // of `lr_lpf_line` when `sby == 0 && have_tt` (in which case `LR_HAVE_TOP`
        // is clear and only `lpf_bottom = lpf + 6 * px_stride` is dereferenced).
        let lpf_bottom = lpf.wrapping_offset(6 * px_stride);
        Self {
            p,
            px_stride,
            left,
            lpf,
            lpf_bottom,
            w,
            edges,
            left_margin,
            right_margin,
        }
    }

    /// Reads the 2 or 3 samples immediately left of `row_ptr`.
    ///
    /// # Safety
    /// Caller guarantees `left_margin` (2 or 3) readable samples precede `row_ptr`.
    #[inline]
    unsafe fn read_left3(row_ptr: *const pixel, left_margin: usize) -> [pixel; 3] {
        // SAFETY: caller guarantees `left_margin` (2 or 3) readable samples
        // immediately before `row_ptr` when `LR_HAVE_LEFT` is set.
        unsafe {
            if left_margin == 2 {
                [0, *row_ptr.offset(-2), *row_ptr.offset(-1)]
            } else {
                [
                    *row_ptr.offset(-3),
                    *row_ptr.offset(-2),
                    *row_ptr.offset(-1),
                ]
            }
        }
    }
}

impl LrSurface<pixel> for RawLrSurface16 {
    #[inline]
    fn read_src_row(&self, row: SrcRow) -> RowInput<'_, pixel> {
        let have_left = self.edges & LR_HAVE_LEFT != 0;
        let have_right = self.edges & LR_HAVE_RIGHT != 0;
        let len = self.w + if have_right { self.right_margin } else { 0 };

        // SAFETY: `read_src_row` is only invoked for rows guaranteed readable by
        // the loop-restoration DSP contract and `edges` (`LpfTop` only when
        // `LR_HAVE_TOP`, `LpfBottom` only when `LR_HAVE_BOTTOM`), and every
        // shared borrow ends before any `dst_row_mut` call.
        unsafe {
            match row {
                SrcRow::LpfTop(r) => {
                    let row_ptr = self.lpf.offset(r as isize * self.px_stride);
                    let pixels = core::slice::from_raw_parts(row_ptr, len);
                    let left3 = if have_left {
                        Self::read_left3(row_ptr, self.left_margin)
                    } else {
                        [pixels[0]; 3]
                    };
                    RowInput { left3, pixels }
                }
                SrcRow::Plane(y) => {
                    let row_ptr = self.p.offset(y as isize * self.px_stride);
                    let pixels = core::slice::from_raw_parts(row_ptr, len);
                    let left3 = if !have_left {
                        [pixels[0]; 3]
                    } else if !self.left.is_null() {
                        let l = *self.left.add(y);
                        [l[1], l[2], l[3]]
                    } else {
                        Self::read_left3(row_ptr, self.left_margin)
                    };
                    RowInput { left3, pixels }
                }
                SrcRow::LpfBottom(r) => {
                    let row_ptr = self.lpf_bottom.offset(r as isize * self.px_stride);
                    let pixels = core::slice::from_raw_parts(row_ptr, len);
                    let left3 = if have_left {
                        Self::read_left3(row_ptr, self.left_margin)
                    } else {
                        [pixels[0]; 3]
                    };
                    RowInput { left3, pixels }
                }
            }
        }
    }

    #[inline]
    fn dst_row_mut(&mut self, y: usize) -> &mut [pixel] {
        // SAFETY: `y < h` and row `y` is writable for `w` pixels; no `read_src_row`
        // borrow is live simultaneously.
        unsafe {
            core::slice::from_raw_parts_mut(self.p.offset(y as isize * self.px_stride), self.w)
        }
    }
}

unsafe extern "C" fn wiener_c(
    p: *mut pixel,
    stride: isize,
    left: *const [pixel; 4],
    lpf: *const pixel,
    w: i32,
    h: i32,
    params: *const LooprestorationParams,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    // SAFETY: `params` points to initialized Wiener filter coefficients.
    let filter = unsafe { (*params).filter };
    let mut surface = RawLrSurface16::new(p, stride, left, lpf, w as usize, edges, 3, 3);
    looprestoration::wiener(
        &mut surface,
        w as usize,
        h as usize,
        &filter,
        edges,
        bitdepth_max,
    );
}

unsafe extern "C" fn sgr_3x3_c(
    dst: *mut pixel,
    stride: isize,
    left: *const [pixel; 4],
    lpf: *const pixel,
    w: i32,
    h: i32,
    params: *const LooprestorationParams,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    // SAFETY: `params` points to initialized SGR parameters.
    let sgr = unsafe { (*params).sgr };
    let mut surface = RawLrSurface16::new(dst, stride, left, lpf, w as usize, edges, 2, 2);
    looprestoration::sgr_3x3(
        &mut surface,
        w as usize,
        h as usize,
        sgr.s1 as i32,
        i32::from(sgr.w1),
        edges,
        bitdepth_max,
    );
}

unsafe extern "C" fn sgr_5x5_c(
    dst: *mut pixel,
    stride: isize,
    left: *const [pixel; 4],
    lpf: *const pixel,
    w: i32,
    h: i32,
    params: *const LooprestorationParams,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    // SAFETY: `params` points to initialized SGR parameters.
    let sgr = unsafe { (*params).sgr };
    let mut surface = RawLrSurface16::new(dst, stride, left, lpf, w as usize, edges, 3, 3);
    looprestoration::sgr_5x5(
        &mut surface,
        w as usize,
        h as usize,
        sgr.s0 as i32,
        i32::from(sgr.w0),
        edges,
        bitdepth_max,
    );
}

unsafe extern "C" fn sgr_mix_c(
    dst: *mut pixel,
    stride: isize,
    left: *const [pixel; 4],
    lpf: *const pixel,
    w: i32,
    h: i32,
    params: *const LooprestorationParams,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    // SAFETY: `params` points to initialized SGR parameters.
    let sgr = unsafe { (*params).sgr };
    let mut surface = RawLrSurface16::new(dst, stride, left, lpf, w as usize, edges, 3, 3);
    looprestoration::sgr_mix(
        &mut surface,
        w as usize,
        h as usize,
        sgr.s0 as i32,
        sgr.s1 as i32,
        i32::from(sgr.w0),
        i32::from(sgr.w1),
        edges,
        bitdepth_max,
    );
}

/// Initializes the 10/12-bit loop-restoration DSP table (scalar defaults plus target SIMD overrides).
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dLoopRestorationDSPContext`.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_loop_restoration_dsp_init_16bpc(
    c: *mut Dav1dLoopRestorationDSPContext,
    bpc: i32,
) {
    // SAFETY: caller provides a valid, exclusively accessible `Dav1dLoopRestorationDSPContext`.
    let dst = unsafe { &mut *c };
    dst.wiener[1] = Some(wiener_c);
    dst.wiener[0] = dst.wiener[1];
    dst.sgr[0] = Some(sgr_5x5_c);
    dst.sgr[1] = Some(sgr_3x3_c);
    dst.sgr[2] = Some(sgr_mix_c);
    #[cfg(target_arch = "aarch64")]
    // SAFETY: `c` is valid and exclusively accessible for DSP table initialization.
    unsafe {
        crate::simd::arm::looprestoration::loop_restoration_dsp_init_arm_16bpc(c, bpc);
        // dav1d-dispatch
    }
}
