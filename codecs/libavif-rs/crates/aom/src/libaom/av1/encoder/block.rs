/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/block.h: the functions and tables that more than one module uses.

use crate::av1::common::common_data::{
    block_size_high, block_size_wide, max_txsize_rect_lookup, sub_tx_size_map,
};
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::memset;

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_rect_tx_allowed(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    return (is_rect_tx_allowed_bsize((*mbmi).bsize) != 0
        && (*xd).lossless[(*mbmi).segment_id() as usize] == 0) as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn is_rect_tx_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    static LUT: [core::ffi::c_char; 22] = [
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
    ];
    return LUT[bsize as usize] as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn tx_size_to_depth(
    tx_size: TX_SIZE,
    bsize: BLOCK_SIZE,
) -> i32 {
    let mut ctx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    let mut depth: i32 = 0;
    while tx_size as i32 != ctx_size as i32 {
        depth += 1;
        ctx_size = sub_tx_size_map[ctx_size as usize];
        if cfg!(debug_assertions) as i32 != 0 && !(depth <= 2) {
            crate::platform::ferrisma_assert_fail(
                b"depth <= MAX_TX_DEPTH\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/block.h\0" as *const u8 as *const core::ffi::c_char,
                1527 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"tx_size_to_depth\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    return depth;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn zero_winner_mode_stats(
    bsize: BLOCK_SIZE,
    n_stats: i32,
    stats: *mut WinnerModeStats,
) {
    if stats.is_null() {
        return;
    }
    let block_height: i32 = block_size_high[bsize as usize] as i32;
    let block_width: i32 = block_size_wide[bsize as usize] as i32;
    let mut i: i32 = 0;
    while i < n_stats {
        let stat: *mut WinnerModeStats = &raw mut *stats.offset(i as isize) as *mut WinnerModeStats;
        memset(
            &raw mut (*stat).mbmi as *mut MB_MODE_INFO as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<MB_MODE_INFO>() as usize,
        );
        memset(
            &raw mut (*stat).rd_cost as *mut RD_STATS as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<RD_STATS>() as usize,
        );
        memset(
            &raw mut (*stat).rd as *mut i64 as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<i64>() as usize,
        );
        memset(
            &raw mut (*stat).rate_y as *mut i32 as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<i32>() as usize,
        );
        memset(
            &raw mut (*stat).rate_uv as *mut i32 as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<i32>() as usize,
        );
        memset(
            &raw mut (*stat).color_index_map as *mut [u8; 16384] as *mut core::ffi::c_void,
            0,
            ((block_width * block_height) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
        memset(
            &raw mut (*stat).mode_index as *mut THR_MODES as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<THR_MODES>() as usize,
        );
        i += 1;
    }
}
