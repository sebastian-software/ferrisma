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

// Translated by hand from
// upstream/aom/av1/encoder/x86/highbd_block_error_intrin_avx2.c (ADR 0056,
// ADR 0058). Upstream compiles this file with -mavx2.
use crate::types::tran_low_t;
use core::arch::x86_64::*;


#[inline]
#[target_feature(enable = "avx2")]
fn hsum_4x64_avx2(v: __m256i) -> i64 {
    let lo = _mm256_castsi256_si128(v);
    let hi = _mm256_extracti128_si256::<1>(v);
    _mm_cvtsi128_si64(lo)
        .wrapping_add(_mm_extract_epi64::<1>(lo))
        .wrapping_add(_mm_cvtsi128_si64(hi))
        .wrapping_add(_mm_extract_epi64::<1>(hi))
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_block_error_slice_avx2(
    coeff: &[tran_low_t],
    dqcoeff: &[tran_low_t],
    bps: i32,
) -> (i64, i64) {
    let mut error: i64 = 0;
    let mut sqcoeff: i64 = 0;
    let shift = 2 * (bps - 8);
    let rounding = (1i32 << shift) >> 1;

    for (c, dq) in coeff.as_chunks::<16>().0.iter().zip(dqcoeff.as_chunks::<16>().0) {
        let mm256_coeff = _mm256_setr_epi32(c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]);
        let mm256_coeff2 = _mm256_setr_epi32(c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]);
        let mm256_dqcoeff =
            _mm256_setr_epi32(dq[0], dq[1], dq[2], dq[3], dq[4], dq[5], dq[6], dq[7]);
        let mm256_dqcoeff2 =
            _mm256_setr_epi32(dq[8], dq[9], dq[10], dq[11], dq[12], dq[13], dq[14], dq[15]);

        let diff1 = _mm256_sub_epi32(mm256_coeff, mm256_dqcoeff);
        let diff2 = _mm256_sub_epi32(mm256_coeff2, mm256_dqcoeff2);
        let diff1h = _mm256_srli_epi64::<32>(diff1);
        let diff2h = _mm256_srli_epi64::<32>(diff2);
        let res = _mm256_mul_epi32(diff1, diff1);
        let res1 = _mm256_mul_epi32(diff1h, diff1h);
        let res2 = _mm256_mul_epi32(diff2, diff2);
        let res3 = _mm256_mul_epi32(diff2h, diff2h);
        let res_diff =
            _mm256_add_epi64(_mm256_add_epi64(res, res1), _mm256_add_epi64(res2, res3));

        let mm256_coeffh = _mm256_srli_epi64::<32>(mm256_coeff);
        let mm256_coeffh2 = _mm256_srli_epi64::<32>(mm256_coeff2);
        let res = _mm256_mul_epi32(mm256_coeff, mm256_coeff);
        let res1 = _mm256_mul_epi32(mm256_coeffh, mm256_coeffh);
        let res2 = _mm256_mul_epi32(mm256_coeff2, mm256_coeff2);
        let res3 = _mm256_mul_epi32(mm256_coeffh2, mm256_coeffh2);
        let res_sqcoeff =
            _mm256_add_epi64(_mm256_add_epi64(res, res1), _mm256_add_epi64(res2, res3));

        error = error.wrapping_add(hsum_4x64_avx2(res_diff));
        sqcoeff = sqcoeff.wrapping_add(hsum_4x64_avx2(res_sqcoeff));
    }
    error = (error + rounding as i64) >> shift;
    sqcoeff = (sqcoeff + rounding as i64) >> shift;
    (error, sqcoeff)
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_highbd_block_error_avx2(
    coeff: *const tran_low_t,
    dqcoeff: *const tran_low_t,
    block_size: isize,
    ssz: *mut i64,
    bps: i32,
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
    let (error, sqcoeff) = highbd_block_error_slice_avx2(coeff_s, dqcoeff_s, bps);
    *ssz = sqcoeff;
    error
}
