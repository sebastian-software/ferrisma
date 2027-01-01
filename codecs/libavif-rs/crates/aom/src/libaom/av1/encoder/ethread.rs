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

// Ported from upstream/aom/av1/encoder/ethread.c.
// Worker-count math, job partitioning, sync state machines, bitstream chunking,
// and fallible resource-init rollback live in `#[forbid(unsafe_code)] mod core`
// behind narrow, explicitly `// SAFETY:`-documented C-ABI shims.

use ::core::ffi::c_void;
use ::core::ptr;

use crate::aom::aom_codec::{aom_internal_error, aom_internal_error_copy};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::alloccommon::av1_alloc_cdef_buffers;
use crate::av1::common::av1_common_int::{
    av1_init_above_context, av1_num_planes, av1_zero_above_context, frame_is_intra_only,
};
use crate::av1::common::av1_loopfilter::av1_loop_filter_frame_init;
use crate::av1::common::blockd::av1_reset_loop_filter_delta;
use crate::av1::common::cfl::cfl_init;
use crate::av1::common::common_data::{
    mi_size_high, mi_size_high_log2, mi_size_wide, mi_size_wide_log2,
};
use crate::av1::common::resize::av1_superres_scaled;
use crate::av1::common::restoration::av1_lr_count_units;
use crate::av1::common::thread_common::{
    av1_get_intrabc_extra_top_right_sb_delay, av1_loop_filter_alloc, av1_loop_filter_dealloc,
    av1_loop_restoration_alloc, av1_loop_restoration_dealloc, av1_set_vert_loop_filter_done,
    av1_thread_loop_filter_rows, get_lf_job_info, loop_filter_data_reset,
    loop_filter_frame_mt_init, set_planes_to_loop_filter,
};
use crate::av1::encoder::allintra_vis::{
    av1_alloc_mb_wiener_var_pred_buf, av1_calc_mb_wiener_var_row,
    av1_dealloc_mb_wiener_var_pred_buf,
};
use crate::av1::encoder::bitstream::{
    av1_accumulate_pack_bs_thread_data, av1_pack_tile_info, av1_reset_pack_bs_thread_data,
    av1_write_last_tile_info, av1_write_obu_tg_tile_headers,
};
use crate::av1::encoder::context_tree::{
    av1_alloc_pc_tree_node, av1_alloc_pmc, av1_free_pc_tree_recursive,
    av1_setup_shared_coeff_buffer, av1_setup_sms_tree,
};
use crate::av1::encoder::encodeframe::{
    av1_accumulate_rtc_counters, av1_alloc_tile_data, av1_encode_sb_row, av1_encode_tile,
    av1_init_rtc_counters, av1_init_tile_data,
};
use crate::av1::encoder::encodeframe_utils::{
    av1_alloc_mb_data, av1_alloc_src_diff_buf, av1_dealloc_mb_data, av1_dealloc_src_diff_buf,
};
use crate::av1::encoder::encoder::{
    av1_decrement_ref_counts_fpmt, av1_get_compressed_data, av1_init_parallel_frame_context,
    av1_need_dv_costs, av1_release_scaled_references_fpmt, derive_skip_apply_postproc_filters,
    get_lpf_opt_level, is_cdef_used, is_loopfilter_used, is_restoration_used,
    set_postproc_filter_default_params,
};
use crate::av1::encoder::encoder_alloc::{alloc_compound_type_rd_buffers, alloc_obmc_buffers};
use crate::av1::encoder::firstpass::av1_first_pass_row;
use crate::av1::encoder::global_motion_facade::{
    av1_compute_gm_for_valid_ref_frames, gm_alloc_data, gm_dealloc_data,
};
use crate::av1::encoder::hash::av1_crc32c_calculator_init;
use crate::av1::encoder::intra_mode_search_utils::is_src_var_for_4x4_sub_blocks_caching_enabled;
use crate::av1::encoder::mcomp::{av1_init_obmc_buffer, av1_set_mv_row_limits};
use crate::av1::encoder::pickcdef::{av1_cdef_mse_calc_block, cdef_sb_skip};
use crate::av1::encoder::picklpf::av1_pick_filter_level;
use crate::av1::encoder::rdopt::av1_inter_mode_data_init;
use crate::av1::encoder::temporal_filter::{
    av1_tf_do_filtering_row, tf_alloc_and_reset_data, tf_dealloc_data, tf_restore_state,
    tf_save_state, tf_setup_macroblockd,
};
use crate::av1::encoder::tpl_model::{
    av1_init_tpl_txfm_stats, av1_mc_flow_dispenser_row, convert_length_to_bsize,
    tpl_alloc_temp_buffers, tpl_dealloc_temp_buffers,
};
use crate::av1::encoder::types::*;
use crate::platform::{pthread_cond_t, pthread_mutex_t, sync_op, Aligned32, SyncOp};
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::cmp::Ordering;
    use ::core::mem::MaybeUninit;
    use ::core::ptr;

    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::common_data::{
        block_size_high, mi_size_high, mi_size_high_log2, mi_size_wide, mi_size_wide_log2,
    };
    use crate::av1::encoder::encoder::get_num_blocks;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    pub(super) fn fill_uninit_sync_i32(dst: &mut [MaybeUninit<i32>], val: i32) {
        dst.fill(MaybeUninit::new(val));
    }

    #[inline]
    pub(super) fn default_row_mt_sync() -> AV1EncRowMultiThreadSync {
        AV1EncRowMultiThreadSync {
            mutex_: ptr::null_mut(),
            cond_: ptr::null_mut(),
            num_finished_cols: ptr::null_mut(),
            sync_range: 0,
            intrabc_extra_top_right_sb_delay: 0,
            rows: 0,
            next_mi_row: 0,
            num_threads_working: 0,
        }
    }

    #[inline]
    pub(super) fn default_tpl_mt_sync() -> AV1TplRowMultiThreadSync {
        AV1TplRowMultiThreadSync {
            mutex_: ptr::null_mut(),
            cond_: ptr::null_mut(),
            num_finished_cols: ptr::null_mut(),
            sync_range: 0,
            rows: 0,
            num_threads_working: 0,
        }
    }

    #[inline]
    pub(super) fn default_gm_job_info() -> GlobalMotionJobInfo {
        GlobalMotionJobInfo {
            thread_id_to_dir: [0; 64],
            early_exit: [0; 2],
            next_frame_to_process: [0; 2],
        }
    }

    #[inline]
    pub(super) fn default_pack_bs_params() -> PackBSParams {
        PackBSParams {
            saved_wb: ptr::null_mut(),
            buf: TileBufferEnc {
                data: ptr::null_mut(),
                size: 0,
            },
            total_size: ptr::null_mut(),
            dst: ptr::null_mut(),
            tile_data_curr: ptr::null_mut(),
            tile_buf_size: 0,
            obu_extn_header: 0,
            obu_header_size: 0,
            curr_tg_hdr_size: 0,
            tile_size_mi: 0,
            tile_row: 0,
            tile_col: 0,
            is_last_tile_in_tg: 0,
            new_tg: 0,
        }
    }

    // ---- Accumulation helpers ----

    pub(super) fn accumulate_rd_opt(dst: &mut RD_COUNTS, src: &RD_COUNTS) {
        dst.compound_ref_used_flag |= src.compound_ref_used_flag;
        dst.skip_mode_used_flag |= src.skip_mode_used_flag;
        for (dst_row, src_row) in dst.tx_type_used.iter_mut().zip(src.tx_type_used.iter()) {
            for (d, &s) in dst_row.iter_mut().zip(src_row.iter()) {
                *d += s;
            }
        }
        for (dst_row, src_row) in dst.obmc_used.iter_mut().zip(src.obmc_used.iter()) {
            for (d, &s) in dst_row.iter_mut().zip(src_row.iter()) {
                *d += s;
            }
        }
        for (d, &s) in dst.warped_used.iter_mut().zip(src.warped_used.iter()) {
            *d += s;
        }
        dst.seg_tmp_pred_cost[0] = dst.seg_tmp_pred_cost[0].wrapping_add(src.seg_tmp_pred_cost[0]);
        dst.seg_tmp_pred_cost[1] = dst.seg_tmp_pred_cost[1].wrapping_add(src.seg_tmp_pred_cost[1]);
        dst.newmv_or_intra_blocks += src.newmv_or_intra_blocks;
    }

    pub(super) fn accumulate_frame_counts(dst: &mut FRAME_COUNTS, src: &FRAME_COUNTS) {
        for (dst_row, src_row) in dst
            .switchable_interp
            .iter_mut()
            .zip(src.switchable_interp.iter())
        {
            for (d, &s) in dst_row.iter_mut().zip(src_row.iter()) {
                *d = d.wrapping_add(s);
            }
        }
    }

    #[inline]
    pub(super) fn tf_accumulate_diff(total: &mut FRAME_DIFF, worker: &FRAME_DIFF) {
        total.sse += worker.sse;
        total.sum += worker.sum;
    }

    #[inline]
    pub(super) fn update_delta_lf_sb(
        mbmi: &mut MB_MODE_INFO,
        xd_delta_lf: &mut [i8; 4],
        xd_delta_lf_from_base: &mut i8,
        sb_size: BLOCK_SIZE,
        delta_lf_multi: bool,
        frame_lf_count: usize,
    ) {
        if i32::from(mbmi.skip_txfm) == 1 && mbmi.bsize == sb_size {
            mbmi.delta_lf[..frame_lf_count].copy_from_slice(&xd_delta_lf[..frame_lf_count]);
            mbmi.delta_lf_from_base = *xd_delta_lf_from_base;
        } else if delta_lf_multi {
            xd_delta_lf[..frame_lf_count].copy_from_slice(&mbmi.delta_lf[..frame_lf_count]);
        } else {
            *xd_delta_lf_from_base = mbmi.delta_lf_from_base;
        }
    }

    // ---- Row-MT sync state machines ----

    #[inline]
    pub(super) fn row_sync_should_wait(
        c: i32,
        num_finished_col: i32,
        sync_range: i32,
        extra_delay: i32,
    ) -> bool {
        i64::from(c) > i64::from(num_finished_col) - i64::from(sync_range) - i64::from(extra_delay)
    }

    #[inline]
    pub(super) fn row_sync_write_target(
        c: i32,
        cols: i32,
        sync_range: i32,
        extra_delay: i32,
    ) -> Option<i32> {
        if c < cols - 1 {
            if c % sync_range != 0 {
                None
            } else {
                Some(c)
            }
        } else {
            Some(cols + sync_range + extra_delay)
        }
    }

    #[inline]
    pub(super) fn row_sync_advance(current: i32, target: i32) -> i32 {
        current.max(target)
    }

    #[inline]
    pub(super) fn lpf_next_sb_row(cur_sb_row: i32, sb_rows: i32) -> i32 {
        (sb_rows - 1).min(cur_sb_row + 1)
    }

    #[inline]
    pub(super) fn lpf_should_wait(
        row_mt_exit: bool,
        cur_done: i32,
        next_done: i32,
        tile_cols: i32,
    ) -> bool {
        !row_mt_exit && (cur_done < tile_cols || next_done < tile_cols)
    }

    #[inline]
    pub(super) fn lpf_mt_with_enc_enabled(
        pipeline_lpf_mt_with_enc: i32,
        filter_level: [i32; 2],
    ) -> bool {
        pipeline_lpf_mt_with_enc != 0 && (filter_level[0] != 0 || filter_level[1] != 0)
    }

    #[inline]
    pub(super) fn should_pipeline_lpf_mt_with_enc(
        mode: MODE,
        speed: i32,
        lpf_pick: LPF_PICK_METHOD,
        loopfilter_control: LOOPFILTER_CONTROL,
        non_reference_frame: i32,
        allow_intrabc: bool,
        skip_apply_postproc_filters: u32,
    ) -> i32 {
        i32::from(
            u32::from(mode) == REALTIME
                && speed >= 5
                && u32::from(lpf_pick) == LPF_PICK_FROM_Q
                && loopfilter_control != LOOPFILTER_SELECTIVELY
                && non_reference_frame == 0
                && !allow_intrabc
                && (skip_apply_postproc_filters & (SKIP_APPLY_LOOPFILTER as u32)) == 0,
        )
    }

    // ---- Fallible row-sync array initialization & rollback ----

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum RowSyncInitFailure {
        AllocMutex,
        InitMutex,
        AllocCond,
        InitCond,
        AllocFinishedCols,
    }

    /// Executes the 5-step row-sync array initialization (`mutex_`, `cond_`,
    /// `num_finished_cols`) and rolls back only already-initialized elements
    /// and allocations in reverse order on failure.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn init_row_sync_resources<M, C, N>(
        rows: i32,
        alloc_mutex: impl FnOnce(i32) -> Option<M>,
        mut init_mutex: impl FnMut(&mut M, i32) -> bool,
        mut destroy_mutex: impl FnMut(&mut M, i32),
        free_mutex: impl FnOnce(M),
        alloc_cond: impl FnOnce(i32) -> Option<C>,
        mut init_cond: impl FnMut(&mut C, i32) -> bool,
        mut destroy_cond: impl FnMut(&mut C, i32),
        free_cond: impl FnOnce(C),
        alloc_finished_cols: impl FnOnce(i32) -> Option<N>,
    ) -> Result<(M, C, N), RowSyncInitFailure> {
        let mut mutexes = alloc_mutex(rows).ok_or(RowSyncInitFailure::AllocMutex)?;
        for i in 0..rows {
            if !init_mutex(&mut mutexes, i) {
                for j in 0..i {
                    destroy_mutex(&mut mutexes, j);
                }
                free_mutex(mutexes);
                return Err(RowSyncInitFailure::InitMutex);
            }
        }
        let Some(mut conds) = alloc_cond(rows) else {
            for j in 0..rows {
                destroy_mutex(&mut mutexes, j);
            }
            free_mutex(mutexes);
            return Err(RowSyncInitFailure::AllocCond);
        };
        for i in 0..rows {
            if !init_cond(&mut conds, i) {
                for j in 0..i {
                    destroy_cond(&mut conds, j);
                }
                free_cond(conds);
                for j in 0..rows {
                    destroy_mutex(&mut mutexes, j);
                }
                free_mutex(mutexes);
                return Err(RowSyncInitFailure::InitCond);
            }
        }
        let Some(finished_cols) = alloc_finished_cols(rows) else {
            for j in 0..rows {
                destroy_cond(&mut conds, j);
            }
            free_cond(conds);
            for j in 0..rows {
                destroy_mutex(&mut mutexes, j);
            }
            free_mutex(mutexes);
            return Err(RowSyncInitFailure::AllocFinishedCols);
        };
        Ok((mutexes, conds, finished_cols))
    }

    // ---- Geometry & worker-count calculations ----

    #[inline]
    pub(super) fn sb_rows_in_frame(mi_rows: i32, mib_size_log2: i32) -> i32 {
        (mi_rows + (1 << mib_size_log2) - 1) >> mib_size_log2
    }

    #[inline]
    pub(super) fn units_in_span(mi_start: i32, mi_end: i32, unit_size_log2: i32) -> i32 {
        (mi_end - mi_start + (1 << unit_size_log2) - 1) >> unit_size_log2
    }

    #[inline]
    pub(super) fn max_row_mt_threads_for_tile(num_b_rows: i32, num_b_cols: i32) -> i32 {
        ((num_b_cols + 1) >> 1).min(num_b_rows)
    }

    #[inline]
    pub(super) fn row_ctx_count(max_cols: i32) -> i32 {
        c_assert!(
            max_cols > 0,
            c"max_cols > 0",
            c"upstream/aom/av1/encoder/ethread.c",
            261,
            c"row_mt_mem_alloc"
        );
        1.max(max_cols - 1)
    }

    #[inline]
    pub(super) fn clamp_mod_workers(dst: &mut [i32; 12], src: &[i32; 12], num_workers: i32) {
        for (d, &s) in dst.iter_mut().zip(src.iter()) {
            *d = num_workers.min(s);
        }
    }

    #[inline]
    pub(super) fn num_mod_workers_for_alloc(
        num_mod_workers: &[i32; 12],
        num_workers: i32,
        mod_name: MULTI_THREADED_MODULES,
    ) -> i32 {
        if num_mod_workers[MOD_FRAME_ENC as usize] > 1 {
            num_workers
        } else {
            num_mod_workers[mod_name as usize]
        }
    }

    #[inline]
    pub(super) fn max_num_workers(num_mod_workers: &[i32; 12], max_threads: i32) -> i32 {
        let mut max_num = 0;
        for &w in num_mod_workers {
            max_num = max_num.max(w);
        }
        c_assert!(
            max_num >= 1,
            c"max_num_workers >= 1",
            c"upstream/aom/av1/encoder/ethread.c",
            1741,
            c"av1_get_max_num_workers"
        );
        max_num.min(max_threads)
    }

    #[inline]
    pub(super) fn compute_max_num_enc_workers(
        mi_rows: i32,
        mi_cols: i32,
        mib_size_log2: i32,
    ) -> i32 {
        let num_sb_rows = (mi_rows + (1 << mib_size_log2) - 1) >> mib_size_log2;
        let num_sb_cols = (mi_cols + (1 << mib_size_log2) - 1) >> mib_size_log2;
        max_row_mt_threads_for_tile(num_sb_rows, num_sb_cols)
    }

    #[inline]
    pub(super) fn compute_num_workers_per_frame(
        num_workers: i32,
        parallel_frame_count: i32,
    ) -> i32 {
        num_workers / parallel_frame_count
    }

    #[inline]
    pub(super) fn compute_num_enc_tile_mt_workers(
        tile_rows: i32,
        tile_cols: i32,
        max_threads: i32,
    ) -> i32 {
        max_threads.min(tile_cols * tile_rows)
    }

    pub(super) fn compute_num_enc_row_mt_workers(
        tile_rows: i32,
        tile_cols: i32,
        mib_size_log2: i32,
        mi_rows: i32,
        mi_cols: i32,
        row_start_sb: &[i32],
        col_start_sb: &[i32],
        max_threads: i32,
    ) -> i32 {
        let mut total_threads = 0;
        for row in 0..tile_rows as usize {
            let mi_row_start = row_start_sb[row] << mib_size_log2;
            let mi_row_end = (row_start_sb[row + 1] << mib_size_log2).min(mi_rows);
            let sb_rows = units_in_span(mi_row_start, mi_row_end, mib_size_log2);
            for col in 0..tile_cols as usize {
                let mi_col_start = col_start_sb[col] << mib_size_log2;
                let mi_col_end = (col_start_sb[col + 1] << mib_size_log2).min(mi_cols);
                let sb_cols = units_in_span(mi_col_start, mi_col_end, mib_size_log2);
                total_threads += max_row_mt_threads_for_tile(sb_rows, sb_cols);
            }
        }
        max_threads.min(total_threads)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_fp_num_enc_workers(
        tile_rows: i32,
        tile_cols: i32,
        mib_size_log2: i32,
        mi_rows: i32,
        mi_cols: i32,
        row_start_sb: &[i32],
        col_start_sb: &[i32],
        fp_block_size: BLOCK_SIZE,
        max_threads: i32,
    ) -> i32 {
        if max_threads <= 1 {
            return 1;
        }
        let unit_h_log2 = i32::from(mi_size_high_log2[fp_block_size as usize]);
        let unit_w_log2 = i32::from(mi_size_wide_log2[fp_block_size as usize]);
        let mut total_threads = 0;
        for row in 0..tile_rows as usize {
            let mi_row_start = row_start_sb[row] << mib_size_log2;
            let mi_row_end = (row_start_sb[row + 1] << mib_size_log2).min(mi_rows);
            let mb_rows = units_in_span(mi_row_start, mi_row_end, unit_h_log2);
            for col in 0..tile_cols as usize {
                let mi_col_start = col_start_sb[col] << mib_size_log2;
                let mi_col_end = (col_start_sb[col + 1] << mib_size_log2).min(mi_cols);
                let mb_cols = units_in_span(mi_col_start, mi_col_end, unit_w_log2);
                total_threads += max_row_mt_threads_for_tile(mb_rows, mb_cols);
            }
        }
        max_threads.min(total_threads)
    }

    pub(super) fn compute_max_sb_rows_cols(
        tile_rows: i32,
        tile_cols: i32,
        mib_size_log2: i32,
        mi_rows: i32,
        mi_cols: i32,
        row_start_sb: &[i32],
        col_start_sb: &[i32],
    ) -> (i32, i32) {
        let mut max_sb_rows = 0;
        for row in 0..tile_rows as usize {
            let mi_row_start = row_start_sb[row] << mib_size_log2;
            let mi_row_end = (row_start_sb[row + 1] << mib_size_log2).min(mi_rows);
            max_sb_rows = max_sb_rows.max(units_in_span(mi_row_start, mi_row_end, mib_size_log2));
        }
        let mut max_sb_cols = 0;
        for col in 0..tile_cols as usize {
            let mi_col_start = col_start_sb[col] << mib_size_log2;
            let mi_col_end = (col_start_sb[col + 1] << mib_size_log2).min(mi_cols);
            max_sb_cols = max_sb_cols.max(units_in_span(mi_col_start, mi_col_end, mib_size_log2));
        }
        (max_sb_rows, max_sb_cols)
    }

    pub(super) fn fp_compute_max_mb_rows(
        tile_rows: i32,
        mib_size_log2: i32,
        fp_block_size: BLOCK_SIZE,
        mi_rows: i32,
        row_start_sb: &[i32],
    ) -> i32 {
        let unit_h_log2 = i32::from(mi_size_high_log2[fp_block_size as usize]);
        let mut max_mb_rows = 0;
        for row in 0..tile_rows as usize {
            let mi_row_start = row_start_sb[row] << mib_size_log2;
            let mi_row_end = (row_start_sb[row + 1] << mib_size_log2).min(mi_rows);
            max_mb_rows = max_mb_rows.max(units_in_span(mi_row_start, mi_row_end, unit_h_log2));
        }
        max_mb_rows
    }

    pub(super) struct FpmtConfig {
        pub rc_mode: aom_rc_mode,
        pub use_svc: i32,
        pub enable_large_scale_tile: bool,
        pub timing_info_present: bool,
        pub mode: MODE,
        pub error_resilient_mode: bool,
        pub resize_mode: u8,
        pub pass: aom_enc_pass,
        pub max_threads: i32,
        pub fp_mt: bool,
    }

    #[inline]
    pub(super) fn is_fpmt_config(cfg: &FpmtConfig) -> bool {
        if cfg.rc_mode == AOM_CBR || cfg.rc_mode == AOM_CQ {
            return false;
        }
        if cfg.use_svc != 0
            || cfg.enable_large_scale_tile
            || cfg.timing_info_present
            || u32::from(cfg.mode) != GOOD
            || cfg.error_resilient_mode
            || cfg.resize_mode != 0
            || cfg.pass != AOM_RC_SECOND_PASS
            || cfg.max_threads < 2
            || !cfg.fp_mt
        {
            return false;
        }
        true
    }

    pub(super) fn reset_gf_group_for_single_context(gf_group: &mut GF_GROUP, cur_gf_index: i32) {
        let reset_size = (gf_group.size - cur_gf_index).max(0) as usize;
        let start = cur_gf_index as usize;
        let end = start + reset_size;
        gf_group.frame_parallel_level[start..end].fill(0);
        gf_group.is_frame_non_ref[start..end].fill(false);
        gf_group.src_offset[start..end].fill(0);
        for row in &mut gf_group.skip_frame_refresh[start..end] {
            row.fill(INVALID_IDX);
        }
        gf_group.skip_frame_as_ref[start..end].fill(INVALID_IDX);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_num_fp_contexts(
        mi_rows: i32,
        mi_cols: i32,
        mib_size_log2: i32,
        width: i32,
        height: i32,
        is_sb_64: bool,
        max_threads: i32,
        tile_columns: i32,
        tile_rows: i32,
        prev_num_fp_contexts: i32,
    ) -> (i32, i32) {
        let max_num_enc_workers = compute_max_num_enc_workers(mi_rows, mi_cols, mib_size_log2);
        const ROUNDING_FACTOR: [i32; 2] = [2, 4];
        const SCALING_FACTOR: [i32; 2] = [4, 8];
        let is_480p_or_lesser = width.min(height) <= 480;
        let index = usize::from(!is_480p_or_lesser && is_sb_64);
        let workers_per_frame =
            1.max((max_num_enc_workers + ROUNDING_FACTOR[index]) / SCALING_FACTOR[index]);
        let mut num_fp_contexts = max_threads / workers_per_frame;
        if (tile_columns > 0 || tile_rows > 0) && num_fp_contexts < MAX_PARALLEL_FRAMES {
            num_fp_contexts = 1;
        }
        num_fp_contexts = clamp(num_fp_contexts, 1, MAX_PARALLEL_FRAMES);
        if prev_num_fp_contexts != 1 {
            num_fp_contexts = num_fp_contexts.min(prev_num_fp_contexts);
        }
        let mod_frame_enc = if num_fp_contexts > 1 {
            (max_num_enc_workers * num_fp_contexts).min(max_threads)
        } else {
            0
        };
        (num_fp_contexts, mod_frame_enc)
    }

    #[inline]
    pub(super) fn compute_gm_workers(
        num_ref_frames: [i32; 2],
        prune_ref_frame: bool,
        mt_num_workers: i32,
    ) -> i32 {
        let total_refs = num_ref_frames[0] + num_ref_frames[1];
        let num_gm = if prune_ref_frame {
            total_refs.min(2)
        } else {
            total_refs
        };
        num_gm.min(mt_num_workers)
    }

    pub(super) struct ModWorkersInputs<'a> {
        pub pass: aom_enc_pass,
        pub max_threads: i32,
        pub row_mt: bool,
        pub frame_height: i32,
        pub tile_rows: i32,
        pub tile_cols: i32,
        pub mib_size_log2: i32,
        pub mi_rows: i32,
        pub mi_cols: i32,
        pub row_start_sb: &'a [i32],
        pub col_start_sb: &'a [i32],
        pub frame_enc_workers: i32,
    }

    pub(super) fn compute_all_mod_workers(
        inputs: &ModWorkersInputs<'_>,
    ) -> ([i32; 12], Option<BLOCK_SIZE>) {
        let enc_workers = if inputs.max_threads <= 1 {
            1
        } else if inputs.row_mt {
            compute_num_enc_row_mt_workers(
                inputs.tile_rows,
                inputs.tile_cols,
                inputs.mib_size_log2,
                inputs.mi_rows,
                inputs.mi_cols,
                inputs.row_start_sb,
                inputs.col_start_sb,
                inputs.max_threads,
            )
        } else {
            compute_num_enc_tile_mt_workers(inputs.tile_rows, inputs.tile_cols, inputs.max_threads)
        };

        let fp_workers = if inputs.pass >= AOM_RC_SECOND_PASS {
            0
        } else {
            enc_workers
        };

        let tf_workers = if inputs.pass < AOM_RC_SECOND_PASS {
            enc_workers
        } else if inputs.max_threads <= 1 {
            1
        } else {
            let mb_height = i32::from(block_size_high[BLOCK_64X64 as usize]);
            let mb_rows = get_num_blocks(inputs.frame_height, mb_height);
            inputs.max_threads.min(mb_rows)
        };

        let pack_bs_workers = if inputs.max_threads <= 1 {
            1
        } else {
            compute_num_enc_tile_mt_workers(inputs.tile_rows, inputs.tile_cols, inputs.max_threads)
        };

        let (ai_workers, weber_bsize) = if inputs.pass == AOM_RC_ONE_PASS {
            if inputs.max_threads <= 1 || !inputs.row_mt {
                (1, None)
            } else {
                let mb_step = i32::from(mi_size_wide[BLOCK_8X8 as usize]);
                let num_mb_rows = inputs.mi_rows / mb_step;
                (num_mb_rows.min(inputs.max_threads), Some(BLOCK_8X8))
            }
        } else {
            (0, None)
        };

        let mut out = [0i32; 12];
        out[MOD_FP as usize] = fp_workers;
        out[MOD_TF as usize] = tf_workers;
        out[MOD_TPL as usize] = enc_workers;
        out[MOD_GME as usize] = 1;
        out[MOD_ENC as usize] = enc_workers;
        out[MOD_LPF as usize] = enc_workers;
        out[MOD_CDEF as usize] = enc_workers;
        out[MOD_CDEF_SEARCH as usize] = enc_workers;
        out[MOD_LR as usize] = enc_workers;
        out[MOD_PACK_BS as usize] = pack_bs_workers;
        out[MOD_FRAME_ENC as usize] = inputs.frame_enc_workers;
        out[MOD_AI as usize] = ai_workers;
        (out, weber_bsize)
    }

    #[inline]
    pub(super) fn lf_sync_needs_realloc(
        sync_range: i32,
        cur_rows: i32,
        cur_workers: i32,
        sb_rows: i32,
        num_lf_workers: i32,
    ) -> bool {
        sync_range == 0 || sb_rows != cur_rows || num_lf_workers > cur_workers
    }

    #[inline]
    pub(super) fn lr_sync_needs_realloc(
        sync_range: i32,
        cur_rows: i32,
        cur_workers: i32,
        cur_planes: i32,
        num_rows_lr: i32,
        num_lr_workers: i32,
        num_planes: i32,
    ) -> bool {
        sync_range == 0
            || num_rows_lr > cur_rows
            || num_lr_workers > cur_workers
            || num_planes > cur_planes
    }

    #[inline]
    pub(super) fn row_mt_needs_alloc(
        enc_row_mt: &AV1EncRowMultiThreadInfo,
        tile_cols: i32,
        tile_rows: i32,
        max_sb_rows: i32,
        max_sb_cols: i32,
        sb_rows_in_frame: i32,
    ) -> bool {
        enc_row_mt.allocated_tile_cols != tile_cols
            || enc_row_mt.allocated_tile_rows != tile_rows
            || enc_row_mt.allocated_rows != max_sb_rows
            || enc_row_mt.allocated_cols != max_sb_cols - 1
            || enc_row_mt.allocated_sb_rows != sb_rows_in_frame
    }

    #[inline]
    pub(super) fn fp_row_mt_needs_alloc(
        enc_row_mt: &AV1EncRowMultiThreadInfo,
        tile_cols: i32,
        tile_rows: i32,
        max_mb_rows: i32,
    ) -> bool {
        enc_row_mt.allocated_tile_cols != tile_cols
            || enc_row_mt.allocated_tile_rows != tile_rows
            || enc_row_mt.allocated_rows != max_mb_rows
    }

    #[inline]
    pub(super) fn upsample_pred_bytes(is_highbitdepth: i32) -> usize {
        ((1 + is_highbitdepth) * ((1 << 7) + 16 + 16) * (1 << 7)) as usize
    }

    #[inline]
    pub(super) fn mi_count_in_sb(sb_size: BLOCK_SIZE) -> usize {
        (i32::from(mi_size_wide[sb_size as usize]) * i32::from(mi_size_high[sb_size as usize]))
            as usize
    }

    #[inline]
    pub(super) fn vt64x64_count(sb_size: BLOCK_SIZE) -> usize {
        if sb_size == BLOCK_64X64 {
            1
        } else {
            4
        }
    }

    // ---- Job partitioning & scheduling ----

    pub(super) fn init_thread_id_to_tile_id(
        thread_id_to_tile_id: &mut [i32; 64],
        num_tiles: i32,
        num_workers: i32,
    ) {
        thread_id_to_tile_id.fill(-1);
        let mut tile_id = 0;
        for slot in &mut thread_id_to_tile_id[..num_workers as usize] {
            *slot = tile_id;
            tile_id += 1;
            if tile_id == num_tiles {
                tile_id = 0;
            }
        }
    }

    pub(super) fn assign_thread_to_dir(thread_id_to_dir: &mut [i8], num_workers: i32) {
        let mut frame_dir_idx: i8 = 0;
        for slot in &mut thread_id_to_dir[..num_workers as usize] {
            *slot = frame_dir_idx;
            frame_dir_idx += 1;
            if i32::from(frame_dir_idx) == MAX_DIRECTIONS {
                frame_dir_idx = 0;
            }
        }
    }

    #[inline]
    pub(super) fn tile_coords(tile_index: i32, tile_cols: i32) -> (i32, i32) {
        (tile_index / tile_cols, tile_index % tile_cols)
    }

    #[inline]
    pub(super) fn next_row_job(
        next_mi_row: &mut i32,
        num_threads_working: &mut i32,
        mi_row_end: i32,
        step: i32,
    ) -> Option<i32> {
        if *next_mi_row < mi_row_end {
            let row = *next_mi_row;
            *num_threads_working += 1;
            *next_mi_row += step;
            Some(row)
        } else {
            None
        }
    }

    #[derive(Clone, Copy, Debug)]
    pub(super) struct TileCandidate {
        pub tile_index: i32,
        pub num_b_rows: i32,
        pub num_b_cols: i32,
        pub num_threads_working: i32,
        pub num_mis_to_encode: i32,
    }

    #[derive(Clone, Copy, Debug)]
    pub(super) struct TileSelector {
        tile_id: i32,
        max_mis_to_encode: i32,
        min_num_threads_working: i32,
    }

    impl TileSelector {
        pub(super) fn new() -> Self {
            Self {
                tile_id: -1,
                max_mis_to_encode: 0,
                min_num_threads_working: i32::MAX,
            }
        }

        pub(super) fn consider(&mut self, cand: TileCandidate) {
            let limit = max_row_mt_threads_for_tile(cand.num_b_rows, cand.num_b_cols);
            if cand.num_threads_working < limit && cand.num_mis_to_encode > 0 {
                if cand.num_threads_working < self.min_num_threads_working {
                    self.min_num_threads_working = cand.num_threads_working;
                    self.max_mis_to_encode = 0;
                }
                if cand.num_threads_working == self.min_num_threads_working
                    && cand.num_mis_to_encode > self.max_mis_to_encode
                {
                    self.tile_id = cand.tile_index;
                    self.max_mis_to_encode = cand.num_mis_to_encode;
                }
            }
        }

        pub(super) fn finish(self) -> Option<i32> {
            (self.tile_id != -1).then_some(self.tile_id)
        }
    }

    #[inline]
    pub(super) fn tpl_cols_in_tile(mi_cols: i32, bsize: BLOCK_SIZE) -> i32 {
        let log2_w = i32::from(mi_size_wide_log2[bsize as usize]);
        (mi_cols + ((1 << log2_w) >> 1)) >> log2_w
    }

    #[inline]
    pub(super) fn tpl_edge_distances(mi_row: i32, mi_rows: i32, mi_height: i32) -> (i32, i32) {
        let top = -(mi_row * (1 << 2) * 8);
        let bottom = (mi_rows - mi_height - mi_row) * (1 << 2) * 8;
        (top, bottom)
    }

    #[inline]
    pub(super) fn wiener_mt_unit_cols(mi_cols: i32) -> i32 {
        c_assert!(
            (BLOCK_64X64 as i32) < (BLOCK_SIZES_ALL as i32),
            c"MB_WIENER_MT_UNIT_SIZE < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/ethread.c",
            2782,
            c"set_mb_wiener_var_calc_done"
        );
        let mt_unit_step = i32::from(mi_size_wide[BLOCK_64X64 as usize]);
        (mi_cols + (mt_unit_step >> 1)) / mt_unit_step
    }

    // ---- Temporal Filter scheduling ----

    #[inline]
    pub(super) fn tf_next_row_job(
        tf_mt_exit: bool,
        next_tf_row: &mut i32,
        mb_rows: i32,
    ) -> Option<i32> {
        if !tf_mt_exit && *next_tf_row < mb_rows {
            let row = *next_tf_row;
            *next_tf_row += 1;
            Some(row)
        } else {
            None
        }
    }

    // ---- Global Motion scheduling ----

    #[inline]
    pub(super) fn gm_next_job_for_dir(
        num_ref_frames: &[i32; 2],
        ref_frames: &[[FrameDistPair; 7]; 2],
        next_frame: &mut [i8; 2],
        early_exit: &[i8; 2],
        cur_dir: i32,
    ) -> Option<i32> {
        let dir = cur_dir as usize;
        let cur = i32::from(next_frame[dir]);
        if cur < num_ref_frames[dir] && early_exit[dir] == 0 {
            let frame_idx = i32::from(ref_frames[dir][cur as usize].frame);
            next_frame[dir] = (cur + 1) as i8;
            Some(frame_idx)
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn gm_select_next_job(
        gm_mt_exit: bool,
        num_ref_frames: &[i32; 2],
        ref_frames: &[[FrameDistPair; 7]; 2],
        next_frame: &mut [i8; 2],
        early_exit: &[i8; 2],
        prune_ref_frame: bool,
        cur_dir: &mut i32,
    ) -> Option<i32> {
        if gm_mt_exit {
            return None;
        }
        if let Some(idx) =
            gm_next_job_for_dir(num_ref_frames, ref_frames, next_frame, early_exit, *cur_dir)
        {
            return Some(idx);
        }
        if prune_ref_frame {
            return None;
        }
        *cur_dir = i32::from(*cur_dir == 0);
        gm_next_job_for_dir(num_ref_frames, ref_frames, next_frame, early_exit, *cur_dir)
    }

    #[inline]
    pub(super) fn gm_should_early_exit(prune_ref_frame: bool, wmtype: TransformationType) -> bool {
        prune_ref_frame && (wmtype as i32) <= (TRANSLATION as i32)
    }

    // ---- CDEF MSE search scheduling ----

    #[inline]
    pub(super) fn cdef_reset_state(
        end_of_frame: &mut i32,
        fbr: &mut i32,
        fbc: &mut i32,
        cdef_mt_exit: &mut bool,
    ) {
        *end_of_frame = 0;
        *fbr = 0;
        *fbc = 0;
        *cdef_mt_exit = false;
    }

    #[inline]
    pub(super) fn cdef_advance_pos(
        fbr: &mut i32,
        fbc: &mut i32,
        end_of_frame: &mut i32,
        nvfb: i32,
        nhfb: i32,
    ) {
        *fbc += 1;
        if *fbc == nhfb {
            *fbr += 1;
            if *fbr == nvfb {
                *end_of_frame = 1;
            } else {
                *fbc = 0;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cdef_select_next_block(
        cdef_mt_exit: bool,
        fbr: &mut i32,
        fbc: &mut i32,
        end_of_frame: &mut i32,
        sb_count: &mut i32,
        nvfb: i32,
        nhfb: i32,
        mut is_skip: impl FnMut(i32, i32) -> bool,
    ) -> Option<(i32, i32, i32)> {
        while !cdef_mt_exit && *end_of_frame == 0 && is_skip(*fbr, *fbc) {
            cdef_advance_pos(fbr, fbc, end_of_frame, nvfb, nhfb);
        }
        if !cdef_mt_exit && *end_of_frame == 0 {
            let block = (*fbr, *fbc, *sb_count);
            *sb_count += 1;
            cdef_advance_pos(fbr, fbc, end_of_frame, nvfb, nhfb);
            Some(block)
        } else {
            None
        }
    }

    // ---- Bitstream packing scheduling & chunk layout ----

    #[inline]
    pub(super) fn compare_pack_bs_tile_order(a: &PackBSTileOrder, b: &PackBSTileOrder) -> Ordering {
        b.abs_sum_level
            .cmp(&a.abs_sum_level)
            .then_with(|| a.tile_idx.cmp(&b.tile_idx))
    }

    pub(super) fn sort_pack_bs_tile_order(order: &mut [PackBSTileOrder]) {
        order.sort_unstable_by(compare_pack_bs_tile_order);
    }

    #[inline]
    pub(super) fn next_pack_bs_job_index(
        pack_bs_mt_exit: bool,
        next_job_idx: &mut i32,
        num_tiles: i32,
    ) -> Option<usize> {
        if pack_bs_mt_exit {
            return None;
        }
        c_assert!(
            *next_job_idx <= num_tiles,
            c"pack_bs_sync->next_job_idx <= num_tiles",
            c"upstream/aom/av1/encoder/ethread.c",
            2930,
            c"get_next_pack_bs_tile_idx"
        );
        if *next_job_idx == num_tiles {
            return None;
        }
        let idx = *next_job_idx;
        *next_job_idx = idx + 1;
        Some(idx as usize)
    }

    #[inline]
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn next_pack_bs_tile_idx(
        pack_bs_mt_exit: bool,
        next_job_idx: &mut i32,
        tile_order: &[PackBSTileOrder],
        num_tiles: i32,
    ) -> Option<i32> {
        next_pack_bs_job_index(pack_bs_mt_exit, next_job_idx, num_tiles)
            .map(|idx| i32::from(tile_order[idx].tile_idx))
    }

    #[inline]
    pub(super) fn bs_chunk_size(
        tg_or_tile_size: i32,
        frame_or_tg_size: i32,
        remain_buf_size: &mut usize,
        max_buf_size: usize,
        is_last_chunk: bool,
    ) -> usize {
        c_assert!(
            *remain_buf_size > 0,
            c"*remain_buf_size > 0",
            c"upstream/aom/av1/encoder/ethread.c",
            2944,
            c"get_bs_chunk_size"
        );
        let this_chunk_size = if is_last_chunk {
            let chunk = *remain_buf_size;
            *remain_buf_size = 0;
            chunk
        } else {
            let size_scale = (max_buf_size as u64).wrapping_mul(tg_or_tile_size as u64);
            let chunk = size_scale.wrapping_div(frame_or_tg_size as u64) as usize;
            *remain_buf_size = remain_buf_size.wrapping_sub(chunk);
            c_assert!(
                *remain_buf_size > 0,
                c"*remain_buf_size > 0",
                c"upstream/aom/av1/encoder/ethread.c",
                2952,
                c"get_bs_chunk_size"
            );
            chunk
        };
        c_assert!(
            this_chunk_size > 0,
            c"this_chunk_size > 0",
            c"upstream/aom/av1/encoder/ethread.c",
            2954,
            c"get_bs_chunk_size"
        );
        this_chunk_size
    }

    #[inline]
    pub(super) fn pack_bs_tg_size_in_tiles(num_tiles: i32, num_tg_hdrs: i32) -> i32 {
        (num_tiles + num_tg_hdrs - 1) / num_tg_hdrs
    }

    /// Populates tile-group flags and computes per-tile-group MI areas.
    pub(super) fn init_pack_bs_tile_metadata(
        params: &mut [PackBSParams],
        tiles: &[TileInfo],
        num_tg_hdrs: i32,
        saved_wb: *mut aom_write_bit_buffer,
        obu_extn_header: u8,
        tg_size_mi: &mut [i32; 512],
    ) -> i32 {
        let num_tiles = tiles.len() as i32;
        let tg_size_in_tiles = pack_bs_tg_size_in_tiles(num_tiles, num_tg_hdrs);
        let mut tg_idx = 0usize;
        let mut tile_count_in_tg = 0;
        let mut new_tg = 1;
        for (idx, (param, tile_info)) in params.iter_mut().zip(tiles.iter()).enumerate() {
            let tile_idx = idx as i32;
            let tile_size_mi = (tile_info.mi_col_end - tile_info.mi_col_start)
                * (tile_info.mi_row_end - tile_info.mi_row_start);
            tile_count_in_tg += 1;
            let is_last_tile_in_tg =
                i32::from(tile_count_in_tg == tg_size_in_tiles || tile_idx == num_tiles - 1);
            param.curr_tg_hdr_size = 0;
            param.obu_extn_header = obu_extn_header;
            param.saved_wb = saved_wb;
            param.obu_header_size = 0;
            param.is_last_tile_in_tg = is_last_tile_in_tg;
            param.new_tg = new_tg;
            param.tile_col = tile_info.tile_col;
            param.tile_row = tile_info.tile_row;
            param.tile_size_mi = tile_size_mi;
            tg_size_mi[tg_idx] += tile_size_mi;
            if new_tg != 0 {
                new_tg = 0;
            }
            if is_last_tile_in_tg != 0 {
                tile_count_in_tg = 0;
                new_tg = 1;
                tg_idx += 1;
            }
        }
        tg_size_in_tiles
    }

    /// Computes each tile's buffer size and byte offset within `dst` (for non-first
    /// tiles in a tile group; first tiles keep the `dst`/`tile_data_curr` written
    /// by `av1_write_obu_tg_tile_headers`).
    pub(super) fn plan_pack_bs_tile_buffers(
        params: &mut [PackBSParams],
        tg_size_mi: &[i32; 512],
        tg_buf_size: &[usize; 512],
        tg_start_offsets: &[usize; 512],
        tile_dst_offsets: &mut [usize; 512],
    ) {
        let mut tg_idx = 0usize;
        let mut max_buf_size = 0usize;
        let mut remain_buf_size = 0usize;
        let mut cur_dst_offset = 0usize;
        for (idx, param) in params.iter_mut().enumerate() {
            if param.new_tg != 0 {
                max_buf_size = tg_buf_size[tg_idx];
                remain_buf_size = max_buf_size;
                cur_dst_offset = tg_start_offsets[tg_idx];
            }
            let tile_buf_size = bs_chunk_size(
                param.tile_size_mi,
                tg_size_mi[tg_idx],
                &mut remain_buf_size,
                max_buf_size,
                param.is_last_tile_in_tg != 0,
            );
            param.tile_buf_size = if param.new_tg != 0 {
                tile_buf_size.wrapping_add(param.curr_tg_hdr_size as usize)
            } else {
                tile_buf_size
            };
            tile_dst_offsets[idx] = cur_dst_offset;
            cur_dst_offset = cur_dst_offset.wrapping_add(param.tile_buf_size);
            if param.is_last_tile_in_tg != 0 {
                tg_idx += 1;
            }
        }
    }

    #[inline]
    pub(super) fn pack_bs_tile_group_contribution(
        buf_size: usize,
        is_last_tile_in_tg: i32,
    ) -> usize {
        buf_size.wrapping_add(if is_last_tile_in_tg != 0 { 0 } else { 4 })
    }

    // ---- Safe invariant checks ----

    #[inline]
    pub(super) fn check_setjmp_active(setjmp: i32, line: u32, func: &::core::ffi::CStr) {
        c_assert!(
            setjmp != 0,
            c"error->setjmp",
            c"upstream/aom/av1/encoder/ethread.c",
            line,
            func
        );
    }

    #[inline]
    pub(super) fn check_non_null(
        is_non_null: bool,
        expr: &::core::ffi::CStr,
        line: u32,
        func: &::core::ffi::CStr,
    ) {
        c_assert!(
            is_non_null,
            expr,
            c"upstream/aom/av1/encoder/ethread.c",
            line,
            func
        );
    }

    #[inline]
    pub(super) fn check_tile_data_invariants(
        tile_data_non_null: bool,
        allocated_tiles: i32,
        alloc_tile_data: bool,
        alloc_row_mt_mem: bool,
        line_base: u32,
        func: &::core::ffi::CStr,
    ) {
        c_assert!(
            tile_data_non_null || alloc_tile_data,
            c"IMPLIES(cpi->tile_data == NULL, alloc_tile_data)",
            c"upstream/aom/av1/encoder/ethread.c",
            line_base,
            func
        );
        c_assert!(
            tile_data_non_null || allocated_tiles == 0,
            c"IMPLIES(cpi->tile_data == NULL, cpi->allocated_tiles == 0)",
            c"upstream/aom/av1/encoder/ethread.c",
            line_base + 1,
            func
        );
        c_assert!(
            !alloc_tile_data || alloc_row_mt_mem,
            c"IMPLIES(alloc_tile_data, alloc_row_mt_mem)",
            c"upstream/aom/av1/encoder/ethread.c",
            line_base + 6,
            func
        );
    }

    #[inline]
    pub(super) fn check_init_tile_thread_invariants(
        workers_non_null: bool,
        tile_thr_data_non_null: bool,
        num_enc_workers: i32,
        num_workers: i32,
    ) {
        c_assert!(
            workers_non_null,
            c"p_mt_info->workers != NULL",
            c"upstream/aom/av1/encoder/ethread.c",
            964,
            c"av1_init_tile_thread_data"
        );
        c_assert!(
            tile_thr_data_non_null,
            c"p_mt_info->tile_thr_data != NULL",
            c"upstream/aom/av1/encoder/ethread.c",
            965,
            c"av1_init_tile_thread_data"
        );
        c_assert!(
            num_enc_workers <= num_workers,
            c"num_enc_workers <= num_workers",
            c"upstream/aom/av1/encoder/ethread.c",
            970,
            c"av1_init_tile_thread_data"
        );
    }

    #[inline]
    pub(super) fn check_fpmt_frame_count(
        parallel_frame_count: i32,
        num_fp_contexts: i32,
        line: u32,
        func: &::core::ffi::CStr,
    ) {
        c_assert!(
            parallel_frame_count <= num_fp_contexts && parallel_frame_count > 1,
            c"parallel_frame_count <= ppi->num_fp_contexts && parallel_frame_count > 1",
            c"upstream/aom/av1/encoder/ethread.c",
            line,
            func
        );
    }

    #[inline]
    pub(super) fn check_lpf_pipeline_invariants(
        method: LPF_PICK_METHOD,
        loopfilter_control: LOOPFILTER_CONTROL,
    ) {
        c_assert!(
            u32::from(method) == LPF_PICK_FROM_Q,
            c"method == LPF_PICK_FROM_Q",
            c"upstream/aom/av1/encoder/ethread.c",
            1895,
            c"lpf_pipeline_mt_init"
        );
        c_assert!(
            loopfilter_control != LOOPFILTER_SELECTIVELY,
            c"cpi->oxcf.algo_cfg.loopfilter_control != LOOPFILTER_SELECTIVELY",
            c"upstream/aom/av1/encoder/ethread.c",
            1896,
            c"lpf_pipeline_mt_init"
        );
    }

    #[inline]
    pub(super) fn check_lpf_mt_worker_match(
        lpf_opt_level: i32,
        enc_workers: i32,
        lpf_workers: i32,
    ) {
        c_assert!(
            lpf_opt_level == 2,
            c"lpf_opt_level == 2",
            c"upstream/aom/av1/encoder/ethread.c",
            1908,
            c"lpf_pipeline_mt_init"
        );
        c_assert!(
            enc_workers == lpf_workers,
            c"mt_info->num_mod_workers[MOD_ENC] == mt_info->num_mod_workers[MOD_LPF]",
            c"upstream/aom/av1/encoder/ethread.c",
            1916,
            c"lpf_pipeline_mt_init"
        );
    }

    // ---- Safe orchestration for main-thread MT lifecycle & worker hooks ----

    use crate::av1::common::common_data::max_txsize_lookup;
    use crate::av1::encoder::tpl_model::convert_length_to_bsize;
    use ::core::ffi::CStr;

    #[derive(Clone, Copy)]
    pub(super) enum HookKind {
        Enc,
        EncRowMt,
        FpEncRowMt,
        Fpmt,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) enum SyncTarget {
        RowSync,
        TplSync,
        TileRow(i32),
        IntraRow,
    }

    #[derive(Clone, Copy)]
    pub(super) enum SyncPrimSlot {
        EncRowMutex,
        EncRowCond,
        GmMutex,
        TfMutex,
        CdefMutex,
        TplMutex,
        PackBsMutex,
    }

    #[derive(Clone, Copy)]
    pub(super) enum ErrTarget {
        CpiCm,
        Ppi,
    }

    #[derive(Clone, Copy)]
    pub(super) enum ScopeTarget {
        CpiCm,
        FpmtFrame(usize),
    }

    #[derive(Clone, Copy)]
    pub(super) enum AllocSlot {
        Workers(usize),
        TileThrData(usize),
        RowCtx(i32, usize),
        NumTileColsDone(usize),
        Td(i32),
        TdSharedCoeff(i32),
        TdTmpConvDst(i32),
        TdFirstpassCtx(i32),
        TdUpsamplePred(i32, usize),
        TdSmsTree(i32),
        TdHashBuf(i32, usize),
        TdCounts(i32),
        TdPalette(i32),
        TdObmcComp(i32),
        TdTmpPredBuf(i32, usize),
        TdPixelGrad(i32, usize),
        TdSrcVar(i32, usize),
        TdVt64(i32, usize),
        TdTctx(i32),
        ParallelTctx(usize),
    }

    pub(super) enum EthreadOp {
        // Error / assertion queries
        CheckSetjmp(ErrTarget, u32, &'static CStr),
        ReportAllocErr(ErrTarget, &'static CStr, i32),
        InternalErr(ErrTarget, aom_codec_err_t, &'static CStr),
        CopyErrToPpi(ScopeTarget),

        // Sync primitive & row-sync array lifecycle
        EnsurePrim(SyncPrimSlot, &'static CStr, i32),
        AllocSyncStep {
            target: SyncTarget,
            kind: u8, // 0=alloc_m, 1=init_m, 2=dest_m, 3=free_m, 4=alloc_c, 5=init_c, 6=dest_c, 7=free_c, 8=alloc_cols
            idx_or_rows: i32,
        },
        CommitSyncHeader {
            target: SyncTarget,
            rows: i32,
        },
        DestroySyncArrays(SyncTarget),
        FillSyncCols(SyncTarget, usize, i32),

        // Mt-sync init helpers
        QueryInitMtSync,
        ReallocLfSync(i32, i32),
        ReallocLrSync(i32, i32, i32),

        // Worker pool & tile thread data
        QueryInitTileThrData,
        AllocInto(AllocSlot, &'static CStr, i32, &'static CStr),
        SetPrevNumEncWorkers(i32),
        QueryCreateWorkers,
        InitResetSyncWorker(i32),
        TerminateWorker(i32),

        // FPMT
        QueryFpmtCfg,
        ResetParallelCurFrames(i32),
        QueryComputeFpCtx,
        SetModFrameEnc(i32),
        InitParallelFrameCtx,
        QueryFpmtPrepare,
        PrepareFpmtFrame {
            frame_idx: usize,
            worker_off: i32,
            workers_for_frame: i32,
            hook: HookKind,
        },
        SetPNumWorkers(i32),
        LaunchFpmtWorker(i32),
        SyncFpmtWorker(i32),
        RestoreFpmtFrame {
            frame_idx: usize,
            worker_off: i32,
        },
        CopyLastFpmtSyncErr,
        ReleaseScaledRefFpmt(usize),
        DecRefCountsFpmt(i32),

        // Row-MT memory & tile setup
        QueryRowMtDealloc,
        FreeTileRowCtx(i32),
        FinishRowMtDealloc,
        QueryRowMtAlloc,
        CommitRowMtAllocDims(i32, i32),
        FinishRowMtAlloc(i32, i32, i32),
        LaunchWorker(i32),
        SyncWorkers(i32),
        QueryEncAccum,
        AccumEncWorker {
            idx: i32,
            is_intra_only: bool,
            num_planes: i32,
            free_mv: bool,
            free_dv: bool,
        },
        DeallocWorkerMb(i32, i32),
        PrepareEncWorker {
            idx: i32,
            hook: HookKind,
        },
        PrepareFpWorker(i32, HookKind),
        DeallocFpSrcDiff(i32, i32),

        // Encode tiles / LPF pipeline / delta-LF
        QueryTileMt,
        AllocTileData,
        InitTileData,
        InitLpfPipeline(i32),
        QueryRowMtEnc,
        InitRowMtTile(i32, i32, i32),
        InitRowMtRun(i32, i32, usize),
        UpdateDeltaLf,
        QueryFpRowMtEnc,
        InitFpRowMtRun(i32, i32),
        InitFpRowMtTile(i32, i32),

        // TPL / TF / GM / Wiener / CDEF / PackBS
        QueryTplMt,
        InitTplMtRun(i32, i32),
        PrepareTplWorker(i32),
        DeallocTplWorker(i32),
        QueryTfMt,
        PrepareTfWorker(i32, i32),
        AccumDeallocTfWorker(i32, i32),
        QueryGmMt,
        PrepareGmWorker(i32),
        DeallocGmWorker(i32),
        QueryWienerMt,
        PrepareWienerWorker(i32),
        DeallocWienerWorker(i32),
        InitCdefMt,
        BindCdefWorker(i32),
        QueryPackBs,
        PreparePackBsPlan {
            num_tiles: usize,
            num_tg: i32,
            dst_size: usize,
            obu_extn_header: u8,
            num_workers: i32,
        },
        CompactAndAccumPackBs {
            num_tiles: usize,
            num_workers: i32,
        },
    }

    pub(super) enum EthreadOut {
        Unit,
        Bool(bool),
        I32(i32),
        PairI32(i32, i32),
        InitMtSync {
            row_mt: bool,
            lf_need: bool,
            sb_rows: i32,
            num_lf_w: i32,
            lr_need: bool,
            num_rows_lr: i32,
            num_lr_w: i32,
            num_planes: i32,
        },
        InitTileThr {
            num_workers: i32,
            num_enc_workers: i32,
            num_fp_workers: i32,
            is_highbitdepth: i32,
            key_freq_max: i32,
            plane_types: usize,
            src_var_en: bool,
            sb_size: BLOCK_SIZE,
            ppi_sb_size: BLOCK_SIZE,
            var_based_part: bool,
            row_mt: bool,
            num_fp_contexts: i32,
            workers_non_null: bool,
            thr_non_null: bool,
        },
        FpmtCfg {
            cfg: FpmtConfig,
            num_fp_contexts: i32,
        },
        ComputeFpCtx {
            mi_rows: i32,
            mi_cols: i32,
            mib_size_log2: i32,
            width: i32,
            height: i32,
            is_sb_64: bool,
            max_threads: i32,
            tile_cols_cfg: i32,
            tile_rows_cfg: i32,
            cur_num_fp: i32,
        },
        RowMtDealloc {
            tile_cols: i32,
            tile_rows: i32,
            free_row_ctx: bool,
        },
        RowMtAlloc {
            tile_cols: i32,
            tile_rows: i32,
            allocated_tiles: i32,
            sb_rows: i32,
        },
        EncAccum {
            is_intra_only: bool,
            num_planes: i32,
            free_mv: bool,
            free_dv: bool,
        },
        TileMt {
            tile_cols: i32,
            tile_rows: i32,
            allocated_tiles: i32,
            tile_data_non_null: bool,
            num_workers: i32,
        },
        RowMtEnc {
            tile_cols: i32,
            tile_rows: i32,
            allocated_tiles: i32,
            tile_data_non_null: bool,
            sb_rows_in_frame: i32,
            max_sb_rows: i32,
            max_sb_cols: i32,
            alloc_row_mt: bool,
            cdf_update_mode: i32,
            num_workers: i32,
            delta_lf_present: bool,
        },
        FpRowMtEnc {
            tile_cols: i32,
            tile_rows: i32,
            allocated_tiles: i32,
            tile_data_non_null: bool,
            max_mb_rows: i32,
            alloc_row_mt: bool,
            num_workers: i32,
            num_planes: i32,
        },
        TplMt {
            mb_rows: i32,
            sync_rows: i32,
            num_workers: i32,
        },
        TfMt {
            is_highbitdepth: i32,
            num_workers: i32,
        },
        PackBs {
            num_tiles: usize,
            num_tg: i32,
        },
    }

    pub(super) trait EthreadHost {
        fn op(&mut self, op: EthreadOp) -> EthreadOut;
        fn with_scope(&mut self, target: ScopeTarget, body: &mut dyn FnMut(&mut Self)) -> bool;
    }

    pub(super) fn alloc_row_sync_core<H: EthreadHost>(
        host: &mut H,
        target: SyncTarget,
        rows: i32,
        func: &'static CStr,
        mutex_msg: &'static CStr,
        mutex_line: i32,
        mutex_init_msg: &'static CStr,
        cond_msg: &'static CStr,
        cond_line: i32,
        cond_init_msg: &'static CStr,
        cols_msg: &'static CStr,
        cols_line: i32,
    ) {
        host.op(EthreadOp::CheckSetjmp(
            ErrTarget::CpiCm,
            mutex_line as u32,
            func,
        ));
        let mut step = |kind: u8, idx_or_rows: i32| -> bool {
            matches!(
                host.op(EthreadOp::AllocSyncStep {
                    target,
                    kind,
                    idx_or_rows
                }),
                EthreadOut::Bool(true)
            )
        };
        let res = (|| -> Result<(), RowSyncInitFailure> {
            if !step(0, rows) {
                return Err(RowSyncInitFailure::AllocMutex);
            }
            for i in 0..rows {
                if !step(1, i) {
                    for j in 0..i {
                        step(2, j);
                    }
                    step(3, 0);
                    return Err(RowSyncInitFailure::InitMutex);
                }
            }
            if !step(4, rows) {
                for j in 0..rows {
                    step(2, j);
                }
                step(3, 0);
                return Err(RowSyncInitFailure::AllocCond);
            }
            for i in 0..rows {
                if !step(5, i) {
                    for j in 0..i {
                        step(6, j);
                    }
                    step(7, 0);
                    for j in 0..rows {
                        step(2, j);
                    }
                    step(3, 0);
                    return Err(RowSyncInitFailure::InitCond);
                }
            }
            if !step(8, rows) {
                for j in 0..rows {
                    step(6, j);
                }
                step(7, 0);
                for j in 0..rows {
                    step(2, j);
                }
                step(3, 0);
                return Err(RowSyncInitFailure::AllocFinishedCols);
            }
            Ok(())
        })();
        match res {
            Ok(_) => {
                host.op(EthreadOp::CommitSyncHeader { target, rows });
            }
            Err(RowSyncInitFailure::AllocMutex) => {
                host.op(EthreadOp::ReportAllocErr(
                    ErrTarget::CpiCm,
                    mutex_msg,
                    mutex_line,
                ));
            }
            Err(RowSyncInitFailure::InitMutex) => {
                host.op(EthreadOp::InternalErr(
                    ErrTarget::CpiCm,
                    AOM_CODEC_MEM_ERROR,
                    mutex_init_msg,
                ));
            }
            Err(RowSyncInitFailure::AllocCond) => {
                host.op(EthreadOp::ReportAllocErr(
                    ErrTarget::CpiCm,
                    cond_msg,
                    cond_line,
                ));
            }
            Err(RowSyncInitFailure::InitCond) => {
                host.op(EthreadOp::InternalErr(
                    ErrTarget::CpiCm,
                    AOM_CODEC_MEM_ERROR,
                    cond_init_msg,
                ));
            }
            Err(RowSyncInitFailure::AllocFinishedCols) => {
                host.op(EthreadOp::ReportAllocErr(
                    ErrTarget::CpiCm,
                    cols_msg,
                    cols_line,
                ));
            }
        }
    }

    pub(super) fn row_mt_sync_alloc_core<H: EthreadHost>(
        host: &mut H,
        target: SyncTarget,
        rows: i32,
    ) {
        alloc_row_sync_core(
            host,
            target,
            rows,
            c"row_mt_sync_mem_alloc",
            c"Failed to allocate row_mt_sync->mutex_",
            184,
            c"Failed to initialize row_mt_sync->mutex_",
            c"Failed to allocate row_mt_sync->cond_",
            192,
            c"Failed to initialize row_mt_sync->cond_",
            c"Failed to allocate row_mt_sync->num_finished_cols",
            201,
        );
    }

    pub(super) fn row_mt_mem_dealloc_core<H: EthreadHost>(host: &mut H) {
        let EthreadOut::RowMtDealloc {
            tile_cols,
            tile_rows,
            free_row_ctx,
        } = host.op(EthreadOp::QueryRowMtDealloc)
        else {
            unreachable!()
        };
        for tile_row in 0..tile_rows {
            for tile_col in 0..tile_cols {
                let idx = tile_row * tile_cols + tile_col;
                host.op(EthreadOp::DestroySyncArrays(SyncTarget::TileRow(idx)));
                if free_row_ctx {
                    host.op(EthreadOp::FreeTileRowCtx(idx));
                }
            }
        }
        host.op(EthreadOp::FinishRowMtDealloc);
    }

    fn row_mt_mem_alloc_core<H: EthreadHost>(
        host: &mut H,
        max_rows: i32,
        max_cols: i32,
        alloc_row_ctx: i32,
    ) {
        row_mt_mem_dealloc_core(host);
        let EthreadOut::RowMtAlloc {
            tile_cols,
            tile_rows,
            allocated_tiles,
            sb_rows,
        } = host.op(EthreadOp::QueryRowMtAlloc)
        else {
            unreachable!()
        };
        c_assert!(
            allocated_tiles == tile_cols * tile_rows,
            c"cpi->allocated_tiles == tile_cols * tile_rows",
            c"upstream/aom/av1/encoder/ethread.c",
            252,
            c"row_mt_mem_alloc"
        );
        host.op(EthreadOp::CommitRowMtAllocDims(tile_cols, tile_rows));
        for tile_row in 0..tile_rows {
            for tile_col in 0..tile_cols {
                let idx = tile_row * tile_cols + tile_col;
                row_mt_sync_alloc_core(host, SyncTarget::TileRow(idx), max_rows);
                if alloc_row_ctx != 0 {
                    host.op(EthreadOp::AllocInto(
                        AllocSlot::RowCtx(idx, row_ctx_count(max_cols) as usize),
                        c"Failed to allocate this_tile->row_ctx",
                        265,
                        c"row_mt_mem_alloc",
                    ));
                }
            }
        }
        host.op(EthreadOp::AllocInto(
            AllocSlot::NumTileColsDone(sb_rows as usize),
            c"Failed to allocate enc_row_mt->num_tile_cols_done",
            274,
            c"row_mt_mem_alloc",
        ));
        host.op(EthreadOp::FinishRowMtAlloc(max_rows, max_cols - 1, sb_rows));
    }

    pub(super) fn init_mt_sync_core<H: EthreadHost>(host: &mut H, is_first_pass: bool) {
        let ok = host.with_scope(ScopeTarget::CpiCm, &mut |h| {
            let EthreadOut::InitMtSync {
                row_mt,
                lf_need,
                sb_rows,
                num_lf_w,
                lr_need,
                num_rows_lr,
                num_lr_w,
                num_planes,
            } = h.op(EthreadOp::QueryInitMtSync)
            else {
                unreachable!()
            };
            if is_first_pass || row_mt {
                h.op(EthreadOp::EnsurePrim(
                    SyncPrimSlot::EncRowMutex,
                    c"Failed to allocate enc_row_mt->mutex_",
                    859,
                ));
                h.op(EthreadOp::EnsurePrim(
                    SyncPrimSlot::EncRowCond,
                    c"Failed to allocate enc_row_mt->cond_",
                    864,
                ));
            }
            if !is_first_pass {
                h.op(EthreadOp::EnsurePrim(
                    SyncPrimSlot::GmMutex,
                    c"Failed to allocate gm_sync->mutex_",
                    874,
                ));
                h.op(EthreadOp::EnsurePrim(
                    SyncPrimSlot::TfMutex,
                    c"Failed to allocate tf_sync->mutex_",
                    882,
                ));
                h.op(EthreadOp::EnsurePrim(
                    SyncPrimSlot::CdefMutex,
                    c"Failed to allocate cdef_sync->mutex_",
                    890,
                ));
                if lf_need {
                    h.op(EthreadOp::ReallocLfSync(sb_rows, num_lf_w));
                }
                h.op(EthreadOp::EnsurePrim(
                    SyncPrimSlot::TplMutex,
                    c"Failed to allocate tpl_row_mt->mutex_",
                    912,
                ));
                if lr_need {
                    h.op(EthreadOp::ReallocLrSync(num_lr_w, num_rows_lr, num_planes));
                }
                h.op(EthreadOp::EnsurePrim(
                    SyncPrimSlot::PackBsMutex,
                    c"Failed to allocate pack_bs_sync->mutex_",
                    938,
                ));
            }
        });
        if !ok {
            host.op(EthreadOp::CopyErrToPpi(ScopeTarget::CpiCm));
        }
    }

    pub(super) fn init_tile_thread_data_core<H: EthreadHost>(host: &mut H, is_first_pass: bool) {
        let EthreadOut::InitTileThr {
            num_workers,
            num_enc_workers,
            num_fp_workers,
            is_highbitdepth,
            key_freq_max,
            plane_types,
            src_var_en,
            sb_size,
            ppi_sb_size,
            var_based_part,
            row_mt,
            num_fp_contexts,
            workers_non_null,
            thr_non_null,
        } = host.op(EthreadOp::QueryInitTileThrData)
        else {
            unreachable!()
        };
        check_init_tile_thread_invariants(
            workers_non_null,
            thr_non_null,
            num_enc_workers,
            num_workers,
        );
        let f = c"av1_init_tile_thread_data";
        for i in (0..num_workers).rev() {
            if i > 0 {
                host.op(EthreadOp::AllocInto(
                    AllocSlot::Td(i),
                    c"Failed to allocate td",
                    977,
                    f,
                ));
                host.op(EthreadOp::AllocInto(AllocSlot::TdSharedCoeff(i), c"", 0, f));
                host.op(EthreadOp::AllocInto(
                    AllocSlot::TdTmpConvDst(i),
                    c"Failed to allocate td->tmp_conv_dst",
                    986,
                    f,
                ));
                if i < num_fp_workers {
                    host.op(EthreadOp::AllocInto(
                        AllocSlot::TdFirstpassCtx(i),
                        c"Failed to allocate PICK_MODE_CONTEXT",
                        0,
                        f,
                    ));
                }
                host.op(EthreadOp::AllocInto(
                    AllocSlot::TdUpsamplePred(i, upsample_pred_bytes(is_highbitdepth)),
                    c"Failed to allocate td->upsample_pred",
                    1000,
                    f,
                ));
                if !is_first_pass && i < num_enc_workers {
                    host.op(EthreadOp::AllocInto(
                        AllocSlot::TdSmsTree(i),
                        c"Failed to allocate SMS tree",
                        0,
                        f,
                    ));
                    for x in 0..2 {
                        host.op(EthreadOp::AllocInto(
                            AllocSlot::TdHashBuf(i, x),
                            c"Failed to allocate td->hash_value_buffer[x]",
                            1013,
                            f,
                        ));
                    }
                    host.op(EthreadOp::AllocInto(
                        AllocSlot::TdCounts(i),
                        c"Failed to allocate td->counts",
                        1018,
                        f,
                    ));
                    host.op(EthreadOp::AllocInto(
                        AllocSlot::TdPalette(i),
                        c"Failed to allocate td->palette_buffer",
                        1022,
                        f,
                    ));
                    if key_freq_max != 0 {
                        host.op(EthreadOp::AllocInto(AllocSlot::TdObmcComp(i), c"", 0, f));
                        for j in 0..2 {
                            host.op(EthreadOp::AllocInto(
                                AllocSlot::TdTmpPredBuf(i, j),
                                c"Failed to allocate td->tmp_pred_bufs[j]",
                                1038,
                                f,
                            ));
                        }
                    }
                    host.op(EthreadOp::AllocInto(
                        AllocSlot::TdPixelGrad(i, plane_types * (1 << 7) * (1 << 7)),
                        c"Failed to allocate td->pixel_gradient_info",
                        1045,
                        f,
                    ));
                    if src_var_en {
                        host.op(EthreadOp::AllocInto(
                            AllocSlot::TdSrcVar(i, mi_count_in_sb(sb_size)),
                            c"Failed to allocate td->src_var_info_of_4x4_sub_blocks",
                            1055,
                            f,
                        ));
                    }
                    if var_based_part {
                        host.op(EthreadOp::AllocInto(
                            AllocSlot::TdVt64(i, vt64x64_count(ppi_sb_size)),
                            c"Failed to allocate td->vt64x64",
                            1063,
                            f,
                        ));
                    }
                }
            }
            if !is_first_pass && row_mt && i < num_enc_workers {
                if i == 0 {
                    for j in 0..num_fp_contexts as usize {
                        host.op(EthreadOp::AllocInto(
                            AllocSlot::ParallelTctx(j),
                            c"Failed to allocate ppi->parallel_cpi[j]->td.tctx",
                            1073,
                            f,
                        ));
                    }
                } else {
                    host.op(EthreadOp::AllocInto(
                        AllocSlot::TdTctx(i),
                        c"Failed to allocate thread_data->td->tctx",
                        1078,
                        f,
                    ));
                }
            }
        }
        host.op(EthreadOp::SetPrevNumEncWorkers(num_enc_workers));
    }

    pub(super) fn create_workers_core<H: EthreadHost>(host: &mut H, num_workers: i32) {
        let EthreadOut::I32(cur) = host.op(EthreadOp::QueryCreateWorkers) else {
            unreachable!()
        };
        c_assert!(
            cur == 0,
            c"p_mt_info->num_workers == 0",
            c"upstream/aom/av1/encoder/ethread.c",
            1091,
            c"av1_create_workers"
        );
        host.op(EthreadOp::AllocInto(
            AllocSlot::Workers(num_workers as usize),
            c"Failed to allocate p_mt_info->workers",
            1094,
            c"av1_create_workers",
        ));
        host.op(EthreadOp::AllocInto(
            AllocSlot::TileThrData(num_workers as usize),
            c"Failed to allocate p_mt_info->tile_thr_data",
            1098,
            c"av1_create_workers",
        ));
        for i in 0..num_workers {
            let EthreadOut::Bool(ok) = host.op(EthreadOp::InitResetSyncWorker(i)) else {
                unreachable!()
            };
            if !ok {
                host.op(EthreadOp::InternalErr(
                    ErrTarget::Ppi,
                    AOM_CODEC_ERROR,
                    c"Tile encoder thread creation failed",
                ));
            }
        }
    }

    pub(super) fn check_fpmt_config_core<H: EthreadHost>(host: &mut H) -> i32 {
        let EthreadOut::FpmtCfg {
            cfg,
            num_fp_contexts,
        } = host.op(EthreadOp::QueryFpmtCfg)
        else {
            unreachable!()
        };
        if is_fpmt_config(&cfg) {
            return 1;
        }
        if num_fp_contexts > 1 {
            host.op(EthreadOp::ResetParallelCurFrames(num_fp_contexts));
        }
        0
    }

    pub(super) fn compute_num_fp_contexts_core<H: EthreadHost>(host: &mut H) -> i32 {
        host.op(EthreadOp::SetModFrameEnc(0));
        if check_fpmt_config_core(host) == 0 {
            return 1;
        }
        let EthreadOut::ComputeFpCtx {
            mi_rows,
            mi_cols,
            mib_size_log2,
            width,
            height,
            is_sb_64,
            max_threads,
            tile_cols_cfg,
            tile_rows_cfg,
            cur_num_fp,
        } = host.op(EthreadOp::QueryComputeFpCtx)
        else {
            unreachable!()
        };
        let (num_fp_contexts, mod_frame_enc) = compute_num_fp_contexts(
            mi_rows,
            mi_cols,
            mib_size_log2,
            width,
            height,
            is_sb_64,
            max_threads,
            tile_cols_cfg,
            tile_rows_cfg,
            cur_num_fp,
        );
        if num_fp_contexts > 1 {
            host.op(EthreadOp::SetModFrameEnc(mod_frame_enc));
        }
        num_fp_contexts
    }

    fn restore_workers_after_fpmt_core<H: EthreadHost>(
        host: &mut H,
        parallel_frame_count: i32,
        num_fp_contexts: i32,
        num_fpmt_workers_prepared: i32,
    ) {
        check_fpmt_frame_count(
            parallel_frame_count,
            num_fp_contexts,
            1391,
            c"restore_workers_after_fpmt",
        );
        let mut frame_idx = 0usize;
        let mut i = 0;
        while i < num_fpmt_workers_prepared {
            let EthreadOut::I32(nw) = host.op(EthreadOp::RestoreFpmtFrame {
                frame_idx,
                worker_off: i,
            }) else {
                unreachable!()
            };
            frame_idx += 1;
            i += nw;
        }
    }

    pub(super) fn compress_parallel_frames_core<H: EthreadHost>(host: &mut H) {
        let EthreadOut::PairI32(frames_in_parallel_set, ref_map_i32) =
            host.op(EthreadOp::InitParallelFrameCtx)
        else {
            unreachable!()
        };
        let EthreadOut::PairI32(num_workers, num_fp_contexts) =
            host.op(EthreadOp::QueryFpmtPrepare)
        else {
            unreachable!()
        };
        check_fpmt_frame_count(
            frames_in_parallel_set,
            num_fp_contexts,
            1288,
            c"prepare_fpmt_workers",
        );
        let mut frame_idx = 0usize;
        let mut i = 0;
        while i < num_workers {
            let workers_for_frame = compute_num_workers_per_frame(
                num_workers - i,
                frames_in_parallel_set - frame_idx as i32,
            );
            let cur_off = i;
            let cur_fi = frame_idx;
            let ok = host.with_scope(ScopeTarget::FpmtFrame(cur_fi), &mut |h| {
                h.op(EthreadOp::PrepareFpmtFrame {
                    frame_idx: cur_fi,
                    worker_off: cur_off,
                    workers_for_frame,
                    hook: HookKind::Fpmt,
                });
            });
            if !ok {
                restore_workers_after_fpmt_core(
                    host,
                    frames_in_parallel_set,
                    num_fp_contexts,
                    i + workers_for_frame,
                );
                host.op(EthreadOp::CopyErrToPpi(ScopeTarget::FpmtFrame(cur_fi)));
            }
            i += workers_for_frame;
            frame_idx += 1;
        }
        host.op(EthreadOp::SetPNumWorkers(frames_in_parallel_set));
        for w in (0..frames_in_parallel_set).rev() {
            host.op(EthreadOp::LaunchFpmtWorker(w));
        }
        for w in (0..frames_in_parallel_set).rev() {
            host.op(EthreadOp::SyncFpmtWorker(w));
        }
        restore_workers_after_fpmt_core(host, frames_in_parallel_set, num_fp_contexts, num_workers);
        host.op(EthreadOp::CopyLastFpmtSyncErr);
        for f in 0..frames_in_parallel_set as usize {
            host.op(EthreadOp::ReleaseScaledRefFpmt(f));
        }
        host.op(EthreadOp::DecRefCountsFpmt(ref_map_i32));
    }

    pub(super) fn launch_and_sync_workers_core<H: EthreadHost>(host: &mut H, num_workers: i32) {
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::LaunchWorker(i));
        }
        host.op(EthreadOp::SyncWorkers(num_workers));
    }

    fn prepare_and_run_enc_workers<H: EthreadHost>(
        host: &mut H,
        hook: HookKind,
        num_workers: i32,
        delta_lf_present: bool,
    ) {
        let EthreadOut::EncAccum {
            is_intra_only,
            num_planes,
            free_mv,
            free_dv,
        } = host.op(EthreadOp::QueryEncAccum)
        else {
            unreachable!()
        };
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::DeallocWorkerMb(i, num_planes));
        }
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::PrepareEncWorker { idx: i, hook });
        }
        launch_and_sync_workers_core(host, num_workers);
        if delta_lf_present {
            host.op(EthreadOp::UpdateDeltaLf);
        }
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::AccumEncWorker {
                idx: i,
                is_intra_only,
                num_planes,
                free_mv,
                free_dv,
            });
        }
    }

    pub(super) fn encode_tiles_mt_core<H: EthreadHost>(host: &mut H) {
        let EthreadOut::TileMt {
            tile_cols,
            tile_rows,
            allocated_tiles,
            tile_data_non_null,
            num_workers,
        } = host.op(EthreadOp::QueryTileMt)
        else {
            unreachable!()
        };
        c_assert!(
            tile_data_non_null || allocated_tiles == 0,
            c"IMPLIES(cpi->tile_data == NULL, cpi->allocated_tiles == 0)",
            c"upstream/aom/av1/encoder/ethread.c",
            1761,
            c"av1_encode_tiles_mt"
        );
        if allocated_tiles != tile_cols * tile_rows {
            host.op(EthreadOp::AllocTileData);
        }
        host.op(EthreadOp::InitTileData);
        prepare_and_run_enc_workers(host, HookKind::Enc, num_workers, false);
    }

    pub(super) fn encode_tiles_row_mt_core<H: EthreadHost>(host: &mut H) {
        let EthreadOut::RowMtEnc {
            tile_cols,
            tile_rows,
            allocated_tiles,
            tile_data_non_null,
            sb_rows_in_frame,
            max_sb_rows,
            max_sb_cols,
            alloc_row_mt,
            cdf_update_mode,
            num_workers,
            delta_lf_present,
        } = host.op(EthreadOp::QueryRowMtEnc)
        else {
            unreachable!()
        };
        let alloc_tile_data = allocated_tiles != tile_cols * tile_rows;
        check_tile_data_invariants(
            tile_data_non_null,
            allocated_tiles,
            alloc_tile_data,
            alloc_row_mt,
            1952,
            c"av1_encode_tiles_row_mt",
        );
        if alloc_tile_data {
            host.op(EthreadOp::AllocTileData);
        }
        if alloc_row_mt {
            row_mt_mem_alloc_core(host, max_sb_rows, max_sb_cols, cdf_update_mode);
        }
        host.op(EthreadOp::InitLpfPipeline(num_workers));
        host.op(EthreadOp::InitTileData);
        host.op(EthreadOp::InitRowMtRun(
            tile_cols * tile_rows,
            num_workers,
            sb_rows_in_frame as usize,
        ));
        for tile_row in 0..tile_rows {
            for tile_col in 0..tile_cols {
                host.op(EthreadOp::InitRowMtTile(
                    tile_row * tile_cols + tile_col,
                    tile_row,
                    max_sb_rows,
                ));
            }
        }
        prepare_and_run_enc_workers(host, HookKind::EncRowMt, num_workers, delta_lf_present);
    }

    pub(super) fn fp_encode_tiles_row_mt_core<H: EthreadHost>(host: &mut H) {
        let EthreadOut::FpRowMtEnc {
            tile_cols,
            tile_rows,
            allocated_tiles,
            tile_data_non_null,
            max_mb_rows,
            alloc_row_mt,
            num_workers,
            num_planes,
        } = host.op(EthreadOp::QueryFpRowMtEnc)
        else {
            unreachable!()
        };
        let alloc_tile_data = allocated_tiles != tile_cols * tile_rows;
        check_tile_data_invariants(
            tile_data_non_null,
            allocated_tiles,
            alloc_tile_data,
            alloc_row_mt,
            2031,
            c"av1_fp_encode_tiles_row_mt",
        );
        if alloc_tile_data {
            host.op(EthreadOp::AllocTileData);
        }
        if alloc_row_mt {
            row_mt_mem_alloc_core(host, max_mb_rows, -1, 0);
        }
        host.op(EthreadOp::InitTileData);
        host.op(EthreadOp::InitFpRowMtRun(
            tile_cols * tile_rows,
            num_workers,
        ));
        for tile_row in 0..tile_rows {
            for tile_col in 0..tile_cols {
                host.op(EthreadOp::InitFpRowMtTile(
                    tile_row * tile_cols + tile_col,
                    max_mb_rows,
                ));
            }
        }
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::PrepareFpWorker(i, HookKind::FpEncRowMt));
        }
        launch_and_sync_workers_core(host, num_workers);
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::DeallocFpSrcDiff(i, num_planes));
        }
    }

    pub(super) fn mc_flow_dispenser_mt_core<H: EthreadHost>(host: &mut H) {
        let EthreadOut::TplMt {
            mb_rows,
            sync_rows,
            num_workers,
        } = host.op(EthreadOp::QueryTplMt)
        else {
            unreachable!()
        };
        if mb_rows != sync_rows {
            host.op(EthreadOp::DestroySyncArrays(SyncTarget::TplSync));
            alloc_row_sync_core(
                host,
                SyncTarget::TplSync,
                mb_rows,
                c"av1_tpl_alloc",
                c"Failed to allocate tpl_sync->mutex_",
                2262,
                c"Failed to initialize tpl_sync->mutex_",
                c"Failed to allocate tpl_sync->cond_",
                2269,
                c"Failed to initialize tpl_sync->cond_",
                c"Failed to allocate tpl_sync->num_finished_cols",
                2277,
            );
        }
        host.op(EthreadOp::InitTplMtRun(num_workers, mb_rows));
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::PrepareTplWorker(i));
        }
        launch_and_sync_workers_core(host, num_workers);
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::DeallocTplWorker(i));
        }
    }

    pub(super) fn tf_do_filtering_mt_core<H: EthreadHost>(host: &mut H) {
        let EthreadOut::TfMt {
            is_highbitdepth,
            num_workers,
        } = host.op(EthreadOp::QueryTfMt)
        else {
            unreachable!()
        };
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::PrepareTfWorker(i, is_highbitdepth));
        }
        launch_and_sync_workers_core(host, num_workers);
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::AccumDeallocTfWorker(i, is_highbitdepth));
        }
    }

    pub(super) fn global_motion_estimation_mt_core<H: EthreadHost>(host: &mut H) {
        let EthreadOut::I32(num_workers) = host.op(EthreadOp::QueryGmMt) else {
            unreachable!()
        };
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::PrepareGmWorker(i));
        }
        launch_and_sync_workers_core(host, num_workers);
        for j in 0..num_workers {
            host.op(EthreadOp::DeallocGmWorker(j));
        }
    }

    pub(super) fn calc_mb_wiener_var_mt_core<H: EthreadHost>(host: &mut H, num_workers: i32) {
        let EthreadOut::I32(mi_rows) = host.op(EthreadOp::QueryWienerMt) else {
            unreachable!()
        };
        row_mt_sync_alloc_core(host, SyncTarget::IntraRow, mi_rows);
        host.op(EthreadOp::FillSyncCols(
            SyncTarget::IntraRow,
            mi_rows as usize,
            num_workers,
        ));
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::PrepareWienerWorker(i));
        }
        launch_and_sync_workers_core(host, num_workers);
        host.op(EthreadOp::DestroySyncArrays(SyncTarget::IntraRow));
        for j in 0..num_workers {
            host.op(EthreadOp::DeallocWienerWorker(j));
        }
    }

    pub(super) fn write_tile_obu_mt_core<H: EthreadHost>(
        host: &mut H,
        dst_size: usize,
        obu_extn_header: u8,
        num_workers: i32,
    ) {
        let EthreadOut::PackBs { num_tiles, num_tg } = host.op(EthreadOp::QueryPackBs) else {
            unreachable!()
        };
        c_assert!(
            dst_size > 0,
            c"dst_size > 0",
            c"upstream/aom/av1/encoder/ethread.c",
            3013,
            c"init_tile_pack_bs_params"
        );
        host.op(EthreadOp::PreparePackBsPlan {
            num_tiles,
            num_tg,
            dst_size,
            obu_extn_header,
            num_workers,
        });
        launch_and_sync_workers_core(host, num_workers);
        host.op(EthreadOp::CompactAndAccumPackBs {
            num_tiles,
            num_workers,
        });
    }

    pub(super) fn cdef_mse_calc_frame_mt_core<H: EthreadHost>(host: &mut H) {
        let EthreadOut::I32(num_workers) = host.op(EthreadOp::InitCdefMt) else {
            unreachable!()
        };
        for i in (0..num_workers).rev() {
            host.op(EthreadOp::BindCdefWorker(i));
        }
        launch_and_sync_workers_core(host, num_workers);
    }

    // ---- Safe worker-hook state machines ----

    pub(super) enum WorkerOp {
        // Row-MT & FP Row-MT
        QueryRowEncInit(bool),
        AllocPcRoot,
        FreePcRoot,
        AcquireRowJob {
            cur_tile_id: i32,
            step: i32,
            is_firstpass: bool,
            fp_block_size: BLOCK_SIZE,
        },
        RunFpRow {
            tile_id: i32,
            mi_row: i32,
            unit_h_log2: i32,
            fp_block_size: BLOCK_SIZE,
        },
        RunEncSbRow {
            tile_id: i32,
            mi_row: i32,
            mib_size_log2: i32,
        },
        RunPipelinedLpf(i32),
        AbortRowMt {
            is_firstpass: bool,
            do_lpf: bool,
        },
        // Tile-MT
        QueryTileEncInit,
        RunTileEnc(i32, i32, i32),
        // TPL
        QueryTplInit,
        RunTplRow {
            mi_row: i32,
            mi_rows: i32,
            mi_height: i32,
            bsize: BLOCK_SIZE,
            tx_size: TX_SIZE,
        },
        AbortTpl,
        // TF
        TfSaveAndSetup,
        TfNextJob,
        TfRunRow(i32),
        TfRestore,
        AbortTf,
        // GM
        QueryGmInit,
        GmNextJob {
            cur_dir: i32,
            prune: bool,
        },
        GmRunRef {
            ref_buf_idx: i32,
            cur_dir: i32,
            prune: bool,
        },
        AbortGm,
        // Wiener
        QueryWienerInit,
        WienerNextJob(i32, i32),
        WienerRunRow(i32),
        AbortWiener(i32),
        // PackBS
        PackBsNextJob,
        PackBsRunTile(i32),
        AbortPackBs,
        // CDEF
        CdefNextJob,
        CdefRunBlock(i32, i32, i32),
        AbortCdef,
    }

    pub(super) enum WorkerOut {
        Unit,
        I32(i32),
        OptI32(Option<i32>),
        RowEncInit {
            cur_tile_id: i32,
            mib_size: i32,
            mib_size_log2: i32,
            fp_block_size: BLOCK_SIZE,
            do_lpf: bool,
        },
        RowJob {
            exit: bool,
            tile_id: i32,
            mi_row: Option<i32>,
            tile_mi_row_end: i32,
        },
        TileEncInit {
            start: i32,
            num_tiles: i32,
            tile_cols: i32,
            num_workers: i32,
        },
        TplInit {
            start: i32,
            mi_rows: i32,
            num_active_workers: i32,
            tpl_bsize_1d: u8,
        },
        GmInit {
            cur_dir: i32,
            prune: bool,
        },
        GmJob(Option<i32>, i32),
        WienerInit {
            mi_rows: i32,
            mb_step: i32,
        },
        CdefJob(Option<(i32, i32, i32)>),
    }

    pub(super) trait WorkerHost {
        fn wop(&mut self, op: WorkerOp) -> WorkerOut;
        fn with_worker_scope(
            &mut self,
            body: &mut dyn FnMut(&mut Self) -> i32,
            on_err: &mut dyn FnMut(&mut Self) -> i32,
        ) -> i32;
    }

    pub(super) fn run_fp_enc_row_mt_hook<H: WorkerHost>(host: &mut H) -> i32 {
        host.with_worker_scope(
            &mut |h| {
                let WorkerOut::RowEncInit {
                    mut cur_tile_id,
                    fp_block_size,
                    ..
                } = h.wop(WorkerOp::QueryRowEncInit(true))
                else {
                    unreachable!()
                };
                c_assert!(
                    cur_tile_id != -1,
                    c"cur_tile_id != -1",
                    c"upstream/aom/av1/encoder/ethread.c",
                    471,
                    c"fp_enc_row_mt_worker_hook"
                );
                let unit_height = i32::from(mi_size_high[fp_block_size as usize]);
                let unit_h_log2 = i32::from(mi_size_high_log2[fp_block_size as usize]);
                loop {
                    let WorkerOut::RowJob {
                        tile_id,
                        mi_row,
                        tile_mi_row_end,
                        ..
                    } = h.wop(WorkerOp::AcquireRowJob {
                        cur_tile_id,
                        step: unit_height,
                        is_firstpass: true,
                        fp_block_size,
                    })
                    else {
                        unreachable!()
                    };
                    cur_tile_id = tile_id;
                    let Some(current_mi_row) = mi_row else {
                        break;
                    };
                    c_assert!(
                        current_mi_row != -1 && current_mi_row < tile_mi_row_end,
                        c"current_mi_row != -1 && current_mi_row < this_tile->tile_info.mi_row_end",
                        c"upstream/aom/av1/encoder/ethread.c",
                        502,
                        c"fp_enc_row_mt_worker_hook"
                    );
                    h.wop(WorkerOp::RunFpRow {
                        tile_id: cur_tile_id,
                        mi_row: current_mi_row,
                        unit_h_log2,
                        fp_block_size,
                    });
                }
                1
            },
            &mut |h| {
                h.wop(WorkerOp::AbortRowMt {
                    is_firstpass: true,
                    do_lpf: false,
                });
                0
            },
        )
    }

    pub(super) fn run_enc_row_mt_hook<H: WorkerHost>(host: &mut H) -> i32 {
        let WorkerOut::RowEncInit {
            mut cur_tile_id,
            mib_size,
            mib_size_log2,
            fp_block_size,
            do_lpf,
        } = host.wop(WorkerOp::QueryRowEncInit(false))
        else {
            unreachable!()
        };
        host.with_worker_scope(
            &mut |h| {
                h.wop(WorkerOp::AllocPcRoot);
                c_assert!(
                    cur_tile_id != -1,
                    c"cur_tile_id != -1",
                    c"upstream/aom/av1/encoder/ethread.c",
                    653,
                    c"enc_row_mt_worker_hook"
                );
                loop {
                    let WorkerOut::RowJob {
                        exit,
                        tile_id,
                        mi_row,
                        tile_mi_row_end,
                    } = h.wop(WorkerOp::AcquireRowJob {
                        cur_tile_id,
                        step: mib_size,
                        is_firstpass: false,
                        fp_block_size,
                    })
                    else {
                        unreachable!()
                    };
                    cur_tile_id = tile_id;
                    if exit {
                        return 1;
                    }
                    let Some(current_mi_row) = mi_row else {
                        break;
                    };
                    c_assert!(
                        current_mi_row != -1 && current_mi_row <= tile_mi_row_end,
                        c"current_mi_row != -1 && current_mi_row <= tile_info->mi_row_end",
                        c"upstream/aom/av1/encoder/ethread.c",
                        703,
                        c"enc_row_mt_worker_hook"
                    );
                    h.wop(WorkerOp::RunEncSbRow {
                        tile_id: cur_tile_id,
                        mi_row: current_mi_row,
                        mib_size_log2,
                    });
                }
                if do_lpf {
                    h.wop(WorkerOp::RunPipelinedLpf(mib_size_log2));
                }
                h.wop(WorkerOp::FreePcRoot);
                1
            },
            &mut |h| {
                h.wop(WorkerOp::AbortRowMt {
                    is_firstpass: false,
                    do_lpf,
                });
                0
            },
        )
    }

    pub(super) fn run_enc_tile_hook<H: WorkerHost>(host: &mut H) -> i32 {
        host.with_worker_scope(
            &mut |h| {
                h.wop(WorkerOp::AllocPcRoot);
                let WorkerOut::TileEncInit {
                    start,
                    num_tiles,
                    tile_cols,
                    num_workers,
                } = h.wop(WorkerOp::QueryTileEncInit)
                else {
                    unreachable!()
                };
                let mut t = start;
                while t < num_tiles {
                    let (tile_row, tile_col) = tile_coords(t, tile_cols);
                    h.wop(WorkerOp::RunTileEnc(t, tile_row, tile_col));
                    t += num_workers;
                }
                h.wop(WorkerOp::FreePcRoot);
                1
            },
            &mut |_| 0,
        )
    }

    pub(super) fn run_tpl_hook<H: WorkerHost>(host: &mut H) -> i32 {
        host.with_worker_scope(
            &mut |h| {
                let WorkerOut::TplInit {
                    start,
                    mi_rows,
                    num_active_workers,
                    tpl_bsize_1d,
                } = h.wop(WorkerOp::QueryTplInit)
                else {
                    unreachable!()
                };
                let bsize = convert_length_to_bsize(i32::from(tpl_bsize_1d));
                let tx_size = max_txsize_lookup[bsize as usize];
                let mi_height = i32::from(mi_size_high[bsize as usize]);
                let mut mi_row = start * mi_height;
                while mi_row < mi_rows {
                    h.wop(WorkerOp::RunTplRow {
                        mi_row,
                        mi_rows,
                        mi_height,
                        bsize,
                        tx_size,
                    });
                    mi_row += num_active_workers * mi_height;
                }
                1
            },
            &mut |h| {
                h.wop(WorkerOp::AbortTpl);
                0
            },
        )
    }

    pub(super) fn run_tf_hook<H: WorkerHost>(host: &mut H) -> i32 {
        host.with_worker_scope(
            &mut |h| {
                let WorkerOut::I32(num_planes) = h.wop(WorkerOp::TfSaveAndSetup) else {
                    unreachable!()
                };
                c_assert!(
                    (1..=3).contains(&num_planes),
                    c"num_planes >= 1 && num_planes <= MAX_MB_PLANE",
                    c"upstream/aom/av1/encoder/ethread.c",
                    2444,
                    c"tf_worker_hook"
                );
                while let WorkerOut::OptI32(Some(row)) = h.wop(WorkerOp::TfNextJob) {
                    h.wop(WorkerOp::TfRunRow(row));
                }
                h.wop(WorkerOp::TfRestore);
                1
            },
            &mut |h| {
                h.wop(WorkerOp::AbortTf);
                0
            },
        )
    }

    pub(super) fn run_gm_hook<H: WorkerHost>(host: &mut H) -> i32 {
        host.with_worker_scope(
            &mut |h| {
                let WorkerOut::GmInit { mut cur_dir, prune } = h.wop(WorkerOp::QueryGmInit) else {
                    unreachable!()
                };
                loop {
                    let WorkerOut::GmJob(job, next_dir) =
                        h.wop(WorkerOp::GmNextJob { cur_dir, prune })
                    else {
                        unreachable!()
                    };
                    cur_dir = next_dir;
                    let Some(ref_buf_idx) = job else {
                        break;
                    };
                    h.wop(WorkerOp::GmRunRef {
                        ref_buf_idx,
                        cur_dir,
                        prune,
                    });
                }
                1
            },
            &mut |h| {
                h.wop(WorkerOp::AbortGm);
                0
            },
        )
    }

    pub(super) fn run_wiener_hook<H: WorkerHost>(host: &mut H) -> i32 {
        let WorkerOut::WienerInit { mi_rows, mb_step } = host.wop(WorkerOp::QueryWienerInit) else {
            unreachable!()
        };
        host.with_worker_scope(
            &mut |h| {
                while let WorkerOut::OptI32(Some(row)) =
                    h.wop(WorkerOp::WienerNextJob(mi_rows, mb_step))
                {
                    h.wop(WorkerOp::WienerRunRow(row));
                }
                1
            },
            &mut |h| {
                h.wop(WorkerOp::AbortWiener(mb_step));
                0
            },
        )
    }

    pub(super) fn run_pack_bs_hook<H: WorkerHost>(host: &mut H) -> i32 {
        host.with_worker_scope(
            &mut |h| {
                while let WorkerOut::OptI32(Some(tile_idx)) = h.wop(WorkerOp::PackBsNextJob) {
                    h.wop(WorkerOp::PackBsRunTile(tile_idx));
                }
                1
            },
            &mut |h| {
                h.wop(WorkerOp::AbortPackBs);
                0
            },
        )
    }

    pub(super) fn run_cdef_hook<H: WorkerHost>(host: &mut H) -> i32 {
        host.with_worker_scope(
            &mut |h| {
                while let WorkerOut::CdefJob(Some((fbr, fbc, sb_count))) =
                    h.wop(WorkerOp::CdefNextJob)
                {
                    h.wop(WorkerOp::CdefRunBlock(fbr, fbc, sb_count));
                }
                1
            },
            &mut |h| {
                h.wop(WorkerOp::AbortCdef);
                0
            },
        )
    }
}

// ---- Narrow, SAFETY-documented C-ABI boundary & host implementations ----

mod raw_host {
    use ::core::ffi::{c_void, CStr};
    use ::core::marker::PhantomData;
    use ::core::mem::{self, MaybeUninit};
    use ::core::ptr;
    use ::core::slice;

    use super::core;
    use super::*;

    pub(super) struct PackBsCtx {
        params: *mut PackBSParams,
        dst: *mut u8,
        dst_size: usize,
        fh: *const FrameHeaderInfo,
        saved_wb: *mut aom_write_bit_buffer,
        total_size: *mut u32,
        largest_tile: *mut i32,
        max_tile_size: *mut u32,
        obu_hdr_size: *mut u32,
        tile_data_start: *mut *mut u8,
    }

    impl PackBsCtx {
        #[allow(clippy::too_many_arguments)]
        pub(super) fn new(
            params: *mut PackBSParams,
            dst: *mut u8,
            dst_size: usize,
            fh: *const FrameHeaderInfo,
            saved_wb: *mut aom_write_bit_buffer,
            total_size: *mut u32,
            largest_tile: *mut i32,
            max_tile_size: *mut u32,
            obu_hdr_size: *mut u32,
            tile_data_start: *mut *mut u8,
        ) -> Self {
            Self {
                params,
                dst,
                dst_size,
                fh,
                saved_wb,
                total_size,
                largest_tile,
                max_tile_size,
                obu_hdr_size,
                tile_data_start,
            }
        }
    }

    pub(super) enum RawEthreadInit {
        Cpi(*mut AV1_COMP),
        Ppi(
            *mut AV1_PRIMARY,
            *const AV1EncoderConfig,
            *mut AV1_COMP_DATA,
        ),
        Sync(*mut AV1EncRowMultiThreadSync, *mut AV1TplRowMultiThreadSync),
        PackBs(*mut AV1_COMP, PackBsCtx),
        #[cfg(test)]
        TestRowSync(*mut AV1EncRowMultiThreadSync, *mut AV1_COMMON),
        #[cfg(test)]
        TestTplSync(*mut AV1TplRowMultiThreadSync, *mut aom_internal_error_info),
        #[cfg(test)]
        TestMt(*mut MultiThreadInfo, *mut AV1_COMMON),
    }

    struct SyncAllocState {
        target: core::SyncTarget,
        mutex_cap: i32,
        cond_cap: i32,
        cols_cap: i32,
        mutex_inited: Vec<bool>,
        cond_inited: Vec<bool>,
    }

    /// Private main-thread FFI host. Only constructed inside `unsafe` entry points
    /// whose callers guarantee exclusive main-thread access while workers are idle.
    pub(super) struct RawEthreadHost<'a> {
        cpi: *mut AV1_COMP,
        ppi: *mut AV1_PRIMARY,
        oxcf: *const AV1EncoderConfig,
        row_sync: *mut AV1EncRowMultiThreadSync,
        tpl_sync: *mut AV1TplRowMultiThreadSync,
        first_cpi_data: *mut AV1_COMP_DATA,
        fpmt_err: *const aom_internal_error_info,
        mt_override: *mut MultiThreadInfo,
        cm_override: *mut AV1_COMMON,
        err_override: *mut aom_internal_error_info,
        pack: Option<PackBsCtx>,
        pack_planned: Option<(usize, i32)>,
        sync_states: Vec<SyncAllocState>,
        workers_cap: Option<usize>,
        tile_thr_data_cap: Option<usize>,
        workers_inited: Vec<bool>,
        num_tile_cols_done_cap: Option<usize>,
        fpmt_prepared: [bool; MAX_PARALLEL_FRAMES as usize],
        _borrow: PhantomData<&'a ()>,
    }

    impl<'a> RawEthreadHost<'a> {
        // SAFETY: caller guarantees every non-null pointer in `init` is valid,
        // aligned, and exclusively accessible on the calling thread for `'a`.
        pub(super) unsafe fn new(init: RawEthreadInit) -> Self {
            let mut h = Self {
                cpi: ptr::null_mut(),
                ppi: ptr::null_mut(),
                oxcf: ptr::null(),
                row_sync: ptr::null_mut(),
                tpl_sync: ptr::null_mut(),
                first_cpi_data: ptr::null_mut(),
                fpmt_err: ptr::null(),
                mt_override: ptr::null_mut(),
                cm_override: ptr::null_mut(),
                err_override: ptr::null_mut(),
                pack: None,
                pack_planned: None,
                sync_states: Vec::new(),
                workers_cap: None,
                tile_thr_data_cap: None,
                workers_inited: Vec::new(),
                num_tile_cols_done_cap: None,
                fpmt_prepared: [false; MAX_PARALLEL_FRAMES as usize],
                _borrow: PhantomData,
            };
            match init {
                RawEthreadInit::Cpi(cpi) => h.cpi = cpi,
                RawEthreadInit::Ppi(ppi, oxcf, d) => {
                    h.ppi = ppi;
                    h.oxcf = oxcf;
                    h.first_cpi_data = d;
                }
                RawEthreadInit::Sync(rs, ts) => {
                    h.row_sync = rs;
                    h.tpl_sync = ts;
                }
                RawEthreadInit::PackBs(cpi, ctx) => {
                    h.cpi = cpi;
                    h.pack = Some(ctx);
                }
                #[cfg(test)]
                RawEthreadInit::TestRowSync(rs, cm) => {
                    h.row_sync = rs;
                    h.cm_override = cm;
                }
                #[cfg(test)]
                RawEthreadInit::TestTplSync(ts, e) => {
                    h.tpl_sync = ts;
                    h.err_override = e;
                }
                #[cfg(test)]
                RawEthreadInit::TestMt(mt, cm) => {
                    h.mt_override = mt;
                    h.cm_override = cm;
                }
            }
            h
        }

        fn sync_state(&self, target: core::SyncTarget) -> Option<&SyncAllocState> {
            self.sync_states.iter().find(|s| s.target == target)
        }

        fn sync_state_mut(&mut self, target: core::SyncTarget) -> Option<&mut SyncAllocState> {
            self.sync_states.iter_mut().find(|s| s.target == target)
        }

        fn hook_fn(kind: core::HookKind) -> AVxWorkerHook {
            Some(match kind {
                core::HookKind::Enc => enc_worker_hook,
                core::HookKind::EncRowMt => enc_row_mt_worker_hook,
                core::HookKind::FpEncRowMt => fp_enc_row_mt_worker_hook,
                core::HookKind::Fpmt => get_compressed_data_hook,
            })
        }

        fn with_cpi_mut<R>(&mut self, f: impl FnOnce(&mut AV1_COMP) -> R) -> R {
            assert!(
                !self.cpi.is_null(),
                "RawEthreadHost mode mismatch: cpi required"
            );
            // SAFETY: workers are idle on this frame's `cpi`; borrow ends before any FFI or worker launch.
            let cpi = unsafe { &mut *self.cpi };
            f(cpi)
        }

        fn with_ppi_mut<R>(
            &mut self,
            f: impl FnOnce(&mut AV1_PRIMARY, Option<&AV1EncoderConfig>) -> R,
        ) -> R {
            assert!(
                !self.ppi.is_null(),
                "RawEthreadHost mode mismatch: ppi required"
            );
            // SAFETY: non-FPMT primary main-thread call when no FPMT workers are active.
            let (ppi, oxcf) =
                unsafe { (&mut *self.ppi, (!self.oxcf.is_null()).then(|| &*self.oxcf)) };
            f(ppi, oxcf)
        }

        fn with_cpi_td_mut<R>(
            &mut self,
            i: i32,
            f: impl FnOnce(&mut AV1_COMP, Option<&mut ThreadData>) -> R,
        ) -> R {
            assert!(
                !self.cpi.is_null(),
                "RawEthreadHost mode mismatch: cpi required"
            );
            // SAFETY: `i` is bounds-checked; for `i > 0`, `original_td` is a disjoint heap `ThreadData`.
            unsafe {
                let cpi = &mut *self.cpi;
                assert!(i >= 0 && i < cpi.mt_info.num_workers, "ethread worker OOB");
                let td = if i == 0 {
                    None
                } else {
                    assert!(!cpi.mt_info.tile_thr_data.is_null(), "null tile_thr_data");
                    let otd = (*cpi.mt_info.tile_thr_data.offset(i as isize)).original_td;
                    assert!(!otd.is_null(), "null original_td");
                    Some(&mut *otd)
                };
                f(cpi, td)
            }
        }

        fn with_ppi_td_mut<R>(&mut self, i: i32, f: impl FnOnce(&mut ThreadData) -> R) -> R {
            assert!(
                !self.ppi.is_null(),
                "RawEthreadHost mode mismatch: ppi required"
            );
            // SAFETY: `i` is bounds-checked in `1..num_workers`; `tile_thr_data[i].td` is exclusively owned.
            let td = unsafe {
                let p = &raw const (*self.ppi).p_mt_info;
                assert!(
                    i > 0 && i < (*p).num_workers && !(*p).tile_thr_data.is_null(),
                    "ethread worker OOB"
                );
                let td_p = (*(*p).tile_thr_data.offset(i as isize)).td;
                assert!(!td_p.is_null(), "null worker td");
                &mut *td_p
            };
            f(td)
        }

        fn with_tile_mut<R>(
            &mut self,
            idx: i32,
            f: impl FnOnce(&mut AV1_COMP, &mut TileDataEnc) -> R,
        ) -> R {
            assert!(
                !self.cpi.is_null(),
                "RawEthreadHost mode mismatch: cpi required"
            );
            // SAFETY: `idx` is bounds-checked in `0..allocated_tiles`; `tile_data` is disjoint from `*cpi`.
            unsafe {
                let cpi = &mut *self.cpi;
                assert!(
                    idx >= 0 && idx < cpi.allocated_tiles && !cpi.tile_data.is_null(),
                    "ethread tile OOB"
                );
                let t = &mut *cpi.tile_data.offset(idx as isize);
                f(cpi, t)
            }
        }

        fn alloc_checked(
            &mut self,
            bytes: usize,
            align: usize,
            zero: bool,
            target: core::ErrTarget,
            msg: &'static CStr,
            line: i32,
            func: &'static CStr,
        ) -> *mut c_void {
            let sj = self.ffi_main(MainFfi::GetSetjmp(target)).0;
            core::check_setjmp_active(sj, line as u32, func);
            let p = if zero {
                aom_calloc(bytes, 1)
            } else if align == 0 {
                aom_malloc(bytes)
            } else {
                aom_memalign(align, bytes)
            };
            if p.is_null() {
                self.ffi_main(MainFfi::ReportAlloc(target, msg, line));
                unreachable!()
            }
            p
        }

        fn check_ffi_host(&self, act: &MainFfi) {
            match act {
                MainFfi::GetSetjmp(t)
                | MainFfi::ReportAlloc(t, ..)
                | MainFfi::InternalErr(t, ..) => match t {
                    core::ErrTarget::CpiCm => assert!(
                        !self.err_override.is_null()
                            || !self.cm_override.is_null()
                            || !self.cpi.is_null(),
                        "ethread host missing cpi/cm/err"
                    ),
                    core::ErrTarget::Ppi => {
                        assert!(!self.ppi.is_null(), "ethread host missing ppi")
                    }
                },
                MainFfi::CopyErrToPpi(core::ScopeTarget::CpiCm) => {
                    assert!(!self.cpi.is_null(), "CopyErrToPpi(CpiCm) null cpi")
                }
                MainFfi::CopyErrToPpi(core::ScopeTarget::FpmtFrame(fi)) => assert!(
                    !self.ppi.is_null() && *fi < MAX_PARALLEL_FRAMES as usize,
                    "CopyErrToPpi(FpmtFrame) null ppi or OOB"
                ),
                MainFfi::InitCondOrMutex(_, p) => assert!(
                    !self.cpi.is_null() && !p.is_null(),
                    "InitCondOrMutex null cpi or ptr"
                ),
                MainFfi::SyncStep(target, ..) => match target {
                    core::SyncTarget::RowSync => {
                        assert!(!self.row_sync.is_null(), "SyncStep(RowSync) null row_sync")
                    }
                    core::SyncTarget::TplSync => assert!(
                        !self.tpl_sync.is_null() || !self.cpi.is_null(),
                        "SyncStep(TplSync) null tpl_sync/cpi"
                    ),
                    core::SyncTarget::TileRow(_) | core::SyncTarget::IntraRow => {
                        assert!(!self.cpi.is_null(), "SyncStep null cpi")
                    }
                },
                MainFfi::FillI32(p, len, _) => {
                    assert!(*len == 0 || !p.is_null(), "FillI32 null ptr")
                }
                MainFfi::FreePtr(_) => {}
                MainFfi::ReallocLf(..)
                | MainFfi::ReallocLr(..)
                | MainFfi::CpiHelpers(..)
                | MainFfi::BindWorker(..)
                | MainFfi::WorkerMbOp(..)
                | MainFfi::DeltaLfSb(..)
                | MainFfi::PackBsStep(..)
                | MainFfi::PackBsCompact(..)
                | MainFfi::InitTplSyncRun(..)
                | MainFfi::FillIntraSync(..) => {
                    assert!(
                        !self.cpi.is_null(),
                        "RawEthreadHost mode mismatch: null cpi"
                    )
                }
                MainFfi::AllocTdSub(..)
                | MainFfi::FpmtBindRestore(..)
                | MainFfi::ResetParallelCurFrames(..)
                | MainFfi::StoreParallelTctx(..) => {
                    assert!(
                        !self.ppi.is_null(),
                        "RawEthreadHost mode mismatch: null ppi"
                    )
                }
                MainFfi::WorkerPool(k, ..) => match k {
                    2 | 3 => assert!(
                        !self.mt_override.is_null() || !self.cpi.is_null(),
                        "WorkerPool launch/sync requires mt_override or cpi"
                    ),
                    _ => assert!(!self.ppi.is_null(), "WorkerPool requires non-null ppi"),
                },
                MainFfi::PpiRead(k) => match k {
                    0 | 6 | 7 => assert!(!self.cpi.is_null(), "PpiRead requires non-null cpi"),
                    _ => assert!(!self.ppi.is_null(), "PpiRead requires non-null ppi"),
                },
            }
        }

        fn ffi_main(&mut self, act: MainFfi) -> (i32, i32) {
            self.check_ffi_host(&act);
            // SAFETY: central `check_ffi_host` verified required `cpi`/`ppi`/`row_sync`/`tpl_sync`
            // pointers above; main-thread FFI primitives run while workers are idle (or during
            // launch/sync) and all worker, tile, sync-row, and FPMT indices are bounds-checked.
            unsafe {
                let (cpi_p, ppi_p, rs_p, ts_p, err_ov, cm_ov, mt_ov) = (
                    self.cpi,
                    self.ppi,
                    self.row_sync,
                    self.tpl_sync,
                    self.err_override,
                    self.cm_override,
                    self.mt_override,
                );
                let err_ptr = |t: core::ErrTarget| {
                    let e = match t {
                        core::ErrTarget::CpiCm => {
                            if !err_ov.is_null() {
                                err_ov
                            } else if !cm_ov.is_null() {
                                (*cm_ov).error
                            } else {
                                assert!(!cpi_p.is_null(), "ethread null cpi for CpiCm err");
                                (*cpi_p).common.error
                            }
                        }
                        core::ErrTarget::Ppi => {
                            assert!(!ppi_p.is_null(), "ethread null ppi for Ppi err");
                            &raw mut (*ppi_p).error
                        }
                    };
                    assert!(!e.is_null(), "ethread null error_info");
                    e
                };
                let sync_ptrs = |target: core::SyncTarget| -> (
                    *mut *mut pthread_mutex_t,
                    *mut *mut pthread_cond_t,
                    *mut *mut i32,
                    *mut i32,
                    *mut i32,
                ) {
                    match target {
                        core::SyncTarget::RowSync => {
                            assert!(!rs_p.is_null(), "ethread null row_sync");
                            (
                                &raw mut (*rs_p).mutex_,
                                &raw mut (*rs_p).cond_,
                                &raw mut (*rs_p).num_finished_cols,
                                &raw mut (*rs_p).rows,
                                &raw mut (*rs_p).sync_range,
                            )
                        }
                        core::SyncTarget::TplSync => {
                            let s = if !ts_p.is_null() {
                                ts_p
                            } else {
                                assert!(
                                    !cpi_p.is_null() && !(*cpi_p).ppi.is_null(),
                                    "ethread null cpi/ppi for TplSync"
                                );
                                &raw mut (*(*cpi_p).ppi).tpl_data.tpl_mt_sync
                            };
                            (
                                &raw mut (*s).mutex_,
                                &raw mut (*s).cond_,
                                &raw mut (*s).num_finished_cols,
                                &raw mut (*s).rows,
                                &raw mut (*s).sync_range,
                            )
                        }
                        core::SyncTarget::TileRow(idx) => {
                            assert!(
                                !cpi_p.is_null()
                                    && !(*cpi_p).tile_data.is_null()
                                    && idx >= 0
                                    && idx < (*cpi_p).allocated_tiles,
                                "ethread tile OOB"
                            );
                            let s = &raw mut (*(*cpi_p).tile_data.offset(idx as isize)).row_mt_sync;
                            (
                                &raw mut (*s).mutex_,
                                &raw mut (*s).cond_,
                                &raw mut (*s).num_finished_cols,
                                &raw mut (*s).rows,
                                &raw mut (*s).sync_range,
                            )
                        }
                        core::SyncTarget::IntraRow => {
                            assert!(
                                !cpi_p.is_null() && !(*cpi_p).ppi.is_null(),
                                "ethread null cpi/ppi for IntraRow"
                            );
                            let s = &raw mut (*(*cpi_p).ppi).intra_row_mt_sync;
                            (
                                &raw mut (*s).mutex_,
                                &raw mut (*s).cond_,
                                &raw mut (*s).num_finished_cols,
                                &raw mut (*s).rows,
                                &raw mut (*s).sync_range,
                            )
                        }
                    }
                };
                match act {
                    MainFfi::GetSetjmp(t) => ((*err_ptr(t)).setjmp, 0),
                    MainFfi::ReportAlloc(t, msg, line) => {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                err_ptr(t),
                                AOM_CODEC_MEM_ERROR,
                                c"%s at %s:%d".as_ptr(),
                                msg.as_ptr(),
                                c"upstream/aom/av1/encoder/ethread.c".as_ptr(),
                                line,
                            );
                        } else {
                            aom_internal_error(
                                err_ptr(t),
                                AOM_CODEC_MEM_ERROR,
                                c"%s".as_ptr(),
                                msg.as_ptr(),
                            );
                        }
                        unreachable!()
                    }
                    MainFfi::InternalErr(t, code, msg) => {
                        aom_internal_error(err_ptr(t), code, msg.as_ptr());
                        unreachable!()
                    }
                    MainFfi::CopyErrToPpi(t) => {
                        let (d, s) = match t {
                            core::ScopeTarget::CpiCm => {
                                assert!(
                                    !(*cpi_p).ppi.is_null() && !(*cpi_p).common.error.is_null(),
                                    "CopyErrToPpi(CpiCm) null ppi or error"
                                );
                                (&raw mut (*(*cpi_p).ppi).error, (*cpi_p).common.error)
                            }
                            core::ScopeTarget::FpmtFrame(fi) => {
                                assert!(
                                    fi < MAX_PARALLEL_FRAMES as usize
                                        && !(*ppi_p).parallel_cpi[fi].is_null()
                                        && !(*(*ppi_p).parallel_cpi[fi]).common.error.is_null(),
                                    "CopyErrToPpi(FpmtFrame) OOB or null parallel_cpi"
                                );
                                (
                                    &raw mut (*ppi_p).error,
                                    (*(*ppi_p).parallel_cpi[fi]).common.error,
                                )
                            }
                        };
                        aom_internal_error_copy(d, s);
                        (0, 0)
                    }
                    MainFfi::InitCondOrMutex(is_cond, p) => {
                        let ok = if is_cond {
                            sync_op(SyncOp::CondInit(p.cast(), ptr::null())) == 0
                        } else {
                            sync_op(SyncOp::MutexInit(p.cast(), ptr::null())) == 0
                        };
                        if !ok {
                            aom_free(p);
                            aom_internal_error(
                                (*cpi_p).common.error,
                                AOM_CODEC_MEM_ERROR,
                                if is_cond {
                                    c"Failed to initialize cond".as_ptr()
                                } else {
                                    c"Failed to initialize mutex".as_ptr()
                                },
                            );
                        }
                        (0, 0)
                    }
                    MainFfi::SyncStep(target, kind, idx, p) => {
                        let (mp, cp, colsp, rp, sp) = sync_ptrs(target);
                        match kind {
                            0 => {
                                match target {
                                    core::SyncTarget::RowSync => {
                                        rs_p.write(core::default_row_mt_sync())
                                    }
                                    core::SyncTarget::TileRow(i) => {
                                        (&raw mut (*(*cpi_p).tile_data.offset(i as isize))
                                            .row_mt_sync)
                                            .write(core::default_row_mt_sync())
                                    }
                                    core::SyncTarget::IntraRow => (&raw mut (*(*cpi_p).ppi)
                                        .intra_row_mt_sync)
                                        .write(core::default_row_mt_sync()),
                                    core::SyncTarget::TplSync => {}
                                }
                                *mp = p.cast();
                                let cap = if !p.is_null() { idx } else { 0 };
                                if let Some(st) = self.sync_state_mut(target) {
                                    assert!(
                                        st.mutex_inited.iter().all(|&b| !b)
                                            && st.cond_inited.iter().all(|&b| !b),
                                        "ethread sync realloc while primitives initialized"
                                    );
                                    st.mutex_cap = cap;
                                    st.cond_cap = 0;
                                    st.cols_cap = 0;
                                    st.mutex_inited = vec![false; cap as usize];
                                    st.cond_inited.clear();
                                } else {
                                    self.sync_states.push(SyncAllocState {
                                        target,
                                        mutex_cap: cap,
                                        cond_cap: 0,
                                        cols_cap: 0,
                                        mutex_inited: vec![false; cap as usize],
                                        cond_inited: Vec::new(),
                                    });
                                }
                                (i32::from(!p.is_null()), 0)
                            }
                            1 => {
                                let st = self
                                    .sync_state_mut(target)
                                    .expect("ethread sync target not allocated");
                                assert!(
                                    !(*mp).is_null()
                                        && idx >= 0
                                        && idx < st.mutex_cap
                                        && !st.mutex_inited[idx as usize],
                                    "ethread sync mutex init OOB, duplicate, or after free"
                                );
                                let ok = sync_op(SyncOp::MutexInit(
                                    (*mp).offset(idx as isize),
                                    ptr::null(),
                                )) == 0;
                                if ok {
                                    st.mutex_inited[idx as usize] = true;
                                }
                                (i32::from(ok), 0)
                            }
                            2 => {
                                let st = self
                                    .sync_state_mut(target)
                                    .expect("ethread sync target not allocated");
                                assert!(
                                    !(*mp).is_null()
                                        && idx >= 0
                                        && idx < st.mutex_cap
                                        && st.mutex_inited[idx as usize],
                                    "ethread sync mutex destroy OOB or uninitialized"
                                );
                                st.mutex_inited[idx as usize] = false;
                                sync_op(SyncOp::MutexDestroy((*mp).offset(idx as isize)));
                                (0, 0)
                            }
                            3 => {
                                if let Some(st) = self.sync_state_mut(target) {
                                    assert!(
                                        st.mutex_inited.iter().all(|&b| !b),
                                        "ethread sync mutex free while initialized"
                                    );
                                    st.mutex_cap = 0;
                                    st.mutex_inited.clear();
                                }
                                aom_free((*mp).cast());
                                *mp = ptr::null_mut();
                                (0, 0)
                            }
                            4 => {
                                let st = self
                                    .sync_state_mut(target)
                                    .expect("ethread sync target not allocated");
                                assert!(
                                    idx >= 0 && idx == st.mutex_cap,
                                    "ethread sync cond cap mismatch"
                                );
                                *cp = p.cast();
                                st.cond_cap = if !p.is_null() { idx } else { 0 };
                                st.cond_inited = vec![false; st.cond_cap as usize];
                                (i32::from(!p.is_null()), 0)
                            }
                            5 => {
                                let st = self
                                    .sync_state_mut(target)
                                    .expect("ethread sync target not allocated");
                                assert!(
                                    !(*cp).is_null()
                                        && idx >= 0
                                        && idx < st.cond_cap
                                        && !st.cond_inited[idx as usize],
                                    "ethread sync cond init OOB, duplicate, or after free"
                                );
                                let ok = sync_op(SyncOp::CondInit(
                                    (*cp).offset(idx as isize),
                                    ptr::null(),
                                )) == 0;
                                if ok {
                                    st.cond_inited[idx as usize] = true;
                                }
                                (i32::from(ok), 0)
                            }
                            6 => {
                                let st = self
                                    .sync_state_mut(target)
                                    .expect("ethread sync target not allocated");
                                assert!(
                                    !(*cp).is_null()
                                        && idx >= 0
                                        && idx < st.cond_cap
                                        && st.cond_inited[idx as usize],
                                    "ethread sync cond destroy OOB or uninitialized"
                                );
                                st.cond_inited[idx as usize] = false;
                                sync_op(SyncOp::CondDestroy((*cp).offset(idx as isize)));
                                (0, 0)
                            }
                            7 => {
                                if let Some(st) = self.sync_state_mut(target) {
                                    assert!(
                                        st.cond_inited.iter().all(|&b| !b),
                                        "ethread sync cond free while initialized"
                                    );
                                    st.cond_cap = 0;
                                    st.cond_inited.clear();
                                }
                                aom_free((*cp).cast());
                                *cp = ptr::null_mut();
                                (0, 0)
                            }
                            8 => {
                                let st = self
                                    .sync_state_mut(target)
                                    .expect("ethread sync target not allocated");
                                assert!(
                                    idx >= 0 && idx == st.mutex_cap,
                                    "ethread sync cols cap mismatch"
                                );
                                *colsp = p.cast();
                                st.cols_cap = if !p.is_null() { idx } else { 0 };
                                (i32::from(!p.is_null()), 0)
                            }
                            9 => {
                                let st = self
                                    .sync_state(target)
                                    .expect("ethread sync target not allocated");
                                assert!(
                                    idx >= 0
                                        && idx == st.mutex_cap
                                        && idx == st.cond_cap
                                        && idx == st.cols_cap
                                        && st.mutex_inited.iter().all(|&b| b)
                                        && st.cond_inited.iter().all(|&b| b),
                                    "ethread CommitSyncHeader rows or init mismatch"
                                );
                                *rp = idx;
                                *sp = 1;
                                (0, 0)
                            }
                            10 => {
                                let rows = *rp;
                                assert!(rows >= 0, "ethread negative sync rows");
                                if let Some(pos) =
                                    self.sync_states.iter().position(|s| s.target == target)
                                {
                                    let st = &self.sync_states[pos];
                                    if !(*mp).is_null() {
                                        assert!(
                                            rows == st.mutex_cap
                                                && st.mutex_inited.iter().all(|&b| b),
                                            "ethread DestroySyncArrays uninit or rows mismatch (mutex)"
                                        );
                                    }
                                    if !(*cp).is_null() {
                                        assert!(
                                            rows == st.cond_cap
                                                && st.cond_inited.iter().all(|&b| b),
                                            "ethread DestroySyncArrays uninit or rows mismatch (cond)"
                                        );
                                    }
                                    self.sync_states.swap_remove(pos);
                                }
                                if !(*mp).is_null() {
                                    for i in 0..rows {
                                        sync_op(SyncOp::MutexDestroy((*mp).offset(i as isize)));
                                    }
                                    aom_free((*mp).cast());
                                    *mp = ptr::null_mut();
                                }
                                if !(*cp).is_null() {
                                    for i in 0..rows {
                                        sync_op(SyncOp::CondDestroy((*cp).offset(i as isize)));
                                    }
                                    aom_free((*cp).cast());
                                    *cp = ptr::null_mut();
                                }
                                if !(*colsp).is_null() {
                                    aom_free((*colsp).cast());
                                    *colsp = ptr::null_mut();
                                }
                                match target {
                                    core::SyncTarget::RowSync => {
                                        rs_p.write(core::default_row_mt_sync())
                                    }
                                    core::SyncTarget::TileRow(i) => {
                                        (&raw mut (*(*cpi_p).tile_data.offset(i as isize))
                                            .row_mt_sync)
                                            .write(core::default_row_mt_sync())
                                    }
                                    core::SyncTarget::IntraRow => (&raw mut (*(*cpi_p).ppi)
                                        .intra_row_mt_sync)
                                        .write(core::default_row_mt_sync()),
                                    core::SyncTarget::TplSync => {
                                        let s = if !ts_p.is_null() {
                                            ts_p
                                        } else {
                                            &raw mut (*(*cpi_p).ppi).tpl_data.tpl_mt_sync
                                        };
                                        s.write(core::default_tpl_mt_sync());
                                    }
                                }
                                (0, 0)
                            }
                            _ => unreachable!(),
                        }
                    }
                    MainFfi::FillI32(p, len, val) => {
                        if len > 0 {
                            assert!(!p.is_null(), "ethread FillI32 null ptr");
                            core::fill_uninit_sync_i32(
                                slice::from_raw_parts_mut(p.cast::<MaybeUninit<i32>>(), len),
                                val,
                            );
                        }
                        (0, 0)
                    }
                    MainFfi::FreePtr(p) => {
                        aom_free(p);
                        (0, 0)
                    }
                    MainFfi::ReallocLf(sb, nw) => {
                        let (cm, lf) = (
                            &raw mut (*cpi_p).common,
                            &raw mut (*cpi_p).mt_info.lf_row_sync,
                        );
                        av1_loop_filter_dealloc(lf);
                        av1_loop_filter_alloc(lf, cm, sb, (*cm).width, nw);
                        (0, 0)
                    }
                    MainFfi::ReallocLr(w, r, p) => {
                        let (cm, lr) = (
                            &raw mut (*cpi_p).common,
                            &raw mut (*cpi_p).mt_info.lr_row_sync,
                        );
                        av1_loop_restoration_dealloc(lr);
                        av1_loop_restoration_alloc(lr, cm, w, r, p, (*cm).width);
                        (0, 0)
                    }
                    MainFfi::CpiHelpers(k, a, b) => {
                        let cm = &raw mut (*cpi_p).common;
                        match k {
                            0 => {
                                assert!(!(*cpi_p).ppi.is_null(), "CpiHelpers(0) null ppi");
                                let p = &raw const (*(*cpi_p).ppi).p_mt_info;
                                (
                                    av1_get_num_mod_workers_for_alloc(p, a as u32),
                                    is_restoration_used(cm),
                                )
                            }
                            1 => (
                                av1_lr_count_units(
                                    (*cpi_p).sf.lpf_sf.min_lr_unit_size,
                                    (*cm).height,
                                ),
                                av1_num_planes(cm),
                            ),
                            2 => (frame_is_intra_only(cm), av1_num_planes(cm)),
                            3 => {
                                av1_alloc_tile_data(cpi_p);
                                (0, 0)
                            }
                            4 => {
                                av1_init_tile_data(cpi_p);
                                (0, 0)
                            }
                            5 => (i32::from(av1_need_dv_costs(cpi_p)), 0),
                            6 => (av1_fp_compute_num_enc_workers(cpi_p), av1_num_planes(cm)),
                            7 => {
                                av1_reset_loop_filter_delta(&raw mut (*cpi_p).td.mb.e_mbd, a);
                                (0, 0)
                            }
                            8 => {
                                assert!(!(*cm).seq_params.is_null(), "ethread null seq_params");
                                (av1_get_intrabc_extra_top_right_sb_delay(cm), 0)
                            }
                            9 => {
                                assert!(
                                    !(*cm).seq_params.is_null(),
                                    "CpiHelpers(9) null seq_params"
                                );
                                let num_planes = av1_num_planes(cm);
                                assert!(
                                    !(*cpi_p).tile_data.is_null()
                                        && a >= 0
                                        && a < (*cpi_p).allocated_tiles
                                        && b >= 0
                                        && b < (*cm).above_contexts.num_tile_rows
                                        && (0..num_planes as usize)
                                            .all(|p| !(*cm).above_contexts.entropy[p].is_null())
                                        && !(*cm).above_contexts.partition.is_null()
                                        && !(*cm).above_contexts.txfm.is_null(),
                                    "CpiHelpers(9) tile/above_contexts OOB or null"
                                );
                                let t = (*cpi_p).tile_data.offset(a as isize);
                                av1_inter_mode_data_init(t);
                                av1_zero_above_context(
                                    cm,
                                    &raw mut (*cpi_p).td.mb.e_mbd,
                                    (*t).tile_info.mi_col_start,
                                    (*t).tile_info.mi_col_end,
                                    b,
                                );
                                (0, 0)
                            }
                            10 => (
                                is_loopfilter_used(cm),
                                derive_skip_apply_postproc_filters(
                                    cpi_p,
                                    is_loopfilter_used(cm),
                                    is_cdef_used(cm),
                                    av1_superres_scaled(cm),
                                    is_restoration_used(cm),
                                ) as i32,
                            ),
                            11 => {
                                set_postproc_filter_default_params(cm);
                                (0, 0)
                            }
                            12 => {
                                assert!(!(*cm).seq_params.is_null(), "CpiHelpers(12) null seq");
                                let method = (*cpi_p).sf.lpf_sf.lpf_pick;
                                core::check_lpf_pipeline_invariants(
                                    method,
                                    (*cpi_p).oxcf.algo_cfg.loopfilter_control,
                                );
                                av1_pick_filter_level((*cpi_p).source, cpi_p, method);
                                let lf = &raw mut (*cm).lf;
                                if !core::lpf_mt_with_enc_enabled(
                                    (*cpi_p).mt_info.pipeline_lpf_mt_with_enc,
                                    [(*lf).filter_level[0], (*lf).filter_level[1]],
                                ) {
                                    return (0, 0);
                                }
                                let (pe, mut pl) = (av1_num_planes(cm), [0i32; 3]);
                                set_planes_to_loop_filter(lf, pl.as_mut_ptr(), 0, pe);
                                let opt = get_lpf_opt_level(&raw mut (*cpi_p).sf);
                                av1_loop_filter_frame_init(cm, 0, pe);
                                let mt = &raw mut (*cpi_p).mt_info;
                                core::check_lpf_mt_worker_match(
                                    opt,
                                    (*mt).num_mod_workers[MOD_ENC as usize],
                                    (*mt).num_mod_workers[MOD_LPF as usize],
                                );
                                loop_filter_frame_mt_init(
                                    cm,
                                    0,
                                    (*cm).mi_params.mi_rows,
                                    pl.as_ptr(),
                                    (*mt).num_mod_workers[MOD_LPF as usize],
                                    &raw mut (*mt).lf_row_sync,
                                    opt,
                                    (*(*cm).seq_params).mib_size_log2,
                                );
                                (1, 0)
                            }
                            13 => {
                                let mt = &raw mut (*cpi_p).mt_info;
                                assert!(
                                    a >= 0
                                        && a < (*mt).num_workers
                                        && a < (*mt).lf_row_sync.num_workers
                                        && !(*mt).tile_thr_data.is_null()
                                        && !(*mt).lf_row_sync.lfdata.is_null()
                                        && !(*cm).cur_frame.is_null(),
                                    "CpiHelpers(13) OOB or null ptr"
                                );
                                let (lfs, th, lfd) = (
                                    &raw mut (*mt).lf_row_sync,
                                    (*mt).tile_thr_data.offset(a as isize),
                                    (*mt).lf_row_sync.lfdata.offset(a as isize),
                                );
                                (*th).lf_sync = lfs;
                                (*th).lf_data = lfd;
                                loop_filter_data_reset(
                                    lfd,
                                    &raw mut (*(*cm).cur_frame).buf,
                                    cm,
                                    &raw mut (*cpi_p).td.mb.e_mbd,
                                );
                                (0, 0)
                            }
                            _ => unreachable!(),
                        }
                    }
                    MainFfi::AllocTdSub(k, i, p, msg) => {
                        assert!(
                            !(*ppi_p).p_mt_info.tile_thr_data.is_null()
                                && i > 0
                                && i < (*ppi_p).p_mt_info.num_workers,
                            "ethread worker OOB"
                        );
                        let th = (*ppi_p).p_mt_info.tile_thr_data.offset(i as isize);
                        match k {
                            0 => {
                                let td = p.cast::<ThreadData>();
                                ptr::write_bytes(td, 0, 1);
                                (*th).td = td;
                                (*th).original_td = td;
                            }
                            1 => {
                                assert!(!(*th).td.is_null(), "AllocTdSub(1) null td");
                                av1_setup_shared_coeff_buffer(
                                    &raw mut (*ppi_p).seq_params,
                                    &raw mut (*(*th).td).shared_coeff_buf,
                                    &raw mut (*ppi_p).error,
                                )
                            }
                            2 => {
                                assert!(
                                    !(*th).td.is_null() && !(*ppi_p).cpi.is_null(),
                                    "AllocTdSub(2) null td or cpi"
                                );
                                let td = (*th).td;
                                (*td).firstpass_ctx = av1_alloc_pmc(
                                    (*ppi_p).cpi,
                                    BLOCK_16X16,
                                    &raw mut (*td).shared_coeff_buf,
                                );
                                if (*td).firstpass_ctx.is_null() {
                                    aom_internal_error(
                                        &raw mut (*ppi_p).error,
                                        AOM_CODEC_MEM_ERROR,
                                        msg.as_ptr(),
                                    );
                                }
                            }
                            3 => {
                                assert!(
                                    !(*th).td.is_null() && !(*ppi_p).cpi.is_null(),
                                    "AllocTdSub(3) null td or cpi"
                                );
                                if av1_setup_sms_tree((*ppi_p).cpi, (*th).td) != 0 {
                                    aom_internal_error(
                                        &raw mut (*ppi_p).error,
                                        AOM_CODEC_MEM_ERROR,
                                        msg.as_ptr(),
                                    );
                                }
                            }
                            4 => {
                                assert!(!(*th).td.is_null(), "AllocTdSub(4) null td");
                                let td = (*th).td;
                                alloc_obmc_buffers(
                                    &raw mut (*td).obmc_buffer,
                                    &raw mut (*ppi_p).error,
                                );
                                alloc_compound_type_rd_buffers(
                                    &raw mut (*ppi_p).error,
                                    &raw mut (*td).comp_rd_buffer,
                                );
                            }
                            _ => unreachable!(),
                        }
                        (0, 0)
                    }
                    MainFfi::WorkerPool(k, i, a) => {
                        let wi = aom_get_worker_interface();
                        match k {
                            0 => {
                                let p = &raw mut (*ppi_p).p_mt_info;
                                let (w_cap, td_cap) = (
                                    self.workers_cap.unwrap_or(0),
                                    self.tile_thr_data_cap.unwrap_or(0),
                                );
                                assert!(
                                    i >= 0
                                        && (i as usize) < w_cap
                                        && (i as usize) < td_cap
                                        && !self.workers_inited[i as usize]
                                        && (*p).num_workers >= 0
                                        && ((*p).num_workers as usize) < w_cap
                                        && !(*p).workers.is_null()
                                        && !(*p).tile_thr_data.is_null(),
                                    "ethread worker cap, duplicate init, or tile_thr_data OOB"
                                );
                                let (w, th) = (
                                    (*p).workers.offset(i as isize),
                                    (*p).tile_thr_data.offset(i as isize),
                                );
                                ((*wi).init.expect("non-null"))(w);
                                self.workers_inited[i as usize] = true;
                                (*w).thread_name = c"aom enc worker".as_ptr();
                                (*th).thread_id = i;
                                (*th).start = i;
                                if i > 0 && ((*wi).reset.expect("non-null"))(w) == 0 {
                                    return (0, 0);
                                }
                                ((*wi).sync.expect("non-null"))(w);
                                (*p).num_workers += 1;
                                (1, 0)
                            }
                            1 => {
                                assert!(
                                    !(*ppi_p).p_mt_info.workers.is_null()
                                        && i >= 0
                                        && i < (*ppi_p).p_mt_info.num_workers
                                        && self.workers_cap.is_none_or(|cap| {
                                            (i as usize) < cap && self.workers_inited[i as usize]
                                        }),
                                    "ethread worker OOB or not initialized"
                                );
                                if self.workers_cap.is_some() {
                                    self.workers_inited[i as usize] = false;
                                }
                                ((*wi).end.expect("non-null"))(
                                    (*ppi_p).p_mt_info.workers.offset(i as isize),
                                );
                                (0, 0)
                            }
                            2 => {
                                let mt = if !mt_ov.is_null() {
                                    mt_ov
                                } else {
                                    assert!(!cpi_p.is_null(), "LaunchWorker null cpi");
                                    &raw mut (*cpi_p).mt_info
                                };
                                assert!(
                                    !(*mt).workers.is_null() && i >= 0 && i < (*mt).num_workers,
                                    "ethread worker OOB"
                                );
                                let w = (*mt).workers.offset(i as isize);
                                assert!(
                                    (*w).hook.is_some() && !(*w).data1.is_null(),
                                    "LaunchWorker called before worker bind"
                                );
                                (*w).had_error = 0;
                                if i == 0 {
                                    ((*wi).execute.expect("non-null"))(w);
                                } else {
                                    ((*wi).launch.expect("non-null"))(w);
                                }
                                (0, 0)
                            }
                            3 => {
                                let sync_fn = (*wi).sync.expect("non-null");
                                let mt = if !mt_ov.is_null() {
                                    mt_ov
                                } else {
                                    assert!(!cpi_p.is_null(), "SyncWorkers null cpi");
                                    &raw mut (*cpi_p).mt_info
                                };
                                assert!(
                                    !(*mt).workers.is_null() && i > 0 && i <= (*mt).num_workers,
                                    "ethread worker count OOB"
                                );
                                let cm_err = if !cm_ov.is_null() {
                                    (*cm_ov).error
                                } else {
                                    (*cpi_p).common.error
                                };
                                let ws = (*mt).workers;
                                assert!(!(*ws).data1.is_null(), "SyncWorkers unbound worker 0");
                                let mut err = if (*ws).had_error != 0 {
                                    Some((*(*ws).data1.cast::<EncWorkerData>()).error_info)
                                } else {
                                    None
                                };
                                for idx in (1..i).rev() {
                                    let w = ws.offset(idx as isize);
                                    if sync_fn(w) == 0 {
                                        assert!(
                                            !(*w).data1.is_null(),
                                            "SyncWorkers unbound worker"
                                        );
                                        err =
                                            Some((*(*w).data1.cast::<EncWorkerData>()).error_info);
                                    }
                                }
                                if let Some(e) = err {
                                    aom_internal_error_copy(cm_err, &raw const e);
                                }
                                let td0 = (*(*ws).data1.cast::<EncWorkerData>()).td;
                                if !td0.is_null() {
                                    (*td0).mb.e_mbd.error_info = cm_err;
                                }
                                (0, 0)
                            }
                            4 => {
                                assert!(
                                    !self.first_cpi_data.is_null() && !(*ppi_p).cpi.is_null(),
                                    "InitParallelFrameCtx null first_cpi_data or cpi"
                                );
                                let mut m = 0i32;
                                (
                                    av1_init_parallel_frame_context(
                                        self.first_cpi_data,
                                        ppi_p,
                                        &raw mut m,
                                    ),
                                    m,
                                )
                            }
                            5 => {
                                assert!(
                                    i >= 0 && (i as usize) < MAX_PARALLEL_FRAMES as usize,
                                    "ethread fpmt OOB"
                                );
                                let w = (*ppi_p).p_mt_info.p_workers[i as usize];
                                assert!(
                                    !w.is_null() && (*w).hook.is_some(),
                                    "LaunchFpmtWorker null or unbound worker"
                                );
                                if i == 0 {
                                    ((*wi).execute.expect("non-null"))(w);
                                } else {
                                    ((*wi).launch.expect("non-null"))(w);
                                }
                                (0, 0)
                            }
                            6 => {
                                assert!(
                                    i >= 0 && (i as usize) < MAX_PARALLEL_FRAMES as usize,
                                    "ethread fpmt OOB"
                                );
                                let w = (*ppi_p).p_mt_info.p_workers[i as usize];
                                assert!(!w.is_null(), "SyncFpmtWorker null worker");
                                if ((*wi).sync.expect("non-null"))(w) == 0 {
                                    let pc = (*ppi_p).parallel_cpi[i as usize];
                                    assert!(!pc.is_null(), "SyncFpmtWorker null parallel_cpi");
                                    self.fpmt_err = (*pc).common.error;
                                }
                                (0, 0)
                            }
                            7 => {
                                if !self.fpmt_err.is_null() {
                                    aom_internal_error_copy(&raw mut (*ppi_p).error, self.fpmt_err);
                                }
                                (0, 0)
                            }
                            8 => {
                                assert!(
                                    i >= 0
                                        && (i as usize) < MAX_PARALLEL_FRAMES as usize
                                        && !(*ppi_p).parallel_cpi[i as usize].is_null(),
                                    "ethread fpmt OOB or null parallel_cpi"
                                );
                                av1_release_scaled_references_fpmt(
                                    (*ppi_p).parallel_cpi[i as usize],
                                );
                                (0, 0)
                            }
                            9 => {
                                assert!(
                                    !(*ppi_p).cpi.is_null()
                                        && !(*(*ppi_p).cpi).common.buffer_pool.is_null(),
                                    "DecRefCountsFpmt null cpi or buffer_pool"
                                );
                                av1_decrement_ref_counts_fpmt(
                                    (*(*ppi_p).cpi).common.buffer_pool,
                                    a,
                                );
                                (0, 0)
                            }
                            _ => unreachable!(),
                        }
                    }
                    MainFfi::FpmtBindRestore(is_prep, fi, woff, wff, hook) => {
                        assert!(
                            fi < (*ppi_p).num_fp_contexts as usize
                                && fi < MAX_PARALLEL_FRAMES as usize,
                            "ethread fpmt OOB"
                        );
                        let p = &raw mut (*ppi_p).p_mt_info;
                        let cur_cpi = (*ppi_p).parallel_cpi[fi];
                        assert!(!cur_cpi.is_null(), "FpmtBindRestore null parallel_cpi");
                        let (mt, cm) = (&raw mut (*cur_cpi).mt_info, &raw mut (*cur_cpi).common);
                        if is_prep {
                            assert!(
                                !(*p).workers.is_null()
                                    && !(*p).tile_thr_data.is_null()
                                    && woff >= 0
                                    && wff > 0
                                    && i64::from(woff) + i64::from(wff)
                                        <= i64::from((*p).num_workers),
                                "ethread fpmt worker OOB"
                            );
                            let fw = (*p).workers.offset(woff as isize);
                            (*p).p_workers[fi] = fw;
                            (*mt).workers = fw;
                            (*mt).tile_thr_data = (*p).tile_thr_data.offset(woff as isize);
                            (*mt).num_workers = wff;
                            let src_mod = (*p).num_mod_workers;
                            core::clamp_mod_workers(&mut (*mt).num_mod_workers, &src_mod, wff);
                            if !(*p).cdef_worker.is_null() {
                                let cw = (*p).cdef_worker.offset(woff as isize);
                                (*mt).cdef_worker = cw;
                                (*mt).restore_state_buf.cdef_srcbuf = (*cw).srcbuf;
                                for pl in 0..av1_num_planes(cm) as usize {
                                    (*mt).restore_state_buf.cdef_colbuf[pl] = (*cw).colbuf[pl];
                                }
                            }
                            if is_restoration_used(cm) != 0 {
                                let idx = i64::from(woff) + i64::from(wff) - 1;
                                assert!(
                                    !(*mt).lr_row_sync.lrworkerdata.is_null()
                                        && idx >= 0
                                        && idx < i64::from((*mt).lr_row_sync.num_workers),
                                    "prepare_fpmt_workers lrworkerdata OOB or null"
                                );
                                let lw = (*mt).lr_row_sync.lrworkerdata.offset(idx as isize);
                                (*mt).restore_state_buf.rst_tmpbuf = (*lw).rst_tmpbuf;
                                (*mt).restore_state_buf.rlbs = (*lw).rlbs.cast();
                                (*lw).rst_tmpbuf = (*cm).rst_tmpbuf;
                                (*lw).rlbs = (*cm).rlbs.cast();
                            }
                            self.fpmt_prepared[fi] = true;
                            av1_alloc_cdef_buffers(
                                cm,
                                &raw mut (*p).cdef_worker,
                                &raw mut (*mt).cdef_sync,
                                (*p).num_workers,
                                0,
                            );
                            (*fw).hook = hook;
                            (*fw).data1 = cur_cpi.cast();
                            (*fw).data2 = if fi == 0 {
                                self.first_cpi_data.cast()
                            } else {
                                (&raw mut (*ppi_p).parallel_frames_data[fi - 1]).cast()
                            };
                            (0, 0)
                        } else {
                            assert!(
                                self.fpmt_prepared[fi],
                                "RestoreFpmtFrame called before PrepareFpmtFrame"
                            );
                            self.fpmt_prepared[fi] = false;
                            assert!(
                                woff >= 0
                                    && (*mt).num_workers > 0
                                    && i64::from(woff) + i64::from((*mt).num_workers)
                                        <= i64::from((*p).num_workers),
                                "RestoreFpmtFrame worker range OOB"
                            );
                            if !(*p).cdef_worker.is_null() {
                                let cw = (*mt).cdef_worker;
                                assert!(!cw.is_null(), "RestoreFpmtFrame null cdef_worker");
                                (*cw).srcbuf = (*mt).restore_state_buf.cdef_srcbuf;
                                for pl in 0..av1_num_planes(cm) as usize {
                                    (*cw).colbuf[pl] = (*mt).restore_state_buf.cdef_colbuf[pl];
                                }
                            }
                            if is_restoration_used(cm) != 0 {
                                let idx = i64::from(woff) + i64::from((*mt).num_workers) - 1;
                                assert!(
                                    !(*mt).lr_row_sync.lrworkerdata.is_null()
                                        && idx >= 0
                                        && idx < i64::from((*mt).lr_row_sync.num_workers),
                                    "restore_workers_after_fpmt lrworkerdata OOB or null"
                                );
                                let lw = (*mt).lr_row_sync.lrworkerdata.offset(idx as isize);
                                (*lw).rst_tmpbuf = (*mt).restore_state_buf.rst_tmpbuf;
                                (*lw).rlbs = (*mt).restore_state_buf.rlbs.cast();
                            }
                            ((*mt).num_workers, 0)
                        }
                    }
                    MainFfi::BindWorker(i, start, hook, d2) => {
                        assert!(!cpi_p.is_null(), "BindWorker null cpi");
                        let mt = &raw mut (*cpi_p).mt_info;
                        assert!(
                            !(*mt).workers.is_null()
                                && !(*mt).tile_thr_data.is_null()
                                && i >= 0
                                && i < (*mt).num_workers,
                            "ethread worker OOB"
                        );
                        let (w, th) = (
                            (*mt).workers.offset(i as isize),
                            (*mt).tile_thr_data.offset(i as isize),
                        );
                        if start >= 0 {
                            (*th).td = if i == 0 {
                                &raw mut (*cpi_p).td
                            } else {
                                (*th).original_td
                            };
                            (*th).thread_id = i;
                            (*th).start = start;
                        }
                        (*th).cpi = cpi_p;
                        (*w).hook = hook;
                        (*w).data1 = th.cast();
                        (*w).data2 = if start == -2 {
                            (&raw mut (*cpi_p).mt_info.cdef_sync).cast()
                        } else {
                            d2
                        };
                        (0, 0)
                    }
                    MainFfi::WorkerMbOp(k, i, a) => {
                        assert!(!cpi_p.is_null(), "WorkerMbOp null cpi");
                        let mt = &raw const (*cpi_p).mt_info;
                        assert!(i >= 0 && i < (*mt).num_workers, "ethread worker OOB");
                        let main_td = &raw mut (*cpi_p).td;
                        let td = if k == 2 {
                            assert!(!(*mt).workers.is_null(), "WorkerMbOp(2) null workers");
                            let d1 = (*(*mt).workers.offset(i as isize)).data1;
                            assert!(!d1.is_null(), "WorkerMbOp(2) null worker data1");
                            (*d1.cast::<EncWorkerData>()).td
                        } else if i == 0 {
                            main_td
                        } else {
                            assert!(
                                !(*mt).tile_thr_data.is_null(),
                                "WorkerMbOp null tile_thr_data"
                            );
                            (*(*mt).tile_thr_data.offset(i as isize)).original_td
                        };
                        if k != 0 && k != 14 {
                            assert!(!td.is_null(), "WorkerMbOp null td");
                        }
                        match k {
                            0 => {
                                if !td.is_null() {
                                    av1_dealloc_mb_data(&raw mut (*td).mb, a);
                                }
                            }
                            1 => {
                                if td != main_td {
                                    if !(*td).mv_costs_alloc.is_null()
                                        && !(*td).mb.mv_costs.is_null()
                                        && !(*cpi_p).td.mb.mv_costs.is_null()
                                    {
                                        *(*td).mb.mv_costs = *(*cpi_p).td.mb.mv_costs;
                                    }
                                    if !(*td).dv_costs_alloc.is_null()
                                        && !(*td).mb.dv_costs.is_null()
                                        && !(*cpi_p).td.mb.dv_costs.is_null()
                                    {
                                        *(*td).mb.dv_costs = *(*cpi_p).td.mb.dv_costs;
                                    }
                                }
                                av1_alloc_mb_data(cpi_p, &raw mut (*td).mb);
                                av1_init_rtc_counters(&raw mut (*td).mb);
                                if (*td).counts != &raw mut (*cpi_p).counts {
                                    assert!(
                                        !(*td).counts.is_null(),
                                        "WorkerMbOp(1) null td.counts"
                                    );
                                    *(*td).counts = (*cpi_p).counts;
                                }
                            }
                            2 => {
                                if a == 0 {
                                    av1_accumulate_rtc_counters(cpi_p, &raw mut (*td).mb);
                                }
                                if i > 0 {
                                    assert!(
                                        !(*td).counts.is_null(),
                                        "WorkerMbOp(2) null td.counts"
                                    );
                                    av1_accumulate_frame_counts(
                                        &raw mut (*cpi_p).counts,
                                        (*td).counts,
                                    );
                                }
                            }
                            3 => {
                                av1_alloc_src_diff_buf(&raw mut (*cpi_p).common, &raw mut (*td).mb)
                            }
                            4 => {
                                if td != main_td {
                                    av1_dealloc_src_diff_buf(&raw mut (*td).mb, a);
                                }
                            }
                            5 => {
                                if td != main_td {
                                    assert!(!(*cpi_p).ppi.is_null(), "WorkerMbOp(5) null ppi");
                                    av1_init_obmc_buffer(&raw mut (*td).mb.obmc_buffer);
                                    if !tpl_alloc_temp_buffers(
                                        &raw mut (*td).tpl_tmp_buffers,
                                        (*(*cpi_p).ppi).tpl_data.tpl_bsize_1d,
                                    ) {
                                        aom_internal_error(
                                            (*cpi_p).common.error,
                                            AOM_CODEC_MEM_ERROR,
                                            c"Error allocating tpl data".as_ptr(),
                                        );
                                    }
                                }
                            }
                            6 => {
                                if td != main_td {
                                    tpl_dealloc_temp_buffers(&raw mut (*td).tpl_tmp_buffers);
                                }
                            }
                            7 => {
                                if td != main_td {
                                    av1_init_obmc_buffer(&raw mut (*td).mb.obmc_buffer);
                                    if !tf_alloc_and_reset_data(
                                        &raw mut (*td).tf_data,
                                        (*cpi_p).tf_ctx.num_pels,
                                        a,
                                    ) {
                                        aom_internal_error(
                                            (*cpi_p).common.error,
                                            AOM_CODEC_MEM_ERROR,
                                            c"Error allocating temporal filter data".as_ptr(),
                                        );
                                    }
                                }
                            }
                            8 => {
                                if td != main_td {
                                    tf_dealloc_data(&raw mut (*td).tf_data, a);
                                }
                            }
                            9 => {
                                if td != main_td {
                                    gm_alloc_data(cpi_p, &raw mut (*td).gm_data);
                                }
                            }
                            10 => {
                                if td != main_td {
                                    gm_dealloc_data(&raw mut (*td).gm_data);
                                }
                            }
                            11 => {
                                if td != main_td {
                                    av1_alloc_mb_wiener_var_pred_buf(&raw mut (*cpi_p).common, td);
                                }
                            }
                            12 => {
                                if td != main_td {
                                    av1_dealloc_mb_wiener_var_pred_buf(td);
                                }
                            }
                            13 => av1_reset_pack_bs_thread_data(td),
                            14 => {
                                assert!(
                                    !(*mt).tile_thr_data.is_null(),
                                    "WorkerMbOp(14) null tile_thr_data"
                                );
                                av1_accumulate_pack_bs_thread_data(
                                    cpi_p,
                                    (*(*mt).tile_thr_data.offset(i as isize)).td,
                                )
                            }
                            _ => unreachable!(),
                        }
                        (0, 0)
                    }
                    MainFfi::DeltaLfSb(mr, mc, sbs, multi, lfc) => {
                        let (cm, xd) = (&raw const (*cpi_p).common, &raw mut (*cpi_p).td.mb.e_mbd);
                        assert!(
                            !(*cm).mi_params.mi_grid_base.is_null()
                                && mr >= 0
                                && mc >= 0
                                && mr < (*cm).mi_params.mi_rows
                                && mc < (*cm).mi_params.mi_cols,
                            "DeltaLfSb null mi_grid_base or OOB"
                        );
                        let off = ((*cm).mi_params.mi_stride * mr + mc) as isize;
                        let slot = *(*cm).mi_params.mi_grid_base.offset(off);
                        assert!(!slot.is_null(), "DeltaLfSb null mi slot");
                        core::update_delta_lf_sb(
                            &mut *slot,
                            &mut (*xd).delta_lf,
                            &mut (*xd).delta_lf_from_base,
                            sbs,
                            multi,
                            lfc,
                        );
                        (0, 0)
                    }
                    MainFfi::PackBsStep(k, a, b, c) => {
                        let ctx = self.pack.as_ref().expect("pack_bs ctx");
                        assert!(
                            !cpi_p.is_null() && !ctx.params.is_null() && !ctx.dst.is_null(),
                            "ethread PackBsStep null ptr"
                        );
                        match k {
                            0 => {
                                assert!(
                                    a < MAX_TILES as usize
                                        && b <= ctx.dst_size
                                        && !(*cpi_p).ppi.is_null()
                                        && !(*cpi_p).common.seq_params.is_null(),
                                    "ethread PackBsStep offset OOB or null ppi/seq_params"
                                );
                                let p = ctx.params.add(a);
                                let tg_dst = ctx.dst.add(b);
                                (*p).dst = tg_dst;
                                (*p).tile_data_curr = tg_dst;
                                av1_write_obu_tg_tile_headers(
                                    cpi_p,
                                    &raw mut (*cpi_p).td.mb.e_mbd,
                                    p,
                                    a as i32,
                                );
                                ((*p).curr_tg_hdr_size as i32, 0)
                            }
                            1 => {
                                assert!(
                                    a.checked_add(c).is_some_and(|e| e <= ctx.dst_size)
                                        && b.checked_add(c).is_some_and(|e| e <= ctx.dst_size),
                                    "ethread PackBsStep copy OOB"
                                );
                                ptr::copy(ctx.dst.add(a), ctx.dst.add(b), c);
                                (0, 0)
                            }
                            _ => unreachable!(),
                        }
                    }
                    MainFfi::PackBsCompact(num_tiles) => {
                        assert!(num_tiles <= MAX_TILES as usize, "ethread pack_bs tiles OOB");
                        let ctx = self.pack.as_ref().expect("pack_bs ctx");
                        assert!(
                            !cpi_p.is_null()
                                && !ctx.params.is_null()
                                && !ctx.dst.is_null()
                                && !ctx.total_size.is_null()
                                && !ctx.largest_tile.is_null()
                                && !ctx.max_tile_size.is_null()
                                && !ctx.obu_hdr_size.is_null()
                                && !ctx.tile_data_start.is_null(),
                            "ethread PackBsCompact null ctx ptr"
                        );
                        let (mut cg, mut first_tg, mut tg_start, mut src_o, mut dst_o) =
                            (0usize, 1, ctx.dst, 0usize, 0usize);
                        for idx in 0..num_tiles {
                            let p = ctx.params.add(idx);
                            let mut ts = 0u32;
                            if (*p).new_tg != 0 {
                                assert!(
                                    (*ctx.total_size as usize) <= ctx.dst_size,
                                    "ethread pack_bs tg_start OOB"
                                );
                                tg_start = ctx.dst.add(*ctx.total_size as usize);
                                cg = (*p).curr_tg_hdr_size as usize;
                                *ctx.tile_data_start =
                                    (*ctx.tile_data_start).offset((*p).curr_tg_hdr_size as isize);
                                *ctx.obu_hdr_size = (*p).obu_header_size;
                            }
                            cg = cg.wrapping_add(core::pack_bs_tile_group_contribution(
                                (*p).buf.size,
                                (*p).is_last_tile_in_tg,
                            ));
                            if (*p).buf.size > *ctx.max_tile_size as usize {
                                *ctx.largest_tile = idx as i32;
                                *ctx.max_tile_size = (*p).buf.size as u32;
                            }
                            ts = ts.wrapping_add(
                                ((*p).buf.size as u32).wrapping_add(*(*p).total_size),
                            );
                            if idx != 0 {
                                assert!(
                                    src_o
                                        .checked_add(ts as usize)
                                        .is_some_and(|e| e <= ctx.dst_size)
                                        && dst_o
                                            .checked_add(ts as usize)
                                            .is_some_and(|e| e <= ctx.dst_size),
                                    "ethread pack_bs compact OOB"
                                );
                                ptr::copy(ctx.dst.add(src_o), ctx.dst.add(dst_o), ts as usize);
                            }
                            if (*p).is_last_tile_in_tg != 0 {
                                av1_write_last_tile_info(
                                    cpi_p,
                                    ctx.fh,
                                    (*p).saved_wb,
                                    &raw mut cg,
                                    tg_start,
                                    &raw mut ts,
                                    ctx.tile_data_start,
                                    ctx.largest_tile,
                                    &raw mut first_tg,
                                    *ctx.obu_hdr_size,
                                    (*p).obu_extn_header,
                                );
                            }
                            src_o = src_o.wrapping_add((*p).tile_buf_size);
                            dst_o = dst_o.wrapping_add(ts as usize);
                            *ctx.total_size = (*ctx.total_size).wrapping_add(ts);
                        }
                        (0, 0)
                    }
                    MainFfi::PpiRead(k) => match k {
                        0 => {
                            assert!(!(*cpi_p).ppi.is_null(), "PpiRead(0) null ppi");
                            (
                                (*(*cpi_p).ppi).rtc_ref.non_reference_frame,
                                (*(*cpi_p).ppi).tpl_data.tpl_mt_sync.rows,
                            )
                        }
                        1 => {
                            let cpi = (*ppi_p).cpi;
                            assert!(!cpi.is_null(), "PpiRead(1) null cpi");
                            (
                                i32::from(is_src_var_for_4x4_sub_blocks_caching_enabled(cpi)),
                                (*cpi).oxcf.kf_cfg.key_freq_max,
                            )
                        }
                        2 => {
                            let cpi = (*ppi_p).cpi;
                            assert!(
                                !cpi.is_null() && !(*cpi).common.seq_params.is_null(),
                                "PpiRead(2) null cpi or seq_params"
                            );
                            (
                                i32::from((*(*cpi).common.seq_params).sb_size),
                                i32::from(
                                    u32::from((*cpi).sf.part_sf.partition_search_type)
                                        == VAR_BASED_PARTITION,
                                ) | (i32::from((*cpi).oxcf.row_mt) << 1),
                            )
                        }
                        3 => {
                            let cpi = (*ppi_p).cpi;
                            assert!(!cpi.is_null(), "PpiRead(3) null cpi");
                            (
                                (*cpi).common.mi_params.mi_rows,
                                (*cpi).common.mi_params.mi_cols,
                            )
                        }
                        4 => {
                            let cpi = (*ppi_p).cpi;
                            assert!(
                                !cpi.is_null() && !(*cpi).common.seq_params.is_null(),
                                "PpiRead(4) null cpi or seq_params"
                            );
                            (
                                (*(*cpi).common.seq_params).mib_size_log2,
                                i32::from((*(*cpi).common.seq_params).sb_size == BLOCK_64X64),
                            )
                        }
                        5 => {
                            assert!(!(*ppi_p).cpi.is_null(), "PpiRead(5) null cpi");
                            (i32::from((*(*ppi_p).cpi).gf_frame_index), 0)
                        }
                        6 => {
                            let seq = (*cpi_p).common.seq_params;
                            assert!(!seq.is_null(), "PpiRead(6) null seq_params");
                            ((*seq).mib_size_log2, (*seq).mib_size)
                        }
                        7 => {
                            assert!(
                                !(*cpi_p).common.seq_params.is_null(),
                                "PpiRead(7) null seq_params"
                            );
                            (i32::from((*(*cpi_p).common.seq_params).sb_size), 0)
                        }
                        _ => unreachable!(),
                    },
                    MainFfi::ResetParallelCurFrames(n) => {
                        assert!(
                            n >= 0 && n as usize <= MAX_PARALLEL_FRAMES as usize,
                            "ethread fpmt count OOB"
                        );
                        for i in 1..n as usize {
                            let pc = (*ppi_p).parallel_cpi[i];
                            assert!(!pc.is_null(), "ResetParallelCurFrames null parallel_cpi");
                            let cf = (*pc).common.cur_frame;
                            if !cf.is_null() {
                                (*cf).ref_count -= 1;
                                (*pc).common.cur_frame = ptr::null_mut();
                            }
                        }
                        (0, 0)
                    }
                    MainFfi::StoreParallelTctx(j, p) => {
                        assert!(
                            j < MAX_PARALLEL_FRAMES as usize && !(*ppi_p).parallel_cpi[j].is_null(),
                            "ethread fpmt OOB or null parallel_cpi"
                        );
                        (*(*ppi_p).parallel_cpi[j]).td.tctx = p.cast();
                        (0, 0)
                    }
                    MainFfi::InitTplSyncRun(nw, mbr) => {
                        assert!(
                            !cpi_p.is_null() && !(*cpi_p).ppi.is_null(),
                            "InitTplSyncRun null cpi/ppi"
                        );
                        let s = &raw mut (*(*cpi_p).ppi).tpl_data.tpl_mt_sync;
                        assert!(
                            mbr >= 0
                                && mbr <= (*s).rows
                                && (mbr == 0 || !(*s).num_finished_cols.is_null()),
                            "InitTplSyncRun rows OOB"
                        );
                        (*s).num_threads_working = nw;
                        if mbr > 0 {
                            core::fill_uninit_sync_i32(
                                slice::from_raw_parts_mut(
                                    (*s).num_finished_cols.cast::<MaybeUninit<i32>>(),
                                    mbr as usize,
                                ),
                                -1,
                            );
                        }
                        (0, 0)
                    }
                    MainFfi::FillIntraSync(len, nw) => {
                        assert!(
                            !cpi_p.is_null() && !(*cpi_p).ppi.is_null(),
                            "FillIntraSync null cpi/ppi"
                        );
                        let s = &raw mut (*(*cpi_p).ppi).intra_row_mt_sync;
                        assert!(
                            len <= (*s).rows.max(0) as usize
                                && (len == 0 || !(*s).num_finished_cols.is_null()),
                            "FillIntraSync len OOB"
                        );
                        (*s).intrabc_extra_top_right_sb_delay = 0;
                        (*s).num_threads_working = nw;
                        (*s).next_mi_row = 0;
                        if len > 0 {
                            core::fill_uninit_sync_i32(
                                slice::from_raw_parts_mut(
                                    (*s).num_finished_cols.cast::<MaybeUninit<i32>>(),
                                    len,
                                ),
                                -1,
                            );
                        }
                        (0, 0)
                    }
                }
            }
        }

        fn with_pack_slices<R>(
            &mut self,
            num_tiles: usize,
            f: impl FnOnce(&mut [PackBSParams], &[TileDataEnc], &mut [PackBSTileOrder]) -> R,
        ) -> R {
            // SAFETY: `num_tiles` is bounds-checked; slices are disjoint on idle main thread.
            unsafe {
                let ctx = self.pack.as_ref().expect("pack_bs ctx");
                assert!(
                    num_tiles <= MAX_TILES as usize
                        && num_tiles as i32 <= (*self.cpi).allocated_tiles,
                    "ethread pack_bs tiles OOB"
                );
                let params = slice::from_raw_parts_mut(ctx.params, num_tiles);
                let tiles = slice::from_raw_parts((*self.cpi).tile_data, num_tiles);
                let order = slice::from_raw_parts_mut(
                    (&raw mut (*self.cpi).mt_info.pack_bs_sync.pack_bs_tile_order).cast(),
                    num_tiles,
                );
                f(params, tiles, order)
            }
        }
    }

    enum MainFfi {
        GetSetjmp(core::ErrTarget),
        ReportAlloc(core::ErrTarget, &'static CStr, i32),
        InternalErr(core::ErrTarget, aom_codec_err_t, &'static CStr),
        CopyErrToPpi(core::ScopeTarget),
        InitCondOrMutex(bool, *mut c_void),
        SyncStep(core::SyncTarget, u8, i32, *mut c_void),
        FillI32(*mut i32, usize, i32),
        FreePtr(*mut c_void),
        ReallocLf(i32, i32),
        ReallocLr(i32, i32, i32),
        CpiHelpers(u8, i32, i32),
        AllocTdSub(u8, i32, *mut c_void, &'static CStr),
        WorkerPool(u8, i32, i32),
        FpmtBindRestore(bool, usize, i32, i32, AVxWorkerHook),
        BindWorker(i32, i32, AVxWorkerHook, *mut c_void),
        WorkerMbOp(u8, i32, i32),
        DeltaLfSb(i32, i32, BLOCK_SIZE, bool, usize),
        PackBsStep(u8, usize, usize, usize),
        PackBsCompact(usize),
        PpiRead(u8),
        ResetParallelCurFrames(i32),
        StoreParallelTctx(usize, *mut c_void),
        InitTplSyncRun(i32, i32),
        FillIntraSync(usize, i32),
    }

    impl core::EthreadHost for RawEthreadHost<'_> {
        fn with_scope(
            &mut self,
            target: core::ScopeTarget,
            body: &mut dyn FnMut(&mut Self),
        ) -> bool {
            match target {
                core::ScopeTarget::CpiCm => {
                    assert!(!self.cpi.is_null(), "with_scope(CpiCm) null cpi")
                }
                core::ScopeTarget::FpmtFrame(fi) => assert!(
                    !self.ppi.is_null() && fi < MAX_PARALLEL_FRAMES as usize,
                    "with_scope(FpmtFrame) null ppi or OOB"
                ),
            }
            // SAFETY: `RawEthreadHost` holds valid main-thread error info for `target`.
            unsafe {
                let err = match target {
                    core::ScopeTarget::CpiCm => (*self.cpi).common.error,
                    core::ScopeTarget::FpmtFrame(fi) => {
                        assert!(
                            fi < (*self.ppi).num_fp_contexts as usize
                                && !(*self.ppi).parallel_cpi[fi].is_null(),
                            "ethread fpmt OOB or null parallel_cpi"
                        );
                        (*(*self.ppi).parallel_cpi[fi]).common.error
                    }
                };
                assert!(!err.is_null(), "with_scope null error_info");
                let ok = crate::jump::scope((&raw mut (*err).jmp).cast(), || {
                    (*err).setjmp = 1;
                    body(self);
                    (*err).setjmp = 0;
                })
                .is_some();
                if !ok {
                    (*err).setjmp = 0;
                }
                ok
            }
        }

        fn op(&mut self, op: core::EthreadOp) -> core::EthreadOut {
            match op {
                core::EthreadOp::CheckSetjmp(t, line, func) => {
                    let sj = self.ffi_main(MainFfi::GetSetjmp(t)).0;
                    core::check_setjmp_active(sj, line, func);
                    core::EthreadOut::Unit
                }
                core::EthreadOp::ReportAllocErr(t, msg, line) => {
                    self.ffi_main(MainFfi::ReportAlloc(t, msg, line));
                    unreachable!()
                }
                core::EthreadOp::InternalErr(t, code, msg) => {
                    self.ffi_main(MainFfi::InternalErr(t, code, msg));
                    unreachable!()
                }
                core::EthreadOp::CopyErrToPpi(t) => {
                    self.ffi_main(MainFfi::CopyErrToPpi(t));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::EnsurePrim(slot, msg, line) => {
                    let is_null = self.with_cpi_mut(|cpi| match slot {
                        core::SyncPrimSlot::EncRowCond => cpi.mt_info.enc_row_mt.cond_.is_null(),
                        core::SyncPrimSlot::EncRowMutex => cpi.mt_info.enc_row_mt.mutex_.is_null(),
                        core::SyncPrimSlot::GmMutex => cpi.mt_info.gm_sync.mutex_.is_null(),
                        core::SyncPrimSlot::TfMutex => cpi.mt_info.tf_sync.mutex_.is_null(),
                        core::SyncPrimSlot::CdefMutex => cpi.mt_info.cdef_sync.mutex_.is_null(),
                        core::SyncPrimSlot::TplMutex => cpi.mt_info.tpl_row_mt.mutex_.is_null(),
                        core::SyncPrimSlot::PackBsMutex => {
                            cpi.mt_info.pack_bs_sync.mutex_.is_null()
                        }
                    });
                    if is_null {
                        let is_cond = matches!(slot, core::SyncPrimSlot::EncRowCond);
                        let bytes = if is_cond {
                            mem::size_of::<pthread_cond_t>()
                        } else {
                            mem::size_of::<pthread_mutex_t>()
                        };
                        let p = self.alloc_checked(
                            bytes,
                            0,
                            false,
                            core::ErrTarget::CpiCm,
                            msg,
                            line,
                            c"av1_init_mt_sync",
                        );
                        self.ffi_main(MainFfi::InitCondOrMutex(is_cond, p));
                        self.with_cpi_mut(|cpi| match slot {
                            core::SyncPrimSlot::EncRowCond => {
                                cpi.mt_info.enc_row_mt.cond_ = p.cast()
                            }
                            core::SyncPrimSlot::EncRowMutex => {
                                cpi.mt_info.enc_row_mt.mutex_ = p.cast()
                            }
                            core::SyncPrimSlot::GmMutex => cpi.mt_info.gm_sync.mutex_ = p.cast(),
                            core::SyncPrimSlot::TfMutex => cpi.mt_info.tf_sync.mutex_ = p.cast(),
                            core::SyncPrimSlot::CdefMutex => {
                                cpi.mt_info.cdef_sync.mutex_ = p.cast()
                            }
                            core::SyncPrimSlot::TplMutex => {
                                cpi.mt_info.tpl_row_mt.mutex_ = p.cast()
                            }
                            core::SyncPrimSlot::PackBsMutex => {
                                cpi.mt_info.pack_bs_sync.mutex_ = p.cast()
                            }
                        });
                    }
                    core::EthreadOut::Unit
                }
                core::EthreadOp::AllocSyncStep {
                    target,
                    kind,
                    idx_or_rows,
                } => {
                    let p = match kind {
                        0 => {
                            assert!(idx_or_rows >= 0, "ethread negative sync rows");
                            if let Some(st) = self.sync_state(target) {
                                assert!(
                                    st.mutex_inited.iter().all(|&b| !b)
                                        && st.cond_inited.iter().all(|&b| !b),
                                    "ethread sync realloc while primitives initialized"
                                );
                            }
                            aom_malloc(
                                mem::size_of::<pthread_mutex_t>()
                                    .wrapping_mul(idx_or_rows as usize),
                            )
                        }
                        4 => {
                            assert!(
                                self.sync_state(target).is_some_and(
                                    |st| idx_or_rows >= 0 && idx_or_rows == st.mutex_cap
                                ),
                                "ethread sync cond cap mismatch"
                            );
                            aom_malloc(
                                mem::size_of::<pthread_cond_t>().wrapping_mul(idx_or_rows as usize),
                            )
                        }
                        8 => {
                            assert!(
                                self.sync_state(target).is_some_and(
                                    |st| idx_or_rows >= 0 && idx_or_rows == st.mutex_cap
                                ),
                                "ethread sync cols cap mismatch"
                            );
                            aom_malloc(mem::size_of::<i32>().wrapping_mul(idx_or_rows as usize))
                        }
                        _ => ptr::null_mut(),
                    };
                    let r = self
                        .ffi_main(MainFfi::SyncStep(target, kind, idx_or_rows, p))
                        .0;
                    if matches!(kind, 0 | 1 | 4 | 5 | 8) {
                        core::EthreadOut::Bool(r != 0)
                    } else {
                        core::EthreadOut::Unit
                    }
                }
                core::EthreadOp::CommitSyncHeader { target, rows } => {
                    self.ffi_main(MainFfi::SyncStep(target, 9, rows, ptr::null_mut()));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::DestroySyncArrays(target) => {
                    self.ffi_main(MainFfi::SyncStep(target, 10, 0, ptr::null_mut()));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::FillSyncCols(core::SyncTarget::IntraRow, len, nw) => {
                    self.ffi_main(MainFfi::FillIntraSync(len, nw));
                    self.with_cpi_mut(|cpi| cpi.mt_info.enc_row_mt.mb_wiener_mt_exit = false);
                    core::EthreadOut::Unit
                }
                core::EthreadOp::FillSyncCols(..) => unreachable!(),
                core::EthreadOp::QueryInitMtSync => {
                    let (num_lf_w, lr_used_i) =
                        self.ffi_main(MainFfi::CpiHelpers(0, MOD_LPF as i32, 0));
                    let lr_used = lr_used_i != 0;
                    let (num_rows_lr, num_planes) = if lr_used {
                        self.ffi_main(MainFfi::CpiHelpers(1, 0, 0))
                    } else {
                        (0, 0)
                    };
                    let num_lr_w = if lr_used {
                        self.ffi_main(MainFfi::CpiHelpers(0, MOD_LR as i32, 0)).0
                    } else {
                        0
                    };
                    self.with_cpi_mut(|cpi| {
                        let sb_rows = core::sb_rows_in_frame(cpi.common.height >> 2, 5);
                        let lf = &cpi.mt_info.lf_row_sync;
                        let lr = &cpi.mt_info.lr_row_sync;
                        core::EthreadOut::InitMtSync {
                            row_mt: cpi.oxcf.row_mt,
                            lf_need: core::lf_sync_needs_realloc(
                                lf.sync_range,
                                lf.rows,
                                lf.num_workers,
                                sb_rows,
                                num_lf_w,
                            ),
                            sb_rows,
                            num_lf_w,
                            lr_need: lr_used
                                && core::lr_sync_needs_realloc(
                                    lr.sync_range,
                                    lr.rows,
                                    lr.num_workers,
                                    lr.num_planes,
                                    num_rows_lr,
                                    num_lr_w,
                                    num_planes,
                                ),
                            num_rows_lr,
                            num_lr_w,
                            num_planes,
                        }
                    })
                }
                core::EthreadOp::ReallocLfSync(sb, nw) => {
                    self.ffi_main(MainFfi::ReallocLf(sb, nw));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::ReallocLrSync(w, r, p) => {
                    self.ffi_main(MainFfi::ReallocLr(w, r, p));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryInitTileThrData => {
                    let (src_var_i, key_freq_max) = self.ffi_main(MainFfi::PpiRead(1));
                    let (sb_i, flags) = self.ffi_main(MainFfi::PpiRead(2));
                    self.with_ppi_mut(|ppi, _| {
                        let p = &ppi.p_mt_info;
                        core::EthreadOut::InitTileThr {
                            num_workers: p.num_workers,
                            num_enc_workers: core::num_mod_workers_for_alloc(
                                &p.num_mod_workers,
                                p.num_workers,
                                MOD_ENC,
                            ),
                            num_fp_workers: p.num_mod_workers[MOD_FP as usize],
                            is_highbitdepth: i32::from(ppi.seq_params.use_highbitdepth),
                            key_freq_max,
                            plane_types: ((PLANE_TYPES as i32) >> ppi.seq_params.monochrome)
                                as usize,
                            src_var_en: src_var_i != 0,
                            sb_size: sb_i as BLOCK_SIZE,
                            ppi_sb_size: ppi.seq_params.sb_size,
                            var_based_part: (flags & 1) != 0,
                            row_mt: (flags & 2) != 0,
                            num_fp_contexts: ppi.num_fp_contexts,
                            workers_non_null: !p.workers.is_null(),
                            thr_non_null: !p.tile_thr_data.is_null(),
                        }
                    })
                }
                core::EthreadOp::AllocInto(slot, msg, line, func) => {
                    let spec = match slot {
                        core::AllocSlot::Workers(n) => Some((
                            n.checked_mul(mem::size_of::<AVxWorker>())
                                .filter(|_| i32::try_from(n).is_ok())
                                .expect("ethread Workers alloc overflow"),
                            0,
                            false,
                            core::ErrTarget::Ppi,
                        )),
                        core::AllocSlot::TileThrData(n) => Some((
                            n.checked_mul(mem::size_of::<EncWorkerData>())
                                .filter(|_| i32::try_from(n).is_ok())
                                .expect("ethread TileThrData alloc overflow"),
                            0,
                            true,
                            core::ErrTarget::Ppi,
                        )),
                        core::AllocSlot::RowCtx(_, n) => Some((
                            n.checked_mul(mem::size_of::<FRAME_CONTEXT>())
                                .expect("ethread RowCtx alloc overflow"),
                            16,
                            false,
                            core::ErrTarget::CpiCm,
                        )),
                        core::AllocSlot::NumTileColsDone(n) => Some((
                            n.checked_mul(mem::size_of::<i32>())
                                .expect("ethread NumTileColsDone alloc overflow"),
                            0,
                            false,
                            core::ErrTarget::CpiCm,
                        )),
                        core::AllocSlot::Td(_) => Some((
                            mem::size_of::<ThreadData>(),
                            32,
                            false,
                            core::ErrTarget::Ppi,
                        )),
                        core::AllocSlot::TdTmpConvDst(_) => Some((
                            (1 << 14) * mem::size_of::<CONV_BUF_TYPE>(),
                            32,
                            false,
                            core::ErrTarget::Ppi,
                        )),
                        core::AllocSlot::TdUpsamplePred(_, b) => {
                            Some((b, 16, false, core::ErrTarget::Ppi))
                        }
                        core::AllocSlot::TdHashBuf(_, _) => {
                            Some((4096 * mem::size_of::<u32>(), 0, false, core::ErrTarget::Ppi))
                        }
                        core::AllocSlot::TdCounts(_) => Some((
                            mem::size_of::<FRAME_COUNTS>(),
                            0,
                            true,
                            core::ErrTarget::Ppi,
                        )),
                        core::AllocSlot::TdPalette(_) => Some((
                            mem::size_of::<PALETTE_BUFFER>(),
                            16,
                            false,
                            core::ErrTarget::Ppi,
                        )),
                        core::AllocSlot::TdTmpPredBuf(_, _) => {
                            Some((2 * 3 * (1 << 14), 32, false, core::ErrTarget::Ppi))
                        }
                        core::AllocSlot::TdPixelGrad(_, n) => Some((
                            n.wrapping_mul(mem::size_of::<PixelLevelGradientInfo>()),
                            0,
                            false,
                            core::ErrTarget::Ppi,
                        )),
                        core::AllocSlot::TdSrcVar(_, n) => Some((
                            n.wrapping_mul(mem::size_of::<Block4x4VarInfo>()),
                            0,
                            false,
                            core::ErrTarget::Ppi,
                        )),
                        core::AllocSlot::TdVt64(_, n) => Some((
                            n.wrapping_mul(mem::size_of::<VP64x64>()),
                            0,
                            false,
                            core::ErrTarget::Ppi,
                        )),
                        core::AllocSlot::TdTctx(_) | core::AllocSlot::ParallelTctx(_) => Some((
                            mem::size_of::<FRAME_CONTEXT>(),
                            16,
                            false,
                            core::ErrTarget::Ppi,
                        )),
                        core::AllocSlot::TdSharedCoeff(_)
                        | core::AllocSlot::TdFirstpassCtx(_)
                        | core::AllocSlot::TdSmsTree(_)
                        | core::AllocSlot::TdObmcComp(_) => None,
                    };
                    if matches!(
                        slot,
                        core::AllocSlot::Workers(_) | core::AllocSlot::TileThrData(_)
                    ) {
                        assert!(
                            self.workers_inited.iter().all(|&inited| !inited)
                                && self.with_ppi_mut(|ppi, _| ppi.p_mt_info.num_workers == 0),
                            "AllocInto(Workers/TileThrData) while workers are active"
                        );
                    } else if matches!(slot, core::AllocSlot::NumTileColsDone(_)) {
                        assert!(
                            self.with_cpi_mut(|cpi| {
                                cpi.mt_info.enc_row_mt.allocated_sb_rows == 0
                            }),
                            "AllocInto(NumTileColsDone) while enc_row_mt is already allocated"
                        );
                    }
                    let ptr = match spec {
                        Some((bytes, align, zero, tgt)) => {
                            self.alloc_checked(bytes, align, zero, tgt, msg, line, func)
                        }
                        None => ptr::null_mut(),
                    };
                    match slot {
                        core::AllocSlot::Workers(n) => {
                            self.workers_cap = Some(n);
                            self.workers_inited = vec![false; n];
                            self.with_ppi_mut(|ppi, _| ppi.p_mt_info.workers = ptr.cast());
                        }
                        core::AllocSlot::TileThrData(n) => {
                            self.tile_thr_data_cap = Some(n);
                            self.with_ppi_mut(|ppi, _| ppi.p_mt_info.tile_thr_data = ptr.cast());
                        }
                        core::AllocSlot::RowCtx(idx, _) => {
                            self.with_tile_mut(idx, |_, t| t.row_ctx = ptr.cast())
                        }
                        core::AllocSlot::NumTileColsDone(n) => {
                            self.num_tile_cols_done_cap = Some(n);
                            self.with_cpi_mut(|cpi| {
                                cpi.mt_info.enc_row_mt.num_tile_cols_done = ptr.cast()
                            });
                        }
                        core::AllocSlot::Td(i) => {
                            self.ffi_main(MainFfi::AllocTdSub(0, i, ptr, msg));
                        }
                        core::AllocSlot::TdSharedCoeff(i) => {
                            self.ffi_main(MainFfi::AllocTdSub(1, i, ptr, msg));
                        }
                        core::AllocSlot::TdTmpConvDst(i) => {
                            self.with_ppi_td_mut(i, |td| td.tmp_conv_dst = ptr.cast())
                        }
                        core::AllocSlot::TdFirstpassCtx(i) => {
                            self.ffi_main(MainFfi::AllocTdSub(2, i, ptr, msg));
                        }
                        core::AllocSlot::TdUpsamplePred(i, _) => {
                            self.with_ppi_td_mut(i, |td| td.upsample_pred = ptr.cast())
                        }
                        core::AllocSlot::TdSmsTree(i) => {
                            self.ffi_main(MainFfi::AllocTdSub(3, i, ptr, msg));
                        }
                        core::AllocSlot::TdHashBuf(i, x) => {
                            self.with_ppi_td_mut(i, |td| td.hash_value_buffer[x] = ptr.cast())
                        }
                        core::AllocSlot::TdCounts(i) => {
                            self.with_ppi_td_mut(i, |td| td.counts = ptr.cast())
                        }
                        core::AllocSlot::TdPalette(i) => {
                            self.with_ppi_td_mut(i, |td| td.palette_buffer = ptr.cast())
                        }
                        core::AllocSlot::TdObmcComp(i) => {
                            self.ffi_main(MainFfi::AllocTdSub(4, i, ptr, msg));
                        }
                        core::AllocSlot::TdTmpPredBuf(i, j) => {
                            self.with_ppi_td_mut(i, |td| td.tmp_pred_bufs[j] = ptr.cast())
                        }
                        core::AllocSlot::TdPixelGrad(i, _) => {
                            self.with_ppi_td_mut(i, |td| td.pixel_gradient_info = ptr.cast())
                        }
                        core::AllocSlot::TdSrcVar(i, _) => self.with_ppi_td_mut(i, |td| {
                            td.src_var_info_of_4x4_sub_blocks = ptr.cast()
                        }),
                        core::AllocSlot::TdVt64(i, _) => {
                            self.with_ppi_td_mut(i, |td| td.vt64x64 = ptr.cast())
                        }
                        core::AllocSlot::TdTctx(i) => {
                            self.with_ppi_td_mut(i, |td| td.tctx = ptr.cast())
                        }
                        core::AllocSlot::ParallelTctx(j) => {
                            self.ffi_main(MainFfi::StoreParallelTctx(j, ptr));
                        }
                    }
                    core::EthreadOut::Unit
                }
                core::EthreadOp::SetPrevNumEncWorkers(n) => {
                    self.with_ppi_mut(|ppi, _| ppi.p_mt_info.prev_num_enc_workers = n);
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryCreateWorkers => {
                    core::EthreadOut::I32(self.with_ppi_mut(|ppi, _| ppi.p_mt_info.num_workers))
                }
                core::EthreadOp::InitResetSyncWorker(i) => {
                    core::EthreadOut::Bool(self.ffi_main(MainFfi::WorkerPool(0, i, 0)).0 != 0)
                }
                core::EthreadOp::TerminateWorker(t) => {
                    self.ffi_main(MainFfi::WorkerPool(1, t, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryFpmtCfg => self.with_ppi_mut(|ppi, oxcf| {
                    let o = oxcf.expect("oxcf");
                    core::EthreadOut::FpmtCfg {
                        cfg: core::FpmtConfig {
                            rc_mode: o.rc_cfg.mode,
                            use_svc: ppi.use_svc,
                            enable_large_scale_tile: o.tile_cfg.enable_large_scale_tile,
                            timing_info_present: o.dec_model_cfg.timing_info_present,
                            mode: o.mode,
                            error_resilient_mode: o.tool_cfg.error_resilient_mode,
                            resize_mode: o.resize_cfg.resize_mode,
                            pass: o.pass,
                            max_threads: o.max_threads,
                            fp_mt: o.fp_mt,
                        },
                        num_fp_contexts: ppi.num_fp_contexts,
                    }
                }),
                core::EthreadOp::ResetParallelCurFrames(n) => {
                    self.ffi_main(MainFfi::ResetParallelCurFrames(n));
                    let gi = self.ffi_main(MainFfi::PpiRead(5)).0;
                    self.with_ppi_mut(|ppi, _| {
                        core::reset_gf_group_for_single_context(&mut ppi.gf_group, gi);
                        ppi.num_fp_contexts = 1;
                    });
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryComputeFpCtx => {
                    let (mi_rows, mi_cols) = self.ffi_main(MainFfi::PpiRead(3));
                    let (mib_size_log2, is_sb_64) = self.ffi_main(MainFfi::PpiRead(4));
                    self.with_ppi_mut(|ppi, oxcf| {
                        let o = oxcf.expect("oxcf");
                        core::EthreadOut::ComputeFpCtx {
                            mi_rows,
                            mi_cols,
                            mib_size_log2,
                            width: o.frm_dim_cfg.width,
                            height: o.frm_dim_cfg.height,
                            is_sb_64: is_sb_64 != 0,
                            max_threads: o.max_threads,
                            tile_cols_cfg: o.tile_cfg.tile_columns,
                            tile_rows_cfg: o.tile_cfg.tile_rows,
                            cur_num_fp: ppi.num_fp_contexts,
                        }
                    })
                }
                core::EthreadOp::SetModFrameEnc(v) => {
                    self.with_ppi_mut(|ppi, _| {
                        ppi.p_mt_info.num_mod_workers[MOD_FRAME_ENC as usize] = v
                    });
                    core::EthreadOut::Unit
                }
                core::EthreadOp::InitParallelFrameCtx => {
                    let (n, m) = self.ffi_main(MainFfi::WorkerPool(4, 0, 0));
                    core::EthreadOut::PairI32(n, m)
                }
                core::EthreadOp::QueryFpmtPrepare => self.with_ppi_mut(|ppi, _| {
                    core::EthreadOut::PairI32(ppi.p_mt_info.num_workers, ppi.num_fp_contexts)
                }),
                core::EthreadOp::PrepareFpmtFrame {
                    frame_idx,
                    worker_off,
                    workers_for_frame,
                    hook,
                } => {
                    self.ffi_main(MainFfi::FpmtBindRestore(
                        true,
                        frame_idx,
                        worker_off,
                        workers_for_frame,
                        Self::hook_fn(hook),
                    ));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::SetPNumWorkers(n) => {
                    self.with_ppi_mut(|ppi, _| ppi.p_mt_info.p_num_workers = n);
                    self.fpmt_err = ptr::null();
                    core::EthreadOut::Unit
                }
                core::EthreadOp::LaunchFpmtWorker(i) => {
                    self.ffi_main(MainFfi::WorkerPool(5, i, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::SyncFpmtWorker(i) => {
                    self.ffi_main(MainFfi::WorkerPool(6, i, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::RestoreFpmtFrame {
                    frame_idx,
                    worker_off,
                } => core::EthreadOut::I32(
                    self.ffi_main(MainFfi::FpmtBindRestore(
                        false, frame_idx, worker_off, 0, None,
                    ))
                    .0,
                ),
                core::EthreadOp::CopyLastFpmtSyncErr => {
                    self.ffi_main(MainFfi::WorkerPool(7, 0, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::ReleaseScaledRefFpmt(i) => {
                    self.ffi_main(MainFfi::WorkerPool(8, i as i32, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::DecRefCountsFpmt(m) => {
                    self.ffi_main(MainFfi::WorkerPool(9, 0, m));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryRowMtDealloc => {
                    self.with_cpi_mut(|cpi| core::EthreadOut::RowMtDealloc {
                        tile_cols: cpi.mt_info.enc_row_mt.allocated_tile_cols,
                        tile_rows: cpi.mt_info.enc_row_mt.allocated_tile_rows,
                        free_row_ctx: cpi.oxcf.algo_cfg.cdf_update_mode != 0,
                    })
                }
                core::EthreadOp::FreeTileRowCtx(idx) => {
                    let p = self.with_tile_mut(idx, |_, t| {
                        let old = t.row_ctx.cast();
                        t.row_ctx = ptr::null_mut();
                        old
                    });
                    self.ffi_main(MainFfi::FreePtr(p));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::FinishRowMtDealloc => {
                    self.num_tile_cols_done_cap = Some(0);
                    let p = self.with_cpi_mut(|cpi| {
                        let e = &mut cpi.mt_info.enc_row_mt;
                        let old = e.num_tile_cols_done.cast();
                        e.num_tile_cols_done = ptr::null_mut();
                        e.allocated_tile_cols = 0;
                        e.allocated_tile_rows = 0;
                        e.allocated_rows = 0;
                        e.allocated_cols = 0;
                        e.allocated_sb_rows = 0;
                        old
                    });
                    self.ffi_main(MainFfi::FreePtr(p));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryRowMtAlloc => {
                    let mib_log2 = self.ffi_main(MainFfi::PpiRead(6)).0;
                    self.with_cpi_mut(|cpi| core::EthreadOut::RowMtAlloc {
                        tile_cols: cpi.common.tiles.cols,
                        tile_rows: cpi.common.tiles.rows,
                        allocated_tiles: cpi.allocated_tiles,
                        sb_rows: core::sb_rows_in_frame(cpi.common.mi_params.mi_rows, mib_log2),
                    })
                }
                core::EthreadOp::CommitRowMtAllocDims(tc, tr) => {
                    self.with_cpi_mut(|cpi| {
                        cpi.mt_info.enc_row_mt.allocated_tile_cols = tc;
                        cpi.mt_info.enc_row_mt.allocated_tile_rows = tr;
                    });
                    core::EthreadOut::Unit
                }
                core::EthreadOp::FinishRowMtAlloc(r, c, sb) => {
                    assert!(
                        sb >= 0
                            && self
                                .num_tile_cols_done_cap
                                .is_some_and(|cap| (sb as usize) <= cap),
                        "FinishRowMtAlloc sb_rows exceeds num_tile_cols_done_cap"
                    );
                    self.with_cpi_mut(|cpi| {
                        let e = &mut cpi.mt_info.enc_row_mt;
                        e.allocated_rows = r;
                        e.allocated_cols = c;
                        e.allocated_sb_rows = sb;
                    });
                    core::EthreadOut::Unit
                }
                core::EthreadOp::LaunchWorker(i) => {
                    self.ffi_main(MainFfi::WorkerPool(2, i, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::SyncWorkers(n) => {
                    self.ffi_main(MainFfi::WorkerPool(3, n, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryEncAccum => {
                    let (intra, num_planes) = self.ffi_main(MainFfi::CpiHelpers(2, 0, 0));
                    self.with_cpi_mut(|cpi| core::EthreadOut::EncAccum {
                        is_intra_only: intra != 0,
                        num_planes,
                        free_mv: cpi.sf.inter_sf.mv_cost_upd_level != INTERNAL_COST_UPD_OFF,
                        free_dv: cpi.sf.intra_sf.dv_cost_upd_level != INTERNAL_COST_UPD_OFF,
                    })
                }
                core::EthreadOp::DeallocWorkerMb(i, np) => {
                    self.ffi_main(MainFfi::WorkerMbOp(0, i, np));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::PrepareEncWorker { idx, hook } => {
                    self.ffi_main(MainFfi::BindWorker(
                        idx,
                        idx,
                        Self::hook_fn(hook),
                        ptr::null_mut(),
                    ));
                    let (need_mv, check_dv) = self.with_cpi_td_mut(idx, |cpi, td_opt| {
                        let need_mv = td_opt.is_some()
                            && cpi.sf.inter_sf.mv_cost_upd_level != INTERNAL_COST_UPD_OFF;
                        let check_dv = td_opt.is_some()
                            && cpi.sf.intra_sf.dv_cost_upd_level != INTERNAL_COST_UPD_OFF;
                        let td = td_opt.unwrap_or(&mut cpi.td);
                        td.intrabc_used = 0;
                        td.deltaq_used = 0;
                        td.abs_sum_level = 0;
                        td.rd_counts.seg_tmp_pred_cost = [0, 0];
                        td.mb.palette_pixels = 0;
                        (need_mv, check_dv)
                    });
                    let mv_p = if need_mv {
                        let p = self.alloc_checked(
                            mem::size_of::<MvCosts>(),
                            0,
                            false,
                            core::ErrTarget::CpiCm,
                            c"Failed to allocate thread_data->td->mv_costs_alloc",
                            1623,
                            c"prepare_enc_workers",
                        );
                        // Store immediately before fallible `dv_p` alloc so OOM unwind does not leak `mv_p`.
                        self.with_cpi_td_mut(idx, |_, td_opt| {
                            if let Some(td) = td_opt {
                                td.mv_costs_alloc = p.cast();
                            }
                        });
                        p
                    } else {
                        ptr::null_mut()
                    };
                    let dv_p = if check_dv && self.ffi_main(MainFfi::CpiHelpers(5, 0, 0)).0 != 0 {
                        let p = self.alloc_checked(
                            mem::size_of::<IntraBCMVCosts>(),
                            0,
                            false,
                            core::ErrTarget::CpiCm,
                            c"Failed to allocate thread_data->td->dv_costs_alloc",
                            1635,
                            c"prepare_enc_workers",
                        );
                        self.with_cpi_td_mut(idx, |_, td_opt| {
                            if let Some(td) = td_opt {
                                td.dv_costs_alloc = p.cast();
                            }
                        });
                        p
                    } else {
                        ptr::null_mut()
                    };
                    self.with_cpi_td_mut(idx, |cpi, td_opt| {
                        if let Some(td) = td_opt {
                            td.mb = cpi.td.mb;
                            td.rd_counts = cpi.td.rd_counts;
                            td.mb.obmc_buffer = td.obmc_buffer;
                            td.mb.intrabc_hash_info.hash_value_buffer = td.hash_value_buffer;
                            if !mv_p.is_null() {
                                td.mb.mv_costs = td.mv_costs_alloc;
                            }
                            if check_dv {
                                td.mb.dv_costs = ptr::null_mut();
                                if !dv_p.is_null() {
                                    td.mb.dv_costs = td.dv_costs_alloc;
                                }
                            }
                            td.mb.palette_pixels = 0;
                            td.mb.palette_buffer = td.palette_buffer;
                            td.mb.comp_rd_buffer = td.comp_rd_buffer;
                            td.mb.tmp_conv_dst = td.tmp_conv_dst;
                            td.mb.upsample_pred = td.upsample_pred;
                            td.mb.tmp_pred_bufs = td.tmp_pred_bufs;
                            td.mb.pixel_gradient_info = td.pixel_gradient_info;
                            td.mb.src_var_info_of_4x4_sub_blocks =
                                td.src_var_info_of_4x4_sub_blocks;
                            td.mb.e_mbd.tmp_conv_dst = td.mb.tmp_conv_dst;
                            td.mb.e_mbd.tmp_upsample_pred = td.mb.upsample_pred;
                            td.mb.e_mbd.tmp_obmc_bufs = td.mb.tmp_pred_bufs;
                        }
                    });
                    self.ffi_main(MainFfi::WorkerMbOp(1, idx, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::AccumEncWorker {
                    idx,
                    is_intra_only,
                    num_planes,
                    free_mv,
                    free_dv,
                } => {
                    self.ffi_main(MainFfi::WorkerMbOp(2, idx, i32::from(is_intra_only)));
                    let (mv_free, dv_free) = self.with_cpi_td_mut(idx, |cpi, td_opt| {
                        if let Some(td) = td_opt {
                            cpi.intrabc_used |= td.intrabc_used;
                            cpi.deltaq_used |= td.deltaq_used;
                            cpi.palette_pixel_num += td.mb.palette_pixels;
                            core::accumulate_rd_opt(&mut cpi.td.rd_counts, &td.rd_counts);
                            cpi.td.mb.txfm_search_info.txb_split_count = cpi
                                .td
                                .mb
                                .txfm_search_info
                                .txb_split_count
                                .wrapping_add(td.mb.txfm_search_info.txb_split_count);
                            let mv = if free_mv {
                                let p = td.mv_costs_alloc.cast::<c_void>();
                                td.mv_costs_alloc = ptr::null_mut();
                                p
                            } else {
                                ptr::null_mut()
                            };
                            let dv = if free_dv {
                                let p = td.dv_costs_alloc.cast::<c_void>();
                                td.dv_costs_alloc = ptr::null_mut();
                                p
                            } else {
                                ptr::null_mut()
                            };
                            (mv, dv)
                        } else {
                            cpi.intrabc_used |= cpi.td.intrabc_used;
                            cpi.deltaq_used |= cpi.td.deltaq_used;
                            cpi.palette_pixel_num += cpi.td.mb.palette_pixels;
                            (ptr::null_mut(), ptr::null_mut())
                        }
                    });
                    if !mv_free.is_null() {
                        self.ffi_main(MainFfi::FreePtr(mv_free));
                    }
                    if !dv_free.is_null() {
                        self.ffi_main(MainFfi::FreePtr(dv_free));
                    }
                    self.ffi_main(MainFfi::WorkerMbOp(0, idx, num_planes));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::PrepareFpWorker(i, hook) => {
                    self.ffi_main(MainFfi::BindWorker(
                        i,
                        i,
                        Self::hook_fn(hook),
                        ptr::null_mut(),
                    ));
                    self.with_cpi_td_mut(i, |cpi, td_opt| {
                        if let Some(td) = td_opt {
                            td.mb = cpi.td.mb;
                        }
                    });
                    self.ffi_main(MainFfi::WorkerMbOp(3, i, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::DeallocFpSrcDiff(i, np) => {
                    self.ffi_main(MainFfi::WorkerMbOp(4, i, np));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryTileMt => self.with_cpi_mut(|cpi| core::EthreadOut::TileMt {
                    tile_cols: cpi.common.tiles.cols,
                    tile_rows: cpi.common.tiles.rows,
                    allocated_tiles: cpi.allocated_tiles,
                    tile_data_non_null: !cpi.tile_data.is_null(),
                    num_workers: cpi.mt_info.num_mod_workers[MOD_ENC as usize]
                        .min(cpi.mt_info.num_workers),
                }),
                core::EthreadOp::AllocTileData => {
                    self.ffi_main(MainFfi::CpiHelpers(3, 0, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::InitTileData => {
                    self.ffi_main(MainFfi::CpiHelpers(4, 0, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::InitLpfPipeline(nw) => {
                    let (use_lf, skip_i) = self.ffi_main(MainFfi::CpiHelpers(10, 0, 0));
                    let non_ref = self.ffi_main(MainFfi::PpiRead(0)).0;
                    let pipe = self.with_cpi_mut(|cpi| {
                        let p = core::should_pipeline_lpf_mt_with_enc(
                            cpi.oxcf.mode,
                            cpi.oxcf.speed,
                            cpi.sf.lpf_sf.lpf_pick,
                            cpi.oxcf.algo_cfg.loopfilter_control,
                            non_ref,
                            cpi.common.features.allow_intrabc,
                            skip_i as u32,
                        );
                        cpi.mt_info.pipeline_lpf_mt_with_enc = p;
                        p
                    });
                    if pipe != 0 {
                        self.ffi_main(MainFfi::CpiHelpers(11, 0, 0));
                        if use_lf != 0 && self.ffi_main(MainFfi::CpiHelpers(12, 0, 0)).0 != 0 {
                            for i in (0..nw).rev() {
                                self.ffi_main(MainFfi::CpiHelpers(13, i, 0));
                            }
                        }
                    }
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryRowMtEnc => {
                    let mib = self.ffi_main(MainFfi::PpiRead(6)).0;
                    self.with_cpi_mut(|cpi| {
                        let cm = &cpi.common;
                        let sb_rows = core::sb_rows_in_frame(cm.mi_params.mi_rows, mib);
                        let (max_r, max_c) = core::compute_max_sb_rows_cols(
                            cm.tiles.rows,
                            cm.tiles.cols,
                            mib,
                            cm.mi_params.mi_rows,
                            cm.mi_params.mi_cols,
                            &cm.tiles.row_start_sb,
                            &cm.tiles.col_start_sb,
                        );
                        core::EthreadOut::RowMtEnc {
                            tile_cols: cm.tiles.cols,
                            tile_rows: cm.tiles.rows,
                            allocated_tiles: cpi.allocated_tiles,
                            tile_data_non_null: !cpi.tile_data.is_null(),
                            sb_rows_in_frame: sb_rows,
                            max_sb_rows: max_r,
                            max_sb_cols: max_c,
                            alloc_row_mt: core::row_mt_needs_alloc(
                                &cpi.mt_info.enc_row_mt,
                                cm.tiles.cols,
                                cm.tiles.rows,
                                max_r,
                                max_c,
                                sb_rows,
                            ),
                            cdf_update_mode: i32::from(cpi.oxcf.algo_cfg.cdf_update_mode),
                            num_workers: cpi.mt_info.num_mod_workers[MOD_ENC as usize]
                                .min(cpi.mt_info.num_workers),
                            delta_lf_present: cm.delta_q_info.delta_lf_present_flag != 0,
                        }
                    })
                }
                core::EthreadOp::InitRowMtRun(nt, nw, sbr) => {
                    let cap = self.num_tile_cols_done_cap;
                    let done_p = self.with_cpi_mut(|cpi| {
                        let e = &mut cpi.mt_info.enc_row_mt;
                        let alloc_sb = e.allocated_sb_rows.max(0) as usize;
                        assert!(
                            sbr <= alloc_sb
                                && cap.is_none_or(|c| alloc_sb <= c && sbr <= c)
                                && (sbr == 0 || !e.num_tile_cols_done.is_null()),
                            "InitRowMtRun sb_rows OOB"
                        );
                        core::init_thread_id_to_tile_id(&mut e.thread_id_to_tile_id, nt, nw);
                        e.row_mt_exit = false;
                        e.num_tile_cols_done
                    });
                    self.ffi_main(MainFfi::FillI32(done_p, sbr, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::InitRowMtTile(idx, tr, max_r) => {
                    let fin_p = self.with_tile_mut(idx, |_, t| {
                        assert!(
                            max_r >= 0
                                && max_r <= t.row_mt_sync.rows
                                && (max_r == 0 || !t.row_mt_sync.num_finished_cols.is_null()),
                            "InitRowMtTile max_r OOB"
                        );
                        t.row_mt_sync.num_finished_cols
                    });
                    let delay = self.ffi_main(MainFfi::CpiHelpers(8, 0, 0)).0;
                    self.with_tile_mut(idx, |_, t| {
                        t.row_mt_sync.next_mi_row = t.tile_info.mi_row_start;
                        t.row_mt_sync.num_threads_working = 0;
                        t.row_mt_sync.intrabc_extra_top_right_sb_delay = delay;
                    });
                    self.ffi_main(MainFfi::FillI32(fin_p, max_r as usize, -1));
                    self.ffi_main(MainFfi::CpiHelpers(9, idx, tr));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::UpdateDeltaLf => {
                    let (_, mib) = self.ffi_main(MainFfi::PpiRead(6));
                    let sbs = self.ffi_main(MainFfi::PpiRead(7)).0 as BLOCK_SIZE;
                    let np = self.ffi_main(MainFfi::CpiHelpers(2, 0, 0)).1;
                    let lfc = if np > 1 {
                        FRAME_LF_COUNT
                    } else {
                        FRAME_LF_COUNT - 2
                    } as usize;
                    let (rows, cols, multi) = self.with_cpi_mut(|cpi| {
                        (
                            cpi.common.tiles.rows,
                            cpi.common.tiles.cols,
                            cpi.common.delta_q_info.delta_lf_multi != 0,
                        )
                    });
                    for row in 0..rows {
                        for col in 0..cols {
                            let ti = self.with_tile_mut(row * cols + col, |_, t| t.tile_info);
                            let mut mr = ti.mi_row_start;
                            while mr < ti.mi_row_end {
                                if mr == ti.mi_row_start {
                                    self.ffi_main(MainFfi::CpiHelpers(7, np, 0));
                                }
                                let mut mc = ti.mi_col_start;
                                while mc < ti.mi_col_end {
                                    self.ffi_main(MainFfi::DeltaLfSb(mr, mc, sbs, multi, lfc));
                                    mc += mib;
                                }
                                mr += mib;
                            }
                        }
                    }
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryFpRowMtEnc => {
                    let mib = self.ffi_main(MainFfi::PpiRead(6)).0;
                    let (fp_nw, num_planes) = self.ffi_main(MainFfi::CpiHelpers(6, 0, 0));
                    self.with_cpi_mut(|cpi| {
                        let cm = &cpi.common;
                        let max_r = core::fp_compute_max_mb_rows(
                            cm.tiles.rows,
                            mib,
                            cpi.fp_block_size,
                            cm.mi_params.mi_rows,
                            &cm.tiles.row_start_sb,
                        );
                        let nw = if cpi.mt_info.num_mod_workers[MOD_FP as usize] == 0 {
                            fp_nw
                        } else {
                            cpi.mt_info.num_mod_workers[MOD_FP as usize]
                        }
                        .min(cpi.mt_info.num_workers);
                        core::EthreadOut::FpRowMtEnc {
                            tile_cols: cm.tiles.cols,
                            tile_rows: cm.tiles.rows,
                            allocated_tiles: cpi.allocated_tiles,
                            tile_data_non_null: !cpi.tile_data.is_null(),
                            max_mb_rows: max_r,
                            alloc_row_mt: core::fp_row_mt_needs_alloc(
                                &cpi.mt_info.enc_row_mt,
                                cm.tiles.cols,
                                cm.tiles.rows,
                                max_r,
                            ),
                            num_workers: nw,
                            num_planes,
                        }
                    })
                }
                core::EthreadOp::InitFpRowMtRun(nt, nw) => {
                    self.with_cpi_mut(|cpi| {
                        let e = &mut cpi.mt_info.enc_row_mt;
                        core::init_thread_id_to_tile_id(&mut e.thread_id_to_tile_id, nt, nw);
                        e.firstpass_mt_exit = false;
                    });
                    core::EthreadOut::Unit
                }
                core::EthreadOp::InitFpRowMtTile(idx, max_r) => {
                    let fin_p = self.with_tile_mut(idx, |_, t| {
                        assert!(
                            max_r >= 0
                                && max_r <= t.row_mt_sync.rows
                                && (max_r == 0 || !t.row_mt_sync.num_finished_cols.is_null()),
                            "InitFpRowMtTile max_r OOB"
                        );
                        t.row_mt_sync.next_mi_row = t.tile_info.mi_row_start;
                        t.row_mt_sync.num_threads_working = 0;
                        t.row_mt_sync.intrabc_extra_top_right_sb_delay = 0;
                        t.row_mt_sync.num_finished_cols
                    });
                    self.ffi_main(MainFfi::FillI32(fin_p, max_r as usize, -1));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryTplMt => {
                    let sync_rows = self.ffi_main(MainFfi::PpiRead(0)).1;
                    self.with_cpi_mut(|cpi| core::EthreadOut::TplMt {
                        mb_rows: cpi.common.mi_params.mb_rows,
                        sync_rows,
                        num_workers: cpi.mt_info.num_mod_workers[MOD_TPL as usize]
                            .min(cpi.mt_info.num_workers),
                    })
                }
                core::EthreadOp::InitTplMtRun(nw, mbr) => {
                    self.with_cpi_mut(|cpi| cpi.mt_info.tpl_row_mt.tpl_mt_exit = false);
                    self.ffi_main(MainFfi::InitTplSyncRun(nw, mbr));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::PrepareTplWorker(i) => {
                    self.ffi_main(MainFfi::BindWorker(
                        i,
                        i,
                        Some(tpl_worker_hook),
                        ptr::null_mut(),
                    ));
                    self.with_cpi_td_mut(i, |cpi, td_opt| {
                        if let Some(td) = td_opt {
                            td.mb = cpi.td.mb;
                            td.mb.tmp_conv_dst = td.tmp_conv_dst;
                            td.mb.e_mbd.tmp_conv_dst = td.mb.tmp_conv_dst;
                            td.mb.upsample_pred = td.upsample_pred;
                            td.mb.e_mbd.tmp_upsample_pred = td.mb.upsample_pred;
                        }
                    });
                    self.ffi_main(MainFfi::WorkerMbOp(5, i, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::DeallocTplWorker(i) => {
                    self.ffi_main(MainFfi::WorkerMbOp(6, i, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryTfMt => self.with_cpi_mut(|cpi| {
                    cpi.mt_info.tf_sync.next_tf_row = 0;
                    cpi.mt_info.tf_sync.tf_mt_exit = false;
                    core::EthreadOut::TfMt {
                        is_highbitdepth: cpi.tf_ctx.is_highbitdepth,
                        num_workers: cpi.mt_info.num_mod_workers[MOD_TF as usize]
                            .min(cpi.mt_info.num_workers),
                    }
                }),
                core::EthreadOp::PrepareTfWorker(i, hbd) => {
                    self.ffi_main(MainFfi::BindWorker(
                        i,
                        i,
                        Some(tf_worker_hook),
                        ptr::null_mut(),
                    ));
                    self.with_cpi_td_mut(i, |cpi, td_opt| {
                        if let Some(td) = td_opt {
                            td.mb = cpi.td.mb;
                            td.mb.upsample_pred = td.upsample_pred;
                            td.mb.e_mbd.tmp_upsample_pred = td.mb.upsample_pred;
                        }
                    });
                    self.ffi_main(MainFfi::WorkerMbOp(7, i, hbd));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::AccumDeallocTfWorker(i, hbd) => {
                    self.with_cpi_td_mut(i, |cpi, td_opt| {
                        if let Some(td) = td_opt {
                            core::tf_accumulate_diff(&mut cpi.td.tf_data.diff, &td.tf_data.diff);
                        }
                    });
                    self.ffi_main(MainFfi::WorkerMbOp(8, i, hbd));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryGmMt => core::EthreadOut::I32(self.with_cpi_mut(|cpi| {
                    cpi.mt_info.gm_sync.job_info = core::default_gm_job_info();
                    let nw = core::compute_gm_workers(
                        cpi.gm_info.num_ref_frames,
                        cpi.sf.gm_sf.prune_ref_frame_for_gm_search != 0,
                        cpi.mt_info.num_workers,
                    );
                    core::assign_thread_to_dir(
                        &mut cpi.mt_info.gm_sync.job_info.thread_id_to_dir,
                        nw,
                    );
                    cpi.mt_info.gm_sync.gm_mt_exit = false;
                    nw
                })),
                core::EthreadOp::PrepareGmWorker(i) => {
                    self.ffi_main(MainFfi::BindWorker(
                        i,
                        i,
                        Some(gm_mt_worker_hook),
                        ptr::null_mut(),
                    ));
                    self.ffi_main(MainFfi::WorkerMbOp(9, i, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::DeallocGmWorker(i) => {
                    self.ffi_main(MainFfi::WorkerMbOp(10, i, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryWienerMt => {
                    core::EthreadOut::I32(self.with_cpi_mut(|cpi| cpi.common.mi_params.mi_rows))
                }
                core::EthreadOp::PrepareWienerWorker(i) => {
                    self.ffi_main(MainFfi::BindWorker(
                        i,
                        0,
                        Some(cal_mb_wiener_var_hook),
                        ptr::null_mut(),
                    ));
                    self.with_cpi_td_mut(i, |cpi, td_opt| {
                        if let Some(td) = td_opt {
                            td.mb = cpi.td.mb;
                        }
                    });
                    self.ffi_main(MainFfi::WorkerMbOp(11, i, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::DeallocWienerWorker(i) => {
                    self.ffi_main(MainFfi::WorkerMbOp(12, i, 0));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::InitCdefMt => core::EthreadOut::I32(self.with_cpi_mut(|cpi| {
                    let s = &mut cpi.mt_info.cdef_sync;
                    core::cdef_reset_state(
                        &mut s.end_of_frame,
                        &mut s.fbr,
                        &mut s.fbc,
                        &mut s.cdef_mt_exit,
                    );
                    cpi.mt_info.num_mod_workers[MOD_CDEF_SEARCH as usize]
                })),
                core::EthreadOp::BindCdefWorker(i) => {
                    self.ffi_main(MainFfi::BindWorker(
                        i,
                        -2,
                        Some(cdef_filter_block_worker_hook),
                        ptr::null_mut(),
                    ));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::QueryPackBs => self.with_cpi_mut(|cpi| core::EthreadOut::PackBs {
                    num_tiles: (cpi.common.tiles.cols * cpi.common.tiles.rows) as usize,
                    num_tg: cpi.num_tg,
                }),
                core::EthreadOp::PreparePackBsPlan {
                    num_tiles,
                    num_tg,
                    dst_size,
                    obu_extn_header,
                    num_workers,
                } => {
                    let (saved_wb, dst_base, dst_cap, params_ptr) = {
                        let c = self.pack.as_ref().expect("pack_bs ctx");
                        assert!(
                            !c.dst.is_null() && !c.params.is_null(),
                            "PreparePackBsPlan null ctx"
                        );
                        (c.saved_wb, c.dst, c.dst_size, c.params)
                    };
                    assert!(
                        num_tiles > 0
                            && num_tiles <= MAX_TILES as usize
                            && num_tg > 0
                            && dst_size <= dst_cap,
                        "PreparePackBsPlan dims or dst_size OOB"
                    );
                    let frame_size_mi = self.with_cpi_mut(|cpi| {
                        cpi.common.mi_params.mi_rows * cpi.common.mi_params.mi_cols
                    });
                    let mut tg_size_mi = [0i32; 512];
                    let tg_size_in_tiles = self.with_pack_slices(num_tiles, |params, tiles, _| {
                        let mut tis = [TileInfo {
                            mi_row_start: 0,
                            mi_row_end: 0,
                            mi_col_start: 0,
                            mi_col_end: 0,
                            tile_row: 0,
                            tile_col: 0,
                        }; 512];
                        for (dst, src) in tis[..num_tiles].iter_mut().zip(tiles.iter()) {
                            *dst = src.tile_info;
                        }
                        core::init_pack_bs_tile_metadata(
                            params,
                            &tis[..num_tiles],
                            num_tg,
                            saved_wb,
                            obu_extn_header,
                            &mut tg_size_mi,
                        )
                    });
                    let (
                        mut tg_buf_size,
                        mut tg_start_offsets,
                        mut remain,
                        mut off,
                        mut first_tile,
                    ) = ([0usize; 512], [0usize; 512], dst_size, 0usize, 0usize);
                    // The tiles may not fill all `num_tg` groups. C also writes headers for the
                    // groups without tiles, past the end of `dst`, and never reads them back.
                    let used_tg = num_tiles.div_ceil(tg_size_in_tiles as usize);
                    for tg_idx in 0..used_tg {
                        assert!(first_tile < num_tiles, "PreparePackBsPlan first_tile OOB");
                        let chunk = core::bs_chunk_size(
                            tg_size_mi[tg_idx],
                            frame_size_mi,
                            &mut remain,
                            dst_size,
                            tg_idx + 1 == used_tg,
                        );
                        assert!(
                            off <= dst_cap && off.checked_add(chunk).is_some_and(|e| e <= dst_cap),
                            "PreparePackBsPlan chunk OOB"
                        );
                        tg_start_offsets[tg_idx] = off;
                        let hdr =
                            self.ffi_main(MainFfi::PackBsStep(0, first_tile, off, 0)).0 as usize;
                        assert!(hdr <= chunk, "PreparePackBsPlan header > chunk");
                        off = off.wrapping_add(chunk);
                        tg_buf_size[tg_idx] = chunk.wrapping_sub(hdr);
                        first_tile += tg_size_in_tiles as usize;
                    }
                    let mut tile_dst_offsets = [0usize; 512];
                    self.with_pack_slices(num_tiles, |params, tiles, order| {
                        core::plan_pack_bs_tile_buffers(
                            params,
                            &tg_size_mi,
                            &tg_buf_size,
                            &tg_start_offsets,
                            &mut tile_dst_offsets,
                        );
                        let mut cur_tdc = dst_base;
                        for (idx, p) in params.iter_mut().enumerate() {
                            if p.new_tg != 0 {
                                cur_tdc = p.tile_data_curr;
                            } else {
                                assert!(
                                    tile_dst_offsets[idx] <= dst_cap,
                                    "PreparePackBsPlan tile dst offset OOB"
                                );
                                p.dst = dst_base.wrapping_add(tile_dst_offsets[idx]);
                                p.tile_data_curr = cur_tdc;
                            }
                        }
                        for (idx, (o, t)) in order.iter_mut().zip(tiles.iter()).enumerate() {
                            *o = PackBSTileOrder {
                                abs_sum_level: t.abs_sum_level,
                                tile_idx: idx as u16,
                            };
                        }
                        core::sort_pack_bs_tile_order(order);
                    });
                    self.with_cpi_mut(|cpi| {
                        cpi.mt_info.pack_bs_sync.next_job_idx = 0;
                        cpi.mt_info.pack_bs_sync.pack_bs_mt_exit = false;
                    });
                    assert!(num_workers >= 0, "PreparePackBsPlan negative num_workers");
                    for i in (0..num_workers).rev() {
                        self.ffi_main(MainFfi::BindWorker(
                            i,
                            i,
                            Some(pack_bs_worker_hook),
                            params_ptr.cast(),
                        ));
                        self.with_cpi_td_mut(i, |cpi, td_opt| {
                            if let Some(td) = td_opt {
                                td.mb = cpi.td.mb;
                            }
                        });
                        self.ffi_main(MainFfi::WorkerMbOp(13, i, 0));
                    }
                    self.pack_planned = Some((num_tiles, num_workers));
                    core::EthreadOut::Unit
                }
                core::EthreadOp::CompactAndAccumPackBs {
                    num_tiles,
                    num_workers,
                } => {
                    assert!(
                        self.pack_planned == Some((num_tiles, num_workers)) && num_workers >= 0,
                        "CompactAndAccumPackBs called before PreparePackBsPlan or dims mismatch"
                    );
                    self.pack_planned = None;
                    self.ffi_main(MainFfi::PackBsCompact(num_tiles));
                    for idx in (0..num_workers).rev() {
                        self.ffi_main(MainFfi::WorkerMbOp(14, idx, 0));
                    }
                    core::EthreadOut::Unit
                }
            }
        }
    }

    pub(super) struct WienerScratch {
        src_diff: Aligned32<[i16; 1024]>,
        coeff: Aligned32<[tran_low_t; 1024]>,
        qcoeff: Aligned32<[tran_low_t; 1024]>,
        dqcoeff: Aligned32<[tran_low_t; 1024]>,
        sum_rec_distortion: f64,
        sum_est_rate: f64,
    }

    impl WienerScratch {
        pub(super) fn zeroed() -> Self {
            Self {
                src_diff: Aligned32([0i16; 1024]),
                coeff: Aligned32([0 as tran_low_t; 1024]),
                qcoeff: Aligned32([0 as tran_low_t; 1024]),
                dqcoeff: Aligned32([0 as tran_low_t; 1024]),
                sum_rec_distortion: 0.0,
                sum_est_rate: 0.0,
            }
        }
    }

    /// Private worker-thread FFI host. Only constructed inside `unsafe extern "C-unwind"`
    /// worker hooks; uses strictly disjoint leaf-field raw projections across locks
    /// and concurrent calls so sibling threads never form overlapping references.
    pub(super) struct RawWorkerHost<'a> {
        thread_data: *mut EncWorkerData,
        arg2: *mut c_void,
        tf_input_buf: [*mut u8; 3],
        tf_input_mbmi: *mut *mut MB_MODE_INFO,
        tf_num_planes: i32,
        tf_saved: bool,
        wiener: *mut WienerScratch,
        _borrow: PhantomData<&'a ()>,
    }

    impl<'a> RawWorkerHost<'a> {
        // SAFETY: `arg1` must point to an initialized `EncWorkerData` exclusively
        // owned by this worker thread for `'a`; `arg2` and `wiener` must match the
        // hook's contract.
        pub(super) unsafe fn new(
            arg1: *mut c_void,
            arg2: *mut c_void,
            wiener: *mut WienerScratch,
        ) -> Self {
            Self {
                thread_data: arg1.cast(),
                arg2,
                tf_input_buf: [ptr::null_mut(); 3],
                tf_input_mbmi: ptr::null_mut(),
                tf_num_planes: 0,
                tf_saved: false,
                wiener,
                _borrow: PhantomData,
            }
        }

        fn with_td_mut<R>(&mut self, f: impl FnOnce(&mut ThreadData) -> R) -> R {
            assert!(
                !self.thread_data.is_null(),
                "RawWorkerHost null thread_data"
            );
            // SAFETY: `(*self.thread_data).td` is exclusively owned by this worker thread;
            // borrow drops before any C-ABI call that takes `td` as `*mut`.
            let td = unsafe {
                let p = (*self.thread_data).td;
                assert!(!p.is_null(), "RawWorkerHost null td");
                &mut *p
            };
            f(td)
        }

        fn worker_raw(&mut self, act: WorkerRaw) -> WorkerRawOut {
            assert!(
                !self.thread_data.is_null(),
                "RawWorkerHost null thread_data"
            );
            // SAFETY: worker-owned `self.thread_data`/`td`; shared `cpi`/`cm`/`tile_data`/`ppi`
            // accessed strictly via disjoint raw leaf reads/writes under owning mutexes
            // (zero `&*cpi`, `&*cm`, `&*tile_data`, or `&*ppi` references).
            unsafe {
                let th = self.thread_data;
                let (cpi, td) = ((*th).cpi, (*th).td);
                assert!(!cpi.is_null(), "RawWorkerHost null cpi");
                let cm = &raw mut (*cpi).common;
                let tile_at = |tid: i32| -> *mut TileDataEnc {
                    assert!(
                        !(*cpi).tile_data.is_null() && tid >= 0 && tid < (*cpi).allocated_tiles,
                        "ethread worker tile OOB"
                    );
                    (*cpi).tile_data.offset(tid as isize)
                };
                let lock_mtx = |m: *mut pthread_mutex_t| {
                    assert!(!m.is_null(), "RawWorkerHost null mutex");
                    sync_op(SyncOp::MutexLock(m));
                };
                let unlock_mtx = |m: *mut pthread_mutex_t| {
                    assert!(!m.is_null(), "RawWorkerHost null mutex");
                    sync_op(SyncOp::MutexUnlock(m));
                };
                let bcast_cond = |c: *mut pthread_cond_t| {
                    assert!(!c.is_null(), "RawWorkerHost null cond");
                    sync_op(SyncOp::CondBroadcast(c));
                };
                let wait_cond = |c: *mut pthread_cond_t, m: *mut pthread_mutex_t| {
                    assert!(
                        !c.is_null() && !m.is_null(),
                        "RawWorkerHost null cond/mutex"
                    );
                    sync_op(SyncOp::CondWait(c, m));
                };
                match act {
                    WorkerRaw::RowEncSnap(is_fp) => {
                        let tid = (*th).thread_id;
                        assert!(
                            (0..64).contains(&tid) && !(*cm).seq_params.is_null(),
                            "ethread worker thread_id OOB or null seq_params"
                        );
                        if !is_fp {
                            assert!(!td.is_null(), "RowEncSnap null td");
                            (*td).mb.e_mbd.tile_ctx = (*cm).fc;
                        }
                        WorkerRawOut::RowEnc(
                            (*cpi).mt_info.enc_row_mt.thread_id_to_tile_id[tid as usize],
                            (*(*cm).seq_params).mib_size,
                            (*(*cm).seq_params).mib_size_log2,
                            (*cpi).fp_block_size,
                            (*cpi).mt_info.pipeline_lpf_mt_with_enc,
                            [(*cm).lf.filter_level[0], (*cm).lf.filter_level[1]],
                        )
                    }
                    WorkerRaw::AllocFreePc(alloc) => {
                        assert!(!td.is_null(), "AllocFreePc null td");
                        if alloc {
                            if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0 {
                                assert!(!(*cm).seq_params.is_null(), "AllocFreePc null seq_params");
                                (*td).pc_root = av1_alloc_pc_tree_node((*(*cm).seq_params).sb_size);
                                if (*td).pc_root.is_null() {
                                    aom_internal_error(
                                        (*td).mb.e_mbd.error_info,
                                        AOM_CODEC_MEM_ERROR,
                                        c"Failed to allocate PC_TREE".as_ptr(),
                                    );
                                }
                            } else {
                                (*td).pc_root = ptr::null_mut();
                            }
                        } else {
                            av1_free_pc_tree_recursive(
                                (*td).pc_root,
                                av1_num_planes(cm),
                                0,
                                0,
                                (*cpi).sf.part_sf.partition_search_type,
                            );
                            (*td).pc_root = ptr::null_mut();
                        }
                        WorkerRawOut::Unit
                    }
                    WorkerRaw::RowLock(lock, is_fp) => {
                        let er = &raw mut (*cpi).mt_info.enc_row_mt;
                        if lock {
                            lock_mtx((*er).mutex_);
                            WorkerRawOut::Bool(if is_fp {
                                (*er).firstpass_mt_exit
                            } else {
                                (*er).row_mt_exit
                            })
                        } else {
                            unlock_mtx((*er).mutex_);
                            WorkerRawOut::Unit
                        }
                    }
                    WorkerRaw::TryClaimRow(tid, step) => {
                        let t = tile_at(tid);
                        let s = &raw mut (*t).row_mt_sync;
                        let (mut nmr, mut ntw) = ((*s).next_mi_row, (*s).num_threads_working);
                        let job =
                            core::next_row_job(&mut nmr, &mut ntw, (*t).tile_info.mi_row_end, step);
                        if job.is_some() {
                            (*s).next_mi_row = nmr;
                            (*s).num_threads_working = ntw;
                        }
                        WorkerRawOut::OptPair(job, (*t).tile_info.mi_row_end)
                    }
                    WorkerRaw::TileGrid => {
                        assert!(!(*cm).seq_params.is_null(), "TileGrid null seq_params");
                        WorkerRawOut::Tuple4(
                            (*cm).tiles.rows,
                            (*cm).tiles.cols,
                            (*(*cm).seq_params).mib_size_log2,
                            (*cm).mi_params.mi_rows,
                        )
                    }
                    WorkerRaw::ReadTileState(idx) => {
                        let t = tile_at(idx);
                        let s = &raw const (*t).row_mt_sync;
                        WorkerRawOut::TileState(
                            (*t).tile_info,
                            (*s).num_threads_working,
                            (*s).next_mi_row,
                        )
                    }
                    WorkerRaw::RunFpRow(tid, mi_row, uh_log2, fp_bs) => {
                        assert!(!td.is_null(), "RunFpRow null td");
                        let t = tile_at(tid);
                        av1_first_pass_row(cpi, td, t, mi_row >> uh_log2, fp_bs);
                        let mtx = (*cpi).mt_info.enc_row_mt.mutex_;
                        lock_mtx(mtx);
                        (*t).row_mt_sync.num_threads_working -= 1;
                        unlock_mtx(mtx);
                        WorkerRawOut::Unit
                    }
                    WorkerRaw::RunEncSbRow(tid, mi_row, mib_log2) => {
                        assert!(
                            !td.is_null() && !(*cm).seq_params.is_null(),
                            "RunEncSbRow null td or seq_params"
                        );
                        let t = tile_at(tid);
                        let er = &raw mut (*cpi).mt_info.enc_row_mt;
                        let sb_row = mi_row >> mib_log2;
                        assert!(
                            sb_row >= 0
                                && sb_row < (*er).allocated_sb_rows
                                && !(*er).num_tile_cols_done.is_null(),
                            "RunEncSbRow num_tile_cols_done OOB"
                        );
                        let ti = (*t).tile_info;
                        (*td).mb.e_mbd.tile_ctx = (*td).tctx;
                        (*td).mb.tile_pb_ctx = &raw mut (*t).tctx;
                        (*td).abs_sum_level = 0;
                        if (*t).allow_update_cdf != 0 {
                            (*td).mb.row_ctx = (*t).row_ctx;
                            if mi_row == ti.mi_row_start {
                                *(*td).mb.e_mbd.tile_ctx = (*t).tctx;
                            }
                        } else {
                            *(*td).mb.e_mbd.tile_ctx = (*t).tctx;
                        }
                        av1_init_above_context(
                            &raw mut (*cm).above_contexts,
                            av1_num_planes(cm),
                            ti.tile_row,
                            &raw mut (*td).mb.e_mbd,
                        );
                        cfl_init(&raw mut (*td).mb.e_mbd.cfl, (*cm).seq_params);
                        if !(*td).mb.txfm_search_info.mb_rd_record.is_null() {
                            av1_crc32c_calculator_init(
                                &raw mut (*(*td).mb.txfm_search_info.mb_rd_record).crc_calculator,
                            );
                        }
                        av1_encode_sb_row(cpi, td, ti.tile_row, ti.tile_col, mi_row);
                        lock_mtx((*er).mutex_);
                        (*t).abs_sum_level = (*t).abs_sum_level.wrapping_add((*td).abs_sum_level);
                        (*t).row_mt_sync.num_threads_working -= 1;
                        *(*er).num_tile_cols_done.offset(sb_row as isize) += 1;
                        bcast_cond((*er).cond_);
                        unlock_mtx((*er).mutex_);
                        WorkerRawOut::Unit
                    }
                    WorkerRaw::NextLfJob => {
                        assert!(!(*th).lf_sync.is_null(), "NextLfJob null lf_sync");
                        let ji = get_lf_job_info((*th).lf_sync);
                        if ji.is_null() {
                            WorkerRawOut::LfJob(None)
                        } else {
                            WorkerRawOut::LfJob(Some((
                                (*ji).mi_row,
                                (*ji).plane,
                                (*ji).dir,
                                (*ji).lpf_opt_level,
                            )))
                        }
                    }
                    WorkerRaw::WaitAndRunLf(
                        mi_row,
                        cur_sb,
                        next_sb,
                        tc,
                        plane,
                        dir,
                        opt,
                        mib_log2,
                    ) => {
                        let er = &raw mut (*cpi).mt_info.enc_row_mt;
                        let done = (*er).num_tile_cols_done;
                        assert!(
                            !done.is_null()
                                && cur_sb >= 0
                                && cur_sb < (*er).allocated_sb_rows
                                && next_sb >= 0
                                && next_sb < (*er).allocated_sb_rows,
                            "WaitAndRunLf num_tile_cols_done OOB"
                        );
                        lock_mtx((*er).mutex_);
                        while core::lpf_should_wait(
                            (*er).row_mt_exit,
                            *done.offset(cur_sb as isize),
                            *done.offset(next_sb as isize),
                            tc,
                        ) {
                            wait_cond((*er).cond_, (*er).mutex_);
                        }
                        let exit = (*er).row_mt_exit;
                        unlock_mtx((*er).mutex_);
                        if !exit {
                            let lfd = (*th).lf_data;
                            assert!(
                                !lfd.is_null() && !(*th).lf_sync.is_null(),
                                "WaitAndRunLf null lf_data/lf_sync"
                            );
                            av1_thread_loop_filter_rows(
                                (*lfd).frame_buffer,
                                (*lfd).cm,
                                (&raw mut (*lfd).planes).cast(),
                                (*lfd).xd,
                                mi_row,
                                plane,
                                dir,
                                opt,
                                (*th).lf_sync,
                                &raw mut (*th).error_info,
                                (&raw mut (*lfd).params_buf).cast(),
                                (&raw mut (*lfd).tx_buf).cast(),
                                mib_log2,
                            );
                        }
                        WorkerRawOut::Bool(exit)
                    }
                    WorkerRaw::AbortRowExit(is_fp, do_lpf) => {
                        assert!(!(*cm).seq_params.is_null(), "AbortRowExit null seq_params");
                        let er = &raw mut (*cpi).mt_info.enc_row_mt;
                        lock_mtx((*er).mutex_);
                        if is_fp {
                            (*er).firstpass_mt_exit = true;
                        } else {
                            (*er).row_mt_exit = true;
                            bcast_cond((*er).cond_);
                        }
                        unlock_mtx((*er).mutex_);
                        if do_lpf {
                            let lf = (*th).lf_sync;
                            assert!(!lf.is_null(), "AbortRowExit null lf_sync");
                            lock_mtx((*lf).job_mutex);
                            (*lf).lf_mt_exit = true;
                            unlock_mtx((*lf).job_mutex);
                            av1_set_vert_loop_filter_done(
                                cm,
                                lf,
                                (*(*cm).seq_params).mib_size_log2,
                            );
                        }
                        WorkerRawOut::Tuple4(
                            (*cm).tiles.rows,
                            (*cm).tiles.cols,
                            if is_fp {
                                i32::from((*cpi).fp_block_size)
                            } else {
                                (*(*cm).seq_params).mib_size
                            },
                            (*(*cm).seq_params).mib_size_log2,
                        )
                    }
                    WorkerRaw::SignalTileSync(tid, r, cols) => {
                        let sw = (*cpi).mt_info.enc_row_mt.sync_write_ptr.expect("non-null");
                        sw(&raw mut (*tile_at(tid)).row_mt_sync, r, cols - 1, cols);
                        WorkerRawOut::Unit
                    }
                    WorkerRaw::TileEncInit => WorkerRawOut::Tuple4(
                        (*th).start,
                        (*cm).tiles.rows * (*cm).tiles.cols,
                        (*cm).tiles.cols,
                        (*cpi).mt_info.num_workers,
                    ),
                    WorkerRaw::RunTileEnc(t, tr, tc) => {
                        assert!(!td.is_null(), "RunTileEnc null td");
                        let tile = tile_at(t);
                        (*td).mb.e_mbd.tile_ctx = &raw mut (*tile).tctx;
                        (*td).mb.tile_pb_ctx = &raw mut (*tile).tctx;
                        av1_encode_tile(cpi, td, tr, tc);
                        WorkerRawOut::Unit
                    }
                    WorkerRaw::TplInit => {
                        assert!(
                            !td.is_null() && !(*cpi).ppi.is_null(),
                            "TplInit null td or ppi"
                        );
                        av1_init_tpl_txfm_stats(&raw mut (*td).tpl_txfm_stats);
                        WorkerRawOut::Tuple4(
                            (*th).start,
                            (*cm).mi_params.mi_rows,
                            (*(*cpi).ppi).tpl_data.tpl_mt_sync.num_threads_working,
                            i32::from((*(*cpi).ppi).tpl_data.tpl_bsize_1d),
                        )
                    }
                    WorkerRaw::RunTplRow(mi_row, mi_h, bsize, tx_size) => {
                        assert!(!td.is_null(), "RunTplRow null td");
                        let x = &raw mut (*td).mb;
                        av1_set_mv_row_limits(
                            &raw mut (*cm).mi_params,
                            &raw mut (*x).mv_limits,
                            mi_row,
                            mi_h,
                            (*cpi).oxcf.border_in_pixels,
                        );
                        av1_mc_flow_dispenser_row(
                            cpi,
                            &raw mut (*td).tpl_txfm_stats,
                            &raw mut (*td).tpl_tmp_buffers,
                            x,
                            mi_row,
                            bsize,
                            tx_size,
                        );
                        WorkerRawOut::Unit
                    }
                    WorkerRaw::AbortTpl => {
                        assert!(!(*cpi).ppi.is_null(), "AbortTpl null ppi");
                        let tm = &raw mut (*cpi).mt_info.tpl_row_mt;
                        lock_mtx((*tm).mutex_);
                        (*tm).tpl_mt_exit = true;
                        unlock_mtx((*tm).mutex_);
                        WorkerRawOut::Tuple4(
                            (*cm).mi_params.mi_rows,
                            (*cm).mi_params.mi_cols,
                            i32::from((*(*cpi).ppi).tpl_data.tpl_bsize_1d),
                            0,
                        )
                    }
                    WorkerRaw::SignalTplSync(r, cols) => {
                        assert!(!(*cpi).ppi.is_null(), "SignalTplSync null ppi");
                        let sw = (*cpi).mt_info.tpl_row_mt.sync_write_ptr.expect("non-null");
                        sw(
                            &raw mut (*(*cpi).ppi).tpl_data.tpl_mt_sync,
                            r,
                            cols - 1,
                            cols,
                        );
                        WorkerRawOut::Unit
                    }
                    WorkerRaw::TfOp(k, r) => match k {
                        0 => {
                            assert!(!td.is_null(), "TfSave null td");
                            let np = av1_num_planes(cm);
                            self.tf_num_planes = np;
                            self.tf_saved = false;
                            if (1..=3).contains(&np) {
                                tf_save_state(
                                    &raw mut (*td).mb.e_mbd,
                                    &raw mut self.tf_input_mbmi,
                                    self.tf_input_buf.as_mut_ptr(),
                                    np,
                                );
                                tf_setup_macroblockd(
                                    &raw mut (*td).mb.e_mbd,
                                    &raw mut (*td).tf_data,
                                    &raw const (*cpi).tf_ctx.sf,
                                );
                                self.tf_saved = true;
                            }
                            WorkerRawOut::Tuple4(np, 0, 0, 0)
                        }
                        1 => {
                            let ts = &raw mut (*cpi).mt_info.tf_sync;
                            lock_mtx((*ts).mutex_);
                            let mut nr = (*ts).next_tf_row;
                            let job = core::tf_next_row_job(
                                (*ts).tf_mt_exit,
                                &mut nr,
                                (*cpi).tf_ctx.mb_rows,
                            );
                            if job.is_some() {
                                (*ts).next_tf_row = nr;
                            }
                            unlock_mtx((*ts).mutex_);
                            WorkerRawOut::OptPair(job, 0)
                        }
                        2 => {
                            assert!(
                                !td.is_null() && self.tf_saved,
                                "TfRunRow requires active TfSave state"
                            );
                            av1_tf_do_filtering_row(cpi, td, r);
                            WorkerRawOut::Unit
                        }
                        3 => {
                            assert!(
                                !td.is_null()
                                    && self.tf_saved
                                    && (1..=3).contains(&self.tf_num_planes),
                                "TfRestore called without prior TfSave"
                            );
                            self.tf_saved = false;
                            tf_restore_state(
                                &raw mut (*td).mb.e_mbd,
                                self.tf_input_mbmi,
                                self.tf_input_buf.as_mut_ptr(),
                                self.tf_num_planes,
                            );
                            WorkerRawOut::Unit
                        }
                        4 => {
                            let ts = &raw mut (*cpi).mt_info.tf_sync;
                            lock_mtx((*ts).mutex_);
                            (*ts).tf_mt_exit = true;
                            unlock_mtx((*ts).mutex_);
                            WorkerRawOut::Unit
                        }
                        _ => unreachable!(),
                    },
                    WorkerRaw::GmOp(k, a, b, prune) => match k {
                        0 => {
                            let tid = (*th).thread_id;
                            assert!((0..64).contains(&tid), "ethread worker thread_id OOB");
                            WorkerRawOut::Tuple4(
                                i32::from(
                                    (*cpi).mt_info.gm_sync.job_info.thread_id_to_dir[tid as usize],
                                ),
                                i32::from((*cpi).sf.gm_sf.prune_ref_frame_for_gm_search != 0),
                                0,
                                0,
                            )
                        }
                        1 => {
                            let (gs, gi) =
                                (&raw mut (*cpi).mt_info.gm_sync, &raw const (*cpi).gm_info);
                            let (num_refs, ref_frames) = (
                                ptr::read(&raw const (*gi).num_ref_frames),
                                ptr::read(&raw const (*gi).reference_frames),
                            );
                            let mut dir = a;
                            lock_mtx((*gs).mutex_);
                            let (mut nf, ee) = (
                                ptr::read(&raw const (*gs).job_info.next_frame_to_process),
                                ptr::read(&raw const (*gs).job_info.early_exit),
                            );
                            let job = core::gm_select_next_job(
                                (*gs).gm_mt_exit,
                                &num_refs,
                                &ref_frames,
                                &mut nf,
                                &ee,
                                prune,
                                &mut dir,
                            );
                            ptr::write(&raw mut (*gs).job_info.next_frame_to_process, nf);
                            unlock_mtx((*gs).mutex_);
                            WorkerRawOut::OptPair(job, dir)
                        }
                        2 => {
                            assert!(!td.is_null(), "GmRunJob null td");
                            let (gi, gd) = (&raw mut (*cpi).gm_info, &raw mut (*td).gm_data);
                            av1_compute_gm_for_valid_ref_frames(
                                cpi,
                                &raw mut (*th).error_info,
                                (&raw mut (*gi).ref_buf).cast::<*mut YV12_BUFFER_CONFIG>(),
                                a,
                                (&raw mut (*gd).motion_models).cast(),
                                (*gd).segment_map,
                                (*gi).segment_map_w,
                                (*gi).segment_map_h,
                            );
                            let gs = &raw mut (*cpi).mt_info.gm_sync;
                            lock_mtx((*gs).mutex_);
                            if core::gm_should_early_exit(
                                prune,
                                (*cm).global_motion[a as usize].wmtype,
                            ) {
                                (*gs).job_info.early_exit[b as usize] = 1;
                            }
                            unlock_mtx((*gs).mutex_);
                            WorkerRawOut::Unit
                        }
                        3 => {
                            let gs = &raw mut (*cpi).mt_info.gm_sync;
                            lock_mtx((*gs).mutex_);
                            (*gs).gm_mt_exit = true;
                            unlock_mtx((*gs).mutex_);
                            WorkerRawOut::Unit
                        }
                        _ => unreachable!(),
                    },
                    WorkerRaw::WienerOp(k, a, b) => match k {
                        0 => WorkerRawOut::Tuple4(
                            (*cm).mi_params.mi_rows,
                            i32::from((*cpi).weber_bsize),
                            (*cm).mi_params.mi_cols,
                            0,
                        ),
                        1 => {
                            assert!(!(*cpi).ppi.is_null(), "WienerNextJob null ppi");
                            let (er, ir) = (
                                &raw mut (*cpi).mt_info.enc_row_mt,
                                &raw mut (*(*cpi).ppi).intra_row_mt_sync,
                            );
                            lock_mtx((*er).mutex_);
                            let job = if (*er).mb_wiener_mt_exit {
                                None
                            } else {
                                let (mut nmr, mut w) =
                                    ((*ir).next_mi_row, (*ir).num_threads_working);
                                let res = core::next_row_job(&mut nmr, &mut w, a, b);
                                if res.is_some() {
                                    (*ir).next_mi_row = nmr;
                                    (*ir).num_threads_working = w;
                                }
                                res
                            };
                            unlock_mtx((*er).mutex_);
                            WorkerRawOut::OptPair(job, 0)
                        }
                        2 => {
                            assert!(
                                !self.wiener.is_null() && !td.is_null() && !(*cpi).ppi.is_null(),
                                "WienerRunRow null scratch, td, or ppi"
                            );
                            let sc = self.wiener;
                            av1_calc_mb_wiener_var_row(
                                cpi,
                                &raw mut (*td).mb,
                                &raw mut (*td).mb.e_mbd,
                                a,
                                (*sc).src_diff.0.as_mut_ptr(),
                                (*sc).coeff.0.as_mut_ptr(),
                                (*sc).qcoeff.0.as_mut_ptr(),
                                (*sc).dqcoeff.0.as_mut_ptr(),
                                &raw mut (*sc).sum_rec_distortion,
                                &raw mut (*sc).sum_est_rate,
                                (*td).wiener_tmp_pred_buf,
                            );
                            let mtx = (*cpi).mt_info.enc_row_mt.mutex_;
                            lock_mtx(mtx);
                            (*(*cpi).ppi).intra_row_mt_sync.num_threads_working -= 1;
                            unlock_mtx(mtx);
                            WorkerRawOut::Unit
                        }
                        3 => {
                            let er = &raw mut (*cpi).mt_info.enc_row_mt;
                            lock_mtx((*er).mutex_);
                            (*er).mb_wiener_mt_exit = true;
                            unlock_mtx((*er).mutex_);
                            WorkerRawOut::Tuple4(
                                (*cm).mi_params.mi_rows,
                                (*cm).mi_params.mi_cols,
                                0,
                                0,
                            )
                        }
                        4 => {
                            assert!(!(*cpi).ppi.is_null(), "WienerSignalSync null ppi");
                            let sw = (*cpi)
                                .mt_info
                                .intra_mt
                                .intra_sync_write_ptr
                                .expect("non-null");
                            sw(&raw mut (*(*cpi).ppi).intra_row_mt_sync, a, b - 1, b);
                            WorkerRawOut::Unit
                        }
                        _ => unreachable!(),
                    },
                    WorkerRaw::PackCdefOp(k, a, b, c) => match k {
                        0 => {
                            let (ps, nt) = (
                                &raw mut (*cpi).mt_info.pack_bs_sync,
                                (*cm).tiles.cols * (*cm).tiles.rows,
                            );
                            lock_mtx((*ps).mutex_);
                            let mut nj = (*ps).next_job_idx;
                            let job =
                                core::next_pack_bs_job_index((*ps).pack_bs_mt_exit, &mut nj, nt)
                                    .map(|idx| {
                                        assert!(
                                            idx < MAX_TILES as usize,
                                            "ethread pack_bs order OOB"
                                        );
                                        i32::from(
                                            (*(&raw const (*ps).pack_bs_tile_order)
                                                .cast::<PackBSTileOrder>()
                                                .add(idx))
                                            .tile_idx,
                                        )
                                    });
                            (*ps).next_job_idx = nj;
                            unlock_mtx((*ps).mutex_);
                            WorkerRawOut::OptPair(job, 0)
                        }
                        1 => {
                            assert!(
                                !self.arg2.is_null()
                                    && !td.is_null()
                                    && a >= 0
                                    && a < (*cpi).allocated_tiles
                                    && (a as usize) < MAX_TILES as usize,
                                "ethread pack_bs tile OOB or null arg2"
                            );
                            (*td).mb.e_mbd.tile_ctx = &raw mut (*tile_at(a)).tctx;
                            av1_pack_tile_info(
                                cpi,
                                td,
                                self.arg2.cast::<PackBSParams>().offset(a as isize),
                            );
                            WorkerRawOut::Unit
                        }
                        2 => {
                            let ps = &raw mut (*cpi).mt_info.pack_bs_sync;
                            lock_mtx((*ps).mutex_);
                            (*ps).pack_bs_mt_exit = true;
                            unlock_mtx((*ps).mutex_);
                            WorkerRawOut::Unit
                        }
                        3 => {
                            assert!(
                                !self.arg2.is_null() && !(*cpi).cdef_search_ctx.is_null(),
                                "CdefNextJob null arg2 or cdef_search_ctx"
                            );
                            let (cs, ctx) =
                                (self.arg2.cast::<AV1CdefSync>(), (*cpi).cdef_search_ctx);
                            assert!(!(*ctx).mi_params.is_null(), "CdefNextJob null mi_params");
                            lock_mtx((*cs).mutex_);
                            let (mut fbr, mut fbc, mut eof, mut sbc) =
                                ((*cs).fbr, (*cs).fbc, (*cs).end_of_frame, (*ctx).sb_count);
                            let mp = (*ctx).mi_params;
                            let job = core::cdef_select_next_block(
                                (*cs).cdef_mt_exit,
                                &mut fbr,
                                &mut fbc,
                                &mut eof,
                                &mut sbc,
                                (*ctx).nvfb,
                                (*ctx).nhfb,
                                |r, col| cdef_sb_skip(mp, r, col) != 0,
                            );
                            (*cs).fbr = fbr;
                            (*cs).fbc = fbc;
                            (*cs).end_of_frame = eof;
                            (*ctx).sb_count = sbc;
                            unlock_mtx((*cs).mutex_);
                            WorkerRawOut::Cdef(job)
                        }
                        4 => {
                            assert!(
                                !(*cpi).cdef_search_ctx.is_null(),
                                "CdefRunBlock null cdef_search_ctx"
                            );
                            av1_cdef_mse_calc_block(
                                (*cpi).cdef_search_ctx,
                                &raw mut (*th).error_info,
                                a,
                                b,
                                c,
                                (*cpi).sf.lpf_sf.adaptive_cdef_mode,
                            );
                            WorkerRawOut::Unit
                        }
                        5 => {
                            assert!(!self.arg2.is_null(), "CdefAbort null arg2");
                            let cs = self.arg2.cast::<AV1CdefSync>();
                            lock_mtx((*cs).mutex_);
                            (*cs).cdef_mt_exit = true;
                            unlock_mtx((*cs).mutex_);
                            WorkerRawOut::Unit
                        }
                        _ => unreachable!(),
                    },
                }
            }
        }
    }

    enum WorkerRaw {
        RowEncSnap(bool),
        AllocFreePc(bool),
        RowLock(bool, bool),
        TryClaimRow(i32, i32),
        TileGrid,
        ReadTileState(i32),
        RunFpRow(i32, i32, i32, BLOCK_SIZE),
        RunEncSbRow(i32, i32, i32),
        NextLfJob,
        WaitAndRunLf(i32, i32, i32, i32, i32, i32, i32, i32),
        AbortRowExit(bool, bool),
        SignalTileSync(i32, i32, i32),
        TileEncInit,
        RunTileEnc(i32, i32, i32),
        TplInit,
        RunTplRow(i32, i32, BLOCK_SIZE, TX_SIZE),
        AbortTpl,
        SignalTplSync(i32, i32),
        TfOp(u8, i32),
        GmOp(u8, i32, i32, bool),
        WienerOp(u8, i32, i32),
        PackCdefOp(u8, i32, i32, i32),
    }

    enum WorkerRawOut {
        Unit,
        Bool(bool),
        OptPair(Option<i32>, i32),
        Tuple4(i32, i32, i32, i32),
        RowEnc(i32, i32, i32, BLOCK_SIZE, i32, [i32; 2]),
        TileState(TileInfo, i32, i32),
        LfJob(Option<(i32, i32, i32, i32)>),
        Cdef(Option<(i32, i32, i32)>),
    }

    impl core::WorkerHost for RawWorkerHost<'_> {
        fn with_worker_scope(
            &mut self,
            body: &mut dyn FnMut(&mut Self) -> i32,
            on_err: &mut dyn FnMut(&mut Self) -> i32,
        ) -> i32 {
            assert!(
                !self.thread_data.is_null(),
                "RawWorkerHost::with_worker_scope null thread_data"
            );
            // SAFETY: `self.thread_data` is exclusively owned by this worker thread for the hook call.
            unsafe {
                let err = &raw mut (*self.thread_data).error_info;
                let td = (*self.thread_data).td;
                if !td.is_null() {
                    (*td).mb.e_mbd.error_info = err;
                }
                match crate::jump::scope((&raw mut (*err).jmp).cast(), || {
                    (*err).setjmp = 1;
                    let v = body(self);
                    (*err).setjmp = 0;
                    v
                }) {
                    Some(v) => v,
                    None => {
                        (*err).setjmp = 0;
                        on_err(self)
                    }
                }
            }
        }

        fn wop(&mut self, op: core::WorkerOp) -> core::WorkerOut {
            match op {
                core::WorkerOp::QueryRowEncInit(is_fp) => {
                    let WorkerRawOut::RowEnc(
                        cur_tile_id,
                        mib_size,
                        mib_size_log2,
                        fp_block_size,
                        pipe,
                        fl,
                    ) = self.worker_raw(WorkerRaw::RowEncSnap(is_fp))
                    else {
                        unreachable!()
                    };
                    core::WorkerOut::RowEncInit {
                        cur_tile_id,
                        mib_size,
                        mib_size_log2,
                        fp_block_size,
                        do_lpf: !is_fp && core::lpf_mt_with_enc_enabled(pipe, fl),
                    }
                }
                core::WorkerOp::AllocPcRoot => {
                    self.worker_raw(WorkerRaw::AllocFreePc(true));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::FreePcRoot => {
                    self.worker_raw(WorkerRaw::AllocFreePc(false));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::AcquireRowJob {
                    mut cur_tile_id,
                    step,
                    is_firstpass,
                    fp_block_size,
                } => {
                    let WorkerRawOut::Bool(exit) =
                        self.worker_raw(WorkerRaw::RowLock(true, is_firstpass))
                    else {
                        unreachable!()
                    };
                    let (mut mi_row, mut tile_mi_row_end) = (None, 0);
                    if !exit {
                        let WorkerRawOut::OptPair(job, end) =
                            self.worker_raw(WorkerRaw::TryClaimRow(cur_tile_id, step))
                        else {
                            unreachable!()
                        };
                        if job.is_some() {
                            mi_row = job;
                            tile_mi_row_end = end;
                        } else {
                            let WorkerRawOut::Tuple4(tr, tc, mib_log2, _) =
                                self.worker_raw(WorkerRaw::TileGrid)
                            else {
                                unreachable!()
                            };
                            let (uh, uw) = if is_firstpass {
                                (
                                    i32::from(mi_size_high_log2[fp_block_size as usize]),
                                    i32::from(mi_size_wide_log2[fp_block_size as usize]),
                                )
                            } else {
                                (mib_log2, mib_log2)
                            };
                            let mut sel = core::TileSelector::new();
                            for r in 0..tr {
                                for c in 0..tc {
                                    let idx = r * tc + c;
                                    let WorkerRawOut::TileState(ti, ntw, nmr) =
                                        self.worker_raw(WorkerRaw::ReadTileState(idx))
                                    else {
                                        unreachable!()
                                    };
                                    sel.consider(core::TileCandidate {
                                        tile_index: idx,
                                        num_b_rows: core::units_in_span(
                                            ti.mi_row_start,
                                            ti.mi_row_end,
                                            uh,
                                        ),
                                        num_b_cols: core::units_in_span(
                                            ti.mi_col_start,
                                            ti.mi_col_end,
                                            uw,
                                        ),
                                        num_threads_working: ntw,
                                        num_mis_to_encode: ti.mi_row_end - nmr,
                                    });
                                }
                            }
                            if let Some(tid) = sel.finish() {
                                cur_tile_id = tid;
                                let WorkerRawOut::OptPair(j2, e2) =
                                    self.worker_raw(WorkerRaw::TryClaimRow(tid, step))
                                else {
                                    unreachable!()
                                };
                                mi_row = j2;
                                tile_mi_row_end = e2;
                            }
                        }
                    }
                    self.worker_raw(WorkerRaw::RowLock(false, is_firstpass));
                    core::WorkerOut::RowJob {
                        exit,
                        tile_id: cur_tile_id,
                        mi_row,
                        tile_mi_row_end,
                    }
                }
                core::WorkerOp::RunFpRow {
                    tile_id,
                    mi_row,
                    unit_h_log2,
                    fp_block_size,
                } => {
                    self.worker_raw(WorkerRaw::RunFpRow(
                        tile_id,
                        mi_row,
                        unit_h_log2,
                        fp_block_size,
                    ));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::RunEncSbRow {
                    tile_id,
                    mi_row,
                    mib_size_log2,
                } => {
                    self.worker_raw(WorkerRaw::RunEncSbRow(tile_id, mi_row, mib_size_log2));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::RunPipelinedLpf(mib_log2) => {
                    let WorkerRawOut::Tuple4(_, tc, _, mi_rows) =
                        self.worker_raw(WorkerRaw::TileGrid)
                    else {
                        unreachable!()
                    };
                    let sb_rows = core::sb_rows_in_frame(mi_rows, mib_log2);
                    while let WorkerRawOut::LfJob(Some((mi_row, plane, dir, opt))) =
                        self.worker_raw(WorkerRaw::NextLfJob)
                    {
                        let cur_sb = mi_row >> mib_log2;
                        let next_sb = core::lpf_next_sb_row(cur_sb, sb_rows);
                        if matches!(
                            self.worker_raw(WorkerRaw::WaitAndRunLf(
                                mi_row, cur_sb, next_sb, tc, plane, dir, opt, mib_log2
                            )),
                            WorkerRawOut::Bool(true)
                        ) {
                            break;
                        }
                    }
                    core::WorkerOut::Unit
                }
                core::WorkerOp::AbortRowMt {
                    is_firstpass,
                    do_lpf,
                } => {
                    let WorkerRawOut::Tuple4(tr, tc, step_or_bs, mib_log2) =
                        self.worker_raw(WorkerRaw::AbortRowExit(is_firstpass, do_lpf))
                    else {
                        unreachable!()
                    };
                    let (step, uw) = if is_firstpass {
                        (
                            i32::from(mi_size_high[step_or_bs as usize]),
                            i32::from(mi_size_wide_log2[step_or_bs as usize]),
                        )
                    } else {
                        (step_or_bs, mib_log2)
                    };
                    for r in 0..tr {
                        for c in 0..tc {
                            let tid = r * tc + c;
                            let WorkerRawOut::TileState(ti, _, _) =
                                self.worker_raw(WorkerRaw::ReadTileState(tid))
                            else {
                                unreachable!()
                            };
                            let cols = core::units_in_span(ti.mi_col_start, ti.mi_col_end, uw);
                            let (mut mr, mut row) = (ti.mi_row_start, 0);
                            while mr < ti.mi_row_end {
                                self.worker_raw(WorkerRaw::SignalTileSync(tid, row, cols));
                                mr += step;
                                row += 1;
                            }
                        }
                    }
                    core::WorkerOut::Unit
                }
                core::WorkerOp::QueryTileEncInit => {
                    let WorkerRawOut::Tuple4(start, num_tiles, tile_cols, num_workers) =
                        self.worker_raw(WorkerRaw::TileEncInit)
                    else {
                        unreachable!()
                    };
                    core::WorkerOut::TileEncInit {
                        start,
                        num_tiles,
                        tile_cols,
                        num_workers,
                    }
                }
                core::WorkerOp::RunTileEnc(t, tr, tc) => {
                    self.worker_raw(WorkerRaw::RunTileEnc(t, tr, tc));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::QueryTplInit => {
                    let WorkerRawOut::Tuple4(start, mi_rows, num_active_workers, b1d) =
                        self.worker_raw(WorkerRaw::TplInit)
                    else {
                        unreachable!()
                    };
                    core::WorkerOut::TplInit {
                        start,
                        mi_rows,
                        num_active_workers,
                        tpl_bsize_1d: b1d as u8,
                    }
                }
                core::WorkerOp::RunTplRow {
                    mi_row,
                    mi_rows,
                    mi_height,
                    bsize,
                    tx_size,
                } => {
                    let (top, bot) = core::tpl_edge_distances(mi_row, mi_rows, mi_height);
                    self.with_td_mut(|td| {
                        td.mb.e_mbd.mb_to_top_edge = top;
                        td.mb.e_mbd.mb_to_bottom_edge = bot;
                    });
                    self.worker_raw(WorkerRaw::RunTplRow(mi_row, mi_height, bsize, tx_size));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::AbortTpl => {
                    let WorkerRawOut::Tuple4(mi_rows, mi_cols, b1d, _) =
                        self.worker_raw(WorkerRaw::AbortTpl)
                    else {
                        unreachable!()
                    };
                    let bsize = convert_length_to_bsize(b1d);
                    let (mh, cols) = (
                        i32::from(mi_size_high[bsize as usize]),
                        core::tpl_cols_in_tile(mi_cols, bsize),
                    );
                    let (mut mr, mut r) = (0, 0);
                    while mr < mi_rows {
                        self.worker_raw(WorkerRaw::SignalTplSync(r, cols));
                        mr += mh;
                        r += 1;
                    }
                    core::WorkerOut::Unit
                }
                core::WorkerOp::TfSaveAndSetup => {
                    let WorkerRawOut::Tuple4(np, ..) = self.worker_raw(WorkerRaw::TfOp(0, 0))
                    else {
                        unreachable!()
                    };
                    core::WorkerOut::I32(np)
                }
                core::WorkerOp::TfNextJob => {
                    let WorkerRawOut::OptPair(j, _) = self.worker_raw(WorkerRaw::TfOp(1, 0)) else {
                        unreachable!()
                    };
                    core::WorkerOut::OptI32(j)
                }
                core::WorkerOp::TfRunRow(r) => {
                    self.worker_raw(WorkerRaw::TfOp(2, r));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::TfRestore => {
                    self.worker_raw(WorkerRaw::TfOp(3, 0));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::AbortTf => {
                    self.worker_raw(WorkerRaw::TfOp(4, 0));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::QueryGmInit => {
                    let WorkerRawOut::Tuple4(cur_dir, prune, ..) =
                        self.worker_raw(WorkerRaw::GmOp(0, 0, 0, false))
                    else {
                        unreachable!()
                    };
                    core::WorkerOut::GmInit {
                        cur_dir,
                        prune: prune != 0,
                    }
                }
                core::WorkerOp::GmNextJob { cur_dir, prune } => {
                    let WorkerRawOut::OptPair(j, nd) =
                        self.worker_raw(WorkerRaw::GmOp(1, cur_dir, 0, prune))
                    else {
                        unreachable!()
                    };
                    core::WorkerOut::GmJob(j, nd)
                }
                core::WorkerOp::GmRunRef {
                    ref_buf_idx,
                    cur_dir,
                    prune,
                } => {
                    self.worker_raw(WorkerRaw::GmOp(2, ref_buf_idx, cur_dir, prune));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::AbortGm => {
                    self.worker_raw(WorkerRaw::GmOp(3, 0, 0, false));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::QueryWienerInit => {
                    let WorkerRawOut::Tuple4(mi_rows, wbs, ..) =
                        self.worker_raw(WorkerRaw::WienerOp(0, 0, 0))
                    else {
                        unreachable!()
                    };
                    core::WorkerOut::WienerInit {
                        mi_rows,
                        mb_step: i32::from(mi_size_wide[wbs as usize]),
                    }
                }
                core::WorkerOp::WienerNextJob(mr, step) => {
                    let WorkerRawOut::OptPair(j, _) =
                        self.worker_raw(WorkerRaw::WienerOp(1, mr, step))
                    else {
                        unreachable!()
                    };
                    core::WorkerOut::OptI32(j)
                }
                core::WorkerOp::WienerRunRow(r) => {
                    self.worker_raw(WorkerRaw::WienerOp(2, r, 0));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::AbortWiener(step) => {
                    let WorkerRawOut::Tuple4(mi_rows, mi_cols, ..) =
                        self.worker_raw(WorkerRaw::WienerOp(3, 0, 0))
                    else {
                        unreachable!()
                    };
                    let cols = core::wiener_mt_unit_cols(mi_cols);
                    let (mut mr, mut tid) = (0, 0);
                    while mr < mi_rows {
                        self.worker_raw(WorkerRaw::WienerOp(4, tid, cols));
                        mr += step;
                        tid += 1;
                    }
                    core::WorkerOut::Unit
                }
                core::WorkerOp::PackBsNextJob => {
                    let WorkerRawOut::OptPair(j, _) =
                        self.worker_raw(WorkerRaw::PackCdefOp(0, 0, 0, 0))
                    else {
                        unreachable!()
                    };
                    core::WorkerOut::OptI32(j)
                }
                core::WorkerOp::PackBsRunTile(idx) => {
                    self.worker_raw(WorkerRaw::PackCdefOp(1, idx, 0, 0));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::AbortPackBs => {
                    self.worker_raw(WorkerRaw::PackCdefOp(2, 0, 0, 0));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::CdefNextJob => {
                    let WorkerRawOut::Cdef(j) = self.worker_raw(WorkerRaw::PackCdefOp(3, 0, 0, 0))
                    else {
                        unreachable!()
                    };
                    core::WorkerOut::CdefJob(j)
                }
                core::WorkerOp::CdefRunBlock(fbr, fbc, sbc) => {
                    self.worker_raw(WorkerRaw::PackCdefOp(4, fbr, fbc, sbc));
                    core::WorkerOut::Unit
                }
                core::WorkerOp::AbortCdef => {
                    self.worker_raw(WorkerRaw::PackCdefOp(5, 0, 0, 0));
                    core::WorkerOut::Unit
                }
            }
        }
    }

    // SAFETY: caller guarantees `mtx`, `cond`, and `fin` point to arrays of `rows`
    // initialized sync objects and `r == 0 || (1..=rows).contains(&r)`.
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn sync_read(
        mtx: *mut pthread_mutex_t,
        cond: *mut pthread_cond_t,
        fin: *mut i32,
        rows: i32,
        r: i32,
        c: i32,
        nsync: i32,
        extra: i32,
    ) {
        if r != 0 {
            assert!(r > 0 && r <= rows, "ethread sync_read row OOB");
            let prev = (r - 1) as isize;
            let (m, cd, f) = (mtx.offset(prev), cond.offset(prev), fin.offset(prev));
            sync_op(SyncOp::MutexLock(m));
            while core::row_sync_should_wait(c, *f, nsync, extra) {
                sync_op(SyncOp::CondWait(cd, m));
            }
            sync_op(SyncOp::MutexUnlock(m));
        }
    }

    // SAFETY: caller guarantees `mtx`, `cond`, and `fin` point to arrays of `rows`
    // initialized sync objects and `(0..rows).contains(&r)`.
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn sync_write(
        mtx: *mut pthread_mutex_t,
        cond: *mut pthread_cond_t,
        fin: *mut i32,
        rows: i32,
        r: i32,
        c: i32,
        cols: i32,
        nsync: i32,
        extra: i32,
    ) {
        if let Some(cur) = core::row_sync_write_target(c, cols, nsync, extra) {
            assert!(r >= 0 && r < rows, "ethread sync_write row OOB");
            let row = r as isize;
            let (m, cd, f) = (mtx.offset(row), cond.offset(row), fin.offset(row));
            sync_op(SyncOp::MutexLock(m));
            *f = core::row_sync_advance(*f, cur);
            sync_op(SyncOp::CondSignal(cd));
            sync_op(SyncOp::MutexUnlock(m));
        }
    }
}

// ---- Row-MT sync public API ----

pub extern "C-unwind" fn av1_row_mt_sync_read_dummy(
    _row_mt_sync: *mut AV1EncRowMultiThreadSync,
    _r: i32,
    _c: i32,
) {
}
pub extern "C-unwind" fn av1_row_mt_sync_write_dummy(
    _row_mt_sync: *mut AV1EncRowMultiThreadSync,
    _r: i32,
    _c: i32,
    _cols: i32,
) {
}

// SAFETY: caller guarantees `row_mt_sync` points to an initialized `AV1EncRowMultiThreadSync` with `r <= rows`.
pub unsafe extern "C-unwind" fn av1_row_mt_sync_read(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    r: i32,
    c: i32,
) {
    raw_host::sync_read(
        (*row_mt_sync).mutex_,
        (*row_mt_sync).cond_,
        (*row_mt_sync).num_finished_cols,
        (*row_mt_sync).rows,
        r,
        c,
        (*row_mt_sync).sync_range,
        (*row_mt_sync).intrabc_extra_top_right_sb_delay,
    );
}

// SAFETY: caller guarantees `row_mt_sync` points to an initialized `AV1EncRowMultiThreadSync` with `0 <= r < rows`.
pub unsafe extern "C-unwind" fn av1_row_mt_sync_write(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    r: i32,
    c: i32,
    cols: i32,
) {
    raw_host::sync_write(
        (*row_mt_sync).mutex_,
        (*row_mt_sync).cond_,
        (*row_mt_sync).num_finished_cols,
        (*row_mt_sync).rows,
        r,
        c,
        cols,
        (*row_mt_sync).sync_range,
        (*row_mt_sync).intrabc_extra_top_right_sb_delay,
    );
}

// SAFETY: caller guarantees `row_mt_sync` is null or valid with no active workers.
pub unsafe extern "C-unwind" fn av1_row_mt_sync_mem_dealloc(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
) {
    if !row_mt_sync.is_null() {
        let mut h = raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Sync(
            row_mt_sync,
            ptr::null_mut(),
        ));
        core::EthreadHost::op(
            &mut h,
            core::EthreadOp::DestroySyncArrays(core::SyncTarget::RowSync),
        );
    }
}

// SAFETY: caller guarantees `cpi` is valid and no row-MT workers are running.
pub unsafe extern "C-unwind" fn av1_row_mt_mem_dealloc(cpi: *mut AV1_COMP) {
    core::row_mt_mem_dealloc_core(&mut raw_host::RawEthreadHost::new(
        raw_host::RawEthreadInit::Cpi(cpi),
    ));
}

// ---- Worker hooks ----

// SAFETY: invoked by `AVxWorker` with `arg1` = initialized `EncWorkerData`.
unsafe extern "C-unwind" fn fp_enc_row_mt_worker_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    core::run_fp_enc_row_mt_hook(&mut raw_host::RawWorkerHost::new(
        arg1,
        arg2,
        ptr::null_mut(),
    ))
}
// SAFETY: invoked by `AVxWorker` with `arg1` = initialized `EncWorkerData`.
unsafe extern "C-unwind" fn enc_row_mt_worker_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    core::run_enc_row_mt_hook(&mut raw_host::RawWorkerHost::new(
        arg1,
        arg2,
        ptr::null_mut(),
    ))
}
// SAFETY: invoked by `AVxWorker` with `arg1` = initialized `EncWorkerData`.
unsafe extern "C-unwind" fn enc_worker_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    core::run_enc_tile_hook(&mut raw_host::RawWorkerHost::new(
        arg1,
        arg2,
        ptr::null_mut(),
    ))
}
// SAFETY: invoked by `AVxWorker` with `arg1` = `*mut AV1_COMP`, `arg2` = `*mut AV1_COMP_DATA`.
unsafe extern "C-unwind" fn get_compressed_data_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    i32::from(av1_get_compressed_data(arg1.cast::<AV1_COMP>(), arg2.cast::<AV1_COMP_DATA>()) == 0)
}
// SAFETY: invoked by `AVxWorker` with `arg1` = initialized `EncWorkerData`.
unsafe extern "C-unwind" fn tpl_worker_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    core::run_tpl_hook(&mut raw_host::RawWorkerHost::new(
        arg1,
        arg2,
        ptr::null_mut(),
    ))
}
// SAFETY: invoked by `AVxWorker` with `arg1` = initialized `EncWorkerData`.
unsafe extern "C-unwind" fn tf_worker_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    core::run_tf_hook(&mut raw_host::RawWorkerHost::new(
        arg1,
        arg2,
        ptr::null_mut(),
    ))
}
// SAFETY: invoked by `AVxWorker` with `arg1` = initialized `EncWorkerData`.
unsafe extern "C-unwind" fn gm_mt_worker_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    core::run_gm_hook(&mut raw_host::RawWorkerHost::new(
        arg1,
        arg2,
        ptr::null_mut(),
    ))
}
// SAFETY: invoked by `AVxWorker` with `arg1` = initialized `EncWorkerData`.
unsafe extern "C-unwind" fn cal_mb_wiener_var_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    let mut scratch = raw_host::WienerScratch::zeroed();
    core::run_wiener_hook(&mut raw_host::RawWorkerHost::new(
        arg1,
        arg2,
        &raw mut scratch,
    ))
}
// SAFETY: invoked by `AVxWorker` with `arg1` = `*mut EncWorkerData`, `arg2` = `*mut PackBSParams`.
unsafe extern "C-unwind" fn pack_bs_worker_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    core::run_pack_bs_hook(&mut raw_host::RawWorkerHost::new(
        arg1,
        arg2,
        ptr::null_mut(),
    ))
}
// SAFETY: invoked by `AVxWorker` with `arg1` = `*mut EncWorkerData`, `arg2` = `*mut AV1CdefSync`.
unsafe extern "C-unwind" fn cdef_filter_block_worker_hook(
    arg1: *mut c_void,
    arg2: *mut c_void,
) -> i32 {
    core::run_cdef_hook(&mut raw_host::RawWorkerHost::new(
        arg1,
        arg2,
        ptr::null_mut(),
    ))
}

// ---- Frame MT & primary worker lifecycle ----

// SAFETY: caller guarantees `ppi` and `cpi` are valid and no workers are active.
pub unsafe extern "C-unwind" fn av1_init_frame_mt(ppi: *mut AV1_PRIMARY, cpi: *mut AV1_COMP) {
    (*cpi).mt_info.workers = (*ppi).p_mt_info.workers;
    (*cpi).mt_info.num_workers = (*ppi).p_mt_info.num_workers;
    (*cpi).mt_info.tile_thr_data = (*ppi).p_mt_info.tile_thr_data;
    let src = ptr::read(&raw const (*ppi).p_mt_info.num_mod_workers);
    core::clamp_mod_workers(
        &mut (*cpi).mt_info.num_mod_workers,
        &src,
        (*cpi).mt_info.num_workers,
    );
}

// SAFETY: caller guarantees `cpi` and `(*cpi).ppi` are valid.
pub unsafe extern "C-unwind" fn av1_init_cdef_worker(cpi: *mut AV1_COMP) {
    if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
        return;
    }
    let p_mt = &raw mut (*(*cpi).ppi).p_mt_info;
    av1_alloc_cdef_buffers(
        &raw mut (*cpi).common,
        &raw mut (*p_mt).cdef_worker,
        &raw mut (*cpi).mt_info.cdef_sync,
        av1_get_num_mod_workers_for_alloc(p_mt, MOD_CDEF),
        1,
    );
    (*cpi).mt_info.cdef_worker = (*p_mt).cdef_worker;
}

// SAFETY: caller guarantees `cpi` and `(*cpi).ppi` are valid and `lr_row_sync` has `num_workers` entries.
pub unsafe extern "C-unwind" fn av1_init_lr_mt_buffers(cpi: *mut AV1_COMP) {
    let lr = &raw mut (*cpi).mt_info.lr_row_sync;
    if (*lr).sync_range != 0
        && (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] <= 0
    {
        let last = (*lr).lrworkerdata.offset(((*lr).num_workers - 1) as isize);
        (*last).rst_tmpbuf = (*cpi).common.rst_tmpbuf;
        (*last).rlbs = (*cpi).common.rlbs.cast();
    }
}

// SAFETY: caller guarantees `cpi`, `(*cpi).ppi`, and `(*cpi).common.error` are valid with idle workers.
pub unsafe extern "C-unwind" fn av1_init_mt_sync(cpi: *mut AV1_COMP, is_first_pass: i32) {
    core::init_mt_sync_core(
        &mut raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Cpi(cpi)),
        is_first_pass != 0,
    );
}

// SAFETY: caller guarantees `p_mt_info` is valid and `mod_name < 12`.
pub unsafe extern "C-unwind" fn av1_get_num_mod_workers_for_alloc(
    p_mt_info: *const PrimaryMultiThreadInfo,
    mod_name: MULTI_THREADED_MODULES,
) -> i32 {
    let mods = ptr::read(&raw const (*p_mt_info).num_mod_workers);
    core::num_mod_workers_for_alloc(&mods, (*p_mt_info).num_workers, mod_name)
}

// SAFETY: caller guarantees `ppi` is valid with `error.setjmp != 0` and idle workers.
pub unsafe extern "C-unwind" fn av1_init_tile_thread_data(
    ppi: *mut AV1_PRIMARY,
    is_first_pass: i32,
) {
    core::init_tile_thread_data_core(
        &mut raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Ppi(
            ppi,
            ptr::null(),
            ptr::null_mut(),
        )),
        is_first_pass != 0,
    );
}

// SAFETY: caller guarantees `ppi` is valid with `p_mt_info.num_workers == 0` and `error.setjmp != 0`.
pub unsafe extern "C-unwind" fn av1_create_workers(ppi: *mut AV1_PRIMARY, num_workers: i32) {
    core::create_workers_core(
        &mut raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Ppi(
            ppi,
            ptr::null(),
            ptr::null_mut(),
        )),
        num_workers,
    );
}

// SAFETY: caller guarantees `ppi` is valid with `p_mt_info.num_workers` initialized workers.
pub unsafe extern "C-unwind" fn av1_terminate_workers(ppi: *mut AV1_PRIMARY) {
    let mut h = raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Ppi(
        ppi,
        ptr::null(),
        ptr::null_mut(),
    ));
    for t in 0..(*ppi).p_mt_info.num_workers {
        core::EthreadHost::op(&mut h, core::EthreadOp::TerminateWorker(t));
    }
}

// SAFETY: caller guarantees `ppi` and `oxcf` are valid with no FPMT workers running.
pub unsafe extern "C-unwind" fn av1_check_fpmt_config(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
) -> i32 {
    core::check_fpmt_config_core(&mut raw_host::RawEthreadHost::new(
        raw_host::RawEthreadInit::Ppi(ppi, oxcf, ptr::null_mut()),
    ))
}

// SAFETY: caller guarantees `ppi`, `(*ppi).cpi`, and `oxcf` are valid.
pub unsafe extern "C-unwind" fn av1_compute_num_fp_contexts(
    ppi: *mut AV1_PRIMARY,
    oxcf: *mut AV1EncoderConfig,
) -> i32 {
    core::compute_num_fp_contexts_core(&mut raw_host::RawEthreadHost::new(
        raw_host::RawEthreadInit::Ppi(ppi, oxcf, ptr::null_mut()),
    ))
}

// SAFETY: caller guarantees `ppi` and `first_cpi_data` are valid.
pub unsafe extern "C-unwind" fn av1_compress_parallel_frames(
    ppi: *mut AV1_PRIMARY,
    first_cpi_data: *mut AV1_COMP_DATA,
) {
    core::compress_parallel_frames_core(&mut raw_host::RawEthreadHost::new(
        raw_host::RawEthreadInit::Ppi(ppi, ptr::null(), first_cpi_data),
    ));
}

// SAFETY: caller guarantees `cpi` and `(*cpi).ppi` are valid.
pub unsafe extern "C-unwind" fn av1_get_max_num_workers(cpi: *const AV1_COMP) -> i32 {
    let mods = ptr::read(&raw const (*(*cpi).ppi).p_mt_info.num_mod_workers);
    core::max_num_workers(&mods, (*cpi).oxcf.max_threads)
}

// SAFETY: caller guarantees `cpi` is valid and workers are idle.
pub unsafe extern "C-unwind" fn av1_encode_tiles_mt(cpi: *mut AV1_COMP) {
    core::encode_tiles_mt_core(&mut raw_host::RawEthreadHost::new(
        raw_host::RawEthreadInit::Cpi(cpi),
    ));
}

// SAFETY: caller guarantees `acc_counts` and `counts` are valid and non-overlapping.
pub unsafe extern "C-unwind" fn av1_accumulate_frame_counts(
    acc_counts: *mut FRAME_COUNTS,
    counts: *const FRAME_COUNTS,
) {
    core::accumulate_frame_counts(&mut *acc_counts, &*counts);
}

// SAFETY: caller guarantees `cpi` and `(*cpi).common.seq_params` are valid.
pub unsafe extern "C-unwind" fn av1_fp_compute_num_enc_workers(cpi: *mut AV1_COMP) -> i32 {
    let cm = &raw const (*cpi).common;
    core::compute_fp_num_enc_workers(
        (*cm).tiles.rows,
        (*cm).tiles.cols,
        (*(*cm).seq_params).mib_size_log2,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
        &(*cm).tiles.row_start_sb,
        &(*cm).tiles.col_start_sb,
        (*cpi).fp_block_size,
        (*cpi).oxcf.max_threads,
    )
}

// SAFETY: caller guarantees `cpi` is valid and workers are idle.
pub unsafe extern "C-unwind" fn av1_encode_tiles_row_mt(cpi: *mut AV1_COMP) {
    core::encode_tiles_row_mt_core(&mut raw_host::RawEthreadHost::new(
        raw_host::RawEthreadInit::Cpi(cpi),
    ));
}

// SAFETY: caller guarantees `cpi` is valid and workers are idle.
pub unsafe extern "C-unwind" fn av1_fp_encode_tiles_row_mt(cpi: *mut AV1_COMP) {
    core::fp_encode_tiles_row_mt_core(&mut raw_host::RawEthreadHost::new(
        raw_host::RawEthreadInit::Cpi(cpi),
    ));
}

// ---- TPL / TF / GM / Wiener / Bitstream / CDEF public API ----

pub extern "C-unwind" fn av1_tpl_row_mt_sync_read_dummy(
    _tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
    _r: i32,
    _c: i32,
) {
}
pub extern "C-unwind" fn av1_tpl_row_mt_sync_write_dummy(
    _tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
    _r: i32,
    _c: i32,
    _cols: i32,
) {
}

// SAFETY: caller guarantees `tpl_mt_sync` is initialized with `r <= rows`.
pub unsafe extern "C-unwind" fn av1_tpl_row_mt_sync_read(
    tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
    r: i32,
    c: i32,
) {
    raw_host::sync_read(
        (*tpl_mt_sync).mutex_,
        (*tpl_mt_sync).cond_,
        (*tpl_mt_sync).num_finished_cols,
        (*tpl_mt_sync).rows,
        r,
        c,
        (*tpl_mt_sync).sync_range,
        0,
    );
}

// SAFETY: caller guarantees `tpl_mt_sync` is initialized with `0 <= r < rows`.
pub unsafe extern "C-unwind" fn av1_tpl_row_mt_sync_write(
    tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
    r: i32,
    c: i32,
    cols: i32,
) {
    raw_host::sync_write(
        (*tpl_mt_sync).mutex_,
        (*tpl_mt_sync).cond_,
        (*tpl_mt_sync).num_finished_cols,
        (*tpl_mt_sync).rows,
        r,
        c,
        cols,
        (*tpl_mt_sync).sync_range,
        0,
    );
}

// SAFETY: caller guarantees `tpl_sync` is non-null and valid with no active TPL workers.
pub unsafe extern "C-unwind" fn av1_tpl_dealloc(tpl_sync: *mut AV1TplRowMultiThreadSync) {
    core::check_non_null(
        !tpl_sync.is_null(),
        c"tpl_sync != NULL",
        2234,
        c"av1_tpl_dealloc",
    );
    let mut h =
        raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Sync(ptr::null_mut(), tpl_sync));
    core::EthreadHost::op(
        &mut h,
        core::EthreadOp::DestroySyncArrays(core::SyncTarget::TplSync),
    );
}

// SAFETY: caller guarantees `cpi` is valid and workers are idle.
pub unsafe extern "C-unwind" fn av1_mc_flow_dispenser_mt(cpi: *mut AV1_COMP) {
    core::mc_flow_dispenser_mt_core(&mut raw_host::RawEthreadHost::new(
        raw_host::RawEthreadInit::Cpi(cpi),
    ));
}

// SAFETY: caller guarantees `tf_sync` is non-null and valid with no active TF workers.
pub unsafe extern "C-unwind" fn av1_tf_mt_dealloc(tf_sync: *mut AV1TemporalFilterSync) {
    core::check_non_null(
        !tf_sync.is_null(),
        c"tf_sync != NULL",
        2382,
        c"av1_tf_mt_dealloc",
    );
    if !(*tf_sync).mutex_.is_null() {
        sync_op(SyncOp::MutexDestroy((*tf_sync).mutex_));
        aom_free((*tf_sync).mutex_.cast());
        (*tf_sync).mutex_ = ptr::null_mut();
    }
    (*tf_sync).next_tf_row = 0;
}

// SAFETY: caller guarantees `cpi` is valid and workers are idle.
pub unsafe extern "C-unwind" fn av1_tf_do_filtering_mt(cpi: *mut AV1_COMP) {
    core::tf_do_filtering_mt_core(&mut raw_host::RawEthreadHost::new(
        raw_host::RawEthreadInit::Cpi(cpi),
    ));
}

// SAFETY: caller guarantees `cpi` is valid and workers are idle.
pub unsafe extern "C-unwind" fn av1_global_motion_estimation_mt(cpi: *mut AV1_COMP) {
    core::global_motion_estimation_mt_core(&mut raw_host::RawEthreadHost::new(
        raw_host::RawEthreadInit::Cpi(cpi),
    ));
}

// SAFETY: caller guarantees `cpi` is valid and workers are idle.
pub unsafe extern "C-unwind" fn av1_calc_mb_wiener_var_mt(
    cpi: *mut AV1_COMP,
    num_workers: i32,
    _sum_rec_distortion: *mut f64,
    _sum_est_rate: *mut f64,
) {
    core::calc_mb_wiener_var_mt_core(
        &mut raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Cpi(cpi)),
        num_workers,
    );
}

// SAFETY: caller guarantees `cpi`, `dst` (`dst_size > 0`), and all output pointers are valid and workers are idle.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_write_tile_obu_mt(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    total_size: *mut u32,
    saved_wb: *mut aom_write_bit_buffer,
    obu_extn_header: u8,
    fh_info: *const FrameHeaderInfo,
    largest_tile_id: *mut i32,
    max_tile_size: *mut u32,
    obu_header_size: *mut u32,
    tile_data_start: *mut *mut u8,
    num_workers: i32,
) {
    let mut pack_bs_params = [core::default_pack_bs_params(); 512];
    let mut tile_size_arr = [0u32; 512];
    let tile_size_base = tile_size_arr.as_mut_ptr();
    for i in 0..(MAX_TILES as usize) {
        pack_bs_params[i].total_size = tile_size_base.add(i);
    }
    let ctx = raw_host::PackBsCtx::new(
        pack_bs_params.as_mut_ptr(),
        dst,
        dst_size,
        fh_info,
        saved_wb,
        total_size,
        largest_tile_id,
        max_tile_size,
        obu_header_size,
        tile_data_start,
    );
    core::write_tile_obu_mt_core(
        &mut raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::PackBs(cpi, ctx)),
        dst_size,
        obu_extn_header,
        num_workers,
    );
}

// SAFETY: caller guarantees `cdef_sync` is non-null and valid with no active CDEF workers.
pub unsafe extern "C-unwind" fn av1_cdef_mt_dealloc(cdef_sync: *mut AV1CdefSync) {
    core::check_non_null(
        !cdef_sync.is_null(),
        c"cdef_sync != NULL",
        3270,
        c"av1_cdef_mt_dealloc",
    );
    if !(*cdef_sync).mutex_.is_null() {
        sync_op(SyncOp::MutexDestroy((*cdef_sync).mutex_));
        aom_free((*cdef_sync).mutex_.cast());
        (*cdef_sync).mutex_ = ptr::null_mut();
    }
}

// SAFETY: caller guarantees `cpi` is valid, `cdef_sync.mutex_` is initialized, and workers are idle.
pub unsafe extern "C-unwind" fn av1_cdef_mse_calc_frame_mt(cpi: *mut AV1_COMP) {
    core::cdef_mse_calc_frame_mt_core(&mut raw_host::RawEthreadHost::new(
        raw_host::RawEthreadInit::Cpi(cpi),
    ));
}

// SAFETY: caller guarantees `cpi`, `(*cpi).ppi`, and `(*cpi).common.seq_params` are valid.
pub unsafe extern "C-unwind" fn av1_compute_num_workers_for_mt(cpi: *mut AV1_COMP) {
    let cm = &raw const (*cpi).common;
    let frame_enc_workers =
        ptr::read(&raw const (*(*cpi).ppi).p_mt_info.num_mod_workers[MOD_FRAME_ENC as usize]);
    let inputs = core::ModWorkersInputs {
        pass: (*cpi).oxcf.pass,
        max_threads: (*cpi).oxcf.max_threads,
        row_mt: (*cpi).oxcf.row_mt,
        frame_height: (*cm).height,
        tile_rows: (*cm).tiles.rows,
        tile_cols: (*cm).tiles.cols,
        mib_size_log2: (*(*cm).seq_params).mib_size_log2,
        mi_rows: (*cm).mi_params.mi_rows,
        mi_cols: (*cm).mi_params.mi_cols,
        row_start_sb: &(*cm).tiles.row_start_sb,
        col_start_sb: &(*cm).tiles.col_start_sb,
        frame_enc_workers,
    };
    let (counts, weber_bsize) = core::compute_all_mod_workers(&inputs);
    ptr::write(&raw mut (*(*cpi).ppi).p_mt_info.num_mod_workers, counts);
    if let Some(bsize) = weber_bsize {
        (*cpi).weber_bsize = bsize;
    }
}

#[cfg(test)]
mod tests {
    use crate::platform::{pthread_condattr_t, pthread_mutexattr_t};
    use ::core::ffi::CStr;
    use ::core::mem;
    use ::core::slice;

    // Test-only bridges into the refactored `core` + `raw_host` paths.
    unsafe fn fill_uninit_i32(ptr: *mut i32, len: usize, val: i32) {
        if len > 0 {
            core::fill_uninit_sync_i32(
                slice::from_raw_parts_mut(ptr.cast::<MaybeUninit<i32>>(), len),
                val,
            );
        }
    }

    unsafe fn row_mt_sync_mem_alloc(
        row_mt_sync: *mut AV1EncRowMultiThreadSync,
        cm: *mut AV1_COMMON,
        rows: i32,
    ) {
        let mut h =
            raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::TestRowSync(row_mt_sync, cm));
        core::row_mt_sync_alloc_core(&mut h, core::SyncTarget::RowSync, rows);
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn alloc_row_sync_arrays(
        rows: i32,
        error: *mut aom_internal_error_info,
        func: &'static CStr,
        mutex_msg: &'static CStr,
        mutex_line: i32,
        mutex_init_msg: &'static CStr,
        cond_msg: &'static CStr,
        cond_line: i32,
        cond_init_msg: &'static CStr,
        cols_msg: &'static CStr,
        cols_line: i32,
    ) -> (*mut pthread_mutex_t, *mut pthread_cond_t, *mut i32) {
        let mut tmp = core::default_tpl_mt_sync();
        let mut h = raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::TestTplSync(
            &raw mut tmp,
            error,
        ));
        core::alloc_row_sync_core(
            &mut h,
            core::SyncTarget::TplSync,
            rows,
            func,
            mutex_msg,
            mutex_line,
            mutex_init_msg,
            cond_msg,
            cond_line,
            cond_init_msg,
            cols_msg,
            cols_line,
        );
        (tmp.mutex_, tmp.cond_, tmp.num_finished_cols)
    }

    unsafe fn ensure_mutex_initialized(
        slot: *mut *mut pthread_mutex_t,
        error: *mut aom_internal_error_info,
        _msg: &CStr,
        _line: i32,
    ) {
        if (*slot).is_null() {
            let m = aom_malloc(mem::size_of::<pthread_mutex_t>()).cast::<pthread_mutex_t>();
            assert!(!m.is_null() && !error.is_null());
            assert_eq!(
                sync_op(SyncOp::MutexInit(m, ptr::null::<pthread_mutexattr_t>())),
                0
            );
            *slot = m;
        }
    }

    unsafe fn ensure_cond_initialized(
        slot: *mut *mut pthread_cond_t,
        error: *mut aom_internal_error_info,
        _msg: &CStr,
        _line: i32,
    ) {
        if (*slot).is_null() {
            let c = aom_malloc(mem::size_of::<pthread_cond_t>()).cast::<pthread_cond_t>();
            assert!(!c.is_null() && !error.is_null());
            assert_eq!(
                sync_op(SyncOp::CondInit(c, ptr::null::<pthread_condattr_t>())),
                0
            );
            *slot = c;
        }
    }

    unsafe fn launch_workers(mt_info: *mut MultiThreadInfo, num_workers: i32) {
        let mut h = raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::TestMt(
            mt_info,
            ptr::null_mut(),
        ));
        for i in (0..num_workers).rev() {
            core::EthreadHost::op(&mut h, core::EthreadOp::LaunchWorker(i));
        }
    }

    unsafe fn sync_enc_workers(
        mt_info: *mut MultiThreadInfo,
        cm: *mut AV1_COMMON,
        num_workers: i32,
    ) {
        let mut h = raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::TestMt(mt_info, cm));
        core::EthreadHost::op(&mut h, core::EthreadOp::SyncWorkers(num_workers));
    }
    use ::core::cell::RefCell;
    use ::core::mem::MaybeUninit;
    use ::core::sync::atomic::{AtomicI32, Ordering};
    use std::sync::{Arc, Barrier};
    use std::thread;

    use super::*;

    #[test]
    fn worker_count_calculations_cover_row_mt_tile_mt_fp_gm_and_fpmt() {
        // 2x2 tile grid on a 256x256 (64x64 MI) frame with 64x64 SBs (mib_size_log2 = 4).
        let row_start_sb = [0, 2, 4];
        let col_start_sb = [0, 2, 4];

        // Each tile is 2x2 SBs -> max_row_mt_threads_for_tile(2, 2) = min(1, 2) = 1.
        // 4 tiles -> total 4 row-MT workers.
        assert_eq!(
            core::compute_num_enc_row_mt_workers(2, 2, 4, 64, 64, &row_start_sb, &col_start_sb, 8),
            4
        );
        assert_eq!(
            core::compute_num_enc_row_mt_workers(2, 2, 4, 64, 64, &row_start_sb, &col_start_sb, 2),
            2
        );
        assert_eq!(core::compute_num_enc_tile_mt_workers(2, 2, 8), 4);
        assert_eq!(core::compute_num_enc_tile_mt_workers(2, 2, 3), 3);

        // Max SB rows/cols across non-uniform tiles.
        let non_uniform_rows = [0, 1, 5];
        let non_uniform_cols = [0, 3, 4];
        assert_eq!(
            core::compute_max_sb_rows_cols(2, 2, 4, 80, 64, &non_uniform_rows, &non_uniform_cols),
            (4, 3)
        );
        // First-pass 16x16 units (unit_h_log2 = 2) on same 5-SB-high grid -> largest tile has 4*4 = 16 MB rows.
        assert_eq!(
            core::fp_compute_max_mb_rows(2, 4, BLOCK_16X16, 80, &non_uniform_rows),
            16
        );
        assert_eq!(
            core::compute_fp_num_enc_workers(
                2,
                2,
                4,
                64,
                64,
                &row_start_sb,
                &col_start_sb,
                BLOCK_16X16,
                1
            ),
            1
        );
        // Each 2x2-SB tile has 8x8 16x16 units -> min((8+1)>>1, 8) = 4 per tile -> 16 total, capped at 8.
        assert_eq!(
            core::compute_fp_num_enc_workers(
                2,
                2,
                4,
                64,
                64,
                &row_start_sb,
                &col_start_sb,
                BLOCK_16X16,
                8
            ),
            8
        );

        // Global motion worker count with and without pruning.
        assert_eq!(core::compute_gm_workers([3, 2], false, 8), 5);
        assert_eq!(core::compute_gm_workers([3, 2], true, 8), 2);
        assert_eq!(core::compute_gm_workers([1, 0], true, 8), 1);
        assert_eq!(core::compute_gm_workers([3, 2], false, 3), 3);

        // Module worker table calculation in one-pass and second-pass modes.
        let one_pass_inputs = core::ModWorkersInputs {
            pass: AOM_RC_ONE_PASS,
            max_threads: 8,
            row_mt: true,
            frame_height: 256,
            tile_rows: 2,
            tile_cols: 2,
            mib_size_log2: 4,
            mi_rows: 64,
            mi_cols: 64,
            row_start_sb: &row_start_sb,
            col_start_sb: &col_start_sb,
            frame_enc_workers: 0,
        };
        let (counts, weber_bsize) = core::compute_all_mod_workers(&one_pass_inputs);
        assert_eq!(counts[MOD_FP as usize], 4);
        assert_eq!(counts[MOD_TF as usize], 4);
        assert_eq!(counts[MOD_ENC as usize], 4);
        assert_eq!(counts[MOD_GME as usize], 1);
        assert_eq!(counts[MOD_PACK_BS as usize], 4);
        assert_eq!(counts[MOD_AI as usize], 8);
        assert_eq!(weber_bsize, Some(BLOCK_8X8));
        assert_eq!(core::max_num_workers(&counts, 6), 6);
        assert_eq!(core::num_mod_workers_for_alloc(&counts, 8, MOD_ENC), 4);

        // Frame-parallel workers override module alloc count.
        let mut fpmt_counts = counts;
        fpmt_counts[MOD_FRAME_ENC as usize] = 4;
        assert_eq!(core::num_mod_workers_for_alloc(&fpmt_counts, 8, MOD_ENC), 8);

        // FPMT context calculation and config gating.
        let fpmt_cfg = core::FpmtConfig {
            rc_mode: AOM_VBR,
            use_svc: 0,
            enable_large_scale_tile: false,
            timing_info_present: false,
            mode: GOOD as MODE,
            error_resilient_mode: false,
            resize_mode: 0,
            pass: AOM_RC_SECOND_PASS,
            max_threads: 8,
            fp_mt: true,
        };
        assert!(core::is_fpmt_config(&fpmt_cfg));
        let mut disabled = fpmt_cfg;
        disabled.rc_mode = AOM_CBR;
        assert!(!core::is_fpmt_config(&disabled));

        let (fp_ctx, mod_frame_enc) =
            core::compute_num_fp_contexts(270, 480, 4, 1920, 1080, true, 16, 0, 0, 1);
        assert!((1..=MAX_PARALLEL_FRAMES).contains(&fp_ctx));
        assert!(mod_frame_enc <= 16);
        assert_eq!(core::compute_num_workers_per_frame(8, 2), 4);
    }

    #[test]
    fn tile_and_row_job_partitioning_and_pack_bs_chunking() {
        // Round-robin tile assignment and direction assignment.
        let mut tid_to_tile = [0i32; 64];
        core::init_thread_id_to_tile_id(&mut tid_to_tile, 3, 7);
        assert_eq!(&tid_to_tile[..8], &[0, 1, 2, 0, 1, 2, 0, -1]);

        let mut tid_to_dir = [0i8; 8];
        core::assign_thread_to_dir(&mut tid_to_dir, 5);
        assert_eq!(&tid_to_dir[..5], &[0, 1, 0, 1, 0]);

        // Row job stepping.
        let mut next_mi_row = 16;
        let mut working = 0;
        assert_eq!(
            core::next_row_job(&mut next_mi_row, &mut working, 48, 16),
            Some(16)
        );
        assert_eq!(
            core::next_row_job(&mut next_mi_row, &mut working, 48, 16),
            Some(32)
        );
        assert_eq!(
            core::next_row_job(&mut next_mi_row, &mut working, 48, 16),
            None
        );
        assert_eq!(working, 2);

        // Tile selector picks fewest active threads, tie-breaking on most remaining MIs,
        // and respects the theoretical row-MT concurrency cap.
        let mut selector = core::TileSelector::new();
        selector.consider(core::TileCandidate {
            tile_index: 0,
            num_b_rows: 4,
            num_b_cols: 4, // cap = min(2, 4) = 2
            num_threads_working: 2,
            num_mis_to_encode: 64,
        });
        selector.consider(core::TileCandidate {
            tile_index: 1,
            num_b_rows: 4,
            num_b_cols: 8, // cap = 4
            num_threads_working: 1,
            num_mis_to_encode: 32,
        });
        selector.consider(core::TileCandidate {
            tile_index: 2,
            num_b_rows: 4,
            num_b_cols: 8,
            num_threads_working: 1,
            num_mis_to_encode: 48,
        });
        assert_eq!(selector.finish(), Some(2));

        // CDEF block selection skips empty superblocks and stops on exit flag.
        let (mut fbr, mut fbc, mut eof, mut sb_count) = (0, 0, 0, 0);
        let mut blocks = Vec::new();
        while let Some(b) = core::cdef_select_next_block(
            false,
            &mut fbr,
            &mut fbc,
            &mut eof,
            &mut sb_count,
            2,
            2,
            |r, c| r == 0 && c == 1,
        ) {
            blocks.push(b);
        }
        assert_eq!(blocks, vec![(0, 0, 0), (1, 0, 1), (1, 1, 2)]);
        assert_eq!(eof, 1);
        assert_eq!(
            core::cdef_select_next_block(true, &mut 0, &mut 0, &mut 0, &mut 0, 2, 2, |_, _| false),
            None
        );

        // Pack-BS tile ordering sorts descending by abs_sum_level, ascending by tile_idx.
        let mut order = [
            PackBSTileOrder {
                abs_sum_level: 100,
                tile_idx: 2,
            },
            PackBSTileOrder {
                abs_sum_level: 500,
                tile_idx: 1,
            },
            PackBSTileOrder {
                abs_sum_level: 100,
                tile_idx: 0,
            },
            PackBSTileOrder {
                abs_sum_level: 300,
                tile_idx: 3,
            },
        ];
        core::sort_pack_bs_tile_order(&mut order);
        let mut next_job = 0;
        let mut dispatched = Vec::new();
        while let Some(tile_idx) = core::next_pack_bs_tile_idx(false, &mut next_job, &order, 4) {
            dispatched.push(tile_idx);
        }
        assert_eq!(dispatched, vec![1, 3, 0, 2]);
        assert_eq!(core::next_pack_bs_tile_idx(true, &mut 0, &order, 4), None);

        // Pack-BS tile-group metadata and buffer chunk layout conserve total bytes.
        let tiles = [
            TileInfo {
                mi_row_start: 0,
                mi_row_end: 16,
                mi_col_start: 0,
                mi_col_end: 16,
                tile_row: 0,
                tile_col: 0,
            },
            TileInfo {
                mi_row_start: 0,
                mi_row_end: 16,
                mi_col_start: 16,
                mi_col_end: 32,
                tile_row: 0,
                tile_col: 1,
            },
            TileInfo {
                mi_row_start: 16,
                mi_row_end: 32,
                mi_col_start: 0,
                mi_col_end: 16,
                tile_row: 1,
                tile_col: 0,
            },
            TileInfo {
                mi_row_start: 16,
                mi_row_end: 32,
                mi_col_start: 16,
                mi_col_end: 32,
                tile_row: 1,
                tile_col: 1,
            },
        ];
        let mut params = [core::default_pack_bs_params(); 4];
        let mut tg_size_mi = [0i32; 512];
        let tg_size_in_tiles = core::init_pack_bs_tile_metadata(
            &mut params,
            &tiles,
            2,
            ptr::null_mut(),
            0,
            &mut tg_size_mi,
        );
        assert_eq!(tg_size_in_tiles, 2);
        assert_eq!((tg_size_mi[0], tg_size_mi[1]), (512, 512));
        assert_eq!((params[0].new_tg, params[0].is_last_tile_in_tg), (1, 0));
        assert_eq!((params[1].new_tg, params[1].is_last_tile_in_tg), (0, 1));
        params[0].curr_tg_hdr_size = 8;
        params[2].curr_tg_hdr_size = 8;
        let mut tg_buf_size = [0usize; 512];
        let mut tg_start_offsets = [0usize; 512];
        let mut remain = 1000usize;
        tg_buf_size[0] = core::bs_chunk_size(512, 1024, &mut remain, 1000, false) - 8;
        tg_start_offsets[0] = 0;
        tg_buf_size[1] = core::bs_chunk_size(512, 1024, &mut remain, 1000, true) - 8;
        tg_start_offsets[1] = 500;
        assert_eq!(remain, 0);

        let mut tile_dst_offsets = [0usize; 512];
        core::plan_pack_bs_tile_buffers(
            &mut params,
            &tg_size_mi,
            &tg_buf_size,
            &tg_start_offsets,
            &mut tile_dst_offsets,
        );
        let total_planned: usize = params.iter().map(|p| p.tile_buf_size).sum();
        assert_eq!(total_planned, 1000);
        assert_eq!(tile_dst_offsets[0], 0);
        assert_eq!(tile_dst_offsets[1], params[0].tile_buf_size);
        assert_eq!(tile_dst_offsets[2], 500);
        assert_eq!(tile_dst_offsets[3], 500 + params[2].tile_buf_size);
    }

    #[test]
    fn row_sync_init_resources_rolls_back_only_initialized_steps() {
        for fail_at in [
            None,
            Some(core::RowSyncInitFailure::AllocMutex),
            Some(core::RowSyncInitFailure::InitMutex),
            Some(core::RowSyncInitFailure::AllocCond),
            Some(core::RowSyncInitFailure::InitCond),
            Some(core::RowSyncInitFailure::AllocFinishedCols),
        ] {
            let log = RefCell::new(Vec::<String>::new());
            let result = core::init_row_sync_resources(
                3,
                |_| {
                    log.borrow_mut().push("alloc_m".into());
                    (fail_at != Some(core::RowSyncInitFailure::AllocMutex)).then_some("M")
                },
                |_, i| {
                    log.borrow_mut().push(format!("init_m:{i}"));
                    !(fail_at == Some(core::RowSyncInitFailure::InitMutex) && i == 2)
                },
                |_, i| log.borrow_mut().push(format!("destroy_m:{i}")),
                |_| log.borrow_mut().push("free_m".into()),
                |_| {
                    log.borrow_mut().push("alloc_c".into());
                    (fail_at != Some(core::RowSyncInitFailure::AllocCond)).then_some("C")
                },
                |_, i| {
                    log.borrow_mut().push(format!("init_c:{i}"));
                    !(fail_at == Some(core::RowSyncInitFailure::InitCond) && i == 1)
                },
                |_, i| log.borrow_mut().push(format!("destroy_c:{i}")),
                |_| log.borrow_mut().push("free_c".into()),
                |_| {
                    log.borrow_mut().push("alloc_n".into());
                    (fail_at != Some(core::RowSyncInitFailure::AllocFinishedCols)).then_some("N")
                },
            );
            let log = log.into_inner();
            match fail_at {
                None => {
                    assert_eq!(result, Ok(("M", "C", "N")));
                    assert_eq!(
                        log,
                        [
                            "alloc_m", "init_m:0", "init_m:1", "init_m:2", "alloc_c", "init_c:0",
                            "init_c:1", "init_c:2", "alloc_n"
                        ]
                    );
                }
                Some(core::RowSyncInitFailure::AllocMutex) => {
                    assert_eq!(result, Err(core::RowSyncInitFailure::AllocMutex));
                    assert_eq!(log, ["alloc_m"]);
                }
                Some(core::RowSyncInitFailure::InitMutex) => {
                    assert_eq!(result, Err(core::RowSyncInitFailure::InitMutex));
                    assert_eq!(
                        log,
                        [
                            "alloc_m",
                            "init_m:0",
                            "init_m:1",
                            "init_m:2",
                            "destroy_m:0",
                            "destroy_m:1",
                            "free_m"
                        ]
                    );
                }
                Some(core::RowSyncInitFailure::AllocCond) => {
                    assert_eq!(result, Err(core::RowSyncInitFailure::AllocCond));
                    assert_eq!(
                        log,
                        [
                            "alloc_m",
                            "init_m:0",
                            "init_m:1",
                            "init_m:2",
                            "alloc_c",
                            "destroy_m:0",
                            "destroy_m:1",
                            "destroy_m:2",
                            "free_m"
                        ]
                    );
                }
                Some(core::RowSyncInitFailure::InitCond) => {
                    assert_eq!(result, Err(core::RowSyncInitFailure::InitCond));
                    assert_eq!(
                        log,
                        [
                            "alloc_m",
                            "init_m:0",
                            "init_m:1",
                            "init_m:2",
                            "alloc_c",
                            "init_c:0",
                            "init_c:1",
                            "destroy_c:0",
                            "free_c",
                            "destroy_m:0",
                            "destroy_m:1",
                            "destroy_m:2",
                            "free_m"
                        ]
                    );
                }
                Some(core::RowSyncInitFailure::AllocFinishedCols) => {
                    assert_eq!(result, Err(core::RowSyncInitFailure::AllocFinishedCols));
                    assert_eq!(
                        log,
                        [
                            "alloc_m",
                            "init_m:0",
                            "init_m:1",
                            "init_m:2",
                            "alloc_c",
                            "init_c:0",
                            "init_c:1",
                            "init_c:2",
                            "alloc_n",
                            "destroy_c:0",
                            "destroy_c:1",
                            "destroy_c:2",
                            "free_c",
                            "destroy_m:0",
                            "destroy_m:1",
                            "destroy_m:2",
                            "free_m"
                        ]
                    );
                }
            }
        }
    }

    #[test]
    fn multithreaded_row_sync_and_error_unblocking() {
        #[derive(Clone, Copy)]
        struct SendPtr(*mut AV1EncRowMultiThreadSync);
        // SAFETY: `AV1EncRowMultiThreadSync` coordinates cross-thread row
        // visibility via its per-row OS mutexes and condition variables.
        unsafe impl Send for SendPtr {}

        let rows = 3i32;
        let cols = 4i32;
        let sync_box = Box::new(core::default_row_mt_sync());
        let sync_ptr = Box::into_raw(sync_box);

        // SAFETY: single derived raw pointer `sync_ptr` owns the heap-allocated
        // `AV1EncRowMultiThreadSync`; all threads access it through `sync_ptr`
        // until both join, then we dealloc and reclaim the `Box`.
        unsafe {
            let mut err: aom_internal_error_info = mem::zeroed();
            err.setjmp = 1;
            let mut cm: AV1_COMMON = mem::zeroed();
            cm.error = &raw mut err;
            row_mt_sync_mem_alloc(sync_ptr, &raw mut cm, rows);
            fill_uninit_i32((*sync_ptr).num_finished_cols, rows as usize, -1);
            // Exercise IntraBC top-right delay too.
            (*sync_ptr).intrabc_extra_top_right_sb_delay = 1;

            let progress = Arc::new(AtomicI32::new(0));
            let barrier = Arc::new(Barrier::new(2));

            // 1. Producer writes row 0 columns; consumer blocks on row 1 col 0 until
            //    row 0 reaches col >= 2 (sync_range=1 + intrabc_delay=1).
            let p_sync = SendPtr(sync_ptr);
            let p_prog = Arc::clone(&progress);
            let p_bar = Arc::clone(&barrier);
            let consumer = thread::spawn(move || {
                let p_sync = p_sync;
                p_bar.wait();
                av1_row_mt_sync_read(p_sync.0, 1, 0);
                // Must only wake after producer finished col 2 of row 0.
                assert!(p_prog.load(Ordering::Acquire) >= 2);
                av1_row_mt_sync_read(p_sync.0, 1, cols - 1);
                assert_eq!(p_prog.load(Ordering::Acquire), cols);
            });

            barrier.wait();
            for c in 0..cols {
                p_prog_store(&progress, c + 1);
                av1_row_mt_sync_write(sync_ptr, 0, c, cols);
            }
            consumer.join().unwrap();

            // 2. Simulated worker error unblocking: reset row 1 finished col to -1,
            //    block a waiter on row 2 col 3, then unblock it via the error-exit
            //    write `(row, cols - 1, cols)`.
            *(*sync_ptr).num_finished_cols.offset(1) = -1;
            let w_sync = SendPtr(sync_ptr);
            let w_bar = Arc::clone(&barrier);
            let waiter = thread::spawn(move || {
                let w_sync = w_sync;
                w_bar.wait();
                av1_row_mt_sync_read(w_sync.0, 2, cols - 1);
            });
            barrier.wait();
            av1_row_mt_sync_write(sync_ptr, 1, cols - 1, cols);
            waiter.join().unwrap();

            // Idempotent dealloc + null safety.
            av1_row_mt_sync_mem_dealloc(sync_ptr);
            av1_row_mt_sync_mem_dealloc(sync_ptr);
            av1_row_mt_sync_mem_dealloc(ptr::null_mut());
            drop(Box::from_raw(sync_ptr));
        }
    }

    fn p_prog_store(progress: &AtomicI32, val: i32) {
        progress.store(val, Ordering::Release);
    }

    #[test]
    fn multithreaded_tpl_row_sync_and_dealloc() {
        #[derive(Clone, Copy)]
        struct SendTplPtr(*mut AV1TplRowMultiThreadSync);
        // SAFETY: `AV1TplRowMultiThreadSync` coordinates cross-thread visibility
        // via its per-row OS mutexes and condition variables.
        unsafe impl Send for SendTplPtr {}

        let rows = 2i32;
        let cols = 3i32;
        let tpl_ptr = Box::into_raw(Box::new(core::default_tpl_mt_sync()));

        // SAFETY: all accesses route through `tpl_ptr`; thread joins before dealloc.
        unsafe {
            let mut err: aom_internal_error_info = mem::zeroed();
            err.setjmp = 1;
            let (m, c, n) = alloc_row_sync_arrays(
                rows,
                &raw mut err,
                c"av1_tpl_alloc",
                c"mutex",
                2262,
                c"mutex init",
                c"cond",
                2269,
                c"cond init",
                c"cols",
                2277,
            );
            (*tpl_ptr).mutex_ = m;
            (*tpl_ptr).cond_ = c;
            (*tpl_ptr).num_finished_cols = n;
            (*tpl_ptr).rows = rows;
            (*tpl_ptr).sync_range = 1;
            fill_uninit_i32((*tpl_ptr).num_finished_cols, rows as usize, -1);

            let done = Arc::new(AtomicI32::new(0));
            let t_ptr = SendTplPtr(tpl_ptr);
            let t_done = Arc::clone(&done);
            let consumer = thread::spawn(move || {
                let t_ptr = t_ptr;
                av1_tpl_row_mt_sync_read(t_ptr.0, 1, cols - 1);
                assert_eq!(t_done.load(Ordering::Acquire), 1);
            });
            done.store(1, Ordering::Release);
            av1_tpl_row_mt_sync_write(tpl_ptr, 0, cols - 1, cols);
            consumer.join().unwrap();

            av1_tpl_dealloc(tpl_ptr);
            av1_tpl_dealloc(tpl_ptr);
            drop(Box::from_raw(tpl_ptr));
        }
    }

    #[test]
    #[cfg(not(miri))]
    fn worker_pool_create_launch_sync_error_and_terminate() {
        unsafe extern "C-unwind" fn ok_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
            let td = arg1.cast::<EncWorkerData>();
            let sum = arg2.cast::<AtomicI32>();
            (*sum).fetch_add((*td).thread_id + 1, Ordering::SeqCst);
            1
        }

        unsafe extern "C-unwind" fn fail_on_worker_1_hook(
            arg1: *mut c_void,
            _arg2: *mut c_void,
        ) -> i32 {
            let td = arg1.cast::<EncWorkerData>();
            if (*td).thread_id == 1 {
                (*td).error_info.error_code = AOM_CODEC_MEM_ERROR;
                (*td).error_info.has_detail = 0;
                (*td).error_info.setjmp = 0;
                0
            } else {
                1
            }
        }

        let ppi_ptr = Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed()));
        let cm_ptr = Box::into_raw(Box::new(MaybeUninit::<AV1_COMMON>::zeroed()));
        let td0_ptr = Box::into_raw(Box::new(MaybeUninit::<ThreadData>::zeroed()));
        let cm_err_ptr = Box::into_raw(Box::new(MaybeUninit::<aom_internal_error_info>::zeroed()));
        let sum = AtomicI32::new(0);

        // SAFETY: all allocations are zero-initialized valid C structs; every
        // access routes through its single derived raw pointer and all worker
        // threads are joined and terminated before freeing.
        unsafe {
            let ppi = ppi_ptr.cast::<AV1_PRIMARY>();
            let cm = cm_ptr.cast::<AV1_COMMON>();
            let td0 = td0_ptr.cast::<ThreadData>();
            let cm_err = cm_err_ptr.cast::<aom_internal_error_info>();
            (*ppi).error.setjmp = 1;
            (*cm).error = cm_err;

            av1_create_workers(ppi, 3);
            assert_eq!((*ppi).p_mt_info.num_workers, 3);

            let mut mt_info: MultiThreadInfo = mem::zeroed();
            mt_info.workers = (*ppi).p_mt_info.workers;
            mt_info.tile_thr_data = (*ppi).p_mt_info.tile_thr_data;
            mt_info.num_workers = 3;

            let sum_ptr = (&raw const sum).cast_mut().cast::<c_void>();
            for i in 0..3 {
                let w = mt_info.workers.offset(i as isize);
                let d = mt_info.tile_thr_data.offset(i as isize);
                (*d).td = td0;
                (*w).hook = Some(ok_hook);
                (*w).data1 = d.cast();
                (*w).data2 = sum_ptr;
            }
            launch_workers(&raw mut mt_info, 3);
            sync_enc_workers(&raw mut mt_info, cm, 3);
            // 1 + 2 + 3 = 6 across workers 0, 1, 2.
            assert_eq!(sum.load(Ordering::SeqCst), 6);
            assert_eq!((*td0).mb.e_mbd.error_info, cm_err);

            // Verify worker error propagates through `sync_enc_workers` via `jump::scope`.
            for i in 0..3 {
                let w = mt_info.workers.offset(i as isize);
                (*w).hook = Some(fail_on_worker_1_hook);
            }
            let caught = crate::jump::scope((&raw mut (*cm_err).jmp).cast(), || {
                (*cm_err).setjmp = 1;
                launch_workers(&raw mut mt_info, 3);
                sync_enc_workers(&raw mut mt_info, cm, 3);
                (*cm_err).setjmp = 0;
            });
            assert!(caught.is_none());
            assert_eq!((*cm_err).error_code, AOM_CODEC_MEM_ERROR);

            av1_terminate_workers(ppi);
            aom_free((*ppi).p_mt_info.tile_thr_data.cast());
            aom_free((*ppi).p_mt_info.workers.cast());
            drop(Box::from_raw(cm_err_ptr));
            drop(Box::from_raw(td0_ptr));
            drop(Box::from_raw(cm_ptr));
            drop(Box::from_raw(ppi_ptr));
        }
    }

    #[test]
    fn single_worker_lifecycle_error_propagation_and_sync_dealloc() {
        unsafe extern "C-unwind" fn ok_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
            let td = arg1.cast::<EncWorkerData>();
            let out = arg2.cast::<i32>();
            *out = (*td).thread_id + 42;
            1
        }

        unsafe extern "C-unwind" fn fail_hook(arg1: *mut c_void, _arg2: *mut c_void) -> i32 {
            let td = arg1.cast::<EncWorkerData>();
            (*td).error_info.error_code = AOM_CODEC_MEM_ERROR;
            (*td).error_info.has_detail = 0;
            (*td).error_info.setjmp = 0;
            0
        }

        let ppi_ptr = Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed()));
        let cm_ptr = Box::into_raw(Box::new(MaybeUninit::<AV1_COMMON>::zeroed()));
        let td0_ptr = Box::into_raw(Box::new(MaybeUninit::<ThreadData>::zeroed()));
        let cm_err_ptr = Box::into_raw(Box::new(MaybeUninit::<aom_internal_error_info>::zeroed()));
        let mut out = 0i32;

        // SAFETY: `num_workers = 1` exercises `av1_create_workers`, `launch_workers`,
        // `sync_enc_workers` (including `jump::scope` error propagation), and
        // `av1_terminate_workers` on the main thread without calling `pthread_attr_init`,
        // making it runnable under Miri Stacked Borrows and Tree Borrows.
        unsafe {
            let ppi = ppi_ptr.cast::<AV1_PRIMARY>();
            let cm = cm_ptr.cast::<AV1_COMMON>();
            let td0 = td0_ptr.cast::<ThreadData>();
            let cm_err = cm_err_ptr.cast::<aom_internal_error_info>();
            (*ppi).error.setjmp = 1;
            (*cm).error = cm_err;

            av1_create_workers(ppi, 1);
            assert_eq!((*ppi).p_mt_info.num_workers, 1);

            let mut mt_info: MultiThreadInfo = mem::zeroed();
            mt_info.workers = (*ppi).p_mt_info.workers;
            mt_info.tile_thr_data = (*ppi).p_mt_info.tile_thr_data;
            mt_info.num_workers = 1;

            let d0 = mt_info.tile_thr_data;
            (*d0).td = td0;
            (*mt_info.workers).hook = Some(ok_hook);
            (*mt_info.workers).data1 = d0.cast();
            (*mt_info.workers).data2 = (&raw mut out).cast();
            launch_workers(&raw mut mt_info, 1);
            sync_enc_workers(&raw mut mt_info, cm, 1);
            assert_eq!(out, 42);
            assert_eq!((*td0).mb.e_mbd.error_info, cm_err);

            // Error propagation from worker 0 through `sync_enc_workers`.
            (*mt_info.workers).hook = Some(fail_hook);
            let caught = crate::jump::scope((&raw mut (*cm_err).jmp).cast(), || {
                (*cm_err).setjmp = 1;
                launch_workers(&raw mut mt_info, 1);
                sync_enc_workers(&raw mut mt_info, cm, 1);
                (*cm_err).setjmp = 0;
            });
            assert!(caught.is_none());
            assert_eq!((*cm_err).error_code, AOM_CODEC_MEM_ERROR);

            // Exercise `ensure_mutex_initialized`, `av1_tf_mt_dealloc`, and
            // `av1_cdef_mt_dealloc` (including idempotent second call).
            let mut tf_sync: AV1TemporalFilterSync = mem::zeroed();
            (*cm_err).setjmp = 1;
            ensure_mutex_initialized(&raw mut tf_sync.mutex_, cm_err, c"tf", 882);
            assert!(!tf_sync.mutex_.is_null());
            av1_tf_mt_dealloc(&raw mut tf_sync);
            assert!(tf_sync.mutex_.is_null());
            av1_tf_mt_dealloc(&raw mut tf_sync);

            let mut cdef_sync: AV1CdefSync = mem::zeroed();
            ensure_mutex_initialized(&raw mut cdef_sync.mutex_, cm_err, c"cdef", 890);
            assert!(!cdef_sync.mutex_.is_null());
            av1_cdef_mt_dealloc(&raw mut cdef_sync);
            assert!(cdef_sync.mutex_.is_null());
            av1_cdef_mt_dealloc(&raw mut cdef_sync);

            av1_terminate_workers(ppi);
            aom_free((*ppi).p_mt_info.tile_thr_data.cast());
            aom_free((*ppi).p_mt_info.workers.cast());
            drop(Box::from_raw(cm_err_ptr));
            drop(Box::from_raw(td0_ptr));
            drop(Box::from_raw(cm_ptr));
            drop(Box::from_raw(ppi_ptr));
        }
    }

    #[test]
    fn multithreaded_cond_broadcast_unblocks_lpf_waiters_on_row_mt_exit() {
        #[derive(Clone, Copy)]
        struct SendRowMt(*mut AV1EncRowMultiThreadInfo);
        // SAFETY: fields are synchronized via `mutex_` and `cond_`.
        unsafe impl Send for SendRowMt {}

        let info_ptr = Box::into_raw(Box::new(MaybeUninit::<AV1EncRowMultiThreadInfo>::zeroed()))
            .cast::<AV1EncRowMultiThreadInfo>();

        // SAFETY: single derived raw pointer `info_ptr` is shared across threads
        // strictly under `mutex_` and reclaimed after all waiters join.
        unsafe {
            let mut err: aom_internal_error_info = mem::zeroed();
            err.setjmp = 1;
            ensure_mutex_initialized(&raw mut (*info_ptr).mutex_, &raw mut err, c"m", 859);
            ensure_cond_initialized(&raw mut (*info_ptr).cond_, &raw mut err, c"c", 864);
            let cols_done = aom_malloc(2 * mem::size_of::<i32>()).cast::<i32>();
            assert!(!cols_done.is_null());
            fill_uninit_i32(cols_done, 2, 0);
            (*info_ptr).num_tile_cols_done = cols_done;
            (*info_ptr).row_mt_exit = false;

            let barrier = Arc::new(Barrier::new(3));
            let mut waiters = Vec::new();
            for _ in 0..2 {
                let ptr = SendRowMt(info_ptr);
                let bar = Arc::clone(&barrier);
                waiters.push(thread::spawn(move || {
                    let ptr = ptr;
                    let m = (*ptr.0).mutex_;
                    let c = (*ptr.0).cond_;
                    let done = (*ptr.0).num_tile_cols_done;
                    bar.wait();
                    sync_op(SyncOp::MutexLock(m));
                    while core::lpf_should_wait((*ptr.0).row_mt_exit, *done, *done.offset(1), 2) {
                        sync_op(SyncOp::CondWait(c, m));
                    }
                    let exited = (*ptr.0).row_mt_exit;
                    sync_op(SyncOp::MutexUnlock(m));
                    assert!(exited);
                }));
            }

            barrier.wait();
            let m = (*info_ptr).mutex_;
            let c = (*info_ptr).cond_;
            sync_op(SyncOp::MutexLock(m));
            (*info_ptr).row_mt_exit = true;
            sync_op(SyncOp::CondBroadcast(c));
            sync_op(SyncOp::MutexUnlock(m));

            for w in waiters {
                w.join().unwrap();
            }

            sync_op(SyncOp::CondDestroy(c));
            aom_free(c.cast());
            sync_op(SyncOp::MutexDestroy(m));
            aom_free(m.cast());
            aom_free(cols_done.cast());
            drop(Box::from_raw(info_ptr));
        }
    }

    #[test]
    fn accumulation_and_delta_lf_and_gf_group_reset_are_exact() {
        let mut dst_counts = FRAME_COUNTS {
            switchable_interp: [[1, 2, 3]; 16],
        };
        let src_counts = FRAME_COUNTS {
            switchable_interp: [[10, 20, 30]; 16],
        };
        // SAFETY: `dst_counts` and `src_counts` are valid, disjoint `FRAME_COUNTS`.
        unsafe {
            av1_accumulate_frame_counts(&raw mut dst_counts, &raw const src_counts);
        }
        assert_eq!(dst_counts.switchable_interp[0], [11, 22, 33]);
        assert_eq!(dst_counts.switchable_interp[15], [11, 22, 33]);

        // SAFETY: zeroed `RD_COUNTS` and `GF_GROUP` are valid POD structs.
        let mut dst_rd: RD_COUNTS = unsafe { mem::zeroed() };
        let mut src_rd: RD_COUNTS = unsafe { mem::zeroed() };
        dst_rd.compound_ref_used_flag = 1;
        src_rd.skip_mode_used_flag = 1;
        src_rd.tx_type_used[2][3] = 7;
        src_rd.obmc_used[4][1] = 5;
        src_rd.warped_used[1] = 9;
        src_rd.seg_tmp_pred_cost = [11, 13];
        src_rd.newmv_or_intra_blocks = 42;
        core::accumulate_rd_opt(&mut dst_rd, &src_rd);
        assert_eq!(dst_rd.compound_ref_used_flag, 1);
        assert_eq!(dst_rd.skip_mode_used_flag, 1);
        assert_eq!(dst_rd.tx_type_used[2][3], 7);
        assert_eq!(dst_rd.obmc_used[4][1], 5);
        assert_eq!(dst_rd.warped_used[1], 9);
        assert_eq!(dst_rd.seg_tmp_pred_cost, [11, 13]);
        assert_eq!(dst_rd.newmv_or_intra_blocks, 42);

        let mut gf: GF_GROUP = unsafe { mem::zeroed() };
        gf.size = 5;
        gf.frame_parallel_level[2..5].fill(1);
        gf.is_frame_non_ref[2..5].fill(true);
        gf.src_offset[2..5].fill(7);
        core::reset_gf_group_for_single_context(&mut gf, 2);
        assert_eq!(&gf.frame_parallel_level[2..5], &[0, 0, 0]);
        assert_eq!(&gf.is_frame_non_ref[2..5], &[false, false, false]);
        assert_eq!(&gf.src_offset[2..5], &[0, 0, 0]);
        assert_eq!(&gf.skip_frame_as_ref[2..5], &[INVALID_IDX; 3]);
        assert_eq!(gf.skip_frame_refresh[3], [INVALID_IDX; 8]);
    }

    #[test]
    fn multithreaded_gm_ref_buf_raw_projection_has_no_aliasing_race() {
        #[derive(Clone, Copy)]
        struct SendGmState(*mut GlobalMotionInfo, *mut AV1GlobalMotionSync);
        // SAFETY: `GlobalMotionSync` serializes job-queue mutations via
        // `mutex_`; `GlobalMotionInfo.ref_buf` is read-only across workers and
        // accessed strictly through raw-pointer projections without `&mut`.
        unsafe impl Send for SendGmState {}

        let gm_info_ptr = Box::into_raw(Box::new(MaybeUninit::<GlobalMotionInfo>::zeroed()))
            .cast::<GlobalMotionInfo>();
        let gm_sync_ptr = Box::into_raw(Box::new(MaybeUninit::<AV1GlobalMotionSync>::zeroed()))
            .cast::<AV1GlobalMotionSync>();
        let mut dummy_bufs: [YV12_BUFFER_CONFIG; 8] =
            // SAFETY: zeroed `YV12_BUFFER_CONFIG` is a valid POD struct.
            unsafe { mem::zeroed() };
        let dummy_base = dummy_bufs.as_mut_ptr();

        // SAFETY: single derived raw pointers own both heap structs and
        // `dummy_bufs` outlives both spawned threads.
        unsafe {
            let mut err: aom_internal_error_info = mem::zeroed();
            err.setjmp = 1;
            ensure_mutex_initialized(&raw mut (*gm_sync_ptr).mutex_, &raw mut err, c"gm", 874);
            (*gm_sync_ptr).job_info = core::default_gm_job_info();
            (*gm_sync_ptr).gm_mt_exit = false;
            core::assign_thread_to_dir(&mut (*gm_sync_ptr).job_info.thread_id_to_dir, 2);

            for idx in 0..8usize {
                (*dummy_base.add(idx)).c2rust_unnamed.c2rust_unnamed.y_width =
                    (idx as i32 + 1) * 16;
                (*(&raw mut (*gm_info_ptr).ref_buf)
                    .cast::<*mut YV12_BUFFER_CONFIG>()
                    .add(idx)) = dummy_base.add(idx);
            }
            (*gm_info_ptr).num_ref_frames = [3, 3];
            for k in 0..3usize {
                (*gm_info_ptr).reference_frames[0][k].frame = (k + 1) as MV_REFERENCE_FRAME;
                (*gm_info_ptr).reference_frames[1][k].frame = (k + 4) as MV_REFERENCE_FRAME;
            }

            let visited = Arc::new(AtomicI32::new(0));
            let barrier = Arc::new(Barrier::new(2));
            let mut handles = Vec::new();
            for tid in 0..2i32 {
                let state = SendGmState(gm_info_ptr, gm_sync_ptr);
                let vis = Arc::clone(&visited);
                let bar = Arc::clone(&barrier);
                handles.push(thread::spawn(move || {
                    let state = state;
                    let gm_info = state.0;
                    let gm_sync = state.1;
                    let job_info = &raw mut (*gm_sync).job_info;
                    let mutex = (*gm_sync).mutex_;
                    let mut cur_dir = i32::from((*job_info).thread_id_to_dir[tid as usize]);
                    let num_ref_frames = (*gm_info).num_ref_frames;
                    let ref_frames = (*gm_info).reference_frames;
                    bar.wait();
                    loop {
                        sync_op(SyncOp::MutexLock(mutex));
                        let mut next_frame = (*job_info).next_frame_to_process;
                        let early_exit = (*job_info).early_exit;
                        let job = core::gm_select_next_job(
                            (*gm_sync).gm_mt_exit,
                            &num_ref_frames,
                            &ref_frames,
                            &mut next_frame,
                            &early_exit,
                            false,
                            &mut cur_dir,
                        );
                        (*job_info).next_frame_to_process = next_frame;
                        sync_op(SyncOp::MutexUnlock(mutex));
                        let Some(ref_buf_idx) = job else {
                            break;
                        };
                        // Mirrors `gm_mt_worker_hook`: extract `ref_buf` base
                        // via `&raw mut` outside `mutex` with no `&mut` autoref.
                        let ref_buf_base =
                            (&raw mut (*gm_info).ref_buf).cast::<*mut YV12_BUFFER_CONFIG>();
                        let yv12 = *ref_buf_base.offset(ref_buf_idx as isize);
                        assert_eq!(
                            (*yv12).c2rust_unnamed.c2rust_unnamed.y_width,
                            (ref_buf_idx + 1) * 16
                        );
                        vis.fetch_or(1 << ref_buf_idx, Ordering::AcqRel);
                    }
                }));
            }
            for h in handles {
                h.join().unwrap();
            }
            // All 6 reference frames (indices 1..=6) must be visited exactly once.
            assert_eq!(visited.load(Ordering::Acquire), 0b0111_1110);

            let m = (*gm_sync_ptr).mutex_;
            sync_op(SyncOp::MutexDestroy(m));
            aom_free(m.cast());
            drop(Box::from_raw(gm_sync_ptr));
            drop(Box::from_raw(gm_info_ptr));
        }
    }

    #[test]
    #[cfg(not(miri))]
    fn multithreaded_encode_1_2_4_8_threads_row_tile_filters_intrabc() {
        use crate::{
            EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame, Packet, PixelFormat,
            RateControlMode, Usage,
        };

        let w = 256u32;
        let h = 256u32;
        let mut y = vec![0u8; (w * h) as usize];
        for row in 0..h as usize {
            for col in 0..w as usize {
                // Mix smooth gradient with repeating blocks so IntraBC, CDEF,
                // loop restoration, and loop filter all engage.
                let block = ((row / 16) ^ (col / 16)) & 3;
                y[row * w as usize + col] = (24 + ((row * 3 + col * 5 + block * 29) & 0xbf)) as u8;
            }
        }
        let u = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let v = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let frame = Frame::from_u8(
            w,
            h,
            PixelFormat::I420,
            [&y, &u, &v],
            [w as usize, (w / 2) as usize, (w / 2) as usize],
        )
        .unwrap();

        let encode_case = |threads: u32, row_mt: bool, intrabc: bool| -> Vec<u8> {
            let mut cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
            cfg.set_size(w, h)
                .set_threads(threads)
                .set_limit(1)
                .set_lag_in_frames(0)
                .set_end_usage(RateControlMode::Q);
            let mut enc = Encoder::open(&cfg).unwrap();
            enc.set_control(EncoderControl::CpuUsed(8)).unwrap();
            enc.set_control(EncoderControl::CqLevel(32)).unwrap();
            enc.set_control(EncoderControl::TileColumns(1)).unwrap();
            enc.set_control(EncoderControl::TileRows(1)).unwrap();
            enc.set_control(EncoderControl::RowMt(row_mt)).unwrap();
            enc.set_control(EncoderControl::EnableCdef(true)).unwrap();
            enc.set_control(EncoderControl::EnableRestoration(true))
                .unwrap();
            if intrabc {
                enc.set_option("tune-content", "screen").unwrap();
                enc.set_option("enable-intrabc", "1").unwrap();
                enc.set_control(EncoderControl::EnableCdef(false)).unwrap();
                enc.set_control(EncoderControl::EnableRestoration(false))
                    .unwrap();
            }
            let mut out = Vec::new();
            {
                let mut pkts = enc.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
                while let Some(pkt) = pkts.next_packet() {
                    if let Packet::Frame(fp) = pkt {
                        out.extend_from_slice(fp.data);
                    }
                }
            }
            {
                let mut pkts = enc.flush(-1, 0, EncodeFlags::NONE).unwrap();
                while let Some(pkt) = pkts.next_packet() {
                    if let Packet::Frame(fp) = pkt {
                        out.extend_from_slice(fp.data);
                    }
                }
            }
            assert!(!out.is_empty());
            out
        };

        for (label, row_mt, intrabc) in [
            ("row-mt+cdef+lr+lpf", true, false),
            ("tile-mt+cdef+lr+lpf", false, false),
            ("row-mt+intrabc", true, true),
        ] {
            let baseline_1t = encode_case(1, row_mt, intrabc);
            let mut baseline_mt: Option<Vec<u8>> = None;
            for threads in [1u32, 2, 4, 8] {
                let run_a = encode_case(threads, row_mt, intrabc);
                let run_b = encode_case(threads, row_mt, intrabc);
                assert_eq!(
                    run_a, run_b,
                    "{label} threads={threads} was not deterministic across repeated runs"
                );
                if !row_mt {
                    assert_eq!(
                        run_a, baseline_1t,
                        "{label} threads={threads} diverged from 1-thread output"
                    );
                } else if threads >= 2 {
                    match &baseline_mt {
                        Some(expected) => assert_eq!(
                            &run_a, expected,
                            "{label} threads={threads} diverged from 2-thread row-MT output"
                        ),
                        None => baseline_mt = Some(run_a),
                    }
                }
            }
        }
    }

    #[test]
    fn raw_ethread_and_worker_host_bounds_and_concurrent_gm_are_sound() {
        use super::core::{EthreadHost, WorkerHost};

        #[derive(Clone, Copy)]
        struct SendPtr<T>(*mut T);
        // SAFETY: test coordinates access across threads via OS mutexes and
        // disjoint per-worker `EncWorkerData` slots.
        unsafe impl<T> Send for SendPtr<T> {}
        unsafe impl<T> Sync for SendPtr<T> {}

        let cpi_raw = Box::into_raw(Box::new(MaybeUninit::<AV1_COMP>::zeroed())).cast::<AV1_COMP>();
        let tiles_raw = Box::into_raw(Box::new(MaybeUninit::<[TileDataEnc; 2]>::zeroed()))
            .cast::<TileDataEnc>();
        let mut th0 = unsafe { MaybeUninit::<EncWorkerData>::zeroed().assume_init() };
        let mut th1 = unsafe { MaybeUninit::<EncWorkerData>::zeroed().assume_init() };
        let td0 = Box::into_raw(Box::new(MaybeUninit::<ThreadData>::zeroed())).cast::<ThreadData>();
        let td1 = Box::into_raw(Box::new(MaybeUninit::<ThreadData>::zeroed())).cast::<ThreadData>();
        let mut err: aom_internal_error_info = unsafe { mem::zeroed() };
        err.setjmp = 1;

        // SAFETY: all heap/stack structs outlive the scoped worker threads and
        // are torn down only after all threads join.
        unsafe {
            (*cpi_raw).common.error = &raw mut err;
            (*cpi_raw).tile_data = tiles_raw;
            (*cpi_raw).allocated_tiles = 2;
            (*cpi_raw).mt_info.num_workers = 2;
            // Exercise production `EnsurePrim` for `GmMutex` and `CdefMutex`.
            let mut host = raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Cpi(cpi_raw));
            host.op(core::EthreadOp::EnsurePrim(
                core::SyncPrimSlot::GmMutex,
                c"Failed to allocate gm mutex",
                874,
            ));
            host.op(core::EthreadOp::EnsurePrim(
                core::SyncPrimSlot::CdefMutex,
                c"Failed to allocate cdef mutex",
                875,
            ));
            (*cpi_raw).mt_info.gm_sync.job_info = core::default_gm_job_info();
            (*cpi_raw).mt_info.gm_sync.gm_mt_exit = false;
            core::assign_thread_to_dir(
                &mut (*cpi_raw).mt_info.gm_sync.job_info.thread_id_to_dir,
                2,
            );
            (*cpi_raw).gm_info.num_ref_frames = [2, 2];
            for k in 0..2usize {
                (*cpi_raw).gm_info.reference_frames[0][k].frame = (k + 1) as MV_REFERENCE_FRAME;
                (*cpi_raw).gm_info.reference_frames[1][k].frame = (k + 3) as MV_REFERENCE_FRAME;
            }

            // Rule A probes on `RawEthreadHost`:
            // 1. OOB tile/worker indices panic.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.op(core::EthreadOp::FreeTileRowCtx(2));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.op(core::EthreadOp::DeallocWorkerMb(2, 3));
            }))
            .is_err());
            // 2. Host mode mismatch: `QueryCreateWorkers` on `Sync` host panics.
            let mut rs_probe = core::default_row_mt_sync();
            let mut sync_host = raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Sync(
                &raw mut rs_probe,
                ptr::null_mut(),
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                sync_host.op(core::EthreadOp::QueryCreateWorkers);
            }))
            .is_err());
            // 3. `AllocSyncStep` init-after-free, mismatched cond cap, and `CommitSyncHeader` rows mismatch.
            assert!(matches!(
                sync_host.op(core::EthreadOp::AllocSyncStep {
                    target: core::SyncTarget::RowSync,
                    kind: 0,
                    idx_or_rows: 2,
                }),
                core::EthreadOut::Bool(true)
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                sync_host.op(core::EthreadOp::AllocSyncStep {
                    target: core::SyncTarget::RowSync,
                    kind: 4,
                    idx_or_rows: 1,
                });
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                sync_host.op(core::EthreadOp::CommitSyncHeader {
                    target: core::SyncTarget::RowSync,
                    rows: 9,
                });
            }))
            .is_err());
            sync_host.op(core::EthreadOp::AllocSyncStep {
                target: core::SyncTarget::RowSync,
                kind: 3,
                idx_or_rows: 0,
            });
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                sync_host.op(core::EthreadOp::AllocSyncStep {
                    target: core::SyncTarget::RowSync,
                    kind: 1,
                    idx_or_rows: 0,
                });
            }))
            .is_err());
            // 4. `InitRowMtRun` / `InitRowMtTile` / `InitFpRowMtTile` OOB lengths panic.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.op(core::EthreadOp::InitRowMtRun(1, 1, 1));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.op(core::EthreadOp::InitRowMtTile(0, 0, 1));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.op(core::EthreadOp::InitFpRowMtTile(0, 1));
            }))
            .is_err());
            // 5. `LaunchWorker` before bind panics.
            let mut unbound_w = [MaybeUninit::<AVxWorker>::zeroed().assume_init(); 2];
            (*cpi_raw).mt_info.workers = unbound_w.as_mut_ptr();
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.op(core::EthreadOp::LaunchWorker(0));
            }))
            .is_err());

            // Rule A + Rule B on `RawWorkerHost`: OOB tile, null scratch, null arg2, TfRestore order.
            th0.cpi = cpi_raw;
            th0.td = td0;
            th0.thread_id = 0;
            th1.cpi = cpi_raw;
            th1.td = td1;
            th1.thread_id = 1;
            let th0_ptr = (&raw mut th0).cast::<c_void>();
            let th1_ptr = (&raw mut th1).cast::<c_void>();
            let mut wh_oob =
                raw_host::RawWorkerHost::new(th0_ptr, ptr::null_mut(), ptr::null_mut());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                wh_oob.wop(core::WorkerOp::RunTileEnc(2, 0, 0));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                wh_oob.wop(core::WorkerOp::WienerRunRow(0));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                wh_oob.wop(core::WorkerOp::CdefNextJob);
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                wh_oob.wop(core::WorkerOp::TfRestore);
            }))
            .is_err());

            // Blocking #2 regression: `av1_cdef_mse_calc_frame_mt` with 2 workers
            // under Miri (Stacked Borrows & Tree Borrows) — verifies `BindCdefWorker`
            // derives `cdef_sync` via `&raw mut`, never `&mut *cpi` (so binding worker 0
            // never invalidates worker 1's `data2`), and runs both bound hooks concurrently.
            let wi = aom_get_worker_interface();
            let mut cdef_workers = [MaybeUninit::<AVxWorker>::zeroed().assume_init(); 2];
            let mut cdef_thr = [th0, th1];
            let mut cdef_mbmi = MaybeUninit::<MB_MODE_INFO>::zeroed().assume_init();
            cdef_mbmi.skip_txfm = 1;
            let mut cdef_grid = [&raw mut cdef_mbmi; 16];
            (*cpi_raw).common.mi_params.mi_rows = 4;
            (*cpi_raw).common.mi_params.mi_cols = 4;
            (*cpi_raw).common.mi_params.mi_stride = 4;
            (*cpi_raw).common.mi_params.mi_grid_base = cdef_grid.as_mut_ptr();
            let mut cdef_ctx = MaybeUninit::<CdefSearchCtx>::zeroed().assume_init();
            cdef_ctx.nvfb = 1;
            cdef_ctx.nhfb = 1;
            cdef_ctx.mi_params = &raw mut (*cpi_raw).common.mi_params;
            ((*wi).init.expect("non-null"))(cdef_workers.as_mut_ptr());
            ((*wi).init.expect("non-null"))(cdef_workers.as_mut_ptr().add(1));
            #[cfg(not(miri))]
            {
                assert_ne!(
                    ((*wi).reset.expect("non-null"))(cdef_workers.as_mut_ptr().add(1)),
                    0
                );
                ((*wi).sync.expect("non-null"))(cdef_workers.as_mut_ptr().add(1));
            }
            (*cpi_raw).mt_info.workers = cdef_workers.as_mut_ptr();
            (*cpi_raw).mt_info.tile_thr_data = cdef_thr.as_mut_ptr();
            (*cpi_raw).mt_info.num_workers = 2;
            (*cpi_raw).mt_info.num_mod_workers[MOD_CDEF_SEARCH as usize] = 2;
            (*cpi_raw).cdef_search_ctx = &raw mut cdef_ctx;
            av1_cdef_mse_calc_frame_mt(cpi_raw);
            // Also execute both bound CDEF worker hooks concurrently via `std::thread::scope`
            // so Miri checks cross-thread provenance of `w[1].data2` vs `w[0].data2`.
            let cw0 = (
                cdef_workers[0].hook.expect("bound cdef hook 0"),
                SendPtr(cdef_workers[0].data1),
                SendPtr(cdef_workers[0].data2),
            );
            let cw1 = (
                cdef_workers[1].hook.expect("bound cdef hook 1"),
                SendPtr(cdef_workers[1].data1),
                SendPtr(cdef_workers[1].data2),
            );
            std::thread::scope(|s| {
                s.spawn(move || {
                    let (hook, a1, a2) = cw0;
                    assert_eq!(hook(a1.0, a2.0), 1);
                });
                s.spawn(move || {
                    let (hook, a1, a2) = cw1;
                    assert_eq!(hook(a1.0, a2.0), 1);
                });
            });
            ((*wi).end.expect("non-null"))(cdef_workers.as_mut_ptr());
            ((*wi).end.expect("non-null"))(cdef_workers.as_mut_ptr().add(1));

            let seen = Arc::new(AtomicI32::new(0));
            let p0 = SendPtr(th0_ptr);
            let p1 = SendPtr(th1_ptr);
            std::thread::scope(|s| {
                for ptr_w in [p0, p1] {
                    let seen = Arc::clone(&seen);
                    s.spawn(move || {
                        let ptr_w = ptr_w;
                        let mut wh =
                            raw_host::RawWorkerHost::new(ptr_w.0, ptr::null_mut(), ptr::null_mut());
                        let core::WorkerOut::GmInit { mut cur_dir, prune } =
                            wh.wop(core::WorkerOp::QueryGmInit)
                        else {
                            unreachable!()
                        };
                        loop {
                            let core::WorkerOut::GmJob(job, next_dir) =
                                wh.wop(core::WorkerOp::GmNextJob { cur_dir, prune })
                            else {
                                unreachable!()
                            };
                            cur_dir = next_dir;
                            let Some(idx) = job else { break };
                            seen.fetch_or(1 << idx, Ordering::AcqRel);
                        }
                    });
                }
            });
            assert_eq!(seen.load(Ordering::Acquire), 0b0001_1110);

            av1_cdef_mt_dealloc(&raw mut (*cpi_raw).mt_info.cdef_sync);
            let m = (*cpi_raw).mt_info.gm_sync.mutex_;
            sync_op(SyncOp::MutexDestroy(m));
            aom_free(m.cast());
            (*cpi_raw).mt_info.gm_sync.mutex_ = ptr::null_mut();
            drop(Box::from_raw(td1.cast::<MaybeUninit<ThreadData>>()));
            drop(Box::from_raw(td0.cast::<MaybeUninit<ThreadData>>()));
            drop(Box::from_raw(
                tiles_raw.cast::<MaybeUninit<[TileDataEnc; 2]>>(),
            ));
            drop(Box::from_raw(cpi_raw.cast::<MaybeUninit<AV1_COMP>>()));
        }
    }

    #[test]
    fn raw_ethread_centralized_rule_a_guards_miri_safe() {
        use super::core::{EthreadHost, WorkerHost};

        let cpi_raw = Box::into_raw(Box::new(MaybeUninit::<AV1_COMP>::zeroed())).cast::<AV1_COMP>();
        let ppi_raw =
            Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed())).cast::<AV1_PRIMARY>();
        let mut th = unsafe { MaybeUninit::<EncWorkerData>::zeroed().assume_init() };
        let td = Box::into_raw(Box::new(MaybeUninit::<ThreadData>::zeroed())).cast::<ThreadData>();
        let tile =
            Box::into_raw(Box::new(MaybeUninit::<TileDataEnc>::zeroed())).cast::<TileDataEnc>();
        let mut seq = unsafe { MaybeUninit::<SequenceHeader>::zeroed().assume_init() };
        let mut cdef_sync = unsafe { MaybeUninit::<AV1CdefSync>::zeroed().assume_init() };
        let mut cdef_ctx = unsafe { MaybeUninit::<CdefSearchCtx>::zeroed().assume_init() };
        let mut rs = core::default_row_mt_sync();

        // SAFETY: all allocations are owned by this test and freed before return.
        unsafe {
            (*ppi_raw).error.setjmp = 1;
            (*cpi_raw).common.seq_params = &raw mut seq;
            (*cpi_raw).tile_data = tile;
            (*cpi_raw).allocated_tiles = 1;
            cdef_ctx.mi_params = &raw mut (*cpi_raw).common.mi_params;
            (*cpi_raw).cdef_search_ctx = &raw mut cdef_ctx;

            // 1. Central `ppi` null checks on a `Cpi`-only host.
            let mut cpi_host =
                raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Cpi(cpi_raw));
            for op in [
                core::EthreadOp::TerminateWorker(0),
                core::EthreadOp::InitParallelFrameCtx,
                core::EthreadOp::SyncFpmtWorker(0),
                core::EthreadOp::DecRefCountsFpmt(0),
                core::EthreadOp::QueryInitTileThrData,
                core::EthreadOp::QueryComputeFpCtx,
                core::EthreadOp::LaunchFpmtWorker(0),
                core::EthreadOp::CopyErrToPpi(core::ScopeTarget::FpmtFrame(0)),
            ] {
                assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    cpi_host.op(op);
                }))
                .is_err());
            }
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cpi_host.with_scope(core::ScopeTarget::FpmtFrame(0), &mut |_| {});
            }))
            .is_err());

            // 2. Central `cpi` null checks on a `Ppi`-only host.
            let mut ppi_host = raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Ppi(
                ppi_raw,
                ptr::null(),
                ptr::null_mut(),
            ));
            for op in [
                core::EthreadOp::CopyErrToPpi(core::ScopeTarget::CpiCm),
                core::EthreadOp::QueryInitMtSync,
                core::EthreadOp::QueryTplMt,
            ] {
                assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    ppi_host.op(op);
                }))
                .is_err());
            }
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.with_scope(core::ScopeTarget::CpiCm, &mut |_| {});
            }))
            .is_err());

            // 3. `LaunchFpmtWorker` rejects null `p_workers[0]` on `Ppi` host.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::LaunchFpmtWorker(0));
            }))
            .is_err());

            // 4. Separate `tile_thr_data_cap` check in `InitResetSyncWorker(1)`.
            ppi_host.op(core::EthreadOp::AllocInto(
                core::AllocSlot::Workers(2),
                c"workers",
                1,
                c"test",
            ));
            ppi_host.op(core::EthreadOp::AllocInto(
                core::AllocSlot::TileThrData(1),
                c"tile_thr",
                1,
                c"test",
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::InitResetSyncWorker(1));
            }))
            .is_err());
            // Repeated `InitResetSyncWorker(0)` must reject duplicate init / cap overflow;
            // `AllocInto(Workers(_))` must reject reallocation while workers are live;
            // `TerminateWorker` must reject uninitialized or already-terminated workers.
            assert!(matches!(
                ppi_host.op(core::EthreadOp::InitResetSyncWorker(0)),
                core::EthreadOut::Bool(true)
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::InitResetSyncWorker(0));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::AllocInto(
                    core::AllocSlot::Workers(2),
                    c"workers",
                    1,
                    c"test",
                ));
            }))
            .is_err());
            ppi_host.op(core::EthreadOp::TerminateWorker(0));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::TerminateWorker(0));
            }))
            .is_err());
            // Round 5 probes #2 & #3:
            // - `AllocInto(Workers(_))` and `AllocInto(TileThrData(_))` reject `num_workers != 0`
            //   even after `TerminateWorker(0)` cleared `workers_inited[0]`.
            // - `AllocInto(Workers(0))` sets `workers_cap = Some(0)` (known 0, NOT unknown),
            //   so `TerminateWorker(0)` rejects `i >= 0` even if `num_workers` is non-zero.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::AllocInto(
                    core::AllocSlot::Workers(0),
                    c"workers",
                    1,
                    c"test",
                ));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::AllocInto(
                    core::AllocSlot::TileThrData(0),
                    c"tile_thr",
                    1,
                    c"test",
                ));
            }))
            .is_err());
            (*ppi_raw).p_mt_info.num_workers = 0;
            aom_free((*ppi_raw).p_mt_info.tile_thr_data.cast());
            aom_free((*ppi_raw).p_mt_info.workers.cast());
            (*ppi_raw).p_mt_info.tile_thr_data = ptr::null_mut();
            (*ppi_raw).p_mt_info.workers = ptr::null_mut();
            ppi_host.op(core::EthreadOp::AllocInto(
                core::AllocSlot::Workers(0),
                c"workers",
                1,
                c"test",
            ));
            let zero_w = (*ppi_raw).p_mt_info.workers;
            let mut sentinel_w = MaybeUninit::<AVxWorker>::zeroed().assume_init();
            (*ppi_raw).p_mt_info.workers = &raw mut sentinel_w;
            (*ppi_raw).p_mt_info.num_workers = 1;
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::TerminateWorker(0));
            }))
            .is_err());
            (*ppi_raw).p_mt_info.num_workers = 0;
            (*ppi_raw).p_mt_info.workers = ptr::null_mut();
            aom_free(zero_w.cast());

            // 4c. `FinishRowMtAlloc` rejects `sb_rows > num_tile_cols_done_cap`,
            //     Round 5 probe #1: `AllocInto(NumTileColsDone(_))` rejects `allocated_sb_rows != 0`
            //     and `InitRowMtRun` rejects `allocated_sb_rows > num_tile_cols_done_cap`,
            //     `InitRowMtTile` (`CpiHelpers(9)`) rejects null chroma `entropy[1..3]` when `num_planes > 1`,
            //     and `PreparePackBsPlan { num_workers: 0 }` -> `CompactAndAccumPackBs { num_workers: 1 }` panics.
            let mut cpi_err = MaybeUninit::<aom_internal_error_info>::zeroed().assume_init();
            cpi_err.setjmp = 1;
            (*cpi_raw).common.error = &raw mut cpi_err;
            cpi_host.op(core::EthreadOp::AllocInto(
                core::AllocSlot::NumTileColsDone(1),
                c"num_tile_cols_done",
                1,
                c"test",
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cpi_host.op(core::EthreadOp::FinishRowMtAlloc(0, 0, 64));
            }))
            .is_err());
            // Re-allocating `NumTileColsDone` while `allocated_sb_rows != 0` panics, and
            // `InitRowMtRun` rejects `allocated_sb_rows > num_tile_cols_done_cap`.
            (*cpi_raw).mt_info.enc_row_mt.allocated_sb_rows = 64;
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cpi_host.op(core::EthreadOp::AllocInto(
                    core::AllocSlot::NumTileColsDone(1),
                    c"num_tile_cols_done",
                    1,
                    c"test",
                ));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cpi_host.op(core::EthreadOp::InitRowMtRun(1, 1, 64));
            }))
            .is_err());
            cpi_host.op(core::EthreadOp::FinishRowMtDealloc);

            // Non-monochrome (`monochrome == 0`, so `num_planes == 3`) with only `entropy[0]` set:
            let mut ent_row: [ENTROPY_CONTEXT; 4] = [0; 4];
            let mut ent_ptrs = [ent_row.as_mut_ptr()];
            let mut part_row: [PARTITION_CONTEXT; 4] = [0; 4];
            let mut part_ptrs = [part_row.as_mut_ptr()];
            let mut txfm_row: [TXFM_CONTEXT; 4] = [0; 4];
            let mut txfm_ptrs = [txfm_row.as_mut_ptr()];
            (*cpi_raw).common.above_contexts.num_tile_rows = 1;
            (*cpi_raw).common.above_contexts.entropy[0] = ent_ptrs.as_mut_ptr();
            (*cpi_raw).common.above_contexts.entropy[1] = ptr::null_mut();
            (*cpi_raw).common.above_contexts.entropy[2] = ptr::null_mut();
            (*cpi_raw).common.above_contexts.partition = part_ptrs.as_mut_ptr();
            (*cpi_raw).common.above_contexts.txfm = txfm_ptrs.as_mut_ptr();
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cpi_host.op(core::EthreadOp::InitRowMtTile(0, 0, 0));
            }))
            .is_err());
            (*cpi_raw).common.above_contexts.num_tile_rows = 0;

            // `PreparePackBsPlan { num_workers: 0 }` followed by `CompactAndAccumPackBs { num_workers: 1 }` panics.
            let mut pack_params = [MaybeUninit::<PackBSParams>::zeroed().assume_init(); 1];
            let mut pack_dst = [0u8; 128];
            let pack_fh = MaybeUninit::<FrameHeaderInfo>::zeroed().assume_init();
            let mut pack_wb = MaybeUninit::<aom_write_bit_buffer>::zeroed().assume_init();
            let mut pack_total = 0u32;
            let mut pack_largest = 0i32;
            let mut pack_max = 0u32;
            let mut pack_obu = 0u32;
            let pack_dst_ptr = pack_dst.as_mut_ptr();
            let mut pack_tds = pack_dst_ptr;
            (*cpi_raw).ppi = ppi_raw;
            (*cpi_raw).num_tg = 2;
            (*cpi_raw).common.mi_params.mi_rows = 4;
            (*cpi_raw).common.mi_params.mi_cols = 4;
            (*cpi_raw).common.tiles.rows = 1;
            (*cpi_raw).common.tiles.cols = 1;
            (*tile).tile_info = TileInfo {
                mi_row_start: 0,
                mi_row_end: 4,
                mi_col_start: 0,
                mi_col_end: 4,
                tile_row: 0,
                tile_col: 0,
            };
            pack_params[0].total_size = &raw mut pack_total;
            let pack_ctx = raw_host::PackBsCtx::new(
                pack_params.as_mut_ptr(),
                pack_dst_ptr,
                pack_dst.len(),
                &raw const pack_fh,
                &raw mut pack_wb,
                &raw mut pack_total,
                &raw mut pack_largest,
                &raw mut pack_max,
                &raw mut pack_obu,
                &raw mut pack_tds,
            );
            let mut pack_host =
                raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::PackBs(cpi_raw, pack_ctx));
            let dst_size = pack_dst.len();
            // The groups after the first one have no tiles.
            for num_tg in [3, 1] {
                pack_host.op(core::EthreadOp::PreparePackBsPlan {
                    num_tiles: 1,
                    num_tg,
                    dst_size,
                    obu_extn_header: 0,
                    num_workers: 0,
                });
            }
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                pack_host.op(core::EthreadOp::CompactAndAccumPackBs {
                    num_tiles: 1,
                    num_workers: 1,
                });
            }))
            .is_err());

            // 4b. `InitParallelFrameCtx` null `first_cpi_data`, `DecRefCountsFpmt` null `buffer_pool`,
            //     `PrepareFpmtFrame` zero / i32::MAX overflow, `RestoreFpmtFrame` before prepare,
            //     `CompactAndAccumPackBs` before plan, and `InitRowMtTile` OOB tile_row.
            (*ppi_raw).cpi = cpi_raw;
            (*ppi_raw).num_fp_contexts = 1;
            (*ppi_raw).parallel_cpi[0] = cpi_raw;
            (*ppi_raw).p_mt_info.num_workers = 2;
            let mut dummy_w = [MaybeUninit::<AVxWorker>::zeroed().assume_init(); 2];
            let mut dummy_th = [MaybeUninit::<EncWorkerData>::zeroed().assume_init(); 2];
            (*ppi_raw).p_mt_info.workers = dummy_w.as_mut_ptr();
            (*ppi_raw).p_mt_info.tile_thr_data = dummy_th.as_mut_ptr();
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::InitParallelFrameCtx);
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::DecRefCountsFpmt(0));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::PrepareFpmtFrame {
                    frame_idx: 0,
                    worker_off: 0,
                    workers_for_frame: 0,
                    hook: core::HookKind::Fpmt,
                });
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::PrepareFpmtFrame {
                    frame_idx: 0,
                    worker_off: 1,
                    workers_for_frame: i32::MAX,
                    hook: core::HookKind::Fpmt,
                });
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ppi_host.op(core::EthreadOp::RestoreFpmtFrame {
                    frame_idx: 0,
                    worker_off: 0,
                });
            }))
            .is_err());
            (*ppi_raw).p_mt_info.workers = ptr::null_mut();
            (*ppi_raw).p_mt_info.tile_thr_data = ptr::null_mut();
            (*ppi_raw).p_mt_info.num_workers = 0;
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cpi_host.op(core::EthreadOp::CompactAndAccumPackBs {
                    num_tiles: 1,
                    num_workers: 1,
                });
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cpi_host.op(core::EthreadOp::InitRowMtTile(0, 0, 0));
            }))
            .is_err());

            // 5. Per-target sync init tracking: switching from `RowSync` to `TplSync` does NOT
            //    corrupt `RowSync`'s tracking, and uninitialized arrays reject commit & destroy.
            let rs_ptr = &raw mut rs;
            let mut ts = core::default_tpl_mt_sync();
            let ts_ptr = &raw mut ts;
            let mut sync_host =
                raw_host::RawEthreadHost::new(raw_host::RawEthreadInit::Sync(rs_ptr, ts_ptr));
            assert!(matches!(
                sync_host.op(core::EthreadOp::AllocSyncStep {
                    target: core::SyncTarget::RowSync,
                    kind: 0,
                    idx_or_rows: 2,
                }),
                core::EthreadOut::Bool(true)
            ));
            assert!(matches!(
                sync_host.op(core::EthreadOp::AllocSyncStep {
                    target: core::SyncTarget::RowSync,
                    kind: 4,
                    idx_or_rows: 2,
                }),
                core::EthreadOut::Bool(true)
            ));
            assert!(matches!(
                sync_host.op(core::EthreadOp::AllocSyncStep {
                    target: core::SyncTarget::RowSync,
                    kind: 8,
                    idx_or_rows: 2,
                }),
                core::EthreadOut::Bool(true)
            ));
            // Touch a second target (`TplSync`) and verify `RowSync` tracking remains enforced.
            assert!(matches!(
                sync_host.op(core::EthreadOp::AllocSyncStep {
                    target: core::SyncTarget::TplSync,
                    kind: 0,
                    idx_or_rows: 1,
                }),
                core::EthreadOut::Bool(true)
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                sync_host.op(core::EthreadOp::CommitSyncHeader {
                    target: core::SyncTarget::RowSync,
                    rows: 2,
                });
            }))
            .is_err());
            (*rs_ptr).rows = 2;
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                sync_host.op(core::EthreadOp::DestroySyncArrays(
                    core::SyncTarget::RowSync,
                ));
            }))
            .is_err());
            // Clean up both uninitialized sync targets without destroying uninit mutexes/conds.
            sync_host.op(core::EthreadOp::AllocSyncStep {
                target: core::SyncTarget::TplSync,
                kind: 3,
                idx_or_rows: 0,
            });
            sync_host.op(core::EthreadOp::AllocSyncStep {
                target: core::SyncTarget::RowSync,
                kind: 3,
                idx_or_rows: 0,
            });
            sync_host.op(core::EthreadOp::AllocSyncStep {
                target: core::SyncTarget::RowSync,
                kind: 7,
                idx_or_rows: 0,
            });
            aom_free((*rs_ptr).num_finished_cols.cast());
            (*rs_ptr).num_finished_cols = ptr::null_mut();

            // 6. Central non-null mutex checks in `RawWorkerHost` & OOB `RunEncSbRow`.
            (*cpi_raw).ppi = ppi_raw;
            th.cpi = cpi_raw;
            th.td = td;
            th.thread_id = 0;
            let mut wh = raw_host::RawWorkerHost::new(
                (&raw mut th).cast(),
                (&raw mut cdef_sync).cast(),
                ptr::null_mut(),
            );
            for wop in [
                core::WorkerOp::AcquireRowJob {
                    cur_tile_id: 0,
                    step: 4,
                    is_firstpass: false,
                    fp_block_size: BLOCK_16X16,
                },
                core::WorkerOp::AbortRowMt {
                    is_firstpass: false,
                    do_lpf: false,
                },
                core::WorkerOp::AbortTpl,
                core::WorkerOp::GmNextJob {
                    cur_dir: 0,
                    prune: false,
                },
                core::WorkerOp::AbortGm,
                core::WorkerOp::WienerNextJob(4, 4),
                core::WorkerOp::AbortWiener(0),
                core::WorkerOp::PackBsNextJob,
                core::WorkerOp::AbortPackBs,
                core::WorkerOp::TfNextJob,
                core::WorkerOp::AbortTf,
                core::WorkerOp::CdefNextJob,
                core::WorkerOp::AbortCdef,
                core::WorkerOp::RunEncSbRow {
                    tile_id: 0,
                    mi_row: 0,
                    mib_size_log2: 4,
                },
            ] {
                assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    wh.wop(wop);
                }))
                .is_err());
            }

            drop(Box::from_raw(tile.cast::<MaybeUninit<TileDataEnc>>()));
            drop(Box::from_raw(td.cast::<MaybeUninit<ThreadData>>()));
            drop(Box::from_raw(cpi_raw.cast::<MaybeUninit<AV1_COMP>>()));
            drop(Box::from_raw(ppi_raw.cast::<MaybeUninit<AV1_PRIMARY>>()));
        }
    }
}
