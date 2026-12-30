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

//! Thin C-signature shims for 10/12-bit loopfilter application (`lf_apply_tmpl.c`).
//!
//! All geometry, mask clamping, and backup logic lives in safe generic Rust in
//! [`crate::lf_apply`].

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use super::types::*;
use crate::lf_apply::{
    backup_lpf, copy_lpf, loopfilter_sbrow_cols, loopfilter_sbrow_rows, CopyLpfParams,
    LfMaskAccess, LoopFilterColsDispatch, LoopFilterRowsDispatch, LpfBackupTarget, SbrowParams,
    TileEdgeSource,
};
use crate::types::*;

#[inline(always)]
fn pxstride(byte_stride: isize) -> isize {
    assert!(byte_stride & 1 == 0, "odd byte stride for 16-bit plane");
    byte_stride >> 1
}

struct RawBackupTarget16 {
    dst: *mut pixel,
    dst_byte_stride: isize,
    dst_px_stride: isize,
    src: *const pixel,
    src_byte_stride: isize,
    src_px_stride: isize,
    resize_fn: resize_fn,
    bitdepth_max: i32,
}

impl LpfBackupTarget for RawBackupTarget16 {
    #[inline(always)]
    fn copy_from_src(&mut self, dst_row: isize, src_row: isize, len: usize) {
        // SAFETY: Both pointers stay within the caller's validated plane/backup
        // buffers for positive and negative strides, and backup and picture
        // allocations do not overlap.
        unsafe {
            core::ptr::copy_nonoverlapping(
                self.src.offset(src_row * self.src_px_stride),
                self.dst.offset(dst_row * self.dst_px_stride),
                len,
            );
        }
    }

    #[inline(always)]
    fn copy_within_dst(&mut self, to_dst_row: isize, from_dst_row: isize, len: usize) {
        debug_assert_ne!(to_dst_row, from_dst_row);
        // SAFETY: Distinct rows within the backup buffer are non-overlapping
        // and `from_dst_row` was already initialized by an earlier write.
        unsafe {
            core::ptr::copy_nonoverlapping(
                self.dst.offset(from_dst_row * self.dst_px_stride),
                self.dst.offset(to_dst_row * self.dst_px_stride),
                len,
            );
        }
    }

    #[inline(always)]
    fn resize_from_src(
        &mut self,
        dst_row: isize,
        src_row: isize,
        dst_w: i32,
        n_lines: i32,
        src_w: i32,
        resize_step: i32,
        resize_start: i32,
    ) {
        // SAFETY: `resize_fn` is initialized on the DSP table and expects byte
        // strides with `u16` pixel pointers.
        unsafe {
            self.resize_fn.expect("non-null function pointer")(
                self.dst.offset(dst_row * self.dst_px_stride),
                self.dst_byte_stride,
                self.src.offset(src_row * self.src_px_stride),
                self.src_byte_stride,
                dst_w,
                n_lines,
                src_w,
                resize_step,
                resize_start,
                self.bitdepth_max,
            );
        }
    }
}

struct RawMaskAccess {
    lflvl: *mut Av1Filter,
}

impl LfMaskAccess for RawMaskAccess {
    #[inline(always)]
    fn get_y(&self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize) -> u16 {
        // SAFETY: Projects only the single `u16` slot for the current sbrow
        // without creating a whole-struct `&Av1Filter` borrow.
        unsafe { *(&raw const (*self.lflvl.add(sb)).filter_y[dir][pos][lvl][sidx]) }
    }

    #[inline(always)]
    fn set_y(&mut self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize, val: u16) {
        // SAFETY: Exclusive write to the current sbrow's `u16` slot.
        unsafe { *(&raw mut (*self.lflvl.add(sb)).filter_y[dir][pos][lvl][sidx]) = val }
    }

    #[inline(always)]
    fn get_uv(&self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize) -> u16 {
        // SAFETY: Same single-slot projection as `get_y`.
        unsafe { *(&raw const (*self.lflvl.add(sb)).filter_uv[dir][pos][lvl][sidx]) }
    }

