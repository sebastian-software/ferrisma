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

// Ported from upstream/aom/aom_dsp/intrapred.c.

use core::mem::MaybeUninit;

use crate::types::SMOOTH_WEIGHT_LOG2_SCALE;

pub const DC_MULTIPLIER_1X2: i32 = 0x5556;
pub const DC_MULTIPLIER_1X4: i32 = 0x3334;
pub const DC_SHIFT2: i32 = 16;

pub const HIGHBD_DC_MULTIPLIER_1X2: i32 = 0xaaab;
pub const HIGHBD_DC_MULTIPLIER_1X4: i32 = 0x6667;
pub const HIGHBD_DC_SHIFT2: i32 = 17;

static SMOOTH_WEIGHTS: crate::platform::Aligned8<[u8; 124]> = crate::platform::Aligned8([
    255, 149, 85, 64, 255, 197, 146, 105, 73, 50, 37, 32, 255, 225, 196, 170, 145, 123, 102, 84,
    68, 54, 43, 33, 26, 20, 17, 16, 255, 240, 225, 210, 196, 182, 169, 157, 145, 133, 122, 111,
    101, 92, 83, 74, 66, 59, 52, 45, 39, 34, 29, 25, 21, 17, 14, 12, 10, 9, 8, 8, 255, 248, 240,
    233, 225, 218, 210, 203, 196, 189, 182, 176, 169, 163, 156, 150, 144, 138, 133, 127, 121, 116,
    111, 106, 101, 96, 91, 86, 82, 77, 73, 69, 65, 61, 57, 54, 50, 47, 44, 41, 38, 35, 32, 29, 27,
    25, 22, 20, 18, 16, 15, 13, 12, 10, 9, 8, 7, 6, 6, 5, 5, 4, 4, 4,
]);

trait IntraPixel: Copy {
    const IS_HIGHBD: bool;
    fn to_i32(self) -> i32;
    fn to_u16(self) -> u16;
    fn to_u32(self) -> u32;
    fn from_i32(v: i32) -> Self;
    fn from_u16(v: u16) -> Self;
    fn from_u32(v: u32) -> Self;
}

impl IntraPixel for u8 {
    const IS_HIGHBD: bool = false;
    #[inline]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }
    #[inline]
    fn to_u16(self) -> u16 {
        u16::from(self)
    }
    #[inline]
    fn to_u32(self) -> u32 {
        u32::from(self)
    }
    #[inline]
    fn from_i32(v: i32) -> Self {
        v as u8
    }
    #[inline]
    fn from_u16(v: u16) -> Self {
        v as u8
    }
    #[inline]
    fn from_u32(v: u32) -> Self {
        v as u8
    }
}

impl IntraPixel for u16 {
    const IS_HIGHBD: bool = true;
    #[inline]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }
    #[inline]
    fn to_u16(self) -> u16 {
        self
    }
    #[inline]
    fn to_u32(self) -> u32 {
        u32::from(self)
    }
    #[inline]
    fn from_i32(v: i32) -> Self {
        v as u16
    }
    #[inline]
    fn from_u16(v: u16) -> Self {
        v
    }
    #[inline]
    fn from_u32(v: u32) -> Self {
        v as u16
    }
}

#[inline]
fn smooth_weights_slice<const N: usize>() -> &'static [u8] {
    &SMOOTH_WEIGHTS.0[N - 4..2 * N - 4]
}

#[inline]
fn v_predictor_row<T: Copy>(dst: &mut [MaybeUninit<T>], above: &[T]) {
    dst.write_copy_of_slice(above);
}

#[inline]
fn fill_row<T: Copy>(dst: &mut [MaybeUninit<T>], val: T) {
    dst.fill(MaybeUninit::new(val));
}

#[inline]
fn paeth_predictor_single(left: u16, top: u16, top_left: u16) -> u16 {
    let base = i32::from(top) + i32::from(left) - i32::from(top_left);
    let p_left = (base - i32::from(left)).abs();
    let p_top = (base - i32::from(top)).abs();
    let p_top_left = (base - i32::from(top_left)).abs();
    if p_left <= p_top && p_left <= p_top_left {
        left
    } else if p_top <= p_top_left {
        top
    } else {
        top_left
    }
}

