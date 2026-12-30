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

//! Safe, bit-depth-generic single-pass block reconstruction, superblock-row
//! filter orchestration, intra-edge backup, and palette decoding.
//!
//! Replaces both `b8/recon_tmpl.rs` and `b16/recon_tmpl.rs` (ported from
//! upstream `src/recon_tmpl.c`). All reconstruction control flow, subsampling
//! geometry, coordinate math, OBMC/warp/compound/CfL/palette orchestration, and
//! superblock-row filter scheduling live here under `#![forbid(unsafe_code)]`.
//! Thin C-ABI boundary adapters that project raw `Dav1dTaskContext` /
//! `Dav1dFrameContext` fields and call `f.dsp.*` tables live in
//! [`crate::recon_dsp`].

#![forbid(unsafe_code)]

use crate::common::coefs::{Coef, CoefBlockPred};
use crate::common::tables::{dav1d_block_dimensions, dav1d_filter_2d, dav1d_txfm_dimensions};
use crate::common::wedge::{ii_mask, wedge_mask};
use crate::types::{
    mv, refmvs_block, BlockSize, Dav1dPixelLayout, Dav1dWarpedMotionType, EdgeFlags, Filter2d,
    IntraPredMode, Msac, RectTxfmSize, ScalableMotionParams, TxfmType, ANGLE_SMOOTH_EDGE_FLAG,
    CFL_PRED, DAV1D_INLOOPFILTER_CDEF, DAV1D_INLOOPFILTER_DEBLOCK, DAV1D_INLOOPFILTER_RESTORATION,
    DAV1D_PIXEL_LAYOUT_I400, DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I444,
    DAV1D_WM_TYPE_TRANSLATION, DCT_DCT, DC_PRED, EDGE_I420_LEFT_HAS_BOTTOM,
    EDGE_I420_TOP_HAS_RIGHT, EDGE_I444_LEFT_HAS_BOTTOM, EDGE_I444_TOP_HAS_RIGHT,
    FILTER_2D_BILINEAR, GLOBALMV, GLOBALMV_GLOBALMV, II_SMOOTH_PRED, MM_OBMC, MM_WARP,
    SMOOTH_H_PRED, SMOOTH_PRED, SMOOTH_V_PRED,
};

/// Pixel sample type shared by 8-bit (`u8`) and 10/12-bit (`u16`)
/// reconstruction.
pub(crate) trait ReconPixel:
    Copy + Default + PartialEq + Eq + PartialOrd + Ord + Into<i32> + core::fmt::Debug + 'static
{
    /// Coefficient element type (`i16` for 8-bit, `i32` for 10/12-bit).
    type Coef: Coef;

    /// True for 8-bit (`u8`), false for 10/12-bit (`u16`).
    const IS_8BPC: bool;

    /// `log2(size_of::<Self>())`: `0` for `u8`, `1` for `u16`.
    const SAMPLE_SHIFT: usize;

    /// Zero sample value.
    const ZERO: Self;

    /// Narrows a sample value already clamped to the active bit depth.
    fn from_i32(value: i32) -> Self;

    /// Effective bit depth in bits (`8` for 8-bit, or `frame_bpc` for 10/12-bit).
    #[inline(always)]
    fn bit_depth(frame_bpc: i32) -> i32 {
        if Self::IS_8BPC {
            8
        } else {
            frame_bpc
        }
    }

    /// Converts a signed byte stride into a signed sample stride.
    #[inline(always)]
    fn px_stride(byte_stride: isize) -> isize {
        if Self::IS_8BPC {
            byte_stride
        } else {
            assert_eq!(byte_stride & 1, 0, "odd byte stride for 16-bit plane");
            byte_stride >> 1
        }
    }

    /// Converts a signed sample stride into a signed byte stride.
    #[inline(always)]
    fn byte_stride(px_stride: isize) -> isize {
        px_stride << Self::SAMPLE_SHIFT
    }
}

impl ReconPixel for u8 {
    type Coef = i16;
    const IS_8BPC: bool = true;
    const SAMPLE_SHIFT: usize = 0;
    const ZERO: Self = 0;

    #[inline(always)]
    fn from_i32(value: i32) -> Self {
        value as u8
    }
}

impl ReconPixel for u16 {
    type Coef = i32;
    const IS_8BPC: bool = false;
    const SAMPLE_SHIFT: usize = 1;
    const ZERO: Self = 0;

    #[inline(always)]
    fn from_i32(value: i32) -> Self {
        value as u16
    }
}

#[inline(always)]
fn ulog2(v: u32) -> i32 {
    31 ^ (v.leading_zeros() as i32)
}

#[inline(always)]
fn apply_sign64(v: i32, s: i64) -> i32 {
    if s < 0 {
        -v
    } else {
        v
    }
}

/// Decodes `n` equiprobable MSAC bits MSB-first.
#[inline]
fn msac_decode_bools(s: &mut Msac<'_>, mut n: u32) -> u32 {
    let mut v: u32 = 0;
    while n != 0 {
        n -= 1;
        v = (v << 1) | crate::simd::msac::dav1d_msac_decode_bool_equi(s);
    }
    v
}

/// Returns `ANGLE_SMOOTH_EDGE_FLAG` if a luma neighbor is intra-coded with a
/// smooth mode (`SMOOTH_PRED`, `SMOOTH_H_PRED`, or `SMOOTH_V_PRED`).
#[inline(always)]
pub(crate) fn sm_flag(intra: u8, mode: u8) -> i32 {
    if intra == 0 {
        return 0;
    }
    let m = mode as IntraPredMode;
    if m == SMOOTH_PRED || m == SMOOTH_H_PRED || m == SMOOTH_V_PRED {
        ANGLE_SMOOTH_EDGE_FLAG
    } else {
        0
    }
}

/// Returns `ANGLE_SMOOTH_EDGE_FLAG` if a chroma neighbor uses a smooth mode.
#[inline(always)]
pub(crate) fn sm_uv_flag(uvmode: u8) -> i32 {
    let m = uvmode as IntraPredMode;
    if m == SMOOTH_PRED || m == SMOOTH_H_PRED || m == SMOOTH_V_PRED {
        ANGLE_SMOOTH_EDGE_FLAG
    } else {
        0
    }
}

/// Identifies which reference picture supplies samples to motion compensation
/// or affine warping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefPicId {
    /// Current frame (`f.sr_cur`, used for IntraBC).
    SrCur,
    /// Inter reference picture `f.refp[idx]` (`idx` in `0..7`).
    Ref(usize),
}

/// Dimensions and identity metadata of a reference picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RefPicMeta {
    pub w: i32,
    pub h: i32,
    /// Whether `refp.p.data[0] == f.cur.data[0]` (IntraBC self-reference).
    pub is_cur_data: bool,
}

/// Destination buffer for [`mc`] and [`warp_affine`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum McDst {
    /// Pixel destination in `f.cur.data[plane]` at `(row_px, col_px)`.
    Frame {
        plane: usize,
        row_px: isize,
        col_px: isize,
    },
    /// Pixel destination in `t.scratch.lap` with row width `row_w_px` samples.
    Lap { row_w_px: i32 },
    /// 16-bit intermediate compound buffer `t.scratch.compinter[idx]` (`idx` in `0..2`)
    /// with `i16` stride `stride_i16` (used by `warp8x8t`; `0` for `mct`/`mct_scaled`).
    CompInter { idx: usize, stride_i16: isize },
}

/// Source buffer selected for [`mc`] / [`warp_affine`] after bounds checking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum McRef {
    /// Direct in-bounds reference plane at `(row_px, col_px)`.
    Direct {
        ref_id: RefPicId,
        plane: usize,
        row_px: isize,
        col_px: isize,
    },
    /// Emulated edge buffer `t.scratch.emu_edge` with sample stride `stride_px`
    /// and starting sample offset `off_px`.
    EmuEdge { stride_px: isize, off_px: isize },
}

/// Safe value copy of `Dav1dWarpedMotionParams`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WarpParams {
    pub type_0: Dav1dWarpedMotionType,
    pub matrix: [i32; 6],
    pub abcd: [i16; 4],
}

/// Inter-intra blending mode for a single-reference inter block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InterIntraKind {
    Blend { mode: u8 },
    Wedge { mode: u8, wedge_idx: u8 },
}

/// Compound inter combination mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CompoundKind {
    WeightedAvg,
    Avg,
    Seg { mask_sign: u8 },
    Wedge { mask_sign: u8, wedge_idx: u8 },
    Other,
}

/// Prediction parameters for [`recon_b_inter`], containing only fields
/// initialized for the active prediction branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InterPredKind {
    /// IntraBC (`frame_type & 1 == 0`).
    IntraBc { mv: mv },
    /// Single-reference inter (`comp_type == COMP_INTER_NONE`).
    Single {
        ref_idx: usize,
        mv: mv,
        filter_2d: Filter2d,
        inter_mode: u8,
        motion_mode: u8,
        interintra: Option<InterIntraKind>,
    },
    /// Compound inter (`comp_type != COMP_INTER_NONE`).
    Compound {
        ref_idx: [usize; 2],
        mv: [mv; 2],
        filter_2d: Filter2d,
        inter_mode: u8,
        kind: CompoundKind,
    },
}

/// Residual decoding parameters for a non-skipped inter block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InterResidualParams {
    pub seg_id: usize,
    pub max_ytx: RectTxfmSize,
    pub uvtx: RectTxfmSize,
    pub tx_split: [u16; 2],
}

/// Parameters for one inter block reconstructed by [`recon_b_inter`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InterBlockParams {
    pub pred: InterPredKind,
    /// `None` when `b.skip != 0`.
    pub residual: Option<InterResidualParams>,
}

/// Parameters for one intra block reconstructed by [`recon_b_intra`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IntraBlockParams {
    pub seg_id: usize,
    pub skip: bool,
    pub tx: RectTxfmSize,
    pub uvtx: RectTxfmSize,
    pub y_mode: u8,
    pub uv_mode: u8,
    pub y_angle: i8,
    pub uv_angle: i8,
    pub pal_sz: [u8; 2],
    pub cfl_alpha: [i8; 2],
}

/// Minimal frame-level parameters needed by [`recon_b_intra`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct IntraFrameConfig {
    pub bw: i32,
    pub bh: i32,
    pub layout: Dav1dPixelLayout,
    pub intra_edge_filter: bool,
}

/// Minimal frame- and tile-level parameters needed by [`recon_b_inter`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct InterFrameConfig {
    pub bw: i32,
    pub bh: i32,
    pub cur_w: i32,
    pub cur_h: i32,
    pub layout: Dav1dPixelLayout,
    pub super_res_enabled: bool,
    pub tiling_col_start: i32,
    pub tiling_row_start: i32,
    pub gmv_warp_allowed: [u8; 7],
}

/// DSP, plane, context, and scratch operations invoked by [`recon_b_intra`]
/// and [`recon_b_inter`].
///
/// Implementations in [`crate::recon_dsp`] isolate all raw pointer arithmetic
/// and `f.dsp.*` C-ABI function-pointer calls behind this trait so every line
/// of reconstruction logic in [`crate::recon`] stays `#![forbid(unsafe_code)]`.
#[allow(clippy::too_many_arguments)]
pub(crate) trait ReconBackend<P: ReconPixel> {
    fn ref_pic_meta(&self, ref_id: RefPicId) -> RefPicMeta;
    fn svc(&self, ref_idx: usize) -> [ScalableMotionParams; 2];
    fn jnt_weight(&self, ref0: usize, ref1: usize) -> i32;
    fn refmvs_block(&self, row_slot: usize, col: i32) -> refmvs_block;
    fn a_filter(&self, dir: usize, idx: usize) -> u8;
    fn l_filter(&self, dir: usize, idx: usize) -> u8;
    fn a_intra_mode(&self, idx: usize) -> (u8, u8);
    fn l_intra_mode(&self, idx: usize) -> (u8, u8);
    fn a_uvmode(&self, idx: usize) -> u8;
    fn l_uvmode(&self, idx: usize) -> u8;
    fn local_warpmv(&self) -> WarpParams;
    fn global_warpmv(&self, ref_idx: usize) -> WarpParams;
    fn tl_4x4_filter(&self) -> Filter2d;
    fn set_tl_4x4_filter(&mut self, filter: Filter2d);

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
    );

    fn mc(
        &mut self,
        dst: McDst,
        ref_src: McRef,
        filter_2d: Filter2d,
        w: i32,
        h: i32,
        mx: i32,
        my: i32,
    );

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
    );

    fn warp8x8(
        &mut self,
        dst: McDst,
        y_px: isize,
        x_px: isize,
        ref_src: McRef,
        abcd: &[i16; 4],
        mx: i32,
        my: i32,
    );

    fn blend(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32, mask: &[u8]);
    fn blend_h(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32);
    fn blend_v(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32);

    fn avg(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32);
    fn w_avg(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32, weight: i32);
    fn w_mask(
        &mut self,
        chr_layout_idx: usize,
        row_px: isize,
        col_px: isize,
        w: i32,
        h: i32,
        mask_sign: u8,
    );
    fn mask_slice(
        &mut self,
        plane: usize,
        row_px: isize,
        col_px: isize,
        w: i32,
        h: i32,
        mask_sign: u8,
        mask: &[u8],
    );
    fn mask_seg(
        &mut self,
        plane: usize,
        row_px: isize,
        col_px: isize,
        w: i32,
        h: i32,
        mask_sign: u8,
    );

    fn pal_pred(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32);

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
        angle: i32,
        flags: i32,
        max_w: i32,
        max_h: i32,
        have_edge_filter: bool,
    );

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
    );

    fn cfl_ac(
        &mut self,
        y_row_px: isize,
        y_col_px: isize,
        w_pad: i32,
        h_pad: i32,
        cw: i32,
        ch: i32,
    );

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
    );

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
    ) -> i32;

    fn fill_lcoef_likely_pow2(
        &mut self,
        a_off: usize,
        a_len: usize,
        l_off: usize,
        l_len: usize,
        val: u8,
    );
    fn fill_lcoef_pow2(
        &mut self,
        a_off: usize,
        a_log2: usize,
        l_off: usize,
        l_log2: usize,
        val: u8,
    );
    fn fill_ccoef_likely_pow2(
        &mut self,
        uv_pl: usize,
        a_off: usize,
        a_len: usize,
        l_off: usize,
        l_len: usize,
        val: u8,
    );
    fn fill_ccoef_pow2(
        &mut self,
        uv_pl: usize,
        a_off: usize,
        a_log2: usize,
        l_off: usize,
        l_log2: usize,
        val: u8,
    );

    fn fill_txtp_map(&mut self, bx4: usize, by4: usize, lw: u8, txh: usize, txtp: u8);
    fn txtp_map_get(&self, idx: usize) -> u8;

    fn itxfm_add(
        &mut self,
        plane: usize,
        row_px: isize,
        col_px: isize,
        tx: RectTxfmSize,
        txtp: TxfmType,
        eob: i32,
    );
}

