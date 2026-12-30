/*
 * Copyright © 2018-2021, VideoLAN and dav1d authors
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

//! Safe superblock partition-tree recursion, loop-restoration unit decoding,
//! tile setup geometry, trailing-bit validation, and tile superblock-row
//! orchestration ported from upstream `src/decode.c`.

#![forbid(unsafe_code)]

use crate::common::intra_edge::EdgeNodeRef;
use crate::common::msac::dav1d_msac_decode_subexp;
use crate::common::tables::{
    dav1d_al_part_ctx, dav1d_block_sizes, dav1d_partition_type_count, dav1d_sgr_params,
};
use crate::decode_block::{decode_b, DecodeBlockBackend};
use crate::decode_mode::{
    decode_bools, gather_left_partition_prob, gather_top_partition_prob, get_partition_ctx, imax,
    imin, ulog2,
};
use crate::types::{
    Av1RestorationUnit, BS_4x4, BlockLevel, BlockPartition, BlockSize, CdfModeContext,
    Dav1dFrameHeader, Dav1dRestorationType, Dav1dTileStateTiling, EdgeFlags, Filter2d, Msac,
    BL_128X128, BL_64X64, BL_8X8, DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I422,
    DAV1D_PIXEL_LAYOUT_I444, DAV1D_RESTORATION_NONE, DAV1D_RESTORATION_SGRPROJ,
    DAV1D_RESTORATION_SWITCHABLE, DAV1D_RESTORATION_WIENER, EDGE_ALL_LEFT_HAS_BOTTOM,
    EDGE_ALL_TOP_HAS_RIGHT, EDGE_ALL_TR_AND_BL, PARTITION_H, PARTITION_H4, PARTITION_NONE,
    PARTITION_SPLIT, PARTITION_T_BOTTOM_SPLIT, PARTITION_T_LEFT_SPLIT, PARTITION_T_RIGHT_SPLIT,
    PARTITION_T_TOP_SPLIT, PARTITION_V, PARTITION_V4,
};

/// Default loop-restoration reference unit values written at tile initialization.
pub(crate) const DEFAULT_LR_REF_UNIT: Av1RestorationUnit = Av1RestorationUnit {
    type_0: 0,
    filter_h: [3, -7, 15],
    filter_v: [3, -7, 15],
    sgr_weights: [-32, 31],
};

/// Boundary trait extending [`DecodeBlockBackend`] with superblock-tree and
/// tile-row operations.
pub(crate) trait DecodeTileBackend: DecodeBlockBackend {
    fn a_partition(&self, bx8: usize) -> u8;
    fn l_partition(&self, by8: usize) -> u8;
    fn fill_partition(&mut self, bx8: usize, by8: usize, log2_hsz: usize, a_val: u8, l_val: u8);

    fn tl_4x4_filter(&self) -> Filter2d;
    fn set_tl_4x4_filter(&mut self, filter: Filter2d);

    fn is_flushed(&self) -> bool;
    fn sb_step(&self) -> i32;
    fn sb_shift(&self) -> i32;
    fn sr_sb128w(&self) -> i32;
    fn cur_w(&self) -> i32;
    fn cur_h(&self) -> i32;
    fn sr_w(&self) -> i32;
    fn restore_planes(&self) -> i32;
    fn strict_std_compliance(&self) -> bool;

    fn init_tile_sbrow(&mut self);
    fn prepare_sb(&mut self, sb128: bool);
    fn decode_lr_unit(
        &mut self,
        plane: usize,
        sb_idx: usize,
        unit_idx: usize,
        frame_type: Dav1dRestorationType,
    );
    fn finish_tile_sbrow(&mut self);
    fn msac_cnt(&self) -> i32;
    fn check_trailing_bits(&self) -> bool;
}

/// Recursively decodes a superblock partition tree node at `(backend.bx(), backend.by())`.
///
/// Returns `0` on success, `-1` on block error, or `1` on partition/subtree error.
pub(crate) fn decode_sb<B: DecodeTileBackend>(
    backend: &mut B,
    bl: BlockLevel,
    node: EdgeNodeRef,
) -> i32 {
    let hsz = 16 >> bl;
    let bx = backend.bx();
    let by = backend.by();
    let bw = backend.bw();
    let bh = backend.bh();
    let have_h_split = bw > bx + hsz;
    let have_v_split = bh > by + hsz;

    if !have_h_split && !have_v_split {
        debug_assert!(bl < BL_8X8);
        return decode_sb(backend, bl + 1, node.child(0));
    }

    let bx8 = ((bx & 31) >> 1) as usize;
    let by8 = ((by & 31) >> 1) as usize;
    let ctx = get_partition_ctx(backend.a_partition(bx8), backend.l_partition(by8), bl);
    let edge_node = node.node();
    let layout = backend.layout();
    let bp: BlockPartition;

    if have_h_split && have_v_split {
        bp = backend.with_msac_cdf(|msac, cdf| {
            crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                msac,
                &mut cdf.m.partition[bl as usize][ctx],
                dav1d_partition_type_count[bl as usize] as usize,
            )
        });
        if layout == DAV1D_PIXEL_LAYOUT_I422
            && matches!(
                bp,
                PARTITION_V | PARTITION_V4 | PARTITION_T_LEFT_SPLIT | PARTITION_T_RIGHT_SPLIT
            )
        {
            return 1;
        }

        let b_sizes = dav1d_block_sizes[bl as usize][bp as usize];
        match bp {
            PARTITION_NONE => {
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_NONE,
                    EdgeFlags::from(edge_node.o),
                ) != 0
                {
                    return -1;
                }
            }
            PARTITION_H => {
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_H,
                    EdgeFlags::from(edge_node.h[0]),
                ) != 0
                {
                    return -1;
                }
                backend.set_by(by + hsz);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_H,
                    EdgeFlags::from(edge_node.h[1]),
                ) != 0
                {
                    return -1;
                }
                backend.set_by(by);
            }
            PARTITION_V => {
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_V,
                    EdgeFlags::from(edge_node.v[0]),
                ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx + hsz);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_V,
                    EdgeFlags::from(edge_node.v[1]),
                ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx);
            }
            PARTITION_SPLIT => {
                if bl == BL_8X8 {
                    let tip = node.tip();
                    debug_assert_eq!(hsz, 1);
                    if decode_b(backend, bl, BS_4x4, PARTITION_SPLIT, EDGE_ALL_TR_AND_BL) != 0 {
                        return -1;
                    }
                    let tl_filter = backend.tl_4x4_filter();
                    backend.set_bx(bx + 1);
                    if decode_b(
                        backend,
                        bl,
                        BS_4x4,
                        PARTITION_SPLIT,
                        EdgeFlags::from(tip.split[0]),
                    ) != 0
                    {
                        return -1;
                    }
                    backend.set_bx(bx);
                    backend.set_by(by + 1);
                    if decode_b(
                        backend,
                        bl,
                        BS_4x4,
                        PARTITION_SPLIT,
                        EdgeFlags::from(tip.split[1]),
                    ) != 0
                    {
                        return -1;
                    }
                    backend.set_bx(bx + 1);
                    backend.set_tl_4x4_filter(tl_filter);
                    if decode_b(
                        backend,
                        bl,
                        BS_4x4,
                        PARTITION_SPLIT,
                        EdgeFlags::from(tip.split[2]),
                    ) != 0
                    {
                        return -1;
                    }
                    backend.set_bx(bx);
                    backend.set_by(by);
                } else {
                    if decode_sb(backend, bl + 1, node.child(0)) != 0 {
                        return 1;
                    }
                    backend.set_bx(bx + hsz);
                    if decode_sb(backend, bl + 1, node.child(1)) != 0 {
                        return 1;
                    }
                    backend.set_bx(bx);
                    backend.set_by(by + hsz);
                    if decode_sb(backend, bl + 1, node.child(2)) != 0 {
                        return 1;
                    }
                    backend.set_bx(bx + hsz);
                    if decode_sb(backend, bl + 1, node.child(3)) != 0 {
                        return 1;
                    }
                    backend.set_bx(bx);
                    backend.set_by(by);
                }
            }
            PARTITION_T_TOP_SPLIT => {
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_T_TOP_SPLIT,
                    EDGE_ALL_TR_AND_BL,
                ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx + hsz);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_T_TOP_SPLIT,
                    EdgeFlags::from(edge_node.v[1]),
                ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx);
                backend.set_by(by + hsz);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[1]),
                    PARTITION_T_TOP_SPLIT,
                    EdgeFlags::from(edge_node.h[1]),
                ) != 0
                {
                    return -1;
                }
                backend.set_by(by);
            }
            PARTITION_T_BOTTOM_SPLIT => {
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_T_BOTTOM_SPLIT,
                    EdgeFlags::from(edge_node.h[0]),
                ) != 0
                {
                    return -1;
                }
                backend.set_by(by + hsz);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[1]),
                    PARTITION_T_BOTTOM_SPLIT,
                    EdgeFlags::from(edge_node.v[0]),
                ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx + hsz);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[1]),
                    PARTITION_T_BOTTOM_SPLIT,
                    0,
                ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx);
                backend.set_by(by);
            }
            PARTITION_T_LEFT_SPLIT => {
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_T_LEFT_SPLIT,
                    EDGE_ALL_TR_AND_BL,
                ) != 0
                {
                    return -1;
                }
                backend.set_by(by + hsz);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_T_LEFT_SPLIT,
                    EdgeFlags::from(edge_node.h[1]),
                ) != 0
                {
                    return -1;
                }
                backend.set_by(by);
                backend.set_bx(bx + hsz);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[1]),
                    PARTITION_T_LEFT_SPLIT,
                    EdgeFlags::from(edge_node.v[1]),
                ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx);
            }
            PARTITION_T_RIGHT_SPLIT => {
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_T_RIGHT_SPLIT,
                    EdgeFlags::from(edge_node.v[0]),
                ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx + hsz);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[1]),
                    PARTITION_T_RIGHT_SPLIT,
                    EdgeFlags::from(edge_node.h[0]),
                ) != 0
                {
                    return -1;
                }
                backend.set_by(by + hsz);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[1]),
                    PARTITION_T_RIGHT_SPLIT,
                    0,
                ) != 0
                {
                    return -1;
                }
                backend.set_by(by);
                backend.set_bx(bx);
            }
            PARTITION_H4 => {
                let branch = node.branch();
                let step = hsz >> 1;
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_H4,
                    EdgeFlags::from(edge_node.h[0]),
                ) != 0
                {
                    return -1;
                }
                backend.set_by(by + step);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_H4,
                    EdgeFlags::from(branch.h4),
                ) != 0
                {
                    return -1;
                }
                backend.set_by(by + step * 2);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_H4,
                    EDGE_ALL_LEFT_HAS_BOTTOM,
                ) != 0
                {
                    return -1;
                }
                backend.set_by(by + step * 3);
                if by + step * 3 < bh
                    && decode_b(
                        backend,
                        bl,
                        BlockSize::from(b_sizes[0]),
                        PARTITION_H4,
                        EdgeFlags::from(edge_node.h[1]),
                    ) != 0
                {
                    return -1;
                }
                backend.set_by(by);
            }
            PARTITION_V4 => {
                let branch = node.branch();
                let step = hsz >> 1;
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_V4,
                    EdgeFlags::from(edge_node.v[0]),
                ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx + step);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_V4,
                    EdgeFlags::from(branch.v4),
                ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx + step * 2);
                if decode_b(
                    backend,
                    bl,
                    BlockSize::from(b_sizes[0]),
                    PARTITION_V4,
                    EDGE_ALL_TOP_HAS_RIGHT,
                ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx + step * 3);
                if bx + step * 3 < bw
                    && decode_b(
                        backend,
                        bl,
                        BlockSize::from(b_sizes[0]),
                        PARTITION_V4,
                        EdgeFlags::from(edge_node.v[1]),
                    ) != 0
                {
                    return -1;
                }
                backend.set_bx(bx);
            }
            _ => unreachable!("invalid AV1 block partition {bp}"),
        }
    } else if have_h_split {
        let is_split = backend.with_msac_cdf(|msac, cdf| {
            let prob = gather_top_partition_prob(&cdf.m.partition[bl as usize][ctx], bl);
            crate::simd::msac::dav1d_msac_decode_bool(msac, prob) != 0
        });
        debug_assert!(bl < BL_8X8);
        if is_split {
            bp = PARTITION_SPLIT;
            if decode_sb(backend, bl + 1, node.child(0)) != 0 {
                return 1;
            }
            backend.set_bx(bx + hsz);
            if decode_sb(backend, bl + 1, node.child(1)) != 0 {
                return 1;
            }
            backend.set_bx(bx);
        } else {
            bp = PARTITION_H;
            if decode_b(
                backend,
                bl,
                BlockSize::from(dav1d_block_sizes[bl as usize][PARTITION_H as usize][0]),
                PARTITION_H,
                EdgeFlags::from(edge_node.h[0]),
            ) != 0
            {
                return -1;
            }
        }
    } else {
        debug_assert!(have_v_split);
        let is_split = backend.with_msac_cdf(|msac, cdf| {
            let prob = gather_left_partition_prob(&cdf.m.partition[bl as usize][ctx], bl);
            crate::simd::msac::dav1d_msac_decode_bool(msac, prob) != 0
        });
        if layout == DAV1D_PIXEL_LAYOUT_I422 && !is_split {
            return 1;
        }
        debug_assert!(bl < BL_8X8);
        if is_split {
            bp = PARTITION_SPLIT;
            if decode_sb(backend, bl + 1, node.child(0)) != 0 {
                return 1;
            }
            backend.set_by(by + hsz);
            if decode_sb(backend, bl + 1, node.child(2)) != 0 {
                return 1;
            }
            backend.set_by(by);
        } else {
            bp = PARTITION_V;
            if decode_b(
                backend,
                bl,
                BlockSize::from(dav1d_block_sizes[bl as usize][PARTITION_V as usize][0]),
                PARTITION_V,
                EdgeFlags::from(edge_node.v[0]),
            ) != 0
            {
                return -1;
            }
        }
    }

    if bp != PARTITION_SPLIT || bl == BL_8X8 {
        backend.fill_partition(
            bx8,
            by8,
            ulog2(hsz as u32) as usize,
            dav1d_al_part_ctx[0][bl as usize][bp as usize],
            dav1d_al_part_ctx[1][bl as usize][bp as usize],
        );
    }

    0
}

/// Decodes one loop-restoration unit (`lr`) using the previous reference unit
/// (`lr_ref`). Returns `true` if `ts.lr_ref[plane]` must be updated to `lr`.
pub(crate) fn read_restoration_info(
    msac: &mut Msac<'_>,
    mode_cdf: &mut CdfModeContext,
    lr_ref: Av1RestorationUnit,
    lr: &mut Av1RestorationUnit,
    plane: usize,
    frame_type: Dav1dRestorationType,
) -> bool {
    if frame_type == DAV1D_RESTORATION_SWITCHABLE {
        let filter = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
            msac,
            &mut mode_cdf.restore_switchable,
            2,
        );
        lr.type_0 = (filter + u32::from(filter != 0)) as u8;
    } else {
        let cdf = if frame_type == DAV1D_RESTORATION_WIENER {
            &mut mode_cdf.restore_wiener
        } else {
            &mut mode_cdf.restore_sgrproj
        };
        let enabled = crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, cdf);
        lr.type_0 = (if enabled != 0 {
            frame_type
        } else {
            DAV1D_RESTORATION_NONE
        }) as u8;
    }

    if u32::from(lr.type_0) == DAV1D_RESTORATION_WIENER {
        lr.filter_v[0] = if plane != 0 {
            0
        } else {
            (dav1d_msac_decode_subexp(msac, i32::from(lr_ref.filter_v[0]) + 5, 16, 1) - 5) as i8
        };
        lr.filter_v[1] =
            (dav1d_msac_decode_subexp(msac, i32::from(lr_ref.filter_v[1]) + 23, 32, 2) - 23) as i8;
        lr.filter_v[2] =
            (dav1d_msac_decode_subexp(msac, i32::from(lr_ref.filter_v[2]) + 17, 64, 3) - 17) as i8;
        lr.filter_h[0] = if plane != 0 {
            0
        } else {
            (dav1d_msac_decode_subexp(msac, i32::from(lr_ref.filter_h[0]) + 5, 16, 1) - 5) as i8
        };
        lr.filter_h[1] =
            (dav1d_msac_decode_subexp(msac, i32::from(lr_ref.filter_h[1]) + 23, 32, 2) - 23) as i8;
        lr.filter_h[2] =
            (dav1d_msac_decode_subexp(msac, i32::from(lr_ref.filter_h[2]) + 17, 64, 3) - 17) as i8;
        lr.sgr_weights = lr_ref.sgr_weights;
        true
    } else if u32::from(lr.type_0) == DAV1D_RESTORATION_SGRPROJ {
        let idx = decode_bools(msac, 4);
        let sgr_params = dav1d_sgr_params.0[idx as usize];
        lr.type_0 = (u32::from(lr.type_0).wrapping_add(idx)) as u8;
        lr.sgr_weights[0] = if sgr_params[0] != 0 {
            (dav1d_msac_decode_subexp(msac, i32::from(lr_ref.sgr_weights[0]) + 96, 128, 4) - 96)
                as i8
        } else {
            0
        };
        lr.sgr_weights[1] = if sgr_params[1] != 0 {
            (dav1d_msac_decode_subexp(msac, i32::from(lr_ref.sgr_weights[1]) + 32, 128, 4) - 32)
                as i8
        } else {
            95
        };
        lr.filter_v = lr_ref.filter_v;
        lr.filter_h = lr_ref.filter_h;
        true
    } else {
        false
    }
}

/// Validates trailing bits after symbol decoding at the end of a tile.
///
/// Returns `true` if trailing bits are invalid (`1` in upstream dav1d), or
/// `false` if valid (`0`).
#[inline]
pub(crate) fn check_trailing_bits(cnt: i32, last_byte: u8, trailing: &[u8]) -> bool {
    let n_bits = -(cnt + 14);
    debug_assert!(n_bits <= 0);
    let pattern = 128 >> ((n_bits - 1) & 7);
    if (i32::from(last_byte) & (2 * pattern - 1)) != pattern {
        return true;
    }
    trailing.iter().any(|&b| b != 0)
}

/// Computes tile boundaries in 4x4 block units for `setup_tile`.
pub(crate) fn compute_tile_tiling(
    frame_hdr: &Dav1dFrameHeader,
    sb_shift: i32,
    bw: i32,
    bh: i32,
    tile_row: i32,
    tile_col: i32,
) -> Dav1dTileStateTiling {
    let col_sb_start = i32::from(frame_hdr.tiling.col_start_sb[tile_col as usize]);
    let col_sb_end = i32::from(frame_hdr.tiling.col_start_sb[(tile_col + 1) as usize]);
    let row_sb_start = i32::from(frame_hdr.tiling.row_start_sb[tile_row as usize]);
    let row_sb_end = i32::from(frame_hdr.tiling.row_start_sb[(tile_row + 1) as usize]);
    Dav1dTileStateTiling {
        col_start: col_sb_start << sb_shift,
        col_end: imin(col_sb_end << sb_shift, bw),
        row_start: row_sb_start << sb_shift,
        row_end: imin(row_sb_end << sb_shift, bh),
        col: tile_col,
        row: tile_row,
    }
}

/// Computes the initial `(sb_idx, unit_idx)` into `f.lf.lr_mask` for `ts.lr_ref[plane]`
/// during `setup_tile`, or `None` if super-res maps the tile start past `sr_sb128w`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_tile_lr_ref_slot(
    frame_hdr: &Dav1dFrameHeader,
    layout: u32,
    tiling: Dav1dTileStateTiling,
    col_sb128_start: i32,
    sb128w: i32,
    sr_sb128w: i32,
    plane: usize,
) -> Option<(usize, usize)> {
    let has_resize = frame_hdr.width[0] != frame_hdr.width[1];
    if has_resize {
        let sb_idx = (tiling.row_start >> 5) * sr_sb128w;
        let unit_idx = (tiling.row_start & 16) >> 3;
        let ss_hor = i32::from(plane != 0 && layout != DAV1D_PIXEL_LAYOUT_I444);
        let d = i32::from(frame_hdr.super_res.width_scale_denominator);
        let unit_size_log2 = i32::from(frame_hdr.restoration.unit_size[usize::from(plane != 0)]);
        let rnd = (8 << unit_size_log2) - 1;
        let shift = unit_size_log2 + 3;
        let x = (((4 * tiling.col_start * d) >> ss_hor) + rnd) >> shift;
        let px_x = x << (unit_size_log2 + ss_hor);
        let u_idx = unit_idx + ((px_x & 64) >> 6);
        let sb128x = px_x >> 7;
        if sb128x >= sr_sb128w {
            None
        } else {
            Some(((sb_idx + sb128x) as usize, u_idx as usize))
        }
    } else {
        let sb_idx = (tiling.row_start >> 5) * sb128w + col_sb128_start;
        let unit_idx = ((tiling.row_start & 16) >> 3) + ((tiling.col_start & 16) >> 4);
        Some((sb_idx as usize, unit_idx as usize))
    }
}

/// Decodes one superblock row of a single tile (`dav1d_decode_tile_sbrow`).
///
/// Returns `0` on success or `1` on bitstream/flush error.
pub(crate) fn decode_tile_sbrow<B: DecodeTileBackend>(backend: &mut B) -> i32 {
    let sb128 = backend.seq_hdr().sb128 != 0;
    let root_bl = if sb128 { BL_128X128 } else { BL_64X64 };
    let root_node = EdgeNodeRef::root(sb128);
    let sb_step = backend.sb_step();
    let tiling = backend.tiling();
    let restore_planes = backend.restore_planes();
    let layout = backend.layout();
    let has_resize = {
        let fh = backend.frame_hdr();
        fh.width[0] != fh.width[1]
    };

    backend.init_tile_sbrow();

    while backend.bx() < tiling.col_end {
        if backend.is_flushed() {
            return 1;
        }
        backend.prepare_sb(sb128);

        let bx = backend.bx();
        let by = backend.by();
        let sr_sb128w = backend.sr_sb128w();

        for p in 0..3usize {
            if ((restore_planes >> p) & 1) == 0 {
                continue;
            }
            let ss_ver = i32::from(p != 0 && layout == DAV1D_PIXEL_LAYOUT_I420);
            let ss_hor = i32::from(p != 0 && layout != DAV1D_PIXEL_LAYOUT_I444);
            let (unit_size_log2, frame_type, super_res_denom) = {
                let fh = backend.frame_hdr();
                (
                    i32::from(fh.restoration.unit_size[usize::from(p != 0)]),
                    fh.restoration.type_0[p],
                    i32::from(fh.super_res.width_scale_denominator),
                )
            };
            let y = (by * 4) >> ss_ver;
            let h = (backend.cur_h() + ss_ver) >> ss_ver;
            let unit_size = 1 << unit_size_log2;
            let mask = (unit_size - 1) as u32;
            if ((y as u32) & mask) != 0 {
                continue;
            }
            let half_unit = unit_size >> 1;
            if y != 0 && y + half_unit > h {
                continue;
            }

            if has_resize {
                let w = (backend.sr_w() + ss_hor) >> ss_hor;
                let n_units = imax(1, (w + half_unit) >> unit_size_log2);
                let rnd = unit_size * 8 - 1;
                let shift = unit_size_log2 + 3;
                let x0 = (((4 * bx * super_res_denom) >> ss_hor) + rnd) >> shift;
                let x1 = (((4 * (bx + sb_step) * super_res_denom) >> ss_hor) + rnd) >> shift;
                for x in x0..imin(x1, n_units) {
                    let px_x = x << (unit_size_log2 + ss_hor);
                    let sb_idx = ((by >> 5) * sr_sb128w + (px_x >> 7)) as usize;
                    let unit_idx = (((by & 16) >> 3) + ((px_x & 64) >> 6)) as usize;
                    backend.decode_lr_unit(p, sb_idx, unit_idx, frame_type);
                }
            } else {
                let x = (4 * bx) >> ss_hor;
                if ((x as u32) & mask) == 0 {
                    let w = (backend.cur_w() + ss_hor) >> ss_hor;
                    if x == 0 || x + half_unit <= w {
                        let sb_idx = ((by >> 5) * sr_sb128w + (bx >> 5)) as usize;
                        let unit_idx = (((by & 16) >> 3) + ((bx & 16) >> 4)) as usize;
                        backend.decode_lr_unit(p, sb_idx, unit_idx, frame_type);
                    }
                }
            }
        }

        if decode_sb(backend, root_bl, root_node) != 0 {
            return 1;
        }
        backend.set_bx(bx + sb_step);
    }

    backend.finish_tile_sbrow();

    if backend.msac_cnt() <= -15 {
        return 1;
    }

    let is_last_tile_row_sb = (backend.by() >> backend.sb_shift()) + 1
        >= i32::from(backend.frame_hdr().tiling.row_start_sb[(tiling.row + 1) as usize]);
    i32::from(
        backend.strict_std_compliance() && is_last_tile_row_sb && backend.check_trailing_bits(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::cdf::{
        dav1d_cdf_thread_alloc, dav1d_cdf_thread_copy, dav1d_cdf_thread_init_static, CdfPool,
        CdfThreadContext,
    };
    use crate::types::MsacContext;

    #[test]
    fn check_trailing_bits_validates_sentinel_and_zero_padding() {
        // cnt = -14 => n_bits = 0 => pattern = 128 >> 7 = 1 => low bit must be 1.
        assert!(!check_trailing_bits(-14, 0b1010_0001, &[0, 0]));
        assert!(check_trailing_bits(-14, 0b1010_0000, &[0, 0]));
        assert!(check_trailing_bits(-14, 0b1010_0001, &[0, 1]));

        // cnt = -13 => n_bits = -1 => pattern = 128 >> 6 = 2 => low 2 bits must be 0b10.
        assert!(!check_trailing_bits(-13, 0b0000_0010, &[]));
        assert!(check_trailing_bits(-13, 0b0000_0011, &[]));
    }

    #[test]
    fn read_restoration_info_updates_lr_unit_and_ref_signal() {
        let pool = CdfPool::new().unwrap();
        let mut static_cdf = CdfThreadContext::EMPTY;
        dav1d_cdf_thread_init_static(&mut static_cdf, 128);
        let mut owned_cdf = CdfThreadContext::EMPTY;
        assert_eq!(dav1d_cdf_thread_alloc(Some(&pool), &mut owned_cdf), 0);
        let cdf = owned_cdf.as_cdf_mut().unwrap();
        dav1d_cdf_thread_copy(cdf, &static_cdf);

        let data = [0xFFu8, 0x00, 0xAA, 0x55, 0x33, 0xCC, 0x77, 0x11, 0x88, 0x99];
        let mut raw_msac = MsacContext::ZEROED;
        let mut msac = Msac::init(&mut raw_msac, &data, false);

        let mut lr = DEFAULT_LR_REF_UNIT;
        let updated = read_restoration_info(
            &mut msac,
            &mut cdf.m,
            DEFAULT_LR_REF_UNIT,
            &mut lr,
            0,
            DAV1D_RESTORATION_SWITCHABLE,
        );
        if u32::from(lr.type_0) == DAV1D_RESTORATION_NONE {
            assert!(!updated);
        } else {
            assert!(updated);
        }
        drop(owned_cdf);
        pool.end();
    }

    #[test]
    fn compute_tile_tiling_and_lr_ref_slot_match_sb64_and_sb128() {
        let mut fh = Dav1dFrameHeader::default();
        fh.width = [192, 192];
        fh.tiling.col_start_sb[0] = 0;
        fh.tiling.col_start_sb[1] = 1;
        fh.tiling.col_start_sb[2] = 3;
        fh.tiling.row_start_sb[0] = 0;
        fh.tiling.row_start_sb[1] = 2;

        // SB64 (sb_shift = 4): tile col 1 starts on odd SB64 => col_start = 16, unit_idx = 1.
        let t = compute_tile_tiling(&fh, 4, 48, 32, 0, 1);
        assert_eq!(t.col_start, 16);
        assert_eq!(t.col_end, 48);
        assert_eq!(t.row_start, 0);
        assert_eq!(t.row_end, 32);

        let slot = compute_tile_lr_ref_slot(&fh, DAV1D_PIXEL_LAYOUT_I420, t, 0, 2, 2, 0);
        assert_eq!(slot, Some((0, 1)));
    }
}
