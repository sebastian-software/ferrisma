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

// Ported from upstream/aom/av1/encoder/pickrst.c.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_dsp::binary_codes_writer::aom_count_primitive_refsubexpfin;
use crate::aom_dsp::psnr::{
    aom_get_u_sse_part, aom_get_u_var, aom_get_v_sse_part, aom_get_v_var, aom_get_y_sse_part,
    aom_get_y_var, aom_highbd_get_u_sse_part, aom_highbd_get_u_var, aom_highbd_get_v_sse_part,
    aom_highbd_get_v_var, aom_highbd_get_y_sse_part, aom_highbd_get_y_var,
};
use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::av1_rtcd::av1_selfguided_restoration;
use crate::av1::common::common_data::block_size_wide;
use crate::av1::common::quant_common::av1_dc_quant_QTX;
use crate::av1::common::restoration::{
    av1_extend_frame, av1_get_upsampled_plane_size, av1_loop_restoration_corners_in_sb,
    av1_loop_restoration_filter_unit, av1_lr_count_units, av1_sgr_params, set_default_sgrproj,
    set_default_wiener,
};
use crate::av1::encoder::rd::av1_fill_lr_rates;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestSearchCtxt {
    pub src: *const YV12_BUFFER_CONFIG,
    pub dst: *mut YV12_BUFFER_CONFIG,
    pub cm: *const AV1_COMMON,
    pub x: *const MACROBLOCK,
    pub plane: i32,
    pub plane_w: i32,
    pub plane_h: i32,
    pub rusi: *mut RestUnitSearchInfo,
    pub lpf_sf: *const LOOP_FILTER_SPEED_FEATURES,
    pub dgd_buffer: *mut u8,
    pub dgd_stride: i32,
    pub src_buffer: *const u8,
    pub src_stride: i32,
    pub sse: [i64; 3],
    pub skip_sgr_eval: u8,
    pub total_sse: [i64; 4],
    pub total_bits: [i64; 4],
    pub ref_wiener: WienerInfo,
    pub ref_sgrproj: SgrprojInfo,
    pub switchable_ref_wiener: WienerInfo,
    pub switchable_ref_sgrproj: SgrprojInfo,
    pub dgd_avg: *mut i16,
    pub src_avg: *mut i16,
}

pub type sse_part_extractor_type = Option<
    unsafe extern "C-unwind" fn(
        *const YV12_BUFFER_CONFIG,
        *const YV12_BUFFER_CONFIG,
        i32,
        i32,
        i32,
        i32,
    ) -> i64,
>;
pub type var_part_extractor_type =
    Option<unsafe extern "C-unwind" fn(*const YV12_BUFFER_CONFIG, i32, i32, i32, i32) -> u64>;

pub const NUM_WIENER_ITERS: i32 = 5;
pub const DUAL_SGR_PENALTY_MULT: f64 = 0.01_f64;
pub const WIENER_SGR_PENALTY_MULT: f64 = 0.005_f64;
pub const WIENER_TAP_SCALE_FACTOR: i64 = 1_i64 << 16;
pub const SGRPROJ_EP_GRP1_START_IDX: i32 = 0;
pub const SGRPROJ_EP_GRP1_END_IDX: i32 = 9;
pub const SGRPROJ_EP_GRP1_SEARCH_COUNT: i32 = 4;
pub const SGRPROJ_EP_GRP2_3_SEARCH_COUNT: i32 = 2;

static sgproj_ep_grp1_seed: [i32; 4] = [0, 3, 6, 9];
static sgproj_ep_grp2_3: [[i32; 14]; 2] = [
    [10, 10, 11, 11, 12, 12, 13, 13, 13, 13, -1, -1, -1, -1],
    [14, 14, 14, 14, 14, 14, 14, 15, 15, 15, 15, 15, 15, 15],
];
static sse_part_extractors: [sse_part_extractor_type; 6] = [
    Some(aom_get_y_sse_part),
    Some(aom_get_u_sse_part),
    Some(aom_get_v_sse_part),
    Some(aom_highbd_get_y_sse_part),
    Some(aom_highbd_get_u_sse_part),
    Some(aom_highbd_get_v_sse_part),
];
static var_part_extractors: [var_part_extractor_type; 6] = [
    Some(aom_get_y_var),
    Some(aom_get_u_var),
    Some(aom_get_v_var),
    Some(aom_highbd_get_y_var),
    Some(aom_highbd_get_u_var),
    Some(aom_highbd_get_v_var),
];

const WIENER_INIT_FILT: [i32; 7] = [
    WIENER_FILT_TAP0_MIDV,
    WIENER_FILT_TAP1_MIDV,
    WIENER_FILT_TAP2_MIDV,
    WIENER_FILT_TAP3_MIDV,
    WIENER_FILT_TAP2_MIDV,
    WIENER_FILT_TAP1_MIDV,
    WIENER_FILT_TAP0_MIDV,
];

// ---------------------------------------------------------------------------
// Safe Rust cores for SGR, Wiener stats, linear solver, and RD selection
// ---------------------------------------------------------------------------

#[inline]
fn signed_rounded_divide(dividend: i64, divisor: i64) -> i64 {
    if dividend < 0 {
        (dividend - divisor / 2) / divisor
    } else {
        (dividend + divisor / 2) / divisor
    }
}

#[inline]
fn decode_xq_pair(xqd: &[i32; 2], params: &sgr_params_type) -> [i32; 2] {
    if params.r[0] == 0 {
        [0, (1 << SGRPROJ_PRJ_BITS) - xqd[1]]
    } else if params.r[1] == 0 {
        [xqd[0], 0]
    } else {
        [xqd[0], (1 << SGRPROJ_PRJ_BITS) - xqd[0] - xqd[1]]
    }
}

#[inline]
pub(crate) fn encode_xq_safe(xq: [i32; 2], params: &sgr_params_type) -> [i32; 2] {
    if params.r[0] == 0 {
        [
            0,
            clamp(
                (1 << SGRPROJ_PRJ_BITS) - xq[1],
                SGRPROJ_PRJ_MIN1,
                SGRPROJ_PRJ_MAX1,
            ),
        ]
    } else if params.r[1] == 0 {
        let xqd0 = clamp(xq[0], SGRPROJ_PRJ_MIN0, SGRPROJ_PRJ_MAX0);
        let xqd1 = clamp(
            (1 << SGRPROJ_PRJ_BITS) - xqd0,
            SGRPROJ_PRJ_MIN1,
            SGRPROJ_PRJ_MAX1,
        );
        [xqd0, xqd1]
    } else {
        let xqd0 = clamp(xq[0], SGRPROJ_PRJ_MIN0, SGRPROJ_PRJ_MAX0);
        let xqd1 = clamp(
            (1 << SGRPROJ_PRJ_BITS) - xqd0 - xq[1],
            SGRPROJ_PRJ_MIN1,
            SGRPROJ_PRJ_MAX1,
        );
        [xqd0, xqd1]
    }
}

#[inline]
pub(crate) fn lowbd_pixel_proj_error_row(
    src: &[u8],
    dat: &[u8],
    flt0: Option<&[i32]>,
    flt1: Option<&[i32]>,
    xq: [i32; 2],
) -> i64 {
    let mut err = 0_i64;
    let round = 1 << (4 + 7) >> 1;
    match (flt0, flt1) {
        (Some(f0), Some(f1)) => {
            for j in 0..src.len() {
                c_assert!(
                    f1[j] < (1 << 15) && f1[j] > -(1 << 15),
                    c"flt1[j] < (1 << 15) && flt1[j] > -(1 << 15)",
                    c"upstream/aom/av1/encoder/pickrst.c",
                    244,
                    c"av1_lowbd_pixel_proj_error_c"
                );
                c_assert!(
                    f0[j] < (1 << 15) && f0[j] > -(1 << 15),
                    c"flt0[j] < (1 << 15) && flt0[j] > -(1 << 15)",
                    c"upstream/aom/av1/encoder/pickrst.c",
                    245,
                    c"av1_lowbd_pixel_proj_error_c"
                );
                let u = i32::from(dat[j]) << SGRPROJ_RST_BITS;
                let v = (u << SGRPROJ_PRJ_BITS) + xq[0] * (f0[j] - u) + xq[1] * (f1[j] - u);
                let e = ((v + round) >> (4 + 7)) - i32::from(src[j]);
                err += i64::from(e) * i64::from(e);
            }
        }
        (Some(f0), None) => {
            for j in 0..src.len() {
                c_assert!(
                    f0[j] < (1 << 15) && f0[j] > -(1 << 15),
                    c"flt0[j] < (1 << 15) && flt0[j] > -(1 << 15)",
                    c"upstream/aom/av1/encoder/pickrst.c",
                    261,
                    c"av1_lowbd_pixel_proj_error_c"
                );
                let u = i32::from(dat[j]) << SGRPROJ_RST_BITS;
                let v = (u << SGRPROJ_PRJ_BITS) + xq[0] * (f0[j] - u);
                let e = ((v + round) >> (4 + 7)) - i32::from(src[j]);
                err += i64::from(e) * i64::from(e);
            }
        }
        (None, Some(f1)) => {
            for j in 0..src.len() {
                c_assert!(
                    f1[j] < (1 << 15) && f1[j] > -(1 << 15),
                    c"flt1[j] < (1 << 15) && flt1[j] > -(1 << 15)",
                    c"upstream/aom/av1/encoder/pickrst.c",
                    276,
                    c"av1_lowbd_pixel_proj_error_c"
                );
                let u = i32::from(dat[j]) << SGRPROJ_RST_BITS;
                let v = (u << SGRPROJ_PRJ_BITS) + xq[1] * (f1[j] - u);
                let e = ((v + round) >> (4 + 7)) - i32::from(src[j]);
                err += i64::from(e) * i64::from(e);
            }
        }
        (None, None) => {
            for (&s, &d) in src.iter().zip(dat.iter()) {
                let e = i32::from(d) - i32::from(s);
                err += i64::from(e) * i64::from(e);
            }
        }
    }
    err
}

#[inline]
pub(crate) fn highbd_pixel_proj_error_row(
    src: &[u16],
    dat: &[u16],
    flt0: Option<&[i32]>,
    flt1: Option<&[i32]>,
    xq: [i32; 2],
) -> i64 {
    let mut err = 0_i64;
    let half = 1 << (SGRPROJ_RST_BITS + SGRPROJ_PRJ_BITS - 1);
    let shift = SGRPROJ_RST_BITS + SGRPROJ_PRJ_BITS;
    match (flt0, flt1) {
        (Some(f0), Some(f1)) => {
            let xq0 = xq[0];
            let xq1 = xq[1];
            for j in 0..src.len() {
                let d = i32::from(dat[j]);
                let s = i32::from(src[j]);
                let u = d << SGRPROJ_RST_BITS;
                let v = half + xq0 * (f0[j] - u) + xq1 * (f1[j] - u);
                let e = (v >> shift) + d - s;
                err += i64::from(e) * i64::from(e);
            }
        }
        (Some(flt), None) => {
            let exq = xq[0];
            for j in 0..src.len() {
                let d = i32::from(dat[j]);
                let s = i32::from(src[j]);
                let u = d << SGRPROJ_RST_BITS;
                let v = half + exq * (flt[j] - u);
                let e = (v >> shift) + d - s;
                err += i64::from(e) * i64::from(e);
            }
        }
        (None, Some(flt)) => {
            let exq = xq[1];
            for j in 0..src.len() {
                let d = i32::from(dat[j]);
                let s = i32::from(src[j]);
                let u = d << SGRPROJ_RST_BITS;
                let v = half + exq * (flt[j] - u);
                let e = (v >> shift) + d - s;
                err += i64::from(e) * i64::from(e);
            }
        }
        (None, None) => {
            for (&s, &d) in src.iter().zip(dat.iter()) {
                let e = i32::from(d) - i32::from(s);
                err += i64::from(e) * i64::from(e);
            }
        }
    }
    err
}

#[inline]
pub(crate) fn calc_proj_params_row<T: Copy + Into<i32>>(
    src: &[T],
    dat: &[T],
    flt0: Option<&[i32]>,
    flt1: Option<&[i32]>,
    h: &mut [[i64; 2]; 2],
    c: &mut [i64; 2],
) {
    match (flt0, flt1) {
        (Some(f0), Some(f1)) => {
            for j in 0..src.len() {
                let u = dat[j].into() << SGRPROJ_RST_BITS;
                let s = (src[j].into() << SGRPROJ_RST_BITS) - u;
                let v1 = i64::from(f0[j] - u);
                let v2 = i64::from(f1[j] - u);
                let s64 = i64::from(s);
                h[0][0] += v1 * v1;
                h[1][1] += v2 * v2;
                h[0][1] += v1 * v2;
                c[0] += v1 * s64;
                c[1] += v2 * s64;
            }
        }
        (Some(f0), None) => {
            for j in 0..src.len() {
                let u = dat[j].into() << SGRPROJ_RST_BITS;
                let s = (src[j].into() << SGRPROJ_RST_BITS) - u;
                let v1 = i64::from(f0[j] - u);
                h[0][0] += v1 * v1;
                c[0] += v1 * i64::from(s);
            }
        }
        (None, Some(f1)) => {
            for j in 0..src.len() {
                let u = dat[j].into() << SGRPROJ_RST_BITS;
                let s = (src[j].into() << SGRPROJ_RST_BITS) - u;
                let v2 = i64::from(f1[j] - u);
                h[1][1] += v2 * v2;
                c[1] += v2 * i64::from(s);
            }
        }
        (None, None) => {}
    }
}

#[inline]
pub(crate) fn finalize_proj_params(
    h: &mut [[i64; 2]; 2],
    c: &mut [i64; 2],
    size: i64,
    params: &sgr_params_type,
) {
    if params.r[0] > 0 && params.r[1] > 0 {
        h[0][0] /= size;
        h[0][1] /= size;
        h[1][1] /= size;
        h[1][0] = h[0][1];
        c[0] /= size;
        c[1] /= size;
    } else if params.r[0] > 0 {
        h[0][0] /= size;
        c[0] /= size;
    } else if params.r[1] > 0 {
        h[1][1] /= size;
        c[1] /= size;
    }
}

