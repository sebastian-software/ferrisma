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

// Ported from upstream/aom/av1/encoder/temporal_filter.c.

use ::core::ffi::c_void;
use ::core::mem::MaybeUninit;
use ::core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::odintrin::OD_DIVU_SMALL_CONSTS;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::{aom_free_frame_buffer, aom_realloc_frame_buffer};
use crate::aom_scale::generic::yv12extend::aom_extend_frame_borders_c;
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::blockd::{av1_setup_block_planes, is_cur_buf_hbd};
use crate::av1::common::common_data::{block_size_high, block_size_wide};
use crate::av1::common::convolve::get_conv_params;
use crate::av1::common::filter::av1_broadcast_interp_filter;
use crate::av1::common::mv::{get_mv_from_fullmv, kZeroMv};
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::reconinter::av1_init_inter_params;
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::encoder::encodeframe::av1_setup_src_planes;
use crate::av1::encoder::encoder::cond_cost_list;
use crate::av1::encoder::ethread::av1_tf_do_filtering_mt;
use crate::av1::encoder::gop_structure::av1_gop_check_forward_keyframe;
use crate::av1::encoder::intra_mode_search::av1_calc_normalized_variance;
use crate::av1::encoder::lookahead::{av1_lookahead_depth, av1_lookahead_peek};
use crate::av1::encoder::mcomp::{
    av1_full_pixel_search, av1_init_search_range, av1_is_subpelmv_in_range,
    av1_make_default_fullpel_ms_params, av1_make_default_subpel_ms_params, av1_set_mv_col_limits,
    av1_set_mv_row_limits,
};
use crate::av1::encoder::motion_search_facade::av1_get_search_site_config;
use crate::av1::encoder::pass2_strategy::av1_calc_arf_boost;
use crate::av1::encoder::ratectrl::av1_convert_qindex_to_q;
use crate::av1::encoder::reconinter_enc::av1_enc_build_one_inter_predictor;
use crate::av1::encoder::types::*;
use crate::platform::Aligned32;
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub union PredictionBuffer {
    pub __aom_align_buf16: [crate::platform::Align16; 0],
    pub buf16: [u16; 16384],
    pub __aom_align_buf8: [crate::platform::Align16; 0],
    pub buf8: [u8; 16384],
}

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::aom_dsp::mathutils::approx_exp;
    use crate::aom_ports::bitops::get_msb;
    use crate::av1::common::common_data::{
        av1_ss_size_lookup, block_size_high, block_size_wide, mi_size_high_log2, mi_size_wide_log2,
    };
    use crate::av1::common::mv::core::get_fullmv_from_mv;
    use crate::av1::common::mv::kZeroMv;
    use crate::av1::encoder::encoder::get_num_blocks;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    const SQRT_PI_BY_2: f64 = 1.25331413732;

    #[inline(always)]
    fn iroundpf(x: f32) -> i32 {
        debug_assert!((x as f64) >= 0.0);
        (x + 0.5_f32) as i32
    }

    #[inline]
    pub(super) fn tf_determine_block_partition(
        block_mv: MV,
        block_mse: i32,
        midblock_mvs: &[MV; 4],
        midblock_mses: &[i32; 4],
        subblock_mvs: &mut [MV; 16],
        subblock_mses: &mut [i32; 16],
    ) {
        for idx in 0..4 {
            let mut min_subblock_mse = i32::MAX;
            let mut max_subblock_mse = i32::MIN;
            let mut sum_subblock_mse = 0i64;
            let sub_idx = idx * 4;
            for &mse in &subblock_mses[sub_idx..sub_idx + 4] {
                sum_subblock_mse += i64::from(mse);
                min_subblock_mse = min_subblock_mse.min(mse);
                max_subblock_mse = max_subblock_mse.max(mse);
            }
            let mid_mse = midblock_mses[idx];
            if (i64::from(mid_mse * 15) <= sum_subblock_mse * 4
                && max_subblock_mse - min_subblock_mse < 48)
                || (i64::from(mid_mse * 14) <= sum_subblock_mse * 4
                    && max_subblock_mse - min_subblock_mse < 24)
            {
                subblock_mvs[sub_idx..sub_idx + 4].fill(midblock_mvs[idx]);
                subblock_mses[sub_idx..sub_idx + 4].fill(mid_mse);
            }
        }

        let mut min_subblock_mse = i32::MAX;
        let mut max_subblock_mse = i32::MIN;
        let mut sum_subblock_mse = 0i64;
        for &mse in subblock_mses.iter() {
            sum_subblock_mse += i64::from(mse);
            min_subblock_mse = min_subblock_mse.min(mse);
            max_subblock_mse = max_subblock_mse.max(mse);
        }
        if (i64::from(block_mse * 15) <= sum_subblock_mse
            && i64::from((max_subblock_mse - min_subblock_mse) * 16) < sum_subblock_mse * 3)
            || (i64::from(block_mse * 14) <= sum_subblock_mse
                && i64::from((max_subblock_mse - min_subblock_mse) * 8) < sum_subblock_mse)
        {
            subblock_mvs.fill(block_mv);
            subblock_mses.fill(block_mse);
        }
    }

    #[inline]
    pub(super) fn apply_temporal_filter_self_plane_u8(
        ref_buf: &[u8],
        frame_stride: usize,
        h: usize,
        w: usize,
        accum: &mut [u32],
        count: &mut [u16],
    ) {
        for i in 0..h {
            let src_row = &ref_buf[i * frame_stride..i * frame_stride + w];
            let acc_row = &mut accum[i * w..i * w + w];
            let cnt_row = &mut count[i * w..i * w + w];
            for j in 0..w {
                let pred_value = i32::from(src_row[j]);
                acc_row[j] = acc_row[j].wrapping_add((TF_WEIGHT_SCALE * pred_value) as u32);
                cnt_row[j] = (i32::from(cnt_row[j]) + TF_WEIGHT_SCALE) as u16;
            }
        }
    }

    #[inline]
    pub(super) fn apply_temporal_filter_self_plane_u16(
        ref_buf: &[u16],
        frame_stride: usize,
        h: usize,
        w: usize,
        accum: &mut [u32],
        count: &mut [u16],
    ) {
        for i in 0..h {
            let src_row = &ref_buf[i * frame_stride..i * frame_stride + w];
            let acc_row = &mut accum[i * w..i * w + w];
            let cnt_row = &mut count[i * w..i * w + w];
            for j in 0..w {
                let pred_value = i32::from(src_row[j]);
                acc_row[j] = acc_row[j].wrapping_add((TF_WEIGHT_SCALE * pred_value) as u32);
                cnt_row[j] = (i32::from(cnt_row[j]) + TF_WEIGHT_SCALE) as u16;
            }
        }
    }

    #[inline]
    pub(super) fn compute_decay_factors(
        num_planes: usize,
        noise_levels: &[f64],
        q_factor: i32,
        filter_strength: i32,
    ) -> [f64; 3] {
        let mut q_decay = ((q_factor as f64) / (TF_Q_DECAY_THRESHOLD as f64)).powf(2.0);
        q_decay = q_decay.clamp(1e-5, 1.0);
        if q_factor >= TF_QINDEX_CUTOFF {
            q_decay = 0.5 * ((q_factor as f64) / 64.0).powf(2.0);
        }
        let mut s_decay = ((filter_strength as f64) / (TF_STRENGTH_THRESHOLD as f64)).powf(2.0);
        s_decay = s_decay.clamp(1e-5, 1.0);

        let mut decay_factor = [0.0f64; 3];
        for plane in 0..num_planes {
            let n_decay = 0.5 + (2.0 * noise_levels[plane] + 5.0).ln();
            decay_factor[plane] = 1.0 / (n_decay * q_decay * s_decay);
        }
        decay_factor
    }

    #[inline]
    pub(super) fn compute_d_factors(subblock_mvs: &[MV; 16], min_frame_size: i32) -> [f64; 16] {
        let mut d_factor = [0.0f64; 16];
        let distance_threshold = ((min_frame_size as f64) * TF_SEARCH_DISTANCE_THRESHOLD).max(1.0);
        for (slot, mv) in d_factor.iter_mut().zip(subblock_mvs.iter()) {
            let distance = ((mv.row as f64).powf(2.0) + (mv.col as f64).powf(2.0)).sqrt();
            *slot = (distance / distance_threshold).max(1.0);
        }
        d_factor
    }

    #[inline]
    pub(super) fn compute_luma_sq_error_sum(
        square_diff: &[u32],
        luma_sse_sum: &mut [u32],
        block_height: usize,
        block_width: usize,
        ss_x_shift: usize,
        ss_y_shift: usize,
    ) {
        let ww = block_width << ss_x_shift;
        let step_y = 1usize << ss_y_shift;
        let step_x = 1usize << ss_x_shift;
        for i in 0..block_height {
            for j in 0..block_width {
                let mut sum = luma_sse_sum[i * block_width + j];
                for ii in 0..step_y {
                    let yy = (i << ss_y_shift) + ii;
                    for jj in 0..step_x {
                        let xx = (j << ss_x_shift) + jj;
                        sum = sum.wrapping_add(square_diff[yy * ww + xx]);
                    }
                }
                luma_sse_sum[i * block_width + j] = sum;
            }
        }
    }

    #[inline]
    pub(super) fn compute_square_diff_u8(
        ref_buf: &[u8],
        ref_stride: usize,
        tgt_buf: &[u8],
        height: usize,
        width: usize,
        square_diff: &mut [u32],
    ) {
        for i in 0..height {
            let r_row = &ref_buf[i * ref_stride..i * ref_stride + width];
            let t_row = &tgt_buf[i * width..i * width + width];
            let out_row = &mut square_diff[i * width..i * width + width];
            for j in 0..width {
                let diff = u32::from(r_row[j].abs_diff(t_row[j]));
                out_row[j] = diff.wrapping_mul(diff);
            }
        }
    }

    #[inline]
    pub(super) fn compute_square_diff_u16(
        ref_buf: &[u16],
        ref_stride: usize,
        tgt_buf: &[u16],
        height: usize,
        width: usize,
        square_diff: &mut [u32],
    ) {
        for i in 0..height {
            let r_row = &ref_buf[i * ref_stride..i * ref_stride + width];
            let t_row = &tgt_buf[i * width..i * width + width];
            let out_row = &mut square_diff[i * width..i * width + width];
            for j in 0..width {
                let diff = u32::from(r_row[j].abs_diff(t_row[j]));
                out_row[j] = diff.wrapping_mul(diff);
            }
        }
    }

    #[inline]
    pub(super) fn accumulate_temporal_filter_plane<F>(
        h: usize,
        w: usize,
        bd: i32,
        inv_num_ref_pixels: f64,
        decay_factor_plane: f64,
        tf_wgt_calc_lvl: i32,
        d_factor: &[f64; 16],
        subblock_mses: &[i32; 16],
        square_diff: &[u32],
        luma_sse_sum: &[u32],
        accum: &mut [u32],
        count: &mut [u16],
        mut get_pred: F,
    ) where
        F: FnMut(usize) -> i32,
    {
        const HALF_WINDOW: isize = (TF_WINDOW_LENGTH >> 1) as isize;
        let inv_factor =
            1.0 / (((TF_WINDOW_BLOCK_BALANCE_WEIGHT + 1) * TF_SEARCH_ERROR_NORM_WEIGHT) as f64);
        let weight_factor = (TF_WINDOW_BLOCK_BALANCE_WEIGHT as f64) * inv_factor;
        let h_isize = h as isize;
        let w_isize = w as isize;
        let half_h = h / 2;
        let half_w = w / 2;
        let quarter_h = h / 4;
        let quarter_w = w / 4;

        let mut pred_idx = 0usize;
        for i in 0..h {
            let y32 = i / half_h;
            let y16 = (i % half_h) / quarter_h;
            for j in 0..w {
                let mut sum_square_diff = 0u64;
                for wi in -HALF_WINDOW..HALF_WINDOW + 1 {
                    let y = (i as isize + wi).clamp(0, h_isize - 1) as usize;
                    let row_base = y * w;
                    for wj in -HALF_WINDOW..HALF_WINDOW + 1 {
                        let x = (j as isize + wj).clamp(0, w_isize - 1) as usize;
                        sum_square_diff =
                            sum_square_diff.wrapping_add(u64::from(square_diff[row_base + x]));
                    }
                }
                sum_square_diff = sum_square_diff.wrapping_add(u64::from(luma_sse_sum[pred_idx]));
                if bd > 8 {
                    sum_square_diff >>= (bd - 8) * 2;
                }
                let window_error = (sum_square_diff as f64) * inv_num_ref_pixels;
                let x32 = j / half_w;
                let x16 = (j % half_w) / quarter_w;
                let subblock_idx = (y32 * 2 + x32) * 4 + (y16 * 2 + x16);
                let block_error = subblock_mses[subblock_idx] as f64;
                let combined_error = weight_factor * window_error + block_error * inv_factor;
                let scaled_error =
                    (combined_error * d_factor[subblock_idx] * decay_factor_plane).min(7.0);
                let weight = if tf_wgt_calc_lvl == 0 {
                    ((-scaled_error).exp() * (TF_WEIGHT_SCALE as f64)) as i32
                } else {
                    let fweight = approx_exp(-(scaled_error as f32)) * (TF_WEIGHT_SCALE as f32);
                    iroundpf(fweight)
                };
                let pred_value = get_pred(pred_idx);
                accum[pred_idx] = accum[pred_idx].wrapping_add((weight * pred_value) as u32);
                count[pred_idx] = (i32::from(count[pred_idx]) + weight) as u16;
                pred_idx += 1;
            }
        }
    }

    #[inline(always)]
    fn od_divu_norm(acc: u32, cnt: u16, divu_consts: &[[u32; 2]]) -> u32 {
        let rounding = u32::from(cnt >> 1);
        let cnt_i = i32::from(cnt);
        let num = acc.wrapping_add(rounding);
        if cnt_i < OD_DIVU_DMAX {
            let entry = divu_consts[(cnt_i - 1) as usize];
            let hi = (u64::from(entry[0])
                .wrapping_mul(u64::from(num))
                .wrapping_add(u64::from(entry[1]))
                >> 32) as u32;
            hi >> (1 + get_msb(u32::from(cnt)) - 1)
        } else {
            num.wrapping_div(u32::from(cnt))
        }
    }

    #[inline]
    pub(super) fn normalize_filtered_row_u8(
        accum_row: &[u32],
        count_row: &[u16],
        dst_row: &mut [MaybeUninit<u8>],
        divu_consts: &[[u32; 2]],
    ) {
        for ((&acc, &cnt), dst) in accum_row.iter().zip(count_row).zip(dst_row.iter_mut()) {
            dst.write(od_divu_norm(acc, cnt, divu_consts) as u8);
        }
    }

    #[inline]
    pub(super) fn normalize_filtered_row_u16(
        accum_row: &[u32],
        count_row: &[u16],
        dst_row: &mut [MaybeUninit<u16>],
        divu_consts: &[[u32; 2]],
    ) {
        for ((&acc, &cnt), dst) in accum_row.iter().zip(count_row).zip(dst_row.iter_mut()) {
            dst.write(od_divu_norm(acc, cnt, divu_consts) as u16);
        }
    }

    #[inline]
    pub(super) fn estimate_noise_from_single_plane_u8(
        src: &[u8],
        height: usize,
        width: usize,
        stride: usize,
        edge_thresh: i32,
    ) -> f64 {
        let mut accum = 0i64;
        let mut count = 0i32;
        for i in 1..height - 1 {
            let r0 = &src[(i - 1) * stride..(i - 1) * stride + width];
            let r1 = &src[i * stride..i * stride + width];
            let r2 = &src[(i + 1) * stride..(i + 1) * stride + width];
            for j in 1..width - 1 {
                let m00 = i32::from(r0[j - 1]);
                let m01 = i32::from(r0[j]);
                let m02 = i32::from(r0[j + 1]);
                let m10 = i32::from(r1[j - 1]);
                let m11 = i32::from(r1[j]);
                let m12 = i32::from(r1[j + 1]);
                let m20 = i32::from(r2[j - 1]);
                let m21 = i32::from(r2[j]);
                let m22 = i32::from(r2[j + 1]);

                let gx = (m00 - m02) + (m20 - m22) + 2 * (m10 - m12);
                let gy = (m00 - m20) + (m02 - m22) + 2 * (m01 - m21);
                let ga = gx.abs() + gy.abs();
                if ga < edge_thresh {
                    let v = 4 * m11 - 2 * (m01 + m21 + m10 + m12) + (m00 + m02 + m20 + m22);
                    accum += i64::from(v.abs());
                    count += 1;
                }
            }
        }
        if count < 16 {
            -1.0
        } else {
            (accum as f64) / ((6 * count) as f64) * SQRT_PI_BY_2
        }
    }

    #[inline]
    pub(super) fn estimate_noise_from_single_plane_u16(
        src: &[u16],
        height: usize,
        width: usize,
        stride: usize,
        bit_depth: i32,
        edge_thresh: i32,
    ) -> f64 {
        let shift = bit_depth - 8;
        let round = (1i32 << shift) >> 1;
        let mut accum = 0i64;
        let mut count = 0i32;
        for i in 1..height - 1 {
            let r0 = &src[(i - 1) * stride..(i - 1) * stride + width];
            let r1 = &src[i * stride..i * stride + width];
            let r2 = &src[(i + 1) * stride..(i + 1) * stride + width];
            for j in 1..width - 1 {
                let m00 = i32::from(r0[j - 1]);
                let m01 = i32::from(r0[j]);
                let m02 = i32::from(r0[j + 1]);
                let m10 = i32::from(r1[j - 1]);
                let m11 = i32::from(r1[j]);
                let m12 = i32::from(r1[j + 1]);
                let m20 = i32::from(r2[j - 1]);
                let m21 = i32::from(r2[j]);
                let m22 = i32::from(r2[j + 1]);

                let gx = (m00 - m02) + (m20 - m22) + 2 * (m10 - m12);
                let gy = (m00 - m20) + (m02 - m22) + 2 * (m01 - m21);
                let ga = (gx.abs() + gy.abs() + round) >> shift;
                if ga < edge_thresh {
                    let v = 4 * m11 - 2 * (m01 + m21 + m10 + m12) + (m00 + m02 + m20 + m22);
                    accum += i64::from((v.abs() + round) >> shift);
                    count += 1;
                }
            }
        }
        if count < 16 {
            -1.0
        } else {
            (accum as f64) / ((6 * count) as f64) * SQRT_PI_BY_2
        }
    }

    #[inline]
    pub(super) fn compute_adjust_num(
        num_frames: i32,
        update_type: FRAME_UPDATE_TYPE,
        q: i32,
        adjust_num_frames_for_arf_filtering: i32,
        frames_since_key: i32,
        y_noise_level: f64,
    ) -> i32 {
        if num_frames == 1 || (u32::from(update_type) == KF_UPDATE && q <= 10) {
            return 0;
        }
        if adjust_num_frames_for_arf_filtering > 0
            && u32::from(update_type) != KF_UPDATE
            && frames_since_key > 0
        {
            const TABLE: [[u8; 3]; 2] = [[6, 4, 2], [4, 2, 0]];
            let row = &TABLE[(adjust_num_frames_for_arf_filtering - 1) as usize];
            if y_noise_level < 0.5 {
                i32::from(row[0])
            } else if y_noise_level < 1.0 {
                i32::from(row[1])
            } else {
                i32::from(row[2])
            }
        } else {
            6
        }
    }

    #[inline]
    pub(super) fn compute_filter_window_counts(
        mut num_frames: i32,
        frame_type: FRAME_TYPE,
        update_type: FRAME_UPDATE_TYPE,
        is_forward_keyframe: bool,
        max_before: i32,
        max_after: i32,
        gfu_boost: i32,
        accu_coeff0: f64,
        accu_coeff1: f64,
    ) -> (i32, i32) {
        if u32::from(frame_type) == KEY_FRAME {
            let want_before = if is_forward_keyframe {
                num_frames / 2
            } else {
                0
            };
            let num_before = want_before.min(max_before);
            let num_after = (num_frames - 1).min(max_after);
            return (num_before, num_after);
        }

        num_frames = num_frames.min(gfu_boost / 150);
        num_frames += i32::from((num_frames & 1) == 0);
        if u32::from(update_type) == INTNL_ARF_UPDATE {
            num_frames = num_frames.min(3);
        }

        if max_after.min(max_before) >= num_frames / 2 {
            (num_frames / 2, num_frames / 2)
        } else {
            let (mut num_before, mut num_after) = if max_after < num_frames / 2 {
                ((num_frames - 1 - max_after).min(max_before), max_after)
            } else {
                (max_before, (num_frames - 1 - max_before).min(max_after))
            };
            if max_after > 0 && max_before > 0 {
                if num_after < num_before {
                    let insym = (0.4 / (1.0 - accu_coeff1).max(0.01)) as i32;
                    num_before = num_before.min(num_after + insym);
                } else {
                    let insym = (0.4 / (1.0 - accu_coeff0).max(0.01)) as i32;
                    num_after = num_after.min(num_before + insym);
                }
            }
            (num_before, num_after)
        }
    }

    #[inline]
    pub(super) fn check_show_filtered_frame(
        frame_height: i32,
        frame_width: i32,
        frame_diff: FRAME_DIFF,
        ac_q_step: i32,
    ) -> i32 {
        let block_height = i32::from(block_size_high[BLOCK_64X64 as usize]);
        let block_width = i32::from(block_size_wide[BLOCK_64X64 as usize]);
        let mb_rows = get_num_blocks(frame_height, block_height);
        let mb_cols = get_num_blocks(frame_width, block_width);
        let num_mbs = (mb_rows * mb_cols).max(1);
        let mean = (frame_diff.sum as f32) / (num_mbs as f32);
        let std = (((frame_diff.sse as f32) / (num_mbs as f32) - mean * mean) as f64).sqrt() as f32;
        let threshold = 0.7_f32 * (ac_q_step as f32) * (ac_q_step as f32);
        i32::from(mean < threshold && (std as f64) < (mean as f64) * 1.2)
    }

    #[inline]
    pub(super) fn is_temporal_filter_on(arnr_max_frames: i32, lag_in_frames: i32) -> i32 {
        i32::from(arnr_max_frames > 0 && lag_in_frames > 1)
    }

    pub(super) enum PlaneSamples<'a> {
        U8(&'a [u8], &'a [u8]),
        U16(&'a [u16], &'a [u16]),
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_temporal_filter_core(
        block_size: BLOCK_SIZE,
        mb_row: i32,
        mb_col: i32,
        num_planes: usize,
        bd: i32,
        ss_x: [i32; 3],
        ss_y: [i32; 3],
        frame_strides: [usize; 2],
        min_frame_size: i32,
        noise_levels: &[f64],
        subblock_mvs: &[MV; 16],
        subblock_mses: &[i32; 16],
        q_factor: i32,
        filter_strength: i32,
        tf_wgt_calc_lvl: i32,
        mut with_plane: impl FnMut(
            usize,
            usize,
            usize,
            usize,
            usize,
            &mut dyn FnMut(PlaneSamples<'_>, &mut [u32], &mut [u16]),
        ),
    ) -> bool {
        let mb_height = i32::from(block_size_high[block_size as usize]);
        let mb_width = i32::from(block_size_wide[block_size as usize]);
        let mb_pels = (mb_height * mb_width) as usize;
        let decay_factor =
            compute_decay_factors(num_planes, noise_levels, q_factor, filter_strength);
        let d_factor = compute_d_factors(subblock_mvs, min_frame_size);

        let mut stack_sq = [0u32; 4096];
        let mut stack_luma = [0u32; 4096];
        let mut heap_sq = Vec::<u32>::new();
        let mut heap_luma = Vec::<u32>::new();
        let (square_diff, luma_sse_sum): (&mut [u32], &mut [u32]) = if mb_pels <= 4096 {
            (&mut stack_sq[..mb_pels], &mut stack_luma[..mb_pels])
        } else {
            if heap_sq.try_reserve_exact(mb_pels).is_err()
                || heap_luma.try_reserve_exact(mb_pels).is_err()
            {
                return false;
            }
            heap_sq.resize(mb_pels, 0);
            heap_luma.resize(mb_pels, 0);
            (&mut heap_sq, &mut heap_luma)
        };

        c_assert!(
            TF_WINDOW_LENGTH % 2 == 1,
            c"TF_WINDOW_LENGTH % 2 == 1",
            c"upstream/aom/av1/encoder/temporal_filter.c",
            877,
            c"av1_apply_temporal_filter_c"
        );

        let mut plane_offset = 0usize;
        for plane in 0..num_planes {
            let h = (mb_height >> ss_y[plane]) as usize;
            let w = (mb_width >> ss_x[plane]) as usize;
            let frame_stride = frame_strides[usize::from(plane != AOM_PLANE_Y as usize)];
            let frame_offset = (mb_row as usize) * h * frame_stride + (mb_col as usize) * w;
            let ss_y_shift = (ss_y[plane] - ss_y[AOM_PLANE_Y as usize]) as usize;
            let ss_x_shift = (ss_x[plane] - ss_x[AOM_PLANE_Y as usize]) as usize;
            let num_ref_pixels = TF_WINDOW_LENGTH * TF_WINDOW_LENGTH
                + if plane != 0 {
                    1i32 << (ss_x_shift + ss_y_shift)
                } else {
                    0
                };
            let inv_num_ref_pixels = 1.0 / (num_ref_pixels as f64);

            if plane == AOM_PLANE_U as usize {
                compute_luma_sq_error_sum(square_diff, luma_sse_sum, h, w, ss_x_shift, ss_y_shift);
            }

            let plane_pels = h * w;
            let ref_len = (h - 1) * frame_stride + w;
            with_plane(
                plane,
                plane_offset,
                plane_pels,
                frame_offset,
                ref_len,
                &mut |samples, acc_slice, cnt_slice| match samples {
                    PlaneSamples::U16(ref16, pred16) => {
                        compute_square_diff_u16(ref16, frame_stride, pred16, h, w, square_diff);
                        accumulate_temporal_filter_plane(
                            h,
                            w,
                            bd,
                            inv_num_ref_pixels,
                            decay_factor[plane],
                            tf_wgt_calc_lvl,
                            &d_factor,
                            subblock_mses,
                            square_diff,
                            luma_sse_sum,
                            acc_slice,
                            cnt_slice,
                            |idx| i32::from(pred16[idx]),
                        );
                    }
                    PlaneSamples::U8(ref8, pred8) => {
                        compute_square_diff_u8(ref8, frame_stride, pred8, h, w, square_diff);
                        accumulate_temporal_filter_plane(
                            h,
                            w,
                            bd,
                            inv_num_ref_pixels,
                            decay_factor[plane],
                            tf_wgt_calc_lvl,
                            &d_factor,
                            subblock_mses,
                            square_diff,
                            luma_sse_sum,
                            acc_slice,
                            cnt_slice,
                            |idx| i32::from(pred8[idx]),
                        );
                    }
                },
            );
            plane_offset += plane_pels;
        }
        true
    }

    pub(super) struct RowTfParams {
        pub(super) mb_row: i32,
        pub(super) mb_cols: i32,
        pub(super) num_frames: i32,
        pub(super) filter_frame_idx: i32,
        pub(super) compute_frame_diff: bool,
        pub(super) num_planes: usize,
        pub(super) block_size: BLOCK_SIZE,
        pub(super) ss_x: [i32; 3],
        pub(super) ss_y: [i32; 3],
        pub(super) min_frame_size: i32,
        pub(super) bd: i32,
        pub(super) force_integer_mv: bool,
        pub(super) allow_sub_blk_me_in_tf: bool,
        pub(super) sharpness: i32,
        pub(super) enable_keyframe_filtering: i32,
        pub(super) is_key_frame: bool,
        pub(super) arnr_strength: i32,
        pub(super) y_stride: i32,
        pub(super) src_width: i32,
    }

    impl RowTfParams {
        #[allow(clippy::too_many_arguments)]
        pub(super) fn extract(
            tf_ctx: &TemporalFilterCtx,
            mbd: &MACROBLOCKD,
            y_stride: i32,
            src_width: i32,
            hl_sf: &HIGH_LEVEL_SPEED_FEATURES,
            oxcf: &AV1EncoderConfig,
            mb_row: i32,
            num_planes: usize,
            block_size: BLOCK_SIZE,
            min_frame_size: i32,
            force_integer_mv: bool,
            is_key_frame: bool,
        ) -> Self {
            Self {
                mb_row,
                mb_cols: tf_ctx.mb_cols,
                num_frames: tf_ctx.num_frames,
                filter_frame_idx: tf_ctx.filter_frame_idx,
                compute_frame_diff: tf_ctx.compute_frame_diff != 0,
                num_planes,
                block_size,
                ss_x: [
                    mbd.plane[0].subsampling_x,
                    mbd.plane[1].subsampling_x,
                    mbd.plane[2].subsampling_x,
                ],
                ss_y: [
                    mbd.plane[0].subsampling_y,
                    mbd.plane[1].subsampling_y,
                    mbd.plane[2].subsampling_y,
                ],
                min_frame_size,
                bd: mbd.bd,
                force_integer_mv,
                allow_sub_blk_me_in_tf: hl_sf.allow_sub_blk_me_in_tf != 0,
                sharpness: oxcf.algo_cfg.sharpness,
                enable_keyframe_filtering: oxcf.kf_cfg.enable_keyframe_filtering,
                is_key_frame,
                arnr_strength: oxcf.algo_cfg.arnr_strength,
                y_stride,
                src_width,
            }
        }
    }

    #[inline]
    pub(super) fn select_tf_qindex(
        rc_cfg: &RateControlCfg,
        avg_frame_qindex: &[i32; 4],
        frame_type: FRAME_TYPE,
    ) -> i32 {
        if rc_cfg.mode == AOM_Q {
            rc_cfg.cq_level
        } else {
            avg_frame_qindex[usize::from(frame_type)]
        }
    }

    #[inline]
    pub(super) fn setup_tf_motion_search_mb(
        mb: &mut MACROBLOCK,
        src_buf: *mut u8,
        pre_buf: *mut u8,
        stride: i32,
        width: i32,
        mi_row: i32,
        mi_col: i32,
    ) -> (buf_2d, buf_2d) {
        let ori_src = mb.plane[0].src;
        let ori_pre = mb.e_mbd.plane[0].pre[0];
        mb.plane[0].src.buf = src_buf;
        mb.plane[0].src.stride = stride;
        mb.plane[0].src.width = width;
        mb.e_mbd.plane[0].pre[0].buf = pre_buf;
        mb.e_mbd.plane[0].pre[0].stride = stride;
        mb.e_mbd.plane[0].pre[0].width = width;
        mb.e_mbd.mi_row = mi_row;
        mb.e_mbd.mi_col = mi_col;
        (ori_src, ori_pre)
    }

    #[inline]
    pub(super) fn configure_tf_fms(
        fms: &mut FULLPEL_MOTION_SEARCH_PARAMS,
        mct: MV_COST_TYPE,
        prune_mesh: u32,
        q_val: i32,
    ) {
        fms.run_mesh_search = 1;
        fms.mv_cost_params.mv_cost_type = mct;
        if prune_mesh == PRUNE_MESH_SEARCH_LVL_1 {
            fms.prune_mesh_search = i32::from(q_val > 20);
            fms.mesh_search_mv_diff_threshold = 2;
        }
    }

    #[inline]
    pub(super) fn configure_tf_sms(sms: &mut SUBPEL_MOTION_SEARCH_PARAMS) {
        sms.forced_stop = EIGHTH_PEL as _;
        sms.var_params.subpel_search_type = USE_8_TAPS as _;
        sms.mv_cost_params.mv_cost_type = MV_COST_NONE as _;
    }

    #[inline]
    pub(super) fn make_ref_buf_2d(buf0: *mut u8, width: i32, height: i32, stride: i32) -> buf_2d {
        buf_2d {
            buf: core::ptr::null_mut(),
            buf0,
            width,
            height,
            stride,
        }
    }

    #[inline]
    pub(super) fn accum_frame_diff(diff: &mut FRAME_DIFF, sse: u32) {
        let s64 = i64::from(sse);
        diff.sum += s64;
        diff.sse += s64 * s64;
    }

    #[inline]
    pub(super) fn apply_tf_extract_dims(
        flags: i32,
        crop_w: i32,
        crop_h: i32,
        strides: [usize; 2],
        mbd: &MACROBLOCKD,
    ) -> (bool, i32, [i32; 3], [i32; 3], [usize; 2]) {
        let hbd = (flags & YV12_FLAG_HIGHBITDEPTH) != 0;
        let min_sz = crop_h.min(crop_w);
        let ss_x = [
            mbd.plane[0].subsampling_x,
            mbd.plane[1].subsampling_x,
            mbd.plane[2].subsampling_x,
        ];
        let ss_y = [
            mbd.plane[0].subsampling_y,
            mbd.plane[1].subsampling_y,
            mbd.plane[2].subsampling_y,
        ];
        (hbd, min_sz, ss_x, ss_y, strides)
    }

    #[inline]
    pub(super) fn normalize_filtered_frame_core(
        mbd: &MACROBLOCKD,
        block_size: BLOCK_SIZE,
        mb_row: i32,
        mb_col: i32,
        num_planes: usize,
        strides: [usize; 2],
        mut do_row: impl FnMut(usize, usize, usize, usize),
    ) {
        let mb_h = i32::from(block_size_high[block_size as usize]);
        let mb_w = i32::from(block_size_wide[block_size as usize]);
        let mut po = 0usize;
        for plane in 0..num_planes {
            let ph = (mb_h >> mbd.plane[plane].subsampling_y) as usize;
            let pw = (mb_w >> mbd.plane[plane].subsampling_x) as usize;
            let fs = strides[usize::from(plane != 0)];
            let (br, bc) = ((mb_row as usize) * ph, (mb_col as usize) * pw);
            for i in 0..ph {
                do_row(plane, po + i * pw, (br + i) * fs + bc, pw);
            }
            po += ph * pw;
        }
    }

    #[inline]
    pub(super) fn tf_window_bounds(
        la_depth: i32,
        filter_idx_la: i32,
        frames_since_key: i32,
        frames_to_key: i32,
    ) -> (i32, i32) {
        let max_b0 = filter_idx_la.min((frames_since_key + filter_idx_la).max(0));
        let max_a0 = (la_depth - filter_idx_la - 1).min((frames_to_key - filter_idx_la - 1).max(0));
        (max_b0, max_a0)
    }

    #[inline]
    pub(super) fn compute_tf_ctx_dims(
        flags: i32,
        crop_w: i32,
        crop_h: i32,
        mbd: &MACROBLOCKD,
        num_planes: usize,
    ) -> (i32, i32, i32, i32) {
        let mb_rows = get_num_blocks(crop_h, i32::from(block_size_high[BLOCK_64X64 as usize]));
        let mb_cols = get_num_blocks(crop_w, i32::from(block_size_wide[BLOCK_64X64 as usize]));
        let hbd = i32::from((flags & YV12_FLAG_HIGHBITDEPTH) != 0);
        let mut num_pels = 0i32;
        for p in 0..num_planes {
            num_pels += 4096 >> (mbd.plane[p].subsampling_x + mbd.plane[p].subsampling_y);
        }
        (num_pels, mb_rows, mb_cols, hbd)
    }

    #[inline]
    pub(super) fn tf_info_gf_entry(gf_group: &GF_GROUP, idx: usize) -> (u32, u32, i32) {
        (
            u32::from(gf_group.update_type[idx]),
            u32::from(gf_group.frame_type[idx]),
            i32::from(gf_group.arf_src_offset[idx]) + i32::from(gf_group.cur_frame_idx[idx]),
        )
    }

    #[inline]
    pub(super) fn tf_info_find_buf(
        info: &TEMPORAL_FILTER_INFO,
        gf_index: i32,
    ) -> Option<(usize, FRAME_DIFF)> {
        if info.is_temporal_filter_on == 0 {
            return None;
        }
        let mut found = None;
        for i in 0..TF_INFO_BUF_COUNT as usize {
            if info.tf_buf_valid[i] != 0 && info.tf_buf_gf_index[i] == gf_index {
                found = Some((i, info.frame_diff[i]));
            }
        }
        found
    }

    pub(super) enum RowTfOp<'a> {
        ResetCol,
        CheckSubBlkVar(i32, i32, i32),
        FramePresent(i32),
        CheckFrameMatch(i32),
        BeginMotionSearch(i32, i32, i32, i32),
        FullpelSearch(BLOCK_SIZE, i32, i32, i32, i32, FULLPEL_MV, MV_COST_TYPE),
        IntegerMvError(FULLPEL_MV),
        SubpelSearch(BLOCK_SIZE, FULLPEL_MV),
        EndMotionSearch,
        SelfFilter(i32, i32, usize, usize, usize, usize, usize),
        BuildPredSubblock(i32, usize, i32, i32, i32, i32, i32, i32, MV),
        ApplyFilter(i32, i32, i32, &'a [MV; 16], &'a [i32; 16]),
        Normalize(i32),
        FrameDiff(i32),
    }

    pub(super) enum RowTfRes {
        Unit,
        Bool(bool),
        I32(i32),
        PairI32(i32, i32),
        I64(i64),
        FullMv(FULLPEL_MV),
        Subpel(u32, i32, u32, MV, bool),
        U32(u32),
    }

    #[inline(always)]
    pub(super) fn tf_do_filtering_row_core(
        p: &RowTfParams,
        mut host: impl FnMut(RowTfOp<'_>) -> RowTfRes,
    ) {
        let mb_height = i32::from(block_size_high[p.block_size as usize]);
        let mb_width = i32::from(block_size_wide[p.block_size as usize]);
        let mb_pels = mb_height * mb_width;
        let mi_h = i32::from(mi_size_high_log2[p.block_size as usize]);
        let mi_w = i32::from(mi_size_wide_log2[p.block_size as usize]);
        let mv_cost_type = (if p.min_frame_size >= 720 {
            MV_COST_L1_HDRES
        } else if p.min_frame_size >= 480 {
            MV_COST_L1_MIDRES
        } else {
            MV_COST_L1_LOWRES
        }) as MV_COST_TYPE;
        let mut filter_strength = p.arnr_strength;

        for mb_col in 0..p.mb_cols {
            host(RowTfOp::ResetCol);
            let mut ref_mv = kZeroMv;
            let mut allow_me_for_sub_blks = true;

            if p.allow_sub_blk_me_in_tf {
                let mut var_min = i32::MAX;
                let mut var_max = 0i32;
                let mut i = 0i32;
                while i < mb_height {
                    let mut j = 0i32;
                    while j < mb_width {
                        let RowTfRes::I32(var) = host(RowTfOp::CheckSubBlkVar(mb_col, i, j)) else {
                            unreachable!();
                        };
                        var_min = var_min.min(var);
                        var_max = var_max.max(var);
                        j += MI_SIZE;
                    }
                    i += MI_SIZE;
                }
                let blk_4x4_var_min = (var_min as f64 / 16.0).ln_1p();
                let blk_4x4_var_max = (var_max as f64 / 16.0).ln_1p();
                if blk_4x4_var_max - blk_4x4_var_min <= 4.0 {
                    allow_me_for_sub_blks = false;
                }
            }

            for frame in 0..p.num_frames {
                let RowTfRes::Bool(present) = host(RowTfOp::FramePresent(frame)) else {
                    unreachable!();
                };
                if !present {
                    continue;
                }
                let mut subblock_mvs = [kZeroMv; 16];
                let mut subblock_mses = [i32::MAX; 16];
                let mut is_dc_diff_large = 0i32;
                let mut is_low_cntras = 0i32;

                if frame == p.filter_frame_idx {
                    ref_mv.row = -ref_mv.row;
                    ref_mv.col = -ref_mv.col;
                } else {
                    let RowTfRes::PairI32(ref_stride, ref_width) =
                        host(RowTfOp::CheckFrameMatch(frame))
                    else {
                        unreachable!();
                    };
                    c_assert!(
                        p.y_stride == ref_stride,
                        c"y_stride == ref_frame->y_stride",
                        c"upstream/aom/av1/encoder/temporal_filter.c",
                        246,
                        c"tf_motion_search"
                    );
                    c_assert!(
                        p.src_width == ref_width,
                        c"src_width == ref_width",
                        c"upstream/aom/av1/encoder/temporal_filter.c",
                        247,
                        c"tf_motion_search"
                    );
                    let RowTfRes::I64(src_var) = host(RowTfOp::BeginMotionSearch(
                        frame, mb_col, mb_height, mb_width,
                    )) else {
                        unreachable!();
                    };
                    let start_mv = get_fullmv_from_mv(&ref_mv);
                    let RowTfRes::FullMv(full_best) = host(RowTfOp::FullpelSearch(
                        p.block_size,
                        p.mb_row << mi_h,
                        mb_col << mi_w,
                        0,
                        0,
                        start_mv,
                        mv_cost_type,
                    )) else {
                        unreachable!();
                    };
                    let mut midblock_mses = [i32::MAX; 4];
                    let mut midblock_mvs = [kZeroMv; 4];

                    let (block_mse, block_mv) = if p.force_integer_mv {
                        let RowTfRes::U32(error) = host(RowTfOp::IntegerMvError(full_best)) else {
                            unreachable!();
                        };
                        if src_var <= 2 * i64::from(error) {
                            is_low_cntras = 1;
                        }
                        let mv_int = MV {
                            row: (i32::from(full_best.row) * 8) as i16,
                            col: (i32::from(full_best.col) * 8) as i16,
                        };
                        (
                            error
                                .wrapping_add((mb_pels >> 1) as u32)
                                .wrapping_div(mb_pels as u32) as i32,
                            mv_int,
                        )
                    } else {
                        let RowTfRes::Subpel(error, distortion, sse, b_mv, in_range) =
                            host(RowTfOp::SubpelSearch(p.block_size, full_best))
                        else {
                            unreachable!();
                        };
                        c_assert!(
                            in_range,
                            c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
                            c"upstream/aom/av1/encoder/temporal_filter.c",
                            375,
                            c"tf_motion_search"
                        );
                        let b_mse = error
                            .wrapping_add((mb_pels >> 1) as u32)
                            .wrapping_div(mb_pels as u32)
                            as i32;
                        ref_mv = b_mv;
                        is_dc_diff_large = i32::from(50u32.wrapping_mul(error) < sse);
                        if src_var <= 2 * i64::from(distortion) {
                            is_low_cntras = 1;
                        }
                        if allow_me_for_sub_blks {
                            let mut run_sub =
                                |sb_size: BLOCK_SIZE, ofst_i: i32, ofst_j: i32, smv: FULLPEL_MV| {
                                    let sb_h = i32::from(block_size_high[sb_size as usize]);
                                    let sb_w = i32::from(block_size_wide[sb_size as usize]);
                                    let sb_pels = sb_h * sb_w;
                                    let RowTfRes::FullMv(fb) = host(RowTfOp::FullpelSearch(
                                        sb_size,
                                        (p.mb_row << mi_h) + (ofst_i >> MI_SIZE_LOG2),
                                        (mb_col << mi_w) + (ofst_j >> MI_SIZE_LOG2),
                                        ofst_i,
                                        ofst_j,
                                        smv,
                                        mv_cost_type,
                                    )) else {
                                        unreachable!();
                                    };
                                    let RowTfRes::Subpel(err, _, _, mv_out, ok) =
                                        host(RowTfOp::SubpelSearch(sb_size, fb))
                                    else {
                                        unreachable!();
                                    };
                                    c_assert!(
                                        ok,
                                        c"av1_is_subpelmv_in_range(&ms_params->mv_limits, subpel_start_mv)",
                                        c"upstream/aom/av1/encoder/temporal_filter.c",
                                        126,
                                        c"subblock_motion_search"
                                    );
                                    (
                                        err.wrapping_add((sb_pels >> 1) as u32)
                                            .wrapping_div(sb_pels as u32)
                                            as i32,
                                        mv_out,
                                    )
                                };
                            let mid_size = av1_ss_size_lookup[p.block_size as usize][1][1];
                            let mid_h = i32::from(block_size_high[mid_size as usize]);
                            let mid_w = i32::from(block_size_wide[mid_size as usize]);
                            let mut mid_idx = 0usize;
                            let mut i = 0i32;
                            while i < mb_height {
                                let mut j = 0i32;
                                while j < mb_width {
                                    let (mmse, mmv) =
                                        run_sub(mid_size, i, j, get_fullmv_from_mv(&ref_mv));
                                    midblock_mses[mid_idx] = mmse;
                                    midblock_mvs[mid_idx] = mmv;
                                    let sub_size = av1_ss_size_lookup[mid_size as usize][1][1];
                                    let sub_h = i32::from(block_size_high[sub_size as usize]);
                                    let sub_w = i32::from(block_size_wide[sub_size as usize]);
                                    let sub_start = get_fullmv_from_mv(&mmv);
                                    let mut bidx = mid_idx * 4;
                                    let mut bi = 0i32;
                                    while bi < mid_h {
                                        let mut bj = 0i32;
                                        while bj < mid_w {
                                            let (smse, smv) =
                                                run_sub(sub_size, i + bi, j + bj, sub_start);
                                            subblock_mses[bidx] = smse;
                                            subblock_mvs[bidx] = smv;
                                            bidx += 1;
                                            bj += sub_w;
                                        }
                                        bi += sub_h;
                                    }
                                    mid_idx += 1;
                                    j += mid_w;
                                }
                                i += mid_h;
                            }
                        }
                        (b_mse, b_mv)
                    };
                    host(RowTfOp::EndMotionSearch);
                    if allow_me_for_sub_blks {
                        tf_determine_block_partition(
                            block_mv,
                            block_mse,
                            &midblock_mvs,
                            &midblock_mses,
                            &mut subblock_mvs,
                            &mut subblock_mses,
                        );
                    } else {
                        subblock_mvs.fill(block_mv);
                        subblock_mses.fill(block_mse);
                    }
                    let thresh = if p.min_frame_size >= 720 { 12 } else { 3 };
                    if block_mse > (thresh << (p.bd - 8)) {
                        ref_mv = kZeroMv;
                    }
                }

                if p.enable_keyframe_filtering == 1 && p.is_key_frame && is_dc_diff_large != 0 {
                    filter_strength = filter_strength.min(1);
                }
                if p.sharpness == 3 && is_low_cntras != 0 {
                    filter_strength = filter_strength.min(3);
                }

                if frame == p.filter_frame_idx {
                    let mut plane_offset = 0usize;
                    for plane in 0..p.num_planes {
                        let h = (mb_height >> p.ss_y[plane]) as usize;
                        let w = (mb_width >> p.ss_x[plane]) as usize;
                        host(RowTfOp::SelfFilter(
                            frame,
                            mb_col,
                            plane,
                            plane_offset,
                            h,
                            w,
                            h * w,
                        ));
                        plane_offset += h * w;
                    }
                } else {
                    let mb_y = mb_height * p.mb_row;
                    let mb_x = mb_width * mb_col;
                    let mut plane_offset = 0i32;
                    for plane in 0..p.num_planes {
                        let plane_h = mb_height >> p.ss_y[plane];
                        let plane_w = mb_width >> p.ss_x[plane];
                        let plane_y = mb_y >> p.ss_y[plane];
                        let plane_x = mb_x >> p.ss_x[plane];
                        let h32 = plane_h >> 1;
                        let w32 = plane_w >> 1;
                        let h16 = plane_h >> 2;
                        let w16 = plane_w >> 2;
                        let sub_y = [0, 0, h32, h32];
                        let sub_x = [0, w32, 0, w32];
                        for idx in 0..4usize {
                            let mut sb_idx = idx * 4;
                            let mut i = 0i32;
                            while i < h32 {
                                let mut j = 0i32;
                                while j < w32 {
                                    let mv = subblock_mvs[sb_idx];
                                    sb_idx += 1;
                                    host(RowTfOp::BuildPredSubblock(
                                        frame,
                                        plane,
                                        w16,
                                        h16,
                                        plane_y + sub_y[idx] + i,
                                        plane_x + sub_x[idx] + j,
                                        plane_offset + (sub_y[idx] + i) * plane_w + sub_x[idx] + j,
                                        plane_w,
                                        mv,
                                    ));
                                    j += w16;
                                }
                                i += h16;
                            }
                        }
                        plane_offset += plane_h * plane_w;
                    }
                    host(RowTfOp::ApplyFilter(
                        mb_col,
                        filter_strength,
                        p.num_planes as i32,
                        &subblock_mvs,
                        &subblock_mses,
                    ));
                }
            }

            host(RowTfOp::Normalize(mb_col));
            if p.compute_frame_diff {
                host(RowTfOp::FrameDiff(mb_col));
            }
        }
    }

    pub(super) fn compute_accu_cor_coeffs(
        mut max_before: i32,
        mut max_after: i32,
        mut read_after: impl FnMut(i32) -> Option<f64>,
        mut read_before: impl FnMut(i32) -> Option<f64>,
    ) -> (i32, i32, f64, f64) {
        let mut accu_coeff1 = 1.0f64;
        for i in 1..=max_after {
            let Some(c) = read_after(i) else {
                max_after = i - 1;
                break;
            };
            accu_coeff1 *= c.max(0.001);
        }
        if max_after >= 1 {
            accu_coeff1 = accu_coeff1.powf(1.0 / (max_after as f64));
        }
        let mut accu_coeff0 = 1.0f64;
        for i in 1..=max_before {
            let Some(c) = read_before(i) else {
                max_before = i - 1;
                break;
            };
            accu_coeff0 *= c.max(0.001);
        }
        if max_before >= 1 {
            accu_coeff0 = accu_coeff0.powf(1.0 / (max_before as f64));
        }
        (max_before, max_after, accu_coeff0, accu_coeff1)
    }

    #[inline]
    pub(super) fn assert_tf_preconditions(fpl_zero: bool, to_filter_ok: bool) {
        c_assert!(
            fpl_zero,
            c"cpi->ppi->gf_group.frame_parallel_level[gf_frame_index] == 0",
            c"upstream/aom/av1/encoder/temporal_filter.c",
            1627,
            c"av1_temporal_filter"
        );
        c_assert!(
            to_filter_ok,
            c"to_filter_buf != NULL",
            c"upstream/aom/av1/encoder/temporal_filter.c",
            1292,
            c"tf_setup_filtering_buffer"
        );
    }

    #[inline]
    pub(super) fn assert_tf_buf_non_null(ok: bool) {
        c_assert!(
            ok,
            c"buf != NULL",
            c"upstream/aom/av1/encoder/temporal_filter.c",
            1409,
            c"tf_setup_filtering_buffer"
        );
    }

    #[inline]
    pub(super) fn assert_tf_ctx_valid(match_ok: bool, num_frames: i32, filter_idx: i32) {
        c_assert!(
            match_ok,
            c"frames[tf_ctx->filter_frame_idx] == to_filter_frame",
            c"upstream/aom/av1/encoder/temporal_filter.c",
            1414,
            c"tf_setup_filtering_buffer"
        );
        c_assert!(
            num_frames > 0,
            c"tf_ctx->num_frames > 0",
            c"upstream/aom/av1/encoder/temporal_filter.c",
            1552,
            c"init_tf_ctx"
        );
        c_assert!(
            filter_idx < num_frames,
            c"tf_ctx->filter_frame_idx < tf_ctx->num_frames",
            c"upstream/aom/av1/encoder/temporal_filter.c",
            1553,
            c"init_tf_ctx"
        );
    }

    #[inline]
    pub(super) fn assert_tf_num_planes(num_planes: i32) {
        c_assert!(
            (1..=3).contains(&num_planes),
            c"num_planes >= 1 && num_planes <= MAX_MB_PLANE",
            c"upstream/aom/av1/encoder/temporal_filter.c",
            1228,
            c"tf_do_filtering"
        );
    }

    pub(super) fn tf_info_filtering_core(
        gf_size: i32,
        mut read_gf: impl FnMut(usize) -> (u32, u32, i32),
        valid: &mut [i32; 2],
        gf_indices: &mut [i32; 2],
        display_offsets: &mut [i32; 2],
        mut filter_slot: impl FnMut(usize, i32, i32),
    ) {
        for gf_index in 0..gf_size {
            let (update_type, frame_type, lookahead_idx) = read_gf(gf_index as usize);
            if update_type == KF_UPDATE || update_type == ARF_UPDATE {
                let buf_idx = usize::from(frame_type == INTER_FRAME);
                if valid[buf_idx] == 0 || display_offsets[buf_idx] != lookahead_idx {
                    filter_slot(buf_idx, lookahead_idx, gf_index);
                    gf_indices[buf_idx] = gf_index;
                    display_offsets[buf_idx] = lookahead_idx;
                    valid[buf_idx] = 1;
                }
            }
        }
    }
}

