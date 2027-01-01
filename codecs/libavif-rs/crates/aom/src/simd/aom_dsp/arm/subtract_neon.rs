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

// Translated by hand from upstream/aom/aom_dsp/arm/subtract_neon.c (ADR 0056).
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::simd::aom_dsp__arm__mem_neon::{
    array_mut, array_ref, ld_u16x4, ld_u16x8, ld_u8x16, ld_u8x4, load_u8x8, row_arr, row_mut_arr,
    st_s16x4_uninit, store_s16x8, Plane2D, Plane2DMut,
};

/// One block width, known at compile time: the single assertion fixes the plane
/// dimensions, so the per-row width and height checks fold away.
#[inline]
#[target_feature(enable = "neon")]
fn subtract_block_rows<const W: usize>(
    mut diff: Plane2DMut<'_, MaybeUninit<i16>>,
    src: Plane2D<'_, u8>,
    pred: Plane2D<'_, u8>,
) {
    let h = diff.height();
    assert!(diff.width() == W && src.width() == W && pred.width() == W);
    assert!(src.height() == h && pred.height() == h);
    for y in 0..h {
        let d = row_mut_arr::<_, W>(&mut diff, y);
        let (s, p) = (row_arr::<_, W>(&src, y), row_arr::<_, W>(&pred, y));
        if W == 4 {
            let (s, p) = (ld_u8x4(array_ref(s, 0)), ld_u8x4(array_ref(p, 0)));
            st_s16x4_uninit(array_mut(d, 0), vget_low_s16(vreinterpretq_s16_u16(vsubl_u8(s, p))));
        } else if W == 8 {
            let (s, p) = (load_u8x8(array_ref(s, 0)), load_u8x8(array_ref(p, 0)));
            store_s16x8(array_mut(d, 0), vreinterpretq_s16_u16(vsubl_u8(s, p)));
        } else {
            for ((d, s), p) in d
                .as_chunks_mut::<16>()
                .0
                .iter_mut()
                .zip(s.as_chunks::<16>().0)
                .zip(p.as_chunks::<16>().0)
            {
                let (s, p) = (ld_u8x16(s), ld_u8x16(p));
                let d = d.as_chunks_mut::<8>().0;
                store_s16x8(&mut d[0], vreinterpretq_s16_u16(vsubl_u8(vget_low_u8(s), vget_low_u8(p))));
                store_s16x8(&mut d[1], vreinterpretq_s16_u16(vsubl_u8(vget_high_u8(s), vget_high_u8(p))));
            }
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn subtract_block_plane(
    mut diff: Plane2DMut<'_, MaybeUninit<i16>>,
    src: Plane2D<'_, u8>,
    pred: Plane2D<'_, u8>,
) {
    match diff.width() {
        4 => subtract_block_rows::<4>(diff, src, pred),
        8 => subtract_block_rows::<8>(diff, src, pred),
        16 => subtract_block_rows::<16>(diff, src, pred),
        32 => subtract_block_rows::<32>(diff, src, pred),
        64 => subtract_block_rows::<64>(diff, src, pred),
        128 => subtract_block_rows::<128>(diff, src, pred),
        // Not an AV1 block width.
        _ => {
            for y in 0..diff.height() {
                for ((d, &s), &p) in diff.row_mut(y).iter_mut().zip(src.row(y)).zip(pred.row(y)) {
                    d.write((s as i32 - p as i32) as i16);
                }
            }
        }
    }
}

// SAFETY: caller guarantees `rows > 0`, `cols > 0` (multiple of 32 when > 16,
// 16 when > 8, 8 when > 4), `src` and `pred` each point to `rows` readable
// rows of `cols` `u8` values at their strides, and `diff` points to `rows`
// writable rows of `cols` `i16` values at `diff_stride`.
pub unsafe extern "C-unwind" fn aom_subtract_block_neon(
    rows: i32,
    cols: i32,
    diff: *mut i16,
    diff_stride: isize,
    src: *const u8,
    src_stride: isize,
    pred: *const u8,
    pred_stride: isize,
) {
    let (r, c) = (rows as usize, cols as usize);
    let diff_p = Plane2DMut::from_raw(diff.cast::<MaybeUninit<i16>>(), diff_stride, c, r);
    let src_p = Plane2D::from_raw(src, src_stride, c, r);
    let pred_p = Plane2D::from_raw(pred, pred_stride, c, r);
    subtract_block_plane(diff_p, src_p, pred_p);
}

/// One block width, known at compile time: the single assertion fixes the plane
/// dimensions, so the per-row width and height checks fold away.
#[inline]
#[target_feature(enable = "neon")]
fn highbd_subtract_block_rows<const W: usize>(
    mut diff: Plane2DMut<'_, MaybeUninit<i16>>,
    src: Plane2D<'_, u16>,
    pred: Plane2D<'_, u16>,
) {
    let h = diff.height();
    assert!(diff.width() == W && src.width() == W && pred.width() == W);
    assert!(src.height() == h && pred.height() == h);
    for y in 0..h {
        let d = row_mut_arr::<_, W>(&mut diff, y);
        let (s, p) = (row_arr::<_, W>(&src, y), row_arr::<_, W>(&pred, y));
        if W == 4 {
            let (s, p) = (ld_u16x4(array_ref(s, 0)), ld_u16x4(array_ref(p, 0)));
            st_s16x4_uninit(array_mut(d, 0), vreinterpret_s16_u16(vsub_u16(s, p)));
        } else if W == 8 {
            let (s, p) = (ld_u16x8(array_ref(s, 0)), ld_u16x8(array_ref(p, 0)));
            store_s16x8(array_mut(d, 0), vreinterpretq_s16_u16(vsubq_u16(s, p)));
        } else {
            for ((d, s), p) in d
                .as_chunks_mut::<8>()
                .0
                .iter_mut()
                .zip(s.as_chunks::<8>().0)
                .zip(p.as_chunks::<8>().0)
            {
                store_s16x8(d, vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(s), ld_u16x8(p))));
            }
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_subtract_block_plane(
    mut diff: Plane2DMut<'_, MaybeUninit<i16>>,
    src: Plane2D<'_, u16>,
    pred: Plane2D<'_, u16>,
) {
    match diff.width() {
        4 => highbd_subtract_block_rows::<4>(diff, src, pred),
        8 => highbd_subtract_block_rows::<8>(diff, src, pred),
        16 => highbd_subtract_block_rows::<16>(diff, src, pred),
        32 => highbd_subtract_block_rows::<32>(diff, src, pred),
        64 => highbd_subtract_block_rows::<64>(diff, src, pred),
        128 => highbd_subtract_block_rows::<128>(diff, src, pred),
        // Not an AV1 block width.
        _ => {
            for y in 0..diff.height() {
                for ((d, &s), &p) in diff.row_mut(y).iter_mut().zip(src.row(y)).zip(pred.row(y)) {
                    d.write((s as i32 - p as i32) as i16);
                }
            }
        }
    }
}

// SAFETY: caller guarantees `rows > 0` (even when `cols <= 8`), `cols` is
// 4, 8, 16, or a positive multiple of 16, `src8` and `pred8` encode valid
// `u16` pointers (via `CONVERT_TO_SHORTPTR`) to `rows` readable rows of `cols`
// `u16` values at their strides, and `diff` points to `rows` writable rows of
// `cols` `i16` values at `diff_stride`.
pub unsafe extern "C-unwind" fn aom_highbd_subtract_block_neon(
    rows: i32,
    cols: i32,
    diff: *mut i16,
    diff_stride: isize,
    src8: *const u8,
    src_stride: isize,
    pred8: *const u8,
    pred_stride: isize,
) {
    let (r, c) = (rows as usize, cols as usize);
    let diff_p = Plane2DMut::from_raw(diff.cast::<MaybeUninit<i16>>(), diff_stride, c, r);
    let src_p = Plane2D::from_raw(CONVERT_TO_SHORTPTR(src8), src_stride, c, r);
    let pred_p = Plane2D::from_raw(CONVERT_TO_SHORTPTR(pred8), pred_stride, c, r);
    highbd_subtract_block_plane(diff_p, src_p, pred_p);
}

#[cfg(test)]
mod concurrent_plane_tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    #[derive(Clone, Copy)]
    struct SendMutPtr<T>(*mut T);
    // SAFETY: test threads access strictly disjoint column ranges of the shared buffer.
    unsafe impl<T> Send for SendMutPtr<T> {}

    #[test]
    fn miri_concurrent_plane2d_and_plane2dmut_disjoint_columns() {
        const STRIDE: usize = 16;
        const H: usize = 8;
        let mut shared = vec![0u8; STRIDE * H];
        let base = shared.as_mut_ptr();
        let p_left = SendMutPtr(base);
        // SAFETY: `4 < STRIDE`, within the same allocation.
        let p_right = SendMutPtr(unsafe { base.add(4) });
        // Negative-stride bottom-row origin for right columns `[8..12)`.
        // SAFETY: `(H - 1) * STRIDE + 8 < STRIDE * H`.
        let p_neg = SendMutPtr(unsafe { base.add((H - 1) * STRIDE + 8) });
        let barrier = Arc::new(Barrier::new(3));

        let b0 = barrier.clone();
        let t0 = std::thread::spawn(move || {
            let p = p_left;
            b0.wait();
            // SAFETY: thread owns columns `[0..4)` across `0..H`.
            let mut dst = unsafe { Plane2DMut::from_raw(p.0, STRIDE as isize, 4, H) };
            for y in 0..H {
                dst.row_mut(y).fill(0x11 + y as u8);
            }
            // SAFETY: thread exclusively wrote `[0..4)`; read back via `Plane2D`.
            let view = unsafe { Plane2D::from_raw(p.0 as *const u8, STRIDE as isize, 4, H) };
            for y in 0..H {
                assert_eq!(view.row(y), &[0x11 + y as u8; 4]);
            }
        });

        let b1 = barrier.clone();
        let t1 = std::thread::spawn(move || {
            let p = p_right;
            b1.wait();
            // SAFETY: thread owns columns `[4..8)` across `0..H`.
            let mut dst = unsafe { Plane2DMut::from_raw(p.0, STRIDE as isize, 4, H) };
            for y in 0..H {
                dst.row_mut(y).fill(0x22 + y as u8);
            }
        });

        let b2 = barrier;
        let t2 = std::thread::spawn(move || {
            let p = p_neg;
            b2.wait();
            // SAFETY: thread owns columns `[8..12)` traversed with negative stride.
            let mut dst = unsafe { Plane2DMut::from_raw(p.0, -(STRIDE as isize), 4, H) };
            for y in 0..H {
                dst.row_mut(y).fill(0x33 + y as u8);
            }
        });

        t0.join().unwrap();
        t1.join().unwrap();
        t2.join().unwrap();

        for y in 0..H {
            assert_eq!(&shared[y * STRIDE..y * STRIDE + 4], &[0x11 + y as u8; 4]);
            assert_eq!(&shared[y * STRIDE + 4..y * STRIDE + 8], &[0x22 + y as u8; 4]);
            assert_eq!(
                &shared[y * STRIDE + 8..y * STRIDE + 12],
                &[0x33 + (H - 1 - y) as u8; 4]
            );
        }
    }

    #[test]
    fn miri_concurrent_neighbor_aom_subtract_block_neon() {
        const STRIDE: usize = 16;
        const H: usize = 4;
        let mut src = vec![0u8; STRIDE * H];
        let mut pred = vec![0u8; STRIDE * H];
        for y in 0..H {
            for x in 0..4 {
                src[y * STRIDE + x] = (100 + y * 10 + x) as u8;
                pred[y * STRIDE + x] = (40 + y * 3 + x) as u8;
            }
        }
        let mut diff_a = [0i16; 16];
        let src_base = src.as_mut_ptr();
        let pred_base = pred.as_mut_ptr();
        let s0 = SendMutPtr(src_base);
        let p0 = SendMutPtr(pred_base);
        // SAFETY: `4 < STRIDE`, disjoint neighbor columns `[4..16)`.
        let s1 = SendMutPtr(unsafe { src_base.add(4) });
        let p1 = SendMutPtr(unsafe { pred_base.add(4) });
        let d0 = SendMutPtr(diff_a.as_mut_ptr());
        let barrier = Arc::new(Barrier::new(2));

        let b0 = barrier.clone();
        let t0 = std::thread::spawn(move || {
            let (s, p, d) = (s0, p0, d0);
            b0.wait();
            // SAFETY: thread reads columns `[0..4)` of `src`/`pred` and writes `diff_a`.
            unsafe {
                aom_subtract_block_neon(
                    H as i32,
                    4,
                    d.0,
                    4,
                    s.0 as *const u8,
                    STRIDE as isize,
                    p.0 as *const u8,
                    STRIDE as isize,
                );
            }
        });

        let b1 = barrier;
        let t1 = std::thread::spawn(move || {
            let (s, p) = (s1, p1);
            b1.wait();
            // Concurrently mutate sibling-block inter-row columns `[4..16)` on the shared planes.
            for y in 0..H {
                for x in 0..12 {
                    // SAFETY: `[4..16)` is disjoint from thread 0's `[0..4)`.
                    unsafe {
                        *s.0.add(y * STRIDE + x) = 0xAA;
                        *p.0.add(y * STRIDE + x) = 0x55;
                    }
                }
            }
        });

        t0.join().unwrap();
        t1.join().unwrap();

        for y in 0..H {
            for x in 0..4 {
                assert_eq!(diff_a[y * 4 + x], ((100 + y * 10 + x) - (40 + y * 3 + x)) as i16);
            }
        }
    }
}