#[inline]
fn paeth_predictor_row<T: IntraPixel>(
    dst: &mut [MaybeUninit<T>],
    above: &[T],
    left: T,
    top_left: T,
) {
    let left_u16 = left.to_u16();
    let tl_u16 = top_left.to_u16();
    for (d, &a) in dst.iter_mut().zip(above) {
        d.write(T::from_u16(paeth_predictor_single(
            left_u16,
            a.to_u16(),
            tl_u16,
        )));
    }
}

#[inline]
fn smooth_predictor_row<T: IntraPixel, const W: usize>(
    dst: &mut [MaybeUninit<T>],
    above: &[T],
    left: T,
    below_pred: T,
    right_pred: T,
    weight_h: u8,
) {
    let log2_scale = (1 + SMOOTH_WEIGHT_LOG2_SCALE) as u32;
    let scale = 1u32 << SMOOTH_WEIGHT_LOG2_SCALE;
    let sm_weights_w = smooth_weights_slice::<W>();
    debug_assert!(u32::from(weight_h) < scale);
    let wh0 = u32::from(weight_h);
    let wh1 = scale - wh0;
    let below = below_pred.to_u32();
    let left_val = left.to_u32();
    let right = right_pred.to_u32();
    let round = 1u32 << (log2_scale - 1);
    for ((d, &a), &ww0) in dst.iter_mut().zip(above).zip(sm_weights_w) {
        let ww0 = u32::from(ww0);
        let ww1 = scale - ww0;
        let pred = wh0 * a.to_u32() + wh1 * below + ww0 * left_val + ww1 * right;
        d.write(T::from_u32((pred + round) >> log2_scale));
    }
}

#[inline]
fn smooth_v_predictor_row<T: IntraPixel>(
    dst: &mut [MaybeUninit<T>],
    above: &[T],
    below_pred: T,
    weight_h: u8,
) {
    let log2_scale = SMOOTH_WEIGHT_LOG2_SCALE as u32;
    let scale = 1u32 << SMOOTH_WEIGHT_LOG2_SCALE;
    debug_assert!(u32::from(weight_h) < scale);
    let w0 = u32::from(weight_h);
    let w1 = scale - w0;
    let below_term = w1 * below_pred.to_u32();
    let round = 1u32 << (log2_scale - 1);
    for (d, &a) in dst.iter_mut().zip(above) {
        let pred = w0 * a.to_u32() + below_term;
        d.write(T::from_u32((pred + round) >> log2_scale));
    }
}

#[inline]
fn smooth_h_predictor_row<T: IntraPixel, const W: usize>(
    dst: &mut [MaybeUninit<T>],
    left: T,
    right_pred: T,
) {
    let log2_scale = SMOOTH_WEIGHT_LOG2_SCALE as u32;
    let scale = 1u32 << SMOOTH_WEIGHT_LOG2_SCALE;
    let sm_weights = smooth_weights_slice::<W>();
    let left_val = left.to_u32();
    let right = right_pred.to_u32();
    let round = 1u32 << (log2_scale - 1);
    for (d, &w0) in dst.iter_mut().zip(sm_weights) {
        let w0 = u32::from(w0);
        let w1 = scale - w0;
        let pred = w0 * left_val + w1 * right;
        d.write(T::from_u32((pred + round) >> log2_scale));
    }
}

#[inline]
fn dc_128_highbd(bd: i32) -> u16 {
    (128i32 << (bd - 8)) as u16
}

#[inline]
fn dc_single_edge<T: IntraPixel, const N: usize>(edge: &[T]) -> T {
    let mut sum: i32 = 0;
    for &v in edge {
        sum += v.to_i32();
    }
    let n = N as i32;
    T::from_i32((sum + (n >> 1)) / n)
}

#[inline]
fn dc_both_edges<T: IntraPixel, const W: usize, const H: usize>(
    above: &[T],
    left: &[T],
    bd: i32,
) -> T {
    let mut sum: i32 = 0;
    for &v in above {
        sum += v.to_i32();
    }
    for &v in left {
        sum += v.to_i32();
    }
    let count = (W + H) as i32;
    let expected_dc = if W == H {
        (sum + (count >> 1)) / count
    } else {
        let min_dim = if W < H { W } else { H };
        let max_dim = if W > H { W } else { H };
        let shift1 = min_dim.trailing_zeros() as i32;
        let (multiplier, shift2) = if T::IS_HIGHBD {
            (
                if max_dim == min_dim * 2 {
                    HIGHBD_DC_MULTIPLIER_1X2
                } else {
                    HIGHBD_DC_MULTIPLIER_1X4
                },
                HIGHBD_DC_SHIFT2,
            )
        } else {
            (
                if max_dim == min_dim * 2 {
                    DC_MULTIPLIER_1X2
                } else {
                    DC_MULTIPLIER_1X4
                },
                DC_SHIFT2,
            )
        };
        let interm = (sum + (count >> 1)) >> shift1;
        let dc = interm.wrapping_mul(multiplier) >> shift2;
        debug_assert!(dc < (1 << bd));
        dc
    };
    T::from_i32(expected_dc)
}

