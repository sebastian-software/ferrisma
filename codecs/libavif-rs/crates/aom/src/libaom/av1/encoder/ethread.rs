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

use ::core::ffi::{c_void, CStr};
use ::core::mem::{self, MaybeUninit};
use ::core::ptr;
use ::core::slice;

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
    max_txsize_lookup, mi_size_high, mi_size_high_log2, mi_size_wide, mi_size_wide_log2,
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
use crate::platform::{
    c_assert, pthread_cond_t, pthread_condattr_t, pthread_mutex_t, pthread_mutexattr_t, sync_op,
    Aligned32, SyncOp,
};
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
}

// ---- Narrow, SAFETY-documented boundary helpers ----

// SAFETY: caller guarantees `error` points to a valid `aom_internal_error_info`
// with an active `jump::scope` (`setjmp != 0`).
#[cold]
unsafe fn report_alloc_error(error: *mut aom_internal_error_info, msg: &CStr, line: i32) -> ! {
    if cfg!(debug_assertions) {
        aom_internal_error(
            error,
            AOM_CODEC_MEM_ERROR,
            c"%s at %s:%d".as_ptr(),
            msg.as_ptr(),
            c"upstream/aom/av1/encoder/ethread.c".as_ptr(),
            line,
        );
    } else {
        aom_internal_error(error, AOM_CODEC_MEM_ERROR, c"%s".as_ptr(), msg.as_ptr());
    }
    unreachable!("aom_internal_error raises via jump::raise when setjmp != 0");
}

// SAFETY: caller guarantees `error` points to a valid `aom_internal_error_info`
// with `setjmp != 0`. On non-null return, the returned pointer is valid for
// `count` uninitialized `T` elements (aligned to `align` when `align != 0`, or
// `DEFAULT_ALIGNMENT` otherwise) and owned by the caller until `aom_free`.
unsafe fn alloc_array_or_err<T>(
    count: usize,
    align: usize,
    error: *mut aom_internal_error_info,
    msg: &CStr,
    line: i32,
    func: &CStr,
) -> *mut T {
    core::check_setjmp_active((*error).setjmp, line as u32, func);
    let bytes = count.wrapping_mul(mem::size_of::<T>());
    let ptr = if align == 0 {
        aom_malloc(bytes)
    } else {
        aom_memalign(align, bytes)
    }
    .cast::<T>();
    if ptr.is_null() {
        report_alloc_error(error, msg, line);
    }
    ptr
}

// SAFETY: caller guarantees `error` points to a valid `aom_internal_error_info`
// with `setjmp != 0`. On non-null return, the returned pointer is valid for
// `count` zero-initialized `T` elements and owned by the caller until `aom_free`.
unsafe fn calloc_array_or_err<T>(
    count: usize,
    error: *mut aom_internal_error_info,
    msg: &CStr,
    line: i32,
    func: &CStr,
) -> *mut T {
    core::check_setjmp_active((*error).setjmp, line as u32, func);
    let ptr = aom_calloc(count, mem::size_of::<T>()).cast::<T>();
    if ptr.is_null() {
        report_alloc_error(error, msg, line);
    }
    ptr
}

// SAFETY: caller guarantees `slot` points to a valid writable `*mut pthread_mutex_t`
// field (null or already initialized) and `error` points to a valid
// `aom_internal_error_info` with `setjmp != 0`.
unsafe fn ensure_mutex_initialized(
    slot: *mut *mut pthread_mutex_t,
    error: *mut aom_internal_error_info,
    msg: &CStr,
    line: i32,
) {
    if (*slot).is_null() {
        let m = alloc_array_or_err::<pthread_mutex_t>(1, 0, error, msg, line, c"av1_init_mt_sync");
        if sync_op(SyncOp::MutexInit(m, ptr::null::<pthread_mutexattr_t>())) != 0 {
            aom_free(m.cast());
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to initialize mutex".as_ptr(),
            );
        }
        *slot = m;
    }
}

// SAFETY: caller guarantees `slot` points to a valid writable `*mut pthread_cond_t`
// field (null or already initialized) and `error` points to a valid
// `aom_internal_error_info` with `setjmp != 0`.
unsafe fn ensure_cond_initialized(
    slot: *mut *mut pthread_cond_t,
    error: *mut aom_internal_error_info,
    msg: &CStr,
    line: i32,
) {
    if (*slot).is_null() {
        let c = alloc_array_or_err::<pthread_cond_t>(1, 0, error, msg, line, c"av1_init_mt_sync");
        if sync_op(SyncOp::CondInit(c, ptr::null::<pthread_condattr_t>())) != 0 {
            aom_free(c.cast());
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to initialize cond".as_ptr(),
            );
        }
        *slot = c;
    }
}

// SAFETY: caller guarantees `ptr` points to `len` writable (possibly
// uninitialized) `i32` elements with exclusive access (no concurrent workers).
unsafe fn fill_uninit_i32(ptr: *mut i32, len: usize, val: i32) {
    if len > 0 {
        let slice = slice::from_raw_parts_mut(ptr.cast::<MaybeUninit<i32>>(), len);
        core::fill_uninit_sync_i32(slice, val);
    }
}

