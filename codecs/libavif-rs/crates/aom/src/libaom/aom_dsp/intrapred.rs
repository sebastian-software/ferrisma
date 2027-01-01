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

pub const DC_MULTIPLIER_1X2: i32 = 0x5556;
pub const DC_MULTIPLIER_1X4: i32 = 0x3334;
pub const DC_SHIFT2: i32 = 16;

pub const HIGHBD_DC_MULTIPLIER_1X2: i32 = 0xaaab;
pub const HIGHBD_DC_MULTIPLIER_1X4: i32 = 0x6667;
pub const HIGHBD_DC_SHIFT2: i32 = 17;

mod env {
    use core::marker::PhantomData;
    use core::mem::MaybeUninit;

    pub(super) struct DstBlock<'a, T, const W: usize, const H: usize>(
        *mut T,
        isize,
        PhantomData<&'a mut [MaybeUninit<T>]>,
    );

    #[inline(always)]
    fn validate_dst<T, const W: usize, const H: usize>(dst: *mut T, stride: isize) {
        assert!(W > 0 && H > 0 && !dst.is_null() && dst.is_aligned());
        let _ = ((H - 1) as isize)
            .checked_mul(stride)
            .and_then(|o| o.checked_add(W as isize))
            .expect("stride overflow");
    }

    impl<'a, T, const W: usize, const H: usize> DstBlock<'a, T, W, H> {
        // SAFETY: caller guarantees `dst` is non-null, aligned for `T`, and
        // points to `H` writable (possibly uninitialized) rows of `W` elements
        // separated by `stride` elements for `'a`, without aliasing any input.
        #[inline(always)]
        pub(super) unsafe fn new(dst: *mut T, stride: isize) -> Self {
            validate_dst::<T, W, H>(dst, stride);
            Self(dst, stride, PhantomData)
        }

        #[inline(always)]
        pub(super) fn row_mut(&mut self, r: usize) -> &mut [MaybeUninit<T>] {
            assert!(r < H);
            let off = r as isize * self.1;
            // SAFETY: `r < H` is checked above; `DstBlock::new` validated non-null,
            // aligned `dst` covering `H` rows of `W` writable elements at `stride`.
            unsafe { core::slice::from_raw_parts_mut(self.0.offset(off).cast(), W) }
        }
    }
}

#[forbid(unsafe_code)]
mod core_impl {
    use core::mem::MaybeUninit;

    use crate::types::SMOOTH_WEIGHT_LOG2_SCALE;

    use super::env::DstBlock;
    use super::{
        DC_MULTIPLIER_1X2, DC_MULTIPLIER_1X4, DC_SHIFT2, HIGHBD_DC_MULTIPLIER_1X2,
        HIGHBD_DC_MULTIPLIER_1X4, HIGHBD_DC_SHIFT2,
    };

    pub(super) static SMOOTH_WEIGHTS: crate::platform::Aligned8<[u8; 124]> =
        crate::platform::Aligned8([
            255, 149, 85, 64, 255, 197, 146, 105, 73, 50, 37, 32, 255, 225, 196, 170, 145, 123,
            102, 84, 68, 54, 43, 33, 26, 20, 17, 16, 255, 240, 225, 210, 196, 182, 169, 157, 145,
            133, 122, 111, 101, 92, 83, 74, 66, 59, 52, 45, 39, 34, 29, 25, 21, 17, 14, 12, 10, 9,
            8, 8, 255, 248, 240, 233, 225, 218, 210, 203, 196, 189, 182, 176, 169, 163, 156, 150,
            144, 138, 133, 127, 121, 116, 111, 106, 101, 96, 91, 86, 82, 77, 73, 69, 65, 61, 57,
            54, 50, 47, 44, 41, 38, 35, 32, 29, 27, 25, 22, 20, 18, 16, 15, 13, 12, 10, 9, 8, 7, 6,
            6, 5, 5, 4, 4, 4,
        ]);