#[inline]
pub(crate) fn solve_proj_subspace(
    h: &[[i64; 2]; 2],
    c: &[i64; 2],
    params: &sgr_params_type,
) -> [i32; 2] {
    let mut xq = [0_i32; 2];
    let scale = (1 << SGRPROJ_PRJ_BITS) as i64;
    if params.r[0] == 0 {
        let det = h[1][1];
        if det == 0 {
            return xq;
        }
        xq[1] = signed_rounded_divide(c[1] * scale, det) as i32;
    } else if params.r[1] == 0 {
        let det = h[0][0];
        if det == 0 {
            return xq;
        }
        xq[0] = signed_rounded_divide(c[0] * scale, det) as i32;
    } else {
        let det = h[0][0] * h[1][1] - h[0][1] * h[1][0];
        if det == 0 {
            return xq;
        }
        let max_unscaled = i64::MAX / scale;
        let min_unscaled = i64::MIN / scale;
        let div1 = h[1][1] * c[0] - h[0][1] * c[1];
        xq[0] = if (div1 > 0 && max_unscaled < div1) || (div1 < 0 && min_unscaled > div1) {
            signed_rounded_divide(div1, det / scale) as i32
        } else {
            signed_rounded_divide(div1 * scale, det) as i32
        };
        let div2 = h[0][0] * c[1] - h[1][0] * c[0];
        xq[1] = if (div2 > 0 && max_unscaled < div2) || (div2 < 0 && min_unscaled > div2) {
            signed_rounded_divide(div2, det / scale) as i32
        } else {
            signed_rounded_divide(div2 * scale, det) as i32
        };
    }
    xq
}

pub(crate) fn finer_search_pixel_proj_error_core(
    start_step: i32,
    xqd: &mut [i32; 2],
    params: &sgr_params_type,
    mut eval_err: impl FnMut(&[i32; 2]) -> i64,
) -> i64 {
    let mut err = eval_err(xqd);
    let tap_min = [SGRPROJ_PRJ_MIN0, SGRPROJ_PRJ_MIN1];
    let tap_max = [SGRPROJ_PRJ_MAX0, SGRPROJ_PRJ_MAX1];
    let mut s = start_step;
    while s >= 1 {
        for p in 0..2 {
            if (params.r[0] == 0 && p == 0) || (params.r[1] == 0 && p == 1) {
                continue;
            }
            let mut skip = false;
            while xqd[p] - s >= tap_min[p] {
                xqd[p] -= s;
                let err2 = eval_err(xqd);
                if err2 > err {
                    xqd[p] += s;
                    break;
                }
                err = err2;
                skip = true;
                if s != start_step {
                    break;
                }
            }
            if skip {
                break;
            }
            while xqd[p] + s <= tap_max[p] {
                xqd[p] += s;
                let err2 = eval_err(xqd);
                if err2 > err {
                    xqd[p] -= s;
                    break;
                }
                err = err2;
                if s != start_step {
                    break;
                }
            }
        }
        s >>= 1;
    }
    err
}

#[inline]
fn update_best_sgr_error(
    besterr: &mut i64,
    err: i64,
    exqd: [i32; 2],
    bestxqd: &mut [i32; 2],
    bestep: &mut i32,
    ep: i32,
) {
    if *besterr == -1 || err < *besterr {
        *bestep = ep;
        *besterr = err;
        *bestxqd = exqd;
    }
}

pub(crate) fn search_selfguided_restoration_core(
    enable_sgr_ep_pruning: i32,
    mut eval_ep: impl FnMut(i32) -> (i64, [i32; 2]),
) -> SgrprojInfo {
    let mut bestep = 0_i32;
    let mut besterr = -1_i64;
    let mut bestxqd = [0_i32; 2];

    if enable_sgr_ep_pruning == 0 {
        for ep in 0..SGRPROJ_PARAMS {
            let (err, exqd) = eval_ep(ep);
            update_best_sgr_error(&mut besterr, err, exqd, &mut bestxqd, &mut bestep, ep);
        }
    } else {
        for &ep in &sgproj_ep_grp1_seed {
            let (err, exqd) = eval_ep(ep);
            update_best_sgr_error(&mut besterr, err, exqd, &mut bestxqd, &mut bestep, ep);
        }
        if enable_sgr_ep_pruning < 2 {
            let bestep_ref = bestep;
            let mut ep = bestep_ref - 1;
            while ep < bestep_ref + 2 {
                if (SGRPROJ_EP_GRP1_START_IDX..=SGRPROJ_EP_GRP1_END_IDX).contains(&ep) {
                    let (err, exqd) = eval_ep(ep);
                    update_best_sgr_error(&mut besterr, err, exqd, &mut bestxqd, &mut bestep, ep);
                }
                ep += 2;
            }
            for grp in &sgproj_ep_grp2_3 {
                let ep = grp[bestep as usize];
                let (err, exqd) = eval_ep(ep);
                update_best_sgr_error(&mut besterr, err, exqd, &mut bestxqd, &mut bestep, ep);
            }
        }
    }

    SgrprojInfo {
        ep: bestep,
        xqd: bestxqd,
    }
}

