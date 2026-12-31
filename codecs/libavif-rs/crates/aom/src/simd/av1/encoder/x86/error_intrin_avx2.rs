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

// Translated by hand from upstream/aom/av1/encoder/x86/error_intrin_avx2.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -mavx2.
use crate::types::tran_low_t;
use core::arch::x86_64::*;


#[inline]
#[target_feature(enable = "avx2")]
fn load_err_i16x16_avx2(s: &[i16; 16]) -> __m256i {
    _mm256_setr_epi16(
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7], s[8], s[9], s[10], s[11], s[12], s[13],
        s[14], s[15],
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn load_err_tran_low16_avx2(s: &[tran_low_t; 16]) -> __m256i {
    let x0 = _mm256_setr_epi32(s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]);
    let x1 = _mm256_setr_epi32(s[8], s[9], s[10], s[11], s[12], s[13], s[14], s[15]);
    let y = _mm256_packs_epi32(x0, x1);
    _mm256_permute4x64_epi64::<0xD8>(y)
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_block_error_block_size16_avx2(coeff: &[i16; 16], dqcoeff: &[i16; 16]) -> __m256i {
    let _coeff = load_err_i16x16_avx2(coeff);
    let _dqcoeff = load_err_i16x16_avx2(dqcoeff);
    // d0 d1 d2 d3 d4 d5 d6 d7 d8 d9 d10 d11 d12 d13 d14 d15
    let diff = _mm256_sub_epi16(_dqcoeff, _coeff);
    // r0 r1 r2 r3 r4 r5 r6 r7
    let error = _mm256_madd_epi16(diff, diff);
    // r0+r1 r2+r3 | r0+r1 r2+r3 | r4+r5 r6+r7 | r4+r5 r6+r7
    let error_hi = _mm256_hadd_epi32(error, error);
    // r0+r1 | r2+r3 | r4+r5 | r6+r7
    _mm256_unpacklo_epi32(error_hi, _mm256_setzero_si256())
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_block_error_block_size32_avx2(coeff: &[i16; 32], dqcoeff: &[i16; 32], sse_256: &mut __m256i) {
    let zero = _mm256_setzero_si256();
    let (c, _) = coeff.as_chunks::<16>();
    let (dq, _) = dqcoeff.as_chunks::<16>();
    let _coeff_0 = load_err_i16x16_avx2(&c[0]);
    let _dqcoeff_0 = load_err_i16x16_avx2(&dq[0]);
    let _coeff_1 = load_err_i16x16_avx2(&c[1]);
    let _dqcoeff_1 = load_err_i16x16_avx2(&dq[1]);

    let diff_0 = _mm256_sub_epi16(_dqcoeff_0, _coeff_0);
    let diff_1 = _mm256_sub_epi16(_dqcoeff_1, _coeff_1);

    let error_0 = _mm256_madd_epi16(diff_0, diff_0);
    let error_1 = _mm256_madd_epi16(diff_1, diff_1);
    let err_final_0 = _mm256_add_epi32(error_0, error_1);

    let exp0_error_lo = _mm256_unpacklo_epi32(err_final_0, zero);
    let exp0_error_hi = _mm256_unpackhi_epi32(err_final_0, zero);
    let sum_temp_0 = _mm256_add_epi64(exp0_error_hi, exp0_error_lo);
    *sse_256 = _mm256_add_epi64(*sse_256, sum_temp_0);
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_block_error_block_size64_avx2(coeff: &[i16], dqcoeff: &[i16], sse_256: &mut __m256i) {
    let zero = _mm256_setzero_si256();
    for (c64, dq64) in coeff.as_chunks::<64>().0.iter().zip(dqcoeff.as_chunks::<64>().0) {
        let (c, _) = c64.as_chunks::<16>();
        let (dq, _) = dq64.as_chunks::<16>();
        let _coeff_0 = load_err_i16x16_avx2(&c[0]);
        let _dqcoeff_0 = load_err_i16x16_avx2(&dq[0]);
        let _coeff_1 = load_err_i16x16_avx2(&c[1]);
        let _dqcoeff_1 = load_err_i16x16_avx2(&dq[1]);
        let _coeff_2 = load_err_i16x16_avx2(&c[2]);
        let _dqcoeff_2 = load_err_i16x16_avx2(&dq[2]);
        let _coeff_3 = load_err_i16x16_avx2(&c[3]);
        let _dqcoeff_3 = load_err_i16x16_avx2(&dq[3]);

        let diff_0 = _mm256_sub_epi16(_dqcoeff_0, _coeff_0);
        let diff_1 = _mm256_sub_epi16(_dqcoeff_1, _coeff_1);
        let diff_2 = _mm256_sub_epi16(_dqcoeff_2, _coeff_2);
        let diff_3 = _mm256_sub_epi16(_dqcoeff_3, _coeff_3);

        let error_0 = _mm256_madd_epi16(diff_0, diff_0);
        let error_1 = _mm256_madd_epi16(diff_1, diff_1);
        let error_2 = _mm256_madd_epi16(diff_2, diff_2);
        let error_3 = _mm256_madd_epi16(diff_3, diff_3);
        let err_final_0 = _mm256_add_epi32(error_0, error_1);
        let err_final_1 = _mm256_add_epi32(error_2, error_3);

        let exp0_error_lo = _mm256_unpacklo_epi32(err_final_0, zero);
        let exp0_error_hi = _mm256_unpackhi_epi32(err_final_0, zero);
        let exp1_error_lo = _mm256_unpacklo_epi32(err_final_1, zero);
        let exp1_error_hi = _mm256_unpackhi_epi32(err_final_1, zero);

        let sum_temp_0 = _mm256_add_epi64(exp0_error_hi, exp0_error_lo);
        let sum_temp_1 = _mm256_add_epi64(exp1_error_hi, exp1_error_lo);
        let sse_256_temp = _mm256_add_epi64(sum_temp_1, sum_temp_0);
        *sse_256 = _mm256_add_epi64(*sse_256, sse_256_temp);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_block_error_lp_slice_avx2(coeff: &[i16], dqcoeff: &[i16]) -> i64 {
    debug_assert!(coeff.len() % 16 == 0);
    let mut sse_256 = _mm256_setzero_si256();

    if let (Ok(c16), Ok(dq16)) = (<&[i16; 16]>::try_from(coeff), <&[i16; 16]>::try_from(dqcoeff)) {
        sse_256 = av1_block_error_block_size16_avx2(c16, dq16);
    } else if let (Ok(c32), Ok(dq32)) =
        (<&[i16; 32]>::try_from(coeff), <&[i16; 32]>::try_from(dqcoeff))
    {
        av1_block_error_block_size32_avx2(c32, dq32, &mut sse_256);
    } else {
        av1_block_error_block_size64_avx2(coeff, dqcoeff, &mut sse_256);
    }

    let sse_hi = _mm256_srli_si256::<8>(sse_256);
    sse_256 = _mm256_add_epi64(sse_256, sse_hi);
    let sse_128 = _mm_add_epi64(
        _mm256_castsi256_si128(sse_256),
        _mm256_extractf128_si256::<1>(sse_256),
    );
    _mm_cvtsi128_si64(sse_128)
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_block_error_lp_avx2(
    coeff: *const i16,
    dqcoeff: *const i16,
    block_size: isize,
) -> i64 {
    // SAFETY: caller guarantees `block_size >= 0` is a multiple of 16 (and of 64 when > 32),
    // and `coeff` and `dqcoeff` each point to `block_size` initialized `i16` values.
    let n = block_size.max(0) as usize;
    let (coeff_s, dqcoeff_s) = if n > 0 {
        (
            core::slice::from_raw_parts(coeff, n),
            core::slice::from_raw_parts(dqcoeff, n),
        )
    } else {
        (&[][..], &[][..])
    };
    av1_block_error_lp_slice_avx2(coeff_s, dqcoeff_s)
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_block_error_slice_avx2(coeff: &[tran_low_t], dqcoeff: &[tran_low_t]) -> (i64, i64) {
    let zero_reg = _mm256_setzero_si256();
    let mut sse_reg = _mm256_setzero_si256();
    let mut ssz_reg = _mm256_setzero_si256();

    for (c, dq) in coeff.as_chunks::<16>().0.iter().zip(dqcoeff.as_chunks::<16>().0) {
        let mut coeff_reg = load_err_tran_low16_avx2(c);
        let mut dqcoeff_reg = load_err_tran_low16_avx2(dq);
        dqcoeff_reg = _mm256_sub_epi16(dqcoeff_reg, coeff_reg);
        dqcoeff_reg = _mm256_madd_epi16(dqcoeff_reg, dqcoeff_reg);
        coeff_reg = _mm256_madd_epi16(coeff_reg, coeff_reg);
        let exp_dqcoeff_lo = _mm256_unpacklo_epi32(dqcoeff_reg, zero_reg);
        let exp_dqcoeff_hi = _mm256_unpackhi_epi32(dqcoeff_reg, zero_reg);
        let exp_coeff_lo = _mm256_unpacklo_epi32(coeff_reg, zero_reg);
        let exp_coeff_hi = _mm256_unpackhi_epi32(coeff_reg, zero_reg);
        sse_reg = _mm256_add_epi64(sse_reg, exp_dqcoeff_lo);
        ssz_reg = _mm256_add_epi64(ssz_reg, exp_coeff_lo);
        sse_reg = _mm256_add_epi64(sse_reg, exp_dqcoeff_hi);
        ssz_reg = _mm256_add_epi64(ssz_reg, exp_coeff_hi);
    }

    let sse_reg_64hi = _mm256_srli_si256::<8>(sse_reg);
    let ssz_reg_64hi = _mm256_srli_si256::<8>(ssz_reg);
    sse_reg = _mm256_add_epi64(sse_reg, sse_reg_64hi);
    ssz_reg = _mm256_add_epi64(ssz_reg, ssz_reg_64hi);

    let sse_reg128 = _mm_add_epi64(
        _mm256_castsi256_si128(sse_reg),
        _mm256_extractf128_si256::<1>(sse_reg),
    );
    let ssz_reg128 = _mm_add_epi64(
        _mm256_castsi256_si128(ssz_reg),
        _mm256_extractf128_si256::<1>(ssz_reg),
    );

    let sse = _mm_cvtsi128_si64(sse_reg128);
    let ssz = _mm_cvtsi128_si64(ssz_reg128);
    _mm256_zeroupper();
    (sse, ssz)
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_block_error_avx2(
    coeff: *const tran_low_t,
    dqcoeff: *const tran_low_t,
    block_size: isize,
    ssz: *mut i64,
) -> i64 {
    // SAFETY: caller guarantees `block_size >= 0` is a multiple of 16, `coeff` and `dqcoeff`
    // each point to `block_size` initialized `tran_low_t` values, and `ssz` is valid for a write.
    let n = block_size.max(0) as usize;
    let (coeff_s, dqcoeff_s) = if n > 0 {
        (
            core::slice::from_raw_parts(coeff, n),
            core::slice::from_raw_parts(dqcoeff, n),
        )
    } else {
        (&[][..], &[][..])
    };
    let (sse, ssz_val) = av1_block_error_slice_avx2(coeff_s, dqcoeff_s);
    *ssz = ssz_val;
    sse
}
