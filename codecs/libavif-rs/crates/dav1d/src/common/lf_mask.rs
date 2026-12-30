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

// Ported from upstream/dav1d/src/lf_mask.c.

#![forbid(unsafe_code)]

use crate::common::ctx::{memset_likely_pow2, memset_pow2};
use crate::common::tables::{dav1d_block_dimensions, dav1d_txfm_dimensions};
use crate::types::{
    Av1FilterLUT, BlockSize, Dav1dFrameHeader, Dav1dLoopfilterModeRefDeltas, Dav1dPixelLayout,
    RectTxfmSize, DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I444, TX_4X4,
};

/// Sink for loop-filter edge masks and per-4x4-block filter levels.
///
/// Using per-slot operations allows callers in multi-threaded decoding to write
/// strictly disjoint `Av1Filter` quadrant slots and strictly disjoint channel
/// bytes in `lf.level` (issue #573) without creating overlapping whole-struct
/// or whole-array `&mut` borrows.
pub(crate) trait LfMaskOutput {
    fn or_y(&mut self, dir: usize, pos: usize, lvl: usize, sidx: usize, mask: u16);
    fn or_uv(&mut self, dir: usize, pos: usize, lvl: usize, sidx: usize, mask: u16);
    fn write_level_y(&mut self, x: usize, y: usize, v_lvl: u8, h_lvl: u8);
    fn write_level_uv(&mut self, x: usize, y: usize, u_lvl: u8, v_lvl: u8);
}

fn decomp_tx(
    txa: &mut [[[[u8; 32]; 32]; 2]; 2],
    ty: usize,
    tx: usize,
    from: RectTxfmSize,
    depth: usize,
    y_off: usize,
    x_off: usize,
    tx_masks: [u16; 2],
) {
    let t_dim = &dav1d_txfm_dimensions[from as usize];
    let is_split = if from == TX_4X4 || depth > 1 {
        false
    } else {
        ((tx_masks[depth] as u32 >> (y_off * 4 + x_off)) & 1) != 0
    };

    if is_split {
        let sub = t_dim.sub as RectTxfmSize;
        let htw4 = (t_dim.w >> 1) as usize;
        let hth4 = (t_dim.h >> 1) as usize;

        decomp_tx(txa, ty, tx, sub, depth + 1, y_off * 2, x_off * 2, tx_masks);
        if t_dim.w >= t_dim.h {
            decomp_tx(
                txa,
                ty,
                tx + htw4,
                sub,
                depth + 1,
                y_off * 2,
                x_off * 2 + 1,
                tx_masks,
            );
        }
        if t_dim.h >= t_dim.w {
            decomp_tx(
                txa,
                ty + hth4,
                tx,
                sub,
                depth + 1,
                y_off * 2 + 1,
                x_off * 2,
                tx_masks,
            );
            if t_dim.w >= t_dim.h {
                decomp_tx(
                    txa,
                    ty + hth4,
                    tx + htw4,
                    sub,
                    depth + 1,
                    y_off * 2 + 1,
                    x_off * 2 + 1,
                    tx_masks,
                );
            }
        }
    } else {
        let lw = t_dim.lw.min(2);
        let lh = t_dim.lh.min(2);
        let log2_w = t_dim.lw as usize;
        assert!(log2_w <= 4, "unexpected transform log2 width {log2_w}");
        let th = t_dim.h as usize;

        for y in 0..th {
            memset_pow2(&mut txa[0][0][ty + y][tx..], log2_w, lw);
            memset_pow2(&mut txa[1][0][ty + y][tx..], log2_w, lh);
            txa[0][1][ty + y][tx] = t_dim.w;
        }
        memset_pow2(&mut txa[1][1][ty][tx..], log2_w, t_dim.h);
    }
}