// SAFETY: caller guarantees `dst` is properly aligned for `T` and points to `H`
// writable (possibly uninitialized) rows of `W` elements separated by `stride`
// elements.
#[inline]
unsafe fn fill_raw<T: Copy, const W: usize, const H: usize>(dst: *mut T, stride: isize, val: T) {
    for r in 0..H {
        let row = core::slice::from_raw_parts_mut(dst.offset(r as isize * stride).cast(), W);
        fill_row(row, val);
    }
}

// SAFETY: caller guarantees `dst` and `above` are properly aligned for `T`,
// `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at
// `stride`, `above` points to `W` initialized readable elements, and `dst` does
// not alias `above`.
#[inline]
unsafe fn v_raw<T: Copy, const W: usize, const H: usize>(
    dst: *mut T,
    stride: isize,
    above: *const T,
) {
    let above = core::slice::from_raw_parts(above, W);
    for r in 0..H {
        let row = core::slice::from_raw_parts_mut(dst.offset(r as isize * stride).cast(), W);
        v_predictor_row(row, above);
    }
}

// SAFETY: caller guarantees `dst` and `left` are properly aligned for `T`,
// `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at
// `stride`, `left` points to `H` initialized readable elements, and `dst` does
// not alias `left`.
#[inline]
unsafe fn h_raw<T: Copy, const W: usize, const H: usize>(
    dst: *mut T,
    stride: isize,
    left: *const T,
) {
    let left = core::slice::from_raw_parts(left, H);
    for (r, &l) in left.iter().enumerate() {
        let row = core::slice::from_raw_parts_mut(dst.offset(r as isize * stride).cast(), W);
        fill_row(row, l);
    }
}

// SAFETY: caller guarantees `dst`, `above`, and `left` are properly aligned for
// `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W`
// elements at `stride`, `above` points to `W` initialized readable elements
// with `above.offset(-1)` also initialized and readable, `left` points to `H`
// initialized readable elements, and `dst` does not alias `above` or `left`.
#[inline]
unsafe fn paeth_raw<T: IntraPixel, const W: usize, const H: usize>(
    dst: *mut T,
    stride: isize,
    above: *const T,
    left: *const T,
) {
    let above_ext = core::slice::from_raw_parts(above.offset(-1), W + 1);
    let top_left = above_ext[0];
    let above = &above_ext[1..];
    let left = core::slice::from_raw_parts(left, H);
    for (r, &l) in left.iter().enumerate() {
        let row = core::slice::from_raw_parts_mut(dst.offset(r as isize * stride).cast(), W);
        paeth_predictor_row(row, above, l, top_left);
    }
}

// SAFETY: caller guarantees `dst`, `above`, and `left` are properly aligned for
// `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W`
// elements at `stride`, `above` points to `W` initialized readable elements,
// `left` points to `H` initialized readable elements, and `dst` does not alias
// `above` or `left`.
#[inline]
unsafe fn smooth_raw<T: IntraPixel, const W: usize, const H: usize>(
    dst: *mut T,
    stride: isize,
    above: *const T,
    left: *const T,
) {
    let above = core::slice::from_raw_parts(above, W);
    let left = core::slice::from_raw_parts(left, H);
    let below_pred = left[H - 1];
    let right_pred = above[W - 1];
    let sm_weights_h = smooth_weights_slice::<H>();
    for (r, (&l, &wh)) in left.iter().zip(sm_weights_h).enumerate() {
        let row = core::slice::from_raw_parts_mut(dst.offset(r as isize * stride).cast(), W);
        smooth_predictor_row::<T, W>(row, above, l, below_pred, right_pred, wh);
    }
}