// SAFETY: caller guarantees `tf_data` is writable and `num_pels >= 0`.
// Clears pointers before allocating so `tf_dealloc_data` on failure never frees
// stale handles.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tf_alloc_and_reset_data(
    tf_data: *mut TemporalFilterData,
    num_pels: i32,
    is_high_bitdepth: i32,
) -> bool {
    (*tf_data).tmp_mbmi = ptr::null_mut();
    (*tf_data).accum = ptr::null_mut();
    (*tf_data).count = ptr::null_mut();
    (*tf_data).pred = ptr::null_mut();

    let n = num_pels as usize;
    (*tf_data).tmp_mbmi =
        aom_calloc(1, ::core::mem::size_of::<MB_MODE_INFO>()) as *mut MB_MODE_INFO;
    (*tf_data).accum = aom_memalign(16, n.wrapping_mul(::core::mem::size_of::<u32>())) as *mut u32;
    (*tf_data).count = aom_memalign(16, n.wrapping_mul(::core::mem::size_of::<u16>())) as *mut u16;
    if is_high_bitdepth != 0 {
        (*tf_data).pred = (aom_memalign(32, (n * 2).wrapping_mul(::core::mem::size_of::<u8>()))
            as usize
            >> 1) as *mut u8;
    } else {
        (*tf_data).pred = aom_memalign(32, n.wrapping_mul(::core::mem::size_of::<u8>())) as *mut u8;
    }

    if (*tf_data).tmp_mbmi.is_null()
        || (*tf_data).accum.is_null()
        || (*tf_data).count.is_null()
        || (*tf_data).pred.is_null()
    {
        return false;
    }
    (*tf_data).diff = FRAME_DIFF { sum: 0, sse: 0 };
    true
}

