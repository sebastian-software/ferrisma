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

use core::ptr::null;

use crate::types::*;

#[forbid(unsafe_code)]
mod core_impl {
    use core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::types::*;

    pub(super) struct QuantParams {
        pub zbin: [i16; 2],
        pub round: [i16; 2],
        pub quant: [i16; 2],
        pub quant_shift: [i16; 2],
        pub dequant: [i16; 2],
        pub log_scale: i32,
    }

    #[inline]
    fn log_scaled(v: i16, log_scale: i32) -> i32 {
        (i32::from(v) + ((1 << log_scale) >> 1)) >> log_scale
    }

    #[inline]
    fn qm_weight(qm: Option<&[qm_val_t]>, rc: usize) -> i32 {
        qm.map_or(1 << AOM_QM_BITS, |m| i32::from(m[rc]))
    }

    pub(super) fn quantize_b_adaptive_core<const HIGHBD: bool>(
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
            if !(c < zbins[idx] * (1 << AOM_QM_BITS) + pa
                && c > nzbins[idx] * (1 << AOM_QM_BITS) - pa)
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
                let dequant = (i32::from(params.dequant[idx]) * iwt + (1 << (AOM_QM_BITS - 1)))
                    >> AOM_QM_BITS;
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
            if c < zbins[idx] * (1 << AOM_QM_BITS) + pa && c > nzbins[idx] * (1 << AOM_QM_BITS) - pa
            {
                qcoeff[rc].write(0);
                dqcoeff[rc].write(0);
                eob = -1;
            }
        }

        (eob + 1) as u16
    }

    pub(super) fn quantize_b_core(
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
                let dequant = (i32::from(params.dequant[idx]) * iwt + (1 << (AOM_QM_BITS - 1)))
                    >> AOM_QM_BITS;
                let abs_dq = tmp32.wrapping_mul(dequant) >> log_scale;
                dqcoeff[rc].write((abs_dq ^ coeff_sign).wrapping_sub(coeff_sign));
                if tmp32 != 0 {
                    eob = i as i32;
                }
            }
        }
        (eob + 1) as u16
    }

    pub(super) fn highbd_quantize_b_core(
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
                let dequant = (i32::from(params.dequant[idx]) * iwt + (1 << (AOM_QM_BITS - 1)))
                    >> AOM_QM_BITS;
                let abs_dq = abs_q.wrapping_mul(dequant) >> log_scale;
                dqcoeff[rc].write((abs_dq ^ coeff_sign).wrapping_sub(coeff_sign));
                if abs_q != 0 {
                    eob = i as i32;
                }
            }
        }
        (eob + 1) as u16
    }
    #[inline]
    pub(super) fn run_quantize_b(
        cf: &[tran_low_t],
        k: [[i16; 2]; 5],
        ls: i32,
        out: (
            &mut [MaybeUninit<tran_low_t>],
            &mut [MaybeUninit<tran_low_t>],
        ),
        sc: (&[i16], Option<&[i16]>),
        qms: (Option<&[qm_val_t]>, Option<&[qm_val_t]>),
        mode: (bool, bool),
        simd_fast: impl FnOnce(
            &[tran_low_t],
            &[qm_val_t],
            &[qm_val_t],
            &[i16],
            &mut [MaybeUninit<tran_low_t>],
            &mut [MaybeUninit<tran_low_t>],
            &QuantParams,
        ) -> Option<u16>,
    ) -> u16 {
        let p = QuantParams {
            zbin: k[0],
            round: k[1],
            quant: k[2],
            quant_shift: k[3],
            dequant: k[4],
            log_scale: ls,
        };
        let ((qcs, dqs), (sc, isc), (qm, iqm), (hbd, adaptive)) = (out, sc, qms, mode);
        if adaptive {
            return if hbd {
                quantize_b_adaptive_core::<true>(cf, &p, qcs, dqs, sc, qm, iqm)
            } else {
                quantize_b_adaptive_core::<false>(cf, &p, qcs, dqs, sc, qm, iqm)
            };
        }
        if let (Some(a), Some(b), Some(x)) = (qm, iqm, isc) {
            if let Some(v) = simd_fast(cf, a, b, x, qcs, dqs, &p) {
                return v;
            }
        }
        if hbd {
            highbd_quantize_b_core(cf, &p, qcs, dqs, sc, isc, qm, iqm)
        } else {
            quantize_b_core(cf, &p, qcs, dqs, sc, isc, qm, iqm)
        }
    }
}

