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
use crate::av1::common::blockd::is_inter_block;
use crate::av1::common::quant_common::{av1_get_iqmatrix, av1_get_qmatrix};
use crate::av1::common::scan::get_scan;
use crate::av1::encoder::encodemb::av1_cost_skip_txb;
use crate::av1::encoder::encodetxb::core_impl::get_txb_entropy_context as get_txb_entropy_context_safe;
use crate::av1::encoder::types::*;
use crate::types::*;

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use crate::av1::common::blockd::{
        av1_get_ext_tx_set_type, av1_num_ext_tx_set, ext_tx_set_index, fimode_to_intradir,
        get_plane_type,
    };
    use crate::av1::common::common_data::{txsize_log2_minus4, txsize_sqr_map};
    use crate::av1::common::entropy::get_txsize_entropy_ctx;
    use crate::av1::common::idct::av1_get_tx_scale;
    use crate::av1::common::txb_common::{
        av1_eob_offset_bits, get_br_ctx_eob, get_lower_levels_ctx_eob, get_padded_idx, get_txb_bhl,
        get_txb_high, get_txb_wide, tx_type_to_class,
    };
    use crate::av1::encoder::encodetxb::{
        core_impl::{
            get_br_ctx_at, get_br_ctx_slice, get_lower_levels_ctx_at, get_lower_levels_ctx_slice,
        },
        eob_pos_token, nz_map_ctx_offset_slice,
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

    #[derive(Clone, Copy)]
    pub(crate) struct TxbLayout {
        pub(crate) txs_ctx: usize,
        pub(crate) eob_multi_size: usize,
        pub(crate) tx_class: TX_CLASS,
        pub(crate) bhl: i32,
        pub(crate) width: i32,
        pub(crate) height: i32,
        pub(crate) n_coeffs: usize,
        pub(crate) levels_offset: usize,
        pub(crate) levels_len: usize,
    }

    #[inline(always)]
    pub(crate) fn txb_layout(tx_size: TX_SIZE, tx_type: TX_TYPE) -> TxbLayout {
        let bhl = get_txb_bhl(tx_size);
        let width = get_txb_wide(tx_size);
        let height = get_txb_high(tx_size);
        let (w_usize, h_usize) = (width as usize, height as usize);
        let stride = h_usize + TX_PAD_HOR as usize;
        TxbLayout {
            txs_ctx: get_txsize_entropy_ctx(tx_size) as usize,
            eob_multi_size: txsize_log2_minus4[tx_size as usize] as usize,
            tx_class: tx_type_to_class[tx_type as usize],
            bhl,
            width,
            height,
            n_coeffs: w_usize * h_usize,
            levels_offset: (TX_PAD_TOP * (height + TX_PAD_HOR)) as usize,
            levels_len: stride * (w_usize + TX_PAD_BOTTOM as usize),
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tx_type_cost_for_mbmi(
        mode_costs: &ModeCosts,
        mbmi: &MB_MODE_INFO,
        is_inter: i32,
        lossless: bool,
        plane: i32,
        tx_size: TX_SIZE,
        tx_type: TX_TYPE,
        reduced_tx_set_used: i32,
    ) -> i32 {
        if plane > 0 {
            return 0;
        }
        let intra_dir = if mbmi.filter_intra_mode_info.use_filter_intra != 0 {
            fimode_to_intradir[mbmi.filter_intra_mode_info.filter_intra_mode as usize]
        } else {
            mbmi.mode
        };
        get_tx_type_cost(
            mode_costs,
            plane,
            is_inter,
            lossless,
            tx_size,
            tx_type,
            reduced_tx_set_used,
            intra_dir,
        )
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn optimize_txb_prep(
        eob: i32,
        layout: &TxbLayout,
        tuning: aom_tune_metric,
        use_chroma_trellis_rd_mult: i32,
        x_rdmult: i32,
        sharpness: i32,
        is_inter: i32,
        plane_type: PLANE_TYPE,
        bd: i32,
    ) -> i64 {
        c_assert!(
            eob > 0,
            c"eob > 0",
            c"upstream/aom/av1/encoder/txb_rdopt.c",
            425,
            c"av1_optimize_txb"
        );
        c_assert!(
            layout.height == (1 << layout.bhl),
            c"height == (1 << bhl)",
            c"upstream/aom/av1/encoder/txb_rdopt.c",
            435,
            c"av1_optimize_txb"
        );
        let rshift = if tuning == AOM_TUNE_IQ || tuning == AOM_TUNE_SSIMULACRA2 {
            7
        } else {
            5
        };
        let trellis_rd_mult = if use_chroma_trellis_rd_mult != 0 {
            &PLANE_RD_MULT_CHROMA
        } else {
            &PLANE_RD_MULT
        };
        (i64::from(x_rdmult)
            * i64::from(8 - sharpness)
            * i64::from(trellis_rd_mult[is_inter as usize][plane_type as usize] << (2 * (bd - 8)))
            + i64::from((1 << rshift) >> 1))
            >> rshift
    }

    #[inline(always)]
    pub(crate) fn active_coeff_buf_len(eob: usize, scan0: i16, n_coeffs: usize) -> usize {
        if eob == 1 {
            (scan0 as usize) + 1
        } else {
            n_coeffs
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dispatch_warehouse_efficients_txb(
        tx_class: TX_CLASS,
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
        match u32::from(tx_class) {
            TX_CLASS_2D => warehouse_efficients_txb_core::<{ TX_CLASS_2D as u8 }>(
                eob,
                bhl,
                txb_ctx,
                tx_type_cost,
                eob_costs,
                coeff_costs,
                qcoeff,
                scan,
                levels,
                coeff_ctx_at,
            ),
            TX_CLASS_VERT => warehouse_efficients_txb_core::<{ TX_CLASS_VERT as u8 }>(
                eob,
                bhl,
                txb_ctx,
                tx_type_cost,
                eob_costs,
                coeff_costs,
                qcoeff,
                scan,
                levels,
                coeff_ctx_at,
            ),
            TX_CLASS_HORIZ => warehouse_efficients_txb_core::<{ TX_CLASS_HORIZ as u8 }>(
                eob,
                bhl,
                txb_ctx,
                tx_type_cost,
                eob_costs,
                coeff_costs,
                qcoeff,
                scan,
                levels,
                coeff_ctx_at,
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

    #[inline(always)]
    pub(crate) fn assert_laplacian_luma_plane(plane: i32) {
        c_assert!(
            plane == 0,
            c"plane == 0",
            c"upstream/aom/av1/encoder/txb_rdopt.c",
            694,
            c"av1_cost_coeffs_txb_estimate"
        );
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(crate) fn optimize_txb_entry(
        costs: (&ModeCosts, &CoeffCosts, &[i32; 8], &MB_MODE_INFO, &TXB_CTX),
        cfg: (
            i32,
            i32,
            i32,
            aom_tune_metric,
            i32,
            i32,
            i32,
            TX_SIZE,
            TX_TYPE,
            i32,
            i32,
            i32,
        ),
        dequant: &[i16; 2],
        scan: &[i16],
        bufs: (
            &[tran_low_t],
            &mut [tran_low_t],
            &mut [tran_low_t],
            &mut [u8],
        ),
        qms: (Option<&[qm_val_t]>, Option<&[qm_val_t]>),
    ) -> OptimizeTxbResult {
        let (mode_costs, coeff_costs, lossless, mbmi, txb_ctx) = costs;
        let (
            rdmult_in,
            bd,
            is_inter,
            tuning,
            use_chroma_rd,
            reduced_tx,
            plane,
            tx_size,
            tx_type,
            sharpness,
            rate_limit,
            eob,
        ) = cfg;
        let (tcoeff, qcoeff, dqcoeff, levels) = bufs;
        let (iqm, qm) = qms;
        let layout = txb_layout(tx_size, tx_type);
        let plane_type = get_plane_type(plane);
        let rdmult = optimize_txb_prep(
            eob,
            &layout,
            tuning,
            use_chroma_rd,
            rdmult_in,
            sharpness,
            is_inter,
            plane_type,
            bd,
        );
        let tx_type_cost = tx_type_cost_for_mbmi(
            mode_costs,
            mbmi,
            is_inter,
            lossless[mbmi.segment_id() as usize] != 0,
            plane,
            tx_size,
            tx_type,
            reduced_tx,
        );
        let eob_u = eob as usize;
        let buf_len = active_coeff_buf_len(eob_u, scan[0], layout.n_coeffs);
        optimize_txb_core(
            eob_u,
            layout.tx_class,
            layout.bhl as usize,
            layout.width as usize,
            rdmult,
            av1_get_tx_scale(tx_size),
            txb_ctx,
            sharpness,
            rate_limit,
            tx_type_cost,
            dequant,
            &scan[..eob_u],
            nz_map_ctx_offset_slice(tx_size, layout.n_coeffs),
            &coeff_costs.eob_costs[layout.eob_multi_size][plane_type as usize],
            &coeff_costs.coeff_costs[layout.txs_ctx][plane_type as usize],
            &tcoeff[..buf_len],
            &mut qcoeff[..buf_len],
            &mut dqcoeff[..buf_len],
            levels,
            iqm.map(|s| &s[..buf_len]),
            qm.map(|s| &s[..buf_len]),
        )
    }

    #[inline]
    pub(crate) fn cost_coeffs_txb_small(
        refs: (&ModeCosts, &CoeffCosts, &[i32; 8], &MB_MODE_INFO, &TXB_CTX),
        cfg: (i32, i32, TX_SIZE, TX_TYPE, i32, usize, tran_low_t, usize),
    ) -> Result<i32, (TxbLayout, i32, usize)> {
        let (mc, cc, ll, mbmi, txb_ctx) = refs;
        let (is_inter, plane, tx_size, tx_type, red, eob, eob1_q, eob1_pos) = cfg;
        let l = txb_layout(tx_size, tx_type);
        let pt = get_plane_type(plane) as usize;
        let c = &cc.coeff_costs[l.txs_ctx][pt];
        if eob == 0 {
            return Ok(c.txb_skip_cost[txb_ctx.txb_skip_ctx as usize][1]);
        }
        let ttc = tx_type_cost_for_mbmi(
            mc,
            mbmi,
            is_inter,
            ll[mbmi.segment_id() as usize] != 0,
            plane,
            tx_size,
            tx_type,
            red,
        );
        if eob == 1 {
            return Ok(warehouse_efficients_txb_eob1(
                l.tx_class,
                l.bhl as usize,
                txb_ctx,
                ttc,
                &cc.eob_costs[l.eob_multi_size][pt],
                c,
                eob1_q,
                eob1_pos,
            ));
        }
        Err((l, ttc, pt))
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(crate) fn cost_coeffs_txb_multi(
        cc: &CoeffCosts,
        l: &TxbLayout,
        pt: usize,
        ttc: i32,
        eob: usize,
        txb_ctx: &TXB_CTX,
        qc: &[tran_low_t],
        scan: &[i16],
        levels: &[u8],
        ctx_at: impl Fn(usize) -> i8,
    ) -> i32 {
        dispatch_warehouse_efficients_txb(
            l.tx_class,
            eob,
            l.bhl as usize,
            txb_ctx,
            ttc,
            &cc.eob_costs[l.eob_multi_size][pt],
            &cc.coeff_costs[l.txs_ctx][pt],
            qc,
            scan,
            levels,
            ctx_at,
        )
    }

    #[inline]
    pub(crate) fn cost_coeffs_txb_laplacian_entry(
        refs: (&ModeCosts, &CoeffCosts, &[i32; 8], &MB_MODE_INFO, &TXB_CTX),
        cfg: (i32, i32, TX_SIZE, TX_TYPE, i32, bool, [i16; 2]),
        eob_slot: &mut u16,
        bufs: (&[i16], &[tran_low_t], &mut [tran_low_t], &mut [tran_low_t]),
    ) -> i32 {
        let (mode_costs, coeff_costs_all, lossless, mbmi, txb_ctx) = refs;
        let (is_inter, plane, tx_size, tx_type, reduced_tx, adjust_eob, dequant) = cfg;
        let (scan_all, coeff, qcoeff, dqcoeff) = bufs;
        let mut eob = usize::from(*eob_slot);
        let layout = txb_layout(tx_size, tx_type);
        if adjust_eob && eob > 0 {
            let scan_init = &scan_all[..eob];
            update_coeff_eob_fast(
                &mut eob,
                av1_get_tx_scale(tx_size),
                dequant,
                scan_init,
                coeff,
                qcoeff,
                dqcoeff,
            );
            *eob_slot = eob as u16;
        }
        let plane_type = get_plane_type(plane);
        let coeff_costs = &coeff_costs_all.coeff_costs[layout.txs_ctx][plane_type as usize];
        if eob == 0 {
            return coeff_costs.txb_skip_cost[txb_ctx.txb_skip_ctx as usize][1];
        }
        assert_laplacian_luma_plane(plane);
        let tx_type_cost = tx_type_cost_for_mbmi(
            mode_costs,
            mbmi,
            is_inter,
            lossless[mbmi.segment_id() as usize] != 0,
            plane,
            tx_size,
            tx_type,
            reduced_tx,
        );
        let scan_s = &scan_all[..eob];
        let buf_len = active_coeff_buf_len(eob, scan_s[0], layout.n_coeffs);
        warehouse_efficients_txb_laplacian_core(
            eob,
            layout.tx_class,
            txb_ctx,
            tx_type_cost,
            &coeff_costs_all.eob_costs[layout.eob_multi_size][plane_type as usize],
            coeff_costs,
            &qcoeff[..buf_len],
            scan_s,
        )
    }
}

// SAFETY: caller guarantees `cpi`, `x`, `txb_ctx`, and `rate_cost` point to valid
// encoder/block state with `eob > 0`, valid `coeff`/`qcoeff`/`dqcoeff` buffers for
// `block` on `plane`, and initialized `av1_txb_init_levels` RTCD dispatch.
pub unsafe extern "C-unwind" fn av1_optimize_txb(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    p: i32,
    blk: i32,
    txs: TX_SIZE,
    txt: TX_TYPE,
    tc: *const TXB_CTX,
    rc: *mut i32,
    sharp: i32,
) -> i32 {
    optimize_txb_below(cpi, x, p, blk, txs, txt, tc, rc, sharp, i32::MAX)
}

// SAFETY: caller guarantees `cpi`, `x`, `txb_ctx`, and `rate_cost` point to valid
// encoder/block state as required by `av1_optimize_b` and `av1_optimize_txb`.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn optimize_b_below(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    p: i32,
    blk: i32,
    txs: TX_SIZE,
    txt: TX_TYPE,
    tc: *const TXB_CTX,
    rc: *mut i32,
    limit: i32,
) -> i32 {
    let (xd, eob) = (
        &raw const (*x).e_mbd,
        i32::from(*(*x).plane[p as usize].eobs.offset(blk as isize)),
    );
    let seg = (*(*(*xd).mi)).segment_id() as usize;
    if eob == 0 || (&raw const (*cpi).optimize_seg_arr[seg]).read() == 0 || (*xd).lossless[seg] != 0
    {
        rc.write(av1_cost_skip_txb(&raw const (*x).coeff_costs, tc, p, txs));
        return eob;
    }
    optimize_txb_below(
        cpi,
        x,
        p,
        blk,
        txs,
        txt,
        tc,
        rc,
        (&raw const (*cpi).oxcf.algo_cfg.sharpness).read(),
        limit,
    )
}

/// `av1_optimize_txb` with a rate ceiling (`i32::MAX` for full search).
// SAFETY: caller guarantees `cpi`, `x`, `txb_ctx`, and `rate_cost` point to valid
// encoder/block state with `eob > 0`, non-aliasing `coeff`/`qcoeff`/`dqcoeff` buffers
// covering the active block coefficients, and initialized `av1_txb_init_levels` RTCD.
#[allow(clippy::too_many_arguments)]
unsafe fn optimize_txb_below(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    pl: i32,
    blk: i32,
    txs: TX_SIZE,
    txt: TX_TYPE,
    tcx: *const TXB_CTX,
    rc: *mut i32,
    sharp: i32,
    limit: i32,
) -> i32 {
    use core::slice::{from_raw_parts as rs, from_raw_parts_mut as rsm};
    let (cm, xd, p) = (
        &raw const (*cpi).common,
        &raw mut (*x).e_mbd,
        &raw mut (*x).plane[pl as usize],
    );
    let (mbmi, eob, off) = (
        *(*xd).mi,
        i32::from(*(*p).eobs.offset(blk as isize)),
        (blk << 4) as isize,
    );
    let (l, sp, qmp) = (
        core_impl::txb_layout(txs, txt),
        (*get_scan(txs, txt)).scan,
        &raw const (*cm).quant_params,
    );
    let (qc, dq, tc, deq) = (
        (*p).qcoeff.offset(off),
        (*p).dqcoeff.offset(off),
        (*p).coeff.offset(off),
        [*(*p).dequant_QTX, *(*p).dequant_QTX.add(1)],
    );
    let iqm = av1_get_iqmatrix(qmp, xd, pl, txs, txt);
    let qm = if (&raw const (*cpi).oxcf.tune_cfg.dist_metric).read() == AOM_DIST_METRIC_QM_PSNR {
        av1_get_qmatrix(qmp, xd, pl, txs, txt)
    } else {
        core::ptr::null()
    };
    let (mut lb, mut one) = (MaybeUninit::<[u8; 1312]>::uninit(), [0u8; 1]);
    let lv = if eob > 1 {
        let lp = lb.as_mut_ptr().cast::<u8>().add(l.levels_offset);
        av1_txb_init_levels.unwrap()(qc, l.width, l.height, lp);
        rsm(lp, l.levels_len)
    } else {
        &mut one[..]
    };
    let ss = rs(sp, eob as usize);
    let n = core_impl::active_coeff_buf_len(eob as usize, ss[0], l.n_coeffs);
    let costs = (
        &(*x).mode_costs,
        &(*x).coeff_costs,
        &(*xd).lossless,
        &*mbmi,
        &*tcx,
    );
    let (tn, uct, red) = (
        (&raw const (*cpi).oxcf.tune_cfg.tuning).read(),
        (&raw const (*cpi).sf.tx_sf.use_chroma_trellis_rd_mult).read(),
        i32::from((&raw const (*cm).features.reduced_tx_set_used).read()),
    );
    let cfg = (
        (*x).rdmult,
        (*xd).bd,
        is_inter_block(mbmi),
        tn,
        uct,
        red,
        pl,
        txs,
        txt,
        sharp,
        limit,
        eob,
    );
    let qms = (
        (!iqm.is_null()).then(|| rs(iqm, n)),
        (!qm.is_null()).then(|| rs(qm, n)),
    );
    let res = core_impl::optimize_txb_entry(
        costs,
        cfg,
        &deq,
        ss,
        (rs(tc, n), rsm(qc, n), rsm(dq, n), lv),
        qms,
    );
    if !res.early_exit {
        *(*p).eobs.offset(blk as isize) = res.eob as u16;
        *(*p).txb_entropy_ctx.offset(blk as isize) =
            get_txb_entropy_context_safe(rs(qc, n), ss, res.eob);
    }
    rc.write(res.rate_cost);
    res.eob as i32
}

// SAFETY: caller guarantees `x` and `txb_ctx` point to valid macroblock/context state,
// `plane` is in `0..3`, `block` is in range for `plane`, and RTCD pointers
// `av1_txb_init_levels` and `av1_get_nz_map_contexts` are initialized.
pub unsafe extern "C-unwind" fn av1_cost_coeffs_txb(
    x: *const MACROBLOCK,
    pl: i32,
    blk: i32,
    txs: TX_SIZE,
    txt: TX_TYPE,
    tcx: *const TXB_CTX,
    red: i32,
) -> i32 {
    use core::slice::from_raw_parts as rs;
    let (p, xd) = (&raw const (*x).plane[pl as usize], &raw const (*x).e_mbd);
    let (eob, m, qc, sp) = (
        usize::from(*(*p).eobs.offset(blk as isize)),
        *(*xd).mi,
        (*p).qcoeff.offset((blk << 4) as isize),
        (*get_scan(txs, txt)).scan,
    );
    let (q1, p1) = if eob == 1 {
        let i = *sp as usize;
        (*qc.add(i), i)
    } else {
        (0, 0)
    };
    let refs = (
        &(*x).mode_costs,
        &(*x).coeff_costs,
        &(*xd).lossless,
        &*m,
        &*tcx,
    );
    let (l, ttc, pt) = match core_impl::cost_coeffs_txb_small(
        refs,
        (is_inter_block(m), pl, txs, txt, red, eob, q1, p1),
    ) {
        Ok(c) => return c,
        Err(v) => v,
    };
    let mut lb = MaybeUninit::<[u8; 1312]>::uninit();
    let mut cb = MaybeUninit::<crate::platform::Aligned16<[i8; 4096]>>::uninit();
    let (lp, cp) = (
        lb.as_mut_ptr().cast::<u8>().add(l.levels_offset),
        cb.as_mut_ptr().cast::<i8>(),
    );
    av1_txb_init_levels.unwrap()(qc, l.width, l.height, lp);
    av1_get_nz_map_contexts.unwrap()(lp, sp, eob as i32, txs, l.tx_class, cp);
    core_impl::cost_coeffs_txb_multi(
        &(*x).coeff_costs,
        &l,
        pt,
        ttc,
        eob,
        &*tcx,
        rs(qc, l.n_coeffs),
        rs(sp, eob),
        rs(lp, l.levels_len),
        |i| *cp.add(i),
    )
}

// SAFETY: caller guarantees `x` and `txb_ctx` point to valid macroblock/context state,
// `plane == 0`, and when `adjust_eob != 0`, `(*x).plane[0]`'s `qcoeff`, `dqcoeff`,
// and `eobs` are exclusively writable for this thread.
pub unsafe extern "C-unwind" fn av1_cost_coeffs_txb_laplacian(
    x: *const MACROBLOCK,
    pl: i32,
    blk: i32,
    txs: TX_SIZE,
    txt: TX_TYPE,
    tcx: *const TXB_CTX,
    red: i32,
    adj: i32,
) -> i32 {
    use core::slice::{from_raw_parts as rs, from_raw_parts_mut as rsm};
    let (p, xd) = (&raw const (*x).plane[pl as usize], &raw const (*x).e_mbd);
    let (m, off, l, sp) = (
        *(*xd).mi,
        (blk << 4) as isize,
        core_impl::txb_layout(txs, txt),
        (*get_scan(txs, txt)).scan,
    );
    let eob_s = &mut *(*p).eobs.offset(blk as isize);
    let ein = usize::from(*eob_s);
    let n = if adj != 0 {
        l.n_coeffs
    } else if ein > 0 {
        core_impl::active_coeff_buf_len(ein, *sp, l.n_coeffs)
    } else {
        0
    };
    let deq = if adj != 0 && ein > 0 {
        [*(*p).dequant_QTX, *(*p).dequant_QTX.add(1)]
    } else {
        [0, 0]
    };
    let refs = (
        &(*x).mode_costs,
        &(*x).coeff_costs,
        &(*xd).lossless,
        &*m,
        &*tcx,
    );
    let bufs = (
        rs(sp, ein),
        rs((*p).coeff.offset(off), n),
        rsm((*p).qcoeff.offset(off), n),
        rsm((*p).dqcoeff.offset(off), n),
    );
    core_impl::cost_coeffs_txb_laplacian_entry(
        refs,
        (is_inter_block(m), pl, txs, txt, red, adj != 0, deq),
        eob_s,
        bufs,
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
