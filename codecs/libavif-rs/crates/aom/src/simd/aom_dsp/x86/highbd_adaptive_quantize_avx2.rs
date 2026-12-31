/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/x86/highbd_adaptive_quantize_avx2.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -mavx2. The selected
// configuration has CONFIG_REALTIME_ONLY=0 and SKIP_EOB_FACTOR_ADJUST set.
//
// log_scale is a local constant of each exported function, so it becomes the
// const generic LOG_SCALE of the helpers that shift by it, and the shift
// argument of highbd_mul_shift_avx2() becomes the const generic SHIFT. Rust
// cannot derive `16 - log_scale` from a const generic, so
// highbd_calculate_qcoeff_avx2() takes it as QSHIFT, checked against
// LOG_SCALE at compile time.
use crate::types::{qm_val_t, tran_low_t};
use core::arch::x86_64::*;
use core::mem::MaybeUninit;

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

// aom_dsp/aom_dsp_common.h
macro_rules! AOMSIGN {
    ($x:expr) => {
        ($x) >> 31
    };
}

#[inline]
#[target_feature(enable = "avx2")]
fn load_aq_avx2_i16x8_to_i32x8(s: &[i16; 8]) -> __m256i {
    _mm256_cvtepi16_epi32(_mm_setr_epi16(
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
    ))
}

#[inline]
#[target_feature(enable = "avx2")]
fn load_aq_avx2_i16x16(s: &[i16; 16]) -> __m256i {
    _mm256_setr_epi16(
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7], s[8], s[9], s[10], s[11], s[12], s[13],
        s[14], s[15],
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn load_aq_avx2_i32x8(s: &[tran_low_t; 8]) -> __m256i {
    _mm256_setr_epi32(s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7])
}

#[inline]
#[target_feature(enable = "avx2")]
fn store_aq_avx2_i32x8(dst: &mut [MaybeUninit<tran_low_t>; 8], v: __m256i) {
    let lo = _mm256_castsi256_si128(v);
    let hi = _mm256_extracti128_si256::<1>(v);
    dst[0].write(_mm_extract_epi32::<0>(lo));
    dst[1].write(_mm_extract_epi32::<1>(lo));
    dst[2].write(_mm_extract_epi32::<2>(lo));
    dst[3].write(_mm_extract_epi32::<3>(lo));
    dst[4].write(_mm_extract_epi32::<0>(hi));
    dst[5].write(_mm_extract_epi32::<1>(hi));
    dst[6].write(_mm_extract_epi32::<2>(hi));
    dst[7].write(_mm_extract_epi32::<3>(hi));
}

