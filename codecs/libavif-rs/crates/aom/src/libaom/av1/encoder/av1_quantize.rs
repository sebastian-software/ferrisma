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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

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
use crate::av1::common::av1_rtcd::{
    av1_highbd_quantize_fp, av1_quantize_fp, av1_quantize_fp_32x32, av1_quantize_fp_64x64,
};
use crate::av1::common::quant_common::{
    av1_ac_quant_QTX, av1_dc_quant_QTX, av1_get_qindex, av1_use_qmatrix,
};
use crate::av1::encoder::rd::{av1_compute_rd_mult, av1_set_sad_per_bit};
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::{memcpy, memset};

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
#[inline]
extern "C-unwind" fn clamp64(value: i64, low: i64, high: i64) -> i64 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
#[inline]
unsafe extern "C-unwind" fn segfeature_active(
    seg: *const segmentation,
    segment_id: u8,
    feature_id: SEG_LVL_FEATURES,
) -> i32 {
    return ((*seg).enabled as i32 != 0
        && (*seg).feature_mask[segment_id as usize] & (1 << feature_id as i32) as u32 != 0)
        as i32;
}
#[inline]
extern "C-unwind" fn aom_get_qmlevel(qindex: i32, first: i32, last: i32) -> i32 {
    return first + qindex * (last + 1 - first) / QINDEX_RANGE;
}
#[inline]
extern "C-unwind" fn aom_get_qmlevel_allintra(qindex: i32, first: i32, last: i32) -> i32 {
    let mut qm_level: i32 = 0;
    if qindex <= 40 {
        qm_level = 10;
    } else if qindex <= 100 {
        qm_level = 9;
    } else if qindex <= 160 {
        qm_level = 8;
    } else if qindex <= 200 {
        qm_level = 7;
    } else if qindex <= 220 {
        qm_level = 6;
    } else if qindex <= 240 {
        qm_level = 5;
    } else {
        qm_level = 4;
    }
    return clamp(qm_level, first, last);
}
#[inline]
extern "C-unwind" fn aom_get_qmlevel_luma_ssimulacra2(qindex: i32, first: i32, last: i32) -> i32 {
    let mut qm_level: i32 = 0;
    if qindex <= 40 {
        qm_level = 10;
    } else if qindex <= 60 {
        qm_level = 9;
    } else if qindex <= 90 {
        qm_level = 8;
    } else if qindex <= 120 {
        qm_level = 7;
    } else if qindex <= 130 {
        qm_level = 6;
    } else if qindex <= 140 {
        qm_level = 5;
    } else if qindex <= 160 {
        qm_level = 4;
    } else if qindex <= 200 {
        qm_level = 3;
    } else {
        qm_level = 2;
    }
    return clamp(qm_level, first, last);
}
#[inline]
extern "C-unwind" fn aom_get_qmlevel_444_chroma(qindex: i32, first: i32, last: i32) -> i32 {
    let mut chroma_qm_level: i32 = 0;
    if qindex <= 12 {
        chroma_qm_level = 10;
    } else if qindex <= 24 {
        chroma_qm_level = 9;
    } else if qindex <= 32 {
        chroma_qm_level = 8;
    } else if qindex <= 36 {
        chroma_qm_level = 7;
    } else if qindex <= 44 {
        chroma_qm_level = 6;
    } else if qindex <= 48 {
        chroma_qm_level = 5;
    } else if qindex <= 56 {
        chroma_qm_level = 4;
    } else if qindex <= 88 {
        chroma_qm_level = 3;
    } else {
        chroma_qm_level = 2;
    }
    return clamp(chroma_qm_level, first, last);
}
#[inline]
unsafe extern "C-unwind" fn av1_set_error_per_bit(errorperbit: *mut i32, rdmult: i32) {
    *errorperbit = if rdmult >> 6 > 1 { rdmult >> 6 } else { 1 };
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage(cpi: *const AV1_COMP) -> i32 {
    return (is_stat_consumption_stage_twopass(cpi) != 0
        || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32
            && (*(*cpi).ppi).lap_enabled != 0
            && (*cpi).oxcf.mode as i32 != REALTIME as i32) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_quantize_skip")]
pub unsafe extern "C-unwind" fn av1_quantize_skip(
    n_coeffs: isize,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    eob_ptr: *mut u16,
) {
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
    *eob_ptr = 0 as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_quantize_fp_no_qmatrix"
)]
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
    memset(
        qcoeff_ptr as *mut core::ffi::c_void,
        0,
        (coeff_count as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    );
    memset(
        dqcoeff_ptr as *mut core::ffi::c_void,
        0,
        (coeff_count as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    );
    let rounding: [i32; 2] = [
        *round_ptr.offset(0) as i32 + (1 << log_scale >> 1) >> log_scale,
        *round_ptr.offset(1) as i32 + (1 << log_scale >> 1) >> log_scale,
    ];
    let mut eob: i32 = 0;
    let mut i: i32 = 0;
    while i < coeff_count {
        let rc: i32 = *scan.offset(i as isize) as i32;
        let thresh: i32 = *dequant_ptr.offset((rc != 0) as i32 as isize) as i32;
        let coeff: i32 = *coeff_ptr.offset(rc as isize);
        let coeff_sign: i32 = if coeff < 0 { -1 } else { 0 };
        let mut abs_coeff: i64 = ((coeff ^ coeff_sign) - coeff_sign) as i64;
        let mut tmp32: i32 = 0;
        if abs_coeff << 1 + log_scale >= thresh as i64 {
            abs_coeff = clamp64(
                abs_coeff + rounding[(rc != 0) as i32 as usize] as i64,
                (i16::MIN as i32) as i64,
                (i16::MAX as i32) as i64,
            );
            tmp32 = (abs_coeff * *quant_ptr.offset((rc != 0) as i32 as isize) as i64
                >> 16 - log_scale) as i32;
            if tmp32 != 0 {
                *qcoeff_ptr.offset(rc as isize) = ((tmp32 ^ coeff_sign) - coeff_sign) as tran_low_t;
                let abs_dqcoeff: tran_low_t = tmp32 as tran_low_t
                    * *dequant_ptr.offset((rc != 0) as i32 as isize) as tran_low_t
                    >> log_scale;
                *dqcoeff_ptr.offset(rc as isize) =
                    (abs_dqcoeff ^ coeff_sign as tran_low_t) - coeff_sign as tran_low_t;
            }
        }
        if tmp32 != 0 {
            eob = i + 1;
        }
        i += 1;
    }
    return eob;
}
unsafe extern "C-unwind" fn quantize_fp_helper_c(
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
        let round = [*round_ptr.offset(0), *round_ptr.offset(1)];
        let quant = [*quant_ptr.offset(0), *quant_ptr.offset(1)];
        let dequant = [*dequant_ptr.offset(0), *dequant_ptr.offset(1)];
        #[cfg(target_arch = "x86_64")]
        let eob = if crate::fast_paths::avx2_enabled() {
            crate::fast_paths::quantize_fp_qmatrix_avx2(
                coeff, qm, iqm, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
            )
        } else {
            crate::fast_paths::quantize_fp_qmatrix(
                coeff, qm, iqm, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
            )
        };
        #[cfg(target_arch = "aarch64")]
        let eob = if crate::fast_paths::neon_enabled() {
            crate::fast_paths::quantize_fp_qmatrix_neon(
                coeff, qm, iqm, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
            )
        } else {
            crate::fast_paths::quantize_fp_qmatrix(
                coeff, qm, iqm, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
            )
        };
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let eob = crate::fast_paths::quantize_fp_qmatrix(
            coeff, qm, iqm, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
        );
        *eob_ptr = eob;
        return;
    }
    let mut i: i32 = 0;
    let mut eob: i32 = -1;
    let rounding: [i32; 2] = [
        *round_ptr.offset(0) as i32 + (1 << log_scale >> 1) >> log_scale,
        *round_ptr.offset(1) as i32 + (1 << log_scale >> 1) >> log_scale,
    ];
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
    if qm_ptr.is_null() && iqm_ptr.is_null() {
        *eob_ptr = av1_quantize_fp_no_qmatrix(
            quant_ptr as *const i16,
            dequant_ptr as *const i16,
            round_ptr as *const i16,
            log_scale,
            scan,
            n_coeffs as i32,
            coeff_ptr,
            qcoeff_ptr,
            dqcoeff_ptr,
        ) as u16;
    } else {
        i = 0;
        while (i as isize) < n_coeffs {
            let rc: i32 = *scan.offset(i as isize) as i32;
            let coeff: i32 = *coeff_ptr.offset(rc as isize);
            let wt: qm_val_t = (if !qm_ptr.is_null() {
                *qm_ptr.offset(rc as isize) as i32
            } else {
                1 << AOM_QM_BITS
            }) as qm_val_t;
            let iwt: qm_val_t = (if !iqm_ptr.is_null() {
                *iqm_ptr.offset(rc as isize) as i32
            } else {
                1 << AOM_QM_BITS
            }) as qm_val_t;
            let dequant: i32 = *dequant_ptr.offset((rc != 0) as i32 as isize) as i32 * iwt as i32
                + (1 << AOM_QM_BITS - 1)
                >> AOM_QM_BITS;
            let coeff_sign: i32 = if coeff < 0 { -1 } else { 0 };
            let mut abs_coeff: i64 = ((coeff ^ coeff_sign) - coeff_sign) as i64;
            let mut tmp32: i32 = 0;
            if abs_coeff * wt as i64
                >= ((*dequant_ptr.offset((rc != 0) as i32 as isize) as i32)
                    << AOM_QM_BITS - (1 + log_scale)) as i64
            {
                abs_coeff += rounding[(rc != 0) as i32 as usize] as i64;
                abs_coeff = clamp64(
                    abs_coeff,
                    (i16::MIN as i32) as i64,
                    (i16::MAX as i32) as i64,
                );
                tmp32 =
                    (abs_coeff * wt as i64 * *quant_ptr.offset((rc != 0) as i32 as isize) as i64
                        >> 16 - log_scale + AOM_QM_BITS) as i32;
                *qcoeff_ptr.offset(rc as isize) = ((tmp32 ^ coeff_sign) - coeff_sign) as tran_low_t;
                let abs_dqcoeff: tran_low_t =
                    tmp32 as tran_low_t * dequant as tran_low_t >> log_scale;
                *dqcoeff_ptr.offset(rc as isize) =
                    (abs_dqcoeff ^ coeff_sign as tran_low_t) - coeff_sign as tran_low_t;
            }
            if tmp32 != 0 {
                eob = i;
            }
            i += 1;
        }
        *eob_ptr = (eob + 1) as u16;
    };
}
unsafe extern "C-unwind" fn highbd_quantize_fp_helper_c(
    coeff_ptr: *const tran_low_t,
    count: isize,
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
    if !qm_ptr.is_null() && !iqm_ptr.is_null() && !iscan.is_null() && count > 0 {
        let n = count as usize;
        let coeff = core::slice::from_raw_parts(coeff_ptr, n);
        let qm = core::slice::from_raw_parts(qm_ptr, n);
        let iqm = core::slice::from_raw_parts(iqm_ptr, n);
        let iscan_s = core::slice::from_raw_parts(iscan, n);
        let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast(), n);
        let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast(), n);
        let round = [*round_ptr.offset(0), *round_ptr.offset(1)];
        let quant = [*quant_ptr.offset(0), *quant_ptr.offset(1)];
        let dequant = [*dequant_ptr.offset(0), *dequant_ptr.offset(1)];
        #[cfg(target_arch = "x86_64")]
        let eob = if crate::fast_paths::avx2_enabled() {
            crate::fast_paths::highbd_quantize_fp_qmatrix_avx2(
                coeff, qm, iqm, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
            )
        } else {
            crate::fast_paths::highbd_quantize_fp_qmatrix(
                coeff, qm, iqm, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
            )
        };
        #[cfg(target_arch = "aarch64")]
        let eob = if crate::fast_paths::neon_enabled() {
            crate::fast_paths::highbd_quantize_fp_qmatrix_neon(
                coeff, qm, iqm, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
            )
        } else {
            crate::fast_paths::highbd_quantize_fp_qmatrix(
                coeff, qm, iqm, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
            )
        };
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let eob = crate::fast_paths::highbd_quantize_fp_qmatrix(
            coeff, qm, iqm, iscan_s, qcoeff, dqcoeff, round, quant, dequant, log_scale,
        );
        *eob_ptr = eob;
        return;
    }
    let mut i: i32 = 0;
    let mut eob: i32 = -1;
    let shift: i32 = 16 - log_scale;
    if !qm_ptr.is_null() || !iqm_ptr.is_null() {
        i = 0;
        while (i as isize) < count {
            let rc: i32 = *scan.offset(i as isize) as i32;
            let coeff: i32 = *coeff_ptr.offset(rc as isize);
            let wt: qm_val_t = (if !qm_ptr.is_null() {
                *qm_ptr.offset(rc as isize) as i32
            } else {
                1 << AOM_QM_BITS
            }) as qm_val_t;
            let iwt: qm_val_t = (if !iqm_ptr.is_null() {
                *iqm_ptr.offset(rc as isize) as i32
            } else {
                1 << AOM_QM_BITS
            }) as qm_val_t;
            let dequant: i32 = *dequant_ptr.offset((rc != 0) as i32 as isize) as i32 * iwt as i32
                + (1 << AOM_QM_BITS - 1)
                >> AOM_QM_BITS;
            let coeff_sign: i32 = if coeff < 0 { -1 } else { 0 };
            let abs_coeff: i64 = ((coeff ^ coeff_sign) - coeff_sign) as i64;
            let mut abs_qcoeff: i32 = 0;
            if abs_coeff * wt as i64
                >= ((*dequant_ptr.offset((rc != 0) as i32 as isize) as i32)
                    << AOM_QM_BITS - (1 + log_scale)) as i64
            {
                let tmp: i64 = abs_coeff
                    + (*round_ptr.offset((rc != 0) as i32 as isize) as i32 + (1 << log_scale >> 1)
                        >> log_scale) as i64;
                abs_qcoeff = (tmp * *quant_ptr.offset((rc != 0) as i32 as isize) as i64 * wt as i64
                    >> shift + AOM_QM_BITS) as i32;
                *qcoeff_ptr.offset(rc as isize) =
                    ((abs_qcoeff ^ coeff_sign) - coeff_sign) as tran_low_t;
                let abs_dqcoeff: tran_low_t =
                    abs_qcoeff as tran_low_t * dequant as tran_low_t >> log_scale;
                *dqcoeff_ptr.offset(rc as isize) =
                    (abs_dqcoeff ^ coeff_sign as tran_low_t) - coeff_sign as tran_low_t;
                if abs_qcoeff != 0 {
                    eob = i;
                }
            } else {
                *qcoeff_ptr.offset(rc as isize) = 0 as tran_low_t;
                *dqcoeff_ptr.offset(rc as isize) = 0 as tran_low_t;
            }
            i += 1;
        }
    } else {
        let log_scaled_round_arr: [i32; 2] = [
            *round_ptr.offset(0) as i32 + (1 << log_scale >> 1) >> log_scale,
            *round_ptr.offset(1) as i32 + (1 << log_scale >> 1) >> log_scale,
        ];
        i = 0;
        while (i as isize) < count {
            let rc_0: i32 = *scan.offset(i as isize) as i32;
            let coeff_0: i32 = *coeff_ptr.offset(rc_0 as isize);
            let rc01: i32 = (rc_0 != 0) as i32;
            let coeff_sign_0: i32 = if coeff_0 < 0 { -1 } else { 0 };
            let abs_coeff_0: i32 = (coeff_0 ^ coeff_sign_0) - coeff_sign_0;
            let log_scaled_round: i32 = log_scaled_round_arr[rc01 as usize];
            if abs_coeff_0 << 1 + log_scale >= *dequant_ptr.offset(rc01 as isize) as i32 {
                let quant: i32 = *quant_ptr.offset(rc01 as isize) as i32;
                let dequant_0: i32 = *dequant_ptr.offset(rc01 as isize) as i32;
                let tmp_0: i64 = abs_coeff_0 as i64 + log_scaled_round as i64;
                let abs_qcoeff_0: i32 = (tmp_0 * quant as i64 >> shift) as i32;
                *qcoeff_ptr.offset(rc_0 as isize) =
                    ((abs_qcoeff_0 ^ coeff_sign_0) - coeff_sign_0) as tran_low_t;
                let abs_dqcoeff_0: tran_low_t =
                    abs_qcoeff_0 as tran_low_t * dequant_0 as tran_low_t >> log_scale;
                if abs_qcoeff_0 != 0 {
                    eob = i;
                }
                *dqcoeff_ptr.offset(rc_0 as isize) =
                    (abs_dqcoeff_0 ^ coeff_sign_0 as tran_low_t) - coeff_sign_0 as tran_low_t;
            } else {
                *qcoeff_ptr.offset(rc_0 as isize) = 0 as tran_low_t;
                *dqcoeff_ptr.offset(rc_0 as isize) = 0 as tran_low_t;
            }
            i += 1;
        }
    }
    *eob_ptr = (eob + 1) as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_quantize_fp_c")]
