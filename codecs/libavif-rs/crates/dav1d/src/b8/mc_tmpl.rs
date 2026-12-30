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

//! Thin C-ABI motion compensation DSP adapters for 8-bit (`u8`) content.
//!
//! All scalar math lives in `#![forbid(unsafe_code)]` [`crate::mc`]; shared
//! pointer-to-slice conversion lives in [`crate::mc_dsp`].

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use super::types::*;
use crate::mc_dsp::{
    self, FILTER_REGULAR_REGULAR, FILTER_REGULAR_SHARP, FILTER_REGULAR_SMOOTH,
    FILTER_SHARP_REGULAR, FILTER_SHARP_SHARP, FILTER_SHARP_SMOOTH, FILTER_SMOOTH_REGULAR,
    FILTER_SMOOTH_SHARP, FILTER_SMOOTH_SMOOTH,
};
use crate::types::*;

const BITDEPTH_MAX_8BPC: i32 = 255;

/// 8-bit 8-tap motion compensation DSP entry point.
///
/// # Safety
/// Caller upholds `Dav1dMCDSPContext::mc` preconditions.
unsafe extern "C" fn put_8tap_c<const FILTER_TYPE: i32>(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::mc` preconditions.
    unsafe {
        mc_dsp::put_8tap(
            dst,
            dst_stride,
            src,
            src_stride,
            w,
            h,
            mx,
            my,
            FILTER_TYPE,
            BITDEPTH_MAX_8BPC,
        );
    }
}

unsafe extern "C" fn put_8tap_scaled_c<const FILTER_TYPE: i32>(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::mc_scaled` preconditions.
    unsafe {
        mc_dsp::put_8tap_scaled(
            dst,
            dst_stride,
            src,
            src_stride,
            w,
            h,
            mx,
            my,
            dx,
            dy,
            FILTER_TYPE,
            BITDEPTH_MAX_8BPC,
        );
    }
}

unsafe extern "C" fn prep_8tap_c<const FILTER_TYPE: i32>(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::mct` preconditions.
    unsafe {
        mc_dsp::prep_8tap(
            tmp,
            src,
            src_stride,
            w,
            h,
            mx,
            my,
            FILTER_TYPE,
            BITDEPTH_MAX_8BPC,
        );
    }
}

unsafe extern "C" fn prep_8tap_scaled_c<const FILTER_TYPE: i32>(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::mct_scaled` preconditions.
    unsafe {
        mc_dsp::prep_8tap_scaled(
            tmp,
            src,
            src_stride,
            w,
            h,
            mx,
            my,
            dx,
            dy,
            FILTER_TYPE,
            BITDEPTH_MAX_8BPC,
        );
    }
}

unsafe extern "C" fn put_bilin_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::mc` preconditions.
    unsafe {
        mc_dsp::put_bilin(
            dst,
            dst_stride,
            src,
            src_stride,
            w,
            h,
            mx,
            my,
            BITDEPTH_MAX_8BPC,
        );
    }
}

unsafe extern "C" fn put_bilin_scaled_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::mc_scaled` preconditions.
    unsafe {
        mc_dsp::put_bilin_scaled(
            dst,
            dst_stride,
            src,
            src_stride,
            w,
            h,
            mx,
            my,
            dx,
            dy,
            BITDEPTH_MAX_8BPC,
        );
    }
}

unsafe extern "C" fn prep_bilin_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::mct` preconditions.
    unsafe {
        mc_dsp::prep_bilin(tmp, src, src_stride, w, h, mx, my, BITDEPTH_MAX_8BPC);
    }
}

unsafe extern "C" fn prep_bilin_scaled_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::mct_scaled` preconditions.
    unsafe {
        mc_dsp::prep_bilin_scaled(
            tmp,
            src,
            src_stride,
            w,
            h,
            mx,
            my,
            dx,
            dy,
            BITDEPTH_MAX_8BPC,
        );
    }
}

unsafe extern "C" fn avg_c(
    dst: *mut pixel,
    dst_stride: isize,
    tmp1: *const i16,
    tmp2: *const i16,
    w: i32,
    h: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::avg` preconditions.
    unsafe {
        mc_dsp::avg(dst, dst_stride, tmp1, tmp2, w, h, BITDEPTH_MAX_8BPC);
    }
}

unsafe extern "C" fn w_avg_c(
    dst: *mut pixel,
    dst_stride: isize,
    tmp1: *const i16,
    tmp2: *const i16,
    w: i32,
    h: i32,
    weight: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::w_avg` preconditions.
    unsafe {
        mc_dsp::w_avg(dst, dst_stride, tmp1, tmp2, w, h, weight, BITDEPTH_MAX_8BPC);
    }
}

