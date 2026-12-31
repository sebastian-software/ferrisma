/*
 *
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/av1/common/arm/av1_txfm_neon.c
// (ADR 0056). Intrinsic sequence and names follow the original. For a
// negative `bit` (left shift), av1_round_shift_array_c saturates to the int32
// range, while VRSHL wraps; the two agree whenever the shifted value fits in
// int32, which holds for the original test's inputs.
use core::arch::aarch64::*;

/// Loads four contiguous `i32` values into a NEON `int32x4_t` vector safely
/// with zero runtime bounds checks.
#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_s32x4(s: &[i32; 4]) -> int32x4_t {
    let mut v = vdupq_n_s32(s[0]);
    v = vsetq_lane_s32::<1>(s[1], v);
    v = vsetq_lane_s32::<2>(s[2], v);
    vsetq_lane_s32::<3>(s[3], v)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn round_shift_array_slice(arr: &mut [i32], bit: i32) {
    if bit == 0 {
        return;
    }
    let dup_bits_n_32x4: int32x4_t = vdupq_n_s32(-bit);
    let (chunks, _) = arr.as_chunks_mut::<4>();
    for chunk in chunks {
        let mut tmp_q_s32: int32x4_t = load_s32x4(chunk);
        tmp_q_s32 = vrshlq_s32(tmp_q_s32, dup_bits_n_32x4);
        chunk[0] = vgetq_lane_s32::<0>(tmp_q_s32);
        chunk[1] = vgetq_lane_s32::<1>(tmp_q_s32);
        chunk[2] = vgetq_lane_s32::<2>(tmp_q_s32);
        chunk[3] = vgetq_lane_s32::<3>(tmp_q_s32);
    }
}

// SAFETY: caller guarantees that when `size > 0 && bit != 0`, `arr` points to
// `size` initialized, writable, 4-byte-aligned `i32` elements with
// `size % 4 == 0`.
pub unsafe extern "C-unwind" fn av1_round_shift_array_neon(arr: *mut i32, size: i32, bit: i32) {
    debug_assert!(size % 4 == 0);
    if bit == 0 || size <= 0 {
        return;
    }
    let slice = core::slice::from_raw_parts_mut(arr, size as usize);
    round_shift_array_slice(slice, bit);
}
