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

//! Thin, documented `unsafe` boundary adapters connecting `Dav1dContext`,
//! `Dav1dFrameContext`, `Dav1dTaskContext`, and `Dav1dTileState` to the safe
//! decoding modules ([`crate::decode_mode`], [`crate::decode_block`],
//! [`crate::decode_tile`], and [`crate::decode_frame`]).
//!
//! All field projections from `Dav1dContext`, `Dav1dFrameContext`,
//! `Dav1dTileState`, and `Dav1dTaskContext` use `&raw const` / `&raw mut` so
//! sibling fields touched concurrently by worker threads (such as
//! `ts.progress`, `f.task_thread.*`, `f.lf.*`, and `c.task_thread.*`) are never
//! borrowed. Above-context (`t.a`) reads and writes are strictly scoped to the
//! active tile's column span so neighboring SB64 tiles sharing one 128-px
//! `BlockContext` never alias under Stacked or Tree Borrows.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::ptr;
use core::sync::atomic::Ordering;

use libc::free;

use crate::b16::cdef_tmpl::dav1d_cdef_dsp_init_16bpc;
use crate::b16::filmgrain_tmpl::dav1d_film_grain_dsp_init_16bpc;
use crate::b16::loopfilter_tmpl::dav1d_loop_filter_dsp_init_16bpc;
use crate::b16::looprestoration_tmpl::dav1d_loop_restoration_dsp_init_16bpc;
use crate::b16::mc_tmpl::dav1d_mc_dsp_init_16bpc;
use crate::b8::cdef_tmpl::dav1d_cdef_dsp_init_8bpc;
use crate::b8::filmgrain_tmpl::dav1d_film_grain_dsp_init_8bpc;
use crate::b8::loopfilter_tmpl::dav1d_loop_filter_dsp_init_8bpc;
use crate::b8::looprestoration_tmpl::dav1d_loop_restoration_dsp_init_8bpc;
use crate::b8::mc_tmpl::dav1d_mc_dsp_init_8bpc;
use crate::common::cdf::{
    dav1d_cdf_thread_alloc, dav1d_cdf_thread_copy, dav1d_cdf_thread_init_static,
    dav1d_cdf_thread_ref, dav1d_cdf_thread_unref, dav1d_cdf_thread_update,
};
use crate::common::ctx::memset_pow2;
use crate::common::data::dav1d_data_unref;
use crate::common::lf_mask::{
    dav1d_calc_eih, dav1d_calc_lf_values, dav1d_create_lf_mask_inter, dav1d_create_lf_mask_intra,
    LfMaskOutput,
};
use crate::common::log::log;
use crate::common::msac::dav1d_msac_init;
use crate::common::picture::{
    dav1d_picture_alloc_copy, dav1d_picture_get_event_flags, dav1d_picture_ref,
    dav1d_picture_unref, dav1d_thread_picture_alloc, dav1d_thread_picture_ref,
    dav1d_thread_picture_unref, PictureAllocator, ThreadPictureFrame, ThreadPictureStream,
};
use crate::common::r#ref::Dav1dRef;
use crate::common::refmvs::{
    dav1d_refmvs_init_frame, dav1d_refmvs_load_tmvs, dav1d_refmvs_save_tmvs, dav1d_refmvs_splat_mv,
    dav1d_refmvs_tile_sbrow_init,
};
use crate::common::tables::dav1d_block_dimensions;
use crate::common::thread_task::dav1d_task_run_frame;
use crate::decode_block::{BlockCommon, DecodeBlockBackend, InterBlockInfo};
use crate::decode_frame::{
    compute_cdef_line_layout, compute_frame_geometry, compute_gmv_warp_allowed_one,
    compute_jnt_weights, compute_lr_line_layout, compute_qm_table, compute_resize_params,
    compute_restore_planes, fill_start_of_tile_row, parse_tile_group, validate_ref_picture,
};
use crate::decode_mode::{findoddzero, imin, init_quant_tables, reset_context, NeighborRefs};
use crate::decode_tile::{
    check_trailing_bits, compute_tile_lr_ref_slot, compute_tile_tiling, decode_tile_sbrow,
    read_restoration_info, DecodeTileBackend, DEFAULT_LR_REF_UNIT,
};
use crate::ipred_dsp::{dav1d_intra_pred_dsp_init_16bpc, dav1d_intra_pred_dsp_init_8bpc};
use crate::itx_dsp::{dav1d_itx_dsp_init_16bpc, dav1d_itx_dsp_init_8bpc};
use crate::platform::{alloc_aligned, free_aligned, malloc};
use crate::recon_dsp::{
    dav1d_backup_ipred_edge_16bpc, dav1d_backup_ipred_edge_8bpc, dav1d_copy_pal_block_uv_16bpc,
    dav1d_copy_pal_block_uv_8bpc, dav1d_copy_pal_block_y_16bpc, dav1d_copy_pal_block_y_8bpc,
    dav1d_filter_sbrow_16bpc, dav1d_filter_sbrow_8bpc, dav1d_filter_sbrow_cdef_16bpc,
    dav1d_filter_sbrow_cdef_8bpc, dav1d_filter_sbrow_deblock_cols_16bpc,
    dav1d_filter_sbrow_deblock_cols_8bpc, dav1d_filter_sbrow_deblock_rows_16bpc,
    dav1d_filter_sbrow_deblock_rows_8bpc, dav1d_filter_sbrow_lr_16bpc, dav1d_filter_sbrow_lr_8bpc,
    dav1d_filter_sbrow_resize_16bpc, dav1d_filter_sbrow_resize_8bpc, dav1d_read_pal_plane_16bpc,
    dav1d_read_pal_plane_8bpc, dav1d_read_pal_uv_16bpc, dav1d_read_pal_uv_8bpc,
    dav1d_recon_b_inter_16bpc, dav1d_recon_b_inter_8bpc, dav1d_recon_b_intra_16bpc,
    dav1d_recon_b_intra_8bpc,
};
use crate::types::*;

/// Narrow raw-pointer sink for `dav1d_create_lf_mask_{intra,inter}` that
/// projects individual `u16` mask words and individual channel bytes of
/// `lf.level` without forming overlapping `&mut Av1Filter` or `&mut [u8; 4]`
/// borrows while sibling threads run on other quadrants or channels (#573).
struct RawLfMaskOutput {
    mask: *mut Av1Filter,
    level: *mut [u8; 4],
    b4_stride: isize,
}

impl LfMaskOutput for RawLfMaskOutput {
    #[inline(always)]
    fn or_y(&mut self, dir: usize, pos: usize, lvl: usize, sidx: usize, mask: u16) {
        // SAFETY: The caller holds exclusive access to this quadrant's `(dir, pos, sidx)`
        // slot inside `self.mask`; raw projection avoids borrowing sibling quadrants.
        unsafe {
            *(&raw mut (*self.mask).filter_y[dir][pos][lvl][sidx]) |= mask;
        }
    }

    #[inline(always)]
    fn or_uv(&mut self, dir: usize, pos: usize, lvl: usize, sidx: usize, mask: u16) {
        // SAFETY: Same quadrant exclusivity as `or_y`.
        unsafe {
            *(&raw mut (*self.mask).filter_uv[dir][pos][lvl][sidx]) |= mask;
        }
    }

    #[inline(always)]
    fn write_level_y(&mut self, x: usize, y: usize, v_lvl: u8, h_lvl: u8) {
        // SAFETY: Writes only luma channel bytes `[0]` and `[1]` at `(x, y)` without
        // forming `&mut [u8; 4]`, staying disjoint from concurrent chroma accesses.
        unsafe {
            let entry = self
                .level
                .offset((y as isize) * self.b4_stride + (x as isize))
                .cast::<u8>();
            *entry = v_lvl;
            *entry.add(1) = h_lvl;
        }
    }

    #[inline(always)]
    fn write_level_uv(&mut self, x: usize, y: usize, u_lvl: u8, v_lvl: u8) {
        // SAFETY: Writes only chroma channel bytes `[2]` and `[3]` at `(x, y)` without
        // forming `&mut [u8; 4]`, staying disjoint from concurrent luma loopfilter reads.
        unsafe {
            let entry = self
                .level
                .offset((y as isize) * self.b4_stride + (x as isize))
                .cast::<u8>();
            *entry.add(2) = u_lvl;
            *entry.add(3) = v_lvl;
        }
    }
}

/// Fills `[off .. off + (1 << log2_len)]` at raw array pointer `base` without
/// ever forming a whole-array `&mut [T; N]` reference.
///
/// # Safety
/// `base.add(off .. off + (1 << log2_len))` must lie within a single valid,
/// initialized allocation exclusively owned by the current thread.
#[inline(always)]
unsafe fn fill_raw_pow2<T: Copy>(base: *mut T, off: usize, log2_len: usize, val: T) {
    let len = 1usize << log2_len;
    // SAFETY: caller guarantees disjoint ownership of `[off..off + len]`.
    let slice = unsafe { core::slice::from_raw_parts_mut(base.add(off), len) };
    memset_pow2(slice, log2_len, val);
}

#[inline(always)]
fn build_intra_av1_block(common: &BlockCommon, intra: &Av1BlockIntra) -> Av1Block {
    Av1Block {
        bl: common.bl,
        bs: common.bs,
        bp: common.bp,
        intra: common.intra,
        seg_id: common.seg_id,
        skip_mode: common.skip_mode,
        skip: common.skip,
        uvtx: common.uvtx,
        c2rust_unnamed: Av1BlockPrediction {
            c2rust_unnamed: *intra,
        },
    }
}

#[inline(always)]
fn build_inter_av1_block(common: &BlockCommon, inter: &InterBlockInfo) -> Av1Block {
    Av1Block {
        bl: common.bl,
        bs: common.bs,
        bp: common.bp,
        intra: common.intra,
        seg_id: common.seg_id,
        skip_mode: common.skip_mode,
        skip: common.skip,
        uvtx: common.uvtx,
        c2rust_unnamed: Av1BlockPrediction {
            c2rust_unnamed_0: Av1BlockInter {
                c2rust_unnamed: Av1BlockInterMotion {
                    c2rust_unnamed: Av1BlockInterMv {
                        mv: inter.mv,
                        wedge_idx: inter.wedge_idx,
                        mask_sign: inter.mask_sign,
                        interintra_mode: inter.interintra_mode,
                    },
                },
                comp_type: inter.comp_type,
                inter_mode: inter.inter_mode,
                motion_mode: inter.motion_mode,
                drl_idx: inter.drl_idx,
                ref_0: inter.ref_0,
                max_ytx: inter.max_ytx,
                filter2d: inter.filter2d,
                interintra_type: inter.interintra_type,
                tx_split0: inter.tx_split0,
                tx_split1: inter.tx_split1,
            },
        },
    }
}

/// Thin raw-pointer adapter implementing [`DecodeBlockBackend`] and
/// [`DecodeTileBackend`] for one tile superblock row.
struct RawTileDecodeBackend {
    t: *mut Dav1dTaskContext,
    f: *const Dav1dFrameContext,
    ts: *mut Dav1dTileState,
    c: *const Dav1dContext,
}

impl RawTileDecodeBackend {
    #[inline(always)]
    fn a_ptr(&self) -> *mut BlockContext {
        // SAFETY: `self.t` is owned by this worker; `t.a` is never aliased by
        // sibling threads except on disjoint 16-column SB64 halves.
        unsafe { *(&raw const (*self.t).a) }
    }
}

impl DecodeBlockBackend for RawTileDecodeBackend {
    #[inline(always)]
    fn seq_hdr(&self) -> &Dav1dSequenceHeader {
        // SAFETY: `f.seq_hdr` is immutable for the entire frame decode.
        unsafe { &*(*(&raw const (*self.f).seq_hdr)) }
    }

    #[inline(always)]
    fn frame_hdr(&self) -> &Dav1dFrameHeader {
        // SAFETY: `f.frame_hdr` is immutable after `dav1d_submit_frame` finishes
        // computing `gmv` shear parameters before tile workers start.
        unsafe { &*(*(&raw const (*self.f).frame_hdr)) }
    }

    #[inline(always)]
    fn layout(&self) -> Dav1dPixelLayout {
        // SAFETY: `f.cur.p.layout` is immutable for the entire frame decode.
        unsafe { *(&raw const (*self.f).cur.p.layout) }
    }

    #[inline(always)]
    fn bw(&self) -> i32 {
        // SAFETY: immutable frame geometry field.
        unsafe { *(&raw const (*self.f).bw) }
    }

    #[inline(always)]
    fn bh(&self) -> i32 {
        // SAFETY: immutable frame geometry field.
        unsafe { *(&raw const (*self.f).bh) }
    }

    #[inline(always)]
    fn tiling(&self) -> Dav1dTileStateTiling {
        // SAFETY: `ts.tiling` is initialized in `setup_tile` and read-only during tile decode.
        unsafe { *(&raw const (*self.ts).tiling) }
    }

    #[inline(always)]
    fn svc_scale_x(&self, ref_idx: usize) -> i32 {
        // SAFETY: `f.svc` is immutable during frame decode.
        unsafe { *(&raw const (*self.f).svc[ref_idx][0].scale) }
    }

    #[inline(always)]
    fn ref_frame_offset(&self, ref_idx: usize) -> u8 {
        // SAFETY: `f.refp[ref_idx].p.frame_hdr` is valid and immutable for inter frames.
        unsafe {
            let hdr = *(&raw const (*self.f).refp[ref_idx].p.frame_hdr);
            *(&raw const (*hdr).frame_offset)
        }
    }

    #[inline(always)]
    fn rf(&self) -> &RefMvsFrame {
        // SAFETY: `f.rf` is interior-mutable via atomics and read-only structurally.
        unsafe { &*(&raw const (*self.f).rf) }
    }

    #[inline(always)]
    fn rt(&self) -> &RefMvsTile {
        // SAFETY: `t.rt` is thread-local to this worker.
        unsafe { &*(&raw const (*self.t).rt) }
    }

    #[inline(always)]
    fn bx(&self) -> i32 {
        // SAFETY: `t.bx` is thread-local to this worker.
        unsafe { *(&raw const (*self.t).bx) }
    }

    #[inline(always)]
    fn by(&self) -> i32 {
        // SAFETY: `t.by` is thread-local to this worker.
        unsafe { *(&raw const (*self.t).by) }
    }

    #[inline(always)]
    fn set_bx(&mut self, bx: i32) {
        // SAFETY: `t.bx` is thread-local to this worker.
        unsafe { *(&raw mut (*self.t).bx) = bx }
    }

    #[inline(always)]
    fn set_by(&mut self, by: i32) {
        // SAFETY: `t.by` is thread-local to this worker.
        unsafe { *(&raw mut (*self.t).by) = by }
    }

    #[inline(always)]
    fn a_seg_pred(&self, bx4: usize) -> u8 {
        let a = self.a_ptr();
        // SAFETY: reads only this tile's column `bx4` via raw projection.
        unsafe { *(&raw const (*a).seg_pred).cast::<u8>().add(bx4) }
    }

    #[inline(always)]
    fn l_seg_pred(&self, by4: usize) -> u8 {
        // SAFETY: `t.l` is thread-local.
        unsafe { *(&raw const (*self.t).l.seg_pred).cast::<u8>().add(by4) }
    }

    #[inline(always)]
    fn a_skip_mode(&self, bx4: usize) -> u8 {
        let a = self.a_ptr();
        // SAFETY: reads only this tile's column `bx4` via raw projection.
        unsafe { *(&raw const (*a).skip_mode).cast::<u8>().add(bx4) }
    }

    #[inline(always)]
    fn l_skip_mode(&self, by4: usize) -> u8 {
        // SAFETY: `t.l` is thread-local.
        unsafe { *(&raw const (*self.t).l.skip_mode).cast::<u8>().add(by4) }
    }

    #[inline(always)]
    fn a_skip(&self, bx4: usize) -> u8 {
        let a = self.a_ptr();
        // SAFETY: reads only this tile's column `bx4` via raw projection.
        unsafe { *(&raw const (*a).skip).cast::<u8>().add(bx4) }
    }

