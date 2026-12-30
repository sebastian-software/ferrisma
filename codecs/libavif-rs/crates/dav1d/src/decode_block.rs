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

//! Safe block-level symbol decoding, palette index ordering/decoding, variable
//! transform tree decoding, and intra/intrabc/inter block orchestration ported
//! from upstream `src/decode.c`.

#![forbid(unsafe_code)]

use core::mem::MaybeUninit;

use crate::common::pal::{pal_idx_finish, pal_idx_finish_in_place};
use crate::common::refmvs::dav1d_refmvs_find;
use crate::common::tables::{
    dav1d_block_dimensions, dav1d_comp_inter_pred_modes, dav1d_filter_2d, dav1d_intra_mode_context,
    dav1d_max_txfm_size_for_bs, dav1d_txfm_dimensions, dav1d_wedge_ctx_lut,
    dav1d_ymode_size_context,
};
use crate::decode_mode::{
    av1_get_bwd_ref_1_ctx, av1_get_bwd_ref_ctx, av1_get_fwd_ref_1_ctx, av1_get_fwd_ref_2_ctx,
    av1_get_fwd_ref_ctx, av1_get_ref_ctx, av1_get_uni_p1_ctx, decode_bools, decode_uniform,
    derive_warpmv, find_matching_ref, fix_mv_precision, get_comp_ctx, get_comp_dir_ctx,
    get_drl_context, get_filter_ctx, get_gmv_2d, get_intra_ctx, get_jnt_comp_ctx,
    get_mask_comp_ctx, get_tx_ctx, iclip, imax, imin, neg_deinterleave, read_mv_residual, ulog2,
    NeighborRefs, CFL_ALLOWED_MASK, INTERINTRA_ALLOWED_MASK, WEDGE_ALLOWED_MASK,
};
use crate::types::{
    mv, refmvs_block, refmvs_candidate, refmvs_mvpair, refmvs_refpair, Av1BlockIntra, BS_128x128,
    BS_64x64, BlockLevel, BlockPartition, BlockSize, CdfContext, Dav1dFilterMode, Dav1dFrameHeader,
    Dav1dPixelLayout, Dav1dSequenceHeader, Dav1dTileStateTiling, Dav1dWarpedMotionParams,
    EdgeFlags, Msac, RectTxfmSize, RefMvsFrame, RefMvsTile, CFL_PRED, COMP_INTER_AVG,
    COMP_INTER_NONE, COMP_INTER_SEG, COMP_INTER_WEDGE, COMP_INTER_WEIGHTED_AVG,
    DAV1D_FILTER_8TAP_REGULAR, DAV1D_FILTER_SWITCHABLE, DAV1D_MAX_SEGMENTS,
    DAV1D_PIXEL_LAYOUT_I400, DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I444, DAV1D_TX_SWITCHABLE,
    DAV1D_WM_TYPE_TRANSLATION, DC_PRED, FILTER_PRED, GLOBALMV, GLOBALMV_GLOBALMV,
    INTER_INTRA_BLEND, INTER_INTRA_NONE, INTER_INTRA_WEDGE, MM_TRANSLATION, MM_WARP, NEARER_DRL,
    NEARESTMV, NEARESTMV_NEARESTMV, NEAREST_DRL, NEARISH_DRL, NEARMV, NEAR_DRL, NEWMV, NEWMV_NEWMV,
    N_COMP_INTER_PRED_MODES, N_INTER_INTRA_PRED_MODES, N_INTRA_PRED_MODES, N_UV_INTRA_PRED_MODES,
    TX_4X4, TX_64X64, TX_8X8, VERT_LEFT_PRED, VERT_PRED,
};

/// Common header fields of a decoded block (matches `Av1Block` prefix).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BlockCommon {
    pub bl: u8,
    pub bs: u8,
    pub bp: u8,
    pub intra: u8,
    pub seg_id: u8,
    pub skip_mode: u8,
    pub skip: u8,
    pub uvtx: u8,
}

/// Safe, union-free representation of inter/intrabc block parameters.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct InterBlockInfo {
    pub mv: [mv; 2],
    pub wedge_idx: u8,
    pub mask_sign: u8,
    pub interintra_mode: u8,
    pub comp_type: u8,
    pub inter_mode: u8,
    pub motion_mode: u8,
    pub drl_idx: u8,
    pub ref_0: [i8; 2],
    pub max_ytx: u8,
    pub filter2d: u8,
    pub interintra_type: u8,
    pub tx_split0: u8,
    pub tx_split1: u16,
}

/// Narrow boundary trait connecting safe block decoding to `Dav1dTaskContext`,
/// `Dav1dTileState`, `Dav1dFrameContext`, and `f.bd_fn.*` adapters.
///
/// Every above-context (`t.a`) read and write is strictly scoped to active tile
/// columns so neighboring SB64 tile workers sharing one 128-px `BlockContext`
/// never form overlapping borrows.
#[allow(clippy::too_many_arguments)]
pub(crate) trait DecodeBlockBackend {
    fn seq_hdr(&self) -> &Dav1dSequenceHeader;
    fn frame_hdr(&self) -> &Dav1dFrameHeader;
    fn layout(&self) -> Dav1dPixelLayout;
    fn bw(&self) -> i32;
    fn bh(&self) -> i32;
    fn tiling(&self) -> Dav1dTileStateTiling;
    fn svc_scale_x(&self, ref_idx: usize) -> i32;
    fn ref_frame_offset(&self, ref_idx: usize) -> u8;
    fn rf(&self) -> &RefMvsFrame;
    fn rt(&self) -> &RefMvsTile;

    fn bx(&self) -> i32;
    fn by(&self) -> i32;
    fn set_bx(&mut self, bx: i32);
    fn set_by(&mut self, by: i32);

    // Single-cell above (`t.a`) and left (`t.l`) context reads.
    fn a_seg_pred(&self, bx4: usize) -> u8;
    fn l_seg_pred(&self, by4: usize) -> u8;
    fn a_skip_mode(&self, bx4: usize) -> u8;
    fn l_skip_mode(&self, by4: usize) -> u8;
    fn a_skip(&self, bx4: usize) -> u8;
    fn l_skip(&self, by4: usize) -> u8;
    fn a_intra(&self, bx4: usize) -> u8;
    fn l_intra(&self, by4: usize) -> u8;
    fn a_mode(&self, bx4: usize) -> u8;
    fn l_mode(&self, by4: usize) -> u8;
    fn a_pal_sz(&self, bx4: usize) -> u8;
    fn l_pal_sz(&self, by4: usize) -> u8;
    fn a_tx_intra(&self, bx4: usize) -> i8;
    fn l_tx_intra(&self, by4: usize) -> i8;
    fn a_tx(&self, bx4: usize) -> i8;
    fn l_tx(&self, by4: usize) -> i8;
    fn a_neighbor_refs(&self, bx4: usize) -> NeighborRefs;
    fn l_neighbor_refs(&self, by4: usize) -> NeighborRefs;
    fn a_filter_ref(&self, bx4: usize, dir: usize) -> ([i8; 2], u8);
    fn l_filter_ref(&self, by4: usize, dir: usize) -> ([i8; 2], u8);
    fn a_intra_has_odd_zero(&self, bx4: usize, half_w4: usize) -> bool;
    fn l_intra_has_odd_zero(&self, by4: usize, half_h4: usize) -> bool;

    // Scoped above (`t.a`) and left (`t.l`) context updates.
    fn fill_tx(
        &mut self,
        bx4: usize,
        log2_w: usize,
        a_val: i8,
        by4: usize,
        log2_h: usize,
        l_val: i8,
    );
    fn fill_uvmode(&mut self, cbx4: usize, log2_cw: usize, cby4: usize, log2_ch: usize, val: u8);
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
    );
    fn update_intrabc_ctx(
        &mut self,
        bx4: usize,
        by4: usize,
        log2_w: usize,
        log2_h: usize,
        seg_pred: u8,
        skip: u8,
    );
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
    );

    // Entropy / CDF / scratch borrows (never held across `bd_fn` calls).
    fn with_msac_cdf<R>(&mut self, f: impl FnOnce(&mut Msac<'_>, &mut CdfContext) -> R) -> R;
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
    ) -> R;

    // Segmap, CDEF index, delta-q / delta-lf, noskip mask, LF mask, warpmv, refmvs.
    fn prev_segmap_get(&self, by: i32, bx: i32, w4: i32, h4: i32) -> Option<u32>;
    fn cur_segmap_predict(&self, by: i32, bx: i32, have_top: bool, have_left: bool)
        -> (u32, usize);
    fn cur_segmap_fill(&mut self, by: i32, bx: i32, log2_w: usize, bh4: i32, seg_id: u8);

    fn cdef_idx_is_unset(&self, idx: usize) -> bool;
    fn set_cdef_idx(&mut self, idx: usize, bw4: i32, bh4: i32, val: i8);

    fn last_qidx(&self) -> i32;
    fn set_last_qidx(&mut self, qidx: i32);
    fn last_delta_lf(&self) -> [i8; 4];
    fn set_last_delta_lf(&mut self, delta_lf: [i8; 4]);
    fn update_tile_quant_and_lf(&mut self, prev_qidx: i32, prev_delta_lf: [i8; 4]);

    fn read_pal_plane(
        &mut self,
        common: &BlockCommon,
        intra: &mut Av1BlockIntra,
        pl: i32,
        sz_ctx: i32,
        bx4: i32,
        by4: i32,
    );
    fn read_pal_uv(
        &mut self,
        common: &BlockCommon,
        intra: &mut Av1BlockIntra,
        sz_ctx: i32,
        bx4: i32,
        by4: i32,
    );
    fn copy_pal_block_y(&mut self, bx4: i32, by4: i32, bw4: i32, bh4: i32);
    fn copy_pal_block_uv(&mut self, bx4: i32, by4: i32, bw4: i32, bh4: i32);

    fn recon_b_intra(
        &mut self,
        bs: BlockSize,
        intra_edge_flags: EdgeFlags,
        common: &BlockCommon,
        intra: &Av1BlockIntra,
    );
    fn recon_b_inter(&mut self, bs: BlockSize, common: &BlockCommon, inter: &InterBlockInfo)
        -> i32;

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
    );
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
    );

    fn set_warpmv(&mut self, wm: Dav1dWarpedMotionParams);
    fn splat_mv(&mut self, rmv: refmvs_block, bw4: i32, bh4: i32);
    fn set_noskip_mask(&mut self, bx4: usize, by4: usize, bw4: usize, bh4: usize);
}

/// Computes the per-pixel palette color index ordering and context along
/// anti-diagonal `i` for columns `j` from `first` down to `last`.
pub(crate) fn order_palette(
    pal_idx: &[u8],
    stride: usize,
    i: usize,
    first: usize,
    last: usize,
    order: &mut [[u8; 8]; 64],
    ctx: &mut [u8; 64],
) {
    let mut n = 0usize;
    let mut j = first;
    loop {
        let y = i - j;
        let have_top = y > 0;
        let have_left = j > 0;
        debug_assert!(have_left || have_top);

        let mut mask = 0u32;
        let mut o_idx = 0usize;
        let mut push_color = |v: u8| {
            debug_assert!(v < 8);
            order[n][o_idx] = v;
            o_idx += 1;
            mask |= 1u32 << v;
        };

        if !have_left {
            ctx[n] = 0;
            push_color(pal_idx[(y - 1) * stride + j]);
        } else if !have_top {
            ctx[n] = 0;
            push_color(pal_idx[y * stride + (j - 1)]);
        } else {
            let l = pal_idx[y * stride + (j - 1)];
            let t = pal_idx[(y - 1) * stride + j];
            let tl = pal_idx[(y - 1) * stride + (j - 1)];
            let same_t_l = t == l;
            let same_t_tl = t == tl;
            let same_l_tl = l == tl;
            if same_t_l && same_t_tl && same_l_tl {
                ctx[n] = 4;
                push_color(t);
            } else if same_t_l {
                ctx[n] = 3;
                push_color(t);
                push_color(tl);
            } else if same_t_tl || same_l_tl {
                ctx[n] = 2;
                push_color(tl);
                push_color(if same_t_tl { l } else { t });
            } else {
                ctx[n] = 1;
                push_color(t.min(l));
                push_color(t.max(l));
                push_color(tl);
            }
        }

        for bit in 0u8..8 {
            if (mask & (1u32 << bit)) == 0 {
                order[n][o_idx] = bit;
                o_idx += 1;
            }
        }
        debug_assert_eq!(o_idx, 8);

        n += 1;
        if j == last {
            break;
        }
        j -= 1;
    }
}

