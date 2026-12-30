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

use core::mem::MaybeUninit;

use crate::aom_dsp::aom_dsp_rtcd::{aom_highbd_subtract_block, aom_subtract_block};
use crate::av1::common::av1_common_int::{av1_num_planes, max_block_high, max_block_wide};
use crate::av1::common::av1_rtcd::{av1_highbd_inv_txfm_add, av1_inv_txfm_add};
use crate::av1::common::blockd::{
    av1_get_ext_tx_set_type, av1_get_max_eob, av1_get_max_uv_txsize, av1_get_tx_size,
    av1_get_tx_type, get_bit_depth_info, get_plane_block_size, get_plane_type,
    get_vartx_max_txsize, is_cur_buf_hbd, is_inter_block, update_txk_array,
};
use crate::av1::common::cfl::cfl_store_tx;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, tx_size_high, tx_size_high_unit, tx_size_wide,
    tx_size_wide_unit,
};
use crate::av1::common::idct::av1_inverse_transform_block;
use crate::av1::common::quant_common::{av1_get_iqmatrix, av1_get_qmatrix};
use crate::av1::common::reconintra::av1_predict_intra_block_facade;
use crate::av1::common::scan::get_scan;
use crate::av1::common::txb_common::get_txb_ctx;
use crate::av1::encoder::av1_quantize::{
    av1_highbd_quantize_b_facade, av1_highbd_quantize_dc_facade, av1_highbd_quantize_fp_facade,
    av1_quantize_b_facade, av1_quantize_dc_facade, av1_quantize_fp_facade, av1_quantize_skip,
};
use crate::av1::encoder::encoder::is_stat_generation_stage;
use crate::av1::encoder::encodetxb::{
    av1_get_txb_entropy_context, core_impl::get_txb_entropy_context as get_txb_entropy_context_safe,
};
use crate::av1::encoder::hybrid_fwd_txfm::av1_fwd_txfm;
use crate::av1::encoder::rd::av1_get_entropy_contexts;
use crate::av1::encoder::rdopt_utils::get_visible_dimensions;
use crate::av1::encoder::txb_rdopt::optimize_b_below;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct encode_block_pass1_args {
    pub cpi: *mut AV1_COMP,
    pub x: *mut MACROBLOCK,
}

pub(crate) static dc_coeff_scale: [u16; 19] = [
    1024, 2048, 4096, 4096, 0, 1448, 1448, 2896, 2896, 2896, 2896, 0, 0, 2048, 2048, 4096, 4096, 0,
    0,
];

