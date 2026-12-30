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

//! Thin, documented `unsafe` boundary adapters connecting `Dav1dFrameContext` /
//! `Dav1dTaskContext` and `f.dsp.*` C-ABI tables to the safe, bit-depth-generic
//! reconstruction engine in [`crate::recon`].
//!
//! All field projections from `Dav1dFrameContext`, `Dav1dTileState`, and
//! `Dav1dContext` use `&raw const` / `&raw mut` so sibling fields touched
//! concurrently by worker threads (such as `ts.progress`, `f.lf.*`, and
//! `f.task_thread.*`) are never borrowed.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use crate::b16::cdef_apply_tmpl::dav1d_cdef_brow_16bpc;
use crate::b16::lf_apply_tmpl::{
    dav1d_copy_lpf_16bpc, dav1d_loopfilter_sbrow_cols_16bpc, dav1d_loopfilter_sbrow_rows_16bpc,
};
use crate::b16::lr_apply_tmpl::dav1d_lr_sbrow_16bpc;
use crate::b16::types::Dav1dDSPContext as Dav1dDSPContext16;
use crate::b8::cdef_apply_tmpl::dav1d_cdef_brow_8bpc;
use crate::b8::lf_apply_tmpl::{
    dav1d_copy_lpf_8bpc, dav1d_loopfilter_sbrow_cols_8bpc, dav1d_loopfilter_sbrow_rows_8bpc,
};
use crate::b8::lr_apply_tmpl::dav1d_lr_sbrow_8bpc;
use crate::b8::types::Dav1dDSPContext as Dav1dDSPContext8;
use crate::common::coefs::{decode_coefs, CoefBlockCtx, CoefBlockPred};
use crate::common::ctx::{memset_likely_pow2, memset_pow2};
use crate::common::tables::dav1d_txfm_dimensions;
use crate::intra_neighbors::{
    prefilter_row_offset, prepare as prepare_intra_edges, Block as NeighborBlock, NeighborSource,
    Pixel as NeighborPixel,
};
use crate::recon::{
    self, BackupIpredEdgeConfig, BackupIpredEdgeTarget, CompoundKind, FilterSbrowBackend,
    FilterSbrowConfig, InterBlockParams, InterFrameConfig, InterIntraKind, InterPredKind,
    InterResidualParams, IntraBlockParams, IntraFrameConfig, McDst, McRef, ReconBackend,
    ReconPixel, RefPicId, RefPicMeta, WarpParams,
};
use crate::types::{
    mv, refmvs_block, Av1Block, Av1Filter, BlockContext, BlockSize, Dav1dDSPTables,
    Dav1dFrameContext, Dav1dPixelLayout, Dav1dTaskContext, Dav1dTileState, EdgeFlags, Filter2d,
    IntraPredMode, Msac, RectTxfmSize, ScalableMotionParams, TxfmType, COMP_INTER_AVG,
    COMP_INTER_NONE, COMP_INTER_SEG, COMP_INTER_WEDGE, COMP_INTER_WEIGHTED_AVG,
    DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I444, DC_PRED, INTER_INTRA_BLEND,
};

/// Bit-depth specialization of the raw DSP tables and `Dav1dTaskContext` union
/// projections for 8-bit (`u8`) and 10/12-bit (`u16`).
///
/// # Safety (shared contract for all `unsafe fn` trait methods below)
/// - `tables` must point to an initialized `Dav1dDSPTables` matching `Self`'s bit depth.
/// - `t` must point to the calling worker's exclusively owned `Dav1dTaskContext` for a
///   frame of `Self`'s bit depth; returned scratch pointers must not be aliased across
///   disjoint union arms simultaneously.
/// - `call_*` DSP wrappers forward raw picture/scratch/mask pointers to the active DSP
///   table slots; callers must uphold the corresponding `Dav1d*DSPContext` bounds,
///   stride, alignment, and non-aliasing preconditions.
#[allow(clippy::too_many_arguments)]
trait DspReconPixel: ReconPixel + NeighborPixel {
    type Dsp: Copy;

    unsafe fn dsp(tables: *const Dav1dDSPTables) -> *const Self::Dsp;

    unsafe fn cf_mut(t: *mut Dav1dTaskContext) -> *mut [Self::Coef; 1024];
    unsafe fn al_pal_mut(t: *mut Dav1dTaskContext) -> *mut [[[[Self; 8]; 3]; 32]; 2];
    unsafe fn pal_mut(t: *mut Dav1dTaskContext) -> *mut [[Self; 8]; 3];
    unsafe fn edge_mut(t: *mut Dav1dTaskContext) -> *mut [Self; 257];
    unsafe fn interintra_mut(t: *mut Dav1dTaskContext) -> *mut [Self; 4096];
    unsafe fn lap_mut(t: *mut Dav1dTaskContext) -> *mut [Self; 4096];
    unsafe fn emu_edge_mut(t: *mut Dav1dTaskContext) -> *mut [Self; 84160];

    #[inline(always)]
    fn mid_gray(bitdepth_max: i32) -> i32 {
        if Self::IS_8BPC {
            128
        } else {
            (bitdepth_max + 1) / 2
        }
    }

    unsafe fn call_emu_edge(
        dsp: *const Self::Dsp,
        bw: isize,
        bh: isize,
        iw: isize,
        ih: isize,
        x: isize,
        y: isize,
        dst: *mut Self,
        dst_stride: isize,
        src: *const Self,
        src_stride: isize,
    );