// SAFETY: caller guarantees `error` points to a valid `aom_internal_error_info`
// with `setjmp != 0`, and `rows >= 0`. On success returns owned, initialized
// `(mutex_, cond_, num_finished_cols)` arrays of length `rows`. On failure,
// rolls back all partial allocations/initializations before unwinding via
// `aom_internal_error`.
#[allow(clippy::too_many_arguments)]
unsafe fn alloc_row_sync_arrays(
    rows: i32,
    error: *mut aom_internal_error_info,
    func: &CStr,
    mutex_msg: &CStr,
    mutex_line: i32,
    mutex_init_msg: &CStr,
    cond_msg: &CStr,
    cond_line: i32,
    cond_init_msg: &CStr,
    cols_msg: &CStr,
    cols_line: i32,
) -> (*mut pthread_mutex_t, *mut pthread_cond_t, *mut i32) {
    c_assert!(
        (*error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/ethread.c",
        mutex_line as u32,
        func
    );
    let rows_usize = rows as usize;
    match core::init_row_sync_resources(
        rows,
        |_| {
            let p = aom_malloc(mem::size_of::<pthread_mutex_t>().wrapping_mul(rows_usize))
                .cast::<pthread_mutex_t>();
            (!p.is_null()).then_some(p)
        },
        |m, i| {
            sync_op(SyncOp::MutexInit(
                m.offset(i as isize),
                ptr::null::<pthread_mutexattr_t>(),
            )) == 0
        },
        |m, i| {
            sync_op(SyncOp::MutexDestroy(m.offset(i as isize)));
        },
        |m| aom_free(m.cast()),
        |_| {
            let p = aom_malloc(mem::size_of::<pthread_cond_t>().wrapping_mul(rows_usize))
                .cast::<pthread_cond_t>();
            (!p.is_null()).then_some(p)
        },
        |c, i| {
            sync_op(SyncOp::CondInit(
                c.offset(i as isize),
                ptr::null::<pthread_condattr_t>(),
            )) == 0
        },
        |c, i| {
            sync_op(SyncOp::CondDestroy(c.offset(i as isize)));
        },
        |c| aom_free(c.cast()),
        |_| {
            let p = aom_malloc(mem::size_of::<i32>().wrapping_mul(rows_usize)).cast::<i32>();
            (!p.is_null()).then_some(p)
        },
    ) {
        Ok(handles) => handles,
        Err(core::RowSyncInitFailure::AllocMutex) => {
            report_alloc_error(error, mutex_msg, mutex_line)
        }
        Err(core::RowSyncInitFailure::InitMutex) => {
            aom_internal_error(error, AOM_CODEC_MEM_ERROR, mutex_init_msg.as_ptr());
            unreachable!();
        }
        Err(core::RowSyncInitFailure::AllocCond) => report_alloc_error(error, cond_msg, cond_line),
        Err(core::RowSyncInitFailure::InitCond) => {
            aom_internal_error(error, AOM_CODEC_MEM_ERROR, cond_init_msg.as_ptr());
            unreachable!();
        }
        Err(core::RowSyncInitFailure::AllocFinishedCols) => {
            report_alloc_error(error, cols_msg, cols_line)
        }
    }
}

// SAFETY: caller guarantees `mutexes` and `conds` (when non-null) point to
// `rows` initialized OS primitives allocated via `aom_malloc`, and
// `num_finished_cols` (when non-null) was allocated via `aom_malloc`. No worker
// threads may hold or wait on these primitives.
unsafe fn destroy_row_sync_arrays(
    mutexes: *mut pthread_mutex_t,
    conds: *mut pthread_cond_t,
    num_finished_cols: *mut i32,
    rows: i32,
) {
    if !mutexes.is_null() {
        for i in 0..rows {
            sync_op(SyncOp::MutexDestroy(mutexes.offset(i as isize)));
        }
        aom_free(mutexes.cast());
    }
    if !conds.is_null() {
        for i in 0..rows {
            sync_op(SyncOp::CondDestroy(conds.offset(i as isize)));
        }
        aom_free(conds.cast());
    }
    aom_free(num_finished_cols.cast());
}

// SAFETY: caller guarantees `cpi` is a valid `AV1_COMP` after all encoding
// workers have completed (`sync_enc_workers` returned), so `tile_data`,
// `mi_grid_base`, and `cpi.td.mb.e_mbd` are exclusively accessible.
#[inline]
unsafe fn update_delta_lf_for_row_mt(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let xd = &raw mut (*cpi).td.mb.e_mbd;
    let mib_size = (*(*cm).seq_params).mib_size;
    let num_planes = av1_num_planes(cm);
    let frame_lf_count = if num_planes > 1 {
        FRAME_LF_COUNT
    } else {
        FRAME_LF_COUNT - 2
    } as usize;
    let sb_size = (*(*cm).seq_params).sb_size;
    let delta_lf_multi = (*cm).delta_q_info.delta_lf_multi != 0;
    let mi_stride = (*cm).mi_params.mi_stride;
    let mi_grid_base = (*cm).mi_params.mi_grid_base;
    let tile_rows = (*cm).tiles.rows;
    let tile_cols = (*cm).tiles.cols;

    for row in 0..tile_rows {
        for col in 0..tile_cols {
            let tile_info = (*(*cpi).tile_data.offset((row * tile_cols + col) as isize)).tile_info;
            let mut mi_row = tile_info.mi_row_start;
            while mi_row < tile_info.mi_row_end {
                if mi_row == tile_info.mi_row_start {
                    av1_reset_loop_filter_delta(xd, num_planes);
                }
                let mut mi_col = tile_info.mi_col_start;
                while mi_col < tile_info.mi_col_end {
                    let idx_str = mi_stride * mi_row + mi_col;
                    let mbmi = *mi_grid_base.offset(idx_str as isize);
                    core::update_delta_lf_sb(
                        &mut *mbmi,
                        &mut (*xd).delta_lf,
                        &mut (*xd).delta_lf_from_base,
                        sb_size,
                        delta_lf_multi,
                        frame_lf_count,
                    );
                    mi_col += mib_size;
                }
                mi_row += mib_size;
            }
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

// SAFETY: caller guarantees `row_mt_sync` points to an initialized
// `AV1EncRowMultiThreadSync` with `r < rows`. Only raw-pointer field
// projections are used across the mutex lock and condvar wait so sibling worker
// threads concurrently accessing other rows never alias an active reference.
pub unsafe extern "C-unwind" fn av1_row_mt_sync_read(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    r: i32,
    c: i32,
) {
    let nsync = (*row_mt_sync).sync_range;
    if r != 0 {
        let prev = (r - 1) as isize;
        let mutex = (*row_mt_sync).mutex_.offset(prev);
        let cond = (*row_mt_sync).cond_.offset(prev);
        let finished = (*row_mt_sync).num_finished_cols.offset(prev);
        let extra_delay = (*row_mt_sync).intrabc_extra_top_right_sb_delay;
        sync_op(SyncOp::MutexLock(mutex));
        while core::row_sync_should_wait(c, *finished, nsync, extra_delay) {
            sync_op(SyncOp::CondWait(cond, mutex));
        }
        sync_op(SyncOp::MutexUnlock(mutex));
    }
}

// SAFETY: caller guarantees `row_mt_sync` points to an initialized
// `AV1EncRowMultiThreadSync` with `0 <= r < rows`. Only raw-pointer field
// projections are used across the mutex lock and condvar signal.
pub unsafe extern "C-unwind" fn av1_row_mt_sync_write(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    r: i32,
    c: i32,
    cols: i32,
) {
    let nsync = (*row_mt_sync).sync_range;
    let extra_delay = (*row_mt_sync).intrabc_extra_top_right_sb_delay;
    if let Some(cur) = core::row_sync_write_target(c, cols, nsync, extra_delay) {
        let row = r as isize;
        let mutex = (*row_mt_sync).mutex_.offset(row);
        let cond = (*row_mt_sync).cond_.offset(row);
        let finished = (*row_mt_sync).num_finished_cols.offset(row);
        sync_op(SyncOp::MutexLock(mutex));
        *finished = core::row_sync_advance(*finished, cur);
        sync_op(SyncOp::CondSignal(cond));
        sync_op(SyncOp::MutexUnlock(mutex));
    }
}

// SAFETY: caller guarantees `row_mt_sync` and `cm` are valid, `(*cm).error` has
// `setjmp != 0`, and no worker threads reference `row_mt_sync`.
unsafe fn row_mt_sync_mem_alloc(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    cm: *mut AV1_COMMON,
    rows: i32,
) {
    row_mt_sync.write(core::default_row_mt_sync());
    let (mutex_, cond_, num_finished_cols) = alloc_row_sync_arrays(
        rows,
        (*cm).error,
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
    (*row_mt_sync).mutex_ = mutex_;
    (*row_mt_sync).cond_ = cond_;
    (*row_mt_sync).num_finished_cols = num_finished_cols;
    (*row_mt_sync).rows = rows;
    (*row_mt_sync).sync_range = 1;
}

// SAFETY: caller guarantees `row_mt_sync` is either null or points to a valid
// `AV1EncRowMultiThreadSync` with no active worker threads referencing it.
pub unsafe extern "C-unwind" fn av1_row_mt_sync_mem_dealloc(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
) {
    if !row_mt_sync.is_null() {
        destroy_row_sync_arrays(
            (*row_mt_sync).mutex_,
            (*row_mt_sync).cond_,
            (*row_mt_sync).num_finished_cols,
            (*row_mt_sync).rows,
        );
        row_mt_sync.write(core::default_row_mt_sync());
    }
}

// SAFETY: caller guarantees `cpi` is valid, `cpi.tile_data` has
// `tiles.cols * tiles.rows` allocated entries, and `(*cm).error` has
// `setjmp != 0`.
unsafe fn row_mt_mem_alloc(cpi: *mut AV1_COMP, max_rows: i32, max_cols: i32, alloc_row_ctx: i32) {
    let cm = &raw mut (*cpi).common;
    let enc_row_mt = &raw mut (*cpi).mt_info.enc_row_mt;
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    av1_row_mt_mem_dealloc(cpi);
    c_assert!(
        (*cpi).allocated_tiles == tile_cols * tile_rows,
        c"cpi->allocated_tiles == tile_cols * tile_rows",
        c"upstream/aom/av1/encoder/ethread.c",
        252,
        c"row_mt_mem_alloc"
    );
    // Record allocated tile dimensions before allocating per-tile buffers so
    // `av1_row_mt_mem_dealloc` cleans up partial progress on OOM unwind.
    (*enc_row_mt).allocated_tile_cols = tile_cols;
    (*enc_row_mt).allocated_tile_rows = tile_rows;
    for tile_row in 0..tile_rows {
        for tile_col in 0..tile_cols {
            let tile_index = tile_row * tile_cols + tile_col;
            let this_tile = (*cpi).tile_data.offset(tile_index as isize);
            row_mt_sync_mem_alloc(&raw mut (*this_tile).row_mt_sync, cm, max_rows);
            if alloc_row_ctx != 0 {
                let num_row_ctx = core::row_ctx_count(max_cols) as usize;
                (*this_tile).row_ctx = alloc_array_or_err::<FRAME_CONTEXT>(
                    num_row_ctx,
                    16,
                    (*cm).error,
                    c"Failed to allocate this_tile->row_ctx",
                    265,
                    c"row_mt_mem_alloc",
                );
            }
        }
    }
    let sb_rows =
        core::sb_rows_in_frame((*cm).mi_params.mi_rows, (*(*cm).seq_params).mib_size_log2);
    (*enc_row_mt).num_tile_cols_done = alloc_array_or_err::<i32>(
        sb_rows as usize,
        0,
        (*cm).error,
        c"Failed to allocate enc_row_mt->num_tile_cols_done",
        274,
        c"row_mt_mem_alloc",
    );
    (*enc_row_mt).allocated_rows = max_rows;
    (*enc_row_mt).allocated_cols = max_cols - 1;
    (*enc_row_mt).allocated_sb_rows = sb_rows;
}

// SAFETY: caller guarantees `cpi` is valid and no row-MT workers are running.
pub unsafe extern "C-unwind" fn av1_row_mt_mem_dealloc(cpi: *mut AV1_COMP) {
    let enc_row_mt = &raw mut (*cpi).mt_info.enc_row_mt;
    let tile_cols = (*enc_row_mt).allocated_tile_cols;
    let tile_rows = (*enc_row_mt).allocated_tile_rows;
    let free_row_ctx = (*cpi).oxcf.algo_cfg.cdf_update_mode != 0;
    for tile_row in 0..tile_rows {
        for tile_col in 0..tile_cols {
            let tile_index = tile_row * tile_cols + tile_col;
            let this_tile = (*cpi).tile_data.offset(tile_index as isize);
            av1_row_mt_sync_mem_dealloc(&raw mut (*this_tile).row_mt_sync);
            if free_row_ctx {
                aom_free((*this_tile).row_ctx.cast());
                (*this_tile).row_ctx = ptr::null_mut();
            }
        }
    }
    (*enc_row_mt).allocated_tile_cols = 0;
    (*enc_row_mt).allocated_tile_rows = 0;
    aom_free((*enc_row_mt).num_tile_cols_done.cast());
    (*enc_row_mt).num_tile_cols_done = ptr::null_mut();
    (*enc_row_mt).allocated_rows = 0;
    (*enc_row_mt).allocated_cols = 0;
    (*enc_row_mt).allocated_sb_rows = 0;
}

// ---- Tile / row job acquisition shims ----

// SAFETY: caller holds `enc_row_mt.mutex_` and guarantees `tile_data` is valid.
#[inline]
unsafe fn get_next_row_job(tile_data: *mut TileDataEnc, step: i32) -> Option<i32> {
    let sync = &raw mut (*tile_data).row_mt_sync;
    let mut next_mi_row = (*sync).next_mi_row;
    let mut num_threads_working = (*sync).num_threads_working;
    let job = core::next_row_job(
        &mut next_mi_row,
        &mut num_threads_working,
        (*tile_data).tile_info.mi_row_end,
        step,
    );
    if job.is_some() {
        (*sync).next_mi_row = next_mi_row;
        (*sync).num_threads_working = num_threads_working;
    }
    job
}

// SAFETY: caller holds `enc_row_mt.mutex_` and guarantees `cm` and `tile_data`
// (length `tiles.rows * tiles.cols`) are valid. Never forms a slice over
// `tile_data` so concurrent workers accessing disjoint tile fields cannot alias.
#[inline]
unsafe fn switch_tile_and_get_next_job(
    cm: *const AV1_COMMON,
    tile_data: *mut TileDataEnc,
    cur_tile_id: &mut i32,
    is_firstpass: bool,
    fp_block_size: BLOCK_SIZE,
) -> Option<i32> {
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    let mib_size_log2 = (*(*cm).seq_params).mib_size_log2;
    let unit_h_log2 = if is_firstpass {
        i32::from(mi_size_high_log2[fp_block_size as usize])
    } else {
        mib_size_log2
    };
    let unit_w_log2 = if is_firstpass {
        i32::from(mi_size_wide_log2[fp_block_size as usize])
    } else {
        mib_size_log2
    };

    let mut selector = core::TileSelector::new();
    for tile_row in 0..tile_rows {
        for tile_col in 0..tile_cols {
            let tile_index = tile_row * tile_cols + tile_col;
            let this_tile = tile_data.offset(tile_index as isize);
            let ti = (*this_tile).tile_info;
            let sync = &raw const (*this_tile).row_mt_sync;
            selector.consider(core::TileCandidate {
                tile_index,
                num_b_rows: core::units_in_span(ti.mi_row_start, ti.mi_row_end, unit_h_log2),
                num_b_cols: core::units_in_span(ti.mi_col_start, ti.mi_col_end, unit_w_log2),
                num_threads_working: (*sync).num_threads_working,
                num_mis_to_encode: ti.mi_row_end - (*sync).next_mi_row,
            });
        }
    }

    let tile_id = selector.finish()?;
    *cur_tile_id = tile_id;
    let step = if is_firstpass {
        i32::from(mi_size_high[fp_block_size as usize])
    } else {
        (*(*cm).seq_params).mib_size
    };
    get_next_row_job(tile_data.offset(tile_id as isize), step)
}

// SAFETY: caller guarantees `cpi` is valid and `sync_write_ptr` is initialized.
// Signals completion for all rows in all tiles to unblock waiting workers on
// error exit.
unsafe fn signal_all_tile_rows_done(cpi: *mut AV1_COMP, is_firstpass: bool) {
    let cm = &raw const (*cpi).common;
    let enc_row_mt = &raw const (*cpi).mt_info.enc_row_mt;
    let sync_write = (*enc_row_mt)
        .sync_write_ptr
        .expect("non-null function pointer");
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    let fp_block_size = (*cpi).fp_block_size;
    let step = if is_firstpass {
        i32::from(mi_size_high[fp_block_size as usize])
    } else {
        (*(*cm).seq_params).mib_size
    };
    let unit_w_log2 = if is_firstpass {
        i32::from(mi_size_wide_log2[fp_block_size as usize])
    } else {
        (*(*cm).seq_params).mib_size_log2
    };
    for tile_row in 0..tile_rows {
        for tile_col in 0..tile_cols {
            let this_tile = (*cpi)
                .tile_data
                .offset((tile_row * tile_cols + tile_col) as isize);
            let ti = (*this_tile).tile_info;
            let row_mt_sync = &raw mut (*this_tile).row_mt_sync;
            let cols_in_tile = core::units_in_span(ti.mi_col_start, ti.mi_col_end, unit_w_log2);
            let mut mi_row = ti.mi_row_start;
            let mut row_in_tile = 0;
            while mi_row < ti.mi_row_end {
                sync_write(row_mt_sync, row_in_tile, cols_in_tile - 1, cols_in_tile);
                mi_row += step;
                row_in_tile += 1;
            }
        }
    }
}

// ---- Worker hooks ----

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to an initialized
// `EncWorkerData` prepared by `fp_prepare_enc_workers`. Never holds `&mut`
// references to shared `cpi`/`enc_row_mt`/`tile_data` across locks or hooks.
unsafe extern "C-unwind" fn fp_enc_row_mt_worker_hook(
    arg1: *mut c_void,
    _unused: *mut c_void,
) -> i32 {
    let thread_data = arg1.cast::<EncWorkerData>();
    let cpi = (*thread_data).cpi;
    let thread_id = (*thread_data).thread_id;
    let enc_row_mt = &raw mut (*cpi).mt_info.enc_row_mt;
    let enc_row_mt_mutex = (*enc_row_mt).mutex_;
    let error_info = &raw mut (*thread_data).error_info;
    let xd = &raw mut (*(*thread_data).td).mb.e_mbd;
    (*xd).error_info = error_info;

    match crate::jump::scope((&raw mut (*error_info).jmp).cast(), || {
        (*error_info).setjmp = 1;
        let cm = &raw const (*cpi).common;
        let mut cur_tile_id = (*enc_row_mt).thread_id_to_tile_id[thread_id as usize];
        c_assert!(
            cur_tile_id != -1,
            c"cur_tile_id != -1",
            c"upstream/aom/av1/encoder/ethread.c",
            471,
            c"fp_enc_row_mt_worker_hook"
        );
        let fp_block_size = (*cpi).fp_block_size;
        let unit_height = i32::from(mi_size_high[fp_block_size as usize]);
        let unit_height_log2 = i32::from(mi_size_high_log2[fp_block_size as usize]);
        let td = (*thread_data).td;

        loop {
            sync_op(SyncOp::MutexLock(enc_row_mt_mutex));
            let exit = (*enc_row_mt).firstpass_mt_exit;
            let next_row = if exit {
                None
            } else {
                get_next_row_job((*cpi).tile_data.offset(cur_tile_id as isize), unit_height)
                    .or_else(|| {
                        switch_tile_and_get_next_job(
                            cm,
                            (*cpi).tile_data,
                            &mut cur_tile_id,
                            true,
                            fp_block_size,
                        )
                    })
            };
            sync_op(SyncOp::MutexUnlock(enc_row_mt_mutex));

            let Some(current_mi_row) = next_row else {
                break;
            };
            let this_tile = (*cpi).tile_data.offset(cur_tile_id as isize);
            let row_mt_sync = &raw mut (*this_tile).row_mt_sync;
            c_assert!(
                current_mi_row != -1 && current_mi_row < (*this_tile).tile_info.mi_row_end,
                c"current_mi_row != -1 && current_mi_row < this_tile->tile_info.mi_row_end",
                c"upstream/aom/av1/encoder/ethread.c",
                502,
                c"fp_enc_row_mt_worker_hook"
            );
            av1_first_pass_row(
                cpi,
                td,
                this_tile,
                current_mi_row >> unit_height_log2,
                fp_block_size,
            );
            sync_op(SyncOp::MutexLock(enc_row_mt_mutex));
            (*row_mt_sync).num_threads_working -= 1;
            sync_op(SyncOp::MutexUnlock(enc_row_mt_mutex));
        }
        (*error_info).setjmp = 0;
        1
    }) {
        Some(value) => value,
        None => {
            (*error_info).setjmp = 0;
            sync_op(SyncOp::MutexLock(enc_row_mt_mutex));
            (*enc_row_mt).firstpass_mt_exit = true;
            sync_op(SyncOp::MutexUnlock(enc_row_mt_mutex));
            signal_all_tile_rows_done(cpi, true);
            0
        }
    }
}

// SAFETY: caller guarantees `cm`, `thread_data`, and `enc_row_mt` are valid and
// pipelined LPF MT was initialized by `lpf_pipeline_mt_init`. Uses only raw
// pointer field projections across mutex lock and condvar wait.
unsafe fn launch_loop_filter_rows(
    cm: *mut AV1_COMMON,
    thread_data: *mut EncWorkerData,
    enc_row_mt: *mut AV1EncRowMultiThreadInfo,
    mib_size_log2: i32,
) {
    let lf_sync = (*thread_data).lf_sync;
    let sb_rows = core::sb_rows_in_frame((*cm).mi_params.mi_rows, mib_size_log2);
    let enc_row_mt_mutex = (*enc_row_mt).mutex_;
    let enc_row_mt_cond = (*enc_row_mt).cond_;
    let tile_cols = (*cm).tiles.cols;

    loop {
        let cur_job_info = get_lf_job_info(lf_sync);
        if cur_job_info.is_null() {
            break;
        }
        let lf_data = (*thread_data).lf_data;
        let lpf_opt_level = (*cur_job_info).lpf_opt_level;
        let mi_row = (*cur_job_info).mi_row;
        let cur_sb_row = mi_row >> mib_size_log2;
        let next_sb_row = core::lpf_next_sb_row(cur_sb_row, sb_rows);
        let cols_done = (*enc_row_mt).num_tile_cols_done;

        sync_op(SyncOp::MutexLock(enc_row_mt_mutex));
        while core::lpf_should_wait(
            (*enc_row_mt).row_mt_exit,
            *cols_done.offset(cur_sb_row as isize),
            *cols_done.offset(next_sb_row as isize),
            tile_cols,
        ) {
            sync_op(SyncOp::CondWait(enc_row_mt_cond, enc_row_mt_mutex));
        }
        let row_mt_exit = (*enc_row_mt).row_mt_exit;
        sync_op(SyncOp::MutexUnlock(enc_row_mt_mutex));
        if row_mt_exit {
            return;
        }
        av1_thread_loop_filter_rows(
            (*lf_data).frame_buffer,
            (*lf_data).cm,
            (&raw mut (*lf_data).planes).cast(),
            (*lf_data).xd,
            mi_row,
            (*cur_job_info).plane,
            (*cur_job_info).dir,
            lpf_opt_level,
            lf_sync,
            &raw mut (*thread_data).error_info,
            (&raw mut (*lf_data).params_buf).cast(),
            (&raw mut (*lf_data).tx_buf).cast(),
            mib_size_log2,
        );
    }
}

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to an initialized
// `EncWorkerData` prepared by `prepare_enc_workers`. Uses only raw pointer
// field projections across mutex locks, broadcasts, and `av1_encode_sb_row`.
unsafe extern "C-unwind" fn enc_row_mt_worker_hook(arg1: *mut c_void, _unused: *mut c_void) -> i32 {
    let thread_data = arg1.cast::<EncWorkerData>();
    let cpi = (*thread_data).cpi;
    let thread_id = (*thread_data).thread_id;
    let enc_row_mt = &raw mut (*cpi).mt_info.enc_row_mt;
    let enc_row_mt_mutex = (*enc_row_mt).mutex_;
    let enc_row_mt_cond = (*enc_row_mt).cond_;
    let error_info = &raw mut (*thread_data).error_info;
    let lf_sync = (*thread_data).lf_sync;
    let td = (*thread_data).td;
    let xd = &raw mut (*td).mb.e_mbd;
    (*xd).error_info = error_info;
    let cm = &raw mut (*cpi).common;
    let do_pipelined_lpf_mt_with_enc = core::lpf_mt_with_enc_enabled(
        (*cpi).mt_info.pipeline_lpf_mt_with_enc,
        [(*cm).lf.filter_level[0], (*cm).lf.filter_level[1]],
    );

    match crate::jump::scope((&raw mut (*error_info).jmp).cast(), || {
        (*error_info).setjmp = 1;
        let mib_size = (*(*cm).seq_params).mib_size;
        let mib_size_log2 = (*(*cm).seq_params).mib_size_log2;
        let mut cur_tile_id = (*enc_row_mt).thread_id_to_tile_id[thread_id as usize];
        if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0 {
            (*td).pc_root = av1_alloc_pc_tree_node((*(*cm).seq_params).sb_size);
            if (*td).pc_root.is_null() {
                aom_internal_error(
                    (*xd).error_info,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate PC_TREE".as_ptr(),
                );
            }
        } else {
            (*td).pc_root = ptr::null_mut();
        }
        c_assert!(
            cur_tile_id != -1,
            c"cur_tile_id != -1",
            c"upstream/aom/av1/encoder/ethread.c",
            653,
            c"enc_row_mt_worker_hook"
        );
        let fp_block_size = (*cpi).fp_block_size;
        (*td).mb.e_mbd.tile_ctx = (*cm).fc;

        loop {
            sync_op(SyncOp::MutexLock(enc_row_mt_mutex));
            let row_mt_exit = (*enc_row_mt).row_mt_exit;
            let next_row = if row_mt_exit {
                None
            } else {
                get_next_row_job((*cpi).tile_data.offset(cur_tile_id as isize), mib_size).or_else(
                    || {
                        switch_tile_and_get_next_job(
                            cm,
                            (*cpi).tile_data,
                            &mut cur_tile_id,
                            false,
                            fp_block_size,
                        )
                    },
                )
            };
            sync_op(SyncOp::MutexUnlock(enc_row_mt_mutex));

            if row_mt_exit {
                (*error_info).setjmp = 0;
                return 1;
            }
            let Some(current_mi_row) = next_row else {
                break;
            };

            let this_tile = (*cpi).tile_data.offset(cur_tile_id as isize);
            let row_mt_sync = &raw mut (*this_tile).row_mt_sync;
            let tile_info = (*this_tile).tile_info;
            let sb_row = current_mi_row >> mib_size_log2;
            c_assert!(
                current_mi_row != -1 && current_mi_row <= tile_info.mi_row_end,
                c"current_mi_row != -1 && current_mi_row <= tile_info->mi_row_end",
                c"upstream/aom/av1/encoder/ethread.c",
                703,
                c"enc_row_mt_worker_hook"
            );
            (*td).mb.e_mbd.tile_ctx = (*td).tctx;
            (*td).mb.tile_pb_ctx = &raw mut (*this_tile).tctx;
            (*td).abs_sum_level = 0;
            if (*this_tile).allow_update_cdf != 0 {
                (*td).mb.row_ctx = (*this_tile).row_ctx;
                if current_mi_row == tile_info.mi_row_start {
                    *(*td).mb.e_mbd.tile_ctx = (*this_tile).tctx;
                }
            } else {
                *(*td).mb.e_mbd.tile_ctx = (*this_tile).tctx;
            }
            av1_init_above_context(
                &raw mut (*cm).above_contexts,
                av1_num_planes(cm),
                tile_info.tile_row,
                &raw mut (*td).mb.e_mbd,
            );
            cfl_init(&raw mut (*td).mb.e_mbd.cfl, (*cm).seq_params);
            if !(*td).mb.txfm_search_info.mb_rd_record.is_null() {
                av1_crc32c_calculator_init(
                    &raw mut (*(*td).mb.txfm_search_info.mb_rd_record).crc_calculator,
                );
            }
            av1_encode_sb_row(
                cpi,
                td,
                tile_info.tile_row,
                tile_info.tile_col,
                current_mi_row,
            );

            sync_op(SyncOp::MutexLock(enc_row_mt_mutex));
            (*this_tile).abs_sum_level =
                (*this_tile).abs_sum_level.wrapping_add((*td).abs_sum_level);
            (*row_mt_sync).num_threads_working -= 1;
            let done_slot = (*enc_row_mt).num_tile_cols_done.offset(sb_row as isize);
            *done_slot += 1;
            sync_op(SyncOp::CondBroadcast(enc_row_mt_cond));
            sync_op(SyncOp::MutexUnlock(enc_row_mt_mutex));
        }

        if do_pipelined_lpf_mt_with_enc {
            launch_loop_filter_rows(cm, thread_data, enc_row_mt, mib_size_log2);
        }
        av1_free_pc_tree_recursive(
            (*td).pc_root,
            av1_num_planes(cm),
            0,
            0,
            (*cpi).sf.part_sf.partition_search_type,
        );
        (*td).pc_root = ptr::null_mut();
        (*error_info).setjmp = 0;
        1
    }) {
        Some(value) => value,
        None => {
            (*error_info).setjmp = 0;
            sync_op(SyncOp::MutexLock(enc_row_mt_mutex));
            (*enc_row_mt).row_mt_exit = true;
            sync_op(SyncOp::CondBroadcast(enc_row_mt_cond));
            sync_op(SyncOp::MutexUnlock(enc_row_mt_mutex));
            signal_all_tile_rows_done(cpi, false);
            if do_pipelined_lpf_mt_with_enc {
                sync_op(SyncOp::MutexLock((*lf_sync).job_mutex));
                (*lf_sync).lf_mt_exit = true;
                sync_op(SyncOp::MutexUnlock((*lf_sync).job_mutex));
                av1_set_vert_loop_filter_done(cm, lf_sync, (*(*cm).seq_params).mib_size_log2);
            }
            0
        }
    }
}

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to an initialized
// `EncWorkerData` prepared by `prepare_enc_workers`. Each worker processes
// disjoint strided tile indices `start + k * num_workers`.
unsafe extern "C-unwind" fn enc_worker_hook(arg1: *mut c_void, _unused: *mut c_void) -> i32 {
    let thread_data = arg1.cast::<EncWorkerData>();
    let cpi = (*thread_data).cpi;
    let td = (*thread_data).td;
    let xd = &raw mut (*td).mb.e_mbd;
    let error_info = &raw mut (*thread_data).error_info;
    let cm = &raw const (*cpi).common;
    let tile_cols = (*cm).tiles.cols;
    let num_tiles = (*cm).tiles.rows * tile_cols;
    (*xd).error_info = error_info;

    match crate::jump::scope((&raw mut (*error_info).jmp).cast(), || {
        (*error_info).setjmp = 1;
        if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0 {
            (*td).pc_root = av1_alloc_pc_tree_node((*(*cm).seq_params).sb_size);
            if (*td).pc_root.is_null() {
                aom_internal_error(
                    (*xd).error_info,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate PC_TREE".as_ptr(),
                );
            }
        } else {
            (*td).pc_root = ptr::null_mut();
        }
        let mut t = (*thread_data).start;
        while t < num_tiles {
            let (tile_row, tile_col) = core::tile_coords(t, tile_cols);
            let this_tile = (*cpi).tile_data.offset(t as isize);
            (*td).mb.e_mbd.tile_ctx = &raw mut (*this_tile).tctx;
            (*td).mb.tile_pb_ctx = &raw mut (*this_tile).tctx;
            av1_encode_tile(cpi, td, tile_row, tile_col);
            t += (*cpi).mt_info.num_workers;
        }
        av1_free_pc_tree_recursive(
            (*td).pc_root,
            av1_num_planes(cm),
            0,
            0,
            (*cpi).sf.part_sf.partition_search_type,
        );
        (*td).pc_root = ptr::null_mut();
        (*error_info).setjmp = 0;
        1
    }) {
        Some(value) => value,
        None => {
            (*error_info).setjmp = 0;
            0
        }
    }
}

// ---- Frame MT & primary worker lifecycle ----

// SAFETY: caller guarantees `ppi` and `cpi` are valid and no workers are active.
pub unsafe extern "C-unwind" fn av1_init_frame_mt(ppi: *mut AV1_PRIMARY, cpi: *mut AV1_COMP) {
    (*cpi).mt_info.workers = (*ppi).p_mt_info.workers;
    (*cpi).mt_info.num_workers = (*ppi).p_mt_info.num_workers;
    (*cpi).mt_info.tile_thr_data = (*ppi).p_mt_info.tile_thr_data;
    core::clamp_mod_workers(
        &mut (*cpi).mt_info.num_mod_workers,
        &(*ppi).p_mt_info.num_mod_workers,
        (*cpi).mt_info.num_workers,
    );
}

// SAFETY: caller guarantees `cpi` and `(*cpi).ppi` are valid.
pub unsafe extern "C-unwind" fn av1_init_cdef_worker(cpi: *mut AV1_COMP) {
    if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
        return;
    }
    let p_mt_info = &raw mut (*(*cpi).ppi).p_mt_info;
    let num_cdef_workers = av1_get_num_mod_workers_for_alloc(p_mt_info, MOD_CDEF);
    av1_alloc_cdef_buffers(
        &raw mut (*cpi).common,
        &raw mut (*p_mt_info).cdef_worker,
        &raw mut (*cpi).mt_info.cdef_sync,
        num_cdef_workers,
        1,
    );
    (*cpi).mt_info.cdef_worker = (*p_mt_info).cdef_worker;
}

// SAFETY: caller guarantees `cpi` and `(*cpi).ppi` are valid and `lr_row_sync`
// has at least `num_workers` entries when `sync_range != 0`.
pub unsafe extern "C-unwind" fn av1_init_lr_mt_buffers(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let lr_sync = &raw mut (*cpi).mt_info.lr_row_sync;
    if (*lr_sync).sync_range != 0 {
        if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
            return;
        }
        let last = (*lr_sync)
            .lrworkerdata
            .offset(((*lr_sync).num_workers - 1) as isize);
        (*last).rst_tmpbuf = (*cm).rst_tmpbuf;
        (*last).rlbs = (*cm).rlbs.cast();
    }
}

// SAFETY: caller guarantees `cpi`, `(*cpi).ppi`, and `(*cpi).common.error` are
// valid and no workers are running on `cpi.mt_info`.
pub unsafe extern "C-unwind" fn av1_init_mt_sync(cpi: *mut AV1_COMP, is_first_pass: i32) {
    let cm = &raw mut (*cpi).common;
    let mt_info = &raw mut (*cpi).mt_info;
    let err = (*cm).error;
    if crate::jump::scope((&raw mut (*err).jmp).cast(), || {
        (*err).setjmp = 1;
        if is_first_pass != 0 || (*cpi).oxcf.row_mt {
            let enc_row_mt = &raw mut (*mt_info).enc_row_mt;
            ensure_mutex_initialized(
                &raw mut (*enc_row_mt).mutex_,
                err,
                c"Failed to allocate enc_row_mt->mutex_",
                859,
            );
            ensure_cond_initialized(
                &raw mut (*enc_row_mt).cond_,
                err,
                c"Failed to allocate enc_row_mt->cond_",
                864,
            );
        }
        if is_first_pass == 0 {
            ensure_mutex_initialized(
                &raw mut (*mt_info).gm_sync.mutex_,
                err,
                c"Failed to allocate gm_sync->mutex_",
                874,
            );
            ensure_mutex_initialized(
                &raw mut (*mt_info).tf_sync.mutex_,
                err,
                c"Failed to allocate tf_sync->mutex_",
                882,
            );
            ensure_mutex_initialized(
                &raw mut (*mt_info).cdef_sync.mutex_,
                err,
                c"Failed to allocate cdef_sync->mutex_",
                890,
            );
            let lf_sync = &raw mut (*mt_info).lf_row_sync;
            let sb_rows = core::sb_rows_in_frame((*cm).height >> 2, 7 - 2);
            let p_mt_info = &raw const (*(*cpi).ppi).p_mt_info;
            let num_lf_workers = av1_get_num_mod_workers_for_alloc(p_mt_info, MOD_LPF);
            if core::lf_sync_needs_realloc(
                (*lf_sync).sync_range,
                (*lf_sync).rows,
                (*lf_sync).num_workers,
                sb_rows,
                num_lf_workers,
            ) {
                av1_loop_filter_dealloc(lf_sync);
                av1_loop_filter_alloc(lf_sync, cm, sb_rows, (*cm).width, num_lf_workers);
            }
            ensure_mutex_initialized(
                &raw mut (*mt_info).tpl_row_mt.mutex_,
                err,
                c"Failed to allocate tpl_row_mt->mutex_",
                912,
            );
            if is_restoration_used(cm) != 0 {
                let lr_sync = &raw mut (*mt_info).lr_row_sync;
                let rst_unit_size = (*cpi).sf.lpf_sf.min_lr_unit_size;
                let num_rows_lr = av1_lr_count_units(rst_unit_size, (*cm).height);
                let num_lr_workers = av1_get_num_mod_workers_for_alloc(p_mt_info, MOD_LR);
                let num_planes = av1_num_planes(cm);
                if core::lr_sync_needs_realloc(
                    (*lr_sync).sync_range,
                    (*lr_sync).rows,
                    (*lr_sync).num_workers,
                    (*lr_sync).num_planes,
                    num_rows_lr,
                    num_lr_workers,
                    num_planes,
                ) {
                    av1_loop_restoration_dealloc(lr_sync);
                    av1_loop_restoration_alloc(
                        lr_sync,
                        cm,
                        num_lr_workers,
                        num_rows_lr,
                        num_planes,
                        (*cm).width,
                    );
                }
            }
            ensure_mutex_initialized(
                &raw mut (*mt_info).pack_bs_sync.mutex_,
                err,
                c"Failed to allocate pack_bs_sync->mutex_",
                938,
            );
        }
        (*err).setjmp = 0;
    })
    .is_none()
    {
        (*err).setjmp = 0;
        aom_internal_error_copy(&raw mut (*(*cpi).ppi).error, err);
    }
}

// SAFETY: caller guarantees `p_mt_info` points to a valid
// `PrimaryMultiThreadInfo` and `mod_name` is a valid `MULTI_THREADED_MODULES`
// discriminant (`< 12`).
pub unsafe extern "C-unwind" fn av1_get_num_mod_workers_for_alloc(
    p_mt_info: *const PrimaryMultiThreadInfo,
    mod_name: MULTI_THREADED_MODULES,
) -> i32 {
    core::num_mod_workers_for_alloc(
        &(*p_mt_info).num_mod_workers,
        (*p_mt_info).num_workers,
        mod_name,
    )
}

// SAFETY: caller guarantees `ppi` is valid with `ppi.error.setjmp != 0` and
// `workers`/`tile_thr_data` allocated for `num_workers` entries; no workers
// are running.
pub unsafe extern "C-unwind" fn av1_init_tile_thread_data(
    ppi: *mut AV1_PRIMARY,
    is_first_pass: i32,
) {
    let p_mt_info = &raw mut (*ppi).p_mt_info;
    let err = &raw mut (*ppi).error;
    let is_highbitdepth = i32::from((*ppi).seq_params.use_highbitdepth);
    let num_workers = (*p_mt_info).num_workers;
    let num_enc_workers = av1_get_num_mod_workers_for_alloc(p_mt_info, MOD_ENC);
    core::check_init_tile_thread_invariants(
        !(*p_mt_info).workers.is_null(),
        !(*p_mt_info).tile_thr_data.is_null(),
        num_enc_workers,
        num_workers,
    );

    for i in (0..num_workers).rev() {
        let thread_data = (*p_mt_info).tile_thr_data.offset(i as isize);
        if i > 0 {
            let td = alloc_array_or_err::<ThreadData>(
                1,
                32,
                err,
                c"Failed to allocate td",
                977,
                c"av1_init_tile_thread_data",
            );
            ptr::write_bytes(td, 0, 1);
            (*thread_data).td = td;
            (*thread_data).original_td = td;
            av1_setup_shared_coeff_buffer(
                &raw mut (*ppi).seq_params,
                &raw mut (*td).shared_coeff_buf,
                err,
            );
            (*td).tmp_conv_dst = alloc_array_or_err::<CONV_BUF_TYPE>(
                (1 << 7) * (1 << 7),
                32,
                err,
                c"Failed to allocate td->tmp_conv_dst",
                986,
                c"av1_init_tile_thread_data",
            );
            if i < (*p_mt_info).num_mod_workers[MOD_FP as usize] {
                (*td).firstpass_ctx =
                    av1_alloc_pmc((*ppi).cpi, BLOCK_16X16, &raw mut (*td).shared_coeff_buf);
                if (*td).firstpass_ctx.is_null() {
                    aom_internal_error(
                        err,
                        AOM_CODEC_MEM_ERROR,
                        c"Failed to allocate PICK_MODE_CONTEXT".as_ptr(),
                    );
                }
            }
            (*td).upsample_pred = alloc_array_or_err::<u8>(
                core::upsample_pred_bytes(is_highbitdepth),
                16,
                err,
                c"Failed to allocate td->upsample_pred",
                1000,
                c"av1_init_tile_thread_data",
            );
            if is_first_pass == 0 && i < num_enc_workers {
                if av1_setup_sms_tree((*ppi).cpi, td) != 0 {
                    aom_internal_error(
                        err,
                        AOM_CODEC_MEM_ERROR,
                        c"Failed to allocate SMS tree".as_ptr(),
                    );
                }
                for x in 0..2 {
                    (*td).hash_value_buffer[x] = alloc_array_or_err::<u32>(
                        4096,
                        0,
                        err,
                        c"Failed to allocate td->hash_value_buffer[x]",
                        1013,
                        c"av1_init_tile_thread_data",
                    );
                }
                (*td).counts = calloc_array_or_err::<FRAME_COUNTS>(
                    1,
                    err,
                    c"Failed to allocate td->counts",
                    1018,
                    c"av1_init_tile_thread_data",
                );
                (*td).palette_buffer = alloc_array_or_err::<PALETTE_BUFFER>(
                    1,
                    16,
                    err,
                    c"Failed to allocate td->palette_buffer",
                    1022,
                    c"av1_init_tile_thread_data",
                );
                if (*(*ppi).cpi).oxcf.kf_cfg.key_freq_max != 0 {
                    alloc_obmc_buffers(&raw mut (*td).obmc_buffer, err);
                    alloc_compound_type_rd_buffers(err, &raw mut (*td).comp_rd_buffer);
                    for j in 0..2 {
                        (*td).tmp_pred_bufs[j] = alloc_array_or_err::<u8>(
                            2 * 3 * (1 << 7) * (1 << 7),
                            32,
                            err,
                            c"Failed to allocate td->tmp_pred_bufs[j]",
                            1038,
                            c"av1_init_tile_thread_data",
                        );
                    }
                }
                let plane_types = ((PLANE_TYPES as i32) >> (*ppi).seq_params.monochrome) as usize;
                (*td).pixel_gradient_info = alloc_array_or_err::<PixelLevelGradientInfo>(
                    plane_types * (1 << 7) * (1 << 7),
                    0,
                    err,
                    c"Failed to allocate td->pixel_gradient_info",
                    1045,
                    c"av1_init_tile_thread_data",
                );
                if is_src_var_for_4x4_sub_blocks_caching_enabled((*ppi).cpi) {
                    let sb_size = (*(*(*ppi).cpi).common.seq_params).sb_size;
                    (*td).src_var_info_of_4x4_sub_blocks = alloc_array_or_err::<Block4x4VarInfo>(
                        core::mi_count_in_sb(sb_size),
                        0,
                        err,
                        c"Failed to allocate td->src_var_info_of_4x4_sub_blocks",
                        1055,
                        c"av1_init_tile_thread_data",
                    );
                }
                if u32::from((*(*ppi).cpi).sf.part_sf.partition_search_type) == VAR_BASED_PARTITION
                {
                    (*td).vt64x64 = alloc_array_or_err::<VP64x64>(
                        core::vt64x64_count((*ppi).seq_params.sb_size),
                        0,
                        err,
                        c"Failed to allocate td->vt64x64",
                        1063,
                        c"av1_init_tile_thread_data",
                    );
                }
            }
        }
        if is_first_pass == 0 && (*(*ppi).cpi).oxcf.row_mt && i < num_enc_workers {
            if i == 0 {
                for j in 0..(*ppi).num_fp_contexts as usize {
                    (*(*ppi).parallel_cpi[j]).td.tctx = alloc_array_or_err::<FRAME_CONTEXT>(
                        1,
                        16,
                        err,
                        c"Failed to allocate ppi->parallel_cpi[j]->td.tctx",
                        1073,
                        c"av1_init_tile_thread_data",
                    );
                }
            } else {
                (*(*thread_data).td).tctx = alloc_array_or_err::<FRAME_CONTEXT>(
                    1,
                    16,
                    err,
                    c"Failed to allocate thread_data->td->tctx",
                    1078,
                    c"av1_init_tile_thread_data",
                );
            }
        }
    }
    (*p_mt_info).prev_num_enc_workers = num_enc_workers;
}

// SAFETY: caller guarantees `ppi` is valid with `p_mt_info.num_workers == 0`,
// `ppi.error.setjmp != 0`, and `num_workers >= 0`. Uninitialized `workers`
// elements are written via `winterface.init` before any read.
pub unsafe extern "C-unwind" fn av1_create_workers(ppi: *mut AV1_PRIMARY, num_workers: i32) {
    let p_mt_info = &raw mut (*ppi).p_mt_info;
    let err = &raw mut (*ppi).error;
    let winterface = aom_get_worker_interface();
    let init_fn = (*winterface).init.expect("non-null function pointer");
    let reset_fn = (*winterface).reset.expect("non-null function pointer");
    let sync_fn = (*winterface).sync.expect("non-null function pointer");
    c_assert!(
        (*p_mt_info).num_workers == 0,
        c"p_mt_info->num_workers == 0",
        c"upstream/aom/av1/encoder/ethread.c",
        1091,
        c"av1_create_workers"
    );
    (*p_mt_info).workers = alloc_array_or_err::<AVxWorker>(
        num_workers as usize,
        0,
        err,
        c"Failed to allocate p_mt_info->workers",
        1094,
        c"av1_create_workers",
    );
    (*p_mt_info).tile_thr_data = calloc_array_or_err::<EncWorkerData>(
        num_workers as usize,
        err,
        c"Failed to allocate p_mt_info->tile_thr_data",
        1098,
        c"av1_create_workers",
    );
    for i in 0..num_workers {
        let worker = (*p_mt_info).workers.offset(i as isize);
        let thread_data = (*p_mt_info).tile_thr_data.offset(i as isize);
        init_fn(worker);
        (*worker).thread_name = c"aom enc worker".as_ptr();
        (*thread_data).thread_id = i;
        (*thread_data).start = i;
        if i > 0 && reset_fn(worker) == 0 {
            aom_internal_error(
                err,
                AOM_CODEC_ERROR,
                c"Tile encoder thread creation failed".as_ptr(),
            );
        }
        sync_fn(worker);
        (*p_mt_info).num_workers += 1;
    }
}

// SAFETY: caller guarantees `ppi` is valid and `p_mt_info.workers` has
// `p_mt_info.num_workers` initialized `AVxWorker` entries.
pub unsafe extern "C-unwind" fn av1_terminate_workers(ppi: *mut AV1_PRIMARY) {
    let p_mt_info = &raw mut (*ppi).p_mt_info;
    let end_fn = (*aom_get_worker_interface())
        .end
        .expect("non-null function pointer");
    for t in 0..(*p_mt_info).num_workers {
        end_fn((*p_mt_info).workers.offset(t as isize));
    }
}

// ---- Frame-parallel MT ----

// SAFETY: caller guarantees `ppi` and `oxcf` are valid and no FPMT workers are
// running.
pub unsafe extern "C-unwind" fn av1_check_fpmt_config(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
) -> i32 {
    let cfg = core::FpmtConfig {
        rc_mode: (*oxcf).rc_cfg.mode,
        use_svc: (*ppi).use_svc,
        enable_large_scale_tile: (*oxcf).tile_cfg.enable_large_scale_tile,
        timing_info_present: (*oxcf).dec_model_cfg.timing_info_present,
        mode: (*oxcf).mode,
        error_resilient_mode: (*oxcf).tool_cfg.error_resilient_mode,
        resize_mode: (*oxcf).resize_cfg.resize_mode,
        pass: (*oxcf).pass,
        max_threads: (*oxcf).max_threads,
        fp_mt: (*oxcf).fp_mt,
    };
    if core::is_fpmt_config(&cfg) {
        return 1;
    }
    if (*ppi).num_fp_contexts > 1 {
        for i in 1..(*ppi).num_fp_contexts as usize {
            let cur_frame = (*(*ppi).parallel_cpi[i]).common.cur_frame;
            if !cur_frame.is_null() {
                (*cur_frame).ref_count -= 1;
                (*(*ppi).parallel_cpi[i]).common.cur_frame = ptr::null_mut();
            }
        }
        let cur_gf_index = i32::from((*(*ppi).cpi).gf_frame_index);
        core::reset_gf_group_for_single_context(&mut (*ppi).gf_group, cur_gf_index);
        (*ppi).num_fp_contexts = 1;
    }
    0
}

// SAFETY: caller guarantees `ppi`, `(*ppi).cpi`, and `oxcf` are valid.
pub unsafe extern "C-unwind" fn av1_compute_num_fp_contexts(
    ppi: *mut AV1_PRIMARY,
    oxcf: *mut AV1EncoderConfig,
) -> i32 {
    (*ppi).p_mt_info.num_mod_workers[MOD_FRAME_ENC as usize] = 0;
    if av1_check_fpmt_config(ppi, oxcf) == 0 {
        return 1;
    }
    let cpi = (*ppi).cpi;
    let mi_params = &raw const (*cpi).common.mi_params;
    let seq_params = (*cpi).common.seq_params;
    let is_sb_64 = !cpi.is_null() && (*seq_params).sb_size == BLOCK_64X64;
    let (num_fp_contexts, mod_frame_enc) = core::compute_num_fp_contexts(
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
        (*seq_params).mib_size_log2,
        (*oxcf).frm_dim_cfg.width,
        (*oxcf).frm_dim_cfg.height,
        is_sb_64,
        (*oxcf).max_threads,
        (*oxcf).tile_cfg.tile_columns,
        (*oxcf).tile_cfg.tile_rows,
        (*ppi).num_fp_contexts,
    );
    if num_fp_contexts > 1 {
        (*ppi).p_mt_info.num_mod_workers[MOD_FRAME_ENC as usize] = mod_frame_enc;
    }
    num_fp_contexts
}

// SAFETY: caller guarantees `ppi` and `first_cpi_data` are valid,
// `1 < parallel_frame_count <= ppi.num_fp_contexts`, and no FPMT workers are
// currently active.
#[inline]
unsafe fn prepare_fpmt_workers(
    ppi: *mut AV1_PRIMARY,
    first_cpi_data: *mut AV1_COMP_DATA,
    hook: AVxWorkerHook,
    parallel_frame_count: i32,
) {
    core::check_fpmt_frame_count(
        parallel_frame_count,
        (*ppi).num_fp_contexts,
        1288,
        c"prepare_fpmt_workers",
    );
    let p_mt_info = &raw mut (*ppi).p_mt_info;
    let num_workers = (*p_mt_info).num_workers;
    let mut frame_idx = 0;
    let mut i = 0;
    while i < num_workers {
        let frame_worker = (*p_mt_info).workers.offset(i as isize);
        (*p_mt_info).p_workers[frame_idx as usize] = frame_worker;
        let cur_cpi = (*ppi).parallel_cpi[frame_idx as usize];
        let mt_info = &raw mut (*cur_cpi).mt_info;
        let error = (*cur_cpi).common.error;
        if crate::jump::scope((&raw mut (*error).jmp).cast(), || {
            (*error).setjmp = 1;
            let cm = &raw mut (*cur_cpi).common;
            (*mt_info).workers = (*p_mt_info).workers.offset(i as isize);
            (*mt_info).tile_thr_data = (*p_mt_info).tile_thr_data.offset(i as isize);
            (*mt_info).num_workers = core::compute_num_workers_per_frame(
                num_workers - i,
                parallel_frame_count - frame_idx,
            );
            core::clamp_mod_workers(
                &mut (*mt_info).num_mod_workers,
                &(*p_mt_info).num_mod_workers,
                (*mt_info).num_workers,
            );
            if !(*p_mt_info).cdef_worker.is_null() {
                let cdef_w = (*p_mt_info).cdef_worker.offset(i as isize);
                (*mt_info).cdef_worker = cdef_w;
                (*mt_info).restore_state_buf.cdef_srcbuf = (*cdef_w).srcbuf;
                let num_planes = av1_num_planes(cm) as usize;
                for plane in 0..num_planes {
                    (*mt_info).restore_state_buf.cdef_colbuf[plane] = (*cdef_w).colbuf[plane];
                }
            }
            if is_restoration_used(cm) != 0 {
                let idx = i + (*mt_info).num_workers - 1;
                c_assert!(
                    idx < (*mt_info).lr_row_sync.num_workers,
                    c"idx < mt_info->lr_row_sync.num_workers",
                    c"upstream/aom/av1/encoder/ethread.c",
                    1341,
                    c"prepare_fpmt_workers"
                );
                let lr_w = (*mt_info).lr_row_sync.lrworkerdata.offset(idx as isize);
                (*mt_info).restore_state_buf.rst_tmpbuf = (*lr_w).rst_tmpbuf;
                (*mt_info).restore_state_buf.rlbs = (*lr_w).rlbs.cast();
                (*lr_w).rst_tmpbuf = (*cm).rst_tmpbuf;
                (*lr_w).rlbs = (*cm).rlbs.cast();
            }
            i += (*mt_info).num_workers;
            av1_alloc_cdef_buffers(
                cm,
                &raw mut (*p_mt_info).cdef_worker,
                &raw mut (*mt_info).cdef_sync,
                (*p_mt_info).num_workers,
                0,
            );
            (*frame_worker).hook = hook;
            (*frame_worker).data1 = cur_cpi.cast();
            (*frame_worker).data2 = if frame_idx == 0 {
                first_cpi_data.cast()
            } else {
                (&raw mut (*ppi).parallel_frames_data[(frame_idx - 1) as usize]).cast()
            };
            frame_idx += 1;
            (*error).setjmp = 0;
        })
        .is_none()
        {
            (*error).setjmp = 0;
            restore_workers_after_fpmt(ppi, parallel_frame_count, i);
            aom_internal_error_copy(&raw mut (*ppi).error, error);
        }
    }
    (*p_mt_info).p_num_workers = parallel_frame_count;
}

// SAFETY: caller guarantees `ppi` has `p_num_workers` prepared frame workers
// in `p_mt_info.p_workers`. No `&mut *ppi` reference is held across launches.
#[inline]
unsafe fn launch_fpmt_workers(ppi: *mut AV1_PRIMARY) {
    let winterface = aom_get_worker_interface();
    let execute_fn = (*winterface).execute.expect("non-null function pointer");
    let launch_fn = (*winterface).launch.expect("non-null function pointer");
    let num_workers = (*ppi).p_mt_info.p_num_workers;
    for i in (0..num_workers).rev() {
        let worker = (*ppi).p_mt_info.p_workers[i as usize];
        if i == 0 {
            execute_fn(worker);
        } else {
            launch_fn(worker);
        }
    }
}

// SAFETY: caller guarantees `ppi` is valid, all FPMT workers have finished (or
// were not launched on prepare rollback), and `num_fpmt_workers_prepared`
// equals the sum of `num_workers` across the prepared frames.
#[inline]
unsafe fn restore_workers_after_fpmt(
    ppi: *mut AV1_PRIMARY,
    parallel_frame_count: i32,
    num_fpmt_workers_prepared: i32,
) {
    core::check_fpmt_frame_count(
        parallel_frame_count,
        (*ppi).num_fp_contexts,
        1391,
        c"restore_workers_after_fpmt",
    );
    let p_mt_info = &raw const (*ppi).p_mt_info;
    let mut frame_idx = 0usize;
    let mut i = 0;
    while i < num_fpmt_workers_prepared {
        let cur_cpi = (*ppi).parallel_cpi[frame_idx];
        let mt_info = &raw mut (*cur_cpi).mt_info;
        let cm = &raw const (*cur_cpi).common;
        let num_planes = av1_num_planes(cm) as usize;
        if !(*p_mt_info).cdef_worker.is_null() {
            let cdef_w = (*mt_info).cdef_worker;
            (*cdef_w).srcbuf = (*mt_info).restore_state_buf.cdef_srcbuf;
            for plane in 0..num_planes {
                (*cdef_w).colbuf[plane] = (*mt_info).restore_state_buf.cdef_colbuf[plane];
            }
        }
        if is_restoration_used(cm) != 0 {
            let idx = i + (*mt_info).num_workers - 1;
            c_assert!(
                idx < (*mt_info).lr_row_sync.num_workers,
                c"idx < mt_info->lr_row_sync.num_workers",
                c"upstream/aom/av1/encoder/ethread.c",
                1415,
                c"restore_workers_after_fpmt"
            );
            let lr_w = (*mt_info).lr_row_sync.lrworkerdata.offset(idx as isize);
            (*lr_w).rst_tmpbuf = (*mt_info).restore_state_buf.rst_tmpbuf;
            (*lr_w).rlbs = (*mt_info).restore_state_buf.rlbs.cast();
        }
        frame_idx += 1;
        i += (*mt_info).num_workers;
    }
}

// SAFETY: caller guarantees `ppi` has `p_num_workers` launched frame workers.
// No `&mut *ppi` reference is held across `winterface.sync`.
#[inline]
unsafe fn sync_fpmt_workers(ppi: *mut AV1_PRIMARY, frames_in_parallel_set: i32) {
    let sync_fn = (*aom_get_worker_interface())
        .sync
        .expect("non-null function pointer");
    let num_workers = (*ppi).p_mt_info.p_num_workers;
    let mut error: *const aom_internal_error_info = ptr::null();
    for i in (0..num_workers).rev() {
        let worker = (*ppi).p_mt_info.p_workers[i as usize];
        if sync_fn(worker) == 0 {
            error = (*(*ppi).parallel_cpi[i as usize]).common.error;
        }
    }
    restore_workers_after_fpmt(ppi, frames_in_parallel_set, (*ppi).p_mt_info.num_workers);
    if !error.is_null() {
        aom_internal_error_copy(&raw mut (*ppi).error, error);
    }
}

// SAFETY: invoked by `AVxWorker` with `arg1` = `*mut AV1_COMP` and
// `arg2` = `*mut AV1_COMP_DATA` prepared by `prepare_fpmt_workers`.
unsafe extern "C-unwind" fn get_compressed_data_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    let status = av1_get_compressed_data(arg1.cast::<AV1_COMP>(), arg2.cast::<AV1_COMP_DATA>());
    i32::from(status == 0)
}

// SAFETY: caller guarantees `ppi` and `first_cpi_data` are valid.
pub unsafe extern "C-unwind" fn av1_compress_parallel_frames(
    ppi: *mut AV1_PRIMARY,
    first_cpi_data: *mut AV1_COMP_DATA,
) {
    let mut ref_buffers_used_map = 0;
    let frames_in_parallel_set =
        av1_init_parallel_frame_context(first_cpi_data, ppi, &raw mut ref_buffers_used_map);
    prepare_fpmt_workers(
        ppi,
        first_cpi_data,
        Some(get_compressed_data_hook),
        frames_in_parallel_set,
    );
    launch_fpmt_workers(ppi);
    sync_fpmt_workers(ppi, frames_in_parallel_set);
    for i in 0..frames_in_parallel_set as usize {
        av1_release_scaled_references_fpmt((*ppi).parallel_cpi[i]);
    }
    av1_decrement_ref_counts_fpmt((*(*ppi).cpi).common.buffer_pool, ref_buffers_used_map);
}

// ---- Common worker launch / sync / prepare / accumulate ----

// SAFETY: caller guarantees `mt_info.workers` and `mt_info.tile_thr_data` are
// valid at index `i`, `cpi` is valid, and no workers are currently running.
#[inline]
unsafe fn bind_worker_slot(
    cpi: *mut AV1_COMP,
    i: i32,
    start: i32,
    hook: AVxWorkerHook,
    data2: *mut c_void,
) -> *mut ThreadData {
    let mt_info = &raw mut (*cpi).mt_info;
    let worker = (*mt_info).workers.offset(i as isize);
    let thread_data = (*mt_info).tile_thr_data.offset(i as isize);
    let td = if i == 0 {
        &raw mut (*cpi).td
    } else {
        (*thread_data).original_td
    };
    (*thread_data).td = td;
    (*thread_data).cpi = cpi;
    (*thread_data).thread_id = i;
    (*thread_data).start = start;
    (*worker).hook = hook;
    (*worker).data1 = thread_data.cast();
    (*worker).data2 = data2;
    td
}

// SAFETY: caller guarantees `mt_info.workers` has `num_workers` prepared
// `AVxWorker` entries. No `&mut` references to `mt_info` or `AVxWorker` are
// held across `launch`/`execute`.
#[inline]
unsafe fn launch_workers(mt_info: *mut MultiThreadInfo, num_workers: i32) {
    let winterface = aom_get_worker_interface();
    let execute_fn = (*winterface).execute.expect("non-null function pointer");
    let launch_fn = (*winterface).launch.expect("non-null function pointer");
    let workers = (*mt_info).workers;
    for i in (0..num_workers).rev() {
        let worker = workers.offset(i as isize);
        (*worker).had_error = 0;
        if i == 0 {
            execute_fn(worker);
        } else {
            launch_fn(worker);
        }
    }
}

// SAFETY: caller guarantees `launch_workers(mt_info, num_workers)` has just
// returned and `cm` is valid. No `&mut` references are held across `sync`.
#[inline]
unsafe fn sync_enc_workers(mt_info: *mut MultiThreadInfo, cm: *mut AV1_COMMON, num_workers: i32) {
    let sync_fn = (*aom_get_worker_interface())
        .sync
        .expect("non-null function pointer");
    let workers = (*mt_info).workers;
    let worker_main = workers;
    let mut error_info = if (*worker_main).had_error != 0 {
        Some((*(*worker_main).data1.cast::<EncWorkerData>()).error_info)
    } else {
        None
    };
    for i in (1..num_workers).rev() {
        let worker = workers.offset(i as isize);
        if sync_fn(worker) == 0 {
            error_info = Some((*(*worker).data1.cast::<EncWorkerData>()).error_info);
        }
    }
    if let Some(err) = error_info {
        aom_internal_error_copy((*cm).error, &raw const err);
    }
    let xd = &raw mut (*(*(*worker_main).data1.cast::<EncWorkerData>()).td)
        .mb
        .e_mbd;
    (*xd).error_info = (*cm).error;
}

// SAFETY: caller guarantees `cpi` is valid and `sync_enc_workers` has joined
// all `num_workers` workers.
#[inline]
unsafe fn accumulate_counters_enc_workers(cpi: *mut AV1_COMP, num_workers: i32) {
    let main_td = &raw mut (*cpi).td;
    let cm = &raw mut (*cpi).common;
    let is_intra_only = frame_is_intra_only(cm) != 0;
    let num_planes = av1_num_planes(cm);
    let free_mv_costs = (*cpi).sf.inter_sf.mv_cost_upd_level != INTERNAL_COST_UPD_OFF;
    let free_dv_costs = (*cpi).sf.intra_sf.dv_cost_upd_level != INTERNAL_COST_UPD_OFF;

    for i in (0..num_workers).rev() {
        let worker = (*cpi).mt_info.workers.offset(i as isize);
        let thread_data = (*worker).data1.cast::<EncWorkerData>();
        let td = (*thread_data).td;
        (*cpi).intrabc_used |= (*td).intrabc_used;
        (*cpi).deltaq_used |= (*td).deltaq_used;
        if !is_intra_only {
            av1_accumulate_rtc_counters(cpi, &raw mut (*td).mb);
        }
        (*cpi).palette_pixel_num += (*td).mb.palette_pixels;
        if td != main_td {
            if free_mv_costs {
                aom_free((*td).mv_costs_alloc.cast());
                (*td).mv_costs_alloc = ptr::null_mut();
            }
            if free_dv_costs {
                aom_free((*td).dv_costs_alloc.cast());
                (*td).dv_costs_alloc = ptr::null_mut();
            }
        }
        av1_dealloc_mb_data(&raw mut (*td).mb, num_planes);
        if i > 0 {
            av1_accumulate_frame_counts(&raw mut (*cpi).counts, (*td).counts);
            core::accumulate_rd_opt(&mut (*main_td).rd_counts, &(*td).rd_counts);
            (*main_td).mb.txfm_search_info.txb_split_count = (*main_td)
                .mb
                .txfm_search_info
                .txb_split_count
                .wrapping_add((*td).mb.txfm_search_info.txb_split_count);
        }
    }
}

// SAFETY: caller guarantees `cpi` is valid, `mt_info` has `num_workers`
// workers/thread_data entries, and no workers are currently running.
#[inline]
unsafe fn prepare_enc_workers(cpi: *mut AV1_COMP, hook: AVxWorkerHook, num_workers: i32) {
    let mt_info = &raw mut (*cpi).mt_info;
    let cm = &raw mut (*cpi).common;
    let main_td = &raw mut (*cpi).td;
    let num_planes = av1_num_planes(cm);

    for i in (0..num_workers).rev() {
        let thread_data = (*mt_info).tile_thr_data.offset(i as isize);
        let td = if i == 0 {
            main_td
        } else {
            (*thread_data).original_td
        };
        if !td.is_null() {
            av1_dealloc_mb_data(&raw mut (*td).mb, num_planes);
        }
    }

    for i in (0..num_workers).rev() {
        let td = bind_worker_slot(cpi, i, i, hook, ptr::null_mut());
        (*td).intrabc_used = 0;
        (*td).deltaq_used = 0;
        (*td).abs_sum_level = 0;
        (*td).rd_counts.seg_tmp_pred_cost = [0, 0];

        if td != main_td {
            (*td).mb = (*cpi).td.mb;
            (*td).rd_counts = (*cpi).td.rd_counts;
            (*td).mb.obmc_buffer = (*td).obmc_buffer;
            (*td).mb.intrabc_hash_info.hash_value_buffer = (*td).hash_value_buffer;
            if (*cpi).sf.inter_sf.mv_cost_upd_level != INTERNAL_COST_UPD_OFF {
                (*td).mv_costs_alloc = alloc_array_or_err::<MvCosts>(
                    1,
                    0,
                    (*cm).error,
                    c"Failed to allocate thread_data->td->mv_costs_alloc",
                    1623,
                    c"prepare_enc_workers",
                );
                (*td).mb.mv_costs = (*td).mv_costs_alloc;
                *(*td).mb.mv_costs = *(*cpi).td.mb.mv_costs;
            }
            if (*cpi).sf.intra_sf.dv_cost_upd_level != INTERNAL_COST_UPD_OFF {
                (*td).mb.dv_costs = ptr::null_mut();
                if av1_need_dv_costs(cpi) {
                    (*td).dv_costs_alloc = alloc_array_or_err::<IntraBCMVCosts>(
                        1,
                        0,
                        (*cm).error,
                        c"Failed to allocate thread_data->td->dv_costs_alloc",
                        1635,
                        c"prepare_enc_workers",
                    );
                    (*td).mb.dv_costs = (*td).dv_costs_alloc;
                    *(*td).mb.dv_costs = *(*cpi).td.mb.dv_costs;
                }
            }
        }
        av1_alloc_mb_data(cpi, &raw mut (*td).mb);
        av1_init_rtc_counters(&raw mut (*td).mb);
        (*td).mb.palette_pixels = 0;
        if (*td).counts != &raw mut (*cpi).counts {
            *(*td).counts = (*cpi).counts;
        }
        if i > 0 {
            (*td).mb.palette_buffer = (*td).palette_buffer;
            (*td).mb.comp_rd_buffer = (*td).comp_rd_buffer;
            (*td).mb.tmp_conv_dst = (*td).tmp_conv_dst;
            (*td).mb.upsample_pred = (*td).upsample_pred;
            (*td).mb.tmp_pred_bufs = (*td).tmp_pred_bufs;
            (*td).mb.pixel_gradient_info = (*td).pixel_gradient_info;
            (*td).mb.src_var_info_of_4x4_sub_blocks = (*td).src_var_info_of_4x4_sub_blocks;
            (*td).mb.e_mbd.tmp_conv_dst = (*td).mb.tmp_conv_dst;
            (*td).mb.e_mbd.tmp_upsample_pred = (*td).mb.upsample_pred;
            (*td).mb.e_mbd.tmp_obmc_bufs = (*td).mb.tmp_pred_bufs;
        }
    }
}

// SAFETY: caller guarantees `cpi` is valid, `mt_info` has `num_workers`
// entries, and no workers are currently running.
#[inline]
unsafe fn fp_prepare_enc_workers(cpi: *mut AV1_COMP, hook: AVxWorkerHook, num_workers: i32) {
    let cm = &raw mut (*cpi).common;
    for i in (0..num_workers).rev() {
        let td = bind_worker_slot(cpi, i, i, hook, ptr::null_mut());
        if i > 0 {
            (*td).mb = (*cpi).td.mb;
        }
        av1_alloc_src_diff_buf(cm, &raw mut (*td).mb);
    }
}

// ---- Tile-MT & Row-MT encode entry points ----

// SAFETY: caller guarantees `cpi` and `(*cpi).ppi` are valid.
pub unsafe extern "C-unwind" fn av1_get_max_num_workers(cpi: *const AV1_COMP) -> i32 {
    core::max_num_workers(
        &(*(*cpi).ppi).p_mt_info.num_mod_workers,
        (*cpi).oxcf.max_threads,
    )
}

// SAFETY: caller guarantees `cpi` is valid and `mt_info` workers are idle.
pub unsafe extern "C-unwind" fn av1_encode_tiles_mt(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let mt_info = &raw mut (*cpi).mt_info;
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    c_assert!(
        !(*cpi).tile_data.is_null() || (*cpi).allocated_tiles == 0,
        c"IMPLIES(cpi->tile_data == NULL, cpi->allocated_tiles == 0)",
        c"upstream/aom/av1/encoder/ethread.c",
        1761,
        c"av1_encode_tiles_mt"
    );
    if (*cpi).allocated_tiles != tile_cols * tile_rows {
        av1_alloc_tile_data(cpi);
    }
    av1_init_tile_data(cpi);
    let num_workers = (*mt_info).num_mod_workers[MOD_ENC as usize].min((*mt_info).num_workers);
    prepare_enc_workers(cpi, Some(enc_worker_hook), num_workers);
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, cm, num_workers);
    accumulate_counters_enc_workers(cpi, num_workers);
}

// SAFETY: caller guarantees `acc_counts` and `counts` point to valid,
// non-overlapping `FRAME_COUNTS` values.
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

// SAFETY: caller guarantees `cpi` is valid and no workers are active.
unsafe fn lpf_pipeline_mt_init(cpi: *mut AV1_COMP, num_workers: i32) {
    let cm = &raw mut (*cpi).common;
    let use_loopfilter = is_loopfilter_used(cm);
    let use_superres = av1_superres_scaled(cm);
    let use_cdef = is_cdef_used(cm);
    let use_restoration = is_restoration_used(cm);
    let mt_info = &raw mut (*cpi).mt_info;
    let xd = &raw mut (*cpi).td.mb.e_mbd;
    let skip_apply_postproc_filters = derive_skip_apply_postproc_filters(
        cpi,
        use_loopfilter,
        use_cdef,
        use_superres,
        use_restoration,
    );
    (*mt_info).pipeline_lpf_mt_with_enc = core::should_pipeline_lpf_mt_with_enc(
        (*cpi).oxcf.mode,
        (*cpi).oxcf.speed,
        (*cpi).sf.lpf_sf.lpf_pick,
        (*cpi).oxcf.algo_cfg.loopfilter_control,
        (*(*cpi).ppi).rtc_ref.non_reference_frame,
        (*cm).features.allow_intrabc,
        skip_apply_postproc_filters,
    );
    if (*mt_info).pipeline_lpf_mt_with_enc == 0 {
        return;
    }
    set_postproc_filter_default_params(cm);
    if use_loopfilter == 0 {
        return;
    }
    let method = (*cpi).sf.lpf_sf.lpf_pick;
    core::check_lpf_pipeline_invariants(method, (*cpi).oxcf.algo_cfg.loopfilter_control);
    av1_pick_filter_level((*cpi).source, cpi, method);
    let lf = &raw mut (*cm).lf;
    let plane_end = av1_num_planes(cm);
    let mut planes_to_lf = [0i32; 3];
    if core::lpf_mt_with_enc_enabled(
        (*mt_info).pipeline_lpf_mt_with_enc,
        [(*lf).filter_level[0], (*lf).filter_level[1]],
    ) {
        set_planes_to_loop_filter(lf, planes_to_lf.as_mut_ptr(), 0, plane_end);
        let lpf_opt_level = get_lpf_opt_level(&raw mut (*cpi).sf);
        av1_loop_filter_frame_init(cm, 0, plane_end);
        core::check_lpf_mt_worker_match(
            lpf_opt_level,
            (*mt_info).num_mod_workers[MOD_ENC as usize],
            (*mt_info).num_mod_workers[MOD_LPF as usize],
        );
        loop_filter_frame_mt_init(
            cm,
            0,
            (*cm).mi_params.mi_rows,
            planes_to_lf.as_ptr(),
            (*mt_info).num_mod_workers[MOD_LPF as usize],
            &raw mut (*mt_info).lf_row_sync,
            lpf_opt_level,
            (*(*cm).seq_params).mib_size_log2,
        );
        let lf_sync = &raw mut (*mt_info).lf_row_sync;
        let frame_buf = &raw mut (*(*cm).cur_frame).buf;
        for i in (0..num_workers).rev() {
            let thread_data = (*mt_info).tile_thr_data.offset(i as isize);
            (*thread_data).lf_sync = lf_sync;
            let lf_data = (*lf_sync).lfdata.offset(i as isize);
            (*thread_data).lf_data = lf_data;
            loop_filter_data_reset(lf_data, frame_buf, cm, xd);
        }
    }
}

// SAFETY: caller guarantees `cpi` is valid and `mt_info` workers are idle.
pub unsafe extern "C-unwind" fn av1_encode_tiles_row_mt(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let mt_info = &raw mut (*cpi).mt_info;
    let enc_row_mt = &raw mut (*mt_info).enc_row_mt;
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    let mib_size_log2 = (*(*cm).seq_params).mib_size_log2;
    let sb_rows_in_frame = core::sb_rows_in_frame((*cm).mi_params.mi_rows, mib_size_log2);
    let (max_sb_rows_in_tile, max_sb_cols_in_tile) = core::compute_max_sb_rows_cols(
        tile_rows,
        tile_cols,
        mib_size_log2,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
        &(*cm).tiles.row_start_sb,
        &(*cm).tiles.col_start_sb,
    );
    let alloc_row_mt_mem = core::row_mt_needs_alloc(
        &*enc_row_mt,
        tile_cols,
        tile_rows,
        max_sb_rows_in_tile,
        max_sb_cols_in_tile,
        sb_rows_in_frame,
    );
    let alloc_tile_data = (*cpi).allocated_tiles != tile_cols * tile_rows;
    core::check_tile_data_invariants(
        !(*cpi).tile_data.is_null(),
        (*cpi).allocated_tiles,
        alloc_tile_data,
        alloc_row_mt_mem,
        1952,
        c"av1_encode_tiles_row_mt",
    );
    if alloc_tile_data {
        av1_alloc_tile_data(cpi);
    }
    if alloc_row_mt_mem {
        row_mt_mem_alloc(
            cpi,
            max_sb_rows_in_tile,
            max_sb_cols_in_tile,
            i32::from((*cpi).oxcf.algo_cfg.cdf_update_mode),
        );
    }
    let num_workers = (*mt_info).num_mod_workers[MOD_ENC as usize].min((*mt_info).num_workers);
    lpf_pipeline_mt_init(cpi, num_workers);
    av1_init_tile_data(cpi);

    core::init_thread_id_to_tile_id(
        &mut (*enc_row_mt).thread_id_to_tile_id,
        tile_cols * tile_rows,
        num_workers,
    );
    fill_uninit_i32(
        (*enc_row_mt).num_tile_cols_done,
        sb_rows_in_frame as usize,
        0,
    );
    (*enc_row_mt).row_mt_exit = false;

    for tile_row in 0..tile_rows {
        for tile_col in 0..tile_cols {
            let this_tile = (*cpi)
                .tile_data
                .offset((tile_row * tile_cols + tile_col) as isize);
            let row_mt_sync = &raw mut (*this_tile).row_mt_sync;
            fill_uninit_i32(
                (*row_mt_sync).num_finished_cols,
                max_sb_rows_in_tile as usize,
                -1,
            );
            (*row_mt_sync).next_mi_row = (*this_tile).tile_info.mi_row_start;
            (*row_mt_sync).num_threads_working = 0;
            (*row_mt_sync).intrabc_extra_top_right_sb_delay =
                av1_get_intrabc_extra_top_right_sb_delay(cm);
            av1_inter_mode_data_init(this_tile);
            av1_zero_above_context(
                cm,
                &raw mut (*cpi).td.mb.e_mbd,
                (*this_tile).tile_info.mi_col_start,
                (*this_tile).tile_info.mi_col_end,
                tile_row,
            );
        }
    }
    prepare_enc_workers(cpi, Some(enc_row_mt_worker_hook), num_workers);
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, cm, num_workers);
    if (*cm).delta_q_info.delta_lf_present_flag != 0 {
        update_delta_lf_for_row_mt(cpi);
    }
    accumulate_counters_enc_workers(cpi, num_workers);
}

