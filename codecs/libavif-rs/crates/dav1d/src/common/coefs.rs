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

// Ported from decode_coefs and its helpers in upstream/dav1d/src/recon_tmpl.c.

//! The transform coefficients of one block, shared by both pixel sizes: the
//! original instantiates `decode_coefs` per bit depth, but only the width of a
//! stored coefficient differs.
//!
//! The original calls an arithmetic decoder function per symbol. Here
//! [`SymbolReader`] inlines them and keeps the state of the decoder in locals
//! from the end-of-block position to the last sign.

#![forbid(unsafe_code)]

use crate::common::scan::dav1d_scans;
use crate::common::symbol_reader::SymbolReader;
use crate::common::tables::{
    dav1d_block_dimensions, dav1d_filter_mode_to_y_mode, dav1d_lo_ctx_offsets, dav1d_skip_ctx,
    dav1d_tx_type_class, dav1d_tx_types_per_set, dav1d_txfm_dimensions, dav1d_txtp_from_uvmode,
};
use crate::types::*;

/// A coefficient as the inverse transforms take it: `i16` for 8-bit pixels,
/// `i32` for 16-bit pixels.
pub(crate) trait Coef: Copy {
    /// The bit depth of the pixels.
    fn bit_depth(bpc: i32) -> i32;
    fn new(value: i32) -> Self;
    fn get(self) -> i32;
}
impl Coef for i16 {
    #[inline(always)]
    fn bit_depth(_: i32) -> i32 {
        8
    }
    #[inline(always)]
    fn new(value: i32) -> Self {
        value as i16
    }
    #[inline(always)]
    fn get(self) -> i32 {
        self as i32
    }
}
impl Coef for i32 {
    #[inline(always)]
    fn bit_depth(bpc: i32) -> i32 {
        bpc
    }
    #[inline(always)]
    fn new(value: i32) -> Self {
        value
    }
    #[inline(always)]
    fn get(self) -> i32 {
        self
    }
}

/// Prediction mode information needed to decode a transform block's transform type.
#[derive(Copy, Clone)]
pub(crate) enum CoefBlockPred {
    Inter,
    Intra {
        y_mode: u8,
        y_angle: i8,
        uv_mode: u8,
    },
}

/// Per-block metadata passed to [`decode_coefs`].
#[derive(Copy, Clone)]
pub(crate) struct CoefBlockCtx {
    pub(crate) tx: RectTxfmSize,
    pub(crate) bs: BlockSize,
    pub(crate) pred: CoefBlockPred,
    pub(crate) plane: usize,
    pub(crate) lossless: bool,
    pub(crate) qidx: u8,
    pub(crate) reduced_txtp_set: bool,
    pub(crate) layout: Dav1dPixelLayout,
    pub(crate) bpc: i32,
    pub(crate) dq: [u16; 2],
    pub(crate) qm: Option<&'static [u8]>,
}

#[inline]
fn umin(a: u32, b: u32) -> u32 {
    a.min(b)
}

#[inline]
fn get_uv_inter_txtp(uvt_dim: &TxfmInfo, ytxtp: TxfmType) -> TxfmType {
    if uvt_dim.max == TX_32X32 as u8 {
        return if ytxtp == IDTX { IDTX } else { DCT_DCT };
    }
    if uvt_dim.min == TX_16X16 as u8
        && ((1u32 << ytxtp)
            & ((1u32 << H_FLIPADST) | (1u32 << V_FLIPADST) | (1u32 << H_ADST) | (1u32 << V_ADST)))
            != 0
    {
        return DCT_DCT;
    }
    ytxtp
}

#[inline]
fn any_not_0x40(slice: &[u8], log2_len: u8) -> u32 {
    let any = match log2_len {
        0 => slice[0] != 0x40,
        1 => slice[..2].iter().any(|&v| v != 0x40),
        2 => slice[..4].iter().any(|&v| v != 0x40),
        3 => slice[..8].iter().any(|&v| v != 0x40),
        _ => unreachable!("invalid chroma tx log2 size: {log2_len}"),
    };
    u32::from(any)
}