pub(crate) fn count_sgrproj_bits_safe(
    sgrproj_info: &SgrprojInfo,
    ref_sgrproj_info: &SgrprojInfo,
) -> i32 {
    let mut bits = SGRPROJ_PARAMS_BITS;
    let params = &av1_sgr_params[sgrproj_info.ep as usize];
    if params.r[0] > 0 {
        bits += aom_count_primitive_refsubexpfin(
            (SGRPROJ_PRJ_MAX0 - SGRPROJ_PRJ_MIN0 + 1) as u16,
            SGRPROJ_PRJ_SUBEXP_K as u16,
            (ref_sgrproj_info.xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
            (sgrproj_info.xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
        );
    }
    if params.r[1] > 0 {
        bits += aom_count_primitive_refsubexpfin(
            (SGRPROJ_PRJ_MAX1 - SGRPROJ_PRJ_MIN1 + 1) as u16,
            SGRPROJ_PRJ_SUBEXP_K as u16,
            (ref_sgrproj_info.xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
            (sgrproj_info.xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
        );
    }
    bits
}

/// Accumulates Wiener cross-correlation `M_row` and auto-correlation `H_row`
/// for one 8-bit line from `wiener_win` pre-sliced degraded rows and `src_row`.
#[inline]
pub(crate) fn acc_stat_one_line_u8(
    dgd_rows: &[&[u8]],
    src_row: &[u8],
    avg: u8,
    wiener_win: usize,
    m_int32: &mut [i32; 49],
    h_int32: &mut [i32; 2401],
) {
    let wiener_win2 = wiener_win * wiener_win;
    let avg_i32 = i32::from(avg);
    let mut y_vals = [0_i16; 49];

    for (jj, &src_pel) in src_row.iter().enumerate() {
        let x_val = i32::from(src_pel) - avg_i32;
        let mut idx = 0;
        for kk in 0..wiener_win {
            let col = jj + kk;
            for dgd_row in &dgd_rows[..wiener_win] {
                y_vals[idx] = (i32::from(dgd_row[col]) - avg_i32) as i16;
                idx += 1;
            }
        }
        c_assert!(
            idx == wiener_win2,
            c"idx == wiener_win2",
            c"upstream/aom/av1/encoder/pickrst.c",
            991,
            c"acc_stat_one_line"
        );
        for k in 0..wiener_win2 {
            let yk = i32::from(y_vals[k]);
            m_int32[k] += yk * x_val;
            let h_row = &mut h_int32[k * wiener_win2..k * wiener_win2 + wiener_win2];
            for l in k..wiener_win2 {
                h_row[l] += yk * i32::from(y_vals[l]);
            }
        }
    }
}

/// Accumulates Wiener cross-correlation `M` and auto-correlation `H` for one
/// high-bitdepth (`u16`) line.
#[inline]
pub(crate) fn acc_stat_one_line_u16(
    dgd_rows: &[&[u16]],
    src_row: &[u16],
    avg: u16,
    wiener_win: usize,
    m: &mut [i64],
    h: &mut [i64],
) {
    let wiener_win2 = wiener_win * wiener_win;
    let avg_i32 = i32::from(avg);
    let mut y_vals = [0_i32; 49];

    for (jj, &src_pel) in src_row.iter().enumerate() {
        let x_val = i64::from(i32::from(src_pel) - avg_i32);
        let mut idx = 0;
        for kk in 0..wiener_win {
            let col = jj + kk;
            for dgd_row in &dgd_rows[..wiener_win] {
                y_vals[idx] = i32::from(dgd_row[col]) - avg_i32;
                idx += 1;
            }
        }
        c_assert!(
            idx == wiener_win2,
            c"idx == wiener_win2",
            c"upstream/aom/av1/encoder/pickrst.c",
            1091,
            c"av1_compute_stats_highbd_c"
        );
        for k in 0..wiener_win2 {
            let yk = i64::from(y_vals[k]);
            m[k] += yk * x_val;
            let h_row = &mut h[k * wiener_win2..k * wiener_win2 + wiener_win2];
            for l in k..wiener_win2 {
                h_row[l] += yk * i64::from(y_vals[l]);
            }
        }
    }
}

#[inline]
fn mirror_upper_triangle(h: &mut [i64], wiener_win2: usize) {
    for k in 0..wiener_win2 {
        for l in (k + 1)..wiener_win2 {
            h[l * wiener_win2 + k] = h[k * wiener_win2 + l];
        }
    }
}

#[inline]
fn wrap_index(i: usize, wiener_win: usize) -> usize {
    let wiener_halfwin1 = (wiener_win >> 1) + 1;
    if i >= wiener_halfwin1 {
        wiener_win - 1 - i
    } else {
        i
    }
}

#[inline]
fn split_wiener_filter_coefficients_safe(
    wiener_win: usize,
    w: &[i32],
    w1: &mut [i32; 7],
    w2: &mut [i32; 7],
) {
    for i in 0..wiener_win {
        w1[i] = (i64::from(w[i]) / WIENER_TAP_SCALE_FACTOR) as i32;
        w2[i] = (i64::from(w[i]) - i64::from(w1[i]) * WIENER_TAP_SCALE_FACTOR) as i32;
        c_assert!(
            i64::from(w[i]) == i64::from(w1[i]) * WIENER_TAP_SCALE_FACTOR + i64::from(w2[i]),
            c"w[i] == w1[i] * WIENER_TAP_SCALE_FACTOR + w2[i]",
            c"upstream/aom/av1/encoder/pickrst.c",
            1127,
            c"split_wiener_filter_coefficients"
        );
    }
}

#[inline]
fn multiply_and_scale(x: i64, w1: i32, w2: i32) -> i64 {
    x * i64::from(w1) + x * i64::from(w2) / WIENER_TAP_SCALE_FACTOR
}

pub(crate) fn linsolve_wiener_safe(
    n: usize,
    a: &mut [i64],
    stride: usize,
    b: &mut [i64],
    x: &mut [i64],
) -> bool {
    for k in 0..n.saturating_sub(1) {
        for i in ((k + 1)..n).rev() {
            if a[(i - 1) * stride + k].wrapping_abs() < a[i * stride + k].wrapping_abs() {
                for j in 0..n {
                    a.swap(i * stride + j, (i - 1) * stride + j);
                }
                b.swap(i, i - 1);
            }
        }
        let mut max_abs_akj = 0_i64;
        for j in 0..n {
            let abs_akj = a[k * stride + j].wrapping_abs();
            if abs_akj > max_abs_akj {
                max_abs_akj = abs_akj;
            }
        }
        let scale_threshold: i64 = 1 << 22;
        if max_abs_akj < scale_threshold {
            for i in k..(n - 1) {
                let cd = a[k * stride + k];
                if cd == 0 {
                    return false;
                }
                let c = a[(i + 1) * stride + k];
                for j in 0..n {
                    a[(i + 1) * stride + j] -= a[k * stride + j] * c / cd;
                }
                b[i + 1] -= c * b[k] / cd;
            }
        } else {
            for i in k..(n - 1) {
                let cd_i64 = a[k * stride + k];
                if cd_i64 == 0 {
                    return false;
                }
                let c = a[(i + 1) * stride + k] as f64;
                let cd = cd_i64 as f64;
                for j in 0..n {
                    a[(i + 1) * stride + j] -= (a[k * stride + j] as f64 * c / cd) as i64;
                }
                b[i + 1] -= (c * b[k] as f64 / cd) as i64;
            }
        }
    }

    for i in (0..n).rev() {
        let diag = a[i * stride + i];
        if diag == 0 {
            return false;
        }
        let mut c = 0_i64;
        for j in (i + 1)..n {
            c += a[i * stride + j] * x[j] / WIENER_TAP_SCALE_FACTOR;
        }
        x[i] = WIENER_TAP_SCALE_FACTOR * (b[i] - c) / diag;
    }
    true
}

#[inline]
fn reduce_and_solve_sym(
    wiener_win: usize,
    a_vec: &mut [i64; 4],
    b_mat: &mut [i64; 16],
    out: &mut [i32],
) {
    let wiener_halfwin1 = (wiener_win >> 1) + 1;
    let last = wiener_halfwin1 - 1;
    let corner = b_mat[last * wiener_halfwin1 + last];
    for i in 0..last {
        a_vec[i] -= a_vec[last] * 2 + b_mat[i * wiener_halfwin1 + last] - 2 * corner;
    }
    for i in 0..last {
        for j in 0..last {
            b_mat[i * wiener_halfwin1 + j] -= 2
                * (b_mat[i * wiener_halfwin1 + last] + b_mat[last * wiener_halfwin1 + j]
                    - 2 * corner);
        }
    }
    let mut s = [0_i64; 7];
    if linsolve_wiener_safe(last, b_mat, wiener_halfwin1, a_vec, &mut s) {
        s[last] = WIENER_TAP_SCALE_FACTOR;
        for i in wiener_halfwin1..wiener_win {
            s[i] = s[wiener_win - 1 - i];
            s[last] -= 2 * s[i];
        }
        let min_v = -(1_i64 << ((4 + 5 + 6) * 2 - 1));
        let max_v = (1_i64 << ((4 + 5 + 6) * 2 - 1)) - 1;
        for i in 0..wiener_win {
            out[i] = s[i].clamp(min_v, max_v) as i32;
        }
    }
}

#[inline]
fn update_a_sep_sym_safe(wiener_win: usize, m: &[i64], h: &[i64], a: &mut [i32; 7], b: &[i32; 7]) {
    let wiener_win2 = wiener_win * wiener_win;
    let wiener_halfwin1 = (wiener_win >> 1) + 1;
    let mut a_vec = [0_i64; 4];
    let mut b_mat = [0_i64; 16];
    let mut b1 = [0_i32; 7];
    let mut b2 = [0_i32; 7];

    for i in 0..wiener_win {
        let bi = i64::from(b[i]);
        let m_row = &m[i * wiener_win..i * wiener_win + wiener_win];
        for j in 0..wiener_win {
            let jj = wrap_index(j, wiener_win);
            a_vec[jj] += m_row[j] * bi / WIENER_TAP_SCALE_FACTOR;
        }
    }

    split_wiener_filter_coefficients_safe(wiener_win, b, &mut b1, &mut b2);
    for i in 0..wiener_win {
        let bi = i64::from(b[i]);
        for j in 0..wiener_win {
            let b1j = b1[j];
            let b2j = b2[j];
            for k in 0..wiener_win {
                let kk = wrap_index(k, wiener_win);
                let h_row_off = (j * wiener_win + k) * wiener_win2 + i * wiener_win;
                let h_slice = &h[h_row_off..h_row_off + wiener_win];
                for l in 0..wiener_win {
                    let ll = wrap_index(l, wiener_win);
                    let x = h_slice[l] * bi / WIENER_TAP_SCALE_FACTOR;
                    b_mat[ll * wiener_halfwin1 + kk] += multiply_and_scale(x, b1j, b2j);
                }
            }
        }
    }

    reduce_and_solve_sym(wiener_win, &mut a_vec, &mut b_mat, a);
}

#[inline]
fn update_b_sep_sym_safe(wiener_win: usize, m: &[i64], h: &[i64], a: &[i32; 7], b: &mut [i32; 7]) {
    let wiener_win2 = wiener_win * wiener_win;
    let wiener_halfwin1 = (wiener_win >> 1) + 1;
    let mut a_vec = [0_i64; 4];
    let mut b_mat = [0_i64; 16];
    let mut a1 = [0_i32; 7];
    let mut a2 = [0_i32; 7];

    for i in 0..wiener_win {
        let ii = wrap_index(i, wiener_win);
        let m_row = &m[i * wiener_win..i * wiener_win + wiener_win];
        for j in 0..wiener_win {
            a_vec[ii] += m_row[j] * i64::from(a[j]) / WIENER_TAP_SCALE_FACTOR;
        }
    }

    split_wiener_filter_coefficients_safe(wiener_win, a, &mut a1, &mut a2);
    for i in 0..wiener_win {
        let ii = wrap_index(i, wiener_win);
        for j in 0..wiener_win {
            let jj = wrap_index(j, wiener_win);
            let b_cell = &mut b_mat[jj * wiener_halfwin1 + ii];
            for k in 0..wiener_win {
                let ak = i64::from(a[k]);
                let h_row_off = (i * wiener_win + k) * wiener_win2 + j * wiener_win;
                let h_slice = &h[h_row_off..h_row_off + wiener_win];
                for l in 0..wiener_win {
                    let x = h_slice[l] * ak / WIENER_TAP_SCALE_FACTOR;
                    *b_cell += multiply_and_scale(x, a1[l], a2[l]);
                }
            }
        }
    }

    reduce_and_solve_sym(wiener_win, &mut a_vec, &mut b_mat, b);
}

pub(crate) fn wiener_decompose_sep_sym_safe(
    wiener_win: usize,
    m: &[i64],
    h: &[i64],
    a: &mut [i32; 7],
    b: &mut [i32; 7],
) {
    let plane_off = (WIENER_WIN as usize - wiener_win) >> 1;
    let scale = WIENER_TAP_SCALE_FACTOR / i64::from(WIENER_FILT_STEP);
    for i in 0..wiener_win {
        let init_val = (scale * i64::from(WIENER_INIT_FILT[i + plane_off])) as i32;
        b[i] = init_val;
        a[i] = init_val;
    }
    for _iter in 1..NUM_WIENER_ITERS {
        update_a_sep_sym_safe(wiener_win, m, h, a, b);
        update_b_sep_sym_safe(wiener_win, m, h, a, b);
    }
}

pub(crate) fn compute_score_safe(
    wiener_win: usize,
    m: &[i64],
    h: &[i64],
    vfilt: &[i16],
    hfilt: &[i16],
) -> i64 {
    let wiener_win_full = WIENER_WIN as usize;
    let wiener_halfwin = WIENER_HALFWIN as usize;
    let plane_off = (wiener_win_full - wiener_win) >> 1;
    let wiener_win2 = wiener_win * wiener_win;
    let step = i64::from(WIENER_FILT_STEP);

    let mut a = [0_i16; 7];
    let mut b = [0_i16; 7];
    b[wiener_halfwin] = WIENER_FILT_STEP as i16;
    a[wiener_halfwin] = WIENER_FILT_STEP as i16;
    for i in 0..wiener_halfwin {
        a[wiener_win_full - i - 1] = vfilt[i];
        a[i] = vfilt[i];
        b[wiener_win_full - i - 1] = hfilt[i];
        b[i] = hfilt[i];
        a[wiener_halfwin] = (i32::from(a[wiener_halfwin]) - 2 * i32::from(a[i])) as i16;
        b[wiener_halfwin] = (i32::from(b[wiener_halfwin]) - 2 * i32::from(b[i])) as i16;
    }

    let mut ab = [0_i32; 49];
    for k in 0..wiener_win {
        let bk = i32::from(b[k + plane_off]);
        for l in 0..wiener_win {
            ab[k * wiener_win + l] = i32::from(a[l + plane_off]) * bk;
        }
    }

    let mut p_sum = 0_i64;
    let mut q_sum = 0_i64;
    for k in 0..wiener_win2 {
        let abk = i64::from(ab[k]);
        p_sum += abk * m[k] / step / step;
        let h_row = &h[k * wiener_win2..k * wiener_win2 + wiener_win2];
        for l in 0..wiener_win2 {
            q_sum += abk * h_row[l] * i64::from(ab[l]) / step / step / step / step;
        }
    }
    let score = q_sum - 2 * p_sum;
    let center = wiener_win2 >> 1;
    let ip = m[center];
    let iq = h[center * wiener_win2 + center];
    let iscore = iq - 2 * ip;
    score - iscore
}

#[inline]
pub(crate) fn finalize_sym_filter_safe(wiener_win: usize, f: &[i32; 7], fi: &mut [i16; 8]) {
    let wiener_halfwin = wiener_win >> 1;
    for i in 0..wiener_halfwin {
        let dividend = i64::from(f[i]) * i64::from(WIENER_FILT_STEP);
        fi[i] = signed_rounded_divide(dividend, WIENER_TAP_SCALE_FACTOR) as i16;
    }
    if wiener_win == WIENER_WIN as usize {
        fi[0] = clamp(i32::from(fi[0]), 3 - (1 << 4) / 2, 3 - 1 + (1 << 4) / 2) as i16;
        fi[1] = clamp(i32::from(fi[1]), -7 - (1 << 5) / 2, -7 - 1 + (1 << 5) / 2) as i16;
        fi[2] = clamp(i32::from(fi[2]), 15 - (1 << 6) / 2, 15 - 1 + (1 << 6) / 2) as i16;
    } else {
        fi[2] = clamp(i32::from(fi[1]), 15 - (1 << 6) / 2, 15 - 1 + (1 << 6) / 2) as i16;
        fi[1] = clamp(i32::from(fi[0]), -7 - (1 << 5) / 2, -7 - 1 + (1 << 5) / 2) as i16;
        fi[0] = 0;
    }
    fi[(WIENER_WIN - 1) as usize] = fi[0];
    fi[(WIENER_WIN - 2) as usize] = fi[1];
    fi[(WIENER_WIN - 3) as usize] = fi[2];
    fi[3] = (-2 * (i32::from(fi[0]) + i32::from(fi[1]) + i32::from(fi[2]))) as i16;
}

pub(crate) fn count_wiener_bits_safe(
    wiener_win: i32,
    wiener_info: &WienerInfo,
    ref_wiener_info: &WienerInfo,
) -> i32 {
    let mut bits = 0;
    if wiener_win == WIENER_WIN {
        bits += aom_count_primitive_refsubexpfin(
            (WIENER_FILT_TAP0_MAXV - WIENER_FILT_TAP0_MINV + 1) as u16,
            WIENER_FILT_TAP0_SUBEXP_K as u16,
            (i32::from(ref_wiener_info.vfilter[0]) - WIENER_FILT_TAP0_MINV) as u16,
            (i32::from(wiener_info.vfilter[0]) - WIENER_FILT_TAP0_MINV) as u16,
        );
    }
    bits += aom_count_primitive_refsubexpfin(
        (WIENER_FILT_TAP1_MAXV - WIENER_FILT_TAP1_MINV + 1) as u16,
        WIENER_FILT_TAP1_SUBEXP_K as u16,
        (i32::from(ref_wiener_info.vfilter[1]) - WIENER_FILT_TAP1_MINV) as u16,
        (i32::from(wiener_info.vfilter[1]) - WIENER_FILT_TAP1_MINV) as u16,
    );
    bits += aom_count_primitive_refsubexpfin(
        (WIENER_FILT_TAP2_MAXV - WIENER_FILT_TAP2_MINV + 1) as u16,
        WIENER_FILT_TAP2_SUBEXP_K as u16,
        (i32::from(ref_wiener_info.vfilter[2]) - WIENER_FILT_TAP2_MINV) as u16,
        (i32::from(wiener_info.vfilter[2]) - WIENER_FILT_TAP2_MINV) as u16,
    );
    if wiener_win == WIENER_WIN {
        bits += aom_count_primitive_refsubexpfin(
            (WIENER_FILT_TAP0_MAXV - WIENER_FILT_TAP0_MINV + 1) as u16,
            WIENER_FILT_TAP0_SUBEXP_K as u16,
            (i32::from(ref_wiener_info.hfilter[0]) - WIENER_FILT_TAP0_MINV) as u16,
            (i32::from(wiener_info.hfilter[0]) - WIENER_FILT_TAP0_MINV) as u16,
        );
    }
    bits += aom_count_primitive_refsubexpfin(
        (WIENER_FILT_TAP1_MAXV - WIENER_FILT_TAP1_MINV + 1) as u16,
        WIENER_FILT_TAP1_SUBEXP_K as u16,
        (i32::from(ref_wiener_info.hfilter[1]) - WIENER_FILT_TAP1_MINV) as u16,
        (i32::from(wiener_info.hfilter[1]) - WIENER_FILT_TAP1_MINV) as u16,
    );
    bits += aom_count_primitive_refsubexpfin(
        (WIENER_FILT_TAP2_MAXV - WIENER_FILT_TAP2_MINV + 1) as u16,
        WIENER_FILT_TAP2_SUBEXP_K as u16,
        (i32::from(ref_wiener_info.hfilter[2]) - WIENER_FILT_TAP2_MINV) as u16,
        (i32::from(wiener_info.hfilter[2]) - WIENER_FILT_TAP2_MINV) as u16,
    );
    bits
}

pub(crate) fn finer_search_wiener_core(
    rui: &mut RestorationUnitInfo,
    wiener_win: i32,
    disable_refine: bool,
    mut eval_unit: impl FnMut(&RestorationUnitInfo) -> i64,
) -> i64 {
    let plane_off = ((WIENER_WIN - wiener_win) >> 1) as usize;
    let mut err = eval_unit(rui);
    if disable_refine {
        return err;
    }
    let tap_min = [
        WIENER_FILT_TAP0_MINV,
        WIENER_FILT_TAP1_MINV,
        WIENER_FILT_TAP2_MINV,
    ];
    let tap_max = [
        WIENER_FILT_TAP0_MAXV,
        WIENER_FILT_TAP1_MAXV,
        WIENER_FILT_TAP2_MAXV,
    ];
    let halfwin = WIENER_HALFWIN as usize;
    let win = WIENER_WIN as usize;
    let start_step = 4;
    let mut s = start_step;
    while s >= 1 {
        for p in plane_off..halfwin {
            let mut skip = false;
            while i32::from(rui.wiener_info.hfilter[p]) - s >= tap_min[p] {
                rui.wiener_info.hfilter[p] = (i32::from(rui.wiener_info.hfilter[p]) - s) as i16;
                rui.wiener_info.hfilter[win - p - 1] =
                    (i32::from(rui.wiener_info.hfilter[win - p - 1]) - s) as i16;
                rui.wiener_info.hfilter[halfwin] =
                    (i32::from(rui.wiener_info.hfilter[halfwin]) + 2 * s) as i16;
                let err2 = eval_unit(rui);
                if err2 > err {
                    rui.wiener_info.hfilter[p] = (i32::from(rui.wiener_info.hfilter[p]) + s) as i16;
                    rui.wiener_info.hfilter[win - p - 1] =
                        (i32::from(rui.wiener_info.hfilter[win - p - 1]) + s) as i16;
                    rui.wiener_info.hfilter[halfwin] =
                        (i32::from(rui.wiener_info.hfilter[halfwin]) - 2 * s) as i16;
                    break;
                }
                err = err2;
                skip = true;
                if s != start_step {
                    break;
                }
            }
            if skip {
                break;
            }
            while i32::from(rui.wiener_info.hfilter[p]) + s <= tap_max[p] {
                rui.wiener_info.hfilter[p] = (i32::from(rui.wiener_info.hfilter[p]) + s) as i16;
                rui.wiener_info.hfilter[win - p - 1] =
                    (i32::from(rui.wiener_info.hfilter[win - p - 1]) + s) as i16;
                rui.wiener_info.hfilter[halfwin] =
                    (i32::from(rui.wiener_info.hfilter[halfwin]) - 2 * s) as i16;
                let err2 = eval_unit(rui);
                if err2 > err {
                    rui.wiener_info.hfilter[p] = (i32::from(rui.wiener_info.hfilter[p]) - s) as i16;
                    rui.wiener_info.hfilter[win - p - 1] =
                        (i32::from(rui.wiener_info.hfilter[win - p - 1]) - s) as i16;
                    rui.wiener_info.hfilter[halfwin] =
                        (i32::from(rui.wiener_info.hfilter[halfwin]) + 2 * s) as i16;
                    break;
                }
                err = err2;
                if s != start_step {
                    break;
                }
            }
        }
        for p in plane_off..halfwin {
            let mut skip = false;
            while i32::from(rui.wiener_info.vfilter[p]) - s >= tap_min[p] {
                rui.wiener_info.vfilter[p] = (i32::from(rui.wiener_info.vfilter[p]) - s) as i16;
                rui.wiener_info.vfilter[win - p - 1] =
                    (i32::from(rui.wiener_info.vfilter[win - p - 1]) - s) as i16;
                rui.wiener_info.vfilter[halfwin] =
                    (i32::from(rui.wiener_info.vfilter[halfwin]) + 2 * s) as i16;
                let err2 = eval_unit(rui);
                if err2 > err {
                    rui.wiener_info.vfilter[p] = (i32::from(rui.wiener_info.vfilter[p]) + s) as i16;
                    rui.wiener_info.vfilter[win - p - 1] =
                        (i32::from(rui.wiener_info.vfilter[win - p - 1]) + s) as i16;
                    rui.wiener_info.vfilter[halfwin] =
                        (i32::from(rui.wiener_info.vfilter[halfwin]) - 2 * s) as i16;
                    break;
                }
                err = err2;
                skip = true;
                if s != start_step {
                    break;
                }
            }
            if skip {
                break;
            }
            while i32::from(rui.wiener_info.vfilter[p]) + s <= tap_max[p] {
                rui.wiener_info.vfilter[p] = (i32::from(rui.wiener_info.vfilter[p]) + s) as i16;
                rui.wiener_info.vfilter[win - p - 1] =
                    (i32::from(rui.wiener_info.vfilter[win - p - 1]) + s) as i16;
                rui.wiener_info.vfilter[halfwin] =
                    (i32::from(rui.wiener_info.vfilter[halfwin]) - 2 * s) as i16;
                let err2 = eval_unit(rui);
                if err2 > err {
                    rui.wiener_info.vfilter[p] = (i32::from(rui.wiener_info.vfilter[p]) - s) as i16;
                    rui.wiener_info.vfilter[win - p - 1] =
                        (i32::from(rui.wiener_info.vfilter[win - p - 1]) - s) as i16;
                    rui.wiener_info.vfilter[halfwin] =
                        (i32::from(rui.wiener_info.vfilter[halfwin]) + 2 * s) as i16;
                    break;
                }
                err = err2;
                if s != start_step {
                    break;
                }
            }
        }
        s >>= 1;
    }
    err
}

#[inline]
fn rd_cost_lr(bits: i64, sse: i64, rdmult: i32, bit_depth: u32) -> f64 {
    let shift = 2_u32.wrapping_mul(bit_depth.wrapping_sub(8));
    (bits >> 4) as f64 * rdmult as f64 / (1 << AV1_PROB_COST_SHIFT) as f64
        + (sse >> shift) as f64 * (1 << RDDIV_BITS) as f64
}

#[inline]
fn derive_flags_for_lr_processing(lpf_sf: &LOOP_FILTER_SPEED_FEATURES) -> [bool; 4] {
    let is_wiener_disabled = lpf_sf.disable_wiener_filter;
    let is_sgr_disabled = lpf_sf.disable_sgr_filter;
    [
        is_wiener_disabled && is_sgr_disabled,
        is_wiener_disabled,
        is_sgr_disabled,
        is_wiener_disabled || is_sgr_disabled,
    ]
}

#[inline]
fn build_unit_info_safe(
    frame_rtype: RestorationType,
    rusi: &RestUnitSearchInfo,
) -> RestorationUnitInfo {
    c_assert!(
        frame_rtype > 0,
        c"frame_rtype > 0",
        c"upstream/aom/av1/encoder/pickrst.c",
        1859,
        c"copy_unit_info"
    );
    let mut rui = default_restoration_unit_info();
    rui.restoration_type = rusi.best_rtype[(frame_rtype - 1) as usize];
    if rui.restoration_type == RESTORE_WIENER {
        rui.wiener_info = rusi.wiener;
    } else {
        rui.sgrproj_info = rusi.sgrproj;
    }
    rui
}

#[inline]
fn compute_restoration_unit_limits(
    rrow: i32,
    rcol: i32,
    ru_size: i32,
    ext_size: i32,
    plane_w: i32,
    plane_h: i32,
    ss_y: i32,
) -> RestorationTileLimits {
    let y0 = rrow * ru_size;
    let remaining_h = plane_h - y0;
    let h = if remaining_h < ext_size {
        remaining_h
    } else {
        ru_size
    };
    let mut v_start = y0;
    let mut v_end = y0 + h;
    c_assert!(
        v_end <= plane_h,
        c"limits.v_end <= plane_h",
        c"upstream/aom/av1/encoder/pickrst.c",
        1927,
        c"restoration_search"
    );
    let voffset = RESTORATION_UNIT_OFFSET >> ss_y;
    v_start = 0.max(v_start - voffset);
    if v_end < plane_h {
        v_end -= voffset;
    }

    let x0 = rcol * ru_size;
    let remaining_w = plane_w - x0;
    let w = if remaining_w < ext_size {
        remaining_w
    } else {
        ru_size
    };
    let h_start = x0;
    let h_end = x0 + w;
    c_assert!(
        h_end <= plane_w,
        c"limits.h_end <= plane_w",
        c"upstream/aom/av1/encoder/pickrst.c",
        1940,
        c"restoration_search"
    );

    RestorationTileLimits {
        h_start,
        h_end,
        v_start,
        v_end,
    }
}

fn evaluate_switchable_unit(
    rsc: &mut RestSearchCtxt,
    rusi: &mut RestUnitSearchInfo,
    mode_costs: &ModeCosts,
    rdmult: i32,
    bit_depth: u32,
    lpf_sf: &LOOP_FILTER_SPEED_FEATURES,
) {
    let wiener_win = if rsc.plane == AOM_PLANE_Y {
        WIENER_WIN
    } else {
        WIENER_WIN_CHROMA
    };
    let mut best_cost = 0.0_f64;
    let mut best_bits = 0_i64;
    let mut best_rtype = RESTORE_NONE;

    for r in 0..RESTORE_SWITCHABLE_TYPES {
        if r > RESTORE_NONE && rsc.sse[r as usize] > rsc.sse[RESTORE_NONE as usize] {
            continue;
        }
        let sse = rsc.sse[r as usize];
        let coeff_pcost: i64 = match r {
            RESTORE_NONE => 0,
            RESTORE_WIENER => i64::from(count_wiener_bits_safe(
                wiener_win,
                &rusi.wiener,
                &rsc.switchable_ref_wiener,
            )),
            RESTORE_SGRPROJ => i64::from(count_sgrproj_bits_safe(
                &rusi.sgrproj,
                &rsc.switchable_ref_sgrproj,
            )),
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/pickrst.c",
                    1820,
                    c"search_switchable"
                );
                0
            }
        };
        let coeff_bits = coeff_pcost << AV1_PROB_COST_SHIFT;
        let bits = i64::from(mode_costs.switchable_restore_cost[r as usize]) + coeff_bits;
        let mut cost = rd_cost_lr(bits, sse, rdmult, bit_depth);
        if r == RESTORE_SGRPROJ && rusi.sgrproj.ep < 10 {
            cost *= 1.0 + DUAL_SGR_PENALTY_MULT * f64::from(lpf_sf.dual_sgr_penalty_level);
        }
        if r == RESTORE_WIENER || r == RESTORE_SGRPROJ {
            cost *= 1.0 + WIENER_SGR_PENALTY_MULT * f64::from(lpf_sf.switchable_lr_with_bias_level);
        }
        if r == 0 || cost < best_cost {
            best_cost = cost;
            best_bits = bits;
            best_rtype = r;
        }
    }

    rusi.best_rtype[(RESTORE_SWITCHABLE - 1) as usize] = best_rtype;
    rsc.total_sse[RESTORE_SWITCHABLE as usize] += rsc.sse[best_rtype as usize];
    rsc.total_bits[RESTORE_SWITCHABLE as usize] += best_bits;
    if best_rtype == RESTORE_WIENER {
        rsc.switchable_ref_wiener = rusi.wiener;
    }
    if best_rtype == RESTORE_SGRPROJ {
        rsc.switchable_ref_sgrproj = rusi.sgrproj;
    }
}

fn select_best_plane_rtype(
    total_bits: &[i64; 4],
    total_sse: &[i64; 4],
    plane_num_units: i32,
    disable_lr_filter: &[bool; 4],
    switchable_lr_with_bias_level: i32,
    rdmult: i32,
    bit_depth: u32,
) -> RestorationType {
    let num_rtypes = if plane_num_units > 1 {
        RESTORE_TYPES
    } else {
        RESTORE_SWITCHABLE_TYPES
    };
    let mut best_cost_this_plane = f64::MAX;
    let mut best_rtype = RESTORE_NONE;
    for r in 0..num_rtypes {
        if disable_lr_filter[r as usize] {
            continue;
        }
        if switchable_lr_with_bias_level > 0 && (r == RESTORE_WIENER || r == RESTORE_SGRPROJ) {
            continue;
        }
        let cost = rd_cost_lr(
            total_bits[r as usize],
            total_sse[r as usize],
            rdmult,
            bit_depth,
        );
        if cost < best_cost_this_plane {
            best_cost_this_plane = cost;
            best_rtype = r;
        }
    }
    best_rtype
}

#[inline]
fn default_restoration_unit_info() -> RestorationUnitInfo {
    RestorationUnitInfo {
        restoration_type: RESTORE_NONE,
        wiener_info: WienerInfo {
            __aom_align_vfilter: [],
            __aom_align_hfilter: [],
            vfilter: [0; 8],
            hfilter: [0; 8],
        },
        sgrproj_info: SgrprojInfo { ep: 0, xqd: [0; 2] },
    }
}

// ---------------------------------------------------------------------------
// Documented unsafe boundary shims and RTCD dispatch adapters
// ---------------------------------------------------------------------------

// SAFETY: `src` must point to a valid 2D buffer covering `[v_start..v_end) x
// [h_start..h_end)` with row stride `stride` and non-empty area.
#[inline]
unsafe fn find_average_u8(
    src: *const u8,
    h_start: i32,
    h_end: i32,
    v_start: i32,
    v_end: i32,
    stride: i32,
) -> u8 {
    let w = (h_end - h_start) as usize;
    let stride_isize = stride as isize;
    let mut sum = 0_u64;
    for i in v_start..v_end {
        let row = core::slice::from_raw_parts(
            src.offset(i as isize * stride_isize + h_start as isize),
            w,
        );
        for &p in row {
            sum = sum.wrapping_add(u64::from(p));
        }
    }
    sum.wrapping_div(((v_end - v_start) * (h_end - h_start)) as u64) as u8
}

// SAFETY: `src` must point to a valid 2D `u16` buffer covering
// `[v_start..v_end) x [h_start..h_end)` with row stride `stride` and non-empty area.
#[inline]
unsafe fn find_average_u16(
    src: *const u16,
    h_start: i32,
    h_end: i32,
    v_start: i32,
    v_end: i32,
    stride: i32,
) -> u16 {
    let w = (h_end - h_start) as usize;
    let stride_isize = stride as isize;
    let mut sum = 0_u64;
    for i in v_start..v_end {
        let row = core::slice::from_raw_parts(
            src.offset(i as isize * stride_isize + h_start as isize),
            w,
        );
        for &p in row {
            sum = sum.wrapping_add(u64::from(p));
        }
    }
    sum.wrapping_div(((v_end - v_start) * (h_end - h_start)) as u64) as u16
}

// SAFETY: `src8` and `dat8` must be valid 8-bit 2D buffers of size
// `width x height` with strides `src_stride` / `dat_stride`; `flt0` (when
// `(*params).r[0] > 0`) and `flt1` (when `(*params).r[1] > 0`) must be valid
// `i32` 2D buffers of size `width x height`; `xq` must point to 2 `i32`s and
// `params` must be valid.
pub unsafe extern "C-unwind" fn av1_lowbd_pixel_proj_error_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    xq: *mut i32,
    params: *const sgr_params_type,
) -> i64 {
    if width <= 0 || height <= 0 {
        return 0;
    }
    let w = width as usize;
    let p = &*params;
    let xq_pair = [*xq, *xq.offset(1)];
    let use_f0 = p.r[0] > 0;
    let use_f1 = p.r[1] > 0;
    let mut err = 0_i64;
    for i in 0..height as isize {
        let src_row = core::slice::from_raw_parts(src8.offset(i * src_stride as isize), w);
        let dat_row = core::slice::from_raw_parts(dat8.offset(i * dat_stride as isize), w);
        let f0_row =
            use_f0.then(|| core::slice::from_raw_parts(flt0.offset(i * flt0_stride as isize), w));
        let f1_row =
            use_f1.then(|| core::slice::from_raw_parts(flt1.offset(i * flt1_stride as isize), w));
        err += lowbd_pixel_proj_error_row(src_row, dat_row, f0_row, f1_row, xq_pair);
    }
    err
}

// SAFETY: `src8` and `dat8` must be `CONVERT_TO_SHORTPTR`-encoded `u16` 2D
// buffers of size `width x height` with strides `src_stride` / `dat_stride`;
// `flt0` (when `(*params).r[0] > 0`) and `flt1` (when `(*params).r[1] > 0`)
// must be valid `i32` 2D buffers; `xq` must point to 2 `i32`s and `params`
// must be valid.
pub unsafe extern "C-unwind" fn av1_highbd_pixel_proj_error_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    xq: *mut i32,
    params: *const sgr_params_type,
) -> i64 {
    if width <= 0 || height <= 0 {
        return 0;
    }
    let w = width as usize;
    let src = CONVERT_TO_SHORTPTR(src8);
    let dat = CONVERT_TO_SHORTPTR(dat8);
    let p = &*params;
    let xq_pair = [*xq, *xq.offset(1)];
    let use_f0 = p.r[0] > 0;
    let use_f1 = p.r[1] > 0;
    let mut err = 0_i64;
    for i in 0..height as isize {
        let src_row = core::slice::from_raw_parts(src.offset(i * src_stride as isize), w);
        let dat_row = core::slice::from_raw_parts(dat.offset(i * dat_stride as isize), w);
        let f0_row =
            use_f0.then(|| core::slice::from_raw_parts(flt0.offset(i * flt0_stride as isize), w));
        let f1_row =
            use_f1.then(|| core::slice::from_raw_parts(flt1.offset(i * flt1_stride as isize), w));
        err += highbd_pixel_proj_error_row(src_row, dat_row, f0_row, f1_row, xq_pair);
    }
    err
}

