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
    av1_get_max_eob, av1_get_max_uv_txsize, av1_get_tx_size, av1_get_tx_type, get_bit_depth_info,
    get_plane_block_size, get_plane_type, get_vartx_max_txsize, is_cur_buf_hbd, is_inter_block,
    update_txk_array,
};
use crate::av1::common::cfl::cfl_store_tx;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, tx_size_high_unit, tx_size_wide_unit,
};
use crate::av1::common::quant_common::{av1_get_iqmatrix, av1_get_qmatrix};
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
use crate::av1::encoder::rdopt_utils::get_visible_dimensions;
use crate::av1::encoder::txb_rdopt::optimize_b_below;
use crate::av1::encoder::types::*;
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
        av1_get_ext_tx_set_type, av1_get_txb_size_index, get_plane_block_size, get_plane_type,
    };
    use crate::av1::common::common_data::{
        block_size_wide, htx_tab, mi_size_high, mi_size_wide, sub_tx_size_map, tx_size_high,
        tx_size_high_unit, tx_size_wide, tx_size_wide_unit, txsize_to_bsize, vtx_tab,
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

    #[inline(always)]
    pub(crate) fn fill_entropy_ctx(dst: &mut [MaybeUninit<ENTROPY_CONTEXT>], ctx: ENTROPY_CONTEXT) {
        dst.fill(MaybeUninit::new(ctx));
    }

    #[inline(always)]
    pub(crate) fn assert_subtract_block_dims(rows: i32, cols: i32) {
        c_assert!(
            rows >= 4 && cols >= 4,
            c"rows >= 4 && cols >= 4",
            c"upstream/aom/av1/encoder/encodemb.c",
            149,
            c"av1_subtract_block"
        );
    }

    #[inline(always)]
    pub(crate) fn assert_bsize_valid(bsize: BLOCK_SIZE, line: u32, func: &'static core::ffi::CStr) {
        c_assert!(
            bsize < BLOCK_SIZES_ALL,
            if line == 199 || line == 788 {
                c"plane_bsize < BLOCK_SIZES_ALL"
            } else {
                c"bsize < BLOCK_SIZES_ALL"
            },
            c"upstream/aom/av1/encoder/encodemb.c",
            line,
            func
        );
    }

    #[inline(always)]
    pub(crate) fn subtract_txb_layout(
        plane_bsize: BLOCK_SIZE,
        blk_row: i32,
        blk_col: i32,
        tx_size: TX_SIZE,
        src_stride: i32,
        dst_stride: i32,
    ) -> (i32, i32, i32, isize, isize, isize) {
        let diff_stride = i32::from(block_size_wide[plane_bsize as usize]);
        (
            tx_size_high[tx_size as usize],
            tx_size_wide[tx_size as usize],
            diff_stride,
            ((blk_row * diff_stride + blk_col) << MI_SIZE_LOG2) as isize,
            ((blk_row * src_stride + blk_col) << MI_SIZE_LOG2) as isize,
            ((blk_row * dst_stride + blk_col) << MI_SIZE_LOG2) as isize,
        )
    }

    #[inline(always)]
    pub(crate) fn should_dropout_qcoeff(
        eob_in: usize,
        max_eob: usize,
        before: i32,
        after: i32,
    ) -> bool {
        eob_in != 0 && (eob_in as i32) > before && (max_eob as i32) > before + after
    }

    #[inline(always)]
    pub(crate) fn build_xform_param(
        tx_type: TX_TYPE,
        tx_size: TX_SIZE,
        lossless: i32,
        is_inter: i32,
        reduced_tx_set_used: i32,
        bd: i32,
        is_hbd: i32,
    ) -> TxfmParam {
        TxfmParam {
            tx_type,
            tx_size,
            lossless,
            bd,
            is_hbd,
            tx_set_type: av1_get_ext_tx_set_type(tx_size, is_inter, reduced_tx_set_used),
            eob: 0,
        }
    }

    #[inline(always)]
    pub(crate) fn block_plane_offset(blk_row: i32, blk_col: i32, stride: i32) -> isize {
        ((blk_row * stride + blk_col) << MI_SIZE_LOG2) as isize
    }

    #[inline]
    pub(super) fn encode_sby_pass1_safe(e: &mut super::env::MbEnv, bsize: BLOCK_SIZE) {
        e.subtract_plane_y(bsize);
        let meta = e.plane_walk_meta(0, bsize);
        if bsize == crate::av1::common::common_data::txsize_to_bsize[meta.tx_size as usize] {
            e.encode_block_pass1_txb(0, 0, 0, bsize, meta.tx_size);
        } else {
            walk_transformed_blocks_in_plane(
                bsize,
                meta.tx_size,
                meta.ss_x,
                meta.ss_y,
                meta.max_wide,
                meta.max_high,
                |blk, r, c, txs| e.encode_block_pass1_txb(blk, r, c, bsize, txs),
            );
        }
    }

    #[inline]
    pub(super) fn encode_sb_safe(e: &mut super::env::MbEnv, bsize: BLOCK_SIZE, dry_run: RUN_TYPE) {
        assert_bsize_valid(bsize, 762, c"av1_encode_sb");
        let Some(sb) = e.begin_encode_sb() else {
            return;
        };
        for plane in 0..sb.num_planes {
            if plane != 0 && !sb.is_chroma_ref {
                break;
            }
            let pm = e.sb_plane_meta(plane, bsize);
            assert_bsize_valid(pm.plane_bsize, 788, c"av1_encode_sb");
            let mut ta = [0 as ENTROPY_CONTEXT; 32];
            let mut tl = [0 as ENTROPY_CONTEXT; 32];
            e.get_entropy_ctx(plane, pm.plane_bsize, &mut ta, &mut tl);
            let spec = EncodeInterPlaneSpec {
                plane,
                plane_bsize: pm.plane_bsize,
                max_blocks_high: pm.max_high,
                max_blocks_wide: pm.max_wide,
                chroma_tx_size: pm.chroma_tx_size,
                inter_tx_size: &pm.inter_tx_size,
            };
            walk_encode_sb_plane(&spec, pm.ss_x, pm.ss_y, pm.max_tx_size, |blk, r, c, txs| {
                let tx_type = if !sb.skip_mode {
                    let use_trellis = is_trellis_used(sb.enable_optimize_b, dry_run);
                    let quant_idx = select_quant_idx(use_trellis);
                    e.xform_quant_txb(
                        plane,
                        blk,
                        r,
                        c,
                        pm.plane_bsize,
                        txs,
                        use_trellis,
                        quant_idx,
                        false,
                        &mut ta,
                        &mut tl,
                    )
                } else {
                    e.clear_block_eob(plane, blk);
                    DCT_DCT as TX_TYPE
                };
                let eob = e.set_txb_ctx_and_read_eob(plane, blk, r, c, txs, &mut ta, &mut tl);
                if eob != 0 {
                    e.inv_txfm_and_clear_skip(plane, blk, r, c, txs, tx_type, eob, true);
                } else {
                    e.on_zero_eob(plane, r, c, txs, true);
                }
            });
        }
    }

    #[inline]
    pub(super) fn encode_intra_block_plane_safe(
        e: &mut super::env::MbEnv,
        bsize: BLOCK_SIZE,
        plane: i32,
        dry_run: RUN_TYPE,
        enable_optimize_b: TRELLIS_OPT_TYPE,
    ) {
        assert_bsize_valid(bsize, 928, c"av1_encode_intra_block_plane");
        let Some(meta) = e.intra_plane_meta(plane, bsize) else {
            return;
        };
        let mut ta = [0 as ENTROPY_CONTEXT; 32];
        let mut tl = [0 as ENTROPY_CONTEXT; 32];
        if enable_optimize_b != 0 {
            e.get_entropy_ctx(plane, meta.plane_bsize, &mut ta, &mut tl);
        }
        let mut visit = |blk: i32, r: i32, c: i32, txs: TX_SIZE| {
            let (skip_txfm, store_cfl_y) = e.predict_intra_txb(plane, r, c, txs);
            let tx_type = if skip_txfm {
                e.clear_block_eob(plane, blk);
                DCT_DCT as TX_TYPE
            } else {
                let use_trellis = is_trellis_used(enable_optimize_b, dry_run);
                let quant_idx = select_quant_idx(use_trellis);
                e.xform_quant_txb(
                    plane,
                    blk,
                    r,
                    c,
                    meta.plane_bsize,
                    txs,
                    use_trellis,
                    quant_idx,
                    true,
                    &mut ta,
                    &mut tl,
                )
            };
            let eob = e.read_block_eob(plane, blk);
            if eob != 0 {
                e.inv_txfm_and_clear_skip(plane, blk, r, c, txs, tx_type, eob, false);
            } else if plane == 0 {
                e.on_zero_eob(plane, r, c, txs, false);
            }
            if plane == AOM_PLANE_Y && store_cfl_y {
                e.store_cfl(r, c, txs, meta.plane_bsize);
            }
            let _ = e.set_txb_ctx_and_read_eob(plane, blk, r, c, txs, &mut ta, &mut tl);
        };
        if meta.plane_bsize
            == crate::av1::common::common_data::txsize_to_bsize[meta.tx_size as usize]
        {
            visit(0, 0, 0, meta.tx_size);
        } else {
            walk_transformed_blocks_in_plane(
                meta.plane_bsize,
                meta.tx_size,
                meta.ss_x,
                meta.ss_y,
                meta.max_wide,
                meta.max_high,
                visit,
            );
        }
    }
}

