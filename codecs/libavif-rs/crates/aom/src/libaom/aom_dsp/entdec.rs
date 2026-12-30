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

#![forbid(unsafe_code)]

use crate::aom_dsp::entcode::od_ec_tell_frac;
use crate::aom_ports::bitops::get_msb;
use crate::platform::c_assert;
use crate::types::*;

pub const OD_EC_LOTS_OF_BITS: i32 = 0x4000;

#[inline]
fn od_ec_dec_refill(dec: &mut OdEcDecCore, buf: &[u8]) {
    let mut dif = dec.dif;
    let mut cnt = dec.cnt as i32;
    let mut pos = dec.pos;
    let mut s = OD_EC_WINDOW_SIZE - 9 - (cnt + 15);
    while s >= 0 && pos < buf.len() {
        c_assert!(
            s <= OD_EC_WINDOW_SIZE - 8,
            c"s <= OD_EC_WINDOW_SIZE - 8",
            c"upstream/aom/aom_dsp/entdec.c",
            93,
            c"od_ec_dec_refill"
        );
        dif ^= (buf[pos] as od_ec_window) << s;
        cnt += 8;
        s -= 8;
        pos += 1;
    }
    if pos >= buf.len() {
        dec.tell_offs = dec.tell_offs.wrapping_add(OD_EC_LOTS_OF_BITS - cnt);
        cnt = OD_EC_LOTS_OF_BITS;
    }
    dec.dif = dif;
    dec.cnt = cnt as i16;
    dec.pos = pos;
}

#[inline]
fn od_ec_dec_normalize(
    dec: &mut OdEcDecCore,
    buf: &[u8],
    dif: od_ec_window,
    rng: u32,
    ret: i32,
) -> i32 {
    c_assert!(
        rng <= 65535,
        c"rng <= 65535U",
        c"upstream/aom/aom_dsp/entdec.c",
        128,
        c"od_ec_dec_normalize"
    );
    let d = 16 - (1 + get_msb(rng));
    dec.cnt = (dec.cnt as i32 - d) as i16;
    dec.dif = (dif.wrapping_add(1) << d).wrapping_sub(1);
    dec.rng = (rng << d) as u16;
    if dec.cnt < 0 {
        od_ec_dec_refill(dec, buf);
    }
    ret
}

pub fn od_ec_dec_init(dec: &mut OdEcDecCore, buf: &[u8]) {
    dec.tell_offs = 10 - (OD_EC_WINDOW_SIZE - 8);
    dec.pos = 0;
    dec.dif = ((1 as od_ec_window) << (OD_EC_WINDOW_SIZE - 1)).wrapping_sub(1);
    dec.rng = 0x8000;
    dec.cnt = -15;
    od_ec_dec_refill(dec, buf);
}

#[inline]
pub fn od_ec_decode_bool_q15(dec: &mut OdEcDecCore, buf: &[u8], f: u32) -> i32 {
    c_assert!(
        0 < f,
        c"0 < f",
        c"upstream/aom/aom_dsp/entdec.c",
        165,
        c"od_ec_decode_bool_q15"
    );
    c_assert!(
        f < 32768,
        c"f < 32768U",
        c"upstream/aom/aom_dsp/entdec.c",
        166,
        c"od_ec_decode_bool_q15"
    );
    let mut dif = dec.dif;
    let r = dec.rng as u32;
    c_assert!(
        (dif >> (OD_EC_WINDOW_SIZE - 16)) < r as od_ec_window,
        c"dif >> (OD_EC_WINDOW_SIZE - 16) < r",
        c"upstream/aom/aom_dsp/entdec.c",
        169,
        c"od_ec_decode_bool_q15"
    );
    c_assert!(
        32768 <= r,
        c"32768U <= r",
        c"upstream/aom/aom_dsp/entdec.c",
        170,
        c"od_ec_decode_bool_q15"
    );
    let mut v = (r >> 8).wrapping_mul(f >> EC_PROB_SHIFT) >> (7 - EC_PROB_SHIFT);
    v = v.wrapping_add(EC_MIN_PROB as u32);
    let vw = (v as od_ec_window) << (OD_EC_WINDOW_SIZE - 16);
    let mut ret = 1;
    let mut r_new = v;
    if dif >= vw {
        r_new = r.wrapping_sub(v);
        dif = dif.wrapping_sub(vw);
        ret = 0;
    }
    od_ec_dec_normalize(dec, buf, dif, r_new, ret)
}

#[inline]
pub fn od_ec_decode_cdf_q15(dec: &mut OdEcDecCore, buf: &[u8], icdf: &[u16]) -> i32 {
    let mut dif = dec.dif;
    let mut r = dec.rng as u32;
    let nsyms = icdf.len() as i32;
    let n = nsyms - 1;
    c_assert!(
        (dif >> (OD_EC_WINDOW_SIZE - 16)) < r as od_ec_window,
        c"dif >> (OD_EC_WINDOW_SIZE - 16) < r",
        c"upstream/aom/aom_dsp/entdec.c",
        205,
        c"od_ec_decode_cdf_q15"
    );
    c_assert!(
        icdf[(nsyms - 1) as usize] == 0,
        c"icdf[nsyms - 1] == OD_ICDF(CDF_PROB_TOP)",
        c"upstream/aom/aom_dsp/entdec.c",
        206,
        c"od_ec_decode_cdf_q15"
    );
    c_assert!(
        32768 <= r,
        c"32768U <= r",
        c"upstream/aom/aom_dsp/entdec.c",
        207,
        c"od_ec_decode_cdf_q15"
    );
    c_assert!(
        7 - EC_PROB_SHIFT >= 0,
        c"7 - EC_PROB_SHIFT >= 0",
        c"upstream/aom/aom_dsp/entdec.c",
        208,
        c"od_ec_decode_cdf_q15"
    );
    let c = dif >> (OD_EC_WINDOW_SIZE - 16);
    let mut v = r;
    let mut u;
    let mut ret = -1i32;
    loop {
        u = v;
        ret += 1;
        v = (r >> 8).wrapping_mul((icdf[ret as usize] as u32) >> EC_PROB_SHIFT)
            >> (7 - EC_PROB_SHIFT);
        v = v.wrapping_add((EC_MIN_PROB * (n - ret)) as u32);
        if c >= v {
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
    dif = dif.wrapping_sub((v as od_ec_window) << (OD_EC_WINDOW_SIZE - 16));
    od_ec_dec_normalize(dec, buf, dif, r, ret)
}

#[inline]
pub fn od_ec_dec_tell(dec: &OdEcDecCore) -> i32 {
    (dec.pos as isize * 8 - dec.cnt as isize + dec.tell_offs as isize) as i32
}

#[inline]
pub fn od_ec_dec_tell_frac(dec: &OdEcDecCore) -> u32 {
    od_ec_tell_frac(od_ec_dec_tell(dec) as u32, dec.rng as u32)
}
