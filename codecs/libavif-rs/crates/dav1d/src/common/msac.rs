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

// Ported from upstream/dav1d/src/msac.c.

#![forbid(unsafe_code)]

use crate::types::{ec_win, Msac, MsacContext};

pub const EC_PROB_SHIFT: i32 = 6;
pub const EC_MIN_PROB: i32 = 4;
pub const EC_WIN_SIZE: usize = core::mem::size_of::<ec_win>() << 3;

#[inline]
fn inv_recenter(r: u32, v: u32) -> u32 {
    if v > (r << 1) {
        v
    } else if v & 1 == 0 {
        (v >> 1).wrapping_add(r)
    } else {
        r.wrapping_sub(v.wrapping_add(1) >> 1)
    }
}

#[inline]
fn dav1d_msac_decode_bools(s: &mut Msac<'_>, mut n: u32) -> u32 {
    let mut v: u32 = 0;
    while n != 0 {
        n -= 1;
        v = (v << 1) | crate::simd::msac::dav1d_msac_decode_bool_equi(s);
    }
    v
}

#[inline]
pub(crate) fn ctx_refill_slice(dif: &mut ec_win, cnt: &mut i32, buf: &mut &[u8]) {
    let mut c: i32 = (EC_WIN_SIZE as i32) - *cnt - 24;
    let mut d: ec_win = *dif;
    debug_assert!(c >= 0 && (c as usize) < EC_WIN_SIZE);
    loop {
        if let Some((&byte, rest)) = buf.split_first() {
            *buf = rest;
            d |= ((byte ^ 0xff) as ec_win) << c;
            c -= 8;
            if c < 0 {
                break;
            }
        } else {
            d |= !(!(0xff as ec_win) << c);
            break;
        }
    }
    *dif = d;
    *cnt = (EC_WIN_SIZE as i32) - c - 24;
}

pub(crate) fn dav1d_msac_decode_subexp(s: &mut Msac<'_>, ref_0: i32, n: i32, mut k: u32) -> i32 {
    debug_assert!(n >> k == 8);
    let mut a: u32 = 0;
    if crate::simd::msac::dav1d_msac_decode_bool_equi(s) != 0 {
        if crate::simd::msac::dav1d_msac_decode_bool_equi(s) != 0 {
            k = k.wrapping_add(crate::simd::msac::dav1d_msac_decode_bool_equi(s).wrapping_add(1));
        }
        a = 1u32 << k;
    }
    let v = dav1d_msac_decode_bools(s, k).wrapping_add(a);
    (if ref_0 * 2 <= n {
        inv_recenter(ref_0 as u32, v)
    } else {
        ((n - 1) as u32).wrapping_sub(inv_recenter((n - 1 - ref_0) as u32, v))
    }) as i32
}

#[inline]
fn ctx_norm(s: &mut Msac<'_>, dif: ec_win, rng: u32) {
    debug_assert!(rng > 0 && rng <= 65535);
    let d: i32 = 15 ^ (31 ^ (rng.leading_zeros() as i32));
    let cnt: i32 = s.cnt();
    s.set_norm_state(dif << d, rng << d, cnt.wrapping_sub(d));
    if (cnt as u32) < (d as u32) {
        s.ctx_refill();
    }
}

pub(crate) fn dav1d_msac_decode_bool_equi_c(s: &mut Msac<'_>) -> u32 {
    let r: u32 = s.rng();
    let mut dif: ec_win = s.dif();
    debug_assert!((dif >> (EC_WIN_SIZE - 16)) < (r as ec_win));
    let mut v: u32 = ((r >> 8) << 7).wrapping_add(EC_MIN_PROB as u32);
    let vw: ec_win = (v as ec_win) << (EC_WIN_SIZE - 16);
    let ret: u32 = u32::from(dif >= vw);
    dif = dif.wrapping_sub((ret as ec_win).wrapping_mul(vw));
    v = v.wrapping_add(ret.wrapping_mul(r.wrapping_sub(2u32.wrapping_mul(v))));
    ctx_norm(s, dif, v);
    u32::from(ret == 0)
}

