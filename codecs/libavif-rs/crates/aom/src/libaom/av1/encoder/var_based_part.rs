/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/var_based_part.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::cell::Cell;
use core::mem::size_of;
use core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::{
    av1_num_planes, frame_is_intra_only, get_alloc_mi_idx, get_mi_grid_idx, get_ref_scale_factors,
    get_ref_scale_factors_const,
};
use crate::av1::common::blockd::is_cur_buf_hbd;
use crate::av1::common::mv::kZeroMv;
use crate::av1::common::reconinter::{av1_setup_pre_planes, setup_pred_plane};
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::encoder::av1_noise_estimate::av1_noise_estimate_extract_level;
use crate::av1::encoder::encodeframe::av1_get_perpixel_variance_facade;
use crate::av1::encoder::encodeframe_utils::av1_set_fixed_partitioning;
use crate::av1::encoder::encoder::{get_ref_frame_yv12_buf, set_ref_ptrs};
use crate::av1::encoder::mcomp::{
    av1_int_pro_motion_estimation, av1_set_subpel_mv_search_range, get_buf_from_fullmv,
};
use crate::av1::encoder::rd::av1_get_scaled_ref_frame;
use crate::av1::encoder::reconinter_enc::av1_enc_build_inter_predictor;
use crate::av1::encoder::types::*;
use crate::types::*;

pub type PART_EVAL_STATUS = u8;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct variance_node {
    pub part_variances: *mut VPVariance,
    pub split: [*mut VPartVar; 4],
}
pub const PART_EVAL_ONLY_SPLIT: u32 = 1;
pub const PART_EVAL_ONLY_NONE: u32 = 2;
pub const PART_EVAL_ALL: u32 = 0;