// SAFETY: caller guarantees `cpi` is valid and `mt_info` workers are idle.
pub unsafe extern "C-unwind" fn av1_fp_encode_tiles_row_mt(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let mt_info = &raw mut (*cpi).mt_info;
    let enc_row_mt = &raw mut (*mt_info).enc_row_mt;
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    let max_mb_rows = core::fp_compute_max_mb_rows(
        tile_rows,
        (*(*cm).seq_params).mib_size_log2,
        (*cpi).fp_block_size,
        (*cm).mi_params.mi_rows,
        &(*cm).tiles.row_start_sb,
    );
    let alloc_row_mt_mem =
        core::fp_row_mt_needs_alloc(&*enc_row_mt, tile_cols, tile_rows, max_mb_rows);
    let alloc_tile_data = (*cpi).allocated_tiles != tile_cols * tile_rows;
    core::check_tile_data_invariants(
        !(*cpi).tile_data.is_null(),
        (*cpi).allocated_tiles,
        alloc_tile_data,
        alloc_row_mt_mem,
        2031,
        c"av1_fp_encode_tiles_row_mt",
    );
    if alloc_tile_data {
        av1_alloc_tile_data(cpi);
    }
    if alloc_row_mt_mem {
        row_mt_mem_alloc(cpi, max_mb_rows, -1, 0);
    }
    av1_init_tile_data(cpi);
    let mut num_workers = if (*mt_info).num_mod_workers[MOD_FP as usize] == 0 {
        av1_fp_compute_num_enc_workers(cpi)
    } else {
        (*mt_info).num_mod_workers[MOD_FP as usize]
    };
    num_workers = num_workers.min((*mt_info).num_workers);

    core::init_thread_id_to_tile_id(
        &mut (*enc_row_mt).thread_id_to_tile_id,
        tile_cols * tile_rows,
        num_workers,
    );
    (*enc_row_mt).firstpass_mt_exit = false;
    for tile_row in 0..tile_rows {
        for tile_col in 0..tile_cols {
            let this_tile = (*cpi)
                .tile_data
                .offset((tile_row * tile_cols + tile_col) as isize);
            let row_mt_sync = &raw mut (*this_tile).row_mt_sync;
            fill_uninit_i32((*row_mt_sync).num_finished_cols, max_mb_rows as usize, -1);
            (*row_mt_sync).next_mi_row = (*this_tile).tile_info.mi_row_start;
            (*row_mt_sync).num_threads_working = 0;
            (*row_mt_sync).intrabc_extra_top_right_sb_delay = 0;
        }
    }
    fp_prepare_enc_workers(cpi, Some(fp_enc_row_mt_worker_hook), num_workers);
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, cm, num_workers);

    let main_td = &raw mut (*cpi).td;
    let num_planes = av1_num_planes(cm);
    for i in (0..num_workers).rev() {
        let td = (*(*mt_info).tile_thr_data.offset(i as isize)).td;
        if td != main_td {
            av1_dealloc_src_diff_buf(&raw mut (*td).mb, num_planes);
        }
    }
}