// SAFETY: caller guarantees `mbd`, `tf_data` (with non-null `tmp_mbmi`), and
// `scale` are valid pointers owned by the current thread.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tf_setup_macroblockd(
    mbd: *mut MACROBLOCKD,
    tf_data: *mut TemporalFilterData,
    scale: *const scale_factors,
) {
    (*mbd).block_ref_scale_factors[0] = scale;
    (*mbd).block_ref_scale_factors[1] = scale;
    (*mbd).mi = &raw mut (*tf_data).tmp_mbmi;
    (**(*mbd).mi).motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
}

// SAFETY: caller guarantees `tf_data` pointers were allocated by
// `tf_alloc_and_reset_data` with matching `is_high_bitdepth`, or are null.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tf_dealloc_data(
    tf_data: *mut TemporalFilterData,
    is_high_bitdepth: i32,
) {
    if is_high_bitdepth != 0 {
        (*tf_data).pred = CONVERT_TO_SHORTPTR((*tf_data).pred).cast::<u8>();
    }
    aom_free((*tf_data).tmp_mbmi.cast::<c_void>());
    (*tf_data).tmp_mbmi = ptr::null_mut();
    aom_free((*tf_data).accum.cast::<c_void>());
    (*tf_data).accum = ptr::null_mut();
    aom_free((*tf_data).count.cast::<c_void>());
    (*tf_data).count = ptr::null_mut();
    aom_free((*tf_data).pred.cast::<c_void>());
    (*tf_data).pred = ptr::null_mut();
}

