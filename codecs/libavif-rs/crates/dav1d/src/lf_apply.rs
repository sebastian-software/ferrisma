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

//! Safe, bit-depth-generic loopfilter application and post-deblock line backup.
//!
//! Shared implementation of upstream's `src/lf_apply_tmpl.c` for both 8-bit
//! (`u8`) and 10/12-bit (`u16`) samples. The C-signature entry points live in
//! `b8/lf_apply_tmpl.rs` and `b16/lf_apply_tmpl.rs`.

#![forbid(unsafe_code)]

use crate::types::{
    Dav1dPixelLayout, DAV1D_PIXEL_LAYOUT_I400, DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I444,
    LR_RESTORE_U, LR_RESTORE_V, LR_RESTORE_Y,
};

/// Row-granular backup target used by [`backup_lpf`] and [`copy_lpf`].
///
/// Row indices are signed offsets relative to the caller's backup-buffer origin
/// (`dst_row`) and source superblock-row origin (`src_row`), allowing the thin
/// unsafe shims to handle both positive and negative picture strides and
/// uninitialized destination backup buffers without forming invalid slices.
pub(crate) trait LpfBackupTarget {
    /// Copies `len` samples from `src_row` (in the source picture) to `dst_row`
    /// (in the backup buffer).
    fn copy_from_src(&mut self, dst_row: isize, src_row: isize, len: usize);

    /// Copies `len` already-written samples from `from_dst_row` to `to_dst_row`
    /// within the backup buffer (`from_dst_row != to_dst_row`).
    fn copy_within_dst(&mut self, to_dst_row: isize, from_dst_row: isize, len: usize);

    /// Runs super-resolution horizontal resize from `src_row` into `dst_row`
    /// for `n_lines` rows.
    fn resize_from_src(
        &mut self,
        dst_row: isize,
        src_row: isize,
        dst_w: i32,
        n_lines: i32,
        src_w: i32,
        resize_step: i32,
        resize_start: i32,
    );
}

/// Geometry and mode parameters for [`backup_lpf`].
#[derive(Clone, Copy)]
pub(crate) struct BackupLpfParams {
    pub n_tc: u32,
    pub super_res_enabled: bool,
    pub width0: i32,
    pub width1: i32,
    pub resize_step: i32,
    pub resize_start: i32,
    pub ss_ver: i32,
    pub ss_hor: i32,
    pub sb128: i32,
    pub row: i32,
    pub row_h: i32,
    pub src_w: i32,
    pub h: i32,
    pub lr_backup: bool,
    /// Signed row offset applied to `src` before entering `backup_lpf`
    /// (`-offset` for Y, `-offset_uv` for UV).
    pub src_origin_row: isize,
}

/// Copies (or super-res resizes) the 4-line boundary stripes needed by CDEF and
/// loop restoration after horizontal+vertical deblocking of a superblock row.
pub(crate) fn backup_lpf(target: &mut impl LpfBackupTarget, params: BackupLpfParams) {
    let BackupLpfParams {
        n_tc,
        super_res_enabled,
        width0,
        width1,
        resize_step,
        resize_start,
        ss_ver,
        ss_hor,
        sb128,
        mut row,
        row_h,
        src_w,
        h,
        lr_backup,
        src_origin_row,
    } = params;

    let cdef_backup = i32::from(!lr_backup);
    let dst_w = if super_res_enabled {
        (width1 + ss_hor) >> ss_hor
    } else {
        src_w
    };
    let mut stripe_h = ((64 << (cdef_backup & sb128)) - 8 * i32::from(row == 0)) >> ss_ver;
    let mut src_row = src_origin_row + (stripe_h - 2) as isize;
    let mut dst_row: isize = 0;

    if n_tc == 1 {
        if row != 0 {
            let top = 4isize << sb128;
            for k in 0..4isize {
                target.copy_within_dst(k, top + k, dst_w as usize);
            }
        }
        dst_row += 4;
    }

    if lr_backup && width0 != width1 {
        while row + stripe_h <= row_h {
            let n_lines = 4 - i32::from(row + stripe_h + 1 == h);
            target.resize_from_src(
                dst_row,
                src_row,
                dst_w,
                n_lines,
                src_w,
                resize_step,
                resize_start,
            );
            row += stripe_h;
            stripe_h = 64 >> ss_ver;
            src_row += stripe_h as isize;
            dst_row += n_lines as isize;
            if n_lines == 3 {
                target.copy_within_dst(dst_row, dst_row - 1, dst_w as usize);
                dst_row += 1;
            }
        }
    } else {
        while row + stripe_h <= row_h {
            let n_lines = 4 - i32::from(row + stripe_h + 1 == h);
            for i in 0..4 {
                if i == n_lines {
                    target.copy_within_dst(dst_row, dst_row - 1, src_w as usize);
                } else {
                    target.copy_from_src(dst_row, src_row, src_w as usize);
                }
                dst_row += 1;
                src_row += 1;
            }
            row += stripe_h;
            stripe_h = 64 >> ss_ver;
            src_row += (stripe_h - 4) as isize;
        }
    }
}