/// Decodes palette color indices for plane `pl` (`0` = Y, `1` = UV) and packs
/// them into the destination palette index buffer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn read_pal_indices<B: DecodeBlockBackend>(
    backend: &mut B,
    pal_sz: usize,
    pl: usize,
    w4: usize,
    h4: usize,
    bw4: usize,
    bh4: usize,
) {
    let bw = bw4 * 4;
    let bh = bh4 * 4;
    let w = w4 * 4;
    let h = h4 * 4;

    backend.with_pal_decode_ctx(pl != 0, |msac, cdf, pal_tmp, order, ctx, dst_opt| {
        pal_tmp[0] = decode_uniform(msac, pal_sz as u32) as u8;
        let color_map_cdf = &mut cdf.m.color_map[pl][pal_sz - 2];

        for i in 1..(4 * (w4 + h4) - 1) {
            let first = i.min(w - 1);
            let last = (i + 1).saturating_sub(h);
            order_palette(pal_tmp, bw, i, first, last, order, ctx);

            let mut m = 0usize;
            let mut j = first;
            loop {
                let color_idx = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    msac,
                    &mut color_map_cdf[ctx[m] as usize],
                    pal_sz - 1,
                ) as usize;
                pal_tmp[(i - j) * bw + j] = order[m][color_idx];
                m += 1;
                if j == last {
                    break;
                }
                j -= 1;
            }
        }

        if let Some(dst) = dst_opt {
            pal_idx_finish(&mut dst[..(bw / 2) * bh], &pal_tmp[..bw * h], bw, bh, w, h);
        } else {
            let buf_len = (bw * h).max((bw / 2) * bh);
            pal_idx_finish_in_place(&mut pal_tmp[..buf_len], bw, bh, w, h);
        }
    });
}

/// Recursively decodes one inter variable transform split tree node.
pub(crate) fn read_tx_tree<B: DecodeBlockBackend>(
    backend: &mut B,
    from: RectTxfmSize,
    depth: i32,
    masks: &mut [u16; 2],
    x_off: i32,
    y_off: i32,
) {
    let bx4 = (backend.bx() & 31) as usize;
    let by4 = (backend.by() & 31) as usize;
    let t_dim = &dav1d_txfm_dimensions[from as usize];
    let txw = i32::from(t_dim.lw);
    let txh = i32::from(t_dim.lh);

    let is_split = if depth < 2 && from > TX_4X4 {
        let cat = (2 * (TX_64X64 as i32 - i32::from(t_dim.max)) - depth) as usize;
        let a = usize::from(i32::from(backend.a_tx(bx4)) < txw);
        let l = usize::from(i32::from(backend.l_tx(by4)) < txh);
        let split = backend.with_msac_cdf(|msac, cdf| {
            crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut cdf.m.txpart[cat][a + l])
                != 0
        });
        if split {
            masks[depth as usize] |= 1u16 << (y_off * 4 + x_off);
        }
        split
    } else {
        false
    };

    if is_split && u32::from(t_dim.max) > TX_8X8 {
        let sub = RectTxfmSize::from(t_dim.sub);
        let sub_t_dim = &dav1d_txfm_dimensions[sub as usize];
        let txsw = i32::from(sub_t_dim.w);
        let txsh = i32::from(sub_t_dim.h);
        let bw = backend.bw();
        let bh = backend.bh();

        read_tx_tree(backend, sub, depth + 1, masks, x_off * 2, y_off * 2);
        let bx0 = backend.bx();
        let by0 = backend.by();
        backend.set_bx(bx0 + txsw);
        if txw >= txh && backend.bx() < bw {
            read_tx_tree(backend, sub, depth + 1, masks, x_off * 2 + 1, y_off * 2);
        }
        backend.set_bx(bx0);
        backend.set_by(by0 + txsh);
        if txh >= txw && backend.by() < bh {
            read_tx_tree(backend, sub, depth + 1, masks, x_off * 2, y_off * 2 + 1);
            backend.set_bx(bx0 + txsw);
            if txw >= txh && backend.bx() < bw {
                read_tx_tree(backend, sub, depth + 1, masks, x_off * 2 + 1, y_off * 2 + 1);
            }
            backend.set_bx(bx0);
        }
        backend.set_by(by0);
    } else {
        let a_val = if is_split { TX_4X4 as i8 } else { txw as i8 };
        let l_val = if is_split { TX_4X4 as i8 } else { txh as i8 };
        backend.fill_tx(
            bx4,
            usize::from(t_dim.lw),
            a_val,
            by4,
            usize::from(t_dim.lh),
            l_val,
        );
    }
}

/// Decodes the variable transform split masks for an inter/intrabc block and
/// returns the chroma transform size (`uvtx`).
pub(crate) fn read_vartx_tree<B: DecodeBlockBackend>(
    backend: &mut B,
    inter: &mut InterBlockInfo,
    skip: u8,
    seg_id: u8,
    bs: BlockSize,
    bx4: usize,
    by4: usize,
) -> u8 {
    let b_dim = dav1d_block_dimensions[bs as usize];
    let bw4 = i32::from(b_dim[0]);
    let bh4 = i32::from(b_dim[1]);
    let mut tx_split = [0u16; 2];

    let (lossless, txfm_mode, layout) = {
        let fh = backend.frame_hdr();
        (
            fh.segmentation.lossless[seg_id as usize] != 0,
            fh.txfm_mode,
            backend.layout(),
        )
    };

    inter.max_ytx = dav1d_max_txfm_size_for_bs[bs as usize][0];
    let uvtx = if skip == 0 && (lossless || u32::from(inter.max_ytx) == TX_4X4) {
        inter.max_ytx = TX_4X4 as u8;
        if txfm_mode == DAV1D_TX_SWITCHABLE {
            backend.fill_tx(
                bx4,
                usize::from(b_dim[2]),
                TX_4X4 as i8,
                by4,
                usize::from(b_dim[3]),
                TX_4X4 as i8,
            );
        }
        TX_4X4 as u8
    } else if txfm_mode != DAV1D_TX_SWITCHABLE || skip != 0 {
        if txfm_mode == DAV1D_TX_SWITCHABLE {
            backend.fill_tx(
                bx4,
                usize::from(b_dim[2]),
                b_dim[2] as i8,
                by4,
                usize::from(b_dim[3]),
                b_dim[3] as i8,
            );
        }
        dav1d_max_txfm_size_for_bs[bs as usize][layout as usize]
    } else {
        debug_assert!(bw4 <= 16 || bh4 <= 16 || u32::from(inter.max_ytx) == TX_64X64);
        let ytx = &dav1d_txfm_dimensions[inter.max_ytx as usize];
        let ytx_w = i32::from(ytx.w);
        let ytx_h = i32::from(ytx.h);
        let orig_bx = backend.bx();
        let orig_by = backend.by();
        let mut y = 0i32;
        let mut y_off = 0i32;
        while y < bh4 {
            let mut x = 0i32;
            let mut x_off = 0i32;
            while x < bw4 {
                backend.set_bx(orig_bx + x);
                backend.set_by(orig_by + y);
                read_tx_tree(
                    backend,
                    RectTxfmSize::from(inter.max_ytx),
                    0,
                    &mut tx_split,
                    x_off,
                    y_off,
                );
                x += ytx_w;
                x_off += 1;
            }
            y += ytx_h;
            y_off += 1;
        }
        backend.set_bx(orig_bx);
        backend.set_by(orig_by);
        dav1d_max_txfm_size_for_bs[bs as usize][layout as usize]
    };

    debug_assert_eq!(tx_split[0] & !0x33u16, 0);
    inter.tx_split0 = tx_split[0] as u8;
    inter.tx_split1 = tx_split[1];
    uvtx
}

#[inline(always)]
fn splat_oneref_mv<B: DecodeBlockBackend>(
    backend: &mut B,
    bs: BlockSize,
    inter: &InterBlockInfo,
    bw4: i32,
    bh4: i32,
) {
    let mode = u32::from(inter.inter_mode);
    let tmpl = refmvs_block {
        mv: refmvs_mvpair {
            mv: [inter.mv[0], mv::ZERO],
        },
        ref_0: refmvs_refpair {
            ref_0: [
                inter.ref_0[0] + 1,
                if inter.interintra_type != 0 { 0 } else { -1 },
            ],
        },
        bs: bs as u8,
        mf: (u8::from(mode == GLOBALMV && imin(bw4, bh4) >= 2)) | (u8::from(mode == NEWMV) * 2),
    };
    backend.splat_mv(tmpl, bw4, bh4);
}

#[inline(always)]
fn splat_intrabc_mv<B: DecodeBlockBackend>(
    backend: &mut B,
    bs: BlockSize,
    inter: &InterBlockInfo,
    bw4: i32,
    bh4: i32,
) {
    let tmpl = refmvs_block {
        mv: refmvs_mvpair {
            mv: [inter.mv[0], mv::ZERO],
        },
        ref_0: refmvs_refpair { ref_0: [0, -1] },
        bs: bs as u8,
        mf: 0,
    };
    backend.splat_mv(tmpl, bw4, bh4);
}

#[inline(always)]
fn splat_tworef_mv<B: DecodeBlockBackend>(
    backend: &mut B,
    bs: BlockSize,
    inter: &InterBlockInfo,
    bw4: i32,
    bh4: i32,
) {
    debug_assert!(bw4 >= 2 && bh4 >= 2);
    let mode = u32::from(inter.inter_mode);
    let tmpl = refmvs_block {
        mv: refmvs_mvpair { mv: inter.mv },
        ref_0: refmvs_refpair {
            ref_0: [inter.ref_0[0] + 1, inter.ref_0[1] + 1],
        },
        bs: bs as u8,
        mf: u8::from(mode == GLOBALMV_GLOBALMV) | (u8::from(((1u32 << mode) & 0xbc) != 0) * 2),
    };
    backend.splat_mv(tmpl, bw4, bh4);
}

#[inline(always)]
fn splat_intraref<B: DecodeBlockBackend>(backend: &mut B, bs: BlockSize, bw4: i32, bh4: i32) {
    let tmpl = refmvs_block {
        mv: refmvs_mvpair {
            mv: [mv::INVALID, mv::ZERO],
        },
        ref_0: refmvs_refpair { ref_0: [0, -1] },
        bs: bs as u8,
        mf: 0,
    };
    backend.splat_mv(tmpl, bw4, bh4);
}