#[inline]
fn or_bytes(slice: &[u8], log2_len: u8) -> u32 {
    let bits = match log2_len {
        0 => slice[0],
        1 => slice[..2].iter().fold(0u8, |acc, &v| acc | v),
        2 => slice[..4].iter().fold(0u8, |acc, &v| acc | v),
        3 => slice[..8].iter().fold(0u8, |acc, &v| acc | v),
        4 => slice[..16].iter().fold(0u8, |acc, &v| acc | v),
        _ => unreachable!("invalid luma tx log2 size: {log2_len}"),
    };
    bits as u32
}

#[inline]
fn get_skip_ctx(
    t_dim: &TxfmInfo,
    bs: BlockSize,
    a: &[u8],
    l: &[u8],
    chroma: bool,
    layout: Dav1dPixelLayout,
) -> u32 {
    let b_dim = &dav1d_block_dimensions[bs as usize];
    if chroma {
        let ss_ver = i32::from(layout == DAV1D_PIXEL_LAYOUT_I420);
        let ss_hor = i32::from(layout != DAV1D_PIXEL_LAYOUT_I444);
        let not_one_blk = u32::from(
            (b_dim[2] as i32 - i32::from(b_dim[2] != 0 && ss_hor != 0) > t_dim.lw as i32)
                || (b_dim[3] as i32 - i32::from(b_dim[3] != 0 && ss_ver != 0) > t_dim.lh as i32),
        );
        let ca = any_not_0x40(a, t_dim.lw);
        let cl = any_not_0x40(l, t_dim.lh);
        7 + not_one_blk * 3 + ca + cl
    } else if b_dim[2] == t_dim.lw && b_dim[3] == t_dim.lh {
        0
    } else {
        let la = or_bytes(a, t_dim.lw);
        let ll = or_bytes(l, t_dim.lh);
        dav1d_skip_ctx[umin(la & 0x3f, 4) as usize][umin(ll & 0x3f, 4) as usize] as u32
    }
}

#[inline]
fn sum_dc_signs(slice: &[u8], len: usize) -> i32 {
    slice[..len].iter().map(|&b| (b >> 6) as i32).sum()
}

#[inline]
fn get_dc_sign_ctx(t_dim: &TxfmInfo, a: &[u8], l: &[u8]) -> u32 {
    let w = t_dim.w as usize;
    let h = t_dim.h as usize;
    let s = sum_dc_signs(a, w) + sum_dc_signs(l, h) - (w as i32) - (h as i32);
    u32::from(s != 0) + u32::from(s > 0)
}

/// The context of a base token from the already decoded `levels` to the right
/// and below, and the sum that selects the context of the high token.
#[inline(always)]
fn get_lo_ctx<const CLASS: TxClass>(
    levels: &[u8],
    at: usize,
    ctx_offsets: &[[u8; 5]; 5],
    x: u32,
    y: u32,
    stride: usize,
) -> (u32, u32) {
    let level = |dx: usize, dy: usize| levels[at + dx * stride + dy] as u32;
    let mut mag = level(0, 1) + level(1, 0);
    let (hi_mag, offset) = if CLASS == TX_CLASS_2D {
        mag += level(1, 1);
        let hi_mag = mag;
        mag += level(0, 2) + level(2, 0);
        let offset = ctx_offsets[umin(y, 4) as usize][umin(x, 4) as usize] as u32;
        (hi_mag, offset)
    } else {
        mag += level(0, 2);
        let hi_mag = mag;
        mag += level(0, 3) + level(0, 4);
        let offset = 26 + if y > 1 { 10 } else { y * 5 };
        (hi_mag, offset)
    };
    (offset + umin((mag + 64) >> 7, 4), hi_mag)
}

/// The context of a high token next to the first position, from the sum of
/// `get_lo_ctx`.
#[inline(always)]
fn hi_ctx(mag: u32) -> u32 {
    umin(((mag & 63) + 1) >> 1, 6)
}

