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
use crate::av1::common::blockd::get_plane_block_size;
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

#[derive(Copy, Clone)]
struct CdefBlockParams {
    use_highbitdepth: bool,
    xdec: [i32; 3],
    ydec: [i32; 3],
    bsize: [i32; 3],
    damping: i32,
    compute_cdef_dist_fn: compute_cdef_dist_t,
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
fn fill_rect_maybe_uninit(
    buf: &mut [MaybeUninit<u16>],
    offset: usize,
    stride: usize,
    height: usize,
    width: usize,
    val: u16,
) {
    let fill = MaybeUninit::new(val);
    for r in 0..height {
        let start = offset + r * stride;
        buf[start..start + width].fill(fill);
    }
}

#[inline]
pub(crate) fn fill_borders_for_fbs_on_frame_boundary_safe(
    inbuf: &mut [MaybeUninit<u16>],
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
        fill_rect_maybe_uninit(inbuf, offset, stride, vborder, hfilt_size, val);
    }
    if is_bottom || is_left {
        let offset = (vfilt_size + vborder) * stride;
        fill_rect_maybe_uninit(inbuf, offset, stride, vborder, hborder, val);
    }
    if is_bottom || is_right {
        let offset = (vfilt_size + vborder) * stride + hfilt_size + hborder;
        fill_rect_maybe_uninit(inbuf, offset, stride, vborder, hborder, val);
    }
    if is_top {
        fill_rect_maybe_uninit(inbuf, hborder, stride, vborder, hfilt_size, val);
    }
    if is_top || is_left {
        fill_rect_maybe_uninit(inbuf, 0, stride, vborder, hborder, val);
    }
    if is_top || is_right {
        let offset = hfilt_size + hborder;
        fill_rect_maybe_uninit(inbuf, offset, stride, vborder, hborder, val);
    }
    if is_left {
        let offset = vborder * stride;
        fill_rect_maybe_uninit(inbuf, offset, stride, vfilt_size, hborder, val);
    }
    if is_right {
        let offset = vborder * stride + hfilt_size + hborder;
        fill_rect_maybe_uninit(inbuf, offset, stride, vfilt_size, hborder, val);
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

// SAFETY: `mi_params` must point to a valid `CommonModeInfoParams` whose
// `mi_grid_base` covers `[mi_row..mi_row + maxr) x [mi_col..mi_col + maxc)`
// with non-null `MB_MODE_INFO` pointers.
#[inline]
pub(crate) unsafe extern "C-unwind" fn sb_all_skip(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mi_rows = (*mi_params).mi_rows;
    let mi_cols = (*mi_params).mi_cols;
    let maxr = (mi_rows - mi_row).min(64 >> 2);
    let maxc = (mi_cols - mi_col).min(64 >> 2);
    if maxr <= 0 || maxc <= 0 {
        return 1;
    }
    let stride = (*mi_params).mi_stride as isize;
    let base = (*mi_params).mi_grid_base;
    for r in 0..maxr {
        let row_ptr = base.offset((mi_row + r) as isize * stride + mi_col as isize);
        let row = core::slice::from_raw_parts(row_ptr, maxc as usize);
        for &mbmi in row {
            if (*mbmi).skip_txfm == 0 {
                return 0;
            }
        }
    }
    1
}

// SAFETY: `mi_params` must point to a valid `CommonModeInfoParams` whose
// `mi_grid_base` covers superblock `(fbr, fbc)` with valid `MB_MODE_INFO` pointers.
#[inline]
pub(crate) unsafe extern "C-unwind" fn cdef_sb_skip(
    mi_params: *const CommonModeInfoParams,
    fbr: i32,
    fbc: i32,
) -> i32 {
    let mi_row = fbr * MI_SIZE_64X64;
    let mi_col = fbc * MI_SIZE_64X64;
    let mbmi = *(*mi_params)
        .mi_grid_base
        .offset(mi_row as isize * (*mi_params).mi_stride as isize + mi_col as isize);
    if sb_all_skip(mi_params, mi_row, mi_col) != 0 {
        return 1;
    }
    i32::from(cdef_sb_skip_by_bsize((*mbmi).bsize, fbr, fbc))
}

// SAFETY: `dst` must be a valid high-bitdepth (`CONVERT_TO_SHORTPTR`-encoded)
// plane pointer with stride `dstride` covering every block in `dlist[0..cdef_count]`
// relative to `(row, col)`; `src` must hold `cdef_count` contiguous blocks of
// size `1 << (width_log2 + height_log2)`.
unsafe extern "C-unwind" fn compute_cdef_dist_highbd(
    dst: *mut core::ffi::c_void,
    dstride: i32,
    src: *mut u16,
    dlist: *mut cdef_list,
    cdef_count: i32,
    bsize: BLOCK_SIZE,
    coeff_shift: i32,
    row: i32,
    col: i32,
) -> u64 {
    c_assert!(
        bsize == BLOCK_4X4 || bsize == BLOCK_4X8 || bsize == BLOCK_8X4 || bsize == BLOCK_8X8,
        c"bsize == BLOCK_4X4 || bsize == BLOCK_4X8 || bsize == BLOCK_8X4 || bsize == BLOCK_8X8",
        c"upstream/aom/av1/encoder/pickcdef.c",
        242,
        c"compute_cdef_dist_highbd"
    );
    if cdef_count <= 0 {
        return 0;
    }
    let dst16 = CONVERT_TO_SHORTPTR(dst as *const u8);
    let dstride_isize = dstride as isize;
    let dst_buff = dst16.offset(row as isize * dstride_isize + col as isize);
    let params = src_params_for_bsize(bsize);
    let dlist_slice = core::slice::from_raw_parts(dlist, cdef_count as usize);
    let mse_fn = aom_mse_wxh_16bit_highbd.expect("non-null function pointer");
    let block_shift = params.height_log2 + params.width_log2;

    let mut sum = 0_u64;
    for (bi, entry) in dlist_slice.iter().enumerate() {
        let by = i32::from(entry.by);
        let bx = i32::from(entry.bx);
        let dst_ptr = dst_buff.offset(
            (by << params.height_log2) as isize * dstride_isize
                + (bx << params.width_log2) as isize,
        );
        let src_ptr = src.offset((bi << block_shift) as isize);
        sum = sum.wrapping_add(mse_fn(
            dst_ptr,
            dstride,
            src_ptr,
            params.src_stride,
            params.width,
            params.height,
        ));
    }
    sum >> (2 * coeff_shift)
}

// SAFETY: `dst` must point to a valid 8-bit plane buffer with stride `dstride`
// covering every block in `dlist[0..cdef_count]` relative to `(row, col)`;
// `src` must hold `cdef_count` contiguous blocks of size `1 << (width_log2 + height_log2)`.
unsafe extern "C-unwind" fn compute_cdef_dist(
    dst: *mut core::ffi::c_void,
    dstride: i32,
    src: *mut u16,
    dlist: *mut cdef_list,
    cdef_count: i32,
    bsize: BLOCK_SIZE,
    coeff_shift: i32,
    row: i32,
    col: i32,
) -> u64 {
    c_assert!(
        bsize == BLOCK_4X4 || bsize == BLOCK_4X8 || bsize == BLOCK_8X4 || bsize == BLOCK_8X8,
        c"bsize == BLOCK_4X4 || bsize == BLOCK_4X8 || bsize == BLOCK_8X4 || bsize == BLOCK_8X8",
        c"upstream/aom/av1/encoder/pickcdef.c",
        281,
        c"compute_cdef_dist"
    );
    if cdef_count <= 0 {
        return 0;
    }
    let dst8 = dst as *mut u8;
    let dstride_isize = dstride as isize;
    let dst_buff = dst8.offset(row as isize * dstride_isize + col as isize);
    let params = src_params_for_bsize(bsize);
    let dlist_slice = core::slice::from_raw_parts(dlist, cdef_count as usize);
    let mse16_fn = aom_mse_16xh_16bit.expect("non-null function pointer");
    let mse_wxh_fn = aom_mse_wxh_16bit.expect("non-null function pointer");
    let num_blks = (16 / params.width) as usize;
    let block_shift = params.height_log2 + params.width_log2;

    let mut sum = 0_u64;
    let mut bi = 0_usize;
    let mut iter = 0_usize;
    while bi < dlist_slice.len() {
        let by = i32::from(dlist_slice[bi].by);
        let bx = i32::from(dlist_slice[bi].bx);
        let src_tmp = src.offset((bi << block_shift) as isize);
        let dst_tmp = dst_buff.offset(
            (by << params.height_log2) as isize * dstride_isize
                + (bx << params.width_log2) as isize,
        );
        if is_dual_or_quad_applicable_safe(dlist_slice, params.width, bi, iter) {
            sum = sum.wrapping_add(mse16_fn(
                dst_tmp,
                dstride,
                src_tmp,
                params.width,
                params.height,
            ));
            iter += num_blks;
            bi += num_blks;
        } else {
            sum = sum.wrapping_add(mse_wxh_fn(
                dst_tmp,
                dstride,
                src_tmp,
                params.src_stride,
                params.width,
                params.height,
            ));
            iter += 1;
            bi += 1;
        }
    }
    sum >> (2 * coeff_shift)
}

// SAFETY: `dlist` must contain `cdef_count` initialized entries; `in_0`,
// `ref_buffer`, and `pd.dst.buf` must be valid for the superblock region
// at `(row, col)` with their respective strides; `dir`/`var`/`dirinit` are
// per-thread stack buffers owned by the caller.
#[inline]
#[allow(clippy::too_many_arguments)]
unsafe fn get_filt_error(
    params: &CdefBlockParams,
    pd: &macroblockd_plane,
    dlist: &[cdef_list],
    dir: &mut [[i32; 16]; 16],
    dirinit: &mut i32,
    var: &mut [[i32; 16]; 16],
    in_0: *mut u16,
    ref_buffer: *mut u8,
    ref_stride: i32,
    row: i32,
    col: i32,
    pri_strength: i32,
    sec_strength: i32,
    pli: i32,
    coeff_shift: i32,
    bs: BLOCK_SIZE,
) -> u64 {
    let cdef_count = dlist.len() as i32;
    let plane_bsize = get_plane_block_size(bs, pd.subsampling_x, pd.subsampling_y);
    let bw_log2 = 3 - pd.subsampling_x;
    let bh_log2 = 3 - pd.subsampling_y;
    let sec_arg = sec_strength + i32::from(sec_strength == 3);
    let dlist_ptr = dlist.as_ptr() as *mut cdef_list;
    let mut curr_sse = 0_u64;

    if !params.use_highbitdepth {
        let sse_fn = aom_sse.expect("non-null function pointer");
        let plane_w = i32::from(block_size_wide[plane_bsize as usize]);
        let plane_h = i32::from(block_size_high[plane_bsize as usize]);
        let tot_blk_count = (plane_w * plane_h) >> (bw_log2 + bh_log2);
        let ref_stride_isize = ref_stride as isize;
        let dst_stride_isize = pd.dst.stride as isize;

        if cdef_count == tot_blk_count {
            let buf_offset = row as isize * ref_stride_isize + col as isize;
            let dst_offset = row as isize * dst_stride_isize + col as isize;
            if pri_strength == 0 && sec_strength == 0 {
                curr_sse = sse_fn(
                    ref_buffer.offset(buf_offset),
                    ref_stride,
                    pd.dst.buf.offset(dst_offset),
                    pd.dst.stride,
                    plane_w,
                    plane_h,
                ) as u64;
            } else {
                let mut tmp_dst8 = crate::platform::Aligned32([MaybeUninit::<u8>::uninit(); 16384]);
                av1_cdef_filter_fb(
                    tmp_dst8.0.as_mut_ptr().cast::<u8>(),
                    core::ptr::null_mut(),
                    1 << MAX_SB_SIZE_LOG2,
                    in_0,
                    params.xdec[pli as usize],
                    params.ydec[pli as usize],
                    dir.as_mut_ptr(),
                    dirinit,
                    var.as_mut_ptr(),
                    pli,
                    dlist_ptr,
                    cdef_count,
                    pri_strength,
                    sec_arg,
                    params.damping,
                    coeff_shift,
                );
                curr_sse = sse_fn(
                    ref_buffer.offset(buf_offset),
                    ref_stride,
                    tmp_dst8.0.as_ptr().cast::<u8>(),
                    1 << MAX_SB_SIZE_LOG2,
                    plane_w,
                    plane_h,
                ) as u64;
            }
        } else if pri_strength == 0 && sec_strength == 0 {
            let mut bi = 0_usize;
            while bi < dlist.len() {
                let by_pos = i32::from(dlist[bi].by) << bh_log2;
                let bx_pos = i32::from(dlist[bi].bx) << bw_log2;
                let buf_offset =
                    (row + by_pos) as isize * ref_stride_isize + (col + bx_pos) as isize;
                let dst_offset =
                    (row + by_pos) as isize * dst_stride_isize + (col + bx_pos) as isize;
                let num_units = get_error_calc_width_in_filt_units_safe(
                    dlist,
                    bi,
                    pd.subsampling_x,
                    pd.subsampling_y,
                );
                curr_sse = curr_sse.wrapping_add(sse_fn(
                    ref_buffer.offset(buf_offset),
                    ref_stride,
                    pd.dst.buf.offset(dst_offset),
                    pd.dst.stride,
                    (num_units as i32) * (1 << bw_log2),
                    1 << bh_log2,
                ) as u64);
                bi += num_units;
            }
        } else {
            let mut tmp_dst8 = crate::platform::Aligned32([MaybeUninit::<u8>::uninit(); 16384]);
            av1_cdef_filter_fb(
                tmp_dst8.0.as_mut_ptr().cast::<u8>(),
                core::ptr::null_mut(),
                1 << MAX_SB_SIZE_LOG2,
                in_0,
                params.xdec[pli as usize],
                params.ydec[pli as usize],
                dir.as_mut_ptr(),
                dirinit,
                var.as_mut_ptr(),
                pli,
                dlist_ptr,
                cdef_count,
                pri_strength,
                sec_arg,
                params.damping,
                coeff_shift,
            );
            let mut bi = 0_usize;
            while bi < dlist.len() {
                let by_pos = i32::from(dlist[bi].by) << bh_log2;
                let bx_pos = i32::from(dlist[bi].bx) << bw_log2;
                let buf_offset =
                    (row + by_pos) as isize * ref_stride_isize + (col + bx_pos) as isize;
                let tmp_offset = (by_pos as isize) * (1 << MAX_SB_SIZE_LOG2) + bx_pos as isize;
                let num_units = get_error_calc_width_in_filt_units_safe(
                    dlist,
                    bi,
                    pd.subsampling_x,
                    pd.subsampling_y,
                );
                curr_sse = curr_sse.wrapping_add(sse_fn(
                    ref_buffer.offset(buf_offset),
                    ref_stride,
                    tmp_dst8.0.as_ptr().cast::<u8>().offset(tmp_offset),
                    1 << MAX_SB_SIZE_LOG2,
                    (num_units as i32) * (1 << bw_log2),
                    1 << bh_log2,
                ) as u64);
                bi += num_units;
            }
        }
    } else {
        let mut tmp_dst = crate::platform::Aligned32([MaybeUninit::<u16>::uninit(); 16384]);
        av1_cdef_filter_fb(
            core::ptr::null_mut(),
            tmp_dst.0.as_mut_ptr().cast::<u16>(),
            CDEF_BSTRIDE,
            in_0,
            params.xdec[pli as usize],
            params.ydec[pli as usize],
            dir.as_mut_ptr(),
            dirinit,
            var.as_mut_ptr(),
            pli,
            dlist_ptr,
            cdef_count,
            pri_strength,
            sec_arg,
            params.damping,
            coeff_shift,
        );
        curr_sse = params
            .compute_cdef_dist_fn
            .expect("non-null function pointer")(
            ref_buffer.cast(),
            ref_stride,
            tmp_dst.0.as_mut_ptr().cast::<u16>(),
            dlist_ptr,
            cdef_count,
            params.bsize[pli as usize] as BLOCK_SIZE,
            coeff_shift,
            row,
            col,
        );
    }
    curr_sse
}

// SAFETY: `cdef_search_ctx` must be initialized by `cdef_params_init` and
// `cdef_alloc_data`; this function may run concurrently on worker threads with
// distinct `sb_count` values, so it only reads immutable fields of
// `cdef_search_ctx` (never forming `&*cdef_search_ctx` or `&mut *cdef_search_ctx`
// while another thread updates `cdef_search_ctx.sb_count`) and writes exclusively
// to slot `sb_count` of `mse[0]`, `mse[1]`, and `sb_index`. `inbuf_ptr` is
// derived once from `inbuf.0` and is never reborrowed through `&mut inbuf.0`
// while `in_0` is live.
pub unsafe extern "C-unwind" fn av1_cdef_mse_calc_block(
    cdef_search_ctx: *mut CdefSearchCtx,
    _error_info: *mut aom_internal_error_info,
    fbr: i32,
    fbc: i32,
    sb_count: i32,
    adaptive_cdef_mode: i32,
) {
    // Copy only the immutable per-frame fields; `cdef_search_ctx.sb_count` is
    // mutated concurrently by worker job dispatch in `ethread.rs`.
    let mi_params = (*cdef_search_ctx).mi_params;
    let ref_0 = (*cdef_search_ctx).ref_0;
    let coeff_shift = (*cdef_search_ctx).coeff_shift;
    let mi_wide_l2 = (*cdef_search_ctx).mi_wide_l2;
    let mi_high_l2 = (*cdef_search_ctx).mi_high_l2;
    let nhfb = (*cdef_search_ctx).nhfb;
    let nvfb = (*cdef_search_ctx).nvfb;
    let num_planes = (*cdef_search_ctx).num_planes;
    let total_strengths = (*cdef_search_ctx).total_strengths;
    let pick_method = (*cdef_search_ctx).pick_method as CDEF_PICK_METHOD;
    let copy_fn = (*cdef_search_ctx)
        .copy_fn
        .expect("non-null function pointer");
    let mse0_ptr = (*cdef_search_ctx).mse[0];
    let mse1_ptr = (*cdef_search_ctx).mse[1];
    let sb_index_ptr = (*cdef_search_ctx).sb_index;
    let block_params = CdefBlockParams {
        use_highbitdepth: (*cdef_search_ctx).use_highbitdepth,
        xdec: (*cdef_search_ctx).xdec,
        ydec: (*cdef_search_ctx).ydec,
        bsize: (*cdef_search_ctx).bsize,
        damping: (*cdef_search_ctx).damping,
        compute_cdef_dist_fn: (*cdef_search_ctx).compute_cdef_dist_fn,
    };

    let mut inbuf = crate::platform::Aligned32([MaybeUninit::<u16>::uninit(); 19008]);
    let mut dlist = [MaybeUninit::<cdef_list>::uninit(); 1024];
    let mut dir = [[0_i32; 16]; 16];
    let mut var = [[0_i32; 16]; 16];
    let inbuf_ptr = inbuf.0.as_mut_ptr();
    let in_0 = inbuf_ptr
        .cast::<u16>()
        .offset((CDEF_VBORDER * CDEF_BSTRIDE + CDEF_HBORDER) as isize);

    let mi_cols = (*mi_params).mi_cols;
    let mi_rows = (*mi_params).mi_rows;
    let mi_stride = (*mi_params).mi_stride;
    let mut nhb = (64 >> 2).min(mi_cols - (64 >> 2) * fbc);
    let mut nvb = (64 >> 2).min(mi_rows - (64 >> 2) * fbr);
    let mut hb_step = 1;
    let mut vb_step = 1;
    let mbmi = *(*mi_params).mi_grid_base.offset(
        (MI_SIZE_64X64 * fbr) as isize * mi_stride as isize + (MI_SIZE_64X64 * fbc) as isize,
    );
    let mbmi_bsize = (*mbmi).bsize;

    let ref_buffer = [
        (*ref_0).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*ref_0).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*ref_0).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
    ];
    let ref_stride = [
        (*ref_0).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*ref_0).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*ref_0).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];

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

    let cdef_count = av1_cdef_compute_sb_list(
        mi_params,
        fbr * MI_SIZE_64X64,
        fbc * MI_SIZE_64X64,
        dlist.as_mut_ptr().cast::<cdef_list>(),
        bs,
    );
    let dlist_slice = if cdef_count > 0 {
        core::slice::from_raw_parts(dlist.as_ptr().cast::<cdef_list>(), cdef_count as usize)
    } else {
        &[]
    };

    let is_left = fbc == 0;
    let is_right = fbc + hb_step == nhfb;
    let is_top = fbr == 0;
    let is_bottom = fbr + vb_step == nvfb;
    let yoff = CDEF_VBORDER * i32::from(!is_top);
    let xoff = CDEF_HBORDER * i32::from(!is_left);
    let mut dirinit = 0_i32;

    let mse0_slot = core::slice::from_raw_parts_mut(
        mse0_ptr
            .offset(sb_count as isize)
            .cast::<MaybeUninit<u64>>(),
        64,
    );
    let mse1_slot = core::slice::from_raw_parts_mut(
        mse1_ptr
            .offset(sb_count as isize)
            .cast::<MaybeUninit<u64>>(),
        64,
    );
    let total_str_usize = total_strengths as usize;

    for pli in 0..num_planes {
        if adaptive_cdef_mode > 0 && pli > 0 {
            let slot = if pli == 1 {
                &mut *mse1_slot
            } else {
                &mut *mse0_slot
            };
            slot[0].write(0);
            for cell in &mut slot[1..total_str_usize] {
                cell.write(1);
            }
            slot[total_str_usize..].fill(MaybeUninit::new(0));
            break;
        }
        let hfilt_size = nhb << mi_wide_l2[pli as usize];
        let vfilt_size = nvb << mi_high_l2[pli as usize];
        let ysize = vfilt_size + CDEF_VBORDER * i32::from(!is_bottom) + yoff;
        let xsize = hfilt_size + CDEF_HBORDER * i32::from(!is_right) + xoff;
        let row = (fbr * MI_SIZE_64X64) << mi_high_l2[pli as usize];
        let col = (fbc * MI_SIZE_64X64) << mi_wide_l2[pli as usize];
        let pd = (*cdef_search_ctx).plane[pli as usize];

        copy_fn(
            in_0.offset((-yoff * CDEF_BSTRIDE - xoff) as isize),
            CDEF_BSTRIDE,
            pd.dst.buf,
            row - yoff,
            col - xoff,
            pd.dst.stride,
            ysize,
            xsize,
        );
        fill_borders_for_fbs_on_frame_boundary_safe(
            core::slice::from_raw_parts_mut(inbuf_ptr, 19008),
            hfilt_size as usize,
            vfilt_size as usize,
            is_left,
            is_right,
            is_top,
            is_bottom,
        );

        for gi in 0..total_strengths {
            let (pri_strength, sec_strength) = get_cdef_filter_strengths_safe(pick_method, gi);
            let curr_mse = get_filt_error(
                &block_params,
                &pd,
                dlist_slice,
                &mut dir,
                &mut dirinit,
                &mut var,
                in_0,
                ref_buffer[pli as usize],
                ref_stride[pli as usize],
                row,
                col,
                pri_strength,
                sec_strength,
                pli,
                coeff_shift,
                bs,
            );
            if pli == 0 {
                mse0_slot[gi as usize].write(curr_mse);
            } else if pli == 1 {
                mse1_slot[gi as usize].write(curr_mse);
            } else {
                let prev = mse1_slot[gi as usize].assume_init();
                mse1_slot[gi as usize].write(prev.wrapping_add(curr_mse));
            }
        }
        if pli == 0 {
            mse0_slot[total_str_usize..].fill(MaybeUninit::new(0));
        } else if pli == 1 {
            mse1_slot[total_str_usize..].fill(MaybeUninit::new(0));
        }
    }

    *sb_index_ptr.offset(sb_count as isize) = MI_SIZE_64X64 * fbr * mi_stride + MI_SIZE_64X64 * fbc;
}