// SAFETY: `src8` and `dat8` must be valid 8-bit 2D buffers of size
// `width x height`; `flt0` (when `r[0] > 0`) and `flt1` (when `r[1] > 0`) must
// be valid `i32` 2D buffers; `H` must point to 2 `[i64; 2]` rows, `C` to 2
// `i64` elements, and `params` must be valid.
pub unsafe extern "C-unwind" fn av1_calc_proj_params_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    H: *mut [i64; 2],
    C: *mut i64,
    params: *const sgr_params_type,
) {
    let p = &*params;
    if p.r[0] <= 0 && p.r[1] <= 0 {
        return;
    }
    let w = width as usize;
    let size = i64::from(width) * i64::from(height);
    let mut h_acc = [*H, *H.offset(1)];
    let mut c_acc = [*C, *C.offset(1)];
    let use_f0 = p.r[0] > 0;
    let use_f1 = p.r[1] > 0;
    for i in 0..height as isize {
        let src_row = core::slice::from_raw_parts(src8.offset(i * src_stride as isize), w);
        let dat_row = core::slice::from_raw_parts(dat8.offset(i * dat_stride as isize), w);
        let f0_row =
            use_f0.then(|| core::slice::from_raw_parts(flt0.offset(i * flt0_stride as isize), w));
        let f1_row =
            use_f1.then(|| core::slice::from_raw_parts(flt1.offset(i * flt1_stride as isize), w));
        calc_proj_params_row(src_row, dat_row, f0_row, f1_row, &mut h_acc, &mut c_acc);
    }
    finalize_proj_params(&mut h_acc, &mut c_acc, size, p);
    *H = h_acc[0];
    *H.offset(1) = h_acc[1];
    *C = c_acc[0];
    *C.offset(1) = c_acc[1];
}