/// Decodes a single AV1 coding block at `(backend.bx(), backend.by())`.
///
/// Returns `0` on success or `-1` on bitstream error.
pub(crate) fn decode_b<B: DecodeBlockBackend>(
    backend: &mut B,
    bl: BlockLevel,
    bs: BlockSize,
    bp: BlockPartition,
    intra_edge_flags: EdgeFlags,
) -> i32 {
    let b_dim = dav1d_block_dimensions[bs as usize];
    let bx = backend.bx();
    let by = backend.by();
    let bx4 = (bx & 31) as usize;
    let by4 = (by & 31) as usize;
    let layout = backend.layout();
    let ss_ver = i32::from(layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(layout != DAV1D_PIXEL_LAYOUT_I444);
    let cbx4 = bx4 >> ss_hor;
    let cby4 = by4 >> ss_ver;
    let bw4 = i32::from(b_dim[0]);
    let bh4 = i32::from(b_dim[1]);
    let w4 = imin(bw4, backend.bw() - bx);
    let h4 = imin(bh4, backend.bh() - by);
    let cbw4 = (bw4 + ss_hor) >> ss_hor;
    let cbh4 = (bh4 + ss_ver) >> ss_ver;
    let tiling = backend.tiling();
    let have_left = bx > tiling.col_start;
    let have_top = by > tiling.row_start;
    let has_chroma = layout != DAV1D_PIXEL_LAYOUT_I400
        && (bw4 > ss_hor || (bx & 1) != 0)
        && (bh4 > ss_ver || (by & 1) != 0);
    let cw4 = (w4 + ss_hor) >> ss_hor;
    let ch4 = (h4 + ss_ver) >> ss_ver;

    let mut common = BlockCommon {
        bl: bl as u8,
        bs: bs as u8,
        bp: bp as u8,
        intra: 0,
        seg_id: 0,
        skip_mode: 0,
        skip: 0,
        uvtx: 0,
    };

    let (
        seg_enabled,
        seg_update_map,
        seg_preskip,
        seg_temporal,
        last_active_segid,
        skip_mode_enabled,
        cdef_n_bits,
        delta_q_present,
        delta_q_res_log2,
        delta_lf_present,
        delta_lf_multi,
        delta_lf_res_log2,
        is_inter_frame,
        allow_intrabc,
        sb128,
    ) = {
        let fh = backend.frame_hdr();
        let sh = backend.seq_hdr();
        (
            fh.segmentation.enabled != 0,
            fh.segmentation.update_map != 0,
            fh.segmentation.seg_data.preskip != 0,
            fh.segmentation.temporal != 0,
            fh.segmentation.seg_data.last_active_segid as u32,
            fh.skip_mode_enabled != 0,
            fh.cdef.n_bits as u32,
            fh.delta.q.present != 0,
            fh.delta.q.res_log2 as i32,
            fh.delta.lf.present != 0,
            fh.delta.lf.multi as usize,
            fh.delta.lf.res_log2 as i32,
            (fh.frame_type & 1) != 0,
            fh.allow_intrabc != 0,
            sh.sb128 != 0,
        )
    };

    let mut seg = None;
    let mut seg_pred = 0u8;

    if seg_enabled {
        if !seg_update_map {
            if let Some(seg_id) = backend.prev_segmap_get(by, bx, w4, h4) {
                if seg_id >= 8 {
                    return -1;
                }
                common.seg_id = seg_id as u8;
            } else {
                common.seg_id = 0;
            }
            seg = Some(backend.frame_hdr().segmentation.seg_data.d[common.seg_id as usize]);
        } else if seg_preskip {
            let use_temporal = if seg_temporal {
                let sp_ctx =
                    usize::from(backend.a_seg_pred(bx4)) + usize::from(backend.l_seg_pred(by4));
                seg_pred = backend.with_msac_cdf(|msac, cdf| {
                    crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.seg_pred[sp_ctx],
                    ) as u8
                });
                seg_pred != 0
            } else {
                false
            };

            if use_temporal {
                if let Some(seg_id) = backend.prev_segmap_get(by, bx, w4, h4) {
                    if seg_id >= 8 {
                        return -1;
                    }
                    common.seg_id = seg_id as u8;
                } else {
                    common.seg_id = 0;
                }
            } else {
                let (pred_seg_id, seg_ctx) =
                    backend.cur_segmap_predict(by, bx, have_top, have_left);
                let diff = backend.with_msac_cdf(|msac, cdf| {
                    crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                        msac,
                        &mut cdf.m.seg_id[seg_ctx],
                        (DAV1D_MAX_SEGMENTS - 1) as usize,
                    )
                });
                common.seg_id = neg_deinterleave(
                    diff as i32,
                    pred_seg_id as i32,
                    last_active_segid.wrapping_add(1) as i32,
                ) as u8;
                if u32::from(common.seg_id) > last_active_segid
                    || i32::from(common.seg_id) >= DAV1D_MAX_SEGMENTS
                {
                    common.seg_id = 0;
                }
            }
            seg = Some(backend.frame_hdr().segmentation.seg_data.d[common.seg_id as usize]);
        }
    } else {
        common.seg_id = 0;
    }

    if seg.is_none_or(|s| s.globalmv == 0 && s.ref_0 == -1 && s.skip == 0)
        && skip_mode_enabled
        && imin(bw4, bh4) > 1
    {
        let smctx = usize::from(backend.a_skip_mode(bx4)) + usize::from(backend.l_skip_mode(by4));
        common.skip_mode = backend.with_msac_cdf(|msac, cdf| {
            crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut cdf.m.skip_mode[smctx]) as u8
        });
    } else {
        common.skip_mode = 0;
    }

    if common.skip_mode != 0 || seg.is_some_and(|s| s.skip != 0) {
        common.skip = 1;
    } else {
        let sctx = usize::from(backend.a_skip(bx4)) + usize::from(backend.l_skip(by4));
        common.skip = backend.with_msac_cdf(|msac, cdf| {
            crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut cdf.m.skip[sctx]) as u8
        });
    }

    if seg_enabled && seg_update_map && !seg_preskip {
        let use_temporal = if common.skip == 0 && seg_temporal {
            let sp_ctx =
                usize::from(backend.a_seg_pred(bx4)) + usize::from(backend.l_seg_pred(by4));
            seg_pred = backend.with_msac_cdf(|msac, cdf| {
                crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut cdf.m.seg_pred[sp_ctx])
                    as u8
            });
            seg_pred != 0
        } else {
            false
        };

        if use_temporal {
            if let Some(seg_id) = backend.prev_segmap_get(by, bx, w4, h4) {
                if seg_id >= 8 {
                    return -1;
                }
                common.seg_id = seg_id as u8;
            } else {
                common.seg_id = 0;
            }
        } else {
            let (pred_seg_id, seg_ctx) = backend.cur_segmap_predict(by, bx, have_top, have_left);
            if common.skip != 0 {
                common.seg_id = pred_seg_id as u8;
            } else {
                let diff = backend.with_msac_cdf(|msac, cdf| {
                    crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                        msac,
                        &mut cdf.m.seg_id[seg_ctx],
                        (DAV1D_MAX_SEGMENTS - 1) as usize,
                    )
                });
                common.seg_id = neg_deinterleave(
                    diff as i32,
                    pred_seg_id as i32,
                    last_active_segid.wrapping_add(1) as i32,
                ) as u8;
                if u32::from(common.seg_id) > last_active_segid {
                    common.seg_id = 0;
                }
            }
            if i32::from(common.seg_id) >= DAV1D_MAX_SEGMENTS {
                common.seg_id = 0;
            }
        }
        seg = Some(backend.frame_hdr().segmentation.seg_data.d[common.seg_id as usize]);
    }

    // CDEF strength index per 64x64 block on first non-skip block.
    if common.skip == 0 {
        let idx = if sb128 {
            (((bx & 16) >> 4) + ((by & 16) >> 3)) as usize
        } else {
            0
        };
        if backend.cdef_idx_is_unset(idx) {
            let v = backend.with_msac_cdf(|msac, _| decode_bools(msac, cdef_n_bits) as i8);
            backend.set_cdef_idx(idx, bw4, bh4, v);
        }
    }

    // Superblock-level delta-q and delta-lf updates.
    if ((bx | by) & (31 >> i32::from(!sb128))) == 0 {
        let prev_qidx = backend.last_qidx();
        let sb_bs = if sb128 { BS_128x128 } else { BS_64x64 };
        let have_delta_q = delta_q_present && (bs != sb_bs || common.skip == 0);
        let prev_delta_lf = backend.last_delta_lf();

        if have_delta_q {
            let mut delta_q = backend.with_msac_cdf(|msac, cdf| {
                let mut dq =
                    crate::simd::msac::dav1d_msac_decode_symbol_adapt4(msac, &mut cdf.m.delta_q, 3)
                        as i32;
                if dq == 3 {
                    let n_bits = 1 + decode_bools(msac, 3);
                    dq = (decode_bools(msac, n_bits) + 1 + (1u32 << n_bits)) as i32;
                }
                if dq != 0 {
                    if crate::simd::msac::dav1d_msac_decode_bool_equi(msac) != 0 {
                        dq = -dq;
                    }
                    dq *= 1 << delta_q_res_log2;
                }
                dq
            });
            let _ = &mut delta_q;
            backend.set_last_qidx(iclip(prev_qidx + delta_q, 1, 255));

            if delta_lf_present {
                let n_lfs = if delta_lf_multi != 0 {
                    if layout != DAV1D_PIXEL_LAYOUT_I400 {
                        4
                    } else {
                        2
                    }
                } else {
                    1
                };
                let mut cur_delta_lf = prev_delta_lf;
                backend.with_msac_cdf(|msac, cdf| {
                    for i in 0..n_lfs {
                        let mut dlf = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                            msac,
                            &mut cdf.m.delta_lf[i + delta_lf_multi],
                            3,
                        ) as i32;
                        if dlf == 3 {
                            let n_bits = 1 + decode_bools(msac, 3);
                            dlf = (decode_bools(msac, n_bits) + 1 + (1u32 << n_bits)) as i32;
                        }
                        if dlf != 0 {
                            if crate::simd::msac::dav1d_msac_decode_bool_equi(msac) != 0 {
                                dlf = -dlf;
                            }
                            dlf *= 1 << delta_lf_res_log2;
                        }
                        cur_delta_lf[i] = iclip(i32::from(cur_delta_lf[i]) + dlf, -63, 63) as i8;
                    }
                });
                backend.set_last_delta_lf(cur_delta_lf);
            }
        }

        backend.update_tile_quant_and_lf(prev_qidx, prev_delta_lf);
    }

    // Intra / inter / intrabc decision.
    if common.skip_mode != 0 {
        common.intra = 0;
    } else if is_inter_frame {
        if let Some(s) = seg.filter(|s| s.ref_0 >= 0 || s.globalmv != 0) {
            common.intra = u8::from(s.ref_0 == 0);
        } else {
            let ictx = get_intra_ctx(
                backend.a_intra(bx4),
                backend.l_intra(by4),
                have_top,
                have_left,
            );
            common.intra = backend.with_msac_cdf(|msac, cdf| {
                u8::from(
                    crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut cdf.m.intra[ictx])
                        == 0,
                )
            });
        }
    } else if allow_intrabc {
        common.intra = backend.with_msac_cdf(|msac, cdf| {
            u8::from(crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut cdf.m.intrabc) == 0)
        });
    } else {
        common.intra = 1;
    }

    if common.intra != 0 {
        decode_b_intra(
            backend,
            &mut common,
            bs,
            intra_edge_flags,
            b_dim,
            bx4,
            by4,
            cbx4,
            cby4,
            bw4,
            bh4,
            w4,
            h4,
            cbw4,
            cbh4,
            cw4,
            ch4,
            has_chroma,
            seg_pred,
            is_inter_frame,
        );
    } else if !is_inter_frame {
        if decode_b_intrabc(
            backend,
            &mut common,
            bs,
            intra_edge_flags,
            b_dim,
            bx4,
            by4,
            cbx4,
            cby4,
            bw4,
            bh4,
            cbw4,
            cbh4,
            ss_hor,
            ss_ver,
            has_chroma,
            seg_pred,
            sb128,
        ) != 0
        {
            return -1;
        }
    } else if decode_b_inter(
        backend,
        &mut common,
        seg,
        bs,
        intra_edge_flags,
        b_dim,
        bx4,
        by4,
        cbx4,
        cby4,
        bw4,
        bh4,
        w4,
        h4,
        cbw4,
        cbh4,
        have_top,
        have_left,
        has_chroma,
        seg_pred,
    ) != 0
    {
        return -1;
    }

    if seg_enabled && seg_update_map {
        backend.cur_segmap_fill(by, bx, usize::from(b_dim[2]), bh4, common.seg_id);
    }

    if common.skip == 0 {
        backend.set_noskip_mask(bx4, by4, bw4 as usize, bh4 as usize);
    }

    0
}

