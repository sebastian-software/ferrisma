/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/arm/highbd_quantize_neon.c
// (ADR 0056). Only the AOM_ARCH_AARCH64 branches are retained. The selected
// configuration has CONFIG_REALTIME_ONLY=0 and SKIP_EOB_FACTOR_ADJUST set.
use crate::types::{qm_val_t, tran_low_t};
use core::arch::aarch64::*;

// aom_dsp/quantize.h and aom_dsp/aom_dsp_common.h
const EOB_FACTOR: i32 = 325;
const SKIP_EOB_FACTOR_ADJUST: i32 = 200;
const AOM_QM_BITS: i32 = 5;

// aom_ports/mem.h
macro_rules! ROUND_POWER_OF_TWO {
    ($value:expr, $n:expr) => {
        (($value) + ((1 << ($n)) >> 1)) >> ($n)
    };
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_abs_coeff(a: uint32x4_t) -> u32 {
    vaddvq_u32(a)
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn quantize_4_vec(
    v_coeff: int32x4_t,
    v_quant_s32: int32x4_t,
    v_dequant_s32: int32x4_t,
    v_round_s32: int32x4_t,
    v_zbin_s32: int32x4_t,
    v_quant_shift_s32: int32x4_t,
    log_scale: i32,
) -> (int32x4_t, int32x4_t, uint16x4_t) {
    let v_coeff_sign = vreinterpretq_s32_u32(vcltq_s32(v_coeff, vdupq_n_s32(0)));
    let v_abs_coeff = vabsq_s32(v_coeff);
    // if (abs_coeff < zbins[rc != 0]),
    let v_zbin_mask = vcgeq_s32(v_abs_coeff, v_zbin_s32);
    let v_log_scale = vdupq_n_s32(log_scale);
    // const int64_t tmp = (int64_t)abs_coeff + log_scaled_round;
    let v_tmp = vaddq_s32(v_abs_coeff, v_round_s32);
    //  const int32_t tmpw32 = tmp * wt;
    let v_tmpw32 = vmulq_s32(v_tmp, vdupq_n_s32(1 << AOM_QM_BITS));
    //  const int32_t tmp2 = (int32_t)((tmpw32 * quant64) >> 16);
    let v_tmp2 = vqdmulhq_s32(v_tmpw32, v_quant_s32);
    // const int32_t tmp3 =
    //    ((((tmp2 + tmpw32)<< log_scale) * (int64_t)(quant_shift << 15)) >> 32);
    let v_tmp3 = vqdmulhq_s32(
        vshlq_s32(vaddq_s32(v_tmp2, v_tmpw32), v_log_scale),
        v_quant_shift_s32,
    );
    // const int abs_qcoeff = vmask ? (int)tmp3 >> AOM_QM_BITS : 0;
    let v_abs_qcoeff = vandq_s32(
        vreinterpretq_s32_u32(v_zbin_mask),
        vshrq_n_s32::<AOM_QM_BITS>(v_tmp3),
    );
    // const tran_low_t abs_dqcoeff = (abs_qcoeff * dequant_iwt) >> log_scale;
    // vshlq_s32 will shift right if shift value is negative.
    let v_abs_dqcoeff = vshlq_s32(
        vmulq_s32(v_abs_qcoeff, v_dequant_s32),
        vnegq_s32(v_log_scale),
    );
    //  qcoeff_ptr[rc] = (tran_low_t)((abs_qcoeff ^ coeff_sign) - coeff_sign);
    let v_qcoeff = vsubq_s32(veorq_s32(v_abs_qcoeff, v_coeff_sign), v_coeff_sign);
    //  dqcoeff_ptr[rc] = (tran_low_t)((abs_dqcoeff ^ coeff_sign) - coeff_sign);
    let v_dqcoeff = vsubq_s32(veorq_s32(v_abs_dqcoeff, v_coeff_sign), v_coeff_sign);

    // Used to find eob.
    let nz_qcoeff_mask = vcgtq_s32(v_abs_qcoeff, vdupq_n_s32(0));
    (v_qcoeff, v_dqcoeff, vmovn_u32(nz_qcoeff_mask))
}

#[inline]
#[target_feature(enable = "neon")]
fn get_max_lane_eob(v_iscan: int16x8_t, v_eobmax: int16x8_t, v_mask: uint16x8_t) -> int16x8_t {
    let v_iscan_plus1 = vaddq_s16(v_iscan, vdupq_n_s16(1));
    let v_nz_iscan = vbslq_s16(v_mask, v_iscan_plus1, vdupq_n_s16(0));
    vmaxq_s16(v_eobmax, v_nz_iscan)
}

#[inline]
#[target_feature(enable = "neon")]
fn get_min_max_lane_eob(
    v_iscan: int16x8_t,
    v_eobmin: &mut int16x8_t,
    v_eobmax: &mut int16x8_t,
    v_mask: uint16x8_t,
    n_coeffs: isize,
) {
    let v_nz_iscan_max = vbslq_s16(v_mask, v_iscan, vdupq_n_s16(-1));
    let v_nz_iscan_min = vbslq_s16(v_mask, v_iscan, vdupq_n_s16(n_coeffs as i16));
    *v_eobmin = vminq_s16(*v_eobmin, v_nz_iscan_min);
    *v_eobmax = vmaxq_s16(*v_eobmax, v_nz_iscan_max);
}

#[inline]
#[target_feature(enable = "neon")]
fn get_max_eob(v_eobmax: int16x8_t) -> u16 {
    vmaxvq_s16(v_eobmax) as u16
}

#[inline]
#[target_feature(enable = "neon")]
fn get_min_eob(v_eobmin: int16x8_t) -> u16 {
    vminvq_s16(v_eobmin) as u16
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_quantize_b_neon_impl(
    n_coeffs: isize,
    v_zbin_no_scale: int16x4_t,
    v_round_no_scale: int16x4_t,
    v_quant: int16x4_t,
    v_quant_shift: int16x4_t,
    v_dequant: int16x4_t,
    log_scale: i32,
    mut load_coeff: impl FnMut(isize) -> int32x4_t,
    mut load_iscan: impl FnMut(isize) -> int16x8_t,
    mut store_q: impl FnMut(isize, int32x4_t),
    mut store_dq: impl FnMut(isize, int32x4_t),
    mut zero_tail: impl FnMut(isize, usize),
) -> u16 {
    let v_zero = vdup_n_s16(0);
    let v_round_select = vcgt_s16(vdup_n_s16(log_scale as i16), v_zero);
    let v_round_log_scale = vqrdmulh_n_s16(v_round_no_scale, (1i32 << (15 - log_scale)) as i16);
    let v_round = vbsl_s16(v_round_select, v_round_log_scale, v_round_no_scale);
    let v_zbin_log_scale = vqrdmulh_n_s16(v_zbin_no_scale, (1i32 << (15 - log_scale)) as i16);
    let v_zbin = vbsl_s16(v_round_select, v_zbin_log_scale, v_zbin_no_scale);
    let mut v_round_s32 = vmovl_s16(v_round);
    let mut v_quant_s32 = vshlq_n_s32::<15>(vmovl_s16(v_quant));
    let mut v_dequant_s32 = vmovl_s16(v_dequant);
    let mut v_quant_shift_s32 = vshlq_n_s32::<15>(vmovl_s16(v_quant_shift));
    let mut v_zbin_s32 = vmovl_s16(v_zbin);
    let mut v_eobmax = vdupq_n_s16(-1);

    let mut non_zero_count: isize = n_coeffs;

    debug_assert!(n_coeffs > 8);
    // Pre-scan pass
    let v_zbin_s32x = vdupq_lane_s32::<1>(vget_low_s32(v_zbin_s32));
    let mut i: isize = n_coeffs;
    loop {
        let v_coeff_a = load_coeff(i - 4);
        let v_coeff_b = load_coeff(i - 8);
        let v_abs_coeff_a = vabsq_s32(v_coeff_a);
        let v_abs_coeff_b = vabsq_s32(v_coeff_b);
        let v_mask_a = vcgeq_s32(v_abs_coeff_a, v_zbin_s32x);
        let v_mask_b = vcgeq_s32(v_abs_coeff_b, v_zbin_s32x);
        // If the coefficient is in the base ZBIN range, then discard.
        if sum_abs_coeff(v_mask_a).wrapping_add(sum_abs_coeff(v_mask_b)) == 0 {
            non_zero_count -= 8;
        } else {
            break;
        }
        i -= 8;
        if i <= 0 {
            break;
        }
    }

    let remaining_zcoeffs: isize = n_coeffs - non_zero_count;
    zero_tail(non_zero_count, remaining_zcoeffs as usize);

    // DC and first 3 AC
    let (q0, dq0, mut v_mask_lo) = quantize_4_vec(
        load_coeff(0),
        v_quant_s32,
        v_dequant_s32,
        v_round_s32,
        v_zbin_s32,
        v_quant_shift_s32,
        log_scale,
    );
    store_q(0, q0);
    store_dq(0, dq0);

    // overwrite the DC constants with AC constants
    v_round_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_round_s32));
    v_quant_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_quant_s32));
    v_dequant_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_dequant_s32));
    v_quant_shift_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_quant_shift_s32));
    v_zbin_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_zbin_s32));

    // 4 more AC
    let (q1, dq1, mut v_mask_hi) = quantize_4_vec(
        load_coeff(4),
        v_quant_s32,
        v_dequant_s32,
        v_round_s32,
        v_zbin_s32,
        v_quant_shift_s32,
        log_scale,
    );
    store_q(4, q1);
    store_dq(4, dq1);

    v_eobmax = get_max_lane_eob(load_iscan(0), v_eobmax, vcombine_u16(v_mask_lo, v_mask_hi));

    let mut base: isize = 0;
    let mut count: isize = non_zero_count - 8;
    while count > 0 {
        base += 8;
        let (ql, dql, ml) = quantize_4_vec(
            load_coeff(base),
            v_quant_s32,
            v_dequant_s32,
            v_round_s32,
            v_zbin_s32,
            v_quant_shift_s32,
            log_scale,
        );
        store_q(base, ql);
        store_dq(base, dql);
        v_mask_lo = ml;

        let (qh, dqh, mh) = quantize_4_vec(
            load_coeff(base + 4),
            v_quant_s32,
            v_dequant_s32,
            v_round_s32,
            v_zbin_s32,
            v_quant_shift_s32,
            log_scale,
        );
        store_q(base + 4, qh);
        store_dq(base + 4, dqh);
        v_mask_hi = mh;

        // Find the max lane eob for 8 coeffs.
        v_eobmax = get_max_lane_eob(
            load_iscan(base),
            v_eobmax,
            vcombine_u16(v_mask_lo, v_mask_hi),
        );
        count -= 8;
    }

    get_max_eob(v_eobmax)
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn dispatch_highbd_quantize_b(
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
    iscan: *const i16,
    log_scale: i32,
) {
    // SAFETY: forwarded from the exported RTCD entry points below, which
    // guarantee `n_coeffs > 8` (multiple of 8), 4-element parameter tables,
    // `n_coeffs`-element `coeff_ptr`/`iscan`/`qcoeff_ptr`/`dqcoeff_ptr`, and
    // writable `eob_ptr`.
    *eob_ptr = highbd_quantize_b_neon_impl(
        n_coeffs,
        vld1_s16(zbin_ptr),
        vld1_s16(round_ptr),
        vld1_s16(quant_ptr),
        vld1_s16(quant_shift_ptr),
        vld1_s16(dequant_ptr),
        log_scale,
        |off| vld1q_s32(coeff_ptr.offset(off)),
        |off| vld1q_s16(iscan.offset(off)),
        |off, v| vst1q_s32(qcoeff_ptr.offset(off), v),
        |off, v| vst1q_s32(dqcoeff_ptr.offset(off), v),
        |start, len| {
            core::ptr::write_bytes(qcoeff_ptr.offset(start), 0, len);
            core::ptr::write_bytes(dqcoeff_ptr.offset(start), 0, len);
        },
    );
}

