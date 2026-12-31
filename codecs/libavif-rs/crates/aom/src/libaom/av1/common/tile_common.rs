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

// Ported from upstream/aom/av1/common/tile_common.c.

use core::mem::MaybeUninit;

use crate::av1::common::resize::av1_superres_scaled;
use crate::platform::c_assert;
use crate::types::*;

pub(crate) fn tile_log2(blk_size: i32, target: i32) -> i32 {
    let mut k = 0;
    while (blk_size << k) < target {
        k += 1;
    }
    k
}

pub(crate) fn tile_init(
    tile: &mut TileInfo,
    tiles: &CommonTileParams,
    mib_size_log2: i32,
    mi_rows: i32,
    mi_cols: i32,
    row: i32,
    col: i32,
) {
    tile_set_row(tile, tiles, mib_size_log2, mi_rows, row);
    tile_set_col(tile, tiles, mib_size_log2, mi_cols, col);
}

fn tile_init_cm(tile: &mut TileInfo, cm: &AV1_COMMON, seq: &SequenceHeader, row: i32, col: i32) {
    tile_init(
        tile,
        &cm.tiles,
        seq.mib_size_log2,
        cm.mi_params.mi_rows,
        cm.mi_params.mi_cols,
        row,
        col,
    );
}

// SAFETY: caller guarantees `tile` is writable and `cm` (including
// `cm.seq_params`) points to an initialized `AV1_COMMON`.
pub unsafe extern "C-unwind" fn av1_tile_init(
    tile: *mut TileInfo,
    cm: *const AV1_COMMON,
    row: i32,
    col: i32,
) {
    tile_init_cm(&mut *tile, &*cm, &*(*cm).seq_params, row, col);
}

pub(crate) fn get_tile_limits(
    seq_params: &SequenceHeader,
    mi_rows: i32,
    mi_cols: i32,
    tiles: &mut CommonTileParams,
) {
    let mib_size_log2 = seq_params.mib_size_log2;
    let sb_cols = (mi_cols + (1 << mib_size_log2) - 1) >> mib_size_log2;
    let sb_rows = (mi_rows + (1 << mib_size_log2) - 1) >> mib_size_log2;
    let sb_size_log2 = mib_size_log2 + MI_SIZE_LOG2;

    tiles.max_width_sb = MAX_TILE_WIDTH >> sb_size_log2;
    let max_tile_area_sb = MAX_TILE_AREA >> (2 * sb_size_log2);
    tiles.min_log2_cols = tile_log2(tiles.max_width_sb, sb_cols);
    tiles.max_log2_cols = tile_log2(1, sb_cols.min(64));
    tiles.max_log2_rows = tile_log2(1, sb_rows.min(64));
    tiles.min_log2 = tile_log2(max_tile_area_sb, sb_cols * sb_rows).max(tiles.min_log2_cols);
}

fn get_tile_limits_cm(cm: &mut AV1_COMMON, seq: &SequenceHeader) {
    get_tile_limits(
        seq,
        cm.mi_params.mi_rows,
        cm.mi_params.mi_cols,
        &mut cm.tiles,
    );
}

// SAFETY: caller guarantees `cm` (including `cm.seq_params`) points to an
// initialized writable `AV1_COMMON`.
pub unsafe extern "C-unwind" fn av1_get_tile_limits(cm: *mut AV1_COMMON) {
    get_tile_limits_cm(&mut *cm, &*(*cm).seq_params);
}

