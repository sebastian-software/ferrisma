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
// bounds checks. The only `unsafe` is in `vector_mem`, whose functions pass an
// 8- or 16-byte array reference to the matching load or store intrinsic.
#![deny(unsafe_code)]
#![allow(clippy::too_many_arguments)]

pub(crate) use crate::aom_dsp::aom_convolve::Plane2DMut;
pub(crate) use crate::aom_dsp::variance::Plane2D;
pub(crate) use crate::simd::av1__encoder__arm__txfm_neon::{
    load_u8x8, store_s16q_to_tran_low_uninit,
};
use crate::types::tran_low_t;
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

pub(crate) use vector_mem::*;

/// Whole-vector loads and stores on fixed-size arrays.
///
/// Composing these from lanes in safe code only sometimes yields a single
/// `ldr`/`str`. LLVM splits the lane chain into several narrow accesses for
/// 4-lane vectors and ahead of a widening `vget_low_*`/`vget_high_*`.
#[allow(unsafe_code)]
mod vector_mem {
    use super::*;

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn ld_u8x16(s: &[u8; 16]) -> uint8x16_t {
        // SAFETY: `s` refers to 16 initialized `u8` values, the 16 bytes that
        // the intrinsic reads.
        unsafe { vld1q_u8(s.as_ptr()) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn ld_u16x8(s: &[u16; 8]) -> uint16x8_t {
        // SAFETY: `s` refers to 8 initialized `u16` values, the 16 bytes that
        // the intrinsic reads.
        unsafe { vld1q_u16(s.as_ptr()) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn load_s16x8(s: &[i16; 8]) -> int16x8_t {
        // SAFETY: `s` refers to 8 initialized `i16` values, the 16 bytes that
        // the intrinsic reads.
        unsafe { vld1q_s16(s.as_ptr()) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn load_s32x4(s: &[i32; 4]) -> int32x4_t {
        // SAFETY: `s` refers to 4 initialized `i32` values, the 16 bytes that
        // the intrinsic reads.
        unsafe { vld1q_s32(s.as_ptr()) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn st_u8x16(dst: &mut [u8; 16], v: uint8x16_t) {
        // SAFETY: `dst` refers exclusively to 16 writable `u8` slots, the 16
        // bytes that the intrinsic writes.
        unsafe { vst1q_u8(dst.as_mut_ptr(), v) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn st_u16x8(dst: &mut [u16; 8], v: uint16x8_t) {
        // SAFETY: `dst` refers exclusively to 8 writable `u16` slots, the 16
        // bytes that the intrinsic writes.
        unsafe { vst1q_u16(dst.as_mut_ptr(), v) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn st_u8x16_uninit(dst: &mut [MaybeUninit<u8>; 16], v: uint8x16_t) {
        // SAFETY: `dst` refers exclusively to 16 writable `u8` slots, the 16
        // bytes that the intrinsic writes.
        unsafe { vst1q_u8(dst.as_mut_ptr().cast(), v) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn st_u16x8_uninit(dst: &mut [MaybeUninit<u16>; 8], v: uint16x8_t) {
        // SAFETY: `dst` refers exclusively to 8 writable `u16` slots, the 16
        // bytes that the intrinsic writes.
        unsafe { vst1q_u16(dst.as_mut_ptr().cast(), v) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn store_s16x8(dst: &mut [MaybeUninit<i16>; 8], v: int16x8_t) {
        // SAFETY: `dst` refers exclusively to 8 writable `i16` slots, the 16
        // bytes that the intrinsic writes.
        unsafe { vst1q_s16(dst.as_mut_ptr().cast(), v) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn store_s32x4(dst: &mut [MaybeUninit<i32>; 4], v: int32x4_t) {
        // SAFETY: `dst` refers exclusively to 4 writable `i32` slots, the 16
        // bytes that the intrinsic writes.
        unsafe { vst1q_s32(dst.as_mut_ptr().cast(), v) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn ld_u16x4(s: &[u16; 4]) -> uint16x4_t {
        // SAFETY: `s` refers to 4 initialized `u16` values, the 8 bytes that
        // the intrinsic reads.
        unsafe { vld1_u16(s.as_ptr()) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn load_s16x4(s: &[i16; 4]) -> int16x4_t {
        // SAFETY: `s` refers to 4 initialized `i16` values, the 8 bytes that
        // the intrinsic reads.
        unsafe { vld1_s16(s.as_ptr()) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn st_u16x4(dst: &mut [u16; 4], v: uint16x4_t) {
        // SAFETY: `dst` refers exclusively to 4 writable `u16` slots, the 8
        // bytes that the intrinsic writes.
        unsafe { vst1_u16(dst.as_mut_ptr(), v) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn st_u16x4_uninit(dst: &mut [MaybeUninit<u16>; 4], v: uint16x4_t) {
        // SAFETY: `dst` refers exclusively to 4 writable `u16` slots, the 8
        // bytes that the intrinsic writes.
        unsafe { vst1_u16(dst.as_mut_ptr().cast(), v) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn st_s16x4_uninit(dst: &mut [MaybeUninit<i16>; 4], v: int16x4_t) {
        // SAFETY: `dst` refers exclusively to 4 writable `i16` slots, the 8
        // bytes that the intrinsic writes.
        unsafe { vst1_s16(dst.as_mut_ptr().cast(), v) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn st_s16x8(dst: &mut [i16; 8], v: int16x8_t) {
        // SAFETY: `dst` refers exclusively to 8 writable `i16` slots, the 16
        // bytes that the intrinsic writes.
        unsafe { vst1q_s16(dst.as_mut_ptr(), v) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn st_s32x4(dst: &mut [i32; 4], v: int32x4_t) {
        // SAFETY: `dst` refers exclusively to 4 writable `i32` slots, the 16
        // bytes that the intrinsic writes.
        unsafe { vst1q_s32(dst.as_mut_ptr(), v) }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    pub(crate) fn load_f32x4(s: &[f32; 4]) -> float32x4_t {
        // SAFETY: `s` refers to 4 initialized `f32` values, the 16 bytes that
        // the intrinsic reads.
        unsafe { vld1q_f32(s.as_ptr()) }
    }
}

/// Returns `s[offset..offset + N]` as an array reference (release-active
/// bounds check).
///
/// Indexing the chunk list instead of unwrapping `<&[T; N]>::try_from` keeps
/// the `Option`/`Result` niche out of the generated code: LLVM cannot prove a
/// strided row pointer non-null, so unwrapping costs a null test per row.
#[inline(always)]
pub(crate) fn array_ref<T, const N: usize>(s: &[T], offset: usize) -> &[T; N] {
    &s[offset..offset + N].as_chunks::<N>().0[0]
}

/// Mutable counterpart of [`array_ref`].
#[inline(always)]
pub(crate) fn array_mut<T, const N: usize>(s: &mut [T], offset: usize) -> &mut [T; N] {
    &mut s[offset..offset + N].as_chunks_mut::<N>().0[0]
}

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

/// Asserts once that `plane` is exactly `w x h`, so that the per-row checks of
/// kernels with compile-time block dimensions fold away.
#[inline(always)]
pub(crate) fn expect_dims<T>(plane: &Plane2D<'_, T>, w: usize, h: usize) {
    assert!(plane.width() == w && plane.height() == h);
}

/// Mutable counterpart of [`expect_dims`].
#[inline(always)]
pub(crate) fn expect_dims_mut<T>(plane: &Plane2DMut<'_, T>, w: usize, h: usize) {
    assert!(plane.width() == w && plane.height() == h);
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
pub(crate) fn st_u8x8(dst: &mut [u8; 8], v: uint8x8_t) {
    *dst = vget_lane_u64::<0>(vreinterpret_u64_u8(v)).to_ne_bytes();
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

/// Loads the 8 bytes at `off` and the 8 bytes at `off + 1`.
#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8x8_pair_at(s: &[u8], off: usize) -> uint8x8x2_t {
    let w: &[u8; 9] = array_ref(s, off);
    uint8x8x2_t(load_u8x8(array_ref(w, 0)), load_u8x8(array_ref(w, 1)))
}

/// Loads the 16 bytes at `off` and the 16 bytes at `off + 1`.
#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn ld_u8x16_pair_at(s: &[u8], off: usize) -> (uint8x16_t, uint8x16_t) {
    let w: &[u8; 17] = array_ref(s, off);
    (ld_u8x16(array_ref(w, 0)), ld_u8x16(array_ref(w, 1)))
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
