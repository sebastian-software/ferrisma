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

// Translated by hand from upstream/aom/aom_dsp/x86/highbd_adaptive_quantize_sse2.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -msse2. The selected
// configuration has CONFIG_REALTIME_ONLY=0 and SKIP_EOB_FACTOR_ADJUST set.
//
// Only aom_highbd_quantize_b_64x64_adaptive_sse2() and the helpers it uses are
// translated: the 16x16 and 32x32 variants have AVX2 counterparts in
// highbd_adaptive_quantize_avx2.rs, and the kernel set takes the highest
// variant up to AVX2 (ADR 0058).
//
// log_scale is a local constant, so it becomes the const generic LOG_SCALE of
// the helpers that shift by it, and the shift argument of
// highbd_mul_shift_sse2() becomes the const generic SHIFT. Rust cannot derive
// `16 - log_scale` from a const generic, so highbd_calculate_qcoeff() takes it
// as QSHIFT, checked against LOG_SCALE at compile time.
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
#[target_feature(enable = "sse2")]
fn highbd_invert_sign_64bit_sse2(mut a: __m128i, sign: __m128i) -> __m128i {
    a = _mm_xor_si128(a, sign);
    _mm_sub_epi64(a, sign)
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_mul_shift_sse2<const SHIFT: i32>(x: __m128i, y: __m128i) -> __m128i {
    let sign = _mm_srai_epi32::<31>(y);
    let sign_lo = _mm_unpacklo_epi32(sign, sign);
    let sign_hi = _mm_unpackhi_epi32(sign, sign);
    let abs_y = _mm_sub_epi32(_mm_xor_si128(y, sign), sign);
    let mut prod_lo = _mm_mul_epu32(x, abs_y);
    let mut prod_hi = _mm_srli_epi64::<32>(x);
    let mult_hi = _mm_srli_epi64::<32>(abs_y);
    prod_hi = _mm_mul_epu32(prod_hi, mult_hi);
    prod_lo = highbd_invert_sign_64bit_sse2(prod_lo, sign_lo);
    prod_hi = highbd_invert_sign_64bit_sse2(prod_hi, sign_hi);

    prod_lo = _mm_srli_epi64::<SHIFT>(prod_lo);
    let mask = _mm_set_epi32(0, -1, 0, -1);
    prod_lo = _mm_and_si128(prod_lo, mask);
    prod_hi = _mm_srli_epi64::<SHIFT>(prod_hi);

    prod_hi = _mm_slli_epi64::<32>(prod_hi);
    _mm_or_si128(prod_lo, prod_hi)
}

// QSHIFT is 16 - log_scale.
#[inline]
#[target_feature(enable = "sse2")]
fn highbd_calculate_qcoeff<const LOG_SCALE: i32, const QSHIFT: i32>(
    coeff: &mut __m128i, round: &__m128i, quant: &__m128i, shift: &__m128i) {
    const { assert!(QSHIFT == 16 - LOG_SCALE) };
    let mut qcoeff: __m128i = _mm_add_epi32(*coeff, *round);
    let tmp = highbd_mul_shift_sse2::<16>(qcoeff, *quant);
    qcoeff = _mm_add_epi32(tmp, qcoeff);
    *coeff = highbd_mul_shift_sse2::<QSHIFT>(qcoeff, *shift);
}

#[inline]
#[target_feature(enable = "sse2")]
fn load_aq_sse2_i16x8(s: &[i16; 8]) -> __m128i {
    _mm_setr_epi16(s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7])
}

#[inline]
#[target_feature(enable = "sse2")]
fn load_aq_sse2_i32x4(s: &[i32; 4]) -> __m128i {
    _mm_setr_epi32(s[0], s[1], s[2], s[3])
}

#[inline]
#[target_feature(enable = "sse2")]
fn store_aq_sse2_i32x4(dst: &mut [MaybeUninit<tran_low_t>; 4], v: __m128i) {
    dst[0].write(_mm_cvtsi128_si32(v));
    dst[1].write(_mm_cvtsi128_si32(_mm_srli_si128::<4>(v)));
    dst[2].write(_mm_cvtsi128_si32(_mm_srli_si128::<8>(v)));
    dst[3].write(_mm_cvtsi128_si32(_mm_srli_si128::<12>(v)));
}

#[inline]
#[target_feature(enable = "sse2")]
fn aq_sse2_invert_sign_32(a: __m128i, sign: __m128i) -> __m128i {
    _mm_sub_epi32(_mm_xor_si128(a, sign), sign)
}