    #[inline(always)]
    fn set_uv(&mut self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize, val: u16) {
        // SAFETY: Same single-slot projection as `set_y`.
        unsafe { *(&raw mut (*self.lflvl.add(sb)).filter_uv[dir][pos][lvl][sidx]) = val }
    }
}

struct RawTileEdges {
    col_start_sb: *const u16,
    right_y: *const u8,
    right_uv: *const u8,
    prev_tile_row_a: *const BlockContext,
}

impl TileEdgeSource for RawTileEdges {
    #[inline(always)]
    fn col_start_sb(&self, tile_col: usize) -> i32 {
        // SAFETY: `tile_col <= tiling.cols < 65`.
        unsafe { i32::from(*self.col_start_sb.add(tile_col)) }
    }

    #[inline(always)]
    fn right_edge_y(
        &self,
        prev_tile_col: usize,
        sby_row_off: usize,
        halign: usize,
        len: usize,
    ) -> &[u8] {
        // SAFETY: Slices only the exact `len` bytes belonging to `sby` of the
        // completed `prev_tile_col`.
        unsafe {
            core::slice::from_raw_parts(self.right_y.add(prev_tile_col * halign + sby_row_off), len)
        }
    }

    #[inline(always)]
    fn right_edge_uv(
        &self,
        prev_tile_col: usize,
        sby_row_off: usize,
        halign_uv: usize,
        len: usize,
    ) -> &[u8] {
        // SAFETY: Slices only the exact `len` bytes belonging to `sby` of the
        // completed `prev_tile_col`.
        unsafe {
            core::slice::from_raw_parts(
                self.right_uv.add(prev_tile_col * halign_uv + sby_row_off),
                len,
            )
        }
    }

    #[inline(always)]
    fn prev_tile_row_y(&self, sb: usize, w: usize) -> &[u8] {
        // SAFETY: Previous tile row is complete; projects only `tx_lpf_y[..w]`.
        unsafe {
            core::slice::from_raw_parts(
                (&raw const (*self.prev_tile_row_a.add(sb)).tx_lpf_y).cast::<u8>(),
                w,
            )
        }
    }

    #[inline(always)]
    fn prev_tile_row_uv(&self, sb: usize, cw: usize) -> &[u8] {
        // SAFETY: Previous tile row is complete; projects only `tx_lpf_uv[..cw]`.
        unsafe {
            core::slice::from_raw_parts(
                (&raw const (*self.prev_tile_row_a.add(sb)).tx_lpf_uv).cast::<u8>(),
                cw,
            )
        }
    }
}

struct RawDispatch16 {
    lpf_y: loopfilter_sb_fn,
    lpf_uv: loopfilter_sb_fn,
    p: [*mut pixel; 3],
    byte_stride_y: isize,
    byte_stride_uv: isize,
    px_stride_y: isize,
    px_stride_uv: isize,
    level_y: *const [u8; 4],
    level_uv: *const [u8; 4],
    b4_stride: isize,
    lim_lut: *const Av1FilterLUT,
    ss_hor: i32,
    bitdepth_max: i32,
}

impl LoopFilterColsDispatch for RawDispatch16 {
    #[inline(always)]
    fn filter_col_y(&mut self, sb: usize, x: i32, hmask: &[u32; 4], h: i32) {
        // SAFETY: Passes byte-offset `+0` of `lf.level` (channel 0) and exact
        // `isize` pixel offsets into `p[0]` to the initialized DSP kernel.
        unsafe {
            let dst = self.p[0].offset((sb as isize) * 128 + (x as isize) * 4);
            let lvl = self
                .level_y
                .offset((sb as isize) * 32 + (x as isize))
                .cast::<u8>()
                .cast::<[u8; 4]>();
            self.lpf_y.expect("non-null function pointer")(
                dst,
                self.byte_stride_y,
                hmask.as_ptr(),
                lvl,
                self.b4_stride,
                self.lim_lut,
                h,
                self.bitdepth_max,
            );
        }
    }

