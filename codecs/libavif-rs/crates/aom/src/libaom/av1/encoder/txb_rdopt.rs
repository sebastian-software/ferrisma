/*
 * Copyright (c) 2021, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/txb_rdopt.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::mem::MaybeUninit;

use crate::av1::common::av1_rtcd::{av1_get_nz_map_contexts, av1_txb_init_levels};
use crate::av1::common::blockd::{fimode_to_intradir, get_plane_type, is_inter_block};
use crate::av1::common::common_data::txsize_log2_minus4;
use crate::av1::common::entropy::get_txsize_entropy_ctx;
use crate::av1::common::idct::av1_get_tx_scale;
use crate::av1::common::quant_common::{av1_get_iqmatrix, av1_get_qmatrix};
use crate::av1::common::scan::get_scan;
use crate::av1::common::txb_common::{get_txb_bhl, get_txb_high, get_txb_wide, tx_type_to_class};
use crate::av1::encoder::encodemb::av1_cost_skip_txb;
use crate::av1::encoder::encodetxb::{
    core_impl::get_txb_entropy_context as get_txb_entropy_context_safe, nz_map_ctx_offset_slice,
};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use crate::av1::common::blockd::{
        av1_get_ext_tx_set_type, av1_num_ext_tx_set, ext_tx_set_index,
    };
    use crate::av1::common::common_data::txsize_sqr_map;
    use crate::av1::common::txb_common::{
        av1_eob_offset_bits, get_br_ctx_eob, get_lower_levels_ctx_eob, get_padded_idx,
    };
    use crate::av1::encoder::encodetxb::{
        core_impl::{
            get_br_ctx_at, get_br_ctx_slice, get_lower_levels_ctx_at, get_lower_levels_ctx_slice,
        },
        eob_pos_token,
    };
    use crate::av1::encoder::txb_rdopt_utils::core_impl::get_dqv_at;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    pub(crate) static PLANE_RD_MULT_CHROMA: [[i32; 2]; 2] = [[17, 13], [16, 10]];
    pub(crate) static PLANE_RD_MULT: [[i32; 2]; 2] = [[17, 20], [16, 20]];

    static GOLOMB_BITS_COST: [i32; 32] = [
        0,
        512,
        512 * 3,
        512 * 3,
        512 * 5,
        512 * 5,
        512 * 5,
        512 * 5,
        512 * 7,
        512 * 7,
        512 * 7,
        512 * 7,
        512 * 7,
        512 * 7,
        512 * 7,
        512 * 7,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
        512 * 9,
    ];

    static GOLOMB_COST_DIFF: [i32; 32] = [
        0,
        512,
        512 * 2,
        0,
        512 * 2,
        0,
        0,
        0,
        512 * 2,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        512 * 2,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ];

    static COST_LUT: [i32; 15] = [
        -1143, 53, 545, 825, 1031, 1209, 1393, 1577, 1763, 1947, 2132, 2317, 2501, 2686, 2871,
    ];
    const CONST_TERM: i32 = 1 << AV1_PROB_COST_SHIFT;
    const LOGE_PAR: i32 = ((14427 << AV1_PROB_COST_SHIFT) + 5000) / 10000;

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_lower_levels_ctx_general(
        is_last: bool,
        scan_idx: usize,
        bhl: usize,
        width: usize,
        levels: &[u8],
        coeff_idx: usize,
        nz_ctx_offset: &[i8],
        tx_class: TX_CLASS,
    ) -> i32 {
        if is_last {
            if scan_idx == 0 {
                return 0;
            }
            if scan_idx <= ((width << bhl) >> 3) {
                return 1;
            }
            if scan_idx <= ((width << bhl) >> 2) {
                return 2;
            }
            return 3;
        }
        get_lower_levels_ctx_slice(levels, coeff_idx, bhl, nz_ctx_offset, tx_class)
    }

    #[inline(always)]
    pub(crate) fn get_coeff_dist(
        tcoeff: tran_low_t,
        dqcoeff: tran_low_t,
        shift: i32,
        qmatrix: Option<&[qm_val_t]>,
        coeff_idx: usize,
    ) -> i64 {
        let mut diff = i64::from((tcoeff - dqcoeff) * (1 << shift));
        let Some(qm) = qmatrix else {
            return diff * diff;
        };
        diff *= i64::from(qm[coeff_idx]);
        (diff * diff + (1i64 << (2 * AOM_QM_BITS - 1))) >> (2 * AOM_QM_BITS)
    }

    #[inline(always)]
    pub(crate) fn get_eob_cost(
        eob: i32,
        txb_eob_costs: &LV_MAP_EOB_COST,
        txb_costs: &LV_MAP_COEFF_COST,
        tx_class: TX_CLASS,
    ) -> i32 {
        let (eob_pt_raw, eob_extra) = eob_pos_token(eob);
        let eob_pt = eob_pt_raw.clamp(1, 11) as usize;
        let eob_multi_ctx = usize::from(u32::from(tx_class) != TX_CLASS_2D);
        let mut eob_cost = txb_eob_costs.eob_cost[eob_multi_ctx][eob_pt - 1];
        let offset_bits = i32::from(av1_eob_offset_bits[eob_pt]);
        if offset_bits > 0 {
            let eob_ctx = (eob_pt.saturating_sub(3)).min(8);
            let eob_shift = offset_bits - 1;
            let bit = usize::from((eob_extra & (1 << eob_shift)) != 0);
            eob_cost += txb_costs.eob_extra_cost[eob_ctx][bit];
            if offset_bits > 1 {
                eob_cost += (offset_bits - 1) * (1 << AV1_PROB_COST_SHIFT);
            }
        }
        eob_cost
    }

    #[inline]
    pub(crate) fn get_golomb_cost(abs_qc: i32) -> i32 {
        if abs_qc >= 1 + NUM_BASE_LEVELS + COEFF_BASE_RANGE {
            let r = abs_qc - COEFF_BASE_RANGE - NUM_BASE_LEVELS;
            let length = i32::BITS as i32 - r.leading_zeros() as i32;
            return (2 * length - 1) * (1 << AV1_PROB_COST_SHIFT);
        }
        0
    }

    #[inline(always)]
    pub(crate) fn get_br_cost(level: tran_low_t, coeff_lps: &[i32; 26]) -> i32 {
        let base_range =
            (level.wrapping_sub(NUM_BASE_LEVELS + 1) as u32).min(COEFF_BASE_RANGE as u32) as usize;
        coeff_lps[base_range] + get_golomb_cost(level)
    }

    #[inline(always)]
    pub(crate) fn get_br_cost_with_diff(level: tran_low_t, coeff_lps: &[i32; 26]) -> (i32, i32) {
        let base_range =
            (level.wrapping_sub(NUM_BASE_LEVELS + 1) as u32).min(COEFF_BASE_RANGE as u32) as usize;
        let mut diff = 0i32;
        let mut golomb_bits = 0i32;
        let threshold = COEFF_BASE_RANGE + 1 + NUM_BASE_LEVELS;
        if level <= threshold {
            diff += coeff_lps[base_range + COEFF_BASE_RANGE as usize + 1];
        }
        if level >= threshold {
            let r = level - COEFF_BASE_RANGE - NUM_BASE_LEVELS;
            if r < 32 {
                let r_idx = (r as u32).min(31) as usize;
                golomb_bits = GOLOMB_BITS_COST[r_idx];
                diff += GOLOMB_COST_DIFF[r_idx];
            } else {
                golomb_bits = get_golomb_cost(level);
                if (r & (r - 1)) == 0 {
                    diff += 1024;
                }
            }
        }
        (coeff_lps[base_range] + golomb_bits, diff)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn get_two_coeff_cost_simple(
        ci: usize,
        pos: usize,
        abs_qc: tran_low_t,
        coeff_ctx: usize,
        txb_costs: &LV_MAP_COEFF_COST,
        bhl: usize,
        tx_class: TX_CLASS,
        levels: &[u8],
    ) -> (i32, i32) {
        c_assert!(
            ci > 0,
            c"ci > 0",
            c"upstream/aom/av1/encoder/txb_rdopt_utils.h",
            126,
            c"get_two_coeff_cost_simple"
        );
        let base_row = &txb_costs.base_cost[coeff_ctx.min(41)];
        let abs_u = abs_qc as u32;
        let mut cost = base_row[abs_u.min(3) as usize];
        let mut diff = if abs_u <= 3 {
            base_row[(abs_u + 4) as usize]
        } else {
            0
        };
        if abs_qc != 0 {
            cost += 1 << AV1_PROB_COST_SHIFT;
            if abs_qc > NUM_BASE_LEVELS {
                let br_ctx = (get_br_ctx_at(levels, ci, pos, bhl, tx_class) as usize).min(20);
                let (br_cost, br_diff) = get_br_cost_with_diff(abs_qc, &txb_costs.lps_cost[br_ctx]);
                cost += br_cost;
                diff += br_diff;
            }
        }
        (cost, cost - diff)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn get_coeff_cost_eob(
        ci: usize,
        abs_qc: tran_low_t,
        sign: usize,
        coeff_ctx: usize,
        dc_sign_ctx: usize,
        txb_costs: &LV_MAP_COEFF_COST,
        bhl: usize,
        tx_class: TX_CLASS,
    ) -> i32 {
        let mut cost = txb_costs.base_eob_cost[coeff_ctx.min(3)]
            [(abs_qc as u32).saturating_sub(1).min(2) as usize];
        if abs_qc != 0 {
            if ci == 0 {
                cost += txb_costs.dc_sign_cost[dc_sign_ctx.min(2)][sign & 1];
            } else {
                cost += 1 << AV1_PROB_COST_SHIFT;
            }
            if abs_qc > NUM_BASE_LEVELS {
                let br_ctx = (get_br_ctx_eob(ci as i32, bhl as i32, tx_class) as usize).min(20);
                cost += get_br_cost(abs_qc, &txb_costs.lps_cost[br_ctx]);
            }
        }
        cost
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn get_coeff_cost_general(
        is_last: bool,
        ci: usize,
        abs_qc: tran_low_t,
        sign: usize,
        coeff_ctx: usize,
        dc_sign_ctx: usize,
        txb_costs: &LV_MAP_COEFF_COST,
        bhl: usize,
        tx_class: TX_CLASS,
        levels: &[u8],
    ) -> i32 {
        let abs_u = abs_qc as u32;
        let mut cost = if is_last {
            txb_costs.base_eob_cost[coeff_ctx.min(3)][abs_u.saturating_sub(1).min(2) as usize]
        } else {
            txb_costs.base_cost[coeff_ctx.min(41)][abs_u.min(3) as usize]
        };
        if abs_qc != 0 {
            if ci == 0 {
                cost += txb_costs.dc_sign_cost[dc_sign_ctx.min(2)][sign & 1];
            } else {
                cost += 1 << AV1_PROB_COST_SHIFT;
            }
            if abs_qc > NUM_BASE_LEVELS {
                let br_ctx = if is_last {
                    (get_br_ctx_eob(ci as i32, bhl as i32, tx_class) as usize).min(20)
                } else {
                    (get_br_ctx_slice(levels, ci, bhl, tx_class) as usize).min(20)
                };
                cost += get_br_cost(abs_qc, &txb_costs.lps_cost[br_ctx]);
            }
        }
        cost
    }

    #[inline(always)]
    pub(crate) fn get_qc_dqc_low(
        abs_qc: tran_low_t,
        sign: i32,
        dqv: i32,
        shift: i32,
    ) -> (tran_low_t, tran_low_t) {
        let abs_qc_low = abs_qc - 1;
        let qc_low = (-sign ^ abs_qc_low) + sign;
        c_assert!(
            (if sign != 0 { -abs_qc_low } else { abs_qc_low }) == qc_low,
            c"(sign ? -abs_qc_low : abs_qc_low) == *qc_low",
            c"upstream/aom/av1/encoder/txb_rdopt_utils.h",
            201,
            c"get_qc_dqc_low"
        );
        let abs_dqc_low = (abs_qc_low * dqv) >> shift;
        let dqc_low = (-sign ^ abs_dqc_low) + sign;
        c_assert!(
            (if sign != 0 { -abs_dqc_low } else { abs_dqc_low }) == dqc_low,
            c"(sign ? -abs_dqc_low : abs_dqc_low) == *dqc_low",
            c"upstream/aom/av1/encoder/txb_rdopt_utils.h",
            204,
            c"get_qc_dqc_low"
        );
        (qc_low, dqc_low)
    }

    #[inline]
    pub(crate) fn update_coeff_eob_fast(
        eob: &mut usize,
        shift: i32,
        dequant: [i16; 2],
        scan: &[i16],
        coeff: &[tran_low_t],
        qcoeff: &mut [tran_low_t],
        dqcoeff: &mut [tran_low_t],
    ) {
        let mut eob_out = *eob;
        let zbin = [
            i32::from(dequant[0]) + ((i32::from(dequant[0]) * 70 + ((1 << 7) >> 1)) >> 7),
            i32::from(dequant[1]) + ((i32::from(dequant[1]) * 70 + ((1 << 7) >> 1)) >> 7),
        ];
        for &rc_i16 in scan[..*eob].iter().rev() {
            let rc = rc_i16 as usize;
            let qc = qcoeff[rc];
            let c = coeff[rc];
            let coeff_sign = if c < 0 { -1 } else { 0 };
            let abs_coeff = i64::from((c ^ coeff_sign) - coeff_sign);
            if !((abs_coeff << (1 + shift)) < i64::from(zbin[usize::from(rc != 0)]) || qc == 0) {
                break;
            }
            eob_out -= 1;
            qcoeff[rc] = 0;
            dqcoeff[rc] = 0;
        }
        *eob = eob_out;
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn update_coeff_general(
        accu_rate: &mut i32,
        accu_dist: &mut i64,
        si: usize,
        eob: usize,
        tx_class: TX_CLASS,
        bhl: usize,
        width: usize,
        rdmult: i64,
        shift: i32,
        dc_sign_ctx: usize,
        dequant: &[i16; 2],
        scan: &[i16],
        nz_ctx_offset: &[i8],
        txb_costs: &LV_MAP_COEFF_COST,
        tcoeff: &[tran_low_t],
        qcoeff: &mut [tran_low_t],
        dqcoeff: &mut [tran_low_t],
        levels: &mut [u8],
        iqmatrix: Option<&[qm_val_t]>,
        qmatrix: Option<&[qm_val_t]>,
    ) {
        let qmask = qcoeff.len() - 1;
        let ci = (scan[si] as usize) & qmask;
        let qc = qcoeff[ci];
        let is_last = si + 1 == eob;
        let coeff_ctx = (get_lower_levels_ctx_general(
            is_last,
            si,
            bhl,
            width,
            levels,
            ci,
            nz_ctx_offset,
            tx_class,
        ) as usize)
            .min(41);
        if qc == 0 {
            *accu_rate += txb_costs.base_cost[coeff_ctx][0];
            return;
        }
        let sign = usize::from(qc < 0);
        let abs_qc = qc.wrapping_abs();
        let tqc = tcoeff[ci];
        let dqc = dqcoeff[ci];
        let rate = get_coeff_cost_general(
            is_last,
            ci,
            abs_qc,
            sign,
            coeff_ctx,
            dc_sign_ctx,
            txb_costs,
            bhl,
            tx_class,
            levels,
        );
        let (qc_low, dqc_low, abs_qc_low, rate_low) = if abs_qc == 1 {
            (0, 0, 0, txb_costs.base_cost[coeff_ctx][0])
        } else {
            let dqv = get_dqv_at(dequant, ci, iqmatrix);
            let (qc_l, dqc_l) = get_qc_dqc_low(abs_qc, sign as i32, dqv, shift);
            let abs_l = abs_qc - 1;
            let r_l = get_coeff_cost_general(
                is_last,
                ci,
                abs_l,
                sign,
                coeff_ctx,
                dc_sign_ctx,
                txb_costs,
                bhl,
                tx_class,
                levels,
            );
            (qc_l, dqc_l, abs_l, r_l)
        };

        let (dist_diff, dist_diff_low) = if qmatrix.is_none() {
            let tqc2 = i64::from(tqc) * 2;
            let scale = 1i64 << (2 * shift);
            let d0 = i64::from(dqc) * (i64::from(dqc) - tqc2) * scale;
            let dl = if abs_qc == 1 {
                0
            } else {
                i64::from(dqc_low) * (i64::from(dqc_low) - tqc2) * scale
            };
            (d0, dl)
        } else {
            let dist0 = get_coeff_dist(tqc, 0, shift, qmatrix, ci);
            let d0 = get_coeff_dist(tqc, dqc, shift, qmatrix, ci) - dist0;
            let dl = if abs_qc == 1 {
                0
            } else {
                get_coeff_dist(tqc, dqc_low, shift, qmatrix, ci) - dist0
            };
            (d0, dl)
        };

        let rd = ((i64::from(rate) * rdmult + ((1 << 9) >> 1)) >> 9)
            + dist_diff * i64::from(1 << RDDIV_BITS);
        let rd_low = ((i64::from(rate_low) * rdmult + ((1 << 9) >> 1)) >> 9)
            + dist_diff_low * i64::from(1 << RDDIV_BITS);
        if rd_low < rd {
            qcoeff[ci] = qc_low;
            dqcoeff[ci] = dqc_low;
            levels[get_padded_idx(ci as i32, bhl as i32) as usize] = abs_qc_low.min(127) as u8;
            *accu_rate += rate_low;
            *accu_dist += dist_diff_low;
        } else {
            *accu_rate += rate;
            *accu_dist += dist_diff;
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn update_coeff_simple<const TX_CLASS_V: u8>(
        accu_rate: &mut i32,
        ci: usize,
        pos: usize,
        bhl: usize,
        rdmult: i64,
        shift: i32,
        scale: i64,
        dequant: &[i16; 2],
        nz_ctx_offset: &[i8],
        txb_costs: &LV_MAP_COEFF_COST,
        tcoeff: &[tran_low_t],
        qcoeff: &mut [tran_low_t],
        dqcoeff: &mut [tran_low_t],
        levels: &mut [u8],
        sharpness: i32,
        iqmatrix: Option<&[qm_val_t]>,
        qmatrix: Option<&[qm_val_t]>,
    ) {
        let bhl = bhl.min(5);
        let qc = qcoeff[ci];
        let coeff_ctx = (get_lower_levels_ctx_at(levels, ci, pos, bhl, nz_ctx_offset, TX_CLASS_V)
            as u32)
            .min(41) as usize;
        if qc == 0 {
            *accu_rate += txb_costs.base_cost[coeff_ctx][0];
            return;
        }
        let abs_qc = qc.wrapping_abs();
        let abs_tqc = tcoeff[ci].wrapping_abs();
        let abs_dqc = dqcoeff[ci].wrapping_abs();
        if abs_qc == 1 {
            let base_cost = &txb_costs.base_cost[coeff_ctx];
            let rate = base_cost[1] + (1 << AV1_PROB_COST_SHIFT);
            if abs_dqc < abs_tqc {
                *accu_rate += rate;
                return;
            }
            if sharpness == 0 {
                let dist_diff = if let Some(qm) = qmatrix {
                    let qm_val = i64::from(qm[ci]);
                    let round = 1i64 << (2 * AOM_QM_BITS - 1);
                    let d0 = i64::from(abs_tqc << shift) * qm_val;
                    let dist0 = (d0 * d0 + round) >> (2 * AOM_QM_BITS);
                    let d1 = i64::from((abs_tqc - abs_dqc) << shift) * qm_val;
                    ((d1 * d1 + round) >> (2 * AOM_QM_BITS)) - dist0
                } else {
                    i64::from(abs_dqc) * (i64::from(abs_dqc) - i64::from(abs_tqc) * 2) * scale
                };
                let rate_low = rate - base_cost[5];
                let rd = ((i64::from(rate) * rdmult + ((1 << 9) >> 1)) >> 9)
                    + dist_diff * i64::from(1 << RDDIV_BITS);
                let rd_low = (i64::from(rate_low) * rdmult + ((1 << 9) >> 1)) >> 9;
                if rd_low < rd {
                    qcoeff[ci] = 0;
                    dqcoeff[ci] = 0;
                    levels[pos] = 0;
                    *accu_rate += rate_low;
                    return;
                }
            }
            *accu_rate += rate;
        } else {
            let (rate, rate_low) = get_two_coeff_cost_simple(
                ci, pos, abs_qc, coeff_ctx, txb_costs, bhl, TX_CLASS_V, levels,
            );
            if abs_dqc < abs_tqc {
                *accu_rate += rate;
                return;
            }
            let allow_lower_qc = sharpness == 0 || abs_qc > 1;
            if allow_lower_qc {
                let dqv = get_dqv_at(dequant, ci, iqmatrix);
                let abs_qc_low = abs_qc - 1;
                let abs_dqc_low = (abs_qc_low * dqv) >> shift;
                let (dist_diff, dist_diff_low) = if let Some(qm) = qmatrix {
                    let qm_val = i64::from(qm[ci]);
                    let round = 1i64 << (2 * AOM_QM_BITS - 1);
                    let d0 = i64::from(abs_tqc << shift) * qm_val;
                    let dist0 = (d0 * d0 + round) >> (2 * AOM_QM_BITS);
                    let d1 = i64::from((abs_tqc - abs_dqc) << shift) * qm_val;
                    let d2 = i64::from((abs_tqc - abs_dqc_low) << shift) * qm_val;
                    (
                        ((d1 * d1 + round) >> (2 * AOM_QM_BITS)) - dist0,
                        ((d2 * d2 + round) >> (2 * AOM_QM_BITS)) - dist0,
                    )
                } else {
                    let abs_tqc2 = i64::from(abs_tqc) << 1;
                    (
                        i64::from(abs_dqc) * (i64::from(abs_dqc) - abs_tqc2) * scale,
                        i64::from(abs_dqc_low) * (i64::from(abs_dqc_low) - abs_tqc2) * scale,
                    )
                };
                let rd = ((i64::from(rate) * rdmult + ((1 << 9) >> 1)) >> 9)
                    + dist_diff * i64::from(1 << RDDIV_BITS);
                let rd_low = ((i64::from(rate_low) * rdmult + ((1 << 9) >> 1)) >> 9)
                    + dist_diff_low * i64::from(1 << RDDIV_BITS);
                if rd_low < rd {
                    let sign = i32::from(qc < 0);
                    qcoeff[ci] = (-sign ^ abs_qc_low) + sign;
                    dqcoeff[ci] = (-sign ^ abs_dqc_low) + sign;
                    levels[pos] = abs_qc_low.min(127) as u8;
                    *accu_rate += rate_low;
                    return;
                }
            }
            *accu_rate += rate;
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn update_coeff_eob<const TX_CLASS_V: u8>(
        accu_rate: &mut i32,
        accu_dist: &mut i64,
        eob: &mut usize,
        nz_num: &mut usize,
        nz_ci: &mut [usize; 3],
        si: usize,
        bhl: usize,
        width: usize,
        dc_sign_ctx: usize,
        rdmult: i64,
        shift: i32,
        scale: i64,
        dequant: &[i16; 2],
        scan: &[i16],
        nz_ctx_offset: &[i8],
        txb_eob_costs: &LV_MAP_EOB_COST,
        txb_costs: &LV_MAP_COEFF_COST,
        tcoeff: &[tran_low_t],
        qcoeff: &mut [tran_low_t],
        dqcoeff: &mut [tran_low_t],
        levels: &mut [u8],
        sharpness: i32,
        iqmatrix: Option<&[qm_val_t]>,
        qmatrix: Option<&[qm_val_t]>,
    ) {
        c_assert!(
            si + 1 != *eob,
            c"si != *eob - 1",
            c"upstream/aom/av1/encoder/txb_rdopt.c",
            194,
            c"update_coeff_eob"
        );
        let bhl = bhl.min(5);
        let qmask = qcoeff.len() - 1;
        let ci = (scan[si] as usize) & qmask;
        let pos = (ci + ((ci >> bhl) << 2)) & 2047;
        let qc = qcoeff[ci];
        let coeff_ctx = (get_lower_levels_ctx_at(levels, ci, pos, bhl, nz_ctx_offset, TX_CLASS_V)
            as u32)
            .min(41) as usize;
        if qc == 0 {
            *accu_rate += txb_costs.base_cost[coeff_ctx][0];
            return;
        }
        let dqv = get_dqv_at(dequant, ci, iqmatrix);
        let mut lower_level = false;
        let abs_qc = qc.wrapping_abs();
        let tqc = tcoeff[ci];
        let dqc = dqcoeff[ci];
        let sign = usize::from(qc < 0);
        let (qc_low, dqc_low, abs_qc_low) = if abs_qc != 1 {
            let (qc_l, dqc_l) = get_qc_dqc_low(abs_qc, sign as i32, dqv, shift);
            (qc_l, dqc_l, abs_qc - 1)
        } else {
            (0, 0, 0)
        };
        let (mut rate, rate_low) = if ci != 0 {
            get_two_coeff_cost_simple(
                ci, pos, abs_qc, coeff_ctx, txb_costs, bhl, TX_CLASS_V, levels,
            )
        } else {
            let dc_cost = |level: tran_low_t| {
                get_coeff_cost_general(
                    false,
                    ci,
                    level,
                    sign,
                    coeff_ctx,
                    dc_sign_ctx,
                    txb_costs,
                    bhl,
                    TX_CLASS_V,
                    levels,
                )
            };
            (dc_cost(abs_qc), dc_cost(abs_qc_low))
        };

        let (mut dist, dist_low) = if let Some(qm) = qmatrix {
            let qm_val = i64::from(qm[ci]);
            let round = 1i64 << (2 * AOM_QM_BITS - 1);
            let d0 = i64::from(tqc << shift) * qm_val;
            let dist0 = (d0 * d0 + round) >> (2 * AOM_QM_BITS);
            let d1 = i64::from((tqc - dqc) << shift) * qm_val;
            let d = ((d1 * d1 + round) >> (2 * AOM_QM_BITS)) - dist0;
            let dl = if abs_qc == 1 {
                0
            } else {
                let d2 = i64::from((tqc - dqc_low) << shift) * qm_val;
                ((d2 * d2 + round) >> (2 * AOM_QM_BITS)) - dist0
            };
            (d, dl)
        } else {
            let tqc2 = i64::from(tqc) * 2;
            let d = i64::from(dqc) * (i64::from(dqc) - tqc2) * scale;
            let dl = if abs_qc == 1 {
                0
            } else {
                i64::from(dqc_low) * (i64::from(dqc_low) - tqc2) * scale
            };
            (d, dl)
        };

        let mut rd = ((i64::from(*accu_rate + rate) * rdmult + ((1 << 9) >> 1)) >> 9)
            + (*accu_dist + dist) * i64::from(1 << RDDIV_BITS);
        let rd_low = ((i64::from(*accu_rate + rate_low) * rdmult + ((1 << 9) >> 1)) >> 9)
            + (*accu_dist + dist_low) * i64::from(1 << RDDIV_BITS);

        let mut lower_level_new_eob = false;
        let new_eob = si + 1;
        let coeff_ctx_new_eob =
            get_lower_levels_ctx_eob(bhl as i32, width as i32, si as i32) as usize;
        let new_eob_cost = get_eob_cost(new_eob as i32, txb_eob_costs, txb_costs, TX_CLASS_V);
        let mut rate_coeff_eob = new_eob_cost
            + get_coeff_cost_eob(
                ci,
                abs_qc,
                sign,
                coeff_ctx_new_eob,
                dc_sign_ctx,
                txb_costs,
                bhl,
                TX_CLASS_V,
            );
        let mut dist_new_eob = dist;
        let mut rd_new_eob = ((i64::from(rate_coeff_eob) * rdmult + ((1 << 9) >> 1)) >> 9)
            + dist_new_eob * i64::from(1 << RDDIV_BITS);
        if abs_qc_low > 0 {
            let rate_coeff_eob_low = new_eob_cost
                + get_coeff_cost_eob(
                    ci,
                    abs_qc_low,
                    sign,
                    coeff_ctx_new_eob,
                    dc_sign_ctx,
                    txb_costs,
                    bhl,
                    TX_CLASS_V,
                );
            let dist_new_eob_low = dist_low;
            let rd_new_eob_low = ((i64::from(rate_coeff_eob_low) * rdmult + ((1 << 9) >> 1)) >> 9)
                + dist_new_eob_low * i64::from(1 << RDDIV_BITS);
            if rd_new_eob_low < rd_new_eob {
                lower_level_new_eob = true;
                rd_new_eob = rd_new_eob_low;
                rate_coeff_eob = rate_coeff_eob_low;
                dist_new_eob = dist_new_eob_low;
            }
        }

        let qc_threshold = if si <= 5 { 2 } else { 1 };
        let allow_lower_qc = sharpness == 0 || abs_qc > qc_threshold;
        if allow_lower_qc && rd_low < rd {
            lower_level = true;
            rd = rd_low;
            rate = rate_low;
            dist = dist_low;
        }

        if (sharpness == 0 || new_eob >= 5) && rd_new_eob < rd {
            for &last_ci in &nz_ci[..(*nz_num).min(3)] {
                let last_ci = last_ci & qmask;
                let last_pos = (last_ci + ((last_ci >> bhl) << 2)) & 2047;
                levels[last_pos] = 0;
                qcoeff[last_ci] = 0;
                dqcoeff[last_ci] = 0;
            }
            *eob = new_eob;
            *nz_num = 0;
            *accu_rate = rate_coeff_eob;
            *accu_dist = dist_new_eob;
            lower_level = lower_level_new_eob;
        } else {
            *accu_rate += rate;
            *accu_dist += dist;
        }

        if lower_level {
            qcoeff[ci] = qc_low;
            dqcoeff[ci] = dqc_low;
            levels[pos] = abs_qc_low.min(127) as u8;
        }
        if qcoeff[ci] != 0 {
            nz_ci[(*nz_num).min(2)] = ci;
            *nz_num += 1;
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn update_skip(
        accu_rate: &mut i32,
        accu_dist: i64,
        eob: &mut usize,
        nz_ci: &[usize],
        rdmult: i64,
        skip_cost: i32,
        non_skip_cost: i32,
        qcoeff: &mut [tran_low_t],
        dqcoeff: &mut [tran_low_t],
    ) {
        let rd = ((i64::from(*accu_rate + non_skip_cost) * rdmult + ((1 << 9) >> 1)) >> 9)
            + accu_dist * i64::from(1 << RDDIV_BITS);
        let rd_new_eob = (i64::from(skip_cost) * rdmult + ((1 << 9) >> 1)) >> 9;
        if rd_new_eob < rd {
            for &ci in nz_ci {
                qcoeff[ci] = 0;
                dqcoeff[ci] = 0;
            }
            *accu_rate = 0;
            *eob = 0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_tx_type_cost(
        mode_costs: &ModeCosts,
        plane: i32,
        is_inter: i32,
        lossless: bool,
        tx_size: TX_SIZE,
        tx_type: TX_TYPE,
        reduced_tx_set_used: i32,
        intra_dir: PREDICTION_MODE,
    ) -> i32 {
        if plane > 0 {
            return 0;
        }
        let square_tx_size = txsize_sqr_map[tx_size as usize] as usize;
        let set_type = av1_get_ext_tx_set_type(tx_size, is_inter, reduced_tx_set_used) as usize;
        if av1_num_ext_tx_set[set_type] > 1 && !lossless {
            let ext_tx_set = ext_tx_set_index[is_inter as usize][set_type];
            if ext_tx_set > 0 {
                if is_inter != 0 {
                    return mode_costs.inter_tx_type_costs[ext_tx_set as usize][square_tx_size]
                        [tx_type as usize];
                }
                return mode_costs.intra_tx_type_costs[ext_tx_set as usize][square_tx_size]
                    [intra_dir as usize][tx_type as usize];
            }
        }
        0
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn update_coeff_eob_facade<const TX_CLASS_V: u8>(
        accu_rate: &mut i32,
        accu_dist: &mut i64,
        eob: &mut usize,
        nz_num: &mut usize,
        nz_ci: &mut [usize; 3],
        si: &mut i32,
        bhl: usize,
        width: usize,
        dc_sign_ctx: usize,
        rdmult: i64,
        shift: i32,
        scale: i64,
        dequant: &[i16; 2],
        scan: &[i16],
        nz_ctx_offset: &[i8],
        txb_eob_costs: &LV_MAP_EOB_COST,
        txb_costs: &LV_MAP_COEFF_COST,
        tcoeff: &[tran_low_t],
        qcoeff: &mut [tran_low_t],
        dqcoeff: &mut [tran_low_t],
        levels: &mut [u8],
        sharpness: i32,
        iqmatrix: Option<&[qm_val_t]>,
        qmatrix: Option<&[qm_val_t]>,
        max_nz_num: usize,
    ) {
        let bhl = bhl.min(5);
        while *si >= 0 && *nz_num <= max_nz_num {
            update_coeff_eob::<TX_CLASS_V>(
                accu_rate,
                accu_dist,
                eob,
                nz_num,
                nz_ci,
                *si as usize,
                bhl,
                width,
                dc_sign_ctx,
                rdmult,
                shift,
                scale,
                dequant,
                scan,
                nz_ctx_offset,
                txb_eob_costs,
                txb_costs,
                tcoeff,
                qcoeff,
                dqcoeff,
                levels,
                sharpness,
                iqmatrix,
                qmatrix,
            );
            *si -= 1;
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn update_coeff_simple_facade<const TX_CLASS_V: u8>(
        accu_rate: &mut i32,
        si: &mut i32,
        bhl: usize,
        rdmult: i64,
        shift: i32,
        scale: i64,
        dequant: &[i16; 2],
        scan: &[i16],
        nz_ctx_offset: &[i8],
        txb_costs: &LV_MAP_COEFF_COST,
        tcoeff: &[tran_low_t],
        qcoeff: &mut [tran_low_t],
        dqcoeff: &mut [tran_low_t],
        levels: &mut [u8],
        sharpness: i32,
        iqmatrix: Option<&[qm_val_t]>,
        qmatrix: Option<&[qm_val_t]>,
        rate_limit: i32,
    ) {
        let bhl = bhl.min(5);
        let qmask = qcoeff.len() - 1;
        let end_si = (*si as usize).min(scan.len() - 1);
        let mut rate = *accu_rate;
        let mut cur_si = *si;
        for &ci_i16 in scan[1..end_si + 1].iter().rev() {
            if rate >= rate_limit {
                break;
            }
            let ci = (ci_i16 as usize) & qmask;
            let pos = (ci + ((ci >> bhl) << 2)) & 2047;
            update_coeff_simple::<TX_CLASS_V>(
                &mut rate,
                ci,
                pos,
                bhl,
                rdmult,
                shift,
                scale,
                dequant,
                nz_ctx_offset,
                txb_costs,
                tcoeff,
                qcoeff,
                dqcoeff,
                levels,
                sharpness,
                iqmatrix,
                qmatrix,
            );
            cur_si -= 1;
        }
        *accu_rate = rate;
        *si = cur_si;
    }

    pub(crate) struct OptimizeTxbResult {
        pub eob: usize,
        pub rate_cost: i32,
        pub early_exit: bool,
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn optimize_txb_core(
        mut eob: usize,
        tx_class: TX_CLASS,
        bhl: usize,
        width: usize,
        rdmult: i64,
        shift: i32,
        txb_ctx: &TXB_CTX,
        sharpness: i32,
        rate_limit: i32,
        tx_type_cost: i32,
        dequant: &[i16; 2],
        scan: &[i16],
        nz_ctx_offset: &[i8],
        txb_eob_costs: &LV_MAP_EOB_COST,
        txb_costs: &LV_MAP_COEFF_COST,
        tcoeff: &[tran_low_t],
        qcoeff: &mut [tran_low_t],
        dqcoeff: &mut [tran_low_t],
        levels: &mut [u8],
        iqmatrix: Option<&[qm_val_t]>,
        qmatrix: Option<&[qm_val_t]>,
    ) -> OptimizeTxbResult {
        let non_skip_cost = txb_costs.txb_skip_cost[txb_ctx.txb_skip_ctx as usize][0];
        let skip_cost = txb_costs.txb_skip_cost[txb_ctx.txb_skip_ctx as usize][1];
        let dc_sign_ctx = txb_ctx.dc_sign_ctx as usize;
        assert!(
            qcoeff.len().is_power_of_two()
                && qcoeff.len() <= 1024
                && tcoeff.len() == qcoeff.len()
                && dqcoeff.len() == qcoeff.len()
                && nz_ctx_offset.len() >= qcoeff.len()
                && iqmatrix.is_none_or(|m| m.len() >= qcoeff.len())
                && qmatrix.is_none_or(|m| m.len() >= qcoeff.len())
        );
        let bhl = bhl.min(5);
        let qmask = qcoeff.len() - 1;
        let nz_ctx_offset = &nz_ctx_offset[..qcoeff.len()];
        let iqmatrix = iqmatrix.map(|m| &m[..qcoeff.len()]);
        let qmatrix = qmatrix.map(|m| &m[..qcoeff.len()]);
        let scale = 1i64 << (2 * shift);
        let mut accu_rate = get_eob_cost(eob as i32, txb_eob_costs, txb_costs, tx_class);
        let mut accu_dist = 0i64;
        let mut si = eob as i32 - 1;
        let ci = (scan[si as usize] as usize) & qmask;
        let qc = qcoeff[ci];
        let abs_qc = qc.wrapping_abs();
        let sign = usize::from(qc < 0);
        let max_nz_num = 2usize;
        let mut nz_num = 1usize;
        let mut nz_ci = [ci, 0, 0];

        if abs_qc >= 2 {
            update_coeff_general(
                &mut accu_rate,
                &mut accu_dist,
                si as usize,
                eob,
                tx_class,
                bhl,
                width,
                rdmult,
                shift,
                dc_sign_ctx,
                dequant,
                scan,
                nz_ctx_offset,
                txb_costs,
                tcoeff,
                qcoeff,
                dqcoeff,
                levels,
                iqmatrix,
                qmatrix,
            );
            si -= 1;
        } else {
            c_assert!(
                abs_qc == 1,
                c"abs_qc == 1",
                c"upstream/aom/av1/encoder/txb_rdopt.c",
                489,
                c"av1_optimize_txb"
            );
            let coeff_ctx = get_lower_levels_ctx_eob(bhl as i32, width as i32, si) as usize;
            accu_rate += get_coeff_cost_eob(
                ci,
                abs_qc,
                sign,
                coeff_ctx,
                dc_sign_ctx,
                txb_costs,
                bhl,
                tx_class,
            );
            let tqc = tcoeff[ci];
            let dqc = dqcoeff[ci];
            let dist = get_coeff_dist(tqc, dqc, shift, qmatrix, ci);
            let dist0 = get_coeff_dist(tqc, 0, shift, qmatrix, ci);
            accu_dist += dist - dist0;
            si -= 1;
        }

        if si >= 0 {
            match u32::from(tx_class) {
                TX_CLASS_2D => update_coeff_eob_facade::<{ TX_CLASS_2D as u8 }>(
                    &mut accu_rate,
                    &mut accu_dist,
                    &mut eob,
                    &mut nz_num,
                    &mut nz_ci,
                    &mut si,
                    bhl,
                    width,
                    dc_sign_ctx,
                    rdmult,
                    shift,
                    scale,
                    dequant,
                    scan,
                    nz_ctx_offset,
                    txb_eob_costs,
                    txb_costs,
                    tcoeff,
                    qcoeff,
                    dqcoeff,
                    levels,
                    sharpness,
                    iqmatrix,
                    qmatrix,
                    max_nz_num,
                ),
                TX_CLASS_HORIZ => update_coeff_eob_facade::<{ TX_CLASS_HORIZ as u8 }>(
                    &mut accu_rate,
                    &mut accu_dist,
                    &mut eob,
                    &mut nz_num,
                    &mut nz_ci,
                    &mut si,
                    bhl,
                    width,
                    dc_sign_ctx,
                    rdmult,
                    shift,
                    scale,
                    dequant,
                    scan,
                    nz_ctx_offset,
                    txb_eob_costs,
                    txb_costs,
                    tcoeff,
                    qcoeff,
                    dqcoeff,
                    levels,
                    sharpness,
                    iqmatrix,
                    qmatrix,
                    max_nz_num,
                ),
                TX_CLASS_VERT => update_coeff_eob_facade::<{ TX_CLASS_VERT as u8 }>(
                    &mut accu_rate,
                    &mut accu_dist,
                    &mut eob,
                    &mut nz_num,
                    &mut nz_ci,
                    &mut si,
                    bhl,
                    width,
                    dc_sign_ctx,
                    rdmult,
                    shift,
                    scale,
                    dequant,
                    scan,
                    nz_ctx_offset,
                    txb_eob_costs,
                    txb_costs,
                    tcoeff,
                    qcoeff,
                    dqcoeff,
                    levels,
                    sharpness,
                    iqmatrix,
                    qmatrix,
                    max_nz_num,
                ),
                _ => {
                    c_assert!(
                        false,
                        c"false",
                        c"upstream/aom/av1/encoder/txb_rdopt.c",
                        515,
                        c"av1_optimize_txb"
                    );
                }
            }
        }

        if si == -1 && nz_num <= max_nz_num && sharpness == 0 {
            update_skip(
                &mut accu_rate,
                accu_dist,
                &mut eob,
                &nz_ci[..nz_num],
                rdmult,
                skip_cost,
                non_skip_cost,
                qcoeff,
                dqcoeff,
            );
        }

        let block_rate = non_skip_cost + tx_type_cost;
        let coeff_rate_limit = rate_limit.saturating_sub(block_rate);
        if si >= 1 && accu_rate < coeff_rate_limit {
            match u32::from(tx_class) {
                TX_CLASS_2D => update_coeff_simple_facade::<{ TX_CLASS_2D as u8 }>(
                    &mut accu_rate,
                    &mut si,
                    bhl,
                    rdmult,
                    shift,
                    scale,
                    dequant,
                    scan,
                    nz_ctx_offset,
                    txb_costs,
                    tcoeff,
                    qcoeff,
                    dqcoeff,
                    levels,
                    sharpness,
                    iqmatrix,
                    qmatrix,
                    coeff_rate_limit,
                ),
                TX_CLASS_HORIZ => update_coeff_simple_facade::<{ TX_CLASS_HORIZ as u8 }>(
                    &mut accu_rate,
                    &mut si,
                    bhl,
                    rdmult,
                    shift,
                    scale,
                    dequant,
                    scan,
                    nz_ctx_offset,
                    txb_costs,
                    tcoeff,
                    qcoeff,
                    dqcoeff,
                    levels,
                    sharpness,
                    iqmatrix,
                    qmatrix,
                    coeff_rate_limit,
                ),
                TX_CLASS_VERT => update_coeff_simple_facade::<{ TX_CLASS_VERT as u8 }>(
                    &mut accu_rate,
                    &mut si,
                    bhl,
                    rdmult,
                    shift,
                    scale,
                    dequant,
                    scan,
                    nz_ctx_offset,
                    txb_costs,
                    tcoeff,
                    qcoeff,
                    dqcoeff,
                    levels,
                    sharpness,
                    iqmatrix,
                    qmatrix,
                    coeff_rate_limit,
                ),
                _ => {
                    c_assert!(
                        false,
                        c"false",
                        c"upstream/aom/av1/encoder/txb_rdopt.c",
                        535,
                        c"av1_optimize_txb"
                    );
                }
            }
        }

        if si > 0 {
            return OptimizeTxbResult {
                eob,
                rate_cost: accu_rate + block_rate,
                early_exit: true,
            };
        }

        if si == 0 {
            let mut dummy_dist = 0i64;
            update_coeff_general(
                &mut accu_rate,
                &mut dummy_dist,
                0,
                eob,
                tx_class,
                bhl,
                width,
                rdmult,
                shift,
                dc_sign_ctx,
                dequant,
                scan,
                nz_ctx_offset,
                txb_costs,
                tcoeff,
                qcoeff,
                dqcoeff,
                levels,
                iqmatrix,
                qmatrix,
            );
        }

        if eob == 0 {
            accu_rate += skip_cost;
        } else {
            accu_rate += block_rate;
        }

        OptimizeTxbResult {
            eob,
            rate_cost: accu_rate,
            early_exit: false,
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn warehouse_efficients_txb_eob1(
        tx_class: TX_CLASS,
        bhl: usize,
        txb_ctx: &TXB_CTX,
        tx_type_cost: i32,
        eob_costs: &LV_MAP_EOB_COST,
        coeff_costs: &LV_MAP_COEFF_COST,
        v: tran_low_t,
        last_pos: usize,
    ) -> i32 {
        let mut cost = coeff_costs.txb_skip_cost[txb_ctx.txb_skip_ctx as usize][0];
        cost += tx_type_cost;
        cost += get_eob_cost(1, eob_costs, coeff_costs, tx_class);
        if v != 0 {
            let sign = if v < 0 { -1 } else { 0 };
            let level = (v ^ sign) - sign;
            let level_u = level as u32;
            cost += coeff_costs.base_eob_cost[0][level_u.saturating_sub(1).min(2) as usize];
            if level > NUM_BASE_LEVELS {
                let ctx = (get_br_ctx_eob(last_pos as i32, bhl as i32, tx_class) as usize).min(20);
                cost += get_br_cost(level, &coeff_costs.lps_cost[ctx]);
            }
            let sign01 = ((-sign) as usize) & 1;
            cost += coeff_costs.dc_sign_cost[(txb_ctx.dc_sign_ctx as usize).min(2)][sign01];
            return cost;
        }
        cost + coeff_costs.base_cost[0][0]
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn warehouse_efficients_txb_core<const TX_CLASS_V: u8>(
        eob: usize,
        bhl: usize,
        txb_ctx: &TXB_CTX,
        tx_type_cost: i32,
        eob_costs: &LV_MAP_EOB_COST,
        coeff_costs: &LV_MAP_COEFF_COST,
        qcoeff: &[tran_low_t],
        scan: &[i16],
        levels: &[u8],
        coeff_ctx_at: impl Fn(usize) -> i8,
    ) -> i32 {
        let mut cost = coeff_costs.txb_skip_cost[txb_ctx.txb_skip_ctx as usize][0];
        cost += tx_type_cost;
        cost += get_eob_cost(eob as i32, eob_costs, coeff_costs, TX_CLASS_V);

        assert!(qcoeff.len().is_power_of_two() && qcoeff.len() <= 1024);
        let bhl = bhl.min(5);
        let qmask = qcoeff.len() - 1;
        let lps_cost = &coeff_costs.lps_cost;
        let scan_eob = &scan[..eob];
        let last_idx = eob - 1;
        let last_pos = (scan_eob[last_idx] as usize) & qmask;
        let v = qcoeff[last_pos];
        if v != 0 {
            let sign = if v < 0 { -1 } else { 0 };
            let level = (v ^ sign) - sign;
            let coeff_ctx = (coeff_ctx_at(last_pos) as u32).min(3) as usize;
            cost += coeff_costs.base_eob_cost[coeff_ctx]
                [(level as u32).saturating_sub(1).min(2) as usize];
            if level > NUM_BASE_LEVELS {
                let ctx =
                    (get_br_ctx_eob(last_pos as i32, bhl as i32, TX_CLASS_V) as usize).min(20);
                cost += get_br_cost(level, &lps_cost[ctx]);
            }
            if last_idx != 0 {
                cost += 1 << AV1_PROB_COST_SHIFT;
            } else {
                let sign01 = ((-sign) as usize) & 1;
                cost += coeff_costs.dc_sign_cost[(txb_ctx.dc_sign_ctx as usize).min(2)][sign01];
                return cost;
            }
        }

        let base_cost = &coeff_costs.base_cost;
        if eob >= 2 {
            for &pos_i16 in scan_eob[1..last_idx].iter().rev() {
                let pos = (pos_i16 as usize) & qmask;
                let coeff_ctx = (coeff_ctx_at(pos) as u32).min(41) as usize;
                let v0 = qcoeff[pos];
                if v0 == 0 {
                    cost += base_cost[coeff_ctx][0];
                } else {
                    let level = v0.wrapping_abs();
                    let level_u = v0.unsigned_abs();
                    cost += base_cost[coeff_ctx][level_u.min(3) as usize];
                    cost += 1 << AV1_PROB_COST_SHIFT;
                    if level > NUM_BASE_LEVELS {
                        let pos_pad = (pos + ((pos >> bhl) << 2)) & 2047;
                        let ctx =
                            (get_br_ctx_at(levels, pos, pos_pad, bhl, TX_CLASS_V) as usize).min(20);
                        cost += get_br_cost(level, &lps_cost[ctx]);
                    }
                }
            }
        }

        let dc_pos = (scan_eob[0] as usize) & qmask;
        let v_dc = qcoeff[dc_pos];
        let coeff_ctx_dc = (coeff_ctx_at(dc_pos) as u32).min(41) as usize;
        if v_dc == 0 {
            cost += base_cost[coeff_ctx_dc][0];
        } else {
            let sign = if v_dc < 0 { -1 } else { 0 };
            let level = (v_dc ^ sign) - sign;
            cost += base_cost[coeff_ctx_dc][(level as u32).min(3) as usize];
            let sign01 = ((-sign) as usize) & 1;
            cost += coeff_costs.dc_sign_cost[(txb_ctx.dc_sign_ctx as usize).min(2)][sign01];
            if level > NUM_BASE_LEVELS {
                let dc_pos_pad = (dc_pos + ((dc_pos >> bhl) << 2)) & 2047;
                let ctx =
                    (get_br_ctx_at(levels, dc_pos, dc_pos_pad, bhl, TX_CLASS_V) as usize).min(20);
                cost += get_br_cost(level, &lps_cost[ctx]);
            }
        }
        cost
    }

    pub(crate) fn cost_coeffs_txb_estimate(qcoeff: &[tran_low_t], scan: &[i16], eob: usize) -> i32 {
        assert!(qcoeff.len().is_power_of_two() && qcoeff.len() <= 1024);
        let qmask = qcoeff.len() - 1;
        let scan_eob = &scan[..eob];
        let mut cost = 0i32;
        let last_pos = (scan_eob[eob - 1] as usize) & qmask;
        let v = qcoeff[last_pos].wrapping_abs() - 1;
        cost += v << (AV1_PROB_COST_SHIFT + 2);
        for &pos_i16 in scan_eob[..eob - 1].iter().rev() {
            let idx = qcoeff[(pos_i16 as usize) & qmask].unsigned_abs().min(14) as usize;
            cost += COST_LUT[idx];
        }
        cost += (CONST_TERM + LOGE_PAR) * (eob as i32 - 1);
        cost
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn warehouse_efficients_txb_laplacian_core(
        eob: usize,
        tx_class: TX_CLASS,
        txb_ctx: &TXB_CTX,
        tx_type_cost: i32,
        eob_costs: &LV_MAP_EOB_COST,
        coeff_costs: &LV_MAP_COEFF_COST,
        qcoeff: &[tran_low_t],
        scan: &[i16],
    ) -> i32 {
        let mut cost = coeff_costs.txb_skip_cost[txb_ctx.txb_skip_ctx as usize][0];
        cost += tx_type_cost;
        cost += get_eob_cost(eob as i32, eob_costs, coeff_costs, tx_class);
        cost += cost_coeffs_txb_estimate(qcoeff, scan, eob);
        cost
    }
}

// SAFETY: caller guarantees `x`, `xd`, and `(*xd).mi[0]` are valid readable structs.
#[inline(always)]
unsafe fn read_tx_type_cost(
    x: *const MACROBLOCK,
    xd: *const MACROBLOCKD,
    plane: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    reduced_tx_set_used: i32,
) -> i32 {
    if plane > 0 {
        return 0;
    }
    let mbmi = *(*xd).mi;
    let is_inter = is_inter_block(mbmi);
    let lossless = (*xd).lossless[(*mbmi).segment_id() as usize] != 0;
    let intra_dir = if (*mbmi).filter_intra_mode_info.use_filter_intra != 0 {
        fimode_to_intradir[(*mbmi).filter_intra_mode_info.filter_intra_mode as usize]
    } else {
        (*mbmi).mode
    };
    core_impl::get_tx_type_cost(
        &(*x).mode_costs,
        plane,
        is_inter,
        lossless,
        tx_size,
        tx_type,
        reduced_tx_set_used,
        intra_dir,
    )
}

// SAFETY: caller guarantees `cpi`, `x`, `txb_ctx`, and `rate_cost` point to valid
// encoder/block state with `eob > 0`, valid `coeff`/`qcoeff`/`dqcoeff` buffers for
// `block` on `plane`, and initialized `av1_txb_init_levels` RTCD dispatch.
pub unsafe extern "C-unwind" fn av1_optimize_txb(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txb_ctx: *const TXB_CTX,
    rate_cost: *mut i32,
    sharpness: i32,
) -> i32 {
    optimize_txb_below(
        cpi,
        x,
        plane,
        block,
        tx_size,
        tx_type,
        txb_ctx,
        rate_cost,
        sharpness,
        i32::MAX,
    )
}

// SAFETY: caller guarantees `cpi`, `x`, `txb_ctx`, and `rate_cost` point to valid
// encoder/block state as required by `av1_optimize_b` and `av1_optimize_txb`.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn optimize_b_below(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txb_ctx: *const TXB_CTX,
    rate_cost: *mut i32,
    rate_limit: i32,
) -> i32 {
    let xd = &raw mut (*x).e_mbd;
    let p = &raw mut (*x).plane[plane as usize];
    let eob = i32::from(*(*p).eobs.offset(block as isize));
    let segment_id = (*(*(*xd).mi)).segment_id() as usize;
    if eob == 0 || (*cpi).optimize_seg_arr[segment_id] == 0 || (*xd).lossless[segment_id] != 0 {
        rate_cost.write(av1_cost_skip_txb(
            &raw const (*x).coeff_costs,
            txb_ctx,
            plane,
            tx_size,
        ));
        return eob;
    }
    optimize_txb_below(
        cpi,
        x,
        plane,
        block,
        tx_size,
        tx_type,
        txb_ctx,
        rate_cost,
        (*cpi).oxcf.algo_cfg.sharpness,
        rate_limit,
    )
}

/// `av1_optimize_txb` for a caller that has no use for a block costing
/// `rate_limit` or more. The rate only grows, so the search ends as soon as it
/// gets there. `rate_cost` is then a lower bound of at least `rate_limit`, and
/// the coefficients, the eob and the entropy context are not final. `i32::MAX`
/// is the full search.
// SAFETY: caller guarantees `cpi`, `x`, `txb_ctx`, and `rate_cost` point to valid
// encoder/block state with `eob > 0`, non-aliasing `coeff`/`qcoeff`/`dqcoeff` buffers
// covering the active block coefficients, and initialized `av1_txb_init_levels` RTCD.
#[allow(clippy::too_many_arguments)]
unsafe fn optimize_txb_below(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txb_ctx: *const TXB_CTX,
    rate_cost: *mut i32,
    sharpness: i32,
    rate_limit: i32,
) -> i32 {
    let xd = &raw mut (*x).e_mbd;
    let p = &raw mut (*x).plane[plane as usize];
    let scan_order = get_scan(tx_size, tx_type);
    let scan_ptr = (*scan_order).scan;
    let shift = av1_get_tx_scale(tx_size);
    let eob = i32::from(*(*p).eobs.offset(block as isize));
    c_assert!(
        eob > 0,
        c"eob > 0",
        c"upstream/aom/av1/encoder/txb_rdopt.c",
        425,
        c"av1_optimize_txb"
    );

    let dequant = [*(*p).dequant_QTX, *(*p).dequant_QTX.add(1)];
    let cm = &raw const (*cpi).common;
    let iqmatrix_ptr = av1_get_iqmatrix(&raw const (*cm).quant_params, xd, plane, tx_size, tx_type);
    let qmatrix_ptr = if (*cpi).oxcf.tune_cfg.dist_metric == AOM_DIST_METRIC_QM_PSNR {
        av1_get_qmatrix(&raw const (*cm).quant_params, xd, plane, tx_size, tx_type)
    } else {
        core::ptr::null()
    };

    let block_offset = (block << 4) as isize;
    let qcoeff_ptr = (*p).qcoeff.offset(block_offset);
    let dqcoeff_ptr = (*p).dqcoeff.offset(block_offset);
    let tcoeff_ptr = (*p).coeff.offset(block_offset);

    let plane_type = get_plane_type(plane);
    let txs_ctx = get_txsize_entropy_ctx(tx_size) as usize;
    let tx_class = tx_type_to_class[tx_type as usize];
    let mbmi = *(*xd).mi;
    let bhl = get_txb_bhl(tx_size);
    let width = get_txb_wide(tx_size);
    let height = get_txb_high(tx_size);
    c_assert!(
        height == (1 << bhl),
        c"height == (1 << bhl)",
        c"upstream/aom/av1/encoder/txb_rdopt.c",
        435,
        c"av1_optimize_txb"
    );
    let (w_usize, h_usize) = (width as usize, height as usize);
    let n_coeffs = w_usize * h_usize;
    let eob_usize = eob as usize;
    let is_inter = is_inter_block(mbmi);

    let txb_costs = &(*x).coeff_costs.coeff_costs[txs_ctx][plane_type as usize];
    let eob_multi_size = txsize_log2_minus4[tx_size as usize] as usize;
    let txb_eob_costs = &(*x).coeff_costs.eob_costs[eob_multi_size][plane_type as usize];

    let rshift = if (*cpi).oxcf.tune_cfg.tuning == AOM_TUNE_IQ
        || (*cpi).oxcf.tune_cfg.tuning == AOM_TUNE_SSIMULACRA2
    {
        7
    } else {
        5
    };
    let trellis_rd_mult = if (*cpi).sf.tx_sf.use_chroma_trellis_rd_mult != 0 {
        &core_impl::PLANE_RD_MULT_CHROMA
    } else {
        &core_impl::PLANE_RD_MULT
    };
    let rdmult = (i64::from((*x).rdmult)
        * i64::from(8 - sharpness)
        * i64::from(
            trellis_rd_mult[is_inter as usize][plane_type as usize] << (2 * ((*xd).bd - 8)),
        )
        + i64::from((1 << rshift) >> 1))
        >> rshift;

    let stride = h_usize + TX_PAD_HOR as usize;
    let levels_offset = (TX_PAD_TOP * (height + TX_PAD_HOR)) as usize;
    // x86-64 SSE4.1/AVX2 `av1_txb_init_levels` only initializes `stride * (w + TX_PAD_BOTTOM)`
    // bytes while `levels_buf` keeps 1312 bytes of total headroom for SIMD vector loads.
    let levels_len = stride * (w_usize + TX_PAD_BOTTOM as usize);
    let mut levels_buf = MaybeUninit::<[u8; 1312]>::uninit();
    let mut single_level = [0u8; 1];
    let levels_slice: &mut [u8] = if eob > 1 {
        let levels_ptr = levels_buf.as_mut_ptr().cast::<u8>().add(levels_offset);
        av1_txb_init_levels.expect("non-null function pointer")(
            qcoeff_ptr, width, height, levels_ptr,
        );
        core::slice::from_raw_parts_mut(levels_ptr, levels_len)
    } else {
        &mut single_level
    };

    let tx_type_cost = read_tx_type_cost(
        x,
        xd,
        plane,
        tx_size,
        tx_type,
        i32::from((*cm).features.reduced_tx_set_used),
    );
    let scan_slice = core::slice::from_raw_parts(scan_ptr, eob_usize);
    let buf_len = if eob == 1 {
        (scan_slice[0] as usize) + 1
    } else {
        n_coeffs
    };
    let nz_ctx_offset = nz_map_ctx_offset_slice(tx_size, n_coeffs);
    let tcoeff_slice = core::slice::from_raw_parts(tcoeff_ptr, buf_len);
    let qcoeff_slice = core::slice::from_raw_parts_mut(qcoeff_ptr, buf_len);
    let dqcoeff_slice = core::slice::from_raw_parts_mut(dqcoeff_ptr, buf_len);
    let iqmatrix_slice =
        (!iqmatrix_ptr.is_null()).then(|| core::slice::from_raw_parts(iqmatrix_ptr, buf_len));
    let qmatrix_slice =
        (!qmatrix_ptr.is_null()).then(|| core::slice::from_raw_parts(qmatrix_ptr, buf_len));

    let res = core_impl::optimize_txb_core(
        eob_usize,
        tx_class,
        bhl as usize,
        w_usize,
        rdmult,
        shift,
        &*txb_ctx,
        sharpness,
        rate_limit,
        tx_type_cost,
        &dequant,
        scan_slice,
        nz_ctx_offset,
        txb_eob_costs,
        txb_costs,
        tcoeff_slice,
        qcoeff_slice,
        dqcoeff_slice,
        levels_slice,
        iqmatrix_slice,
        qmatrix_slice,
    );

    if res.early_exit {
        rate_cost.write(res.rate_cost);
        return res.eob as i32;
    }

    *(*p).eobs.offset(block as isize) = res.eob as u16;
    *(*p).txb_entropy_ctx.offset(block as isize) =
        get_txb_entropy_context_safe(qcoeff_slice, scan_slice, res.eob);
    rate_cost.write(res.rate_cost);
    res.eob as i32
}

// SAFETY: caller guarantees `x` and `txb_ctx` point to valid macroblock/context state,
// `plane` is in `0..3`, `block` is in range for `plane`, and RTCD pointers
// `av1_txb_init_levels` and `av1_get_nz_map_contexts` are initialized.
pub unsafe extern "C-unwind" fn av1_cost_coeffs_txb(
    x: *const MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txb_ctx: *const TXB_CTX,
    reduced_tx_set_used: i32,
) -> i32 {
    let p = &raw const (*x).plane[plane as usize];
    let eob = i32::from(*(*p).eobs.offset(block as isize));
    let txs_ctx = get_txsize_entropy_ctx(tx_size) as usize;
    let plane_type = get_plane_type(plane);
    let coeff_costs = &(*x).coeff_costs.coeff_costs[txs_ctx][plane_type as usize];
    if eob == 0 {
        return coeff_costs.txb_skip_cost[(*txb_ctx).txb_skip_ctx as usize][1];
    }

    let xd = &raw const (*x).e_mbd;
    let tx_class = tx_type_to_class[tx_type as usize];
    let qcoeff_ptr = (*p).qcoeff.offset((block << 4) as isize);
    let bhl = get_txb_bhl(tx_size);
    let width = get_txb_wide(tx_size);
    let height = get_txb_high(tx_size);
    let (w_usize, h_usize) = (width as usize, height as usize);
    let n_coeffs = w_usize * h_usize;
    let eob_usize = eob as usize;

    let scan_order = get_scan(tx_size, tx_type);
    let scan_ptr = (*scan_order).scan;
    let eob_multi_size = txsize_log2_minus4[tx_size as usize] as usize;
    let eob_costs = &(*x).coeff_costs.eob_costs[eob_multi_size][plane_type as usize];

    let tx_type_cost = read_tx_type_cost(x, xd, plane, tx_size, tx_type, reduced_tx_set_used);
    if eob == 1 {
        let last_pos = *scan_ptr as usize;
        return core_impl::warehouse_efficients_txb_eob1(
            tx_class,
            bhl as usize,
            &*txb_ctx,
            tx_type_cost,
            eob_costs,
            coeff_costs,
            *qcoeff_ptr.add(last_pos),
            last_pos,
        );
    }

    let stride = h_usize + TX_PAD_HOR as usize;
    let levels_offset = (TX_PAD_TOP * (height + TX_PAD_HOR)) as usize;
    // x86-64 SSE4.1/AVX2 `av1_txb_init_levels` only initializes `stride * (w + TX_PAD_BOTTOM)`
    // bytes while `levels_buf` keeps 1312 bytes of total headroom for SIMD vector loads.
    let levels_len = stride * (w_usize + TX_PAD_BOTTOM as usize);
    let mut levels_buf = MaybeUninit::<[u8; 1312]>::uninit();
    let levels_ptr = levels_buf.as_mut_ptr().cast::<u8>().add(levels_offset);
    let mut coeff_contexts = MaybeUninit::<crate::platform::Aligned16<[i8; 4096]>>::uninit();
    let ctx_ptr = coeff_contexts.as_mut_ptr().cast::<i8>();
    av1_txb_init_levels.expect("non-null function pointer")(qcoeff_ptr, width, height, levels_ptr);
    // SAFETY: `coeff_contexts` is 16-byte aligned with 4096 bytes of headroom as
    // required by SSE2/NEON `av1_get_nz_map_contexts` kernels; `levels_buf` has 1312
    // bytes total and `av1_txb_init_levels` initialized `levels_ptr[..levels_len]`,
    // while `av1_get_nz_map_contexts` initializes `ctx_ptr[scan[i]]` for `0..eob`.
    av1_get_nz_map_contexts.expect("non-null function pointer")(
        levels_ptr, scan_ptr, eob, tx_size, tx_class, ctx_ptr,
    );

    let scan_slice = core::slice::from_raw_parts(scan_ptr, eob_usize);
    let qcoeff_slice = core::slice::from_raw_parts(qcoeff_ptr, n_coeffs);
    let levels_slice = core::slice::from_raw_parts(levels_ptr, levels_len);

    match u32::from(tx_class) {
        TX_CLASS_2D => core_impl::warehouse_efficients_txb_core::<{ TX_CLASS_2D as u8 }>(
            eob_usize,
            bhl as usize,
            &*txb_ctx,
            tx_type_cost,
            eob_costs,
            coeff_costs,
            qcoeff_slice,
            scan_slice,
            levels_slice,
            |pos| *ctx_ptr.add(pos),
        ),
        TX_CLASS_VERT => core_impl::warehouse_efficients_txb_core::<{ TX_CLASS_VERT as u8 }>(
            eob_usize,
            bhl as usize,
            &*txb_ctx,
            tx_type_cost,
            eob_costs,
            coeff_costs,
            qcoeff_slice,
            scan_slice,
            levels_slice,
            |pos| *ctx_ptr.add(pos),
        ),
        TX_CLASS_HORIZ => core_impl::warehouse_efficients_txb_core::<{ TX_CLASS_HORIZ as u8 }>(
            eob_usize,
            bhl as usize,
            &*txb_ctx,
            tx_type_cost,
            eob_costs,
            coeff_costs,
            qcoeff_slice,
            scan_slice,
            levels_slice,
            |pos| *ctx_ptr.add(pos),
        ),
        _ => {
            c_assert!(
                false,
                c"0 && \"Invalid TX_CLASS\"",
                c"upstream/aom/av1/encoder/txb_rdopt.c",
                781,
                c"av1_cost_coeffs_txb"
            );
            0
        }
    }
}

// SAFETY: caller guarantees `x` and `txb_ctx` point to valid macroblock/context state,
// `plane == 0`, and when `adjust_eob != 0`, `(*x).plane[0]`'s `qcoeff`, `dqcoeff`,
// and `eobs` are exclusively writable for this thread.
pub unsafe extern "C-unwind" fn av1_cost_coeffs_txb_laplacian(
    x: *const MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txb_ctx: *const TXB_CTX,
    reduced_tx_set_used: i32,
    adjust_eob: i32,
) -> i32 {
    let p = &raw const (*x).plane[plane as usize];
    let mut eob = usize::from(*(*p).eobs.offset(block as isize));
    let scan_order = get_scan(tx_size, tx_type);
    let scan_ptr = (*scan_order).scan;
    let n_coeffs = (get_txb_wide(tx_size) * get_txb_high(tx_size)) as usize;
    let block_offset = (block << 4) as isize;

    if adjust_eob != 0 && eob > 0 {
        let scan_slice = core::slice::from_raw_parts(scan_ptr, eob);
        let dequant = [*(*p).dequant_QTX, *(*p).dequant_QTX.add(1)];
        let coeff_slice = core::slice::from_raw_parts((*p).coeff.offset(block_offset), n_coeffs);
        let qcoeff_slice =
            core::slice::from_raw_parts_mut((*p).qcoeff.offset(block_offset), n_coeffs);
        let dqcoeff_slice =
            core::slice::from_raw_parts_mut((*p).dqcoeff.offset(block_offset), n_coeffs);
        core_impl::update_coeff_eob_fast(
            &mut eob,
            av1_get_tx_scale(tx_size),
            dequant,
            scan_slice,
            coeff_slice,
            qcoeff_slice,
            dqcoeff_slice,
        );
        *(*p).eobs.offset(block as isize) = eob as u16;
    }

    let txs_ctx = get_txsize_entropy_ctx(tx_size) as usize;
    let plane_type = get_plane_type(plane);
    let coeff_costs = &(*x).coeff_costs.coeff_costs[txs_ctx][plane_type as usize];
    if eob == 0 {
        return coeff_costs.txb_skip_cost[(*txb_ctx).txb_skip_ctx as usize][1];
    }

    c_assert!(
        plane == 0,
        c"plane == 0",
        c"upstream/aom/av1/encoder/txb_rdopt.c",
        694,
        c"av1_cost_coeffs_txb_estimate"
    );
    let xd = &raw const (*x).e_mbd;
    let tx_class = tx_type_to_class[tx_type as usize];
    let eob_multi_size = txsize_log2_minus4[tx_size as usize] as usize;
    let eob_costs = &(*x).coeff_costs.eob_costs[eob_multi_size][plane_type as usize];
    let tx_type_cost = read_tx_type_cost(x, xd, plane, tx_size, tx_type, reduced_tx_set_used);
    let scan_slice = core::slice::from_raw_parts(scan_ptr, eob);
    let buf_len = if eob == 1 {
        (scan_slice[0] as usize) + 1
    } else {
        n_coeffs
    };
    let qcoeff_slice = core::slice::from_raw_parts((*p).qcoeff.offset(block_offset), buf_len);
    core_impl::warehouse_efficients_txb_laplacian_core(
        eob,
        tx_class,
        &*txb_ctx,
        tx_type_cost,
        eob_costs,
        coeff_costs,
        qcoeff_slice,
        scan_slice,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golomb_br_dist_and_eob_cost_helpers() {
        assert_eq!(core_impl::get_golomb_cost(15), 512);
        assert!(core_impl::get_golomb_cost(20) > core_impl::get_golomb_cost(15));
        assert_eq!(core_impl::get_coeff_dist(100, 90, 0, None, 0), 100);
        assert_eq!(core_impl::get_coeff_dist(100, 90, 1, None, 0), 400);
        let qm: [qm_val_t; 4] = [32, 32, 32, 32];
        assert_eq!(core_impl::get_coeff_dist(100, 90, 0, Some(&qm), 0), 100);

        let mut coeff_lps = [0i32; 26];
        for (i, slot) in coeff_lps.iter_mut().enumerate() {
            *slot = (i as i32 + 1) * 100;
        }
        assert_eq!(core_impl::get_br_cost(5, &coeff_lps), 300);
        // `get_br_cost_with_diff` reads the precomputed diff from slot `COEFF_BASE_RANGE + 1 + idx`.
        assert_eq!(core_impl::get_br_cost_with_diff(5, &coeff_lps), (300, 1600));

        let (qc_low, dqc_low) = core_impl::get_qc_dqc_low(3, 0, 20, 0);
        assert_eq!(qc_low, 2);
        assert_eq!(dqc_low, 40);
        let (qc_low_neg, dqc_low_neg) = core_impl::get_qc_dqc_low(3, 1, 20, 0);
        assert_eq!(qc_low_neg, -2);
        assert_eq!(dqc_low_neg, -40);
    }

    #[test]
    fn optimize_txb_core_and_warehouse_cost_on_4x4() {
        let scan: [i16; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
        let nz_offset = [0i8; 16];
        let dequant = [32i16, 32i16];
        let txb_ctx = TXB_CTX {
            txb_skip_ctx: 0,
            dc_sign_ctx: 0,
        };
        let mut eob_costs: LV_MAP_EOB_COST = unsafe { core::mem::zeroed() };
        for c in &mut eob_costs.eob_cost[0] {
            *c = 512;
        }
        let mut coeff_costs: LV_MAP_COEFF_COST = unsafe { core::mem::zeroed() };
        coeff_costs.txb_skip_cost[0] = [100, 50];
        for row in &mut coeff_costs.base_eob_cost {
            *row = [200, 400, 600];
        }
        for row in &mut coeff_costs.base_cost {
            row[..4].copy_from_slice(&[100, 300, 500, 700]);
        }
        for row in &mut coeff_costs.dc_sign_cost {
            *row = [256, 256];
        }

        // Tiny trailing coefficient (tcoeff=2, dqcoeff=32) is dropped by trellis RD-opt,
        // leaving only DC (eob=1) with exact rate = non_skip(100) + eob1(512) + base_eob(600) + dc_sign(256).
        let tcoeff: [tran_low_t; 16] = [100, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mut qcoeff: [tran_low_t; 16] = [3, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mut dqcoeff: [tran_low_t; 16] = [96, 32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        // Size `levels` to `stride * (width + TX_PAD_BOTTOM)` (omitting `TX_PAD_END`,
        // matching x86-64 SSE4.1/AVX2 `av1_txb_init_levels` output).
        let stride = 4 + TX_PAD_HOR as usize;
        let mut levels = vec![0u8; stride * (4 + TX_PAD_BOTTOM as usize)];
        levels[0] = 3;
        levels[1] = 1;

        let res = core_impl::optimize_txb_core(
            2,
            TX_CLASS_2D as TX_CLASS,
            2,
            4,
            1024,
            0,
            &txb_ctx,
            0,
            i32::MAX,
            0,
            &dequant,
            &scan[..2],
            &nz_offset,
            &eob_costs,
            &coeff_costs,
            &tcoeff,
            &mut qcoeff,
            &mut dqcoeff,
            &mut levels,
            None,
            None,
        );
        assert!(!res.early_exit);
        assert_eq!(res.eob, 1);
        assert_eq!(qcoeff[0], 3);
        assert_eq!(qcoeff[1], 0);
        assert_eq!(res.rate_cost, 100 + 512 + 600 + 256);

        let coeff_contexts = [0i8; 16];
        let cost = core_impl::warehouse_efficients_txb_core::<{ TX_CLASS_2D as u8 }>(
            res.eob,
            2,
            &txb_ctx,
            0,
            &eob_costs,
            &coeff_costs,
            &qcoeff,
            &scan[..res.eob],
            &levels,
            |pos| coeff_contexts[pos],
        );
        assert_eq!(cost, 100 + 512 + 600 + 256);
        assert_eq!(
            core_impl::warehouse_efficients_txb_eob1(
                TX_CLASS_2D as TX_CLASS,
                2,
                &txb_ctx,
                0,
                &eob_costs,
                &coeff_costs,
                qcoeff[0],
                0,
            ),
            cost
        );
    }
}
