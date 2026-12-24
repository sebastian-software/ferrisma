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

// Ported from upstream/aom/av1/encoder/hash.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::encoder::types::*;

pub const POLY: u32 = 0x82f63b78 as u32;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_crc32c_calculator_init"
)]
pub unsafe extern "C-unwind" fn av1_crc32c_calculator_init(p_crc32c: *mut CRC32C) {
    let mut crc: u32 = 0;
    let mut n: i32 = 0;
    while n < 256 {
        crc = n as u32;
        crc = if crc & 1 as u32 != 0 {
            crc >> 1 ^ POLY as u32
        } else {
            crc >> 1
        };
        crc = if crc & 1 as u32 != 0 {
            crc >> 1 ^ POLY as u32
        } else {
            crc >> 1
        };
        crc = if crc & 1 as u32 != 0 {
            crc >> 1 ^ POLY as u32
        } else {
            crc >> 1
        };
        crc = if crc & 1 as u32 != 0 {
            crc >> 1 ^ POLY as u32
        } else {
            crc >> 1
        };
        crc = if crc & 1 as u32 != 0 {
            crc >> 1 ^ POLY as u32
        } else {
            crc >> 1
        };
        crc = if crc & 1 as u32 != 0 {
            crc >> 1 ^ POLY as u32
        } else {
            crc >> 1
        };
        crc = if crc & 1 as u32 != 0 {
            crc >> 1 ^ POLY as u32
        } else {
            crc >> 1
        };
        crc = if crc & 1 as u32 != 0 {
            crc >> 1 ^ POLY as u32
        } else {
            crc >> 1
        };
        (*p_crc32c).table[0][n as usize] = crc;
        n += 1;
    }
    let mut n_0: i32 = 0;
    while n_0 < 256 {
        crc = (*p_crc32c).table[0][n_0 as usize];
        let mut k: i32 = 1;
        while k < 8 {
            crc = (*p_crc32c).table[0][(crc & 0xff as u32) as usize] ^ crc >> 8;
            (*p_crc32c).table[k as usize][n_0 as usize] = crc;
            k += 1;
        }
        n_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_crc32c_value_c"
)]
pub unsafe extern "C-unwind" fn av1_get_crc32c_value_c(
    c: *mut core::ffi::c_void,
    buf: *const u8,
    mut len: usize,
) -> u32 {
    let mut next: *const u8 = buf;
    let mut crc: u64 = 0;
    let p: *mut CRC32C = c as *mut CRC32C;
    crc = (0 as u32 ^ 0xffffffff as u32) as u64;
    while len != 0 && next as usize & 7 as usize != 0 as usize {
        let fresh0 = next;
        next = next.offset(1);
        crc = (*p).table[0][((crc ^ *fresh0 as u64) & 0xff as u64) as usize] as u64 ^ crc >> 8;
        len = len.wrapping_sub(1);
    }
    while len >= 8 as usize {
        crc ^= *(next as *mut u64);
        crc = ((*p).table[7][(crc & 0xff as u64) as usize]
            ^ (*p).table[6][(crc >> 8 & 0xff as u64) as usize]
            ^ (*p).table[5][(crc >> 16 & 0xff as u64) as usize]
            ^ (*p).table[4][(crc >> 24 & 0xff as u64) as usize]
            ^ (*p).table[3][(crc >> 32 & 0xff as u64) as usize]
            ^ (*p).table[2][(crc >> 40 & 0xff as u64) as usize]
            ^ (*p).table[1][(crc >> 48 & 0xff as u64) as usize]
            ^ (*p).table[0][(crc >> 56) as usize]) as u64;
        next = next.offset(8);
        len = len.wrapping_sub(8 as usize);
    }
    while len != 0 {
        let fresh1 = next;
        next = next.offset(1);
        crc = (*p).table[0][((crc ^ *fresh1 as u64) & 0xff as u64) as usize] as u64 ^ crc >> 8;
        len = len.wrapping_sub(1);
    }
    return crc as u32 ^ 0xffffffff as u32;
}
