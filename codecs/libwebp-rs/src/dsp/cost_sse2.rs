// libwebp v1.6.0, src/dsp/cost_sse2.c:
//
// Copyright 2015 Google Inc. All Rights Reserved.
//
// Use of this source code is governed by a BSD-style license
// that can be found in the COPYING file in the root of the source
// tree. An additional intellectual property rights grant can be found
// in the file PATENTS. All contributing project authors may
// be found in the AUTHORS file in the root of the source tree.
// -----------------------------------------------------------------------------
//
// SSE2 version of cost functions
//
// Author: Skal (pascal.massimino@gmail.com)

//! Translation of `src/dsp/cost_sse2.c` from libwebp v1.6.0.
//!
//! Work package: WP19 (SIMD x86 encoder).
//!
//! The SSE2 residual-cost functions that `VP8EncDspCostInitSSE2` assigns,
//! behind the dispatch functions of `src/dsp/cost.rs` (ADR 0008).
//! `VP8EncDspCostInit` runs `VP8EncDspCostInitSSE2` when the CPU query is not
//! `NULL` and answers `kSSE2`, so `vp8_set_residual_coeffs` and
//! `vp8_get_residual_cost` select `set_residual_coeffs` and
//! `get_residual_cost` when `features().sse2` holds.
//!
//! # Deviations from upstream
//!
//! 1. **Unaligned loads and stores** (the class of `common_sse2.rs`,
//!    deviation 1): this file has no aligned access.
//! 2. **`res->coeffs`** is a slice of at least 16 coefficients and
//!    `res->costs` the cost table of `src/enc/cost_enc.rs`, whose `row` is the
//!    C `costs[n][ctx]`, as in `src/dsp/cost.rs`.
//! 3. **Assertions** are `debug_assert!` (ADR 0003).
//! 4. **One length check per block** (issue #77). `SetResidualCoeffs_SSE2` and
//!    `GetResidualCost_SSE2` slice the 16 coefficients once (`&coeffs[..16]`)
//!    before the two SSE2 loads so both loads fold into one check. A short
//!    buffer then panics before either load; the results are unchanged.
//! 5. **Table positions instead of a row pointer.** `GetResidualCost_SSE2`
//!    computes the 16 positions in the cost table in vectors and adds the
//!    entries (`residual_cost_at` in `src/dsp/cost.rs`), as
//!    `cost_neon.rs`, deviation 3. The sum has the same terms.
//!
//! # Excluded undefined behavior
//!
//! None beyond the C functions'.
//!
//! # Checks not applicable
//!
//! 1. **`VP8EncDspCostInitSSE2`** only assigns pointers (ADR 0003); its
//!    assignments are the selection in the dispatch functions listed above.

#[cfg(target_arch = "x86")]
use core::arch::x86 as arch;
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64 as arch;

use arch::{
    _mm_add_epi16, _mm_cmpeq_epi8, _mm_max_epi16, _mm_min_epu8, _mm_movemask_epi8, _mm_mullo_epi16,
    _mm_packs_epi16, _mm_set1_epi8, _mm_set1_epi16, _mm_setzero_si128, _mm_slli_si128,
    _mm_sub_epi16, _mm_unpackhi_epi8, _mm_unpacklo_epi8,
};

use crate::dsp::common_sse2::{loadu_si128, storeu_si128};
use crate::dsp::cost::{COST_BAND_OFFSETS, COST_ROW, residual_cost_at};
use crate::enc::cost_enc::{VP8Residual, vp8_bit_cost};
use crate::enc::vp8i_enc::MAX_VARIABLE_LEVEL;
use crate::utils::utils::bits_log2_floor;

// upstream: src/dsp/cost_sse2.c SetResidualCoeffs_SSE2
#[target_feature(enable = "sse2")]
fn set_residual_coeffs_sse2<'a>(coeffs: &'a [i16], res: &mut VP8Residual<'a>) {
    let c = &coeffs[..16];
    let c0 = loadu_si128(&c[0..8]);
    let c1 = loadu_si128(&c[8..16]);
    // Use SSE2 to compare 16 values with a single instruction.
    let zero = _mm_setzero_si128();
    let m0 = _mm_packs_epi16(c0, c1);
    let m1 = _mm_cmpeq_epi8(m0, zero);
    // Get the comparison results as a bitmask into 16bits. Negate the mask to get
    // the position of entries that are not equal to zero. We don't need to mask
    // out least significant bits according to res->first, since coeffs[0] is 0
    // if res->first > 0.
    let mask: u32 = 0x0000_ffff ^ _mm_movemask_epi8(m1).cast_unsigned();
    // The position of the most significant non-zero bit indicates the position of
    // the last non-zero value.
    debug_assert!(res.first == 0 || c[0] == 0);
    res.last = if mask != 0 { bits_log2_floor(mask) } else { -1 };
    res.coeffs = coeffs;
}

