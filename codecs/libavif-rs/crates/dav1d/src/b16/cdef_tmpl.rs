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

//! Thin C-ABI DSP shims for 10/12-bit scalar CDEF (`src/cdef_tmpl.c`).
//!
//! All scalar CDEF logic lives in `crate::cdef` under `#![forbid(unsafe_code)]`.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use super::types::*;
use crate::cdef::{self, CdefPixel};
use crate::types::*;

/// Bridges raw CDEF pointers/strides to the safe `crate::cdef` routines.
///
/// # Safety
/// - `dst` must point to `H` readable/writable rows of at least `W` samples
///   spaced by `dst_stride` bytes (and `W + 2` readable samples when
///   `CDEF_HAVE_RIGHT` is set).
/// - `left`, `top`, and `bottom` must be readable for the neighbor samples
///   indicated by `edges`, with `top` and `bottom` spaced by `dst_stride` bytes.
#[inline]
#[allow(clippy::too_many_arguments)]
unsafe fn cdef_filter_block_shim<const W: usize, const H: usize>(
    dst: *mut pixel,
    dst_stride: isize,
    left: *const [pixel; 2],
    top: *const pixel,
    bottom: *const pixel,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    damping: i32,
    edges: CdefEdgeFlags,
    bitdepth_max: i32,
) {
    let px_stride = pixel::px_stride(dst_stride);
    let have_left = edges & CDEF_HAVE_LEFT != 0;
    let have_right = edges & CDEF_HAVE_RIGHT != 0;
    let x_start: isize = if have_left { -2 } else { 0 };
    let x_end: isize = if have_right {
        W as isize + 2
    } else {
        W as isize
    };
    let row_w = (x_end - x_start) as usize;
    let src_w = if have_right { W + 2 } else { W };

    let mut tmp = [0i16; cdef::TMP_LEN];
    {
        // SAFETY: All borrows below are shared (`&`) and strictly within the
        // readable extent guaranteed by the CDEF DSP contract and `edges`.
        let src_rows: [&[pixel]; H] = core::array::from_fn(|y| unsafe {
            core::slice::from_raw_parts(dst.offset(y as isize * px_stride), src_w)
        });
        let left_opt = have_left.then(|| {
            // SAFETY: `CDEF_HAVE_LEFT` guarantees `left` points to `H` readable `[pixel; 2]` rows.
            unsafe { &*left.cast::<[[pixel; 2]; H]>() }
        });
        let top_opt = (edges & CDEF_HAVE_TOP != 0).then(|| {
            core::array::from_fn(|y| {
                // SAFETY: `CDEF_HAVE_TOP` guarantees 2 readable neighbor rows spaced by `px_stride`.
                unsafe {
                    core::slice::from_raw_parts(top.offset(y as isize * px_stride + x_start), row_w)
                }
            })
        });
        let bot_opt = (edges & CDEF_HAVE_BOTTOM != 0).then(|| {
            core::array::from_fn(|y| {
                // SAFETY: `CDEF_HAVE_BOTTOM` guarantees 2 readable neighbor rows spaced by `px_stride`.
                unsafe {
                    core::slice::from_raw_parts(
                        bottom.offset(y as isize * px_stride + x_start),
                        row_w,
                    )
                }
            })
        });
        cdef::pad_block::<pixel, W, H>(&mut tmp, src_rows, left_opt, top_opt, bot_opt, edges);
    }

    // SAFETY: All shared borrows above have ended. Each of the `H` destination
    // rows of length `W` is distinct and writable (spaced by `px_stride`).
    let mut dst_rows: [&mut [pixel; W]; H] = core::array::from_fn(|y| unsafe {
        &mut *dst.offset(y as isize * px_stride).cast::<[pixel; W]>()
    });
    cdef::filter_block_from_padded::<pixel, W, H>(
        &mut dst_rows,
        &tmp,
        pri_strength,
        sec_strength,
        dir,
        damping,
        bitdepth_max,
    );
}