static QUANT_FUNC_LIST: [[AV1_QUANT_FACADE; 2]; 4] = [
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

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use core::mem::MaybeUninit;

    use crate::av1::common::blockd::{
        av1_get_txb_size_index, get_plane_block_size, get_plane_type,
    };
    use crate::av1::common::common_data::{
        htx_tab, mi_size_high, mi_size_wide, sub_tx_size_map, tx_size_high, tx_size_high_unit,
        tx_size_wide, tx_size_wide_unit, txsize_to_bsize, vtx_tab,
    };
    use crate::av1::common::entropy::get_txsize_entropy_ctx;
    use crate::av1::common::idct::av1_get_tx_scale;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    use super::dc_coeff_scale;

    const DROPOUT_COEFF_MAX: tran_low_t = 2;
    const DROPOUT_CONTINUITY_MAX: i32 = 2;
    const DROPOUT_Q_MAX: i32 = 128;
    const DROPOUT_Q_MIN: i32 = 16;
    const DROPOUT_BEFORE_BASE_MAX: i32 = 32;
    const DROPOUT_BEFORE_BASE_MIN: i32 = 16;
    const DROPOUT_AFTER_BASE_MAX: i32 = 32;
    const DROPOUT_AFTER_BASE_MIN: i32 = 16;
    const DROPOUT_MULTIPLIER_MAX: i32 = 8;
    const DROPOUT_MULTIPLIER_MIN: i32 = 2;
    const DROPOUT_MULTIPLIER_Q_BASE: i32 = 32;

    #[inline]
    pub(crate) fn is_trellis_used(optimize_b: TRELLIS_OPT_TYPE, dry_run: RUN_TYPE) -> i32 {
        if u32::from(optimize_b) == NO_TRELLIS_OPT {
            return 0;
        }
        if u32::from(optimize_b) == FINAL_PASS_TRELLIS_OPT && u32::from(dry_run) != OUTPUT_ENABLED {
            return 0;
        }
        1
    }

    #[inline]
    pub(crate) fn select_quant_idx(use_trellis: i32) -> i32 {
        if use_trellis != 0 {
            AV1_XFORM_QUANT_FP as i32
        } else if USE_B_QUANT_NO_TRELLIS != 0 {
            AV1_XFORM_QUANT_B as i32
        } else {
            AV1_XFORM_QUANT_FP as i32
        }
    }

    #[inline]
    pub(crate) fn cost_skip_txb(
        coeff_costs: &CoeffCosts,
        txb_ctx: &TXB_CTX,
        plane: i32,
        tx_size: TX_SIZE,
    ) -> i32 {
        let txs_ctx = get_txsize_entropy_ctx(tx_size) as usize;
        let plane_type = get_plane_type(plane) as usize;
        coeff_costs.coeff_costs[txs_ctx][plane_type].txb_skip_cost[txb_ctx.txb_skip_ctx as usize][1]
    }

    #[inline]
    pub(crate) fn avg_wxh_block_rows(rows: &[&mut [i16]], w: usize, h: usize) -> i16 {
        c_assert!(
            w > 0 && h > 0,
            c"w > 0 && h > 0",
            c"upstream/aom/av1/encoder/encodemb.c",
            41,
            c"avg_wxh_block_c"
        );
        let mut sum = 0i32;
        for row in &rows[..h] {
            for &v in &row[..w] {
                sum += i32::from(v);
            }
        }
        let area = (w * h) as i32;
        if sum < 0 {
            ((sum - area / 2) / area) as i16
        } else {
            ((sum + area / 2) / area) as i16
        }
    }

    #[inline]
    pub(crate) fn avg_wxh_block_horiz_rows(
        rows: &[&mut [i16]],
        w: usize,
        h: usize,
        out: &mut [i16],
    ) {
        c_assert!(
            w > 0 && h > 0,
            c"w > 0 && h > 0",
            c"upstream/aom/av1/encoder/encodemb.c",
            54,
            c"avg_wxh_block_horiz_c"
        );
        let w_i32 = w as i32;
        for (dst, row) in out[..h].iter_mut().zip(&rows[..h]) {
            let mut sum = 0i32;
            for &v in &row[..w] {
                sum += i32::from(v);
            }
            *dst = if sum < 0 {
                ((sum - w_i32 / 2) / w_i32) as i16
            } else {
                ((sum + w_i32 / 2) / w_i32) as i16
            };
        }
    }

    #[inline]
    pub(crate) fn avg_wxh_block_vert_rows(
        rows: &[&mut [i16]],
        w: usize,
        h: usize,
        out: &mut [i16],
    ) {
        c_assert!(
            w > 0 && h > 0,
            c"w > 0 && h > 0",
            c"upstream/aom/av1/encoder/encodemb.c",
            67,
            c"avg_wxh_block_vert_c"
        );
        let h_i32 = h as i32;
        for col in 0..w {
            let mut sum = 0i32;
            for row in &rows[..h] {
                sum += i32::from(row[col]);
            }
            out[col] = if sum < 0 {
                ((sum - h_i32 / 2) / h_i32) as i16
            } else {
                ((sum + h_i32 / 2) / h_i32) as i16
            };
        }
    }

    pub(crate) fn fill_residue_outside_frame_rows(
        rows: &mut [&mut [i16]],
        tx_cols: usize,
        tx_rows: usize,
        visible_tx_cols: usize,
        visible_tx_rows: usize,
        tx_type: TX_TYPE,
    ) {
        let complete_block_outside = visible_tx_cols == 0 || visible_tx_rows == 0;
        if u32::from(tx_type) <= IDTX {
            let avg = if u32::from(tx_type) != IDTX && !complete_block_outside {
                avg_wxh_block_rows(rows, visible_tx_cols, visible_tx_rows)
            } else {
                0
            };
            for row in &mut rows[..tx_rows] {
                row[visible_tx_cols..tx_cols].fill(avg);
            }
            for row in &mut rows[visible_tx_rows..tx_rows] {
                row[..visible_tx_cols].fill(avg);
            }
        } else if u32::from(htx_tab[tx_type as usize]) == IDTX_1D {
            if visible_tx_rows < tx_rows {
                let mut out = [0i16; 64];
                if !complete_block_outside {
                    avg_wxh_block_vert_rows(rows, visible_tx_cols, visible_tx_rows, &mut out);
                }
                for row in &mut rows[visible_tx_rows..tx_rows] {
                    row[..visible_tx_cols].copy_from_slice(&out[..visible_tx_cols]);
                }
            }
            if visible_tx_cols < tx_cols {
                for row in &mut rows[..tx_rows] {
                    row[visible_tx_cols..tx_cols].fill(0);
                }
            }
        } else {
            c_assert!(
                u32::from(vtx_tab[tx_type as usize]) == IDTX_1D,
                c"vtx_tab[tx_type] == IDTX_1D",
                c"upstream/aom/av1/encoder/encodemb.c",
                122,
                c"fill_residue_outside_frame"
            );
            if visible_tx_cols < tx_cols {
                let mut out = [0i16; 64];
                if !complete_block_outside {
                    avg_wxh_block_horiz_rows(rows, visible_tx_cols, visible_tx_rows, &mut out);
                }
                for (row, &avg) in rows[..visible_tx_rows]
                    .iter_mut()
                    .zip(&out[..visible_tx_rows])
                {
                    row[visible_tx_cols..tx_cols].fill(avg);
                }
            }
            for row in &mut rows[visible_tx_rows..tx_rows] {
                row[..tx_cols].fill(0);
            }
        }
    }

    pub(crate) fn dropout_qcoeff_params(tx_size: TX_SIZE, qindex: i32) -> Option<(i32, i32)> {
        if !(DROPOUT_Q_MIN..=DROPOUT_Q_MAX).contains(&qindex) {
            return None;
        }
        let tx_width = tx_size_wide[tx_size as usize];
        let tx_height = tx_size_high[tx_size as usize];
        let base_size = tx_width.max(tx_height);
        let multiplier = (qindex / DROPOUT_MULTIPLIER_Q_BASE)
            .clamp(DROPOUT_MULTIPLIER_MIN, DROPOUT_MULTIPLIER_MAX);
        let dropout_num_before =
            multiplier * base_size.clamp(DROPOUT_BEFORE_BASE_MIN, DROPOUT_BEFORE_BASE_MAX);
        let dropout_num_after =
            multiplier * base_size.clamp(DROPOUT_AFTER_BASE_MIN, DROPOUT_AFTER_BASE_MAX);
        Some((dropout_num_before, dropout_num_after))
    }

    #[inline(always)]
    pub(crate) fn dropout_qcoeff_num(
        qcoeff: &mut [tran_low_t],
        dqcoeff: &mut [tran_low_t],
        scan: &[i16],
        eob_in: usize,
        max_eob: usize,
        dropout_num_before: i32,
        dropout_num_after: i32,
    ) -> usize {
        let eob_i32 = eob_in as i32;
        if eob_i32 == 0
            || eob_i32 <= dropout_num_before
            || (max_eob as i32) <= dropout_num_before + dropout_num_after
        {
            return eob_in;
        }
        assert!(qcoeff.len().is_power_of_two() && dqcoeff.len() == qcoeff.len());
        let qmask = qcoeff.len() - 1;
        let scan_eob = &scan[..eob_in];
        let mut count_zeros_before = 0i32;
        let mut count_zeros_after = 0i32;
        let mut count_nonzeros = 0i32;
        let mut idx = -1i32;
        let mut eob = 0i32;

        for (i_usize, &scan_i16) in scan_eob.iter().enumerate() {
            let i = i_usize as i32;
            let scan_idx = (scan_i16 as usize) & qmask;
            let qc = qcoeff[scan_idx];
            if qc.wrapping_abs() > DROPOUT_COEFF_MAX {
                count_zeros_before = 0;
                count_zeros_after = 0;
                idx = -1;
                eob = i + 1;
            } else if qc == 0 {
                if idx == -1 {
                    count_zeros_before += 1;
                } else {
                    count_zeros_after += 1;
                }
            } else if count_zeros_before >= dropout_num_before {
                if idx == -1 {
                    idx = i;
                }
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
            if idx != -1 && i == eob_i32 - 1 {
                count_zeros_after += max_eob as i32 - eob_i32;
            }
            if count_zeros_after >= dropout_num_after {
                for &pos_i16 in &scan_eob[idx as usize..i_usize + 1] {
                    let pos = (pos_i16 as usize) & qmask;
                    qcoeff[pos] = 0;
                    dqcoeff[pos] = 0;
                }
                count_zeros_before += i - idx + 1;
                count_zeros_after = 0;
                count_nonzeros = 0;
            } else if i == eob_i32 - 1 {
                eob = i + 1;
            }
        }
        eob as usize
    }

    #[inline(always)]
    pub(crate) fn xform_dc_only(
        coeff: &mut [MaybeUninit<tran_low_t>],
        tx_size: TX_SIZE,
        per_px_mean: i64,
    ) {
        c_assert!(
            per_px_mean != i64::MAX,
            c"per_px_mean != INT64_MAX",
            c"upstream/aom/av1/encoder/encodemb.c",
            395,
            c"av1_xform_dc_only"
        );
        coeff.fill(MaybeUninit::new(0));
        coeff[0].write(
            ((per_px_mean * i64::from(dc_coeff_scale[tx_size as usize])) >> 12) as tran_low_t,
        );
    }

    pub(crate) fn build_quant_param(
        tx_size: TX_SIZE,
        use_optimize_b: i32,
        xform_quant_idx: i32,
        use_quant_b_adapt: i32,
    ) -> QUANT_PARAM {
        QUANT_PARAM {
            log_scale: av1_get_tx_scale(tx_size),
            tx_size,
            qmatrix: core::ptr::null(),
            iqmatrix: core::ptr::null(),
            use_quant_b_adapt,
            use_optimize_b,
            xform_quant_idx,
        }
    }

    #[inline(always)]
    pub(crate) fn walk_transformed_blocks_in_plane<F>(
        plane_bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        ss_x: i32,
        ss_y: i32,
        max_blocks_wide: i32,
        max_blocks_high: i32,
        mut visit: F,
    ) where
        F: FnMut(i32, i32, i32, TX_SIZE),
    {
        let tx_bsize = txsize_to_bsize[tx_size as usize];
        if plane_bsize == tx_bsize {
            visit(0, 0, 0, tx_size);
            return;
        }
        let txw_unit = tx_size_wide_unit[tx_size as usize];
        let txh_unit = tx_size_high_unit[tx_size as usize];
        let step = txw_unit * txh_unit;
        let max_unit_bsize = get_plane_block_size(BLOCK_64X64, ss_x, ss_y);
        let mu_blocks_wide = i32::from(mi_size_wide[max_unit_bsize as usize]).min(max_blocks_wide);
        let mu_blocks_high = i32::from(mi_size_high[max_unit_bsize as usize]).min(max_blocks_high);

        let mut i = 0;
        let mut r = 0;
        while r < max_blocks_high {
            let unit_height = (mu_blocks_high + r).min(max_blocks_high);
            let mut c = 0;
            while c < max_blocks_wide {
                let unit_width = (mu_blocks_wide + c).min(max_blocks_wide);
                let mut blk_row = r;
                while blk_row < unit_height {
                    let mut blk_col = c;
                    while blk_col < unit_width {
                        visit(i, blk_row, blk_col, tx_size);
                        i += step;
                        blk_col += txw_unit;
                    }
                    blk_row += txh_unit;
                }
                c += mu_blocks_wide;
            }
            r += mu_blocks_high;
        }
        c_assert!(
            i >= 1,
            c"i >= 1",
            c"upstream/aom/av1/encoder/encodemb.c",
            708,
            c"av1_foreach_transformed_block_in_plane"
        );
    }

    pub(crate) struct EncodeInterPlaneSpec<'a> {
        pub plane: i32,
        pub plane_bsize: BLOCK_SIZE,
        pub max_blocks_high: i32,
        pub max_blocks_wide: i32,
        pub chroma_tx_size: TX_SIZE,
        pub inter_tx_size: &'a [u8],
    }

    pub(crate) fn walk_encode_block_inter<F>(
        spec: &EncodeInterPlaneSpec<'_>,
        mut block: i32,
        blk_row: i32,
        blk_col: i32,
        tx_size: TX_SIZE,
        visit: &mut F,
    ) where
        F: FnMut(i32, i32, i32, TX_SIZE),
    {
        if blk_row >= spec.max_blocks_high || blk_col >= spec.max_blocks_wide {
            return;
        }
        let plane_tx_size = if spec.plane != 0 {
            spec.chroma_tx_size
        } else {
            spec.inter_tx_size[av1_get_txb_size_index(spec.plane_bsize, blk_row, blk_col) as usize]
                as TX_SIZE
        };
        if spec.plane == 0 {
            c_assert!(
                tx_size_wide[tx_size as usize] >= tx_size_wide[plane_tx_size as usize]
                    && tx_size_high[tx_size as usize] >= tx_size_high[plane_tx_size as usize],
                c"tx_size_wide[tx_size] >= tx_size_wide[plane_tx_size] && tx_size_high[tx_size] >= tx_size_high[plane_tx_size]",
                c"upstream/aom/av1/encoder/encodemb.c",
                626,
                c"encode_block_inter"
            );
        }
        if tx_size == plane_tx_size || spec.plane != 0 {
            visit(block, blk_row, blk_col, tx_size);
        } else {
            c_assert!(
                u32::from(tx_size) < TX_SIZES_ALL,
                c"tx_size < TX_SIZES_ALL",
                c"upstream/aom/av1/encoder/encodemb.c",
                633,
                c"encode_block_inter"
            );
            let sub_txs = sub_tx_size_map[tx_size as usize];
            c_assert!(
                u32::from(tx_size) != TX_4X4 || sub_txs == tx_size,
                c"IMPLIES(tx_size <= TX_4X4, sub_txs == tx_size)",
                c"upstream/aom/av1/encoder/encodemb.c",
                635,
                c"encode_block_inter"
            );
            c_assert!(
                !(u32::from(tx_size) > TX_4X4) || sub_txs < tx_size,
                c"IMPLIES(tx_size > TX_4X4, sub_txs < tx_size)",
                c"upstream/aom/av1/encoder/encodemb.c",
                636,
                c"encode_block_inter"
            );
            let bsw = tx_size_wide_unit[sub_txs as usize];
            let bsh = tx_size_high_unit[sub_txs as usize];
            let step = bsh * bsw;
            let row_end = tx_size_high_unit[tx_size as usize].min(spec.max_blocks_high - blk_row);
            let col_end = tx_size_wide_unit[tx_size as usize].min(spec.max_blocks_wide - blk_col);
            c_assert!(
                bsw > 0 && bsh > 0,
                c"bsw > 0 && bsh > 0",
                c"upstream/aom/av1/encoder/encodemb.c",
                645,
                c"encode_block_inter"
            );
            let mut row = 0;
            while row < row_end {
                let offsetr = blk_row + row;
                let mut col = 0;
                while col < col_end {
                    let offsetc = blk_col + col;
                    walk_encode_block_inter(spec, block, offsetr, offsetc, sub_txs, visit);
                    block += step;
                    col += bsw;
                }
                row += bsh;
            }
        }
    }

    #[inline(always)]
    pub(crate) fn walk_encode_sb_plane<F>(
        spec: &EncodeInterPlaneSpec<'_>,
        ss_x: i32,
        ss_y: i32,
        max_tx_size: TX_SIZE,
        mut visit: F,
    ) where
        F: FnMut(i32, i32, i32, TX_SIZE),
    {
        let mi_width = i32::from(mi_size_wide[spec.plane_bsize as usize]);
        let mi_height = i32::from(mi_size_high[spec.plane_bsize as usize]);
        let txb_size = txsize_to_bsize[max_tx_size as usize];
        let bw = i32::from(mi_size_wide[txb_size as usize]);
        let bh = i32::from(mi_size_high[txb_size as usize]);
        let mut block = 0;
        let step =
            tx_size_wide_unit[max_tx_size as usize] * tx_size_high_unit[max_tx_size as usize];
        let max_unit_bsize = get_plane_block_size(BLOCK_64X64, ss_x, ss_y);
        let mu_blocks_wide = mi_width.min(i32::from(mi_size_wide[max_unit_bsize as usize]));
        let mu_blocks_high = mi_height.min(i32::from(mi_size_high[max_unit_bsize as usize]));

        let mut idy = 0;
        while idy < mi_height {
            let mut idx = 0;
            while idx < mi_width {
                let unit_height = (mu_blocks_high + idy).min(mi_height);
                let unit_width = (mu_blocks_wide + idx).min(mi_width);
                let mut blk_row = idy;
                while blk_row < unit_height {
                    let mut blk_col = idx;
                    while blk_col < unit_width {
                        walk_encode_block_inter(
                            spec,
                            block,
                            blk_row,
                            blk_col,
                            max_tx_size,
                            &mut visit,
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
    }
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK` with `plane[plane].txb_entropy_ctx[block]`
// readable, and `a` and `l` point to at least `tx_size_wide_unit[tx_size]` and `tx_size_high_unit[tx_size]`
// writable (possibly uninitialized) `ENTROPY_CONTEXT` entries respectively.
#[inline(always)]
pub(crate) unsafe extern "C-unwind" fn av1_set_txb_context(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    a: *mut ENTROPY_CONTEXT,
    l: *mut ENTROPY_CONTEXT,
) {
    let ctx = *(*x).plane[plane as usize]
        .txb_entropy_ctx
        .offset(block as isize) as ENTROPY_CONTEXT;
    let w_units = tx_size_wide_unit[tx_size as usize] as usize;
    let h_units = tx_size_high_unit[tx_size as usize] as usize;
    if w_units == 1 {
        a.write(ctx);
    } else if w_units == 2 {
        a.write(ctx);
        a.add(1).write(ctx);
    } else {
        core::slice::from_raw_parts_mut(a.cast::<MaybeUninit<ENTROPY_CONTEXT>>(), w_units)
            .fill(MaybeUninit::new(ctx));
    }
    if h_units == 1 {
        l.write(ctx);
    } else if h_units == 2 {
        l.write(ctx);
        l.add(1).write(ctx);
    } else {
        core::slice::from_raw_parts_mut(l.cast::<MaybeUninit<ENTROPY_CONTEXT>>(), h_units)
            .fill(MaybeUninit::new(ctx));
    }
}

#[inline]
pub(crate) extern "C-unwind" fn is_trellis_used(
    optimize_b: TRELLIS_OPT_TYPE,
    dry_run: RUN_TYPE,
) -> i32 {
    core_impl::is_trellis_used(optimize_b, dry_run)
}

// SAFETY: caller guarantees `coeff_costs` and `txb_ctx` point to valid readable structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_cost_skip_txb(
    coeff_costs: *const CoeffCosts,
    txb_ctx: *const TXB_CTX,
    plane: i32,
    tx_size: TX_SIZE,
) -> i32 {
    core_impl::cost_skip_txb(&*coeff_costs, &*txb_ctx, plane, tx_size)
}

// SAFETY: caller guarantees `diff` covers `tx_rows x tx_cols` writable `i16` samples
// at `diff_stride` with `tx_rows <= 128`. Kept out-of-line so `av1_subtract_block`
// does not reserve a 2 KiB stack frame or stack probe on non-border blocks.
#[cold]
#[inline(never)]
unsafe fn fill_residue_outside_frame_border(
    diff: *mut i16,
    diff_stride: isize,
    tx_cols: usize,
    tx_rows: usize,
    visible_cols: usize,
    visible_rows: usize,
    tx_type: TX_TYPE,
) {
    let mut row_ptrs: [MaybeUninit<&mut [i16]>; 128] = [const { MaybeUninit::uninit() }; 128];
    for (r, slot) in row_ptrs[..tx_rows].iter_mut().enumerate() {
        slot.write(core::slice::from_raw_parts_mut(
            diff.offset(r as isize * diff_stride),
            tx_cols,
        ));
    }
    let row_slices =
        core::slice::from_raw_parts_mut(row_ptrs.as_mut_ptr().cast::<&mut [i16]>(), tx_rows);
    core_impl::fill_residue_outside_frame_rows(
        row_slices,
        tx_cols,
        tx_rows,
        visible_cols,
        visible_rows,
        tx_type,
    );
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK`, `src8`/`pred8`/`diff`
// cover `rows x cols` samples at their respective strides (with RTCD alignment/padding
// requirements satisfied for `aom_subtract_block` / `aom_highbd_subtract_block`), and
// `rows <= 128`.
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
    c_assert!(
        rows >= 4 && cols >= 4,
        c"rows >= 4 && cols >= 4",
        c"upstream/aom/av1/encoder/encodemb.c",
        149,
        c"av1_subtract_block"
    );
    let xd = &raw const (*x).e_mbd;
    let bd_info = get_bit_depth_info(xd);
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
    let mut visible_cols = 0i32;
    let mut visible_rows = 0i32;
    let is_border_block = get_visible_dimensions(
        x,
        plane,
        plane_bsize,
        blk_col,
        blk_row,
        cols,
        rows,
        true,
        &raw mut visible_cols,
        &raw mut visible_rows,
    );
    if is_border_block != 0 {
        fill_residue_outside_frame_border(
            diff,
            diff_stride,
            cols as usize,
            rows as usize,
            visible_cols as usize,
            visible_rows as usize,
            tx_type,
        );
    }
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK` whose `plane[plane]`
// and `e_mbd.plane[plane]` buffers cover the transform block `(blk_row, blk_col)` of
// size `tx_size` within `plane_bsize`.
#[inline]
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
    let p = &raw const (*x).plane[plane as usize];
    let pd = &raw const (*x).e_mbd.plane[plane as usize];
    let diff_stride = i32::from(block_size_wide[plane_bsize as usize]);
    let src_stride = (*p).src.stride;
    let dst_stride = (*pd).dst.stride;
    let tx1d_width = tx_size_wide[tx_size as usize];
    let tx1d_height = tx_size_high[tx_size as usize];
    let dst = (*pd)
        .dst
        .buf
        .offset(((blk_row * dst_stride + blk_col) << MI_SIZE_LOG2) as isize);
    let src = (*p)
        .src
        .buf
        .offset(((blk_row * src_stride + blk_col) << MI_SIZE_LOG2) as isize);
    let src_diff = (*p)
        .src_diff
        .offset(((blk_row * diff_stride + blk_col) << MI_SIZE_LOG2) as isize);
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

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK` with `plane[plane]`
// and `e_mbd.plane[plane]` buffers covering `plane_bsize`.
pub unsafe extern "C-unwind" fn av1_subtract_plane(
    x: *mut MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    do_border_pad: bool,
) {
    let p = &raw const (*x).plane[plane as usize];
    let pd = &raw const (*x).e_mbd.plane[plane as usize];
    c_assert!(
        plane_bsize < BLOCK_SIZES_ALL,
        c"plane_bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/encodemb.c",
        199,
        c"av1_subtract_plane"
    );
    let bw = i32::from(block_size_wide[plane_bsize as usize]);
    let bh = i32::from(block_size_high[plane_bsize as usize]);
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
        DCT_DCT as TX_TYPE,
        do_border_pad,
    );
}

// SAFETY: caller guarantees `cpi`, `x`, `txb_ctx`, and `rate_cost` satisfy the
// contract of `optimize_b_below`.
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
    optimize_b_below(
        cpi,
        x,
        plane,
        block,
        tx_size,
        tx_type,
        txb_ctx,
        rate_cost,
        i32::MAX,
    )
}

// SAFETY: caller guarantees `mb` points to a valid `MACROBLOCK` whose `plane[plane]`
// coefficient buffers cover `block` for `tx_size`.
pub unsafe extern "C-unwind" fn av1_dropout_qcoeff(
    mb: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    qindex: i32,
) {
    let Some((before, after)) = core_impl::dropout_qcoeff_params(tx_size, qindex) else {
        return;
    };
    av1_dropout_qcoeff_num(mb, plane, block, tx_size, tx_type, before, after);
}

// SAFETY: caller guarantees `mb` points to a valid `MACROBLOCK` whose `plane[plane]`
// `qcoeff`, `dqcoeff`, `eobs`, and `txb_entropy_ctx` cover `block` for `tx_size`.
pub unsafe extern "C-unwind" fn av1_dropout_qcoeff_num(
    mb: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    dropout_num_before: i32,
    dropout_num_after: i32,
) {
    let p = &raw const (*mb).plane[plane as usize];
    let eob_in = usize::from(*(*p).eobs.offset(block as isize));
    let max_eob = av1_get_max_eob(tx_size) as usize;
    if eob_in == 0
        || (eob_in as i32) <= dropout_num_before
        || (max_eob as i32) <= dropout_num_before + dropout_num_after
    {
        return;
    }
    let scan_order = get_scan(tx_size, tx_type);
    let block_offset = (block << 4) as isize;
    let qcoeff_slice = core::slice::from_raw_parts_mut((*p).qcoeff.offset(block_offset), max_eob);
    let dqcoeff_slice = core::slice::from_raw_parts_mut((*p).dqcoeff.offset(block_offset), max_eob);
    let scan_slice = core::slice::from_raw_parts((*scan_order).scan, eob_in);
    let new_eob = core_impl::dropout_qcoeff_num(
        qcoeff_slice,
        dqcoeff_slice,
        scan_slice,
        eob_in,
        max_eob,
        dropout_num_before,
        dropout_num_after,
    );
    if new_eob != eob_in {
        *(*p).eobs.offset(block as isize) = new_eob as u16;
        *(*p).txb_entropy_ctx.offset(block as isize) =
            get_txb_entropy_context_safe(qcoeff_slice, scan_slice, new_eob);
    }
}

// SAFETY: caller guarantees `x` and `txfm_param` point to valid structs and
// `(*x).plane[plane].coeff` at `block << 4` has at least `av1_get_max_eob(tx_size)`
// writable (possibly uninitialized) `tran_low_t` entries.
pub unsafe extern "C-unwind" fn av1_xform_dc_only(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    txfm_param: *mut TxfmParam,
    per_px_mean: i64,
) {
    let tx_size = (*txfm_param).tx_size;
    let n_coeffs = av1_get_max_eob(tx_size) as usize;
    let coeff_ptr = (*x).plane[plane as usize]
        .coeff
        .offset((block << 4) as isize);
    let coeff_slice =
        core::slice::from_raw_parts_mut(coeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n_coeffs);
    core_impl::xform_dc_only(coeff_slice, tx_size, per_px_mean);
}

// SAFETY: caller guarantees `x`, `txfm_param`, and `qparam` satisfy `av1_xform` and `av1_quant`.
#[inline]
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

// SAFETY: caller guarantees `x` and `txfm_param` point to valid structs with
// `src_diff` and `coeff` buffers covering `txfm_param.tx_size` at `(blk_row, blk_col)`
// and `block << 4` respectively.
#[inline]
pub unsafe extern "C-unwind" fn av1_xform(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    txfm_param: *mut TxfmParam,
) {
    let p = &raw const (*x).plane[plane as usize];
    let coeff = (*p).coeff.offset((block << 4) as isize);
    let diff_stride = i32::from(block_size_wide[plane_bsize as usize]);
    let src_offset = blk_row * diff_stride + blk_col;
    let src_diff = (*p).src_diff.offset((src_offset << MI_SIZE_LOG2) as isize);
    av1_fwd_txfm(src_diff, coeff, diff_stride, txfm_param);
}

// SAFETY: caller guarantees `x`, `txfm_param`, and `qparam` point to valid structs
// with `coeff`/`qcoeff`/`dqcoeff`/`eobs`/`txb_entropy_ctx` covering `block` for
// `txfm_param.tx_size`.
#[inline]
pub unsafe extern "C-unwind" fn av1_quant(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    txfm_param: *mut TxfmParam,
    qparam: *const QUANT_PARAM,
) {
    let p = &raw const (*x).plane[(plane as usize).min(2)];
    let tx_size = (*txfm_param).tx_size;
    let scan_order = get_scan(tx_size, (*txfm_param).tx_type);
    let block_offset = (block << 4) as isize;
    let coeff = (*p).coeff.offset(block_offset);
    let qcoeff = (*p).qcoeff.offset(block_offset);
    let dqcoeff = (*p).dqcoeff.offset(block_offset);
    let eob = (*p).eobs.offset(block as isize);
    if (*qparam).xform_quant_idx != AV1_XFORM_QUANT_SKIP_QUANT as i32 {
        let n_coeffs = av1_get_max_eob(tx_size) as isize;
        if (*x).seg_skip_block == 0 {
            QUANT_FUNC_LIST[((*qparam).xform_quant_idx as usize) & 3]
                [((*txfm_param).is_hbd as usize) & 1]
                .expect("non-null function pointer")(
                coeff,
                n_coeffs,
                p as *const MACROBLOCK_PLANE,
                qcoeff,
                dqcoeff,
                eob,
                scan_order,
                qparam,
            );
        } else {
            av1_quantize_skip(n_coeffs, qcoeff, dqcoeff, eob);
        }
    }
    if (*qparam).use_optimize_b != 0 {
        *(*p).txb_entropy_ctx.offset(block as isize) = 0;
    } else {
        *(*p).txb_entropy_ctx.offset(block as isize) =
            av1_get_txb_entropy_context(qcoeff, scan_order, i32::from(*eob));
    }
}

// SAFETY: caller guarantees `cm`, `x`, and `(*x).e_mbd.mi[0]` are valid readable
// structs and `txfm_param` points to a writable `TxfmParam`.
#[inline]
pub unsafe extern "C-unwind" fn av1_setup_xform(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txfm_param: *mut TxfmParam,
) {
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    (*txfm_param).tx_type = tx_type;
    (*txfm_param).tx_size = tx_size;
    (*txfm_param).lossless = (*xd).lossless[(*mbmi).segment_id() as usize];
    (*txfm_param).tx_set_type = av1_get_ext_tx_set_type(
        tx_size,
        is_inter_block(mbmi),
        i32::from((*cm).features.reduced_tx_set_used),
    );
    (*txfm_param).bd = (*xd).bd;
    (*txfm_param).is_hbd = is_cur_buf_hbd(xd);
}

// SAFETY: caller guarantees `qparam` points to a writable (possibly uninitialized)
// `QUANT_PARAM`.
#[inline]
pub unsafe extern "C-unwind" fn av1_setup_quant(
    tx_size: TX_SIZE,
    use_optimize_b: i32,
    xform_quant_idx: i32,
    use_quant_b_adapt: i32,
    qparam: *mut QUANT_PARAM,
) {
    qparam.write(core_impl::build_quant_param(
        tx_size,
        use_optimize_b,
        xform_quant_idx,
        use_quant_b_adapt,
    ));
}

// SAFETY: caller guarantees `quant_params`, `xd`, and `qparam` point to valid structs.
#[inline]
pub unsafe extern "C-unwind" fn av1_setup_qmatrix(
    quant_params: *const CommonQuantParams,
    xd: *const MACROBLOCKD,
    plane: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    qparam: *mut QUANT_PARAM,
) {
    (*qparam).qmatrix = av1_get_qmatrix(quant_params, xd, plane, tx_size, tx_type);
    (*qparam).iqmatrix = av1_get_iqmatrix(quant_params, xd, plane, tx_size, tx_type);
}

// SAFETY: caller guarantees `arg` points to a valid `encode_b_args` for the current
// transform block `(blk_row, blk_col)` of size `tx_size` on `plane`.
#[inline]
#[allow(clippy::too_many_arguments)]
unsafe fn encode_block(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    args: *mut encode_b_args,
    dry_run: RUN_TYPE,
) {
    let cpi = (*args).cpi;
    let cm = &raw const (*cpi).common;
    let x = (*args).x;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    let p = &raw mut (*x).plane[plane as usize];
    let pd = &raw mut (*xd).plane[plane as usize];
    let dqcoeff = (*p).dqcoeff.offset((block << 4) as isize);
    let dst = (*pd)
        .dst
        .buf
        .offset(((blk_row * (*pd).dst.stride + blk_col) << MI_SIZE_LOG2) as isize);
    let a = (*args).ta.offset(blk_col as isize);
    let l = (*args).tl.offset(blk_row as isize);
    let mut tx_type = DCT_DCT as TX_TYPE;
    if (*mbmi).skip_mode() == 0 {
        tx_type = av1_get_tx_type(
            xd,
            (*pd).plane_type,
            blk_row,
            blk_col,
            tx_size,
            i32::from((*cm).features.reduced_tx_set_used),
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
        let mut txfm_param = txfm_param {
            tx_type: 0,
            tx_size: 0,
            lossless: 0,
            bd: 0,
            is_hbd: 0,
            tx_set_type: 0,
            eob: 0,
        };
        let mut quant_param = MaybeUninit::<QUANT_PARAM>::uninit();
        let use_trellis = core_impl::is_trellis_used((*args).enable_optimize_b, dry_run);
        let quant_idx = core_impl::select_quant_idx(use_trellis);
        av1_setup_xform(cm, x, tx_size, tx_type, &raw mut txfm_param);
        av1_setup_quant(
            tx_size,
            use_trellis,
            quant_idx,
            (*cpi).oxcf.q_cfg.quant_b_adapt,
            quant_param.as_mut_ptr(),
        );
        av1_setup_qmatrix(
            &raw const (*cm).quant_params,
            xd,
            plane,
            tx_size,
            tx_type,
            quant_param.as_mut_ptr(),
        );
        av1_xform_quant(
            x,
            plane,
            block,
            blk_row,
            blk_col,
            plane_bsize,
            &raw mut txfm_param,
            quant_param.as_ptr(),
        );
        if use_trellis != 0 {
            let mut txb_ctx = txb_ctx {
                txb_skip_ctx: 0,
                dc_sign_ctx: 0,
            };
            let mut dummy_rate_cost = 0i32;
            get_txb_ctx(plane_bsize, tx_size, plane, a, l, &raw mut txb_ctx);
            av1_optimize_b(
                cpi,
                x,
                plane,
                block,
                tx_size,
                tx_type,
                &raw const txb_ctx,
                &raw mut dummy_rate_cost,
            );
        }
    } else {
        *(*p).eobs.offset(block as isize) = 0;
        *(*p).txb_entropy_ctx.offset(block as isize) = 0;
    }
    av1_set_txb_context(x, plane, block, tx_size, a, l);
    let eob = *(*p).eobs.offset(block as isize);
    if eob != 0 {
        (*mbmi).skip_txfm = 0;
        av1_inverse_transform_block(
            xd,
            dqcoeff,
            plane,
            tx_type,
            tx_size,
            dst,
            (*pd).dst.stride,
            i32::from(eob),
            i32::from((*cm).features.reduced_tx_set_used),
        );
    } else {
        (*mbmi).skip_txfm &= 1;
    }
    if eob == 0 && plane == 0 {
        update_txk_array(xd, blk_row, blk_col, tx_size, DCT_DCT as TX_TYPE);
    }
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`, `visit` is `Some`
// and safe to invoke with `(plane, block, blk_row, blk_col, plane_bsize, tx_size, arg)`
// for every transform block in `plane_bsize`.
pub unsafe extern "C-unwind" fn av1_foreach_transformed_block_in_plane(
    xd: *const MACROBLOCKD,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    visit: foreach_transformed_block_visitor,
    arg: *mut core::ffi::c_void,
) {
    let pd = &raw const (*xd).plane[plane as usize];
    let tx_size = av1_get_tx_size(plane, xd);
    let visit_fn = visit.expect("non-null function pointer");
    if plane_bsize == crate::av1::common::common_data::txsize_to_bsize[tx_size as usize] {
        visit_fn(plane, 0, 0, 0, plane_bsize, tx_size, arg);
        return;
    }
    let max_blocks_wide = max_block_wide(xd, plane_bsize, plane);
    let max_blocks_high = max_block_high(xd, plane_bsize, plane);
    core_impl::walk_transformed_blocks_in_plane(
        plane_bsize,
        tx_size,
        (*pd).subsampling_x,
        (*pd).subsampling_y,
        max_blocks_wide,
        max_blocks_high,
        |block, blk_row, blk_col, txs| {
            visit_fn(plane, block, blk_row, blk_col, plane_bsize, txs, arg);
        },
    );
}

// SAFETY: caller guarantees `arg` points to a valid `encode_block_pass1_args` and
// RTCD `av1_inv_txfm_add` / `av1_highbd_inv_txfm_add` pointers are initialized.
unsafe extern "C-unwind" fn encode_block_pass1(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args = arg.cast::<encode_block_pass1_args>();
    let cpi = (*args).cpi;
    let cm = &raw mut (*cpi).common;
    let x = (*args).x;
    let xd = &raw mut (*x).e_mbd;
    let p = &raw mut (*x).plane[plane as usize];
    let pd = &raw mut (*xd).plane[plane as usize];
    let dqcoeff = (*p).dqcoeff.offset((block << 4) as isize);
    let dst = (*pd)
        .dst
        .buf
        .offset(((blk_row * (*pd).dst.stride + blk_col) << MI_SIZE_LOG2) as isize);
    let mut txfm_param = txfm_param {
        tx_type: 0,
        tx_size: 0,
        lossless: 0,
        bd: 0,
        is_hbd: 0,
        tx_set_type: 0,
        eob: 0,
    };
    let mut quant_param = MaybeUninit::<QUANT_PARAM>::uninit();
    av1_setup_xform(cm, x, tx_size, DCT_DCT as TX_TYPE, &raw mut txfm_param);
    av1_setup_quant(
        tx_size,
        0,
        AV1_XFORM_QUANT_B as i32,
        (*cpi).oxcf.q_cfg.quant_b_adapt,
        quant_param.as_mut_ptr(),
    );
    av1_setup_qmatrix(
        &raw const (*cm).quant_params,
        xd,
        plane,
        tx_size,
        DCT_DCT as TX_TYPE,
        quant_param.as_mut_ptr(),
    );
    av1_xform_quant(
        x,
        plane,
        block,
        blk_row,
        blk_col,
        plane_bsize,
        &raw mut txfm_param,
        quant_param.as_ptr(),
    );
    let eob = i32::from(*(*p).eobs.offset(block as isize));
    if eob > 0 {
        txfm_param.eob = eob;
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

// SAFETY: caller guarantees `cpi` and `x` point to valid encoder/macroblock state
// for pass-1 encoding of luma block `bsize`.
pub unsafe extern "C-unwind" fn av1_encode_sby_pass1(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
) {
    let mut args = encode_block_pass1_args { cpi, x };
    av1_subtract_plane(x, bsize, PLANE_TYPE_Y as i32, (*cpi).do_border_pad);
    av1_foreach_transformed_block_in_plane(
        &raw const (*x).e_mbd,
        bsize,
        0,
        Some(encode_block_pass1),
        (&raw mut args).cast::<core::ffi::c_void>(),
    );
}

// SAFETY: caller guarantees `cpi` and `x` point to valid encoder/macroblock state
// for superblock encoding of `bsize` (with thread-local `x` and `(*x).e_mbd`).
pub unsafe extern "C-unwind" fn av1_encode_sb(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    dry_run: RUN_TYPE,
) {
    c_assert!(
        bsize < BLOCK_SIZES_ALL,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/encodemb.c",
        762,
        c"av1_encode_sb"
    );
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    (*mbmi).skip_txfm = 1;
    if (*x).txfm_search_info.skip_txfm != 0 {
        return;
    }
    let mut ctx = MaybeUninit::<optimize_ctx>::uninit();
    let ctx_ptr = ctx.as_mut_ptr();
    let mut arg = encode_b_args {
        cpi,
        x,
        ctx: ctx_ptr,
        ta: core::ptr::null_mut(),
        tl: core::ptr::null_mut(),
        dry_run,
        enable_optimize_b: (*cpi).optimize_seg_arr[(*mbmi).segment_id() as usize],
    };
    let cm = &raw const (*cpi).common;
    let num_planes = av1_num_planes(cm);
    for plane in 0..num_planes {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let pd = &raw const (*xd).plane[plane as usize];
        let ss_x = (*pd).subsampling_x;
        let ss_y = (*pd).subsampling_y;
        let plane_bsize = get_plane_block_size(bsize, ss_x, ss_y);
        c_assert!(
            plane_bsize < BLOCK_SIZES_ALL,
            c"plane_bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/encodemb.c",
            788,
            c"av1_encode_sb"
        );
        let max_tx_size = get_vartx_max_txsize(xd, plane_bsize, plane) as TX_SIZE;
        let ta_ptr = (&raw mut (*ctx_ptr).ta[plane as usize]).cast::<ENTROPY_CONTEXT>();
        let tl_ptr = (&raw mut (*ctx_ptr).tl[plane as usize]).cast::<ENTROPY_CONTEXT>();
        av1_get_entropy_contexts(plane_bsize, pd, ta_ptr, tl_ptr);
        arg.ta = ta_ptr;
        arg.tl = tl_ptr;
        let chroma_tx_size = if plane != 0 {
            av1_get_max_uv_txsize((*mbmi).bsize, ss_x, ss_y)
        } else {
            TX_4X4 as TX_SIZE
        };
        let spec = core_impl::EncodeInterPlaneSpec {
            plane,
            plane_bsize,
            max_blocks_high: max_block_high(xd, plane_bsize, plane),
            max_blocks_wide: max_block_wide(xd, plane_bsize, plane),
            chroma_tx_size,
            inter_tx_size: &(*mbmi).inter_tx_size,
        };
        let arg_ptr = &raw mut arg;
        core_impl::walk_encode_sb_plane(
            &spec,
            ss_x,
            ss_y,
            max_tx_size,
            |block, blk_row, blk_col, tx_size| {
                encode_block(
                    plane,
                    block,
                    blk_row,
                    blk_col,
                    plane_bsize,
                    tx_size,
                    arg_ptr,
                    dry_run,
                );
            },
        );
    }
}

// SAFETY: caller guarantees `arg` points to a valid `encode_b_args` for intra
// block encoding and entropy-context updates on `(plane, block, blk_row, blk_col)`.
unsafe extern "C-unwind" fn encode_block_intra_and_set_context(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args = arg.cast::<encode_b_args>();
    let cpi = (*args).cpi;
    let cm = &raw const (*cpi).common;
    let x = (*args).x;
    let xd = &raw mut (*x).e_mbd;
    let p = &raw mut (*x).plane[plane as usize];
    let pd = &raw mut (*xd).plane[plane as usize];
    let dqcoeff = (*p).dqcoeff.offset((block << 4) as isize);
    let plane_type = get_plane_type(plane);
    let eob = (*p).eobs.offset(block as isize);
    let dst_stride = (*pd).dst.stride;
    let dst = (*pd)
        .dst
        .buf
        .offset(((blk_row * dst_stride + blk_col) << MI_SIZE_LOG2) as isize);

    av1_predict_intra_block_facade(cm, xd, plane, blk_col, blk_row, tx_size);
    let mut tx_type = DCT_DCT as TX_TYPE;
    if (*(*(*xd).mi)).skip_txfm != 0 {
        *eob = 0;
        *(*p).txb_entropy_ctx.offset(block as isize) = 0;
    } else {
        let a = (*args).ta.offset(blk_col as isize);
        let l = (*args).tl.offset(blk_row as isize);
        tx_type = av1_get_tx_type(
            xd,
            plane_type,
            blk_row,
            blk_col,
            tx_size,
            i32::from((*cm).features.reduced_tx_set_used),
        );
        let primary_tx_type = if is_stat_generation_stage(cpi) != 0 {
            DCT_DCT as TX_TYPE
        } else {
            tx_type
        };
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
        let mut txfm_param = txfm_param {
            tx_type: 0,
            tx_size: 0,
            lossless: 0,
            bd: 0,
            is_hbd: 0,
            tx_set_type: 0,
            eob: 0,
        };
        let mut quant_param = MaybeUninit::<QUANT_PARAM>::uninit();
        let use_trellis = core_impl::is_trellis_used((*args).enable_optimize_b, (*args).dry_run);
        let quant_idx = core_impl::select_quant_idx(use_trellis);
        av1_setup_xform(cm, x, tx_size, tx_type, &raw mut txfm_param);
        av1_setup_quant(
            tx_size,
            use_trellis,
            quant_idx,
            (*cpi).oxcf.q_cfg.quant_b_adapt,
            quant_param.as_mut_ptr(),
        );
        av1_setup_qmatrix(
            &raw const (*cm).quant_params,
            xd,
            plane,
            tx_size,
            tx_type,
            quant_param.as_mut_ptr(),
        );
        av1_xform_quant(
            x,
            plane,
            block,
            blk_row,
            blk_col,
            plane_bsize,
            &raw mut txfm_param,
            quant_param.as_ptr(),
        );
        if use_trellis != 0 {
            let mut txb_ctx = txb_ctx {
                txb_skip_ctx: 0,
                dc_sign_ctx: 0,
            };
            let mut dummy_rate_cost = 0i32;
            get_txb_ctx(plane_bsize, tx_size, plane, a, l, &raw mut txb_ctx);
            av1_optimize_b(
                cpi,
                x,
                plane,
                block,
                tx_size,
                tx_type,
                &raw const txb_ctx,
                &raw mut dummy_rate_cost,
            );
        }
    }
    let eob_val = *eob;
    if eob_val != 0 {
        av1_inverse_transform_block(
            xd,
            dqcoeff,
            plane,
            tx_type,
            tx_size,
            dst,
            dst_stride,
            i32::from(eob_val),
            i32::from((*cm).features.reduced_tx_set_used),
        );
    }
    if eob_val == 0 && plane == 0 {
        update_txk_array(xd, blk_row, blk_col, tx_size, DCT_DCT as TX_TYPE);
    }
    if plane == AOM_PLANE_Y && (*xd).cfl.store_y != 0 {
        cfl_store_tx(xd, blk_row, blk_col, tx_size, plane_bsize);
    }
    let a = (*args).ta.offset(blk_col as isize);
    let l = (*args).tl.offset(blk_row as isize);
    av1_set_txb_context(x, plane, block, tx_size, a, l);
}

// SAFETY: caller guarantees `cpi` and `x` point to valid encoder/macroblock state
// for intra block encoding on `plane` for `bsize`.
pub unsafe extern "C-unwind" fn av1_encode_intra_block_plane(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    plane: i32,
    dry_run: RUN_TYPE,
    enable_optimize_b: TRELLIS_OPT_TYPE,
) {
    c_assert!(
        bsize < BLOCK_SIZES_ALL,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/encodemb.c",
        928,
        c"av1_encode_intra_block_plane"
    );
    let xd = &raw const (*x).e_mbd;
    if plane != 0 && !(*xd).is_chroma_ref {
        return;
    }
    let pd = &raw const (*xd).plane[plane as usize];
    let mut ta = [0 as ENTROPY_CONTEXT; 32];
    let mut tl = [0 as ENTROPY_CONTEXT; 32];
    let (ta_ptr, tl_ptr) = (ta.as_mut_ptr(), tl.as_mut_ptr());
    let mut arg = encode_b_args {
        cpi,
        x,
        ctx: core::ptr::null_mut(),
        ta: ta_ptr,
        tl: tl_ptr,
        dry_run,
        enable_optimize_b,
    };
    let plane_bsize = get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y);
    if enable_optimize_b != 0 {
        av1_get_entropy_contexts(plane_bsize, pd, ta_ptr, tl_ptr);
    }
    av1_foreach_transformed_block_in_plane(
        xd,
        plane_bsize,
        plane,
        Some(encode_block_intra_and_set_context),
        (&raw mut arg).cast::<core::ffi::c_void>(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trellis_and_dropout_helpers() {
        assert_eq!(
            core_impl::is_trellis_used(
                FULL_TRELLIS_OPT as TRELLIS_OPT_TYPE,
                OUTPUT_ENABLED as RUN_TYPE
            ),
            1
        );
        assert_eq!(
            core_impl::is_trellis_used(
                NO_TRELLIS_OPT as TRELLIS_OPT_TYPE,
                OUTPUT_ENABLED as RUN_TYPE
            ),
            0
        );
        assert_eq!(
            core_impl::is_trellis_used(
                FINAL_PASS_TRELLIS_OPT as TRELLIS_OPT_TYPE,
                DRY_RUN_NORMAL as RUN_TYPE
            ),
            0
        );
        assert_eq!(
            core_impl::is_trellis_used(
                FINAL_PASS_TRELLIS_OPT as TRELLIS_OPT_TYPE,
                OUTPUT_ENABLED as RUN_TYPE
            ),
            1
        );
        assert_eq!(core_impl::select_quant_idx(1), AV1_XFORM_QUANT_FP as i32);
        assert_eq!(core_impl::select_quant_idx(0), AV1_XFORM_QUANT_B as i32);

        assert!(core_impl::dropout_qcoeff_params(TX_8X8 as TX_SIZE, 10).is_none());
        assert!(core_impl::dropout_qcoeff_params(TX_8X8 as TX_SIZE, 200).is_none());
        assert!(core_impl::dropout_qcoeff_params(TX_8X8 as TX_SIZE, 64).is_some());

        // Dropout zeroes an isolated small coefficient surrounded by zero runs.
        let scan: [i16; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        let mut qcoeff: [tran_low_t; 16] = [10, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mut dqcoeff: [tran_low_t; 16] = [100, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let new_eob = core_impl::dropout_qcoeff_num(&mut qcoeff, &mut dqcoeff, &scan, 5, 16, 2, 2);
        assert_eq!(new_eob, 1);
        assert_eq!(qcoeff[4], 0);
        assert_eq!(dqcoeff[4], 0);
    }

    #[test]
    fn fill_residue_outside_frame_rows_handles_2d_idtx_and_1d() {
        // 4x4 block with 2x2 visible top-left region containing [-5, -5; -3, -3] -> avg = -4
        let mut r0 = [-5i16, -5, 99, 99];
        let mut r1 = [-3i16, -3, 99, 99];
        let mut r2 = [99i16, 99, 99, 99];
        let mut r3 = [99i16, 99, 99, 99];
        {
            let mut rows: [&mut [i16]; 4] = [&mut r0, &mut r1, &mut r2, &mut r3];
            core_impl::fill_residue_outside_frame_rows(&mut rows, 4, 4, 2, 2, DCT_DCT as TX_TYPE);
        }
        assert_eq!(r0, [-5, -5, -4, -4]);
        assert_eq!(r1, [-3, -3, -4, -4]);
        assert_eq!(r2, [-4, -4, -4, -4]);
        assert_eq!(r3, [-4, -4, -4, -4]);

        // IDTX fills outside with 0.
        let mut i0 = [10i16, 20, 99, 99];
        let mut i1 = [30i16, 40, 99, 99];
        let mut i2 = [99i16; 4];
        let mut i3 = [99i16; 4];
        {
            let mut rows: [&mut [i16]; 4] = [&mut i0, &mut i1, &mut i2, &mut i3];
            core_impl::fill_residue_outside_frame_rows(&mut rows, 4, 4, 2, 2, IDTX as TX_TYPE);
        }
        assert_eq!(i0, [10, 20, 0, 0]);
        assert_eq!(i2, [0, 0, 0, 0]);

        // V_DCT (htx == IDTX_1D) fills below with column averages and right with 0.
        let mut v0 = [10i16, 20, 99, 99];
        let mut v1 = [30i16, 40, 99, 99];
        let mut v2 = [99i16; 4];
        let mut v3 = [99i16; 4];
        {
            let mut rows: [&mut [i16]; 4] = [&mut v0, &mut v1, &mut v2, &mut v3];
            core_impl::fill_residue_outside_frame_rows(&mut rows, 4, 4, 2, 2, V_DCT as TX_TYPE);
        }
        assert_eq!(v0, [10, 20, 0, 0]);
        assert_eq!(v2, [20, 30, 0, 0]);
    }

    #[test]
    fn xform_dc_only_and_block_walkers() {
        let mut coeff = [MaybeUninit::<tran_low_t>::uninit(); 16];
        core_impl::xform_dc_only(&mut coeff, TX_4X4 as TX_SIZE, 1 << 12);
        // SAFETY: `xform_dc_only` initializes every element in `coeff`.
        unsafe {
            assert!(coeff[0].assume_init() > 0);
            for slot in &coeff[1..] {
                assert_eq!(slot.assume_init(), 0);
            }
        }

        let mut visited = Vec::new();
        core_impl::walk_transformed_blocks_in_plane(
            BLOCK_8X8 as BLOCK_SIZE,
            TX_4X4 as TX_SIZE,
            0,
            0,
            2,
            2,
            |blk, r, c, txs| visited.push((blk, r, c, txs)),
        );
        assert_eq!(visited.len(), 4);
    }
}
