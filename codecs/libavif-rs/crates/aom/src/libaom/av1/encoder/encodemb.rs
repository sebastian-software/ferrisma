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

// Ported from upstream/aom/av1/encoder/encodemb.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_dsp_rtcd::{aom_highbd_subtract_block, aom_subtract_block};
use crate::aom_mem::aom_mem::aom_memset16;
use crate::av1::common::av1_common_int::{av1_num_planes, max_block_high, max_block_wide};
use crate::av1::common::av1_rtcd::{av1_highbd_inv_txfm_add, av1_inv_txfm_add};
use crate::av1::common::blockd::{
    av1_get_ext_tx_set_type, av1_get_max_eob, av1_get_max_uv_txsize, av1_get_tx_size,
    av1_get_tx_type, av1_get_txb_size_index, get_bit_depth_info, get_plane_block_size,
    get_plane_type, get_vartx_max_txsize, is_cur_buf_hbd, is_inter_block, update_txk_array,
};
use crate::av1::common::cfl::cfl_store_tx;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, htx_tab, mi_size_high, mi_size_wide, sub_tx_size_map,
    tx_size_high, tx_size_high_unit, tx_size_wide, tx_size_wide_unit, txsize_to_bsize, vtx_tab,
};
use crate::av1::common::entropy::get_txsize_entropy_ctx;
use crate::av1::common::idct::{av1_get_tx_scale, av1_inverse_transform_block};
use crate::av1::common::quant_common::{av1_get_iqmatrix, av1_get_qmatrix};
use crate::av1::common::reconintra::av1_predict_intra_block_facade;
use crate::av1::common::scan::get_scan;
use crate::av1::common::txb_common::get_txb_ctx;
use crate::av1::encoder::av1_quantize::{
    av1_highbd_quantize_b_facade, av1_highbd_quantize_dc_facade, av1_highbd_quantize_fp_facade,
    av1_quantize_b_facade, av1_quantize_dc_facade, av1_quantize_fp_facade, av1_quantize_skip,
};
use crate::av1::encoder::encoder::is_stat_generation_stage;
use crate::av1::encoder::encodetxb::av1_get_txb_entropy_context;
use crate::av1::encoder::hybrid_fwd_txfm::av1_fwd_txfm;
use crate::av1::encoder::rd::av1_get_entropy_contexts;
use crate::av1::encoder::rdopt_utils::get_visible_dimensions;
use crate::av1::encoder::txb_rdopt::av1_optimize_txb;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::{abs, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct encode_block_pass1_args {
    pub cpi: *mut AV1_COMP,
    pub x: *mut MACROBLOCK,
}
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_set_txb_context(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    a: *mut ENTROPY_CONTEXT,
    l: *mut ENTROPY_CONTEXT,
) {
    let ctx: u8 = *((*x).plane[plane as usize].txb_entropy_ctx).offset(block as isize);
    memset(
        a as *mut core::ffi::c_void,
        ctx as i32,
        (tx_size_wide_unit[tx_size as usize] as usize)
            .wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
    );
    memset(
        l as *mut core::ffi::c_void,
        ctx as i32,
        (tx_size_high_unit[tx_size as usize] as usize)
            .wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
    );
}
#[inline]
pub(crate) extern "C-unwind" fn is_trellis_used(
    optimize_b: TRELLIS_OPT_TYPE,
    dry_run: RUN_TYPE,
) -> i32 {
    if optimize_b as i32 == NO_TRELLIS_OPT as i32 {
        return 0;
    }
    if optimize_b as i32 == FINAL_PASS_TRELLIS_OPT as i32 && dry_run as i32 != OUTPUT_ENABLED as i32
    {
        return 0;
    }
    return 1;
}
pub(crate) static dc_coeff_scale: [u16; 19] = [
    1024, 2048, 4096, 4096, 0, 1448, 1448, 2896, 2896, 2896, 2896, 0, 0, 2048, 2048, 4096, 4096, 0,
    0,
];
#[inline]
unsafe extern "C-unwind" fn av1_cost_skip_txb(
    coeff_costs: *const CoeffCosts,
    txb_ctx: *const TXB_CTX,
    plane: i32,
    tx_size: TX_SIZE,
) -> i32 {
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
    let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
    let coeff_costs_: *const LV_MAP_COEFF_COST = &*(*((*coeff_costs).coeff_costs)
        .as_ptr()
        .offset(txs_ctx as isize))
    .as_ptr()
    .offset(plane_type as isize)
        as *const LV_MAP_COEFF_COST;
    return (*coeff_costs_).txb_skip_cost[(*txb_ctx).txb_skip_ctx as usize][1];
}
#[inline]
unsafe extern "C-unwind" fn avg_wxh_block_c(
    diff: *mut i16,
    diff_stride: isize,
    w: i32,
    h: i32,
) -> i16 {
    if cfg!(debug_assertions) as i32 != 0 && !(w > 0 && h > 0) {
        crate::platform::ferrisma_assert_fail(
            b"w > 0 && h > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
            41 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"avg_wxh_block_c\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut sum: i32 = 0;
    let mut row: i32 = 0;
    while row < h {
        let mut col: i32 = 0;
        while col < w {
            sum = (sum as i32
                + *diff.offset((row as isize * diff_stride + col as isize) as isize) as i32)
                as i32;
            col += 1;
        }
        row += 1;
    }
    return (if sum < 0 {
        (sum - w as i32 * h as i32 / 2) / (w as i32 * h as i32)
    } else {
        (sum + w as i32 * h as i32 / 2) / (w as i32 * h as i32)
    }) as i16;
}
#[inline]
unsafe extern "C-unwind" fn avg_wxh_block_horiz_c(
    diff: *mut i16,
    diff_stride: isize,
    w: i32,
    h: i32,
    out: *mut i16,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(w > 0 && h > 0) {
        crate::platform::ferrisma_assert_fail(
            b"w > 0 && h > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
            54 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"avg_wxh_block_horiz_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut row: i32 = 0;
    while row < h {
        let mut sum: i32 = 0;
        let mut col: i32 = 0;
        while col < w {
            sum = (sum as i32
                + *diff.offset((row as isize * diff_stride + col as isize) as isize) as i32)
                as i32;
            col += 1;
        }
        *out.offset(row as isize) = (if sum < 0 {
            (sum - w as i32 / 2) / w as i32
        } else {
            (sum + w as i32 / 2) / w as i32
        }) as i16;
        row += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn avg_wxh_block_vert_c(
    diff: *mut i16,
    diff_stride: isize,
    w: i32,
    h: i32,
    out: *mut i16,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(w > 0 && h > 0) {
        crate::platform::ferrisma_assert_fail(
            b"w > 0 && h > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
            67 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"avg_wxh_block_vert_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut col: i32 = 0;
    while col < w {
        let mut sum: i32 = 0;
        let mut row: i32 = 0;
        while row < h {
            sum = (sum as i32
                + *diff.offset((row as isize * diff_stride + col as isize) as isize) as i32)
                as i32;
            row += 1;
        }
        *out.offset(col as isize) = (if sum < 0 {
            (sum - h as i32 / 2) / h as i32
        } else {
            (sum + h as i32 / 2) / h as i32
        }) as i16;
        col += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn fill_residue_outside_frame(
    diff: *mut i16,
    diff_stride: isize,
    tx_cols: i32,
    tx_rows: i32,
    visible_tx_cols: i32,
    visible_tx_rows: i32,
    tx_type: TX_TYPE,
) {
    let complete_block_outside: i32 = (visible_tx_cols == 0 || visible_tx_rows == 0) as i32;
    if tx_type as i32 <= IDTX as i32 {
        let mut avg: i16 = 0 as i16;
        if tx_type as i32 != IDTX as i32 && complete_block_outside == 0 {
            avg = avg_wxh_block_c(diff, diff_stride, visible_tx_cols, visible_tx_rows);
        }
        let right_pixels: i32 = tx_cols - visible_tx_cols;
        let mut i: i32 = 0;
        while i < tx_rows {
            aom_memset16(
                diff.offset((i as isize * diff_stride) as isize)
                    .offset(visible_tx_cols as isize) as *mut core::ffi::c_void,
                avg as i32,
                right_pixels as usize,
            );
            i += 1;
        }
        let mut i_0: i32 = visible_tx_rows;
        while i_0 < tx_rows {
            aom_memset16(
                diff.offset((i_0 as isize * diff_stride) as isize) as *mut core::ffi::c_void,
                avg as i32,
                visible_tx_cols as usize,
            );
            i_0 += 1;
        }
    } else if htx_tab[tx_type as usize] as i32 == IDTX_1D as i32 {
        if visible_tx_rows < tx_rows {
            let mut out: [i16; 64] = [
                0 as i16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ];
            if complete_block_outside == 0 {
                avg_wxh_block_vert_c(
                    diff,
                    diff_stride,
                    visible_tx_cols,
                    visible_tx_rows,
                    out.as_mut_ptr(),
                );
            }
            let mut j: i32 = 0;
            while j < visible_tx_cols {
                let mut i_1: i32 = visible_tx_rows;
                while i_1 < tx_rows {
                    *diff
                        .offset((i_1 as isize * diff_stride) as isize)
                        .offset(j as isize) = out[j as usize];
                    i_1 += 1;
                }
                j += 1;
            }
        }
        let right_pixels_0: i32 = tx_cols - visible_tx_cols;
        if right_pixels_0 != 0 {
            let mut i_2: i32 = 0;
            while i_2 < tx_rows {
                memset(
                    diff.offset((i_2 as isize * diff_stride) as isize)
                        .offset(visible_tx_cols as isize)
                        as *mut core::ffi::c_void,
                    0,
                    (right_pixels_0 as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
                );
                i_2 += 1;
            }
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !(vtx_tab[tx_type as usize] as i32 == IDTX_1D as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"vtx_tab[tx_type] == IDTX_1D\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
                122 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"fill_residue_outside_frame\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let right_pixels_1: i32 = tx_cols - visible_tx_cols;
        if right_pixels_1 != 0 {
            let mut out_0: [i16; 64] = [
                0 as i16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ];
            if complete_block_outside == 0 {
                avg_wxh_block_horiz_c(
                    diff,
                    diff_stride,
                    visible_tx_cols,
                    visible_tx_rows,
                    out_0.as_mut_ptr(),
                );
            }
            let mut i_3: i32 = 0;
            while i_3 < visible_tx_rows {
                aom_memset16(
                    diff.offset((i_3 as isize * diff_stride) as isize)
                        .offset(visible_tx_cols as isize)
                        as *mut core::ffi::c_void,
                    out_0[i_3 as usize] as i32,
                    right_pixels_1 as usize,
                );
                i_3 += 1;
            }
        }
        let mut i_4: i32 = visible_tx_rows;
        while i_4 < tx_rows {
            memset(
                diff.offset((i_4 as isize * diff_stride) as isize) as *mut core::ffi::c_void,
                0,
                (tx_cols as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
            );
            i_4 += 1;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_subtract_block")]
pub unsafe extern "C-unwind" fn av1_subtract_block(
    x: *const MACROBLOCK,
    rows: i32,
    cols: i32,
    diff: *mut i16,
    diff_stride: isize,
    src8: *const u8,
    src_stride: isize,
    pred8: *const u8,
    pred_stride: isize,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    blk_col: i32,
    blk_row: i32,
    tx_type: TX_TYPE,
    do_border_pad: bool,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(rows >= 4 && cols >= 4) {
        crate::platform::ferrisma_assert_fail(
            b"rows >= 4 && cols >= 4\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
            149 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_subtract_block\0"))
                .as_ptr(),
        );
    } else {
    };
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let bd_info: BitDepthInfo = get_bit_depth_info(xd);
    if bd_info.use_highbitdepth_buf != 0 {
        aom_highbd_subtract_block.expect("non-null function pointer")(
            rows,
            cols,
            diff,
            diff_stride,
            src8,
            src_stride,
            pred8,
            pred_stride,
        );
    } else {
        aom_subtract_block.expect("non-null function pointer")(
            rows,
            cols,
            diff,
            diff_stride,
            src8,
            src_stride,
            pred8,
            pred_stride,
        );
    }
    if !do_border_pad {
        return;
    }
    let mut visible_cols: i32 = 0;
    let mut visible_rows: i32 = 0;
    let is_border_block: i32 = get_visible_dimensions(
        x,
        plane,
        plane_bsize,
        blk_col,
        blk_row,
        cols,
        rows,
        1 != 0,
        &raw mut visible_cols,
        &raw mut visible_rows,
    ) as i32;
    if is_border_block != 0 {
        fill_residue_outside_frame(
            diff,
            diff_stride,
            cols,
            rows,
            visible_cols,
            visible_rows,
            tx_type,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_subtract_txb")]
pub unsafe extern "C-unwind" fn av1_subtract_txb(
    x: *mut MACROBLOCK,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    blk_col: i32,
    blk_row: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    do_border_pad: bool,
) {
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let pd: *const macroblockd_plane =
        &raw mut *((*x).e_mbd.plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let diff_stride: i32 = block_size_wide[plane_bsize as usize] as i32;
    let src_stride: i32 = (*p).src.stride;
    let dst_stride: i32 = (*pd).dst.stride;
    let tx1d_width: i32 = tx_size_wide[tx_size as usize];
    let tx1d_height: i32 = tx_size_high[tx_size as usize];
    let dst: *mut u8 = &raw mut *((*pd).dst.buf)
        .offset((blk_row * dst_stride + blk_col << MI_SIZE_LOG2) as isize)
        as *mut u8;
    let src: *mut u8 = &raw mut *((*p).src.buf)
        .offset((blk_row * src_stride + blk_col << MI_SIZE_LOG2) as isize)
        as *mut u8;
    let src_diff: *mut i16 = &raw mut *((*p).src_diff)
        .offset((blk_row * diff_stride + blk_col << MI_SIZE_LOG2) as isize)
        as *mut i16;
    av1_subtract_block(
        x,
        tx1d_height,
        tx1d_width,
        src_diff,
        diff_stride as isize,
        src,
        src_stride as isize,
        dst,
        dst_stride as isize,
        plane,
        plane_bsize,
        blk_col,
        blk_row,
        tx_type,
        do_border_pad,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_subtract_plane")]
pub unsafe extern "C-unwind" fn av1_subtract_plane(
    x: *mut MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    do_border_pad: bool,
) {
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let pd: *const macroblockd_plane =
        &raw mut *((*x).e_mbd.plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
            199 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_subtract_plane\0"))
                .as_ptr(),
        );
    } else {
    };
    let bw: i32 = block_size_wide[plane_bsize as usize] as i32;
    let bh: i32 = block_size_high[plane_bsize as usize] as i32;
    av1_subtract_block(
        x,
        bh,
        bw,
        (*p).src_diff,
        bw as isize,
        (*p).src.buf,
        (*p).src.stride as isize,
        (*pd).dst.buf,
        (*pd).dst.stride as isize,
        plane,
        plane_bsize,
        0,
        0,
        DCT_DCT as i32 as TX_TYPE,
        do_border_pad,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_optimize_b")]
pub unsafe extern "C-unwind" fn av1_optimize_b(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txb_ctx: *const TXB_CTX,
    rate_cost: *mut i32,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let eob: i32 = *((*p).eobs).offset(block as isize) as i32;
    let segment_id: i32 = (**((*xd).mi).offset(0)).segment_id() as i32;
    if eob == 0
        || (*cpi).optimize_seg_arr[segment_id as usize] == 0
        || (*xd).lossless[segment_id as usize] != 0
    {
        *rate_cost = av1_cost_skip_txb(&raw mut (*x).coeff_costs, txb_ctx, plane, tx_size);
        return eob;
    }
    return av1_optimize_txb(
        cpi,
        x,
        plane,
        block,
        tx_size,
        tx_type,
        txb_ctx,
        rate_cost,
        (*cpi).oxcf.algo_cfg.sharpness,
    );
}
static DROPOUT_COEFF_MAX: tran_low_t = 2 as tran_low_t;
static DROPOUT_CONTINUITY_MAX: i32 = 2;
static DROPOUT_Q_MAX: i32 = 128;
static DROPOUT_Q_MIN: i32 = 16;
static DROPOUT_BEFORE_BASE_MAX: i32 = 32;
static DROPOUT_BEFORE_BASE_MIN: i32 = 16;
static DROPOUT_AFTER_BASE_MAX: i32 = 32;
static DROPOUT_AFTER_BASE_MIN: i32 = 16;
static DROPOUT_MULTIPLIER_MAX: i32 = 8;
static DROPOUT_MULTIPLIER_MIN: i32 = 2;
static DROPOUT_MULTIPLIER_Q_BASE: i32 = 32;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_dropout_qcoeff")]
pub unsafe extern "C-unwind" fn av1_dropout_qcoeff(
    mb: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    qindex: i32,
) {
    let tx_width: i32 = tx_size_wide[tx_size as usize];
    let tx_height: i32 = tx_size_high[tx_size as usize];
    if qindex > DROPOUT_Q_MAX || qindex < DROPOUT_Q_MIN {
        return;
    }
    let base_size: i32 = if tx_width > tx_height {
        tx_width
    } else {
        tx_height
    };
    let multiplier: i32 = if qindex / DROPOUT_MULTIPLIER_Q_BASE < DROPOUT_MULTIPLIER_MIN {
        DROPOUT_MULTIPLIER_MIN
    } else if qindex / DROPOUT_MULTIPLIER_Q_BASE > DROPOUT_MULTIPLIER_MAX {
        DROPOUT_MULTIPLIER_MAX
    } else {
        qindex / DROPOUT_MULTIPLIER_Q_BASE
    };
    let dropout_num_before: i32 = multiplier
        * (if base_size < DROPOUT_BEFORE_BASE_MIN {
            DROPOUT_BEFORE_BASE_MIN
        } else {
            if base_size > DROPOUT_BEFORE_BASE_MAX {
                DROPOUT_BEFORE_BASE_MAX
            } else {
                base_size
            }
        });
    let dropout_num_after: i32 = multiplier
        * (if base_size < DROPOUT_AFTER_BASE_MIN {
            DROPOUT_AFTER_BASE_MIN
        } else {
            if base_size > DROPOUT_AFTER_BASE_MAX {
                DROPOUT_AFTER_BASE_MAX
            } else {
                base_size
            }
        });
    av1_dropout_qcoeff_num(
        mb,
        plane,
        block,
        tx_size,
        tx_type,
        dropout_num_before,
        dropout_num_after,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_dropout_qcoeff_num"
)]
pub unsafe extern "C-unwind" fn av1_dropout_qcoeff_num(
    mb: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    dropout_num_before: i32,
    dropout_num_after: i32,
) {
    let p: *const macroblock_plane =
        &raw mut *((*mb).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let qcoeff: *mut tran_low_t = ((*p).qcoeff).offset((block << 4) as isize);
    let dqcoeff: *mut tran_low_t = ((*p).dqcoeff).offset((block << 4) as isize);
    let max_eob: i32 = av1_get_max_eob(tx_size) as i32;
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;
    if *((*p).eobs).offset(block as isize) as i32 == 0
        || *((*p).eobs).offset(block as isize) as i32 <= dropout_num_before
        || max_eob <= dropout_num_before + dropout_num_after
    {
        return;
    }
    let mut count_zeros_before: i32 = 0;
    let mut count_zeros_after: i32 = 0;
    let mut count_nonzeros: i32 = 0;
    let mut idx: i32 = -1;
    let mut eob: i32 = 0;
    let mut i: i32 = 0;
    while i < *((*p).eobs).offset(block as isize) as i32 {
        let scan_idx: i32 = *((*scan_order).scan).offset(i as isize) as i32;
        if abs(*qcoeff.offset(scan_idx as isize)) as tran_low_t > DROPOUT_COEFF_MAX {
            count_zeros_before = 0;
            count_zeros_after = 0;
            idx = -1;
            eob = i + 1;
        } else if *qcoeff.offset(scan_idx as isize) == 0 as tran_low_t {
            if idx == -1 {
                count_zeros_before += 1;
            } else {
                count_zeros_after += 1;
            }
        } else if count_zeros_before >= dropout_num_before {
            idx = if idx == -1 { i } else { idx };
            count_nonzeros += 1;
        } else {
            count_zeros_before = 0;
            eob = i + 1;
        }
        if count_nonzeros > DROPOUT_CONTINUITY_MAX {
            count_zeros_before = 0;
            count_zeros_after = 0;
            count_nonzeros = 0;
            idx = -1;
            eob = i + 1;
        }
        if idx != -1 && i == *((*p).eobs).offset(block as isize) as i32 - 1 {
            count_zeros_after += max_eob - *((*p).eobs).offset(block as isize) as i32;
        }
        if count_zeros_after >= dropout_num_after {
            let mut j: i32 = idx;
            while j <= i {
                *qcoeff.offset(*((*scan_order).scan).offset(j as isize) as isize) = 0 as tran_low_t;
                *dqcoeff.offset(*((*scan_order).scan).offset(j as isize) as isize) =
                    0 as tran_low_t;
                j += 1;
            }
            count_zeros_before += i - idx + 1;
            count_zeros_after = 0;
            count_nonzeros = 0;
        } else if i == *((*p).eobs).offset(block as isize) as i32 - 1 {
            eob = i + 1;
        }
        i += 1;
    }
    if eob != *((*p).eobs).offset(block as isize) as i32 {
        *((*p).eobs).offset(block as isize) = eob as u16;
        *((*p).txb_entropy_ctx).offset(block as isize) =
            av1_get_txb_entropy_context(qcoeff, scan_order, eob);
    }
}
static quant_func_list: [[AV1_QUANT_FACADE; 2]; 4] = [
    [
        Some(av1_quantize_fp_facade),
        Some(av1_highbd_quantize_fp_facade),
    ],
    [
        Some(av1_quantize_b_facade),
        Some(av1_highbd_quantize_b_facade),
    ],
    [
        Some(av1_quantize_dc_facade),
        Some(av1_highbd_quantize_dc_facade),
    ],
    [None, None],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_xform_dc_only")]
pub unsafe extern "C-unwind" fn av1_xform_dc_only(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    txfm_param: *mut TxfmParam,
    per_px_mean: i64,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(per_px_mean != 9223372036854775807 as i64) {
        crate::platform::ferrisma_assert_fail(
            b"per_px_mean != INT64_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
            395 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_xform_dc_only\0"))
                .as_ptr(),
        );
    } else {
    };
    let p: *const macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let block_offset: i32 = block << 4;
    let coeff: *mut tran_low_t = ((*p).coeff).offset(block_offset as isize);
    let n_coeffs: i32 = av1_get_max_eob((*txfm_param).tx_size) as i32;
    memset(
        coeff as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<tran_low_t>() as usize).wrapping_mul(n_coeffs as usize),
    );
    *coeff.offset(0) =
        (per_px_mean * dc_coeff_scale[(*txfm_param).tx_size as usize] as i64 >> 12) as tran_low_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_xform_quant")]
pub unsafe extern "C-unwind" fn av1_xform_quant(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    txfm_param: *mut TxfmParam,
    qparam: *const QUANT_PARAM,
) {
    av1_xform(x, plane, block, blk_row, blk_col, plane_bsize, txfm_param);
    av1_quant(x, plane, block, txfm_param, qparam);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_xform")]
pub unsafe extern "C-unwind" fn av1_xform(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    txfm_param: *mut TxfmParam,
) {
    let p: *const macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let block_offset: i32 = block << 4;
    let coeff: *mut tran_low_t = ((*p).coeff).offset(block_offset as isize);
    let diff_stride: i32 = block_size_wide[plane_bsize as usize] as i32;
    let src_offset: i32 = blk_row * diff_stride + blk_col;
    let src_diff: *const i16 =
        &raw mut *((*p).src_diff).offset((src_offset << MI_SIZE_LOG2) as isize) as *mut i16;
    av1_fwd_txfm(src_diff, coeff, diff_stride, txfm_param);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_quant")]
pub unsafe extern "C-unwind" fn av1_quant(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    txfm_param: *mut TxfmParam,
    qparam: *const QUANT_PARAM,
) {
    let p: *const macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let scan_order: *const SCAN_ORDER =
        get_scan((*txfm_param).tx_size, (*txfm_param).tx_type) as *const SCAN_ORDER;
    let block_offset: i32 = block << 4;
    let coeff: *mut tran_low_t = ((*p).coeff).offset(block_offset as isize);
    let qcoeff: *mut tran_low_t = ((*p).qcoeff).offset(block_offset as isize);
    let dqcoeff: *mut tran_low_t = ((*p).dqcoeff).offset(block_offset as isize);
    let eob: *mut u16 = &raw mut *((*p).eobs).offset(block as isize) as *mut u16;
    if (*qparam).xform_quant_idx != AV1_XFORM_QUANT_SKIP_QUANT as i32 {
        let n_coeffs: i32 = av1_get_max_eob((*txfm_param).tx_size) as i32;
        if ((*x).seg_skip_block == 0) as i32 as core::ffi::c_long != 0 {
            (quant_func_list[(*qparam).xform_quant_idx as usize][(*txfm_param).is_hbd as usize])
                .expect("non-null function pointer")(
                coeff,
                n_coeffs as isize,
                p as *const MACROBLOCK_PLANE,
                qcoeff,
                dqcoeff,
                eob,
                scan_order,
                qparam,
            );
        } else {
            av1_quantize_skip(n_coeffs as isize, qcoeff, dqcoeff, eob);
        }
    }
    if (*qparam).use_optimize_b != 0 {
        *((*p).txb_entropy_ctx).offset(block as isize) = 0 as u8;
    } else {
        *((*p).txb_entropy_ctx).offset(block as isize) =
            av1_get_txb_entropy_context(qcoeff, scan_order, *eob as i32);
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_xform")]
pub unsafe extern "C-unwind" fn av1_setup_xform(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txfm_param: *mut TxfmParam,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    (*txfm_param).tx_type = tx_type;
    (*txfm_param).tx_size = tx_size;
    (*txfm_param).lossless = (*xd).lossless[(*mbmi).segment_id() as usize];
    (*txfm_param).tx_set_type = av1_get_ext_tx_set_type(
        tx_size,
        is_inter_block(mbmi),
        (*cm).features.reduced_tx_set_used as i32,
    );
    (*txfm_param).bd = (*xd).bd;
    (*txfm_param).is_hbd = is_cur_buf_hbd(xd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_quant")]
pub unsafe extern "C-unwind" fn av1_setup_quant(
    tx_size: TX_SIZE,
    use_optimize_b: i32,
    xform_quant_idx: i32,
    use_quant_b_adapt: i32,
    qparam: *mut QUANT_PARAM,
) {
    (*qparam).log_scale = av1_get_tx_scale(tx_size);
    (*qparam).tx_size = tx_size;
    (*qparam).use_quant_b_adapt = use_quant_b_adapt;
    (*qparam).use_optimize_b = use_optimize_b;
    (*qparam).xform_quant_idx = xform_quant_idx;
    (*qparam).qmatrix = 0 as *const qm_val_t;
    (*qparam).iqmatrix = 0 as *const qm_val_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_qmatrix")]
pub unsafe extern "C-unwind" fn av1_setup_qmatrix(
    quant_params: *const CommonQuantParams,
    xd: *const MACROBLOCKD,
    plane: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    qparam: *mut QUANT_PARAM,
) {
    (*qparam).qmatrix = av1_get_qmatrix(
        quant_params as *const CommonQuantParams,
        xd as *const macroblockd,
        plane,
        tx_size,
        tx_type,
    );
    (*qparam).iqmatrix = av1_get_iqmatrix(
        quant_params as *const CommonQuantParams,
        xd as *const macroblockd,
        plane,
        tx_size,
        tx_type,
    );
}
unsafe extern "C-unwind" fn encode_block(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
    dry_run: RUN_TYPE,
) {
    let args: *mut encode_b_args = arg as *mut encode_b_args;
    let cpi: *const AV1_COMP = (*args).cpi as *const AV1_COMP;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let x: *mut MACROBLOCK = (*args).x;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let dqcoeff: *mut tran_low_t = ((*p).dqcoeff).offset((block << 4) as isize);
    let mut dst: *mut u8 = 0 as *mut u8;
    let mut a: *mut ENTROPY_CONTEXT = 0 as *mut ENTROPY_CONTEXT;
    let mut l: *mut ENTROPY_CONTEXT = 0 as *mut ENTROPY_CONTEXT;
    let mut dummy_rate_cost: i32 = 0;
    dst = &raw mut *((*pd).dst.buf)
        .offset((blk_row * (*pd).dst.stride + blk_col << MI_SIZE_LOG2) as isize)
        as *mut u8;
    a = &raw mut *((*args).ta).offset(blk_col as isize) as *mut ENTROPY_CONTEXT;
    l = &raw mut *((*args).tl).offset(blk_row as isize) as *mut ENTROPY_CONTEXT;
    let mut tx_type: TX_TYPE = DCT_DCT as i32 as TX_TYPE;
    if (*mbmi).skip_mode() == 0 {
        tx_type = av1_get_tx_type(
            xd,
            (*pd).plane_type,
            blk_row,
            blk_col,
            tx_size,
            (*cm).features.reduced_tx_set_used as i32,
        );
        av1_subtract_txb(
            x,
            plane,
            plane_bsize,
            blk_col,
            blk_row,
            tx_size,
            tx_type,
            (*cpi).do_border_pad,
        );
        let mut txfm_param: TxfmParam = txfm_param {
            tx_type: 0,
            tx_size: 0,
            lossless: 0,
            bd: 0,
            is_hbd: 0,
            tx_set_type: 0,
            eob: 0,
        };
        let mut quant_param: QUANT_PARAM = QUANT_PARAM {
            log_scale: 0,
            tx_size: 0,
            qmatrix: 0 as *const qm_val_t,
            iqmatrix: 0 as *const qm_val_t,
            use_quant_b_adapt: 0,
            use_optimize_b: 0,
            xform_quant_idx: 0,
        };
        let use_trellis: i32 = is_trellis_used((*args).enable_optimize_b, dry_run) as i32;
        let mut quant_idx: i32 = 0;
        if use_trellis != 0 {
            quant_idx = AV1_XFORM_QUANT_FP as i32;
        } else {
            quant_idx = if USE_B_QUANT_NO_TRELLIS != 0 {
                AV1_XFORM_QUANT_B as i32
            } else {
                AV1_XFORM_QUANT_FP as i32
            };
        }
        av1_setup_xform(cm, x, tx_size, tx_type, &raw mut txfm_param);
        av1_setup_quant(
            tx_size,
            use_trellis,
            quant_idx,
            (*cpi).oxcf.q_cfg.quant_b_adapt,
            &raw mut quant_param,
        );
        av1_setup_qmatrix(
            &(*cm).quant_params,
            xd,
            plane,
            tx_size,
            tx_type,
            &raw mut quant_param,
        );
        av1_xform_quant(
            x,
            plane,
            block,
            blk_row,
            blk_col,
            plane_bsize,
            &raw mut txfm_param,
            &raw mut quant_param,
        );
        if use_trellis != 0 {
            let mut txb_ctx: TXB_CTX = txb_ctx {
                txb_skip_ctx: 0,
                dc_sign_ctx: 0,
            };
            get_txb_ctx(plane_bsize, tx_size, plane, a, l, &raw mut txb_ctx);
            av1_optimize_b(
                (*args).cpi,
                x,
                plane,
                block,
                tx_size,
                tx_type,
                &raw mut txb_ctx,
                &raw mut dummy_rate_cost,
            );
        }
    } else {
        *((*p).eobs).offset(block as isize) = 0 as u16;
        *((*p).txb_entropy_ctx).offset(block as isize) = 0 as u8;
    }
    av1_set_txb_context(x, plane, block, tx_size, a, l);
    if *((*p).eobs).offset(block as isize) != 0 {
        (*mbmi).skip_txfm = 0 as u8;
        av1_inverse_transform_block(
            xd,
            dqcoeff,
            plane,
            tx_type,
            tx_size,
            dst,
            (*pd).dst.stride,
            *((*p).eobs).offset(block as isize) as i32,
            (*cm).features.reduced_tx_set_used as i32,
        );
    } else {
        (*mbmi).skip_txfm = ((*mbmi).skip_txfm as i32 & 1) as u8;
    }
    if *((*p).eobs).offset(block as isize) as i32 == 0 && plane == 0 {
        update_txk_array(xd, blk_row, blk_col, tx_size, DCT_DCT as i32 as TX_TYPE);
    }
}
unsafe extern "C-unwind" fn encode_block_inter(
    plane: i32,
    mut block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
    dry_run: RUN_TYPE,
) {
    let args: *mut encode_b_args = arg as *mut encode_b_args;
    let x: *mut MACROBLOCK = (*args).x;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *const macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let max_blocks_high: i32 = max_block_high(xd, plane_bsize, plane) as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, plane_bsize, plane) as i32;
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    let plane_tx_size: TX_SIZE = (if plane != 0 {
        av1_get_max_uv_txsize((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y) as i32
    } else {
        (*mbmi).inter_tx_size[av1_get_txb_size_index(plane_bsize, blk_row, blk_col) as usize] as i32
    }) as TX_SIZE;
    if plane == 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !(tx_size_wide[tx_size as usize] >= tx_size_wide[plane_tx_size as usize]
                && tx_size_high[tx_size as usize] >= tx_size_high[plane_tx_size as usize])
        {
            crate::platform::ferrisma_assert_fail(
                b"tx_size_wide[tx_size] >= tx_size_wide[plane_tx_size] && tx_size_high[tx_size] >= tx_size_high[plane_tx_size]\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8
                    as *const core::ffi::c_char,
                626 as u32,
                (::core::mem::transmute::<
                    [u8; 19],
                    [core::ffi::c_char; 19],
                >(*b"encode_block_inter\0"))
                    .as_ptr(),
            );
        } else {
        };
    }
    if tx_size as i32 == plane_tx_size as i32 || plane != 0 {
        encode_block(
            plane,
            block,
            blk_row,
            blk_col,
            plane_bsize,
            tx_size,
            arg,
            dry_run,
        );
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !((tx_size as i32) < TX_SIZES_ALL as i32) {
            crate::platform::ferrisma_assert_fail(
                b"tx_size < TX_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
                633 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"encode_block_inter\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let sub_txs: TX_SIZE = sub_tx_size_map[tx_size as usize];
        if cfg!(debug_assertions) as i32 != 0
            && !(!(tx_size as i32 <= TX_4X4 as i32) || sub_txs as i32 == tx_size as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(tx_size <= TX_4X4, sub_txs == tx_size)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
                635 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"encode_block_inter\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(!(tx_size as i32 > TX_4X4 as i32) || (sub_txs as i32) < tx_size as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(tx_size > TX_4X4, sub_txs < tx_size)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
                636 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"encode_block_inter\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let bsw: i32 = tx_size_wide_unit[sub_txs as usize];
        let bsh: i32 = tx_size_high_unit[sub_txs as usize];
        let step: i32 = bsh * bsw;
        let row_end: i32 = if tx_size_high_unit[tx_size as usize] < max_blocks_high - blk_row {
            tx_size_high_unit[tx_size as usize]
        } else {
            max_blocks_high - blk_row
        };
        let col_end: i32 = if tx_size_wide_unit[tx_size as usize] < max_blocks_wide - blk_col {
            tx_size_wide_unit[tx_size as usize]
        } else {
            max_blocks_wide - blk_col
        };
        if cfg!(debug_assertions) as i32 != 0 && !(bsw > 0 && bsh > 0) {
            crate::platform::ferrisma_assert_fail(
                b"bsw > 0 && bsh > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
                645 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"encode_block_inter\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut row: i32 = 0;
        while row < row_end {
            let offsetr: i32 = blk_row + row;
            let mut col: i32 = 0;
            while col < col_end {
                let offsetc: i32 = blk_col + col;
                encode_block_inter(
                    plane,
                    block,
                    offsetr,
                    offsetc,
                    plane_bsize,
                    sub_txs,
                    arg,
                    dry_run,
                );
                block += step;
                col += bsw;
            }
            row += bsh;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_foreach_transformed_block_in_plane"
)]
pub unsafe extern "C-unwind" fn av1_foreach_transformed_block_in_plane(
    xd: *const MACROBLOCKD,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    visit: foreach_transformed_block_visitor,
    arg: *mut core::ffi::c_void,
) {
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    let tx_size: TX_SIZE = av1_get_tx_size(plane, xd) as TX_SIZE;
    let tx_bsize: BLOCK_SIZE = txsize_to_bsize[tx_size as usize];
    if plane_bsize as i32 == tx_bsize as i32 {
        visit.expect("non-null function pointer")(plane, 0, 0, 0, plane_bsize, tx_size, arg);
        return;
    }
    let txw_unit: u8 = tx_size_wide_unit[tx_size as usize] as u8;
    let txh_unit: u8 = tx_size_high_unit[tx_size as usize] as u8;
    let step: i32 = txw_unit as i32 * txh_unit as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, plane_bsize, plane) as i32;
    let max_blocks_high: i32 = max_block_high(xd, plane_bsize, plane) as i32;
    let max_unit_bsize: BLOCK_SIZE =
        get_plane_block_size(BLOCK_64X64, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
    let mu_blocks_wide: i32 = if (mi_size_wide[max_unit_bsize as usize] as i32) < max_blocks_wide {
        mi_size_wide[max_unit_bsize as usize] as i32
    } else {
        max_blocks_wide
    };
    let mu_blocks_high: i32 = if (mi_size_high[max_unit_bsize as usize] as i32) < max_blocks_high {
        mi_size_high[max_unit_bsize as usize] as i32
    } else {
        max_blocks_high
    };
    let mut i: i32 = 0;
    let mut r: i32 = 0;
    while r < max_blocks_high {
        let unit_height: i32 = if mu_blocks_high + r < max_blocks_high {
            mu_blocks_high + r
        } else {
            max_blocks_high
        };
        let mut c: i32 = 0;
        while c < max_blocks_wide {
            let unit_width: i32 = if mu_blocks_wide + c < max_blocks_wide {
                mu_blocks_wide + c
            } else {
                max_blocks_wide
            };
            let mut blk_row: i32 = r;
            while blk_row < unit_height {
                let mut blk_col: i32 = c;
                while blk_col < unit_width {
                    visit.expect("non-null function pointer")(
                        plane,
                        i,
                        blk_row,
                        blk_col,
                        plane_bsize,
                        tx_size,
                        arg,
                    );
                    i += step;
                    blk_col += txw_unit as i32;
                }
                blk_row += txh_unit as i32;
            }
            c += mu_blocks_wide;
        }
        r += mu_blocks_high;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(i >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"i >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
            708 as u32,
            (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                *b"av1_foreach_transformed_block_in_plane\0",
            ))
            .as_ptr(),
        );
    } else {
    };
}
unsafe extern "C-unwind" fn encode_block_pass1(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args: *mut encode_block_pass1_args = arg as *mut encode_block_pass1_args;
    let cpi: *mut AV1_COMP = (*args).cpi;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let x: *mut MACROBLOCK = (*args).x;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let dqcoeff: *mut tran_low_t = ((*p).dqcoeff).offset((block << 4) as isize);
    let mut dst: *mut u8 = 0 as *mut u8;
    dst = &raw mut *((*pd).dst.buf)
        .offset((blk_row * (*pd).dst.stride + blk_col << MI_SIZE_LOG2) as isize)
        as *mut u8;
    let mut txfm_param: TxfmParam = txfm_param {
        tx_type: 0,
        tx_size: 0,
        lossless: 0,
        bd: 0,
        is_hbd: 0,
        tx_set_type: 0,
        eob: 0,
    };
    let mut quant_param: QUANT_PARAM = QUANT_PARAM {
        log_scale: 0,
        tx_size: 0,
        qmatrix: 0 as *const qm_val_t,
        iqmatrix: 0 as *const qm_val_t,
        use_quant_b_adapt: 0,
        use_optimize_b: 0,
        xform_quant_idx: 0,
    };
    av1_setup_xform(
        cm,
        x,
        tx_size,
        DCT_DCT as i32 as TX_TYPE,
        &raw mut txfm_param,
    );
    av1_setup_quant(
        tx_size,
        0,
        AV1_XFORM_QUANT_B as i32,
        (*cpi).oxcf.q_cfg.quant_b_adapt,
        &raw mut quant_param,
    );
    av1_setup_qmatrix(
        &raw mut (*cm).quant_params,
        xd,
        plane,
        tx_size,
        DCT_DCT as i32 as TX_TYPE,
        &raw mut quant_param,
    );
    av1_xform_quant(
        x,
        plane,
        block,
        blk_row,
        blk_col,
        plane_bsize,
        &raw mut txfm_param,
        &raw mut quant_param,
    );
    if *((*p).eobs).offset(block as isize) as i32 > 0 {
        txfm_param.eob = *((*p).eobs).offset(block as isize) as i32;
        if txfm_param.is_hbd != 0 {
            av1_highbd_inv_txfm_add.expect("non-null function pointer")(
                dqcoeff,
                dst,
                (*pd).dst.stride,
                &raw mut txfm_param,
            );
            return;
        }
        av1_inv_txfm_add.expect("non-null function pointer")(
            dqcoeff,
            dst,
            (*pd).dst.stride,
            &raw mut txfm_param,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_encode_sby_pass1")]
pub unsafe extern "C-unwind" fn av1_encode_sby_pass1(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
) {
    let mut args: encode_block_pass1_args = {
        let init = encode_block_pass1_args { cpi: cpi, x: x };
        init
    };
    av1_subtract_plane(x, bsize, PLANE_TYPE_Y as i32, (*cpi).do_border_pad);
    av1_foreach_transformed_block_in_plane(
        &raw mut (*x).e_mbd,
        bsize,
        0,
        Some(encode_block_pass1),
        &raw mut args as *mut encode_block_pass1_args as *mut core::ffi::c_void,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_encode_sb")]
pub unsafe extern "C-unwind" fn av1_encode_sb(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    dry_run: RUN_TYPE,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
            762 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_encode_sb\0"))
                .as_ptr(),
        );
    } else {
    };
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    (*mbmi).skip_txfm = 1 as u8;
    if (*x).txfm_search_info.skip_txfm != 0 {
        return;
    }
    let mut ctx: optimize_ctx = optimize_ctx {
        ta: [[0; 32]; 3],
        tl: [[0; 32]; 3],
    };
    let mut arg: encode_b_args = {
        let init = encode_b_args {
            cpi: cpi,
            x: x,
            ctx: &raw mut ctx,
            ta: 0 as *mut ENTROPY_CONTEXT,
            tl: 0 as *mut ENTROPY_CONTEXT,
            dry_run: dry_run,
            enable_optimize_b: (*cpi).optimize_seg_arr[(*mbmi).segment_id() as usize],
        };
        init
    };
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut plane: i32 = 0;
    while plane < num_planes {
        let pd: *const macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let subsampling_x: i32 = (*pd).subsampling_x;
        let subsampling_y: i32 = (*pd).subsampling_y;
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, subsampling_x, subsampling_y) as BLOCK_SIZE;
        if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
            crate::platform::ferrisma_assert_fail(
                b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
                788 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_encode_sb\0"))
                    .as_ptr(),
            );
        } else {
        };
        let mi_width: i32 = mi_size_wide[plane_bsize as usize] as i32;
        let mi_height: i32 = mi_size_high[plane_bsize as usize] as i32;
        let max_tx_size: TX_SIZE = get_vartx_max_txsize(xd, plane_bsize, plane) as TX_SIZE;
        let txb_size: BLOCK_SIZE = txsize_to_bsize[max_tx_size as usize];
        let bw: i32 = mi_size_wide[txb_size as usize] as i32;
        let bh: i32 = mi_size_high[txb_size as usize] as i32;
        let mut block: i32 = 0;
        let step: i32 =
            tx_size_wide_unit[max_tx_size as usize] * tx_size_high_unit[max_tx_size as usize];
        av1_get_entropy_contexts(
            plane_bsize,
            pd,
            (ctx.ta[plane as usize]).as_mut_ptr(),
            (ctx.tl[plane as usize]).as_mut_ptr(),
        );
        arg.ta = (ctx.ta[plane as usize]).as_mut_ptr();
        arg.tl = (ctx.tl[plane as usize]).as_mut_ptr();
        let max_unit_bsize: BLOCK_SIZE =
            get_plane_block_size(BLOCK_64X64, subsampling_x, subsampling_y) as BLOCK_SIZE;
        let mut mu_blocks_wide: i32 = mi_size_wide[max_unit_bsize as usize] as i32;
        let mut mu_blocks_high: i32 = mi_size_high[max_unit_bsize as usize] as i32;
        mu_blocks_wide = if mi_width < mu_blocks_wide {
            mi_width
        } else {
            mu_blocks_wide
        };
        mu_blocks_high = if mi_height < mu_blocks_high {
            mi_height
        } else {
            mu_blocks_high
        };
        let mut idy: i32 = 0;
        while idy < mi_height {
            let mut idx: i32 = 0;
            while idx < mi_width {
                let mut blk_row: i32 = 0;
                let mut blk_col: i32 = 0;
                let unit_height: i32 = if mu_blocks_high + idy < mi_height {
                    mu_blocks_high + idy
                } else {
                    mi_height
                };
                let unit_width: i32 = if mu_blocks_wide + idx < mi_width {
                    mu_blocks_wide + idx
                } else {
                    mi_width
                };
                blk_row = idy;
                while blk_row < unit_height {
                    blk_col = idx;
                    while blk_col < unit_width {
                        encode_block_inter(
                            plane,
                            block,
                            blk_row,
                            blk_col,
                            plane_bsize,
                            max_tx_size,
                            &raw mut arg as *mut encode_b_args as *mut core::ffi::c_void,
                            dry_run,
                        );
                        block += step;
                        blk_col += bw;
                    }
                    blk_row += bh;
                }
                idx += mu_blocks_wide;
            }
            idy += mu_blocks_high;
        }
        plane += 1;
    }
}
unsafe extern "C-unwind" fn encode_block_intra(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args: *mut encode_b_args = arg as *mut encode_b_args;
    let cpi: *const AV1_COMP = (*args).cpi as *const AV1_COMP;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let x: *mut MACROBLOCK = (*args).x;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let dqcoeff: *mut tran_low_t = ((*p).dqcoeff).offset((block << 4) as isize);
    let plane_type: PLANE_TYPE = get_plane_type(plane);
    let eob: *mut u16 = &raw mut *((*p).eobs).offset(block as isize) as *mut u16;
    let dst_stride: i32 = (*pd).dst.stride;
    let dst: *mut u8 = &raw mut *((*pd).dst.buf)
        .offset((blk_row * dst_stride + blk_col << MI_SIZE_LOG2) as isize)
        as *mut u8;
    let mut dummy_rate_cost: i32 = 0;
    av1_predict_intra_block_facade(cm, xd, plane, blk_col, blk_row, tx_size);
    let mut tx_type: TX_TYPE = DCT_DCT as i32 as TX_TYPE;
    if (**((*xd).mi).offset(0)).skip_txfm != 0 {
        *eob = 0 as u16;
        *((*p).txb_entropy_ctx).offset(block as isize) = 0 as u8;
    } else {
        let a: *const ENTROPY_CONTEXT =
            &raw mut *((*args).ta).offset(blk_col as isize) as *mut ENTROPY_CONTEXT;
        let l: *const ENTROPY_CONTEXT =
            &raw mut *((*args).tl).offset(blk_row as isize) as *mut ENTROPY_CONTEXT;
        tx_type = av1_get_tx_type(
            xd,
            plane_type,
            blk_row,
            blk_col,
            tx_size,
            (*cm).features.reduced_tx_set_used as i32,
        );
        let primary_tx_type: TX_TYPE = (if is_stat_generation_stage(cpi) != 0 {
            DCT_DCT as i32
        } else {
            tx_type as i32
        }) as TX_TYPE;
        av1_subtract_txb(
            x,
            plane,
            plane_bsize,
            blk_col,
            blk_row,
            tx_size,
            primary_tx_type,
            (*cpi).do_border_pad,
        );
        let mut txfm_param: TxfmParam = txfm_param {
            tx_type: 0,
            tx_size: 0,
            lossless: 0,
            bd: 0,
            is_hbd: 0,
            tx_set_type: 0,
            eob: 0,
        };
        let mut quant_param: QUANT_PARAM = QUANT_PARAM {
            log_scale: 0,
            tx_size: 0,
            qmatrix: 0 as *const qm_val_t,
            iqmatrix: 0 as *const qm_val_t,
            use_quant_b_adapt: 0,
            use_optimize_b: 0,
            xform_quant_idx: 0,
        };
        let use_trellis: i32 = is_trellis_used((*args).enable_optimize_b, (*args).dry_run) as i32;
        let mut quant_idx: i32 = 0;
        if use_trellis != 0 {
            quant_idx = AV1_XFORM_QUANT_FP as i32;
        } else {
            quant_idx = if USE_B_QUANT_NO_TRELLIS != 0 {
                AV1_XFORM_QUANT_B as i32
            } else {
                AV1_XFORM_QUANT_FP as i32
            };
        }
        av1_setup_xform(cm, x, tx_size, tx_type, &raw mut txfm_param);
        av1_setup_quant(
            tx_size,
            use_trellis,
            quant_idx,
            (*cpi).oxcf.q_cfg.quant_b_adapt,
            &raw mut quant_param,
        );
        av1_setup_qmatrix(
            &(*cm).quant_params,
            xd,
            plane,
            tx_size,
            tx_type,
            &raw mut quant_param,
        );
        av1_xform_quant(
            x,
            plane,
            block,
            blk_row,
            blk_col,
            plane_bsize,
            &raw mut txfm_param,
            &raw mut quant_param,
        );
        if use_trellis != 0 {
            let mut txb_ctx: TXB_CTX = txb_ctx {
                txb_skip_ctx: 0,
                dc_sign_ctx: 0,
            };
            get_txb_ctx(plane_bsize, tx_size, plane, a, l, &raw mut txb_ctx);
            av1_optimize_b(
                (*args).cpi,
                x,
                plane,
                block,
                tx_size,
                tx_type,
                &raw mut txb_ctx,
                &raw mut dummy_rate_cost,
            );
        }
    }
    if *eob != 0 {
        av1_inverse_transform_block(
            xd,
            dqcoeff,
            plane,
            tx_type,
            tx_size,
            dst,
            dst_stride,
            *eob as i32,
            (*cm).features.reduced_tx_set_used as i32,
        );
    }
    if *eob as i32 == 0 && plane == 0 {
        update_txk_array(xd, blk_row, blk_col, tx_size, DCT_DCT as i32 as TX_TYPE);
    }
    if plane == AOM_PLANE_Y && (*xd).cfl.store_y != 0 {
        cfl_store_tx(xd, blk_row, blk_col, tx_size, plane_bsize);
    }
}
unsafe extern "C-unwind" fn encode_block_intra_and_set_context(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    encode_block_intra(plane, block, blk_row, blk_col, plane_bsize, tx_size, arg);
    let args: *mut encode_b_args = arg as *mut encode_b_args;
    let x: *mut MACROBLOCK = (*args).x;
    let a: *mut ENTROPY_CONTEXT =
        &raw mut *((*args).ta).offset(blk_col as isize) as *mut ENTROPY_CONTEXT;
    let l: *mut ENTROPY_CONTEXT =
        &raw mut *((*args).tl).offset(blk_row as isize) as *mut ENTROPY_CONTEXT;
    av1_set_txb_context(x, plane, block, tx_size, a, l);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_encode_intra_block_plane"
)]
pub unsafe extern "C-unwind" fn av1_encode_intra_block_plane(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    plane: i32,
    dry_run: RUN_TYPE,
    enable_optimize_b: TRELLIS_OPT_TYPE,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemb.c\0" as *const u8 as *const core::ffi::c_char,
            928 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"av1_encode_intra_block_plane\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    if plane != 0 && !(*xd).is_chroma_ref {
        return;
    }
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    let ss_x: i32 = (*pd).subsampling_x;
    let ss_y: i32 = (*pd).subsampling_y;
    let mut ta: [ENTROPY_CONTEXT; 32] = [
        0 as ENTROPY_CONTEXT,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    let mut tl: [ENTROPY_CONTEXT; 32] = [
        0 as ENTROPY_CONTEXT,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    let mut arg: encode_b_args = {
        let init = encode_b_args {
            cpi: cpi,
            x: x,
            ctx: 0 as *mut optimize_ctx,
            ta: ta.as_mut_ptr(),
            tl: tl.as_mut_ptr(),
            dry_run: dry_run,
            enable_optimize_b: enable_optimize_b,
        };
        init
    };
    let plane_bsize: BLOCK_SIZE = get_plane_block_size(bsize, ss_x, ss_y) as BLOCK_SIZE;
    if enable_optimize_b != 0 {
        av1_get_entropy_contexts(plane_bsize, pd, ta.as_mut_ptr(), tl.as_mut_ptr());
    }
    av1_foreach_transformed_block_in_plane(
        xd,
        plane_bsize,
        plane,
        Some(encode_block_intra_and_set_context),
        &raw mut arg as *mut encode_b_args as *mut core::ffi::c_void,
    );
}
