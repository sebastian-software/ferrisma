/*
 * Copyright (c) 2001-2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/entdec.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::entcode::od_ec_tell_frac;
use crate::types::*;

#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
pub const OD_EC_LOTS_OF_BITS: i32 = 0x4000;
unsafe extern "C-unwind" fn od_ec_dec_refill(dec: *mut od_ec_dec) {
    let mut s: i32 = 0;
    let mut dif: od_ec_window = 0;
    let mut cnt: i16 = 0;
    let mut bptr: *const u8 = 0 as *const u8;
    let mut end: *const u8 = 0 as *const u8;
    dif = (*dec).dif;
    cnt = (*dec).cnt;
    bptr = (*dec).bptr;
    end = (*dec).end;
    s = OD_EC_WINDOW_SIZE - 9 - (cnt as i32 + 15);
    while s >= 0 && bptr < end {
        if cfg!(debug_assertions) as i32 != 0
            && !(s <= ::core::mem::size_of::<od_ec_window>() as i32 * 8 - 8)
        {
            crate::platform::ferrisma_assert_fail(
                b"s <= OD_EC_WINDOW_SIZE - 8\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
                93 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"od_ec_dec_refill\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dif ^= (*bptr.offset(0) as od_ec_window) << s;
        cnt = (cnt as i32 + 8) as i16;
        s -= 8;
        bptr = bptr.offset(1);
    }
    if bptr >= end {
        (*dec).tell_offs = ((*dec).tell_offs as i32 + (OD_EC_LOTS_OF_BITS - cnt as i32)) as i32;
        cnt = OD_EC_LOTS_OF_BITS as i16;
    }
    (*dec).dif = dif;
    (*dec).cnt = cnt;
    (*dec).bptr = bptr;
}
unsafe extern "C-unwind" fn od_ec_dec_normalize(
    dec: *mut od_ec_dec,
    dif: od_ec_window,
    rng: u32,
    ret: i32,
) -> i32 {
    let mut d: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(rng <= 65535 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"rng <= 65535U\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
            128 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"od_ec_dec_normalize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    d = 16 - (1 + get_msb(rng));
    (*dec).cnt = ((*dec).cnt as i32 - d) as i16;
    (*dec).dif = (dif.wrapping_add(1 as od_ec_window) << d).wrapping_sub(1 as od_ec_window);
    (*dec).rng = (rng << d) as u16;
    if ((*dec).cnt as i32) < 0 {
        od_ec_dec_refill(dec);
    }
    return ret;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_dec_init")]
pub unsafe extern "C-unwind" fn od_ec_dec_init(dec: *mut od_ec_dec, buf: *const u8, storage: u32) {
    (*dec).buf = buf;
    (*dec).tell_offs = (10 - (OD_EC_WINDOW_SIZE - 8)) as i32;
    (*dec).end = buf.offset(storage as isize);
    (*dec).bptr = buf;
    (*dec).dif =
        ((1 as od_ec_window) << OD_EC_WINDOW_SIZE - 1 as i32).wrapping_sub(1 as od_ec_window);
    (*dec).rng = 0x8000 as u16;
    (*dec).cnt = -15 as i16;
    od_ec_dec_refill(dec);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_decode_bool_q15")]
pub unsafe extern "C-unwind" fn od_ec_decode_bool_q15(dec: *mut od_ec_dec, f: u32) -> i32 {
    let mut dif: od_ec_window = 0;
    let mut vw: od_ec_window = 0;
    let mut r: u32 = 0;
    let mut r_new: u32 = 0;
    let mut v: u32 = 0;
    let mut ret: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !((0 as u32) < f) {
        crate::platform::ferrisma_assert_fail(
            b"0 < f\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
            165 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"od_ec_decode_bool_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(f < 32768 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"f < 32768U\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
            166 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"od_ec_decode_bool_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    dif = (*dec).dif;
    r = (*dec).rng as u32;
    if cfg!(debug_assertions) as i32 != 0
        && !((dif >> ::core::mem::size_of::<od_ec_window>() as i32 * 8 - 16) < r as od_ec_window)
    {
        crate::platform::ferrisma_assert_fail(
            b"dif >> (OD_EC_WINDOW_SIZE - 16) < r\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
            169 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"od_ec_decode_bool_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(32768 as u32 <= r) {
        crate::platform::ferrisma_assert_fail(
            b"32768U <= r\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
            170 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"od_ec_decode_bool_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    v = ((r as u32 >> 8 as i32).wrapping_mul((f >> EC_PROB_SHIFT) as u32) >> 7 - EC_PROB_SHIFT)
        as u32;
    v = v.wrapping_add(EC_MIN_PROB as u32);
    vw = (v as od_ec_window) << OD_EC_WINDOW_SIZE - 16;
    ret = 1;
    r_new = v;
    if dif >= vw {
        r_new = r.wrapping_sub(v);
        dif = dif.wrapping_sub(vw);
        ret = 0;
    }
    return od_ec_dec_normalize(dec, dif, r_new, ret);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_decode_cdf_q15")]
pub unsafe extern "C-unwind" fn od_ec_decode_cdf_q15(
    dec: *mut od_ec_dec,
    icdf: *const u16,
    nsyms: i32,
) -> i32 {
    let mut dif: od_ec_window = 0;
    let mut r: u32 = 0;
    let mut c: u32 = 0;
    let mut u: u32 = 0;
    let mut v: u32 = 0;
    let mut ret: i32 = 0;
    dif = (*dec).dif;
    r = (*dec).rng as u32;
    let N: i32 = nsyms - 1;
    if cfg!(debug_assertions) as i32 != 0
        && !((dif >> ::core::mem::size_of::<od_ec_window>() as i32 * 8 - 16) < r as od_ec_window)
    {
        crate::platform::ferrisma_assert_fail(
            b"dif >> (OD_EC_WINDOW_SIZE - 16) < r\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
            205 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"od_ec_decode_cdf_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(*icdf.offset((nsyms - 1) as isize) as i32 == (1 << 15) - (1 << 15))
    {
        crate::platform::ferrisma_assert_fail(
            b"icdf[nsyms - 1] == OD_ICDF(CDF_PROB_TOP)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
            206 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"od_ec_decode_cdf_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(32768 as u32 <= r) {
        crate::platform::ferrisma_assert_fail(
            b"32768U <= r\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
            207 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"od_ec_decode_cdf_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(7 - 6 >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"7 - EC_PROB_SHIFT >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
            208 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"od_ec_decode_cdf_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    c = (dif >> OD_EC_WINDOW_SIZE - 16) as u32;
    v = r;
    ret = -1;
    loop {
        u = v;
        ret += 1;
        v = ((r as u32 >> 8 as i32)
            .wrapping_mul((*icdf.offset(ret as isize) as i32 >> EC_PROB_SHIFT) as u32)
            >> 7 - EC_PROB_SHIFT) as u32;
        v = v.wrapping_add((EC_MIN_PROB * (N - ret)) as u32);
        if !(c < v) {
            break;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(v < u) {
        crate::platform::ferrisma_assert_fail(
            b"v < u\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
            218 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"od_ec_decode_cdf_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(u <= r) {
        crate::platform::ferrisma_assert_fail(
            b"u <= r\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entdec.c\0" as *const u8 as *const core::ffi::c_char,
            219 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"od_ec_decode_cdf_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    r = u.wrapping_sub(v);
    dif = dif.wrapping_sub((v as od_ec_window) << OD_EC_WINDOW_SIZE - 16);
    return od_ec_dec_normalize(dec, dif, r, ret);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_dec_tell")]
pub unsafe extern "C-unwind" fn od_ec_dec_tell(dec: *const od_ec_dec) -> i32 {
    return (((*dec).bptr).offset_from((*dec).buf) as isize * 8 as isize - (*dec).cnt as isize
        + (*dec).tell_offs as isize) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_dec_tell_frac")]
pub unsafe extern "C-unwind" fn od_ec_dec_tell_frac(dec: *const od_ec_dec) -> u32 {
    return od_ec_tell_frac(od_ec_dec_tell(dec) as u32, (*dec).rng as u32);
}
