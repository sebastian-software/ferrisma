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

// Ported from upstream/aom/aom_dsp/entenc.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::entcode::od_ec_tell_frac;
use crate::types::*;
use libc::{free, malloc, memcpy, realloc};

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
#[inline]
extern "C-unwind" fn BSwap64(x: u64) -> u64 {
    return x.swap_bytes();
}
#[inline]
unsafe extern "C-unwind" fn propagate_carry_bwd(buf: *mut u8, mut offs: u32) {
    let mut sum: u16 = 0;
    let mut carry: u16 = 1 as u16;
    loop {
        sum = (*buf.offset(offs as isize) as u16 as i32 + 1) as u16;
        let fresh0 = offs;
        offs = offs.wrapping_sub(1);
        *buf.offset(fresh0 as isize) = sum as u8;
        carry = (sum as i32 >> 8) as u16;
        if !(carry != 0) {
            break;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn write_enc_data_to_out_buf(
    out: *mut u8,
    offs: u32,
    output: u64,
    carry: u64,
    enc_offs: *mut u32,
    num_bytes_ready: u8,
) {
    let reg: u64 = BSwap64(output << ((8 - num_bytes_ready as i32) << 3)) as u64;
    memcpy(
        &raw mut *out.offset(offs as isize) as *mut u8 as *mut core::ffi::c_void,
        &reg as *const u64 as *const core::ffi::c_void,
        8 as usize,
    );
    if carry != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(offs > 0 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"offs > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/aom_dsp/entenc.h\0" as *const u8 as *const core::ffi::c_char,
                95 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"write_enc_data_to_out_buf\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        propagate_carry_bwd(out, offs.wrapping_sub(1 as u32));
    }
    *enc_offs = offs.wrapping_add(num_bytes_ready as u32);
}
unsafe extern "C-unwind" fn od_ec_enc_normalize(
    enc: *mut od_ec_enc,
    mut low: od_ec_enc_window,
    rng: u32,
) {
    let mut d: i32 = 0;
    let mut c: i32 = 0;
    let mut s: i32 = 0;
    if (*enc).error != 0 {
        return;
    }
    c = (*enc).cnt as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(rng <= 65535 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"rng <= 65535U\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
            63 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"od_ec_enc_normalize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    d = 16 - (1 + get_msb(rng));
    s = c + d;
    if s >= 40 {
        let mut out: *mut u8 = (*enc).buf;
        let mut storage: u32 = (*enc).storage;
        let offs: u32 = (*enc).offs;
        if offs.wrapping_add(8 as u32) > storage {
            storage = (2 as u32).wrapping_mul(storage).wrapping_add(8 as u32);
            out = realloc(
                out as *mut core::ffi::c_void,
                (::core::mem::size_of::<u8>() as usize).wrapping_mul(storage as usize),
            ) as *mut u8;
            if out.is_null() {
                (*enc).error = -1;
                return;
            }
            (*enc).buf = out;
            (*enc).storage = storage;
        }
        let num_bytes_ready: u8 = ((s >> 3) + 1) as u8;
        c += 24 - ((num_bytes_ready as i32) << 3);
        let mut output: u64 = low as u64 >> c;
        low = low & ((1 as od_ec_enc_window) << c).wrapping_sub(1 as od_ec_enc_window);
        let mut mask: u64 = (1 as u64) << ((num_bytes_ready as i32) << 3);
        let carry: u64 = output & mask;
        mask = mask.wrapping_sub(0x1 as u64);
        output = output & mask;
        write_enc_data_to_out_buf(
            out,
            offs,
            output,
            carry,
            &raw mut (*enc).offs,
            num_bytes_ready,
        );
        s = c + d - 24;
    }
    (*enc).low = low << d;
    (*enc).rng = (rng << d) as u16;
    (*enc).cnt = s as i16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_enc_init")]
pub unsafe extern "C-unwind" fn od_ec_enc_init(enc: *mut od_ec_enc, size: u32) {
    od_ec_enc_reset(enc);
    (*enc).buf =
        malloc((::core::mem::size_of::<u8>() as usize).wrapping_mul(size as usize)) as *mut u8;
    (*enc).storage = size;
    if size > 0 as u32 && ((*enc).buf).is_null() {
        (*enc).storage = 0 as u32;
        (*enc).error = -1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_enc_reset")]
pub unsafe extern "C-unwind" fn od_ec_enc_reset(enc: *mut od_ec_enc) {
    (*enc).offs = 0 as u32;
    (*enc).low = 0 as od_ec_enc_window;
    (*enc).rng = 0x8000 as u16;
    (*enc).cnt = -9 as i16;
    (*enc).error = 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_enc_clear")]
pub unsafe extern "C-unwind" fn od_ec_enc_clear(enc: *mut od_ec_enc) {
    free((*enc).buf as *mut core::ffi::c_void);
}
unsafe extern "C-unwind" fn od_ec_encode_q15(
    enc: *mut od_ec_enc,
    fl: u32,
    fh: u32,
    s: i32,
    nsyms: i32,
) {
    let mut l: od_ec_enc_window = 0;
    let mut r: u32 = 0;
    let mut u: u32 = 0;
    let mut v: u32 = 0;
    l = (*enc).low;
    r = (*enc).rng as u32;
    if cfg!(debug_assertions) as i32 != 0 && !(32768 as u32 <= r) {
        crate::platform::ferrisma_assert_fail(
            b"32768U <= r\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
            168 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"od_ec_encode_q15\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(fh <= fl) {
        crate::platform::ferrisma_assert_fail(
            b"fh <= fl\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
            169 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"od_ec_encode_q15\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(fl <= 32768 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"fl <= 32768U\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
            170 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"od_ec_encode_q15\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(7 - 6 >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"7 - EC_PROB_SHIFT >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
            171 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"od_ec_encode_q15\0"))
                .as_ptr(),
        );
    } else {
    };
    let N: i32 = nsyms - 1;
    if fl < CDF_PROB_TOP as u32 {
        u = ((r as u32 >> 8 as i32).wrapping_mul((fl >> EC_PROB_SHIFT) as u32) >> 7 - EC_PROB_SHIFT)
            .wrapping_add((EC_MIN_PROB * (N - (s - 1))) as u32) as u32;
        v = ((r as u32 >> 8 as i32).wrapping_mul((fh >> EC_PROB_SHIFT) as u32) >> 7 - EC_PROB_SHIFT)
            .wrapping_add((EC_MIN_PROB * (N - (s + 0))) as u32) as u32;
        l = l.wrapping_add(r.wrapping_sub(u) as od_ec_enc_window);
        r = u.wrapping_sub(v);
    } else {
        r = r.wrapping_sub(
            ((r as u32 >> 8 as i32).wrapping_mul((fh >> EC_PROB_SHIFT) as u32) >> 7 - EC_PROB_SHIFT)
                .wrapping_add((EC_MIN_PROB * (N - (s + 0))) as u32) as u32,
        );
    }
    od_ec_enc_normalize(enc, l, r);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_encode_bool_q15")]
pub unsafe extern "C-unwind" fn od_ec_encode_bool_q15(enc: *mut od_ec_enc, val: i32, f: u32) {
    let mut l: od_ec_enc_window = 0;
    let mut r: u32 = 0;
    let mut v: u32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !((0 as u32) < f) {
        crate::platform::ferrisma_assert_fail(
            b"0 < f\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
            198 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"od_ec_encode_bool_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(f < 32768 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"f < 32768U\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
            199 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"od_ec_encode_bool_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    l = (*enc).low;
    r = (*enc).rng as u32;
    if cfg!(debug_assertions) as i32 != 0 && !(32768 as u32 <= r) {
        crate::platform::ferrisma_assert_fail(
            b"32768U <= r\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
            202 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"od_ec_encode_bool_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    v = ((r as u32 >> 8 as i32).wrapping_mul((f >> EC_PROB_SHIFT) as u32) >> 7 - EC_PROB_SHIFT)
        as u32;
    v = v.wrapping_add(EC_MIN_PROB as u32);
    if val != 0 {
        l = l.wrapping_add(r.wrapping_sub(v) as od_ec_enc_window);
    }
    r = if val != 0 { v } else { r.wrapping_sub(v) };
    od_ec_enc_normalize(enc, l, r);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_encode_cdf_q15")]
pub unsafe extern "C-unwind" fn od_ec_encode_cdf_q15(
    enc: *mut od_ec_enc,
    s: i32,
    icdf: *const u16,
    nsyms: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(s >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"s >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
            225 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"od_ec_encode_cdf_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(s < nsyms) {
        crate::platform::ferrisma_assert_fail(
            b"s < nsyms\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
            226 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"od_ec_encode_cdf_q15\0",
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
            b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
            227 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"od_ec_encode_cdf_q15\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    od_ec_encode_q15(
        enc,
        (if s > 0 {
            *icdf.offset((s - 1) as isize) as i32
        } else {
            CDF_PROB_TOP - 0
        }) as u32,
        *icdf.offset(s as isize) as u32,
        s,
        nsyms,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_enc_done")]
pub unsafe extern "C-unwind" fn od_ec_enc_done(enc: *mut od_ec_enc, nbytes: *mut u32) -> *mut u8 {
    let mut out: *mut u8 = 0 as *mut u8;
    let mut storage: u32 = 0;
    let mut offs: u32 = 0;
    let mut m: od_ec_enc_window = 0;
    let mut e: od_ec_enc_window = 0;
    let mut l: od_ec_enc_window = 0;
    let mut c: i32 = 0;
    let mut s: i32 = 0;
    if (*enc).error != 0 {
        return 0 as *mut u8;
    }
    l = (*enc).low;
    c = (*enc).cnt as i32;
    s = 10;
    m = 0x3fff as od_ec_enc_window;
    e = l.wrapping_add(m) & !m | m.wrapping_add(1 as od_ec_enc_window);
    s += c;
    offs = (*enc).offs;
    out = (*enc).buf;
    storage = (*enc).storage;
    let s_bits: i32 = s + 7 >> 3;
    let b: i32 = if s_bits > 0 { s_bits } else { 0 };
    if offs.wrapping_add(b as u32) > storage {
        storage = offs.wrapping_add(b as u32);
        out = realloc(
            out as *mut core::ffi::c_void,
            (::core::mem::size_of::<u8>() as usize).wrapping_mul(storage as usize),
        ) as *mut u8;
        if out.is_null() {
            (*enc).error = -1;
            return 0 as *mut u8;
        }
        (*enc).buf = out;
        (*enc).storage = storage;
    }
    if s > 0 {
        let mut n: u64 = 0;
        n = ((1 as u64) << c + 16 as i32).wrapping_sub(1 as u64);
        loop {
            if cfg!(debug_assertions) as i32 != 0 && !(offs < storage) {
                crate::platform::ferrisma_assert_fail(
                    b"offs < storage\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
                    293 as u32,
                    (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                        *b"od_ec_enc_done\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let val: u16 = (e >> c + 16) as u16;
            *out.offset(offs as isize) = (val as i32 & 0xff) as u8;
            if val as i32 & 0x100 != 0 {
                if cfg!(debug_assertions) as i32 != 0 && !(offs > 0 as u32) {
                    crate::platform::ferrisma_assert_fail(
                        b"offs > 0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/aom_dsp/entenc.c\0" as *const u8 as *const core::ffi::c_char,
                        297 as u32,
                        (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                            *b"od_ec_enc_done\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                propagate_carry_bwd(out, offs.wrapping_sub(1 as u32));
            }
            offs = offs.wrapping_add(1);
            e &= n;
            s -= 8;
            c -= 8;
            n >>= 8;
            if !(s > 0) {
                break;
            }
        }
    }
    *nbytes = offs;
    return out;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_enc_tell")]
pub unsafe extern "C-unwind" fn od_ec_enc_tell(enc: *const od_ec_enc) -> i32 {
    return (((*enc).cnt as i32 + 10) as u32).wrapping_add(((*enc).offs).wrapping_mul(8 as u32))
        as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_enc_tell_frac")]
pub unsafe extern "C-unwind" fn od_ec_enc_tell_frac(enc: *const od_ec_enc) -> u32 {
    return od_ec_tell_frac(od_ec_enc_tell(enc) as u32, (*enc).rng as u32);
}