    #[inline(always)]
    fn l_skip(&self, by4: usize) -> u8 {
        // SAFETY: `t.l` is thread-local.
        unsafe { *(&raw const (*self.t).l.skip).cast::<u8>().add(by4) }
    }

    #[inline(always)]
    fn a_intra(&self, bx4: usize) -> u8 {
        let a = self.a_ptr();
        // SAFETY: reads only this tile's column `bx4` via raw projection.
        unsafe { *(&raw const (*a).intra).cast::<u8>().add(bx4) }
    }

    #[inline(always)]
    fn l_intra(&self, by4: usize) -> u8 {
        // SAFETY: `t.l` is thread-local.
        unsafe { *(&raw const (*self.t).l.intra).cast::<u8>().add(by4) }
    }

    #[inline(always)]
    fn a_mode(&self, bx4: usize) -> u8 {
        let a = self.a_ptr();
        // SAFETY: reads only this tile's column `bx4` via raw projection.
        unsafe { *(&raw const (*a).mode).cast::<u8>().add(bx4) }
    }

    #[inline(always)]
    fn l_mode(&self, by4: usize) -> u8 {
        // SAFETY: `t.l` is thread-local.
        unsafe { *(&raw const (*self.t).l.mode).cast::<u8>().add(by4) }
    }

    #[inline(always)]
    fn a_pal_sz(&self, bx4: usize) -> u8 {
        let a = self.a_ptr();
        // SAFETY: reads only this tile's column `bx4` via raw projection.
        unsafe { *(&raw const (*a).pal_sz).cast::<u8>().add(bx4) }
    }

    #[inline(always)]
    fn l_pal_sz(&self, by4: usize) -> u8 {
        // SAFETY: `t.l` is thread-local.
        unsafe { *(&raw const (*self.t).l.pal_sz).cast::<u8>().add(by4) }
    }

    #[inline(always)]
    fn a_tx_intra(&self, bx4: usize) -> i8 {
        let a = self.a_ptr();
        // SAFETY: reads only this tile's column `bx4` via raw projection.
        unsafe { *(&raw const (*a).tx_intra).cast::<i8>().add(bx4) }
    }

    #[inline(always)]
    fn l_tx_intra(&self, by4: usize) -> i8 {
        // SAFETY: `t.l` is thread-local.
        unsafe { *(&raw const (*self.t).l.tx_intra).cast::<i8>().add(by4) }
    }

    #[inline(always)]
    fn a_tx(&self, bx4: usize) -> i8 {
        let a = self.a_ptr();
        // SAFETY: reads only this tile's column `bx4` via raw projection.
        unsafe { *(&raw const (*a).tx).cast::<i8>().add(bx4) }
    }

    #[inline(always)]
    fn l_tx(&self, by4: usize) -> i8 {
        // SAFETY: `t.l` is thread-local.
        unsafe { *(&raw const (*self.t).l.tx).cast::<i8>().add(by4) }
    }

    #[inline(always)]
    fn a_neighbor_refs(&self, bx4: usize) -> NeighborRefs {
        let a = self.a_ptr();
        // SAFETY: reads only this tile's single column `bx4` via raw projection.
        unsafe {
            NeighborRefs {
                intra: *(&raw const (*a).intra).cast::<u8>().add(bx4),
                comp_type: *(&raw const (*a).comp_type).cast::<u8>().add(bx4),
                ref_0: [
                    *(&raw const (*a).ref_0[0]).cast::<i8>().add(bx4),
                    *(&raw const (*a).ref_0[1]).cast::<i8>().add(bx4),
                ],
            }
        }
    }

    #[inline(always)]
    fn l_neighbor_refs(&self, by4: usize) -> NeighborRefs {
        // SAFETY: `t.l` is thread-local.
        unsafe {
            NeighborRefs {
                intra: *(&raw const (*self.t).l.intra).cast::<u8>().add(by4),
                comp_type: *(&raw const (*self.t).l.comp_type).cast::<u8>().add(by4),
                ref_0: [
                    *(&raw const (*self.t).l.ref_0[0]).cast::<i8>().add(by4),
                    *(&raw const (*self.t).l.ref_0[1]).cast::<i8>().add(by4),
                ],
            }
        }
    }

    #[inline(always)]
    fn a_filter_ref(&self, bx4: usize, dir: usize) -> ([i8; 2], u8) {
        let a = self.a_ptr();
        // SAFETY: reads only this tile's single column `bx4` via raw projection.
        unsafe {
            (
                [
                    *(&raw const (*a).ref_0[0]).cast::<i8>().add(bx4),
                    *(&raw const (*a).ref_0[1]).cast::<i8>().add(bx4),
                ],
                *(&raw const (*a).filter[dir]).cast::<u8>().add(bx4),
            )
        }
    }

    #[inline(always)]
    fn l_filter_ref(&self, by4: usize, dir: usize) -> ([i8; 2], u8) {
        // SAFETY: `t.l` is thread-local.
        unsafe {
            (
                [
                    *(&raw const (*self.t).l.ref_0[0]).cast::<i8>().add(by4),
                    *(&raw const (*self.t).l.ref_0[1]).cast::<i8>().add(by4),
                ],
                *(&raw const (*self.t).l.filter[dir]).cast::<u8>().add(by4),
            )
        }
    }

    #[inline(always)]
    fn a_intra_has_odd_zero(&self, bx4: usize, half_w4: usize) -> bool {
        if half_w4 == 0 {
            return false;
        }
        let a = self.a_ptr();
        // SAFETY: `bx4 + 1 + 2 * (half_w4 - 1) == bx4 + 2 * half_w4 - 1 <= bx4 + w4 - 1`,
        // strictly within the current block's columns inside `a.intra`.
        let slice = unsafe {
            core::slice::from_raw_parts(
                (&raw const (*a).intra).cast::<u8>().add(bx4 + 1),
                half_w4 * 2 - 1,
            )
        };
        findoddzero(slice, half_w4)
    }

    #[inline(always)]
    fn l_intra_has_odd_zero(&self, by4: usize, half_h4: usize) -> bool {
        if half_h4 == 0 {
            return false;
        }
        // SAFETY: `t.l.intra` is thread-local and `by4 + 2 * half_h4 <= 32`.
        let slice = unsafe {
            core::slice::from_raw_parts(
                (&raw const (*self.t).l.intra).cast::<u8>().add(by4 + 1),
                half_h4 * 2 - 1,
            )
        };
        findoddzero(slice, half_h4)
    }

    #[inline(always)]
    fn fill_tx(
        &mut self,
        bx4: usize,
        log2_w: usize,
        a_val: i8,
        by4: usize,
        log2_h: usize,
        l_val: i8,
    ) {
        let a = self.a_ptr();
        // SAFETY: `bx4..bx4 + (1 << log2_w)` is exclusively owned by this tile worker;
        // `t.l.tx` is thread-local.
        unsafe {
            fill_raw_pow2((&raw mut (*a).tx).cast::<i8>(), bx4, log2_w, a_val);
            fill_raw_pow2((&raw mut (*self.t).l.tx).cast::<i8>(), by4, log2_h, l_val);
        }
    }

    #[inline(always)]
    fn fill_uvmode(&mut self, cbx4: usize, log2_cw: usize, cby4: usize, log2_ch: usize, val: u8) {
        let a = self.a_ptr();
        // SAFETY: `cbx4..cbx4 + (1 << log2_cw)` is exclusively owned by this tile worker;
        // `t.l.uvmode` is thread-local.
        unsafe {
            fill_raw_pow2((&raw mut (*a).uvmode).cast::<u8>(), cbx4, log2_cw, val);
            fill_raw_pow2(
                (&raw mut (*self.t).l.uvmode).cast::<u8>(),
                cby4,
                log2_ch,
                val,
            );
        }
    }

    #[inline(always)]
    fn update_intra_ctx(
        &mut self,
        bx4: usize,
        by4: usize,
        log2_w: usize,
        log2_h: usize,
        tx_lw: i8,
        tx_lh: i8,
        y_mode_nofilt: u8,
        pal_sz_y: u8,
        pal_sz_uv: u8,
        seg_pred: u8,
        skip: u8,
        is_inter_frame: bool,
    ) {
        let a = self.a_ptr();
        // SAFETY: writes strictly `[bx4..bx4 + (1 << log2_w)]` on `a` (exclusive to
        // this tile worker) and `[by4..by4 + (1 << log2_h)]` on thread-local `t.l`
        // and `t.pal_sz_uv`.
        unsafe {
            let l = &raw mut (*self.t).l;
            for (edge, pal_uv_row, off, log2_len, tx_lsz) in [
                (
                    a,
                    (&raw mut (*self.t).pal_sz_uv[0]).cast::<u8>(),
                    bx4,
                    log2_w,
                    tx_lw,
                ),
                (
                    l,
                    (&raw mut (*self.t).pal_sz_uv[1]).cast::<u8>(),
                    by4,
                    log2_h,
                    tx_lh,
                ),
            ] {
                fill_raw_pow2(
                    (&raw mut (*edge).tx_intra).cast::<i8>(),
                    off,
                    log2_len,
                    tx_lsz,
                );
                fill_raw_pow2((&raw mut (*edge).tx).cast::<i8>(), off, log2_len, tx_lsz);
                fill_raw_pow2(
                    (&raw mut (*edge).mode).cast::<u8>(),
                    off,
                    log2_len,
                    y_mode_nofilt,
                );
                fill_raw_pow2(
                    (&raw mut (*edge).pal_sz).cast::<u8>(),
                    off,
                    log2_len,
                    pal_sz_y,
                );
                fill_raw_pow2(
                    (&raw mut (*edge).seg_pred).cast::<u8>(),
                    off,
                    log2_len,
                    seg_pred,
                );
                fill_raw_pow2((&raw mut (*edge).skip_mode).cast::<u8>(), off, log2_len, 0);
                fill_raw_pow2((&raw mut (*edge).intra).cast::<u8>(), off, log2_len, 1);
                fill_raw_pow2((&raw mut (*edge).skip).cast::<u8>(), off, log2_len, skip);
                fill_raw_pow2(pal_uv_row, off, log2_len, pal_sz_uv);
                if is_inter_frame {
                    fill_raw_pow2(
                        (&raw mut (*edge).comp_type).cast::<u8>(),
                        off,
                        log2_len,
                        COMP_INTER_NONE as u8,
                    );
                    fill_raw_pow2((&raw mut (*edge).ref_0[0]).cast::<i8>(), off, log2_len, -1);
                    fill_raw_pow2((&raw mut (*edge).ref_0[1]).cast::<i8>(), off, log2_len, -1);
                    fill_raw_pow2(
                        (&raw mut (*edge).filter[0]).cast::<u8>(),
                        off,
                        log2_len,
                        DAV1D_N_SWITCHABLE_FILTERS as u8,
                    );
                    fill_raw_pow2(
                        (&raw mut (*edge).filter[1]).cast::<u8>(),
                        off,
                        log2_len,
                        DAV1D_N_SWITCHABLE_FILTERS as u8,
                    );
                }
            }
        }
    }

    #[inline(always)]
    fn update_intrabc_ctx(
        &mut self,
        bx4: usize,
        by4: usize,
        log2_w: usize,
        log2_h: usize,
        seg_pred: u8,
        skip: u8,
    ) {
        let a = self.a_ptr();
        // SAFETY: writes strictly `[bx4..bx4 + (1 << log2_w)]` on `a` (exclusive to
        // this tile worker) and `[by4..by4 + (1 << log2_h)]` on thread-local `t.l`
        // and `t.pal_sz_uv`.
        unsafe {
            let l = &raw mut (*self.t).l;
            for (edge, pal_uv_row, off, log2_len) in [
                (
                    a,
                    (&raw mut (*self.t).pal_sz_uv[0]).cast::<u8>(),
                    bx4,
                    log2_w,
                ),
                (
                    l,
                    (&raw mut (*self.t).pal_sz_uv[1]).cast::<u8>(),
                    by4,
                    log2_h,
                ),
            ] {
                fill_raw_pow2(
                    (&raw mut (*edge).tx_intra).cast::<i8>(),
                    off,
                    log2_len,
                    log2_len as i8,
                );
                fill_raw_pow2(
                    (&raw mut (*edge).mode).cast::<u8>(),
                    off,
                    log2_len,
                    DC_PRED as u8,
                );
                fill_raw_pow2((&raw mut (*edge).pal_sz).cast::<u8>(), off, log2_len, 0);
                fill_raw_pow2(pal_uv_row, off, log2_len, 0);
                fill_raw_pow2(
                    (&raw mut (*edge).seg_pred).cast::<u8>(),
                    off,
                    log2_len,
                    seg_pred,
                );
                fill_raw_pow2((&raw mut (*edge).skip_mode).cast::<u8>(), off, log2_len, 0);
                fill_raw_pow2((&raw mut (*edge).intra).cast::<u8>(), off, log2_len, 0);
                fill_raw_pow2((&raw mut (*edge).skip).cast::<u8>(), off, log2_len, skip);
            }
        }
    }

    #[inline(always)]
    fn update_inter_ctx(
        &mut self,
        bx4: usize,
        by4: usize,
        log2_w: usize,
        log2_h: usize,
        seg_pred: u8,
        skip_mode: u8,
        skip: u8,
        comp_type: u8,
        filter: [u8; 2],
        inter_mode: u8,
        refs: [i8; 2],
    ) {
        let a = self.a_ptr();
        // SAFETY: writes strictly `[bx4..bx4 + (1 << log2_w)]` on `a` (exclusive to
        // this tile worker) and `[by4..by4 + (1 << log2_h)]` on thread-local `t.l`
        // and `t.pal_sz_uv`.
        unsafe {
            let l = &raw mut (*self.t).l;
            for (edge, pal_uv_row, off, log2_len) in [
                (
                    a,
                    (&raw mut (*self.t).pal_sz_uv[0]).cast::<u8>(),
                    bx4,
                    log2_w,
                ),
                (
                    l,
                    (&raw mut (*self.t).pal_sz_uv[1]).cast::<u8>(),
                    by4,
                    log2_h,
                ),
            ] {
                fill_raw_pow2(
                    (&raw mut (*edge).seg_pred).cast::<u8>(),
                    off,
                    log2_len,
                    seg_pred,
                );
                fill_raw_pow2(
                    (&raw mut (*edge).skip_mode).cast::<u8>(),
                    off,
                    log2_len,
                    skip_mode,
                );
                fill_raw_pow2((&raw mut (*edge).intra).cast::<u8>(), off, log2_len, 0);
                fill_raw_pow2((&raw mut (*edge).skip).cast::<u8>(), off, log2_len, skip);
                fill_raw_pow2((&raw mut (*edge).pal_sz).cast::<u8>(), off, log2_len, 0);
                fill_raw_pow2(pal_uv_row, off, log2_len, 0);
                fill_raw_pow2(
                    (&raw mut (*edge).tx_intra).cast::<i8>(),
                    off,
                    log2_len,
                    log2_len as i8,
                );
                fill_raw_pow2(
                    (&raw mut (*edge).comp_type).cast::<u8>(),
                    off,
                    log2_len,
                    comp_type,
                );
                fill_raw_pow2(
                    (&raw mut (*edge).filter[0]).cast::<u8>(),
                    off,
                    log2_len,
                    filter[0],
                );
                fill_raw_pow2(
                    (&raw mut (*edge).filter[1]).cast::<u8>(),
                    off,
                    log2_len,
                    filter[1],
                );
                fill_raw_pow2(
                    (&raw mut (*edge).mode).cast::<u8>(),
                    off,
                    log2_len,
                    inter_mode,
                );
                fill_raw_pow2(
                    (&raw mut (*edge).ref_0[0]).cast::<i8>(),
                    off,
                    log2_len,
                    refs[0],
                );
                fill_raw_pow2(
                    (&raw mut (*edge).ref_0[1]).cast::<i8>(),
                    off,
                    log2_len,
                    refs[1],
                );
            }
        }
    }