pub(crate) fn calculate_tile_cols(
    seq_params: &SequenceHeader,
    cm_mi_rows: i32,
    cm_mi_cols: i32,
    tiles: &mut CommonTileParams,
) {
    let mib_size_log2 = seq_params.mib_size_log2;
    let sb_cols = (cm_mi_cols + (1 << mib_size_log2) - 1) >> mib_size_log2;
    let sb_rows = (cm_mi_rows + (1 << mib_size_log2) - 1) >> mib_size_log2;

    tiles.min_inner_width = -1;
    if tiles.uniform_spacing != 0 {
        let size_sb = (sb_cols + (1 << tiles.log2_cols) - 1) >> tiles.log2_cols;
        c_assert!(
            size_sb > 0,
            c"size_sb > 0",
            c"upstream/aom/av1/common/tile_common.c",
            66,
            c"av1_calculate_tile_cols"
        );
        let mut i = 0;
        let mut start_sb = 0;
        while start_sb < sb_cols {
            tiles.col_start_sb[i as usize] = start_sb;
            start_sb += size_sb;
            i += 1;
        }
        tiles.cols = i;
        tiles.col_start_sb[i as usize] = sb_cols;
        tiles.min_log2_rows = (tiles.min_log2 - tiles.log2_cols).max(0);
        tiles.max_height_sb = sb_rows >> tiles.min_log2_rows;
        tiles.width = (size_sb << mib_size_log2).min(cm_mi_cols);
        if tiles.cols > 1 {
            tiles.min_inner_width = tiles.width;
        }
    } else {
        let mut max_tile_area_sb = sb_rows * sb_cols;
        let mut widest_tile_sb = 1;
        let mut narrowest_inner_tile_sb = 65536;
        tiles.log2_cols = tile_log2(1, tiles.cols);
        for i in 0..tiles.cols {
            let size_sb = tiles.col_start_sb[(i + 1) as usize] - tiles.col_start_sb[i as usize];
            widest_tile_sb = widest_tile_sb.max(size_sb);
            if i < tiles.cols - 1 {
                narrowest_inner_tile_sb = narrowest_inner_tile_sb.min(size_sb);
            }
        }
        if tiles.min_log2 != 0 {
            max_tile_area_sb >>= tiles.min_log2 + 1;
        }
        tiles.max_height_sb = (max_tile_area_sb / widest_tile_sb).max(1);
        if tiles.cols > 1 {
            tiles.min_inner_width = narrowest_inner_tile_sb << mib_size_log2;
        }
    }
}

// SAFETY: caller guarantees `seq_params` points to an initialized
// `SequenceHeader` and `tiles` points to an initialized writable
// `CommonTileParams`.
pub unsafe extern "C-unwind" fn av1_calculate_tile_cols(
    seq_params: *const SequenceHeader,
    cm_mi_rows: i32,
    cm_mi_cols: i32,
    tiles: *mut CommonTileParams,
) {
    calculate_tile_cols(&*seq_params, cm_mi_rows, cm_mi_cols, &mut *tiles);
}

pub(crate) fn calculate_tile_rows(
    seq_params: &SequenceHeader,
    cm_mi_rows: i32,
    tiles: &mut CommonTileParams,
) {
    let mib_size_log2 = seq_params.mib_size_log2;
    let sb_rows = (cm_mi_rows + (1 << mib_size_log2) - 1) >> mib_size_log2;
    if tiles.uniform_spacing != 0 {
        let size_sb = (sb_rows + (1 << tiles.log2_rows) - 1) >> tiles.log2_rows;
        c_assert!(
            size_sb > 0,
            c"size_sb > 0",
            c"upstream/aom/av1/common/tile_common.c",
            111,
            c"av1_calculate_tile_rows"
        );
        let mut i = 0;
        let mut start_sb = 0;
        while start_sb < sb_rows {
            tiles.row_start_sb[i as usize] = start_sb;
            start_sb += size_sb;
            i += 1;
        }
        tiles.rows = i;
        tiles.row_start_sb[i as usize] = sb_rows;
        tiles.height = (size_sb << mib_size_log2).min(cm_mi_rows);
    } else {
        tiles.log2_rows = tile_log2(1, tiles.rows);
    }
}

