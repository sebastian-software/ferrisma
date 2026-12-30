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

//! Safe, bit-depth-generic CDEF superblock-row application.
//!
//! Replaces upstream's `src/cdef_apply_tmpl.c` for both 8-bit (`u8`) and
//! 10/12-bit (`u16`) samples. All control flow, edge flag transitions,
//! strength adjustments, line-buffer offset calculations, and double-buffered
//! left-column backups live here under `#![forbid(unsafe_code)]`.

#![forbid(unsafe_code)]

use crate::cdef::CdefPixel;
use crate::platform::Aligned16;
use crate::types::{
    CdefEdgeFlags, Dav1dPixelLayout, CDEF_HAVE_BOTTOM, CDEF_HAVE_LEFT, CDEF_HAVE_RIGHT,
    CDEF_HAVE_TOP, DAV1D_PIXEL_LAYOUT_I400, DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I422,
    DAV1D_PIXEL_LAYOUT_I444,
};

pub type Backup2x8Flags = u32;
pub const BACKUP_2X8_Y: Backup2x8Flags = 1;
pub const BACKUP_2X8_UV: Backup2x8Flags = 2;

/// Identifies which border buffer and sample offset supply the `top` or `bot`
/// rows for a single CDEF block call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineRef {
    /// `f.lf.cdef_line[tf][plane]` offset by `offset` samples.
    CdefLine { tf: usize, offset: isize },
    /// `f.lf.cdef_lpf_line[plane]` offset by `offset` samples.
    CdefLpfLine { offset: isize },
    /// `f.lf.lr_lpf_line[plane]` offset by `offset` samples.
    LrLpfLine { offset: isize },
    /// Current block pointer `bptrs[plane]` offset by `offset` samples.
    CurBlock { offset: isize },
}

/// Immutable per-frame configuration projected for a `dav1d_cdef_brow` call.
#[derive(Clone, Copy, Debug)]
pub struct CdefBrowConfig {
    pub bitdepth_min_8: i32,
    pub sb128w: i32,
    pub bw: i32,
    pub bh: i32,
    pub cdef_damping: i32,
    pub y_strength: [u8; 8],
    pub uv_strength: [u8; 8],
    pub layout: Dav1dPixelLayout,
    pub have_tt: bool,
    pub sb128: bool,
    pub resize: bool,
    /// Luma sample stride (`PXSTRIDE(cur.stride[0])`), may be negative.
    pub y_stride: isize,
    /// Chroma sample stride (`PXSTRIDE(cur.stride[1])`), may be negative.
    pub uv_stride: isize,
}

/// Primitive plane/DSP operations invoked by [`cdef_brow`].
pub trait CdefBackend<P: CdefPixel> {
    /// Reads `lflvl[sb128x].cdef_idx[sb64_idx]` directly without borrowing
    /// sibling 64x64 superblock-row fields that may be written concurrently.
    fn cdef_idx(&self, sb128x: usize, sb64_idx: usize) -> i8;

    /// Reads `lflvl[sb128x].noskip_mask[by_idx]` directly without borrowing
    /// sibling 64x64 superblock-row fields that may be written concurrently.
    fn noskip_row(&self, sb128x: usize, by_idx: usize) -> [u16; 2];

    /// Backs up the bottom 2 rows of the current 8-luma-row band (`by_step`)
    /// into `cdef_line[tf_dst]`.
    fn backup_2lines(&mut self, tf_dst: usize, by_step: usize, sby: i32);

    /// Backs up 2 columns (`[x_off - 2, x_off - 1]` relative to `(by_step, bx)`)
    /// of height 8 (luma) / `8 >> ss_ver` (chroma) into `dst`.
    fn backup_2x8(
        &self,
        dst: &mut [[[P; 2]; 8]; 3],
        by_step: usize,
        bx: i32,
        x_off: i32,
        flag: Backup2x8Flags,
    );

    /// Computes direction (`0..8`) and variance for the 8x8 luma block at `(by_step, bx)`.
    fn find_dir(&self, by_step: usize, bx: i32) -> (i32, u32);

