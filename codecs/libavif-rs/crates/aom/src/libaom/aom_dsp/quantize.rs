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

// Ported from upstream/aom/aom_dsp/quantize.c.

use core::mem::MaybeUninit;

use crate::aom_dsp::aom_dsp_common::clamp;
use crate::types::*;

struct QuantParams {
    zbin: [i16; 2],
    round: [i16; 2],
    quant: [i16; 2],
    quant_shift: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
}

#[inline]
fn log_scaled(v: i16, log_scale: i32) -> i32 {
    (i32::from(v) + ((1 << log_scale) >> 1)) >> log_scale
}

#[inline]
fn qm_weight(qm: Option<&[qm_val_t]>, rc: usize) -> i32 {
    qm.map_or(1 << AOM_QM_BITS, |m| i32::from(m[rc]))
}

fn quantize_b_adaptive_core<const HIGHBD: bool>(
    coeff: &[tran_low_t],
    params: &QuantParams,
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    scan: &[i16],
    qm: Option<&[qm_val_t]>,
    iqm: Option<&[qm_val_t]>,
) -> u16 {
    let log_scale = params.log_scale;
    let zbins = [
        log_scaled(params.zbin[0], log_scale),
        log_scaled(params.zbin[1], log_scale),
    ];
    let nzbins = [-zbins[0], -zbins[1]];
    qcoeff.fill(MaybeUninit::new(0));
    dqcoeff.fill(MaybeUninit::new(0));

    let prescan_add = [
        (i32::from(params.dequant[0]) * EOB_FACTOR + ((1 << 7) >> 1)) >> 7,
        (i32::from(params.dequant[1]) * EOB_FACTOR + ((1 << 7) >> 1)) >> 7,
    ];

    let mut non_zero_count = coeff.len();
    for &rc_i16 in scan.iter().rev() {
        let rc = rc_i16 as usize;
        let idx = usize::from(rc != 0);
        let wt = qm_weight(qm, rc);
        let c = coeff[rc].wrapping_mul(wt);
        let pa = prescan_add[idx];
        if !(c < zbins[idx] * (1 << AOM_QM_BITS) + pa && c > nzbins[idx] * (1 << AOM_QM_BITS) - pa)
        {
            break;
        }
        non_zero_count -= 1;
    }

    let mut eob: i32 = -1;
    let mut first: i32 = -1;
    let mut eob_qcoeff: tran_low_t = 0;

    for (i, &rc_i16) in scan[..non_zero_count].iter().enumerate() {
        let rc = rc_i16 as usize;
        let idx = usize::from(rc != 0);
        let c = coeff[rc];
        let coeff_sign = if c < 0 { -1 } else { 0 };
        let abs_coeff = (c ^ coeff_sign).wrapping_sub(coeff_sign);
        let wt = qm_weight(qm, rc);
        if abs_coeff.wrapping_mul(wt) >= (zbins[idx] << AOM_QM_BITS) {
            let r = log_scaled(params.round[idx], log_scale);
            let tmp1 = if HIGHBD {
                i64::from(abs_coeff.wrapping_add(r))
            } else {
                i64::from(clamp(
                    abs_coeff.wrapping_add(r),
                    i32::from(i16::MIN),
                    i32::from(i16::MAX),
                ))
            };
            let tmpw = tmp1 * i64::from(wt);
            let tmp2 = ((tmpw * i64::from(params.quant[idx])) >> 16) + tmpw;
            let abs_q = ((tmp2 * i64::from(params.quant_shift[idx]))
                >> (16 - log_scale + AOM_QM_BITS)) as i32;
            let q = (abs_q ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t;
            qcoeff[rc].write(q);
            let iwt = qm_weight(iqm, rc);
            let dequant =
                (i32::from(params.dequant[idx]) * iwt + (1 << (AOM_QM_BITS - 1))) >> AOM_QM_BITS;
            let abs_dq = abs_q.wrapping_mul(dequant) >> log_scale;
            dqcoeff[rc].write((abs_dq ^ coeff_sign).wrapping_sub(coeff_sign));
            if abs_q != 0 {
                eob = i as i32;
                eob_qcoeff = q;
                if first == -1 {
                    first = eob;
                }
            }
        }
    }

    if eob >= 0 && first == eob && (eob_qcoeff == 1 || eob_qcoeff == -1) {
        let rc = scan[eob as usize] as usize;
        let idx = usize::from(rc != 0);
        let wt = qm_weight(qm, rc);
        let c = coeff[rc].wrapping_mul(wt);
        let factor = EOB_FACTOR + SKIP_EOB_FACTOR_ADJUST;
        let pa = (i32::from(params.dequant[idx]) * factor + ((1 << 7) >> 1)) >> 7;
        if c < zbins[idx] * (1 << AOM_QM_BITS) + pa && c > nzbins[idx] * (1 << AOM_QM_BITS) - pa {
            qcoeff[rc].write(0);
            dqcoeff[rc].write(0);
            eob = -1;
        }
    }

    (eob + 1) as u16
}

fn quantize_b_core(
    coeff: &[tran_low_t],
    params: &QuantParams,
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    scan: &[i16],
    iscan: Option<&[i16]>,
    qm: Option<&[qm_val_t]>,
    iqm: Option<&[qm_val_t]>,
) -> u16 {
    if let (Some(qm_s), Some(iqm_s), Some(iscan_s)) = (qm, iqm, iscan) {
        if !coeff.is_empty() {
            return crate::fast_paths::quantize_b_qmatrix(
                coeff,
                qm_s,
                iqm_s,
                iscan_s,
                qcoeff,
                dqcoeff,
                params.zbin,
                params.round,
                params.quant,
                params.quant_shift,
                params.dequant,
                params.log_scale,
            );
        }
    }

    let log_scale = params.log_scale;
    let zbins = [
        log_scaled(params.zbin[0], log_scale),
        log_scaled(params.zbin[1], log_scale),
    ];
    let nzbins = [-zbins[0], -zbins[1]];
    qcoeff.fill(MaybeUninit::new(0));
    dqcoeff.fill(MaybeUninit::new(0));

    let mut non_zero_count = coeff.len();
    for &rc_i16 in scan.iter().rev() {
        let rc = rc_i16 as usize;
        let idx = usize::from(rc != 0);
        let wt = qm_weight(qm, rc);
        let c = coeff[rc].wrapping_mul(wt);
        if !(c < zbins[idx] * (1 << AOM_QM_BITS) && c > nzbins[idx] * (1 << AOM_QM_BITS)) {
            break;
        }
        non_zero_count -= 1;
    }

    let mut eob: i32 = -1;
    for (i, &rc_i16) in scan[..non_zero_count].iter().enumerate() {
        let rc = rc_i16 as usize;
        let idx = usize::from(rc != 0);
        let c = coeff[rc];
        let coeff_sign = if c < 0 { -1 } else { 0 };
        let abs_coeff = (c ^ coeff_sign).wrapping_sub(coeff_sign);
        let wt = qm_weight(qm, rc);
        if abs_coeff.wrapping_mul(wt) >= (zbins[idx] << AOM_QM_BITS) {
            let r = log_scaled(params.round[idx], log_scale);
            let tmp = i64::from(clamp(
                abs_coeff.wrapping_add(r),
                i32::from(i16::MIN),
                i32::from(i16::MAX),
            )) * i64::from(wt);
            let tmp32 = ((((tmp * i64::from(params.quant[idx])) >> 16) + tmp)
                * i64::from(params.quant_shift[idx])
                >> (16 - log_scale + AOM_QM_BITS)) as i32;
            qcoeff[rc].write((tmp32 ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
            let iwt = qm_weight(iqm, rc);
            let dequant =
                (i32::from(params.dequant[idx]) * iwt + (1 << (AOM_QM_BITS - 1))) >> AOM_QM_BITS;
            let abs_dq = tmp32.wrapping_mul(dequant) >> log_scale;
            dqcoeff[rc].write((abs_dq ^ coeff_sign).wrapping_sub(coeff_sign));
            if tmp32 != 0 {
                eob = i as i32;
            }
        }
    }
    (eob + 1) as u16
}

fn highbd_quantize_b_core(
    coeff: &[tran_low_t],
    params: &QuantParams,
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    scan: &[i16],
    iscan: Option<&[i16]>,
    qm: Option<&[qm_val_t]>,
    iqm: Option<&[qm_val_t]>,
) -> u16 {
    if let (Some(qm_s), Some(iqm_s), Some(iscan_s)) = (qm, iqm, iscan) {
        if !coeff.is_empty() {
            return crate::fast_paths::highbd_quantize_b_qmatrix(
                coeff,
                qm_s,
                iqm_s,
                iscan_s,
                qcoeff,
                dqcoeff,
                params.zbin,
                params.round,
                params.quant,
                params.quant_shift,
                params.dequant,
                params.log_scale,
            );
        }
    }

    let log_scale = params.log_scale;
    let zbins = [
        log_scaled(params.zbin[0], log_scale),
        log_scaled(params.zbin[1], log_scale),
    ];
    let nzbins = [-zbins[0], -zbins[1]];
    qcoeff.fill(MaybeUninit::new(0));
    dqcoeff.fill(MaybeUninit::new(0));

    let mut eob: i32 = -1;
    for (i, &rc_i16) in scan.iter().enumerate() {
        let rc = rc_i16 as usize;
        let idx = usize::from(rc != 0);
        let c = coeff[rc];
        let wt = qm_weight(qm, rc);
        let cwt = c.wrapping_mul(wt);
        if cwt >= zbins[idx] * (1 << AOM_QM_BITS) || cwt <= nzbins[idx] * (1 << AOM_QM_BITS) {
            let coeff_sign = if c < 0 { -1 } else { 0 };
            let abs_coeff = (c ^ coeff_sign).wrapping_sub(coeff_sign);
            let r = log_scaled(params.round[idx], log_scale);
            let tmpw = i64::from(abs_coeff.wrapping_add(r)) * i64::from(wt);
            let tmp2 = ((tmpw * i64::from(params.quant[idx])) >> 16) + tmpw;
            let abs_q = ((tmp2 * i64::from(params.quant_shift[idx]))
                >> (16 - log_scale + AOM_QM_BITS)) as i32;
            qcoeff[rc].write((abs_q ^ coeff_sign).wrapping_sub(coeff_sign) as tran_low_t);
            let iwt = qm_weight(iqm, rc);
            let dequant =
                (i32::from(params.dequant[idx]) * iwt + (1 << (AOM_QM_BITS - 1))) >> AOM_QM_BITS;
            let abs_dq = abs_q.wrapping_mul(dequant) >> log_scale;
            dqcoeff[rc].write((abs_dq ^ coeff_sign).wrapping_sub(coeff_sign));
            if abs_q != 0 {
                eob = i as i32;
            }
        }
    }
    (eob + 1) as u16
}

// SAFETY: caller guarantees `zbin_ptr`, `round_ptr`, `quant_ptr`,
// `quant_shift_ptr`, and `dequant_ptr` each point to at least 2 readable `i16`
// entries; `eob_ptr` is valid for writes; and when `n_coeffs > 0`, `coeff_ptr`
// and `scan` (and non-null `qm_ptr`/`iqm_ptr`) point to `n_coeffs` readable
// entries, `qcoeff_ptr` and `dqcoeff_ptr` point to `n_coeffs` non-aliasing
// writable (possibly uninitialized) `tran_low_t` entries, and `scan` values
// are in `0..n_coeffs`.
pub unsafe extern "C-unwind" fn aom_quantize_b_adaptive_helper_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    _iscan: *const i16,
    qm_ptr: *const qm_val_t,
    iqm_ptr: *const qm_val_t,
    log_scale: i32,
) {
    if n_coeffs <= 0 {
        eob_ptr.write(0);
        return;
    }
    let n = n_coeffs as usize;
    let params = QuantParams {
        zbin: [*zbin_ptr, *zbin_ptr.offset(1)],
        round: [*round_ptr, *round_ptr.offset(1)],
        quant: [*quant_ptr, *quant_ptr.offset(1)],
        quant_shift: [*quant_shift_ptr, *quant_shift_ptr.offset(1)],
        dequant: [*dequant_ptr, *dequant_ptr.offset(1)],
        log_scale,
    };
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
    let scan_s = core::slice::from_raw_parts(scan, n);
    let qm = (!qm_ptr.is_null()).then(|| core::slice::from_raw_parts(qm_ptr, n));
    let iqm = (!iqm_ptr.is_null()).then(|| core::slice::from_raw_parts(iqm_ptr, n));
    eob_ptr.write(quantize_b_adaptive_core::<false>(
        coeff, &params, qcoeff, dqcoeff, scan_s, qm, iqm,
    ));
}

// SAFETY: caller guarantees the same buffer validity, length, non-aliasing,
// and scan-range preconditions as `aom_quantize_b_adaptive_helper_c`, plus
// non-null `iscan` points to `n_coeffs` readable entries.
pub unsafe extern "C-unwind" fn aom_quantize_b_helper_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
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
    let params = QuantParams {
        zbin: [*zbin_ptr, *zbin_ptr.offset(1)],
        round: [*round_ptr, *round_ptr.offset(1)],
        quant: [*quant_ptr, *quant_ptr.offset(1)],
        quant_shift: [*quant_shift_ptr, *quant_shift_ptr.offset(1)],
        dequant: [*dequant_ptr, *dequant_ptr.offset(1)],
        log_scale,
    };
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
    let scan_s = core::slice::from_raw_parts(scan, n);
    let iscan_s = (!iscan.is_null()).then(|| core::slice::from_raw_parts(iscan, n));
    let qm = (!qm_ptr.is_null()).then(|| core::slice::from_raw_parts(qm_ptr, n));
    let iqm = (!iqm_ptr.is_null()).then(|| core::slice::from_raw_parts(iqm_ptr, n));
    if let (Some(qm_s), Some(iqm_s), Some(iscan_s)) = (qm, iqm, iscan_s) {
        #[cfg(target_arch = "x86_64")]
        if crate::fast_paths::avx2_enabled() {
            eob_ptr.write(crate::fast_paths::quantize_b_qmatrix_avx2(
                coeff,
                qm_s,
                iqm_s,
                iscan_s,
                qcoeff,
                dqcoeff,
                params.zbin,
                params.round,
                params.quant,
                params.quant_shift,
                params.dequant,
                params.log_scale,
            ));
            return;
        }
        #[cfg(target_arch = "aarch64")]
        if crate::fast_paths::neon_enabled() {
            eob_ptr.write(crate::fast_paths::quantize_b_qmatrix_neon(
                coeff,
                qm_s,
                iqm_s,
                iscan_s,
                qcoeff,
                dqcoeff,
                params.zbin,
                params.round,
                params.quant,
                params.quant_shift,
                params.dequant,
                params.log_scale,
            ));
            return;
        }
    }
    eob_ptr.write(quantize_b_core(
        coeff, &params, qcoeff, dqcoeff, scan_s, iscan_s, qm, iqm,
    ));
}

// SAFETY: caller guarantees the same buffer validity, length, non-aliasing,
// and scan-range preconditions as `aom_quantize_b_adaptive_helper_c`.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_adaptive_helper_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    _iscan: *const i16,
    qm_ptr: *const qm_val_t,
    iqm_ptr: *const qm_val_t,
    log_scale: i32,
) {
    if n_coeffs <= 0 {
        eob_ptr.write(0);
        return;
    }
    let n = n_coeffs as usize;
    let params = QuantParams {
        zbin: [*zbin_ptr, *zbin_ptr.offset(1)],
        round: [*round_ptr, *round_ptr.offset(1)],
        quant: [*quant_ptr, *quant_ptr.offset(1)],
        quant_shift: [*quant_shift_ptr, *quant_shift_ptr.offset(1)],
        dequant: [*dequant_ptr, *dequant_ptr.offset(1)],
        log_scale,
    };
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
    let scan_s = core::slice::from_raw_parts(scan, n);
    let qm = (!qm_ptr.is_null()).then(|| core::slice::from_raw_parts(qm_ptr, n));
    let iqm = (!iqm_ptr.is_null()).then(|| core::slice::from_raw_parts(iqm_ptr, n));
    eob_ptr.write(quantize_b_adaptive_core::<true>(
        coeff, &params, qcoeff, dqcoeff, scan_s, qm, iqm,
    ));
}

