// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/command.{h,c}.

#![forbid(unsafe_code)]

use super::super::constants::{BROTLI_NUM_DISTANCE_SHORT_CODES, BROTLI_NUM_INS_COPY_CODES};
use super::fast_log::log2_floor_non_zero;
use super::params::BrotliDistanceParams;
use super::prefix::prefix_encode_copy_distance;

pub(crate) const K_BROTLI_INS_BASE: [u32; BROTLI_NUM_INS_COPY_CODES as usize] = [
    0, 1, 2, 3, 4, 5, 6, 8, 10, 14, 18, 26, 34, 50, 66, 98, 130, 194, 322, 578, 1090, 2114, 6210,
    22594,
];

pub(crate) const K_BROTLI_INS_EXTRA: [u32; BROTLI_NUM_INS_COPY_CODES as usize] = [
    0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 7, 8, 9, 10, 12, 14, 24,
];

pub(crate) const K_BROTLI_COPY_BASE: [u32; BROTLI_NUM_INS_COPY_CODES as usize] = [
    2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 14, 18, 22, 30, 38, 54, 70, 102, 134, 198, 326, 582, 1094, 2118,
];

pub(crate) const K_BROTLI_COPY_EXTRA: [u32; BROTLI_NUM_INS_COPY_CODES as usize] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 7, 8, 9, 10, 24,
];

#[inline]
pub(crate) fn get_insert_length_code(insertlen: usize) -> u16 {
    if insertlen < 6 {
        insertlen as u16
    } else if insertlen < 130 {
        let nbits = log2_floor_non_zero(insertlen - 2) - 1;
        (((nbits << 1) as usize) + ((insertlen - 2) >> nbits) + 2) as u16
    } else if insertlen < 2114 {
        (log2_floor_non_zero(insertlen - 66) + 10) as u16
    } else if insertlen < 6210 {
        21
    } else if insertlen < 22594 {
        22
    } else {
        23
    }
}

#[inline]
pub(crate) fn get_copy_length_code(copylen: usize) -> u16 {
    if copylen < 10 {
        (copylen - 2) as u16
    } else if copylen < 134 {
        let nbits = log2_floor_non_zero(copylen - 6) - 1;
        (((nbits << 1) as usize) + ((copylen - 6) >> nbits) + 4) as u16
    } else if copylen < 2118 {
        (log2_floor_non_zero(copylen - 70) + 12) as u16
    } else {
        23
    }
}

#[inline]
pub(crate) fn combine_length_codes(inscode: u16, copycode: u16, use_last_distance: bool) -> u16 {
    let bits64 = (copycode & 0x7) | ((inscode & 0x7) << 3);
    if use_last_distance && inscode < 8 && copycode < 16 {
        if copycode < 8 { bits64 } else { bits64 | 64 }
    } else {
        let offset = 2u32 * ((u32::from(copycode) >> 3) + 3 * (u32::from(inscode) >> 3));
        let offset = (offset << 5) + 0x40 + ((0x520D40u32 >> offset) & 0xC0);
        (offset as u16) | bits64
    }
}

#[inline]
pub(crate) fn get_length_code(insertlen: usize, copylen: usize, use_last_distance: bool) -> u16 {
    let inscode = get_insert_length_code(insertlen);
    let copycode = get_copy_length_code(copylen);
    combine_length_codes(inscode, copycode, use_last_distance)
}

#[inline]
pub(crate) fn get_insert_base(inscode: u16) -> u32 {
    K_BROTLI_INS_BASE[inscode as usize]
}

#[inline]
pub(crate) fn get_insert_extra(inscode: u16) -> u32 {
    K_BROTLI_INS_EXTRA[inscode as usize]
}

#[inline]
pub(crate) fn get_copy_base(copycode: u16) -> u32 {
    K_BROTLI_COPY_BASE[copycode as usize]
}

#[inline]
pub(crate) fn get_copy_extra(copycode: u16) -> u32 {
    K_BROTLI_COPY_EXTRA[copycode as usize]
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct Command {
    pub(crate) insert_len: u32,
    /// Low 25 bits: `copy_len`; high 7 bits: `copy_code - copy_len` (signed 7-bit).
    pub(crate) copy_len: u32,
    pub(crate) dist_extra: u32,
    pub(crate) cmd_prefix: u16,
    /// Low 10 bits: distance code; high 6 bits: number of extra bits.
    pub(crate) dist_prefix: u16,
}

impl Command {
    #[inline]
    pub(crate) fn init(
        dist: &BrotliDistanceParams,
        insertlen: usize,
        copylen: usize,
        copylen_code_delta: i32,
        distance_code: usize,
    ) -> Self {
        let delta = u32::from((copylen_code_delta as i8) as u8);
        let (dist_prefix, dist_extra) = prefix_encode_copy_distance(
            distance_code,
            dist.num_direct_distance_codes as usize,
            dist.distance_postfix_bits as usize,
        );
        let cmd_prefix = get_length_code(
            insertlen,
            (copylen as isize + copylen_code_delta as isize) as usize,
            (dist_prefix & 0x3FF) == 0,
        );
        Self {
            insert_len: insertlen as u32,
            copy_len: (copylen as u32) | (delta << 25),
            dist_extra,
            cmd_prefix,
            dist_prefix,
        }
    }

    #[inline]
    pub(crate) fn init_insert(insertlen: usize) -> Self {
        Self {
            insert_len: insertlen as u32,
            copy_len: 4 << 25,
            dist_extra: 0,
            dist_prefix: BROTLI_NUM_DISTANCE_SHORT_CODES as u16,
            cmd_prefix: get_length_code(insertlen, 4, false),
        }
    }

    #[inline]
    pub(crate) fn restore_distance_code(&self, dist: &BrotliDistanceParams) -> u32 {
        let dcode = u32::from(self.dist_prefix & 0x3FF);
        if dcode < BROTLI_NUM_DISTANCE_SHORT_CODES + dist.num_direct_distance_codes {
            dcode
        } else {
            let nbits = u32::from(self.dist_prefix >> 10);
            let extra = self.dist_extra;
            let postfix_mask = (1u32 << dist.distance_postfix_bits) - 1;
            let base = dcode - dist.num_direct_distance_codes - BROTLI_NUM_DISTANCE_SHORT_CODES;
            let hcode = base >> dist.distance_postfix_bits;
            let lcode = base & postfix_mask;
            let offset = ((2u32 + (hcode & 1)) << nbits) - 4;
            ((offset + extra) << dist.distance_postfix_bits)
                + lcode
                + dist.num_direct_distance_codes
                + BROTLI_NUM_DISTANCE_SHORT_CODES
        }
    }

    #[inline]
    pub(crate) fn distance_context(&self) -> u32 {
        let r = u32::from(self.cmd_prefix >> 6);
        let c = u32::from(self.cmd_prefix & 7);
        if (r == 0 || r == 2 || r == 4 || r == 7) && c <= 2 {
            c
        } else {
            3
        }
    }

    #[inline]
    pub(crate) fn copy_len(&self) -> u32 {
        self.copy_len & 0x01FF_FFFF
    }

    #[inline]
    pub(crate) fn copy_len_code(&self) -> u32 {
        let modifier = self.copy_len >> 25;
        let delta = i32::from((modifier | ((modifier & 0x40) << 1)) as u8 as i8);
        ((self.copy_len & 0x01FF_FFFF) as i32 + delta) as u32
    }
}
