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
    rsc: &mut RestSearchState,
    rusi: &mut RestUnitSearchInfo,
    switchable_restore_cost: &[i32; 3],
    rdmult: i32,
    bit_depth: u32,
    dual_sgr_penalty_level: i32,
    switchable_lr_with_bias_level: i32,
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
        let bits = i64::from(switchable_restore_cost[r as usize]) + coeff_bits;
        let mut cost = rd_cost_lr(bits, sse, rdmult, bit_depth);
        if r == RESTORE_SGRPROJ && rusi.sgrproj.ep < 10 {
            cost *= 1.0 + DUAL_SGR_PENALTY_MULT * f64::from(dual_sgr_penalty_level);
        }
        if r == RESTORE_WIENER || r == RESTORE_SGRPROJ {
            cost *= 1.0 + WIENER_SGR_PENALTY_MULT * f64::from(switchable_lr_with_bias_level);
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

struct RestSearchState {
    plane: i32,
    plane_w: i32,
    plane_h: i32,
    sse: [i64; 3],
    skip_sgr_eval: u8,
    total_sse: [i64; 4],
    total_bits: [i64; 4],
    ref_wiener: WienerInfo,
    ref_sgrproj: SgrprojInfo,
    switchable_ref_wiener: WienerInfo,
    switchable_ref_sgrproj: SgrprojInfo,
}

impl RestSearchState {
    fn new() -> Self {
        let w = WienerInfo {
            __aom_align_vfilter: [],
            __aom_align_hfilter: [],
            vfilter: [0; 8],
            hfilter: [0; 8],
        };
        let s = SgrprojInfo { ep: 0, xqd: [0; 2] };
        Self {
            plane: 0,
            plane_w: 0,
            plane_h: 0,
            sse: [0; 3],
            skip_sgr_eval: 0,
            total_sse: [0; 4],
            total_bits: [0; 4],
            ref_wiener: w,
            ref_sgrproj: s,
            switchable_ref_wiener: w,
            switchable_ref_sgrproj: s,
        }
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

#[forbid(unsafe_code)]
mod core_impl {
    use super::*;

    pub(super) fn compute_stats_lowbd_safe(
        wiener_win: i32,
        v_start: i32,
        v_end: i32,
        h_span: i32,
        use_downsampled: i32,
        m_slice: &mut [i64],
        h_slice: &mut [i64],
        mut visit_row: impl FnMut(i32, &mut dyn FnMut(&[u8], &[&[u8]])),
    ) {
        let win = wiener_win as usize;
        let half = win >> 1;
        let win2 = win * win;
        let mut sum = 0_u64;
        for i in v_start..v_end {
            visit_row(i, &mut |_src, dgd_rows| {
                for &p in &dgd_rows[half][half..half + h_span as usize] {
                    sum = sum.wrapping_add(u64::from(p));
                }
            });
        }
        let avg = sum.wrapping_div(((v_end - v_start) * h_span) as u64) as u8;
        m_slice.fill(0);
        h_slice.fill(0);
        let mut m_row = [0_i32; 49];
        let mut h_row = [0_i32; 2401];
        let mut downsample_factor = if use_downsampled != 0 {
            WIENER_STATS_DOWNSAMPLE_FACTOR
        } else {
            1
        };
        let mut i = v_start;
        while i < v_end {
            if use_downsampled != 0 && v_end - i < WIENER_STATS_DOWNSAMPLE_FACTOR {
                downsample_factor = v_end - i;
            }
            m_row.fill(0);
            h_row.fill(0);
            visit_row(i, &mut |src_row, dgd_rows| {
                acc_stat_one_line_u8(dgd_rows, src_row, avg, win, &mut m_row, &mut h_row);
            });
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

    pub(super) fn compute_stats_highbd_safe(
        wiener_win: i32,
        v_start: i32,
        v_end: i32,
        h_span: i32,
        bit_depth: aom_bit_depth_t,
        m_slice: &mut [i64],
        h_slice: &mut [i64],
        mut visit_row: impl FnMut(i32, &mut dyn FnMut(&[u16], &[&[u16]])),
    ) {
        let win = wiener_win as usize;
        let half = win >> 1;
        let win2 = win * win;
        let mut sum = 0_u64;
        for i in v_start..v_end {
            visit_row(i, &mut |_src, dgd_rows| {
                for &p in &dgd_rows[half][half..half + h_span as usize] {
                    sum = sum.wrapping_add(u64::from(p));
                }
            });
        }
        let avg = sum.wrapping_div(((v_end - v_start) * h_span) as u64) as u16;
        let bit_depth_divider: i64 = if bit_depth == AOM_BITS_12 {
            16
        } else if bit_depth == AOM_BITS_10 {
            4
        } else {
            1
        };
        m_slice.fill(0);
        h_slice.fill(0);
        for i in v_start..v_end {
            visit_row(i, &mut |src_row, dgd_rows| {
                acc_stat_one_line_u16(dgd_rows, src_row, avg, win, m_slice, h_slice);
            });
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

    pub(super) struct PickrstFrameMeta {
        pub all_lossless: bool,
        pub num_planes: i32,
        pub bit_depth: aom_bit_depth_t,
        pub sb_size: BLOCK_SIZE,
        pub mib_size_log2: i32,
        pub subsampling_x: i32,
        pub subsampling_y: i32,
        pub base_qindex: i32,
        pub rdmult: i32,
        pub min_lr_unit_size: i32,
        pub max_lr_unit_size: i32,
        pub disable_lr_luma: i32,
        pub disable_lr_chroma: i32,
        pub lpf_sf: LOOP_FILTER_SPEED_FEATURES,
        pub wiener_restore_cost: [i32; 2],
        pub sgrproj_restore_cost: [i32; 2],
        pub switchable_restore_cost: [i32; 3],
        pub tile_rows: usize,
        pub tile_cols: usize,
        pub tile_row_start_sb: [i32; 65],
        pub tile_col_start_sb: [i32; 65],
    }

    pub(super) enum SearchFfi<'a> {
        ResetTileRefs(
            &'a mut WienerInfo,
            &'a mut SgrprojInfo,
            &'a mut WienerInfo,
            &'a mut SgrprojInfo,
        ),
        CornersInSb(i32, i32, i32, BLOCK_SIZE, &'a mut (i32, i32, i32, i32)),
        SseNone(i32, &'a RestorationTileLimits),
        VarSrc(i32, &'a RestorationTileLimits),
        WienerStats(
            i32,
            i32,
            &'a RestorationTileLimits,
            i32,
            &'a mut [i64; 49],
            &'a mut [i64; 2401],
        ),
        TryUnit(
            i32,
            i32,
            i32,
            &'a RestorationTileLimits,
            &'a RestorationUnitInfo,
            &'a mut RestorationLineBuffers,
        ),
        SgrApplyTile(i32, &'a RestorationTileLimits, i32, i32, i32, i32, i32, i32),
        SgrCalcProj(
            i32,
            &'a RestorationTileLimits,
            i32,
            &'a sgr_params_type,
            &'a mut [[i64; 2]; 2],
            &'a mut [i64; 2],
        ),
        SgrProjErr(
            i32,
            &'a RestorationTileLimits,
            i32,
            &'a [i32; 2],
            &'a sgr_params_type,
        ),
    }

    pub(super) trait PickrstOps {
        fn read_frame_meta(&self) -> PickrstFrameMeta;
        fn prepare_frame(&mut self, min_lr_unit_size: i32, plane_start: i32, plane_end: i32);
        fn setup_plane_unit_size(
            &mut self,
            plane: i32,
            luma_unit_size: i32,
        ) -> (i32, i32, i32, i32, i32);
        fn plane_crops(&self, plane: i32) -> (i32, i32, i32, i32);
        fn with_rusi(&mut self, plane: i32, unit_idx: i32, f: impl FnOnce(&mut RestUnitSearchInfo));
        fn commit_plane_rtype(&mut self, plane: i32, rtype: RestorationType);
        fn cleanup_rusi(&mut self);
        fn search_ffi(&mut self, op: SearchFfi<'_>) -> i64;
    }

    #[allow(clippy::too_many_arguments)]
    fn search_selfguided_restoration_safe(
        ops: &mut impl PickrstOps,
        plane: i32,
        limits: &RestorationTileLimits,
        pu_width: i32,
        pu_height: i32,
        enable_sgr_ep_pruning: i32,
    ) -> SgrprojInfo {
        let width = limits.h_end - limits.h_start;
        let height = limits.v_end - limits.v_start;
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
            let mut i = 0;
            while i < height {
                let h = pu_height.min(height - i);
                let mut j = 0;
                while j < width {
                    let w = pu_width.min(width - j);
                    ops.search_ffi(SearchFfi::SgrApplyTile(
                        plane, limits, ep, i, j, w, h, flt_stride,
                    ));
                    j += pu_width;
                }
                i += pu_height;
            }
            let params = &av1_sgr_params[ep as usize];
            let mut h_mat = [[0_i64; 2]; 2];
            let mut c_vec = [0_i64; 2];
            ops.search_ffi(SearchFfi::SgrCalcProj(
                plane, limits, flt_stride, params, &mut h_mat, &mut c_vec,
            ));
            let exq = solve_proj_subspace(&h_mat, &c_vec, params);
            let mut exqd = encode_xq_safe(exq, params);
            let err = finer_search_pixel_proj_error_core(2, &mut exqd, params, |cand_xqd| {
                let xq = decode_xq_pair(cand_xqd, params);
                ops.search_ffi(SearchFfi::SgrProjErr(
                    plane, limits, flt_stride, &xq, params,
                ))
            });
            (err, exqd)
        })
    }

    fn search_sgrproj_safe(
        ops: &mut impl PickrstOps,
        meta: &PickrstFrameMeta,
        limits: &RestorationTileLimits,
        unit_idx: i32,
        rsc: &mut RestSearchState,
    ) {
        let bits_none = i64::from(meta.sgrproj_restore_cost[0]);
        if rsc.skip_sgr_eval != 0 {
            rsc.total_bits[RESTORE_SGRPROJ as usize] += bits_none;
            rsc.total_sse[RESTORE_SGRPROJ as usize] += rsc.sse[RESTORE_NONE as usize];
            ops.with_rusi(rsc.plane, unit_idx, |rusi| {
                rusi.best_rtype[(RESTORE_SGRPROJ - 1) as usize] = RESTORE_NONE;
            });
            rsc.sse[RESTORE_SGRPROJ as usize] = i64::MAX;
            return;
        }
        let is_uv = rsc.plane > 0;
        let ss_x = i32::from(is_uv && meta.subsampling_x != 0);
        let ss_y = i32::from(is_uv && meta.subsampling_y != 0);
        let sgrproj = search_selfguided_restoration_safe(
            ops,
            rsc.plane,
            limits,
            RESTORATION_PROC_UNIT_SIZE >> ss_x,
            RESTORATION_PROC_UNIT_SIZE >> ss_y,
            meta.lpf_sf.enable_sgr_ep_pruning,
        );
        let mut rui = default_restoration_unit_info();
        rui.restoration_type = RESTORE_SGRPROJ;
        rui.sgrproj_info = sgrproj;
        let mut rlbs = RestorationLineBuffers {
            tmp_save_above: [[0; 392]; 3],
            tmp_save_below: [[0; 392]; 3],
        };
        rsc.sse[RESTORE_SGRPROJ as usize] = ops.search_ffi(SearchFfi::TryUnit(
            rsc.plane,
            rsc.plane_w,
            rsc.plane_h,
            limits,
            &rui,
            &mut rlbs,
        ));
        let bits_sgr = i64::from(
            meta.sgrproj_restore_cost[1]
                + (count_sgrproj_bits_safe(&sgrproj, &rsc.ref_sgrproj) << AV1_PROB_COST_SHIFT),
        );
        let cost_none = rd_cost_lr(
            bits_none,
            rsc.sse[RESTORE_NONE as usize],
            meta.rdmult,
            meta.bit_depth,
        );
        let mut cost_sgr = rd_cost_lr(
            bits_sgr,
            rsc.sse[RESTORE_SGRPROJ as usize],
            meta.rdmult,
            meta.bit_depth,
        );
        if sgrproj.ep < 10 {
            cost_sgr *= 1.0 + DUAL_SGR_PENALTY_MULT * f64::from(meta.lpf_sf.dual_sgr_penalty_level);
        }
        let rtype = if cost_sgr < cost_none {
            RESTORE_SGRPROJ
        } else {
            RESTORE_NONE
        };
        ops.with_rusi(rsc.plane, unit_idx, |rusi| {
            rusi.sgrproj = sgrproj;
            rusi.best_rtype[(RESTORE_SGRPROJ - 1) as usize] = rtype;
        });
        rsc.total_sse[RESTORE_SGRPROJ as usize] += rsc.sse[rtype as usize];
        rsc.total_bits[RESTORE_SGRPROJ as usize] += if cost_sgr < cost_none {
            bits_sgr
        } else {
            bits_none
        };
        if cost_sgr < cost_none {
            rsc.ref_sgrproj = sgrproj;
        }
    }

    fn search_wiener_safe(
        ops: &mut impl PickrstOps,
        meta: &PickrstFrameMeta,
        limits: &RestorationTileLimits,
        unit_idx: i32,
        rsc: &mut RestSearchState,
    ) {
        let bits_none = i64::from(meta.wiener_restore_cost[0]);
        if meta.lpf_sf.prune_wiener_based_on_src_var != 0 {
            let scale = [0, 1, 2];
            let qs = (av1_dc_quant_QTX(meta.base_qindex, 0, meta.bit_depth) as i32) >> 3;
            let thresh =
                ((qs * qs * scale[meta.lpf_sf.prune_wiener_based_on_src_var as usize]) >> 4) as u64;
            let src_var = ops.search_ffi(SearchFfi::VarSrc(rsc.plane, limits)) as u64;
            if src_var < thresh || rsc.sse[RESTORE_NONE as usize] == 0 {
                rsc.total_bits[RESTORE_WIENER as usize] += bits_none;
                rsc.total_sse[RESTORE_WIENER as usize] += rsc.sse[RESTORE_NONE as usize];
                ops.with_rusi(rsc.plane, unit_idx, |rusi| {
                    rusi.best_rtype[(RESTORE_WIENER - 1) as usize] = RESTORE_NONE;
                });
                rsc.sse[RESTORE_WIENER as usize] = i64::MAX;
                if meta.lpf_sf.prune_sgr_based_on_wiener == 2 {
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
        let reduced_wiener_win = if meta.lpf_sf.reduce_wiener_window_size != 0 {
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
        ops.search_ffi(SearchFfi::WienerStats(
            rsc.plane,
            reduced_wiener_win,
            limits,
            meta.lpf_sf.use_downsampled_wiener_stats,
            &mut m,
            &mut h,
        ));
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
            ops.with_rusi(rsc.plane, unit_idx, |rusi| {
                rusi.best_rtype[(RESTORE_WIENER - 1) as usize] = RESTORE_NONE;
            });
            rsc.sse[RESTORE_WIENER as usize] = i64::MAX;
            if meta.lpf_sf.prune_sgr_based_on_wiener == 2 {
                rsc.skip_sgr_eval = 1;
            }
            return;
        }
        let plane = rsc.plane;
        let (pw, ph) = (rsc.plane_w, rsc.plane_h);
        let mut rlbs = RestorationLineBuffers {
            tmp_save_above: [[0; 392]; 3],
            tmp_save_below: [[0; 392]; 3],
        };
        rsc.sse[RESTORE_WIENER as usize] = finer_search_wiener_core(
            &mut rui,
            reduced_wiener_win,
            meta.lpf_sf.disable_wiener_coeff_refine_search,
            |cand| ops.search_ffi(SearchFfi::TryUnit(plane, pw, ph, limits, cand, &mut rlbs)),
        );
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
        let wiener = rui.wiener_info;
        let bits_wiener = i64::from(
            meta.wiener_restore_cost[1]
                + (count_wiener_bits_safe(wiener_win, &wiener, &rsc.ref_wiener)
                    << AV1_PROB_COST_SHIFT),
        );
        let cost_none = rd_cost_lr(
            bits_none,
            rsc.sse[RESTORE_NONE as usize],
            meta.rdmult,
            meta.bit_depth,
        );
        let cost_wiener = rd_cost_lr(
            bits_wiener,
            rsc.sse[RESTORE_WIENER as usize],
            meta.rdmult,
            meta.bit_depth,
        );
        let rtype = if cost_wiener < cost_none {
            RESTORE_WIENER
        } else {
            RESTORE_NONE
        };
        ops.with_rusi(rsc.plane, unit_idx, |rusi| {
            rusi.wiener = wiener;
            rusi.best_rtype[(RESTORE_WIENER - 1) as usize] = rtype;
        });
        if meta.lpf_sf.prune_sgr_based_on_wiener == 1 {
            rsc.skip_sgr_eval = u8::from(cost_wiener > 1.01_f64 * cost_none);
        } else if meta.lpf_sf.prune_sgr_based_on_wiener == 2 {
            rsc.skip_sgr_eval = u8::from(rtype == RESTORE_NONE);
        }
        rsc.total_sse[RESTORE_WIENER as usize] += rsc.sse[rtype as usize];
        rsc.total_bits[RESTORE_WIENER as usize] += if cost_wiener < cost_none {
            bits_wiener
        } else {
            bits_none
        };
        if cost_wiener < cost_none {
            rsc.ref_wiener = wiener;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn restoration_search_safe(
        ops: &mut impl PickrstOps,
        meta: &PickrstFrameMeta,
        plane: i32,
        ru_size: i32,
        horz_units: i32,
        plane_num_units: i32,
        plane_w: i32,
        plane_h: i32,
        rsc: &mut RestSearchState,
        disable_lr_filter: &[bool; 4],
    ) {
        let is_uv = i32::from(plane > 0);
        let ss_y = i32::from(is_uv != 0 && meta.subsampling_y != 0);
        let ext_size = ru_size * 3 / 2;
        let num_rtypes = if plane_num_units > 1 {
            RESTORE_TYPES
        } else {
            RESTORE_SWITCHABLE_TYPES
        };
        rsc.total_sse = [0; 4];
        rsc.total_bits = [0; 4];

        for tile_row in 0..meta.tile_rows {
            let sb_row_start = meta.tile_row_start_sb[tile_row];
            let sb_row_end = meta.tile_row_start_sb[tile_row + 1];
            for tile_col in 0..meta.tile_cols {
                let sb_col_start = meta.tile_col_start_sb[tile_col];
                let sb_col_end = meta.tile_col_start_sb[tile_col + 1];
                ops.search_ffi(SearchFfi::ResetTileRefs(
                    &mut rsc.ref_wiener,
                    &mut rsc.ref_sgrproj,
                    &mut rsc.switchable_ref_wiener,
                    &mut rsc.switchable_ref_sgrproj,
                ));
                for sb_row in sb_row_start..sb_row_end {
                    let mi_row = sb_row << meta.mib_size_log2;
                    for sb_col in sb_col_start..sb_col_end {
                        let mi_col = sb_col << meta.mib_size_log2;
                        let mut corners = (0, 0, 0, 0);
                        let has_lr = ops.search_ffi(SearchFfi::CornersInSb(
                            plane,
                            mi_row,
                            mi_col,
                            meta.sb_size,
                            &mut corners,
                        ));
                        if has_lr == 0 {
                            continue;
                        }
                        let (rcol0, rcol1, rrow0, rrow1) = corners;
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
                                            let sse =
                                                ops.search_ffi(SearchFfi::SseNone(plane, &limits));
                                            rsc.sse[RESTORE_NONE as usize] = sse;
                                            rsc.total_sse[RESTORE_NONE as usize] += sse;
                                        }
                                        RESTORE_WIENER => {
                                            search_wiener_safe(ops, meta, &limits, unit_idx, rsc);
                                        }
                                        RESTORE_SGRPROJ => {
                                            search_sgrproj_safe(ops, meta, &limits, unit_idx, rsc);
                                        }
                                        RESTORE_SWITCHABLE => {
                                            ops.with_rusi(plane, unit_idx, |rusi| {
                                                evaluate_switchable_unit(
                                                    rsc,
                                                    rusi,
                                                    &meta.switchable_restore_cost,
                                                    meta.rdmult,
                                                    meta.bit_depth,
                                                    meta.lpf_sf.dual_sgr_penalty_level,
                                                    meta.lpf_sf.switchable_lr_with_bias_level,
                                                );
                                            });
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

    pub(super) fn pick_filter_restoration_safe(ops: &mut impl PickrstOps) {
        let meta = ops.read_frame_meta();
        c_assert!(
            !meta.all_lossless,
            c"!cm->features.all_lossless",
            c"upstream/aom/av1/encoder/pickrst.c",
            2052,
            c"av1_pick_filter_restoration"
        );
        let plane_start = if meta.disable_lr_luma != 0 {
            AOM_PLANE_U
        } else {
            AOM_PLANE_Y
        };
        let plane_end = if meta.num_planes == 1 || meta.disable_lr_chroma != 0 {
            AOM_PLANE_Y
        } else {
            AOM_PLANE_V
        };
        ops.prepare_frame(meta.min_lr_unit_size, plane_start, plane_end);
        let disable_lr_filter = derive_flags_for_lr_processing(&meta.lpf_sf);
        let mut rsc = RestSearchState::new();
        let mut best_cost = f64::MAX;
        let mut best_luma_unit_size = meta.max_lr_unit_size;
        let mut luma_unit_size = meta.max_lr_unit_size;

        while luma_unit_size >= meta.min_lr_unit_size {
            let mut bits_this_size = 0_i64;
            let mut sse_this_size = 0_i64;
            let mut best_rtype = [RESTORE_NONE; 3];

            for plane in plane_start..=plane_end {
                let (plane_w, plane_h, ru_size, horz_units, num_units) =
                    ops.setup_plane_unit_size(plane, luma_unit_size);
                let (src_cw, src_ch, dgd_cw, dgd_ch) = ops.plane_crops(plane);
                c_assert!(
                    plane_w == src_cw,
                    c"plane_w == src->crop_widths[is_uv]",
                    c"upstream/aom/av1/encoder/pickrst.c",
                    192,
                    c"init_rsc"
                );
                c_assert!(
                    plane_h == src_ch,
                    c"plane_h == src->crop_heights[is_uv]",
                    c"upstream/aom/av1/encoder/pickrst.c",
                    193,
                    c"init_rsc"
                );
                c_assert!(
                    src_cw == dgd_cw,
                    c"src->crop_widths[is_uv] == dgd->crop_widths[is_uv]",
                    c"upstream/aom/av1/encoder/pickrst.c",
                    194,
                    c"init_rsc"
                );
                c_assert!(
                    src_ch == dgd_ch,
                    c"src->crop_heights[is_uv] == dgd->crop_heights[is_uv]",
                    c"upstream/aom/av1/encoder/pickrst.c",
                    195,
                    c"init_rsc"
                );

                rsc.plane = plane;
                rsc.plane_w = plane_w;
                rsc.plane_h = plane_h;
                restoration_search_safe(
                    ops,
                    &meta,
                    plane,
                    ru_size,
                    horz_units,
                    num_units,
                    plane_w,
                    plane_h,
                    &mut rsc,
                    &disable_lr_filter,
                );
                let plane_best = select_best_plane_rtype(
                    &rsc.total_bits,
                    &rsc.total_sse,
                    num_units,
                    &disable_lr_filter,
                    meta.lpf_sf.switchable_lr_with_bias_level,
                    meta.rdmult,
                    meta.bit_depth,
                );
                best_rtype[plane as usize] = plane_best;
                bits_this_size += rsc.total_bits[plane_best as usize];
                sse_this_size += rsc.total_sse[plane_best as usize];
            }

            let cost_this_size =
                rd_cost_lr(bits_this_size, sse_this_size, meta.rdmult, meta.bit_depth);
            if !(cost_this_size < best_cost) {
                break;
            }
            best_cost = cost_this_size;
            best_luma_unit_size = luma_unit_size;
            let mut all_none = true;
            for plane in plane_start..=plane_end {
                let rt = best_rtype[plane as usize];
                if rt != RESTORE_NONE {
                    all_none = false;
                }
                ops.commit_plane_rtype(plane, rt);
            }
            if all_none {
                break;
            }
            luma_unit_size >>= 1;
        }

        for plane in 0..meta.num_planes {
            ops.setup_plane_unit_size(plane, best_luma_unit_size);
        }
        ops.cleanup_rusi();
    }
}

// ---------------------------------------------------------------------------
// Documented unsafe boundary shims and RTCD dispatch adapters
// ---------------------------------------------------------------------------

// SAFETY: `s`/`d` must cover `w x h` samples at `ss`/`ds`, and `f0`/`f1` must
// cover `w x h` `i32` entries whenever `r0`/`r1` are true.
#[inline]
unsafe fn for_each_sgr_row<T>(
    s: *const T,
    w: i32,
    h: i32,
    ss: i32,
    d: *const T,
    ds: i32,
    f0: *const i32,
    f0s: i32,
    f1: *const i32,
    f1s: i32,
    r0: bool,
    r1: bool,
    mut cb: impl FnMut(&[T], &[T], Option<&[i32]>, Option<&[i32]>),
) {
    let wu = w as usize;
    for i in 0..h as isize {
        let sr = core::slice::from_raw_parts(s.offset(i * ss as isize), wu);
        let dr = core::slice::from_raw_parts(d.offset(i * ds as isize), wu);
        let p0 = r0.then(|| core::slice::from_raw_parts(f0.offset(i * f0s as isize), wu));
        let p1 = r1.then(|| core::slice::from_raw_parts(f1.offset(i * f1s as isize), wu));
        cb(sr, dr, p0, p1);
    }
}

// SAFETY: `dgd` must cover `[i - hw..i + hw] x [hs - hw..he + hw)` at `ds`, and
// `src` must cover row `i` across `[hs..he)` at `ss` (`win <= 7`).
#[inline]
unsafe fn visit_stats_row<T>(
    win: usize,
    hw: i32,
    w: usize,
    dgd: *const T,
    src: *const T,
    hs: i32,
    ds: isize,
    ss: isize,
    i: i32,
    cb: &mut dyn FnMut(&[T], &[&[T]]),
) {
    let sr = core::slice::from_raw_parts(src.offset(i as isize * ss + hs as isize), w);
    let mut dr: [&[T]; 7] = [&[]; 7];
    for (k, slot) in dr.iter_mut().enumerate().take(win) {
        *slot = core::slice::from_raw_parts(
            dgd.offset((i + k as i32 - hw) as isize * ds + (hs - hw) as isize),
            w + win - 1,
        );
    }
    cb(sr, &dr[..win]);
}

// SAFETY: `s8` and `d8` must be valid 8-bit 2D buffers of size `w x h` at
// `ss`/`ds`; `f0` (`r[0] > 0`) and `f1` (`r[1] > 0`) must be valid `i32` 2D
// buffers; `xq` must point to 2 `i32`s and `params` must be valid.
pub unsafe extern "C-unwind" fn av1_lowbd_pixel_proj_error_c(
    s8: *const u8,
    w: i32,
    h: i32,
    ss: i32,
    d8: *const u8,
    ds: i32,
    f0: *mut i32,
    f0s: i32,
    f1: *mut i32,
    f1s: i32,
    xq: *mut i32,
    params: *const sgr_params_type,
) -> i64 {
    if w <= 0 || h <= 0 {
        return 0;
    }
    let (p, xqp, mut err) = (&*params, [*xq, *xq.offset(1)], 0_i64);
    for_each_sgr_row(
        s8,
        w,
        h,
        ss,
        d8,
        ds,
        f0,
        f0s,
        f1,
        f1s,
        p.r[0] > 0,
        p.r[1] > 0,
        |s, d, a, b| {
            err += lowbd_pixel_proj_error_row(s, d, a, b, xqp);
        },
    );
    err
}

// SAFETY: `s8` and `d8` must be `CONVERT_TO_SHORTPTR`-encoded `u16` 2D buffers
// of size `w x h` at `ss`/`ds`; `f0`/`f1` must be valid `i32` 2D buffers when
// enabled; `xq` must point to 2 `i32`s and `params` must be valid.
pub unsafe extern "C-unwind" fn av1_highbd_pixel_proj_error_c(
    s8: *const u8,
    w: i32,
    h: i32,
    ss: i32,
    d8: *const u8,
    ds: i32,
    f0: *mut i32,
    f0s: i32,
    f1: *mut i32,
    f1s: i32,
    xq: *mut i32,
    params: *const sgr_params_type,
) -> i64 {
    if w <= 0 || h <= 0 {
        return 0;
    }
    let (p, xqp, mut err) = (&*params, [*xq, *xq.offset(1)], 0_i64);
    for_each_sgr_row(
        CONVERT_TO_SHORTPTR(s8),
        w,
        h,
        ss,
        CONVERT_TO_SHORTPTR(d8),
        ds,
        f0,
        f0s,
        f1,
        f1s,
        p.r[0] > 0,
        p.r[1] > 0,
        |s, d, a, b| err += highbd_pixel_proj_error_row(s, d, a, b, xqp),
    );
    err
}

// SAFETY: `s8` and `d8` must be valid 8-bit 2D buffers of size `w x h`;
// `f0`/`f1` must be valid `i32` 2D buffers when enabled; `hm` must point to 2
// `[i64; 2]` rows, `cv` to 2 `i64` elements, and `params` must be valid.
pub unsafe extern "C-unwind" fn av1_calc_proj_params_c(
    s8: *const u8,
    w: i32,
    h: i32,
    ss: i32,
    d8: *const u8,
    ds: i32,
    f0: *mut i32,
    f0s: i32,
    f1: *mut i32,
    f1s: i32,
    hm: *mut [i64; 2],
    cv: *mut i64,
    params: *const sgr_params_type,
) {
    let p = &*params;
    if p.r[0] <= 0 && p.r[1] <= 0 {
        return;
    }
    let (mut ha, mut ca) = ([*hm, *hm.offset(1)], [*cv, *cv.offset(1)]);
    for_each_sgr_row(
        s8,
        w,
        h,
        ss,
        d8,
        ds,
        f0,
        f0s,
        f1,
        f1s,
        p.r[0] > 0,
        p.r[1] > 0,
        |s, d, a, b| {
            calc_proj_params_row(s, d, a, b, &mut ha, &mut ca);
        },
    );
    finalize_proj_params(&mut ha, &mut ca, i64::from(w) * i64::from(h), p);
    (*hm, *hm.offset(1), *cv, *cv.offset(1)) = (ha[0], ha[1], ca[0], ca[1]);
}

// SAFETY: `s8` and `d8` must be `CONVERT_TO_SHORTPTR`-encoded `u16` 2D buffers
// of size `w x h`; `f0`/`f1` must be valid `i32` 2D buffers when enabled; `hm`
// must point to 2 `[i64; 2]` rows, `cv` to 2 `i64`s, and `params` must be valid.
pub unsafe extern "C-unwind" fn av1_calc_proj_params_high_bd_c(
    s8: *const u8,
    w: i32,
    h: i32,
    ss: i32,
    d8: *const u8,
    ds: i32,
    f0: *mut i32,
    f0s: i32,
    f1: *mut i32,
    f1s: i32,
    hm: *mut [i64; 2],
    cv: *mut i64,
    params: *const sgr_params_type,
) {
    let p = &*params;
    if p.r[0] <= 0 && p.r[1] <= 0 {
        return;
    }
    let (mut ha, mut ca) = ([*hm, *hm.offset(1)], [*cv, *cv.offset(1)]);
    for_each_sgr_row(
        CONVERT_TO_SHORTPTR(s8),
        w,
        h,
        ss,
        CONVERT_TO_SHORTPTR(d8),
        ds,
        f0,
        f0s,
        f1,
        f1s,
        p.r[0] > 0,
        p.r[1] > 0,
        |s, d, a, b| calc_proj_params_row(s, d, a, b, &mut ha, &mut ca),
    );
    finalize_proj_params(&mut ha, &mut ca, i64::from(w) * i64::from(h), p);
    (*hm, *hm.offset(1), *cv, *cv.offset(1)) = (ha[0], ha[1], ca[0], ca[1]);
}

// SAFETY: `dgd` must cover `[vs - hw..ve + hw) x [hs - hw..he + hw)` at `ds`;
// `src` must cover `[vs..ve) x [hs..he)` at `ss`; `m` must point to `win^2`
// writable `i64`s and `h` to `win^4` writable `i64`s (`win <= 7`).
pub unsafe extern "C-unwind" fn av1_compute_stats_c(
    win: i32,
    dgd: *const u8,
    src: *const u8,
    _da: *mut i16,
    _sa: *mut i16,
    hs: i32,
    he: i32,
    vs: i32,
    ve: i32,
    ds: i32,
    ss: i32,
    m: *mut i64,
    h: *mut i64,
    down: i32,
) {
    let win2 = (win * win) as usize;
    let (ms, hl) = (
        core::slice::from_raw_parts_mut(m, win2),
        core::slice::from_raw_parts_mut(h, win2 * win2),
    );
    core_impl::compute_stats_lowbd_safe(win, vs, ve, he - hs, down, ms, hl, |i, cb| {
        visit_stats_row(
            win as usize,
            win >> 1,
            (he - hs) as usize,
            dgd,
            src,
            hs,
            ds as isize,
            ss as isize,
            i,
            cb,
        );
    });
}

// SAFETY: `dgd8` and `src8` must be `CONVERT_TO_SHORTPTR`-encoded `u16` buffers
// covering `[vs - hw..ve + hw) x [hs - hw..he + hw)` and `[vs..ve) x [hs..he)`;
// `m` must point to `win^2` writable `i64`s and `h` to `win^4` writable `i64`s.
pub unsafe extern "C-unwind" fn av1_compute_stats_highbd_c(
    win: i32,
    dgd8: *const u8,
    src8: *const u8,
    _da: *mut i16,
    _sa: *mut i16,
    hs: i32,
    he: i32,
    vs: i32,
    ve: i32,
    ds: i32,
    ss: i32,
    m: *mut i64,
    h: *mut i64,
    bd: aom_bit_depth_t,
) {
    let (win2, s, d) = (
        (win * win) as usize,
        CONVERT_TO_SHORTPTR(src8),
        CONVERT_TO_SHORTPTR(dgd8),
    );
    let (ms, hl) = (
        core::slice::from_raw_parts_mut(m, win2),
        core::slice::from_raw_parts_mut(h, win2 * win2),
    );
    core_impl::compute_stats_highbd_safe(win, vs, ve, he - hs, bd, ms, hl, |i, cb| {
        visit_stats_row(
            win as usize,
            win >> 1,
            (he - hs) as usize,
            d,
            s,
            hs,
            ds as isize,
            ss as isize,
            i,
            cb,
        );
    });
}

mod raw_pickrst {
    use super::core_impl::{PickrstFrameMeta, PickrstOps, SearchFfi as F};
    use super::*;

    #[derive(Copy, Clone)]
    struct SgrInitState {
        plane: i32,
        h_start: i32,
        h_end: i32,
        v_start: i32,
        v_end: i32,
        fs: i32,
        ep: i32,
        done_rows: i32,
        cur_row_h: i32,
        cur_col_end: i32,
    }

    pub(super) struct RawPickrstOps {
        src: *const YV12_BUFFER_CONFIG,
        cpi: *mut AV1_COMP,
        cm: *mut AV1_COMMON,
        num_planes: i32,
        highbd: i32,
        bit_depth: aom_bit_depth_t,
        sub_x: i32,
        sub_y: i32,
        plane_w: [i32; 3],
        plane_h: [i32; 3],
        src_bufs: [*const u8; 3],
        src_strides: [i32; 2],
        dgd_bufs: [*mut u8; 3],
        dgd_strides: [i32; 2],
        trial_bufs: [*mut u8; 3],
        trial_strides: [i32; 2],
        rst_tmpbuf: *mut i32,
        error: *mut aom_internal_error_info,
        rusi_caps: [usize; 3],
        prepared: bool,
        sgr_init: Option<SgrInitState>,
    }

    impl RawPickrstOps {
        // SAFETY: caller guarantees `src` and `cpi` point to valid, exclusively
        // accessible compressor/frame state with initialized `common.seq_params`,
        // `common.cur_frame`, `common.rst_info[0..num_planes].boundaries`, `common.error`
        // (active `setjmp`), `td.mb.e_mbd.tile_ctx`, and `common.rst_tmpbuf` (2 *
        // `RESTORATION_UNITPELS_MAX` `i32`s).
        pub(super) unsafe fn new(src: *const YV12_BUFFER_CONFIG, cpi: *mut AV1_COMP) -> Self {
            let (cm, x) = (&raw mut (*cpi).common, &raw mut (*cpi).td.mb);
            let (seq, dgd) = ((*cm).seq_params, &raw const (*(*cm).cur_frame).buf);
            av1_fill_lr_rates(&raw mut (*x).mode_costs, (*x).e_mbd.tile_ctx);
            (*x).rdmult = (*cpi).rd.RDMULT;
            let num_planes = av1_num_planes(cm);
            let (mut plane_w, mut plane_h) = ([0i32; 3], [0i32; 3]);
            for p in 0..(num_planes.clamp(0, 3) as usize) {
                av1_get_upsampled_plane_size(
                    cm,
                    i32::from(p > 0),
                    &raw mut plane_w[p],
                    &raw mut plane_h[p],
                );
            }
            Self {
                src,
                cpi,
                cm,
                num_planes,
                highbd: (*seq).use_highbitdepth as i32,
                bit_depth: (*seq).bit_depth,
                sub_x: (*seq).subsampling_x,
                sub_y: (*seq).subsampling_y,
                plane_w,
                plane_h,
                src_bufs: [
                    (*src).c2rust_unnamed_4.buffers[0],
                    (*src).c2rust_unnamed_4.buffers[1],
                    (*src).c2rust_unnamed_4.buffers[2],
                ],
                src_strides: (*src).c2rust_unnamed_3.strides,
                dgd_bufs: (*dgd).c2rust_unnamed_4.buffers,
                dgd_strides: (*dgd).c2rust_unnamed_3.strides,
                trial_bufs: [core::ptr::null_mut(); 3],
                trial_strides: [0; 2],
                rst_tmpbuf: (*cm).rst_tmpbuf,
                error: (*cm).error,
                rusi_caps: [0; 3],
                prepared: false,
                sgr_init: None,
            }
        }
    }

    impl PickrstOps for RawPickrstOps {
        fn read_frame_meta(&self) -> PickrstFrameMeta {
            // SAFETY: `self.cpi` and `self.cm` are exclusively accessible on the main thread.
            let (
                all_lossless,
                bit_depth,
                sb_size,
                mib_size_log2,
                subsampling_x,
                subsampling_y,
                base_qindex,
                rdmult,
                lpf,
                wiener_restore_cost,
                sgrproj_restore_cost,
                switchable_restore_cost,
                tr,
                tc,
                tile_row_start_sb,
                tile_col_start_sb,
            ) = unsafe {
                let (cm, cpi) = (self.cm, self.cpi);
                let seq = (*cm).seq_params;
                let (tr, tc) = ((*cm).tiles.rows as usize, (*cm).tiles.cols as usize);
                let (mut trs, mut tcs) = ([0i32; 65], [0i32; 65]);
                core::ptr::copy_nonoverlapping(
                    (&raw const (*cm).tiles.row_start_sb).cast::<i32>(),
                    trs.as_mut_ptr(),
                    tr + 1,
                );
                core::ptr::copy_nonoverlapping(
                    (&raw const (*cm).tiles.col_start_sb).cast::<i32>(),
                    tcs.as_mut_ptr(),
                    tc + 1,
                );
                (
                    (*cm).features.all_lossless,
                    (*seq).bit_depth,
                    (*seq).sb_size,
                    (*seq).mib_size_log2,
                    (*seq).subsampling_x,
                    (*seq).subsampling_y,
                    (*cm).quant_params.base_qindex,
                    (*cpi).td.mb.rdmult,
                    (*cpi).sf.lpf_sf,
                    (*cpi).td.mb.mode_costs.wiener_restore_cost,
                    (*cpi).td.mb.mode_costs.sgrproj_restore_cost,
                    (*cpi).td.mb.mode_costs.switchable_restore_cost,
                    tr,
                    tc,
                    trs,
                    tcs,
                )
            };
            let sb_w = i32::from(block_size_wide[sb_size as usize]);
            let min_lr = lpf.min_lr_unit_size.max(sb_w);
            let max_lr = lpf.max_lr_unit_size.max(min_lr);
            PickrstFrameMeta {
                all_lossless,
                num_planes: self.num_planes,
                bit_depth,
                sb_size,
                mib_size_log2,
                subsampling_x,
                subsampling_y,
                base_qindex,
                rdmult,
                min_lr_unit_size: min_lr,
                max_lr_unit_size: max_lr,
                disable_lr_luma: lpf.disable_loop_restoration_luma,
                disable_lr_chroma: lpf.disable_loop_restoration_chroma,
                lpf_sf: lpf,
                wiener_restore_cost,
                sgrproj_restore_cost,
                switchable_restore_cost,
                tile_rows: tr,
                tile_cols: tc,
                tile_row_start_sb,
                tile_col_start_sb,
            }
        }

        fn prepare_frame(&mut self, min_lr_unit_size: i32, plane_start: i32, plane_end: i32) {
            enum Prep {
                PlaneSize(i32),
                AllocPlane(
                    usize,
                    usize,
                    u32,
                    &'static [u8],
                    &'static [u8],
                    u32,
                    &'static [u8],
                    &'static [u8],
                ),
                ReallocTrial,
                Extend(usize, i32, i32, i32),
            }
            let (cm, cpi, hbd, err, sub_x, sub_y) = (
                self.cm,
                self.cpi,
                self.highbd,
                self.error,
                self.sub_x,
                self.sub_y,
            );
            let run = |op: Prep| -> (i32, i32, [(*mut u8, i32); 3]) {
                // SAFETY: `cm`, `cpi`, and `err` (active `setjmp`) are exclusively accessible on the main thread.
                unsafe {
                    match op {
                        Prep::PlaneSize(uv) => {
                            let (mut pw, mut ph) = (0, 0);
                            av1_get_upsampled_plane_size(cm, uv, &raw mut pw, &raw mut ph);
                            (pw, ph, [(core::ptr::null_mut(), 0); 3])
                        }
                        Prep::AllocPlane(p, n, l1, d1, r1, l2, d2, r2) => {
                            let rsi = &raw mut (*cm).rst_info[p];
                            aom_free((*rsi).unit_info.cast());
                            (*rsi).unit_info = core::ptr::null_mut();
                            let alloc = |bytes, line, dbg: &'static [u8], rel: &'static [u8]| {
                                c_assert!(
                                    (*err).setjmp != 0,
                                    c"((cm)->error)->setjmp",
                                    c"upstream/aom/av1/encoder/pickrst.c",
                                    line,
                                    c"allocate_search_structs"
                                );
                                let ptr = aom_memalign(16, bytes);
                                if ptr.is_null() {
                                    if cfg!(debug_assertions) {
                                        aom_internal_error(
                                            err,
                                            AOM_CODEC_MEM_ERROR,
                                            dbg.as_ptr().cast(),
                                            c"upstream/aom/av1/encoder/pickrst.c".as_ptr(),
                                            line as i32,
                                        );
                                    } else {
                                        aom_internal_error(
                                            err,
                                            AOM_CODEC_MEM_ERROR,
                                            rel.as_ptr().cast(),
                                        );
                                    }
                                }
                                ptr
                            };
                            (*rsi).unit_info =
                                alloc(size_of::<RestorationUnitInfo>().wrapping_mul(n), l1, d1, r1)
                                    .cast();
                            let rusi =
                                alloc(size_of::<RestUnitSearchInfo>().wrapping_mul(n), l2, d2, r2)
                                    .cast::<RestUnitSearchInfo>();
                            core::ptr::write_bytes(rusi, 0, n);
                            ((*cpi).pick_lr_ctxt.rusi[p], (*rsi).frame_restoration_type) =
                                (rusi, RESTORE_NONE);
                            (0, 0, [(core::ptr::null_mut(), 0); 3])
                        }
                        Prep::ReallocTrial => {
                            if aom_realloc_frame_buffer(
                                &raw mut (*cpi).trial_frame_rst,
                                (*cm).superres_upscaled_width,
                                (*cm).superres_upscaled_height,
                                sub_x,
                                sub_y,
                                hbd,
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
                                    err,
                                    AOM_CODEC_MEM_ERROR,
                                    c"Failed to allocate trial restored frame buffer".as_ptr(),
                                );
                            }
                            let tr = &(*cpi).trial_frame_rst;
                            let (b, s) = (tr.c2rust_unnamed_4.buffers, tr.c2rust_unnamed_3.strides);
                            (0, 0, [(b[0], s[0]), (b[1], s[1]), (b[2], s[1])])
                        }
                        Prep::Extend(p, pw, ph, ds) => {
                            av1_extend_frame(
                                self.dgd_bufs[p],
                                pw,
                                ph,
                                ds,
                                RESTORATION_BORDER,
                                RESTORATION_BORDER,
                                hbd,
                            );
                            (0, 0, [(core::ptr::null_mut(), 0); 3])
                        }
                    }
                }
            };
            for plane in 0..self.num_planes {
                let (pw, ph, _) = run(Prep::PlaneSize(i32::from(plane > 0)));
                let n = (av1_lr_count_units(min_lr_unit_size, pw) as usize)
                    .wrapping_mul(av1_lr_count_units(min_lr_unit_size, ph) as usize);
                run(Prep::AllocPlane(
                    plane as usize,
                    n,
                    2005,
                    b"Failed to allocate rsi->unit_info at %s:%d\0",
                    b"Failed to allocate rsi->unit_info\0",
                    2010,
                    b"Failed to allocate rusi at %s:%d\0",
                    b"Failed to allocate rusi\0",
                ));
                self.rusi_caps[plane as usize] = n;
            }
            let (_, _, tr) = run(Prep::ReallocTrial);
            self.trial_bufs = [tr[0].0, tr[1].0, tr[2].0];
            self.trial_strides = [tr[0].1, tr[1].1];
            for plane in plane_start..=plane_end {
                assert!((0..self.num_planes).contains(&plane));
                let is_uv = i32::from(plane != AOM_PLANE_Y);
                let (pw, ph, _) = run(Prep::PlaneSize(is_uv));
                self.plane_w[plane as usize] = pw;
                self.plane_h[plane as usize] = ph;
                run(Prep::Extend(
                    plane as usize,
                    pw,
                    ph,
                    self.dgd_strides[is_uv as usize],
                ));
            }
            self.prepared = true;
            self.sgr_init = None;
        }

        fn setup_plane_unit_size(
            &mut self,
            plane: i32,
            luma_unit_size: i32,
        ) -> (i32, i32, i32, i32, i32) {
            assert!((0..self.num_planes).contains(&plane) && luma_unit_size > 0);
            let (mut pw, mut ph) = (0, 0);
            // SAFETY: `self.cm` is valid and `plane` is bounds-checked above.
            let rsi = unsafe {
                av1_get_upsampled_plane_size(
                    self.cm,
                    i32::from(plane > 0),
                    &raw mut pw,
                    &raw mut ph,
                );
                &mut (*self.cm).rst_info[plane as usize]
            };
            self.plane_w[plane as usize] = pw;
            self.plane_h[plane as usize] = ph;
            let (hu, vu) = (
                av1_lr_count_units(luma_unit_size, pw),
                av1_lr_count_units(luma_unit_size, ph),
            );
            (
                rsi.restoration_unit_size,
                rsi.num_rest_units,
                rsi.horz_units,
                rsi.vert_units,
            ) = (luma_unit_size, hu * vu, hu, vu);
            (pw, ph, luma_unit_size, hu, hu * vu)
        }

        fn plane_crops(&self, plane: i32) -> (i32, i32, i32, i32) {
            assert!((0..self.num_planes).contains(&plane));
            let uv = usize::from(plane > 0);
            // SAFETY: `self.src` and `(*self.cm).cur_frame` are valid initialized frame buffers.
            unsafe {
                let (s, d) = (self.src, &raw const (*(*self.cm).cur_frame).buf);
                (
                    (*s).c2rust_unnamed_1.crop_widths[uv],
                    (*s).c2rust_unnamed_2.crop_heights[uv],
                    (*d).c2rust_unnamed_1.crop_widths[uv],
                    (*d).c2rust_unnamed_2.crop_heights[uv],
                )
            }
        }

        fn with_rusi(
            &mut self,
            plane: i32,
            unit_idx: i32,
            f: impl FnOnce(&mut RestUnitSearchInfo),
        ) {
            let (p, u) = (plane as usize, unit_idx as usize);
            assert!(
                self.prepared
                    && plane >= 0
                    && unit_idx >= 0
                    && p < self.num_planes as usize
                    && u < self.rusi_caps[p]
            );
            // SAFETY: `self.prepared`, `p < self.num_planes`, and `u < self.rusi_caps[p]` are checked above.
            f(unsafe { &mut *(*self.cpi).pick_lr_ctxt.rusi[p].add(u) });
        }

        fn commit_plane_rtype(&mut self, plane: i32, rtype: RestorationType) {
            assert!((0..self.num_planes).contains(&plane));
            let p = plane as usize;
            if rtype != RESTORE_NONE {
                assert!(self.prepared, "commit_plane_rtype before prepare_frame");
            }
            // SAFETY: `p < self.num_planes`, `self.prepared` (when `rtype != RESTORE_NONE`),
            // non-null pointers, and `n <= self.rusi_caps[p]` are checked before slicing.
            let slices = unsafe {
                let rsi = &mut (*self.cm).rst_info[p];
                rsi.frame_restoration_type = rtype;
                (rtype != RESTORE_NONE).then(|| {
                    let n =
                        usize::try_from(rsi.num_rest_units).expect("non-negative num_rest_units");
                    assert!(n <= self.rusi_caps[p]);
                    if n == 0 {
                        (&[][..], &mut [][..])
                    } else {
                        let rp = (*self.cpi).pick_lr_ctxt.rusi[p];
                        let up = rsi.unit_info;
                        assert!(!rp.is_null() && !up.is_null());
                        (
                            core::slice::from_raw_parts(rp, n),
                            core::slice::from_raw_parts_mut(
                                up.cast::<core::mem::MaybeUninit<RestorationUnitInfo>>(),
                                n,
                            ),
                        )
                    }
                })
            };
            if let Some((rusi_s, ui_s)) = slices {
                for (rusi_item, slot) in rusi_s.iter().zip(ui_s.iter_mut()) {
                    slot.write(build_unit_info_safe(rtype, rusi_item));
                }
            }
        }

        fn cleanup_rusi(&mut self) {
            for p in 0..self.num_planes as usize {
                // SAFETY: `pick_lr_ctxt.rusi[p]` was allocated via `aom_memalign` and is nulled immediately.
                unsafe {
                    aom_free((*self.cpi).pick_lr_ctxt.rusi[p].cast());
                    (*self.cpi).pick_lr_ctxt.rusi[p] = core::ptr::null_mut();
                }
                self.rusi_caps[p] = 0;
            }
            self.prepared = false;
            self.sgr_init = None;
        }

        fn search_ffi(&mut self, op: F<'_>) -> i64 {
            let (cm, cpi, src, hbd, bd, f0, err) = (
                self.cm,
                self.cpi,
                self.src,
                self.highbd,
                self.bit_depth,
                self.rst_tmpbuf,
                self.error,
            );
            let f1 = f0.wrapping_offset(RESTORATION_UNITPELS_MAX as isize);
            let plane_ptrs = |pl: i32| {
                assert!((0..self.num_planes).contains(&pl));
                let (p, uv) = (pl as usize, usize::from(pl > 0));
                (
                    self.dgd_bufs[p],
                    self.dgd_strides[uv],
                    self.src_bufs[p],
                    self.src_strides[uv],
                )
            };
            let check_limits = |pl: i32, l: &RestorationTileLimits| {
                assert!((0..self.num_planes).contains(&pl));
                let p = pl as usize;
                assert!(
                    l.h_start >= 0
                        && l.h_start <= l.h_end
                        && l.h_end <= self.plane_w[p]
                        && l.v_start >= 0
                        && l.v_start <= l.v_end
                        && l.v_end <= self.plane_h[p],
                    "pickrst limits out of plane bounds"
                );
            };
            enum Call<'a> {
                Reset(
                    &'a mut WienerInfo,
                    &'a mut SgrprojInfo,
                    &'a mut WienerInfo,
                    &'a mut SgrprojInfo,
                ),
                Corners(i32, i32, i32, BLOCK_SIZE, &'a mut (i32, i32, i32, i32)),
                Sse(usize, i32, i32, i32, i32),
                Var(usize, i32, i32, i32, i32),
                Stats(
                    i32,
                    *const u8,
                    *const u8,
                    i32,
                    i32,
                    i32,
                    i32,
                    i32,
                    i32,
                    i32,
                    *mut i64,
                    *mut i64,
                ),
                TryUnit(
                    usize,
                    i32,
                    i32,
                    &'a RestorationTileLimits,
                    &'a RestorationUnitInfo,
                    &'a mut RestorationLineBuffers,
                    i32,
                    i32,
                    *mut u8,
                    i32,
                    *mut u8,
                    i32,
                    usize,
                ),
                SgrTile(*const u8, i32, i32, i32, *mut i32, *mut i32, i32, i32),
                SgrProj(
                    *const u8,
                    i32,
                    i32,
                    i32,
                    *const u8,
                    i32,
                    i32,
                    *mut [i64; 2],
                    *mut i64,
                    &'a sgr_params_type,
                ),
                SgrErr(
                    *const u8,
                    i32,
                    i32,
                    i32,
                    *const u8,
                    i32,
                    i32,
                    [i32; 2],
                    &'a sgr_params_type,
                ),
            }
            let call = match op {
                F::ResetTileRefs(a, b, c, d) => Call::Reset(a, b, c, d),
                F::CornersInSb(pl, mr, mc, sb, out) => {
                    assert!((0..self.num_planes).contains(&pl) && mr >= 0 && mc >= 0);
                    Call::Corners(pl, mr, mc, sb, out)
                }
                F::SseNone(pl, l) => {
                    check_limits(pl, l);
                    let (db, _, sb, _) = plane_ptrs(pl);
                    assert!(!db.is_null() && !sb.is_null());
                    Call::Sse(
                        (3 * hbd + pl) as usize,
                        l.h_start,
                        l.h_end - l.h_start,
                        l.v_start,
                        l.v_end - l.v_start,
                    )
                }
                F::VarSrc(pl, l) => {
                    check_limits(pl, l);
                    let (_, _, sb, _) = plane_ptrs(pl);
                    assert!(!sb.is_null());
                    Call::Var(
                        (3 * hbd + pl) as usize,
                        l.h_start,
                        l.h_end - l.h_start,
                        l.v_start,
                        l.v_end - l.v_start,
                    )
                }
                F::WienerStats(pl, ww, l, dn, m, h) => {
                    assert!(self.prepared, "WienerStats before prepare_frame");
                    assert!(ww == 3 || ww == 5 || ww == 7, "invalid wiener window");
                    check_limits(pl, l);
                    let (db, ds, sb, ss) = plane_ptrs(pl);
                    let pw = self.plane_w[pl as usize];
                    assert!(!db.is_null() && !sb.is_null() && ds >= pw && ss >= pw);
                    Call::Stats(
                        ww,
                        db,
                        sb,
                        l.h_start,
                        l.h_end,
                        l.v_start,
                        l.v_end,
                        ds,
                        ss,
                        dn,
                        m.as_mut_ptr(),
                        h.as_mut_ptr(),
                    )
                }
                F::TryUnit(pl, pw, ph, l, rui, rlbs) => {
                    assert!(self.prepared, "TryUnit before prepare_frame");
                    check_limits(pl, l);
                    let (fb, fs, _, _) = plane_ptrs(pl);
                    let (p, uv) = (pl as usize, usize::from(pl > 0));
                    assert!(
                        pw == self.plane_w[p]
                            && ph == self.plane_h[p]
                            && !fb.is_null()
                            && !self.trial_bufs[p].is_null()
                    );
                    let (sx, sy) = (
                        i32::from(uv != 0 && self.sub_x != 0),
                        i32::from(uv != 0 && self.sub_y != 0),
                    );
                    Call::TryUnit(
                        p,
                        pw,
                        ph,
                        l,
                        rui,
                        rlbs,
                        sx,
                        sy,
                        fb,
                        fs,
                        self.trial_bufs[p],
                        self.trial_strides[uv],
                        (3 * hbd + pl) as usize,
                    )
                }
                F::SgrApplyTile(pl, l, ep, ro, co, w, h, fs) => {
                    assert!(self.prepared, "SgrApplyTile before prepare_frame");
                    check_limits(pl, l);
                    assert!((0..SGRPROJ_PARAMS).contains(&ep) && !f0.is_null());
                    let (lw, lh) = (l.h_end - l.h_start, l.v_end - l.v_start);
                    assert!(
                        ro >= 0
                            && co >= 0
                            && w > 0
                            && w <= RESTORATION_PROC_UNIT_SIZE
                            && h > 0
                            && h <= RESTORATION_PROC_UNIT_SIZE
                            && fs >= w,
                        "SgrApplyTile dimensions exceed 64x64 processing unit limit"
                    );
                    assert!(
                        ro.checked_add(h).is_some_and(|e| e <= lh)
                            && co.checked_add(w).is_some_and(|e| e <= lw)
                    );
                    let end = (ro + h - 1)
                        .checked_mul(fs)
                        .and_then(|v| v.checked_add(co))
                        .and_then(|v| v.checked_add(w))
                        .expect("sgr tmpbuf overflow");
                    assert!(end <= RESTORATION_UNITPELS_MAX);
                    let (db, ds, _, _) = plane_ptrs(pl);
                    assert!(!db.is_null() && ds >= self.plane_w[pl as usize]);
                    let mut st = if ro == 0 && co == 0 {
                        SgrInitState {
                            plane: pl,
                            h_start: l.h_start,
                            h_end: l.h_end,
                            v_start: l.v_start,
                            v_end: l.v_end,
                            fs,
                            ep,
                            done_rows: 0,
                            cur_row_h: h,
                            cur_col_end: 0,
                        }
                    } else {
                        let prev = self.sgr_init.expect("SgrApplyTile out of order");
                        assert!(
                            prev.plane == pl
                                && prev.h_start == l.h_start
                                && prev.h_end == l.h_end
                                && prev.v_start == l.v_start
                                && prev.v_end == l.v_end
                                && prev.fs == fs
                                && prev.ep == ep
                                && ro == prev.done_rows
                                && co == prev.cur_col_end
                                && (prev.cur_row_h == 0 || prev.cur_row_h == h),
                            "SgrApplyTile tile coverage mismatch"
                        );
                        prev
                    };
                    st.cur_row_h = h;
                    st.cur_col_end = co + w;
                    if st.cur_col_end == lw {
                        st.done_rows += h;
                        st.cur_row_h = 0;
                        st.cur_col_end = 0;
                    }
                    self.sgr_init = Some(st);
                    let dat = db.wrapping_offset(
                        (l.v_start + ro) as isize * ds as isize + (l.h_start + co) as isize,
                    );
                    let fo = ro as isize * fs as isize + co as isize;
                    Call::SgrTile(
                        dat,
                        w,
                        h,
                        ds,
                        f0.wrapping_offset(fo),
                        f1.wrapping_offset(fo),
                        fs,
                        ep,
                    )
                }
                F::SgrCalcProj(pl, l, fs, pr, hm, cv) => {
                    assert!(self.prepared, "SgrCalcProj before prepare_frame");
                    check_limits(pl, l);
                    assert!(!f0.is_null());
                    let (lw, lh) = (l.h_end - l.h_start, l.v_end - l.v_start);
                    let st = self.sgr_init.expect("SgrCalcProj before SgrApplyTile");
                    assert!(
                        st.plane == pl
                            && st.h_start == l.h_start
                            && st.h_end == l.h_end
                            && st.v_start == l.v_start
                            && st.v_end == l.v_end
                            && st.fs == fs
                            && st.done_rows == lh
                            && pr.r == av1_sgr_params[st.ep as usize].r,
                        "SgrCalcProj requires initialized rst_tmpbuf covering limits"
                    );
                    assert!(fs >= lw);
                    if lw > 0 && lh > 0 {
                        assert!((lh - 1)
                            .checked_mul(fs)
                            .and_then(|v| v.checked_add(lw))
                            .is_some_and(|e| e <= RESTORATION_UNITPELS_MAX));
                    }
                    let (db, ds, sb, ss) = plane_ptrs(pl);
                    let pw = self.plane_w[pl as usize];
                    assert!(!db.is_null() && !sb.is_null() && ds >= pw && ss >= pw);
                    let dat =
                        db.wrapping_offset(l.v_start as isize * ds as isize + l.h_start as isize);
                    let sp =
                        sb.wrapping_offset(l.v_start as isize * ss as isize + l.h_start as isize);
                    Call::SgrProj(
                        sp,
                        lw,
                        lh,
                        ss,
                        dat,
                        ds,
                        fs,
                        hm.as_mut_ptr(),
                        cv.as_mut_ptr(),
                        pr,
                    )
                }
                F::SgrProjErr(pl, l, fs, xq, pr) => {
                    assert!(self.prepared, "SgrProjErr before prepare_frame");
                    check_limits(pl, l);
                    assert!(!f0.is_null());
                    let (lw, lh) = (l.h_end - l.h_start, l.v_end - l.v_start);
                    let st = self.sgr_init.expect("SgrProjErr before SgrApplyTile");
                    assert!(
                        st.plane == pl
                            && st.h_start == l.h_start
                            && st.h_end == l.h_end
                            && st.v_start == l.v_start
                            && st.v_end == l.v_end
                            && st.fs == fs
                            && st.done_rows == lh
                            && pr.r == av1_sgr_params[st.ep as usize].r,
                        "SgrProjErr requires initialized rst_tmpbuf covering limits"
                    );
                    assert!(fs >= lw);
                    if lw > 0 && lh > 0 {
                        assert!((lh - 1)
                            .checked_mul(fs)
                            .and_then(|v| v.checked_add(lw))
                            .is_some_and(|e| e <= RESTORATION_UNITPELS_MAX));
                    }
                    let (db, ds, sb, ss) = plane_ptrs(pl);
                    let pw = self.plane_w[pl as usize];
                    assert!(!db.is_null() && !sb.is_null() && ds >= pw && ss >= pw);
                    let dat =
                        db.wrapping_offset(l.v_start as isize * ds as isize + l.h_start as isize);
                    let sp =
                        sb.wrapping_offset(l.v_start as isize * ss as isize + l.h_start as isize);
                    Call::SgrErr(sp, lw, lh, ss, dat, ds, fs, *xq, pr)
                }
            };
            // SAFETY: frame pointers, `rst_info.boundaries`, and `rst_tmpbuf` capacity follow
            // `RawPickrstOps::new`; `prepared` state, plane index, limits against `plane_w`/
            // `plane_h`, Wiener window, 64x64 SGR tile size, and initialized `sgr_init` region
            // are checked above.
            unsafe {
                match call {
                    Call::Reset(a, b, c, d) => {
                        set_default_wiener(a);
                        set_default_sgrproj(b);
                        set_default_wiener(c);
                        set_default_sgrproj(d);
                        0
                    }
                    Call::Corners(pl, mr, mc, sb, out) => {
                        let (mut c0, mut c1, mut r0, mut r1) = (0, 0, 0, 0);
                        let has = av1_loop_restoration_corners_in_sb(
                            cm,
                            pl,
                            mr,
                            mc,
                            sb,
                            &raw mut c0,
                            &raw mut c1,
                            &raw mut r0,
                            &raw mut r1,
                        );
                        *out = (c0, c1, r0, r1);
                        i64::from(has)
                    }
                    Call::Sse(idx, hs, w, vs, h) => sse_part_extractors[idx].expect("non-null")(
                        src,
                        &raw const (*(*cm).cur_frame).buf,
                        hs,
                        w,
                        vs,
                        h,
                    ),
                    Call::Var(idx, hs, w, vs, h) => {
                        var_part_extractors[idx].expect("non-null")(src, hs, w, vs, h) as i64
                    }
                    Call::Stats(ww, db, sb, hs, he, vs, ve, ds, ss, dn, mp, hp) => {
                        let n = core::ptr::null_mut();
                        if hbd != 0 {
                            av1_compute_stats_highbd_c(
                                ww, db, sb, n, n, hs, he, vs, ve, ds, ss, mp, hp, bd,
                            );
                        } else {
                            av1_compute_stats_c(
                                ww, db, sb, n, n, hs, he, vs, ve, ds, ss, mp, hp, dn,
                            );
                        }
                        0
                    }
                    Call::TryUnit(p, pw, ph, l, rui, rlbs, sx, sy, fb, fs, db, ds, idx) => {
                        av1_loop_restoration_filter_unit(
                            l,
                            rui,
                            &raw const (*cm).rst_info[p].boundaries,
                            rlbs,
                            pw,
                            ph,
                            sx,
                            sy,
                            hbd,
                            bd as i32,
                            fb,
                            fs,
                            db,
                            ds,
                            f0,
                            0,
                            err,
                        );
                        sse_part_extractors[idx].expect("non-null")(
                            src,
                            &raw const (*cpi).trial_frame_rst,
                            l.h_start,
                            l.h_end - l.h_start,
                            l.v_start,
                            l.v_end - l.v_start,
                        )
                    }
                    Call::SgrTile(dat, w, h, ds, t0, t1, fs, ep) => {
                        if av1_selfguided_restoration.expect("non-null")(
                            dat, w, h, ds, t0, t1, fs, ep, bd as i32, hbd,
                        ) != 0
                        {
                            aom_internal_error(
                                err,
                                AOM_CODEC_MEM_ERROR,
                                c"Error allocating buffer in av1_selfguided_restoration".as_ptr(),
                            );
                        }
                        0
                    }
                    Call::SgrProj(sp, w, h, ss, dat, ds, fs, mp, cp, pr) => {
                        let f = if hbd != 0 {
                            av1_calc_proj_params_high_bd_c
                        } else {
                            av1_calc_proj_params_c
                        };
                        f(sp, w, h, ss, dat, ds, f0, fs, f1, fs, mp, cp, pr);
                        0
                    }
                    Call::SgrErr(sp, w, h, ss, dat, ds, fs, mut xm, pr) => {
                        let f = if hbd != 0 {
                            av1_highbd_pixel_proj_error_c
                        } else {
                            av1_lowbd_pixel_proj_error_c
                        };
                        f(sp, w, h, ss, dat, ds, f0, fs, f1, fs, xm.as_mut_ptr(), pr)
                    }
                }
            }
        }
    }
}

// SAFETY: `src` and `cpi` must point to valid, initialized source buffer and
// compressor state (`common.seq_params`, `common.cur_frame`, `common.error`
// with active `setjmp`, `td.mb.e_mbd.tile_ctx`, and `common.rst_tmpbuf`).
pub unsafe extern "C-unwind" fn av1_pick_filter_restoration(
    src: *const YV12_BUFFER_CONFIG,
    cpi: *mut AV1_COMP,
) {
    let mut ops = raw_pickrst::RawPickrstOps::new(src, cpi);
    core_impl::pick_filter_restoration_safe(&mut ops);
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

    #[test]
    fn raw_pickrst_rejects_unprepared_and_oob_ops_miri_clean() {
        use core_impl::{PickrstOps, SearchFfi};

        let mut seq: Box<SequenceHeader> = unsafe { Box::new_zeroed().assume_init() };
        seq.bit_depth = AOM_BITS_8;
        seq.monochrome = 1;
        let mut cur_frame: Box<RefCntBuffer> = unsafe { Box::new_zeroed().assume_init() };
        let mut src: Box<YV12_BUFFER_CONFIG> = unsafe { Box::new_zeroed().assume_init() };
        let mut dgd_y = vec![0_u8; 64 * 64];
        let mut src_y = vec![0_u8; 64 * 64];
        unsafe {
            cur_frame.buf.c2rust_unnamed_4.buffers[0] = dgd_y.as_mut_ptr();
            cur_frame.buf.c2rust_unnamed_3.strides[0] = 64;
            src.c2rust_unnamed_4.buffers[0] = src_y.as_mut_ptr();
            src.c2rust_unnamed_3.strides[0] = 64;
        }
        let mut fc: Box<FRAME_CONTEXT> = unsafe { Box::new_zeroed().assume_init() };
        let mut cpi: Box<AV1_COMP> = unsafe { Box::new_zeroed().assume_init() };
        cpi.common.seq_params = &raw mut *seq;
        cpi.common.cur_frame = &raw mut *cur_frame;
        cpi.common.width = 16;
        cpi.common.height = 16;
        cpi.common.superres_upscaled_width = 16;
        cpi.common.superres_upscaled_height = 16;
        cpi.td.mb.e_mbd.tile_ctx = &raw mut *fc;

        let mut ops = unsafe { raw_pickrst::RawPickrstOps::new(&raw const *src, &raw mut *cpi) };

        // Probe 4: WienerStats past plane bounds (and before prepare_frame).
        let mut m = [0_i64; 49];
        let mut h = [0_i64; 2401];
        let bad_limits = RestorationTileLimits {
            h_start: 0,
            h_end: 64,
            v_start: 0,
            v_end: 64,
        };
        let p4 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ops.search_ffi(SearchFfi::WienerStats(0, 7, &bad_limits, 0, &mut m, &mut h));
        }));
        assert!(p4.is_err());

        // Probe 5: commit_plane_rtype before prepare_frame.
        let p5 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ops.commit_plane_rtype(0, RESTORE_WIENER);
        }));
        assert!(p5.is_err());

        // Round 2 Probes 4 & 14: prepared frame, SgrProjErr before SgrApplyTile, and 128x128 SgrApplyTile.
        let mut dgd_big = vec![0_u8; 160 * 160];
        let mut src_big = vec![0_u8; 160 * 160];
        let mut rst_tmpbuf = vec![0_i32; (RESTORATION_UNITPELS_MAX as usize) * 2];
        let mut err_info: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err_info.setjmp = 1;
        unsafe {
            cur_frame.buf.c2rust_unnamed_4.buffers[0] = dgd_big.as_mut_ptr().add(16 * 160 + 16);
            cur_frame.buf.c2rust_unnamed_3.strides[0] = 160;
            src.c2rust_unnamed_4.buffers[0] = src_big.as_mut_ptr().add(16 * 160 + 16);
            src.c2rust_unnamed_3.strides[0] = 160;
        }
        cpi.common.width = 128;
        cpi.common.height = 128;
        cpi.common.superres_upscaled_width = 128;
        cpi.common.superres_upscaled_height = 128;
        cpi.common.rst_tmpbuf = rst_tmpbuf.as_mut_ptr();
        cpi.common.error = &raw mut err_info;
        let mut ops2 = unsafe { raw_pickrst::RawPickrstOps::new(&raw const *src, &raw mut *cpi) };
        ops2.prepare_frame(128, 0, 0);
        let lim128 = RestorationTileLimits {
            h_start: 0,
            h_end: 128,
            v_start: 0,
            v_end: 128,
        };
        // Round 2 Probe 4: SgrProjErr before SgrApplyTile must trip the SGR init check (not plane bounds).
        let r2_p4 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ops2.search_ffi(SearchFfi::SgrProjErr(
                0,
                &lim128,
                136,
                &[0, 0],
                &av1_sgr_params[0],
            ));
        }));
        let p4_msg = r2_p4
            .expect_err("SgrProjErr before SgrApplyTile must panic")
            .downcast::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|b| b.downcast::<String>().map(|s| *s))
            .unwrap_or_default();
        assert!(
            p4_msg.contains("SgrProjErr before SgrApplyTile"),
            "unexpected panic message for Probe 4: {p4_msg}"
        );
        // Round 2 Probe 14: 128x128 SgrApplyTile must trip the <= 64x64 proc-unit check (not plane bounds).
        let r2_p14 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ops2.search_ffi(SearchFfi::SgrApplyTile(0, &lim128, 0, 0, 0, 128, 128, 136));
        }));
        let p14_msg = r2_p14
            .expect_err("128x128 SgrApplyTile must panic")
            .downcast::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|b| b.downcast::<String>().map(|s| *s))
            .unwrap_or_default();
        assert!(
            p14_msg.contains("SgrApplyTile dimensions exceed 64x64 processing unit limit"),
            "unexpected panic message for Probe 14: {p14_msg}"
        );
        ops2.cleanup_rusi();
        unsafe {
            aom_free(cpi.common.rst_info[0].unit_info.cast());
            cpi.common.rst_info[0].unit_info = core::ptr::null_mut();
            crate::aom_scale::generic::yv12config::aom_free_frame_buffer(
                &raw mut cpi.trial_frame_rst,
            );
        }
    }
}