    #[inline(always)]
    fn with_msac_cdf<R>(&mut self, f: impl FnOnce(&mut Msac<'_>, &mut CdfContext) -> R) -> R {
        // SAFETY: projects only `ts.msac` and `ts.cdf` (disjoint from `ts.progress`
        // which other threads read atomically), both exclusively owned by this tile
        // worker and validly initialized in `setup_tile`.
        unsafe {
            let msac_raw = &mut *(&raw mut (*self.ts).msac);
            let cdf = &mut *(&raw mut (*self.ts).cdf);
            let mut msac = Msac::from_raw(msac_raw);
            f(&mut msac, cdf)
        }
    }

    #[inline(always)]
    fn with_pal_decode_ctx<R>(
        &mut self,
        is_uv: bool,
        f: impl FnOnce(
            &mut Msac<'_>,
            &mut CdfContext,
            &mut [u8; 4096],
            &mut [[u8; 8]; 64],
            &mut [u8; 64],
            Option<&mut [MaybeUninit<u8>]>,
        ) -> R,
    ) -> R {
        // SAFETY: `ts.msac`, `ts.cdf`, `t.scratch.intra.{pal_idx_uv, pal_idx_y,
        // pal_order, pal_ctx}` are disjoint fields exclusively owned by this worker.
        // `pal_idx_y` is passed as `&mut [MaybeUninit<u8>]` so `pal_idx_finish`
        // initializes it cleanly regardless of prior union state.
        unsafe {
            let msac_raw = &mut *(&raw mut (*self.ts).msac);
            let cdf = &mut *(&raw mut (*self.ts).cdf);
            let mut msac = Msac::from_raw(msac_raw);
            let intra_scratch = &raw mut (*self.t).scratch.c2rust_unnamed_0;
            let pal_tmp = &mut *(&raw mut (*intra_scratch).pal_idx_uv);
            let pal_scratch = &raw mut (*intra_scratch).c2rust_unnamed.c2rust_unnamed;
            let order = &mut *(&raw mut (*pal_scratch).pal_order);
            let ctx = &mut *(&raw mut (*pal_scratch).pal_ctx);
            let dst_opt = if is_uv {
                None
            } else {
                Some(core::slice::from_raw_parts_mut(
                    (&raw mut (*intra_scratch).pal_idx_y).cast::<MaybeUninit<u8>>(),
                    2048,
                ))
            };
            f(&mut msac, cdf, pal_tmp, order, ctx, dst_opt)
        }
    }

    #[inline(always)]
    fn prev_segmap_get(&self, by: i32, bx: i32, w4: i32, h4: i32) -> Option<u32> {
        // SAFETY: `f.prev_segmap` is read-only during this frame and covers
        // `sb128h * 32` rows of `b4_stride` bytes; row pointers are computed inside
        // the loop so we never step past the end of the allocation.
        unsafe {
            let base = *(&raw const (*self.f).prev_segmap);
            if base.is_null() {
                return None;
            }
            debug_assert_ne!(
                i32::from((*(*(&raw const (*self.f).frame_hdr))).primary_ref_frame),
                DAV1D_PRIMARY_REF_NONE
            );
            let stride = *(&raw const (*self.f).b4_stride);
            let mut seg_id = 8u32;
            for y in 0..h4 {
                let row = base.offset((by + y) as isize * stride + bx as isize);
                for x in 0..w4 {
                    seg_id = seg_id.min(u32::from(*row.offset(x as isize)));
                }
                if seg_id == 0 {
                    break;
                }
            }
            debug_assert!(seg_id < 8);
            Some(seg_id)
        }
    }

    #[inline(always)]
    fn cur_segmap_predict(
        &self,
        by: i32,
        bx: i32,
        have_top: bool,
        have_left: bool,
    ) -> (u32, usize) {
        // SAFETY: `f.cur_segmap` is backed by an `AlignedBuf` (`UnsafeCell<u8>`),
        // and `have_left` / `have_top` restrict reads to already-written cells
        // strictly inside this tile.
        unsafe {
            let stride = *(&raw const (*self.f).b4_stride);
            let cur =
                (*(&raw const (*self.f).cur_segmap)).offset(bx as isize + by as isize * stride);
            if have_left && have_top {
                let l = u32::from(*cur.offset(-1));
                let a = u32::from(*cur.offset(-stride));
                let al = u32::from(*cur.offset(-(stride + 1)));
                let seg_ctx = if l == a && al == l {
                    2
                } else if l == a || al == l || a == al {
                    1
                } else {
                    0
                };
                (if a == al { a } else { l }, seg_ctx)
            } else {
                let pred = if have_left {
                    u32::from(*cur.offset(-1))
                } else if have_top {
                    u32::from(*cur.offset(-stride))
                } else {
                    0
                };
                (pred, 0)
            }
        }
    }

    #[inline(always)]
    fn cur_segmap_fill(&mut self, by: i32, bx: i32, log2_w: usize, bh4: i32, seg_id: u8) {
        // SAFETY: `f.cur_segmap` is backed by an `AlignedBuf` (`UnsafeCell<u8>`);
        // each tile writes strictly disjoint `[bx..bx + bw4]` spans per row, and
        // computing `base.offset((by + y) * stride + bx)` never steps past the end.
        unsafe {
            let base = *(&raw const (*self.f).cur_segmap);
            let stride = *(&raw const (*self.f).b4_stride);
            let bw4 = 1usize << log2_w;
            for y in 0..bh4 {
                let row = base.offset((by + y) as isize * stride + bx as isize);
                memset_pow2(core::slice::from_raw_parts_mut(row, bw4), log2_w, seg_id);
            }
        }
    }

    #[inline(always)]
    fn cdef_idx_is_unset(&self, idx: usize) -> bool {
        // SAFETY: `cur_sb_cdef_idx_ptr.add(idx)` points to this superblock's owned
        // quadrant inside `lf_mask.cdef_idx`.
        unsafe { *(*(&raw const (*self.t).cur_sb_cdef_idx_ptr)).add(idx) == -1 }
    }

    #[inline(always)]
    fn set_cdef_idx(&mut self, idx: usize, bw4: i32, bh4: i32, val: i8) {
        // SAFETY: only quadrants covered by this block (and exclusively owned by
        // this tile worker) are written via raw pointer offset.
        unsafe {
            let ptr = *(&raw const (*self.t).cur_sb_cdef_idx_ptr);
            *ptr.add(idx) = val;
            if bw4 > 16 {
                *ptr.add(idx + 1) = val;
            }
            if bh4 > 16 {
                *ptr.add(idx + 2) = val;
            }
            if bw4 == 32 && bh4 == 32 {
                *ptr.add(idx + 3) = val;
            }
        }
    }

    #[inline(always)]
    fn last_qidx(&self) -> i32 {
        // SAFETY: `ts.last_qidx` is exclusive to this tile worker.
        unsafe { *(&raw const (*self.ts).last_qidx) }
    }

    #[inline(always)]
    fn set_last_qidx(&mut self, qidx: i32) {
        // SAFETY: `ts.last_qidx` is exclusive to this tile worker.
        unsafe { *(&raw mut (*self.ts).last_qidx) = qidx }
    }

    #[inline(always)]
    fn last_delta_lf(&self) -> [i8; 4] {
        // SAFETY: `ts.last_delta_lf` is POD and exclusive to this tile worker.
        unsafe { *(&raw const (*self.ts).last_delta_lf.i8_0) }
    }

    #[inline(always)]
    fn set_last_delta_lf(&mut self, delta_lf: [i8; 4]) {
        // SAFETY: `ts.last_delta_lf` is POD and exclusive to this tile worker.
        unsafe { *(&raw mut (*self.ts).last_delta_lf.i8_0) = delta_lf }
    }

    #[inline(always)]
    fn update_tile_quant_and_lf(&mut self, prev_qidx: i32, prev_delta_lf: [i8; 4]) {
        // SAFETY: updates only tile-exclusive fields (`ts.dq`, `ts.dqmem`,
        // `ts.lflvl`, `ts.lflvlmem`) from immutable frame headers and tables.
        unsafe {
            let seq_hdr = &*(*(&raw const (*self.f).seq_hdr));
            let frame_hdr = &*(*(&raw const (*self.f).frame_hdr));
            let cur_qidx = *(&raw const (*self.ts).last_qidx);
            if cur_qidx == i32::from(frame_hdr.quant.yac) {
                *(&raw mut (*self.ts).dq) = (&raw const (*self.f).dq).cast();
            } else if cur_qidx != prev_qidx {
                let dqmem = &mut *(&raw mut (*self.ts).dqmem);
                init_quant_tables(seq_hdr, frame_hdr, cur_qidx, dqmem);
                *(&raw mut (*self.ts).dq) = (&raw const (*self.ts).dqmem).cast();
            }

            let cur_delta_lf = *(&raw const (*self.ts).last_delta_lf.i8_0);
            if cur_delta_lf == [0; 4] {
                *(&raw mut (*self.ts).lflvl) = (&raw const (*self.f).lf.lvl).cast();
            } else if cur_delta_lf != prev_delta_lf {
                let lflvlmem = &mut *(&raw mut (*self.ts).lflvlmem);
                dav1d_calc_lf_values(lflvlmem, frame_hdr, &cur_delta_lf);
                *(&raw mut (*self.ts).lflvl) = (&raw const (*self.ts).lflvlmem).cast();
            }
        }
    }

    #[inline(always)]
    fn read_pal_plane(
        &mut self,
        common: &BlockCommon,
        intra: &mut Av1BlockIntra,
        pl: i32,
        sz_ctx: i32,
        bx4: i32,
        by4: i32,
    ) {
        let mut block = build_intra_av1_block(common, intra);
        // SAFETY: no borrows of `t` or `ts` are active; `read_pal_plane` updates
        // `block.c2rust_unnamed.c2rust_unnamed.pal_sz[pl]`.
        unsafe {
            let f_fn =
                (*(&raw const (*self.f).bd_fn.read_pal_plane)).expect("read_pal_plane initialized");
            f_fn(self.t, &raw mut block, pl, sz_ctx, bx4, by4);
            intra.pal_sz = block.c2rust_unnamed.c2rust_unnamed.pal_sz;
        }
    }

    #[inline(always)]
    fn read_pal_uv(
        &mut self,
        common: &BlockCommon,
        intra: &mut Av1BlockIntra,
        sz_ctx: i32,
        bx4: i32,
        by4: i32,
    ) {
        let mut block = build_intra_av1_block(common, intra);
        // SAFETY: no borrows of `t` or `ts` are active; `read_pal_uv` updates
        // `block.c2rust_unnamed.c2rust_unnamed.pal_sz[1]`.
        unsafe {
            let f_fn =
                (*(&raw const (*self.f).bd_fn.read_pal_uv)).expect("read_pal_uv initialized");
            f_fn(self.t, &raw mut block, sz_ctx, bx4, by4);
            intra.pal_sz = block.c2rust_unnamed.c2rust_unnamed.pal_sz;
        }
    }

    #[inline(always)]
    fn copy_pal_block_y(&mut self, bx4: i32, by4: i32, bw4: i32, bh4: i32) {
        // SAFETY: no borrows of `t` are active; `copy_pal_block_y` touches only `t`.
        unsafe {
            let f_fn = (*(&raw const (*self.f).bd_fn.copy_pal_block_y))
                .expect("copy_pal_block_y initialized");
            f_fn(self.t, bx4, by4, bw4, bh4);
        }
    }

    #[inline(always)]
    fn copy_pal_block_uv(&mut self, bx4: i32, by4: i32, bw4: i32, bh4: i32) {
        // SAFETY: no borrows of `t` are active; `copy_pal_block_uv` touches only `t`.
        unsafe {
            let f_fn = (*(&raw const (*self.f).bd_fn.copy_pal_block_uv))
                .expect("copy_pal_block_uv initialized");
            f_fn(self.t, bx4, by4, bw4, bh4);
        }
    }

    #[inline(always)]
    fn recon_b_intra(
        &mut self,
        bs: BlockSize,
        intra_edge_flags: EdgeFlags,
        common: &BlockCommon,
        intra: &Av1BlockIntra,
    ) {
        let block = build_intra_av1_block(common, intra);
        // SAFETY: no borrows of `t`, `ts`, or `t.a` are active across `recon_b_intra`.
        unsafe {
            let f_fn =
                (*(&raw const (*self.f).bd_fn.recon_b_intra)).expect("recon_b_intra initialized");
            f_fn(self.t, bs, intra_edge_flags, &raw const block);
        }
    }

    #[inline(always)]
    fn recon_b_inter(
        &mut self,
        bs: BlockSize,
        common: &BlockCommon,
        inter: &InterBlockInfo,
    ) -> i32 {
        let block = build_inter_av1_block(common, inter);
        // SAFETY: no borrows of `t`, `ts`, or `t.a` are active across `recon_b_inter`.
        unsafe {
            let f_fn =
                (*(&raw const (*self.f).bd_fn.recon_b_inter)).expect("recon_b_inter initialized");
            f_fn(self.t, bs, &raw const block)
        }
    }

    #[inline(always)]
    fn create_lf_mask_intra(
        &mut self,
        seg_id: usize,
        bs: BlockSize,
        ytx: RectTxfmSize,
        uvtx: RectTxfmSize,
        bx4: usize,
        by4: usize,
        cbx4: usize,
        cby4: usize,
        has_chroma: bool,
    ) {
        // SAFETY: `ay` / `auv` are strictly scoped to this block's columns inside
        // `t.a.tx_lpf_{y,uv}`; `RawLfMaskOutput` projects individual slots.
        unsafe {
            let seg_lvl = &*(*(&raw const (*self.ts).lflvl)).add(seg_id);
            let filter_level = [
                seg_lvl[0][0][0],
                seg_lvl[1][0][0],
                seg_lvl[2][0][0],
                seg_lvl[3][0][0],
            ];
            let bx = *(&raw const (*self.t).bx);
            let by = *(&raw const (*self.t).by);
            let w4 = *(&raw const (*self.f).w4);
            let h4 = *(&raw const (*self.f).h4);
            let layout = *(&raw const (*self.f).cur.p.layout);
            let b_dim = &dav1d_block_dimensions[bs as usize];
            let a = self.a_ptr();
            let ay_len = (w4 - bx).min(i32::from(b_dim[0])).max(0) as usize;
            let ly_len = (h4 - by).min(i32::from(b_dim[1])).max(0) as usize;
            let ay = core::slice::from_raw_parts_mut(
                (&raw mut (*a).tx_lpf_y).cast::<u8>().add(bx4),
                ay_len,
            );
            let ly = core::slice::from_raw_parts_mut(
                (&raw mut (*self.t).l.tx_lpf_y).cast::<u8>().add(by4),
                ly_len,
            );
            let chroma_edges = if has_chroma {
                let ss_ver = i32::from(layout == DAV1D_PIXEL_LAYOUT_I420);
                let ss_hor = i32::from(layout != DAV1D_PIXEL_LAYOUT_I444);
                let auv_len = (((w4 + ss_hor) >> ss_hor) - (bx >> ss_hor))
                    .min((i32::from(b_dim[0]) + ss_hor) >> ss_hor)
                    .max(0) as usize;
                let luv_len = (((h4 + ss_ver) >> ss_ver) - (by >> ss_ver))
                    .min((i32::from(b_dim[1]) + ss_ver) >> ss_ver)
                    .max(0) as usize;
                Some((
                    core::slice::from_raw_parts_mut(
                        (&raw mut (*a).tx_lpf_uv).cast::<u8>().add(cbx4),
                        auv_len,
                    ),
                    core::slice::from_raw_parts_mut(
                        (&raw mut (*self.t).l.tx_lpf_uv).cast::<u8>().add(cby4),
                        luv_len,
                    ),
                ))
            } else {
                None
            };
            let mut lf_out = RawLfMaskOutput {
                mask: *(&raw const (*self.t).lf_mask),
                level: *(&raw const (*self.f).lf.level),
                b4_stride: *(&raw const (*self.f).b4_stride),
            };
            dav1d_create_lf_mask_intra(
                &mut lf_out,
                filter_level,
                bx,
                by,
                w4,
                h4,
                bs,
                ytx,
                uvtx,
                layout,
                ay,
                ly,
                chroma_edges,
            );
        }
    }

    #[inline(always)]
    fn create_lf_mask_inter(
        &mut self,
        seg_id: usize,
        ref0: i8,
        is_globalmv: bool,
        skip: bool,
        bs: BlockSize,
        ytx: RectTxfmSize,
        tx_split: [u16; 2],
        uvtx: RectTxfmSize,
        bx4: usize,
        by4: usize,
        cbx4: usize,
        cby4: usize,
        has_chroma: bool,
    ) {
        // SAFETY: `ay` / `auv` are strictly scoped to this block's columns inside
        // `t.a.tx_lpf_{y,uv}`; `RawLfMaskOutput` projects individual slots.
        unsafe {
            let seg_lvl = &*(*(&raw const (*self.ts).lflvl)).add(seg_id);
            let ref_idx = (i32::from(ref0) + 1) as usize;
            let mode_idx = usize::from(!is_globalmv);
            let filter_level = [
                seg_lvl[0][ref_idx][mode_idx],
                seg_lvl[1][ref_idx][mode_idx],
                seg_lvl[2][ref_idx][mode_idx],
                seg_lvl[3][ref_idx][mode_idx],
            ];
            let bx = *(&raw const (*self.t).bx);
            let by = *(&raw const (*self.t).by);
            let w4 = *(&raw const (*self.f).w4);
            let h4 = *(&raw const (*self.f).h4);
            let layout = *(&raw const (*self.f).cur.p.layout);
            let b_dim = &dav1d_block_dimensions[bs as usize];
            let a = self.a_ptr();
            let ay_len = (w4 - bx).min(i32::from(b_dim[0])).max(0) as usize;
            let ly_len = (h4 - by).min(i32::from(b_dim[1])).max(0) as usize;
            let ay = core::slice::from_raw_parts_mut(
                (&raw mut (*a).tx_lpf_y).cast::<u8>().add(bx4),
                ay_len,
            );
            let ly = core::slice::from_raw_parts_mut(
                (&raw mut (*self.t).l.tx_lpf_y).cast::<u8>().add(by4),
                ly_len,
            );
            let chroma_edges = if has_chroma {
                let ss_ver = i32::from(layout == DAV1D_PIXEL_LAYOUT_I420);
                let ss_hor = i32::from(layout != DAV1D_PIXEL_LAYOUT_I444);
                let auv_len = (((w4 + ss_hor) >> ss_hor) - (bx >> ss_hor))
                    .min((i32::from(b_dim[0]) + ss_hor) >> ss_hor)
                    .max(0) as usize;
                let luv_len = (((h4 + ss_ver) >> ss_ver) - (by >> ss_ver))
                    .min((i32::from(b_dim[1]) + ss_ver) >> ss_ver)
                    .max(0) as usize;
                Some((
                    core::slice::from_raw_parts_mut(
                        (&raw mut (*a).tx_lpf_uv).cast::<u8>().add(cbx4),
                        auv_len,
                    ),
                    core::slice::from_raw_parts_mut(
                        (&raw mut (*self.t).l.tx_lpf_uv).cast::<u8>().add(cby4),
                        luv_len,
                    ),
                ))
            } else {
                None
            };
            let mut lf_out = RawLfMaskOutput {
                mask: *(&raw const (*self.t).lf_mask),
                level: *(&raw const (*self.f).lf.level),
                b4_stride: *(&raw const (*self.f).b4_stride),
            };
            dav1d_create_lf_mask_inter(
                &mut lf_out,
                filter_level,
                bx,
                by,
                w4,
                h4,
                skip,
                bs,
                ytx,
                tx_split,
                uvtx,
                layout,
                ay,
                ly,
                chroma_edges,
            );
        }
    }

    #[inline(always)]
    fn set_warpmv(&mut self, wm: Dav1dWarpedMotionParams) {
        // SAFETY: `t.warpmv` is thread-local.
        unsafe { *(&raw mut (*self.t).warpmv) = wm }
    }

    #[inline(always)]
    fn splat_mv(&mut self, rmv: refmvs_block, bw4: i32, bh4: i32) {
        // SAFETY: `f.rf` is interior-mutable via atomics and `t.rt` is thread-local.
        unsafe {
            let bx = *(&raw const (*self.t).bx);
            let by = *(&raw const (*self.t).by);
            dav1d_refmvs_splat_mv(
                &*(&raw const (*self.f).rf),
                &*(&raw const (*self.t).rt),
                ((by & 31) + 5) as usize,
                rmv,
                bx,
                bw4,
                bh4,
            );
        }
    }

    #[inline(always)]
    fn set_noskip_mask(&mut self, bx4: usize, by4: usize, bw4: usize, bh4: usize) {
        // SAFETY: projects individual `u16` quadrant words via `&raw mut` so
        // neighboring SB64 tiles sharing one `Av1Filter` never alias.
        unsafe {
            let lf_mask = *(&raw const (*self.t).lf_mask);
            let mask_bits = ((u32::MAX >> (32 - bw4)) << (bx4 & 15)) as u16;
            let bx_idx = (bx4 & 16) >> 4;
            let row_start = by4 >> 1;
            let mut y = 0usize;
            while y < bh4 {
                let row = row_start + (y >> 1);
                *(&raw mut (*lf_mask).noskip_mask[row][bx_idx]) |= mask_bits;
                if bw4 == 32 {
                    *(&raw mut (*lf_mask).noskip_mask[row][1]) |= mask_bits;
                }
                y += 2;
            }
        }
    }
}

impl DecodeTileBackend for RawTileDecodeBackend {
    #[inline(always)]
    fn a_partition(&self, bx8: usize) -> u8 {
        let a = self.a_ptr();
        // SAFETY: reads only this tile's column `bx8` via raw projection.
        unsafe { *(&raw const (*a).partition).cast::<u8>().add(bx8) }
    }

