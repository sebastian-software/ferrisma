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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::{memcpy, memset};

#[inline]
unsafe extern "C-unwind" fn aom_memset16(
    dest: *mut core::ffi::c_void,
    val: i32,
    length: usize,
) -> *mut core::ffi::c_void {
    let mut i: usize = 0;
    let mut dest16: *mut u16 = dest as *mut u16;
    i = 0 as usize;
    while i < length {
        let fresh0 = dest16;
        dest16 = dest16.offset(1);
        *fresh0 = val as u16;
        i = i.wrapping_add(1);
    }
    return dest;
}
static smooth_weights: crate::platform::Aligned8<[u8; 124]> = crate::platform::Aligned8([
    255, 149, 85, 64, 255, 197, 146, 105, 73, 50, 37, 32, 255, 225, 196, 170, 145, 123, 102, 84,
    68, 54, 43, 33, 26, 20, 17, 16, 255, 240, 225, 210, 196, 182, 169, 157, 145, 133, 122, 111,
    101, 92, 83, 74, 66, 59, 52, 45, 39, 34, 29, 25, 21, 17, 14, 12, 10, 9, 8, 8, 255, 248, 240,
    233, 225, 218, 210, 203, 196, 189, 182, 176, 169, 163, 156, 150, 144, 138, 133, 127, 121, 116,
    111, 106, 101, 96, 91, 86, 82, 77, 73, 69, 65, 61, 57, 54, 50, 47, 44, 41, 38, 35, 32, 29, 27,
    25, 22, 20, 18, 16, 15, 13, 12, 10, 9, 8, 7, 6, 6, 5, 5, 4, 4, 4,
]);
#[inline]
unsafe extern "C-unwind" fn v_predictor(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
) {
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        memcpy(
            dst as *mut core::ffi::c_void,
            above as *const core::ffi::c_void,
            bw as usize,
        );
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn h_predictor(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
) {
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        memset(
            dst as *mut core::ffi::c_void,
            *left.offset(r as isize) as i32,
            bw as usize,
        );
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
extern "C-unwind" fn abs_diff(a: i32, b: i32) -> i32 {
    return if a > b { a - b } else { b - a };
}
#[inline]
extern "C-unwind" fn paeth_predictor_single(left: u16, top: u16, top_left: u16) -> u16 {
    let base: i32 = top as i32 + left as i32 - top_left as i32;
    let p_left: i32 = abs_diff(base, left as i32) as i32;
    let p_top: i32 = abs_diff(base, top as i32) as i32;
    let p_top_left: i32 = abs_diff(base, top_left as i32) as i32;
    return (if p_left <= p_top && p_left <= p_top_left {
        left as i32
    } else if p_top <= p_top_left {
        top as i32
    } else {
        top_left as i32
    }) as u16;
}
#[inline]
unsafe extern "C-unwind" fn paeth_predictor(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
) {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let ytop_left: u8 = *above.offset(-1 as isize);
    r = 0;
    while r < bh {
        c = 0;
        while c < bw {
            *dst.offset(c as isize) = paeth_predictor_single(
                *left.offset(r as isize) as u16,
                *above.offset(c as isize) as u16,
                ytop_left as u16,
            ) as u8;
            c += 1;
        }
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn smooth_predictor(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
) {
    let below_pred: u8 = *left.offset((bh - 1) as isize);
    let right_pred: u8 = *above.offset((bw - 1) as isize);
    let sm_weights_w: *const u8 = core::ptr::addr_of!(smooth_weights.0)
        .cast::<u8>()
        .offset(bw as isize)
        .offset(-(4 as isize));
    let sm_weights_h: *const u8 = core::ptr::addr_of!(smooth_weights.0)
        .cast::<u8>()
        .offset(bh as isize)
        .offset(-(4 as isize));
    let log2_scale: i32 = 1 + SMOOTH_WEIGHT_LOG2_SCALE;
    let scale: u16 = (1 << SMOOTH_WEIGHT_LOG2_SCALE) as u16;
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights_w.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights_w[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            95 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"smooth_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights_h.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights_h[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            95 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"smooth_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights_w.offset((bw - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights_w[bw - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            95 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"smooth_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights_h.offset((bh - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights_h[bh - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            95 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"smooth_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((log2_scale as usize).wrapping_add(::core::mem::size_of::<u8>() as usize)
            < 31 as usize)
    {
        crate::platform::ferrisma_assert_fail(
            b"log2_scale + sizeof(*dst) < 31\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            95 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"smooth_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        let mut c: i32 = 0;
        c = 0;
        while c < bw {
            let pixels: [u8; 4] = [
                *above.offset(c as isize),
                below_pred,
                *left.offset(r as isize),
                right_pred,
            ];
            let weights: [u8; 4] = [
                *sm_weights_h.offset(r as isize),
                (scale as i32 - *sm_weights_h.offset(r as isize) as i32) as u8,
                *sm_weights_w.offset(c as isize),
                (scale as i32 - *sm_weights_w.offset(c as isize) as i32) as u8,
            ];
            let mut this_pred: u32 = 0 as u32;
            let mut i: i32 = 0;
            if cfg!(debug_assertions) as i32 != 0
                && !(scale as i32 >= *sm_weights_h.offset(r as isize) as i32
                    && scale as i32 >= *sm_weights_w.offset(c as isize) as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"scale >= sm_weights_h[r] && scale >= sm_weights_w[c]\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
                    105 as u32,
                    (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                        *b"smooth_predictor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            i = 0;
            while i < 4 {
                this_pred = this_pred
                    .wrapping_add((weights[i as usize] as i32 * pixels[i as usize] as i32) as u32);
                i += 1;
            }
            *dst.offset(c as isize) =
                (this_pred.wrapping_add((1 << log2_scale - 1) as u32) >> log2_scale) as u8;
            c += 1;
        }
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn smooth_v_predictor(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
) {
    let below_pred: u8 = *left.offset((bh - 1) as isize);
    let sm_weights: *const u8 = core::ptr::addr_of!(smooth_weights.0)
        .cast::<u8>()
        .offset(bh as isize)
        .offset(-(4 as isize));
    let log2_scale: i32 = SMOOTH_WEIGHT_LOG2_SCALE;
    let scale: u16 = (1 << SMOOTH_WEIGHT_LOG2_SCALE) as u16;
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            124 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"smooth_v_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            124 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"smooth_v_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights.offset((bw - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights[bw - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            124 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"smooth_v_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights.offset((bh - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights[bh - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            124 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"smooth_v_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((log2_scale as usize).wrapping_add(::core::mem::size_of::<u8>() as usize)
            < 31 as usize)
    {
        crate::platform::ferrisma_assert_fail(
            b"log2_scale + sizeof(*dst) < 31\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            124 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"smooth_v_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        let mut c: i32 = 0;
        c = 0;
        while c < bw {
            let pixels: [u8; 2] = [*above.offset(c as isize), below_pred];
            let weights: [u8; 2] = [
                *sm_weights.offset(r as isize),
                (scale as i32 - *sm_weights.offset(r as isize) as i32) as u8,
            ];
            let mut this_pred: u32 = 0 as u32;
            if cfg!(debug_assertions) as i32 != 0
                && !(scale as i32 >= *sm_weights.offset(r as isize) as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"scale >= sm_weights[r]\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
                    133 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"smooth_v_predictor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let mut i: i32 = 0;
            i = 0;
            while i < 2 {
                this_pred = this_pred
                    .wrapping_add((weights[i as usize] as i32 * pixels[i as usize] as i32) as u32);
                i += 1;
            }
            *dst.offset(c as isize) =
                (this_pred.wrapping_add((1 << log2_scale - 1) as u32) >> log2_scale) as u8;
            c += 1;
        }
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn smooth_h_predictor(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
) {
    let right_pred: u8 = *above.offset((bw - 1) as isize);
    let sm_weights: *const u8 = core::ptr::addr_of!(smooth_weights.0)
        .cast::<u8>()
        .offset(bw as isize)
        .offset(-(4 as isize));
    let log2_scale: i32 = SMOOTH_WEIGHT_LOG2_SCALE;
    let scale: u16 = (1 << SMOOTH_WEIGHT_LOG2_SCALE) as u16;
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            153 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"smooth_h_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            153 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"smooth_h_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights.offset((bw - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights[bw - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            153 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"smooth_h_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights.offset((bh - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights[bh - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            153 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"smooth_h_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((log2_scale as usize).wrapping_add(::core::mem::size_of::<u8>() as usize)
            < 31 as usize)
    {
        crate::platform::ferrisma_assert_fail(
            b"log2_scale + sizeof(*dst) < 31\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            153 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"smooth_h_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        let mut c: i32 = 0;
        c = 0;
        while c < bw {
            let pixels: [u8; 2] = [*left.offset(r as isize), right_pred];
            let weights: [u8; 2] = [
                *sm_weights.offset(c as isize),
                (scale as i32 - *sm_weights.offset(c as isize) as i32) as u8,
            ];
            let mut this_pred: u32 = 0 as u32;
            if cfg!(debug_assertions) as i32 != 0
                && !(scale as i32 >= *sm_weights.offset(c as isize) as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"scale >= sm_weights[c]\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
                    162 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"smooth_h_predictor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let mut i: i32 = 0;
            i = 0;
            while i < 2 {
                this_pred = this_pred
                    .wrapping_add((weights[i as usize] as i32 * pixels[i as usize] as i32) as u32);
                i += 1;
            }
            *dst.offset(c as isize) =
                (this_pred.wrapping_add((1 << log2_scale - 1) as u32) >> log2_scale) as u8;
            c += 1;
        }
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn dc_128_predictor(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
) {
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        memset(dst as *mut core::ffi::c_void, 128, bw as usize);
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn dc_left_predictor(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
) {
    let mut i: i32 = 0;
    let mut r: i32 = 0;
    let mut expected_dc: i32 = 0;
    let mut sum: i32 = 0;
    i = 0;
    while i < bh {
        sum += *left.offset(i as isize) as i32;
        i += 1;
    }
    expected_dc = (sum + (bh >> 1)) / bh;
    r = 0;
    while r < bh {
        memset(dst as *mut core::ffi::c_void, expected_dc, bw as usize);
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn dc_top_predictor(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
) {
    let mut i: i32 = 0;
    let mut r: i32 = 0;
    let mut expected_dc: i32 = 0;
    let mut sum: i32 = 0;
    i = 0;
    while i < bw {
        sum += *above.offset(i as isize) as i32;
        i += 1;
    }
    expected_dc = (sum + (bw >> 1)) / bw;
    r = 0;
    while r < bh {
        memset(dst as *mut core::ffi::c_void, expected_dc, bw as usize);
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn dc_predictor(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
) {
    let mut i: i32 = 0;
    let mut r: i32 = 0;
    let mut expected_dc: i32 = 0;
    let mut sum: i32 = 0;
    let count: i32 = bw + bh;
    i = 0;
    while i < bw {
        sum += *above.offset(i as isize) as i32;
        i += 1;
    }
    i = 0;
    while i < bh {
        sum += *left.offset(i as isize) as i32;
        i += 1;
    }
    expected_dc = (sum + (count >> 1)) / count;
    r = 0;
    while r < bh {
        memset(dst as *mut core::ffi::c_void, expected_dc, bw as usize);
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
extern "C-unwind" fn divide_using_multiply_shift(
    num: i32,
    shift1: i32,
    multiplier: i32,
    shift2: i32,
) -> i32 {
    let interm: i32 = num >> shift1;
    return interm * multiplier >> shift2;
}
pub const DC_MULTIPLIER_1X2: i32 = 0x5556;
pub const DC_MULTIPLIER_1X4: i32 = 0x3334;
pub const DC_SHIFT2: i32 = 16;
#[inline]
unsafe extern "C-unwind" fn dc_predictor_rect(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
    shift1: i32,
    multiplier: i32,
) {
    let mut sum: i32 = 0;
    let mut i: i32 = 0;
    while i < bw {
        sum += *above.offset(i as isize) as i32;
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < bh {
        sum += *left.offset(i_0 as isize) as i32;
        i_0 += 1;
    }
    let expected_dc: i32 =
        divide_using_multiply_shift(sum + (bw + bh >> 1), shift1, multiplier, DC_SHIFT2) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(expected_dc < 1 << 8) {
        crate::platform::ferrisma_assert_fail(
            b"expected_dc < (1 << 8)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            280 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"dc_predictor_rect\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut r: i32 = 0;
    while r < bh {
        memset(dst as *mut core::ffi::c_void, expected_dc, bw as usize);
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 4, 8, above, left, 2, DC_MULTIPLIER_1X2);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 8, 4, above, left, 2, DC_MULTIPLIER_1X2);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 4, 16, above, left, 2, DC_MULTIPLIER_1X4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 16, 4, above, left, 2, DC_MULTIPLIER_1X4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 8, 16, above, left, 3, DC_MULTIPLIER_1X2);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 16, 8, above, left, 3, DC_MULTIPLIER_1X2);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 8, 32, above, left, 3, DC_MULTIPLIER_1X4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 32, 8, above, left, 3, DC_MULTIPLIER_1X4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 16, 32, above, left, 4, DC_MULTIPLIER_1X2);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 32, 16, above, left, 4, DC_MULTIPLIER_1X2);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 16, 64, above, left, 4, DC_MULTIPLIER_1X4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 64, 16, above, left, 4, DC_MULTIPLIER_1X4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 32, 64, above, left, 5, DC_MULTIPLIER_1X2);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor_rect(dst, stride, 64, 32, above, left, 5, DC_MULTIPLIER_1X2);
}
#[inline]
unsafe extern "C-unwind" fn highbd_v_predictor(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        memcpy(
            dst as *mut core::ffi::c_void,
            above as *const core::ffi::c_void,
            (bw as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_h_predictor(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        aom_memset16(
            dst as *mut core::ffi::c_void,
            *left.offset(r as isize) as i32,
            bw as usize,
        );
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_paeth_predictor(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let ytop_left: u16 = *above.offset(-1 as isize);
    r = 0;
    while r < bh {
        c = 0;
        while c < bw {
            *dst.offset(c as isize) = paeth_predictor_single(
                *left.offset(r as isize),
                *above.offset(c as isize),
                ytop_left,
            );
            c += 1;
        }
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_smooth_predictor(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    let below_pred: u16 = *left.offset((bh - 1) as isize);
    let right_pred: u16 = *above.offset((bw - 1) as isize);
    let sm_weights_w: *const u8 = core::ptr::addr_of!(smooth_weights.0)
        .cast::<u8>()
        .offset(bw as isize)
        .offset(-(4 as isize));
    let sm_weights_h: *const u8 = core::ptr::addr_of!(smooth_weights.0)
        .cast::<u8>()
        .offset(bh as isize)
        .offset(-(4 as isize));
    let log2_scale: i32 = 1 + SMOOTH_WEIGHT_LOG2_SCALE;
    let scale: u16 = (1 << SMOOTH_WEIGHT_LOG2_SCALE) as u16;
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights_w.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights_w[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            422 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"highbd_smooth_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights_h.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights_h[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            422 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"highbd_smooth_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights_w.offset((bw - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights_w[bw - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            422 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"highbd_smooth_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights_h.offset((bh - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights_h[bh - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            422 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"highbd_smooth_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((log2_scale as usize).wrapping_add(::core::mem::size_of::<u16>() as usize)
            < 31 as usize)
    {
        crate::platform::ferrisma_assert_fail(
            b"log2_scale + sizeof(*dst) < 31\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            422 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"highbd_smooth_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        let mut c: i32 = 0;
        c = 0;
        while c < bw {
            let pixels: [u16; 4] = [
                *above.offset(c as isize),
                below_pred,
                *left.offset(r as isize),
                right_pred,
            ];
            let weights: [u8; 4] = [
                *sm_weights_h.offset(r as isize),
                (scale as i32 - *sm_weights_h.offset(r as isize) as i32) as u8,
                *sm_weights_w.offset(c as isize),
                (scale as i32 - *sm_weights_w.offset(c as isize) as i32) as u8,
            ];
            let mut this_pred: u32 = 0 as u32;
            let mut i: i32 = 0;
            if cfg!(debug_assertions) as i32 != 0
                && !(scale as i32 >= *sm_weights_h.offset(r as isize) as i32
                    && scale as i32 >= *sm_weights_w.offset(c as isize) as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"scale >= sm_weights_h[r] && scale >= sm_weights_w[c]\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
                    432 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"highbd_smooth_predictor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            i = 0;
            while i < 4 {
                this_pred = this_pred
                    .wrapping_add((weights[i as usize] as i32 * pixels[i as usize] as i32) as u32);
                i += 1;
            }
            *dst.offset(c as isize) =
                (this_pred.wrapping_add((1 << log2_scale - 1) as u32) >> log2_scale) as u16;
            c += 1;
        }
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_smooth_v_predictor(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    let below_pred: u16 = *left.offset((bh - 1) as isize);
    let sm_weights: *const u8 = core::ptr::addr_of!(smooth_weights.0)
        .cast::<u8>()
        .offset(bh as isize)
        .offset(-(4 as isize));
    let log2_scale: i32 = SMOOTH_WEIGHT_LOG2_SCALE;
    let scale: u16 = (1 << SMOOTH_WEIGHT_LOG2_SCALE) as u16;
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            453 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_smooth_v_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            453 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_smooth_v_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights.offset((bw - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights[bw - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            453 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_smooth_v_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights.offset((bh - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights[bh - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            453 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_smooth_v_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((log2_scale as usize).wrapping_add(::core::mem::size_of::<u16>() as usize)
            < 31 as usize)
    {
        crate::platform::ferrisma_assert_fail(
            b"log2_scale + sizeof(*dst) < 31\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            453 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_smooth_v_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        let mut c: i32 = 0;
        c = 0;
        while c < bw {
            let pixels: [u16; 2] = [*above.offset(c as isize), below_pred];
            let weights: [u8; 2] = [
                *sm_weights.offset(r as isize),
                (scale as i32 - *sm_weights.offset(r as isize) as i32) as u8,
            ];
            let mut this_pred: u32 = 0 as u32;
            if cfg!(debug_assertions) as i32 != 0
                && !(scale as i32 >= *sm_weights.offset(r as isize) as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"scale >= sm_weights[r]\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
                    462 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"highbd_smooth_v_predictor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let mut i: i32 = 0;
            i = 0;
            while i < 2 {
                this_pred = this_pred
                    .wrapping_add((weights[i as usize] as i32 * pixels[i as usize] as i32) as u32);
                i += 1;
            }
            *dst.offset(c as isize) =
                (this_pred.wrapping_add((1 << log2_scale - 1) as u32) >> log2_scale) as u16;
            c += 1;
        }
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_smooth_h_predictor(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    let right_pred: u16 = *above.offset((bw - 1) as isize);
    let sm_weights: *const u8 = core::ptr::addr_of!(smooth_weights.0)
        .cast::<u8>()
        .offset(bw as isize)
        .offset(-(4 as isize));
    let log2_scale: i32 = SMOOTH_WEIGHT_LOG2_SCALE;
    let scale: u16 = (1 << SMOOTH_WEIGHT_LOG2_SCALE) as u16;
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            484 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_smooth_h_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*sm_weights.offset(0) as i32) < scale as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sm_weights[0] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            484 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_smooth_h_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights.offset((bw - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights[bw - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            484 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_smooth_h_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((scale as i32 - *sm_weights.offset((bh - 1) as isize) as i32) < scale as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"scale - sm_weights[bh - 1] < scale\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            484 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_smooth_h_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((log2_scale as usize).wrapping_add(::core::mem::size_of::<u16>() as usize)
            < 31 as usize)
    {
        crate::platform::ferrisma_assert_fail(
            b"log2_scale + sizeof(*dst) < 31\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            484 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_smooth_h_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        let mut c: i32 = 0;
        c = 0;
        while c < bw {
            let pixels: [u16; 2] = [*left.offset(r as isize), right_pred];
            let weights: [u8; 2] = [
                *sm_weights.offset(c as isize),
                (scale as i32 - *sm_weights.offset(c as isize) as i32) as u8,
            ];
            let mut this_pred: u32 = 0 as u32;
            if cfg!(debug_assertions) as i32 != 0
                && !(scale as i32 >= *sm_weights.offset(c as isize) as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"scale >= sm_weights[c]\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
                    493 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"highbd_smooth_h_predictor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let mut i: i32 = 0;
            i = 0;
            while i < 2 {
                this_pred = this_pred
                    .wrapping_add((weights[i as usize] as i32 * pixels[i as usize] as i32) as u32);
                i += 1;
            }
            *dst.offset(c as isize) =
                (this_pred.wrapping_add((1 << log2_scale - 1) as u32) >> log2_scale) as u16;
            c += 1;
        }
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_dc_128_predictor(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    let mut r: i32 = 0;
    r = 0;
    while r < bh {
        aom_memset16(dst as *mut core::ffi::c_void, 128 << bd - 8, bw as usize);
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_dc_left_predictor(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    let mut i: i32 = 0;
    let mut r: i32 = 0;
    let mut expected_dc: i32 = 0;
    let mut sum: i32 = 0;
    i = 0;
    while i < bh {
        sum += *left.offset(i as isize) as i32;
        i += 1;
    }
    expected_dc = (sum + (bh >> 1)) / bh;
    r = 0;
    while r < bh {
        aom_memset16(dst as *mut core::ffi::c_void, expected_dc, bw as usize);
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_dc_top_predictor(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    let mut i: i32 = 0;
    let mut r: i32 = 0;
    let mut expected_dc: i32 = 0;
    let mut sum: i32 = 0;
    i = 0;
    while i < bw {
        sum += *above.offset(i as isize) as i32;
        i += 1;
    }
    expected_dc = (sum + (bw >> 1)) / bw;
    r = 0;
    while r < bh {
        aom_memset16(dst as *mut core::ffi::c_void, expected_dc, bw as usize);
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_dc_predictor(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    let mut i: i32 = 0;
    let mut r: i32 = 0;
    let mut expected_dc: i32 = 0;
    let mut sum: i32 = 0;
    let count: i32 = bw + bh;
    i = 0;
    while i < bw {
        sum += *above.offset(i as isize) as i32;
        i += 1;
    }
    i = 0;
    while i < bh {
        sum += *left.offset(i as isize) as i32;
        i += 1;
    }
    expected_dc = (sum + (count >> 1)) / count;
    r = 0;
    while r < bh {
        aom_memset16(dst as *mut core::ffi::c_void, expected_dc, bw as usize);
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
pub const HIGHBD_DC_MULTIPLIER_1X2: i32 = 0xaaab;
pub const HIGHBD_DC_MULTIPLIER_1X4: i32 = 0x6667;
pub const HIGHBD_DC_SHIFT2: i32 = 17;
#[inline]
unsafe extern "C-unwind" fn highbd_dc_predictor_rect(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    bd: i32,
    shift1: i32,
    multiplier: u32,
) {
    let mut sum: i32 = 0;
    let mut i: i32 = 0;
    while i < bw {
        sum += *above.offset(i as isize) as i32;
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < bh {
        sum += *left.offset(i_0 as isize) as i32;
        i_0 += 1;
    }
    let expected_dc: i32 = divide_using_multiply_shift(
        sum + (bw + bh >> 1),
        shift1,
        multiplier as i32,
        HIGHBD_DC_SHIFT2,
    ) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(expected_dc < 1 << bd) {
        crate::platform::ferrisma_assert_fail(
            b"expected_dc < (1 << bd)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/intrapred.c\0" as *const u8 as *const core::ffi::c_char,
            605 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"highbd_dc_predictor_rect\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut r: i32 = 0;
    while r < bh {
        aom_memset16(dst as *mut core::ffi::c_void, expected_dc, bw as usize);
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        4,
        8,
        above,
        left,
        bd,
        2,
        HIGHBD_DC_MULTIPLIER_1X2 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        8,
        4,
        above,
        left,
        bd,
        2,
        HIGHBD_DC_MULTIPLIER_1X2 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        4,
        16,
        above,
        left,
        bd,
        2,
        HIGHBD_DC_MULTIPLIER_1X4 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        16,
        4,
        above,
        left,
        bd,
        2,
        HIGHBD_DC_MULTIPLIER_1X4 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        8,
        16,
        above,
        left,
        bd,
        3,
        HIGHBD_DC_MULTIPLIER_1X2 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        16,
        8,
        above,
        left,
        bd,
        3,
        HIGHBD_DC_MULTIPLIER_1X2 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        8,
        32,
        above,
        left,
        bd,
        3,
        HIGHBD_DC_MULTIPLIER_1X4 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        32,
        8,
        above,
        left,
        bd,
        3,
        HIGHBD_DC_MULTIPLIER_1X4 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        16,
        32,
        above,
        left,
        bd,
        4,
        HIGHBD_DC_MULTIPLIER_1X2 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        32,
        16,
        above,
        left,
        bd,
        4,
        HIGHBD_DC_MULTIPLIER_1X2 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        16,
        64,
        above,
        left,
        bd,
        4,
        HIGHBD_DC_MULTIPLIER_1X4 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        64,
        16,
        above,
        left,
        bd,
        4,
        HIGHBD_DC_MULTIPLIER_1X4 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        32,
        64,
        above,
        left,
        bd,
        5,
        HIGHBD_DC_MULTIPLIER_1X2 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor_rect(
        dst,
        stride,
        64,
        32,
        above,
        left,
        bd,
        5,
        HIGHBD_DC_MULTIPLIER_1X2 as u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 64, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 32, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 4, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 16, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_4x4_c")]
pub unsafe extern "C-unwind" fn aom_v_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 4, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 4, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 64, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_4x8_c")]
pub unsafe extern "C-unwind" fn aom_v_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 4, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 64, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 64, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 64, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 64, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 8, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 32, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 8, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 8, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 8, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 32, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 4, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 4, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 32, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 8, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 16, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 16, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 8, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 16, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 16, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_8x8_c")]
pub unsafe extern "C-unwind" fn aom_v_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 8, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 16, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 16, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 16, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 16, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 16, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 32, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_8x4_c")]
pub unsafe extern "C-unwind" fn aom_v_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 8, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_v_predictor(dst, stride, 32, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 32, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_v_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_v_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    v_predictor(dst, stride, 32, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_4x4_c")]
pub unsafe extern "C-unwind" fn aom_h_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 4, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 32, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 64, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 8, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 8, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_8x4_c")]
pub unsafe extern "C-unwind" fn aom_h_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 8, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_8x8_c")]
pub unsafe extern "C-unwind" fn aom_h_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 8, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 8, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 8, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 8, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 8, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 64, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 64, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 64, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 4, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 4, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 4, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 32, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 32, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 32, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 32, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 16, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 16, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 16, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 16, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_h_predictor(dst, stride, 16, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 16, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 32, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 32, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 32, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 16, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 16, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 16, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 64, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 16, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 64, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_4x8_c")]
pub unsafe extern "C-unwind" fn aom_h_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 4, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_h_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_h_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    h_predictor(dst, stride, 4, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 4, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 16, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 8, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 8, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 64, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 64, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 64, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 4, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 4, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 4, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 32, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 32, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 32, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 32, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 16, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 16, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 16, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 16, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 16, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 4, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 16, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 16, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 16, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 32, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 32, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 8, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 32, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 32, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 4, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 16, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 8, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 8, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 8, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 8, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 64, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 64, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_predictor(dst, stride, 64, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_predictor(dst, stride, 8, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 16, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 32, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 32, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 32, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 32, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 16, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 16, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 16, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 16, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 8, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 4, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 4, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 4, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 64, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 64, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 16, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 16, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 16, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 16, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 16, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 32, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 32, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 32, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 32, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 4, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 4, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 4, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 64, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 64, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 64, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 8, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 8, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 8, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 64, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 8, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 8, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_v_predictor(dst, stride, 8, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_v_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_v_predictor(dst, stride, 8, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 16, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 4, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 16, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 16, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 16, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 16, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 32, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 32, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 32, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 32, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 4, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 4, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 64, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 64, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 64, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 8, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 8, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 16, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 8, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    smooth_h_predictor(dst, stride, 8, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 8, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 8, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 16, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 16, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 16, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 16, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 32, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 32, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 32, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 32, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 4, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 4, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 4, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 64, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 64, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 64, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 8, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_smooth_h_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_smooth_h_predictor(dst, stride, 8, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 8, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 8, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 4, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 4, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 16, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 16, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 4, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 32, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 32, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 8, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 32, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 32, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 16, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 16, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 16, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 16, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 64, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 16, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 64, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 16, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 16, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 8, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 16, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 32, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 32, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 32, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 32, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 4, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 4, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 4, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 64, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 64, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    paeth_predictor(dst, stride, 64, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 64, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 8, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 8, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 8, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_paeth_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_paeth_predictor(dst, stride, 8, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 8, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 16, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 16, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 16, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 16, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 8, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 8, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 8, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 8, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 64, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 64, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 64, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 4, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 4, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 4, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 32, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 32, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 32, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 32, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 16, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 16, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 16, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 16, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 16, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 8, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 8, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 8, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 64, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_128_predictor(dst, stride, 16, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 64, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 64, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 4, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 4, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 4, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 32, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 32, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 32, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_128_predictor(dst, stride, 32, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 64, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 32, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 32, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 32, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 32, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 32, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 4, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 16, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 16, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 4, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 4, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 64, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 64, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 64, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 8, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 8, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 8, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 8, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 16, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 16, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 16, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 16, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 16, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 16, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 16, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 32, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 32, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_left_predictor(dst, stride, 16, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 8, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 8, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 8, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 8, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 64, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 64, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 32, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 4, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 4, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_left_predictor(dst, stride, 4, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 32, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_64x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 64, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 8, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 32, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 32, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 16, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 16, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 16, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 8, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 16, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 8, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 8, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 32, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_8x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 8, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 64, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 64, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_4x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 4, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 16, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 64, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 16, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 16, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 16, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 16, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 32, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 32, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_16x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 16, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 32, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 32, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 4, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_4x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_top_predictor(dst, stride, 4, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_4x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 4, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 4, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_4x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 4, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_64x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 64, 16, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 8, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 64, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 8, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_top_predictor(dst, stride, 8, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x32_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor(dst, stride, 32, 32, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_16x16_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor(dst, stride, 16, 16, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x32_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor(dst, stride, 32, 32, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x8_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor(dst, stride, 8, 8, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_64x64_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor(dst, stride, 64, 64, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_4x4_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor(dst, stride, 4, 4, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x64_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor(dst, stride, 64, 64, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_dc_predictor_8x8_c(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    dc_predictor(dst, stride, 8, 8, above, left);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_4x4_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor(dst, stride, 4, 4, above, left, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x16_c(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    bd: i32,
) {
    highbd_dc_predictor(dst, stride, 16, 16, above, left, bd);
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_aom_memset16"
)]
pub unsafe extern "C-unwind" fn port_aom_inline_aom_memset16(
    dest: *mut core::ffi::c_void,
    val: i32,
    length: usize,
) -> *mut core::ffi::c_void {
    aom_memset16(dest, val, length)
}
