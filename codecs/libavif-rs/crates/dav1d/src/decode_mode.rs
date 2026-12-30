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

//! Safe mode, reference, partition, motion-vector, warped-motion, quantization,
//! and context-derivation helpers ported from upstream `src/decode.c` and
//! `src/env.h`.

#![forbid(unsafe_code)]

use crate::common::dequant_tables::dav1d_dq_tbl;
use crate::common::tables::dav1d_block_dimensions;
use crate::common::warpmv::{dav1d_find_affine_int, dav1d_get_shear_params};
use crate::types::{
    mv, refmvs_candidate, BS_16x16, BS_16x32, BS_16x4, BS_16x8, BS_32x16, BS_32x32, BS_32x8,
    BS_4x16, BS_4x4, BS_4x8, BS_8x16, BS_8x32, BS_8x4, BS_8x8, BlockContext, BlockLevel,
    CdfMvComponent, CdfMvContext, Dav1dFrameHeader, Dav1dSequenceHeader, Dav1dWarpedMotionParams,
    EdgeFlags, MVJoint, Msac, RefMvsFrame, RefMvsTile, TxfmInfo, BL_128X128, COMP_INTER_AVG,
    COMP_INTER_NONE, COMP_INTER_SEG, DAV1D_N_SWITCHABLE_FILTERS, DAV1D_WM_TYPE_AFFINE,
    DAV1D_WM_TYPE_IDENTITY, DAV1D_WM_TYPE_ROT_ZOOM, DAV1D_WM_TYPE_TRANSLATION, DC_PRED,
    EDGE_I444_TOP_HAS_RIGHT, MV_JOINT_H, MV_JOINT_V, NEARESTMV, N_MV_JOINTS, PARTITION_H,
    PARTITION_H4, PARTITION_SPLIT, PARTITION_T_LEFT_SPLIT, PARTITION_T_RIGHT_SPLIT,
    PARTITION_T_TOP_SPLIT, PARTITION_V, PARTITION_V4, TX_64X64,
};

pub(crate) const CFL_ALLOWED_MASK: u32 = (1 << BS_32x32)
    | (1 << BS_32x16)
    | (1 << BS_32x8)
    | (1 << BS_16x32)
    | (1 << BS_16x16)
    | (1 << BS_16x8)
    | (1 << BS_16x4)
    | (1 << BS_8x32)
    | (1 << BS_8x16)
    | (1 << BS_8x8)
    | (1 << BS_8x4)
    | (1 << BS_4x16)
    | (1 << BS_4x8)
    | (1 << BS_4x4);

pub(crate) const WEDGE_ALLOWED_MASK: u32 = (1 << BS_32x32)
    | (1 << BS_32x16)
    | (1 << BS_32x8)
    | (1 << BS_16x32)
    | (1 << BS_16x16)
    | (1 << BS_16x8)
    | (1 << BS_8x32)
    | (1 << BS_8x16)
    | (1 << BS_8x8);

pub(crate) const INTERINTRA_ALLOWED_MASK: u32 = (1 << BS_32x32)
    | (1 << BS_32x16)
    | (1 << BS_16x32)
    | (1 << BS_16x16)
    | (1 << BS_16x8)
    | (1 << BS_8x16)
    | (1 << BS_8x8);

/// Per-cell neighbor summary read from a single column of the above
/// `BlockContext` or a single row of the left `BlockContext`.
///
/// Extracting scalar values at the caller keeps `BlockContext` borrows strictly
/// scoped to active columns and prevents whole-array aliasing across SB64 tiles.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NeighborRefs {
    pub intra: u8,
    pub comp_type: u8,
    pub ref_0: [i8; 2],
}

#[inline(always)]
pub(crate) fn imax(a: i32, b: i32) -> i32 {
    if a > b {
        a
    } else {
        b
    }
}

#[inline(always)]
pub(crate) fn imin(a: i32, b: i32) -> i32 {
    if a < b {
        a
    } else {
        b
    }
}

#[inline(always)]
pub(crate) fn iclip(v: i32, min: i32, max: i32) -> i32 {
    v.clamp(min, max)
}

#[inline(always)]
pub(crate) fn iclip_u8(v: i32) -> i32 {
    iclip(v, 0, 255)
}

#[inline(always)]
pub(crate) fn apply_sign(v: i32, s: i32) -> i32 {
    if s < 0 {
        v.wrapping_neg()
    } else {
        v
    }
}

#[inline(always)]
pub(crate) fn ulog2(v: u32) -> i32 {
    debug_assert!(v > 0);
    31 ^ (v.leading_zeros() as i32)
}

#[inline(always)]
pub(crate) fn get_intra_ctx(a_intra: u8, l_intra: u8, have_top: bool, have_left: bool) -> usize {
    if have_left {
        if have_top {
            let ctx = usize::from(l_intra) + usize::from(a_intra);
            ctx + usize::from(ctx == 2)
        } else {
            usize::from(l_intra) * 2
        }
    } else if have_top {
        usize::from(a_intra) * 2
    } else {
        0
    }
}

#[inline(always)]
pub(crate) fn get_tx_ctx(a_tx_intra: i8, l_tx_intra: i8, max_tx: &TxfmInfo) -> usize {
    usize::from(i32::from(l_tx_intra) >= i32::from(max_tx.lh))
        + usize::from(i32::from(a_tx_intra) >= i32::from(max_tx.lw))
}

#[inline(always)]
pub(crate) fn get_partition_ctx(a_part: u8, l_part: u8, bl: BlockLevel) -> usize {
    let shift = 4 - bl as usize;
    ((usize::from(a_part) >> shift) & 1) + (((usize::from(l_part) >> shift) & 1) << 1)
}

