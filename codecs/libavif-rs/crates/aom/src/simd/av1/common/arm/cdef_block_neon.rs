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

// Translated by hand from upstream/aom/av1/common/arm/cdef_block_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; only the AOM_ARCH_AARCH64 branches are retained. Pointer
// increments that carry a loop to its next row use wrapping_offset, because
// the C original advances past the last row after the final iteration.
use core::arch::aarch64::*;
use core::ffi::c_void;
use core::mem::MaybeUninit;

use crate::aom_dsp::aom_dsp_common::AOMMAX;
use crate::aom_ports::bitops::get_msb;
use crate::av1::common::cdef_block::{cdef_dir, cdef_pri_taps, cdef_sec_taps};
use crate::simd::aom_dsp__arm__mem_neon::{
    array_ref, ld_u16x4, ld_u16x4_at, ld_u16x8, ld_u16x8_at, plane_span, row_arr, row_mut_arr,
    st_u16x4_uninit, st_u16x8_uninit, st_u8x4_x2_uninit_plane, st_u8x8_uninit, Plane2D, Plane2DMut,
};
use crate::simd::av1__common__arm__cfl_neon::{
    load_u16x4, load_u8x16, store_u16x4_uninit, store_u16x8_uninit,
};
use crate::simd::av1__common__arm__highbd_reconintra_neon::load_u16x8;
use crate::simd::av1__common__arm__reconintra_neon::load_u8x8;

// av1/common/cdef_block.h (MAX_SB_SIZE_LOG2 = 7 from av1/common/enums.h):
// CDEF_BSTRIDE = ALIGN_POWER_OF_TWO((1 << MAX_SB_SIZE_LOG2) + 2 * CDEF_HBORDER, 3)
const CDEF_BSTRIDE: isize = 144;
// av1/common/cdef_block.h
const CDEF_VERY_LARGE: u16 = 0x4000;