// SAFETY: caller guarantees `seq_params` points to an initialized
// `SequenceHeader` and `tiles` points to an initialized writable
// `CommonTileParams`.
pub unsafe extern "C-unwind" fn av1_calculate_tile_rows(
    seq_params: *const SequenceHeader,
    cm_mi_rows: i32,
    tiles: *mut CommonTileParams,
) {
    calculate_tile_rows(&*seq_params, cm_mi_rows, &mut *tiles);
}

pub(crate) fn tile_set_row(
    tile: &mut TileInfo,
    tiles: &CommonTileParams,
    mib_size_log2: i32,
    mi_rows: i32,
    row: i32,
) {
    c_assert!(
        row < tiles.rows,
        c"row < cm->tiles.rows",
        c"upstream/aom/av1/common/tile_common.c",
        127,
        c"av1_tile_set_row"
    );
    let mi_row_start = tiles.row_start_sb[row as usize] << mib_size_log2;
    let mi_row_end = tiles.row_start_sb[(row + 1) as usize] << mib_size_log2;
    tile.tile_row = row;
    tile.mi_row_start = mi_row_start;
    tile.mi_row_end = mi_row_end.min(mi_rows);
    c_assert!(
        tile.mi_row_end > tile.mi_row_start,
        c"tile->mi_row_end > tile->mi_row_start",
        c"upstream/aom/av1/common/tile_common.c",
        135,
        c"av1_tile_set_row"
    );
}

fn tile_set_row_cm(tile: &mut TileInfo, cm: &AV1_COMMON, seq: &SequenceHeader, row: i32) {
    tile_set_row(
        tile,
        &cm.tiles,
        seq.mib_size_log2,
        cm.mi_params.mi_rows,
        row,
    );
}

// SAFETY: caller guarantees `tile` is writable and `cm` (including
// `cm.seq_params`) points to an initialized `AV1_COMMON`.
pub unsafe extern "C-unwind" fn av1_tile_set_row(
    tile: *mut TileInfo,
    cm: *const AV1_COMMON,
    row: i32,
) {
    tile_set_row_cm(&mut *tile, &*cm, &*(*cm).seq_params, row);
}

pub(crate) fn tile_set_col(
    tile: &mut TileInfo,
    tiles: &CommonTileParams,
    mib_size_log2: i32,
    mi_cols: i32,
    col: i32,
) {
    c_assert!(
        col < tiles.cols,
        c"col < cm->tiles.cols",
        c"upstream/aom/av1/common/tile_common.c",
        139,
        c"av1_tile_set_col"
    );
    let mi_col_start = tiles.col_start_sb[col as usize] << mib_size_log2;
    let mi_col_end = tiles.col_start_sb[(col + 1) as usize] << mib_size_log2;
    tile.tile_col = col;
    tile.mi_col_start = mi_col_start;
    tile.mi_col_end = mi_col_end.min(mi_cols);
    c_assert!(
        tile.mi_col_end > tile.mi_col_start,
        c"tile->mi_col_end > tile->mi_col_start",
        c"upstream/aom/av1/common/tile_common.c",
        147,
        c"av1_tile_set_col"
    );
}

fn tile_set_col_cm(tile: &mut TileInfo, cm: &AV1_COMMON, seq: &SequenceHeader, col: i32) {
    tile_set_col(
        tile,
        &cm.tiles,
        seq.mib_size_log2,
        cm.mi_params.mi_cols,
        col,
    );
}

// SAFETY: caller guarantees `tile` is writable and `cm` (including
// `cm.seq_params`) points to an initialized `AV1_COMMON`.
pub unsafe extern "C-unwind" fn av1_tile_set_col(
    tile: *mut TileInfo,
    cm: *const AV1_COMMON,
    col: i32,
) {
    tile_set_col_cm(&mut *tile, &*cm, &*(*cm).seq_params, col);
}

pub(crate) fn sb_rows_in_tile(mib_size_log2: i32, tile: &TileInfo) -> i32 {
    (tile.mi_row_end - tile.mi_row_start + (1 << mib_size_log2) - 1) >> mib_size_log2
}