#[inline(always)]
pub(crate) fn gather_left_partition_prob(cdf: &[u16; 16], bl: BlockLevel) -> u32 {
    let mut out =
        (i32::from(cdf[(PARTITION_H - 1) as usize]) - i32::from(cdf[PARTITION_H as usize])) as u32;
    out = out.wrapping_add(
        (i32::from(cdf[(PARTITION_SPLIT - 1) as usize])
            - i32::from(cdf[PARTITION_T_LEFT_SPLIT as usize])) as u32,
    );
    if bl != BL_128X128 {
        out = out.wrapping_add(
            (i32::from(cdf[(PARTITION_H4 - 1) as usize]) - i32::from(cdf[PARTITION_H4 as usize]))
                as u32,
        );
    }
    out
}

#[inline(always)]
pub(crate) fn gather_top_partition_prob(cdf: &[u16; 16], bl: BlockLevel) -> u32 {
    let mut out = (i32::from(cdf[(PARTITION_V - 1) as usize])
        - i32::from(cdf[PARTITION_T_TOP_SPLIT as usize])) as u32;
    out = out.wrapping_add(u32::from(cdf[(PARTITION_T_LEFT_SPLIT - 1) as usize]));
    if bl != BL_128X128 {
        out = out.wrapping_add(
            (i32::from(cdf[(PARTITION_V4 - 1) as usize])
                - i32::from(cdf[PARTITION_T_RIGHT_SPLIT as usize])) as u32,
        );
    }
    out
}

#[inline(always)]
pub(crate) fn get_filter_ctx(
    a_ref: [i8; 2],
    a_filter_val: u8,
    l_ref: [i8; 2],
    l_filter_val: u8,
    comp: bool,
    ref_0: i8,
) -> usize {
    let n_switch = DAV1D_N_SWITCHABLE_FILTERS as usize;
    let a_filter = if a_ref[0] == ref_0 || a_ref[1] == ref_0 {
        usize::from(a_filter_val)
    } else {
        n_switch
    };
    let l_filter = if l_ref[0] == ref_0 || l_ref[1] == ref_0 {
        usize::from(l_filter_val)
    } else {
        n_switch
    };
    let base = usize::from(comp) * 4;
    if a_filter == l_filter {
        base + a_filter
    } else if a_filter == n_switch {
        base + l_filter
    } else if l_filter == n_switch {
        base + a_filter
    } else {
        base + n_switch
    }
}

#[inline(always)]
pub(crate) fn get_comp_ctx(
    a: NeighborRefs,
    l: NeighborRefs,
    have_top: bool,
    have_left: bool,
) -> usize {
    if have_top {
        if have_left {
            if a.comp_type != 0 {
                if l.comp_type != 0 {
                    4
                } else {
                    // Unsigned comparison matches upstream `(unsigned)l->ref[0] >= 4`
                    // so intra (`-1`) counts as >= 4 and maps to context 3.
                    2 + usize::from((i32::from(l.ref_0[0]) as u32) >= 4)
                }
            } else if l.comp_type != 0 {
                2 + usize::from((i32::from(a.ref_0[0]) as u32) >= 4)
            } else {
                usize::from(l.ref_0[0] >= 4) ^ usize::from(a.ref_0[0] >= 4)
            }
        } else if a.comp_type != 0 {
            3
        } else {
            usize::from(a.ref_0[0] >= 4)
        }
    } else if have_left {
        if l.comp_type != 0 {
            3
        } else {
            usize::from(l.ref_0[0] >= 4)
        }
    } else {
        1
    }
}

#[inline(always)]
pub(crate) fn get_comp_dir_ctx(
    a: NeighborRefs,
    l: NeighborRefs,
    have_top: bool,
    have_left: bool,
) -> usize {
    if have_top && have_left {
        if a.intra != 0 && l.intra != 0 {
            return 2;
        }
        if a.intra != 0 || l.intra != 0 {
            let edge = if a.intra != 0 { l } else { a };
            if u32::from(edge.comp_type) == COMP_INTER_NONE {
                return 2;
            }
            return 1 + 2 * usize::from((edge.ref_0[0] < 4) == (edge.ref_0[1] < 4));
        }
        let a_comp = u32::from(a.comp_type) != COMP_INTER_NONE;
        let l_comp = u32::from(l.comp_type) != COMP_INTER_NONE;
        let a_ref0 = a.ref_0[0];
        let l_ref0 = l.ref_0[0];
        if !a_comp && !l_comp {
            1 + 2 * usize::from((a_ref0 >= 4) == (l_ref0 >= 4))
        } else if !a_comp || !l_comp {
            let edge = if a_comp { a } else { l };
            if (edge.ref_0[0] < 4) != (edge.ref_0[1] < 4) {
                return 1;
            }
            3 + usize::from((a_ref0 >= 4) == (l_ref0 >= 4))
        } else {
            let a_uni = (a.ref_0[0] < 4) == (a.ref_0[1] < 4);
            let l_uni = (l.ref_0[0] < 4) == (l.ref_0[1] < 4);
            if !a_uni && !l_uni {
                return 0;
            }
            if !a_uni || !l_uni {
                return 2;
            }
            3 + usize::from((a_ref0 == 4) == (l_ref0 == 4))
        }
    } else if have_top || have_left {
        let edge = if have_left { l } else { a };
        if edge.intra != 0 || u32::from(edge.comp_type) == COMP_INTER_NONE {
            return 2;
        }
        4 * usize::from((edge.ref_0[0] < 4) == (edge.ref_0[1] < 4))
    } else {
        2
    }
}

#[inline(always)]
pub(crate) fn get_poc_diff(order_hint_n_bits: i32, poc0: i32, poc1: i32) -> i32 {
    if order_hint_n_bits == 0 {
        return 0;
    }
    let mask = 1i32 << (order_hint_n_bits - 1);
    let diff = poc0 - poc1;
    (diff & (mask - 1)) - (diff & mask)
}

