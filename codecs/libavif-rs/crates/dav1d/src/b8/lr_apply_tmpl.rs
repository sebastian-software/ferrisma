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

//! Thin C-ABI shim for 8-bit loop-restoration row application (`src/lr_apply_tmpl.c`).
//!
//! All unit traversal, parameter setup, and stripe scheduling live in `crate::lr_apply`
//! under `#![forbid(unsafe_code)]`.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use super::types::*;
use crate::looprestoration::LrPixel;
use crate::lr_apply::{self, LrBackend, LrFilterParams, LrSbrowConfig, RestorationUnit};
use crate::types::*;

struct RawLrBackend8 {
    dst: [*mut pixel; 3],
    byte_stride: [isize; 2],
    px_stride: [isize; 2],
    lr_mask: *const Av1Restoration,
    lr_lpf_line: [BitDepthPtr; 3],
    dsp: Dav1dLoopRestorationDSPContext,
}

impl LrBackend<pixel> for RawLrBackend8 {
    #[inline]
    fn lr_unit(&self, sb: usize, plane: usize, unit: usize) -> RestorationUnit {
        // SAFETY: Project directly to the single `Av1RestorationUnit` entry and
        // read `type_0` first via `&raw const` so uninitialized fields of
        // `DAV1D_RESTORATION_NONE` and sibling units written concurrently by
        // 64x64 superblock reconstruction are never touched.
        unsafe {
            let entry = self.lr_mask.add(sb);
            let unit_ptr = &raw const (*entry).lr[plane][unit];
            let type_0 = core::ptr::read(&raw const (*unit_ptr).type_0);
            if u32::from(type_0) == DAV1D_RESTORATION_NONE {
                RestorationUnit::None
            } else if u32::from(type_0) == DAV1D_RESTORATION_WIENER {
                let filter_h = core::ptr::read(&raw const (*unit_ptr).filter_h);
                let filter_v = core::ptr::read(&raw const (*unit_ptr).filter_v);
                RestorationUnit::Wiener { filter_h, filter_v }
            } else {
                assert!(u32::from(type_0) >= DAV1D_RESTORATION_SGRPROJ);
                let sgr_idx = (u32::from(type_0) - DAV1D_RESTORATION_SGRPROJ) as u8;
                let sgr_weights = core::ptr::read(&raw const (*unit_ptr).sgr_weights);
                RestorationUnit::Sgrproj {
                    sgr_idx,
                    sgr_weights,
                }
            }
        }
    }

    fn backup_4xu(&self, plane: usize, row_offset: isize, x_offset: isize, dst: &mut [[pixel; 4]]) {
        let px_stride = self.px_stride[usize::from(plane != 0)];
        // SAFETY: `dst.len()` rows of 4 samples starting at `(row_offset, x_offset)`
        // lie within the restored superblock row of `self.dst[plane]`.
        unsafe {
            let base = self.dst[plane].offset(row_offset * px_stride + x_offset);
            for (y, out) in dst.iter_mut().enumerate() {
                let src = base.offset(y as isize * px_stride);
                *out = [*src, *src.add(1), *src.add(2), *src.add(3)];
            }
        }
    }