/// Reads the tokens of a block with `eob` > 0. Leaves in `cf` a list of the
/// nonzero coefficients (`token << 11 | position of the next one`) and returns
/// the position of its first element (0: none) and the token of the DC
/// coefficient.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn read_tokens<C: Coef, const CLASS: TxClass>(
    msac: &mut SymbolReader<'_, '_>,
    cf: &mut [C; 1024],
    levels: &mut [u8; 1088],
    tx: RectTxfmSize,
    (slw, slh): (i32, i32),
    eob: i32,
    eob_cdf: &mut [[u16; 4]; 4],
    lo_cdf: &mut [[u16; 4]; 41],
    hi_cdf: &mut [[u16; 4]; 21],
) -> (u32, u32) {
    let nonsquare_tx = u32::from(tx >= RTX_4X8);
    let lo_ctx_offsets = &dav1d_lo_ctx_offsets[(nonsquare_tx + (tx & nonsquare_tx)) as usize];
    let scan: &[u16] = dav1d_scans[tx as usize];
    // The number of coefficients in the scan direction: the height, but the
    // width for TX_CLASS_V.
    let sl = if CLASS == TX_CLASS_V { slw } else { slh };
    let stride = if CLASS == TX_CLASS_2D { 4 << slh } else { 16 };
    let lines = if CLASS == TX_CLASS_2D {
        4 << slw
    } else {
        4 << sl
    };
    let shift = (sl + 2) as u32;
    let mask = ((4 << sl) - 1) as u32;
    levels[..stride * (lines + 2)].fill(0);

    // Position in `cf`, column and row, and index in `levels`.
    let position = |i: i32| {
        if CLASS == TX_CLASS_2D {
            let rc = scan[i as usize] as u32;
            (rc, rc >> shift, rc & mask, rc as usize)
        } else {
            let (x, y) = (i as u32 & mask, i as u32 >> shift);
            let rc = if CLASS == TX_CLASS_H {
                i as u32
            } else {
                (x << (slh + 2)) | y
            };
            (rc, x, y, x as usize * stride + y as usize)
        }
    };
    let hi_base = |x: u32, y: u32| {
        let first = if CLASS == TX_CLASS_2D {
            (x | y) > 1
        } else {
            y > 0
        };
        if first {
            14
        } else {
            7
        }
    };

    let tx2dszctx = slw + slh;
    let ctx = 1 + usize::from(eob > (2 << tx2dszctx)) + usize::from(eob > (4 << tx2dszctx));
    let mut tok = msac.symbol3(&mut eob_cdf[ctx]) + 1;
    let mut level_tok = tok * 0x41;
    let (mut rc, x, y, at) = position(eob);
    if tok == 3 {
        tok = msac.hi_tok(&mut hi_cdf[hi_base(x, y)]);
        level_tok = tok + (3 << 6);
    }
    cf[rc as usize] = C::new((tok << 11) as i32);
    levels[at] = level_tok as u8;

    for i in (1..eob).rev() {
        let (rc_i, x, y, at) = position(i);
        debug_assert!(x < 32 && y < 32);
        let (ctx, mag) = get_lo_ctx::<CLASS>(levels, at, lo_ctx_offsets, x, y, stride);
        let mut tok = msac.symbol4(&mut lo_cdf[ctx as usize]);
        if tok == 3 {
            tok = msac.hi_tok(&mut hi_cdf[hi_base(x, y) + hi_ctx(mag) as usize]);
            levels[at] = (tok + (3 << 6)) as u8;
            cf[rc_i as usize] = C::new((tok << 11 | rc) as i32);
            rc = rc_i;
        } else {
            // 0x17ff41: `level` in the low byte, and `tok << 11 | 0x3ff` for a
            // nonzero token after the shift by 9.
            let bits = tok * 0x17ff41;
            levels[at] = bits as u8;
            let coef = (bits >> 9) & rc.wrapping_sub(0x800);
            if coef != 0 {
                rc = rc_i;
            }
            cf[rc_i as usize] = C::new(coef as i32);
        }
    }

    let (ctx, mag) = if CLASS == TX_CLASS_2D {
        (
            0,
            levels[1] as u32 + levels[stride] as u32 + levels[stride + 1] as u32,
        )
    } else {
        get_lo_ctx::<CLASS>(levels, 0, lo_ctx_offsets, 0, 0, stride)
    };
    let mut dc_tok = msac.symbol4(&mut lo_cdf[ctx as usize]);
    if dc_tok == 3 {
        dc_tok = msac.hi_tok(&mut hi_cdf[hi_ctx(mag) as usize]);
    }
    (rc, dc_tok)
}