// ---- TPL row-MT ----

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

// SAFETY: caller guarantees `tpl_mt_sync` points to an initialized
// `AV1TplRowMultiThreadSync` with `r < rows`. Only raw-pointer field
// projections are used across the mutex lock and condvar wait.
pub unsafe extern "C-unwind" fn av1_tpl_row_mt_sync_read(
    tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
    r: i32,
    c: i32,
) {
    let nsync = (*tpl_mt_sync).sync_range;
    if r != 0 {
        let prev = (r - 1) as isize;
        let mutex = (*tpl_mt_sync).mutex_.offset(prev);
        let cond = (*tpl_mt_sync).cond_.offset(prev);
        let finished = (*tpl_mt_sync).num_finished_cols.offset(prev);
        sync_op(SyncOp::MutexLock(mutex));
        while core::row_sync_should_wait(c, *finished, nsync, 0) {
            sync_op(SyncOp::CondWait(cond, mutex));
        }
        sync_op(SyncOp::MutexUnlock(mutex));
    }
}

// SAFETY: caller guarantees `tpl_mt_sync` points to an initialized
// `AV1TplRowMultiThreadSync` with `0 <= r < rows`. Only raw-pointer field
// projections are used across the mutex lock and condvar signal.
pub unsafe extern "C-unwind" fn av1_tpl_row_mt_sync_write(
    tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
    r: i32,
    c: i32,
    cols: i32,
) {
    let nsync = (*tpl_mt_sync).sync_range;
    if let Some(cur) = core::row_sync_write_target(c, cols, nsync, 0) {
        let row = r as isize;
        let mutex = (*tpl_mt_sync).mutex_.offset(row);
        let cond = (*tpl_mt_sync).cond_.offset(row);
        let finished = (*tpl_mt_sync).num_finished_cols.offset(row);
        sync_op(SyncOp::MutexLock(mutex));
        *finished = core::row_sync_advance(*finished, cur);
        sync_op(SyncOp::CondSignal(cond));
        sync_op(SyncOp::MutexUnlock(mutex));
    }
}

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to an initialized
// `EncWorkerData` prepared by `prepare_tpl_workers`. Uses only raw pointer
// projections across the error mutex lock and row unblock calls.
unsafe extern "C-unwind" fn tpl_worker_hook(arg1: *mut c_void, _unused: *mut c_void) -> i32 {
    let thread_data = arg1.cast::<EncWorkerData>();
    let cpi = (*thread_data).cpi;
    let cm = &raw mut (*cpi).common;
    let td = (*thread_data).td;
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let tpl_txfm_stats = &raw mut (*td).tpl_txfm_stats;
    let tpl_tmp_buffers = &raw mut (*td).tpl_tmp_buffers;
    let mi_params = &raw mut (*cm).mi_params;
    let num_active_workers = (*(*cpi).ppi).tpl_data.tpl_mt_sync.num_threads_working;
    let error_info = &raw mut (*thread_data).error_info;
    (*xd).error_info = error_info;
    let tpl_row_mt = &raw mut (*cpi).mt_info.tpl_row_mt;
    let tpl_error_mutex = (*tpl_row_mt).mutex_;

    match crate::jump::scope((&raw mut (*error_info).jmp).cast(), || {
        (*error_info).setjmp = 1;
        let bsize = convert_length_to_bsize(i32::from((*(*cpi).ppi).tpl_data.tpl_bsize_1d));
        let tx_size = max_txsize_lookup[bsize as usize];
        let mi_height = i32::from(mi_size_high[bsize as usize]);
        let mi_rows = (*mi_params).mi_rows;
        av1_init_tpl_txfm_stats(tpl_txfm_stats);
        let mut mi_row = (*thread_data).start * mi_height;
        while mi_row < mi_rows {
            av1_set_mv_row_limits(
                mi_params,
                &raw mut (*x).mv_limits,
                mi_row,
                mi_height,
                (*cpi).oxcf.border_in_pixels,
            );
            let (top, bottom) = core::tpl_edge_distances(mi_row, mi_rows, mi_height);
            (*xd).mb_to_top_edge = top;
            (*xd).mb_to_bottom_edge = bottom;
            av1_mc_flow_dispenser_row(
                cpi,
                tpl_txfm_stats,
                tpl_tmp_buffers,
                x,
                mi_row,
                bsize,
                tx_size,
            );
            mi_row += num_active_workers * mi_height;
        }
        (*error_info).setjmp = 0;
        1
    }) {
        Some(value) => value,
        None => {
            (*error_info).setjmp = 0;
            sync_op(SyncOp::MutexLock(tpl_error_mutex));
            (*tpl_row_mt).tpl_mt_exit = true;
            sync_op(SyncOp::MutexUnlock(tpl_error_mutex));

            let bsize = convert_length_to_bsize(i32::from((*(*cpi).ppi).tpl_data.tpl_bsize_1d));
            let mi_height = i32::from(mi_size_high[bsize as usize]);
            let tpl_sync = &raw mut (*(*cpi).ppi).tpl_data.tpl_mt_sync;
            let sync_write = (*tpl_row_mt)
                .sync_write_ptr
                .expect("non-null function pointer");
            let tplb_cols = core::tpl_cols_in_tile((*mi_params).mi_cols, bsize);
            let mut mi_row = 0;
            let mut tplb_row = 0;
            while mi_row < (*mi_params).mi_rows {
                sync_write(tpl_sync, tplb_row, tplb_cols - 1, tplb_cols);
                mi_row += mi_height;
                tplb_row += 1;
            }
            0
        }
    }
}