/// Recursively reads and applies luma transform coefficients for a variable-TX
/// inter block (`read_coef_tree` in `recon_tmpl.c`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn read_coef_tree<P: ReconPixel, B: ReconBackend<P>>(
    backend: &mut B,
    cfg: &InterFrameConfig,
    bs: BlockSize,
    seg_id: usize,
    ytx: RectTxfmSize,
    depth: usize,
    tx_split: &[u16; 2],
    x_off: i32,
    y_off: i32,
    bx: i32,
    by: i32,
) {
    let t_dim = &dav1d_txfm_dimensions[ytx as usize];
    let txw = i32::from(t_dim.w);
    let txh = i32::from(t_dim.h);

    if depth < 2
        && tx_split[depth] != 0
        && (i32::from(tx_split[depth]) & (1 << (y_off * 4 + x_off))) != 0
    {
        let sub = RectTxfmSize::from(t_dim.sub);
        let sub_t_dim = &dav1d_txfm_dimensions[sub as usize];
        let txsw = i32::from(sub_t_dim.w);
        let txsh = i32::from(sub_t_dim.h);

        read_coef_tree(
            backend,
            cfg,
            bs,
            seg_id,
            sub,
            depth + 1,
            tx_split,
            x_off * 2,
            y_off * 2,
            bx,
            by,
        );
        if txw >= txh && bx + txsw < cfg.bw {
            read_coef_tree(
                backend,
                cfg,
                bs,
                seg_id,
                sub,
                depth + 1,
                tx_split,
                x_off * 2 + 1,
                y_off * 2,
                bx + txsw,
                by,
            );
        }
        if txh >= txw && by + txsh < cfg.bh {
            read_coef_tree(
                backend,
                cfg,
                bs,
                seg_id,
                sub,
                depth + 1,
                tx_split,
                x_off * 2,
                y_off * 2 + 1,
                bx,
                by + txsh,
            );
            if txw >= txh && bx + txsw < cfg.bw {
                read_coef_tree(
                    backend,
                    cfg,
                    bs,
                    seg_id,
                    sub,
                    depth + 1,
                    tx_split,
                    x_off * 2 + 1,
                    y_off * 2 + 1,
                    bx + txsw,
                    by + txsh,
                );
            }
        }
    } else {
        let bx4 = (bx & 31) as usize;
        let by4 = (by & 31) as usize;
        let mut txtp: TxfmType = DCT_DCT;
        let mut cf_ctx: u8 = 0;
        let eob = backend.decode_coefs(
            0,
            bx4,
            by4,
            ytx,
            bs,
            CoefBlockPred::Inter,
            seg_id,
            &mut txtp,
            &mut cf_ctx,
        );
        let cw = txw.min(cfg.bw - bx) as usize;
        let ch = txh.min(cfg.bh - by) as usize;
        backend.fill_lcoef_likely_pow2(bx4, cw, by4, ch, cf_ctx);
        backend.fill_txtp_map(bx4, by4, t_dim.lw, txh as usize, txtp as u8);
        if eob >= 0 {
            backend.itxfm_add(0, (by * 4) as isize, (bx * 4) as isize, ytx, txtp, eob);
        }
    }
}

