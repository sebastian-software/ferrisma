/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/binary_codes_reader.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::entdec::od_ec_decode_bool_q15;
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
#[inline]
unsafe extern "C-unwind" fn aom_read_(r: *mut aom_reader, prob: i32) -> i32 {
    let p: i32 = 0x7fffff - (prob << 15) + prob >> 8;
    let bit: i32 = od_ec_decode_bool_q15(&raw mut (*r).ec, p as u32);
    return bit;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_bit_(r: *mut aom_reader) -> i32 {
    let mut ret: i32 = 0;
    ret = aom_read_(r, 128);
    return ret;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_literal_(r: *mut aom_reader, bits: i32) -> i32 {
    let mut literal: i32 = 0;
    let mut bit: i32 = 0;
    bit = bits - 1;
    while bit >= 0 {
        literal |= aom_read_bit_(r) << bit;
        bit -= 1;
    }
    return literal;
}
#[inline]
extern "C-unwind" fn inv_recenter_nonneg(r: u16, v: u16) -> u16 {
    if v as i32 > (r as i32) << 1 {
        return v;
    } else if v as i32 & 1 == 0 {
        return ((v as i32 >> 1) + r as i32) as u16;
    } else {
        return (r as i32 - (v as i32 + 1 >> 1)) as u16;
    };
}
#[inline]
extern "C-unwind" fn inv_recenter_finite_nonneg(n: u16, r: u16, v: u16) -> u16 {
    if (r as i32) << 1 <= n as i32 {
        return inv_recenter_nonneg(r, v);
    } else {
        return (n as i32 - 1 - inv_recenter_nonneg((n as i32 - 1 - r as i32) as u16, v) as i32)
            as u16;
    };
}
unsafe extern "C-unwind" fn read_primitive_quniform_(r: *mut aom_reader, n: u16) -> u16 {
    if n as i32 <= 1 {
        return 0 as u16;
    }
    let l: i32 = get_msb(n as u32) as i32 + 1;
    let m: i32 = (1 << l) - n as i32;
    let v: i32 = aom_read_literal_(r, l - 1) as i32;
    return (if v < m {
        v
    } else {
        (v << 1) - m + aom_read_bit_(r)
    }) as u16;
}
unsafe extern "C-unwind" fn read_primitive_subexpfin_(r: *mut aom_reader, n: u16, k: u16) -> u16 {
    let mut i: i32 = 0;
    let mut mk: i32 = 0;
    loop {
        let b: i32 = if i != 0 { k as i32 + i - 1 } else { k as i32 };
        let a: i32 = 1 << b;
        if n as i32 <= mk + 3 * a {
            return (read_primitive_quniform_(r, (n as i32 - mk) as u16) as i32 + mk) as u16;
        }
        if aom_read_bit_(r) == 0 {
            return (aom_read_literal_(r, b) + mk) as u16;
        }
        i = i + 1;
        mk += a;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_read_primitive_refsubexpfin_"
)]
pub unsafe extern "C-unwind" fn aom_read_primitive_refsubexpfin_(
    r: *mut aom_reader,
    n: u16,
    k: u16,
    ref_0: u16,
) -> u16 {
    return inv_recenter_finite_nonneg(n, ref_0, read_primitive_subexpfin_(r, n, k));
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_aom_read_"
)]
pub unsafe extern "C-unwind" fn port_aom_inline_aom_read_(r: *mut aom_reader, prob: i32) -> i32 {
    aom_read_(r, prob)
}
