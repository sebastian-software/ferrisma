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

//! Thin C-ABI shim for 10/12-bit CDEF row application (`src/cdef_apply_tmpl.c`).
//!
//! All control flow, edge handling, and line selection live in `crate::cdef_apply`
//! under `#![forbid(unsafe_code)]`.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::mem::MaybeUninit;

use super::types::*;
use crate::cdef::CdefPixel;
use crate::cdef_apply::{
    self, Backup2x8Flags, CdefBackend, CdefBrowConfig, LineRef, BACKUP_2X8_UV, BACKUP_2X8_Y,
};
use crate::types::*;

struct RawCdefBackend16 {
    ptrs: [*mut pixel; 3],
    lflvl: *const Av1Filter,
    byte_stride: [isize; 2],
    y_stride: isize,
    uv_stride: isize,
    layout: Dav1dPixelLayout,
    ss_ver: i32,
    ss_hor: i32,
    have_tt: bool,
    bitdepth_max: i32,
    cdef_line: [[BitDepthPtr; 3]; 2],
    cdef_lpf_line: [BitDepthPtr; 3],
    lr_lpf_line: [BitDepthPtr; 3],
    dsp: Dav1dCdefDSPContext,
}

impl RawCdefBackend16 {
    /// Returns the block base pointer inside `self.ptrs[plane]`.
    ///
    /// # Safety
    /// Caller ensures `by_step` and `bx` lie inside the frame band for `plane`.
    #[inline]
    unsafe fn block_ptr(&self, plane: usize, by_step: usize, bx: i32) -> *mut pixel {
        if plane == 0 {
            let row_off = (by_step as isize * 8) * self.y_stride;
            // SAFETY: caller ensures `by_step` and `bx` lie inside the frame band.
            unsafe { self.ptrs[0].offset(row_off + bx as isize * 4) }
        } else {
            let row_off = (by_step as isize * (8 >> self.ss_ver) as isize) * self.uv_stride;
            let col_off = ((bx * 4) >> self.ss_hor) as isize;
            // SAFETY: caller ensures `by_step` and `bx` lie inside the chroma band.
            unsafe { self.ptrs[plane].offset(row_off + col_off) }
        }
    }

    #[inline]
    fn resolve_line(&self, plane: usize, bptr: *const pixel, line: LineRef) -> *const pixel {
        // Use `wrapping_offset` because `top`/`bot` are passed even when the
        // corresponding edge flag is clear (where the offset may lie outside
        // the line buffer and is never dereferenced).
        match line {
            LineRef::CdefLine { tf, offset } => self.cdef_line[tf][plane]
                .cast::<pixel>()
                .wrapping_offset(offset),
            LineRef::CdefLpfLine { offset } => self.cdef_lpf_line[plane]
                .cast::<pixel>()
                .wrapping_offset(offset),
            LineRef::LrLpfLine { offset } => self.lr_lpf_line[plane]
                .cast::<pixel>()
                .wrapping_offset(offset),
            LineRef::CurBlock { offset } => bptr.wrapping_offset(offset),
        }
    }
}

/// Copies 2 full stride rows as raw `MaybeUninit<pixel>` samples so uninitialized
/// alignment padding or freshly allocated line buffers are handled soundly.
///
/// # Safety
/// `src` and `dst` must be non-overlapping and valid for 2 rows spaced by `stride`
/// starting at `pos_row_off` in `src` and row `0` in `dst`.
#[inline]
unsafe fn copy_2lines(dst: *mut pixel, src: *const pixel, stride: isize, pos_row_off: isize) {
    if stride < 0 {
        let count = (-2 * stride) as usize;
        // SAFETY: negative stride places rows `pos_row_off + 1` and `pos_row_off`
        // contiguously starting at `(pos_row_off + 1) * stride`, and the
        // destination 2-line buffer starts at `dst + stride`.
        unsafe {
            core::ptr::copy_nonoverlapping(
                src.offset((pos_row_off + 1) * stride)
                    .cast::<MaybeUninit<pixel>>(),
                dst.offset(stride).cast::<MaybeUninit<pixel>>(),
                count,
            );
        }
    } else {
        let count = (2 * stride) as usize;
        // SAFETY: positive stride places rows `pos_row_off` and `pos_row_off + 1`
        // contiguously starting at `pos_row_off * stride`.
        unsafe {
            core::ptr::copy_nonoverlapping(
                src.offset(pos_row_off * stride)
                    .cast::<MaybeUninit<pixel>>(),
                dst.cast::<MaybeUninit<pixel>>(),
                count,
            );
        }
    }
}