/// Reads signs and Golomb remainders of the list `read_tokens` left in `cf`
/// from `rc` on, and replaces its elements by the dequantized coefficients.
/// Returns the sum of the levels.
#[inline(always)]
fn read_signs<C: Coef, const QM: bool>(
    msac: &mut SymbolReader<'_, '_>,
    cf: &mut [C; 1024],
    mut rc: u32,
    dq: u32,
    qm: &[u8],
    dq_shift: u32,
    cf_max: u32,
) -> u32 {
    let mut cul_level = 0u32;
    while rc != 0 {
        let sign = msac.bool_equi();
        let rc_idx = rc as usize;
        let rc_tok = cf[rc_idx].get() as u32;
        let dq = if QM {
            (dq * qm[rc_idx] as u32 + 16) >> 5
        } else {
            dq
        };
        let mut tok = rc_tok >> 11;
        let value;
        if rc_tok >= 15 << 11 {
            tok = msac.golomb().wrapping_add(15) & 0xfffff;
            value = umin((dq.wrapping_mul(tok) & 0xffffff) >> dq_shift, cf_max + sign);
        } else {
            let product = dq * tok;
            debug_assert!(product <= 0xffffff);
            // Without a matrix the product of a token below 15 fits.
            value = if QM {
                umin(product >> dq_shift, cf_max + sign)
            } else {
                product >> dq_shift
            };
            debug_assert!(value <= cf_max + sign);
        }
        cul_level = cul_level.wrapping_add(tok);
        cf[rc_idx] = C::new(if sign != 0 {
            -(value as i32)
        } else {
            value as i32
        });
        rc = rc_tok & 0x3ff;
    }
    cul_level
}