#[inline]
#[target_feature(enable = "avx2")]
fn aq_avx2_non_zero_count(mask: __m256i) -> i32 {
    let temp = _mm_max_epi16(
        _mm256_castsi256_si128(mask),
        _mm256_extracti128_si256::<1>(mask),
    );
    let m0 = _mm_max_epi16(_mm_unpackhi_epi64(temp, temp), temp);
    let m1 = _mm_max_epi16(_mm_shuffle_epi32::<1>(m0), m0);
    let m2 = _mm_max_epi16(_mm_srli_epi32::<16>(m1), m1);
    _mm_extract_epi16::<0>(m2) + 1
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_update_mask1_avx2(
    cmp_mask: __m256i,
    iscan_chunk: &[i16; 16],
    is_found: &mut i32,
    mask: &mut __m256i,
) {
    let mut temp_mask = _mm256_setzero_si256();
    if _mm256_movemask_epi8(cmp_mask) != 0 {
        let iscan = load_aq_avx2_i16x16(iscan_chunk);
        temp_mask = _mm256_and_si256(cmp_mask, iscan);
        *is_found = 1;
    }
    *mask = _mm256_max_epi16(temp_mask, *mask);
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_update_mask0_avx2(
    qcoeff0: __m256i,
    qcoeff1: __m256i,
    threshold: &[__m256i; 2],
    iscan_chunk: &[i16; 16],
    is_found: &mut i32,
    mask: &mut __m256i,
) {
    let cmp_mask0 = _mm256_cmpgt_epi32(_mm256_slli_epi32::<AOM_QM_BITS>(qcoeff0), threshold[0]);
    let cmp_mask1 = _mm256_cmpgt_epi32(_mm256_slli_epi32::<AOM_QM_BITS>(qcoeff1), threshold[1]);
    let packed = _mm256_permute4x64_epi64::<0xd8>(_mm256_packs_epi32(cmp_mask0, cmp_mask1));
    highbd_update_mask1_avx2(packed, iscan_chunk, is_found, mask);
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_mul_shift_avx2<const SHIFT: i32>(x: __m256i, y: __m256i) -> __m256i {
    let prod_lo = _mm256_srli_epi64::<SHIFT>(_mm256_mul_epi32(x, y));
    let prod_hi = _mm256_mul_epi32(_mm256_srli_epi64::<32>(x), _mm256_srli_epi64::<32>(y));
    let prod_hi = _mm256_slli_epi64::<32>(_mm256_srli_epi64::<SHIFT>(prod_hi));
    _mm256_blend_epi32::<0xaa>(prod_lo, prod_hi)
}

// QSHIFT is 16 - log_scale.
#[inline]
#[target_feature(enable = "avx2")]
fn highbd_calculate_qcoeff_avx2<const LOG_SCALE: i32, const QSHIFT: i32>(
    coeff: &mut __m256i,
    round: __m256i,
    quant: __m256i,
    shift: __m256i,
) {
    const { assert!(QSHIFT == 16 - LOG_SCALE) };
    let qcoeff = _mm256_add_epi32(*coeff, round);
    let tmp = highbd_mul_shift_avx2::<16>(qcoeff, quant);
    let qcoeff = _mm256_add_epi32(tmp, qcoeff);
    *coeff = highbd_mul_shift_avx2::<QSHIFT>(qcoeff, shift);
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_calculate_dqcoeff_avx2<const LOG_SCALE: i32>(
    qcoeff: __m256i,
    dequant: __m256i,
) -> __m256i {
    if LOG_SCALE == 0 {
        _mm256_mullo_epi32(qcoeff, dequant)
    } else {
        let abs_coeff = highbd_mul_shift_avx2::<LOG_SCALE>(_mm256_abs_epi32(qcoeff), dequant);
        _mm256_sign_epi32(abs_coeff, qcoeff)
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_store_coefficients_avx2(
    coeff0: __m256i,
    coeff1: __m256i,
    dst: &mut [MaybeUninit<tran_low_t>; 16],
) {
    let (halves, _) = dst.as_chunks_mut::<8>();
    store_aq_avx2_i32x8(&mut halves[0], coeff0);
    store_aq_avx2_i32x8(&mut halves[1], coeff1);
}

#[inline]
#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
fn highbd_quantize_b_adaptive_loop_avx2<const LOG_SCALE: i32, const QSHIFT: i32>(
    coeff: &[tran_low_t],
    zbin_s: &[i16; 8],
    round_s: &[i16; 8],
    quant_s: &[i16; 8],
    quant_shift_s: &[i16; 8],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    dequant_s: &[i16; 8],
    iscan: &[i16],
) -> (i32, i32, [i32; 2]) {
    let mut non_zero_count: i32 = 0;
    let mut non_zero_count_prescan_add_zero: i32 = 0;
    let mut is_found0: i32 = 0;
    let mut is_found1: i32 = 0;
    let zero = _mm256_setzero_si256();
    let mut mask0 = zero;
    let mut mask1 = zero;

    let zbins: [i32; 2] = if LOG_SCALE == 0 {
        [zbin_s[0] as i32, zbin_s[1] as i32]
    } else {
        [
            ROUND_POWER_OF_TWO!(zbin_s[0] as i32, LOG_SCALE),
            ROUND_POWER_OF_TWO!(zbin_s[1] as i32, LOG_SCALE),
        ]
    };
    let wt: qm_val_t = (1 << AOM_QM_BITS) as qm_val_t;
    let mut thresh = [0i32; 2];
    for i in 0..2 {
        let prescan_add = ROUND_POWER_OF_TWO!(dequant_s[i] as i32 * EOB_FACTOR, 7);
        thresh[i] = (zbins[i] * wt as i32 + prescan_add) - 1;
    }
    let mut threshold = [zero; 2];
    threshold[0] = _mm256_set1_epi32(thresh[0]);
    threshold[1] = _mm256_set1_epi32(thresh[1]);
    threshold[0] = _mm256_blend_epi32::<0xfe>(threshold[0], threshold[1]);

    let mut zbin = load_aq_avx2_i16x8_to_i32x8(zbin_s);
    let mut round = load_aq_avx2_i16x8_to_i32x8(round_s);
    let mut quant = load_aq_avx2_i16x8_to_i32x8(quant_s);
    let mut dequant = load_aq_avx2_i16x8_to_i32x8(dequant_s);
    let mut shift = load_aq_avx2_i16x8_to_i32x8(quant_shift_s);
    let one = _mm256_set1_epi32(1);
    if LOG_SCALE == 0 {
        zbin = _mm256_sub_epi32(zbin, one);
    } else {
        let log_scale_vec = _mm256_set1_epi32(LOG_SCALE);
        zbin = _mm256_sub_epi32(
            _mm256_srli_epi32::<LOG_SCALE>(_mm256_add_epi32(zbin, log_scale_vec)),
            one,
        );
        round = _mm256_srli_epi32::<LOG_SCALE>(_mm256_add_epi32(round, log_scale_vec));
    }

    let broadcast_ac = |v: __m256i| -> __m256i {
        if LOG_SCALE == 0 {
            _mm256_unpackhi_epi64(v, v)
        } else {
            _mm256_permute2x128_si256::<0x11>(v, v)
        }
    };

    let mut c_chunks = coeff.as_chunks::<16>().0.iter();
    let mut q_chunks = qcoeff.as_chunks_mut::<16>().0.iter_mut();
    let mut dq_chunks = dqcoeff.as_chunks_mut::<16>().0.iter_mut();
    let mut i_chunks = iscan.as_chunks::<16>().0.iter();

    // Do DC and first 15 AC.
    if let (Some(c), Some(q), Some(dq), Some(isc)) = (
        c_chunks.next(),
        q_chunks.next(),
        dq_chunks.next(),
        i_chunks.next(),
    ) {
        let (c_halves, _) = c.as_chunks::<8>();
        let coeff0 = load_aq_avx2_i32x8(&c_halves[0]);
        let mut qcoeff0 = _mm256_abs_epi32(coeff0);
        let coeff1 = load_aq_avx2_i32x8(&c_halves[1]);
        let mut qcoeff1 = _mm256_abs_epi32(coeff1);
        highbd_update_mask0_avx2(qcoeff0, qcoeff1, &threshold, isc, &mut is_found0, &mut mask0);
        let temp0 = _mm256_cmpgt_epi32(qcoeff0, zbin);
        zbin = broadcast_ac(zbin);
        let temp1 = _mm256_cmpgt_epi32(qcoeff1, zbin);
        let cmp_mask = _mm256_permute4x64_epi64::<0xd8>(_mm256_packs_epi32(temp0, temp1));
        highbd_update_mask1_avx2(cmp_mask, isc, &mut is_found1, &mut mask1);
        threshold[0] = threshold[1];
        if _mm256_movemask_epi8(cmp_mask) == 0 {
            highbd_store_coefficients_avx2(zero, zero, q);
            highbd_store_coefficients_avx2(zero, zero, dq);
            round = broadcast_ac(round);
            quant = broadcast_ac(quant);
            shift = broadcast_ac(shift);
            dequant = broadcast_ac(dequant);
        } else {
            highbd_calculate_qcoeff_avx2::<LOG_SCALE, QSHIFT>(&mut qcoeff0, round, quant, shift);
            round = broadcast_ac(round);
            quant = broadcast_ac(quant);
            shift = broadcast_ac(shift);
            highbd_calculate_qcoeff_avx2::<LOG_SCALE, QSHIFT>(&mut qcoeff1, round, quant, shift);
            qcoeff0 = _mm256_and_si256(_mm256_sign_epi32(qcoeff0, coeff0), temp0);
            qcoeff1 = _mm256_and_si256(_mm256_sign_epi32(qcoeff1, coeff1), temp1);
            highbd_store_coefficients_avx2(qcoeff0, qcoeff1, q);
            let dq0 = highbd_calculate_dqcoeff_avx2::<LOG_SCALE>(qcoeff0, dequant);
            dequant = broadcast_ac(dequant);
            let dq1 = highbd_calculate_dqcoeff_avx2::<LOG_SCALE>(qcoeff1, dequant);
            highbd_store_coefficients_avx2(dq0, dq1, dq);
        }
    }

    // AC only loop.
    for (((c, q), dq), isc) in c_chunks.zip(q_chunks).zip(dq_chunks).zip(i_chunks) {
        let (c_halves, _) = c.as_chunks::<8>();
        let coeff0 = load_aq_avx2_i32x8(&c_halves[0]);
        let mut qcoeff0 = _mm256_abs_epi32(coeff0);
        let coeff1 = load_aq_avx2_i32x8(&c_halves[1]);
        let mut qcoeff1 = _mm256_abs_epi32(coeff1);
        highbd_update_mask0_avx2(qcoeff0, qcoeff1, &threshold, isc, &mut is_found0, &mut mask0);
        let temp0 = _mm256_cmpgt_epi32(qcoeff0, zbin);
        let temp1 = _mm256_cmpgt_epi32(qcoeff1, zbin);
        let cmp_mask = _mm256_permute4x64_epi64::<0xd8>(_mm256_packs_epi32(temp0, temp1));
        highbd_update_mask1_avx2(cmp_mask, isc, &mut is_found1, &mut mask1);
        if _mm256_movemask_epi8(cmp_mask) == 0 {
            highbd_store_coefficients_avx2(zero, zero, q);
            highbd_store_coefficients_avx2(zero, zero, dq);
            continue;
        }
        highbd_calculate_qcoeff_avx2::<LOG_SCALE, QSHIFT>(&mut qcoeff0, round, quant, shift);
        highbd_calculate_qcoeff_avx2::<LOG_SCALE, QSHIFT>(&mut qcoeff1, round, quant, shift);
        qcoeff0 = _mm256_and_si256(_mm256_sign_epi32(qcoeff0, coeff0), temp0);
        qcoeff1 = _mm256_and_si256(_mm256_sign_epi32(qcoeff1, coeff1), temp1);
        highbd_store_coefficients_avx2(qcoeff0, qcoeff1, q);
        let dq0 = highbd_calculate_dqcoeff_avx2::<LOG_SCALE>(qcoeff0, dequant);
        let dq1 = highbd_calculate_dqcoeff_avx2::<LOG_SCALE>(qcoeff1, dequant);
        highbd_store_coefficients_avx2(dq0, dq1, dq);
    }

    if is_found0 != 0 {
        non_zero_count = aq_avx2_non_zero_count(mask0);
    }
    if is_found1 != 0 {
        non_zero_count_prescan_add_zero = aq_avx2_non_zero_count(mask1);
    }
    (non_zero_count, non_zero_count_prescan_add_zero, zbins)
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn finalize_adaptive_eob_avx2(
    coeff: &[tran_low_t],
    qcoeff: &mut [tran_low_t],
    dqcoeff: &mut [tran_low_t],
    dequant: &[i16; 8],
    scan: &[i16],
    zbins: [i32; 2],
    non_zero_count: i32,
    non_zero_count_prescan_add_zero: i32,
) -> u16 {
    let wt: qm_val_t = (1 << AOM_QM_BITS) as qm_val_t;
    let mut eob: i32 = -1;
    let mut first: i32 = -1;

    let mut i = non_zero_count_prescan_add_zero - 1;
    while i >= non_zero_count {
        let rc = scan[i as usize] as usize;
        qcoeff[rc] = 0;
        dqcoeff[rc] = 0;
        i -= 1;
    }

    let mut i = non_zero_count - 1;
    while i >= 0 {
        let rc = scan[i as usize] as usize;
        if qcoeff[rc] != 0 {
            eob = i;
            break;
        }
        i -= 1;
    }

    let mut out_eob = (eob + 1) as u16;
    for i in 0..non_zero_count {
        let rc = scan[i as usize] as usize;
        if qcoeff[rc] != 0 {
            first = i;
            break;
        }
    }
    if (out_eob as i32 - 1) >= 0 && first == (out_eob as i32 - 1) {
        let rc = scan[(out_eob as i32 - 1) as usize] as usize;
        if qcoeff[rc] == 1 || qcoeff[rc] == -1 {
            let c: i32 = coeff[rc] * wt as i32;
            let coeff_sign: i32 = AOMSIGN!(c);
            let abs_coeff: i32 = (c ^ coeff_sign) - coeff_sign;
            let factor: i32 = EOB_FACTOR + SKIP_EOB_FACTOR_ADJUST;
            let prescan_add_val: i32 =
                ROUND_POWER_OF_TWO!(dequant[(rc != 0) as usize] as i32 * factor, 7);
            if abs_coeff < (zbins[(rc != 0) as usize] * (1 << AOM_QM_BITS) + prescan_add_val) {
                qcoeff[rc] = 0;
                dqcoeff[rc] = 0;
                out_eob = 0;
            }
        }
    }
    out_eob
}

#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_adaptive_avx2(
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
    // SAFETY: caller guarantees `n_coeffs >= 16` is a multiple of 16, `coeff_ptr`, `scan`, and
    // `iscan` each point to `n_coeffs` initialized elements (with `scan` indices in `0..n_coeffs`),
    // `zbin_ptr`/`round_ptr`/`quant_ptr`/`quant_shift_ptr`/`dequant_ptr` each point to 8
    // initialized `i16` values, `qcoeff_ptr` and `dqcoeff_ptr` each point to `n_coeffs` writable
    // (possibly uninitialized) `tran_low_t` slots not aliasing each other or inputs, and `eob_ptr`
    // is valid for a write. The loop initializes every slot in `0..n_coeffs` before `finalize`
    // reads `qcoeff`/`dqcoeff`.
    let n = n_coeffs.max(0) as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let scan_s = core::slice::from_raw_parts(scan, n);
    let iscan_s = core::slice::from_raw_parts(iscan, n);
    let zbin = &*(zbin_ptr as *const [i16; 8]);
    let round = &*(round_ptr as *const [i16; 8]);
    let quant = &*(quant_ptr as *const [i16; 8]);
    let quant_shift = &*(quant_shift_ptr as *const [i16; 8]);
    let dequant = &*(dequant_ptr as *const [i16; 8]);
    let (nz, nz_zero, zbins) = highbd_quantize_b_adaptive_loop_avx2::<0, 16>(
        coeff,
        zbin,
        round,
        quant,
        quant_shift,
        core::slice::from_raw_parts_mut(qcoeff_ptr as *mut MaybeUninit<tran_low_t>, n),
        core::slice::from_raw_parts_mut(dqcoeff_ptr as *mut MaybeUninit<tran_low_t>, n),
        dequant,
        iscan_s,
    );
    *eob_ptr = finalize_adaptive_eob_avx2(
        coeff,
        core::slice::from_raw_parts_mut(qcoeff_ptr, n),
        core::slice::from_raw_parts_mut(dqcoeff_ptr, n),
        dequant,
        scan_s,
        zbins,
        nz,
        nz_zero,
    );
}

#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_32x32_adaptive_avx2(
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
    // SAFETY: caller guarantees `n_coeffs >= 16` is a multiple of 16, `coeff_ptr`, `scan`, and
    // `iscan` each point to `n_coeffs` initialized elements (with `scan` indices in `0..n_coeffs`),
    // `zbin_ptr`/`round_ptr`/`quant_ptr`/`quant_shift_ptr`/`dequant_ptr` each point to 8
    // initialized `i16` values, `qcoeff_ptr` and `dqcoeff_ptr` each point to `n_coeffs` writable
    // (possibly uninitialized) `tran_low_t` slots not aliasing each other or inputs, and `eob_ptr`
    // is valid for a write. The loop initializes every slot in `0..n_coeffs` before `finalize`
    // reads `qcoeff`/`dqcoeff`.
    let n = n_coeffs.max(0) as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let scan_s = core::slice::from_raw_parts(scan, n);
    let iscan_s = core::slice::from_raw_parts(iscan, n);
    let zbin = &*(zbin_ptr as *const [i16; 8]);
    let round = &*(round_ptr as *const [i16; 8]);
    let quant = &*(quant_ptr as *const [i16; 8]);
    let quant_shift = &*(quant_shift_ptr as *const [i16; 8]);
    let dequant = &*(dequant_ptr as *const [i16; 8]);
    let (nz, nz_zero, zbins) = highbd_quantize_b_adaptive_loop_avx2::<1, { 16 - 1 }>(
        coeff,
        zbin,
        round,
        quant,
        quant_shift,
        core::slice::from_raw_parts_mut(qcoeff_ptr as *mut MaybeUninit<tran_low_t>, n),
        core::slice::from_raw_parts_mut(dqcoeff_ptr as *mut MaybeUninit<tran_low_t>, n),
        dequant,
        iscan_s,
    );
    *eob_ptr = finalize_adaptive_eob_avx2(
        coeff,
        core::slice::from_raw_parts_mut(qcoeff_ptr, n),
        core::slice::from_raw_parts_mut(dqcoeff_ptr, n),
        dequant,
        scan_s,
        zbins,
        nz,
        nz_zero,
    );
}