use core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};

use crate::fast_paths as fp;
use core_impl::run_quantize_b as run_qb;
const NQ: *const qm_val_t = null();

// SAFETY: caller guarantees `z`, `r`, `q`, `qs`, and `d` each point to at least 2 readable `i16`
// entries; `e` is valid for writes; and when `n > 0`, `c` and `s` (and non-null `qm`/`iqm`)
// point to `n` readable entries, `qc` and `dq` point to `n` non-aliasing writable (possibly
// uninitialized) `tran_low_t` entries, and `s` values are in `0..n`.
pub unsafe extern "C-unwind" fn aom_quantize_b_adaptive_helper_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    _is: *const i16,
    qm: *const qm_val_t,
    iqm: *const qm_val_t,
    ls: i32,
) {
    if n <= 0 {
        return e.write(0);
    }
    let (n, k) = (n as usize, [z, r, q, qs, d].map(|p| [*p, *p.add(1)]));
    let o = (slm(qc.cast(), n), slm(dq.cast(), n));
    let qms = (
        (!qm.is_null()).then(|| sl(qm, n)),
        (!iqm.is_null()).then(|| sl(iqm, n)),
    );
    e.write(run_qb(
        sl(c, n),
        k,
        ls,
        o,
        (sl(s, n), None),
        qms,
        (false, true),
        |_, _, _, _, _, _, _| None,
    ));
}

// SAFETY: caller guarantees the same buffer validity, length, non-aliasing,
// and scan-range preconditions as `aom_quantize_b_adaptive_helper_c`, plus
// non-null `is` points to `n` readable entries.
pub unsafe extern "C-unwind" fn aom_quantize_b_helper_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
    qm: *const qm_val_t,
    iqm: *const qm_val_t,
    ls: i32,
) {
    if n <= 0 {
        return e.write(0);
    }
    let (n, k) = (n as usize, [z, r, q, qs, d].map(|p| [*p, *p.add(1)]));
    let o = (slm(qc.cast(), n), slm(dq.cast(), n));
    let sc = (sl(s, n), (!is.is_null()).then(|| sl(is, n)));
    let qms = (
        (!qm.is_null()).then(|| sl(qm, n)),
        (!iqm.is_null()).then(|| sl(iqm, n)),
    );
    let v = run_qb(
        sl(c, n),
        k,
        ls,
        o,
        sc,
        qms,
        (false, false),
        |cf, a, b, x, qc, dq, _| {
            #[cfg(target_arch = "x86_64")]
            if fp::avx2_enabled() {
                return Some(fp::quantize_b_qmatrix_avx2(
                    cf, a, b, x, qc, dq, k[0], k[1], k[2], k[3], k[4], ls,
                ));
            }
            #[cfg(target_arch = "aarch64")]
            if fp::neon_enabled() {
                return Some(fp::quantize_b_qmatrix_neon(
                    cf, a, b, x, qc, dq, k[0], k[1], k[2], k[3], k[4], ls,
                ));
            }
            let _ = (cf, a, b, x, qc, dq);
            None
        },
    );
    e.write(v);
}

// SAFETY: caller guarantees the same buffer validity, length, non-aliasing,
// and scan-range preconditions as `aom_quantize_b_adaptive_helper_c`.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_adaptive_helper_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    _is: *const i16,
    qm: *const qm_val_t,
    iqm: *const qm_val_t,
    ls: i32,
) {
    if n <= 0 {
        return e.write(0);
    }
    let (n, k) = (n as usize, [z, r, q, qs, d].map(|p| [*p, *p.add(1)]));
    let o = (slm(qc.cast(), n), slm(dq.cast(), n));
    let qms = (
        (!qm.is_null()).then(|| sl(qm, n)),
        (!iqm.is_null()).then(|| sl(iqm, n)),
    );
    e.write(run_qb(
        sl(c, n),
        k,
        ls,
        o,
        (sl(s, n), None),
        qms,
        (true, true),
        |_, _, _, _, _, _, _| None,
    ));
}