#[allow(clippy::too_many_arguments)]
fn decode_b_intra<B: DecodeBlockBackend>(
    backend: &mut B,
    common: &mut BlockCommon,
    bs: BlockSize,
    intra_edge_flags: EdgeFlags,
    b_dim: [u8; 4],
    bx4: usize,
    by4: usize,
    cbx4: usize,
    cby4: usize,
    bw4: i32,
    bh4: i32,
    w4: i32,
    h4: i32,
    cbw4: i32,
    cbh4: i32,
    cw4: i32,
    ch4: i32,
    has_chroma: bool,
    seg_pred: u8,
    is_inter_frame: bool,
) {
    let mut intra = Av1BlockIntra {
        y_mode: 0,
        uv_mode: 0,
        tx: 0,
        pal_sz: [0; 2],
        y_angle: 0,
        uv_angle: 0,
        cfl_alpha: [0; 2],
    };

    let (lossless, allow_screen_content_tools, filter_intra_enabled, txfm_mode, has_lf, layout) = {
        let fh = backend.frame_hdr();
        let sh = backend.seq_hdr();
        (
            fh.segmentation.lossless[common.seg_id as usize] != 0,
            fh.allow_screen_content_tools != 0,
            sh.filter_intra != 0,
            fh.txfm_mode,
            fh.loopfilter.level_y[0] != 0 || fh.loopfilter.level_y[1] != 0,
            backend.layout(),
        )
    };

    let a_mode = backend.a_mode(bx4) as usize;
    let l_mode = backend.l_mode(by4) as usize;
    let y_mode = backend.with_msac_cdf(|msac, cdf| {
        let ymode_cdf = if is_inter_frame {
            &mut cdf.m.y_mode[dav1d_ymode_size_context[bs as usize] as usize]
        } else {
            &mut cdf.kfym[dav1d_intra_mode_context[a_mode] as usize]
                [dav1d_intra_mode_context[l_mode] as usize]
        };
        crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
            msac,
            ymode_cdf,
            (N_INTRA_PRED_MODES - 1) as usize,
        ) as u8
    });
    intra.y_mode = y_mode;

    if i32::from(b_dim[2]) + i32::from(b_dim[3]) >= 2
        && u32::from(intra.y_mode) >= VERT_PRED
        && u32::from(intra.y_mode) <= VERT_LEFT_PRED
    {
        let mode_off = (u32::from(intra.y_mode) - VERT_PRED) as usize;
        let angle = backend.with_msac_cdf(|msac, cdf| {
            crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                msac,
                &mut cdf.m.angle_delta[mode_off],
                6,
            ) as i32
        });
        intra.y_angle = (angle - 3) as i8;
    } else {
        intra.y_angle = 0;
    }

    if has_chroma {
        let cfl_allowed = if lossless {
            cbw4 == 1 && cbh4 == 1
        } else {
            (CFL_ALLOWED_MASK & (1u32 << bs)) != 0
        };
        intra.uv_mode = backend.with_msac_cdf(|msac, cdf| {
            let uvmode_cdf = &mut cdf.m.uv_mode[usize::from(cfl_allowed)][intra.y_mode as usize];
            crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                msac,
                uvmode_cdf,
                (N_UV_INTRA_PRED_MODES - 1 - u32::from(!cfl_allowed)) as usize,
            ) as u8
        });
        intra.uv_angle = 0;

        if u32::from(intra.uv_mode) == CFL_PRED {
            backend.with_msac_cdf(|msac, cdf| {
                let sign = (crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    msac,
                    &mut cdf.m.cfl_sign,
                    7,
                ) + 1) as i32;
                let sign_u = (sign * 0x56) >> 8;
                let sign_v = sign - sign_u * 3;
                debug_assert_eq!(sign_u, sign / 3);

                if sign_u != 0 {
                    let ctx = (i32::from(sign_u == 2) * 3 + sign_v) as usize;
                    let mut alpha = (crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                        msac,
                        &mut cdf.m.cfl_alpha[ctx],
                        15,
                    ) + 1) as i8;
                    if sign_u == 1 {
                        alpha = -alpha;
                    }
                    intra.cfl_alpha[0] = alpha;
                } else {
                    intra.cfl_alpha[0] = 0;
                }

                if sign_v != 0 {
                    let ctx = (i32::from(sign_v == 2) * 3 + sign_u) as usize;
                    let mut alpha = (crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                        msac,
                        &mut cdf.m.cfl_alpha[ctx],
                        15,
                    ) + 1) as i8;
                    if sign_v == 1 {
                        alpha = -alpha;
                    }
                    intra.cfl_alpha[1] = alpha;
                } else {
                    intra.cfl_alpha[1] = 0;
                }
            });
        } else if i32::from(b_dim[2]) + i32::from(b_dim[3]) >= 2
            && u32::from(intra.uv_mode) >= VERT_PRED
            && u32::from(intra.uv_mode) <= VERT_LEFT_PRED
        {
            let mode_off = (u32::from(intra.uv_mode) - VERT_PRED) as usize;
            let angle = backend.with_msac_cdf(|msac, cdf| {
                crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    msac,
                    &mut cdf.m.angle_delta[mode_off],
                    6,
                ) as i32
            });
            intra.uv_angle = (angle - 3) as i8;
        }
    }

    intra.pal_sz = [0, 0];
    if allow_screen_content_tools && imax(bw4, bh4) <= 16 && bw4 + bh4 >= 4 {
        let sz_ctx = i32::from(b_dim[2]) + i32::from(b_dim[3]) - 2;
        if u32::from(intra.y_mode) == DC_PRED {
            let pal_ctx =
                usize::from(backend.a_pal_sz(bx4) > 0) + usize::from(backend.l_pal_sz(by4) > 0);
            let use_y_pal = backend.with_msac_cdf(|msac, cdf| {
                crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    msac,
                    &mut cdf.m.pal_y[sz_ctx as usize][pal_ctx],
                ) != 0
            });
            if use_y_pal {
                backend.read_pal_plane(common, &mut intra, 0, sz_ctx, bx4 as i32, by4 as i32);
            }
        }
        if has_chroma && u32::from(intra.uv_mode) == DC_PRED {
            let pal_ctx = usize::from(intra.pal_sz[0] > 0);
            let use_uv_pal = backend.with_msac_cdf(|msac, cdf| {
                crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut cdf.m.pal_uv[pal_ctx])
                    != 0
            });
            if use_uv_pal {
                backend.read_pal_uv(common, &mut intra, sz_ctx, bx4 as i32, by4 as i32);
            }
        }
    }

    if u32::from(intra.y_mode) == DC_PRED
        && intra.pal_sz[0] == 0
        && imax(i32::from(b_dim[2]), i32::from(b_dim[3])) <= 3
        && filter_intra_enabled
    {
        let is_filter = backend.with_msac_cdf(|msac, cdf| {
            crate::simd::msac::dav1d_msac_decode_bool_adapt(
                msac,
                &mut cdf.m.use_filter_intra[bs as usize],
            ) != 0
        });
        if is_filter {
            intra.y_mode = FILTER_PRED as u8;
            intra.y_angle = backend.with_msac_cdf(|msac, cdf| {
                crate::simd::msac::dav1d_msac_decode_symbol_adapt8(msac, &mut cdf.m.filter_intra, 4)
                    as i8
            });
        }
    }

    if intra.pal_sz[0] != 0 {
        read_pal_indices(
            backend,
            usize::from(intra.pal_sz[0]),
            0,
            w4 as usize,
            h4 as usize,
            bw4 as usize,
            bh4 as usize,
        );
    }
    if has_chroma && intra.pal_sz[1] != 0 {
        read_pal_indices(
            backend,
            usize::from(intra.pal_sz[1]),
            1,
            cw4 as usize,
            ch4 as usize,
            cbw4 as usize,
            cbh4 as usize,
        );
    }

    let mut t_dim = if lossless {
        common.uvtx = TX_4X4 as u8;
        intra.tx = TX_4X4 as u8;
        &dav1d_txfm_dimensions[TX_4X4 as usize]
    } else {
        intra.tx = dav1d_max_txfm_size_for_bs[bs as usize][0];
        common.uvtx = dav1d_max_txfm_size_for_bs[bs as usize][layout as usize];
        let mut dim = &dav1d_txfm_dimensions[intra.tx as usize];
        if txfm_mode == DAV1D_TX_SWITCHABLE && u32::from(dim.max) > TX_4X4 {
            let tctx = get_tx_ctx(backend.a_tx_intra(bx4), backend.l_tx_intra(by4), dim);
            let mut depth = backend.with_msac_cdf(|msac, cdf| {
                let tx_cdf = &mut cdf.m.txsz[(dim.max - 1) as usize][tctx];
                crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                    msac,
                    tx_cdf,
                    imin(i32::from(dim.max), 2) as usize,
                )
            });
            while depth != 0 {
                depth -= 1;
                intra.tx = dim.sub;
                dim = &dav1d_txfm_dimensions[intra.tx as usize];
            }
        }
        dim
    };
    let _ = &mut t_dim;

    backend.recon_b_intra(bs, intra_edge_flags, common, &intra);

    if has_lf {
        backend.create_lf_mask_intra(
            common.seg_id as usize,
            bs,
            RectTxfmSize::from(intra.tx),
            RectTxfmSize::from(common.uvtx),
            bx4,
            by4,
            cbx4,
            cby4,
            has_chroma,
        );
    }

    let y_mode_nofilt = if u32::from(intra.y_mode) == FILTER_PRED {
        DC_PRED as u8
    } else {
        intra.y_mode
    };
    backend.update_intra_ctx(
        bx4,
        by4,
        usize::from(b_dim[2]),
        usize::from(b_dim[3]),
        t_dim.lw as i8,
        t_dim.lh as i8,
        y_mode_nofilt,
        intra.pal_sz[0],
        if has_chroma { intra.pal_sz[1] } else { 0 },
        seg_pred,
        common.skip,
        is_inter_frame,
    );

    if intra.pal_sz[0] != 0 {
        backend.copy_pal_block_y(bx4 as i32, by4 as i32, bw4, bh4);
    }
    if has_chroma {
        backend.fill_uvmode(
            cbx4,
            ulog2(cbw4 as u32) as usize,
            cby4,
            ulog2(cbh4 as u32) as usize,
            intra.uv_mode,
        );
        if intra.pal_sz[1] != 0 {
            backend.copy_pal_block_uv(bx4 as i32, by4 as i32, bw4, bh4);
        }
    }

    if is_inter_frame || backend.frame_hdr().allow_intrabc != 0 {
        splat_intraref(backend, bs, bw4, bh4);
    }
}

