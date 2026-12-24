/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/mathutils.h: the functions and tables that more than one module uses.

use crate::platform::libm::fabs;

pub(crate) const TINY_NEAR_ZERO: f64 = 1.0E-16f64;

#[inline]
pub(crate) unsafe extern "C-unwind" fn linsolve(
    n: i32,
    A: *mut f64,
    stride: i32,
    b: *mut f64,
    x: *mut f64,
) -> i32 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    let mut c: f64 = 0.;
    k = 0;
    while k < n - 1 {
        i = n - 1;
        while i > k {
            if fabs(*A.offset(((i - 1) * stride + k) as isize))
                < fabs(*A.offset((i * stride + k) as isize))
            {
                j = 0;
                while j < n {
                    c = *A.offset((i * stride + j) as isize);
                    *A.offset((i * stride + j) as isize) =
                        *A.offset(((i - 1) * stride + j) as isize);
                    *A.offset(((i - 1) * stride + j) as isize) = c;
                    j += 1;
                }
                c = *b.offset(i as isize);
                *b.offset(i as isize) = *b.offset((i - 1) as isize);
                *b.offset((i - 1) as isize) = c;
            }
            i -= 1;
        }
        i = k;
        while i < n - 1 {
            if fabs(*A.offset((k * stride + k) as isize)) < TINY_NEAR_ZERO {
                return 0;
            }
            c = *A.offset(((i + 1) * stride + k) as isize) / *A.offset((k * stride + k) as isize);
            j = 0;
            while j < n {
                *A.offset(((i + 1) * stride + j) as isize) -=
                    c * *A.offset((k * stride + j) as isize);
                j += 1;
            }
            *b.offset((i + 1) as isize) -= c * *b.offset(k as isize);
            i += 1;
        }
        k += 1;
    }
    i = n - 1;
    while i >= 0 {
        if fabs(*A.offset((i * stride + i) as isize)) < TINY_NEAR_ZERO {
            return 0;
        }
        c = 0 as f64;
        j = i + 1;
        while j <= n - 1 {
            c += *A.offset((i * stride + j) as isize) * *x.offset(j as isize);
            j += 1;
        }
        *x.offset(i as isize) = (*b.offset(i as isize) - c) / *A.offset((i * stride + i) as isize);
        i -= 1;
    }
    return 1;
}

#[inline]
pub(crate) fn approx_exp(y: f32) -> f32 {
    // (1 << 23) / ln(2)
    const A: f32 = (1 << 23) as f32 / 0.69314718056f32;
    // Offset for the exponent according to the IEEE floating point standard.
    const B: i32 = 127;
    // Magic number that controls the accuracy of the approximation.
    const C: i32 = 60801;
    f32::from_bits(((y * A) as i32 + ((B << 23) - C)) as u32)
}