// SAFETY: caller guarantees `dst`, `above`, and `left` are properly aligned for
// `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W`
// elements at `stride`, `above` points to `W` initialized readable elements,
// `left.add(H - 1)` is initialized and readable, and `dst` does not alias
// `above` or `left`.
#[inline]
unsafe fn smooth_v_raw<T: IntraPixel, const W: usize, const H: usize>(
    dst: *mut T,
    stride: isize,
    above: *const T,
    left: *const T,
) {
    let above = core::slice::from_raw_parts(above, W);
    let below_pred = *left.add(H - 1);
    let sm_weights = smooth_weights_slice::<H>();
    for (r, &wh) in sm_weights.iter().enumerate() {
        let row = core::slice::from_raw_parts_mut(dst.offset(r as isize * stride).cast(), W);
        smooth_v_predictor_row(row, above, below_pred, wh);
    }
}

// SAFETY: caller guarantees `dst`, `above`, and `left` are properly aligned for
// `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W`
// elements at `stride`, `above.add(W - 1)` is initialized and readable, `left`
// points to `H` initialized readable elements, and `dst` does not alias `above`
// or `left`.
#[inline]
unsafe fn smooth_h_raw<T: IntraPixel, const W: usize, const H: usize>(
    dst: *mut T,
    stride: isize,
    above: *const T,
    left: *const T,
) {
    let right_pred = *above.add(W - 1);
    let left = core::slice::from_raw_parts(left, H);
    for (r, &l) in left.iter().enumerate() {
        let row = core::slice::from_raw_parts_mut(dst.offset(r as isize * stride).cast(), W);
        smooth_h_predictor_row::<T, W>(row, l, right_pred);
    }
}

// SAFETY: caller guarantees `dst` and `left` are properly aligned for `T`,
// `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at
// `stride`, `left` points to `H` initialized readable elements, and `dst` does
// not alias `left`.
#[inline]
unsafe fn dc_left_raw<T: IntraPixel, const W: usize, const H: usize>(
    dst: *mut T,
    stride: isize,
    left: *const T,
) {
    let val = dc_single_edge::<T, H>(core::slice::from_raw_parts(left, H));
    fill_raw::<T, W, H>(dst, stride, val);
}

// SAFETY: caller guarantees `dst` and `above` are properly aligned for `T`,
// `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at
// `stride`, `above` points to `W` initialized readable elements, and `dst` does
// not alias `above`.
#[inline]
unsafe fn dc_top_raw<T: IntraPixel, const W: usize, const H: usize>(
    dst: *mut T,
    stride: isize,
    above: *const T,
) {
    let val = dc_single_edge::<T, W>(core::slice::from_raw_parts(above, W));
    fill_raw::<T, W, H>(dst, stride, val);
}