#[allow(clippy::too_many_arguments)]
fn decode_b_intrabc<B: DecodeBlockBackend>(
    backend: &mut B,
    common: &mut BlockCommon,
    bs: BlockSize,
    intra_edge_flags: EdgeFlags,
    b_dim: [u8; 4],
    bx4: usize,
    by4: usize,
    cbx4: usize,
    cby4: usize,
    bw4: i32,
    bh4: i32,
    cbw4: i32,
    cbh4: i32,
    ss_hor: i32,
    ss_ver: i32,
    has_chroma: bool,
    seg_pred: u8,
    sb128: bool,
) -> i32 {
    let bx = backend.bx();
    let by = backend.by();
    let tiling = backend.tiling();
    let sb128_i = i32::from(sb128);

    let mut mvstack = [refmvs_candidate::default(); 8];
    let mut n_mvs = 0i32;
    let mut ctx = 0i32;
    dav1d_refmvs_find(
        backend.rf(),
        backend.frame_hdr(),
        backend.rt(),
        &mut mvstack,
        &mut n_mvs,
        &mut ctx,
        refmvs_refpair { ref_0: [0, -1] },
        bs,
        intra_edge_flags,
        by,
        bx,
    );

    let mut inter = InterBlockInfo::default();
    if mvstack[0].mv.mv[0].to_n() != 0 {
        inter.mv[0] = mvstack[0].mv.mv[0];
    } else if mvstack[1].mv.mv[0].to_n() != 0 {
        inter.mv[0] = mvstack[1].mv.mv[0];
    } else if by - (16 << sb128_i) < tiling.row_start {
        inter.mv[0] = mv::yx(0, (-(512 << sb128_i) - 2048) as i16);
    } else {
        inter.mv[0] = mv::yx(-(512 << sb128_i) as i16, 0);
    }

    backend.with_msac_cdf(|msac, cdf| {
        read_mv_residual(msac, &mut cdf.mv, &mut inter.mv[0], -1);
    });

    let mut border_left = tiling.col_start * 4;
    let mut border_top = tiling.row_start * 4;
    if has_chroma {
        if bw4 < 2 && ss_hor != 0 {
            border_left += 4;
        }
        if bh4 < 2 && ss_ver != 0 {
            border_top += 4;
        }
    }

    let mut src_left = bx * 4 + (i32::from(inter.mv[0].x()) >> 3);
    let mut src_top = by * 4 + (i32::from(inter.mv[0].y()) >> 3);
    let mut src_right = src_left + bw4 * 4;
    let mut src_bottom = src_top + bh4 * 4;
    let border_right = ((tiling.col_end + (bw4 - 1)) & !(bw4 - 1)) * 4;

    if src_left < border_left {
        let d = border_left - src_left;
        src_right += d;
        src_left += d;
    } else if src_right > border_right {
        let d = src_right - border_right;
        src_left -= d;
        src_right -= d;
    }
    if src_top < border_top {
        let d = border_top - src_top;
        src_bottom += d;
        src_top += d;
    }

    let sbx = (bx >> (4 + sb128_i)) << (6 + sb128_i);
    let sby = (by >> (4 + sb128_i)) << (6 + sb128_i);
    let sb_size = 1 << (6 + sb128_i);
    if src_bottom > sby && src_right > sbx {
        if src_top - border_top >= src_bottom - sby {
            let d = src_bottom - sby;
            src_top -= d;
            src_bottom -= d;
        } else if src_left - border_left >= src_right - sbx {
            let d = src_right - sbx;
            src_left -= d;
            src_right -= d;
        }
    }
    if src_bottom > sby + sb_size {
        let d = src_bottom - (sby + sb_size);
        src_top -= d;
        src_bottom -= d;
    }
    if src_bottom > sby && src_right > sbx {
        return -1;
    }

    inter.mv[0] = mv::yx(
        ((src_top - by * 4) * 8) as i16,
        ((src_left - bx * 4) * 8) as i16,
    );

    common.uvtx = read_vartx_tree(
        backend,
        &mut inter,
        common.skip,
        common.seg_id,
        bs,
        bx4,
        by4,
    );
    if backend.recon_b_inter(bs, common, &inter) != 0 {
        return -1;
    }
    splat_intrabc_mv(backend, bs, &inter, bw4, bh4);

    backend.update_intrabc_ctx(
        bx4,
        by4,
        usize::from(b_dim[2]),
        usize::from(b_dim[3]),
        seg_pred,
        common.skip,
    );
    if has_chroma {
        backend.fill_uvmode(
            cbx4,
            ulog2(cbw4 as u32) as usize,
            cby4,
            ulog2(cbh4 as u32) as usize,
            DC_PRED as u8,
        );
    }
    0
}