#[inline(always)]
pub(crate) fn get_jnt_comp_ctx(
    order_hint_n_bits: i32,
    poc: i32,
    ref0poc: i32,
    ref1poc: i32,
    a: NeighborRefs,
    l: NeighborRefs,
) -> usize {
    let d0 = get_poc_diff(order_hint_n_bits, ref0poc, poc).abs();
    let d1 = get_poc_diff(order_hint_n_bits, poc, ref1poc).abs();
    let offset = usize::from(d0 == d1);
    let a_ctx = usize::from(u32::from(a.comp_type) >= COMP_INTER_AVG || a.ref_0[0] == 6);
    let l_ctx = usize::from(u32::from(l.comp_type) >= COMP_INTER_AVG || l.ref_0[0] == 6);
    3 * offset + a_ctx + l_ctx
}

#[inline(always)]
pub(crate) fn get_mask_comp_ctx(a: NeighborRefs, l: NeighborRefs) -> usize {
    let a_ctx = if u32::from(a.comp_type) >= COMP_INTER_SEG {
        1
    } else if a.ref_0[0] == 6 {
        3
    } else {
        0
    };
    let l_ctx = if u32::from(l.comp_type) >= COMP_INTER_SEG {
        1
    } else if l.ref_0[0] == 6 {
        3
    } else {
        0
    };
    (a_ctx + l_ctx).min(5)
}

#[inline(always)]
fn cmp_cnt_ctx(c0: i32, c1: i32) -> usize {
    if c0 == c1 {
        1
    } else if c0 < c1 {
        0
    } else {
        2
    }
}

#[inline(always)]
pub(crate) fn av1_get_ref_ctx(
    a: NeighborRefs,
    l: NeighborRefs,
    have_top: bool,
    have_left: bool,
) -> usize {
    let mut cnt = [0i32; 2];
    if have_top && a.intra == 0 {
        cnt[usize::from(a.ref_0[0] >= 4)] += 1;
        if a.comp_type != 0 {
            cnt[usize::from(a.ref_0[1] >= 4)] += 1;
        }
    }
    if have_left && l.intra == 0 {
        cnt[usize::from(l.ref_0[0] >= 4)] += 1;
        if l.comp_type != 0 {
            cnt[usize::from(l.ref_0[1] >= 4)] += 1;
        }
    }
    cmp_cnt_ctx(cnt[0], cnt[1])
}

#[inline(always)]
pub(crate) fn av1_get_fwd_ref_ctx(
    a: NeighborRefs,
    l: NeighborRefs,
    have_top: bool,
    have_left: bool,
) -> usize {
    let mut cnt = [0i32; 4];
    if have_top && a.intra == 0 {
        if a.ref_0[0] < 4 {
            cnt[a.ref_0[0] as usize] += 1;
        }
        if a.comp_type != 0 && a.ref_0[1] < 4 {
            cnt[a.ref_0[1] as usize] += 1;
        }
    }
    if have_left && l.intra == 0 {
        if l.ref_0[0] < 4 {
            cnt[l.ref_0[0] as usize] += 1;
        }
        if l.comp_type != 0 && l.ref_0[1] < 4 {
            cnt[l.ref_0[1] as usize] += 1;
        }
    }
    cmp_cnt_ctx(cnt[0] + cnt[1], cnt[2] + cnt[3])
}

#[inline(always)]
pub(crate) fn av1_get_fwd_ref_1_ctx(
    a: NeighborRefs,
    l: NeighborRefs,
    have_top: bool,
    have_left: bool,
) -> usize {
    let mut cnt = [0i32; 2];
    if have_top && a.intra == 0 {
        if a.ref_0[0] < 2 {
            cnt[a.ref_0[0] as usize] += 1;
        }
        if a.comp_type != 0 && a.ref_0[1] < 2 {
            cnt[a.ref_0[1] as usize] += 1;
        }
    }
    if have_left && l.intra == 0 {
        if l.ref_0[0] < 2 {
            cnt[l.ref_0[0] as usize] += 1;
        }
        if l.comp_type != 0 && l.ref_0[1] < 2 {
            cnt[l.ref_0[1] as usize] += 1;
        }
    }
    cmp_cnt_ctx(cnt[0], cnt[1])
}

#[inline(always)]
pub(crate) fn av1_get_fwd_ref_2_ctx(
    a: NeighborRefs,
    l: NeighborRefs,
    have_top: bool,
    have_left: bool,
) -> usize {
    let mut cnt = [0i32; 2];
    if have_top && a.intra == 0 {
        if ((i32::from(a.ref_0[0]) as u32) ^ 2) < 2 {
            cnt[(a.ref_0[0] - 2) as usize] += 1;
        }
        if a.comp_type != 0 && ((i32::from(a.ref_0[1]) as u32) ^ 2) < 2 {
            cnt[(a.ref_0[1] - 2) as usize] += 1;
        }
    }
    if have_left && l.intra == 0 {
        if ((i32::from(l.ref_0[0]) as u32) ^ 2) < 2 {
            cnt[(l.ref_0[0] - 2) as usize] += 1;
        }
        if l.comp_type != 0 && ((i32::from(l.ref_0[1]) as u32) ^ 2) < 2 {
            cnt[(l.ref_0[1] - 2) as usize] += 1;
        }
    }
    cmp_cnt_ctx(cnt[0], cnt[1])
}