/// `decode_coefs`: reads the coefficients of one transform block of `plane`
/// into `cf` and returns the position of the last one (-1: none).
#[allow(clippy::too_many_arguments)]
pub(crate) fn decode_coefs<C: Coef>(
    msac: &mut Msac<'_>,
    cdf: &mut CdfContext,
    a: &[u8],
    l: &[u8],
    levels: &mut [u8; 1088],
    cf: &mut [C; 1024],
    ctx: CoefBlockCtx,
    txtp: &mut TxfmType,
    res_ctx: &mut u8,
) -> i32 {
    let chroma = usize::from(ctx.plane != 0);
    let t_dim = &dav1d_txfm_dimensions[ctx.tx as usize];
    let tx_ctx = t_dim.ctx as usize;

    let sctx = get_skip_ctx(t_dim, ctx.bs, a, l, chroma != 0, ctx.layout) as usize;
    let all_skip =
        crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut cdf.coef.skip[tx_ctx][sctx]);
    if all_skip != 0 {
        *res_ctx = 0x40;
        *txtp = if ctx.lossless { WHT_WHT } else { DCT_DCT };
        return -1;
    }
    let intra = matches!(ctx.pred, CoefBlockPred::Intra { .. });
    if ctx.lossless {
        debug_assert!(t_dim.max == TX_4X4 as u8);
        *txtp = WHT_WHT;
    } else if (t_dim.max as i32) + i32::from(intra) >= TX_64X64 as i32 {
        *txtp = DCT_DCT;
    } else if chroma != 0 {
        *txtp = match ctx.pred {
            CoefBlockPred::Intra { uv_mode, .. } => {
                dav1d_txtp_from_uvmode[uv_mode as usize] as TxfmType
            }
            CoefBlockPred::Inter => get_uv_inter_txtp(t_dim, *txtp),
        };
    } else if ctx.qidx == 0 {
        *txtp = DCT_DCT;
    } else {
        let min = t_dim.min as usize;
        let m_cdf = &mut cdf.m;
        match ctx.pred {
            CoefBlockPred::Intra {
                y_mode, y_angle, ..
            } => {
                let y_mode_nofilt = if y_mode == FILTER_PRED as u8 {
                    dav1d_filter_mode_to_y_mode[y_angle as usize]
                } else {
                    y_mode
                } as usize;
                let idx = if ctx.reduced_txtp_set || min == TX_16X16 as usize {
                    crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                        msac,
                        &mut m_cdf.txtp_intra2[min][y_mode_nofilt],
                        4,
                    )
                } else {
                    5 + crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                        msac,
                        &mut m_cdf.txtp_intra1[min][y_mode_nofilt],
                        6,
                    )
                };
                *txtp = dav1d_tx_types_per_set[idx as usize] as TxfmType;
            }
            CoefBlockPred::Inter => {
                if ctx.reduced_txtp_set || t_dim.max == TX_32X32 as u8 {
                    let idx = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        msac,
                        &mut m_cdf.txtp_inter3[min],
                    );
                    *txtp = idx.wrapping_sub(1) & IDTX;
                } else {
                    let idx = if min == TX_16X16 as usize {
                        12 + crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                            msac,
                            &mut m_cdf.txtp_inter2,
                            11,
                        )
                    } else {
                        24 + crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                            msac,
                            &mut m_cdf.txtp_inter1[min],
                            15,
                        )
                    };
                    *txtp = dav1d_tx_types_per_set[idx as usize] as TxfmType;
                }
            }
        }
    }

    // The end-of-block position.
    let slw = (t_dim.lw as i32).min(TX_32X32 as i32);
    let slh = (t_dim.lh as i32).min(TX_32X32 as i32);
    let tx2dszctx = slw + slh;
    let tx_class = dav1d_tx_type_class[*txtp as usize] as TxClass;
    let is_1d = usize::from(tx_class != TX_CLASS_2D);
    let coef_cdf = &mut cdf.coef;
    let n_symbols = 4 + tx2dszctx as usize;
    let mut eob = if tx2dszctx < 4 {
        let eob_bin_cdf = match tx2dszctx {
            0 => &mut coef_cdf.eob_bin_16[chroma][is_1d],
            1 => &mut coef_cdf.eob_bin_32[chroma][is_1d],
            2 => &mut coef_cdf.eob_bin_64[chroma][is_1d],
            _ => &mut coef_cdf.eob_bin_128[chroma][is_1d],
        };
        crate::simd::msac::dav1d_msac_decode_symbol_adapt8(msac, eob_bin_cdf, n_symbols)
    } else {
        let eob_bin_cdf = match tx2dszctx {
            4 => &mut coef_cdf.eob_bin_256[chroma][is_1d],
            5 => &mut coef_cdf.eob_bin_512[chroma],
            _ => &mut coef_cdf.eob_bin_1024[chroma],
        };
        crate::simd::msac::dav1d_msac_decode_symbol_adapt16(msac, eob_bin_cdf, n_symbols)
    } as i32;

    // From here on every symbol goes through the state held in locals; it is
    // stored back at the end.
    let mut msac = SymbolReader::new(msac);
    if eob > 1 {
        let eob_bin = (eob - 2) as u32;
        let eob_hi_bit =
            msac.bool_adapt(&mut coef_cdf.eob_hi_bit[tx_ctx][chroma][eob_bin as usize]);
        eob = (((eob_hi_bit | 2) << eob_bin) | msac.bools(eob_bin)) as i32;
    }
    debug_assert!(eob >= 0);

    let eob_cdf = &mut coef_cdf.eob_base_tok[tx_ctx][chroma];
    let hi_cdf = &mut coef_cdf.br_tok[tx_ctx.min(3)][chroma];
    let (rc, mut dc_tok);
    if eob != 0 {
        let lo_cdf = &mut coef_cdf.base_tok[tx_ctx][chroma];
        let sl = (slw, slh);
        (rc, dc_tok) = match tx_class {
            TX_CLASS_2D => read_tokens::<C, TX_CLASS_2D>(
                &mut msac, cf, levels, ctx.tx, sl, eob, eob_cdf, lo_cdf, hi_cdf,
            ),
            TX_CLASS_H => read_tokens::<C, TX_CLASS_H>(
                &mut msac, cf, levels, ctx.tx, sl, eob, eob_cdf, lo_cdf, hi_cdf,
            ),
            _ => read_tokens::<C, TX_CLASS_V>(
                &mut msac, cf, levels, ctx.tx, sl, eob, eob_cdf, lo_cdf, hi_cdf,
            ),
        };
    } else {
        dc_tok = 1 + msac.symbol3(&mut eob_cdf[0]);
        if dc_tok == 3 {
            dc_tok = msac.hi_tok(&mut hi_cdf[0]);
        }
        rc = 0;
    }

    let qm_tbl = if *txtp < IDTX { ctx.qm } else { None };
    let dq_shift = (tx_ctx as u32).saturating_sub(2);
    let cf_max = !(!127u32 << C::bit_depth(ctx.bpc));
    let mut cul_level = 0u32;
    let mut dc_sign_level = 1u32 << 6;
    if dc_tok != 0 {
        let dc_sign_ctx = get_dc_sign_ctx(t_dim, a, l) as usize;
        let dc_sign = msac.bool_adapt(&mut coef_cdf.dc_sign[chroma][dc_sign_ctx]);
        dc_sign_level = dc_sign.wrapping_sub(1) & (2 << 6);
        let mut dc_dq = ctx.dq[0] as u32;
        if let Some(qm) = qm_tbl {
            dc_dq = (dc_dq * qm[0] as u32 + 16) >> 5;
        }
        if dc_tok == 15 {
            dc_tok = msac.golomb().wrapping_add(15) & 0xfffff;
            dc_dq = dc_dq.wrapping_mul(dc_tok) & 0xffffff;
        } else {
            dc_dq *= dc_tok;
            debug_assert!(dc_dq <= 0xffffff);
        }
        cul_level = dc_tok;
        dc_dq = umin(dc_dq >> dq_shift, cf_max + dc_sign);
        cf[0] = C::new(if dc_sign != 0 {
            -(dc_dq as i32)
        } else {
            dc_dq as i32
        });
    }
    let ac_dq = ctx.dq[1] as u32;
    cul_level = cul_level.wrapping_add(match qm_tbl {
        None => read_signs::<C, false>(&mut msac, cf, rc, ac_dq, &[], dq_shift, cf_max),
        Some(qm) => read_signs::<C, true>(&mut msac, cf, rc, ac_dq, qm, dq_shift, cf_max),
    });
    msac.finish();
    *res_ctx = (umin(cul_level, 63) | dc_sign_level) as u8;
    eob
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The context formulas against the branches of the original, for every sum
    /// that the five neighbors can have (a level is at most `15 + (3 << 6)`).
    #[test]
    fn contexts_match_the_original() {
        const MAX: u32 = 15 + (3 << 6);
        let offsets = &dav1d_lo_ctx_offsets[1];
        for sum in 0..=5 * MAX {
            // Spread the sum over the five neighbors of a position.
            let mut levels = [0u8; 16 * 4];
            let mut rest = sum;
            for at in [1, 16, 17, 2, 32] {
                let level = rest.min(MAX);
                levels[at] = level as u8;
                rest -= level;
            }
            for (x, y) in [(0, 0), (1, 0), (0, 3), (3, 5), (31, 31)] {
                let (ctx, mag) = get_lo_ctx::<TX_CLASS_2D>(&levels, 0, offsets, x, y, 16);
                let offset = offsets[y.min(4) as usize][x.min(4) as usize] as u32;
                assert_eq!(ctx, offset + if sum > 512 { 4 } else { (sum + 64) >> 7 });
                assert_eq!(mag, sum.min(3 * MAX));
                let low = mag & 63;
                assert_eq!(hi_ctx(mag), if low > 12 { 6 } else { (low + 1) >> 1 });
            }
        }
    }

    #[test]
    fn dc_sign_ctx_matches_direct_sum_for_all_tx_sizes() {
        let mut seed = 0x55aa_1234u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 24) % 3) << 6
        };
        for tx in 0..N_RECT_TX_SIZES as usize {
            let t_dim = &dav1d_txfm_dimensions[tx];
            for _ in 0..16 {
                let a: [u8; 16] = core::array::from_fn(|_| next() as u8);
                let l: [u8; 16] = core::array::from_fn(|_| next() as u8);
                let mut expected_sum = 0i32;
                for &v in &a[..t_dim.w as usize] {
                    expected_sum += (v >> 6) as i32 - 1;
                }
                for &v in &l[..t_dim.h as usize] {
                    expected_sum += (v >> 6) as i32 - 1;
                }
                let expected = if expected_sum == 0 {
                    0
                } else if expected_sum < 0 {
                    1
                } else {
                    2
                };
                assert_eq!(get_dc_sign_ctx(t_dim, &a, &l), expected, "tx={tx}");
            }
        }
    }
}