    #[inline(always)]
    fn filter_col_uv(&mut self, sb: usize, x: i32, hmask: &[u32; 3], h: i32) {
        // SAFETY: Passes byte-offset `+2` (U) and `+3` (V) of `lf.level`
        // without creating `&[u8; 4]`, preserving issue #573 race freedom.
        unsafe {
            let uv_off = (sb as isize) * (128isize >> self.ss_hor) + (x as isize) * 4;
            let lvl_base = self
                .level_uv
                .offset((sb as isize) * (32isize >> self.ss_hor) + (x as isize))
                .cast::<u8>();
            let lpf = self.lpf_uv.expect("non-null function pointer");
            lpf(
                self.p[1].offset(uv_off),
                self.byte_stride_uv,
                hmask.as_ptr(),
                lvl_base.add(2).cast::<[u8; 4]>(),
                self.b4_stride,
                self.lim_lut,
                h,
                self.bitdepth_max,
            );
            lpf(
                self.p[2].offset(uv_off),
                self.byte_stride_uv,
                hmask.as_ptr(),
                lvl_base.add(3).cast::<[u8; 4]>(),
                self.b4_stride,
                self.lim_lut,
                h,
                self.bitdepth_max,
            );
        }
    }
}

impl LoopFilterRowsDispatch for RawDispatch16 {
    #[inline(always)]
    fn filter_row_y(&mut self, sb: usize, rel_y: i32, vmask: &[u32; 4], w: i32) {
        // SAFETY: Passes byte-offset `+1` of `lf.level` (channel 1) and exact
        // `isize` row offsets (handling negative `px_stride_y`) to the DSP kernel.
        unsafe {
            let dst =
                self.p[0].offset((sb as isize) * 128 + (rel_y as isize) * 4 * self.px_stride_y);
            let lvl = self
                .level_y
                .offset((sb as isize) * 32 + (rel_y as isize) * self.b4_stride)
                .cast::<u8>()
                .add(1)
                .cast::<[u8; 4]>();
            self.lpf_y.expect("non-null function pointer")(
                dst,
                self.byte_stride_y,
                vmask.as_ptr(),
                lvl,
                self.b4_stride,
                self.lim_lut,
                w,
                self.bitdepth_max,
            );
        }
    }

    #[inline(always)]
    fn filter_row_uv(&mut self, sb: usize, rel_y: i32, vmask: &[u32; 3], w: i32) {
        // SAFETY: Passes byte-offset `+2` (U) and `+3` (V) of `lf.level` and
        // exact `isize` row offsets (handling negative `px_stride_uv`).
        unsafe {
            let uv_off = (sb as isize) * (128isize >> self.ss_hor)
                + (rel_y as isize) * 4 * self.px_stride_uv;
            let lvl_base = self
                .level_uv
                .offset(
                    (sb as isize) * (32isize >> self.ss_hor) + (rel_y as isize) * self.b4_stride,
                )
                .cast::<u8>();
            let lpf = self.lpf_uv.expect("non-null function pointer");
            lpf(
                self.p[1].offset(uv_off),
                self.byte_stride_uv,
                vmask.as_ptr(),
                lvl_base.add(2).cast::<[u8; 4]>(),
                self.b4_stride,
                self.lim_lut,
                w,
                self.bitdepth_max,
            );
            lpf(
                self.p[2].offset(uv_off),
                self.byte_stride_uv,
                vmask.as_ptr(),
                lvl_base.add(3).cast::<[u8; 4]>(),
                self.b4_stride,
                self.lim_lut,
                w,
                self.bitdepth_max,
            );
        }
    }
}