macro_rules! highbd_quantize_b_entry {
    ($name:ident, $log_scale:literal) => {
        // SAFETY: caller guarantees `n_coeffs > 8` (multiple of 8), `zbin_ptr`,
        // `round_ptr`, `quant_ptr`, `quant_shift_ptr`, and `dequant_ptr` each point to
        // at least 4 readable `i16` values, `coeff_ptr` and `iscan` point to `n_coeffs`
        // readable elements, `qcoeff_ptr` and `dqcoeff_ptr` point to `n_coeffs`
        // writable elements, and `eob_ptr` is valid for writes.
        pub unsafe extern "C-unwind" fn $name(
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
            _scan: *const i16,
            iscan: *const i16,
        ) {
            dispatch_highbd_quantize_b(
                coeff_ptr, n_coeffs, zbin_ptr, round_ptr, quant_ptr, quant_shift_ptr,
                qcoeff_ptr, dqcoeff_ptr, dequant_ptr, eob_ptr, iscan, $log_scale,
            );
        }
    };
}

highbd_quantize_b_entry!(aom_highbd_quantize_b_neon, 0);
highbd_quantize_b_entry!(aom_highbd_quantize_b_32x32_neon, 1);
highbd_quantize_b_entry!(aom_highbd_quantize_b_64x64_neon, 2);

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_quantize_b_adaptive_neon_impl(
    n_coeffs: isize,
    v_zbin_no_scale: int16x4_t,
    v_round_no_scale: int16x4_t,
    v_quant: int16x4_t,
    v_quant_shift: int16x4_t,
    v_dequant: int16x4_t,
    zbin_01: [i16; 2],
    dequant_01: [i16; 2],
    log_scale: i32,
    mut load_coeff: impl FnMut(isize) -> int32x4_t,
    mut load_iscan: impl FnMut(isize) -> int16x8_t,
    mut store_q: impl FnMut(isize, int32x4_t),
    mut store_dq: impl FnMut(isize, int32x4_t),
    mut zero_tail: impl FnMut(isize, usize),
    mut read_scan: impl FnMut(isize) -> i16,
    mut read_coeff_scalar: impl FnMut(isize) -> tran_low_t,
    mut read_qcoeff_scalar: impl FnMut(isize) -> tran_low_t,
    mut zero_coeff_pair: impl FnMut(isize),
) -> u16 {
    let v_zero = vdup_n_s16(0);
    let v_round_select = vcgt_s16(vdup_n_s16(log_scale as i16), v_zero);
    let v_round_log_scale = vqrdmulh_n_s16(v_round_no_scale, (1i32 << (15 - log_scale)) as i16);
    let v_round = vbsl_s16(v_round_select, v_round_log_scale, v_round_no_scale);
    let v_zbin_log_scale = vqrdmulh_n_s16(v_zbin_no_scale, (1i32 << (15 - log_scale)) as i16);
    let v_zbin = vbsl_s16(v_round_select, v_zbin_log_scale, v_zbin_no_scale);
    let mut v_round_s32 = vmovl_s16(v_round);
    let mut v_quant_s32 = vshlq_n_s32::<15>(vmovl_s16(v_quant));
    let mut v_dequant_s32 = vmovl_s16(v_dequant);
    let mut v_quant_shift_s32 = vshlq_n_s32::<15>(vmovl_s16(v_quant_shift));
    let mut v_zbin_s32 = vmovl_s16(v_zbin);
    let mut v_eobmax = vdupq_n_s16(-1);
    let mut v_eobmin = vdupq_n_s16(n_coeffs as i16);

    debug_assert!(n_coeffs > 8);
    // Pre-scan pass
    let v_zbin_s32x = vdupq_lane_s32::<1>(vget_low_s32(v_zbin_s32));
    let prescan_add_1: i32 =
        ROUND_POWER_OF_TWO!(dequant_01[1] as i32 * EOB_FACTOR, 7 + AOM_QM_BITS);
    let v_zbin_prescan = vaddq_s32(v_zbin_s32x, vdupq_n_s32(prescan_add_1));
    let mut non_zero_count: isize = n_coeffs;
    let mut i: isize = n_coeffs;
    loop {
        let v_coeff_a = load_coeff(i - 4);
        let v_coeff_b = load_coeff(i - 8);
        let v_abs_coeff_a = vabsq_s32(v_coeff_a);
        let v_abs_coeff_b = vabsq_s32(v_coeff_b);
        let v_mask_a = vcgeq_s32(v_abs_coeff_a, v_zbin_prescan);
        let v_mask_b = vcgeq_s32(v_abs_coeff_b, v_zbin_prescan);
        // If the coefficient is in the base ZBIN range, then discard.
        if sum_abs_coeff(v_mask_a).wrapping_add(sum_abs_coeff(v_mask_b)) == 0 {
            non_zero_count -= 8;
        } else {
            break;
        }
        i -= 8;
        if i <= 0 {
            break;
        }
    }

    let remaining_zcoeffs: isize = n_coeffs - non_zero_count;
    zero_tail(non_zero_count, remaining_zcoeffs as usize);

    // DC and first 3 AC
    let (q0, dq0, mut v_mask_lo) = quantize_4_vec(
        load_coeff(0),
        v_quant_s32,
        v_dequant_s32,
        v_round_s32,
        v_zbin_s32,
        v_quant_shift_s32,
        log_scale,
    );
    store_q(0, q0);
    store_dq(0, dq0);

    // overwrite the DC constants with AC constants
    v_round_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_round_s32));
    v_quant_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_quant_s32));
    v_dequant_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_dequant_s32));
    v_quant_shift_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_quant_shift_s32));
    v_zbin_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_zbin_s32));

    // 4 more AC
    let (q1, dq1, mut v_mask_hi) = quantize_4_vec(
        load_coeff(4),
        v_quant_s32,
        v_dequant_s32,
        v_round_s32,
        v_zbin_s32,
        v_quant_shift_s32,
        log_scale,
    );
    store_q(4, q1);
    store_dq(4, dq1);

    get_min_max_lane_eob(
        load_iscan(0),
        &mut v_eobmin,
        &mut v_eobmax,
        vcombine_u16(v_mask_lo, v_mask_hi),
        n_coeffs,
    );

    let mut base: isize = 0;
    let mut count: isize = non_zero_count - 8;
    while count > 0 {
        base += 8;
        let (ql, dql, ml) = quantize_4_vec(
            load_coeff(base),
            v_quant_s32,
            v_dequant_s32,
            v_round_s32,
            v_zbin_s32,
            v_quant_shift_s32,
            log_scale,
        );
        store_q(base, ql);
        store_dq(base, dql);
        v_mask_lo = ml;

        let (qh, dqh, mh) = quantize_4_vec(
            load_coeff(base + 4),
            v_quant_s32,
            v_dequant_s32,
            v_round_s32,
            v_zbin_s32,
            v_quant_shift_s32,
            log_scale,
        );
        store_q(base + 4, qh);
        store_dq(base + 4, dqh);
        v_mask_hi = mh;

        get_min_max_lane_eob(
            load_iscan(base),
            &mut v_eobmin,
            &mut v_eobmax,
            vcombine_u16(v_mask_lo, v_mask_hi),
            n_coeffs,
        );
        count -= 8;
    }

    // `int eob = get_max_eob(v_eobmax);` converts the uint16_t result to int.
    let mut eob: i32 = get_max_eob(v_eobmax) as i32;

    let first: i32 = get_min_eob(v_eobmin) as i32;
    if eob >= 0 && first == eob {
        let rc: i32 = read_scan(eob as isize) as i32;
        let idx = base + rc as isize;
        let qv = read_qcoeff_scalar(idx);
        if qv == 1 || qv == -1 {
            let zbins: [i32; 2] = [
                ROUND_POWER_OF_TWO!(zbin_01[0] as i32, log_scale),
                ROUND_POWER_OF_TWO!(zbin_01[1] as i32, log_scale),
            ];
            let nzbins: [i32; 2] = [zbins[0] * -1, zbins[1] * -1];
            let wt: qm_val_t = (1 << AOM_QM_BITS) as qm_val_t;
            let coeff: i32 = read_coeff_scalar(idx) * wt as i32;
            let factor: i32 = EOB_FACTOR + SKIP_EOB_FACTOR_ADJUST;
            let is_ac = (rc != 0) as usize;
            let prescan_add_val: i32 =
                ROUND_POWER_OF_TWO!(dequant_01[is_ac] as i32 * factor, 7);
            if coeff < (zbins[is_ac] * (1 << AOM_QM_BITS) + prescan_add_val)
                && coeff > (nzbins[is_ac] * (1 << AOM_QM_BITS) - prescan_add_val)
            {
                zero_coeff_pair(idx);
                eob = -1;
            }
        }
    }
    (eob + 1) as u16
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn dispatch_highbd_quantize_b_adaptive(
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
    log_scale: i32,
) {
    // SAFETY: forwarded from the exported adaptive RTCD entry points below,
    // which guarantee `n_coeffs > 8` (multiple of 8), 4-element parameter
    // tables, `n_coeffs`-element `scan` and `iscan` (with `scan` entries in
    // `0..n_coeffs`), `coeff_ptr`, `qcoeff_ptr`, and `dqcoeff_ptr` covering
    // `< 2 * n_coeffs - 8` elements (the upstream-matching single-coefficient
    // path indexes `base + scan[eob]` where `base <= n_coeffs - 8`), that the
    // `qcoeff_ptr` element read in the single-coefficient path is already
    // initialized, and that `eob_ptr` is valid for writes.
    *eob_ptr = highbd_quantize_b_adaptive_neon_impl(
        n_coeffs,
        vld1_s16(zbin_ptr),
        vld1_s16(round_ptr),
        vld1_s16(quant_ptr),
        vld1_s16(quant_shift_ptr),
        vld1_s16(dequant_ptr),
        [*zbin_ptr, *zbin_ptr.add(1)],
        [*dequant_ptr, *dequant_ptr.add(1)],
        log_scale,
        |off| vld1q_s32(coeff_ptr.offset(off)),
        |off| vld1q_s16(iscan.offset(off)),
        |off, v| vst1q_s32(qcoeff_ptr.offset(off), v),
        |off, v| vst1q_s32(dqcoeff_ptr.offset(off), v),
        |start, len| {
            core::ptr::write_bytes(qcoeff_ptr.offset(start), 0, len);
            core::ptr::write_bytes(dqcoeff_ptr.offset(start), 0, len);
        },
        |idx| *scan.offset(idx),
        |idx| *coeff_ptr.offset(idx),
        |idx| *qcoeff_ptr.offset(idx),
        |idx| {
            *qcoeff_ptr.offset(idx) = 0;
            *dqcoeff_ptr.offset(idx) = 0;
        },
    );
}