/// Runs unscaled or scaled motion compensation with automatic edge emulation
/// (`mc` in `recon_tmpl.c`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn mc<P: ReconPixel, B: ReconBackend<P>>(
    backend: &mut B,
    cfg: &InterFrameConfig,
    dst: McDst,
    bw4: i32,
    bh4: i32,
    bx: i32,
    by: i32,
    pl: usize,
    mv_val: mv,
    ref_id: RefPicId,
    refidx: usize,
    filter_2d: Filter2d,
) {
    let ss_ver = i32::from(pl != 0 && cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(pl != 0 && cfg.layout != DAV1D_PIXEL_LAYOUT_I444);
    let h_mul = 4 >> ss_hor;
    let v_mul = 4 >> ss_ver;
    let mvx = i32::from(mv_val.x());
    let mvy = i32::from(mv_val.y());
    let mx = mvx & (15 >> i32::from(ss_hor == 0));
    let my = mvy & (15 >> i32::from(ss_ver == 0));

    let ref_meta = backend.ref_pic_meta(ref_id);
    if ref_meta.w == cfg.cur_w && ref_meta.h == cfg.cur_h {
        let dx = bx * h_mul + (mvx >> (3 + ss_hor));
        let dy = by * v_mul + (mvy >> (3 + ss_ver));
        let (w, h) = if !ref_meta.is_cur_data {
            (
                (cfg.cur_w + ss_hor) >> ss_hor,
                (cfg.cur_h + ss_ver) >> ss_ver,
            )
        } else {
            ((cfg.bw * 4) >> ss_hor, (cfg.bh * 4) >> ss_ver)
        };
        let mx_nz = i32::from(mx != 0);
        let my_nz = i32::from(my != 0);
        let ref_src = if dx < mx_nz * 3
            || dy < my_nz * 3
            || dx + bw4 * h_mul + mx_nz * 4 > w
            || dy + bh4 * v_mul + my_nz * 4 > h
        {
            backend.emu_edge(
                (bw4 * h_mul + mx_nz * 7) as isize,
                (bh4 * v_mul + my_nz * 7) as isize,
                w as isize,
                h as isize,
                (dx - mx_nz * 3) as isize,
                (dy - my_nz * 3) as isize,
                192,
                ref_id,
                pl,
            );
            McRef::EmuEdge {
                stride_px: 192,
                off_px: (192 * my_nz * 3 + mx_nz * 3) as isize,
            }
        } else {
            McRef::Direct {
                ref_id,
                plane: pl,
                row_px: dy as isize,
                col_px: dx as isize,
            }
        };
        backend.mc(
            dst,
            ref_src,
            filter_2d,
            bw4 * h_mul,
            bh4 * v_mul,
            mx << i32::from(ss_hor == 0),
            my << i32::from(ss_ver == 0),
        );
    } else {
        debug_assert_ne!(ref_id, RefPicId::SrCur);
        let svc = backend.svc(refidx);
        let orig_pos_y = (by * v_mul << 4) + mvy * (1 << i32::from(ss_ver == 0));
        let orig_pos_x = (bx * h_mul << 4) + mvx * (1 << i32::from(ss_hor == 0));

        let tmp_x = i64::from(orig_pos_x) * i64::from(svc[0].scale)
            + i64::from((svc[0].scale - 0x4000) * 8);
        let pos_x = apply_sign64(((tmp_x.unsigned_abs() + 128) >> 8) as i32, tmp_x) + 32;

        let tmp_y = i64::from(orig_pos_y) * i64::from(svc[1].scale)
            + i64::from((svc[1].scale - 0x4000) * 8);
        let pos_y = apply_sign64(((tmp_y.unsigned_abs() + 128) >> 8) as i32, tmp_y) + 32;

        let left = pos_x >> 10;
        let top = pos_y >> 10;
        let right = ((pos_x + (bw4 * h_mul - 1) * svc[0].step) >> 10) + 1;
        let bottom = ((pos_y + (bh4 * v_mul - 1) * svc[1].step) >> 10) + 1;

        let w = (ref_meta.w + ss_hor) >> ss_hor;
        let h = (ref_meta.h + ss_ver) >> ss_ver;
        let ref_src = if left < 3 || top < 3 || right + 4 > w || bottom + 4 > h {
            backend.emu_edge(
                (right - left + 7) as isize,
                (bottom - top + 7) as isize,
                w as isize,
                h as isize,
                (left - 3) as isize,
                (top - 3) as isize,
                320,
                ref_id,
                pl,
            );
            McRef::EmuEdge {
                stride_px: 320,
                off_px: 320 * 3 + 3,
            }
        } else {
            McRef::Direct {
                ref_id,
                plane: pl,
                row_px: top as isize,
                col_px: left as isize,
            }
        };
        backend.mc_scaled(
            dst,
            ref_src,
            filter_2d,
            bw4 * h_mul,
            bh4 * v_mul,
            pos_x & 0x3ff,
            pos_y & 0x3ff,
            svc[0].step,
            svc[1].step,
        );
    }
}

/// Overlapped block motion compensation (`obmc` in `recon_tmpl.c`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn obmc<P: ReconPixel, B: ReconBackend<P>>(
    backend: &mut B,
    cfg: &InterFrameConfig,
    dst_row_px: isize,
    dst_col_px: isize,
    b_dim: &[u8; 4],
    pl: usize,
    bx: i32,
    by: i32,
    bx4: i32,
    by4: i32,
    w4: i32,
    h4: i32,
) {
    debug_assert!((bx & 1) == 0 && (by & 1) == 0);
    let r_base = ((by & 31) + 5) as usize;
    let ss_ver = i32::from(pl != 0 && cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(pl != 0 && cfg.layout != DAV1D_PIXEL_LAYOUT_I444);
    let h_mul = 4 >> ss_hor;
    let v_mul = 4 >> ss_ver;

    if by > cfg.tiling_row_start
        && (pl == 0 || i32::from(b_dim[0]) * h_mul + i32::from(b_dim[1]) * v_mul >= 16)
    {
        let mut i = 0;
        let mut x = 0;
        let max_i = i32::from(b_dim[2]).min(4);
        while x < w4 && i < max_i {
            let a_r = backend.refmvs_block(r_base - 1, bx + x + 1);
            let a_b_dim = &dav1d_block_dimensions[a_r.bs as usize];
            let step4 = i32::from(a_b_dim[0]).clamp(2, 16);
            if a_r.ref_0.ref_0[0] > 0 {
                let ow4 = step4.min(i32::from(b_dim[0]));
                let oh4 = i32::from(b_dim[1]).min(16) >> 1;
                let refidx = (a_r.ref_0.ref_0[0] - 1) as usize;
                let fidx = (bx4 + x + 1) as usize;
                let filter_2d = Filter2d::from(
                    dav1d_filter_2d[backend.a_filter(1, fidx) as usize]
                        [backend.a_filter(0, fidx) as usize],
                );
                mc(
                    backend,
                    cfg,
                    McDst::Lap {
                        row_w_px: ow4 * h_mul,
                    },
                    ow4,
                    (oh4 * 3 + 3) >> 2,
                    bx + x,
                    by,
                    pl,
                    a_r.mv.mv[0],
                    RefPicId::Ref(refidx),
                    refidx,
                    filter_2d,
                );
                backend.blend_h(
                    pl,
                    dst_row_px,
                    dst_col_px + (x * h_mul) as isize,
                    h_mul * ow4,
                    v_mul * oh4,
                );
                i += 1;
            }
            x += step4;
        }
    }

    if bx > cfg.tiling_col_start {
        let mut i = 0;
        let mut y = 0;
        let max_i = i32::from(b_dim[3]).min(4);
        while y < h4 && i < max_i {
            let l_r = backend.refmvs_block(r_base + (y + 1) as usize, bx - 1);
            let l_b_dim = &dav1d_block_dimensions[l_r.bs as usize];
            let step4 = i32::from(l_b_dim[1]).clamp(2, 16);
            if l_r.ref_0.ref_0[0] > 0 {
                let ow4 = i32::from(b_dim[0]).min(16) >> 1;
                let oh4 = step4.min(i32::from(b_dim[1]));
                let refidx = (l_r.ref_0.ref_0[0] - 1) as usize;
                let fidx = (by4 + y + 1) as usize;
                let filter_2d = Filter2d::from(
                    dav1d_filter_2d[backend.l_filter(1, fidx) as usize]
                        [backend.l_filter(0, fidx) as usize],
                );
                mc(
                    backend,
                    cfg,
                    McDst::Lap {
                        row_w_px: h_mul * ow4,
                    },
                    ow4,
                    oh4,
                    bx,
                    by + y,
                    pl,
                    l_r.mv.mv[0],
                    RefPicId::Ref(refidx),
                    refidx,
                    filter_2d,
                );
                backend.blend_v(
                    pl,
                    dst_row_px + (y * v_mul) as isize,
                    dst_col_px,
                    h_mul * ow4,
                    v_mul * oh4,
                );
                i += 1;
            }
            y += step4;
        }
    }
}

/// 8x8-tiled affine warped motion prediction (`warp_affine` in `recon_tmpl.c`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn warp_affine<P: ReconPixel, B: ReconBackend<P>>(
    backend: &mut B,
    cfg: &InterFrameConfig,
    dst: McDst,
    b_dim: &[u8; 4],
    pl: usize,
    bx: i32,
    by: i32,
    ref_id: RefPicId,
    wmp: &WarpParams,
) {
    let ss_ver = i32::from(pl != 0 && cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(pl != 0 && cfg.layout != DAV1D_PIXEL_LAYOUT_I444);
    let h_mul = 4 >> ss_hor;
    let v_mul = 4 >> ss_ver;
    let blk_w = i32::from(b_dim[0]) * h_mul;
    let blk_h = i32::from(b_dim[1]) * v_mul;
    debug_assert!((blk_w & 7) == 0 && (blk_h & 7) == 0);

    let ref_meta = backend.ref_pic_meta(ref_id);
    let width = (ref_meta.w + ss_hor) >> ss_hor;
    let height = (ref_meta.h + ss_ver) >> ss_ver;
    let mat = wmp.matrix;
    let abcd = wmp.abcd;

    let mut y = 0;
    while y < blk_h {
        let src_y = by * 4 + ((y + 4) << ss_ver);
        let mat3_y = i64::from(mat[3]) * i64::from(src_y) + i64::from(mat[0]);
        let mat5_y = i64::from(mat[5]) * i64::from(src_y) + i64::from(mat[1]);
        let mut x = 0;
        while x < blk_w {
            let src_x = bx * 4 + ((x + 4) << ss_hor);
            let mvx = (i64::from(mat[2]) * i64::from(src_x) + mat3_y) >> ss_hor;
            let mvy = (i64::from(mat[4]) * i64::from(src_x) + mat5_y) >> ss_ver;
            let dx = (mvx >> 16) as i32 - 4;
            let mx =
                ((mvx as i32 & 0xffff) - i32::from(abcd[0]) * 4 - i32::from(abcd[1]) * 7) & !0x3f;
            let dy = (mvy >> 16) as i32 - 4;
            let my =
                ((mvy as i32 & 0xffff) - i32::from(abcd[2]) * 4 - i32::from(abcd[3]) * 4) & !0x3f;

            let ref_src = if dx < 3 || dx + 8 + 4 > width || dy < 3 || dy + 8 + 4 > height {
                backend.emu_edge(
                    15,
                    15,
                    width as isize,
                    height as isize,
                    (dx - 3) as isize,
                    (dy - 3) as isize,
                    32,
                    ref_id,
                    pl,
                );
                McRef::EmuEdge {
                    stride_px: 32,
                    off_px: 32 * 3 + 3,
                }
            } else {
                McRef::Direct {
                    ref_id,
                    plane: pl,
                    row_px: dy as isize,
                    col_px: dx as isize,
                }
            };

            backend.warp8x8(dst, y as isize, x as isize, ref_src, &abcd, mx, my);
            x += 8;
        }
        y += 8;
    }
}

/// Reconstructs one intra block (`dav1d_recon_b_intra_*` in `recon_tmpl.c`).
pub(crate) fn recon_b_intra<P: ReconPixel, B: ReconBackend<P>>(
    backend: &mut B,
    cfg: &IntraFrameConfig,
    bx: i32,
    by: i32,
    bs: BlockSize,
    intra_edge_flags: EdgeFlags,
    b: &IntraBlockParams,
) {
    let bx4 = bx & 31;
    let by4 = by & 31;
    let ss_ver = i32::from(cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(cfg.layout != DAV1D_PIXEL_LAYOUT_I444);
    let cbx4 = bx4 >> ss_hor;
    let cby4 = by4 >> ss_ver;
    let b_dim = &dav1d_block_dimensions[bs as usize];
    let bw4 = i32::from(b_dim[0]);
    let bh4 = i32::from(b_dim[1]);
    let w4 = bw4.min(cfg.bw - bx);
    let h4 = bh4.min(cfg.bh - by);
    let cw4 = (w4 + ss_hor) >> ss_hor;
    let ch4 = (h4 + ss_ver) >> ss_ver;
    let has_chroma = cfg.layout != DAV1D_PIXEL_LAYOUT_I400
        && (bw4 > ss_hor || (bx & 1) != 0)
        && (bh4 > ss_ver || (by & 1) != 0);
    let t_dim = &dav1d_txfm_dimensions[b.tx as usize];
    let uv_t_dim = &dav1d_txfm_dimensions[b.uvtx as usize];
    let cbw4 = (bw4 + ss_hor) >> ss_hor;
    let cbh4 = (bh4 + ss_ver) >> ss_ver;
    let intra_edge_filter_flag = i32::from(cfg.intra_edge_filter) << 10;

    let mut init_y = 0;
    while init_y < h4 {
        let sub_h4 = h4.min(16 + init_y);
        let sub_ch4 = ch4.min((init_y + 16) >> ss_ver);
        let mut init_x = 0;
        while init_x < w4 {
            if b.pal_sz[0] != 0 {
                backend.pal_pred(0, (by * 4) as isize, (bx * 4) as isize, bw4 * 4, bh4 * 4);
            }

            let (a_intra, a_mode) = backend.a_intra_mode(bx4 as usize);
            let (l_intra, l_mode) = backend.l_intra_mode(by4 as usize);
            let intra_flags =
                sm_flag(a_intra, a_mode) | sm_flag(l_intra, l_mode) | intra_edge_filter_flag;

            let sb_has_tr = if init_x + 16 < w4 {
                1
            } else if init_y != 0 {
                0
            } else {
                intra_edge_flags & EDGE_I444_TOP_HAS_RIGHT
            };
            let sb_has_bl = if init_x != 0 {
                0
            } else if init_y + 16 < h4 {
                1
            } else {
                intra_edge_flags & EDGE_I444_LEFT_HAS_BOTTOM
            };

            let sub_w4 = w4.min(init_x + 16);
            let mut y = init_y;
            while y < sub_h4 {
                let cur_by = by + y;
                let row_px = (cur_by * 4) as isize;
                let mut x = init_x;
                while x < sub_w4 {
                    let cur_bx = bx + x;
                    let col_px = (cur_bx * 4) as isize;

                    if b.pal_sz[0] == 0 {
                        let mut edge_flags: EdgeFlags = 0;
                        if !((y > init_y || sb_has_tr == 0) && x + i32::from(t_dim.w) >= sub_w4) {
                            edge_flags |= EDGE_I444_TOP_HAS_RIGHT;
                        }
                        if !(x > init_x || (sb_has_bl == 0 && y + i32::from(t_dim.h) >= sub_h4)) {
                            edge_flags |= EDGE_I444_LEFT_HAS_BOTTOM;
                        }
                        backend.intra_pred(
                            0,
                            row_px,
                            col_px,
                            cur_bx,
                            cur_by,
                            i32::from(t_dim.w),
                            i32::from(t_dim.h),
                            edge_flags,
                            IntraPredMode::from(b.y_mode),
                            i32::from(b.y_angle),
                            intra_flags,
                            4 * cfg.bw - 4 * cur_bx,
                            4 * cfg.bh - 4 * cur_by,
                            cfg.intra_edge_filter,
                        );
                    }

                    if !b.skip {
                        let mut txtp: TxfmType = DCT_DCT;
                        let mut cf_ctx: u8 = 0;
                        let eob = backend.decode_coefs(
                            0,
                            (bx4 + x) as usize,
                            (by4 + y) as usize,
                            b.tx,
                            bs,
                            CoefBlockPred::Intra {
                                y_mode: b.y_mode,
                                y_angle: b.y_angle,
                                uv_mode: b.uv_mode,
                            },
                            b.seg_id,
                            &mut txtp,
                            &mut cf_ctx,
                        );
                        let cw = i32::from(t_dim.w).min(cfg.bw - cur_bx) as usize;
                        let ch = i32::from(t_dim.h).min(cfg.bh - cur_by) as usize;
                        backend.fill_lcoef_likely_pow2(
                            (bx4 + x) as usize,
                            cw,
                            (by4 + y) as usize,
                            ch,
                            cf_ctx,
                        );
                        if eob >= 0 {
                            backend.itxfm_add(0, row_px, col_px, b.tx, txtp, eob);
                        }
                    } else {
                        backend.fill_lcoef_pow2(
                            (bx4 + x) as usize,
                            usize::from(t_dim.lw),
                            (by4 + y) as usize,
                            usize::from(t_dim.lh),
                            0x40,
                        );
                    }

                    x += i32::from(t_dim.w);
                }
                y += i32::from(t_dim.h);
            }

            if has_chroma {
                if IntraPredMode::from(b.uv_mode) == CFL_PRED {
                    debug_assert!(init_x == 0 && init_y == 0);
                    let y_row_px = (4 * (by & !ss_ver)) as isize;
                    let y_col_px = (4 * (bx & !ss_hor)) as isize;
                    let uv_row_px = (4 * (by >> ss_ver)) as isize;
                    let uv_col_px = (4 * (bx >> ss_hor)) as isize;
                    let furthest_r =
                        ((cw4 << ss_hor) + i32::from(t_dim.w) - 1) & !(i32::from(t_dim.w) - 1);
                    let furthest_b =
                        ((ch4 << ss_ver) + i32::from(t_dim.h) - 1) & !(i32::from(t_dim.h) - 1);
                    backend.cfl_ac(
                        y_row_px,
                        y_col_px,
                        cbw4 - (furthest_r >> ss_hor),
                        cbh4 - (furthest_b >> ss_ver),
                        cbw4 * 4,
                        cbh4 * 4,
                    );
                    for pl in 0..2 {
                        if b.cfl_alpha[pl] != 0 {
                            backend.cfl_pred(
                                pl,
                                uv_row_px,
                                uv_col_px,
                                bx,
                                by,
                                i32::from(uv_t_dim.w),
                                i32::from(uv_t_dim.h),
                                i32::from(b.cfl_alpha[pl]),
                            );
                        }
                    }
                } else if b.pal_sz[1] != 0 {
                    let uv_row_px = (4 * (by >> ss_ver)) as isize;
                    let uv_col_px = (4 * (bx >> ss_hor)) as isize;
                    backend.pal_pred(1, uv_row_px, uv_col_px, cbw4 * 4, cbh4 * 4);
                    backend.pal_pred(2, uv_row_px, uv_col_px, cbw4 * 4, cbh4 * 4);
                }

                let sm_uv_fl = sm_uv_flag(backend.a_uvmode(cbx4 as usize))
                    | sm_uv_flag(backend.l_uvmode(cby4 as usize));
                let layout_shift = cfg.layout.wrapping_sub(1);
                let uv_sb_has_tr = if ((init_x + 16) >> ss_hor) < cw4 {
                    1
                } else if init_y != 0 {
                    0
                } else {
                    intra_edge_flags & (EDGE_I420_TOP_HAS_RIGHT >> layout_shift)
                };
                let uv_sb_has_bl = if init_x != 0 {
                    0
                } else if ((init_y + 16) >> ss_ver) < ch4 {
                    1
                } else {
                    intra_edge_flags & (EDGE_I420_LEFT_HAS_BOTTOM >> layout_shift)
                };
                let sub_cw4 = cw4.min((init_x + 16) >> ss_hor);

                for pl in 0..2 {
                    let mut y = init_y >> ss_ver;
                    while y < sub_ch4 {
                        let cur_by = by + (y << ss_ver);
                        let uv_row_px = (4 * (cur_by >> ss_ver)) as isize;
                        let mut x = init_x >> ss_hor;
                        while x < sub_cw4 {
                            let cur_bx = bx + (x << ss_hor);
                            let uv_col_px = (4 * (cur_bx >> ss_hor)) as isize;
                            let skip_uv_pred = (IntraPredMode::from(b.uv_mode) == CFL_PRED
                                && b.cfl_alpha[pl] != 0)
                                || b.pal_sz[1] != 0;

                            if !skip_uv_pred {
                                let mut edge_flags: EdgeFlags = 0;
                                if !((y > (init_y >> ss_ver) || uv_sb_has_tr == 0)
                                    && x + i32::from(uv_t_dim.w) >= sub_cw4)
                                {
                                    edge_flags |= EDGE_I444_TOP_HAS_RIGHT;
                                }
                                if !(x > (init_x >> ss_hor)
                                    || (uv_sb_has_bl == 0 && y + i32::from(uv_t_dim.h) >= sub_ch4))
                                {
                                    edge_flags |= EDGE_I444_LEFT_HAS_BOTTOM;
                                }
                                let uv_mode = if IntraPredMode::from(b.uv_mode) == CFL_PRED {
                                    DC_PRED
                                } else {
                                    IntraPredMode::from(b.uv_mode)
                                };
                                let max_w =
                                    (4 * cfg.bw + ss_hor - 4 * (cur_bx & !ss_hor)) >> ss_hor;
                                let max_h =
                                    (4 * cfg.bh + ss_ver - 4 * (cur_by & !ss_ver)) >> ss_ver;
                                backend.intra_pred(
                                    1 + pl,
                                    uv_row_px,
                                    uv_col_px,
                                    cur_bx,
                                    cur_by,
                                    i32::from(uv_t_dim.w),
                                    i32::from(uv_t_dim.h),
                                    edge_flags,
                                    uv_mode,
                                    i32::from(b.uv_angle),
                                    intra_edge_filter_flag | sm_uv_fl,
                                    max_w,
                                    max_h,
                                    cfg.intra_edge_filter,
                                );
                            }

                            if !b.skip {
                                let mut txtp: TxfmType = DCT_DCT;
                                let mut cf_ctx: u8 = 0;
                                let eob = backend.decode_coefs(
                                    1 + pl,
                                    (cbx4 + x) as usize,
                                    (cby4 + y) as usize,
                                    b.uvtx,
                                    bs,
                                    CoefBlockPred::Intra {
                                        y_mode: b.y_mode,
                                        y_angle: b.y_angle,
                                        uv_mode: b.uv_mode,
                                    },
                                    b.seg_id,
                                    &mut txtp,
                                    &mut cf_ctx,
                                );
                                let ctw = i32::from(uv_t_dim.w)
                                    .min((cfg.bw - cur_bx + ss_hor) >> ss_hor)
                                    as usize;
                                let cth = i32::from(uv_t_dim.h)
                                    .min((cfg.bh - cur_by + ss_ver) >> ss_ver)
                                    as usize;
                                backend.fill_ccoef_likely_pow2(
                                    pl,
                                    (cbx4 + x) as usize,
                                    ctw,
                                    (cby4 + y) as usize,
                                    cth,
                                    cf_ctx,
                                );
                                if eob >= 0 {
                                    backend.itxfm_add(
                                        1 + pl,
                                        uv_row_px,
                                        uv_col_px,
                                        b.uvtx,
                                        txtp,
                                        eob,
                                    );
                                }
                            } else {
                                backend.fill_ccoef_pow2(
                                    pl,
                                    (cbx4 + x) as usize,
                                    usize::from(uv_t_dim.lw),
                                    (cby4 + y) as usize,
                                    usize::from(uv_t_dim.lh),
                                    0x40,
                                );
                            }

                            x += i32::from(uv_t_dim.w);
                        }
                        y += i32::from(uv_t_dim.h);
                    }
                }
            }

            init_x += 16;
        }
        init_y += 16;
    }
}

/// Reconstructs one inter (or IntraBC) block (`dav1d_recon_b_inter_*` in
/// `recon_tmpl.c`).
pub(crate) fn recon_b_inter<P: ReconPixel, B: ReconBackend<P>>(
    backend: &mut B,
    cfg: &InterFrameConfig,
    bx: i32,
    by: i32,
    bs: BlockSize,
    b: &InterBlockParams,
) {
    let bx4 = bx & 31;
    let by4 = by & 31;
    let ss_ver = i32::from(cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(cfg.layout != DAV1D_PIXEL_LAYOUT_I444);
    let cbx4 = bx4 >> ss_hor;
    let cby4 = by4 >> ss_ver;
    let b_dim = &dav1d_block_dimensions[bs as usize];
    let bw4 = i32::from(b_dim[0]);
    let bh4 = i32::from(b_dim[1]);
    let w4 = bw4.min(cfg.bw - bx);
    let h4 = bh4.min(cfg.bh - by);
    let has_chroma = cfg.layout != DAV1D_PIXEL_LAYOUT_I400
        && (bw4 > ss_hor || (bx & 1) != 0)
        && (bh4 > ss_ver || (by & 1) != 0);
    let chr_layout_idx = if cfg.layout == DAV1D_PIXEL_LAYOUT_I400 {
        0usize
    } else {
        DAV1D_PIXEL_LAYOUT_I444.wrapping_sub(cfg.layout) as usize
    };
    let cbh4 = (bh4 + ss_ver) >> ss_ver;
    let cbw4 = (bw4 + ss_hor) >> ss_hor;
    let y_row_px = (by * 4) as isize;
    let y_col_px = (bx * 4) as isize;
    let uv_row_px = (4 * (by >> ss_ver)) as isize;
    let uv_col_px = (4 * (bx >> ss_hor)) as isize;

    match b.pred {
        InterPredKind::IntraBc { mv: mv0 } => {
            debug_assert!(!cfg.super_res_enabled);
            mc(
                backend,
                cfg,
                McDst::Frame {
                    plane: 0,
                    row_px: y_row_px,
                    col_px: y_col_px,
                },
                bw4,
                bh4,
                bx,
                by,
                0,
                mv0,
                RefPicId::SrCur,
                0,
                FILTER_2D_BILINEAR,
            );
            if has_chroma {
                let c_bw4 = bw4 << i32::from(bw4 == ss_hor);
                let c_bh4 = bh4 << i32::from(bh4 == ss_ver);
                let c_bx = bx & !ss_hor;
                let c_by = by & !ss_ver;
                for pl in 1..3 {
                    mc(
                        backend,
                        cfg,
                        McDst::Frame {
                            plane: pl,
                            row_px: uv_row_px,
                            col_px: uv_col_px,
                        },
                        c_bw4,
                        c_bh4,
                        c_bx,
                        c_by,
                        pl,
                        mv0,
                        RefPicId::SrCur,
                        0,
                        FILTER_2D_BILINEAR,
                    );
                }
            }
        }
        InterPredKind::Single {
            ref_idx,
            mv: mv0,
            filter_2d,
            inter_mode,
            motion_mode,
            interintra,
        } => {
            let ref_id = RefPicId::Ref(ref_idx);
            let use_global_warp =
                u32::from(inter_mode) == GLOBALMV && cfg.gmv_warp_allowed[ref_idx] != 0;
            let local_wmp = (u32::from(motion_mode) == MM_WARP).then(|| backend.local_warpmv());
            let use_local_warp = local_wmp
                .as_ref()
                .is_some_and(|wmp| wmp.type_0 > DAV1D_WM_TYPE_TRANSLATION);

            if bw4.min(bh4) > 1 && (use_global_warp || use_local_warp) {
                let wmp = if let Some(w) = local_wmp {
                    w
                } else {
                    backend.global_warpmv(ref_idx)
                };
                warp_affine(
                    backend,
                    cfg,
                    McDst::Frame {
                        plane: 0,
                        row_px: y_row_px,
                        col_px: y_col_px,
                    },
                    b_dim,
                    0,
                    bx,
                    by,
                    ref_id,
                    &wmp,
                );
            } else {
                mc(
                    backend,
                    cfg,
                    McDst::Frame {
                        plane: 0,
                        row_px: y_row_px,
                        col_px: y_col_px,
                    },
                    bw4,
                    bh4,
                    bx,
                    by,
                    0,
                    mv0,
                    ref_id,
                    ref_idx,
                    filter_2d,
                );
                if u32::from(motion_mode) == MM_OBMC {
                    obmc(
                        backend, cfg, y_row_px, y_col_px, b_dim, 0, bx, by, bx4, by4, w4, h4,
                    );
                }
            }

            if let Some(ii) = interintra {
                let (ii_mode, mask) = match ii {
                    InterIntraKind::Blend { mode } => (mode, ii_mask(0, bs, usize::from(mode))),
                    InterIntraKind::Wedge { mode, wedge_idx } => {
                        (mode, wedge_mask(0, bs, 0, usize::from(wedge_idx)))
                    }
                };
                let pred_mode = if u32::from(ii_mode) == II_SMOOTH_PRED {
                    SMOOTH_PRED
                } else {
                    IntraPredMode::from(ii_mode)
                };
                backend.interintra_pred(0, y_row_px, y_col_px, bx, by, bw4, bh4, pred_mode);
                backend.blend(0, y_row_px, y_col_px, bw4 * 4, bh4 * 4, mask);
            }

            if has_chroma {
                let mut is_sub8x8 = bw4 == ss_hor || bh4 == ss_ver;
                let r_row0 = ((by & 31) + 5) as usize;
                let r_row_m1 = ((by & 31) + 4) as usize;
                let mut r_left = None;
                let mut r_top = None;
                let mut r_tl = None;
                if is_sub8x8 {
                    debug_assert_eq!(ss_hor, 1);
                    if bw4 == 1 {
                        let blk = backend.refmvs_block(r_row0, bx - 1);
                        is_sub8x8 &= blk.ref_0.ref_0[0] > 0;
                        r_left = Some(blk);
                    }
                    if bh4 == ss_ver {
                        let blk = backend.refmvs_block(r_row_m1, bx);
                        is_sub8x8 &= blk.ref_0.ref_0[0] > 0;
                        r_top = Some(blk);
                    }
                    if bw4 == 1 && bh4 == ss_ver {
                        let blk = backend.refmvs_block(r_row_m1, bx - 1);
                        is_sub8x8 &= blk.ref_0.ref_0[0] > 0;
                        r_tl = Some(blk);
                    }
                }

                if is_sub8x8 {
                    debug_assert_eq!(ss_hor, 1);
                    let mut h_off = 0isize;
                    let mut v_off = 0isize;
                    if let Some(tl_blk) = r_tl {
                        let tl_ref = (tl_blk.ref_0.ref_0[0] - 1) as usize;
                        // Top-left 4x4 uses `t.tl_4x4_filter`, read lazily via a
                        // dedicated helper on `backend`? No — pass via `a_filter`?
                        // Wait: handled cleanly via `tl_4x4_filter` method!
                        let tl_filter = backend.tl_4x4_filter();
                        for pl in 1..3 {
                            mc(
                                backend,
                                cfg,
                                McDst::Frame {
                                    plane: pl,
                                    row_px: uv_row_px,
                                    col_px: uv_col_px,
                                },
                                bw4,
                                bh4,
                                bx - 1,
                                by - 1,
                                pl,
                                tl_blk.mv.mv[0],
                                RefPicId::Ref(tl_ref),
                                tl_ref,
                                tl_filter,
                            );
                        }
                        v_off = 2;
                        h_off = 2;
                    }
                    if let Some(l_blk) = r_left {
                        let l_ref = (l_blk.ref_0.ref_0[0] - 1) as usize;
                        let left_filter_2d = Filter2d::from(
                            dav1d_filter_2d[backend.l_filter(1, by4 as usize) as usize]
                                [backend.l_filter(0, by4 as usize) as usize],
                        );
                        for pl in 1..3 {
                            mc(
                                backend,
                                cfg,
                                McDst::Frame {
                                    plane: pl,
                                    row_px: uv_row_px + v_off,
                                    col_px: uv_col_px,
                                },
                                bw4,
                                bh4,
                                bx - 1,
                                by,
                                pl,
                                l_blk.mv.mv[0],
                                RefPicId::Ref(l_ref),
                                l_ref,
                                left_filter_2d,
                            );
                        }
                        h_off = 2;
                    }
                    if let Some(t_blk) = r_top {
                        let t_ref = (t_blk.ref_0.ref_0[0] - 1) as usize;
                        let top_filter_2d = Filter2d::from(
                            dav1d_filter_2d[backend.a_filter(1, bx4 as usize) as usize]
                                [backend.a_filter(0, bx4 as usize) as usize],
                        );
                        for pl in 1..3 {
                            mc(
                                backend,
                                cfg,
                                McDst::Frame {
                                    plane: pl,
                                    row_px: uv_row_px,
                                    col_px: uv_col_px + h_off,
                                },
                                bw4,
                                bh4,
                                bx,
                                by - 1,
                                pl,
                                t_blk.mv.mv[0],
                                RefPicId::Ref(t_ref),
                                t_ref,
                                top_filter_2d,
                            );
                        }
                        v_off = 2;
                    }
                    for pl in 1..3 {
                        mc(
                            backend,
                            cfg,
                            McDst::Frame {
                                plane: pl,
                                row_px: uv_row_px + v_off,
                                col_px: uv_col_px + h_off,
                            },
                            bw4,
                            bh4,
                            bx,
                            by,
                            pl,
                            mv0,
                            ref_id,
                            ref_idx,
                            filter_2d,
                        );
                    }
                } else {
                    if cbw4.min(cbh4) > 1 && (use_global_warp || use_local_warp) {
                        let wmp = if let Some(w) = local_wmp {
                            w
                        } else {
                            backend.global_warpmv(ref_idx)
                        };
                        for pl in 1..3 {
                            warp_affine(
                                backend,
                                cfg,
                                McDst::Frame {
                                    plane: pl,
                                    row_px: uv_row_px,
                                    col_px: uv_col_px,
                                },
                                b_dim,
                                pl,
                                bx,
                                by,
                                ref_id,
                                &wmp,
                            );
                        }
                    } else {
                        let c_bw4 = bw4 << i32::from(bw4 == ss_hor);
                        let c_bh4 = bh4 << i32::from(bh4 == ss_ver);
                        let c_bx = bx & !ss_hor;
                        let c_by = by & !ss_ver;
                        for pl in 1..3 {
                            mc(
                                backend,
                                cfg,
                                McDst::Frame {
                                    plane: pl,
                                    row_px: uv_row_px,
                                    col_px: uv_col_px,
                                },
                                c_bw4,
                                c_bh4,
                                c_bx,
                                c_by,
                                pl,
                                mv0,
                                ref_id,
                                ref_idx,
                                filter_2d,
                            );
                            if u32::from(motion_mode) == MM_OBMC {
                                obmc(
                                    backend, cfg, uv_row_px, uv_col_px, b_dim, pl, bx, by, bx4,
                                    by4, w4, h4,
                                );
                            }
                        }
                    }

                    if let Some(ii) = interintra {
                        let (ii_mode, mask) = match ii {
                            InterIntraKind::Blend { mode } => {
                                (mode, ii_mask(chr_layout_idx, bs, usize::from(mode)))
                            }
                            InterIntraKind::Wedge { mode, wedge_idx } => (
                                mode,
                                wedge_mask(chr_layout_idx, bs, 0, usize::from(wedge_idx)),
                            ),
                        };
                        let pred_mode = if u32::from(ii_mode) == II_SMOOTH_PRED {
                            SMOOTH_PRED
                        } else {
                            IntraPredMode::from(ii_mode)
                        };
                        for pl in 1..3 {
                            backend.interintra_pred(
                                pl, uv_row_px, uv_col_px, bx, by, cbw4, cbh4, pred_mode,
                            );
                            backend.blend(pl, uv_row_px, uv_col_px, cbw4 * 4, cbh4 * 4, mask);
                        }
                    }
                }
            }

            backend.set_tl_4x4_filter(filter_2d);
        }
        InterPredKind::Compound {
            ref_idx,
            mv: mvs,
            filter_2d,
            inter_mode,
            kind,
        } => {
            for i in 0..2 {
                let r_idx = ref_idx[i];
                let ref_id = RefPicId::Ref(r_idx);
                if u32::from(inter_mode) == GLOBALMV_GLOBALMV && cfg.gmv_warp_allowed[r_idx] != 0 {
                    let wmp = backend.global_warpmv(r_idx);
                    warp_affine(
                        backend,
                        cfg,
                        McDst::CompInter {
                            idx: i,
                            stride_i16: (bw4 * 4) as isize,
                        },
                        b_dim,
                        0,
                        bx,
                        by,
                        ref_id,
                        &wmp,
                    );
                } else {
                    mc(
                        backend,
                        cfg,
                        McDst::CompInter {
                            idx: i,
                            stride_i16: 0,
                        },
                        bw4,
                        bh4,
                        bx,
                        by,
                        0,
                        mvs[i],
                        ref_id,
                        r_idx,
                        filter_2d,
                    );
                }
            }

            let mut jnt_weight = 0;
            let mut chroma_wedge_mask: Option<&'static [u8]> = None;
            match kind {
                CompoundKind::Avg => {
                    backend.avg(0, y_row_px, y_col_px, bw4 * 4, bh4 * 4);
                }
                CompoundKind::WeightedAvg => {
                    jnt_weight = backend.jnt_weight(ref_idx[0], ref_idx[1]);
                    backend.w_avg(0, y_row_px, y_col_px, bw4 * 4, bh4 * 4, jnt_weight);
                }
                CompoundKind::Seg { mask_sign } => {
                    backend.w_mask(
                        chr_layout_idx,
                        y_row_px,
                        y_col_px,
                        bw4 * 4,
                        bh4 * 4,
                        mask_sign,
                    );
                }
                CompoundKind::Wedge {
                    mask_sign,
                    wedge_idx,
                } => {
                    let luma_mask = wedge_mask(0, bs, 0, usize::from(wedge_idx));
                    backend.mask_slice(
                        0,
                        y_row_px,
                        y_col_px,
                        bw4 * 4,
                        bh4 * 4,
                        mask_sign,
                        luma_mask,
                    );
                    if has_chroma {
                        chroma_wedge_mask = Some(wedge_mask(
                            chr_layout_idx,
                            bs,
                            usize::from(mask_sign),
                            usize::from(wedge_idx),
                        ));
                    }
                }
                CompoundKind::Other => {}
            }

            if has_chroma {
                let cw_px = (bw4 * 4) >> ss_hor;
                let ch_px = (bh4 * 4) >> ss_ver;
                for pl in 1..3 {
                    for i in 0..2 {
                        let r_idx = ref_idx[i];
                        let ref_id = RefPicId::Ref(r_idx);
                        if u32::from(inter_mode) == GLOBALMV_GLOBALMV
                            && cbw4.min(cbh4) > 1
                            && cfg.gmv_warp_allowed[r_idx] != 0
                        {
                            let wmp = backend.global_warpmv(r_idx);
                            warp_affine(
                                backend,
                                cfg,
                                McDst::CompInter {
                                    idx: i,
                                    stride_i16: cw_px as isize,
                                },
                                b_dim,
                                pl,
                                bx,
                                by,
                                ref_id,
                                &wmp,
                            );
                        } else {
                            mc(
                                backend,
                                cfg,
                                McDst::CompInter {
                                    idx: i,
                                    stride_i16: 0,
                                },
                                bw4,
                                bh4,
                                bx,
                                by,
                                pl,
                                mvs[i],
                                ref_id,
                                r_idx,
                                filter_2d,
                            );
                        }
                    }

                    match kind {
                        CompoundKind::Avg => {
                            backend.avg(pl, uv_row_px, uv_col_px, cw_px, ch_px);
                        }
                        CompoundKind::WeightedAvg => {
                            backend.w_avg(pl, uv_row_px, uv_col_px, cw_px, ch_px, jnt_weight);
                        }
                        CompoundKind::Seg { mask_sign } => {
                            backend.mask_seg(pl, uv_row_px, uv_col_px, cw_px, ch_px, mask_sign);
                        }
                        CompoundKind::Wedge { mask_sign, .. } => {
                            let mask = chroma_wedge_mask.expect("wedge chroma mask initialized");
                            backend.mask_slice(
                                pl, uv_row_px, uv_col_px, cw_px, ch_px, mask_sign, mask,
                            );
                        }
                        CompoundKind::Other => {}
                    }
                }
            }
        }
    }

    let cw4 = (w4 + ss_hor) >> ss_hor;
    let ch4 = (h4 + ss_ver) >> ss_ver;

    let Some(res) = b.residual else {
        backend.fill_lcoef_pow2(
            bx4 as usize,
            usize::from(b_dim[2]),
            by4 as usize,
            usize::from(b_dim[3]),
            0x40,
        );
        if has_chroma {
            let cw_log2 = ulog2(cbw4 as u32) as usize;
            let ch_log2 = ulog2(cbh4 as u32) as usize;
            backend.fill_ccoef_pow2(0, cbx4 as usize, cw_log2, cby4 as usize, ch_log2, 0x40);
            backend.fill_ccoef_pow2(1, cbx4 as usize, cw_log2, cby4 as usize, ch_log2, 0x40);
        }
        return;
    };

    let uvtx_dim = &dav1d_txfm_dimensions[res.uvtx as usize];
    let ytx_dim = &dav1d_txfm_dimensions[res.max_ytx as usize];

    let mut init_y = 0;
    while init_y < bh4 {
        let mut init_x = 0;
        while init_x < bw4 {
            let mut y_off = i32::from(init_y != 0);
            let mut y = init_y;
            let y_limit = h4.min(init_y + 16);
            let x_limit = w4.min(init_x + 16);
            while y < y_limit {
                let mut x_off = i32::from(init_x != 0);
                let mut x = init_x;
                while x < x_limit {
                    read_coef_tree(
                        backend,
                        cfg,
                        bs,
                        res.seg_id,
                        res.max_ytx,
                        0,
                        &res.tx_split,
                        x_off,
                        y_off,
                        bx + x,
                        by + y,
                    );
                    x += i32::from(ytx_dim.w);
                    x_off += 1;
                }
                y += i32::from(ytx_dim.h);
                y_off += 1;
            }

            if has_chroma {
                let cy_limit = ch4.min((init_y + 16) >> ss_ver);
                let cx_limit = cw4.min((init_x + 16) >> ss_hor);
                for pl in 0..2 {
                    let mut y = init_y >> ss_ver;
                    while y < cy_limit {
                        let cur_by = by + (y << ss_ver);
                        let row_px = (4 * ((by >> ss_ver) + y)) as isize;
                        let mut x = init_x >> ss_hor;
                        while x < cx_limit {
                            let cur_bx = bx + (x << ss_hor);
                            let col_px = (4 * ((bx >> ss_hor) + x)) as isize;
                            let mut cf_ctx: u8 = 0;
                            let map_idx =
                                ((by4 + (y << ss_ver)) * 32 + bx4 + (x << ss_hor)) as usize;
                            let mut txtp = TxfmType::from(backend.txtp_map_get(map_idx));
                            let eob = backend.decode_coefs(
                                1 + pl,
                                (cbx4 + x) as usize,
                                (cby4 + y) as usize,
                                res.uvtx,
                                bs,
                                CoefBlockPred::Inter,
                                res.seg_id,
                                &mut txtp,
                                &mut cf_ctx,
                            );
                            let ctw = i32::from(uvtx_dim.w)
                                .min((cfg.bw - cur_bx + ss_hor) >> ss_hor)
                                as usize;
                            let cth = i32::from(uvtx_dim.h)
                                .min((cfg.bh - cur_by + ss_ver) >> ss_ver)
                                as usize;
                            backend.fill_ccoef_likely_pow2(
                                pl,
                                (cbx4 + x) as usize,
                                ctw,
                                (cby4 + y) as usize,
                                cth,
                                cf_ctx,
                            );
                            if eob >= 0 {
                                backend.itxfm_add(1 + pl, row_px, col_px, res.uvtx, txtp, eob);
                            }
                            x += i32::from(uvtx_dim.w);
                        }
                        y += i32::from(uvtx_dim.h);
                    }
                }
            }

            init_x += 16;
        }
        init_y += 16;
    }
}

/// Frame-level configuration projected for the `filter_sbrow*` functions.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FilterSbrowConfig {
    pub inloop_filters: u32,
    pub level_y: [u8; 2],
    pub sb_step: i32,
    pub sb128w: i32,
    pub sb128: bool,
    pub sbh: i32,
    pub bw: i32,
    pub bh: i32,
    pub cur_h: i32,
    pub sr_cur_w: i32,
    pub width0: i32,
    pub width1: i32,
    pub layout: Dav1dPixelLayout,
    pub cdef_enabled: bool,
    pub restore_planes: i32,
}

/// Low-level sbrow filter dispatch invoked by [`filter_sbrow`] and its stages.
#[allow(clippy::too_many_arguments)]
pub(crate) trait FilterSbrowBackend {
    fn loopfilter_sbrow_cols(&mut self, y: isize, y_uv: isize, mask_idx: isize, sby: i32);
    fn loopfilter_sbrow_rows(&mut self, y: isize, y_uv: isize, mask_idx: isize, sby: i32);
    fn copy_lpf(&mut self, y: isize, y_uv: isize, sby: i32);
    fn cdef_brow(
        &mut self,
        y: isize,
        y_uv: isize,
        mask_idx: isize,
        row_start: i32,
        row_end: i32,
        damping_flag: i32,
        sby: i32,
    );
    fn resize_plane(
        &mut self,
        plane: usize,
        row_start: isize,
        dst_w: i32,
        n_lines: i32,
        src_w: i32,
    );
    fn lr_sbrow(&mut self, y: isize, y_uv: isize, sby: i32);
}

#[inline(always)]
fn sbrow_y_and_mask(cfg: &FilterSbrowConfig, sby: i32) -> (isize, isize, isize) {
    let y = (sby * cfg.sb_step * 4) as isize;
    let ss_ver = i32::from(cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
    let y_uv = y >> ss_ver;
    let mask_idx = ((sby >> i32::from(!cfg.sb128)) * cfg.sb128w) as isize;
    (y, y_uv, mask_idx)
}

/// Vertical-edge deblocking pass for superblock row `sby`.
pub(crate) fn filter_sbrow_deblock_cols(
    backend: &mut impl FilterSbrowBackend,
    cfg: &FilterSbrowConfig,
    sby: i32,
) {
    if (cfg.inloop_filters & DAV1D_INLOOPFILTER_DEBLOCK) == 0
        || (cfg.level_y[0] == 0 && cfg.level_y[1] == 0)
    {
        return;
    }
    let (y, y_uv, mask_idx) = sbrow_y_and_mask(cfg, sby);
    backend.loopfilter_sbrow_cols(y, y_uv, mask_idx, sby);
}

/// Horizontal-edge deblocking pass and post-deblock line backup for superblock row `sby`.
pub(crate) fn filter_sbrow_deblock_rows(
    backend: &mut impl FilterSbrowBackend,
    cfg: &FilterSbrowConfig,
    sby: i32,
) {
    let (y, y_uv, mask_idx) = sbrow_y_and_mask(cfg, sby);
    if (cfg.inloop_filters & DAV1D_INLOOPFILTER_DEBLOCK) != 0
        && (cfg.level_y[0] != 0 || cfg.level_y[1] != 0)
    {
        backend.loopfilter_sbrow_rows(y, y_uv, mask_idx, sby);
    }
    if cfg.cdef_enabled || cfg.restore_planes != 0 {
        backend.copy_lpf(y, y_uv, sby);
    }
}

/// CDEF filtering pass for superblock row `sby`.
pub(crate) fn filter_sbrow_cdef(
    backend: &mut impl FilterSbrowBackend,
    cfg: &FilterSbrowConfig,
    sby: i32,
) {
    if (cfg.inloop_filters & DAV1D_INLOOPFILTER_CDEF) == 0 {
        return;
    }
    let (y, y_uv, mask_idx) = sbrow_y_and_mask(cfg, sby);
    let ss_ver = i32::from(cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
    let start = sby * cfg.sb_step;
    if sby != 0 {
        let prev_mask_idx = (((sby - 1) >> i32::from(!cfg.sb128)) * cfg.sb128w) as isize;
        let y_up = y - 8;
        let y_uv_up = y_uv - (8isize >> ss_ver);
        backend.cdef_brow(y_up, y_uv_up, prev_mask_idx, start - 2, start, 1, sby);
    }
    let n_blks = cfg.sb_step - 2 * i32::from(sby + 1 < cfg.sbh);
    let end = (start + n_blks).min(cfg.bh);
    backend.cdef_brow(y, y_uv, mask_idx, start, end, 0, sby);
}

/// Super-resolution horizontal resize pass for superblock row `sby`.
pub(crate) fn filter_sbrow_resize(
    backend: &mut impl FilterSbrowBackend,
    cfg: &FilterSbrowConfig,
    sby: i32,
) {
    let sbsz = cfg.sb_step;
    let y = sby * sbsz * 4;
    let n_planes = if cfg.layout == DAV1D_PIXEL_LAYOUT_I400 {
        1
    } else {
        3
    };
    for pl in 0..n_planes {
        let ss_ver = i32::from(pl != 0 && cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
        let ss_hor = i32::from(pl != 0 && cfg.layout != DAV1D_PIXEL_LAYOUT_I444);
        let h_start = (8 * i32::from(sby != 0)) >> ss_ver;
        let row_start = ((y >> ss_ver) - h_start) as isize;
        let h_end = (4 * (sbsz - 2 * i32::from(sby + 1 < cfg.sbh))) >> ss_ver;
        let dst_w = (cfg.sr_cur_w + ss_hor) >> ss_hor;
        let src_w = (4 * cfg.bw + ss_hor) >> ss_hor;
        let img_h = (cfg.cur_h - sbsz * 4 * sby + ss_ver) >> ss_ver;
        backend.resize_plane(pl, row_start, dst_w, img_h.min(h_end) + h_start, src_w);
    }
}

/// Loop restoration pass for superblock row `sby`.
pub(crate) fn filter_sbrow_lr(
    backend: &mut impl FilterSbrowBackend,
    cfg: &FilterSbrowConfig,
    sby: i32,
) {
    if (cfg.inloop_filters & DAV1D_INLOOPFILTER_RESTORATION) == 0 {
        return;
    }
    let (y, y_uv, _) = sbrow_y_and_mask(cfg, sby);
    backend.lr_sbrow(y, y_uv, sby);
}

/// Runs all enabled single-threaded in-loop filter stages for superblock row `sby`.
pub(crate) fn filter_sbrow(
    backend: &mut impl FilterSbrowBackend,
    cfg: &FilterSbrowConfig,
    sby: i32,
) {
    filter_sbrow_deblock_cols(backend, cfg, sby);
    filter_sbrow_deblock_rows(backend, cfg, sby);
    if cfg.cdef_enabled {
        filter_sbrow_cdef(backend, cfg, sby);
    }
    if cfg.width0 != cfg.width1 {
        filter_sbrow_resize(backend, cfg, sby);
    }
    if cfg.restore_planes != 0 {
        filter_sbrow_lr(backend, cfg, sby);
    }
}

/// Parameters for backing up the bottom pre-filter intra-prediction edge row
/// of a superblock row (`dav1d_backup_ipred_edge_*`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct BackupIpredEdgeConfig {
    pub by: i32,
    pub sb_shift: i32,
    pub sb_step: i32,
    pub sb128w: i32,
    pub tiling_col_start: i32,
    pub tiling_col_end: i32,
    pub layout: Dav1dPixelLayout,
}

/// Copies a single horizontal span of reconstructed pixels into `f.ipred_edge`.
pub(crate) trait BackupIpredEdgeTarget {
    fn copy_edge_row(
        &mut self,
        plane: usize,
        dst_off_px: isize,
        src_row_px: isize,
        src_col_px: isize,
        len_px: usize,
    );
}

/// Backs up the bottom pixel row of the current superblock row across the
/// active tile's column range for intra prediction of the superblock row below.
pub(crate) fn backup_ipred_edge(
    target: &mut impl BackupIpredEdgeTarget,
    cfg: &BackupIpredEdgeConfig,
) {
    let sby = cfg.by >> cfg.sb_shift;
    let sby_off = (cfg.sb128w * 128 * sby) as isize;
    let x_off = cfg.tiling_col_start;
    let width_px = 4 * (cfg.tiling_col_end - x_off);

    let y_src_row = ((cfg.by + cfg.sb_step) * 4 - 1) as isize;
    let y_src_col = (x_off * 4) as isize;
    target.copy_edge_row(
        0,
        sby_off + y_src_col,
        y_src_row,
        y_src_col,
        width_px as usize,
    );

    if cfg.layout != DAV1D_PIXEL_LAYOUT_I400 {
        let ss_ver = i32::from(cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
        let ss_hor = i32::from(cfg.layout != DAV1D_PIXEL_LAYOUT_I444);
        let uv_src_row = (((cfg.by + cfg.sb_step) * 4) >> ss_ver) as isize - 1;
        let uv_src_col = ((x_off * 4) >> ss_hor) as isize;
        let uv_len = (width_px >> ss_hor) as usize;
        for pl in 1..=2 {
            target.copy_edge_row(pl, sby_off + uv_src_col, uv_src_row, uv_src_col, uv_len);
        }
    }
}

/// Copies the current block's luma palette into the above/left palette cache
/// (`dav1d_copy_pal_block_y_*`).
pub(crate) fn copy_pal_block_y<P: ReconPixel>(
    pal: &[P; 8],
    al_pal: &mut [[[[P; 8]; 3]; 32]; 2],
    bx4: usize,
    by4: usize,
    bw4: usize,
    bh4: usize,
) {
    for x in 0..bw4 {
        al_pal[0][bx4 + x][0] = *pal;
    }
    for y in 0..bh4 {
        al_pal[1][by4 + y][0] = *pal;
    }
}

/// Copies the current block's U and V palettes into the above/left palette cache
/// (`dav1d_copy_pal_block_uv_*`).
pub(crate) fn copy_pal_block_uv<P: ReconPixel>(
    pal: &[[P; 8]; 3],
    al_pal: &mut [[[[P; 8]; 3]; 32]; 2],
    bx4: usize,
    by4: usize,
    bw4: usize,
    bh4: usize,
) {
    for pl in 1..=2 {
        for x in 0..bw4 {
            al_pal[0][bx4 + x][pl] = pal[pl];
        }
        for y in 0..bh4 {
            al_pal[1][by4 + y][pl] = pal[pl];
        }
    }
}

/// Decodes palette size and sorted palette entries for one plane (`pl = 0` luma
/// or `pl = 1` U), merging with the deduplicated above/left palette cache
/// (`dav1d_read_pal_plane_*`). Returns the decoded palette size (`2..=8`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn read_pal_plane<P: ReconPixel>(
    msac: &mut Msac<'_>,
    pal_sz_cdf: &mut [u16; 8],
    l_cache_sz: usize,
    a_cache_sz: usize,
    l_pal: &[P; 8],
    a_pal: &[P; 8],
    frame_bpc: i32,
    is_luma: bool,
    pal_out: &mut [P; 8],
) -> u8 {
    let pal_sz =
        (crate::simd::msac::dav1d_msac_decode_symbol_adapt8(msac, pal_sz_cdf, 6) + 2) as usize;

    let mut cache = [P::ZERO; 16];
    let mut n_cache = 0usize;
    let mut li = 0usize;
    let mut ai = 0usize;
    while li < l_cache_sz && ai < a_cache_sz {
        let lv = l_pal[li];
        let av = a_pal[ai];
        if lv < av {
            if n_cache == 0 || cache[n_cache - 1] != lv {
                cache[n_cache] = lv;
                n_cache += 1;
            }
            li += 1;
        } else {
            if av == lv {
                li += 1;
            }
            if n_cache == 0 || cache[n_cache - 1] != av {
                cache[n_cache] = av;
                n_cache += 1;
            }
            ai += 1;
        }
    }
    while li < l_cache_sz {
        let lv = l_pal[li];
        if n_cache == 0 || cache[n_cache - 1] != lv {
            cache[n_cache] = lv;
            n_cache += 1;
        }
        li += 1;
    }
    while ai < a_cache_sz {
        let av = a_pal[ai];
        if n_cache == 0 || cache[n_cache - 1] != av {
            cache[n_cache] = av;
            n_cache += 1;
        }
        ai += 1;
    }

    let mut used_cache = [P::ZERO; 8];
    let mut i = 0usize;
    let mut n = 0usize;
    while n < n_cache && i < pal_sz {
        if crate::simd::msac::dav1d_msac_decode_bool_equi(msac) != 0 {
            used_cache[i] = cache[n];
            i += 1;
        }
        n += 1;
    }
    let n_used_cache = i;

    if i < pal_sz {
        let bpc = P::bit_depth(frame_bpc);
        let first = msac_decode_bools(msac, bpc as u32) as i32;
        pal_out[i] = P::from_i32(first);
        let mut prev = first;
        i += 1;
        if i < pal_sz {
            let mut bits = (bpc - 3) + msac_decode_bools(msac, 2) as i32;
            let max = (1 << bpc) - 1;
            let min_step = i32::from(is_luma);
            loop {
                let delta = msac_decode_bools(msac, bits as u32) as i32;
                prev = (prev + delta + min_step).min(max);
                pal_out[i] = P::from_i32(prev);
                i += 1;
                if prev + min_step >= max {
                    while i < pal_sz {
                        pal_out[i] = P::from_i32(max);
                        i += 1;
                    }
                    break;
                }
                bits = bits.min(1 + ulog2((max - prev - min_step) as u32));
                if i >= pal_sz {
                    break;
                }
            }
        }
        let mut n_idx = 0usize;
        let mut m_idx = n_used_cache;
        for out_idx in 0..pal_sz {
            if n_idx < n_used_cache && (m_idx >= pal_sz || used_cache[n_idx] <= pal_out[m_idx]) {
                pal_out[out_idx] = used_cache[n_idx];
                n_idx += 1;
            } else {
                debug_assert!(m_idx < pal_sz);
                pal_out[out_idx] = pal_out[m_idx];
                m_idx += 1;
            }
        }
    } else {
        pal_out[..n_used_cache].copy_from_slice(&used_cache[..n_used_cache]);
    }

    pal_sz as u8
}

/// Decodes V-plane palette entries given `pal_sz` already decoded by
/// [`read_pal_plane`] for the U plane (`dav1d_read_pal_uv_*`).
pub(crate) fn read_pal_v<P: ReconPixel>(
    msac: &mut Msac<'_>,
    pal_sz: usize,
    frame_bpc: i32,
    pal_v: &mut [P; 8],
) {
    let bpc = P::bit_depth(frame_bpc);
    if crate::simd::msac::dav1d_msac_decode_bool_equi(msac) != 0 {
        let bits = (bpc - 4) + msac_decode_bools(msac, 2) as i32;
        let first = msac_decode_bools(msac, bpc as u32) as i32;
        pal_v[0] = P::from_i32(first);
        let mut prev = first;
        let max = (1 << bpc) - 1;
        for slot in &mut pal_v[1..pal_sz] {
            let mut delta = msac_decode_bools(msac, bits as u32) as i32;
            if delta != 0 && crate::simd::msac::dav1d_msac_decode_bool_equi(msac) != 0 {
                delta = -delta;
            }
            prev = (prev + delta) & max;
            *slot = P::from_i32(prev);
        }
    } else {
        for slot in &mut pal_v[..pal_sz] {
            *slot = P::from_i32(msac_decode_bools(msac, bpc as u32) as i32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{
        refmvs_mvpair, refmvs_refpair, BS_16x16, BS_4x4, BS_8x8, MsacContext,
        DAV1D_PIXEL_LAYOUT_I422, DAV1D_WM_TYPE_AFFINE, DAV1D_WM_TYPE_IDENTITY,
        FILTER_2D_8TAP_REGULAR, FILTER_2D_8TAP_SHARP, II_DC_PRED, MM_TRANSLATION, TX_16X16, TX_4X4,
        TX_8X8, VERT_PRED,
    };

    #[derive(Debug, PartialEq, Eq)]
    enum Event {
        EmuEdge {
            bw: isize,
            bh: isize,
            x: isize,
            y: isize,
            emu_stride_px: isize,
            plane: usize,
        },
        Mc {
            dst: McDst,
            ref_src: McRef,
            filter_2d: Filter2d,
            w: i32,
            h: i32,
            mx: i32,
            my: i32,
        },
        McScaled {
            dst: McDst,
            ref_src: McRef,
            w: i32,
            h: i32,
            mx: i32,
            my: i32,
            dx: i32,
            dy: i32,
        },
        Warp8x8 {
            dst: McDst,
            y_px: isize,
            x_px: isize,
            ref_src: McRef,
            mx: i32,
            my: i32,
        },
        Blend {
            plane: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
            mask_len: usize,
        },
        BlendH {
            plane: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
        },
        BlendV {
            plane: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
        },
        Avg {
            plane: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
        },
        WAvg {
            plane: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
            weight: i32,
        },
        WMask {
            chr_layout_idx: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
            mask_sign: u8,
        },
        MaskSlice {
            plane: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
            mask_sign: u8,
            mask_len: usize,
        },
        MaskSeg {
            plane: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
            mask_sign: u8,
        },
        PalPred {
            plane: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
        },
        IntraPred {
            plane: usize,
            row_px: isize,
            col_px: isize,
            tx_w4: i32,
            tx_h4: i32,
            edge_flags: EdgeFlags,
            mode: IntraPredMode,
            flags: i32,
        },
        InterIntraPred {
            plane: usize,
            row_px: isize,
            col_px: isize,
            w4: i32,
            h4: i32,
            mode: IntraPredMode,
        },
        CflAc {
            y_row_px: isize,
            y_col_px: isize,
            w_pad: i32,
            h_pad: i32,
            cw: i32,
            ch: i32,
        },
        CflPred {
            uv_pl: usize,
            uv_row_px: isize,
            uv_col_px: isize,
            alpha: i32,
        },
        ItxfmAdd {
            plane: usize,
            row_px: isize,
            col_px: isize,
            tx: RectTxfmSize,
            txtp: TxfmType,
            eob: i32,
        },
    }

    struct MockReconBackend<P: ReconPixel> {
        events: Vec<Event>,
        ref_meta: RefPicMeta,
        svc_params: [ScalableMotionParams; 2],
        jnt_weight_val: i32,
        refmvs: Vec<((usize, i32), refmvs_block)>,
        a_filter: [[u8; 32]; 2],
        l_filter: [[u8; 32]; 2],
        a_intra: [u8; 32],
        a_mode: [u8; 32],
        l_intra: [u8; 32],
        l_mode: [u8; 32],
        a_uvmode: [u8; 32],
        l_uvmode: [u8; 32],
        a_lcoef: [u8; 32],
        l_lcoef: [u8; 32],
        a_ccoef: [[u8; 32]; 2],
        l_ccoef: [[u8; 32]; 2],
        txtp_map: [u8; 1024],
        tl_filter: Filter2d,
        local_wmp: WarpParams,
        global_wmp: WarpParams,
        next_txtp: TxfmType,
        next_eob: i32,
        next_cf_ctx: u8,
        decoded_chroma_in_txtp: Vec<TxfmType>,
        _marker: core::marker::PhantomData<P>,
    }

    impl<P: ReconPixel> MockReconBackend<P> {
        fn new(w: i32, h: i32) -> Self {
            Self {
                events: Vec::new(),
                ref_meta: RefPicMeta {
                    w,
                    h,
                    is_cur_data: false,
                },
                svc_params: [
                    ScalableMotionParams {
                        scale: 0x4000,
                        step: 1024,
                    },
                    ScalableMotionParams {
                        scale: 0x4000,
                        step: 1024,
                    },
                ],
                jnt_weight_val: 9,
                refmvs: Vec::new(),
                a_filter: [[0; 32]; 2],
                l_filter: [[0; 32]; 2],
                a_intra: [0; 32],
                a_mode: [0; 32],
                l_intra: [0; 32],
                l_mode: [0; 32],
                a_uvmode: [0; 32],
                l_uvmode: [0; 32],
                a_lcoef: [0; 32],
                l_lcoef: [0; 32],
                a_ccoef: [[0; 32]; 2],
                l_ccoef: [[0; 32]; 2],
                txtp_map: [0; 1024],
                tl_filter: FILTER_2D_8TAP_SHARP,
                local_wmp: WarpParams {
                    type_0: DAV1D_WM_TYPE_IDENTITY,
                    matrix: [0, 0, 1 << 16, 0, 0, 1 << 16],
                    abcd: [0; 4],
                },
                global_wmp: WarpParams {
                    type_0: DAV1D_WM_TYPE_AFFINE,
                    matrix: [0, 0, 1 << 16, 0, 0, 1 << 16],
                    abcd: [0; 4],
                },
                next_txtp: DCT_DCT,
                next_eob: 3,
                next_cf_ctx: 0x22,
                decoded_chroma_in_txtp: Vec::new(),
                _marker: core::marker::PhantomData,
            }
        }
    }

    impl<P: ReconPixel> ReconBackend<P> for MockReconBackend<P> {
        fn ref_pic_meta(&self, _ref_id: RefPicId) -> RefPicMeta {
            self.ref_meta
        }

        fn svc(&self, _ref_idx: usize) -> [ScalableMotionParams; 2] {
            self.svc_params
        }

        fn jnt_weight(&self, _ref0: usize, _ref1: usize) -> i32 {
            self.jnt_weight_val
        }

        fn refmvs_block(&self, row_slot: usize, col: i32) -> refmvs_block {
            self.refmvs
                .iter()
                .find(|((r, c), _)| *r == row_slot && *c == col)
                .map(|(_, b)| *b)
                .unwrap_or(refmvs_block {
                    mv: refmvs_mvpair { mv: [mv::ZERO; 2] },
                    ref_0: refmvs_refpair { ref_0: [0, -1] },
                    bs: BS_8x8 as u8,
                    mf: 0,
                })
        }

        fn a_filter(&self, dir: usize, idx: usize) -> u8 {
            self.a_filter[dir][idx]
        }

        fn l_filter(&self, dir: usize, idx: usize) -> u8 {
            self.l_filter[dir][idx]
        }

        fn a_intra_mode(&self, idx: usize) -> (u8, u8) {
            (self.a_intra[idx], self.a_mode[idx])
        }

        fn l_intra_mode(&self, idx: usize) -> (u8, u8) {
            (self.l_intra[idx], self.l_mode[idx])
        }

        fn a_uvmode(&self, idx: usize) -> u8 {
            self.a_uvmode[idx]
        }

        fn l_uvmode(&self, idx: usize) -> u8 {
            self.l_uvmode[idx]
        }

        fn local_warpmv(&self) -> WarpParams {
            self.local_wmp
        }

        fn global_warpmv(&self, _ref_idx: usize) -> WarpParams {
            self.global_wmp
        }

        fn tl_4x4_filter(&self) -> Filter2d {
            self.tl_filter
        }

        fn set_tl_4x4_filter(&mut self, filter: Filter2d) {
            self.tl_filter = filter;
        }

        fn emu_edge(
            &mut self,
            bw: isize,
            bh: isize,
            _iw: isize,
            _ih: isize,
            x: isize,
            y: isize,
            emu_stride_px: isize,
            _ref_id: RefPicId,
            plane: usize,
        ) {
            self.events.push(Event::EmuEdge {
                bw,
                bh,
                x,
                y,
                emu_stride_px,
                plane,
            });
        }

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
            self.events.push(Event::Mc {
                dst,
                ref_src,
                filter_2d,
                w,
                h,
                mx,
                my,
            });
        }

        fn mc_scaled(
            &mut self,
            dst: McDst,
            ref_src: McRef,
            _filter_2d: Filter2d,
            w: i32,
            h: i32,
            mx: i32,
            my: i32,
            dx: i32,
            dy: i32,
        ) {
            self.events.push(Event::McScaled {
                dst,
                ref_src,
                w,
                h,
                mx,
                my,
                dx,
                dy,
            });
        }

        fn warp8x8(
            &mut self,
            dst: McDst,
            y_px: isize,
            x_px: isize,
            ref_src: McRef,
            _abcd: &[i16; 4],
            mx: i32,
            my: i32,
        ) {
            self.events.push(Event::Warp8x8 {
                dst,
                y_px,
                x_px,
                ref_src,
                mx,
                my,
            });
        }

        fn blend(
            &mut self,
            plane: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
            mask: &[u8],
        ) {
            self.events.push(Event::Blend {
                plane,
                row_px,
                col_px,
                w,
                h,
                mask_len: mask.len(),
            });
        }

        fn blend_h(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32) {
            self.events.push(Event::BlendH {
                plane,
                row_px,
                col_px,
                w,
                h,
            });
        }

        fn blend_v(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32) {
            self.events.push(Event::BlendV {
                plane,
                row_px,
                col_px,
                w,
                h,
            });
        }

        fn avg(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32) {
            self.events.push(Event::Avg {
                plane,
                row_px,
                col_px,
                w,
                h,
            });
        }

        fn w_avg(
            &mut self,
            plane: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
            weight: i32,
        ) {
            self.events.push(Event::WAvg {
                plane,
                row_px,
                col_px,
                w,
                h,
                weight,
            });
        }

        fn w_mask(
            &mut self,
            chr_layout_idx: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
            mask_sign: u8,
        ) {
            self.events.push(Event::WMask {
                chr_layout_idx,
                row_px,
                col_px,
                w,
                h,
                mask_sign,
            });
        }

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
            self.events.push(Event::MaskSlice {
                plane,
                row_px,
                col_px,
                w,
                h,
                mask_sign,
                mask_len: mask.len(),
            });
        }

        fn mask_seg(
            &mut self,
            plane: usize,
            row_px: isize,
            col_px: isize,
            w: i32,
            h: i32,
            mask_sign: u8,
        ) {
            self.events.push(Event::MaskSeg {
                plane,
                row_px,
                col_px,
                w,
                h,
                mask_sign,
            });
        }

        fn pal_pred(&mut self, plane: usize, row_px: isize, col_px: isize, w: i32, h: i32) {
            self.events.push(Event::PalPred {
                plane,
                row_px,
                col_px,
                w,
                h,
            });
        }

        fn intra_pred(
            &mut self,
            plane: usize,
            row_px: isize,
            col_px: isize,
            _bx: i32,
            _by: i32,
            tx_w4: i32,
            tx_h4: i32,
            edge_flags: EdgeFlags,
            mode: IntraPredMode,
            _angle: i32,
            flags: i32,
            _max_w: i32,
            _max_h: i32,
            _have_edge_filter: bool,
        ) {
            self.events.push(Event::IntraPred {
                plane,
                row_px,
                col_px,
                tx_w4,
                tx_h4,
                edge_flags,
                mode,
                flags,
            });
        }

        fn interintra_pred(
            &mut self,
            plane: usize,
            row_px: isize,
            col_px: isize,
            _bx: i32,
            _by: i32,
            w4: i32,
            h4: i32,
            mode: IntraPredMode,
        ) {
            self.events.push(Event::InterIntraPred {
                plane,
                row_px,
                col_px,
                w4,
                h4,
                mode,
            });
        }

        fn cfl_ac(
            &mut self,
            y_row_px: isize,
            y_col_px: isize,
            w_pad: i32,
            h_pad: i32,
            cw: i32,
            ch: i32,
        ) {
            self.events.push(Event::CflAc {
                y_row_px,
                y_col_px,
                w_pad,
                h_pad,
                cw,
                ch,
            });
        }

        fn cfl_pred(
            &mut self,
            uv_pl: usize,
            uv_row_px: isize,
            uv_col_px: isize,
            _bx: i32,
            _by: i32,
            _uv_tx_w4: i32,
            _uv_tx_h4: i32,
            alpha: i32,
        ) {
            self.events.push(Event::CflPred {
                uv_pl,
                uv_row_px,
                uv_col_px,
                alpha,
            });
        }

        fn decode_coefs(
            &mut self,
            plane: usize,
            _a_off: usize,
            _l_off: usize,
            _tx: RectTxfmSize,
            _bs: BlockSize,
            _pred: CoefBlockPred,
            _seg_id: usize,
            txtp: &mut TxfmType,
            cf_ctx: &mut u8,
        ) -> i32 {
            if plane > 0 {
                self.decoded_chroma_in_txtp.push(*txtp);
            } else {
                *txtp = self.next_txtp;
            }
            *cf_ctx = self.next_cf_ctx;
            self.next_eob
        }

        fn fill_lcoef_likely_pow2(
            &mut self,
            a_off: usize,
            a_len: usize,
            l_off: usize,
            l_len: usize,
            val: u8,
        ) {
            self.a_lcoef[a_off..a_off + a_len].fill(val);
            self.l_lcoef[l_off..l_off + l_len].fill(val);
        }

        fn fill_lcoef_pow2(
            &mut self,
            a_off: usize,
            a_log2: usize,
            l_off: usize,
            l_log2: usize,
            val: u8,
        ) {
            self.a_lcoef[a_off..a_off + (1 << a_log2)].fill(val);
            self.l_lcoef[l_off..l_off + (1 << l_log2)].fill(val);
        }

        fn fill_ccoef_likely_pow2(
            &mut self,
            uv_pl: usize,
            a_off: usize,
            a_len: usize,
            l_off: usize,
            l_len: usize,
            val: u8,
        ) {
            self.a_ccoef[uv_pl][a_off..a_off + a_len].fill(val);
            self.l_ccoef[uv_pl][l_off..l_off + l_len].fill(val);
        }

        fn fill_ccoef_pow2(
            &mut self,
            uv_pl: usize,
            a_off: usize,
            a_log2: usize,
            l_off: usize,
            l_log2: usize,
            val: u8,
        ) {
            self.a_ccoef[uv_pl][a_off..a_off + (1 << a_log2)].fill(val);
            self.l_ccoef[uv_pl][l_off..l_off + (1 << l_log2)].fill(val);
        }

        fn fill_txtp_map(&mut self, bx4: usize, by4: usize, lw: u8, txh: usize, txtp: u8) {
            let width = 1usize << lw;
            for y in 0..txh {
                let off = (by4 + y) * 32 + bx4;
                self.txtp_map[off..off + width].fill(txtp);
            }
        }

        fn txtp_map_get(&self, idx: usize) -> u8 {
            self.txtp_map[idx]
        }

        fn itxfm_add(
            &mut self,
            plane: usize,
            row_px: isize,
            col_px: isize,
            tx: RectTxfmSize,
            txtp: TxfmType,
            eob: i32,
        ) {
            self.events.push(Event::ItxfmAdd {
                plane,
                row_px,
                col_px,
                tx,
                txtp,
                eob,
            });
        }
    }

    #[test]
    fn sm_flags_match_smooth_modes() {
        assert_eq!(sm_flag(0, SMOOTH_PRED as u8), 0);
        assert_eq!(sm_flag(1, DC_PRED as u8), 0);
        assert_eq!(sm_flag(1, SMOOTH_PRED as u8), ANGLE_SMOOTH_EDGE_FLAG);
        assert_eq!(sm_flag(1, SMOOTH_H_PRED as u8), ANGLE_SMOOTH_EDGE_FLAG);
        assert_eq!(sm_flag(1, SMOOTH_V_PRED as u8), ANGLE_SMOOTH_EDGE_FLAG);
        assert_eq!(sm_uv_flag(DC_PRED as u8), 0);
        assert_eq!(sm_uv_flag(SMOOTH_PRED as u8), ANGLE_SMOOTH_EDGE_FLAG);
        assert_eq!(sm_uv_flag(SMOOTH_H_PRED as u8), ANGLE_SMOOTH_EDGE_FLAG);
        assert_eq!(sm_uv_flag(SMOOTH_V_PRED as u8), ANGLE_SMOOTH_EDGE_FLAG);
    }

    #[test]
    fn recon_pixel_stride_conversions_handle_positive_and_negative_strides() {
        assert_eq!(u8::px_stride(128), 128);
        assert_eq!(u8::px_stride(-128), -128);
        assert_eq!(u8::byte_stride(-64), -64);
        assert_eq!(u8::bit_depth(12), 8);

        assert_eq!(u16::px_stride(256), 128);
        assert_eq!(u16::px_stride(-256), -128);
        assert_eq!(u16::byte_stride(-64), -128);
        assert_eq!(u16::bit_depth(10), 10);
        assert_eq!(u16::bit_depth(12), 12);
    }

    #[test]
    fn copy_pal_block_updates_exact_above_and_left_slices_for_8bpc_and_16bpc() {
        fn check<P: ReconPixel>() {
            let mut al_pal = [[[[P::ZERO; 8]; 3]; 32]; 2];
            let pal_y = [
                P::from_i32(10),
                P::from_i32(20),
                P::from_i32(30),
                P::from_i32(40),
                P::ZERO,
                P::ZERO,
                P::ZERO,
                P::ZERO,
            ];
            copy_pal_block_y(&pal_y, &mut al_pal, 3, 5, 2, 4);
            for x in 3..5 {
                assert_eq!(al_pal[0][x][0], pal_y);
            }
            assert_eq!(al_pal[0][2][0], [P::ZERO; 8]);
            assert_eq!(al_pal[0][5][0], [P::ZERO; 8]);
            for y in 5..9 {
                assert_eq!(al_pal[1][y][0], pal_y);
            }
            assert_eq!(al_pal[1][4][0], [P::ZERO; 8]);
            assert_eq!(al_pal[1][9][0], [P::ZERO; 8]);

            let pal_all = [pal_y, [P::from_i32(11); 8], [P::from_i32(22); 8]];
            copy_pal_block_uv(&pal_all, &mut al_pal, 1, 2, 3, 2);
            for pl in 1..=2 {
                for x in 1..4 {
                    assert_eq!(al_pal[0][x][pl], pal_all[pl]);
                }
                for y in 2..4 {
                    assert_eq!(al_pal[1][y][pl], pal_all[pl]);
                }
                assert_eq!(al_pal[0][0][pl], [P::ZERO; 8]);
                assert_eq!(al_pal[1][4][pl], [P::ZERO; 8]);
            }
        }
        check::<u8>();
        check::<u16>();
    }

    #[test]
    fn read_pal_plane_and_v_merge_sorted_cache_and_delta_for_8_10_12bpc() {
        fn run_case<P: ReconPixel>(bpc: i32, data: &[u8]) {
            let mut raw = MsacContext::ZEROED;
            let mut msac = Msac::init(&mut raw, data, false);
            // Valid descending AV1 7-symbol CDF (n_symbols = 6, cdf[6] = count <= 32).
            let mut cdf = [28000u16, 24000, 20000, 16000, 12000, 8000, 0, 0];
            let l_pal = [
                P::from_i32(10),
                P::from_i32(30),
                P::from_i32(50),
                P::ZERO,
                P::ZERO,
                P::ZERO,
                P::ZERO,
                P::ZERO,
            ];
            let a_pal = [
                P::from_i32(20),
                P::from_i32(30),
                P::from_i32(60),
                P::ZERO,
                P::ZERO,
                P::ZERO,
                P::ZERO,
                P::ZERO,
            ];
            let mut pal_out = [P::ZERO; 8];
            let sz = read_pal_plane(
                &mut msac,
                &mut cdf,
                3,
                3,
                &l_pal,
                &a_pal,
                bpc,
                true,
                &mut pal_out,
            );
            assert!((2..=8).contains(&sz));
            let max_val = (1 << P::bit_depth(bpc)) - 1;
            for idx in 0..usize::from(sz) {
                assert!(pal_out[idx].into() <= max_val);
                if idx > 0 {
                    assert!(pal_out[idx - 1] <= pal_out[idx]);
                }
            }

            let mut pal_v = [P::ZERO; 8];
            read_pal_v(&mut msac, usize::from(sz), bpc, &mut pal_v);
            for idx in 0..usize::from(sz) {
                assert!(pal_v[idx].into() <= max_val);
            }
        }

        // Exercise several bit patterns covering both cache-only, mixed delta,
        // max saturation, and V-plane delta vs raw paths.
        for pattern in [
            [0x00u8; 32],
            [0xffu8; 32],
            [0x5au8; 32],
            [0xa5u8; 32],
            [0x13u8; 32],
        ] {
            run_case::<u8>(8, &pattern);
            run_case::<u16>(10, &pattern);
            run_case::<u16>(12, &pattern);
        }
    }

    #[test]
    fn backup_ipred_edge_supports_all_layouts_and_positive_and_negative_strides() {
        struct StridedEdgeTarget<P: ReconPixel> {
            planes: [Vec<P>; 3],
            origins: [usize; 3],
            strides: [isize; 3],
            ipred_edge: [Vec<P>; 3],
        }

        impl<P: ReconPixel> BackupIpredEdgeTarget for StridedEdgeTarget<P> {
            fn copy_edge_row(
                &mut self,
                plane: usize,
                dst_off_px: isize,
                src_row_px: isize,
                src_col_px: isize,
                len_px: usize,
            ) {
                let src_start = (self.origins[plane] as isize
                    + src_row_px * self.strides[plane]
                    + src_col_px) as usize;
                let dst_start = dst_off_px as usize;
                self.ipred_edge[plane][dst_start..dst_start + len_px]
                    .copy_from_slice(&self.planes[plane][src_start..src_start + len_px]);
            }
        }

        fn check<P: ReconPixel>(layout: Dav1dPixelLayout, negative_stride: bool) {
            let ss_ver = i32::from(layout == DAV1D_PIXEL_LAYOUT_I420);
            let ss_hor = i32::from(layout != DAV1D_PIXEL_LAYOUT_I444);
            let w_y = 128usize;
            let h_y = 128usize;
            let w_uv = w_y >> ss_hor;
            let h_uv = h_y >> ss_ver;

            let make_plane = |w: usize, h: usize, base: i32| -> (Vec<P>, usize, isize) {
                let mut buf = vec![P::ZERO; w * h];
                let (origin, stride) = if negative_stride {
                    ((h - 1) * w, -(w as isize))
                } else {
                    (0, w as isize)
                };
                for r in 0..h {
                    for c in 0..w {
                        let idx = (origin as isize + r as isize * stride + c as isize) as usize;
                        buf[idx] = P::from_i32((base + (r * 3 + c) as i32) & 0xff);
                    }
                }
                (buf, origin, stride)
            };

            let (p0, o0, s0) = make_plane(w_y, h_y, 1);
            let (p1, o1, s1) = make_plane(w_uv, h_uv, 50);
            let (p2, o2, s2) = make_plane(w_uv, h_uv, 100);
            let mut target = StridedEdgeTarget {
                planes: [p0, p1, p2],
                origins: [o0, o1, o2],
                strides: [s0, s1, s2],
                ipred_edge: [vec![P::ZERO; 512], vec![P::ZERO; 512], vec![P::ZERO; 512]],
            };

            let cfg = BackupIpredEdgeConfig {
                by: 16, // sby = 1 for 64x64 SB
                sb_shift: 4,
                sb_step: 16,
                sb128w: 1,
                tiling_col_start: 4,
                tiling_col_end: 20,
                layout,
            };
            backup_ipred_edge(&mut target, &cfg);

            // Luma bottom row of sby=1 is row (16 + 16) * 4 - 1 = 127, cols 16..80.
            let sby_off = 128usize;
            for c in 16..80usize {
                assert_eq!(
                    target.ipred_edge[0][sby_off + c],
                    P::from_i32((1 + (127 * 3 + c) as i32) & 0xff)
                );
            }
            if layout == DAV1D_PIXEL_LAYOUT_I400 {
                assert!(target.ipred_edge[1].iter().all(|&v| v == P::ZERO));
            } else {
                let uv_row = ((128 >> ss_ver) - 1) as usize;
                let uv_c0 = 16 >> ss_hor;
                let uv_c1 = 80 >> ss_hor;
                for c in uv_c0..uv_c1 {
                    assert_eq!(
                        target.ipred_edge[1][sby_off + c],
                        P::from_i32((50 + (uv_row * 3 + c) as i32) & 0xff)
                    );
                    assert_eq!(
                        target.ipred_edge[2][sby_off + c],
                        P::from_i32((100 + (uv_row * 3 + c) as i32) & 0xff)
                    );
                }
            }
        }

        for layout in [
            DAV1D_PIXEL_LAYOUT_I400,
            DAV1D_PIXEL_LAYOUT_I420,
            DAV1D_PIXEL_LAYOUT_I422,
            DAV1D_PIXEL_LAYOUT_I444,
        ] {
            for neg in [false, true] {
                check::<u8>(layout, neg);
                check::<u16>(layout, neg);
            }
        }
    }

    #[test]
    fn filter_sbrow_orchestrates_deblock_cdef_resize_and_lr() {
        #[derive(Debug, PartialEq, Eq)]
        enum FilterCall {
            DeblockCols(isize, isize, isize, i32),
            DeblockRows(isize, isize, isize, i32),
            CopyLpf(isize, isize, i32),
            Cdef(isize, isize, isize, i32, i32, i32, i32),
            Resize(usize, isize, i32, i32, i32),
            Lr(isize, isize, i32),
        }
        struct RecordingFilter(Vec<FilterCall>);
        impl FilterSbrowBackend for RecordingFilter {
            fn loopfilter_sbrow_cols(&mut self, y: isize, y_uv: isize, mask_idx: isize, sby: i32) {
                self.0.push(FilterCall::DeblockCols(y, y_uv, mask_idx, sby));
            }
            fn loopfilter_sbrow_rows(&mut self, y: isize, y_uv: isize, mask_idx: isize, sby: i32) {
                self.0.push(FilterCall::DeblockRows(y, y_uv, mask_idx, sby));
            }
            fn copy_lpf(&mut self, y: isize, y_uv: isize, sby: i32) {
                self.0.push(FilterCall::CopyLpf(y, y_uv, sby));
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
                self.0.push(FilterCall::Cdef(
                    y,
                    y_uv,
                    mask_idx,
                    row_start,
                    row_end,
                    damping_flag,
                    sby,
                ));
            }
            fn resize_plane(
                &mut self,
                plane: usize,
                row_start: isize,
                dst_w: i32,
                n_lines: i32,
                src_w: i32,
            ) {
                self.0
                    .push(FilterCall::Resize(plane, row_start, dst_w, n_lines, src_w));
            }
            fn lr_sbrow(&mut self, y: isize, y_uv: isize, sby: i32) {
                self.0.push(FilterCall::Lr(y, y_uv, sby));
            }
        }

        let cfg = FilterSbrowConfig {
            inloop_filters: DAV1D_INLOOPFILTER_DEBLOCK
                | DAV1D_INLOOPFILTER_CDEF
                | DAV1D_INLOOPFILTER_RESTORATION,
            level_y: [10, 0],
            sb_step: 16,
            sb128w: 2,
            sb128: false,
            sbh: 2,
            bw: 32,
            bh: 30,
            cur_h: 120,
            sr_cur_w: 256,
            width0: 128,
            width1: 256,
            layout: DAV1D_PIXEL_LAYOUT_I420,
            cdef_enabled: true,
            restore_planes: 7,
        };

        // sby = 0: must NOT invoke previous-row CDEF (no negative prev_mask).
        let mut rec0 = RecordingFilter(Vec::new());
        filter_sbrow(&mut rec0, &cfg, 0);
        assert_eq!(
            rec0.0,
            vec![
                FilterCall::DeblockCols(0, 0, 0, 0),
                FilterCall::DeblockRows(0, 0, 0, 0),
                FilterCall::CopyLpf(0, 0, 0),
                FilterCall::Cdef(0, 0, 0, 0, 14, 0, 0),
                FilterCall::Resize(0, 0, 256, 56, 128),
                FilterCall::Resize(1, 0, 128, 28, 64),
                FilterCall::Resize(2, 0, 128, 28, 64),
                FilterCall::Lr(0, 0, 0),
            ]
        );

        // sby = 1 (last sbrow): invokes both prev-row CDEF at y-8 and remaining rows clamped to bh=30.
        let mut rec1 = RecordingFilter(Vec::new());
        filter_sbrow(&mut rec1, &cfg, 1);
        assert_eq!(
            rec1.0,
            vec![
                FilterCall::DeblockCols(64, 32, 0, 1),
                FilterCall::DeblockRows(64, 32, 0, 1),
                FilterCall::CopyLpf(64, 32, 1),
                FilterCall::Cdef(56, 28, 0, 14, 16, 1, 1),
                FilterCall::Cdef(64, 32, 0, 16, 30, 0, 1),
                FilterCall::Resize(0, 56, 256, 64, 128),
                FilterCall::Resize(1, 28, 128, 32, 64),
                FilterCall::Resize(2, 28, 128, 32, 64),
                FilterCall::Lr(64, 32, 1),
            ]
        );
    }

    #[test]
    fn recon_b_intra_covers_cfl_and_palette_for_8bpc_and_16bpc() {
        fn check<P: ReconPixel>() {
            let cfg = IntraFrameConfig {
                bw: 16,
                bh: 16,
                layout: DAV1D_PIXEL_LAYOUT_I420,
                intra_edge_filter: true,
            };

            // CfL with U alpha != 0 and V alpha == 0 (V falls back to DC intra_pred).
            let mut b_cfl = MockReconBackend::<P>::new(64, 64);
            b_cfl.a_intra[0] = 1;
            b_cfl.a_mode[0] = SMOOTH_PRED as u8;
            let block = IntraBlockParams {
                seg_id: 0,
                skip: true,
                tx: TX_8X8,
                uvtx: TX_4X4,
                y_mode: VERT_PRED as u8,
                uv_mode: CFL_PRED as u8,
                y_angle: 0,
                uv_angle: 0,
                pal_sz: [0, 0],
                cfl_alpha: [4, 0],
            };
            recon_b_intra(
                &mut b_cfl,
                &cfg,
                0,
                0,
                BS_8x8,
                EDGE_I444_TOP_HAS_RIGHT | EDGE_I444_LEFT_HAS_BOTTOM,
                &block,
            );
            assert!(b_cfl.events.contains(&Event::CflAc {
                y_row_px: 0,
                y_col_px: 0,
                w_pad: 0,
                h_pad: 0,
                cw: 4,
                ch: 4,
            }));
            assert!(b_cfl.events.contains(&Event::CflPred {
                uv_pl: 0,
                uv_row_px: 0,
                uv_col_px: 0,
                alpha: 4,
            }));
            // V plane had alpha == 0 -> falls back to DC intra_pred on plane 2.
            assert!(b_cfl.events.iter().any(|e| matches!(
                e,
                Event::IntraPred {
                    plane: 2,
                    mode,
                    ..
                } if *mode == DC_PRED
            )));
            assert_eq!(b_cfl.a_lcoef[0..2], [0x40, 0x40]);

            // Palette on both Y and UV skips angular intra_pred completely.
            let mut b_pal = MockReconBackend::<P>::new(64, 64);
            let pal_block = IntraBlockParams {
                seg_id: 0,
                skip: false,
                tx: TX_8X8,
                uvtx: TX_4X4,
                y_mode: DC_PRED as u8,
                uv_mode: DC_PRED as u8,
                y_angle: 0,
                uv_angle: 0,
                pal_sz: [3, 2],
                cfl_alpha: [0, 0],
            };
            recon_b_intra(&mut b_pal, &cfg, 0, 0, BS_8x8, 0, &pal_block);
            assert!(b_pal.events.contains(&Event::PalPred {
                plane: 0,
                row_px: 0,
                col_px: 0,
                w: 8,
                h: 8,
            }));
            assert!(b_pal.events.contains(&Event::PalPred {
                plane: 1,
                row_px: 0,
                col_px: 0,
                w: 4,
                h: 4,
            }));
            assert!(b_pal.events.contains(&Event::PalPred {
                plane: 2,
                row_px: 0,
                col_px: 0,
                w: 4,
                h: 4,
            }));
            assert!(!b_pal
                .events
                .iter()
                .any(|e| matches!(e, Event::IntraPred { .. })));
        }

        check::<u8>();
        check::<u16>();
    }

    #[test]
    fn recon_b_inter_covers_obmc_interintra_compound_warp_sub8x8_and_coef_tree() {
        fn check<P: ReconPixel>() {
            let cfg = InterFrameConfig {
                bw: 32,
                bh: 32,
                cur_w: 128,
                cur_h: 128,
                layout: DAV1D_PIXEL_LAYOUT_I420,
                super_res_enabled: false,
                tiling_col_start: 0,
                tiling_row_start: 0,
                gmv_warp_allowed: [1, 0, 0, 0, 0, 0, 0],
            };

            // 1. OBMC + InterIntra Wedge + recursive read_coef_tree with txtp_map -> chroma.
            let mut b = MockReconBackend::<P>::new(128, 128);
            b.next_txtp = 5;
            let neighbor = refmvs_block {
                mv: refmvs_mvpair {
                    mv: [mv::yx(4, 8), mv::ZERO],
                },
                ref_0: refmvs_refpair { ref_0: [1, -1] },
                bs: BS_8x8 as u8,
                mf: 0,
            };
            // bx = 4, by = 4 -> r_base = 9; top at (8, 5), left at (10, 3).
            b.refmvs.push(((8, 5), neighbor));
            b.refmvs.push(((10, 3), neighbor));

            let obmc_block = InterBlockParams {
                pred: InterPredKind::Single {
                    ref_idx: 0,
                    mv: mv::yx(0, 0),
                    filter_2d: FILTER_2D_8TAP_REGULAR,
                    inter_mode: 0,
                    motion_mode: MM_OBMC as u8,
                    interintra: Some(InterIntraKind::Wedge {
                        mode: II_DC_PRED as u8,
                        wedge_idx: 2,
                    }),
                },
                residual: Some(InterResidualParams {
                    seg_id: 0,
                    max_ytx: TX_16X16,
                    uvtx: TX_8X8,
                    tx_split: [1, 0], // split 16x16 into four 8x8 sub-transforms
                }),
            };
            recon_b_inter(&mut b, &cfg, 4, 4, BS_16x16, &obmc_block);
            assert!(b
                .events
                .iter()
                .any(|e| matches!(e, Event::BlendH { plane: 0, .. })));
            assert!(b
                .events
                .iter()
                .any(|e| matches!(e, Event::BlendV { plane: 0, .. })));
            assert!(b
                .events
                .iter()
                .any(|e| matches!(e, Event::InterIntraPred { plane: 0, .. })));
            assert!(b
                .events
                .iter()
                .any(|e| matches!(e, Event::Blend { plane: 0, .. })));
            // 4 luma 8x8 sub-transforms + 2 chroma 8x8 transforms = 6 itxfm_add calls.
            let itx_count = b
                .events
                .iter()
                .filter(|e| matches!(e, Event::ItxfmAdd { .. }))
                .count();
            assert_eq!(itx_count, 6);
            // txtp_map propagated luma txtp = 5 into both U and V inter chroma decodes.
            assert_eq!(b.decoded_chroma_in_txtp, vec![5, 5]);

            // 2. Compound Seg (w_mask + mask_seg) and Compound Wedge (mask_slice).
            for kind in [
                CompoundKind::Avg,
                CompoundKind::WeightedAvg,
                CompoundKind::Seg { mask_sign: 1 },
                CompoundKind::Wedge {
                    mask_sign: 0,
                    wedge_idx: 3,
                },
            ] {
                let mut bc = MockReconBackend::<P>::new(128, 128);
                let comp_block = InterBlockParams {
                    pred: InterPredKind::Compound {
                        ref_idx: [0, 1],
                        mv: [mv::yx(0, 0), mv::yx(8, -8)],
                        filter_2d: FILTER_2D_8TAP_REGULAR,
                        inter_mode: GLOBALMV_GLOBALMV as u8,
                        kind,
                    },
                    residual: None,
                };
                recon_b_inter(&mut bc, &cfg, 4, 4, BS_16x16, &comp_block);
                // ref 0 allows gmv warp -> warp8x8; ref 1 uses standard mc.
                assert!(bc.events.iter().any(|e| matches!(e, Event::Warp8x8 { .. })));
                assert!(bc.events.iter().any(|e| matches!(e, Event::Mc { .. })));
                match kind {
                    CompoundKind::Avg => {
                        assert!(bc
                            .events
                            .iter()
                            .any(|e| matches!(e, Event::Avg { plane: 0, .. })));
                        assert!(bc
                            .events
                            .iter()
                            .any(|e| matches!(e, Event::Avg { plane: 2, .. })));
                    }
                    CompoundKind::WeightedAvg => {
                        assert!(bc.events.iter().any(|e| matches!(
                            e,
                            Event::WAvg {
                                plane: 0,
                                weight: 9,
                                ..
                            }
                        )));
                    }
                    CompoundKind::Seg { .. } => {
                        assert!(bc
                            .events
                            .iter()
                            .any(|e| matches!(e, Event::WMask { mask_sign: 1, .. })));
                        assert!(bc
                            .events
                            .iter()
                            .any(|e| matches!(e, Event::MaskSeg { plane: 1, .. })));
                    }
                    CompoundKind::Wedge { .. } => {
                        assert!(bc
                            .events
                            .iter()
                            .any(|e| matches!(e, Event::MaskSlice { plane: 0, .. })));
                        assert!(bc
                            .events
                            .iter()
                            .any(|e| matches!(e, Event::MaskSlice { plane: 2, .. })));
                    }
                    CompoundKind::Other => {}
                }
            }

            // 3. Scaled MC triggering emu_edge (stride 320).
            let mut bs_scaled = MockReconBackend::<P>::new(64, 64);
            bs_scaled.svc_params = [
                ScalableMotionParams {
                    scale: 0x2000,
                    step: 512,
                },
                ScalableMotionParams {
                    scale: 0x2000,
                    step: 512,
                },
            ];
            let scaled_block = InterBlockParams {
                pred: InterPredKind::Single {
                    ref_idx: 0,
                    mv: mv::yx(-64, -64),
                    filter_2d: FILTER_2D_8TAP_REGULAR,
                    inter_mode: 0,
                    motion_mode: MM_TRANSLATION as u8,
                    interintra: None,
                },
                residual: None,
            };
            recon_b_inter(&mut bs_scaled, &cfg, 0, 0, BS_8x8, &scaled_block);
            assert!(bs_scaled.events.iter().any(|e| matches!(
                e,
                Event::EmuEdge {
                    emu_stride_px: 320,
                    ..
                }
            )));
            assert!(bs_scaled
                .events
                .iter()
                .any(|e| matches!(e, Event::McScaled { .. })));

            // 4. Sub8x8 4x4 chroma MC at odd (bx=5, by=5) with TL, L, T inter neighbors.
            let mut b_sub = MockReconBackend::<P>::new(128, 128);
            let sub_nb = refmvs_block {
                mv: refmvs_mvpair {
                    mv: [mv::yx(0, 0), mv::ZERO],
                },
                ref_0: refmvs_refpair { ref_0: [1, -1] },
                bs: BS_4x4 as u8,
                mf: 0,
            };
            // by = 5 -> row0 = 10, row_m1 = 9; bx = 5 -> left (10,4), top (9,5), tl (9,4).
            b_sub.refmvs.push(((10, 4), sub_nb));
            b_sub.refmvs.push(((9, 5), sub_nb));
            b_sub.refmvs.push(((9, 4), sub_nb));
            let sub_block = InterBlockParams {
                pred: InterPredKind::Single {
                    ref_idx: 0,
                    mv: mv::yx(0, 0),
                    filter_2d: FILTER_2D_8TAP_REGULAR,
                    inter_mode: 0,
                    motion_mode: MM_TRANSLATION as u8,
                    interintra: None,
                },
                residual: None,
            };
            recon_b_inter(&mut b_sub, &cfg, 5, 5, BS_4x4, &sub_block);
            // 1 luma MC + 4 quadrants * 2 chroma planes = 9 MC calls total.
            let mc_count = b_sub
                .events
                .iter()
                .filter(|e| matches!(e, Event::Mc { .. }))
                .count();
            assert_eq!(mc_count, 9);
            assert_eq!(b_sub.tl_filter, FILTER_2D_8TAP_REGULAR);
        }

        check::<u8>();
        check::<u16>();
    }
}
