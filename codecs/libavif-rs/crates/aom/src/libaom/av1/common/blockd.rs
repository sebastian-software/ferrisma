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
    i32::from((*mbmi).use_intrabc() != 0)
}

#[inline]
pub(crate) fn mbmi_is_inter(mbmi: &MB_MODE_INFO) -> bool {
    mbmi_is_intrabc(mbmi) || i32::from(mbmi.ref_frame[0]) > INTRA_FRAME as i32
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    i32::from((*mbmi).use_intrabc() != 0 || i32::from((*mbmi).ref_frame[0]) > INTRA_FRAME)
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

#[inline]
fn neighbor_block_mode(
    mi: Option<(bool, bool, PREDICTION_MODE)>,
    line: u32,
    cond: &core::ffi::CStr,
    func: &core::ffi::CStr,
) -> PREDICTION_MODE {
    let Some((is_inter, is_intrabc, mode)) = mi else {
        return DC_PRED as PREDICTION_MODE;
    };
    c_assert!(
        !is_inter || is_intrabc,
        cond,
        c"upstream/aom/av1/common/blockd.c",
        line,
        func
    );
    mode
}

#[inline]
fn left_mode_val(mi: Option<(bool, bool, PREDICTION_MODE)>) -> PREDICTION_MODE {
    neighbor_block_mode(
        mi,
        19,
        c"!is_inter_block(left_mi) || is_intrabc_block(left_mi)",
        c"av1_left_block_mode",
    )
}

#[inline]
fn above_mode_val(mi: Option<(bool, bool, PREDICTION_MODE)>) -> PREDICTION_MODE {
    neighbor_block_mode(
        mi,
        25,
        c"!is_inter_block(above_mi) || is_intrabc_block(above_mi)",
        c"av1_above_block_mode",
    )
}

// SAFETY: caller guarantees `mi` is null or points to an initialized `MB_MODE_INFO`.
pub unsafe extern "C-unwind" fn av1_left_block_mode(mi: *const MB_MODE_INFO) -> PREDICTION_MODE {
    let v = (!mi.is_null()).then(|| {
        (
            is_inter_block(mi) != 0,
            is_intrabc_block(mi) != 0,
            (*mi).mode,
        )
    });
    left_mode_val(v)
}

// SAFETY: caller guarantees `mi` is null or points to an initialized `MB_MODE_INFO`.
pub unsafe extern "C-unwind" fn av1_above_block_mode(mi: *const MB_MODE_INFO) -> PREDICTION_MODE {
    let v = (!mi.is_null()).then(|| {
        (
            is_inter_block(mi) != 0,
            is_intrabc_block(mi) != 0,
            (*mi).mode,
        )
    });
    above_mode_val(v)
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

// SAFETY: caller guarantees `xd` and `pd` point to initialized structs, `p`
// is in `0..MAX_MB_PLANE`, and `pd.{above,left}_entropy_context` shifted by
// `aoff`/`loff` have `tx_size_{wide,high}_unit[ts]` non-overlapping writable entries.
pub unsafe extern "C-unwind" fn av1_set_entropy_contexts(
    xd: *const MACROBLOCKD,
    pd: *mut macroblockd_plane,
    p: i32,
    pbs: BLOCK_SIZE,
    ts: TX_SIZE,
    eob: i32,
    aoff: i32,
    loff: i32,
) {
    let (pl, tw, th) = (
        &raw const (*xd).plane[p as usize],
        tx_size_wide_unit[ts as usize] as usize,
        tx_size_high_unit[ts as usize] as usize,
    );
    let a = core::slice::from_raw_parts_mut(
        (*pd).above_entropy_context.offset(aoff as isize).cast(),
        tw,
    );
    let l = core::slice::from_raw_parts_mut(
        (*pd).left_entropy_context.offset(loff as isize).cast(),
        th,
    );
    set_entropy_contexts(
        a,
        l,
        (*xd).mb_to_right_edge,
        (*xd).mb_to_bottom_edge,
        (*pl).subsampling_x,
        (*pl).subsampling_y,
        pbs,
        ts,
        eob,
        aoff,
        loff,
    );
}

#[inline]
fn reset_entropy_plane_dims(bsize: BLOCK_SIZE, ss_x: i32, ss_y: i32) -> (usize, usize) {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.c",
        60,
        c"av1_reset_entropy_context"
    );
    let pbs = get_plane_block_size(bsize, ss_x, ss_y);
    (
        usize::from(mi_size_wide[pbs as usize]),
        usize::from(mi_size_high[pbs as usize]),
    )
}

#[inline]
fn reset_entropy_ctx_core(
    bs: BLOCK_SIZE,
    np: i32,
    is_chroma_ref: bool,
    mut clear_plane: impl FnMut(usize, &dyn Fn(i32, i32) -> (usize, usize)),
) {
    let n = (1 + (np - 1) * i32::from(is_chroma_ref)) as usize;
    let dims = |sx, sy| reset_entropy_plane_dims(bs, sx, sy);
    for i in 0..n {
        clear_plane(i, &dims);
    }
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD`,
// `np` is in `1..=MAX_MB_PLANE`, and each active plane's entropy context
// pointers cover the plane's MI width and height in writable entries.
pub unsafe extern "C-unwind" fn av1_reset_entropy_context(
    xd: *mut MACROBLOCKD,
    bs: BLOCK_SIZE,
    np: i32,
) {
    reset_entropy_ctx_core(bs, np, (*xd).is_chroma_ref, |i, dims| {
        let pl = &raw const (*xd).plane[i];
        let (tw, th) = dims((*pl).subsampling_x, (*pl).subsampling_y);
        core::slice::from_raw_parts_mut((*pl).above_entropy_context.cast(), tw)
            .fill(MaybeUninit::new(0u8));
        core::slice::from_raw_parts_mut((*pl).left_entropy_context.cast(), th)
            .fill(MaybeUninit::new(0u8));
    });
}

pub(crate) fn reset_loop_filter_delta_fields(
    delta_lf_from_base: &mut i8,
    delta_lf: &mut [i8; FRAME_LF_COUNT as usize],
    num_planes: i32,
) {
    *delta_lf_from_base = 0;
    let frame_lf_count = if num_planes > 1 {
        FRAME_LF_COUNT
    } else {
        FRAME_LF_COUNT - 2
    } as usize;
    delta_lf[..frame_lf_count].fill(0);
}

// SAFETY: caller guarantees `xd` points to a valid writable `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_reset_loop_filter_delta(xd: *mut MACROBLOCKD, np: i32) {
    reset_loop_filter_delta_fields(
        &mut *(&raw mut (*xd).delta_lf_from_base),
        &mut *(&raw mut (*xd).delta_lf),
        np,
    );
}

// SAFETY: caller guarantees `xd` points to a valid writable `MACROBLOCKD` and
// `num_planes` is in `0..=MAX_MB_PLANE`.
pub unsafe extern "C-unwind" fn av1_reset_loop_restoration(xd: *mut MACROBLOCKD, np: i32) {
    for p in 0..np as usize {
        set_default_wiener(&raw mut (*xd).wiener_info[p]);
        set_default_sgrproj(&raw mut (*xd).sgrproj_info[p]);
    }
}

pub(crate) fn setup_block_planes_arr(
    planes_arr: &mut [macroblockd_plane; 3],
    ss_x: i32,
    ss_y: i32,
    num_planes: i32,
) {
    let planes = num_planes as usize;
    for i in 0..planes {
        planes_arr[i].plane_type = get_plane_type(i as i32);
        planes_arr[i].subsampling_x = if i != 0 { ss_x } else { 0 };
        planes_arr[i].subsampling_y = if i != 0 { ss_y } else { 0 };
    }
    for p in &mut planes_arr[planes..(MAX_MB_PLANE as usize)] {
        p.subsampling_x = 1;
        p.subsampling_y = 1;
    }
}

// SAFETY: caller guarantees `xd` points to a valid writable `MACROBLOCKD` and
// `num_planes` is in `0..=MAX_MB_PLANE`.
pub unsafe extern "C-unwind" fn av1_setup_block_planes(
    xd: *mut MACROBLOCKD,
    sx: i32,
    sy: i32,
    np: i32,
) {
    setup_block_planes_arr(&mut *(&raw mut (*xd).plane), sx, sy, np);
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
fn block_dimensions_fields(
    bsize: BLOCK_SIZE,
    plane: i32,
    mb_to_bottom_edge: i32,
    mb_to_right_edge: i32,
    ss_x: i32,
    ss_y: i32,
    check: [bool; 4],
) -> BlockDimensions {
    let block_height = i32::from(block_size_high[bsize as usize]);
    let block_width = i32::from(block_size_wide[bsize as usize]);
    let block_rows = if mb_to_bottom_edge >= 0 {
        block_height
    } else {
        (mb_to_bottom_edge >> 3) + block_height
    };
    let block_cols = if mb_to_right_edge >= 0 {
        block_width
    } else {
        (mb_to_right_edge >> 3) + block_width
    };
    c_assert!(
        !(plane == PLANE_TYPE_Y as i32) || ss_x == 0,
        c"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_x == 0)",
        c"upstream/aom/av1/common/blockd.h",
        1531,
        c"av1_get_block_dimensions"
    );
    c_assert!(
        !(plane == PLANE_TYPE_Y as i32) || ss_y == 0,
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
    let plane_block_width = block_width >> ss_x;
    let plane_block_height = block_height >> ss_y;
    let sub8_x = i32::from(plane > 0 && plane_block_width < 4);
    let sub8_y = i32::from(plane > 0 && plane_block_height < 4);
    let dims = BlockDimensions {
        width: plane_block_width + 2 * sub8_x,
        height: plane_block_height + 2 * sub8_y,
        rows_within_bounds: (block_rows >> ss_y) + 2 * sub8_y,
        cols_within_bounds: (block_cols >> ss_x) + 2 * sub8_x,
    };
    if check[0] {
        c_assert!(
            dims.width >= 0,
            c"*width >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1542,
            c"av1_get_block_dimensions"
        );
    }
    if check[1] {
        c_assert!(
            dims.height >= 0,
            c"*height >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1546,
            c"av1_get_block_dimensions"
        );
    }
    if check[2] {
        c_assert!(
            dims.rows_within_bounds >= 0,
            c"*rows_within_bounds >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1551,
            c"av1_get_block_dimensions"
        );
    }
    if check[3] {
        c_assert!(
            dims.cols_within_bounds >= 0,
            c"*cols_within_bounds >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1556,
            c"av1_get_block_dimensions"
        );
    }
    dims
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD`,
// `plane` is in `0..MAX_MB_PLANE`, and each non-null out-pointer is valid for writes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_block_dimensions(
    bs: BLOCK_SIZE,
    p: i32,
    xd: *const MACROBLOCKD,
    w: *mut i32,
    h: *mut i32,
    rb: *mut i32,
    cb: *mut i32,
) {
    let pl = &raw const (*xd).plane[p as usize];
    let c = [!w.is_null(), !h.is_null(), !rb.is_null(), !cb.is_null()];
    let d = block_dimensions_fields(
        bs,
        p,
        (*xd).mb_to_bottom_edge,
        (*xd).mb_to_right_edge,
        (*pl).subsampling_x,
        (*pl).subsampling_y,
        c,
    );
    for (o, v) in [
        (w, d.width),
        (h, d.height),
        (rb, d.rows_within_bounds),
        (cb, d.cols_within_bounds),
    ] {
        if !o.is_null() {
            o.write(v);
        }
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
fn tx_size_fields(
    plane: i32,
    lossless: bool,
    tx: TX_SIZE,
    bs: BLOCK_SIZE,
    sx: i32,
    sy: i32,
) -> TX_SIZE {
    if lossless {
        TX_4X4 as TX_SIZE
    } else if plane == 0 {
        tx
    } else {
        av1_get_max_uv_txsize(bs, sx, sy)
    }
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD`,
// `plane` is in `0..MAX_MB_PLANE`, and `*xd.mi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_tx_size(p: i32, xd: *const MACROBLOCKD) -> TX_SIZE {
    let (m, pl) = (*(*xd).mi, &raw const (*xd).plane[p as usize]);
    tx_size_fields(
        p,
        (*xd).lossless[(*m).segment_id() as usize] != 0,
        (*m).tx_size,
        (*m).bsize,
        (*pl).subsampling_x,
        (*pl).subsampling_y,
    )
}

#[inline]
fn intra_mode_to_tx_type_vals(
    mode: PREDICTION_MODE,
    uv_mode: UV_PREDICTION_MODE,
    pt: PLANE_TYPE,
) -> TX_TYPE {
    static LUT: [TX_TYPE; 13] = [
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
    let m = if u32::from(pt) == PLANE_TYPE_Y {
        mode
    } else {
        get_uv_mode(uv_mode)
    };
    c_assert!(
        (m as i32) < INTRA_MODES as i32,
        c"mode < INTRA_MODES",
        c"upstream/aom/av1/common/blockd.h",
        1026,
        c"intra_mode_to_tx_type"
    );
    LUT[m as usize]
}

#[inline]
fn validate_tx_type_flags(
    is_inter: bool,
    tx_size: TX_SIZE,
    reduced: i32,
    mut tt: TX_TYPE,
    clamp_to_set: bool,
) -> TX_TYPE {
    let set = av1_get_ext_tx_set_type(tx_size, i32::from(is_inter), reduced);
    if clamp_to_set && av1_ext_tx_used[set as usize][tt as usize] == 0 {
        tt = DCT_DCT as TX_TYPE;
    }
    c_assert!(
        (tt as i32) < TX_TYPES as i32,
        c"tx_type < TX_TYPES",
        c"upstream/aom/av1/common/blockd.h",
        1311,
        c"av1_get_tx_type"
    );
    c_assert!(av1_ext_tx_used[set as usize][tt as usize] != 0, c"av1_ext_tx_used[av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set)][tx_type]", c"upstream/aom/av1/common/blockd.h", 1313, c"av1_get_tx_type");
    tt
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn tx_type_core(
    lossless: bool,
    inter: bool,
    pt: PLANE_TYPE,
    r: i32,
    c: i32,
    ts: TX_SIZE,
    red: i32,
    sx: i32,
    sy: i32,
    mode: PREDICTION_MODE,
    uv_mode: UV_PREDICTION_MODE,
    read_map: impl FnOnce(isize, isize) -> TX_TYPE,
) -> TX_TYPE {
    if lossless || (txsize_sqr_up_map[ts as usize] as i32) > TX_32X32 as i32 {
        return DCT_DCT as TX_TYPE;
    }
    let (tt, cl) = if u32::from(pt) == PLANE_TYPE_Y {
        (read_map(r as isize, c as isize), false)
    } else if inter {
        (read_map((r << sy) as isize, (c << sx) as isize), true)
    } else {
        (
            intra_mode_to_tx_type_vals(mode, uv_mode, PLANE_TYPE_UV as PLANE_TYPE),
            true,
        )
    };
    validate_tx_type_flags(inter, ts, red, tt, cl)
}

// SAFETY: caller guarantees `xd` and `*xd.mi` point to initialized structs and
// `xd.tx_type_map` covers `(r, c)` when reading the transform-type map.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_tx_type(
    xd: *const MACROBLOCKD,
    pt: PLANE_TYPE,
    r: i32,
    c: i32,
    ts: TX_SIZE,
    red: i32,
) -> TX_TYPE {
    let (m, pl) = (*(*xd).mi, &raw const (*xd).plane[pt as usize]);
    let (ll, it) = (
        (*xd).lossless[(*m).segment_id() as usize] != 0,
        is_inter_block(m) != 0,
    );
    tx_type_core(
        ll,
        it,
        pt,
        r,
        c,
        ts,
        red,
        (*pl).subsampling_x,
        (*pl).subsampling_y,
        (*m).mode,
        (*m).uv_mode,
        |y, x| {
            *(*xd)
                .tx_type_map
                .offset(y * (*xd).tx_type_map_stride as isize + x) as TX_TYPE
        },
    )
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

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn check_num_overlappable_neighbors(
    m: *const MB_MODE_INFO,
) -> i32 {
    i32::from((*m).overlappable_neighbors != 0)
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
    b: *mut u8,
) -> *mut u8 {
    if is_cur_buf_hbd(xd) != 0 {
        (b as usize >> 1) as *mut u8
    } else {
        b
    }
}

#[inline]
fn default_tx_type_vals(
    inter: bool,
    pt: PLANE_TYPE,
    lossless: bool,
    ts: TX_SIZE,
    sct: i32,
    mode: PREDICTION_MODE,
    uv_mode: UV_PREDICTION_MODE,
) -> TX_TYPE {
    if inter
        || u32::from(pt) != PLANE_TYPE_Y
        || lossless
        || (ts as i32) >= TX_32X32 as i32
        || sct != 0
    {
        return DCT_DCT as TX_TYPE;
    }
    intra_mode_to_tx_type_vals(mode, uv_mode, pt)
}

// SAFETY: caller guarantees `xd` and `*xd.mi` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_default_tx_type(
    pt: PLANE_TYPE,
    xd: *const MACROBLOCKD,
    ts: TX_SIZE,
    sct: i32,
) -> TX_TYPE {
    let m = *(*xd).mi;
    let ll = (*xd).lossless[(*m).segment_id() as usize] != 0;
    default_tx_type_vals(
        is_inter_block(m) != 0,
        pt,
        ll,
        ts,
        sct,
        (*m).mode,
        (*m).uv_mode,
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
fn vartx_max_txsize_fields(lossless: bool, bsize: BLOCK_SIZE, plane: i32) -> i32 {
    if lossless {
        return TX_4X4 as i32;
    }
    let m = max_txsize_rect_lookup[bsize as usize];
    if plane == 0 {
        m as i32
    } else {
        av1_get_adjusted_tx_size(m) as i32
    }
}

// SAFETY: caller guarantees `xd` and `*xd.mi` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_vartx_max_txsize(
    xd: *const MACROBLOCKD,
    bs: BLOCK_SIZE,
    p: i32,
) -> i32 {
    vartx_max_txsize_fields(
        (*xd).lossless[(**(*xd).mi).segment_id() as usize] != 0,
        bs,
        p,
    )
}

#[inline]
pub(crate) fn mbmi_has_second_ref(mbmi: &MB_MODE_INFO) -> bool {
    i32::from(mbmi.ref_frame[1]) > INTRA_FRAME as i32
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn has_second_ref(m: *const MB_MODE_INFO) -> i32 {
    i32::from(i32::from((*m).ref_frame[1]) > INTRA_FRAME)
}

#[inline]
fn uni_comp_refs_arr(rf: [MV_REFERENCE_FRAME; 2]) -> bool {
    i32::from(rf[1]) > INTRA_FRAME
        && ((i32::from(rf[0]) >= BWDREF_FRAME) == (i32::from(rf[1]) >= BWDREF_FRAME))
}

#[inline]
pub(crate) fn mbmi_has_uni_comp_refs(mbmi: &MB_MODE_INFO) -> bool {
    uni_comp_refs_arr(mbmi.ref_frame)
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn has_uni_comp_refs(m: *const MB_MODE_INFO) -> i32 {
    i32::from(uni_comp_refs_arr((*m).ref_frame))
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
pub(crate) extern "C-unwind" fn is_comp_ref_allowed(bsize: BLOCK_SIZE) -> i32 {
    i32::from(block_size_wide[bsize as usize].min(block_size_high[bsize as usize]) >= 8)
}

// SAFETY: caller guarantees `xd` and `xd.cur_buf` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    i32::from(((*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH) != 0)
}

#[inline]
fn is_global_mv_fields(
    bsize: BLOCK_SIZE,
    mode: PREDICTION_MODE,
    wmtype: TransformationType,
) -> bool {
    matches!(mode as u32, GLOBALMV | GLOBAL_GLOBALMV)
        && (wmtype as i32) > TRANSLATION as i32
        && block_size_wide[bsize as usize].min(block_size_high[bsize as usize]) >= 8
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_global_mv_block(
    m: *const MB_MODE_INFO,
    ty: TransformationType,
) -> i32 {
    i32::from(is_global_mv_fields((*m).bsize, (*m).mode, ty))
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
fn interintra_allowed_fields(
    bsize: BLOCK_SIZE,
    mode: PREDICTION_MODE,
    rf: [MV_REFERENCE_FRAME; 2],
) -> bool {
    is_interintra_allowed_bsize(bsize) != 0
        && is_interintra_allowed_mode(mode) != 0
        && interintra_allowed_ref(&rf)
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_interintra_allowed(m: *const MB_MODE_INFO) -> i32 {
    i32::from(interintra_allowed_fields(
        (*m).bsize,
        (*m).mode,
        (*m).ref_frame,
    ))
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
fn interintra_pred_fields(
    bsize: BLOCK_SIZE,
    mode: PREDICTION_MODE,
    rf: [MV_REFERENCE_FRAME; 2],
) -> bool {
    i32::from(rf[0]) > INTRA_FRAME
        && i32::from(rf[1]) == INTRA_FRAME
        && interintra_allowed_fields(bsize, mode, rf)
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_interintra_pred(m: *const MB_MODE_INFO) -> i32 {
    i32::from(interintra_pred_fields(
        (*m).bsize,
        (*m).mode,
        (*m).ref_frame,
    ))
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
    is_inter_block(mbmi)
}

#[inline]
fn is_nontrans_gm_candidate(mode: PREDICTION_MODE, bsize: BLOCK_SIZE) -> bool {
    matches!(mode as u32, GLOBALMV | GLOBAL_GLOBALMV)
        && mi_size_wide[bsize as usize].min(mi_size_high[bsize as usize]) >= 2
}

#[inline]
fn nontrans_gm_core(
    mode: PREDICTION_MODE,
    bsize: BLOCK_SIZE,
    rf: [MV_REFERENCE_FRAME; 2],
    mut wmtype_at: impl FnMut(usize) -> TransformationType,
) -> i32 {
    if !is_nontrans_gm_candidate(mode, bsize) {
        return 0;
    }
    let n = 1 + usize::from(i32::from(rf[1]) > INTRA_FRAME);
    i32::from((0..n).all(|i| u32::from(wmtype_at(rf[i] as usize)) != TRANSLATION))
}

// SAFETY: caller guarantees `xd` and `mbmi` point to initialized structs, and
// `xd.global_motion` covers `REF_FRAMES` entries when `mbmi` is >=8x8 global motion.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_nontrans_global_motion(
    xd: *const MACROBLOCKD,
    m: *const MB_MODE_INFO,
) -> i32 {
    let gm = (*xd).global_motion;
    nontrans_gm_core((*m).mode, (*m).bsize, (*m).ref_frame, |r| {
        (*gm.add(r)).wmtype
    })
}

#[inline]
pub(crate) extern "C-unwind" fn is_rect_tx(tx_size: TX_SIZE) -> i32 {
    i32::from((tx_size as i32) >= TX_SIZES as i32)
}

#[inline]
fn motion_variation_eligible(
    bsize: BLOCK_SIZE,
    mode: PREDICTION_MODE,
    rf1: MV_REFERENCE_FRAME,
    num_proj_ref: u8,
    allow_wm: i32,
    force_int: i32,
) -> bool {
    is_motion_variation_allowed_bsize(bsize) != 0
        && is_inter_mode(mode) != 0
        && i32::from(rf1) != INTRA_FRAME as i32
        && i32::from(rf1) <= INTRA_FRAME as i32
        && num_proj_ref >= 1
        && allow_wm != 0
        && force_int == 0
}

#[inline]
fn allowed_motion_mode_fields(
    gm_type: TransformationType,
    force_int: i32,
    is_scaled: bool,
    overlappable: bool,
    bsize: BLOCK_SIZE,
    mode: PREDICTION_MODE,
    rf1: MV_REFERENCE_FRAME,
    num_proj_ref: u8,
    allow_wm: i32,
) -> MOTION_MODE {
    if !overlappable || (force_int == 0 && is_global_mv_fields(bsize, mode, gm_type)) {
        return SIMPLE_TRANSLATION as MOTION_MODE;
    }
    if is_motion_variation_allowed_bsize(bsize) != 0
        && is_inter_mode(mode) != 0
        && i32::from(rf1) != INTRA_FRAME
        && i32::from(rf1) <= INTRA_FRAME
    {
        c_assert!(
            i32::from(rf1) <= INTRA_FRAME,
            c"!has_second_ref(mbmi)",
            c"upstream/aom/av1/common/blockd.h",
            1488,
            c"motion_mode_allowed"
        );
        if num_proj_ref >= 1 && allow_wm != 0 && force_int == 0 && !is_scaled {
            return WARPED_CAUSAL as MOTION_MODE;
        }
        return OBMC_CAUSAL as MOTION_MODE;
    }
    SIMPLE_TRANSLATION as MOTION_MODE
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn motion_mode_core(
    overlappable: bool,
    fi: i32,
    bs: BLOCK_SIZE,
    md: PREDICTION_MODE,
    rf: [MV_REFERENCE_FRAME; 2],
    npr: u8,
    allow_wm: i32,
    gm_type: impl FnOnce(isize) -> TransformationType,
    is_ref0_scaled: impl FnOnce() -> bool,
) -> MOTION_MODE {
    if !overlappable {
        return SIMPLE_TRANSLATION as MOTION_MODE;
    }
    let gmt = if fi == 0 {
        gm_type(rf[0] as isize)
    } else {
        IDENTITY as TransformationType
    };
    let sc = motion_variation_eligible(bs, md, rf[1], npr, allow_wm, fi) && is_ref0_scaled();
    allowed_motion_mode_fields(gmt, fi, sc, true, bs, md, rf[1], npr, allow_wm)
}

// SAFETY: caller guarantees `xd` and `m` point to initialized structs, `gm`
// covers `m.ref_frame[0]` when `cur_frame_force_integer_mv == 0`, and
// `xd.block_ref_scale_factors[0]` is valid when warped motion is checked.
#[inline]
pub(crate) unsafe extern "C-unwind" fn motion_mode_allowed(
    gm: *const WarpedMotionParams,
    xd: *const MACROBLOCKD,
    m: *const MB_MODE_INFO,
    allow_wm: i32,
) -> MOTION_MODE {
    let (ov, fi, bs, md, rf, npr) = (
        (*m).overlappable_neighbors != 0,
        (*xd).cur_frame_force_integer_mv,
        (*m).bsize,
        (*m).mode,
        (*m).ref_frame,
        (*m).num_proj_ref,
    );
    motion_mode_core(
        ov,
        fi,
        bs,
        md,
        rf,
        npr,
        allow_wm,
        |r| (*gm.offset(r)).wmtype,
        || av1_is_scaled((*xd).block_ref_scale_factors[0]) != 0,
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
