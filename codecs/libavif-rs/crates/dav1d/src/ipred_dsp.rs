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

//! Thin C-ABI DSP function-pointer adapters for [`crate::ipred`].
//!
//! Keeps all `unsafe` pointer-to-slice boundary logic isolated here so
//! [`crate::ipred`] stays under `#![forbid(unsafe_code)]`, while preserving
//! the `Dav1dIntraPredDSPContext` table layout for SIMD dispatch and
//! `port-test-bridges` checkasm.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::mem::MaybeUninit;

use crate::b16::types::Dav1dIntraPredDSPContext as Dav1dIntraPredDSPContext16;
use crate::b8::types::Dav1dIntraPredDSPContext as Dav1dIntraPredDSPContext8;
use crate::ipred::{self, DstRows, Pixel, SrcRows};
use crate::types::{
    DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I422, DAV1D_PIXEL_LAYOUT_I444, DC_128_PRED,
    DC_PRED, FILTER_PRED, HOR_PRED, LEFT_DC_PRED, PAETH_PRED, SMOOTH_H_PRED, SMOOTH_PRED,
    SMOOTH_V_PRED, TOP_DC_PRED, VERT_PRED, Z1_PRED, Z2_PRED, Z3_PRED,
};

const M_DC: usize = DC_PRED as usize;
const M_VERT: usize = VERT_PRED as usize;
const M_HOR: usize = HOR_PRED as usize;
const M_LEFT_DC: usize = LEFT_DC_PRED as usize;
const M_TOP_DC: usize = TOP_DC_PRED as usize;
const M_DC_128: usize = DC_128_PRED as usize;
const M_Z1: usize = Z1_PRED as usize;
const M_Z2: usize = Z2_PRED as usize;
const M_Z3: usize = Z3_PRED as usize;
const M_SMOOTH: usize = SMOOTH_PRED as usize;
const M_SMOOTH_V: usize = SMOOTH_V_PRED as usize;
const M_SMOOTH_H: usize = SMOOTH_H_PRED as usize;
const M_PAETH: usize = PAETH_PRED as usize;
const M_FILTER: usize = FILTER_PRED as usize;

trait DspPixel: Pixel {
    fn px_stride(byte_stride: isize) -> isize;
}

impl DspPixel for u8 {
    #[inline(always)]
    fn px_stride(byte_stride: isize) -> isize {
        byte_stride
    }
}

impl DspPixel for u16 {
    #[inline(always)]
    fn px_stride(byte_stride: isize) -> isize {
        assert!(byte_stride & 1 == 0, "odd stride of a 16-bit plane");
        byte_stride >> 1
    }
}

struct RawDstRows<P> {
    base: *mut P,
    px_stride: isize,
    width: usize,
    height: usize,
}

impl<P> DstRows<P> for RawDstRows<P> {
    #[inline(always)]
    fn row_mut(&mut self, y: usize) -> &mut [MaybeUninit<P>] {
        assert!(y < self.height);
        // SAFETY: Caller guarantees `base` points to `height` writable rows of
        // `width` (possibly uninitialized) samples separated by `px_stride`
        // (which may be negative), disjoint from any input buffer. `y` is
        // widened to `isize` before multiplying by `px_stride`.
        unsafe {
            let row = self.base.offset(y as isize * self.px_stride);
            core::slice::from_raw_parts_mut(row.cast::<MaybeUninit<P>>(), self.width)
        }
    }
}

struct RawSrcRows<P> {
    base: *const P,
    px_stride: isize,
    width: usize,
    height: usize,
}

impl<P> SrcRows<P> for RawSrcRows<P> {
    #[inline(always)]
    fn row(&self, y: usize) -> &[P] {
        assert!(y < self.height);
        // SAFETY: Caller guarantees `base` points to `height` initialized rows
        // of `width` samples separated by `px_stride` (which may be negative).
        // `y` is widened to `isize` before multiplying by `px_stride`.
        unsafe {
            let row = self.base.offset(y as isize * self.px_stride);
            core::slice::from_raw_parts(row, self.width)
        }
    }
}

