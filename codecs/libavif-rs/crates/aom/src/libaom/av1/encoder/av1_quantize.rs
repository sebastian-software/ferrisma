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

// Ported from upstream/aom/av1/encoder/av1_quantize.c.

use core::mem::MaybeUninit;

use crate::aom_dsp::aom_dsp_common::{clamp, clamp64};
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_highbd_quantize_b, aom_highbd_quantize_b_32x32, aom_highbd_quantize_b_32x32_adaptive,
    aom_highbd_quantize_b_64x64, aom_highbd_quantize_b_64x64_adaptive,
    aom_highbd_quantize_b_adaptive, aom_quantize_b, aom_quantize_b_32x32, aom_quantize_b_64x64,
};
use crate::aom_dsp::quantize::{
    aom_highbd_quantize_b_adaptive_helper_c, aom_highbd_quantize_b_helper_c,
    aom_quantize_b_32x32_adaptive_c, aom_quantize_b_64x64_adaptive_c, aom_quantize_b_adaptive_c,
    aom_quantize_b_adaptive_helper_c, aom_quantize_b_helper_c,
};
use crate::aom_ports::bitops::get_msb;
use crate::av1::common::av1_rtcd::{
    av1_highbd_quantize_fp, av1_quantize_fp, av1_quantize_fp_32x32, av1_quantize_fp_64x64,
};
use crate::av1::common::quant_common::{
    av1_ac_quant_QTX, av1_dc_quant_QTX, av1_get_qindex, av1_use_qmatrix,
};
use crate::av1::common::seg_common::segfeature_active;
use crate::av1::encoder::encoder::is_stat_consumption_stage;
use crate::av1::encoder::rd::{av1_compute_rd_mult, av1_set_error_per_bit, av1_set_sad_per_bit};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[inline]
fn scaled_round(v: i16, log_scale: i32) -> i32 {
    (i32::from(v) + ((1 << log_scale) >> 1)) >> log_scale
}

#[inline]
fn scaled_round_pair(round: [i16; 2], log_scale: i32) -> [i32; 2] {
    [
        scaled_round(round[0], log_scale),
        scaled_round(round[1], log_scale),
    ]
}

#[inline]
fn qmatrix_weight_or_unit(qm: Option<&[qm_val_t]>, rc: usize) -> i32 {
    qm.map_or(1 << AOM_QM_BITS, |m| i32::from(m[rc]))
}

#[inline]
fn dc_quant_qtx(q: i32, delta: i32, bit_depth: aom_bit_depth_t) -> i32 {
    // SAFETY: `av1_dc_quant_QTX` performs a bounds-clamped lookup in static tables
    // and takes no pointers.
    i32::from(unsafe { av1_dc_quant_QTX(q, delta, bit_depth) })
}

#[inline]
fn ac_quant_qtx(q: i32, delta: i32, bit_depth: aom_bit_depth_t) -> i32 {
    // SAFETY: `av1_ac_quant_QTX` performs a bounds-clamped lookup in static tables
    // and takes no pointers.
    i32::from(unsafe { av1_ac_quant_QTX(q, delta, bit_depth) })
}

/// Maps a qindex to a quantization matrix level from `first` to `last`.
///
/// `av1_set_quantizer` adds the chroma delta to the qindex, so it can pass 256
/// or 257. The level is then `last + 1`, as in C. For `last` = 15 the original
/// reads past its matrix tables and writes the level to the frame header as 0.
/// This port uses level 15 there (ADR 0059).
#[inline]
fn aom_get_qmlevel(qindex: i32, first: i32, last: i32) -> i32 {
    let level = first + qindex * (last + 1 - first) / QINDEX_RANGE;
    level.min(NUM_QM_LEVELS - 1)
}

#[inline]
fn aom_get_qmlevel_allintra(qindex: i32, first: i32, last: i32) -> i32 {
    let qm_level = if qindex <= 40 {
        10
    } else if qindex <= 100 {
        9
    } else if qindex <= 160 {
        8
    } else if qindex <= 200 {
        7
    } else if qindex <= 220 {
        6
    } else if qindex <= 240 {
        5
    } else {
        4
    };
    clamp(qm_level, first, last)
}

#[inline]
fn aom_get_qmlevel_luma_ssimulacra2(qindex: i32, first: i32, last: i32) -> i32 {
    let qm_level = if qindex <= 40 {
        10
    } else if qindex <= 60 {
        9
    } else if qindex <= 90 {
        8
    } else if qindex <= 120 {
        7
    } else if qindex <= 130 {
        6
    } else if qindex <= 140 {
        5
    } else if qindex <= 160 {
        4
    } else if qindex <= 200 {
        3
    } else {
        2
    };
    clamp(qm_level, first, last)
}

#[inline]
fn aom_get_qmlevel_444_chroma(qindex: i32, first: i32, last: i32) -> i32 {
    let chroma_qm_level = if qindex <= 12 {
        10
    } else if qindex <= 24 {
        9
    } else if qindex <= 32 {
        8
    } else if qindex <= 36 {
        7
    } else if qindex <= 44 {
        6
    } else if qindex <= 48 {
        5
    } else if qindex <= 56 {
        4
    } else if qindex <= 88 {
        3
    } else {
        2
    };
    clamp(chroma_qm_level, first, last)
}