/// Backs up post-deblock lines for CDEF / loop restoration at 10/12 bpc.
///
/// # Safety
/// `f` must point to a valid `Dav1dFrameContext` for the active frame, and `src`
/// must hold 3 plane pointers covering `sby` (only active planes are dereferenced).
pub unsafe extern "C" fn dav1d_copy_lpf_16bpc(
    f: *mut Dav1dFrameContext,
    src: *const *mut pixel,
    sby: i32,
) {
    let f_const: *const Dav1dFrameContext = f;
    // SAFETY: `f_const` points to a live frame context with initialized headers, DSP table,
    // and immutable frame geometry for this superblock row.
    let (params, src_strides, lr_strides, resize_fn, bitdepth_max) = unsafe {
        (
            CopyLpfParams {
                n_tc: (*(*f_const).c).n_tc,
                super_res_enabled: (*(*f_const).frame_hdr).super_res.enabled != 0,
                width0: (*(*f_const).frame_hdr).width[0],
                width1: (*(*f_const).frame_hdr).width[1],
                resize_step: (*f_const).resize_step,
                resize_start: (*f_const).resize_start,
                sb128: i32::from((*(*f_const).seq_hdr).sb128),
                cdef: (*(*f_const).seq_hdr).cdef != 0,
                restore_planes: (*f_const).lf.restore_planes,
                cur_h: (*f_const).cur.p.h,
                bw: (*f_const).bw,
                cur_layout: (*f_const).cur.p.layout,
                sr_layout: (*f_const).sr_cur.p.p.layout,
                sby,
            },
            (*f_const).cur.stride,
            (*f_const).sr_cur.p.stride,
            (*(*f_const).dsp).b16.mc.resize,
            (*f_const).bitdepth_max,
        )
    };

    copy_lpf(params, |plane, lr_backup, dst_base_row, backup_params| {
        let stride_idx = usize::from(plane != 0);
        let src_byte_stride = src_strides[stride_idx];
        let src_px_stride = pxstride(src_byte_stride);
        // SAFETY: `plane < 3` is active for this frame's layout, and `dst_base_row` stays
        // within the allocated `lr_lpf_line` / `cdef_lpf_line` backup buffer.
        let (dst_ptr, dst_byte_stride, dst_px_stride, src_ptr) = unsafe {
            let (dst_ptr, dst_byte_stride, dst_px_stride) = if lr_backup {
                let bs = lr_strides[stride_idx];
                let ps = pxstride(bs);
                (
                    (*f_const).lf.lr_lpf_line[plane]
                        .cast::<pixel>()
                        .offset(dst_base_row * ps),
                    bs,
                    ps,
                )
            } else {
                (
                    (*f_const).lf.cdef_lpf_line[plane]
                        .cast::<pixel>()
                        .offset(dst_base_row * src_px_stride),
                    src_byte_stride,
                    src_px_stride,
                )
            };
            (dst_ptr, dst_byte_stride, dst_px_stride, *src.add(plane))
        };
        let mut target = RawBackupTarget16 {
            dst: dst_ptr,
            dst_byte_stride,
            dst_px_stride,
            src: src_ptr,
            src_byte_stride,
            src_px_stride,
            resize_fn,
            bitdepth_max,
        };
        backup_lpf(&mut target, backup_params);
    });
}

/// Filters vertical (column) edges across superblock row `sby` at 10/12 bpc.
///
/// # Safety
/// `f`, `p`, and `lflvl` must be valid for superblock row `sby` with exclusive
/// access to the vertical filter masks and plane rows being filtered.
pub unsafe extern "C" fn dav1d_loopfilter_sbrow_cols_16bpc(
    f: *const Dav1dFrameContext,
    p: *const *mut pixel,
    lflvl: *mut Av1Filter,
    sby: i32,
    start_of_tile_row: i32,
) {
    // SAFETY: `f` and `p` point to a live frame context and 3 plane pointers for `sby`.
    let (params, edges, mut dispatch) = unsafe {
        let params = SbrowParams {
            sb128: (*(*f).seq_hdr).sb128 != 0,
            bw: (*f).bw,
            bh: (*f).bh,
            w4: (*f).w4,
            h4: (*f).h4,
            sb128w: (*f).sb128w,
            layout: (*f).cur.p.layout,
            level_u: (*(*f).frame_hdr).loopfilter.level_u,
            level_v: (*(*f).frame_hdr).loopfilter.level_v,
            sby,
        };
        let is_sb64 = i32::from(!params.sb128);
        let sbsz = 32 >> is_sb64;
        let ss_ver = i32::from(params.layout == DAV1D_PIXEL_LAYOUT_I420);
        let ss_hor = i32::from(params.layout != DAV1D_PIXEL_LAYOUT_I444);

        let prev_tile_row_a = if start_of_tile_row != 0 {
            (*f).a
                .offset((params.sb128w as isize) * ((start_of_tile_row - 1) as isize))
        } else {
            core::ptr::null()
        };
        let edges = RawTileEdges {
            col_start_sb: (&raw const (*(*f).frame_hdr).tiling.col_start_sb).cast::<u16>(),
            right_y: (*f).lf.tx_lpf_right_edge[0],
            right_uv: (*f).lf.tx_lpf_right_edge[1],
            prev_tile_row_a,
        };
        let b4_stride = (*f).b4_stride;
        let byte_stride_y = (*f).cur.stride[0];
        let byte_stride_uv = (*f).cur.stride[1];
        let dispatch = RawDispatch16 {
            lpf_y: (*(*f).dsp).b16.lf.loop_filter_sb[0][0],
            lpf_uv: (*(*f).dsp).b16.lf.loop_filter_sb[1][0],
            p: [*p.add(0), *p.add(1), *p.add(2)],
            byte_stride_y,
            byte_stride_uv,
            px_stride_y: pxstride(byte_stride_y),
            px_stride_uv: pxstride(byte_stride_uv),
            level_y: (*f)
                .lf
                .level
                .offset(b4_stride * (sby as isize) * (sbsz as isize)),
            level_uv: (*f)
                .lf
                .level
                .offset(b4_stride * (((sby * sbsz) >> ss_ver) as isize)),
            b4_stride,
            lim_lut: &raw const (*f).lf.lim_lut,
            ss_hor,
            bitdepth_max: (*f).bitdepth_max,
        };
        (params, edges, dispatch)
    };
    let mut masks = RawMaskAccess { lflvl };
    loopfilter_sbrow_cols(params, start_of_tile_row, &mut masks, &edges, &mut dispatch);
}

