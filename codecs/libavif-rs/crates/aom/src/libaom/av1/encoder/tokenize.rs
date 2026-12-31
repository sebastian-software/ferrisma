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

// Ported from upstream/aom/av1/encoder/tokenize.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_mem::aom_mem::aom_free;
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::blockd::{av1_get_block_dimensions, av1_reset_entropy_context};
use crate::av1::encoder::encodetxb::{av1_record_txb_context, av1_update_and_record_txb_context};
use crate::av1::encoder::types::*;
use crate::types::*;

pub const INVALID_COLOR_IDX: i32 = 255;

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use core::mem::MaybeUninit;

    use crate::aom_dsp::prob::update_cdf_slice;
    use crate::av1::common::blockd::{
        av1_get_adjusted_tx_size, av1_get_max_uv_txsize, av1_get_txb_size_index,
        get_plane_block_size,
    };
    use crate::av1::common::common_data::{
        max_txsize_rect_lookup, mi_size_high, mi_size_wide, sub_tx_size_map, tx_size_high_unit,
        tx_size_wide_unit, txsize_to_bsize,
    };
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline(always)]
    fn palette_context_edge(neighbor: u8, cur: u8) -> (usize, usize) {
        let idx = if neighbor == cur {
            0
        } else {
            usize::from(cur) + usize::from(neighbor > cur)
        };
        (0, idx)
    }

    #[inline(always)]
    fn palette_context_interior(left: u8, above: u8, above_left: u8, cur: u8) -> (usize, usize) {
        if left == above {
            if left == above_left {
                let idx = if cur == left {
                    0
                } else {
                    usize::from(cur) + usize::from(left > cur)
                };
                (4, idx)
            } else {
                let idx = if cur == left {
                    0
                } else if cur == above_left {
                    1
                } else {
                    usize::from(cur) + usize::from(left > cur) + usize::from(above_left > cur)
                };
                (3, idx)
            }
        } else if left == above_left {
            let idx = if cur == left {
                0
            } else if cur == above {
                1
            } else {
                usize::from(cur) + usize::from(left > cur) + usize::from(above > cur)
            };
            (2, idx)
        } else if above == above_left {
            let idx = if cur == above {
                0
            } else if cur == left {
                1
            } else {
                usize::from(cur) + usize::from(above > cur) + usize::from(left > cur)
            };
            (2, idx)
        } else {
            let (r0, r1) = if left < above {
                (left, above)
            } else {
                (above, left)
            };
            let r2 = above_left;
            let idx = if cur == r0 {
                0
            } else if cur == r1 {
                1
            } else if cur == r2 {
                2
            } else {
                usize::from(cur)
                    + usize::from(r0 > cur)
                    + usize::from(r1 > cur)
                    + usize::from(r2 > cur)
            };
            (1, idx)
        }
    }

    #[cfg(test)]
    #[inline(always)]
    pub(crate) fn fast_palette_color_index_context_on_edge(
        color_map: &[u8],
        stride: usize,
        r: usize,
        c: usize,
    ) -> (i32, i32) {
        let has_left = c > 0;
        let has_above = r > 0;
        c_assert!(
            r > 0 || c > 0,
            c"r > 0 || c > 0",
            c"upstream/aom/av1/encoder/tokenize.c",
            34,
            c"av1_fast_palette_color_index_context_on_edge"
        );
        c_assert!(
            has_above ^ has_left,
            c"has_above ^ has_left",
            c"upstream/aom/av1/encoder/tokenize.c",
            35,
            c"av1_fast_palette_color_index_context_on_edge"
        );
        let color_neighbor = if has_above {
            color_map[(r - 1) * stride + c]
        } else {
            color_map[r * stride + (c - 1)]
        };
        let current_color = color_map[r * stride + c];
        let (ctx, idx) = palette_context_edge(color_neighbor, current_color);
        (ctx as i32, idx as i32)
    }

    #[cfg(test)]
    #[inline(always)]
    pub(crate) fn fast_palette_color_index_context(
        color_map: &[u8],
        stride: usize,
        r: usize,
        c: usize,
    ) -> (i32, i32) {
        c_assert!(
            r > 0 || c > 0,
            c"r > 0 || c > 0",
            c"upstream/aom/av1/encoder/tokenize.c",
            81,
            c"av1_fast_palette_color_index_context"
        );
        let has_above = r > 0;
        let has_left = c > 0;
        c_assert!(
            has_above || has_left,
            c"has_above || has_left",
            c"upstream/aom/av1/encoder/tokenize.c",
            85,
            c"av1_fast_palette_color_index_context"
        );
        if has_above ^ has_left {
            return fast_palette_color_index_context_on_edge(color_map, stride, r, c);
        }
        let idx = r * stride + c;
        let w = &color_map[..idx + 1];
        let up = idx - stride;
        let (ctx, color_idx) = palette_context_interior(w[idx - 1], w[up], w[up - 1], w[idx]);
        (ctx as i32, color_idx as i32)
    }

    pub(crate) fn cost_color_map(
        color_map: &[u8],
        stride: usize,
        rows: usize,
        cols: usize,
        n_colors: usize,
        color_cost: &[[[i32; 8]; 5]],
    ) -> i32 {
        if rows == 0 || cols == 0 {
            return 0;
        }
        let palette_size_idx = n_colors - PALETTE_MIN_SIZE as usize;
        let cost_table = &color_cost[palette_size_idx];
        let mut this_rate = 0i32;

        // Top row (r == 0, c in 1..cols): only left neighbor exists (ctx == 0).
        let row0 = &color_map[..cols];
        for pair in row0.windows(2) {
            let (_, idx) = palette_context_edge(pair[0], pair[1]);
            this_rate += cost_table[0][idx & 7];
        }

        // Remaining rows (r in 1..rows): col 0 uses above neighbor (ctx == 0),
        // interior cols use (left, above, above_left) sequentially with zero bounds checks.
        for r in 1..rows {
            let prev = &color_map[(r - 1) * stride..(r - 1) * stride + cols];
            let cur = &color_map[r * stride..r * stride + cols];
            let (_, idx0) = palette_context_edge(prev[0], cur[0]);
            this_rate += cost_table[0][idx0 & 7];
            for (p_win, c_win) in prev.windows(2).zip(cur.windows(2)) {
                let (ctx, idx) = palette_context_interior(c_win[0], p_win[1], p_win[0], c_win[1]);
                this_rate += cost_table[ctx][idx & 7];
            }
        }
        this_rate
    }

    pub(crate) fn tokenize_color_map(
        color_map: &[u8],
        stride: usize,
        rows: usize,
        cols: usize,
        n_colors: usize,
        tokens: &mut [MaybeUninit<TokenExtra>],
        mut map_cdf: Option<&mut [[[aom_cdf_prob; 9]; 5]]>,
    ) -> usize {
        let palette_size_idx = n_colors - PALETTE_MIN_SIZE as usize;
        let mut first = TokenExtra {
            token_reserved_color_ctx: [0],
        };
        first.set_token(color_map[0]);
        first.set_color_ctx(-1);
        tokens[0].write(first);
        let mut out = 1usize;

        let mut emit = |color_ctx: usize, color_new_idx: usize| {
            c_assert!(
                color_new_idx < n_colors,
                c"color_new_idx >= 0 && color_new_idx < n",
                c"upstream/aom/av1/encoder/tokenize.c",
                204,
                c"cost_and_tokenize_map"
            );
            let mut tok = TokenExtra {
                token_reserved_color_ctx: [0],
            };
            tok.set_token(color_new_idx as u8);
            tok.set_color_ctx(color_ctx as i8);
            tokens[out].write(tok);
            out += 1;
            if let Some(cdf_table) = map_cdf.as_deref_mut() {
                update_cdf_slice(
                    &mut cdf_table[palette_size_idx][color_ctx],
                    color_new_idx as i8,
                    n_colors,
                );
            }
        };

        for k in 1..(rows + cols - 1) {
            let mut j_start = k.min(cols - 1);
            let mut j_end = (k + 1).saturating_sub(rows);
            if k < cols {
                // Top edge: i == 0, j == k
                let (ctx, idx) = palette_context_edge(color_map[k - 1], color_map[k]);
                emit(ctx, idx);
                if j_start == j_end {
                    continue;
                }
                j_start -= 1;
            }
            let has_left_edge = j_end == 0;
            if has_left_edge {
                j_end = 1;
            }
            if j_end <= j_start {
                for j in (j_end..=j_start).rev() {
                    let i = k - j;
                    let pos = i * stride + j;
                    let w = &color_map[..pos + 1];
                    let up = pos - stride;
                    let (ctx, idx) = palette_context_interior(w[pos - 1], w[up], w[up - 1], w[pos]);
                    emit(ctx, idx);
                }
            }
            if has_left_edge {
                // Left edge: i == k, j == 0
                let pos = k * stride;
                let (ctx, idx) = palette_context_edge(color_map[pos - stride], color_map[pos]);
                emit(ctx, idx);
            }
        }
        out
    }

    pub(crate) struct VartxWalkSpec<'a> {
        pub plane: i32,
        pub plane_bsize: BLOCK_SIZE,
        pub leaf_plane_bsize: BLOCK_SIZE,
        pub max_blocks_high: i32,
        pub max_blocks_wide: i32,
        pub chroma_tx_size: TX_SIZE,
        pub inter_tx_size: &'a [u8],
    }

    pub(crate) fn walk_vartx<F>(
        spec: &VartxWalkSpec<'_>,
        tx_size: TX_SIZE,
        blk_row: i32,
        blk_col: i32,
        mut block: i32,
        visit: &mut F,
    ) where
        F: FnMut(i32, i32, i32, BLOCK_SIZE, TX_SIZE),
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
        if tx_size == plane_tx_size || spec.plane != 0 {
            visit(block, blk_row, blk_col, spec.leaf_plane_bsize, tx_size);
        } else {
            let sub_txs = sub_tx_size_map[tx_size as usize];
            let bsw = tx_size_wide_unit[sub_txs as usize];
            let bsh = tx_size_high_unit[sub_txs as usize];
            let step = bsw * bsh;
            let row_end = tx_size_high_unit[tx_size as usize].min(spec.max_blocks_high - blk_row);
            let col_end = tx_size_wide_unit[tx_size as usize].min(spec.max_blocks_wide - blk_col);
            c_assert!(
                bsw > 0 && bsh > 0,
                c"bsw > 0 && bsh > 0",
                c"upstream/aom/av1/encoder/tokenize.c",
                321,
                c"tokenize_vartx"
            );
            let mut row = 0;
            while row < row_end {
                let offsetr = blk_row + row;
                let mut col = 0;
                while col < col_end {
                    let offsetc = blk_col + col;
                    walk_vartx(spec, sub_txs, offsetr, offsetc, block, visit);
                    block += step;
                    col += bsw;
                }
                row += bsh;
            }
        }
    }

    pub(crate) fn walk_sb_vartx_plane<F>(
        spec: &VartxWalkSpec<'_>,
        ss_x: i32,
        ss_y: i32,
        max_tx_size: TX_SIZE,
        mut visit: F,
    ) where
        F: FnMut(i32, i32, i32, BLOCK_SIZE, TX_SIZE),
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
                        walk_vartx(spec, max_tx_size, blk_row, blk_col, block, &mut visit);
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

    pub(super) fn validate_color_map_args(
        plane: i32,
        type_0: COLOR_MAP_TYPE,
        line: u32,
        func: &core::ffi::CStr,
    ) -> bool {
        c_assert!(
            plane == 0 || plane == 1,
            c"plane == 0 || plane == 1",
            c"upstream/aom/av1/encoder/tokenize.c",
            line,
            func
        );
        if type_0 != 0 {
            c_assert!(
                false,
                c"0 && \"Invalid color map type\"",
                c"upstream/aom/av1/encoder/tokenize.c",
                253,
                c"get_color_map_params"
            );
            return false;
        }
        true
    }

    pub(super) fn color_map_dims(
        rows: i32,
        cols: i32,
        plane_width: i32,
    ) -> (usize, usize, usize, usize) {
        let rows = usize::try_from(rows).expect("non-negative rows");
        let cols = usize::try_from(cols).expect("non-negative cols");
        let stride = usize::try_from(plane_width).expect("non-negative plane_width");
        let map_len = if rows > 0 && cols > 0 {
            (rows - 1)
                .checked_mul(stride)
                .and_then(|v| v.checked_add(cols))
                .expect("color map size overflow")
        } else {
            0
        };
        (rows, cols, stride, map_len)
    }

    pub(super) fn assert_vartx_bsize(bsize: BLOCK_SIZE) {
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/tokenize.c",
            339,
            c"av1_tokenize_sb_vartx"
        );
    }

    pub(super) fn build_vartx_plane_bsize(bsize: BLOCK_SIZE, ss_x: i32, ss_y: i32) -> BLOCK_SIZE {
        let plane_bsize = get_plane_block_size(bsize, ss_x, ss_y);
        c_assert!(
            (plane_bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"plane_bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/tokenize.c",
            363,
            c"av1_tokenize_sb_vartx"
        );
        plane_bsize
    }

    pub(super) fn build_vartx_walk_spec<'a>(
        plane: i32,
        plane_bsize: BLOCK_SIZE,
        mbmi_bsize: BLOCK_SIZE,
        ss_x: i32,
        ss_y: i32,
        max_blocks_high: i32,
        max_blocks_wide: i32,
        inter_tx_size: &'a [TX_SIZE; 16],
    ) -> VartxWalkSpec<'a> {
        let leaf_plane_bsize = get_plane_block_size(mbmi_bsize, ss_x, ss_y);
        let chroma_tx_size = if plane != 0 {
            av1_get_max_uv_txsize(mbmi_bsize, ss_x, ss_y)
        } else {
            TX_4X4 as TX_SIZE
        };
        VartxWalkSpec {
            plane,
            plane_bsize,
            leaf_plane_bsize,
            max_blocks_high,
            max_blocks_wide,
            chroma_tx_size,
            inter_tx_size,
        }
    }
    pub(super) fn run_sb_vartx_planes(
        bsize: BLOCK_SIZE,
        mbmi_bsize: BLOCK_SIZE,
        num_planes: i32,
        is_chroma_ref: bool,
        lossless_seg: bool,
        mb_to_bottom_edge: i32,
        mb_to_right_edge: i32,
        ss: [(i32, i32); 3],
        inter_tx_size: &[TX_SIZE; 16],
        mut record: impl FnMut(i32, i32, i32, i32, BLOCK_SIZE, TX_SIZE),
    ) {
        for plane in 0..num_planes {
            if plane != 0 && !is_chroma_ref {
                break;
            }
            let (ss_x, ss_y) = ss[plane as usize];
            let pb = build_vartx_plane_bsize(bsize, ss_x, ss_y);
            let max_tx = if lossless_seg {
                TX_4X4 as TX_SIZE
            } else {
                let mt = max_txsize_rect_lookup[pb as usize];
                if plane == 0 {
                    mt
                } else {
                    av1_get_adjusted_tx_size(mt)
                }
            };
            let bh = crate::av1::common::av1_common_int::max_block_high_for_plane(
                mb_to_bottom_edge,
                ss_y,
                pb,
            );
            let bw = crate::av1::common::av1_common_int::max_block_wide_for_plane(
                mb_to_right_edge,
                ss_x,
                pb,
            );
            let spec =
                build_vartx_walk_spec(plane, pb, mbmi_bsize, ss_x, ss_y, bh, bw, inter_tx_size);
            walk_sb_vartx_plane(&spec, ss_x, ss_y, max_tx, |b, r, c, lb, ts| {
                record(plane, b, r, c, lb, ts);
            });
        }
    }
}