/// Shared adapter for all 14 `intra_pred` modes across 8-bit and 16-bit.
///
/// # Safety
/// - `dst` must be writable for `height` rows of `width` pixels with byte
///   stride `stride` (which may be negative and must be even for `u16`).
/// - `topleft` must be readable and initialized for the exact neighbor range
///   required by `MODE` (matching `intra_neighbors::prepare`), and disjoint
///   from `dst`.
#[inline(always)]
unsafe fn dispatch_intra_pred<P: DspPixel, const MODE: usize>(
    dst: *mut P,
    stride: isize,
    topleft: *const P,
    width: i32,
    height: i32,
    angle: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let w = width as usize;
    let h = height as usize;
    let mut dst_rows = RawDstRows {
        base: dst,
        px_stride: P::px_stride(stride),
        width: w,
        height: h,
    };

    // SAFETY: Each arm borrows strictly the initialized neighbor range written
    // by `intra_neighbors::prepare` for `MODE`, never touching unwritten slots
    // such as `topleft[0]` in DC/SMOOTH modes.
    unsafe {
        match MODE {
            M_DC => {
                let left = core::slice::from_raw_parts(topleft.sub(h), h);
                let top = core::slice::from_raw_parts(topleft.add(1), w);
                ipred::ipred_dc(&mut dst_rows, left, top, w, h, bitdepth_max);
            }
            M_DC_128 => {
                ipred::ipred_dc_128(&mut dst_rows, w, h, bitdepth_max);
            }
            M_TOP_DC => {
                let top = core::slice::from_raw_parts(topleft.add(1), w);
                ipred::ipred_dc_top(&mut dst_rows, top, w, h, bitdepth_max);
            }
            M_LEFT_DC => {
                let left = core::slice::from_raw_parts(topleft.sub(h), h);
                ipred::ipred_dc_left(&mut dst_rows, left, w, h, bitdepth_max);
            }
            M_VERT => {
                let top = core::slice::from_raw_parts(topleft.add(1), w);
                ipred::ipred_v(&mut dst_rows, top, w, h);
            }
            M_HOR => {
                let left = core::slice::from_raw_parts(topleft.sub(h), h);
                ipred::ipred_h(&mut dst_rows, left, w, h);
            }
            M_PAETH => {
                let edge = core::slice::from_raw_parts(topleft.sub(h), h + 1 + w);
                ipred::ipred_paeth(&mut dst_rows, edge, w, h);
            }
            M_SMOOTH => {
                let left = core::slice::from_raw_parts(topleft.sub(h), h);
                let top = core::slice::from_raw_parts(topleft.add(1), w);
                ipred::ipred_smooth(&mut dst_rows, left, top, w, h);
            }
            M_SMOOTH_V => {
                let left = core::slice::from_raw_parts(topleft.sub(h), h);
                let top = core::slice::from_raw_parts(topleft.add(1), w);
                ipred::ipred_smooth_v(&mut dst_rows, left, top, w, h);
            }
            M_SMOOTH_H => {
                let left = core::slice::from_raw_parts(topleft.sub(h), h);
                let top = core::slice::from_raw_parts(topleft.add(1), w);
                ipred::ipred_smooth_h(&mut dst_rows, left, top, w, h);
            }
            M_Z1 => {
                let edge = core::slice::from_raw_parts(topleft, 1 + w + w.min(h));
                ipred::ipred_z1(&mut dst_rows, edge, w, h, angle, bitdepth_max);
            }
            M_Z2 => {
                let edge = core::slice::from_raw_parts(topleft.sub(h), h + 1 + w);
                ipred::ipred_z2(
                    &mut dst_rows,
                    edge,
                    w,
                    h,
                    angle,
                    max_width,
                    max_height,
                    bitdepth_max,
                );
            }
            M_Z3 => {
                let n = h + w.min(h);
                let edge = core::slice::from_raw_parts(topleft.sub(n), n + 1);
                ipred::ipred_z3(&mut dst_rows, edge, w, h, angle, bitdepth_max);
            }
            M_FILTER => {
                let edge = core::slice::from_raw_parts(topleft.sub(h), h + 1 + w);
                ipred::ipred_filter(&mut dst_rows, edge, w, h, angle, bitdepth_max);
            }
            _ => unreachable!(),
        }
    }
}