#[inline]
fn mask_edges_inter(
    out: &mut impl LfMaskOutput,
    by4: usize,
    bx4: usize,
    w4: usize,
    h4: usize,
    skip: bool,
    max_tx: RectTxfmSize,
    tx_masks: [u16; 2],
    a: &mut [u8],
    l: &mut [u8],
) {
    let t_dim = &dav1d_txfm_dimensions[max_tx as usize];
    let mut txa = [[[[0u8; 32]; 32]; 2]; 2];

    let mut y_off = 0usize;
    let mut y0 = 0usize;
    while y0 < h4 {
        let mut x_off = 0usize;
        let mut x0 = 0usize;
        while x0 < w4 {
            decomp_tx(&mut txa, y0, x0, max_tx, 0, y_off, x_off, tx_masks);
            x0 += t_dim.w as usize;
            x_off += 1;
        }
        y0 += t_dim.h as usize;
        y_off += 1;
    }

    // Left block edge
    let mut mask = 1u32 << by4;
    for y in 0..h4 {
        let sidx = usize::from(mask >= 0x10000);
        let smask = (mask >> (sidx << 4)) as u16;
        let lvl = usize::from(txa[0][0][y][0].min(l[y]));
        out.or_y(0, bx4, lvl, sidx, smask);
        mask <<= 1;
    }

    // Top block edge
    let mut mask = 1u32 << bx4;
    for x in 0..w4 {
        let sidx = usize::from(mask >= 0x10000);
        let smask = (mask >> (sidx << 4)) as u16;
        let lvl = usize::from(txa[1][0][0][x].min(a[x]));
        out.or_y(1, by4, lvl, sidx, smask);
        mask <<= 1;
    }

    if !skip {
        // Inner vertical edges
        let mut mask = 1u32 << by4;
        for y in 0..h4 {
            let sidx = usize::from(mask >= 0x10000);
            let smask = (mask >> (sidx << 4)) as u16;
            let mut ltx = txa[0][0][y][0];
            let mut x = txa[0][1][y][0] as usize;
            while x < w4 {
                let rtx = txa[0][0][y][x];
                out.or_y(0, bx4 + x, usize::from(rtx.min(ltx)), sidx, smask);
                ltx = rtx;
                x += txa[0][1][y][x] as usize;
            }
            mask <<= 1;
        }

        // Inner horizontal edges
        let mut mask = 1u32 << bx4;
        for x in 0..w4 {
            let sidx = usize::from(mask >= 0x10000);
            let smask = (mask >> (sidx << 4)) as u16;
            let mut ttx = txa[1][0][0][x];
            let mut y = txa[1][1][0][x] as usize;
            while y < h4 {
                let btx = txa[1][0][y][x];
                out.or_y(1, by4 + y, usize::from(ttx.min(btx)), sidx, smask);
                ttx = btx;
                y += txa[1][1][y][x] as usize;
            }
            mask <<= 1;
        }
    }

    for y in 0..h4 {
        l[y] = txa[0][0][y][w4 - 1];
    }
    a[..w4].copy_from_slice(&txa[1][0][h4 - 1][..w4]);
}

#[inline]
fn mask_edges_intra(
    out: &mut impl LfMaskOutput,
    by4: usize,
    bx4: usize,
    w4: usize,
    h4: usize,
    tx: RectTxfmSize,
    a: &mut [u8],
    l: &mut [u8],
) {
    let t_dim = &dav1d_txfm_dimensions[tx as usize];
    let twl4c = t_dim.lw.min(2);
    let thl4c = t_dim.lh.min(2);

    // Left block edge
    let mut mask = 1u32 << by4;
    for y in 0..h4 {
        let sidx = usize::from(mask >= 0x10000);
        let smask = (mask >> (sidx << 4)) as u16;
        let lvl = usize::from(twl4c.min(l[y]));
        out.or_y(0, bx4, lvl, sidx, smask);
        mask <<= 1;
    }

    // Top block edge
    let mut mask = 1u32 << bx4;
    for x in 0..w4 {
        let sidx = usize::from(mask >= 0x10000);
        let smask = (mask >> (sidx << 4)) as u16;
        let lvl = usize::from(thl4c.min(a[x]));
        out.or_y(1, by4, lvl, sidx, smask);
        mask <<= 1;
    }

    // Inner vertical edges
    let hstep = t_dim.w as usize;
    let t = 1u64 << by4;
    let inner = ((t << h4) - t) as u32;
    let inner1 = (inner & 0xffff) as u16;
    let inner2 = (inner >> 16) as u16;
    let mut x = hstep;
    while x < w4 {
        if inner1 != 0 {
            out.or_y(0, bx4 + x, usize::from(twl4c), 0, inner1);
        }
        if inner2 != 0 {
            out.or_y(0, bx4 + x, usize::from(twl4c), 1, inner2);
        }
        x += hstep;
    }

    // Inner horizontal edges
    let vstep = t_dim.h as usize;
    let t = 1u64 << bx4;
    let inner = ((t << w4) - t) as u32;
    let inner1 = (inner & 0xffff) as u16;
    let inner2 = (inner >> 16) as u16;
    let mut y = vstep;
    while y < h4 {
        if inner1 != 0 {
            out.or_y(1, by4 + y, usize::from(thl4c), 0, inner1);
        }
        if inner2 != 0 {
            out.or_y(1, by4 + y, usize::from(thl4c), 1, inner2);
        }
        y += vstep;
    }

    memset_likely_pow2(a, w4, thl4c);
    memset_likely_pow2(l, h4, twl4c);
}

