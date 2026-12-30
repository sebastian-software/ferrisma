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

// Ported from upstream/aom/av1/common/obmc.h: the functions and tables that more than one module uses.

use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::blockd::is_neighbor_overlappable;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
    use crate::types::*;

    #[inline]
    pub(super) fn clamp_end(start: i32, extent: u8, limit: i32) -> i32 {
        (start + i32::from(extent)).min(limit)
    }

    #[inline]
    pub(super) fn resolve_step(pos: i32, bsize: BLOCK_SIZE, is_above: bool) -> (i32, i32, u8) {
        let step_raw = if is_above {
            i32::from(mi_size_wide[bsize as usize])
                .min(i32::from(mi_size_wide[BLOCK_64X64 as usize]))
        } else {
            i32::from(mi_size_high[bsize as usize])
                .min(i32::from(mi_size_high[BLOCK_64X64 as usize]))
        };
        if step_raw == 1 {
            let aligned = pos & !1;
            (aligned, aligned + 1, 2)
        } else {
            (pos, pos, step_raw as u8)
        }
    }

    #[inline]
    pub(super) fn clamp_op_size(extent: u8, mi_step: u8) -> u8 {
        extent.min(mi_step)
    }

    #[inline]
    pub(super) fn walk_overlappable_neighbors<N: Copy>(
        start: i32,
        end: i32,
        nb_max: i32,
        is_above: bool,
        mut load_node: impl FnMut(i32) -> N,
        mut node_bsize: impl FnMut(N) -> BLOCK_SIZE,
        mut is_overlappable: impl FnMut(N) -> bool,
        mut visit: impl FnMut(i32, u8, N),
    ) {
        let mut nb_count = 0;
        let mut pos = start;
        while pos < end && nb_count < nb_max {
            let mut node = load_node(pos);
            let (aligned_pos, sample_pos, mi_step) = resolve_step(pos, node_bsize(node), is_above);
            pos = aligned_pos;
            if sample_pos != aligned_pos {
                node = load_node(sample_pos);
            }
            if is_overlappable(node) {
                nb_count += 1;
                visit(pos - start, mi_step, node);
            }
            pos += i32::from(mi_step);
        }
    }
}

// SAFETY: caller guarantees `cm` and `xd` are valid pointers, `fun` is non-null,
// and when `(*xd).up_available` is true, `(*xd).mi` points into an MI pointer
// grid with valid above-row neighbors covering `[mi_col, min(mi_col + width, mi_cols))`
// (including `(pos & !1) + 1` when an above neighbor has 4px width). No `&*xd`
// or `&mut *xd` reference is held across `fun` calls.
#[inline]
pub(crate) unsafe extern "C-unwind" fn foreach_overlappable_nb_above(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    nb_max: i32,
    fun: overlappable_nb_visitor_t,
    fun_ctxt: *mut ::core::ffi::c_void,
) {
    if !*(&raw const (*xd).up_available) {
        return;
    }
    let num_planes = av1_num_planes(cm);
    let mi_col = *(&raw const (*xd).mi_col);
    let xd_width = *(&raw const (*xd).width);
    let xd_mi = *(&raw const (*xd).mi);
    let mi_stride = *(&raw const (*xd).mi_stride) as isize;
    let mi_cols = *(&raw const (*cm).mi_params.mi_cols);
    let end_col = core::clamp_end(mi_col, xd_width, mi_cols);
    let visitor = fun.expect("non-null function pointer");

    core::walk_overlappable_neighbors(
        mi_col,
        end_col,
        nb_max,
        true,
        |col| *xd_mi.offset((col - mi_col) as isize - mi_stride),
        |mi_ptr| *(&raw const (*mi_ptr).bsize),
        |mi_ptr| is_neighbor_overlappable(mi_ptr) != 0,
        |rel_col, mi_step, above_mi| {
            let cur_width = *(&raw const (*xd).width);
            visitor(
                xd,
                0,
                rel_col,
                core::clamp_op_size(cur_width, mi_step),
                0,
                above_mi,
                fun_ctxt,
                num_planes,
            );
        },
    );
}

