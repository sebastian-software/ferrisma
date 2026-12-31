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

// Translated from upstream/aom/aom_dsp/x86/bitdepth_conversion_avx2.h (ADR 0056, ADR 0058).
// The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
//
// Translation notes:
// - Every function carries `avx2`, the flag upstream compiles the file with.
//   The RTCD specializations are exported under their upstream names.
// - Pointer and array parameters stay raw pointers; local arrays are Rust
//   arrays and start zeroed. DECLARE_ALIGNED arrays keep their alignment
//   through `Aligned16`/`Aligned32`.
// - C integer conversions are explicit (`as`); `assert` becomes
//   `debug_assert!`. Immediate operands become const generics; shift counts
//   that are run-time `int` values use the count-register intrinsics, which is
//   what GCC and Clang emit for a non-constant count.
// - Scalar accesses through cast pointers (`*(int *)p`) are unaligned reads
//   and writes, as x86 compilers emit them.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    unused_assignments,
    unused_mut,
    unused_parens
)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use core::arch::x86_64::*;

#[inline]
#[target_feature(enable = "avx2")]
fn load_tran_low_body(_op0: impl Fn(isize) -> __m256i) -> __m256i {
    let a_low: __m256i = _op0(0_isize);
    let a_high: __m256i = _op0(8_isize * 4_isize);
    return _mm256_packs_epi32(a_low, a_high);
}

macro_rules! _e_bitdepth_conversion_avx2_h_0 {
    ($vis:vis fn $name:ident($($pn:ident: $pt:ty),*) $(-> $ret:ty)?, $call:expr) => {
        #[inline]
        #[target_feature(enable = "avx2")]
        $vis unsafe fn $name($(mut $pn: $pt),*) $(-> $ret)? {
            // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments are valid for the region and alignment accessed by `$name`.
            $call
        }
    };
}
_e_bitdepth_conversion_avx2_h_0!(pub fn load_tran_low(a: *const i32) -> __m256i, load_tran_low_body(_rdu_b(a)));

#[inline]
#[target_feature(enable = "avx2")]
fn store_tran_low_body(a: __m256i, _op0: impl Fn(isize, __m256i)) {
    let one: __m256i = _mm256_set1_epi16(1);
    let a_hi: __m256i = _mm256_mulhi_epi16(a, one);
    let a_lo: __m256i = _mm256_mullo_epi16(a, one);
    let a_1: __m256i = _mm256_unpacklo_epi16(a_lo, a_hi);
    let a_2: __m256i = _mm256_unpackhi_epi16(a_lo, a_hi);
    _op0(0_isize, a_1);
    _op0(8_isize * 4_isize, a_2);
}

_e_bitdepth_conversion_avx2_h_0!(pub fn store_tran_low(a: __m256i, b: *mut i32), store_tran_low_body(a, _wru_b(b)));