// SAFETY: caller guarantees the same buffer validity, length, non-aliasing,
// and scan-range preconditions as `aom_quantize_b_helper_c`.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_helper_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
    qm: *const qm_val_t,
    iqm: *const qm_val_t,
    ls: i32,
) {
    if n <= 0 {
        return e.write(0);
    }
    let (n, k) = (n as usize, [z, r, q, qs, d].map(|p| [*p, *p.add(1)]));
    let o = (slm(qc.cast(), n), slm(dq.cast(), n));
    let sc = (sl(s, n), (!is.is_null()).then(|| sl(is, n)));
    let qms = (
        (!qm.is_null()).then(|| sl(qm, n)),
        (!iqm.is_null()).then(|| sl(iqm, n)),
    );
    let v = run_qb(
        sl(c, n),
        k,
        ls,
        o,
        sc,
        qms,
        (true, false),
        |cf, a, b, x, qc, dq, _| {
            #[cfg(target_arch = "x86_64")]
            if fp::avx2_enabled() {
                return Some(fp::highbd_quantize_b_qmatrix_avx2(
                    cf, a, b, x, qc, dq, k[0], k[1], k[2], k[3], k[4], ls,
                ));
            }
            #[cfg(target_arch = "aarch64")]
            if fp::neon_enabled() {
                return Some(fp::highbd_quantize_b_qmatrix_neon(
                    cf, a, b, x, qc, dq, k[0], k[1], k[2], k[3], k[4], ls,
                ));
            }
            let _ = (cf, a, b, x, qc, dq);
            None
        },
    );
    e.write(v);
}

// SAFETY: caller upholds `aom_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_adaptive_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_quantize_b_adaptive_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 0);
}

// SAFETY: caller upholds `aom_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_32x32_adaptive_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_quantize_b_adaptive_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 1);
}

// SAFETY: caller upholds `aom_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_64x64_adaptive_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_quantize_b_adaptive_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 2);
}

// SAFETY: caller upholds `aom_highbd_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_adaptive_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_highbd_quantize_b_adaptive_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 0);
}

// SAFETY: caller upholds `aom_highbd_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_32x32_adaptive_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_highbd_quantize_b_adaptive_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 1);
}

// SAFETY: caller upholds `aom_highbd_quantize_b_adaptive_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_64x64_adaptive_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_highbd_quantize_b_adaptive_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 2);
}

// SAFETY: caller upholds `aom_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_quantize_b_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 0);
}

// SAFETY: caller upholds `aom_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_32x32_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_quantize_b_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 1);
}

// SAFETY: caller upholds `aom_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_quantize_b_64x64_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_quantize_b_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 2);
}

// SAFETY: caller upholds `aom_highbd_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_highbd_quantize_b_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 0);
}

// SAFETY: caller upholds `aom_highbd_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_32x32_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_highbd_quantize_b_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 1);
}