// SAFETY: caller guarantees `mbd` is valid, `input_mbmi` is writable, and
// `input_buffer` has room for `num_planes` pointers.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tf_save_state(
    mbd: *mut MACROBLOCKD,
    input_mbmi: *mut *mut *mut MB_MODE_INFO,
    input_buffer: *mut *mut u8,
    num_planes: i32,
) {
    for i in 0..num_planes as usize {
        *input_buffer.add(i) = (*mbd).plane[i].pre[0].buf;
    }
    *input_mbmi = (*mbd).mi;
}

// SAFETY: caller guarantees `mbd` is valid and `input_buffer` holds
// `num_planes` saved pointers from `tf_save_state`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tf_restore_state(
    mbd: *mut MACROBLOCKD,
    input_mbmi: *mut *mut MB_MODE_INFO,
    input_buffer: *mut *mut u8,
    num_planes: i32,
) {
    for i in 0..num_planes as usize {
        (*mbd).plane[i].pre[0].buf = *input_buffer.add(i);
    }
    (*mbd).mi = input_mbmi;
}

// SAFETY: caller guarantees `frame_to_filter`, `mbd`, `noise_levels` (`num_planes`
// entries), `subblock_mvs` (16), `subblock_mses` (16), `pred` (initialized for
// all planes, `CONVERT_TO_BYTEPTR`-encoded for HBD), `accum`, and `count` are
// valid for the current block.
pub unsafe extern "C-unwind" fn av1_apply_temporal_filter_c(
    frame_to_filter: *const YV12_BUFFER_CONFIG,
    mbd: *const MACROBLOCKD,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    num_planes: i32,
    noise_levels: *const f64,
    subblock_mvs: *const MV,
    subblock_mses: *const i32,
    q_factor: i32,
    filter_strength: i32,
    tf_wgt_calc_lvl: i32,
    pred: *const u8,
    accum: *mut u32,
    count: *mut u16,
) {
    let (hbd, min_sz, ss_x, ss_y, strides) = core::apply_tf_extract_dims(
        (*frame_to_filter).flags,
        (*frame_to_filter)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width,
        (*frame_to_filter)
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height,
        [
            (*frame_to_filter).c2rust_unnamed_3.strides[0] as usize,
            (*frame_to_filter).c2rust_unnamed_3.strides[1] as usize,
        ],
        &*mbd,
    );
    let pred16 = if hbd {
        CONVERT_TO_SHORTPTR(pred) as *const u16
    } else {
        ptr::null()
    };
    let ok = core::apply_temporal_filter_core(
        block_size,
        mb_row,
        mb_col,
        num_planes as usize,
        (*mbd).bd,
        ss_x,
        ss_y,
        strides,
        min_sz,
        ::core::slice::from_raw_parts(noise_levels, num_planes as usize),
        &*subblock_mvs.cast::<[MV; 16]>(),
        &*subblock_mses.cast::<[i32; 16]>(),
        q_factor,
        filter_strength,
        tf_wgt_calc_lvl,
        |plane, po, pels, fo, rlen, cb| {
            let rb = (*frame_to_filter).c2rust_unnamed_4.buffers[plane];
            let (acc, cnt) = (
                ::core::slice::from_raw_parts_mut(accum.add(po), pels),
                ::core::slice::from_raw_parts_mut(count.add(po), pels),
            );
            let s = if hbd {
                core::PlaneSamples::U16(
                    ::core::slice::from_raw_parts(
                        (CONVERT_TO_SHORTPTR(rb) as *const u16).add(fo),
                        rlen,
                    ),
                    ::core::slice::from_raw_parts(pred16.add(po), pels),
                )
            } else {
                core::PlaneSamples::U8(
                    ::core::slice::from_raw_parts(rb.add(fo), rlen),
                    ::core::slice::from_raw_parts(pred.add(po), pels),
                )
            };
            cb(s, acc, cnt);
        },
    );
    if !ok {
        aom_internal_error(
            (*mbd).error_info,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating temporal filter data\0".as_ptr().cast(),
        );
    }
}