unsafe extern "C" fn mask_c(
    dst: *mut pixel,
    dst_stride: isize,
    tmp1: *const i16,
    tmp2: *const i16,
    w: i32,
    h: i32,
    mask: *const u8,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::mask` preconditions.
    unsafe {
        mc_dsp::mask(dst, dst_stride, tmp1, tmp2, w, h, mask, BITDEPTH_MAX_8BPC);
    }
}

unsafe extern "C" fn w_mask_c<const SS_HOR: bool, const SS_VER: bool>(
    dst: *mut pixel,
    dst_stride: isize,
    tmp1: *const i16,
    tmp2: *const i16,
    w: i32,
    h: i32,
    mask: *mut u8,
    sign: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::w_mask` preconditions.
    unsafe {
        mc_dsp::w_mask(
            dst,
            dst_stride,
            tmp1,
            tmp2,
            w,
            h,
            mask,
            sign,
            SS_HOR,
            SS_VER,
            BITDEPTH_MAX_8BPC,
        );
    }
}

unsafe extern "C" fn warp_affine_8x8_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    abcd: *const i16,
    mx: i32,
    my: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::warp8x8` preconditions.
    unsafe {
        mc_dsp::warp_affine_8x8(
            dst,
            dst_stride,
            src,
            src_stride,
            abcd,
            mx,
            my,
            BITDEPTH_MAX_8BPC,
        );
    }
}

unsafe extern "C" fn warp_affine_8x8t_c(
    tmp: *mut i16,
    tmp_stride: isize,
    src: *const pixel,
    src_stride: isize,
    abcd: *const i16,
    mx: i32,
    my: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::warp8x8t` preconditions.
    unsafe {
        mc_dsp::warp_affine_8x8t(
            tmp,
            tmp_stride,
            src,
            src_stride,
            abcd,
            mx,
            my,
            BITDEPTH_MAX_8BPC,
        );
    }
}

unsafe extern "C" fn resize_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    dst_w: i32,
    h: i32,
    src_w: i32,
    dx: i32,
    mx0: i32,
) {
    // SAFETY: caller upholds `Dav1dMCDSPContext::resize` preconditions.
    unsafe {
        mc_dsp::resize(
            dst,
            dst_stride,
            src,
            src_stride,
            dst_w,
            h,
            src_w,
            dx,
            mx0,
            BITDEPTH_MAX_8BPC,
        );
    }
}

/// Populates an 8-bit [`Dav1dMCDSPContext`] with the scalar motion
/// compensation kernels.
///
/// # Safety
/// `c` must point to a valid, writable `Dav1dMCDSPContext`.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_mc_dsp_init_8bpc(c: *mut Dav1dMCDSPContext) {
    // SAFETY: caller guarantees `c` points to a writable `Dav1dMCDSPContext`.
    let c = unsafe { &mut *c };

    macro_rules! set_8tap {
        ($idx:expr, $filter:expr) => {
            c.mc[$idx as usize] = Some(put_8tap_c::<{ $filter }>);
            c.mc_scaled[$idx as usize] = Some(put_8tap_scaled_c::<{ $filter }>);
            c.mct[$idx as usize] = Some(prep_8tap_c::<{ $filter }>);
            c.mct_scaled[$idx as usize] = Some(prep_8tap_scaled_c::<{ $filter }>);
        };
    }

    set_8tap!(FILTER_2D_8TAP_REGULAR, FILTER_REGULAR_REGULAR);
    set_8tap!(FILTER_2D_8TAP_REGULAR_SMOOTH, FILTER_REGULAR_SMOOTH);
    set_8tap!(FILTER_2D_8TAP_REGULAR_SHARP, FILTER_REGULAR_SHARP);
    set_8tap!(FILTER_2D_8TAP_SHARP_REGULAR, FILTER_SHARP_REGULAR);
    set_8tap!(FILTER_2D_8TAP_SHARP_SMOOTH, FILTER_SHARP_SMOOTH);
    set_8tap!(FILTER_2D_8TAP_SHARP, FILTER_SHARP_SHARP);
    set_8tap!(FILTER_2D_8TAP_SMOOTH_REGULAR, FILTER_SMOOTH_REGULAR);
    set_8tap!(FILTER_2D_8TAP_SMOOTH, FILTER_SMOOTH_SMOOTH);
    set_8tap!(FILTER_2D_8TAP_SMOOTH_SHARP, FILTER_SMOOTH_SHARP);

    c.mc[FILTER_2D_BILINEAR as usize] = Some(put_bilin_c);
    c.mc_scaled[FILTER_2D_BILINEAR as usize] = Some(put_bilin_scaled_c);
    c.mct[FILTER_2D_BILINEAR as usize] = Some(prep_bilin_c);
    c.mct_scaled[FILTER_2D_BILINEAR as usize] = Some(prep_bilin_scaled_c);

    c.avg = Some(avg_c);
    c.w_avg = Some(w_avg_c);
    c.mask = Some(mask_c);
    c.blend = Some(mc_dsp::blend_c::<pixel>);
    c.blend_v = Some(mc_dsp::blend_v_c::<pixel>);
    c.blend_h = Some(mc_dsp::blend_h_c::<pixel>);
    c.w_mask[0] = Some(w_mask_c::<false, false>);
    c.w_mask[1] = Some(w_mask_c::<true, false>);
    c.w_mask[2] = Some(w_mask_c::<true, true>);
    c.warp8x8 = Some(warp_affine_8x8_c);
    c.warp8x8t = Some(warp_affine_8x8t_c);
    c.emu_edge = Some(mc_dsp::emu_edge_c::<pixel>);
    c.resize = Some(resize_c);
}