    unsafe fn call_mc(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut Self,
        dst_stride: isize,
        src: *const Self,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_mct(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut i16,
        src: *const Self,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_mc_scaled(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut Self,
        dst_stride: isize,
        src: *const Self,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        dx: i32,
        dy: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_mct_scaled(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut i16,
        src: *const Self,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        dx: i32,
        dy: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_warp8x8(
        dsp: *const Self::Dsp,
        dst: *mut Self,
        dst_stride: isize,
        src: *const Self,
        src_stride: isize,
        abcd: *const i16,
        mx: i32,
        my: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_warp8x8t(
        dsp: *const Self::Dsp,
        dst: *mut i16,
        dst_stride: isize,
        src: *const Self,
        src_stride: isize,
        abcd: *const i16,
        mx: i32,
        my: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_blend(
        dsp: *const Self::Dsp,
        dst: *mut Self,
        dst_stride: isize,
        tmp: *const Self,
        w: i32,
        h: i32,
        mask: *const u8,
    );

    unsafe fn call_blend_h(
        dsp: *const Self::Dsp,
        dst: *mut Self,
        dst_stride: isize,
        tmp: *const Self,
        w: i32,
        h: i32,
    );

    unsafe fn call_blend_v(
        dsp: *const Self::Dsp,
        dst: *mut Self,
        dst_stride: isize,
        tmp: *const Self,
        w: i32,
        h: i32,
    );

    unsafe fn call_avg(
        dsp: *const Self::Dsp,
        dst: *mut Self,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_w_avg(
        dsp: *const Self::Dsp,
        dst: *mut Self,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        weight: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_w_mask(
        dsp: *const Self::Dsp,
        chr_layout_idx: usize,
        dst: *mut Self,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        mask: *mut u8,
        sign: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_mask(
        dsp: *const Self::Dsp,
        dst: *mut Self,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        mask: *const u8,
        bitdepth_max: i32,
    );

    unsafe fn call_pal_pred(
        dsp: *const Self::Dsp,
        dst: *mut Self,
        dst_stride: isize,
        pal: *const Self,
        idx: *const u8,
        w: i32,
        h: i32,
    );

    unsafe fn call_intra_pred(
        dsp: *const Self::Dsp,
        mode: IntraPredMode,
        dst: *mut Self,
        dst_stride: isize,
        edge: *const Self,
        w: i32,
        h: i32,
        angle: i32,
        max_w: i32,
        max_h: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_cfl_ac(
        dsp: *const Self::Dsp,
        layout_idx: usize,
        ac: *mut i16,
        y: *const Self,
        stride: isize,
        w_pad: i32,
        h_pad: i32,
        cw: i32,
        ch: i32,
    );

    unsafe fn call_cfl_pred(
        dsp: *const Self::Dsp,
        mode: IntraPredMode,
        dst: *mut Self,
        dst_stride: isize,
        edge: *const Self,
        w: i32,
        h: i32,
        ac: *const i16,
        alpha: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_itxfm_add(
        dsp: *const Self::Dsp,
        tx: RectTxfmSize,
        txtp: TxfmType,
        dst: *mut Self,
        dst_stride: isize,
        cf: *mut Self::Coef,
        eob: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_resize(
        dsp: *const Self::Dsp,
        dst: *mut Self,
        dst_stride: isize,
        src: *const Self,
        src_stride: isize,
        dst_w: i32,
        h: i32,
        src_w: i32,
        dx: i32,
        mx: i32,
        bitdepth_max: i32,
    );

    unsafe fn call_loopfilter_sbrow_cols(
        f: *mut Dav1dFrameContext,
        p: *const *mut Self,
        mask: *mut Av1Filter,
        sby: i32,
        start_of_tile_row: i32,
    );

    unsafe fn call_loopfilter_sbrow_rows(
        f: *mut Dav1dFrameContext,
        p: *const *mut Self,
        mask: *mut Av1Filter,
        sby: i32,
    );

    unsafe fn call_copy_lpf(f: *mut Dav1dFrameContext, p: *const *mut Self, sby: i32);

    unsafe fn call_cdef_brow(
        tc: *mut Dav1dTaskContext,
        p: *const *mut Self,
        mask: *mut Av1Filter,
        row_start: i32,
        row_end: i32,
        damping_flag: i32,
        sby: i32,
    );

    unsafe fn call_lr_sbrow(f: *mut Dav1dFrameContext, p: *const *mut Self, sby: i32);
}

impl DspReconPixel for u8 {
    type Dsp = Dav1dDSPContext8;

    /// # Safety
    /// Upheld by [`DspReconPixel`] trait safety contract.
    #[inline(always)]
    unsafe fn dsp(tables: *const Dav1dDSPTables) -> *const Self::Dsp {
        // SAFETY: caller provides a valid `f.dsp` table pointer.
        unsafe { &raw const (*tables).b8 }
    }

    #[inline(always)]
    unsafe fn cf_mut(t: *mut Dav1dTaskContext) -> *mut [i16; 1024] {
        // SAFETY: 8-bit frames use the `cf_8bpc` union arm exclusively.
        unsafe { &raw mut (*t).c2rust_unnamed.cf_8bpc }
    }

    #[inline(always)]
    unsafe fn al_pal_mut(t: *mut Dav1dTaskContext) -> *mut [[[[u8; 8]; 3]; 32]; 2] {
        // SAFETY: 8-bit frames use the `al_pal_8bpc` union arm exclusively.
        unsafe { &raw mut (*t).c2rust_unnamed_0.al_pal_8bpc }
    }

    #[inline(always)]
    unsafe fn pal_mut(t: *mut Dav1dTaskContext) -> *mut [[u8; 8]; 3] {
        // SAFETY: 8-bit frames use the `pal_8bpc` scratch field exclusively.
        unsafe {
            &raw mut (*t)
                .scratch
                .c2rust_unnamed_0
                .c2rust_unnamed_1
                .c2rust_unnamed
                .pal_8bpc
        }
    }

    #[inline(always)]
    unsafe fn edge_mut(t: *mut Dav1dTaskContext) -> *mut [u8; 257] {
        // SAFETY: 8-bit frames use the `edge_8bpc` scratch field exclusively.
        unsafe {
            &raw mut (*t)
                .scratch
                .c2rust_unnamed_0
                .c2rust_unnamed_1
                .c2rust_unnamed
                .edge_8bpc
        }
    }

    #[inline(always)]
    unsafe fn interintra_mut(t: *mut Dav1dTaskContext) -> *mut [u8; 4096] {
        // SAFETY: 8-bit frames use the `interintra_8bpc` scratch field exclusively.
        unsafe {
            &raw mut (*t)
                .scratch
                .c2rust_unnamed_0
                .c2rust_unnamed_1
                .c2rust_unnamed
                .interintra_8bpc
        }
    }

    #[inline(always)]
    unsafe fn lap_mut(t: *mut Dav1dTaskContext) -> *mut [u8; 4096] {
        // SAFETY: 8-bit frames use the `lap_8bpc` scratch field exclusively.
        unsafe { &raw mut (*t).scratch.c2rust_unnamed.c2rust_unnamed.lap_8bpc }
    }

    #[inline(always)]
    unsafe fn emu_edge_mut(t: *mut Dav1dTaskContext) -> *mut [u8; 84160] {
        // SAFETY: 8-bit frames use the `emu_edge_8bpc` scratch field exclusively.
        unsafe { &raw mut (*t).scratch.c2rust_unnamed.c2rust_unnamed_0.emu_edge_8bpc }
    }

    #[inline(always)]
    unsafe fn call_emu_edge(
        dsp: *const Self::Dsp,
        bw: isize,
        bh: isize,
        iw: isize,
        ih: isize,
        x: isize,
        y: isize,
        dst: *mut u8,
        dst_stride: isize,
        src: *const u8,
        src_stride: isize,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc` and caller guarantees valid buffers.
        unsafe {
            (*dsp).mc.emu_edge.expect("non-null function pointer")(
                bw, bh, iw, ih, x, y, dst, dst_stride, src, src_stride,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_mc(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut u8,
        dst_stride: isize,
        src: *const u8,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.mc[filter_2d as usize].expect("non-null function pointer")(
                dst, dst_stride, src, src_stride, w, h, mx, my,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_mct(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut i16,
        src: *const u8,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.mct[filter_2d as usize].expect("non-null function pointer")(
                dst, src, src_stride, w, h, mx, my,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_mc_scaled(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut u8,
        dst_stride: isize,
        src: *const u8,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        dx: i32,
        dy: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.mc_scaled[filter_2d as usize].expect("non-null function pointer")(
                dst, dst_stride, src, src_stride, w, h, mx, my, dx, dy,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_mct_scaled(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut i16,
        src: *const u8,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        dx: i32,
        dy: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.mct_scaled[filter_2d as usize].expect("non-null function pointer")(
                dst, src, src_stride, w, h, mx, my, dx, dy,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_warp8x8(
        dsp: *const Self::Dsp,
        dst: *mut u8,
        dst_stride: isize,
        src: *const u8,
        src_stride: isize,
        abcd: *const i16,
        mx: i32,
        my: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.warp8x8.expect("non-null function pointer")(
                dst, dst_stride, src, src_stride, abcd, mx, my,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_warp8x8t(
        dsp: *const Self::Dsp,
        dst: *mut i16,
        dst_stride: isize,
        src: *const u8,
        src_stride: isize,
        abcd: *const i16,
        mx: i32,
        my: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.warp8x8t.expect("non-null function pointer")(
                dst, dst_stride, src, src_stride, abcd, mx, my,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_blend(
        dsp: *const Self::Dsp,
        dst: *mut u8,
        dst_stride: isize,
        tmp: *const u8,
        w: i32,
        h: i32,
        mask: *const u8,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.blend.expect("non-null function pointer")(dst, dst_stride, tmp, w, h, mask);
        }
    }

    #[inline(always)]
    unsafe fn call_blend_h(
        dsp: *const Self::Dsp,
        dst: *mut u8,
        dst_stride: isize,
        tmp: *const u8,
        w: i32,
        h: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.blend_h.expect("non-null function pointer")(dst, dst_stride, tmp, w, h);
        }
    }

    #[inline(always)]
    unsafe fn call_blend_v(
        dsp: *const Self::Dsp,
        dst: *mut u8,
        dst_stride: isize,
        tmp: *const u8,
        w: i32,
        h: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.blend_v.expect("non-null function pointer")(dst, dst_stride, tmp, w, h);
        }
    }

    #[inline(always)]
    unsafe fn call_avg(
        dsp: *const Self::Dsp,
        dst: *mut u8,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.avg.expect("non-null function pointer")(dst, dst_stride, tmp1, tmp2, w, h);
        }
    }

    #[inline(always)]
    unsafe fn call_w_avg(
        dsp: *const Self::Dsp,
        dst: *mut u8,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        weight: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.w_avg.expect("non-null function pointer")(
                dst, dst_stride, tmp1, tmp2, w, h, weight,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_w_mask(
        dsp: *const Self::Dsp,
        chr_layout_idx: usize,
        dst: *mut u8,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        mask: *mut u8,
        sign: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.w_mask[chr_layout_idx].expect("non-null function pointer")(
                dst, dst_stride, tmp1, tmp2, w, h, mask, sign,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_mask(
        dsp: *const Self::Dsp,
        dst: *mut u8,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        mask: *const u8,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.mask.expect("non-null function pointer")(
                dst, dst_stride, tmp1, tmp2, w, h, mask,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_pal_pred(
        dsp: *const Self::Dsp,
        dst: *mut u8,
        dst_stride: isize,
        pal: *const u8,
        idx: *const u8,
        w: i32,
        h: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_intra_pred_dsp_init_8bpc`.
        unsafe {
            (*dsp).ipred.pal_pred.expect("non-null function pointer")(
                dst, dst_stride, pal, idx, w, h,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_intra_pred(
        dsp: *const Self::Dsp,
        mode: IntraPredMode,
        dst: *mut u8,
        dst_stride: isize,
        edge: *const u8,
        w: i32,
        h: i32,
        angle: i32,
        max_w: i32,
        max_h: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_intra_pred_dsp_init_8bpc`.
        unsafe {
            (*dsp).ipred.intra_pred[mode as usize].expect("non-null function pointer")(
                dst, dst_stride, edge, w, h, angle, max_w, max_h,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_cfl_ac(
        dsp: *const Self::Dsp,
        layout_idx: usize,
        ac: *mut i16,
        y: *const u8,
        stride: isize,
        w_pad: i32,
        h_pad: i32,
        cw: i32,
        ch: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_intra_pred_dsp_init_8bpc`.
        unsafe {
            (*dsp).ipred.cfl_ac[layout_idx].expect("non-null function pointer")(
                ac, y, stride, w_pad, h_pad, cw, ch,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_cfl_pred(
        dsp: *const Self::Dsp,
        mode: IntraPredMode,
        dst: *mut u8,
        dst_stride: isize,
        edge: *const u8,
        w: i32,
        h: i32,
        ac: *const i16,
        alpha: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_intra_pred_dsp_init_8bpc`.
        unsafe {
            (*dsp).ipred.cfl_pred[mode as usize].expect("non-null function pointer")(
                dst, dst_stride, edge, w, h, ac, alpha,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_itxfm_add(
        dsp: *const Self::Dsp,
        tx: RectTxfmSize,
        txtp: TxfmType,
        dst: *mut u8,
        dst_stride: isize,
        cf: *mut i16,
        eob: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_itx_dsp_init_8bpc`.
        unsafe {
            (*dsp).itx.itxfm_add[tx as usize][txtp as usize].expect("non-null function pointer")(
                dst, dst_stride, cf, eob,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_resize(
        dsp: *const Self::Dsp,
        dst: *mut u8,
        dst_stride: isize,
        src: *const u8,
        src_stride: isize,
        dst_w: i32,
        h: i32,
        src_w: i32,
        dx: i32,
        mx: i32,
        _bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_8bpc`.
        unsafe {
            (*dsp).mc.resize.expect("non-null function pointer")(
                dst, dst_stride, src, src_stride, dst_w, h, src_w, dx, mx,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_loopfilter_sbrow_cols(
        f: *mut Dav1dFrameContext,
        p: *const *mut u8,
        mask: *mut Av1Filter,
        sby: i32,
        start_of_tile_row: i32,
    ) {
        // SAFETY: forwards validated sbrow pointers to the 8-bit loopfilter entry point.
        unsafe { dav1d_loopfilter_sbrow_cols_8bpc(f, p, mask, sby, start_of_tile_row) }
    }

    #[inline(always)]
    unsafe fn call_loopfilter_sbrow_rows(
        f: *mut Dav1dFrameContext,
        p: *const *mut u8,
        mask: *mut Av1Filter,
        sby: i32,
    ) {
        // SAFETY: forwards validated sbrow pointers to the 8-bit loopfilter entry point.
        unsafe { dav1d_loopfilter_sbrow_rows_8bpc(f, p, mask, sby) }
    }

    #[inline(always)]
    unsafe fn call_copy_lpf(f: *mut Dav1dFrameContext, p: *const *mut u8, sby: i32) {
        // SAFETY: forwards validated sbrow pointers to the 8-bit LPF copy entry point.
        unsafe { dav1d_copy_lpf_8bpc(f, p, sby) }
    }

    #[inline(always)]
    unsafe fn call_cdef_brow(
        tc: *mut Dav1dTaskContext,
        p: *const *mut u8,
        mask: *mut Av1Filter,
        row_start: i32,
        row_end: i32,
        damping_flag: i32,
        sby: i32,
    ) {
        // SAFETY: forwards validated sbrow pointers to the 8-bit CDEF entry point.
        unsafe { dav1d_cdef_brow_8bpc(tc, p, mask, row_start, row_end, damping_flag, sby) }
    }

    #[inline(always)]
    unsafe fn call_lr_sbrow(f: *mut Dav1dFrameContext, p: *const *mut u8, sby: i32) {
        // SAFETY: forwards validated sbrow pointers to the 8-bit loop restoration entry point.
        unsafe { dav1d_lr_sbrow_8bpc(f, p, sby) }
    }
}

impl DspReconPixel for u16 {
    type Dsp = Dav1dDSPContext16;

    #[inline(always)]
    unsafe fn dsp(tables: *const Dav1dDSPTables) -> *const Self::Dsp {
        // SAFETY: caller provides a valid `f.dsp` table pointer.
        unsafe { &raw const (*tables).b16 }
    }

    #[inline(always)]
    unsafe fn cf_mut(t: *mut Dav1dTaskContext) -> *mut [i32; 1024] {
        // SAFETY: 10/12-bit frames use the `cf_16bpc` union arm exclusively.
        unsafe { &raw mut (*t).c2rust_unnamed.cf_16bpc }
    }

    #[inline(always)]
    unsafe fn al_pal_mut(t: *mut Dav1dTaskContext) -> *mut [[[[u16; 8]; 3]; 32]; 2] {
        // SAFETY: 10/12-bit frames use the `al_pal_16bpc` union arm exclusively.
        unsafe { &raw mut (*t).c2rust_unnamed_0.al_pal_16bpc }
    }

    #[inline(always)]
    unsafe fn pal_mut(t: *mut Dav1dTaskContext) -> *mut [[u16; 8]; 3] {
        // SAFETY: 10/12-bit frames use the `pal_16bpc` scratch field exclusively.
        unsafe {
            &raw mut (*t)
                .scratch
                .c2rust_unnamed_0
                .c2rust_unnamed_1
                .c2rust_unnamed_0
                .pal_16bpc
        }
    }

    #[inline(always)]
    unsafe fn edge_mut(t: *mut Dav1dTaskContext) -> *mut [u16; 257] {
        // SAFETY: 10/12-bit frames use the `edge_16bpc` scratch field exclusively.
        unsafe {
            &raw mut (*t)
                .scratch
                .c2rust_unnamed_0
                .c2rust_unnamed_1
                .c2rust_unnamed_0
                .edge_16bpc
        }
    }

    #[inline(always)]
    unsafe fn interintra_mut(t: *mut Dav1dTaskContext) -> *mut [u16; 4096] {
        // SAFETY: 10/12-bit frames use the `interintra_16bpc` scratch field exclusively.
        unsafe {
            &raw mut (*t)
                .scratch
                .c2rust_unnamed_0
                .c2rust_unnamed_1
                .c2rust_unnamed_0
                .interintra_16bpc
        }
    }

    #[inline(always)]
    unsafe fn lap_mut(t: *mut Dav1dTaskContext) -> *mut [u16; 4096] {
        // SAFETY: 10/12-bit frames use the `lap_16bpc` scratch field exclusively.
        unsafe { &raw mut (*t).scratch.c2rust_unnamed.c2rust_unnamed.lap_16bpc }
    }

    #[inline(always)]
    unsafe fn emu_edge_mut(t: *mut Dav1dTaskContext) -> *mut [u16; 84160] {
        // SAFETY: 10/12-bit frames use the `emu_edge_16bpc` scratch field exclusively.
        unsafe { &raw mut (*t).scratch.c2rust_unnamed.c2rust_unnamed_0.emu_edge_16bpc }
    }

    #[inline(always)]
    unsafe fn call_emu_edge(
        dsp: *const Self::Dsp,
        bw: isize,
        bh: isize,
        iw: isize,
        ih: isize,
        x: isize,
        y: isize,
        dst: *mut u16,
        dst_stride: isize,
        src: *const u16,
        src_stride: isize,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.emu_edge.expect("non-null function pointer")(
                bw, bh, iw, ih, x, y, dst, dst_stride, src, src_stride,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_mc(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut u16,
        dst_stride: isize,
        src: *const u16,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.mc[filter_2d as usize].expect("non-null function pointer")(
                dst,
                dst_stride,
                src,
                src_stride,
                w,
                h,
                mx,
                my,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_mct(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut i16,
        src: *const u16,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.mct[filter_2d as usize].expect("non-null function pointer")(
                dst,
                src,
                src_stride,
                w,
                h,
                mx,
                my,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_mc_scaled(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut u16,
        dst_stride: isize,
        src: *const u16,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        dx: i32,
        dy: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.mc_scaled[filter_2d as usize].expect("non-null function pointer")(
                dst,
                dst_stride,
                src,
                src_stride,
                w,
                h,
                mx,
                my,
                dx,
                dy,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_mct_scaled(
        dsp: *const Self::Dsp,
        filter_2d: Filter2d,
        dst: *mut i16,
        src: *const u16,
        src_stride: isize,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        dx: i32,
        dy: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.mct_scaled[filter_2d as usize].expect("non-null function pointer")(
                dst,
                src,
                src_stride,
                w,
                h,
                mx,
                my,
                dx,
                dy,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_warp8x8(
        dsp: *const Self::Dsp,
        dst: *mut u16,
        dst_stride: isize,
        src: *const u16,
        src_stride: isize,
        abcd: *const i16,
        mx: i32,
        my: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.warp8x8.expect("non-null function pointer")(
                dst,
                dst_stride,
                src,
                src_stride,
                abcd,
                mx,
                my,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_warp8x8t(
        dsp: *const Self::Dsp,
        dst: *mut i16,
        dst_stride: isize,
        src: *const u16,
        src_stride: isize,
        abcd: *const i16,
        mx: i32,
        my: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.warp8x8t.expect("non-null function pointer")(
                dst,
                dst_stride,
                src,
                src_stride,
                abcd,
                mx,
                my,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_blend(
        dsp: *const Self::Dsp,
        dst: *mut u16,
        dst_stride: isize,
        tmp: *const u16,
        w: i32,
        h: i32,
        mask: *const u8,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.blend.expect("non-null function pointer")(dst, dst_stride, tmp, w, h, mask);
        }
    }

    #[inline(always)]
    unsafe fn call_blend_h(
        dsp: *const Self::Dsp,
        dst: *mut u16,
        dst_stride: isize,
        tmp: *const u16,
        w: i32,
        h: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.blend_h.expect("non-null function pointer")(dst, dst_stride, tmp, w, h);
        }
    }

    #[inline(always)]
    unsafe fn call_blend_v(
        dsp: *const Self::Dsp,
        dst: *mut u16,
        dst_stride: isize,
        tmp: *const u16,
        w: i32,
        h: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.blend_v.expect("non-null function pointer")(dst, dst_stride, tmp, w, h);
        }
    }

    #[inline(always)]
    unsafe fn call_avg(
        dsp: *const Self::Dsp,
        dst: *mut u16,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.avg.expect("non-null function pointer")(
                dst,
                dst_stride,
                tmp1,
                tmp2,
                w,
                h,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_w_avg(
        dsp: *const Self::Dsp,
        dst: *mut u16,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        weight: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.w_avg.expect("non-null function pointer")(
                dst,
                dst_stride,
                tmp1,
                tmp2,
                w,
                h,
                weight,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_w_mask(
        dsp: *const Self::Dsp,
        chr_layout_idx: usize,
        dst: *mut u16,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        mask: *mut u8,
        sign: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.w_mask[chr_layout_idx].expect("non-null function pointer")(
                dst,
                dst_stride,
                tmp1,
                tmp2,
                w,
                h,
                mask,
                sign,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_mask(
        dsp: *const Self::Dsp,
        dst: *mut u16,
        dst_stride: isize,
        tmp1: *const i16,
        tmp2: *const i16,
        w: i32,
        h: i32,
        mask: *const u8,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.mask.expect("non-null function pointer")(
                dst,
                dst_stride,
                tmp1,
                tmp2,
                w,
                h,
                mask,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_pal_pred(
        dsp: *const Self::Dsp,
        dst: *mut u16,
        dst_stride: isize,
        pal: *const u16,
        idx: *const u8,
        w: i32,
        h: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_intra_pred_dsp_init_16bpc`.
        unsafe {
            (*dsp).ipred.pal_pred.expect("non-null function pointer")(
                dst, dst_stride, pal, idx, w, h,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_intra_pred(
        dsp: *const Self::Dsp,
        mode: IntraPredMode,
        dst: *mut u16,
        dst_stride: isize,
        edge: *const u16,
        w: i32,
        h: i32,
        angle: i32,
        max_w: i32,
        max_h: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_intra_pred_dsp_init_16bpc`.
        unsafe {
            (*dsp).ipred.intra_pred[mode as usize].expect("non-null function pointer")(
                dst,
                dst_stride,
                edge,
                w,
                h,
                angle,
                max_w,
                max_h,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_cfl_ac(
        dsp: *const Self::Dsp,
        layout_idx: usize,
        ac: *mut i16,
        y: *const u16,
        stride: isize,
        w_pad: i32,
        h_pad: i32,
        cw: i32,
        ch: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_intra_pred_dsp_init_16bpc`.
        unsafe {
            (*dsp).ipred.cfl_ac[layout_idx].expect("non-null function pointer")(
                ac, y, stride, w_pad, h_pad, cw, ch,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_cfl_pred(
        dsp: *const Self::Dsp,
        mode: IntraPredMode,
        dst: *mut u16,
        dst_stride: isize,
        edge: *const u16,
        w: i32,
        h: i32,
        ac: *const i16,
        alpha: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_intra_pred_dsp_init_16bpc`.
        unsafe {
            (*dsp).ipred.cfl_pred[mode as usize].expect("non-null function pointer")(
                dst,
                dst_stride,
                edge,
                w,
                h,
                ac,
                alpha,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_itxfm_add(
        dsp: *const Self::Dsp,
        tx: RectTxfmSize,
        txtp: TxfmType,
        dst: *mut u16,
        dst_stride: isize,
        cf: *mut i32,
        eob: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_itx_dsp_init_16bpc`.
        unsafe {
            (*dsp).itx.itxfm_add[tx as usize][txtp as usize].expect("non-null function pointer")(
                dst,
                dst_stride,
                cf,
                eob,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_resize(
        dsp: *const Self::Dsp,
        dst: *mut u16,
        dst_stride: isize,
        src: *const u16,
        src_stride: isize,
        dst_w: i32,
        h: i32,
        src_w: i32,
        dx: i32,
        mx: i32,
        bitdepth_max: i32,
    ) {
        // SAFETY: DSP entry is initialized by `dav1d_mc_dsp_init_16bpc`.
        unsafe {
            (*dsp).mc.resize.expect("non-null function pointer")(
                dst,
                dst_stride,
                src,
                src_stride,
                dst_w,
                h,
                src_w,
                dx,
                mx,
                bitdepth_max,
            );
        }
    }

    #[inline(always)]
    unsafe fn call_loopfilter_sbrow_cols(
        f: *mut Dav1dFrameContext,
        p: *const *mut u16,
        mask: *mut Av1Filter,
        sby: i32,
        start_of_tile_row: i32,
    ) {
        // SAFETY: forwards validated sbrow pointers to the 16-bit loopfilter entry point.
        unsafe { dav1d_loopfilter_sbrow_cols_16bpc(f, p, mask, sby, start_of_tile_row) }
    }

    #[inline(always)]
    unsafe fn call_loopfilter_sbrow_rows(
        f: *mut Dav1dFrameContext,
        p: *const *mut u16,
        mask: *mut Av1Filter,
        sby: i32,
    ) {
        // SAFETY: forwards validated sbrow pointers to the 16-bit loopfilter entry point.
        unsafe { dav1d_loopfilter_sbrow_rows_16bpc(f, p, mask, sby) }
    }

    #[inline(always)]
    unsafe fn call_copy_lpf(f: *mut Dav1dFrameContext, p: *const *mut u16, sby: i32) {
        // SAFETY: forwards validated sbrow pointers to the 16-bit LPF copy entry point.
        unsafe { dav1d_copy_lpf_16bpc(f, p, sby) }
    }

    #[inline(always)]
    unsafe fn call_cdef_brow(
        tc: *mut Dav1dTaskContext,
        p: *const *mut u16,
        mask: *mut Av1Filter,
        row_start: i32,
        row_end: i32,
        damping_flag: i32,
        sby: i32,
    ) {
        // SAFETY: forwards validated sbrow pointers to the 16-bit CDEF entry point.
        unsafe { dav1d_cdef_brow_16bpc(tc, p, mask, row_start, row_end, damping_flag, sby) }
    }

    #[inline(always)]
    unsafe fn call_lr_sbrow(f: *mut Dav1dFrameContext, p: *const *mut u16, sby: i32) {
        // SAFETY: forwards validated sbrow pointers to the 16-bit loop restoration entry point.
        unsafe { dav1d_lr_sbrow_16bpc(f, p, sby) }
    }
}

/// Thin raw-pointer backend implementing [`ReconBackend`] for a single active
/// tile worker (`t`, `ts`, `f`).
struct RawReconBackend<P: DspReconPixel> {
    t: *mut Dav1dTaskContext,
    ts: *mut Dav1dTileState,
    f: *const Dav1dFrameContext,
    dsp: *const P::Dsp,
    cur_data: [*mut P; 3],
    byte_stride: [isize; 2],
    px_stride: [isize; 2],
    layout: Dav1dPixelLayout,
    ss_ver: i32,
    ss_hor: i32,
    bpc: i32,
    bitdepth_max: i32,
    sb_step: i32,
    sb_shift: i32,
    sb128w: i32,
    col_start: i32,
    col_end: i32,
    row_start: i32,
    row_end: i32,
    ipred_edge: [*const P; 3],
    a: *mut BlockContext,
}

impl<P: DspReconPixel> RawReconBackend<P> {
    /// Projects tile-local and frame-immutable fields out of `t` without forming
    /// whole-struct borrows of `Dav1dFrameContext` or `Dav1dTileState`.
    ///
    /// # Safety
    /// `t` must point to the calling worker's active `Dav1dTaskContext` with valid
    /// `t.f`, `t.ts`, `f.frame_hdr`, `f.seq_hdr`, `f.dsp`, and `f.c` pointers.
    #[inline]
    unsafe fn new(t: *mut Dav1dTaskContext) -> Self {
        // SAFETY: projects only tile-local and frame-immutable scalar/pointer
        // fields via `&raw const`, avoiding any whole-struct borrow of
        // `Dav1dFrameContext` or `Dav1dTileState`.
        unsafe {
            let f = *(&raw const (*t).f);
            let ts = *(&raw mut (*t).ts);
            let dsp_tables = *(&raw const (*f).dsp);
            let dsp = P::dsp(dsp_tables);
            let layout = *(&raw const (*f).cur.p.layout);
            let ss_ver = i32::from(layout == DAV1D_PIXEL_LAYOUT_I420);
            let ss_hor = i32::from(layout != DAV1D_PIXEL_LAYOUT_I444);
            let s0 = *(&raw const (*f).cur.stride[0]);
            let s1 = *(&raw const (*f).cur.stride[1]);
            let cur_data = [
                (*(&raw const (*f).cur.data[0])).cast::<P>(),
                (*(&raw const (*f).cur.data[1])).cast::<P>(),
                (*(&raw const (*f).cur.data[2])).cast::<P>(),
            ];
            let ipred_edge = [
                (*(&raw const (*f).ipred_edge[0])).cast::<P>().cast_const(),
                (*(&raw const (*f).ipred_edge[1])).cast::<P>().cast_const(),
                (*(&raw const (*f).ipred_edge[2])).cast::<P>().cast_const(),
            ];
            Self {
                t,
                ts,
                f,
                dsp,
                cur_data,
                byte_stride: [s0, s1],
                px_stride: [P::px_stride(s0), P::px_stride(s1)],
                layout,
                ss_ver,
                ss_hor,
                bpc: *(&raw const (*f).cur.p.bpc),
                bitdepth_max: *(&raw const (*f).bitdepth_max),
                sb_step: *(&raw const (*f).sb_step),
                sb_shift: *(&raw const (*f).sb_shift),
                sb128w: *(&raw const (*f).sb128w),
                col_start: *(&raw const (*ts).tiling.col_start),
                col_end: *(&raw const (*ts).tiling.col_end),
                row_start: *(&raw const (*ts).tiling.row_start),
                row_end: *(&raw const (*ts).tiling.row_end),
                ipred_edge,
                a: *(&raw const (*t).a),
            }
        }
    }

    /// Computes the pixel pointer at `(row_px, col_px)` in `f.cur.data[plane]`.
    ///
    /// # Safety
    /// `plane < 3` must be active for this frame and `(row_px, col_px)` must lie
    /// inside this tile's slice of `self.cur_data[plane]`.
    #[inline(always)]
    unsafe fn cur_ptr(&self, plane: usize, row_px: isize, col_px: isize) -> *mut P {
        let stride = self.px_stride[usize::from(plane != 0)];
        // SAFETY: `(row_px, col_px)` lies within this tile's slice of `f.cur.data[plane]`.
        unsafe { self.cur_data[plane].offset(row_px * stride + col_px) }
    }

    #[inline(always)]
    unsafe fn ref_plane(&self, ref_id: RefPicId, plane: usize) -> (*const P, isize) {
        // SAFETY: projects only `data[plane]` and `stride[plane != 0]` from
        // the immutable reference picture.
        unsafe {
            let pic = match ref_id {
                RefPicId::SrCur => &raw const (*self.f).sr_cur.p,
                RefPicId::Ref(idx) => &raw const (*self.f).refp[idx].p,
            };
            let ptr = (*(&raw const (*pic).data[plane])).cast::<P>();
            let stride = *(&raw const (*pic).stride[usize::from(plane != 0)]);
            (ptr, stride)
        }
    }

    #[inline(always)]
    unsafe fn resolve_mc_ref(&self, ref_src: McRef) -> (*const P, isize) {
        match ref_src {
            McRef::Direct {
                ref_id,
                plane,
                row_px,
                col_px,
            } => {
                // SAFETY: caller verified the block and filter taps lie inside the reference plane.
                unsafe {
                    let (base, byte_stride) = self.ref_plane(ref_id, plane);
                    let px_stride = P::px_stride(byte_stride);
                    (base.offset(row_px * px_stride + col_px), byte_stride)
                }
            }
            McRef::EmuEdge { stride_px, off_px } => {
                // SAFETY: `emu_edge` was just filled with sample stride `stride_px`.
                unsafe {
                    let base = P::emu_edge_mut(self.t).cast::<P>();
                    (base.offset(off_px), P::byte_stride(stride_px))
                }
            }
        }
    }
}

/// Raw-pointer picture plane adapter implementing safe [`NeighborSource`]
/// for [`crate::intra_neighbors::prepare`].
struct RawNeighborPlane<P> {
    dst: *const P,
    stride: isize,
    top_row: *const P,
}

impl<P: NeighborPixel> NeighborSource<P> for RawNeighborPlane<P> {
    #[inline(always)]
    fn top_row(&self, col_offset: usize, len: usize) -> &[P] {
        // SAFETY: `prepare` only calls `top_row` when `block.have_top` is true, and the
        // caller guarantees `top_row[col_offset..col_offset + len]` lies inside the live
        // picture plane or prefilter top-edge row.
        unsafe { core::slice::from_raw_parts(self.top_row.add(col_offset), len) }
    }

    #[inline(always)]
    fn top_left_sample(&self) -> P {
        // SAFETY: `prepare` only calls `top_left_sample` when both `have_top` and `have_left`
        // are true, so `top_row[-1]` lies inside the live picture plane or prefilter row.
        unsafe { *self.top_row.offset(-1) }
    }

    #[inline(always)]
    fn left_sample(&self, row: usize) -> P {
        // SAFETY: `prepare` only calls `left_sample` when `block.have_left` is true, and `row`
        // stays within the available tile rows, so `dst[row * stride - 1]` is readable.
        unsafe { *self.dst.offset(row as isize * self.stride - 1) }
    }
}

/// Computes the pointer to the row immediately above a block when `have_top` is true
/// (either the superblock prefilter top-edge buffer or `dst.offset(-px_stride)`), or null.
///
/// # Safety
/// When `have_top` is true, either `prefilter_row_offset` returns `Some(off)` and
/// `ipred_edge` holds at least `off + (xpos * 4)` readable samples, or `dst.offset(-px_stride)`
/// lies inside the plane.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn neighbor_top_row<P>(
    dst: *const P,
    px_stride: isize,
    ipred_edge: *const P,
    xpos: i32,
    by: i32,
    subsampling: i32,
    sb_step: i32,
    sb_shift: i32,
    sb128w: i32,
    have_top: bool,
) -> *const P {
    if !have_top {
        return core::ptr::null();
    }
    if let Some(off) = prefilter_row_offset(by, subsampling, sb_step, sb_shift, sb128w) {
        // SAFETY: `off` indexes the prefilter row above `by`, and `xpos * 4` is the block's column.
        unsafe { ipred_edge.add(off).offset(xpos as isize * 4) }
    } else {
        // SAFETY: `have_top` is true, so the row above `dst` lies inside the tile.
        unsafe { dst.offset(-px_stride) }
    }
}

impl<P: DspReconPixel> ReconBackend<P> for RawReconBackend<P> {
    #[inline(always)]
    fn ref_pic_meta(&self, ref_id: RefPicId) -> RefPicMeta {
        // SAFETY: reads only immutable picture dimensions and `data[0]` pointer.
        unsafe {
            let pic = match ref_id {
                RefPicId::SrCur => &raw const (*self.f).sr_cur.p,
                RefPicId::Ref(idx) => &raw const (*self.f).refp[idx].p,
            };
            let w = *(&raw const (*pic).p.w);
            let h = *(&raw const (*pic).p.h);
            let ref_data0 = *(&raw const (*pic).data[0]);
            let cur_data0 = *(&raw const (*self.f).cur.data[0]);
            RefPicMeta {
                w,
                h,
                is_cur_data: ref_data0 == cur_data0,
            }
        }
    }

    #[inline(always)]
    fn svc(&self, ref_idx: usize) -> [ScalableMotionParams; 2] {
        // SAFETY: `f.svc` is initialized once per frame and `ref_idx < 7`.
        unsafe { *(&raw const (*self.f).svc[ref_idx]) }
    }

    #[inline(always)]
    fn jnt_weight(&self, ref0: usize, ref1: usize) -> i32 {
        // SAFETY: `f.jnt_weights` is initialized once per frame and `ref0, ref1 < 7`.
        unsafe { i32::from(*(&raw const (*self.f).jnt_weights[ref0][ref1])) }
    }

    #[inline(always)]
    fn refmvs_block(&self, row_slot: usize, col: i32) -> refmvs_block {
        // SAFETY: `t.rt.r[row_slot]` points into the tile's refmvs row buffer,
        // and the queried top/left neighbor was written earlier by this tile.
        unsafe {
            let row_ptr = *(&raw const (*self.t).rt.r[row_slot]);
            core::ptr::read(row_ptr.offset(col as isize))
        }
    }

    #[inline(always)]
    fn a_filter(&self, dir: usize, idx: usize) -> u8 {
        // SAFETY: only this tile's column range inside `self.a` is exclusive to
        // the current tile worker (two SB64 tiles on an odd 64-px superblock
        // share one 128-px `BlockContext`); projecting the single byte at `idx`
        // (`dir < 2`, `idx < 32`) never touches a neighboring tile's columns.
        unsafe { *(&raw const (*self.a).filter[dir][idx]) }
    }

    #[inline(always)]
    fn l_filter(&self, dir: usize, idx: usize) -> u8 {
        // SAFETY: `t.l` is exclusively owned by this task context; `dir < 2`, `idx < 32`.
        unsafe { *(&raw const (*self.t).l.filter[dir][idx]) }
    }

    #[inline(always)]
    fn a_intra_mode(&self, idx: usize) -> (u8, u8) {
        // SAFETY: only this tile's column range inside `self.a` is exclusive to
        // the current tile worker; projecting the single bytes at `idx < 32`
        // never touches a neighboring tile's columns.
        unsafe {
            (
                *(&raw const (*self.a).intra[idx]),
                *(&raw const (*self.a).mode[idx]),
            )
        }
    }

    #[inline(always)]
    fn l_intra_mode(&self, idx: usize) -> (u8, u8) {
        // SAFETY: `t.l` is exclusively owned by this task context; `idx < 32`.
        unsafe {
            (
                *(&raw const (*self.t).l.intra[idx]),
                *(&raw const (*self.t).l.mode[idx]),
            )
        }
    }

    #[inline(always)]
    fn a_uvmode(&self, idx: usize) -> u8 {
        // SAFETY: only this tile's column range inside `self.a` is exclusive to
        // the current tile worker; projecting the single byte at `idx < 32`
        // never touches a neighboring tile's columns.
        unsafe { *(&raw const (*self.a).uvmode[idx]) }
    }

    #[inline(always)]
    fn l_uvmode(&self, idx: usize) -> u8 {
        // SAFETY: `t.l` is exclusively owned by this task context; `idx < 32`.
        unsafe { *(&raw const (*self.t).l.uvmode[idx]) }
    }

    #[inline(always)]
    fn local_warpmv(&self) -> WarpParams {
        // SAFETY: called only when `motion_mode == MM_WARP`, so `t.warpmv` is initialized.
        unsafe {
            let w = &raw const (*self.t).warpmv;
            WarpParams {
                type_0: *(&raw const (*w).type_0),
                matrix: *(&raw const (*w).matrix),
                abcd: *(&raw const (*w).u.abcd),
            }
        }
    }

    #[inline(always)]
    fn global_warpmv(&self, ref_idx: usize) -> WarpParams {
        // SAFETY: `frame_hdr.gmv` is immutable for the frame and `ref_idx < 7`.
        unsafe {
            let hdr = *(&raw const (*self.f).frame_hdr);
            let w = &raw const (*hdr).gmv[ref_idx];
            WarpParams {
                type_0: *(&raw const (*w).type_0),
                matrix: *(&raw const (*w).matrix),
                abcd: *(&raw const (*w).u.abcd),
            }
        }
    }

    #[inline(always)]
    fn tl_4x4_filter(&self) -> Filter2d {
        // SAFETY: `t.tl_4x4_filter` is exclusively owned by this task context.
        unsafe { *(&raw const (*self.t).tl_4x4_filter) }
    }

    #[inline(always)]
    fn set_tl_4x4_filter(&mut self, filter: Filter2d) {
        // SAFETY: `t.tl_4x4_filter` is exclusively owned by this task context.
        unsafe {
            *(&raw mut (*self.t).tl_4x4_filter) = filter;
        }
    }

    #[inline(always)]
    fn emu_edge(
        &mut self,
        bw: isize,
        bh: isize,
        iw: isize,
        ih: isize,
        x: isize,
        y: isize,
        emu_stride_px: isize,
        ref_id: RefPicId,
        plane: usize,
    ) {
        // SAFETY: writes into `t.scratch.emu_edge` from the validated reference plane.
        unsafe {
            let dst = P::emu_edge_mut(self.t).cast::<P>();
            let (src, src_stride) = self.ref_plane(ref_id, plane);
            P::call_emu_edge(
                self.dsp,
                bw,
                bh,
                iw,
                ih,
                x,
                y,
                dst,
                P::byte_stride(emu_stride_px),
                src,
                src_stride,
            );
        }
    }

    #[inline(always)]
    fn mc(
        &mut self,
        dst: McDst,
        ref_src: McRef,
        filter_2d: Filter2d,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
    ) {
        // SAFETY: source and destination buffers are validated for `(w, h)` and bit depth.
        unsafe {
            let (src, src_stride) = self.resolve_mc_ref(ref_src);
            match dst {
                McDst::Frame {
                    plane,
                    row_px,
                    col_px,
                } => {
                    let dst_ptr = self.cur_ptr(plane, row_px, col_px);
                    let dst_stride = self.byte_stride[usize::from(plane != 0)];
                    P::call_mc(
                        self.dsp,
                        filter_2d,
                        dst_ptr,
                        dst_stride,
                        src,
                        src_stride,
                        w,
                        h,
                        mx,
                        my,
                        self.bitdepth_max,
                    );
                }
                McDst::Lap { row_w_px } => {
                    let dst_ptr = P::lap_mut(self.t).cast::<P>();
                    let dst_stride = P::byte_stride(row_w_px as isize);
                    P::call_mc(
                        self.dsp,
                        filter_2d,
                        dst_ptr,
                        dst_stride,
                        src,
                        src_stride,
                        w,
                        h,
                        mx,
                        my,
                        self.bitdepth_max,
                    );
                }
                McDst::CompInter { idx, .. } => {
                    let dst_ptr = (&raw mut (*self.t)
                        .scratch
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .compinter[idx])
                        .cast::<i16>();
                    P::call_mct(
                        self.dsp,
                        filter_2d,
                        dst_ptr,
                        src,
                        src_stride,
                        w,
                        h,
                        mx,
                        my,
                        self.bitdepth_max,
                    );
                }
            }
        }
    }

    #[inline(always)]
    fn mc_scaled(
        &mut self,
        dst: McDst,
        ref_src: McRef,
        filter_2d: Filter2d,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
        dx: i32,
        dy: i32,
    ) {
        // SAFETY: source and destination buffers are validated for `(w, h)` and bit depth.
        unsafe {
            let (src, src_stride) = self.resolve_mc_ref(ref_src);
            match dst {
                McDst::Frame {
                    plane,
                    row_px,
                    col_px,
                } => {
                    let dst_ptr = self.cur_ptr(plane, row_px, col_px);
                    let dst_stride = self.byte_stride[usize::from(plane != 0)];
                    P::call_mc_scaled(
                        self.dsp,
                        filter_2d,
                        dst_ptr,
                        dst_stride,
                        src,
                        src_stride,
                        w,
                        h,
                        mx,
                        my,
                        dx,
                        dy,
                        self.bitdepth_max,
                    );
                }
                McDst::Lap { row_w_px } => {
                    let dst_ptr = P::lap_mut(self.t).cast::<P>();
                    let dst_stride = P::byte_stride(row_w_px as isize);
                    P::call_mc_scaled(
                        self.dsp,
                        filter_2d,
                        dst_ptr,
                        dst_stride,
                        src,
                        src_stride,
                        w,
                        h,
                        mx,
                        my,
                        dx,
                        dy,
                        self.bitdepth_max,
                    );
                }
                McDst::CompInter { idx, .. } => {
                    let dst_ptr = (&raw mut (*self.t)
                        .scratch
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .compinter[idx])
                        .cast::<i16>();
                    P::call_mct_scaled(
                        self.dsp,
                        filter_2d,
                        dst_ptr,
                        src,
                        src_stride,
                        w,
                        h,
                        mx,
                        my,
                        dx,
                        dy,
                        self.bitdepth_max,
                    );
                }
            }
        }
    }

    #[inline(always)]
    fn warp8x8(
        &mut self,
        dst: McDst,
        y_px: isize,
        x_px: isize,
        ref_src: McRef,
        abcd: &[i16; 4],
        mx: i32,
        my: i32,
    ) {
        // SAFETY: 8x8 tile lies within the destination block and reference/emu buffer.
        unsafe {
            let (src, src_stride) = self.resolve_mc_ref(ref_src);
            match dst {
                McDst::Frame {
                    plane,
                    row_px,
                    col_px,
                } => {
                    let dst_ptr = self.cur_ptr(plane, row_px + y_px, col_px + x_px);
                    let dst_stride = self.byte_stride[usize::from(plane != 0)];
                    P::call_warp8x8(
                        self.dsp,
                        dst_ptr,
                        dst_stride,
                        src,
                        src_stride,
                        abcd.as_ptr(),
                        mx,
                        my,
                        self.bitdepth_max,
                    );
                }
                McDst::CompInter { idx, stride_i16 } => {
                    let base = (&raw mut (*self.t)
                        .scratch
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .compinter[idx])
                        .cast::<i16>();
                    let dst_ptr = base.offset(y_px * stride_i16 + x_px);
                    P::call_warp8x8t(
                        self.dsp,
                        dst_ptr,
                        stride_i16,
                        src,
                        src_stride,
                        abcd.as_ptr(),
                        mx,
                        my,
                        self.bitdepth_max,
                    );
                }
                McDst::Lap { .. } => unreachable!("warp_affine never targets OBMC lap buffer"),
            }
        }
    }

    #[inline(always)]
    fn blend(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32, mask: &[u8]) {
        // SAFETY: `interintra` holds `(w * h)` predicted samples and `mask` has at least `w * h` bytes.
        unsafe {
            let dst = self.cur_ptr(plane, row_px, col_px);
            let stride = self.byte_stride[usize::from(plane != 0)];
            let tmp = P::interintra_mut(self.t).cast::<P>();
            P::call_blend(self.dsp, dst, stride, tmp, w, h, mask.as_ptr());
        }
    }

    #[inline(always)]
    fn blend_h(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32) {
        // SAFETY: `lap` was filled by `mc` for the top OBMC overlap strip.
        unsafe {
            let dst = self.cur_ptr(plane, row_px, col_px);
            let stride = self.byte_stride[usize::from(plane != 0)];
            let tmp = P::lap_mut(self.t).cast::<P>();
            P::call_blend_h(self.dsp, dst, stride, tmp, w, h);
        }
    }

    #[inline(always)]
    fn blend_v(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32) {
        // SAFETY: `lap` was filled by `mc` for the left OBMC overlap strip.
        unsafe {
            let dst = self.cur_ptr(plane, row_px, col_px);
            let stride = self.byte_stride[usize::from(plane != 0)];
            let tmp = P::lap_mut(self.t).cast::<P>();
            P::call_blend_v(self.dsp, dst, stride, tmp, w, h);
        }
    }

    #[inline(always)]
    fn avg(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32) {
        // SAFETY: both `compinter[0]` and `compinter[1]` were filled for `(w, h)`.
        unsafe {
            let dst = self.cur_ptr(plane, row_px, col_px);
            let stride = self.byte_stride[usize::from(plane != 0)];
            let comp = &raw const (*self.t)
                .scratch
                .c2rust_unnamed
                .c2rust_unnamed
                .c2rust_unnamed
                .compinter;
            let tmp0 = (&raw const (*comp)[0]).cast::<i16>();
            let tmp1 = (&raw const (*comp)[1]).cast::<i16>();
            P::call_avg(self.dsp, dst, stride, tmp0, tmp1, w, h, self.bitdepth_max);
        }
    }

    #[inline(always)]
    fn w_avg(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32, weight: i32) {
        // SAFETY: both `compinter[0]` and `compinter[1]` were filled for `(w, h)`.
        unsafe {
            let dst = self.cur_ptr(plane, row_px, col_px);
            let stride = self.byte_stride[usize::from(plane != 0)];
            let comp = &raw const (*self.t)
                .scratch
                .c2rust_unnamed
                .c2rust_unnamed
                .c2rust_unnamed
                .compinter;
            let tmp0 = (&raw const (*comp)[0]).cast::<i16>();
            let tmp1 = (&raw const (*comp)[1]).cast::<i16>();
            P::call_w_avg(
                self.dsp,
                dst,
                stride,
                tmp0,
                tmp1,
                w,
                h,
                weight,
                self.bitdepth_max,
            );
        }
    }

    #[inline(always)]
    fn w_mask(
        &mut self,
        chr_layout_idx: usize,
        row_px: isize,
        col_px: isize,
        w: i32,
        h: i32,
        mask_sign: u8,
    ) {
        // SAFETY: `compinter[0..2]` are filled and `seg_mask` has capacity `16384`.
        unsafe {
            let dst = self.cur_ptr(0, row_px, col_px);
            let stride = self.byte_stride[0];
            let c = &raw mut (*self.t)
                .scratch
                .c2rust_unnamed
                .c2rust_unnamed
                .c2rust_unnamed;
            let idx0 = usize::from(mask_sign);
            let idx1 = usize::from(mask_sign == 0);
            let tmp0 = (&raw const (*c).compinter[idx0]).cast::<i16>();
            let tmp1 = (&raw const (*c).compinter[idx1]).cast::<i16>();
            let seg_mask = (&raw mut (*c).seg_mask).cast::<u8>();
            P::call_w_mask(
                self.dsp,
                chr_layout_idx,
                dst,
                stride,
                tmp0,
                tmp1,
                w,
                h,
                seg_mask,
                i32::from(mask_sign),
                self.bitdepth_max,
            );
        }
    }

    #[inline(always)]
    fn mask_slice(
        &mut self,
        plane: usize,
        row_px: isize,
        col_px: isize,
        w: i32,
        h: i32,
        mask_sign: u8,
        mask: &[u8],
    ) {
        // SAFETY: `compinter[0..2]` and `mask` cover `(w, h)`.
        unsafe {
            let dst = self.cur_ptr(plane, row_px, col_px);
            let stride = self.byte_stride[usize::from(plane != 0)];
            let comp = &raw const (*self.t)
                .scratch
                .c2rust_unnamed
                .c2rust_unnamed
                .c2rust_unnamed
                .compinter;
            let idx0 = usize::from(mask_sign);
            let idx1 = usize::from(mask_sign == 0);
            let tmp0 = (&raw const (*comp)[idx0]).cast::<i16>();
            let tmp1 = (&raw const (*comp)[idx1]).cast::<i16>();
            P::call_mask(
                self.dsp,
                dst,
                stride,
                tmp0,
                tmp1,
                w,
                h,
                mask.as_ptr(),
                self.bitdepth_max,
            );
        }
    }

    #[inline(always)]
    fn mask_seg(
        &mut self,
        plane: usize,
        row_px: isize,
        col_px: isize,
        w: i32,
        h: i32,
        mask_sign: u8,
    ) {
        // SAFETY: `seg_mask` was filled by `w_mask` during the luma pass.
        unsafe {
            let dst = self.cur_ptr(plane, row_px, col_px);
            let stride = self.byte_stride[usize::from(plane != 0)];
            let c = &raw const (*self.t)
                .scratch
                .c2rust_unnamed
                .c2rust_unnamed
                .c2rust_unnamed;
            let idx0 = usize::from(mask_sign);
            let idx1 = usize::from(mask_sign == 0);
            let tmp0 = (&raw const (*c).compinter[idx0]).cast::<i16>();
            let tmp1 = (&raw const (*c).compinter[idx1]).cast::<i16>();
            let seg_mask = (&raw const (*c).seg_mask).cast::<u8>();
            P::call_mask(
                self.dsp,
                dst,
                stride,
                tmp0,
                tmp1,
                w,
                h,
                seg_mask,
                self.bitdepth_max,
            );
        }
    }

    #[inline(always)]
    fn pal_pred(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32) {
        // SAFETY: `pal[plane]` and `pal_idx_{y,uv}` were populated during block parsing.
        unsafe {
            let dst = self.cur_ptr(plane, row_px, col_px);
            let stride = self.byte_stride[usize::from(plane != 0)];
            let pal = (&raw const (*P::pal_mut(self.t))[plane]).cast::<P>();
            let pal_idx = if plane == 0 {
                (&raw const (*self.t).scratch.c2rust_unnamed_0.pal_idx_y).cast::<u8>()
            } else {
                (&raw const (*self.t).scratch.c2rust_unnamed_0.pal_idx_uv).cast::<u8>()
            };
            P::call_pal_pred(self.dsp, dst, stride, pal, pal_idx, w, h);
        }
    }

    #[inline(always)]
    fn intra_pred(
        &mut self,
        plane: usize,
        row_px: isize,
        col_px: isize,
        bx: i32,
        by: i32,
        tx_w4: i32,
        tx_h4: i32,
        edge_flags: EdgeFlags,
        mode: IntraPredMode,
        mut angle: i32,
        flags: i32,
        max_w: i32,
        max_h: i32,
        have_edge_filter: bool,
    ) {
        let is_chroma = plane != 0;
        let ss_hor = if is_chroma { self.ss_hor } else { 0 };
        let ss_ver = if is_chroma { self.ss_ver } else { 0 };
        let xpos = bx >> ss_hor;
        let ypos = by >> ss_ver;
        let xstart = self.col_start >> ss_hor;
        let ystart = self.row_start >> ss_ver;
        let tile_w = self.col_end >> ss_hor;
        let tile_h = self.row_end >> ss_ver;
        let px_stride = self.px_stride[usize::from(is_chroma)];
        let byte_stride = self.byte_stride[usize::from(is_chroma)];

        let have_left = xpos > xstart;
        let have_top = ypos > ystart;

        // SAFETY: `edge_buf` aliases `(*self.t).scratch.edge_{8,16}bpc` exclusively as
        // `MaybeUninit<P>`, `dst` and `top_row` lie inside the live plane / prefilter row,
        // and `edge = edge_buf[128..]` has 128 samples on each side inside `edge[257]`.
        unsafe {
            let dst = self.cur_ptr(plane, row_px, col_px);
            let edge_buf = &mut *P::edge_mut(self.t).cast::<[core::mem::MaybeUninit<P>; 257]>();
            let top_row = neighbor_top_row(
                dst,
                px_stride,
                self.ipred_edge[plane],
                xpos,
                by,
                ss_ver,
                self.sb_step,
                self.sb_shift,
                self.sb128w,
                have_top,
            );
            let source = RawNeighborPlane {
                dst,
                stride: px_stride,
                top_row,
            };
            let m = prepare_intra_edges(
                NeighborBlock {
                    x: xpos,
                    y: ypos,
                    tile_width: tile_w,
                    tile_height: tile_h,
                    width: tx_w4,
                    height: tx_h4,
                    have_left,
                    have_top,
                    edge_flags,
                },
                &source,
                P::mid_gray(self.bitdepth_max),
                mode,
                &mut angle,
                have_edge_filter,
                edge_buf,
                128,
            );
            let edge = edge_buf.as_ptr().add(128).cast::<P>();
            P::call_intra_pred(
                self.dsp,
                m,
                dst,
                byte_stride,
                edge,
                tx_w4 * 4,
                tx_h4 * 4,
                angle | flags,
                max_w,
                max_h,
                self.bitdepth_max,
            );
        }
    }

    #[inline(always)]
    fn interintra_pred(
        &mut self,
        plane: usize,
        row_px: isize,
        col_px: isize,
        bx: i32,
        by: i32,
        w4: i32,
        h4: i32,
        mode: IntraPredMode,
    ) {
        let is_chroma = plane != 0;
        let ss_hor = if is_chroma { self.ss_hor } else { 0 };
        let ss_ver = if is_chroma { self.ss_ver } else { 0 };
        let xpos = bx >> ss_hor;
        let ypos = by >> ss_ver;
        let xstart = self.col_start >> ss_hor;
        let ystart = self.row_start >> ss_ver;
        let tile_w = self.col_end >> ss_hor;
        let tile_h = self.row_end >> ss_ver;
        let px_stride = self.px_stride[usize::from(is_chroma)];

        let have_left = xpos > xstart;
        let have_top = ypos > ystart;

        // SAFETY: interintra blocks are at most 32x32 so `edge_buf[32..]` provides
        // all needed left/top neighbors, and `interintra` holds up to 4096 samples.
        unsafe {
            let dst = self.cur_ptr(plane, row_px, col_px);
            let edge_buf = &mut *P::edge_mut(self.t).cast::<[core::mem::MaybeUninit<P>; 257]>();
            let tmp = P::interintra_mut(self.t).cast::<P>();
            let top_row = neighbor_top_row(
                dst,
                px_stride,
                self.ipred_edge[plane],
                xpos,
                by,
                0,
                self.sb_step,
                self.sb_shift,
                self.sb128w,
                have_top,
            );
            let source = RawNeighborPlane {
                dst,
                stride: px_stride,
                top_row,
            };
            let mut angle = 0;
            let m = prepare_intra_edges(
                NeighborBlock {
                    x: xpos,
                    y: ypos,
                    tile_width: tile_w,
                    tile_height: tile_h,
                    width: w4,
                    height: h4,
                    have_left,
                    have_top,
                    edge_flags: 0,
                },
                &source,
                P::mid_gray(self.bitdepth_max),
                mode,
                &mut angle,
                false,
                edge_buf,
                32,
            );
            let tl_edge = edge_buf.as_ptr().add(32).cast::<P>();
            P::call_intra_pred(
                self.dsp,
                m,
                tmp,
                P::byte_stride((w4 * 4) as isize),
                tl_edge,
                w4 * 4,
                h4 * 4,
                0,
                0,
                0,
                self.bitdepth_max,
            );
        }
    }

    #[inline(always)]
    fn cfl_ac(
        &mut self,
        y_row_px: isize,
        y_col_px: isize,
        w_pad: i32,
        h_pad: i32,
        cw: i32,
        ch: i32,
    ) {
        // SAFETY: `ac` has 1024 entries (max CfL block is 32x32) and `y_src` is
        // the reconstructed luma block.
        unsafe {
            let ac =
                (&raw mut (*self.t).scratch.c2rust_unnamed_0.c2rust_unnamed_0.ac).cast::<i16>();
            let y_src = self.cur_ptr(0, y_row_px, y_col_px);
            let layout_idx = self.layout.wrapping_sub(1) as usize;
            P::call_cfl_ac(
                self.dsp,
                layout_idx,
                ac,
                y_src,
                self.byte_stride[0],
                w_pad,
                h_pad,
                cw,
                ch,
            );
        }
    }

    #[inline(always)]
    fn cfl_pred(
        &mut self,
        uv_pl: usize,
        uv_row_px: isize,
        uv_col_px: isize,
        bx: i32,
        by: i32,
        uv_tx_w4: i32,
        uv_tx_h4: i32,
        alpha: i32,
    ) {
        let xpos = bx >> self.ss_hor;
        let ypos = by >> self.ss_ver;
        let xstart = self.col_start >> self.ss_hor;
        let ystart = self.row_start >> self.ss_ver;

        let have_left = xpos > xstart;
        let have_top = ypos > ystart;

        // SAFETY: `ac` was populated by `cfl_ac`, `edge_buf[128..]` is valid inside
        // `edge[257]`, and `uv_dst` lies in the tile's chroma plane.
        unsafe {
            let uv_dst = self.cur_ptr(1 + uv_pl, uv_row_px, uv_col_px);
            let edge_buf = &mut *P::edge_mut(self.t).cast::<[core::mem::MaybeUninit<P>; 257]>();
            let ac =
                (&raw const (*self.t).scratch.c2rust_unnamed_0.c2rust_unnamed_0.ac).cast::<i16>();
            let top_row = neighbor_top_row(
                uv_dst,
                self.px_stride[1],
                self.ipred_edge[1 + uv_pl],
                xpos,
                by,
                self.ss_ver,
                self.sb_step,
                self.sb_shift,
                self.sb128w,
                have_top,
            );
            let source = RawNeighborPlane {
                dst: uv_dst,
                stride: self.px_stride[1],
                top_row,
            };
            let mut angle = 0;
            let m = prepare_intra_edges(
                NeighborBlock {
                    x: xpos,
                    y: ypos,
                    tile_width: self.col_end >> self.ss_hor,
                    tile_height: self.row_end >> self.ss_ver,
                    width: uv_tx_w4,
                    height: uv_tx_h4,
                    have_left,
                    have_top,
                    edge_flags: 0,
                },
                &source,
                P::mid_gray(self.bitdepth_max),
                DC_PRED,
                &mut angle,
                false,
                edge_buf,
                128,
            );
            let edge = edge_buf.as_ptr().add(128).cast::<P>();
            P::call_cfl_pred(
                self.dsp,
                m,
                uv_dst,
                self.byte_stride[1],
                edge,
                uv_tx_w4 * 4,
                uv_tx_h4 * 4,
                ac,
                alpha,
                self.bitdepth_max,
            );
        }
    }

    #[inline(always)]
    fn decode_coefs(
        &mut self,
        plane: usize,
        a_off: usize,
        l_off: usize,
        tx: RectTxfmSize,
        bs: BlockSize,
        pred: CoefBlockPred,
        seg_id: usize,
        txtp: &mut TxfmType,
        cf_ctx: &mut u8,
    ) -> i32 {
        // SAFETY: projects only tile-exclusive fields (`ts.msac`, `ts.cdf`,
        // `t.l.{l,c}coef`, `t.scratch.levels`, `t.cf`), immutable frame
        // header/qm/dq entries, and ONLY this transform block's exact column
        // span `a_off..a_off + tx_w4` inside `self.a.{l,c}coef` (neighboring
        // SB64 tiles may concurrently access the other half of the same 128-px
        // `BlockContext`).
        unsafe {
            let hdr = *(&raw const (*self.f).frame_hdr);
            let dq_ptr = *(&raw const (*self.ts).dq);
            let ctx = CoefBlockCtx {
                tx,
                bs,
                pred,
                plane,
                lossless: *(&raw const (*hdr).segmentation.lossless[seg_id]) != 0,
                qidx: *(&raw const (*hdr).segmentation.qidx[seg_id]),
                reduced_txtp_set: *(&raw const (*hdr).reduced_txtp_set) != 0,
                layout: self.layout,
                bpc: self.bpc,
                dq: (*dq_ptr.add(seg_id))[plane],
                qm: *(&raw const (*self.f).qm[tx as usize][plane]),
            };
            let tx_w4 = usize::from(dav1d_txfm_dimensions[tx as usize].w);
            debug_assert!(a_off + tx_w4 <= 32);
            let a_ptr = if plane == 0 {
                (&raw const (*self.a).lcoef).cast::<u8>().add(a_off)
            } else {
                (&raw const (*self.a).ccoef[plane - 1])
                    .cast::<u8>()
                    .add(a_off)
            };
            let a_slice: &[u8] = core::slice::from_raw_parts(a_ptr, tx_w4);
            let l_slice: &[u8] = if plane == 0 {
                let arr = &*(&raw const (*self.t).l.lcoef);
                &arr[l_off..]
            } else {
                let arr = &*(&raw const (*self.t).l.ccoef[plane - 1]);
                &arr[l_off..]
            };
            let levels = &mut *(&raw mut (*self.t).scratch.c2rust_unnamed_0.c2rust_unnamed.levels);
            let cf = &mut *P::cf_mut(self.t);
            let msac_raw = &mut *(&raw mut (*self.ts).msac);
            let cdf = &mut *(&raw mut (*self.ts).cdf);
            decode_coefs(
                &mut Msac::from_raw(msac_raw),
                cdf,
                a_slice,
                l_slice,
                levels,
                cf,
                ctx,
                txtp,
                cf_ctx,
            )
        }
    }

    #[inline(always)]
    fn fill_lcoef_likely_pow2(
        &mut self,
        a_off: usize,
        a_len: usize,
        l_off: usize,
        l_len: usize,
        val: u8,
    ) {
        debug_assert!(a_off + a_len <= 32);
        // SAFETY: only this tile's column range `a_off..a_off + a_len` inside
        // `self.a.lcoef` is exclusive to the current tile worker (two SB64
        // tiles on an odd 64-px superblock share one 128-px `BlockContext`);
        // `t.l.lcoef` is exclusively owned by this task context.
        unsafe {
            let a_ptr = (&raw mut (*self.a).lcoef).cast::<u8>().add(a_off);
            let a_slice = core::slice::from_raw_parts_mut(a_ptr, a_len);
            let l_lcoef = &mut *(&raw mut (*self.t).l.lcoef);
            memset_likely_pow2(a_slice, a_len, val);
            memset_likely_pow2(&mut l_lcoef[l_off..], l_len, val);
        }
    }

    #[inline(always)]
    fn fill_lcoef_pow2(
        &mut self,
        a_off: usize,
        a_log2: usize,
        l_off: usize,
        l_log2: usize,
        val: u8,
    ) {
        let a_len = 1usize << a_log2;
        debug_assert!(a_off + a_len <= 32);
        // SAFETY: only this tile's column range `a_off..a_off + (1 << a_log2)`
        // inside `self.a.lcoef` is exclusive to the current tile worker;
        // `t.l.lcoef` is exclusively owned by this task context.
        unsafe {
            let a_ptr = (&raw mut (*self.a).lcoef).cast::<u8>().add(a_off);
            let a_slice = core::slice::from_raw_parts_mut(a_ptr, a_len);
            let l_lcoef = &mut *(&raw mut (*self.t).l.lcoef);
            memset_pow2(a_slice, a_log2, val);
            memset_pow2(&mut l_lcoef[l_off..], l_log2, val);
        }
    }

    #[inline(always)]
    fn fill_ccoef_likely_pow2(
        &mut self,
        uv_pl: usize,
        a_off: usize,
        a_len: usize,
        l_off: usize,
        l_len: usize,
        val: u8,
    ) {
        debug_assert!(a_off + a_len <= 32);
        // SAFETY: only this tile's column range `a_off..a_off + a_len` inside
        // `self.a.ccoef[uv_pl]` is exclusive to the current tile worker;
        // `t.l.ccoef[uv_pl]` is exclusively owned by this task context.
        unsafe {
            let a_ptr = (&raw mut (*self.a).ccoef[uv_pl]).cast::<u8>().add(a_off);
            let a_slice = core::slice::from_raw_parts_mut(a_ptr, a_len);
            let l_ccoef = &mut *(&raw mut (*self.t).l.ccoef[uv_pl]);
            memset_likely_pow2(a_slice, a_len, val);
            memset_likely_pow2(&mut l_ccoef[l_off..], l_len, val);
        }
    }

    #[inline(always)]
    fn fill_ccoef_pow2(
        &mut self,
        uv_pl: usize,
        a_off: usize,
        a_log2: usize,
        l_off: usize,
        l_log2: usize,
        val: u8,
    ) {
        let a_len = 1usize << a_log2;
        debug_assert!(a_off + a_len <= 32);
        // SAFETY: only this tile's column range `a_off..a_off + (1 << a_log2)`
        // inside `self.a.ccoef[uv_pl]` is exclusive to the current tile worker;
        // `t.l.ccoef[uv_pl]` is exclusively owned by this task context.
        unsafe {
            let a_ptr = (&raw mut (*self.a).ccoef[uv_pl]).cast::<u8>().add(a_off);
            let a_slice = core::slice::from_raw_parts_mut(a_ptr, a_len);
            let l_ccoef = &mut *(&raw mut (*self.t).l.ccoef[uv_pl]);
            memset_pow2(a_slice, a_log2, val);
            memset_pow2(&mut l_ccoef[l_off..], l_log2, val);
        }
    }

    #[inline(always)]
    fn fill_txtp_map(&mut self, bx4: usize, by4: usize, lw: u8, txh: usize, txtp: u8) {
        debug_assert!(lw <= 4);
        let width = 1usize << lw;
        // SAFETY: `txtp_map` is a 32x32 byte grid exclusively owned by `t.scratch`.
        unsafe {
            let txtp_map =
                &mut *(&raw mut (*self.t).scratch.c2rust_unnamed_0.c2rust_unnamed_0.txtp_map);
            for y in 0..txh {
                let off = (by4 + y) * 32 + bx4;
                txtp_map[off..off + width].fill(txtp);
            }
        }
    }

    #[inline(always)]
    fn txtp_map_get(&self, idx: usize) -> u8 {
        // SAFETY: `txtp_map` was written during the luma residual pass of this block.
        unsafe { *(&raw const (*self.t).scratch.c2rust_unnamed_0.c2rust_unnamed_0.txtp_map[idx]) }
    }

    #[inline(always)]
    fn itxfm_add(
        &mut self,
        plane: usize,
        row_px: isize,
        col_px: isize,
        tx: RectTxfmSize,
        txtp: TxfmType,
        eob: i32,
    ) {
        // SAFETY: `cf` was populated by `decode_coefs` and `dst` lies in the tile's plane.
        unsafe {
            let dst = self.cur_ptr(plane, row_px, col_px);
            let stride = self.byte_stride[usize::from(plane != 0)];
            let cf = P::cf_mut(self.t).cast::<P::Coef>();
            P::call_itxfm_add(self.dsp, tx, txtp, dst, stride, cf, eob, self.bitdepth_max);
        }
    }
}

/// Projects `FilterSbrowConfig` from `*const Dav1dFrameContext` without
/// creating a whole-struct borrow.
#[inline]
unsafe fn project_filter_sbrow_config(f: *const Dav1dFrameContext) -> FilterSbrowConfig {
    // SAFETY: reads only immutable per-frame header/layout/context fields.
    unsafe {
        let c = *(&raw const (*f).c);
        let seq_hdr = *(&raw const (*f).seq_hdr);
        let frame_hdr = *(&raw const (*f).frame_hdr);
        FilterSbrowConfig {
            inloop_filters: *(&raw const (*c).inloop_filters),
            level_y: *(&raw const (*frame_hdr).loopfilter.level_y),
            sb_step: *(&raw const (*f).sb_step),
            sb128w: *(&raw const (*f).sb128w),
            sb128: *(&raw const (*seq_hdr).sb128) != 0,
            sbh: *(&raw const (*f).sbh),
            bw: *(&raw const (*f).bw),
            bh: *(&raw const (*f).bh),
            cur_h: *(&raw const (*f).cur.p.h),
            sr_cur_w: *(&raw const (*f).sr_cur.p.p.w),
            width0: *(&raw const (*frame_hdr).width[0]),
            width1: *(&raw const (*frame_hdr).width[1]),
            layout: *(&raw const (*f).cur.p.layout),
            cdef_enabled: *(&raw const (*seq_hdr).cdef) != 0,
            restore_planes: *(&raw const (*f).lf.restore_planes),
        }
    }
}

struct RawFilterSbrowBackend<P: DspReconPixel> {
    f: *mut Dav1dFrameContext,
    tc: *mut Dav1dTaskContext,
    _marker: core::marker::PhantomData<P>,
}

impl<P: DspReconPixel> RawFilterSbrowBackend<P> {
    /// Computes the 3 plane pointers for superblock row offsets `(y, y_uv)`.
    ///
    /// # Safety
    /// `y` and `y_uv` must be valid superblock-row pixel offsets for `self.f.cur`.
    #[inline(always)]
    unsafe fn lf_planes(&self, y: isize, y_uv: isize) -> [*mut P; 3] {
        // SAFETY: `y` and `y_uv` are validated sbrow pixel row offsets.
        unsafe {
            let s0 = P::px_stride(*(&raw const (*self.f).cur.stride[0]));
            let s1 = P::px_stride(*(&raw const (*self.f).cur.stride[1]));
            [
                (*(&raw const (*self.f).lf.p[0])).cast::<P>().offset(y * s0),
                (*(&raw const (*self.f).lf.p[1]))
                    .cast::<P>()
                    .offset(y_uv * s1),
                (*(&raw const (*self.f).lf.p[2]))
                    .cast::<P>()
                    .offset(y_uv * s1),
            ]
        }
    }

    #[inline(always)]
    unsafe fn sr_planes(&self, y: isize, y_uv: isize) -> [*mut P; 3] {
        // SAFETY: `y` and `y_uv` are validated sbrow pixel row offsets.
        unsafe {
            let s0 = P::px_stride(*(&raw const (*self.f).sr_cur.p.stride[0]));
            let s1 = P::px_stride(*(&raw const (*self.f).sr_cur.p.stride[1]));
            [
                (*(&raw const (*self.f).lf.sr_p[0]))
                    .cast::<P>()
                    .offset(y * s0),
                (*(&raw const (*self.f).lf.sr_p[1]))
                    .cast::<P>()
                    .offset(y_uv * s1),
                (*(&raw const (*self.f).lf.sr_p[2]))
                    .cast::<P>()
                    .offset(y_uv * s1),
            ]
        }
    }
}

impl<P: DspReconPixel> FilterSbrowBackend for RawFilterSbrowBackend<P> {
    fn loopfilter_sbrow_cols(&mut self, y: isize, y_uv: isize, mask_idx: isize, sby: i32) {
        // SAFETY: projects only `lf.p`, `lf.mask`, `lf.start_of_tile_row[sby]`.
        unsafe {
            let p = self.lf_planes(y, y_uv);
            let mask = (*(&raw const (*self.f).lf.mask)).offset(mask_idx);
            let start_of_tile_row =
                i32::from(*(*(&raw const (*self.f).lf.start_of_tile_row)).offset(sby as isize));
            P::call_loopfilter_sbrow_cols(self.f, p.as_ptr(), mask, sby, start_of_tile_row);
        }
    }

    fn loopfilter_sbrow_rows(&mut self, y: isize, y_uv: isize, mask_idx: isize, sby: i32) {
        // SAFETY: projects only `lf.p` and `lf.mask`.
        unsafe {
            let p = self.lf_planes(y, y_uv);
            let mask = (*(&raw const (*self.f).lf.mask)).offset(mask_idx);
            P::call_loopfilter_sbrow_rows(self.f, p.as_ptr(), mask, sby);
        }
    }

    fn copy_lpf(&mut self, y: isize, y_uv: isize, sby: i32) {
        // SAFETY: forwards validated sbrow pointers to `dav1d_copy_lpf_*`.
        unsafe {
            let p = self.lf_planes(y, y_uv);
            P::call_copy_lpf(self.f, p.as_ptr(), sby);
        }
    }

    fn cdef_brow(
        &mut self,
        y: isize,
        y_uv: isize,
        mask_idx: isize,
        row_start: i32,
        row_end: i32,
        damping_flag: i32,
        sby: i32,
    ) {
        // SAFETY: `tc` is valid (caller supplies either the worker's `tc` or `(*(*f).c).tc`)
        // and `mask_idx` is guaranteed non-negative.
        unsafe {
            let p = self.lf_planes(y, y_uv);
            let mask = (*(&raw const (*self.f).lf.mask)).offset(mask_idx);
            P::call_cdef_brow(
                self.tc,
                p.as_ptr(),
                mask,
                row_start,
                row_end,
                damping_flag,
                sby,
            );
        }
    }

    fn resize_plane(
        &mut self,
        plane: usize,
        row_start: isize,
        dst_w: i32,
        n_lines: i32,
        src_w: i32,
    ) {
        let chroma = usize::from(plane != 0);
        // SAFETY: `row_start` is the exact starting pixel row inside both `lf.sr_p[plane]`
        // and `lf.p[plane]`, avoiding intermediate OOB pointer steps.
        unsafe {
            let dst_stride = *(&raw const (*self.f).sr_cur.p.stride[chroma]);
            let src_stride = *(&raw const (*self.f).cur.stride[chroma]);
            let dst = (*(&raw const (*self.f).lf.sr_p[plane]))
                .cast::<P>()
                .offset(row_start * P::px_stride(dst_stride));
            let src = (*(&raw const (*self.f).lf.p[plane]))
                .cast::<P>()
                .offset(row_start * P::px_stride(src_stride));
            let dsp = P::dsp(*(&raw const (*self.f).dsp));
            let dx = *(&raw const (*self.f).resize_step[chroma]);
            let mx = *(&raw const (*self.f).resize_start[chroma]);
            let bitdepth_max = *(&raw const (*self.f).bitdepth_max);
            P::call_resize(
                dsp,
                dst,
                dst_stride,
                src,
                src_stride,
                dst_w,
                n_lines,
                src_w,
                dx,
                mx,
                bitdepth_max,
            );
        }
    }

    fn lr_sbrow(&mut self, y: isize, y_uv: isize, sby: i32) {
        // SAFETY: forwards validated super-res sbrow pointers to `dav1d_lr_sbrow_*`.
        unsafe {
            let sr_p = self.sr_planes(y, y_uv);
            P::call_lr_sbrow(self.f, sr_p.as_ptr(), sby);
        }
    }
}

struct RawBackupEdgeTarget<P: DspReconPixel> {
    cur_data: [*const P; 3],
    px_stride: [isize; 2],
    ipred_edge: [*mut P; 3],
}

impl<P: DspReconPixel> BackupIpredEdgeTarget for RawBackupEdgeTarget<P> {
    #[inline(always)]
    fn copy_edge_row(
        &mut self,
        plane: usize,
        dst_off_px: isize,
        src_row_px: isize,
        src_col_px: isize,
        len_px: usize,
    ) {
        let stride = self.px_stride[usize::from(plane != 0)];
        // SAFETY: `ipred_edge[plane]` and `cur.data[plane]` are distinct
        // allocations; the active tile exclusively owns `[col_start..col_end)`
        // on superblock row `sby` in `ipred_edge`.
        unsafe {
            let src = self.cur_data[plane].offset(src_row_px * stride + src_col_px);
            let dst = self.ipred_edge[plane].offset(dst_off_px);
            core::ptr::copy_nonoverlapping(src, dst, len_px);
        }
    }
}

// ---- Generic entry-point helpers ----

unsafe fn recon_b_intra_generic<P: DspReconPixel>(
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    intra_edge_flags: EdgeFlags,
    b: *const Av1Block,
) {
    // SAFETY: projects only initialized `Av1BlockIntra` fields and tile/frame
    // scalars via `&raw const`.
    unsafe {
        let f = *(&raw const (*t).f);
        let seq_hdr = *(&raw const (*f).seq_hdr);
        let cfg = IntraFrameConfig {
            bw: *(&raw const (*f).bw),
            bh: *(&raw const (*f).bh),
            layout: *(&raw const (*f).cur.p.layout),
            intra_edge_filter: *(&raw const (*seq_hdr).intra_edge_filter) != 0,
        };
        let bi = &raw const (*b).c2rust_unnamed.c2rust_unnamed;
        let block = IntraBlockParams {
            seg_id: usize::from(*(&raw const (*b).seg_id)),
            skip: *(&raw const (*b).skip) != 0,
            tx: RectTxfmSize::from(*(&raw const (*bi).tx)),
            uvtx: RectTxfmSize::from(*(&raw const (*b).uvtx)),
            y_mode: *(&raw const (*bi).y_mode),
            uv_mode: *(&raw const (*bi).uv_mode),
            y_angle: *(&raw const (*bi).y_angle),
            uv_angle: *(&raw const (*bi).uv_angle),
            pal_sz: *(&raw const (*bi).pal_sz),
            cfl_alpha: *(&raw const (*bi).cfl_alpha),
        };
        let bx = *(&raw const (*t).bx);
        let by = *(&raw const (*t).by);
        let mut backend = RawReconBackend::<P>::new(t);
        recon::recon_b_intra(&mut backend, &cfg, bx, by, bs, intra_edge_flags, &block);
    }
}

/// Generic inter-block reconstruction entry point backing `dav1d_recon_b_inter_{8,16}bpc`.
///
/// # Safety
/// `t` must point to the worker's active `Dav1dTaskContext` and `b` to a valid
/// decoded inter `Av1Block` for block size `bs`.
unsafe fn recon_b_inter_generic<P: DspReconPixel>(
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    b: *const Av1Block,
) -> i32 {
    // SAFETY: reads ONLY the fields of the `Av1BlockInter` union that are
    // guaranteed initialized for the active `frame_type`/`comp_type`/`skip` path.
    unsafe {
        let f = *(&raw const (*t).f);
        let ts = *(&raw const (*t).ts);
        let frame_hdr = *(&raw const (*f).frame_hdr);
        let frame_type = *(&raw const (*frame_hdr).frame_type);
        let cfg = InterFrameConfig {
            bw: *(&raw const (*f).bw),
            bh: *(&raw const (*f).bh),
            cur_w: *(&raw const (*f).cur.p.w),
            cur_h: *(&raw const (*f).cur.p.h),
            layout: *(&raw const (*f).cur.p.layout),
            super_res_enabled: *(&raw const (*frame_hdr).super_res.enabled) != 0,
            tiling_col_start: *(&raw const (*ts).tiling.col_start),
            tiling_row_start: *(&raw const (*ts).tiling.row_start),
            gmv_warp_allowed: *(&raw const (*f).gmv_warp_allowed),
        };

        let bi = &raw const (*b).c2rust_unnamed.c2rust_unnamed_0;
        let mv_arm = &raw const (*bi).c2rust_unnamed.c2rust_unnamed;
        let pred = if (frame_type & 1) == 0 {
            let mv0: mv = *(&raw const (*mv_arm).mv[0]);
            InterPredKind::IntraBc { mv: mv0 }
        } else {
            let comp_type = *(&raw const (*bi).comp_type);
            let filter_2d = Filter2d::from(*(&raw const (*bi).filter2d));
            let inter_mode = *(&raw const (*bi).inter_mode);
            if u32::from(comp_type) == COMP_INTER_NONE {
                let ref_idx = *(&raw const (*bi).ref_0[0]) as usize;
                let mv0: mv = *(&raw const (*mv_arm).mv[0]);
                let motion_mode = *(&raw const (*bi).motion_mode);
                let ii_type = *(&raw const (*bi).interintra_type);
                let interintra = if ii_type == 0 {
                    None
                } else {
                    let mode = *(&raw const (*mv_arm).interintra_mode);
                    if u32::from(ii_type) == INTER_INTRA_BLEND {
                        Some(InterIntraKind::Blend { mode })
                    } else {
                        let wedge_idx = *(&raw const (*mv_arm).wedge_idx);
                        Some(InterIntraKind::Wedge { mode, wedge_idx })
                    }
                };
                InterPredKind::Single {
                    ref_idx,
                    mv: mv0,
                    filter_2d,
                    inter_mode,
                    motion_mode,
                    interintra,
                }
            } else {
                let ref_idx = [
                    *(&raw const (*bi).ref_0[0]) as usize,
                    *(&raw const (*bi).ref_0[1]) as usize,
                ];
                let mvs = [*(&raw const (*mv_arm).mv[0]), *(&raw const (*mv_arm).mv[1])];
                let kind = match u32::from(comp_type) {
                    COMP_INTER_WEIGHTED_AVG => CompoundKind::WeightedAvg,
                    COMP_INTER_AVG => CompoundKind::Avg,
                    COMP_INTER_SEG => CompoundKind::Seg {
                        mask_sign: *(&raw const (*mv_arm).mask_sign),
                    },
                    COMP_INTER_WEDGE => CompoundKind::Wedge {
                        mask_sign: *(&raw const (*mv_arm).mask_sign),
                        wedge_idx: *(&raw const (*mv_arm).wedge_idx),
                    },
                    _ => CompoundKind::Other,
                };
                InterPredKind::Compound {
                    ref_idx,
                    mv: mvs,
                    filter_2d,
                    inter_mode,
                    kind,
                }
            }
        };

        let residual = if *(&raw const (*b).skip) != 0 {
            None
        } else {
            Some(InterResidualParams {
                seg_id: usize::from(*(&raw const (*b).seg_id)),
                max_ytx: RectTxfmSize::from(*(&raw const (*bi).max_ytx)),
                uvtx: RectTxfmSize::from(*(&raw const (*b).uvtx)),
                tx_split: [
                    u16::from(*(&raw const (*bi).tx_split0)),
                    *(&raw const (*bi).tx_split1),
                ],
            })
        };

        let block = InterBlockParams { pred, residual };
        let bx = *(&raw const (*t).bx);
        let by = *(&raw const (*t).by);
        let mut backend = RawReconBackend::<P>::new(t);
        recon::recon_b_inter(&mut backend, &cfg, bx, by, bs, &block);
    }
    0
}

/// Generic superblock-row column deblocking entry point.
///
/// # Safety
/// `f` must point to a valid active `Dav1dFrameContext` with exclusive access to
/// superblock row `sby`'s deblocking column pass.
unsafe fn filter_sbrow_deblock_cols_generic<P: DspReconPixel>(f: *mut Dav1dFrameContext, sby: i32) {
    // SAFETY: projects immutable frame fields and dispatches to `recon::filter_sbrow_deblock_cols`.
    unsafe {
        let cfg = project_filter_sbrow_config(f);
        let mut backend = RawFilterSbrowBackend::<P> {
            f,
            tc: core::ptr::null_mut(),
            _marker: core::marker::PhantomData,
        };
        recon::filter_sbrow_deblock_cols(&mut backend, &cfg, sby);
    }
}

unsafe fn filter_sbrow_deblock_rows_generic<P: DspReconPixel>(f: *mut Dav1dFrameContext, sby: i32) {
    // SAFETY: projects immutable frame fields and dispatches to `recon::filter_sbrow_deblock_rows`.
    unsafe {
        let cfg = project_filter_sbrow_config(f);
        let mut backend = RawFilterSbrowBackend::<P> {
            f,
            tc: core::ptr::null_mut(),
            _marker: core::marker::PhantomData,
        };
        recon::filter_sbrow_deblock_rows(&mut backend, &cfg, sby);
    }
}

unsafe fn filter_sbrow_cdef_generic<P: DspReconPixel>(tc: *mut Dav1dTaskContext, sby: i32) {
    // SAFETY: projects immutable frame fields via `(*tc).f` and dispatches to `recon::filter_sbrow_cdef`.
    unsafe {
        let f = (*(&raw const (*tc).f)).cast_mut();
        let cfg = project_filter_sbrow_config(f);
        let mut backend = RawFilterSbrowBackend::<P> {
            f,
            tc,
            _marker: core::marker::PhantomData,
        };
        recon::filter_sbrow_cdef(&mut backend, &cfg, sby);
    }
}

unsafe fn filter_sbrow_resize_generic<P: DspReconPixel>(f: *mut Dav1dFrameContext, sby: i32) {
    // SAFETY: projects immutable frame fields and dispatches to `recon::filter_sbrow_resize`.
    unsafe {
        let cfg = project_filter_sbrow_config(f);
        let mut backend = RawFilterSbrowBackend::<P> {
            f,
            tc: core::ptr::null_mut(),
            _marker: core::marker::PhantomData,
        };
        recon::filter_sbrow_resize(&mut backend, &cfg, sby);
    }
}

unsafe fn filter_sbrow_lr_generic<P: DspReconPixel>(f: *mut Dav1dFrameContext, sby: i32) {
    // SAFETY: projects immutable frame fields and dispatches to `recon::filter_sbrow_lr`.
    unsafe {
        let cfg = project_filter_sbrow_config(f);
        let mut backend = RawFilterSbrowBackend::<P> {
            f,
            tc: core::ptr::null_mut(),
            _marker: core::marker::PhantomData,
        };
        recon::filter_sbrow_lr(&mut backend, &cfg, sby);
    }
}

unsafe fn filter_sbrow_generic<P: DspReconPixel>(f: *mut Dav1dFrameContext, sby: i32) {
    // SAFETY: single-threaded sbrow filter path uses `(*(*f).c).tc` for CDEF.
    unsafe {
        let cfg = project_filter_sbrow_config(f);
        let tc = *(&raw const (*(*(&raw const (*f).c))).tc);
        let mut backend = RawFilterSbrowBackend::<P> {
            f,
            tc,
            _marker: core::marker::PhantomData,
        };
        recon::filter_sbrow(&mut backend, &cfg, sby);
    }
}

unsafe fn backup_ipred_edge_generic<P: DspReconPixel>(t: *mut Dav1dTaskContext) {
    // SAFETY: projects only tile-local and frame-immutable fields via `&raw const`.
    unsafe {
        let f = *(&raw const (*t).f);
        let ts = *(&raw const (*t).ts);
        let cfg = BackupIpredEdgeConfig {
            by: *(&raw const (*t).by),
            sb_shift: *(&raw const (*f).sb_shift),
            sb_step: *(&raw const (*f).sb_step),
            sb128w: *(&raw const (*f).sb128w),
            tiling_col_start: *(&raw const (*ts).tiling.col_start),
            tiling_col_end: *(&raw const (*ts).tiling.col_end),
            layout: *(&raw const (*f).cur.p.layout),
        };
        let mut target = RawBackupEdgeTarget::<P> {
            cur_data: [
                (*(&raw const (*f).cur.data[0])).cast::<P>(),
                (*(&raw const (*f).cur.data[1])).cast::<P>(),
                (*(&raw const (*f).cur.data[2])).cast::<P>(),
            ],
            px_stride: [
                P::px_stride(*(&raw const (*f).cur.stride[0])),
                P::px_stride(*(&raw const (*f).cur.stride[1])),
            ],
            ipred_edge: [
                (*(&raw const (*f).ipred_edge[0])).cast::<P>(),
                (*(&raw const (*f).ipred_edge[1])).cast::<P>(),
                (*(&raw const (*f).ipred_edge[2])).cast::<P>(),
            ],
        };
        recon::backup_ipred_edge(&mut target, &cfg);
    }
}

/// Generic luma palette-index copy entry point.
///
/// # Safety
/// `t` must point to the worker's active `Dav1dTaskContext` with valid `a`/`l`
/// palette context arrays for `(bx4, by4, bw4, bh4)`.
unsafe fn copy_pal_block_y_generic<P: DspReconPixel>(
    t: *mut Dav1dTaskContext,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
) {
    // SAFETY: `pal[0]` and `al_pal` are disjoint fields of `t` (the former inside
    // `t.scratch`, the latter in `t.c2rust_unnamed_0`), both zero-initialized.
    unsafe {
        let pal = &(*P::pal_mut(t))[0];
        let al_pal = &mut *P::al_pal_mut(t);
        recon::copy_pal_block_y(
            pal,
            al_pal,
            bx4 as usize,
            by4 as usize,
            bw4 as usize,
            bh4 as usize,
        );
    }
}

unsafe fn copy_pal_block_uv_generic<P: DspReconPixel>(
    t: *mut Dav1dTaskContext,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
) {
    // SAFETY: `pal` and `al_pal` are disjoint zero-initialized fields of `t`.
    unsafe {
        let pal = &*P::pal_mut(t);
        let al_pal = &mut *P::al_pal_mut(t);
        recon::copy_pal_block_uv(
            pal,
            al_pal,
            bx4 as usize,
            by4 as usize,
            bw4 as usize,
            bh4 as usize,
        );
    }
}

unsafe fn read_pal_plane_generic<P: DspReconPixel>(
    t: *mut Dav1dTaskContext,
    b: *mut Av1Block,
    pl: i32,
    sz_ctx: i32,
    bx4: i32,
    by4: i32,
) {
    let pl_idx = pl as usize;
    let bx4_idx = bx4 as usize;
    let by4_idx = by4 as usize;
    // SAFETY: projects only tile-exclusive fields (`ts.msac`, `ts.cdf.m.pal_sz`,
    // `t.l.pal_sz`, `t.a.pal_sz`, `t.pal_sz_uv`, `t.al_pal`, `t.scratch.pal`)
    // and immutable `f.cur.p.bpc`.
    unsafe {
        let ts = *(&raw mut (*t).ts);
        let f = *(&raw const (*t).f);
        let frame_bpc = *(&raw const (*f).cur.p.bpc);
        let l_cache_sz = usize::from(if pl != 0 {
            *(&raw const (*t).pal_sz_uv[1][by4_idx])
        } else {
            *(&raw const (*t).l.pal_sz[by4_idx])
        });
        let a_cache_sz = usize::from(if (by4 & 15) != 0 {
            if pl != 0 {
                *(&raw const (*t).pal_sz_uv[0][bx4_idx])
            } else {
                let a = *(&raw const (*t).a);
                *(&raw const (*a).pal_sz[bx4_idx])
            }
        } else {
            0
        });
        let al_pal = P::al_pal_mut(t);
        let l_pal = &(*al_pal)[1][by4_idx][pl_idx];
        let a_pal = &(*al_pal)[0][bx4_idx][pl_idx];
        let pal_out = &mut (*P::pal_mut(t))[pl_idx];
        let msac_raw = &mut *(&raw mut (*ts).msac);
        let pal_sz_cdf = &mut *(&raw mut (*ts).cdf.m.pal_sz[pl_idx][sz_ctx as usize]);
        let pal_sz = recon::read_pal_plane(
            &mut Msac::from_raw(msac_raw),
            pal_sz_cdf,
            l_cache_sz,
            a_cache_sz,
            l_pal,
            a_pal,
            frame_bpc,
            pl == 0,
            pal_out,
        );
        *(&raw mut (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[pl_idx]) = pal_sz;
    }
}

/// Generic chroma palette decoder entry point.
///
/// # Safety
/// `t` must point to the worker's active `Dav1dTaskContext` with a live MSAC
/// stream, and `b` to the current block's `Av1Block`.
unsafe fn read_pal_uv_generic<P: DspReconPixel>(
    t: *mut Dav1dTaskContext,
    b: *mut Av1Block,
    sz_ctx: i32,
    bx4: i32,
    by4: i32,
) {
    // SAFETY: decodes U plane via `read_pal_plane_generic`, then decodes V
    // plane entries into `t.scratch.pal[2]` using the tile's exclusive MSAC.
    unsafe {
        read_pal_plane_generic::<P>(t, b, 1, sz_ctx, bx4, by4);
        let ts = *(&raw mut (*t).ts);
        let f = *(&raw const (*t).f);
        let frame_bpc = *(&raw const (*f).cur.p.bpc);
        let pal_sz = usize::from(*(&raw const (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1]));
        let pal_v = &mut (*P::pal_mut(t))[2];
        let msac_raw = &mut *(&raw mut (*ts).msac);
        recon::read_pal_v(&mut Msac::from_raw(msac_raw), pal_sz, frame_bpc, pal_v);
    }
}

// ---- C-ABI entry points stored in `Dav1dFrameContextBdFn` ----

pub(crate) unsafe extern "C" fn dav1d_recon_b_intra_8bpc(
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    intra_edge_flags: EdgeFlags,
    b: *const Av1Block,
) {
    // SAFETY: caller provides valid tile task context and initialized intra block.
    unsafe { recon_b_intra_generic::<u8>(t, bs, intra_edge_flags, b) }
}

pub(crate) unsafe extern "C" fn dav1d_recon_b_intra_16bpc(
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    intra_edge_flags: EdgeFlags,
    b: *const Av1Block,
) {
    // SAFETY: caller provides valid tile task context and initialized intra block.
    unsafe { recon_b_intra_generic::<u16>(t, bs, intra_edge_flags, b) }
}

pub(crate) unsafe extern "C" fn dav1d_recon_b_inter_8bpc(
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    b: *const Av1Block,
) -> i32 {
    // SAFETY: caller provides valid tile task context and initialized inter block.
    unsafe { recon_b_inter_generic::<u8>(t, bs, b) }
}

pub(crate) unsafe extern "C" fn dav1d_recon_b_inter_16bpc(
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    b: *const Av1Block,
) -> i32 {
    // SAFETY: caller provides valid tile task context and initialized inter block.
    unsafe { recon_b_inter_generic::<u16>(t, bs, b) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_deblock_cols_8bpc(
    f: *mut Dav1dFrameContext,
    sby: i32,
) {
    // SAFETY: caller provides valid frame context and in-range superblock row `sby`.
    unsafe { filter_sbrow_deblock_cols_generic::<u8>(f, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_deblock_cols_16bpc(
    f: *mut Dav1dFrameContext,
    sby: i32,
) {
    // SAFETY: caller provides valid frame context and in-range superblock row `sby`.
    unsafe { filter_sbrow_deblock_cols_generic::<u16>(f, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_deblock_rows_8bpc(
    f: *mut Dav1dFrameContext,
    sby: i32,
) {
    // SAFETY: caller provides valid frame context and in-range superblock row `sby`.
    unsafe { filter_sbrow_deblock_rows_generic::<u8>(f, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_deblock_rows_16bpc(
    f: *mut Dav1dFrameContext,
    sby: i32,
) {
    // SAFETY: caller provides valid frame context and in-range superblock row `sby`.
    unsafe { filter_sbrow_deblock_rows_generic::<u16>(f, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_cdef_8bpc(tc: *mut Dav1dTaskContext, sby: i32) {
    // SAFETY: caller provides valid task context and in-range superblock row `sby`.
    unsafe { filter_sbrow_cdef_generic::<u8>(tc, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_cdef_16bpc(tc: *mut Dav1dTaskContext, sby: i32) {
    // SAFETY: caller provides valid task context and in-range superblock row `sby`.
    unsafe { filter_sbrow_cdef_generic::<u16>(tc, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_resize_8bpc(
    f: *mut Dav1dFrameContext,
    sby: i32,
) {
    // SAFETY: caller provides valid frame context and in-range superblock row `sby`.
    unsafe { filter_sbrow_resize_generic::<u8>(f, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_resize_16bpc(
    f: *mut Dav1dFrameContext,
    sby: i32,
) {
    // SAFETY: caller provides valid frame context and in-range superblock row `sby`.
    unsafe { filter_sbrow_resize_generic::<u16>(f, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_lr_8bpc(f: *mut Dav1dFrameContext, sby: i32) {
    // SAFETY: caller provides valid frame context and in-range superblock row `sby`.
    unsafe { filter_sbrow_lr_generic::<u8>(f, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_lr_16bpc(f: *mut Dav1dFrameContext, sby: i32) {
    // SAFETY: caller provides valid frame context and in-range superblock row `sby`.
    unsafe { filter_sbrow_lr_generic::<u16>(f, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_8bpc(f: *mut Dav1dFrameContext, sby: i32) {
    // SAFETY: caller provides valid frame context and in-range superblock row `sby`.
    unsafe { filter_sbrow_generic::<u8>(f, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_filter_sbrow_16bpc(f: *mut Dav1dFrameContext, sby: i32) {
    // SAFETY: caller provides valid frame context and in-range superblock row `sby`.
    unsafe { filter_sbrow_generic::<u16>(f, sby) }
}

pub(crate) unsafe extern "C" fn dav1d_backup_ipred_edge_8bpc(t: *mut Dav1dTaskContext) {
    // SAFETY: caller provides valid tile task context at end of a superblock row.
    unsafe { backup_ipred_edge_generic::<u8>(t) }
}

pub(crate) unsafe extern "C" fn dav1d_backup_ipred_edge_16bpc(t: *mut Dav1dTaskContext) {
    // SAFETY: caller provides valid tile task context at end of a superblock row.
    unsafe { backup_ipred_edge_generic::<u16>(t) }
}

pub(crate) unsafe extern "C" fn dav1d_copy_pal_block_y_8bpc(
    t: *mut Dav1dTaskContext,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
) {
    // SAFETY: caller provides valid tile task context and in-bounds 4x4 block extents.
    unsafe { copy_pal_block_y_generic::<u8>(t, bx4, by4, bw4, bh4) }
}

pub(crate) unsafe extern "C" fn dav1d_copy_pal_block_y_16bpc(
    t: *mut Dav1dTaskContext,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
) {
    // SAFETY: caller provides valid tile task context and in-bounds 4x4 block extents.
    unsafe { copy_pal_block_y_generic::<u16>(t, bx4, by4, bw4, bh4) }
}

pub(crate) unsafe extern "C" fn dav1d_copy_pal_block_uv_8bpc(
    t: *mut Dav1dTaskContext,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
) {
    // SAFETY: caller provides valid tile task context and in-bounds 4x4 block extents.
    unsafe { copy_pal_block_uv_generic::<u8>(t, bx4, by4, bw4, bh4) }
}

pub(crate) unsafe extern "C" fn dav1d_copy_pal_block_uv_16bpc(
    t: *mut Dav1dTaskContext,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
) {
    // SAFETY: caller provides valid tile task context and in-bounds 4x4 block extents.
    unsafe { copy_pal_block_uv_generic::<u16>(t, bx4, by4, bw4, bh4) }
}

pub(crate) unsafe extern "C" fn dav1d_read_pal_plane_8bpc(
    t: *mut Dav1dTaskContext,
    b: *mut Av1Block,
    pl: i32,
    sz_ctx: i32,
    bx4: i32,
    by4: i32,
) {
    // SAFETY: caller provides valid tile task context and mutable block header.
    unsafe { read_pal_plane_generic::<u8>(t, b, pl, sz_ctx, bx4, by4) }
}

pub(crate) unsafe extern "C" fn dav1d_read_pal_plane_16bpc(
    t: *mut Dav1dTaskContext,
    b: *mut Av1Block,
    pl: i32,
    sz_ctx: i32,
    bx4: i32,
    by4: i32,
) {
    // SAFETY: caller provides valid tile task context and mutable block header.
    unsafe { read_pal_plane_generic::<u16>(t, b, pl, sz_ctx, bx4, by4) }
}

pub(crate) unsafe extern "C" fn dav1d_read_pal_uv_8bpc(
    t: *mut Dav1dTaskContext,
    b: *mut Av1Block,
    sz_ctx: i32,
    bx4: i32,
    by4: i32,
) {
    // SAFETY: caller provides valid tile task context and mutable block header.
    unsafe { read_pal_uv_generic::<u8>(t, b, sz_ctx, bx4, by4) }
}

pub(crate) unsafe extern "C" fn dav1d_read_pal_uv_16bpc(
    t: *mut Dav1dTaskContext,
    b: *mut Av1Block,
    sz_ctx: i32,
    bx4: i32,
    by4: i32,
) {
    // SAFETY: caller provides valid tile task context and mutable block header.
    unsafe { read_pal_uv_generic::<u16>(t, b, sz_ctx, bx4, by4) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_backup_edge_target_handles_positive_and_negative_strides_8bpc_and_16bpc() {
        fn check<P: DspReconPixel>(negative_stride: bool) {
            let w_y = 64usize;
            let h_y = 64usize;
            let w_uv = 32usize;
            let h_uv = 32usize;

            let mut y_buf = vec![P::ZERO; w_y * h_y];
            let mut u_buf = vec![P::ZERO; w_uv * h_uv];
            let mut v_buf = vec![P::ZERO; w_uv * h_uv];

            let (y_origin, y_stride) = if negative_stride {
                ((h_y - 1) * w_y, -(w_y as isize))
            } else {
                (0, w_y as isize)
            };
            let (uv_origin, uv_stride) = if negative_stride {
                ((h_uv - 1) * w_uv, -(w_uv as isize))
            } else {
                (0, w_uv as isize)
            };

            for r in 0..h_y {
                for c in 0..w_y {
                    let idx = (y_origin as isize + r as isize * y_stride + c as isize) as usize;
                    y_buf[idx] = P::from_i32((r * 5 + c) as i32 & 0xff);
                }
            }
            for r in 0..h_uv {
                for c in 0..w_uv {
                    let idx = (uv_origin as isize + r as isize * uv_stride + c as isize) as usize;
                    u_buf[idx] = P::from_i32((70 + r * 3 + c) as i32 & 0xff);
                    v_buf[idx] = P::from_i32((140 + r * 3 + c) as i32 & 0xff);
                }
            }

            let mut edge_y = vec![P::ZERO; 256];
            let mut edge_u = vec![P::ZERO; 256];
            let mut edge_v = vec![P::ZERO; 256];

            // SAFETY: origins point to row 0 (positive stride) or the last row
            // (negative stride) of owned `Vec`s; edge buffers are distinct.
            let mut target = unsafe {
                RawBackupEdgeTarget::<P> {
                    cur_data: [
                        y_buf.as_ptr().add(y_origin),
                        u_buf.as_ptr().add(uv_origin),
                        v_buf.as_ptr().add(uv_origin),
                    ],
                    px_stride: [y_stride, uv_stride],
                    ipred_edge: [
                        edge_y.as_mut_ptr(),
                        edge_u.as_mut_ptr(),
                        edge_v.as_mut_ptr(),
                    ],
                }
            };

            let cfg = BackupIpredEdgeConfig {
                by: 0,
                sb_shift: 4,
                sb_step: 16,
                sb128w: 1,
                tiling_col_start: 2,
                tiling_col_end: 10,
                layout: DAV1D_PIXEL_LAYOUT_I420,
            };
            recon::backup_ipred_edge(&mut target, &cfg);

            for c in 8..40usize {
                assert_eq!(edge_y[c], P::from_i32((63 * 5 + c) as i32 & 0xff));
            }
            for c in 4..20usize {
                assert_eq!(edge_u[c], P::from_i32((70 + 31 * 3 + c) as i32 & 0xff));
                assert_eq!(edge_v[c], P::from_i32((140 + 31 * 3 + c) as i32 & 0xff));
            }
        }

        for neg in [false, true] {
            check::<u8>(neg);
            check::<u16>(neg);
        }
    }

    #[test]
    fn concurrent_sb64_tiles_sharing_block_context_are_race_free() {
        use core::cell::UnsafeCell;
        use core::mem::MaybeUninit;
        use std::sync::Barrier;

        use crate::common::cdf::{
            dav1d_cdf_thread_copy, dav1d_cdf_thread_init_static, CdfThreadContext,
        };
        use crate::common::msac::dav1d_msac_init;
        use crate::types::{BS_16x16, BS_8x8, Dav1dFrameHeader, DCT_DCT, TX_16X16, TX_4X4, TX_8X8};

        struct SharedBlockCtx(UnsafeCell<BlockContext>);
        // SAFETY: Two SB64 tile workers share one 128-px `BlockContext` only on
        // disjoint column halves (`0..16` vs `16..32`).
        unsafe impl Sync for SharedBlockCtx {}

        struct SendFramePtr(*const Dav1dFrameContext);
        // SAFETY: Only immutable `frame_hdr` and `qm` fields are read concurrently.
        unsafe impl Sync for SendFramePtr {}
        // SAFETY: Only immutable `frame_hdr` and `qm` fields are read concurrently.
        unsafe impl Send for SendFramePtr {}

        // SAFETY: `BlockContext` is a plain-old-data C struct.
        let shared_a = SharedBlockCtx(UnsafeCell::new(unsafe {
            MaybeUninit::<BlockContext>::zeroed().assume_init()
        }));
        // SAFETY: `Dav1dFrameHeader` is a plain-old-data C struct.
        let mut frame_hdr =
            Box::new(unsafe { MaybeUninit::<Dav1dFrameHeader>::zeroed().assume_init() });
        frame_hdr.segmentation.qidx[0] = 128;

        // Keep `Dav1dFrameContext` in `MaybeUninit` because `rf: RefMvsFrame` contains
        // a `Vec` that must not be zero-initialized; only initialize the fields read by
        // `RawReconBackend::decode_coefs`.
        let mut f_storage = Box::new(MaybeUninit::<Dav1dFrameContext>::zeroed());
        let f_ptr = f_storage.as_mut_ptr();
        // SAFETY: initializes only `frame_hdr` and `qm` via raw field pointers.
        unsafe {
            (&raw mut (*f_ptr).frame_hdr).write(&raw mut *frame_hdr);
            (&raw mut (*f_ptr).qm).write([[None; 3]; 19]);
        }
        let shared_f = SendFramePtr(f_ptr.cast_const());

        let mut static_cdf = CdfThreadContext::EMPTY;
        dav1d_cdf_thread_init_static(&mut static_cdf, 128);
        let barrier = Barrier::new(2);
        let bitstream = [0x5au8; 256];

        std::thread::scope(|s| {
            let shared_a_ref = &shared_a;
            let shared_f_ref = &shared_f;
            let static_cdf_ref = &static_cdf;
            let barrier_ref = &barrier;
            let bitstream_ref = &bitstream;

            let spawn_tile = |tile_half: usize| {
                s.spawn(move || {
                    let a_off_y = tile_half * 16; // 0 or 16
                    let a_off_uv = tile_half * 16; // 0 or 16 (I444)
                    let val_y = if tile_half == 0 { 0x11u8 } else { 0x22u8 };
                    let val_u = if tile_half == 0 { 0x33u8 } else { 0x44u8 };
                    let val_v = if tile_half == 0 { 0x55u8 } else { 0x66u8 };

                    // SAFETY: `Dav1dTaskContext` and `Dav1dTileState` contain only
                    // POD integers, arrays, and raw pointers.
                    // SAFETY: `Dav1dTaskContext` is a POD struct for thread-local scratch.
                    let mut task_ctx = Box::new(unsafe {
                        MaybeUninit::<Dav1dTaskContext>::zeroed().assume_init()
                    });
                    // SAFETY: `Dav1dTileState` is a POD struct for thread-local tile state.
                    let mut tile_state =
                        Box::new(unsafe { MaybeUninit::<Dav1dTileState>::zeroed().assume_init() });
                    dav1d_cdf_thread_copy(&mut tile_state.cdf, static_cdf_ref);
                    tile_state.dqmem[0] = [[16, 16]; 3];
                    tile_state.dq = tile_state.dqmem.as_ptr();

                    let mut backend = RawReconBackend::<u8> {
                        t: &raw mut *task_ctx,
                        ts: &raw mut *tile_state,
                        f: shared_f_ref.0,
                        dsp: core::ptr::null(),
                        cur_data: [core::ptr::null_mut(); 3],
                        byte_stride: [0, 0],
                        px_stride: [0, 0],
                        layout: DAV1D_PIXEL_LAYOUT_I444,
                        ss_ver: 0,
                        ss_hor: 0,
                        bpc: 8,
                        bitdepth_max: 255,
                        sb_step: 16,
                        sb_shift: 4,
                        sb128w: 1,
                        col_start: (tile_half * 16) as i32,
                        col_end: ((tile_half + 1) * 16) as i32,
                        row_start: 0,
                        row_end: 16,
                        ipred_edge: [core::ptr::null(); 3],
                        a: shared_a_ref.0.get(),
                    };

                    barrier_ref.wait();
                    for iter in 0..8usize {
                        // Exercise non-power-of-two and full-half writes on `lcoef` & `ccoef`.
                        backend.fill_lcoef_likely_pow2(a_off_y, 6, 0, 6, val_y);
                        backend.fill_ccoef_likely_pow2(0, a_off_uv, 6, 0, 6, val_u);
                        backend.fill_ccoef_likely_pow2(1, a_off_uv, 6, 0, 6, val_v);

                        backend.fill_lcoef_pow2(a_off_y, 4, 0, 4, val_y);
                        backend.fill_ccoef_pow2(0, a_off_uv, 4, 0, 4, val_u);
                        backend.fill_ccoef_pow2(1, a_off_uv, 4, 0, 4, val_v);

                        // Reset MSAC and exercise `decode_coefs` above-context reads on
                        // luma (`TX_16X16`, width 4) and chroma (`TX_8X8` / `TX_4X4`).
                        // SAFETY: `backend.ts` is exclusively owned by this thread.
                        unsafe {
                            dav1d_msac_init(&mut (*backend.ts).msac, bitstream_ref, false);
                        }
                        let mut txtp = DCT_DCT;
                        let mut cf_ctx = 0;
                        let _ = backend.decode_coefs(
                            0,
                            a_off_y + (iter & 3) * 4,
                            0,
                            TX_16X16,
                            BS_16x16,
                            CoefBlockPred::Inter,
                            0,
                            &mut txtp,
                            &mut cf_ctx,
                        );
                        let _ = backend.decode_coefs(
                            1,
                            a_off_uv + (iter & 3) * 2,
                            0,
                            TX_8X8,
                            BS_8x8,
                            CoefBlockPred::Inter,
                            0,
                            &mut txtp,
                            &mut cf_ctx,
                        );
                        let _ = backend.decode_coefs(
                            2,
                            a_off_uv + (iter & 7),
                            0,
                            TX_4X4,
                            BS_8x8,
                            CoefBlockPred::Inter,
                            0,
                            &mut txtp,
                            &mut cf_ctx,
                        );
                    }
                })
            };

            let h0 = spawn_tile(0);
            let h1 = spawn_tile(1);
            h0.join().expect("tile 0 worker succeeded");
            h1.join().expect("tile 1 worker succeeded");
        });

        // SAFETY: both threads have joined; verify each half retained its values.
        let final_a = unsafe { &*shared_a.0.get() };
        assert_eq!(&final_a.lcoef[0..16], &[0x11u8; 16]);
        assert_eq!(&final_a.lcoef[16..32], &[0x22u8; 16]);
        assert_eq!(&final_a.ccoef[0][0..16], &[0x33u8; 16]);
        assert_eq!(&final_a.ccoef[0][16..32], &[0x44u8; 16]);
        assert_eq!(&final_a.ccoef[1][0..16], &[0x55u8; 16]);
        assert_eq!(&final_a.ccoef[1][16..32], &[0x66u8; 16]);
    }
}
