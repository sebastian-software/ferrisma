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

// Ported from upstream/aom/aom_dsp/bitreader_buffer.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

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
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_rb_bytes_read")]
pub unsafe extern "C-unwind" fn aom_rb_bytes_read(rb: *const aom_read_bit_buffer) -> usize {
    return (((*rb).bit_offset).wrapping_add(7 as u32) >> 3) as usize;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_rb_read_bit")]
pub unsafe extern "C-unwind" fn aom_rb_read_bit(rb: *mut aom_read_bit_buffer) -> i32 {
    let off: u32 = (*rb).bit_offset;
    let p: u32 = off >> 3;
    let q: i32 = 7 - (off & 0x7 as u32) as i32;
    if ((*rb).bit_buffer).offset(p as isize) < (*rb).bit_buffer_end {
        let bit: i32 = *((*rb).bit_buffer).offset(p as isize) as i32 >> q & 1;
        (*rb).bit_offset = off.wrapping_add(1 as u32);
        return bit;
    } else {
        if ((*rb).error_handler).is_some() {
            ((*rb).error_handler).expect("non-null function pointer")((*rb).error_handler_data);
        }
        return 0;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_rb_read_literal")]
pub unsafe extern "C-unwind" fn aom_rb_read_literal(
    rb: *mut aom_read_bit_buffer,
    bits: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(bits <= 31) {
        crate::platform::ferrisma_assert_fail(
            b"bits <= 31\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/bitreader_buffer.c\0" as *const u8 as *const core::ffi::c_char,
            40 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"aom_rb_read_literal\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut value: i32 = 0;
    let mut bit: i32 = 0;
    bit = bits - 1;
    while bit >= 0 {
        value |= aom_rb_read_bit(rb) << bit;
        bit -= 1;
    }
    return value;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_rb_read_unsigned_literal"
)]
pub unsafe extern "C-unwind" fn aom_rb_read_unsigned_literal(
    rb: *mut aom_read_bit_buffer,
    bits: i32,
) -> u32 {
    if cfg!(debug_assertions) as i32 != 0 && !(bits <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"bits <= 32\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/bitreader_buffer.c\0" as *const u8 as *const core::ffi::c_char,
            48 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"aom_rb_read_unsigned_literal\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut value: u32 = 0 as u32;
    let mut bit: i32 = 0;
    bit = bits - 1;
    while bit >= 0 {
        value |= (aom_rb_read_bit(rb) as u32) << bit;
        bit -= 1;
    }
    return value;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_rb_read_inv_signed_literal"
)]
pub unsafe extern "C-unwind" fn aom_rb_read_inv_signed_literal(
    rb: *mut aom_read_bit_buffer,
    bits: i32,
) -> i32 {
    let nbits: i32 = (::core::mem::size_of::<u32>() as usize)
        .wrapping_mul(8 as usize)
        .wrapping_sub(bits as usize)
        .wrapping_sub(1 as usize) as i32;
    let value: u32 = (aom_rb_read_literal(rb, bits + 1) as u32) << nbits;
    return value as i32 >> nbits;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_rb_read_uvlc")]
pub unsafe extern "C-unwind" fn aom_rb_read_uvlc(rb: *mut aom_read_bit_buffer) -> u32 {
    let mut leading_zeros: i32 = 0;
    while leading_zeros < 32 && aom_rb_read_bit(rb) == 0 {
        leading_zeros += 1;
    }
    if leading_zeros == 32 {
        return u32::MAX as u32;
    }
    let base: u32 = ((1 as u32) << leading_zeros).wrapping_sub(1 as u32);
    let value: u32 = aom_rb_read_literal(rb, leading_zeros) as u32;
    return base.wrapping_add(value);
}
unsafe extern "C-unwind" fn aom_rb_read_primitive_quniform(
    rb: *mut aom_read_bit_buffer,
    n: u16,
) -> u16 {
    if n as i32 <= 1 {
        return 0 as u16;
    }
    let l: i32 = get_msb(n as u32) as i32 + 1;
    let m: i32 = (1 << l) - n as i32;
    let v: i32 = aom_rb_read_literal(rb, l - 1) as i32;
    return (if v < m {
        v
    } else {
        (v << 1) - m + aom_rb_read_bit(rb)
    }) as u16;
}
unsafe extern "C-unwind" fn aom_rb_read_primitive_subexpfin(
    rb: *mut aom_read_bit_buffer,
    n: u16,
    k: u16,
) -> u16 {
    let mut i: i32 = 0;
    let mut mk: i32 = 0;
    loop {
        let b: i32 = if i != 0 { k as i32 + i - 1 } else { k as i32 };
        let a: i32 = 1 << b;
        if n as i32 <= mk + 3 * a {
            return (aom_rb_read_primitive_quniform(rb, (n as i32 - mk) as u16) as i32 + mk) as u16;
        }
        if aom_rb_read_bit(rb) == 0 {
            return (aom_rb_read_literal(rb, b) + mk) as u16;
        }
        i = i + 1;
        mk += a;
    }
}
unsafe extern "C-unwind" fn aom_rb_read_primitive_refsubexpfin(
    rb: *mut aom_read_bit_buffer,
    n: u16,
    k: u16,
    ref_0: u16,
) -> u16 {
    return inv_recenter_finite_nonneg(n, ref_0, aom_rb_read_primitive_subexpfin(rb, n, k));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_rb_read_signed_primitive_refsubexpfin"
)]
pub unsafe extern "C-unwind" fn aom_rb_read_signed_primitive_refsubexpfin(
    rb: *mut aom_read_bit_buffer,
    n: u16,
    k: u16,
    mut ref_0: i16,
) -> i16 {
    ref_0 = (ref_0 as i32 + (n as i32 - 1)) as i16;
    let scaled_n: u16 = (((n as i32) << 1) - 1) as u16;
    return (aom_rb_read_primitive_refsubexpfin(rb, scaled_n, k, ref_0 as u16) as i32 - n as i32 + 1)
        as i16;
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_get_msb"
)]
pub unsafe extern "C-unwind" fn port_aom_inline_get_msb(n: u32) -> i32 {
    get_msb(n)
}