/// Frame-level parameters for [`copy_lpf`].
#[derive(Clone, Copy)]
pub(crate) struct CopyLpfParams {
    pub n_tc: u32,
    pub super_res_enabled: bool,
    pub width0: i32,
    pub width1: i32,
    pub resize_step: [i32; 2],
    pub resize_start: [i32; 2],
    pub sb128: i32,
    pub cdef: bool,
    pub restore_planes: i32,
    pub cur_h: i32,
    pub bw: i32,
    pub cur_layout: Dav1dPixelLayout,
    pub sr_layout: Dav1dPixelLayout,
    pub sby: i32,
}

/// Runs all required LR and CDEF backup copies for superblock row `params.sby`.
///
/// `dispatch(plane, lr_backup, dst_base_row, backup_params)` runs [`backup_lpf`]
/// against either `lr_lpf_line[plane]` (`lr_backup == true`) or
/// `cdef_lpf_line[plane]` (`lr_backup == false`), offset by `dst_base_row` rows.
pub(crate) fn copy_lpf(
    params: CopyLpfParams,
    mut dispatch: impl FnMut(usize, bool, isize, BackupLpfParams),
) {
    let have_tt = params.n_tc > 1;
    let resize = params.width0 != params.width1;
    let offset = 8 * i32::from(params.sby != 0);
    let tt_off = if have_tt {
        (params.sby as isize) * (4isize << params.sb128)
    } else {
        0
    };
    let cdef_off = (params.sby as isize) * 4;
    let restore_planes = params.restore_planes;

    if params.cdef || (restore_planes & LR_RESTORE_Y as i32) != 0 {
        let h = params.cur_h;
        let w = params.bw << 2;
        let row_h = ((params.sby + 1) << (6 + params.sb128)).min(h - 1);
        let y_stripe = (params.sby << (6 + params.sb128)) - offset;
        let base = BackupLpfParams {
            n_tc: params.n_tc,
            super_res_enabled: params.super_res_enabled,
            width0: params.width0,
            width1: params.width1,
            resize_step: params.resize_step[0],
            resize_start: params.resize_start[0],
            ss_ver: 0,
            ss_hor: 0,
            sb128: params.sb128,
            row: y_stripe,
            row_h,
            src_w: w,
            h,
            lr_backup: true,
            src_origin_row: -(offset as isize),
        };
        if (restore_planes & LR_RESTORE_Y as i32) != 0 || !resize {
            dispatch(0, true, tt_off, base);
        }
        if have_tt && resize {
            dispatch(
                0,
                false,
                cdef_off,
                BackupLpfParams {
                    lr_backup: false,
                    ..base
                },
            );
        }
    }

    if (params.cdef || (restore_planes & (LR_RESTORE_U as i32 | LR_RESTORE_V as i32)) != 0)
        && params.cur_layout != DAV1D_PIXEL_LAYOUT_I400
    {
        let ss_ver = i32::from(params.sr_layout == DAV1D_PIXEL_LAYOUT_I420);
        let ss_hor = i32::from(params.sr_layout != DAV1D_PIXEL_LAYOUT_I444);
        let h = (params.cur_h + ss_ver) >> ss_ver;
        let w = params.bw << (2 - ss_hor);
        let row_h = ((params.sby + 1) << (6 - ss_ver + params.sb128)).min(h - 1);
        let offset_uv = offset >> ss_ver;
        let y_stripe = (params.sby << (6 - ss_ver + params.sb128)) - offset_uv;
        let base = BackupLpfParams {
            n_tc: params.n_tc,
            super_res_enabled: params.super_res_enabled,
            width0: params.width0,
            width1: params.width1,
            resize_step: params.resize_step[ss_hor as usize],
            resize_start: params.resize_start[ss_hor as usize],
            ss_ver,
            ss_hor,
            sb128: params.sb128,
            row: y_stripe,
            row_h,
            src_w: w,
            h,
            lr_backup: true,
            src_origin_row: -(offset_uv as isize),
        };

        for (plane, flag) in [(1usize, LR_RESTORE_U as i32), (2usize, LR_RESTORE_V as i32)] {
            if params.cdef || (restore_planes & flag) != 0 {
                if (restore_planes & flag) != 0 || !resize {
                    dispatch(plane, true, tt_off, base);
                }
                if have_tt && resize {
                    dispatch(
                        plane,
                        false,
                        cdef_off,
                        BackupLpfParams {
                            lr_backup: false,
                            ..base
                        },
                    );
                }
            }
        }
    }
}

/// Per-slot accessor for `Av1Filter` edge masks across a superblock row.
///
/// Using individual `u16` slot operations ensures 64x64 multi-threaded decoding
/// never creates `&mut Av1Filter` or `&Av1Filter` borrows across the sibling
/// 64x64 row's half of the shared `Av1Filter` entry.
pub(crate) trait LfMaskAccess {
    fn get_y(&self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize) -> u16;
    fn set_y(&mut self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize, val: u16);
    fn get_uv(&self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize) -> u16;
    fn set_uv(&mut self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize, val: u16);
}

