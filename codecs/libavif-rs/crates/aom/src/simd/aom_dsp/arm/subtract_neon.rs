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
    ld_u16x4, ld_u16x8, ld_u8x16, load_u8x8, row_arr, row_mut_arr, st_s16x4_uninit, store_s16x8,
    Plane2D, Plane2DMut,
};

#[inline]
#[target_feature(enable = "neon")]
fn subtract_block_plane(
    rows: i32,
    cols: i32,
    mut diff: Plane2DMut<'_, MaybeUninit<i16>>,
    src: Plane2D<'_, u8>,
    pred: Plane2D<'_, u8>,
) {
    let r = rows as usize;
    if cols > 16 {
        for y in 0..r {
            let (dr, sr, pr) = (diff.row_mut(y), src.row(y), pred.row(y));
            for ((dc, sc), pc) in dr
                .as_chunks_mut::<32>()
                .0
                .iter_mut()
                .zip(sr.as_chunks::<32>().0.iter())
                .zip(pr.as_chunks::<32>().0.iter())
            {
                let (s0, s1) = sc.split_first_chunk::<16>().unwrap();
                let s1: &[u8; 16] = s1.try_into().unwrap();
                let (p0, p1) = pc.split_first_chunk::<16>().unwrap();
                let p1: &[u8; 16] = p1.try_into().unwrap();
                let (v_src_00, v_src_16) = (ld_u8x16(s0), ld_u8x16(s1));
                let (v_pred_00, v_pred_16) = (ld_u8x16(p0), ld_u8x16(p1));
                let (d_chunks, _) = dc.as_chunks_mut::<8>();
                store_s16x8(&mut d_chunks[0], vreinterpretq_s16_u16(vsubl_u8(vget_low_u8(v_src_00), vget_low_u8(v_pred_00))));
                store_s16x8(&mut d_chunks[1], vreinterpretq_s16_u16(vsubl_u8(vget_high_u8(v_src_00), vget_high_u8(v_pred_00))));
                store_s16x8(&mut d_chunks[2], vreinterpretq_s16_u16(vsubl_u8(vget_low_u8(v_src_16), vget_low_u8(v_pred_16))));
                store_s16x8(&mut d_chunks[3], vreinterpretq_s16_u16(vsubl_u8(vget_high_u8(v_src_16), vget_high_u8(v_pred_16))));
            }
        }
    } else if cols > 8 {
        for y in 0..r {
            let dr = row_mut_arr::<_, 16>(&mut diff, y);
            let v_src = ld_u8x16(row_arr(&src, y));
            let v_pred = ld_u8x16(row_arr(&pred, y));
            let (d0, d1) = dr.split_first_chunk_mut::<8>().unwrap();
            let d1: &mut [MaybeUninit<i16>; 8] = d1.try_into().unwrap();
            store_s16x8(d0, vreinterpretq_s16_u16(vsubl_u8(vget_low_u8(v_src), vget_low_u8(v_pred))));
            store_s16x8(d1, vreinterpretq_s16_u16(vsubl_u8(vget_high_u8(v_src), vget_high_u8(v_pred))));
        }
    } else if cols > 4 {
        for y in 0..r {
            store_s16x8(
                row_mut_arr(&mut diff, y),
                vreinterpretq_s16_u16(vsubl_u8(
                    load_u8x8(row_arr(&src, y)),
                    load_u8x8(row_arr(&pred, y)),
                )),
            );
        }
    } else {
        for y in 0..r {
            let (dr, sr, pr) = (diff.row_mut(y), src.row(y), pred.row(y));
            for ((d, &s), &p) in dr.iter_mut().zip(sr.iter()).zip(pr.iter()) {
                d.write((s as i32 - p as i32) as i16);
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
    subtract_block_plane(rows, cols, diff_p, src_p, pred_p);
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_subtract_block_plane(
    rows: i32,
    cols: i32,
    mut diff: Plane2DMut<'_, MaybeUninit<i16>>,
    src: Plane2D<'_, u16>,
    pred: Plane2D<'_, u16>,
) {
    let r = rows as usize;
    if cols > 16 {
        for y in 0..r {
            let (dr, sr, pr) = (diff.row_mut(y), src.row(y), pred.row(y));
            for ((dc, sc), pc) in dr
                .as_chunks_mut::<16>()
                .0
                .iter_mut()
                .zip(sr.as_chunks::<16>().0.iter())
                .zip(pr.as_chunks::<16>().0.iter())
            {
                let (s0, s1) = sc.split_first_chunk::<8>().unwrap();
                let s1: &[u16; 8] = s1.try_into().unwrap();
                let (p0, p1) = pc.split_first_chunk::<8>().unwrap();
                let p1: &[u16; 8] = p1.try_into().unwrap();
                let (d0, d1) = dc.split_first_chunk_mut::<8>().unwrap();
                let d1: &mut [MaybeUninit<i16>; 8] = d1.try_into().unwrap();
                store_s16x8(d0, vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(s0), ld_u16x8(p0))));
                store_s16x8(d1, vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(s1), ld_u16x8(p1))));
            }
        }
    } else if cols > 8 {
        for y in 0..r {
            let (dr, sr, pr) = (
                row_mut_arr::<_, 16>(&mut diff, y),
                row_arr::<_, 16>(&src, y),
                row_arr::<_, 16>(&pred, y),
            );
            let (s0, s1) = sr.split_first_chunk::<8>().unwrap();
            let s1: &[u16; 8] = s1.try_into().unwrap();
            let (p0, p1) = pr.split_first_chunk::<8>().unwrap();
            let p1: &[u16; 8] = p1.try_into().unwrap();
            let (d0, d1) = dr.split_first_chunk_mut::<8>().unwrap();
            let d1: &mut [MaybeUninit<i16>; 8] = d1.try_into().unwrap();
            store_s16x8(d0, vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(s0), ld_u16x8(p0))));
            store_s16x8(d1, vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(s1), ld_u16x8(p1))));
        }
    } else if cols > 4 {
        for y in 0..r {
            store_s16x8(
                row_mut_arr(&mut diff, y),
                vreinterpretq_s16_u16(vsubq_u16(
                    ld_u16x8(row_arr(&src, y)),
                    ld_u16x8(row_arr(&pred, y)),
                )),
            );
        }
    } else {
        for y in 0..r {
            st_s16x4_uninit(
                row_mut_arr(&mut diff, y),
                vreinterpret_s16_u16(vsub_u16(
                    ld_u16x4(row_arr(&src, y)),
                    ld_u16x4(row_arr(&pred, y)),
                )),
            );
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
    highbd_subtract_block_plane(rows, cols, diff_p, src_p, pred_p);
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