unsafe extern "C" fn cdef_filter_block_4x4_c(
    dst: *mut pixel,
    stride: isize,
    left: *const [pixel; 2],
    top: *const pixel,
    bottom: *const pixel,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    damping: i32,
    edges: CdefEdgeFlags,
    bitdepth_max: i32,
) {
    // SAFETY: upheld by the CDEF DSP table caller contract.
    unsafe {
        cdef_filter_block_shim::<4, 4>(
            dst,
            stride,
            left,
            top,
            bottom,
            pri_strength,
            sec_strength,
            dir,
            damping,
            edges,
            bitdepth_max,
        );
    }
}

unsafe extern "C" fn cdef_filter_block_4x8_c(
    dst: *mut pixel,
    stride: isize,
    left: *const [pixel; 2],
    top: *const pixel,
    bottom: *const pixel,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    damping: i32,
    edges: CdefEdgeFlags,
    bitdepth_max: i32,
) {
    // SAFETY: upheld by the CDEF DSP table caller contract.
    unsafe {
        cdef_filter_block_shim::<4, 8>(
            dst,
            stride,
            left,
            top,
            bottom,
            pri_strength,
            sec_strength,
            dir,
            damping,
            edges,
            bitdepth_max,
        );
    }
}

unsafe extern "C" fn cdef_filter_block_8x8_c(
    dst: *mut pixel,
    stride: isize,
    left: *const [pixel; 2],
    top: *const pixel,
    bottom: *const pixel,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    damping: i32,
    edges: CdefEdgeFlags,
    bitdepth_max: i32,
) {
    // SAFETY: upheld by the CDEF DSP table caller contract.
    unsafe {
        cdef_filter_block_shim::<8, 8>(
            dst,
            stride,
            left,
            top,
            bottom,
            pri_strength,
            sec_strength,
            dir,
            damping,
            edges,
            bitdepth_max,
        );
    }
}

unsafe extern "C" fn cdef_find_dir_c(
    img: *const pixel,
    stride: isize,
    var: *mut u32,
    bitdepth_max: i32,
) -> i32 {
    let px_stride = pixel::px_stride(stride);
    // SAFETY: caller guarantees `img` holds 8 readable rows of 8 pixels spaced
    // by `stride` bytes, and `var` is valid for writes.
    let rows: [&[pixel; 8]; 8] = core::array::from_fn(|y| unsafe {
        &*img.offset(y as isize * px_stride).cast::<[pixel; 8]>()
    });
    let (dir, variance) = cdef::find_dir(rows, bitdepth_max);
    // SAFETY: caller provides a valid writable `var`.
    unsafe {
        *var = variance;
    }
    dir
}

/// Initializes the 10/12-bit CDEF DSP table (scalar defaults plus target SIMD overrides).
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dCdefDSPContext`.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_cdef_dsp_init_16bpc(c: *mut Dav1dCdefDSPContext) {
    // SAFETY: caller provides a valid, exclusively accessible `Dav1dCdefDSPContext`.
    let dst = unsafe { &mut *c };
    dst.dir = Some(cdef_find_dir_c);
    dst.fb[0] = Some(cdef_filter_block_8x8_c);
    dst.fb[1] = Some(cdef_filter_block_4x8_c);
    dst.fb[2] = Some(cdef_filter_block_4x4_c);
    #[cfg(target_arch = "aarch64")]
    // SAFETY: `c` is valid and exclusively accessible for DSP table initialization.
    unsafe {
        crate::simd::arm::cdef::cdef_dsp_init_arm_16bpc(c); // dav1d-dispatch
    }
    #[cfg(target_arch = "x86_64")]
    // SAFETY: `c` is valid and exclusively accessible for DSP table initialization.
    unsafe {
        crate::simd::x86::cdef::cdef_dsp_init_x86_16bpc(c); // dav1d-dispatch
    }
}