// SAFETY: caller guarantees `tpl_sync` is non-null and valid, with no active
// TPL workers referencing it.
pub unsafe extern "C-unwind" fn av1_tpl_dealloc(tpl_sync: *mut AV1TplRowMultiThreadSync) {
    core::check_non_null(
        !tpl_sync.is_null(),
        c"tpl_sync != NULL",
        2234,
        c"av1_tpl_dealloc",
    );
    destroy_row_sync_arrays(
        (*tpl_sync).mutex_,
        (*tpl_sync).cond_,
        (*tpl_sync).num_finished_cols,
        (*tpl_sync).rows,
    );
    tpl_sync.write(core::default_tpl_mt_sync());
}

// SAFETY: caller guarantees `cpi` is valid and `mt_info` workers are idle.
pub unsafe extern "C-unwind" fn av1_mc_flow_dispenser_mt(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let mt_info = &raw mut (*cpi).mt_info;
    let tpl_sync = &raw mut (*(*cpi).ppi).tpl_data.tpl_mt_sync;
    let mb_rows = (*cm).mi_params.mb_rows;
    let num_workers = (*mt_info).num_mod_workers[MOD_TPL as usize].min((*mt_info).num_workers);
    if mb_rows != (*tpl_sync).rows {
        av1_tpl_dealloc(tpl_sync);
        let (mutex_, cond_, num_finished_cols) = alloc_row_sync_arrays(
            mb_rows,
            (*cm).error,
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
        (*tpl_sync).mutex_ = mutex_;
        (*tpl_sync).cond_ = cond_;
        (*tpl_sync).num_finished_cols = num_finished_cols;
        (*tpl_sync).rows = mb_rows;
        (*tpl_sync).sync_range = 1;
    }
    (*tpl_sync).num_threads_working = num_workers;
    (*mt_info).tpl_row_mt.tpl_mt_exit = false;
    fill_uninit_i32((*tpl_sync).num_finished_cols, mb_rows as usize, -1);

    let main_td = &raw mut (*cpi).td;
    for i in (0..num_workers).rev() {
        let td = bind_worker_slot(cpi, i, i, Some(tpl_worker_hook), ptr::null_mut());
        if td != main_td {
            (*td).mb = (*cpi).td.mb;
            av1_init_obmc_buffer(&raw mut (*td).mb.obmc_buffer);
            if !tpl_alloc_temp_buffers(
                &raw mut (*td).tpl_tmp_buffers,
                (*(*cpi).ppi).tpl_data.tpl_bsize_1d,
            ) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    c"Error allocating tpl data".as_ptr(),
                );
            }
            (*td).mb.tmp_conv_dst = (*td).tmp_conv_dst;
            (*td).mb.e_mbd.tmp_conv_dst = (*td).mb.tmp_conv_dst;
            (*td).mb.upsample_pred = (*td).upsample_pred;
            (*td).mb.e_mbd.tmp_upsample_pred = (*td).mb.upsample_pred;
        }
    }
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, cm, num_workers);
    for i in (0..num_workers).rev() {
        let td = (*(*mt_info).tile_thr_data.offset(i as isize)).td;
        if td != main_td {
            tpl_dealloc_temp_buffers(&raw mut (*td).tpl_tmp_buffers);
        }
    }
}