// SAFETY: `src8` and `dat8` must be `CONVERT_TO_SHORTPTR`-encoded `u16` 2D
// buffers of size `width x height`; `flt0` (when `r[0] > 0`) and `flt1` (when
// `r[1] > 0`) must be valid `i32` 2D buffers; `H` must point to 2 `[i64; 2]`
// rows, `C` to 2 `i64` elements, and `params` must be valid.
pub unsafe extern "C-unwind" fn av1_calc_proj_params_high_bd_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    H: *mut [i64; 2],
    C: *mut i64,
    params: *const sgr_params_type,
) {
    let p = &*params;
    if p.r[0] <= 0 && p.r[1] <= 0 {
        return;
    }
    let w = width as usize;
    let size = i64::from(width) * i64::from(height);
    let src = CONVERT_TO_SHORTPTR(src8);
    let dat = CONVERT_TO_SHORTPTR(dat8);
    let mut h_acc = [*H, *H.offset(1)];
    let mut c_acc = [*C, *C.offset(1)];
    let use_f0 = p.r[0] > 0;
    let use_f1 = p.r[1] > 0;
    for i in 0..height as isize {
        let src_row = core::slice::from_raw_parts(src.offset(i * src_stride as isize), w);
        let dat_row = core::slice::from_raw_parts(dat.offset(i * dat_stride as isize), w);
        let f0_row =
            use_f0.then(|| core::slice::from_raw_parts(flt0.offset(i * flt0_stride as isize), w));
        let f1_row =
            use_f1.then(|| core::slice::from_raw_parts(flt1.offset(i * flt1_stride as isize), w));
        calc_proj_params_row(src_row, dat_row, f0_row, f1_row, &mut h_acc, &mut c_acc);
    }
    finalize_proj_params(&mut h_acc, &mut c_acc, size, p);
    *H = h_acc[0];
    *H.offset(1) = h_acc[1];
    *C = c_acc[0];
    *C.offset(1) = c_acc[1];
}

// SAFETY: `dgd` must cover `[v_start - halfwin..v_end + halfwin) x
// [h_start - halfwin..h_end + halfwin)` with stride `dgd_stride`; `src` must
// cover `[v_start..v_end) x [h_start..h_end)` with stride `src_stride`; `M`
// must point to `wiener_win^2` writable `i64`s and `H` to `wiener_win^4`
// writable `i64`s (`wiener_win` <= 7).
pub unsafe extern "C-unwind" fn av1_compute_stats_c(
    wiener_win: i32,
    dgd: *const u8,
    src: *const u8,
    _dgd_avg: *mut i16,
    _src_avg: *mut i16,
    h_start: i32,
    h_end: i32,
    v_start: i32,
    v_end: i32,
    dgd_stride: i32,
    src_stride: i32,
    M: *mut i64,
    H: *mut i64,
    use_downsampled_wiener_stats: i32,
) {
    let win = wiener_win as usize;
    let win2 = win * win;
    let halfwin = wiener_win >> 1;
    let w = (h_end - h_start) as usize;
    let dgd_row_len = w + win - 1;
    let avg = find_average_u8(dgd, h_start, h_end, v_start, v_end, dgd_stride);

    let m_slice = core::slice::from_raw_parts_mut(M, win2);
    let h_slice = core::slice::from_raw_parts_mut(H, win2 * win2);
    m_slice.fill(0);
    h_slice.fill(0);

    let mut m_row = [0_i32; 49];
    let mut h_row = [0_i32; 2401];
    let mut downsample_factor = if use_downsampled_wiener_stats != 0 {
        WIENER_STATS_DOWNSAMPLE_FACTOR
    } else {
        1
    };
    let dgd_stride_isize = dgd_stride as isize;
    let src_stride_isize = src_stride as isize;

    let mut i = v_start;
    while i < v_end {
        if use_downsampled_wiener_stats != 0 && v_end - i < WIENER_STATS_DOWNSAMPLE_FACTOR {
            downsample_factor = v_end - i;
        }
        m_row.fill(0);
        h_row.fill(0);

        let src_row = core::slice::from_raw_parts(
            src.offset(i as isize * src_stride_isize + h_start as isize),
            w,
        );
        let mut dgd_rows: [&[u8]; 7] = [&[]; 7];
        for (idx, slot) in dgd_rows.iter_mut().enumerate().take(win) {
            let l = idx as i32 - halfwin;
            *slot = core::slice::from_raw_parts(
                dgd.offset((i + l) as isize * dgd_stride_isize + (h_start - halfwin) as isize),
                dgd_row_len,
            );
        }
        acc_stat_one_line_u8(&dgd_rows[..win], src_row, avg, win, &mut m_row, &mut h_row);

        let factor = i64::from(downsample_factor);
        for k in 0..win2 {
            m_slice[k] += i64::from(m_row[k]) * factor;
            for l in k..win2 {
                h_slice[k * win2 + l] += i64::from(h_row[k * win2 + l]) * factor;
            }
        }
        i += downsample_factor;
    }

    mirror_upper_triangle(h_slice, win2);
}

// SAFETY: `dgd8` and `src8` must be `CONVERT_TO_SHORTPTR`-encoded `u16` buffers
// covering `[v_start - halfwin..v_end + halfwin) x [h_start - halfwin..h_end + halfwin)`
// and `[v_start..v_end) x [h_start..h_end)` respectively; `M` must point to
// `wiener_win^2` writable `i64`s and `H` to `wiener_win^4` writable `i64`s.
pub unsafe extern "C-unwind" fn av1_compute_stats_highbd_c(
    wiener_win: i32,
    dgd8: *const u8,
    src8: *const u8,
    _dgd_avg: *mut i16,
    _src_avg: *mut i16,
    h_start: i32,
    h_end: i32,
    v_start: i32,
    v_end: i32,
    dgd_stride: i32,
    src_stride: i32,
    M: *mut i64,
    H: *mut i64,
    bit_depth: aom_bit_depth_t,
) {
    let win = wiener_win as usize;
    let win2 = win * win;
    let halfwin = wiener_win >> 1;
    let w = (h_end - h_start) as usize;
    let dgd_row_len = w + win - 1;
    let src = CONVERT_TO_SHORTPTR(src8);
    let dgd = CONVERT_TO_SHORTPTR(dgd8);
    let avg = find_average_u16(dgd, h_start, h_end, v_start, v_end, dgd_stride);
    let bit_depth_divider: i64 = if bit_depth == AOM_BITS_12 {
        16
    } else if bit_depth == AOM_BITS_10 {
        4
    } else {
        1
    };

    let m_slice = core::slice::from_raw_parts_mut(M, win2);
    let h_slice = core::slice::from_raw_parts_mut(H, win2 * win2);
    m_slice.fill(0);
    h_slice.fill(0);

    let dgd_stride_isize = dgd_stride as isize;
    let src_stride_isize = src_stride as isize;

    for i in v_start..v_end {
        let src_row = core::slice::from_raw_parts(
            src.offset(i as isize * src_stride_isize + h_start as isize),
            w,
        );
        let mut dgd_rows: [&[u16]; 7] = [&[]; 7];
        for (idx, slot) in dgd_rows.iter_mut().enumerate().take(win) {
            let l = idx as i32 - halfwin;
            *slot = core::slice::from_raw_parts(
                dgd.offset((i + l) as isize * dgd_stride_isize + (h_start - halfwin) as isize),
                dgd_row_len,
            );
        }
        acc_stat_one_line_u16(&dgd_rows[..win], src_row, avg, win, m_slice, h_slice);
    }

    for k in 0..win2 {
        m_slice[k] /= bit_depth_divider;
        h_slice[k * win2 + k] /= bit_depth_divider;
        for l in (k + 1)..win2 {
            h_slice[k * win2 + l] /= bit_depth_divider;
            h_slice[l * win2 + k] = h_slice[k * win2 + l];
        }
    }
}

// SAFETY: `limits`, `src`, and `dst` must point to valid structures; `plane`
// must be in `0..=2` and `highbd` in `0..=1`.
unsafe fn sse_restoration_unit(
    limits: &RestorationTileLimits,
    src: *const YV12_BUFFER_CONFIG,
    dst: *const YV12_BUFFER_CONFIG,
    plane: i32,
    highbd: i32,
) -> i64 {
    sse_part_extractors[(3 * highbd + plane) as usize].expect("non-null function pointer")(
        src,
        dst,
        limits.h_start,
        limits.h_end - limits.h_start,
        limits.v_start,
        limits.v_end - limits.v_start,
    )
}

// SAFETY: `limits` and `src` must point to valid structures; `plane` must be
// in `0..=2` and `highbd` in `0..=1`.
unsafe fn var_restoration_unit(
    limits: &RestorationTileLimits,
    src: *const YV12_BUFFER_CONFIG,
    plane: i32,
    highbd: i32,
) -> u64 {
    var_part_extractors[(3 * highbd + plane) as usize].expect("non-null function pointer")(
        src,
        limits.h_start,
        limits.h_end - limits.h_start,
        limits.v_start,
        limits.v_end - limits.v_start,
    )
}

// SAFETY: `rsc` must contain valid pointers to `cm`, `src`, `dst`, and frame
// buffers with valid restoration boundaries and `rst_tmpbuf`.
unsafe fn try_restoration_unit(
    rsc: &RestSearchCtxt,
    limits: &RestorationTileLimits,
    rui: &RestorationUnitInfo,
) -> i64 {
    let cm = rsc.cm;
    let plane = rsc.plane;
    let is_uv = i32::from(plane > 0);
    let boundaries_ptr = &raw const (*cm).rst_info[plane as usize].boundaries;
    let mut rlbs = RestorationLineBuffers {
        tmp_save_above: [[0; 392]; 3],
        tmp_save_below: [[0; 392]; 3],
    };
    let seq = &*(*cm).seq_params;
    let bit_depth = seq.bit_depth as i32;
    let highbd = seq.use_highbitdepth as i32;
    let ss_x = i32::from(is_uv != 0 && seq.subsampling_x != 0);
    let ss_y = i32::from(is_uv != 0 && seq.subsampling_y != 0);
    let fts_ptr = &raw const (*(*cm).cur_frame).buf;
    let src_buf = (*fts_ptr).c2rust_unnamed_4.buffers[plane as usize];
    let src_stride = (*fts_ptr).c2rust_unnamed_3.strides[is_uv as usize];
    let dst_buf = (*rsc.dst).c2rust_unnamed_4.buffers[plane as usize];
    let dst_stride = (*rsc.dst).c2rust_unnamed_3.strides[is_uv as usize];
    av1_loop_restoration_filter_unit(
        limits,
        rui,
        boundaries_ptr,
        &raw mut rlbs,
        rsc.plane_w,
        rsc.plane_h,
        ss_x,
        ss_y,
        highbd,
        bit_depth,
        src_buf,
        src_stride,
        dst_buf,
        dst_stride,
        (*cm).rst_tmpbuf,
        0,
        (*cm).error,
    );
    sse_restoration_unit(limits, rsc.src, rsc.dst, plane, highbd)
}

// SAFETY: `dat8` must be valid for `width x height` with stride `dat_stride`
// and restoration border; `flt0` and `flt1` must be writable `i32` buffers with
// stride `flt_stride`; `av1_selfguided_restoration` RTCD pointer must be valid.
#[allow(clippy::too_many_arguments)]
unsafe fn apply_sgr(
    sgr_params_idx: i32,
    dat8: *const u8,
    width: i32,
    height: i32,
    dat_stride: i32,
    use_highbd: i32,
    bit_depth: i32,
    pu_width: i32,
    pu_height: i32,
    flt0: *mut i32,
    flt1: *mut i32,
    flt_stride: i32,
    error_info: *mut aom_internal_error_info,
) {
    let sgr_fn = av1_selfguided_restoration.expect("non-null function pointer");
    let flt_stride_isize = flt_stride as isize;
    let dat_stride_isize = dat_stride as isize;
    let mut i = 0;
    while i < height {
        let h = pu_height.min(height - i);
        let flt0_row = flt0.offset(i as isize * flt_stride_isize);
        let flt1_row = flt1.offset(i as isize * flt_stride_isize);
        let dat8_row = dat8.offset(i as isize * dat_stride_isize);
        let mut j = 0;
        while j < width {
            let w = pu_width.min(width - j);
            if sgr_fn(
                dat8_row.offset(j as isize),
                w,
                h,
                dat_stride,
                flt0_row.offset(j as isize),
                flt1_row.offset(j as isize),
                flt_stride,
                sgr_params_idx,
                bit_depth,
                use_highbd,
            ) != 0
            {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Error allocating buffer in av1_selfguided_restoration\0"
                        .as_ptr()
                        .cast(),
                );
            }
            j += pu_width;
        }
        i += pu_height;
    }
}

