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

// Ported from upstream/aom/av1/encoder/wedge_utils.c.

use ::core::mem::MaybeUninit;

use crate::types::*;

pub const MAX_MASK_VALUE: i32 = 1 << WEDGE_WEIGHT_BITS;

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use super::MAX_MASK_VALUE;
    use crate::aom_dsp::aom_dsp_common::clamp;

    #[inline]
    pub(super) fn wedge_sse_from_residuals(r1: &[i16], d: &[i16], m: &[u8]) -> u64 {
        let mut csse: u64 = 0;
        for ((&r1_v, &d_v), &m_v) in r1.iter().zip(d).zip(m) {
            let mut t = MAX_MASK_VALUE * i32::from(r1_v) + i32::from(m_v) * i32::from(d_v);
            t = clamp(t, i32::from(i16::MIN), i32::from(i16::MAX));
            csse = csse.wrapping_add((t * t) as u64);
        }
        csse.wrapping_add((1 << (2 * 6) >> 1) as u64) >> (2 * 6)
    }

    #[inline]
    pub(super) fn wedge_sign_from_residuals(ds: &[i16], m: &[u8], limit: i64) -> i8 {
        let mut acc: i64 = 0;
        for (&ds_v, &m_v) in ds.iter().zip(m) {
            acc += i64::from(i32::from(ds_v) * i32::from(m_v));
        }
        i8::from(acc > limit)
    }

    #[inline]
    pub(super) fn wedge_compute_delta_squares(d: &mut [MaybeUninit<i16>], a: &[i16], b: &[i16]) {
        for ((slot, &a_v), &b_v) in d.iter_mut().zip(a).zip(b) {
            let a_i = i32::from(a_v);
            let b_i = i32::from(b_v);
            slot.write(clamp(
                a_i * a_i - b_i * b_i,
                i32::from(i16::MIN),
                i32::from(i16::MAX),
            ) as i16);
        }
    }

    #[inline]
    pub(super) fn wedge_compute_delta_squares_in_place_a(d_and_a: &mut [i16], b: &[i16]) {
        for (slot, &b_v) in d_and_a.iter_mut().zip(b) {
            let a_i = i32::from(*slot);
            let b_i = i32::from(b_v);
            *slot = clamp(
                a_i * a_i - b_i * b_i,
                i32::from(i16::MIN),
                i32::from(i16::MAX),
            ) as i16;
        }
    }

    #[inline]
    pub(super) fn wedge_compute_delta_squares_in_place_b(d_and_b: &mut [i16], a: &[i16]) {
        for (slot, &a_v) in d_and_b.iter_mut().zip(a) {
            let a_i = i32::from(a_v);
            let b_i = i32::from(*slot);
            *slot = clamp(
                a_i * a_i - b_i * b_i,
                i32::from(i16::MIN),
                i32::from(i16::MAX),
            ) as i16;
        }
    }
}

// SAFETY: caller guarantees `N >= 0`, and when `N > 0`, `r1`, `d`, and `m` each
// point to at least `N` initialized, properly aligned elements.
pub unsafe extern "C-unwind" fn av1_wedge_sse_from_residuals_c(
    r1: *const i16,
    d: *const i16,
    m: *const u8,
    N: i32,
) -> u64 {
    if N <= 0 {
        return 0;
    }
    let n = N as usize;
    let r1 = ::core::slice::from_raw_parts(r1, n);
    let d = ::core::slice::from_raw_parts(d, n);
    let m = ::core::slice::from_raw_parts(m, n);
    core::wedge_sse_from_residuals(r1, d, m)
}

// SAFETY: caller guarantees `N > 0`, and `ds` and `m` each point to at least
// `N` initialized, properly aligned elements.
pub unsafe extern "C-unwind" fn av1_wedge_sign_from_residuals_c(
    ds: *const i16,
    m: *const u8,
    N: i32,
    limit: i64,
) -> i8 {
    let n = N as usize;
    let ds = ::core::slice::from_raw_parts(ds, n);
    let m = ::core::slice::from_raw_parts(m, n);
    core::wedge_sign_from_residuals(ds, m, limit)
}