// ---- Temporal Filter MT ----

// SAFETY: caller guarantees `tf_sync` is non-null and valid with no active TF
// workers referencing it.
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

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to an initialized
// `EncWorkerData` prepared by `av1_tf_do_filtering_mt`. Uses only raw pointer
// field projections across mutex locks.
unsafe extern "C-unwind" fn tf_worker_hook(arg1: *mut c_void, _unused: *mut c_void) -> i32 {
    let thread_data = arg1.cast::<EncWorkerData>();
    let cpi = (*thread_data).cpi;
    let td = (*thread_data).td;
    let tf_ctx = &raw mut (*cpi).tf_ctx;
    let tf_sync = &raw mut (*cpi).mt_info.tf_sync;
    let scale = &raw const (*tf_ctx).sf;
    let tf_mutex = (*tf_sync).mutex_;
    let xd = &raw mut (*td).mb.e_mbd;
    let error_info = &raw mut (*thread_data).error_info;
    (*xd).error_info = error_info;

    match crate::jump::scope((&raw mut (*error_info).jmp).cast(), || {
        (*error_info).setjmp = 1;
        let num_planes = av1_num_planes(&raw const (*cpi).common);
        c_assert!(
            (1..=3).contains(&num_planes),
            c"num_planes >= 1 && num_planes <= MAX_MB_PLANE",
            c"upstream/aom/av1/encoder/ethread.c",
            2444,
            c"tf_worker_hook"
        );
        let mut input_buffer = [ptr::null_mut::<u8>(); 3];
        let mut input_mb_mode_info = ptr::null_mut::<*mut MB_MODE_INFO>();
        tf_save_state(
            xd,
            &raw mut input_mb_mode_info,
            input_buffer.as_mut_ptr(),
            num_planes,
        );
        tf_setup_macroblockd(xd, &raw mut (*td).tf_data, scale);
        let mb_rows = (*tf_ctx).mb_rows;
        loop {
            sync_op(SyncOp::MutexLock(tf_mutex));
            let mut next_row = (*tf_sync).next_tf_row;
            let job = core::tf_next_row_job((*tf_sync).tf_mt_exit, &mut next_row, mb_rows);
            if job.is_some() {
                (*tf_sync).next_tf_row = next_row;
            }
            sync_op(SyncOp::MutexUnlock(tf_mutex));
            let Some(current_mb_row) = job else {
                break;
            };
            av1_tf_do_filtering_row(cpi, td, current_mb_row);
        }
        tf_restore_state(
            xd,
            input_mb_mode_info,
            input_buffer.as_mut_ptr(),
            num_planes,
        );
        (*error_info).setjmp = 0;
        1
    }) {
        Some(value) => value,
        None => {
            (*error_info).setjmp = 0;
            sync_op(SyncOp::MutexLock(tf_mutex));
            (*tf_sync).tf_mt_exit = true;
            sync_op(SyncOp::MutexUnlock(tf_mutex));
            0
        }
    }
}

