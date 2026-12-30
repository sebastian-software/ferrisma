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

// Ported from upstream/aom/av1/common/blockd.c.

use core::mem::MaybeUninit;

use crate::av1::common::av1_common_int::{max_block_high_for_plane, max_block_wide_for_plane};
use crate::av1::common::common_data::{
    av1_ss_size_lookup, block_size_high, block_size_wide, max_txsize_lookup,
    max_txsize_rect_lookup, mi_size_high, mi_size_wide, subsize_lookup, tx_mode_to_biggest_tx_size,
    tx_size_2d, tx_size_high_unit, tx_size_wide_unit, txsize_sqr_map, txsize_sqr_up_map,
};
use crate::av1::common::restoration::{set_default_sgrproj, set_default_wiener};
use crate::av1::common::scale::av1_is_scaled;
use crate::platform::c_assert;
use crate::types::*;

#[inline]
pub(crate) fn mbmi_is_intrabc(mbmi: &MB_MODE_INFO) -> bool {
    mbmi.use_intrabc() != 0
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    i32::from(mbmi_is_intrabc(&*mbmi))
}

#[inline]
pub(crate) fn mbmi_is_inter(mbmi: &MB_MODE_INFO) -> bool {
    mbmi_is_intrabc(mbmi) || i32::from(mbmi.ref_frame[0]) > INTRA_FRAME as i32
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    i32::from(mbmi_is_inter(&*mbmi))
}