// SAFETY: caller guarantees `dst`, `above`, and `left` are properly aligned for
// `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W`
// elements at `stride`, `above` points to `W` initialized readable elements,
// `left` points to `H` initialized readable elements, and `dst` does not alias
// `above` or `left`.
#[inline]
unsafe fn dc_raw<T: IntraPixel, const W: usize, const H: usize>(
    dst: *mut T,
    stride: isize,
    above: *const T,
    left: *const T,
    bd: i32,
) {
    let val = dc_both_edges::<T, W, H>(
        core::slice::from_raw_parts(above, W),
        core::slice::from_raw_parts(left, H),
        bd,
    );
    fill_raw::<T, W, H>(dst, stride, val);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 4, 4>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 4, 8>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 4, 16>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 8, 4>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 8, 8>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 8, 16>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 8, 32>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 16, 4>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 16, 8>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 16, 16>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 16, 32>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 16, 64>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 32, 8>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 32, 16>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 32, 32>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 32, 64>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 64, 16>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 64, 32>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    v_raw::<u8, 64, 64>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 4, 4>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 4, 8>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 4, 16>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 8, 4>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 8, 8>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 8, 16>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 8, 32>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 16, 4>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 16, 8>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 16, 16>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 16, 32>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 16, 64>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 32, 8>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 32, 16>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 32, 32>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 32, 64>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 64, 16>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 64, 32>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    v_raw::<u16, 64, 64>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 4, 4>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 4, 8>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 4, 16>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 8, 4>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 8, 8>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 8, 16>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 8, 32>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 16, 4>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 16, 8>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 16, 16>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 16, 32>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 16, 64>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 32, 8>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 32, 16>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 32, 32>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 32, 64>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 64, 16>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 64, 32>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    h_raw::<u8, 64, 64>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 4, 4>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 4, 8>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 4, 16>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 8, 4>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 8, 8>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 8, 16>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 8, 32>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 16, 4>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 16, 8>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 16, 16>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 16, 32>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 16, 64>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 32, 8>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 32, 16>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 32, 32>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 32, 64>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 64, 16>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 64, 32>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    h_raw::<u16, 64, 64>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 4, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 4, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 4, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 8, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 8, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 8, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 8, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 16, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 16, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 16, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 16, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 16, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 32, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 32, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 32, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 32, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 64, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 64, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_raw::<u8, 64, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 4, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 4, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 4, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 8, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 8, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 8, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 8, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 16, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 16, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 16, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 16, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 16, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 32, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 32, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 32, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 32, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 64, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 64, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_raw::<u16, 64, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above` has 4 initialized readable `u8`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 4, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above` has 4 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 4, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above` has 4 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 4, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 8, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 8, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 8, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 8, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 16, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 16, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 16, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 16, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 16, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 32, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 32, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 32, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 32, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above` has 64 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 64, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above` has 64 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 64, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above` has 64 initialized readable `u8`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_raw::<u8, 64, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above` has 4 initialized readable `u16`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 4, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above` has 4 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 4, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above` has 4 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 4, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 8, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 8, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 8, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 8, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 16, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 16, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 16, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 16, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 16, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 32, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 32, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 32, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 32, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above` has 64 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 64, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above` has 64 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 64, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above` has 64 initialized readable `u16`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_v_raw::<u16, 64, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above.add(3)` is initialized and readable, `left` has 4 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 4, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above.add(3)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 4, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above.add(3)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 4, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 4 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 8, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 8, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 8, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 8, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 4 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 16, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 16, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 16, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 16, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 64 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 16, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 32, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 32, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 32, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 64 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 32, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above.add(63)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 64, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above.add(63)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 64, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above.add(63)` is initialized and readable, `left` has 64 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_raw::<u8, 64, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above.add(3)` is initialized and readable, `left` has 4 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 4, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above.add(3)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 4, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above.add(3)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 4, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 4 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 8, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 8, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 8, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 8, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 4 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 16, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 16, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 16, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 16, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 64 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 16, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 32, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 32, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 32, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 64 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 32, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above.add(63)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 64, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above.add(63)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 64, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above.add(63)` is initialized and readable, `left` has 64 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    smooth_h_raw::<u16, 64, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above.offset(-1)..above.add(4)` and `left[..4]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 4, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above.offset(-1)..above.add(4)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 4, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above.offset(-1)..above.add(4)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 4, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..4]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 8, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 8, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 8, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 8, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..4]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 16, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 16, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 16, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 16, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..64]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 16, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 32, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 32, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 32, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..64]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 32, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above.offset(-1)..above.add(64)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 64, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above.offset(-1)..above.add(64)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 64, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above.offset(-1)..above.add(64)` and `left[..64]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_raw::<u8, 64, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above.offset(-1)..above.add(4)` and `left[..4]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 4, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above.offset(-1)..above.add(4)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 4, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above.offset(-1)..above.add(4)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 4, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..4]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 8, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 8, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 8, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 8, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..4]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 16, 4>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 16, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 16, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 16, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..64]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 16, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 32, 8>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 32, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 32, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..64]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 32, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above.offset(-1)..above.add(64)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 64, 16>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above.offset(-1)..above.add(64)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 64, 32>(dst, stride, above, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above.offset(-1)..above.add(64)` and `left[..64]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    paeth_raw::<u16, 64, 64>(dst, stride, above, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 4, 4>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 4, 8>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 4, 16>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 8, 4>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 8, 8>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 8, 16>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 8, 32>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 16, 4>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 16, 8>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 16, 16>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 16, 32>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 16, 64>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 32, 8>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 32, 16>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 32, 32>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 32, 64>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 64, 16>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 64, 32>(dst, stride, 128);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    fill_raw::<u8, 64, 64>(dst, stride, 128);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 4, 4>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 4, 8>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 4, 16>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 8, 4>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 8, 8>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 8, 16>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 8, 32>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 16, 4>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 16, 8>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 16, 16>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 16, 32>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 16, 64>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 32, 8>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 32, 16>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 32, 32>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 32, 64>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 64, 16>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 64, 32>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    fill_raw::<u16, 64, 64>(dst, stride, dc_128_highbd(bd));
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 4, 4>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 4, 8>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 4, 16>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 8, 4>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 8, 8>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 8, 16>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 8, 32>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 16, 4>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 16, 8>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 16, 16>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 16, 32>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 16, 64>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 32, 8>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 32, 16>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 32, 32>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 32, 64>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 64, 16>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 64, 32>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    dc_left_raw::<u8, 64, 64>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 4, 4>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 4, 8>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 4, 16>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 8, 4>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 8, 8>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 8, 16>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 8, 32>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 16, 4>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 16, 8>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 16, 16>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 16, 32>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 16, 64>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 32, 8>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 32, 16>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 32, 32>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 32, 64>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 64, 16>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 64, 32>(dst, stride, left);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    dc_left_raw::<u16, 64, 64>(dst, stride, left);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 4, 4>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 4, 8>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 4, 16>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 8, 4>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 8, 8>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 8, 16>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 8, 32>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 16, 4>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 16, 8>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 16, 16>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 16, 32>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 16, 64>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 32, 8>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 32, 16>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 32, 32>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 32, 64>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 64, 16>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 64, 32>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    dc_top_raw::<u8, 64, 64>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 4, 4>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 4, 8>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 4, 16>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 8, 4>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 8, 8>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 8, 16>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 8, 32>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 16, 4>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 16, 8>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 16, 16>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 16, 32>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 16, 64>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 32, 8>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 32, 16>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 32, 32>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 32, 64>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 64, 16>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 64, 32>(dst, stride, above);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    dc_top_raw::<u16, 64, 64>(dst, stride, above);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 4, 4>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 4, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 4, 16>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 8, 4>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 8, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 8, 16>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 8, 32>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 16, 4>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 16, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 16, 16>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 16, 32>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 16, 64>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 32, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 32, 16>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 32, 32>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 32, 64>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 64, 16>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 64, 32>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_raw::<u8, 64, 64>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 4, 4>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 4, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 4, 16>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 8, 4>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 8, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 8, 16>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 8, 32>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 16, 4>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 16, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 16, 16>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 16, 32>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 16, 64>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 32, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 32, 16>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 32, 32>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 32, 64>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 64, 16>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 64, 32>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    dc_raw::<u16, 64, 64>(dst, stride, above, left, bd);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predictors_initialize_uninit_dst_and_handle_edges() {
        let mut above_buf = [0u8; 17];
        above_buf[0] = 200; // top-left
        for (i, slot) in above_buf[1..].iter_mut().enumerate() {
            *slot = (i as u8) * 15 + 10;
        }
        let left_buf = [30u8, 60, 90, 120, 150, 180, 210, 240];
        let mut dst = [MaybeUninit::<u8>::uninit(); 8 * 8];
        let above = unsafe { above_buf.as_ptr().add(1) };

        unsafe {
            v_raw::<u8, 4, 8>(dst.as_mut_ptr().cast(), 8, above);
            for r in 0..8 {
                for c in 0..4 {
                    assert_eq!(dst[r * 8 + c].assume_init(), above_buf[1 + c]);
                }
            }

            h_raw::<u8, 4, 8>(dst.as_mut_ptr().cast(), 8, left_buf.as_ptr());
            for r in 0..8 {
                for c in 0..4 {
                    assert_eq!(dst[r * 8 + c].assume_init(), left_buf[r]);
                }
            }

            fill_raw::<u8, 4, 8>(dst.as_mut_ptr().cast(), 8, 128);
            for r in 0..8 {
                for c in 0..4 {
                    assert_eq!(dst[r * 8 + c].assume_init(), 128);
                }
            }

            paeth_raw::<u8, 4, 4>(dst.as_mut_ptr().cast(), 8, above, left_buf.as_ptr());
            for r in 0..4 {
                for c in 0..4 {
                    let expected = paeth_predictor_single(
                        u16::from(left_buf[r]),
                        u16::from(above_buf[1 + c]),
                        u16::from(above_buf[0]),
                    ) as u8;
                    assert_eq!(dst[r * 8 + c].assume_init(), expected);
                }
            }

            smooth_raw::<u8, 4, 8>(dst.as_mut_ptr().cast(), 8, above, left_buf.as_ptr());
            let w_w = &SMOOTH_WEIGHTS.0[0..4];
            let w_h = &SMOOTH_WEIGHTS.0[4..12];
            for r in 0..8 {
                for c in 0..4 {
                    let pred = u32::from(w_h[r]) * u32::from(above_buf[1 + c])
                        + (256 - u32::from(w_h[r])) * u32::from(left_buf[7])
                        + u32::from(w_w[c]) * u32::from(left_buf[r])
                        + (256 - u32::from(w_w[c])) * u32::from(above_buf[4]);
                    assert_eq!(dst[r * 8 + c].assume_init(), ((pred + 256) >> 9) as u8);
                }
            }

            smooth_v_raw::<u8, 4, 8>(dst.as_mut_ptr().cast(), 8, above, left_buf.as_ptr());
            for r in 0..8 {
                for c in 0..4 {
                    let pred = u32::from(w_h[r]) * u32::from(above_buf[1 + c])
                        + (256 - u32::from(w_h[r])) * u32::from(left_buf[7]);
                    assert_eq!(dst[r * 8 + c].assume_init(), ((pred + 128) >> 8) as u8);
                }
            }

            smooth_h_raw::<u8, 4, 8>(dst.as_mut_ptr().cast(), 8, above, left_buf.as_ptr());
            for r in 0..8 {
                for c in 0..4 {
                    let pred = u32::from(w_w[c]) * u32::from(left_buf[r])
                        + (256 - u32::from(w_w[c])) * u32::from(above_buf[4]);
                    assert_eq!(dst[r * 8 + c].assume_init(), ((pred + 128) >> 8) as u8);
                }
            }

            // above[0..4] = [10, 25, 40, 55] (sum 130), left[0..8] = [30..240] (sum 1080)
            // total = 1210 -> (1210 + 6) / 12 = 101
            dc_raw::<u8, 4, 8>(dst.as_mut_ptr().cast(), 8, above, left_buf.as_ptr(), 8);
            for r in 0..8 {
                for c in 0..4 {
                    assert_eq!(dst[r * 8 + c].assume_init(), 101);
                }
            }

            // left sum 1080 -> (1080 + 4) / 8 = 135
            dc_left_raw::<u8, 4, 8>(dst.as_mut_ptr().cast(), 8, left_buf.as_ptr());
            for r in 0..8 {
                for c in 0..4 {
                    assert_eq!(dst[r * 8 + c].assume_init(), 135);
                }
            }

            // above sum 130 -> (130 + 2) / 4 = 33
            dc_top_raw::<u8, 4, 8>(dst.as_mut_ptr().cast(), 8, above);
            for r in 0..8 {
                for c in 0..4 {
                    assert_eq!(dst[r * 8 + c].assume_init(), 33);
                }
            }
        }
    }

    #[test]
    fn highbd_12bit_max_values_no_overflow() {
        let above_buf = [4095u16; 65];
        let left_buf = [4095u16; 64];
        let mut dst = vec![MaybeUninit::<u16>::uninit(); 64 * 64];
        let above = unsafe { above_buf.as_ptr().add(1) };

        unsafe {
            dc_raw::<u16, 32, 64>(dst.as_mut_ptr().cast(), 64, above, left_buf.as_ptr(), 12);
            for r in 0..64 {
                for c in 0..32 {
                    assert_eq!(dst[r * 64 + c].assume_init(), 4095);
                }
            }

            fill_raw::<u16, 16, 64>(dst.as_mut_ptr().cast(), 64, dc_128_highbd(12));
            for r in 0..64 {
                for c in 0..16 {
                    assert_eq!(dst[r * 64 + c].assume_init(), 2048);
                }
            }

            smooth_raw::<u16, 64, 64>(dst.as_mut_ptr().cast(), 64, above, left_buf.as_ptr());
            for r in 0..64 {
                for c in 0..64 {
                    assert_eq!(dst[r * 64 + c].assume_init(), 4095);
                }
            }

            paeth_raw::<u16, 64, 64>(dst.as_mut_ptr().cast(), 64, above, left_buf.as_ptr());
            for r in 0..64 {
                for c in 0..64 {
                    assert_eq!(dst[r * 64 + c].assume_init(), 4095);
                }
            }
        }
    }
}