/// Shared adapter for all 4 `cfl_pred` modes across 8-bit and 16-bit.
///
/// # Safety
/// - `dst`, `topleft`, and `ac` must be valid, disjoint, and sized for `width x height`
///   with byte stride `stride` (even for `u16`).
#[inline(always)]
unsafe fn dispatch_cfl_pred<P: DspPixel, const MODE: usize>(
    dst: *mut P,
    stride: isize,
    topleft: *const P,
    width: i32,
    height: i32,
    ac: *const i16,
    alpha: i32,
    bitdepth_max: i32,
) {
    let w = width as usize;
    let h = height as usize;
    let mut dst_rows = RawDstRows {
        base: dst,
        px_stride: P::px_stride(stride),
        width: w,
        height: h,
    };
    // SAFETY: Caller guarantees `ac` holds `w * h` initialized `i16` values
    // and `topleft` holds the initialized neighbors for `MODE`.
    unsafe {
        let ac_slice = core::slice::from_raw_parts(ac, w * h);
        match MODE {
            M_DC => {
                let left = core::slice::from_raw_parts(topleft.sub(h), h);
                let top = core::slice::from_raw_parts(topleft.add(1), w);
                ipred::ipred_cfl(
                    &mut dst_rows,
                    left,
                    top,
                    w,
                    h,
                    ac_slice,
                    alpha,
                    bitdepth_max,
                );
            }
            M_DC_128 => {
                ipred::ipred_cfl_128(&mut dst_rows, w, h, ac_slice, alpha, bitdepth_max);
            }
            M_TOP_DC => {
                let top = core::slice::from_raw_parts(topleft.add(1), w);
                ipred::ipred_cfl_top(&mut dst_rows, top, w, h, ac_slice, alpha, bitdepth_max);
            }
            M_LEFT_DC => {
                let left = core::slice::from_raw_parts(topleft.sub(h), h);
                ipred::ipred_cfl_left(&mut dst_rows, left, w, h, ac_slice, alpha, bitdepth_max);
            }
            _ => unreachable!(),
        }
    }
}

/// C-ABI `angular_ipred_fn` entry point for 8-bit DSP slots.
///
/// # Safety
/// Caller upholds the `angular_ipred_fn` DSP contract.
unsafe extern "C" fn intra_pred_8bpc_c<const MODE: usize>(
    dst: *mut u8,
    stride: isize,
    topleft: *const u8,
    width: i32,
    height: i32,
    angle: i32,
    max_width: i32,
    max_height: i32,
) {
    // SAFETY: Caller upholds the `angular_ipred_fn` DSP contract.
    unsafe {
        dispatch_intra_pred::<u8, MODE>(
            dst, stride, topleft, width, height, angle, max_width, max_height, 255,
        );
    }
}

/// C-ABI `angular_ipred_fn` entry point for 10/12-bit DSP slots.
unsafe extern "C" fn intra_pred_16bpc_c<const MODE: usize>(
    dst: *mut u16,
    stride: isize,
    topleft: *const u16,
    width: i32,
    height: i32,
    angle: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    // SAFETY: Caller upholds the 16-bit `angular_ipred_fn` DSP contract.
    unsafe {
        dispatch_intra_pred::<u16, MODE>(
            dst,
            stride,
            topleft,
            width,
            height,
            angle,
            max_width,
            max_height,
            bitdepth_max,
        );
    }
}

/// C-ABI `cfl_pred_fn` entry point for 8-bit DSP slots.
unsafe extern "C" fn cfl_pred_8bpc_c<const MODE: usize>(
    dst: *mut u8,
    stride: isize,
    topleft: *const u8,
    width: i32,
    height: i32,
    ac: *const i16,
    alpha: i32,
) {
    // SAFETY: Caller upholds the `cfl_pred_fn` DSP contract.
    unsafe {
        dispatch_cfl_pred::<u8, MODE>(dst, stride, topleft, width, height, ac, alpha, 255);
    }
}

