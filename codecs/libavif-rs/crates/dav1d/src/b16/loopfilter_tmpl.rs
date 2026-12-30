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

//! Thin C-signature DSP shims for the 10/12-bit scalar loopfilter (`loopfilter_tmpl.c`).
//!
//! All filter math lives in safe generic Rust in [`crate::loopfilter`].

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use super::types::*;
use crate::loopfilter::{
    filter_half_width, loop_filter_h_line, loop_filter_sb_plan, loop_filter_v_4,
};
use crate::types::Av1FilterLUT;

#[inline(always)]
fn pxstride(byte_stride: isize) -> isize {
    assert!(byte_stride & 1 == 0, "odd byte stride for 16-bit plane");
    byte_stride >> 1
}

/// Horizontal superblock loop-filter adapter bridging raw DSP pointers to `crate::loopfilter`.
///
/// # Safety
/// `dst`, `vmask`, `l`, and `lut` must satisfy the loopfilter DSP contract for `is_uv`.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn run_h_sb128(
    dst: *mut u16,
    byte_stride: isize,
    vmask: *const u32,
    l: *const [u8; 4],
    b4_stride: isize,
    lut: *const Av1FilterLUT,
    bitdepth_max: i32,
    is_uv: bool,
) {
    let stride = pxstride(byte_stride);
    // SAFETY: caller guarantees `vmask` holds 2 (chroma) or 3 (luma) words and `lut` is valid.
    let (vmask_slice, lut_ref) = unsafe {
        (
            core::slice::from_raw_parts(vmask, if is_uv { 2 } else { 3 }),
            &*lut,
        )
    };
    let l_u8 = l.cast::<u8>();
    loop_filter_sb_plan(
        vmask_slice,
        is_uv,
        |pos| {
            let row_off = (pos as isize) * b4_stride * 4;
            // SAFETY: Read only byte `+0` of each `[u8; 4]` entry at stride 4 so
            // concurrent writes to neighbor channel bytes remain race-free (#573).
            unsafe {
                let cur = *l_u8.offset(row_off);
                if cur != 0 {
                    cur
                } else {
                    *l_u8.offset(row_off - 4)
                }
            }
        },
        lut_ref,
        |pos, e, i, h, wd| {
            let half = filter_half_width(wd);
            // SAFETY: `pos` selects a valid 4-row band and each filtered row holds `2 * half`
            // writable samples centered at the filter edge.
            unsafe {
                let base = dst.offset((pos as isize) * 4 * stride);
                for r in 0..4isize {
                    let row_ptr = base.offset(r * stride - half as isize);
                    let line = core::slice::from_raw_parts_mut(row_ptr, 2 * half);
                    loop_filter_h_line(line, e, i, h, wd, bitdepth_max);
                }
            }
        },
    );
}

/// Vertical superblock loop-filter adapter bridging raw DSP pointers to `crate::loopfilter`.
///
/// # Safety
/// `dst`, `vmask`, `l`, and `lut` must satisfy the loopfilter DSP contract for `is_uv`,
/// with `(byte_stride >> 1).unsigned_abs() >= 4`.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn run_v_sb128(
    dst: *mut u16,
    byte_stride: isize,
    vmask: *const u32,
    l: *const [u8; 4],
    b4_stride: isize,
    lut: *const Av1FilterLUT,
    bitdepth_max: i32,
    is_uv: bool,
) {
    let stride = pxstride(byte_stride);
    debug_assert!(stride.unsigned_abs() >= 4);
    // SAFETY: caller guarantees `vmask` holds 2 (chroma) or 3 (luma) words and `lut` is valid.
    let (vmask_slice, lut_ref) = unsafe {
        (
            core::slice::from_raw_parts(vmask, if is_uv { 2 } else { 3 }),
            &*lut,
        )
    };
    let l_u8 = l.cast::<u8>();
    loop_filter_sb_plan(
        vmask_slice,
        is_uv,
        |pos| {
            // SAFETY: Read only byte `+0` of each `[u8; 4]` entry at stride 4 (#573).
            unsafe {
                let cur = *l_u8.offset((pos as isize) * 4);
                if cur != 0 {
                    cur
                } else {
                    *l_u8.offset(((pos as isize) - b4_stride) * 4)
                }
            }
        },
        lut_ref,
        |pos, e, i, h, wd| {
            let half = filter_half_width(wd) as isize;
            // SAFETY: `|stride| >= 4` guarantees all `2 * half` 4-pixel rows around
            // `dst + pos * 4` are strictly disjoint regardless of the sign of `stride`.
            unsafe {
                let base = dst.offset((pos as isize) * 4);
                match wd {
                    4 => {
                        let mut rows: [&mut [u16; 4]; 4] = core::array::from_fn(|k| {
                            &mut *base.offset((k as isize - half) * stride).cast::<[u16; 4]>()
                        });
                        loop_filter_v_4(&mut rows, e, i, h, wd, bitdepth_max);
                    }
                    6 => {
                        let mut rows: [&mut [u16; 4]; 6] = core::array::from_fn(|k| {
                            &mut *base.offset((k as isize - half) * stride).cast::<[u16; 4]>()
                        });
                        loop_filter_v_4(&mut rows, e, i, h, wd, bitdepth_max);
                    }
                    8 => {
                        let mut rows: [&mut [u16; 4]; 8] = core::array::from_fn(|k| {
                            &mut *base.offset((k as isize - half) * stride).cast::<[u16; 4]>()
                        });
                        loop_filter_v_4(&mut rows, e, i, h, wd, bitdepth_max);
                    }
                    16 => {
                        let mut rows: [&mut [u16; 4]; 14] = core::array::from_fn(|k| {
                            &mut *base.offset((k as isize - half) * stride).cast::<[u16; 4]>()
                        });
                        loop_filter_v_4(&mut rows, e, i, h, wd, bitdepth_max);
                    }
                    _ => unreachable!("unsupported loopfilter width {wd}"),
                }
            }
        },
    );
}

