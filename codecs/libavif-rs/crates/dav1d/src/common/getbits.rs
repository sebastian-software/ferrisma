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

// Mechanically translated from upstream/dav1d/src/getbits.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

#[inline]
unsafe extern "C" fn clz(mask: u32) -> i32 {
    return mask.leading_zeros() as i32;
}
#[inline]
unsafe extern "C" fn ulog2(v: u32) -> i32 {
    return 31 ^ clz(v);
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
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_init_get_bits")]
pub unsafe extern "C" fn dav1d_init_get_bits(c: *mut GetBits, data: *const u8, sz: usize) {
    if (sz == 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"dav1d_init_get_bits\0",
            ))
            .as_ptr(),
            b"getbits.c\0" as *const u8 as *const core::ffi::c_char,
            39,
            b"sz\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    (*c).ptr_start = data;
    (*c).ptr = (*c).ptr_start;
    (*c).ptr_end = &*((*c).ptr_start).offset(sz as isize) as *const u8;
    (*c).state = 0 as u64;
    (*c).bits_left = 0;
    (*c).error = 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_get_bit")]
pub unsafe extern "C" fn dav1d_get_bit(c: *mut GetBits) -> u32 {
    if (*c).bits_left == 0 {
        if (*c).ptr >= (*c).ptr_end {
            (*c).error = 1;
        } else {
            let fresh0 = (*c).ptr;
            (*c).ptr = ((*c).ptr).offset(1);
            let state: u32 = *fresh0 as u32;
            (*c).bits_left = 7;
            (*c).state = (state as u64) << 57;
            return state >> 7;
        }
    }
    let state_0: u64 = (*c).state;
    (*c).bits_left -= 1;
    (*c).state = state_0 << 1;
    return (state_0 >> 63) as u32;
}
#[inline]
unsafe extern "C" fn refill(c: *mut GetBits, n: i32) {
    if !((*c).bits_left >= 0 && (*c).bits_left < 32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 7], [core::ffi::c_char; 7]>(*b"refill\0")).as_ptr(),
            b"getbits.c\0" as *const u8 as *const core::ffi::c_char,
            66,
            b"c->bits_left >= 0 && c->bits_left < 32\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut state: u32 = 0 as u32;
    loop {
        if (*c).ptr >= (*c).ptr_end {
            (*c).error = 1;
            if state != 0 {
                break;
            }
            return;
        } else {
            let fresh1 = (*c).ptr;
            (*c).ptr = ((*c).ptr).offset(1);
            state = state << 8 | *fresh1 as u32;
            (*c).bits_left += 8;
            if !(n > (*c).bits_left) {
                break;
            }
        }
    }
    (*c).state |= (state as u64) << 64 - (*c).bits_left;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_get_bits")]
pub unsafe extern "C" fn dav1d_get_bits(c: *mut GetBits, n: i32) -> u32 {
    if !(n > 0 && n <= 32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"dav1d_get_bits\0"))
                .as_ptr(),
            b"getbits.c\0" as *const u8 as *const core::ffi::c_char,
            92,
            b"n > 0 && n <= 32\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if n as u32 > (*c).bits_left as u32 {
        refill(c, n);
    }
    let state: u64 = (*c).state;
    (*c).bits_left -= n;
    (*c).state = state << n;
    return (state >> 64 - n) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_get_sbits")]
pub unsafe extern "C" fn dav1d_get_sbits(c: *mut GetBits, n: i32) -> i32 {
    if !(n > 0 && n <= 32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"dav1d_get_sbits\0"))
                .as_ptr(),
            b"getbits.c\0" as *const u8 as *const core::ffi::c_char,
            93,
            b"n > 0 && n <= 32\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if n as u32 > (*c).bits_left as u32 {
        refill(c, n);
    }
    let state: u64 = (*c).state;
    (*c).bits_left -= n;
    (*c).state = state << n;
    return (state as i64 >> 64 - n) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_get_uleb128")]
pub unsafe extern "C" fn dav1d_get_uleb128(c: *mut GetBits) -> u32 {
    let mut val: u64 = 0 as u64;
    let mut i: u32 = 0 as u32;
    let mut more: u32 = 0;
    loop {
        let v: i32 = dav1d_get_bits(c, 8) as i32;
        more = (v & 0x80) as u32;
        val |= ((v & 0x7f) as u64) << i;
        i = i.wrapping_add(7 as u32);
        if !(more != 0 && i < 56 as u32) {
            break;
        }
    }
    if val > u32::MAX as u64 || more != 0 {
        (*c).error = 1;
        return 0 as u32;
    }
    return val as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_get_uniform")]
pub unsafe extern "C" fn dav1d_get_uniform(c: *mut GetBits, max: u32) -> u32 {
    if !(max > 1 as u32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"dav1d_get_uniform\0"))
                .as_ptr(),
            b"getbits.c\0" as *const u8 as *const core::ffi::c_char,
            117,
            b"max > 1\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let l: i32 = ulog2(max) as i32 + 1;
    if !(l > 1) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"dav1d_get_uniform\0"))
                .as_ptr(),
            b"getbits.c\0" as *const u8 as *const core::ffi::c_char,
            119,
            b"l > 1\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let m: u32 = ((1 as u32) << l).wrapping_sub(max);
    let v: u32 = dav1d_get_bits(c, l - 1) as u32;
    return if v < m {
        v
    } else {
        (v << 1 as i32)
            .wrapping_sub(m)
            .wrapping_add(dav1d_get_bit(c))
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_get_vlc")]
pub unsafe extern "C" fn dav1d_get_vlc(c: *mut GetBits) -> u32 {
    if dav1d_get_bit(c) != 0 {
        return 0 as u32;
    }
    let mut n_bits: i32 = 0;
    loop {
        n_bits += 1;
        if n_bits == 32 {
            return u32::MAX;
        }
        if !(dav1d_get_bit(c) == 0) {
            break;
        }
    }
    return ((1 as u32) << n_bits)
        .wrapping_sub(1 as u32)
        .wrapping_add(dav1d_get_bits(c, n_bits));
}
unsafe extern "C" fn get_bits_subexp_u(c: *mut GetBits, ref_0: u32, n: u32) -> u32 {
    let mut v: u32 = 0 as u32;
    let mut i: i32 = 0;
    loop {
        let b: i32 = if i != 0 { 3 + i - 1 } else { 3 };
        if n < v.wrapping_add((3 * (1 << b)) as u32) {
            v = v.wrapping_add(dav1d_get_uniform(
                c,
                n.wrapping_sub(v).wrapping_add(1 as u32),
            ));
            break;
        } else if dav1d_get_bit(c) == 0 {
            v = v.wrapping_add(dav1d_get_bits(c, b));
            break;
        } else {
            v = v.wrapping_add((1 << b) as u32);
            i += 1;
        }
    }
    return if ref_0.wrapping_mul(2 as u32) <= n {
        inv_recenter(ref_0, v)
    } else {
        n.wrapping_sub(inv_recenter(n.wrapping_sub(ref_0), v))
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_get_bits_subexp")]
pub unsafe extern "C" fn dav1d_get_bits_subexp(c: *mut GetBits, ref_0: i32, n: u32) -> i32 {
    return get_bits_subexp_u(c, (ref_0 + (1 << n)) as u32, (2 << n) as u32) as i32 - (1 << n);
}