// SAFETY: caller guarantees `cm` (including `cm.seq_params`) and `tile` point
// to initialized structs.
pub unsafe extern "C-unwind" fn av1_get_sb_rows_in_tile(
    cm: *const AV1_COMMON,
    tile: *const TileInfo,
) -> i32 {
    sb_rows_in_tile((*(*cm).seq_params).mib_size_log2, &*tile)
}

pub(crate) fn sb_cols_in_tile(mib_size_log2: i32, tile: &TileInfo) -> i32 {
    (tile.mi_col_end - tile.mi_col_start + (1 << mib_size_log2) - 1) >> mib_size_log2
}

// SAFETY: caller guarantees `cm` (including `cm.seq_params`) and `tile` point
// to initialized structs.
pub unsafe extern "C-unwind" fn av1_get_sb_cols_in_tile(
    cm: *const AV1_COMMON,
    tile: *const TileInfo,
) -> i32 {
    sb_cols_in_tile((*(*cm).seq_params).mib_size_log2, &*tile)
}

pub(crate) fn uniform_tile_size(
    tiles: &CommonTileParams,
    mib_size: i32,
    w: &mut MaybeUninit<i32>,
    h: &mut MaybeUninit<i32>,
) -> bool {
    if tiles.uniform_spacing != 0 {
        w.write(tiles.width);
        h.write(tiles.height);
        return true;
    }

    let mut cur_w = 0;
    for i in 0..tiles.cols {
        let tile_width_sb = tiles.col_start_sb[(i + 1) as usize] - tiles.col_start_sb[i as usize];
        let tile_w = tile_width_sb * mib_size;
        if i != 0 && tile_w != cur_w {
            return false;
        }
        cur_w = tile_w;
        w.write(tile_w);
    }

    let mut cur_h = 0;
    for i in 0..tiles.rows {
        let tile_height_sb = tiles.row_start_sb[(i + 1) as usize] - tiles.row_start_sb[i as usize];
        let tile_h = tile_height_sb * mib_size;
        if i != 0 && tile_h != cur_h {
            return false;
        }
        cur_h = tile_h;
        h.write(tile_h);
    }

    true
}

fn uniform_tile_cm(
    cm: &AV1_COMMON,
    seq: &SequenceHeader,
    w: &mut MaybeUninit<i32>,
    h: &mut MaybeUninit<i32>,
) -> bool {
    uniform_tile_size(&cm.tiles, seq.mib_size, w, h)
}

// SAFETY: caller guarantees `cm` (including `cm.seq_params`) points to an
// initialized `AV1_COMMON` and `w`/`h` point to valid writable (possibly
// uninitialized) `i32` slots.
pub unsafe extern "C-unwind" fn av1_get_uniform_tile_size(
    cm: *const AV1_COMMON,
    w: *mut i32,
    h: *mut i32,
) -> bool {
    uniform_tile_cm(&*cm, &*(*cm).seq_params, &mut *w.cast(), &mut *h.cast())
}

pub(crate) fn is_min_tile_width_satisfied(tiles: &CommonTileParams, superres_scaled: bool) -> bool {
    if tiles.cols == 1 {
        return true;
    }
    (tiles.min_inner_width << MI_SIZE_LOG2) >= (64 << i32::from(superres_scaled))
}

