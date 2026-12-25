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
use crate::aom_ports::bitops::get_msb;
use crate::platform::c_assert;
use crate::types::*;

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
        c_assert!(
            s <= ::core::mem::size_of::<od_ec_window>() as i32 * 8 - 8,
            c"s <= OD_EC_WINDOW_SIZE - 8",
            c"upstream/aom/aom_dsp/entdec.c",
            93,
            c"od_ec_dec_refill"
        );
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
    c_assert!(
        rng <= 65535 as u32,
        c"rng <= 65535U",
        c"upstream/aom/aom_dsp/entdec.c",
        128,
        c"od_ec_dec_normalize"
    );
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
    c_assert!(
        (0 as u32) < f,
        c"0 < f",
        c"upstream/aom/aom_dsp/entdec.c",
        165,
        c"od_ec_decode_bool_q15"
    );
    c_assert!(
        f < 32768 as u32,
        c"f < 32768U",
        c"upstream/aom/aom_dsp/entdec.c",
        166,
        c"od_ec_decode_bool_q15"
    );
    dif = (*dec).dif;
    r = (*dec).rng as u32;
    c_assert!(
        (dif >> ::core::mem::size_of::<od_ec_window>() as i32 * 8 - 16) < r as od_ec_window,
        c"dif >> (OD_EC_WINDOW_SIZE - 16) < r",
        c"upstream/aom/aom_dsp/entdec.c",
        169,
        c"od_ec_decode_bool_q15"
    );
    c_assert!(
        32768 as u32 <= r,
        c"32768U <= r",
        c"upstream/aom/aom_dsp/entdec.c",
        170,
        c"od_ec_decode_bool_q15"
    );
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
    c_assert!(
        (dif >> ::core::mem::size_of::<od_ec_window>() as i32 * 8 - 16) < r as od_ec_window,
        c"dif >> (OD_EC_WINDOW_SIZE - 16) < r",
        c"upstream/aom/aom_dsp/entdec.c",
        205,
        c"od_ec_decode_cdf_q15"
    );
    c_assert!(
        *icdf.offset((nsyms - 1) as isize) as i32 == (1 << 15) - (1 << 15),
        c"icdf[nsyms - 1] == OD_ICDF(CDF_PROB_TOP)",
        c"upstream/aom/aom_dsp/entdec.c",
        206,
        c"od_ec_decode_cdf_q15"
    );
    c_assert!(
        32768 as u32 <= r,
        c"32768U <= r",
        c"upstream/aom/aom_dsp/entdec.c",
        207,
        c"od_ec_decode_cdf_q15"
    );
    c_assert!(
        7 - 6 >= 0,
        c"7 - EC_PROB_SHIFT >= 0",
        c"upstream/aom/aom_dsp/entdec.c",
        208,
        c"od_ec_decode_cdf_q15"
    );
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
    c_assert!(
        v < u,
        c"v < u",
        c"upstream/aom/aom_dsp/entdec.c",
        218,
        c"od_ec_decode_cdf_q15"
    );
    c_assert!(
        u <= r,
        c"u <= r",
        c"upstream/aom/aom_dsp/entdec.c",
        219,
        c"od_ec_decode_cdf_q15"
    );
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