// SAFETY: caller upholds `aom_highbd_quantize_b_helper_c`'s buffer contract.
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_64x64_c(
    c: *const tran_low_t,
    n: isize,
    z: *const i16,
    r: *const i16,
    q: *const i16,
    qs: *const i16,
    qc: *mut tran_low_t,
    dq: *mut tran_low_t,
    d: *const i16,
    e: *mut u16,
    s: *const i16,
    is: *const i16,
) {
    aom_highbd_quantize_b_helper_c(c, n, z, r, q, qs, qc, dq, d, e, s, is, NQ, NQ, 2);
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn quantize_uninit_outputs_and_zero_coeffs_under_miri() {
        let coeff: [tran_low_t; 4] = [120, -45, 0, 12];
        let zbin = [10i16, 12];
        let round = [8i16, 8];
        let quant = [1000i16, 900];
        let qshift = [4096i16, 4096];
        let dequant = [16i16, 20];
        let scan = [0i16, 1, 2, 3];
        let iscan = [0i16, 1, 2, 3];
        let qm: [qm_val_t; 4] = [1 << AOM_QM_BITS; 4];

        let mut eob = MaybeUninit::<u16>::uninit();
        // Zero / negative n_coeffs writes 0 without reading coeff.
        unsafe {
            aom_quantize_b_helper_c(
                null(),
                0,
                zbin.as_ptr(),
                round.as_ptr(),
                quant.as_ptr(),
                qshift.as_ptr(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                dequant.as_ptr(),
                eob.as_mut_ptr(),
                null(),
                null(),
                NQ,
                NQ,
                0,
            );
            assert_eq!(eob.assume_init(), 0);
        }

        for &(adaptive, highbd, with_qm) in &[
            (false, false, false),
            (false, false, true),
            (true, false, false),
            (false, true, false),
            (false, true, true),
            (true, true, true),
        ] {
            let mut qc = [MaybeUninit::<tran_low_t>::uninit(); 4];
            let mut dqc = [MaybeUninit::<tran_low_t>::uninit(); 4];
            let mut eob = MaybeUninit::<u16>::uninit();
            let qm_p = if with_qm { qm.as_ptr() } else { null() };
            unsafe {
                match (adaptive, highbd) {
                    (false, false) => aom_quantize_b_helper_c(
                        coeff.as_ptr(),
                        4,
                        zbin.as_ptr(),
                        round.as_ptr(),
                        quant.as_ptr(),
                        qshift.as_ptr(),
                        qc.as_mut_ptr().cast(),
                        dqc.as_mut_ptr().cast(),
                        dequant.as_ptr(),
                        eob.as_mut_ptr(),
                        scan.as_ptr(),
                        iscan.as_ptr(),
                        qm_p,
                        qm_p,
                        0,
                    ),
                    (true, false) => aom_quantize_b_adaptive_helper_c(
                        coeff.as_ptr(),
                        4,
                        zbin.as_ptr(),
                        round.as_ptr(),
                        quant.as_ptr(),
                        qshift.as_ptr(),
                        qc.as_mut_ptr().cast(),
                        dqc.as_mut_ptr().cast(),
                        dequant.as_ptr(),
                        eob.as_mut_ptr(),
                        scan.as_ptr(),
                        iscan.as_ptr(),
                        qm_p,
                        qm_p,
                        0,
                    ),
                    (false, true) => aom_highbd_quantize_b_helper_c(
                        coeff.as_ptr(),
                        4,
                        zbin.as_ptr(),
                        round.as_ptr(),
                        quant.as_ptr(),
                        qshift.as_ptr(),
                        qc.as_mut_ptr().cast(),
                        dqc.as_mut_ptr().cast(),
                        dequant.as_ptr(),
                        eob.as_mut_ptr(),
                        scan.as_ptr(),
                        iscan.as_ptr(),
                        qm_p,
                        qm_p,
                        0,
                    ),
                    (true, true) => aom_highbd_quantize_b_adaptive_helper_c(
                        coeff.as_ptr(),
                        4,
                        zbin.as_ptr(),
                        round.as_ptr(),
                        quant.as_ptr(),
                        qshift.as_ptr(),
                        qc.as_mut_ptr().cast(),
                        dqc.as_mut_ptr().cast(),
                        dequant.as_ptr(),
                        eob.as_mut_ptr(),
                        scan.as_ptr(),
                        iscan.as_ptr(),
                        qm_p,
                        qm_p,
                        0,
                    ),
                }
                let e = eob.assume_init();
                assert!(e >= 1 && e <= 4);
                let q0 = qc[0].assume_init();
                let dq0 = dqc[0].assume_init();
                assert!(q0 > 0);
                assert!(dq0 > 0);
                assert_eq!(qc[2].assume_init(), 0);
                assert_eq!(dqc[2].assume_init(), 0);
            }
        }
    }
}