// SAFETY: `dat8`, `src8`, and `rstbuf` (at least `2 * RESTORATION_UNITPELS_MAX`
// `i32`s) must be valid for the unit dimensions and strides; `error_info` must
// be valid.
#[allow(clippy::too_many_arguments)]
unsafe fn search_selfguided_restoration(
    dat8: *const u8,
    width: i32,
    height: i32,
    dat_stride: i32,
    src8: *const u8,
    src_stride: i32,
    use_highbitdepth: i32,
    bit_depth: i32,
    pu_width: i32,
    pu_height: i32,
    rstbuf: *mut i32,
    enable_sgr_ep_pruning: i32,
    error_info: *mut aom_internal_error_info,
) -> SgrprojInfo {
    let flt0 = rstbuf;
    let flt1 = flt0.offset(RESTORATION_UNITPELS_MAX as isize);
    let flt_stride = ((width + 7) & !7) + 8;
    c_assert!(
        pu_width == (64 >> 1) || pu_width == 64,
        c"pu_width == (RESTORATION_PROC_UNIT_SIZE >> 1) || pu_width == RESTORATION_PROC_UNIT_SIZE",
        c"upstream/aom/av1/encoder/pickrst.c",
        830,
        c"search_selfguided_restoration"
    );
    c_assert!(
        pu_height == (64 >> 1) || pu_height == 64,
        c"pu_height == (RESTORATION_PROC_UNIT_SIZE >> 1) || pu_height == RESTORATION_PROC_UNIT_SIZE",
        c"upstream/aom/av1/encoder/pickrst.c",
        832,
        c"search_selfguided_restoration"
    );

    search_selfguided_restoration_core(enable_sgr_ep_pruning, |ep| {
        apply_sgr(
            ep,
            dat8,
            width,
            height,
            dat_stride,
            use_highbitdepth,
            bit_depth,
            pu_width,
            pu_height,
            flt0,
            flt1,
            flt_stride,
            error_info,
        );
        let params = &av1_sgr_params[ep as usize];
        let mut h = [[0_i64; 2]; 2];
        let mut c = [0_i64; 2];
        if use_highbitdepth == 0 {
            av1_calc_proj_params_c(
                src8,
                width,
                height,
                src_stride,
                dat8,
                dat_stride,
                flt0,
                flt_stride,
                flt1,
                flt_stride,
                h.as_mut_ptr(),
                c.as_mut_ptr(),
                params,
            );
        } else {
            av1_calc_proj_params_high_bd_c(
                src8,
                width,
                height,
                src_stride,
                dat8,
                dat_stride,
                flt0,
                flt_stride,
                flt1,
                flt_stride,
                h.as_mut_ptr(),
                c.as_mut_ptr(),
                params,
            );
        }
        let exq = solve_proj_subspace(&h, &c, params);
        let mut exqd = encode_xq_safe(exq, params);
        let err = finer_search_pixel_proj_error_core(2, &mut exqd, params, |cand_xqd| {
            let mut xq = decode_xq_pair(cand_xqd, params);
            if use_highbitdepth != 0 {
                av1_highbd_pixel_proj_error_c(
                    src8,
                    width,
                    height,
                    src_stride,
                    dat8,
                    dat_stride,
                    flt0,
                    flt_stride,
                    flt1,
                    flt_stride,
                    xq.as_mut_ptr(),
                    params,
                )
            } else {
                av1_lowbd_pixel_proj_error_c(
                    src8,
                    width,
                    height,
                    src_stride,
                    dat8,
                    dat_stride,
                    flt0,
                    flt_stride,
                    flt1,
                    flt_stride,
                    xq.as_mut_ptr(),
                    params,
                )
            }
        });
        (err, exqd)
    })
}

// SAFETY: `rsc` must be initialized by `init_rsc`; `rest_unit_idx` must be in
// bounds of `rsc.rusi`; `tmpbuf` and `error_info` must be valid.
unsafe fn search_sgrproj(
    limits: &RestorationTileLimits,
    rest_unit_idx: i32,
    rsc: &mut RestSearchCtxt,
    tmpbuf: *mut i32,
    error_info: *mut aom_internal_error_info,
) {
    let rusi = &mut *rsc.rusi.offset(rest_unit_idx as isize);
    let x = &*rsc.x;
    let seq = &*(*rsc.cm).seq_params;
    let lpf_sf = &*rsc.lpf_sf;
    let highbd = seq.use_highbitdepth as i32;
    let bit_depth = seq.bit_depth;
    let bits_none = i64::from(x.mode_costs.sgrproj_restore_cost[0]);

    if rsc.skip_sgr_eval != 0 {
        rsc.total_bits[RESTORE_SGRPROJ as usize] += bits_none;
        rsc.total_sse[RESTORE_SGRPROJ as usize] += rsc.sse[RESTORE_NONE as usize];
        rusi.best_rtype[(RESTORE_SGRPROJ - 1) as usize] = RESTORE_NONE;
        rsc.sse[RESTORE_SGRPROJ as usize] = i64::MAX;
        return;
    }

    let dgd_start = rsc
        .dgd_buffer
        .offset(limits.v_start as isize * rsc.dgd_stride as isize + limits.h_start as isize);
    let src_start = rsc
        .src_buffer
        .offset(limits.v_start as isize * rsc.src_stride as isize + limits.h_start as isize);
    let is_uv = rsc.plane > 0;
    let ss_x = i32::from(is_uv && seq.subsampling_x != 0);
    let ss_y = i32::from(is_uv && seq.subsampling_y != 0);
    let procunit_width = RESTORATION_PROC_UNIT_SIZE >> ss_x;
    let procunit_height = RESTORATION_PROC_UNIT_SIZE >> ss_y;

    rusi.sgrproj = search_selfguided_restoration(
        dgd_start,
        limits.h_end - limits.h_start,
        limits.v_end - limits.v_start,
        rsc.dgd_stride,
        src_start,
        rsc.src_stride,
        highbd,
        bit_depth as i32,
        procunit_width,
        procunit_height,
        tmpbuf,
        lpf_sf.enable_sgr_ep_pruning,
        error_info,
    );

    let mut rui = default_restoration_unit_info();
    rui.restoration_type = RESTORE_SGRPROJ;
    rui.sgrproj_info = rusi.sgrproj;
    rsc.sse[RESTORE_SGRPROJ as usize] = try_restoration_unit(rsc, limits, &rui);

    let bits_sgr = i64::from(
        x.mode_costs.sgrproj_restore_cost[1]
            + (count_sgrproj_bits_safe(&rusi.sgrproj, &rsc.ref_sgrproj) << AV1_PROB_COST_SHIFT),
    );
    let cost_none = rd_cost_lr(
        bits_none,
        rsc.sse[RESTORE_NONE as usize],
        x.rdmult,
        bit_depth,
    );
    let mut cost_sgr = rd_cost_lr(
        bits_sgr,
        rsc.sse[RESTORE_SGRPROJ as usize],
        x.rdmult,
        bit_depth,
    );
    if rusi.sgrproj.ep < 10 {
        cost_sgr *= 1.0 + DUAL_SGR_PENALTY_MULT * f64::from(lpf_sf.dual_sgr_penalty_level);
    }

    let rtype = if cost_sgr < cost_none {
        RESTORE_SGRPROJ
    } else {
        RESTORE_NONE
    };
    rusi.best_rtype[(RESTORE_SGRPROJ - 1) as usize] = rtype;
    rsc.total_sse[RESTORE_SGRPROJ as usize] += rsc.sse[rtype as usize];
    rsc.total_bits[RESTORE_SGRPROJ as usize] += if cost_sgr < cost_none {
        bits_sgr
    } else {
        bits_none
    };
    if cost_sgr < cost_none {
        rsc.ref_sgrproj = rusi.sgrproj;
    }
}

// SAFETY: `rsc` must be initialized by `init_rsc`; `rest_unit_idx` must be in
// bounds of `rsc.rusi`.
unsafe fn search_wiener(
    limits: &RestorationTileLimits,
    rest_unit_idx: i32,
    rsc: &mut RestSearchCtxt,
) {
    let rusi = &mut *rsc.rusi.offset(rest_unit_idx as isize);
    let x = &*rsc.x;
    let cm = rsc.cm;
    let seq = &*(*cm).seq_params;
    let lpf_sf = &*rsc.lpf_sf;
    let bits_none = i64::from(x.mode_costs.wiener_restore_cost[0]);

    if lpf_sf.prune_wiener_based_on_src_var != 0 {
        let scale = [0, 1, 2];
        let qs = (av1_dc_quant_QTX((*cm).quant_params.base_qindex, 0, seq.bit_depth) as i32) >> 3;
        let thresh = ((qs * qs * scale[lpf_sf.prune_wiener_based_on_src_var as usize]) >> 4) as u64;
        let src_var = var_restoration_unit(limits, rsc.src, rsc.plane, seq.use_highbitdepth as i32);
        if src_var < thresh || rsc.sse[RESTORE_NONE as usize] == 0 {
            rsc.total_bits[RESTORE_WIENER as usize] += bits_none;
            rsc.total_sse[RESTORE_WIENER as usize] += rsc.sse[RESTORE_NONE as usize];
            rusi.best_rtype[(RESTORE_WIENER - 1) as usize] = RESTORE_NONE;
            rsc.sse[RESTORE_WIENER as usize] = i64::MAX;
            if lpf_sf.prune_sgr_based_on_wiener == 2 {
                rsc.skip_sgr_eval = 1;
            }
            return;
        }
    }

    let wiener_win = if rsc.plane == AOM_PLANE_Y {
        WIENER_WIN
    } else {
        WIENER_WIN_CHROMA
    };
    let reduced_wiener_win = if lpf_sf.reduce_wiener_window_size != 0 {
        if rsc.plane == AOM_PLANE_Y {
            WIENER_WIN_REDUCED
        } else {
            WIENER_WIN_CHROMA
        }
    } else {
        wiener_win
    };

    let mut m = [0_i64; 49];
    let mut h = [0_i64; 2401];
    let mut vfilter = [0_i32; 7];
    let mut hfilter = [0_i32; 7];

    if seq.use_highbitdepth != 0 {
        av1_compute_stats_highbd_c(
            reduced_wiener_win,
            rsc.dgd_buffer,
            rsc.src_buffer,
            rsc.dgd_avg,
            rsc.src_avg,
            limits.h_start,
            limits.h_end,
            limits.v_start,
            limits.v_end,
            rsc.dgd_stride,
            rsc.src_stride,
            m.as_mut_ptr(),
            h.as_mut_ptr(),
            seq.bit_depth,
        );
    } else {
        av1_compute_stats_c(
            reduced_wiener_win,
            rsc.dgd_buffer,
            rsc.src_buffer,
            rsc.dgd_avg,
            rsc.src_avg,
            limits.h_start,
            limits.h_end,
            limits.v_start,
            limits.v_end,
            rsc.dgd_stride,
            rsc.src_stride,
            m.as_mut_ptr(),
            h.as_mut_ptr(),
            lpf_sf.use_downsampled_wiener_stats,
        );
    }

    let win_usize = reduced_wiener_win as usize;
    wiener_decompose_sep_sym_safe(win_usize, &m, &h, &mut vfilter, &mut hfilter);

    let mut rui = default_restoration_unit_info();
    rui.restoration_type = RESTORE_WIENER;
    finalize_sym_filter_safe(win_usize, &vfilter, &mut rui.wiener_info.vfilter);
    finalize_sym_filter_safe(win_usize, &hfilter, &mut rui.wiener_info.hfilter);

    if compute_score_safe(
        win_usize,
        &m,
        &h,
        &rui.wiener_info.vfilter,
        &rui.wiener_info.hfilter,
    ) > 0
    {
        rsc.total_bits[RESTORE_WIENER as usize] += bits_none;
        rsc.total_sse[RESTORE_WIENER as usize] += rsc.sse[RESTORE_NONE as usize];
        rusi.best_rtype[(RESTORE_WIENER - 1) as usize] = RESTORE_NONE;
        rsc.sse[RESTORE_WIENER as usize] = i64::MAX;
        if lpf_sf.prune_sgr_based_on_wiener == 2 {
            rsc.skip_sgr_eval = 1;
        }
        return;
    }

    rsc.sse[RESTORE_WIENER as usize] = finer_search_wiener_core(
        &mut rui,
        reduced_wiener_win,
        lpf_sf.disable_wiener_coeff_refine_search,
        |cand| try_restoration_unit(rsc, limits, cand),
    );
    rusi.wiener = rui.wiener_info;

    if reduced_wiener_win != WIENER_WIN {
        c_assert!(
            rui.wiener_info.vfilter[0] == 0
                && rui.wiener_info.vfilter[(WIENER_WIN - 1) as usize] == 0,
            c"rui.wiener_info.vfilter[0] == 0 && rui.wiener_info.vfilter[WIENER_WIN - 1] == 0",
            c"upstream/aom/av1/encoder/pickrst.c",
            1713,
            c"search_wiener"
        );
        c_assert!(
            rui.wiener_info.hfilter[0] == 0
                && rui.wiener_info.hfilter[(WIENER_WIN - 1) as usize] == 0,
            c"rui.wiener_info.hfilter[0] == 0 && rui.wiener_info.hfilter[WIENER_WIN - 1] == 0",
            c"upstream/aom/av1/encoder/pickrst.c",
            1715,
            c"search_wiener"
        );
    }

    let bits_wiener = i64::from(
        x.mode_costs.wiener_restore_cost[1]
            + (count_wiener_bits_safe(wiener_win, &rusi.wiener, &rsc.ref_wiener)
                << AV1_PROB_COST_SHIFT),
    );
    let cost_none = rd_cost_lr(
        bits_none,
        rsc.sse[RESTORE_NONE as usize],
        x.rdmult,
        seq.bit_depth,
    );
    let cost_wiener = rd_cost_lr(
        bits_wiener,
        rsc.sse[RESTORE_WIENER as usize],
        x.rdmult,
        seq.bit_depth,
    );
    let rtype = if cost_wiener < cost_none {
        RESTORE_WIENER
    } else {
        RESTORE_NONE
    };
    rusi.best_rtype[(RESTORE_WIENER - 1) as usize] = rtype;

    if lpf_sf.prune_sgr_based_on_wiener == 1 {
        rsc.skip_sgr_eval = u8::from(cost_wiener > 1.01_f64 * cost_none);
    } else if lpf_sf.prune_sgr_based_on_wiener == 2 {
        rsc.skip_sgr_eval =
            u8::from(rusi.best_rtype[(RESTORE_WIENER - 1) as usize] == RESTORE_NONE);
    }
    rsc.total_sse[RESTORE_WIENER as usize] += rsc.sse[rtype as usize];
    rsc.total_bits[RESTORE_WIENER as usize] += if cost_wiener < cost_none {
        bits_wiener
    } else {
        bits_none
    };
    if cost_wiener < cost_none {
        rsc.ref_wiener = rusi.wiener;
    }
}