#[inline(always)]
pub(crate) fn av1_get_bwd_ref_ctx(
    a: NeighborRefs,
    l: NeighborRefs,
    have_top: bool,
    have_left: bool,
) -> usize {
    let mut cnt = [0i32; 3];
    if have_top && a.intra == 0 {
        if a.ref_0[0] >= 4 {
            cnt[(a.ref_0[0] - 4) as usize] += 1;
        }
        if a.comp_type != 0 && a.ref_0[1] >= 4 {
            cnt[(a.ref_0[1] - 4) as usize] += 1;
        }
    }
    if have_left && l.intra == 0 {
        if l.ref_0[0] >= 4 {
            cnt[(l.ref_0[0] - 4) as usize] += 1;
        }
        if l.comp_type != 0 && l.ref_0[1] >= 4 {
            cnt[(l.ref_0[1] - 4) as usize] += 1;
        }
    }
    cmp_cnt_ctx(cnt[0] + cnt[1], cnt[2])
}

#[inline(always)]
pub(crate) fn av1_get_bwd_ref_1_ctx(
    a: NeighborRefs,
    l: NeighborRefs,
    have_top: bool,
    have_left: bool,
) -> usize {
    let mut cnt = [0i32; 3];
    if have_top && a.intra == 0 {
        if a.ref_0[0] >= 4 {
            cnt[(a.ref_0[0] - 4) as usize] += 1;
        }
        if a.comp_type != 0 && a.ref_0[1] >= 4 {
            cnt[(a.ref_0[1] - 4) as usize] += 1;
        }
    }
    if have_left && l.intra == 0 {
        if l.ref_0[0] >= 4 {
            cnt[(l.ref_0[0] - 4) as usize] += 1;
        }
        if l.comp_type != 0 && l.ref_0[1] >= 4 {
            cnt[(l.ref_0[1] - 4) as usize] += 1;
        }
    }
    cmp_cnt_ctx(cnt[0], cnt[1])
}

#[inline(always)]
pub(crate) fn av1_get_uni_p1_ctx(
    a: NeighborRefs,
    l: NeighborRefs,
    have_top: bool,
    have_left: bool,
) -> usize {
    let mut cnt = [0i32; 3];
    if have_top && a.intra == 0 {
        if (i32::from(a.ref_0[0]) as u32).wrapping_sub(1) < 3 {
            cnt[(a.ref_0[0] - 1) as usize] += 1;
        }
        if a.comp_type != 0 && (i32::from(a.ref_0[1]) as u32).wrapping_sub(1) < 3 {
            cnt[(a.ref_0[1] - 1) as usize] += 1;
        }
    }
    if have_left && l.intra == 0 {
        if (i32::from(l.ref_0[0]) as u32).wrapping_sub(1) < 3 {
            cnt[(l.ref_0[0] - 1) as usize] += 1;
        }
        if l.comp_type != 0 && (i32::from(l.ref_0[1]) as u32).wrapping_sub(1) < 3 {
            cnt[(l.ref_0[1] - 1) as usize] += 1;
        }
    }
    cmp_cnt_ctx(cnt[0], cnt[1] + cnt[2])
}

#[inline(always)]
pub(crate) fn get_drl_context(ref_mv_stack: &[refmvs_candidate; 8], ref_idx: usize) -> usize {
    if ref_mv_stack[ref_idx].weight >= 640 {
        usize::from(ref_mv_stack[ref_idx + 1].weight < 640)
    } else if ref_mv_stack[ref_idx + 1].weight < 640 {
        2
    } else {
        0
    }
}

#[inline(always)]
pub(crate) fn fix_int_mv_precision(mv_val: &mut mv) {
    let x = i32::from(mv_val.x());
    let y = i32::from(mv_val.y());
    let nx = ((x - (x >> 15) + 3) as u32 & !7u32) as i16;
    let ny = ((y - (y >> 15) + 3) as u32 & !7u32) as i16;
    *mv_val = mv::yx(ny, nx);
}

#[inline(always)]
pub(crate) fn fix_mv_precision(hdr: &Dav1dFrameHeader, mv_val: &mut mv) {
    if hdr.force_integer_mv != 0 {
        fix_int_mv_precision(mv_val);
    } else if hdr.hp == 0 {
        let x = i32::from(mv_val.x());
        let y = i32::from(mv_val.y());
        let nx = ((x - (x >> 15)) as u32 & !1u32) as i16;
        let ny = ((y - (y >> 15)) as u32 & !1u32) as i16;
        *mv_val = mv::yx(ny, nx);
    }
}

#[inline(always)]
pub(crate) fn get_gmv_2d(
    gmv: &Dav1dWarpedMotionParams,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
    hdr: &Dav1dFrameHeader,
) -> mv {
    match gmv.type_0 {
        DAV1D_WM_TYPE_ROT_ZOOM => {
            debug_assert_eq!(gmv.matrix[5], gmv.matrix[2]);
            debug_assert_eq!(gmv.matrix[4], -gmv.matrix[3]);
        }
        DAV1D_WM_TYPE_TRANSLATION => {
            let mut res = mv::yx((gmv.matrix[0] >> 13) as i16, (gmv.matrix[1] >> 13) as i16);
            if hdr.force_integer_mv != 0 {
                fix_int_mv_precision(&mut res);
            }
            return res;
        }
        DAV1D_WM_TYPE_IDENTITY => return mv::ZERO,
        _ => {}
    }
    let x = bx4 * 4 + bw4 * 2 - 1;
    let y = by4 * 4 + bh4 * 2 - 1;
    let xc = (gmv.matrix[2] - (1 << 16)) * x + gmv.matrix[3] * y + gmv.matrix[0];
    let yc = (gmv.matrix[5] - (1 << 16)) * y + gmv.matrix[4] * x + gmv.matrix[1];
    let shift = 16 - (3 - i32::from(hdr.hp == 0));
    let round = (1 << shift) >> 1;
    let hp_shift = i32::from(hdr.hp == 0);
    let mut res = mv::yx(
        apply_sign(((yc.abs() + round) >> shift) << hp_shift, yc) as i16,
        apply_sign(((xc.abs() + round) >> shift) << hp_shift, xc) as i16,
    );
    if hdr.force_integer_mv != 0 {
        fix_int_mv_precision(&mut res);
    }
    res
}