    #[inline(always)]
    fn l_partition(&self, by8: usize) -> u8 {
        // SAFETY: `t.l` is thread-local.
        unsafe { *(&raw const (*self.t).l.partition).cast::<u8>().add(by8) }
    }

    #[inline(always)]
    fn fill_partition(&mut self, bx8: usize, by8: usize, log2_hsz: usize, a_val: u8, l_val: u8) {
        let a = self.a_ptr();
        // SAFETY: `[bx8..bx8 + (1 << log2_hsz)]` is exclusively owned by this tile
        // worker; `t.l.partition` is thread-local.
        unsafe {
            fill_raw_pow2((&raw mut (*a).partition).cast::<u8>(), bx8, log2_hsz, a_val);
            fill_raw_pow2(
                (&raw mut (*self.t).l.partition).cast::<u8>(),
                by8,
                log2_hsz,
                l_val,
            );
        }
    }

    #[inline(always)]
    fn tl_4x4_filter(&self) -> Filter2d {
        // SAFETY: `t.tl_4x4_filter` is thread-local.
        unsafe { *(&raw const (*self.t).tl_4x4_filter) }
    }

    #[inline(always)]
    fn set_tl_4x4_filter(&mut self, filter: Filter2d) {
        // SAFETY: `t.tl_4x4_filter` is thread-local.
        unsafe { *(&raw mut (*self.t).tl_4x4_filter) = filter }
    }

    #[inline(always)]
    fn is_flushed(&self) -> bool {
        // SAFETY: `c.flush` is an `AtomicBool` live for the duration of tile decoding.
        unsafe { (*(&raw const (*self.c).flush)).load(Ordering::Acquire) }
    }

    #[inline(always)]
    fn sb_step(&self) -> i32 {
        // SAFETY: immutable frame field.
        unsafe { *(&raw const (*self.f).sb_step) }
    }

    #[inline(always)]
    fn sb_shift(&self) -> i32 {
        // SAFETY: immutable frame field.
        unsafe { *(&raw const (*self.f).sb_shift) }
    }

    #[inline(always)]
    fn sr_sb128w(&self) -> i32 {
        // SAFETY: immutable frame field.
        unsafe { *(&raw const (*self.f).sr_sb128w) }
    }

    #[inline(always)]
    fn cur_w(&self) -> i32 {
        // SAFETY: immutable frame field.
        unsafe { *(&raw const (*self.f).cur.p.w) }
    }

    #[inline(always)]
    fn cur_h(&self) -> i32 {
        // SAFETY: immutable frame field.
        unsafe { *(&raw const (*self.f).cur.p.h) }
    }

    #[inline(always)]
    fn sr_w(&self) -> i32 {
        // SAFETY: immutable frame field.
        unsafe { *(&raw const (*self.f).sr_cur.p.p.w) }
    }

    #[inline(always)]
    fn restore_planes(&self) -> i32 {
        // SAFETY: immutable frame field.
        unsafe { *(&raw const (*self.f).lf.restore_planes) }
    }

    #[inline(always)]
    fn strict_std_compliance(&self) -> bool {
        // SAFETY: immutable decoder configuration field.
        unsafe { *(&raw const (*self.c).strict_std_compliance) != 0 }
    }

    fn init_tile_sbrow(&mut self) {
        // SAFETY: initializes only thread-local `t.rt`, `t.l`, `t.pal_sz_uv[1]`,
        // `t.bx`, and atomic `f.rf` temporal MVs for this tile's columns.
        unsafe {
            let fh = &*(*(&raw const (*self.f).frame_hdr));
            let tiling = *(&raw const (*self.ts).tiling);
            let sb_shift = *(&raw const (*self.f).sb_shift);
            let sb_step = *(&raw const (*self.f).sb_step);
            let by = *(&raw const (*self.t).by);
            let is_inter_or_intrabc = (fh.frame_type & 1) != 0 || fh.allow_intrabc != 0;

            if is_inter_or_intrabc {
                dav1d_refmvs_tile_sbrow_init(
                    &mut *(&raw mut (*self.t).rt),
                    &*(&raw const (*self.f).rf),
                    tiling.col_start,
                    tiling.col_end,
                    tiling.row_start,
                    tiling.row_end,
                    by >> sb_shift,
                    tiling.row,
                );
            }

            reset_context(&mut *(&raw mut (*self.t).l), (fh.frame_type & 1) == 0);

            if *(&raw const (*self.c).n_tc) > 1 && fh.use_ref_frame_mvs != 0 {
                dav1d_refmvs_load_tmvs(
                    &*(&raw const (*self.f).rf),
                    &*(&raw const (*self.f).ref_mvs_ref),
                    tiling.row,
                    tiling.col_start >> 1,
                    tiling.col_end >> 1,
                    by >> 1,
                    (by + sb_step) >> 1,
                );
            }

            (&mut *(&raw mut (*self.t).pal_sz_uv[1])).fill(0);
            *(&raw mut (*self.t).bx) = tiling.col_start;
        }
    }

    #[inline(always)]
    fn prepare_sb(&mut self, sb128: bool) {
        // SAFETY: `sb128x = bx >> 5 < sb128w` and `sb128y = by >> 5 < sb128h`, so
        // both `f.a` and `f.lf.mask` pointers stay strictly in-bounds. `cdef_idx`
        // slots are projected per-quadrant via raw pointers without borrowing
        // neighboring SB64 quadrants.
        unsafe {
            let bx = *(&raw const (*self.t).bx);
            let by = *(&raw const (*self.t).by);
            let tile_row = *(&raw const (*self.ts).tiling.row);
            let sb128w = *(&raw const (*self.f).sb128w);
            let sb128x = bx >> 5;
            let sb128y = by >> 5;

            let a_ptr = (*(&raw const (*self.f).a)).add((tile_row * sb128w + sb128x) as usize);
            let lf_mask =
                (*(&raw const (*self.f).lf.mask)).add((sb128y * sb128w + sb128x) as usize);
            *(&raw mut (*self.t).a) = a_ptr;
            *(&raw mut (*self.t).lf_mask) = lf_mask;

            let cdef_base = (&raw mut (*lf_mask).cdef_idx).cast::<i8>();
            if sb128 {
                *(&raw mut (*self.t).cur_sb_cdef_idx_ptr) = cdef_base;
                for q in 0..4usize {
                    cdef_base.add(q).write(-1);
                }
            } else {
                let q = (((bx & 16) >> 4) + ((by & 16) >> 3)) as usize;
                let slot = cdef_base.add(q);
                *(&raw mut (*self.t).cur_sb_cdef_idx_ptr) = slot;
                slot.write(-1);
            }
        }
    }

    #[inline(always)]
    fn decode_lr_unit(
        &mut self,
        plane: usize,
        sb_idx: usize,
        unit_idx: usize,
        frame_type: Dav1dRestorationType,
    ) {
        // SAFETY: projects only the single `(sb_idx, plane, unit_idx)` restoration
        // unit owned by this tile worker. Copying `*lr_ref` by value before forming
        // `&mut *lr_ptr` prevents aliasing when `lr_ptr == ts.lr_ref[plane]` on the
        // first restoration unit of a tile.
        unsafe {
            let lr_mask = *(&raw const (*self.f).lf.lr_mask);
            let lr_ptr = &raw mut (*lr_mask.add(sb_idx)).lr[plane][unit_idx];
            let lr_ref_copy = *(*(&raw const (*self.ts).lr_ref[plane]));
            let msac_raw = &mut *(&raw mut (*self.ts).msac);
            let mode_cdf = &mut *(&raw mut (*self.ts).cdf.m);
            let mut msac = Msac::from_raw(msac_raw);
            let lr_mut = &mut *lr_ptr;
            let update_ref =
                read_restoration_info(&mut msac, mode_cdf, lr_ref_copy, lr_mut, plane, frame_type);
            if update_ref {
                *(&raw mut (*self.ts).lr_ref[plane]) = lr_ptr;
            }
        }
    }

    fn finish_tile_sbrow(&mut self) {
        // SAFETY: saves temporal MVs into atomic `f.mvs_ref`, runs `backup_ipred_edge`
        // with no active borrows, and copies thread-local `t.l.tx_lpf_{y,uv}` into
        // this tile's disjoint column stripe of `f.lf.tx_lpf_right_edge`.
        unsafe {
            let sh = &*(*(&raw const (*self.f).seq_hdr));
            let fh = &*(*(&raw const (*self.f).frame_hdr));
            let tiling = *(&raw const (*self.ts).tiling);
            let by = *(&raw const (*self.t).by);
            let sb_step = *(&raw const (*self.f).sb_step);

            if sh.ref_frame_mvs != 0 && *(&raw const (*self.c).n_tc) > 1 && (fh.frame_type & 1) != 0
            {
                dav1d_refmvs_save_tmvs(
                    &*(&raw const (*self.f).rf),
                    &*(&raw const (*self.t).rt),
                    (*(&raw const (*self.f).mvs_ref))
                        .as_ref()
                        .expect("mvs_ref allocated for inter frame"),
                    tiling.col_start >> 1,
                    tiling.col_end >> 1,
                    by >> 1,
                    (by + sb_step) >> 1,
                );
            }

            let backup_fn = (*(&raw const (*self.f).bd_fn.backup_ipred_edge))
                .expect("backup_ipred_edge initialized");
            backup_fn(self.t);

            let bh = *(&raw const (*self.f).bh);
            let align_h = (bh + 31) & !31;
            let dst_y = (*(&raw const (*self.f).lf.tx_lpf_right_edge[0]))
                .add((align_h * tiling.col + by) as usize);
            let src_y_off = (by & 16) as usize;
            let src_y = core::slice::from_raw_parts(
                (&raw const (*self.t).l.tx_lpf_y)
                    .cast::<u8>()
                    .add(src_y_off),
                sb_step as usize,
            );
            core::slice::from_raw_parts_mut(dst_y, sb_step as usize).copy_from_slice(src_y);

            let layout = *(&raw const (*self.f).cur.p.layout);
            let ss_ver = i32::from(layout == DAV1D_PIXEL_LAYOUT_I420);
            let align_ch = align_h >> ss_ver;
            let dst_uv = (*(&raw const (*self.f).lf.tx_lpf_right_edge[1]))
                .add((align_ch * tiling.col + (by >> ss_ver)) as usize);
            let src_uv_off = ((by & 16) >> ss_ver) as usize;
            let uv_len = (sb_step >> ss_ver) as usize;
            let src_uv = core::slice::from_raw_parts(
                (&raw const (*self.t).l.tx_lpf_uv)
                    .cast::<u8>()
                    .add(src_uv_off),
                uv_len,
            );
            core::slice::from_raw_parts_mut(dst_uv, uv_len).copy_from_slice(src_uv);
        }
    }