// SAFETY: same preconditions as `av1_apply_temporal_filter_c`.
pub unsafe extern "C-unwind" fn av1_highbd_apply_temporal_filter_c(
    frame_to_filter: *const YV12_BUFFER_CONFIG,
    mbd: *const MACROBLOCKD,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    num_planes: i32,
    noise_levels: *const f64,
    subblock_mvs: *const MV,
    subblock_mses: *const i32,
    q_factor: i32,
    filter_strength: i32,
    tf_wgt_calc_lvl: i32,
    pred: *const u8,
    accum: *mut u32,
    count: *mut u16,
) {
    av1_apply_temporal_filter_c(
        frame_to_filter,
        mbd,
        block_size,
        mb_row,
        mb_col,
        num_planes,
        noise_levels,
        subblock_mvs,
        subblock_mses,
        q_factor,
        filter_strength,
        tf_wgt_calc_lvl,
        pred,
        accum,
        count,
    );
}

// SAFETY: may run concurrently across disjoint `mb_row`s on shared
// `result_buffer`. Slices strictly each row segment `(mb_row * plane_h + i,
// mb_col * plane_w .. + plane_w)` as `&mut [MaybeUninit<_>]` so concurrent rows
// never overlap and uninitialized output frame storage is sound under Miri.
unsafe fn tf_normalize_filtered_frame(
    mbd: *const MACROBLOCKD,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    num_planes: i32,
    accum: *const u32,
    count: *const u16,
    result_buffer: *mut YV12_BUFFER_CONFIG,
) {
    let hbd = ((*result_buffer).flags & YV12_FLAG_HIGHBITDEPTH) != 0;
    let divu = &*(&raw const OD_DIVU_SMALL_CONSTS);
    let strides = [
        (*result_buffer).c2rust_unnamed_3.strides[0] as usize,
        (*result_buffer).c2rust_unnamed_3.strides[1] as usize,
    ];
    core::normalize_filtered_frame_core(
        &*mbd,
        block_size,
        mb_row,
        mb_col,
        num_planes as usize,
        strides,
        |plane, aoff, doff, pw| {
            let (acc, cnt) = (
                ::core::slice::from_raw_parts(accum.add(aoff), pw),
                ::core::slice::from_raw_parts(count.add(aoff), pw),
            );
            let b8 = (*result_buffer).c2rust_unnamed_4.buffers[plane];
            if hbd {
                let d = CONVERT_TO_SHORTPTR(b8).add(doff).cast::<MaybeUninit<u16>>();
                core::normalize_filtered_row_u16(
                    acc,
                    cnt,
                    ::core::slice::from_raw_parts_mut(d, pw),
                    divu,
                );
            } else {
                let d = b8.add(doff).cast::<MaybeUninit<u8>>();
                core::normalize_filtered_row_u8(
                    acc,
                    cnt,
                    ::core::slice::from_raw_parts_mut(d, pw),
                    divu,
                );
            }
        },
    );
}