pub unsafe extern "C-unwind" fn av1_quantize_fp_c(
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
    quantize_fp_helper_c(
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
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_quantize_lp_c")]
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
    iscan: *const i16,
) {
    let mut eob: i32 = -1;
    memset(
        qcoeff_ptr as *mut core::ffi::c_void,
        0,
        (n_coeffs as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
    );
    memset(
        dqcoeff_ptr as *mut core::ffi::c_void,
        0,
        (n_coeffs as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
    );
    let mut i: i32 = 0;
    while (i as isize) < n_coeffs {
        let rc: i32 = *scan.offset(i as isize) as i32;
        let coeff: i32 = *coeff_ptr.offset(rc as isize) as i32;
        let coeff_sign: i32 = if coeff < 0 { -1 } else { 0 };
        let abs_coeff: i32 = (coeff ^ coeff_sign) - coeff_sign;
        let mut tmp: i32 = clamp(
            abs_coeff + *round_ptr.offset((rc != 0) as i32 as isize) as i32,
            i16::MIN as i32,
            i16::MAX as i32,
        );
        tmp = tmp * *quant_ptr.offset((rc != 0) as i32 as isize) as i32 >> 16;
        *qcoeff_ptr.offset(rc as isize) = ((tmp ^ coeff_sign) - coeff_sign) as i16;
        *dqcoeff_ptr.offset(rc as isize) = (*qcoeff_ptr.offset(rc as isize) as i32
            * *dequant_ptr.offset((rc != 0) as i32 as isize) as i32)
            as i16;
        if tmp != 0 {
            eob = i;
        }
        i += 1;
    }
    *eob_ptr = (eob + 1) as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_quantize_fp_32x32_c"
)]
pub unsafe extern "C-unwind" fn av1_quantize_fp_32x32_c(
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
    quantize_fp_helper_c(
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
    export_name = "ferrisma_av1_quantize_fp_64x64_c"
)]
pub unsafe extern "C-unwind" fn av1_quantize_fp_64x64_c(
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
    quantize_fp_helper_c(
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
    export_name = "ferrisma_av1_quantize_fp_facade"
)]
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
    let qm_ptr: *const qm_val_t = (*qparam).qmatrix;
    let iqm_ptr: *const qm_val_t = (*qparam).iqmatrix;
    if !qm_ptr.is_null() && !iqm_ptr.is_null() {
        quantize_fp_helper_c(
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
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/av1_quantize.c\0" as *const u8
                            as *const core::ffi::c_char,
                        299 as u32,
                        (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                            *b"av1_quantize_fp_facade\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_quantize_b_facade")]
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
    let qm_ptr: *const qm_val_t = (*qparam).qmatrix;
    let iqm_ptr: *const qm_val_t = (*qparam).iqmatrix;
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
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/av1_quantize.c\0" as *const u8
                                as *const core::ffi::c_char,
                            339 as u32,
                            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                                *b"av1_quantize_b_facade\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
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
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/av1_quantize.c\0" as *const u8
                            as *const core::ffi::c_char,
                        371 as u32,
                        (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                            *b"av1_quantize_b_facade\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
    };
}
unsafe extern "C-unwind" fn quantize_dc(
    coeff_ptr: *const tran_low_t,
    n_coeffs: i32,
    skip_block: i32,
    round_ptr: *const i16,
    quant: i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: i16,
    eob_ptr: *mut u16,
    qm_ptr: *const qm_val_t,
    iqm_ptr: *const qm_val_t,
    log_scale: i32,
) {
    let rc: i32 = 0;
    let coeff: i32 = *coeff_ptr.offset(rc as isize);
    let coeff_sign: i32 = if coeff < 0 { -1 } else { 0 };
    let abs_coeff: i32 = (coeff ^ coeff_sign) - coeff_sign;
    let mut tmp: i64 = 0;
    let mut eob: i32 = -1;
    let mut tmp32: i32 = 0;
    let mut dequant: i32 = 0;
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
    if skip_block == 0 {
        let wt: i32 = if !qm_ptr.is_null() {
            *qm_ptr.offset(rc as isize) as i32
        } else {
            1 << AOM_QM_BITS
        };
        let iwt: i32 = if !iqm_ptr.is_null() {
            *iqm_ptr.offset(rc as isize) as i32
        } else {
            1 << AOM_QM_BITS
        };
        tmp = clamp(
            abs_coeff
                + (*round_ptr.offset((rc != 0) as i32 as isize) as i32 + (1 << log_scale >> 1)
                    >> log_scale),
            i16::MIN as i32,
            i16::MAX as i32,
        ) as i64;
        tmp32 = (tmp * wt as i64 * quant as i64 >> 16 - log_scale + AOM_QM_BITS) as i32;
        *qcoeff_ptr.offset(rc as isize) =
            ((tmp32 ^ coeff_sign as i32) - coeff_sign as i32) as tran_low_t;
        dequant = dequant_ptr as i32 * iwt + (1 << AOM_QM_BITS - 1) >> AOM_QM_BITS;
        let abs_dqcoeff: tran_low_t = tmp32 as tran_low_t * dequant as tran_low_t >> log_scale;
        *dqcoeff_ptr.offset(rc as isize) =
            (abs_dqcoeff ^ coeff_sign as tran_low_t) - coeff_sign as tran_low_t;
        if tmp32 != 0 {
            eob = 0;
        }
    }
    *eob_ptr = (eob + 1) as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_quantize_dc_facade"
)]
pub unsafe extern "C-unwind" fn av1_quantize_dc_facade(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    p: *const MACROBLOCK_PLANE,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    eob_ptr: *mut u16,
    sc: *const SCAN_ORDER,
    qparam: *const QUANT_PARAM,
) {
    let skip_block: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !((*qparam).log_scale >= 0 && (*qparam).log_scale < 3)
    {
        crate::platform::ferrisma_assert_fail(
            b"qparam->log_scale >= 0 && qparam->log_scale < (3)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_quantize.c\0" as *const u8 as *const core::ffi::c_char,
            416 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_quantize_dc_facade\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let qm_ptr: *const qm_val_t = (*qparam).qmatrix;
    let iqm_ptr: *const qm_val_t = (*qparam).iqmatrix;
    quantize_dc(
        coeff_ptr,
        n_coeffs as i32,
        skip_block,
        (*p).round_QTX,
        *((*p).quant_fp_QTX).offset(0),
        qcoeff_ptr,
        dqcoeff_ptr,
        *((*p).dequant_QTX).offset(0),
        eob_ptr,
        qm_ptr,
        iqm_ptr,
        (*qparam).log_scale,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_quantize_fp_facade"
)]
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
    let qm_ptr: *const qm_val_t = (*qparam).qmatrix;
    let iqm_ptr: *const qm_val_t = (*qparam).iqmatrix;
    if !qm_ptr.is_null() && !iqm_ptr.is_null() {
        highbd_quantize_fp_helper_c(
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
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_quantize_b_facade"
)]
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
    let qm_ptr: *const qm_val_t = (*qparam).qmatrix;
    let iqm_ptr: *const qm_val_t = (*qparam).iqmatrix;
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
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/av1_quantize.c\0" as *const u8
                                as *const core::ffi::c_char,
                            481 as u32,
                            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                                *b"av1_highbd_quantize_b_facade\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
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
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/av1_quantize.c\0" as *const u8
                            as *const core::ffi::c_char,
                        513 as u32,
                        (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                            *b"av1_highbd_quantize_b_facade\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn highbd_quantize_dc(
    coeff_ptr: *const tran_low_t,
    n_coeffs: i32,
    skip_block: i32,
    round_ptr: *const i16,
    quant: i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: i16,
    eob_ptr: *mut u16,
    qm_ptr: *const qm_val_t,
    iqm_ptr: *const qm_val_t,
    log_scale: i32,
) {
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
    if skip_block == 0 {
        let wt: qm_val_t = (if !qm_ptr.is_null() {
            *qm_ptr.offset(0) as i32
        } else {
            1 << AOM_QM_BITS
        }) as qm_val_t;
        let iwt: qm_val_t = (if !iqm_ptr.is_null() {
            *iqm_ptr.offset(0) as i32
        } else {
            1 << AOM_QM_BITS
        }) as qm_val_t;
        let coeff: i32 = *coeff_ptr.offset(0);
        let coeff_sign: i32 = if coeff < 0 { -1 } else { 0 };
        let abs_coeff: i32 = (coeff ^ coeff_sign) - coeff_sign;
        let tmp: i64 =
            (abs_coeff + (*round_ptr.offset(0) as i32 + (1 << log_scale >> 1) >> log_scale)) as i64;
        let tmpw: i64 = tmp * wt as i64;
        let abs_qcoeff: i32 = (tmpw * quant as i64 >> 16 - log_scale + AOM_QM_BITS) as i32;
        *qcoeff_ptr.offset(0) = ((abs_qcoeff ^ coeff_sign) - coeff_sign) as tran_low_t;
        let dequant: i32 = dequant_ptr as i32 * iwt as i32 + (1 << AOM_QM_BITS - 1) >> AOM_QM_BITS;
        let abs_dqcoeff: tran_low_t = abs_qcoeff as tran_low_t * dequant as tran_low_t >> log_scale;
        *dqcoeff_ptr.offset(0) =
            (abs_dqcoeff ^ coeff_sign as tran_low_t) - coeff_sign as tran_low_t;
        if abs_qcoeff != 0 {
            eob = 0;
        }
    }
    *eob_ptr = (eob + 1) as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_quantize_dc_facade"
)]
pub unsafe extern "C-unwind" fn av1_highbd_quantize_dc_facade(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    p: *const MACROBLOCK_PLANE,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    eob_ptr: *mut u16,
    sc: *const SCAN_ORDER,
    qparam: *const QUANT_PARAM,
) {
    let skip_block: i32 = 0;
    let qm_ptr: *const qm_val_t = (*qparam).qmatrix;
    let iqm_ptr: *const qm_val_t = (*qparam).iqmatrix;
    highbd_quantize_dc(
        coeff_ptr,
        n_coeffs as i32,
        skip_block,
        (*p).round_QTX,
        *((*p).quant_fp_QTX).offset(0),
        qcoeff_ptr,
        dqcoeff_ptr,
        *((*p).dequant_QTX).offset(0),
        eob_ptr,
        qm_ptr,
        iqm_ptr,
        (*qparam).log_scale,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_quantize_fp_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_quantize_fp_c(
    coeff_ptr: *const tran_low_t,
    count: isize,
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
    log_scale: i32,
) {
    highbd_quantize_fp_helper_c(
        coeff_ptr,
        count,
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
        log_scale,
    );
}
unsafe extern "C-unwind" fn invert_quant(quant: *mut i16, shift: *mut i16, d: i32) {
    let mut t: u32 = 0;
    let mut l: i32 = 0;
    let mut m: i32 = 0;
    t = d as u32;
    l = get_msb(t as u32);
    m = 1 + (1 << 16 + l) / d;
    *quant = (m - (1 << 16)) as i16;
    *shift = (1 << 16 - l) as i16;
}
unsafe extern "C-unwind" fn get_qzbin_factor(q: i32, bit_depth: aom_bit_depth_t) -> i32 {
    let quant: i32 = av1_dc_quant_QTX(q, 0, bit_depth) as i32;
    match bit_depth as u32 {
        8 => {
            return if q == 0 {
                64
            } else if quant < 148 {
                84
            } else {
                80
            };
        }
        10 => {
            return if q == 0 {
                64
            } else if quant < 592 {
                84
            } else {
                80
            };
        }
        12 => {
            return if q == 0 {
                64
            } else if quant < 2368 {
                84
            } else {
                80
            };
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/av1_quantize.c\0" as *const u8
                        as *const core::ffi::c_char,
                    599 as u32,
                    (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                        *b"get_qzbin_factor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return -1;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_build_quantizer")]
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
    let mut i: i32 = 0;
    let mut q: i32 = 0;
    let mut quant_QTX: i32 = 0;
    let sharpness_adjustment: i32 = 16 * (7 - sharpness) / 7;
    q = 0;
    while q < QINDEX_RANGE {
        let qzbin_factor: i32 = get_qzbin_factor(q, bit_depth) as i32;
        let mut qrounding_factor: i32 = if q == 0 { 64 } else { 48 };
        i = 0;
        while i < 2 {
            let mut qrounding_factor_fp: i32 = 64;
            if sharpness != 0 && q != 0 {
                qrounding_factor = 64 - sharpness_adjustment;
                qrounding_factor_fp = 64 - sharpness_adjustment;
            }
            quant_QTX = if i == 0 {
                av1_dc_quant_QTX(q, y_dc_delta_q, bit_depth) as i32
            } else {
                av1_ac_quant_QTX(q, 0, bit_depth) as i32
            };
            invert_quant(
                &raw mut *(*((*quants).y_quant).as_mut_ptr().offset(q as isize))
                    .as_mut_ptr()
                    .offset(i as isize),
                &raw mut *(*((*quants).y_quant_shift).as_mut_ptr().offset(q as isize))
                    .as_mut_ptr()
                    .offset(i as isize),
                quant_QTX,
            );
            (*quants).y_quant_fp[q as usize][i as usize] = ((1 << 16) / quant_QTX) as i16;
            (*quants).y_round_fp[q as usize][i as usize] =
                (qrounding_factor_fp * quant_QTX >> 7) as i16;
            (*quants).y_zbin[q as usize][i as usize] =
                (qzbin_factor * quant_QTX + (1 << 7 >> 1) >> 7) as i16;
            (*quants).y_round[q as usize][i as usize] = (qrounding_factor * quant_QTX >> 7) as i16;
            (*deq).y_dequant_QTX[q as usize][i as usize] = quant_QTX as i16;
            quant_QTX = if i == 0 {
                av1_dc_quant_QTX(q, u_dc_delta_q, bit_depth) as i32
            } else {
                av1_ac_quant_QTX(q, u_ac_delta_q, bit_depth) as i32
            };
            invert_quant(
                &raw mut *(*((*quants).u_quant).as_mut_ptr().offset(q as isize))
                    .as_mut_ptr()
                    .offset(i as isize),
                &raw mut *(*((*quants).u_quant_shift).as_mut_ptr().offset(q as isize))
                    .as_mut_ptr()
                    .offset(i as isize),
                quant_QTX,
            );
            (*quants).u_quant_fp[q as usize][i as usize] = ((1 << 16) / quant_QTX) as i16;
            (*quants).u_round_fp[q as usize][i as usize] =
                (qrounding_factor_fp * quant_QTX >> 7) as i16;
            (*quants).u_zbin[q as usize][i as usize] =
                (qzbin_factor * quant_QTX + (1 << 7 >> 1) >> 7) as i16;
            (*quants).u_round[q as usize][i as usize] = (qrounding_factor * quant_QTX >> 7) as i16;
            (*deq).u_dequant_QTX[q as usize][i as usize] = quant_QTX as i16;
            quant_QTX = if i == 0 {
                av1_dc_quant_QTX(q, v_dc_delta_q, bit_depth) as i32
            } else {
                av1_ac_quant_QTX(q, v_ac_delta_q, bit_depth) as i32
            };
            invert_quant(
                &raw mut *(*((*quants).v_quant).as_mut_ptr().offset(q as isize))
                    .as_mut_ptr()
                    .offset(i as isize),
                &raw mut *(*((*quants).v_quant_shift).as_mut_ptr().offset(q as isize))
                    .as_mut_ptr()
                    .offset(i as isize),
                quant_QTX,
            );
            (*quants).v_quant_fp[q as usize][i as usize] = ((1 << 16) / quant_QTX) as i16;
            (*quants).v_round_fp[q as usize][i as usize] =
                (qrounding_factor_fp * quant_QTX >> 7) as i16;
            (*quants).v_zbin[q as usize][i as usize] =
                (qzbin_factor * quant_QTX + (1 << 7 >> 1) >> 7) as i16;
            (*quants).v_round[q as usize][i as usize] = (qrounding_factor * quant_QTX >> 7) as i16;
            (*deq).v_dequant_QTX[q as usize][i as usize] = quant_QTX as i16;
            i += 1;
        }
        i = 2;
        while i < 8 {
            (*quants).y_quant[q as usize][i as usize] = (*quants).y_quant[q as usize][1];
            (*quants).y_quant_fp[q as usize][i as usize] = (*quants).y_quant_fp[q as usize][1];
            (*quants).y_round_fp[q as usize][i as usize] = (*quants).y_round_fp[q as usize][1];
            (*quants).y_quant_shift[q as usize][i as usize] =
                (*quants).y_quant_shift[q as usize][1];
            (*quants).y_zbin[q as usize][i as usize] = (*quants).y_zbin[q as usize][1];
            (*quants).y_round[q as usize][i as usize] = (*quants).y_round[q as usize][1];
            (*deq).y_dequant_QTX[q as usize][i as usize] = (*deq).y_dequant_QTX[q as usize][1];
            (*quants).u_quant[q as usize][i as usize] = (*quants).u_quant[q as usize][1];
            (*quants).u_quant_fp[q as usize][i as usize] = (*quants).u_quant_fp[q as usize][1];
            (*quants).u_round_fp[q as usize][i as usize] = (*quants).u_round_fp[q as usize][1];
            (*quants).u_quant_shift[q as usize][i as usize] =
                (*quants).u_quant_shift[q as usize][1];
            (*quants).u_zbin[q as usize][i as usize] = (*quants).u_zbin[q as usize][1];
            (*quants).u_round[q as usize][i as usize] = (*quants).u_round[q as usize][1];
            (*deq).u_dequant_QTX[q as usize][i as usize] = (*deq).u_dequant_QTX[q as usize][1];
            (*quants).v_quant[q as usize][i as usize] = (*quants).v_quant[q as usize][1];
            (*quants).v_quant_fp[q as usize][i as usize] = (*quants).v_quant_fp[q as usize][1];
            (*quants).v_round_fp[q as usize][i as usize] = (*quants).v_round_fp[q as usize][1];
            (*quants).v_quant_shift[q as usize][i as usize] =
                (*quants).v_quant_shift[q as usize][1];
            (*quants).v_zbin[q as usize][i as usize] = (*quants).v_zbin[q as usize][1];
            (*quants).v_round[q as usize][i as usize] = (*quants).v_round[q as usize][1];
            (*deq).v_dequant_QTX[q as usize][i as usize] = (*deq).v_dequant_QTX[q as usize][1];
            i += 1;
        }
        q += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn deltaq_params_have_changed(
    prev_deltaq_params: *const DeltaQuantParams,
    quant_params: *const CommonQuantParams,
) -> bool {
    return (*prev_deltaq_params).y_dc_delta_q != (*quant_params).y_dc_delta_q
        || (*prev_deltaq_params).u_dc_delta_q != (*quant_params).u_dc_delta_q
        || (*prev_deltaq_params).v_dc_delta_q != (*quant_params).v_dc_delta_q
        || (*prev_deltaq_params).u_ac_delta_q != (*quant_params).u_ac_delta_q
        || (*prev_deltaq_params).v_ac_delta_q != (*quant_params).v_ac_delta_q
        || (*prev_deltaq_params).sharpness != (*quant_params).sharpness;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_quantizer")]
pub unsafe extern "C-unwind" fn av1_init_quantizer(
    enc_quant_dequant_params: *mut EncQuantDequantParams,
    quant_params: *mut CommonQuantParams,
    bit_depth: aom_bit_depth_t,
    sharpness: i32,
) {
    let prev_deltaq_params: *mut DeltaQuantParams =
        &raw mut (*enc_quant_dequant_params).prev_deltaq_params;
    (*quant_params).sharpness = sharpness;
    if !deltaq_params_have_changed(prev_deltaq_params, quant_params) {
        return;
    }
    let quants: *mut QUANTS = &raw mut (*enc_quant_dequant_params).quants;
    let dequants: *mut Dequants = &raw mut (*enc_quant_dequant_params).dequants;
    av1_build_quantizer(
        bit_depth,
        (*quant_params).y_dc_delta_q,
        (*quant_params).u_dc_delta_q,
        (*quant_params).u_ac_delta_q,
        (*quant_params).v_dc_delta_q,
        (*quant_params).v_ac_delta_q,
        quants,
        dequants,
        sharpness,
    );
    (*prev_deltaq_params).y_dc_delta_q = (*quant_params).y_dc_delta_q;
    (*prev_deltaq_params).u_dc_delta_q = (*quant_params).u_dc_delta_q;
    (*prev_deltaq_params).v_dc_delta_q = (*quant_params).v_dc_delta_q;
    (*prev_deltaq_params).u_ac_delta_q = (*quant_params).u_ac_delta_q;
    (*prev_deltaq_params).v_ac_delta_q = (*quant_params).v_ac_delta_q;
    (*prev_deltaq_params).sharpness = sharpness;
}
unsafe extern "C-unwind" fn set_q_index(
    enc_quant_dequant_params: *const EncQuantDequantParams,
    qindex: i32,
    x: *mut MACROBLOCK,
) {
    let quants: *const QUANTS = &(*enc_quant_dequant_params).quants;
    let dequants: *const Dequants = &(*enc_quant_dequant_params).dequants;
    (*x).qindex = qindex;
    (*x).seg_skip_block = 0;
    (*x).plane[0].quant_QTX = ((*quants).y_quant[qindex as usize]).as_ptr();
    (*x).plane[0].quant_fp_QTX = ((*quants).y_quant_fp[qindex as usize]).as_ptr();
    (*x).plane[0].round_fp_QTX = ((*quants).y_round_fp[qindex as usize]).as_ptr();
    (*x).plane[0].quant_shift_QTX = ((*quants).y_quant_shift[qindex as usize]).as_ptr();
    (*x).plane[0].zbin_QTX = ((*quants).y_zbin[qindex as usize]).as_ptr();
    (*x).plane[0].round_QTX = ((*quants).y_round[qindex as usize]).as_ptr();
    (*x).plane[0].dequant_QTX = ((*dequants).y_dequant_QTX[qindex as usize]).as_ptr();
    (*x).plane[1].quant_QTX = ((*quants).u_quant[qindex as usize]).as_ptr();
    (*x).plane[1].quant_fp_QTX = ((*quants).u_quant_fp[qindex as usize]).as_ptr();
    (*x).plane[1].round_fp_QTX = ((*quants).u_round_fp[qindex as usize]).as_ptr();
    (*x).plane[1].quant_shift_QTX = ((*quants).u_quant_shift[qindex as usize]).as_ptr();
    (*x).plane[1].zbin_QTX = ((*quants).u_zbin[qindex as usize]).as_ptr();
    (*x).plane[1].round_QTX = ((*quants).u_round[qindex as usize]).as_ptr();
    (*x).plane[1].dequant_QTX = ((*dequants).u_dequant_QTX[qindex as usize]).as_ptr();
    (*x).plane[2].quant_QTX = ((*quants).v_quant[qindex as usize]).as_ptr();
    (*x).plane[2].quant_fp_QTX = ((*quants).v_quant_fp[qindex as usize]).as_ptr();
    (*x).plane[2].round_fp_QTX = ((*quants).v_round_fp[qindex as usize]).as_ptr();
    (*x).plane[2].quant_shift_QTX = ((*quants).v_quant_shift[qindex as usize]).as_ptr();
    (*x).plane[2].zbin_QTX = ((*quants).v_zbin[qindex as usize]).as_ptr();
    (*x).plane[2].round_QTX = ((*quants).v_round[qindex as usize]).as_ptr();
    (*x).plane[2].dequant_QTX = ((*dequants).v_dequant_QTX[qindex as usize]).as_ptr();
}
unsafe extern "C-unwind" fn set_qmatrix(
    quant_params: *const CommonQuantParams,
    segment_id: i32,
    xd: *mut MACROBLOCKD,
) {
    let use_qmatrix: i32 =
        av1_use_qmatrix(quant_params as *const CommonQuantParams, xd, segment_id) as i32;
    let qmlevel_y: i32 = if use_qmatrix != 0 {
        (*quant_params).qmatrix_level_y
    } else {
        NUM_QM_LEVELS - 1
    };
    let qmlevel_u: i32 = if use_qmatrix != 0 {
        (*quant_params).qmatrix_level_u
    } else {
        NUM_QM_LEVELS - 1
    };
    let qmlevel_v: i32 = if use_qmatrix != 0 {
        (*quant_params).qmatrix_level_v
    } else {
        NUM_QM_LEVELS - 1
    };
    let qmlevel_ls: [i32; 3] = [qmlevel_y, qmlevel_u, qmlevel_v];
    let mut i: i32 = 0;
    while i < MAX_MB_PLANE {
        let qmlevel: i32 = qmlevel_ls[i as usize];
        memcpy(
            &raw mut *((*((*xd).plane).as_mut_ptr().offset(i as isize)).seg_qmatrix)
                .as_mut_ptr()
                .offset(segment_id as isize) as *mut [*mut qm_val_t; 19]
                as *mut core::ffi::c_void,
            ((*quant_params).gqmatrix[qmlevel as usize][i as usize]).as_ptr()
                as *const core::ffi::c_void,
            ::core::mem::size_of::<[*const qm_val_t; 19]>() as usize,
        );
        memcpy(
            &raw mut *((*((*xd).plane).as_mut_ptr().offset(i as isize)).seg_iqmatrix)
                .as_mut_ptr()
                .offset(segment_id as isize) as *mut [*mut qm_val_t; 19]
                as *mut core::ffi::c_void,
            ((*quant_params).giqmatrix[qmlevel as usize][i as usize]).as_ptr()
                as *const core::ffi::c_void,
            ::core::mem::size_of::<[*const qm_val_t; 19]>() as usize,
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_plane_quantizers"
)]
pub unsafe extern "C-unwind" fn av1_init_plane_quantizers(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    segment_id: i32,
    do_update: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let quant_params: *const CommonQuantParams = &(*cm).quant_params;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let boost_index: i32 = if 15 < (*(*cpi).ppi).p_rc.gfu_boost / 100 {
        15
    } else {
        (*(*cpi).ppi).p_rc.gfu_boost / 100
    };
    let layer_depth: i32 = if (*gf_group).layer_depth[(*cpi).gf_frame_index as usize] < 6 {
        (*gf_group).layer_depth[(*cpi).gf_frame_index as usize]
    } else {
        6
    };
    let frame_type: FRAME_TYPE = (*cm).current_frame.frame_type;
    let mut qindex_rd: i32 = 0;
    let current_qindex: i32 = clamp(
        if (*cm).delta_q_info.delta_q_present_flag != 0 {
            (*quant_params).base_qindex + (*x).delta_qindex
        } else {
            (*quant_params).base_qindex
        },
        0,
        QINDEX_RANGE - 1,
    ) as i32;
    let qindex: i32 = av1_get_qindex(&(*cm).seg, segment_id, current_qindex) as i32;
    if (*cpi).oxcf.sb_qp_sweep != 0 {
        let current_rd_qindex: i32 = clamp(
            if (*cm).delta_q_info.delta_q_present_flag != 0 {
                (*quant_params).base_qindex + (*x).rdmult_delta_qindex
            } else {
                (*quant_params).base_qindex
            },
            0,
            QINDEX_RANGE - 1,
        ) as i32;
        qindex_rd = av1_get_qindex(&(*cm).seg, segment_id, current_rd_qindex);
    } else if (*cpi).cb_delta_rdmult_enabled != 0 {
        let current_rd_qindex_0: i32 = clamp(
            (*quant_params).base_qindex + (*x).rdmult_delta_qindex,
            0,
            QINDEX_RANGE - 1,
        ) as i32;
        qindex_rd = av1_get_qindex(&(*cm).seg, segment_id, current_rd_qindex_0);
    } else {
        qindex_rd = qindex;
    }
    let qindex_rdmult: i32 = qindex_rd + (*quant_params).y_dc_delta_q;
    let rdmult: i32 = av1_compute_rd_mult(
        qindex_rdmult,
        (*(*cm).seq_params).bit_depth,
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    ) as i32;
    let qindex_change: i32 = ((*x).qindex != qindex) as i32;
    if qindex_change != 0 || do_update != 0 {
        set_q_index(&(*cpi).enc_quant_dequant_params, qindex, x);
    }
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    if segment_id != (*x).prev_segment_id
        || av1_use_qmatrix(quant_params as *const CommonQuantParams, xd, segment_id) as i32 != 0
    {
        set_qmatrix(quant_params, segment_id, xd);
    }
    (*x).seg_skip_block = segfeature_active(
        &(*cm).seg,
        segment_id as u8,
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    );
    av1_set_error_per_bit(&raw mut (*x).errorperbit, rdmult);
    av1_set_sad_per_bit(cpi as *const AV1_COMP, &raw mut (*x).sadperbit, qindex_rd);
    (*x).prev_segment_id = segment_id;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_frame_init_quantizer"
)]
pub unsafe extern "C-unwind" fn av1_frame_init_quantizer(cpi: *mut AV1_COMP) {
    let x: *mut MACROBLOCK = &raw mut (*cpi).td.mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    (*x).prev_segment_id = -1;
    av1_init_plane_quantizers(cpi, x, (**((*xd).mi).offset(0)).segment_id() as i32, 1);
}
extern "C-unwind" fn adjust_hdr_cb_deltaq(base_qindex: i32) -> i32 {
    let baseQp: f64 = base_qindex as f64 / QP_SCALE_FACTOR;
    let chromaQp: f64 = CHROMA_QP_SCALE * baseQp + CHROMA_QP_OFFSET;
    let dcbQP: f64 = CHROMA_CB_QP_SCALE * chromaQp * QP_SCALE_FACTOR;
    let mut dqpCb: i32 = (dcbQP + (if dcbQP < 0 as f64 { -0.5f64 } else { 0.5f64 })) as i32;
    dqpCb = if 0 < dqpCb { 0 } else { dqpCb };
    dqpCb = (if (dqpCb as f64) < -12 as f64 * 2.0f64 {
        -12 as f64 * 2.0f64
    } else if dqpCb as f64 > 12 as f64 * 2.0f64 {
        12 as f64 * 2.0f64
    } else {
        dqpCb as f64
    }) as i32;
    return dqpCb;
}
extern "C-unwind" fn adjust_hdr_cr_deltaq(base_qindex: i32) -> i32 {
    let baseQp: f64 = base_qindex as f64 / QP_SCALE_FACTOR;
    let chromaQp: f64 = CHROMA_QP_SCALE * baseQp + CHROMA_QP_OFFSET;
    let dcrQP: f64 = CHROMA_CR_QP_SCALE * chromaQp * QP_SCALE_FACTOR;
    let mut dqpCr: i32 = (dcrQP + (if dcrQP < 0 as f64 { -0.5f64 } else { 0.5f64 })) as i32;
    dqpCr = if 0 < dqpCr { 0 } else { dqpCr };
    dqpCr = (if (dqpCr as f64) < -12 as f64 * 2.0f64 {
        -12 as f64 * 2.0f64
    } else if dqpCr as f64 > 12 as f64 * 2.0f64 {
        12 as f64 * 2.0f64
    } else {
        dqpCr as f64
    }) as i32;
    return dqpCr;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_quantizer")]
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
    let quant_params: *mut CommonQuantParams = &raw mut (*cm).quant_params;
    (*quant_params).base_qindex = if (*cm).delta_q_info.delta_q_present_flag > q {
        (*cm).delta_q_info.delta_q_present_flag
    } else {
        q
    };
    (*quant_params).y_dc_delta_q = 0;
    if enable_chroma_deltaq != 0 && q != 0 {
        if tuning as u32 == AOM_TUNE_IQ as i32 as u32
            || tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
        {
            let mut chroma_dc_delta_q: i32 = 0;
            let mut chroma_ac_delta_q: i32 = 0;
            if (*(*cm).seq_params).subsampling_x == 1 && (*(*cm).seq_params).subsampling_y == 1 {
                let offset: i32 = if tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32 {
                    20
                } else {
                    16
                };
                chroma_dc_delta_q = -clamp((*quant_params).base_qindex / 2 - 14, 0, offset);
                chroma_ac_delta_q = chroma_dc_delta_q;
            } else if (*(*cm).seq_params).subsampling_x == 1
                && (*(*cm).seq_params).subsampling_y == 0
            {
                chroma_dc_delta_q = 0;
                chroma_ac_delta_q = clamp((*quant_params).base_qindex / 2, 0, 6);
            } else if (*(*cm).seq_params).subsampling_x == 0
                && (*(*cm).seq_params).subsampling_y == 0
            {
                chroma_dc_delta_q = 0;
                chroma_ac_delta_q = clamp((*quant_params).base_qindex / 2, 0, 24);
            }
            (*quant_params).u_dc_delta_q = chroma_dc_delta_q;
            (*quant_params).u_ac_delta_q = chroma_ac_delta_q;
            (*quant_params).v_dc_delta_q = chroma_dc_delta_q;
            (*quant_params).v_ac_delta_q = chroma_ac_delta_q;
        } else {
            (*quant_params).u_dc_delta_q = 2;
            (*quant_params).u_ac_delta_q = 2;
            (*quant_params).v_dc_delta_q = 2;
            (*quant_params).v_ac_delta_q = 2;
        }
    } else {
        (*quant_params).u_dc_delta_q = 0;
        (*quant_params).u_ac_delta_q = 0;
        (*quant_params).v_dc_delta_q = 0;
        (*quant_params).v_ac_delta_q = 0;
    }
    if enable_hdr_deltaq != 0 && q != 0 {
        let dqpCb: i32 = adjust_hdr_cb_deltaq((*quant_params).base_qindex);
        let dqpCr: i32 = adjust_hdr_cr_deltaq((*quant_params).base_qindex);
        (*quant_params).u_ac_delta_q = dqpCb;
        (*quant_params).u_dc_delta_q = (*quant_params).u_ac_delta_q;
        (*quant_params).v_ac_delta_q = dqpCr;
        (*quant_params).v_dc_delta_q = (*quant_params).v_ac_delta_q;
        if dqpCb != dqpCr {
            (*(*cm).seq_params).separate_uv_delta_q = 1 as u8;
        }
    }
    let mut get_luma_qmlevel: Option<unsafe extern "C-unwind" fn(i32, i32, i32) -> i32> = None;
    let mut get_chroma_qmlevel: Option<unsafe extern "C-unwind" fn(i32, i32, i32) -> i32> = None;
    if tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
    {
        if tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32 {
            get_luma_qmlevel = Some(aom_get_qmlevel_luma_ssimulacra2);
        } else {
            get_luma_qmlevel = Some(aom_get_qmlevel_allintra);
        }
        if (*(*cm).seq_params).subsampling_x == 0 && (*(*cm).seq_params).subsampling_y == 0 {
            get_chroma_qmlevel = Some(aom_get_qmlevel_444_chroma);
        } else {
            get_chroma_qmlevel = Some(aom_get_qmlevel_allintra);
        }
    } else if is_allintra {
        get_luma_qmlevel = Some(aom_get_qmlevel_allintra);
        get_chroma_qmlevel = Some(aom_get_qmlevel_allintra);
    } else {
        get_luma_qmlevel = Some(aom_get_qmlevel);
        get_chroma_qmlevel = Some(aom_get_qmlevel);
    }
    (*quant_params).qmatrix_level_y = get_luma_qmlevel.expect("non-null function pointer")(
        (*quant_params).base_qindex,
        min_qmlevel,
        max_qmlevel,
    );
    (*quant_params).qmatrix_level_u = get_chroma_qmlevel.expect("non-null function pointer")(
        (*quant_params).base_qindex + (*quant_params).u_ac_delta_q,
        min_qmlevel,
        max_qmlevel,
    );
    if (*(*cm).seq_params).separate_uv_delta_q != 0 {
        (*quant_params).qmatrix_level_v = get_chroma_qmlevel.expect("non-null function pointer")(
            (*quant_params).base_qindex + (*quant_params).v_ac_delta_q,
            min_qmlevel,
            max_qmlevel,
        );
    } else {
        (*quant_params).qmatrix_level_v = (*quant_params).qmatrix_level_u;
    };
}
static quantizer_to_qindex: [i32; 64] = [
    0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60, 64, 68, 72, 76, 80, 84, 88, 92,
    96, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140, 144, 148, 152, 156, 160, 164, 168,
    172, 176, 180, 184, 188, 192, 196, 200, 204, 208, 212, 216, 220, 224, 228, 232, 236, 240, 244,
    249, 255,
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_quantizer_to_qindex"
)]
pub extern "C-unwind" fn av1_quantizer_to_qindex(quantizer: i32) -> i32 {
    return quantizer_to_qindex[quantizer as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_qindex_to_quantizer"
)]
pub extern "C-unwind" fn av1_qindex_to_quantizer(qindex: i32) -> i32 {
    let mut quantizer: i32 = 0;
    quantizer = 0;
    while quantizer < 64 {
        if quantizer_to_qindex[quantizer as usize] >= qindex {
            return quantizer;
        }
        quantizer += 1;
    }
    return 63;
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_aom_get_qmlevel"
)]
pub extern "C-unwind" fn port_aom_inline_aom_get_qmlevel(
    qindex: i32,
    first: i32,
    last: i32,
) -> i32 {
    aom_get_qmlevel(qindex, first, last)
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_aom_get_qmlevel_allintra"
)]
pub extern "C-unwind" fn port_aom_inline_aom_get_qmlevel_allintra(
    qindex: i32,
    first: i32,
    last: i32,
) -> i32 {
    aom_get_qmlevel_allintra(qindex, first, last)
}
