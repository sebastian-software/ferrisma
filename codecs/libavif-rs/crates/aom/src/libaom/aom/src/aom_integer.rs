/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom/src/aom_integer.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

static kMaximumLeb128Size: usize = 8 as usize;
static kLeb128ByteMask: u8 = 0x7f as u8;
static kMaximumLeb128Value: u64 = u32::MAX as u64;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_uleb_size_in_bytes"
)]
pub extern "C-unwind" fn aom_uleb_size_in_bytes(mut value: u64) -> usize {
    let mut size: usize = 0 as usize;
    loop {
        size = size.wrapping_add(1);
        value >>= 7;
        if !(value != 0 as u64) {
            break;
        }
    }
    return size;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_uleb_decode")]
pub unsafe extern "C-unwind" fn aom_uleb_decode(
    buffer: *const u8,
    available: usize,
    value: *mut u64,
    length: *mut usize,
) -> i32 {
    if !buffer.is_null() && !value.is_null() {
        *value = 0 as u64;
        let mut i: usize = 0 as usize;
        while i < kMaximumLeb128Size && i < available {
            let decoded_byte: u8 =
                (*buffer.offset(i as isize) as i32 & kLeb128ByteMask as i32) as u8;
            *value |= (decoded_byte as u64) << i.wrapping_mul(7 as usize);
            if *buffer.offset(i as isize) as i32 >> 7 == 0 {
                if !length.is_null() {
                    *length = i.wrapping_add(1 as usize);
                }
                if *value > u32::MAX as u64 {
                    return -1;
                }
                return 0;
            }
            i = i.wrapping_add(1);
        }
    }
    return -1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_uleb_encode")]
pub unsafe extern "C-unwind" fn aom_uleb_encode(
    mut value: u64,
    available: usize,
    coded_value: *mut u8,
    coded_size: *mut usize,
) -> i32 {
    let leb_size: usize = aom_uleb_size_in_bytes(value) as usize;
    if value > kMaximumLeb128Value
        || leb_size > kMaximumLeb128Size
        || leb_size > available
        || coded_value.is_null()
        || coded_size.is_null()
    {
        return -1;
    }
    let mut i: usize = 0 as usize;
    while i < leb_size {
        let mut byte: u8 = (value & 0x7f as u64) as u8;
        value >>= 7;
        if value != 0 as u64 {
            byte = (byte as i32 | 0x80) as u8;
        }
        *coded_value.offset(i as isize) = byte;
        i = i.wrapping_add(1);
    }
    *coded_size = leb_size;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_uleb_encode_fixed_size"
)]
pub unsafe extern "C-unwind" fn aom_uleb_encode_fixed_size(
    mut value: u64,
    available: usize,
    pad_to_size: usize,
    coded_value: *mut u8,
    coded_size: *mut usize,
) -> i32 {
    if value > kMaximumLeb128Value
        || coded_value.is_null()
        || coded_size.is_null()
        || available < pad_to_size
        || pad_to_size > kMaximumLeb128Size
    {
        return -1;
    }
    let limit: u64 = (1 as u64) << (7 as usize).wrapping_mul(pad_to_size);
    if value >= limit {
        return -1;
    }
    let mut i: usize = 0 as usize;
    while i < pad_to_size {
        let mut byte: u8 = (value & 0x7f as u64) as u8;
        value >>= 7;
        if i < pad_to_size.wrapping_sub(1 as usize) {
            byte = (byte as i32 | 0x80) as u8;
        }
        *coded_value.offset(i as isize) = byte;
        i = i.wrapping_add(1);
    }
    if cfg!(debug_assertions) as i32 != 0 && !(value == 0 as u64) {
        crate::platform::ferrisma_assert_fail(
            b"value == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom/src/aom_integer.c\0" as *const u8 as *const core::ffi::c_char,
            101 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"aom_uleb_encode_fixed_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    *coded_size = pad_to_size;
    return 0;
}