// SAFETY: may be invoked concurrently by multiple TF worker threads for
// disjoint `mb_row` values. Uses raw const field projections on shared
// `(*cpi).tf_ctx` arrays (`frames`, `noise_levels`, `sf`) and mutates only
// thread-local `td` and the disjoint `mb_row` stripe of `output_frame`.
pub unsafe extern "C-unwind" fn av1_tf_do_filtering_row(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    mb_row: i32,
) {
    let tf_ctx = &raw const (*cpi).tf_ctx;
    let frames = (&raw const (*tf_ctx).frames).cast::<*mut YV12_BUFFER_CONFIG>();
    let (filter_idx, num_pels) = ((*tf_ctx).filter_frame_idx, (*tf_ctx).num_pels as usize);
    let (scale, noise_levels, q_factor) = (
        &raw const (*tf_ctx).sf,
        (&raw const (*tf_ctx).noise_levels).cast::<f64>(),
        (*tf_ctx).q_factor,
    );
    let ftf = *frames.offset(filter_idx as isize) as *const YV12_BUFFER_CONFIG;
    let (mb, tf_data, cm) = (
        &raw mut (*td).mb,
        &raw mut (*td).tf_data,
        &raw mut (*cpi).common,
    );
    let (mbd, accum, count, pred) = (
        &raw mut (*mb).e_mbd,
        (*tf_data).accum,
        (*tf_data).count,
        (*tf_data).pred,
    );
    let (block_size, num_planes) = (BLOCK_64X64, av1_num_planes(cm));
    let (mb_h, mb_w) = (
        i32::from(block_size_high[block_size as usize]),
        i32::from(block_size_wide[block_size as usize]),
    );
    let frame_type = (*(*cpi).ppi).gf_group.frame_type[usize::from((*cpi).gf_frame_index)];
    let is_hbd = i32::from(((*ftf).flags & YV12_FLAG_HIGHBITDEPTH) != 0);
    let step_param = av1_init_search_range(
        (*ftf)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            .max((*ftf).c2rust_unnamed_2.c2rust_unnamed.y_crop_height),
    );
    let q_val = av1_convert_qindex_to_q(
        core::select_tf_qindex(
            &*(&raw const (*cpi).oxcf.rc_cfg),
            &*(&raw const (*(*cpi).ppi).p_rc.avg_frame_qindex),
            frame_type,
        ),
        (*(*cm).seq_params).bit_depth,
    ) as i32;
    let params = core::RowTfParams::extract(
        &*tf_ctx,
        &*mbd,
        (*ftf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*ftf).c2rust_unnamed.c2rust_unnamed.y_width,
        &*(&raw const (*cpi).sf.hl_sf),
        &*(&raw const (*cpi).oxcf),
        mb_row,
        num_planes as usize,
        block_size,
        (*cm).width.min((*cm).height),
        (*cm).features.cur_frame_force_integer_mv,
        u32::from(frame_type) == KEY_FRAME,
    );
    let y_stride = params.y_stride;
    let (mut ori_src, mut ori_pre) = ((*mb).plane[0].src, (*mbd).plane[0].pre[0]);
    let (ftf_y, vf_blk) = (
        (*ftf).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*(*cpi).ppi).fn_ptr[block_size as usize].vf.unwrap(),
    );
    let (mut cur_rf, mut cur_rf_y, mut cur_yoff, mut cost_list) = (
        ptr::null::<YV12_BUFFER_CONFIG>(),
        ptr::null_mut::<u8>(),
        0i32,
        [0i32; 5],
    );
    let (mut fms, mut sms, mut bstats) = (
        ::core::mem::zeroed(),
        ::core::mem::zeroed(),
        FULLPEL_MV_STATS {
            err_cost: 0,
            distortion: 0,
            sse: 0,
        },
    );
    let (mut site_cfg, interp_f) = (
        ptr::null::<search_site_config>(),
        av1_broadcast_interp_filter(MULTITAP_SHARP2),
    );
    core::tf_do_filtering_row_core(&params, |op| {
        use core::{RowTfOp, RowTfRes};
        match op {
            RowTfOp::ResetCol => {
                accum.write_bytes(0, num_pels);
                count.write_bytes(0, num_pels);
                RowTfRes::Unit
            }
            RowTfOp::CheckSubBlkVar(mc, i, j) => {
                let p = ftf_y
                    .offset((mb_row * mb_h * y_stride + mc * mb_w + i * y_stride + j) as isize);
                RowTfRes::I32(av1_calc_normalized_variance(
                    (*(*cpi).ppi).fn_ptr[BLOCK_4X4 as usize].vf,
                    p,
                    y_stride,
                    is_hbd,
                ) as i32)
            }
            RowTfOp::FramePresent(f) => RowTfRes::Bool(!(*frames.offset(f as isize)).is_null()),
            RowTfOp::CheckFrameMatch(f) => {
                let rf = *frames.offset(f as isize);
                RowTfRes::PairI32(
                    (*rf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                    (*rf).c2rust_unnamed.c2rust_unnamed.y_width,
                )
            }
            RowTfOp::BeginMotionSearch(f, mc, h, w) => {
                cur_rf = *frames.offset(f as isize);
                cur_rf_y = (*cur_rf).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
                cur_yoff = mb_row * h * y_stride + mc * w;
                (ori_src, ori_pre) = core::setup_tf_motion_search_mb(
                    &mut *mb,
                    ftf_y.offset(cur_yoff as isize),
                    cur_rf_y.offset(cur_yoff as isize),
                    y_stride,
                    params.src_width,
                    mb_row * (h / 4),
                    mc * (w / 4),
                );
                site_cfg = av1_get_search_site_config(cpi, mb, NSTEP as _);
                let sv = if params.sharpness != 0 {
                    let (dc, mut sse) = (Aligned32([0u16; 16384]), 0u32);
                    let dp = if is_cur_buf_hbd(mbd) != 0 {
                        ((dc.0.as_ptr() as usize) >> 1) as *const u8
                    } else {
                        dc.0.as_ptr().cast()
                    };
                    i64::from(vf_blk(
                        (*mb).plane[0].src.buf,
                        y_stride,
                        dp,
                        w,
                        &raw mut sse,
                    ))
                } else {
                    i64::from(i32::MAX)
                };
                RowTfRes::I64(sv)
            }
            RowTfOp::FullpelSearch(bs, mi_r, mi_c, oi, oj, smv, mct) => {
                av1_set_mv_row_limits(
                    &raw const (*cm).mi_params,
                    &raw mut (*mb).mv_limits,
                    mi_r,
                    i32::from(block_size_high[bs as usize]) >> MI_SIZE_LOG2,
                    (*cpi).oxcf.border_in_pixels,
                );
                av1_set_mv_col_limits(
                    &raw const (*cm).mi_params,
                    &raw mut (*mb).mv_limits,
                    mi_c,
                    i32::from(block_size_wide[bs as usize]) >> MI_SIZE_LOG2,
                    (*cpi).oxcf.border_in_pixels,
                );
                let off = (cur_yoff + oi * y_stride + oj) as isize;
                ((*mb).plane[0].src.buf, (*mbd).plane[0].pre[0].buf) =
                    (ftf_y.offset(off), cur_rf_y.offset(off));
                av1_make_default_fullpel_ms_params(
                    &raw mut fms,
                    cpi,
                    mb,
                    bs,
                    &raw const kZeroMv,
                    smv,
                    site_cfg,
                    NSTEP as _,
                    0,
                );
                core::configure_tf_fms(
                    &mut fms,
                    mct,
                    u32::from((*cpi).sf.mv_sf.prune_mesh_search),
                    q_val,
                );
                let mut bm = FULLPEL_MV { row: 0, col: 0 };
                av1_full_pixel_search(
                    smv,
                    &raw mut fms,
                    step_param,
                    cond_cost_list(cpi, cost_list.as_mut_ptr()),
                    &raw mut bm,
                    &raw mut bstats,
                    ptr::null_mut(),
                );
                RowTfRes::FullMv(bm)
            }
            RowTfOp::IntegerMvError(fmv) => {
                let mut sse = 0u32;
                let off = (cur_yoff + i32::from(fmv.row) * y_stride + i32::from(fmv.col)) as isize;
                RowTfRes::U32(vf_blk(
                    cur_rf_y.offset(off),
                    y_stride,
                    ftf_y.offset(cur_yoff as isize),
                    y_stride,
                    &raw mut sse,
                ))
            }
            RowTfOp::SubpelSearch(bs, fmv) => {
                av1_make_default_subpel_ms_params(
                    &raw mut sms,
                    cpi,
                    mb,
                    bs,
                    &raw const kZeroMv,
                    cost_list.as_mut_ptr(),
                );
                core::configure_tf_sms(&mut sms);
                bstats.err_cost = 0;
                let s_mv = get_mv_from_fullmv(&raw const fmv);
                let ok = av1_is_subpelmv_in_range(&raw mut sms.mv_limits, s_mv) != 0;
                let (mut out_mv, mut dist, mut sse) = (kZeroMv, 0i32, 0u32);
                let err = if ok {
                    (*cpi).mv_search_params.find_fractional_mv_step.unwrap()(
                        mbd,
                        cm,
                        &raw mut sms,
                        s_mv,
                        &raw mut bstats,
                        &raw mut out_mv,
                        &raw mut dist,
                        &raw mut sse,
                        ptr::null_mut(),
                    ) as u32
                } else {
                    0
                };
                RowTfRes::Subpel(err, dist, sse, out_mv, ok)
            }
            RowTfOp::EndMotionSearch => {
                ((*mb).plane[0].src, (*mbd).plane[0].pre[0]) = (ori_src, ori_pre);
                RowTfRes::Unit
            }
            RowTfOp::SelfFilter(f, mc, pl, po, h, w, pels) => {
                let rf = *frames.offset(f as isize);
                let fs = (*rf).c2rust_unnamed_3.strides[usize::from(pl != 0)] as usize;
                let (fo, len, b8) = (
                    (mb_row as usize) * h * fs + (mc as usize) * w,
                    (h - 1) * fs + w,
                    (*rf).c2rust_unnamed_4.buffers[pl],
                );
                let (acc, cnt) = (
                    ::core::slice::from_raw_parts_mut(accum.add(po), pels),
                    ::core::slice::from_raw_parts_mut(count.add(po), pels),
                );
                if is_cur_buf_hbd(mbd) != 0 {
                    core::apply_temporal_filter_self_plane_u16(
                        ::core::slice::from_raw_parts(
                            (CONVERT_TO_SHORTPTR(b8) as *const u16).add(fo),
                            len,
                        ),
                        fs,
                        h,
                        w,
                        acc,
                        cnt,
                    );
                } else {
                    core::apply_temporal_filter_self_plane_u8(
                        ::core::slice::from_raw_parts(b8.add(fo), len),
                        fs,
                        h,
                        w,
                        acc,
                        cnt,
                    );
                }
                RowTfRes::Unit
            }
            RowTfOp::BuildPredSubblock(f, pl, w16, h16, y, x, dst_off, pw, mv) => {
                let (rf, di) = (*frames.offset(f as isize), usize::from(pl != 0));
                let rb = core::make_ref_buf_2d(
                    (*rf).c2rust_unnamed_4.buffers[pl],
                    (*rf).c2rust_unnamed.widths[di],
                    (*rf).c2rust_unnamed_0.heights[di],
                    (*rf).c2rust_unnamed_3.strides[di],
                );
                let mut ip: InterPredParams = ::core::mem::zeroed();
                av1_init_inter_params(
                    &raw mut ip,
                    w16,
                    h16,
                    y,
                    x,
                    params.ss_x[pl],
                    params.ss_y[pl],
                    params.bd,
                    i32::from(((*rf).flags & YV12_FLAG_HIGHBITDEPTH) != 0),
                    0,
                    scale,
                    &raw const rb,
                    interp_f,
                );
                ip.conv_params = get_conv_params(0, pl as i32, params.bd);
                av1_enc_build_one_inter_predictor(
                    pred.offset(dst_off as isize),
                    pw,
                    &raw const mv,
                    &raw mut ip,
                );
                RowTfRes::Unit
            }
            RowTfOp::ApplyFilter(mc, fs, np, mvs, mses) => {
                av1_apply_temporal_filter_c(
                    ftf,
                    mbd,
                    block_size,
                    mb_row,
                    mc,
                    np,
                    noise_levels,
                    mvs.as_ptr(),
                    mses.as_ptr(),
                    q_factor,
                    fs,
                    (*cpi).sf.hl_sf.weight_calc_level_in_tf,
                    pred,
                    accum,
                    count,
                );
                RowTfRes::Unit
            }
            RowTfOp::Normalize(mc) => {
                tf_normalize_filtered_frame(
                    mbd,
                    block_size,
                    mb_row,
                    mc,
                    num_planes,
                    accum,
                    count,
                    (*tf_ctx).output_frame,
                );
                RowTfRes::Unit
            }
            RowTfOp::FrameDiff(mc) => {
                let (yh, yw, of) = (
                    mb_h >> params.ss_y[0],
                    mb_w >> params.ss_x[0],
                    (*tf_ctx).output_frame,
                );
                let (fs, mut sse) = ((*of).c2rust_unnamed_3.c2rust_unnamed.y_stride, 0u32);
                vf_blk(
                    ftf_y.offset((mb_row * yh * y_stride + mc * yw) as isize),
                    y_stride,
                    (*of)
                        .c2rust_unnamed_4
                        .c2rust_unnamed
                        .y_buffer
                        .offset((mb_row * yh * fs + mc * yw) as isize),
                    fs,
                    &raw mut sse,
                );
                core::accum_frame_diff(&mut (*tf_data).diff, sse);
                RowTfRes::Unit
            }
        }
    });
}