// SAFETY: caller guarantees `cm` and `xd` are valid pointers, `fun` is non-null,
// and when `(*xd).left_available` is true, `(*xd).mi` points into an MI pointer
// grid with valid left-column neighbors covering `[mi_row, min(mi_row + height, mi_rows))`
// (including `(pos & !1) + 1` when a left neighbor has 4px height). No `&*xd`
// or `&mut *xd` reference is held across `fun` calls.
#[inline]
pub(crate) unsafe extern "C-unwind" fn foreach_overlappable_nb_left(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    nb_max: i32,
    fun: overlappable_nb_visitor_t,
    fun_ctxt: *mut ::core::ffi::c_void,
) {
    if !*(&raw const (*xd).left_available) {
        return;
    }
    let num_planes = av1_num_planes(cm);
    let mi_row = *(&raw const (*xd).mi_row);
    let xd_height = *(&raw const (*xd).height);
    let xd_mi = *(&raw const (*xd).mi);
    let mi_stride = *(&raw const (*xd).mi_stride) as isize;
    let mi_rows = *(&raw const (*cm).mi_params.mi_rows);
    let end_row = core::clamp_end(mi_row, xd_height, mi_rows);
    let visitor = fun.expect("non-null function pointer");

    core::walk_overlappable_neighbors(
        mi_row,
        end_row,
        nb_max,
        false,
        |row| *xd_mi.offset((row - mi_row) as isize * mi_stride - 1),
        |mi_ptr| *(&raw const (*mi_ptr).bsize),
        |mi_ptr| is_neighbor_overlappable(mi_ptr) != 0,
        |rel_row, mi_step, left_mi| {
            let cur_height = *(&raw const (*xd).height);
            visitor(
                xd,
                rel_row,
                0,
                core::clamp_op_size(cur_height, mi_step),
                1,
                left_mi,
                fun_ctxt,
                num_planes,
            );
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_neighbors_handles_4px_rounding_and_nb_max() {
        // Row of 4 MI cells: [4x4 intra, 4x4 inter, 8x8 inter, 8x8 inter]
        let cells = [
            (BLOCK_4X4, false, 0usize),
            (BLOCK_4X4, true, 1usize),
            (BLOCK_8X8, true, 2usize),
            (BLOCK_8X8, true, 2usize),
        ];
        let mut visited = Vec::new();
        core::walk_overlappable_neighbors(
            0,
            4,
            10,
            true,
            |col| cells[col as usize],
            |c| c.0,
            |c| c.1,
            |rel, step, c| visited.push((rel, step, c.2)),
        );
        // Col 0 has step=1 -> aligns to 0, samples col 1 (inter, id 1), advances by 2.
        // Col 2 has step=2 -> samples col 2 (inter, id 2), advances by 2.
        assert_eq!(visited, vec![(0, 2, 1), (2, 2, 2)]);

        // With nb_max = 1, stops after first overlappable neighbor.
        let mut capped = Vec::new();
        core::walk_overlappable_neighbors(
            0,
            4,
            1,
            true,
            |col| cells[col as usize],
            |c| c.0,
            |c| c.1,
            |rel, step, c| capped.push((rel, step, c.2)),
        );
        assert_eq!(capped, vec![(0, 2, 1)]);
    }

    #[test]
    fn foreach_overlappable_above_and_left_shims_under_miri() {
        unsafe extern "C-unwind" fn record_visitor(
            _xd: *mut MACROBLOCKD,
            rel_mi_row: i32,
            rel_mi_col: i32,
            op_mi_size: u8,
            dir: i32,
            _mi: *mut MB_MODE_INFO,
            fun_ctxt: *mut ::core::ffi::c_void,
            num_planes: i32,
        ) {
            let log = &mut *(fun_ctxt as *mut Vec<(i32, i32, u8, i32, i32)>);
            log.push((rel_mi_row, rel_mi_col, op_mi_size, dir, num_planes));
        }

        // SAFETY: zeroed structs are valid for the fields accessed in this test.
        let mut seq: SequenceHeader = unsafe { ::core::mem::zeroed() };
        let mut cm: AV1_COMMON = unsafe { ::core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;

        let mut mbmi_intra: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        mbmi_intra.bsize = BLOCK_4X4;
        mbmi_intra.ref_frame = [INTRA_FRAME as i8, NONE_FRAME as i8];

        let mut mbmi_inter_4x4: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        mbmi_inter_4x4.bsize = BLOCK_4X4;
        mbmi_inter_4x4.ref_frame = [LAST_FRAME as i8, NONE_FRAME as i8];

        let mut mbmi_inter_8x8: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        mbmi_inter_8x8.bsize = BLOCK_8X8;
        mbmi_inter_8x8.ref_frame = [LAST_FRAME as i8, NONE_FRAME as i8];

        // 4x4 MI grid; current block is 8x8 (2x2 MI) at (row=2, col=2).
        let mut grid: [*mut MB_MODE_INFO; 16] = [&raw mut mbmi_intra; 16];
        // Above row (row=1): col 2 is 4x4 intra, col 3 is 4x4 inter (sampled via step-1 rounding!).
        grid[1 * 4 + 2] = &raw mut mbmi_intra;
        grid[1 * 4 + 3] = &raw mut mbmi_inter_4x4;
        // Left col (col=1): row 2..4 is 8x8 inter.
        grid[2 * 4 + 1] = &raw mut mbmi_inter_8x8;
        grid[3 * 4 + 1] = &raw mut mbmi_inter_8x8;

        let mut xd: MACROBLOCKD = unsafe { ::core::mem::zeroed() };
        xd.up_available = true;
        xd.left_available = true;
        xd.mi_row = 2;
        xd.mi_col = 2;
        xd.width = 2;
        xd.height = 2;
        xd.mi_stride = 4;
        // SAFETY: offset (2, 2) lies inside the 4x4 `grid`.
        xd.mi = unsafe { grid.as_mut_ptr().add(2 * 4 + 2) };

        let mut log: Vec<(i32, i32, u8, i32, i32)> = Vec::new();
        // SAFETY: `cm`, `xd`, `grid`, and `log` satisfy all preconditions.
        unsafe {
            foreach_overlappable_nb_above(
                &raw const cm,
                &raw mut xd,
                4,
                Some(record_visitor),
                (&raw mut log).cast(),
            );
            foreach_overlappable_nb_left(
                &raw const cm,
                &raw mut xd,
                4,
                Some(record_visitor),
                (&raw mut log).cast(),
            );
        }
        assert_eq!(log, vec![(0, 0, 2, 0, 3), (0, 0, 2, 1, 3)]);
    }
}