// SAFETY: caller guarantees `N >= 0`, and when `N > 0`, `a` and `b` point to at
// least `N` initialized, properly aligned `i16` values, and `d` points to at
// least `N` writable, properly aligned `i16` values. `d` may alias `a` exactly
// (`d == a`, as used in-place by `pick_wedge`) or `b` exactly (`d == b`)—in
// which case `d` is already initialized—or be disjoint from both `a` and `b`
// (in which case `d` may be uninitialized). Partial overlap is forbidden.
pub unsafe extern "C-unwind" fn av1_wedge_compute_delta_squares_c(
    d: *mut i16,
    a: *const i16,
    b: *const i16,
    N: i32,
) {
    if N <= 0 {
        return;
    }
    let n = N as usize;
    let alias_a = d.cast_const() == a;
    let alias_b = d.cast_const() == b;
    if alias_a && alias_b {
        ::core::slice::from_raw_parts_mut(d, n).fill(0);
    } else if alias_a {
        let d_and_a = ::core::slice::from_raw_parts_mut(d, n);
        let b = ::core::slice::from_raw_parts(b, n);
        core::wedge_compute_delta_squares_in_place_a(d_and_a, b);
    } else if alias_b {
        let d_and_b = ::core::slice::from_raw_parts_mut(d, n);
        let a = ::core::slice::from_raw_parts(a, n);
        core::wedge_compute_delta_squares_in_place_b(d_and_b, a);
    } else {
        let d = ::core::slice::from_raw_parts_mut(d.cast::<MaybeUninit<i16>>(), n);
        let a = ::core::slice::from_raw_parts(a, n);
        let b = ::core::slice::from_raw_parts(b, n);
        core::wedge_compute_delta_squares(d, a, b);
    }
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn wedge_sse_matches_reference_and_clamps() {
        let r1 = [10_i16, -20, 512, -512];
        let d = [5_i16, 15, 400, -400];
        let m = [0_u8, 32, 64, 64];
        let got = unsafe {
            av1_wedge_sse_from_residuals_c(r1.as_ptr(), d.as_ptr(), m.as_ptr(), r1.len() as i32)
        };
        let mut expected: u64 = 0;
        for i in 0..r1.len() {
            let t = (64 * i32::from(r1[i]) + i32::from(m[i]) * i32::from(d[i]))
                .clamp(i32::from(i16::MIN), i32::from(i16::MAX));
            expected = expected.wrapping_add((t * t) as u64);
        }
        expected = expected.wrapping_add(1 << 11) >> 12;
        assert_eq!(got, expected);
    }

    #[test]
    fn wedge_sign_boundary_and_negative_residuals() {
        let ds = [10_i16, -30, 5, 25];
        let m = [64_u8, 32, 16, 8];
        // acc = 640 - 960 + 80 + 200 = -40
        assert_eq!(
            unsafe { av1_wedge_sign_from_residuals_c(ds.as_ptr(), m.as_ptr(), 4, -40) },
            0
        );
        assert_eq!(
            unsafe { av1_wedge_sign_from_residuals_c(ds.as_ptr(), m.as_ptr(), 4, -41) },
            1
        );
    }

    #[test]
    fn wedge_delta_squares_initializes_uninit_dst_and_clamps() {
        let a = [10_i16, 200, 0, -250];
        let b = [6_i16, 0, 200, 10];
        let mut d = [MaybeUninit::<i16>::uninit(); 4];
        unsafe {
            av1_wedge_compute_delta_squares_c(
                d.as_mut_ptr().cast::<i16>(),
                a.as_ptr(),
                b.as_ptr(),
                4,
            );
        }
        let out = [
            unsafe { d[0].assume_init() },
            unsafe { d[1].assume_init() },
            unsafe { d[2].assume_init() },
            unsafe { d[3].assume_init() },
        ];
        assert_eq!(out, [64, i16::MAX, i16::MIN, i16::MAX]);
    }

    #[test]
    fn wedge_delta_squares_in_place_aliases_a_and_b() {
        // Matches `pick_wedge` (`compound_type.rs`) calling with `d == a`.
        let mut buf_a = [10_i16, 200, 0, -250];
        let b = [6_i16, 0, 200, 10];
        let ptr_a = buf_a.as_mut_ptr();
        unsafe {
            av1_wedge_compute_delta_squares_c(ptr_a, ptr_a.cast_const(), b.as_ptr(), 4);
        }
        assert_eq!(buf_a, [64, i16::MAX, i16::MIN, i16::MAX]);

        // Also cover `d == b` and `d == a == b` in-place.
        let a = [10_i16, 200, 0, -250];
        let mut buf_b = [6_i16, 0, 200, 10];
        let ptr_b = buf_b.as_mut_ptr();
        unsafe {
            av1_wedge_compute_delta_squares_c(ptr_b, a.as_ptr(), ptr_b.cast_const(), 4);
        }
        assert_eq!(buf_b, [64, i16::MAX, i16::MIN, i16::MAX]);

        let mut buf_same = [10_i16, -20, 30, -40];
        let ptr_same = buf_same.as_mut_ptr();
        unsafe {
            av1_wedge_compute_delta_squares_c(
                ptr_same,
                ptr_same.cast_const(),
                ptr_same.cast_const(),
                4,
            );
        }
        assert_eq!(buf_same, [0, 0, 0, 0]);
    }
}