    /// Filters one block on `plane` (`0` = Y, `1` = U, `2` = V) using DSP slot `fb_idx`
    /// (`0` = 8x8, `1` = 4x8, `2` = 4x4).
    #[allow(clippy::too_many_arguments)]
    fn filter_block(
        &mut self,
        plane: usize,
        fb_idx: usize,
        by_step: usize,
        bx: i32,
        left: &[[P; 2]; 8],
        top: LineRef,
        bot: LineRef,
        pri_strength: i32,
        sec_strength: i32,
        dir: i32,
        damping: i32,
        edges: CdefEdgeFlags,
    );
}

#[inline]
fn ulog2(v: u32) -> i32 {
    31 ^ (v.leading_zeros() as i32)
}

/// Scales the primary CDEF strength by the directional variance of the 8x8 block.
#[inline]
pub fn adjust_strength(strength: i32, var: u32) -> i32 {
    if var == 0 {
        return 0;
    }
    let shifted = var >> 6;
    let i = if shifted != 0 {
        ulog2(shifted).min(12)
    } else {
        0
    };
    (strength * (4 + i) + 8) >> 4
}

/// Selects the `top` and `bot` border line references for luma (`plane == 0`).
#[inline]
#[allow(clippy::too_many_arguments)]
fn select_y_lines(
    cfg: &CdefBrowConfig,
    tf: usize,
    by: i32,
    by_start: i32,
    by_end: i32,
    sbrow_start: bool,
    sby: i32,
    bx: i32,
) -> (LineRef, LineRef) {
    let x = bx as isize * 4;
    let y_stride = cfg.y_stride;
    let sb128 = i32::from(cfg.sb128);

    if cfg.have_tt && sbrow_start && by == by_start {
        let top = if cfg.resize {
            LineRef::CdefLpfLine {
                offset: ((sby - 1) as isize * 4) * y_stride + x,
            }
        } else {
            let line = sby as isize * (4isize << sb128) - 4;
            LineRef::LrLpfLine {
                offset: line * y_stride + x,
            }
        };
        let bot = LineRef::CurBlock {
            offset: 8 * y_stride,
        };
        (top, bot)
    } else if cfg.have_tt && !sbrow_start && by + 2 >= by_end {
        let top = LineRef::CdefLine {
            tf,
            offset: (sby as isize * 4) * y_stride + x,
        };
        let bot = if cfg.resize {
            LineRef::CdefLpfLine {
                offset: (sby as isize * 4 + 2) * y_stride + x,
            }
        } else {
            let line = sby as isize * (4isize << sb128) + 4 * sb128 as isize + 2;
            LineRef::LrLpfLine {
                offset: line * y_stride + x,
            }
        };
        (top, bot)
    } else {
        let row_off = if cfg.have_tt {
            (sby as isize * 4) * y_stride
        } else {
            0
        };
        let top = LineRef::CdefLine {
            tf,
            offset: row_off + x,
        };
        let bot = LineRef::CurBlock {
            offset: 8 * y_stride,
        };
        (top, bot)
    }
}