#[inline]
#[target_feature(enable = "sse2")]
fn aq_sse2_non_zero_count(mask: __m128i) -> i32 {
    let m0 = _mm_max_epi16(_mm_unpackhi_epi64(mask, mask), mask);
    let m1 = _mm_max_epi16(_mm_shuffle_epi32::<1>(m0), m0);
    let m2 = _mm_max_epi16(_mm_srli_epi32::<16>(m1), m1);
    _mm_extract_epi16::<0>(m2) + 1
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_update_mask1(
    cmp_mask0: __m128i,
    iscan_chunk: &[i16; 8],
    is_found: &mut i32,
    mask: &mut __m128i,
) {
    let mut temp_mask = _mm_setzero_si128();
    if _mm_movemask_epi8(cmp_mask0) != 0 {
        let iscan0 = load_aq_sse2_i16x8(iscan_chunk);
        temp_mask = _mm_and_si128(cmp_mask0, iscan0);
        *is_found = 1;
    }
    *mask = _mm_max_epi16(temp_mask, *mask);
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_update_mask0(
    qcoeff0: __m128i,
    qcoeff1: __m128i,
    threshold: &[__m128i; 2],
    iscan_chunk: &[i16; 8],
    is_found: &mut i32,
    mask: &mut __m128i,
) {
    let cmp_mask0 = _mm_cmpgt_epi32(_mm_slli_epi32::<AOM_QM_BITS>(qcoeff0), threshold[0]);
    let cmp_mask1 = _mm_cmpgt_epi32(_mm_slli_epi32::<AOM_QM_BITS>(qcoeff1), threshold[1]);
    let packed = _mm_packs_epi32(cmp_mask0, cmp_mask1);
    highbd_update_mask1(packed, iscan_chunk, is_found, mask);
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_calculate_dqcoeff<const LOG_SCALE: i32>(qcoeff: __m128i, dequant: __m128i) -> __m128i {
    let coeff_sign = _mm_srai_epi32::<31>(qcoeff);
    let abs_coeff = _mm_sub_epi32(_mm_xor_si128(qcoeff, coeff_sign), coeff_sign);
    let abs_coeff = highbd_mul_shift_sse2::<LOG_SCALE>(abs_coeff, dequant);
    _mm_sub_epi32(_mm_xor_si128(abs_coeff, coeff_sign), coeff_sign)
}

#[inline]
#[target_feature(enable = "sse2")]
#[allow(clippy::too_many_arguments)]
fn highbd_quantize_b_64x64_adaptive_loop_sse2(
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
    const LOG_SCALE: i32 = 2;
    let mut non_zero_count: i32 = 0;
    let mut non_zero_count_prescan_add_zero: i32 = 0;
    let mut is_found0: i32 = 0;
    let mut is_found1: i32 = 0;
    let zero = _mm_setzero_si128();
    let one = _mm_set1_epi32(1);
    let log_scale_vec = _mm_set1_epi32(LOG_SCALE);
    let mut mask0 = zero;
    let mut mask1 = zero;

    let zbins: [i32; 2] = [
        ROUND_POWER_OF_TWO!(zbin_s[0] as i32, LOG_SCALE),
        ROUND_POWER_OF_TWO!(zbin_s[1] as i32, LOG_SCALE),
    ];
    let wt: qm_val_t = (1 << AOM_QM_BITS) as qm_val_t;
    let mut thresh = [0i32; 4];
    for i in 0..2 {
        let prescan_add = ROUND_POWER_OF_TWO!(dequant_s[i] as i32 * EOB_FACTOR, 7);
        thresh[i] = (zbins[i] * wt as i32 + prescan_add) - 1;
    }
    thresh[2] = thresh[1];
    thresh[3] = thresh[1];
    let mut threshold = [zero; 2];
    threshold[0] = load_aq_sse2_i32x4(&thresh);
    threshold[1] = _mm_unpackhi_epi64(threshold[0], threshold[0]);

    let mut zbin = load_aq_sse2_i16x8(zbin_s);
    let mut round = load_aq_sse2_i16x8(round_s);
    let mut quant = load_aq_sse2_i16x8(quant_s);
    let mut dequant = load_aq_sse2_i16x8(dequant_s);
    let mut shift = load_aq_sse2_i16x8(quant_shift_s);

    zbin = _mm_unpacklo_epi16(zbin, _mm_srai_epi16::<15>(zbin));
    round = _mm_unpacklo_epi16(round, _mm_srai_epi16::<15>(round));
    quant = _mm_unpacklo_epi16(quant, _mm_srai_epi16::<15>(quant));
    dequant = _mm_unpacklo_epi16(dequant, _mm_srai_epi16::<15>(dequant));
    shift = _mm_unpacklo_epi16(shift, _mm_srai_epi16::<15>(shift));

    zbin = _mm_sub_epi32(_mm_srli_epi32::<LOG_SCALE>(_mm_add_epi32(zbin, log_scale_vec)), one);
    round = _mm_srli_epi32::<LOG_SCALE>(_mm_add_epi32(round, log_scale_vec));

    let mut c_chunks = coeff.as_chunks::<8>().0.iter();
    let mut q_chunks = qcoeff.as_chunks_mut::<8>().0.iter_mut();
    let mut dq_chunks = dqcoeff.as_chunks_mut::<8>().0.iter_mut();
    let mut i_chunks = iscan.as_chunks::<8>().0.iter();

    // Do DC and first 7 AC.
    if let (Some(c), Some(q), Some(dq), Some(isc)) = (
        c_chunks.next(),
        q_chunks.next(),
        dq_chunks.next(),
        i_chunks.next(),
    ) {
        let (c_halves, _) = c.as_chunks::<4>();
        let (q_halves, _) = q.as_chunks_mut::<4>();
        let (dq_halves, _) = dq.as_chunks_mut::<4>();
        let coeff0 = load_aq_sse2_i32x4(&c_halves[0]);
        let coeff1 = load_aq_sse2_i32x4(&c_halves[1]);
        let coeff0_sign = _mm_srai_epi32::<31>(coeff0);
        let coeff1_sign = _mm_srai_epi32::<31>(coeff1);
        let mut qcoeff0 = aq_sse2_invert_sign_32(coeff0, coeff0_sign);
        let mut qcoeff1 = aq_sse2_invert_sign_32(coeff1, coeff1_sign);

        highbd_update_mask0(qcoeff0, qcoeff1, &threshold, isc, &mut is_found0, &mut mask0);

        let cmp_mask0 = _mm_cmpgt_epi32(qcoeff0, zbin);
        zbin = _mm_unpackhi_epi64(zbin, zbin);
        let cmp_mask1 = _mm_cmpgt_epi32(qcoeff1, zbin);
        let cmp_mask = _mm_packs_epi32(cmp_mask0, cmp_mask1);
        highbd_update_mask1(cmp_mask, isc, &mut is_found1, &mut mask1);

        threshold[0] = threshold[1];
        let all_zero = _mm_or_si128(cmp_mask0, cmp_mask1);
        if _mm_movemask_epi8(all_zero) == 0 {
            store_aq_sse2_i32x4(&mut q_halves[0], zero);
            store_aq_sse2_i32x4(&mut q_halves[1], zero);
            store_aq_sse2_i32x4(&mut dq_halves[0], zero);
            store_aq_sse2_i32x4(&mut dq_halves[1], zero);

            round = _mm_unpackhi_epi64(round, round);
            quant = _mm_unpackhi_epi64(quant, quant);
            shift = _mm_unpackhi_epi64(shift, shift);
            dequant = _mm_unpackhi_epi64(dequant, dequant);
        } else {
            highbd_calculate_qcoeff::<LOG_SCALE, { 16 - LOG_SCALE }>(
                &mut qcoeff0,
                &round,
                &quant,
                &shift,
            );
            round = _mm_unpackhi_epi64(round, round);
            quant = _mm_unpackhi_epi64(quant, quant);
            shift = _mm_unpackhi_epi64(shift, shift);
            highbd_calculate_qcoeff::<LOG_SCALE, { 16 - LOG_SCALE }>(
                &mut qcoeff1,
                &round,
                &quant,
                &shift,
            );

            qcoeff0 = _mm_and_si128(aq_sse2_invert_sign_32(qcoeff0, coeff0_sign), cmp_mask0);
            qcoeff1 = _mm_and_si128(aq_sse2_invert_sign_32(qcoeff1, coeff1_sign), cmp_mask1);
            store_aq_sse2_i32x4(&mut q_halves[0], qcoeff0);
            store_aq_sse2_i32x4(&mut q_halves[1], qcoeff1);

            let dq0 = highbd_calculate_dqcoeff::<LOG_SCALE>(qcoeff0, dequant);
            dequant = _mm_unpackhi_epi64(dequant, dequant);
            let dq1 = highbd_calculate_dqcoeff::<LOG_SCALE>(qcoeff1, dequant);
            store_aq_sse2_i32x4(&mut dq_halves[0], dq0);
            store_aq_sse2_i32x4(&mut dq_halves[1], dq1);
        }
    }

    // AC only loop.
    for (((c, q), dq), isc) in c_chunks.zip(q_chunks).zip(dq_chunks).zip(i_chunks) {
        let (c_halves, _) = c.as_chunks::<4>();
        let (q_halves, _) = q.as_chunks_mut::<4>();
        let (dq_halves, _) = dq.as_chunks_mut::<4>();
        let coeff0 = load_aq_sse2_i32x4(&c_halves[0]);
        let coeff1 = load_aq_sse2_i32x4(&c_halves[1]);
        let coeff0_sign = _mm_srai_epi32::<31>(coeff0);
        let coeff1_sign = _mm_srai_epi32::<31>(coeff1);
        let mut qcoeff0 = aq_sse2_invert_sign_32(coeff0, coeff0_sign);
        let mut qcoeff1 = aq_sse2_invert_sign_32(coeff1, coeff1_sign);

        highbd_update_mask0(qcoeff0, qcoeff1, &threshold, isc, &mut is_found0, &mut mask0);

        let cmp_mask0 = _mm_cmpgt_epi32(qcoeff0, zbin);
        let cmp_mask1 = _mm_cmpgt_epi32(qcoeff1, zbin);
        let cmp_mask = _mm_packs_epi32(cmp_mask0, cmp_mask1);
        highbd_update_mask1(cmp_mask, isc, &mut is_found1, &mut mask1);

        let all_zero = _mm_or_si128(cmp_mask0, cmp_mask1);
        if _mm_movemask_epi8(all_zero) == 0 {
            store_aq_sse2_i32x4(&mut q_halves[0], zero);
            store_aq_sse2_i32x4(&mut q_halves[1], zero);
            store_aq_sse2_i32x4(&mut dq_halves[0], zero);
            store_aq_sse2_i32x4(&mut dq_halves[1], zero);
            continue;
        }
        highbd_calculate_qcoeff::<LOG_SCALE, { 16 - LOG_SCALE }>(
            &mut qcoeff0,
            &round,
            &quant,
            &shift,
        );
        highbd_calculate_qcoeff::<LOG_SCALE, { 16 - LOG_SCALE }>(
            &mut qcoeff1,
            &round,
            &quant,
            &shift,
        );
        qcoeff0 = _mm_and_si128(aq_sse2_invert_sign_32(qcoeff0, coeff0_sign), cmp_mask0);
        qcoeff1 = _mm_and_si128(aq_sse2_invert_sign_32(qcoeff1, coeff1_sign), cmp_mask1);
        store_aq_sse2_i32x4(&mut q_halves[0], qcoeff0);
        store_aq_sse2_i32x4(&mut q_halves[1], qcoeff1);

        let dq0 = highbd_calculate_dqcoeff::<LOG_SCALE>(qcoeff0, dequant);
        let dq1 = highbd_calculate_dqcoeff::<LOG_SCALE>(qcoeff1, dequant);
        store_aq_sse2_i32x4(&mut dq_halves[0], dq0);
        store_aq_sse2_i32x4(&mut dq_halves[1], dq1);
    }

    if is_found0 != 0 {
        non_zero_count = aq_sse2_non_zero_count(mask0);
    }
    if is_found1 != 0 {
        non_zero_count_prescan_add_zero = aq_sse2_non_zero_count(mask1);
    }
    (non_zero_count, non_zero_count_prescan_add_zero, zbins)
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn finalize_adaptive_64x64_eob_sse2(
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

#[target_feature(enable = "sse2")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_64x64_adaptive_sse2(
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
    // SAFETY: caller guarantees `n_coeffs >= 8` is a multiple of 8, `coeff_ptr`, `scan`, and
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
    let (nz, nz_zero, zbins) = highbd_quantize_b_64x64_adaptive_loop_sse2(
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
    *eob_ptr = finalize_adaptive_64x64_eob_sse2(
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

// SAFETY: `input` points to 4 rows of 4 `i16` values separated by `stride`
// elements and `output` points to 16 writable `tran_low_t` elements, matching
// the C ABI of `aom_fdct4x4` in `aom_dsp_rtcd_defs.pl`.
#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_fdct4x4_sse2(
    input: *const i16,
    output: *mut tran_low_t,
    stride: i32,
) {
    let s = stride as isize;
    let rows = core::array::from_fn(|r| {
        let row_ptr = input.offset((r as isize) * s);
        core::array::from_fn(|c| *row_ptr.add(c))
    });
    let out = crate::fast_paths::fdct4x4_sse2(rows);
    core::ptr::copy_nonoverlapping(out.as_ptr(), output, 16);
}