/// Frame-level parameters shared by [`loopfilter_sbrow_cols`] and
/// [`loopfilter_sbrow_rows`].
#[derive(Clone, Copy)]
pub(crate) struct SbrowParams {
    pub sb128: bool,
    pub bw: i32,
    pub bh: i32,
    pub w4: i32,
    pub h4: i32,
    pub sb128w: i32,
    pub layout: Dav1dPixelLayout,
    pub level_u: u8,
    pub level_v: u8,
    pub sby: i32,
}

/// Tile-boundary edge data needed by [`loopfilter_sbrow_cols`] to clamp
/// transform-size filter widths across tile boundaries.
pub(crate) trait TileEdgeSource {
    /// Returns the `col_start_sb[tile_col]` entry from the frame header.
    fn col_start_sb(&self, tile_col: usize) -> i32;

    /// Returns the saved right-edge `tx_lpf_y` slice for `tile_col - 1` covering
    /// `len` 4x4 rows starting at `sby << sbl2`.
    fn right_edge_y(
        &self,
        prev_tile_col: usize,
        sby_row_off: usize,
        halign: usize,
        len: usize,
    ) -> &[u8];

    /// Returns the saved right-edge `tx_lpf_uv` slice for `tile_col - 1` covering
    /// `len` 4x4 rows starting at `sby << (sbl2 - ss_ver)`.
    fn right_edge_uv(
        &self,
        prev_tile_col: usize,
        sby_row_off: usize,
        halign_uv: usize,
        len: usize,
    ) -> &[u8];

    /// Returns the bottom-edge `tx_lpf_y` slice of `sb` from the previous tile
    /// row (`start_of_tile_row - 1`).
    fn prev_tile_row_y(&self, sb: usize, w: usize) -> &[u8];

    /// Returns the bottom-edge `tx_lpf_uv` slice of `sb` from the previous tile
    /// row (`start_of_tile_row - 1`).
    fn prev_tile_row_uv(&self, sb: usize, cw: usize) -> &[u8];
}

/// Dispatch callbacks for horizontal loopfiltering (filtering vertical edges /
/// columns) across a superblock row.
pub(crate) trait LoopFilterColsDispatch {
    fn filter_col_y(&mut self, sb: usize, x: i32, hmask: &[u32; 4], h: i32);
    fn filter_col_uv(&mut self, sb: usize, x: i32, hmask: &[u32; 3], h: i32);
}

/// Dispatch callbacks for vertical loopfiltering (filtering horizontal edges /
/// rows) across a superblock row.
pub(crate) trait LoopFilterRowsDispatch {
    fn filter_row_y(&mut self, sb: usize, rel_y: i32, vmask: &[u32; 4], w: i32);
    fn filter_row_uv(&mut self, sb: usize, rel_y: i32, vmask: &[u32; 3], w: i32);
}