// SAFETY: caller guarantees `src` points to `height` readable rows of `width`
// `u8` samples at `stride` whenever `height >= 3 && width >= 3`.
pub unsafe extern "C-unwind" fn av1_estimate_noise_from_single_plane_c(
    src: *const u8,
    height: i32,
    width: i32,
    stride: i32,
    edge_thresh: i32,
) -> f64 {
    if height < 3 || width < 3 {
        return -1.0;
    }
    let (h, w, s) = (height as usize, width as usize, stride as usize);
    core::estimate_noise_from_single_plane_u8(
        ::core::slice::from_raw_parts(src, (h - 1) * s + w),
        h,
        w,
        s,
        edge_thresh,
    )
}

// SAFETY: caller guarantees `src16` points to `height` readable rows of `width`
// `u16` samples at `stride` whenever `height >= 3 && width >= 3`, and
// `bit_depth >= 8`.
pub unsafe extern "C-unwind" fn av1_highbd_estimate_noise_from_single_plane_c(
    src16: *const u16,
    height: i32,
    width: i32,
    stride: i32,
    bit_depth: i32,
    edge_thresh: i32,
) -> f64 {
    if height < 3 || width < 3 {
        return -1.0;
    }
    let (h, w, s) = (height as usize, width as usize, stride as usize);
    core::estimate_noise_from_single_plane_u16(
        ::core::slice::from_raw_parts(src16, (h - 1) * s + w),
        h,
        w,
        s,
        bit_depth,
        edge_thresh,
    )
}

// SAFETY: caller guarantees `frame` is valid and `noise_level` has writable
// slots through index `plane_to` (`plane_from..=plane_to` within `0..3`).
pub unsafe extern "C-unwind" fn av1_estimate_noise_level(
    frame: *const YV12_BUFFER_CONFIG,
    noise_level: *mut f64,
    plane_from: i32,
    plane_to: i32,
    bit_depth: i32,
    edge_thresh: i32,
) {
    let hbd = ((*frame).flags & YV12_FLAG_HIGHBITDEPTH) != 0;
    for plane in plane_from..=plane_to {
        let uv = usize::from(plane != AOM_PLANE_Y);
        let (h, w, s, src) = (
            (*frame).c2rust_unnamed_2.crop_heights[uv],
            (*frame).c2rust_unnamed_1.crop_widths[uv],
            (*frame).c2rust_unnamed_3.strides[uv],
            (*frame).c2rust_unnamed_4.buffers[plane as usize],
        );
        *noise_level.offset(plane as isize) = if hbd {
            av1_highbd_estimate_noise_from_single_plane_c(
                CONVERT_TO_SHORTPTR(src) as *const u16,
                h,
                w,
                s,
                bit_depth,
                edge_thresh,
            )
        } else {
            av1_estimate_noise_from_single_plane_c(src, h, w, s, edge_thresh)
        };
    }
}

// SAFETY: caller guarantees `frame` and `frame_diff` are valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_check_show_filtered_frame(
    frame: *const YV12_BUFFER_CONFIG,
    frame_diff: *const FRAME_DIFF,
    q_index: i32,
    bit_depth: aom_bit_depth_t,
    enable_overlay: i32,
    is_second_arf: i32,
) -> i32 {
    if enable_overlay == 0 || is_second_arf != 0 {
        return 1;
    }
    core::check_show_filtered_frame(
        (*frame).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        (*frame).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        *frame_diff,
        i32::from(av1_ac_quant_QTX(q_index, 0, bit_depth)),
    )
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with valid
// lookahead buffer, `ppi->gf_group`, and `output_frame`, and `frame_diff` is
// either null or writable.
pub unsafe extern "C-unwind" fn av1_temporal_filter(
    cpi: *mut AV1_COMP,
    filter_idx_la: i32,
    gf_frame_index: i32,
    frame_diff: *mut FRAME_DIFF,
    output_frame: *mut YV12_BUFFER_CONFIG,
) {
    let (tf_ctx, tf_data, ppi) = (
        &raw mut (*cpi).tf_ctx,
        &raw mut (*cpi).td.tf_data,
        (*cpi).ppi,
    );
    let (cm, gf_group, compute_diff) = (
        &raw const (*cpi).common,
        &raw const (*ppi).gf_group,
        i32::from(!frame_diff.is_null()),
    );
    let to_filter_buf =
        av1_lookahead_peek((*ppi).lookahead, filter_idx_la, (*cpi).compressor_stage);
    core::assert_tf_preconditions(
        (*gf_group).frame_parallel_level[gf_frame_index as usize] == 0,
        !to_filter_buf.is_null(),
    );
    (
        (*tf_ctx).num_frames,
        (*tf_ctx).filter_frame_idx,
        (*tf_ctx).output_frame,
        (*tf_ctx).compute_frame_diff,
    ) = (0, -1, output_frame, compute_diff);
    let (frames, noise_levels) = (
        (&raw mut (*tf_ctx).frames).cast::<*mut YV12_BUFFER_CONFIG>(),
        (&raw mut (*tf_ctx).noise_levels).cast::<f64>(),
    );
    let (update_type, frame_type) = (
        (*gf_group).update_type[gf_frame_index as usize],
        (*gf_group).frame_type[gf_frame_index as usize],
    );
    let (is_fwd_kf, la_depth) = (
        av1_gop_check_forward_keyframe(gf_group, gf_frame_index) != 0,
        av1_lookahead_depth((*ppi).lookahead, (*cpi).compressor_stage) as i32,
    );
    let (max_b0, max_a0) = core::tf_window_bounds(
        la_depth,
        filter_idx_la,
        (*cpi).rc.frames_since_key,
        (*cpi).rc.frames_to_key,
    );
    let (to_filter, num_planes) = (&raw const (*to_filter_buf).img, av1_num_planes(cm));
    av1_estimate_noise_level(
        to_filter,
        noise_levels,
        AOM_PLANE_Y,
        num_planes - 1,
        (*(*cm).seq_params).bit_depth as i32,
        NOISE_ESTIMATION_EDGE_THRESHOLD,
    );
    let cur_ft = (*gf_group).frame_type[usize::from((*cpi).gf_frame_index)];
    let q = av1_convert_qindex_to_q(
        core::select_tf_qindex(
            &*(&raw const (*cpi).oxcf.rc_cfg),
            &*(&raw const (*ppi).p_rc.avg_frame_qindex),
            cur_ft,
        ),
        (*(*cm).seq_params).bit_depth,
    ) as i32;
    let stats = (*cpi)
        .twopass_frame
        .stats_in
        .offset(-isize::from((*cpi).rc.frames_since_key == 0));
    let (s_start, s_end) = (
        (*(*ppi).twopass.stats_buf_ctx).stats_in_start as *const FIRSTPASS_STATS,
        (*(*ppi).twopass.stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS,
    );
    let (max_before, max_after, accu0, accu1) = core::compute_accu_cor_coeffs(
        max_b0,
        max_a0,
        |i| {
            let p = stats.offset((filter_idx_la + i) as isize);
            (p < s_end).then(|| (*p).cor_coeff)
        },
        |i| {
            let p = stats.offset((filter_idx_la - i + 1) as isize);
            (p > s_start).then(|| (*p).cor_coeff)
        },
    );
    let mut nf = (*cpi).oxcf.algo_cfg.arnr_max_frames.max(1);
    nf = (nf
        + core::compute_adjust_num(
            nf,
            update_type,
            q,
            (*cpi).sf.hl_sf.adjust_num_frames_for_arf_filtering,
            (*cpi).rc.frames_since_key,
            *noise_levels,
        ))
    .min(la_depth);
    let gfu_boost = if u32::from(frame_type) == KEY_FRAME {
        0
    } else {
        av1_calc_arf_boost(
            &raw mut (*ppi).twopass,
            &raw mut (*cpi).twopass_frame,
            &raw mut (*ppi).p_rc,
            &raw mut (*cpi).frame_info,
            filter_idx_la,
            max_before,
            max_after,
            ptr::null_mut(),
            ptr::null_mut(),
            0,
            u32::from((*cpi).oxcf.mode) != REALTIME,
        )
    };
    let (num_before, num_after) = core::compute_filter_window_counts(
        nf,
        frame_type,
        update_type,
        is_fwd_kf,
        max_before,
        max_after,
        gfu_boost,
        accu0,
        accu1,
    );
    let num_frames = num_before + 1 + num_after;
    for f in 0..num_frames {
        let b = av1_lookahead_peek(
            (*ppi).lookahead,
            f - num_before + filter_idx_la,
            (*cpi).compressor_stage,
        );
        core::assert_tf_buf_non_null(!b.is_null());
        *frames.offset(f as isize) = &raw mut (*b).img;
    }
    ((*tf_ctx).num_frames, (*tf_ctx).filter_frame_idx) = (num_frames, num_before);
    core::assert_tf_ctx_valid(
        *frames.offset(num_before as isize) == to_filter.cast_mut(),
        num_frames,
        num_before,
    );
    let (sp, mbd) = ((*cm).seq_params, &raw mut (*cpi).td.mb.e_mbd);
    av1_setup_src_planes(
        &raw mut (*cpi).td.mb,
        to_filter,
        0,
        0,
        num_planes,
        (*sp).sb_size,
    );
    av1_setup_block_planes(mbd, (*sp).subsampling_x, (*sp).subsampling_y, num_planes);
    let (fw, fh) = (
        (**frames).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (**frames).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
    );
    av1_setup_scale_factors_for_frame(&raw mut (*tf_ctx).sf, fw, fh, fw, fh);
    let (num_pels, mb_rows, mb_cols, hbd) = core::compute_tf_ctx_dims(
        (*to_filter).flags,
        (*to_filter).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*to_filter).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        &*mbd,
        num_planes as usize,
    );
    (
        (*tf_ctx).num_pels,
        (*tf_ctx).mb_rows,
        (*tf_ctx).mb_cols,
        (*tf_ctx).is_highbitdepth,
        (*tf_ctx).q_factor,
    ) = (num_pels, mb_rows, mb_cols, hbd, q);
    if !tf_alloc_and_reset_data(tf_data, num_pels, hbd) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating temporal filter data\0".as_ptr().cast(),
        );
    }
    if (*cpi).mt_info.num_workers > 1 {
        av1_tf_do_filtering_mt(cpi);
    } else {
        core::assert_tf_num_planes(num_planes);
        let (mut in_buf, mut in_mi) = ([ptr::null_mut::<u8>(); 3], ptr::null_mut());
        tf_save_state(mbd, &raw mut in_mi, in_buf.as_mut_ptr(), num_planes);
        tf_setup_macroblockd(mbd, tf_data, &raw const (*tf_ctx).sf);
        for mb_row in 0..mb_rows {
            av1_tf_do_filtering_row(cpi, &raw mut (*cpi).td, mb_row);
        }
        tf_restore_state(mbd, in_mi, in_buf.as_mut_ptr(), num_planes);
    }
    if compute_diff != 0 {
        *frame_diff = (*tf_data).diff;
    }
    tf_dealloc_data(tf_data, hbd);
}