    pub(super) trait IntraPixel: Copy {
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
    pub(super) fn paeth_predictor_single(left: u16, top: u16, top_left: u16) -> u16 {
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
    pub(super) fn fill_block<T: Copy, const W: usize, const H: usize>(
        mut dst: DstBlock<'_, T, W, H>,
        val: T,
    ) {
        for r in 0..H {
            dst.row_mut(r).fill(MaybeUninit::new(val));
        }
    }

    #[inline]
    pub(super) fn v_block<T: Copy, const W: usize, const H: usize>(
        mut dst: DstBlock<'_, T, W, H>,
        above: &[T],
    ) {
        for r in 0..H {
            dst.row_mut(r).write_copy_of_slice(above);
        }
    }

    #[inline]
    pub(super) fn h_block<T: Copy, const W: usize, const H: usize>(
        mut dst: DstBlock<'_, T, W, H>,
        left: &[T],
    ) {
        for (r, &l) in left.iter().enumerate() {
            dst.row_mut(r).fill(MaybeUninit::new(l));
        }
    }

    #[inline]
    pub(super) fn paeth_block<T: IntraPixel, const W: usize, const H: usize>(
        mut dst: DstBlock<'_, T, W, H>,
        above_ext: &[T],
        left: &[T],
    ) {
        let tl_u16 = above_ext[0].to_u16();
        let above = &above_ext[1..];
        for (r, &l) in left.iter().enumerate() {
            let left_u16 = l.to_u16();
            for (d, &a) in dst.row_mut(r).iter_mut().zip(above) {
                d.write(T::from_u16(paeth_predictor_single(
                    left_u16,
                    a.to_u16(),
                    tl_u16,
                )));
            }
        }
    }

    #[inline]
    pub(super) fn smooth_block<T: IntraPixel, const W: usize, const H: usize>(
        mut dst: DstBlock<'_, T, W, H>,
        above: &[T],
        left: &[T],
    ) {
        let below = left[H - 1].to_u32();
        let right = above[W - 1].to_u32();
        let log2_scale = (1 + SMOOTH_WEIGHT_LOG2_SCALE) as u32;
        let scale = 1u32 << SMOOTH_WEIGHT_LOG2_SCALE;
        let round = 1u32 << (log2_scale - 1);
        let sm_w = smooth_weights_slice::<W>();
        let sm_h = smooth_weights_slice::<H>();
        for (r, (&l, &wh)) in left.iter().zip(sm_h).enumerate() {
            debug_assert!(u32::from(wh) < scale);
            let wh0 = u32::from(wh);
            let wh1 = scale - wh0;
            let left_val = l.to_u32();
            for ((d, &a), &ww0) in dst.row_mut(r).iter_mut().zip(above).zip(sm_w) {
                let ww0 = u32::from(ww0);
                let ww1 = scale - ww0;
                let pred = wh0 * a.to_u32() + wh1 * below + ww0 * left_val + ww1 * right;
                d.write(T::from_u32((pred + round) >> log2_scale));
            }
        }
    }

    #[inline]
    pub(super) fn smooth_v_block<T: IntraPixel, const W: usize, const H: usize>(
        mut dst: DstBlock<'_, T, W, H>,
        above: &[T],
        below_pred: T,
    ) {
        let log2_scale = SMOOTH_WEIGHT_LOG2_SCALE as u32;
        let scale = 1u32 << SMOOTH_WEIGHT_LOG2_SCALE;
        let round = 1u32 << (log2_scale - 1);
        let below = below_pred.to_u32();
        for (r, &wh) in smooth_weights_slice::<H>().iter().enumerate() {
            debug_assert!(u32::from(wh) < scale);
            let w0 = u32::from(wh);
            let below_term = (scale - w0) * below;
            for (d, &a) in dst.row_mut(r).iter_mut().zip(above) {
                d.write(T::from_u32(
                    (w0 * a.to_u32() + below_term + round) >> log2_scale,
                ));
            }
        }
    }

    #[inline]
    pub(super) fn smooth_h_block<T: IntraPixel, const W: usize, const H: usize>(
        mut dst: DstBlock<'_, T, W, H>,
        right_pred: T,
        left: &[T],
    ) {
        let log2_scale = SMOOTH_WEIGHT_LOG2_SCALE as u32;
        let scale = 1u32 << SMOOTH_WEIGHT_LOG2_SCALE;
        let round = 1u32 << (log2_scale - 1);
        let right = right_pred.to_u32();
        let sm_w = smooth_weights_slice::<W>();
        for (r, &l) in left.iter().enumerate() {
            let left_val = l.to_u32();
            for (d, &w0) in dst.row_mut(r).iter_mut().zip(sm_w) {
                let w0 = u32::from(w0);
                let pred = w0 * left_val + (scale - w0) * right;
                d.write(T::from_u32((pred + round) >> log2_scale));
            }
        }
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
    pub(super) fn dc_left_block<T: IntraPixel, const W: usize, const H: usize>(
        dst: DstBlock<'_, T, W, H>,
        left: &[T],
    ) {
        fill_block(dst, dc_single_edge::<T, H>(left));
    }

    #[inline]
    pub(super) fn dc_top_block<T: IntraPixel, const W: usize, const H: usize>(
        dst: DstBlock<'_, T, W, H>,
        above: &[T],
    ) {
        fill_block(dst, dc_single_edge::<T, W>(above));
    }

    #[inline]
    pub(super) fn dc_128_block<T: IntraPixel, const W: usize, const H: usize>(
        dst: DstBlock<'_, T, W, H>,
        bd: i32,
    ) {
        let val = if T::IS_HIGHBD {
            T::from_u16((128i32 << (bd - 8)) as u16)
        } else {
            T::from_i32(128)
        };
        fill_block(dst, val);
    }

    #[inline]
    pub(super) fn dc_block<T: IntraPixel, const W: usize, const H: usize>(
        dst: DstBlock<'_, T, W, H>,
        above: &[T],
        left: &[T],
        bd: i32,
    ) {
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
        fill_block(dst, T::from_i32(expected_dc));
    }
}

// SAFETY: caller guarantees `dst` is non-null, aligned for `T`, and covers `H`
// writable (possibly uninitialized) rows of `W` elements at `stride` without
// aliasing `above` or `left`, and whichever of `above` (`W` elements, plus
// `above.offset(-1)` when `KIND == 2`) and `left` (`H` elements) is required by
// `KIND` is initialized and readable.
#[inline(always)]
unsafe fn pred_raw<T: core_impl::IntraPixel, const W: usize, const H: usize, const KIND: u8>(
    dst: *mut T,
    stride: isize,
    above: *const T,
    left: *const T,
    bd: i32,
) {
    use core::slice::from_raw_parts as rp;
    let d = env::DstBlock::<T, W, H>::new(dst, stride);
    match KIND {
        0 => core_impl::v_block(d, rp(above, W)),
        1 => core_impl::h_block(d, rp(left, H)),
        2 => core_impl::paeth_block(d, rp(above.offset(-1), W + 1), rp(left, H)),
        3 => core_impl::smooth_block(d, rp(above, W), rp(left, H)),
        4 => core_impl::smooth_v_block(d, rp(above, W), *left.add(H - 1)),
        5 => core_impl::smooth_h_block(d, *above.add(W - 1), rp(left, H)),
        6 => core_impl::dc_left_block(d, rp(left, H)),
        7 => core_impl::dc_top_block(d, rp(above, W)),
        8 => core_impl::dc_block(d, rp(above, W), rp(left, H), bd),
        9 => core_impl::dc_128_block(d, bd),
        _ => unreachable!(),
    }
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 4, 4, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 4, 8, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 4, 16, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 4, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 8, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 16, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 32, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 4, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 8, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 16, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 32, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 64, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 8, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 16, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 32, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 64, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 64, 16, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 64, 32, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_v_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 64, 64, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 4, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 8, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 16, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 4, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 8, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 16, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 32, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 4, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 8, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 16, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 32, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 64, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 8, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 16, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 32, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 64, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 16, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 32, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 64, 0>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 4, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 8, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 16, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 4, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 8, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 16, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 32, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 4, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 8, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 16, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 32, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 64, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 8, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 16, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 32, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 64, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 16, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 32, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_h_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 64, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 4, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 8, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 16, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 4, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 8, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 16, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 32, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 4, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 8, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 16, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 32, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 64, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 8, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 16, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 32, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 64, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 16, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 32, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 64, 1>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 4, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 8, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 16, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 4, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 8, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 16, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 32, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 4, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 8, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 16, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 32, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 64, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 8, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 16, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 32, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 64, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 16, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 32, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 64, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 4, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 8, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 16, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 4, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 8, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 16, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 32, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 4, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 8, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 16, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 32, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 64, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 8, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 16, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 32, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 64, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 16, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 32, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 64, 3>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above` has 4 initialized readable `u8`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 4, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above` has 4 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 8, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above` has 4 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 16, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 4, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 8, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 16, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 32, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 4, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 8, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 16, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 32, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 64, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 8, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 16, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 32, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 64, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above` has 64 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 16, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above` has 64 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 32, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above` has 64 initialized readable `u8`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 64, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above` has 4 initialized readable `u16`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 4, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above` has 4 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 8, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above` has 4 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 16, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 4, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 8, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 16, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 32, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(3)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 4, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 8, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 16, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 32, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 64, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 8, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 16, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 32, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 64, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above` has 64 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 16, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above` has 64 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 32, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above` has 64 initialized readable `u16`, `left.add(63)` is initialized and readable, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 64, 4>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above.add(3)` is initialized and readable, `left` has 4 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 4, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above.add(3)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 8, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above.add(3)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 16, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 4 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 4, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 8, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 16, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 32, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 4 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 4, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 8, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 16, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 32, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 64 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 64, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 8, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 16, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 32, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 64 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 64, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above.add(63)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 16, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above.add(63)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 32, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above.add(63)` is initialized and readable, `left` has 64 initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 64, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above.add(3)` is initialized and readable, `left` has 4 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 4, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above.add(3)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 8, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above.add(3)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 16, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 4 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 4, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 8, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 16, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 32, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 4 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 4, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 8, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 16, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 32, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 64 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 64, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 8, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 16, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 32, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 64 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 64, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above.add(63)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 16, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above.add(63)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 32, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above.add(63)` is initialized and readable, `left` has 64 initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 64, 5>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above.offset(-1)..above.add(4)` and `left[..4]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 4, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above.offset(-1)..above.add(4)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 8, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above.offset(-1)..above.add(4)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 16, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..4]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 4, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 8, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 16, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 32, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..4]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 4, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 8, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 16, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 32, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..64]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 64, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 8, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 16, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 32, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..64]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 64, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above.offset(-1)..above.add(64)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 16, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above.offset(-1)..above.add(64)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 32, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above.offset(-1)..above.add(64)` and `left[..64]` are initialized readable `u8`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 64, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above.offset(-1)..above.add(4)` and `left[..4]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 4, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above.offset(-1)..above.add(4)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 8, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above.offset(-1)..above.add(4)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 16, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..4]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 4, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 8, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 16, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 32, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..4]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 4, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 8, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 16, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 32, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..64]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 64, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 8, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 16, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 32, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..64]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 64, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above.offset(-1)..above.add(64)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 16, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above.offset(-1)..above.add(64)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 32, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above.offset(-1)..above.add(64)` and `left[..64]` are initialized readable `u16`, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 64, 2>(dst, stride, above, left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 4, 4, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 4, 8, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 4, 16, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 4, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 8, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 16, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 32, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 4, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 8, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 16, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 32, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 64, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 8, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 16, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 32, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 64, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 64, 16, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 64, 32, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`.
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 64, 64, 9>(dst, stride, core::ptr::null(), core::ptr::null(), 8);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 4, 4, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 4, 8, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 4, 16, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 8, 4, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 8, 8, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 8, 16, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 8, 32, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 16, 4, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 16, 8, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 16, 16, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 16, 32, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 16, 64, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 32, 8, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 32, 16, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 32, 32, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 32, 64, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 64, 16, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 64, 32, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 64, 64, 9>(dst, stride, core::ptr::null(), core::ptr::null(), bd);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 4, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 8, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 16, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 4, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 8, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 16, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 32, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 4, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 8, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 16, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 32, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 64, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 8, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 16, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 32, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 64, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 16, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 32, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    _above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 64, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 4, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 8, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 16, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 4, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 8, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 16, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 32, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 4, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 8, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 16, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 32, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 64, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 8, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 16, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 32, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 64, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 16, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 32, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 64, 6>(dst, stride, core::ptr::null(), left, 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 4, 4, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 4, 8, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 4, 16, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 4, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 8, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 16, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 8, 32, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 4, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 8, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 16, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 32, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 16, 64, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 8, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 16, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 32, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 32, 64, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 64, 16, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 64, 32, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    _left: *const u8,
) {
    pred_raw::<u8, 64, 64, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 4, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 8, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 4, 16, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 4, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 8, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 16, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 8, 32, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 4, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 8, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 16, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 32, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 16, 64, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 8, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 16, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 32, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 32, 64, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 16, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 32, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    pred_raw::<u16, 64, 64, 7>(dst, stride, above, core::ptr::null(), 0);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 4, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 8, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 4, 16, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 4, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 8, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 16, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 8, 32, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 4 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 4, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 8, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 16, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 32, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 16, 64, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 8 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 8, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 16, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 32, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 32, 64, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 16 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 16, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 32 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 32, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 64 initialized readable `u8`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    pred_raw::<u8, 64, 64, 8>(dst, stride, above, left, 8);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 4, 4, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 4, 8, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 4, 16, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 8, 4, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 8, 8, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 8, 16, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 8, 32, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 4 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 16, 4, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 16, 8, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 16, 16, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 16, 32, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 16, 64, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 8 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 32, 8, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 32, 16, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 32, 32, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 32, 64, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 16 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 64, 16, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 32 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 64, 32, 8>(dst, stride, above, left, bd);
}

// SAFETY: caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 64 initialized readable `u16`, not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    pred_raw::<u16, 64, 64, 8>(dst, stride, above, left, bd);
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn predictors_initialize_uninit_dst_and_handle_edges() {
        let mut above_buf = [0u8; 17];
        above_buf[0] = 200;
        for (i, slot) in above_buf[1..].iter_mut().enumerate() {
            *slot = (i as u8) * 15 + 10;
        }
        let left_buf = [30u8, 60, 90, 120, 150, 180, 210, 240];
        let mut dst = [MaybeUninit::<u8>::uninit(); 8 * 8];
        let above = unsafe { above_buf.as_ptr().add(1) };

        unsafe {
            pred_raw::<u8, 4, 8, 0>(dst.as_mut_ptr().cast(), 8, above, core::ptr::null(), 0);
            for r in 0..8 {
                for c in 0..4 {
                    assert_eq!(dst[r * 8 + c].assume_init(), above_buf[1 + c]);
                }
            }

            pred_raw::<u8, 4, 8, 1>(
                dst.as_mut_ptr().cast(),
                8,
                core::ptr::null(),
                left_buf.as_ptr(),
                0,
            );
            for r in 0..8 {
                for c in 0..4 {
                    assert_eq!(dst[r * 8 + c].assume_init(), left_buf[r]);
                }
            }

            pred_raw::<u8, 4, 8, 9>(
                dst.as_mut_ptr().cast(),
                8,
                core::ptr::null(),
                core::ptr::null(),
                8,
            );
            for r in 0..8 {
                for c in 0..4 {
                    assert_eq!(dst[r * 8 + c].assume_init(), 128);
                }
            }

            pred_raw::<u8, 4, 4, 2>(dst.as_mut_ptr().cast(), 8, above, left_buf.as_ptr(), 0);
            for r in 0..4 {
                for c in 0..4 {
                    let expected = core_impl::paeth_predictor_single(
                        u16::from(left_buf[r]),
                        u16::from(above_buf[1 + c]),
                        u16::from(above_buf[0]),
                    ) as u8;
                    assert_eq!(dst[r * 8 + c].assume_init(), expected);
                }
            }

            pred_raw::<u8, 4, 8, 3>(dst.as_mut_ptr().cast(), 8, above, left_buf.as_ptr(), 0);
            let w_w = &core_impl::SMOOTH_WEIGHTS.0[0..4];
            let w_h = &core_impl::SMOOTH_WEIGHTS.0[4..12];
            for r in 0..8 {
                for c in 0..4 {
                    let pred = u32::from(w_h[r]) * u32::from(above_buf[1 + c])
                        + (256 - u32::from(w_h[r])) * u32::from(left_buf[7])
                        + u32::from(w_w[c]) * u32::from(left_buf[r])
                        + (256 - u32::from(w_w[c])) * u32::from(above_buf[4]);
                    assert_eq!(dst[r * 8 + c].assume_init(), ((pred + 256) >> 9) as u8);
                }
            }

            pred_raw::<u8, 4, 8, 4>(dst.as_mut_ptr().cast(), 8, above, left_buf.as_ptr(), 0);
            for r in 0..8 {
                for c in 0..4 {
                    let pred = u32::from(w_h[r]) * u32::from(above_buf[1 + c])
                        + (256 - u32::from(w_h[r])) * u32::from(left_buf[7]);
                    assert_eq!(dst[r * 8 + c].assume_init(), ((pred + 128) >> 8) as u8);
                }
            }

            pred_raw::<u8, 4, 8, 5>(dst.as_mut_ptr().cast(), 8, above, left_buf.as_ptr(), 0);
            for r in 0..8 {
                for c in 0..4 {
                    let pred = u32::from(w_w[c]) * u32::from(left_buf[r])
                        + (256 - u32::from(w_w[c])) * u32::from(above_buf[4]);
                    assert_eq!(dst[r * 8 + c].assume_init(), ((pred + 128) >> 8) as u8);
                }
            }

            pred_raw::<u8, 4, 8, 8>(dst.as_mut_ptr().cast(), 8, above, left_buf.as_ptr(), 8);
            for r in 0..8 {
                for c in 0..4 {
                    assert_eq!(dst[r * 8 + c].assume_init(), 101);
                }
            }

            pred_raw::<u8, 4, 8, 6>(
                dst.as_mut_ptr().cast(),
                8,
                core::ptr::null(),
                left_buf.as_ptr(),
                0,
            );
            for r in 0..8 {
                for c in 0..4 {
                    assert_eq!(dst[r * 8 + c].assume_init(), 135);
                }
            }

            pred_raw::<u8, 4, 8, 7>(dst.as_mut_ptr().cast(), 8, above, core::ptr::null(), 0);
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
            pred_raw::<u16, 32, 64, 8>(dst.as_mut_ptr().cast(), 64, above, left_buf.as_ptr(), 12);
            for r in 0..64 {
                for c in 0..32 {
                    assert_eq!(dst[r * 64 + c].assume_init(), 4095);
                }
            }

            pred_raw::<u16, 16, 64, 9>(
                dst.as_mut_ptr().cast(),
                64,
                core::ptr::null(),
                core::ptr::null(),
                12,
            );
            for r in 0..64 {
                for c in 0..16 {
                    assert_eq!(dst[r * 64 + c].assume_init(), 2048);
                }
            }

            pred_raw::<u16, 64, 64, 3>(dst.as_mut_ptr().cast(), 64, above, left_buf.as_ptr(), 0);
            for r in 0..64 {
                for c in 0..64 {
                    assert_eq!(dst[r * 64 + c].assume_init(), 4095);
                }
            }

            pred_raw::<u16, 64, 64, 2>(dst.as_mut_ptr().cast(), 64, above, left_buf.as_ptr(), 0);
            for r in 0..64 {
                for c in 0..64 {
                    assert_eq!(dst[r * 64 + c].assume_init(), 4095);
                }
            }
        }
    }

    #[test]
    #[should_panic]
    fn dst_block_rejects_null() {
        let _ = unsafe { env::DstBlock::<u8, 4, 4>::new(core::ptr::null_mut(), 4) };
    }

    #[test]
    #[should_panic]
    fn dst_block_rejects_oob_row() {
        let mut buf = [0u8; 16];
        let mut d = unsafe { env::DstBlock::<u8, 4, 4>::new(buf.as_mut_ptr(), 4) };
        let _ = d.row_mut(4);
    }

    #[test]
    #[should_panic]
    fn dst_block_rejects_stride_overflow() {
        let mut buf = [0u8; 16];
        let _ = unsafe { env::DstBlock::<u8, 4, 4>::new(buf.as_mut_ptr(), isize::MAX) };
    }
}