// SAFETY: `cdef_search_ctx` must be initialized by `cdef_params_init` and
// `cdef_alloc_data`; single-threaded path.
unsafe fn cdef_mse_calc_frame(
    cdef_search_ctx: *mut CdefSearchCtx,
    error_info: *mut aom_internal_error_info,
    adaptive_cdef_mode: i32,
) {
    let nvfb = (*cdef_search_ctx).nvfb;
    let nhfb = (*cdef_search_ctx).nhfb;
    let mi_params = (*cdef_search_ctx).mi_params;
    for fbr in 0..nvfb {
        for fbc in 0..nhfb {
            if cdef_sb_skip(mi_params, fbr, fbc) == 0 {
                let sb_count = (*cdef_search_ctx).sb_count;
                av1_cdef_mse_calc_block(
                    cdef_search_ctx,
                    error_info,
                    fbr,
                    fbc,
                    sb_count,
                    adaptive_cdef_mode,
                );
                (*cdef_search_ctx).sb_count += 1;
            }
        }
    }
}

// SAFETY: `cm` and `cdef_search_ctx` must be valid; `(*cm).error` must have an
// active `setjmp` target for fallible `aom_malloc` error reporting. Any partial
// allocations stored in `cdef_search_ctx` are freed by `av1_cdef_dealloc_data`.
unsafe fn cdef_alloc_data(cm: *mut AV1_COMMON, cdef_search_ctx: *mut CdefSearchCtx) {
    let nvfb = (*cdef_search_ctx).nvfb;
    let nhfb = (*cdef_search_ctx).nhfb;
    let total_fbs = (nvfb as usize).wrapping_mul(nhfb as usize);

    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/pickcdef.c",
        660,
        c"cdef_alloc_data"
    );
    (*cdef_search_ctx).sb_index =
        aom_malloc(total_fbs.wrapping_mul(core::mem::size_of::<i32>())).cast::<i32>();
    if (*cdef_search_ctx).sb_index.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->sb_index at %s:%d\0"
                    .as_ptr()
                    .cast(),
                b"upstream/aom/av1/encoder/pickcdef.c\0"
                    .as_ptr()
                    .cast::<core::ffi::c_char>(),
                660,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->sb_index\0"
                    .as_ptr()
                    .cast(),
            );
        }
    }
    (*cdef_search_ctx).sb_count = 0;

    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/pickcdef.c",
        663,
        c"cdef_alloc_data"
    );
    (*cdef_search_ctx).mse[0] =
        aom_malloc(core::mem::size_of::<[u64; 64]>().wrapping_mul(total_fbs)).cast::<[u64; 64]>();
    if (*cdef_search_ctx).mse[0].is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->mse[0] at %s:%d\0"
                    .as_ptr()
                    .cast(),
                b"upstream/aom/av1/encoder/pickcdef.c\0"
                    .as_ptr()
                    .cast::<core::ffi::c_char>(),
                663,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->mse[0]\0"
                    .as_ptr()
                    .cast(),
            );
        }
    }

    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/pickcdef.c",
        665,
        c"cdef_alloc_data"
    );
    (*cdef_search_ctx).mse[1] =
        aom_malloc(core::mem::size_of::<[u64; 64]>().wrapping_mul(total_fbs)).cast::<[u64; 64]>();
    if (*cdef_search_ctx).mse[1].is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->mse[1] at %s:%d\0"
                    .as_ptr()
                    .cast(),
                b"upstream/aom/av1/encoder/pickcdef.c\0"
                    .as_ptr()
                    .cast::<core::ffi::c_char>(),
                665,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->mse[1]\0"
                    .as_ptr()
                    .cast(),
            );
        }
    }
}

