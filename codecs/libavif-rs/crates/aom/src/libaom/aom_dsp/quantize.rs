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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::memset;

#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_quantize_b_adaptive_helper_c"
)]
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
    iscan: *const i16,
    qm_ptr: *const qm_val_t,
    iqm_ptr: *const qm_val_t,
    log_scale: i32,
) {
    let zbins: [i32; 2] = [
        *zbin_ptr.offset(0) as i32 + (1 << log_scale >> 1) >> log_scale,
        *zbin_ptr.offset(1) as i32 + (1 << log_scale >> 1) >> log_scale,
    ];
    let nzbins: [i32; 2] = [zbins[0] * -1, zbins[1] * -1];
    let mut i: i32 = 0;
    let mut non_zero_count: i32 = n_coeffs as i32;
    let mut eob: i32 = -1;
    memset(
        qcoeff_ptr as *mut core::ffi::c_void,
        0,
        (n_coeffs as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    );
    memset(
        dqcoeff_ptr as *mut core::ffi::c_void,
        0,
        (n_coeffs as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    );
    let mut prescan_add: [i32; 2] = [0; 2];
    i = 0;
    while i < 2 {
        prescan_add[i as usize] = *dequant_ptr.offset(i as isize) as i32 * 325 + (1 << 7 >> 1) >> 7;
        i += 1;
    }
    i = n_coeffs as i32 - 1;
    while i >= 0 {
        let rc: i32 = *scan.offset(i as isize) as i32;
        let wt: qm_val_t = (if !qm_ptr.is_null() {
            *qm_ptr.offset(rc as isize) as i32
        } else {
            1 << AOM_QM_BITS
        }) as qm_val_t;
        let coeff: i32 = *coeff_ptr.offset(rc as isize) * wt as i32;
        let prescan_add_val: i32 = prescan_add[(rc != 0) as i32 as usize];
        if !(coeff < zbins[(rc != 0) as i32 as usize] * (1 << AOM_QM_BITS) + prescan_add_val
            && coeff > nzbins[(rc != 0) as i32 as usize] * (1 << AOM_QM_BITS) - prescan_add_val)
        {
            break;
        }
        non_zero_count -= 1;
        i -= 1;
    }
    let mut first: i32 = -1;
    i = 0;
    while i < non_zero_count {
        let rc_0: i32 = *scan.offset(i as isize) as i32;
        let coeff_0: i32 = *coeff_ptr.offset(rc_0 as isize);
        let coeff_sign: i32 = if coeff_0 < 0 { -1 } else { 0 };
        let abs_coeff: i32 = (coeff_0 ^ coeff_sign) - coeff_sign;
        let mut tmp32: i32 = 0;
        let wt_0: qm_val_t = (if !qm_ptr.is_null() {
            *qm_ptr.offset(rc_0 as isize) as i32
        } else {
            1 << AOM_QM_BITS
        }) as qm_val_t;
        if abs_coeff * wt_0 as i32 >= zbins[(rc_0 != 0) as i32 as usize] << AOM_QM_BITS {
            let mut tmp: i64 = clamp(
                abs_coeff
                    + (*round_ptr.offset((rc_0 != 0) as i32 as isize) as i32
                        + (1 << log_scale >> 1)
                        >> log_scale),
                i16::MIN as i32,
                i16::MAX as i32,
            ) as i64;
            tmp *= wt_0 as i64;
            tmp32 = (((tmp * *quant_ptr.offset((rc_0 != 0) as i32 as isize) as i64 >> 16) + tmp)
                * *quant_shift_ptr.offset((rc_0 != 0) as i32 as isize) as i64
                >> 16 - log_scale + AOM_QM_BITS) as i32;
            *qcoeff_ptr.offset(rc_0 as isize) = ((tmp32 ^ coeff_sign) - coeff_sign) as tran_low_t;
            let iwt: i32 = if !iqm_ptr.is_null() {
                *iqm_ptr.offset(rc_0 as isize) as i32
            } else {
                1 << AOM_QM_BITS
            };
            let dequant: i32 = *dequant_ptr.offset((rc_0 != 0) as i32 as isize) as i32 * iwt
                + (1 << AOM_QM_BITS - 1)
                >> AOM_QM_BITS;
            let abs_dqcoeff: tran_low_t = tmp32 as tran_low_t * dequant as tran_low_t >> log_scale;
            *dqcoeff_ptr.offset(rc_0 as isize) =
                (abs_dqcoeff ^ coeff_sign as tran_low_t) - coeff_sign as tran_low_t;
            if tmp32 != 0 {
                eob = i;
                if first == -1 {
                    first = i;
                }
            }
        }
        i += 1;
    }
    if eob >= 0 && first == eob {
        let rc_1: i32 = *scan.offset(eob as isize) as i32;
        if *qcoeff_ptr.offset(rc_1 as isize) == 1 as tran_low_t
            || *qcoeff_ptr.offset(rc_1 as isize) == -(1 as tran_low_t)
        {
            let wt_1: qm_val_t = (if !qm_ptr.is_null() {
                *qm_ptr.offset(rc_1 as isize) as i32
            } else {
                1 << AOM_QM_BITS
            }) as qm_val_t;
            let coeff_1: i32 = *coeff_ptr.offset(rc_1 as isize) * wt_1 as i32;
            let factor: i32 = EOB_FACTOR + SKIP_EOB_FACTOR_ADJUST;
            let prescan_add_val_0: i32 =
                *dequant_ptr.offset((rc_1 != 0) as i32 as isize) as i32 * factor + (1 << 7 >> 1)
                    >> 7;
            if coeff_1 < zbins[(rc_1 != 0) as i32 as usize] * (1 << AOM_QM_BITS) + prescan_add_val_0
                && coeff_1
                    > nzbins[(rc_1 != 0) as i32 as usize] * (1 << AOM_QM_BITS) - prescan_add_val_0
            {
                *qcoeff_ptr.offset(rc_1 as isize) = 0 as tran_low_t;
                *dqcoeff_ptr.offset(rc_1 as isize) = 0 as tran_low_t;
                eob = -1;
            }
        }
    }
    *eob_ptr = (eob + 1) as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_quantize_b_helper_c"
)]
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
    if !qm_ptr.is_null() && !iqm_ptr.is_null() && !iscan.is_null() && n_coeffs > 0 {
        let n = n_coeffs as usize;
        let coeff = core::slice::from_raw_parts(coeff_ptr, n);
        let qm = core::slice::from_raw_parts(qm_ptr, n);
        let iqm = core::slice::from_raw_parts(iqm_ptr, n);
        let iscan_s = core::slice::from_raw_parts(iscan, n);
        let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
        let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
        let zbin = [*zbin_ptr.offset(0), *zbin_ptr.offset(1)];
        let round = [*round_ptr.offset(0), *round_ptr.offset(1)];
        let quant = [*quant_ptr.offset(0), *quant_ptr.offset(1)];
        let quant_shift = [*quant_shift_ptr.offset(0), *quant_shift_ptr.offset(1)];
        let dequant = [*dequant_ptr.offset(0), *dequant_ptr.offset(1)];
        #[cfg(target_arch = "x86_64")]
        let eob = if crate::fast_paths::avx2_enabled() {
            crate::fast_paths::quantize_b_qmatrix_avx2(
                coeff,
                qm,
                iqm,
                iscan_s,
                qcoeff,
                dqcoeff,
                zbin,
                round,
                quant,
                quant_shift,
                dequant,
                log_scale,
            )
        } else {
            crate::fast_paths::quantize_b_qmatrix(
                coeff,
                qm,
                iqm,
                iscan_s,
                qcoeff,
                dqcoeff,
                zbin,
                round,
                quant,
                quant_shift,
                dequant,
                log_scale,
            )
        };
        #[cfg(target_arch = "aarch64")]
        let eob = if crate::fast_paths::neon_enabled() {
            crate::fast_paths::quantize_b_qmatrix_neon(
                coeff,
                qm,
                iqm,
                iscan_s,
                qcoeff,
                dqcoeff,
                zbin,
                round,
                quant,
                quant_shift,
                dequant,
                log_scale,
            )
        } else {
            crate::fast_paths::quantize_b_qmatrix(
                coeff,
                qm,
                iqm,
                iscan_s,
                qcoeff,
                dqcoeff,
                zbin,
                round,
                quant,
                quant_shift,
                dequant,
                log_scale,
            )
        };
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let eob = crate::fast_paths::quantize_b_qmatrix(
            coeff,
            qm,
            iqm,
            iscan_s,
            qcoeff,
            dqcoeff,
            zbin,
            round,
            quant,
            quant_shift,
            dequant,
            log_scale,
        );
        *eob_ptr = eob;
        return;
    }
    let zbins: [i32; 2] = [
        *zbin_ptr.offset(0) as i32 + (1 << log_scale >> 1) >> log_scale,
        *zbin_ptr.offset(1) as i32 + (1 << log_scale >> 1) >> log_scale,
    ];
    let nzbins: [i32; 2] = [zbins[0] * -1, zbins[1] * -1];
    let mut i: i32 = 0;
    let mut non_zero_count: i32 = n_coeffs as i32;
    let mut eob: i32 = -1;
    memset(
        qcoeff_ptr as *mut core::ffi::c_void,
        0,
        (n_coeffs as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    );
    memset(
        dqcoeff_ptr as *mut core::ffi::c_void,
        0,
        (n_coeffs as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    );
    i = n_coeffs as i32 - 1;
    while i >= 0 {
        let rc: i32 = *scan.offset(i as isize) as i32;
        let wt: qm_val_t = (if !qm_ptr.is_null() {
            *qm_ptr.offset(rc as isize) as i32
        } else {
            1 << AOM_QM_BITS
        }) as qm_val_t;
        let coeff: i32 = *coeff_ptr.offset(rc as isize) * wt as i32;
        if !(coeff < zbins[(rc != 0) as i32 as usize] * (1 << AOM_QM_BITS)
            && coeff > nzbins[(rc != 0) as i32 as usize] * (1 << AOM_QM_BITS))
        {
            break;
        }
        non_zero_count -= 1;
        i -= 1;
    }
    i = 0;
    while i < non_zero_count {
        let rc_0: i32 = *scan.offset(i as isize) as i32;
        let coeff_0: i32 = *coeff_ptr.offset(rc_0 as isize);
        let coeff_sign: i32 = if coeff_0 < 0 { -1 } else { 0 };
        let abs_coeff: i32 = (coeff_0 ^ coeff_sign) - coeff_sign;
        let mut tmp32: i32 = 0;
        let wt_0: qm_val_t = (if !qm_ptr.is_null() {
            *qm_ptr.offset(rc_0 as isize) as i32
        } else {
            1 << AOM_QM_BITS
        }) as qm_val_t;
        if abs_coeff * wt_0 as i32 >= zbins[(rc_0 != 0) as i32 as usize] << AOM_QM_BITS {
            let mut tmp: i64 = clamp(
                abs_coeff
                    + (*round_ptr.offset((rc_0 != 0) as i32 as isize) as i32
                        + (1 << log_scale >> 1)
                        >> log_scale),
                i16::MIN as i32,
                i16::MAX as i32,
            ) as i64;
            tmp *= wt_0 as i64;
            tmp32 = (((tmp * *quant_ptr.offset((rc_0 != 0) as i32 as isize) as i64 >> 16) + tmp)
                * *quant_shift_ptr.offset((rc_0 != 0) as i32 as isize) as i64
                >> 16 - log_scale + AOM_QM_BITS) as i32;
            *qcoeff_ptr.offset(rc_0 as isize) = ((tmp32 ^ coeff_sign) - coeff_sign) as tran_low_t;
            let iwt: i32 = if !iqm_ptr.is_null() {
                *iqm_ptr.offset(rc_0 as isize) as i32
            } else {
                1 << AOM_QM_BITS
            };
            let dequant: i32 = *dequant_ptr.offset((rc_0 != 0) as i32 as isize) as i32 * iwt
                + (1 << AOM_QM_BITS - 1)
                >> AOM_QM_BITS;
            let abs_dqcoeff: tran_low_t = tmp32 as tran_low_t * dequant as tran_low_t >> log_scale;
            *dqcoeff_ptr.offset(rc_0 as isize) =
                (abs_dqcoeff ^ coeff_sign as tran_low_t) - coeff_sign as tran_low_t;
            if tmp32 != 0 {
                eob = i;
            }
        }
        i += 1;
    }
    *eob_ptr = (eob + 1) as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_adaptive_helper_c"
)]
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
    iscan: *const i16,
    qm_ptr: *const qm_val_t,
    iqm_ptr: *const qm_val_t,
    log_scale: i32,
) {
    let zbins: [i32; 2] = [
        *zbin_ptr.offset(0) as i32 + (1 << log_scale >> 1) >> log_scale,
        *zbin_ptr.offset(1) as i32 + (1 << log_scale >> 1) >> log_scale,
    ];
    let nzbins: [i32; 2] = [zbins[0] * -1, zbins[1] * -1];
    let mut i: i32 = 0;
    let mut non_zero_count: i32 = n_coeffs as i32;
    let mut eob: i32 = -1;
    memset(
        qcoeff_ptr as *mut core::ffi::c_void,
        0,
        (n_coeffs as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    );
    memset(
        dqcoeff_ptr as *mut core::ffi::c_void,
        0,
        (n_coeffs as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    );
    let mut prescan_add: [i32; 2] = [0; 2];
    i = 0;
    while i < 2 {
        prescan_add[i as usize] = *dequant_ptr.offset(i as isize) as i32 * 325 + (1 << 7 >> 1) >> 7;
        i += 1;
    }
    i = n_coeffs as i32 - 1;
    while i >= 0 {
        let rc: i32 = *scan.offset(i as isize) as i32;
        let wt: qm_val_t = (if !qm_ptr.is_null() {
            *qm_ptr.offset(rc as isize) as i32
        } else {
            1 << AOM_QM_BITS
        }) as qm_val_t;
        let coeff: i32 = *coeff_ptr.offset(rc as isize) * wt as i32;
        let prescan_add_val: i32 = prescan_add[(rc != 0) as i32 as usize];
        if !(coeff < zbins[(rc != 0) as i32 as usize] * (1 << AOM_QM_BITS) + prescan_add_val
            && coeff > nzbins[(rc != 0) as i32 as usize] * (1 << AOM_QM_BITS) - prescan_add_val)
        {
            break;
        }
        non_zero_count -= 1;
        i -= 1;
    }
    let mut first: i32 = -1;
    i = 0;
    while i < non_zero_count {
        let rc_0: i32 = *scan.offset(i as isize) as i32;
        let coeff_0: i32 = *coeff_ptr.offset(rc_0 as isize);
        let coeff_sign: i32 = if coeff_0 < 0 { -1 } else { 0 };
        let wt_0: qm_val_t = (if !qm_ptr.is_null() {
            *qm_ptr.offset(rc_0 as isize) as i32
        } else {
            1 << AOM_QM_BITS
        }) as qm_val_t;
        let abs_coeff: i32 = (coeff_0 ^ coeff_sign) - coeff_sign;
        if abs_coeff * wt_0 as i32 >= zbins[(rc_0 != 0) as i32 as usize] << AOM_QM_BITS {
            let tmp1: i64 = (abs_coeff
                + (*round_ptr.offset((rc_0 != 0) as i32 as isize) as i32 + (1 << log_scale >> 1)
                    >> log_scale)) as i64;
            let tmpw: i64 = tmp1 * wt_0 as i64;
            let tmp2: i64 =
                (tmpw * *quant_ptr.offset((rc_0 != 0) as i32 as isize) as i64 >> 16) + tmpw;
            let abs_qcoeff: i32 = (tmp2
                * *quant_shift_ptr.offset((rc_0 != 0) as i32 as isize) as i64
                >> 16 - log_scale + AOM_QM_BITS) as i32;
            *qcoeff_ptr.offset(rc_0 as isize) =
                ((abs_qcoeff ^ coeff_sign) - coeff_sign) as tran_low_t;
            let iwt: qm_val_t = (if !iqm_ptr.is_null() {
                *iqm_ptr.offset(rc_0 as isize) as i32
            } else {
                1 << AOM_QM_BITS
            }) as qm_val_t;
            let dequant: i32 = *dequant_ptr.offset((rc_0 != 0) as i32 as isize) as i32 * iwt as i32
                + (1 << AOM_QM_BITS - 1)
                >> AOM_QM_BITS;
            let abs_dqcoeff: tran_low_t =
                abs_qcoeff as tran_low_t * dequant as tran_low_t >> log_scale;
            *dqcoeff_ptr.offset(rc_0 as isize) =
                (abs_dqcoeff ^ coeff_sign as tran_low_t) - coeff_sign as tran_low_t;
            if abs_qcoeff != 0 {
                eob = i;
                if first == -1 {
                    first = eob;
                }
            }
        }
        i += 1;
    }
    if eob >= 0 && first == eob {
        let rc_1: i32 = *scan.offset(eob as isize) as i32;
        if *qcoeff_ptr.offset(rc_1 as isize) == 1 as tran_low_t
            || *qcoeff_ptr.offset(rc_1 as isize) == -(1 as tran_low_t)
        {
            let wt_1: qm_val_t = (if !qm_ptr.is_null() {
                *qm_ptr.offset(rc_1 as isize) as i32
            } else {
                1 << AOM_QM_BITS
            }) as qm_val_t;
            let coeff_1: i32 = *coeff_ptr.offset(rc_1 as isize) * wt_1 as i32;
            let factor: i32 = EOB_FACTOR + SKIP_EOB_FACTOR_ADJUST;
            let prescan_add_val_0: i32 =
                *dequant_ptr.offset((rc_1 != 0) as i32 as isize) as i32 * factor + (1 << 7 >> 1)
                    >> 7;
            if coeff_1 < zbins[(rc_1 != 0) as i32 as usize] * (1 << AOM_QM_BITS) + prescan_add_val_0
                && coeff_1
                    > nzbins[(rc_1 != 0) as i32 as usize] * (1 << AOM_QM_BITS) - prescan_add_val_0
            {
                *qcoeff_ptr.offset(rc_1 as isize) = 0 as tran_low_t;
                *dqcoeff_ptr.offset(rc_1 as isize) = 0 as tran_low_t;
                eob = -1;
            }
        }
    }
    *eob_ptr = (eob + 1) as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_helper_c"
)]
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
    if !qm_ptr.is_null() && !iqm_ptr.is_null() && !iscan.is_null() && n_coeffs > 0 {
        let n = n_coeffs as usize;
        let coeff = core::slice::from_raw_parts(coeff_ptr, n);
        let qm = core::slice::from_raw_parts(qm_ptr, n);
        let iqm = core::slice::from_raw_parts(iqm_ptr, n);
        let iscan_s = core::slice::from_raw_parts(iscan, n);
        let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
        let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
        let zbin = [*zbin_ptr.offset(0), *zbin_ptr.offset(1)];
        let round = [*round_ptr.offset(0), *round_ptr.offset(1)];
        let quant = [*quant_ptr.offset(0), *quant_ptr.offset(1)];
        let quant_shift = [*quant_shift_ptr.offset(0), *quant_shift_ptr.offset(1)];
        let dequant = [*dequant_ptr.offset(0), *dequant_ptr.offset(1)];
        #[cfg(target_arch = "x86_64")]
        let eob = if crate::fast_paths::avx2_enabled() {
            crate::fast_paths::highbd_quantize_b_qmatrix_avx2(
                coeff,
                qm,
                iqm,
                iscan_s,
                qcoeff,
                dqcoeff,
                zbin,
                round,
                quant,
                quant_shift,
                dequant,
                log_scale,
            )
        } else {
            crate::fast_paths::highbd_quantize_b_qmatrix(
                coeff,
                qm,
                iqm,
                iscan_s,
                qcoeff,
                dqcoeff,
                zbin,
                round,
                quant,
                quant_shift,
                dequant,
                log_scale,
            )
        };
        #[cfg(target_arch = "aarch64")]
        let eob = if crate::fast_paths::neon_enabled() {
            crate::fast_paths::highbd_quantize_b_qmatrix_neon(
                coeff,
                qm,
                iqm,
                iscan_s,
                qcoeff,
                dqcoeff,
                zbin,
                round,
                quant,
                quant_shift,
                dequant,
                log_scale,
            )
        } else {
            crate::fast_paths::highbd_quantize_b_qmatrix(
                coeff,
                qm,
                iqm,
                iscan_s,
                qcoeff,
                dqcoeff,
                zbin,
                round,
                quant,
                quant_shift,
                dequant,
                log_scale,
            )
        };
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let eob = crate::fast_paths::highbd_quantize_b_qmatrix(
            coeff,
            qm,
            iqm,
            iscan_s,
            qcoeff,
            dqcoeff,
            zbin,
            round,
            quant,
            quant_shift,
            dequant,
            log_scale,
        );
        *eob_ptr = eob;
        return;
    }
    let mut i: i32 = 0;
    let mut eob: i32 = -1;
    let zbins: [i32; 2] = [
        *zbin_ptr.offset(0) as i32 + (1 << log_scale >> 1) >> log_scale,
        *zbin_ptr.offset(1) as i32 + (1 << log_scale >> 1) >> log_scale,
    ];
    let nzbins: [i32; 2] = [zbins[0] * -1, zbins[1] * -1];
    let mut dequant: i32 = 0;
    let mut idx_arr: [i32; 4096] = [0; 4096];
    let mut idx: i32 = 0;
    memset(
        qcoeff_ptr as *mut core::ffi::c_void,
        0,
        (n_coeffs as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    );
    memset(
        dqcoeff_ptr as *mut core::ffi::c_void,
        0,
        (n_coeffs as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    );
    i = 0;
    while (i as isize) < n_coeffs {
        let rc: i32 = *scan.offset(i as isize) as i32;
        let wt: qm_val_t = (if !qm_ptr.is_null() {
            *qm_ptr.offset(rc as isize) as i32
        } else {
            1 << AOM_QM_BITS
        }) as qm_val_t;
        let coeff: i32 = *coeff_ptr.offset(rc as isize) * wt as i32;
        if coeff >= zbins[(rc != 0) as i32 as usize] * (1 << AOM_QM_BITS)
            || coeff <= nzbins[(rc != 0) as i32 as usize] * (1 << AOM_QM_BITS)
        {
            let fresh0 = idx;
            idx = idx + 1;
            idx_arr[fresh0 as usize] = i;
        }
        i += 1;
    }
    i = 0;
    while i < idx {
        let rc_0: i32 = *scan.offset(idx_arr[i as usize] as isize) as i32;
        let coeff_0: i32 = *coeff_ptr.offset(rc_0 as isize);
        let coeff_sign: i32 = if coeff_0 < 0 { -1 } else { 0 };
        let wt_0: qm_val_t = (if !qm_ptr.is_null() {
            *qm_ptr.offset(rc_0 as isize) as i32
        } else {
            1 << AOM_QM_BITS
        }) as qm_val_t;
        let iwt: qm_val_t = (if !iqm_ptr.is_null() {
            *iqm_ptr.offset(rc_0 as isize) as i32
        } else {
            1 << AOM_QM_BITS
        }) as qm_val_t;
        let abs_coeff: i32 = (coeff_0 ^ coeff_sign) - coeff_sign;
        let tmp1: i64 = (abs_coeff
            + (*round_ptr.offset((rc_0 != 0) as i32 as isize) as i32 + (1 << log_scale >> 1)
                >> log_scale)) as i64;
        let tmpw: i64 = tmp1 * wt_0 as i64;
        let tmp2: i64 = (tmpw * *quant_ptr.offset((rc_0 != 0) as i32 as isize) as i64 >> 16) + tmpw;
        let abs_qcoeff: i32 = (tmp2 * *quant_shift_ptr.offset((rc_0 != 0) as i32 as isize) as i64
            >> 16 - log_scale + AOM_QM_BITS) as i32;
        *qcoeff_ptr.offset(rc_0 as isize) = ((abs_qcoeff ^ coeff_sign) - coeff_sign) as tran_low_t;
        dequant = *dequant_ptr.offset((rc_0 != 0) as i32 as isize) as i32 * iwt as i32
            + (1 << AOM_QM_BITS - 1)
            >> AOM_QM_BITS;
        let abs_dqcoeff: tran_low_t = abs_qcoeff as tran_low_t * dequant as tran_low_t >> log_scale;
        *dqcoeff_ptr.offset(rc_0 as isize) =
            (abs_dqcoeff ^ coeff_sign as tran_low_t) - coeff_sign as tran_low_t;
        if abs_qcoeff != 0 {
            eob = idx_arr[i as usize];
        }
        i += 1;
    }
    *eob_ptr = (eob + 1) as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_quantize_b_adaptive_c"
)]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        0,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_quantize_b_32x32_adaptive_c"
)]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_quantize_b_64x64_adaptive_c"
)]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        2,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_adaptive_c"
)]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        0,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_32x32_adaptive_c"
)]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_64x64_adaptive_c"
)]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        2,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_quantize_b_c")]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        0,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_quantize_b_32x32_c"
)]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_quantize_b_64x64_c"
)]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        2,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_c"
)]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        0,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_32x32_c"
)]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_64x64_c"
)]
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
        0 as *const qm_val_t,
        0 as *const qm_val_t,
        2,
    );
}