// SAFETY: caller guarantees `cpi` is valid and `mt_info` workers are idle.
pub unsafe extern "C-unwind" fn av1_tf_do_filtering_mt(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let mt_info = &raw mut (*cpi).mt_info;
    let is_highbitdepth = (*cpi).tf_ctx.is_highbitdepth;
    let num_workers = (*mt_info).num_mod_workers[MOD_TF as usize].min((*mt_info).num_workers);
    (*mt_info).tf_sync.next_tf_row = 0;
    (*mt_info).tf_sync.tf_mt_exit = false;

    let main_td = &raw mut (*cpi).td;
    for i in (0..num_workers).rev() {
        let td = bind_worker_slot(cpi, i, i, Some(tf_worker_hook), ptr::null_mut());
        if td != main_td {
            (*td).mb = (*cpi).td.mb;
            av1_init_obmc_buffer(&raw mut (*td).mb.obmc_buffer);
            if !tf_alloc_and_reset_data(
                &raw mut (*td).tf_data,
                (*cpi).tf_ctx.num_pels,
                is_highbitdepth,
            ) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    c"Error allocating temporal filter data".as_ptr(),
                );
            }
            (*td).mb.upsample_pred = (*td).upsample_pred;
            (*td).mb.e_mbd.tmp_upsample_pred = (*td).mb.upsample_pred;
        }
    }
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, cm, num_workers);
    for i in (0..num_workers).rev() {
        let worker = (*mt_info).workers.offset(i as isize);
        let td = (*(*worker).data1.cast::<EncWorkerData>()).td;
        if td != main_td {
            core::tf_accumulate_diff(&mut (*main_td).tf_data.diff, &(*td).tf_data.diff);
        }
    }
    for i in (0..num_workers).rev() {
        let td = (*(*mt_info).tile_thr_data.offset(i as isize)).td;
        if td != main_td {
            tf_dealloc_data(&raw mut (*td).tf_data, is_highbitdepth);
        }
    }
}

// ---- Global Motion MT ----

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to an initialized
// `EncWorkerData` prepared by `av1_global_motion_estimation_mt`. Uses only raw
// pointer field projections across mutex locks.
unsafe extern "C-unwind" fn gm_mt_worker_hook(arg1: *mut c_void, _unused: *mut c_void) -> i32 {
    let thread_data = arg1.cast::<EncWorkerData>();
    let cpi = (*thread_data).cpi;
    let gm_info = &raw mut (*cpi).gm_info;
    let gm_sync = &raw mut (*cpi).mt_info.gm_sync;
    let job_info = &raw mut (*gm_sync).job_info;
    let thread_id = (*thread_data).thread_id;
    let gm_thread_data = &raw mut (*(*thread_data).td).gm_data;
    let gm_mt_mutex = (*gm_sync).mutex_;
    let xd = &raw mut (*(*thread_data).td).mb.e_mbd;
    let error_info = &raw mut (*thread_data).error_info;
    (*xd).error_info = error_info;

    match crate::jump::scope((&raw mut (*error_info).jmp).cast(), || {
        (*error_info).setjmp = 1;
        let mut cur_dir = i32::from((*job_info).thread_id_to_dir[thread_id as usize]);
        let prune = (*cpi).sf.gm_sf.prune_ref_frame_for_gm_search != 0;
        let num_ref_frames = (*gm_info).num_ref_frames;
        let ref_frames = (*gm_info).reference_frames;
        let seg_w = (*gm_info).segment_map_w;
        let seg_h = (*gm_info).segment_map_h;

        loop {
            sync_op(SyncOp::MutexLock(gm_mt_mutex));
            let mut next_frame = (*job_info).next_frame_to_process;
            let early_exit = (*job_info).early_exit;
            let job = core::gm_select_next_job(
                (*gm_sync).gm_mt_exit,
                &num_ref_frames,
                &ref_frames,
                &mut next_frame,
                &early_exit,
                prune,
                &mut cur_dir,
            );
            (*job_info).next_frame_to_process = next_frame;
            sync_op(SyncOp::MutexUnlock(gm_mt_mutex));

            let Some(ref_buf_idx) = job else {
                break;
            };
            av1_compute_gm_for_valid_ref_frames(
                cpi,
                error_info,
                (&raw mut (*gm_info).ref_buf).cast::<*mut YV12_BUFFER_CONFIG>(),
                ref_buf_idx,
                (&raw mut (*gm_thread_data).motion_models).cast(),
                (*gm_thread_data).segment_map,
                seg_w,
                seg_h,
            );
            sync_op(SyncOp::MutexLock(gm_mt_mutex));
            let wmtype = (*cpi).common.global_motion[ref_buf_idx as usize].wmtype;
            if core::gm_should_early_exit(prune, wmtype) {
                (*job_info).early_exit[cur_dir as usize] = 1;
            }
            sync_op(SyncOp::MutexUnlock(gm_mt_mutex));
        }
        (*error_info).setjmp = 0;
        1
    }) {
        Some(value) => value,
        None => {
            (*error_info).setjmp = 0;
            sync_op(SyncOp::MutexLock(gm_mt_mutex));
            (*gm_sync).gm_mt_exit = true;
            sync_op(SyncOp::MutexUnlock(gm_mt_mutex));
            0
        }
    }
}

// SAFETY: caller guarantees `cpi` is valid and `mt_info` workers are idle.
pub unsafe extern "C-unwind" fn av1_global_motion_estimation_mt(cpi: *mut AV1_COMP) {
    let mt_info = &raw mut (*cpi).mt_info;
    let job_info = &raw mut (*mt_info).gm_sync.job_info;
    job_info.write(core::default_gm_job_info());
    let num_workers = core::compute_gm_workers(
        (*cpi).gm_info.num_ref_frames,
        (*cpi).sf.gm_sf.prune_ref_frame_for_gm_search != 0,
        (*mt_info).num_workers,
    );
    core::assign_thread_to_dir(&mut (*job_info).thread_id_to_dir, num_workers);
    (*mt_info).gm_sync.gm_mt_exit = false;

    let main_td = &raw mut (*cpi).td;
    for i in (0..num_workers).rev() {
        let td = bind_worker_slot(cpi, i, i, Some(gm_mt_worker_hook), ptr::null_mut());
        if td != main_td {
            gm_alloc_data(cpi, &raw mut (*td).gm_data);
        }
    }
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, &raw mut (*cpi).common, num_workers);
    for j in 0..num_workers {
        let td = (*(*mt_info).tile_thr_data.offset(j as isize)).td;
        if td != main_td {
            gm_dealloc_data(&raw mut (*td).gm_data);
        }
    }
}

// ---- All-intra MB Wiener variance MT ----

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to an initialized
// `EncWorkerData` prepared by `av1_calc_mb_wiener_var_mt`. Uses only raw
// pointer field projections across mutex locks.
unsafe extern "C-unwind" fn cal_mb_wiener_var_hook(arg1: *mut c_void, _unused: *mut c_void) -> i32 {
    let thread_data = arg1.cast::<EncWorkerData>();
    let cpi = (*thread_data).cpi;
    let td = (*thread_data).td;
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let bsize = (*cpi).weber_bsize;
    let mb_step = i32::from(mi_size_wide[bsize as usize]);
    let intra_row_mt_sync = &raw mut (*(*cpi).ppi).intra_row_mt_sync;
    let enc_row_mt = &raw mut (*cpi).mt_info.enc_row_mt;
    let enc_row_mt_mutex = (*enc_row_mt).mutex_;
    let error_info = &raw mut (*thread_data).error_info;
    (*xd).error_info = error_info;

    match crate::jump::scope((&raw mut (*error_info).jmp).cast(), || {
        (*error_info).setjmp = 1;
        let mut src_diff = Aligned32([0i16; 1024]);
        let mut coeff = Aligned32([0 as tran_low_t; 1024]);
        let mut qcoeff = Aligned32([0 as tran_low_t; 1024]);
        let mut dqcoeff = Aligned32([0 as tran_low_t; 1024]);
        let mut sum_rec_distortion = 0.0f64;
        let mut sum_est_rate = 0.0f64;
        let mi_rows = (*cpi).common.mi_params.mi_rows;

        loop {
            sync_op(SyncOp::MutexLock(enc_row_mt_mutex));
            let job = if (*enc_row_mt).mb_wiener_mt_exit {
                None
            } else {
                let mut next_mi_row = (*intra_row_mt_sync).next_mi_row;
                let mut working = (*intra_row_mt_sync).num_threads_working;
                let res = core::next_row_job(&mut next_mi_row, &mut working, mi_rows, mb_step);
                if res.is_some() {
                    (*intra_row_mt_sync).next_mi_row = next_mi_row;
                    (*intra_row_mt_sync).num_threads_working = working;
                }
                res
            };
            sync_op(SyncOp::MutexUnlock(enc_row_mt_mutex));
            let Some(current_mi_row) = job else {
                break;
            };
            av1_calc_mb_wiener_var_row(
                cpi,
                x,
                xd,
                current_mi_row,
                src_diff.0.as_mut_ptr(),
                coeff.0.as_mut_ptr(),
                qcoeff.0.as_mut_ptr(),
                dqcoeff.0.as_mut_ptr(),
                &raw mut sum_rec_distortion,
                &raw mut sum_est_rate,
                (*td).wiener_tmp_pred_buf,
            );
            sync_op(SyncOp::MutexLock(enc_row_mt_mutex));
            (*intra_row_mt_sync).num_threads_working -= 1;
            sync_op(SyncOp::MutexUnlock(enc_row_mt_mutex));
        }
        (*error_info).setjmp = 0;
        1
    }) {
        Some(value) => value,
        None => {
            (*error_info).setjmp = 0;
            sync_op(SyncOp::MutexLock(enc_row_mt_mutex));
            (*enc_row_mt).mb_wiener_mt_exit = true;
            sync_op(SyncOp::MutexUnlock(enc_row_mt_mutex));

            let mi_params = &raw const (*cpi).common.mi_params;
            let mt_unit_cols = core::wiener_mt_unit_cols((*mi_params).mi_cols);
            let sync_write = (*cpi)
                .mt_info
                .intra_mt
                .intra_sync_write_ptr
                .expect("non-null function pointer");
            let mut mi_row = 0;
            let mut mt_thread_id = 0;
            while mi_row < (*mi_params).mi_rows {
                sync_write(
                    intra_row_mt_sync,
                    mt_thread_id,
                    mt_unit_cols - 1,
                    mt_unit_cols,
                );
                mi_row += mb_step;
                mt_thread_id += 1;
            }
            0
        }
    }
}

// SAFETY: caller guarantees `cpi` is valid and `mt_info` workers are idle.
pub unsafe extern "C-unwind" fn av1_calc_mb_wiener_var_mt(
    cpi: *mut AV1_COMP,
    num_workers: i32,
    _sum_rec_distortion: *mut f64,
    _sum_est_rate: *mut f64,
) {
    let cm = &raw mut (*cpi).common;
    let mt_info = &raw mut (*cpi).mt_info;
    let intra_row_mt_sync = &raw mut (*(*cpi).ppi).intra_row_mt_sync;
    let mi_rows = (*cm).mi_params.mi_rows;
    row_mt_sync_mem_alloc(intra_row_mt_sync, cm, mi_rows);
    (*intra_row_mt_sync).intrabc_extra_top_right_sb_delay = 0;
    (*intra_row_mt_sync).num_threads_working = num_workers;
    (*intra_row_mt_sync).next_mi_row = 0;
    fill_uninit_i32((*intra_row_mt_sync).num_finished_cols, mi_rows as usize, -1);
    (*mt_info).enc_row_mt.mb_wiener_mt_exit = false;

    let main_td = &raw mut (*cpi).td;
    for i in (0..num_workers).rev() {
        let td = bind_worker_slot(cpi, i, 0, Some(cal_mb_wiener_var_hook), ptr::null_mut());
        if td != main_td {
            (*td).mb = (*cpi).td.mb;
            av1_alloc_mb_wiener_var_pred_buf(cm, td);
        }
    }
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, cm, num_workers);
    av1_row_mt_sync_mem_dealloc(intra_row_mt_sync);
    for j in 0..num_workers {
        let td = (*(*mt_info).tile_thr_data.offset(j as isize)).td;
        if td != main_td {
            av1_dealloc_mb_wiener_var_pred_buf(td);
        }
    }
}