// SAFETY: `cm` and `rsc` must be initialized by `init_rsc`; all unit buffers
// and `cm->rst_tmpbuf` must be allocated.
unsafe fn restoration_search(
    cm: *mut AV1_COMMON,
    plane: i32,
    rsc: &mut RestSearchCtxt,
    disable_lr_filter: &[bool; 4],
) {
    let seq = &*(*cm).seq_params;
    let sb_size = seq.sb_size;
    let mib_size_log2 = seq.mib_size_log2;
    let tiles = &(*cm).tiles;
    let is_uv = i32::from(plane > 0);
    let ss_y = i32::from(is_uv != 0 && seq.subsampling_y != 0);
    let rsi = &(*cm).rst_info[plane as usize];
    let ru_size = rsi.restoration_unit_size;
    let ext_size = ru_size * 3 / 2;
    let horz_units = rsi.horz_units;
    let plane_num_units = rsi.num_rest_units;
    let mut plane_w = 0;
    let mut plane_h = 0;
    av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);

    let num_rtypes = if plane_num_units > 1 {
        RESTORE_TYPES
    } else {
        RESTORE_SWITCHABLE_TYPES
    };
    rsc.total_sse = [0; 4];
    rsc.total_bits = [0; 4];

    for tile_row in 0..tiles.rows as usize {
        let sb_row_start = tiles.row_start_sb[tile_row];
        let sb_row_end = tiles.row_start_sb[tile_row + 1];
        for tile_col in 0..tiles.cols as usize {
            let sb_col_start = tiles.col_start_sb[tile_col];
            let sb_col_end = tiles.col_start_sb[tile_col + 1];

            set_default_wiener(&raw mut rsc.ref_wiener);
            set_default_sgrproj(&raw mut rsc.ref_sgrproj);
            set_default_wiener(&raw mut rsc.switchable_ref_wiener);
            set_default_sgrproj(&raw mut rsc.switchable_ref_sgrproj);

            for sb_row in sb_row_start..sb_row_end {
                let mi_row = sb_row << mib_size_log2;
                for sb_col in sb_col_start..sb_col_end {
                    let mi_col = sb_col << mib_size_log2;
                    let mut rcol0 = 0;
                    let mut rcol1 = 0;
                    let mut rrow0 = 0;
                    let mut rrow1 = 0;
                    let has_lr_info = av1_loop_restoration_corners_in_sb(
                        cm,
                        plane,
                        mi_row,
                        mi_col,
                        sb_size,
                        &raw mut rcol0,
                        &raw mut rcol1,
                        &raw mut rrow0,
                        &raw mut rrow1,
                    );
                    if has_lr_info == 0 {
                        continue;
                    }
                    for rrow in rrow0..rrow1 {
                        for rcol in rcol0..rcol1 {
                            let limits = compute_restoration_unit_limits(
                                rrow, rcol, ru_size, ext_size, plane_w, plane_h, ss_y,
                            );
                            let unit_idx = rrow * horz_units + rcol;
                            rsc.skip_sgr_eval = 0;
                            for r in 0..num_rtypes {
                                if disable_lr_filter[r as usize] {
                                    continue;
                                }
                                match r {
                                    RESTORE_NONE => {
                                        let highbd = seq.use_highbitdepth as i32;
                                        rsc.sse[RESTORE_NONE as usize] = sse_restoration_unit(
                                            &limits,
                                            rsc.src,
                                            &raw mut (*(*rsc.cm).cur_frame).buf,
                                            rsc.plane,
                                            highbd,
                                        );
                                        rsc.total_sse[RESTORE_NONE as usize] +=
                                            rsc.sse[RESTORE_NONE as usize];
                                    }
                                    RESTORE_WIENER => {
                                        search_wiener(&limits, unit_idx, rsc);
                                    }
                                    RESTORE_SGRPROJ => {
                                        search_sgrproj(
                                            &limits,
                                            unit_idx,
                                            rsc,
                                            (*rsc.cm).rst_tmpbuf,
                                            (*cm).error,
                                        );
                                    }
                                    RESTORE_SWITCHABLE => {
                                        let rusi = &mut *rsc.rusi.offset(unit_idx as isize);
                                        let x = &*rsc.x;
                                        let lpf_sf = &*rsc.lpf_sf;
                                        evaluate_switchable_unit(
                                            rsc,
                                            rusi,
                                            &x.mode_costs,
                                            x.rdmult,
                                            seq.bit_depth,
                                            lpf_sf,
                                        );
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// SAFETY: `cm` and `rsi` must be valid; `(*cm).error` must have an active
// `setjmp` target for fallible `aom_memalign` error reporting. Any previous
// `(*rsi).unit_info` is freed first; if the second allocation fails, the
// freshly stored `(*rsi).unit_info` is cleaned up during compressor teardown.
unsafe fn allocate_search_structs(
    cm: *mut AV1_COMMON,
    rsi: *mut RestorationInfo,
    is_uv: i32,
    min_luma_unit_size: i32,
) -> *mut RestUnitSearchInfo {
    let mut plane_w = 0;
    let mut plane_h = 0;
    av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
    let max_horz_units = av1_lr_count_units(min_luma_unit_size, plane_w);
    let max_vert_units = av1_lr_count_units(min_luma_unit_size, plane_h);
    let max_num_units = (max_horz_units as usize).wrapping_mul(max_vert_units as usize);

    aom_free((*rsi).unit_info.cast());
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/pickrst.c",
        2005,
        c"allocate_search_structs"
    );
    (*rsi).unit_info = aom_memalign(
        16,
        core::mem::size_of::<RestorationUnitInfo>().wrapping_mul(max_num_units),
    )
    .cast::<RestorationUnitInfo>();
    if (*rsi).unit_info.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rsi->unit_info at %s:%d\0"
                    .as_ptr()
                    .cast(),
                b"upstream/aom/av1/encoder/pickrst.c\0"
                    .as_ptr()
                    .cast::<core::ffi::c_char>(),
                2005,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rsi->unit_info\0".as_ptr().cast(),
            );
        }
    }

    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/pickrst.c",
        2010,
        c"allocate_search_structs"
    );
    let rusi = aom_memalign(
        16,
        core::mem::size_of::<RestUnitSearchInfo>().wrapping_mul(max_num_units),
    )
    .cast::<RestUnitSearchInfo>();
    if rusi.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rusi at %s:%d\0".as_ptr().cast(),
                b"upstream/aom/av1/encoder/pickrst.c\0"
                    .as_ptr()
                    .cast::<core::ffi::c_char>(),
                2010,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rusi\0".as_ptr().cast(),
            );
        }
    }
    core::ptr::write_bytes(rusi, 0, max_num_units);
    rusi
}

// SAFETY: `cm` and `rsi` must be valid.
unsafe fn set_restoration_unit_size(
    cm: *mut AV1_COMMON,
    rsi: *mut RestorationInfo,
    is_uv: i32,
    luma_unit_size: i32,
) {
    let mut plane_w = 0;
    let mut plane_h = 0;
    av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
    let horz_units = av1_lr_count_units(luma_unit_size, plane_w);
    let vert_units = av1_lr_count_units(luma_unit_size, plane_h);
    (*rsi).restoration_unit_size = luma_unit_size;
    (*rsi).num_rest_units = horz_units * vert_units;
    (*rsi).horz_units = horz_units;
    (*rsi).vert_units = vert_units;
}

// SAFETY: `src` and `cpi` must point to valid, initialized source buffer and
// compressor state (`common.seq_params`, `common.cur_frame`, `common.error`
// with active `setjmp`, `td.mb.e_mbd.tile_ctx`, and `common.rst_tmpbuf`).
pub unsafe extern "C-unwind" fn av1_pick_filter_restoration(
    src: *const YV12_BUFFER_CONFIG,
    cpi: *mut AV1_COMP,
) {
    let cm = &raw mut (*cpi).common;
    let x = &raw mut (*cpi).td.mb;
    let seq_params = (*cm).seq_params;
    let lpf_sf = &raw mut (*cpi).sf.lpf_sf;
    let num_planes = av1_num_planes(cm);
    let highbd = (*seq_params).use_highbitdepth as i32;
    let bit_depth = (*seq_params).bit_depth;

    c_assert!(
        !(*cm).features.all_lossless,
        c"!cm->features.all_lossless",
        c"upstream/aom/av1/encoder/pickrst.c",
        2052,
        c"av1_pick_filter_restoration"
    );

    av1_fill_lr_rates(&raw mut (*x).mode_costs, (*x).e_mbd.tile_ctx);
    let sb_w = i32::from(block_size_wide[(*seq_params).sb_size as usize]);
    let min_lr_unit_size = (*cpi).sf.lpf_sf.min_lr_unit_size.max(sb_w);
    let max_lr_unit_size = (*cpi).sf.lpf_sf.max_lr_unit_size.max(min_lr_unit_size);

    for plane in 0..num_planes {
        (*cpi).pick_lr_ctxt.rusi[plane as usize] = allocate_search_structs(
            cm,
            &raw mut (*cm).rst_info[plane as usize],
            i32::from(plane > 0),
            min_lr_unit_size,
        );
    }

    (*x).rdmult = (*cpi).rd.RDMULT;
    if aom_realloc_frame_buffer(
        &raw mut (*cpi).trial_frame_rst,
        (*cm).superres_upscaled_width,
        (*cm).superres_upscaled_height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        highbd,
        AOM_RESTORATION_FRAME_BORDER,
        (*cm).features.byte_alignment,
        core::ptr::null_mut(),
        None,
        core::ptr::null_mut(),
        false,
        0,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate trial restored frame buffer\0"
                .as_ptr()
                .cast(),
        );
    }

    let mut rsc = RestSearchCtxt {
        src: core::ptr::null(),
        dst: core::ptr::null_mut(),
        cm: core::ptr::null(),
        x: core::ptr::null(),
        plane: 0,
        plane_w: 0,
        plane_h: 0,
        rusi: core::ptr::null_mut(),
        lpf_sf: core::ptr::null(),
        dgd_buffer: core::ptr::null_mut(),
        dgd_stride: 0,
        src_buffer: core::ptr::null(),
        src_stride: 0,
        sse: [0; 3],
        skip_sgr_eval: 0,
        total_sse: [0; 4],
        total_bits: [0; 4],
        ref_wiener: WienerInfo {
            __aom_align_vfilter: [],
            __aom_align_hfilter: [],
            vfilter: [0; 8],
            hfilter: [0; 8],
        },
        ref_sgrproj: SgrprojInfo { ep: 0, xqd: [0; 2] },
        switchable_ref_wiener: WienerInfo {
            __aom_align_vfilter: [],
            __aom_align_hfilter: [],
            vfilter: [0; 8],
            hfilter: [0; 8],
        },
        switchable_ref_sgrproj: SgrprojInfo { ep: 0, xqd: [0; 2] },
        dgd_avg: core::ptr::null_mut(),
        src_avg: core::ptr::null_mut(),
    };

    for plane in 0..num_planes as usize {
        (*cm).rst_info[plane].frame_restoration_type = RESTORE_NONE;
    }

    let plane_start = if (*lpf_sf).disable_loop_restoration_luma != 0 {
        AOM_PLANE_U
    } else {
        AOM_PLANE_Y
    };
    let plane_end = if num_planes == 1 || (*lpf_sf).disable_loop_restoration_chroma != 0 {
        AOM_PLANE_Y
    } else {
        AOM_PLANE_V
    };
    let disable_lr_filter = derive_flags_for_lr_processing(&*lpf_sf);

    for plane in plane_start..=plane_end {
        let dgd = &(*(*cm).cur_frame).buf;
        let is_uv = i32::from(plane != AOM_PLANE_Y);
        let mut plane_w = 0;
        let mut plane_h = 0;
        av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
        av1_extend_frame(
            dgd.c2rust_unnamed_4.buffers[plane as usize],
            plane_w,
            plane_h,
            dgd.c2rust_unnamed_3.strides[is_uv as usize],
            RESTORATION_BORDER,
            RESTORATION_BORDER,
            highbd,
        );
    }

    let mut best_cost = f64::MAX;
    let mut best_luma_unit_size = max_lr_unit_size;
    let mut luma_unit_size = max_lr_unit_size;
    while luma_unit_size >= min_lr_unit_size {
        let mut bits_this_size = 0_i64;
        let mut sse_this_size = 0_i64;
        let mut best_rtype = [RESTORE_NONE; 3];

        for plane in plane_start..=plane_end {
            let is_uv = i32::from(plane > 0);
            set_restoration_unit_size(
                cm,
                &raw mut (*cm).rst_info[plane as usize],
                is_uv,
                luma_unit_size,
            );

            let dgd = &(*(*cm).cur_frame).buf;
            let mut plane_w = 0;
            let mut plane_h = 0;
            av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
            c_assert!(
                plane_w == (*src).c2rust_unnamed_1.crop_widths[is_uv as usize],
                c"plane_w == src->crop_widths[is_uv]",
                c"upstream/aom/av1/encoder/pickrst.c",
                192,
                c"init_rsc"
            );
            c_assert!(
                plane_h == (*src).c2rust_unnamed_2.crop_heights[is_uv as usize],
                c"plane_h == src->crop_heights[is_uv]",
                c"upstream/aom/av1/encoder/pickrst.c",
                193,
                c"init_rsc"
            );
            c_assert!(
                (*src).c2rust_unnamed_1.crop_widths[is_uv as usize]
                    == dgd.c2rust_unnamed_1.crop_widths[is_uv as usize],
                c"src->crop_widths[is_uv] == dgd->crop_widths[is_uv]",
                c"upstream/aom/av1/encoder/pickrst.c",
                194,
                c"init_rsc"
            );
            c_assert!(
                (*src).c2rust_unnamed_2.crop_heights[is_uv as usize]
                    == dgd.c2rust_unnamed_2.crop_heights[is_uv as usize],
                c"src->crop_heights[is_uv] == dgd->crop_heights[is_uv]",
                c"upstream/aom/av1/encoder/pickrst.c",
                195,
                c"init_rsc"
            );

            rsc.src = src;
            rsc.dst = &raw mut (*cpi).trial_frame_rst;
            rsc.cm = cm;
            rsc.x = x;
            rsc.plane = plane;
            rsc.rusi = (*cpi).pick_lr_ctxt.rusi[plane as usize];
            rsc.lpf_sf = lpf_sf;
            rsc.plane_w = plane_w;
            rsc.plane_h = plane_h;
            rsc.src_buffer = (*src).c2rust_unnamed_4.buffers[plane as usize];
            rsc.src_stride = (*src).c2rust_unnamed_3.strides[is_uv as usize];
            rsc.dgd_buffer = dgd.c2rust_unnamed_4.buffers[plane as usize];
            rsc.dgd_stride = dgd.c2rust_unnamed_3.strides[is_uv as usize];

            restoration_search(cm, plane, &mut rsc, &disable_lr_filter);

            let plane_best = select_best_plane_rtype(
                &rsc.total_bits,
                &rsc.total_sse,
                (*cm).rst_info[plane as usize].num_rest_units,
                &disable_lr_filter,
                (*lpf_sf).switchable_lr_with_bias_level,
                (*x).rdmult,
                bit_depth,
            );
            best_rtype[plane as usize] = plane_best;
            bits_this_size += rsc.total_bits[plane_best as usize];
            sse_this_size += rsc.total_sse[plane_best as usize];
        }

        let cost_this_size = rd_cost_lr(bits_this_size, sse_this_size, (*x).rdmult, bit_depth);
        if !(cost_this_size < best_cost) {
            break;
        }
        best_cost = cost_this_size;
        best_luma_unit_size = luma_unit_size;
        let mut all_none = true;
        for plane in plane_start..=plane_end {
            let p_idx = plane as usize;
            (*cm).rst_info[p_idx].frame_restoration_type = best_rtype[p_idx];
            if best_rtype[p_idx] != RESTORE_NONE {
                all_none = false;
                let num_units = (*cm).rst_info[p_idx].num_rest_units as usize;
                let rusi_slice =
                    core::slice::from_raw_parts((*cpi).pick_lr_ctxt.rusi[p_idx], num_units);
                let unit_info_slice = core::slice::from_raw_parts_mut(
                    (*cm).rst_info[p_idx]
                        .unit_info
                        .cast::<core::mem::MaybeUninit<RestorationUnitInfo>>(),
                    num_units,
                );
                for (rusi_item, rui_slot) in rusi_slice.iter().zip(unit_info_slice.iter_mut()) {
                    rui_slot.write(build_unit_info_safe(best_rtype[p_idx], rusi_item));
                }
            }
        }
        if all_none {
            break;
        }
        luma_unit_size >>= 1;
    }

    for plane in 0..num_planes {
        set_restoration_unit_size(
            cm,
            &raw mut (*cm).rst_info[plane as usize],
            i32::from(plane > 0),
            best_luma_unit_size,
        );
    }
    for plane in 0..num_planes as usize {
        aom_free((*cpi).pick_lr_ctxt.rusi[plane].cast());
        (*cpi).pick_lr_ctxt.rusi[plane] = core::ptr::null_mut();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_proj_error_and_params_cover_all_radius_modes() {
        let src8: [u8; 8] = [100, 110, 120, 130, 90, 95, 105, 115];
        let dat8: [u8; 8] = [96, 108, 122, 128, 92, 94, 100, 120];
        let mut flt0: [i32; 8] = [0; 8];
        let mut flt1: [i32; 8] = [0; 8];
        for i in 0..8 {
            flt0[i] = (i32::from(src8[i]) << SGRPROJ_RST_BITS) + 4;
            flt1[i] = (i32::from(dat8[i]) << SGRPROJ_RST_BITS) - 8;
        }
        let mut xq = [64, 32];

        for &(r0, r1) in &[(2, 1), (2, 0), (0, 1), (0, 0)] {
            let params = sgr_params_type {
                r: [r0, r1],
                s: [10, 10],
            };
            let err_c = unsafe {
                av1_lowbd_pixel_proj_error_c(
                    src8.as_ptr(),
                    4,
                    2,
                    4,
                    dat8.as_ptr(),
                    4,
                    flt0.as_mut_ptr(),
                    4,
                    flt1.as_mut_ptr(),
                    4,
                    xq.as_mut_ptr(),
                    &params,
                )
            };
            let err_rows = lowbd_pixel_proj_error_row(
                &src8[0..4],
                &dat8[0..4],
                (r0 > 0).then_some(&flt0[0..4]),
                (r1 > 0).then_some(&flt1[0..4]),
                xq,
            ) + lowbd_pixel_proj_error_row(
                &src8[4..8],
                &dat8[4..8],
                (r0 > 0).then_some(&flt0[4..8]),
                (r1 > 0).then_some(&flt1[4..8]),
                xq,
            );
            assert_eq!(err_c, err_rows);

            // High-bitdepth row parity
            let src16: Vec<u16> = src8.iter().map(|&v| u16::from(v) * 4).collect();
            let dat16: Vec<u16> = dat8.iter().map(|&v| u16::from(v) * 4).collect();
            let flt0_h: Vec<i32> = src16
                .iter()
                .map(|&v| i32::from(v) << SGRPROJ_RST_BITS)
                .collect();
            let flt1_h: Vec<i32> = dat16
                .iter()
                .map(|&v| i32::from(v) << SGRPROJ_RST_BITS)
                .collect();
            let err_h = highbd_pixel_proj_error_row(
                &src16,
                &dat16,
                (r0 > 0).then_some(&flt0_h),
                (r1 > 0).then_some(&flt1_h),
                xq,
            );
            assert!(err_h >= 0);

            // Projection params + subspace solve + encode/decode round-trip
            let mut h = [[0_i64; 2]; 2];
            let mut c = [0_i64; 2];
            unsafe {
                av1_calc_proj_params_c(
                    src8.as_ptr(),
                    4,
                    2,
                    4,
                    dat8.as_ptr(),
                    4,
                    flt0.as_mut_ptr(),
                    4,
                    flt1.as_mut_ptr(),
                    4,
                    h.as_mut_ptr(),
                    c.as_mut_ptr(),
                    &params,
                );
            }
            if r0 > 0 && r1 > 0 {
                assert_eq!(h[0][1], h[1][0]);
            }
            let solved_xq = solve_proj_subspace(&h, &c, &params);
            let mut xqd = encode_xq_safe(solved_xq, &params);
            let _ = decode_xq_pair(&xqd, &params);
            let refined_err = finer_search_pixel_proj_error_core(2, &mut xqd, &params, |cand| {
                let xq_c = decode_xq_pair(cand, &params);
                lowbd_pixel_proj_error_row(
                    &src8,
                    &dat8,
                    (r0 > 0).then_some(&flt0),
                    (r1 > 0).then_some(&flt1),
                    xq_c,
                )
            });
            assert!(refined_err >= 0);
        }
    }

    #[test]
    fn compute_stats_and_wiener_pipeline_are_symmetric_and_consistent() {
        // Build a 16x16 degraded buffer (with 3-pixel border on all sides) and 10x10 source
        let stride = 16_i32;
        let mut dgd = vec![0_u8; (stride * stride) as usize];
        let mut src = vec![0_u8; (stride * stride) as usize];
        for r in 0..stride {
            for c in 0..stride {
                let v = ((r * 13 + c * 7 + (r * c) % 19) % 200 + 20) as u8;
                dgd[(r * stride + c) as usize] = v;
                // Slightly shifted/smoothed target
                let s = v.saturating_add(((r + c) % 3) as u8);
                src[(r * stride + c) as usize] = s;
            }
        }

        for &win in &[5_i32, 7_i32] {
            let win_usize = win as usize;
            let win2 = win_usize * win_usize;
            let mut m = [0_i64; 49];
            let mut h = [0_i64; 2401];
            unsafe {
                av1_compute_stats_c(
                    win,
                    dgd.as_ptr(),
                    src.as_ptr(),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    3,
                    13,
                    3,
                    13,
                    stride,
                    stride,
                    m.as_mut_ptr(),
                    h.as_mut_ptr(),
                    0,
                );
            }
            // Auto-correlation matrix H must be symmetric with non-negative diagonal.
            for k in 0..win2 {
                assert!(h[k * win2 + k] >= 0);
                for l in (k + 1)..win2 {
                    assert_eq!(h[k * win2 + l], h[l * win2 + k]);
                }
            }

            let mut vfilter = [0_i32; 7];
            let mut hfilter = [0_i32; 7];
            wiener_decompose_sep_sym_safe(win_usize, &m, &h, &mut vfilter, &mut hfilter);

            let mut rui = default_restoration_unit_info();
            rui.restoration_type = RESTORE_WIENER;
            finalize_sym_filter_safe(win_usize, &vfilter, &mut rui.wiener_info.vfilter);
            finalize_sym_filter_safe(win_usize, &hfilter, &mut rui.wiener_info.hfilter);

            // Check symmetry and zero-sum delta invariant
            for filt in [&rui.wiener_info.vfilter, &rui.wiener_info.hfilter] {
                assert_eq!(filt[0], filt[6]);
                assert_eq!(filt[1], filt[5]);
                assert_eq!(filt[2], filt[4]);
                assert_eq!(
                    i32::from(filt[3]),
                    -2 * (i32::from(filt[0]) + i32::from(filt[1]) + i32::from(filt[2]))
                );
                if win == 5 {
                    assert_eq!(filt[0], 0);
                    assert_eq!(filt[6], 0);
                }
            }

            let _score = compute_score_safe(
                win_usize,
                &m,
                &h,
                &rui.wiener_info.vfilter,
                &rui.wiener_info.hfilter,
            );
            let bits = count_wiener_bits_safe(win, &rui.wiener_info, &rui.wiener_info);
            assert!(bits > 0);

            let refined = finer_search_wiener_core(&mut rui, win, false, |cand| {
                // Synthetic convex cost centered on tap values [0, 0, 10]
                let dv = i64::from(cand.wiener_info.vfilter[2] - 10);
                let dh = i64::from(cand.wiener_info.hfilter[2] - 10);
                dv * dv + dh * dh
            });
            assert!(refined >= 0);
        }
    }

    #[test]
    fn linsolve_wiener_handles_exact_large_and_singular_systems() {
        // 2x2 exact integer path (< 1<<22): 4*x0 + 2*x1 = 10, 4*x0 + 6*x1 = 22 -> x0=1, x1=3
        let mut a = [4_i64, 2, 4, 6];
        let mut b = [10_i64, 22];
        let mut x = [0_i64; 2];
        assert!(linsolve_wiener_safe(2, &mut a, 2, &mut b, &mut x));
        assert_eq!(x[0], WIENER_TAP_SCALE_FACTOR);
        assert_eq!(x[1], 3 * WIENER_TAP_SCALE_FACTOR);

        // Large-magnitude f64 path (>= 1<<22)
        let scale = 1_i64 << 23;
        let mut a_big = [4 * scale, 2 * scale, 4 * scale, 6 * scale];
        let mut b_big = [10 * scale, 22 * scale];
        let mut x_big = [0_i64; 2];
        assert!(linsolve_wiener_safe(
            2, &mut a_big, 2, &mut b_big, &mut x_big
        ));
        assert_eq!(x_big[0], WIENER_TAP_SCALE_FACTOR);
        assert_eq!(x_big[1], 3 * WIENER_TAP_SCALE_FACTOR);

        // Singular matrix returns false
        let mut a_sing = [1_i64, 2, 2, 4];
        let mut b_sing = [3_i64, 6];
        let mut x_sing = [0_i64; 2];
        assert!(!linsolve_wiener_safe(
            2,
            &mut a_sing,
            2,
            &mut b_sing,
            &mut x_sing
        ));
    }

    #[test]
    fn sgr_search_pruning_and_switchable_helpers() {
        let info_full = search_selfguided_restoration_core(0, |ep| {
            let err = if ep == 12 { 50 } else { 1000 + i64::from(ep) };
            (err, [ep, -ep])
        });
        assert_eq!(info_full.ep, 12);
        assert_eq!(info_full.xqd, [12, -12]);

        let info_pruned = search_selfguided_restoration_core(1, |ep| {
            // Seed 6 wins grp1, neighbor 7 beats 6, then grp2_3[0][7] = 13 wins
            let err = match ep {
                6 => 300,
                7 => 200,
                13 => 100,
                _ => 500,
            };
            (err, [1, 2])
        });
        assert_eq!(info_pruned.ep, 13);

        let bits = count_sgrproj_bits_safe(&info_pruned, &info_pruned);
        assert!(bits >= SGRPROJ_PARAMS_BITS);

        let lim = compute_restoration_unit_limits(1, 0, 128, 192, 256, 256, 0);
        assert_eq!(lim.h_start, 0);
        assert_eq!(lim.h_end, 128);
        assert_eq!(lim.v_start, 128 - RESTORATION_UNIT_OFFSET);
        assert_eq!(lim.v_end, 256);

        let best = select_best_plane_rtype(
            &[0, 100, 100, 150],
            &[10000, 8000, 9000, 7000],
            4,
            &[false, false, false, false],
            0,
            100,
            8,
        );
        assert_eq!(best, RESTORE_SWITCHABLE);
    }
}