    #[inline(always)]
    fn msac_cnt(&self) -> i32 {
        // SAFETY: `ts.msac.cnt` is exclusive to this tile worker.
        unsafe { *(&raw const (*self.ts).msac.cnt) }
    }

    #[inline(always)]
    fn check_trailing_bits(&self) -> bool {
        // SAFETY: caller only calls this when `msac.cnt > -15`, so `n_bits <= 0`,
        // `n_bytes <= 0`, `p <= buf_end`, and `p.offset(-1)` lies within the live
        // tile buffer backing `ts.msac`. Both `dav1d_msac_init` and `Msac::ctx_refill`
        // derive `buf_pos` from `buf_end`, so `buf_pos` retains full-buffer provenance
        // even after the remaining slice becomes empty (`buf_pos == buf_end`).
        unsafe {
            let cnt = *(&raw const (*self.ts).msac.cnt);
            let buf_pos = *(&raw const (*self.ts).msac.buf_pos);
            let buf_end = *(&raw const (*self.ts).msac.buf_end);
            let n_bits = -(cnt + 14);
            debug_assert!(n_bits <= 0);
            let n_bytes = (n_bits + 7) >> 3;
            let p = buf_pos.offset(n_bytes as isize);
            let last_byte = *p.offset(-1);
            let trailing_len = buf_end.offset_from(p) as usize;
            let trailing = core::slice::from_raw_parts(p, trailing_len);
            check_trailing_bits(cnt, last_byte, trailing)
        }
    }
}

/// Initializes one `Dav1dTileState` before tile decoding starts.
///
/// # Safety
/// `ts` must be an exclusively owned, initialized `Dav1dTileState`; `f` must
/// hold valid frame headers, CDFs, and `lr_mask`; `tile_slice` must stay alive
/// until the frame completes decoding.
unsafe fn setup_tile(
    ts: *mut Dav1dTileState,
    f: *const Dav1dFrameContext,
    tile_slice: &[u8],
    tile_row: i32,
    tile_col: i32,
) {
    // SAFETY: runs single-threaded inside `dav1d_decode_frame_init_cdf` before
    // worker threads are dispatched; projects individual fields without creating
    // overlapping references.
    unsafe {
        let sh = &*(*(&raw const (*f).seq_hdr));
        let fh = &*(*(&raw const (*f).frame_hdr));
        let sb_shift = *(&raw const (*f).sb_shift);
        let bw = *(&raw const (*f).bw);
        let bh = *(&raw const (*f).bh);
        let sb128w = *(&raw const (*f).sb128w);
        let sr_sb128w = *(&raw const (*f).sr_sb128w);
        let layout = *(&raw const (*f).cur.p.layout);
        let restore_planes = *(&raw const (*f).lf.restore_planes);

        let col_sb_start = i32::from(fh.tiling.col_start_sb[tile_col as usize]);
        let col_sb128_start = col_sb_start >> i32::from(sh.sb128 == 0);
        let row_sb_start = i32::from(fh.tiling.row_start_sb[tile_row as usize]);

        dav1d_cdf_thread_copy(&mut *(&raw mut (*ts).cdf), &*(&raw const (*f).in_cdf));
        *(&raw mut (*ts).last_qidx) = i32::from(fh.quant.yac);
        *(&raw mut (*ts).last_delta_lf.u32_0) = 0;
        dav1d_msac_init(
            &mut *(&raw mut (*ts).msac),
            tile_slice,
            fh.disable_cdf_update != 0,
        );

        let tiling = compute_tile_tiling(fh, sb_shift, bw, bh, tile_row, tile_col);
        *(&raw mut (*ts).tiling) = tiling;

        let lr_mask = *(&raw const (*f).lf.lr_mask);
        for p in 0..3usize {
            if ((restore_planes >> p) & 1) == 0 {
                continue;
            }
            if let Some((sb_idx, unit_idx)) =
                compute_tile_lr_ref_slot(fh, layout, tiling, col_sb128_start, sb128w, sr_sb128w, p)
            {
                let lr_ptr = &raw mut (*lr_mask.add(sb_idx)).lr[p][unit_idx];
                *(&raw mut (*ts).lr_ref[p]) = lr_ptr;
                *(&raw mut (*lr_ptr).filter_v) = DEFAULT_LR_REF_UNIT.filter_v;
                *(&raw mut (*lr_ptr).filter_h) = DEFAULT_LR_REF_UNIT.filter_h;
                *(&raw mut (*lr_ptr).sgr_weights) = DEFAULT_LR_REF_UNIT.sgr_weights;
            }
        }

        if *(&raw const (*(*(&raw const (*f).c))).n_tc) > 1 {
            (*(&raw const (*ts).progress)).store(row_sb_start, Ordering::SeqCst);
        }
    }
}

/// Allocates and initializes per-frame decoding buffers, quantizer tables, and
/// loop-filter metadata.
///
/// # Safety
/// `f` must be a valid, uniquely owned `Dav1dFrameContext` prior to worker dispatch.
unsafe fn dav1d_decode_frame_init(f: *mut Dav1dFrameContext) -> i32 {
    // SAFETY: runs single-threaded before worker threads are woken for this frame.
    // Every allocation failure updates the corresponding size field to `0` while
    // keeping pointers valid or null so `free_frame` never leaks or double-frees.
    unsafe {
        let c = *(&raw const (*f).c);
        let n_tc = *(&raw const (*c).n_tc);
        let sh = &*(*(&raw const (*f).seq_hdr));
        let fh = &*(*(&raw const (*f).frame_hdr));
        let sbh = *(&raw const (*f).sbh);
        let sb128w = *(&raw const (*f).sb128w);
        let sb128h = *(&raw const (*f).sb128h);

        if sbh > *(&raw const (*f).lf.start_of_tile_row_sz) {
            free((*(&raw const (*f).lf.start_of_tile_row)).cast::<c_void>());
            let ptr = malloc((sbh as usize) * size_of::<u8>()).cast::<u8>();
            *(&raw mut (*f).lf.start_of_tile_row) = ptr;
            if ptr.is_null() {
                *(&raw mut (*f).lf.start_of_tile_row_sz) = 0;
                return -libc::ENOMEM;
            }
            ptr.write_bytes(0, sbh as usize);
            *(&raw mut (*f).lf.start_of_tile_row_sz) = sbh;
        }
        let start_slice =
            core::slice::from_raw_parts_mut(*(&raw const (*f).lf.start_of_tile_row), sbh as usize);
        fill_start_of_tile_row(start_slice, fh);

        let n_ts = i32::from(fh.tiling.cols) * i32::from(fh.tiling.rows);
        if n_ts != *(&raw const (*f).n_ts) {
            free_aligned((*(&raw const (*f).ts)).cast::<c_void>());
            let ts_ptr = alloc_aligned(size_of::<Dav1dTileState>() * n_ts as usize, 32)
                .cast::<Dav1dTileState>();
            *(&raw mut (*f).ts) = ts_ptr;
            if ts_ptr.is_null() {
                *(&raw mut (*f).n_ts) = 0;
                return -libc::ENOMEM;
            }
            ts_ptr.write_bytes(0, n_ts as usize);
            *(&raw mut (*f).n_ts) = n_ts;
        }

        let a_sz = sb128w * i32::from(fh.tiling.rows);
        if a_sz != *(&raw const (*f).a_sz) {
            free((*(&raw const (*f).a)).cast::<c_void>());
            let a_ptr = malloc(size_of::<BlockContext>() * a_sz as usize).cast::<BlockContext>();
            *(&raw mut (*f).a) = a_ptr;
            if a_ptr.is_null() {
                *(&raw mut (*f).a_sz) = 0;
                return -libc::ENOMEM;
            }
            a_ptr.write_bytes(0, a_sz as usize);
            *(&raw mut (*f).a_sz) = a_sz;
        }

        let num_sb128 = sb128w * sb128h;
        let hbd = i32::from(sh.hbd != 0);

        let y_stride = *(&raw const (*f).cur.stride[0]);
        let uv_stride = *(&raw const (*f).cur.stride[1]);
        let has_resize = fh.width[0] != fh.width[1];
        let need_cdef_lpf_copy = n_tc > 1 && has_resize;
        if y_stride * (sbh as isize) * 4 != *(&raw const (*f).lf.cdef_buf_plane_sz[0]) as isize
            || uv_stride * (sbh as isize) * 8 != *(&raw const (*f).lf.cdef_buf_plane_sz[1]) as isize
            || i32::from(need_cdef_lpf_copy) != *(&raw const (*f).lf.need_cdef_lpf_copy)
            || sbh != *(&raw const (*f).lf.cdef_buf_sbh)
        {
            free_aligned((*(&raw const (*f).lf.cdef_line_buf)).cast::<c_void>());
            let layout = compute_cdef_line_layout(y_stride, uv_stride, sbh, need_cdef_lpf_copy);
            let buf = alloc_aligned(layout.alloc_sz, 32).cast::<u8>();
            *(&raw mut (*f).lf.cdef_line_buf) = buf;
            if buf.is_null() {
                *(&raw mut (*f).lf.cdef_buf_plane_sz) = [0, 0];
                return -libc::ENOMEM;
            }
            for row in 0..2usize {
                for pl in 0..3usize {
                    *(&raw mut (*f).lf.cdef_line[row][pl]) =
                        BitDepthPtr::new(buf.add(layout.cdef_line_off[row][pl]));
                }
            }
            if need_cdef_lpf_copy {
                for pl in 0..3usize {
                    *(&raw mut (*f).lf.cdef_lpf_line[pl]) =
                        BitDepthPtr::new(buf.add(layout.cdef_lpf_line_off[pl]));
                }
            }
            *(&raw mut (*f).lf.cdef_buf_plane_sz) = layout.plane_sz;
            *(&raw mut (*f).lf.need_cdef_lpf_copy) = i32::from(need_cdef_lpf_copy);
            *(&raw mut (*f).lf.cdef_buf_sbh) = sbh;
        }

        let num_lines = if n_tc > 1 {
            (sbh * 4) << i32::from(sh.sb128)
        } else {
            12
        };
        let sr_y_stride = *(&raw const (*f).sr_cur.p.stride[0]);
        let sr_uv_stride = *(&raw const (*f).sr_cur.p.stride[1]);
        if sr_y_stride * (num_lines as isize) != *(&raw const (*f).lf.lr_buf_plane_sz[0]) as isize
            || sr_uv_stride * (num_lines as isize) * 2
                != *(&raw const (*f).lf.lr_buf_plane_sz[1]) as isize
        {
            free_aligned((*(&raw const (*f).lf.lr_line_buf)).cast::<c_void>());
            let layout = compute_lr_line_layout(sr_y_stride, sr_uv_stride, num_lines);
            let buf = alloc_aligned(layout.alloc_sz, 64).cast::<u8>();
            *(&raw mut (*f).lf.lr_line_buf) = buf;
            if buf.is_null() {
                *(&raw mut (*f).lf.lr_buf_plane_sz) = [0, 0];
                return -libc::ENOMEM;
            }
            for pl in 0..3usize {
                *(&raw mut (*f).lf.lr_lpf_line[pl]) =
                    BitDepthPtr::new(buf.add(layout.lr_lpf_line_off[pl]));
            }
            *(&raw mut (*f).lf.lr_buf_plane_sz) = layout.plane_sz;
        }

        if num_sb128 != *(&raw const (*f).lf.mask_sz) {
            free((*(&raw const (*f).lf.mask)).cast::<c_void>());
            free((*(&raw const (*f).lf.level)).cast::<c_void>());
            let mask_ptr = malloc(size_of::<Av1Filter>() * num_sb128 as usize).cast::<Av1Filter>();
            let level_sz = size_of::<[u8; 4]>() * (num_sb128 as usize) * 32 * 32 + 3;
            let level_ptr = malloc(level_sz).cast::<[u8; 4]>();
            *(&raw mut (*f).lf.mask) = mask_ptr;
            *(&raw mut (*f).lf.level) = level_ptr;
            if mask_ptr.is_null() || level_ptr.is_null() {
                *(&raw mut (*f).lf.mask_sz) = 0;
                return -libc::ENOMEM;
            }
            level_ptr.cast::<u8>().write_bytes(0, level_sz);
            *(&raw mut (*f).lf.mask_sz) = num_sb128;
        }

        let sr_sb128w = (*(&raw const (*f).sr_cur.p.p.w) + 127) >> 7;
        *(&raw mut (*f).sr_sb128w) = sr_sb128w;
        let lr_mask_sz = sr_sb128w * sb128h;
        if lr_mask_sz != *(&raw const (*f).lf.lr_mask_sz) {
            free((*(&raw const (*f).lf.lr_mask)).cast::<c_void>());
            let lr_ptr =
                malloc(size_of::<Av1Restoration>() * lr_mask_sz as usize).cast::<Av1Restoration>();
            *(&raw mut (*f).lf.lr_mask) = lr_ptr;
            if lr_ptr.is_null() {
                *(&raw mut (*f).lf.lr_mask_sz) = 0;
                return -libc::ENOMEM;
            }
            lr_ptr.write_bytes(0, lr_mask_sz as usize);
            *(&raw mut (*f).lf.lr_mask_sz) = lr_mask_sz;
        }

        *(&raw mut (*f).lf.restore_planes) = compute_restore_planes(fh);

        if i32::from(fh.loopfilter.sharpness) != *(&raw const (*f).lf.last_sharpness) {
            dav1d_calc_eih(
                &mut *(&raw mut (*f).lf.lim_lut),
                i32::from(fh.loopfilter.sharpness),
            );
            *(&raw mut (*f).lf.last_sharpness) = i32::from(fh.loopfilter.sharpness);
        }
        dav1d_calc_lf_values(&mut *(&raw mut (*f).lf.lvl), fh, &[0; 4]);
        (*(&raw const (*f).lf.mask)).write_bytes(0, num_sb128 as usize);

        let ipred_edge_sz = (sbh * sb128w) << hbd;
        if ipred_edge_sz != *(&raw const (*f).ipred_edge_sz) {
            free_aligned((*(&raw const (*f).ipred_edge[0])).cast::<c_void>());
            let edge_ptr = alloc_aligned((ipred_edge_sz * 128 * 3) as usize, 64).cast::<u8>();
            *(&raw mut (*f).ipred_edge[0]) = BitDepthPtr::new(edge_ptr);
            if edge_ptr.is_null() {
                *(&raw mut (*f).ipred_edge_sz) = 0;
                return -libc::ENOMEM;
            }
            *(&raw mut (*f).ipred_edge[1]) =
                BitDepthPtr::new(edge_ptr.add((ipred_edge_sz * 128) as usize));
            *(&raw mut (*f).ipred_edge[2]) =
                BitDepthPtr::new(edge_ptr.add((ipred_edge_sz * 128 * 2) as usize));
            *(&raw mut (*f).ipred_edge_sz) = ipred_edge_sz;
        }

        let re_sz = sb128h * i32::from(fh.tiling.cols);
        if re_sz != *(&raw const (*f).lf.re_sz) {
            free((*(&raw const (*f).lf.tx_lpf_right_edge[0])).cast::<c_void>());
            let re_ptr = malloc((re_sz * 32 * 2) as usize).cast::<u8>();
            *(&raw mut (*f).lf.tx_lpf_right_edge[0]) = re_ptr;
            if re_ptr.is_null() {
                *(&raw mut (*f).lf.re_sz) = 0;
                return -libc::ENOMEM;
            }
            re_ptr.write_bytes(0, (re_sz * 32 * 2) as usize);
            *(&raw mut (*f).lf.tx_lpf_right_edge[1]) = re_ptr.add((re_sz * 32) as usize);
            *(&raw mut (*f).lf.re_sz) = re_sz;
        }

        if (fh.frame_type & 1) != 0 || fh.allow_intrabc != 0 {
            let ret = dav1d_refmvs_init_frame(
                &mut *(&raw mut (*f).rf),
                sh,
                fh,
                &*(&raw const (*f).refpoc),
                &*(&raw const (*f).refrefpoc),
                &*(&raw const (*f).ref_mvs_ref),
                n_tc as i32,
            );
            if ret < 0 {
                return -libc::ENOMEM;
            }
        }

        init_quant_tables(sh, fh, i32::from(fh.quant.yac), &mut *(&raw mut (*f).dq));
        *(&raw mut (*f).qm) = compute_qm_table(fh);

        if fh.switchable_comp_refs != 0 {
            let mut ref_pocs = [0u8; 7];
            for (i, slot) in ref_pocs.iter_mut().enumerate() {
                let ref_hdr = *(&raw const (*f).refp[i].p.frame_hdr);
                *slot = *(&raw const (*ref_hdr).frame_offset);
            }
            let cur_hdr = *(&raw const (*f).cur.frame_hdr);
            let cur_poc = *(&raw const (*cur_hdr).frame_offset);
            *(&raw mut (*f).jnt_weights) =
                compute_jnt_weights(i32::from(sh.order_hint_n_bits), cur_poc, ref_pocs);
        }

        let has_chroma = *(&raw const (*f).cur.p.layout) != DAV1D_PIXEL_LAYOUT_I400;
        let uv_idx1 = usize::from(has_chroma);
        let uv_idx2 = if has_chroma { 2 } else { 0 };
        *(&raw mut (*f).lf.p[0]) = BitDepthPtr::new((*(&raw const (*f).cur.data[0])).cast::<u8>());
        *(&raw mut (*f).lf.p[1]) =
            BitDepthPtr::new((*(&raw const (*f).cur.data[uv_idx1])).cast::<u8>());
        *(&raw mut (*f).lf.p[2]) =
            BitDepthPtr::new((*(&raw const (*f).cur.data[uv_idx2])).cast::<u8>());
        *(&raw mut (*f).lf.sr_p[0]) =
            BitDepthPtr::new((*(&raw const (*f).sr_cur.p.data[0])).cast::<u8>());
        *(&raw mut (*f).lf.sr_p[1]) =
            BitDepthPtr::new((*(&raw const (*f).sr_cur.p.data[uv_idx1])).cast::<u8>());
        *(&raw mut (*f).lf.sr_p[2]) =
            BitDepthPtr::new((*(&raw const (*f).sr_cur.p.data[uv_idx2])).cast::<u8>());

        0
    }
}

/// Initializes per-tile CDFs, MSAC readers, and (for multi-threaded decoding)
/// resets `f.a`.
///
/// # Safety
/// `f` must have completed [`dav1d_decode_frame_init`] and remain uniquely owned.
unsafe fn dav1d_decode_frame_init_cdf(f: *mut Dav1dFrameContext) -> i32 {
    // SAFETY: runs single-threaded before worker dispatch.
    unsafe {
        let c = *(&raw const (*f).c);
        let fh = &*(*(&raw const (*f).frame_hdr));
        if fh.refresh_context != 0 {
            let out_cdf = (*(&raw mut (*f).out_cdf))
                .as_cdf_mut()
                .expect("out_cdf is uniquely owned during frame decode");
            dav1d_cdf_thread_copy(out_cdf, &*(&raw const (*f).in_cdf));
        }

        let mut tile_row = 0i32;
        let mut tile_col = 0i32;
        (*(&raw const (*f).task_thread.update_set)).store(false, Ordering::Release);

        let n_tile_data = *(&raw const (*f).n_tile_data);
        let tile_ptr = *(&raw const (*f).tile);
        let ts_ptr = *(&raw const (*f).ts);
        let tiling_cols = i32::from(fh.tiling.cols);
        let tiling_update = i32::from(fh.tiling.update);
        let refresh_context = fh.refresh_context != 0;

        for i in 0..n_tile_data as usize {
            let tg = &*tile_ptr.add(i);
            let group_slice = if tg.data.data.is_null() {
                debug_assert_eq!(tg.data.sz, 0);
                &[][..]
            } else {
                core::slice::from_raw_parts(tg.data.data, tg.data.sz)
            };
            let res = parse_tile_group(
                fh.tiling.n_bytes,
                tg.start,
                tg.end,
                group_slice,
                |tile_idx, tile_bytes| {
                    let col = tile_col;
                    tile_col += 1;
                    setup_tile(ts_ptr.add(tile_idx as usize), f, tile_bytes, tile_row, col);
                    if tile_col == tiling_cols {
                        tile_col = 0;
                        tile_row += 1;
                    }
                    if tile_idx == tiling_update && refresh_context {
                        (*(&raw const (*f).task_thread.update_set)).store(true, Ordering::Release);
                    }
                },
            );
            if let Err(err) = res {
                return err;
            }
        }

        if *(&raw const (*c).n_tc) > 1 {
            let a_count = (*(&raw const (*f).sb128w) * i32::from(fh.tiling.rows)) as usize;
            let a_slice = core::slice::from_raw_parts_mut(*(&raw const (*f).a), a_count);
            let keyframe = (fh.frame_type & 1) == 0;
            for ctx in a_slice {
                reset_context(ctx, keyframe);
            }
        }

        0
    }
}

/// Single-threaded main frame decoding loop (`n_tc == 1`).
///
/// # Safety
/// `f` must have completed [`dav1d_decode_frame_init_cdf`] with `c.n_tc == 1`.
unsafe fn dav1d_decode_frame_main(f: *mut Dav1dFrameContext) -> i32 {
    // SAFETY: runs exclusively on the single decoder thread (`n_tc == 1`).
    unsafe {
        let c = *(&raw const (*f).c);
        debug_assert_eq!(*(&raw const (*c).n_tc), 1);

        let t = *(&raw const (*c).tc);
        *(&raw mut (*t).f) = f;

        let fh = &*(*(&raw const (*f).frame_hdr));
        let sh = &*(*(&raw const (*f).seq_hdr));
        let sb128w = *(&raw const (*f).sb128w);
        let sbh = *(&raw const (*f).sbh);
        let bw = *(&raw const (*f).bw);
        let sb_step = *(&raw const (*f).sb_step);
        let keyframe = (fh.frame_type & 1) == 0;

        let a_count = (sb128w * i32::from(fh.tiling.rows)) as usize;
        let a_slice = core::slice::from_raw_parts_mut(*(&raw const (*f).a), a_count);
        for ctx in a_slice {
            reset_context(ctx, keyframe);
        }

        let ts_base = *(&raw const (*f).ts);
        let filter_sbrow_fn =
            (*(&raw const (*f).bd_fn.filter_sbrow)).expect("filter_sbrow initialized");
        let tiling_cols = i32::from(fh.tiling.cols);

        for tile_row in 0..i32::from(fh.tiling.rows) {
            let sbh_end = imin(
                i32::from(fh.tiling.row_start_sb[(tile_row + 1) as usize]),
                sbh,
            );
            for sby in i32::from(fh.tiling.row_start_sb[tile_row as usize])..sbh_end {
                let by = sby << (4 + i32::from(sh.sb128));
                *(&raw mut (*t).by) = by;
                let by_end = (by + sb_step) >> 1;
                if fh.use_ref_frame_mvs != 0 {
                    dav1d_refmvs_load_tmvs(
                        &*(&raw const (*f).rf),
                        &*(&raw const (*f).ref_mvs_ref),
                        tile_row,
                        0,
                        bw >> 1,
                        by >> 1,
                        by_end,
                    );
                }
                for tile_col in 0..tiling_cols {
                    *(&raw mut (*t).ts) = ts_base.add((tile_row * tiling_cols + tile_col) as usize);
                    if dav1d_decode_tile_sbrow(t) != 0 {
                        return -libc::EINVAL;
                    }
                }
                if (fh.frame_type & 1) != 0 {
                    dav1d_refmvs_save_tmvs(
                        &*(&raw const (*f).rf),
                        &*(&raw const (*t).rt),
                        (*(&raw const (*f).mvs_ref))
                            .as_ref()
                            .expect("mvs_ref allocated for inter frame"),
                        0,
                        bw >> 1,
                        by >> 1,
                        by_end,
                    );
                }
                filter_sbrow_fn(f, sby);
            }
        }

        0
    }
}

/// Decodes one superblock row of the tile assigned to `t`.
///
/// # Safety
/// `t` must point to a valid worker [`Dav1dTaskContext`] whose `f`, `ts`, and
/// `by` fields have been initialized for the current superblock row.
pub(crate) unsafe fn dav1d_decode_tile_sbrow(t: *mut Dav1dTaskContext) -> i32 {
    // SAFETY: projects only pointers out of `t` without borrowing whole structs.
    let mut backend = unsafe {
        let f = *(&raw const (*t).f);
        let ts = *(&raw mut (*t).ts);
        let c = *(&raw const (*f).c);
        RawTileDecodeBackend { t, f, ts, c }
    };
    decode_tile_sbrow(&mut backend)
}

/// Releases per-frame picture, reference, CDF, segmap, and tile-group handles
/// and records `retval` in `f.task_thread.retval`.
///
/// # Safety
/// `f` must point to a valid [`Dav1dFrameContext`] whose worker tasks have
/// completed (or in single-threaded mode, after `dav1d_decode_frame_main`).
pub(crate) unsafe fn dav1d_decode_frame_exit(f: *mut Dav1dFrameContext, retval: i32) {
    // SAFETY: projects individual fields via `&raw mut` so concurrent atomic
    // waiters on `f.task_thread.done` / `task_counter` / `cond` are never aliased.
    unsafe {
        if !(*(&raw const (*f).sr_cur.p.data[0])).is_null() {
            (*(&raw const (*f).task_thread.error)).store(0, Ordering::SeqCst);
        }
        for i in 0..7usize {
            if !(*(&raw const (*f).refp[i].p.frame_hdr)).is_null() {
                dav1d_thread_picture_unref(&mut *(&raw mut (*f).refp[i]));
            }
            *(&raw mut (*f).ref_mvs_ref[i]) = None;
        }
        dav1d_picture_unref(&mut *(&raw mut (*f).cur));
        dav1d_thread_picture_unref(&mut *(&raw mut (*f).sr_cur));
        dav1d_cdf_thread_unref(&mut *(&raw mut (*f).in_cdf));
        *(&raw mut (*f).cur_segmap_ref) = None;
        *(&raw mut (*f).prev_segmap_ref) = None;
        *(&raw mut (*f).mvs_ref) = None;
        *(&raw mut (*f).seq_hdr_ref) = None;
        *(&raw mut (*f).frame_hdr_ref) = None;

        let n_tile_data = *(&raw const (*f).n_tile_data);
        let tile_ptr = *(&raw const (*f).tile);
        for i in 0..n_tile_data as usize {
            dav1d_data_unref(&mut *(&raw mut (*tile_ptr.add(i)).data));
        }
        (*(&raw const (*f).task_thread.retval)).store(retval, Ordering::SeqCst);
    }
}

/// Orchestrates frame initialization, single- or multi-threaded decoding,
/// optional CDF update, and frame teardown.
///
/// # Safety
/// `f` must point to a valid [`Dav1dFrameContext`] prepared by [`dav1d_submit_frame`].
unsafe fn dav1d_decode_frame(f: *mut Dav1dFrameContext) -> i32 {
    // SAFETY: dispatches frame setup, synchronization with `task_thread`, and cleanup.
    unsafe {
        let mut res = dav1d_decode_frame_init(f);
        if res == 0 {
            res = dav1d_decode_frame_init_cdf(f);
        }
        if res == 0 {
            let c = *(&raw const (*f).c);
            if *(&raw const (*c).n_tc) > 1 {
                res = dav1d_task_run_frame(f);
            } else {
                res = dav1d_decode_frame_main(f);
                let fh = &*(*(&raw const (*f).frame_hdr));
                if res == 0
                    && fh.refresh_context != 0
                    && (*(&raw const (*f).task_thread.update_set)).load(Ordering::Acquire)
                {
                    let out_cdf = (*(&raw mut (*f).out_cdf))
                        .as_cdf_mut()
                        .expect("out_cdf is uniquely owned during frame decode");
                    let update_ts = (*(&raw const (*f).ts)).add(usize::from(fh.tiling.update));
                    dav1d_cdf_thread_update(fh, out_cdf, &*(&raw const (*update_ts).cdf));
                }
            }
        }
        dav1d_decode_frame_exit(f, res);
        let final_res = (*(&raw const (*f).task_thread.retval)).load(Ordering::SeqCst);
        *(&raw mut (*f).n_tile_data) = 0;
        final_res
    }
}

/// Cleans up partial frame state on error inside [`dav1d_submit_frame`].
///
/// # Safety
/// `c` and `f` must be valid, with no live worker tasks referencing `f`.
unsafe fn cleanup_submit_frame_error(c: *mut Dav1dContext, f: *mut Dav1dFrameContext) {
    // SAFETY: projects individual non-scheduler fields via `&raw mut` so sleeping
    // worker threads synchronized on `c.task_thread.state` are never aliased.
    unsafe {
        (*(&raw const (*f).task_thread.error)).store(1, Ordering::SeqCst);
        dav1d_cdf_thread_unref(&mut *(&raw mut (*f).in_cdf));
        dav1d_cdf_thread_unref(&mut *(&raw mut (*f).out_cdf));
        for i in 0..7usize {
            if !(*(&raw const (*f).refp[i].p.frame_hdr)).is_null() {
                dav1d_thread_picture_unref(&mut *(&raw mut (*f).refp[i]));
            }
            *(&raw mut (*f).ref_mvs_ref[i]) = None;
        }
        dav1d_thread_picture_unref(&mut *(&raw mut (*c).out));
        dav1d_picture_unref(&mut *(&raw mut (*f).cur));
        dav1d_thread_picture_unref(&mut *(&raw mut (*f).sr_cur));
        *(&raw mut (*f).cur_segmap_ref) = None;
        *(&raw mut (*f).prev_segmap_ref) = None;
        *(&raw mut (*f).mvs_ref) = None;
        *(&raw mut (*f).seq_hdr_ref) = None;
        *(&raw mut (*f).frame_hdr_ref) = None;
        *(&raw mut (*c).frame_hdr) = ptr::null_mut();
        *(&raw mut (*c).n_tiles) = 0;
        if let Some(tiles) = (&mut *(&raw mut (*c).tile)).as_mut() {
            tiles.clear();
        }
        *(&raw mut (*c).cached_error_timestamp) = *(&raw const (*c).in_0.timestamp);

        let n_tile_data = *(&raw const (*f).n_tile_data);
        let tile_ptr = *(&raw const (*f).tile);
        for i in 0..n_tile_data as usize {
            dav1d_data_unref(&mut *(&raw mut (*tile_ptr.add(i)).data));
        }
        *(&raw mut (*f).n_tile_data) = 0;
    }
}

/// RAII rollback guard for [`submit_frame_inner`] so partial frame state
/// (`c.out`, refreshed `c.refs`/`c.cdf` slots, `f.sr_cur`, `f.cur`, `f.tile`)
/// is always rolled back on BOTH error returns and worker-panic unwinds.
struct SubmitFrameRollbackGuard {
    c: *mut Dav1dContext,
    f: *mut Dav1dFrameContext,
    refresh_frame_flags: u32,
    armed: bool,
}

impl Drop for SubmitFrameRollbackGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        // SAFETY: `c` and `f` are live and no worker tasks reference `f`
        // (on error, frame decode finished; on worker panic, `dav1d_task_run_frame`
        // waited until `live_workers == 0` before unwinding).
        unsafe {
            if self.refresh_frame_flags != 0 {
                for i in 0..8usize {
                    if (self.refresh_frame_flags & (1u32 << i)) != 0 {
                        if !(*(&raw const (*self.c).refs[i].p.p.frame_hdr)).is_null() {
                            dav1d_thread_picture_unref(&mut *(&raw mut (*self.c).refs[i].p));
                        }
                        dav1d_cdf_thread_unref(&mut *(&raw mut (*self.c).cdf[i]));
                        *(&raw mut (*self.c).refs[i].segmap) = None;
                        *(&raw mut (*self.c).refs[i].refmvs) = None;
                    }
                }
            }
            cleanup_submit_frame_error(self.c, self.f);
        }
    }
}

