/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Mechanically translated from upstream/dav1d/src/warpmv.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

extern "C" {
    fn abs(_: i32) -> i32;
    fn llabs(_: i64) -> i64;
}
#[inline]
unsafe extern "C" fn clz(mask: u32) -> i32 {
    return mask.leading_zeros() as i32;
}
#[inline]
unsafe extern "C" fn clzll(mask: u64) -> i32 {
    return mask.leading_zeros() as i32;
}
#[inline]
unsafe extern "C" fn iclip(v: i32, min: i32, max: i32) -> i32 {
    return if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    };
}
#[inline]
unsafe extern "C" fn apply_sign(v: i32, s: i32) -> i32 {
    return if s < 0 { -v } else { v };
}
#[inline]
unsafe extern "C" fn apply_sign64(v: i32, s: i64) -> i32 {
    return if s < 0 as i64 { -v } else { v };
}
#[inline]
unsafe extern "C" fn ulog2(v: u32) -> i32 {
    return 31 ^ clz(v);
}
#[inline]
unsafe extern "C" fn u64log2(v: u64) -> i32 {
    return 63 ^ clzll(v as u64);
}
static div_lut: [u16; 257] = [
    16384, 16320, 16257, 16194, 16132, 16070, 16009, 15948, 15888, 15828, 15768, 15709, 15650,
    15592, 15534, 15477, 15420, 15364, 15308, 15252, 15197, 15142, 15087, 15033, 14980, 14926,
    14873, 14821, 14769, 14717, 14665, 14614, 14564, 14513, 14463, 14413, 14364, 14315, 14266,
    14218, 14170, 14122, 14075, 14028, 13981, 13935, 13888, 13843, 13797, 13752, 13707, 13662,
    13618, 13574, 13530, 13487, 13443, 13400, 13358, 13315, 13273, 13231, 13190, 13148, 13107,
    13066, 13026, 12985, 12945, 12906, 12866, 12827, 12788, 12749, 12710, 12672, 12633, 12596,
    12558, 12520, 12483, 12446, 12409, 12373, 12336, 12300, 12264, 12228, 12193, 12157, 12122,
    12087, 12053, 12018, 11984, 11950, 11916, 11882, 11848, 11815, 11782, 11749, 11716, 11683,
    11651, 11619, 11586, 11555, 11523, 11491, 11460, 11429, 11398, 11367, 11336, 11305, 11275,
    11245, 11215, 11185, 11155, 11125, 11096, 11067, 11038, 11009, 10980, 10951, 10923, 10894,
    10866, 10838, 10810, 10782, 10755, 10727, 10700, 10673, 10645, 10618, 10592, 10565, 10538,
    10512, 10486, 10460, 10434, 10408, 10382, 10356, 10331, 10305, 10280, 10255, 10230, 10205,
    10180, 10156, 10131, 10107, 10082, 10058, 10034, 10010, 9986, 9963, 9939, 9916, 9892, 9869,
    9846, 9823, 9800, 9777, 9754, 9732, 9709, 9687, 9664, 9642, 9620, 9598, 9576, 9554, 9533, 9511,
    9489, 9468, 9447, 9425, 9404, 9383, 9362, 9341, 9321, 9300, 9279, 9259, 9239, 9218, 9198, 9178,
    9158, 9138, 9118, 9098, 9079, 9059, 9039, 9020, 9001, 8981, 8962, 8943, 8924, 8905, 8886, 8867,
    8849, 8830, 8812, 8793, 8775, 8756, 8738, 8720, 8702, 8684, 8666, 8648, 8630, 8613, 8595, 8577,
    8560, 8542, 8525, 8508, 8490, 8473, 8456, 8439, 8422, 8405, 8389, 8372, 8355, 8339, 8322, 8306,
    8289, 8273, 8257, 8240, 8224, 8208, 8192,
];
#[inline]
unsafe extern "C" fn iclip_wmp(v: i32) -> i32 {
    let cv: i32 = iclip(v, (i16::MIN as i32), (i16::MAX as i32)) as i32;
    return apply_sign(abs(cv) + 32 >> 6, cv) * (1 << 6);
}
#[inline]
unsafe extern "C" fn resolve_divisor_32(d: u32, shift: *mut i32) -> i32 {
    *shift = ulog2(d);
    let e: i32 = d.wrapping_sub((1 << *shift) as u32) as i32;
    let f: i32 = if *shift > 8 {
        e + (1 << *shift - 9) >> *shift - 8
    } else {
        e << 8 - *shift
    };
    if !(f <= 256) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"resolve_divisor_32\0"))
                .as_ptr(),
            b"warpmv.c\0" as *const u8 as *const core::ffi::c_char,
            74,
            b"f <= 256\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    *shift += 14;
    return div_lut[f as usize] as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_get_shear_params"
)]
pub unsafe extern "C" fn dav1d_get_shear_params(wm: *mut Dav1dWarpedMotionParams) -> i32 {
    let mat: *const i32 = ((*wm).matrix).as_mut_ptr();
    if *mat.offset(2) <= 0 {
        return 1;
    }
    (*wm).u.p.alpha = iclip_wmp(*mat.offset(2) - 0x10000) as i16;
    (*wm).u.p.beta = iclip_wmp(*mat.offset(3)) as i16;
    let mut shift: i32 = 0;
    let y: i32 = apply_sign(
        resolve_divisor_32(abs(*mat.offset(2)) as u32, &raw mut shift),
        *mat.offset(2),
    ) as i32;
    let v1: i64 = *mat.offset(4) as i64 * 0x10000 as i64 * y as i64;
    let rnd: i32 = 1 << shift >> 1;
    (*wm).u.p.gamma = iclip_wmp(apply_sign64(
        (llabs(v1 as i64) + rnd as i64 >> shift) as i32,
        v1,
    )) as i16;
    let v2: i64 = *mat.offset(3) as i64 * *mat.offset(4) as i64 * y as i64;
    (*wm).u.p.delta = iclip_wmp(
        *mat.offset(5)
            - apply_sign64((llabs(v2 as i64) + rnd as i64 >> shift) as i32, v2)
            - 0x10000,
    ) as i16;
    return (4 * abs((*wm).u.p.alpha as i32) + 7 * abs((*wm).u.p.beta as i32) >= 0x10000
        || 4 * abs((*wm).u.p.gamma as i32) + 4 * abs((*wm).u.p.delta as i32) >= 0x10000)
        as i32;
}
unsafe extern "C" fn resolve_divisor_64(d: u64, shift: *mut i32) -> i32 {
    *shift = u64log2(d);
    let e: i64 = d.wrapping_sub(((1 as i64) << *shift) as u64) as i64;
    let f: i64 = if *shift > 8 {
        e + ((1 as i64) << *shift - 9) >> *shift - 8
    } else {
        e << 8 - *shift
    };
    if !(f <= 256 as i64) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"resolve_divisor_64\0"))
                .as_ptr(),
            b"warpmv.c\0" as *const u8 as *const core::ffi::c_char,
            107,
            b"f <= 256\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    *shift += 14;
    return div_lut[f as usize] as i32;
}
unsafe extern "C" fn get_mult_shift_ndiag(px: i64, idet: i32, shift: i32) -> i32 {
    let v1: i64 = px * idet as i64;
    let v2: i32 = apply_sign64(
        (llabs(v1 as i64) + ((1 as i64) << shift >> 1) >> shift) as i32,
        v1,
    ) as i32;
    return iclip(v2, -(0x1fff), 0x1fff);
}
unsafe extern "C" fn get_mult_shift_diag(px: i64, idet: i32, shift: i32) -> i32 {
    let v1: i64 = px * idet as i64;
    let v2: i32 = apply_sign64(
        (llabs(v1 as i64) + ((1 as i64) << shift >> 1) >> shift) as i32,
        v1,
    ) as i32;
    return iclip(v2, 0xe001, 0x11fff);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_set_affine_mv2d")]
pub unsafe extern "C" fn dav1d_set_affine_mv2d(
    bw4: i32,
    bh4: i32,
    mv: mv,
    wm: *mut Dav1dWarpedMotionParams,
    bx4: i32,
    by4: i32,
) {
    let mat: *mut i32 = ((*wm).matrix).as_mut_ptr();
    let rsuy: i32 = 2 * bh4 - 1;
    let rsux: i32 = 2 * bw4 - 1;
    let isuy: i32 = by4 * 4 + rsuy;
    let isux: i32 = bx4 * 4 + rsux;
    *mat.offset(0) = iclip(
        mv.c2rust_unnamed.x as i32 * 0x2000
            - (isux * (*mat.offset(2) - 0x10000) + isuy * *mat.offset(3)),
        -(0x800000),
        0x7fffff,
    ) as i32;
    *mat.offset(1) = iclip(
        mv.c2rust_unnamed.y as i32 * 0x2000
            - (isux * *mat.offset(4) + isuy * (*mat.offset(5) - 0x10000)),
        -(0x800000),
        0x7fffff,
    ) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_find_affine_int")]
pub unsafe extern "C" fn dav1d_find_affine_int(
    mut pts: *const [[i32; 2]; 2],
    np: i32,
    bw4: i32,
    bh4: i32,
    mv: mv,
    wm: *mut Dav1dWarpedMotionParams,
    bx4: i32,
    by4: i32,
) -> i32 {
    let mat: *mut i32 = ((*wm).matrix).as_mut_ptr();
    let mut a: [[i32; 2]; 2] = [[0, 0], [0, 0]];
    let mut bx: [i32; 2] = [0, 0];
    let mut by: [i32; 2] = [0, 0];
    let rsuy: i32 = 2 * bh4 - 1;
    let rsux: i32 = 2 * bw4 - 1;
    let suy: i32 = rsuy * 8;
    let sux: i32 = rsux * 8;
    let duy: i32 = suy + mv.c2rust_unnamed.y as i32;
    let dux: i32 = sux + mv.c2rust_unnamed.x as i32;
    let isuy: i32 = by4 * 4 + rsuy;
    let isux: i32 = bx4 * 4 + rsux;
    let mut i: i32 = 0;
    while i < np {
        let dx: i32 = (*pts.offset(i as isize))[1][0] - dux;
        let dy: i32 = (*pts.offset(i as isize))[1][1] - duy;
        let sx: i32 = (*pts.offset(i as isize))[0][0] - sux;
        let sy: i32 = (*pts.offset(i as isize))[0][1] - suy;
        if abs(sx - dx) < 256 && abs(sy - dy) < 256 {
            a[0][0] += (sx * sx >> 2) + sx * 2 + 8;
            a[0][1] += (sx * sy >> 2) + sx + sy + 4;
            a[1][1] += (sy * sy >> 2) + sy * 2 + 8;
            bx[0] += (sx * dx >> 2) + sx + dx + 8;
            bx[1] += (sy * dx >> 2) + sy + dx + 4;
            by[0] += (sx * dy >> 2) + sx + dy + 4;
            by[1] += (sy * dy >> 2) + sy + dy + 8;
        }
        i += 1;
    }
    let det: i64 = a[0][0] as i64 * a[1][1] as i64 - a[0][1] as i64 * a[0][1] as i64;
    if det == 0 as i64 {
        return 1;
    }
    let mut shift: i32 = 0;
    let mut idet: i32 = apply_sign64(
        resolve_divisor_64(llabs(det as i64) as u64, &raw mut shift),
        det,
    );
    shift -= 16;
    if shift < 0 {
        idet <<= -shift;
        shift = 0;
    }
    *mat.offset(2) = get_mult_shift_diag(
        a[1][1] as i64 * bx[0] as i64 - a[0][1] as i64 * bx[1] as i64,
        idet,
        shift,
    ) as i32;
    *mat.offset(3) = get_mult_shift_ndiag(
        a[0][0] as i64 * bx[1] as i64 - a[0][1] as i64 * bx[0] as i64,
        idet,
        shift,
    ) as i32;
    *mat.offset(4) = get_mult_shift_ndiag(
        a[1][1] as i64 * by[0] as i64 - a[0][1] as i64 * by[1] as i64,
        idet,
        shift,
    ) as i32;
    *mat.offset(5) = get_mult_shift_diag(
        a[0][0] as i64 * by[1] as i64 - a[0][1] as i64 * by[0] as i64,
        idet,
        shift,
    ) as i32;
    *mat.offset(0) = iclip(
        mv.c2rust_unnamed.x as i32 * 0x2000
            - (isux * (*mat.offset(2) - 0x10000) + isuy * *mat.offset(3)),
        -(0x800000),
        0x7fffff,
    ) as i32;
    *mat.offset(1) = iclip(
        mv.c2rust_unnamed.y as i32 * 0x2000
            - (isux * *mat.offset(4) + isuy * (*mat.offset(5) - 0x10000)),
        -(0x800000),
        0x7fffff,
    ) as i32;
    return 0;
}