/// Selects the `top` and `bot` border line references for chroma (`plane == 1 | 2`).
#[inline]
#[allow(clippy::too_many_arguments)]
fn select_uv_lines(
    cfg: &CdefBrowConfig,
    tf: usize,
    by: i32,
    by_start: i32,
    by_end: i32,
    sbrow_start: bool,
    sby: i32,
    bx: i32,
    ss_hor: i32,
    ss_ver: i32,
) -> (LineRef, LineRef) {
    let x = ((bx * 4) >> ss_hor) as isize;
    let uv_stride = cfg.uv_stride;
    let sb128 = i32::from(cfg.sb128);
    let block_h = (8 >> ss_ver) as isize;

    if cfg.have_tt && sbrow_start && by == by_start {
        let top = if cfg.resize {
            LineRef::CdefLpfLine {
                offset: ((sby - 1) as isize * 4) * uv_stride + x,
            }
        } else {
            let line = sby as isize * (4isize << sb128) - 4;
            LineRef::LrLpfLine {
                offset: line * uv_stride + x,
            }
        };
        let bot = LineRef::CurBlock {
            offset: block_h * uv_stride,
        };
        (top, bot)
    } else if cfg.have_tt && !sbrow_start && by + 2 >= by_end {
        let top = LineRef::CdefLine {
            tf,
            offset: (sby as isize * 8) * uv_stride + x,
        };
        let bot = if cfg.resize {
            LineRef::CdefLpfLine {
                offset: (sby as isize * 4 + 2) * uv_stride + x,
            }
        } else {
            let line = sby as isize * (4isize << sb128) + 4 * sb128 as isize + 2;
            LineRef::LrLpfLine {
                offset: line * uv_stride + x,
            }
        };
        (top, bot)
    } else {
        let row_off = if cfg.have_tt {
            (sby as isize * 8) * uv_stride
        } else {
            0
        };
        let top = LineRef::CdefLine {
            tf,
            offset: row_off + x,
        };
        let bot = LineRef::CurBlock {
            offset: block_h * uv_stride,
        };
        (top, bot)
    }
}