// SAFETY: `cdef_search_ctx` may be null or point to a valid `CdefSearchCtx`
// whose `mse[0]`, `mse[1]`, and `sb_index` pointers were allocated by `aom_malloc`
// or are null.
pub unsafe extern "C-unwind" fn av1_cdef_dealloc_data(cdef_search_ctx: *mut CdefSearchCtx) {
    if !cdef_search_ctx.is_null() {
        aom_free((*cdef_search_ctx).mse[0].cast());
        (*cdef_search_ctx).mse[0] = core::ptr::null_mut();
        aom_free((*cdef_search_ctx).mse[1].cast());
        (*cdef_search_ctx).mse[1] = core::ptr::null_mut();
        aom_free((*cdef_search_ctx).sb_index.cast());
        (*cdef_search_ctx).sb_index = core::ptr::null_mut();
    }
}

// SAFETY: `frame`, `ref_0`, `cm`, `xd`, and `cdef_search_ctx` must all point to
// valid, initialized structures with `(*cm).seq_params` non-null.
#[inline]
unsafe fn cdef_params_init(
    frame: *const YV12_BUFFER_CONFIG,
    ref_0: *const YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    cdef_search_ctx: *mut CdefSearchCtx,
    pick_method: CDEF_PICK_METHOD,
) {
    let mi_params = &raw mut (*cm).mi_params;
    let num_planes = av1_num_planes(cm);
    let seq = &*(*cm).seq_params;
    let ctx = &mut *cdef_search_ctx;

    ctx.mi_params = mi_params;
    ctx.ref_0 = ref_0;
    ctx.nvfb = ((*mi_params).mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    ctx.nhfb = ((*mi_params).mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    ctx.coeff_shift = (seq.bit_depth.wrapping_sub(8) as i32).max(0);
    ctx.damping = 3 + ((*cm).quant_params.base_qindex >> 6);
    ctx.total_strengths = nb_cdef_strengths[pick_method as usize];
    ctx.num_planes = num_planes;
    ctx.pick_method = pick_method as i32;
    ctx.sb_count = 0;
    ctx.use_highbitdepth = seq.use_highbitdepth != 0;

    av1_setup_dst_planes(
        (*xd).plane.as_mut_ptr(),
        seq.sb_size,
        frame,
        0,
        0,
        0,
        num_planes,
    );

    for pli in 0..num_planes as usize {
        let xd_plane = (*xd).plane[pli];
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

    if seq.use_highbitdepth != 0 {
        ctx.copy_fn = Some(av1_cdef_copy_sb8_16_highbd);
        ctx.compute_cdef_dist_fn = Some(compute_cdef_dist_highbd);
    } else {
        ctx.copy_fn = Some(av1_cdef_copy_sb8_16_lowbd);
        ctx.compute_cdef_dist_fn = Some(compute_cdef_dist);
    }
}

// SAFETY: `cm` must point to a valid `AV1_COMMON` with valid `seq_params` and,
// if `mi_params.mi_grid_base` is non-null and `skip_cdef == 0`, valid superblock
// `MB_MODE_INFO` pointers for `nvfb x nhfb`.
pub unsafe extern "C-unwind" fn av1_pick_cdef_from_qp(
    cm: *mut AV1_COMMON,
    skip_cdef: i32,
    is_screen_content: i32,
    avoid_uv_cdef: bool,
) {
    let bd = (*(*cm).seq_params).bit_depth as i32;
    let base_qindex = (*cm).quant_params.base_qindex;
    let q = (av1_ac_quant_QTX(base_qindex, 0, bd as aom_bit_depth_t) as i32) >> (bd - 8);
    let pred = predict_cdef_from_qp(
        q,
        base_qindex,
        is_screen_content != 0,
        frame_is_intra_only(cm) != 0,
        skip_cdef != 0,
        avoid_uv_cdef,
    );

    let cdef_info = &mut (*cm).cdef_info;
    cdef_info.cdef_bits = pred.cdef_bits;
    cdef_info.nb_cdef_strengths = pred.nb_cdef_strengths;
    cdef_info.cdef_damping = pred.cdef_damping;
    cdef_info.cdef_strengths[0] = pred.cdef_strengths_0;
    cdef_info.cdef_uv_strengths[0] = pred.cdef_uv_strengths_0;
    if skip_cdef != 0 {
        cdef_info.cdef_strengths[1] = 0;
        cdef_info.cdef_uv_strengths[1] = 0;
        return;
    }

    let mi_params = &(*cm).mi_params;
    let nvfb = (mi_params.mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let nhfb = (mi_params.mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let base = mi_params.mi_grid_base;
    if base.is_null() {
        return;
    }
    let stride = mi_params.mi_stride as isize;
    for r in 0..nvfb {
        let row_base = base.offset((MI_SIZE_64X64 * r) as isize * stride);
        for c in 0..nhfb {
            let current_mbmi = *row_base.offset((MI_SIZE_64X64 * c) as isize);
            (*current_mbmi).set_cdef_strength(0);
        }
    }
}

// SAFETY: `cpi` must point to a valid, initialized `AV1_COMP` instance with
// valid `common.seq_params`, `common.cur_frame`, `common.error` (with active
// `setjmp`), `source`, and `ppi`.
pub unsafe extern "C-unwind" fn av1_cdef_search(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let cdef_control = (*cpi).oxcf.tool_cfg.cdef_control;
    let rc_mode = (*cpi).oxcf.rc_cfg.mode;
    let apply_adaptive_cdef =
        cdef_control == CDEF_ADAPTIVE && (rc_mode == AOM_Q || rc_mode == AOM_CQ);
    c_assert!(
        cdef_control != CDEF_NONE,
        c"cdef_control != CDEF_NONE",
        c"upstream/aom/av1/encoder/pickcdef.c",
        845,
        c"av1_cdef_search"
    );

    if (cdef_control == CDEF_REFERENCE && (*(*cpi).ppi).rtc_ref.non_reference_frame != 0)
        || (apply_adaptive_cdef && (*cpi).oxcf.rc_cfg.cq_level <= 32)
    {
        let cdef_info = &mut (*cm).cdef_info;
        cdef_info.nb_cdef_strengths = 1;
        cdef_info.cdef_bits = 0;
        cdef_info.cdef_strengths[0] = 0;
        cdef_info.cdef_uv_strengths[0] = 0;
        return;
    }

    if (*cpi).rc.rtc_external_ratectrl != 0 {
        av1_pick_cdef_from_qp(cm, 0, 0, false);
        return;
    }

    let pick_method = (*cpi).sf.lpf_sf.cdef_pick_method;
    if pick_method == CDEF_PICK_FROM_Q {
        let q_thresh = (*cpi)
            .sf
            .rt_sf
            .screen_content_cdef_filter_qindex_thresh
            .max((*cpi).rc.best_quality + 5);
        let use_screen_content_model = i32::from(
            (*cm).quant_params.base_qindex > q_thresh
                && (*cpi).oxcf.tune_cfg.content == AOM_CONTENT_SCREEN,
        );
        av1_pick_cdef_from_qp(
            cm,
            i32::from((*cpi).sf.rt_sf.skip_cdef_sb != 0),
            use_screen_content_model,
            apply_adaptive_cdef,
        );
        return;
    }

    let damping = 3 + ((*cm).quant_params.base_qindex >> 6);
    let adaptive_cdef_mode = (*cpi).sf.lpf_sf.adaptive_cdef_mode;
    let num_planes = av1_num_planes(cm);
    let xd = &raw mut (*cpi).td.mb.e_mbd;

    if (*cpi).cdef_search_ctx.is_null() {
        c_assert!(
            (*(*cm).error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/encoder/pickcdef.c",
            893,
            c"av1_cdef_search"
        );
        (*cpi).cdef_search_ctx =
            aom_calloc(1, core::mem::size_of::<CdefSearchCtx>()).cast::<CdefSearchCtx>();
        if (*cpi).cdef_search_ctx.is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->cdef_search_ctx at %s:%d\0"
                        .as_ptr()
                        .cast(),
                    b"upstream/aom/av1/encoder/pickcdef.c\0"
                        .as_ptr()
                        .cast::<core::ffi::c_char>(),
                    893,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->cdef_search_ctx\0".as_ptr().cast(),
                );
            }
        }
    }

    let cdef_search_ctx = (*cpi).cdef_search_ctx;
    cdef_params_init(
        &raw mut (*(*cm).cur_frame).buf,
        (*cpi).source,
        cm,
        xd,
        cdef_search_ctx,
        pick_method,
    );
    cdef_alloc_data(cm, cdef_search_ctx);
    if (*cpi).mt_info.num_workers > 1 {
        av1_cdef_mse_calc_frame_mt(cpi);
    } else {
        cdef_mse_calc_frame(cdef_search_ctx, (*cm).error, adaptive_cdef_mode);
    }

    let sb_count = (*cdef_search_ctx).sb_count as usize;
    let mse0 = if sb_count > 0 {
        core::slice::from_raw_parts((*cdef_search_ctx).mse[0], sb_count)
    } else {
        &[]
    };
    // Only form a slice over `mse[1]` when `num_planes > 1` (otherwise `mse[1]`
    // was never initialized after `aom_malloc`).
    let mse1 = if num_planes > 1 {
        Some(if sb_count > 0 {
            core::slice::from_raw_parts((*cdef_search_ctx).mse[1], sb_count)
        } else {
            &[]
        })
    } else {
        None
    };
    let sb_index = if sb_count > 0 {
        core::slice::from_raw_parts((*cdef_search_ctx).sb_index, sb_count)
    } else {
        &[]
    };
    let mi_grid_base = (*cm).mi_params.mi_grid_base;

    select_cdef_strengths_rd(
        &mut (*cm).cdef_info,
        mse0,
        mse1,
        pick_method,
        (*cpi).td.mb.rdmult,
        apply_adaptive_cdef,
        (*cpi).oxcf.rc_cfg.cq_level,
        (*cpi).sf.lpf_sf.zero_low_cdef_strengths,
        (*cm).current_frame.pyramid_level,
        adaptive_cdef_mode,
        damping,
        |i, strength| {
            let mbmi = *mi_grid_base.offset(sb_index[i] as isize);
            (*mbmi).set_cdef_strength(strength);
        },
    );

    av1_cdef_dealloc_data(cdef_search_ctx);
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

        let mut inbuf = [MaybeUninit::<u16>::new(42); 19008];
        fill_borders_for_fbs_on_frame_boundary_safe(&mut inbuf, 16, 16, true, true, true, true);
        let stride = CDEF_BSTRIDE as usize;
        let hb = CDEF_HBORDER as usize;
        let vb = CDEF_VBORDER as usize;
        // Top-left corner border filled with CDEF_VERY_LARGE
        assert_eq!(unsafe { inbuf[0].assume_init() }, CDEF_VERY_LARGE as u16);
        // Interior pixel untouched
        assert_eq!(unsafe { inbuf[vb * stride + hb].assume_init() }, 42);
        // Right border filled
        assert_eq!(
            unsafe { inbuf[vb * stride + hb + 16].assume_init() },
            CDEF_VERY_LARGE as u16
        );
        // Bottom border filled
        assert_eq!(
            unsafe { inbuf[(vb + 16) * stride + hb].assume_init() },
            CDEF_VERY_LARGE as u16
        );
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
    unsafe extern "C-unwind" fn test_sse_u8(
        a: *const u8,
        a_stride: i32,
        b: *const u8,
        b_stride: i32,
        width: i32,
        height: i32,
    ) -> i64 {
        let mut sse = 0_i64;
        for r in 0..height as isize {
            let a_row =
                core::slice::from_raw_parts(a.offset(r * a_stride as isize), width as usize);
            let b_row =
                core::slice::from_raw_parts(b.offset(r * b_stride as isize), width as usize);
            for (&av, &bv) in a_row.iter().zip(b_row.iter()) {
                let d = i64::from(av) - i64::from(bv);
                sse += d * d;
            }
        }
        sse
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
        #[cfg(miri)]
        unsafe {
            aom_sse = Some(test_sse_u8);
        }
        #[cfg(not(miri))]
        unsafe {
            crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd();
            crate::av1::common::av1_rtcd::av1_rtcd();
        }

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
        ctx.mi_wide_l2 = [MI_SIZE_LOG2, MI_SIZE_LOG2 - 1, MI_SIZE_LOG2 - 1];
        ctx.mi_high_l2 = [MI_SIZE_LOG2, MI_SIZE_LOG2 - 1, MI_SIZE_LOG2 - 1];
        ctx.plane[0].dst.buf = dst_y.as_mut_ptr();
        ctx.plane[0].dst.stride = 64;
        ctx.plane[0].subsampling_x = 0;
        ctx.plane[0].subsampling_y = 0;
        ctx.plane[1].dst.buf = dst_u.as_mut_ptr();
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
}