mod env {
    use core::mem::MaybeUninit;

    use super::*;
    use crate::av1::common::common_data::{mi_size_high, mi_size_wide};

    #[cold]
    #[inline(never)]
    fn invalid_mb_arg(msg: &'static str) -> ! {
        panic!("{msg}");
    }

    #[inline(always)]
    fn compute_plane_bounds(
        bsize: BLOCK_SIZE,
        ss: [(i32, i32); 3],
    ) -> ([BLOCK_SIZE; 3], [u16; 3], [u8; 3], [u8; 3]) {
        let mut pbs = [BLOCK_4X4; 3];
        let mut eob_lens = [0u16; 3];
        let mut mh = [0u8; 3];
        let mut mw = [0u8; 3];
        if (bsize as usize) < BLOCK_SIZES_ALL as usize {
            let p0 = if ss[0] == (0, 0) {
                bsize
            } else {
                get_plane_block_size(bsize, ss[0].0, ss[0].1)
            };
            let p1 = if ss[1] == ss[0] {
                p0
            } else {
                get_plane_block_size(bsize, ss[1].0, ss[1].1)
            };
            let p2 = if ss[2] == ss[1] {
                p1
            } else {
                get_plane_block_size(bsize, ss[2].0, ss[2].1)
            };
            pbs = [p0, p1, p2];
            for p in 0..3 {
                let pb = pbs[p];
                if (pb as usize) < BLOCK_SIZES_ALL as usize {
                    let w = mi_size_wide[pb as usize];
                    let h = mi_size_high[pb as usize];
                    mh[p] = h;
                    mw[p] = w;
                    eob_lens[p] = u16::from(h) * u16::from(w);
                }
            }
        }
        (pbs, eob_lens, mh, mw)
    }

    const OP_SUBTRACT_Y: u8 = 0;
    const OP_WALK_META: u8 = 1;
    const OP_ENCODE_PASS1: u8 = 2;
    const OP_BEGIN_SB: u8 = 3;
    const OP_SB_PLANE_META: u8 = 4;
    const OP_GET_ECTX: u8 = 5;
    const OP_XFORM_QUANT: u8 = 6;
    const OP_CLEAR_EOB: u8 = 7;
    const OP_READ_EOB: u8 = 8;
    const OP_SET_TXB_CTX_READ_EOB: u8 = 9;
    const OP_INV_TXFM: u8 = 10;
    const OP_ON_ZERO_EOB: u8 = 11;
    const OP_PREDICT_INTRA: u8 = 12;
    const OP_STORE_CFL: u8 = 13;

    #[derive(Clone, Copy)]
    pub(super) struct WalkMeta {
        pub(super) plane_bsize: BLOCK_SIZE,
        pub(super) tx_size: TX_SIZE,
        pub(super) ss_x: i32,
        pub(super) ss_y: i32,
        pub(super) max_wide: i32,
        pub(super) max_high: i32,
    }

    #[derive(Clone, Copy)]
    pub(super) struct SbMeta {
        pub(super) num_planes: i32,
        pub(super) is_chroma_ref: bool,
        pub(super) skip_mode: bool,
        pub(super) enable_optimize_b: TRELLIS_OPT_TYPE,
    }

    #[derive(Clone, Copy)]
    pub(super) struct SbPlaneMeta {
        pub(super) plane_bsize: BLOCK_SIZE,
        pub(super) ss_x: i32,
        pub(super) ss_y: i32,
        pub(super) max_tx_size: TX_SIZE,
        pub(super) max_wide: i32,
        pub(super) max_high: i32,
        pub(super) chroma_tx_size: TX_SIZE,
        pub(super) inter_tx_size: [u8; 16],
    }

    pub(super) struct MbEnv {
        cpi: *const AV1_COMP,
        x: *mut MACROBLOCK,
        eob_lens: [u16; 3],
        plane_bsize: [BLOCK_SIZE; 3],
        plane_mi_h: [u8; 3],
        plane_mi_w: [u8; 3],
        bsize: BLOCK_SIZE,
    }

    #[derive(Clone, Copy)]
    struct XformArgs {
        pl: i32,
        blk: i32,
        r: i32,
        c: i32,
        pb: BLOCK_SIZE,
        txs: TX_SIZE,
        ut: i32,
        qi: i32,
        intra: bool,
    }

