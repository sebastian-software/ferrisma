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
use crate::av1::common::common_data::{
    av1_ss_size_lookup, block_size_high, block_size_wide, mi_size_high_log2, mi_size_wide_log2,
};
use crate::av1::common::convolve::get_conv_params;
use crate::av1::common::filter::av1_broadcast_interp_filter;
use crate::av1::common::mv::{get_fullmv_from_mv, get_mv_from_fullmv, kZeroMv};
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::reconinter::av1_init_inter_params;
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::encoder::encodeframe::av1_setup_src_planes;
use crate::av1::encoder::encoder::{cond_cost_list, get_num_blocks};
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
use crate::platform::{c_assert, Aligned32};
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
    use crate::av1::common::common_data::{block_size_high, block_size_wide};
    use crate::av1::encoder::encoder::get_num_blocks;
    use crate::av1::encoder::types::*;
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

// SAFETY: caller guarantees `cpi` is valid for shared reads, `mb` and output
// arrays belong to the current worker thread, and frames have equal `y_stride`.
unsafe fn subblock_motion_search(
    cpi: *mut AV1_COMP,
    mb: *mut MACROBLOCK,
    frame_to_filter: *const YV12_BUFFER_CONFIG,
    ref_frame: *const YV12_BUFFER_CONFIG,
    tf_block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    subblock_size: BLOCK_SIZE,
    idx: usize,
    subblock_ofst_i: i32,
    subblock_ofst_j: i32,
    full_ms_params: *mut FULLPEL_MOTION_SEARCH_PARAMS,
    ms_params: *mut SUBPEL_MOTION_SEARCH_PARAMS,
    ref_mv: *const MV,
    start_mv: FULLPEL_MV,
    search_site_cfg: *const search_site_config,
    search_method: SEARCH_METHODS,
    mv_cost_type: MV_COST_TYPE,
    step_param: i32,
    subpel_ms_type: SUBPEL_SEARCH_TYPE,
    subblock_mvs: &mut [MV],
    subblock_mses: &mut [i32],
    best_mv_stats: *mut FULLPEL_MV_STATS,
    q: i32,
) {
    let mbd = &raw mut (*mb).e_mbd;
    let mb_height = i32::from(block_size_high[tf_block_size as usize]);
    let mb_width = i32::from(block_size_wide[tf_block_size as usize]);
    let mi_h = i32::from(mi_size_high_log2[tf_block_size as usize]);
    let mi_w = i32::from(mi_size_wide_log2[tf_block_size as usize]);
    let y_stride = (*frame_to_filter).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    c_assert!(
        y_stride == (*ref_frame).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        c"y_stride == ref_frame->y_stride",
        c"upstream/aom/av1/encoder/temporal_filter.c",
        74,
        c"subblock_motion_search"
    );
    let y_offset = mb_row * mb_height * y_stride + mb_col * mb_width;
    let subblock_height = i32::from(block_size_high[subblock_size as usize]);
    let subblock_width = i32::from(block_size_wide[subblock_size as usize]);
    let subblock_pels = subblock_height * subblock_width;
    let mut best_mv = int_mv { as_int: 0 };
    let mut sse = 0u32;
    let mut distortion = 0i32;
    let mut cost_list = [0i32; 5];

    av1_set_mv_row_limits(
        &raw const (*cpi).common.mi_params,
        &raw mut (*mb).mv_limits,
        (mb_row << mi_h) + (subblock_ofst_i >> MI_SIZE_LOG2),
        subblock_height >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    av1_set_mv_col_limits(
        &raw const (*cpi).common.mi_params,
        &raw mut (*mb).mv_limits,
        (mb_col << mi_w) + (subblock_ofst_j >> MI_SIZE_LOG2),
        subblock_width >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );

    let boffset = subblock_ofst_i * y_stride + subblock_ofst_j;
    (*mb).plane[0].src.buf = (*frame_to_filter)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer
        .offset((y_offset + boffset) as isize);
    (*mbd).plane[0].pre[0].buf = (*ref_frame)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer
        .offset((y_offset + boffset) as isize);

    av1_make_default_fullpel_ms_params(
        full_ms_params,
        cpi,
        mb,
        subblock_size,
        ref_mv,
        start_mv,
        search_site_cfg,
        search_method,
        0,
    );
    (*full_ms_params).run_mesh_search = 1;
    (*full_ms_params).mv_cost_params.mv_cost_type = mv_cost_type;
    if u32::from((*cpi).sf.mv_sf.prune_mesh_search) == PRUNE_MESH_SEARCH_LVL_1 {
        (*full_ms_params).prune_mesh_search = i32::from(q > 20);
        (*full_ms_params).mesh_search_mv_diff_threshold = 2;
    }
    av1_full_pixel_search(
        start_mv,
        full_ms_params,
        step_param,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut best_mv.as_fullmv,
        best_mv_stats,
        ptr::null_mut(),
    );

    av1_make_default_subpel_ms_params(
        ms_params,
        cpi,
        mb,
        subblock_size,
        ref_mv,
        cost_list.as_mut_ptr(),
    );
    (*ms_params).forced_stop = EIGHTH_PEL as SUBPEL_FORCE_STOP;
    (*ms_params).var_params.subpel_search_type = subpel_ms_type;
    (*ms_params).mv_cost_params.mv_cost_type = MV_COST_NONE as MV_COST_TYPE;
    (*best_mv_stats).err_cost = 0;
    let subpel_start_mv = get_mv_from_fullmv(&raw mut best_mv.as_fullmv);
    c_assert!(
        av1_is_subpelmv_in_range(&raw mut (*ms_params).mv_limits, subpel_start_mv) != 0,
        c"av1_is_subpelmv_in_range(&ms_params->mv_limits, subpel_start_mv)",
        c"upstream/aom/av1/encoder/temporal_filter.c",
        126,
        c"subblock_motion_search"
    );
    let error = (*cpi)
        .mv_search_params
        .find_fractional_mv_step
        .expect("non-null function pointer")(
        &raw mut (*mb).e_mbd,
        &raw mut (*cpi).common,
        ms_params,
        subpel_start_mv,
        best_mv_stats,
        &raw mut best_mv.as_mv,
        &raw mut distortion,
        &raw mut sse,
        ptr::null_mut(),
    ) as u32;
    subblock_mses[idx] = error
        .wrapping_add((subblock_pels >> 1) as u32)
        .wrapping_div(subblock_pels as u32) as i32;
    subblock_mvs[idx] = best_mv.as_mv;
}

// SAFETY: caller guarantees `cpi` is valid for shared reads with initialized
// `ppi->gf_group` and `common.seq_params`.
unsafe fn get_q(cpi: *const AV1_COMP) -> i32 {
    let gf_group = &raw const (*(*cpi).ppi).gf_group;
    let frame_type = (*gf_group).frame_type[usize::from((*cpi).gf_frame_index)];
    let bit_depth = (*(*cpi).common.seq_params).bit_depth;
    let qindex = if (*cpi).oxcf.rc_cfg.mode == AOM_Q {
        (*cpi).oxcf.rc_cfg.cq_level
    } else {
        (*(*cpi).ppi).p_rc.avg_frame_qindex[usize::from(frame_type)]
    };
    av1_convert_qindex_to_q(qindex, bit_depth) as i32
}

// SAFETY: caller guarantees `cpi` is valid for shared reads, `mb` is owned by
// the current worker thread, and `frame_to_filter`/`ref_frame` share `y_stride`
// and `y_width`.
unsafe fn tf_motion_search(
    cpi: *mut AV1_COMP,
    mb: *mut MACROBLOCK,
    frame_to_filter: *const YV12_BUFFER_CONFIG,
    ref_frame: *const YV12_BUFFER_CONFIG,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    ref_mv: &mut MV,
    allow_me_for_sub_blks: bool,
    subblock_mvs: &mut [MV; 16],
    subblock_mses: &mut [i32; 16],
    is_dc_diff_large: &mut i32,
    is_low_cntras: &mut i32,
) {
    let min_frame_size = (*cpi).common.width.min((*cpi).common.height);
    let mb_height = i32::from(block_size_high[block_size as usize]);
    let mb_width = i32::from(block_size_wide[block_size as usize]);
    let mb_pels = mb_height * mb_width;
    let y_stride = (*frame_to_filter).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let src_width = (*frame_to_filter).c2rust_unnamed.c2rust_unnamed.y_width;
    let ref_width = (*ref_frame).c2rust_unnamed.c2rust_unnamed.y_width;
    c_assert!(
        y_stride == (*ref_frame).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        c"y_stride == ref_frame->y_stride",
        c"upstream/aom/av1/encoder/temporal_filter.c",
        246,
        c"tf_motion_search"
    );
    c_assert!(
        src_width == ref_width,
        c"src_width == ref_width",
        c"upstream/aom/av1/encoder/temporal_filter.c",
        247,
        c"tf_motion_search"
    );

    let y_offset = mb_row * mb_height * y_stride + mb_col * mb_width;
    let mbd = &raw mut (*mb).e_mbd;
    let ori_src_buf = (*mb).plane[0].src;
    let ori_pre_buf = (*mbd).plane[0].pre[0];

    let mut full_ms_params: FULLPEL_MOTION_SEARCH_PARAMS = ::core::mem::zeroed();
    let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS = ::core::mem::zeroed();
    let step_param = av1_init_search_range(
        (*frame_to_filter)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            .max(
                (*frame_to_filter)
                    .c2rust_unnamed_2
                    .c2rust_unnamed
                    .y_crop_height,
            ),
    );
    let subpel_search_type = USE_8_TAPS as SUBPEL_SEARCH_TYPE;
    let force_integer_mv = i32::from((*cpi).common.features.cur_frame_force_integer_mv);
    let mv_cost_type = (if min_frame_size >= 720 {
        MV_COST_L1_HDRES
    } else if min_frame_size >= 480 {
        MV_COST_L1_MIDRES
    } else {
        MV_COST_L1_LOWRES
    }) as MV_COST_TYPE;
    let mut start_mv = get_fullmv_from_mv(ref_mv);
    let baseline_mv = kZeroMv;

    (*mb).plane[0].src.buf = (*frame_to_filter)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer
        .offset(y_offset as isize);
    (*mb).plane[0].src.stride = y_stride;
    (*mb).plane[0].src.width = src_width;
    (*mbd).plane[0].pre[0].buf = (*ref_frame)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer
        .offset(y_offset as isize);
    (*mbd).plane[0].pre[0].stride = y_stride;
    (*mbd).plane[0].pre[0].width = ref_width;
    (*mbd).mi_row = mb_row * (mb_height / i32::from(block_size_high[BLOCK_4X4 as usize]));
    (*mbd).mi_col = mb_col * (mb_width / i32::from(block_size_wide[BLOCK_4X4 as usize]));
    *is_dc_diff_large = 0;
    *is_low_cntras = 0;

    let search_method = NSTEP as SEARCH_METHODS;
    let search_site_cfg = av1_get_search_site_config(cpi, mb, search_method);
    let mut sse = 0u32;
    let mut distortion = 0i32;
    let mut cost_list = [0i32; 5];
    let is_high_bitdepth = is_cur_buf_hbd(mbd);
    let mut src_var = i64::from(i32::MAX);
    if (*cpi).oxcf.algo_cfg.sharpness != 0 {
        let dclevel = Aligned32([0u16; 16384]);
        let dclevel_ptr = if is_high_bitdepth != 0 {
            ((dclevel.0.as_ptr() as usize) >> 1) as *const u8
        } else {
            dclevel.0.as_ptr().cast::<u8>()
        };
        src_var = i64::from((*(*cpi).ppi).fn_ptr[block_size as usize]
            .vf
            .expect("non-null function pointer")(
            (*mb).plane[0].src.buf,
            y_stride,
            dclevel_ptr,
            mb_width,
            &raw mut sse,
        ));
    }

    let mut best_mv = int_mv { as_int: 0 };
    let mut best_mv_stats = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    let mut midblock_mses = [i32::MAX; 4];
    let mut midblock_mvs = [kZeroMv; 4];

    av1_set_mv_row_limits(
        &raw const (*cpi).common.mi_params,
        &raw mut (*mb).mv_limits,
        mb_row << i32::from(mi_size_high_log2[block_size as usize]),
        mb_height >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    av1_set_mv_col_limits(
        &raw const (*cpi).common.mi_params,
        &raw mut (*mb).mv_limits,
        mb_col << i32::from(mi_size_wide_log2[block_size as usize]),
        mb_width >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    let q = get_q(cpi);
    av1_make_default_fullpel_ms_params(
        &raw mut full_ms_params,
        cpi,
        mb,
        block_size,
        &raw const baseline_mv,
        start_mv,
        search_site_cfg,
        search_method,
        0,
    );
    full_ms_params.run_mesh_search = 1;
    full_ms_params.mv_cost_params.mv_cost_type = mv_cost_type;
    if u32::from((*cpi).sf.mv_sf.prune_mesh_search) == PRUNE_MESH_SEARCH_LVL_1 {
        full_ms_params.prune_mesh_search = i32::from(q > 20);
        full_ms_params.mesh_search_mv_diff_threshold = 2;
    }
    av1_full_pixel_search(
        start_mv,
        &raw mut full_ms_params,
        step_param,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut best_mv.as_fullmv,
        &raw mut best_mv_stats,
        ptr::null_mut(),
    );

    let (block_mse, block_mv) = if force_integer_mv == 1 {
        let mv_row = i32::from(best_mv.as_mv.row);
        let mv_col = i32::from(best_mv.as_mv.col);
        best_mv.as_mv.row = (mv_row * 8) as i16;
        best_mv.as_mv.col = (mv_col * 8) as i16;
        let mv_offset = mv_row * y_stride + mv_col;
        let error = (*(*cpi).ppi).fn_ptr[block_size as usize]
            .vf
            .expect("non-null function pointer")(
            (*ref_frame)
                .c2rust_unnamed_4
                .c2rust_unnamed
                .y_buffer
                .offset((y_offset + mv_offset) as isize),
            y_stride,
            (*frame_to_filter)
                .c2rust_unnamed_4
                .c2rust_unnamed
                .y_buffer
                .offset(y_offset as isize),
            y_stride,
            &raw mut sse,
        );
        if src_var <= 2 * i64::from(error) {
            *is_low_cntras = 1;
        }
        (
            error
                .wrapping_add((mb_pels >> 1) as u32)
                .wrapping_div(mb_pels as u32) as i32,
            best_mv.as_mv,
        )
    } else {
        av1_make_default_subpel_ms_params(
            &raw mut ms_params,
            cpi,
            mb,
            block_size,
            &raw const baseline_mv,
            cost_list.as_mut_ptr(),
        );
        ms_params.forced_stop = EIGHTH_PEL as SUBPEL_FORCE_STOP;
        ms_params.var_params.subpel_search_type = subpel_search_type;
        ms_params.mv_cost_params.mv_cost_type = MV_COST_NONE as MV_COST_TYPE;
        best_mv_stats.err_cost = 0;
        let subpel_start_mv = get_mv_from_fullmv(&raw mut best_mv.as_fullmv);
        c_assert!(
            av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, subpel_start_mv) != 0,
            c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
            c"upstream/aom/av1/encoder/temporal_filter.c",
            375,
            c"tf_motion_search"
        );
        let error = (*cpi)
            .mv_search_params
            .find_fractional_mv_step
            .expect("non-null function pointer")(
            &raw mut (*mb).e_mbd,
            &raw mut (*cpi).common,
            &raw mut ms_params,
            subpel_start_mv,
            &raw mut best_mv_stats,
            &raw mut best_mv.as_mv,
            &raw mut distortion,
            &raw mut sse,
            ptr::null_mut(),
        ) as u32;
        let b_mse = error
            .wrapping_add((mb_pels >> 1) as u32)
            .wrapping_div(mb_pels as u32) as i32;
        let b_mv = best_mv.as_mv;
        *ref_mv = b_mv;
        *is_dc_diff_large = i32::from(50u32.wrapping_mul(error) < sse);
        if src_var <= 2 * i64::from(distortion) {
            *is_low_cntras = 1;
        }
        if allow_me_for_sub_blks {
            let midblock_size = av1_ss_size_lookup[block_size as usize][1][1];
            let midblock_height = i32::from(block_size_high[midblock_size as usize]);
            let midblock_width = i32::from(block_size_wide[midblock_size as usize]);
            let mut midblock_idx = 0usize;
            let mut i = 0i32;
            while i < mb_height {
                let mut j = 0i32;
                while j < mb_width {
                    start_mv = get_fullmv_from_mv(ref_mv);
                    subblock_motion_search(
                        cpi,
                        mb,
                        frame_to_filter,
                        ref_frame,
                        block_size,
                        mb_row,
                        mb_col,
                        midblock_size,
                        midblock_idx,
                        i,
                        j,
                        &raw mut full_ms_params,
                        &raw mut ms_params,
                        &raw const baseline_mv,
                        start_mv,
                        search_site_cfg,
                        search_method,
                        mv_cost_type,
                        step_param,
                        subpel_search_type,
                        &mut midblock_mvs,
                        &mut midblock_mses,
                        &raw mut best_mv_stats,
                        q,
                    );
                    let subblock_size = av1_ss_size_lookup[midblock_size as usize][1][1];
                    let subblock_height = i32::from(block_size_high[subblock_size as usize]);
                    let subblock_width = i32::from(block_size_wide[subblock_size as usize]);
                    start_mv = get_fullmv_from_mv(&raw const midblock_mvs[midblock_idx]);
                    let mut bidx = midblock_idx * 4;
                    let mut bi = 0i32;
                    while bi < midblock_height {
                        let mut bj = 0i32;
                        while bj < midblock_width {
                            subblock_motion_search(
                                cpi,
                                mb,
                                frame_to_filter,
                                ref_frame,
                                block_size,
                                mb_row,
                                mb_col,
                                subblock_size,
                                bidx,
                                i + bi,
                                j + bj,
                                &raw mut full_ms_params,
                                &raw mut ms_params,
                                &raw const baseline_mv,
                                start_mv,
                                search_site_cfg,
                                search_method,
                                mv_cost_type,
                                step_param,
                                subpel_search_type,
                                subblock_mvs,
                                subblock_mses,
                                &raw mut best_mv_stats,
                                q,
                            );
                            bidx += 1;
                            bj += subblock_width;
                        }
                        bi += subblock_height;
                    }
                    midblock_idx += 1;
                    j += midblock_width;
                }
                i += midblock_height;
            }
        }
        (b_mse, b_mv)
    };

    (*mb).plane[0].src = ori_src_buf;
    (*mbd).plane[0].pre[0] = ori_pre_buf;

    if allow_me_for_sub_blks {
        core::tf_determine_block_partition(
            block_mv,
            block_mse,
            &midblock_mvs,
            &midblock_mses,
            subblock_mvs,
            subblock_mses,
        );
    } else {
        subblock_mvs.fill(block_mv);
        subblock_mses.fill(block_mse);
    }

    let thresh = if min_frame_size >= 720 { 12 } else { 3 };
    if block_mse > (thresh << ((*mbd).bd - 8)) {
        *ref_mv = kZeroMv;
    }
}

// SAFETY: caller guarantees `ref_frame`, `mbd`, `scale`, `subblock_mvs` (16 entries),
// and `pred` (sized for all planes of `block_size`, `CONVERT_TO_BYTEPTR`-encoded
// for HBD) are valid for the worker thread.
unsafe fn tf_build_predictor(
    ref_frame: *const YV12_BUFFER_CONFIG,
    mbd: *const MACROBLOCKD,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    num_planes: i32,
    scale: *const scale_factors,
    subblock_mvs: &[MV; 16],
    pred: *mut u8,
) {
    let mb_height = i32::from(block_size_high[block_size as usize]);
    let mb_width = i32::from(block_size_wide[block_size as usize]);
    let mb_y = mb_height * mb_row;
    let mb_x = mb_width * mb_col;
    let bit_depth = (*mbd).bd;
    let is_high_bitdepth = i32::from(((*ref_frame).flags & YV12_FLAG_HIGHBITDEPTH) != 0);
    let interp_filters = av1_broadcast_interp_filter(MULTITAP_SHARP2);
    let mut plane_offset = 0i32;

    for plane in 0..num_planes {
        let subsampling_y = (*mbd).plane[plane as usize].subsampling_y;
        let subsampling_x = (*mbd).plane[plane as usize].subsampling_x;
        let plane_h = mb_height >> subsampling_y;
        let plane_w = mb_width >> subsampling_x;
        let plane_y = mb_y >> subsampling_y;
        let plane_x = mb_x >> subsampling_x;
        let h32 = plane_h >> 1;
        let w32 = plane_w >> 1;
        let h16 = plane_h >> 2;
        let w16 = plane_w >> 2;
        let dim_idx = usize::from(plane != 0);
        let ref_buf = buf_2d {
            buf: ptr::null_mut(),
            buf0: (*ref_frame).c2rust_unnamed_4.buffers[plane as usize],
            width: (*ref_frame).c2rust_unnamed.widths[dim_idx],
            height: (*ref_frame).c2rust_unnamed_0.heights[dim_idx],
            stride: (*ref_frame).c2rust_unnamed_3.strides[dim_idx],
        };
        let sub_y = [0, 0, h32, h32];
        let sub_x = [0, w32, 0, w32];

        for idx in 0..4usize {
            let mut subblock_idx = idx * 4;
            let mut i = 0i32;
            while i < h32 {
                let mut j = 0i32;
                while j < w32 {
                    let mv = subblock_mvs[subblock_idx];
                    subblock_idx += 1;
                    let y = plane_y + sub_y[idx] + i;
                    let x = plane_x + sub_x[idx] + j;
                    let mut inter_pred_params: InterPredParams = ::core::mem::zeroed();
                    av1_init_inter_params(
                        &raw mut inter_pred_params,
                        w16,
                        h16,
                        y,
                        x,
                        subsampling_x,
                        subsampling_y,
                        bit_depth,
                        is_high_bitdepth,
                        0,
                        scale,
                        &raw const ref_buf,
                        interp_filters,
                    );
                    inter_pred_params.conv_params = get_conv_params(0, plane, bit_depth);
                    av1_enc_build_one_inter_predictor(
                        pred.offset(
                            (plane_offset + (sub_y[idx] + i) * plane_w + sub_x[idx] + j) as isize,
                        ),
                        plane_w,
                        &raw const mv,
                        &raw mut inter_pred_params,
                    );
                    j += w16;
                }
                i += h16;
            }
        }
        plane_offset += plane_h * plane_w;
    }
}

// SAFETY: caller guarantees `ref_frame`, `mbd`, `accum`, and `count` are valid
// for the worker's block (`accum`/`count` initialized and sized for all planes
// of `block_size`).
unsafe fn tf_apply_temporal_filter_self(
    ref_frame: *const YV12_BUFFER_CONFIG,
    mbd: *const MACROBLOCKD,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    num_planes: i32,
    accum: *mut u32,
    count: *mut u16,
) {
    let mb_height = i32::from(block_size_high[block_size as usize]);
    let mb_width = i32::from(block_size_wide[block_size as usize]);
    let is_high_bitdepth = is_cur_buf_hbd(mbd) != 0;
    let mut plane_offset = 0usize;

    for plane in 0..num_planes as usize {
        let subsampling_y = (*mbd).plane[plane].subsampling_y;
        let subsampling_x = (*mbd).plane[plane].subsampling_x;
        let h = (mb_height >> subsampling_y) as usize;
        let w = (mb_width >> subsampling_x) as usize;
        let frame_stride = (*ref_frame).c2rust_unnamed_3.strides
            [usize::from(plane != AOM_PLANE_Y as usize)] as usize;
        let frame_offset = (mb_row as usize) * h * frame_stride + (mb_col as usize) * w;
        let buf_len = (h - 1) * frame_stride + w;
        let plane_pels = h * w;
        let acc_slice = ::core::slice::from_raw_parts_mut(accum.add(plane_offset), plane_pels);
        let cnt_slice = ::core::slice::from_raw_parts_mut(count.add(plane_offset), plane_pels);
        let buf8 = (*ref_frame).c2rust_unnamed_4.buffers[plane];

        if is_high_bitdepth {
            let ref16 = ::core::slice::from_raw_parts(
                (CONVERT_TO_SHORTPTR(buf8) as *const u16).add(frame_offset),
                buf_len,
            );
            core::apply_temporal_filter_self_plane_u16(
                ref16,
                frame_stride,
                h,
                w,
                acc_slice,
                cnt_slice,
            );
        } else {
            let ref8 = ::core::slice::from_raw_parts(buf8.add(frame_offset), buf_len);
            core::apply_temporal_filter_self_plane_u8(
                ref8,
                frame_stride,
                h,
                w,
                acc_slice,
                cnt_slice,
            );
        }
        plane_offset += plane_pels;
    }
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
    let mb_height = i32::from(block_size_high[block_size as usize]);
    let mb_width = i32::from(block_size_wide[block_size as usize]);
    let mb_pels = (mb_height * mb_width) as usize;
    let is_high_bitdepth = ((*frame_to_filter).flags & YV12_FLAG_HIGHBITDEPTH) != 0;
    let pred16 = if is_high_bitdepth {
        CONVERT_TO_SHORTPTR(pred) as *const u16
    } else {
        ptr::null()
    };
    let frame_height = (*frame_to_filter)
        .c2rust_unnamed_2
        .c2rust_unnamed
        .y_crop_height;
    let frame_width = (*frame_to_filter)
        .c2rust_unnamed_1
        .c2rust_unnamed
        .y_crop_width;
    let min_frame_size = frame_height.min(frame_width);
    let num_planes_u = num_planes as usize;

    let noise_slice = ::core::slice::from_raw_parts(noise_levels, num_planes_u);
    let decay_factor =
        core::compute_decay_factors(num_planes_u, noise_slice, q_factor, filter_strength);
    let mvs_arr = &*subblock_mvs.cast::<[MV; 16]>();
    let mses_arr = &*subblock_mses.cast::<[i32; 16]>();
    let d_factor = core::compute_d_factors(mvs_arr, min_frame_size);

    let square_diff_ptr =
        aom_memalign(16, mb_pels.wrapping_mul(::core::mem::size_of::<u32>())) as *mut u32;
    if square_diff_ptr.is_null() {
        aom_internal_error(
            (*mbd).error_info,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating temporal filter data\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    square_diff_ptr.write_bytes(0, mb_pels);

    let luma_sse_sum_ptr =
        aom_memalign(32, mb_pels.wrapping_mul(::core::mem::size_of::<u32>())) as *mut u32;
    if luma_sse_sum_ptr.is_null() {
        aom_free(square_diff_ptr.cast::<c_void>());
        aom_internal_error(
            (*mbd).error_info,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating temporal filter data\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    luma_sse_sum_ptr.write_bytes(0, mb_pels);

    let square_diff = ::core::slice::from_raw_parts_mut(square_diff_ptr, mb_pels);
    let luma_sse_sum = ::core::slice::from_raw_parts_mut(luma_sse_sum_ptr, mb_pels);
    c_assert!(
        TF_WINDOW_LENGTH % 2 == 1,
        c"TF_WINDOW_LENGTH % 2 == 1",
        c"upstream/aom/av1/encoder/temporal_filter.c",
        877,
        c"av1_apply_temporal_filter_c"
    );

    let mut plane_offset = 0usize;
    for plane in 0..num_planes_u {
        let subsampling_y = (*mbd).plane[plane].subsampling_y;
        let subsampling_x = (*mbd).plane[plane].subsampling_x;
        let h = (mb_height >> subsampling_y) as usize;
        let w = (mb_width >> subsampling_x) as usize;
        let frame_stride = (*frame_to_filter).c2rust_unnamed_3.strides
            [usize::from(plane != AOM_PLANE_Y as usize)] as usize;
        let frame_offset = (mb_row as usize) * h * frame_stride + (mb_col as usize) * w;
        let ref_base = (*frame_to_filter).c2rust_unnamed_4.buffers[plane];
        let ss_y_shift =
            (subsampling_y - (*mbd).plane[AOM_PLANE_Y as usize].subsampling_y) as usize;
        let ss_x_shift =
            (subsampling_x - (*mbd).plane[AOM_PLANE_Y as usize].subsampling_x) as usize;
        let num_ref_pixels = TF_WINDOW_LENGTH * TF_WINDOW_LENGTH
            + if plane != 0 {
                1i32 << (ss_x_shift + ss_y_shift)
            } else {
                0
            };
        let inv_num_ref_pixels = 1.0 / (num_ref_pixels as f64);

        if plane == AOM_PLANE_U as usize {
            core::compute_luma_sq_error_sum(
                square_diff,
                luma_sse_sum,
                h,
                w,
                ss_x_shift,
                ss_y_shift,
            );
        }

        let plane_pels = h * w;
        let ref_len = (h - 1) * frame_stride + w;
        let acc_slice = ::core::slice::from_raw_parts_mut(accum.add(plane_offset), plane_pels);
        let cnt_slice = ::core::slice::from_raw_parts_mut(count.add(plane_offset), plane_pels);

        if is_high_bitdepth {
            let ref16 = ::core::slice::from_raw_parts(
                (CONVERT_TO_SHORTPTR(ref_base) as *const u16).add(frame_offset),
                ref_len,
            );
            let pred_slice = ::core::slice::from_raw_parts(pred16.add(plane_offset), plane_pels);
            core::compute_square_diff_u16(ref16, frame_stride, pred_slice, h, w, square_diff);
            core::accumulate_temporal_filter_plane(
                h,
                w,
                (*mbd).bd,
                inv_num_ref_pixels,
                decay_factor[plane],
                tf_wgt_calc_lvl,
                &d_factor,
                mses_arr,
                square_diff,
                luma_sse_sum,
                acc_slice,
                cnt_slice,
                |idx| i32::from(pred_slice[idx]),
            );
        } else {
            let ref8 = ::core::slice::from_raw_parts(ref_base.add(frame_offset), ref_len);
            let pred_slice = ::core::slice::from_raw_parts(pred.add(plane_offset), plane_pels);
            core::compute_square_diff_u8(ref8, frame_stride, pred_slice, h, w, square_diff);
            core::accumulate_temporal_filter_plane(
                h,
                w,
                (*mbd).bd,
                inv_num_ref_pixels,
                decay_factor[plane],
                tf_wgt_calc_lvl,
                &d_factor,
                mses_arr,
                square_diff,
                luma_sse_sum,
                acc_slice,
                cnt_slice,
                |idx| i32::from(pred_slice[idx]),
            );
        }
        plane_offset += plane_pels;
    }

    aom_free(square_diff_ptr.cast::<c_void>());
    aom_free(luma_sse_sum_ptr.cast::<c_void>());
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
    let mb_height = i32::from(block_size_high[block_size as usize]);
    let mb_width = i32::from(block_size_wide[block_size as usize]);
    let is_high_bitdepth = ((*result_buffer).flags & YV12_FLAG_HIGHBITDEPTH) != 0;
    let divu_consts = &*(&raw const OD_DIVU_SMALL_CONSTS);
    let mut plane_offset = 0usize;

    for plane in 0..num_planes as usize {
        let plane_h = (mb_height >> (*mbd).plane[plane].subsampling_y) as usize;
        let plane_w = (mb_width >> (*mbd).plane[plane].subsampling_x) as usize;
        let frame_stride =
            (*result_buffer).c2rust_unnamed_3.strides[usize::from(plane != 0)] as usize;
        let buf8 = (*result_buffer).c2rust_unnamed_4.buffers[plane];
        let base_row = (mb_row as usize) * plane_h;
        let base_col = (mb_col as usize) * plane_w;

        if is_high_bitdepth {
            let buf16 = CONVERT_TO_SHORTPTR(buf8);
            for i in 0..plane_h {
                let row_off = plane_offset + i * plane_w;
                let acc_row = ::core::slice::from_raw_parts(accum.add(row_off), plane_w);
                let cnt_row = ::core::slice::from_raw_parts(count.add(row_off), plane_w);
                let dst_ptr = buf16
                    .add((base_row + i) * frame_stride + base_col)
                    .cast::<MaybeUninit<u16>>();
                let dst_row = ::core::slice::from_raw_parts_mut(dst_ptr, plane_w);
                core::normalize_filtered_row_u16(acc_row, cnt_row, dst_row, divu_consts);
            }
        } else {
            for i in 0..plane_h {
                let row_off = plane_offset + i * plane_w;
                let acc_row = ::core::slice::from_raw_parts(accum.add(row_off), plane_w);
                let cnt_row = ::core::slice::from_raw_parts(count.add(row_off), plane_w);
                let dst_ptr = buf8
                    .add((base_row + i) * frame_stride + base_col)
                    .cast::<MaybeUninit<u8>>();
                let dst_row = ::core::slice::from_raw_parts_mut(dst_ptr, plane_w);
                core::normalize_filtered_row_u8(acc_row, cnt_row, dst_row, divu_consts);
            }
        }
        plane_offset += plane_h * plane_w;
    }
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
    let num_frames = (*tf_ctx).num_frames;
    let filter_frame_idx = (*tf_ctx).filter_frame_idx;
    let compute_frame_diff = (*tf_ctx).compute_frame_diff;
    let scale = &raw const (*tf_ctx).sf;
    let noise_levels = (&raw const (*tf_ctx).noise_levels).cast::<f64>();
    let num_pels = (*tf_ctx).num_pels as usize;
    let q_factor = (*tf_ctx).q_factor;
    let block_size = BLOCK_64X64;
    let frame_to_filter = *frames.offset(filter_frame_idx as isize) as *const YV12_BUFFER_CONFIG;
    let mb = &raw mut (*td).mb;
    let mbd = &raw mut (*mb).e_mbd;
    let tf_data = &raw mut (*td).tf_data;
    let mb_height = i32::from(block_size_high[block_size as usize]);
    let mb_width = i32::from(block_size_wide[block_size as usize]);
    let num_planes = av1_num_planes(&raw const (*cpi).common);
    let weight_calc_level_in_tf = (*cpi).sf.hl_sf.weight_calc_level_in_tf;
    let accum = (*tf_data).accum;
    let count = (*tf_data).count;
    let pred = (*tf_data).pred;
    let mut filter_strength = (*cpi).oxcf.algo_cfg.arnr_strength;
    let frame_type = (*(*cpi).ppi).gf_group.frame_type[usize::from((*cpi).gf_frame_index)];
    let mut is_yuv422_format = false;
    for plane in 1..num_planes as usize {
        if (*mbd).plane[plane].subsampling_x != (*mbd).plane[plane].subsampling_y {
            is_yuv422_format = true;
            break;
        }
    }
    let diff = &raw mut (*tf_data).diff;
    let is_hbd = i32::from(((*frame_to_filter).flags & YV12_FLAG_HIGHBITDEPTH) != 0);

    for mb_col in 0..(*tf_ctx).mb_cols {
        accum.write_bytes(0, num_pels);
        count.write_bytes(0, num_pels);
        let mut ref_mv = kZeroMv;
        let mut allow_me_for_sub_blks = true;

        if (*cpi).sf.hl_sf.allow_sub_blk_me_in_tf != 0 {
            let src_stride = (*frame_to_filter).c2rust_unnamed_3.c2rust_unnamed.y_stride;
            let y_offset = mb_row * mb_height * src_stride + mb_col * mb_width;
            let src_buf = (*frame_to_filter)
                .c2rust_unnamed_4
                .c2rust_unnamed
                .y_buffer
                .offset(y_offset as isize);
            let vf = (*(*cpi).ppi).fn_ptr[BLOCK_4X4 as usize].vf;
            let mut var_min = i32::MAX;
            let mut var_max = 0i32;
            let mut i = 0i32;
            while i < mb_height {
                let mut j = 0i32;
                while j < mb_width {
                    let var = av1_calc_normalized_variance(
                        vf,
                        src_buf.offset((i * src_stride + j) as isize),
                        src_stride,
                        is_hbd,
                    ) as i32;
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

        for frame in 0..num_frames {
            let ref_frame = *frames.offset(frame as isize);
            if ref_frame.is_null() {
                continue;
            }
            let mut subblock_mvs = [kZeroMv; 16];
            let mut subblock_mses = [i32::MAX; 16];
            let mut is_dc_diff_large = 0i32;
            let mut is_low_cntras = 0i32;

            if frame == filter_frame_idx {
                ref_mv.row = -ref_mv.row;
                ref_mv.col = -ref_mv.col;
            } else {
                tf_motion_search(
                    cpi,
                    mb,
                    frame_to_filter,
                    ref_frame,
                    block_size,
                    mb_row,
                    mb_col,
                    &mut ref_mv,
                    allow_me_for_sub_blks,
                    &mut subblock_mvs,
                    &mut subblock_mses,
                    &mut is_dc_diff_large,
                    &mut is_low_cntras,
                );
            }

            if (*cpi).oxcf.kf_cfg.enable_keyframe_filtering == 1
                && u32::from(frame_type) == KEY_FRAME
                && is_dc_diff_large != 0
            {
                filter_strength = filter_strength.min(1);
            }
            if (*cpi).oxcf.algo_cfg.sharpness == 3 && is_low_cntras != 0 {
                filter_strength = filter_strength.min(3);
            }

            if frame == filter_frame_idx {
                tf_apply_temporal_filter_self(
                    ref_frame, mbd, block_size, mb_row, mb_col, num_planes, accum, count,
                );
            } else {
                tf_build_predictor(
                    ref_frame,
                    mbd,
                    block_size,
                    mb_row,
                    mb_col,
                    num_planes,
                    scale,
                    &subblock_mvs,
                    pred,
                );
                if is_hbd != 0 && !is_yuv422_format && TF_WINDOW_LENGTH == 5 {
                    av1_highbd_apply_temporal_filter_c(
                        frame_to_filter,
                        mbd,
                        block_size,
                        mb_row,
                        mb_col,
                        num_planes,
                        noise_levels,
                        subblock_mvs.as_ptr(),
                        subblock_mses.as_ptr(),
                        q_factor,
                        filter_strength,
                        weight_calc_level_in_tf,
                        pred,
                        accum,
                        count,
                    );
                } else {
                    av1_apply_temporal_filter_c(
                        frame_to_filter,
                        mbd,
                        block_size,
                        mb_row,
                        mb_col,
                        num_planes,
                        noise_levels,
                        subblock_mvs.as_ptr(),
                        subblock_mses.as_ptr(),
                        q_factor,
                        filter_strength,
                        weight_calc_level_in_tf,
                        pred,
                        accum,
                        count,
                    );
                }
            }
        }

        tf_normalize_filtered_frame(
            mbd,
            block_size,
            mb_row,
            mb_col,
            num_planes,
            accum,
            count,
            (*tf_ctx).output_frame,
        );

        if compute_frame_diff != 0 {
            let y_height = mb_height >> (*mbd).plane[0].subsampling_y;
            let y_width = mb_width >> (*mbd).plane[0].subsampling_x;
            let source_y_stride = (*frame_to_filter).c2rust_unnamed_3.c2rust_unnamed.y_stride;
            let filter_y_stride = (*(*tf_ctx).output_frame)
                .c2rust_unnamed_3
                .c2rust_unnamed
                .y_stride;
            let source_offset = mb_row * y_height * source_y_stride + mb_col * y_width;
            let filter_offset = mb_row * y_height * filter_y_stride + mb_col * y_width;
            let mut sse = 0u32;
            (*(*cpi).ppi).fn_ptr[block_size as usize]
                .vf
                .expect("non-null function pointer")(
                (*frame_to_filter)
                    .c2rust_unnamed_4
                    .c2rust_unnamed
                    .y_buffer
                    .offset(source_offset as isize),
                source_y_stride,
                (*(*tf_ctx).output_frame)
                    .c2rust_unnamed_4
                    .c2rust_unnamed
                    .y_buffer
                    .offset(filter_offset as isize),
                filter_y_stride,
                &raw mut sse,
            );
            let sse_i64 = i64::from(sse);
            (*diff).sum += sse_i64;
            (*diff).sse += sse_i64 * sse_i64;
        }
    }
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
    let h = height as usize;
    let w = width as usize;
    let s = stride as usize;
    let slice = ::core::slice::from_raw_parts(src, (h - 1) * s + w);
    core::estimate_noise_from_single_plane_u8(slice, h, w, s, edge_thresh)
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
    let h = height as usize;
    let w = width as usize;
    let s = stride as usize;
    let slice = ::core::slice::from_raw_parts(src16, (h - 1) * s + w);
    core::estimate_noise_from_single_plane_u16(slice, h, w, s, bit_depth, edge_thresh)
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
    let is_high_bitdepth = ((*frame).flags & YV12_FLAG_HIGHBITDEPTH) != 0;
    let mut plane = plane_from;
    while plane <= plane_to {
        let is_uv = usize::from(plane != AOM_PLANE_Y);
        let height = (*frame).c2rust_unnamed_2.crop_heights[is_uv];
        let width = (*frame).c2rust_unnamed_1.crop_widths[is_uv];
        let stride = (*frame).c2rust_unnamed_3.strides[is_uv];
        let src = (*frame).c2rust_unnamed_4.buffers[plane as usize];
        let val = if is_high_bitdepth {
            let src16 = CONVERT_TO_SHORTPTR(src) as *const u16;
            av1_highbd_estimate_noise_from_single_plane_c(
                src16,
                height,
                width,
                stride,
                bit_depth,
                edge_thresh,
            )
        } else {
            av1_estimate_noise_from_single_plane_c(src, height, width, stride, edge_thresh)
        };
        *noise_level.offset(plane as isize) = val;
        plane += 1;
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
    let frame_height = (*frame).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let frame_width = (*frame).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let ac_q_step = i32::from(av1_ac_quant_QTX(q_index, 0, bit_depth));
    core::check_show_filtered_frame(frame_height, frame_width, *frame_diff, ac_q_step)
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with valid
// lookahead buffer, `ppi->gf_group`, and `output_frame`, and `frame_diff` is
// either null or writable.
pub unsafe extern "C-unwind" fn av1_temporal_filter(
    cpi: *mut AV1_COMP,
    filter_frame_lookahead_idx: i32,
    gf_frame_index: i32,
    frame_diff: *mut FRAME_DIFF,
    output_frame: *mut YV12_BUFFER_CONFIG,
) {
    let mt_info = &raw mut (*cpi).mt_info;
    let tf_ctx = &raw mut (*cpi).tf_ctx;
    let tf_data = &raw mut (*cpi).td.tf_data;
    let compute_frame_diff = i32::from(!frame_diff.is_null());
    c_assert!(
        (*(*cpi).ppi).gf_group.frame_parallel_level[gf_frame_index as usize] == 0,
        c"cpi->ppi->gf_group.frame_parallel_level[gf_frame_index] == 0",
        c"upstream/aom/av1/encoder/temporal_filter.c",
        1627,
        c"av1_temporal_filter"
    );

    // Initialize tf_ctx and filtering buffer.
    let frames = (&raw mut (*tf_ctx).frames).cast::<*mut YV12_BUFFER_CONFIG>();
    (*tf_ctx).num_frames = 0;
    (*tf_ctx).filter_frame_idx = -1;
    (*tf_ctx).output_frame = output_frame;
    (*tf_ctx).compute_frame_diff = compute_frame_diff;

    let gf_group = &raw const (*(*cpi).ppi).gf_group;
    let update_type = (*gf_group).update_type[gf_frame_index as usize];
    let frame_type = (*gf_group).frame_type[gf_frame_index as usize];
    let is_forward_keyframe = av1_gop_check_forward_keyframe(gf_group, gf_frame_index) != 0;
    let mut num_frames = (*cpi).oxcf.algo_cfg.arnr_max_frames.max(1);
    let lookahead_depth =
        av1_lookahead_depth((*(*cpi).ppi).lookahead, (*cpi).compressor_stage) as i32;
    let key_to_curframe = ((*cpi).rc.frames_since_key + filter_frame_lookahead_idx).max(0);
    let curframe_to_key = ((*cpi).rc.frames_to_key - filter_frame_lookahead_idx - 1).max(0);
    let mut max_before = filter_frame_lookahead_idx.min(key_to_curframe);
    let mut max_after = (lookahead_depth - filter_frame_lookahead_idx - 1).min(curframe_to_key);

    let to_filter_buf = av1_lookahead_peek(
        (*(*cpi).ppi).lookahead,
        filter_frame_lookahead_idx,
        (*cpi).compressor_stage,
    );
    c_assert!(
        !to_filter_buf.is_null(),
        c"to_filter_buf != NULL",
        c"upstream/aom/av1/encoder/temporal_filter.c",
        1292,
        c"tf_setup_filtering_buffer"
    );
    let to_filter_frame = &raw const (*to_filter_buf).img;
    let num_planes = av1_num_planes(&raw const (*cpi).common);
    let noise_levels = (&raw mut (*tf_ctx).noise_levels).cast::<f64>();
    av1_estimate_noise_level(
        to_filter_frame,
        noise_levels,
        AOM_PLANE_Y,
        num_planes - 1,
        (*(*cpi).common.seq_params).bit_depth as i32,
        NOISE_ESTIMATION_EDGE_THRESHOLD,
    );
    let q = get_q(cpi);
    let stats = (*cpi)
        .twopass_frame
        .stats_in
        .offset(-isize::from((*cpi).rc.frames_since_key == 0));
    let stats_end = (*(*(*cpi).ppi).twopass.stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS;
    let stats_start =
        (*(*(*cpi).ppi).twopass.stats_buf_ctx).stats_in_start as *const FIRSTPASS_STATS;

    let mut accu_coeff1 = 1.0f64;
    let mut i = 1i32;
    while i <= max_after {
        let p = stats.offset((filter_frame_lookahead_idx + i) as isize);
        if p >= stats_end {
            max_after = i - 1;
            break;
        }
        accu_coeff1 *= (*p).cor_coeff.max(0.001);
        i += 1;
    }
    if max_after >= 1 {
        accu_coeff1 = accu_coeff1.powf(1.0 / (max_after as f64));
    }

    let mut accu_coeff0 = 1.0f64;
    let mut i = 1i32;
    while i <= max_before {
        let p = stats.offset((filter_frame_lookahead_idx - i + 1) as isize);
        if p <= stats_start {
            max_before = i - 1;
            break;
        }
        accu_coeff0 *= (*p).cor_coeff.max(0.001);
        i += 1;
    }
    if max_before >= 1 {
        accu_coeff0 = accu_coeff0.powf(1.0 / (max_before as f64));
    }

    let adjust_num = core::compute_adjust_num(
        num_frames,
        update_type,
        q,
        (*cpi).sf.hl_sf.adjust_num_frames_for_arf_filtering,
        (*cpi).rc.frames_since_key,
        *noise_levels.offset(AOM_PLANE_Y as isize),
    );
    num_frames = (num_frames + adjust_num).min(lookahead_depth);

    let gfu_boost = if u32::from(frame_type) == KEY_FRAME {
        0
    } else {
        av1_calc_arf_boost(
            &raw mut (*(*cpi).ppi).twopass,
            &raw mut (*cpi).twopass_frame,
            &raw mut (*(*cpi).ppi).p_rc,
            &raw mut (*cpi).frame_info,
            filter_frame_lookahead_idx,
            max_before,
            max_after,
            ptr::null_mut(),
            ptr::null_mut(),
            0,
            u32::from((*cpi).oxcf.mode) != REALTIME,
        )
    };
    let (num_before, num_after) = core::compute_filter_window_counts(
        num_frames,
        frame_type,
        update_type,
        is_forward_keyframe,
        max_before,
        max_after,
        gfu_boost,
        accu_coeff0,
        accu_coeff1,
    );
    num_frames = num_before + 1 + num_after;

    for frame in 0..num_frames {
        let lookahead_idx = frame - num_before + filter_frame_lookahead_idx;
        let buf = av1_lookahead_peek(
            (*(*cpi).ppi).lookahead,
            lookahead_idx,
            (*cpi).compressor_stage,
        );
        c_assert!(
            !buf.is_null(),
            c"buf != NULL",
            c"upstream/aom/av1/encoder/temporal_filter.c",
            1409,
            c"tf_setup_filtering_buffer"
        );
        *frames.offset(frame as isize) = &raw mut (*buf).img;
    }
    (*tf_ctx).num_frames = num_frames;
    (*tf_ctx).filter_frame_idx = num_before;
    c_assert!(
        *frames.offset(num_before as isize) == to_filter_frame.cast_mut(),
        c"frames[tf_ctx->filter_frame_idx] == to_filter_frame",
        c"upstream/aom/av1/encoder/temporal_filter.c",
        1414,
        c"tf_setup_filtering_buffer"
    );
    av1_setup_src_planes(
        &raw mut (*cpi).td.mb,
        to_filter_frame,
        0,
        0,
        num_planes,
        (*(*cpi).common.seq_params).sb_size,
    );
    av1_setup_block_planes(
        &raw mut (*cpi).td.mb.e_mbd,
        (*(*cpi).common.seq_params).subsampling_x,
        (*(*cpi).common.seq_params).subsampling_y,
        num_planes,
    );
    c_assert!(
        (*tf_ctx).num_frames > 0,
        c"tf_ctx->num_frames > 0",
        c"upstream/aom/av1/encoder/temporal_filter.c",
        1552,
        c"init_tf_ctx"
    );
    c_assert!(
        (*tf_ctx).filter_frame_idx < (*tf_ctx).num_frames,
        c"tf_ctx->filter_frame_idx < tf_ctx->num_frames",
        c"upstream/aom/av1/encoder/temporal_filter.c",
        1553,
        c"init_tf_ctx"
    );

    let first_frame = *frames;
    let first_w = (*first_frame).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let first_h = (*first_frame).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    av1_setup_scale_factors_for_frame(&raw mut (*tf_ctx).sf, first_w, first_h, first_w, first_h);

    let mbd = &raw mut (*cpi).td.mb.e_mbd;
    let frame_height = (*to_filter_frame)
        .c2rust_unnamed_2
        .c2rust_unnamed
        .y_crop_height;
    let frame_width = (*to_filter_frame)
        .c2rust_unnamed_1
        .c2rust_unnamed
        .y_crop_width;
    let mb_width = i32::from(block_size_wide[BLOCK_64X64 as usize]);
    let mb_height = i32::from(block_size_high[BLOCK_64X64 as usize]);
    let mb_rows = get_num_blocks(frame_height, mb_height);
    let mb_cols = get_num_blocks(frame_width, mb_width);
    let mb_pels = mb_width * mb_height;
    let is_highbitdepth = i32::from(((*to_filter_frame).flags & YV12_FLAG_HIGHBITDEPTH) != 0);
    let mut num_pels = 0i32;
    for p in 0..num_planes as usize {
        num_pels += mb_pels >> ((*mbd).plane[p].subsampling_x + (*mbd).plane[p].subsampling_y);
    }
    (*tf_ctx).num_pels = num_pels;
    (*tf_ctx).mb_rows = mb_rows;
    (*tf_ctx).mb_cols = mb_cols;
    (*tf_ctx).is_highbitdepth = is_highbitdepth;
    (*tf_ctx).q_factor = get_q(cpi);

    if !tf_alloc_and_reset_data(tf_data, num_pels, is_highbitdepth) {
        aom_internal_error(
            (*cpi).common.error,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating temporal filter data\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }

    if (*mt_info).num_workers > 1 {
        av1_tf_do_filtering_mt(cpi);
    } else {
        c_assert!(
            (1..=3).contains(&num_planes),
            c"num_planes >= 1 && num_planes <= MAX_MB_PLANE",
            c"upstream/aom/av1/encoder/temporal_filter.c",
            1228,
            c"tf_do_filtering"
        );
        let mut input_buffer = [ptr::null_mut::<u8>(); 3];
        let mut input_mb_mode_info = ptr::null_mut::<*mut MB_MODE_INFO>();
        tf_save_state(
            mbd,
            &raw mut input_mb_mode_info,
            input_buffer.as_mut_ptr(),
            num_planes,
        );
        tf_setup_macroblockd(mbd, tf_data, &raw const (*tf_ctx).sf);
        for mb_row in 0..mb_rows {
            av1_tf_do_filtering_row(cpi, &raw mut (*cpi).td, mb_row);
        }
        tf_restore_state(
            mbd,
            input_mb_mode_info,
            input_buffer.as_mut_ptr(),
            num_planes,
        );
    }

    if compute_frame_diff != 0 {
        *frame_diff = (*tf_data).diff;
    }
    tf_dealloc_data(tf_data, is_highbitdepth);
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
    let cm = &raw const (*cpi).common;
    let seq_params = (*cm).seq_params;
    let tf_bufs = (&raw mut (*tf_info).tf_buf).cast::<YV12_BUFFER_CONFIG>();
    for i in 0..TF_INFO_BUF_COUNT as isize {
        if aom_realloc_frame_buffer(
            tf_bufs.offset(i),
            (*oxcf).frm_dim_cfg.width,
            (*oxcf).frm_dim_cfg.height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            i32::from((*seq_params).use_highbitdepth),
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
    let tf_bufs = (&raw mut (*tf_info).tf_buf).cast::<YV12_BUFFER_CONFIG>();
    for i in 0..TF_INFO_BUF_COUNT as isize {
        aom_free_frame_buffer(tf_bufs.offset(i));
    }
    aom_free_frame_buffer(&raw mut (*tf_info).tf_buf_second_arf);
}

// SAFETY: caller guarantees `tf_info` is writable.
pub unsafe extern "C-unwind" fn av1_tf_info_reset(tf_info: *mut TEMPORAL_FILTER_INFO) {
    (*tf_info).tf_buf_valid = [0; 2];
    (*tf_info).tf_buf_gf_index = [0; 2];
    (*tf_info).tf_buf_display_index_offset = [0; 2];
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
    let cm = &raw const (*cpi).common;
    let tf_bufs = (&raw mut (*tf_info).tf_buf).cast::<YV12_BUFFER_CONFIG>();
    let frame_diffs = (&raw mut (*tf_info).frame_diff).cast::<FRAME_DIFF>();
    for gf_index in 0..(*gf_group).size {
        let update_type = u32::from((*gf_group).update_type[gf_index as usize]);
        if update_type == KF_UPDATE || update_type == ARF_UPDATE {
            let buf_idx =
                usize::from(u32::from((*gf_group).frame_type[gf_index as usize]) == INTER_FRAME);
            let lookahead_idx = i32::from((*gf_group).arf_src_offset[gf_index as usize])
                + i32::from((*gf_group).cur_frame_idx[gf_index as usize]);
            if (*tf_info).tf_buf_valid[buf_idx] == 0
                || (*tf_info).tf_buf_display_index_offset[buf_idx] != lookahead_idx
            {
                let out_buf = tf_bufs.add(buf_idx);
                av1_temporal_filter(
                    cpi,
                    lookahead_idx,
                    gf_index,
                    frame_diffs.add(buf_idx),
                    out_buf,
                );
                aom_extend_frame_borders_c(out_buf, av1_num_planes(cm));
                (*tf_info).tf_buf_gf_index[buf_idx] = gf_index;
                (*tf_info).tf_buf_display_index_offset[buf_idx] = lookahead_idx;
                (*tf_info).tf_buf_valid[buf_idx] = 1;
            }
        }
    }
}

// SAFETY: caller guarantees `tf_info` is initialized and `frame_diff` is
// writable whenever a matching valid buffer exists.
pub unsafe extern "C-unwind" fn av1_tf_info_get_filtered_buf(
    tf_info: *mut TEMPORAL_FILTER_INFO,
    gf_index: i32,
    frame_diff: *mut FRAME_DIFF,
) -> *mut YV12_BUFFER_CONFIG {
    if (*tf_info).is_temporal_filter_on == 0 {
        return ptr::null_mut();
    }
    let mut out_buf = ptr::null_mut::<YV12_BUFFER_CONFIG>();
    let tf_bufs = (&raw mut (*tf_info).tf_buf).cast::<YV12_BUFFER_CONFIG>();
    for i in 0..TF_INFO_BUF_COUNT as usize {
        if (*tf_info).tf_buf_valid[i] != 0 && (*tf_info).tf_buf_gf_index[i] == gf_index {
            out_buf = tf_bufs.add(i);
            *frame_diff = (*tf_info).frame_diff[i];
        }
    }
    out_buf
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