// SAFETY: caller guarantees `oxcf` points to an initialized `AV1EncoderConfig`.
pub unsafe extern "C-unwind" fn av1_is_temporal_filter_on(oxcf: *const AV1EncoderConfig) -> i32 {
    core::is_temporal_filter_on(
        (*oxcf).algo_cfg.arnr_max_frames,
        (*oxcf).gf_cfg.lag_in_frames,
    )
}

// SAFETY: caller guarantees `tf_info` is valid and `cpi` has initialized
// `oxcf` and `common.seq_params`.
pub unsafe extern "C-unwind" fn av1_tf_info_alloc(
    tf_info: *mut TEMPORAL_FILTER_INFO,
    cpi: *const AV1_COMP,
) -> bool {
    let oxcf = &raw const (*cpi).oxcf;
    (*tf_info).is_temporal_filter_on = av1_is_temporal_filter_on(oxcf);
    if (*tf_info).is_temporal_filter_on == 0 {
        return true;
    }
    let (cm, bufs) = (
        &raw const (*cpi).common,
        (&raw mut (*tf_info).tf_buf).cast::<YV12_BUFFER_CONFIG>(),
    );
    let sp = (*cm).seq_params;
    for i in 0..TF_INFO_BUF_COUNT as isize {
        if aom_realloc_frame_buffer(
            bufs.offset(i),
            (*oxcf).frm_dim_cfg.width,
            (*oxcf).frm_dim_cfg.height,
            (*sp).subsampling_x,
            (*sp).subsampling_y,
            i32::from((*sp).use_highbitdepth),
            (*oxcf).border_in_pixels,
            (*cm).features.byte_alignment,
            ptr::null_mut(),
            None,
            ptr::null_mut(),
            (*cpi).alloc_pyramid,
            0,
        ) != 0
        {
            return false;
        }
    }
    true
}

// SAFETY: caller guarantees `tf_info` points to an initialized
// `TEMPORAL_FILTER_INFO`.
pub unsafe extern "C-unwind" fn av1_tf_info_free(tf_info: *mut TEMPORAL_FILTER_INFO) {
    if (*tf_info).is_temporal_filter_on == 0 {
        return;
    }
    let bufs = (&raw mut (*tf_info).tf_buf).cast::<YV12_BUFFER_CONFIG>();
    for i in 0..TF_INFO_BUF_COUNT as isize {
        aom_free_frame_buffer(bufs.offset(i));
    }
    aom_free_frame_buffer(&raw mut (*tf_info).tf_buf_second_arf);
}

// SAFETY: caller guarantees `tf_info` is writable.
pub unsafe extern "C-unwind" fn av1_tf_info_reset(tf_info: *mut TEMPORAL_FILTER_INFO) {
    (
        (*tf_info).tf_buf_valid,
        (*tf_info).tf_buf_gf_index,
        (*tf_info).tf_buf_display_index_offset,
    ) = ([0; 2], [0; 2], [0; 2]);
}

// SAFETY: caller guarantees `tf_info`, `cpi`, and `gf_group` are valid on the
// main thread.
pub unsafe extern "C-unwind" fn av1_tf_info_filtering(
    tf_info: *mut TEMPORAL_FILTER_INFO,
    cpi: *mut AV1_COMP,
    gf_group: *const GF_GROUP,
) {
    if (*tf_info).is_temporal_filter_on == 0 {
        return;
    }
    let (cm, gf) = (&raw const (*cpi).common, &*gf_group);
    let (bufs, diffs) = (
        (&raw mut (*tf_info).tf_buf).cast::<YV12_BUFFER_CONFIG>(),
        (&raw mut (*tf_info).frame_diff).cast::<FRAME_DIFF>(),
    );
    let (mut valid, mut gfi, mut disp) = (
        (*tf_info).tf_buf_valid,
        (*tf_info).tf_buf_gf_index,
        (*tf_info).tf_buf_display_index_offset,
    );
    core::tf_info_filtering_core(
        gf.size,
        |idx| core::tf_info_gf_entry(gf, idx),
        &mut valid,
        &mut gfi,
        &mut disp,
        |bi, la_idx, gf_idx| {
            let out_buf = bufs.add(bi);
            av1_temporal_filter(cpi, la_idx, gf_idx, diffs.add(bi), out_buf);
            aom_extend_frame_borders_c(out_buf, av1_num_planes(cm));
        },
    );
    (
        (*tf_info).tf_buf_valid,
        (*tf_info).tf_buf_gf_index,
        (*tf_info).tf_buf_display_index_offset,
    ) = (valid, gfi, disp);
}

// SAFETY: caller guarantees `tf_info` is initialized and `frame_diff` is
// writable whenever a matching valid buffer exists.
pub unsafe extern "C-unwind" fn av1_tf_info_get_filtered_buf(
    tf_info: *mut TEMPORAL_FILTER_INFO,
    gf_index: i32,
    frame_diff: *mut FRAME_DIFF,
) -> *mut YV12_BUFFER_CONFIG {
    match core::tf_info_find_buf(&*tf_info, gf_index) {
        Some((i, diff)) => {
            *frame_diff = diff;
            (&raw mut (*tf_info).tf_buf)
                .cast::<YV12_BUFFER_CONFIG>()
                .add(i)
        }
        None => ptr::null_mut(),
    }
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn estimate_noise_constant_and_noisy_planes() {
        let flat = vec![128_u8; 16 * 16];
        let noise_flat =
            unsafe { av1_estimate_noise_from_single_plane_c(flat.as_ptr(), 16, 16, 16, 50) };
        assert_eq!(noise_flat, 0.0);

        let mut noisy8 = vec![128_u8; 16 * 16];
        let mut noisy16 = vec![512_u16; 16 * 16];
        for i in 0..16 {
            for j in 0..16 {
                let d = if (i + j) % 2 == 0 { 1i32 } else { -1i32 };
                noisy8[i * 16 + j] = (128 + d) as u8;
                noisy16[i * 16 + j] = (512 + d * 4) as u16;
            }
        }
        let n8 = unsafe { av1_estimate_noise_from_single_plane_c(noisy8.as_ptr(), 16, 16, 16, 50) };
        let n10 = unsafe {
            av1_highbd_estimate_noise_from_single_plane_c(noisy16.as_ptr(), 16, 16, 16, 10, 50)
        };
        assert!(n8 > 0.0);
        assert!((n8 - n10).abs() < 1e-12);
        // Tiny image (< 3x3) returns -1.0 without dereferencing.
        assert_eq!(
            unsafe { av1_estimate_noise_from_single_plane_c(ptr::null(), 2, 2, 2, 50) },
            -1.0
        );
    }

    #[test]
    fn normalize_filtered_row_writes_uninit_dst_and_rounds_accurately() {
        let acc = [100u32 * 256, 200u32 * 10 + 5, 50u32 * 1000];
        let cnt = [256u16, 10u16, 1000u16];
        let mut dst = [MaybeUninit::<u8>::uninit(); 3];
        let divu_consts = unsafe { &*(&raw const OD_DIVU_SMALL_CONSTS) };
        core::normalize_filtered_row_u8(&acc, &cnt, &mut dst, divu_consts);
        let out = [
            unsafe { dst[0].assume_init() },
            unsafe { dst[1].assume_init() },
            unsafe { dst[2].assume_init() },
        ];
        assert_eq!(out, [100, 201, 50]);
    }

    #[test]
    fn block_partition_merges_uniform_subblocks() {
        let block_mv = MV { row: 8, col: -8 };
        let mid_mvs = [MV { row: 4, col: 4 }; 4];
        let mid_mses = [10; 4];
        let mut sub_mvs = [MV { row: 1, col: 1 }; 16];
        let mut sub_mses = [10; 16];
        core::tf_determine_block_partition(
            block_mv,
            10,
            &mid_mvs,
            &mid_mses,
            &mut sub_mvs,
            &mut sub_mses,
        );
        assert!(sub_mvs.iter().all(|mv| mv.row == 8 && mv.col == -8));
        assert!(sub_mses.iter().all(|&m| m == 10));
    }

    #[test]
    fn concurrent_tf_normalize_disjoint_rows_miri_safe() {
        struct SyncPtr<T>(*mut T);
        unsafe impl<T> Send for SyncPtr<T> {}
        unsafe impl<T> Sync for SyncPtr<T> {}

        let stride = 64usize;
        let mut out_plane = vec![MaybeUninit::<u8>::uninit(); 128 * stride];
        let mut yuv: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        unsafe {
            yuv.c2rust_unnamed_4.buffers[0] = out_plane.as_mut_ptr().cast::<u8>();
            yuv.c2rust_unnamed_3.strides[0] = stride as i32;
        }

        let mut mbd: MACROBLOCKD = unsafe { ::core::mem::zeroed() };
        mbd.plane[0].subsampling_x = 0;
        mbd.plane[0].subsampling_y = 0;

        let yuv_ptr = SyncPtr(&raw mut yuv);
        let mbd_ptr = SyncPtr(&raw mut mbd);

        let acc0 = vec![42u32 * 256; 64 * 64];
        let cnt0 = vec![256u16; 64 * 64];
        let acc1 = vec![99u32 * 256; 64 * 64];
        let cnt1 = vec![256u16; 64 * 64];

        std::thread::scope(|s| {
            let y0 = &yuv_ptr;
            let m0 = &mbd_ptr;
            let y1 = &yuv_ptr;
            let m1 = &mbd_ptr;
            s.spawn(move || unsafe {
                tf_normalize_filtered_frame(
                    m0.0,
                    BLOCK_64X64,
                    0,
                    0,
                    1,
                    acc0.as_ptr(),
                    cnt0.as_ptr(),
                    y0.0,
                );
            });
            s.spawn(move || unsafe {
                tf_normalize_filtered_frame(
                    m1.0,
                    BLOCK_64X64,
                    1,
                    0,
                    1,
                    acc1.as_ptr(),
                    cnt1.as_ptr(),
                    y1.0,
                );
            });
        });

        for row in 0..64 {
            assert_eq!(unsafe { out_plane[row * stride].assume_init() }, 42);
        }
        for row in 64..128 {
            assert_eq!(unsafe { out_plane[row * stride].assume_init() }, 99);
        }
    }
}