pub(crate) fn dav1d_msac_decode_bool_c(s: &mut Msac<'_>, f: u32) -> u32 {
    assert!(f <= 32768, "MSAC bool probability {f} exceeds 32768");
    let r: u32 = s.rng();
    let mut dif: ec_win = s.dif();
    debug_assert!((dif >> (EC_WIN_SIZE - 16)) < (r as ec_win));
    let mut v: u32 = ((r >> 8).wrapping_mul(f >> EC_PROB_SHIFT) >> (7 - EC_PROB_SHIFT))
        .wrapping_add(EC_MIN_PROB as u32);
    let vw: ec_win = (v as ec_win) << (EC_WIN_SIZE - 16);
    let ret: u32 = u32::from(dif >= vw);
    dif = dif.wrapping_sub((ret as ec_win).wrapping_mul(vw));
    v = v.wrapping_add(ret.wrapping_mul(r.wrapping_sub(2u32.wrapping_mul(v))));
    ctx_norm(s, dif, v);
    u32::from(ret == 0)
}

pub(crate) fn dav1d_msac_decode_symbol_adapt_c(
    s: &mut Msac<'_>,
    cdf: &mut [u16],
    n_symbols: usize,
) -> u32 {
    debug_assert!(n_symbols <= 15);
    debug_assert!(cdf.len() > n_symbols);
    debug_assert!(cdf[n_symbols] <= 32);
    let c: u32 = (s.dif() >> (EC_WIN_SIZE - 16)) as u32;
    let r: u32 = s.rng() >> 8;
    let mut u: u32;
    let mut v: u32 = s.rng();
    let mut val: u32 = u32::MAX;
    loop {
        val = val.wrapping_add(1);
        u = v;
        v = r.wrapping_mul((cdf[val as usize] >> EC_PROB_SHIFT) as u32);
        v >>= 7 - EC_PROB_SHIFT;
        v = v.wrapping_add((EC_MIN_PROB as u32).wrapping_mul((n_symbols as u32).wrapping_sub(val)));
        if c >= v {
            break;
        }
    }
    debug_assert!(u <= s.rng());
    ctx_norm(
        s,
        s.dif().wrapping_sub((v as ec_win) << (EC_WIN_SIZE - 16)),
        u.wrapping_sub(v),
    );
    if s.allow_update_cdf() {
        let count: u32 = cdf[n_symbols] as u32;
        let rate: u32 = 4 + (count >> 4) + u32::from(n_symbols > 2);
        let val_idx = val as usize;
        for entry in &mut cdf[..val_idx] {
            *entry = (*entry as i32 + ((32768 - *entry as i32) >> rate)) as u16;
        }
        for entry in &mut cdf[val_idx..n_symbols] {
            *entry = (*entry as i32 - (*entry as i32 >> rate)) as u16;
        }
        cdf[n_symbols] = (count + u32::from(count < 32)) as u16;
    }
    val
}

pub(crate) fn dav1d_msac_decode_bool_adapt_c(s: &mut Msac<'_>, cdf: &mut [u16; 2]) -> u32 {
    assert!(
        cdf[0] <= 32768,
        "MSAC bool_adapt probability {} exceeds 32768",
        cdf[0]
    );
    let bit = crate::simd::msac::dav1d_msac_decode_bool(s, cdf[0] as u32);
    if s.allow_update_cdf() {
        let count: u32 = cdf[1] as u32;
        let rate: u32 = 4 + (count >> 4);
        if bit != 0 {
            cdf[0] = (cdf[0] as i32 + ((32768 - cdf[0] as i32) >> rate)) as u16;
        } else {
            cdf[0] = (cdf[0] as i32 - (cdf[0] as i32 >> rate)) as u16;
        }
        cdf[1] = (count + u32::from(count < 32)) as u16;
    }
    bit
}

pub(crate) fn dav1d_msac_decode_hi_tok_c(s: &mut Msac<'_>, cdf: &mut [u16; 4]) -> u32 {
    let mut tok_br = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(s, cdf, 3);
    let mut tok = 3 + tok_br;
    if tok_br == 3 {
        tok_br = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(s, cdf, 3);
        tok = 6 + tok_br;
        if tok_br == 3 {
            tok_br = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(s, cdf, 3);
            tok = 9 + tok_br;
            if tok_br == 3 {
                tok = 12 + crate::simd::msac::dav1d_msac_decode_symbol_adapt4(s, cdf, 3);
            }
        }
    }
    tok
}

pub(crate) fn dav1d_msac_init(s: &mut MsacContext, mut data: &[u8], disable_cdf_update: bool) {
    let end = data.as_ptr_range().end;
    s.dif = 0;
    s.rng = 0x8000;
    s.cnt = -15;
    s.allow_update_cdf = i32::from(!disable_cdf_update);
    ctx_refill_slice(&mut s.dif, &mut s.cnt, &mut data);
    s.buf_pos = end.wrapping_sub(data.len());
    s.buf_end = end;
}