macro_rules! highbd_quantize_b_adaptive_entry {
    ($name:ident, $log_scale:literal) => {
        // SAFETY: caller guarantees `n_coeffs > 8` (multiple of 8), `zbin_ptr`,
        // `round_ptr`, `quant_ptr`, `quant_shift_ptr`, and `dequant_ptr` each point to
        // at least 4 readable `i16` values, `scan` and `iscan` point to `n_coeffs`
        // readable elements (with `scan` entries in `0..n_coeffs`), `coeff_ptr` is
        // readable and `qcoeff_ptr`/`dqcoeff_ptr` are writable for `< 2 * n_coeffs - 8`
        // elements (because the upstream-matching single-coefficient path indexes
        // `base + scan[eob]` where `base <= n_coeffs - 8`), the `qcoeff_ptr` element
        // read in the single-coefficient path is already initialized, and `eob_ptr` is
        // valid for writes.
        pub unsafe extern "C-unwind" fn $name(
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
            dispatch_highbd_quantize_b_adaptive(
                coeff_ptr, n_coeffs, zbin_ptr, round_ptr, quant_ptr, quant_shift_ptr,
                qcoeff_ptr, dqcoeff_ptr, dequant_ptr, eob_ptr, scan, iscan, $log_scale,
            );
        }
    };
}

highbd_quantize_b_adaptive_entry!(aom_highbd_quantize_b_adaptive_neon, 0);
highbd_quantize_b_adaptive_entry!(aom_highbd_quantize_b_32x32_adaptive_neon, 1);
highbd_quantize_b_adaptive_entry!(aom_highbd_quantize_b_64x64_adaptive_neon, 2);