type RecordTxbFn =
    unsafe extern "C-unwind" fn(i32, i32, i32, i32, BLOCK_SIZE, TX_SIZE, *mut core::ffi::c_void);

#[inline]
fn select_record_txb_fn(allow_update_cdf: u8) -> RecordTxbFn {
    if allow_update_cdf != 0 {
        av1_update_and_record_txb_context
    } else {
        av1_record_txb_context
    }
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK` with `e_mbd.mi[0]`
// and `e_mbd.plane[plane].color_index_map` initialized for `bsize` (with at least
// `rows * plane_width` readable bytes), `plane` is `0` or `1`, and `type_0` is
// `PALETTE_MAP` (`0`).
pub unsafe extern "C-unwind" fn av1_cost_color_map(
    x: *const MACROBLOCK,
    plane: i32,
    bsize: BLOCK_SIZE,
    _tx_size: TX_SIZE,
    type_0: COLOR_MAP_TYPE,
) -> i32 {
    if !core_impl::validate_color_map_args(plane, type_0, 259, c"av1_cost_color_map") {
        return 0;
    }
    let (xd, p) = (&raw const (*x).e_mbd, plane as usize);
    let n = (*(&raw const (**(*(&raw const (*xd).mi))).palette_mode_info.palette_size))[p] as usize;
    let (mut pw, mut r, mut c) = (0, 0, 0);
    av1_get_block_dimensions(
        bsize,
        plane,
        xd,
        &raw mut pw,
        core::ptr::null_mut(),
        &raw mut r,
        &raw mut c,
    );
    let (rows, cols, st, len) = core_impl::color_map_dims(r, c, pw);
    let map = core::slice::from_raw_parts(*(&raw const (*xd).plane[p].color_index_map), len);
    let mc = &raw const (*x).mode_costs;
    let cost: &[[[i32; 8]; 5]] = if plane != 0 {
        &*(&raw const (*mc).palette_uv_color_cost)
    } else {
        &*(&raw const (*mc).palette_y_color_cost)
    };
    core_impl::cost_color_map(map, st, rows, cols, n, cost)
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK` with palette state
// for `plane` (`0` or `1`) and `bsize`, `t` points to a writable `*mut TokenExtra`
// cursor with at least `rows * cols` writable (possibly uninitialized) `TokenExtra`
// slots remaining, and when `allow_update_cdf != 0`, `(*xd).tile_ctx` is exclusively
// writable for this thread.
pub unsafe extern "C-unwind" fn av1_tokenize_color_map(
    x: *const MACROBLOCK,
    plane: i32,
    t: *mut *mut TokenExtra,
    bsize: BLOCK_SIZE,
    _tx_size: TX_SIZE,
    type_0: COLOR_MAP_TYPE,
    allow_update_cdf: i32,
    _counts: *mut FRAME_COUNTS,
) {
    if !core_impl::validate_color_map_args(plane, type_0, 269, c"av1_tokenize_color_map") {
        return;
    }
    let (xd, p) = (&raw const (*x).e_mbd, plane as usize);
    let n = (*(&raw const (**(*(&raw const (*xd).mi))).palette_mode_info.palette_size))[p] as usize;
    let (mut pw, mut r, mut c) = (0, 0, 0);
    av1_get_block_dimensions(
        bsize,
        plane,
        xd,
        &raw mut pw,
        core::ptr::null_mut(),
        &raw mut r,
        &raw mut c,
    );
    let (rows, cols, st, len) = core_impl::color_map_dims(r, c, pw);
    let map = core::slice::from_raw_parts(*(&raw const (*xd).plane[p].color_index_map), len);
    let toks = core::slice::from_raw_parts_mut((*t).cast(), rows * cols);
    let tc = *(&raw const (*xd).tile_ctx);
    let cdf = (allow_update_cdf != 0).then(|| {
        if plane != 0 {
            (&mut *(&raw mut (*tc).palette_uv_color_index_cdf)).as_mut_slice()
        } else {
            (&mut *(&raw mut (*tc).palette_y_color_index_cdf)).as_mut_slice()
        }
    });
    let adv = core_impl::tokenize_color_map(map, st, rows, cols, n, toks, cdf);
    *t = (*t).add(adv);
}

// SAFETY: caller guarantees `cpi` and `td` point to valid encoder/thread state for
// the current superblock, `(*td).mb.e_mbd.mi[0]` is valid, `rate` is either null or
// points to a writable `i32`, and any tile-context updates are thread-local to `td`.
pub unsafe extern "C-unwind" fn av1_tokenize_sb_vartx(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    rate: *mut i32,
    allow_update_cdf: u8,
) {
    core_impl::assert_vartx_bsize(bsize);
    let (cm, xd) = (&raw const (*cpi).common, &raw mut (*td).mb.e_mbd);
    if *(&raw const (*xd).mi_row) >= *(&raw const (*cm).mi_params.mi_rows)
        || *(&raw const (*xd).mi_col) >= *(&raw const (*cm).mi_params.mi_cols)
    {
        return;
    }
    let (np, m) = (av1_num_planes(cm), *(*(&raw const (*xd).mi)));
    if *(&raw const (*m).skip_txfm) != 0 {
        av1_reset_entropy_context(xd, bsize, np);
        return;
    }
    let mut arg = tokenize_b_args {
        cpi,
        td,
        this_rate: 0,
        allow_update_cdf,
        dry_run,
    };
    let rec = select_record_txb_fn(allow_update_cdf);
    let ap = (&raw mut arg).cast();
    let ss = [
        (
            *(&raw const (*xd).plane[0].subsampling_x),
            *(&raw const (*xd).plane[0].subsampling_y),
        ),
        (
            *(&raw const (*xd).plane[1].subsampling_x),
            *(&raw const (*xd).plane[1].subsampling_y),
        ),
        (
            *(&raw const (*xd).plane[2].subsampling_x),
            *(&raw const (*xd).plane[2].subsampling_y),
        ),
    ];
    let mb = *(&raw const (*xd).mb_to_bottom_edge);
    let mr = *(&raw const (*xd).mb_to_right_edge);
    let (mbs, itx) = (*(&raw const (*m).bsize), &*(&raw const (*m).inter_tx_size));
    let chr = *(&raw const (*xd).is_chroma_ref);
    let ll = *(&raw const (*xd).lossless[(*m).segment_id() as usize]) != 0;
    let f = |p, b, r, c, lb, ts| rec(p, b, r, c, lb, ts, ap);
    core_impl::run_sb_vartx_planes(bsize, mbs, np, chr, ll, mb, mr, ss, itx, f);
    if !rate.is_null() {
        *rate += arg.this_rate;
    }
}

// SAFETY: caller guarantees `token_info` points to a valid `TokenInfo` whose
// `tile_tok[0][0]` and `tplist[0][0]` pointers are either null or were allocated
// by `aom_malloc`/`aom_calloc` and are not aliased elsewhere.
#[inline]
pub(crate) unsafe extern "C-unwind" fn free_token_info(token_info: *mut TokenInfo) {
    aom_free((*(&raw const (*token_info).tile_tok[0][0])).cast());
    *(&raw mut (*token_info).tile_tok[0][0]) = core::ptr::null_mut();
    aom_free((*(&raw const (*token_info).tplist[0][0])).cast());
    *(&raw mut (*token_info).tplist[0][0]) = core::ptr::null_mut();
    *(&raw mut (*token_info).tokens_allocated) = 0;
}

// SAFETY: caller guarantees `token_info` points to a readable `TokenInfo`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_token_info_allocated(
    token_info: *const TokenInfo,
) -> bool {
    !(*(&raw const (*token_info).tile_tok[0][0])).is_null()
        && !(*(&raw const (*token_info).tplist[0][0])).is_null()
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn palette_context_edge_and_interior_neighbors() {
        // 4x4 color map with 3 colors (0, 1, 2)
        #[rustfmt::skip]
        let map: [u8; 16] = [
            0, 0, 1, 2,
            0, 1, 1, 2,
            2, 1, 0, 2,
            2, 2, 0, 1,
        ];
        // Top edge (0, 1): left neighbor is 0, current is 0 -> ctx 0, new_idx 0
        assert_eq!(
            core_impl::fast_palette_color_index_context(&map, 4, 0, 1),
            (0, 0)
        );
        // Top edge (0, 2): left neighbor is 0, current is 1 -> ctx 0, new_idx 1
        assert_eq!(
            core_impl::fast_palette_color_index_context(&map, 4, 0, 2),
            (0, 1)
        );
        // Left edge (2, 0): top neighbor is 0, current is 2 -> ctx 0, new_idx 2
        assert_eq!(
            core_impl::fast_palette_color_index_context(&map, 4, 2, 0),
            (0, 2)
        );
        // Interior (1, 1): top=0, left=0, top_left=0 -> 3-way match => ctx 4; current=1 -> new_idx 1
        assert_eq!(
            core_impl::fast_palette_color_index_context(&map, 4, 1, 1),
            (4, 1)
        );
        // Interior (2, 1): top=1, left=2, top_left=0 -> 3 distinct (scores 2,2,1 => ctx 1); cur=1 -> 0
        assert_eq!(
            core_impl::fast_palette_color_index_context(&map, 4, 2, 1),
            (1, 0)
        );
    }

    #[test]
    fn cost_and_tokenize_color_map_roundtrip() {
        let map: [u8; 4] = [1, 1, 0, 1];
        let mut color_cost = [[[10i32; 8]; 5]; 7];
        color_cost[0][0][0] = 3;
        color_cost[0][0][1] = 7;
        color_cost[0][2][0] = 5;
        let cost = core_impl::cost_color_map(&map, 2, 2, 2, 2, &color_cost);
        assert!(cost > 0);

        let mut tokens = [MaybeUninit::<TokenExtra>::uninit(); 4];
        let mut cdf = [[[16384u16, 0, 0, 0, 0, 0, 0, 0, 0]; 5]; 7];
        let written = core_impl::tokenize_color_map(&map, 2, 2, 2, 2, &mut tokens, Some(&mut cdf));
        assert_eq!(written, 4);
        // SAFETY: `tokenize_color_map` initializes `written` (4) tokens.
        unsafe {
            let t0 = tokens[0].assume_init();
            assert_eq!(t0.token(), 1);
            assert_eq!(t0.color_ctx(), -1);
            let t1 = tokens[1].assume_init();
            assert_eq!(t1.token(), 0);
            assert_eq!(t1.color_ctx(), 0);
        }
        // CDF entry for ctx 0 should have been updated (count incremented).
        assert!(cdf[0][0][2] > 0);
    }

    #[test]
    fn walk_sb_vartx_plane_visits_expected_leaves() {
        let inter_tx = [TX_4X4 as TX_SIZE; 64];
        let spec = core_impl::VartxWalkSpec {
            plane: 0,
            plane_bsize: BLOCK_8X8 as BLOCK_SIZE,
            leaf_plane_bsize: BLOCK_8X8 as BLOCK_SIZE,
            max_blocks_high: 2,
            max_blocks_wide: 2,
            chroma_tx_size: TX_4X4 as TX_SIZE,
            inter_tx_size: &inter_tx,
        };
        let mut visited = Vec::new();
        core_impl::walk_sb_vartx_plane(&spec, 0, 0, TX_8X8 as TX_SIZE, |blk, r, c, _, txs| {
            visited.push((blk, r, c, txs));
        });
        assert_eq!(
            visited,
            vec![
                (0, 0, 0, TX_4X4 as TX_SIZE),
                (1, 0, 1, TX_4X4 as TX_SIZE),
                (2, 1, 0, TX_4X4 as TX_SIZE),
                (3, 1, 1, TX_4X4 as TX_SIZE),
            ]
        );
    }

    #[test]
    #[should_panic(expected = "non-negative rows")]
    fn color_map_dims_rejects_negative_rows() {
        let _ = core_impl::color_map_dims(-1, 4, 4);
    }

    #[test]
    #[should_panic(expected = "non-negative plane_width")]
    fn color_map_dims_rejects_negative_width() {
        let _ = core_impl::color_map_dims(4, 4, -4);
    }

    #[test]
    fn color_map_dims_matches_av1_get_block_dimensions_for_all_block_sizes() {
        use crate::av1::common::blockd::av1_get_block_dimensions;
        use crate::av1::common::common_data::{block_size_high, block_size_wide};

        // SAFETY: `MACROBLOCKD` is a C POD struct where all-zeros is valid.
        let mut xd: MACROBLOCKD = unsafe { MaybeUninit::zeroed().assume_init() };
        for (ss_x, ss_y) in [(0, 0), (1, 0), (1, 1)] {
            xd.plane[0].subsampling_x = 0;
            xd.plane[0].subsampling_y = 0;
            xd.plane[1].subsampling_x = ss_x;
            xd.plane[1].subsampling_y = ss_y;
            for bs_idx in 0..(BLOCK_SIZES_ALL as usize) {
                let bsize = bs_idx as BLOCK_SIZE;
                let bw = i32::from(block_size_wide[bs_idx]);
                let bh = i32::from(block_size_high[bs_idx]);
                // Check interior (unclipped) and partial edge-clipped positions.
                let edges = [
                    (64, 64),
                    (if bh > 4 { -(4 << 3) } else { 0 }, 64),
                    (64, if bw > 4 { -(4 << 3) } else { 0 }),
                ];
                for (mb_bottom, mb_right) in edges {
                    xd.mb_to_bottom_edge = mb_bottom;
                    xd.mb_to_right_edge = mb_right;
                    for plane in [0, 1] {
                        let (mut w, mut h, mut r, mut c) = (0, 0, 0, 0);
                        // SAFETY: `xd` is initialized and all out pointers are valid.
                        unsafe {
                            av1_get_block_dimensions(
                                bsize,
                                plane,
                                &raw const xd,
                                &raw mut w,
                                &raw mut h,
                                &raw mut r,
                                &raw mut c,
                            );
                        }
                        let (rows, cols, stride, len) = core_impl::color_map_dims(r, c, w);
                        assert_eq!(
                            rows, r as usize,
                            "rows mismatch bs={bs_idx} p={plane} ss=({ss_x},{ss_y})"
                        );
                        assert_eq!(
                            cols, c as usize,
                            "cols mismatch bs={bs_idx} p={plane} ss=({ss_x},{ss_y})"
                        );
                        assert_eq!(
                            stride, w as usize,
                            "stride mismatch bs={bs_idx} p={plane} ss=({ss_x},{ss_y})"
                        );
                        assert_eq!(
                            len,
                            if rows > 0 && cols > 0 {
                                (rows - 1) * stride + cols
                            } else {
                                0
                            }
                        );
                    }
                }
            }
        }
        // Explicitly verify sub-8x8 4:2:0 chroma expansion (4x16 -> cols=4, 16x4 -> rows=4).
        xd.mb_to_bottom_edge = 64;
        xd.mb_to_right_edge = 64;
        xd.plane[1].subsampling_x = 1;
        xd.plane[1].subsampling_y = 1;
        let query_dims = |bsize: BLOCK_SIZE| -> (usize, usize, usize, usize) {
            let (mut w, mut r, mut c) = (0, 0, 0);
            // SAFETY: `xd` is initialized and out pointers are valid.
            unsafe {
                av1_get_block_dimensions(
                    bsize,
                    1,
                    &raw const xd,
                    &raw mut w,
                    core::ptr::null_mut(),
                    &raw mut r,
                    &raw mut c,
                );
            }
            core_impl::color_map_dims(r, c, w)
        };
        assert_eq!(query_dims(BLOCK_4X16), (8, 4, 4, 32));
        assert_eq!(query_dims(BLOCK_16X4), (4, 8, 8, 32));
    }

    #[cfg(all(not(miri), feature = "encode"))]
    #[test]
    fn allintra_420_speed4_screen_content_8_and_10bit_roundtrip() {
        use crate::{
            EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame, Packet, PixelFormat, Usage,
        };

        let (w, h, cw, ch) = (128usize, 128usize, 64usize, 64usize);
        for bit_depth in [8u32, 10u32] {
            let mut cfg = EncodeConfig::default_for(Usage::AllIntra).expect("default all-intra");
            cfg.set_size(w as u32, h as u32)
                .set_profile(0)
                .set_bit_depth(bit_depth)
                .set_input_bit_depth(bit_depth)
                .set_lag_in_frames(0)
                .set_threads(1);

            let mut enc = Encoder::open(&cfg).expect("open all-intra encoder");
            enc.set_control(EncoderControl::TuneContent(AOM_CONTENT_SCREEN as i32))
                .expect("set screen content");
            enc.set_control(EncoderControl::CpuUsed(4))
                .expect("set cpu-used=4");

            // Sharp narrow 4x16 / 16x4 synthetic UI bars in Y, U, and V
            // to trigger 4:2:0 sub-8x8 chroma palette color-map tokenization.
            let max_val = (1u16 << bit_depth) - 1;
            let mut packets_out: Vec<Vec<u8>> = Vec::new();
            if bit_depth == 8 {
                let mut y = vec![0u8; w * h];
                let mut u = vec![0u8; cw * ch];
                let mut v = vec![0u8; cw * ch];
                for r in 0..h {
                    for c in 0..w {
                        let pat = ((c / 4) ^ (r / 16)) & 3;
                        y[r * w + c] = ((pat as u16) * (max_val / 3)).min(max_val) as u8;
                    }
                }
                for r in 0..ch {
                    for c in 0..cw {
                        let pu = ((c / 2) + (r / 8)) & 3;
                        let pv = ((r / 2) + (c / 8)) & 3;
                        u[r * cw + c] = ((pu as u16) * (max_val / 3)).min(max_val) as u8;
                        v[r * cw + c] = ((pv as u16) * (max_val / 3)).min(max_val) as u8;
                    }
                }
                let frame = Frame::from_u8(
                    w as u32,
                    h as u32,
                    PixelFormat::I420,
                    [&y, &u, &v],
                    [w, cw, cw],
                )
                .expect("build 8-bit frame");
                let mut pkts = enc
                    .encode(&frame, 0, 1, EncodeFlags::FORCE_KEYFRAME)
                    .expect("encode 8-bit screen content");
                while let Some(pkt) = pkts.next_packet() {
                    if let Packet::Frame(fp) = pkt {
                        packets_out.push(fp.data.to_vec());
                    }
                }
            } else {
                let mut y = vec![0u16; w * h];
                let mut u = vec![0u16; cw * ch];
                let mut v = vec![0u16; cw * ch];
                for r in 0..h {
                    for c in 0..w {
                        let pat = ((c / 4) ^ (r / 16)) & 3;
                        y[r * w + c] = ((pat as u16) * (max_val / 3)).min(max_val);
                    }
                }
                for r in 0..ch {
                    for c in 0..cw {
                        let pu = ((c / 2) + (r / 8)) & 3;
                        let pv = ((r / 2) + (c / 8)) & 3;
                        u[r * cw + c] = ((pu as u16) * (max_val / 3)).min(max_val);
                        v[r * cw + c] = ((pv as u16) * (max_val / 3)).min(max_val);
                    }
                }
                let frame = Frame::from_u16(
                    w as u32,
                    h as u32,
                    PixelFormat::I420,
                    [&y, &u, &v],
                    [w, cw, cw],
                )
                .expect("build 10-bit frame");
                let mut pkts = enc
                    .encode(&frame, 0, 1, EncodeFlags::FORCE_KEYFRAME)
                    .expect("encode 10-bit screen content");
                while let Some(pkt) = pkts.next_packet() {
                    if let Packet::Frame(fp) = pkt {
                        packets_out.push(fp.data.to_vec());
                    }
                }
            }
            loop {
                let mut emitted = 0usize;
                {
                    let mut pkts = enc.flush(-1, 0, EncodeFlags::NONE).expect("flush encoder");
                    while let Some(pkt) = pkts.next_packet() {
                        if let Packet::Frame(fp) = pkt {
                            packets_out.push(fp.data.to_vec());
                            emitted += 1;
                        }
                    }
                }
                if emitted == 0 {
                    break;
                }
            }
            assert_eq!(
                packets_out.len(),
                1,
                "expected 1 AV1 frame packet for bit_depth={bit_depth}"
            );
            assert!(!packets_out[0].is_empty());

            #[cfg(feature = "decode")]
            {
                use crate::{DecodeConfig, Decoder};
                let mut dec = Decoder::open(DecodeConfig {
                    threads: 1,
                    allow_lowbitdepth: true,
                })
                .expect("open decoder");
                dec.decode(&packets_out[0]).expect("decode frame");
                let pic = dec
                    .next_picture()
                    .expect("next picture")
                    .expect("decoded picture");
                assert_eq!(pic.width(), w as u32);
                assert_eq!(pic.height(), h as u32);
                assert_eq!(pic.bit_depth(), bit_depth);
            }
        }
    }
}