/// Filters horizontal (row) edges across superblock row `sby` at 10/12 bpc.
///
/// # Safety
/// `f`, `p`, and `lflvl` must be valid for superblock row `sby` with exclusive
/// access to the plane rows being filtered.
pub unsafe extern "C" fn dav1d_loopfilter_sbrow_rows_16bpc(
    f: *const Dav1dFrameContext,
    p: *const *mut pixel,
    lflvl: *mut Av1Filter,
    sby: i32,
) {
    // SAFETY: `f` and `p` point to a live frame context and 3 plane pointers for `sby`.
    let (params, mut dispatch) = unsafe {
        let params = SbrowParams {
            sb128: (*(*f).seq_hdr).sb128 != 0,
            bw: (*f).bw,
            bh: (*f).bh,
            w4: (*f).w4,
            h4: (*f).h4,
            sb128w: (*f).sb128w,
            layout: (*f).cur.p.layout,
            level_u: (*(*f).frame_hdr).loopfilter.level_u,
            level_v: (*(*f).frame_hdr).loopfilter.level_v,
            sby,
        };
        let is_sb64 = i32::from(!params.sb128);
        let sbsz = 32 >> is_sb64;
        let ss_ver = i32::from(params.layout == DAV1D_PIXEL_LAYOUT_I420);
        let ss_hor = i32::from(params.layout != DAV1D_PIXEL_LAYOUT_I444);

        let b4_stride = (*f).b4_stride;
        let byte_stride_y = (*f).cur.stride[0];
        let byte_stride_uv = (*f).cur.stride[1];
        let dispatch = RawDispatch16 {
            lpf_y: (*(*f).dsp).b16.lf.loop_filter_sb[0][1],
            lpf_uv: (*(*f).dsp).b16.lf.loop_filter_sb[1][1],
            p: [*p.add(0), *p.add(1), *p.add(2)],
            byte_stride_y,
            byte_stride_uv,
            px_stride_y: pxstride(byte_stride_y),
            px_stride_uv: pxstride(byte_stride_uv),
            level_y: (*f)
                .lf
                .level
                .offset(b4_stride * (sby as isize) * (sbsz as isize)),
            level_uv: (*f)
                .lf
                .level
                .offset(b4_stride * (((sby * sbsz) >> ss_ver) as isize)),
            b4_stride,
            lim_lut: &raw const (*f).lf.lim_lut,
            ss_hor,
            bitdepth_max: (*f).bitdepth_max,
        };
        (params, dispatch)
    };
    let masks = RawMaskAccess { lflvl };
    loopfilter_sbrow_rows(params, &masks, &mut dispatch);
}
