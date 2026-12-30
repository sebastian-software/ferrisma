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

use core::mem::MaybeUninit;

use crate::av1::common::common_data::{max_txsize_rect_lookup, sub_tx_size_map};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod safe {
    use core::mem::MaybeUninit;

    use crate::av1::common::common_data::{block_size_high, block_size_wide};
    use crate::av1::encoder::types::*;
    use crate::types::*;

    #[inline]
    pub(super) fn is_rect_tx_allowed(
        bsize: BLOCK_SIZE,
        segment_id: u8,
        lossless: &[i32; 8],
    ) -> i32 {
        i32::from(super::is_rect_tx_allowed_bsize(bsize) != 0 && lossless[segment_id as usize] == 0)
    }

    #[inline]
    pub(super) fn block_area(bsize: BLOCK_SIZE) -> usize {
        (block_size_wide[bsize as usize] as usize) * (block_size_high[bsize as usize] as usize)
    }

    #[inline]
    pub(super) fn zero_winner_mode_stat_fields(
        mbmi: &mut MaybeUninit<MB_MODE_INFO>,
        rd_cost: &mut MaybeUninit<RD_STATS>,
        rd: &mut MaybeUninit<i64>,
        rate_y: &mut MaybeUninit<i32>,
        rate_uv: &mut MaybeUninit<i32>,
        color_index_map: &mut [MaybeUninit<u8>],
        mode_index: &mut MaybeUninit<THR_MODES>,
    ) {
        *mbmi = MaybeUninit::zeroed();
        *rd_cost = MaybeUninit::zeroed();
        *rd = MaybeUninit::zeroed();
        *rate_y = MaybeUninit::zeroed();
        *rate_uv = MaybeUninit::zeroed();
        color_index_map.fill(MaybeUninit::new(0));
        *mode_index = MaybeUninit::zeroed();
    }
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD` whose
// `lossless` array is initialized, and `mbmi` points to an initialized
// `MB_MODE_INFO` with a valid `bsize` and `segment_id < 8`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_rect_tx_allowed(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    let bsize = (&raw const (*mbmi).bsize).read();
    let seg_id = (*mbmi).segment_id();
    let lossless = &*(&raw const (*xd).lossless);
    safe::is_rect_tx_allowed(bsize, seg_id, lossless)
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
    LUT[bsize as usize] as i32
}

#[inline]
pub(crate) extern "C-unwind" fn tx_size_to_depth(tx_size: TX_SIZE, bsize: BLOCK_SIZE) -> i32 {
    let mut ctx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    let mut depth: i32 = 0;
    while tx_size as i32 != ctx_size as i32 {
        depth += 1;
        ctx_size = sub_tx_size_map[ctx_size as usize];
        c_assert!(
            depth <= 2,
            c"depth <= MAX_TX_DEPTH",
            c"upstream/aom/av1/encoder/block.h",
            1527,
            c"tx_size_to_depth"
        );
    }
    depth
}

// SAFETY: caller guarantees either `stats` is null or `n_stats >= 0` and
// `stats` points to `n_stats` aligned, writable (possibly uninitialized)
// `WinnerModeStats` entries, and `bsize` is a valid `BLOCK_SIZE` whose
// `block_width * block_height <= 16384`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn zero_winner_mode_stats(
    bsize: BLOCK_SIZE,
    n_stats: i32,
    stats: *mut WinnerModeStats,
) {
    if stats.is_null() || n_stats <= 0 {
        return;
    }
    let area = safe::block_area(bsize);
    for i in 0..(n_stats as usize) {
        let stat = stats.add(i);
        let mbmi = &mut *(&raw mut (*stat).mbmi).cast::<MaybeUninit<MB_MODE_INFO>>();
        let rd_cost = &mut *(&raw mut (*stat).rd_cost).cast::<MaybeUninit<RD_STATS>>();
        let rd = &mut *(&raw mut (*stat).rd).cast::<MaybeUninit<i64>>();
        let rate_y = &mut *(&raw mut (*stat).rate_y).cast::<MaybeUninit<i32>>();
        let rate_uv = &mut *(&raw mut (*stat).rate_uv).cast::<MaybeUninit<i32>>();
        let map_ptr = (&raw mut (*stat).color_index_map).cast::<MaybeUninit<u8>>();
        let color_index_map = core::slice::from_raw_parts_mut(map_ptr, area);
        let mode_index = &mut *(&raw mut (*stat).mode_index).cast::<MaybeUninit<THR_MODES>>();
        safe::zero_winner_mode_stat_fields(
            mbmi,
            rd_cost,
            rd,
            rate_y,
            rate_uv,
            color_index_map,
            mode_index,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_winner_mode_stats_handles_uninit_and_null() {
        // SAFETY: null pointer is explicitly handled as a no-op.
        unsafe { zero_winner_mode_stats(BLOCK_8X8 as BLOCK_SIZE, 2, core::ptr::null_mut()) };

        let mut stats = [
            MaybeUninit::<WinnerModeStats>::uninit(),
            MaybeUninit::<WinnerModeStats>::uninit(),
        ];
        // SAFETY: `stats` has 2 writable uninitialized entries and BLOCK_8X8 has area 64 <= 16384.
        unsafe {
            zero_winner_mode_stats(BLOCK_8X8 as BLOCK_SIZE, 2, stats.as_mut_ptr().cast());
            for entry in &stats {
                let p = entry.as_ptr();
                assert_eq!((&raw const (*p).rd).read(), 0);
                assert_eq!((&raw const (*p).rate_y).read(), 0);
                assert_eq!((&raw const (*p).rate_uv).read(), 0);
                let map =
                    core::slice::from_raw_parts((&raw const (*p).color_index_map).cast::<u8>(), 64);
                assert!(map.iter().all(|&b| b == 0));
            }
        }
    }

    #[test]
    fn rect_tx_and_depth_helpers() {
        assert_eq!(is_rect_tx_allowed_bsize(BLOCK_4X4 as BLOCK_SIZE), 0);
        assert_eq!(is_rect_tx_allowed_bsize(BLOCK_4X8 as BLOCK_SIZE), 1);
        assert_eq!(is_rect_tx_allowed_bsize(BLOCK_8X8 as BLOCK_SIZE), 0);
        assert_eq!(
            tx_size_to_depth(TX_8X8 as TX_SIZE, BLOCK_8X8 as BLOCK_SIZE),
            0
        );
        assert_eq!(
            tx_size_to_depth(TX_4X4 as TX_SIZE, BLOCK_8X8 as BLOCK_SIZE),
            1
        );
    }
}
