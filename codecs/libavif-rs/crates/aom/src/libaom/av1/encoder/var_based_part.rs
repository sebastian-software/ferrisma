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

use core::mem::size_of;
use core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_dsp::avg::{
    aom_avg_4x4_c, aom_avg_8x8_c, aom_avg_8x8_quad_c, aom_highbd_avg_4x4_c, aom_highbd_avg_8x8_c,
};
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::av1::common::av1_common_int::{
    av1_num_planes, frame_is_intra_only, get_alloc_mi_idx, get_mi_grid_idx, get_ref_scale_factors,
    get_ref_scale_factors_const,
};
use crate::av1::common::blockd::{get_plane_block_size, is_cur_buf_hbd};
use crate::av1::common::filter::av1_broadcast_interp_filter;
use crate::av1::common::mv::{
    clamp_mv, get_fullmv_from_mv, get_mv_from_fullmv, kZeroFullMv, kZeroMv,
};
use crate::av1::common::quant_common::{av1_ac_quant_QTX, av1_get_qindex};
use crate::av1::common::reconinter::{av1_setup_pre_planes, setup_pred_plane};
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::encoder::aq_cyclicrefresh::cyclic_refresh_segment_id_boosted;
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
use crate::platform::c_assert;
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
    use crate::av1::common::blockd::{get_partition_subsize, get_plane_block_size};
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_wide,
    };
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

    pub(super) fn set_low_temp_var_flag<F: Fn(i32, i32) -> Option<BLOCK_SIZE>>(
        variance_low: &mut [u8; 105],
        top_bsize: BLOCK_SIZE,
        tree: &VarTree,
        thresholds: &[i64; 5],
        is_small_sb: bool,
        mi_row: i32,
        mi_col: i32,
        get_mi_bsize: F,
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
// `common.seq_params`, and `vbp_info`.
pub unsafe extern "C-unwind" fn av1_set_variance_partition_thresholds(
    cpi: *mut AV1_COMP,
    qindex: i32,
    content_lowsumdiff: i32,
) {
    if (&raw const (*cpi).sf.part_sf.partition_search_type).read() as i32
        != VAR_BASED_PARTITION as i32
    {
        return;
    }
    let cm = &raw mut (*cpi).common;
    let ppi = (&raw const (*cpi).ppi).read();
    let seq_params = (&raw const (*cm).seq_params).read();
    let is_key_frame = frame_is_intra_only(cm) != 0;
    let ac_q = av1_ac_quant_QTX(qindex, 0, (&raw const (*seq_params).bit_depth).read()) as i32;
    let noise_enabled = (&raw const (*cpi).noise_estimate.enabled).read() != 0;
    let width = (&raw const (*cm).width).read();
    let height = (&raw const (*cm).height).read();
    let frame_number = (&raw const (*cm).current_frame.frame_number).read();
    let noise_level = if !is_key_frame
        && noise_enabled
        && content_lowsumdiff != 0
        && width * height > RESOLUTION_480P
        && frame_number > 60
    {
        av1_noise_estimate_extract_level(&raw mut (*cpi).noise_estimate)
    } else {
        kLow
    };
    let inputs = core_impl::VbpThresholdInputs {
        is_key_frame,
        ac_q,
        current_qindex: (&raw const (*cm).quant_params.base_qindex).read(),
        threshold_left_shift: (&raw const (*cpi).sf.rt_sf.var_part_split_threshold_shift).read(),
        width,
        height,
        force_large_partition_blocks_intra: (&raw const (*cpi)
            .sf
            .rt_sf
            .force_large_partition_blocks_intra)
            .read(),
        mode: (&raw const (*cpi).oxcf.mode).read(),
        content: (&raw const (*cpi).oxcf.tune_cfg.content).read(),
        speed: (&raw const (*cpi).oxcf.speed).read(),
        noise_estimate_enabled: noise_enabled,
        noise_level,
        frame_number,
        prefer_large_partition_blocks: (&raw const (*cpi).sf.rt_sf.prefer_large_partition_blocks)
            .read(),
        non_reference_frame: (&raw const (*ppi).rtc_ref.non_reference_frame).read(),
        frame_source_sad: (&raw const (*cpi).rc.frame_source_sad).read(),
        high_motion_content_screen_rtc: (&raw const (*cpi).rc.high_motion_content_screen_rtc)
            .read(),
        var_part_based_on_qidx: (&raw const (*cpi).sf.rt_sf.var_part_based_on_qidx).read(),
        disable_8x8_part_based_on_qidx: (&raw const (*cpi)
            .sf
            .part_sf
            .disable_8x8_part_based_on_qidx)
            .read(),
        svc_temporal_layer_id: (&raw const (*cpi).svc.temporal_layer_id).read(),
        svc_number_temporal_layers: (&raw const (*cpi).svc.number_temporal_layers).read(),
        avg_source_sad: (&raw const (*cpi).rc.avg_source_sad).read(),
        blk_sad: 0,
        content_lowsumdiff,
        source_sad_nonrd: 0,
        source_sad_rd: 0,
        is_segment_id_boosted: false,
        lighting_change: 0,
    };
    let mut thresholds = (&raw const (*cpi).vbp_info.thresholds).read();
    core_impl::compute_vbp_thresholds(&inputs, &mut thresholds);
    (&raw mut (*cpi).vbp_info.thresholds).write(thresholds);
    (&raw mut (*cpi).vbp_info.threshold_minmax).write((15 + (qindex >> 3)) as i64);
}

// SAFETY: caller guarantees `cpi`, `tile`, `td`, and `x` point to valid structures for the
// current superblock at `(mi_row, mi_col)`, with `xd->error_info` carrying an active jump
// buffer and valid frame/reference/MI buffers matching `cm->seq_params->sb_size`.
pub unsafe extern "C-unwind" fn av1_choose_var_based_partitioning(
    cpi: *mut AV1_COMP,
    tile: *const TileInfo,
    _td: *mut ThreadData,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let cm = &raw mut (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let ppi = (&raw const (*cpi).ppi).read();
    let seq_params = (&raw const (*cm).seq_params).read();
    let width = (&raw const (*cm).width).read();
    let height = (&raw const (*cm).height).read();
    let sb_size = (&raw const (*seq_params).sb_size).read();
    let mib_size = (&raw const (*seq_params).mib_size).read();
    let bit_depth = (&raw const (*seq_params).bit_depth).read();

    let mut sf_no_scale = scale_factors {
        x_scale_fp: 0,
        y_scale_fp: 0,
        x_step_q4: 0,
        y_step_q4: 0,
    };
    av1_setup_scale_factors_for_frame(&raw mut sf_no_scale, width, height, width, height);

    let is_intra_only = frame_is_intra_only(cm) != 0;
    let use_svc = (&raw const (*ppi).use_svc).read();
    let tl_id = (&raw const (*cpi).svc.temporal_layer_id).read();
    let mut is_key_frame = is_intra_only
        || (use_svc != 0 && {
            let lc = (&raw const (*cpi).svc.layer_context).read();
            (&raw const (*lc.offset(tl_id as isize)).is_key_frame).read() != 0
        });
    c_assert!(
        sb_size as i32 == BLOCK_64X64 as i32 || sb_size as i32 == BLOCK_128X128 as i32,
        c"cm->seq_params->sb_size == BLOCK_64X64 || cm->seq_params->sb_size == BLOCK_128X128",
        c"upstream/aom/av1/encoder/var_based_part.c",
        1638,
        c"av1_choose_var_based_partitioning"
    );
    let is_small_sb = sb_size as i32 == BLOCK_64X64 as i32;
    let num_64x64_blocks = if is_small_sb { 1usize } else { 4usize };
    let bsize = if is_small_sb {
        BLOCK_64X64 as BLOCK_SIZE
    } else {
        BLOCK_128X128 as BLOCK_SIZE
    };

    if (&raw const (*cpi).sf.rt_sf.skip_encoding_non_reference_slide_change).read() != 0
        && (&raw const (*cpi).rc.high_source_sad).read() != 0
        && (&raw const (*ppi).rtc_ref.non_reference_frame).read() != 0
    {
        let grid_idx = get_mi_grid_idx(&raw mut (*cm).mi_params, mi_row, mi_col);
        let mi = (&raw const (*cm).mi_params.mi_grid_base)
            .read()
            .offset(grid_idx as isize);
        av1_set_fixed_partitioning(cpi, tile, mi, mi_row, mi_col, bsize);
        (&raw mut (*x).force_zeromv_skip_for_sb).write(1);
        return 0;
    }

    let mut thresholds = (&raw const (*cpi).vbp_info.thresholds).read();
    let mbmi0 = (*xd).mi.read();
    let segment_id = (*mbmi0).segment_id() as i32;
    let mi_rows = (&raw const (*cm).mi_params.mi_rows).read();
    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let mut blk_sad = 0u64;
    let sad_blk_ptr = (&raw const (*cpi).src_sad_blk_64x64).read();
    let sl_id = (&raw const (*cpi).svc.spatial_layer_id).read();
    let num_sl = (&raw const (*cpi).svc.number_spatial_layers).read();
    if !sad_blk_ptr.is_null() && sl_id == num_sl - 1 {
        let sb_size_by_mb = if sb_size as i32 == BLOCK_128X128 as i32 {
            mib_size >> 1
        } else {
            mib_size
        };
        let sb_cols = (mi_cols + sb_size_by_mb - 1) / sb_size_by_mb;
        let sbi_col = mi_col / sb_size_by_mb;
        let sbi_row = mi_row / sb_size_by_mb;
        blk_sad = sad_blk_ptr
            .offset((sbi_col + sbi_row * sb_cols) as isize)
            .read();
    }

    let is_segment_id_boosted = (&raw const (*cpi).oxcf.q_cfg.aq_mode).read() as i32
        == CYCLIC_REFRESH_AQ as i32
        && (&raw const (*cm).seg.enabled).read() != 0
        && cyclic_refresh_segment_id_boosted(segment_id) != 0;
    let base_qindex = (&raw const (*cm).quant_params.base_qindex).read();
    let sb_qindex = clamp(
        if (&raw const (*cm).delta_q_info.delta_q_present_flag).read() != 0 {
            base_qindex + (&raw const (*x).delta_qindex).read()
        } else {
            base_qindex
        },
        0,
        QINDEX_RANGE - 1,
    );
    let qindex = if is_segment_id_boosted || (&raw const (*cpi).roi.delta_qp_enabled).read() != 0 {
        av1_get_qindex(&raw const (*cm).seg, segment_id, sb_qindex)
    } else {
        sb_qindex
    };
    let low_sumdiff = (&raw const (*x).content_state_sb.low_sumdiff).read();
    let source_sad_nonrd = (&raw const (*x).content_state_sb.source_sad_nonrd).read();
    let source_sad_rd = (&raw const (*x).content_state_sb.source_sad_rd).read();
    let lighting_change = (&raw const (*x).content_state_sb.lighting_change).read();
    let noise_enabled = (&raw const (*cpi).noise_estimate.enabled).read() != 0;
    let frame_number = (&raw const (*cm).current_frame.frame_number).read();
    let thresh_noise_level = if !is_intra_only
        && noise_enabled
        && low_sumdiff != 0
        && width * height > RESOLUTION_480P
        && frame_number > 60
    {
        av1_noise_estimate_extract_level(&raw mut (*cpi).noise_estimate)
    } else {
        kLow
    };
    let thresh_inputs = core_impl::VbpThresholdInputs {
        is_key_frame: is_intra_only,
        ac_q: av1_ac_quant_QTX(qindex, 0, bit_depth) as i32,
        current_qindex: base_qindex,
        threshold_left_shift: (&raw const (*cpi).sf.rt_sf.var_part_split_threshold_shift).read(),
        width,
        height,
        force_large_partition_blocks_intra: (&raw const (*cpi)
            .sf
            .rt_sf
            .force_large_partition_blocks_intra)
            .read(),
        mode: (&raw const (*cpi).oxcf.mode).read(),
        content: (&raw const (*cpi).oxcf.tune_cfg.content).read(),
        speed: (&raw const (*cpi).oxcf.speed).read(),
        noise_estimate_enabled: noise_enabled,
        noise_level: thresh_noise_level,
        frame_number,
        prefer_large_partition_blocks: (&raw const (*cpi).sf.rt_sf.prefer_large_partition_blocks)
            .read(),
        non_reference_frame: (&raw const (*ppi).rtc_ref.non_reference_frame).read(),
        frame_source_sad: (&raw const (*cpi).rc.frame_source_sad).read(),
        high_motion_content_screen_rtc: (&raw const (*cpi).rc.high_motion_content_screen_rtc)
            .read(),
        var_part_based_on_qidx: (&raw const (*cpi).sf.rt_sf.var_part_based_on_qidx).read(),
        disable_8x8_part_based_on_qidx: (&raw const (*cpi)
            .sf
            .part_sf
            .disable_8x8_part_based_on_qidx)
            .read(),
        svc_temporal_layer_id: tl_id,
        svc_number_temporal_layers: (&raw const (*cpi).svc.number_temporal_layers).read(),
        avg_source_sad: (&raw const (*cpi).rc.avg_source_sad).read(),
        blk_sad,
        content_lowsumdiff: low_sumdiff,
        source_sad_nonrd: source_sad_nonrd as i32,
        source_sad_rd: source_sad_rd as i32,
        is_segment_id_boosted,
        lighting_change,
    };
    core_impl::compute_vbp_thresholds(&thresh_inputs, &mut thresholds);

    let src_buf = (&raw const (*x).plane[AOM_PLANE_Y as usize].src.buf).read();
    let src_stride = (&raw const (*x).plane[AOM_PLANE_Y as usize].src.stride).read();
    ptr::write_bytes(&raw mut (*x).part_search_info.variance_low, 0, 1);

    let mut scaled_ref_last = false;
    if !is_intra_only {
        let ref_0 = get_ref_frame_yv12_buf(cm, LAST_FRAME as MV_REFERENCE_FRAME);
        if ref_0.is_null() {
            is_key_frame = true;
        } else if (&raw const (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height).read()
            != height
            || (&raw const (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width).read() != width
        {
            scaled_ref_last = true;
            if av1_get_scaled_ref_frame(cpi, LAST_FRAME as i32).is_null() {
                is_key_frame = true;
            }
        }
    }

    (&raw mut (*x).source_variance).write(u32::MAX);
    if (&raw const (*cpi).sf.rt_sf.use_nonrd_pick_mode).read() != 0
        && source_sad_nonrd as u32 > kLowSad as u32
    {
        let sv = av1_get_perpixel_variance_facade(
            cpi,
            xd,
            &raw const (*x).plane[0].src,
            sb_size,
            AOM_PLANE_Y,
        );
        (&raw mut (*x).source_variance).write(sv);
    }

    let mut y_sad = u32::MAX;
    let mut y_sad_g = u32::MAX;
    let mut y_sad_alt = u32::MAX;
    let mut y_sad_last = u32::MAX;
    let mut ref_frame_partition = LAST_FRAME as MV_REFERENCE_FRAME;
    let mut is_zero_motion = true;
    let (dst_buf, dst_stride) = if !is_key_frame {
        // Inline setup_planes logic with narrow unsafe surface.
        let num_planes = av1_num_planes(cm);
        let mi = (*xd).mi.read();
        let yv12 = if scaled_ref_last {
            av1_get_scaled_ref_frame(cpi, LAST_FRAME as i32) as *const YV12_BUFFER_CONFIG
        } else {
            get_ref_frame_yv12_buf(cm, LAST_FRAME as MV_REFERENCE_FRAME)
        };
        c_assert!(
            !yv12.is_null(),
            c"yv12 != NULL",
            c"upstream/aom/av1/encoder/var_based_part.c",
            1405,
            c"setup_planes"
        );
        let ref_frame_flags = (&raw const (*cpi).ref_frame_flags).read();
        let has_lower_q = (&raw const (*cpi).svc.has_lower_quality_layer).read();
        let use_last_ref = (ref_frame_flags & AOM_LAST_FLAG as i32) != 0 || num_sl > 1;
        let use_golden_ref = (ref_frame_flags & AOM_GOLD_FLAG as i32) != 0;
        let use_alt_ref = (&raw const (*ppi).rtc_ref.set_ref_frame_config).read() != 0
            || (&raw const (*cpi).sf.rt_sf.use_nonrd_altref_frame).read() != 0
            || ((&raw const (*cpi).sf.rt_sf.use_comp_ref_nonrd).read() != 0
                && (&raw const (*cpi).sf.rt_sf.ref_frame_comp_nonrd[2]).read() == 1);
        let sdf_bsize = (&raw const (*ppi).fn_ptr[bsize as usize].sdf)
            .read()
            .expect("non-null function pointer");

        let mut yv12_g: *const YV12_BUFFER_CONFIG = ptr::null();
        if (num_sl == 1 || has_lower_q != 0)
            && use_golden_ref
            && (source_sad_nonrd as u32 != kZeroSad as u32 || !use_last_ref)
        {
            let mut scaled_g = false;
            yv12_g = get_ref_frame_yv12_buf(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME);
            if !yv12_g.is_null()
                && ((&raw const (*yv12_g).c2rust_unnamed_2.c2rust_unnamed.y_crop_height).read()
                    != height
                    || (&raw const (*yv12_g).c2rust_unnamed_1.c2rust_unnamed.y_crop_width).read()
                        != width)
            {
                yv12_g = av1_get_scaled_ref_frame(cpi, GOLDEN_FRAME as i32);
                scaled_g = true;
            }
            if !yv12_g.is_null() && (yv12_g != yv12 || !use_last_ref) {
                av1_setup_pre_planes(
                    xd,
                    0,
                    yv12_g,
                    mi_row,
                    mi_col,
                    if scaled_g {
                        ptr::null_mut()
                    } else {
                        get_ref_scale_factors(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME)
                    },
                    num_planes,
                );
                y_sad_g = sdf_bsize(
                    src_buf,
                    src_stride,
                    (&raw const (*xd).plane[AOM_PLANE_Y as usize].pre[0].buf).read(),
                    (&raw const (*xd).plane[AOM_PLANE_Y as usize].pre[0].stride).read(),
                );
            }
        }

        let mut yv12_alt: *const YV12_BUFFER_CONFIG = ptr::null();
        if (num_sl == 1 || has_lower_q != 0)
            && use_alt_ref
            && (ref_frame_flags & AOM_ALT_FLAG as i32) != 0
            && (source_sad_nonrd as u32 != kZeroSad as u32 || !use_last_ref)
        {
            let mut scaled_alt = false;
            yv12_alt = get_ref_frame_yv12_buf(cm, ALTREF_FRAME as MV_REFERENCE_FRAME);
            if !yv12_alt.is_null()
                && ((&raw const (*yv12_alt).c2rust_unnamed_2.c2rust_unnamed.y_crop_height).read()
                    != height
                    || (&raw const (*yv12_alt).c2rust_unnamed_1.c2rust_unnamed.y_crop_width).read()
                        != width)
            {
                yv12_alt = av1_get_scaled_ref_frame(cpi, ALTREF_FRAME as i32);
                scaled_alt = true;
            }
            if !yv12_alt.is_null() && (yv12_alt != yv12 || !use_last_ref) {
                av1_setup_pre_planes(
                    xd,
                    0,
                    yv12_alt,
                    mi_row,
                    mi_col,
                    if scaled_alt {
                        ptr::null_mut()
                    } else {
                        get_ref_scale_factors(cm, ALTREF_FRAME as MV_REFERENCE_FRAME)
                    },
                    num_planes,
                );
                y_sad_alt = sdf_bsize(
                    src_buf,
                    src_stride,
                    (&raw const (*xd).plane[AOM_PLANE_Y as usize].pre[0].buf).read(),
                    (&raw const (*xd).plane[AOM_PLANE_Y as usize].pre[0].stride).read(),
                );
            }
        }

        if use_last_ref {
            av1_setup_pre_planes(
                xd,
                0,
                yv12,
                mi_row,
                mi_col,
                if scaled_ref_last {
                    ptr::null_mut()
                } else {
                    get_ref_scale_factors(cm, LAST_FRAME as MV_REFERENCE_FRAME)
                },
                num_planes,
            );
            (&raw mut (*mi).ref_frame[0]).write(LAST_FRAME as MV_REFERENCE_FRAME);
            (&raw mut (*mi).ref_frame[1]).write(NONE_FRAME as MV_REFERENCE_FRAME);
            (&raw mut (*mi).bsize).write(sb_size);
            (&raw mut (*mi).mv[0].as_int).write(0);
            (&raw mut (*mi).interp_filters).write(av1_broadcast_interp_filter(BILINEAR));

            let mut est_motion =
                (&raw const (*cpi).sf.rt_sf.estimate_motion_for_var_based_partition).read();
            if est_motion > 2 && source_sad_nonrd as i32 > kMedSad as i32 {
                est_motion = 2;
            }
            if (est_motion == 1 || est_motion == 2)
                && (&raw const (*xd).mb_to_right_edge).read() >= 0
                && (&raw const (*xd).mb_to_bottom_edge).read() >= 0
                && (&raw const (*x).source_variance).read() > 100
                && source_sad_nonrd as i32 > kLowSad as i32
            {
                let (large_search, col_sw, row_sw) = core_impl::int_pro_me_search_sizes(
                    (&raw const (*cpi).oxcf.tune_cfg.content).read(),
                    source_sad_nonrd as i32,
                    width,
                    height,
                    (&raw const (*cpi).rc.high_motion_content_screen_rtc).read(),
                    sb_size,
                );
                let mut y_sad_zero = 0u32;
                y_sad = av1_int_pro_motion_estimation(
                    cpi,
                    x,
                    sb_size,
                    mi_row,
                    mi_col,
                    &raw const kZeroMv,
                    &raw mut y_sad_zero,
                    col_sw,
                    row_sw,
                    1,
                    i32::from(large_search),
                );
                if large_search {
                    let thresh_sad = if sb_size as i32 == BLOCK_128X128 as i32 {
                        50000u32
                    } else {
                        20000u32
                    };
                    if y_sad < (y_sad_zero >> 1) && y_sad < thresh_sad {
                        (&raw mut (*x).sb_me_partition).write(1);
                        let mv0_int = (&raw const (*mi).mv[0].as_int).read();
                        (&raw mut (*x).sb_me_mv.as_int).write(mv0_int);
                        if tl_id == 0 {
                            let mv0 = (&raw const (*mi).mv[0].as_mv).read();
                            if (mv0.col as i32).wrapping_abs() > 16 && mv0.row == 0 {
                                let c = (&raw const (*x).sb_col_scroll).read();
                                (&raw mut (*x).sb_col_scroll).write(c + 1);
                            } else if (mv0.row as i32).wrapping_abs() > 16 && mv0.col == 0 {
                                let r = (&raw const (*x).sb_row_scroll).read();
                                (&raw mut (*x).sb_row_scroll).write(r + 1);
                            }
                        }
                    } else {
                        (&raw mut (*x).sb_me_partition).write(0);
                        y_sad = y_sad_zero;
                        (&raw mut (*mi).mv[0].as_int).write(0);
                    }
                }
            }
            if y_sad == u32::MAX {
                y_sad = sdf_bsize(
                    src_buf,
                    src_stride,
                    (&raw const (*xd).plane[AOM_PLANE_Y as usize].pre[0].buf).read(),
                    (&raw const (*xd).plane[AOM_PLANE_Y as usize].pre[0].stride).read(),
                );
            }
            let up_avail = (&raw const (*xd).up_available).read();
            let left_avail = (&raw const (*xd).left_available).read();
            if est_motion >= 2
                && (up_avail || left_avail)
                && !(est_motion > 2 && source_sad_nonrd as i32 > kMedSad as i32)
            {
                let mut above_y_sad = u32::MAX;
                let mut left_y_sad = u32::MAX;
                let mut above_mv = kZeroFullMv;
                let mut left_mv = kZeroFullMv;
                let mut subpel_mv_limits = SubpelMvLimits {
                    col_min: 0,
                    col_max: 0,
                    row_min: 0,
                    row_max: 0,
                };
                let dummy_mv = MV { row: 0, col: 0 };
                av1_set_subpel_mv_search_range(
                    &raw mut subpel_mv_limits,
                    &raw const (*x).mv_limits,
                    &raw const dummy_mv,
                );
                let best_mv = get_fullmv_from_mv(&raw const (*mi).mv[0].as_mv);
                let multi = if est_motion > 2 && source_sad_nonrd as i32 > kLowSad as i32 {
                    7u32
                } else {
                    8u32
                };
                let pre0 = &raw const (*xd).plane[0].pre[0];
                let pre0_stride = (&raw const (*pre0).stride).read();
                if up_avail {
                    let above_mbmi = (&raw const (*xd).above_mbmi).read();
                    if (&raw const (*above_mbmi).mode).read() as i32 >= INTRA_MODE_END as i32
                        && (&raw const (*above_mbmi).ref_frame[0]).read() as i32
                            == LAST_FRAME as i32
                    {
                        let mut temp = (&raw const (*above_mbmi).mv[0].as_mv).read();
                        clamp_mv(&raw mut temp, &raw const subpel_mv_limits);
                        above_mv = get_fullmv_from_mv(&raw const temp);
                        if core_impl::mv_distance(best_mv, above_mv) > 0 {
                            let ref_buf = get_buf_from_fullmv(pre0, &raw const above_mv);
                            above_y_sad = sdf_bsize(src_buf, src_stride, ref_buf, pre0_stride);
                        }
                    }
                }
                if left_avail {
                    let left_mbmi = (&raw const (*xd).left_mbmi).read();
                    if (&raw const (*left_mbmi).mode).read() as i32 >= INTRA_MODE_END as i32
                        && (&raw const (*left_mbmi).ref_frame[0]).read() as i32 == LAST_FRAME as i32
                    {
                        let mut temp = (&raw const (*left_mbmi).mv[0].as_mv).read();
                        clamp_mv(&raw mut temp, &raw const subpel_mv_limits);
                        left_mv = get_fullmv_from_mv(&raw const temp);
                        if core_impl::mv_distance(best_mv, left_mv) > 0
                            && core_impl::mv_distance(above_mv, left_mv) > 0
                        {
                            let ref_buf = get_buf_from_fullmv(pre0, &raw const left_mv);
                            left_y_sad = sdf_bsize(src_buf, src_stride, ref_buf, pre0_stride);
                        }
                    }
                }
                if above_y_sad < (multi.wrapping_mul(y_sad) >> 3) && above_y_sad < left_y_sad {
                    y_sad = above_y_sad;
                    let mut mv = get_mv_from_fullmv(&raw const above_mv);
                    clamp_mv(&raw mut mv, &raw const subpel_mv_limits);
                    (&raw mut (*mi).mv[0].as_mv).write(mv);
                }
                if left_y_sad < (multi.wrapping_mul(y_sad) >> 3) && left_y_sad < above_y_sad {
                    y_sad = left_y_sad;
                    let mut mv = get_mv_from_fullmv(&raw const left_mv);
                    clamp_mv(&raw mut mv, &raw const subpel_mv_limits);
                    (&raw mut (*mi).mv[0].as_mv).write(mv);
                }
            }
            y_sad_last = y_sad;
        }

        match core_impl::choose_partition_ref(sl_id, has_lower_q, y_sad, y_sad_g, y_sad_alt) {
            core_impl::PartitionRefChoice::Golden => {
                av1_setup_pre_planes(
                    xd,
                    0,
                    yv12_g,
                    mi_row,
                    mi_col,
                    get_ref_scale_factors(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME),
                    num_planes,
                );
                (&raw mut (*mi).ref_frame[0]).write(GOLDEN_FRAME as MV_REFERENCE_FRAME);
                (&raw mut (*mi).mv[0].as_int).write(0);
                y_sad = y_sad_g;
                ref_frame_partition = GOLDEN_FRAME as MV_REFERENCE_FRAME;
                (&raw mut (*x).nonrd_prune_ref_frame_search).write(0);
                (&raw mut (*x).sb_me_partition).write(0);
            }
            core_impl::PartitionRefChoice::Altref => {
                av1_setup_pre_planes(
                    xd,
                    0,
                    yv12_alt,
                    mi_row,
                    mi_col,
                    get_ref_scale_factors(cm, ALTREF_FRAME as MV_REFERENCE_FRAME),
                    num_planes,
                );
                (&raw mut (*mi).ref_frame[0]).write(ALTREF_FRAME as MV_REFERENCE_FRAME);
                (&raw mut (*mi).mv[0].as_int).write(0);
                y_sad = y_sad_alt;
                ref_frame_partition = ALTREF_FRAME as MV_REFERENCE_FRAME;
                (&raw mut (*x).nonrd_prune_ref_frame_search).write(0);
                (&raw mut (*x).sb_me_partition).write(0);
            }
            core_impl::PartitionRefChoice::Last => {
                ref_frame_partition = LAST_FRAME as MV_REFERENCE_FRAME;
                let prune_rf = (&raw const (*cpi).sf.rt_sf.nonrd_prune_ref_frame_search).read();
                (&raw mut (*x).nonrd_prune_ref_frame_search).write(prune_rf);
            }
        }

        if (&raw const (*mi).mv[0].as_int).read() != 0 {
            if !scaled_ref_last {
                set_ref_ptrs(
                    cm,
                    xd,
                    (&raw const (*mi).ref_frame[0]).read(),
                    (&raw const (*mi).ref_frame[1]).read(),
                );
            } else {
                (&raw mut (*xd).block_ref_scale_factors[0]).write(&raw const sf_no_scale);
                (&raw mut (*xd).block_ref_scale_factors[1]).write(&raw const sf_no_scale);
            }
            av1_enc_build_inter_predictor(
                cm,
                xd,
                mi_row,
                mi_col,
                ptr::null(),
                sb_size,
                AOM_PLANE_Y,
                num_planes - 1,
            );
            is_zero_motion = false;
            (
                (&raw const (*xd).plane[AOM_PLANE_Y as usize].dst.buf).read() as *const u8,
                (&raw const (*xd).plane[AOM_PLANE_Y as usize].dst.stride).read(),
            )
        } else {
            (
                (&raw const (*xd).plane[AOM_PLANE_Y as usize].pre[0].buf).read() as *const u8,
                (&raw const (*xd).plane[AOM_PLANE_Y as usize].pre[0].stride).read(),
            )
        }
    } else {
        (ptr::null(), 0)
    };

    // chroma_check
    let mut uv_sad = [0u32; 2];
    if !is_key_frame && !(&raw const (*cpi).oxcf.tool_cfg.enable_monochrome).read() {
        let (shift_upper, shift_lower, fac_uv) = core_impl::chroma_check_params(
            (&raw const (*cpi).oxcf.tune_cfg.content).read(),
            width,
            height,
            (&raw const (*cpi).rc.high_source_sad).read(),
            (&raw const (*cpi).rc.percent_blocks_with_motion).read(),
            (&raw const (*cpi).rc.frame_source_sad).read(),
            source_sad_nonrd as i32,
            (&raw const (*x).source_variance).read(),
        );
        let mi = (*xd).mi.read();
        let mi_ref0 = (&raw const (*mi).ref_frame[0]).read();
        let mi_bsize = (&raw const (*mi).bsize).read();
        let xd_mi_row = (&raw const (*xd).mi_row).read();
        let xd_mi_col = (&raw const (*xd).mi_col).read();
        let yv12 = get_ref_frame_yv12_buf(cm, LAST_FRAME as MV_REFERENCE_FRAME);
        let yv12_g = get_ref_frame_yv12_buf(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME);
        let yv12_alt = get_ref_frame_yv12_buf(cm, ALTREF_FRAME as MV_REFERENCE_FRAME);
        let sf = get_ref_scale_factors_const(cm, LAST_FRAME as MV_REFERENCE_FRAME);
        let sf_g = get_ref_scale_factors_const(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME);
        let sf_alt = get_ref_scale_factors_const(cm, ALTREF_FRAME as MV_REFERENCE_FRAME);
        let mut dst = buf_2d {
            buf: ptr::null_mut(),
            buf0: ptr::null_mut(),
            width: 0,
            height: 0,
            stride: 0,
        };
        let mut uv_sad_g = 0u32;
        let mut uv_sad_alt = 0u32;
        for plane in AOM_PLANE_U..MAX_MB_PLANE {
            let p_idx = plane as usize;
            let c_idx = (plane - 1) as usize;
            let p_src_buf = (&raw const (*x).plane[p_idx].src.buf).read();
            let p_src_stride = (&raw const (*x).plane[p_idx].src.stride).read();
            let ss_x = (&raw const (*xd).plane[p_idx].subsampling_x).read();
            let ss_y = (&raw const (*xd).plane[p_idx].subsampling_y).read();
            let bs = get_plane_block_size(bsize, ss_x, ss_y);
            if bs as i32 != BLOCK_INVALID as i32 {
                let sdf = (&raw const (*ppi).fn_ptr[bs as usize].sdf)
                    .read()
                    .expect("non-null function pointer");
                if is_zero_motion {
                    if mi_ref0 as i32 == LAST_FRAME as i32 {
                        uv_sad[c_idx] = sdf(
                            p_src_buf,
                            p_src_stride,
                            (&raw const (*xd).plane[p_idx].pre[0].buf).read(),
                            (&raw const (*xd).plane[p_idx].pre[0].stride).read(),
                        );
                    } else {
                        let ref_plane = if plane == 1 {
                            (&raw const (*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer).read()
                        } else {
                            (&raw const (*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer).read()
                        };
                        setup_pred_plane(
                            &raw mut dst,
                            mi_bsize,
                            ref_plane,
                            (&raw const (*yv12).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width)
                                .read(),
                            (&raw const (*yv12).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height)
                                .read(),
                            (&raw const (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride).read(),
                            xd_mi_row,
                            xd_mi_col,
                            sf,
                            ss_x,
                            ss_y,
                        );
                        uv_sad[c_idx] = sdf(p_src_buf, p_src_stride, dst.buf, dst.stride);
                    }
                } else {
                    uv_sad[c_idx] = sdf(
                        p_src_buf,
                        p_src_stride,
                        (&raw const (*xd).plane[p_idx].dst.buf).read(),
                        (&raw const (*xd).plane[p_idx].dst.stride).read(),
                    );
                }
                if y_sad_g != u32::MAX {
                    let ref_plane = if plane == 1 {
                        (&raw const (*yv12_g).c2rust_unnamed_4.c2rust_unnamed.u_buffer).read()
                    } else {
                        (&raw const (*yv12_g).c2rust_unnamed_4.c2rust_unnamed.v_buffer).read()
                    };
                    setup_pred_plane(
                        &raw mut dst,
                        mi_bsize,
                        ref_plane,
                        (&raw const (*yv12_g).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width).read(),
                        (&raw const (*yv12_g).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height)
                            .read(),
                        (&raw const (*yv12_g).c2rust_unnamed_3.c2rust_unnamed.uv_stride).read(),
                        xd_mi_row,
                        xd_mi_col,
                        sf_g,
                        ss_x,
                        ss_y,
                    );
                    uv_sad_g = sdf(p_src_buf, p_src_stride, dst.buf, dst.stride);
                }
                if y_sad_alt != u32::MAX {
                    let ref_plane = if plane == 1 {
                        (&raw const (*yv12_alt).c2rust_unnamed_4.c2rust_unnamed.u_buffer).read()
                    } else {
                        (&raw const (*yv12_alt).c2rust_unnamed_4.c2rust_unnamed.v_buffer).read()
                    };
                    setup_pred_plane(
                        &raw mut dst,
                        mi_bsize,
                        ref_plane,
                        (&raw const (*yv12_alt).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width)
                            .read(),
                        (&raw const (*yv12_alt).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height)
                            .read(),
                        (&raw const (*yv12_alt).c2rust_unnamed_3.c2rust_unnamed.uv_stride).read(),
                        xd_mi_row,
                        xd_mi_col,
                        sf_alt,
                        ss_x,
                        ss_y,
                    );
                    uv_sad_alt = sdf(p_src_buf, p_src_stride, dst.buf, dst.stride);
                }
            }
            (&raw mut (*x).color_sensitivity_sb[c_idx]).write(
                core_impl::classify_color_sensitivity(
                    uv_sad[c_idx],
                    y_sad_last,
                    shift_upper,
                    shift_lower,
                ),
            );
            (&raw mut (*x).color_sensitivity_sb_g[c_idx])
                .write(u8::from(uv_sad_g > y_sad_g.wrapping_div(fac_uv)));
            (&raw mut (*x).color_sensitivity_sb_alt[c_idx])
                .write(u8::from(uv_sad_alt > y_sad_alt.wrapping_div(fac_uv)));
        }
    }

    (&raw mut (*x).force_zeromv_skip_for_sb).write(0);
    let err_info = (&raw const (*xd).error_info).read();
    c_assert!(
        (&raw const (*err_info).setjmp).read() != 0,
        c"(xd->error_info)->setjmp",
        c"upstream/aom/av1/encoder/var_based_part.c",
        1761,
        c"av1_choose_var_based_partitioning"
    );
    // Preserve upstream allocation point and OOM fault-injection behavior.
    let vt = aom_malloc(size_of::<VP128x128>()) as *mut VP128x128;
    if vt.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                err_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate vt at %s:%d\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8
                    as *const core::ffi::c_char,
                1761,
            );
        } else {
            aom_internal_error(
                err_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate vt\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }

    let tile_mi_col_end = (&raw const (*tile).mi_col_end).read();
    let tile_mi_row_end = (&raw const (*tile).mi_row_end).read();
    let part_early_exit_zeromv = (&raw const (*cpi).sf.rt_sf.part_early_exit_zeromv).read();
    if !is_key_frame
        && part_early_exit_zeromv != 0
        && (&raw const (*cpi).rc.frames_since_key).read() > 30
        && segment_id == CR_SEGMENT_ID_BASE
        && ref_frame_partition as i32 == LAST_FRAME as i32
        && (&raw const (*(*xd).mi.read()).mv[0].as_int).read() == 0
    {
        match core_impl::decide_force_zeromv_skip(
            (&raw const (*cpi).sf.rt_sf.set_zeromv_skip_based_on_source_sad).read(),
            source_sad_nonrd,
            (&raw const (*cpi).sf.rt_sf.increase_source_sad_thresh).read(),
            part_early_exit_zeromv,
            sb_size,
            tile_mi_col_end,
            tile_mi_row_end,
            mi_row,
            mi_col,
            y_sad,
            uv_sad,
            (&raw const (*cpi).zeromv_skip_thresh_exit_part[bsize as usize]).read(),
        ) {
            core_impl::ZeromvSkipDecision::EarlyExit => {
                if mi_cols > mi_col && mi_rows > mi_row {
                    let mi_params = &raw mut (*cm).mi_params;
                    let grid_idx = get_mi_grid_idx(mi_params, mi_row, mi_col);
                    let alloc_idx = get_alloc_mi_idx(mi_params, mi_row, mi_col);
                    let mi_ptr = (&raw const (*mi_params).mi_alloc)
                        .read()
                        .offset(alloc_idx as isize);
                    (&raw const (*mi_params).mi_grid_base)
                        .read()
                        .offset(grid_idx as isize)
                        .write(mi_ptr);
                    (&raw mut (*mi_ptr).bsize).write(bsize);
                }
                (&raw mut (*x).force_zeromv_skip_for_sb).write(1);
                aom_free(vt.cast());
                return 0;
            }
            core_impl::ZeromvSkipDecision::MarkMode2 => {
                (&raw mut (*x).force_zeromv_skip_for_sb).write(2);
            }
            core_impl::ZeromvSkipDecision::None => {}
        }
    }

    let noise_level = if noise_enabled {
        av1_noise_estimate_extract_level(&raw mut (*cpi).noise_estimate)
    } else {
        kLow
    };

    // Build safe variance tree leaves.
    let mut tree = core_impl::VarTree::new();
    let mut force_split = [PART_EVAL_ALL as PART_EVAL_STATUS; 85];
    let mut avg_16x16 = [[0i32; 4]; 4];
    let mut maxvar_16x16 = [[0i32; 4]; 4];
    let mut minvar_16x16 = [[0i32; 4]; 4];

    c_assert!(
        !is_key_frame || dst_buf.is_null(),
        c"IMPLIES(is_key_frame, dst_buf == NULL)",
        c"upstream/aom/av1/encoder/var_based_part.c",
        1120,
        c"fill_variance_tree_leaves"
    );
    let mut pixels_wide = if is_small_sb { 64 } else { 128 };
    let mut pixels_high = if is_small_sb { 64 } else { 128 };
    let mb_right = (&raw const (*xd).mb_to_right_edge).read();
    let mb_bottom = (&raw const (*xd).mb_to_bottom_edge).read();
    if mb_right < 0 {
        pixels_wide += mb_right >> 3;
    }
    if mb_bottom < 0 {
        pixels_high += mb_bottom >> 3;
    }
    let border_offset_4x4 = if !is_key_frame && (&raw const (*cpi).sf.rt_sf.use_rtc_tf).read() != 0
    {
        4
    } else {
        0
    };
    let cur_buf_flags = (&raw const (*(&raw const (*xd).cur_buf).read()).flags).read();
    let is_hbd = is_cur_buf_hbd(xd) != 0;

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
                    let use_highbd_4x4 = (cur_buf_flags & YV12_FLAG_HIGHBITDEPTH) != 0;
                    for lvl3_idx in 0..4 {
                        let x8_idx = x16_idx + (((lvl3_idx as i32) & 0x1) << 3);
                        let y8_idx = y16_idx + (((lvl3_idx as i32) >> 0x1) << 3);
                        let mut leaves4 = [core_impl::make_vpartvar(0, 0, 0); 4];
                        for idx in 0..4 {
                            let x4_idx = x8_idx + (((idx as i32) & 0x1) << 2);
                            let y4_idx = y8_idx + (((idx as i32) >> 0x1) << 2);
                            if x4_idx < pixels_wide - border_offset_4x4
                                && y4_idx < pixels_high - border_offset_4x4
                            {
                                let ptr = src_buf.offset((y4_idx * src_stride + x4_idx) as isize);
                                let src_avg = if use_highbd_4x4 {
                                    aom_highbd_avg_4x4_c(ptr, src_stride) as i32
                                } else {
                                    aom_avg_4x4_c(ptr, src_stride) as i32
                                };
                                let sum = src_avg - 128;
                                leaves4[idx] = core_impl::make_vpartvar((sum * sum) as u32, sum, 0);
                            }
                        }
                        sub64.b8_none[lvl1_idx][lvl2_idx][lvl3_idx] =
                            core_impl::fill_variance_node(leaves4).none;
                    }
                } else {
                    let mut leaves8 = [core_impl::make_vpartvar(0, 0, 0); 4];
                    if is_hbd {
                        for idx in 0..4 {
                            let x8_idx = x16_idx + (((idx as i32) & 0x1) << 3);
                            let y8_idx = y16_idx + (((idx as i32) >> 0x1) << 3);
                            if x8_idx < pixels_wide && y8_idx < pixels_high {
                                let s_avg = aom_highbd_avg_8x8_c(
                                    src_buf.offset((y8_idx * src_stride + x8_idx) as isize),
                                    src_stride,
                                ) as i32;
                                let d_avg = aom_highbd_avg_8x8_c(
                                    dst_buf.offset((y8_idx * dst_stride + x8_idx) as isize),
                                    dst_stride,
                                ) as i32;
                                let sum = s_avg - d_avg;
                                leaves8[idx] = core_impl::make_vpartvar((sum * sum) as u32, sum, 0);
                            }
                        }
                    } else if core_impl::all_blks_inside(x16_idx, y16_idx, pixels_wide, pixels_high)
                    {
                        let mut src_avg = [0i32; 4];
                        let mut dst_avg = [0i32; 4];
                        aom_avg_8x8_quad_c(
                            src_buf,
                            src_stride,
                            x16_idx,
                            y16_idx,
                            src_avg.as_mut_ptr(),
                        );
                        aom_avg_8x8_quad_c(
                            dst_buf,
                            dst_stride,
                            x16_idx,
                            y16_idx,
                            dst_avg.as_mut_ptr(),
                        );
                        for idx in 0..4 {
                            let sum = src_avg[idx] - dst_avg[idx];
                            leaves8[idx] = core_impl::make_vpartvar((sum * sum) as u32, sum, 0);
                        }
                    } else {
                        for idx in 0..4 {
                            let x8_idx = x16_idx + (((idx as i32) & 0x1) << 3);
                            let y8_idx = y16_idx + (((idx as i32) >> 0x1) << 3);
                            if x8_idx < pixels_wide && y8_idx < pixels_high {
                                let s_avg = aom_avg_8x8_c(
                                    src_buf.offset((y8_idx * src_stride + x8_idx) as isize),
                                    src_stride,
                                ) as i32;
                                let d_avg = aom_avg_8x8_c(
                                    dst_buf.offset((y8_idx * dst_stride + x8_idx) as isize),
                                    dst_stride,
                                ) as i32;
                                let sum = s_avg - d_avg;
                                leaves8[idx] = core_impl::make_vpartvar((sum * sum) as u32, sum, 0);
                            }
                        }
                    }
                    sub64.b8_none[lvl1_idx][lvl2_idx] = leaves8;
                    sub64.b16[lvl1_idx][lvl2_idx] = core_impl::fill_variance_node(leaves8);
                    let val_none_var =
                        core_impl::compute_variance(&mut sub64.b16[lvl1_idx][lvl2_idx].none);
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

    let mut frame_sad_thresh = 20000u64;
    if (&raw const (*cpi).svc.number_temporal_layers).read() > 2 && tl_id == 0 {
        frame_sad_thresh <<= 1;
    }
    let agg_inputs = core_impl::AggregateInputs {
        is_key_frame,
        is_small_sb,
        num_64x64_blocks,
        vbp_prune_16x16: (&raw const (*cpi)
            .sf
            .rt_sf
            .vbp_prune_16x16_split_using_min_max_sub_blk_var)
            .read(),
        is_360p_or_smaller: width * height <= RESOLUTION_360P,
        frame_sad_thresh,
        prefer_large_partition_blocks: (&raw const (*cpi).sf.rt_sf.prefer_large_partition_blocks)
            .read(),
        source_sad_nonrd,
        frame_source_sad: (&raw const (*cpi).rc.frame_source_sad).read(),
        check_noise_lvl: noise_level as u32 >= kMedium as u32
            || use_svc != 0
            || (&raw const (*cpi).sf.rt_sf.prefer_large_partition_blocks).read() != 0,
    };
    let vt_ctx = core_impl::VtPartContext {
        sb_size,
        tile_mi_col_end,
        tile_mi_row_end,
        mi_cols,
        mi_rows,
        is_intra_only,
        u_subsampling_x: (&raw const (*xd).plane[AOM_PLANE_U as usize].subsampling_x).read(),
        u_subsampling_y: (&raw const (*xd).plane[AOM_PLANE_U as usize].subsampling_y).read(),
    };
    let mi_params = &raw mut (*cm).mi_params;
    let mut set_bsize = |r: i32, c: i32, bs: BLOCK_SIZE| {
        if mi_cols > c && mi_rows > r {
            let grid_idx = get_mi_grid_idx(mi_params, r, c);
            let alloc_idx = get_alloc_mi_idx(mi_params, r, c);
            let mi_ptr = (&raw const (*mi_params).mi_alloc)
                .read()
                .offset(alloc_idx as isize);
            (&raw const (*mi_params).mi_grid_base)
                .read()
                .offset(grid_idx as isize)
                .write(mi_ptr);
            (&raw mut (*mi_ptr).bsize).write(bs);
        }
    };
    core_impl::aggregate_and_partition(
        &mut tree,
        &mut force_split,
        &avg_16x16,
        &maxvar_16x16,
        &minvar_16x16,
        &thresholds,
        &agg_inputs,
        &vt_ctx,
        mi_row,
        mi_col,
        &mut set_bsize,
    );

    if (&raw const (*cpi).sf.rt_sf.short_circuit_low_temp_var).read() != 0
        && ref_frame_partition as i32 == LAST_FRAME as i32
    {
        let top_bsize = (&raw const (*(*xd).mi.read()).bsize).read();
        let mi_stride = (&raw const (*mi_params).mi_stride).read();
        let mi_grid_base = (&raw const (*mi_params).mi_grid_base).read();
        let var_low = &mut *(&raw mut (*x).part_search_info.variance_low);
        core_impl::set_low_temp_var_flag(
            var_low,
            top_bsize,
            &tree,
            &thresholds,
            is_small_sb,
            mi_row,
            mi_col,
            |r, c| {
                if c >= mi_cols || r >= mi_rows {
                    return None;
                }
                let p = mi_grid_base.offset((mi_stride * r + c) as isize).read();
                if p.is_null() {
                    None
                } else {
                    Some((&raw const (*p).bsize).read())
                }
            },
        );
    }

    aom_free(vt.cast());
    0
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
}