#[inline(always)]
pub(crate) fn decode_bools(s: &mut Msac<'_>, mut n: u32) -> u32 {
    let mut v = 0u32;
    while n != 0 {
        n -= 1;
        v = (v << 1) | crate::simd::msac::dav1d_msac_decode_bool_equi(s);
    }
    v
}

#[inline(always)]
pub(crate) fn decode_uniform(s: &mut Msac<'_>, n: u32) -> i32 {
    debug_assert!(n > 0);
    let l = ulog2(n) + 1;
    debug_assert!(l > 1);
    let m = (1u32 << l).wrapping_sub(n);
    let v = decode_bools(s, (l - 1) as u32);
    (if v < m {
        v
    } else {
        (v << 1)
            .wrapping_sub(m)
            .wrapping_add(crate::simd::msac::dav1d_msac_decode_bool_equi(s))
    }) as i32
}

pub(crate) fn init_quant_tables(
    seq_hdr: &Dav1dSequenceHeader,
    frame_hdr: &Dav1dFrameHeader,
    qidx: i32,
    dq: &mut [[[u16; 2]; 3]; 8],
) {
    let hbd = seq_hdr.hbd as usize;
    let count = if frame_hdr.segmentation.enabled != 0 {
        8
    } else {
        1
    };
    for i in 0..count {
        let yac = if frame_hdr.segmentation.enabled != 0 {
            iclip_u8(qidx + i32::from(frame_hdr.segmentation.seg_data.d[i].delta_q)) as usize
        } else {
            qidx as usize
        };
        let ydc = iclip_u8(yac as i32 + i32::from(frame_hdr.quant.ydc_delta)) as usize;
        let uac = iclip_u8(yac as i32 + i32::from(frame_hdr.quant.uac_delta)) as usize;
        let udc = iclip_u8(yac as i32 + i32::from(frame_hdr.quant.udc_delta)) as usize;
        let vac = iclip_u8(yac as i32 + i32::from(frame_hdr.quant.vac_delta)) as usize;
        let vdc = iclip_u8(yac as i32 + i32::from(frame_hdr.quant.vdc_delta)) as usize;
        dq[i][0][0] = dav1d_dq_tbl[hbd][ydc][0];
        dq[i][0][1] = dav1d_dq_tbl[hbd][yac][1];
        dq[i][1][0] = dav1d_dq_tbl[hbd][udc][0];
        dq[i][1][1] = dav1d_dq_tbl[hbd][uac][1];
        dq[i][2][0] = dav1d_dq_tbl[hbd][vdc][0];
        dq[i][2][1] = dav1d_dq_tbl[hbd][vac][1];
    }
}

fn read_mv_component_diff(msac: &mut Msac<'_>, mv_comp: &mut CdfMvComponent, mv_prec: i32) -> i32 {
    let sign = crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut mv_comp.sign);
    let cl =
        crate::simd::msac::dav1d_msac_decode_symbol_adapt16(msac, &mut mv_comp.classes, 10) as i32;
    let mut up: i32;
    let mut fp = 3i32;
    let mut hp = 1i32;
    if cl == 0 {
        up = crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut mv_comp.class0) as i32;
        if mv_prec >= 0 {
            fp = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                msac,
                &mut mv_comp.class0_fp[up as usize],
                3,
            ) as i32;
            if mv_prec > 0 {
                hp = crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut mv_comp.class0_hp)
                    as i32;
            }
        }
    } else {
        up = 1 << cl;
        for n in 0..cl as usize {
            up |= (crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut mv_comp.classN[n])
                << n) as i32;
        }
        if mv_prec >= 0 {
            fp = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(msac, &mut mv_comp.classN_fp, 3)
                as i32;
            if mv_prec > 0 {
                hp = crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, &mut mv_comp.classN_hp)
                    as i32;
            }
        }
    }
    let diff = ((up << 3) | (fp << 1) | hp) + 1;
    if sign != 0 {
        -diff
    } else {
        diff
    }
}

pub(crate) fn read_mv_residual(
    msac: &mut Msac<'_>,
    mv_cdf: &mut CdfMvContext,
    ref_mv: &mut mv,
    mv_prec: i32,
) {
    let mv_joint: MVJoint = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
        msac,
        &mut mv_cdf.joint,
        (N_MV_JOINTS - 1) as usize,
    );
    let mut y = i32::from(ref_mv.y());
    let mut x = i32::from(ref_mv.x());
    if (mv_joint & MV_JOINT_V) != 0 {
        y += read_mv_component_diff(msac, &mut mv_cdf.comp[0], mv_prec);
    }
    if (mv_joint & MV_JOINT_H) != 0 {
        x += read_mv_component_diff(msac, &mut mv_cdf.comp[1], mv_prec);
    }
    *ref_mv = mv::yx(y as i16, x as i16);
}

#[inline(always)]
pub(crate) fn neg_deinterleave(diff: i32, ref_0: i32, max: i32) -> i32 {
    if ref_0 == 0 {
        return diff;
    }
    if ref_0 >= max - 1 {
        return max - diff - 1;
    }
    if 2 * ref_0 < max {
        if diff <= 2 * ref_0 {
            return if (diff & 1) != 0 {
                ref_0 + ((diff + 1) >> 1)
            } else {
                ref_0 - (diff >> 1)
            };
        }
        diff
    } else {
        if diff <= 2 * (max - ref_0 - 1) {
            return if (diff & 1) != 0 {
                ref_0 + ((diff + 1) >> 1)
            } else {
                ref_0 - (diff >> 1)
            };
        }
        max - (diff + 1)
    }
}