impl CdefBackend<pixel> for RawCdefBackend16 {
    #[inline]
    fn cdef_idx(&self, sb128x: usize, sb64_idx: usize) -> i8 {
        // SAFETY: Reads only `cdef_idx[sb64_idx]` via raw field projection,
        // avoiding any `&Av1Filter` borrow over sibling 64x64 sbrow fields that
        // may be written concurrently.
        unsafe {
            let entry = self.lflvl.add(sb128x);
            core::ptr::read(&raw const (*entry).cdef_idx[sb64_idx])
        }
    }

    #[inline]
    fn noskip_row(&self, sb128x: usize, by_idx: usize) -> [u16; 2] {
        // SAFETY: Reads only `noskip_mask[by_idx]` via raw field projection,
        // avoiding any `&Av1Filter` borrow over sibling 64x64 sbrow fields that
        // may be written concurrently.
        unsafe {
            let entry = self.lflvl.add(sb128x);
            core::ptr::read(&raw const (*entry).noskip_mask[by_idx])
        }
    }

    fn backup_2lines(&mut self, tf_dst: usize, by_step: usize, sby: i32) {
        let y_src_row = (by_step as isize * 8) * self.y_stride;
        let y_dst_off = if self.have_tt {
            (sby as isize * 4) * self.y_stride
        } else {
            0
        };
        // SAFETY: `ptrs[0]` and `cdef_line[tf_dst][0]` are disjoint and valid
        // for the 2-line backup of this sbrow.
        unsafe {
            copy_2lines(
                self.cdef_line[tf_dst][0].cast::<pixel>().offset(y_dst_off),
                self.ptrs[0].offset(y_src_row),
                self.y_stride,
                6,
            );
        }

        if self.layout != DAV1D_PIXEL_LAYOUT_I400 {
            let uv_src_row = (by_step as isize * (8 >> self.ss_ver) as isize) * self.uv_stride;
            let uv_dst_off = if self.have_tt {
                (sby as isize * 8) * self.uv_stride
            } else {
                0
            };
            let pos_off = if self.layout == DAV1D_PIXEL_LAYOUT_I420 {
                2
            } else {
                6
            };
            for pl in 1..=2 {
                // SAFETY: `ptrs[pl]` and `cdef_line[tf_dst][pl]` are disjoint
                // and valid for the 2-line chroma backup of this sbrow.
                unsafe {
                    copy_2lines(
                        self.cdef_line[tf_dst][pl]
                            .cast::<pixel>()
                            .offset(uv_dst_off),
                        self.ptrs[pl].offset(uv_src_row),
                        self.uv_stride,
                        pos_off,
                    );
                }
            }
        }
    }

    fn backup_2x8(
        &self,
        dst: &mut [[[pixel; 2]; 8]; 3],
        by_step: usize,
        bx: i32,
        x_off: i32,
        flag: Backup2x8Flags,
    ) {
        if flag & BACKUP_2X8_Y != 0 {
            // SAFETY: `x_off` is `0` (with `CDEF_HAVE_LEFT`) or `8` (inside block),
            // so the 2 samples `[x_off - 2, x_off - 1]` are readable across all 8 rows.
            unsafe {
                let base = self.block_ptr(0, by_step, bx).offset(x_off as isize - 2);
                for (y, row) in dst[0].iter_mut().enumerate() {
                    let src = base.offset(y as isize * self.y_stride);
                    *row = [*src, *src.add(1)];
                }
            }
        }
        if self.layout == DAV1D_PIXEL_LAYOUT_I400 || (flag & BACKUP_2X8_UV == 0) {
            return;
        }
        let x_uv = (x_off >> self.ss_hor) as isize - 2;
        let h_uv = (8 >> self.ss_ver) as usize;
        for (idx, dst_plane) in dst[1..=2].iter_mut().enumerate() {
            let pl = idx + 1;
            // SAFETY: `x_uv` addresses 2 readable chroma samples across `h_uv` rows.
            unsafe {
                let base = self.block_ptr(pl, by_step, bx).offset(x_uv);
                for (y, row) in dst_plane[..h_uv].iter_mut().enumerate() {
                    let src = base.offset(y as isize * self.uv_stride);
                    *row = [*src, *src.add(1)];
                }
            }
        }
    }

    fn find_dir(&self, by_step: usize, bx: i32) -> (i32, u32) {
        let mut variance = 0u32;
        // SAFETY: `block_ptr(0, by_step, bx)` points to an 8x8 readable luma block.
        let dir = unsafe {
            let ptr = self.block_ptr(0, by_step, bx);
            (self.dsp.dir).expect("non-null function pointer")(
                ptr,
                self.byte_stride[0],
                &raw mut variance,
                self.bitdepth_max,
            )
        };
        (dir, variance)
    }