fn mask_edges_chroma(
    out: &mut impl LfMaskOutput,
    cby4: usize,
    cbx4: usize,
    cw4: usize,
    ch4: usize,
    skip_inter: bool,
    tx: RectTxfmSize,
    a: &mut [u8],
    l: &mut [u8],
    ss_hor: usize,
    ss_ver: usize,
) {
    let t_dim = &dav1d_txfm_dimensions[tx as usize];
    let twl4c = u8::from(t_dim.lw != 0);
    let thl4c = u8::from(t_dim.lh != 0);

    let vbits = 4 - ss_ver;
    let hbits = 4 - ss_hor;
    let vmask = 16usize >> ss_ver;
    let hmask = 16usize >> ss_hor;
    let vmax = 1u32 << vmask;
    let hmax = 1u32 << hmask;

    // Left block edge
    let mut mask = 1u32 << cby4;
    for y in 0..ch4 {
        let sidx = usize::from(mask >= vmax);
        let smask = (mask >> (sidx << vbits)) as u16;
        let lvl = usize::from(twl4c.min(l[y]));
        out.or_uv(0, cbx4, lvl, sidx, smask);
        mask <<= 1;
    }

    // Top block edge
    let mut mask = 1u32 << cbx4;
    for x in 0..cw4 {
        let sidx = usize::from(mask >= hmax);
        let smask = (mask >> (sidx << hbits)) as u16;
        let lvl = usize::from(thl4c.min(a[x]));
        out.or_uv(1, cby4, lvl, sidx, smask);
        mask <<= 1;
    }

    if !skip_inter {
        // Inner vertical edges
        let hstep = t_dim.w as usize;
        let t = 1u64 << cby4;
        let inner = ((t << ch4) - t) as u32;
        let inner1 = (inner & ((1u32 << vmask) - 1)) as u16;
        let inner2 = (inner >> vmask) as u16;
        let mut x = hstep;
        while x < cw4 {
            if inner1 != 0 {
                out.or_uv(0, cbx4 + x, usize::from(twl4c), 0, inner1);
            }
            if inner2 != 0 {
                out.or_uv(0, cbx4 + x, usize::from(twl4c), 1, inner2);
            }
            x += hstep;
        }

        // Inner horizontal edges
        let vstep = t_dim.h as usize;
        let t = 1u64 << cbx4;
        let inner = ((t << cw4) - t) as u32;
        let inner1 = (inner & ((1u32 << hmask) - 1)) as u16;
        let inner2 = (inner >> hmask) as u16;
        let mut y = vstep;
        while y < ch4 {
            if inner1 != 0 {
                out.or_uv(1, cby4 + y, usize::from(thl4c), 0, inner1);
            }
            if inner2 != 0 {
                out.or_uv(1, cby4 + y, usize::from(thl4c), 1, inner2);
            }
            y += vstep;
        }
    }

    memset_likely_pow2(a, cw4, thl4c);
    memset_likely_pow2(l, ch4, twl4c);
}