// aom_ports/bitops.h aom_clzll()
#[inline(always)]
fn aom_clzll(n: u64) -> i32 {
    debug_assert!(n != 0);
    n.leading_zeros() as i32
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_copy_rect8_8bit_to_16bit_w8_row(dst_row: &mut [MaybeUninit<u16>; 8], src_row: &[u8; 8]) {
    store_u16x8_uninit(dst_row, vmovl_u8(load_u8x8(src_row)));
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_copy_rect8_8bit_to_16bit_row(dst_row: &mut [MaybeUninit<u16>], src_row: &[u8]) {
    let (src16, src_rem) = src_row.as_chunks::<16>();
    let (dst8, dst_tail) = dst_row.as_chunks_mut::<8>();
    let (dst16, dst8_rem) = dst8.as_chunks_mut::<2>();
    for (s, [d_lo, d_hi]) in src16.iter().zip(dst16.iter_mut()) {
        let row = load_u8x16(s);
        store_u16x8_uninit(d_lo, vmovl_u8(vget_low_u8(row)));
        store_u16x8_uninit(d_hi, vmovl_u8(vget_high_u8(row)));
    }
    let (src8, src_tail) = src_rem.as_chunks::<8>();
    for (s, d) in src8.iter().zip(dst8_rem.iter_mut()) {
        store_u16x8_uninit(d, vmovl_u8(load_u8x8(s)));
    }
    for (s, d) in src_tail.iter().zip(dst_tail.iter_mut()) {
        d.write(u16::from(*s));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_copy_rect8_8bit_to_16bit_plane(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    src: Plane2D<'_, u8>,
    w: usize,
    h: usize,
) {
    if w == 8 {
        for r in 0..h {
            cdef_copy_rect8_8bit_to_16bit_w8_row(row_mut_arr(&mut dst, r), row_arr(&src, r));
        }
    } else {
        for r in 0..h {
            cdef_copy_rect8_8bit_to_16bit_row(dst.row_mut(r), src.row(r));
        }
    }
}

// SAFETY: caller guarantees `src` has `height` initialized readable rows of
// `width` `u8` pixels at stride `sstride`, `dst` is aligned for `u16` and has
// `height` writable (possibly uninitialized) rows of `width` `u16` elements at
// stride `dstride`, and `src` does not overlap `dst`.
pub unsafe extern "C-unwind" fn cdef_copy_rect8_8bit_to_16bit_neon(
    dst: *mut u16,
    dstride: i32,
    src: *const u8,
    sstride: i32,
    width: i32,
    height: i32,
) {
    if width <= 0 || height <= 0 { return; }
    let (w, h) = (width as usize, height as usize);
    cdef_copy_rect8_8bit_to_16bit_plane(Plane2DMut::from_raw(dst.cast(), dstride as isize, w, h), Plane2D::from_raw(src, sstride as isize, w, h), w, h);
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_copy_rect8_16bit_to_16bit_w8_row(dst_row: &mut [MaybeUninit<u16>; 8], src_row: &[u16; 8]) {
    store_u16x8_uninit(dst_row, load_u16x8(src_row));
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_copy_rect8_16bit_to_16bit_row(dst_row: &mut [MaybeUninit<u16>], src_row: &[u16]) {
    let (src8, src_rem) = src_row.as_chunks::<8>();
    let (dst8, dst_rem) = dst_row.as_chunks_mut::<8>();
    for (s, d) in src8.iter().zip(dst8.iter_mut()) {
        store_u16x8_uninit(d, load_u16x8(s));
    }
    let (src4, src_tail) = src_rem.as_chunks::<4>();
    let (dst4, dst_tail) = dst_rem.as_chunks_mut::<4>();
    for (s, d) in src4.iter().zip(dst4.iter_mut()) {
        store_u16x4_uninit(d, load_u16x4(s));
    }
    for (s, d) in src_tail.iter().zip(dst_tail.iter_mut()) {
        d.write(*s);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_copy_rect8_16bit_to_16bit_plane(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    src: Plane2D<'_, u16>,
    w: usize,
    h: usize,
) {
    if w == 8 {
        for r in 0..h {
            cdef_copy_rect8_16bit_to_16bit_w8_row(row_mut_arr(&mut dst, r), row_arr(&src, r));
        }
    } else {
        for r in 0..h {
            cdef_copy_rect8_16bit_to_16bit_row(dst.row_mut(r), src.row(r));
        }
    }
}

// CONFIG_AV1_HIGHBITDEPTH
// SAFETY: caller guarantees `src` is aligned for `u16` and has `height`
// initialized readable rows of `width` `u16` pixels at stride `sstride`, `dst`
// is aligned for `u16` and has `height` writable (possibly uninitialized) rows
// of `width` `u16` elements at stride `dstride`, and `src` does not overlap
// `dst`.
pub unsafe extern "C-unwind" fn cdef_copy_rect8_16bit_to_16bit_neon(
    dst: *mut u16,
    dstride: i32,
    src: *const u16,
    sstride: i32,
    width: i32,
    height: i32,
) {
    if width <= 0 || height <= 0 { return; }
    let (w, h) = (width as usize, height as usize);
    cdef_copy_rect8_16bit_to_16bit_plane(Plane2DMut::from_raw(dst.cast(), dstride as isize, w, h), Plane2D::from_raw(src, sstride as isize, w, h), w, h);
}

#[inline]
#[target_feature(enable = "neon")]
fn hadd_4d_u32x4(costs: [uint32x4_t; 4]) -> uint32x4_t {
    let res01 = vpaddq_u32(costs[0], costs[1]);
    let res23 = vpaddq_u32(costs[2], costs[3]);
    vpaddq_u32(res01, res23)
}

#[inline]
#[target_feature(enable = "neon")]
fn hadd_4d_s16x8(lines: [int16x8_t; 4]) -> int32x4_t {
    let a0 = vpaddq_s16(lines[0], lines[1]);
    let a1 = vpaddq_s16(lines[2], lines[3]);
    let b0 = vpaddq_s16(a0, a1);
    vpaddlq_s16(b0)
}

#[inline]
#[target_feature(enable = "neon")]
fn store_u32x4_to_array(v: uint32x4_t) -> [u32; 4] {
    let u = vreinterpretq_u64_u32(v);
    let lo = vgetq_lane_u64::<0>(u);
    let hi = vgetq_lane_u64::<1>(u);
    [lo as u32, (lo >> 32) as u32, hi as u32, (hi >> 32) as u32]
}

// partial A is a 16-bit vector of the form:
// [x8 x7 x6 x5 x4 x3 x2 x1] and partial B has the form:
// [0  y1 y2 y3 y4 y5 y6 y7].
// This function computes (x1^2+y1^2)*C1 + (x2^2+y2^2)*C2 + ...
// (x7^2+y2^7)*C7 + (x8^2+0^2)*C8 where the C1..C8 constants are in const1
// and const2.
#[inline]
#[target_feature(enable = "neon")]
fn fold_mul_and_sum_neon(
    partiala: int16x8_t,
    mut partialb: int16x8_t,
    const1: uint32x4_t,
    const2: uint32x4_t,
) -> uint32x4_t {
    // Reverse partial B.
    // pattern = { 12 13 10 11 8 9 6 7 4 5 2 3 0 1 14 15 }.
    let pattern = vreinterpretq_u8_u64(vcombine_u64(
        vcreate_u64((0x07060908u64) << 32 | 0x0b0a0d0c),
        vcreate_u64((0x0f0e0100u64) << 32 | 0x03020504),
    ));

    partialb = vreinterpretq_s16_s8(vqtbl1q_s8(vreinterpretq_s8_s16(partialb), pattern));

    // Square and add the corresponding x and y values.
    let mut cost_lo = vmull_s16(vget_low_s16(partiala), vget_low_s16(partiala));
    cost_lo = vmlal_s16(cost_lo, vget_low_s16(partialb), vget_low_s16(partialb));
    let mut cost_hi = vmull_s16(vget_high_s16(partiala), vget_high_s16(partiala));
    cost_hi = vmlal_s16(cost_hi, vget_high_s16(partialb), vget_high_s16(partialb));

    // Multiply by constant.
    let mut cost = vmulq_u32(vreinterpretq_u32_s32(cost_lo), const1);
    cost = vmlaq_u32(cost, vreinterpretq_u32_s32(cost_hi), const2);
    cost
}

// This function computes the cost along directions 4, 5, 6, 7. (4 is diagonal
// down-right, 6 is vertical).
#[inline]
#[target_feature(enable = "neon")]
fn compute_vert_directions_neon(lines: &[int16x8_t; 8], cost: &mut [u32; 4]) -> uint32x4_t {
    let zero = vdupq_n_s16(0);

    // Partial sums for lines 0 and 1.
    let mut partial4a = vextq_s16::<1>(zero, lines[0]);
    partial4a = vaddq_s16(partial4a, vextq_s16::<2>(zero, lines[1]));
    let mut partial4b = vextq_s16::<1>(lines[0], zero);
    partial4b = vaddq_s16(partial4b, vextq_s16::<2>(lines[1], zero));
    let mut tmp = vaddq_s16(lines[0], lines[1]);
    let mut partial5a = vextq_s16::<3>(zero, tmp);
    let mut partial5b = vextq_s16::<3>(tmp, zero);
    let mut partial7a = vextq_s16::<6>(zero, tmp);
    let mut partial7b = vextq_s16::<6>(tmp, zero);
    let mut partial6 = tmp;

    // Partial sums for lines 2 and 3.
    partial4a = vaddq_s16(partial4a, vextq_s16::<3>(zero, lines[2]));
    partial4a = vaddq_s16(partial4a, vextq_s16::<4>(zero, lines[3]));
    partial4b = vaddq_s16(partial4b, vextq_s16::<3>(lines[2], zero));
    partial4b = vaddq_s16(partial4b, vextq_s16::<4>(lines[3], zero));
    tmp = vaddq_s16(lines[2], lines[3]);
    partial5a = vaddq_s16(partial5a, vextq_s16::<4>(zero, tmp));
    partial5b = vaddq_s16(partial5b, vextq_s16::<4>(tmp, zero));
    partial7a = vaddq_s16(partial7a, vextq_s16::<5>(zero, tmp));
    partial7b = vaddq_s16(partial7b, vextq_s16::<5>(tmp, zero));
    partial6 = vaddq_s16(partial6, tmp);

    // Partial sums for lines 4 and 5.
    partial4a = vaddq_s16(partial4a, vextq_s16::<5>(zero, lines[4]));
    partial4a = vaddq_s16(partial4a, vextq_s16::<6>(zero, lines[5]));
    partial4b = vaddq_s16(partial4b, vextq_s16::<5>(lines[4], zero));
    partial4b = vaddq_s16(partial4b, vextq_s16::<6>(lines[5], zero));
    tmp = vaddq_s16(lines[4], lines[5]);
    partial5a = vaddq_s16(partial5a, vextq_s16::<5>(zero, tmp));
    partial5b = vaddq_s16(partial5b, vextq_s16::<5>(tmp, zero));
    partial7a = vaddq_s16(partial7a, vextq_s16::<4>(zero, tmp));
    partial7b = vaddq_s16(partial7b, vextq_s16::<4>(tmp, zero));
    partial6 = vaddq_s16(partial6, tmp);

    // Partial sums for lines 6 and 7.
    partial4a = vaddq_s16(partial4a, vextq_s16::<7>(zero, lines[6]));
    partial4a = vaddq_s16(partial4a, lines[7]);
    partial4b = vaddq_s16(partial4b, vextq_s16::<7>(lines[6], zero));
    tmp = vaddq_s16(lines[6], lines[7]);
    partial5a = vaddq_s16(partial5a, vextq_s16::<6>(zero, tmp));
    partial5b = vaddq_s16(partial5b, vextq_s16::<6>(tmp, zero));
    partial7a = vaddq_s16(partial7a, vextq_s16::<3>(zero, tmp));
    partial7b = vaddq_s16(partial7b, vextq_s16::<3>(tmp, zero));
    partial6 = vaddq_s16(partial6, tmp);

    let const0 = vreinterpretq_u32_u64(vcombine_u64(
        vcreate_u64((420u64) << 32 | 840),
        vcreate_u64((210u64) << 32 | 280),
    ));
    let const1 = vreinterpretq_u32_u64(vcombine_u64(
        vcreate_u64((140u64) << 32 | 168),
        vcreate_u64((105u64) << 32 | 120),
    ));
    let const2 = vreinterpretq_u32_u64(vcombine_u64(
        vcreate_u64(0),
        vcreate_u64((210u64) << 32 | 420),
    ));
    let const3 = vreinterpretq_u32_u64(vcombine_u64(
        vcreate_u64((105u64) << 32 | 140),
        vcreate_u64((105u64) << 32 | 105),
    ));

    // Compute costs in terms of partial sums.
    let mut partial6_s32 = vmull_s16(vget_low_s16(partial6), vget_low_s16(partial6));
    partial6_s32 = vmlal_s16(partial6_s32, vget_high_s16(partial6), vget_high_s16(partial6));

    let costs: [uint32x4_t; 4] = [
        fold_mul_and_sum_neon(partial4a, partial4b, const0, const1),
        fold_mul_and_sum_neon(partial5a, partial5b, const2, const3),
        vmulq_n_u32(vreinterpretq_u32_s32(partial6_s32), 105),
        fold_mul_and_sum_neon(partial7a, partial7b, const2, const3),
    ];

    let res = hadd_4d_u32x4(costs);
    *cost = store_u32x4_to_array(res);
    res
}

#[inline]
#[target_feature(enable = "neon")]
fn fold_mul_and_sum_pairwise_neon(
    partiala: int16x8_t,
    partialb: int16x8_t,
    mut partialc: int16x8_t,
    const0: uint32x4_t,
) -> uint32x4_t {
    // Reverse partial c.
    // pattern = { 10 11 8 9 6 7 4 5 2 3 0 1 12 13 14 15 }.
    let pattern = vreinterpretq_u8_u64(vcombine_u64(
        vcreate_u64((0x05040706u64) << 32 | 0x09080b0a),
        vcreate_u64((0x0f0e0d0cu64) << 32 | 0x01000302),
    ));

    partialc = vreinterpretq_s16_s8(vqtbl1q_s8(vreinterpretq_s8_s16(partialc), pattern));

    let mut partiala_s32 = vpaddlq_s16(partiala);
    let mut partialb_s32 = vpaddlq_s16(partialb);
    let mut partialc_s32 = vpaddlq_s16(partialc);

    partiala_s32 = vmulq_s32(partiala_s32, partiala_s32);
    partialb_s32 = vmulq_s32(partialb_s32, partialb_s32);
    partialc_s32 = vmulq_s32(partialc_s32, partialc_s32);

    partiala_s32 = vaddq_s32(partiala_s32, partialc_s32);

    let mut cost = vmulq_n_u32(vreinterpretq_u32_s32(partialb_s32), 105);
    cost = vmlaq_u32(cost, vreinterpretq_u32_s32(partiala_s32), const0);
    cost
}

// This function computes the cost along directions 0, 1, 2, 3. (0 means
// 45-degree up-right, 2 is horizontal).
#[inline]
#[target_feature(enable = "neon")]
fn compute_horiz_directions_neon(lines: &[int16x8_t; 8], cost: &mut [u32; 4]) -> uint32x4_t {
    let zero = vdupq_n_s16(0);

    // Compute diagonal directions (1, 2, 3).
    // Partial sums for lines 0 and 1.
    let mut partial0a = lines[0];
    partial0a = vaddq_s16(partial0a, vextq_s16::<7>(zero, lines[1]));
    let mut partial0b = vextq_s16::<7>(lines[1], zero);
    let mut partial1a = vaddq_s16(lines[0], vextq_s16::<6>(zero, lines[1]));
    let mut partial1b = vextq_s16::<6>(lines[1], zero);
    let mut partial3a = vextq_s16::<2>(lines[0], zero);
    partial3a = vaddq_s16(partial3a, vextq_s16::<4>(lines[1], zero));
    let mut partial3b = vextq_s16::<2>(zero, lines[0]);
    partial3b = vaddq_s16(partial3b, vextq_s16::<4>(zero, lines[1]));

    // Partial sums for lines 2 and 3.
    partial0a = vaddq_s16(partial0a, vextq_s16::<6>(zero, lines[2]));
    partial0a = vaddq_s16(partial0a, vextq_s16::<5>(zero, lines[3]));
    partial0b = vaddq_s16(partial0b, vextq_s16::<6>(lines[2], zero));
    partial0b = vaddq_s16(partial0b, vextq_s16::<5>(lines[3], zero));
    partial1a = vaddq_s16(partial1a, vextq_s16::<4>(zero, lines[2]));
    partial1a = vaddq_s16(partial1a, vextq_s16::<2>(zero, lines[3]));
    partial1b = vaddq_s16(partial1b, vextq_s16::<4>(lines[2], zero));
    partial1b = vaddq_s16(partial1b, vextq_s16::<2>(lines[3], zero));
    partial3a = vaddq_s16(partial3a, vextq_s16::<6>(lines[2], zero));
    partial3b = vaddq_s16(partial3b, vextq_s16::<6>(zero, lines[2]));
    partial3b = vaddq_s16(partial3b, lines[3]);

    // Partial sums for lines 4 and 5.
    partial0a = vaddq_s16(partial0a, vextq_s16::<4>(zero, lines[4]));
    partial0a = vaddq_s16(partial0a, vextq_s16::<3>(zero, lines[5]));
    partial0b = vaddq_s16(partial0b, vextq_s16::<4>(lines[4], zero));
    partial0b = vaddq_s16(partial0b, vextq_s16::<3>(lines[5], zero));
    partial1b = vaddq_s16(partial1b, lines[4]);
    partial1b = vaddq_s16(partial1b, vextq_s16::<6>(zero, lines[5]));
    let mut partial1c = vextq_s16::<6>(lines[5], zero);
    partial3b = vaddq_s16(partial3b, vextq_s16::<2>(lines[4], zero));
    partial3b = vaddq_s16(partial3b, vextq_s16::<4>(lines[5], zero));
    let mut partial3c = vextq_s16::<2>(zero, lines[4]);
    partial3c = vaddq_s16(partial3c, vextq_s16::<4>(zero, lines[5]));

    // Partial sums for lines 6 and 7.
    partial0a = vaddq_s16(partial0a, vextq_s16::<2>(zero, lines[6]));
    partial0a = vaddq_s16(partial0a, vextq_s16::<1>(zero, lines[7]));
    partial0b = vaddq_s16(partial0b, vextq_s16::<2>(lines[6], zero));
    partial0b = vaddq_s16(partial0b, vextq_s16::<1>(lines[7], zero));
    partial1b = vaddq_s16(partial1b, vextq_s16::<4>(zero, lines[6]));
    partial1b = vaddq_s16(partial1b, vextq_s16::<2>(zero, lines[7]));
    partial1c = vaddq_s16(partial1c, vextq_s16::<4>(lines[6], zero));
    partial1c = vaddq_s16(partial1c, vextq_s16::<2>(lines[7], zero));
    partial3b = vaddq_s16(partial3b, vextq_s16::<6>(lines[6], zero));
    partial3c = vaddq_s16(partial3c, vextq_s16::<6>(zero, lines[6]));
    partial3c = vaddq_s16(partial3c, lines[7]);

    // Special case for direction 2 as it's just a sum along each line.
    let partial2a = hadd_4d_s16x8([lines[0], lines[1], lines[2], lines[3]]);
    let partial2b = hadd_4d_s16x8([lines[4], lines[5], lines[6], lines[7]]);

    let partial2a_u32 = vreinterpretq_u32_s32(vmulq_s32(partial2a, partial2a));
    let partial2b_u32 = vreinterpretq_u32_s32(vmulq_s32(partial2b, partial2b));

    let const0 = vreinterpretq_u32_u64(vcombine_u64(
        vcreate_u64((420u64) << 32 | 840),
        vcreate_u64((210u64) << 32 | 280),
    ));
    let const1 = vreinterpretq_u32_u64(vcombine_u64(
        vcreate_u64((140u64) << 32 | 168),
        vcreate_u64((105u64) << 32 | 120),
    ));
    let const2 = vreinterpretq_u32_u64(vcombine_u64(
        vcreate_u64((210u64) << 32 | 420),
        vcreate_u64((105u64) << 32 | 140),
    ));

    let costs: [uint32x4_t; 4] = [
        fold_mul_and_sum_neon(partial0a, partial0b, const0, const1),
        fold_mul_and_sum_pairwise_neon(partial1a, partial1b, partial1c, const2),
        vmulq_n_u32(vaddq_u32(partial2a_u32, partial2b_u32), 105),
        fold_mul_and_sum_pairwise_neon(partial3c, partial3b, partial3a, const2),
    ];

    let res = hadd_4d_u32x4(costs);
    *cost = store_u32x4_to_array(res);
    res
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_find_dir_core(rows: [uint16x8_t; 8], coeff_shift: i32) -> (i32, i32) {
    let shift = vdupq_n_s16((-coeff_shift) as i16);
    let offset = vdupq_n_u16(128);
    let lines: [int16x8_t; 8] = [
        vreinterpretq_s16_u16(vsubq_u16(vshlq_u16(rows[0], shift), offset)),
        vreinterpretq_s16_u16(vsubq_u16(vshlq_u16(rows[1], shift), offset)),
        vreinterpretq_s16_u16(vsubq_u16(vshlq_u16(rows[2], shift), offset)),
        vreinterpretq_s16_u16(vsubq_u16(vshlq_u16(rows[3], shift), offset)),
        vreinterpretq_s16_u16(vsubq_u16(vshlq_u16(rows[4], shift), offset)),
        vreinterpretq_s16_u16(vsubq_u16(vshlq_u16(rows[5], shift), offset)),
        vreinterpretq_s16_u16(vsubq_u16(vshlq_u16(rows[6], shift), offset)),
        vreinterpretq_s16_u16(vsubq_u16(vshlq_u16(rows[7], shift), offset)),
    ];

    let mut cost_hi = [0u32; 4];
    let mut cost_lo = [0u32; 4];
    // Compute "mostly vertical" directions.
    let cost47 = compute_vert_directions_neon(&lines, &mut cost_hi);
    // Compute "mostly horizontal" directions.
    let cost03 = compute_horiz_directions_neon(&lines, &mut cost_lo);
    let cost: [u32; 8] = [
        cost_lo[0], cost_lo[1], cost_lo[2], cost_lo[3], cost_hi[0], cost_hi[1], cost_hi[2],
        cost_hi[3],
    ];

    // Find max cost as well as its index to get best_dir.
    let cost07 = vmaxq_u32(cost03, cost47);
    let best_cost = vmaxvq_u32(cost07);
    let max_cost = vdupq_n_u32(best_cost);
    let costs = uint8x16x2_t(
        vreinterpretq_u8_u32(vceqq_u32(max_cost, cost03)),
        vreinterpretq_u8_u32(vceqq_u32(max_cost, cost47)),
    );
    // idx = { 28, 24, 20, 16, 12, 8, 4, 0 };
    let idx = vreinterpret_u8_u64(vcreate_u64(0x0004080c1014181c));
    // Get the lowest 8 bit of each 32-bit elements and reverse them.
    let tbl = vqtbl2_u8(costs, idx);
    let a: u64 = vget_lane_u64::<0>(vreinterpret_u64_u8(tbl));
    let best_dir = aom_clzll(a) >> 3;

    // Difference between the optimal variance and the variance along the
    // orthogonal direction. Again, the sum(x^2) terms cancel out.
    let var = (best_cost.wrapping_sub(cost[((best_dir + 4) & 7) as usize]) as i32) >> 10;
    (best_dir, var)
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_find_dir_plane(img: Plane2D<'_, u16>, coeff_shift: i32) -> (i32, i32) {
    let rows: [uint16x8_t; 8] = core::array::from_fn(|i| ld_u16x8(row_arr(&img, i)));
    cdef_find_dir_core(rows, coeff_shift)
}

// SAFETY: caller guarantees `img` is aligned for `u16` and has 8 initialized
// readable rows of 8 `u16` samples at stride `stride`, and `var` points to a
// writable `i32`.
pub unsafe extern "C-unwind" fn cdef_find_dir_neon(
    img: *const u16,
    stride: i32,
    var: *mut i32,
    coeff_shift: i32,
) -> i32 {
    let (best_dir, out_var) = cdef_find_dir_plane(Plane2D::from_raw(img, stride as isize, 8, 8), coeff_shift);
    *var = out_var;
    best_dir
}

// SAFETY: caller guarantees `img1` and `img2` each satisfy `cdef_find_dir_neon`
// for 8x8 blocks at stride `stride`, and `var_out_1st`, `var_out_2nd`,
// `out_dir_1st_8x8`, and `out_dir_2nd_8x8` are valid writable `i32` pointers.
pub unsafe extern "C-unwind" fn cdef_find_dir_dual_neon(
    img1: *const u16,
    img2: *const u16,
    stride: i32,
    var_out_1st: *mut i32,
    var_out_2nd: *mut i32,
    coeff_shift: i32,
    out_dir_1st_8x8: *mut i32,
    out_dir_2nd_8x8: *mut i32,
) {
    *out_dir_1st_8x8 = cdef_find_dir_neon(img1, stride, var_out_1st, coeff_shift);
    *out_dir_2nd_8x8 = cdef_find_dir_neon(img2, stride, var_out_2nd, coeff_shift);
}

// sign(a-b) * min(abs(a-b), max(0, threshold - (abs(a-b) >> adjdamp)))
#[inline]
#[target_feature(enable = "neon")]
fn constrain16(a: uint16x8_t, b: uint16x8_t, threshold: u32, adjdamp: i32) -> int16x8_t {
    let diff = vabdq_u16(a, b);
    let a_gt_b = vcgtq_u16(a, b);
    let s = vqsubq_u16(
        vdupq_n_u16(threshold as u16),
        vshlq_u16(diff, vdupq_n_s16((-adjdamp) as i16)),
    );
    let clip = vreinterpretq_s16_u16(vminq_u16(diff, s));
    vbslq_s16(a_gt_b, clip, vnegq_s16(clip))
}

#[inline]
#[target_feature(enable = "neon")]
fn primary_filter(
    s: uint16x8_t,
    tap: &[uint16x8_t; 4],
    pri_taps: [i32; 2],
    pri_strength: i32,
    pri_damping: i32,
    sum: &mut int16x8_t,
) {
    // Near taps
    let mut n0 = constrain16(tap[0], s, pri_strength as u32, pri_damping);
    let n1 = constrain16(tap[1], s, pri_strength as u32, pri_damping);
    n0 = vaddq_s16(n0, n1);
    *sum = vmlaq_n_s16(*sum, n0, pri_taps[0] as i16);

    // Far taps
    let mut f0 = constrain16(tap[2], s, pri_strength as u32, pri_damping);
    let f1 = constrain16(tap[3], s, pri_strength as u32, pri_damping);
    f0 = vaddq_s16(f0, f1);
    *sum = vmlaq_n_s16(*sum, f0, pri_taps[1] as i16);
}

#[inline]
#[target_feature(enable = "neon")]
fn secondary_filter(
    s: uint16x8_t,
    tap: &[uint16x8_t; 8],
    sec_taps: [i32; 2],
    sec_strength: i32,
    sec_damping: i32,
    sum: &mut int16x8_t,
) {
    // Near taps
    let mut s0 = constrain16(tap[0], s, sec_strength as u32, sec_damping);
    let mut s1 = constrain16(tap[1], s, sec_strength as u32, sec_damping);
    let mut s2 = constrain16(tap[2], s, sec_strength as u32, sec_damping);
    let mut s3 = constrain16(tap[3], s, sec_strength as u32, sec_damping);

    s0 = vaddq_s16(s0, s1);
    s2 = vaddq_s16(s2, s3);
    s0 = vaddq_s16(s0, s2);
    *sum = vmlaq_n_s16(*sum, s0, sec_taps[0] as i16);

    // Far taps
    s0 = constrain16(tap[4], s, sec_strength as u32, sec_damping);
    s1 = constrain16(tap[5], s, sec_strength as u32, sec_damping);
    s2 = constrain16(tap[6], s, sec_strength as u32, sec_damping);
    s3 = constrain16(tap[7], s, sec_strength as u32, sec_damping);

    s0 = vaddq_s16(s0, s1);
    s2 = vaddq_s16(s2, s3);
    s0 = vaddq_s16(s0, s2);
    *sum = vmlaq_n_s16(*sum, s0, sec_taps[1] as i16);
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_finalize_s16(s: uint16x8_t, mut sum: int16x8_t) -> int16x8_t {
    // res = s + ((sum - (sum < 0) + 8) >> 4)
    sum = vaddq_s16(sum, vreinterpretq_s16_u16(vcltq_s16(sum, vdupq_n_s16(0))));
    vrsraq_n_s16::<4>(vreinterpretq_s16_u16(s), sum)
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn cdef_filter_8_0_step(
    s: uint16x8_t,
    pri_src: &[uint16x8_t; 4],
    sec_src: &[uint16x8_t; 8],
    pri_taps: [i32; 2],
    sec_taps: [i32; 2],
    pri_strength: i32,
    sec_strength: i32,
    pri_damping: i32,
    sec_damping: i32,
) -> uint8x8_t {
    let cdef_large_value_mask = vdupq_n_u16(!CDEF_VERY_LARGE);
    let mut sum = vdupq_n_s16(0);
    let mut min = s;
    let mut max = s;

    primary_filter(s, pri_src, pri_taps, pri_strength, pri_damping, &mut sum);

    let mut pri_max0 = vmaxq_u8(
        vreinterpretq_u8_u16(pri_src[0]),
        vreinterpretq_u8_u16(pri_src[1]),
    );
    let pri_max1 = vmaxq_u8(
        vreinterpretq_u8_u16(pri_src[2]),
        vreinterpretq_u8_u16(pri_src[3]),
    );
    pri_max0 = vmaxq_u8(pri_max0, pri_max1);
    max = vmaxq_u16(
        max,
        vandq_u16(vreinterpretq_u16_u8(pri_max0), cdef_large_value_mask),
    );

    let mut pri_min0 = vminq_u16(pri_src[0], pri_src[1]);
    let pri_min1 = vminq_u16(pri_src[2], pri_src[3]);
    pri_min0 = vminq_u16(pri_min0, pri_min1);
    min = vminq_u16(min, pri_min0);

    secondary_filter(s, sec_src, sec_taps, sec_strength, sec_damping, &mut sum);

    let mut sec_max0 = vmaxq_u8(
        vreinterpretq_u8_u16(sec_src[0]),
        vreinterpretq_u8_u16(sec_src[1]),
    );
    let sec_max1 = vmaxq_u8(
        vreinterpretq_u8_u16(sec_src[2]),
        vreinterpretq_u8_u16(sec_src[3]),
    );
    let mut sec_max2 = vmaxq_u8(
        vreinterpretq_u8_u16(sec_src[4]),
        vreinterpretq_u8_u16(sec_src[5]),
    );
    let sec_max3 = vmaxq_u8(
        vreinterpretq_u8_u16(sec_src[6]),
        vreinterpretq_u8_u16(sec_src[7]),
    );
    sec_max0 = vmaxq_u8(sec_max0, sec_max1);
    sec_max2 = vmaxq_u8(sec_max2, sec_max3);
    sec_max0 = vmaxq_u8(sec_max0, sec_max2);
    max = vmaxq_u16(
        max,
        vandq_u16(vreinterpretq_u16_u8(sec_max0), cdef_large_value_mask),
    );

    let mut sec_min0 = vminq_u16(sec_src[0], sec_src[1]);
    let sec_min1 = vminq_u16(sec_src[2], sec_src[3]);
    let mut sec_min2 = vminq_u16(sec_src[4], sec_src[5]);
    let sec_min3 = vminq_u16(sec_src[6], sec_src[7]);
    sec_min0 = vminq_u16(sec_min0, sec_min1);
    sec_min2 = vminq_u16(sec_min2, sec_min3);
    sec_min0 = vminq_u16(sec_min0, sec_min2);
    min = vminq_u16(min, sec_min0);

    let mut res_s16 = cdef_finalize_s16(s, sum);
    res_s16 = vminq_s16(
        vmaxq_s16(res_s16, vreinterpretq_s16_u16(min)),
        vreinterpretq_s16_u16(max),
    );
    vqmovun_s16(res_s16)
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn cdef_filter_16_0_step(
    s: uint16x8_t,
    pri_src: &[uint16x8_t; 4],
    sec_src: &[uint16x8_t; 8],
    pri_taps: [i32; 2],
    sec_taps: [i32; 2],
    pri_strength: i32,
    sec_strength: i32,
    pri_damping: i32,
    sec_damping: i32,
) -> uint16x8_t {
    let cdef_large_value_mask = vdupq_n_u16(!CDEF_VERY_LARGE);
    let mut sum = vdupq_n_s16(0);
    let mut min = s;
    let mut max = s;

    primary_filter(s, pri_src, pri_taps, pri_strength, pri_damping, &mut sum);

    let mut pri_min0 = vminq_u16(pri_src[0], pri_src[1]);
    let pri_min1 = vminq_u16(pri_src[2], pri_src[3]);
    pri_min0 = vminq_u16(pri_min0, pri_min1);
    min = vminq_u16(min, pri_min0);

    let pm0 = vandq_u16(pri_src[0], cdef_large_value_mask);
    let pm1 = vandq_u16(pri_src[1], cdef_large_value_mask);
    let pm2 = vandq_u16(pri_src[2], cdef_large_value_mask);
    let pm3 = vandq_u16(pri_src[3], cdef_large_value_mask);
    max = vmaxq_u16(max, vmaxq_u16(vmaxq_u16(pm0, pm1), vmaxq_u16(pm2, pm3)));

    secondary_filter(s, sec_src, sec_taps, sec_strength, sec_damping, &mut sum);

    let mut sec_min0 = vminq_u16(sec_src[0], sec_src[1]);
    let sec_min1 = vminq_u16(sec_src[2], sec_src[3]);
    let mut sec_min2 = vminq_u16(sec_src[4], sec_src[5]);
    let sec_min3 = vminq_u16(sec_src[6], sec_src[7]);
    sec_min0 = vminq_u16(sec_min0, sec_min1);
    sec_min2 = vminq_u16(sec_min2, sec_min3);
    sec_min0 = vminq_u16(sec_min0, sec_min2);
    min = vminq_u16(min, sec_min0);

    let sm0 = vmaxq_u16(
        vandq_u16(sec_src[0], cdef_large_value_mask),
        vandq_u16(sec_src[1], cdef_large_value_mask),
    );
    let sm1 = vmaxq_u16(
        vandq_u16(sec_src[2], cdef_large_value_mask),
        vandq_u16(sec_src[3], cdef_large_value_mask),
    );
    let sm2 = vmaxq_u16(
        vandq_u16(sec_src[4], cdef_large_value_mask),
        vandq_u16(sec_src[5], cdef_large_value_mask),
    );
    let sm3 = vmaxq_u16(
        vandq_u16(sec_src[6], cdef_large_value_mask),
        vandq_u16(sec_src[7], cdef_large_value_mask),
    );
    max = vmaxq_u16(max, vmaxq_u16(vmaxq_u16(sm0, sm1), vmaxq_u16(sm2, sm3)));

    let mut res = cdef_finalize_s16(s, sum);
    res = vminq_s16(
        vmaxq_s16(res, vreinterpretq_s16_u16(min)),
        vreinterpretq_s16_u16(max),
    );
    vreinterpretq_u16_s16(res)
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_filter_pri_step(
    s: uint16x8_t,
    pri_src: &[uint16x8_t; 4],
    pri_taps: [i32; 2],
    pri_strength: i32,
    pri_damping: i32,
) -> int16x8_t {
    let mut sum = vdupq_n_s16(0);
    primary_filter(s, pri_src, pri_taps, pri_strength, pri_damping, &mut sum);
    cdef_finalize_s16(s, sum)
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_filter_sec_step(
    s: uint16x8_t,
    sec_src: &[uint16x8_t; 8],
    sec_taps: [i32; 2],
    sec_strength: i32,
    sec_damping: i32,
) -> int16x8_t {
    let mut sum = vdupq_n_s16(0);
    secondary_filter(s, sec_src, sec_taps, sec_strength, sec_damping, &mut sum);
    cdef_finalize_s16(s, sum)
}

struct CdefFilterCfg {
    po: [isize; 2],
    so: [isize; 4],
    pri_taps: [i32; 2],
    sec_taps: [i32; 2],
    pri_strength: i32,
    sec_strength: i32,
    pri_damping: i32,
    sec_damping: i32,
}

#[inline(always)]
fn cdef_filter_cfg<const ENABLE_PRI: bool, const ENABLE_SEC: bool>(
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
) -> CdefFilterCfg {
    let po = if ENABLE_PRI {
        [cdef_dir(dir, 0) as isize, cdef_dir(dir, 1) as isize]
    } else {
        [0, 0]
    };
    let so = if ENABLE_SEC {
        [
            cdef_dir(dir + 2, 0) as isize,
            cdef_dir(dir - 2, 0) as isize,
            cdef_dir(dir + 2, 1) as isize,
            cdef_dir(dir - 2, 1) as isize,
        ]
    } else {
        [0; 4]
    };
    let pri_taps = if ENABLE_PRI {
        cdef_pri_taps[((pri_strength >> coeff_shift) & 1) as usize]
    } else {
        [0, 0]
    };
    let pri_damping = if ENABLE_PRI && pri_strength != 0 {
        AOMMAX(0, pri_damping - get_msb(pri_strength as u32))
    } else {
        pri_damping
    };
    let sec_damping = if ENABLE_SEC && sec_strength != 0 {
        AOMMAX(0, sec_damping - get_msb(sec_strength as u32))
    } else {
        sec_damping
    };
    CdefFilterCfg {
        po,
        so,
        pri_taps,
        sec_taps: cdef_sec_taps,
        pri_strength,
        sec_strength,
        pri_damping,
        sec_damping,
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_filter_dispatch_8<const ENABLE_PRI: bool, const ENABLE_SEC: bool>(
    s: uint16x8_t,
    pri_src: &[uint16x8_t; 4],
    sec_src: &[uint16x8_t; 8],
    cfg: &CdefFilterCfg,
) -> uint8x8_t {
    match (ENABLE_PRI, ENABLE_SEC) {
        (true, true) => cdef_filter_8_0_step(
            s, pri_src, sec_src, cfg.pri_taps, cfg.sec_taps, cfg.pri_strength, cfg.sec_strength,
            cfg.pri_damping, cfg.sec_damping,
        ),
        (true, false) => vqmovun_s16(cdef_filter_pri_step(
            s, pri_src, cfg.pri_taps, cfg.pri_strength, cfg.pri_damping,
        )),
        (false, true) => vqmovun_s16(cdef_filter_sec_step(
            s, sec_src, cfg.sec_taps, cfg.sec_strength, cfg.sec_damping,
        )),
        (false, false) => vqmovn_u16(s),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn cdef_filter_dispatch_16<const ENABLE_PRI: bool, const ENABLE_SEC: bool>(
    s: uint16x8_t,
    pri_src: &[uint16x8_t; 4],
    sec_src: &[uint16x8_t; 8],
    cfg: &CdefFilterCfg,
) -> uint16x8_t {
    match (ENABLE_PRI, ENABLE_SEC) {
        (true, true) => cdef_filter_16_0_step(
            s, pri_src, sec_src, cfg.pri_taps, cfg.sec_taps, cfg.pri_strength, cfg.sec_strength,
            cfg.pri_damping, cfg.sec_damping,
        ),
        (true, false) => vreinterpretq_u16_s16(cdef_filter_pri_step(
            s, pri_src, cfg.pri_taps, cfg.pri_strength, cfg.pri_damping,
        )),
        (false, true) => vreinterpretq_u16_s16(cdef_filter_sec_step(
            s, sec_src, cfg.sec_taps, cfg.sec_strength, cfg.sec_damping,
        )),
        (false, false) => s,
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn cdef_filter_block_plane<
    const HIGHBD: bool,
    const ENABLE_PRI: bool,
    const ENABLE_SEC: bool,
    const W8: bool,
>(
    mut dst8: Plane2DMut<'_, MaybeUninit<u8>>,
    mut dst16: Plane2DMut<'_, MaybeUninit<u16>>,
    in_slice: &[u16],
    in_origin: usize,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_height: usize,
) {
    let cfg = cdef_filter_cfg::<ENABLE_PRI, ENABLE_SEC>(
        pri_strength, sec_strength, dir, pri_damping, sec_damping, coeff_shift,
    );
    const CENTER: usize = 2 * CDEF_BSTRIDE as usize + 2;
    const WIN_W8: usize = 4 * CDEF_BSTRIDE as usize + 12;
    const WIN_W4: usize = 5 * CDEF_BSTRIDE as usize + 8;
    let use_win = (ENABLE_PRI || ENABLE_SEC) && in_origin == CENTER;
    let p_idx = [
        (CENTER as isize + cfg.po[0]) as usize,
        (CENTER as isize - cfg.po[0]) as usize,
        (CENTER as isize + cfg.po[1]) as usize,
        (CENTER as isize - cfg.po[1]) as usize,
    ];
    let s_idx = [
        (CENTER as isize + cfg.so[0]) as usize,
        (CENTER as isize - cfg.so[0]) as usize,
        (CENTER as isize + cfg.so[1]) as usize,
        (CENTER as isize - cfg.so[1]) as usize,
        (CENTER as isize + cfg.so[2]) as usize,
        (CENTER as isize - cfg.so[2]) as usize,
        (CENTER as isize + cfg.so[3]) as usize,
        (CENTER as isize - cfg.so[3]) as usize,
    ];
    if use_win {
        assert!(p_idx.iter().all(|&i| i <= 2 * CENTER));
        assert!(s_idx.iter().all(|&i| i <= 2 * CENTER));
    }
    let step_h: usize = if W8 { 1 } else { 2 };
    let mut r = 0usize;
    while r < block_height {
        let (s, pri, sec) = if use_win {
            let row_start = r * CDEF_BSTRIDE as usize;
            if W8 {
                let win: &[u16; WIN_W8] = array_ref(in_slice, row_start);
                let ld = |idx: usize| ld_u16x8(array_ref(win, idx));
                let s = ld(CENTER);
                let pri = if ENABLE_PRI {
                    [ld(p_idx[0]), ld(p_idx[1]), ld(p_idx[2]), ld(p_idx[3])]
                } else {
                    [s; 4]
                };
                let sec = if ENABLE_SEC {
                    [
                        ld(s_idx[0]), ld(s_idx[1]), ld(s_idx[2]), ld(s_idx[3]),
                        ld(s_idx[4]), ld(s_idx[5]), ld(s_idx[6]), ld(s_idx[7]),
                    ]
                } else {
                    [s; 8]
                };
                (s, pri, sec)
            } else {
                let win: &[u16; WIN_W4] = array_ref(in_slice, row_start);
                let ld = |idx: usize| {
                    vcombine_u16(
                        ld_u16x4(array_ref(win, idx)),
                        ld_u16x4(array_ref(win, idx + CDEF_BSTRIDE as usize)),
                    )
                };
                let s = ld(CENTER);
                let pri = if ENABLE_PRI {
                    [ld(p_idx[0]), ld(p_idx[1]), ld(p_idx[2]), ld(p_idx[3])]
                } else {
                    [s; 4]
                };
                let sec = if ENABLE_SEC {
                    [
                        ld(s_idx[0]), ld(s_idx[1]), ld(s_idx[2]), ld(s_idx[3]),
                        ld(s_idx[4]), ld(s_idx[5]), ld(s_idx[6]), ld(s_idx[7]),
                    ]
                } else {
                    [s; 8]
                };
                (s, pri, sec)
            }
        } else {
            let base = in_origin as isize + r as isize * CDEF_BSTRIDE;
            let load = |off: isize| -> uint16x8_t {
                let idx = (base + off) as usize;
                if W8 {
                    ld_u16x8_at(in_slice, idx)
                } else {
                    vcombine_u16(ld_u16x4_at(in_slice, idx), ld_u16x4_at(in_slice, idx + CDEF_BSTRIDE as usize))
                }
            };
            let s = load(0);
            let pri = if ENABLE_PRI { [load(cfg.po[0]), load(-cfg.po[0]), load(cfg.po[1]), load(-cfg.po[1])] } else { [s; 4] };
            let sec = if ENABLE_SEC {
                [load(cfg.so[0]), load(-cfg.so[0]), load(cfg.so[1]), load(-cfg.so[1]),
                 load(cfg.so[2]), load(-cfg.so[2]), load(cfg.so[3]), load(-cfg.so[3])]
            } else {
                [s; 8]
            };
            (s, pri, sec)
        };
        if HIGHBD {
            let out = cdef_filter_dispatch_16::<ENABLE_PRI, ENABLE_SEC>(s, &pri, &sec, &cfg);
            if W8 {
                st_u16x8_uninit(row_mut_arr(&mut dst16, r), out);
            } else {
                st_u16x4_uninit(row_mut_arr(&mut dst16, r), vget_low_u16(out));
                st_u16x4_uninit(row_mut_arr(&mut dst16, r + 1), vget_high_u16(out));
            }
        } else {
            let out = cdef_filter_dispatch_8::<ENABLE_PRI, ENABLE_SEC>(s, &pri, &sec, &cfg);
            if W8 {
                st_u8x8_uninit(row_mut_arr(&mut dst8, r), out);
            } else {
                st_u8x4_x2_uninit_plane(&mut dst8, r, out);
            }
        }
        r += step_h;
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn cdef_filter_block_dispatch<const HIGHBD: bool, const ENABLE_PRI: bool, const ENABLE_SEC: bool>(
    dst8: Plane2DMut<'_, MaybeUninit<u8>>,
    dst16: Plane2DMut<'_, MaybeUninit<u16>>,
    in_slice: &[u16],
    in_origin: usize,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: usize,
    block_height: usize,
) {
    if block_width == 8 {
        cdef_filter_block_plane::<HIGHBD, ENABLE_PRI, ENABLE_SEC, true>(
            dst8, dst16, in_slice, in_origin, pri_strength, sec_strength, dir, pri_damping, sec_damping, coeff_shift, block_height,
        );
    } else {
        cdef_filter_block_plane::<HIGHBD, ENABLE_PRI, ENABLE_SEC, false>(
            dst8, dst16, in_slice, in_origin, pri_strength, sec_strength, dir, pri_damping, sec_damping, coeff_shift, block_height,
        );
    }
}

macro_rules! cdef_filter_entry {
    ($name:ident, $highbd:literal, $pri:literal, $sec:literal) => {
        // SAFETY: caller guarantees `dest` is aligned for `u8`/`u16` and has
        // `block_height` writable rows of `block_width` (4 or 8) pixels at
        // stride `dstride` disjoint from `in_`, `in_` has `block_height`
        // initialized rows at stride `CDEF_BSTRIDE` (plus 2-pixel border on
        // all 4 sides when `$pri || $sec`), and `dir` is in `0..8`.
        pub unsafe extern "C-unwind" fn $name(
            dest: *mut c_void, dstride: i32, in_: *const u16, pri_strength: i32,
            sec_strength: i32, dir: i32, pri_damping: i32, sec_damping: i32,
            coeff_shift: i32, block_width: i32, block_height: i32,
        ) {
            let (bw, bh, ds, border) = (block_width as usize, block_height as usize, dstride as isize, if $pri || $sec { 2usize } else { 0 });
            let in_s = core::slice::from_raw_parts(in_.offset(-(border as isize * CDEF_BSTRIDE + border as isize)), plane_span(bh + 2 * border, CDEF_BSTRIDE as usize, bw + 2 * border));
            let (d8, d16) = if $highbd {
                (Plane2DMut::from_raw(core::ptr::NonNull::dangling().as_ptr(), 0, 0, 0), Plane2DMut::from_raw((dest as *mut u16).cast(), ds, bw, bh))
            } else {
                (Plane2DMut::from_raw((dest as *mut u8).cast(), ds, bw, bh), Plane2DMut::from_raw(core::ptr::NonNull::dangling().as_ptr(), 0, 0, 0))
            };
            cdef_filter_block_dispatch::<$highbd, $pri, $sec>(d8, d16, in_s, border * CDEF_BSTRIDE as usize + border, pri_strength, sec_strength, dir, pri_damping, sec_damping, coeff_shift, bw, bh);
        }
    };
}

cdef_filter_entry!(cdef_filter_8_0_neon, false, true, true);
cdef_filter_entry!(cdef_filter_8_1_neon, false, true, false);
cdef_filter_entry!(cdef_filter_8_2_neon, false, false, true);
cdef_filter_entry!(cdef_filter_8_3_neon, false, false, false);
cdef_filter_entry!(cdef_filter_16_0_neon, true, true, true);
cdef_filter_entry!(cdef_filter_16_1_neon, true, true, false);
cdef_filter_entry!(cdef_filter_16_2_neon, true, false, true);
cdef_filter_entry!(cdef_filter_16_3_neon, true, false, false);

#[cfg(test)]
mod concurrent_plane_tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    #[derive(Clone, Copy)]
    struct SendMutPtr<T>(*mut T);
    // SAFETY: test threads access strictly disjoint column ranges of the shared buffer.
    unsafe impl<T> Send for SendMutPtr<T> {}

    #[test]
    fn miri_concurrent_neighbor_cdef_copy_rect8_8bit_to_16bit_neon() {
        const STRIDE: usize = 16;
        const H: usize = 4;
        let mut src = vec![0u8; STRIDE * H];
        for y in 0..H {
            for x in 0..8 {
                src[y * STRIDE + x] = (y * 16 + x + 1) as u8;
            }
        }
        let mut dst = vec![0u16; STRIDE * H];
        let src_base = src.as_mut_ptr();
        let dst_base = dst.as_mut_ptr();
        let s0 = SendMutPtr(src_base);
        let d0 = SendMutPtr(dst_base);
        // SAFETY: `8 < STRIDE`, disjoint neighbor columns `[8..16)`.
        let s1 = SendMutPtr(unsafe { src_base.add(8) });
        let d1 = SendMutPtr(unsafe { dst_base.add(8) });
        let barrier = Arc::new(Barrier::new(2));

        let b0 = barrier.clone();
        let t0 = std::thread::spawn(move || {
            let (s, d) = (s0, d0);
            b0.wait();
            // SAFETY: thread owns columns `[0..8)` of both `src` and `dst`.
            unsafe {
                cdef_copy_rect8_8bit_to_16bit_neon(
                    d.0,
                    STRIDE as i32,
                    s.0 as *const u8,
                    STRIDE as i32,
                    8,
                    H as i32,
                );
            }
        });

        let b1 = barrier;
        let t1 = std::thread::spawn(move || {
            let (s, d) = (s1, d1);
            b1.wait();
            // Concurrently mutate neighbor columns `[8..16)` on both `src` and `dst`.
            for y in 0..H {
                for x in 0..8 {
                    // SAFETY: `[8..16)` is disjoint from thread 0's `[0..8)`.
                    unsafe {
                        *s.0.add(y * STRIDE + x) = 0xEE;
                        *d.0.add(y * STRIDE + x) = 0xBEEF;
                    }
                }
            }
        });

        t0.join().unwrap();
        t1.join().unwrap();

        for y in 0..H {
            for x in 0..8 {
                assert_eq!(dst[y * STRIDE + x], (y * 16 + x + 1) as u16);
                assert_eq!(dst[y * STRIDE + 8 + x], 0xBEEF);
            }
        }
    }
}