#[inline]
fn min_tile_width_ok(cm: &AV1_COMMON, scaled: i32) -> i32 {
    i32::from(cm.tiles.cols == 1 || is_min_tile_width_satisfied(&cm.tiles, scaled != 0))
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
pub unsafe extern "C-unwind" fn av1_is_min_tile_width_satisfied(cm: *const AV1_COMMON) -> i32 {
    min_tile_width_ok(&*cm, av1_superres_scaled(cm))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zero_seq(mib_size_log2: i32) -> SequenceHeader {
        // SAFETY: `SequenceHeader` is a C-layout POD struct; all-zero is valid for test setup.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.mib_size_log2 = mib_size_log2;
        seq.mib_size = 1 << mib_size_log2;
        seq
    }

    fn zero_tiles() -> CommonTileParams {
        // SAFETY: `CommonTileParams` is a C-layout POD struct; all-zero is valid.
        unsafe { core::mem::zeroed() }
    }

    #[test]
    fn tile_log2_concrete_values() {
        assert_eq!(tile_log2(1, 1), 0);
        assert_eq!(tile_log2(1, 2), 1);
        assert_eq!(tile_log2(1, 3), 2);
        assert_eq!(tile_log2(1, 4), 2);
        assert_eq!(tile_log2(1, 5), 3);
        assert_eq!(tile_log2(64, 64), 0);
        assert_eq!(tile_log2(64, 65), 1);
    }

    #[test]
    fn uniform_and_nonuniform_tile_layout() {
        // 64x64 superblocks: mib_size_log2 = 4 (16 MI units per SB).
        // Frame: 1920x1080 -> 480x270 MIs -> 30x17 SBs.
        let seq = zero_seq(4);
        let mut tiles = zero_tiles();
        get_tile_limits(&seq, 270, 480, &mut tiles);
        assert_eq!(tiles.max_width_sb, 64);
        assert_eq!(tiles.min_log2_cols, 0);
        assert_eq!(tiles.max_log2_cols, 5);
        assert_eq!(tiles.max_log2_rows, 5);
        assert_eq!(tiles.min_log2, 0);

        tiles.uniform_spacing = 1;
        tiles.log2_cols = 1;
        tiles.log2_rows = 1;
        calculate_tile_cols(&seq, 270, 480, &mut tiles);
        calculate_tile_rows(&seq, 270, &mut tiles);
        assert_eq!(tiles.cols, 2);
        assert_eq!(&tiles.col_start_sb[..=2], &[0, 15, 30]);
        assert_eq!(tiles.width, 15 * 16);
        assert_eq!(tiles.min_inner_width, 15 * 16);
        assert_eq!(tiles.rows, 2);
        assert_eq!(&tiles.row_start_sb[..=2], &[0, 9, 17]);
        assert_eq!(tiles.height, 9 * 16);

        let mut tile = TileInfo {
            mi_row_start: 0,
            mi_row_end: 0,
            mi_col_start: 0,
            mi_col_end: 0,
            tile_row: 0,
            tile_col: 0,
        };
        tile_init(&mut tile, &tiles, 4, 270, 480, 1, 1);
        assert_eq!(tile.mi_row_start, 144);
        assert_eq!(tile.mi_row_end, 270);
        assert_eq!(tile.mi_col_start, 240);
        assert_eq!(tile.mi_col_end, 480);
        assert_eq!(sb_rows_in_tile(4, &tile), 8);
        assert_eq!(sb_cols_in_tile(4, &tile), 15);

        let mut w = MaybeUninit::uninit();
        let mut h = MaybeUninit::uninit();
        assert!(uniform_tile_size(&tiles, seq.mib_size, &mut w, &mut h));
        assert_eq!(unsafe { w.assume_init() }, 240);
        assert_eq!(unsafe { h.assume_init() }, 144);
        assert!(is_min_tile_width_satisfied(&tiles, false));
        assert!(is_min_tile_width_satisfied(&tiles, true));

        // Non-uniform spacing with unequal widths -> uniform_tile_size returns false.
        tiles.uniform_spacing = 0;
        tiles.cols = 2;
        tiles.col_start_sb[0] = 0;
        tiles.col_start_sb[1] = 10;
        tiles.col_start_sb[2] = 30;
        calculate_tile_cols(&seq, 270, 480, &mut tiles);
        assert_eq!(tiles.min_inner_width, 10 * 16);
        assert!(!uniform_tile_size(&tiles, seq.mib_size, &mut w, &mut h));
    }
}