// ---- Bitstream packing MT ----

// SAFETY: invoked by `AVxWorker` with `arg1` = `*mut EncWorkerData` and
// `arg2` = `*mut PackBSParams` (array of length `num_tiles`) prepared by
// `av1_write_tile_obu_mt`. Uses only raw pointer projections across locks.
unsafe extern "C-unwind" fn pack_bs_worker_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    let thread_data = arg1.cast::<EncWorkerData>();
    let pack_bs_params = arg2.cast::<PackBSParams>();
    let cpi = (*thread_data).cpi;
    let cm = &raw const (*cpi).common;
    let pack_bs_sync = &raw mut (*cpi).mt_info.pack_bs_sync;
    let num_tiles = (*cm).tiles.cols * (*cm).tiles.rows;
    let pack_bs_mutex = (*pack_bs_sync).mutex_;
    let td = (*thread_data).td;
    let xd = &raw mut (*td).mb.e_mbd;
    let error_info = &raw mut (*thread_data).error_info;
    (*xd).error_info = error_info;

    match crate::jump::scope((&raw mut (*error_info).jmp).cast(), || {
        (*error_info).setjmp = 1;
        loop {
            sync_op(SyncOp::MutexLock(pack_bs_mutex));
            let mut next_job = (*pack_bs_sync).next_job_idx;
            let job = core::next_pack_bs_job_index(
                (*pack_bs_sync).pack_bs_mt_exit,
                &mut next_job,
                num_tiles,
            )
            .map(|idx| {
                let entry = (&raw const (*pack_bs_sync).pack_bs_tile_order)
                    .cast::<PackBSTileOrder>()
                    .add(idx);
                i32::from((*entry).tile_idx)
            });
            (*pack_bs_sync).next_job_idx = next_job;
            sync_op(SyncOp::MutexUnlock(pack_bs_mutex));

            let Some(tile_idx) = job else {
                break;
            };
            let this_tile = (*cpi).tile_data.offset(tile_idx as isize);
            (*td).mb.e_mbd.tile_ctx = &raw mut (*this_tile).tctx;
            av1_pack_tile_info(cpi, td, pack_bs_params.offset(tile_idx as isize));
        }
        (*error_info).setjmp = 0;
        1
    }) {
        Some(value) => value,
        None => {
            (*error_info).setjmp = 0;
            sync_op(SyncOp::MutexLock(pack_bs_mutex));
            (*pack_bs_sync).pack_bs_mt_exit = true;
            sync_op(SyncOp::MutexUnlock(pack_bs_mutex));
            0
        }
    }
}

// SAFETY: caller guarantees `cpi`, `dst` (at least `dst_size > 0` writable
// bytes), `total_size`, `saved_wb`, `fh_info`, `largest_tile_id`,
// `max_tile_size`, `obu_header_size`, and `tile_data_start` are valid, and
// `mt_info` workers are idle.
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
    let cm = &raw mut (*cpi).common;
    let mt_info = &raw mut (*cpi).mt_info;
    let num_tiles = ((*cm).tiles.cols * (*cm).tiles.rows) as usize;
    let num_tg = (*cpi).num_tg;

    let mut pack_bs_params = [core::default_pack_bs_params(); 512];
    let mut tile_size_arr = [0u32; 512];
    // Derive one base pointer into `tile_size_arr` and never touch `tile_size_arr`
    // directly while `pack_bs_params` or workers hold pointers into it.
    let tile_size_base = tile_size_arr.as_mut_ptr();
    for tile_idx in 0..(MAX_TILES as usize) {
        pack_bs_params[tile_idx].total_size = tile_size_base.add(tile_idx);
    }

    // Collect `TileInfo` values before launching workers so safe core routines
    // plan tile-group sizes and buffer chunks without raw-pointer aliasing.
    let mut tile_infos = [TileInfo {
        mi_row_start: 0,
        mi_row_end: 0,
        mi_col_start: 0,
        mi_col_end: 0,
        tile_row: 0,
        tile_col: 0,
    }; 512];
    for (idx, slot) in tile_infos[..num_tiles].iter_mut().enumerate() {
        *slot = (*(*cpi).tile_data.add(idx)).tile_info;
    }

    let mut tg_size_mi = [0i32; 512];
    let tg_size_in_tiles = core::init_pack_bs_tile_metadata(
        &mut pack_bs_params[..num_tiles],
        &tile_infos[..num_tiles],
        num_tg,
        saved_wb,
        obu_extn_header,
        &mut tg_size_mi,
    );
    c_assert!(
        dst_size > 0,
        c"dst_size > 0",
        c"upstream/aom/av1/encoder/ethread.c",
        3013,
        c"init_tile_pack_bs_params"
    );

    let xd = &raw mut (*cpi).td.mb.e_mbd;
    let frame_size_mi = (*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols;
    let mut tg_buf_size = [0usize; 512];
    let mut tg_start_offsets = [0usize; 512];
    let mut remain_buf_size = dst_size;
    let mut tile_dst_offset = 0usize;
    let mut first_tile_idx = 0usize;
    for tg_idx in 0..num_tg as usize {
        let is_last_tg = tg_idx as i32 == num_tg - 1;
        let tg_chunk = core::bs_chunk_size(
            tg_size_mi[tg_idx],
            frame_size_mi,
            &mut remain_buf_size,
            dst_size,
            is_last_tg,
        );
        tg_start_offsets[tg_idx] = tile_dst_offset;
        let tg_dst = dst.add(tile_dst_offset);
        let p = &mut pack_bs_params[first_tile_idx];
        p.dst = tg_dst;
        p.tile_data_curr = tg_dst;
        av1_write_obu_tg_tile_headers(cpi, xd, p as *mut PackBSParams, first_tile_idx as i32);
        tile_dst_offset = tile_dst_offset.wrapping_add(tg_chunk);
        tg_buf_size[tg_idx] = tg_chunk.wrapping_sub(p.curr_tg_hdr_size as usize);
        first_tile_idx += tg_size_in_tiles as usize;
    }

    let mut tile_dst_offsets = [0usize; 512];
    core::plan_pack_bs_tile_buffers(
        &mut pack_bs_params[..num_tiles],
        &tg_size_mi,
        &tg_buf_size,
        &tg_start_offsets,
        &mut tile_dst_offsets,
    );
    let mut cur_tile_data_curr = dst;
    for (idx, p) in pack_bs_params[..num_tiles].iter_mut().enumerate() {
        if p.new_tg != 0 {
            cur_tile_data_curr = p.tile_data_curr;
        } else {
            p.dst = dst.add(tile_dst_offsets[idx]);
            p.tile_data_curr = cur_tile_data_curr;
        }
    }

    // Prepare workers and sort tile packing order descending by `abs_sum_level`.
    let params_ptr = pack_bs_params.as_mut_ptr();
    let main_td = &raw mut (*cpi).td;
    for i in (0..num_workers).rev() {
        let td = bind_worker_slot(cpi, i, i, Some(pack_bs_worker_hook), params_ptr.cast());
        if td != main_td {
            (*td).mb = (*cpi).td.mb;
        }
        av1_reset_pack_bs_thread_data(td);
    }
    let pack_bs_sync = &raw mut (*mt_info).pack_bs_sync;
    (*pack_bs_sync).next_job_idx = 0;
    (*pack_bs_sync).pack_bs_mt_exit = false;
    for tile_idx in 0..num_tiles {
        (*pack_bs_sync).pack_bs_tile_order[tile_idx] = PackBSTileOrder {
            abs_sum_level: (*(*cpi).tile_data.add(tile_idx)).abs_sum_level,
            tile_idx: tile_idx as u16,
        };
    }
    core::sort_pack_bs_tile_order(slice::from_raw_parts_mut(
        (&raw mut (*pack_bs_sync).pack_bs_tile_order).cast(),
        num_tiles,
    ));

    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, cm, num_workers);

    // Compact tile bitstreams in tile order and accumulate thread data.
    let mut curr_tg_data_size = 0usize;
    let mut is_first_tg = 1;
    let mut curr_tg_start = dst;
    let mut src_offset = 0usize;
    let mut dst_offset = 0usize;
    for tile_idx in 0..num_tiles {
        let p = params_ptr.add(tile_idx);
        let mut tile_size = 0u32;
        if (*p).new_tg != 0 {
            curr_tg_start = dst.add(*total_size as usize);
            curr_tg_data_size = (*p).curr_tg_hdr_size as usize;
            *tile_data_start = (*tile_data_start).offset((*p).curr_tg_hdr_size as isize);
            *obu_header_size = (*p).obu_header_size;
        }
        curr_tg_data_size = curr_tg_data_size.wrapping_add(core::pack_bs_tile_group_contribution(
            (*p).buf.size,
            (*p).is_last_tile_in_tg,
        ));
        if (*p).buf.size > *max_tile_size as usize {
            *largest_tile_id = tile_idx as i32;
            *max_tile_size = (*p).buf.size as u32;
        }
        tile_size = tile_size.wrapping_add(((*p).buf.size as u32).wrapping_add(*(*p).total_size));
        if tile_idx != 0 {
            ptr::copy(dst.add(src_offset), dst.add(dst_offset), tile_size as usize);
        }
        if (*p).is_last_tile_in_tg != 0 {
            av1_write_last_tile_info(
                cpi,
                fh_info,
                (*p).saved_wb,
                &raw mut curr_tg_data_size,
                curr_tg_start,
                &raw mut tile_size,
                tile_data_start,
                largest_tile_id,
                &raw mut is_first_tg,
                *obu_header_size,
                (*p).obu_extn_header,
            );
        }
        src_offset = src_offset.wrapping_add((*p).tile_buf_size);
        dst_offset = dst_offset.wrapping_add(tile_size as usize);
        *total_size = (*total_size).wrapping_add(tile_size);
    }
    for idx in (0..num_workers).rev() {
        let td = (*(*mt_info).tile_thr_data.offset(idx as isize)).td;
        av1_accumulate_pack_bs_thread_data(cpi, td);
    }
}

// ---- CDEF MSE search MT ----

// SAFETY: caller guarantees `cdef_sync` is non-null and valid with no active
// CDEF workers referencing it.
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

// SAFETY: invoked by `AVxWorker` with `arg1` = `*mut EncWorkerData` and
// `arg2` = `*mut AV1CdefSync` prepared by `av1_cdef_mse_calc_frame_mt`. Uses
// only raw pointer field projections across mutex locks.
unsafe extern "C-unwind" fn cdef_filter_block_worker_hook(
    arg1: *mut c_void,
    arg2: *mut c_void,
) -> i32 {
    let thread_data = arg1.cast::<EncWorkerData>();
    let cdef_sync = arg2.cast::<AV1CdefSync>();
    let cdef_mutex = (*cdef_sync).mutex_;
    let error_info = &raw mut (*thread_data).error_info;
    let cpi = (*thread_data).cpi;
    let cdef_search_ctx = (*cpi).cdef_search_ctx;
    let adaptive_cdef_mode = (*cpi).sf.lpf_sf.adaptive_cdef_mode;

    match crate::jump::scope((&raw mut (*error_info).jmp).cast(), || {
        (*error_info).setjmp = 1;
        let nvfb = (*cdef_search_ctx).nvfb;
        let nhfb = (*cdef_search_ctx).nhfb;
        let mi_params = (*cdef_search_ctx).mi_params;
        loop {
            sync_op(SyncOp::MutexLock(cdef_mutex));
            let mut fbr = (*cdef_sync).fbr;
            let mut fbc = (*cdef_sync).fbc;
            let mut end_of_frame = (*cdef_sync).end_of_frame;
            let mut sb_count = (*cdef_search_ctx).sb_count;
            let job = core::cdef_select_next_block(
                (*cdef_sync).cdef_mt_exit,
                &mut fbr,
                &mut fbc,
                &mut end_of_frame,
                &mut sb_count,
                nvfb,
                nhfb,
                |r, c| cdef_sb_skip(mi_params, r, c) != 0,
            );
            (*cdef_sync).fbr = fbr;
            (*cdef_sync).fbc = fbc;
            (*cdef_sync).end_of_frame = end_of_frame;
            (*cdef_search_ctx).sb_count = sb_count;
            sync_op(SyncOp::MutexUnlock(cdef_mutex));

            let Some((cur_fbr, cur_fbc, cur_sb_count)) = job else {
                break;
            };
            av1_cdef_mse_calc_block(
                cdef_search_ctx,
                error_info,
                cur_fbr,
                cur_fbc,
                cur_sb_count,
                adaptive_cdef_mode,
            );
        }
        (*error_info).setjmp = 0;
        1
    }) {
        Some(value) => value,
        None => {
            (*error_info).setjmp = 0;
            sync_op(SyncOp::MutexLock(cdef_mutex));
            (*cdef_sync).cdef_mt_exit = true;
            sync_op(SyncOp::MutexUnlock(cdef_mutex));
            0
        }
    }
}

// SAFETY: caller guarantees `cpi` is valid, `cdef_sync.mutex_` was initialized
// by `av1_init_mt_sync`, and `mt_info` workers are idle.
pub unsafe extern "C-unwind" fn av1_cdef_mse_calc_frame_mt(cpi: *mut AV1_COMP) {
    let mt_info = &raw mut (*cpi).mt_info;
    let cdef_sync = &raw mut (*mt_info).cdef_sync;
    let num_workers = (*mt_info).num_mod_workers[MOD_CDEF_SEARCH as usize];
    core::cdef_reset_state(
        &mut (*cdef_sync).end_of_frame,
        &mut (*cdef_sync).fbr,
        &mut (*cdef_sync).fbc,
        &mut (*cdef_sync).cdef_mt_exit,
    );
    for i in (0..num_workers).rev() {
        let worker = (*mt_info).workers.offset(i as isize);
        let thread_data = (*mt_info).tile_thr_data.offset(i as isize);
        (*thread_data).cpi = cpi;
        (*worker).hook = Some(cdef_filter_block_worker_hook);
        (*worker).data1 = thread_data.cast();
        (*worker).data2 = cdef_sync.cast();
    }
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, &raw mut (*cpi).common, num_workers);
}

// ---- Module worker-count computation ----

// SAFETY: caller guarantees `cpi`, `(*cpi).ppi`, and `(*cpi).common.seq_params`
// are valid.
pub unsafe extern "C-unwind" fn av1_compute_num_workers_for_mt(cpi: *mut AV1_COMP) {
    let cm = &raw const (*cpi).common;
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
        frame_enc_workers: (*(*cpi).ppi).p_mt_info.num_mod_workers[MOD_FRAME_ENC as usize],
    };
    let (counts, weber_bsize) = core::compute_all_mod_workers(&inputs);
    (*(*cpi).ppi).p_mt_info.num_mod_workers = counts;
    if let Some(bsize) = weber_bsize {
        (*cpi).weber_bsize = bsize;
    }
}

#[cfg(test)]
mod tests {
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
}