/// Clamps filter widths across tile-column and tile-row boundaries and
/// dispatches horizontal deblocking (`loop_filter_sb[*][0]`) for superblock row
/// `params.sby`.
pub(crate) fn loopfilter_sbrow_cols(
    params: SbrowParams,
    start_of_tile_row: i32,
    masks: &mut impl LfMaskAccess,
    edges: &impl TileEdgeSource,
    dispatch: &mut impl LoopFilterColsDispatch,
) {
    let is_sb64 = i32::from(!params.sb128);
    let starty4 = (params.sby & is_sb64) << 4;
    let sbsz = 32 >> is_sb64;
    let sbl2 = 5 - is_sb64;
    let halign = ((params.bh + 31) & !31) as usize;
    let ss_ver = i32::from(params.layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(params.layout != DAV1D_PIXEL_LAYOUT_I444);
    let vmask = 16 >> ss_ver;
    let hmask = 16 >> ss_hor;
    let vmax = 1u32 << vmask;
    let hmax = 1u32 << hmask;
    let endy4 = (starty4 + (params.h4 - params.sby * sbsz).min(sbsz)) as u32;
    let uv_starty4 = (starty4 >> ss_ver) as u32;
    let uv_endy4 = (endy4 + ss_ver as u32) >> ss_ver;

    // Fix up tile-column boundary edge masks using the saved right-edge
    // transform sizes from the tile column to the left.
    let y_edge_len = (endy4 - starty4 as u32) as usize;
    let uv_edge_len = (uv_endy4 - uv_starty4) as usize;
    let sby_y_off = (params.sby << sbl2) as usize;
    let sby_uv_off = (params.sby << (sbl2 - ss_ver)) as usize;
    let mut tile_col = 1usize;
    loop {
        let x_sb = edges.col_start_sb(tile_col);
        if (x_sb << sbl2) >= params.bw {
            break;
        }
        let bx4 = if (x_sb & is_sb64) != 0 {
            16usize
        } else {
            0usize
        };
        let cbx4 = bx4 >> ss_hor;
        let sb = (x_sb >> is_sb64) as usize;

        let lpf_y = edges.right_edge_y(tile_col - 1, sby_y_off, halign, y_edge_len);
        let mut mask = 1u32 << starty4;
        for (dy, &edge_y) in lpf_y.iter().enumerate() {
            let sidx = usize::from(mask >= 0x10000);
            let smask = (mask >> (sidx << 4)) as u16;
            let idx = 2 * usize::from((masks.get_y(sb, 0, bx4, 2, sidx) & smask) != 0)
                + usize::from((masks.get_y(sb, 0, bx4, 1, sidx) & smask) != 0);
            for lvl in 0..3 {
                let cur = masks.get_y(sb, 0, bx4, lvl, sidx);
                masks.set_y(sb, 0, bx4, lvl, sidx, cur & !smask);
            }
            let clamped = idx.min(usize::from(edge_y));
            let cur = masks.get_y(sb, 0, bx4, clamped, sidx);
            masks.set_y(sb, 0, bx4, clamped, sidx, cur | smask);
            let _ = dy;
            mask <<= 1;
        }

        if params.layout != DAV1D_PIXEL_LAYOUT_I400 {
            let lpf_uv =
                edges.right_edge_uv(tile_col - 1, sby_uv_off, halign >> ss_ver, uv_edge_len);
            let mut uv_mask = 1u32 << uv_starty4;
            for &edge_uv in lpf_uv {
                let sidx = usize::from(uv_mask >= vmax);
                let smask = (uv_mask >> (sidx << (4 - ss_ver))) as u16;
                let idx = usize::from((masks.get_uv(sb, 0, cbx4, 1, sidx) & smask) != 0);
                for lvl in 0..2 {
                    let cur = masks.get_uv(sb, 0, cbx4, lvl, sidx);
                    masks.set_uv(sb, 0, cbx4, lvl, sidx, cur & !smask);
                }
                let clamped = idx.min(usize::from(edge_uv));
                let cur = masks.get_uv(sb, 0, cbx4, clamped, sidx);
                masks.set_uv(sb, 0, cbx4, clamped, sidx, cur | smask);
                uv_mask <<= 1;
            }
        }
        tile_col += 1;
    }

    // Fix up tile-row top boundary edge masks using the bottom-edge transform
    // sizes from the previous tile row.
    if start_of_tile_row != 0 {
        let starty4_u = starty4 as usize;
        let uv_starty4_u = uv_starty4 as usize;
        for sb in 0..(params.sb128w as usize) {
            let w = 32.min(params.w4 - ((sb as i32) << 5)) as usize;
            let a_y = edges.prev_tile_row_y(sb, w);
            let mut mask = 1u32;
            for &edge_y in a_y {
                let sidx = usize::from(mask >= 0x10000);
                let smask = (mask >> (sidx << 4)) as u16;
                let idx = 2 * usize::from((masks.get_y(sb, 1, starty4_u, 2, sidx) & smask) != 0)
                    + usize::from((masks.get_y(sb, 1, starty4_u, 1, sidx) & smask) != 0);
                for lvl in 0..3 {
                    let cur = masks.get_y(sb, 1, starty4_u, lvl, sidx);
                    masks.set_y(sb, 1, starty4_u, lvl, sidx, cur & !smask);
                }
                let clamped = idx.min(usize::from(edge_y));
                let cur = masks.get_y(sb, 1, starty4_u, clamped, sidx);
                masks.set_y(sb, 1, starty4_u, clamped, sidx, cur | smask);
                mask <<= 1;
            }

            if params.layout != DAV1D_PIXEL_LAYOUT_I400 {
                let cw = (w + ss_hor as usize) >> ss_hor;
                let a_uv = edges.prev_tile_row_uv(sb, cw);
                let mut uv_mask = 1u32;
                for &edge_uv in a_uv {
                    let sidx = usize::from(uv_mask >= hmax);
                    let smask = (uv_mask >> (sidx << (4 - ss_hor))) as u16;
                    let idx =
                        usize::from((masks.get_uv(sb, 1, uv_starty4_u, 1, sidx) & smask) != 0);
                    for lvl in 0..2 {
                        let cur = masks.get_uv(sb, 1, uv_starty4_u, lvl, sidx);
                        masks.set_uv(sb, 1, uv_starty4_u, lvl, sidx, cur & !smask);
                    }
                    let clamped = idx.min(usize::from(edge_uv));
                    let cur = masks.get_uv(sb, 1, uv_starty4_u, clamped, sidx);
                    masks.set_uv(sb, 1, uv_starty4_u, clamped, sidx, cur | smask);
                    uv_mask <<= 1;
                }
            }
        }
    }

    // Filter luma columns across the superblock row.
    let endy4_i = endy4 as i32;
    let y_h = endy4_i - starty4;
    for sb in 0..(params.sb128w as usize) {
        let have_left = sb > 0;
        let w = 32.min(params.w4 - (sb as i32) * 32);
        for x in 0..w {
            if !have_left && x == 0 {
                continue;
            }
            let x_u = x as usize;
            let mut hmask = [0u32; 4];
            if starty4 == 0 {
                hmask[0] = u32::from(masks.get_y(sb, 0, x_u, 0, 0));
                hmask[1] = u32::from(masks.get_y(sb, 0, x_u, 1, 0));
                hmask[2] = u32::from(masks.get_y(sb, 0, x_u, 2, 0));
                if endy4_i > 16 {
                    hmask[0] |= u32::from(masks.get_y(sb, 0, x_u, 0, 1)) << 16;
                    hmask[1] |= u32::from(masks.get_y(sb, 0, x_u, 1, 1)) << 16;
                    hmask[2] |= u32::from(masks.get_y(sb, 0, x_u, 2, 1)) << 16;
                }
            } else {
                hmask[0] = u32::from(masks.get_y(sb, 0, x_u, 0, 1));
                hmask[1] = u32::from(masks.get_y(sb, 0, x_u, 1, 1));
                hmask[2] = u32::from(masks.get_y(sb, 0, x_u, 2, 1));
            }
            dispatch.filter_col_y(sb, x, &hmask, y_h);
        }
    }

    if params.level_u == 0 && params.level_v == 0 {
        return;
    }

    // Filter chroma columns across the superblock row.
    let uv_starty4_i = uv_starty4 as i32;
    let uv_endy4_i = uv_endy4 as i32;
    let uv_h = uv_endy4_i - uv_starty4_i;
    let uv_shift = 16 >> ss_ver;
    for sb in 0..(params.sb128w as usize) {
        let have_left = sb > 0;
        let w = (32.min(params.w4 - (sb as i32) * 32) + ss_hor) >> ss_hor;
        for x in 0..w {
            if !have_left && x == 0 {
                continue;
            }
            let x_u = x as usize;
            let mut hmask = [0u32; 3];
            if uv_starty4_i == 0 {
                hmask[0] = u32::from(masks.get_uv(sb, 0, x_u, 0, 0));
                hmask[1] = u32::from(masks.get_uv(sb, 0, x_u, 1, 0));
                if uv_endy4_i > uv_shift {
                    hmask[0] |= u32::from(masks.get_uv(sb, 0, x_u, 0, 1)) << uv_shift;
                    hmask[1] |= u32::from(masks.get_uv(sb, 0, x_u, 1, 1)) << uv_shift;
                }
            } else {
                hmask[0] = u32::from(masks.get_uv(sb, 0, x_u, 0, 1));
                hmask[1] = u32::from(masks.get_uv(sb, 0, x_u, 1, 1));
            }
            dispatch.filter_col_uv(sb, x, &hmask, uv_h);
        }
    }
}

/// Dispatches vertical deblocking (`loop_filter_sb[*][1]`) across superblock
/// row `params.sby`.
pub(crate) fn loopfilter_sbrow_rows(
    params: SbrowParams,
    masks: &impl LfMaskAccess,
    dispatch: &mut impl LoopFilterRowsDispatch,
) {
    let have_top = params.sby > 0;
    let is_sb64 = i32::from(!params.sb128);
    let starty4 = (params.sby & is_sb64) << 4;
    let sbsz = 32 >> is_sb64;
    let ss_ver = i32::from(params.layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(params.layout != DAV1D_PIXEL_LAYOUT_I444);
    let endy4 = (starty4 + (params.h4 - params.sby * sbsz).min(sbsz)) as u32;
    let uv_starty4 = starty4 >> ss_ver;
    let uv_endy4 = ((endy4 + ss_ver as u32) >> ss_ver) as i32;
    let endy4_i = endy4 as i32;

    for sb in 0..(params.sb128w as usize) {
        let w = 32.min(params.w4 - (sb as i32) * 32);
        for y in starty4..endy4_i {
            if !have_top && y == 0 {
                continue;
            }
            let y_u = y as usize;
            let vmask = [
                u32::from(masks.get_y(sb, 1, y_u, 0, 0))
                    | (u32::from(masks.get_y(sb, 1, y_u, 0, 1)) << 16),
                u32::from(masks.get_y(sb, 1, y_u, 1, 0))
                    | (u32::from(masks.get_y(sb, 1, y_u, 1, 1)) << 16),
                u32::from(masks.get_y(sb, 1, y_u, 2, 0))
                    | (u32::from(masks.get_y(sb, 1, y_u, 2, 1)) << 16),
                0,
            ];
            dispatch.filter_row_y(sb, y - starty4, &vmask, w);
        }
    }

    if params.level_u == 0 && params.level_v == 0 {
        return;
    }

    let uv_shift = 16 >> ss_hor;
    for sb in 0..(params.sb128w as usize) {
        let w = (32.min(params.w4 - (sb as i32) * 32) + ss_hor) >> ss_hor;
        for y in uv_starty4..uv_endy4 {
            if !have_top && y == 0 {
                continue;
            }
            let y_u = y as usize;
            let vmask = [
                u32::from(masks.get_uv(sb, 1, y_u, 0, 0))
                    | (u32::from(masks.get_uv(sb, 1, y_u, 0, 1)) << uv_shift),
                u32::from(masks.get_uv(sb, 1, y_u, 1, 0))
                    | (u32::from(masks.get_uv(sb, 1, y_u, 1, 1)) << uv_shift),
                0,
            ];
            dispatch.filter_row_uv(sb, y - uv_starty4, &vmask, w);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Av1Filter;

    struct VecBackupTarget {
        src: Vec<u16>,
        src_origin: usize,
        src_stride: isize,
        dst: Vec<u16>,
        dst_origin: usize,
        dst_stride: isize,
        resize_calls: Vec<(isize, isize, i32, i32, i32)>,
    }

    impl LpfBackupTarget for VecBackupTarget {
        fn copy_from_src(&mut self, dst_row: isize, src_row: isize, len: usize) {
            let s = self
                .src_origin
                .checked_add_signed(src_row * self.src_stride)
                .expect("src_row in bounds");
            let d = self
                .dst_origin
                .checked_add_signed(dst_row * self.dst_stride)
                .expect("dst_row in bounds");
            self.dst[d..d + len].copy_from_slice(&self.src[s..s + len]);
        }

        fn copy_within_dst(&mut self, to_dst_row: isize, from_dst_row: isize, len: usize) {
            assert_ne!(to_dst_row, from_dst_row);
            let f = self
                .dst_origin
                .checked_add_signed(from_dst_row * self.dst_stride)
                .expect("from_dst_row in bounds");
            let t = self
                .dst_origin
                .checked_add_signed(to_dst_row * self.dst_stride)
                .expect("to_dst_row in bounds");
            let tmp = self.dst[f..f + len].to_vec();
            self.dst[t..t + len].copy_from_slice(&tmp);
        }

        fn resize_from_src(
            &mut self,
            dst_row: isize,
            src_row: isize,
            dst_w: i32,
            n_lines: i32,
            src_w: i32,
            _resize_step: i32,
            _resize_start: i32,
        ) {
            self.resize_calls
                .push((dst_row, src_row, dst_w, n_lines, src_w));
            // Write marker rows so a subsequent n_lines == 3 duplication copies a known value.
            for r in 0..(n_lines as isize) {
                let d = self
                    .dst_origin
                    .checked_add_signed((dst_row + r) * self.dst_stride)
                    .expect("resize dst_row in bounds");
                let tag = (1000 + src_row + r) as u16;
                self.dst[d..d + dst_w as usize].fill(tag);
            }
        }
    }

    #[test]
    fn backup_lpf_matches_between_positive_and_negative_strides_and_bottom_duplication() {
        let w = 16usize;
        let h = 57usize; // Triggers row + stripe_h + 1 == h (0 + 56 + 1 == 57) -> n_lines = 3!
        let dst_rows = 12usize;
        let mut src_pos = vec![0u16; w * h];
        for r in 0..h {
            for c in 0..w {
                src_pos[r * w + c] = (r * 100 + c) as u16;
            }
        }
        let mut src_neg = vec![0u16; w * h];
        for r in 0..h {
            src_neg[(h - 1 - r) * w..(h - r) * w].copy_from_slice(&src_pos[r * w..(r + 1) * w]);
        }

        let mut t_pos = VecBackupTarget {
            src: src_pos,
            src_origin: 0,
            src_stride: w as isize,
            dst: vec![0xFFFF; w * dst_rows],
            dst_origin: 0,
            dst_stride: w as isize,
            resize_calls: Vec::new(),
        };
        let mut t_neg = VecBackupTarget {
            src: src_neg,
            src_origin: (h - 1) * w,
            src_stride: -(w as isize),
            dst: vec![0xFFFF; w * dst_rows],
            dst_origin: (dst_rows - 1) * w,
            dst_stride: -(w as isize),
            resize_calls: Vec::new(),
        };

        let params = BackupLpfParams {
            n_tc: 1,
            super_res_enabled: false,
            width0: w as i32,
            width1: w as i32,
            resize_step: 0,
            resize_start: 0,
            ss_ver: 0,
            ss_hor: 0,
            sb128: 0,
            row: 0,
            row_h: (h - 1) as i32,
            src_w: w as i32,
            h: h as i32,
            lr_backup: true,
            src_origin_row: 0,
        };
        backup_lpf(&mut t_pos, params);
        backup_lpf(&mut t_neg, params);

        // n_tc == 1 skips dst rows 0..4 and writes rows 4..8, where row 7 duplicates row 6
        // because n_lines == 3 (stripe_h = 56, 56 + 1 == 57 == h).
        for dst_r in 4..8 {
            let p_row = &t_pos.dst[dst_r * w..(dst_r + 1) * w];
            let n_row = &t_neg.dst[(dst_rows - 1 - dst_r) * w..(dst_rows - dst_r) * w];
            assert_eq!(p_row, n_row, "backup_lpf mismatch at dst row {dst_r}");
            let expected_src_r = if dst_r == 7 { 56 } else { 54 + (dst_r - 4) };
            assert_eq!(p_row[0], (expected_src_r * 100) as u16);
        }

        // Super-res resize path with n_lines == 3 also duplicates the 3rd resized line.
        let mut t_sr = VecBackupTarget {
            src: vec![0; w * h],
            src_origin: 0,
            src_stride: w as isize,
            dst: vec![0; 24 * dst_rows],
            dst_origin: 0,
            dst_stride: 24,
            resize_calls: Vec::new(),
        };
        backup_lpf(
            &mut t_sr,
            BackupLpfParams {
                super_res_enabled: true,
                width1: 24,
                ..params
            },
        );
        assert_eq!(t_sr.resize_calls, vec![(4, 54, 24, 3, 16)]);
        assert_eq!(&t_sr.dst[6 * 24..7 * 24], &t_sr.dst[7 * 24..8 * 24]);
        assert_eq!(t_sr.dst[7 * 24], 1056);
    }

    struct SafeMasks(Vec<Av1Filter>);

    impl LfMaskAccess for SafeMasks {
        fn get_y(&self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize) -> u16 {
            self.0[sb].filter_y[dir][pos][lvl][sidx]
        }

        fn set_y(&mut self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize, val: u16) {
            self.0[sb].filter_y[dir][pos][lvl][sidx] = val;
        }

        fn get_uv(&self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize) -> u16 {
            self.0[sb].filter_uv[dir][pos][lvl][sidx]
        }

        fn set_uv(&mut self, sb: usize, dir: usize, pos: usize, lvl: usize, sidx: usize, val: u16) {
            self.0[sb].filter_uv[dir][pos][lvl][sidx] = val;
        }
    }

    struct MockTileEdges {
        col_starts: Vec<i32>,
        right_y: Vec<u8>,
        right_uv: Vec<u8>,
        prev_row_y: Vec<[u8; 32]>,
        prev_row_uv: Vec<[u8; 32]>,
    }

    impl TileEdgeSource for MockTileEdges {
        fn col_start_sb(&self, tile_col: usize) -> i32 {
            self.col_starts[tile_col]
        }

        fn right_edge_y(
            &self,
            prev_tile_col: usize,
            sby_row_off: usize,
            halign: usize,
            len: usize,
        ) -> &[u8] {
            let start = prev_tile_col * halign + sby_row_off;
            &self.right_y[start..start + len]
        }

        fn right_edge_uv(
            &self,
            prev_tile_col: usize,
            sby_row_off: usize,
            halign_uv: usize,
            len: usize,
        ) -> &[u8] {
            let start = prev_tile_col * halign_uv + sby_row_off;
            &self.right_uv[start..start + len]
        }

        fn prev_tile_row_y(&self, sb: usize, w: usize) -> &[u8] {
            &self.prev_row_y[sb][..w]
        }

        fn prev_tile_row_uv(&self, sb: usize, cw: usize) -> &[u8] {
            &self.prev_row_uv[sb][..cw]
        }
    }

    #[derive(Default)]
    struct RecordingDispatch {
        cols_y: Vec<(usize, i32, [u32; 4], i32)>,
        cols_uv: Vec<(usize, i32, [u32; 3], i32)>,
        rows_y: Vec<(usize, i32, [u32; 4], i32)>,
        rows_uv: Vec<(usize, i32, [u32; 3], i32)>,
    }

    impl LoopFilterColsDispatch for RecordingDispatch {
        fn filter_col_y(&mut self, sb: usize, x: i32, hmask: &[u32; 4], h: i32) {
            self.cols_y.push((sb, x, *hmask, h));
        }

        fn filter_col_uv(&mut self, sb: usize, x: i32, hmask: &[u32; 3], h: i32) {
            self.cols_uv.push((sb, x, *hmask, h));
        }
    }

    impl LoopFilterRowsDispatch for RecordingDispatch {
        fn filter_row_y(&mut self, sb: usize, rel_y: i32, vmask: &[u32; 4], w: i32) {
            self.rows_y.push((sb, rel_y, *vmask, w));
        }

        fn filter_row_uv(&mut self, sb: usize, rel_y: i32, vmask: &[u32; 3], w: i32) {
            self.rows_uv.push((sb, rel_y, *vmask, w));
        }
    }

    #[test]
    fn sbrow_cols_and_rows_clamp_tile_boundaries_and_skip_frame_edges() {
        // 64x64 superblocks, 2 tile columns (col 1 starts at sb64 index 1 -> bx4 = 16 in sb128 0),
        // testing sby = 1 (odd sb64 row -> starty4 = 16, sidx = 1) with start_of_tile_row = 1.
        let mut mask = Av1Filter {
            filter_y: [[[[0; 2]; 3]; 32]; 2],
            filter_uv: [[[[0; 2]; 2]; 32]; 2],
            cdef_idx: [0; 4],
            noskip_mask: [[0; 2]; 16],
        };
        // Set level 2 on Y tile-col edge (bx4=16, sidx=1) and level 1 on UV tile-col edge (cbx4=8, sidx=1).
        mask.filter_y[0][16][2][1] = 0x000f;
        mask.filter_uv[0][8][1][1] = 0x0003;
        // Set level 2 on Y tile-row top edge across all 32 cols and level 1 on UV across all 16 cols.
        mask.filter_y[1][16][2] = [0xffff, 0xffff];
        mask.filter_uv[1][8][1] = [0x00ff, 0x00ff];

        let mut masks = SafeMasks(vec![mask]);
        let mut right_y = vec![2u8; 32];
        // Clamp rows 16..18 to lvl 1 and row 18 to lvl 0.
        right_y[16] = 1;
        right_y[17] = 1;
        right_y[18] = 0;
        let mut right_uv = vec![1u8; 16];
        right_uv[8] = 0;

        let mut prev_y = [2u8; 32];
        prev_y[0] = 0;
        prev_y[1] = 1;
        let mut prev_uv = [1u8; 32];
        prev_uv[0] = 0;

        let edges = MockTileEdges {
            col_starts: vec![0, 1, 2],
            right_y,
            right_uv,
            prev_row_y: vec![prev_y],
            prev_row_uv: vec![prev_uv],
        };

        let params = SbrowParams {
            sb128: false,
            bw: 32,
            bh: 32,
            w4: 32,
            h4: 20, // sby = 1 covers 4 rows: 16..20 (uv: 8..10)
            sb128w: 1,
            layout: DAV1D_PIXEL_LAYOUT_I420,
            level_u: 10,
            level_v: 0,
            sby: 1,
        };

        let mut dispatch = RecordingDispatch::default();
        loopfilter_sbrow_cols(params, 1, &mut masks, &edges, &mut dispatch);

        // Tile-col Y clamp moved bit 0,1 to lvl 1, bit 2 to lvl 0, kept bit 3 in lvl 2.
        assert_eq!(masks.0[0].filter_y[0][16][0][1], 0b0100);
        assert_eq!(masks.0[0].filter_y[0][16][1][1], 0b0011);
        assert_eq!(masks.0[0].filter_y[0][16][2][1], 0b1000);
        // Tile-col UV clamp moved bit 0 to lvl 0, kept bit 1 in lvl 1.
        assert_eq!(masks.0[0].filter_uv[0][8][0][1], 0b01);
        assert_eq!(masks.0[0].filter_uv[0][8][1][1], 0b10);
        // Tile-row Y clamp moved bit 0 to lvl 0, bit 1 to lvl 1, kept bits 2..32 in lvl 2.
        assert_eq!(masks.0[0].filter_y[1][16][0], [0x0001, 0]);
        assert_eq!(masks.0[0].filter_y[1][16][1], [0x0002, 0]);
        assert_eq!(masks.0[0].filter_y[1][16][2], [0xfffc, 0xffff]);
        // Tile-row UV clamp moved bit 0 to lvl 0, kept bits 1..16 in lvl 1.
        assert_eq!(masks.0[0].filter_uv[1][8][0], [0x0001, 0]);
        assert_eq!(masks.0[0].filter_uv[1][8][1], [0x00fe, 0x00ff]);

        // x == 0 skipped when !have_left -> 31 Y cols, 15 UV cols.
        assert_eq!(dispatch.cols_y.len(), 31);
        assert_eq!(dispatch.cols_y[0].1, 1);
        assert_eq!(dispatch.cols_uv.len(), 15);
        assert_eq!(dispatch.cols_uv[0].1, 1);

        // Rows for sby == 1 (have_top = true): all 4 Y rows (rel_y 0..4) and 2 UV rows.
        loopfilter_sbrow_rows(params, &masks, &mut dispatch);
        assert_eq!(dispatch.rows_y.len(), 4);
        assert_eq!(dispatch.rows_y[0].1, 0);
        assert_eq!(dispatch.rows_y[0].2, [0x0001, 0x0002, 0xffff_fffc, 0]);
        assert_eq!(dispatch.rows_uv.len(), 2);
        assert_eq!(dispatch.rows_uv[0].2, [0x0001, 0xfffe, 0]);

        // At sby == 0 (have_top = false) and level_u == level_v == 0, row 0 is skipped and UV is skipped.
        let mut dispatch0 = RecordingDispatch::default();
        loopfilter_sbrow_rows(
            SbrowParams {
                sby: 0,
                h4: 4,
                level_u: 0,
                level_v: 0,
                ..params
            },
            &masks,
            &mut dispatch0,
        );
        assert_eq!(dispatch0.rows_y.len(), 3);
        assert_eq!(dispatch0.rows_y[0].1, 1);
        assert!(dispatch0.rows_uv.is_empty());
    }
}