#[inline(always)]
pub(crate) fn findoddzero(buf: &[u8], len: usize) -> bool {
    for n in 0..len {
        if buf[n * 2] == 0 {
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn find_matching_ref(
    rf: &RefMvsFrame,
    rt: &RefMvsTile,
    bx: i32,
    by: i32,
    col_end: i32,
    intra_edge_flags: EdgeFlags,
    bw4: i32,
    bh4: i32,
    w4: i32,
    h4: i32,
    have_left: bool,
    have_top: bool,
    ref_0: i8,
) -> [u64; 2] {
    let row_base = ((by & 31) + 5) as usize;
    let target_ref = i32::from(ref_0) + 1;
    let mut masks = [0u64; 2];
    let mut count = 0i32;
    let mut have_topleft = have_top && have_left;
    let mut have_topright = imax(bw4, bh4) < 32
        && have_top
        && bx + bw4 < col_end
        && (intra_edge_flags & EDGE_I444_TOP_HAS_RIGHT) != 0;

    if have_top {
        let mut r2 = rf.load_block(rt, row_base - 1, bx as usize);
        if i32::from(r2.ref_0.ref_0[0]) == target_ref && r2.ref_0.ref_0[1] == -1 {
            masks[0] |= 1;
            count = 1;
        }
        let mut aw4 = i32::from(dav1d_block_dimensions[r2.bs as usize][0]);
        if aw4 >= bw4 {
            let off = bx & (aw4 - 1);
            if off != 0 {
                have_topleft = false;
            }
            if aw4 - off > bw4 {
                have_topright = false;
            }
        } else {
            let mut mask = 1u32 << aw4;
            let mut x = aw4;
            while x < w4 {
                r2 = rf.load_block(rt, row_base - 1, (bx + x) as usize);
                if i32::from(r2.ref_0.ref_0[0]) == target_ref && r2.ref_0.ref_0[1] == -1 {
                    masks[0] |= u64::from(mask);
                    count += 1;
                    if count >= 8 {
                        return masks;
                    }
                }
                aw4 = i32::from(dav1d_block_dimensions[r2.bs as usize][0]);
                mask <<= aw4;
                x += aw4;
            }
        }
    }

    if have_left {
        let left_x = (bx - 1) as usize;
        let mut r2 = rf.load_block(rt, row_base, left_x);
        if i32::from(r2.ref_0.ref_0[0]) == target_ref && r2.ref_0.ref_0[1] == -1 {
            masks[1] |= 1;
            count += 1;
            if count >= 8 {
                return masks;
            }
        }
        let mut lh4 = i32::from(dav1d_block_dimensions[r2.bs as usize][1]);
        if lh4 >= bh4 {
            if (by & (lh4 - 1)) != 0 {
                have_topleft = false;
            }
        } else {
            let mut mask = 1u32 << lh4;
            let mut y = lh4;
            while y < h4 {
                r2 = rf.load_block(rt, row_base + y as usize, left_x);
                if i32::from(r2.ref_0.ref_0[0]) == target_ref && r2.ref_0.ref_0[1] == -1 {
                    masks[1] |= u64::from(mask);
                    count += 1;
                    if count >= 8 {
                        return masks;
                    }
                }
                lh4 = i32::from(dav1d_block_dimensions[r2.bs as usize][1]);
                mask <<= lh4;
                y += lh4;
            }
        }
    }

    if have_topleft {
        let tl = rf.load_block(rt, row_base - 1, (bx - 1) as usize);
        if i32::from(tl.ref_0.ref_0[0]) == target_ref && tl.ref_0.ref_0[1] == -1 {
            masks[1] |= 1u64 << 32;
            count += 1;
            if count >= 8 {
                return masks;
            }
        }
    }

    if have_topright {
        let tr = rf.load_block(rt, row_base - 1, (bx + bw4) as usize);
        if i32::from(tr.ref_0.ref_0[0]) == target_ref && tr.ref_0.ref_0[1] == -1 {
            masks[0] |= 1u64 << 32;
        }
    }

    masks
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn push_warp_sample(
    pts: &mut [[[i32; 2]; 2]; 8],
    np: &mut usize,
    dx: i32,
    dy: i32,
    sx: i32,
    sy: i32,
    blk_bs: u8,
    blk_mv: mv,
) {
    let dim = dav1d_block_dimensions[blk_bs as usize];
    let p0x = 16 * (2 * dx + sx * i32::from(dim[0])) - 8;
    let p0y = 16 * (2 * dy + sy * i32::from(dim[1])) - 8;
    pts[*np][0][0] = p0x;
    pts[*np][0][1] = p0y;
    pts[*np][1][0] = p0x + i32::from(blk_mv.x());
    pts[*np][1][1] = p0y + i32::from(blk_mv.y());
    *np += 1;
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn derive_warpmv(
    rf: &RefMvsFrame,
    rt: &RefMvsTile,
    bx: i32,
    by: i32,
    bw4: i32,
    bh4: i32,
    masks: [u64; 2],
    mv_val: mv,
    wmp: &mut Dav1dWarpedMotionParams,
) {
    let mut pts = [[[0i32; 2]; 2]; 8];
    let mut np = 0usize;
    let row_base = ((by & 31) + 5) as usize;

    if (masks[0] as u32) == 1 && (masks[1] >> 32) == 0 {
        let blk = rf.load_block(rt, row_base - 1, bx as usize);
        let off = bx & (i32::from(dav1d_block_dimensions[blk.bs as usize][0]) - 1);
        push_warp_sample(&mut pts, &mut np, -off, 0, 1, -1, blk.bs, blk.mv.mv[0]);
    } else {
        let mut off = 0u32;
        let mut xmask = masks[0] as u32;
        while np < 8 && xmask != 0 {
            let tz = xmask.trailing_zeros();
            off = off.wrapping_add(tz);
            xmask >>= tz;
            let blk = rf.load_block(rt, row_base - 1, (bx as u32).wrapping_add(off) as usize);
            push_warp_sample(
                &mut pts,
                &mut np,
                off as i32,
                0,
                1,
                -1,
                blk.bs,
                blk.mv.mv[0],
            );
            xmask &= !1u32;
        }
    }

    if np < 8 && masks[1] == 1 {
        let left_x = (bx - 1) as usize;
        let blk0 = rf.load_block(rt, row_base, left_x);
        let off = by & (i32::from(dav1d_block_dimensions[blk0.bs as usize][1]) - 1);
        let blk = rf.load_block(rt, row_base - off as usize, left_x);
        push_warp_sample(&mut pts, &mut np, 0, -off, -1, 1, blk.bs, blk.mv.mv[0]);
    } else {
        let mut off = 0u32;
        let mut ymask = masks[1] as u32;
        while np < 8 && ymask != 0 {
            let tz = ymask.trailing_zeros();
            off = off.wrapping_add(tz);
            ymask >>= tz;
            let blk = rf.load_block(rt, row_base + off as usize, (bx - 1) as usize);
            push_warp_sample(
                &mut pts,
                &mut np,
                0,
                off as i32,
                -1,
                1,
                blk.bs,
                blk.mv.mv[0],
            );
            ymask &= !1u32;
        }
    }

    if np < 8 && (masks[1] >> 32) != 0 {
        let blk = rf.load_block(rt, row_base - 1, (bx - 1) as usize);
        push_warp_sample(&mut pts, &mut np, 0, 0, -1, -1, blk.bs, blk.mv.mv[0]);
    }
    if np < 8 && (masks[0] >> 32) != 0 {
        let blk = rf.load_block(rt, row_base - 1, (bx + bw4) as usize);
        push_warp_sample(&mut pts, &mut np, bw4, 0, 1, -1, blk.bs, blk.mv.mv[0]);
    }

    debug_assert!(np > 0 && np <= 8);

    let mut mvd = [0i32; 8];
    let mut ret = 0usize;
    let thresh = 4 * iclip(imax(bw4, bh4), 4, 28);
    for i in 0..np {
        mvd[i] = (pts[i][1][0] - pts[i][0][0] - i32::from(mv_val.x())).abs()
            + (pts[i][1][1] - pts[i][0][1] - i32::from(mv_val.y())).abs();
        if mvd[i] > thresh {
            mvd[i] = -1;
        } else {
            ret += 1;
        }
    }

    if ret == 0 {
        ret = 1;
    } else {
        let mut i = 0usize;
        let mut j = np - 1;
        for _ in 0..(np - ret) {
            while mvd[i] != -1 {
                i += 1;
            }
            while mvd[j] == -1 {
                j -= 1;
            }
            debug_assert_ne!(i, j);
            if i > j {
                break;
            }
            mvd[i] = mvd[j];
            pts[i] = pts[j];
            i += 1;
            j -= 1;
        }
    }

    if dav1d_find_affine_int(&pts[..ret], bw4, bh4, mv_val.to_yx(), wmp, bx, by) == 0
        && dav1d_get_shear_params(wmp) == 0
    {
        wmp.type_0 = DAV1D_WM_TYPE_AFFINE;
    } else {
        wmp.type_0 = DAV1D_WM_TYPE_IDENTITY;
    }
}

pub(crate) fn reset_context(ctx: &mut BlockContext, keyframe: bool) {
    ctx.intra.fill(u8::from(keyframe));
    ctx.uvmode.fill(DC_PRED as u8);
    if keyframe {
        ctx.mode.fill(DC_PRED as u8);
    }
    ctx.partition.fill(0);
    ctx.skip.fill(0);
    ctx.skip_mode.fill(0);
    ctx.tx_lpf_y.fill(2);
    ctx.tx_lpf_uv.fill(1);
    ctx.tx_intra.fill(-1);
    ctx.tx.fill(TX_64X64 as i8);
    if !keyframe {
        ctx.ref_0[0].fill(-1);
        ctx.ref_0[1].fill(-1);
        ctx.comp_type.fill(0);
        ctx.mode.fill(NEARESTMV as u8);
    }
    ctx.lcoef.fill(0x40);
    ctx.ccoef[0].fill(0x40);
    ctx.ccoef[1].fill(0x40);
    ctx.filter[0].fill(DAV1D_N_SWITCHABLE_FILTERS as u8);
    ctx.filter[1].fill(DAV1D_N_SWITCHABLE_FILTERS as u8);
    ctx.seg_pred.fill(0);
    ctx.pal_sz.fill(0);
}

#[inline(always)]
pub(crate) fn get_upscale_x0(in_w: i32, out_w: i32, step: i32) -> i32 {
    let err = out_w * step - (in_w << 14);
    let x0 = (-((out_w - in_w) << 13) + (out_w >> 1)) / out_w + 128 - err / 2;
    x0 & 0x3fff
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::cdf::{
        dav1d_cdf_thread_alloc, dav1d_cdf_thread_copy, dav1d_cdf_thread_init_static, CdfPool,
        CdfThreadContext,
    };
    use crate::types::{
        Dav1dFrameHeader, Dav1dSequenceHeader, MsacContext, BL_16X16, BL_64X64,
        COMP_INTER_WEIGHTED_AVG,
    };

    #[test]
    fn intra_and_partition_contexts_match_spec() {
        assert_eq!(get_intra_ctx(0, 0, false, false), 0);
        assert_eq!(get_intra_ctx(1, 0, true, false), 2);
        assert_eq!(get_intra_ctx(0, 1, false, true), 2);
        assert_eq!(get_intra_ctx(1, 0, true, true), 1);
        assert_eq!(get_intra_ctx(1, 1, true, true), 3);

        assert_eq!(get_partition_ctx(0b10000, 0b00000, BL_128X128), 1);
        assert_eq!(get_partition_ctx(0b00000, 0b10000, BL_128X128), 2);
        assert_eq!(get_partition_ctx(0b00010, 0b00010, BL_16X16), 3);
    }

    #[test]
    fn comp_ctx_treats_negative_ref_as_unsigned_when_other_is_comp() {
        let comp = NeighborRefs {
            intra: 0,
            comp_type: COMP_INTER_AVG as u8,
            ref_0: [0, 4],
        };
        let intra = NeighborRefs {
            intra: 1,
            comp_type: COMP_INTER_NONE as u8,
            ref_0: [-1, -1],
        };
        let fwd = NeighborRefs {
            intra: 0,
            comp_type: COMP_INTER_NONE as u8,
            ref_0: [1, -1],
        };
        assert_eq!(get_comp_ctx(comp, comp, true, true), 4);
        assert_eq!(get_comp_ctx(comp, intra, true, true), 3);
        assert_eq!(get_comp_ctx(intra, comp, true, true), 3);
        assert_eq!(get_comp_ctx(comp, fwd, true, true), 2);
        assert_eq!(get_comp_ctx(fwd, fwd, true, true), 0);
        assert_eq!(get_comp_ctx(fwd, fwd, false, false), 1);
    }

    #[test]
    fn mv_precision_and_gmv_2d_handle_all_modes() {
        let mut hdr = Dav1dFrameHeader::default();
        hdr.force_integer_mv = 1;
        let mut m = mv::yx(-5, 5);
        fix_mv_precision(&hdr, &mut m);
        assert_eq!(m, mv::yx(-8, 8));

        hdr.force_integer_mv = 0;
        hdr.hp = 0;
        let mut m2 = mv::yx(-3, 3);
        fix_mv_precision(&hdr, &mut m2);
        assert_eq!(m2, mv::yx(-2, 2));

        let gmv_id = Dav1dWarpedMotionParams {
            type_0: DAV1D_WM_TYPE_IDENTITY,
            ..Default::default()
        };
        assert_eq!(get_gmv_2d(&gmv_id, 0, 0, 4, 4, &hdr), mv::ZERO);

        let gmv_tr = Dav1dWarpedMotionParams {
            type_0: DAV1D_WM_TYPE_TRANSLATION,
            matrix: [16 << 13, -8 << 13, 0, 0, 0, 0],
            ..Default::default()
        };
        assert_eq!(get_gmv_2d(&gmv_tr, 0, 0, 4, 4, &hdr), mv::yx(16, -8));
    }

    #[test]
    fn neg_deinterleave_is_bijective_for_all_refs() {
        for max in 1..=8 {
            for r in 0..max {
                let mut seen = [false; 8];
                for d in 0..max {
                    let v = neg_deinterleave(d, r, max);
                    assert!((0..max).contains(&v), "out of range: {v}");
                    assert!(!seen[v as usize], "duplicate {v} for ref={r}, max={max}");
                    seen[v as usize] = true;
                }
            }
        }
    }

    #[test]
    fn read_mv_residual_and_quant_tables_run_cleanly() {
        let mut seq = Dav1dSequenceHeader::default();
        seq.hbd = 0;
        let mut hdr = Dav1dFrameHeader::default();
        hdr.segmentation.enabled = 1;
        hdr.segmentation.seg_data.d[1].delta_q = 10;
        hdr.quant.ydc_delta = -4;
        let mut dq = [[[0u16; 2]; 3]; 8];
        init_quant_tables(&seq, &hdr, 64, &mut dq);
        assert_ne!(dq[0][0][1], dq[1][0][1]);

        let pool = CdfPool::new().unwrap();
        let mut static_cdf = CdfThreadContext::EMPTY;
        dav1d_cdf_thread_init_static(&mut static_cdf, 64);
        let mut owned_cdf = CdfThreadContext::EMPTY;
        assert_eq!(dav1d_cdf_thread_alloc(Some(&pool), &mut owned_cdf), 0);
        let cdf = owned_cdf.as_cdf_mut().unwrap();
        dav1d_cdf_thread_copy(cdf, &static_cdf);

        let data = [0xA5u8, 0x3C, 0x71, 0x9E, 0x0F, 0x55, 0xCC, 0x11];
        let mut raw_msac = MsacContext::ZEROED;
        let mut msac = Msac::init(&mut raw_msac, &data, false);
        let mut mv_val = mv::ZERO;
        read_mv_residual(&mut msac, &mut cdf.mv, &mut mv_val, 1);
        let _ = decode_uniform(&mut msac, 6);
        assert_eq!(
            get_jnt_comp_ctx(
                8,
                10,
                8,
                12,
                NeighborRefs {
                    intra: 0,
                    comp_type: COMP_INTER_WEIGHTED_AVG as u8,
                    ref_0: [6, 0],
                },
                NeighborRefs::default(),
            ),
            4
        );
        assert_eq!(get_upscale_x0(64, 64, 1 << 14), 128);
        assert_eq!(get_upscale_x0(64, 128, (64 << 14) / 128), 12417);
        assert!(findoddzero(&[1, 1, 0, 1], 2));
        assert!(!findoddzero(&[1, 0, 1, 0], 2));
        let _ = gather_left_partition_prob(&cdf.m.partition[BL_64X64 as usize][0], BL_64X64);
        let _ = gather_top_partition_prob(&cdf.m.partition[BL_64X64 as usize][0], BL_64X64);
        drop(owned_cdf);
        pool.end();
    }
}