/// Initializes DSP tables for `bpc` if not yet populated on `c.dsp[hbd]`.
///
/// # Safety
/// `dsp` must point to an exclusively owned slot of `c.dsp`.
unsafe fn ensure_dsp_init(dsp: *mut Dav1dDSPTables, bpc: i32) -> Result<(), i32> {
    // SAFETY: DSP init runs on the caller thread before worker dispatch; checking
    // `b8.ipred.intra_pred[DC_PRED]` matches upstream dav1d's union initialization guard.
    unsafe {
        if (*(&raw const (*dsp).b8.ipred.intra_pred[DC_PRED as usize])).is_some() {
            return Ok(());
        }
        match bpc {
            8 => {
                dav1d_cdef_dsp_init_8bpc(&raw mut (*dsp).b8.cdef);
                dav1d_intra_pred_dsp_init_8bpc(&raw mut (*dsp).b8.ipred);
                dav1d_itx_dsp_init_8bpc(&raw mut (*dsp).b8.itx, bpc);
                dav1d_loop_filter_dsp_init_8bpc(&raw mut (*dsp).b8.lf);
                dav1d_loop_restoration_dsp_init_8bpc(&raw mut (*dsp).b8.lr, bpc);
                dav1d_mc_dsp_init_8bpc(&raw mut (*dsp).b8.mc);
                dav1d_film_grain_dsp_init_8bpc(&raw mut (*dsp).b8.fg);
                Ok(())
            }
            10 | 12 => {
                dav1d_cdef_dsp_init_16bpc(&raw mut (*dsp).b16.cdef);
                dav1d_intra_pred_dsp_init_16bpc(&raw mut (*dsp).b16.ipred);
                dav1d_itx_dsp_init_16bpc(&raw mut (*dsp).b16.itx, bpc);
                dav1d_loop_filter_dsp_init_16bpc(&raw mut (*dsp).b16.lf);
                dav1d_loop_restoration_dsp_init_16bpc(&raw mut (*dsp).b16.lr, bpc);
                dav1d_mc_dsp_init_16bpc(&raw mut (*dsp).b16.mc);
                dav1d_film_grain_dsp_init_16bpc(&raw mut (*dsp).b16.fg);
                Ok(())
            }
            _ => Err(-libc::ENOPROTOOPT),
        }
    }
}