/// Entry point of `SetResidualCoeffs_SSE2` for `VP8SetResidualCoeffs`.
pub(crate) fn set_residual_coeffs<'a>(coeffs: &'a [i16], res: &mut VP8Residual<'a>) {
    // SAFETY: `vp8_set_residual_coeffs` calls this entry point only after
    // `features().sse2`, the answer of `VP8GetCPUInfo(kSSE2)`, selected the
    // SSE2 variant, so the CPU has SSE2.
    unsafe { set_residual_coeffs_sse2(coeffs, res) }
}

// upstream: src/dsp/cost_sse2.c GetResidualCost_SSE2
#[target_feature(enable = "sse2")]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "MAX_VARIABLE_LEVEL is 67, and the positions and contexts are non-negative indexes"
)]
#[expect(
    non_snake_case,
    reason = "the C names E0 to H, and P, R0 to L1 beside them"
)]
fn get_residual_cost_sse2(ctx0: i32, res: &VP8Residual<'_>) -> i32 {
    if res.last < 0 {
        // should be prob[VP8EncBands[n]], but it's equivalent for n=0 or 1
        return vp8_bit_cost(false, res.prob[res.first as usize][ctx0 as usize][0]);
    }
    let mut positions = [0_u16; 16];
    let mut abs_levels = [0_u16; 16];
    let zero = _mm_setzero_si128();
    let coeffs = &res.coeffs[..16];
    let c0 = loadu_si128(&coeffs[0..8]);
    let c1 = loadu_si128(&coeffs[8..16]);
    let E0 = _mm_max_epi16(c0, _mm_sub_epi16(zero, c0)); // abs(v), 16b
    let E1 = _mm_max_epi16(c1, _mm_sub_epi16(zero, c1));
    let F = _mm_packs_epi16(E0, E1);
    let G = _mm_min_epu8(F, _mm_set1_epi8(2)); // context = 0,1,2
    let H = _mm_min_epu8(F, _mm_set1_epi8(MAX_VARIABLE_LEVEL as i8)); // clamp_level in [0..67]
    // the context of position n is that of the level before it
    let P = _mm_slli_si128::<1>(G);
    let row = _mm_set1_epi16(COST_ROW.cast_signed());
    let R0 = _mm_mullo_epi16(_mm_unpacklo_epi8(P, zero), row);
    let R1 = _mm_mullo_epi16(_mm_unpackhi_epi8(P, zero), row);
    let L0 = _mm_add_epi16(
        loadu_si128(&COST_BAND_OFFSETS[..8]),
        _mm_unpacklo_epi8(H, zero),
    );
    let L1 = _mm_add_epi16(
        loadu_si128(&COST_BAND_OFFSETS[8..]),
        _mm_unpackhi_epi8(H, zero),
    );
    storeu_si128(&mut positions, _mm_add_epi16(L0, R0));
    storeu_si128(&mut positions[8..], _mm_add_epi16(L1, R1));
    storeu_si128(&mut abs_levels, E0);
    storeu_si128(&mut abs_levels[8..], E1);
    residual_cost_at(ctx0, res, &mut positions, &abs_levels)
}

/// Entry point of `GetResidualCost_SSE2` for `VP8GetResidualCost`.
#[must_use]
pub(crate) fn get_residual_cost(ctx0: i32, res: &VP8Residual<'_>) -> i32 {
    // SAFETY: `vp8_get_residual_cost` calls this entry point only after
    // `features().sse2`, the answer of `VP8GetCPUInfo(kSSE2)`, selected the
    // SSE2 variant, so the CPU has SSE2.
    unsafe { get_residual_cost_sse2(ctx0, res) }
}

//------------------------------------------------------------------------------
// Entry point

// upstream: src/dsp/cost_sse2.c VP8EncDspCostInitSSE2
// The pointer assignments are the dispatch functions of `src/dsp/cost.rs`
// named in the module documentation (ADR 0008).
