/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/pickcdef.c.

use core::mem::MaybeUninit;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_mse_16xh_16bit, aom_mse_wxh_16bit, aom_mse_wxh_16bit_highbd, aom_sse,
};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::aom_ports::bitops::get_msb;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::{av1_num_planes, frame_is_intra_only};
use crate::av1::common::cdef::{
    av1_cdef_compute_sb_list, av1_cdef_copy_sb8_16_highbd, av1_cdef_copy_sb8_16_lowbd,
};
use crate::av1::common::cdef_block::av1_cdef_filter_fb;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high_log2, mi_size_wide_log2,
};
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::reconinter::av1_setup_dst_planes;
use crate::av1::encoder::ethread::av1_cdef_mse_calc_frame_mt;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

static priconv_lvl1: [i32; 8] = [0, 1, 2, 3, 5, 7, 10, 13];
static priconv_lvl2: [i32; 5] = [0, 2, 4, 8, 14];
static priconv_lvl4: [i32; 2] = [0, 11];
static priconv_lvl5: [i32; 2] = [0, 5];
static secconv_lvl3: [i32; 2] = [0, 2];
static secconv_lvl5: [i32; 1] = [0];
static nb_cdef_strengths: [i32; 7] = [
    TOTAL_STRENGTHS,
    REDUCED_TOTAL_STRENGTHS_LVL1,
    REDUCED_TOTAL_STRENGTHS_LVL2,
    REDUCED_TOTAL_STRENGTHS_LVL3,
    REDUCED_TOTAL_STRENGTHS_LVL4,
    REDUCED_TOTAL_STRENGTHS_LVL5,
    TOTAL_STRENGTHS,
];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct SrcParams {
    pub src_stride: i32,
    pub width: i32,
    pub height: i32,
    pub width_log2: i32,
    pub height_log2: i32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct CdefQpPrediction {
    pub cdef_bits: i32,
    pub nb_cdef_strengths: i32,
    pub cdef_damping: i32,
    pub cdef_strengths_0: i32,
    pub cdef_uv_strengths_0: i32,
}

#[inline]
pub(crate) fn cdef_sb_skip_by_bsize(bsize: BLOCK_SIZE, fbr: i32, fbc: i32) -> bool {
    (fbc & 1 != 0 && (bsize == BLOCK_128X128 || bsize == BLOCK_128X64))
        || (fbr & 1 != 0 && (bsize == BLOCK_128X128 || bsize == BLOCK_64X128))
}

#[inline]
pub(crate) fn get_cdef_filter_strengths_safe(
    pick_method: CDEF_PICK_METHOD,
    strength_idx: i32,
) -> (i32, i32) {
    let tot_sec_filter = if pick_method == CDEF_FAST_SEARCH_LVL5 {
        REDUCED_SEC_STRENGTHS_LVL5
    } else if pick_method >= CDEF_FAST_SEARCH_LVL3 {
        REDUCED_SEC_STRENGTHS_LVL3
    } else {
        CDEF_SEC_STRENGTHS
    };
    let pri_idx = strength_idx / tot_sec_filter;
    let sec_idx = strength_idx % tot_sec_filter;
    let mut pri_strength = pri_idx;
    let mut sec_strength = sec_idx;
    if pick_method == CDEF_FULL_SEARCH {
        return (pri_strength, sec_strength);
    }
    match pick_method {
        1 => {
            c_assert!(
                pri_idx < 8,
                c"pri_idx < REDUCED_PRI_STRENGTHS_LVL1",
                c"upstream/aom/av1/encoder/pickcdef.c",
                46,
                c"get_cdef_filter_strengths"
            );
            pri_strength = priconv_lvl1[pri_idx as usize];
        }
        2 => {
            c_assert!(
                pri_idx < 5,
                c"pri_idx < REDUCED_PRI_STRENGTHS_LVL2",
                c"upstream/aom/av1/encoder/pickcdef.c",
                50,
                c"get_cdef_filter_strengths"
            );
            pri_strength = priconv_lvl2[pri_idx as usize];
        }
        3 => {
            c_assert!(
                pri_idx < 5,
                c"pri_idx < REDUCED_PRI_STRENGTHS_LVL2",
                c"upstream/aom/av1/encoder/pickcdef.c",
                54,
                c"get_cdef_filter_strengths"
            );
            c_assert!(
                sec_idx < 2,
                c"sec_idx < REDUCED_SEC_STRENGTHS_LVL3",
                c"upstream/aom/av1/encoder/pickcdef.c",
                55,
                c"get_cdef_filter_strengths"
            );
            pri_strength = priconv_lvl2[pri_idx as usize];
            sec_strength = secconv_lvl3[sec_idx as usize];
        }
        4 => {
            c_assert!(
                pri_idx < 2,
                c"pri_idx < REDUCED_PRI_STRENGTHS_LVL4",
                c"upstream/aom/av1/encoder/pickcdef.c",
                60,
                c"get_cdef_filter_strengths"
            );
            c_assert!(
                sec_idx < 2,
                c"sec_idx < REDUCED_SEC_STRENGTHS_LVL3",
                c"upstream/aom/av1/encoder/pickcdef.c",
                61,
                c"get_cdef_filter_strengths"
            );
            pri_strength = priconv_lvl4[pri_idx as usize];
            sec_strength = secconv_lvl3[sec_idx as usize];
        }
        5 => {
            c_assert!(
                pri_idx < 2,
                c"pri_idx < REDUCED_PRI_STRENGTHS_LVL4",
                c"upstream/aom/av1/encoder/pickcdef.c",
                66,
                c"get_cdef_filter_strengths"
            );
            c_assert!(
                sec_idx < 1,
                c"sec_idx < REDUCED_SEC_STRENGTHS_LVL5",
                c"upstream/aom/av1/encoder/pickcdef.c",
                67,
                c"get_cdef_filter_strengths"
            );
            pri_strength = priconv_lvl5[pri_idx as usize];
            sec_strength = secconv_lvl5[sec_idx as usize];
        }
        _ => {
            c_assert!(
                false,
                c"0 && \"Invalid CDEF search method\"",
                c"upstream/aom/av1/encoder/pickcdef.c",
                71,
                c"get_cdef_filter_strengths"
            );
        }
    }
    (pri_strength, sec_strength)
}

pub(crate) fn search_one_safe(
    lev: &mut [i32],
    nb_strengths: usize,
    mse: &[[u64; 64]],
    pick_method: CDEF_PICK_METHOD,
) -> u64 {
    let mut tot_mse = [0_u64; 64];
    let total_strengths = nb_cdef_strengths[pick_method as usize] as usize;
    let mut best_tot_mse = 1_u64 << 63;
    let mut best_id = 0_i32;

    for row in mse {
        let mut best_mse = 1_u64 << 63;
        for &l in &lev[..nb_strengths] {
            let v = row[l as usize];
            if v < best_mse {
                best_mse = v;
            }
        }
        for (tot, &cand) in tot_mse[..total_strengths]
            .iter_mut()
            .zip(&row[..total_strengths])
        {
            let best = cand.min(best_mse);
            *tot = tot.wrapping_add(best);
        }
    }

    for (j, &tot) in tot_mse[..total_strengths].iter().enumerate() {
        if tot < best_tot_mse {
            best_tot_mse = tot;
            best_id = j as i32;
        }
    }
    lev[nb_strengths] = best_id;
    best_tot_mse
}

pub(crate) fn search_one_dual_safe(
    lev0: &mut [i32],
    lev1: &mut [i32],
    nb_strengths: usize,
    mse0: &[[u64; 64]],
    mse1: &[[u64; 64]],
    pick_method: CDEF_PICK_METHOD,
) -> u64 {
    let mut tot_mse = [[0_u64; 64]; 64];
    let total_strengths = nb_cdef_strengths[pick_method as usize] as usize;
    let mut best_tot_mse = 1_u64 << 63;
    let mut best_id0 = 0_i32;
    let mut best_id1 = 0_i32;

    for (row0, row1) in mse0.iter().zip(mse1.iter()) {
        let mut best_mse = 1_u64 << 63;
        for gi in 0..nb_strengths {
            let curr = row0[lev0[gi] as usize].wrapping_add(row1[lev1[gi] as usize]);
            if curr < best_mse {
                best_mse = curr;
            }
        }
        for (j, tot_row) in tot_mse[..total_strengths].iter_mut().enumerate() {
            let r0 = row0[j];
            for (tot, &r1) in tot_row[..total_strengths]
                .iter_mut()
                .zip(&row1[..total_strengths])
            {
                let curr = r0.wrapping_add(r1);
                let best = curr.min(best_mse);
                *tot = tot.wrapping_add(best);
            }
        }
    }

    for (j, tot_row) in tot_mse[..total_strengths].iter().enumerate() {
        for (k, &tot) in tot_row[..total_strengths].iter().enumerate() {
            if tot < best_tot_mse {
                best_tot_mse = tot;
                best_id0 = j as i32;
                best_id1 = k as i32;
            }
        }
    }
    lev0[nb_strengths] = best_id0;
    lev1[nb_strengths] = best_id1;
    best_tot_mse
}

pub(crate) fn joint_strength_search_safe(
    best_lev: &mut [i32],
    nb_strengths: usize,
    mse: &[[u64; 64]],
    pick_method: CDEF_PICK_METHOD,
) -> u64 {
    let fast = pick_method >= CDEF_FAST_SEARCH_LVL1 && pick_method <= CDEF_FAST_SEARCH_LVL5;
    let mut best_tot_mse = 1_u64 << 63;
    for i in 0..nb_strengths {
        best_tot_mse = search_one_safe(best_lev, i, mse, pick_method);
    }
    if !fast {
        for _ in 0..4 * nb_strengths {
            best_lev.copy_within(1..nb_strengths, 0);
            best_tot_mse = search_one_safe(best_lev, nb_strengths - 1, mse, pick_method);
        }
    }
    best_tot_mse
}

pub(crate) fn joint_strength_search_dual_safe(
    best_lev0: &mut [i32],
    best_lev1: &mut [i32],
    nb_strengths: usize,
    mse0: &[[u64; 64]],
    mse1: &[[u64; 64]],
    pick_method: CDEF_PICK_METHOD,
) -> u64 {
    let mut best_tot_mse = 1_u64 << 63;
    for i in 0..nb_strengths {
        best_tot_mse = search_one_dual_safe(best_lev0, best_lev1, i, mse0, mse1, pick_method);
    }
    for _ in 0..4 * nb_strengths {
        best_lev0.copy_within(1..nb_strengths, 0);
        best_lev1.copy_within(1..nb_strengths, 0);
        best_tot_mse = search_one_dual_safe(
            best_lev0,
            best_lev1,
            nb_strengths - 1,
            mse0,
            mse1,
            pick_method,
        );
    }
    best_tot_mse
}

#[inline]
pub(crate) fn src_params_for_bsize(bsize: BLOCK_SIZE) -> SrcParams {
    let w = i32::from(block_size_wide[bsize as usize]);
    let h = i32::from(block_size_high[bsize as usize]);
    SrcParams {
        src_stride: w,
        width: w,
        height: h,
        width_log2: MI_SIZE_LOG2 + i32::from(mi_size_wide_log2[bsize as usize]),
        height_log2: MI_SIZE_LOG2 + i32::from(mi_size_high_log2[bsize as usize]),
    }
}

#[inline]
pub(crate) fn is_dual_or_quad_applicable_safe(
    dlist: &[cdef_list],
    width: i32,
    bi: usize,
    iter: usize,
) -> bool {
    c_assert!(
        width == 8 || width == 4,
        c"width == 8 || width == 4",
        c"upstream/aom/av1/encoder/pickcdef.c",
        265,
        c"is_dual_or_quad_applicable"
    );
    let blk_offset: usize = if width == 8 { 1 } else { 3 };
    if iter + blk_offset >= dlist.len() {
        return false;
    }
    dlist[bi].by == dlist[bi + blk_offset].by
        && i32::from(dlist[bi].bx) + blk_offset as i32 == i32::from(dlist[bi + blk_offset].bx)
}

#[inline(always)]
pub(crate) fn get_error_calc_width_in_filt_units_safe(
    dlist: &[cdef_list],
    bi: usize,
    subsampling_x: i32,
    subsampling_y: i32,
) -> usize {
    if subsampling_x != subsampling_y {
        return 1;
    }
    if bi + 3 < dlist.len()
        && dlist[bi].by == dlist[bi + 3].by
        && i32::from(dlist[bi].bx) + 3 == i32::from(dlist[bi + 3].bx)
    {
        return 4;
    }
    if bi + 1 < dlist.len()
        && dlist[bi].by == dlist[bi + 1].by
        && i32::from(dlist[bi].bx) + 1 == i32::from(dlist[bi + 1].bx)
    {
        return 2;
    }
    1
}

#[inline]
fn fill_rect_u16(
    buf: &mut [u16],
    offset: usize,
    stride: usize,
    height: usize,
    width: usize,
    val: u16,
) {
    for r in 0..height {
        let start = offset + r * stride;
        buf[start..start + width].fill(val);
    }
}

#[inline]
pub(crate) fn fill_borders_for_fbs_on_frame_boundary_safe(
    inbuf: &mut [u16],
    hfilt_size: usize,
    vfilt_size: usize,
    is_left: bool,
    is_right: bool,
    is_top: bool,
    is_bottom: bool,
) {
    if !is_left && !is_right && !is_top && !is_bottom {
        return;
    }
    let stride = CDEF_BSTRIDE as usize;
    let hborder = CDEF_HBORDER as usize;
    let vborder = CDEF_VBORDER as usize;
    let val = CDEF_VERY_LARGE as u16;

    if is_bottom {
        let offset = (vfilt_size + vborder) * stride + hborder;
        fill_rect_u16(inbuf, offset, stride, vborder, hfilt_size, val);
    }
    if is_bottom || is_left {
        let offset = (vfilt_size + vborder) * stride;
        fill_rect_u16(inbuf, offset, stride, vborder, hborder, val);
    }
    if is_bottom || is_right {
        let offset = (vfilt_size + vborder) * stride + hfilt_size + hborder;
        fill_rect_u16(inbuf, offset, stride, vborder, hborder, val);
    }
    if is_top {
        fill_rect_u16(inbuf, hborder, stride, vborder, hfilt_size, val);
    }
    if is_top || is_left {
        fill_rect_u16(inbuf, 0, stride, vborder, hborder, val);
    }
    if is_top || is_right {
        let offset = hfilt_size + hborder;
        fill_rect_u16(inbuf, offset, stride, vborder, hborder, val);
    }
    if is_left {
        let offset = vborder * stride;
        fill_rect_u16(inbuf, offset, stride, vfilt_size, hborder, val);
    }
    if is_right {
        let offset = vborder * stride + hfilt_size + hborder;
        fill_rect_u16(inbuf, offset, stride, vfilt_size, hborder, val);
    }
}

pub(crate) fn predict_cdef_from_qp(
    q: i32,
    base_qindex: i32,
    is_screen_content: bool,
    is_intra_only: bool,
    skip_cdef: bool,
    avoid_uv_cdef: bool,
) -> CdefQpPrediction {
    let (cdef_bits, nb_strengths) = if skip_cdef { (1, 2) } else { (0, 1) };
    let cdef_damping = 3 + (base_qindex >> 6);
    let (predicted_y_f1, predicted_y_f2, predicted_uv_f1, predicted_uv_f2) = if is_screen_content {
        let y1 = (5.88217781e-06_f64 * q as f64 * q as f64
            + 6.10391455e-03_f64 * q as f64
            + 9.95043102e-02_f64) as i32;
        let y2 = (-7.79934857e-06_f64 * q as f64 * q as f64
            + 6.58957830e-03_f64 * q as f64
            + 8.81045025e-01_f64) as i32;
        let uv1 = (-6.79500136e-06_f64 * q as f64 * q as f64
            + 1.02695586e-02_f64 * q as f64
            + 1.36126802e-01_f64) as i32;
        let uv2 = (-9.99613695e-08_f64 * q as f64 * q as f64 - 1.79361339e-05_f64 * q as f64
            + 1.17022324e+0_f64) as i32;
        (
            clamp(y1, 0, 15),
            clamp(y2, 0, 3),
            clamp(uv1, 0, 15),
            clamp(uv2, 0, 3),
        )
    } else if !is_intra_only {
        (
            clamp(
                ((q * q) as f32 * -0.0000023593946_f32
                    + q as f32 * 0.0068615186_f32
                    + 0.02709886_f32)
                    .round() as i32,
                0,
                15,
            ),
            clamp(
                ((q * q) as f32 * -0.00000057629734_f32
                    + q as f32 * 0.0013993345_f32
                    + 0.03831067_f32)
                    .round() as i32,
                0,
                3,
            ),
            clamp(
                ((q * q) as f32 * -0.0000007095069_f32
                    + q as f32 * 0.0034628846_f32
                    + 0.00887099_f32)
                    .round() as i32,
                0,
                15,
            ),
            clamp(
                ((q * q) as f32 * 0.00000023874085_f32
                    + q as f32 * 0.00028223585_f32
                    + 0.05576307_f32)
                    .round() as i32,
                0,
                3,
            ),
        )
    } else {
        (
            clamp(
                ((q * q) as f32 * 0.0000033731974_f32 + q as f32 * 0.008070594_f32 + 0.0187634_f32)
                    .round() as i32,
                0,
                15,
            ),
            clamp(
                ((q * q) as f32 * 0.0000029167343_f32 + q as f32 * 0.0027798624_f32 + 0.0079405_f32)
                    .round() as i32,
                0,
                3,
            ),
            clamp(
                ((q * q) as f32 * -0.0000130790995_f32 + q as f32 * 0.012892405_f32
                    - 0.00748388_f32)
                    .round() as i32,
                0,
                15,
            ),
            clamp(
                ((q * q) as f32 * 0.0000032651783_f32
                    + q as f32 * 0.00035520183_f32
                    + 0.00228092_f32)
                    .round() as i32,
                0,
                3,
            ),
        )
    };

    CdefQpPrediction {
        cdef_bits,
        nb_cdef_strengths: nb_strengths,
        cdef_damping,
        cdef_strengths_0: predicted_y_f1 * CDEF_SEC_STRENGTHS + predicted_y_f2,
        cdef_uv_strengths_0: if avoid_uv_cdef {
            0
        } else {
            predicted_uv_f1 * CDEF_SEC_STRENGTHS + predicted_uv_f2
        },
    }
}

/// Runs the RD selection across signaling bit counts and returns `(cdef_bits,
/// tot_zero_mse_y, tot_best_mse_y)` while populating `cdef_info` and invoking
/// `on_sb_strength(sb_idx, best_gi)` for every superblock.
#[allow(clippy::too_many_arguments)]
pub(crate) fn select_cdef_strengths_rd(
    cdef_info: &mut CdefInfo,
    mse0: &[[u64; 64]],
    mse1: Option<&[[u64; 64]]>,
    pick_method: CDEF_PICK_METHOD,
    rdmult: i32,
    apply_adaptive_cdef: bool,
    cq_level: i32,
    zero_low_cdef_strengths: bool,
    pyramid_level: u32,
    adaptive_cdef_mode: i32,
    damping: i32,
    mut set_sb_strength: impl FnMut(usize, i8),
) {
    let sb_count = mse0.len() as i32;
    let has_chroma = mse1.is_some();
    let total_strengths = nb_cdef_strengths[pick_method as usize];
    let joint_strengths = if has_chroma {
        total_strengths * total_strengths
    } else {
        total_strengths
    };
    let max_signaling_bits = if joint_strengths == 1 {
        0
    } else {
        get_msb((joint_strengths - 1) as u32) + 1
    };

    let should_reduce = apply_adaptive_cdef && cq_level <= 220;
    let should_zero = should_reduce && zero_low_cdef_strengths;
    let min_signaling_bits = if should_zero && max_signaling_bits > 0 {
        1
    } else {
        0
    };

    let mut nb_strength_bits = 0_i32;
    let mut best_rd = u64::MAX;
    for i in min_signaling_bits..=3 {
        if i > max_signaling_bits {
            break;
        }
        let mut best_lev0 = [0_i32; 16];
        let mut best_lev1 = [0_i32; 16];
        let nb_strengths = 1_usize << i;
        let tot_mse = if let Some(m1) = mse1 {
            joint_strength_search_dual_safe(
                &mut best_lev0,
                &mut best_lev1,
                nb_strengths,
                mse0,
                m1,
                pick_method,
            )
        } else {
            joint_strength_search_safe(&mut best_lev0, nb_strengths, mse0, pick_method)
        };
        let total_bits = sb_count * i
            + (nb_strengths as i32) * CDEF_STRENGTH_BITS * if has_chroma { 2 } else { 1 };
        let rate_cost = total_bits * (1 << AV1_PROB_COST_SHIFT);
        let dist = tot_mse.wrapping_mul(16);
        let rd = (((rate_cost as i64 * rdmult as i64 + (1_i64 << 9 >> 1)) >> 9) as u64)
            .wrapping_add(dist.wrapping_mul(1_u64 << RDDIV_BITS));
        if rd < best_rd {
            best_rd = rd;
            nb_strength_bits = i;
            cdef_info.cdef_strengths[..nb_strengths].copy_from_slice(&best_lev0[..nb_strengths]);
            if has_chroma {
                cdef_info.cdef_uv_strengths[..nb_strengths]
                    .copy_from_slice(&best_lev1[..nb_strengths]);
            }
        }
    }

    cdef_info.cdef_bits = nb_strength_bits;
    cdef_info.nb_cdef_strengths = 1 << nb_strength_bits;
    let nb_str = cdef_info.nb_cdef_strengths as usize;

    let mut tot_best_mse_y = 0_u64;
    let mut tot_zero_mse_y = 0_u64;
    for i in 0..mse0.len() {
        let mut best_mse = u64::MAX;
        let mut best_gi = 0_i32;
        tot_zero_mse_y = tot_zero_mse_y.wrapping_add(mse0[i][0]);
        for gi in 0..nb_str {
            let mut curr = mse0[i][cdef_info.cdef_strengths[gi] as usize];
            if let Some(m1) = mse1 {
                curr = curr.wrapping_add(m1[i][cdef_info.cdef_uv_strengths[gi] as usize]);
            }
            if curr < best_mse {
                best_gi = gi as i32;
                best_mse = curr;
            }
        }
        tot_best_mse_y = tot_best_mse_y.wrapping_add(best_mse);
        set_sb_strength(i, best_gi as i8);
    }

    if pyramid_level > 1 && adaptive_cdef_mode > 0 && sb_count > 0 {
        let cdef_mse_pct_imp_thresh = 4.0_f64;
        let luma_mse_gain_pct =
            tot_zero_mse_y.wrapping_sub(tot_best_mse_y) as f64 * 100.0_f64 / tot_zero_mse_y as f64;
        if luma_mse_gain_pct < cdef_mse_pct_imp_thresh {
            cdef_info.nb_cdef_strengths = 1;
            cdef_info.cdef_bits = 0;
            cdef_info.cdef_strengths[0] = 0;
            cdef_info.cdef_uv_strengths[0] = 0;
            for i in 0..mse0.len() {
                set_sb_strength(i, 0);
            }
        }
    }

    let fast = pick_method >= CDEF_FAST_SEARCH_LVL1 && pick_method <= CDEF_FAST_SEARCH_LVL5;
    if fast {
        for j in 0..cdef_info.nb_cdef_strengths as usize {
            let (pri, sec) =
                get_cdef_filter_strengths_safe(pick_method, cdef_info.cdef_strengths[j]);
            cdef_info.cdef_strengths[j] = pri * CDEF_SEC_STRENGTHS + sec;
            if has_chroma {
                let (pri_uv, sec_uv) =
                    get_cdef_filter_strengths_safe(pick_method, cdef_info.cdef_uv_strengths[j]);
                cdef_info.cdef_uv_strengths[j] = pri_uv * CDEF_SEC_STRENGTHS + sec_uv;
            }
        }
    }

    if should_reduce {
        for j in 0..cdef_info.nb_cdef_strengths as usize {
            let luma_strength = cdef_info.cdef_strengths[j];
            let new_pri_luma = (luma_strength / CDEF_SEC_STRENGTHS) >> 1;
            let new_sec_luma = (luma_strength % CDEF_SEC_STRENGTHS) >> 1;
            cdef_info.cdef_strengths[j] = new_pri_luma * CDEF_SEC_STRENGTHS + new_sec_luma;

            let mut new_pri_chroma = 0;
            let mut new_sec_chroma = 0;
            if has_chroma {
                let chroma_strength = cdef_info.cdef_uv_strengths[j];
                new_pri_chroma = (chroma_strength / CDEF_SEC_STRENGTHS) >> 1;
                new_sec_chroma = (chroma_strength % CDEF_SEC_STRENGTHS) >> 1;
                cdef_info.cdef_uv_strengths[j] =
                    new_pri_chroma * CDEF_SEC_STRENGTHS + new_sec_chroma;
            }
            if should_zero {
                let is_low_luma = new_pri_luma <= 4 && new_sec_luma <= 1;
                if is_low_luma {
                    cdef_info.cdef_strengths[j] = 0;
                }
                if has_chroma {
                    let is_low_chroma = new_pri_chroma <= 4 && new_sec_chroma <= 1;
                    if is_low_luma || is_low_chroma {
                        cdef_info.cdef_uv_strengths[j] = 0;
                    }
                }
            }
        }
    }

    cdef_info.cdef_damping = damping;
}

#[forbid(unsafe_code)]
mod core_impl {
    use core::mem::MaybeUninit;

    use crate::av1::common::blockd::get_plane_block_size;
    use crate::av1::common::common_data::{block_size_high, block_size_wide};
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    use super::{nb_cdef_strengths, CdefQpPrediction};

    pub(super) enum BlockOp<'a> {
        CopyPlane(usize, &'a mut [u16], i32, i32, i32, i32, i32, i32),
        SseRefDst(usize, i32, i32, i32, i32),
        SseRefTmp8(usize, i32, i32, &'a [u8], usize, i32, i32),
        Filter(
            usize,
            Option<&'a mut [u8]>,
            Option<&'a mut [MaybeUninit<u16>]>,
            &'a [u16],
            &'a mut [[i32; 16]; 16],
            &'a mut i32,
            &'a mut [[i32; 16]; 16],
            &'a [cdef_list],
            i32,
            i32,
            i32,
            i32,
        ),
    }

    pub(super) trait CdefBlockOps {
        fn exec(&mut self, op: BlockOp<'_>) -> u64;
    }

    #[derive(Clone, Copy)]
    pub(super) struct CdefBlockMeta {
        pub use_highbitdepth: bool,
        pub num_planes: i32,
        pub total_strengths: i32,
        pub pick_method: CDEF_PICK_METHOD,
        pub nhfb: i32,
        pub nvfb: i32,
        pub mi_stride: i32,
        pub mi_wide_l2: [i32; 3],
        pub mi_high_l2: [i32; 3],
        pub subsampling_x: [i32; 3],
        pub subsampling_y: [i32; 3],
    }

    pub(super) struct BlockGeom {
        pub nhb: i32,
        pub nvb: i32,
        pub hb_step: i32,
        pub vb_step: i32,
        pub bs: BLOCK_SIZE,
    }

    pub(super) fn compute_block_geom(
        mi_cols: i32,
        mi_rows: i32,
        fbr: i32,
        fbc: i32,
        mbmi_bsize: BLOCK_SIZE,
    ) -> BlockGeom {
        let mut nhb = (64 >> 2).min(mi_cols - (64 >> 2) * fbc);
        let mut nvb = (64 >> 2).min(mi_rows - (64 >> 2) * fbr);
        let mut hb_step = 1;
        let mut vb_step = 1;
        let bs = if mbmi_bsize == BLOCK_128X128
            || mbmi_bsize == BLOCK_128X64
            || mbmi_bsize == BLOCK_64X128
        {
            if mbmi_bsize == BLOCK_128X128 || mbmi_bsize == BLOCK_128X64 {
                nhb = (128 >> 2).min(mi_cols - (64 >> 2) * fbc);
                hb_step = 2;
            }
            if mbmi_bsize == BLOCK_128X128 || mbmi_bsize == BLOCK_64X128 {
                nvb = (128 >> 2).min(mi_rows - (64 >> 2) * fbr);
                vb_step = 2;
            }
            mbmi_bsize
        } else {
            BLOCK_64X64
        };
        BlockGeom {
            nhb,
            nvb,
            hb_step,
            vb_step,
            bs,
        }
    }

    pub(super) fn compute_cdef_dist_highbd_safe(
        dlist: &[cdef_list],
        bsize: BLOCK_SIZE,
        coeff_shift: i32,
        mut eval_mse: impl FnMut(i32, i32, usize, i32, i32, i32) -> u64,
    ) -> u64 {
        c_assert!(
            bsize == BLOCK_4X4 || bsize == BLOCK_4X8 || bsize == BLOCK_8X4 || bsize == BLOCK_8X8,
            c"bsize == BLOCK_4X4 || bsize == BLOCK_4X8 || bsize == BLOCK_8X4 || bsize == BLOCK_8X8",
            c"upstream/aom/av1/encoder/pickcdef.c",
            242,
            c"compute_cdef_dist_highbd"
        );
        if dlist.is_empty() {
            return 0;
        }
        let params = super::src_params_for_bsize(bsize);
        let block_shift = params.height_log2 + params.width_log2;
        let mut sum = 0_u64;
        for (bi, entry) in dlist.iter().enumerate() {
            let by = i32::from(entry.by) << params.height_log2;
            let bx = i32::from(entry.bx) << params.width_log2;
            sum = sum.wrapping_add(eval_mse(
                by,
                bx,
                bi << block_shift,
                params.src_stride,
                params.width,
                params.height,
            ));
        }
        sum >> (2 * coeff_shift)
    }

    pub(super) fn compute_cdef_dist_safe(
        dlist: &[cdef_list],
        bsize: BLOCK_SIZE,
        coeff_shift: i32,
        mut eval_mse: impl FnMut(bool, i32, i32, usize, i32, i32, i32) -> u64,
    ) -> u64 {
        c_assert!(
            bsize == BLOCK_4X4 || bsize == BLOCK_4X8 || bsize == BLOCK_8X4 || bsize == BLOCK_8X8,
            c"bsize == BLOCK_4X4 || bsize == BLOCK_4X8 || bsize == BLOCK_8X4 || bsize == BLOCK_8X8",
            c"upstream/aom/av1/encoder/pickcdef.c",
            281,
            c"compute_cdef_dist"
        );
        if dlist.is_empty() {
            return 0;
        }
        let params = super::src_params_for_bsize(bsize);
        let num_blks = (16 / params.width) as usize;
        let block_shift = params.height_log2 + params.width_log2;
        let mut sum = 0_u64;
        let mut bi = 0_usize;
        let mut iter = 0_usize;
        while bi < dlist.len() {
            let by = i32::from(dlist[bi].by) << params.height_log2;
            let bx = i32::from(dlist[bi].bx) << params.width_log2;
            let dual = super::is_dual_or_quad_applicable_safe(dlist, params.width, bi, iter);
            sum = sum.wrapping_add(eval_mse(
                dual,
                by,
                bx,
                bi << block_shift,
                params.src_stride,
                params.width,
                params.height,
            ));
            let step = if dual { num_blks } else { 1 };
            iter += step;
            bi += step;
        }
        sum >> (2 * coeff_shift)
    }

    #[allow(clippy::too_many_arguments)]
    fn get_filt_error_safe(
        ops: &mut impl CdefBlockOps,
        use_highbitdepth: bool,
        subsampling_x: i32,
        subsampling_y: i32,
        dlist: &[cdef_list],
        dir: &mut [[i32; 16]; 16],
        dirinit: &mut i32,
        var: &mut [[i32; 16]; 16],
        inbuf: &[u16],
        tmp_dst8: &mut [u8; 16384],
        row: i32,
        col: i32,
        pri_strength: i32,
        sec_strength: i32,
        pli: usize,
        bs: BLOCK_SIZE,
    ) -> u64 {
        let cdef_count = dlist.len() as i32;
        let plane_bsize = get_plane_block_size(bs, subsampling_x, subsampling_y);
        let bw_log2 = 3 - subsampling_x;
        let bh_log2 = 3 - subsampling_y;
        let sec_arg = sec_strength + i32::from(sec_strength == 3);
        let mut curr_sse = 0_u64;

        if !use_highbitdepth {
            let plane_w = i32::from(block_size_wide[plane_bsize as usize]);
            let plane_h = i32::from(block_size_high[plane_bsize as usize]);
            let tot_blk_count = (plane_w * plane_h) >> (bw_log2 + bh_log2);
            if cdef_count == tot_blk_count {
                if pri_strength == 0 && sec_strength == 0 {
                    curr_sse = ops.exec(BlockOp::SseRefDst(pli, row, col, plane_w, plane_h));
                } else {
                    ops.exec(BlockOp::Filter(
                        pli,
                        Some(tmp_dst8),
                        None,
                        inbuf,
                        dir,
                        dirinit,
                        var,
                        dlist,
                        pri_strength,
                        sec_arg,
                        0,
                        0,
                    ));
                    curr_sse = ops.exec(BlockOp::SseRefTmp8(
                        pli, row, col, tmp_dst8, 0, plane_w, plane_h,
                    ));
                }
            } else if pri_strength == 0 && sec_strength == 0 {
                let mut bi = 0_usize;
                while bi < dlist.len() {
                    let by_pos = i32::from(dlist[bi].by) << bh_log2;
                    let bx_pos = i32::from(dlist[bi].bx) << bw_log2;
                    let num_units = super::get_error_calc_width_in_filt_units_safe(
                        dlist,
                        bi,
                        subsampling_x,
                        subsampling_y,
                    );
                    curr_sse = curr_sse.wrapping_add(ops.exec(BlockOp::SseRefDst(
                        pli,
                        row + by_pos,
                        col + bx_pos,
                        (num_units as i32) * (1 << bw_log2),
                        1 << bh_log2,
                    )));
                    bi += num_units;
                }
            } else {
                ops.exec(BlockOp::Filter(
                    pli,
                    Some(tmp_dst8),
                    None,
                    inbuf,
                    dir,
                    dirinit,
                    var,
                    dlist,
                    pri_strength,
                    sec_arg,
                    0,
                    0,
                ));
                let mut bi = 0_usize;
                while bi < dlist.len() {
                    let by_pos = i32::from(dlist[bi].by) << bh_log2;
                    let bx_pos = i32::from(dlist[bi].bx) << bw_log2;
                    let tmp_offset =
                        ((by_pos as usize) << MAX_SB_SIZE_LOG2 as usize) + bx_pos as usize;
                    let num_units = super::get_error_calc_width_in_filt_units_safe(
                        dlist,
                        bi,
                        subsampling_x,
                        subsampling_y,
                    );
                    curr_sse = curr_sse.wrapping_add(ops.exec(BlockOp::SseRefTmp8(
                        pli,
                        row + by_pos,
                        col + bx_pos,
                        tmp_dst8,
                        tmp_offset,
                        (num_units as i32) * (1 << bw_log2),
                        1 << bh_log2,
                    )));
                    bi += num_units;
                }
            }
        } else {
            let mut tmp_dst16 = crate::platform::Aligned32([MaybeUninit::<u16>::uninit(); 16384]);
            curr_sse = ops.exec(BlockOp::Filter(
                pli,
                None,
                Some(&mut tmp_dst16.0),
                inbuf,
                dir,
                dirinit,
                var,
                dlist,
                pri_strength,
                sec_arg,
                row,
                col,
            ));
        }
        curr_sse
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cdef_mse_calc_block_safe(
        ops: &mut impl CdefBlockOps,
        meta: &CdefBlockMeta,
        geom: BlockGeom,
        dlist: &[cdef_list],
        fbr: i32,
        fbc: i32,
        adaptive_cdef_mode: i32,
        mse0_out: &mut MaybeUninit<[u64; 64]>,
        mse1_out: &mut MaybeUninit<[u64; 64]>,
    ) -> i32 {
        let mut inbuf = crate::platform::Aligned32([0_u16; 19008]);
        let mut tmp_dst8 = crate::platform::Aligned32([0_u8; 16384]);
        let mut dir = [[0_i32; 16]; 16];
        let mut var = [[0_i32; 16]; 16];

        let is_left = fbc == 0;
        let is_right = fbc + geom.hb_step == meta.nhfb;
        let is_top = fbr == 0;
        let is_bottom = fbr + geom.vb_step == meta.nvfb;
        let yoff = CDEF_VBORDER * i32::from(!is_top);
        let xoff = CDEF_HBORDER * i32::from(!is_left);
        let mut dirinit = 0_i32;

        let total_str_usize = meta.total_strengths as usize;
        let mut mse0_buf = [0_u64; 64];
        let mut mse1_buf = [0_u64; 64];
        let mut wrote_mse1 = false;

        for pli in 0..meta.num_planes as usize {
            if adaptive_cdef_mode > 0 && pli > 0 {
                let slot = if pli == 1 {
                    wrote_mse1 = true;
                    &mut mse1_buf
                } else {
                    &mut mse0_buf
                };
                slot[0] = 0;
                slot[1..total_str_usize].fill(1);
                slot[total_str_usize..].fill(0);
                break;
            }
            let hfilt_size = geom.nhb << meta.mi_wide_l2[pli];
            let vfilt_size = geom.nvb << meta.mi_high_l2[pli];
            let ysize = vfilt_size + CDEF_VBORDER * i32::from(!is_bottom) + yoff;
            let xsize = hfilt_size + CDEF_HBORDER * i32::from(!is_right) + xoff;
            let row = (fbr * MI_SIZE_64X64) << meta.mi_high_l2[pli];
            let col = (fbc * MI_SIZE_64X64) << meta.mi_wide_l2[pli];

            ops.exec(BlockOp::CopyPlane(
                pli,
                &mut inbuf.0,
                yoff,
                xoff,
                row,
                col,
                ysize,
                xsize,
            ));
            super::fill_borders_for_fbs_on_frame_boundary_safe(
                &mut inbuf.0,
                hfilt_size as usize,
                vfilt_size as usize,
                is_left,
                is_right,
                is_top,
                is_bottom,
            );

            for gi in 0..meta.total_strengths {
                let (pri_strength, sec_strength) =
                    super::get_cdef_filter_strengths_safe(meta.pick_method, gi);
                let curr_mse = get_filt_error_safe(
                    ops,
                    meta.use_highbitdepth,
                    meta.subsampling_x[pli],
                    meta.subsampling_y[pli],
                    dlist,
                    &mut dir,
                    &mut dirinit,
                    &mut var,
                    &inbuf.0,
                    &mut tmp_dst8.0,
                    row,
                    col,
                    pri_strength,
                    sec_strength,
                    pli,
                    geom.bs,
                );
                if pli == 0 {
                    mse0_buf[gi as usize] = curr_mse;
                } else if pli == 1 {
                    mse1_buf[gi as usize] = curr_mse;
                    wrote_mse1 = true;
                } else {
                    mse1_buf[gi as usize] = mse1_buf[gi as usize].wrapping_add(curr_mse);
                    wrote_mse1 = true;
                }
            }
        }

        mse0_out.write(mse0_buf);
        if wrote_mse1 {
            mse1_out.write(mse1_buf);
        }
        MI_SIZE_64X64 * fbr * meta.mi_stride + MI_SIZE_64X64 * fbc
    }

    pub(super) fn init_cdef_search_ctx_fields(
        ctx: &mut CdefSearchCtx,
        mi_rows: i32,
        mi_cols: i32,
        bit_depth: u32,
        use_highbitdepth: bool,
        base_qindex: i32,
        pick_method: CDEF_PICK_METHOD,
        num_planes: i32,
        xd_planes: &[macroblockd_plane; 3],
    ) {
        ctx.nvfb = (mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
        ctx.nhfb = (mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
        ctx.coeff_shift = (bit_depth.wrapping_sub(8) as i32).max(0);
        ctx.damping = 3 + (base_qindex >> 6);
        ctx.total_strengths = nb_cdef_strengths[pick_method as usize];
        ctx.num_planes = num_planes;
        ctx.pick_method = pick_method as i32;
        ctx.sb_count = 0;
        ctx.use_highbitdepth = use_highbitdepth;
        for pli in 0..num_planes as usize {
            let xd_plane = xd_planes[pli];
            ctx.xdec[pli] = xd_plane.subsampling_x;
            ctx.ydec[pli] = xd_plane.subsampling_y;
            ctx.bsize[pli] = if ctx.ydec[pli] != 0 {
                if ctx.xdec[pli] != 0 {
                    BLOCK_4X4 as i32
                } else {
                    BLOCK_8X4 as i32
                }
            } else if ctx.xdec[pli] != 0 {
                BLOCK_4X8 as i32
            } else {
                BLOCK_8X8 as i32
            };
            ctx.mi_wide_l2[pli] = MI_SIZE_LOG2 - xd_plane.subsampling_x;
            ctx.mi_high_l2[pli] = MI_SIZE_LOG2 - xd_plane.subsampling_y;
            ctx.plane[pli] = xd_plane;
        }
    }

    pub(super) enum CdefSearchAction {
        Disable,
        PickFromQp {
            skip_cdef: i32,
            is_screen_content: i32,
            avoid_uv_cdef: bool,
        },
        Search {
            damping: i32,
            apply_adaptive_cdef: bool,
        },
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn plan_cdef_search(
        cdef_control: CDEF_CONTROL,
        rc_mode: aom_rc_mode,
        non_reference_frame: i32,
        cq_level: i32,
        rtc_external_ratectrl: i32,
        pick_method: CDEF_PICK_METHOD,
        screen_content_qindex_thresh: i32,
        best_quality: i32,
        base_qindex: i32,
        tune_content: aom_tune_content,
        skip_cdef_sb: i32,
    ) -> CdefSearchAction {
        let apply_adaptive_cdef =
            cdef_control == CDEF_ADAPTIVE && (rc_mode == AOM_Q || rc_mode == AOM_CQ);
        c_assert!(
            cdef_control != CDEF_NONE,
            c"cdef_control != CDEF_NONE",
            c"upstream/aom/av1/encoder/pickcdef.c",
            845,
            c"av1_cdef_search"
        );
        if (cdef_control == CDEF_REFERENCE && non_reference_frame != 0)
            || (apply_adaptive_cdef && cq_level <= 32)
        {
            return CdefSearchAction::Disable;
        }
        if rtc_external_ratectrl != 0 {
            return CdefSearchAction::PickFromQp {
                skip_cdef: 0,
                is_screen_content: 0,
                avoid_uv_cdef: false,
            };
        }
        if pick_method == CDEF_PICK_FROM_Q {
            let q_thresh = screen_content_qindex_thresh.max(best_quality + 5);
            let use_screen_content_model =
                i32::from(base_qindex > q_thresh && tune_content == AOM_CONTENT_SCREEN);
            return CdefSearchAction::PickFromQp {
                skip_cdef: i32::from(skip_cdef_sb != 0),
                is_screen_content: use_screen_content_model,
                avoid_uv_cdef: apply_adaptive_cdef,
            };
        }
        CdefSearchAction::Search {
            damping: 3 + (base_qindex >> 6),
            apply_adaptive_cdef,
        }
    }

    pub(super) fn apply_qp_prediction(
        cdef_info: &mut CdefInfo,
        pred: CdefQpPrediction,
        skip_cdef: i32,
    ) -> bool {
        cdef_info.cdef_bits = pred.cdef_bits;
        cdef_info.nb_cdef_strengths = pred.nb_cdef_strengths;
        cdef_info.cdef_damping = pred.cdef_damping;
        cdef_info.cdef_strengths[0] = pred.cdef_strengths_0;
        cdef_info.cdef_uv_strengths[0] = pred.cdef_uv_strengths_0;
        if skip_cdef != 0 {
            cdef_info.cdef_strengths[1] = 0;
            cdef_info.cdef_uv_strengths[1] = 0;
            return false;
        }
        true
    }

    pub(super) fn disable_cdef_info(cdef_info: &mut CdefInfo) {
        cdef_info.nb_cdef_strengths = 1;
        cdef_info.cdef_bits = 0;
        cdef_info.cdef_strengths[0] = 0;
        cdef_info.cdef_uv_strengths[0] = 0;
    }

    pub(super) struct CdefSearchPlanInfo {
        pub action: CdefSearchAction,
        pub pick_method: CDEF_PICK_METHOD,
        pub num_planes: i32,
        pub adaptive_cdef_mode: i32,
        pub num_workers: i32,
        pub rdmult: i32,
        pub cq_level: i32,
        pub zero_low_cdef_strengths: bool,
        pub pyramid_level: u32,
        pub nvfb: i32,
        pub nhfb: i32,
    }

    pub(super) struct CdefPlanInputs {
        pub cdef_control: CDEF_CONTROL,
        pub rc_mode: aom_rc_mode,
        pub non_reference_frame: i32,
        pub cq_level: i32,
        pub rtc_external_ratectrl: i32,
        pub pick_method: CDEF_PICK_METHOD,
        pub screen_content_qindex_thresh: i32,
        pub best_quality: i32,
        pub base_qindex: i32,
        pub tune_content: aom_tune_content,
        pub skip_cdef_sb: i32,
        pub mi_rows: i32,
        pub mi_cols: i32,
        pub adaptive_cdef_mode: i32,
        pub num_workers: i32,
        pub rdmult: i32,
        pub zero_low_cdef_strengths: bool,
        pub pyramid_level: u32,
        pub num_planes: i32,
    }

    pub(super) fn build_cdef_search_plan(inp: &CdefPlanInputs) -> CdefSearchPlanInfo {
        let action = plan_cdef_search(
            inp.cdef_control,
            inp.rc_mode,
            inp.non_reference_frame,
            inp.cq_level,
            inp.rtc_external_ratectrl,
            inp.pick_method,
            inp.screen_content_qindex_thresh,
            inp.best_quality,
            inp.base_qindex,
            inp.tune_content,
            inp.skip_cdef_sb,
        );
        let nvfb = (inp.mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
        let nhfb = (inp.mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
        CdefSearchPlanInfo {
            action,
            pick_method: inp.pick_method,
            num_planes: inp.num_planes,
            adaptive_cdef_mode: inp.adaptive_cdef_mode,
            num_workers: inp.num_workers,
            rdmult: inp.rdmult,
            cq_level: inp.cq_level,
            zero_low_cdef_strengths: inp.zero_low_cdef_strengths,
            pyramid_level: inp.pyramid_level,
            nvfb,
            nhfb,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn make_block_meta(
        use_highbitdepth: bool,
        num_planes: i32,
        total_strengths: i32,
        pick_method: i32,
        nhfb: i32,
        nvfb: i32,
        mi_stride: i32,
        mi_wide_l2: [i32; 3],
        mi_high_l2: [i32; 3],
        pl: &[macroblockd_plane; 3],
    ) -> CdefBlockMeta {
        CdefBlockMeta {
            use_highbitdepth,
            num_planes,
            total_strengths,
            pick_method: pick_method as CDEF_PICK_METHOD,
            nhfb,
            nvfb,
            mi_stride,
            mi_wide_l2,
            mi_high_l2,
            subsampling_x: [
                pl[0].subsampling_x,
                pl[1].subsampling_x,
                pl[2].subsampling_x,
            ],
            subsampling_y: [
                pl[0].subsampling_y,
                pl[1].subsampling_y,
                pl[2].subsampling_y,
            ],
        }
    }

    pub(super) struct CdefSelectArgs {
        pub pick_method: CDEF_PICK_METHOD,
        pub rdmult: i32,
        pub adapt: bool,
        pub cq_level: i32,
        pub zero_low: bool,
        pub pyramid_level: u32,
        pub acm: i32,
        pub damping: i32,
        pub num_planes: i32,
    }

    #[derive(Clone, Copy)]
    pub(super) enum AllocSlot {
        CtxIfNull,
        SbIndex,
        Mse0,
        Mse1,
    }

    pub(super) enum SearchOp<'a> {
        ReadPlan(&'a mut Option<CdefSearchPlanInfo>),
        Disable,
        PickFromQp(i32, i32, bool),
        Alloc(AllocSlot),
        InitCtx(CDEF_PICK_METHOD, i32),
        RunMt,
        CalcBlock(i32, i32, i32),
        SelectAndDealloc(CdefSelectArgs),
    }

    pub(super) trait CdefSearchOps {
        fn exec(&mut self, op: SearchOp<'_>);
    }

    pub(super) fn cdef_search_safe(ops: &mut impl CdefSearchOps) {
        let mut plan_opt = None;
        ops.exec(SearchOp::ReadPlan(&mut plan_opt));
        let p = plan_opt.expect("cdef search plan");
        let (damping, adapt) = match p.action {
            CdefSearchAction::Disable => {
                ops.exec(SearchOp::Disable);
                return;
            }
            CdefSearchAction::PickFromQp {
                skip_cdef,
                is_screen_content,
                avoid_uv_cdef,
            } => {
                ops.exec(SearchOp::PickFromQp(
                    skip_cdef,
                    is_screen_content,
                    avoid_uv_cdef,
                ));
                return;
            }
            CdefSearchAction::Search {
                damping,
                apply_adaptive_cdef,
            } => (damping, apply_adaptive_cdef),
        };
        ops.exec(SearchOp::Alloc(AllocSlot::CtxIfNull));
        ops.exec(SearchOp::InitCtx(p.pick_method, p.num_planes));
        ops.exec(SearchOp::Alloc(AllocSlot::SbIndex));
        ops.exec(SearchOp::Alloc(AllocSlot::Mse0));
        ops.exec(SearchOp::Alloc(AllocSlot::Mse1));
        if p.num_workers > 1 {
            ops.exec(SearchOp::RunMt);
        } else {
            for fbr in 0..p.nvfb {
                for fbc in 0..p.nhfb {
                    ops.exec(SearchOp::CalcBlock(fbr, fbc, p.adaptive_cdef_mode));
                }
            }
        }
        ops.exec(SearchOp::SelectAndDealloc(CdefSelectArgs {
            pick_method: p.pick_method,
            rdmult: p.rdmult,
            adapt,
            cq_level: p.cq_level,
            zero_low: p.zero_low_cdef_strengths,
            pyramid_level: p.pyramid_level,
            acm: p.adaptive_cdef_mode,
            damping,
            num_planes: p.num_planes,
        }));
    }

    /// The values of the plan that do not sit in one of the parameter groups.
    pub(super) struct PlanFrameState {
        pub non_reference_frame: i32,
        pub num_workers: i32,
        pub rdmult: i32,
        pub pyramid_level: u32,
        pub num_planes: i32,
    }

    pub(super) fn make_plan_inputs(
        ox: &AV1EncoderConfig,
        rc: &RATE_CONTROL,
        sf: &SPEED_FEATURES,
        qp: &CommonQuantParams,
        mp: &CommonModeInfoParams,
        fr: PlanFrameState,
    ) -> CdefPlanInputs {
        CdefPlanInputs {
            cdef_control: ox.tool_cfg.cdef_control,
            rc_mode: ox.rc_cfg.mode,
            non_reference_frame: fr.non_reference_frame,
            cq_level: ox.rc_cfg.cq_level,
            rtc_external_ratectrl: rc.rtc_external_ratectrl,
            pick_method: sf.lpf_sf.cdef_pick_method,
            screen_content_qindex_thresh: sf.rt_sf.screen_content_cdef_filter_qindex_thresh,
            best_quality: rc.best_quality,
            base_qindex: qp.base_qindex,
            tune_content: ox.tune_cfg.content,
            skip_cdef_sb: sf.rt_sf.skip_cdef_sb,
            mi_rows: mp.mi_rows,
            mi_cols: mp.mi_cols,
            adaptive_cdef_mode: sf.lpf_sf.adaptive_cdef_mode,
            num_workers: fr.num_workers,
            rdmult: fr.rdmult,
            zero_low_cdef_strengths: sf.lpf_sf.zero_low_cdef_strengths,
            pyramid_level: fr.pyramid_level,
            num_planes: fr.num_planes,
        }
    }

    /// Rows, columns and total number of 64x64 filter blocks of the frame.
    pub(super) fn cdef_grid(mi_rows: i32, mi_cols: i32) -> (i32, i32, usize) {
        let nvfb = (mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
        let nhfb = (mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
        let fbs = (nvfb.max(0) as usize)
            .checked_mul(nhfb.max(0) as usize)
            .expect("cdef fbs overflow");
        (nvfb, nhfb, fbs)
    }

    /// Readable extents of the planes that a CDEF search block may touch.
    pub(super) struct PlaneBounds {
        pub ref_w: [i32; 3],
        pub ref_h: [i32; 3],
        pub border_w: [i32; 3],
        pub border_h: [i32; 3],
        pub dst_w: [i32; 3],
        pub dst_h: [i32; 3],
    }

    pub(super) fn plane_bounds(
        xdec: [i32; 3],
        ydec: [i32; 3],
        border: i32,
        rw: [i32; 3],
        rh: [i32; 3],
        pl: &[macroblockd_plane; 3],
    ) -> PlaneBounds {
        let align_up = |v: i32, dec: i32| {
            let mask = 7 >> dec.clamp(0, 2);
            v.saturating_add(mask) & !mask
        };
        let dst_w = [0, 1, 2].map(|i| {
            let d = pl[i].dst;
            if d.width > 0 && d.stride > 0 {
                align_up(d.width, xdec[i]).min(d.stride)
            } else {
                0
            }
        });
        let dst_h = [0, 1, 2].map(|i| {
            let d = pl[i].dst;
            if d.height > 0 {
                align_up(d.height, ydec[i])
            } else {
                0
            }
        });
        let border_w = [0, 1, 2].map(|i| border.max(0) >> xdec[i].clamp(0, 2));
        let border_h = [0, 1, 2].map(|i| border.max(0) >> ydec[i].clamp(0, 2));
        // CDEF works on whole 8x8 luma blocks. The size of the source frame need not be a
        // multiple of 8 (`av1_lookahead_push` after a change to a smaller size), so the
        // last block may reach into its border, as in C.
        let padded = |v: i32, dec: i32, b: i32| align_up(v, dec).min(v.saturating_add(b));
        PlaneBounds {
            ref_w: [0, 1, 2].map(|i| padded(rw[i], xdec[i], border_w[i])),
            ref_h: [0, 1, 2].map(|i| padded(rh[i], ydec[i], border_h[i])),
            border_w,
            border_h,
            dst_w,
            dst_h,
        }
    }

    /// One allocation of the search: its size and the texts of C's `CHECK_MEM_ERROR`.
    pub(super) struct AllocSpec {
        pub bytes: usize,
        pub zeroed: bool,
        pub line: u32,
        pub func: &'static core::ffi::CStr,
        pub debug_msg: &'static core::ffi::CStr,
        pub release_msg: &'static core::ffi::CStr,
    }

    pub(super) fn alloc_slot_spec(slot: AllocSlot, fbs: usize) -> AllocSpec {
        let blocks = |size: usize| fbs.checked_mul(size).expect("cdef search buffer size");
        match slot {
            AllocSlot::CtxIfNull => AllocSpec {
                bytes: size_of::<CdefSearchCtx>(),
                zeroed: true,
                line: 893,
                func: c"av1_cdef_search",
                debug_msg: c"Failed to allocate cpi->cdef_search_ctx at %s:%d",
                release_msg: c"Failed to allocate cpi->cdef_search_ctx",
            },
            AllocSlot::SbIndex => AllocSpec {
                bytes: blocks(size_of::<i32>()),
                zeroed: false,
                line: 660,
                func: c"cdef_alloc_data",
                debug_msg: c"Failed to allocate cdef_search_ctx->sb_index at %s:%d",
                release_msg: c"Failed to allocate cdef_search_ctx->sb_index",
            },
            AllocSlot::Mse0 => AllocSpec {
                bytes: blocks(size_of::<[u64; 64]>()),
                zeroed: false,
                line: 663,
                func: c"cdef_alloc_data",
                debug_msg: c"Failed to allocate cdef_search_ctx->mse[0] at %s:%d",
                release_msg: c"Failed to allocate cdef_search_ctx->mse[0]",
            },
            AllocSlot::Mse1 => AllocSpec {
                bytes: blocks(size_of::<[u64; 64]>()),
                zeroed: false,
                line: 665,
                func: c"cdef_alloc_data",
                debug_msg: c"Failed to allocate cdef_search_ctx->mse[1] at %s:%d",
                release_msg: c"Failed to allocate cdef_search_ctx->mse[1]",
            },
        }
    }
}

mod raw_cdef {
    use super::core_impl::{
        AllocSlot, BlockOp as B, CdefBlockMeta, CdefBlockOps, CdefSearchOps, SearchOp as S,
    };
    use super::*;

    pub(super) struct RawCdefBlockOps {
        meta: CdefBlockMeta,
        xdec: [i32; 3],
        ydec: [i32; 3],
        bsize: [i32; 3],
        damping: i32,
        coeff_shift: i32,
        plane: [macroblockd_plane; 3],
        ref_buffer: [*mut u8; 3],
        ref_stride: [i32; 3],
        ref_w: [i32; 3],
        ref_h: [i32; 3],
        border_w: [i32; 3],
        border_h: [i32; 3],
        dst_w: [i32; 3],
        dst_h: [i32; 3],
        copy_fn: copy_fn_t,
        compute_cdef_dist_fn: compute_cdef_dist_t,
    }

    impl RawCdefBlockOps {
        // SAFETY: caller guarantees `c` is initialized by `av1_cdef_search`; this reads
        // only immutable per-frame fields (never forming `&*c` while worker dispatch mutates
        // `sb_count`), `ref_0` and `plane[0..num_planes].dst` point to valid frame buffers
        // matching `use_highbitdepth` (with `border >> dec` readable border padding on both),
        // and `copy_fn` / `compute_cdef_dist_fn` match `use_highbitdepth`.
        pub(super) unsafe fn new(c: *const CdefSearchCtx, mi_stride: i32) -> Self {
            let (r, pl, xdec, ydec) = ((*c).ref_0, (*c).plane, (*c).xdec, (*c).ydec);
            let (rb, rs, rw, rh, border) = (
                &raw const (*r).c2rust_unnamed_4.c2rust_unnamed,
                &raw const (*r).c2rust_unnamed_3.c2rust_unnamed,
                &raw const (*r).c2rust_unnamed.c2rust_unnamed,
                &raw const (*r).c2rust_unnamed_0.c2rust_unnamed,
                (*r).border,
            );
            let meta = core_impl::make_block_meta(
                (*c).use_highbitdepth,
                (*c).num_planes,
                (*c).total_strengths,
                (*c).pick_method,
                (*c).nhfb,
                (*c).nvfb,
                mi_stride,
                (*c).mi_wide_l2,
                (*c).mi_high_l2,
                &pl,
            );
            let (rw, rh) = (
                [(*rw).y_width, (*rw).uv_width, (*rw).uv_width],
                [(*rh).y_height, (*rh).uv_height, (*rh).uv_height],
            );
            let b = core_impl::plane_bounds(xdec, ydec, border, rw, rh, &pl);
            Self {
                meta,
                xdec,
                ydec,
                bsize: (*c).bsize,
                damping: (*c).damping,
                coeff_shift: (*c).coeff_shift,
                plane: pl,
                ref_buffer: [(*rb).y_buffer, (*rb).u_buffer, (*rb).v_buffer],
                ref_stride: [(*rs).y_stride, (*rs).uv_stride, (*rs).uv_stride],
                ref_w: b.ref_w,
                ref_h: b.ref_h,
                border_w: b.border_w,
                border_h: b.border_h,
                dst_w: b.dst_w,
                dst_h: b.dst_h,
                copy_fn: (*c).copy_fn,
                compute_cdef_dist_fn: (*c).compute_cdef_dist_fn,
            }
        }

        #[inline]
        pub(super) fn meta(&self) -> &CdefBlockMeta {
            &self.meta
        }
    }

    impl CdefBlockOps for RawCdefBlockOps {
        fn exec(&mut self, op: B<'_>) -> u64 {
            const ORIG: usize = (CDEF_VBORDER * CDEF_BSTRIDE + CDEF_HBORDER) as usize;
            const TSTR: i32 = 1 << MAX_SB_SIZE_LOG2;
            let np = (self.meta.num_planes as usize).min(3);
            let check_rect = |r: i32, c: i32, h: i32, w: i32, max_h: i32, max_w: i32, st: i32| {
                assert!(r >= 0 && c >= 0 && h >= 0 && w >= 0 && st >= 0);
                assert!(r.checked_add(h).is_some_and(|e| e <= max_h));
                assert!(c.checked_add(w).is_some_and(|e| e <= max_w && e <= st));
                let _ = (r as isize)
                    .checked_mul(st as isize)
                    .and_then(|v| v.checked_add(c as isize))
                    .expect("plane offset overflow");
            };
            enum Call {
                Copy(copy_fn_t, *mut u16, *mut u8, i32, i32, i32, i32, i32),
                Sse(*const u8, i32, *const u8, i32, i32, i32),
                Filter(
                    *mut u8,
                    *mut u16,
                    i32,
                    *mut u16,
                    i32,
                    i32,
                    *mut [i32; 16],
                    *mut i32,
                    *mut [i32; 16],
                    i32,
                    *mut cdef_list,
                    i32,
                    i32,
                    i32,
                    i32,
                    i32,
                    Option<(
                        compute_cdef_dist_t,
                        *mut core::ffi::c_void,
                        i32,
                        BLOCK_SIZE,
                        i32,
                        i32,
                    )>,
                ),
            }
            let call = match op {
                B::CopyPlane(pl, ib, yo, xo, r, c, ys, xs) => {
                    assert!(pl < np && ib.len() >= 19008);
                    let pd = self.plane[pl];
                    assert!(!pd.dst.buf.is_null());
                    assert!((0..=CDEF_VBORDER).contains(&yo) && (0..=CDEF_HBORDER).contains(&xo));
                    assert!(ys >= 0 && xs >= 0 && xs <= CDEF_BSTRIDE);
                    let off = ORIG
                        .checked_sub(
                            (yo as usize)
                                .checked_mul(CDEF_BSTRIDE as usize)
                                .and_then(|v| v.checked_add(xo as usize))
                                .expect("inbuf origin"),
                        )
                        .expect("inbuf origin");
                    if ys > 0 && xs > 0 {
                        let end = (ys as usize - 1)
                            .checked_mul(CDEF_BSTRIDE as usize)
                            .and_then(|v| v.checked_add(off))
                            .and_then(|v| v.checked_add(xs as usize))
                            .expect("inbuf overflow");
                        assert!(end <= ib.len());
                    }
                    let sr = r.checked_sub(yo).expect("copy row underflow");
                    let sc = c.checked_sub(xo).expect("copy col underflow");
                    let max_h = self.dst_h[pl].saturating_add(self.border_h[pl]);
                    let max_w = self.dst_w[pl]
                        .saturating_add(self.border_w[pl])
                        .min(pd.dst.stride);
                    check_rect(sr, sc, ys, xs, max_h, max_w, pd.dst.stride);
                    Call::Copy(
                        self.copy_fn,
                        ib.as_mut_ptr().wrapping_add(off),
                        pd.dst.buf,
                        sr,
                        sc,
                        pd.dst.stride,
                        ys,
                        xs,
                    )
                }
                B::SseRefDst(pl, r, c, w, h) => {
                    assert!(
                        !self.meta.use_highbitdepth && pl < np && !self.ref_buffer[pl].is_null(),
                        "SseRefDst requires 8-bit context and valid ref plane"
                    );
                    let (pd, rs) = (self.plane[pl], self.ref_stride[pl]);
                    assert!(!pd.dst.buf.is_null());
                    check_rect(r, c, h, w, self.ref_h[pl], self.ref_w[pl], rs);
                    check_rect(r, c, h, w, self.dst_h[pl], self.dst_w[pl], pd.dst.stride);
                    Call::Sse(
                        self.ref_buffer[pl].wrapping_offset(r as isize * rs as isize + c as isize),
                        rs,
                        pd.dst
                            .buf
                            .wrapping_offset(r as isize * pd.dst.stride as isize + c as isize),
                        pd.dst.stride,
                        w,
                        h,
                    )
                }
                B::SseRefTmp8(pl, rr, rc, t8, toff, w, h) => {
                    assert!(
                        !self.meta.use_highbitdepth
                            && pl < np
                            && !self.ref_buffer[pl].is_null()
                            && t8.len() >= 16384,
                        "SseRefTmp8 requires 8-bit context, valid ref plane, and 16384-byte tmp8"
                    );
                    assert!(w >= 0 && h >= 0 && w <= TSTR && h <= TSTR && toff <= t8.len());
                    if w > 0 && h > 0 {
                        let end = (h as usize - 1)
                            .checked_mul(TSTR as usize)
                            .and_then(|v| v.checked_add(toff))
                            .and_then(|v| v.checked_add(w as usize))
                            .expect("tmp8 offset overflow");
                        assert!(end <= t8.len());
                    }
                    let rs = self.ref_stride[pl];
                    check_rect(rr, rc, h, w, self.ref_h[pl], self.ref_w[pl], rs);
                    Call::Sse(
                        self.ref_buffer[pl]
                            .wrapping_offset(rr as isize * rs as isize + rc as isize),
                        rs,
                        t8.as_ptr().wrapping_add(toff),
                        TSTR,
                        w,
                        h,
                    )
                }
                B::Filter(pl, t8, t16, ib, dir, di, var, dl, ps, sa, r, c) => {
                    assert!(
                        pl < np
                            && ib.len() >= 19008
                            && t8.as_ref().is_none_or(|b| b.len() >= 16384)
                            && t16.as_ref().is_none_or(|b| b.len() >= 16384)
                            && dl.len() <= 256
                            && (0..=1).contains(&self.xdec[pl])
                            && (0..=1).contains(&self.ydec[pl])
                            && ps >= 0
                            && sa >= 0
                    );
                    let bs = self.bsize[pl] as BLOCK_SIZE;
                    assert!(
                        bs == BLOCK_4X4 || bs == BLOCK_4X8 || bs == BLOCK_8X4 || bs == BLOCK_8X8
                    );
                    let (bw_l2, bh_l2) = (3 - self.xdec[pl], 3 - self.ydec[pl]);
                    let hbd = t16.is_some();
                    assert_eq!(
                        hbd, self.meta.use_highbitdepth,
                        "Filter output buffer bit depth must match context"
                    );
                    if !hbd {
                        assert!(
                            ps != 0 || sa != 0,
                            "8-bit CDEF Filter requires non-zero primary or secondary strength"
                        );
                    } else {
                        assert!(!self.ref_buffer[pl].is_null() && r >= 0 && c >= 0);
                    }
                    for e in dl {
                        let (bx, by) = (i32::from(e.bx), i32::from(e.by));
                        assert!((0..16).contains(&bx) && (0..16).contains(&by));
                        if *di != 0 {
                            assert!(
                                (0..8).contains(&dir[by as usize][bx as usize]),
                                "dir entry out of 0..8 when dirinit != 0"
                            );
                        }
                        let (xw, yh) = ((bx + 1) << bw_l2, (by + 1) << bh_l2);
                        assert!(xw <= 128 && yh <= 128);
                        if hbd {
                            check_rect(
                                r.checked_add(by << bh_l2).expect("filter row"),
                                c.checked_add(bx << bw_l2).expect("filter col"),
                                1 << bh_l2,
                                1 << bw_l2,
                                self.ref_h[pl],
                                self.ref_w[pl],
                                self.ref_stride[pl],
                            );
                        }
                    }
                    let (p8, p16, st) = match (t8, t16) {
                        (Some(b), None) => (b.as_mut_ptr(), core::ptr::null_mut(), TSTR),
                        (None, Some(b)) => (
                            core::ptr::null_mut(),
                            b.as_mut_ptr().cast::<u16>(),
                            CDEF_BSTRIDE,
                        ),
                        _ => panic!("Filter requires exactly one output buffer"),
                    };
                    let dist = hbd.then_some((
                        self.compute_cdef_dist_fn,
                        self.ref_buffer[pl].cast(),
                        self.ref_stride[pl],
                        bs,
                        r,
                        c,
                    ));
                    Call::Filter(
                        p8,
                        p16,
                        st,
                        ib.as_ptr().wrapping_add(ORIG).cast_mut(),
                        self.xdec[pl],
                        self.ydec[pl],
                        dir.as_mut_ptr(),
                        di,
                        var.as_mut_ptr(),
                        pl as i32,
                        dl.as_ptr().cast_mut(),
                        dl.len() as i32,
                        ps,
                        sa,
                        self.damping,
                        self.coeff_shift,
                        dist,
                    )
                }
            };
            // SAFETY: `pl < np`, bit-depth compatibility, non-null plane pointers, slice lengths
            // (including `toff + (h - 1) * TSTR + w`), `dlist` coordinates, `dir` entries when
            // `dirinit != 0`, `bsize`, and plane rects against stored dimensions/strides are
            // checked above; buffer allocations, `dst` border padding, and function pointers
            // follow `RawCdefBlockOps::new`.
            unsafe {
                match call {
                    Call::Copy(f, dst, sb, r, c, ss, ys, xs) => {
                        f.expect("non-null")(dst, CDEF_BSTRIDE, sb, r, c, ss, ys, xs);
                        0
                    }
                    Call::Sse(a, sa, b, sb, w, h) => {
                        aom_sse.expect("non-null")(a, sa, b, sb, w, h) as u64
                    }
                    Call::Filter(
                        p8,
                        p16,
                        st,
                        inp,
                        xd,
                        yd,
                        d,
                        di,
                        v,
                        pl,
                        dl,
                        dn,
                        ps,
                        sa,
                        dm,
                        cs,
                        dist,
                    ) => {
                        av1_cdef_filter_fb(
                            p8, p16, st, inp, xd, yd, d, di, v, pl, dl, dn, ps, sa, dm, cs,
                        );
                        dist.map_or(0, |(f, rb, rs, bs, r, c)| {
                            f.expect("non-null")(rb, rs, p16, dl, dn, bs, cs, r, c)
                        })
                    }
                }
            }
        }
    }

    pub(super) struct RawCdefSearchOps {
        cpi: *mut AV1_COMP,
        nvfb: i32,
        nhfb: i32,
        fbs: usize,
        num_planes: i32,
        ctx_planes: i32,
        num_workers: i32,
        has_workers: bool,
        has_ctx: bool,
        ctx_inited: bool,
        has_sb_index: bool,
        has_mse0: bool,
        has_mse1: bool,
        blocks_ran: bool,
    }

    impl RawCdefSearchOps {
        // SAFETY: caller guarantees `cpi` is valid and exclusively accessible on the main
        // thread with initialized `common.seq_params`, `common.cur_frame`, `common.error`
        // (active `setjmp`), `source`, `ppi`, and valid `mt_info` worker pool state when
        // `mt_info.num_workers > 1`.
        pub(super) unsafe fn new(cpi: *mut AV1_COMP) -> Self {
            let cm = &raw const (*cpi).common;
            let (nvfb, nhfb, fbs) =
                core_impl::cdef_grid((*cm).mi_params.mi_rows, (*cm).mi_params.mi_cols);
            let num_planes = if !(*cm).seq_params.is_null() {
                av1_num_planes(cm)
            } else {
                0
            };
            let num_workers = (*cpi).mt_info.num_workers;
            let has_workers =
                !(*cpi).mt_info.workers.is_null() && !(*cpi).mt_info.tile_thr_data.is_null();
            Self {
                cpi,
                nvfb,
                nhfb,
                fbs,
                num_planes,
                ctx_planes: 0,
                num_workers,
                has_workers,
                has_ctx: !(*cpi).cdef_search_ctx.is_null(),
                ctx_inited: false,
                has_sb_index: false,
                has_mse0: false,
                has_mse1: false,
                blocks_ran: false,
            }
        }
    }

    impl CdefSearchOps for RawCdefSearchOps {
        fn exec(&mut self, op: S<'_>) {
            enum After<'a> {
                None,
                Plan(
                    &'a mut Option<core_impl::CdefSearchPlanInfo>,
                    core_impl::CdefPlanInputs,
                ),
                Init(
                    &'a mut CdefSearchCtx,
                    i32,
                    i32,
                    u32,
                    bool,
                    i32,
                    CDEF_PICK_METHOD,
                    i32,
                    &'a [macroblockd_plane; 3],
                ),
                Allocated(AllocSlot),
                Deallocated,
            }
            let cpi = self.cpi;
            match &op {
                S::Alloc(AllocSlot::CtxIfNull) => {}
                S::Alloc(AllocSlot::SbIndex) => {
                    assert!(self.has_ctx && !self.has_sb_index, "invalid SbIndex alloc");
                }
                S::Alloc(AllocSlot::Mse0) => {
                    assert!(self.has_ctx && !self.has_mse0, "invalid Mse0 alloc");
                }
                S::Alloc(AllocSlot::Mse1) => {
                    assert!(self.has_ctx && !self.has_mse1, "invalid Mse1 alloc");
                }
                S::InitCtx(_, np) => {
                    assert!(
                        self.has_ctx && *np >= 1 && *np <= self.num_planes,
                        "cdef InitCtx state or num_planes invalid"
                    );
                }
                S::RunMt => {
                    assert!(
                        self.ctx_inited
                            && self.has_sb_index
                            && self.has_mse0
                            && self.has_mse1
                            && !self.blocks_ran
                            && self.num_workers > 1
                            && self.has_workers,
                        "cdef RunMt requires initialized search buffers and >1 active workers"
                    );
                }
                S::SelectAndDealloc(a) => {
                    assert!(
                        self.ctx_inited
                            && self.has_sb_index
                            && self.has_mse0
                            && self.has_mse1
                            && a.num_planes >= 1
                            && a.num_planes <= self.ctx_planes
                            && a.num_planes <= self.num_planes,
                        "cdef SelectAndDealloc state or num_planes invalid"
                    );
                }
                S::CalcBlock(fbr, fbc, _) => {
                    assert!(
                        self.ctx_inited
                            && self.has_sb_index
                            && self.has_mse0
                            && self.has_mse1
                            && (0..self.nvfb).contains(fbr)
                            && (0..self.nhfb).contains(fbc),
                        "cdef CalcBlock state or coordinates out of bounds"
                    );
                }
                S::ReadPlan(_) | S::Disable | S::PickFromQp(_, _, _) => {}
            }
            let fbs = self.fbs;
            let spec = match &op {
                S::Alloc(slot) => Some(core_impl::alloc_slot_spec(*slot, fbs)),
                _ => None,
            };
            // SAFETY: `cpi` is exclusively accessible on the main thread per `RawCdefSearchOps::new`;
            // allocation/init state and block coordinates are validated above before dereference.
            let after = unsafe {
                let (cm, mut after) = (&raw mut (*cpi).common, After::None);
                let err = (*cm).error;
                match op {
                    S::ReadPlan(out) => {
                        after = After::Plan(
                            out,
                            core_impl::make_plan_inputs(
                                &(*cpi).oxcf,
                                &(*cpi).rc,
                                &(*cpi).sf,
                                &(*cm).quant_params,
                                &(*cm).mi_params,
                                core_impl::PlanFrameState {
                                    non_reference_frame: (*(*cpi).ppi).rtc_ref.non_reference_frame,
                                    num_workers: (*cpi).mt_info.num_workers,
                                    rdmult: (*cpi).td.mb.rdmult,
                                    pyramid_level: (*cm).current_frame.pyramid_level,
                                    num_planes: av1_num_planes(cm),
                                },
                            ),
                        );
                    }
                    S::Disable => core_impl::disable_cdef_info(&mut (*cm).cdef_info),
                    S::PickFromQp(s, sc, nu) => av1_pick_cdef_from_qp(cm, s, sc, nu),
                    S::Alloc(slot) => {
                        let a = spec.expect("cdef alloc spec");
                        if !matches!(slot, AllocSlot::CtxIfNull) || (*cpi).cdef_search_ctx.is_null()
                        {
                            c_assert!(
                                (*err).setjmp != 0,
                                c"((cm)->error)->setjmp",
                                c"upstream/aom/av1/encoder/pickcdef.c",
                                a.line,
                                a.func
                            );
                            let p = if a.zeroed {
                                aom_calloc(1, a.bytes)
                            } else {
                                aom_malloc(a.bytes)
                            };
                            if p.is_null() {
                                if cfg!(debug_assertions) {
                                    aom_internal_error(
                                        err,
                                        AOM_CODEC_MEM_ERROR,
                                        a.debug_msg.as_ptr(),
                                        c"upstream/aom/av1/encoder/pickcdef.c".as_ptr(),
                                        a.line as i32,
                                    );
                                } else {
                                    aom_internal_error(
                                        err,
                                        AOM_CODEC_MEM_ERROR,
                                        a.release_msg.as_ptr(),
                                    );
                                }
                            }
                            let ctx = (*cpi).cdef_search_ctx;
                            match slot {
                                AllocSlot::CtxIfNull => (*cpi).cdef_search_ctx = p.cast(),
                                AllocSlot::SbIndex => {
                                    ((*ctx).sb_index, (*ctx).sb_count) = (p.cast(), 0);
                                }
                                AllocSlot::Mse0 => (*ctx).mse[0] = p.cast(),
                                AllocSlot::Mse1 => (*ctx).mse[1] = p.cast(),
                            }
                        }
                        after = After::Allocated(slot);
                    }
                    S::InitCtx(pm, np) => {
                        let (ctx, seq) = ((*cpi).cdef_search_ctx, &*(*cm).seq_params);
                        let hbd = seq.use_highbitdepth != 0;
                        av1_setup_dst_planes(
                            (*cpi).td.mb.e_mbd.plane.as_mut_ptr(),
                            seq.sb_size,
                            &raw mut (*(*cm).cur_frame).buf,
                            0,
                            0,
                            0,
                            np,
                        );
                        ((*ctx).mi_params, (*ctx).ref_0) =
                            (&raw mut (*cm).mi_params, (*cpi).source);
                        (*ctx).copy_fn = Some(if hbd {
                            av1_cdef_copy_sb8_16_highbd
                        } else {
                            av1_cdef_copy_sb8_16_lowbd
                        });
                        (*ctx).compute_cdef_dist_fn = Some(if hbd {
                            compute_cdef_dist_highbd
                        } else {
                            compute_cdef_dist
                        });
                        self.ctx_inited = true;
                        self.ctx_planes = np;
                        after = After::Init(
                            &mut *ctx,
                            (*cm).mi_params.mi_rows,
                            (*cm).mi_params.mi_cols,
                            seq.bit_depth,
                            hbd,
                            (*cm).quant_params.base_qindex,
                            pm,
                            np,
                            &(*cpi).td.mb.e_mbd.plane,
                        );
                    }
                    S::RunMt => {
                        let ctx = (*cpi).cdef_search_ctx;
                        assert_eq!((*ctx).sb_count, 0, "RunMt requires sb_count == 0");
                        self.blocks_ran = true;
                        av1_cdef_mse_calc_frame_mt(cpi);
                    }
                    S::CalcBlock(fbr, fbc, acm) => {
                        let ctx = (*cpi).cdef_search_ctx;
                        self.blocks_ran = true;
                        if cdef_sb_skip((*ctx).mi_params, fbr, fbc) == 0 {
                            let sc = (*ctx).sb_count;
                            assert!((sc as usize) < fbs, "cdef sb_count overflow");
                            av1_cdef_mse_calc_block(ctx, err, fbr, fbc, sc, acm);
                            (*ctx).sb_count += 1;
                        }
                    }
                    S::SelectAndDealloc(a) => {
                        let (ctx, base) = ((*cpi).cdef_search_ctx, (*cm).mi_params.mi_grid_base);
                        let sc = (*ctx).sb_count as usize;
                        assert!(sc <= fbs);
                        let mse0 = if sc > 0 {
                            core::slice::from_raw_parts((*ctx).mse[0], sc)
                        } else {
                            &[]
                        };
                        let mse1 = (a.num_planes > 1).then(|| {
                            if sc > 0 {
                                core::slice::from_raw_parts((*ctx).mse[1], sc)
                            } else {
                                &[]
                            }
                        });
                        let sbi = if sc > 0 {
                            core::slice::from_raw_parts((*ctx).sb_index, sc)
                        } else {
                            &[]
                        };
                        select_cdef_strengths_rd(
                            &mut (*cm).cdef_info,
                            mse0,
                            mse1,
                            a.pick_method,
                            a.rdmult,
                            a.adapt,
                            a.cq_level,
                            a.zero_low,
                            a.pyramid_level,
                            a.acm,
                            a.damping,
                            |i, s| (**base.offset(sbi[i] as isize)).set_cdef_strength(s),
                        );
                        av1_cdef_dealloc_data(ctx);
                        after = After::Deallocated;
                    }
                }
                after
            };
            match after {
                After::None => {}
                After::Plan(out, inp) => {
                    *out = Some(core_impl::build_cdef_search_plan(&inp));
                }
                After::Init(ctx, mr, mc, bd, hbd, bq, pm, np, pl) => {
                    core_impl::init_cdef_search_ctx_fields(ctx, mr, mc, bd, hbd, bq, pm, np, pl);
                }
                After::Allocated(AllocSlot::CtxIfNull) => self.has_ctx = true,
                After::Allocated(AllocSlot::SbIndex) => {
                    (self.has_sb_index, self.blocks_ran) = (true, false);
                }
                After::Allocated(AllocSlot::Mse0) => self.has_mse0 = true,
                After::Allocated(AllocSlot::Mse1) => self.has_mse1 = true,
                After::Deallocated => {
                    (self.ctx_inited, self.ctx_planes) = (false, 0);
                    (self.has_sb_index, self.has_mse0, self.has_mse1) = (false, false, false);
                    self.blocks_ran = false;
                }
            }
        }
    }
}

// SAFETY: `mp` must point to a valid `CommonModeInfoParams` whose `mi_grid_base`
// covers `[mr..mr + maxr) x [mc..mc + maxc)` with non-null `MB_MODE_INFO` pointers.
#[inline]
pub(crate) unsafe extern "C-unwind" fn sb_all_skip(
    mp: *const CommonModeInfoParams,
    mr: i32,
    mc: i32,
) -> i32 {
    let (maxr, maxc, st, base) = (
        ((*mp).mi_rows - mr).min(16),
        ((*mp).mi_cols - mc).min(16),
        (*mp).mi_stride as isize,
        (*mp).mi_grid_base,
    );
    for r in 0..maxr.max(0) {
        if core::slice::from_raw_parts(
            base.offset((mr + r) as isize * st + mc as isize),
            maxc.max(0) as usize,
        )
        .iter()
        .any(|&m| (*m).skip_txfm == 0)
        {
            return 0;
        }
    }
    1
}

// SAFETY: `mp` must point to a valid `CommonModeInfoParams` whose `mi_grid_base`
// covers superblock `(fbr, fbc)` with valid `MB_MODE_INFO` pointers.
#[inline]
pub(crate) unsafe extern "C-unwind" fn cdef_sb_skip(
    mp: *const CommonModeInfoParams,
    fbr: i32,
    fbc: i32,
) -> i32 {
    let (mr, mc) = (fbr * MI_SIZE_64X64, fbc * MI_SIZE_64X64);
    let mbmi = *(*mp)
        .mi_grid_base
        .offset(mr as isize * (*mp).mi_stride as isize + mc as isize);
    i32::from(sb_all_skip(mp, mr, mc) != 0 || cdef_sb_skip_by_bsize((*mbmi).bsize, fbr, fbc))
}

// SAFETY: `dst` must be a valid HBD (`CONVERT_TO_SHORTPTR`-encoded) plane at `ds`
// covering `dlist[0..n]` relative to `(r, c)`; `src` must hold `n` contiguous blocks.
unsafe extern "C-unwind" fn compute_cdef_dist_highbd(
    dst: *mut core::ffi::c_void,
    ds: i32,
    src: *mut u16,
    dlist: *mut cdef_list,
    n: i32,
    bs: BLOCK_SIZE,
    cs: i32,
    r: i32,
    c: i32,
) -> u64 {
    let dl = if n > 0 {
        core::slice::from_raw_parts(dlist, n as usize)
    } else {
        &[]
    };
    let (dsi, db, f) = (
        ds as isize,
        CONVERT_TO_SHORTPTR(dst as *const u8).offset(r as isize * ds as isize + c as isize),
        aom_mse_wxh_16bit_highbd.expect("non-null"),
    );
    core_impl::compute_cdef_dist_highbd_safe(dl, bs, cs, |by, bx, so, ss, w, h| {
        f(
            db.offset(by as isize * dsi + bx as isize),
            ds,
            src.add(so),
            ss,
            w,
            h,
        )
    })
}

// SAFETY: `dst` must point to a valid 8-bit plane at `ds` covering `dlist[0..n]`
// relative to `(r, c)`; `src` must hold `n` contiguous blocks.
unsafe extern "C-unwind" fn compute_cdef_dist(
    dst: *mut core::ffi::c_void,
    ds: i32,
    src: *mut u16,
    dlist: *mut cdef_list,
    n: i32,
    bs: BLOCK_SIZE,
    cs: i32,
    r: i32,
    c: i32,
) -> u64 {
    let dl = if n > 0 {
        core::slice::from_raw_parts(dlist, n as usize)
    } else {
        &[]
    };
    let (dsi, db, f16, fw) = (
        ds as isize,
        (dst as *mut u8).offset(r as isize * ds as isize + c as isize),
        aom_mse_16xh_16bit.expect("non-null"),
        aom_mse_wxh_16bit.expect("non-null"),
    );
    core_impl::compute_cdef_dist_safe(dl, bs, cs, |dual, by, bx, so, ss, w, h| {
        let (dt, st) = (db.offset(by as isize * dsi + bx as isize), src.add(so));
        if dual {
            f16(dt, ds, st, w, h)
        } else {
            fw(dt, ds, st, ss, w, h)
        }
    })
}

// SAFETY: `ctx` must be initialized by `av1_cdef_search`; may run concurrently on
// worker threads with distinct `sb_count`, reading only immutable fields of `ctx`
// and writing exclusively to slot `sb_count` of `mse[0]`, `mse[1]`, and `sb_index`.
pub unsafe extern "C-unwind" fn av1_cdef_mse_calc_block(
    ctx: *mut CdefSearchCtx,
    _err: *mut aom_internal_error_info,
    fbr: i32,
    fbc: i32,
    sb_count: i32,
    acm: i32,
) {
    let mp = (*ctx).mi_params;
    let (mc, mr, ms) = ((*mp).mi_cols, (*mp).mi_rows, (*mp).mi_stride);
    let mbmi = *(*mp)
        .mi_grid_base
        .offset((MI_SIZE_64X64 * fbr) as isize * ms as isize + (MI_SIZE_64X64 * fbc) as isize);
    let geom = core_impl::compute_block_geom(mc, mr, fbr, fbc, (*mbmi).bsize);
    let mut dlist = [MaybeUninit::<cdef_list>::uninit(); 1024];
    let n = av1_cdef_compute_sb_list(
        mp,
        fbr * MI_SIZE_64X64,
        fbc * MI_SIZE_64X64,
        dlist.as_mut_ptr().cast(),
        geom.bs,
    );
    let dl = if n > 0 {
        core::slice::from_raw_parts(dlist.as_ptr().cast(), n as usize)
    } else {
        &[]
    };
    let mut ops = raw_cdef::RawCdefBlockOps::new(ctx, ms);
    let meta = *ops.meta();
    let (m0, m1) = (
        &mut *(*ctx).mse[0].offset(sb_count as isize).cast(),
        &mut *(*ctx).mse[1].offset(sb_count as isize).cast(),
    );
    *(*ctx).sb_index.offset(sb_count as isize) =
        core_impl::cdef_mse_calc_block_safe(&mut ops, &meta, geom, dl, fbr, fbc, acm, m0, m1);
}

// SAFETY: `ctx` may be null or point to a valid `CdefSearchCtx` whose `mse[0]`,
// `mse[1]`, and `sb_index` were allocated by `aom_malloc` or are null.
pub unsafe extern "C-unwind" fn av1_cdef_dealloc_data(ctx: *mut CdefSearchCtx) {
    if !ctx.is_null() {
        aom_free((*ctx).mse[0].cast());
        aom_free((*ctx).mse[1].cast());
        aom_free((*ctx).sb_index.cast());
        ((*ctx).mse[0], (*ctx).mse[1], (*ctx).sb_index) = (
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        );
    }
}

// SAFETY: `cm` must point to a valid `AV1_COMMON` with valid `seq_params` and,
// if `mi_params.mi_grid_base` is non-null and `skip == 0`, valid superblock
// `MB_MODE_INFO` pointers for `nvfb x nhfb`.
pub unsafe extern "C-unwind" fn av1_pick_cdef_from_qp(
    cm: *mut AV1_COMMON,
    skip: i32,
    sc: i32,
    no_uv: bool,
) {
    let (bd, bq) = (
        (*(*cm).seq_params).bit_depth as i32,
        (*cm).quant_params.base_qindex,
    );
    let q = (av1_ac_quant_QTX(bq, 0, bd as aom_bit_depth_t) as i32) >> (bd - 8);
    let pred = predict_cdef_from_qp(
        q,
        bq,
        sc != 0,
        frame_is_intra_only(cm) != 0,
        skip != 0,
        no_uv,
    );
    let (mp, base) = (&(*cm).mi_params, (*cm).mi_params.mi_grid_base);
    if !core_impl::apply_qp_prediction(&mut (*cm).cdef_info, pred, skip) || base.is_null() {
        return;
    }
    let (nv, nh, st) = (
        (mp.mi_rows + 15) / 16,
        (mp.mi_cols + 15) / 16,
        mp.mi_stride as isize,
    );
    for r in 0..nv {
        let rb = base.offset((MI_SIZE_64X64 * r) as isize * st);
        for c in 0..nh {
            (**rb.offset((MI_SIZE_64X64 * c) as isize)).set_cdef_strength(0);
        }
    }
}

// SAFETY: `cpi` must point to a valid, initialized `AV1_COMP` instance with
// valid `common.seq_params`, `common.cur_frame`, `common.error` (with active
// `setjmp`), `source`, and `ppi`.
pub unsafe extern "C-unwind" fn av1_cdef_search(cpi: *mut AV1_COMP) {
    let mut ops = raw_cdef::RawCdefSearchOps::new(cpi);
    core_impl::cdef_search_safe(&mut ops);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cdef_filter_strengths_cover_all_pick_methods() {
        assert_eq!(get_cdef_filter_strengths_safe(CDEF_FULL_SEARCH, 0), (0, 0));
        assert_eq!(
            get_cdef_filter_strengths_safe(CDEF_FULL_SEARCH, 63),
            (15, 3)
        );
        assert_eq!(
            get_cdef_filter_strengths_safe(CDEF_FAST_SEARCH_LVL1, 7 * 4 + 2),
            (13, 2)
        );
        assert_eq!(
            get_cdef_filter_strengths_safe(CDEF_FAST_SEARCH_LVL2, 4 * 4 + 1),
            (14, 1)
        );
        assert_eq!(
            get_cdef_filter_strengths_safe(CDEF_FAST_SEARCH_LVL3, 4 * 2 + 1),
            (14, 2)
        );
        assert_eq!(
            get_cdef_filter_strengths_safe(CDEF_FAST_SEARCH_LVL4, 1 * 2 + 1),
            (11, 2)
        );
        assert_eq!(
            get_cdef_filter_strengths_safe(CDEF_FAST_SEARCH_LVL5, 1),
            (5, 0)
        );
    }

    #[test]
    fn joint_strength_search_picks_lowest_mse_strengths() {
        let mut mse0 = [[1000_u64; 64]; 4];
        let mut mse1 = [[1000_u64; 64]; 4];
        // SB 0 and 1 prefer strength 3 (luma) and 5 (chroma); SB 2 and 3 prefer 7 and 2.
        for sb in 0..2 {
            mse0[sb][3] = 10;
            mse1[sb][5] = 20;
        }
        for sb in 2..4 {
            mse0[sb][7] = 15;
            mse1[sb][2] = 25;
        }

        let mut lev0 = [0_i32; 16];
        let tot1 = joint_strength_search_safe(&mut lev0, 2, &mse0, CDEF_FULL_SEARCH);
        assert_eq!(tot1, 10 + 10 + 15 + 15);
        assert!(lev0[..2].contains(&3) && lev0[..2].contains(&7));

        let mut dlev0 = [0_i32; 16];
        let mut dlev1 = [0_i32; 16];
        let tot_dual = joint_strength_search_dual_safe(
            &mut dlev0,
            &mut dlev1,
            2,
            &mse0,
            &mse1,
            CDEF_FULL_SEARCH,
        );
        assert_eq!(tot_dual, (10 + 20) * 2 + (15 + 25) * 2);
    }

    #[test]
    fn dlist_run_helpers_and_border_fills_work() {
        let dlist = [
            cdef_list { by: 0, bx: 0 },
            cdef_list { by: 0, bx: 1 },
            cdef_list { by: 0, bx: 2 },
            cdef_list { by: 0, bx: 3 },
            cdef_list { by: 1, bx: 0 },
        ];
        assert!(is_dual_or_quad_applicable_safe(&dlist, 8, 0, 0));
        assert!(is_dual_or_quad_applicable_safe(&dlist, 4, 0, 0));
        assert!(!is_dual_or_quad_applicable_safe(&dlist, 8, 3, 3));
        assert_eq!(get_error_calc_width_in_filt_units_safe(&dlist, 0, 0, 0), 4);
        assert_eq!(get_error_calc_width_in_filt_units_safe(&dlist, 2, 0, 0), 2);
        assert_eq!(get_error_calc_width_in_filt_units_safe(&dlist, 0, 1, 0), 1);

        let mut inbuf = [42_u16; 19008];
        fill_borders_for_fbs_on_frame_boundary_safe(&mut inbuf, 16, 16, true, true, true, true);
        let stride = CDEF_BSTRIDE as usize;
        let hb = CDEF_HBORDER as usize;
        let vb = CDEF_VBORDER as usize;
        // Top-left corner border filled with CDEF_VERY_LARGE
        assert_eq!(inbuf[0], CDEF_VERY_LARGE as u16);
        // Interior pixel untouched
        assert_eq!(inbuf[vb * stride + hb], 42);
        // Right border filled
        assert_eq!(inbuf[vb * stride + hb + 16], CDEF_VERY_LARGE as u16);
        // Bottom border filled
        assert_eq!(inbuf[(vb + 16) * stride + hb], CDEF_VERY_LARGE as u16);
    }

    #[test]
    fn qp_prediction_and_rd_selection_cover_modes() {
        let p_intra = predict_cdef_from_qp(200, 128, false, true, false, false);
        assert_eq!(p_intra.cdef_bits, 0);
        assert_eq!(p_intra.nb_cdef_strengths, 1);
        assert_eq!(p_intra.cdef_damping, 5);

        let p_screen = predict_cdef_from_qp(200, 128, true, false, true, true);
        assert_eq!(p_screen.cdef_bits, 1);
        assert_eq!(p_screen.nb_cdef_strengths, 2);
        assert_eq!(p_screen.cdef_uv_strengths_0, 0);

        let mut mse0 = [[500_u64; 64]; 2];
        mse0[0][0] = 500;
        mse0[0][3] = 100;
        mse0[1][0] = 500;
        mse0[1][3] = 120;
        let mut cdef_info: CdefInfo = unsafe { core::mem::zeroed() };
        let mut sb_str = [0_i8; 2];
        select_cdef_strengths_rd(
            &mut cdef_info,
            &mse0,
            None,
            CDEF_FAST_SEARCH_LVL3,
            100,
            false,
            128,
            false,
            0,
            0,
            5,
            |i, s| sb_str[i] = s,
        );
        assert_eq!(cdef_info.cdef_damping, 5);
        assert!(cdef_info.nb_cdef_strengths >= 1);
        assert_eq!(sb_str, [0, 0]);
    }

    #[test]
    fn sb_skip_checks_grid_and_128x128_rules() {
        let mut mbmi_skip: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        mbmi_skip.skip_txfm = 1;
        mbmi_skip.bsize = BLOCK_64X64;
        let mut mbmi_noskip: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        mbmi_noskip.skip_txfm = 0;
        mbmi_noskip.bsize = BLOCK_128X128;

        let mut grid = [&raw mut mbmi_skip; 32 * 32];
        let mut mi_params = CommonModeInfoParams {
            mi_rows: 32,
            mi_cols: 32,
            mi_stride: 32,
            mi_grid_base: grid.as_mut_ptr(),
            ..unsafe { core::mem::zeroed() }
        };
        assert_eq!(unsafe { sb_all_skip(&mi_params, 0, 0) }, 1);
        assert_eq!(unsafe { cdef_sb_skip(&mi_params, 0, 0) }, 1);

        // Non-skip 128x128 block: (0,0) is not skipped, odd (0,1) is skipped
        grid[0] = &raw mut mbmi_noskip;
        grid[16] = &raw mut mbmi_noskip;
        mi_params.mi_grid_base = grid.as_mut_ptr();
        assert_eq!(unsafe { cdef_sb_skip(&mi_params, 0, 0) }, 0);
        assert_eq!(unsafe { cdef_sb_skip(&mi_params, 0, 1) }, 1);
    }

    #[cfg(miri)]
    unsafe extern "C-unwind" fn test_copy_sb8_16(
        dst: *mut u16,
        dstride: i32,
        src: *const u8,
        src_voffset: i32,
        src_hoffset: i32,
        sstride: i32,
        vsize: i32,
        hsize: i32,
    ) {
        for r in 0..vsize as isize {
            let s_row = core::slice::from_raw_parts(
                src.offset((src_voffset as isize + r) * sstride as isize + src_hoffset as isize),
                hsize as usize,
            );
            let d_row = core::slice::from_raw_parts_mut(
                dst.offset(r * dstride as isize).cast::<MaybeUninit<u16>>(),
                hsize as usize,
            );
            for (d, &s) in d_row.iter_mut().zip(s_row.iter()) {
                d.write(u16::from(s));
            }
        }
    }

    #[test]
    fn cdef_mse_calc_block_preserves_inbuf_provenance_across_planes() {
        crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd();
        crate::av1::common::av1_rtcd::av1_rtcd();

        // Single 64x64 superblock on all four frame boundaries with 2 planes
        // (4:2:0) so `av1_cdef_mse_calc_block` runs `copy_fn` +
        // `fill_borders_for_fbs_on_frame_boundary_safe` on plane 0 and then
        // reuses `in_0` on plane 1.
        let mut mbmi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        mbmi.bsize = BLOCK_64X64;
        mbmi.skip_txfm = 0;
        let mut grid = [&raw mut mbmi; 16 * 16];
        let mut mi_params = CommonModeInfoParams {
            mi_rows: 16,
            mi_cols: 16,
            mi_stride: 16,
            mi_grid_base: grid.as_mut_ptr(),
            ..unsafe { core::mem::zeroed() }
        };

        let mut ref_y = vec![100_u8; 64 * 64];
        let mut dst_y = vec![102_u8; 64 * 64];
        let mut ref_u = vec![50_u8; 32 * 32];
        let mut dst_u = vec![53_u8; 32 * 32];

        let mut ref_buf: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        ref_buf.c2rust_unnamed.c2rust_unnamed.y_width = 64;
        ref_buf.c2rust_unnamed.c2rust_unnamed.uv_width = 32;
        ref_buf.c2rust_unnamed_0.c2rust_unnamed.y_height = 64;
        ref_buf.c2rust_unnamed_0.c2rust_unnamed.uv_height = 32;
        ref_buf.c2rust_unnamed_4.c2rust_unnamed.y_buffer = ref_y.as_mut_ptr();
        ref_buf.c2rust_unnamed_4.c2rust_unnamed.u_buffer = ref_u.as_mut_ptr();
        ref_buf.c2rust_unnamed_3.c2rust_unnamed.y_stride = 64;
        ref_buf.c2rust_unnamed_3.c2rust_unnamed.uv_stride = 32;

        let mut mse0 = [MaybeUninit::<[u64; 64]>::uninit(); 1];
        let mut mse1 = [MaybeUninit::<[u64; 64]>::uninit(); 1];
        let mut sb_index = [0_i32; 1];

        let mut ctx: CdefSearchCtx = unsafe { core::mem::zeroed() };
        ctx.mi_params = &raw mut mi_params;
        ctx.ref_0 = &ref_buf;
        ctx.nvfb = 1;
        ctx.nhfb = 1;
        ctx.num_planes = 2;
        ctx.total_strengths = 1;
        ctx.pick_method = CDEF_FAST_SEARCH_LVL5 as i32;
        ctx.use_highbitdepth = false;
        ctx.xdec = [0, 1, 1];
        ctx.ydec = [0, 1, 1];
        ctx.bsize = [BLOCK_8X8 as i32, BLOCK_4X4 as i32, BLOCK_4X4 as i32];
        ctx.mi_wide_l2 = [MI_SIZE_LOG2, MI_SIZE_LOG2 - 1, MI_SIZE_LOG2 - 1];
        ctx.mi_high_l2 = [MI_SIZE_LOG2, MI_SIZE_LOG2 - 1, MI_SIZE_LOG2 - 1];
        ctx.plane[0].dst.buf = dst_y.as_mut_ptr();
        ctx.plane[0].dst.width = 64;
        ctx.plane[0].dst.height = 64;
        ctx.plane[0].dst.stride = 64;
        ctx.plane[0].subsampling_x = 0;
        ctx.plane[0].subsampling_y = 0;
        ctx.plane[1].dst.buf = dst_u.as_mut_ptr();
        ctx.plane[1].dst.width = 32;
        ctx.plane[1].dst.height = 32;
        ctx.plane[1].dst.stride = 32;
        ctx.plane[1].subsampling_x = 1;
        ctx.plane[1].subsampling_y = 1;
        #[cfg(miri)]
        {
            ctx.copy_fn = Some(test_copy_sb8_16);
        }
        #[cfg(not(miri))]
        {
            ctx.copy_fn = Some(av1_cdef_copy_sb8_16_lowbd);
        }
        ctx.mse = [
            mse0.as_mut_ptr().cast::<[u64; 64]>(),
            mse1.as_mut_ptr().cast::<[u64; 64]>(),
        ];
        ctx.sb_index = sb_index.as_mut_ptr();

        unsafe {
            av1_cdef_mse_calc_block(&mut ctx, core::ptr::null_mut(), 0, 0, 0, 0);
        }

        let got_mse0 = unsafe { mse0[0].assume_init() };
        let got_mse1 = unsafe { mse1[0].assume_init() };
        // 64x64 * (102 - 100)^2 = 16384; 32x32 * (53 - 50)^2 = 9216
        assert_eq!(got_mse0[0], 64 * 64 * 4);
        assert_eq!(got_mse1[0], 32 * 32 * 9);
        assert!(got_mse0[1..].iter().all(|&v| v == 0));
        assert!(got_mse1[1..].iter().all(|&v| v == 0));
        assert_eq!(sb_index[0], 0);
    }

    #[test]
    fn raw_cdef_adapters_reject_oob_and_unallocated_ops_miri_clean() {
        use core_impl::{BlockOp, CdefBlockOps, CdefSearchOps, SearchOp};

        let mut ref_y = vec![0_u8; 16 * 16];
        let mut dst_y = vec![0_u8; 16 * 16];
        let mut ref_buf: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        ref_buf.c2rust_unnamed.c2rust_unnamed.y_width = 16;
        ref_buf.c2rust_unnamed_0.c2rust_unnamed.y_height = 16;
        ref_buf.c2rust_unnamed_3.c2rust_unnamed.y_stride = 16;
        ref_buf.c2rust_unnamed_4.c2rust_unnamed.y_buffer = ref_y.as_mut_ptr();

        let mut ctx: CdefSearchCtx = unsafe { core::mem::zeroed() };
        ctx.ref_0 = &ref_buf;
        ctx.num_planes = 1;
        ctx.nvfb = 1;
        ctx.nhfb = 1;
        ctx.bsize = [BLOCK_8X8 as i32; 3];
        ctx.plane[0].dst.buf = dst_y.as_mut_ptr();
        ctx.plane[0].dst.width = 16;
        ctx.plane[0].dst.height = 16;
        ctx.plane[0].dst.stride = 16;

        let mut block_ops = unsafe { raw_cdef::RawCdefBlockOps::new(&ctx, 16) };
        let tmp8 = [0_u8; 16384];
        // Probe: SseRefTmp8 with toff near end of tmp8 (toff < len, but toff + (h-1)*128 + w > len).
        let p1 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            block_ops.exec(BlockOp::SseRefTmp8(0, 0, 0, &tmp8, 16380, 8, 8));
        }));
        assert!(p1.is_err());

        // Probe: SseRefDst past plane dimensions.
        let p2 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            block_ops.exec(BlockOp::SseRefDst(0, 12, 12, 8, 8));
        }));
        assert!(p2.is_err());

        // A source frame whose size is not a multiple of 8 is read up to the next multiple of 8 if
        // the border has these samples.
        ref_buf.c2rust_unnamed.c2rust_unnamed.y_width = 12;
        ref_buf.c2rust_unnamed_0.c2rust_unnamed.y_height = 11;
        for (border, is_readable) in [(4, false), (5, true), (32, true)] {
            ref_buf.border = border;
            ctx.ref_0 = &ref_buf;
            let mut ops = unsafe { raw_cdef::RawCdefBlockOps::new(&ctx, 16) };
            let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ops.exec(BlockOp::SseRefDst(0, 8, 8, 8, 8));
            }));
            assert_eq!(read.is_ok(), is_readable, "border {border}");
        }
        ref_buf.border = 0;
        ref_buf.c2rust_unnamed.c2rust_unnamed.y_width = 16;
        ref_buf.c2rust_unnamed_0.c2rust_unnamed.y_height = 16;
        ctx.ref_0 = &ref_buf;

        // Round 2 Probe 1 + Round 3 Probe A: 8-bit Filter with t8 only and both strengths == 0,
        // invalid dir when dirinit != 0, and initialized `&[u16]` inbuf.
        let mut t8_out = [0_u8; 16384];
        let inbuf = [0_u16; 19008];
        let mut dir = [[0_i32; 16]; 16];
        let mut var = [[0_i32; 16]; 16];
        let mut dirinit = 0_i32;
        let dlist = [cdef_list { by: 0, bx: 0 }];
        let r2_p1 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            block_ops.exec(BlockOp::Filter(
                0,
                Some(&mut t8_out),
                None,
                &inbuf,
                &mut dir,
                &mut dirinit,
                &mut var,
                &dlist,
                0,
                0,
                0,
                0,
            ));
        }));
        assert!(r2_p1.is_err());
        dir[0][0] = 99;
        dirinit = 1;
        let r2_p1_dir = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            block_ops.exec(BlockOp::Filter(
                0,
                Some(&mut t8_out),
                None,
                &inbuf,
                &mut dir,
                &mut dirinit,
                &mut var,
                &dlist,
                1,
                0,
                0,
                0,
            ));
        }));
        assert!(r2_p1_dir.is_err());

        // Round 2 Probe 2: SseRefDst on high-bitdepth context.
        let mut hbd_ctx = ctx;
        hbd_ctx.use_highbitdepth = true;
        let mut hbd_ops = unsafe { raw_cdef::RawCdefBlockOps::new(&hbd_ctx, 16) };
        let r2_p2 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            hbd_ops.exec(BlockOp::SseRefDst(0, 0, 0, 8, 8));
        }));
        assert!(r2_p2.is_err());

        // Probe: RawCdefSearchOps::CalcBlock before Alloc.
        let mut cpi: Box<AV1_COMP> = unsafe { Box::new_zeroed().assume_init() };
        let mut seq: Box<SequenceHeader> = unsafe { Box::new_zeroed().assume_init() };
        seq.monochrome = 1;
        cpi.common.seq_params = &raw mut *seq;
        cpi.common.mi_params.mi_rows = 16;
        cpi.common.mi_params.mi_cols = 16;
        let mut search_ops = unsafe { raw_cdef::RawCdefSearchOps::new(&raw mut *cpi) };
        let p3 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            search_ops.exec(SearchOp::CalcBlock(0, 0, 0));
        }));
        assert!(p3.is_err());

        // Round 2 Probe 13 + Round 3 Probes B & C: RunMt with num_workers <= 1, RunMt after CalcBlock,
        // and SelectAndDealloc { num_planes: 3 } after InitCtx(_, 1) on a 3-plane color frame.
        let mut err_info: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err_info.setjmp = 1;
        cpi.common.error = &raw mut err_info;
        let mut cur_frame: Box<RefCntBuffer> = unsafe { Box::new_zeroed().assume_init() };
        cpi.common.cur_frame = &raw mut *cur_frame;
        cpi.source = (&raw const ref_buf).cast_mut();
        let mut mbmi_skip: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        mbmi_skip.skip_txfm = 1;
        mbmi_skip.bsize = BLOCK_64X64;
        let mut grid = [&raw mut mbmi_skip; 16 * 16];
        cpi.common.mi_params.mi_stride = 16;
        cpi.common.mi_params.mi_grid_base = grid.as_mut_ptr();
        // Color frame (3 planes), single-threaded (num_workers = 1, workers = null).
        seq.monochrome = 0;
        cpi.mt_info.num_workers = 1;
        let mut search_ops2 = unsafe { raw_cdef::RawCdefSearchOps::new(&raw mut *cpi) };
        search_ops2.exec(SearchOp::Alloc(core_impl::AllocSlot::CtxIfNull));
        search_ops2.exec(SearchOp::InitCtx(CDEF_FAST_SEARCH_LVL5, 1));
        search_ops2.exec(SearchOp::Alloc(core_impl::AllocSlot::SbIndex));
        search_ops2.exec(SearchOp::Alloc(core_impl::AllocSlot::Mse0));
        search_ops2.exec(SearchOp::Alloc(core_impl::AllocSlot::Mse1));
        // Double Alloc(Mse0) must panic cleanly without leaking/overwriting.
        let r2_double = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            search_ops2.exec(SearchOp::Alloc(core_impl::AllocSlot::Mse0));
        }));
        assert!(r2_double.is_err());
        // Round 3 Probe C: RunMt before CalcBlock must panic when num_workers <= 1 / workers null.
        let r3_pc = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            search_ops2.exec(SearchOp::RunMt);
        }));
        assert!(r3_pc.is_err());
        // Round 3 Probe B: SelectAndDealloc { num_planes: 3 } after InitCtx(_, 1) on color frame must panic.
        let r3_pb = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            search_ops2.exec(SearchOp::SelectAndDealloc(core_impl::CdefSelectArgs {
                pick_method: CDEF_FAST_SEARCH_LVL5,
                rdmult: 100,
                adapt: false,
                cq_level: 100,
                zero_low: false,
                pyramid_level: 0,
                acm: 0,
                damping: 4,
                num_planes: 3,
            }));
        }));
        assert!(r3_pb.is_err());
        // Round 2 Probe 13: CalcBlock(0,0,0) then RunMt must also panic cleanly.
        search_ops2.exec(SearchOp::CalcBlock(0, 0, 0));
        let r2_p13 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            search_ops2.exec(SearchOp::RunMt);
        }));
        assert!(r2_p13.is_err());
        // Clean up allocated search buffers + cdef_search_ctx so Miri sees 0 leaks.
        unsafe {
            av1_cdef_dealloc_data(cpi.cdef_search_ctx);
            aom_free(cpi.cdef_search_ctx.cast());
            cpi.cdef_search_ctx = core::ptr::null_mut();
        }
    }
}
