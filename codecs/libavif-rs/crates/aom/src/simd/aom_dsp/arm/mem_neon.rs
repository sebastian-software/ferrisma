/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Safe slice/array NEON load/store and strided-plane helpers replacing the raw
// pointer helpers from upstream/aom/aom_dsp/arm/mem_neon.h (ADR 0056 / L9.5).
// Every helper operates strictly on bounded slices/arrays with release-active
// bounds checks and zero `unsafe`.
#![forbid(unsafe_code)]
#![allow(clippy::too_many_arguments)]

pub(crate) use crate::aom_dsp::aom_convolve::Plane2DMut;
pub(crate) use crate::aom_dsp::variance::Plane2D;
pub(crate) use crate::simd::av1__encoder__arm__txfm_neon::{
    array_mut, array_ref, load_s16x4, load_s16x8, load_s32x4, load_u8x16, load_u8x8,
    store_s16q_to_tran_low_uninit, store_s16x8, store_s32x4,
};
use crate::types::tran_low_t;
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

/// Returns the required flat slice length covering `rows` rows of `width`
/// elements separated by `stride` elements (or `0` when `rows == 0`).
#[inline(always)]
pub(crate) fn plane_span(rows: usize, stride: usize, width: usize) -> usize {
    if rows == 0 {
        0
    } else {
        (rows - 1)
            .checked_mul(stride)
            .and_then(|n| n.checked_add(width))
            .expect("plane span overflow")
    }
}

/// Computes `(base_offset_from_ptr, first_row_index, total_len)` for a slice
/// covering `h` rows of `w` elements at signed `stride`.
#[inline(always)]
pub(crate) fn strided_slice_bounds(h: usize, stride: isize, w: usize) -> (isize, usize, usize) {
    if h == 0 || w == 0 {
        return (0, 0, 0);
    }
    let abs_s = stride.unsigned_abs();
    let span = plane_span(h, abs_s, w);
    if stride >= 0 {
        (0, 0, span)
    } else {
        let off = (h - 1)
            .checked_mul(abs_s)
            .expect("strided slice span overflow");
        (-(off as isize), off, span)
    }
}

/// Returns a fixed-width reference to row `y` at column `0` of `plane`.
#[inline(always)]
pub(crate) fn row_arr<'a, T, const W: usize>(plane: &Plane2D<'a, T>, y: usize) -> &'a [T; W] {
    array_ref(plane.row(y), 0)
}

/// Returns a fixed-width reference to row `y` at column `col` of `plane`.
#[inline(always)]
pub(crate) fn row_arr_at<'a, T, const W: usize>(
    plane: &Plane2D<'a, T>,
    y: usize,
    col: usize,
) -> &'a [T; W] {
    array_ref(plane.row(y), col)
}

/// Returns a fixed-width mutable reference to row `y` at column `0` of `plane`.
#[inline(always)]
pub(crate) fn row_mut_arr<'a, T, const W: usize>(
    plane: &'a mut Plane2DMut<'_, T>,
    y: usize,
) -> &'a mut [T; W] {
    array_mut(plane.row_mut(y), 0)
}

