/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/x86/highbd_quantize_intrin_avx2.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -mavx2.
//
// log_scale is a compile-time constant at every call site, so it becomes the
// const generic LOG_SCALE. Rust cannot derive the shift immediate
// `16 - log_scale` from a const generic, so the helpers that shift by it take
// it as a second const generic SHIFT, checked against LOG_SCALE at compile time.
use crate::types::tran_low_t;
use core::arch::x86_64::*;
use core::mem::MaybeUninit;

#[inline]
#[target_feature(enable = "avx2")]
fn load_hbdq_i16x8(s: &[i16]) -> __m128i {
    _mm_setr_epi16(s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7])
}

#[inline]
#[target_feature(enable = "avx2")]
fn store_hbdq_s32x8(dst: &mut [MaybeUninit<tran_low_t>], v: __m256i) {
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
fn init_one_qp_b(p: __m128i) -> __m256i {
    let sign = _mm_srai_epi16::<15>(p);
    let dc = _mm_unpacklo_epi16(p, sign);
    let ac = _mm_unpackhi_epi16(p, sign);
    _mm256_insertf128_si256::<1>(_mm256_castsi128_si256(dc), ac)
}

#[inline]
#[target_feature(enable = "avx2")]
fn update_qp_b(qp: &mut [__m256i; 5]) {
    for q in qp.iter_mut() {
        *q = _mm256_permute2x128_si256::<0x11>(*q, *q);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn init_qp_b<const LOG_SCALE: i32>(
    zbin: &[i16; 8],
    round: &[i16; 8],
    quant: &[i16; 8],
    dequant: &[i16; 8],
    quant_shift: &[i16; 8],
) -> [__m256i; 5] {
    let mut qp = [
        init_one_qp_b(load_hbdq_i16x8(zbin)),
        init_one_qp_b(load_hbdq_i16x8(round)),
        init_one_qp_b(load_hbdq_i16x8(quant)),
        init_one_qp_b(load_hbdq_i16x8(dequant)),
        init_one_qp_b(load_hbdq_i16x8(quant_shift)),
    ];
    if LOG_SCALE > 0 {
        let rnd = _mm256_set1_epi32((1i32 << (LOG_SCALE - 1)) as i16 as i32);
        qp[0] = _mm256_srai_epi32::<LOG_SCALE>(_mm256_add_epi32(qp[0], rnd));
        qp[1] = _mm256_srai_epi32::<LOG_SCALE>(_mm256_add_epi32(qp[1], rnd));
    }
    // Subtracting 1 here eliminates a _mm256_cmpeq_epi32() instruction when
    // calculating the zbin mask.
    qp[0] = _mm256_sub_epi32(qp[0], _mm256_set1_epi32(1));
    qp
}

#[inline]
#[target_feature(enable = "avx2")]
fn mm256_mul_shift_epi32_logscale<const LOG_SCALE: i32, const SHIFT: i32>(
    x: __m256i,
    y: __m256i,
) -> __m256i {
    const { assert!(SHIFT == 16 - LOG_SCALE) };
    let mut prod_lo = _mm256_mul_epi32(x, y);
    let mut prod_hi = _mm256_srli_epi64::<32>(x);
    let mult_hi = _mm256_srli_epi64::<32>(y);
    prod_hi = _mm256_mul_epi32(prod_hi, mult_hi);
    prod_lo = _mm256_srli_epi64::<SHIFT>(prod_lo);
    let mask = _mm256_set_epi32(0, -1, 0, -1, 0, -1, 0, -1);
    prod_lo = _mm256_and_si256(prod_lo, mask);
    prod_hi = _mm256_srli_epi64::<SHIFT>(prod_hi);
    prod_hi = _mm256_slli_epi64::<32>(prod_hi);
    _mm256_or_si256(prod_lo, prod_hi)
}

#[inline]
#[target_feature(enable = "avx2")]
fn get_max_lane_eob(iscan_chunk: &[i16], eobmax: __m256i, nz_mask: __m256i) -> __m256i {
    let packed_nz_mask = _mm256_packs_epi32(nz_mask, nz_mask);
    let packed_nz_mask_perm = _mm256_permute4x64_epi64::<0xD8>(packed_nz_mask);
    let iscan = _mm256_castsi128_si256(load_hbdq_i16x8(iscan_chunk));
    let iscan_plus1 = _mm256_sub_epi16(iscan, packed_nz_mask_perm);
    let nz_iscan = _mm256_and_si256(iscan_plus1, packed_nz_mask_perm);
    _mm256_max_epi16(eobmax, nz_iscan)
}

// Get the max eob from the lower 128 bits.
#[inline]
#[target_feature(enable = "avx2")]
fn get_max_eob(mut eob: __m256i) -> u16 {
    let mut eob_s = _mm256_shuffle_epi32::<0xe>(eob);
    eob = _mm256_max_epi16(eob, eob_s);
    eob_s = _mm256_shufflelo_epi16::<0xe>(eob);
    eob = _mm256_max_epi16(eob, eob_s);
    eob_s = _mm256_shufflelo_epi16::<1>(eob);
    eob = _mm256_max_epi16(eob, eob_s);
    _mm256_extract_epi16::<0>(eob) as u16
}

// SHIFT is 16 - log_scale.
#[inline]
#[target_feature(enable = "avx2")]
fn quantize_logscale_chunk<const LOG_SCALE: i32, const SHIFT: i32>(
    qp: &[__m256i; 5],
    coeff_chunk: &[tran_low_t],
    iscan_chunk: &[i16],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    eob: &mut __m256i,
) {
    let coeff = _mm256_setr_epi32(
        coeff_chunk[0],
        coeff_chunk[1],
        coeff_chunk[2],
        coeff_chunk[3],
        coeff_chunk[4],
        coeff_chunk[5],
        coeff_chunk[6],
        coeff_chunk[7],
    );
    let abs_coeff = _mm256_abs_epi32(coeff);
    let zbin_mask = _mm256_cmpgt_epi32(abs_coeff, qp[0]);

    if _mm256_movemask_epi8(zbin_mask) == 0 {
        let zero = _mm256_setzero_si256();
        store_hbdq_s32x8(qcoeff, zero);
        store_hbdq_s32x8(dqcoeff, zero);
        return;
    }

    let tmp_rnd = _mm256_and_si256(_mm256_add_epi32(abs_coeff, qp[1]), zbin_mask);
    let tmp = mm256_mul_shift_epi32_logscale::<0, 16>(tmp_rnd, qp[2]);
    let tmp2 = _mm256_add_epi32(tmp, tmp_rnd);
    let abs_q = mm256_mul_shift_epi32_logscale::<LOG_SCALE, SHIFT>(tmp2, qp[4]);
    let prod = _mm256_mullo_epi32(abs_q, qp[3]);
    let abs_dq = if LOG_SCALE > 0 {
        _mm256_srli_epi32::<LOG_SCALE>(prod)
    } else {
        prod
    };
    let nz_mask = _mm256_cmpgt_epi32(abs_q, _mm256_setzero_si256());
    let q = _mm256_sign_epi32(abs_q, coeff);
    let dq = _mm256_sign_epi32(abs_dq, coeff);

    store_hbdq_s32x8(qcoeff, q);
    store_hbdq_s32x8(dqcoeff, dq);

    *eob = get_max_lane_eob(iscan_chunk, *eob, nz_mask);
}

#[inline]
#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
fn highbd_quantize_b_slice_avx2<const LOG_SCALE: i32, const SHIFT: i32>(
    coeff: &[tran_low_t],
    zbin: &[i16; 8],
    round: &[i16; 8],
    quant: &[i16; 8],
    quant_shift: &[i16; 8],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    dequant: &[i16; 8],
    iscan: &[i16],
) -> u16 {
    let mut eob = _mm256_setzero_si256();
    let mut qp = init_qp_b::<LOG_SCALE>(zbin, round, quant, dequant, quant_shift);

    let mut c_chunks = coeff.chunks_exact(8);
    let mut q_chunks = qcoeff.chunks_exact_mut(8);
    let mut dq_chunks = dqcoeff.chunks_exact_mut(8);
    let mut i_chunks = iscan.chunks_exact(8);

    if let (Some(c), Some(q), Some(dq), Some(isc)) = (
        c_chunks.next(),
        q_chunks.next(),
        dq_chunks.next(),
        i_chunks.next(),
    ) {
        quantize_logscale_chunk::<LOG_SCALE, SHIFT>(&qp, c, isc, q, dq, &mut eob);
    }

    update_qp_b(&mut qp);
    for (((c, q), dq), isc) in c_chunks.zip(q_chunks).zip(dq_chunks).zip(i_chunks) {
        quantize_logscale_chunk::<LOG_SCALE, SHIFT>(&qp, c, isc, q, dq, &mut eob);
    }

    get_max_eob(eob)
}

#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_avx2(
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
    // SAFETY: caller guarantees `n_coeffs >= 8` is a multiple of 8, `coeff_ptr` and `iscan`
    // each point to `n_coeffs` initialized elements, `zbin_ptr`/`round_ptr`/`quant_ptr`/
    // `quant_shift_ptr`/`dequant_ptr` each point to 8 initialized `i16` values, `qcoeff_ptr`
    // and `dqcoeff_ptr` each point to `n_coeffs` writable (possibly uninitialized) `tran_low_t`
    // slots not aliasing each other or inputs, and `eob_ptr` is valid for a write.
    let n = n_coeffs.max(0) as usize;
    *eob_ptr = highbd_quantize_b_slice_avx2::<0, 16>(
        core::slice::from_raw_parts(coeff_ptr, n),
        &*(zbin_ptr as *const [i16; 8]),
        &*(round_ptr as *const [i16; 8]),
        &*(quant_ptr as *const [i16; 8]),
        &*(quant_shift_ptr as *const [i16; 8]),
        core::slice::from_raw_parts_mut(qcoeff_ptr as *mut MaybeUninit<tran_low_t>, n),
        core::slice::from_raw_parts_mut(dqcoeff_ptr as *mut MaybeUninit<tran_low_t>, n),
        &*(dequant_ptr as *const [i16; 8]),
        core::slice::from_raw_parts(iscan, n),
    );
}

#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_32x32_avx2(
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
    // SAFETY: caller guarantees `n_coeffs >= 8` is a multiple of 8, `coeff_ptr` and `iscan`
    // each point to `n_coeffs` initialized elements, `zbin_ptr`/`round_ptr`/`quant_ptr`/
    // `quant_shift_ptr`/`dequant_ptr` each point to 8 initialized `i16` values, `qcoeff_ptr`
    // and `dqcoeff_ptr` each point to `n_coeffs` writable (possibly uninitialized) `tran_low_t`
    // slots not aliasing each other or inputs, and `eob_ptr` is valid for a write.
    let n = n_coeffs.max(0) as usize;
    *eob_ptr = highbd_quantize_b_slice_avx2::<1, { 16 - 1 }>(
        core::slice::from_raw_parts(coeff_ptr, n),
        &*(zbin_ptr as *const [i16; 8]),
        &*(round_ptr as *const [i16; 8]),
        &*(quant_ptr as *const [i16; 8]),
        &*(quant_shift_ptr as *const [i16; 8]),
        core::slice::from_raw_parts_mut(qcoeff_ptr as *mut MaybeUninit<tran_low_t>, n),
        core::slice::from_raw_parts_mut(dqcoeff_ptr as *mut MaybeUninit<tran_low_t>, n),
        &*(dequant_ptr as *const [i16; 8]),
        core::slice::from_raw_parts(iscan, n),
    );
}

#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn aom_highbd_quantize_b_64x64_avx2(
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
    // SAFETY: caller guarantees `n_coeffs >= 8` is a multiple of 8, `coeff_ptr` and `iscan`
    // each point to `n_coeffs` initialized elements, `zbin_ptr`/`round_ptr`/`quant_ptr`/
    // `quant_shift_ptr`/`dequant_ptr` each point to 8 initialized `i16` values, `qcoeff_ptr`
    // and `dqcoeff_ptr` each point to `n_coeffs` writable (possibly uninitialized) `tran_low_t`
    // slots not aliasing each other or inputs, and `eob_ptr` is valid for a write.
    let n = n_coeffs.max(0) as usize;
    *eob_ptr = highbd_quantize_b_slice_avx2::<2, { 16 - 2 }>(
        core::slice::from_raw_parts(coeff_ptr, n),
        &*(zbin_ptr as *const [i16; 8]),
        &*(round_ptr as *const [i16; 8]),
        &*(quant_ptr as *const [i16; 8]),
        &*(quant_shift_ptr as *const [i16; 8]),
        core::slice::from_raw_parts_mut(qcoeff_ptr as *mut MaybeUninit<tran_low_t>, n),
        core::slice::from_raw_parts_mut(dqcoeff_ptr as *mut MaybeUninit<tran_low_t>, n),
        &*(dequant_ptr as *const [i16; 8]),
        core::slice::from_raw_parts(iscan, n),
    );
}