/// Populates `f.bd_fn` with the 8-bit or 16-bit reconstruction and filter
/// entry points.
#[inline]
fn select_bd_fn(hbd: u8) -> Dav1dFrameContextBdFn {
    if hbd == 0 {
        Dav1dFrameContextBdFn {
            recon_b_inter: Some(dav1d_recon_b_inter_8bpc),
            recon_b_intra: Some(dav1d_recon_b_intra_8bpc),
            filter_sbrow: Some(dav1d_filter_sbrow_8bpc),
            filter_sbrow_deblock_cols: Some(dav1d_filter_sbrow_deblock_cols_8bpc),
            filter_sbrow_deblock_rows: Some(dav1d_filter_sbrow_deblock_rows_8bpc),
            filter_sbrow_cdef: Some(dav1d_filter_sbrow_cdef_8bpc),
            filter_sbrow_resize: Some(dav1d_filter_sbrow_resize_8bpc),
            filter_sbrow_lr: Some(dav1d_filter_sbrow_lr_8bpc),
            backup_ipred_edge: Some(dav1d_backup_ipred_edge_8bpc),
            copy_pal_block_y: Some(dav1d_copy_pal_block_y_8bpc),
            copy_pal_block_uv: Some(dav1d_copy_pal_block_uv_8bpc),
            read_pal_plane: Some(dav1d_read_pal_plane_8bpc),
            read_pal_uv: Some(dav1d_read_pal_uv_8bpc),
        }
    } else {
        Dav1dFrameContextBdFn {
            recon_b_inter: Some(dav1d_recon_b_inter_16bpc),
            recon_b_intra: Some(dav1d_recon_b_intra_16bpc),
            filter_sbrow: Some(dav1d_filter_sbrow_16bpc),
            filter_sbrow_deblock_cols: Some(dav1d_filter_sbrow_deblock_cols_16bpc),
            filter_sbrow_deblock_rows: Some(dav1d_filter_sbrow_deblock_rows_16bpc),
            filter_sbrow_cdef: Some(dav1d_filter_sbrow_cdef_16bpc),
            filter_sbrow_resize: Some(dav1d_filter_sbrow_resize_16bpc),
            filter_sbrow_lr: Some(dav1d_filter_sbrow_lr_16bpc),
            backup_ipred_edge: Some(dav1d_backup_ipred_edge_16bpc),
            copy_pal_block_y: Some(dav1d_copy_pal_block_y_16bpc),
            copy_pal_block_uv: Some(dav1d_copy_pal_block_uv_16bpc),
            read_pal_plane: Some(dav1d_read_pal_plane_16bpc),
            read_pal_uv: Some(dav1d_read_pal_uv_16bpc),
        }
    }
}

/// Validates headers and references, allocates frame pictures and side buffers,
/// updates reference slots, and runs [`dav1d_decode_frame`].
///
/// # Safety
/// `c` must point to a valid [`Dav1dContext`] with parsed `seq_hdr`, `frame_hdr`,
/// and `tile` groups ready for submission.
pub(crate) unsafe fn dav1d_submit_frame(c: *mut Dav1dContext) -> i32 {
    // SAFETY: projects only non-scheduler fields of `c` and `f` via `&raw const` /
    // `&raw mut` so idle worker threads on `c.task_thread` are never aliased.
    // `submit_frame_inner` arms `SubmitFrameRollbackGuard`, guaranteeing full
    // rollback on both negative error returns and worker-panic unwinds.
    unsafe {
        let f = *(&raw const (*c).fc);
        submit_frame_inner(c, f)
    }
}