/// 10/12-bit horizontal luma loopfilter DSP entry point.
///
/// # Safety
/// Upheld by the loopfilter DSP table contract.
unsafe extern "C" fn loop_filter_h_sb128y_c(
    dst: *mut pixel,
    stride: isize,
    vmask: *const u32,
    l: *const [u8; 4],
    b4_stride: isize,
    lut: *const Av1FilterLUT,
    _h: i32,
    bitdepth_max: i32,
) {
    // SAFETY: forwarded from the loopfilter DSP table contract.
    unsafe { run_h_sb128(dst, stride, vmask, l, b4_stride, lut, bitdepth_max, false) };
}

/// 10/12-bit vertical luma loopfilter DSP entry point.
///
/// # Safety
/// Upheld by the loopfilter DSP table contract.
unsafe extern "C" fn loop_filter_v_sb128y_c(
    dst: *mut pixel,
    stride: isize,
    vmask: *const u32,
    l: *const [u8; 4],
    b4_stride: isize,
    lut: *const Av1FilterLUT,
    _w: i32,
    bitdepth_max: i32,
) {
    // SAFETY: forwarded from the loopfilter DSP table contract.
    unsafe { run_v_sb128(dst, stride, vmask, l, b4_stride, lut, bitdepth_max, false) };
}

/// 10/12-bit horizontal chroma loopfilter DSP entry point.
///
/// # Safety
/// Upheld by the loopfilter DSP table contract.
unsafe extern "C" fn loop_filter_h_sb128uv_c(
    dst: *mut pixel,
    stride: isize,
    vmask: *const u32,
    l: *const [u8; 4],
    b4_stride: isize,
    lut: *const Av1FilterLUT,
    _h: i32,
    bitdepth_max: i32,
) {
    // SAFETY: forwarded from the loopfilter DSP table contract.
    unsafe { run_h_sb128(dst, stride, vmask, l, b4_stride, lut, bitdepth_max, true) };
}

/// 10/12-bit vertical chroma loopfilter DSP entry point.
///
/// # Safety
/// Upheld by the loopfilter DSP table contract.
unsafe extern "C" fn loop_filter_v_sb128uv_c(
    dst: *mut pixel,
    stride: isize,
    vmask: *const u32,
    l: *const [u8; 4],
    b4_stride: isize,
    lut: *const Av1FilterLUT,
    _w: i32,
    bitdepth_max: i32,
) {
    // SAFETY: forwarded from the loopfilter DSP table contract.
    unsafe { run_v_sb128(dst, stride, vmask, l, b4_stride, lut, bitdepth_max, true) };
}