#[forbid(unsafe_code)]
mod core_impl {
    use super::{PART_EVAL_ALL, PART_EVAL_ONLY_NONE, PART_EVAL_ONLY_SPLIT, PART_EVAL_STATUS};
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::blockd::{get_partition_subsize, get_plane_block_size};
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_wide,
    };
    use crate::av1::common::mv::core::{clamp_mv, get_fullmv_from_mv, get_mv_from_fullmv};
    use crate::av1::common::mv::kZeroFullMv;
    use crate::av1::common::quant_common::av1_ac_quant_QTX;
    use crate::av1::encoder::aq_cyclicrefresh::cyclic_refresh_segment_id_boosted;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    const ZERO_VPARTVAR: VPartVar = VPartVar {
        sum_square_error: 0,
        sum_error: 0,
        log2_count: 0,
        variance: 0,
    };

    const ZERO_VPVARIANCE: VPVariance = VPVariance {
        none: ZERO_VPARTVAR,
        horz: [ZERO_VPARTVAR; 2],
        vert: [ZERO_VPARTVAR; 2],
    };

    #[derive(Clone, Copy)]
    pub(super) struct SubTree64 {
        pub(super) b64: VPVariance,
        pub(super) b32: [VPVariance; 4],
        pub(super) b16: [[VPVariance; 4]; 4],
        pub(super) b8_none: [[[VPartVar; 4]; 4]; 4],
    }

    pub(super) struct VarTree {
        pub(super) root_128: VPVariance,
        pub(super) sub64: [SubTree64; 4],
    }

    impl VarTree {
        #[inline]
        pub(super) fn new() -> Self {
            Self {
                root_128: ZERO_VPVARIANCE,
                sub64: [SubTree64 {
                    b64: ZERO_VPVARIANCE,
                    b32: [ZERO_VPVARIANCE; 4],
                    b16: [[ZERO_VPVARIANCE; 4]; 4],
                    b8_none: [[[ZERO_VPARTVAR; 4]; 4]; 4],
                }; 4],
            }
        }
    }

    #[inline(always)]
    pub(super) fn make_vpartvar(s2: u32, s: i32, c: i32) -> VPartVar {
        VPartVar {
            sum_square_error: s2,
            sum_error: s,
            log2_count: c,
            variance: 0,
        }
    }

    #[inline(always)]
    pub(super) fn compute_variance(v: &mut VPartVar) -> i32 {
        let var = (256u32.wrapping_mul(
            v.sum_square_error
                .wrapping_sub(((v.sum_error as i64 * v.sum_error as i64) >> v.log2_count) as u32),
        ) >> v.log2_count) as i32;
        v.variance = var;
        var
    }

    #[inline(always)]
    pub(super) fn sum_2_variances(a: VPartVar, b: VPartVar) -> VPartVar {
        c_assert!(
            a.log2_count == b.log2_count,
            c"a->log2_count == b->log2_count",
            c"upstream/aom/av1/encoder/var_based_part.c",
            119,
            c"sum_2_variances"
        );
        make_vpartvar(
            a.sum_square_error.wrapping_add(b.sum_square_error),
            a.sum_error + b.sum_error,
            a.log2_count + 1,
        )
    }

    #[inline(always)]
    pub(super) fn fill_variance_node(split: [VPartVar; 4]) -> VPVariance {
        let h0 = sum_2_variances(split[0], split[1]);
        let h1 = sum_2_variances(split[2], split[3]);
        let v0 = sum_2_variances(split[0], split[2]);
        let v1 = sum_2_variances(split[1], split[3]);
        let none = sum_2_variances(v0, v1);
        VPVariance {
            none,
            horz: [h0, h1],
            vert: [v0, v1],
        }
    }

    #[inline(always)]
    pub(super) fn all_blks_inside(
        x16_idx: i32,
        y16_idx: i32,
        pixels_wide: i32,
        pixels_high: i32,
    ) -> bool {
        let mut all_inside = true;
        for idx in 0..4 {
            all_inside &= x16_idx + ((idx & 0x1) << 3) < pixels_wide;
            all_inside &= y16_idx + ((idx >> 0x1) << 3) < pixels_high;
        }
        all_inside
    }

    #[inline(always)]
    pub(super) fn get_part_eval_based_on_sub_blk_var(
        b8_none: &mut [VPartVar; 4],
        threshold16: i64,
    ) -> PART_EVAL_STATUS {
        let mut max_8x8_var = 0i32;
        let mut min_8x8_var = i32::MAX;
        for v in b8_none.iter_mut() {
            let this_var = compute_variance(v);
            if this_var > max_8x8_var {
                max_8x8_var = this_var;
            }
            if this_var < min_8x8_var {
                min_8x8_var = this_var;
            }
        }
        if (max_8x8_var - min_8x8_var) as i64 > (threshold16 << 2) {
            PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS
        } else {
            PART_EVAL_ONLY_NONE as PART_EVAL_STATUS
        }
    }

    #[inline]
    pub(super) fn scale_part_thresh_content(
        threshold_base: i64,
        speed: i32,
        non_reference_frame: i32,
        is_static: bool,
    ) -> i64 {
        let mut threshold = threshold_base;
        if non_reference_frame != 0 && !is_static {
            threshold = (3i64 * threshold) >> 1;
        }
        if speed >= 8 {
            return (5i64 * threshold) >> 2;
        }
        threshold
    }

    pub(super) struct VbpThresholdInputs {
        pub(super) is_key_frame: bool,
        pub(super) ac_q: i32,
        pub(super) current_qindex: i32,
        pub(super) threshold_left_shift: i32,
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) force_large_partition_blocks_intra: i32,
        pub(super) mode: MODE,
        pub(super) content: aom_tune_content,
        pub(super) speed: i32,
        pub(super) noise_estimate_enabled: bool,
        pub(super) noise_level: NOISE_LEVEL,
        pub(super) frame_number: u32,
        pub(super) prefer_large_partition_blocks: i32,
        pub(super) non_reference_frame: i32,
        pub(super) frame_source_sad: u64,
        pub(super) high_motion_content_screen_rtc: i32,
        pub(super) var_part_based_on_qidx: i32,
        pub(super) disable_8x8_part_based_on_qidx: i32,
        pub(super) svc_temporal_layer_id: i32,
        pub(super) svc_number_temporal_layers: i32,
        pub(super) avg_source_sad: u64,
        pub(super) blk_sad: u64,
        pub(super) content_lowsumdiff: i32,
        pub(super) source_sad_nonrd: i32,
        pub(super) source_sad_rd: i32,
        pub(super) is_segment_id_boosted: bool,
        pub(super) lighting_change: i32,
    }

    pub(super) fn compute_vbp_thresholds(p: &VbpThresholdInputs, thresholds: &mut [i64; 5]) {
        let threshold_multiplier = if p.is_key_frame { 120 } else { 1 };
        let mut threshold_base = (threshold_multiplier * p.ac_q) as i64;
        let num_pixels = p.width * p.height;

        if p.is_key_frame {
            if p.force_large_partition_blocks_intra != 0 {
                let shift_steps = p.threshold_left_shift
                    - if p.mode as i32 == ALLINTRA as i32 {
                        7
                    } else {
                        8
                    };
                c_assert!(
                    shift_steps >= 0,
                    c"shift_steps >= 0",
                    c"upstream/aom/av1/encoder/var_based_part.c",
                    542,
                    c"set_vbp_thresholds_key_frame"
                );
                threshold_base <<= shift_steps;
            }
            thresholds[0] = threshold_base;
            thresholds[1] = threshold_base;
            if num_pixels < RESOLUTION_720P {
                thresholds[2] = threshold_base / 3i64;
                thresholds[3] = threshold_base >> 1;
            } else {
                let mut shift_val = 2;
                if p.force_large_partition_blocks_intra != 0 {
                    shift_val = if p.mode as i32 == ALLINTRA as i32 {
                        1
                    } else {
                        0
                    };
                }
                thresholds[2] = threshold_base >> shift_val;
                thresholds[3] = threshold_base >> shift_val;
            }
            thresholds[4] = threshold_base << 2;
            return;
        }

        // tune_base_thresh_content
        if p.noise_estimate_enabled
            && p.content_lowsumdiff != 0
            && num_pixels > RESOLUTION_480P
            && p.frame_number > 60
        {
            if p.noise_level as u32 == kHigh as u32 {
                threshold_base = (5i64 * threshold_base) >> 1;
            } else if p.noise_level as u32 == kMedium as u32 && p.prefer_large_partition_blocks == 0
            {
                threshold_base = (5i64 * threshold_base) >> 2;
            }
        }
        threshold_base = scale_part_thresh_content(
            threshold_base,
            p.speed,
            p.non_reference_frame,
            p.frame_source_sad == 0,
        );
        if p.speed >= 11
            && p.source_sad_nonrd > kLowSad as i32
            && p.high_motion_content_screen_rtc != 0
        {
            threshold_base <<= 4;
        }

        thresholds[0] = threshold_base >> 1;
        thresholds[1] = threshold_base;
        thresholds[3] = threshold_base << p.threshold_left_shift;

        // tune_thresh_based_on_resolution
        if num_pixels >= RESOLUTION_720P {
            thresholds[3] <<= 1;
        }
        if num_pixels <= RESOLUTION_288P {
            const QINDEX_THR: [[i32; 2]; 5] =
                [[200, 220], [140, 170], [120, 150], [200, 210], [170, 220]];
            let mut th_idx = 0;
            if p.var_part_based_on_qidx >= 1 {
                th_idx = if p.source_sad_rd <= kLowSad as i32 {
                    p.var_part_based_on_qidx
                } else {
                    0
                };
            }
            if p.var_part_based_on_qidx >= 3 {
                th_idx = p.var_part_based_on_qidx;
            }
            let qindex_low_thr = QINDEX_THR[th_idx as usize][0];
            let qindex_high_thr = QINDEX_THR[th_idx as usize][1];
            if p.current_qindex >= qindex_high_thr {
                let tb = (5i64 * threshold_base) >> 1;
                thresholds[1] = tb >> 3;
                thresholds[2] = tb << 2;
                thresholds[3] = tb << 5;
            } else if p.current_qindex < qindex_low_thr {
                thresholds[1] = threshold_base >> 3;
                thresholds[2] = threshold_base >> 1;
                thresholds[3] = threshold_base << 3;
            } else {
                let qi_diff_low = (p.current_qindex - qindex_low_thr) as i64;
                let qi_diff_high = (qindex_high_thr - p.current_qindex) as i64;
                let threshold_diff = ((qindex_high_thr - qindex_low_thr) as i64).max(1);
                let tb_high = (5i64 * threshold_base) >> 1;
                let tb = (qi_diff_low * tb_high + qi_diff_high * threshold_base) / threshold_diff;
                thresholds[1] = tb >> 3;
                thresholds[2] = (qi_diff_low * tb + qi_diff_high * (tb >> 1)) / threshold_diff;
                thresholds[3] =
                    (qi_diff_low * (tb << 5) + qi_diff_high * (tb << 3)) / threshold_diff;
            }
        } else if num_pixels < RESOLUTION_720P {
            thresholds[2] = (5i64 * threshold_base) >> 2;
        } else if num_pixels < RESOLUTION_1080P {
            thresholds[2] = threshold_base << 1;
        } else if p.content as u32 == AOM_CONTENT_SCREEN as u32 {
            if num_pixels < RESOLUTION_1440P {
                thresholds[2] = (5i64 * threshold_base) >> 1;
            } else {
                thresholds[2] = (7i64 * threshold_base) >> 1;
            }
        } else if p.speed > 7 {
            thresholds[2] = 6i64 * threshold_base;
        } else {
            thresholds[2] = 3i64 * threshold_base;
        }

        // tune_thresh_based_on_qindex
        if p.prefer_large_partition_blocks >= 3 {
            let win = 20;
            let weight = if p.current_qindex < QINDEX_LARGE_BLOCK_THR - win {
                1.0f64
            } else if p.current_qindex > QINDEX_LARGE_BLOCK_THR + win {
                0.0f64
            } else {
                1.0f64 - ((p.current_qindex - QINDEX_LARGE_BLOCK_THR + win) / (2 * win)) as f64
            };
            if num_pixels > RESOLUTION_480P {
                for t in thresholds[..4].iter_mut() {
                    *t <<= 1;
                }
            }
            if num_pixels <= RESOLUTION_288P {
                thresholds[3] = i64::MAX;
                if !p.is_segment_id_boosted {
                    thresholds[1] <<= 2;
                    thresholds[2] <<= if p.source_sad_nonrd <= kLowSad as i32 {
                        5
                    } else {
                        4
                    };
                } else {
                    thresholds[1] <<= 1;
                    thresholds[2] <<= 3;
                }
                let mut avg_source_sad_thresh = 25000u64;
                let block_sad_low = 25000u64;
                let mut block_sad_high = 50000u64;
                if p.svc_temporal_layer_id == 0 && p.svc_number_temporal_layers > 1 {
                    avg_source_sad_thresh = 40000;
                    block_sad_high = 70000;
                }
                if !p.is_segment_id_boosted
                    && p.avg_source_sad < avg_source_sad_thresh
                    && p.blk_sad > block_sad_low
                    && p.blk_sad < block_sad_high
                    && p.lighting_change == 0
                {
                    thresholds[2] = (3i64 * thresholds[2]) >> 2;
                    thresholds[3] = thresholds[2] << 3;
                }
            } else if num_pixels > RESOLUTION_480P
                && !p.is_segment_id_boosted
                && (p.source_sad_nonrd != kHighSad as i32 || p.avg_source_sad > 50000u64)
            {
                thresholds[0] = (3i64 * thresholds[0]) >> 1;
                thresholds[3] = i64::MAX;
                if p.current_qindex > QINDEX_LARGE_BLOCK_THR {
                    thresholds[1] = ((1.0f64 - weight) * (thresholds[1] << 1) as f64
                        + weight * thresholds[1] as f64) as i32
                        as i64;
                    thresholds[2] = ((1.0f64 - weight) * (thresholds[2] << 1) as f64
                        + weight * thresholds[2] as f64) as i32
                        as i64;
                }
            } else if p.current_qindex > QINDEX_LARGE_BLOCK_THR
                && !p.is_segment_id_boosted
                && (p.source_sad_nonrd != kHighSad as i32 || p.avg_source_sad > 50000u64)
            {
                thresholds[1] = ((1.0f64 - weight) * (thresholds[1] << 2) as f64
                    + weight * thresholds[1] as f64) as i32 as i64;
                thresholds[2] = ((1.0f64 - weight) * (thresholds[2] << 4) as f64
                    + weight * thresholds[2] as f64) as i32 as i64;
                thresholds[3] = i64::MAX;
            }
        } else if p.prefer_large_partition_blocks >= 2 {
            thresholds[1] <<= if p.source_sad_nonrd <= kLowSad as i32 {
                2
            } else {
                0
            };
            if p.source_sad_nonrd <= kLowSad as i32 {
                thresholds[2] *= 3i64;
            }
        } else if p.prefer_large_partition_blocks >= 1 {
            let fac = if p.source_sad_nonrd <= kLowSad as i32 {
                2
            } else {
                1
            };
            let weight = if p.current_qindex < QINDEX_LARGE_BLOCK_THR - 45 {
                1.0f64
            } else if p.current_qindex > QINDEX_LARGE_BLOCK_THR + 45 {
                0.0f64
            } else {
                1.0f64 - ((p.current_qindex - QINDEX_LARGE_BLOCK_THR + 45) / (2 * 45)) as f64
            };
            thresholds[1] = ((1.0f64 - weight) * (thresholds[1] << 1) as f64
                + weight * thresholds[1] as f64) as i32 as i64;
            thresholds[2] = ((1.0f64 - weight) * (thresholds[2] << 1) as f64
                + weight * thresholds[2] as f64) as i32 as i64;
            thresholds[3] = ((1.0f64 - weight) * (thresholds[3] << fac) as f64
                + weight * thresholds[3] as f64) as i32 as i64;
        }
        if p.disable_8x8_part_based_on_qidx != 0 && p.current_qindex < 128 {
            thresholds[3] = i64::MAX;
        }
    }

    pub(super) struct VtPartContext {
        pub(super) sb_size: BLOCK_SIZE,
        pub(super) tile_mi_col_end: i32,
        pub(super) tile_mi_row_end: i32,
        pub(super) mi_cols: i32,
        pub(super) mi_rows: i32,
        pub(super) is_intra_only: bool,
        pub(super) u_subsampling_x: i32,
        pub(super) u_subsampling_y: i32,
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn set_vt_partitioning<F: FnMut(i32, i32, BLOCK_SIZE)>(
        ctx: &VtPartContext,
        part_variances: &mut VPVariance,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        threshold: i64,
        bsize_min: BLOCK_SIZE,
        force_split: PART_EVAL_STATUS,
        set_bsize: &mut F,
    ) -> bool {
        let block_width = mi_size_wide[bsize as usize] as i32;
        let block_height = mi_size_high[bsize as usize] as i32;
        let mut bs_width_check = block_width;
        let mut bs_height_check = block_height;
        let mut bs_width_vert_check = block_width >> 1;
        let mut bs_height_horiz_check = block_height >> 1;
        if ctx.sb_size as i32 == BLOCK_64X64 as i32 {
            if ctx.tile_mi_col_end == ctx.mi_cols {
                bs_width_check = (block_width >> 1) + 1;
                bs_width_vert_check = (block_width >> 2) + 1;
            }
            if ctx.tile_mi_row_end == ctx.mi_rows {
                bs_height_check = (block_height >> 1) + 1;
                bs_height_horiz_check = (block_height >> 2) + 1;
            }
        }
        c_assert!(
            block_height == block_width,
            c"block_height == block_width",
            c"upstream/aom/av1/encoder/var_based_part.c",
            176,
            c"set_vt_partitioning"
        );
        if mi_col + bs_width_check <= ctx.tile_mi_col_end
            && mi_row + bs_height_check <= ctx.tile_mi_row_end
            && force_split as u32 == PART_EVAL_ONLY_NONE
        {
            set_bsize(mi_row, mi_col, bsize);
            return true;
        }
        if force_split as u32 == PART_EVAL_ONLY_SPLIT {
            return false;
        }
        if bsize as i32 == bsize_min as i32 {
            if ctx.is_intra_only {
                compute_variance(&mut part_variances.none);
            }
            if mi_col + bs_width_check <= ctx.tile_mi_col_end
                && mi_row + bs_height_check <= ctx.tile_mi_row_end
                && (part_variances.none.variance as i64) < threshold
            {
                set_bsize(mi_row, mi_col, bsize);
                return true;
            }
            return false;
        }
        if bsize as i32 > bsize_min as i32 {
            if ctx.is_intra_only {
                compute_variance(&mut part_variances.none);
            }
            if ctx.is_intra_only
                && (bsize as i32 > BLOCK_32X32 as i32
                    || (part_variances.none.variance as i64) > (threshold << 4))
            {
                return false;
            }
            if mi_col + bs_width_check <= ctx.tile_mi_col_end
                && mi_row + bs_height_check <= ctx.tile_mi_row_end
                && (part_variances.none.variance as i64) < threshold
            {
                set_bsize(mi_row, mi_col, bsize);
                return true;
            }
            if mi_row + bs_height_check <= ctx.tile_mi_row_end
                && mi_col + bs_width_vert_check <= ctx.tile_mi_col_end
            {
                let subsize = get_partition_subsize(bsize, PARTITION_VERT as PARTITION_TYPE);
                let plane_bsize =
                    get_plane_block_size(subsize, ctx.u_subsampling_x, ctx.u_subsampling_y);
                let v0 = compute_variance(&mut part_variances.vert[0]);
                let v1 = compute_variance(&mut part_variances.vert[1]);
                if (v0 as i64) < threshold
                    && (v1 as i64) < threshold
                    && (plane_bsize as i32) < BLOCK_INVALID as i32
                {
                    set_bsize(mi_row, mi_col, subsize);
                    set_bsize(mi_row, mi_col + block_width / 2, subsize);
                    return true;
                }
            }
            if mi_col + bs_width_check <= ctx.tile_mi_col_end
                && mi_row + bs_height_horiz_check <= ctx.tile_mi_row_end
            {
                let subsize = get_partition_subsize(bsize, PARTITION_HORZ as PARTITION_TYPE);
                let plane_bsize =
                    get_plane_block_size(subsize, ctx.u_subsampling_x, ctx.u_subsampling_y);
                let h0 = compute_variance(&mut part_variances.horz[0]);
                let h1 = compute_variance(&mut part_variances.horz[1]);
                if (h0 as i64) < threshold
                    && (h1 as i64) < threshold
                    && (plane_bsize as i32) < BLOCK_INVALID as i32
                {
                    set_bsize(mi_row, mi_col, subsize);
                    set_bsize(mi_row + block_height / 2, mi_col, subsize);
                    return true;
                }
            }
        }
        false
    }

    pub(super) struct AggregateInputs {
        pub(super) is_key_frame: bool,
        pub(super) is_small_sb: bool,
        pub(super) num_64x64_blocks: usize,
        pub(super) vbp_prune_16x16: bool,
        pub(super) is_360p_or_smaller: bool,
        pub(super) frame_sad_thresh: u64,
        pub(super) prefer_large_partition_blocks: i32,
        pub(super) source_sad_nonrd: SOURCE_SAD,
        pub(super) frame_source_sad: u64,
        pub(super) check_noise_lvl: bool,
    }

    pub(super) fn aggregate_and_partition<F: FnMut(i32, i32, BLOCK_SIZE)>(
        tree: &mut VarTree,
        force_split: &mut [PART_EVAL_STATUS; 85],
        avg_16x16: &[[i32; 4]; 4],
        maxvar_16x16: &[[i32; 4]; 4],
        minvar_16x16: &[[i32; 4]; 4],
        thresholds: &[i64; 5],
        agg: &AggregateInputs,
        vt_ctx: &VtPartContext,
        mi_row: i32,
        mi_col: i32,
        set_bsize: &mut F,
    ) {
        let mut avg_64x64 = 0i32;
        let mut max_var_32x32 = [0i32; 4];
        let mut min_var_32x32 = [0i32; 4];
        let mut min_var_64x64 = i32::MAX;
        let mut max_var_64x64 = 0i32;

        for blk64_idx in 0..agg.num_64x64_blocks {
            max_var_32x32[blk64_idx] = 0;
            min_var_32x32[blk64_idx] = i32::MAX;
            let blk64_scale_idx = blk64_idx << 2;
            let sub64 = &mut tree.sub64[blk64_idx];

            for lvl1_idx in 0..4 {
                let lvl1_scale_idx = (blk64_scale_idx + lvl1_idx) << 2;
                for lvl2_idx in 0..4 {
                    if agg.is_key_frame {
                        sub64.b16[lvl1_idx][lvl2_idx] =
                            fill_variance_node(sub64.b8_none[lvl1_idx][lvl2_idx]);
                        let v16 = compute_variance(&mut sub64.b16[lvl1_idx][lvl2_idx].none);
                        if v16 as i64 > thresholds[3] {
                            let split_index = 21 + lvl1_scale_idx + lvl2_idx;
                            force_split[split_index] = if agg.vbp_prune_16x16 {
                                get_part_eval_based_on_sub_blk_var(
                                    &mut sub64.b8_none[lvl1_idx][lvl2_idx],
                                    thresholds[3],
                                )
                            } else {
                                PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS
                            };
                            force_split[5 + blk64_scale_idx + lvl1_idx] =
                                PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                            force_split[blk64_idx + 1] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                            force_split[0] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                        }
                    }
                }

                sub64.b32[lvl1_idx] = fill_variance_node([
                    sub64.b16[lvl1_idx][0].none,
                    sub64.b16[lvl1_idx][1].none,
                    sub64.b16[lvl1_idx][2].none,
                    sub64.b16[lvl1_idx][3].none,
                ]);
                if force_split[5 + blk64_scale_idx + lvl1_idx] as u32 == PART_EVAL_ALL {
                    let var_32x32 = compute_variance(&mut sub64.b32[lvl1_idx].none);
                    if var_32x32 > max_var_32x32[blk64_idx] {
                        max_var_32x32[blk64_idx] = var_32x32;
                    }
                    if var_32x32 < min_var_32x32[blk64_idx] {
                        min_var_32x32[blk64_idx] = var_32x32;
                    }
                    let max_v16 = maxvar_16x16[blk64_idx][lvl1_idx];
                    let min_v16 = minvar_16x16[blk64_idx][lvl1_idx];
                    let max_min_diff = max_v16 - min_v16;
                    let split_32 = var_32x32 as i64 > thresholds[2]
                        || (!agg.is_key_frame
                            && var_32x32 as i64 > (thresholds[2] >> 1)
                            && var_32x32 > (avg_16x16[blk64_idx][lvl1_idx] >> 1))
                        || (!agg.is_key_frame
                            && agg.is_360p_or_smaller
                            && ((max_min_diff as i64 > (thresholds[2] >> 1)
                                && max_v16 as i64 > thresholds[2])
                                || (agg.prefer_large_partition_blocks != 0
                                    && agg.source_sad_nonrd as u32 > kLowSad as u32
                                    && agg.frame_source_sad < agg.frame_sad_thresh
                                    && max_v16 as i64 > (thresholds[2] >> 4)
                                    && max_v16 > (min_v16 << 2))));
                    if split_32 {
                        force_split[5 + blk64_scale_idx + lvl1_idx] =
                            PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                        force_split[blk64_idx + 1] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                        force_split[0] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                    }
                }
            }

            if force_split[1 + blk64_idx] as u32 == PART_EVAL_ALL {
                sub64.b64 = fill_variance_node([
                    sub64.b32[0].none,
                    sub64.b32[1].none,
                    sub64.b32[2].none,
                    sub64.b32[3].none,
                ]);
                let var_64x64 = compute_variance(&mut sub64.b64.none);
                if var_64x64 > max_var_64x64 {
                    max_var_64x64 = var_64x64;
                }
                if var_64x64 < min_var_64x64 {
                    min_var_64x64 = var_64x64;
                }
                let max_min_diff = max_var_32x32[blk64_idx] - min_var_32x32[blk64_idx];
                let check_max_var = max_var_32x32[blk64_idx] as i64 > (thresholds[1] >> 1);
                let set_threshold = 3i64 * (thresholds[1] >> 3);
                if !agg.is_key_frame
                    && max_min_diff as i64 > set_threshold
                    && check_max_var
                    && agg.check_noise_lvl
                {
                    force_split[1 + blk64_idx] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                    force_split[0] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                }
                avg_64x64 += var_64x64;
            }
            if agg.is_small_sb {
                force_split[0] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
            }
        }

        if force_split[0] as u32 == PART_EVAL_ALL {
            tree.root_128 = fill_variance_node([
                tree.sub64[0].b64.none,
                tree.sub64[1].b64.none,
                tree.sub64[2].b64.none,
                tree.sub64[3].b64.none,
            ]);
            let var_128 = compute_variance(&mut tree.root_128.none);
            let set_avg_64x64 = (9 * avg_64x64) >> 5;
            if !agg.is_key_frame && var_128 > set_avg_64x64 {
                force_split[0] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
            }
            if !agg.is_key_frame
                && (max_var_64x64 - min_var_64x64) as i64 > 3i64 * (thresholds[0] >> 3)
                && max_var_64x64 as i64 > (thresholds[0] >> 1)
            {
                force_split[0] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
            }
        }

        let choose_128 = mi_col + 32 <= vt_ctx.tile_mi_col_end
            && mi_row + 32 <= vt_ctx.tile_mi_row_end
            && set_vt_partitioning(
                vt_ctx,
                &mut tree.root_128,
                BLOCK_128X128 as BLOCK_SIZE,
                mi_row,
                mi_col,
                thresholds[0],
                BLOCK_16X16 as BLOCK_SIZE,
                force_split[0],
                set_bsize,
            );
        if !choose_128 {
            for blk64_idx in 0..agg.num_64x64_blocks {
                let x64_idx = ((blk64_idx as i32) & 0x1) << 4;
                let y64_idx = ((blk64_idx as i32) >> 0x1) << 4;
                let blk64_scale_idx = blk64_idx << 2;
                let sub64 = &mut tree.sub64[blk64_idx];
                if set_vt_partitioning(
                    vt_ctx,
                    &mut sub64.b64,
                    BLOCK_64X64 as BLOCK_SIZE,
                    mi_row + y64_idx,
                    mi_col + x64_idx,
                    thresholds[1],
                    BLOCK_16X16 as BLOCK_SIZE,
                    force_split[1 + blk64_idx],
                    set_bsize,
                ) {
                    continue;
                }
                for lvl1_idx in 0..4 {
                    let x32_idx = ((lvl1_idx as i32) & 0x1) << 3;
                    let y32_idx = ((lvl1_idx as i32) >> 0x1) << 3;
                    let lvl1_scale_idx = (blk64_scale_idx + lvl1_idx) << 2;
                    if set_vt_partitioning(
                        vt_ctx,
                        &mut sub64.b32[lvl1_idx],
                        BLOCK_32X32 as BLOCK_SIZE,
                        mi_row + y64_idx + y32_idx,
                        mi_col + x64_idx + x32_idx,
                        thresholds[2],
                        BLOCK_16X16 as BLOCK_SIZE,
                        force_split[5 + blk64_scale_idx + lvl1_idx],
                        set_bsize,
                    ) {
                        continue;
                    }
                    for lvl2_idx in 0..4 {
                        let x16_idx = ((lvl2_idx as i32) & 0x1) << 2;
                        let y16_idx = ((lvl2_idx as i32) >> 0x1) << 2;
                        let split_index = 21 + lvl1_scale_idx + lvl2_idx;
                        if set_vt_partitioning(
                            vt_ctx,
                            &mut sub64.b16[lvl1_idx][lvl2_idx],
                            BLOCK_16X16 as BLOCK_SIZE,
                            mi_row + y64_idx + y32_idx + y16_idx,
                            mi_col + x64_idx + x32_idx + x16_idx,
                            thresholds[3],
                            BLOCK_8X8 as BLOCK_SIZE,
                            force_split[split_index],
                            set_bsize,
                        ) {
                            continue;
                        }
                        for lvl3_idx in 0..4 {
                            let x8_idx = ((lvl3_idx as i32) & 0x1) << 1;
                            let y8_idx = ((lvl3_idx as i32) >> 0x1) << 1;
                            set_bsize(
                                mi_row + y64_idx + y32_idx + y16_idx + y8_idx,
                                mi_col + x64_idx + x32_idx + x16_idx + x8_idx,
                                BLOCK_8X8 as BLOCK_SIZE,
                            );
                        }
                    }
                }
            }
        }
    }

    pub(super) fn set_low_temp_var_flag<F: FnMut(i32, i32) -> Option<BLOCK_SIZE>>(
        variance_low: &mut [u8; 105],
        top_bsize: BLOCK_SIZE,
        tree: &VarTree,
        thresholds: &[i64; 5],
        is_small_sb: bool,
        mi_row: i32,
        mi_col: i32,
        mut get_mi_bsize: F,
    ) {
        if is_small_sb {
            let sub64 = &tree.sub64[0];
            if top_bsize as i32 == BLOCK_64X64 as i32 {
                if (sub64.b64.none.variance as i64) < (thresholds[0] >> 1) {
                    variance_low[0] = 1;
                }
            } else if top_bsize as i32 == BLOCK_64X32 as i32 {
                for part_idx in 0..2 {
                    if (sub64.b64.horz[part_idx].variance as i64) < (thresholds[0] >> 2) {
                        variance_low[part_idx + 1] = 1;
                    }
                }
            } else if top_bsize as i32 == BLOCK_32X64 as i32 {
                for part_idx in 0..2 {
                    if (sub64.b64.vert[part_idx].variance as i64) < (thresholds[0] >> 2) {
                        variance_low[part_idx + 3] = 1;
                    }
                }
            } else {
                const IDX: [[i32; 2]; 4] = [[0, 0], [0, 8], [8, 0], [8, 8]];
                for lvl1_idx in 0..4 {
                    if let Some(bs) =
                        get_mi_bsize(mi_row + IDX[lvl1_idx][0], mi_col + IDX[lvl1_idx][1])
                    {
                        if bs as i32 == BLOCK_32X32 as i32 {
                            let threshold_32x32 = (5i64 * thresholds[1]) >> 3;
                            if (sub64.b32[lvl1_idx].none.variance as i64) < threshold_32x32 {
                                variance_low[lvl1_idx + 5] = 1;
                            }
                        } else if bs as i32 == BLOCK_16X16 as i32
                            || bs as i32 == BLOCK_32X16 as i32
                            || bs as i32 == BLOCK_16X32 as i32
                        {
                            for lvl2_idx in 0..4 {
                                if (sub64.b16[lvl1_idx][lvl2_idx].none.variance as i64)
                                    < (thresholds[2] >> 8)
                                {
                                    variance_low[(lvl1_idx << 2) + lvl2_idx + 9] = 1;
                                }
                            }
                        }
                    }
                }
            }
        } else if top_bsize as i32 == BLOCK_128X128 as i32 {
            if (tree.root_128.none.variance as i64) < (thresholds[0] >> 1) {
                variance_low[0] = 1;
            }
        } else if top_bsize as i32 == BLOCK_128X64 as i32 {
            for part_idx in 0..2 {
                if (tree.root_128.horz[part_idx].variance as i64) < (thresholds[0] >> 2) {
                    variance_low[part_idx + 1] = 1;
                }
            }
        } else if top_bsize as i32 == BLOCK_64X128 as i32 {
            for part_idx in 0..2 {
                if (tree.root_128.vert[part_idx].variance as i64) < (thresholds[0] >> 2) {
                    variance_low[part_idx + 3] = 1;
                }
            }
        } else {
            const IDX64: [[i32; 2]; 4] = [[0, 0], [0, 16], [16, 0], [16, 16]];
            const IDX32: [[i32; 2]; 4] = [[0, 0], [0, 8], [8, 0], [8, 8]];
            for lvl1_idx in 0..4 {
                let r64 = mi_row + IDX64[lvl1_idx][0];
                let c64 = mi_col + IDX64[lvl1_idx][1];
                let Some(bs64) = get_mi_bsize(r64, c64) else {
                    continue;
                };
                let threshold_64x64 = (5i64 * thresholds[1]) >> 3;
                let sub64 = &tree.sub64[lvl1_idx];
                if bs64 as i32 == BLOCK_64X64 as i32 {
                    if (sub64.b64.none.variance as i64) < threshold_64x64 {
                        variance_low[5 + lvl1_idx] = 1;
                    }
                } else if bs64 as i32 == BLOCK_64X32 as i32 {
                    for part_idx in 0..2 {
                        if (sub64.b64.horz[part_idx].variance as i64) < (threshold_64x64 >> 1) {
                            variance_low[9 + (lvl1_idx << 1) + part_idx] = 1;
                        }
                    }
                } else if bs64 as i32 == BLOCK_32X64 as i32 {
                    for part_idx in 0..2 {
                        if (sub64.b64.vert[part_idx].variance as i64) < (threshold_64x64 >> 1) {
                            variance_low[17 + (lvl1_idx << 1) + part_idx] = 1;
                        }
                    }
                } else {
                    for lvl2_idx in 0..4 {
                        let r32 = r64 + IDX32[lvl2_idx][0];
                        let c32 = c64 + IDX32[lvl2_idx][1];
                        let Some(bs32) = get_mi_bsize(r32, c32) else {
                            continue;
                        };
                        let threshold_32x32 = (5i64 * thresholds[2]) >> 3;
                        if bs32 as i32 == BLOCK_32X32 as i32 {
                            if (sub64.b32[lvl2_idx].none.variance as i64) < threshold_32x32 {
                                variance_low[25 + (lvl1_idx << 2) + lvl2_idx] = 1;
                            }
                        } else if bs32 as i32 == BLOCK_16X16 as i32
                            || bs32 as i32 == BLOCK_32X16 as i32
                            || bs32 as i32 == BLOCK_16X32 as i32
                        {
                            for lvl3_idx in 0..4 {
                                if (sub64.b16[lvl2_idx][lvl3_idx].none.variance as i64)
                                    < (thresholds[3] >> 8)
                                {
                                    variance_low
                                        [41 + (lvl1_idx << 4) + (lvl2_idx << 2) + lvl3_idx] = 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    const POS_SHIFT_16X16: [[usize; 4]; 4] = [
        [9, 10, 13, 14],
        [11, 12, 15, 16],
        [17, 18, 21, 22],
        [19, 20, 23, 24],
    ];

    #[inline]
    pub(super) fn force_skip_low_temp_var_small_sb_index(
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
    ) -> Option<usize> {
        let mi_x = mi_row & 0xf;
        let mi_y = mi_col & 0xf;
        let i = (mi_x >> 2) as usize;
        let j = (mi_y >> 2) as usize;
        match bsize as i32 {
            12 => Some(0),
            11 => {
                if mi_y == 0 && mi_x == 0 {
                    Some(1)
                } else if mi_y == 0 && mi_x != 0 {
                    Some(2)
                } else {
                    None
                }
            }
            10 => {
                if mi_y == 0 && mi_x == 0 {
                    Some(3)
                } else if mi_y != 0 && mi_x == 0 {
                    Some(4)
                } else {
                    None
                }
            }
            9 => {
                if mi_y == 0 && mi_x == 0 {
                    Some(5)
                } else if mi_y != 0 && mi_x == 0 {
                    Some(6)
                } else if mi_y == 0 && mi_x != 0 {
                    Some(7)
                } else {
                    Some(8)
                }
            }
            8 | 7 | 6 => Some(POS_SHIFT_16X16[i][j]),
            _ => None,
        }
    }

    #[inline]
    pub(super) fn force_skip_low_temp_var_index(
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
    ) -> Option<usize> {
        let x64 = (mi_col & 0x1f) >> 4;
        let y64 = (mi_row & 0x17) >> 3;
        let idx64 = (y64 + x64) as usize;
        let x32 = (mi_col & 0xf) >> 3;
        let y32 = (mi_row & 0xb) >> 2;
        let idx32 = (y32 + x32) as usize;
        let x16 = (mi_col & 0x7) >> 2;
        let y16 = (mi_row & 0x5) >> 1;
        let idx16 = (y16 + x16) as usize;
        match bsize as i32 {
            15 => Some(0),
            14 => {
                c_assert!(
                    (mi_col & 0x1f) == 0,
                    c"(mi_col & 0x1F) == 0",
                    c"upstream/aom/av1/encoder/var_based_part.c",
                    926,
                    c"av1_get_force_skip_low_temp_var"
                );
                Some(1 + usize::from((mi_row & 0x1f) != 0))
            }
            13 => {
                c_assert!(
                    (mi_row & 0x1f) == 0,
                    c"(mi_row & 0x1F) == 0",
                    c"upstream/aom/av1/encoder/var_based_part.c",
                    930,
                    c"av1_get_force_skip_low_temp_var"
                );
                Some(3 + usize::from((mi_col & 0x1f) != 0))
            }
            12 => Some(5 + idx64),
            11 => {
                let x = (mi_col & 0x1f) >> 4;
                let y = (mi_row & 0x1f) >> 3;
                let idx64x32 = ((x << 1) + y % 2 + ((y >> 1) << 2)) as usize;
                Some(9 + idx64x32)
            }
            10 => {
                let x = (mi_col & 0x1f) >> 3;
                let y = (mi_row & 0x1f) >> 4;
                let idx32x64 = ((y << 2) + x) as usize;
                Some(17 + idx32x64)
            }
            9 => Some(25 + (idx64 << 2) + idx32),
            8 | 7 | 6 => Some(41 + (idx64 << 4) + (idx32 << 2) + idx16),
            _ => None,
        }
    }

    #[inline(always)]
    pub(super) fn mv_distance(mv0: FULLPEL_MV, mv1: FULLPEL_MV) -> i32 {
        (mv0.row as i32 - mv1.row as i32).wrapping_abs()
            + (mv0.col as i32 - mv1.col as i32).wrapping_abs()
    }

    #[inline]
    pub(super) fn chroma_check_params(
        content: aom_tune_content,
        width: i32,
        height: i32,
        high_source_sad: i32,
        percent_blocks_with_motion: i32,
        frame_source_sad: u64,
        source_sad_nonrd: i32,
        source_variance: u32,
    ) -> (i32, i32, u32) {
        let mut shift_upper_limit = 1;
        let mut shift_lower_limit = 3;
        let mut fac_uv = 6u32;
        if content as u32 != AOM_CONTENT_SCREEN as u32 {
            fac_uv = if width * height >= RESOLUTION_1080P {
                3
            } else {
                5
            };
        }
        if content as u32 == AOM_CONTENT_SCREEN as u32 && high_source_sad != 0 {
            shift_lower_limit = 7;
        } else if content as u32 == AOM_CONTENT_SCREEN as u32
            && percent_blocks_with_motion > 90
            && frame_source_sad > 10000u64
            && source_sad_nonrd > kLowSad as i32
        {
            shift_lower_limit = 8;
            shift_upper_limit = 3;
        } else if source_sad_nonrd >= kMedSad as i32
            && source_variance > 500u32
            && width * height >= 640 * 360
        {
            shift_upper_limit = 2;
            shift_lower_limit = if source_sad_nonrd > kMedSad as i32 {
                5
            } else {
                4
            };
        }
        (shift_upper_limit, shift_lower_limit, fac_uv)
    }

    #[inline]
    pub(super) fn classify_color_sensitivity(
        uv_sad: u32,
        y_sad: u32,
        shift_upper: i32,
        shift_lower: i32,
    ) -> u8 {
        if uv_sad > (y_sad >> shift_upper) {
            1
        } else if uv_sad < (y_sad >> shift_lower) {
            0
        } else {
            2
        }
    }

    #[inline]
    pub(super) fn int_pro_me_search_sizes(
        content: aom_tune_content,
        source_sad_nonrd: i32,
        width: i32,
        height: i32,
        high_motion_content_screen_rtc: i32,
        sb_size: BLOCK_SIZE,
    ) -> (bool, i32, i32) {
        let is_screen = content as u32 == AOM_CONTENT_SCREEN as u32;
        let large_search = is_screen
            || (source_sad_nonrd > kMedSad as i32
                && width * height > 1280 * 720
                && high_motion_content_screen_rtc == 0);
        let max_sw = if is_screen { 512 } else { 256 };
        let increase_col_sw =
            source_sad_nonrd > kMedSad as i32 && high_motion_content_screen_rtc == 0;
        let mut me_search_size_col = if large_search {
            if increase_col_sw {
                max_sw
            } else {
                96
            }
        } else {
            (block_size_wide[sb_size as usize] as i32) >> 1
        };
        let mut me_search_size_row = if large_search {
            if source_sad_nonrd > kMedSad as i32 {
                max_sw
            } else {
                192
            }
        } else {
            (block_size_high[sb_size as usize] as i32) >> 1
        };
        if width * height >= 3840 * 2160 {
            me_search_size_row <<= 1;
            me_search_size_col <<= 1;
        }
        (large_search, me_search_size_col, me_search_size_row)
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) enum PartitionRefChoice {
        Golden,
        Altref,
        Last,
    }

    #[inline]
    pub(super) fn choose_partition_ref(
        svc_spatial_layer_id: i32,
        svc_has_lower_quality_layer: i32,
        y_sad: u32,
        y_sad_g: u32,
        y_sad_alt: u32,
    ) -> PartitionRefChoice {
        let fac = if svc_spatial_layer_id > 0 && svc_has_lower_quality_layer != 0 {
            1.0f64
        } else {
            0.9f64
        };
        if (y_sad_g as f64) < fac * y_sad as f64 && y_sad_g < y_sad_alt {
            PartitionRefChoice::Golden
        } else if (y_sad_alt as f64) < fac * y_sad as f64 && y_sad_alt < y_sad_g {
            PartitionRefChoice::Altref
        } else {
            PartitionRefChoice::Last
        }
    }

    #[inline]
    pub(super) fn is_set_force_zeromv_skip_based_on_src_sad(
        set_zeromv_skip_based_on_source_sad: i32,
        source_sad_nonrd: SOURCE_SAD,
    ) -> bool {
        if set_zeromv_skip_based_on_source_sad == 0 {
            false
        } else if set_zeromv_skip_based_on_source_sad >= 3 {
            source_sad_nonrd as u32 <= kLowSad as u32
        } else if set_zeromv_skip_based_on_source_sad >= 2 {
            source_sad_nonrd as u32 <= kVeryLowSad as u32
        } else if set_zeromv_skip_based_on_source_sad >= 1 {
            source_sad_nonrd as u32 == kZeroSad as u32
        } else {
            false
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) enum ZeromvSkipDecision {
        None,
        MarkMode2,
        EarlyExit,
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn decide_force_zeromv_skip(
        set_zeromv_skip_based_on_source_sad: i32,
        source_sad_nonrd: SOURCE_SAD,
        increase_source_sad_thresh: i32,
        part_early_exit_zeromv: i32,
        sb_size: BLOCK_SIZE,
        tile_mi_col_end: i32,
        tile_mi_row_end: i32,
        mi_row: i32,
        mi_col: i32,
        y_sad: u32,
        uv_sad: [u32; 2],
        base_thresh_y: u32,
    ) -> ZeromvSkipDecision {
        if !is_set_force_zeromv_skip_based_on_src_sad(
            set_zeromv_skip_based_on_source_sad,
            source_sad_nonrd,
        ) {
            return ZeromvSkipDecision::None;
        }
        let shift = i32::from(increase_source_sad_thresh != 0);
        let block_width = mi_size_wide[sb_size as usize] as i32;
        let block_height = mi_size_high[sb_size as usize] as i32;
        let thresh_exit_part_y = base_thresh_y << shift;
        let mut thresh_exit_part_uv = ((3u32.wrapping_mul(thresh_exit_part_y)) >> 2) << shift;
        if source_sad_nonrd as u32 >= kVeryLowSad as u32 && part_early_exit_zeromv == 1 {
            thresh_exit_part_uv >>= 3;
        }
        if mi_col + block_width <= tile_mi_col_end
            && mi_row + block_height <= tile_mi_row_end
            && y_sad < thresh_exit_part_y
            && uv_sad[0] < thresh_exit_part_uv
            && uv_sad[1] < thresh_exit_part_uv
        {
            ZeromvSkipDecision::EarlyExit
        } else if source_sad_nonrd as u32 == kZeroSad as u32 && part_early_exit_zeromv >= 2 {
            ZeromvSkipDecision::MarkMode2
        } else {
            ZeromvSkipDecision::None
        }
    }

    pub(super) struct ThresholdContext<'a> {
        pub(super) sf: &'a SPEED_FEATURES,
        pub(super) oxcf: &'a AV1EncoderConfig,
        pub(super) rc: &'a RATE_CONTROL,
        pub(super) svc: &'a SVC,
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) frame_number: u32,
        pub(super) base_qindex: i32,
        pub(super) non_reference_frame: i32,
        pub(super) bit_depth: aom_bit_depth_t,
        pub(super) noise_estimate_enabled: bool,
        pub(super) is_intra_only: bool,
    }

    #[inline]
    pub(super) fn set_variance_partition_thresholds_core(
        ctx: &ThresholdContext<'_>,
        vbp_info: &mut VarBasedPartitionInfo,
        qindex: i32,
        content_lowsumdiff: i32,
        extract_noise_level: impl FnOnce() -> noise_level,
    ) {
        if ctx.sf.part_sf.partition_search_type as i32 != VAR_BASED_PARTITION as i32 {
            return;
        }
        let width = ctx.width;
        let height = ctx.height;
        let frame_number = ctx.frame_number;
        let ac_q = av1_ac_quant_QTX(qindex, 0, ctx.bit_depth) as i32;
        let noise_level = if !ctx.is_intra_only
            && ctx.noise_estimate_enabled
            && content_lowsumdiff != 0
            && width * height > RESOLUTION_480P
            && frame_number > 60
        {
            extract_noise_level()
        } else {
            kLow
        };
        let inputs = VbpThresholdInputs {
            is_key_frame: ctx.is_intra_only,
            ac_q,
            current_qindex: ctx.base_qindex,
            threshold_left_shift: ctx.sf.rt_sf.var_part_split_threshold_shift,
            width,
            height,
            force_large_partition_blocks_intra: ctx.sf.rt_sf.force_large_partition_blocks_intra,
            mode: ctx.oxcf.mode,
            content: ctx.oxcf.tune_cfg.content,
            speed: ctx.oxcf.speed,
            noise_estimate_enabled: ctx.noise_estimate_enabled,
            noise_level,
            frame_number,
            prefer_large_partition_blocks: ctx.sf.rt_sf.prefer_large_partition_blocks,
            non_reference_frame: ctx.non_reference_frame,
            frame_source_sad: ctx.rc.frame_source_sad,
            high_motion_content_screen_rtc: ctx.rc.high_motion_content_screen_rtc,
            var_part_based_on_qidx: ctx.sf.rt_sf.var_part_based_on_qidx,
            disable_8x8_part_based_on_qidx: ctx.sf.part_sf.disable_8x8_part_based_on_qidx,
            svc_temporal_layer_id: ctx.svc.temporal_layer_id,
            svc_number_temporal_layers: ctx.svc.number_temporal_layers,
            avg_source_sad: ctx.rc.avg_source_sad,
            blk_sad: 0,
            content_lowsumdiff,
            source_sad_nonrd: 0,
            source_sad_rd: 0,
            is_segment_id_boosted: false,
            lighting_change: 0,
        };
        compute_vbp_thresholds(&inputs, &mut vbp_info.thresholds);
        vbp_info.threshold_minmax = (15 + (qindex >> 3)) as i64;
    }

    pub(super) struct VbpParams {
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) sb_size: BLOCK_SIZE,
        pub(super) mib_size: i32,
        pub(super) bit_depth: aom_bit_depth_t,
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) base_qindex: i32,
        pub(super) frame_number: u32,
        pub(super) num_planes: i32,
        pub(super) is_intra_only: bool,
        pub(super) svc_is_key_frame: bool,
        pub(super) use_svc: i32,
        pub(super) non_reference_frame: i32,
        pub(super) set_ref_frame_config: i32,
        pub(super) thresholds: [i64; 5],
        pub(super) ref_frame_flags: i32,
        pub(super) noise_enabled: bool,
        pub(super) zeromv_skip_thresh_exit_part: [u32; BLOCK_SIZES_ALL as usize],
        pub(super) tile_mi_col_end: i32,
        pub(super) tile_mi_row_end: i32,
        // sf fields
        pub(super) skip_encoding_non_reference_slide_change: i32,
        pub(super) var_part_split_threshold_shift: i32,
        pub(super) force_large_partition_blocks_intra: i32,
        pub(super) prefer_large_partition_blocks: i32,
        pub(super) var_part_based_on_qidx: i32,
        pub(super) disable_8x8_part_based_on_qidx: i32,
        pub(super) use_nonrd_pick_mode: i32,
        pub(super) use_nonrd_altref_frame: i32,
        pub(super) use_comp_ref_nonrd: i32,
        pub(super) ref_frame_comp_nonrd_2: i32,
        pub(super) estimate_motion_for_var_based_partition: i32,
        pub(super) nonrd_prune_ref_frame_search: i32,
        pub(super) part_early_exit_zeromv: i32,
        pub(super) set_zeromv_skip_based_on_source_sad: i32,
        pub(super) increase_source_sad_thresh: i32,
        pub(super) use_rtc_tf: i32,
        pub(super) vbp_prune_16x16_split_using_min_max_sub_blk_var: bool,
        pub(super) short_circuit_low_temp_var: i32,
        // oxcf / rc / svc fields
        pub(super) mode: MODE,
        pub(super) content: aom_tune_content,
        pub(super) speed: i32,
        pub(super) enable_monochrome: bool,
        pub(super) high_source_sad: i32,
        pub(super) frame_source_sad: u64,
        pub(super) avg_source_sad: u64,
        pub(super) high_motion_content_screen_rtc: i32,
        pub(super) percent_blocks_with_motion: i32,
        pub(super) frames_since_key: i32,
        pub(super) tl_id: i32,
        pub(super) num_tl: i32,
        pub(super) sl_id: i32,
        pub(super) num_sl: i32,
        pub(super) has_lower_q: i32,
        // x / xd snapshot fields
        pub(super) segment_id: i32,
        pub(super) low_sumdiff: i32,
        pub(super) source_sad_nonrd: SOURCE_SAD,
        pub(super) source_sad_rd: SOURCE_SAD,
        pub(super) lighting_change: i32,
        pub(super) mb_right: i32,
        pub(super) mb_bottom: i32,
        pub(super) up_avail: bool,
        pub(super) left_avail: bool,
        pub(super) cur_buf_flags: i32,
        pub(super) is_hbd: bool,
        pub(super) chroma_ss_x: [i32; 2],
        pub(super) chroma_ss_y: [i32; 2],
        pub(super) xd_mi_row: i32,
        pub(super) xd_mi_col: i32,
        pub(super) mi_row: i32,
        pub(super) mi_col: i32,
        pub(super) has_sad_blk: bool,
        pub(super) resolved_qindex: i32,
        pub(super) is_segment_id_boosted: bool,
        pub(super) setjmp_ok: bool,
    }

    pub(super) struct VbpSbOutputs {
        pub(super) source_variance: u32,
        pub(super) sb_me_partition: i32,
        pub(super) sb_me_mv: int_mv,
        pub(super) sb_col_scroll: i32,
        pub(super) sb_row_scroll: i32,
        pub(super) nonrd_prune_ref_frame_search: i32,
        pub(super) color_sensitivity_sb: [u8; 2],
        pub(super) color_sensitivity_sb_g: [u8; 2],
        pub(super) color_sensitivity_sb_alt: [u8; 2],
        pub(super) force_zeromv_skip_for_sb: i32,
        pub(super) variance_low: Option<[u8; 105]>,
    }

    #[inline]
    pub(super) fn apply_sb_outputs(x: &mut MACROBLOCK, out: &VbpSbOutputs) {
        x.source_variance = out.source_variance;
        x.sb_me_partition = out.sb_me_partition;
        x.sb_me_mv = out.sb_me_mv;
        x.sb_col_scroll = out.sb_col_scroll;
        x.sb_row_scroll = out.sb_row_scroll;
        x.nonrd_prune_ref_frame_search = out.nonrd_prune_ref_frame_search;
        x.color_sensitivity_sb = out.color_sensitivity_sb;
        x.color_sensitivity_sb_g = out.color_sensitivity_sb_g;
        x.color_sensitivity_sb_alt = out.color_sensitivity_sb_alt;
        x.force_zeromv_skip_for_sb = out.force_zeromv_skip_for_sb;
        if let Some(v) = out.variance_low {
            x.part_search_info.variance_low = v;
        }
    }

    #[inline]
    pub(super) fn init_last_ref_mi(mi: &mut MB_MODE_INFO, bs: BLOCK_SIZE) {
        mi.ref_frame = [LAST_FRAME as _, NONE_FRAME as _];
        mi.bsize = bs;
        mi.mv[0].as_int = 0;
        mi.interp_filters = crate::av1::common::filter::av1_broadcast_interp_filter(BILINEAR);
    }

    #[inline]
    pub(super) fn select_ref_mi(
        mi: &mut MB_MODE_INFO,
        ch: PartitionRefChoice,
    ) -> MV_REFERENCE_FRAME {
        let rf = if ch == PartitionRefChoice::Golden {
            GOLDEN_FRAME as MV_REFERENCE_FRAME
        } else {
            ALTREF_FRAME as MV_REFERENCE_FRAME
        };
        mi.ref_frame[0] = rf;
        mi.mv[0].as_int = 0;
        rf
    }

    #[inline]
    pub(super) fn neighbor_last_mv(
        mode: PREDICTION_MODE,
        ref0: MV_REFERENCE_FRAME,
        mv0: MV,
    ) -> Option<MV> {
        (mode as i32 >= INTRA_MODE_END as i32 && ref0 as i32 == LAST_FRAME).then_some(mv0)
    }

    #[inline]
    pub(super) fn is_ref_scaled(crop_w: i32, crop_h: i32, w: i32, h: i32) -> bool {
        crop_h != h || crop_w != w
    }

    #[inline]
    pub(super) fn luma_view_dims(
        is_small_sb: bool,
        mb_right: i32,
        mb_bottom: i32,
    ) -> (usize, usize) {
        let dim = if is_small_sb { 64i32 } else { 128 };
        let pw = if mb_right < 0 {
            dim + (mb_right >> 3)
        } else {
            dim
        };
        let ph = if mb_bottom < 0 {
            dim + (mb_bottom >> 3)
        } else {
            dim
        };
        let cols = ((pw + 7) & !7).clamp(0, dim) as usize;
        let rows = ((ph + 7) & !7).clamp(0, dim) as usize;
        (rows, cols)
    }

    impl VbpParams {
        #[allow(clippy::too_many_arguments)]
        pub(super) fn extract(
            sf: &SPEED_FEATURES,
            oxcf: &AV1EncoderConfig,
            rc: &RATE_CONTROL,
            svc: &SVC,
            roi: &aom_roi_map_t,
            vbp_info: &VarBasedPartitionInfo,
            zeromv_skip_thresh_exit_part: &[u32; BLOCK_SIZES_ALL as usize],
            rtc_ref: &RTC_REF,
            seq_params: &SequenceHeader,
            tile: &TileInfo,
            cm_parts: (
                &CommonModeInfoParams,
                &CommonQuantParams,
                &segmentation,
                &DeltaQInfo,
                &CurrentFrame,
            ),
            x: &MACROBLOCK,
            mbmi0: &MB_MODE_INFO,
            cur_buf_flags: i32,
            flags: (i32, bool, bool, i32, i32, bool, bool, bool, bool),
            dims: (i32, i32, i32, i32),
        ) -> (Self, VbpSbOutputs) {
            let (mi_params, qp, seg, dq, cf) = cm_parts;
            let (mi_rows, mi_cols, base_qindex, seg_enabled, delta_q_present_flag, frame_number) = (
                mi_params.mi_rows,
                mi_params.mi_cols,
                qp.base_qindex,
                seg.enabled,
                dq.delta_q_present_flag,
                cf.frame_number,
            );
            let (
                use_svc,
                svc_is_key_frame,
                is_intra_only,
                num_planes,
                ref_frame_flags,
                noise_enabled,
                is_hbd,
                has_sad_blk,
                setjmp_ok,
            ) = flags;
            let (width, height, mi_row, mi_col) = dims;
            let xd = &x.e_mbd;
            let segment_id = mbmi0.segment_id() as i32;
            let is_segment_id_boosted = oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
                && seg_enabled != 0
                && cyclic_refresh_segment_id_boosted(segment_id) != 0;
            let sb_qindex = clamp(
                if delta_q_present_flag != 0 {
                    base_qindex + x.delta_qindex
                } else {
                    base_qindex
                },
                0,
                QINDEX_RANGE - 1,
            );
            let resolved_qindex = if is_segment_id_boosted || roi.delta_qp_enabled != 0 {
                crate::av1::common::quant_common::get_qindex(seg, segment_id, sb_qindex)
            } else {
                sb_qindex
            };
            let p = Self {
                width,
                height,
                sb_size: seq_params.sb_size,
                mib_size: seq_params.mib_size,
                bit_depth: seq_params.bit_depth,
                mi_rows,
                mi_cols,
                base_qindex,
                frame_number,
                num_planes,
                is_intra_only,
                svc_is_key_frame,
                use_svc,
                non_reference_frame: rtc_ref.non_reference_frame,
                set_ref_frame_config: rtc_ref.set_ref_frame_config,
                thresholds: vbp_info.thresholds,
                ref_frame_flags,
                noise_enabled,
                zeromv_skip_thresh_exit_part: *zeromv_skip_thresh_exit_part,
                tile_mi_col_end: tile.mi_col_end,
                tile_mi_row_end: tile.mi_row_end,
                skip_encoding_non_reference_slide_change: sf
                    .rt_sf
                    .skip_encoding_non_reference_slide_change,
                var_part_split_threshold_shift: sf.rt_sf.var_part_split_threshold_shift,
                force_large_partition_blocks_intra: sf.rt_sf.force_large_partition_blocks_intra,
                prefer_large_partition_blocks: sf.rt_sf.prefer_large_partition_blocks,
                var_part_based_on_qidx: sf.rt_sf.var_part_based_on_qidx,
                disable_8x8_part_based_on_qidx: sf.part_sf.disable_8x8_part_based_on_qidx,
                use_nonrd_pick_mode: sf.rt_sf.use_nonrd_pick_mode,
                use_nonrd_altref_frame: sf.rt_sf.use_nonrd_altref_frame,
                use_comp_ref_nonrd: sf.rt_sf.use_comp_ref_nonrd,
                ref_frame_comp_nonrd_2: sf.rt_sf.ref_frame_comp_nonrd[2],
                estimate_motion_for_var_based_partition: sf
                    .rt_sf
                    .estimate_motion_for_var_based_partition,
                nonrd_prune_ref_frame_search: sf.rt_sf.nonrd_prune_ref_frame_search,
                part_early_exit_zeromv: sf.rt_sf.part_early_exit_zeromv,
                set_zeromv_skip_based_on_source_sad: sf.rt_sf.set_zeromv_skip_based_on_source_sad,
                increase_source_sad_thresh: sf.rt_sf.increase_source_sad_thresh,
                use_rtc_tf: sf.rt_sf.use_rtc_tf,
                vbp_prune_16x16_split_using_min_max_sub_blk_var: sf
                    .rt_sf
                    .vbp_prune_16x16_split_using_min_max_sub_blk_var,
                short_circuit_low_temp_var: sf.rt_sf.short_circuit_low_temp_var,
                mode: oxcf.mode,
                content: oxcf.tune_cfg.content,
                speed: oxcf.speed,
                enable_monochrome: oxcf.tool_cfg.enable_monochrome,
                high_source_sad: rc.high_source_sad,
                frame_source_sad: rc.frame_source_sad,
                avg_source_sad: rc.avg_source_sad,
                high_motion_content_screen_rtc: rc.high_motion_content_screen_rtc,
                percent_blocks_with_motion: rc.percent_blocks_with_motion,
                frames_since_key: rc.frames_since_key,
                tl_id: svc.temporal_layer_id,
                num_tl: svc.number_temporal_layers,
                sl_id: svc.spatial_layer_id,
                num_sl: svc.number_spatial_layers,
                has_lower_q: svc.has_lower_quality_layer,
                segment_id: mbmi0.segment_id() as i32,
                low_sumdiff: x.content_state_sb.low_sumdiff,
                source_sad_nonrd: x.content_state_sb.source_sad_nonrd,
                source_sad_rd: x.content_state_sb.source_sad_rd,
                lighting_change: x.content_state_sb.lighting_change,
                mb_right: xd.mb_to_right_edge,
                mb_bottom: xd.mb_to_bottom_edge,
                up_avail: xd.up_available,
                left_avail: xd.left_available,
                cur_buf_flags,
                is_hbd,
                chroma_ss_x: [xd.plane[1].subsampling_x, xd.plane[2].subsampling_x],
                chroma_ss_y: [xd.plane[1].subsampling_y, xd.plane[2].subsampling_y],
                xd_mi_row: xd.mi_row,
                xd_mi_col: xd.mi_col,
                mi_row,
                mi_col,
                has_sad_blk,
                resolved_qindex,
                is_segment_id_boosted,
                setjmp_ok,
            };
            let out = VbpSbOutputs {
                source_variance: x.source_variance,
                sb_me_partition: x.sb_me_partition,
                sb_me_mv: x.sb_me_mv,
                sb_col_scroll: x.sb_col_scroll,
                sb_row_scroll: x.sb_row_scroll,
                nonrd_prune_ref_frame_search: x.nonrd_prune_ref_frame_search,
                color_sensitivity_sb: x.color_sensitivity_sb,
                color_sensitivity_sb_g: x.color_sensitivity_sb_g,
                color_sensitivity_sb_alt: x.color_sensitivity_sb_alt,
                force_zeromv_skip_for_sb: x.force_zeromv_skip_for_sb,
                variance_low: None,
            };
            (p, out)
        }
    }

    pub(super) enum PlaneView<'a> {
        U8([&'a [u8]; 128]),
        U16([&'a [u16]; 128]),
    }

    impl PlaneView<'_> {
        #[inline(always)]
        pub(super) fn avg_4x4(&self, x: i32, y: i32) -> i32 {
            let (x, y) = (x as usize, y as usize);
            let mut sum = 0i32;
            match self {
                PlaneView::U8(rows) => {
                    for r in 0..4 {
                        let row = &rows[y + r][x..x + 4];
                        for &px in row {
                            sum = sum.wrapping_add(i32::from(px));
                        }
                    }
                }
                PlaneView::U16(rows) => {
                    for r in 0..4 {
                        let row = &rows[y + r][x..x + 4];
                        for &px in row {
                            sum = sum.wrapping_add(i32::from(px));
                        }
                    }
                }
            }
            ((sum + 8) >> 4) as u32 as i32
        }

        #[inline(always)]
        pub(super) fn avg_8x8(&self, x: i32, y: i32) -> i32 {
            let (x, y) = (x as usize, y as usize);
            let mut sum = 0i32;
            match self {
                PlaneView::U8(rows) => {
                    for r in 0..8 {
                        let row = &rows[y + r][x..x + 8];
                        for &px in row {
                            sum = sum.wrapping_add(i32::from(px));
                        }
                    }
                }
                PlaneView::U16(rows) => {
                    for r in 0..8 {
                        let row = &rows[y + r][x..x + 8];
                        for &px in row {
                            sum = sum.wrapping_add(i32::from(px));
                        }
                    }
                }
            }
            ((sum + 32) >> 6) as u32 as i32
        }

        #[inline(always)]
        pub(super) fn avg_8x8_quad(&self, x16: i32, y16: i32) -> [i32; 4] {
            [
                self.avg_8x8(x16, y16),
                self.avg_8x8(x16 + 8, y16),
                self.avg_8x8(x16, y16 + 8),
                self.avg_8x8(x16 + 8, y16 + 8),
            ]
        }
    }

    pub(super) enum VbpOp {
        SetFixedPart(BLOCK_SIZE),
        ReadBlkSad(isize),
        ExtractNoiseLevel,
        CheckLastRef,
        SourceVariance(BLOCK_SIZE),
        AltRefSad(MV_REFERENCE_FRAME, BLOCK_SIZE, bool),
        SetupLastRef(bool, BLOCK_SIZE),
        IntProMe(BLOCK_SIZE, i32, i32, bool),
        SubpelLimits,
        MiMv0,
        NeighborMv(bool),
        FullMvSad(BLOCK_SIZE, FULLPEL_MV),
        SetMiMv0(MV),
        SelectRef(PartitionRefChoice),
        FinalizePred(bool, bool, BLOCK_SIZE),
        ChromaSad(i32, BLOCK_SIZE, Option<MV_REFERENCE_FRAME>, bool),
        AllocVt,
        SetBsize(i32, i32, BLOCK_SIZE),
        TopBsize,
        MiBsize(i32, i32),
    }

    pub(super) enum VbpRes {
        Unit,
        Bool(bool),
        U64(u64),
        U32(u32),
        Noise(noise_level),
        LastRef(bool, bool),
        IntProMe(u32, u32),
        Limits(SubpelMvLimits),
        Mv(MV),
        OptMv(Option<MV>),
        Bsize(BLOCK_SIZE),
        OptBsize(Option<BLOCK_SIZE>),
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn fill_variance_tree_leaves(
        p: &VbpParams,
        is_key_frame: bool,
        is_small_sb: bool,
        num_64x64_blocks: usize,
        src: &PlaneView<'_>,
        dst: Option<&PlaneView<'_>>,
        thresholds: &[i64; 5],
        tree: &mut VarTree,
        force_split: &mut [PART_EVAL_STATUS; 85],
        avg_16x16: &mut [[i32; 4]; 4],
        maxvar_16x16: &mut [[i32; 4]; 4],
        minvar_16x16: &mut [[i32; 4]; 4],
    ) {
        c_assert!(
            !is_key_frame || dst.is_none(),
            c"IMPLIES(is_key_frame, dst_buf == NULL)",
            c"upstream/aom/av1/encoder/var_based_part.c",
            1120,
            c"fill_variance_tree_leaves"
        );
        let mut pixels_wide = if is_small_sb { 64 } else { 128 };
        let mut pixels_high = if is_small_sb { 64 } else { 128 };
        if p.mb_right < 0 {
            pixels_wide += p.mb_right >> 3;
        }
        if p.mb_bottom < 0 {
            pixels_high += p.mb_bottom >> 3;
        }
        let border_offset_4x4 = if !is_key_frame && p.use_rtc_tf != 0 {
            4
        } else {
            0
        };

        for blk64_idx in 0..num_64x64_blocks {
            let x64_idx = ((blk64_idx as i32) & 0x1) << 6;
            let y64_idx = ((blk64_idx as i32) >> 0x1) << 6;
            let blk64_scale_idx = blk64_idx << 2;
            force_split[blk64_idx + 1] = PART_EVAL_ALL as PART_EVAL_STATUS;
            let sub64 = &mut tree.sub64[blk64_idx];

            for lvl1_idx in 0..4 {
                let x32_idx = x64_idx + (((lvl1_idx as i32) & 0x1) << 5);
                let y32_idx = y64_idx + (((lvl1_idx as i32) >> 0x1) << 5);
                let lvl1_scale_idx = (blk64_scale_idx + lvl1_idx) << 2;
                force_split[5 + blk64_scale_idx + lvl1_idx] = PART_EVAL_ALL as PART_EVAL_STATUS;
                avg_16x16[blk64_idx][lvl1_idx] = 0;
                maxvar_16x16[blk64_idx][lvl1_idx] = 0;
                minvar_16x16[blk64_idx][lvl1_idx] = i32::MAX;

                for lvl2_idx in 0..4 {
                    let x16_idx = x32_idx + (((lvl2_idx as i32) & 0x1) << 4);
                    let y16_idx = y32_idx + (((lvl2_idx as i32) >> 0x1) << 4);
                    let split_index = 21 + lvl1_scale_idx + lvl2_idx;
                    force_split[split_index] = PART_EVAL_ALL as PART_EVAL_STATUS;

                    if is_key_frame {
                        for lvl3_idx in 0..4 {
                            let x8_idx = x16_idx + (((lvl3_idx as i32) & 0x1) << 3);
                            let y8_idx = y16_idx + (((lvl3_idx as i32) >> 0x1) << 3);
                            let mut leaves4 = [make_vpartvar(0, 0, 0); 4];
                            for idx in 0..4 {
                                let x4_idx = x8_idx + (((idx as i32) & 0x1) << 2);
                                let y4_idx = y8_idx + (((idx as i32) >> 0x1) << 2);
                                if x4_idx < pixels_wide - border_offset_4x4
                                    && y4_idx < pixels_high - border_offset_4x4
                                {
                                    let sum = src.avg_4x4(x4_idx, y4_idx) - 128;
                                    leaves4[idx] = make_vpartvar((sum * sum) as u32, sum, 0);
                                }
                            }
                            sub64.b8_none[lvl1_idx][lvl2_idx][lvl3_idx] =
                                fill_variance_node(leaves4).none;
                        }
                    } else {
                        let dst_v = dst.expect("non-null dst_buf on inter frame");
                        let mut leaves8 = [make_vpartvar(0, 0, 0); 4];
                        if !p.is_hbd && all_blks_inside(x16_idx, y16_idx, pixels_wide, pixels_high)
                        {
                            let src_avg = src.avg_8x8_quad(x16_idx, y16_idx);
                            let dst_avg = dst_v.avg_8x8_quad(x16_idx, y16_idx);
                            for idx in 0..4 {
                                let sum = src_avg[idx] - dst_avg[idx];
                                leaves8[idx] = make_vpartvar((sum * sum) as u32, sum, 0);
                            }
                        } else {
                            for idx in 0..4 {
                                let x8_idx = x16_idx + (((idx as i32) & 0x1) << 3);
                                let y8_idx = y16_idx + (((idx as i32) >> 0x1) << 3);
                                if x8_idx < pixels_wide && y8_idx < pixels_high {
                                    let sum =
                                        src.avg_8x8(x8_idx, y8_idx) - dst_v.avg_8x8(x8_idx, y8_idx);
                                    leaves8[idx] = make_vpartvar((sum * sum) as u32, sum, 0);
                                }
                            }
                        }
                        sub64.b8_none[lvl1_idx][lvl2_idx] = leaves8;
                        sub64.b16[lvl1_idx][lvl2_idx] = fill_variance_node(leaves8);
                        let val_none_var =
                            compute_variance(&mut sub64.b16[lvl1_idx][lvl2_idx].none);
                        avg_16x16[blk64_idx][lvl1_idx] += val_none_var;
                        if val_none_var < minvar_16x16[blk64_idx][lvl1_idx] {
                            minvar_16x16[blk64_idx][lvl1_idx] = val_none_var;
                        }
                        if val_none_var > maxvar_16x16[blk64_idx][lvl1_idx] {
                            maxvar_16x16[blk64_idx][lvl1_idx] = val_none_var;
                        }
                        if val_none_var as i64 > thresholds[3] {
                            force_split[split_index] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                            force_split[5 + blk64_scale_idx + lvl1_idx] =
                                PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                            force_split[blk64_idx + 1] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                            force_split[0] = PART_EVAL_ONLY_SPLIT as PART_EVAL_STATUS;
                        }
                    }
                }
            }
        }
    }

    #[inline(always)]
    pub(super) fn choose_var_based_partitioning_core(
        p: &VbpParams,
        out: &mut VbpSbOutputs,
        host: &mut impl FnMut(VbpOp) -> VbpRes,
        with_luma: impl FnOnce(
            usize,
            usize,
            bool,
            &mut dyn FnMut(&PlaneView<'_>, Option<&PlaneView<'_>>),
        ),
    ) -> i32 {
        let mut is_key_frame = p.is_intra_only || (p.use_svc != 0 && p.svc_is_key_frame);
        c_assert!(
            p.sb_size as i32 == BLOCK_64X64 as i32 || p.sb_size as i32 == BLOCK_128X128 as i32,
            c"cm->seq_params->sb_size == BLOCK_64X64 || cm->seq_params->sb_size == BLOCK_128X128",
            c"upstream/aom/av1/encoder/var_based_part.c",
            1638,
            c"av1_choose_var_based_partitioning"
        );
        let is_small_sb = p.sb_size as i32 == BLOCK_64X64 as i32;
        let num_64x64_blocks = if is_small_sb { 1usize } else { 4usize };
        let bsize = if is_small_sb {
            BLOCK_64X64 as BLOCK_SIZE
        } else {
            BLOCK_128X128 as BLOCK_SIZE
        };

        if p.skip_encoding_non_reference_slide_change != 0
            && p.high_source_sad != 0
            && p.non_reference_frame != 0
        {
            host(VbpOp::SetFixedPart(bsize));
            out.force_zeromv_skip_for_sb = 1;
            return 0;
        }

        let mut thresholds = p.thresholds;
        let mut blk_sad = 0u64;
        if p.has_sad_blk && p.sl_id == p.num_sl - 1 {
            let sb_size_by_mb = if p.sb_size as i32 == BLOCK_128X128 as i32 {
                p.mib_size >> 1
            } else {
                p.mib_size
            };
            let sb_cols = (p.mi_cols + sb_size_by_mb - 1) / sb_size_by_mb;
            let sbi_col = p.mi_col / sb_size_by_mb;
            let sbi_row = p.mi_row / sb_size_by_mb;
            let VbpRes::U64(v) = host(VbpOp::ReadBlkSad((sbi_col + sbi_row * sb_cols) as isize))
            else {
                unreachable!();
            };
            blk_sad = v;
        }

        let is_segment_id_boosted = p.is_segment_id_boosted;
        let qindex = p.resolved_qindex;
        let thresh_noise_level = if !p.is_intra_only
            && p.noise_enabled
            && p.low_sumdiff != 0
            && p.width * p.height > RESOLUTION_480P
            && p.frame_number > 60
        {
            let VbpRes::Noise(n) = host(VbpOp::ExtractNoiseLevel) else {
                unreachable!();
            };
            n
        } else {
            kLow
        };
        let thresh_inputs = VbpThresholdInputs {
            is_key_frame: p.is_intra_only,
            ac_q: av1_ac_quant_QTX(qindex, 0, p.bit_depth) as i32,
            current_qindex: p.base_qindex,
            threshold_left_shift: p.var_part_split_threshold_shift,
            width: p.width,
            height: p.height,
            force_large_partition_blocks_intra: p.force_large_partition_blocks_intra,
            mode: p.mode,
            content: p.content,
            speed: p.speed,
            noise_estimate_enabled: p.noise_enabled,
            noise_level: thresh_noise_level,
            frame_number: p.frame_number,
            prefer_large_partition_blocks: p.prefer_large_partition_blocks,
            non_reference_frame: p.non_reference_frame,
            frame_source_sad: p.frame_source_sad,
            high_motion_content_screen_rtc: p.high_motion_content_screen_rtc,
            var_part_based_on_qidx: p.var_part_based_on_qidx,
            disable_8x8_part_based_on_qidx: p.disable_8x8_part_based_on_qidx,
            svc_temporal_layer_id: p.tl_id,
            svc_number_temporal_layers: p.num_tl,
            avg_source_sad: p.avg_source_sad,
            blk_sad,
            content_lowsumdiff: p.low_sumdiff,
            source_sad_nonrd: p.source_sad_nonrd as i32,
            source_sad_rd: p.source_sad_rd as i32,
            is_segment_id_boosted,
            lighting_change: p.lighting_change,
        };
        compute_vbp_thresholds(&thresh_inputs, &mut thresholds);
        out.variance_low = Some([0u8; 105]);

        let mut scaled_ref_last = false;
        let mut has_last_ref = false;
        if !p.is_intra_only {
            let VbpRes::LastRef(force_kf, scaled) = host(VbpOp::CheckLastRef) else {
                unreachable!();
            };
            scaled_ref_last = scaled;
            has_last_ref = !force_kf;
            if force_kf {
                is_key_frame = true;
            }
        }

        out.source_variance = u32::MAX;
        if p.use_nonrd_pick_mode != 0 && p.source_sad_nonrd as u32 > kLowSad as u32 {
            let VbpRes::U32(sv) = host(VbpOp::SourceVariance(p.sb_size)) else {
                unreachable!();
            };
            out.source_variance = sv;
        }

        let mut y_sad = u32::MAX;
        let mut y_sad_g = u32::MAX;
        let mut y_sad_alt = u32::MAX;
        let mut y_sad_last = u32::MAX;
        let mut ref_frame_partition = LAST_FRAME as MV_REFERENCE_FRAME;
        let mut is_zero_motion = true;
        let mut has_dst_buf = false;

        if !is_key_frame {
            c_assert!(
                has_last_ref,
                c"yv12 != NULL",
                c"upstream/aom/av1/encoder/var_based_part.c",
                1405,
                c"setup_planes"
            );
            let use_last_ref = (p.ref_frame_flags & AOM_LAST_FLAG as i32) != 0 || p.num_sl > 1;
            let use_golden_ref = (p.ref_frame_flags & AOM_GOLD_FLAG as i32) != 0;
            let use_alt_ref = p.set_ref_frame_config != 0
                || p.use_nonrd_altref_frame != 0
                || (p.use_comp_ref_nonrd != 0 && p.ref_frame_comp_nonrd_2 == 1);

            if (p.num_sl == 1 || p.has_lower_q != 0)
                && use_golden_ref
                && (p.source_sad_nonrd as u32 != kZeroSad as u32 || !use_last_ref)
            {
                let VbpRes::U32(sad) = host(VbpOp::AltRefSad(
                    GOLDEN_FRAME as MV_REFERENCE_FRAME,
                    bsize,
                    use_last_ref,
                )) else {
                    unreachable!();
                };
                y_sad_g = sad;
            }
            if (p.num_sl == 1 || p.has_lower_q != 0)
                && use_alt_ref
                && (p.ref_frame_flags & AOM_ALT_FLAG as i32) != 0
                && (p.source_sad_nonrd as u32 != kZeroSad as u32 || !use_last_ref)
            {
                let VbpRes::U32(sad) = host(VbpOp::AltRefSad(
                    ALTREF_FRAME as MV_REFERENCE_FRAME,
                    bsize,
                    use_last_ref,
                )) else {
                    unreachable!();
                };
                y_sad_alt = sad;
            }

            if use_last_ref {
                host(VbpOp::SetupLastRef(scaled_ref_last, p.sb_size));
                let mut est_motion = p.estimate_motion_for_var_based_partition;
                if est_motion > 2 && p.source_sad_nonrd as i32 > kMedSad as i32 {
                    est_motion = 2;
                }
                if (est_motion == 1 || est_motion == 2)
                    && p.mb_right >= 0
                    && p.mb_bottom >= 0
                    && out.source_variance > 100
                    && p.source_sad_nonrd as i32 > kLowSad as i32
                {
                    let (large_search, col_sw, row_sw) = int_pro_me_search_sizes(
                        p.content,
                        p.source_sad_nonrd as i32,
                        p.width,
                        p.height,
                        p.high_motion_content_screen_rtc,
                        p.sb_size,
                    );
                    let VbpRes::IntProMe(me_sad, y_sad_zero) =
                        host(VbpOp::IntProMe(p.sb_size, col_sw, row_sw, large_search))
                    else {
                        unreachable!();
                    };
                    y_sad = me_sad;
                    if large_search {
                        let thresh_sad = if p.sb_size as i32 == BLOCK_128X128 as i32 {
                            50000u32
                        } else {
                            20000u32
                        };
                        if y_sad < (y_sad_zero >> 1) && y_sad < thresh_sad {
                            let VbpRes::Mv(mv0) = host(VbpOp::MiMv0) else {
                                unreachable!();
                            };
                            out.sb_me_partition = 1;
                            out.sb_me_mv = int_mv { as_mv: mv0 };
                            if p.tl_id == 0 {
                                if (mv0.col as i32).wrapping_abs() > 16 && mv0.row == 0 {
                                    out.sb_col_scroll += 1;
                                } else if (mv0.row as i32).wrapping_abs() > 16 && mv0.col == 0 {
                                    out.sb_row_scroll += 1;
                                }
                            }
                        } else {
                            out.sb_me_partition = 0;
                            y_sad = y_sad_zero;
                            host(VbpOp::SetMiMv0(MV { row: 0, col: 0 }));
                        }
                    }
                }
                if y_sad == u32::MAX {
                    let VbpRes::U32(sad) = host(VbpOp::FullMvSad(bsize, kZeroFullMv)) else {
                        unreachable!();
                    };
                    y_sad = sad;
                }
                if est_motion >= 2
                    && (p.up_avail || p.left_avail)
                    && !(est_motion > 2 && p.source_sad_nonrd as i32 > kMedSad as i32)
                {
                    let mut above_y_sad = u32::MAX;
                    let mut left_y_sad = u32::MAX;
                    let mut above_mv = kZeroFullMv;
                    let mut left_mv = kZeroFullMv;
                    let VbpRes::Limits(subpel_mv_limits) = host(VbpOp::SubpelLimits) else {
                        unreachable!();
                    };
                    let VbpRes::Mv(cur_mv0) = host(VbpOp::MiMv0) else {
                        unreachable!();
                    };
                    let best_mv = get_fullmv_from_mv(&cur_mv0);
                    let multi = if est_motion > 2 && p.source_sad_nonrd as i32 > kLowSad as i32 {
                        7u32
                    } else {
                        8u32
                    };
                    if p.up_avail {
                        let VbpRes::OptMv(opt_mv) = host(VbpOp::NeighborMv(true)) else {
                            unreachable!();
                        };
                        if let Some(mut temp) = opt_mv {
                            clamp_mv(&mut temp, &subpel_mv_limits);
                            above_mv = get_fullmv_from_mv(&temp);
                            if mv_distance(best_mv, above_mv) > 0 {
                                let VbpRes::U32(sad) = host(VbpOp::FullMvSad(bsize, above_mv))
                                else {
                                    unreachable!();
                                };
                                above_y_sad = sad;
                            }
                        }
                    }
                    if p.left_avail {
                        let VbpRes::OptMv(opt_mv) = host(VbpOp::NeighborMv(false)) else {
                            unreachable!();
                        };
                        if let Some(mut temp) = opt_mv {
                            clamp_mv(&mut temp, &subpel_mv_limits);
                            left_mv = get_fullmv_from_mv(&temp);
                            if mv_distance(best_mv, left_mv) > 0
                                && mv_distance(above_mv, left_mv) > 0
                            {
                                let VbpRes::U32(sad) = host(VbpOp::FullMvSad(bsize, left_mv))
                                else {
                                    unreachable!();
                                };
                                left_y_sad = sad;
                            }
                        }
                    }
                    if above_y_sad < (multi.wrapping_mul(y_sad) >> 3) && above_y_sad < left_y_sad {
                        y_sad = above_y_sad;
                        let mut mv = get_mv_from_fullmv(&above_mv);
                        clamp_mv(&mut mv, &subpel_mv_limits);
                        host(VbpOp::SetMiMv0(mv));
                    }
                    if left_y_sad < (multi.wrapping_mul(y_sad) >> 3) && left_y_sad < above_y_sad {
                        y_sad = left_y_sad;
                        let mut mv = get_mv_from_fullmv(&left_mv);
                        clamp_mv(&mut mv, &subpel_mv_limits);
                        host(VbpOp::SetMiMv0(mv));
                    }
                }
                y_sad_last = y_sad;
            }

            let choice = choose_partition_ref(p.sl_id, p.has_lower_q, y_sad, y_sad_g, y_sad_alt);
            match choice {
                PartitionRefChoice::Golden => {
                    y_sad = y_sad_g;
                    ref_frame_partition = GOLDEN_FRAME as MV_REFERENCE_FRAME;
                    out.nonrd_prune_ref_frame_search = 0;
                    out.sb_me_partition = 0;
                    host(VbpOp::SelectRef(choice));
                }
                PartitionRefChoice::Altref => {
                    y_sad = y_sad_alt;
                    ref_frame_partition = ALTREF_FRAME as MV_REFERENCE_FRAME;
                    out.nonrd_prune_ref_frame_search = 0;
                    out.sb_me_partition = 0;
                    host(VbpOp::SelectRef(choice));
                }
                PartitionRefChoice::Last => {
                    ref_frame_partition = LAST_FRAME as MV_REFERENCE_FRAME;
                    out.nonrd_prune_ref_frame_search = p.nonrd_prune_ref_frame_search;
                }
            }
            let VbpRes::Mv(cur_mv0) = host(VbpOp::MiMv0) else {
                unreachable!();
            };
            is_zero_motion = cur_mv0.row == 0 && cur_mv0.col == 0;
            let VbpRes::Bool(has_dst) = host(VbpOp::FinalizePred(
                is_zero_motion,
                scaled_ref_last,
                p.sb_size,
            )) else {
                unreachable!();
            };
            has_dst_buf = has_dst;
        }

        let mut uv_sad = [0u32; 2];
        if !is_key_frame && !p.enable_monochrome {
            let (shift_upper, shift_lower, fac_uv) = chroma_check_params(
                p.content,
                p.width,
                p.height,
                p.high_source_sad,
                p.percent_blocks_with_motion,
                p.frame_source_sad,
                p.source_sad_nonrd as i32,
                out.source_variance,
            );
            let mut uv_sad_g = 0u32;
            let mut uv_sad_alt = 0u32;
            for plane in AOM_PLANE_U..MAX_MB_PLANE {
                let c_idx = (plane - 1) as usize;
                let bs = get_plane_block_size(bsize, p.chroma_ss_x[c_idx], p.chroma_ss_y[c_idx]);
                if bs as i32 != BLOCK_INVALID as i32 {
                    let VbpRes::U32(uv) = host(VbpOp::ChromaSad(plane, bs, None, !is_zero_motion))
                    else {
                        unreachable!();
                    };
                    uv_sad[c_idx] = uv;
                    if y_sad_g != u32::MAX {
                        let VbpRes::U32(v) = host(VbpOp::ChromaSad(
                            plane,
                            bs,
                            Some(GOLDEN_FRAME as MV_REFERENCE_FRAME),
                            false,
                        )) else {
                            unreachable!();
                        };
                        uv_sad_g = v;
                    }
                    if y_sad_alt != u32::MAX {
                        let VbpRes::U32(v) = host(VbpOp::ChromaSad(
                            plane,
                            bs,
                            Some(ALTREF_FRAME as MV_REFERENCE_FRAME),
                            false,
                        )) else {
                            unreachable!();
                        };
                        uv_sad_alt = v;
                    }
                }
                out.color_sensitivity_sb[c_idx] =
                    classify_color_sensitivity(uv_sad[c_idx], y_sad_last, shift_upper, shift_lower);
                out.color_sensitivity_sb_g[c_idx] =
                    u8::from(uv_sad_g > y_sad_g.wrapping_div(fac_uv));
                out.color_sensitivity_sb_alt[c_idx] =
                    u8::from(uv_sad_alt > y_sad_alt.wrapping_div(fac_uv));
            }
        }

        out.force_zeromv_skip_for_sb = 0;
        c_assert!(
            p.setjmp_ok,
            c"(xd->error_info)->setjmp",
            c"upstream/aom/av1/encoder/var_based_part.c",
            1761,
            c"av1_choose_var_based_partitioning"
        );
        host(VbpOp::AllocVt);

        let mi_mv0_zero = {
            let VbpRes::Mv(mv0) = host(VbpOp::MiMv0) else {
                unreachable!();
            };
            mv0.row == 0 && mv0.col == 0
        };
        if !is_key_frame
            && p.part_early_exit_zeromv != 0
            && p.frames_since_key > 30
            && p.segment_id == CR_SEGMENT_ID_BASE
            && ref_frame_partition as i32 == LAST_FRAME as i32
            && mi_mv0_zero
        {
            match decide_force_zeromv_skip(
                p.set_zeromv_skip_based_on_source_sad,
                p.source_sad_nonrd,
                p.increase_source_sad_thresh,
                p.part_early_exit_zeromv,
                p.sb_size,
                p.tile_mi_col_end,
                p.tile_mi_row_end,
                p.mi_row,
                p.mi_col,
                y_sad,
                uv_sad,
                p.zeromv_skip_thresh_exit_part[bsize as usize],
            ) {
                ZeromvSkipDecision::EarlyExit => {
                    host(VbpOp::SetBsize(p.mi_row, p.mi_col, bsize));
                    out.force_zeromv_skip_for_sb = 1;
                    return 0;
                }
                ZeromvSkipDecision::MarkMode2 => {
                    out.force_zeromv_skip_for_sb = 2;
                }
                ZeromvSkipDecision::None => {}
            }
        }

        let noise_level = if p.noise_enabled {
            let VbpRes::Noise(n) = host(VbpOp::ExtractNoiseLevel) else {
                unreachable!();
            };
            n
        } else {
            kLow
        };

        let mut tree = VarTree::new();
        let mut force_split = [PART_EVAL_ALL as PART_EVAL_STATUS; 85];
        let mut avg_16x16 = [[0i32; 4]; 4];
        let mut maxvar_16x16 = [[0i32; 4]; 4];
        let mut minvar_16x16 = [[0i32; 4]; 4];
        let leaf_hbd = if is_key_frame {
            (p.cur_buf_flags & YV12_FLAG_HIGHBITDEPTH) != 0
        } else {
            p.is_hbd
        };
        let (view_rows, view_cols) = luma_view_dims(is_small_sb, p.mb_right, p.mb_bottom);
        let _ = has_dst_buf;
        with_luma(view_rows, view_cols, leaf_hbd, &mut |src_view, dst_view| {
            fill_variance_tree_leaves(
                p,
                is_key_frame,
                is_small_sb,
                num_64x64_blocks,
                src_view,
                dst_view,
                &thresholds,
                &mut tree,
                &mut force_split,
                &mut avg_16x16,
                &mut maxvar_16x16,
                &mut minvar_16x16,
            );
        });

        let mut frame_sad_thresh = 20000u64;
        if p.num_tl > 2 && p.tl_id == 0 {
            frame_sad_thresh <<= 1;
        }
        let agg_inputs = AggregateInputs {
            is_key_frame,
            is_small_sb,
            num_64x64_blocks,
            vbp_prune_16x16: p.vbp_prune_16x16_split_using_min_max_sub_blk_var,
            is_360p_or_smaller: p.width * p.height <= RESOLUTION_360P,
            frame_sad_thresh,
            prefer_large_partition_blocks: p.prefer_large_partition_blocks,
            source_sad_nonrd: p.source_sad_nonrd,
            frame_source_sad: p.frame_source_sad,
            check_noise_lvl: noise_level as u32 >= kMedium as u32
                || p.use_svc != 0
                || p.prefer_large_partition_blocks != 0,
        };
        let vt_ctx = VtPartContext {
            sb_size: p.sb_size,
            tile_mi_col_end: p.tile_mi_col_end,
            tile_mi_row_end: p.tile_mi_row_end,
            mi_cols: p.mi_cols,
            mi_rows: p.mi_rows,
            is_intra_only: p.is_intra_only,
            u_subsampling_x: p.chroma_ss_x[0],
            u_subsampling_y: p.chroma_ss_y[0],
        };
        aggregate_and_partition(
            &mut tree,
            &mut force_split,
            &avg_16x16,
            &maxvar_16x16,
            &minvar_16x16,
            &thresholds,
            &agg_inputs,
            &vt_ctx,
            p.mi_row,
            p.mi_col,
            &mut |r, c, bs| {
                host(VbpOp::SetBsize(r, c, bs));
            },
        );

        if p.short_circuit_low_temp_var != 0 && ref_frame_partition as i32 == LAST_FRAME as i32 {
            let VbpRes::Bsize(top_bsize) = host(VbpOp::TopBsize) else {
                unreachable!();
            };
            let var_low = out.variance_low.get_or_insert([0u8; 105]);
            set_low_temp_var_flag(
                var_low,
                top_bsize,
                &tree,
                &thresholds,
                is_small_sb,
                p.mi_row,
                p.mi_col,
                |r, c| {
                    let VbpRes::OptBsize(b) = host(VbpOp::MiBsize(r, c)) else {
                        unreachable!();
                    };
                    b
                },
            );
        }

        0
    }
}

// SAFETY: caller guarantees `variance_low` points to at least 25 initialized `u8` entries.
pub unsafe extern "C-unwind" fn av1_get_force_skip_low_temp_var_small_sb(
    variance_low: *const u8,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    match core_impl::force_skip_low_temp_var_small_sb_index(mi_row, mi_col, bsize) {
        Some(idx) => variance_low.add(idx).read() as i32,
        None => 0,
    }
}

// SAFETY: caller guarantees `variance_low` points to at least 105 initialized `u8` entries.
pub unsafe extern "C-unwind" fn av1_get_force_skip_low_temp_var(
    variance_low: *const u8,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    match core_impl::force_skip_low_temp_var_index(mi_row, mi_col, bsize) {
        Some(idx) => variance_low.add(idx).read() as i32,
        None => 0,
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// `common.seq_params`, and `vbp_info`. Individual disjoint fields are projected
// through raw pointers (never whole-struct `&(*cpi).common`) so `vbp_info` does
// not alias read-only configuration fields or `noise_estimate`.
pub unsafe extern "C-unwind" fn av1_set_variance_partition_thresholds(
    cpi: *mut AV1_COMP,
    qindex: i32,
    content_lowsumdiff: i32,
) {
    let cm = &raw const (*cpi).common;
    let ctx = core_impl::ThresholdContext {
        sf: &*(&raw const (*cpi).sf),
        oxcf: &*(&raw const (*cpi).oxcf),
        rc: &*(&raw const (*cpi).rc),
        svc: &*(&raw const (*cpi).svc),
        width: (*cm).width,
        height: (*cm).height,
        frame_number: (*cm).current_frame.frame_number,
        base_qindex: (*cm).quant_params.base_qindex,
        non_reference_frame: (*(*cpi).ppi).rtc_ref.non_reference_frame,
        bit_depth: (*(*cm).seq_params).bit_depth,
        noise_estimate_enabled: (*cpi).noise_estimate.enabled != 0,
        is_intra_only: frame_is_intra_only(cm) != 0,
    };
    core_impl::set_variance_partition_thresholds_core(
        &ctx,
        &mut *(&raw mut (*cpi).vbp_info),
        qindex,
        content_lowsumdiff,
        || av1_noise_estimate_extract_level(&raw mut (*cpi).noise_estimate),
    );
}

// SAFETY: caller guarantees `cpi`, `tile`, `td`, and `x` point to valid structures for the
// current superblock at `(mi_row, mi_col)`, with `xd->error_info` carrying an active jump
// buffer and valid frame/reference/MI buffers matching `cm->seq_params->sb_size`.
// Only disjoint read-only fields are snapshotted before any mutable raw-pointer call
// (never whole-struct `&*cpi` or `&(*cpi).common`), and `x` is exclusively owned by this
// thread. Per-row luma views in `with_luma` borrow only `[0..cols]` on each row `0..rows`
// (`cols <= sb_dim`), keeping every slice strictly inside the current tile's columns so
// sibling tile workers concurrently writing neighboring tile columns never alias.
pub unsafe extern "C-unwind" fn av1_choose_var_based_partitioning(
    cpi: *mut AV1_COMP,
    tile: *const TileInfo,
    _td: *mut ThreadData,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let (cm, xd, ppi) = (&raw mut (*cpi).common, &raw mut (*x).e_mbd, (*cpi).ppi);
    let (width, height) = ((*cm).width, (*cm).height);
    let mut sf_no_scale: scale_factors = core::mem::zeroed();
    av1_setup_scale_factors_for_frame(&raw mut sf_no_scale, width, height, width, height);
    let (use_svc, tl_id) = ((*ppi).use_svc, (*cpi).svc.temporal_layer_id);
    let svc_kf =
        use_svc != 0 && (*(*cpi).svc.layer_context.offset(tl_id as isize)).is_key_frame != 0;
    let (params, mut sb_out) = core_impl::VbpParams::extract(
        &*(&raw const (*cpi).sf),
        &*(&raw const (*cpi).oxcf),
        &*(&raw const (*cpi).rc),
        &*(&raw const (*cpi).svc),
        &*(&raw const (*cpi).roi),
        &*(&raw const (*cpi).vbp_info),
        &*(&raw const (*cpi).zeromv_skip_thresh_exit_part),
        &*(&raw const (*ppi).rtc_ref),
        &*(*cm).seq_params,
        &*tile,
        (
            &*(&raw const (*cm).mi_params),
            &*(&raw const (*cm).quant_params),
            &*(&raw const (*cm).seg),
            &*(&raw const (*cm).delta_q_info),
            &*(&raw const (*cm).current_frame),
        ),
        &*x,
        &**(*xd).mi,
        (*(*xd).cur_buf).flags,
        (
            use_svc,
            svc_kf,
            frame_is_intra_only(cm) != 0,
            av1_num_planes(cm),
            (*cpi).ref_frame_flags,
            (*cpi).noise_estimate.enabled != 0,
            is_cur_buf_hbd(xd) != 0,
            !(*cpi).src_sad_blk_64x64.is_null(),
            (*(*xd).error_info).setjmp != 0,
        ),
        (width, height, mi_row, mi_col),
    );
    let (src_buf, src_stride) = ((*x).plane[0].src.buf, (*x).plane[0].src.stride);
    let (mut yv12_last, mut yv12_g, mut yv12_alt) = (ptr::null(), ptr::null(), ptr::null());
    let mut vt: *mut VP128x128 = ptr::null_mut();
    let (dst_buf, dst_stride) = (Cell::new(ptr::null()), Cell::new(0i32));
    let sdf =
        |bs: BLOCK_SIZE, sb, ss, rb, rs| (*ppi).fn_ptr[bs as usize].sdf.unwrap()(sb, ss, rb, rs);
    let resolve_ref = |rf: MV_REFERENCE_FRAME| -> (*const YV12_BUFFER_CONFIG, bool) {
        let r = get_ref_frame_yv12_buf(cm, rf);
        let sc = !r.is_null()
            && core_impl::is_ref_scaled(
                (*r).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                (*r).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                width,
                height,
            );
        (
            if sc {
                av1_get_scaled_ref_frame(cpi, rf as i32) as *const _
            } else {
                r
            },
            sc,
        )
    };
    let setup_pre = |yv: *const YV12_BUFFER_CONFIG, rf: MV_REFERENCE_FRAME, sc: bool| {
        let s = if sc {
            ptr::null_mut()
        } else {
            get_ref_scale_factors(cm, rf)
        };
        av1_setup_pre_planes(xd, 0, yv, mi_row, mi_col, s, params.num_planes);
    };
    let ret = core_impl::choose_var_based_partitioning_core(
        &params,
        &mut sb_out,
        &mut |op: core_impl::VbpOp| -> core_impl::VbpRes {
            use core_impl::{VbpOp, VbpRes};
            match op {
                VbpOp::SetFixedPart(bs) => {
                    let gi = get_mi_grid_idx(&raw mut (*cm).mi_params, mi_row, mi_col);
                    av1_set_fixed_partitioning(
                        cpi,
                        tile,
                        (*cm).mi_params.mi_grid_base.offset(gi as isize),
                        mi_row,
                        mi_col,
                        bs,
                    );
                    VbpRes::Unit
                }
                VbpOp::ReadBlkSad(idx) => VbpRes::U64(*(*cpi).src_sad_blk_64x64.offset(idx)),
                VbpOp::ExtractNoiseLevel => VbpRes::Noise(av1_noise_estimate_extract_level(
                    &raw mut (*cpi).noise_estimate,
                )),
                VbpOp::CheckLastRef => {
                    let (r, sc) = resolve_ref(LAST_FRAME as _);
                    yv12_last = r;
                    VbpRes::LastRef(r.is_null(), sc)
                }
                VbpOp::SourceVariance(bs) => VbpRes::U32(av1_get_perpixel_variance_facade(
                    cpi,
                    xd,
                    &raw const (*x).plane[0].src,
                    bs,
                    AOM_PLANE_Y,
                )),
                VbpOp::AltRefSad(rf, bs, ulr) => {
                    let (buf, sc) = resolve_ref(rf);
                    if rf as i32 == GOLDEN_FRAME {
                        yv12_g = buf;
                    } else {
                        yv12_alt = buf;
                    }
                    VbpRes::U32(if !buf.is_null() && (buf != yv12_last || !ulr) {
                        setup_pre(buf, rf, sc);
                        let p = &(*xd).plane[0].pre[0];
                        sdf(bs, src_buf, src_stride, p.buf, p.stride)
                    } else {
                        u32::MAX
                    })
                }
                VbpOp::SetupLastRef(sc, bs) => {
                    setup_pre(yv12_last, LAST_FRAME as _, sc);
                    core_impl::init_last_ref_mi(&mut **(*xd).mi, bs);
                    VbpRes::Unit
                }
                VbpOp::IntProMe(bs, csw, rsw, ls) => {
                    let mut z = 0u32;
                    let s = av1_int_pro_motion_estimation(
                        cpi,
                        x,
                        bs,
                        mi_row,
                        mi_col,
                        &raw const kZeroMv,
                        &raw mut z,
                        csw,
                        rsw,
                        1,
                        i32::from(ls),
                    );
                    VbpRes::IntProMe(s, z)
                }
                VbpOp::SubpelLimits => {
                    let mut lim: SubpelMvLimits = core::mem::zeroed();
                    av1_set_subpel_mv_search_range(
                        &raw mut lim,
                        &raw const (*x).mv_limits,
                        &raw const kZeroMv,
                    );
                    VbpRes::Limits(lim)
                }
                VbpOp::MiMv0 => VbpRes::Mv((**(*xd).mi).mv[0].as_mv),
                VbpOp::NeighborMv(above) => {
                    let nb = if above {
                        (*xd).above_mbmi
                    } else {
                        (*xd).left_mbmi
                    };
                    VbpRes::OptMv(core_impl::neighbor_last_mv(
                        (*nb).mode,
                        (*nb).ref_frame[0],
                        (*nb).mv[0].as_mv,
                    ))
                }
                VbpOp::FullMvSad(bs, fmv) => {
                    let p0 = &raw const (*xd).plane[0].pre[0];
                    VbpRes::U32(sdf(
                        bs,
                        src_buf,
                        src_stride,
                        get_buf_from_fullmv(p0, &raw const fmv),
                        (*p0).stride,
                    ))
                }
                VbpOp::SetMiMv0(mv) => {
                    (**(*xd).mi).mv[0].as_mv = mv;
                    VbpRes::Unit
                }
                VbpOp::SelectRef(ch) => {
                    let rf = core_impl::select_ref_mi(&mut **(*xd).mi, ch);
                    setup_pre(
                        if rf as i32 == GOLDEN_FRAME {
                            yv12_g
                        } else {
                            yv12_alt
                        },
                        rf,
                        false,
                    );
                    VbpRes::Unit
                }
                VbpOp::FinalizePred(zm, sc, bs) => {
                    if !zm {
                        let mi = *(*xd).mi;
                        if !sc {
                            set_ref_ptrs(cm, xd, (*mi).ref_frame[0], (*mi).ref_frame[1]);
                        } else {
                            (*xd).block_ref_scale_factors = [&raw const sf_no_scale; 2];
                        }
                        av1_enc_build_inter_predictor(
                            cm,
                            xd,
                            mi_row,
                            mi_col,
                            ptr::null(),
                            bs,
                            AOM_PLANE_Y,
                            params.num_planes - 1,
                        );
                        dst_buf.set((*xd).plane[0].dst.buf);
                        dst_stride.set((*xd).plane[0].dst.stride);
                    } else {
                        dst_buf.set((*xd).plane[0].pre[0].buf);
                        dst_stride.set((*xd).plane[0].pre[0].stride);
                    }
                    VbpRes::Bool(!dst_buf.get().is_null())
                }
                VbpOp::ChromaSad(plane, bs, opt_rf, use_dst) => {
                    let p = plane as usize;
                    let (sb, ss) = ((*x).plane[p].src.buf, (*x).plane[p].src.stride);
                    let setup_rf = opt_rf.or_else(|| {
                        (!use_dst && (**(*xd).mi).ref_frame[0] as i32 != LAST_FRAME)
                            .then_some(LAST_FRAME as MV_REFERENCE_FRAME)
                    });
                    let d = if let Some(rf) = setup_rf {
                        let yv = &*get_ref_frame_yv12_buf(cm, rf);
                        let rp = if plane == 1 {
                            yv.c2rust_unnamed_4.c2rust_unnamed.u_buffer
                        } else {
                            yv.c2rust_unnamed_4.c2rust_unnamed.v_buffer
                        };
                        let mut d: buf_2d = core::mem::zeroed();
                        setup_pred_plane(
                            &raw mut d,
                            (**(*xd).mi).bsize,
                            rp,
                            yv.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                            yv.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                            yv.c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                            params.xd_mi_row,
                            params.xd_mi_col,
                            get_ref_scale_factors_const(cm, rf),
                            params.chroma_ss_x[p - 1],
                            params.chroma_ss_y[p - 1],
                        );
                        d
                    } else if use_dst {
                        (*xd).plane[p].dst
                    } else {
                        (*xd).plane[p].pre[0]
                    };
                    VbpRes::U32(sdf(bs, sb, ss, d.buf, d.stride))
                }
                VbpOp::AllocVt => {
                    // Preserve upstream allocation point and OOM fault-injection behavior.
                    vt = aom_malloc(size_of::<VP128x128>()) as *mut VP128x128;
                    if vt.is_null() {
                        let err_info = (*xd).error_info;
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                err_info,
                                AOM_CODEC_MEM_ERROR,
                                c"Failed to allocate vt at %s:%d".as_ptr(),
                                c"upstream/aom/av1/encoder/var_based_part.c".as_ptr(),
                                1761,
                            );
                        } else {
                            aom_internal_error(
                                err_info,
                                AOM_CODEC_MEM_ERROR,
                                c"Failed to allocate vt".as_ptr(),
                            );
                        }
                    }
                    VbpRes::Unit
                }
                VbpOp::SetBsize(r, c, bs) => {
                    if params.mi_cols > c && params.mi_rows > r {
                        let mp = &raw mut (*cm).mi_params;
                        let mi_ptr = (*mp).mi_alloc.offset(get_alloc_mi_idx(mp, r, c) as isize);
                        (*mp)
                            .mi_grid_base
                            .offset(get_mi_grid_idx(mp, r, c) as isize)
                            .write(mi_ptr);
                        (*mi_ptr).bsize = bs;
                    }
                    VbpRes::Unit
                }
                VbpOp::TopBsize => VbpRes::Bsize((**(*xd).mi).bsize),
                VbpOp::MiBsize(r, c) => VbpRes::OptBsize(
                    (c < params.mi_cols && r < params.mi_rows)
                        .then(|| {
                            let p = *(*cm)
                                .mi_params
                                .mi_grid_base
                                .offset(((*cm).mi_params.mi_stride * r + c) as isize);
                            (!p.is_null()).then(|| (*p).bsize)
                        })
                        .flatten(),
                ),
            }
        },
        |rows, cols, hbd, f| {
            let view = |buf: *const u8, st: i32| -> core_impl::PlaneView<'_> {
                let s = st as usize;
                if hbd {
                    let base = CONVERT_TO_SHORTPTR(buf).cast_const();
                    core_impl::PlaneView::U16(core::array::from_fn(|r| {
                        if r < rows && cols > 0 {
                            core::slice::from_raw_parts(base.add(r * s), cols)
                        } else {
                            &[]
                        }
                    }))
                } else {
                    core_impl::PlaneView::U8(core::array::from_fn(|r| {
                        if r < rows && cols > 0 {
                            core::slice::from_raw_parts(buf.add(r * s), cols)
                        } else {
                            &[]
                        }
                    }))
                }
            };
            let (db, ds) = (dst_buf.get(), dst_stride.get());
            let src_v = view(src_buf, src_stride);
            let dst_v = (!db.is_null()).then(|| view(db, ds));
            f(&src_v, dst_v.as_ref());
        },
    );
    if !vt.is_null() {
        aom_free(vt.cast());
    }
    core_impl::apply_sb_outputs(&mut *x, &sb_out);
    ret
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variance_node_rollup_and_low_temp_var_indices() {
        let s = [
            core_impl::make_vpartvar(100, 10, 0),
            core_impl::make_vpartvar(400, 20, 0),
            core_impl::make_vpartvar(900, 30, 0),
            core_impl::make_vpartvar(1600, 40, 0),
        ];
        let mut node = core_impl::fill_variance_node(s);
        assert_eq!(node.none.sum_square_error, 3000);
        assert_eq!(node.none.sum_error, 100);
        assert_eq!(node.none.log2_count, 2);
        // (256 * (3000 - (10000 >> 2))) >> 2 = (256 * 500) >> 2 = 32000
        assert_eq!(core_impl::compute_variance(&mut node.none), 32000);

        let mut vlow = [0u8; 105];
        vlow[0] = 7;
        vlow[9] = 3;
        vlow[41] = 9;
        unsafe {
            assert_eq!(
                av1_get_force_skip_low_temp_var_small_sb(
                    vlow.as_ptr(),
                    0,
                    0,
                    BLOCK_64X64 as BLOCK_SIZE
                ),
                7
            );
            assert_eq!(
                av1_get_force_skip_low_temp_var_small_sb(
                    vlow.as_ptr(),
                    0,
                    0,
                    BLOCK_16X16 as BLOCK_SIZE
                ),
                3
            );
            assert_eq!(
                av1_get_force_skip_low_temp_var(vlow.as_ptr(), 0, 0, BLOCK_16X16 as BLOCK_SIZE),
                9
            );
        }
    }

    #[test]
    fn vbp_thresholds_keyframe_and_inter() {
        let mut thresholds = [0i64; 5];
        let kf = core_impl::VbpThresholdInputs {
            is_key_frame: true,
            ac_q: 20,
            current_qindex: 100,
            threshold_left_shift: 8,
            width: 640,
            height: 360,
            force_large_partition_blocks_intra: 1,
            mode: ALLINTRA as MODE,
            content: AOM_CONTENT_DEFAULT as aom_tune_content,
            speed: 8,
            noise_estimate_enabled: false,
            noise_level: kLow,
            frame_number: 0,
            prefer_large_partition_blocks: 0,
            non_reference_frame: 0,
            frame_source_sad: 0,
            high_motion_content_screen_rtc: 0,
            var_part_based_on_qidx: 0,
            disable_8x8_part_based_on_qidx: 0,
            svc_temporal_layer_id: 0,
            svc_number_temporal_layers: 1,
            avg_source_sad: 0,
            blk_sad: 0,
            content_lowsumdiff: 0,
            source_sad_nonrd: 0,
            source_sad_rd: 0,
            is_segment_id_boosted: false,
            lighting_change: 0,
        };
        core_impl::compute_vbp_thresholds(&kf, &mut thresholds);
        // base = 120 * 20 = 2400; shift_steps = 8 - 7 = 1 -> 4800
        assert_eq!(thresholds[0], 4800);
        assert_eq!(thresholds[1], 4800);
        assert_eq!(thresholds[2], 1600);
        assert_eq!(thresholds[3], 2400);
        assert_eq!(thresholds[4], 19200);
    }

    #[test]
    fn per_row_luma_view_disjoint_across_concurrent_tiles_miri() {
        use std::sync::Barrier;

        #[derive(Clone, Copy)]
        struct SendPtr<T>(*mut T);
        impl<T> SendPtr<T> {
            fn ptr(self) -> *mut T {
                self.0
            }
        }
        // SAFETY: test threads access strictly disjoint column ranges `[0..64)` vs `[64..128)`.
        unsafe impl<T> Send for SendPtr<T> {}
        unsafe impl<T> Sync for SendPtr<T> {}

        const ROWS: usize = 64;
        const COLS: usize = 64;
        const STRIDE: usize = 128;

        // 8-bit backing buffer shared between two adjacent tile columns.
        let mut buf8 = vec![0u8; ROWS * STRIDE];
        for r in 0..ROWS {
            for c in 0..COLS {
                buf8[r * STRIDE + c] = 40;
            }
        }
        let ptr8 = SendPtr(buf8.as_mut_ptr());
        let barrier8 = Barrier::new(2);
        std::thread::scope(|s| {
            let b = &barrier8;
            s.spawn(move || {
                b.wait();
                let base = ptr8.ptr();
                for iter in 0..4u8 {
                    for r in 0..ROWS {
                        for c in COLS..STRIDE {
                            // SAFETY: tile 1 exclusively owns columns `[64..128)` on every row.
                            unsafe {
                                base.add(r * STRIDE + c).write(100u8.wrapping_add(iter));
                            }
                        }
                    }
                }
            });
            b.wait();
            let base = ptr8.ptr();
            // SAFETY: tile 0 exclusively reads columns `[0..64)` per row; rows never span
            // into tile 1's `[64..128)` region.
            let view8 = core_impl::PlaneView::U8(core::array::from_fn(|r| {
                if r < ROWS {
                    unsafe { core::slice::from_raw_parts(base.add(r * STRIDE).cast_const(), COLS) }
                } else {
                    &[]
                }
            }));
            for y in (0..ROWS as i32).step_by(16) {
                for x in (0..COLS as i32).step_by(16) {
                    assert_eq!(view8.avg_8x8_quad(x, y), [40; 4]);
                    assert_eq!(view8.avg_4x4(x, y), 40);
                }
            }
        });

        // 16-bit (HBD) backing buffer shared between two adjacent tile columns.
        let mut buf16 = vec![0u16; ROWS * STRIDE];
        for r in 0..ROWS {
            for c in 0..COLS {
                buf16[r * STRIDE + c] = 300;
            }
        }
        let ptr16 = SendPtr(buf16.as_mut_ptr());
        let barrier16 = Barrier::new(2);
        std::thread::scope(|s| {
            let b = &barrier16;
            s.spawn(move || {
                b.wait();
                let base = ptr16.ptr();
                for iter in 0..4u16 {
                    for r in 0..ROWS {
                        for c in COLS..STRIDE {
                            // SAFETY: tile 1 exclusively owns columns `[64..128)` on every row.
                            unsafe {
                                base.add(r * STRIDE + c).write(700u16.wrapping_add(iter));
                            }
                        }
                    }
                }
            });
            b.wait();
            let base = ptr16.ptr();
            // SAFETY: tile 0 exclusively reads columns `[0..64)` per row; rows never span
            // into tile 1's `[64..128)` region.
            let view16 = core_impl::PlaneView::U16(core::array::from_fn(|r| {
                if r < ROWS {
                    unsafe { core::slice::from_raw_parts(base.add(r * STRIDE).cast_const(), COLS) }
                } else {
                    &[]
                }
            }));
            for y in (0..ROWS as i32).step_by(16) {
                for x in (0..COLS as i32).step_by(16) {
                    assert_eq!(view16.avg_8x8_quad(x, y), [300; 4]);
                    assert_eq!(view16.avg_4x4(x, y), 300);
                }
            }
        });
    }
}