/// Inner implementation of [`dav1d_submit_frame`] guarded by [`SubmitFrameRollbackGuard`]
/// so both error returns and worker-panic unwinds always perform complete rollback.
///
/// # Safety
/// Same preconditions as [`dav1d_submit_frame`].
unsafe fn submit_frame_inner(c: *mut Dav1dContext, f: *mut Dav1dFrameContext) -> i32 {
    let mut rollback = SubmitFrameRollbackGuard {
        c,
        f,
        refresh_frame_flags: 0,
        armed: true,
    };
    // SAFETY: runs on the caller thread before worker tasks are queued for `f`.
    unsafe {
        *(&raw mut (*f).seq_hdr) = *(&raw const (*c).seq_hdr);
        *(&raw mut (*f).seq_hdr_ref) = (&*(&raw const (*c).seq_hdr_ref)).clone();
        *(&raw mut (*f).frame_hdr) = *(&raw const (*c).frame_hdr);
        *(&raw mut (*f).frame_hdr_ref) = (&mut *(&raw mut (*c).frame_hdr_ref)).take();
        *(&raw mut (*c).frame_hdr) = ptr::null_mut();

        let seq_hdr = &*(*(&raw const (*f).seq_hdr));
        let hbd = seq_hdr.hbd;
        let bpc = 8 + 2 * i32::from(hbd);
        let dsp_slot = &raw mut (*c).dsp[hbd as usize];
        *(&raw mut (*f).dsp) = dsp_slot.cast_const();

        if let Err(err) = ensure_dsp_init(dsp_slot, bpc) {
            log(
                (&*(&raw const (*c).logger)).as_ref(),
                format_args!("Compiled without support for {bpc}-bit decoding\n"),
            );
            return err;
        }

        *(&raw mut (*f).bd_fn) = select_bd_fn(hbd);

        let mut ref_coded_width = [0i32; 7];
        let is_inter = ((*(*(&raw const (*f).frame_hdr))).frame_type & 1) != 0;
        if is_inter {
            let primary_ref = i32::from((*(*(&raw const (*f).frame_hdr))).primary_ref_frame);
            if primary_ref != DAV1D_PRIMARY_REF_NONE {
                let pri_ref =
                    i32::from((*(*(&raw const (*f).frame_hdr))).refidx[primary_ref as usize]);
                if (*(&raw const (*c).refs[pri_ref as usize].p.p.data[0])).is_null() {
                    return -libc::EINVAL;
                }
            }

            // Mutate `frame_hdr.gmv` shear parameters through the uniquely owned
            // `HeaderBuf<Dav1dFrameHeader>`, then refresh the cached `f.frame_hdr`
            // raw pointer so its `UnsafeCell<T>` provenance stays valid under Miri.
            let fh_ref_slot = &mut *(&raw mut (*f).frame_hdr_ref);
            let fh_mut = fh_ref_slot
                .as_mut()
                .expect("frame_hdr_ref present in dav1d_submit_frame")
                .as_frame_hdr_mut()
                .expect("frame_hdr_ref uniquely owned before picture alloc");

            for i in 0..7usize {
                let refidx = i32::from(fh_mut.refidx[i]) as usize;
                let ref_pic = &*(&raw const (*c).refs[refidx].p);
                if ref_pic.p.data[0].is_null() {
                    return -libc::EINVAL;
                }
                let svc = match validate_ref_picture(
                    fh_mut,
                    seq_hdr,
                    bpc,
                    ref_pic.p.p.w,
                    ref_pic.p.p.h,
                    ref_pic.p.p.layout,
                    ref_pic.p.p.bpc,
                ) {
                    Ok(svc) => svc,
                    Err(err) => return err,
                };
                dav1d_thread_picture_ref(&mut *(&raw mut (*f).refp[i]), ref_pic);
                ref_coded_width[i] = *(&raw const (*ref_pic.p.frame_hdr).width[0]);
                *(&raw mut (*f).svc[i]) = svc;
                *(&raw mut (*f).gmv_warp_allowed[i]) =
                    compute_gmv_warp_allowed_one(fh_mut, i, svc[0].scale);
            }

            // Refresh raw pointer from `HeaderBuf::as_mut_ptr` (`UnsafeCell::get`)
            // after ending the `&mut Dav1dFrameHeader` borrow.
            *(&raw mut (*f).frame_hdr) = fh_ref_slot
                .as_ref()
                .expect("frame_hdr_ref still present")
                .as_frame_hdr_ptr();
        }

        let fh = &*(*(&raw const (*f).frame_hdr));
        if i32::from(fh.primary_ref_frame) == DAV1D_PRIMARY_REF_NONE {
            dav1d_cdf_thread_init_static(&mut *(&raw mut (*f).in_cdf), u32::from(fh.quant.yac));
        } else {
            let pri_ref = i32::from(fh.refidx[fh.primary_ref_frame as usize]) as usize;
            dav1d_cdf_thread_ref(
                &mut *(&raw mut (*f).in_cdf),
                &*(&raw const (*c).cdf[pri_ref]),
            );
        }

        if fh.refresh_context != 0 {
            let res = dav1d_cdf_thread_alloc(
                (&*(&raw const (*c).cdf_pool)).as_ref(),
                &mut *(&raw mut (*f).out_cdf),
            );
            if res < 0 {
                return res;
            }
        }

        let n_tile_data = (&*(&raw const (*c).tile)).as_ref().map_or(0, Vec::len) as i32;
        if *(&raw const (*f).n_tile_data_alloc) < n_tile_data {
            free((*(&raw const (*f).tile)).cast::<c_void>());
            debug_assert!(n_tile_data < i32::MAX / size_of::<Dav1dTileGroup>() as i32);
            let tile_ptr =
                malloc(n_tile_data as usize * size_of::<Dav1dTileGroup>()).cast::<Dav1dTileGroup>();
            *(&raw mut (*f).tile) = tile_ptr;
            if tile_ptr.is_null() {
                *(&raw mut (*f).n_tile_data) = 0;
                *(&raw mut (*f).n_tile_data_alloc) = 0;
                return -libc::ENOMEM;
            }
            *(&raw mut (*f).n_tile_data_alloc) = n_tile_data;
        }
        let tile_ptr = *(&raw const (*f).tile);
        if let Some(tiles) = (&mut *(&raw mut (*c).tile)).as_mut() {
            for (idx, tg) in tiles.drain(..).enumerate() {
                tile_ptr.add(idx).write(tg);
            }
        }
        *(&raw mut (*f).n_tile_data) = n_tile_data;

        let timestamp = *(&raw const (*tile_ptr).data.timestamp);
        let res = dav1d_thread_picture_alloc(
            ThreadPictureStream {
                alloc: PictureAllocator {
                    pool: &*(&raw const (*c).picture_pool),
                    logger: &*(&raw const (*c).logger),
                },
                output_invisible_frames: *(&raw const (*c).output_invisible_frames),
                max_spatial_id: *(&raw const (*c).max_spatial_id),
                frame_flags: &mut *(&raw mut (*c).frame_flags),
                content_light: *(&raw const (*c).content_light),
                content_light_ref: &*(&raw const (*c).content_light_ref),
                mastering_display: *(&raw const (*c).mastering_display),
                mastering_display_ref: &*(&raw const (*c).mastering_display_ref),
                itut_t35_ref: &mut *(&raw mut (*c).itut_t35_ref),
            },
            ThreadPictureFrame {
                sr_cur: &mut *(&raw mut (*f).sr_cur),
                seq_hdr: *(&raw const (*f).seq_hdr),
                seq_hdr_ref: &*(&raw const (*f).seq_hdr_ref),
                frame_hdr: *(&raw const (*f).frame_hdr),
                frame_hdr_ref: &*(&raw const (*f).frame_hdr_ref),
            },
            fh,
            seq_hdr.layout,
            timestamp,
            bpc,
        );
        if res < 0 {
            return res;
        }

        if fh.width[0] != fh.width[1] {
            let res = dav1d_picture_alloc_copy(
                PictureAllocator {
                    pool: &*(&raw const (*c).picture_pool),
                    logger: &*(&raw const (*c).logger),
                },
                &mut *(&raw mut (*f).cur),
                fh.width[0],
                &*(&raw const (*f).sr_cur.p),
            );
            if res < 0 {
                return res;
            }
            let (resize_step, resize_start) = compute_resize_params(
                *(&raw const (*f).cur.p.w),
                *(&raw const (*f).sr_cur.p.p.w),
                *(&raw const (*f).cur.p.layout),
            );
            *(&raw mut (*f).resize_step) = resize_step;
            *(&raw mut (*f).resize_start) = resize_start;
        } else {
            dav1d_picture_ref(&mut *(&raw mut (*f).cur), &*(&raw const (*f).sr_cur.p));
        }

        if fh.show_frame != 0 || *(&raw const (*c).output_invisible_frames) != 0 {
            dav1d_thread_picture_ref(&mut *(&raw mut (*c).out), &*(&raw const (*f).sr_cur));
            *(&raw mut (*c).event_flags) |=
                dav1d_picture_get_event_flags(&*(&raw const (*f).sr_cur));
        }

        let geo = compute_frame_geometry(seq_hdr, fh, *(&raw const (*f).cur.p.bpc));
        *(&raw mut (*f).w4) = geo.w4;
        *(&raw mut (*f).h4) = geo.h4;
        *(&raw mut (*f).bw) = geo.bw;
        *(&raw mut (*f).bh) = geo.bh;
        *(&raw mut (*f).sb128w) = geo.sb128w;
        *(&raw mut (*f).sb128h) = geo.sb128h;
        *(&raw mut (*f).sb_shift) = geo.sb_shift;
        *(&raw mut (*f).sb_step) = geo.sb_step;
        *(&raw mut (*f).sbh) = geo.sbh;
        *(&raw mut (*f).b4_stride) = geo.b4_stride;
        *(&raw mut (*f).bitdepth_max) = geo.bitdepth_max;
        (*(&raw const (*f).task_thread.error)).store(0, Ordering::SeqCst);
        (*(&raw const (*f).task_thread.task_counter)).store(geo.task_counter, Ordering::SeqCst);

        if is_inter || fh.allow_intrabc != 0 {
            let mvs_sz = size_of::<refmvs_temporal_block>()
                * (geo.sb128h as usize)
                * 16
                * ((geo.b4_stride >> 1) as usize);
            let mvs_ref = (&*(&raw const (*c).refmvs_pool))
                .as_ref()
                .and_then(|pool| Dav1dRef::create_using_pool(pool, mvs_sz));
            *(&raw mut (*f).mvs_ref) = mvs_ref;
            if (*(&raw const (*f).mvs_ref)).is_none() {
                return -libc::ENOMEM;
            }
            if fh.allow_intrabc == 0 {
                for i in 0..7usize {
                    let ref_hdr = *(&raw const (*f).refp[i].p.frame_hdr);
                    *(&raw mut (*f).refpoc[i]) = *(&raw const (*ref_hdr).frame_offset);
                }
            } else {
                *(&raw mut (*f).refpoc) = [0; 7];
            }
            if fh.use_ref_frame_mvs != 0 {
                for i in 0..7usize {
                    let refidx = i32::from(fh.refidx[i]) as usize;
                    let ref_w = ((ref_coded_width[i] + 7) >> 3) << 1;
                    let ref_h = ((*(&raw const (*f).refp[i].p.p.h) + 7) >> 3) << 1;
                    *(&raw mut (*f).ref_mvs_ref[i]) = (&*(&raw const (*c).refs[refidx].refmvs))
                        .as_ref()
                        .filter(|_| ref_w == geo.bw && ref_h == geo.bh)
                        .cloned();
                    *(&raw mut (*f).refrefpoc[i]) = *(&raw const (*c).refs[refidx].refpoc);
                }
            } else {
                *(&raw mut (*f).ref_mvs_ref) = [const { None }; 7];
            }
        } else {
            *(&raw mut (*f).mvs_ref) = None;
            *(&raw mut (*f).ref_mvs_ref) = [const { None }; 7];
        }

        if fh.segmentation.enabled != 0 {
            *(&raw mut (*f).prev_segmap_ref) = None;
            *(&raw mut (*f).prev_segmap) = ptr::null();
            if fh.segmentation.temporal != 0 || fh.segmentation.update_map == 0 {
                let pri_ref = i32::from(fh.primary_ref_frame);
                debug_assert_ne!(pri_ref, DAV1D_PRIMARY_REF_NONE);
                let ref_w = ((ref_coded_width[pri_ref as usize] + 7) >> 3) << 1;
                let ref_h = ((*(&raw const (*f).refp[pri_ref as usize].p.p.h) + 7) >> 3) << 1;
                if ref_w == geo.bw && ref_h == geo.bh {
                    let ref_slot = i32::from(fh.refidx[pri_ref as usize]) as usize;
                    if let Some(segmap) = (&*(&raw const (*c).refs[ref_slot].segmap)).as_ref() {
                        *(&raw mut (*f).prev_segmap) =
                            segmap.as_mut_ptr().cast::<u8>().cast_const();
                        *(&raw mut (*f).prev_segmap_ref) = Some(segmap.clone());
                    }
                }
            }

            let segmap_size = (geo.b4_stride as usize) * 32 * (geo.sb128h as usize);
            if fh.segmentation.update_map != 0 {
                let cur_ref = (&*(&raw const (*c).segmap_pool))
                    .as_ref()
                    .and_then(|pool| Dav1dRef::create_using_pool(pool, segmap_size));
                *(&raw mut (*f).cur_segmap_ref) = cur_ref;
                let Some(cur_ref) = (&*(&raw const (*f).cur_segmap_ref)).as_ref() else {
                    *(&raw mut (*f).prev_segmap_ref) = None;
                    return -libc::ENOMEM;
                };
                *(&raw mut (*f).cur_segmap) = cur_ref.as_mut_ptr().cast::<u8>();
            } else if let Some(prev) = (&*(&raw const (*f).prev_segmap_ref)).as_ref() {
                *(&raw mut (*f).cur_segmap) = prev.as_mut_ptr().cast::<u8>();
                *(&raw mut (*f).cur_segmap_ref) = Some(prev.clone());
            } else {
                let cur_ref = (&*(&raw const (*c).segmap_pool))
                    .as_ref()
                    .and_then(|pool| Dav1dRef::create_using_pool(pool, segmap_size));
                *(&raw mut (*f).cur_segmap_ref) = cur_ref;
                let Some(cur_ref) = (&*(&raw const (*f).cur_segmap_ref)).as_ref() else {
                    return -libc::ENOMEM;
                };
                let ptr = cur_ref.as_mut_ptr().cast::<u8>();
                *(&raw mut (*f).cur_segmap) = ptr;
                ptr.write_bytes(0, segmap_size);
            }
        } else {
            *(&raw mut (*f).cur_segmap) = ptr::null_mut();
            *(&raw mut (*f).cur_segmap_ref) = None;
            *(&raw mut (*f).prev_segmap_ref) = None;
        }

        let refresh_frame_flags = u32::from(fh.refresh_frame_flags);
        let refresh_context = fh.refresh_context != 0;
        let allow_intrabc = fh.allow_intrabc != 0;
        rollback.refresh_frame_flags = refresh_frame_flags;
        for i in 0..8usize {
            if (refresh_frame_flags & (1u32 << i)) != 0 {
                if !(*(&raw const (*c).refs[i].p.p.frame_hdr)).is_null() {
                    dav1d_thread_picture_unref(&mut *(&raw mut (*c).refs[i].p));
                }
                dav1d_thread_picture_ref(
                    &mut *(&raw mut (*c).refs[i].p),
                    &*(&raw const (*f).sr_cur),
                );
                dav1d_cdf_thread_unref(&mut *(&raw mut (*c).cdf[i]));
                if !refresh_context {
                    dav1d_cdf_thread_ref(&mut *(&raw mut (*c).cdf[i]), &*(&raw const (*f).in_cdf));
                }
                *(&raw mut (*c).refs[i].segmap) = (&*(&raw const (*f).cur_segmap_ref)).clone();
                *(&raw mut (*c).refs[i].refmvs) = if !allow_intrabc {
                    (&*(&raw const (*f).mvs_ref)).clone()
                } else {
                    None
                };
                *(&raw mut (*c).refs[i].refpoc) = *(&raw const (*f).refpoc);
            }
        }

        let res = dav1d_decode_frame(f);
        if res < 0 {
            return res;
        }

        if refresh_context {
            for i in 0..8usize {
                if (refresh_frame_flags & (1u32 << i)) != 0 {
                    dav1d_cdf_thread_ref(&mut *(&raw mut (*c).cdf[i]), &*(&raw const (*f).out_cdf));
                }
            }
        }
        dav1d_cdf_thread_unref(&mut *(&raw mut (*f).out_cdf));
        rollback.armed = false;

        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::UnsafeCell;
    use std::sync::Barrier;

    /// Regression test verified under Miri (Stacked Borrows and Tree Borrows):
    /// two concurrent SB64 tile workers sharing a single 128-px `BlockContext`
    /// (`0..16` vs `16..32`) and a single `Av1Filter` (`quadrant 0` vs `quadrant 1`)
    /// must read and write every decode context field without aliasing UB.
    #[test]
    fn sb64_shared_block_context_and_lf_mask_two_thread_miri() {
        struct SendCellPtr<T>(*mut T);
        // SAFETY: the two spawned threads touch strictly disjoint halves of the
        // `BlockContext` (`0..16` vs `16..32`) and `Av1Filter` (left vs right 64px).
        unsafe impl<T> Send for SendCellPtr<T> {}
        // SAFETY: same disjoint column/quadrant partitioning invariant.
        unsafe impl<T> Sync for SendCellPtr<T> {}

        // SAFETY: `BlockContext` is a plain-old-data C struct.
        let shared_a = Box::new(UnsafeCell::new(unsafe {
            MaybeUninit::<BlockContext>::zeroed().assume_init()
        }));
        // SAFETY: `Av1Filter` is a plain-old-data C struct.
        let shared_lf = Box::new(UnsafeCell::new(unsafe {
            MaybeUninit::<Av1Filter>::zeroed().assume_init()
        }));
        let a_handle = SendCellPtr(shared_a.get());
        let lf_handle = SendCellPtr(shared_lf.get());

        let barrier = Barrier::new(2);
        std::thread::scope(|s| {
            let a_ref = &a_handle;
            let lf_ref = &lf_handle;
            let barrier_ref = &barrier;

            let spawn_half = |half: usize| {
                s.spawn(move || {
                    let bx4 = half * 16; // 0 or 16
                    let bx8 = half * 8; // 0 or 8
                    let cbx4 = half * 16; // 0 or 16 (I444)

                    // SAFETY: `Dav1dTaskContext` is a POD struct for thread-local scratch.
                    let mut task = Box::new(unsafe {
                        MaybeUninit::<Dav1dTaskContext>::zeroed().assume_init()
                    });
                    // SAFETY: `Dav1dTileState` is a POD struct for thread-local tile state.
                    let mut tile =
                        Box::new(unsafe { MaybeUninit::<Dav1dTileState>::zeroed().assume_init() });
                    task.a = a_ref.0;
                    task.lf_mask = lf_ref.0;
                    task.bx = bx4 as i32;
                    task.by = 0;
                    // SAFETY: `half` is 0 or 1 inside `Av1Filter::cdef_idx: [i8; 4]`.
                    task.cur_sb_cdef_idx_ptr =
                        unsafe { (&raw mut (*lf_ref.0).cdef_idx).cast::<i8>().add(half) };

                    let mut backend = RawTileDecodeBackend {
                        t: &raw mut *task,
                        f: ptr::null(),
                        ts: &raw mut *tile,
                        c: ptr::null(),
                    };

                    let tag = (half as u8) + 1;
                    barrier_ref.wait();

                    for iter in 0..8usize {
                        let off = bx4 + (iter & 3) * 4;
                        let part_off = bx8 + (iter & 3) * 2;

                        // Exercise `fill_tx`, `fill_uvmode`, `fill_partition`.
                        backend.fill_tx(off, 2, tag as i8, 0, 2, tag as i8);
                        backend.fill_uvmode(cbx4 + (iter & 3) * 4, 2, 0, 2, tag + 10);
                        backend.fill_partition(part_off, 0, 1, tag + 20, tag + 20);

                        // Exercise intra, intrabc, and inter context writes.
                        backend.update_intra_ctx(
                            off, 0, 2, 2, tag as i8, tag as i8, tag, tag, tag, tag, tag, true,
                        );
                        backend.update_intrabc_ctx(off, 0, 2, 2, tag, tag);
                        backend.update_inter_ctx(
                            off,
                            0,
                            2,
                            2,
                            tag,
                            tag,
                            tag,
                            tag,
                            [tag, tag],
                            tag,
                            [tag as i8, (tag + 1) as i8],
                        );

                        // Exercise every single-cell and odd-zero above-context read.
                        let _ = backend.a_seg_pred(off);
                        let _ = backend.a_skip_mode(off);
                        let _ = backend.a_skip(off);
                        let _ = backend.a_intra(off);
                        let _ = backend.a_mode(off);
                        let _ = backend.a_pal_sz(off);
                        let _ = backend.a_tx_intra(off);
                        let _ = backend.a_tx(off);
                        let _ = backend.a_partition(part_off);
                        let _ = backend.a_neighbor_refs(off);
                        let _ = backend.a_filter_ref(off, 0);
                        let _ = backend.a_filter_ref(off, 1);
                        let _ = backend.a_intra_has_odd_zero(off, 2);

                        // Exercise `cdef_idx` and `noskip_mask` per-quadrant writes.
                        let _ = backend.cdef_idx_is_unset(0);
                        backend.set_cdef_idx(0, 16, 16, tag as i8);
                        backend.set_noskip_mask(off, 0, 4, 4);
                    }
                })
            };

            let h0 = spawn_half(0);
            let h1 = spawn_half(1);
            h0.join().expect("SB64 left tile worker succeeded");
            h1.join().expect("SB64 right tile worker succeeded");
        });

        // SAFETY: both threads joined; verify both halves preserved their exact values.
        let (final_a, final_lf) = unsafe { (&*shared_a.get(), &*shared_lf.get()) };
        assert_eq!(&final_a.tx[0..16], &[1i8; 16]);
        assert_eq!(&final_a.tx[16..32], &[2i8; 16]);
        assert_eq!(&final_a.uvmode[0..16], &[11u8; 16]);
        assert_eq!(&final_a.uvmode[16..32], &[12u8; 16]);
        assert_eq!(&final_a.partition[0..8], &[21u8; 8]);
        assert_eq!(&final_a.partition[8..16], &[22u8; 8]);
        assert_eq!(&final_a.mode[0..16], &[1u8; 16]);
        assert_eq!(&final_a.mode[16..32], &[2u8; 16]);
        assert_eq!(final_lf.cdef_idx[0], 1);
        assert_eq!(final_lf.cdef_idx[1], 2);
        assert_eq!(final_lf.noskip_mask[0][0], 0xffff);
        assert_eq!(final_lf.noskip_mask[0][1], 0xffff);
    }

    /// Regression test verified under Miri (Stacked Borrows and Tree Borrows):
    /// `RawTileDecodeBackend::check_trailing_bits` in `strict_std_compliance`
    /// mode must read `*p.offset(-1)` without provenance UB after both
    /// `dav1d_msac_init` and `Msac::ctx_refill` drain `buf_pos` to `buf_end`.
    #[test]
    fn check_trailing_bits_drained_buffer_full_provenance_miri() {
        // Case 1: short tile buffer drained immediately inside `dav1d_msac_init`.
        let short_valid: [u8; 4] = [0x00, 0x00, 0x00, 0x80];
        let short_invalid: [u8; 4] = [0x00, 0x00, 0x00, 0x00];
        for (buf, expected_invalid) in [(&short_valid, false), (&short_invalid, true)] {
            // SAFETY: POD scratch tile state for test only.
            let mut tile =
                Box::new(unsafe { MaybeUninit::<Dav1dTileState>::zeroed().assume_init() });
            dav1d_msac_init(&mut tile.msac, buf, true);
            assert_eq!(tile.msac.buf_pos, tile.msac.buf_end);
            assert!(tile.msac.cnt > -15);

            // Check backwards offset immediately after init (`n_bytes < 0`).
            {
                let backend = RawTileDecodeBackend {
                    t: ptr::null_mut(),
                    f: ptr::null(),
                    ts: &raw mut *tile,
                    c: ptr::null(),
                };
                let _ = backend.check_trailing_bits();
            }

            // Consume bits until `cnt == -7` (`n_bytes == 0`, `p == buf_end`,
            // `pattern == 0x80`) so `*p.offset(-1)` reads `buf[3]` directly.
            while tile.msac.cnt > -7 {
                // SAFETY: `tile.msac` was initialized from `buf`, which stays live.
                let mut msac = unsafe { Msac::from_raw(&mut tile.msac) };
                let _ = crate::decode_mode::decode_bools(&mut msac, 1);
            }
            assert_eq!(tile.msac.buf_pos, tile.msac.buf_end);
            assert_eq!(tile.msac.cnt, -7);

            let backend = RawTileDecodeBackend {
                t: ptr::null_mut(),
                f: ptr::null(),
                ts: &raw mut *tile,
                c: ptr::null(),
            };
            assert_eq!(backend.check_trailing_bits(), expected_invalid);
        }

        // Case 2: longer tile buffer drained during `Msac::ctx_refill`.
        let long_valid: [u8; 10] = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80];
        let long_invalid: [u8; 10] = [0x00; 10];
        for (buf, expected_invalid) in [(&long_valid, false), (&long_invalid, true)] {
            // SAFETY: POD scratch tile state for test only.
            let mut tile =
                Box::new(unsafe { MaybeUninit::<Dav1dTileState>::zeroed().assume_init() });
            dav1d_msac_init(&mut tile.msac, buf, true);
            assert_ne!(
                tile.msac.buf_pos, tile.msac.buf_end,
                "initial refill should leave trailing bytes for ctx_refill"
            );

            // Decode until `ctx_refill` drains the buffer and `cnt == -7`.
            while tile.msac.buf_pos != tile.msac.buf_end || tile.msac.cnt > -7 {
                // SAFETY: `tile.msac` was initialized from `buf`, which stays live.
                let mut msac = unsafe { Msac::from_raw(&mut tile.msac) };
                let _ = crate::decode_mode::decode_bools(&mut msac, 1);
            }
            assert_eq!(tile.msac.buf_pos, tile.msac.buf_end);
            assert_eq!(tile.msac.cnt, -7);

            let backend = RawTileDecodeBackend {
                t: ptr::null_mut(),
                f: ptr::null(),
                ts: &raw mut *tile,
                c: ptr::null(),
            };
            assert_eq!(backend.check_trailing_bits(), expected_invalid);
        }
    }
}
