/*
 * Copyright © 2018, Niklas Haas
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

//! Thin C-ABI shims for 10-bit and 12-bit film grain preparation and
//! application, delegating to the safe generic orchestration in
//! [`crate::fg_apply`].

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::ffi::c_void;
use core::mem::MaybeUninit;

use super::types::*;
use crate::fg_apply::{self, ApplyGrainRowBackend, FrameGeometry, PrepGrainBackend};
use crate::filmgrain::{FG_BLOCK_SIZE, GRAIN_WIDTH};
use crate::types::*;

#[inline]
fn px_stride(byte_stride: isize) -> isize {
    assert!(byte_stride & 1 == 0, "!(stride & 1)");
    byte_stride >> 1
}

struct Prep16bpc<'a> {
    dsp: &'a Dav1dFilmGrainDSPContext,
    bitdepth_max: i32,
    out_data: [*mut c_void; 3],
    in_data: [*mut c_void; 3],
    out_stride: [isize; 2],
    in_stride: [isize; 2],
    scaling: *mut [u8; 4096],
    grain_lut: *mut [[entry; GRAIN_WIDTH]; 74],
}

impl PrepGrainBackend for Prep16bpc<'_> {
    fn generate_grain_y(&mut self, data: &Dav1dFilmGrainData) {
        let f = self
            .dsp
            .generate_grain_y
            .expect("non-null generate_grain_y function pointer");
        // SAFETY: `self.grain_lut` points to 3 writable LUTs; `data` is valid.
        unsafe {
            f(
                (*self.grain_lut.add(0)).as_mut_ptr(),
                data,
                self.bitdepth_max,
            )
        };
    }

    fn generate_grain_uv(&mut self, layout_idx: usize, uv: usize, data: &Dav1dFilmGrainData) {
        let f = self.dsp.generate_grain_uv[layout_idx]
            .expect("non-null generate_grain_uv function pointer");
        // SAFETY: `grain_lut[0]` was initialized by `generate_grain_y`, `grain_lut[1 + uv]`
        // is writable and disjoint from `grain_lut[0]`, and `data` is valid.
        unsafe {
            f(
                (*self.grain_lut.add(1 + uv)).as_mut_ptr(),
                (*self.grain_lut.add(0)).as_ptr(),
                data,
                uv as isize,
                self.bitdepth_max,
            );
        }
    }

    fn write_scaling(&mut self, plane: usize, values: &[u8]) {
        assert!(
            values.len() <= 4096,
            "16-bit scaling table exceeds 4096 bytes"
        );
        // SAFETY: `self.scaling` points to 3 writable `[u8; 4096]` arrays (possibly
        // uninitialized), and `values.len() <= 4096` was checked above.
        let dst = unsafe {
            core::slice::from_raw_parts_mut(
                self.scaling.add(plane).cast::<MaybeUninit<u8>>(),
                values.len(),
            )
        };
        fg_apply::write_scaling_bytes(dst, values);
    }

    fn assert_luma_strides_equal(&self) {
        assert_eq!(
            self.out_stride[0], self.in_stride[0],
            "out->stride[0] == in->stride[0]"
        );
    }

    fn assert_chroma_strides_equal(&self) {
        assert_eq!(
            self.out_stride[1], self.in_stride[1],
            "out->stride[1] == in->stride[1]"
        );
    }

    fn copy_plane(&mut self, plane: usize, height: usize) {
        let stride = self.out_stride[usize::from(plane != 0)];
        if let Some((start_off, len)) = fg_apply::plane_byte_span(height, stride) {
            // SAFETY: `out_data[plane]` and `in_data[plane]` are disjoint plane buffers
            // covering `height` rows with equal `stride`; `start_off` points to the
            // lowest-addressed row so it never steps before the allocation.
            unsafe {
                let dst = core::slice::from_raw_parts_mut(
                    self.out_data[plane]
                        .cast::<MaybeUninit<u8>>()
                        .offset(start_off),
                    len,
                );
                let src = core::slice::from_raw_parts(
                    self.in_data[plane]
                        .cast::<MaybeUninit<u8>>()
                        .offset(start_off),
                    len,
                );
                fg_apply::copy_plane_bytes(dst, src);
            }
        }
    }
}

struct ApplyRow16bpc<'a> {
    dsp: &'a Dav1dFilmGrainDSPContext,
    bitdepth_max: i32,
    out_data: [*mut c_void; 3],
    in_data: [*mut c_void; 3],
    out_stride: [isize; 2],
    in_stride: [isize; 2],
    scaling: *const [u8; 4096],
    grain_lut: *const [[entry; GRAIN_WIDTH]; 74],
}

impl ApplyGrainRowBackend for ApplyRow16bpc<'_> {
    fn fgy_32x32xn(&mut self, row: usize, bh: usize, width: usize, data: &Dav1dFilmGrainData) {
        let f = self
            .dsp
            .fgy_32x32xn
            .expect("non-null fgy_32x32xn function pointer");
        let out_off = fg_apply::row_pixel_offset(row, FG_BLOCK_SIZE, px_stride(self.out_stride[0]));
        let in_off = fg_apply::row_pixel_offset(row, FG_BLOCK_SIZE, px_stride(self.in_stride[0]));
        // SAFETY: `out_data[0]` and `in_data[0]` are disjoint and valid for this row strip;
        // `scaling[0]` and `grain_lut[0]` were prepared by `dav1d_prep_grain_16bpc`.
        unsafe {
            f(
                self.out_data[0].cast::<pixel>().offset(out_off),
                self.in_data[0].cast::<pixel>().offset(in_off),
                self.out_stride[0],
                data,
                width,
                (*self.scaling.add(0)).as_ptr(),
                (*self.grain_lut.add(0)).as_ptr(),
                bh as i32,
                row as i32,
                self.bitdepth_max,
            );
        }
    }

    fn pad_odd_luma_row(&mut self, row: usize, bh_uv: usize, ss_y: usize, width: usize) {
        debug_assert!(width >= 1);
        let in_pstride = px_stride(self.in_stride[0]);
        let in_off = fg_apply::row_pixel_offset(row, FG_BLOCK_SIZE, in_pstride);
        // SAFETY: `width` is odd (>= 1) and picture luma planes are padded to at least a
        // 128-sample multiple, so column `width` is in-bounds and exclusive to this
        // grain row strip (disjoint across worker threads). Raw read/write touches only
        // `width - 1` (read) and `width` (write) without claiming exclusive access to
        // pixels `0..width`.
        let luma_base = unsafe { self.in_data[0].cast::<MaybeUninit<pixel>>().offset(in_off) };
        for y in 0..bh_uv {
            let row_off = ((y << ss_y) as isize) * in_pstride;
            // SAFETY: row `y << ss_y` lies inside this strip's `[0..bh_y)` luma rows.
            unsafe {
                let row_ptr = luma_base.offset(row_off);
                let edge = row_ptr.add(width - 1).read();
                row_ptr.add(width).write(edge);
            }
        }
    }

    fn fguv_32x32xn(
        &mut self,
        layout_idx: usize,
        uv: usize,
        scaling_plane: usize,
        row: usize,
        bh_uv: usize,
        cpw: usize,
        ss_y: usize,
        is_identity: bool,
        data: &Dav1dFilmGrainData,
    ) {
        debug_assert_eq!(self.out_stride[1], self.in_stride[1]);
        let f = self.dsp.fguv_32x32xn[layout_idx].expect("non-null fguv_32x32xn function pointer");
        let uv_off =
            fg_apply::row_pixel_offset(row, FG_BLOCK_SIZE >> ss_y, px_stride(self.out_stride[1]));
        let luma_off = fg_apply::row_pixel_offset(row, FG_BLOCK_SIZE, px_stride(self.in_stride[0]));
        // SAFETY: `out_data[1 + uv]`, `in_data[1 + uv]`, and `in_data[0]` are valid for
        // this strip and `out` is disjoint from `in`; tables were prepared by `prep_grain`.
        unsafe {
            f(
                self.out_data[1 + uv].cast::<pixel>().offset(uv_off),
                self.in_data[1 + uv].cast::<pixel>().offset(uv_off),
                self.in_stride[1],
                data,
                cpw,
                (*self.scaling.add(scaling_plane)).as_ptr(),
                (*self.grain_lut.add(1 + uv)).as_ptr(),
                bh_uv as i32,
                row as i32,
                self.in_data[0].cast::<pixel>().offset(luma_off),
                self.in_stride[0],
                uv as i32,
                i32::from(is_identity),
                self.bitdepth_max,
            );
        }
    }
}

/// Prepares 10/12-bit film grain LUTs, scaling tables, and copies planes
/// without grain from `in_0` to `out`.
///
/// # Safety
/// - `dsp`, `out`, `in_0`, `scaling` (3 tables), and `grain_lut` (3 LUTs) must
///   be valid non-null pointers, with `out` and `in_0` referencing disjoint
///   backing plane allocations.
/// - `(*out).frame_hdr` must point to a valid `Dav1dFrameHeader`.
pub unsafe extern "C" fn dav1d_prep_grain_16bpc(
    dsp: *const Dav1dFilmGrainDSPContext,
    out: *mut Dav1dPicture,
    in_0: *const Dav1dPicture,
    scaling: *mut [u8; 4096],
    grain_lut: *mut [[entry; GRAIN_WIDTH]; 74],
) {
    // SAFETY: project immutable header/pointer fields without forming `&mut Dav1dPicture`.
    let (geom, data, mut backend) = unsafe {
        let out_p = (*out).p;
        let in_p = (*in_0).p;
        assert!(in_p.bpc > 8, "bitdepth > 8");
        let bitdepth_max = (1 << out_p.bpc) - 1;
        let geom = FrameGeometry {
            width: out_p.w as usize,
            height: out_p.h as usize,
            layout: in_p.layout,
            bpc: in_p.bpc,
        };
        let data = &(*(*out).frame_hdr).film_grain.data;
        let backend = Prep16bpc {
            dsp: &*dsp,
            bitdepth_max,
            out_data: (*out).data,
            in_data: (*in_0).data,
            out_stride: (*out).stride,
            in_stride: (*in_0).stride,
            scaling,
            grain_lut,
        };
        (geom, data, backend)
    };
    fg_apply::prep_grain(geom, data, &mut backend);
}

/// Applies prepared 10/12-bit film grain to one 32-pixel-tall row strip `row`.
///
/// Safe to invoke concurrently from multiple worker threads on distinct `row`
/// indices for the same `out`/`in_0` pictures because only disjoint row strips
/// are mutated and no `&mut Dav1dPicture` reference is formed.
///
/// # Safety
/// - `dsp`, `out`, `in_0`, `scaling`, and `grain_lut` must be valid, with
///   `scaling` and `grain_lut` prepared by [`dav1d_prep_grain_16bpc`].
/// - `(*out).frame_hdr` and `(*out).seq_hdr` must be valid.
/// - Distinct concurrent invocations must use distinct `row` values.
pub unsafe extern "C" fn dav1d_apply_grain_row_16bpc(
    dsp: *const Dav1dFilmGrainDSPContext,
    out: *mut Dav1dPicture,
    in_0: *const Dav1dPicture,
    scaling: *const [u8; 4096],
    grain_lut: *const [[entry; GRAIN_WIDTH]; 74],
    row: i32,
) {
    // SAFETY: only read immutable picture metadata/pointers (no `&mut Dav1dPicture`).
    let (geom, data, is_identity, mut backend) = unsafe {
        let out_p = (*out).p;
        let in_p = (*in_0).p;
        let bitdepth_max = (1 << out_p.bpc) - 1;
        let geom = FrameGeometry {
            width: out_p.w as usize,
            height: out_p.h as usize,
            layout: in_p.layout,
            bpc: in_p.bpc,
        };
        let data = &(*(*out).frame_hdr).film_grain.data;
        let is_identity = (*(*out).seq_hdr).mtrx == DAV1D_MC_IDENTITY;
        let backend = ApplyRow16bpc {
            dsp: &*dsp,
            bitdepth_max,
            out_data: (*out).data,
            in_data: (*in_0).data,
            out_stride: (*out).stride,
            in_stride: (*in_0).stride,
            scaling,
            grain_lut,
        };
        (geom, data, is_identity, backend)
    };
    fg_apply::apply_grain_row(geom, data, is_identity, row as usize, &mut backend);
}

/// Applies 10/12-bit film grain to an entire picture on a single thread.
///
/// # Safety
/// Caller must uphold the preconditions of [`dav1d_prep_grain_16bpc`] and
/// [`dav1d_apply_grain_row_16bpc`] for all rows `0..ceil(h / 32)`.
pub unsafe extern "C" fn dav1d_apply_grain_16bpc(
    dsp: *const Dav1dFilmGrainDSPContext,
    out: *mut Dav1dPicture,
    in_0: *const Dav1dPicture,
) {
    let mut grain_lut: crate::platform::Aligned16<[[[entry; GRAIN_WIDTH]; 74]; 3]> =
        crate::platform::Aligned16([[[0; GRAIN_WIDTH]; 74]; 3]);
    let mut scaling: crate::platform::Aligned64<[[u8; 4096]; 3]> =
        crate::platform::Aligned64([[0; 4096]; 3]);
    // SAFETY: `out` is a valid `Dav1dPicture` pointer.
    let rows = fg_apply::grain_row_count(unsafe { (*out).p.h } as usize);
    // SAFETY: `scaling` and `grain_lut` are valid aligned stack arrays; `dsp`/`out`/`in_0`
    // uphold the contract of `dav1d_prep_grain_16bpc`.
    unsafe {
        dav1d_prep_grain_16bpc(
            dsp,
            out,
            in_0,
            scaling.0.as_mut_ptr(),
            grain_lut.0.as_mut_ptr(),
        );
    }
    for row in 0..rows {
        // SAFETY: `scaling` and `grain_lut` were prepared above; each `row` is unique.
        unsafe {
            dav1d_apply_grain_row_16bpc(
                dsp,
                out,
                in_0,
                scaling.0.as_ptr(),
                grain_lut.0.as_ptr(),
                row as i32,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::b16::filmgrain_tmpl::dav1d_film_grain_dsp_init_16bpc;

    #[test]
    fn apply_grain_16bpc_10bit_and_12bit_negative_stride_matches_positive() {
        for bpc in [10, 12] {
            let bitdepth_max = (1u16 << bpc) - 1;
            let w = 67usize; // odd width
            let h = 37usize; // 2 grain rows
            let cw = (w + 1) / 2;
            let ch = (h + 1) / 2;
            let y_pstride = 128usize; // byte stride = 256 (multiple of 64)
            let uv_pstride = 64usize; // byte stride = 128 (multiple of 64)
            let y_bstride = (y_pstride * 2) as isize;
            let uv_bstride = (uv_pstride * 2) as isize;

            // SAFETY: zero-initialized plain C header structs.
            let (mut seq, mut hdr): (Dav1dSequenceHeader, Dav1dFrameHeader) =
                unsafe { (core::mem::zeroed(), core::mem::zeroed()) };
            seq.mtrx = DAV1D_MC_UNKNOWN;
            let fg = &mut hdr.film_grain.data;
            fg.seed = 0x9abc;
            fg.num_y_points = 2;
            fg.y_points[0] = [0, 50];
            fg.y_points[1] = [255, 210];
            fg.chroma_scaling_from_luma = 0;
            fg.num_uv_points = [2, 0];
            fg.uv_points[0][0] = [0, 70];
            fg.uv_points[0][1] = [255, 200];
            fg.scaling_shift = 8;
            fg.ar_coeff_lag = 3;
            fg.ar_coeff_shift = 7;
            fg.grain_scale_shift = 0;
            fg.uv_mult = [36, 0];
            fg.uv_luma_mult = [28, 0];
            fg.uv_offset = [8, 0];
            fg.overlap_flag = 1;
            fg.clip_to_restricted_range = 0;
            for (i, c) in fg.ar_coeffs_y.iter_mut().enumerate() {
                *c = ((i as i32 * 9 - 50) % 85) as i8;
            }
            for (i, c) in fg.ar_coeffs_uv[0].iter_mut().enumerate() {
                *c = ((i as i32 * 7 - 40) % 85) as i8;
            }

            // SAFETY: `Dav1dFilmGrainDSPContext` is a POD table initialized immediately below.
            let mut dsp: Dav1dFilmGrainDSPContext = unsafe { core::mem::zeroed() };
            // SAFETY: `dsp` is exclusively owned during DSP table initialization.
            unsafe { dav1d_film_grain_dsp_init_16bpc(&raw mut dsp) };

            let mut in_y_pos = vec![0u16; h * y_pstride];
            let mut in_u_pos = vec![0u16; ch * uv_pstride];
            let mut in_v_pos = vec![0u16; ch * uv_pstride];
            let mut in_y_neg = vec![0u16; h * y_pstride];
            let mut in_u_neg = vec![0u16; ch * uv_pstride];
            let mut in_v_neg = vec![0u16; ch * uv_pstride];

            for y in 0..h {
                for x in 0..w {
                    let v = ((y * 53 + x * 19 + 31) as u16) & bitdepth_max;
                    in_y_pos[y * y_pstride + x] = v;
                    in_y_neg[(h - 1 - y) * y_pstride + x] = v;
                }
            }
            for y in 0..ch {
                for x in 0..cw {
                    let u = ((y * 37 + x * 29 + 11) as u16) & bitdepth_max;
                    let v = ((y * 43 + x * 17 + 71) as u16) & bitdepth_max;
                    in_u_pos[y * uv_pstride + x] = u;
                    in_u_neg[(ch - 1 - y) * uv_pstride + x] = u;
                    in_v_pos[y * uv_pstride + x] = v;
                    in_v_neg[(ch - 1 - y) * uv_pstride + x] = v;
                }
            }

            let mut out_y_pos = vec![MaybeUninit::<u16>::uninit(); h * y_pstride];
            let mut out_u_pos = vec![MaybeUninit::<u16>::uninit(); ch * uv_pstride];
            let mut out_v_pos = vec![MaybeUninit::<u16>::uninit(); ch * uv_pstride];
            let mut out_y_neg = vec![MaybeUninit::<u16>::uninit(); h * y_pstride];
            let mut out_u_neg = vec![MaybeUninit::<u16>::uninit(); ch * uv_pstride];
            let mut out_v_neg = vec![MaybeUninit::<u16>::uninit(); ch * uv_pstride];

            let params = Dav1dPictureParameters {
                w: w as i32,
                h: h as i32,
                layout: DAV1D_PIXEL_LAYOUT_I420,
                bpc,
            };

            let mut in_pic_pos = Dav1dPicture::EMPTY;
            in_pic_pos.p = params;
            in_pic_pos.seq_hdr = &raw mut seq;
            in_pic_pos.frame_hdr = &raw mut hdr;
            in_pic_pos.stride = [y_bstride, uv_bstride];
            in_pic_pos.data = [
                in_y_pos.as_mut_ptr().cast(),
                in_u_pos.as_mut_ptr().cast(),
                in_v_pos.as_mut_ptr().cast(),
            ];

            let mut out_pic_pos = Dav1dPicture::EMPTY;
            out_pic_pos.p = params;
            out_pic_pos.seq_hdr = &raw mut seq;
            out_pic_pos.frame_hdr = &raw mut hdr;
            out_pic_pos.stride = [y_bstride, uv_bstride];
            out_pic_pos.data = [
                out_y_pos.as_mut_ptr().cast(),
                out_u_pos.as_mut_ptr().cast(),
                out_v_pos.as_mut_ptr().cast(),
            ];

            let mut in_pic_neg = Dav1dPicture::EMPTY;
            in_pic_neg.p = params;
            in_pic_neg.seq_hdr = &raw mut seq;
            in_pic_neg.frame_hdr = &raw mut hdr;
            in_pic_neg.stride = [-y_bstride, -uv_bstride];
            // SAFETY: points to the last row of each valid test buffer for negative-stride iteration.
            in_pic_neg.data = unsafe {
                [
                    in_y_neg.as_mut_ptr().add((h - 1) * y_pstride).cast(),
                    in_u_neg.as_mut_ptr().add((ch - 1) * uv_pstride).cast(),
                    in_v_neg.as_mut_ptr().add((ch - 1) * uv_pstride).cast(),
                ]
            };

            let mut out_pic_neg = Dav1dPicture::EMPTY;
            out_pic_neg.p = params;
            out_pic_neg.seq_hdr = &raw mut seq;
            out_pic_neg.frame_hdr = &raw mut hdr;
            out_pic_neg.stride = [-y_bstride, -uv_bstride];
            // SAFETY: points to the last row of each valid test buffer for negative-stride iteration.
            out_pic_neg.data = unsafe {
                [
                    out_y_neg.as_mut_ptr().add((h - 1) * y_pstride).cast(),
                    out_u_neg.as_mut_ptr().add((ch - 1) * uv_pstride).cast(),
                    out_v_neg.as_mut_ptr().add((ch - 1) * uv_pstride).cast(),
                ]
            };

            // SAFETY: all planes are valid, disjoint, and sized for `h`/`ch` rows.
            unsafe {
                dav1d_apply_grain_16bpc(
                    &raw const dsp,
                    &raw mut out_pic_pos,
                    &raw const in_pic_pos,
                );
                dav1d_apply_grain_16bpc(
                    &raw const dsp,
                    &raw mut out_pic_neg,
                    &raw const in_pic_neg,
                );
            }

            let mut y_changed = false;
            for y in 0..h {
                for x in 0..w {
                    // SAFETY: `dav1d_apply_grain_16bpc` initialized every `(x, y)` in `0..w x 0..h`.
                    let (p, n) = unsafe {
                        (
                            out_y_pos[y * y_pstride + x].assume_init(),
                            out_y_neg[(h - 1 - y) * y_pstride + x].assume_init(),
                        )
                    };
                    assert!(p <= bitdepth_max);
                    assert_eq!(p, n, "{bpc}-bit Y mismatch at ({x}, {y})");
                    if p != in_y_pos[y * y_pstride + x] {
                        y_changed = true;
                    }
                }
            }
            assert!(y_changed, "expected {bpc}-bit grain to modify Y plane");

            for y in 0..ch {
                for x in 0..cw {
                    // SAFETY: `dav1d_apply_grain_16bpc` initialized every chroma `(x, y)` in `0..cw x 0..ch`.
                    let (up, un, vp, vn) = unsafe {
                        (
                            out_u_pos[y * uv_pstride + x].assume_init(),
                            out_u_neg[(ch - 1 - y) * uv_pstride + x].assume_init(),
                            out_v_pos[y * uv_pstride + x].assume_init(),
                            out_v_neg[(ch - 1 - y) * uv_pstride + x].assume_init(),
                        )
                    };
                    assert!(up <= bitdepth_max);
                    assert_eq!(up, un, "{bpc}-bit U mismatch at ({x}, {y})");
                    assert_eq!(vp, in_v_pos[y * uv_pstride + x]);
                    assert_eq!(
                        vp, vn,
                        "{bpc}-bit V negative-stride copy mismatch at ({x}, {y})"
                    );
                }
            }
        }
    }
}