/// C-ABI `cfl_pred_fn` entry point for 10/12-bit DSP slots.
unsafe extern "C" fn cfl_pred_16bpc_c<const MODE: usize>(
    dst: *mut u16,
    stride: isize,
    topleft: *const u16,
    width: i32,
    height: i32,
    ac: *const i16,
    alpha: i32,
    bitdepth_max: i32,
) {
    // SAFETY: Caller upholds the 16-bit `cfl_pred_fn` DSP contract.
    unsafe {
        dispatch_cfl_pred::<u16, MODE>(
            dst,
            stride,
            topleft,
            width,
            height,
            ac,
            alpha,
            bitdepth_max,
        );
    }
}

/// C-ABI `cfl_ac_fn` entry point shared by 8-bit and 10/12-bit DSP slots.
unsafe extern "C" fn cfl_ac_c<P: DspPixel, const SS_HOR: bool, const SS_VER: bool>(
    ac: *mut i16,
    ypx: *const P,
    stride: isize,
    w_pad: i32,
    h_pad: i32,
    cw: i32,
    ch: i32,
) {
    let w = cw as usize;
    let h = ch as usize;
    assert!(w_pad >= 0 && (w_pad * 4) < cw);
    assert!(h_pad >= 0 && (h_pad * 4) < ch);
    let valid_w = w - 4 * w_pad as usize;
    let valid_h = h - 4 * h_pad as usize;
    let src_rows = RawSrcRows {
        base: ypx,
        px_stride: P::px_stride(stride),
        width: valid_w << usize::from(SS_HOR),
        height: valid_h << usize::from(SS_VER),
    };
    // SAFETY: Caller guarantees `ac` has `w * h` writable (possibly
    // uninitialized) `i16` slots disjoint from `ypx`, and `ypx` has
    // `(valid_h << SS_VER)` rows of `(valid_w << SS_HOR)` initialized pixels.
    let ac_slice = unsafe { core::slice::from_raw_parts_mut(ac.cast::<MaybeUninit<i16>>(), w * h) };
    ipred::cfl_ac(ac_slice, &src_rows, w_pad, h_pad, w, h, SS_HOR, SS_VER);
}

/// C-ABI `pal_pred_fn` entry point shared by 8-bit and 10/12-bit DSP slots.
unsafe extern "C" fn pal_pred_c<P: DspPixel>(
    dst: *mut P,
    stride: isize,
    pal: *const P,
    idx: *const u8,
    w: i32,
    h: i32,
) {
    let w = w as usize;
    let h = h as usize;
    let mut dst_rows = RawDstRows {
        base: dst,
        px_stride: P::px_stride(stride),
        width: w,
        height: h,
    };
    // SAFETY: Caller guarantees `pal` points to 8 initialized palette entries,
    // `idx` holds `(w / 2) * h` packed index bytes, and `dst` is writable for
    // `h` rows of `w` pixels disjoint from `pal` and `idx`.
    let (pal_arr, idx_slice) = unsafe {
        (
            &*pal.cast::<[P; 8]>(),
            core::slice::from_raw_parts(idx, (w / 2) * h),
        )
    };
    ipred::pal_pred(&mut dst_rows, pal_arr, idx_slice, w, h);
}

