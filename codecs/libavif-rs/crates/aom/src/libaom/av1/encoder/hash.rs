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

use core::mem::MaybeUninit;

use crate::av1::encoder::types::*;

pub const POLY: u32 = 0x82f63b78;

#[forbid(unsafe_code)]
pub(crate) mod safe {
    use core::mem::MaybeUninit;

    use super::POLY;

    pub(super) fn init_crc32c_table(table: &mut [[MaybeUninit<u32>; 256]; 8]) {
        let mut row0 = [0u32; 256];
        for n in 0..256usize {
            let mut crc = n as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ POLY
                } else {
                    crc >> 1
                };
            }
            row0[n] = crc;
            table[0][n].write(crc);
        }
        for n in 0..256usize {
            let mut crc = row0[n];
            for row in &mut table[1..8] {
                crc = row0[(crc & 0xff) as usize] ^ (crc >> 8);
                row[n].write(crc);
            }
        }
    }

    pub(crate) fn crc32c_value(table: &[[u32; 256]; 8], data: &[u8]) -> u32 {
        let mut crc: u64 = 0xffff_ffffu64;
        let chunks = data.chunks_exact(8);
        let rem = chunks.remainder();
        for chunk in chunks {
            let word = u64::from_le_bytes([
                chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
            ]);
            crc ^= word;
            crc = (table[7][(crc & 0xff) as usize]
                ^ table[6][((crc >> 8) & 0xff) as usize]
                ^ table[5][((crc >> 16) & 0xff) as usize]
                ^ table[4][((crc >> 24) & 0xff) as usize]
                ^ table[3][((crc >> 32) & 0xff) as usize]
                ^ table[2][((crc >> 40) & 0xff) as usize]
                ^ table[1][((crc >> 48) & 0xff) as usize]
                ^ table[0][(crc >> 56) as usize]) as u64;
        }
        for &byte in rem {
            crc = table[0][((crc ^ byte as u64) & 0xff) as usize] as u64 ^ (crc >> 8);
        }
        (crc as u32) ^ 0xffff_ffffu32
    }
}

// SAFETY: caller guarantees `p_crc32c` points to valid, aligned writable storage
// (which may be uninitialized) for a `CRC32C` struct.
pub unsafe extern "C-unwind" fn av1_crc32c_calculator_init(p_crc32c: *mut CRC32C) {
    let table_ptr = (&raw mut (*p_crc32c).table).cast::<[[MaybeUninit<u32>; 256]; 8]>();
    safe::init_crc32c_table(&mut *table_ptr);
}

// SAFETY: caller guarantees `c` points to an initialized `CRC32C` table and,
// when `len > 0`, `buf` points to at least `len` initialized readable bytes.
pub unsafe extern "C-unwind" fn av1_get_crc32c_value_c(
    c: *mut core::ffi::c_void,
    buf: *const u8,
    len: usize,
) -> u32 {
    let table = &(*(c as *const CRC32C)).table;
    let data = if len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(buf, len)
    };
    safe::crc32c_value(table, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crc32c_ref_bytewise(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ POLY
                } else {
                    crc >> 1
                };
            }
        }
        crc ^ 0xffff_ffffu32
    }

    #[test]
    fn crc32c_standard_check_value_and_unaligned_lengths() {
        let mut uninit = MaybeUninit::<CRC32C>::uninit();
        // SAFETY: `uninit` provides valid writable storage for `CRC32C`.
        let calc = unsafe {
            av1_crc32c_calculator_init(uninit.as_mut_ptr());
            uninit.assume_init()
        };

        // Standard Castagnoli check value for "123456789" is 0xe3069283.
        assert_eq!(safe::crc32c_value(&calc.table, b"123456789"), 0xe306_9283);

        let mut buf = [0u8; 64];
        for (i, b) in buf.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(37).wrapping_add(11);
        }
        let mut calc_mut = calc;
        for offset in 0..8usize {
            for len in 0..=(64 - offset) {
                let slice = &buf[offset..offset + len];
                let expected = crc32c_ref_bytewise(slice);
                // SAFETY: `calc_mut` is initialized and `slice` has `len` readable bytes.
                let got = unsafe {
                    av1_get_crc32c_value_c(
                        (&raw mut calc_mut).cast::<core::ffi::c_void>(),
                        slice.as_ptr(),
                        len,
                    )
                };
                assert_eq!(got, expected, "mismatch at offset={offset}, len={len}");
            }
        }
    }
}
