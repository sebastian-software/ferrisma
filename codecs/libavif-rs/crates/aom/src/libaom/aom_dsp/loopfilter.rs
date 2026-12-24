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

// Ported from upstream/aom/aom_dsp/loopfilter.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use libc::abs;

#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
extern "C-unwind" fn signed_char_clamp(t: i32) -> i8 {
    return clamp(t, -128, 127) as i8;
}
#[inline]
extern "C-unwind" fn signed_char_clamp_high(t: i32, bd: i32) -> i16 {
    match bd {
        10 => {
            return clamp(t, -128 * 4, 128 * 4 - 1) as i16;
        }
        12 => {
            return clamp(t, -128 * 16, 128 * 16 - 1) as i16;
        }
        8 | _ => {
            return clamp(t, -128, 128 - 1) as i16;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn filter_mask2(
    limit: u8,
    blimit: u8,
    p1: u8,
    p0: u8,
    q0: u8,
    q1: u8,
) -> i8 {
    let mut mask: i8 = 0 as i8;
    mask = (mask as i32 | (abs(p1 as i32 - p0 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q1 as i32 - q0 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32
        | (abs(p0 as i32 - q0 as i32) * 2 + abs(p1 as i32 - q1 as i32) / 2 > blimit as i32) as i32
            * -1) as i8;
    return !(mask as i32) as i8;
}
#[inline]
unsafe extern "C-unwind" fn filter_mask(
    limit: u8,
    blimit: u8,
    p3: u8,
    p2: u8,
    p1: u8,
    p0: u8,
    q0: u8,
    q1: u8,
    q2: u8,
    q3: u8,
) -> i8 {
    let mut mask: i8 = 0 as i8;
    mask = (mask as i32 | (abs(p3 as i32 - p2 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p2 as i32 - p1 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p1 as i32 - p0 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q1 as i32 - q0 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q2 as i32 - q1 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q3 as i32 - q2 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32
        | (abs(p0 as i32 - q0 as i32) * 2 + abs(p1 as i32 - q1 as i32) / 2 > blimit as i32) as i32
            * -1) as i8;
    return !(mask as i32) as i8;
}
#[inline]
unsafe extern "C-unwind" fn filter_mask3_chroma(
    limit: u8,
    blimit: u8,
    p2: u8,
    p1: u8,
    p0: u8,
    q0: u8,
    q1: u8,
    q2: u8,
) -> i8 {
    let mut mask: i8 = 0 as i8;
    mask = (mask as i32 | (abs(p2 as i32 - p1 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p1 as i32 - p0 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q1 as i32 - q0 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q2 as i32 - q1 as i32) > limit as i32) as i32 * -1) as i8;
    mask = (mask as i32
        | (abs(p0 as i32 - q0 as i32) * 2 + abs(p1 as i32 - q1 as i32) / 2 > blimit as i32) as i32
            * -1) as i8;
    return !(mask as i32) as i8;
}
#[inline]
unsafe extern "C-unwind" fn flat_mask3_chroma(
    thresh: u8,
    p2: u8,
    p1: u8,
    p0: u8,
    q0: u8,
    q1: u8,
    q2: u8,
) -> i8 {
    let mut mask: i8 = 0 as i8;
    mask = (mask as i32 | (abs(p1 as i32 - p0 as i32) > thresh as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q1 as i32 - q0 as i32) > thresh as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p2 as i32 - p0 as i32) > thresh as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q2 as i32 - q0 as i32) > thresh as i32) as i32 * -1) as i8;
    return !(mask as i32) as i8;
}
#[inline]
unsafe extern "C-unwind" fn flat_mask4(
    thresh: u8,
    p3: u8,
    p2: u8,
    p1: u8,
    p0: u8,
    q0: u8,
    q1: u8,
    q2: u8,
    q3: u8,
) -> i8 {
    let mut mask: i8 = 0 as i8;
    mask = (mask as i32 | (abs(p1 as i32 - p0 as i32) > thresh as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q1 as i32 - q0 as i32) > thresh as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p2 as i32 - p0 as i32) > thresh as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q2 as i32 - q0 as i32) > thresh as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p3 as i32 - p0 as i32) > thresh as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q3 as i32 - q0 as i32) > thresh as i32) as i32 * -1) as i8;
    return !(mask as i32) as i8;
}
#[inline]
unsafe extern "C-unwind" fn hev_mask(thresh: u8, p1: u8, p0: u8, q0: u8, q1: u8) -> i8 {
    let mut hev: i8 = 0 as i8;
    hev = (hev as i32 | (abs(p1 as i32 - p0 as i32) > thresh as i32) as i32 * -1) as i8;
    hev = (hev as i32 | (abs(q1 as i32 - q0 as i32) > thresh as i32) as i32 * -1) as i8;
    return hev;
}
#[inline]
unsafe extern "C-unwind" fn filter4(
    mask: i8,
    thresh: u8,
    op1: *mut u8,
    op0: *mut u8,
    oq0: *mut u8,
    oq1: *mut u8,
) {
    let mut filter1: i8 = 0;
    let mut filter2: i8 = 0;
    let ps1: i8 = (*op1 as i32 ^ 0x80) as i8;
    let ps0: i8 = (*op0 as i32 ^ 0x80) as i8;
    let qs0: i8 = (*oq0 as i32 ^ 0x80) as i8;
    let qs1: i8 = (*oq1 as i32 ^ 0x80) as i8;
    let hev: i8 = hev_mask(thresh, *op1, *op0, *oq0, *oq1) as i8;
    let mut filter: i8 = (signed_char_clamp(ps1 as i32 - qs1 as i32) as i32 & hev as i32) as i8;
    filter = (signed_char_clamp(filter as i32 + 3 * (qs0 as i32 - ps0 as i32)) as i32 & mask as i32)
        as i8;
    filter1 = (signed_char_clamp(filter as i32 + 4) as i32 >> 3) as i8;
    filter2 = (signed_char_clamp(filter as i32 + 3) as i32 >> 3) as i8;
    *oq0 = (signed_char_clamp(qs0 as i32 - filter1 as i32) as i32 ^ 0x80) as u8;
    *op0 = (signed_char_clamp(ps0 as i32 + filter2 as i32) as i32 ^ 0x80) as u8;
    filter = (filter1 as i32 + (1 << 1 >> 1) >> 1 & !(hev as i32)) as i8;
    *oq1 = (signed_char_clamp(qs1 as i32 - filter as i32) as i32 ^ 0x80) as u8;
    *op1 = (signed_char_clamp(ps1 as i32 + filter as i32) as i32 ^ 0x80) as u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_4_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_4_c(
    mut s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p1: u8 = *s.offset((-2 * p) as isize);
        let p0: u8 = *s.offset(-p as isize);
        let q0: u8 = *s.offset((0 * p) as isize);
        let q1: u8 = *s.offset((1 * p) as isize);
        let mask: i8 = filter_mask2(*limit, *blimit, p1, p0, q0, q1) as i8;
        filter4(
            mask,
            *thresh,
            s.offset(-((2 * p) as isize)),
            s.offset(-((1 * p) as isize)),
            s,
            s.offset((1 * p) as isize),
        );
        s = s.offset(1);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_4_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_4_dual_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_horizontal_4_c(s, p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_4_c(s.offset(4), p, blimit1, limit1, thresh1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_4_quad_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_4_quad_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    aom_lpf_horizontal_4_c(s, p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_4_c(s.offset(4), p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_4_c(s.offset(8), p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_4_c(s.offset(12), p, blimit0, limit0, thresh0);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_vertical_4_c")]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_4_c(
    mut s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p1: u8 = *s.offset(-2 as isize);
        let p0: u8 = *s.offset(-1 as isize);
        let q0: u8 = *s.offset(0);
        let q1: u8 = *s.offset(1);
        let mask: i8 = filter_mask2(*limit, *blimit, p1, p0, q0, q1) as i8;
        filter4(
            mask,
            *thresh,
            s.offset(-(2 as isize)),
            s.offset(-(1 as isize)),
            s,
            s.offset(1),
        );
        s = s.offset(pitch as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_4_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_4_dual_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_vertical_4_c(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_vertical_4_c(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_4_quad_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_4_quad_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    aom_lpf_vertical_4_c(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_vertical_4_c(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
    );
    aom_lpf_vertical_4_c(
        s.offset((8 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
    );
    aom_lpf_vertical_4_c(
        s.offset((12 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
    );
}
#[inline]
unsafe extern "C-unwind" fn filter6(
    mask: i8,
    thresh: u8,
    flat: i8,
    op2: *mut u8,
    op1: *mut u8,
    op0: *mut u8,
    oq0: *mut u8,
    oq1: *mut u8,
    oq2: *mut u8,
) {
    if flat as i32 != 0 && mask as i32 != 0 {
        let p2: u8 = *op2;
        let p1: u8 = *op1;
        let p0: u8 = *op0;
        let q0: u8 = *oq0;
        let q1: u8 = *oq1;
        let q2: u8 = *oq2;
        *op1 =
            (p2 as i32 * 3 + p1 as i32 * 2 + p0 as i32 * 2 + q0 as i32 + (1 << 3 >> 1) >> 3) as u8;
        *op0 =
            (p2 as i32 + p1 as i32 * 2 + p0 as i32 * 2 + q0 as i32 * 2 + q1 as i32 + (1 << 3 >> 1)
                >> 3) as u8;
        *oq0 =
            (p1 as i32 + p0 as i32 * 2 + q0 as i32 * 2 + q1 as i32 * 2 + q2 as i32 + (1 << 3 >> 1)
                >> 3) as u8;
        *oq1 =
            (p0 as i32 + q0 as i32 * 2 + q1 as i32 * 2 + q2 as i32 * 3 + (1 << 3 >> 1) >> 3) as u8;
    } else {
        filter4(mask, thresh, op1, op0, oq0, oq1);
    };
}
#[inline]
unsafe extern "C-unwind" fn filter8(
    mask: i8,
    thresh: u8,
    flat: i8,
    op3: *mut u8,
    op2: *mut u8,
    op1: *mut u8,
    op0: *mut u8,
    oq0: *mut u8,
    oq1: *mut u8,
    oq2: *mut u8,
    oq3: *mut u8,
) {
    if flat as i32 != 0 && mask as i32 != 0 {
        let p3: u8 = *op3;
        let p2: u8 = *op2;
        let p1: u8 = *op1;
        let p0: u8 = *op0;
        let q0: u8 = *oq0;
        let q1: u8 = *oq1;
        let q2: u8 = *oq2;
        let q3: u8 = *oq3;
        *op2 = (p3 as i32
            + p3 as i32
            + p3 as i32
            + 2 * p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + (1 << 3 >> 1)
            >> 3) as u8;
        *op1 = (p3 as i32
            + p3 as i32
            + p2 as i32
            + 2 * p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + (1 << 3 >> 1)
            >> 3) as u8;
        *op0 = (p3 as i32
            + p2 as i32
            + p1 as i32
            + 2 * p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + (1 << 3 >> 1)
            >> 3) as u8;
        *oq0 = (p2 as i32
            + p1 as i32
            + p0 as i32
            + 2 * q0 as i32
            + q1 as i32
            + q2 as i32
            + q3 as i32
            + (1 << 3 >> 1)
            >> 3) as u8;
        *oq1 = (p1 as i32
            + p0 as i32
            + q0 as i32
            + 2 * q1 as i32
            + q2 as i32
            + q3 as i32
            + q3 as i32
            + (1 << 3 >> 1)
            >> 3) as u8;
        *oq2 = (p0 as i32
            + q0 as i32
            + q1 as i32
            + 2 * q2 as i32
            + q3 as i32
            + q3 as i32
            + q3 as i32
            + (1 << 3 >> 1)
            >> 3) as u8;
    } else {
        filter4(mask, thresh, op1, op0, oq0, oq1);
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_6_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_6_c(
    mut s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p2: u8 = *s.offset((-3 * p) as isize);
        let p1: u8 = *s.offset((-2 * p) as isize);
        let p0: u8 = *s.offset(-p as isize);
        let q0: u8 = *s.offset((0 * p) as isize);
        let q1: u8 = *s.offset((1 * p) as isize);
        let q2: u8 = *s.offset((2 * p) as isize);
        let mask: i8 = filter_mask3_chroma(*limit, *blimit, p2, p1, p0, q0, q1, q2) as i8;
        let flat: i8 = flat_mask3_chroma(1 as u8, p2, p1, p0, q0, q1, q2) as i8;
        filter6(
            mask,
            *thresh,
            flat,
            s.offset(-((3 * p) as isize)),
            s.offset(-((2 * p) as isize)),
            s.offset(-((1 * p) as isize)),
            s,
            s.offset((1 * p) as isize),
            s.offset((2 * p) as isize),
        );
        s = s.offset(1);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_6_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_6_dual_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_horizontal_6_c(s, p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_6_c(s.offset(4), p, blimit1, limit1, thresh1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_6_quad_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_6_quad_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    aom_lpf_horizontal_6_c(s, p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_6_c(s.offset(4), p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_6_c(s.offset(8), p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_6_c(s.offset(12), p, blimit0, limit0, thresh0);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_8_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_8_c(
    mut s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p3: u8 = *s.offset((-4 * p) as isize);
        let p2: u8 = *s.offset((-3 * p) as isize);
        let p1: u8 = *s.offset((-2 * p) as isize);
        let p0: u8 = *s.offset(-p as isize);
        let q0: u8 = *s.offset((0 * p) as isize);
        let q1: u8 = *s.offset((1 * p) as isize);
        let q2: u8 = *s.offset((2 * p) as isize);
        let q3: u8 = *s.offset((3 * p) as isize);
        let mask: i8 = filter_mask(*limit, *blimit, p3, p2, p1, p0, q0, q1, q2, q3) as i8;
        let flat: i8 = flat_mask4(1 as u8, p3, p2, p1, p0, q0, q1, q2, q3) as i8;
        filter8(
            mask,
            *thresh,
            flat,
            s.offset(-((4 * p) as isize)),
            s.offset(-((3 * p) as isize)),
            s.offset(-((2 * p) as isize)),
            s.offset(-((1 * p) as isize)),
            s,
            s.offset((1 * p) as isize),
            s.offset((2 * p) as isize),
            s.offset((3 * p) as isize),
        );
        s = s.offset(1);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_8_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_8_dual_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_horizontal_8_c(s, p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_8_c(s.offset(4), p, blimit1, limit1, thresh1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_8_quad_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_8_quad_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    aom_lpf_horizontal_8_c(s, p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_8_c(s.offset(4), p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_8_c(s.offset(8), p, blimit0, limit0, thresh0);
    aom_lpf_horizontal_8_c(s.offset(12), p, blimit0, limit0, thresh0);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_vertical_6_c")]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_6_c(
    mut s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p2: u8 = *s.offset(-3 as isize);
        let p1: u8 = *s.offset(-2 as isize);
        let p0: u8 = *s.offset(-1 as isize);
        let q0: u8 = *s.offset(0);
        let q1: u8 = *s.offset(1);
        let q2: u8 = *s.offset(2);
        let mask: i8 = filter_mask3_chroma(*limit, *blimit, p2, p1, p0, q0, q1, q2) as i8;
        let flat: i8 = flat_mask3_chroma(1 as u8, p2, p1, p0, q0, q1, q2) as i8;
        filter6(
            mask,
            *thresh,
            flat,
            s.offset(-(3 as isize)),
            s.offset(-(2 as isize)),
            s.offset(-(1 as isize)),
            s,
            s.offset(1),
            s.offset(2),
        );
        s = s.offset(pitch as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_6_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_6_dual_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_vertical_6_c(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_vertical_6_c(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_6_quad_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_6_quad_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    aom_lpf_vertical_6_c(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_vertical_6_c(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
    );
    aom_lpf_vertical_6_c(
        s.offset((8 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
    );
    aom_lpf_vertical_6_c(
        s.offset((12 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_vertical_8_c")]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_8_c(
    mut s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p3: u8 = *s.offset(-4 as isize);
        let p2: u8 = *s.offset(-3 as isize);
        let p1: u8 = *s.offset(-2 as isize);
        let p0: u8 = *s.offset(-1 as isize);
        let q0: u8 = *s.offset(0);
        let q1: u8 = *s.offset(1);
        let q2: u8 = *s.offset(2);
        let q3: u8 = *s.offset(3);
        let mask: i8 = filter_mask(*limit, *blimit, p3, p2, p1, p0, q0, q1, q2, q3) as i8;
        let flat: i8 = flat_mask4(1 as u8, p3, p2, p1, p0, q0, q1, q2, q3) as i8;
        filter8(
            mask,
            *thresh,
            flat,
            s.offset(-(4 as isize)),
            s.offset(-(3 as isize)),
            s.offset(-(2 as isize)),
            s.offset(-(1 as isize)),
            s,
            s.offset(1),
            s.offset(2),
            s.offset(3),
        );
        s = s.offset(pitch as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_8_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_8_dual_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_vertical_8_c(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_vertical_8_c(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_8_quad_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_8_quad_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    aom_lpf_vertical_8_c(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_vertical_8_c(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
    );
    aom_lpf_vertical_8_c(
        s.offset((8 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
    );
    aom_lpf_vertical_8_c(
        s.offset((12 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
    );
}
#[inline]
unsafe extern "C-unwind" fn filter14(
    mask: i8,
    thresh: u8,
    flat: i8,
    flat2: i8,
    op6: *mut u8,
    op5: *mut u8,
    op4: *mut u8,
    op3: *mut u8,
    op2: *mut u8,
    op1: *mut u8,
    op0: *mut u8,
    oq0: *mut u8,
    oq1: *mut u8,
    oq2: *mut u8,
    oq3: *mut u8,
    oq4: *mut u8,
    oq5: *mut u8,
    oq6: *mut u8,
) {
    if flat2 as i32 != 0 && flat as i32 != 0 && mask as i32 != 0 {
        let p6: u8 = *op6;
        let p5: u8 = *op5;
        let p4: u8 = *op4;
        let p3: u8 = *op3;
        let p2: u8 = *op2;
        let p1: u8 = *op1;
        let p0: u8 = *op0;
        let q0: u8 = *oq0;
        let q1: u8 = *oq1;
        let q2: u8 = *oq2;
        let q3: u8 = *oq3;
        let q4: u8 = *oq4;
        let q5: u8 = *oq5;
        let q6: u8 = *oq6;
        *op5 = (p6 as i32 * 7
            + p5 as i32 * 2
            + p4 as i32 * 2
            + p3 as i32
            + p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + (1 << 4 >> 1)
            >> 4) as u8;
        *op4 = (p6 as i32 * 5
            + p5 as i32 * 2
            + p4 as i32 * 2
            + p3 as i32 * 2
            + p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + (1 << 4 >> 1)
            >> 4) as u8;
        *op3 = (p6 as i32 * 4
            + p5 as i32
            + p4 as i32 * 2
            + p3 as i32 * 2
            + p2 as i32 * 2
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + (1 << 4 >> 1)
            >> 4) as u8;
        *op2 = (p6 as i32 * 3
            + p5 as i32
            + p4 as i32
            + p3 as i32 * 2
            + p2 as i32 * 2
            + p1 as i32 * 2
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + q3 as i32
            + (1 << 4 >> 1)
            >> 4) as u8;
        *op1 = (p6 as i32 * 2
            + p5 as i32
            + p4 as i32
            + p3 as i32
            + p2 as i32 * 2
            + p1 as i32 * 2
            + p0 as i32 * 2
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + q3 as i32
            + q4 as i32
            + (1 << 4 >> 1)
            >> 4) as u8;
        *op0 = (p6 as i32
            + p5 as i32
            + p4 as i32
            + p3 as i32
            + p2 as i32
            + p1 as i32 * 2
            + p0 as i32 * 2
            + q0 as i32 * 2
            + q1 as i32
            + q2 as i32
            + q3 as i32
            + q4 as i32
            + q5 as i32
            + (1 << 4 >> 1)
            >> 4) as u8;
        *oq0 = (p5 as i32
            + p4 as i32
            + p3 as i32
            + p2 as i32
            + p1 as i32
            + p0 as i32 * 2
            + q0 as i32 * 2
            + q1 as i32 * 2
            + q2 as i32
            + q3 as i32
            + q4 as i32
            + q5 as i32
            + q6 as i32
            + (1 << 4 >> 1)
            >> 4) as u8;
        *oq1 = (p4 as i32
            + p3 as i32
            + p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32 * 2
            + q1 as i32 * 2
            + q2 as i32 * 2
            + q3 as i32
            + q4 as i32
            + q5 as i32
            + q6 as i32 * 2
            + (1 << 4 >> 1)
            >> 4) as u8;
        *oq2 = (p3 as i32
            + p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32 * 2
            + q2 as i32 * 2
            + q3 as i32 * 2
            + q4 as i32
            + q5 as i32
            + q6 as i32 * 3
            + (1 << 4 >> 1)
            >> 4) as u8;
        *oq3 = (p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32 * 2
            + q3 as i32 * 2
            + q4 as i32 * 2
            + q5 as i32
            + q6 as i32 * 4
            + (1 << 4 >> 1)
            >> 4) as u8;
        *oq4 = (p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + q3 as i32 * 2
            + q4 as i32 * 2
            + q5 as i32 * 2
            + q6 as i32 * 5
            + (1 << 4 >> 1)
            >> 4) as u8;
        *oq5 = (p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + q3 as i32
            + q4 as i32 * 2
            + q5 as i32 * 2
            + q6 as i32 * 7
            + (1 << 4 >> 1)
            >> 4) as u8;
    } else {
        filter8(mask, thresh, flat, op3, op2, op1, op0, oq0, oq1, oq2, oq3);
    };
}
unsafe extern "C-unwind" fn mb_lpf_horizontal_edge_w(
    mut s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    count: i32,
) {
    let mut i: i32 = 0;
    let step: i32 = 4;
    i = 0;
    while i < step * count {
        let p6: u8 = *s.offset((-7 * p) as isize);
        let p5: u8 = *s.offset((-6 * p) as isize);
        let p4: u8 = *s.offset((-5 * p) as isize);
        let p3: u8 = *s.offset((-4 * p) as isize);
        let p2: u8 = *s.offset((-3 * p) as isize);
        let p1: u8 = *s.offset((-2 * p) as isize);
        let p0: u8 = *s.offset(-p as isize);
        let q0: u8 = *s.offset((0 * p) as isize);
        let q1: u8 = *s.offset((1 * p) as isize);
        let q2: u8 = *s.offset((2 * p) as isize);
        let q3: u8 = *s.offset((3 * p) as isize);
        let q4: u8 = *s.offset((4 * p) as isize);
        let q5: u8 = *s.offset((5 * p) as isize);
        let q6: u8 = *s.offset((6 * p) as isize);
        let mask: i8 = filter_mask(*limit, *blimit, p3, p2, p1, p0, q0, q1, q2, q3) as i8;
        let flat: i8 = flat_mask4(1 as u8, p3, p2, p1, p0, q0, q1, q2, q3) as i8;
        let flat2: i8 = flat_mask4(1 as u8, p6, p5, p4, p0, q0, q4, q5, q6) as i8;
        filter14(
            mask,
            *thresh,
            flat,
            flat2,
            s.offset(-((7 * p) as isize)),
            s.offset(-((6 * p) as isize)),
            s.offset(-((5 * p) as isize)),
            s.offset(-((4 * p) as isize)),
            s.offset(-((3 * p) as isize)),
            s.offset(-((2 * p) as isize)),
            s.offset(-((1 * p) as isize)),
            s,
            s.offset((1 * p) as isize),
            s.offset((2 * p) as isize),
            s.offset((3 * p) as isize),
            s.offset((4 * p) as isize),
            s.offset((5 * p) as isize),
            s.offset((6 * p) as isize),
        );
        s = s.offset(1);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_14_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_14_c(
    s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    mb_lpf_horizontal_edge_w(s, p, blimit, limit, thresh, 1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_14_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_14_dual_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    mb_lpf_horizontal_edge_w(s, p, blimit0, limit0, thresh0, 1);
    mb_lpf_horizontal_edge_w(s.offset(4), p, blimit1, limit1, thresh1, 1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_14_quad_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_14_quad_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    mb_lpf_horizontal_edge_w(s, p, blimit0, limit0, thresh0, 1);
    mb_lpf_horizontal_edge_w(s.offset(4), p, blimit0, limit0, thresh0, 1);
    mb_lpf_horizontal_edge_w(s.offset(8), p, blimit0, limit0, thresh0, 1);
    mb_lpf_horizontal_edge_w(s.offset(12), p, blimit0, limit0, thresh0, 1);
}
unsafe extern "C-unwind" fn mb_lpf_vertical_edge_w(
    mut s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    count: i32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < count {
        let p6: u8 = *s.offset(-7 as isize);
        let p5: u8 = *s.offset(-6 as isize);
        let p4: u8 = *s.offset(-5 as isize);
        let p3: u8 = *s.offset(-4 as isize);
        let p2: u8 = *s.offset(-3 as isize);
        let p1: u8 = *s.offset(-2 as isize);
        let p0: u8 = *s.offset(-1 as isize);
        let q0: u8 = *s.offset(0);
        let q1: u8 = *s.offset(1);
        let q2: u8 = *s.offset(2);
        let q3: u8 = *s.offset(3);
        let q4: u8 = *s.offset(4);
        let q5: u8 = *s.offset(5);
        let q6: u8 = *s.offset(6);
        let mask: i8 = filter_mask(*limit, *blimit, p3, p2, p1, p0, q0, q1, q2, q3) as i8;
        let flat: i8 = flat_mask4(1 as u8, p3, p2, p1, p0, q0, q1, q2, q3) as i8;
        let flat2: i8 = flat_mask4(1 as u8, p6, p5, p4, p0, q0, q4, q5, q6) as i8;
        filter14(
            mask,
            *thresh,
            flat,
            flat2,
            s.offset(-(7 as isize)),
            s.offset(-(6 as isize)),
            s.offset(-(5 as isize)),
            s.offset(-(4 as isize)),
            s.offset(-(3 as isize)),
            s.offset(-(2 as isize)),
            s.offset(-(1 as isize)),
            s,
            s.offset(1),
            s.offset(2),
            s.offset(3),
            s.offset(4),
            s.offset(5),
            s.offset(6),
        );
        s = s.offset(p as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_vertical_14_c")]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_14_c(
    s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    mb_lpf_vertical_edge_w(s, p, blimit, limit, thresh, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_14_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_14_dual_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    mb_lpf_vertical_edge_w(s, pitch, blimit0, limit0, thresh0, 4);
    mb_lpf_vertical_edge_w(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
        4,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_14_quad_c"
)]
pub unsafe extern "C-unwind" fn aom_lpf_vertical_14_quad_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    mb_lpf_vertical_edge_w(s, pitch, blimit0, limit0, thresh0, 4);
    mb_lpf_vertical_edge_w(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
        4,
    );
    mb_lpf_vertical_edge_w(
        s.offset((8 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
        4,
    );
    mb_lpf_vertical_edge_w(
        s.offset((12 * pitch) as isize),
        pitch,
        blimit0,
        limit0,
        thresh0,
        4,
    );
}
#[inline]
unsafe extern "C-unwind" fn highbd_filter_mask2(
    limit: u8,
    blimit: u8,
    p1: u16,
    p0: u16,
    q0: u16,
    q1: u16,
    bd: i32,
) -> i8 {
    let mut mask: i8 = 0 as i8;
    let limit16: i16 = ((limit as u16 as i32) << bd - 8) as i16;
    let blimit16: i16 = ((blimit as u16 as i32) << bd - 8) as i16;
    mask = (mask as i32 | (abs(p1 as i32 - p0 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q1 as i32 - q0 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32
        | (abs(p0 as i32 - q0 as i32) * 2 + abs(p1 as i32 - q1 as i32) / 2 > blimit16 as i32)
            as i32
            * -1) as i8;
    return !(mask as i32) as i8;
}
#[inline]
unsafe extern "C-unwind" fn highbd_filter_mask(
    limit: u8,
    blimit: u8,
    p3: u16,
    p2: u16,
    p1: u16,
    p0: u16,
    q0: u16,
    q1: u16,
    q2: u16,
    q3: u16,
    bd: i32,
) -> i8 {
    let mut mask: i8 = 0 as i8;
    let limit16: i16 = ((limit as u16 as i32) << bd - 8) as i16;
    let blimit16: i16 = ((blimit as u16 as i32) << bd - 8) as i16;
    mask = (mask as i32 | (abs(p3 as i32 - p2 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p2 as i32 - p1 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p1 as i32 - p0 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q1 as i32 - q0 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q2 as i32 - q1 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q3 as i32 - q2 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32
        | (abs(p0 as i32 - q0 as i32) * 2 + abs(p1 as i32 - q1 as i32) / 2 > blimit16 as i32)
            as i32
            * -1) as i8;
    return !(mask as i32) as i8;
}
#[inline]
unsafe extern "C-unwind" fn highbd_filter_mask3_chroma(
    limit: u8,
    blimit: u8,
    p2: u16,
    p1: u16,
    p0: u16,
    q0: u16,
    q1: u16,
    q2: u16,
    bd: i32,
) -> i8 {
    let mut mask: i8 = 0 as i8;
    let limit16: i16 = ((limit as u16 as i32) << bd - 8) as i16;
    let blimit16: i16 = ((blimit as u16 as i32) << bd - 8) as i16;
    mask = (mask as i32 | (abs(p2 as i32 - p1 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p1 as i32 - p0 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q1 as i32 - q0 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q2 as i32 - q1 as i32) > limit16 as i32) as i32 * -1) as i8;
    mask = (mask as i32
        | (abs(p0 as i32 - q0 as i32) * 2 + abs(p1 as i32 - q1 as i32) / 2 > blimit16 as i32)
            as i32
            * -1) as i8;
    return !(mask as i32) as i8;
}
#[inline]
unsafe extern "C-unwind" fn highbd_flat_mask3_chroma(
    thresh: u8,
    p2: u16,
    p1: u16,
    p0: u16,
    q0: u16,
    q1: u16,
    q2: u16,
    bd: i32,
) -> i8 {
    let mut mask: i8 = 0 as i8;
    let thresh16: i16 = ((thresh as u16 as i32) << bd - 8) as i16;
    mask = (mask as i32 | (abs(p1 as i32 - p0 as i32) > thresh16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q1 as i32 - q0 as i32) > thresh16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p2 as i32 - p0 as i32) > thresh16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q2 as i32 - q0 as i32) > thresh16 as i32) as i32 * -1) as i8;
    return !(mask as i32) as i8;
}
#[inline]
unsafe extern "C-unwind" fn highbd_flat_mask4(
    thresh: u8,
    p3: u16,
    p2: u16,
    p1: u16,
    p0: u16,
    q0: u16,
    q1: u16,
    q2: u16,
    q3: u16,
    bd: i32,
) -> i8 {
    let mut mask: i8 = 0 as i8;
    let thresh16: i16 = ((thresh as u16 as i32) << bd - 8) as i16;
    mask = (mask as i32 | (abs(p1 as i32 - p0 as i32) > thresh16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q1 as i32 - q0 as i32) > thresh16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p2 as i32 - p0 as i32) > thresh16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q2 as i32 - q0 as i32) > thresh16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(p3 as i32 - p0 as i32) > thresh16 as i32) as i32 * -1) as i8;
    mask = (mask as i32 | (abs(q3 as i32 - q0 as i32) > thresh16 as i32) as i32 * -1) as i8;
    return !(mask as i32) as i8;
}
#[inline]
unsafe extern "C-unwind" fn highbd_hev_mask(
    thresh: u8,
    p1: u16,
    p0: u16,
    q0: u16,
    q1: u16,
    bd: i32,
) -> i16 {
    let mut hev: i16 = 0 as i16;
    let thresh16: i16 = ((thresh as u16 as i32) << bd - 8) as i16;
    hev = (hev as i32 | (abs(p1 as i32 - p0 as i32) > thresh16 as i32) as i32 * -1) as i16;
    hev = (hev as i32 | (abs(q1 as i32 - q0 as i32) > thresh16 as i32) as i32 * -1) as i16;
    return hev;
}
#[inline]
unsafe extern "C-unwind" fn highbd_filter4(
    mask: i8,
    thresh: u8,
    op1: *mut u16,
    op0: *mut u16,
    oq0: *mut u16,
    oq1: *mut u16,
    bd: i32,
) {
    let mut filter1: i16 = 0;
    let mut filter2: i16 = 0;
    let shift: i32 = bd - 8;
    let ps1: i16 = (*op1 as i16 as i32 - (0x80 << shift)) as i16;
    let ps0: i16 = (*op0 as i16 as i32 - (0x80 << shift)) as i16;
    let qs0: i16 = (*oq0 as i16 as i32 - (0x80 << shift)) as i16;
    let qs1: i16 = (*oq1 as i16 as i32 - (0x80 << shift)) as i16;
    let hev: i16 = highbd_hev_mask(thresh, *op1, *op0, *oq0, *oq1, bd) as i16;
    let mut filter: i16 =
        (signed_char_clamp_high(ps1 as i32 - qs1 as i32, bd) as i32 & hev as i32) as i16;
    filter = (signed_char_clamp_high(filter as i32 + 3 * (qs0 as i32 - ps0 as i32), bd) as i32
        & mask as i32) as i16;
    filter1 = (signed_char_clamp_high(filter as i32 + 4, bd) as i32 >> 3) as i16;
    filter2 = (signed_char_clamp_high(filter as i32 + 3, bd) as i32 >> 3) as i16;
    *oq0 =
        (signed_char_clamp_high(qs0 as i32 - filter1 as i32, bd) as i32 + (0x80 << shift)) as u16;
    *op0 =
        (signed_char_clamp_high(ps0 as i32 + filter2 as i32, bd) as i32 + (0x80 << shift)) as u16;
    filter = (filter1 as i32 + (1 << 1 >> 1) >> 1 & !(hev as i32)) as i16;
    *oq1 = (signed_char_clamp_high(qs1 as i32 - filter as i32, bd) as i32 + (0x80 << shift)) as u16;
    *op1 = (signed_char_clamp_high(ps1 as i32 + filter as i32, bd) as i32 + (0x80 << shift)) as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_4_c(
    mut s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p1: u16 = *s.offset((-2 * p) as isize);
        let p0: u16 = *s.offset(-p as isize);
        let q0: u16 = *s.offset((0 * p) as isize);
        let q1: u16 = *s.offset((1 * p) as isize);
        let mask: i8 = highbd_filter_mask2(*limit, *blimit, p1, p0, q0, q1, bd) as i8;
        highbd_filter4(
            mask,
            *thresh,
            s.offset(-((2 * p) as isize)),
            s.offset(-((1 * p) as isize)),
            s,
            s.offset((1 * p) as isize),
            bd,
        );
        s = s.offset(1);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_4_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_4_dual_c(
    s: *mut u16,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_horizontal_4_c(s, p, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_horizontal_4_c(s.offset(4), p, blimit1, limit1, thresh1, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_4_c(
    mut s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p1: u16 = *s.offset(-2 as isize);
        let p0: u16 = *s.offset(-1 as isize);
        let q0: u16 = *s.offset(0);
        let q1: u16 = *s.offset(1);
        let mask: i8 = highbd_filter_mask2(*limit, *blimit, p1, p0, q0, q1, bd) as i8;
        highbd_filter4(
            mask,
            *thresh,
            s.offset(-(2 as isize)),
            s.offset(-(1 as isize)),
            s,
            s.offset(1),
            bd,
        );
        s = s.offset(pitch as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_4_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_4_dual_c(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_vertical_4_c(s, pitch, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_vertical_4_c(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
        bd,
    );
}
#[inline]
unsafe extern "C-unwind" fn highbd_filter6(
    mask: i8,
    thresh: u8,
    flat: i8,
    op2: *mut u16,
    op1: *mut u16,
    op0: *mut u16,
    oq0: *mut u16,
    oq1: *mut u16,
    oq2: *mut u16,
    bd: i32,
) {
    if flat as i32 != 0 && mask as i32 != 0 {
        let p2: u16 = *op2;
        let p1: u16 = *op1;
        let p0: u16 = *op0;
        let q0: u16 = *oq0;
        let q1: u16 = *oq1;
        let q2: u16 = *oq2;
        *op1 =
            (p2 as i32 * 3 + p1 as i32 * 2 + p0 as i32 * 2 + q0 as i32 + (1 << 3 >> 1) >> 3) as u16;
        *op0 =
            (p2 as i32 + p1 as i32 * 2 + p0 as i32 * 2 + q0 as i32 * 2 + q1 as i32 + (1 << 3 >> 1)
                >> 3) as u16;
        *oq0 =
            (p1 as i32 + p0 as i32 * 2 + q0 as i32 * 2 + q1 as i32 * 2 + q2 as i32 + (1 << 3 >> 1)
                >> 3) as u16;
        *oq1 =
            (p0 as i32 + q0 as i32 * 2 + q1 as i32 * 2 + q2 as i32 * 3 + (1 << 3 >> 1) >> 3) as u16;
    } else {
        highbd_filter4(mask, thresh, op1, op0, oq0, oq1, bd);
    };
}
#[inline]
unsafe extern "C-unwind" fn highbd_filter8(
    mask: i8,
    thresh: u8,
    flat: i8,
    op3: *mut u16,
    op2: *mut u16,
    op1: *mut u16,
    op0: *mut u16,
    oq0: *mut u16,
    oq1: *mut u16,
    oq2: *mut u16,
    oq3: *mut u16,
    bd: i32,
) {
    if flat as i32 != 0 && mask as i32 != 0 {
        let p3: u16 = *op3;
        let p2: u16 = *op2;
        let p1: u16 = *op1;
        let p0: u16 = *op0;
        let q0: u16 = *oq0;
        let q1: u16 = *oq1;
        let q2: u16 = *oq2;
        let q3: u16 = *oq3;
        *op2 = (p3 as i32
            + p3 as i32
            + p3 as i32
            + 2 * p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + (1 << 3 >> 1)
            >> 3) as u16;
        *op1 = (p3 as i32
            + p3 as i32
            + p2 as i32
            + 2 * p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + (1 << 3 >> 1)
            >> 3) as u16;
        *op0 = (p3 as i32
            + p2 as i32
            + p1 as i32
            + 2 * p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + (1 << 3 >> 1)
            >> 3) as u16;
        *oq0 = (p2 as i32
            + p1 as i32
            + p0 as i32
            + 2 * q0 as i32
            + q1 as i32
            + q2 as i32
            + q3 as i32
            + (1 << 3 >> 1)
            >> 3) as u16;
        *oq1 = (p1 as i32
            + p0 as i32
            + q0 as i32
            + 2 * q1 as i32
            + q2 as i32
            + q3 as i32
            + q3 as i32
            + (1 << 3 >> 1)
            >> 3) as u16;
        *oq2 = (p0 as i32
            + q0 as i32
            + q1 as i32
            + 2 * q2 as i32
            + q3 as i32
            + q3 as i32
            + q3 as i32
            + (1 << 3 >> 1)
            >> 3) as u16;
    } else {
        highbd_filter4(mask, thresh, op1, op0, oq0, oq1, bd);
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_8_c(
    mut s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p3: u16 = *s.offset((-4 * p) as isize);
        let p2: u16 = *s.offset((-3 * p) as isize);
        let p1: u16 = *s.offset((-2 * p) as isize);
        let p0: u16 = *s.offset(-p as isize);
        let q0: u16 = *s.offset((0 * p) as isize);
        let q1: u16 = *s.offset((1 * p) as isize);
        let q2: u16 = *s.offset((2 * p) as isize);
        let q3: u16 = *s.offset((3 * p) as isize);
        let mask: i8 =
            highbd_filter_mask(*limit, *blimit, p3, p2, p1, p0, q0, q1, q2, q3, bd) as i8;
        let flat: i8 = highbd_flat_mask4(1 as u8, p3, p2, p1, p0, q0, q1, q2, q3, bd) as i8;
        highbd_filter8(
            mask,
            *thresh,
            flat,
            s.offset(-((4 * p) as isize)),
            s.offset(-((3 * p) as isize)),
            s.offset(-((2 * p) as isize)),
            s.offset(-((1 * p) as isize)),
            s,
            s.offset((1 * p) as isize),
            s.offset((2 * p) as isize),
            s.offset((3 * p) as isize),
            bd,
        );
        s = s.offset(1);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_6_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_6_c(
    mut s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p2: u16 = *s.offset((-3 * p) as isize);
        let p1: u16 = *s.offset((-2 * p) as isize);
        let p0: u16 = *s.offset(-p as isize);
        let q0: u16 = *s.offset((0 * p) as isize);
        let q1: u16 = *s.offset((1 * p) as isize);
        let q2: u16 = *s.offset((2 * p) as isize);
        let mask: i8 =
            highbd_filter_mask3_chroma(*limit, *blimit, p2, p1, p0, q0, q1, q2, bd) as i8;
        let flat: i8 = highbd_flat_mask3_chroma(1 as u8, p2, p1, p0, q0, q1, q2, bd) as i8;
        highbd_filter6(
            mask,
            *thresh,
            flat,
            s.offset(-((3 * p) as isize)),
            s.offset(-((2 * p) as isize)),
            s.offset(-((1 * p) as isize)),
            s,
            s.offset((1 * p) as isize),
            s.offset((2 * p) as isize),
            bd,
        );
        s = s.offset(1);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_6_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_6_dual_c(
    s: *mut u16,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_horizontal_6_c(s, p, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_horizontal_6_c(s.offset(4), p, blimit1, limit1, thresh1, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_8_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_8_dual_c(
    s: *mut u16,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_horizontal_8_c(s, p, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_horizontal_8_c(s.offset(4), p, blimit1, limit1, thresh1, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_6_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_6_c(
    mut s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p2: u16 = *s.offset(-3 as isize);
        let p1: u16 = *s.offset(-2 as isize);
        let p0: u16 = *s.offset(-1 as isize);
        let q0: u16 = *s.offset(0);
        let q1: u16 = *s.offset(1);
        let q2: u16 = *s.offset(2);
        let mask: i8 =
            highbd_filter_mask3_chroma(*limit, *blimit, p2, p1, p0, q0, q1, q2, bd) as i8;
        let flat: i8 = highbd_flat_mask3_chroma(1 as u8, p2, p1, p0, q0, q1, q2, bd) as i8;
        highbd_filter6(
            mask,
            *thresh,
            flat,
            s.offset(-(3 as isize)),
            s.offset(-(2 as isize)),
            s.offset(-(1 as isize)),
            s,
            s.offset(1),
            s.offset(2),
            bd,
        );
        s = s.offset(pitch as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_6_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_6_dual_c(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_vertical_6_c(s, pitch, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_vertical_6_c(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_8_c(
    mut s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let mut i: i32 = 0;
    let count: i32 = 4;
    i = 0;
    while i < count {
        let p3: u16 = *s.offset(-4 as isize);
        let p2: u16 = *s.offset(-3 as isize);
        let p1: u16 = *s.offset(-2 as isize);
        let p0: u16 = *s.offset(-1 as isize);
        let q0: u16 = *s.offset(0);
        let q1: u16 = *s.offset(1);
        let q2: u16 = *s.offset(2);
        let q3: u16 = *s.offset(3);
        let mask: i8 =
            highbd_filter_mask(*limit, *blimit, p3, p2, p1, p0, q0, q1, q2, q3, bd) as i8;
        let flat: i8 = highbd_flat_mask4(1 as u8, p3, p2, p1, p0, q0, q1, q2, q3, bd) as i8;
        highbd_filter8(
            mask,
            *thresh,
            flat,
            s.offset(-(4 as isize)),
            s.offset(-(3 as isize)),
            s.offset(-(2 as isize)),
            s.offset(-(1 as isize)),
            s,
            s.offset(1),
            s.offset(2),
            s.offset(3),
            bd,
        );
        s = s.offset(pitch as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_8_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_8_dual_c(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_vertical_8_c(s, pitch, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_vertical_8_c(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
        bd,
    );
}
#[inline]
unsafe extern "C-unwind" fn highbd_filter14(
    mask: i8,
    thresh: u8,
    flat: i8,
    flat2: i8,
    op6: *mut u16,
    op5: *mut u16,
    op4: *mut u16,
    op3: *mut u16,
    op2: *mut u16,
    op1: *mut u16,
    op0: *mut u16,
    oq0: *mut u16,
    oq1: *mut u16,
    oq2: *mut u16,
    oq3: *mut u16,
    oq4: *mut u16,
    oq5: *mut u16,
    oq6: *mut u16,
    bd: i32,
) {
    if flat2 as i32 != 0 && flat as i32 != 0 && mask as i32 != 0 {
        let p6: u16 = *op6;
        let p5: u16 = *op5;
        let p4: u16 = *op4;
        let p3: u16 = *op3;
        let p2: u16 = *op2;
        let p1: u16 = *op1;
        let p0: u16 = *op0;
        let q0: u16 = *oq0;
        let q1: u16 = *oq1;
        let q2: u16 = *oq2;
        let q3: u16 = *oq3;
        let q4: u16 = *oq4;
        let q5: u16 = *oq5;
        let q6: u16 = *oq6;
        *op5 = (p6 as i32 * 7
            + p5 as i32 * 2
            + p4 as i32 * 2
            + p3 as i32
            + p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + (1 << 4 >> 1)
            >> 4) as u16;
        *op4 = (p6 as i32 * 5
            + p5 as i32 * 2
            + p4 as i32 * 2
            + p3 as i32 * 2
            + p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + (1 << 4 >> 1)
            >> 4) as u16;
        *op3 = (p6 as i32 * 4
            + p5 as i32
            + p4 as i32 * 2
            + p3 as i32 * 2
            + p2 as i32 * 2
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + (1 << 4 >> 1)
            >> 4) as u16;
        *op2 = (p6 as i32 * 3
            + p5 as i32
            + p4 as i32
            + p3 as i32 * 2
            + p2 as i32 * 2
            + p1 as i32 * 2
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + q3 as i32
            + (1 << 4 >> 1)
            >> 4) as u16;
        *op1 = (p6 as i32 * 2
            + p5 as i32
            + p4 as i32
            + p3 as i32
            + p2 as i32 * 2
            + p1 as i32 * 2
            + p0 as i32 * 2
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + q3 as i32
            + q4 as i32
            + (1 << 4 >> 1)
            >> 4) as u16;
        *op0 = (p6 as i32
            + p5 as i32
            + p4 as i32
            + p3 as i32
            + p2 as i32
            + p1 as i32 * 2
            + p0 as i32 * 2
            + q0 as i32 * 2
            + q1 as i32
            + q2 as i32
            + q3 as i32
            + q4 as i32
            + q5 as i32
            + (1 << 4 >> 1)
            >> 4) as u16;
        *oq0 = (p5 as i32
            + p4 as i32
            + p3 as i32
            + p2 as i32
            + p1 as i32
            + p0 as i32 * 2
            + q0 as i32 * 2
            + q1 as i32 * 2
            + q2 as i32
            + q3 as i32
            + q4 as i32
            + q5 as i32
            + q6 as i32
            + (1 << 4 >> 1)
            >> 4) as u16;
        *oq1 = (p4 as i32
            + p3 as i32
            + p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32 * 2
            + q1 as i32 * 2
            + q2 as i32 * 2
            + q3 as i32
            + q4 as i32
            + q5 as i32
            + q6 as i32 * 2
            + (1 << 4 >> 1)
            >> 4) as u16;
        *oq2 = (p3 as i32
            + p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32 * 2
            + q2 as i32 * 2
            + q3 as i32 * 2
            + q4 as i32
            + q5 as i32
            + q6 as i32 * 3
            + (1 << 4 >> 1)
            >> 4) as u16;
        *oq3 = (p2 as i32
            + p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32 * 2
            + q3 as i32 * 2
            + q4 as i32 * 2
            + q5 as i32
            + q6 as i32 * 4
            + (1 << 4 >> 1)
            >> 4) as u16;
        *oq4 = (p1 as i32
            + p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + q3 as i32 * 2
            + q4 as i32 * 2
            + q5 as i32 * 2
            + q6 as i32 * 5
            + (1 << 4 >> 1)
            >> 4) as u16;
        *oq5 = (p0 as i32
            + q0 as i32
            + q1 as i32
            + q2 as i32
            + q3 as i32
            + q4 as i32 * 2
            + q5 as i32 * 2
            + q6 as i32 * 7
            + (1 << 4 >> 1)
            >> 4) as u16;
    } else {
        highbd_filter8(
            mask, thresh, flat, op3, op2, op1, op0, oq0, oq1, oq2, oq3, bd,
        );
    };
}
unsafe extern "C-unwind" fn highbd_mb_lpf_horizontal_edge_w(
    mut s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    count: i32,
    bd: i32,
) {
    let mut i: i32 = 0;
    let step: i32 = 4;
    i = 0;
    while i < step * count {
        let p3: u16 = *s.offset((-4 * p) as isize);
        let p2: u16 = *s.offset((-3 * p) as isize);
        let p1: u16 = *s.offset((-2 * p) as isize);
        let p0: u16 = *s.offset(-p as isize);
        let q0: u16 = *s.offset((0 * p) as isize);
        let q1: u16 = *s.offset((1 * p) as isize);
        let q2: u16 = *s.offset((2 * p) as isize);
        let q3: u16 = *s.offset((3 * p) as isize);
        let mask: i8 =
            highbd_filter_mask(*limit, *blimit, p3, p2, p1, p0, q0, q1, q2, q3, bd) as i8;
        let flat: i8 = highbd_flat_mask4(1 as u8, p3, p2, p1, p0, q0, q1, q2, q3, bd) as i8;
        let flat2: i8 = highbd_flat_mask4(
            1 as u8,
            *s.offset((-7 * p) as isize),
            *s.offset((-6 * p) as isize),
            *s.offset((-5 * p) as isize),
            p0,
            q0,
            *s.offset((4 * p) as isize),
            *s.offset((5 * p) as isize),
            *s.offset((6 * p) as isize),
            bd,
        ) as i8;
        highbd_filter14(
            mask,
            *thresh,
            flat,
            flat2,
            s.offset(-((7 * p) as isize)),
            s.offset(-((6 * p) as isize)),
            s.offset(-((5 * p) as isize)),
            s.offset(-((4 * p) as isize)),
            s.offset(-((3 * p) as isize)),
            s.offset(-((2 * p) as isize)),
            s.offset(-((1 * p) as isize)),
            s,
            s.offset((1 * p) as isize),
            s.offset((2 * p) as isize),
            s.offset((3 * p) as isize),
            s.offset((4 * p) as isize),
            s.offset((5 * p) as isize),
            s.offset((6 * p) as isize),
            bd,
        );
        s = s.offset(1);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_14_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_14_c(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    highbd_mb_lpf_horizontal_edge_w(s, pitch, blimit, limit, thresh, 1, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_14_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_14_dual_c(
    s: *mut u16,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    highbd_mb_lpf_horizontal_edge_w(s, p, blimit0, limit0, thresh0, 1, bd);
    highbd_mb_lpf_horizontal_edge_w(s.offset(4), p, blimit1, limit1, thresh1, 1, bd);
}
unsafe extern "C-unwind" fn highbd_mb_lpf_vertical_edge_w(
    mut s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    count: i32,
    bd: i32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < count {
        let p3: u16 = *s.offset(-4 as isize);
        let p2: u16 = *s.offset(-3 as isize);
        let p1: u16 = *s.offset(-2 as isize);
        let p0: u16 = *s.offset(-1 as isize);
        let q0: u16 = *s.offset(0);
        let q1: u16 = *s.offset(1);
        let q2: u16 = *s.offset(2);
        let q3: u16 = *s.offset(3);
        let mask: i8 =
            highbd_filter_mask(*limit, *blimit, p3, p2, p1, p0, q0, q1, q2, q3, bd) as i8;
        let flat: i8 = highbd_flat_mask4(1 as u8, p3, p2, p1, p0, q0, q1, q2, q3, bd) as i8;
        let flat2: i8 = highbd_flat_mask4(
            1 as u8,
            *s.offset(-7 as isize),
            *s.offset(-6 as isize),
            *s.offset(-5 as isize),
            p0,
            q0,
            *s.offset(4),
            *s.offset(5),
            *s.offset(6),
            bd,
        ) as i8;
        highbd_filter14(
            mask,
            *thresh,
            flat,
            flat2,
            s.offset(-(7 as isize)),
            s.offset(-(6 as isize)),
            s.offset(-(5 as isize)),
            s.offset(-(4 as isize)),
            s.offset(-(3 as isize)),
            s.offset(-(2 as isize)),
            s.offset(-(1 as isize)),
            s,
            s.offset(1),
            s.offset(2),
            s.offset(3),
            s.offset(4),
            s.offset(5),
            s.offset(6),
            bd,
        );
        s = s.offset(p as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_14_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_14_c(
    s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    highbd_mb_lpf_vertical_edge_w(s, p, blimit, limit, thresh, 4, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_14_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_14_dual_c(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    highbd_mb_lpf_vertical_edge_w(s, pitch, blimit0, limit0, thresh0, 4, bd);
    highbd_mb_lpf_vertical_edge_w(
        s.offset((4 * pitch) as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
        4,
        bd,
    );
}