pub(crate) fn dav1d_create_lf_mask_intra(
    out: &mut impl LfMaskOutput,
    filter_level: [u8; 4],
    bx: i32,
    by: i32,
    iw: i32,
    ih: i32,
    bs: BlockSize,
    ytx: RectTxfmSize,
    uvtx: RectTxfmSize,
    layout: Dav1dPixelLayout,
    ay: &mut [u8],
    ly: &mut [u8],
    chroma_edges: Option<(&mut [u8], &mut [u8])>,
) {
    let b_dim = &dav1d_block_dimensions[bs as usize];
    let bw4 = (iw - bx).min(i32::from(b_dim[0]));
    let bh4 = (ih - by).min(i32::from(b_dim[1]));
    let bx4 = (bx & 31) as usize;
    let by4 = (by & 31) as usize;

    assert!(bw4 >= 0 && bh4 >= 0);
    if bw4 != 0 && bh4 != 0 {
        let bw4 = bw4 as usize;
        let bh4 = bh4 as usize;
        let bx_u = bx as usize;
        let by_u = by as usize;
        for y in 0..bh4 {
            for x in 0..bw4 {
                out.write_level_y(bx_u + x, by_u + y, filter_level[0], filter_level[1]);
            }
        }
        mask_edges_intra(out, by4, bx4, bw4, bh4, ytx, ay, ly);
    }

    let Some((auv, luv)) = chroma_edges else {
        return;
    };

    let ss_ver = i32::from(layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(layout != DAV1D_PIXEL_LAYOUT_I444);
    let cbw4 =
        (((iw + ss_hor) >> ss_hor) - (bx >> ss_hor)).min((i32::from(b_dim[0]) + ss_hor) >> ss_hor);
    let cbh4 =
        (((ih + ss_ver) >> ss_ver) - (by >> ss_ver)).min((i32::from(b_dim[1]) + ss_ver) >> ss_ver);

    assert!(cbw4 >= 0 && cbh4 >= 0);
    if cbw4 == 0 || cbh4 == 0 {
        return;
    }

    let cbw4 = cbw4 as usize;
    let cbh4 = cbh4 as usize;
    let ss_hor_u = ss_hor as usize;
    let ss_ver_u = ss_ver as usize;
    let cbx4 = bx4 >> ss_hor_u;
    let cby4 = by4 >> ss_ver_u;
    let cbx_u = (bx >> ss_hor) as usize;
    let cby_u = (by >> ss_ver) as usize;

    for y in 0..cbh4 {
        for x in 0..cbw4 {
            out.write_level_uv(cbx_u + x, cby_u + y, filter_level[2], filter_level[3]);
        }
    }
    mask_edges_chroma(
        out, cby4, cbx4, cbw4, cbh4, false, uvtx, auv, luv, ss_hor_u, ss_ver_u,
    );
}

pub(crate) fn dav1d_create_lf_mask_inter(
    out: &mut impl LfMaskOutput,
    filter_level: [u8; 4],
    bx: i32,
    by: i32,
    iw: i32,
    ih: i32,
    skip: bool,
    bs: BlockSize,
    max_ytx: RectTxfmSize,
    tx_masks: [u16; 2],
    uvtx: RectTxfmSize,
    layout: Dav1dPixelLayout,
    ay: &mut [u8],
    ly: &mut [u8],
    chroma_edges: Option<(&mut [u8], &mut [u8])>,
) {
    let b_dim = &dav1d_block_dimensions[bs as usize];
    let bw4 = (iw - bx).min(i32::from(b_dim[0]));
    let bh4 = (ih - by).min(i32::from(b_dim[1]));
    let bx4 = (bx & 31) as usize;
    let by4 = (by & 31) as usize;

    assert!(bw4 >= 0 && bh4 >= 0);
    if bw4 != 0 && bh4 != 0 {
        let bw4 = bw4 as usize;
        let bh4 = bh4 as usize;
        let bx_u = bx as usize;
        let by_u = by as usize;
        for y in 0..bh4 {
            for x in 0..bw4 {
                out.write_level_y(bx_u + x, by_u + y, filter_level[0], filter_level[1]);
            }
        }
        mask_edges_inter(out, by4, bx4, bw4, bh4, skip, max_ytx, tx_masks, ay, ly);
    }

    let Some((auv, luv)) = chroma_edges else {
        return;
    };

    let ss_ver = i32::from(layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(layout != DAV1D_PIXEL_LAYOUT_I444);
    let cbw4 =
        (((iw + ss_hor) >> ss_hor) - (bx >> ss_hor)).min((i32::from(b_dim[0]) + ss_hor) >> ss_hor);
    let cbh4 =
        (((ih + ss_ver) >> ss_ver) - (by >> ss_ver)).min((i32::from(b_dim[1]) + ss_ver) >> ss_ver);

    assert!(cbw4 >= 0 && cbh4 >= 0);
    if cbw4 == 0 || cbh4 == 0 {
        return;
    }

    let cbw4 = cbw4 as usize;
    let cbh4 = cbh4 as usize;
    let ss_hor_u = ss_hor as usize;
    let ss_ver_u = ss_ver as usize;
    let cbx4 = bx4 >> ss_hor_u;
    let cby4 = by4 >> ss_ver_u;
    let cbx_u = (bx >> ss_hor) as usize;
    let cby_u = (by >> ss_ver) as usize;

    for y in 0..cbh4 {
        for x in 0..cbw4 {
            out.write_level_uv(cbx_u + x, cby_u + y, filter_level[2], filter_level[3]);
        }
    }
    mask_edges_chroma(
        out, cby4, cbx4, cbw4, cbh4, skip, uvtx, auv, luv, ss_hor_u, ss_ver_u,
    );
}

pub(crate) fn dav1d_calc_eih(lim_lut: &mut Av1FilterLUT, filter_sharpness: i32) {
    let sharp = filter_sharpness;
    for level in 0..64i32 {
        let mut limit = level;
        if sharp > 0 {
            limit >>= (sharp + 3) >> 2;
            limit = limit.min(9 - sharp);
        }
        limit = limit.max(1);
        lim_lut.i[level as usize] = limit as u8;
        lim_lut.e[level as usize] = (2 * (level + 2) + limit) as u8;
    }
    lim_lut.sharp[0] = ((sharp + 3) >> 2) as u64;
    lim_lut.sharp[1] = if sharp != 0 { (9 - sharp) as u64 } else { 0xff };
}

fn calc_lf_value(
    lflvl_values: &mut [[u8; 2]; 8],
    base_lvl: i32,
    lf_delta: i32,
    seg_delta: i32,
    mr_delta: Option<&Dav1dLoopfilterModeRefDeltas>,
) {
    let base = ((base_lvl + lf_delta).clamp(0, 63) + seg_delta).clamp(0, 63);
    let Some(mr_delta) = mr_delta else {
        lflvl_values.fill([base as u8; 2]);
        return;
    };

    let sh = i32::from(base >= 32);
    let ref0 = (base + i32::from(mr_delta.ref_delta[0]) * (1 << sh)).clamp(0, 63) as u8;
    lflvl_values[0] = [ref0, ref0];
    for r in 1..8 {
        for m in 0..2 {
            let delta = i32::from(mr_delta.mode_delta[m]) + i32::from(mr_delta.ref_delta[r]);
            lflvl_values[r][m] = (base + delta * (1 << sh)).clamp(0, 63) as u8;
        }
    }
}

#[inline]
fn calc_lf_value_chroma(
    lflvl_values: &mut [[u8; 2]; 8],
    base_lvl: i32,
    lf_delta: i32,
    seg_delta: i32,
    mr_delta: Option<&Dav1dLoopfilterModeRefDeltas>,
) {
    if base_lvl == 0 {
        lflvl_values.fill([0; 2]);
    } else {
        calc_lf_value(lflvl_values, base_lvl, lf_delta, seg_delta, mr_delta);
    }
}

pub(crate) fn dav1d_calc_lf_values(
    lflvl_values: &mut [[[[u8; 2]; 8]; 4]],
    hdr: &Dav1dFrameHeader,
    lf_delta: &[i8; 4],
) {
    let n_seg = if hdr.segmentation.enabled != 0 { 8 } else { 1 };
    if hdr.loopfilter.level_y[0] == 0 && hdr.loopfilter.level_y[1] == 0 {
        lflvl_values[..n_seg].fill([[[0; 2]; 8]; 4]);
        return;
    }

    let mr_deltas =
        (hdr.loopfilter.mode_ref_delta_enabled != 0).then_some(&hdr.loopfilter.mode_ref_deltas);
    let multi = hdr.delta.lf.multi != 0;

    for (s, seg_values) in lflvl_values[..n_seg].iter_mut().enumerate() {
        let segd = (hdr.segmentation.enabled != 0).then(|| &hdr.segmentation.seg_data.d[s]);

        calc_lf_value(
            &mut seg_values[0],
            i32::from(hdr.loopfilter.level_y[0]),
            i32::from(lf_delta[0]),
            segd.map_or(0, |d| i32::from(d.delta_lf_y_v)),
            mr_deltas,
        );
        calc_lf_value(
            &mut seg_values[1],
            i32::from(hdr.loopfilter.level_y[1]),
            i32::from(lf_delta[usize::from(multi)]),
            segd.map_or(0, |d| i32::from(d.delta_lf_y_h)),
            mr_deltas,
        );
        calc_lf_value_chroma(
            &mut seg_values[2],
            i32::from(hdr.loopfilter.level_u),
            i32::from(lf_delta[if multi { 2 } else { 0 }]),
            segd.map_or(0, |d| i32::from(d.delta_lf_u)),
            mr_deltas,
        );
        calc_lf_value_chroma(
            &mut seg_values[3],
            i32::from(hdr.loopfilter.level_v),
            i32::from(lf_delta[if multi { 3 } else { 0 }]),
            segd.map_or(0, |d| i32::from(d.delta_lf_v)),
            mr_deltas,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{
        Av1Filter, BS_128x128, BS_16x16, BS_32x16, BS_64x64, BS_8x8, DAV1D_PIXEL_LAYOUT_I400,
        DAV1D_PIXEL_LAYOUT_I422, RTX_32X16, TX_16X16, TX_32X32, TX_64X64, TX_8X8,
    };

    struct SafeMaskOutput {
        filter: Av1Filter,
        levels: Vec<[u8; 4]>,
        b4_stride: usize,
    }

    impl SafeMaskOutput {
        fn new(b4_stride: usize, rows: usize) -> Self {
            Self {
                filter: Av1Filter {
                    filter_y: [[[[0; 2]; 3]; 32]; 2],
                    filter_uv: [[[[0; 2]; 2]; 32]; 2],
                    cdef_idx: [0; 4],
                    noskip_mask: [[0; 2]; 16],
                },
                levels: vec![[0; 4]; b4_stride * rows],
                b4_stride,
            }
        }
    }

    impl LfMaskOutput for SafeMaskOutput {
        fn or_y(&mut self, dir: usize, pos: usize, lvl: usize, sidx: usize, mask: u16) {
            self.filter.filter_y[dir][pos][lvl][sidx] |= mask;
        }

        fn or_uv(&mut self, dir: usize, pos: usize, lvl: usize, sidx: usize, mask: u16) {
            self.filter.filter_uv[dir][pos][lvl][sidx] |= mask;
        }

        fn write_level_y(&mut self, x: usize, y: usize, v_lvl: u8, h_lvl: u8) {
            let entry = &mut self.levels[y * self.b4_stride + x];
            entry[0] = v_lvl;
            entry[1] = h_lvl;
        }

        fn write_level_uv(&mut self, x: usize, y: usize, u_lvl: u8, v_lvl: u8) {
            let entry = &mut self.levels[y * self.b4_stride + x];
            entry[2] = u_lvl;
            entry[3] = v_lvl;
        }
    }

    #[test]
    fn calc_eih_covers_all_sharpness_and_level_bounds() {
        for sharp in 0..=7 {
            let mut lut = Av1FilterLUT {
                __dav1d_align_e: [],
                e: [0; 64],
                __dav1d_align_i: [],
                i: [0; 64],
                __dav1d_align_sharp: [],
                sharp: [0; 2],
            };
            dav1d_calc_eih(&mut lut, sharp);
            assert_eq!(lut.sharp[0], ((sharp + 3) >> 2) as u64);
            assert_eq!(
                lut.sharp[1],
                if sharp != 0 { (9 - sharp) as u64 } else { 0xff }
            );
            assert_eq!(lut.i[0], 1);
            assert_eq!(lut.e[0], 5);
            for level in 0..64i32 {
                let mut expected_i = level;
                if sharp > 0 {
                    expected_i >>= (sharp + 3) >> 2;
                    expected_i = expected_i.min(9 - sharp);
                }
                expected_i = expected_i.max(1);
                assert_eq!(lut.i[level as usize], expected_i as u8);
                assert_eq!(lut.e[level as usize], (2 * (level + 2) + expected_i) as u8);
            }
        }
    }

    #[test]
    fn calc_lf_values_handles_zero_multi_seg_and_mode_ref_deltas() {
        let mut hdr = Dav1dFrameHeader {
            film_grain: crate::types::Dav1dFrameHeaderFilmGrain {
                data: crate::types::Dav1dFilmGrainData {
                    seed: 0,
                    num_y_points: 0,
                    y_points: [[0; 2]; 14],
                    chroma_scaling_from_luma: 0,
                    num_uv_points: [0; 2],
                    uv_points: [[[0; 2]; 10]; 2],
                    scaling_shift: 0,
                    ar_coeff_lag: 0,
                    ar_coeffs_y: [0; 24],
                    ar_coeffs_uv: [[0; 28]; 2],
                    ar_coeff_shift: 0,
                    grain_scale_shift: 0,
                    uv_mult: [0; 2],
                    uv_luma_mult: [0; 2],
                    uv_offset: [0; 2],
                    overlap_flag: 0,
                    clip_to_restricted_range: 0,
                },
                present: 0,
                update: 0,
            },
            frame_type: 0,
            width: [0; 2],
            height: 0,
            frame_offset: 0,
            temporal_id: 0,
            spatial_id: 0,
            show_existing_frame: 0,
            existing_frame_idx: 0,
            frame_id: 0,
            frame_presentation_delay: 0,
            show_frame: 0,
            showable_frame: 0,
            error_resilient_mode: 0,
            disable_cdf_update: 0,
            allow_screen_content_tools: 0,
            force_integer_mv: 0,
            frame_size_override: 0,
            primary_ref_frame: 0,
            buffer_removal_time_present: 0,
            operating_points: [crate::types::Dav1dFrameHeaderOperatingPoint {
                buffer_removal_time: 0,
            }; 32],
            refresh_frame_flags: 0,
            render_width: 0,
            render_height: 0,
            super_res: crate::types::Dav1dFrameHeaderSuperRes {
                width_scale_denominator: 8,
                enabled: 0,
            },
            have_render_size: 0,
            allow_intrabc: 0,
            frame_ref_short_signaling: 0,
            refidx: [0; 7],
            hp: 0,
            subpel_filter_mode: 0,
            switchable_motion_mode: 0,
            use_ref_frame_mvs: 0,
            refresh_context: 0,
            tiling: crate::types::Dav1dFrameHeaderTiling {
                uniform: 0,
                n_bytes: 0,
                min_log2_cols: 0,
                max_log2_cols: 0,
                log2_cols: 0,
                cols: 0,
                min_log2_rows: 0,
                max_log2_rows: 0,
                log2_rows: 0,
                rows: 0,
                col_start_sb: [0; 65],
                row_start_sb: [0; 65],
                update: 0,
            },
            quant: crate::types::Dav1dFrameHeaderQuant {
                yac: 0,
                ydc_delta: 0,
                udc_delta: 0,
                uac_delta: 0,
                vdc_delta: 0,
                vac_delta: 0,
                qm: 0,
                qm_y: 0,
                qm_u: 0,
                qm_v: 0,
            },
            segmentation: crate::types::Dav1dFrameHeaderSegmentation {
                enabled: 0,
                update_map: 0,
                temporal: 0,
                update_data: 0,
                seg_data: crate::types::Dav1dSegmentationDataSet {
                    d: [crate::types::Dav1dSegmentationData {
                        delta_q: 0,
                        delta_lf_y_v: 0,
                        delta_lf_y_h: 0,
                        delta_lf_u: 0,
                        delta_lf_v: 0,
                        ref_0: 0,
                        skip: 0,
                        globalmv: 0,
                    }; 8],
                    preskip: 0,
                    last_active_segid: 0,
                },
                lossless: [0; 8],
                qidx: [0; 8],
            },
            delta: crate::types::Dav1dFrameHeaderDelta {
                q: crate::types::Dav1dFrameHeaderDeltaQ {
                    present: 0,
                    res_log2: 0,
                },
                lf: crate::types::Dav1dFrameHeaderDeltaLf {
                    present: 0,
                    res_log2: 0,
                    multi: 0,
                },
            },
            all_lossless: 0,
            loopfilter: crate::types::Dav1dFrameHeaderLoopfilter {
                level_y: [0, 0],
                level_u: 0,
                level_v: 0,
                mode_ref_delta_enabled: 0,
                mode_ref_delta_update: 0,
                mode_ref_deltas: Dav1dLoopfilterModeRefDeltas {
                    mode_delta: [0; 2],
                    ref_delta: [0; 8],
                },
                sharpness: 0,
            },
            cdef: crate::types::Dav1dFrameHeaderCdef {
                damping: 0,
                n_bits: 0,
                y_strength: [0; 8],
                uv_strength: [0; 8],
            },
            restoration: crate::types::Dav1dFrameHeaderRestoration {
                type_0: [0; 3],
                unit_size: [0; 2],
            },
            txfm_mode: 0,
            switchable_comp_refs: 0,
            skip_mode_allowed: 0,
            skip_mode_enabled: 0,
            skip_mode_refs: [0; 2],
            warp_motion: 0,
            reduced_txtp_set: 0,
            gmv: [crate::types::Dav1dWarpedMotionParams {
                type_0: 0,
                matrix: [0; 6],
                u: crate::types::Dav1dWarpedMotionParamsUnion { abcd: [0; 4] },
            }; 7],
        };

        // Level Y == [0, 0] zeroes the active segment(s).
        let mut vals = [[[[9u8; 2]; 8]; 4]; 8];
        dav1d_calc_lf_values(&mut vals, &hdr, &[1, 2, 3, 4]);
        assert_eq!(vals[0], [[[0; 2]; 8]; 4]);
        assert_eq!(vals[1][0][0][0], 9);

        // Enable segmentation + mode/ref deltas + multi delta_lf, exercising sh=0 and sh=1
        // and chroma base_lvl==0 zeroing.
        hdr.segmentation.enabled = 1;
        hdr.loopfilter.level_y = [10, 40];
        hdr.loopfilter.level_u = 0;
        hdr.loopfilter.level_v = 60;
        hdr.loopfilter.mode_ref_delta_enabled = 1;
        hdr.loopfilter.mode_ref_deltas.ref_delta = [2, -3, 1, 0, 0, 0, 0, 4];
        hdr.loopfilter.mode_ref_deltas.mode_delta = [-1, 3];
        hdr.delta.lf.multi = 1;
        hdr.segmentation.seg_data.d[1].delta_lf_y_v = 5;
        hdr.segmentation.seg_data.d[1].delta_lf_y_h = -2;
        hdr.segmentation.seg_data.d[1].delta_lf_v = 5;

        dav1d_calc_lf_values(&mut vals, &hdr, &[1, -4, 7, 2]);
        // Segment 0, Y_V: base = 10 + 1 = 11 (sh = 0).
        assert_eq!(vals[0][0][0], [13, 13]);
        assert_eq!(vals[0][0][1], [7, 11]); // 11 + (-3 + -1) = 7, 11 + (-3 + 3) = 11
                                            // Segment 0, Y_H: base = 40 - 4 = 36 (sh = 1).
        assert_eq!(vals[0][1][0], [40, 40]); // 36 + 2 * 2
        assert_eq!(vals[0][1][7], [42, 50]); // 36 + (4 - 1) * 2 = 42, 36 + (4 + 3) * 2 = 50
                                             // Chroma U base_lvl == 0 stays all zero.
        assert_eq!(vals[0][2], [[0; 2]; 8]);
        // Segment 1, V: base = clamp(clamp(60 + 2, 0, 63) + 5, 0, 63) = 63 (sh = 1).
        assert_eq!(vals[1][3][0], [63, 63]);
        assert_eq!(vals[1][3][1], [55, 63]); // 63 + (-3 + -1)*2 = 55, 63 + (-3 + 3)*2 = 63
    }

    #[test]
    fn create_lf_mask_intra_full_sb128_and_clipped_edge_bounds() {
        // Full 128x128 block (w4=32, h4=32, by4=0, bx4=0) tests the 1u64 << 32 inner-mask path.
        let mut out = SafeMaskOutput::new(32, 32);
        let mut ay = [2u8; 32];
        let mut ly = [1u8; 32];
        let mut auv = [1u8; 16];
        let mut luv = [0u8; 16];

        dav1d_create_lf_mask_intra(
            &mut out,
            [12, 14, 16, 18],
            0,
            0,
            32,
            32,
            BS_128x128,
            TX_64X64,
            TX_32X32,
            DAV1D_PIXEL_LAYOUT_I420,
            &mut ay,
            &mut ly,
            Some((&mut auv, &mut luv)),
        );

        // Left edge of Y: min(twl4c=2, l=1) = 1 across all 32 rows -> both halves 0xffff.
        assert_eq!(out.filter.filter_y[0][0][1], [0xffff, 0xffff]);
        // Inner vertical edge at x = 16 (TX_64X64 w=16): lvl 2 across all 32 rows.
        assert_eq!(out.filter.filter_y[0][16][2], [0xffff, 0xffff]);
        // Top edge of Y: min(thl4c=2, a=2) = 2 across all 32 cols.
        assert_eq!(out.filter.filter_y[1][0][2], [0xffff, 0xffff]);
        // Inner horizontal edge at y = 16: lvl 2 across all 32 cols.
        assert_eq!(out.filter.filter_y[1][16][2], [0xffff, 0xffff]);
        // Chroma 4:2:0 left edge: min(1, 0) = 0 across 16 rows (8 in each half).
        assert_eq!(out.filter.filter_uv[0][0][0], [0x00ff, 0x00ff]);
        // Chroma 4:2:0 inner vertical edge at x = 8 (TX_32X32 w=8): lvl 1 across 16 rows.
        assert_eq!(out.filter.filter_uv[0][8][1], [0x00ff, 0x00ff]);
        // Context edge caches updated.
        assert_eq!(ay, [2u8; 32]);
        assert_eq!(ly, [2u8; 32]);
        assert_eq!(auv, [1u8; 16]);
        assert_eq!(luv, [1u8; 16]);
        // Level grid populated for both Y and UV.
        assert_eq!(out.levels[0], [12, 14, 16, 18]);
        assert_eq!(out.levels[31 * 32 + 31], [12, 14, 0, 0]);
        assert_eq!(out.levels[15 * 32 + 15], [12, 14, 16, 18]);

        // Clipped 64x64 block at image edge (only 12x8 4x4 units inside frame) + monochrome I400.
        let mut clipped = SafeMaskOutput::new(32, 32);
        let mut ay_clip = [0u8; 12];
        let mut ly_clip = [2u8; 8];
        dav1d_create_lf_mask_intra(
            &mut clipped,
            [20, 22, 0, 0],
            16,
            16,
            28,
            24,
            BS_64x64,
            TX_16X16,
            TX_16X16,
            DAV1D_PIXEL_LAYOUT_I400,
            &mut ay_clip,
            &mut ly_clip,
            None,
        );
        // bx4=16, by4=16, bw4=12, bh4=8 -> upper half (sidx=1) bits 0..8 for cols, 0..12 for rows.
        assert_eq!(clipped.filter.filter_y[0][16][2], [0, 0x00ff]);
        assert_eq!(clipped.filter.filter_y[0][20][2], [0, 0x00ff]);
        assert_eq!(clipped.filter.filter_y[0][24][2], [0, 0x00ff]);
        assert_eq!(clipped.filter.filter_y[1][16][0], [0, 0x0fff]);
        assert_eq!(clipped.filter.filter_y[1][20][2], [0, 0x0fff]);
        // Only the 12x8 clipped region received levels.
        assert_eq!(clipped.levels[16 * 32 + 16], [20, 22, 0, 0]);
        assert_eq!(clipped.levels[23 * 32 + 27], [20, 22, 0, 0]);
        assert_eq!(clipped.levels[24 * 32 + 16], [0, 0, 0, 0]);
        assert_eq!(clipped.levels[16 * 32 + 28], [0, 0, 0, 0]);
    }

    #[test]
    fn create_lf_mask_inter_splits_and_skip_behave_accurately() {
        // 32x16 block (8x4 in 4x4 units) with max_ytx = TX_32X16 (8x4) split at depth 0
        // into two 16x16 sub-transforms, and left sub-transform split again at depth 1
        // into four 8x8 transforms.
        let mut out = SafeMaskOutput::new(16, 16);
        let mut ay = [2u8; 8];
        let mut ly = [2u8; 4];
        let mut auv = [1u8; 4];
        let mut luv = [1u8; 4];
        // depth 0 bit 0 splits TX_32X16 -> two TX_16X16 (x_off=0 and x_off=1).
        // depth 1 bit 0 (y_off=0, x_off=0) splits left TX_16X16 -> four TX_8X8.
        let tx_masks = [0b1u16, 0b1u16];

        dav1d_create_lf_mask_inter(
            &mut out,
            [30, 31, 32, 33],
            4,
            2,
            16,
            16,
            false,
            BS_32x16,
            RTX_32X16,
            tx_masks,
            TX_8X8,
            DAV1D_PIXEL_LAYOUT_I422,
            &mut ay,
            &mut ly,
            Some((&mut auv, &mut luv)),
        );

        // Left half of block has 8x8 (lw=1, lh=1), right half has 16x16 (lw=2, lh=2).
        // Inner vertical edge at bx4 + 2 = 6 (between 8x8 and 8x8) -> lvl 1 for rows 2..6.
        let row_mask = 0b0011_1100u16;
        assert_eq!(out.filter.filter_y[0][6][1][0], row_mask);
        // Inner vertical edge at bx4 + 4 = 8 (between 8x8 and 16x16) -> min(1, 2) = 1.
        assert_eq!(out.filter.filter_y[0][8][1][0], row_mask);
        // Inner horizontal edge at by4 + 2 = 4 only exists for left half cols 4..8 (not 8..12!).
        assert_eq!(out.filter.filter_y[1][4][1][0], 0b1111_0000u16);
        assert_eq!(out.filter.filter_y[1][4][2][0], 0);
        // Bottom edge cache `ay` reflects 8x8 (1) on left 4 units and 16x16 (2) on right 4.
        assert_eq!(ay, [1, 1, 1, 1, 2, 2, 2, 2]);
        // Right edge cache `ly` reflects right-side 16x16 (2).
        assert_eq!(ly, [2, 2, 2, 2]);

        // With `skip = true`, interior edges must NOT be added (only outer left/top edges).
        let mut skipped = SafeMaskOutput::new(16, 16);
        let mut ay_s = [2u8; 4];
        let mut ly_s = [2u8; 4];
        dav1d_create_lf_mask_inter(
            &mut skipped,
            [10, 10, 0, 0],
            0,
            0,
            16,
            16,
            true,
            BS_16x16,
            TX_8X8,
            [0, 0],
            TX_8X8,
            DAV1D_PIXEL_LAYOUT_I400,
            &mut ay_s,
            &mut ly_s,
            None,
        );
        assert_eq!(skipped.filter.filter_y[0][0][1][0], 0x000f);
        assert_eq!(skipped.filter.filter_y[0][2][1][0], 0);
        assert_eq!(skipped.filter.filter_y[1][0][1][0], 0x000f);
        assert_eq!(skipped.filter.filter_y[1][2][1][0], 0);

        // Zero-area block outside frame boundary (bx == iw) is a no-op.
        let mut empty = SafeMaskOutput::new(8, 8);
        let mut empty_a = [];
        let mut empty_l = [];
        dav1d_create_lf_mask_intra(
            &mut empty,
            [5, 5, 5, 5],
            8,
            0,
            8,
            8,
            BS_8x8,
            TX_4X4,
            TX_4X4,
            DAV1D_PIXEL_LAYOUT_I420,
            &mut empty_a,
            &mut empty_l,
            Some((&mut [], &mut [])),
        );
        assert_eq!(empty.filter.filter_y, [[[[0; 2]; 3]; 32]; 2]);
        assert_eq!(empty.filter.filter_uv, [[[[0; 2]; 2]; 32]; 2]);
    }
}