// SAFETY: caller guarantees the same buffer validity, length, non-aliasing,
// and scan-range preconditions as `aom_quantize_b_helper_c`.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_helper_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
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
    let params = QuantParams {
        zbin: [*zbin_ptr, *zbin_ptr.offset(1)],
        round: [*round_ptr, *round_ptr.offset(1)],
        quant: [*quant_ptr, *quant_ptr.offset(1)],
        quant_shift: [*quant_shift_ptr, *quant_shift_ptr.offset(1)],
        dequant: [*dequant_ptr, *dequant_ptr.offset(1)],
        log_scale,
    };
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
    let scan_s = core::slice::from_raw_parts(scan, n);
    let iscan_s = (!iscan.is_null()).then(|| core::slice::from_raw_parts(iscan, n));
    let qm = (!qm_ptr.is_null()).then(|| core::slice::from_raw_parts(qm_ptr, n));
    let iqm = (!iqm_ptr.is_null()).then(|| core::slice::from_raw_parts(iqm_ptr, n));
    if let (Some(qm_s), Some(iqm_s), Some(iscan_s)) = (qm, iqm, iscan_s) {
        #[cfg(target_arch = "x86_64")]
        if crate::fast_paths::avx2_enabled() {
            eob_ptr.write(crate::fast_paths::highbd_quantize_b_qmatrix_avx2(
                coeff,
                qm_s,
                iqm_s,
                iscan_s,
                qcoeff,
                dqcoeff,
                params.zbin,
                params.round,
                params.quant,
                params.quant_shift,
                params.dequant,
                params.log_scale,
            ));
            return;
        }
        #[cfg(target_arch = "aarch64")]
        if crate::fast_paths::neon_enabled() {
            eob_ptr.write(crate::fast_paths::highbd_quantize_b_qmatrix_neon(
                coeff,
                qm_s,
                iqm_s,
                iscan_s,
                qcoeff,
                dqcoeff,
                params.zbin,
                params.round,
                params.quant,
                params.quant_shift,
                params.dequant,
                params.log_scale,
            ));
            return;
        }
    }
    eob_ptr.write(highbd_quantize_b_core(
        coeff, &params, qcoeff, dqcoeff, scan_s, iscan_s, qm, iqm,
    ));
}