/// Initializes the 8-bit intra prediction DSP table with safe scalar kernels
/// and architecture-specific SIMD overrides.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dIntraPredDSPContext`.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_intra_pred_dsp_init_8bpc(c: *mut Dav1dIntraPredDSPContext8) {
    // SAFETY: Caller guarantees `c` is valid for exclusive writes.
    let ctx = unsafe { &mut *c };
    ctx.intra_pred[M_DC] = Some(intra_pred_8bpc_c::<M_DC>);
    ctx.intra_pred[M_DC_128] = Some(intra_pred_8bpc_c::<M_DC_128>);
    ctx.intra_pred[M_TOP_DC] = Some(intra_pred_8bpc_c::<M_TOP_DC>);
    ctx.intra_pred[M_LEFT_DC] = Some(intra_pred_8bpc_c::<M_LEFT_DC>);
    ctx.intra_pred[M_HOR] = Some(intra_pred_8bpc_c::<M_HOR>);
    ctx.intra_pred[M_VERT] = Some(intra_pred_8bpc_c::<M_VERT>);
    ctx.intra_pred[M_PAETH] = Some(intra_pred_8bpc_c::<M_PAETH>);
    ctx.intra_pred[M_SMOOTH] = Some(intra_pred_8bpc_c::<M_SMOOTH>);
    ctx.intra_pred[M_SMOOTH_V] = Some(intra_pred_8bpc_c::<M_SMOOTH_V>);
    ctx.intra_pred[M_SMOOTH_H] = Some(intra_pred_8bpc_c::<M_SMOOTH_H>);
    ctx.intra_pred[M_Z1] = Some(intra_pred_8bpc_c::<M_Z1>);
    ctx.intra_pred[M_Z2] = Some(intra_pred_8bpc_c::<M_Z2>);
    ctx.intra_pred[M_Z3] = Some(intra_pred_8bpc_c::<M_Z3>);
    ctx.intra_pred[M_FILTER] = Some(intra_pred_8bpc_c::<M_FILTER>);

    ctx.cfl_ac[(DAV1D_PIXEL_LAYOUT_I420 as usize) - 1] = Some(cfl_ac_c::<u8, true, true>);
    ctx.cfl_ac[(DAV1D_PIXEL_LAYOUT_I422 as usize) - 1] = Some(cfl_ac_c::<u8, true, false>);
    ctx.cfl_ac[(DAV1D_PIXEL_LAYOUT_I444 as usize) - 1] = Some(cfl_ac_c::<u8, false, false>);

    ctx.cfl_pred[M_DC] = Some(cfl_pred_8bpc_c::<M_DC>);
    ctx.cfl_pred[M_DC_128] = Some(cfl_pred_8bpc_c::<M_DC_128>);
    ctx.cfl_pred[M_TOP_DC] = Some(cfl_pred_8bpc_c::<M_TOP_DC>);
    ctx.cfl_pred[M_LEFT_DC] = Some(cfl_pred_8bpc_c::<M_LEFT_DC>);

    ctx.pal_pred = Some(pal_pred_c::<u8>);

    #[cfg(target_arch = "aarch64")]
    // SAFETY: `c` is exclusively owned for the duration of init.
    unsafe {
        crate::simd::arm::ipred::intra_pred_dsp_init_arm_8bpc(c); // dav1d-dispatch
    }
    #[cfg(target_arch = "x86_64")]
    // SAFETY: `c` is exclusively owned for the duration of init.
    unsafe {
        crate::simd::x86::ipred::intra_pred_dsp_init_x86_8bpc(c); // dav1d-dispatch
    }
}