pub(crate) fn quantize_skip(
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
) -> u16 {
    qcoeff.fill(MaybeUninit::new(0));
    dqcoeff.fill(MaybeUninit::new(0));
    0
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn quantize_fp_no_qmatrix_core(
    quant: [i16; 2],
    dequant: [i16; 2],
    round: [i16; 2],
    log_scale: i32,
    scan: &[i16],
    coeff: &[tran_low_t],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
) -> i32 {
    let n = scan.len();
    let coeff = &coeff[..n];
    let qcoeff = &mut qcoeff[..n];
    let dqcoeff = &mut dqcoeff[..n];
    qcoeff.fill(MaybeUninit::new(0));
    dqcoeff.fill(MaybeUninit::new(0));
    let rounding = scaled_round_pair(round, log_scale);
    let shift = 16 - log_scale;
    let thresh_shift = 1 + log_scale;
    let mut eob = 0i32;

    for (i, &rc_i16) in scan.iter().enumerate() {
        let rc = rc_i16 as usize;
        assert!(rc < n);
        let idx = usize::from(rc != 0);
        let deq = i32::from(dequant[idx]);
        let c = coeff[rc];
        let coeff_sign = if c < 0 { -1 } else { 0 };
        let mut abs_coeff = i64::from((c ^ coeff_sign).wrapping_sub(coeff_sign));
        let mut tmp32 = 0i32;
        if (abs_coeff << thresh_shift) >= i64::from(deq) {
            abs_coeff = clamp64(
                abs_coeff + i64::from(rounding[idx]),
                i64::from(i16::MIN),
                i64::from(i16::MAX),
            );
            tmp32 = ((abs_coeff * i64::from(quant[idx])) >> shift) as i32;
            if tmp32 != 0 {
                qcoeff[rc].write((tmp32 ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
                let abs_dqcoeff = tmp32.wrapping_mul(deq) >> log_scale;
                dqcoeff[rc]
                    .write((abs_dqcoeff ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
            }
        }
        if tmp32 != 0 {
            eob = i as i32 + 1;
        }
    }
    eob
}

/// Linear `0..n` scan-free variant of `quantize_fp_no_qmatrix_core` when `iscan`
/// is available: eliminates `scan[i]` gather/scatter, the upfront zero-fill,
/// per-element bounds checks, and the DC/AC branch inside the AC loop.
#[allow(clippy::too_many_arguments)]
fn quantize_fp_no_qmatrix_linear(
    quant: [i16; 2],
    dequant: [i16; 2],
    round: [i16; 2],
    log_scale: i32,
    iscan: &[i16],
    coeff: &[tran_low_t],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
) -> u16 {
    let n = coeff.len();
    if n == 0 {
        return 0;
    }
    let iscan = &iscan[..n];
    let qcoeff = &mut qcoeff[..n];
    let dqcoeff = &mut dqcoeff[..n];

    let rounding = scaled_round_pair(round, log_scale);
    let shift = 16 - log_scale;
    let thresh_shift = 1 + log_scale;
    let mut eob = 0i32;

    // DC coefficient (rc == 0)
    {
        let c = coeff[0];
        let coeff_sign = c >> 31;
        let abs_coeff = i64::from((c ^ coeff_sign).wrapping_sub(coeff_sign));
        let deq = i32::from(dequant[0]);
        if (abs_coeff << thresh_shift) >= i64::from(deq) {
            let clamped = clamp64(
                abs_coeff + i64::from(rounding[0]),
                i64::from(i16::MIN),
                i64::from(i16::MAX),
            );
            let tmp32 = ((clamped * i64::from(quant[0])) >> shift) as i32;
            if tmp32 != 0 {
                qcoeff[0].write((tmp32 ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
                let abs_dqcoeff = tmp32.wrapping_mul(deq) >> log_scale;
                dqcoeff[0].write((abs_dqcoeff ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
                eob = i32::from(iscan[0]) + 1;
            } else {
                qcoeff[0].write(0);
                dqcoeff[0].write(0);
            }
        } else {
            qcoeff[0].write(0);
            dqcoeff[0].write(0);
        }
    }

    // AC coefficients (rc == 1..n)
    let ac_round = i64::from(rounding[1]);
    let ac_quant = i64::from(quant[1]);
    let ac_deq = i32::from(dequant[1]);
    let ac_thresh = i64::from(ac_deq);
    for (((&c, &isc), qc), dqc) in coeff[1..]
        .iter()
        .zip(&iscan[1..])
        .zip(&mut qcoeff[1..])
        .zip(&mut dqcoeff[1..])
    {
        let coeff_sign = c >> 31;
        let abs_coeff = i64::from((c ^ coeff_sign).wrapping_sub(coeff_sign));
        if (abs_coeff << thresh_shift) >= ac_thresh {
            let clamped = clamp64(
                abs_coeff + ac_round,
                i64::from(i16::MIN),
                i64::from(i16::MAX),
            );
            let tmp32 = ((clamped * ac_quant) >> shift) as i32;
            if tmp32 != 0 {
                qc.write((tmp32 ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
                let abs_dqcoeff = tmp32.wrapping_mul(ac_deq) >> log_scale;
                dqc.write((abs_dqcoeff ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
                eob = eob.max(i32::from(isc) + 1);
            } else {
                qc.write(0);
                dqc.write(0);
            }
        } else {
            qc.write(0);
            dqc.write(0);
        }
    }
    eob as u16
}

#[allow(clippy::too_many_arguments)]
fn quantize_fp_core(
    coeff: &[tran_low_t],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    scan: &[i16],
    iscan: Option<&[i16]>,
    qm: Option<&[qm_val_t]>,
    iqm: Option<&[qm_val_t]>,
    log_scale: i32,
) -> u16 {
    if let (Some(qm_s), Some(iqm_s), Some(iscan_s)) = (qm, iqm, iscan) {
        if !coeff.is_empty() {
            return call_quantize_fp_qmatrix::<false>(
                coeff, qm_s, iqm_s, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
            );
        }
    }

    if qm.is_none() && iqm.is_none() {
        if let Some(iscan_s) = iscan {
            return quantize_fp_no_qmatrix_linear(
                quant, dequant, round, log_scale, iscan_s, coeff, qcoeff, dqcoeff,
            );
        }
        return quantize_fp_no_qmatrix_core(
            quant, dequant, round, log_scale, scan, coeff, qcoeff, dqcoeff,
        ) as u16;
    }

    let rounding = scaled_round_pair(round, log_scale);
    let qshift = 16 - log_scale + AOM_QM_BITS;
    let thresh_shift = AOM_QM_BITS - (1 + log_scale);
    qcoeff.fill(MaybeUninit::new(0));
    dqcoeff.fill(MaybeUninit::new(0));

    let mut eob = -1i32;
    for (i, &rc_i16) in scan.iter().enumerate() {
        let rc = rc_i16 as usize;
        let idx = usize::from(rc != 0);
        let c = coeff[rc];
        let wt = qmatrix_weight_or_unit(qm, rc);
        let iwt = qmatrix_weight_or_unit(iqm, rc);
        let deq = (i32::from(dequant[idx]) * iwt + (1 << (AOM_QM_BITS - 1))) >> AOM_QM_BITS;
        let coeff_sign = if c < 0 { -1 } else { 0 };
        let mut abs_coeff = i64::from((c ^ coeff_sign).wrapping_sub(coeff_sign));
        let mut tmp32 = 0i32;
        if abs_coeff * i64::from(wt) >= (i64::from(dequant[idx]) << thresh_shift) {
            abs_coeff = clamp64(
                abs_coeff + i64::from(rounding[idx]),
                i64::from(i16::MIN),
                i64::from(i16::MAX),
            );
            tmp32 = ((abs_coeff * i64::from(wt) * i64::from(quant[idx])) >> qshift) as i32;
            qcoeff[rc].write((tmp32 ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
            let abs_dqcoeff = tmp32.wrapping_mul(deq) >> log_scale;
            dqcoeff[rc].write((abs_dqcoeff ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
        }
        if tmp32 != 0 {
            eob = i as i32;
        }
    }
    (eob + 1) as u16
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn call_quantize_fp_qmatrix<const HIGHBD: bool>(
    coeff: &[tran_low_t],
    qm: &[qm_val_t],
    iqm: &[qm_val_t],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    #[cfg(target_arch = "x86_64")]
    if crate::fast_paths::avx2_enabled() {
        // SAFETY: `avx2_enabled()` verified AVX2 CPU support at runtime.
        return unsafe {
            if HIGHBD {
                crate::fast_paths::highbd_quantize_fp_qmatrix_avx2(
                    coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
                )
            } else {
                crate::fast_paths::quantize_fp_qmatrix_avx2(
                    coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
                )
            }
        };
    }
    #[cfg(target_arch = "aarch64")]
    if crate::fast_paths::neon_enabled() {
        // SAFETY: NEON is mandatory on `aarch64` and permitted by `neon_enabled()`.
        return unsafe {
            if HIGHBD {
                crate::fast_paths::highbd_quantize_fp_qmatrix_neon(
                    coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
                )
            } else {
                crate::fast_paths::quantize_fp_qmatrix_neon(
                    coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
                )
            }
        };
    }
    if HIGHBD {
        crate::fast_paths::highbd_quantize_fp_qmatrix(
            coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
        )
    } else {
        crate::fast_paths::quantize_fp_qmatrix(
            coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn highbd_quantize_fp_core(
    coeff: &[tran_low_t],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    scan: &[i16],
    iscan: Option<&[i16]>,
    qm: Option<&[qm_val_t]>,
    iqm: Option<&[qm_val_t]>,
    log_scale: i32,
) -> u16 {
    if let (Some(qm_s), Some(iqm_s), Some(iscan_s)) = (qm, iqm, iscan) {
        if !coeff.is_empty() {
            return call_quantize_fp_qmatrix::<true>(
                coeff, qm_s, iqm_s, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
            );
        }
    }

    let mut eob = -1i32;
    let shift = 16 - log_scale;
    let rounding = scaled_round_pair(round, log_scale);

    if qm.is_some() || iqm.is_some() {
        let qshift = shift + AOM_QM_BITS;
        let thresh_shift = AOM_QM_BITS - (1 + log_scale);
        for (i, &rc_i16) in scan.iter().enumerate() {
            let rc = rc_i16 as usize;
            let idx = usize::from(rc != 0);
            let c = coeff[rc];
            let wt = qmatrix_weight_or_unit(qm, rc);
            let iwt = qmatrix_weight_or_unit(iqm, rc);
            let deq = (i32::from(dequant[idx]) * iwt + (1 << (AOM_QM_BITS - 1))) >> AOM_QM_BITS;
            let coeff_sign = if c < 0 { -1 } else { 0 };
            let abs_coeff = i64::from((c ^ coeff_sign).wrapping_sub(coeff_sign));
            if abs_coeff * i64::from(wt) >= (i64::from(dequant[idx]) << thresh_shift) {
                let tmp = abs_coeff + i64::from(rounding[idx]);
                let abs_qcoeff = ((tmp * i64::from(quant[idx]) * i64::from(wt)) >> qshift) as i32;
                qcoeff[rc].write((abs_qcoeff ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
                let abs_dqcoeff = abs_qcoeff.wrapping_mul(deq) >> log_scale;
                dqcoeff[rc]
                    .write((abs_dqcoeff ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
                if abs_qcoeff != 0 {
                    eob = i as i32;
                }
            } else {
                qcoeff[rc].write(0);
                dqcoeff[rc].write(0);
            }
        }
    } else {
        let thresh_shift = 1 + log_scale;
        for (i, &rc_i16) in scan.iter().enumerate() {
            let rc = rc_i16 as usize;
            let idx = usize::from(rc != 0);
            let c = coeff[rc];
            let coeff_sign = if c < 0 { -1 } else { 0 };
            let abs_coeff = (c ^ coeff_sign).wrapping_sub(coeff_sign);
            let deq = i32::from(dequant[idx]);
            // Compute the threshold shift in i64 to avoid signed i32 overflow for
            // out-of-range coefficients (matching C for all valid AV1 coefficient ranges).
            if (i64::from(abs_coeff) << thresh_shift) >= i64::from(deq) {
                let tmp = i64::from(abs_coeff) + i64::from(rounding[idx]);
                let abs_qcoeff = ((tmp * i64::from(quant[idx])) >> shift) as i32;
                qcoeff[rc].write((abs_qcoeff ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
                let abs_dqcoeff = abs_qcoeff.wrapping_mul(deq) >> log_scale;
                if abs_qcoeff != 0 {
                    eob = i as i32;
                }
                dqcoeff[rc]
                    .write((abs_dqcoeff ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
            } else {
                qcoeff[rc].write(0);
                dqcoeff[rc].write(0);
            }
        }
    }
    (eob + 1) as u16
}

pub(crate) fn quantize_lp_core(
    coeff: &[i16],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    qcoeff: &mut [MaybeUninit<i16>],
    dqcoeff: &mut [MaybeUninit<i16>],
    scan: &[i16],
) -> u16 {
    qcoeff.fill(MaybeUninit::new(0));
    dqcoeff.fill(MaybeUninit::new(0));
    let mut eob = -1i32;

    for (i, &rc_i16) in scan.iter().enumerate() {
        let rc = rc_i16 as usize;
        let idx = usize::from(rc != 0);
        let c = i32::from(coeff[rc]);
        let coeff_sign = if c < 0 { -1 } else { 0 };
        let abs_coeff = (c ^ coeff_sign).wrapping_sub(coeff_sign);
        let mut tmp = clamp(
            abs_coeff + i32::from(round[idx]),
            i32::from(i16::MIN),
            i32::from(i16::MAX),
        );
        tmp = (tmp * i32::from(quant[idx])) >> 16;
        let qc = (tmp ^ coeff_sign).wrapping_sub(coeff_sign) as i16;
        qcoeff[rc].write(qc);
        dqcoeff[rc].write(i32::from(qc).wrapping_mul(i32::from(dequant[idx])) as i16);
        if tmp != 0 {
            eob = i as i32;
        }
    }
    (eob + 1) as u16
}

#[allow(clippy::too_many_arguments)]
fn quantize_dc_core<const HIGHBD: bool>(
    coeff: &[tran_low_t],
    skip_block: bool,
    round0: i16,
    quant0: i16,
    dequant0: i16,
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    qm0: Option<qm_val_t>,
    iqm0: Option<qm_val_t>,
    log_scale: i32,
) -> u16 {
    qcoeff.fill(MaybeUninit::new(0));
    dqcoeff.fill(MaybeUninit::new(0));
    if skip_block || coeff.is_empty() {
        return 0;
    }

    let c = coeff[0];
    let coeff_sign = if c < 0 { -1 } else { 0 };
    let abs_coeff = (c ^ coeff_sign).wrapping_sub(coeff_sign);
    let wt = qm0.map_or(1 << AOM_QM_BITS, i32::from);
    let iwt = iqm0.map_or(1 << AOM_QM_BITS, i32::from);
    let r = scaled_round(round0, log_scale);
    let tmp = if HIGHBD {
        i64::from(abs_coeff.wrapping_add(r))
    } else {
        i64::from(clamp(
            abs_coeff.wrapping_add(r),
            i32::from(i16::MIN),
            i32::from(i16::MAX),
        ))
    };
    let abs_qcoeff =
        ((tmp * i64::from(wt) * i64::from(quant0)) >> (16 - log_scale + AOM_QM_BITS)) as i32;
    qcoeff[0].write((abs_qcoeff ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
    let dequant = (i32::from(dequant0) * iwt + (1 << (AOM_QM_BITS - 1))) >> AOM_QM_BITS;
    let abs_dqcoeff = abs_qcoeff.wrapping_mul(dequant) >> log_scale;
    dqcoeff[0].write((abs_dqcoeff ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
    u16::from(abs_qcoeff != 0)
}

#[inline]
fn invert_quant(d: i32) -> (i16, i16) {
    let l = get_msb(d as u32);
    let m = 1 + (1_i32 << (16 + l)) / d;
    ((m - (1 << 16)) as i16, (1_i32 << (16 - l)) as i16)
}

fn get_qzbin_factor(q: i32, bit_depth: aom_bit_depth_t) -> i32 {
    let quant = dc_quant_qtx(q, 0, bit_depth);
    match bit_depth {
        8 => {
            if q == 0 {
                64
            } else if quant < 148 {
                84
            } else {
                80
            }
        }
        10 => {
            if q == 0 {
                64
            } else if quant < 592 {
                84
            } else {
                80
            }
        }
        12 => {
            if q == 0 {
                64
            } else if quant < 2368 {
                84
            } else {
                80
            }
        }
        _ => {
            c_assert!(
                false,
                c"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"",
                c"upstream/aom/av1/encoder/av1_quantize.c",
                599,
                c"get_qzbin_factor"
            );
            -1
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn fill_plane_quant_entry(
    quant_qtx: i32,
    qzbin_factor: i32,
    qrounding_factor: i32,
    qrounding_factor_fp: i32,
    quant: &mut i16,
    quant_shift: &mut i16,
    quant_fp: &mut i16,
    round_fp: &mut i16,
    zbin: &mut i16,
    round: &mut i16,
    dequant: &mut i16,
) {
    let (q, shift) = invert_quant(quant_qtx);
    *quant = q;
    *quant_shift = shift;
    *quant_fp = ((1 << 16) / quant_qtx) as i16;
    *round_fp = ((qrounding_factor_fp * quant_qtx) >> 7) as i16;
    *zbin = ((qzbin_factor * quant_qtx + ((1 << 7) >> 1)) >> 7) as i16;
    *round = ((qrounding_factor * quant_qtx) >> 7) as i16;
    *dequant = quant_qtx as i16;
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_quantizer(
    bit_depth: aom_bit_depth_t,
    y_dc_delta_q: i32,
    u_dc_delta_q: i32,
    u_ac_delta_q: i32,
    v_dc_delta_q: i32,
    v_ac_delta_q: i32,
    quants: &mut QUANTS,
    deq: &mut Dequants,
    sharpness: i32,
) {
    let sharpness_adjustment = 16 * (7 - sharpness) / 7;
    for q in 0..QINDEX_RANGE as usize {
        let q_i32 = q as i32;
        let qzbin_factor = get_qzbin_factor(q_i32, bit_depth);
        let mut qrounding_factor = if q_i32 == 0 { 64 } else { 48 };
        for i in 0..2 {
            let mut qrounding_factor_fp = 64;
            if sharpness != 0 && q_i32 != 0 {
                qrounding_factor = 64 - sharpness_adjustment;
                qrounding_factor_fp = 64 - sharpness_adjustment;
            }

            let y_qtx = if i == 0 {
                dc_quant_qtx(q_i32, y_dc_delta_q, bit_depth)
            } else {
                ac_quant_qtx(q_i32, 0, bit_depth)
            };
            fill_plane_quant_entry(
                y_qtx,
                qzbin_factor,
                qrounding_factor,
                qrounding_factor_fp,
                &mut quants.y_quant[q][i],
                &mut quants.y_quant_shift[q][i],
                &mut quants.y_quant_fp[q][i],
                &mut quants.y_round_fp[q][i],
                &mut quants.y_zbin[q][i],
                &mut quants.y_round[q][i],
                &mut deq.y_dequant_QTX[q][i],
            );

            let u_qtx = if i == 0 {
                dc_quant_qtx(q_i32, u_dc_delta_q, bit_depth)
            } else {
                ac_quant_qtx(q_i32, u_ac_delta_q, bit_depth)
            };
            fill_plane_quant_entry(
                u_qtx,
                qzbin_factor,
                qrounding_factor,
                qrounding_factor_fp,
                &mut quants.u_quant[q][i],
                &mut quants.u_quant_shift[q][i],
                &mut quants.u_quant_fp[q][i],
                &mut quants.u_round_fp[q][i],
                &mut quants.u_zbin[q][i],
                &mut quants.u_round[q][i],
                &mut deq.u_dequant_QTX[q][i],
            );

            let v_qtx = if i == 0 {
                dc_quant_qtx(q_i32, v_dc_delta_q, bit_depth)
            } else {
                ac_quant_qtx(q_i32, v_ac_delta_q, bit_depth)
            };
            fill_plane_quant_entry(
                v_qtx,
                qzbin_factor,
                qrounding_factor,
                qrounding_factor_fp,
                &mut quants.v_quant[q][i],
                &mut quants.v_quant_shift[q][i],
                &mut quants.v_quant_fp[q][i],
                &mut quants.v_round_fp[q][i],
                &mut quants.v_zbin[q][i],
                &mut quants.v_round[q][i],
                &mut deq.v_dequant_QTX[q][i],
            );
        }

        #[inline]
        fn replicate_ac(arr: &mut [i16; 8]) {
            let v = arr[1];
            arr[2..8].fill(v);
        }

        replicate_ac(&mut quants.y_quant[q]);
        replicate_ac(&mut quants.y_quant_fp[q]);
        replicate_ac(&mut quants.y_round_fp[q]);
        replicate_ac(&mut quants.y_quant_shift[q]);
        replicate_ac(&mut quants.y_zbin[q]);
        replicate_ac(&mut quants.y_round[q]);
        replicate_ac(&mut deq.y_dequant_QTX[q]);

        replicate_ac(&mut quants.u_quant[q]);
        replicate_ac(&mut quants.u_quant_fp[q]);
        replicate_ac(&mut quants.u_round_fp[q]);
        replicate_ac(&mut quants.u_quant_shift[q]);
        replicate_ac(&mut quants.u_zbin[q]);
        replicate_ac(&mut quants.u_round[q]);
        replicate_ac(&mut deq.u_dequant_QTX[q]);

        replicate_ac(&mut quants.v_quant[q]);
        replicate_ac(&mut quants.v_quant_fp[q]);
        replicate_ac(&mut quants.v_round_fp[q]);
        replicate_ac(&mut quants.v_quant_shift[q]);
        replicate_ac(&mut quants.v_zbin[q]);
        replicate_ac(&mut quants.v_round[q]);
        replicate_ac(&mut deq.v_dequant_QTX[q]);
    }
}

#[inline]
fn deltaq_params_have_changed(prev: &DeltaQuantParams, quant_params: &CommonQuantParams) -> bool {
    prev.y_dc_delta_q != quant_params.y_dc_delta_q
        || prev.u_dc_delta_q != quant_params.u_dc_delta_q
        || prev.v_dc_delta_q != quant_params.v_dc_delta_q
        || prev.u_ac_delta_q != quant_params.u_ac_delta_q
        || prev.v_ac_delta_q != quant_params.v_ac_delta_q
        || prev.sharpness != quant_params.sharpness
}

pub(crate) fn init_quantizer(
    enc_quant_dequant_params: &mut EncQuantDequantParams,
    quant_params: &mut CommonQuantParams,
    bit_depth: aom_bit_depth_t,
    sharpness: i32,
) {
    quant_params.sharpness = sharpness;
    if !deltaq_params_have_changed(&enc_quant_dequant_params.prev_deltaq_params, quant_params) {
        return;
    }
    build_quantizer(
        bit_depth,
        quant_params.y_dc_delta_q,
        quant_params.u_dc_delta_q,
        quant_params.u_ac_delta_q,
        quant_params.v_dc_delta_q,
        quant_params.v_ac_delta_q,
        &mut enc_quant_dequant_params.quants,
        &mut enc_quant_dequant_params.dequants,
        sharpness,
    );
    let prev = &mut enc_quant_dequant_params.prev_deltaq_params;
    prev.y_dc_delta_q = quant_params.y_dc_delta_q;
    prev.u_dc_delta_q = quant_params.u_dc_delta_q;
    prev.v_dc_delta_q = quant_params.v_dc_delta_q;
    prev.u_ac_delta_q = quant_params.u_ac_delta_q;
    prev.v_ac_delta_q = quant_params.v_ac_delta_q;
    prev.sharpness = sharpness;
}

fn set_q_index(enc_quant_dequant_params: &EncQuantDequantParams, qindex: i32, x: &mut MACROBLOCK) {
    let quants = &enc_quant_dequant_params.quants;
    let dequants = &enc_quant_dequant_params.dequants;
    let q = qindex as usize;
    x.qindex = qindex;
    x.seg_skip_block = 0;

    x.plane[0].quant_QTX = quants.y_quant[q].as_ptr();
    x.plane[0].quant_fp_QTX = quants.y_quant_fp[q].as_ptr();
    x.plane[0].round_fp_QTX = quants.y_round_fp[q].as_ptr();
    x.plane[0].quant_shift_QTX = quants.y_quant_shift[q].as_ptr();
    x.plane[0].zbin_QTX = quants.y_zbin[q].as_ptr();
    x.plane[0].round_QTX = quants.y_round[q].as_ptr();
    x.plane[0].dequant_QTX = dequants.y_dequant_QTX[q].as_ptr();

    x.plane[1].quant_QTX = quants.u_quant[q].as_ptr();
    x.plane[1].quant_fp_QTX = quants.u_quant_fp[q].as_ptr();
    x.plane[1].round_fp_QTX = quants.u_round_fp[q].as_ptr();
    x.plane[1].quant_shift_QTX = quants.u_quant_shift[q].as_ptr();
    x.plane[1].zbin_QTX = quants.u_zbin[q].as_ptr();
    x.plane[1].round_QTX = quants.u_round[q].as_ptr();
    x.plane[1].dequant_QTX = dequants.u_dequant_QTX[q].as_ptr();

    x.plane[2].quant_QTX = quants.v_quant[q].as_ptr();
    x.plane[2].quant_fp_QTX = quants.v_quant_fp[q].as_ptr();
    x.plane[2].round_fp_QTX = quants.v_round_fp[q].as_ptr();
    x.plane[2].quant_shift_QTX = quants.v_quant_shift[q].as_ptr();
    x.plane[2].zbin_QTX = quants.v_zbin[q].as_ptr();
    x.plane[2].round_QTX = quants.v_round[q].as_ptr();
    x.plane[2].dequant_QTX = dequants.v_dequant_QTX[q].as_ptr();
}

fn set_qmatrix_planes(
    quant_params: &CommonQuantParams,
    segment_id: usize,
    use_qmatrix: bool,
    xd: &mut MACROBLOCKD,
) {
    let qmlevel_ls = if use_qmatrix {
        [
            quant_params.qmatrix_level_y as usize,
            quant_params.qmatrix_level_u as usize,
            quant_params.qmatrix_level_v as usize,
        ]
    } else {
        [(NUM_QM_LEVELS - 1) as usize; 3]
    };

    for (plane, &qmlevel) in qmlevel_ls.iter().enumerate() {
        for tx_size in 0..TX_SIZES_ALL as usize {
            xd.plane[plane].seg_qmatrix[segment_id][tx_size] =
                quant_params.gqmatrix[qmlevel][plane][tx_size].cast_mut();
            xd.plane[plane].seg_iqmatrix[segment_id][tx_size] =
                quant_params.giqmatrix[qmlevel][plane][tx_size].cast_mut();
        }
    }
}

fn adjust_hdr_cb_deltaq(base_qindex: i32) -> i32 {
    let base_qp = f64::from(base_qindex) / QP_SCALE_FACTOR;
    let chroma_qp = CHROMA_QP_SCALE * base_qp + CHROMA_QP_OFFSET;
    let dcb_qp = CHROMA_CB_QP_SCALE * chroma_qp * QP_SCALE_FACTOR;
    let mut dqp_cb = (dcb_qp + if dcb_qp < 0.0 { -0.5 } else { 0.5 }) as i32;
    dqp_cb = dqp_cb.min(0);
    f64::from(dqp_cb).clamp(-12.0 * 2.0, 12.0 * 2.0) as i32
}

fn adjust_hdr_cr_deltaq(base_qindex: i32) -> i32 {
    let base_qp = f64::from(base_qindex) / QP_SCALE_FACTOR;
    let chroma_qp = CHROMA_QP_SCALE * base_qp + CHROMA_QP_OFFSET;
    let dcr_qp = CHROMA_CR_QP_SCALE * chroma_qp * QP_SCALE_FACTOR;
    let mut dqp_cr = (dcr_qp + if dcr_qp < 0.0 { -0.5 } else { 0.5 }) as i32;
    dqp_cr = dqp_cr.min(0);
    f64::from(dqp_cr).clamp(-12.0 * 2.0, 12.0 * 2.0) as i32
}

#[allow(clippy::too_many_arguments)]
fn set_quantizer_core(
    quant_params: &mut CommonQuantParams,
    delta_q_present_flag: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    separate_uv_delta_q: &mut u8,
    min_qmlevel: i32,
    max_qmlevel: i32,
    q: i32,
    enable_chroma_deltaq: i32,
    enable_hdr_deltaq: i32,
    is_allintra: bool,
    tuning: aom_tune_metric,
) {
    quant_params.base_qindex = delta_q_present_flag.max(q);
    quant_params.y_dc_delta_q = 0;

    if enable_chroma_deltaq != 0 && q != 0 {
        if tuning == AOM_TUNE_IQ || tuning == AOM_TUNE_SSIMULACRA2 {
            let mut chroma_dc_delta_q = 0;
            let mut chroma_ac_delta_q = 0;
            if subsampling_x == 1 && subsampling_y == 1 {
                let offset = if tuning == AOM_TUNE_SSIMULACRA2 {
                    20
                } else {
                    16
                };
                chroma_dc_delta_q = -clamp(quant_params.base_qindex / 2 - 14, 0, offset);
                chroma_ac_delta_q = chroma_dc_delta_q;
            } else if subsampling_x == 1 && subsampling_y == 0 {
                chroma_dc_delta_q = 0;
                chroma_ac_delta_q = clamp(quant_params.base_qindex / 2, 0, 6);
            } else if subsampling_x == 0 && subsampling_y == 0 {
                chroma_dc_delta_q = 0;
                chroma_ac_delta_q = clamp(quant_params.base_qindex / 2, 0, 24);
            }
            quant_params.u_dc_delta_q = chroma_dc_delta_q;
            quant_params.u_ac_delta_q = chroma_ac_delta_q;
            quant_params.v_dc_delta_q = chroma_dc_delta_q;
            quant_params.v_ac_delta_q = chroma_ac_delta_q;
        } else {
            quant_params.u_dc_delta_q = 2;
            quant_params.u_ac_delta_q = 2;
            quant_params.v_dc_delta_q = 2;
            quant_params.v_ac_delta_q = 2;
        }
    } else {
        quant_params.u_dc_delta_q = 0;
        quant_params.u_ac_delta_q = 0;
        quant_params.v_dc_delta_q = 0;
        quant_params.v_ac_delta_q = 0;
    }

    if enable_hdr_deltaq != 0 && q != 0 {
        let dqp_cb = adjust_hdr_cb_deltaq(quant_params.base_qindex);
        let dqp_cr = adjust_hdr_cr_deltaq(quant_params.base_qindex);
        quant_params.u_ac_delta_q = dqp_cb;
        quant_params.u_dc_delta_q = dqp_cb;
        quant_params.v_ac_delta_q = dqp_cr;
        quant_params.v_dc_delta_q = dqp_cr;
        if dqp_cb != dqp_cr {
            *separate_uv_delta_q = 1;
        }
    }

    let (get_luma_qmlevel, get_chroma_qmlevel): (
        fn(i32, i32, i32) -> i32,
        fn(i32, i32, i32) -> i32,
    ) = if tuning == AOM_TUNE_IQ || tuning == AOM_TUNE_SSIMULACRA2 {
        let luma_fn = if tuning == AOM_TUNE_SSIMULACRA2 {
            aom_get_qmlevel_luma_ssimulacra2
        } else {
            aom_get_qmlevel_allintra
        };
        let chroma_fn = if subsampling_x == 0 && subsampling_y == 0 {
            aom_get_qmlevel_444_chroma
        } else {
            aom_get_qmlevel_allintra
        };
        (luma_fn, chroma_fn)
    } else if is_allintra {
        (aom_get_qmlevel_allintra, aom_get_qmlevel_allintra)
    } else {
        (aom_get_qmlevel, aom_get_qmlevel)
    };

    quant_params.qmatrix_level_y =
        get_luma_qmlevel(quant_params.base_qindex, min_qmlevel, max_qmlevel);
    quant_params.qmatrix_level_u = get_chroma_qmlevel(
        quant_params.base_qindex + quant_params.u_ac_delta_q,
        min_qmlevel,
        max_qmlevel,
    );
    if *separate_uv_delta_q != 0 {
        quant_params.qmatrix_level_v = get_chroma_qmlevel(
            quant_params.base_qindex + quant_params.v_ac_delta_q,
            min_qmlevel,
            max_qmlevel,
        );
    } else {
        quant_params.qmatrix_level_v = quant_params.qmatrix_level_u;
    }
}

static QUANTIZER_TO_QINDEX: [i32; 64] = [
    0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60, 64, 68, 72, 76, 80, 84, 88, 92,
    96, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140, 144, 148, 152, 156, 160, 164, 168,
    172, 176, 180, 184, 188, 192, 196, 200, 204, 208, 212, 216, 220, 224, 228, 232, 236, 240, 244,
    249, 255,
];

pub extern "C-unwind" fn av1_quantizer_to_qindex(quantizer: i32) -> i32 {
    QUANTIZER_TO_QINDEX[quantizer as usize]
}

pub extern "C-unwind" fn av1_qindex_to_quantizer(qindex: i32) -> i32 {
    for (quantizer, &q) in QUANTIZER_TO_QINDEX.iter().enumerate() {
        if q >= qindex {
            return quantizer as i32;
        }
    }
    63
}

// SAFETY: caller guarantees `eob_ptr` is valid for writes and, when
// `n_coeffs > 0`, `qcoeff_ptr` and `dqcoeff_ptr` point to `n_coeffs`
// non-aliasing writable (possibly uninitialized) `tran_low_t` entries.
pub unsafe extern "C-unwind" fn av1_quantize_skip(
    n_coeffs: isize,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    eob_ptr: *mut u16,
) {
    if n_coeffs > 0 {
        let n = n_coeffs as usize;
        let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
        let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
        eob_ptr.write(quantize_skip(qcoeff, dqcoeff));
    } else {
        eob_ptr.write(0);
    }
}

// SAFETY: caller guarantees `quant_ptr`, `dequant_ptr`, and `round_ptr` each
// point to at least 2 readable `i16` entries; when `coeff_count > 0`, `scan`
// and `coeff_ptr` point to `coeff_count` readable entries, `qcoeff_ptr` and
// `dqcoeff_ptr` point to `coeff_count` non-aliasing writable (possibly
// uninitialized) `tran_low_t` entries, and `scan` values are in
// `0..coeff_count`.
pub unsafe extern "C-unwind" fn av1_quantize_fp_no_qmatrix(
    quant_ptr: *const i16,
    dequant_ptr: *const i16,
    round_ptr: *const i16,
    log_scale: i32,
    scan: *const i16,
    coeff_count: i32,
    coeff_ptr: *const tran_low_t,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
) -> i32 {
    if coeff_count <= 0 {
        return 0;
    }
    let n = coeff_count as usize;
    let quant = [*quant_ptr, *quant_ptr.offset(1)];
    let dequant = [*dequant_ptr, *dequant_ptr.offset(1)];
    let round = [*round_ptr, *round_ptr.offset(1)];
    let scan_s = core::slice::from_raw_parts(scan, n);
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
    quantize_fp_no_qmatrix_core(
        quant, dequant, round, log_scale, scan_s, coeff, qcoeff, dqcoeff,
    )
}

// SAFETY: caller guarantees `round_ptr`, `quant_ptr`, and `dequant_ptr` each
// point to at least 2 readable `i16` entries; `eob_ptr` is valid for writes;
// and when `n_coeffs > 0`, `coeff_ptr` and `scan` (and non-null `iscan`,
// `qm_ptr`, `iqm_ptr`) point to `n_coeffs` readable entries, `qcoeff_ptr` and
// `dqcoeff_ptr` point to `n_coeffs` non-aliasing writable (possibly
// uninitialized) `tran_low_t` entries, and `scan` values are in `0..n_coeffs`.
#[allow(clippy::too_many_arguments)]
unsafe fn quantize_fp_helper_raw<const HIGHBD: bool>(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
    qm_ptr: *const qm_val_t,
    iqm_ptr: *const qm_val_t,
    log_scale: i32,
) {
    if n_coeffs <= 0 {
        eob_ptr.write(0);
        return;
    }
    let n = n_coeffs as usize;
    let round = [*round_ptr, *round_ptr.offset(1)];
    let quant = [*quant_ptr, *quant_ptr.offset(1)];
    let dequant = [*dequant_ptr, *dequant_ptr.offset(1)];
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
    let scan_s = core::slice::from_raw_parts(scan, n);
    let iscan_s = (!iscan.is_null()).then(|| core::slice::from_raw_parts(iscan, n));
    let qm = (!qm_ptr.is_null()).then(|| core::slice::from_raw_parts(qm_ptr, n));
    let iqm = (!iqm_ptr.is_null()).then(|| core::slice::from_raw_parts(iqm_ptr, n));
    let eob = if HIGHBD {
        highbd_quantize_fp_core(
            coeff, round, quant, dequant, qcoeff, dqcoeff, scan_s, iscan_s, qm, iqm, log_scale,
        )
    } else {
        quantize_fp_core(
            coeff, round, quant, dequant, qcoeff, dqcoeff, scan_s, iscan_s, qm, iqm, log_scale,
        )
    };
    eob_ptr.write(eob);
}

// SAFETY: caller upholds `quantize_fp_helper_raw`'s buffer contract.
pub unsafe extern "C-unwind" fn av1_quantize_fp_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    _zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    _quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    quantize_fp_helper_raw::<false>(
        coeff_ptr,
        n_coeffs,
        round_ptr,
        quant_ptr,
        qcoeff_ptr,
        dqcoeff_ptr,
        dequant_ptr,
        eob_ptr,
        scan,
        iscan,
        core::ptr::null(),
        core::ptr::null(),
        0,
    );
}

// SAFETY: caller guarantees `round_ptr`, `quant_ptr`, and `dequant_ptr` each
// point to at least 2 readable `i16` entries; `eob_ptr` is valid for writes;
// and when `n_coeffs > 0`, `coeff_ptr` and `scan` point to `n_coeffs` readable
// `i16` entries, `qcoeff_ptr` and `dqcoeff_ptr` point to `n_coeffs`
// non-aliasing writable (possibly uninitialized) `i16` entries, and `scan`
// values are in `0..n_coeffs`.
pub unsafe extern "C-unwind" fn av1_quantize_lp_c(
    coeff_ptr: *const i16,
    n_coeffs: isize,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    qcoeff_ptr: *mut i16,
    dqcoeff_ptr: *mut i16,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    _iscan: *const i16,
) {
    if n_coeffs <= 0 {
        eob_ptr.write(0);
        return;
    }
    let n = n_coeffs as usize;
    let round = [*round_ptr, *round_ptr.offset(1)];
    let quant = [*quant_ptr, *quant_ptr.offset(1)];
    let dequant = [*dequant_ptr, *dequant_ptr.offset(1)];
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
    let scan_s = core::slice::from_raw_parts(scan, n);
    eob_ptr.write(quantize_lp_core(
        coeff, round, quant, dequant, qcoeff, dqcoeff, scan_s,
    ));
}

// SAFETY: caller upholds `quantize_fp_helper_raw`'s buffer contract.
pub unsafe extern "C-unwind" fn av1_quantize_fp_32x32_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    _zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    _quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    quantize_fp_helper_raw::<false>(
        coeff_ptr,
        n_coeffs,
        round_ptr,
        quant_ptr,
        qcoeff_ptr,
        dqcoeff_ptr,
        dequant_ptr,
        eob_ptr,
        scan,
        iscan,
        core::ptr::null(),
        core::ptr::null(),
        1,
    );
}

// SAFETY: caller upholds `quantize_fp_helper_raw`'s buffer contract.
pub unsafe extern "C-unwind" fn av1_quantize_fp_64x64_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    _zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    _quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    quantize_fp_helper_raw::<false>(
        coeff_ptr,
        n_coeffs,
        round_ptr,
        quant_ptr,
        qcoeff_ptr,
        dqcoeff_ptr,
        dequant_ptr,
        eob_ptr,
        scan,
        iscan,
        core::ptr::null(),
        core::ptr::null(),
        2,
    );
}

// SAFETY: caller guarantees `p`, `sc`, and `qparam` point to valid structs
// whose embedded quant/scan/matrix pointers satisfy the active quantizer's
// buffer and alignment contracts (`coeff_ptr`/`qcoeff_ptr`/`dqcoeff_ptr`
// 32-byte aligned for AVX2 / 16-byte for SSE2, and `zbin_ptr`/`round_ptr`/
// `quant_ptr`/`quant_shift_ptr`/`dequant_ptr`/`iscan` 16-byte aligned when
// dispatched through x86 SIMD kernels), `coeff_ptr`/`qcoeff_ptr`/`dqcoeff_ptr`/
// `eob_ptr` are valid for `n_coeffs`, and RTCD quantizer pointers are
// initialized.
pub unsafe extern "C-unwind" fn av1_quantize_fp_facade(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    p: *const MACROBLOCK_PLANE,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    eob_ptr: *mut u16,
    sc: *const SCAN_ORDER,
    qparam: *const QUANT_PARAM,
) {
    let qm_ptr = (*qparam).qmatrix;
    let iqm_ptr = (*qparam).iqmatrix;
    if !qm_ptr.is_null() && !iqm_ptr.is_null() {
        quantize_fp_helper_raw::<false>(
            coeff_ptr,
            n_coeffs,
            (*p).round_fp_QTX,
            (*p).quant_fp_QTX,
            qcoeff_ptr,
            dqcoeff_ptr,
            (*p).dequant_QTX,
            eob_ptr,
            (*sc).scan,
            (*sc).iscan,
            qm_ptr,
            iqm_ptr,
            (*qparam).log_scale,
        );
    } else {
        match (*qparam).log_scale {
            0 => {
                av1_quantize_fp.expect("non-null function pointer")(
                    coeff_ptr,
                    n_coeffs,
                    (*p).zbin_QTX,
                    (*p).round_fp_QTX,
                    (*p).quant_fp_QTX,
                    (*p).quant_shift_QTX,
                    qcoeff_ptr,
                    dqcoeff_ptr,
                    (*p).dequant_QTX,
                    eob_ptr,
                    (*sc).scan,
                    (*sc).iscan,
                );
            }
            1 => {
                av1_quantize_fp_32x32.expect("non-null function pointer")(
                    coeff_ptr,
                    n_coeffs,
                    (*p).zbin_QTX,
                    (*p).round_fp_QTX,
                    (*p).quant_fp_QTX,
                    (*p).quant_shift_QTX,
                    qcoeff_ptr,
                    dqcoeff_ptr,
                    (*p).dequant_QTX,
                    eob_ptr,
                    (*sc).scan,
                    (*sc).iscan,
                );
            }
            2 => {
                av1_quantize_fp_64x64.expect("non-null function pointer")(
                    coeff_ptr,
                    n_coeffs,
                    (*p).zbin_QTX,
                    (*p).round_fp_QTX,
                    (*p).quant_fp_QTX,
                    (*p).quant_shift_QTX,
                    qcoeff_ptr,
                    dqcoeff_ptr,
                    (*p).dequant_QTX,
                    eob_ptr,
                    (*sc).scan,
                    (*sc).iscan,
                );
            }
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/av1_quantize.c",
                    299,
                    c"av1_quantize_fp_facade"
                );
            }
        }
    }
}

// SAFETY: caller upholds `av1_quantize_fp_facade`'s struct, buffer, and RTCD
// contract.
pub unsafe extern "C-unwind" fn av1_quantize_b_facade(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    p: *const MACROBLOCK_PLANE,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    eob_ptr: *mut u16,
    sc: *const SCAN_ORDER,
    qparam: *const QUANT_PARAM,
) {
    let qm_ptr = (*qparam).qmatrix;
    let iqm_ptr = (*qparam).iqmatrix;
    if (*qparam).use_quant_b_adapt != 0 {
        if !qm_ptr.is_null() && !iqm_ptr.is_null() {
            aom_quantize_b_adaptive_helper_c(
                coeff_ptr,
                n_coeffs,
                (*p).zbin_QTX,
                (*p).round_QTX,
                (*p).quant_QTX,
                (*p).quant_shift_QTX,
                qcoeff_ptr,
                dqcoeff_ptr,
                (*p).dequant_QTX,
                eob_ptr,
                (*sc).scan,
                (*sc).iscan,
                qm_ptr,
                iqm_ptr,
                (*qparam).log_scale,
            );
        } else {
            match (*qparam).log_scale {
                0 => {
                    aom_quantize_b_adaptive_c(
                        coeff_ptr,
                        n_coeffs,
                        (*p).zbin_QTX,
                        (*p).round_QTX,
                        (*p).quant_QTX,
                        (*p).quant_shift_QTX,
                        qcoeff_ptr,
                        dqcoeff_ptr,
                        (*p).dequant_QTX,
                        eob_ptr,
                        (*sc).scan,
                        (*sc).iscan,
                    );
                }
                1 => {
                    aom_quantize_b_32x32_adaptive_c(
                        coeff_ptr,
                        n_coeffs,
                        (*p).zbin_QTX,
                        (*p).round_QTX,
                        (*p).quant_QTX,
                        (*p).quant_shift_QTX,
                        qcoeff_ptr,
                        dqcoeff_ptr,
                        (*p).dequant_QTX,
                        eob_ptr,
                        (*sc).scan,
                        (*sc).iscan,
                    );
                }
                2 => {
                    aom_quantize_b_64x64_adaptive_c(
                        coeff_ptr,
                        n_coeffs,
                        (*p).zbin_QTX,
                        (*p).round_QTX,
                        (*p).quant_QTX,
                        (*p).quant_shift_QTX,
                        qcoeff_ptr,
                        dqcoeff_ptr,
                        (*p).dequant_QTX,
                        eob_ptr,
                        (*sc).scan,
                        (*sc).iscan,
                    );
                }
                _ => {
                    c_assert!(
                        false,
                        c"0",
                        c"upstream/aom/av1/encoder/av1_quantize.c",
                        339,
                        c"av1_quantize_b_facade"
                    );
                }
            }
        }
        return;
    }
    if !qm_ptr.is_null() && !iqm_ptr.is_null() {
        aom_quantize_b_helper_c(
            coeff_ptr,
            n_coeffs,
            (*p).zbin_QTX,
            (*p).round_QTX,
            (*p).quant_QTX,
            (*p).quant_shift_QTX,
            qcoeff_ptr,
            dqcoeff_ptr,
            (*p).dequant_QTX,
            eob_ptr,
            (*sc).scan,
            (*sc).iscan,
            qm_ptr,
            iqm_ptr,
            (*qparam).log_scale,
        );
    } else {
        match (*qparam).log_scale {
            0 => {
                aom_quantize_b.expect("non-null function pointer")(
                    coeff_ptr,
                    n_coeffs,
                    (*p).zbin_QTX,
                    (*p).round_QTX,
                    (*p).quant_QTX,
                    (*p).quant_shift_QTX,
                    qcoeff_ptr,
                    dqcoeff_ptr,
                    (*p).dequant_QTX,
                    eob_ptr,
                    (*sc).scan,
                    (*sc).iscan,
                );
            }
            1 => {
                aom_quantize_b_32x32.expect("non-null function pointer")(
                    coeff_ptr,
                    n_coeffs,
                    (*p).zbin_QTX,
                    (*p).round_QTX,
                    (*p).quant_QTX,
                    (*p).quant_shift_QTX,
                    qcoeff_ptr,
                    dqcoeff_ptr,
                    (*p).dequant_QTX,
                    eob_ptr,
                    (*sc).scan,
                    (*sc).iscan,
                );
            }
            2 => {
                aom_quantize_b_64x64.expect("non-null function pointer")(
                    coeff_ptr,
                    n_coeffs,
                    (*p).zbin_QTX,
                    (*p).round_QTX,
                    (*p).quant_QTX,
                    (*p).quant_shift_QTX,
                    qcoeff_ptr,
                    dqcoeff_ptr,
                    (*p).dequant_QTX,
                    eob_ptr,
                    (*sc).scan,
                    (*sc).iscan,
                );
            }
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/av1_quantize.c",
                    371,
                    c"av1_quantize_b_facade"
                );
            }
        }
    }
}

// SAFETY: caller guarantees `p` and `qparam` point to valid structs whose
// DC quant/matrix pointers are valid, `eob_ptr` is valid for writes, and when
// `n_coeffs > 0`, `coeff_ptr` points to at least 1 readable `tran_low_t` and
// `qcoeff_ptr`/`dqcoeff_ptr` point to `n_coeffs` non-aliasing writable
// (possibly uninitialized) `tran_low_t` entries.
pub unsafe extern "C-unwind" fn av1_quantize_dc_facade(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    p: *const MACROBLOCK_PLANE,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    eob_ptr: *mut u16,
    _sc: *const SCAN_ORDER,
    qparam: *const QUANT_PARAM,
) {
    c_assert!(
        (*qparam).log_scale >= 0 && (*qparam).log_scale < 3,
        c"qparam->log_scale >= 0 && qparam->log_scale < (3)",
        c"upstream/aom/av1/encoder/av1_quantize.c",
        416,
        c"av1_quantize_dc_facade"
    );
    if n_coeffs <= 0 {
        eob_ptr.write(0);
        return;
    }
    let n = n_coeffs as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, 1);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
    let qm0 = (!(*qparam).qmatrix.is_null()).then(|| (*qparam).qmatrix.read());
    let iqm0 = (!(*qparam).iqmatrix.is_null()).then(|| (*qparam).iqmatrix.read());
    eob_ptr.write(quantize_dc_core::<false>(
        coeff,
        false,
        (*p).round_QTX.read(),
        (*p).quant_fp_QTX.read(),
        (*p).dequant_QTX.read(),
        qcoeff,
        dqcoeff,
        qm0,
        iqm0,
        (*qparam).log_scale,
    ));
}

// SAFETY: caller upholds `av1_quantize_fp_facade`'s struct, buffer, and RTCD
// contract.
pub unsafe extern "C-unwind" fn av1_highbd_quantize_fp_facade(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    p: *const MACROBLOCK_PLANE,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    eob_ptr: *mut u16,
    sc: *const SCAN_ORDER,
    qparam: *const QUANT_PARAM,
) {
    let qm_ptr = (*qparam).qmatrix;
    let iqm_ptr = (*qparam).iqmatrix;
    if !qm_ptr.is_null() && !iqm_ptr.is_null() {
        quantize_fp_helper_raw::<true>(
            coeff_ptr,
            n_coeffs,
            (*p).round_fp_QTX,
            (*p).quant_fp_QTX,
            qcoeff_ptr,
            dqcoeff_ptr,
            (*p).dequant_QTX,
            eob_ptr,
            (*sc).scan,
            (*sc).iscan,
            qm_ptr,
            iqm_ptr,
            (*qparam).log_scale,
        );
    } else {
        av1_highbd_quantize_fp.expect("non-null function pointer")(
            coeff_ptr,
            n_coeffs,
            (*p).zbin_QTX,
            (*p).round_fp_QTX,
            (*p).quant_fp_QTX,
            (*p).quant_shift_QTX,
            qcoeff_ptr,
            dqcoeff_ptr,
            (*p).dequant_QTX,
            eob_ptr,
            (*sc).scan,
            (*sc).iscan,
            (*qparam).log_scale,
        );
    }
}

// SAFETY: caller upholds `av1_quantize_fp_facade`'s struct, buffer, and RTCD
// contract.
pub unsafe extern "C-unwind" fn av1_highbd_quantize_b_facade(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    p: *const MACROBLOCK_PLANE,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    eob_ptr: *mut u16,
    sc: *const SCAN_ORDER,
    qparam: *const QUANT_PARAM,
) {
    let qm_ptr = (*qparam).qmatrix;
    let iqm_ptr = (*qparam).iqmatrix;
    if (*qparam).use_quant_b_adapt != 0 {
        if !qm_ptr.is_null() && !iqm_ptr.is_null() {
            aom_highbd_quantize_b_adaptive_helper_c(
                coeff_ptr,
                n_coeffs,
                (*p).zbin_QTX,
                (*p).round_QTX,
                (*p).quant_QTX,
                (*p).quant_shift_QTX,
                qcoeff_ptr,
                dqcoeff_ptr,
                (*p).dequant_QTX,
                eob_ptr,
                (*sc).scan,
                (*sc).iscan,
                qm_ptr,
                iqm_ptr,
                (*qparam).log_scale,
            );
        } else {
            match (*qparam).log_scale {
                0 => {
                    aom_highbd_quantize_b_adaptive.expect("non-null function pointer")(
                        coeff_ptr,
                        n_coeffs,
                        (*p).zbin_QTX,
                        (*p).round_QTX,
                        (*p).quant_QTX,
                        (*p).quant_shift_QTX,
                        qcoeff_ptr,
                        dqcoeff_ptr,
                        (*p).dequant_QTX,
                        eob_ptr,
                        (*sc).scan,
                        (*sc).iscan,
                    );
                }
                1 => {
                    aom_highbd_quantize_b_32x32_adaptive.expect("non-null function pointer")(
                        coeff_ptr,
                        n_coeffs,
                        (*p).zbin_QTX,
                        (*p).round_QTX,
                        (*p).quant_QTX,
                        (*p).quant_shift_QTX,
                        qcoeff_ptr,
                        dqcoeff_ptr,
                        (*p).dequant_QTX,
                        eob_ptr,
                        (*sc).scan,
                        (*sc).iscan,
                    );
                }
                2 => {
                    aom_highbd_quantize_b_64x64_adaptive.expect("non-null function pointer")(
                        coeff_ptr,
                        n_coeffs,
                        (*p).zbin_QTX,
                        (*p).round_QTX,
                        (*p).quant_QTX,
                        (*p).quant_shift_QTX,
                        qcoeff_ptr,
                        dqcoeff_ptr,
                        (*p).dequant_QTX,
                        eob_ptr,
                        (*sc).scan,
                        (*sc).iscan,
                    );
                }
                _ => {
                    c_assert!(
                        false,
                        c"0",
                        c"upstream/aom/av1/encoder/av1_quantize.c",
                        481,
                        c"av1_highbd_quantize_b_facade"
                    );
                }
            }
        }
        return;
    }
    if !qm_ptr.is_null() && !iqm_ptr.is_null() {
        aom_highbd_quantize_b_helper_c(
            coeff_ptr,
            n_coeffs,
            (*p).zbin_QTX,
            (*p).round_QTX,
            (*p).quant_QTX,
            (*p).quant_shift_QTX,
            qcoeff_ptr,
            dqcoeff_ptr,
            (*p).dequant_QTX,
            eob_ptr,
            (*sc).scan,
            (*sc).iscan,
            qm_ptr,
            iqm_ptr,
            (*qparam).log_scale,
        );
    } else {
        match (*qparam).log_scale {
            0 => {
                aom_highbd_quantize_b.expect("non-null function pointer")(
                    coeff_ptr,
                    n_coeffs,
                    (*p).zbin_QTX,
                    (*p).round_QTX,
                    (*p).quant_QTX,
                    (*p).quant_shift_QTX,
                    qcoeff_ptr,
                    dqcoeff_ptr,
                    (*p).dequant_QTX,
                    eob_ptr,
                    (*sc).scan,
                    (*sc).iscan,
                );
            }
            1 => {
                aom_highbd_quantize_b_32x32.expect("non-null function pointer")(
                    coeff_ptr,
                    n_coeffs,
                    (*p).zbin_QTX,
                    (*p).round_QTX,
                    (*p).quant_QTX,
                    (*p).quant_shift_QTX,
                    qcoeff_ptr,
                    dqcoeff_ptr,
                    (*p).dequant_QTX,
                    eob_ptr,
                    (*sc).scan,
                    (*sc).iscan,
                );
            }
            2 => {
                aom_highbd_quantize_b_64x64.expect("non-null function pointer")(
                    coeff_ptr,
                    n_coeffs,
                    (*p).zbin_QTX,
                    (*p).round_QTX,
                    (*p).quant_QTX,
                    (*p).quant_shift_QTX,
                    qcoeff_ptr,
                    dqcoeff_ptr,
                    (*p).dequant_QTX,
                    eob_ptr,
                    (*sc).scan,
                    (*sc).iscan,
                );
            }
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/av1_quantize.c",
                    513,
                    c"av1_highbd_quantize_b_facade"
                );
            }
        }
    }
}

// SAFETY: caller upholds `av1_quantize_dc_facade`'s buffer contract.
pub unsafe extern "C-unwind" fn av1_highbd_quantize_dc_facade(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    p: *const MACROBLOCK_PLANE,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    eob_ptr: *mut u16,
    _sc: *const SCAN_ORDER,
    qparam: *const QUANT_PARAM,
) {
    if n_coeffs <= 0 {
        eob_ptr.write(0);
        return;
    }
    let n = n_coeffs as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, 1);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
    let qm0 = (!(*qparam).qmatrix.is_null()).then(|| (*qparam).qmatrix.read());
    let iqm0 = (!(*qparam).iqmatrix.is_null()).then(|| (*qparam).iqmatrix.read());
    eob_ptr.write(quantize_dc_core::<true>(
        coeff,
        false,
        (*p).round_QTX.read(),
        (*p).quant_fp_QTX.read(),
        (*p).dequant_QTX.read(),
        qcoeff,
        dqcoeff,
        qm0,
        iqm0,
        (*qparam).log_scale,
    ));
}

// SAFETY: caller upholds `quantize_fp_helper_raw`'s buffer contract.
pub unsafe extern "C-unwind" fn av1_highbd_quantize_fp_c(
    coeff_ptr: *const tran_low_t,
    count: isize,
    _zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    _quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
    log_scale: i32,
) {
    quantize_fp_helper_raw::<true>(
        coeff_ptr,
        count,
        round_ptr,
        quant_ptr,
        qcoeff_ptr,
        dqcoeff_ptr,
        dequant_ptr,
        eob_ptr,
        scan,
        iscan,
        core::ptr::null(),
        core::ptr::null(),
        log_scale,
    );
}

// SAFETY: caller guarantees `quants` and `deq` are valid, exclusively
// accessible pointers to `QUANTS` and `Dequants`.
pub unsafe extern "C-unwind" fn av1_build_quantizer(
    bit_depth: aom_bit_depth_t,
    y_dc_delta_q: i32,
    u_dc_delta_q: i32,
    u_ac_delta_q: i32,
    v_dc_delta_q: i32,
    v_ac_delta_q: i32,
    quants: *mut QUANTS,
    deq: *mut Dequants,
    sharpness: i32,
) {
    build_quantizer(
        bit_depth,
        y_dc_delta_q,
        u_dc_delta_q,
        u_ac_delta_q,
        v_dc_delta_q,
        v_ac_delta_q,
        &mut *quants,
        &mut *deq,
        sharpness,
    );
}

// SAFETY: caller guarantees `enc_quant_dequant_params` and `quant_params` are
// valid, non-aliasing mutable pointers.
pub unsafe extern "C-unwind" fn av1_init_quantizer(
    enc_quant_dequant_params: *mut EncQuantDequantParams,
    quant_params: *mut CommonQuantParams,
    bit_depth: aom_bit_depth_t,
    sharpness: i32,
) {
    init_quantizer(
        &mut *enc_quant_dequant_params,
        &mut *quant_params,
        bit_depth,
        sharpness,
    );
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` (with valid
// `ppi` and `common.seq_params`), `x` points to a valid mutable `MACROBLOCK`
// distinct from `cpi`'s read-only quantizer tables, and `segment_id` is in
// `0..MAX_SEGMENTS`.
pub unsafe extern "C-unwind" fn av1_init_plane_quantizers(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    segment_id: i32,
    do_update: i32,
) {
    let cm = &(*cpi).common;
    let quant_params = &cm.quant_params;
    let ppi = (*cpi).ppi;
    let gf_idx = (*cpi).gf_frame_index as usize;
    let boost_index = 15.min((&raw const (*ppi).p_rc.gfu_boost).read() / 100);
    let layer_depth = (&raw const (*ppi).gf_group.layer_depth[gf_idx])
        .read()
        .min(6);
    let update_type = (&raw const (*ppi).gf_group.update_type[gf_idx]).read();
    let frame_type = cm.current_frame.frame_type;

    let current_qindex = clamp(
        if cm.delta_q_info.delta_q_present_flag != 0 {
            quant_params.base_qindex + (*x).delta_qindex
        } else {
            quant_params.base_qindex
        },
        0,
        QINDEX_RANGE - 1,
    );
    let qindex = av1_get_qindex(&cm.seg, segment_id, current_qindex);
    let qindex_rd = if (*cpi).oxcf.sb_qp_sweep != 0 {
        let current_rd_qindex = clamp(
            if cm.delta_q_info.delta_q_present_flag != 0 {
                quant_params.base_qindex + (*x).rdmult_delta_qindex
            } else {
                quant_params.base_qindex
            },
            0,
            QINDEX_RANGE - 1,
        );
        av1_get_qindex(&cm.seg, segment_id, current_rd_qindex)
    } else if (*cpi).cb_delta_rdmult_enabled != 0 {
        let current_rd_qindex = clamp(
            quant_params.base_qindex + (*x).rdmult_delta_qindex,
            0,
            QINDEX_RANGE - 1,
        );
        av1_get_qindex(&cm.seg, segment_id, current_rd_qindex)
    } else {
        qindex
    };

    let qindex_rdmult = qindex_rd + quant_params.y_dc_delta_q;
    let rdmult = av1_compute_rd_mult(
        qindex_rdmult,
        (*cm.seq_params).bit_depth,
        update_type,
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    );

    if (*x).qindex != qindex || do_update != 0 {
        set_q_index(&(*cpi).enc_quant_dequant_params, qindex, &mut *x);
    }

    let xd = &raw mut (*x).e_mbd;
    let use_qmatrix = av1_use_qmatrix(quant_params, xd, segment_id);
    if segment_id != (*x).prev_segment_id || use_qmatrix {
        set_qmatrix_planes(quant_params, segment_id as usize, use_qmatrix, &mut *xd);
    }

    (*x).seg_skip_block =
        segfeature_active(&cm.seg, segment_id as u8, SEG_LVL_SKIP as SEG_LVL_FEATURES);
    av1_set_error_per_bit(&raw mut (*x).errorperbit, rdmult);
    av1_set_sad_per_bit(cpi, &raw mut (*x).sadperbit, qindex_rd);
    (*x).prev_segment_id = segment_id;
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` whose
// `td.mb.e_mbd.mi[0]` is valid and satisfies `av1_init_plane_quantizers`.
pub unsafe extern "C-unwind" fn av1_frame_init_quantizer(cpi: *mut AV1_COMP) {
    let x = &raw mut (*cpi).td.mb;
    let xd = &raw mut (*x).e_mbd;
    (*x).prev_segment_id = -1;
    av1_init_plane_quantizers(cpi, x, (**(*xd).mi.offset(0)).segment_id() as i32, 1);
}

// SAFETY: caller guarantees `cm` points to a valid mutable `AV1_COMMON` whose
// `seq_params` points to a valid mutable `SequenceHeader`.
pub unsafe extern "C-unwind" fn av1_set_quantizer(
    cm: *mut AV1_COMMON,
    min_qmlevel: i32,
    max_qmlevel: i32,
    q: i32,
    enable_chroma_deltaq: i32,
    enable_hdr_deltaq: i32,
    is_allintra: bool,
    tuning: aom_tune_metric,
) {
    let delta_q_present_flag = (*cm).delta_q_info.delta_q_present_flag;
    let seq = (*cm).seq_params;
    let subsampling_x = (&raw const (*seq).subsampling_x).read();
    let subsampling_y = (&raw const (*seq).subsampling_y).read();
    let mut separate_uv_delta_q = (&raw const (*seq).separate_uv_delta_q).read();
    set_quantizer_core(
        &mut (*cm).quant_params,
        delta_q_present_flag,
        subsampling_x,
        subsampling_y,
        &mut separate_uv_delta_q,
        min_qmlevel,
        max_qmlevel,
        q,
        enable_chroma_deltaq,
        enable_hdr_deltaq,
        is_allintra,
        tuning,
    );
    (&raw mut (*seq).separate_uv_delta_q).write(separate_uv_delta_q);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level equals the C formula wherever that stays inside the matrix
    /// tables, also above `last`, and is the last level elsewhere.
    #[test]
    fn qmlevel_stays_inside_the_matrix_tables() {
        for first in 0..NUM_QM_LEVELS {
            for last in 0..NUM_QM_LEVELS {
                // The chroma delta of `av1_set_quantizer` is at most 2 here.
                for qindex in 0..QINDEX_RANGE + 2 {
                    let original = first + qindex * (last + 1 - first) / QINDEX_RANGE;
                    let level = aom_get_qmlevel(qindex, first, last);
                    assert!((0..NUM_QM_LEVELS).contains(&level));
                    if original < NUM_QM_LEVELS {
                        assert_eq!(level, original, "{qindex} {first} {last}");
                    } else {
                        assert_eq!((level, last), (15, 15), "{qindex} {first} {last}");
                        assert!(qindex >= QINDEX_RANGE);
                    }
                }
            }
        }
        // Only the exact level that C writes keeps the output identical.
        assert_eq!(aom_get_qmlevel(257, 0, 14), 15);
    }

    #[test]
    fn quantize_fp_lp_highbd_skip_and_dc_handle_uninitialized_outputs() {
        // SAFETY: `QUANTS` is a plain integer table; all-zero is a valid initial state.
        let mut quants = Box::new(unsafe { core::mem::zeroed::<QUANTS>() });
        // SAFETY: `Dequants` is a plain integer table; all-zero is a valid initial state.
        let mut deq = Box::new(unsafe { core::mem::zeroed::<Dequants>() });
        build_quantizer(8, 0, 0, 0, 0, 0, &mut quants, &mut deq, 0);

        let q = 80usize;
        let scan: [i16; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
        let mut iscan = [0i16; 16];
        for (i, &rc) in scan.iter().enumerate() {
            iscan[rc as usize] = i as i16;
        }
        let coeff: [tran_low_t; 16] = [
            1200, -450, 180, 0, -95, 42, -12, 5, 0, 0, -300, 0, 0, 0, 0, 0,
        ];

        // 1. `av1_quantize_skip` with uninitialized outputs.
        let mut qc = [MaybeUninit::<tran_low_t>::uninit(); 16];
        let mut dqc = [MaybeUninit::<tran_low_t>::uninit(); 16];
        let mut eob = MaybeUninit::<u16>::uninit();
        // SAFETY: `qc`, `dqc`, and `eob` are valid writable buffers of length 16 / 1.
        unsafe {
            av1_quantize_skip(
                16,
                qc.as_mut_ptr().cast::<tran_low_t>(),
                dqc.as_mut_ptr().cast::<tran_low_t>(),
                eob.as_mut_ptr(),
            );
            assert_eq!(eob.assume_init(), 0);
            for i in 0..16 {
                assert_eq!(qc[i].assume_init(), 0);
                assert_eq!(dqc[i].assume_init(), 0);
            }
        }

        // 2. Lowbd FP quantization for log_scale 0/1/2 with uninitialized outputs.
        for log_scale in 0..=2 {
            let mut qc = [MaybeUninit::<tran_low_t>::uninit(); 16];
            let mut dqc = [MaybeUninit::<tran_low_t>::uninit(); 16];
            let mut eob = MaybeUninit::<u16>::uninit();
            // SAFETY: all slices and tables cover 16 coefficients / 8 quant entries.
            unsafe {
                quantize_fp_helper_raw::<false>(
                    coeff.as_ptr(),
                    16,
                    quants.y_round_fp[q].as_ptr(),
                    quants.y_quant_fp[q].as_ptr(),
                    qc.as_mut_ptr().cast::<tran_low_t>(),
                    dqc.as_mut_ptr().cast::<tran_low_t>(),
                    deq.y_dequant_QTX[q].as_ptr(),
                    eob.as_mut_ptr(),
                    scan.as_ptr(),
                    iscan.as_ptr(),
                    core::ptr::null(),
                    core::ptr::null(),
                    log_scale,
                );
                let got_eob = eob.assume_init();
                assert!(got_eob > 0 && got_eob <= 16, "log_scale={log_scale}");
                assert_ne!(qc[0].assume_init(), 0);
                assert_ne!(dqc[0].assume_init(), 0);

                // Linear `iscan` path must match scan-ordered `quantize_fp_no_qmatrix_core` bit-for-bit.
                let mut ref_qc = [MaybeUninit::<tran_low_t>::uninit(); 16];
                let mut ref_dqc = [MaybeUninit::<tran_low_t>::uninit(); 16];
                let ref_eob = quantize_fp_no_qmatrix_core(
                    [quants.y_quant_fp[q][0], quants.y_quant_fp[q][1]],
                    [deq.y_dequant_QTX[q][0], deq.y_dequant_QTX[q][1]],
                    [quants.y_round_fp[q][0], quants.y_round_fp[q][1]],
                    log_scale,
                    &scan,
                    &coeff,
                    &mut ref_qc,
                    &mut ref_dqc,
                );
                assert_eq!(i32::from(got_eob), ref_eob, "log_scale={log_scale}");
                for i in 0..16 {
                    assert_eq!(qc[i].assume_init(), ref_qc[i].assume_init(), "qc[{i}]");
                    assert_eq!(dqc[i].assume_init(), ref_dqc[i].assume_init(), "dqc[{i}]");
                }
            }
        }

        // 3. LP quantization core with uninitialized outputs.
        let coeff_lp: [i16; 16] = [
            1200, -450, 180, 0, -95, 42, -12, 5, 0, 0, -300, 0, 0, 0, 0, 0,
        ];
        let mut qc_lp = [MaybeUninit::<i16>::uninit(); 16];
        let mut dqc_lp = [MaybeUninit::<i16>::uninit(); 16];
        let eob_lp = quantize_lp_core(
            &coeff_lp,
            [quants.y_round_fp[q][0], quants.y_round_fp[q][1]],
            [quants.y_quant_fp[q][0], quants.y_quant_fp[q][1]],
            [deq.y_dequant_QTX[q][0], deq.y_dequant_QTX[q][1]],
            &mut qc_lp,
            &mut dqc_lp,
            &scan,
        );
        assert!(eob_lp > 0);
        // SAFETY: `quantize_lp_core` initialized all 16 entries.
        unsafe {
            assert_ne!(qc_lp[0].assume_init(), 0);
            assert_ne!(dqc_lp[0].assume_init(), 0);
        }

        // 4. Highbd FP quantization across 10/12-bit and log_scale 0/1/2 with uninit outputs.
        for bd in [10u32, 12] {
            build_quantizer(bd, 0, 0, 0, 0, 0, &mut quants, &mut deq, 0);
            let hbd_coeff: [tran_low_t; 16] = [
                40000, -18000, 6000, 0, -2500, 900, 0, 0, 0, 0, -9000, 0, 0, 0, 0, 0,
            ];
            for log_scale in 0..=2 {
                let mut qc = [MaybeUninit::<tran_low_t>::uninit(); 16];
                let mut dqc = [MaybeUninit::<tran_low_t>::uninit(); 16];
                let mut eob = MaybeUninit::<u16>::uninit();
                // SAFETY: buffers match 16 entries and quantizer arrays cover 8 entries.
                unsafe {
                    quantize_fp_helper_raw::<true>(
                        hbd_coeff.as_ptr(),
                        16,
                        quants.y_round_fp[q].as_ptr(),
                        quants.y_quant_fp[q].as_ptr(),
                        qc.as_mut_ptr().cast::<tran_low_t>(),
                        dqc.as_mut_ptr().cast::<tran_low_t>(),
                        deq.y_dequant_QTX[q].as_ptr(),
                        eob.as_mut_ptr(),
                        scan.as_ptr(),
                        iscan.as_ptr(),
                        core::ptr::null(),
                        core::ptr::null(),
                        log_scale,
                    );
                    let got_eob = eob.assume_init();
                    assert!(
                        got_eob > 0 && got_eob <= 16,
                        "bd={bd} log_scale={log_scale}"
                    );
                    assert_ne!(qc[0].assume_init(), 0);
                    assert_ne!(dqc[0].assume_init(), 0);
                }
            }
        }

        // 5. Partial qmatrix (qm without iqm) & DC quantize safe cores with uninit outputs.
        build_quantizer(8, 0, 0, 0, 0, 0, &mut quants, &mut deq, 0);
        let qm = [32 as qm_val_t; 16];
        let mut qc_qm = [MaybeUninit::<tran_low_t>::uninit(); 16];
        let mut dqc_qm = [MaybeUninit::<tran_low_t>::uninit(); 16];
        let eob_qm = quantize_fp_core(
            &coeff,
            [quants.y_round_fp[q][0], quants.y_round_fp[q][1]],
            [quants.y_quant_fp[q][0], quants.y_quant_fp[q][1]],
            [deq.y_dequant_QTX[q][0], deq.y_dequant_QTX[q][1]],
            &mut qc_qm,
            &mut dqc_qm,
            &scan,
            Some(&iscan),
            Some(&qm),
            None,
            0,
        );
        let mut qc_no_qm = [MaybeUninit::<tran_low_t>::uninit(); 16];
        let mut dqc_no_qm = [MaybeUninit::<tran_low_t>::uninit(); 16];
        let eob_no_qm = quantize_fp_core(
            &coeff,
            [quants.y_round_fp[q][0], quants.y_round_fp[q][1]],
            [quants.y_quant_fp[q][0], quants.y_quant_fp[q][1]],
            [deq.y_dequant_QTX[q][0], deq.y_dequant_QTX[q][1]],
            &mut qc_no_qm,
            &mut dqc_no_qm,
            &scan,
            Some(&iscan),
            None,
            None,
            0,
        );
        assert_eq!(eob_qm, eob_no_qm);
        for i in 0..16 {
            // SAFETY: both calls initialized all 16 elements.
            unsafe {
                assert_eq!(qc_qm[i].assume_init(), qc_no_qm[i].assume_init());
                assert_eq!(dqc_qm[i].assume_init(), dqc_no_qm[i].assume_init());
            }
        }

        // DC-only quantization (lowbd & highbd) zeroes AC and quantizes DC.
        let mut qc_dc = [MaybeUninit::<tran_low_t>::uninit(); 16];
        let mut dqc_dc = [MaybeUninit::<tran_low_t>::uninit(); 16];
        let eob_dc = quantize_dc_core::<false>(
            &coeff,
            false,
            quants.y_round[q][0],
            quants.y_quant_fp[q][0],
            deq.y_dequant_QTX[q][0],
            &mut qc_dc,
            &mut dqc_dc,
            None,
            None,
            0,
        );
        assert_eq!(eob_dc, 1);
        // SAFETY: `quantize_dc_core` initialized all 16 elements.
        unsafe {
            assert_ne!(qc_dc[0].assume_init(), 0);
            for i in 1..16 {
                assert_eq!(qc_dc[i].assume_init(), 0);
                assert_eq!(dqc_dc[i].assume_init(), 0);
            }
        }
    }

    #[test]
    fn init_quantizer_rebuilds_only_on_change_and_qindex_maps_roundtrip() {
        // SAFETY: plain integer structs; zeroed is valid initial state.
        let mut enc_params = Box::new(unsafe { core::mem::zeroed::<EncQuantDequantParams>() });
        let mut common_params = Box::new(unsafe { core::mem::zeroed::<CommonQuantParams>() });
        enc_params.prev_deltaq_params.sharpness = -1;

        init_quantizer(&mut enc_params, &mut common_params, 10, 0);
        assert_eq!(enc_params.prev_deltaq_params.sharpness, 0);
        assert_ne!(enc_params.dequants.y_dequant_QTX[100][0], 0);
        let saved = enc_params.quants.y_round[100][1];

        // Calling again with identical params is a no-op (keeps sentinel intact).
        enc_params.quants.y_round[100][1] = 12345;
        init_quantizer(&mut enc_params, &mut common_params, 10, 0);
        assert_eq!(enc_params.quants.y_round[100][1], 12345);

        // Changing sharpness triggers a rebuild.
        init_quantizer(&mut enc_params, &mut common_params, 10, 4);
        assert_eq!(enc_params.prev_deltaq_params.sharpness, 4);
        assert_ne!(enc_params.quants.y_round[100][1], 12345);
        assert_ne!(enc_params.quants.y_round[100][1], saved);

        for quantizer in 0..64 {
            let qindex = av1_quantizer_to_qindex(quantizer);
            assert_eq!(av1_qindex_to_quantizer(qindex), quantizer);
        }
        assert_eq!(av1_qindex_to_quantizer(999), 63);
    }
}