/// Returns a fixed-width mutable reference to row `y` at column `col` of `plane`.
#[inline(always)]
pub(crate) fn row_mut_arr_at<'a, T, const W: usize>(
    plane: &'a mut Plane2DMut<'_, T>,
    y: usize,
    col: usize,
) -> &'a mut [T; W] {
    array_mut(plane.row_mut(y), col)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8_4x2_plane(
    s: &Plane2D<'_, u8>,
    row0: usize,
    row1: usize,
    col: usize,
) -> uint8x8_t {
    ld_u8x4_x2(row_arr_at(s, row0, col), row_arr_at(s, row1, col))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u16_4x2_plane(
    s: &Plane2D<'_, u16>,
    row0: usize,
    row1: usize,
    col: usize,
) -> uint16x8_t {
    vcombine_u16(
        ld_u16x4(row_arr_at(s, row0, col)),
        ld_u16x4(row_arr_at(s, row1, col)),
    )
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8_4x2_plane_mut(
    s: &mut Plane2DMut<'_, u8>,
    row0: usize,
    row1: usize,
    col: usize,
) -> uint8x8_t {
    let a = *row_mut_arr_at::<u8, 4>(s, row0, col);
    let b = *row_mut_arr_at::<u8, 4>(s, row1, col);
    ld_u8x4_x2(&a, &b)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8x4_x2_plane_mut(
    s: &mut Plane2DMut<'_, u8>,
    row0: usize,
    row1: usize,
    col: usize,
    v: uint8x8_t,
) {
    let bytes = vget_lane_u64::<0>(vreinterpret_u64_u8(v)).to_ne_bytes();
    row_mut_arr_at::<u8, 4>(s, row0, col).copy_from_slice(&bytes[..4]);
    row_mut_arr_at::<u8, 4>(s, row1, col).copy_from_slice(&bytes[4..]);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8x4_x2_uninit_plane(
    dst: &mut Plane2DMut<'_, MaybeUninit<u8>>,
    row0: usize,
    v: uint8x8_t,
) {
    st_u8x4_uninit(row_mut_arr(dst, row0), v);
    st_u8x4_hi_uninit(row_mut_arr(dst, row0 + 1), v);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8x4_x4_uninit_plane(
    dst: &mut Plane2DMut<'_, MaybeUninit<u8>>,
    row0: usize,
    v: uint8x16_t,
) {
    st_u8x4_x2_uninit_plane(dst, row0, vget_low_u8(v));
    st_u8x4_x2_uninit_plane(dst, row0 + 2, vget_high_u8(v));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8_8x4_plane(s: &mut Plane2DMut<'_, u8>, row0: usize, col: usize) -> [uint8x8_t; 4] {
    core::array::from_fn(|r| load_u8x8(row_mut_arr_at(s, row0 + r, col)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8_8x4_plane(
    s: &mut Plane2DMut<'_, u8>,
    row0: usize,
    col: usize,
    v: [uint8x8_t; 4],
) {
    for (r, &row) in v.iter().enumerate() {
        st_u8x8(row_mut_arr_at(s, row0 + r, col), row);
    }
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8_16x4_plane(
    s: &mut Plane2DMut<'_, u8>,
    row0: usize,
    col: usize,
) -> [uint8x16_t; 4] {
    core::array::from_fn(|r| ld_u8x16(row_mut_arr_at(s, row0 + r, col)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8_16x4_plane(
    s: &mut Plane2DMut<'_, u8>,
    row0: usize,
    col: usize,
    v: [uint8x16_t; 4],
) {
    for (r, &row) in v.iter().enumerate() {
        st_u8x16(row_mut_arr_at(s, row0 + r, col), row);
    }
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u16_4xn_plane<const N: usize>(
    s: &mut Plane2DMut<'_, u16>,
    row0: usize,
    col: usize,
) -> [uint16x4_t; N] {
    core::array::from_fn(|r| ld_u16x4(row_mut_arr_at(s, row0 + r, col)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u16_4xn_plane<const N: usize>(
    s: &mut Plane2DMut<'_, u16>,
    row0: usize,
    col: usize,
    v: [uint16x4_t; N],
) {
    for (r, &row) in v.iter().enumerate() {
        st_u16x4(row_mut_arr_at(s, row0 + r, col), row);
    }
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u16_8x4_plane(
    s: &mut Plane2DMut<'_, u16>,
    row0: usize,
    col: usize,
) -> [uint16x8_t; 4] {
    core::array::from_fn(|r| ld_u16x8(row_mut_arr_at(s, row0 + r, col)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u16_8x4_plane(
    s: &mut Plane2DMut<'_, u16>,
    row0: usize,
    col: usize,
    v: [uint16x8_t; 4],
) {
    for (r, &row) in v.iter().enumerate() {
        st_u16x8(row_mut_arr_at(s, row0 + r, col), row);
    }
}

/// Computes the flat slice offset for `row` given `first_row` and signed `stride`.
#[inline(always)]
pub(crate) fn strided_row_off(first_row: usize, row: usize, stride: isize) -> usize {
    (first_row as isize + row as isize * stride) as usize
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8x4(s: &[u8; 4]) -> uint8x8_t {
    vreinterpret_u8_u32(vset_lane_u32::<0>(u32::from_ne_bytes(*s), vdup_n_u32(0)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8x4_x2(lo: &[u8; 4], hi: &[u8; 4]) -> uint8x8_t {
    let lo_u64 = u32::from_ne_bytes(*lo) as u64;
    let hi_u64 = u32::from_ne_bytes(*hi) as u64;
    vreinterpret_u8_u64(vcreate_u64(lo_u64 | (hi_u64 << 32)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8x16(s: &[u8; 16]) -> uint8x16_t {
    load_u8x16(s)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8x8(dst: &mut [u8; 8], v: uint8x8_t) {
    *dst = vget_lane_u64::<0>(vreinterpret_u64_u8(v)).to_ne_bytes();
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8x16(dst: &mut [u8; 16], v: uint8x16_t) {
    let v64 = vreinterpretq_u64_u8(v);
    dst[..8].copy_from_slice(&vgetq_lane_u64::<0>(v64).to_ne_bytes());
    dst[8..].copy_from_slice(&vgetq_lane_u64::<1>(v64).to_ne_bytes());
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8x4_uninit(dst: &mut [MaybeUninit<u8>; 4], v: uint8x8_t) {
    let b = vget_lane_u32::<0>(vreinterpret_u32_u8(v)).to_ne_bytes();
    dst.write_copy_of_slice(&b);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8x4_hi_uninit(dst: &mut [MaybeUninit<u8>; 4], v: uint8x8_t) {
    let b = vget_lane_u32::<1>(vreinterpret_u32_u8(v)).to_ne_bytes();
    dst.write_copy_of_slice(&b);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8x8_uninit(dst: &mut [MaybeUninit<u8>; 8], v: uint8x8_t) {
    let b = vget_lane_u64::<0>(vreinterpret_u64_u8(v)).to_ne_bytes();
    dst.write_copy_of_slice(&b);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8x16_uninit(dst: &mut [MaybeUninit<u8>; 16], v: uint8x16_t) {
    let v64 = vreinterpretq_u64_u8(v);
    dst[..8].write_copy_of_slice(&vgetq_lane_u64::<0>(v64).to_ne_bytes());
    dst[8..].write_copy_of_slice(&vgetq_lane_u64::<1>(v64).to_ne_bytes());
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u16x4(s: &[u16; 4]) -> uint16x4_t {
    let b = (s[0] as u64)
        | ((s[1] as u64) << 16)
        | ((s[2] as u64) << 32)
        | ((s[3] as u64) << 48);
    vreinterpret_u16_u64(vcreate_u64(b))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u16x8(s: &[u16; 8]) -> uint16x8_t {
    let v = vdupq_n_u16(s[0]);
    let v = vsetq_lane_u16::<1>(s[1], v);
    let v = vsetq_lane_u16::<2>(s[2], v);
    let v = vsetq_lane_u16::<3>(s[3], v);
    let v = vsetq_lane_u16::<4>(s[4], v);
    let v = vsetq_lane_u16::<5>(s[5], v);
    let v = vsetq_lane_u16::<6>(s[6], v);
    vsetq_lane_u16::<7>(s[7], v)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u16x4(dst: &mut [u16; 4], v: uint16x4_t) {
    let b = vget_lane_u64::<0>(vreinterpret_u64_u16(v));
    dst[0] = b as u16;
    dst[1] = (b >> 16) as u16;
    dst[2] = (b >> 32) as u16;
    dst[3] = (b >> 48) as u16;
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u16x8(dst: &mut [u16; 8], v: uint16x8_t) {
    let (lo, hi) = dst.split_first_chunk_mut::<4>().unwrap();
    let hi: &mut [u16; 4] = hi.try_into().unwrap();
    st_u16x4(lo, vget_low_u16(v));
    st_u16x4(hi, vget_high_u16(v));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u16x4_uninit(dst: &mut [MaybeUninit<u16>; 4], v: uint16x4_t) {
    let b = vget_lane_u64::<0>(vreinterpret_u64_u16(v));
    dst[0].write(b as u16);
    dst[1].write((b >> 16) as u16);
    dst[2].write((b >> 32) as u16);
    dst[3].write((b >> 48) as u16);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u16x8_uninit(dst: &mut [MaybeUninit<u16>; 8], v: uint16x8_t) {
    let (lo, hi) = dst.split_first_chunk_mut::<4>().unwrap();
    let hi: &mut [MaybeUninit<u16>; 4] = hi.try_into().unwrap();
    st_u16x4_uninit(lo, vget_low_u16(v));
    st_u16x4_uninit(hi, vget_high_u16(v));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_s16x4_uninit(dst: &mut [MaybeUninit<i16>; 4], v: int16x4_t) {
    let b = vget_lane_u64::<0>(vreinterpret_u64_s16(v));
    dst[0].write(b as i16);
    dst[1].write((b >> 16) as i16);
    dst[2].write((b >> 32) as i16);
    dst[3].write((b >> 48) as i16);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_s16x8_init(dst: &mut [i16; 8], v: int16x8_t) {
    let v64 = vreinterpretq_u64_s16(v);
    let lo = vgetq_lane_u64::<0>(v64);
    let hi = vgetq_lane_u64::<1>(v64);
    dst[0] = lo as i16;
    dst[1] = (lo >> 16) as i16;
    dst[2] = (lo >> 32) as i16;
    dst[3] = (lo >> 48) as i16;
    dst[4] = hi as i16;
    dst[5] = (hi >> 16) as i16;
    dst[6] = (hi >> 32) as i16;
    dst[7] = (hi >> 48) as i16;
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_s32x4_init(dst: &mut [i32; 4], v: int32x4_t) {
    dst[0] = vgetq_lane_s32::<0>(v);
    dst[1] = vgetq_lane_s32::<1>(v);
    dst[2] = vgetq_lane_s32::<2>(v);
    dst[3] = vgetq_lane_s32::<3>(v);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_s16_to_tran_low_uninit(dst: &mut [MaybeUninit<tran_low_t>; 4], a: int16x4_t) {
    store_s32x4(dst, vmovl_s16(a));
}

// Offset-based slice helpers (Rule A: bounds-checked via `array_ref`/`array_mut`).

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8x4_at(s: &[u8], off: usize) -> uint8x8_t {
    ld_u8x4(array_ref(s, off))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8x8_at(s: &[u8], off: usize) -> uint8x8_t {
    load_u8x8(array_ref(s, off))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8x16_at(s: &[u8], off: usize) -> uint8x16_t {
    ld_u8x16(array_ref(s, off))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u16x4_at(s: &[u16], off: usize) -> uint16x4_t {
    ld_u16x4(array_ref(s, off))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u16x8_at(s: &[u16], off: usize) -> uint16x8_t {
    ld_u16x8(array_ref(s, off))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_s16x4_at(s: &[i16], off: usize) -> int16x4_t {
    load_s16x4(array_ref(s, off))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_s16x8_at(s: &[i16], off: usize) -> int16x8_t {
    load_s16x8(array_ref(s, off))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_s32x4_at(s: &[i32], off: usize) -> int32x4_t {
    load_s32x4(array_ref(s, off))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u8x8_uninit_at(s: &mut [MaybeUninit<u8>], off: usize, v: uint8x8_t) {
    st_u8x8_uninit(array_mut(s, off), v);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_u16x8_uninit_at(s: &mut [MaybeUninit<u16>], off: usize, v: uint16x8_t) {
    st_u16x8_uninit(array_mut(s, off), v);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_s16x8_uninit_at(s: &mut [MaybeUninit<i16>], off: usize, v: int16x8_t) {
    store_s16x8(array_mut(s, off), v);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_s16x8_at(s: &mut [i16], off: usize, v: int16x8_t) {
    st_s16x8_init(array_mut(s, off), v);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_s32x4_at(s: &mut [i32], off: usize, v: int32x4_t) {
    st_s32x4_init(array_mut(s, off), v);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn st_s32x4_uninit_at(s: &mut [MaybeUninit<i32>], off: usize, v: int32x4_t) {
    store_s32x4(array_mut(s, off), v);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld2_u8_at(s: &[u8], off: usize) -> uint8x8x2_t {
    let v = ld_u8x16_at(s, off);
    vuzp_u8(vget_low_u8(v), vget_high_u8(v))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld2_u16_at(s: &[u16], off: usize) -> uint16x4x2_t {
    let v = ld_u16x8_at(s, off);
    vuzp_u16(vget_low_u16(v), vget_high_u16(v))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld2q_u16_at(s: &[u16], off: usize) -> uint16x8x2_t {
    vuzpq_u16(ld_u16x8_at(s, off), ld_u16x8_at(s, off + 8))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld1q_u16_x2_at(s: &[u16], off: usize) -> uint16x8x2_t {
    uint16x8x2_t(ld_u16x8_at(s, off), ld_u16x8_at(s, off + 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_span_basic() {
        assert_eq!(plane_span(0, 64, 16), 0);
        assert_eq!(plane_span(1, 64, 16), 16);
        assert_eq!(plane_span(4, 16, 8), 56);
    }

    #[test]
    #[should_panic(expected = "plane span overflow")]
    fn plane_span_overflow_panics() {
        let _ = plane_span(usize::MAX, 2, 1);
    }

    #[test]
    fn strided_slice_bounds_pos_and_neg() {
        assert_eq!(strided_slice_bounds(0, 16, 8), (0, 0, 0));
        assert_eq!(strided_slice_bounds(4, 16, 0), (0, 0, 0));
        assert_eq!(strided_slice_bounds(4, 16, 8), (0, 0, 56));
        assert_eq!(strided_slice_bounds(4, -16, 8), (-48, 48, 56));
        assert_eq!(strided_row_off(48, 0, -16), 48);
        assert_eq!(strided_row_off(48, 3, -16), 0);
    }

    #[test]
    #[should_panic(expected = "plane span overflow")]
    fn strided_slice_bounds_overflow_panics() {
        let _ = strided_slice_bounds(usize::MAX, -2, 1);
    }

    #[test]
    fn array_ref_and_mut_bounds_ok() {
        let src: [u8; 16] = core::array::from_fn(|i| i as u8);
        assert_eq!(array_ref::<u8, 4>(&src, 12), &[12, 13, 14, 15]);
        assert_eq!(array_ref::<u8, 8>(&src, 8), &[8, 9, 10, 11, 12, 13, 14, 15]);
        assert_eq!(array_ref::<u8, 16>(&src, 0), &src);

        let mut dst = [0u16; 12];
        *array_mut::<u16, 4>(&mut dst, 8) = [1, 2, 3, 4];
        assert_eq!(&dst[8..12], &[1, 2, 3, 4]);

        let mut uninit = [MaybeUninit::<u8>::uninit(); 8];
        array_mut::<MaybeUninit<u8>, 8>(&mut uninit, 0).write_copy_of_slice(&src[..8]);
    }

    #[test]
    #[should_panic]
    fn array_ref_u8x4_panics_on_short_slice() {
        let _ = array_ref::<u8, 4>(&[0u8; 3], 0);
    }

    #[test]
    #[should_panic]
    fn array_ref_u8x8_panics_on_short_slice() {
        let _ = array_ref::<u8, 8>(&[0u8; 7], 0);
    }

    #[test]
    #[should_panic]
    fn array_ref_u8x16_panics_on_short_slice() {
        let _ = array_ref::<u8, 16>(&[0u8; 15], 0);
    }

    #[test]
    #[should_panic]
    fn array_mut_u8x8_panics_on_short_slice() {
        let mut buf = [0u8; 7];
        let _ = array_mut::<u8, 8>(&mut buf, 0);
    }

    #[test]
    #[should_panic]
    fn array_ref_u16x8_panics_on_short_slice() {
        let _ = array_ref::<u16, 8>(&[0u16; 7], 0);
    }

    #[test]
    #[should_panic]
    fn array_mut_uninit_u16x8_panics_on_short_slice() {
        let mut buf = [MaybeUninit::<u16>::uninit(); 7];
        let _ = array_mut::<MaybeUninit<u16>, 8>(&mut buf, 0);
    }
}