/// Initializes the 10/12-bit intra prediction DSP table with safe scalar
/// kernels and architecture-specific SIMD overrides.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dIntraPredDSPContext`.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_intra_pred_dsp_init_16bpc(c: *mut Dav1dIntraPredDSPContext16) {
    // SAFETY: Caller guarantees `c` is valid for exclusive writes.
    let ctx = unsafe { &mut *c };
    ctx.intra_pred[M_DC] = Some(intra_pred_16bpc_c::<M_DC>);
    ctx.intra_pred[M_DC_128] = Some(intra_pred_16bpc_c::<M_DC_128>);
    ctx.intra_pred[M_TOP_DC] = Some(intra_pred_16bpc_c::<M_TOP_DC>);
    ctx.intra_pred[M_LEFT_DC] = Some(intra_pred_16bpc_c::<M_LEFT_DC>);
    ctx.intra_pred[M_HOR] = Some(intra_pred_16bpc_c::<M_HOR>);
    ctx.intra_pred[M_VERT] = Some(intra_pred_16bpc_c::<M_VERT>);
    ctx.intra_pred[M_PAETH] = Some(intra_pred_16bpc_c::<M_PAETH>);
    ctx.intra_pred[M_SMOOTH] = Some(intra_pred_16bpc_c::<M_SMOOTH>);
    ctx.intra_pred[M_SMOOTH_V] = Some(intra_pred_16bpc_c::<M_SMOOTH_V>);
    ctx.intra_pred[M_SMOOTH_H] = Some(intra_pred_16bpc_c::<M_SMOOTH_H>);
    ctx.intra_pred[M_Z1] = Some(intra_pred_16bpc_c::<M_Z1>);
    ctx.intra_pred[M_Z2] = Some(intra_pred_16bpc_c::<M_Z2>);
    ctx.intra_pred[M_Z3] = Some(intra_pred_16bpc_c::<M_Z3>);
    ctx.intra_pred[M_FILTER] = Some(intra_pred_16bpc_c::<M_FILTER>);

    ctx.cfl_ac[(DAV1D_PIXEL_LAYOUT_I420 as usize) - 1] = Some(cfl_ac_c::<u16, true, true>);
    ctx.cfl_ac[(DAV1D_PIXEL_LAYOUT_I422 as usize) - 1] = Some(cfl_ac_c::<u16, true, false>);
    ctx.cfl_ac[(DAV1D_PIXEL_LAYOUT_I444 as usize) - 1] = Some(cfl_ac_c::<u16, false, false>);

    ctx.cfl_pred[M_DC] = Some(cfl_pred_16bpc_c::<M_DC>);
    ctx.cfl_pred[M_DC_128] = Some(cfl_pred_16bpc_c::<M_DC_128>);
    ctx.cfl_pred[M_TOP_DC] = Some(cfl_pred_16bpc_c::<M_TOP_DC>);
    ctx.cfl_pred[M_LEFT_DC] = Some(cfl_pred_16bpc_c::<M_LEFT_DC>);

    ctx.pal_pred = Some(pal_pred_c::<u16>);

    #[cfg(target_arch = "aarch64")]
    // SAFETY: `c` is exclusively owned for the duration of init.
    unsafe {
        crate::simd::arm::ipred::intra_pred_dsp_init_arm_16bpc(c); // dav1d-dispatch
    }
    #[cfg(target_arch = "x86_64")]
    // SAFETY: `c` is exclusively owned for the duration of init.
    unsafe {
        crate::simd::x86::ipred::intra_pred_dsp_init_x86_16bpc(c); // dav1d-dispatch
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_stride_matches_positive_stride_for_all_modes() {
        let mut edge = [0u8; 257];
        for (i, slot) in edge.iter_mut().enumerate() {
            *slot = ((i * 37 + 13) & 0xff) as u8;
        }
        // SAFETY: index 128 lies inside `edge[257]` with 128 samples on each side.
        let topleft = unsafe { edge.as_ptr().add(128) };
        let w = 8i32;
        let h = 8i32;
        let stride = 16isize;

        // SAFETY: `Dav1dIntraPredDSPContext8` is a POD table of `Option<fn>` slots.
        let mut c: Dav1dIntraPredDSPContext8 = unsafe { core::mem::zeroed() };
        {
            let _guard = crate::simd::cpu::CPU_MASK_TEST_LOCK
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            crate::common::cpu::dav1d_init_cpu();
            crate::common::cpu::dav1d_set_cpu_flags_mask(0);
            // SAFETY: `c` is valid and exclusively owned.
            unsafe { dav1d_intra_pred_dsp_init_8bpc(&mut c) };
            crate::common::cpu::dav1d_set_cpu_flags_mask(!0);
        }

        for mode in 0..14usize {
            let angle = match mode {
                M_Z1 => 45 | 0x400,
                M_Z2 => 135 | 0x400,
                M_Z3 => 225 | 0x400,
                M_FILTER => 3,
                _ => 0,
            };
            let mut pos = vec![MaybeUninit::<u8>::uninit(); (h as usize) * (stride as usize)];
            let mut neg = vec![MaybeUninit::<u8>::uninit(); (h as usize) * (stride as usize)];
            let f = c.intra_pred[mode].unwrap();
            // SAFETY: `pos` and `neg` hold `h` rows of `stride` bytes, and `topleft` has 128 samples on each side.
            unsafe {
                f(
                    pos.as_mut_ptr().cast::<u8>(),
                    stride,
                    topleft,
                    w,
                    h,
                    angle,
                    w,
                    h,
                );
                let neg_base = neg
                    .as_mut_ptr()
                    .add(((h as usize) - 1) * (stride as usize))
                    .cast::<u8>();
                f(neg_base, -stride, topleft, w, h, angle, w, h);
            }
            for y in 0..h as usize {
                for x in 0..w as usize {
                    // SAFETY: `f` initialized every `(x, y)` in `0..w x 0..h`.
                    let (p, n) = unsafe {
                        (
                            pos[y * stride as usize + x].assume_init(),
                            neg[(h as usize - 1 - y) * stride as usize + x].assume_init(),
                        )
                    };
                    assert_eq!(p, n, "mode {mode} ({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn negative_stride_cfl_and_pal_match_positive_stride() {
        let mut luma = [0u16; 32 * 32];
        for (i, slot) in luma.iter_mut().enumerate() {
            *slot = ((i * 53 + 7) & 0x3ff) as u16;
        }
        let mut ac_pos = [MaybeUninit::<i16>::uninit(); 8 * 8];
        let mut ac_neg = [MaybeUninit::<i16>::uninit(); 8 * 8];
        let byte_stride = (32 * core::mem::size_of::<u16>()) as isize;
        // 4:2:0: cw=8, ch=8 reads 16x16 luma
        let mut luma_flip = [0u16; 32 * 32];
        for y in 0..16 {
            luma_flip[(15 - y) * 32..(15 - y) * 32 + 16]
                .copy_from_slice(&luma[y * 32..y * 32 + 16]);
        }
        // SAFETY: `luma` / `luma_flip` hold 16x16 readable samples and `ac_*` hold 64 writable `i16` slots.
        unsafe {
            cfl_ac_c::<u16, true, true>(
                ac_pos.as_mut_ptr().cast::<i16>(),
                luma.as_ptr(),
                byte_stride,
                0,
                0,
                8,
                8,
            );
            cfl_ac_c::<u16, true, true>(
                ac_neg.as_mut_ptr().cast::<i16>(),
                luma_flip.as_ptr().add(15 * 32),
                -byte_stride,
                0,
                0,
                8,
                8,
            );
        }
        // SAFETY: `cfl_ac_c` initialized all 64 `i16` entries of `ac_pos` and `ac_neg`.
        let ac_pos_init: Vec<i16> = ac_pos.iter().map(|v| unsafe { v.assume_init() }).collect();
        // SAFETY: as above for `ac_neg`.
        let ac_neg_init: Vec<i16> = ac_neg.iter().map(|v| unsafe { v.assume_init() }).collect();
        assert_eq!(ac_pos_init, ac_neg_init);

        // pal_pred negative stride
        let pal = [10u16, 200, 300, 400, 500, 600, 700, 1023];
        let idx = [0x10u8, 0x32, 0x54, 0x76, 0x01, 0x23, 0x45, 0x67];
        let mut p_pos = [MaybeUninit::<u16>::uninit(); 4 * 8];
        let mut p_neg = [MaybeUninit::<u16>::uninit(); 4 * 8];
        let p_stride = (8 * core::mem::size_of::<u16>()) as isize;
        // SAFETY: `p_pos` and `p_neg` hold 4 rows of 8 samples and `pal`/`idx` match a 4x4 block.
        unsafe {
            pal_pred_c::<u16>(
                p_pos.as_mut_ptr().cast::<u16>(),
                p_stride,
                pal.as_ptr(),
                idx.as_ptr(),
                4,
                4,
            );
            pal_pred_c::<u16>(
                p_neg.as_mut_ptr().add(3 * 8).cast::<u16>(),
                -p_stride,
                pal.as_ptr(),
                idx.as_ptr(),
                4,
                4,
            );
        }
        for y in 0..4 {
            for x in 0..4 {
                // SAFETY: `pal_pred_c` initialized every `(x, y)` in `0..4 x 0..4`.
                let (a, b) = unsafe {
                    (
                        p_pos[y * 8 + x].assume_init(),
                        p_neg[(3 - y) * 8 + x].assume_init(),
                    )
                };
                assert_eq!(a, b);
            }
        }
    }
}