    fn apply_stripe(
        &mut self,
        plane: usize,
        p_row_offset: isize,
        x: i32,
        left: &[[pixel; 4]],
        lpf_row_offset: isize,
        unit_w: i32,
        stripe_h: i32,
        params: LrFilterParams,
        edges: LrEdgeFlags,
    ) {
        let chroma = usize::from(plane != 0);
        let byte_stride = self.byte_stride[chroma];
        let px_stride = self.px_stride[chroma];

        let (lr_fn, raw_params) = match params {
            LrFilterParams::Wiener { tap_idx, filter } => {
                (self.dsp.wiener[tap_idx], LooprestorationParams { filter })
            }
            LrFilterParams::Sgr {
                mode_idx,
                s0,
                s1,
                w0,
                w1,
            } => (
                self.dsp.sgr[mode_idx],
                LooprestorationParams {
                    sgr: LooprestorationParamsSgr { s0, s1, w0, w1 },
                },
            ),
        };

        // SAFETY: `p` lies in-bounds of the stripe; `lpf` uses `wrapping_offset`
        // because `lpf_row_offset == -4` when `sby == 0 && have_tt` (with
        // `LR_HAVE_TOP` clear so only `lpf + 6 * px_stride` is read).
        unsafe {
            let p = self.dst[plane].offset(p_row_offset * px_stride + x as isize);
            let lpf = self.lr_lpf_line[plane]
                .cast::<pixel>()
                .wrapping_offset(lpf_row_offset * px_stride + x as isize);
            lr_fn.expect("non-null function pointer")(
                p,
                byte_stride,
                left.as_ptr(),
                lpf,
                unit_w,
                stripe_h,
                &raw const raw_params,
                edges,
            );
        }
    }
}