    enum Op<'a> {
        SubtractPlaneY(BLOCK_SIZE),
        WalkMeta(i32, BLOCK_SIZE, bool),
        EncodePass1(i32, i32, i32, BLOCK_SIZE, TX_SIZE),
        BeginSb,
        SbPlaneMeta(i32, BLOCK_SIZE),
        GetEntropyCtx(
            i32,
            BLOCK_SIZE,
            &'a mut [ENTROPY_CONTEXT; 32],
            &'a mut [ENTROPY_CONTEXT; 32],
        ),
        XformQuantTxb(
            XformArgs,
            &'a [ENTROPY_CONTEXT; 32],
            &'a [ENTROPY_CONTEXT; 32],
        ),
        ClearEob(i32, i32),
        ReadEob(i32, i32),
        SetTxbCtxReadEob(
            i32,
            i32,
            i32,
            i32,
            TX_SIZE,
            &'a mut [ENTROPY_CONTEXT; 32],
            &'a mut [ENTROPY_CONTEXT; 32],
        ),
        InvTxfm(i32, i32, i32, i32, TX_SIZE, TX_TYPE, u16, bool),
        OnZeroEob(i32, i32, i32, TX_SIZE, bool),
        PredictIntra(i32, i32, i32, TX_SIZE),
        StoreCfl(i32, i32, TX_SIZE, BLOCK_SIZE),
    }

    enum Res {
        Unit,
        U16(u16),
        TxType(TX_TYPE),
        BoolPair(bool, bool),
        Walk(Option<(BLOCK_SIZE, TX_SIZE, i32, i32, i32, i32)>),
        Sb(Option<(i32, bool, bool, TRELLIS_OPT_TYPE)>),
        SbPlane((BLOCK_SIZE, i32, i32, TX_SIZE, i32, i32, TX_SIZE, [u8; 16])),
    }

    // Invariant: `cpi` and `x` satisfy `MbEnv::new`; all `cpi`/`common` accesses
    // use disjoint leaf-field raw projections (never whole-struct `&*cpi`/`&*cm`/
    // `&mut *x`/`&mut *xd`), and every safe method validates plane, block-size
    // (`bsize` / `plane_bsize[plane]`), block-span (`blk + tx_w * tx_h <= eob_lens[plane]`),
    // `(r, c) + tx_size` (against `(plane_mi_h[plane], plane_mi_w[plane])` and
    // the 32-entry context arrays), and `tx_size` before dereferencing.
    impl MbEnv {
        // SAFETY: caller guarantees `cpi` is valid for concurrent read-only
        // field access across tile workers and `x` is a valid thread-local
        // `MACROBLOCK` whose per-plane `eobs`/`txb_entropy_ctx` buffers hold at
        // least `mi_size_wide[plane_bsize] * mi_size_high[plane_bsize]` entries
        // and whose transform/prediction buffers cover `bsize`.
        #[inline]
        pub(super) unsafe fn new(
            cpi: *const AV1_COMP,
            x: *mut MACROBLOCK,
            bsize: BLOCK_SIZE,
        ) -> Self {
            let (plane_bsize, eob_lens, plane_mi_h, plane_mi_w) = if !cpi.is_null() && !x.is_null()
            {
                let ss = core::array::from_fn(|p| {
                    let pd = &raw const (*x).e_mbd.plane[p];
                    (
                        (&raw const (*pd).subsampling_x).read(),
                        (&raw const (*pd).subsampling_y).read(),
                    )
                });
                compute_plane_bounds(bsize, ss)
            } else {
                ([BLOCK_4X4; 3], [0; 3], [0; 3], [0; 3])
            };
            Self {
                cpi,
                x,
                bsize,
                plane_bsize,
                eob_lens,
                plane_mi_h,
                plane_mi_w,
            }
        }

        #[inline]
        fn exec<const TAG: u8>(&mut self, op: Op<'_>) -> Res {
            exec_op::<TAG>(self, op)
        }

        #[inline]
        pub(super) fn subtract_plane_y(&mut self, bsize: BLOCK_SIZE) {
            let _ = self.exec::<OP_SUBTRACT_Y>(Op::SubtractPlaneY(bsize));
        }
        #[inline]
        pub(super) fn plane_walk_meta(&mut self, plane: i32, bsize: BLOCK_SIZE) -> WalkMeta {
            let Res::Walk(Some((pb, ts, sx, sy, mw, mh))) =
                self.exec::<OP_WALK_META>(Op::WalkMeta(plane, bsize, false))
            else {
                unreachable!()
            };
            WalkMeta {
                plane_bsize: pb,
                tx_size: ts,
                ss_x: sx,
                ss_y: sy,
                max_wide: mw,
                max_high: mh,
            }
        }
        #[inline]
        pub(super) fn intra_plane_meta(
            &mut self,
            plane: i32,
            bsize: BLOCK_SIZE,
        ) -> Option<WalkMeta> {
            match self.exec::<OP_WALK_META>(Op::WalkMeta(plane, bsize, true)) {
                Res::Walk(Some((pb, ts, sx, sy, mw, mh))) => Some(WalkMeta {
                    plane_bsize: pb,
                    tx_size: ts,
                    ss_x: sx,
                    ss_y: sy,
                    max_wide: mw,
                    max_high: mh,
                }),
                Res::Walk(None) => None,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn encode_block_pass1_txb(
            &mut self,
            blk: i32,
            r: i32,
            c: i32,
            pb: BLOCK_SIZE,
            txs: TX_SIZE,
        ) {
            let _ = self.exec::<OP_ENCODE_PASS1>(Op::EncodePass1(blk, r, c, pb, txs));
        }
        #[inline]
        pub(super) fn begin_encode_sb(&mut self) -> Option<SbMeta> {
            match self.exec::<OP_BEGIN_SB>(Op::BeginSb) {
                Res::Sb(Some((np, cr, sm, ob))) => Some(SbMeta {
                    num_planes: np,
                    is_chroma_ref: cr,
                    skip_mode: sm,
                    enable_optimize_b: ob,
                }),
                Res::Sb(None) => None,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn sb_plane_meta(&mut self, plane: i32, bsize: BLOCK_SIZE) -> SbPlaneMeta {
            let Res::SbPlane((pb, sx, sy, mt, mw, mh, ct, it)) =
                self.exec::<OP_SB_PLANE_META>(Op::SbPlaneMeta(plane, bsize))
            else {
                unreachable!()
            };
            SbPlaneMeta {
                plane_bsize: pb,
                ss_x: sx,
                ss_y: sy,
                max_tx_size: mt,
                max_wide: mw,
                max_high: mh,
                chroma_tx_size: ct,
                inter_tx_size: it,
            }
        }
        #[inline]
        pub(super) fn get_entropy_ctx(
            &mut self,
            plane: i32,
            pb: BLOCK_SIZE,
            ta: &mut [ENTROPY_CONTEXT; 32],
            tl: &mut [ENTROPY_CONTEXT; 32],
        ) {
            let _ = self.exec::<OP_GET_ECTX>(Op::GetEntropyCtx(plane, pb, ta, tl));
        }
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) fn xform_quant_txb(
            &mut self,
            plane: i32,
            block: i32,
            r: i32,
            c: i32,
            plane_bsize: BLOCK_SIZE,
            tx_size: TX_SIZE,
            use_trellis: i32,
            quant_idx: i32,
            intra: bool,
            ta: &mut [ENTROPY_CONTEXT; 32],
            tl: &mut [ENTROPY_CONTEXT; 32],
        ) -> TX_TYPE {
            let a = XformArgs {
                pl: plane,
                blk: block,
                r,
                c,
                pb: plane_bsize,
                txs: tx_size,
                ut: use_trellis,
                qi: quant_idx,
                intra,
            };
            match self.exec::<OP_XFORM_QUANT>(Op::XformQuantTxb(a, ta, tl)) {
                Res::TxType(t) => t,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn clear_block_eob(&mut self, plane: i32, blk: i32) {
            let _ = self.exec::<OP_CLEAR_EOB>(Op::ClearEob(plane, blk));
        }
        #[inline]
        pub(super) fn read_block_eob(&mut self, plane: i32, blk: i32) -> u16 {
            match self.exec::<OP_READ_EOB>(Op::ReadEob(plane, blk)) {
                Res::U16(v) => v,
                _ => unreachable!(),
            }
        }
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) fn set_txb_ctx_and_read_eob(
            &mut self,
            plane: i32,
            blk: i32,
            r: i32,
            c: i32,
            txs: TX_SIZE,
            ta: &mut [ENTROPY_CONTEXT; 32],
            tl: &mut [ENTROPY_CONTEXT; 32],
        ) -> u16 {
            match self.exec::<OP_SET_TXB_CTX_READ_EOB>(Op::SetTxbCtxReadEob(
                plane, blk, r, c, txs, ta, tl,
            )) {
                Res::U16(v) => v,
                _ => unreachable!(),
            }
        }
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) fn inv_txfm_and_clear_skip(
            &mut self,
            plane: i32,
            blk: i32,
            r: i32,
            c: i32,
            txs: TX_SIZE,
            tx_type: TX_TYPE,
            eob: u16,
            clear_skip: bool,
        ) {
            let _ = self
                .exec::<OP_INV_TXFM>(Op::InvTxfm(plane, blk, r, c, txs, tx_type, eob, clear_skip));
        }
        #[inline]
        pub(super) fn on_zero_eob(
            &mut self,
            plane: i32,
            r: i32,
            c: i32,
            txs: TX_SIZE,
            mask_skip: bool,
        ) {
            let _ = self.exec::<OP_ON_ZERO_EOB>(Op::OnZeroEob(plane, r, c, txs, mask_skip));
        }
        #[inline]
        pub(super) fn predict_intra_txb(
            &mut self,
            plane: i32,
            r: i32,
            c: i32,
            txs: TX_SIZE,
        ) -> (bool, bool) {
            match self.exec::<OP_PREDICT_INTRA>(Op::PredictIntra(plane, r, c, txs)) {
                Res::BoolPair(a, b) => (a, b),
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn store_cfl(&mut self, r: i32, c: i32, txs: TX_SIZE, pb: BLOCK_SIZE) {
            let _ = self.exec::<OP_STORE_CFL>(Op::StoreCfl(r, c, txs, pb));
        }
    }

    #[inline]
    fn exec_op<const TAG: u8>(e: &MbEnv, op: Op<'_>) -> Res {
        use crate::av1::common::idct::av1_inverse_transform_block as inv_txfm;
        use crate::av1::common::reconintra::av1_predict_intra_block_facade as pred_intra;
        use crate::av1::encoder::rd::av1_get_entropy_contexts as get_ectx;
        use core_impl::{block_plane_offset as bpo, build_quant_param as mk_qp};
        let (cpi, x) = (e.cpi, e.x);
        if cpi.is_null() || x.is_null() {
            return match TAG {
                OP_BEGIN_SB => Res::Sb(None),
                OP_WALK_META => Res::Walk(None),
                OP_SB_PLANE_META => Res::SbPlane((
                    BLOCK_4X4,
                    0,
                    0,
                    TX_4X4 as TX_SIZE,
                    0,
                    0,
                    TX_4X4 as TX_SIZE,
                    [0; 16],
                )),
                OP_READ_EOB | OP_SET_TXB_CTX_READ_EOB => Res::U16(0),
                OP_PREDICT_INTRA => Res::BoolPair(false, false),
                OP_XFORM_QUANT => Res::TxType(DCT_DCT as TX_TYPE),
                _ => Res::Unit,
            };
        }
        let chk_pl = |pl: i32| {
            if (pl as u32) >= 3 {
                invalid_mb_arg("plane out of range 0..3");
            }
            pl as usize
        };
        let chk_bsize = |bs: BLOCK_SIZE| {
            if (bs as usize) >= BLOCK_SIZES_ALL as usize || bs != e.bsize {
                invalid_mb_arg("bsize mismatch");
            }
        };
        let chk_pb = |pl: usize, pb: BLOCK_SIZE| {
            if (pb as usize) >= BLOCK_SIZES_ALL as usize || pb != e.plane_bsize[pl] {
                invalid_mb_arg("plane_bsize mismatch");
            }
        };
        let chk_blk = |pl: usize, blk: i32| {
            if blk < 0 || (blk as usize) >= usize::from(e.eob_lens[pl]) {
                invalid_mb_arg("block index out of range");
            }
        };
        let chk_rc = |pl: usize, r: i32, c: i32, txs: TX_SIZE| -> (usize, usize) {
            if (txs as usize) >= TX_SIZES_ALL as usize {
                invalid_mb_arg("tx_size out of range");
            }
            let tw = i32::from(tx_size_wide_unit[txs as usize]);
            let th = i32::from(tx_size_high_unit[txs as usize]);
            let max_r = i32::from(e.plane_mi_h[pl]);
            let max_c = i32::from(e.plane_mi_w[pl]);
            if r < 0
                || c < 0
                || r.checked_add(th).is_none_or(|y| y > max_r || y > 32)
                || c.checked_add(tw).is_none_or(|x| x > max_c || x > 32)
            {
                invalid_mb_arg("tx coords out of plane bounds");
            }
            (tw as usize, th as usize)
        };
        let chk_span = |pl: usize, blk: i32, tw: usize, th: usize| {
            let need = tw.checked_mul(th);
            if blk < 0
                || need
                    .and_then(|n| (blk as usize).checked_add(n))
                    .is_none_or(|end| end > usize::from(e.eob_lens[pl]))
            {
                invalid_mb_arg("tx block span out of eob/coeff bounds");
            }
        };
        match (TAG, &op) {
            (OP_SUBTRACT_Y, Op::SubtractPlaneY(bs)) => chk_bsize(*bs),
            (OP_WALK_META, Op::WalkMeta(pl, bs, _))
            | (OP_SB_PLANE_META, Op::SbPlaneMeta(pl, bs)) => {
                let _ = chk_pl(*pl);
                chk_bsize(*bs);
            }
            (OP_GET_ECTX, Op::GetEntropyCtx(pl, pb, _, _)) => {
                let u = chk_pl(*pl);
                chk_pb(u, *pb);
            }
            (OP_ENCODE_PASS1, Op::EncodePass1(blk, r, c, pb, txs)) => {
                chk_pb(0, *pb);
                let (tw, th) = chk_rc(0, *r, *c, *txs);
                chk_span(0, *blk, tw, th);
            }
            (OP_BEGIN_SB, Op::BeginSb) => {}
            (OP_XFORM_QUANT, Op::XformQuantTxb(a, _, _)) => {
                let u = chk_pl(a.pl);
                chk_pb(u, a.pb);
                let (tw, th) = chk_rc(u, a.r, a.c, a.txs);
                chk_span(u, a.blk, tw, th);
            }
            (OP_CLEAR_EOB, Op::ClearEob(pl, blk)) | (OP_READ_EOB, Op::ReadEob(pl, blk)) => {
                let u = chk_pl(*pl);
                chk_blk(u, *blk);
            }
            (OP_SET_TXB_CTX_READ_EOB, Op::SetTxbCtxReadEob(pl, blk, r, c, txs, _, _))
            | (OP_INV_TXFM, Op::InvTxfm(pl, blk, r, c, txs, _, _, _)) => {
                let u = chk_pl(*pl);
                let (tw, th) = chk_rc(u, *r, *c, *txs);
                chk_span(u, *blk, tw, th);
            }
            (OP_ON_ZERO_EOB, Op::OnZeroEob(pl, r, c, txs, _))
            | (OP_PREDICT_INTRA, Op::PredictIntra(pl, r, c, txs)) => {
                let u = chk_pl(*pl);
                let _ = chk_rc(u, *r, *c, *txs);
            }
            (OP_STORE_CFL, Op::StoreCfl(r, c, txs, pb)) => {
                chk_pb(0, *pb);
                let (tw, th) = chk_rc(0, *r, *c, *txs);
                if e.plane_mi_w[0] > 8
                    || e.plane_mi_h[0] > 8
                    || (*r as usize) + th > 8
                    || (*c as usize) + tw > 8
                {
                    invalid_mb_arg("cfl store exceeds 32x32 CfL buffer");
                }
            }
            _ => unreachable!(),
        }
        // SAFETY: `cpi` and `x` are non-null and satisfy `MbEnv::new`; all plane,
        // `bsize`/`plane_bsize`, block-span (`blk + tx_w * tx_h <= eob_lens[pl]`),
        // coordinate, transform-width, and context-array bounds were verified
        // above; all `cpi`/`common` reads use disjoint leaf-field raw projections.
        unsafe {
            let (cm, xd) = (&raw const (*cpi).common, &raw mut (*x).e_mbd);
            match (TAG, op) {
                (OP_SUBTRACT_Y, Op::SubtractPlaneY(bs)) => {
                    av1_subtract_plane(x, bs, 0, (&raw const (*cpi).do_border_pad).read());
                    Res::Unit
                }
                (OP_WALK_META, Op::WalkMeta(pl, bs, cc)) => {
                    if !(0..3).contains(&pl) || (cc && pl != 0 && !(*xd).is_chroma_ref) {
                        return Res::Walk(None);
                    }
                    let pd = &raw const (*xd).plane[pl as usize];
                    let (sx, sy) = ((*pd).subsampling_x, (*pd).subsampling_y);
                    let pb = if cc {
                        get_plane_block_size(bs, sx, sy)
                    } else {
                        bs
                    };
                    let (ts, mw, mh) = (
                        av1_get_tx_size(pl, xd),
                        max_block_wide(xd, pb, pl),
                        max_block_high(xd, pb, pl),
                    );
                    Res::Walk(Some((pb, ts, sx, sy, mw, mh)))
                }
                (OP_ENCODE_PASS1, Op::EncodePass1(blk, r, c, pb, txs)) => {
                    let (p, pd) = (&raw mut (*x).plane[0], &raw mut (*xd).plane[0]);
                    let mut tp = MaybeUninit::<TxfmParam>::uninit();
                    let mut qp = mk_qp(
                        txs,
                        0,
                        1,
                        (&raw const (*cpi).oxcf.q_cfg.quant_b_adapt).read(),
                    );
                    av1_setup_xform(cm, x, txs, 0, tp.as_mut_ptr());
                    av1_setup_qmatrix(&raw const (*cm).quant_params, xd, 0, txs, 0, &raw mut qp);
                    av1_xform_quant(x, 0, blk, r, c, pb, tp.as_mut_ptr(), &raw const qp);
                    let eob = i32::from(*(*p).eobs.offset(blk as isize));
                    if eob > 0 {
                        let (tp, st) = (tp.assume_init_mut(), (*pd).dst.stride);
                        tp.eob = eob;
                        let f = if tp.is_hbd != 0 {
                            *av1_highbd_inv_txfm_add
                        } else {
                            *av1_inv_txfm_add
                        };
                        let dq = (*p).dqcoeff.offset((blk << 4) as isize);
                        f.unwrap()(dq, (*pd).dst.buf.offset(bpo(r, c, st)), st, tp);
                    }
                    Res::Unit
                }
                (OP_BEGIN_SB, Op::BeginSb) => {
                    let m = (*xd).mi.read();
                    (*m).skip_txfm = 1;
                    if (*x).txfm_search_info.skip_txfm != 0 {
                        return Res::Sb(None);
                    }
                    let sg = ((*m).segment_id() as usize).min(MAX_SEGMENTS as usize - 1);
                    let ob = (&raw const (*cpi).optimize_seg_arr[sg]).read();
                    Res::Sb(Some((
                        av1_num_planes(cm),
                        (*xd).is_chroma_ref,
                        (*m).skip_mode() != 0,
                        ob,
                    )))
                }
                (OP_SB_PLANE_META, Op::SbPlaneMeta(pl, bs)) => {
                    let (m, pd) = ((*xd).mi.read(), &raw const (*xd).plane[pl as usize]);
                    let (sx, sy) = ((*pd).subsampling_x, (*pd).subsampling_y);
                    let pb = get_plane_block_size(bs, sx, sy);
                    let cts = if pl != 0 {
                        av1_get_max_uv_txsize((*m).bsize, sx, sy)
                    } else {
                        0
                    };
                    let mt = get_vartx_max_txsize(xd, pb, pl) as TX_SIZE;
                    let (mw, mh) = (max_block_wide(xd, pb, pl), max_block_high(xd, pb, pl));
                    Res::SbPlane((pb, sx, sy, mt, mw, mh, cts, (*m).inter_tx_size))
                }
                (OP_GET_ECTX, Op::GetEntropyCtx(pl, pb, ta, tl)) => {
                    let pd = &raw const (*xd).plane[pl as usize];
                    get_ectx(pb, pd, ta.as_mut_ptr(), tl.as_mut_ptr());
                    Res::Unit
                }
                (OP_XFORM_QUANT, Op::XformQuantTxb(a, ta, tl)) => {
                    let red = i32::from((&raw const (*cm).features.reduced_tx_set_used).read());
                    let pt = if a.intra {
                        get_plane_type(a.pl)
                    } else {
                        (*xd).plane[a.pl as usize].plane_type
                    };
                    let tt = av1_get_tx_type(xd, pt, a.r, a.c, a.txs, red);
                    let stt = if a.intra && is_stat_generation_stage(cpi) != 0 {
                        0
                    } else {
                        tt
                    };
                    let pad = (&raw const (*cpi).do_border_pad).read();
                    av1_subtract_txb(x, a.pl, a.pb, a.c, a.r, a.txs, stt, pad);
                    let qba = (&raw const (*cpi).oxcf.q_cfg.quant_b_adapt).read();
                    let (mut tp, mut qp) = (
                        MaybeUninit::<TxfmParam>::uninit(),
                        mk_qp(a.txs, a.ut, a.qi, qba),
                    );
                    av1_setup_xform(cm, x, a.txs, tt, tp.as_mut_ptr());
                    av1_setup_qmatrix(
                        &raw const (*cm).quant_params,
                        xd,
                        a.pl,
                        a.txs,
                        tt,
                        &raw mut qp,
                    );
                    av1_xform_quant(
                        x,
                        a.pl,
                        a.blk,
                        a.r,
                        a.c,
                        a.pb,
                        tp.as_mut_ptr(),
                        &raw const qp,
                    );
                    if a.ut != 0 {
                        let (mut tc, mut dum) = (core::mem::zeroed::<txb_ctx>(), 0i32);
                        let (ap, lp) =
                            (ta.as_ptr().add(a.c as usize), tl.as_ptr().add(a.r as usize));
                        get_txb_ctx(a.pb, a.txs, a.pl, ap, lp, &raw mut tc);
                        av1_optimize_b(cpi, x, a.pl, a.blk, a.txs, tt, &raw const tc, &raw mut dum);
                    }
                    Res::TxType(tt)
                }
                (OP_CLEAR_EOB, Op::ClearEob(pl, blk)) => {
                    let p = &raw mut (*x).plane[pl as usize];
                    if !(*p).eobs.is_null() && !(*p).txb_entropy_ctx.is_null() {
                        *(*p).eobs.add(blk as usize) = 0;
                        *(*p).txb_entropy_ctx.add(blk as usize) = 0;
                    }
                    Res::Unit
                }
                (OP_READ_EOB, Op::ReadEob(pl, blk)) => {
                    let ep = (*x).plane[pl as usize].eobs;
                    Res::U16(if !ep.is_null() {
                        *ep.add(blk as usize)
                    } else {
                        0
                    })
                }
                (OP_SET_TXB_CTX_READ_EOB, Op::SetTxbCtxReadEob(pl, blk, r, c, txs, ta, tl)) => {
                    let (ap, lp) = (
                        ta.as_mut_ptr().add(c as usize),
                        tl.as_mut_ptr().add(r as usize),
                    );
                    av1_set_txb_context(x, pl, blk, txs, ap, lp);
                    let ep = (*x).plane[pl as usize].eobs;
                    Res::U16(if !ep.is_null() {
                        *ep.add(blk as usize)
                    } else {
                        0
                    })
                }
                (OP_INV_TXFM, Op::InvTxfm(pl, blk, r, c, txs, tt, eob, cs)) => {
                    if cs {
                        (*(*xd).mi.read()).skip_txfm = 0;
                    }
                    let u = pl as usize;
                    let (p, pd) = (&raw const (*x).plane[u], &raw const (*xd).plane[u]);
                    let (st, dq) = ((*pd).dst.stride, (*p).dqcoeff.offset((blk << 4) as isize));
                    let red = i32::from((&raw const (*cm).features.reduced_tx_set_used).read());
                    inv_txfm(
                        xd,
                        dq,
                        pl,
                        tt,
                        txs,
                        (*pd).dst.buf.offset(bpo(r, c, st)),
                        st,
                        i32::from(eob),
                        red,
                    );
                    Res::Unit
                }
                (OP_ON_ZERO_EOB, Op::OnZeroEob(pl, r, c, txs, ms)) => {
                    if ms {
                        (*(*xd).mi.read()).skip_txfm &= 1;
                    }
                    if pl == 0 {
                        update_txk_array(xd, r, c, txs, 0);
                    }
                    Res::Unit
                }
                (OP_PREDICT_INTRA, Op::PredictIntra(pl, r, c, txs)) => {
                    pred_intra(cm, xd, pl, c, r, txs);
                    Res::BoolPair((*(*xd).mi.read()).skip_txfm != 0, (*xd).cfl.store_y != 0)
                }
                (OP_STORE_CFL, Op::StoreCfl(r, c, txs, pb)) => {
                    cfl_store_tx(xd, r, c, txs, pb);
                    Res::Unit
                }
                _ => unreachable!(),
            }
        }
    }
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK` with `plane[plane].txb_entropy_ctx[block]`
// readable, and `a` and `l` point to at least `tx_size_wide_unit[tx_size]` and `tx_size_high_unit[tx_size]`
// writable (possibly uninitialized) `ENTROPY_CONTEXT` entries respectively.
#[inline(always)]
pub(crate) unsafe extern "C-unwind" fn av1_set_txb_context(
    x: *mut MACROBLOCK,
    pl: i32,
    blk: i32,
    txs: TX_SIZE,
    a: *mut ENTROPY_CONTEXT,
    l: *mut ENTROPY_CONTEXT,
) {
    let ctx = *(*x).plane[pl as usize].txb_entropy_ctx.offset(blk as isize) as ENTROPY_CONTEXT;
    let (w, h) = (
        tx_size_wide_unit[txs as usize] as usize,
        tx_size_high_unit[txs as usize] as usize,
    );
    core_impl::fill_entropy_ctx(core::slice::from_raw_parts_mut(a.cast(), w), ctx);
    core_impl::fill_entropy_ctx(core::slice::from_raw_parts_mut(l.cast(), h), ctx);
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
    d: *mut i16,
    ds: isize,
    tc: usize,
    tr: usize,
    vc: usize,
    vr: usize,
    tt: TX_TYPE,
) {
    let mut rp: [MaybeUninit<&mut [i16]>; 128] = [const { MaybeUninit::uninit() }; 128];
    for (r, slot) in rp[..tr].iter_mut().enumerate() {
        slot.write(core::slice::from_raw_parts_mut(
            d.offset(r as isize * ds),
            tc,
        ));
    }
    let rows = core::slice::from_raw_parts_mut(rp.as_mut_ptr().cast(), tr);
    core_impl::fill_residue_outside_frame_rows(rows, tc, tr, vc, vr, tt);
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK`, `src8`/`pred8`/`diff`
// cover `rows x cols` samples at their respective strides (with RTCD alignment/padding
// requirements satisfied for `aom_subtract_block` / `aom_highbd_subtract_block`), and
// `rows <= 128`.
pub unsafe extern "C-unwind" fn av1_subtract_block(
    x: *const MACROBLOCK,
    r: i32,
    c: i32,
    d: *mut i16,
    ds: isize,
    s: *const u8,
    ss: isize,
    p: *const u8,
    ps: isize,
    pl: i32,
    pb: BLOCK_SIZE,
    bc: i32,
    br: i32,
    tt: TX_TYPE,
    pad: bool,
) {
    core_impl::assert_subtract_block_dims(r, c);
    let hbd = get_bit_depth_info(&raw const (*x).e_mbd).use_highbitdepth_buf != 0;
    (if hbd {
        *aom_highbd_subtract_block
    } else {
        *aom_subtract_block
    })
    .expect("non-null")(r, c, d, ds, s, ss, p, ps);
    if !pad {
        return;
    }
    let (mut vc, mut vr) = (0i32, 0i32);
    if get_visible_dimensions(x, pl, pb, bc, br, c, r, true, &raw mut vc, &raw mut vr) != 0 {
        fill_residue_outside_frame_border(
            d,
            ds,
            c as usize,
            r as usize,
            vc as usize,
            vr as usize,
            tt,
        );
    }
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK` whose `plane[plane]`
// and `e_mbd.plane[plane]` buffers cover the transform block `(blk_row, blk_col)` of
// size `tx_size` within `plane_bsize`.
#[inline]
pub unsafe extern "C-unwind" fn av1_subtract_txb(
    x: *mut MACROBLOCK,
    pl: i32,
    pb: BLOCK_SIZE,
    bc: i32,
    br: i32,
    txs: TX_SIZE,
    tt: TX_TYPE,
    pad: bool,
) {
    let (p, pd) = (
        &raw const (*x).plane[pl as usize],
        &raw const (*x).e_mbd.plane[pl as usize],
    );
    let (ss, ds) = ((*p).src.stride, (*pd).dst.stride);
    let (h, w, dfs, dof, sof, pdof) = core_impl::subtract_txb_layout(pb, br, bc, txs, ss, ds);
    let (db, sb, pr) = (
        (*p).src_diff.offset(dof),
        (*p).src.buf.offset(sof),
        (*pd).dst.buf.offset(pdof),
    );
    av1_subtract_block(
        x,
        h,
        w,
        db,
        dfs as isize,
        sb,
        ss as isize,
        pr,
        ds as isize,
        pl,
        pb,
        bc,
        br,
        tt,
        pad,
    );
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK` with `plane[plane]`
// and `e_mbd.plane[plane]` buffers covering `plane_bsize`.
pub unsafe extern "C-unwind" fn av1_subtract_plane(
    x: *mut MACROBLOCK,
    pb: BLOCK_SIZE,
    pl: i32,
    pad: bool,
) {
    core_impl::assert_bsize_valid(pb, 199, c"av1_subtract_plane");
    let (p, pd) = (
        &raw const (*x).plane[pl as usize],
        &raw const (*x).e_mbd.plane[pl as usize],
    );
    let (bw, bh) = (
        i32::from(block_size_wide[pb as usize]),
        i32::from(block_size_high[pb as usize]),
    );
    let (ss, ds) = ((*p).src.stride as isize, (*pd).dst.stride as isize);
    av1_subtract_block(
        x,
        bh,
        bw,
        (*p).src_diff,
        bw as isize,
        (*p).src.buf,
        ss,
        (*pd).dst.buf,
        ds,
        pl,
        pb,
        0,
        0,
        DCT_DCT as TX_TYPE,
        pad,
    );
}

// SAFETY: caller guarantees `cpi`, `x`, `txb_ctx`, and `rate_cost` satisfy the
// contract of `optimize_b_below`.
pub unsafe extern "C-unwind" fn av1_optimize_b(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    p: i32,
    b: i32,
    ts: TX_SIZE,
    tt: TX_TYPE,
    tc: *const TXB_CTX,
    rc: *mut i32,
) -> i32 {
    optimize_b_below(cpi, x, p, b, ts, tt, tc, rc, i32::MAX)
}

// SAFETY: caller guarantees `mb` points to a valid `MACROBLOCK` whose `plane[plane]`
// coefficient buffers cover `block` for `tx_size`.
pub unsafe extern "C-unwind" fn av1_dropout_qcoeff(
    mb: *mut MACROBLOCK,
    pl: i32,
    blk: i32,
    txs: TX_SIZE,
    tt: TX_TYPE,
    q: i32,
) {
    if let Some((bef, aft)) = core_impl::dropout_qcoeff_params(txs, q) {
        av1_dropout_qcoeff_num(mb, pl, blk, txs, tt, bef, aft);
    }
}

// SAFETY: caller guarantees `mb` points to a valid `MACROBLOCK` whose `plane[plane]`
// `qcoeff`, `dqcoeff`, `eobs`, and `txb_entropy_ctx` cover `block` for `tx_size`.
pub unsafe extern "C-unwind" fn av1_dropout_qcoeff_num(
    mb: *mut MACROBLOCK,
    pl: i32,
    blk: i32,
    txs: TX_SIZE,
    tt: TX_TYPE,
    bef: i32,
    aft: i32,
) {
    let p = &raw const (*mb).plane[pl as usize];
    let (eob, max) = (
        usize::from(*(*p).eobs.offset(blk as isize)),
        av1_get_max_eob(txs) as usize,
    );
    if !core_impl::should_dropout_qcoeff(eob, max, bef, aft) {
        return;
    }
    let off = (blk << 4) as isize;
    let qc = core::slice::from_raw_parts_mut((*p).qcoeff.offset(off), max);
    let dq = core::slice::from_raw_parts_mut((*p).dqcoeff.offset(off), max);
    let sc = core::slice::from_raw_parts((*get_scan(txs, tt)).scan, eob);
    let ne = core_impl::dropout_qcoeff_num(qc, dq, sc, eob, max, bef, aft);
    if ne != eob {
        *(*p).eobs.offset(blk as isize) = ne as u16;
        *(*p).txb_entropy_ctx.offset(blk as isize) = get_txb_entropy_context_safe(qc, sc, ne);
    }
}

// SAFETY: caller guarantees `x` and `txfm_param` point to valid structs and
// `(*x).plane[plane].coeff` at `block << 4` has at least `av1_get_max_eob(tx_size)`
// writable (possibly uninitialized) `tran_low_t` entries.
pub unsafe extern "C-unwind" fn av1_xform_dc_only(
    x: *mut MACROBLOCK,
    pl: i32,
    blk: i32,
    tp: *mut TxfmParam,
    mean: i64,
) {
    let txs = (*tp).tx_size;
    let cp = (*x).plane[pl as usize].coeff.offset((blk << 4) as isize);
    core_impl::xform_dc_only(
        core::slice::from_raw_parts_mut(cp.cast(), av1_get_max_eob(txs) as usize),
        txs,
        mean,
    );
}

// SAFETY: caller guarantees `x`, `txfm_param`, and `qparam` satisfy `av1_xform` and `av1_quant`.
#[inline]
pub unsafe extern "C-unwind" fn av1_xform_quant(
    x: *mut MACROBLOCK,
    pl: i32,
    blk: i32,
    br: i32,
    bc: i32,
    pb: BLOCK_SIZE,
    tp: *mut TxfmParam,
    qp: *const QUANT_PARAM,
) {
    av1_xform(x, pl, blk, br, bc, pb, tp);
    av1_quant(x, pl, blk, tp, qp);
}

// SAFETY: caller guarantees `x` and `txfm_param` point to valid structs with
// `src_diff` and `coeff` buffers covering `txfm_param.tx_size` at `(blk_row, blk_col)`
// and `block << 4` respectively.
#[inline]
pub unsafe extern "C-unwind" fn av1_xform(
    x: *mut MACROBLOCK,
    pl: i32,
    blk: i32,
    br: i32,
    bc: i32,
    pb: BLOCK_SIZE,
    tp: *mut TxfmParam,
) {
    let (p, ds) = (
        &raw const (*x).plane[pl as usize],
        i32::from(block_size_wide[pb as usize]),
    );
    let off = core_impl::block_plane_offset(br, bc, ds);
    av1_fwd_txfm(
        (*p).src_diff.offset(off),
        (*p).coeff.offset((blk << 4) as isize),
        ds,
        tp,
    );
}

// SAFETY: caller guarantees `x`, `txfm_param`, and `qparam` point to valid structs
// with `coeff`/`qcoeff`/`dqcoeff`/`eobs`/`txb_entropy_ctx` covering `block` for
// `txfm_param.tx_size`.
#[inline]
pub unsafe extern "C-unwind" fn av1_quant(
    x: *mut MACROBLOCK,
    pl: i32,
    blk: i32,
    tp: *mut TxfmParam,
    qp: *const QUANT_PARAM,
) {
    let (p, txs, off) = (
        &raw const (*x).plane[(pl as usize).min(2)],
        (*tp).tx_size,
        (blk << 4) as isize,
    );
    let (sc, c, qc, dq, eob) = (
        get_scan(txs, (*tp).tx_type),
        (*p).coeff.offset(off),
        (*p).qcoeff.offset(off),
        (*p).dqcoeff.offset(off),
        (*p).eobs.offset(blk as isize),
    );
    if (*qp).xform_quant_idx != AV1_XFORM_QUANT_SKIP_QUANT as i32 {
        let n = av1_get_max_eob(txs) as isize;
        if (*x).seg_skip_block == 0 {
            let f =
                QUANT_FUNC_LIST[((*qp).xform_quant_idx as usize) & 3][((*tp).is_hbd as usize) & 1];
            f.expect("non-null")(c, n, p, qc, dq, eob, sc, qp);
        } else {
            av1_quantize_skip(n, qc, dq, eob);
        }
    }
    let ctx = if (*qp).use_optimize_b != 0 {
        0
    } else {
        av1_get_txb_entropy_context(qc, sc, i32::from(*eob))
    };
    *(*p).txb_entropy_ctx.offset(blk as isize) = ctx;
}

// SAFETY: caller guarantees `cm`, `x`, and `(*x).e_mbd.mi[0]` are valid readable
// structs and `txfm_param` points to a writable `TxfmParam`.
#[inline]
pub unsafe extern "C-unwind" fn av1_setup_xform(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    txs: TX_SIZE,
    tt: TX_TYPE,
    tp: *mut TxfmParam,
) {
    let (xd, m) = (&raw mut (*x).e_mbd, *(*x).e_mbd.mi);
    let red = i32::from((&raw const (*cm).features.reduced_tx_set_used).read());
    let (ll, inter, bd, hbd) = (
        (*xd).lossless[(*m).segment_id() as usize],
        is_inter_block(m),
        (*xd).bd,
        is_cur_buf_hbd(xd),
    );
    tp.write(core_impl::build_xform_param(
        tt, txs, ll, inter, red, bd, hbd,
    ));
}

// SAFETY: caller guarantees `qparam` points to a writable (possibly uninitialized)
// `QUANT_PARAM`.
#[inline]
pub unsafe extern "C-unwind" fn av1_setup_quant(
    txs: TX_SIZE,
    opt: i32,
    qi: i32,
    qba: i32,
    qp: *mut QUANT_PARAM,
) {
    qp.write(core_impl::build_quant_param(txs, opt, qi, qba));
}

// SAFETY: caller guarantees `quant_params`, `xd`, and `qparam` point to valid structs.
#[inline]
pub unsafe extern "C-unwind" fn av1_setup_qmatrix(
    qp_in: *const CommonQuantParams,
    xd: *const MACROBLOCKD,
    pl: i32,
    txs: TX_SIZE,
    tt: TX_TYPE,
    qp: *mut QUANT_PARAM,
) {
    (*qp).qmatrix = av1_get_qmatrix(qp_in, xd, pl, txs, tt);
    (*qp).iqmatrix = av1_get_iqmatrix(qp_in, xd, pl, txs, tt);
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`, `visit` is `Some`
// and safe to invoke with `(plane, block, blk_row, blk_col, plane_bsize, tx_size, arg)`
// for every transform block in `plane_bsize`.
pub unsafe extern "C-unwind" fn av1_foreach_transformed_block_in_plane(
    xd: *const MACROBLOCKD,
    pb: BLOCK_SIZE,
    pl: i32,
    visit: foreach_transformed_block_visitor,
    arg: *mut core::ffi::c_void,
) {
    let (pd, txs, vf) = (
        &raw const (*xd).plane[pl as usize],
        av1_get_tx_size(pl, xd),
        visit.expect("non-null"),
    );
    if pb == crate::av1::common::common_data::txsize_to_bsize[txs as usize] {
        vf(pl, 0, 0, 0, pb, txs, arg);
        return;
    }
    let (sx, sy, mw, mh) = (
        (*pd).subsampling_x,
        (*pd).subsampling_y,
        max_block_wide(xd, pb, pl),
        max_block_high(xd, pb, pl),
    );
    core_impl::walk_transformed_blocks_in_plane(pb, txs, sx, sy, mw, mh, |b, r, c, t| {
        vf(pl, b, r, c, pb, t, arg)
    });
}

// SAFETY: caller guarantees `cpi` and `x` point to valid encoder/macroblock state
// for pass-1 encoding of luma block `bsize`.
pub unsafe extern "C-unwind" fn av1_encode_sby_pass1(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
) {
    let mut e = env::MbEnv::new(cpi, x, bsize);
    core_impl::encode_sby_pass1_safe(&mut e, bsize);
}

// SAFETY: caller guarantees `cpi` and `x` point to valid encoder/macroblock state
// for superblock encoding of `bsize` (with thread-local `x` and `(*x).e_mbd`).
pub unsafe extern "C-unwind" fn av1_encode_sb(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    dry_run: RUN_TYPE,
) {
    let mut e = env::MbEnv::new(cpi, x, bsize);
    core_impl::encode_sb_safe(&mut e, bsize, dry_run);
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
    let mut e = env::MbEnv::new(cpi, x, bsize);
    core_impl::encode_intra_block_plane_safe(&mut e, bsize, plane, dry_run, enable_optimize_b);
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

    #[test]
    fn mb_env_null_and_bounds_guards_miri() {
        let mut e = unsafe { env::MbEnv::new(core::ptr::null(), core::ptr::null_mut(), BLOCK_8X8) };
        assert!(e.begin_encode_sb().is_none());
        assert!(e.intra_plane_meta(0, BLOCK_8X8).is_none());
        assert!(e.intra_plane_meta(5, BLOCK_8X8).is_none());
        assert_eq!(e.sb_plane_meta(0, BLOCK_8X8).max_wide, 0);
        assert_eq!(e.read_block_eob(0, 0), 0);
        assert_eq!(e.read_block_eob(0, -1), 0);
        assert_eq!(e.read_block_eob(0, 2048), 0);
        e.clear_block_eob(5, 2048);
        let mut ta = [0 as ENTROPY_CONTEXT; 32];
        let mut tl = [0 as ENTROPY_CONTEXT; 32];
        assert_eq!(
            e.set_txb_ctx_and_read_eob(0, 0, 31, 31, TX_16X16 as TX_SIZE, &mut ta, &mut tl),
            0
        );
    }

    #[test]
    #[should_panic(expected = "block index out of range")]
    fn mb_env_read_block_eob_oob_panics_miri() {
        // SAFETY: zeroed structs with 4-entry `eobs` for `BLOCK_8X8`.
        let cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut eobs = [7u16; 4];
        x.plane[0].eobs = eobs.as_mut_ptr();
        let mut e = unsafe { env::MbEnv::new(&raw const *cpi, &raw mut *x, BLOCK_8X8) };
        assert_eq!(e.read_block_eob(0, 3), 7);
        let _ = e.read_block_eob(0, 5);
    }

    #[test]
    #[should_panic(expected = "block index out of range")]
    fn mb_env_clear_block_eob_oob_panics_miri() {
        // SAFETY: zeroed structs with 4-entry `eobs`/`txb_entropy_ctx` for `BLOCK_8X8`.
        let cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut eobs = [7u16; 4];
        let mut ctx = [3u8; 4];
        x.plane[0].eobs = eobs.as_mut_ptr();
        x.plane[0].txb_entropy_ctx = ctx.as_mut_ptr();
        let mut e = unsafe { env::MbEnv::new(&raw const *cpi, &raw mut *x, BLOCK_8X8) };
        e.clear_block_eob(0, 3);
        assert_eq!(eobs[3], 0);
        e.clear_block_eob(0, 5);
    }

    #[test]
    #[should_panic(expected = "tx coords out of plane bounds")]
    fn mb_env_oob_rc_panics_miri() {
        // SAFETY: zeroed structs for `BLOCK_8X8` (`2x2` 4x4 units).
        let cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut e = unsafe { env::MbEnv::new(&raw const *cpi, &raw mut *x, BLOCK_8X8) };
        e.on_zero_eob(0, 2, 0, TX_4X4 as TX_SIZE, false);
    }

    #[test]
    #[should_panic(expected = "tx coords out of plane bounds")]
    fn mb_env_xform_quant_oob_width_panics_miri() {
        // SAFETY: zeroed structs for `BLOCK_128X128` (`32x32` 4x4 units);
        // `c = 31` + `TX_16X16` width `4` = `35 > 32` must panic before deref.
        let cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut e = unsafe { env::MbEnv::new(&raw const *cpi, &raw mut *x, BLOCK_128X128) };
        let mut ta = [0 as ENTROPY_CONTEXT; 32];
        let mut tl = [0 as ENTROPY_CONTEXT; 32];
        let _ = e.xform_quant_txb(
            0,
            0,
            0,
            31,
            BLOCK_128X128,
            TX_16X16 as TX_SIZE,
            1,
            0,
            false,
            &mut ta,
            &mut tl,
        );
    }

    #[test]
    #[should_panic(expected = "tx block span out of eob/coeff bounds")]
    fn mb_env_inv_txfm_blk_span_oob_panics_miri() {
        // `blk = 3` + `TX_8X8` (`2x2 = 4` blocks) = `7 > 4` on `BLOCK_8X8`.
        let cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut e = unsafe { env::MbEnv::new(&raw const *cpi, &raw mut *x, BLOCK_8X8) };
        e.inv_txfm_and_clear_skip(0, 3, 0, 0, TX_8X8 as TX_SIZE, DCT_DCT as TX_TYPE, 1, false);
    }

    #[test]
    #[should_panic(expected = "bsize mismatch")]
    fn mb_env_subtract_plane_y_bsize_mismatch_panics_miri() {
        let cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut e = unsafe { env::MbEnv::new(&raw const *cpi, &raw mut *x, BLOCK_8X8) };
        e.subtract_plane_y(BLOCK_128X128);
    }

    #[test]
    #[should_panic(expected = "plane_bsize mismatch")]
    fn mb_env_get_entropy_ctx_bsize_mismatch_panics_miri() {
        let cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut e = unsafe { env::MbEnv::new(&raw const *cpi, &raw mut *x, BLOCK_8X8) };
        let mut ta = [0 as ENTROPY_CONTEXT; 32];
        let mut tl = [0 as ENTROPY_CONTEXT; 32];
        e.get_entropy_ctx(0, BLOCK_128X128, &mut ta, &mut tl);
    }

    #[test]
    #[should_panic(expected = "plane_bsize mismatch")]
    fn mb_env_xform_quant_bsize_mismatch_panics_miri() {
        let cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut e = unsafe { env::MbEnv::new(&raw const *cpi, &raw mut *x, BLOCK_8X8) };
        let mut ta = [0 as ENTROPY_CONTEXT; 32];
        let mut tl = [0 as ENTROPY_CONTEXT; 32];
        let _ = e.xform_quant_txb(
            0,
            0,
            0,
            0,
            BLOCK_128X128,
            TX_4X4 as TX_SIZE,
            0,
            0,
            false,
            &mut ta,
            &mut tl,
        );
    }

    #[test]
    #[should_panic(expected = "tx block span out of eob/coeff bounds")]
    fn mb_env_encode_block_pass1_span_oob_panics_miri() {
        let cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut e = unsafe { env::MbEnv::new(&raw const *cpi, &raw mut *x, BLOCK_8X8) };
        e.encode_block_pass1_txb(3, 0, 0, BLOCK_8X8, TX_8X8 as TX_SIZE);
    }

    #[test]
    #[should_panic(expected = "plane_bsize mismatch")]
    fn mb_env_store_cfl_bsize_mismatch_panics_miri() {
        let cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut e = unsafe { env::MbEnv::new(&raw const *cpi, &raw mut *x, BLOCK_8X8) };
        e.store_cfl(0, 0, TX_4X4 as TX_SIZE, BLOCK_128X128);
    }

    #[test]
    #[should_panic(expected = "cfl store exceeds 32x32 CfL buffer")]
    fn mb_env_store_cfl_exceeds_32x32_panics_miri() {
        let cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut e = unsafe { env::MbEnv::new(&raw const *cpi, &raw mut *x, BLOCK_128X128) };
        e.store_cfl(28, 28, TX_16X16 as TX_SIZE, BLOCK_128X128);
    }
}
