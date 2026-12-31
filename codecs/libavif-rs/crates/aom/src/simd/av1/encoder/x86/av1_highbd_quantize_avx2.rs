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

// Translated by hand from upstream/aom/av1/encoder/x86/av1_highbd_quantize_avx2.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -mavx2.
//
// Here log_scale is a run-time argument of the exported function, so the C
// shifts by `16 - log_scale`, `1 + log_scale` and `log_scale` are not
// immediates. A C compiler lowers such a _mm256_s{rl,ll,ra}i_epi* call with a
// non-constant count to the shift-by-register instruction with the count
// zero-extended into the low quadword of an XMM register; the translation
// writes that form directly as _mm256_s{rl,ll,ra}_epi* with _mm_cvtsi32_si128.
use crate::types::tran_low_t;
use core::arch::x86_64::*;
use core::mem::MaybeUninit;

#[inline]
#[target_feature(enable = "avx2")]
fn init_one_qp_fp(p: __m128i) -> __m256i {
    let zero = _mm_setzero_si128();
    let dc = _mm_unpacklo_epi16(p, zero);
    let ac = _mm_unpackhi_epi16(p, zero);
    _mm256_insertf128_si256::<1>(_mm256_castsi128_si256(dc), ac)
}

#[inline]
#[target_feature(enable = "avx2")]
fn update_qp_fp(qp: &mut [__m256i; 3]) {
    qp[0] = _mm256_permute2x128_si256::<0x11>(qp[0], qp[0]);
    qp[1] = _mm256_permute2x128_si256::<0x11>(qp[1], qp[1]);
    qp[2] = _mm256_permute2x128_si256::<0x11>(qp[2], qp[2]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn init_qp_fp(
    round_arr: &[i16; 8],
    quant_arr: &[i16; 8],
    dequant_arr: &[i16; 8],
    log_scale: i32,
) -> [__m256i; 3] {
    let mut round = _mm_setr_epi16(
        round_arr[0],
        round_arr[1],
        round_arr[2],
        round_arr[3],
        round_arr[4],
        round_arr[5],
        round_arr[6],
        round_arr[7],
    );
    if log_scale != 0 {
        let round_scale = _mm_set1_epi16((1i32 << (15 - log_scale)) as i16);
        round = _mm_mulhrs_epi16(round, round_scale);
    }
    let quant = _mm_setr_epi16(
        quant_arr[0],
        quant_arr[1],
        quant_arr[2],
        quant_arr[3],
        quant_arr[4],
        quant_arr[5],
        quant_arr[6],
        quant_arr[7],
    );
    let dequant = _mm_setr_epi16(
        dequant_arr[0],
        dequant_arr[1],
        dequant_arr[2],
        dequant_arr[3],
        dequant_arr[4],
        dequant_arr[5],
        dequant_arr[6],
        dequant_arr[7],
    );
    [
        init_one_qp_fp(round),
        init_one_qp_fp(quant),
        init_one_qp_fp(dequant),
    ]
}

#[inline]
#[target_feature(enable = "avx2")]
fn store_fp_s32x8(dst: &mut [MaybeUninit<tran_low_t>], v: __m256i) {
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
fn quantize_fp_chunk(
    qp: &[__m256i; 3],
    c: __m256i,
    iscan_chunk: &[i16],
    log_scale: i32,
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    eob: &mut __m256i,
) {
    let abs_coeff = _mm256_abs_epi32(c);
    let mut q = _mm256_add_epi32(abs_coeff, qp[0]);

    let mut q_lo = _mm256_mul_epi32(q, qp[1]);
    let mut q_hi = _mm256_srli_epi64::<32>(q);
    let qp_hi = _mm256_srli_epi64::<32>(qp[1]);
    q_hi = _mm256_mul_epi32(q_hi, qp_hi);
    let shift16 = _mm_cvtsi32_si128(16 - log_scale);
    q_lo = _mm256_srl_epi64(q_lo, shift16);
    q_hi = _mm256_srl_epi64(q_hi, shift16);
    q_hi = _mm256_slli_epi64::<32>(q_hi);
    q = _mm256_or_si256(q_lo, q_hi);
    let abs_s = _mm256_sll_epi32(abs_coeff, _mm_cvtsi32_si128(1 + log_scale));
    let mask = _mm256_cmpgt_epi32(qp[2], abs_s);
    q = _mm256_andnot_si256(mask, q);

    let mut dq = _mm256_mullo_epi32(q, qp[2]);
    dq = _mm256_sra_epi32(dq, _mm_cvtsi32_si128(log_scale));
    q = _mm256_sign_epi32(q, c);
    dq = _mm256_sign_epi32(dq, c);

    store_fp_s32x8(qcoeff, q);
    store_fp_s32x8(dqcoeff, dq);

    let isc = _mm_setr_epi16(
        iscan_chunk[0],
        iscan_chunk[1],
        iscan_chunk[2],
        iscan_chunk[3],
        iscan_chunk[4],
        iscan_chunk[5],
        iscan_chunk[6],
        iscan_chunk[7],
    );
    let zr = _mm_setzero_si128();
    let lo = _mm_unpacklo_epi16(isc, zr);
    let hi = _mm_unpackhi_epi16(isc, zr);
    let iscan = _mm256_insertf128_si256::<1>(_mm256_castsi128_si256(lo), hi);

    let zero = _mm256_setzero_si256();
    let zc = _mm256_cmpeq_epi32(dq, zero);
    let nz = _mm256_cmpeq_epi32(zc, zero);
    let mut cur_eob = _mm256_sub_epi32(iscan, nz);
    cur_eob = _mm256_and_si256(cur_eob, nz);
    *eob = _mm256_max_epi32(cur_eob, *eob);
}

#[inline]
#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
fn highbd_quantize_fp_slice_avx2(
    coeff: &[tran_low_t],
    round: &[i16; 8],
    quant: &[i16; 8],
    dequant: &[i16; 8],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    iscan: &[i16],
    log_scale: i32,
) -> u16 {
    let mut qp = init_qp_fp(round, quant, dequant, log_scale);
    let mut eob = _mm256_setzero_si256();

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
        let cv = _mm256_setr_epi32(c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]);
        quantize_fp_chunk(&qp, cv, isc, log_scale, q, dq, &mut eob);
    }

    update_qp_fp(&mut qp);
    for (((c, q), dq), isc) in c_chunks.zip(q_chunks).zip(dq_chunks).zip(i_chunks) {
        let cv = _mm256_setr_epi32(c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]);
        quantize_fp_chunk(&qp, cv, isc, log_scale, q, dq, &mut eob);
    }

    let mut eob_s = _mm256_shuffle_epi32::<0xe>(eob);
    eob = _mm256_max_epi16(eob, eob_s);
    eob_s = _mm256_shufflelo_epi16::<0xe>(eob);
    eob = _mm256_max_epi16(eob, eob_s);
    eob_s = _mm256_shufflelo_epi16::<1>(eob);
    eob = _mm256_max_epi16(eob, eob_s);
    let final_eob = _mm_max_epi16(
        _mm256_castsi256_si128(eob),
        _mm256_extractf128_si256::<1>(eob),
    );
    _mm_extract_epi16::<0>(final_eob) as u16
}

#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_highbd_quantize_fp_avx2(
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
    _scan: *const i16,
    iscan: *const i16,
    log_scale: i32,
) {
    // SAFETY: caller guarantees `n_coeffs >= 8` is a multiple of 8, `coeff_ptr` and `iscan`
    // each point to `n_coeffs` initialized elements, `round_ptr`/`quant_ptr`/`dequant_ptr`
    // each point to 8 initialized `i16` values, `qcoeff_ptr` and `dqcoeff_ptr` each point to
    // `n_coeffs` writable (possibly uninitialized) `tran_low_t` slots not aliasing each other
    // or inputs, and `eob_ptr` is valid for a write.
    let n = n_coeffs.max(0) as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let iscan_s = core::slice::from_raw_parts(iscan, n);
    let round = &*(round_ptr as *const [i16; 8]);
    let quant = &*(quant_ptr as *const [i16; 8]);
    let dequant = &*(dequant_ptr as *const [i16; 8]);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr as *mut MaybeUninit<tran_low_t>, n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr as *mut MaybeUninit<tran_low_t>, n);
    *eob_ptr = highbd_quantize_fp_slice_avx2(
        coeff, round, quant, dequant, qcoeff, dqcoeff, iscan_s, log_scale,
    );
}
