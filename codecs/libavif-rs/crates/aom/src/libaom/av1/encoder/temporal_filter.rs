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

use ::core::mem::{size_of, zeroed, MaybeUninit};
use ::core::ptr::{self, null_mut as nm};
use ::core::slice::{from_raw_parts as rp, from_raw_parts_mut as rpm};

use crate::aom::aom_codec::aom_internal_error as int_err;
use crate::aom_dsp::odintrin::OD_DIVU_SMALL_CONSTS;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR as short_p;
use crate::aom_scale::generic::yv12config::{
    aom_free_frame_buffer as free_fb, aom_realloc_frame_buffer as realloc_fb,
};
use crate::aom_scale::generic::yv12extend::aom_extend_frame_borders_c as ext_bdr;
use crate::av1::common::av1_common_int::av1_num_planes as npl;
use crate::av1::common::blockd::{av1_setup_block_planes as blk_pl, is_cur_buf_hbd as is_hbd};
use crate::av1::common::mv::kZeroMv;
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::reconinter::av1_init_inter_params as init_ip;
use crate::av1::common::scale::av1_setup_scale_factors_for_frame as sf_frm;
use crate::av1::encoder::encodeframe::av1_setup_src_planes as src_pl;
use crate::av1::encoder::encoder::cond_cost_list as ccl;
use crate::av1::encoder::ethread::av1_tf_do_filtering_mt as tf_mt;
use crate::av1::encoder::gop_structure::av1_gop_check_forward_keyframe as fwd_kf;
use crate::av1::encoder::intra_mode_search::av1_calc_normalized_variance as calc_nv;
use crate::av1::encoder::lookahead::{av1_lookahead_depth as la_dep, av1_lookahead_peek as la_pk};
use crate::av1::encoder::mcomp::{
    av1_full_pixel_search as full_ps, av1_is_subpelmv_in_range as sub_rng,
    av1_make_default_fullpel_ms_params as mk_fms, av1_make_default_subpel_ms_params as mk_sms,
    av1_set_mv_col_limits as mv_cl, av1_set_mv_row_limits as mv_rl,
};
use crate::av1::encoder::motion_search_facade::av1_get_search_site_config as site_cfg;
use crate::av1::encoder::pass2_strategy::av1_calc_arf_boost as arf_boost;
use crate::av1::encoder::reconinter_enc::av1_enc_build_one_inter_predictor as bld_1ip;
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
    use crate::av1::common::convolve::get_conv_params;
    use crate::av1::common::filter::av1_broadcast_interp_filter;
    use crate::av1::common::mv::core::{get_fullmv_from_mv, get_mv_from_fullmv};
    use crate::av1::common::mv::kZeroMv;
    use crate::av1::encoder::encoder::get_num_blocks;
    use crate::av1::encoder::mcomp::av1_init_search_range;
    use crate::av1::encoder::ratectrl::av1_convert_qindex_to_q;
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
        mut read_cor: impl FnMut(i32, bool) -> Option<f64>,
    ) -> (i32, i32, f64, f64) {
        let mut accu_coeff1 = 1.0f64;
        for i in 1..=max_after {
            let Some(c) = read_cor(i, true) else {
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
            let Some(c) = read_cor(i, false) else {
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

    pub(super) struct RowInitData {
        pub(super) params: RowTfParams,
        pub(super) num_pels: usize,
        pub(super) is_hbd: i32,
        pub(super) step_param: i32,
        pub(super) q_val: i32,
        pub(super) mb_h: i32,
        pub(super) mb_w: i32,
        pub(super) interp_f: int_interpfilters,
        pub(super) strides: [usize; 2],
        pub(super) ftf_min_sz: i32,
        pub(super) nl: [f64; 3],
        pub(super) q_factor: i32,
        pub(super) wl: i32,
    }

    pub(super) struct TfMeta {
        pub(super) update_type: u8,
        pub(super) frame_type: FRAME_TYPE,
        pub(super) is_fwd_kf: bool,
        pub(super) la_depth: i32,
        pub(super) frames_since_key: i32,
        pub(super) frames_to_key: i32,
        pub(super) num_planes: i32,
        pub(super) q: i32,
        pub(super) arnr_max_frames: i32,
        pub(super) adjust_num_frames: i32,
        pub(super) noise_y: f64,
        pub(super) not_realtime: bool,
    }

    pub(super) enum TfOp<'a> {
        ApplyMeta(usize),
        ApplyPlane(
            usize,
            usize,
            usize,
            usize,
            usize,
            bool,
            &'a mut dyn FnMut(PlaneSamples<'_>, &mut [u32], &mut [u16]),
        ),
        MemErr(bool),
        NormInit,
        NormRow(usize, usize, usize, usize, bool),
        RowInit(i32),
        ResetCol(usize),
        SubBlkVar(isize, i32),
        FrameInfo(i32),
        BeginMs(i32, i32, i32, i32),
        SrcVar(i32),
        FullMs(
            (
                BLOCK_SIZE,
                i32,
                i32,
                i32,
                i32,
                i32,
                FULLPEL_MV,
                MV_COST_TYPE,
                i32,
                i32,
            ),
        ),
        IntErr(isize, isize),
        SubMs(BLOCK_SIZE, MV),
        EndMs,
        SelfFilt((i32, usize, usize, usize, usize, usize, usize, bool)),
        BuildPred(
            (
                i32,
                usize,
                i32,
                i32,
                i32,
                i32,
                i32,
                i32,
                MV,
                i32,
                i32,
                i32,
                int_interpfilters,
                ConvolveParams,
            ),
        ),
        FrameDiff(i32, i32, i32, i32),
        EstNoise8(usize, usize, usize, usize, i32),
        EstNoise16(usize, usize, usize, usize, i32, i32),
        EstNoiseLvl(i32, i32, i32),
        TfSetup(
            i32,
            i32,
            bool,
            &'a mut dyn FnMut(
                (&AV1EncoderConfig, &HIGH_LEVEL_SPEED_FEATURES, &RATE_CONTROL),
                &GF_GROUP,
                &[i32; 4],
                (u8, aom_bit_depth_t, i32, bool, i32, bool, f64),
            ),
        ),
        TfCor(i32, bool),
        TfArfBoost(i32, i32, i32, bool),
        TfPeek(i32, i32),
        TfPrep(i32, i32, i32, i32),
        TfAlloc(i32, i32),
        TfRunMt,
        TfStPrep(i32),
        TfStRow(i32),
        TfFinish(bool, bool, i32, i32),
        InfoAllocInit,
        InfoAllocSlot(isize),
        InfoFiltInit(&'a mut dyn FnMut(i32, &GF_GROUP, [i32; 2], [i32; 2], [i32; 2])),
        InfoFiltSlot(usize, i32, i32),
        InfoFiltWrite([i32; 2], [i32; 2], [i32; 2]),
    }

    pub(super) enum TfRes {
        Unit,
        Bool(bool),
        I32(i32),
        I64(i64),
        U32(u32),
        F64(f64),
        OptF64(Option<f64>),
        OptPairI32(Option<(i32, i32)>),
        FullMv(FULLPEL_MV),
        Subpel(u32, i32, u32, MV, bool),
        ApplyMeta(
            bool,
            i32,
            i32,
            [i32; 3],
            [i32; 3],
            [usize; 2],
            [f64; 3],
            [MV; 16],
            [i32; 16],
        ),
        NormInit(bool, [usize; 2], [i32; 3], [i32; 3]),
        RowInit(Box<RowInitData>),
        TfDims(i32, i32, i32, bool, bool),
    }

    #[inline(always)]
    pub(super) fn checked_noise_plane_len(
        height: i32,
        width: i32,
        stride: i32,
    ) -> Option<(usize, usize, usize, usize)> {
        if height < 3 || width < 3 || stride < width {
            return None;
        }
        let len = (height - 1).checked_mul(stride)?.checked_add(width)?;
        Some((
            height as usize,
            width as usize,
            stride as usize,
            len as usize,
        ))
    }

    #[inline(always)]
    pub(super) fn estimate_noise_u8_entry(
        height: i32,
        width: i32,
        stride: i32,
        edge_thresh: i32,
        mut host: impl FnMut(TfOp<'_>) -> TfRes,
    ) -> f64 {
        let Some((h, w, s, len)) = checked_noise_plane_len(height, width, stride) else {
            return -1.0;
        };
        let TfRes::F64(v) = host(TfOp::EstNoise8(h, w, s, len, edge_thresh)) else {
            unreachable!()
        };
        v
    }

    #[inline(always)]
    pub(super) fn estimate_noise_u16_entry(
        height: i32,
        width: i32,
        stride: i32,
        bit_depth: i32,
        edge_thresh: i32,
        mut host: impl FnMut(TfOp<'_>) -> TfRes,
    ) -> f64 {
        let Some((h, w, s, len)) = checked_noise_plane_len(height, width, stride) else {
            return -1.0;
        };
        let TfRes::F64(v) = host(TfOp::EstNoise16(h, w, s, len, bit_depth, edge_thresh)) else {
            unreachable!()
        };
        v
    }

    #[inline(always)]
    pub(super) fn estimate_noise_level_entry(
        plane_from: i32,
        plane_to: i32,
        bit_depth: i32,
        edge_thresh: i32,
        mut host: impl FnMut(TfOp<'_>) -> TfRes,
    ) {
        for plane in plane_from..=plane_to {
            host(TfOp::EstNoiseLvl(plane, bit_depth, edge_thresh));
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_temporal_filter_entry(
        block_size: BLOCK_SIZE,
        mb_row: i32,
        mb_col: i32,
        num_planes: i32,
        q_factor: i32,
        filter_strength: i32,
        tf_wgt_calc_lvl: i32,
        mut host: impl FnMut(TfOp<'_>) -> TfRes,
    ) {
        let np = num_planes as usize;
        let TfRes::ApplyMeta(hbd, min_sz, bd, ss_x, ss_y, strides, nl, mvs, mses) =
            host(TfOp::ApplyMeta(np))
        else {
            unreachable!()
        };
        let ok = apply_temporal_filter_core(
            block_size,
            mb_row,
            mb_col,
            np,
            bd,
            ss_x,
            ss_y,
            strides,
            min_sz,
            &nl[..np],
            &mvs,
            &mses,
            q_factor,
            filter_strength,
            tf_wgt_calc_lvl,
            |pl, po, pels, fo, rlen, cb| {
                host(TfOp::ApplyPlane(pl, po, pels, fo, rlen, hbd, cb));
            },
        );
        if !ok {
            host(TfOp::MemErr(false));
        }
    }

    #[inline(always)]
    pub(super) fn normalize_filtered_frame_entry(
        block_size: BLOCK_SIZE,
        mb_row: i32,
        mb_col: i32,
        num_planes: i32,
        mut host: impl FnMut(TfOp<'_>) -> TfRes,
    ) {
        let TfRes::NormInit(hbd, strides, ss_x, ss_y) = host(TfOp::NormInit) else {
            unreachable!()
        };
        let (mb_h, mb_w) = (
            i32::from(block_size_high[block_size as usize]),
            i32::from(block_size_wide[block_size as usize]),
        );
        let mut po = 0usize;
        for plane in 0..num_planes as usize {
            let ph = (mb_h >> ss_y[plane]) as usize;
            let pw = (mb_w >> ss_x[plane]) as usize;
            let fs = strides[usize::from(plane != 0)];
            let (br, bc) = ((mb_row as usize) * ph, (mb_col as usize) * pw);
            for i in 0..ph {
                host(TfOp::NormRow(
                    plane,
                    po + i * pw,
                    (br + i) * fs + bc,
                    pw,
                    hbd,
                ));
            }
            po += ph * pw;
        }
    }

    #[inline(always)]
    pub(super) fn build_row_init(
        tf_ctx: &TemporalFilterCtx,
        mbd: &MACROBLOCKD,
        ftf_dims: (i32, i32, i32, i32, i32, i32),
        hl_sf: &HIGH_LEVEL_SPEED_FEATURES,
        oxcf: &AV1EncoderConfig,
        avg_q: &[i32; 4],
        s: (i32, usize, i32, bool, FRAME_TYPE, aom_bit_depth_t),
    ) -> Box<RowInitData> {
        let (flags, y_cw, y_ch, y_stride, uv_stride, y_w) = ftf_dims;
        let (mb_row, num_planes, min_sz, force_int, ft, bd) = s;
        let block_size = BLOCK_64X64;
        let q_val = av1_convert_qindex_to_q(select_tf_qindex(&oxcf.rc_cfg, avg_q, ft), bd) as i32;
        let params = RowTfParams::extract(
            tf_ctx,
            mbd,
            y_stride,
            y_w,
            hl_sf,
            oxcf,
            mb_row,
            num_planes,
            block_size,
            min_sz,
            force_int,
            u32::from(ft) == KEY_FRAME,
        );
        Box::new(RowInitData {
            params,
            num_pels: tf_ctx.num_pels as usize,
            is_hbd: i32::from((flags & YV12_FLAG_HIGHBITDEPTH) != 0),
            step_param: av1_init_search_range(y_cw.max(y_ch)),
            q_val,
            mb_h: i32::from(block_size_high[block_size as usize]),
            mb_w: i32::from(block_size_wide[block_size as usize]),
            interp_f: av1_broadcast_interp_filter(MULTITAP_SHARP2),
            strides: [y_stride as usize, uv_stride as usize],
            ftf_min_sz: y_cw.min(y_ch),
            nl: tf_ctx.noise_levels,
            q_factor: tf_ctx.q_factor,
            wl: hl_sf.weight_calc_level_in_tf,
        })
    }

    #[inline(always)]
    pub(super) fn tf_do_filtering_row_entry(mb_row: i32, mut host: impl FnMut(TfOp<'_>) -> TfRes) {
        let TfRes::RowInit(init) = host(TfOp::RowInit(mb_row)) else {
            unreachable!()
        };
        let p = &init.params;
        let (ys, mut cur_yoff) = (p.y_stride, 0i32);
        tf_do_filtering_row_core(p, |op| match op {
            RowTfOp::ResetCol => {
                host(TfOp::ResetCol(init.num_pels));
                RowTfRes::Unit
            }
            RowTfOp::CheckSubBlkVar(mc, i, j) => {
                let off = (mb_row * init.mb_h * ys + mc * init.mb_w + i * ys + j) as isize;
                let TfRes::I32(v) = host(TfOp::SubBlkVar(off, init.is_hbd)) else {
                    unreachable!()
                };
                RowTfRes::I32(v)
            }
            RowTfOp::FramePresent(f) => {
                let TfRes::OptPairI32(o) = host(TfOp::FrameInfo(f)) else {
                    unreachable!()
                };
                RowTfRes::Bool(o.is_some())
            }
            RowTfOp::CheckFrameMatch(f) => {
                let TfRes::OptPairI32(Some((rs, rw))) = host(TfOp::FrameInfo(f)) else {
                    unreachable!()
                };
                RowTfRes::PairI32(rs, rw)
            }
            RowTfOp::BeginMotionSearch(f, mc, h, w) => {
                cur_yoff = mb_row * h * ys + mc * w;
                host(TfOp::BeginMs(f, cur_yoff, mb_row * (h / 4), mc * (w / 4)));
                let sv = if p.sharpness != 0 {
                    let TfRes::I64(v) = host(TfOp::SrcVar(w)) else {
                        unreachable!()
                    };
                    v
                } else {
                    i64::from(i32::MAX)
                };
                RowTfRes::I64(sv)
            }
            RowTfOp::FullpelSearch(bs, mi_r, mi_c, oi, oj, smv, mct) => {
                let bh = i32::from(block_size_high[bs as usize]) >> MI_SIZE_LOG2;
                let bw = i32::from(block_size_wide[bs as usize]) >> MI_SIZE_LOG2;
                let TfRes::FullMv(bm) = host(TfOp::FullMs((
                    bs,
                    mi_r,
                    mi_c,
                    bh,
                    bw,
                    cur_yoff + oi * ys + oj,
                    smv,
                    mct,
                    init.step_param,
                    init.q_val,
                ))) else {
                    unreachable!()
                };
                RowTfRes::FullMv(bm)
            }
            RowTfOp::IntegerMvError(fmv) => {
                let off = (cur_yoff + i32::from(fmv.row) * ys + i32::from(fmv.col)) as isize;
                let TfRes::U32(e) = host(TfOp::IntErr(off, cur_yoff as isize)) else {
                    unreachable!()
                };
                RowTfRes::U32(e)
            }
            RowTfOp::SubpelSearch(bs, fmv) => {
                let TfRes::Subpel(e, d, s, m, ok) = host(TfOp::SubMs(bs, get_mv_from_fullmv(&fmv)))
                else {
                    unreachable!()
                };
                RowTfRes::Subpel(e, d, s, m, ok)
            }
            RowTfOp::EndMotionSearch => {
                host(TfOp::EndMs);
                RowTfRes::Unit
            }
            RowTfOp::SelfFilter(f, mc, pl, po, h, w, pels) => {
                host(TfOp::SelfFilt((
                    f,
                    pl,
                    po,
                    (mb_row as usize) * h,
                    (mc as usize) * w,
                    h,
                    w,
                    init.is_hbd != 0,
                )));
                let _ = pels;
                RowTfRes::Unit
            }
            RowTfOp::BuildPredSubblock(f, pl, w16, h16, y, x, doff, pw, mv) => {
                let cp = get_conv_params(0, pl as i32, p.bd);
                host(TfOp::BuildPred((
                    f,
                    pl,
                    w16,
                    h16,
                    y,
                    x,
                    doff,
                    pw,
                    mv,
                    p.ss_x[pl],
                    p.ss_y[pl],
                    p.bd,
                    init.interp_f,
                    cp,
                )));
                RowTfRes::Unit
            }
            RowTfOp::ApplyFilter(mc, fs, np, mvs, mses) => {
                let ok = apply_temporal_filter_core(
                    BLOCK_64X64,
                    mb_row,
                    mc,
                    np as usize,
                    p.bd,
                    p.ss_x,
                    p.ss_y,
                    init.strides,
                    init.ftf_min_sz,
                    &init.nl[..np as usize],
                    mvs,
                    mses,
                    init.q_factor,
                    fs,
                    init.wl,
                    |pl, po, pels, fo, rlen, cb| {
                        host(TfOp::ApplyPlane(
                            pl,
                            po,
                            pels,
                            fo,
                            rlen,
                            init.is_hbd != 0,
                            cb,
                        ));
                    },
                );
                if !ok {
                    host(TfOp::MemErr(false));
                }
                RowTfRes::Unit
            }
            RowTfOp::Normalize(mc) => {
                normalize_filtered_frame_entry(
                    p.block_size,
                    mb_row,
                    mc,
                    p.num_planes as i32,
                    &mut host,
                );
                RowTfRes::Unit
            }
            RowTfOp::FrameDiff(mc) => {
                host(TfOp::FrameDiff(
                    mb_row,
                    mc,
                    init.mb_h >> p.ss_y[0],
                    init.mb_w >> p.ss_x[0],
                ));
                RowTfRes::Unit
            }
        });
    }

    #[inline(always)]
    pub(super) fn temporal_filter_entry(
        filter_idx_la: i32,
        gf_frame_index: i32,
        has_diff: bool,
        mut host: impl FnMut(TfOp<'_>) -> TfRes,
    ) {
        let mut meta = None;
        host(TfOp::TfSetup(
            filter_idx_la,
            gf_frame_index,
            has_diff,
            &mut |(ox, hl, rc), gfg, avg_q, c| {
                assert_tf_preconditions(
                    gfg.frame_parallel_level[gf_frame_index as usize] == 0,
                    c.5,
                );
                let q = av1_convert_qindex_to_q(
                    select_tf_qindex(&ox.rc_cfg, avg_q, gfg.frame_type[usize::from(c.0)]),
                    c.1,
                ) as i32;
                meta = Some(TfMeta {
                    update_type: gfg.update_type[gf_frame_index as usize],
                    frame_type: gfg.frame_type[gf_frame_index as usize],
                    is_fwd_kf: c.3,
                    la_depth: c.4,
                    frames_since_key: rc.frames_since_key,
                    frames_to_key: rc.frames_to_key,
                    num_planes: c.2,
                    q,
                    arnr_max_frames: ox.algo_cfg.arnr_max_frames,
                    adjust_num_frames: hl.adjust_num_frames_for_arf_filtering,
                    noise_y: c.6,
                    not_realtime: u32::from(ox.mode) != REALTIME,
                });
            },
        ));
        let m = meta.unwrap();
        let (max_b0, max_a0) = tf_window_bounds(
            m.la_depth,
            filter_idx_la,
            m.frames_since_key,
            m.frames_to_key,
        );
        let (max_before, max_after, accu0, accu1) =
            compute_accu_cor_coeffs(max_b0, max_a0, |i, after| {
                let off = if after {
                    filter_idx_la + i
                } else {
                    filter_idx_la - i + 1
                };
                let TfRes::OptF64(v) = host(TfOp::TfCor(off, after)) else {
                    unreachable!()
                };
                v
            });
        let mut nf = m.arnr_max_frames.max(1);
        nf = (nf
            + compute_adjust_num(
                nf,
                m.update_type,
                m.q,
                m.adjust_num_frames,
                m.frames_since_key,
                m.noise_y,
            ))
        .min(m.la_depth);
        let gfu_boost = if u32::from(m.frame_type) == KEY_FRAME {
            0
        } else {
            let TfRes::I32(b) = host(TfOp::TfArfBoost(
                filter_idx_la,
                max_before,
                max_after,
                m.not_realtime,
            )) else {
                unreachable!()
            };
            b
        };
        let (num_before, num_after) = compute_filter_window_counts(
            nf,
            m.frame_type,
            m.update_type,
            m.is_fwd_kf,
            max_before,
            max_after,
            gfu_boost,
            accu0,
            accu1,
        );
        let num_frames = num_before + 1 + num_after;
        for f in 0..num_frames {
            let TfRes::Bool(ok) = host(TfOp::TfPeek(f, f - num_before + filter_idx_la)) else {
                unreachable!()
            };
            assert_tf_buf_non_null(ok);
        }
        let TfRes::TfDims(npels, mbr, hbd, mt, match_ok) =
            host(TfOp::TfPrep(num_frames, num_before, m.num_planes, m.q))
        else {
            unreachable!()
        };
        assert_tf_ctx_valid(match_ok, num_frames, num_before);
        let TfRes::Bool(ok) = host(TfOp::TfAlloc(npels, hbd)) else {
            unreachable!()
        };
        if !ok {
            host(TfOp::MemErr(true));
        }
        if mt {
            host(TfOp::TfRunMt);
        } else {
            assert_tf_num_planes(m.num_planes);
            host(TfOp::TfStPrep(m.num_planes));
            for mr in 0..mbr {
                host(TfOp::TfStRow(mr));
            }
        }
        host(TfOp::TfFinish(!mt, has_diff, m.num_planes, hbd));
    }

    #[inline(always)]
    pub(super) fn tf_info_alloc_entry(mut host: impl FnMut(TfOp<'_>) -> TfRes) -> bool {
        let TfRes::Bool(on) = host(TfOp::InfoAllocInit) else {
            unreachable!()
        };
        if !on {
            return true;
        }
        for i in 0..TF_INFO_BUF_COUNT as isize {
            let TfRes::Bool(ok) = host(TfOp::InfoAllocSlot(i)) else {
                unreachable!()
            };
            if !ok {
                return false;
            }
        }
        true
    }

    #[inline(always)]
    pub(super) fn tf_info_filtering_entry(mut host: impl FnMut(TfOp<'_>) -> TfRes) {
        let (mut ran, mut valid, mut gfi, mut disp) = (false, [0; 2], [0; 2], [0; 2]);
        let mut slots = [(0usize, 0i32, 0i32); 2];
        let mut n_slots = 0usize;
        host(TfOp::InfoFiltInit(&mut |on, gf, v, g, d| {
            if on == 0 {
                return;
            }
            (ran, valid, gfi, disp) = (true, v, g, d);
            tf_info_filtering_core(
                gf.size,
                |idx| tf_info_gf_entry(gf, idx),
                &mut valid,
                &mut gfi,
                &mut disp,
                |bi, la_idx, gf_idx| {
                    slots[n_slots] = (bi, la_idx, gf_idx);
                    n_slots += 1;
                },
            );
        }));
        if ran {
            for &(bi, la_idx, gf_idx) in &slots[..n_slots] {
                host(TfOp::InfoFiltSlot(bi, la_idx, gf_idx));
            }
            host(TfOp::InfoFiltWrite(valid, gfi, disp));
        }
    }
}

struct TfCtx {
    cpi: *mut AV1_COMP,
    cpic: *const AV1_COMP,
    td: *mut ThreadData,
    mbd: *const MACROBLOCKD,
    ftf: *const YV12_BUFFER_CONFIG,
    out: *mut YV12_BUFFER_CONFIG,
    nl: *const f64,
    nlm: *mut f64,
    mvs: *const MV,
    mses: *const i32,
    pred: *const u8,
    accum: *mut u32,
    count: *mut u16,
    src8: *const u8,
    src16: *const u16,
    diff: *mut FRAME_DIFF,
    info: *mut TEMPORAL_FILTER_INFO,
    gfg: *const GF_GROUP,
    to_filter: *const YV12_BUFFER_CONFIG,
    stats: *const FIRSTPASS_STATS,
    s_start: *const FIRSTPASS_STATS,
    s_end: *const FIRSTPASS_STATS,
    cur_rf_y: *mut u8,
    ori_src: buf_2d,
    ori_pre: buf_2d,
    site_cfg: *const search_site_config,
    cost_list: [i32; 5],
    fms: MaybeUninit<FULLPEL_MOTION_SEARCH_PARAMS>,
    sms: MaybeUninit<SUBPEL_MOTION_SEARCH_PARAMS>,
    bstats: FULLPEL_MV_STATS,
    y_stride: i32,
    src_width: i32,
    st_ib: [*mut u8; 3],
    st_im: *mut *mut MB_MODE_INFO,
}

impl TfCtx {
    #[inline(always)]
    fn base() -> Self {
        Self {
            cpi: ptr::null_mut(),
            cpic: ptr::null(),
            td: ptr::null_mut(),
            mbd: ptr::null(),
            ftf: ptr::null(),
            out: ptr::null_mut(),
            nl: ptr::null(),
            nlm: ptr::null_mut(),
            mvs: ptr::null(),
            mses: ptr::null(),
            pred: ptr::null(),
            accum: ptr::null_mut(),
            count: ptr::null_mut(),
            src8: ptr::null(),
            src16: ptr::null(),
            diff: ptr::null_mut(),
            info: ptr::null_mut(),
            gfg: ptr::null(),
            to_filter: ptr::null(),
            stats: ptr::null(),
            s_start: ptr::null(),
            s_end: ptr::null(),
            cur_rf_y: ptr::null_mut(),
            ori_src: buf_2d {
                buf: ptr::null_mut(),
                buf0: ptr::null_mut(),
                width: 0,
                height: 0,
                stride: 0,
            },
            ori_pre: buf_2d {
                buf: ptr::null_mut(),
                buf0: ptr::null_mut(),
                width: 0,
                height: 0,
                stride: 0,
            },
            site_cfg: ptr::null(),
            cost_list: [0; 5],
            fms: MaybeUninit::uninit(),
            sms: MaybeUninit::uninit(),
            bstats: FULLPEL_MV_STATS {
                err_cost: 0,
                distortion: 0,
                sse: 0,
            },
            y_stride: 0,
            src_width: 0,
            st_ib: [ptr::null_mut(); 3],
            st_im: ptr::null_mut(),
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn with_apply(
        ftf: *const YV12_BUFFER_CONFIG,
        mbd: *const MACROBLOCKD,
        nl: *const f64,
        mvs: *const MV,
        mses: *const i32,
        pred: *const u8,
        accum: *mut u32,
        count: *mut u16,
    ) -> Self {
        let mut s = Self::base();
        (s.ftf, s.mbd, s.nl, s.mvs, s.mses, s.pred, s.accum, s.count) =
            (ftf, mbd, nl, mvs, mses, pred, accum, count);
        s
    }

    #[inline(always)]
    fn with_row(cpi: *mut AV1_COMP, td: *mut ThreadData) -> Self {
        let mut s = Self::base();
        (s.cpi, s.td) = (cpi, td);
        s
    }

    #[inline(always)]
    fn with_src8(src8: *const u8) -> Self {
        let mut s = Self::base();
        s.src8 = src8;
        s
    }

    #[inline(always)]
    fn with_src16(src16: *const u16) -> Self {
        let mut s = Self::base();
        s.src16 = src16;
        s
    }

    #[inline(always)]
    fn with_nl(ftf: *const YV12_BUFFER_CONFIG, nlm: *mut f64) -> Self {
        let mut s = Self::base();
        (s.ftf, s.nlm) = (ftf, nlm);
        s
    }

    #[inline(always)]
    fn with_tf(cpi: *mut AV1_COMP, diff: *mut FRAME_DIFF, out: *mut YV12_BUFFER_CONFIG) -> Self {
        let mut s = Self::base();
        (s.cpi, s.diff, s.out) = (cpi, diff, out);
        s
    }

    #[inline(always)]
    fn with_info_c(info: *mut TEMPORAL_FILTER_INFO, cpic: *const AV1_COMP) -> Self {
        let mut s = Self::base();
        (s.info, s.cpic) = (info, cpic);
        s
    }

    #[inline(always)]
    fn with_info_filt(
        info: *mut TEMPORAL_FILTER_INFO,
        cpi: *mut AV1_COMP,
        gfg: *const GF_GROUP,
    ) -> Self {
        let mut s = Self::base();
        (s.info, s.cpi, s.gfg) = (info, cpi, gfg);
        s
    }

    #[cfg(test)]
    #[inline(always)]
    fn with_norm(
        mbd: *const MACROBLOCKD,
        accum: *mut u32,
        count: *mut u16,
        out: *mut YV12_BUFFER_CONFIG,
    ) -> Self {
        let mut s = Self::base();
        (s.mbd, s.accum, s.count, s.out) = (mbd, accum, count, out);
        s
    }
}

const TF_MEM_ERR: *const ::core::ffi::c_char = c"Error allocating temporal filter data".as_ptr();
static TF_ZERO: Aligned32<[u16; 16384]> = Aligned32([0; 16384]);

// SAFETY: `exec_tf` is only called from `pub unsafe extern "C-unwind" fn` entry points
// and internal tests that establish the exact pointer preconditions of the selected `TfOp`.
// Its caller guarantees that `s` holds the pointers the operation uses, that the
// operations come in the order of the original function (`RowInit` before every other
// one of a row, `BeginMs` before the searches it prepares, `TfSetup` before the rest
// of a frame), since later ones use what earlier ones stored in `s`, that indices,
// offsets and lengths are those of the frame and block in progress, and that a
// callback issues no operation.
// All `(*cpi)` / `(*cm)` accesses project disjoint fields only (never whole-struct
// `&*cpi` or `&*cm`), and concurrent worker paths slice strictly disjoint `mb_row`
// stripes of `output_frame` as `MaybeUninit`.
#[inline(always)]
unsafe fn exec_tf(s: &mut TfCtx, op: core::TfOp<'_>) -> core::TfRes {
    use core::{TfOp as O, TfRes as R};
    let (c, td, mbd, mut sse, mut out) = (s.cpi, s.td, s.mbd, 0u32, R::Unit);
    match op {
        O::ApplyMeta(n) => {
            let (f, mut nl) = (&*s.ftf, [0.0; 3]);
            nl[..n].copy_from_slice(rp(s.nl, n));
            let (s0, cw, ch) = (
                f.c2rust_unnamed_3.strides,
                f.c2rust_unnamed_1.crop_widths[0],
                f.c2rust_unnamed_2.crop_heights[0],
            );
            let (hb, ms, sx, sy, st) =
                core::apply_tf_extract_dims(f.flags, cw, ch, [s0[0] as _, s0[1] as _], &*mbd);
            out = R::ApplyMeta(
                hb,
                ms,
                (*mbd).bd,
                sx,
                sy,
                st,
                nl,
                *s.mvs.cast(),
                *s.mses.cast(),
            );
        }
        O::ApplyPlane(pl, po, pels, fo, rl, hb, cb) => {
            let (rb, a, cnt) = (
                (*s.ftf).c2rust_unnamed_4.buffers[pl],
                rpm(s.accum.add(po), pels),
                rpm(s.count.add(po), pels),
            );
            let ps = if hb {
                core::PlaneSamples::U16(
                    rp(short_p(rb).add(fo), rl),
                    rp(short_p(s.pred).add(po), pels),
                )
            } else {
                core::PlaneSamples::U8(rp(rb.add(fo), rl), rp(s.pred.add(po), pels))
            };
            cb(ps, a, cnt);
        }
        O::MemErr(ic) => int_err(
            if ic {
                (*c).common.error
            } else {
                (*mbd).error_info
            },
            AOM_CODEC_MEM_ERROR,
            TF_MEM_ERR,
        ),
        O::NormInit => {
            let (o, p, s0) = (&*s.out, &(*mbd).plane, (*s.out).c2rust_unnamed_3.strides);
            let sx = [p[0].subsampling_x, p[1].subsampling_x, p[2].subsampling_x];
            let sy = [p[0].subsampling_y, p[1].subsampling_y, p[2].subsampling_y];
            out = R::NormInit(
                (o.flags & YV12_FLAG_HIGHBITDEPTH) != 0,
                [s0[0] as _, s0[1] as _],
                sx,
                sy,
            );
        }
        O::NormRow(pl, ao, do_, pw, hb) => {
            let (a, cnt) = (rp(s.accum.add(ao), pw), rp(s.count.add(ao), pw));
            let (b8, dv) = (
                (*s.out).c2rust_unnamed_4.buffers[pl],
                &*(&raw const OD_DIVU_SMALL_CONSTS),
            );
            if hb {
                core::normalize_filtered_row_u16(a, cnt, rpm(short_p(b8).add(do_).cast(), pw), dv);
            } else {
                core::normalize_filtered_row_u8(a, cnt, rpm(b8.add(do_).cast(), pw), dv);
            }
        }
        O::RowInit(mr) => {
            let (tc, cm, tfd) = (
                &raw const (*c).tf_ctx,
                &raw const (*c).common,
                &raw mut (*td).tf_data,
            );
            (s.fms, s.sms) = (MaybeUninit::zeroed(), MaybeUninit::zeroed());
            let ftf = (*tc).frames[(*tc).filter_frame_idx as usize] as *const YV12_BUFFER_CONFIG;
            (s.ftf, s.out, s.mbd) = (ftf, (*tc).output_frame, &raw const (*td).mb.e_mbd);
            (s.accum, s.count, s.pred) = ((*tfd).accum, (*tfd).count, (*tfd).pred);
            let (f, s0) = (&*ftf, (*ftf).c2rust_unnamed_3.strides);
            (s.y_stride, s.src_width) = (s0[0], f.c2rust_unnamed.widths[0]);
            let ft = (*(*c).ppi).gf_group.frame_type[usize::from((*c).gf_frame_index)];
            let fd = (
                f.flags,
                f.c2rust_unnamed_1.crop_widths[0],
                f.c2rust_unnamed_2.crop_heights[0],
                s0[0],
                s0[1],
                s.src_width,
            );
            let sc = (
                mr,
                npl(cm) as usize,
                (*cm).width.min((*cm).height),
                (*cm).features.cur_frame_force_integer_mv,
                ft,
                (*(*cm).seq_params).bit_depth,
            );
            let (aq, f0) = (&(*(*c).ppi).p_rc.avg_frame_qindex, core::build_row_init);
            out = R::RowInit(f0(&*tc, &*s.mbd, fd, &(*c).sf.hl_sf, &(*c).oxcf, aq, sc));
        }
        O::ResetCol(n) => {
            s.accum.write_bytes(0, n);
            s.count.write_bytes(0, n);
        }
        O::SubBlkVar(o, hb) => {
            let (vf, b) = (
                (*(*c).ppi).fn_ptr[BLOCK_4X4 as usize].vf,
                (*s.ftf).c2rust_unnamed_4.buffers[0],
            );
            out = R::I32(calc_nv(vf, b.offset(o), s.y_stride, hb));
        }
        O::FrameInfo(f) => {
            let r = (*c).tf_ctx.frames[f as usize];
            out = R::OptPairI32((!r.is_null()).then(|| {
                (
                    (*r).c2rust_unnamed_3.strides[0],
                    (*r).c2rust_unnamed.widths[0],
                )
            }));
        }
        O::BeginMs(f, yo, mr, mc) => {
            let (rf, mb) = ((*c).tf_ctx.frames[f as usize], &raw mut (*td).mb);
            s.cur_rf_y = (*rf).c2rust_unnamed_4.buffers[0];
            let (fy, ry, ys, sw) = (
                (*s.ftf).c2rust_unnamed_4.buffers[0].offset(yo as _),
                s.cur_rf_y.offset(yo as _),
                s.y_stride,
                s.src_width,
            );
            (s.ori_src, s.ori_pre) =
                core::setup_tf_motion_search_mb(&mut *mb, fy, ry, ys, sw, mr, mc);
            s.site_cfg = site_cfg(c, mb, NSTEP as _);
        }
        O::SrcVar(w) => {
            let (mb, p) = (&raw const (*td).mb, TF_ZERO.0.as_ptr());
            let dp = if is_hbd(&raw const (*mb).e_mbd) != 0 {
                ((p as usize) >> 1) as *const u8
            } else {
                p.cast()
            };
            let vf = (*(*c).ppi).fn_ptr[BLOCK_64X64 as usize].vf.unwrap();
            out = R::I64(i64::from(vf(
                (*mb).plane[0].src.buf,
                s.y_stride,
                dp,
                w,
                &raw mut sse,
            )));
        }
        O::FullMs((bs, mr, mc, bh, bw, yo, smv, me, st, dm)) => {
            let (mp, mb, bp) = (
                &raw const (*c).common.mi_params,
                &raw mut (*td).mb,
                (*c).oxcf.border_in_pixels,
            );
            mv_rl(mp, &raw mut (*mb).mv_limits, mr, bh, bp);
            mv_cl(mp, &raw mut (*mb).mv_limits, mc, bw, bp);
            (*mb).plane[0].src.buf = (*s.ftf).c2rust_unnamed_4.buffers[0].offset(yo as _);
            (*mb).e_mbd.plane[0].pre[0].buf = s.cur_rf_y.offset(yo as _);
            let (fms, kz, sc, ns) = (
                s.fms.as_mut_ptr(),
                &raw const kZeroMv,
                s.site_cfg,
                NSTEP as _,
            );
            mk_fms(fms, c, mb, bs, kz, smv, sc, ns, 0);
            core::configure_tf_fms(
                &mut *fms,
                me,
                u32::from((*c).sf.mv_sf.prune_mesh_search),
                dm,
            );
            let (mut bm, cl, bs0) = (
                FULLPEL_MV { row: 0, col: 0 },
                ccl(c, s.cost_list.as_mut_ptr()),
                &raw mut s.bstats,
            );
            full_ps(smv, fms, st, cl, &raw mut bm, bs0, nm());
            out = R::FullMv(bm);
        }
        O::IntErr(o, cur) => {
            let (vf, fb) = (
                (*(*c).ppi).fn_ptr[BLOCK_64X64 as usize].vf.unwrap(),
                (*s.ftf).c2rust_unnamed_4.buffers[0],
            );
            out = R::U32(vf(
                s.cur_rf_y.offset(o),
                s.y_stride,
                fb.offset(cur),
                s.y_stride,
                &raw mut sse,
            ));
        }
        O::SubMs(bs, smv) => {
            let (cm, mb, sp) = (&raw mut (*c).common, &raw mut (*td).mb, s.sms.as_mut_ptr());
            mk_sms(sp, c, mb, bs, &raw const kZeroMv, s.cost_list.as_ptr());
            let sms = &mut *sp;
            core::configure_tf_sms(sms);
            s.bstats.err_cost = 0;
            let (ok, mut om, mut d) = (sub_rng(&raw mut sms.mv_limits, smv) != 0, kZeroMv, 0);
            let e = if ok {
                let f = (*c).mv_search_params.find_fractional_mv_step.unwrap();
                let (xd, b0) = (&raw mut (*mb).e_mbd, &raw mut s.bstats);
                let (op, dp, sp0) = (&raw mut om, &raw mut d, &raw mut sse);
                f(xd, cm, sms, smv, b0, op, dp, sp0, nm()) as u32
            } else {
                0
            };
            out = R::Subpel(e, d, sse, om, ok);
        }
        O::EndMs => {
            ((*td).mb.plane[0].src, (*td).mb.e_mbd.plane[0].pre[0]) = (s.ori_src, s.ori_pre)
        }
        O::SelfFilt((fi, pl, po, r0, c0, ph, pw, hb)) => {
            let (f, n) = (&*(*c).tf_ctx.frames[fi as usize], ph * pw);
            let (acc, cnt) = (rpm(s.accum.add(po), n), rpm(s.count.add(po), n));
            let fs = f.c2rust_unnamed_3.strides[usize::from(pl != 0)] as usize;
            let (b8, fo, ln) = (
                f.c2rust_unnamed_4.buffers[pl],
                r0 * fs + c0,
                (ph - 1) * fs + pw,
            );
            if hb {
                let p = rp(short_p(b8).add(fo), ln);
                core::apply_temporal_filter_self_plane_u16(p, fs, ph, pw, acc, cnt);
            } else {
                let p = rp(b8.add(fo), ln);
                core::apply_temporal_filter_self_plane_u8(p, fs, ph, pw, acc, cnt);
            }
        }
        O::BuildPred((fi, pl, w, h, r, k, po, ps, mv, sx, sy, bd, fl, cp)) => {
            let (f, di, mut ip) = (
                &*(*c).tf_ctx.frames[fi as usize],
                usize::from(pl != 0),
                zeroed(),
            );
            let (b0, w0) = (f.c2rust_unnamed_4.buffers[pl], f.c2rust_unnamed.widths[di]);
            let (h0, s0) = (
                f.c2rust_unnamed_0.heights[di],
                f.c2rust_unnamed_3.strides[di],
            );
            let rb = core::make_ref_buf_2d(b0, w0, h0, s0);
            let (hb, sf) = (
                i32::from((f.flags & YV12_FLAG_HIGHBITDEPTH) != 0),
                &raw const (*c).tf_ctx.sf,
            );
            init_ip(
                &raw mut ip,
                w,
                h,
                r,
                k,
                sx,
                sy,
                bd,
                hb,
                0,
                sf,
                &raw const rb,
                fl,
            );
            ip.conv_params = cp;
            let dst = s.pred.cast_mut().offset(po as _);
            bld_1ip(dst, ps, &raw const mv, &raw mut ip);
        }
        O::FrameDiff(mr, mc, yh, yw) => {
            let (o, f, ys) = (&*s.out, &*s.ftf, s.y_stride);
            let (fs, vf) = (
                o.c2rust_unnamed_3.strides[0],
                (*(*c).ppi).fn_ptr[BLOCK_64X64 as usize].vf.unwrap(),
            );
            let (a, b) = (
                f.c2rust_unnamed_4.buffers[0].offset((mr * yh * ys + mc * yw) as _),
                o.c2rust_unnamed_4.buffers[0].offset((mr * yh * fs + mc * yw) as _),
            );
            vf(a, ys, b, fs, &raw mut sse);
            core::accum_frame_diff(&mut (*td).tf_data.diff, sse);
        }
        O::EstNoise8(h, w, st, ln, et) => {
            out = R::F64(core::estimate_noise_from_single_plane_u8(
                rp(s.src8, ln),
                h,
                w,
                st,
                et,
            ))
        }
        O::EstNoise16(h, w, st, ln, bd, et) => {
            out = R::F64(core::estimate_noise_from_single_plane_u16(
                rp(s.src16, ln),
                h,
                w,
                st,
                bd,
                et,
            ))
        }
        O::EstNoiseLvl(pl, bd, et) => {
            let (f, uv) = (&*s.ftf, usize::from(pl != AOM_PLANE_Y));
            let (h, w, st, src) = (
                f.c2rust_unnamed_2.crop_heights[uv],
                f.c2rust_unnamed_1.crop_widths[uv],
                f.c2rust_unnamed_3.strides[uv],
                f.c2rust_unnamed_4.buffers[pl as usize],
            );
            *s.nlm.offset(pl as _) = if (f.flags & YV12_FLAG_HIGHBITDEPTH) != 0 {
                av1_highbd_estimate_noise_from_single_plane_c(short_p(src), h, w, st, bd, et)
            } else {
                av1_estimate_noise_from_single_plane_c(src, h, w, st, et)
            };
        }
        O::TfSetup(la, gfi, hd, cb) => {
            let (tc, ppi, cm) = (&raw mut (*c).tf_ctx, (*c).ppi, &raw const (*c).common);
            let (gfg, buf) = (
                &raw const (*ppi).gf_group,
                la_pk((*ppi).lookahead, la, (*c).compressor_stage),
            );
            ((*tc).num_frames, (*tc).filter_frame_idx) = (0, -1);
            ((*tc).output_frame, (*tc).compute_frame_diff) = (s.out, i32::from(hd));
            let (np_, bd, et) = (
                npl(cm),
                (*(*cm).seq_params).bit_depth,
                NOISE_ESTIMATION_EDGE_THRESHOLD,
            );
            if !buf.is_null() {
                s.to_filter = &raw const (*buf).img;
                let (nl, f) = (
                    (&raw mut (*tc).noise_levels).cast(),
                    av1_estimate_noise_level,
                );
                f(s.to_filter, nl, 0, np_ - 1, bd as _, et);
            }
            let (sc, off) = (
                (*ppi).twopass.stats_buf_ctx,
                -isize::from((*c).rc.frames_since_key == 0),
            );
            (s.stats, s.s_start, s.s_end) = (
                (*c).twopass_frame.stats_in.offset(off),
                (*sc).stats_in_start,
                (*sc).stats_in_end,
            );
            let ld = la_dep((*ppi).lookahead, (*c).compressor_stage) as i32;
            let r = (&(*c).oxcf, &(*c).sf.hl_sf, &(*c).rc);
            let a = (
                (*c).gf_frame_index,
                bd,
                np_,
                fwd_kf(gfg, gfi) != 0,
                ld,
                !buf.is_null(),
                (*tc).noise_levels[0],
            );
            cb(r, &*gfg, &(*ppi).p_rc.avg_frame_qindex, a);
        }
        O::TfCor(o, aft) => {
            let p = s.stats.offset(o as _);
            out =
                R::OptF64((if aft { p < s.s_end } else { p > s.s_start }).then(|| (*p).cor_coeff));
        }
        O::TfArfBoost(la, mb, ma, nr) => {
            let p = (*c).ppi;
            let (tp, tf, rc, fi) = (
                &raw mut (*p).twopass,
                &raw mut (*c).twopass_frame,
                &raw mut (*p).p_rc,
                &raw mut (*c).frame_info,
            );
            out = R::I32(arf_boost(tp, tf, rc, fi, la, mb, ma, nm(), nm(), 0, nr));
        }
        O::TfPeek(f, o) => {
            let b = la_pk((*(*c).ppi).lookahead, o, (*c).compressor_stage);
            if !b.is_null() {
                (*c).tf_ctx.frames[f as usize] = &raw mut (*b).img;
            }
            out = R::Bool(!b.is_null());
        }
        O::TfPrep(nf, nb, np_, q) => {
            let (tc, sp, mbd) = (
                &raw mut (*c).tf_ctx,
                (*c).common.seq_params,
                &raw mut (*c).td.mb.e_mbd,
            );
            ((*tc).num_frames, (*tc).filter_frame_idx) = (nf, nb);
            src_pl(&raw mut (*c).td.mb, s.to_filter, 0, 0, np_, (*sp).sb_size);
            blk_pl(mbd, (*sp).subsampling_x, (*sp).subsampling_y, np_);
            let (f0, ft) = (&*(*tc).frames[0], &*s.to_filter);
            let (w0, h0) = (
                f0.c2rust_unnamed_1.crop_widths[0],
                f0.c2rust_unnamed_2.crop_heights[0],
            );
            sf_frm(&raw mut (*tc).sf, w0, h0, w0, h0);
            let (wt, ht) = (
                ft.c2rust_unnamed_1.crop_widths[0],
                ft.c2rust_unnamed_2.crop_heights[0],
            );
            let (npels, mbr, mbc, hbd) =
                core::compute_tf_ctx_dims(ft.flags, wt, ht, &*mbd, np_ as _);
            ((*tc).num_pels, (*tc).mb_rows, (*tc).mb_cols) = (npels, mbr, mbc);
            ((*tc).is_highbitdepth, (*tc).q_factor) = (hbd, q);
            let ok = (*tc).frames[nb as usize] == s.to_filter.cast_mut();
            out = R::TfDims(npels, mbr, hbd, (*c).mt_info.num_workers > 1, ok);
        }
        O::TfAlloc(n, h) => out = R::Bool(tf_alloc_and_reset_data(&raw mut (*c).td.tf_data, n, h)),
        O::TfRunMt => tf_mt(c),
        O::TfStPrep(np_) => {
            let (mbd, tfd) = (&raw mut (*c).td.mb.e_mbd, &raw mut (*c).td.tf_data);
            tf_save_state(mbd, &raw mut s.st_im, s.st_ib.as_mut_ptr(), np_);
            tf_setup_macroblockd(mbd, tfd, &raw const (*c).tf_ctx.sf);
        }
        O::TfStRow(mr) => av1_tf_do_filtering_row(c, &raw mut (*c).td, mr),
        O::TfFinish(rst, hd, np_, hbd) => {
            let (mbd, tfd) = (&raw mut (*c).td.mb.e_mbd, &raw mut (*c).td.tf_data);
            if rst {
                tf_restore_state(mbd, s.st_im, s.st_ib.as_mut_ptr(), np_);
            }
            if hd {
                *s.diff = (*tfd).diff;
            }
            tf_dealloc_data(tfd, hbd);
        }
        O::InfoAllocInit => {
            (*s.info).is_temporal_filter_on = av1_is_temporal_filter_on(&raw const (*s.cpic).oxcf);
            out = R::Bool((*s.info).is_temporal_filter_on != 0);
        }
        O::InfoAllocSlot(i) => {
            let (ox, sp, f) = (&(*s.cpic).oxcf, &*(*s.cpic).common.seq_params, realloc_fb);
            let b = (&raw mut (*s.info).tf_buf)
                .cast::<YV12_BUFFER_CONFIG>()
                .offset(i);
            let (w, h, bp, al, ap) = (
                ox.frm_dim_cfg.width,
                ox.frm_dim_cfg.height,
                ox.border_in_pixels,
                (*s.cpic).common.features.byte_alignment,
                (*s.cpic).alloc_pyramid,
            );
            let (sx, sy, hb) = (
                sp.subsampling_x,
                sp.subsampling_y,
                i32::from(sp.use_highbitdepth),
            );
            out = R::Bool(f(b, w, h, sx, sy, hb, bp, al, nm(), None, nm(), ap, 0) == 0);
        }
        O::InfoFiltInit(cb) => {
            let i = &*s.info;
            cb(
                i.is_temporal_filter_on,
                &*s.gfg,
                i.tf_buf_valid,
                i.tf_buf_gf_index,
                i.tf_buf_display_index_offset,
            );
        }
        O::InfoFiltSlot(bi, la, gfi) => {
            let ob = (&raw mut (*s.info).tf_buf)
                .cast::<YV12_BUFFER_CONFIG>()
                .add(bi);
            let df = (&raw mut (*s.info).frame_diff).cast::<FRAME_DIFF>().add(bi);
            av1_temporal_filter(c, la, gfi, df, ob);
            ext_bdr(ob, npl(&raw const (*c).common));
        }
        O::InfoFiltWrite(v, g, d) => {
            let i = &mut *s.info;
            (
                i.tf_buf_valid,
                i.tf_buf_gf_index,
                i.tf_buf_display_index_offset,
            ) = (v, g, d);
        }
    }
    out
}

// SAFETY: caller guarantees `tf_data` is writable and `num_pels >= 0`.
// Clears pointers before allocating so `tf_dealloc_data` on failure never frees
// stale handles.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tf_alloc_and_reset_data(
    t: *mut TemporalFilterData,
    num_pels: i32,
    hbd: i32,
) -> bool {
    let n = num_pels as usize;
    let pr = if hbd != 0 {
        (aom_memalign(32, n.wrapping_mul(2)) as usize >> 1) as _
    } else {
        aom_memalign(32, n) as _
    };
    ((*t).tmp_mbmi, (*t).accum, (*t).count, (*t).pred) = (
        aom_calloc(1, size_of::<MB_MODE_INFO>()) as _,
        aom_memalign(16, n.wrapping_mul(4)) as _,
        aom_memalign(16, n.wrapping_mul(2)) as _,
        pr,
    );
    let ok = !(*t).tmp_mbmi.is_null()
        && !(*t).accum.is_null()
        && !(*t).count.is_null()
        && !(*t).pred.is_null();
    if ok {
        (*t).diff = FRAME_DIFF { sum: 0, sse: 0 };
    }
    ok
}

// SAFETY: caller guarantees `mbd`, `tf_data` (with non-null `tmp_mbmi`), and
// `scale` are valid pointers owned by the current thread.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tf_setup_macroblockd(
    mbd: *mut MACROBLOCKD,
    tf_data: *mut TemporalFilterData,
    scale: *const scale_factors,
) {
    ((*mbd).block_ref_scale_factors, (*mbd).mi) = ([scale; 2], &raw mut (*tf_data).tmp_mbmi);
    (**(*mbd).mi).motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
}

// SAFETY: caller guarantees `tf_data` pointers were allocated by
// `tf_alloc_and_reset_data` with matching `is_high_bitdepth`, or are null.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tf_dealloc_data(t: *mut TemporalFilterData, hbd: i32) {
    if hbd != 0 {
        (*t).pred = short_p((*t).pred).cast();
    }
    for p in [
        (*t).tmp_mbmi.cast(),
        (*t).accum.cast(),
        (*t).count.cast(),
        (*t).pred.cast(),
    ] {
        aom_free(p);
    }
    ((*t).tmp_mbmi, (*t).accum, (*t).count, (*t).pred) = (nm(), nm(), nm(), nm());
}

// SAFETY: caller guarantees `mbd` is valid, `input_mbmi` is writable, and
// `input_buffer` has room for `num_planes` pointers.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tf_save_state(
    m: *mut MACROBLOCKD,
    im: *mut *mut *mut MB_MODE_INFO,
    ib: *mut *mut u8,
    np_: i32,
) {
    for i in 0..np_ as usize {
        *ib.add(i) = (*m).plane[i].pre[0].buf;
    }
    *im = (*m).mi;
}

// SAFETY: caller guarantees `mbd` is valid and `input_buffer` holds
// `num_planes` saved pointers from `tf_save_state`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tf_restore_state(
    m: *mut MACROBLOCKD,
    im: *mut *mut MB_MODE_INFO,
    ib: *mut *mut u8,
    np_: i32,
) {
    for i in 0..np_ as usize {
        (*m).plane[i].pre[0].buf = *ib.add(i);
    }
    (*m).mi = im;
}

// SAFETY: caller guarantees `frame_to_filter`, `mbd`, `noise_levels` (`num_planes`
// entries), `subblock_mvs` (16), `subblock_mses` (16), `pred` (initialized for
// all planes, `CONVERT_TO_BYTEPTR`-encoded for HBD), `accum`, and `count` are
// valid for the current block.
pub unsafe extern "C-unwind" fn av1_apply_temporal_filter_c(
    f: *const YV12_BUFFER_CONFIG,
    m: *const MACROBLOCKD,
    bs: BLOCK_SIZE,
    r: i32,
    c: i32,
    np_: i32,
    nl: *const f64,
    mvs: *const MV,
    mses: *const i32,
    q: i32,
    fs: i32,
    lvl: i32,
    p: *const u8,
    a: *mut u32,
    cnt: *mut u16,
) {
    let mut ctx = TfCtx::with_apply(f, m, nl, mvs, mses, p, a, cnt);
    core::apply_temporal_filter_entry(bs, r, c, np_, q, fs, lvl, |o| exec_tf(&mut ctx, o));
}

// SAFETY: same preconditions as `av1_apply_temporal_filter_c`.
pub unsafe extern "C-unwind" fn av1_highbd_apply_temporal_filter_c(
    f: *const YV12_BUFFER_CONFIG,
    m: *const MACROBLOCKD,
    bs: BLOCK_SIZE,
    r: i32,
    c: i32,
    np: i32,
    nl: *const f64,
    mvs: *const MV,
    mses: *const i32,
    q: i32,
    fs: i32,
    lvl: i32,
    p: *const u8,
    a: *mut u32,
    cnt: *mut u16,
) {
    let g = av1_apply_temporal_filter_c;
    g(f, m, bs, r, c, np, nl, mvs, mses, q, fs, lvl, p, a, cnt);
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
    let mut ctx = TfCtx::with_row(cpi, td);
    core::tf_do_filtering_row_entry(mb_row, |o| exec_tf(&mut ctx, o));
}

// SAFETY: caller guarantees `src` points to `height` readable rows of `width`
// `u8` samples at `stride` whenever `height >= 3 && width >= 3`.
pub unsafe extern "C-unwind" fn av1_estimate_noise_from_single_plane_c(
    src: *const u8,
    h: i32,
    w: i32,
    st: i32,
    et: i32,
) -> f64 {
    let mut ctx = TfCtx::with_src8(src);
    core::estimate_noise_u8_entry(h, w, st, et, |o| exec_tf(&mut ctx, o))
}

// SAFETY: caller guarantees `src16` points to `height` readable rows of `width`
// `u16` samples at `stride` whenever `height >= 3 && width >= 3`, and
// `bit_depth >= 8`.
pub unsafe extern "C-unwind" fn av1_highbd_estimate_noise_from_single_plane_c(
    src16: *const u16,
    h: i32,
    w: i32,
    st: i32,
    bd: i32,
    et: i32,
) -> f64 {
    let mut ctx = TfCtx::with_src16(src16);
    core::estimate_noise_u16_entry(h, w, st, bd, et, |o| exec_tf(&mut ctx, o))
}

// SAFETY: caller guarantees `frame` is valid and `noise_level` has writable
// slots through index `plane_to` (`plane_from..=plane_to` within `0..3`).
pub unsafe extern "C-unwind" fn av1_estimate_noise_level(
    f: *const YV12_BUFFER_CONFIG,
    nl: *mut f64,
    p0: i32,
    p1: i32,
    bd: i32,
    et: i32,
) {
    let mut ctx = TfCtx::with_nl(f, nl);
    core::estimate_noise_level_entry(p0, p1, bd, et, |o| exec_tf(&mut ctx, o));
}

// SAFETY: caller guarantees `frame` and `frame_diff` are valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_check_show_filtered_frame(
    f: *const YV12_BUFFER_CONFIG,
    fd: *const FRAME_DIFF,
    qi: i32,
    bd: aom_bit_depth_t,
    ov: i32,
    s2: i32,
) -> i32 {
    if ov == 0 || s2 != 0 {
        return 1;
    }
    let (h, w, q) = (
        (*f).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        (*f).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        i32::from(av1_ac_quant_QTX(qi, 0, bd)),
    );
    core::check_show_filtered_frame(h, w, *fd, q)
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with valid
// lookahead buffer, `ppi->gf_group`, and `output_frame`, and `frame_diff` is
// either null or writable.
pub unsafe extern "C-unwind" fn av1_temporal_filter(
    c: *mut AV1_COMP,
    la: i32,
    gi: i32,
    fd: *mut FRAME_DIFF,
    of: *mut YV12_BUFFER_CONFIG,
) {
    let mut ctx = TfCtx::with_tf(c, fd, of);
    core::temporal_filter_entry(la, gi, !fd.is_null(), |o| exec_tf(&mut ctx, o));
}

// SAFETY: caller guarantees `oxcf` points to an initialized `AV1EncoderConfig`.
pub unsafe extern "C-unwind" fn av1_is_temporal_filter_on(o: *const AV1EncoderConfig) -> i32 {
    core::is_temporal_filter_on((*o).algo_cfg.arnr_max_frames, (*o).gf_cfg.lag_in_frames)
}

// SAFETY: caller guarantees `tf_info` is valid and `cpi` has initialized
// `oxcf` and `common.seq_params`.
pub unsafe extern "C-unwind" fn av1_tf_info_alloc(
    ti: *mut TEMPORAL_FILTER_INFO,
    c: *const AV1_COMP,
) -> bool {
    let mut ctx = TfCtx::with_info_c(ti, c);
    core::tf_info_alloc_entry(|o| exec_tf(&mut ctx, o))
}

// SAFETY: caller guarantees `tf_info` points to an initialized
// `TEMPORAL_FILTER_INFO`.
pub unsafe extern "C-unwind" fn av1_tf_info_free(t: *mut TEMPORAL_FILTER_INFO) {
    if (*t).is_temporal_filter_on == 0 {
        return;
    }
    let b = (&raw mut (*t).tf_buf).cast::<YV12_BUFFER_CONFIG>();
    for i in 0..TF_INFO_BUF_COUNT as isize {
        free_fb(b.offset(i));
    }
    free_fb(&raw mut (*t).tf_buf_second_arf);
}

// SAFETY: caller guarantees `tf_info` is writable.
pub unsafe extern "C-unwind" fn av1_tf_info_reset(t: *mut TEMPORAL_FILTER_INFO) {
    (
        (*t).tf_buf_valid,
        (*t).tf_buf_gf_index,
        (*t).tf_buf_display_index_offset,
    ) = ([0; 2], [0; 2], [0; 2]);
}

// SAFETY: caller guarantees `tf_info`, `cpi`, and `gf_group` are valid on the
// main thread.
pub unsafe extern "C-unwind" fn av1_tf_info_filtering(
    ti: *mut TEMPORAL_FILTER_INFO,
    c: *mut AV1_COMP,
    g: *const GF_GROUP,
) {
    let mut ctx = TfCtx::with_info_filt(ti, c, g);
    core::tf_info_filtering_entry(|o| exec_tf(&mut ctx, o));
}

// SAFETY: caller guarantees `tf_info` is initialized and `frame_diff` is
// writable whenever a matching valid buffer exists.
pub unsafe extern "C-unwind" fn av1_tf_info_get_filtered_buf(
    ti: *mut TEMPORAL_FILTER_INFO,
    gi: i32,
    fd: *mut FRAME_DIFF,
) -> *mut YV12_BUFFER_CONFIG {
    core::tf_info_find_buf(&*ti, gi).map_or(nm(), |(i, d)| {
        *fd = d;
        (&raw mut (*ti).tf_buf).cast::<YV12_BUFFER_CONFIG>().add(i)
    })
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
                let mut ctx = TfCtx::with_norm(
                    m0.0,
                    acc0.as_ptr().cast_mut(),
                    cnt0.as_ptr().cast_mut(),
                    y0.0,
                );
                core::normalize_filtered_frame_entry(BLOCK_64X64, 0, 0, 1, |op| {
                    exec_tf(&mut ctx, op)
                });
            });
            s.spawn(move || unsafe {
                let mut ctx = TfCtx::with_norm(
                    m1.0,
                    acc1.as_ptr().cast_mut(),
                    cnt1.as_ptr().cast_mut(),
                    y1.0,
                );
                core::normalize_filtered_frame_entry(BLOCK_64X64, 1, 0, 1, |op| {
                    exec_tf(&mut ctx, op)
                });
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