// SAFETY: caller upholds `aom_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_adaptive_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_quantize_b_adaptive_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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

// SAFETY: caller upholds `aom_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_32x32_adaptive_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_quantize_b_adaptive_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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

// SAFETY: caller upholds `aom_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_64x64_adaptive_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_quantize_b_adaptive_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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

// SAFETY: caller upholds `aom_highbd_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_adaptive_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_highbd_quantize_b_adaptive_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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

// SAFETY: caller upholds `aom_highbd_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_32x32_adaptive_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_highbd_quantize_b_adaptive_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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

// SAFETY: caller upholds `aom_highbd_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_64x64_adaptive_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_highbd_quantize_b_adaptive_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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

// SAFETY: caller upholds `aom_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_quantize_b_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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

// SAFETY: caller upholds `aom_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_32x32_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_quantize_b_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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

// SAFETY: caller upholds `aom_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_64x64_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_quantize_b_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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

// SAFETY: caller upholds `aom_highbd_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_highbd_quantize_b_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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

// SAFETY: caller upholds `aom_highbd_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_32x32_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_highbd_quantize_b_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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

// SAFETY: caller upholds `aom_highbd_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_64x64_c(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    aom_highbd_quantize_b_helper_c(
        coeff_ptr,
        n_coeffs,
        zbin_ptr,
        round_ptr,
        quant_ptr,
        quant_shift_ptr,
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