    fn filter_block(
        &mut self,
        plane: usize,
        fb_idx: usize,
        by_step: usize,
        bx: i32,
        left: &[[pixel; 2]; 8],
        top: LineRef,
        bot: LineRef,
        pri_strength: i32,
        sec_strength: i32,
        dir: i32,
        damping: i32,
        edges: CdefEdgeFlags,
    ) {
        let stride = self.byte_stride[usize::from(plane != 0)];
        // SAFETY: `bptr`, `left`, `top_ptr`, and `bot_ptr` satisfy the CDEF
        // DSP contract for `edges` and `fb_idx`.
        unsafe {
            let bptr = self.block_ptr(plane, by_step, bx);
            let top_ptr = self.resolve_line(plane, bptr, top);
            let bot_ptr = self.resolve_line(plane, bptr, bot);
            (self.dsp.fb[fb_idx]).expect("non-null function pointer")(
                bptr,
                stride,
                left.as_ptr(),
                top_ptr,
                bot_ptr,
                pri_strength,
                sec_strength,
                dir,
                damping,
                edges,
                self.bitdepth_max,
            );
        }
    }
}

/// Applies 10/12-bit CDEF across block rows `by_start..by_end` for superblock row `sby`.
///
/// # Safety
/// - `tc` must be a valid task context whose `f` points to the active frame
///   context; sibling fields of `*f` may be accessed concurrently by worker
///   threads, so only immutable/disjoint fields are projected via raw pointers.
/// - `p` must point to 3 plane row pointers valid for `by_start..by_end`.
/// - `lflvl` must point to `(*f).sb128w` initialized `Av1Filter` entries for
///   this superblock row.
pub unsafe extern "C" fn dav1d_cdef_brow_16bpc(
    tc: *mut Dav1dTaskContext,
    p: *const *mut pixel,
    lflvl: *const Av1Filter,
    by_start: i32,
    by_end: i32,
    sbrow_start: i32,
    sby: i32,
) {
    // SAFETY: Project only the immutable/disjoint fields needed for CDEF
    // without creating whole-struct borrows of `Dav1dFrameContext`,
    // `Dav1dContext`, or `Av1Filter`.
    let (cfg, mut backend, mut toggle) = unsafe {
        let f: *const Dav1dFrameContext = (*tc).f;
        let toggle = (*tc).top_pre_cdef_toggle;
        let frame_hdr = (*f).frame_hdr;
        let seq_hdr = (*f).seq_hdr;
        let layout = (*f).cur.p.layout;
        let byte_stride = (*f).cur.stride;
        let y_stride = pixel::px_stride(byte_stride[0]);
        let uv_stride = pixel::px_stride(byte_stride[1]);
        let have_tt = (*(*f).c).n_tc > 1;
        let sb128w = (*f).sb128w;

        let cfg = CdefBrowConfig {
            bitdepth_min_8: (*f).cur.p.bpc - 8,
            sb128w,
            bw: (*f).bw,
            bh: (*f).bh,
            cdef_damping: i32::from((*frame_hdr).cdef.damping),
            y_strength: (*frame_hdr).cdef.y_strength,
            uv_strength: (*frame_hdr).cdef.uv_strength,
            layout,
            have_tt,
            sb128: (*seq_hdr).sb128 != 0,
            resize: (*frame_hdr).width[0] != (*frame_hdr).width[1],
            y_stride,
            uv_stride,
        };

        let backend = RawCdefBackend16 {
            ptrs: [*p.add(0), *p.add(1), *p.add(2)],
            lflvl,
            byte_stride,
            y_stride,
            uv_stride,
            layout,
            ss_ver: i32::from(layout == DAV1D_PIXEL_LAYOUT_I420),
            ss_hor: i32::from(layout != DAV1D_PIXEL_LAYOUT_I444),
            have_tt,
            bitdepth_max: (*f).bitdepth_max,
            cdef_line: (*f).lf.cdef_line,
            cdef_lpf_line: (*f).lf.cdef_lpf_line,
            lr_lpf_line: (*f).lf.lr_lpf_line,
            dsp: (*(*f).dsp).b16.cdef,
        };

        (cfg, backend, toggle)
    };

    cdef_apply::cdef_brow(
        &cfg,
        &mut backend,
        &mut toggle,
        by_start,
        by_end,
        sbrow_start != 0,
        sby,
    );

    // SAFETY: `tc` is thread-local to this worker task.
    unsafe {
        (*tc).top_pre_cdef_toggle = toggle;
    }
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;
    use crate::b16::cdef_tmpl::dav1d_cdef_dsp_init_16bpc;

    #[test]
    fn dav1d_cdef_brow_16bpc_reads_only_active_lflvl_fields_and_matches_negative_stride() {
        const STRIDE: usize = 64;
        const STRIDE_BYTES: isize = (STRIDE * 2) as isize;
        const H: usize = 16;

        let mut lflvl = MaybeUninit::<Av1Filter>::uninit();
        // SAFETY: initializes only the CDEF fields read by `dav1d_cdef_brow_16bpc`.
        unsafe {
            let ptr = lflvl.as_mut_ptr();
            core::ptr::write(&raw mut (*ptr).cdef_idx[0], 0);
            core::ptr::write(&raw mut (*ptr).cdef_idx[1], -1);
            core::ptr::write(&raw mut (*ptr).noskip_mask[0], [0b1111, 0]);
            core::ptr::write(&raw mut (*ptr).noskip_mask[1], [0b1111, 0]);
        }

        let mut seed = 0xDEAD_BEEFu32;
        let mut y_pos = vec![0u16; STRIDE * H];
        for px in &mut y_pos {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *px = ((seed >> 16) & 1023) as u16;
        }
        let mut y_neg = vec![0u16; STRIDE * H];
        for y in 0..H {
            y_neg[(H - 1 - y) * STRIDE..(H - y) * STRIDE]
                .copy_from_slice(&y_pos[y * STRIDE..(y + 1) * STRIDE]);
        }

        let run_case = |plane: &mut [u16], stride_bytes: isize, row0_off: usize| {
            // SAFETY: test fixture constructs valid POD frame/task structs and plane pointers.
            unsafe {
                let mut c = crate::common::context::new_test_context();
                c.n_tc = 1;
                let mut seq_hdr = MaybeUninit::<Dav1dSequenceHeader>::zeroed().assume_init();
                seq_hdr.sb128 = 0;
                let mut frame_hdr = MaybeUninit::<Dav1dFrameHeader>::zeroed().assume_init();
                frame_hdr.cdef.damping = 5;
                frame_hdr.cdef.y_strength[0] = (8 << 2) | 2;
                frame_hdr.width = [16, 16];
                let mut dsp = MaybeUninit::<Dav1dDSPTables>::zeroed().assume_init();
                dav1d_cdef_dsp_init_16bpc(&raw mut dsp.b16.cdef);

                let mut line_buf = vec![MaybeUninit::<u16>::uninit(); STRIDE * 4];
                let (line0, line1) = if stride_bytes < 0 {
                    (
                        line_buf.as_mut_ptr().add(3 * STRIDE).cast::<u8>(),
                        line_buf.as_mut_ptr().add(STRIDE).cast::<u8>(),
                    )
                } else {
                    (
                        line_buf.as_mut_ptr().cast::<u8>(),
                        line_buf.as_mut_ptr().add(2 * STRIDE).cast::<u8>(),
                    )
                };

                let mut f = crate::common::context::new_test_frame_context();
                f.c = &*c;
                f.seq_hdr = &raw mut seq_hdr;
                f.frame_hdr = &raw mut frame_hdr;
                f.dsp = &dsp;
                f.bitdepth_max = 1023;
                f.sb128w = 1;
                f.bw = 4;
                f.bh = 4;
                f.cur.p.bpc = 10;
                f.cur.p.layout = DAV1D_PIXEL_LAYOUT_I400;
                f.cur.stride = [stride_bytes, 0];
                let null_ptr = BitDepthPtr::new(core::ptr::null_mut::<u8>());
                f.lf.cdef_line = [
                    [BitDepthPtr::new(line0), null_ptr, null_ptr],
                    [BitDepthPtr::new(line1), null_ptr, null_ptr],
                ];

                let mut tc = MaybeUninit::<Dav1dTaskContext>::zeroed().assume_init();
                tc.f = &*f;
                tc.top_pre_cdef_toggle = 0;

                let p = [
                    plane.as_mut_ptr().add(row0_off),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                ];
                dav1d_cdef_brow_16bpc(&raw mut tc, p.as_ptr(), lflvl.as_ptr(), 0, 4, 0, 0);
                assert_eq!(tc.top_pre_cdef_toggle, 0);
            }
        };

        run_case(&mut y_pos, STRIDE_BYTES, 0);
        run_case(&mut y_neg, -STRIDE_BYTES, (H - 1) * STRIDE);

        for y in 0..H {
            assert_eq!(
                &y_pos[y * STRIDE..y * STRIDE + 16],
                &y_neg[(H - 1 - y) * STRIDE..(H - 1 - y) * STRIDE + 16]
            );
        }
    }
}