#[allow(clippy::too_many_arguments)]
fn decode_b_inter<B: DecodeBlockBackend>(
    backend: &mut B,
    common: &mut BlockCommon,
    seg: Option<crate::types::Dav1dSegmentationData>,
    bs: BlockSize,
    intra_edge_flags: EdgeFlags,
    b_dim: [u8; 4],
    bx4: usize,
    by4: usize,
    cbx4: usize,
    cby4: usize,
    bw4: i32,
    bh4: i32,
    w4: i32,
    h4: i32,
    cbw4: i32,
    cbh4: i32,
    have_top: bool,
    have_left: bool,
    has_chroma: bool,
    seg_pred: u8,
) -> i32 {
    let bx = backend.bx();
    let by = backend.by();
    let tiling = backend.tiling();
    let a_refs = backend.a_neighbor_refs(bx4);
    let l_refs = backend.l_neighbor_refs(by4);

    let (
        switchable_comp_refs,
        skip_mode_refs,
        hp,
        force_integer_mv,
        masked_compound,
        jnt_comp,
        order_hint_n_bits,
        cur_frame_offset,
        inter_intra_enabled,
        switchable_motion_mode,
        warp_motion,
        subpel_filter_mode,
        dual_filter,
        has_lf,
        lossless,
    ) = {
        let fh = backend.frame_hdr();
        let sh = backend.seq_hdr();
        (
            fh.switchable_comp_refs != 0,
            fh.skip_mode_refs,
            i32::from(fh.hp),
            i32::from(fh.force_integer_mv),
            sh.masked_compound != 0,
            sh.jnt_comp != 0,
            i32::from(sh.order_hint_n_bits),
            i32::from(fh.frame_offset),
            sh.inter_intra != 0,
            fh.switchable_motion_mode != 0,
            fh.warp_motion != 0,
            fh.subpel_filter_mode,
            sh.dual_filter != 0,
            fh.loopfilter.level_y[0] != 0 || fh.loopfilter.level_y[1] != 0,
            fh.segmentation.lossless[common.seg_id as usize] != 0,
        )
    };
    let mv_prec = hp - force_integer_mv;

    let mut inter = InterBlockInfo::default();
    let is_comp = if common.skip_mode != 0 {
        true
    } else if seg.is_none_or(|s| s.ref_0 == -1 && s.globalmv == 0 && s.skip == 0)
        && switchable_comp_refs
        && imin(bw4, bh4) > 1
    {
        let ctx = get_comp_ctx(a_refs, l_refs, have_top, have_left);
        backend.with_msac_cdf(|msac, cdf| {
            crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut cdf.m.comp[ctx]) != 0
        })
    } else {
        false
    };

    let mut has_subpel_filter;

    if common.skip_mode != 0 {
        inter.ref_0 = skip_mode_refs;
        inter.comp_type = COMP_INTER_AVG as u8;
        inter.inter_mode = NEARESTMV_NEARESTMV as u8;
        inter.drl_idx = NEAREST_DRL as u8;
        has_subpel_filter = false;

        let mut mvstack = [refmvs_candidate::default(); 8];
        let mut n_mvs = 0i32;
        let mut ctx = 0i32;
        dav1d_refmvs_find(
            backend.rf(),
            backend.frame_hdr(),
            backend.rt(),
            &mut mvstack,
            &mut n_mvs,
            &mut ctx,
            refmvs_refpair {
                ref_0: [inter.ref_0[0] + 1, inter.ref_0[1] + 1],
            },
            bs,
            intra_edge_flags,
            by,
            bx,
        );
        inter.mv[0] = mvstack[0].mv.mv[0];
        inter.mv[1] = mvstack[0].mv.mv[1];
        fix_mv_precision(backend.frame_hdr(), &mut inter.mv[0]);
        fix_mv_precision(backend.frame_hdr(), &mut inter.mv[1]);
    } else if is_comp {
        let dir_ctx = get_comp_dir_ctx(a_refs, l_refs, have_top, have_left);
        let is_bidir = backend.with_msac_cdf(|msac, cdf| {
            crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut cdf.m.comp_dir[dir_ctx]) != 0
        });
        if is_bidir {
            let ctx1 = av1_get_fwd_ref_ctx(a_refs, l_refs, have_top, have_left);
            let ctx2_fwd2 = av1_get_fwd_ref_2_ctx(a_refs, l_refs, have_top, have_left);
            let ctx2_fwd1 = av1_get_fwd_ref_1_ctx(a_refs, l_refs, have_top, have_left);
            let ctx3 = av1_get_bwd_ref_ctx(a_refs, l_refs, have_top, have_left);
            let ctx4 = av1_get_bwd_ref_1_ctx(a_refs, l_refs, have_top, have_left);
            backend.with_msac_cdf(|msac, cdf| {
                if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    msac,
                    &mut cdf.m.comp_fwd_ref[0][ctx1],
                ) != 0
                {
                    inter.ref_0[0] = (2 + crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.comp_fwd_ref[2][ctx2_fwd2],
                    )) as i8;
                } else {
                    inter.ref_0[0] = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.comp_fwd_ref[1][ctx2_fwd1],
                    ) as i8;
                }
                if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    msac,
                    &mut cdf.m.comp_bwd_ref[0][ctx3],
                ) != 0
                {
                    inter.ref_0[1] = 6;
                } else {
                    inter.ref_0[1] = (4 + crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.comp_bwd_ref[1][ctx4],
                    )) as i8;
                }
            });
        } else {
            let uctx_p = av1_get_ref_ctx(a_refs, l_refs, have_top, have_left);
            let uctx_p1 = av1_get_uni_p1_ctx(a_refs, l_refs, have_top, have_left);
            let uctx_p2 = av1_get_fwd_ref_2_ctx(a_refs, l_refs, have_top, have_left);
            backend.with_msac_cdf(|msac, cdf| {
                if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    msac,
                    &mut cdf.m.comp_uni_ref[0][uctx_p],
                ) != 0
                {
                    inter.ref_0[0] = 4;
                    inter.ref_0[1] = 6;
                } else {
                    inter.ref_0[0] = 0;
                    inter.ref_0[1] = (1 + crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.comp_uni_ref[1][uctx_p1],
                    )) as i8;
                    if inter.ref_0[1] == 2 {
                        inter.ref_0[1] += crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            msac,
                            &mut cdf.m.comp_uni_ref[2][uctx_p2],
                        ) as i8;
                    }
                }
            });
        }

        let mut mvstack = [refmvs_candidate::default(); 8];
        let mut n_mvs = 0i32;
        let mut ctx = 0i32;
        dav1d_refmvs_find(
            backend.rf(),
            backend.frame_hdr(),
            backend.rt(),
            &mut mvstack,
            &mut n_mvs,
            &mut ctx,
            refmvs_refpair {
                ref_0: [inter.ref_0[0] + 1, inter.ref_0[1] + 1],
            },
            bs,
            intra_edge_flags,
            by,
            bx,
        );

        inter.inter_mode = backend.with_msac_cdf(|msac, cdf| {
            crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                msac,
                &mut cdf.m.comp_inter_mode[ctx as usize],
                (N_COMP_INTER_PRED_MODES - 1) as usize,
            ) as u8
        });

        let im = dav1d_comp_inter_pred_modes[inter.inter_mode as usize];
        inter.drl_idx = NEAREST_DRL as u8;
        if u32::from(inter.inter_mode) == NEWMV_NEWMV {
            if n_mvs > 1 {
                let drl_ctx_v1 = get_drl_context(&mvstack, 0);
                inter.drl_idx += backend.with_msac_cdf(|msac, cdf| {
                    crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.drl_bit[drl_ctx_v1],
                    ) as u8
                });
                if u32::from(inter.drl_idx) == NEARER_DRL && n_mvs > 2 {
                    let drl_ctx_v2 = get_drl_context(&mvstack, 1);
                    inter.drl_idx += backend.with_msac_cdf(|msac, cdf| {
                        crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            msac,
                            &mut cdf.m.drl_bit[drl_ctx_v2],
                        ) as u8
                    });
                }
            }
        } else if u32::from(im[0]) == NEARMV || u32::from(im[1]) == NEARMV {
            inter.drl_idx = NEARER_DRL as u8;
            if n_mvs > 2 {
                let drl_ctx_v2 = get_drl_context(&mvstack, 1);
                inter.drl_idx += backend.with_msac_cdf(|msac, cdf| {
                    crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.drl_bit[drl_ctx_v2],
                    ) as u8
                });
                if u32::from(inter.drl_idx) == NEAR_DRL && n_mvs > 3 {
                    let drl_ctx_v3 = get_drl_context(&mvstack, 2);
                    inter.drl_idx += backend.with_msac_cdf(|msac, cdf| {
                        crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            msac,
                            &mut cdf.m.drl_bit[drl_ctx_v3],
                        ) as u8
                    });
                }
            }
        }
        debug_assert!(
            u32::from(inter.drl_idx) >= NEAREST_DRL && u32::from(inter.drl_idx) <= NEARISH_DRL
        );

        has_subpel_filter = imin(bw4, bh4) == 1 || u32::from(inter.inter_mode) != GLOBALMV_GLOBALMV;

        for idx in 0..2usize {
            match u32::from(im[idx]) {
                NEARESTMV | NEARMV => {
                    inter.mv[idx] = mvstack[inter.drl_idx as usize].mv.mv[idx];
                    fix_mv_precision(backend.frame_hdr(), &mut inter.mv[idx]);
                }
                GLOBALMV => {
                    let fh = backend.frame_hdr();
                    let gmv = &fh.gmv[inter.ref_0[idx] as usize];
                    has_subpel_filter |= gmv.type_0 == DAV1D_WM_TYPE_TRANSLATION;
                    inter.mv[idx] = get_gmv_2d(gmv, bx, by, bw4, bh4, fh);
                }
                NEWMV => {
                    inter.mv[idx] = mvstack[inter.drl_idx as usize].mv.mv[idx];
                    backend.with_msac_cdf(|msac, cdf| {
                        read_mv_residual(msac, &mut cdf.mv, &mut inter.mv[idx], mv_prec);
                    });
                }
                _ => {}
            }
        }

        let is_segwedge = if masked_compound {
            let mask_ctx = get_mask_comp_ctx(a_refs, l_refs);
            backend.with_msac_cdf(|msac, cdf| {
                crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    msac,
                    &mut cdf.m.mask_comp[mask_ctx],
                ) != 0
            })
        } else {
            false
        };

        if !is_segwedge {
            if jnt_comp {
                let ref0poc = i32::from(backend.ref_frame_offset(inter.ref_0[0] as usize));
                let ref1poc = i32::from(backend.ref_frame_offset(inter.ref_0[1] as usize));
                let jnt_ctx = get_jnt_comp_ctx(
                    order_hint_n_bits,
                    cur_frame_offset,
                    ref0poc,
                    ref1poc,
                    a_refs,
                    l_refs,
                );
                inter.comp_type = (COMP_INTER_WEIGHTED_AVG
                    + backend.with_msac_cdf(|msac, cdf| {
                        crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            msac,
                            &mut cdf.m.jnt_comp[jnt_ctx],
                        )
                    })) as u8;
            } else {
                inter.comp_type = COMP_INTER_AVG as u8;
            }
        } else {
            if (WEDGE_ALLOWED_MASK & (1u32 << bs)) != 0 {
                let ctx = dav1d_wedge_ctx_lut[bs as usize] as usize;
                backend.with_msac_cdf(|msac, cdf| {
                    inter.comp_type = (COMP_INTER_WEDGE
                        - crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            msac,
                            &mut cdf.m.wedge_comp[ctx],
                        )) as u8;
                    if u32::from(inter.comp_type) == COMP_INTER_WEDGE {
                        inter.wedge_idx = crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                            msac,
                            &mut cdf.m.wedge_idx[ctx],
                            15,
                        ) as u8;
                    }
                });
            } else {
                inter.comp_type = COMP_INTER_SEG as u8;
            }
            inter.mask_sign = backend.with_msac_cdf(|msac, _| {
                crate::simd::msac::dav1d_msac_decode_bool_equi(msac) as u8
            });
        }
    } else {
        inter.comp_type = COMP_INTER_NONE as u8;
        if let Some(s) = seg.filter(|s| s.ref_0 > 0) {
            inter.ref_0[0] = s.ref_0 - 1;
        } else if seg.is_some_and(|s| s.globalmv != 0 || s.skip != 0) {
            inter.ref_0[0] = 0;
        } else {
            let ctx1 = av1_get_ref_ctx(a_refs, l_refs, have_top, have_left);
            let ctx2_bwd = av1_get_bwd_ref_ctx(a_refs, l_refs, have_top, have_left);
            let ctx3_bwd1 = av1_get_bwd_ref_1_ctx(a_refs, l_refs, have_top, have_left);
            let ctx2_fwd = av1_get_fwd_ref_ctx(a_refs, l_refs, have_top, have_left);
            let ctx3_fwd2 = av1_get_fwd_ref_2_ctx(a_refs, l_refs, have_top, have_left);
            let ctx3_fwd1 = av1_get_fwd_ref_1_ctx(a_refs, l_refs, have_top, have_left);
            inter.ref_0[0] = backend.with_msac_cdf(|msac, cdf| {
                if crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut cdf.m.ref_0[0][ctx1])
                    != 0
                {
                    if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.ref_0[1][ctx2_bwd],
                    ) != 0
                    {
                        6
                    } else {
                        (4 + crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            msac,
                            &mut cdf.m.ref_0[5][ctx3_bwd1],
                        )) as i8
                    }
                } else if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    msac,
                    &mut cdf.m.ref_0[2][ctx2_fwd],
                ) != 0
                {
                    (2 + crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.ref_0[4][ctx3_fwd2],
                    )) as i8
                } else {
                    crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.ref_0[3][ctx3_fwd1],
                    ) as i8
                }
            });
        }
        inter.ref_0[1] = -1;

        let mut mvstack = [refmvs_candidate::default(); 8];
        let mut n_mvs = 0i32;
        let mut ctx = 0i32;
        dav1d_refmvs_find(
            backend.rf(),
            backend.frame_hdr(),
            backend.rt(),
            &mut mvstack,
            &mut n_mvs,
            &mut ctx,
            refmvs_refpair {
                ref_0: [inter.ref_0[0] + 1, -1],
            },
            bs,
            intra_edge_flags,
            by,
            bx,
        );

        let seg_forces_global = seg.is_some_and(|s| s.skip != 0 || s.globalmv != 0);
        let not_newmv = seg_forces_global
            || backend.with_msac_cdf(|msac, cdf| {
                crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    msac,
                    &mut cdf.m.newmv_mode[(ctx & 7) as usize],
                ) != 0
            });

        if not_newmv {
            let is_global = seg_forces_global
                || backend.with_msac_cdf(|msac, cdf| {
                    crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.globalmv_mode[((ctx >> 3) & 1) as usize],
                    ) == 0
                });
            if is_global {
                inter.inter_mode = GLOBALMV as u8;
                let fh = backend.frame_hdr();
                let gmv = &fh.gmv[inter.ref_0[0] as usize];
                inter.mv[0] = get_gmv_2d(gmv, bx, by, bw4, bh4, fh);
                has_subpel_filter = imin(bw4, bh4) == 1 || gmv.type_0 == DAV1D_WM_TYPE_TRANSLATION;
            } else {
                has_subpel_filter = true;
                let is_near = backend.with_msac_cdf(|msac, cdf| {
                    crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.refmv_mode[((ctx >> 4) & 15) as usize],
                    ) != 0
                });
                if is_near {
                    inter.inter_mode = NEARMV as u8;
                    inter.drl_idx = NEARER_DRL as u8;
                    if n_mvs > 2 {
                        let drl_ctx_v2 = get_drl_context(&mvstack, 1);
                        inter.drl_idx += backend.with_msac_cdf(|msac, cdf| {
                            crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                msac,
                                &mut cdf.m.drl_bit[drl_ctx_v2],
                            ) as u8
                        });
                        if u32::from(inter.drl_idx) == NEAR_DRL && n_mvs > 3 {
                            let drl_ctx_v3 = get_drl_context(&mvstack, 2);
                            inter.drl_idx += backend.with_msac_cdf(|msac, cdf| {
                                crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                    msac,
                                    &mut cdf.m.drl_bit[drl_ctx_v3],
                                ) as u8
                            });
                        }
                    }
                } else {
                    inter.inter_mode = NEARESTMV as u8;
                    inter.drl_idx = NEAREST_DRL as u8;
                }
                debug_assert!(
                    u32::from(inter.drl_idx) >= NEAREST_DRL
                        && u32::from(inter.drl_idx) <= NEARISH_DRL
                );
                inter.mv[0] = mvstack[inter.drl_idx as usize].mv.mv[0];
                if u32::from(inter.drl_idx) < NEAR_DRL {
                    fix_mv_precision(backend.frame_hdr(), &mut inter.mv[0]);
                }
            }
        } else {
            has_subpel_filter = true;
            inter.inter_mode = NEWMV as u8;
            inter.drl_idx = NEAREST_DRL as u8;
            if n_mvs > 1 {
                let drl_ctx_v1 = get_drl_context(&mvstack, 0);
                inter.drl_idx += backend.with_msac_cdf(|msac, cdf| {
                    crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.drl_bit[drl_ctx_v1],
                    ) as u8
                });
                if u32::from(inter.drl_idx) == NEARER_DRL && n_mvs > 2 {
                    let drl_ctx_v2 = get_drl_context(&mvstack, 1);
                    inter.drl_idx += backend.with_msac_cdf(|msac, cdf| {
                        crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            msac,
                            &mut cdf.m.drl_bit[drl_ctx_v2],
                        ) as u8
                    });
                }
            }
            debug_assert!(
                u32::from(inter.drl_idx) >= NEAREST_DRL && u32::from(inter.drl_idx) <= NEARISH_DRL
            );
            if n_mvs > 1 {
                inter.mv[0] = mvstack[inter.drl_idx as usize].mv.mv[0];
            } else {
                debug_assert_eq!(inter.drl_idx, 0);
                inter.mv[0] = mvstack[0].mv.mv[0];
                fix_mv_precision(backend.frame_hdr(), &mut inter.mv[0]);
            }
            backend.with_msac_cdf(|msac, cdf| {
                read_mv_residual(msac, &mut cdf.mv, &mut inter.mv[0], mv_prec);
            });
        }

        let ii_sz_grp = dav1d_ymode_size_context[bs as usize] as usize;
        let use_interintra = inter_intra_enabled
            && (INTERINTRA_ALLOWED_MASK & (1u32 << bs)) != 0
            && backend.with_msac_cdf(|msac, cdf| {
                crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    msac,
                    &mut cdf.m.interintra[ii_sz_grp],
                ) != 0
            });
        if use_interintra {
            let wedge_ctx = dav1d_wedge_ctx_lut[bs as usize] as usize;
            backend.with_msac_cdf(|msac, cdf| {
                inter.interintra_mode = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                    msac,
                    &mut cdf.m.interintra_mode[ii_sz_grp],
                    (N_INTER_INTRA_PRED_MODES - 1) as usize,
                ) as u8;
                inter.interintra_type = (INTER_INTRA_BLEND
                    + crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.interintra_wedge[wedge_ctx],
                    )) as u8;
                if u32::from(inter.interintra_type) == INTER_INTRA_WEDGE {
                    inter.wedge_idx = crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                        msac,
                        &mut cdf.m.wedge_idx[wedge_ctx],
                        15,
                    ) as u8;
                }
            });
        } else {
            inter.interintra_type = INTER_INTRA_NONE as u8;
        }

        let gmv_is_warp = force_integer_mv == 0
            && u32::from(inter.inter_mode) == GLOBALMV
            && backend.frame_hdr().gmv[inter.ref_0[0] as usize].type_0 > DAV1D_WM_TYPE_TRANSLATION;

        if switchable_motion_mode
            && u32::from(inter.interintra_type) == INTER_INTRA_NONE
            && imin(bw4, bh4) >= 2
            && !gmv_is_warp
            && ((have_left && backend.l_intra_has_odd_zero(by4, (h4 >> 1) as usize))
                || (have_top && backend.a_intra_has_odd_zero(bx4, (w4 >> 1) as usize)))
        {
            let mask = find_matching_ref(
                backend.rf(),
                backend.rt(),
                bx,
                by,
                tiling.col_end,
                intra_edge_flags,
                bw4,
                bh4,
                w4,
                h4,
                have_left,
                have_top,
                inter.ref_0[0],
            );
            let allow_warp = backend.svc_scale_x(inter.ref_0[0] as usize) == 0
                && force_integer_mv == 0
                && warp_motion
                && (mask[0] | mask[1]) != 0;
            inter.motion_mode = backend.with_msac_cdf(|msac, cdf| {
                if allow_warp {
                    crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                        msac,
                        &mut cdf.m.motion_mode[bs as usize],
                        2,
                    ) as u8
                } else {
                    crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut cdf.m.obmc[bs as usize],
                    ) as u8
                }
            });
            if u32::from(inter.motion_mode) == MM_WARP {
                has_subpel_filter = false;
                let mut wm = Dav1dWarpedMotionParams::default();
                derive_warpmv(
                    backend.rf(),
                    backend.rt(),
                    bx,
                    by,
                    bw4,
                    bh4,
                    mask,
                    inter.mv[0],
                    &mut wm,
                );
                backend.set_warpmv(wm);
            }
        } else {
            inter.motion_mode = MM_TRANSLATION as u8;
        }
    }

    let filter: [Dav1dFilterMode; 2] = if subpel_filter_mode == DAV1D_FILTER_SWITCHABLE {
        if has_subpel_filter {
            let comp = u32::from(inter.comp_type) != COMP_INTER_NONE;
            let (a_ref0, a_filt0) = backend.a_filter_ref(bx4, 0);
            let (l_ref0, l_filt0) = backend.l_filter_ref(by4, 0);
            let ctx1 = get_filter_ctx(a_ref0, a_filt0, l_ref0, l_filt0, comp, inter.ref_0[0]);
            let f0 = backend.with_msac_cdf(|msac, cdf| {
                crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                    msac,
                    &mut cdf.m.filter[0][ctx1],
                    (crate::types::DAV1D_N_SWITCHABLE_FILTERS - 1) as usize,
                )
            });
            let f1 = if dual_filter {
                let (a_ref1, a_filt1) = backend.a_filter_ref(bx4, 1);
                let (l_ref1, l_filt1) = backend.l_filter_ref(by4, 1);
                let ctx2 = get_filter_ctx(a_ref1, a_filt1, l_ref1, l_filt1, comp, inter.ref_0[0]);
                backend.with_msac_cdf(|msac, cdf| {
                    crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                        msac,
                        &mut cdf.m.filter[1][ctx2],
                        (crate::types::DAV1D_N_SWITCHABLE_FILTERS - 1) as usize,
                    )
                })
            } else {
                f0
            };
            [f0, f1]
        } else {
            [DAV1D_FILTER_8TAP_REGULAR; 2]
        }
    } else {
        [subpel_filter_mode; 2]
    };

    inter.filter2d = dav1d_filter_2d[filter[1] as usize][filter[0] as usize];
    common.uvtx = read_vartx_tree(
        backend,
        &mut inter,
        common.skip,
        common.seg_id,
        bs,
        bx4,
        by4,
    );
    if backend.recon_b_inter(bs, common, &inter) != 0 {
        return -1;
    }

    if has_lf {
        let is_globalmv =
            u32::from(inter.inter_mode) == if is_comp { GLOBALMV_GLOBALMV } else { GLOBALMV };
        let tx_split = [u16::from(inter.tx_split0), inter.tx_split1];
        let (ytx, uvtx) = if lossless {
            (TX_4X4, TX_4X4)
        } else {
            (
                RectTxfmSize::from(inter.max_ytx),
                RectTxfmSize::from(common.uvtx),
            )
        };
        backend.create_lf_mask_inter(
            common.seg_id as usize,
            inter.ref_0[0],
            is_globalmv,
            common.skip != 0,
            bs,
            ytx,
            tx_split,
            uvtx,
            bx4,
            by4,
            cbx4,
            cby4,
            has_chroma,
        );
    }

    if is_comp {
        splat_tworef_mv(backend, bs, &inter, bw4, bh4);
    } else {
        splat_oneref_mv(backend, bs, &inter, bw4, bh4);
    }

    backend.update_inter_ctx(
        bx4,
        by4,
        usize::from(b_dim[2]),
        usize::from(b_dim[3]),
        seg_pred,
        common.skip_mode,
        common.skip,
        inter.comp_type,
        [filter[0] as u8, filter[1] as u8],
        inter.inter_mode,
        inter.ref_0,
    );
    if has_chroma {
        backend.fill_uvmode(
            cbx4,
            ulog2(cbw4 as u32) as usize,
            cby4,
            ulog2(cbh4 as u32) as usize,
            DC_PRED as u8,
        );
    }

    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::cdf::{
        dav1d_cdf_thread_alloc, dav1d_cdf_thread_copy, dav1d_cdf_thread_init_static, CdfPool,
        CdfThreadContext,
    };
    use crate::types::{
        BS_16x16, BS_8x8, BlockContext, CdfContext, Dav1dFrameHeader, Dav1dSequenceHeader,
        MsacContext, TX_16X16,
    };

    #[test]
    fn order_palette_covers_all_five_neighbor_cases() {
        // 4x4 grid with controlled top, left, and top-left values.
        let mut grid = [0u8; 16];
        // (0,0)=2, (1,0)=2, (0,1)=2 -> at (1,1): t=2, l=2, tl=2 => same_all (ctx 4)
        grid[0] = 2;
        grid[1] = 2;
        grid[4] = 2;
        let mut order = [[0u8; 8]; 64];
        let mut ctx = [0u8; 64];
        order_palette(&grid, 4, 2, 1, 1, &mut order, &mut ctx);
        assert_eq!(ctx[0], 4);
        assert_eq!(order[0][0], 2);

        // At (1,1): t=5, l=5, tl=1 => same_t_l (ctx 3), order starts [5, 1, ...]
        grid[0] = 1;
        grid[1] = 5;
        grid[4] = 5;
        order_palette(&grid, 4, 2, 1, 1, &mut order, &mut ctx);
        assert_eq!(ctx[0], 3);
        assert_eq!(&order[0][..2], &[5, 1]);

        // At (1,1): t=3, l=7, tl=3 => same_t_tl (ctx 2), order starts [3, 7, ...]
        grid[0] = 3;
        grid[1] = 3;
        grid[4] = 7;
        order_palette(&grid, 4, 2, 1, 1, &mut order, &mut ctx);
        assert_eq!(ctx[0], 2);
        assert_eq!(&order[0][..2], &[3, 7]);

        // At (1,1): t=6, l=2, tl=4 => all distinct (ctx 1), order starts [2, 6, 4, ...]
        grid[0] = 4;
        grid[1] = 6;
        grid[4] = 2;
        order_palette(&grid, 4, 2, 1, 1, &mut order, &mut ctx);
        assert_eq!(ctx[0], 1);
        assert_eq!(&order[0][..3], &[2, 6, 4]);
    }

    struct MockBlockBackend {
        seq_hdr: Dav1dSequenceHeader,
        frame_hdr: Dav1dFrameHeader,
        rf: RefMvsFrame,
        rt: RefMvsTile,
        a: BlockContext,
        l: BlockContext,
        cdf: Box<CdfContext>,
        msac: MsacContext,
        bx: i32,
        by: i32,
        tx_fills: Vec<(usize, usize, i8, usize, usize, i8)>,
    }

    impl MockBlockBackend {
        fn new(data: &[u8]) -> Self {
            let pool = CdfPool::new().unwrap();
            let mut static_cdf = CdfThreadContext::EMPTY;
            dav1d_cdf_thread_init_static(&mut static_cdf, 128);
            let mut owned_cdf = CdfThreadContext::EMPTY;
            assert_eq!(dav1d_cdf_thread_alloc(Some(&pool), &mut owned_cdf), 0);
            let cdf = Box::new(*owned_cdf.as_cdf_mut().unwrap());
            let mut cdf = cdf;
            dav1d_cdf_thread_copy(&mut cdf, &static_cdf);
            pool.end();
            let mut msac = MsacContext::ZEROED;
            let _ = Msac::init(&mut msac, data, false);
            let mut a = BlockContext {
                __dav1d_align_mode: [],
                mode: [0; 32],
                __dav1d_align_lcoef: [],
                lcoef: [0; 32],
                __dav1d_align_ccoef: [],
                ccoef: [[0; 32]; 2],
                __dav1d_align_seg_pred: [],
                seg_pred: [0; 32],
                __dav1d_align_skip: [],
                skip: [0; 32],
                __dav1d_align_skip_mode: [],
                skip_mode: [0; 32],
                __dav1d_align_intra: [],
                intra: [0; 32],
                __dav1d_align_comp_type: [],
                comp_type: [0; 32],
                __dav1d_align_ref_0: [],
                ref_0: [[-1; 32]; 2],
                __dav1d_align_filter: [],
                filter: [[0; 32]; 2],
                __dav1d_align_tx_intra: [],
                tx_intra: [-1; 32],
                __dav1d_align_tx: [],
                tx: [TX_64X64 as i8; 32],
                __dav1d_align_tx_lpf_y: [],
                tx_lpf_y: [0; 32],
                __dav1d_align_tx_lpf_uv: [],
                tx_lpf_uv: [0; 32],
                __dav1d_align_partition: [],
                partition: [0; 16],
                __dav1d_align_uvmode: [],
                uvmode: [0; 32],
                __dav1d_align_pal_sz: [],
                pal_sz: [0; 32],
            };
            crate::decode_mode::reset_context(&mut a, false);
            let l = a;
            let mut frame_hdr = Dav1dFrameHeader::default();
            frame_hdr.txfm_mode = DAV1D_TX_SWITCHABLE;
            Self {
                seq_hdr: Dav1dSequenceHeader::default(),
                frame_hdr,
                rf: RefMvsFrame::new(),
                rt: RefMvsTile::EMPTY,
                a,
                l,
                cdf,
                msac,
                bx: 0,
                by: 0,
                tx_fills: Vec::new(),
            }
        }
    }

    impl DecodeBlockBackend for MockBlockBackend {
        fn seq_hdr(&self) -> &Dav1dSequenceHeader {
            &self.seq_hdr
        }
        fn frame_hdr(&self) -> &Dav1dFrameHeader {
            &self.frame_hdr
        }
        fn layout(&self) -> Dav1dPixelLayout {
            DAV1D_PIXEL_LAYOUT_I420
        }
        fn bw(&self) -> i32 {
            32
        }
        fn bh(&self) -> i32 {
            32
        }
        fn tiling(&self) -> Dav1dTileStateTiling {
            Dav1dTileStateTiling {
                col_start: 0,
                col_end: 32,
                row_start: 0,
                row_end: 32,
                col: 0,
                row: 0,
            }
        }
        fn svc_scale_x(&self, _: usize) -> i32 {
            0
        }
        fn ref_frame_offset(&self, _: usize) -> u8 {
            0
        }
        fn rf(&self) -> &RefMvsFrame {
            &self.rf
        }
        fn rt(&self) -> &RefMvsTile {
            &self.rt
        }
        fn bx(&self) -> i32 {
            self.bx
        }
        fn by(&self) -> i32 {
            self.by
        }
        fn set_bx(&mut self, bx: i32) {
            self.bx = bx;
        }
        fn set_by(&mut self, by: i32) {
            self.by = by;
        }
        fn a_seg_pred(&self, bx4: usize) -> u8 {
            self.a.seg_pred[bx4]
        }
        fn l_seg_pred(&self, by4: usize) -> u8 {
            self.l.seg_pred[by4]
        }
        fn a_skip_mode(&self, bx4: usize) -> u8 {
            self.a.skip_mode[bx4]
        }
        fn l_skip_mode(&self, by4: usize) -> u8 {
            self.l.skip_mode[by4]
        }
        fn a_skip(&self, bx4: usize) -> u8 {
            self.a.skip[bx4]
        }
        fn l_skip(&self, by4: usize) -> u8 {
            self.l.skip[by4]
        }
        fn a_intra(&self, bx4: usize) -> u8 {
            self.a.intra[bx4]
        }
        fn l_intra(&self, by4: usize) -> u8 {
            self.l.intra[by4]
        }
        fn a_mode(&self, bx4: usize) -> u8 {
            self.a.mode[bx4]
        }
        fn l_mode(&self, by4: usize) -> u8 {
            self.l.mode[by4]
        }
        fn a_pal_sz(&self, bx4: usize) -> u8 {
            self.a.pal_sz[bx4]
        }
        fn l_pal_sz(&self, by4: usize) -> u8 {
            self.l.pal_sz[by4]
        }
        fn a_tx_intra(&self, bx4: usize) -> i8 {
            self.a.tx_intra[bx4]
        }
        fn l_tx_intra(&self, by4: usize) -> i8 {
            self.l.tx_intra[by4]
        }
        fn a_tx(&self, bx4: usize) -> i8 {
            self.a.tx[bx4]
        }
        fn l_tx(&self, by4: usize) -> i8 {
            self.l.tx[by4]
        }
        fn a_neighbor_refs(&self, bx4: usize) -> NeighborRefs {
            NeighborRefs {
                intra: self.a.intra[bx4],
                comp_type: self.a.comp_type[bx4],
                ref_0: [self.a.ref_0[0][bx4], self.a.ref_0[1][bx4]],
            }
        }
        fn l_neighbor_refs(&self, by4: usize) -> NeighborRefs {
            NeighborRefs {
                intra: self.l.intra[by4],
                comp_type: self.l.comp_type[by4],
                ref_0: [self.l.ref_0[0][by4], self.l.ref_0[1][by4]],
            }
        }
        fn a_filter_ref(&self, bx4: usize, dir: usize) -> ([i8; 2], u8) {
            (
                [self.a.ref_0[0][bx4], self.a.ref_0[1][bx4]],
                self.a.filter[dir][bx4],
            )
        }
        fn l_filter_ref(&self, by4: usize, dir: usize) -> ([i8; 2], u8) {
            (
                [self.l.ref_0[0][by4], self.l.ref_0[1][by4]],
                self.l.filter[dir][by4],
            )
        }
        fn a_intra_has_odd_zero(&self, _: usize, _: usize) -> bool {
            false
        }
        fn l_intra_has_odd_zero(&self, _: usize, _: usize) -> bool {
            false
        }
        fn fill_tx(
            &mut self,
            bx4: usize,
            log2_w: usize,
            a_val: i8,
            by4: usize,
            log2_h: usize,
            l_val: i8,
        ) {
            self.a.tx[bx4..bx4 + (1 << log2_w)].fill(a_val);
            self.l.tx[by4..by4 + (1 << log2_h)].fill(l_val);
            self.tx_fills.push((bx4, log2_w, a_val, by4, log2_h, l_val));
        }
        fn fill_uvmode(&mut self, _: usize, _: usize, _: usize, _: usize, _: u8) {}
        fn update_intra_ctx(
            &mut self,
            _: usize,
            _: usize,
            _: usize,
            _: usize,
            _: i8,
            _: i8,
            _: u8,
            _: u8,
            _: u8,
            _: u8,
            _: u8,
            _: bool,
        ) {
        }
        fn update_intrabc_ctx(&mut self, _: usize, _: usize, _: usize, _: usize, _: u8, _: u8) {}
        fn update_inter_ctx(
            &mut self,
            _: usize,
            _: usize,
            _: usize,
            _: usize,
            _: u8,
            _: u8,
            _: u8,
            _: u8,
            _: [u8; 2],
            _: u8,
            _: [i8; 2],
        ) {
        }
        fn with_msac_cdf<R>(&mut self, f: impl FnOnce(&mut Msac<'_>, &mut CdfContext) -> R) -> R {
            // Re-init is not needed here; test only exercises lossless/skip vartx paths.
            let data = [0u8; 8];
            let mut msac = Msac::init(&mut self.msac, &data, false);
            f(&mut msac, &mut self.cdf)
        }
        fn with_pal_decode_ctx<R>(
            &mut self,
            _: bool,
            _: impl FnOnce(
                &mut Msac<'_>,
                &mut CdfContext,
                &mut [u8; 4096],
                &mut [[u8; 8]; 64],
                &mut [u8; 64],
                Option<&mut [MaybeUninit<u8>]>,
            ) -> R,
        ) -> R {
            unreachable!()
        }
        fn prev_segmap_get(&self, _: i32, _: i32, _: i32, _: i32) -> Option<u32> {
            None
        }
        fn cur_segmap_predict(&self, _: i32, _: i32, _: bool, _: bool) -> (u32, usize) {
            (0, 0)
        }
        fn cur_segmap_fill(&mut self, _: i32, _: i32, _: usize, _: i32, _: u8) {}
        fn cdef_idx_is_unset(&self, _: usize) -> bool {
            false
        }
        fn set_cdef_idx(&mut self, _: usize, _: i32, _: i32, _: i8) {}
        fn last_qidx(&self) -> i32 {
            128
        }
        fn set_last_qidx(&mut self, _: i32) {}
        fn last_delta_lf(&self) -> [i8; 4] {
            [0; 4]
        }
        fn set_last_delta_lf(&mut self, _: [i8; 4]) {}
        fn update_tile_quant_and_lf(&mut self, _: i32, _: [i8; 4]) {}
        fn read_pal_plane(
            &mut self,
            _: &BlockCommon,
            _: &mut Av1BlockIntra,
            _: i32,
            _: i32,
            _: i32,
            _: i32,
        ) {
        }
        fn read_pal_uv(&mut self, _: &BlockCommon, _: &mut Av1BlockIntra, _: i32, _: i32, _: i32) {}
        fn copy_pal_block_y(&mut self, _: i32, _: i32, _: i32, _: i32) {}
        fn copy_pal_block_uv(&mut self, _: i32, _: i32, _: i32, _: i32) {}
        fn recon_b_intra(
            &mut self,
            _: BlockSize,
            _: EdgeFlags,
            _: &BlockCommon,
            _: &Av1BlockIntra,
        ) {
        }
        fn recon_b_inter(&mut self, _: BlockSize, _: &BlockCommon, _: &InterBlockInfo) -> i32 {
            0
        }
        fn create_lf_mask_intra(
            &mut self,
            _: usize,
            _: BlockSize,
            _: RectTxfmSize,
            _: RectTxfmSize,
            _: usize,
            _: usize,
            _: usize,
            _: usize,
            _: bool,
        ) {
        }
        fn create_lf_mask_inter(
            &mut self,
            _: usize,
            _: i8,
            _: bool,
            _: bool,
            _: BlockSize,
            _: RectTxfmSize,
            _: [u16; 2],
            _: RectTxfmSize,
            _: usize,
            _: usize,
            _: usize,
            _: usize,
            _: bool,
        ) {
        }
        fn set_warpmv(&mut self, _: Dav1dWarpedMotionParams) {}
        fn splat_mv(&mut self, _: refmvs_block, _: i32, _: i32) {}
        fn set_noskip_mask(&mut self, _: usize, _: usize, _: usize, _: usize) {}
    }

    #[test]
    fn read_vartx_tree_handles_lossless_and_skip_without_overwriting_neighbors() {
        let data = [0x55u8; 32];
        let mut backend = MockBlockBackend::new(&data);
        backend.frame_hdr.segmentation.lossless[1] = 1;

        let mut inter = InterBlockInfo::default();
        let uvtx = read_vartx_tree(&mut backend, &mut inter, 0, 1, BS_16x16, 4, 8);
        assert_eq!(uvtx, TX_4X4 as u8);
        assert_eq!(inter.max_ytx, TX_4X4 as u8);
        assert_eq!(&backend.a.tx[4..8], &[TX_4X4 as i8; 4]);
        assert_eq!(backend.a.tx[3], TX_64X64 as i8);
        assert_eq!(backend.a.tx[8], TX_64X64 as i8);

        let mut inter_skip = InterBlockInfo::default();
        let uvtx_skip = read_vartx_tree(&mut backend, &mut inter_skip, 1, 0, BS_8x8, 16, 16);
        assert_eq!(uvtx_skip, TX_4X4 as u8);
        assert_eq!(inter_skip.max_ytx, TX_8X8 as u8);
        assert_eq!(&backend.a.tx[16..18], &[1i8; 2]);
        assert_eq!(backend.a.tx[15], TX_64X64 as i8);
        assert_eq!(backend.a.tx[18], TX_64X64 as i8);

        // Non-skip switchable 16x16 exercises `read_tx_tree`.
        let mut inter_sw = InterBlockInfo::default();
        let uvtx_sw = read_vartx_tree(&mut backend, &mut inter_sw, 0, 0, BS_16x16, 0, 0);
        assert_eq!(uvtx_sw, TX_8X8 as u8);
        assert_eq!(inter_sw.max_ytx, TX_16X16 as u8);
    }
}
