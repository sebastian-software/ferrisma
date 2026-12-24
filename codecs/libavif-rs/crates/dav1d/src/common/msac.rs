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

// Mechanically translated from upstream/dav1d/src/msac.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

#[inline]
unsafe extern "C" fn clz(mask: u32) -> i32 {
    return mask.leading_zeros() as i32;
}
#[inline]
unsafe extern "C" fn inv_recenter(r: u32, v: u32) -> u32 {
    if v > r << 1 {
        return v;
    } else if v & 1 as u32 == 0 as u32 {
        return (v >> 1 as i32).wrapping_add(r);
    } else {
        return r.wrapping_sub(v.wrapping_add(1 as u32) >> 1);
    };
}
#[inline]
unsafe extern "C" fn dav1d_msac_decode_bools(s: *mut MsacContext, mut n: u32) -> u32 {
    let mut v: u32 = 0 as u32;
    loop {
        let fresh5 = n;
        n = n.wrapping_sub(1);
        if !(fresh5 != 0) {
            break;
        }
        v = v << 1 | crate::simd::msac::dav1d_msac_decode_bool_equi(s);
    }
    return v;
}
pub const EC_PROB_SHIFT: i32 = 6;
pub const EC_MIN_PROB: i32 = 4;
pub const EC_WIN_SIZE: usize = (::core::mem::size_of::<ec_win>() as usize) << 3;
#[inline]
unsafe extern "C" fn ctx_refill(s: *mut MsacContext) {
    let mut buf_pos: *const u8 = (*s).buf_pos;
    let mut buf_end: *const u8 = (*s).buf_end;
    let mut c: i32 = EC_WIN_SIZE
        .wrapping_sub((*s).cnt as usize)
        .wrapping_sub(24 as usize) as i32;
    let mut dif: ec_win = (*s).dif;
    loop {
        if buf_pos >= buf_end {
            dif |= !(!(0xff as ec_win) << c);
            break;
        } else {
            let fresh0 = buf_pos;
            buf_pos = buf_pos.offset(1);
            dif |= ((*fresh0 as i32 ^ 0xff) as ec_win) << c;
            c -= 8;
            if !(c >= 0) {
                break;
            }
        }
    }
    (*s).dif = dif;
    (*s).cnt = EC_WIN_SIZE
        .wrapping_sub(c as usize)
        .wrapping_sub(24 as usize) as i32;
    (*s).buf_pos = buf_pos;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_msac_decode_subexp"
)]
pub unsafe extern "C" fn dav1d_msac_decode_subexp(
    s: *mut MsacContext,
    ref_0: i32,
    n: i32,
    mut k: u32,
) -> i32 {
    if !(n >> k == 8) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"dav1d_msac_decode_subexp\0",
            ))
            .as_ptr(),
            b"msac.c\0" as *const u8 as *const core::ffi::c_char,
            63,
            b"n >> k == 8\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut a: u32 = 0 as u32;
    if crate::simd::msac::dav1d_msac_decode_bool_equi(s) != 0 {
        if crate::simd::msac::dav1d_msac_decode_bool_equi(s) != 0 {
            k = k.wrapping_add(
                (crate::simd::msac::dav1d_msac_decode_bool_equi(s)).wrapping_add(1 as u32),
            );
        }
        a = (1 << k) as u32;
    }
    let v: u32 = (dav1d_msac_decode_bools(s, k) as u32).wrapping_add(a);
    return (if ref_0 * 2 <= n {
        inv_recenter(ref_0 as u32, v)
    } else {
        ((n - 1) as u32).wrapping_sub(inv_recenter((n - 1 - ref_0) as u32, v))
    }) as i32;
}
#[inline]
unsafe extern "C" fn ctx_norm(s: *mut MsacContext, dif: ec_win, rng: u32) {
    let d: i32 = 15 ^ (31 ^ clz(rng) as i32);
    let cnt: i32 = (*s).cnt;
    if !(rng <= 65535 as u32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"ctx_norm\0")).as_ptr(),
            b"msac.c\0" as *const u8 as *const core::ffi::c_char,
            90,
            b"rng <= 65535U\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    (*s).dif = dif << d;
    (*s).rng = rng << d;
    (*s).cnt = cnt - d;
    if (cnt as u32) < d as u32 {
        ctx_refill(s);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_msac_decode_bool_equi_c"
)]
pub unsafe extern "C" fn dav1d_msac_decode_bool_equi_c(s: *mut MsacContext) -> u32 {
    let r: u32 = (*s).rng;
    let mut dif: ec_win = (*s).dif;
    if !(dif >> ((::core::mem::size_of::<ec_win>() as usize) << 3 as i32).wrapping_sub(16 as usize)
        < r as ec_win) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"dav1d_msac_decode_bool_equi_c\0",
            ))
            .as_ptr(),
            b"msac.c\0" as *const u8 as *const core::ffi::c_char,
            102,
            b"(dif >> (EC_WIN_SIZE - 16)) < r\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut v: u32 = ((r >> 8) << 7 as i32).wrapping_add(EC_MIN_PROB as u32);
    let vw: ec_win = (v as ec_win) << EC_WIN_SIZE.wrapping_sub(16 as usize);
    let ret: u32 = (dif >= vw) as i32 as u32;
    dif = dif.wrapping_sub((ret as ec_win).wrapping_mul(vw));
    v = v.wrapping_add(ret.wrapping_mul(r.wrapping_sub((2 as u32).wrapping_mul(v))));
    ctx_norm(s, dif, v);
    return (ret == 0) as i32 as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_msac_decode_bool_c"
)]
pub unsafe extern "C" fn dav1d_msac_decode_bool_c(s: *mut MsacContext, f: u32) -> u32 {
    let r: u32 = (*s).rng;
    let mut dif: ec_win = (*s).dif;
    if !(dif >> ((::core::mem::size_of::<ec_win>() as usize) << 3 as i32).wrapping_sub(16 as usize)
        < r as ec_win) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"dav1d_msac_decode_bool_c\0",
            ))
            .as_ptr(),
            b"msac.c\0" as *const u8 as *const core::ffi::c_char,
            120,
            b"(dif >> (EC_WIN_SIZE - 16)) < r\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut v: u32 = ((r >> 8 as i32).wrapping_mul(f >> EC_PROB_SHIFT) >> 7 - EC_PROB_SHIFT)
        .wrapping_add(EC_MIN_PROB as u32);
    let vw: ec_win = (v as ec_win) << EC_WIN_SIZE.wrapping_sub(16 as usize);
    let ret: u32 = (dif >= vw) as i32 as u32;
    dif = dif.wrapping_sub((ret as ec_win).wrapping_mul(vw));
    v = v.wrapping_add(ret.wrapping_mul(r.wrapping_sub((2 as u32).wrapping_mul(v))));
    ctx_norm(s, dif, v);
    return (ret == 0) as i32 as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_msac_decode_symbol_adapt_c"
)]
pub unsafe extern "C" fn dav1d_msac_decode_symbol_adapt_c(
    s: *mut MsacContext,
    cdf: *mut u16,
    n_symbols: usize,
) -> u32 {
    let c: u32 = ((*s).dif >> EC_WIN_SIZE.wrapping_sub(16 as usize)) as u32;
    let r: u32 = (*s).rng >> 8;
    let mut u: u32 = 0;
    let mut v: u32 = (*s).rng;
    let mut val: u32 = u32::MAX;
    if !(n_symbols <= 15 as usize) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"dav1d_msac_decode_symbol_adapt_c\0",
            ))
            .as_ptr(),
            b"msac.c\0" as *const u8 as *const core::ffi::c_char,
            139,
            b"n_symbols <= 15\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !(*cdf.offset(n_symbols as isize) as i32 <= 32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"dav1d_msac_decode_symbol_adapt_c\0",
            ))
            .as_ptr(),
            b"msac.c\0" as *const u8 as *const core::ffi::c_char,
            140,
            b"cdf[n_symbols] <= 32\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    loop {
        val = val.wrapping_add(1);
        u = v;
        v = r.wrapping_mul((*cdf.offset(val as isize) as i32 >> EC_PROB_SHIFT) as u32);
        v >>= 7 - EC_PROB_SHIFT;
        v = v.wrapping_add((EC_MIN_PROB as u32).wrapping_mul((n_symbols as u32).wrapping_sub(val)));
        if !(c < v) {
            break;
        }
    }
    if !(u <= (*s).rng) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"dav1d_msac_decode_symbol_adapt_c\0",
            ))
            .as_ptr(),
            b"msac.c\0" as *const u8 as *const core::ffi::c_char,
            150,
            b"u <= s->rng\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    ctx_norm(
        s,
        ((*s).dif).wrapping_sub((v as ec_win) << EC_WIN_SIZE.wrapping_sub(16 as usize)),
        u.wrapping_sub(v),
    );
    if (*s).allow_update_cdf != 0 {
        let count: u32 = *cdf.offset(n_symbols as isize) as u32;
        let rate: u32 = (4 as u32)
            .wrapping_add(count >> 4 as i32)
            .wrapping_add((n_symbols > 2 as usize) as i32 as u32);
        let mut i: u32 = 0;
        i = 0 as u32;
        while i < val {
            let fresh1 = &raw mut *cdf.offset(i as isize);
            *fresh1 = (*fresh1 as i32 + (32768 - *cdf.offset(i as isize) as i32 >> rate)) as u16;
            i = i.wrapping_add(1);
        }
        while (i as usize) < n_symbols {
            let fresh2 = &raw mut *cdf.offset(i as isize);
            *fresh2 = (*fresh2 as i32 - (*cdf.offset(i as isize) as i32 >> rate)) as u16;
            i = i.wrapping_add(1);
        }
        *cdf.offset(n_symbols as isize) =
            count.wrapping_add((count < 32 as u32) as i32 as u32) as u16;
    }
    return val;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_msac_decode_bool_adapt_c"
)]
pub unsafe extern "C" fn dav1d_msac_decode_bool_adapt_c(s: *mut MsacContext, cdf: *mut u16) -> u32 {
    let bit: u32 = crate::simd::msac::dav1d_msac_decode_bool(s, *cdf as u32) as u32;
    if (*s).allow_update_cdf != 0 {
        let count: u32 = *cdf.offset(1) as u32;
        let rate: i32 = (4 as u32).wrapping_add(count >> 4) as i32;
        if bit != 0 {
            let fresh3 = &raw mut *cdf.offset(0);
            *fresh3 = (*fresh3 as i32 + (32768 - *cdf.offset(0) as i32 >> rate)) as u16;
        } else {
            let fresh4 = &raw mut *cdf.offset(0);
            *fresh4 = (*fresh4 as i32 - (*cdf.offset(0) as i32 >> rate)) as u16;
        }
        *cdf.offset(1) = count.wrapping_add((count < 32 as u32) as i32 as u32) as u16;
    }
    return bit;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_msac_decode_hi_tok_c"
)]
pub unsafe extern "C" fn dav1d_msac_decode_hi_tok_c(s: *mut MsacContext, cdf: *mut u16) -> u32 {
    let mut tok_br: u32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(s, cdf, 3 as usize);
    let mut tok: u32 = (3 as u32).wrapping_add(tok_br);
    if tok_br == 3 as u32 {
        tok_br = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(s, cdf, 3 as usize);
        tok = (6 as u32).wrapping_add(tok_br);
        if tok_br == 3 as u32 {
            tok_br = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(s, cdf, 3 as usize);
            tok = (9 as u32).wrapping_add(tok_br);
            if tok_br == 3 as u32 {
                tok = (12 as u32).wrapping_add(crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                    s, cdf, 3 as usize,
                ));
            }
        }
    }
    return tok;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_msac_init")]
pub unsafe extern "C" fn dav1d_msac_init(
    s: *mut MsacContext,
    data: *const u8,
    sz: usize,
    disable_cdf_update_flag: i32,
) {
    (*s).buf_pos = data;
    (*s).buf_end = data.offset(sz as isize);
    (*s).dif = 0 as ec_win;
    (*s).rng = 0x8000 as u32;
    (*s).cnt = -15;
    (*s).allow_update_cdf = (disable_cdf_update_flag == 0) as i32;
    ctx_refill(s);
}