/// Filters all 8x8 block rows in `by_start..by_end` (stepping by 2 four-pixel units).
#[allow(clippy::too_many_arguments)]
pub fn cdef_brow<P: CdefPixel, B: CdefBackend<P>>(
    cfg: &CdefBrowConfig,
    backend: &mut B,
    top_pre_cdef_toggle: &mut i32,
    by_start: i32,
    by_end: i32,
    sbrow_start: bool,
    sby: i32,
) {
    const SBSZ: i32 = 16;
    const UV_DIRS: [[u8; 8]; 2] = [[0, 1, 2, 3, 4, 5, 6, 7], [7, 0, 2, 4, 5, 6, 6, 6]];

    let bitdepth_min_8 = cfg.bitdepth_min_8;
    let sb64w = cfg.sb128w << 1;
    let damping = cfg.cdef_damping + bitdepth_min_8;
    let layout = cfg.layout;
    let uv_idx = (DAV1D_PIXEL_LAYOUT_I444 - layout) as usize;
    let ss_ver = i32::from(layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(layout != DAV1D_PIXEL_LAYOUT_I444);
    let uv_dir_lut = &UV_DIRS[usize::from(layout == DAV1D_PIXEL_LAYOUT_I422)];

    let mut edges: CdefEdgeFlags = CDEF_HAVE_BOTTOM | if by_start > 0 { CDEF_HAVE_TOP } else { 0 };
    let mut bit: usize = 0;
    let mut by = by_start;
    let mut by_step: usize = 0;

    while by < by_end {
        let tf = *top_pre_cdef_toggle as usize;
        let by_idx = ((by & 30) >> 1) as usize;
        if by + 2 >= cfg.bh {
            edges &= !CDEF_HAVE_BOTTOM;
        }

        if (!cfg.have_tt || sbrow_start || by + 2 < by_end) && (edges & CDEF_HAVE_BOTTOM != 0) {
            backend.backup_2lines(usize::from(tf == 0), by_step, sby);
        }

        let mut lr_bak = Aligned16([[[[P::default(); 2]; 8]; 3]; 2]);
        edges &= !CDEF_HAVE_LEFT;
        edges |= CDEF_HAVE_RIGHT;
        let mut prev_flag: Backup2x8Flags = 0;

        for sbx in 0..sb64w {
            let sb128x = (sbx >> 1) as usize;
            let sb64_idx = (((by & SBSZ) >> 3) + (sbx & 1)) as usize;
            let cdef_idx = i32::from(backend.cdef_idx(sb128x, sb64_idx));
            if cdef_idx == -1
                || (cfg.y_strength[cdef_idx as usize] == 0
                    && cfg.uv_strength[cdef_idx as usize] == 0)
            {
                prev_flag = 0;
                edges |= CDEF_HAVE_LEFT;
                continue;
            }

            let noskip_row = backend.noskip_row(sb128x, by_idx);
            let noskip_mask = (u32::from(noskip_row[1]) << 16) | u32::from(noskip_row[0]);

            let y_lvl = i32::from(cfg.y_strength[cdef_idx as usize]);
            let uv_lvl = i32::from(cfg.uv_strength[cdef_idx as usize]);
            let flag: Backup2x8Flags = u32::from(y_lvl != 0) + (u32::from(uv_lvl != 0) << 1);

            let y_pri_lvl = (y_lvl >> 2) << bitdepth_min_8;
            let mut y_sec_lvl = y_lvl & 3;
            y_sec_lvl += i32::from(y_sec_lvl == 3);
            y_sec_lvl <<= bitdepth_min_8;

            let uv_pri_lvl = (uv_lvl >> 2) << bitdepth_min_8;
            let mut uv_sec_lvl = uv_lvl & 3;
            uv_sec_lvl += i32::from(uv_sec_lvl == 3);
            uv_sec_lvl <<= bitdepth_min_8;

            let bx_end = ((sbx + 1) * SBSZ).min(cfg.bw);
            let mut bx = sbx * SBSZ;
            while bx < bx_end {
                if bx + 2 >= cfg.bw {
                    edges &= !CDEF_HAVE_RIGHT;
                }

                let bx_mask = 3u32 << (bx & 30);
                if noskip_mask & bx_mask == 0 {
                    prev_flag = 0;
                } else {
                    let do_left = (prev_flag ^ flag) & flag;
                    prev_flag = flag;
                    if do_left != 0 && (edges & CDEF_HAVE_LEFT != 0) {
                        backend.backup_2x8(&mut lr_bak.0[bit], by_step, bx, 0, do_left);
                    }
                    if edges & CDEF_HAVE_RIGHT != 0 {
                        backend.backup_2x8(&mut lr_bak.0[bit ^ 1], by_step, bx, 8, flag);
                    }

                    let (dir, variance) = if y_pri_lvl != 0 || uv_pri_lvl != 0 {
                        backend.find_dir(by_step, bx)
                    } else {
                        (0, 0)
                    };

                    let (top_y, bot_y) =
                        select_y_lines(cfg, tf, by, by_start, by_end, sbrow_start, sby, bx);

                    if y_pri_lvl != 0 {
                        let adj_y_pri_lvl = adjust_strength(y_pri_lvl, variance);
                        if adj_y_pri_lvl != 0 || y_sec_lvl != 0 {
                            backend.filter_block(
                                0,
                                0,
                                by_step,
                                bx,
                                &lr_bak.0[bit][0],
                                top_y,
                                bot_y,
                                adj_y_pri_lvl,
                                y_sec_lvl,
                                dir,
                                damping,
                                edges,
                            );
                        }
                    } else if y_sec_lvl != 0 {
                        backend.filter_block(
                            0,
                            0,
                            by_step,
                            bx,
                            &lr_bak.0[bit][0],
                            top_y,
                            bot_y,
                            0,
                            y_sec_lvl,
                            0,
                            damping,
                            edges,
                        );
                    }

                    if uv_lvl != 0 {
                        assert!(layout != DAV1D_PIXEL_LAYOUT_I400);
                        let uvdir = if uv_pri_lvl != 0 {
                            i32::from(uv_dir_lut[dir as usize])
                        } else {
                            0
                        };
                        let (top_uv, bot_uv) = select_uv_lines(
                            cfg,
                            tf,
                            by,
                            by_start,
                            by_end,
                            sbrow_start,
                            sby,
                            bx,
                            ss_hor,
                            ss_ver,
                        );
                        for (idx, left_plane) in lr_bak.0[bit][1..=2].iter().enumerate() {
                            backend.filter_block(
                                idx + 1,
                                uv_idx,
                                by_step,
                                bx,
                                left_plane,
                                top_uv,
                                bot_uv,
                                uv_pri_lvl,
                                uv_sec_lvl,
                                uvdir,
                                damping - 1,
                                edges,
                            );
                        }
                    }

                    bit ^= 1;
                }

                bx += 2;
                edges |= CDEF_HAVE_LEFT;
            }

            edges |= CDEF_HAVE_LEFT;
        }

        *top_pre_cdef_toggle ^= 1;
        by += 2;
        by_step += 1;
        edges |= CDEF_HAVE_TOP;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjust_strength_matches_av1_spec_formula() {
        assert_eq!(adjust_strength(15, 0), 0);
        // var < 64 => i = 0 => (strength * 4 + 8) >> 4
        assert_eq!(adjust_strength(15, 1), (15 * 4 + 8) >> 4);
        assert_eq!(adjust_strength(15, 63), (15 * 4 + 8) >> 4);
        // var == 64 => var >> 6 == 1 => ulog2(1) == 0 => i = 0
        assert_eq!(adjust_strength(15, 64), (15 * 4 + 8) >> 4);
        // var == 128 => var >> 6 == 2 => ulog2(2) == 1 => i = 1
        assert_eq!(adjust_strength(15, 128), (15 * 5 + 8) >> 4);
        // var very large => i clamped to 12 => (strength * 16 + 8) >> 4 == strength
        assert_eq!(adjust_strength(15, u32::MAX), 15);
    }

    #[test]
    fn line_selection_handles_negative_strides_and_multithread_modes() {
        let cfg = CdefBrowConfig {
            bitdepth_min_8: 2,
            sb128w: 1,
            bw: 16,
            bh: 16,
            cdef_damping: 5,
            y_strength: [0; 8],
            uv_strength: [0; 8],
            layout: DAV1D_PIXEL_LAYOUT_I420,
            have_tt: true,
            sb128: true,
            resize: false,
            y_stride: -128,
            uv_stride: -64,
        };

        // Top of sbrow (sbrow_start = true, by == by_start, no resize) uses lr_lpf_line.
        let (top_y, bot_y) = select_y_lines(&cfg, 1, 30, 30, 32, true, 1, 2);
        assert_eq!(
            top_y,
            LineRef::LrLpfLine {
                offset: 4 * (-128) + 8
            }
        );
        assert_eq!(bot_y, LineRef::CurBlock { offset: 8 * (-128) });

        // Bottom of sbrow (!sbrow_start, by + 2 >= by_end) uses cdef_line for top and lr_lpf_line for bot.
        let (top_y, bot_y) = select_y_lines(&cfg, 0, 28, 0, 30, false, 1, 4);
        assert_eq!(
            top_y,
            LineRef::CdefLine {
                tf: 0,
                offset: 4 * (-128) + 16
            }
        );
        assert_eq!(
            bot_y,
            LineRef::LrLpfLine {
                offset: 14 * (-128) + 16
            }
        );

        // Chroma (I420: ss_hor = 1, ss_ver = 1) with resize enabled uses cdef_lpf_line.
        let mut cfg_resize = cfg;
        cfg_resize.resize = true;
        let (top_uv, bot_uv) = select_uv_lines(&cfg_resize, 1, 28, 0, 30, false, 2, 4, 1, 1);
        assert_eq!(
            top_uv,
            LineRef::CdefLine {
                tf: 1,
                offset: 16 * (-64) + 8
            }
        );
        assert_eq!(
            bot_uv,
            LineRef::CdefLpfLine {
                offset: 10 * (-64) + 8
            }
        );
    }

    #[test]
    fn cdef_brow_records_expected_edges_and_toggles_across_skipped_and_active_blocks() {
        use crate::types::Av1Filter;

        struct RecordingBackend {
            lflvl: Vec<Av1Filter>,
            calls: Vec<(usize, usize, usize, i32, CdefEdgeFlags, i32, i32)>,
            backups: Vec<(usize, usize, i32)>,
        }

        impl CdefBackend<u8> for RecordingBackend {
            fn cdef_idx(&self, sb128x: usize, sb64_idx: usize) -> i8 {
                self.lflvl[sb128x].cdef_idx[sb64_idx]
            }
            fn noskip_row(&self, sb128x: usize, by_idx: usize) -> [u16; 2] {
                self.lflvl[sb128x].noskip_mask[by_idx]
            }
            fn backup_2lines(&mut self, tf_dst: usize, by_step: usize, sby: i32) {
                self.backups.push((tf_dst, by_step, sby));
            }
            fn backup_2x8(
                &self,
                _dst: &mut [[[u8; 2]; 8]; 3],
                _by_step: usize,
                _bx: i32,
                _x_off: i32,
                _flag: Backup2x8Flags,
            ) {
            }
            fn find_dir(&self, _by_step: usize, _bx: i32) -> (i32, u32) {
                (3, 512)
            }
            fn filter_block(
                &mut self,
                plane: usize,
                fb_idx: usize,
                by_step: usize,
                bx: i32,
                _left: &[[u8; 2]; 8],
                _top: LineRef,
                _bot: LineRef,
                pri_strength: i32,
                sec_strength: i32,
                _dir: i32,
                _damping: i32,
                edges: CdefEdgeFlags,
            ) {
                self.calls.push((
                    plane,
                    fb_idx,
                    by_step,
                    bx,
                    edges,
                    pri_strength,
                    sec_strength,
                ));
            }
        }

        let mut cfg = CdefBrowConfig {
            bitdepth_min_8: 0,
            sb128w: 1,
            bw: 4, // 2 blocks wide (bx = 0, 2)
            bh: 4, // 2 blocks tall (by = 0, 2)
            cdef_damping: 5,
            y_strength: [0; 8],
            uv_strength: [0; 8],
            layout: DAV1D_PIXEL_LAYOUT_I420,
            have_tt: false,
            sb128: false,
            resize: false,
            y_stride: 32,
            uv_stride: 16,
        };
        cfg.y_strength[0] = (4 << 2) | 3; // pri=4, sec=4 (3->4)
        cfg.uv_strength[0] = (2 << 2) | 1; // pri=2, sec=1

        let mut filter = Av1Filter {
            filter_y: [[[[0; 2]; 3]; 32]; 2],
            filter_uv: [[[[0; 2]; 2]; 32]; 2],
            cdef_idx: [-1; 4],
            noskip_mask: [[0; 2]; 16],
        };
        filter.cdef_idx[0] = 0;
        // Row 0: both bx=0 and bx=2 active; Row 1: only bx=2 active.
        filter.noskip_mask[0][0] = 0b1111;
        filter.noskip_mask[1][0] = 0b1100;

        let mut backend = RecordingBackend {
            lflvl: vec![filter],
            calls: Vec::new(),
            backups: Vec::new(),
        };
        let mut toggle = 0;
        cdef_brow(&cfg, &mut backend, &mut toggle, 0, 4, false, 0);

        // Toggle flips twice (once per `by` step) back to 0.
        assert_eq!(toggle, 0);
        // Only row 0 has CDEF_HAVE_BOTTOM, so backup_2lines runs once targeting tf_dst=1.
        assert_eq!(backend.backups, vec![(1, 0, 0)]);

        // Expect 3 active blocks * 3 planes = 9 calls.
        assert_eq!(backend.calls.len(), 9);
        // Block (by=0, bx=0): RIGHT | BOTTOM
        assert_eq!(backend.calls[0].4, CDEF_HAVE_RIGHT | CDEF_HAVE_BOTTOM);
        assert_eq!(backend.calls[1].1, 2); // I420 => uv_idx == 2 (4x4)
                                           // Block (by=0, bx=2): LEFT | BOTTOM
        assert_eq!(backend.calls[3].4, CDEF_HAVE_LEFT | CDEF_HAVE_BOTTOM);
        // Block (by=2, bx=2): LEFT | TOP
        assert_eq!(backend.calls[6].4, CDEF_HAVE_LEFT | CDEF_HAVE_TOP);
        // Secondary strength 3 maps to 4 for luma.
        assert_eq!(backend.calls[0].6, 4);
    }
}