#[inline]
pub(crate) extern "C-unwind" fn get_plane_block_size(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.h",
        1194,
        c"get_plane_block_size"
    );
    c_assert!(
        (0..2).contains(&subsampling_x),
        c"subsampling_x >= 0 && subsampling_x < 2",
        c"upstream/aom/av1/common/blockd.h",
        1195,
        c"get_plane_block_size"
    );
    c_assert!(
        (0..2).contains(&subsampling_y),
        c"subsampling_y >= 0 && subsampling_y < 2",
        c"upstream/aom/av1/common/blockd.h",
        1196,
        c"get_plane_block_size"
    );
    av1_ss_size_lookup[bsize as usize][subsampling_x as usize][subsampling_y as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn get_plane_type(plane: i32) -> PLANE_TYPE {
    (if plane == 0 {
        PLANE_TYPE_Y
    } else {
        PLANE_TYPE_UV
    }) as PLANE_TYPE
}

pub(crate) fn left_block_mode(left_mi: Option<&MB_MODE_INFO>) -> PREDICTION_MODE {
    let Some(mi) = left_mi else {
        return DC_PRED as PREDICTION_MODE;
    };
    c_assert!(
        !mbmi_is_inter(mi) || mbmi_is_intrabc(mi),
        c"!is_inter_block(left_mi) || is_intrabc_block(left_mi)",
        c"upstream/aom/av1/common/blockd.c",
        19,
        c"av1_left_block_mode"
    );
    mi.mode
}

// SAFETY: caller guarantees `left_mi` is null or points to an initialized
// `MB_MODE_INFO`.
pub unsafe extern "C-unwind" fn av1_left_block_mode(
    left_mi: *const MB_MODE_INFO,
) -> PREDICTION_MODE {
    left_block_mode(left_mi.as_ref())
}

pub(crate) fn above_block_mode(above_mi: Option<&MB_MODE_INFO>) -> PREDICTION_MODE {
    let Some(mi) = above_mi else {
        return DC_PRED as PREDICTION_MODE;
    };
    c_assert!(
        !mbmi_is_inter(mi) || mbmi_is_intrabc(mi),
        c"!is_inter_block(above_mi) || is_intrabc_block(above_mi)",
        c"upstream/aom/av1/common/blockd.c",
        25,
        c"av1_above_block_mode"
    );
    mi.mode
}

// SAFETY: caller guarantees `above_mi` is null or points to an initialized
// `MB_MODE_INFO`.
pub unsafe extern "C-unwind" fn av1_above_block_mode(
    above_mi: *const MB_MODE_INFO,
) -> PREDICTION_MODE {
    above_block_mode(above_mi.as_ref())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn set_entropy_contexts(
    above: &mut [MaybeUninit<ENTROPY_CONTEXT>],
    left: &mut [MaybeUninit<ENTROPY_CONTEXT>],
    mb_to_right_edge: i32,
    mb_to_bottom_edge: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    has_eob: i32,
    aoff: i32,
    loff: i32,
) {
    let txs_wide = tx_size_wide_unit[tx_size as usize];
    let txs_high = tx_size_high_unit[tx_size as usize];
    let val = MaybeUninit::new(has_eob as ENTROPY_CONTEXT);

    if has_eob != 0 && mb_to_right_edge < 0 {
        let blocks_wide = max_block_wide_for_plane(mb_to_right_edge, subsampling_x, plane_bsize);
        let above_contexts = txs_wide.min(blocks_wide - aoff) as usize;
        above[..above_contexts].fill(val);
        above[above_contexts..txs_wide as usize].fill(MaybeUninit::new(0));
    } else {
        above[..txs_wide as usize].fill(val);
    }

    if has_eob != 0 && mb_to_bottom_edge < 0 {
        let blocks_high = max_block_high_for_plane(mb_to_bottom_edge, subsampling_y, plane_bsize);
        let left_contexts = txs_high.min(blocks_high - loff) as usize;
        left[..left_contexts].fill(val);
        left[left_contexts..txs_high as usize].fill(MaybeUninit::new(0));
    } else {
        left[..txs_high as usize].fill(val);
    }
}

// SAFETY: caller guarantees `xd` and `pd` point to initialized structs, `plane`
// is in `0..MAX_MB_PLANE`, `pd.above_entropy_context.offset(aoff as isize)` has
// `tx_size_wide_unit[tx_size]` writable entries, and
// `pd.left_entropy_context.offset(loff as isize)` has
// `tx_size_high_unit[tx_size]` writable entries, with non-overlapping buffers.
pub unsafe extern "C-unwind" fn av1_set_entropy_contexts(
    xd: *const MACROBLOCKD,
    pd: *mut macroblockd_plane,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    has_eob: i32,
    aoff: i32,
    loff: i32,
) {
    let mb_to_right_edge = (*xd).mb_to_right_edge;
    let mb_to_bottom_edge = (*xd).mb_to_bottom_edge;
    let subsampling_x = (*xd).plane[plane as usize].subsampling_x;
    let subsampling_y = (*xd).plane[plane as usize].subsampling_y;
    let txs_wide = tx_size_wide_unit[tx_size as usize] as usize;
    let txs_high = tx_size_high_unit[tx_size as usize] as usize;
    let above = core::slice::from_raw_parts_mut(
        (*pd)
            .above_entropy_context
            .offset(aoff as isize)
            .cast::<MaybeUninit<ENTROPY_CONTEXT>>(),
        txs_wide,
    );
    let left = core::slice::from_raw_parts_mut(
        (*pd)
            .left_entropy_context
            .offset(loff as isize)
            .cast::<MaybeUninit<ENTROPY_CONTEXT>>(),
        txs_high,
    );
    set_entropy_contexts(
        above,
        left,
        mb_to_right_edge,
        mb_to_bottom_edge,
        subsampling_x,
        subsampling_y,
        plane_bsize,
        tx_size,
        has_eob,
        aoff,
        loff,
    );
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD`,
// `num_planes` is in `1..=MAX_MB_PLANE`, and for each active plane `i`,
// `xd.plane[i].above_entropy_context` and `left_entropy_context` cover the
// plane's MI width and height in writable entries.
pub unsafe extern "C-unwind" fn av1_reset_entropy_context(
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    num_planes: i32,
) {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.c",
        60,
        c"av1_reset_entropy_context"
    );
    let nplanes = (1 + (num_planes - 1) * i32::from((*xd).is_chroma_ref)) as usize;
    for i in 0..nplanes {
        let subsampling_x = (*xd).plane[i].subsampling_x;
        let subsampling_y = (*xd).plane[i].subsampling_y;
        let plane_bsize = get_plane_block_size(bsize, subsampling_x, subsampling_y);
        let txs_wide = usize::from(mi_size_wide[plane_bsize as usize]);
        let txs_high = usize::from(mi_size_high[plane_bsize as usize]);
        let above = core::slice::from_raw_parts_mut(
            (*xd).plane[i]
                .above_entropy_context
                .cast::<MaybeUninit<ENTROPY_CONTEXT>>(),
            txs_wide,
        );
        let left = core::slice::from_raw_parts_mut(
            (*xd).plane[i]
                .left_entropy_context
                .cast::<MaybeUninit<ENTROPY_CONTEXT>>(),
            txs_high,
        );
        above.fill(MaybeUninit::new(0));
        left.fill(MaybeUninit::new(0));
    }
}

pub(crate) fn reset_loop_filter_delta(xd: &mut MACROBLOCKD, num_planes: i32) {
    xd.delta_lf_from_base = 0;
    let frame_lf_count = if num_planes > 1 {
        FRAME_LF_COUNT
    } else {
        FRAME_LF_COUNT - 2
    } as usize;
    xd.delta_lf[..frame_lf_count].fill(0);
}

// SAFETY: caller guarantees `xd` points to a valid writable `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_reset_loop_filter_delta(xd: *mut MACROBLOCKD, num_planes: i32) {
    reset_loop_filter_delta(&mut *xd, num_planes);
}

// SAFETY: caller guarantees `xd` points to a valid writable `MACROBLOCKD` and
// `num_planes` is in `0..=MAX_MB_PLANE`.
pub unsafe extern "C-unwind" fn av1_reset_loop_restoration(xd: *mut MACROBLOCKD, num_planes: i32) {
    for p in 0..(num_planes as usize) {
        set_default_wiener(&raw mut (*xd).wiener_info[p]);
        set_default_sgrproj(&raw mut (*xd).sgrproj_info[p]);
    }
}

pub(crate) fn setup_block_planes(xd: &mut MACROBLOCKD, ss_x: i32, ss_y: i32, num_planes: i32) {
    let planes = num_planes as usize;
    for i in 0..planes {
        xd.plane[i].plane_type = get_plane_type(i as i32);
        xd.plane[i].subsampling_x = if i != 0 { ss_x } else { 0 };
        xd.plane[i].subsampling_y = if i != 0 { ss_y } else { 0 };
    }
    for i in planes..(MAX_MB_PLANE as usize) {
        xd.plane[i].subsampling_x = 1;
        xd.plane[i].subsampling_y = 1;
    }
}

// SAFETY: caller guarantees `xd` points to a valid writable `MACROBLOCKD` and
// `num_planes` is in `0..=MAX_MB_PLANE`.
pub unsafe extern "C-unwind" fn av1_setup_block_planes(
    xd: *mut MACROBLOCKD,
    ss_x: i32,
    ss_y: i32,
    num_planes: i32,
) {
    setup_block_planes(&mut *xd, ss_x, ss_y, num_planes);
}

pub(crate) static av1_ext_tx_set_lookup: [[TxSetType; 2]; 2] = [
    [
        EXT_TX_SET_DTT4_IDTX_1DDCT as TxSetType,
        EXT_TX_SET_DTT4_IDTX as TxSetType,
    ],
    [
        EXT_TX_SET_ALL16 as TxSetType,
        EXT_TX_SET_DTT9_IDTX_1DDCT as TxSetType,
    ],
];

pub(crate) static av1_ext_tx_used: [[i32; 16]; 6] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];

pub(crate) static av1_num_ext_tx_set: [i32; 6] = [1, 2, 5, 7, 12, 16];

pub(crate) static ext_tx_set_index: [[i32; 6]; 2] = [[0, -1, 2, 1, -1, -1], [0, 3, -1, -1, 2, 1]];

pub(crate) static fimode_to_intradir: [PREDICTION_MODE; 5] = [
    DC_PRED as PREDICTION_MODE,
    V_PRED as PREDICTION_MODE,
    H_PRED as PREDICTION_MODE,
    D157_PRED as PREDICTION_MODE,
    DC_PRED as PREDICTION_MODE,
];

pub(crate) static max_neighbor_obmc: [i32; 6] = [0, 1, 2, 3, 4, 4];

#[inline]
pub(crate) extern "C-unwind" fn av1_allow_palette(
    allow_screen_content_tools: i32,
    sb_type: BLOCK_SIZE,
) -> i32 {
    c_assert!(
        (sb_type as i32) < BLOCK_SIZES_ALL as i32,
        c"sb_type < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.h",
        1505,
        c"av1_allow_palette"
    );
    i32::from(
        allow_screen_content_tools != 0
            && i32::from(block_size_wide[sb_type as usize]) <= MAX_PALETTE_BLOCK_WIDTH
            && i32::from(block_size_high[sb_type as usize]) <= MAX_PALETTE_BLOCK_HEIGHT
            && (sb_type as i32) >= BLOCK_8X8 as i32,
    )
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_adjusted_tx_size(tx_size: TX_SIZE) -> TX_SIZE {
    match u32::from(tx_size) {
        TX_64X64 | TX_64X32 | TX_32X64 => TX_32X32 as TX_SIZE,
        TX_64X16 => TX_32X16 as TX_SIZE,
        TX_16X64 => TX_16X32 as TX_SIZE,
        _ => tx_size,
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) struct BlockDimensions {
    pub width: i32,
    pub height: i32,
    pub rows_within_bounds: i32,
    pub cols_within_bounds: i32,
}

#[inline]
pub(crate) fn block_dimensions(bsize: BLOCK_SIZE, plane: i32, xd: &MACROBLOCKD) -> BlockDimensions {
    let block_height = i32::from(block_size_high[bsize as usize]);
    let block_width = i32::from(block_size_wide[bsize as usize]);
    let block_rows = if xd.mb_to_bottom_edge >= 0 {
        block_height
    } else {
        (xd.mb_to_bottom_edge >> 3) + block_height
    };
    let block_cols = if xd.mb_to_right_edge >= 0 {
        block_width
    } else {
        (xd.mb_to_right_edge >> 3) + block_width
    };
    let pd = &xd.plane[plane as usize];
    c_assert!(
        !(plane == PLANE_TYPE_Y as i32) || pd.subsampling_x == 0,
        c"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_x == 0)",
        c"upstream/aom/av1/common/blockd.h",
        1531,
        c"av1_get_block_dimensions"
    );
    c_assert!(
        !(plane == PLANE_TYPE_Y as i32) || pd.subsampling_y == 0,
        c"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_y == 0)",
        c"upstream/aom/av1/common/blockd.h",
        1532,
        c"av1_get_block_dimensions"
    );
    c_assert!(
        block_width >= block_cols,
        c"block_width >= block_cols",
        c"upstream/aom/av1/common/blockd.h",
        1533,
        c"av1_get_block_dimensions"
    );
    c_assert!(
        block_height >= block_rows,
        c"block_height >= block_rows",
        c"upstream/aom/av1/common/blockd.h",
        1534,
        c"av1_get_block_dimensions"
    );
    let plane_block_width = block_width >> pd.subsampling_x;
    let plane_block_height = block_height >> pd.subsampling_y;
    let is_chroma_sub8_x = i32::from(plane > 0 && plane_block_width < 4);
    let is_chroma_sub8_y = i32::from(plane > 0 && plane_block_height < 4);
    BlockDimensions {
        width: plane_block_width + 2 * is_chroma_sub8_x,
        height: plane_block_height + 2 * is_chroma_sub8_y,
        rows_within_bounds: (block_rows >> pd.subsampling_y) + 2 * is_chroma_sub8_y,
        cols_within_bounds: (block_cols >> pd.subsampling_x) + 2 * is_chroma_sub8_x,
    }
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD`,
// `plane` is in `0..MAX_MB_PLANE`, and each non-null out-pointer (`width`,
// `height`, `rows_within_bounds`, `cols_within_bounds`) is valid for writes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_block_dimensions(
    bsize: BLOCK_SIZE,
    plane: i32,
    xd: *const MACROBLOCKD,
    width: *mut i32,
    height: *mut i32,
    rows_within_bounds: *mut i32,
    cols_within_bounds: *mut i32,
) {
    let dims = block_dimensions(bsize, plane, &*xd);
    if !width.is_null() {
        core::ptr::write(width, dims.width);
        c_assert!(
            dims.width >= 0,
            c"*width >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1542,
            c"av1_get_block_dimensions"
        );
    }
    if !height.is_null() {
        core::ptr::write(height, dims.height);
        c_assert!(
            dims.height >= 0,
            c"*height >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1546,
            c"av1_get_block_dimensions"
        );
    }
    if !rows_within_bounds.is_null() {
        core::ptr::write(rows_within_bounds, dims.rows_within_bounds);
        c_assert!(
            dims.rows_within_bounds >= 0,
            c"*rows_within_bounds >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1551,
            c"av1_get_block_dimensions"
        );
    }
    if !cols_within_bounds.is_null() {
        core::ptr::write(cols_within_bounds, dims.cols_within_bounds);
        c_assert!(
            dims.cols_within_bounds >= 0,
            c"*cols_within_bounds >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1556,
            c"av1_get_block_dimensions"
        );
    }
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_ext_tx_set_type(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> TxSetType {
    let tx_size_sqr_up = u32::from(txsize_sqr_up_map[tx_size as usize]);
    if tx_size_sqr_up > TX_32X32 {
        return EXT_TX_SET_DCTONLY as TxSetType;
    }
    if tx_size_sqr_up == TX_32X32 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX
        } else {
            EXT_TX_SET_DCTONLY
        }) as TxSetType;
    }
    if use_reduced_set != 0 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX
        } else {
            EXT_TX_SET_DTT4_IDTX
        }) as TxSetType;
    }
    let tx_size_sqr = u32::from(txsize_sqr_map[tx_size as usize]);
    av1_ext_tx_set_lookup[is_inter as usize][usize::from(tx_size_sqr == TX_16X16)]
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_max_eob(tx_size: TX_SIZE) -> i32 {
    if matches!(u32::from(tx_size), TX_64X64 | TX_64X32 | TX_32X64) {
        return 1024;
    }
    if matches!(u32::from(tx_size), TX_16X64 | TX_64X16) {
        return 512;
    }
    tx_size_2d[tx_size as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_max_uv_txsize(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> TX_SIZE {
    let plane_bsize = get_plane_block_size(bsize, subsampling_x, subsampling_y);
    c_assert!(
        (plane_bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"plane_bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.h",
        1381,
        c"av1_get_max_uv_txsize"
    );
    let uv_tx = max_txsize_rect_lookup[plane_bsize as usize];
    av1_get_adjusted_tx_size(uv_tx)
}

#[inline]
pub(crate) fn get_tx_size(plane: i32, xd: &MACROBLOCKD, mbmi: &MB_MODE_INFO) -> TX_SIZE {
    if xd.lossless[mbmi.segment_id() as usize] != 0 {
        return TX_4X4 as TX_SIZE;
    }
    if plane == 0 {
        return mbmi.tx_size;
    }
    let pd = &xd.plane[plane as usize];
    av1_get_max_uv_txsize(mbmi.bsize, pd.subsampling_x, pd.subsampling_y)
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD`,
// `plane` is in `0..MAX_MB_PLANE`, and `*xd.mi` points to an initialized
// `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_tx_size(
    plane: i32,
    xd: *const MACROBLOCKD,
) -> TX_SIZE {
    let xd_ref = &*xd;
    get_tx_size(plane, xd_ref, &*(*xd_ref.mi))
}

#[inline]
fn validate_tx_type(
    mbmi: &MB_MODE_INFO,
    tx_size: TX_SIZE,
    reduced_tx_set: i32,
    mut tx_type: TX_TYPE,
    clamp_to_set: bool,
) -> TX_TYPE {
    let is_inter = i32::from(mbmi_is_inter(mbmi));
    let tx_set_type = av1_get_ext_tx_set_type(tx_size, is_inter, reduced_tx_set);
    if clamp_to_set && av1_ext_tx_used[tx_set_type as usize][tx_type as usize] == 0 {
        tx_type = DCT_DCT as TX_TYPE;
    }
    c_assert!(
        (tx_type as i32) < TX_TYPES as i32,
        c"tx_type < TX_TYPES",
        c"upstream/aom/av1/common/blockd.h",
        1311,
        c"av1_get_tx_type"
    );
    c_assert!(
        av1_ext_tx_used[tx_set_type as usize][tx_type as usize] != 0,
        c"av1_ext_tx_used[av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set)][tx_type]",
        c"upstream/aom/av1/common/blockd.h",
        1313,
        c"av1_get_tx_type"
    );
    tx_type
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD`,
// `*xd.mi` points to an initialized `MB_MODE_INFO`, and when reading the
// transform-type map (non-lossless, `txsize_sqr_up_map[tx_size] <= TX_32X32`,
// and either Y plane or inter UV plane) `xd.tx_type_map` covers the indexed
// `(blk_row, blk_col)` cell at `xd.tx_type_map_stride`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_tx_type(
    xd: *const MACROBLOCKD,
    plane_type: PLANE_TYPE,
    mut blk_row: i32,
    mut blk_col: i32,
    tx_size: TX_SIZE,
    reduced_tx_set: i32,
) -> TX_TYPE {
    let xd_ref = &*xd;
    let mbmi = &*(*xd_ref.mi);
    if xd_ref.lossless[mbmi.segment_id() as usize] != 0
        || (txsize_sqr_up_map[tx_size as usize] as i32) > TX_32X32 as i32
    {
        return DCT_DCT as TX_TYPE;
    }
    let (tx_type, clamp_to_set) = if u32::from(plane_type) == PLANE_TYPE_Y {
        let offset = (blk_row as isize) * (xd_ref.tx_type_map_stride as isize) + (blk_col as isize);
        (*xd_ref.tx_type_map.offset(offset) as TX_TYPE, false)
    } else if mbmi_is_inter(mbmi) {
        let pd = &xd_ref.plane[plane_type as usize];
        blk_row <<= pd.subsampling_y;
        blk_col <<= pd.subsampling_x;
        let offset = (blk_row as isize) * (xd_ref.tx_type_map_stride as isize) + (blk_col as isize);
        (*xd_ref.tx_type_map.offset(offset) as TX_TYPE, true)
    } else {
        (
            intra_mode_to_tx_type_ref(mbmi, PLANE_TYPE_UV as PLANE_TYPE),
            true,
        )
    };
    validate_tx_type(mbmi, tx_size, reduced_tx_set, tx_type, clamp_to_set)
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_txb_size_index(
    bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
) -> i32 {
    static TW_W_LOG2_TABLE: [u8; 22] = [
        0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 0, 1, 1, 2, 2, 3,
    ];
    static TW_H_LOG2_TABLE: [u8; 22] = [
        0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 1, 0, 2, 1, 3, 2,
    ];
    static STRIDE_LOG2_TABLE: [u8; 22] = [
        0, 0, 1, 1, 0, 1, 1, 0, 1, 1, 0, 1, 1, 1, 2, 2, 0, 1, 0, 1, 0, 1,
    ];
    let idx = bsize as usize;
    let index = ((blk_row >> i32::from(TW_H_LOG2_TABLE[idx])) << i32::from(STRIDE_LOG2_TABLE[idx]))
        + (blk_col >> i32::from(TW_W_LOG2_TABLE[idx]));
    c_assert!(
        index < 16,
        c"index < INTER_TX_SIZE_BUF_LEN",
        c"upstream/aom/av1/common/blockd.h",
        1225,
        c"av1_get_txb_size_index"
    );
    index
}

#[inline]
pub(crate) extern "C-unwind" fn block_signals_txsize(bsize: BLOCK_SIZE) -> i32 {
    i32::from((bsize as i32) > BLOCK_4X4 as i32)
}

#[inline]
pub(crate) extern "C-unwind" fn bsize_to_max_depth(bsize: BLOCK_SIZE) -> i32 {
    static BSIZE_TO_MAX_DEPTH_TABLE: [u8; 22] = [
        0, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    ];
    i32::from(BSIZE_TO_MAX_DEPTH_TABLE[bsize as usize])
}

#[inline]
pub(crate) extern "C-unwind" fn bsize_to_tx_size_cat(bsize: BLOCK_SIZE) -> i32 {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.h",
        1350,
        c"bsize_to_tx_size_cat"
    );
    static BSIZE_TO_TX_SIZE_DEPTH_TABLE: [u8; 22] = [
        0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 4, 4, 4, 2, 2, 3, 3, 4, 4,
    ];
    let depth = i32::from(BSIZE_TO_TX_SIZE_DEPTH_TABLE[bsize as usize]);
    c_assert!(
        depth <= TX_SIZES as i32 - (TX_4X4 as i32 + 1),
        c"depth <= MAX_TX_CATS",
        c"upstream/aom/av1/common/blockd.h",
        1355,
        c"bsize_to_tx_size_cat"
    );
    depth - 1
}

#[inline]
pub(crate) fn has_overlappable_neighbors(mbmi: &MB_MODE_INFO) -> bool {
    mbmi.overlappable_neighbors != 0
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn check_num_overlappable_neighbors(
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    i32::from(has_overlappable_neighbors(&*mbmi))
}

#[inline]
pub(crate) extern "C-unwind" fn comp_ref0(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static LUT: [MV_REFERENCE_FRAME; 9] = [
        LAST_FRAME as MV_REFERENCE_FRAME,
        LAST_FRAME as MV_REFERENCE_FRAME,
        LAST_FRAME as MV_REFERENCE_FRAME,
        BWDREF_FRAME as MV_REFERENCE_FRAME,
        LAST2_FRAME as MV_REFERENCE_FRAME,
        LAST2_FRAME as MV_REFERENCE_FRAME,
        LAST3_FRAME as MV_REFERENCE_FRAME,
        BWDREF_FRAME as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as MV_REFERENCE_FRAME,
    ];
    c_assert!(
        LUT.len() as i32 == TOTAL_UNIDIR_COMP_REFS as i32,
        c"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS",
        c"upstream/aom/av1/common/blockd.h",
        397,
        c"comp_ref0"
    );
    LUT[ref_idx as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn comp_ref1(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static LUT: [MV_REFERENCE_FRAME; 9] = [
        LAST2_FRAME as MV_REFERENCE_FRAME,
        LAST3_FRAME as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as MV_REFERENCE_FRAME,
        ALTREF_FRAME as MV_REFERENCE_FRAME,
        LAST3_FRAME as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as MV_REFERENCE_FRAME,
        ALTREF_FRAME as MV_REFERENCE_FRAME,
    ];
    c_assert!(
        LUT.len() as i32 == TOTAL_UNIDIR_COMP_REFS as i32,
        c"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS",
        c"upstream/aom/av1/common/blockd.h",
        413,
        c"comp_ref1"
    );
    LUT[ref_idx as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn compound_ref0_mode(mode: PREDICTION_MODE) -> PREDICTION_MODE {
    static LUT: [PREDICTION_MODE; 25] = [
        DC_PRED as PREDICTION_MODE,
        V_PRED as PREDICTION_MODE,
        H_PRED as PREDICTION_MODE,
        D45_PRED as PREDICTION_MODE,
        D135_PRED as PREDICTION_MODE,
        D113_PRED as PREDICTION_MODE,
        D157_PRED as PREDICTION_MODE,
        D203_PRED as PREDICTION_MODE,
        D67_PRED as PREDICTION_MODE,
        SMOOTH_PRED as PREDICTION_MODE,
        SMOOTH_V_PRED as PREDICTION_MODE,
        SMOOTH_H_PRED as PREDICTION_MODE,
        PAETH_PRED as PREDICTION_MODE,
        NEARESTMV as PREDICTION_MODE,
        NEARMV as PREDICTION_MODE,
        GLOBALMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
        NEARESTMV as PREDICTION_MODE,
        NEARMV as PREDICTION_MODE,
        NEARESTMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
        NEARMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
        GLOBALMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
    ];
    c_assert!(
        LUT.len() as i32 == MB_MODE_COUNT as i32,
        c"NELEMENTS(lut) == MB_MODE_COUNT",
        c"upstream/aom/av1/common/blockd.h",
        113,
        c"compound_ref0_mode"
    );
    c_assert!(
        is_inter_compound_mode(mode) != 0 || is_inter_singleref_mode(mode) != 0,
        c"is_inter_compound_mode(mode) || is_inter_singleref_mode(mode)",
        c"upstream/aom/av1/common/blockd.h",
        114,
        c"compound_ref0_mode"
    );
    LUT[mode as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn compound_ref1_mode(mode: PREDICTION_MODE) -> PREDICTION_MODE {
    static LUT: [PREDICTION_MODE; 25] = [
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        NEARESTMV as PREDICTION_MODE,
        NEARMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
        NEARESTMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
        NEARMV as PREDICTION_MODE,
        GLOBALMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
    ];
    c_assert!(
        LUT.len() as i32 == MB_MODE_COUNT as i32,
        c"NELEMENTS(lut) == MB_MODE_COUNT",
        c"upstream/aom/av1/common/blockd.h",
        146,
        c"compound_ref1_mode"
    );
    c_assert!(
        is_inter_compound_mode(mode) != 0,
        c"is_inter_compound_mode(mode)",
        c"upstream/aom/av1/common/blockd.h",
        147,
        c"compound_ref1_mode"
    );
    LUT[mode as usize]
}

#[inline]
pub(crate) fn bit_depth_info(bd: i32, use_highbitdepth_buf: bool) -> BitDepthInfo {
    let info = BitDepthInfo {
        bit_depth: bd,
        use_highbitdepth_buf: i32::from(use_highbitdepth_buf),
    };
    c_assert!(
        info.use_highbitdepth_buf != 0 || info.bit_depth == 8,
        c"IMPLIES(!bit_depth_info.use_highbitdepth_buf, bit_depth_info.bit_depth == 8)",
        c"upstream/aom/av1/common/blockd.h",
        972,
        c"get_bit_depth_info"
    );
    info
}

// SAFETY: caller guarantees `xd` and `xd.cur_buf` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_bit_depth_info(xd: *const MACROBLOCKD) -> BitDepthInfo {
    bit_depth_info((*xd).bd, is_cur_buf_hbd(xd) != 0)
}

// SAFETY: caller guarantees `xd` and `xd.cur_buf` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_buf_by_bd(
    xd: *const MACROBLOCKD,
    buf16: *mut u8,
) -> *mut u8 {
    if is_cur_buf_hbd(xd) != 0 {
        (buf16 as usize >> 1) as *mut u8
    } else {
        buf16
    }
}

#[inline]
pub(crate) fn default_tx_type(
    plane_type: PLANE_TYPE,
    xd: &MACROBLOCKD,
    mbmi: &MB_MODE_INFO,
    tx_size: TX_SIZE,
    use_screen_content_tools: i32,
) -> TX_TYPE {
    if mbmi_is_inter(mbmi)
        || u32::from(plane_type) != PLANE_TYPE_Y
        || xd.lossless[mbmi.segment_id() as usize] != 0
        || (tx_size as i32) >= TX_32X32 as i32
        || use_screen_content_tools != 0
    {
        return DCT_DCT as TX_TYPE;
    }
    intra_mode_to_tx_type_ref(mbmi, plane_type)
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD` and
// `*xd.mi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_default_tx_type(
    plane_type: PLANE_TYPE,
    xd: *const MACROBLOCKD,
    tx_size: TX_SIZE,
    use_screen_content_tools: i32,
) -> TX_TYPE {
    let xd_ref = &*xd;
    default_tx_type(
        plane_type,
        xd_ref,
        &*(*xd_ref.mi),
        tx_size,
        use_screen_content_tools,
    )
}

#[inline]
pub(crate) extern "C-unwind" fn get_ext_tx_set(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> i32 {
    let set_type = av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set);
    ext_tx_set_index[is_inter as usize][set_type as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn get_ext_tx_types(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> i32 {
    let set_type = av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set);
    av1_num_ext_tx_set[set_type as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn get_partition_subsize(
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) -> BLOCK_SIZE {
    if partition as u32 == PARTITION_INVALID {
        return BLOCK_INVALID;
    }
    let sqr_bsize_idx = get_sqr_bsize_idx(bsize);
    if sqr_bsize_idx >= SQR_BLOCK_SIZES {
        BLOCK_INVALID
    } else {
        subsize_lookup[partition as usize][sqr_bsize_idx as usize]
    }
}

#[inline]
pub(crate) extern "C-unwind" fn get_sqr_bsize_idx(bsize: BLOCK_SIZE) -> i32 {
    match bsize {
        BLOCK_4X4 => 0,
        BLOCK_8X8 => 1,
        BLOCK_16X16 => 2,
        BLOCK_32X32 => 3,
        BLOCK_64X64 => 4,
        BLOCK_128X128 => 5,
        _ => SQR_BLOCK_SIZES,
    }
}

#[inline]
pub(crate) extern "C-unwind" fn get_uv_mode(mode: UV_PREDICTION_MODE) -> PREDICTION_MODE {
    c_assert!(
        (mode as i32) < UV_INTRA_MODES as i32,
        c"mode < UV_INTRA_MODES",
        c"upstream/aom/av1/common/blockd.h",
        350,
        c"get_uv_mode"
    );
    static UV2Y: [PREDICTION_MODE; 16] = [
        DC_PRED as PREDICTION_MODE,
        V_PRED as PREDICTION_MODE,
        H_PRED as PREDICTION_MODE,
        D45_PRED as PREDICTION_MODE,
        D135_PRED as PREDICTION_MODE,
        D113_PRED as PREDICTION_MODE,
        D157_PRED as PREDICTION_MODE,
        D203_PRED as PREDICTION_MODE,
        D67_PRED as PREDICTION_MODE,
        SMOOTH_PRED as PREDICTION_MODE,
        SMOOTH_V_PRED as PREDICTION_MODE,
        SMOOTH_H_PRED as PREDICTION_MODE,
        PAETH_PRED as PREDICTION_MODE,
        DC_PRED as PREDICTION_MODE,
        INTRA_INVALID as PREDICTION_MODE,
        INTRA_INVALID as PREDICTION_MODE,
    ];
    UV2Y[mode as usize]
}

#[inline]
pub(crate) fn vartx_max_txsize(
    xd: &MACROBLOCKD,
    mbmi: &MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if xd.lossless[mbmi.segment_id() as usize] != 0 {
        return TX_4X4 as i32;
    }
    let max_txsize = max_txsize_rect_lookup[bsize as usize];
    if plane == 0 {
        max_txsize as i32
    } else {
        av1_get_adjusted_tx_size(max_txsize) as i32
    }
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD` and
// `*xd.mi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_vartx_max_txsize(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    let xd_ref = &*xd;
    vartx_max_txsize(xd_ref, &*(*xd_ref.mi), bsize, plane)
}

#[inline]
pub(crate) fn mbmi_has_second_ref(mbmi: &MB_MODE_INFO) -> bool {
    i32::from(mbmi.ref_frame[1]) > INTRA_FRAME as i32
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    i32::from(mbmi_has_second_ref(&*mbmi))
}

#[inline]
pub(crate) fn mbmi_has_uni_comp_refs(mbmi: &MB_MODE_INFO) -> bool {
    mbmi_has_second_ref(mbmi)
        && ((i32::from(mbmi.ref_frame[0]) >= BWDREF_FRAME as i32)
            == (i32::from(mbmi.ref_frame[1]) >= BWDREF_FRAME as i32))
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn has_uni_comp_refs(mbmi: *const MB_MODE_INFO) -> i32 {
    i32::from(mbmi_has_uni_comp_refs(&*mbmi))
}

#[inline]
pub(crate) extern "C-unwind" fn have_nearmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from(matches!(
        mode as u32,
        NEARMV | NEAR_NEARMV | NEAR_NEWMV | NEW_NEARMV
    ))
}

#[inline]
pub(crate) extern "C-unwind" fn have_newmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from(matches!(
        mode as u32,
        NEWMV | NEW_NEWMV | NEAREST_NEWMV | NEW_NEARESTMV | NEAR_NEWMV | NEW_NEARMV
    ))
}

#[inline]
pub(crate) fn intra_mode_to_tx_type_ref(mbmi: &MB_MODE_INFO, plane_type: PLANE_TYPE) -> TX_TYPE {
    static INTRA_MODE_TO_TX_TYPE: [TX_TYPE; 13] = [
        DCT_DCT as TX_TYPE,
        ADST_DCT as TX_TYPE,
        DCT_ADST as TX_TYPE,
        DCT_DCT as TX_TYPE,
        ADST_ADST as TX_TYPE,
        ADST_DCT as TX_TYPE,
        DCT_ADST as TX_TYPE,
        DCT_ADST as TX_TYPE,
        ADST_DCT as TX_TYPE,
        ADST_ADST as TX_TYPE,
        ADST_DCT as TX_TYPE,
        DCT_ADST as TX_TYPE,
        ADST_ADST as TX_TYPE,
    ];
    let mode = if u32::from(plane_type) == PLANE_TYPE_Y {
        mbmi.mode
    } else {
        get_uv_mode(mbmi.uv_mode)
    };
    c_assert!(
        (mode as i32) < INTRA_MODES as i32,
        c"mode < INTRA_MODES",
        c"upstream/aom/av1/common/blockd.h",
        1026,
        c"intra_mode_to_tx_type"
    );
    INTRA_MODE_TO_TX_TYPE[mode as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn is_comp_ref_allowed(bsize: BLOCK_SIZE) -> i32 {
    i32::from(block_size_wide[bsize as usize].min(block_size_high[bsize as usize]) >= 8)
}

// SAFETY: caller guarantees `xd` and `xd.cur_buf` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    i32::from(((*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH) != 0)
}

#[inline]
pub(crate) fn mbmi_is_global_mv_block(mbmi: &MB_MODE_INFO, wmtype: TransformationType) -> bool {
    let block_size_allowed =
        block_size_wide[mbmi.bsize as usize].min(block_size_high[mbmi.bsize as usize]) >= 8;
    matches!(mbmi.mode as u32, GLOBALMV | GLOBAL_GLOBALMV)
        && (wmtype as i32) > TRANSLATION as i32
        && block_size_allowed
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_global_mv_block(
    mbmi: *const MB_MODE_INFO,
    type_0: TransformationType,
) -> i32 {
    i32::from(mbmi_is_global_mv_block(&*mbmi, type_0))
}

#[inline]
pub(crate) extern "C-unwind" fn is_inter_compound_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from(
        (mode as i32) >= COMP_INTER_MODE_START as i32 && (mode as i32) < COMP_INTER_MODE_END as i32,
    )
}

#[inline]
pub(crate) extern "C-unwind" fn is_inter_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from((mode as i32) >= INTER_MODE_START as i32 && (mode as i32) < INTER_MODE_END as i32)
}

#[inline]
pub(crate) extern "C-unwind" fn is_inter_singleref_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from(
        (mode as i32) >= SINGLE_INTER_MODE_START as i32
            && (mode as i32) < SINGLE_INTER_MODE_END as i32,
    )
}

#[inline]
pub(crate) fn mbmi_is_interintra_allowed(mbmi: &MB_MODE_INFO) -> bool {
    is_interintra_allowed_bsize(mbmi.bsize) != 0
        && is_interintra_allowed_mode(mbmi.mode) != 0
        && interintra_allowed_ref(&mbmi.ref_frame)
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_interintra_allowed(mbmi: *const MB_MODE_INFO) -> i32 {
    i32::from(mbmi_is_interintra_allowed(&*mbmi))
}

#[inline]
pub(crate) extern "C-unwind" fn is_interintra_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    i32::from((bsize as i32) >= BLOCK_8X8 as i32 && (bsize as i32) <= BLOCK_32X32 as i32)
}

#[inline]
pub(crate) extern "C-unwind" fn is_interintra_allowed_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from(
        (mode as i32) >= SINGLE_INTER_MODE_START as i32
            && (mode as i32) < SINGLE_INTER_MODE_END as i32,
    )
}

#[inline]
pub(crate) fn interintra_allowed_ref(rf: &[MV_REFERENCE_FRAME; 2]) -> bool {
    i32::from(rf[0]) > INTRA_FRAME as i32 && i32::from(rf[1]) <= INTRA_FRAME as i32
}

#[inline]
pub(crate) fn mbmi_is_interintra_pred(mbmi: &MB_MODE_INFO) -> bool {
    i32::from(mbmi.ref_frame[0]) > INTRA_FRAME as i32
        && i32::from(mbmi.ref_frame[1]) == INTRA_FRAME as i32
        && mbmi_is_interintra_allowed(mbmi)
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_interintra_pred(mbmi: *const MB_MODE_INFO) -> i32 {
    i32::from(mbmi_is_interintra_pred(&*mbmi))
}

#[inline]
pub(crate) extern "C-unwind" fn is_masked_compound_type(type_0: COMPOUND_TYPE) -> i32 {
    i32::from(matches!(type_0 as u32, COMPOUND_WEDGE | COMPOUND_DIFFWTD))
}

#[inline]
pub(crate) extern "C-unwind" fn is_motion_variation_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.h",
        1461,
        c"is_motion_variation_allowed_bsize"
    );
    i32::from(block_size_wide[bsize as usize].min(block_size_high[bsize as usize]) >= 8)
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_neighbor_overlappable(mbmi: *const MB_MODE_INFO) -> i32 {
    i32::from(mbmi_is_inter(&*mbmi))
}

#[inline]
pub(crate) fn nontrans_global_motion(
    global_motion: &[WarpedMotionParams],
    mbmi: &MB_MODE_INFO,
) -> bool {
    if !matches!(mbmi.mode as u32, GLOBALMV | GLOBAL_GLOBALMV) {
        return false;
    }
    if mi_size_wide[mbmi.bsize as usize].min(mi_size_high[mbmi.bsize as usize]) < 2 {
        return false;
    }
    let num_refs = 1 + usize::from(mbmi_has_second_ref(mbmi));
    for ref_idx in 0..num_refs {
        if u32::from(global_motion[mbmi.ref_frame[ref_idx] as usize].wmtype) == TRANSLATION {
            return false;
        }
    }
    true
}

// SAFETY: caller guarantees `xd` and `mbmi` point to initialized structs, and
// when `mbmi` is a >=8x8 `GLOBALMV`/`GLOBAL_GLOBALMV` block, `xd.global_motion`
// points to an array of `REF_FRAMES` initialized `WarpedMotionParams` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_nontrans_global_motion(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    let mbmi_ref = &*mbmi;
    if !matches!(mbmi_ref.mode as u32, GLOBALMV | GLOBAL_GLOBALMV) {
        return 0;
    }
    if mi_size_wide[mbmi_ref.bsize as usize].min(mi_size_high[mbmi_ref.bsize as usize]) < 2 {
        return 0;
    }
    let gm = core::slice::from_raw_parts((*xd).global_motion, REF_FRAMES as usize);
    i32::from(nontrans_global_motion(gm, mbmi_ref))
}

#[inline]
pub(crate) extern "C-unwind" fn is_rect_tx(tx_size: TX_SIZE) -> i32 {
    i32::from((tx_size as i32) >= TX_SIZES as i32)
}

#[inline]
pub(crate) fn allowed_motion_mode(
    gm_type: TransformationType,
    force_integer_mv: i32,
    is_ref0_scaled: bool,
    mbmi: &MB_MODE_INFO,
    allow_warped_motion: i32,
) -> MOTION_MODE {
    if !has_overlappable_neighbors(mbmi) {
        return SIMPLE_TRANSLATION as MOTION_MODE;
    }
    if force_integer_mv == 0 && mbmi_is_global_mv_block(mbmi, gm_type) {
        return SIMPLE_TRANSLATION as MOTION_MODE;
    }
    if is_motion_variation_allowed_bsize(mbmi.bsize) != 0
        && is_inter_mode(mbmi.mode) != 0
        && i32::from(mbmi.ref_frame[1]) != INTRA_FRAME as i32
        && !mbmi_has_second_ref(mbmi)
    {
        c_assert!(
            !mbmi_has_second_ref(mbmi),
            c"!has_second_ref(mbmi)",
            c"upstream/aom/av1/common/blockd.h",
            1488,
            c"motion_mode_allowed"
        );
        if mbmi.num_proj_ref >= 1
            && allow_warped_motion != 0
            && force_integer_mv == 0
            && !is_ref0_scaled
        {
            return WARPED_CAUSAL as MOTION_MODE;
        }
        return OBMC_CAUSAL as MOTION_MODE;
    }
    SIMPLE_TRANSLATION as MOTION_MODE
}

// SAFETY: caller guarantees `xd` and `mbmi` point to initialized structs,
// `gm_params` covers `mbmi.ref_frame[0]` when `xd.cur_frame_force_integer_mv == 0`,
// and `xd.block_ref_scale_factors[0]` is valid when warped motion is checked.
#[inline]
pub(crate) unsafe extern "C-unwind" fn motion_mode_allowed(
    gm_params: *const WarpedMotionParams,
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    allow_warped_motion: i32,
) -> MOTION_MODE {
    let xd_ref = &*xd;
    let mbmi_ref = &*mbmi;
    if !has_overlappable_neighbors(mbmi_ref) {
        return SIMPLE_TRANSLATION as MOTION_MODE;
    }
    let gm_type = if xd_ref.cur_frame_force_integer_mv == 0 {
        (*gm_params.offset(mbmi_ref.ref_frame[0] as isize)).wmtype
    } else {
        IDENTITY as TransformationType
    };
    let is_ref0_scaled = if is_motion_variation_allowed_bsize(mbmi_ref.bsize) != 0
        && is_inter_mode(mbmi_ref.mode) != 0
        && i32::from(mbmi_ref.ref_frame[1]) != INTRA_FRAME as i32
        && !mbmi_has_second_ref(mbmi_ref)
        && mbmi_ref.num_proj_ref >= 1
        && allow_warped_motion != 0
        && xd_ref.cur_frame_force_integer_mv == 0
    {
        av1_is_scaled(xd_ref.block_ref_scale_factors[0]) != 0
    } else {
        false
    };
    allowed_motion_mode(
        gm_type,
        xd_ref.cur_frame_force_integer_mv,
        is_ref0_scaled,
        mbmi_ref,
        allow_warped_motion,
    )
}

#[inline]
pub(crate) extern "C-unwind" fn tx_size_from_tx_mode(
    bsize: BLOCK_SIZE,
    tx_mode: TX_MODE,
) -> TX_SIZE {
    let largest_tx_size = tx_mode_to_biggest_tx_size[tx_mode as usize];
    let max_rect_tx_size = max_txsize_rect_lookup[bsize as usize];
    if bsize == BLOCK_4X4 {
        return max_txsize_lookup[bsize as usize].min(largest_tx_size);
    }
    if (txsize_sqr_map[max_rect_tx_size as usize] as i32) <= largest_tx_size as i32 {
        max_rect_tx_size
    } else {
        largest_tx_size
    }
}

#[inline]
pub(crate) fn for_each_txk_cell(
    blk_row: usize,
    blk_col: usize,
    tx_size: TX_SIZE,
    mut f: impl FnMut(usize, usize),
) {
    f(blk_row, blk_col);
    let txw = tx_size_wide_unit[tx_size as usize] as usize;
    let txh = tx_size_high_unit[tx_size as usize] as usize;
    if txw == tx_size_wide_unit[TX_64X64 as usize] as usize
        || txh == tx_size_high_unit[TX_64X64 as usize] as usize
    {
        let tx_unit = tx_size_wide_unit[TX_16X16 as usize] as usize;
        let mut idy = 0;
        while idy < txh {
            let mut idx = 0;
            while idx < txw {
                f(blk_row + idy, blk_col + idx);
                idx += tx_unit;
            }
            idy += tx_unit;
        }
    }
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD` with
// non-negative `tx_type_map_stride`, `blk_row`, and `blk_col`, and
// `xd.tx_type_map` covers `(blk_row, blk_col)` and, for 64-wide/high
// transforms, all `(blk_row + idy, blk_col + idx)` cells written at stride
// `xd.tx_type_map_stride`. Writes strictly the target block's cells via raw
// pointers so concurrent workers may update disjoint blocks in the frame-wide
// `tx_type_map`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn update_txk_array(
    xd: *mut MACROBLOCKD,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
) {
    let map = (*xd).tx_type_map;
    let stride = (*xd).tx_type_map_stride as isize;
    let val = tx_type as u8;
    for_each_txk_cell(blk_row as usize, blk_col as usize, tx_size, |r, c| {
        core::ptr::write(map.offset((r as isize) * stride + (c as isize)), val);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tx_size_and_eob_helpers() {
        assert_eq!(
            av1_get_adjusted_tx_size(TX_64X64 as TX_SIZE),
            TX_32X32 as TX_SIZE
        );
        assert_eq!(
            av1_get_adjusted_tx_size(TX_64X32 as TX_SIZE),
            TX_32X32 as TX_SIZE
        );
        assert_eq!(
            av1_get_adjusted_tx_size(TX_32X64 as TX_SIZE),
            TX_32X32 as TX_SIZE
        );
        assert_eq!(
            av1_get_adjusted_tx_size(TX_64X16 as TX_SIZE),
            TX_32X16 as TX_SIZE
        );
        assert_eq!(
            av1_get_adjusted_tx_size(TX_16X64 as TX_SIZE),
            TX_16X32 as TX_SIZE
        );
        assert_eq!(
            av1_get_adjusted_tx_size(TX_16X16 as TX_SIZE),
            TX_16X16 as TX_SIZE
        );

        assert_eq!(av1_get_max_eob(TX_64X64 as TX_SIZE), 1024);
        assert_eq!(av1_get_max_eob(TX_64X32 as TX_SIZE), 1024);
        assert_eq!(av1_get_max_eob(TX_16X64 as TX_SIZE), 512);
        assert_eq!(av1_get_max_eob(TX_8X8 as TX_SIZE), 64);

        assert_eq!(
            av1_get_ext_tx_set_type(TX_64X64 as TX_SIZE, 1, 0),
            EXT_TX_SET_DCTONLY as TxSetType
        );
        assert_eq!(
            av1_get_ext_tx_set_type(TX_32X32 as TX_SIZE, 1, 0),
            EXT_TX_SET_DCT_IDTX as TxSetType
        );
        assert_eq!(
            av1_get_ext_tx_set_type(TX_32X32 as TX_SIZE, 0, 0),
            EXT_TX_SET_DCTONLY as TxSetType
        );
        assert_eq!(
            av1_get_ext_tx_set_type(TX_8X8 as TX_SIZE, 1, 0),
            EXT_TX_SET_ALL16 as TxSetType
        );
        assert_eq!(
            av1_get_ext_tx_set_type(TX_16X16 as TX_SIZE, 0, 0),
            EXT_TX_SET_DTT4_IDTX as TxSetType
        );
    }

    #[test]
    fn palette_partition_and_txk_map() {
        assert_eq!(av1_allow_palette(1, BLOCK_4X4), 0);
        assert_eq!(av1_allow_palette(1, BLOCK_8X8), 1);
        assert_eq!(av1_allow_palette(1, BLOCK_64X64), 1);
        assert_eq!(av1_allow_palette(1, BLOCK_128X128), 0);
        assert_eq!(av1_allow_palette(0, BLOCK_16X16), 0);

        assert_eq!(
            get_partition_subsize(BLOCK_16X16, PARTITION_SPLIT as PARTITION_TYPE),
            BLOCK_8X8
        );
        assert_eq!(
            get_partition_subsize(BLOCK_16X16, PARTITION_INVALID as PARTITION_TYPE),
            BLOCK_INVALID
        );

        #[derive(Copy, Clone)]
        struct SendMap(*mut u8);
        impl SendMap {
            fn as_ptr(self) -> *mut u8 {
                self.0
            }
        }
        // SAFETY: test threads write strictly disjoint blocks inside `buf`.
        unsafe impl Send for SendMap {}

        let stride = 32usize;
        let mut buf = vec![0u8; stride * 20];
        let base = SendMap(buf.as_mut_ptr());

        std::thread::scope(|s| {
            let t1 = s.spawn(move || {
                // SAFETY: `MACROBLOCKD` is a C-layout POD struct.
                let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
                xd.tx_type_map = base.as_ptr();
                xd.tx_type_map_stride = stride as i32;
                // SAFETY: writes block `(2, 0..16)` and `(1, 3)` (disjoint from column 16..32).
                unsafe {
                    update_txk_array(&raw mut xd, 2, 0, TX_64X16 as TX_SIZE, IDTX as TX_TYPE);
                    update_txk_array(&raw mut xd, 1, 3, TX_8X8 as TX_SIZE, ADST_DCT as TX_TYPE);
                }
            });
            let t2 = s.spawn(move || {
                // SAFETY: `MACROBLOCKD` is a C-layout POD struct.
                let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
                xd.tx_type_map = base.as_ptr();
                xd.tx_type_map_stride = stride as i32;
                // SAFETY: writes block `(2, 16..32)` and `(1, 19)` (disjoint from column 0..16).
                unsafe {
                    update_txk_array(&raw mut xd, 2, 16, TX_64X16 as TX_SIZE, V_DCT as TX_TYPE);
                    update_txk_array(&raw mut xd, 1, 19, TX_8X8 as TX_SIZE, H_DCT as TX_TYPE);
                }
            });
            t1.join().unwrap();
            t2.join().unwrap();
        });

        for dx in (0..16).step_by(4) {
            assert_eq!(buf[2 * stride + dx], IDTX as u8);
            assert_eq!(buf[2 * stride + 16 + dx], V_DCT as u8);
        }
        assert_eq!(buf[2 * stride + 1], 0);
        assert_eq!(buf[2 * stride + 17], 0);
        assert_eq!(buf[stride + 3], ADST_DCT as u8);
        assert_eq!(buf[stride + 19], H_DCT as u8);
    }
}