/// Applies 8-bit loop restoration for superblock row `sby`.
///
/// # Safety
/// - `f` must point to the active frame context; sibling fields may be mutated
///   concurrently by worker threads, so only immutable/disjoint fields are
///   projected via raw pointers.
/// - `dst` must point to 3 plane row pointers valid for superblock row `sby`.
pub unsafe extern "C" fn dav1d_lr_sbrow_8bpc(
    f: *mut Dav1dFrameContext,
    dst: *const *mut pixel,
    sby: i32,
) {
    // SAFETY: Project only immutable/disjoint fields from `*f` without creating
    // whole-struct borrows of `Dav1dFrameContext` or `Dav1dContext`.
    let (cfg, mut backend) = unsafe {
        let byte_stride = (*f).sr_cur.p.stride;
        let px_stride = [
            pixel::px_stride(byte_stride[0]),
            pixel::px_stride(byte_stride[1]),
        ];
        let p_params = (*f).sr_cur.p.p;
        let sr_sb128w = (*f).sr_sb128w;

        let cfg = LrSbrowConfig {
            restore_planes: (*f).lf.restore_planes,
            layout: p_params.layout,
            w: p_params.w,
            h: p_params.h,
            sbh: (*f).sbh,
            sr_sb128w,
            sb128: (*(*f).seq_hdr).sb128 != 0,
            have_tt: (*(*f).c).n_tc > 1,
            unit_size_log2: (*(*f).frame_hdr).restoration.unit_size,
        };

        let backend = RawLrBackend8 {
            dst: [*dst.add(0), *dst.add(1), *dst.add(2)],
            byte_stride,
            px_stride,
            lr_mask: (*f).lf.lr_mask,
            lr_lpf_line: (*f).lf.lr_lpf_line,
            dsp: (*(*f).dsp).b8.lr,
        };

        (cfg, backend)
    };

    lr_apply::lr_sbrow(&cfg, &mut backend, sby);
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;
    use crate::b8::looprestoration_tmpl::dav1d_loop_restoration_dsp_init_8bpc;

    #[test]
    fn dav1d_lr_sbrow_8bpc_handles_uninit_none_unit_and_negative_stride() {
        const W: usize = 128;
        const H: usize = 16;
        const STRIDE: usize = 160;

        // Allocate `Av1Restoration` completely uninitialized (like `malloc`),
        // writing only `type_0` for `DAV1D_RESTORATION_NONE` and only
        // `type_0` + `filter_h`/`filter_v` for `DAV1D_RESTORATION_WIENER`.
        let mut lr_mask = MaybeUninit::<Av1Restoration>::uninit();
        // SAFETY: initializes only the unit fields read for NONE and WIENER units.
        unsafe {
            let base = lr_mask.as_mut_ptr();
            let u0 = &raw mut (*base).lr[0][0];
            core::ptr::write(&raw mut (*u0).type_0, DAV1D_RESTORATION_NONE as u8);
            let u1 = &raw mut (*base).lr[0][1];
            core::ptr::write(&raw mut (*u1).type_0, DAV1D_RESTORATION_WIENER as u8);
            core::ptr::write(&raw mut (*u1).filter_h, [3, -7, 15]);
            core::ptr::write(&raw mut (*u1).filter_v, [2, -5, 19]);
        }

        let mut seed = 0x1357_2468u32;
        let mut src_pos = vec![0u8; STRIDE * H];
        for px in &mut src_pos {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *px = (seed >> 24) as u8;
        }
        let mut src_neg = vec![0u8; STRIDE * H];
        for y in 0..H {
            src_neg[(H - 1 - y) * STRIDE..(H - y) * STRIDE]
                .copy_from_slice(&src_pos[y * STRIDE..(y + 1) * STRIDE]);
        }

        let mut run_case = |plane: &mut [u8], stride_bytes: isize, row0_off: usize| {
            // SAFETY: test fixture builds valid POD structs and plane pointers for one sbrow.
            unsafe {
                let mut c = crate::common::context::new_test_context();
                c.n_tc = 1;
                let mut seq_hdr = MaybeUninit::<Dav1dSequenceHeader>::zeroed().assume_init();
                seq_hdr.sb128 = 1;
                let mut frame_hdr = MaybeUninit::<Dav1dFrameHeader>::zeroed().assume_init();
                frame_hdr.restoration.unit_size = [6, 6];
                let mut dsp = MaybeUninit::<Dav1dDSPTables>::zeroed().assume_init();
                dav1d_loop_restoration_dsp_init_8bpc(&raw mut dsp.b8.lr, 8);
                let mut lpf_buf = vec![0u8; STRIDE * 12];
                let lpf_base = if stride_bytes < 0 {
                    lpf_buf.as_mut_ptr().add(11 * STRIDE)
                } else {
                    lpf_buf.as_mut_ptr()
                };

                let mut f = crate::common::context::new_test_frame_context();
                f.c = &*c;
                f.seq_hdr = &raw mut seq_hdr;
                f.frame_hdr = &raw mut frame_hdr;
                f.dsp = &dsp;
                f.sbh = 1;
                f.sr_sb128w = 1;
                f.sr_cur.p.p.w = W as i32;
                f.sr_cur.p.p.h = H as i32;
                f.sr_cur.p.p.layout = DAV1D_PIXEL_LAYOUT_I420;
                f.sr_cur.p.stride = [stride_bytes, stride_bytes];
                f.lf.restore_planes = LR_RESTORE_Y as i32;
                f.lf.lr_mask = lr_mask.as_mut_ptr();
                let null_ptr = BitDepthPtr::new(core::ptr::null_mut::<u8>());
                f.lf.lr_lpf_line = [BitDepthPtr::new(lpf_base), null_ptr, null_ptr];

                let dst_ptrs = [
                    plane.as_mut_ptr().add(row0_off),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                ];
                dav1d_lr_sbrow_8bpc(&raw mut *f, dst_ptrs.as_ptr(), 0);
            }
        };

        let before_pos = src_pos.clone();
        run_case(&mut src_pos, STRIDE as isize, 0);
        run_case(&mut src_neg, -(STRIDE as isize), (H - 1) * STRIDE);

        for y in 0..H {
            // Unit 0 (x in 0..64) was DAV1D_RESTORATION_NONE => unchanged.
            assert_eq!(
                &src_pos[y * STRIDE..y * STRIDE + 64],
                &before_pos[y * STRIDE..y * STRIDE + 64]
            );
            // Positive and negative stride results match across the full row.
            assert_eq!(
                &src_pos[y * STRIDE..y * STRIDE + W],
                &src_neg[(H - 1 - y) * STRIDE..(H - 1 - y) * STRIDE + W]
            );
        }
    }
}
