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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

#[inline]
unsafe extern "C-unwind" fn av1_superres_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).width != (*cm).superres_upscaled_width) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tile_init")]
pub unsafe extern "C-unwind" fn av1_tile_init(
    tile: *mut TileInfo,
    cm: *const AV1_COMMON,
    row: i32,
    col: i32,
) {
    av1_tile_set_row(tile, cm, row);
    av1_tile_set_col(tile, cm, col);
}
extern "C-unwind" fn tile_log2(blk_size: i32, target: i32) -> i32 {
    let mut k: i32 = 0;
    k = 0;
    while blk_size << k < target {
        k += 1;
    }
    return k;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_tile_limits")]
pub unsafe extern "C-unwind" fn av1_get_tile_limits(cm: *mut AV1_COMMON) {
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let tiles: *mut CommonTileParams = &raw mut (*cm).tiles;
    let sb_cols: i32 = (*cm).mi_params.mi_cols + (1 << (*seq_params).mib_size_log2) - 1
        >> (*seq_params).mib_size_log2;
    let sb_rows: i32 = (*cm).mi_params.mi_rows + (1 << (*seq_params).mib_size_log2) - 1
        >> (*seq_params).mib_size_log2;
    let sb_size_log2: i32 = (*seq_params).mib_size_log2 + MI_SIZE_LOG2;
    (*tiles).max_width_sb = MAX_TILE_WIDTH >> sb_size_log2;
    let max_tile_area_sb: i32 = MAX_TILE_AREA >> 2 * sb_size_log2;
    (*tiles).min_log2_cols = tile_log2((*tiles).max_width_sb, sb_cols);
    (*tiles).max_log2_cols = tile_log2(1, if sb_cols < 64 { sb_cols } else { 64 });
    (*tiles).max_log2_rows = tile_log2(1, if sb_rows < 64 { sb_rows } else { 64 });
    (*tiles).min_log2 = tile_log2(max_tile_area_sb, sb_cols * sb_rows);
    (*tiles).min_log2 = if (*tiles).min_log2 > (*tiles).min_log2_cols {
        (*tiles).min_log2
    } else {
        (*tiles).min_log2_cols
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calculate_tile_cols"
)]
pub unsafe extern "C-unwind" fn av1_calculate_tile_cols(
    seq_params: *const SequenceHeader,
    cm_mi_rows: i32,
    cm_mi_cols: i32,
    tiles: *mut CommonTileParams,
) {
    let sb_cols: i32 =
        cm_mi_cols + (1 << (*seq_params).mib_size_log2) - 1 >> (*seq_params).mib_size_log2;
    let sb_rows: i32 =
        cm_mi_rows + (1 << (*seq_params).mib_size_log2) - 1 >> (*seq_params).mib_size_log2;
    let mut i: i32 = 0;
    (*tiles).min_inner_width = -1;
    if (*tiles).uniform_spacing != 0 {
        let mut start_sb: i32 = 0;
        let size_sb: i32 = sb_cols + (1 << (*tiles).log2_cols) - 1 >> (*tiles).log2_cols;
        if cfg!(debug_assertions) as i32 != 0 && !(size_sb > 0) {
            crate::platform::ferrisma_assert_fail(
                b"size_sb > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/tile_common.c\0" as *const u8 as *const core::ffi::c_char,
                66 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"av1_calculate_tile_cols\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        i = 0;
        start_sb = 0;
        while start_sb < sb_cols {
            (*tiles).col_start_sb[i as usize] = start_sb;
            start_sb += size_sb;
            i += 1;
        }
        (*tiles).cols = i;
        (*tiles).col_start_sb[i as usize] = sb_cols;
        (*tiles).min_log2_rows = if (*tiles).min_log2 - (*tiles).log2_cols > 0 {
            (*tiles).min_log2 - (*tiles).log2_cols
        } else {
            0
        };
        (*tiles).max_height_sb = sb_rows >> (*tiles).min_log2_rows;
        (*tiles).width = size_sb << (*seq_params).mib_size_log2;
        (*tiles).width = if (*tiles).width < cm_mi_cols {
            (*tiles).width
        } else {
            cm_mi_cols
        };
        if (*tiles).cols > 1 {
            (*tiles).min_inner_width = (*tiles).width;
        }
    } else {
        let mut max_tile_area_sb: i32 = sb_rows * sb_cols;
        let mut widest_tile_sb: i32 = 1;
        let mut narrowest_inner_tile_sb: i32 = 65536;
        (*tiles).log2_cols = tile_log2(1, (*tiles).cols);
        i = 0;
        while i < (*tiles).cols {
            let size_sb_0: i32 =
                (*tiles).col_start_sb[(i + 1) as usize] - (*tiles).col_start_sb[i as usize];
            widest_tile_sb = if widest_tile_sb > size_sb_0 {
                widest_tile_sb
            } else {
                size_sb_0
            };
            if i < (*tiles).cols - 1 {
                narrowest_inner_tile_sb = if narrowest_inner_tile_sb < size_sb_0 {
                    narrowest_inner_tile_sb
                } else {
                    size_sb_0
                };
            }
            i += 1;
        }
        if (*tiles).min_log2 != 0 {
            max_tile_area_sb >>= (*tiles).min_log2 + 1;
        }
        (*tiles).max_height_sb = if max_tile_area_sb / widest_tile_sb > 1 {
            max_tile_area_sb / widest_tile_sb
        } else {
            1
        };
        if (*tiles).cols > 1 {
            (*tiles).min_inner_width = narrowest_inner_tile_sb << (*seq_params).mib_size_log2;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calculate_tile_rows"
)]
pub unsafe extern "C-unwind" fn av1_calculate_tile_rows(
    seq_params: *const SequenceHeader,
    cm_mi_rows: i32,
    tiles: *mut CommonTileParams,
) {
    let sb_rows: i32 =
        cm_mi_rows + (1 << (*seq_params).mib_size_log2) - 1 >> (*seq_params).mib_size_log2;
    let mut start_sb: i32 = 0;
    let mut size_sb: i32 = 0;
    let mut i: i32 = 0;
    if (*tiles).uniform_spacing != 0 {
        size_sb = sb_rows + (1 << (*tiles).log2_rows) - 1 >> (*tiles).log2_rows;
        if cfg!(debug_assertions) as i32 != 0 && !(size_sb > 0) {
            crate::platform::ferrisma_assert_fail(
                b"size_sb > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/tile_common.c\0" as *const u8 as *const core::ffi::c_char,
                111 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"av1_calculate_tile_rows\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        i = 0;
        start_sb = 0;
        while start_sb < sb_rows {
            (*tiles).row_start_sb[i as usize] = start_sb;
            start_sb += size_sb;
            i += 1;
        }
        (*tiles).rows = i;
        (*tiles).row_start_sb[i as usize] = sb_rows;
        (*tiles).height = size_sb << (*seq_params).mib_size_log2;
        (*tiles).height = if (*tiles).height < cm_mi_rows {
            (*tiles).height
        } else {
            cm_mi_rows
        };
    } else {
        (*tiles).log2_rows = tile_log2(1, (*tiles).rows);
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tile_set_row")]
pub unsafe extern "C-unwind" fn av1_tile_set_row(
    tile: *mut TileInfo,
    cm: *const AV1_COMMON,
    row: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(row < (*cm).tiles.rows) {
        crate::platform::ferrisma_assert_fail(
            b"row < cm->tiles.rows\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/tile_common.c\0" as *const u8 as *const core::ffi::c_char,
            127 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_tile_set_row\0"))
                .as_ptr(),
        );
    } else {
    };
    let mi_row_start: i32 =
        (*cm).tiles.row_start_sb[row as usize] << (*(*cm).seq_params).mib_size_log2;
    let mi_row_end: i32 =
        (*cm).tiles.row_start_sb[(row + 1) as usize] << (*(*cm).seq_params).mib_size_log2;
    (*tile).tile_row = row;
    (*tile).mi_row_start = mi_row_start;
    (*tile).mi_row_end = if mi_row_end < (*cm).mi_params.mi_rows {
        mi_row_end
    } else {
        (*cm).mi_params.mi_rows
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*tile).mi_row_end > (*tile).mi_row_start) {
        crate::platform::ferrisma_assert_fail(
            b"tile->mi_row_end > tile->mi_row_start\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/tile_common.c\0" as *const u8 as *const core::ffi::c_char,
            135 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_tile_set_row\0"))
                .as_ptr(),
        );
    } else {
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tile_set_col")]
pub unsafe extern "C-unwind" fn av1_tile_set_col(
    tile: *mut TileInfo,
    cm: *const AV1_COMMON,
    col: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(col < (*cm).tiles.cols) {
        crate::platform::ferrisma_assert_fail(
            b"col < cm->tiles.cols\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/tile_common.c\0" as *const u8 as *const core::ffi::c_char,
            139 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_tile_set_col\0"))
                .as_ptr(),
        );
    } else {
    };
    let mi_col_start: i32 =
        (*cm).tiles.col_start_sb[col as usize] << (*(*cm).seq_params).mib_size_log2;
    let mi_col_end: i32 =
        (*cm).tiles.col_start_sb[(col + 1) as usize] << (*(*cm).seq_params).mib_size_log2;
    (*tile).tile_col = col;
    (*tile).mi_col_start = mi_col_start;
    (*tile).mi_col_end = if mi_col_end < (*cm).mi_params.mi_cols {
        mi_col_end
    } else {
        (*cm).mi_params.mi_cols
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*tile).mi_col_end > (*tile).mi_col_start) {
        crate::platform::ferrisma_assert_fail(
            b"tile->mi_col_end > tile->mi_col_start\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/tile_common.c\0" as *const u8 as *const core::ffi::c_char,
            147 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_tile_set_col\0"))
                .as_ptr(),
        );
    } else {
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_sb_rows_in_tile"
)]
pub unsafe extern "C-unwind" fn av1_get_sb_rows_in_tile(
    cm: *const AV1_COMMON,
    tile: *const TileInfo,
) -> i32 {
    return (*tile).mi_row_end - (*tile).mi_row_start + (1 << (*(*cm).seq_params).mib_size_log2)
        - 1
        >> (*(*cm).seq_params).mib_size_log2;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_sb_cols_in_tile"
)]
pub unsafe extern "C-unwind" fn av1_get_sb_cols_in_tile(
    cm: *const AV1_COMMON,
    tile: *const TileInfo,
) -> i32 {
    return (*tile).mi_col_end - (*tile).mi_col_start + (1 << (*(*cm).seq_params).mib_size_log2)
        - 1
        >> (*(*cm).seq_params).mib_size_log2;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_uniform_tile_size"
)]
pub unsafe extern "C-unwind" fn av1_get_uniform_tile_size(
    cm: *const AV1_COMMON,
    w: *mut i32,
    h: *mut i32,
) -> bool {
    let tiles: *const CommonTileParams = &(*cm).tiles;
    if (*tiles).uniform_spacing != 0 {
        *w = (*tiles).width;
        *h = (*tiles).height;
    } else {
        let mut i: i32 = 0;
        while i < (*tiles).cols {
            let tile_width_sb: i32 =
                (*tiles).col_start_sb[(i + 1) as usize] - (*tiles).col_start_sb[i as usize];
            let tile_w: i32 = tile_width_sb * (*(*cm).seq_params).mib_size;
            if i != 0 && tile_w != *w {
                return 0 != 0;
            }
            *w = tile_w;
            i += 1;
        }
        let mut i_0: i32 = 0;
        while i_0 < (*tiles).rows {
            let tile_height_sb: i32 =
                (*tiles).row_start_sb[(i_0 + 1) as usize] - (*tiles).row_start_sb[i_0 as usize];
            let tile_h: i32 = tile_height_sb * (*(*cm).seq_params).mib_size;
            if i_0 != 0 && tile_h != *h {
                return 0 != 0;
            }
            *h = tile_h;
            i_0 += 1;
        }
    }
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_is_min_tile_width_satisfied"
)]
pub unsafe extern "C-unwind" fn av1_is_min_tile_width_satisfied(cm: *const AV1_COMMON) -> i32 {
    if (*cm).tiles.cols == 1 {
        return 1;
    }
    return ((*cm).tiles.min_inner_width << MI_SIZE_LOG2 >= 64 << av1_superres_scaled(cm)) as i32;
}
