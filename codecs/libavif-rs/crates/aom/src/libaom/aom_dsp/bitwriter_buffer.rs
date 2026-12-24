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

// Ported from upstream/aom/aom_dsp/bitwriter_buffer.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

#[inline]
extern "C-unwind" fn recenter_nonneg(r: u16, v: u16) -> u16 {
    if v as i32 > (r as i32) << 1 {
        return v;
    } else if v as i32 >= r as i32 {
        return ((v as i32 - r as i32) << 1) as u16;
    } else {
        return (((r as i32 - v as i32) << 1) - 1) as u16;
    };
}
#[inline]
extern "C-unwind" fn recenter_finite_nonneg(n: u16, r: u16, v: u16) -> u16 {
    if (r as i32) << 1 <= n as i32 {
        return recenter_nonneg(r, v);
    } else {
        return recenter_nonneg(
            (n as i32 - 1 - r as i32) as u16,
            (n as i32 - 1 - v as i32) as u16,
        );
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
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_wb_is_byte_aligned"
)]
pub unsafe extern "C-unwind" fn aom_wb_is_byte_aligned(wb: *const aom_write_bit_buffer) -> i32 {
    return (((*wb).bit_offset).wrapping_rem(8 as u32) == 0 as u32) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_wb_bytes_written")]
pub unsafe extern "C-unwind" fn aom_wb_bytes_written(wb: *const aom_write_bit_buffer) -> u32 {
    return ((*wb).bit_offset)
        .wrapping_div(8 as u32)
        .wrapping_add((((*wb).bit_offset).wrapping_rem(8 as u32) > 0 as u32) as i32 as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_wb_write_bit")]
pub unsafe extern "C-unwind" fn aom_wb_write_bit(wb: *mut aom_write_bit_buffer, bit: i32) {
    let off: i32 = (*wb).bit_offset as i32;
    let p: i32 = off / 8;
    let q: i32 = 8 - 1 - off % 8;
    if q == 8 - 1 {
        *((*wb).bit_buffer).offset(p as isize) = (bit << q) as u8;
    } else {
        let fresh0 = &raw mut *((*wb).bit_buffer).offset(p as isize);
        *fresh0 = (*fresh0 as i32 & !(1 << q)) as u8;
        let fresh1 = &raw mut *((*wb).bit_buffer).offset(p as isize);
        *fresh1 = (*fresh1 as i32 | bit << q) as u8;
    }
    (*wb).bit_offset = (off + 1) as u32;
}
unsafe extern "C-unwind" fn overwrite_bit(wb: *mut aom_write_bit_buffer, bit: i32) {
    let off: i32 = (*wb).bit_offset as i32;
    let p: i32 = off / 8;
    let q: i32 = 8 - 1 - off % 8;
    let fresh2 = &raw mut *((*wb).bit_buffer).offset(p as isize);
    *fresh2 = (*fresh2 as i32 & !(1 << q)) as u8;
    let fresh3 = &raw mut *((*wb).bit_buffer).offset(p as isize);
    *fresh3 = (*fresh3 as i32 | bit << q) as u8;
    (*wb).bit_offset = (off + 1) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_wb_write_literal")]
pub unsafe extern "C-unwind" fn aom_wb_write_literal(
    wb: *mut aom_write_bit_buffer,
    data: i32,
    bits: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(bits <= 31) {
        crate::platform::ferrisma_assert_fail(
            b"bits <= 31\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/bitwriter_buffer.c\0" as *const u8 as *const core::ffi::c_char,
            55 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_wb_write_literal\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut bit: i32 = 0;
    bit = bits - 1;
    while bit >= 0 {
        aom_wb_write_bit(wb, data >> bit & 1);
        bit -= 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_wb_write_unsigned_literal"
)]
pub unsafe extern "C-unwind" fn aom_wb_write_unsigned_literal(
    wb: *mut aom_write_bit_buffer,
    data: u32,
    bits: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(bits <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"bits <= 32\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/bitwriter_buffer.c\0" as *const u8 as *const core::ffi::c_char,
            62 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"aom_wb_write_unsigned_literal\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut bit: i32 = 0;
    bit = bits - 1;
    while bit >= 0 {
        aom_wb_write_bit(wb, (data >> bit & 1 as u32) as i32);
        bit -= 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_wb_overwrite_literal"
)]
pub unsafe extern "C-unwind" fn aom_wb_overwrite_literal(
    wb: *mut aom_write_bit_buffer,
    data: i32,
    bits: i32,
) {
    let mut bit: i32 = 0;
    bit = bits - 1;
    while bit >= 0 {
        overwrite_bit(wb, data >> bit & 1);
        bit -= 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_wb_write_inv_signed_literal"
)]
pub unsafe extern "C-unwind" fn aom_wb_write_inv_signed_literal(
    wb: *mut aom_write_bit_buffer,
    data: i32,
    bits: i32,
) {
    aom_wb_write_literal(wb, data, bits + 1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_wb_write_uvlc")]
pub unsafe extern "C-unwind" fn aom_wb_write_uvlc(wb: *mut aom_write_bit_buffer, mut v: u32) {
    if cfg!(debug_assertions) as i32 != 0 && !(v != 4294967295 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"v != UINT32_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/bitwriter_buffer.c\0" as *const u8 as *const core::ffi::c_char,
            79 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"aom_wb_write_uvlc\0"))
                .as_ptr(),
        );
    } else {
    };
    v = v.wrapping_add(1);
    let leading_zeroes: i32 = get_msb(v as u32) as i32;
    aom_wb_write_literal(wb, 0, leading_zeroes);
    aom_wb_write_unsigned_literal(wb, v, leading_zeroes + 1);
}
unsafe extern "C-unwind" fn wb_write_primitive_quniform(
    wb: *mut aom_write_bit_buffer,
    n: u16,
    v: u16,
) {
    if n as i32 <= 1 {
        return;
    }
    let l: i32 = get_msb(n as u32) as i32 + 1;
    let m: i32 = (1 << l) - n as i32;
    if (v as i32) < m {
        aom_wb_write_literal(wb, v as i32, l - 1);
    } else {
        aom_wb_write_literal(wb, m + (v as i32 - m >> 1), l - 1);
        aom_wb_write_bit(wb, v as i32 - m & 1);
    };
}
unsafe extern "C-unwind" fn wb_write_primitive_subexpfin(
    wb: *mut aom_write_bit_buffer,
    n: u16,
    k: u16,
    v: u16,
) {
    let mut i: i32 = 0;
    let mut mk: i32 = 0;
    loop {
        let b: i32 = if i != 0 { k as i32 + i - 1 } else { k as i32 };
        let a: i32 = 1 << b;
        if n as i32 <= mk + 3 * a {
            wb_write_primitive_quniform(wb, (n as i32 - mk) as u16, (v as i32 - mk) as u16);
            break;
        } else {
            let t: i32 = (v as i32 >= mk + a) as i32;
            aom_wb_write_bit(wb, t);
            if t != 0 {
                i = i + 1;
                mk += a;
            } else {
                aom_wb_write_literal(wb, v as i32 - mk, b);
                break;
            }
        }
    }
}
unsafe extern "C-unwind" fn wb_write_primitive_refsubexpfin(
    wb: *mut aom_write_bit_buffer,
    n: u16,
    k: u16,
    ref_0: u16,
    v: u16,
) {
    wb_write_primitive_subexpfin(wb, n, k, recenter_finite_nonneg(n, ref_0, v));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_wb_write_signed_primitive_refsubexpfin"
)]
pub unsafe extern "C-unwind" fn aom_wb_write_signed_primitive_refsubexpfin(
    wb: *mut aom_write_bit_buffer,
    n: u16,
    k: u16,
    mut ref_0: i16,
    mut v: i16,
) {
    ref_0 = (ref_0 as i32 + (n as i32 - 1)) as i16;
    v = (v as i32 + (n as i32 - 1)) as i16;
    let scaled_n: u16 = (((n as i32) << 1) - 1) as u16;
    wb_write_primitive_refsubexpfin(wb, scaled_n, k, ref_0 as u16, v as u16);
}