/// Initializes the 10/12-bit loopfilter DSP table (scalar defaults plus target SIMD overrides).
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dLoopFilterDSPContext`.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_loop_filter_dsp_init_16bpc(c: *mut Dav1dLoopFilterDSPContext) {
    // SAFETY: caller provides a valid, exclusively accessible `Dav1dLoopFilterDSPContext`.
    let dst = unsafe { &mut *c };
    dst.loop_filter_sb[0][0] = Some(loop_filter_h_sb128y_c);
    dst.loop_filter_sb[0][1] = Some(loop_filter_v_sb128y_c);
    dst.loop_filter_sb[1][0] = Some(loop_filter_h_sb128uv_c);
    dst.loop_filter_sb[1][1] = Some(loop_filter_v_sb128uv_c);
    #[cfg(target_arch = "aarch64")]
    // SAFETY: `c` is valid and exclusively accessible for DSP table initialization.
    unsafe {
        crate::simd::arm::loopfilter::loop_filter_dsp_init_arm_16bpc(c); // dav1d-dispatch
    }
    #[cfg(target_arch = "x86_64")]
    // SAFETY: `c` is valid and exclusively accessible for DSP table initialization.
    unsafe {
        crate::simd::x86::loopfilter::loop_filter_dsp_init_x86_16bpc(c); // dav1d-dispatch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::lf_mask::dav1d_calc_eih;

    #[test]
    fn c_shim_16bpc_negative_stride_matches_vertically_flipped_positive_stride() {
        let mut lut = Av1FilterLUT {
            __dav1d_align_e: [],
            e: [0; 64],
            __dav1d_align_i: [],
            i: [0; 64],
            __dav1d_align_sharp: [],
            sharp: [0; 2],
        };
        dav1d_calc_eih(&mut lut, 4);

        const W: usize = 160;
        const H: usize = 160;
        const B4_STRIDE: usize = 34;
        let mut grid = vec![[0u8; 4]; 34 * B4_STRIDE];
        for (idx, cell) in grid.iter_mut().enumerate() {
            let v = if idx % 4 == 0 {
                0
            } else {
                ((idx * 13) % 63 + 1) as u8
            };
            *cell = [v, v, v, v];
        }
        let mask_y = [0x8001_0015u32, 0x0002_002au32, 0x0004_0040u32, 0];
        let mask_uv = [0x0000_5555u32, 0x0000_aaaau32, 0];
        let pos_off = 16 * W + 16;
        let neg_off = (H - 1 - 16) * W + 16;
        let byte_stride = (W * core::mem::size_of::<u16>()) as isize;

        for bitdepth_max in [1023i32, 4095i32] {
            let mut pos = vec![0u16; W * H];
            for y in 0..H {
                for x in 0..W {
                    pos[y * W + x] = (((y * 23 + x * 11) as i32) & bitdepth_max) as u16;
                }
            }
            let mut neg = vec![0u16; W * H];
            for y in 0..H {
                neg[(H - 1 - y) * W..(H - y) * W].copy_from_slice(&pos[y * W..(y + 1) * W]);
            }

            // SAFETY: Both `pos` and `neg` have 16-row and 16-col margins around the 128x128 region,
            // and `grid` has a valid predecessor row/col for neighbor level fallback.
            unsafe {
                let lvl_h = grid.as_ptr().add(B4_STRIDE + 1);
                let lvl_v = grid
                    .as_ptr()
                    .add(B4_STRIDE)
                    .cast::<u8>()
                    .add(1)
                    .cast::<[u8; 4]>();
                loop_filter_h_sb128y_c(
                    pos.as_mut_ptr().add(pos_off),
                    byte_stride,
                    mask_y.as_ptr(),
                    lvl_h,
                    B4_STRIDE as isize,
                    &lut,
                    32,
                    bitdepth_max,
                );
                loop_filter_h_sb128y_c(
                    neg.as_mut_ptr().add(neg_off),
                    -byte_stride,
                    mask_y.as_ptr(),
                    lvl_h,
                    B4_STRIDE as isize,
                    &lut,
                    32,
                    bitdepth_max,
                );
                loop_filter_v_sb128y_c(
                    pos.as_mut_ptr().add(pos_off),
                    byte_stride,
                    mask_y.as_ptr(),
                    lvl_v,
                    B4_STRIDE as isize,
                    &lut,
                    32,
                    bitdepth_max,
                );
                loop_filter_v_sb128y_c(
                    neg.as_mut_ptr().add(neg_off),
                    -byte_stride,
                    mask_y.as_ptr(),
                    lvl_v,
                    B4_STRIDE as isize,
                    &lut,
                    32,
                    bitdepth_max,
                );
                let lvl_u = grid
                    .as_ptr()
                    .add(B4_STRIDE + 1)
                    .cast::<u8>()
                    .add(2)
                    .cast::<[u8; 4]>();
                loop_filter_h_sb128uv_c(
                    pos.as_mut_ptr().add(pos_off),
                    byte_stride,
                    mask_uv.as_ptr(),
                    lvl_u,
                    B4_STRIDE as isize,
                    &lut,
                    16,
                    bitdepth_max,
                );
                loop_filter_h_sb128uv_c(
                    neg.as_mut_ptr().add(neg_off),
                    -byte_stride,
                    mask_uv.as_ptr(),
                    lvl_u,
                    B4_STRIDE as isize,
                    &lut,
                    16,
                    bitdepth_max,
                );
                let lvl_v_uv = grid
                    .as_ptr()
                    .add(B4_STRIDE)
                    .cast::<u8>()
                    .add(3)
                    .cast::<[u8; 4]>();
                loop_filter_v_sb128uv_c(
                    pos.as_mut_ptr().add(pos_off),
                    byte_stride,
                    mask_uv.as_ptr(),
                    lvl_v_uv,
                    B4_STRIDE as isize,
                    &lut,
                    16,
                    bitdepth_max,
                );
                loop_filter_v_sb128uv_c(
                    neg.as_mut_ptr().add(neg_off),
                    -byte_stride,
                    mask_uv.as_ptr(),
                    lvl_v_uv,
                    B4_STRIDE as isize,
                    &lut,
                    16,
                    bitdepth_max,
                );
            }

            for y in 0..H {
                assert_eq!(
                    &pos[y * W..(y + 1) * W],
                    &neg[(H - 1 - y) * W..(H - y) * W],
                    "16bpc ({bitdepth_max}) C shim negative stride mismatch at row {y}"
                );
            }
        }
    }
}
