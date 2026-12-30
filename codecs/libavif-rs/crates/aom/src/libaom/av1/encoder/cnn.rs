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

// Ported from upstream/aom/av1/encoder/cnn.c.

use core::mem::MaybeUninit;

use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::av1_rtcd::av1_cnn_convolve_no_maxpool_padding_valid;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TENSOR {
    pub allocsize: i32,
    pub channels: i32,
    pub width: i32,
    pub height: i32,
    pub stride: i32,
    pub buf: [*mut f32; 256],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CONVOLVE_OPS {
    pub input: *mut *const f32,
    pub in_width: i32,
    pub in_height: i32,
    pub in_stride: i32,
    pub layer_config: *const CNN_LAYER_CONFIG,
    pub output: *mut *mut f32,
    pub out_stride: i32,
    pub start_idx: i32,
    pub th_step: i32,
}

#[forbid(unsafe_code)]
mod safe {
    use core::mem::MaybeUninit;

    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;

    #[inline]
    pub(super) fn softsign(x: f32) -> f32 {
        x / (x.abs() + 1.0f32)
    }

    #[inline]
    pub(super) fn relu(x: f32) -> f32 {
        if x < 0.0f32 {
            0.0f32
        } else {
            x
        }
    }

    #[inline]
    pub(super) fn get_start_shift_convolve(width: i32, filt_width: i32, stride: i32) -> i32 {
        let m = width % stride;
        let filt_off = (filt_width - 1) / 2;
        let dif = if m != 0 { m - 1 } else { stride - 1 };
        ((dif + filt_width % 2) / 2).min(filt_off)
    }

    #[inline]
    pub(super) fn get_start_shift_deconvolve(filt_width: i32, stride: i32) -> i32 {
        (filt_width - stride).max(0) / 2
    }

    pub(super) fn find_cnn_layer_output_size(
        in_width: i32,
        in_height: i32,
        cfg: &CNN_LAYER_CONFIG,
    ) -> (i32, i32) {
        c_assert!(
            cfg.skip_width > 0,
            c"layer_config->skip_width > 0",
            c"upstream/aom/av1/encoder/cnn.c",
            155,
            c"av1_find_cnn_layer_output_size"
        );
        c_assert!(
            cfg.skip_height > 0,
            c"layer_config->skip_height > 0",
            c"upstream/aom/av1/encoder/cnn.c",
            156,
            c"av1_find_cnn_layer_output_size"
        );
        if cfg.deconvolve == 0 {
            match cfg.pad as i32 {
                0 | 1 => (
                    (in_width + cfg.skip_width - 1) / cfg.skip_width,
                    (in_height + cfg.skip_height - 1) / cfg.skip_height,
                ),
                2 => (
                    (in_width - cfg.filter_width + cfg.skip_width) / cfg.skip_width,
                    (in_height - cfg.filter_height + cfg.skip_height) / cfg.skip_height,
                ),
                _ => {
                    c_assert!(
                        false,
                        c"0 && \"Unknown padding type\"",
                        c"upstream/aom/av1/encoder/cnn.c",
                        174,
                        c"av1_find_cnn_layer_output_size"
                    );
                    (0, 0)
                }
            }
        } else {
            match cfg.pad as i32 {
                0 | 1 => (in_width * cfg.skip_width, in_height * cfg.skip_height),
                2 => (
                    (in_width - 1) * cfg.skip_width + cfg.filter_width,
                    (in_height - 1) * cfg.skip_height + cfg.filter_height,
                ),
                _ => {
                    c_assert!(
                        false,
                        c"0 && \"Unknown padding type\"",
                        c"upstream/aom/av1/encoder/cnn.c",
                        189,
                        c"av1_find_cnn_layer_output_size"
                    );
                    (0, 0)
                }
            }
        }
    }

    pub(super) fn find_cnn_out_channels(
        cfg: &CNN_LAYER_CONFIG,
        channels_per_branch: &mut [i32; 4],
    ) {
        let branch = cfg.branch;
        let branch_config = &cfg.branch_config;
        for b in 0..CNN_MAX_BRANCHES {
            if branch_config.input_to_branches & (1 << b) != 0 && b != branch {
                if cfg.branch_copy_type as i32 == BRANCH_INPUT as i32 {
                    channels_per_branch[b as usize] = cfg.in_channels;
                } else if cfg.branch_copy_type as i32 == BRANCH_OUTPUT as i32 {
                    channels_per_branch[b as usize] = cfg.out_channels;
                } else if cfg.branch_copy_type as i32 == BRANCH_COMBINED as i32 {
                    channels_per_branch[b as usize] = cfg.out_channels;
                    for c in 0..CNN_MAX_BRANCHES {
                        if branch_config.branches_to_combine & (1 << c) != 0 && c != branch {
                            c_assert!(
                                channels_per_branch[c as usize] > 0,
                                c"channels_per_branch[c] > 0",
                                c"upstream/aom/av1/encoder/cnn.c",
                                208,
                                c"find_cnn_out_channels"
                            );
                            channels_per_branch[b as usize] += channels_per_branch[c as usize];
                        }
                    }
                }
            }
        }
        channels_per_branch[branch as usize] = cfg.out_channels;
        for c in 0..CNN_MAX_BRANCHES {
            if branch_config.branches_to_combine & (1 << c) != 0 && c != branch {
                c_assert!(
                    channels_per_branch[c as usize] > 0,
                    c"channels_per_branch[c] > 0",
                    c"upstream/aom/av1/encoder/cnn.c",
                    218,
                    c"find_cnn_out_channels"
                );
                channels_per_branch[branch as usize] += channels_per_branch[c as usize];
            }
        }
    }

    #[inline]
    pub(super) fn cnn_has_at_least_one_output(cfg: &CNN_CONFIG) -> bool {
        let num_layers = cfg.num_layers as usize;
        cfg.layer_config[..num_layers]
            .iter()
            .any(|l| l.output_num != -1)
    }

    pub(super) fn find_cnn_output_size(
        in_width: i32,
        in_height: i32,
        cnn_config: &CNN_CONFIG,
        mut on_output: impl FnMut(usize, i32, i32, i32),
    ) {
        let mut channels_per_branch = [0i32; 4];
        let mut i_width = [0i32; 4];
        let mut i_height = [0i32; 4];
        i_width[0] = in_width + cnn_config.ext_width * 2;
        i_height[0] = in_height + cnn_config.ext_height * 2;
        c_assert!(
            cnn_has_at_least_one_output(cnn_config),
            c"cnn_has_at_least_one_output(cnn_config)",
            c"upstream/aom/av1/encoder/cnn.c",
            248,
            c"av1_find_cnn_output_size"
        );
        for layer_config in &cnn_config.layer_config[..cnn_config.num_layers as usize] {
            let branch_config = &layer_config.branch_config;
            let branch = layer_config.branch;
            if layer_config.branch_copy_type as i32 == BRANCH_INPUT as i32 {
                for b in 0..CNN_MAX_BRANCHES {
                    if branch_config.input_to_branches & (1 << b) != 0 && b != branch {
                        c_assert!(
                            i_width[branch as usize] > 0 && i_height[branch as usize] > 0,
                            c"i_width[branch] > 0 && i_height[branch] > 0",
                            c"upstream/aom/av1/encoder/cnn.c",
                            260,
                            c"av1_find_cnn_output_size"
                        );
                        i_width[b as usize] = i_width[branch as usize];
                        i_height[b as usize] = i_height[branch as usize];
                    }
                }
            }
            let (o_width, o_height) = find_cnn_layer_output_size(
                i_width[branch as usize],
                i_height[branch as usize],
                layer_config,
            );
            i_width[branch as usize] = o_width;
            i_height[branch as usize] = o_height;
            if layer_config.branch_copy_type as i32 == BRANCH_OUTPUT as i32 {
                for b in 0..CNN_MAX_BRANCHES {
                    if branch_config.input_to_branches & (1 << b) != 0 && b != branch {
                        i_width[b as usize] = o_width;
                        i_height[b as usize] = o_height;
                    }
                }
            }
            find_cnn_out_channels(layer_config, &mut channels_per_branch);
            if layer_config.output_num != -1 {
                on_output(
                    layer_config.output_num as usize,
                    o_width,
                    o_height,
                    channels_per_branch[branch as usize],
                );
            }
        }
    }

    #[inline]
    pub(super) fn cnn_add_row(dst: &mut [f32], add: &[f32]) {
        for (d, &a) in dst.iter_mut().zip(add.iter()) {
            *d += a;
        }
    }

    #[inline]
    pub(super) fn cnn_activate_row_relu(row: &mut [f32]) {
        for v in row.iter_mut() {
            *v = relu(*v);
        }
    }

    #[inline]
    pub(super) fn cnn_activate_row_softsign(row: &mut [f32]) {
        for v in row.iter_mut() {
            *v = softsign(*v);
        }
    }

    #[inline]
    pub(super) fn cnn_batchnorm_row(
        row: &mut [f32],
        ch_gamma: f32,
        ch_beta: f32,
        ch_mean: f32,
        ch_std: f32,
    ) {
        for v in row.iter_mut() {
            *v = ch_gamma * (*v - ch_mean) / ch_std + ch_beta;
        }
    }

    pub(super) fn convolve_maxpool_padding_zero_ch(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [MaybeUninit<f32>],
        out_stride: usize,
        cstep: usize,
        filter_width_half: i32,
        filter_height_half: i32,
    ) {
        let out_channels = cfg.out_channels as usize;
        let skip_h = cfg.skip_height;
        let skip_w = cfg.skip_width;
        let fh = cfg.filter_height;
        let fw = cfg.filter_width;
        let mut h = 0i32;
        let mut u = 0usize;
        while h < in_height {
            let hh_end = in_height.min(h + skip_h);
            let mut w = 0i32;
            let mut v = 0usize;
            while w < in_width {
                let ww_end = in_width.min(w + skip_w);
                let mut best = 0.0f32;
                let mut first = true;
                for hh in h..hh_end {
                    for ww in w..ww_end {
                        let mut sum = bias_i;
                        for (k, &in_k) in inputs.iter().enumerate() {
                            let mut off = k * out_channels + out_ch;
                            for l in 0..fh {
                                let ii = hh + l - filter_height_half;
                                if ii < 0 || ii >= in_height {
                                    off += (fw as usize) * cstep;
                                    continue;
                                }
                                let row_off = (ii as usize) * in_stride;
                                for m in 0..fw {
                                    let jj = ww + m - filter_width_half;
                                    if jj >= 0 && jj < in_width {
                                        sum += weights[off] * in_k[row_off + jj as usize];
                                    }
                                    off += cstep;
                                }
                            }
                        }
                        if first {
                            best = sum;
                            first = false;
                        } else if !(best > sum) {
                            best = sum;
                        }
                    }
                }
                out[u * out_stride + v].write(best);
                w += skip_w;
                v += 1;
            }
            h += skip_h;
            u += 1;
        }
    }

    pub(super) fn convolve_maxpool_padding_replicate_ch(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [MaybeUninit<f32>],
        out_stride: usize,
        cstep: usize,
        filter_width_half: i32,
        filter_height_half: i32,
    ) {
        let out_channels = cfg.out_channels as usize;
        let skip_h = cfg.skip_height;
        let skip_w = cfg.skip_width;
        let fh = cfg.filter_height;
        let fw = cfg.filter_width;
        let mut h = 0i32;
        let mut u = 0usize;
        while h < in_height {
            let hh_end = in_height.min(h + skip_h);
            let mut w = 0i32;
            let mut v = 0usize;
            while w < in_width {
                let ww_end = in_width.min(w + skip_w);
                let mut best = 0.0f32;
                let mut first = true;
                for hh in h..hh_end {
                    for ww in w..ww_end {
                        let mut sum = bias_i;
                        for (k, &in_k) in inputs.iter().enumerate() {
                            let mut off = k * out_channels + out_ch;
                            for l in 0..fh {
                                let ii = (hh + l - filter_height_half).clamp(0, in_height - 1);
                                let row_off = (ii as usize) * in_stride;
                                for m in 0..fw {
                                    let jj = (ww + m - filter_width_half).clamp(0, in_width - 1);
                                    sum += weights[off] * in_k[row_off + jj as usize];
                                    off += cstep;
                                }
                            }
                        }
                        if first {
                            best = sum;
                            first = false;
                        } else if !(best > sum) {
                            best = sum;
                        }
                    }
                }
                out[u * out_stride + v].write(best);
                w += skip_w;
                v += 1;
            }
            h += skip_h;
            u += 1;
        }
    }

    pub(super) fn convolve_maxpool_padding_valid_ch(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [MaybeUninit<f32>],
        out_stride: usize,
        cstep: usize,
    ) {
        let out_channels = cfg.out_channels as usize;
        let skip_h = cfg.skip_height;
        let skip_w = cfg.skip_width;
        let fh = cfg.filter_height;
        let fw = cfg.filter_width;
        let h_limit = in_height - fh + 1;
        let w_limit = in_width - fw + 1;
        let mut h = 0i32;
        let mut u = 0usize;
        while h < h_limit {
            let hh_end = in_height.min(h + skip_h);
            let mut w = 0i32;
            let mut v = 0usize;
            while w < w_limit {
                let ww_end = in_width.min(w + skip_w);
                let mut best = 0.0f32;
                let mut first = true;
                for hh in h..hh_end {
                    for ww in w..ww_end {
                        let mut sum = bias_i;
                        for (k, &in_k) in inputs.iter().enumerate() {
                            let mut off = k * out_channels + out_ch;
                            for l in 0..fh {
                                let row_off = ((hh + l) as usize) * in_stride;
                                for m in 0..fw {
                                    sum += weights[off] * in_k[row_off + (ww + m) as usize];
                                    off += cstep;
                                }
                            }
                        }
                        if first {
                            best = sum;
                            first = false;
                        } else if !(best > sum) {
                            best = sum;
                        }
                    }
                }
                out[u * out_stride + v].write(best);
                w += skip_w;
                v += 1;
            }
            h += skip_h;
            u += 1;
        }
    }

    #[inline]
    pub(super) fn convolve_element_wise_pixel(
        inputs: &[&[f32]],
        weights: &[f32],
        bias_i: f32,
        out_channels: usize,
        out_ch: usize,
        in_idx: usize,
    ) -> f32 {
        let mut sum = bias_i;
        for (k, &in_k) in inputs.iter().enumerate() {
            sum += weights[k * out_channels + out_ch] * in_k[in_idx];
        }
        sum
    }

    pub(super) fn convolve_element_wise_ch_single(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [MaybeUninit<f32>],
        out_stride: usize,
    ) {
        let out_channels = cfg.out_channels as usize;
        let start_h = get_start_shift_convolve(in_height, cfg.filter_height, cfg.skip_height);
        let start_w = get_start_shift_convolve(in_width, cfg.filter_width, cfg.skip_width);
        let skip_h = cfg.skip_height;
        let skip_w = cfg.skip_width;
        let mut h = start_h;
        let mut u = 0usize;
        while h < in_height {
            let in_h = (h as usize) * in_stride;
            let mut out_index = u * out_stride;
            let mut w = start_w;
            while w < in_width {
                let sum = convolve_element_wise_pixel(
                    inputs,
                    weights,
                    bias_i,
                    out_channels,
                    out_ch,
                    in_h + w as usize,
                );
                out[out_index].write(sum);
                w += skip_w;
                out_index += 1;
            }
            h += skip_h;
            u += 1;
        }
    }

    pub(super) fn convolve_no_maxpool_padding_zero_ch(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [MaybeUninit<f32>],
        out_stride: usize,
        cstep: usize,
        filter_width_half: i32,
        filter_height_half: i32,
        ii_shift: i32,
        jj_shift: i32,
    ) {
        let out_channels = cfg.out_channels as usize;
        let start_h = get_start_shift_convolve(in_height, cfg.filter_height, cfg.skip_height);
        let start_w = get_start_shift_convolve(in_width, cfg.filter_width, cfg.skip_width);
        let end_ii_shift = filter_height_half + 1;
        let end_jj_shift = filter_width_half + 1;
        let top_filter_margin = cfg.filter_width * ii_shift;
        let right_filter_margin = end_jj_shift - in_width;
        let mut h = start_h;
        let mut u = 0usize;
        while h < in_height {
            let top_cstep =
                (top_filter_margin - h * cfg.filter_width).max(0) as usize * cstep + out_ch;
            let start_ii = (h - ii_shift).max(0) as usize;
            let end_ii = in_height.min(h + end_ii_shift) as usize;
            let mut w = start_w;
            let mut out_index = u * out_stride;
            while w < in_width {
                let left_cstep = (jj_shift - w).max(0) as usize * cstep;
                let right_cstep = (right_filter_margin + w).max(0) as usize * cstep;
                let start_jj = (w - jj_shift).max(0) as usize;
                let end_jj = in_width.min(w + end_jj_shift) as usize;
                let mut sum = bias_i;
                for (k, &in_k) in inputs.iter().enumerate() {
                    let mut off = k * out_channels + top_cstep;
                    for ii in start_ii..end_ii {
                        off += left_cstep;
                        let row = &in_k[ii * in_stride + start_jj..ii * in_stride + end_jj];
                        for &px in row {
                            sum += weights[off] * px;
                            off += cstep;
                        }
                        off += right_cstep;
                    }
                }
                out[out_index].write(sum);
                w += cfg.skip_width;
                out_index += 1;
            }
            h += cfg.skip_height;
            u += 1;
        }
    }

    pub(super) fn convolve_no_maxpool_padding_replicate_ch(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [MaybeUninit<f32>],
        out_stride: usize,
        cstep: usize,
        ii_shift: i32,
        jj_shift: i32,
    ) {
        let out_channels = cfg.out_channels as usize;
        let start_h =
            get_start_shift_convolve(in_height, cfg.filter_height, cfg.skip_height) - ii_shift;
        let start_w =
            get_start_shift_convolve(in_width, cfg.filter_width, cfg.skip_width) - jj_shift;
        let end_h = in_height - ii_shift;
        let end_w = in_width - jj_shift;
        let mut h = start_h;
        let mut u = 0usize;
        while h < end_h {
            let upper_ii = cfg.filter_height + h;
            let mut w = start_w;
            let mut out_index = u * out_stride;
            while w < end_w {
                let upper_jj = cfg.filter_width + w;
                let mut sum = bias_i;
                for (k, &in_k) in inputs.iter().enumerate() {
                    let mut off = k * out_channels + out_ch;
                    for ii in h..upper_ii {
                        let clamped_ii = ii.clamp(0, in_height - 1) as usize;
                        let row_off = clamped_ii * in_stride;
                        for jj in w..upper_jj {
                            let clamped_jj = jj.clamp(0, in_width - 1) as usize;
                            sum += weights[off] * in_k[row_off + clamped_jj];
                            off += cstep;
                        }
                    }
                }
                out[out_index].write(sum);
                w += cfg.skip_width;
                out_index += 1;
            }
            h += cfg.skip_height;
            u += 1;
        }
    }

    pub(super) fn convolve_no_maxpool_padding_valid_ch(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [MaybeUninit<f32>],
        out_stride: usize,
        cstep: usize,
    ) {
        let out_channels = cfg.out_channels as usize;
        let fh = cfg.filter_height as usize;
        let fw = cfg.filter_width as usize;
        let h_limit = (in_height - cfg.filter_height + 1).max(0) as usize;
        let w_limit = (in_width - cfg.filter_width + 1).max(0) as usize;
        let skip_h = cfg.skip_height as usize;
        let skip_w = cfg.skip_width as usize;
        let mut h = 0usize;
        let mut u = 0usize;
        while h < h_limit {
            let mut w = 0usize;
            let mut out_index = u * out_stride;
            while w < w_limit {
                let mut sum = bias_i;
                for (k, &in_k) in inputs.iter().enumerate() {
                    let mut off = k * out_channels + out_ch;
                    for ii in h..(h + fh) {
                        let row = &in_k[ii * in_stride + w..ii * in_stride + w + fw];
                        for &px in row {
                            sum += weights[off] * px;
                            off += cstep;
                        }
                    }
                }
                out[out_index].write(sum);
                w += skip_w;
                out_index += 1;
            }
            h += skip_h;
            u += 1;
        }
    }

    pub(super) fn deconvolve_ch(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [MaybeUninit<f32>],
        out_width: i32,
        out_height: i32,
        out_stride: usize,
        cstep: usize,
    ) {
        let out_channels = cfg.out_channels as usize;
        let fh = cfg.filter_height;
        let fw = cfg.filter_width;
        let sh = cfg.skip_height;
        let sw = cfg.skip_width;
        let pad = cfg.pad as i32;
        let shift_h = if pad == 2 {
            0
        } else {
            get_start_shift_deconvolve(fh, sh)
        };
        let shift_w = if pad == 2 {
            0
        } else {
            get_start_shift_deconvolve(fw, sw)
        };

        for u in 0..out_height {
            for v in 0..out_width {
                let mut sum = bias_i;
                for (k, &in_k) in inputs.iter().enumerate() {
                    let mut off = k * out_channels + out_ch;
                    for l in 0..fh {
                        let h = u - l + shift_h;
                        if h % sh != 0 {
                            off += (fw as usize) * cstep;
                            continue;
                        }
                        let raw_ii = h / sh;
                        let ii_opt = match pad {
                            0 | 2 => {
                                if raw_ii >= 0 && raw_ii < in_height {
                                    Some(raw_ii as usize)
                                } else {
                                    None
                                }
                            }
                            1 => Some(raw_ii.clamp(0, in_height - 1) as usize),
                            _ => None,
                        };
                        let Some(ii) = ii_opt else {
                            off += (fw as usize) * cstep;
                            continue;
                        };
                        let row_off = ii * in_stride;
                        for m in 0..fw {
                            let w = v - m + shift_w;
                            if w % sw == 0 {
                                let raw_jj = w / sw;
                                let jj_opt = match pad {
                                    0 | 2 => {
                                        if raw_jj >= 0 && raw_jj < in_width {
                                            Some(raw_jj as usize)
                                        } else {
                                            None
                                        }
                                    }
                                    1 => Some(raw_jj.clamp(0, in_width - 1) as usize),
                                    _ => None,
                                };
                                if let Some(jj) = jj_opt {
                                    sum += weights[off] * in_k[row_off + jj];
                                }
                            }
                            off += cstep;
                        }
                    }
                }
                out[(u as usize) * out_stride + v as usize].write(sum);
            }
        }
    }

    pub(super) fn normalize_row<T: Copy + Into<f32>>(
        src: &[T],
        dst: &mut [MaybeUninit<f32>],
        max_val: f32,
    ) {
        for (&s, d) in src.iter().zip(dst.iter_mut()) {
            d.write(s.into() / max_val);
        }
    }

    pub(super) fn extend_strict_borders(
        buf: &mut [MaybeUninit<f32>],
        width: usize,
        height: usize,
        ext_w: usize,
        ext_h: usize,
    ) {
        let in_stride = width + 2 * ext_w;
        for i in 0..height {
            let row_start = (ext_h + i) * in_stride;
            let left_val = buf[row_start + ext_w];
            let right_val = buf[row_start + ext_w + width - 1];
            buf[row_start..row_start + ext_w].fill(left_val);
            buf[row_start + ext_w + width..row_start + in_stride].fill(right_val);
        }
        let first_row_start = ext_h * in_stride;
        let first_row_end = first_row_start + in_stride;
        for i in 0..ext_h {
            buf.copy_within(first_row_start..first_row_end, i * in_stride);
        }
        let last_row_start = (ext_h + height - 1) * in_stride;
        let last_row_end = last_row_start + in_stride;
        for i in 0..ext_h {
            buf.copy_within(
                last_row_start..last_row_end,
                (ext_h + height + i) * in_stride,
            );
        }
    }
}

impl TENSOR {
    const fn empty() -> Self {
        Self {
            allocsize: 0,
            channels: 0,
            width: 0,
            height: 0,
            stride: 0,
            buf: [core::ptr::null_mut(); 256],
        }
    }

    #[inline]
    fn equal_dims(&self, other: &Self) -> bool {
        self.width == other.width && self.height == other.height
    }

    #[inline]
    fn equal_size(&self, other: &Self) -> bool {
        self.channels == other.channels && self.equal_dims(other)
    }
}

// SAFETY: caller guarantees `tensor` is a valid `TENSOR` whose `buf[0]` was
// allocated by `aom_malloc` when `allocsize != 0`.
unsafe fn free_tensor(tensor: &mut TENSOR) {
    if tensor.allocsize != 0 {
        aom_free(tensor.buf[0].cast::<core::ffi::c_void>());
        tensor.buf[0] = core::ptr::null_mut();
        tensor.allocsize = 0;
    }
}

// SAFETY: allocates or reuses contiguous float storage for `channels * width * height`.
unsafe fn realloc_tensor(tensor: &mut TENSOR, channels: i32, width: i32, height: i32) -> bool {
    let newallocsize = channels * width * height;
    if tensor.allocsize < newallocsize {
        free_tensor(tensor);
        tensor.buf[0] =
            aom_malloc(core::mem::size_of::<f32>().wrapping_mul(newallocsize as usize)) as *mut f32;
        if tensor.buf[0].is_null() {
            return false;
        }
        tensor.allocsize = newallocsize;
    }
    tensor.width = width;
    tensor.height = height;
    tensor.stride = width;
    tensor.channels = channels;
    let plane_len = (width * height) as usize;
    let base = tensor.buf[0];
    for c in 1..(channels as usize) {
        tensor.buf[c] = base.add(c * plane_len);
    }
    true
}

// SAFETY: caller guarantees `src` has `copy_channels` initialized planes of
// `width x height` at `src.stride`, and `dst` has disjoint writable storage for
// channels `dst_offset..dst_offset + copy_channels`.
unsafe fn copy_tensor(src: &TENSOR, copy_channels: i32, dst_offset: i32, dst: &mut TENSOR) {
    c_assert!(
        src.width == dst.width,
        c"src->width == dst->width",
        c"upstream/aom/av1/encoder/cnn.c",
        76,
        c"copy_tensor"
    );
    c_assert!(
        src.height == dst.height,
        c"src->height == dst->height",
        c"upstream/aom/av1/encoder/cnn.c",
        77,
        c"copy_tensor"
    );
    c_assert!(
        copy_channels <= src.channels,
        c"copy_channels <= src->channels",
        c"upstream/aom/av1/encoder/cnn.c",
        78,
        c"copy_tensor"
    );
    let w = dst.width as usize;
    let h = dst.height as usize;
    if w == 0 || h == 0 || copy_channels <= 0 {
        return;
    }
    let ch_count = copy_channels as usize;
    let dst_off = dst_offset as usize;
    if src.stride == dst.width && dst.stride == dst.width {
        let plane = w * h;
        for c in 0..ch_count {
            let s = core::slice::from_raw_parts(src.buf[c].cast::<MaybeUninit<f32>>(), plane);
            let d = core::slice::from_raw_parts_mut(
                dst.buf[dst_off + c].cast::<MaybeUninit<f32>>(),
                plane,
            );
            d.copy_from_slice(s);
        }
    } else {
        let s_stride = src.stride as usize;
        let d_stride = dst.stride as usize;
        for c in 0..ch_count {
            for r in 0..h {
                let s = core::slice::from_raw_parts(
                    src.buf[c].add(r * s_stride).cast::<MaybeUninit<f32>>(),
                    w,
                );
                let d = core::slice::from_raw_parts_mut(
                    dst.buf[dst_off + c]
                        .add(r * d_stride)
                        .cast::<MaybeUninit<f32>>(),
                    w,
                );
                d.copy_from_slice(s);
            }
        }
    }
}

// SAFETY: caller guarantees either `buf` is null or points to `channels` pointers.
unsafe fn assign_tensor(
    tensor: &mut TENSOR,
    buf: *mut *mut f32,
    channels: i32,
    width: i32,
    height: i32,
    stride: i32,
) {
    tensor.allocsize = 0;
    tensor.channels = channels;
    tensor.width = width;
    tensor.height = height;
    tensor.stride = stride;
    let ch = channels as usize;
    if !buf.is_null() {
        for c in 0..ch {
            tensor.buf[c] = *buf.add(c);
        }
    } else {
        for c in 0..ch {
            tensor.buf[c] = core::ptr::null_mut();
        }
    }
}

// SAFETY: caller guarantees `src` and `dst` are valid tensors with equal spatial
// dimensions and disjoint backing buffers.
unsafe fn concat_tensor(src: &TENSOR, dst: &mut TENSOR) -> bool {
    c_assert!(
        src.width == dst.width,
        c"src->width == dst->width",
        c"upstream/aom/av1/encoder/cnn.c",
        118,
        c"concat_tensor"
    );
    c_assert!(
        src.height == dst.height,
        c"src->height == dst->height",
        c"upstream/aom/av1/encoder/cnn.c",
        119,
        c"concat_tensor"
    );
    let dst_channels = dst.channels;
    let channels = dst.channels + src.channels;
    let newallocsize = channels * dst.width * dst.height;
    if dst.allocsize < newallocsize {
        let mut t = TENSOR::empty();
        if !realloc_tensor(&mut t, channels, dst.width, dst.height) {
            return false;
        }
        copy_tensor(dst, dst.channels, 0, &mut t);
        core::mem::swap(dst, &mut t);
        free_tensor(&mut t);
    }
    let plane_len = (dst.width * dst.height) as usize;
    let base = dst.buf[0];
    for c in 1..(channels as usize) {
        dst.buf[c] = base.add(c * plane_len);
    }
    copy_tensor(src, src.channels, dst_channels, dst);
    true
}

// SAFETY: caller guarantees `branch_output` has 4 tensors and `branch` is in `0..4`.
unsafe fn copy_active_tensor_to_branches(
    layer_active_tensor: &TENSOR,
    layer_config: &CNN_LAYER_CONFIG,
    branch: i32,
    branch_output: &mut [TENSOR; 4],
) -> bool {
    let branch_config = &layer_config.branch_config;
    for b in 0..CNN_MAX_BRANCHES {
        if branch_config.input_to_branches & (1 << b) != 0 && b != branch {
            let copy_channels = if branch_config.channels_to_copy > 0 {
                branch_config.channels_to_copy
            } else {
                layer_active_tensor.channels
            };
            if !realloc_tensor(
                &mut branch_output[b as usize],
                copy_channels,
                layer_active_tensor.width,
                layer_active_tensor.height,
            ) {
                return false;
            }
            copy_tensor(
                layer_active_tensor,
                copy_channels,
                0,
                &mut branch_output[b as usize],
            );
        }
    }
    true
}

// SAFETY: caller guarantees `layer_config` is valid and `out_width`/`out_height`
// are valid for writes.
pub unsafe extern "C-unwind" fn av1_find_cnn_layer_output_size(
    in_width: i32,
    in_height: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    out_width: *mut i32,
    out_height: *mut i32,
) {
    let (w, h) = safe::find_cnn_layer_output_size(in_width, in_height, &*layer_config);
    out_width.write(w);
    out_height.write(h);
}

// SAFETY: caller guarantees `cnn_config` is valid and `out_width`/`out_height`/
// `out_channels` have space for every `output_num` declared in `cnn_config`.
pub unsafe extern "C-unwind" fn av1_find_cnn_output_size(
    in_width: i32,
    in_height: i32,
    cnn_config: *const CNN_CONFIG,
    out_width: *mut i32,
    out_height: *mut i32,
    out_channels: *mut i32,
) {
    safe::find_cnn_output_size(in_width, in_height, &*cnn_config, |idx, w, h, c| {
        out_width.add(idx).write(w);
        out_height.add(idx).write(h);
        out_channels.add(idx).write(c);
    });
}

// SAFETY: caller guarantees `output` and `add` each point to `channels` plane
// pointers covering `height` rows of `width` floats at `stride`, and `output`
// does not alias `add`.
pub unsafe extern "C-unwind" fn av1_cnn_add_c(
    output: *mut *mut f32,
    channels: i32,
    width: i32,
    height: i32,
    stride: i32,
    add: *mut *const f32,
) {
    if channels <= 0 || width <= 0 || height <= 0 {
        return;
    }
    let w = width as usize;
    let h = height as usize;
    let s = stride as isize;
    for c in 0..(channels as usize) {
        let out_ch = *output.add(c);
        let add_ch = *add.add(c);
        for i in 0..h {
            let dst_row = core::slice::from_raw_parts_mut(out_ch.offset(i as isize * s), w);
            let add_row = core::slice::from_raw_parts(add_ch.offset(i as isize * s), w);
            safe::cnn_add_row(dst_row, add_row);
        }
    }
}

// SAFETY: caller guarantees `output` points to `channels` plane pointers each
// covering `height` rows of `width` initialized writable floats at `stride`.
pub unsafe extern "C-unwind" fn av1_cnn_activate_c(
    output: *mut *mut f32,
    channels: i32,
    width: i32,
    height: i32,
    stride: i32,
    layer_activation: ACTIVATION,
) {
    if channels <= 0 || width <= 0 || height <= 0 {
        if layer_activation as i32 == SIGMOID as i32 {
            c_assert!(
                false,
                c"0 && \"Sigmoid has not been supported in CNN.\"",
                c"upstream/aom/av1/encoder/cnn.c",
                324,
                c"av1_cnn_activate_c"
            );
        } else if layer_activation as i32 != RELU as i32
            && layer_activation as i32 != SOFTSIGN as i32
            && layer_activation as i32 != NONE as i32
        {
            c_assert!(
                false,
                c"0 && \"Unknown activation type\"",
                c"upstream/aom/av1/encoder/cnn.c",
                326,
                c"av1_cnn_activate_c"
            );
        }
        return;
    }
    let w = width as usize;
    let h = height as usize;
    let s = stride as isize;
    match layer_activation as i32 {
        x if x == RELU as i32 => {
            for c in 0..(channels as usize) {
                let ch_ptr = *output.add(c);
                for i in 0..h {
                    let row = core::slice::from_raw_parts_mut(ch_ptr.offset(i as isize * s), w);
                    safe::cnn_activate_row_relu(row);
                }
            }
        }
        x if x == SOFTSIGN as i32 => {
            for c in 0..(channels as usize) {
                let ch_ptr = *output.add(c);
                for i in 0..h {
                    let row = core::slice::from_raw_parts_mut(ch_ptr.offset(i as isize * s), w);
                    safe::cnn_activate_row_softsign(row);
                }
            }
        }
        x if x == SIGMOID as i32 => {
            c_assert!(
                false,
                c"0 && \"Sigmoid has not been supported in CNN.\"",
                c"upstream/aom/av1/encoder/cnn.c",
                324,
                c"av1_cnn_activate_c"
            );
        }
        x if x == NONE as i32 => {}
        _ => {
            c_assert!(
                false,
                c"0 && \"Unknown activation type\"",
                c"upstream/aom/av1/encoder/cnn.c",
                326,
                c"av1_cnn_activate_c"
            );
        }
    }
}

// SAFETY: caller guarantees `input` has `in_channels` readable planes covering
// `in_height` rows of `in_width` floats at positive `in_stride`.
unsafe fn build_input_slices<'a>(
    input: *mut *const f32,
    in_channels: usize,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    storage: &'a mut [MaybeUninit<&'a [f32]>; 256],
) -> &'a [&'a [f32]] {
    let plane_span = if in_height > 0 && in_width > 0 {
        ((in_height - 1) * in_stride + in_width) as usize
    } else {
        0
    };
    for k in 0..in_channels {
        let slice = if plane_span == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(*input.add(k), plane_span)
        };
        storage[k].write(slice);
    }
    core::slice::from_raw_parts(storage.as_ptr().cast::<&'a [f32]>(), in_channels)
}

#[inline]
fn output_plane_span(out_width: i32, out_height: i32, out_stride: i32) -> usize {
    if out_height > 0 && out_width > 0 {
        ((out_height - 1) * out_stride + out_width) as usize
    } else {
        0
    }
}

// SAFETY: caller guarantees `layer_config` is valid with `PADDING_VALID`,
// `input` points to `in_channels` readable planes, `output` points to
// `out_channels` writable (possibly uninitialized) planes whose channels
// `start_idx, start_idx + channel_step, ...` are exclusively owned by this thread.
pub unsafe extern "C-unwind" fn av1_cnn_convolve_no_maxpool_padding_valid_c(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    cstep: i32,
    channel_step: i32,
) {
    let cfg = &*layer_config;
    c_assert!(
        (cfg.skip_height == 1 && cfg.skip_width == 1) || cfg.maxpool == 0,
        c"(layer_config->skip_height == 1 && layer_config->skip_width == 1) || !layer_config->maxpool",
        c"upstream/aom/av1/encoder/cnn.c",
        620,
        c"av1_cnn_convolve_no_maxpool_padding_valid_c"
    );
    c_assert!(
        cfg.filter_height > 1 || cfg.filter_width > 1,
        c"layer_config->filter_height > 1 || layer_config->filter_width > 1",
        c"upstream/aom/av1/encoder/cnn.c",
        621,
        c"av1_cnn_convolve_no_maxpool_padding_valid_c"
    );
    c_assert!(
        cfg.pad as i32 == PADDING_VALID as i32,
        c"layer_config->pad == PADDING_VALID",
        c"upstream/aom/av1/encoder/cnn.c",
        622,
        c"av1_cnn_convolve_no_maxpool_padding_valid_c"
    );
    let in_ch = cfg.in_channels as usize;
    let out_ch = cfg.out_channels as usize;
    let (out_w, out_h) = safe::find_cnn_layer_output_size(in_width, in_height, cfg);
    let out_span = output_plane_span(out_w, out_h, out_stride);
    let w_len = (cfg.filter_height as usize) * (cfg.filter_width as usize) * in_ch * out_ch;
    let weights = if w_len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(cfg.weights, w_len)
    };
    let bias = if out_ch == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(cfg.bias, out_ch)
    };
    let mut in_storage: [MaybeUninit<&[f32]>; 256] = [const { MaybeUninit::uninit() }; 256];
    let inputs = build_input_slices(
        input,
        in_ch,
        in_width,
        in_height,
        in_stride,
        &mut in_storage,
    );

    let mut i = start_idx;
    while i < cfg.out_channels {
        let ch = i as usize;
        let out_slice = if out_span == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut((*output.add(ch)).cast::<MaybeUninit<f32>>(), out_span)
        };
        safe::convolve_no_maxpool_padding_valid_ch(
            inputs,
            in_width,
            in_height,
            in_stride as usize,
            cfg,
            weights,
            bias[ch],
            ch,
            out_slice,
            out_stride as usize,
            cstep as usize,
        );
        i += channel_step;
    }
}

// SAFETY: caller guarantees `layer_config` is valid with `deconvolve == 0`,
// `input` points to `in_channels` readable planes, and `output` points to
// `out_channels` writable planes partitioned across threads by `(start_idx, step)`.
unsafe fn av1_cnn_convolve(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    step: i32,
) {
    let cfg = &*layer_config;
    c_assert!(
        cfg.deconvolve == 0,
        c"!layer_config->deconvolve",
        c"upstream/aom/av1/encoder/cnn.c",
        654,
        c"av1_cnn_convolve"
    );
    let cstep = cfg.in_channels * cfg.out_channels;
    let filter_height_half = cfg.filter_height >> 1;
    let filter_width_half = cfg.filter_width >> 1;
    let channel_step = if step > 1 { step } else { 1 };
    let in_ch = cfg.in_channels as usize;
    let out_ch = cfg.out_channels as usize;
    let (out_w, out_h) = safe::find_cnn_layer_output_size(in_width, in_height, cfg);
    let out_span = output_plane_span(out_w, out_h, out_stride);
    let w_len = (cfg.filter_height as usize) * (cfg.filter_width as usize) * in_ch * out_ch;

    if cfg.maxpool != 0 && (cfg.skip_height > 1 || cfg.skip_width > 1) {
        let weights = core::slice::from_raw_parts(cfg.weights, w_len);
        let bias = core::slice::from_raw_parts(cfg.bias, out_ch);
        let mut in_storage: [MaybeUninit<&[f32]>; 256] = [const { MaybeUninit::uninit() }; 256];
        let inputs = build_input_slices(
            input,
            in_ch,
            in_width,
            in_height,
            in_stride,
            &mut in_storage,
        );
        for ch in 0..out_ch {
            let out_slice = if out_span == 0 {
                &mut []
            } else {
                core::slice::from_raw_parts_mut(
                    (*output.add(ch)).cast::<MaybeUninit<f32>>(),
                    out_span,
                )
            };
            match cfg.pad as i32 {
                0 => safe::convolve_maxpool_padding_zero_ch(
                    inputs,
                    in_width,
                    in_height,
                    in_stride as usize,
                    cfg,
                    weights,
                    bias[ch],
                    ch,
                    out_slice,
                    out_stride as usize,
                    cstep as usize,
                    filter_width_half,
                    filter_height_half,
                ),
                1 => safe::convolve_maxpool_padding_replicate_ch(
                    inputs,
                    in_width,
                    in_height,
                    in_stride as usize,
                    cfg,
                    weights,
                    bias[ch],
                    ch,
                    out_slice,
                    out_stride as usize,
                    cstep as usize,
                    filter_width_half,
                    filter_height_half,
                ),
                2 => safe::convolve_maxpool_padding_valid_ch(
                    inputs,
                    in_width,
                    in_height,
                    in_stride as usize,
                    cfg,
                    weights,
                    bias[ch],
                    ch,
                    out_slice,
                    out_stride as usize,
                    cstep as usize,
                ),
                _ => {
                    c_assert!(
                        false,
                        c"0 && \"Unknown padding type\"",
                        c"upstream/aom/av1/encoder/cnn.c",
                        677,
                        c"av1_cnn_convolve"
                    );
                }
            }
        }
        return;
    }

    if cfg.filter_height == 1 && cfg.filter_width == 1 {
        let weights = core::slice::from_raw_parts(cfg.weights, w_len);
        let bias = core::slice::from_raw_parts(cfg.bias, out_ch);
        let mut in_storage: [MaybeUninit<&[f32]>; 256] = [const { MaybeUninit::uninit() }; 256];
        let inputs = build_input_slices(
            input,
            in_ch,
            in_width,
            in_height,
            in_stride,
            &mut in_storage,
        );
        if step <= 1 {
            for ch in 0..out_ch {
                let out_slice = if out_span == 0 {
                    &mut []
                } else {
                    core::slice::from_raw_parts_mut(
                        (*output.add(ch)).cast::<MaybeUninit<f32>>(),
                        out_span,
                    )
                };
                safe::convolve_element_wise_ch_single(
                    inputs,
                    in_width,
                    in_height,
                    in_stride as usize,
                    cfg,
                    weights,
                    bias[ch],
                    ch,
                    out_slice,
                    out_stride as usize,
                );
            }
        } else {
            // Multi-threaded 1x1 conv partitions columns across workers:
            // write only this worker's strided elements without borrowing whole rows.
            let start_h =
                safe::get_start_shift_convolve(in_height, cfg.filter_height, cfg.skip_height);
            let start_w =
                safe::get_start_shift_convolve(in_width, cfg.filter_width, cfg.skip_width)
                    + start_idx * cfg.skip_width;
            let out_w_step = step;
            let in_w_step = cfg.skip_width * out_w_step;
            for ch in 0..out_ch {
                let out_ptr = *output.add(ch);
                let mut h = start_h;
                let mut u = 0i32;
                while h < in_height {
                    let in_h = (h as usize) * (in_stride as usize);
                    let mut out_index = u * out_stride + start_idx;
                    let mut w = start_w;
                    while w < in_width {
                        let sum = safe::convolve_element_wise_pixel(
                            inputs,
                            weights,
                            bias[ch],
                            out_ch,
                            ch,
                            in_h + w as usize,
                        );
                        out_ptr.add(out_index as usize).write(sum);
                        w += in_w_step;
                        out_index += out_w_step;
                    }
                    h += cfg.skip_height;
                    u += 1;
                }
            }
        }
        return;
    }

    let ii_shift = filter_height_half - (cfg.filter_height - 1) % 2;
    let jj_shift = filter_width_half - (cfg.filter_width - 1) % 2;
    match cfg.pad as i32 {
        0 => {
            let weights = core::slice::from_raw_parts(cfg.weights, w_len);
            let bias = core::slice::from_raw_parts(cfg.bias, out_ch);
            let mut in_storage: [MaybeUninit<&[f32]>; 256] = [const { MaybeUninit::uninit() }; 256];
            let inputs = build_input_slices(
                input,
                in_ch,
                in_width,
                in_height,
                in_stride,
                &mut in_storage,
            );
            let mut i = start_idx;
            while i < cfg.out_channels {
                let ch = i as usize;
                let out_slice = if out_span == 0 {
                    &mut []
                } else {
                    core::slice::from_raw_parts_mut(
                        (*output.add(ch)).cast::<MaybeUninit<f32>>(),
                        out_span,
                    )
                };
                safe::convolve_no_maxpool_padding_zero_ch(
                    inputs,
                    in_width,
                    in_height,
                    in_stride as usize,
                    cfg,
                    weights,
                    bias[ch],
                    ch,
                    out_slice,
                    out_stride as usize,
                    cstep as usize,
                    filter_width_half,
                    filter_height_half,
                    ii_shift,
                    jj_shift,
                );
                i += channel_step;
            }
        }
        1 => {
            let weights = core::slice::from_raw_parts(cfg.weights, w_len);
            let bias = core::slice::from_raw_parts(cfg.bias, out_ch);
            let mut in_storage: [MaybeUninit<&[f32]>; 256] = [const { MaybeUninit::uninit() }; 256];
            let inputs = build_input_slices(
                input,
                in_ch,
                in_width,
                in_height,
                in_stride,
                &mut in_storage,
            );
            let mut i = start_idx;
            while i < cfg.out_channels {
                let ch = i as usize;
                let out_slice = if out_span == 0 {
                    &mut []
                } else {
                    core::slice::from_raw_parts_mut(
                        (*output.add(ch)).cast::<MaybeUninit<f32>>(),
                        out_span,
                    )
                };
                safe::convolve_no_maxpool_padding_replicate_ch(
                    inputs,
                    in_width,
                    in_height,
                    in_stride as usize,
                    cfg,
                    weights,
                    bias[ch],
                    ch,
                    out_slice,
                    out_stride as usize,
                    cstep as usize,
                    ii_shift,
                    jj_shift,
                );
                i += channel_step;
            }
        }
        2 => {
            av1_cnn_convolve_no_maxpool_padding_valid.expect("non-null function pointer")(
                input,
                in_width,
                in_height,
                in_stride,
                layer_config,
                output,
                out_stride,
                start_idx,
                cstep,
                channel_step,
            );
        }
        _ => {
            c_assert!(
                false,
                c"0 && \"Unknown padding type\"",
                c"upstream/aom/av1/encoder/cnn.c",
                707,
                c"av1_cnn_convolve"
            );
        }
    }
}

// SAFETY: worker callback invoked by `convolve_layer_mt` with `arg1` pointing
// to a valid `CONVOLVE_OPS` entry whose slice of `output` does not overlap any
// sibling worker.
unsafe extern "C-unwind" fn convolve_layer(
    arg1: *mut core::ffi::c_void,
    _arg2: *mut core::ffi::c_void,
) -> i32 {
    let ops = &*(arg1 as *const CONVOLVE_OPS);
    av1_cnn_convolve(
        ops.input,
        ops.in_width,
        ops.in_height,
        ops.in_stride,
        ops.layer_config,
        ops.output,
        ops.out_stride,
        ops.start_idx,
        ops.th_step,
    );
    1
}

// SAFETY: caller guarantees `thread_data` has `num_workers` initialized
// `AVxWorker` instances and `input`/`output` remain live until all workers sync.
unsafe fn convolve_layer_mt(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    thread_data: *const CNN_THREAD_DATA,
    output: *mut *mut f32,
    out_stride: i32,
) {
    let winterface = aom_get_worker_interface();
    let num_workers = (*thread_data).num_workers;
    c_assert!(
        !(*thread_data).workers.is_null(),
        c"thread_data->workers",
        c"upstream/aom/av1/encoder/cnn.c",
        729,
        c"convolve_layer_mt"
    );
    let active_workers = num_workers.min(32);
    let mut convolve_ops = [CONVOLVE_OPS {
        input: core::ptr::null_mut(),
        in_width: 0,
        in_height: 0,
        in_stride: 0,
        layer_config: core::ptr::null(),
        output: core::ptr::null_mut(),
        out_stride: 0,
        start_idx: 0,
        th_step: 0,
    }; 32];
    for th in 0..active_workers {
        let worker = (*thread_data).workers.offset(th as isize);
        ((*winterface).reset).expect("non-null function pointer")(worker);
        convolve_ops[th as usize] = CONVOLVE_OPS {
            input,
            in_width,
            in_height,
            in_stride,
            layer_config,
            output,
            out_stride,
            start_idx: th,
            th_step: num_workers,
        };
        (*worker).hook = Some(convolve_layer);
        (*worker).data1 = convolve_ops
            .as_mut_ptr()
            .add(th as usize)
            .cast::<core::ffi::c_void>();
        (*worker).data2 = core::ptr::null_mut();
        if th == num_workers - 1 {
            ((*winterface).execute).expect("non-null function pointer")(worker);
        } else {
            ((*winterface).launch).expect("non-null function pointer")(worker);
        }
    }
    for th in 0..active_workers {
        ((*winterface).sync).expect("non-null function pointer")(
            (*thread_data).workers.offset(th as isize),
        );
    }
}

// SAFETY: caller guarantees `gamma`, `beta`, `mean`, `std` each point to
// `channels` readable floats and `image` points to `channels` writable planes
// covering `height` rows of `width` floats at `stride`.
pub unsafe extern "C-unwind" fn av1_cnn_batchnorm_c(
    image: *mut *mut f32,
    channels: i32,
    width: i32,
    height: i32,
    stride: i32,
    gamma: *const f32,
    beta: *const f32,
    mean: *const f32,
    std: *const f32,
) {
    c_assert!(
        !gamma.is_null() && !beta.is_null() && !beta.is_null() && !std.is_null(),
        c"gamma && beta && beta && std && \"batchnorm has null parameter!\"",
        c"upstream/aom/av1/encoder/cnn.c",
        766,
        c"av1_cnn_batchnorm_c"
    );
    if channels <= 0 || width <= 0 || height <= 0 {
        return;
    }
    let ch_count = channels as usize;
    let w = width as usize;
    let h = height as usize;
    let s = stride as isize;
    let gamma_s = core::slice::from_raw_parts(gamma, ch_count);
    let beta_s = core::slice::from_raw_parts(beta, ch_count);
    let mean_s = core::slice::from_raw_parts(mean, ch_count);
    let std_s = core::slice::from_raw_parts(std, ch_count);
    for ch in 0..ch_count {
        let base = *image.add(ch);
        for row in 0..h {
            let row_slice = core::slice::from_raw_parts_mut(base.offset(row as isize * s), w);
            safe::cnn_batchnorm_row(row_slice, gamma_s[ch], beta_s[ch], mean_s[ch], std_s[ch]);
        }
    }
}

// SAFETY: caller guarantees `layer_config` is valid with `deconvolve != 0`,
// `input` points to `in_channels` readable planes, and `output` points to
// `out_channels` writable (possibly uninitialized) planes at `out_stride`.
pub unsafe extern "C-unwind" fn av1_cnn_deconvolve_c(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
) {
    let cfg = &*layer_config;
    c_assert!(
        cfg.deconvolve != 0,
        c"layer_config->deconvolve",
        c"upstream/aom/av1/encoder/cnn.c",
        787,
        c"av1_cnn_deconvolve_c"
    );
    let pad = cfg.pad as i32;
    if !(0..=2).contains(&pad) {
        c_assert!(
            false,
            c"0 && \"Unknown padding type\"",
            c"upstream/aom/av1/encoder/cnn.c",
            896,
            c"av1_cnn_deconvolve_c"
        );
        return;
    }
    let in_ch = cfg.in_channels as usize;
    let out_ch = cfg.out_channels as usize;
    let cstep = in_ch * out_ch;
    let (out_width, out_height) = safe::find_cnn_layer_output_size(in_width, in_height, cfg);
    let out_span = output_plane_span(out_width, out_height, out_stride);
    let w_len = (cfg.filter_height as usize) * (cfg.filter_width as usize) * cstep;
    let weights = if w_len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(cfg.weights, w_len)
    };
    let bias = if out_ch == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(cfg.bias, out_ch)
    };
    let mut in_storage: [MaybeUninit<&[f32]>; 256] = [const { MaybeUninit::uninit() }; 256];
    let inputs = build_input_slices(
        input,
        in_ch,
        in_width,
        in_height,
        in_stride,
        &mut in_storage,
    );

    for ch in 0..out_ch {
        let out_slice = if out_span == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut((*output.add(ch)).cast::<MaybeUninit<f32>>(), out_span)
        };
        safe::deconvolve_ch(
            inputs,
            in_width,
            in_height,
            in_stride as usize,
            cfg,
            weights,
            bias[ch],
            ch,
            out_slice,
            out_width,
            out_height,
            out_stride as usize,
            cstep,
        );
    }
}

// SAFETY: caller guarantees `input`, `cnn_config`, `thread_data`, and
// `output_struct` are valid and cover the configured layer dimensions.
// All temporary tensors are freed on both success and OOM failure.
pub unsafe extern "C-unwind" fn av1_cnn_predict_c(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    cnn_config: *const CNN_CONFIG,
    thread_data: *const CNN_THREAD_DATA,
    output_struct: *mut CNN_MULTI_OUT,
) -> bool {
    let cfg = &*cnn_config;
    let mut tensor1 = [TENSOR::empty(); 4];
    let mut tensor2 = [TENSOR::empty(); 4];

    let mut output: [*mut *mut f32; 4] = [core::ptr::null_mut(); 4];
    let out_chs = (*output_struct).output_channels;
    output[0] = (*output_struct).output_buffer;
    for out_idx in 1..((*output_struct).num_outputs as usize) {
        output[out_idx] = output[out_idx - 1].offset(*out_chs.add(out_idx - 1) as isize);
    }
    let out_stride = (*output_struct).output_strides;

    let mut i_width = in_width;
    let mut i_height = in_height;
    let mut success = true;

    for layer in 0..(cfg.num_layers as usize) {
        let layer_config = &cfg.layer_config[layer];
        let branch = layer_config.branch;
        let b_idx = branch as usize;
        let branch_config = &layer_config.branch_config;

        if layer == 0 {
            c_assert!(
                branch == 0,
                c"branch == 0",
                c"upstream/aom/av1/encoder/cnn.c",
                931,
                c"av1_cnn_predict_c"
            );
            assign_tensor(
                &mut tensor1[b_idx],
                input as *mut *mut f32,
                layer_config.in_channels,
                in_width,
                in_height,
                in_stride,
            );
        } else {
            core::mem::swap(&mut tensor1[b_idx], &mut tensor2[b_idx]);
            i_width = tensor1[b_idx].width;
            i_height = tensor1[b_idx].height;
        }

        let (o_width, o_height) = safe::find_cnn_layer_output_size(i_width, i_height, layer_config);
        let output_num = layer_config.output_num;
        if output_num == -1 {
            if !realloc_tensor(
                &mut tensor2[b_idx],
                layer_config.out_channels,
                o_width,
                o_height,
            ) {
                success = false;
                break;
            }
        } else {
            free_tensor(&mut tensor2[b_idx]);
            assign_tensor(
                &mut tensor2[b_idx],
                output[output_num as usize],
                layer_config.out_channels,
                o_width,
                o_height,
                *out_stride.offset(output_num as isize),
            );
        }

        c_assert!(
            !(layer_config.branch_combine_type as i32 != BRANCH_NOC as i32)
                || branch_config.branches_to_combine & (1 << branch) == 0,
            c"IMPLIES(layer_config->branch_combine_type != BRANCH_NOC, !(branch_config->branches_to_combine & (1 << branch)))",
            c"upstream/aom/av1/encoder/cnn.c",
            961,
            c"av1_cnn_predict_c"
        );

        if layer_config.branch_copy_type as i32 == BRANCH_INPUT as i32
            && !copy_active_tensor_to_branches(&tensor1[b_idx], layer_config, branch, &mut tensor2)
        {
            success = false;
            break;
        }

        c_assert!(
            tensor1[b_idx].channels == layer_config.in_channels,
            c"tensor1[branch].channels == layer_config->in_channels",
            c"upstream/aom/av1/encoder/cnn.c",
            970,
            c"av1_cnn_predict_c"
        );
        c_assert!(
            tensor2[b_idx].channels == layer_config.out_channels,
            c"tensor2[branch].channels == layer_config->out_channels",
            c"upstream/aom/av1/encoder/cnn.c",
            971,
            c"av1_cnn_predict_c"
        );

        if layer_config.deconvolve == 0 {
            if (*thread_data).num_workers > 1 {
                convolve_layer_mt(
                    tensor1[b_idx].buf.as_mut_ptr() as *mut *const f32,
                    tensor1[b_idx].width,
                    tensor1[b_idx].height,
                    tensor1[b_idx].stride,
                    layer_config,
                    thread_data,
                    tensor2[b_idx].buf.as_mut_ptr(),
                    tensor2[b_idx].stride,
                );
            } else {
                av1_cnn_convolve(
                    tensor1[b_idx].buf.as_mut_ptr() as *mut *const f32,
                    tensor1[b_idx].width,
                    tensor1[b_idx].height,
                    tensor1[b_idx].stride,
                    layer_config,
                    tensor2[b_idx].buf.as_mut_ptr(),
                    tensor2[b_idx].stride,
                    0,
                    1,
                );
            }
        } else {
            av1_cnn_deconvolve_c(
                tensor1[b_idx].buf.as_mut_ptr() as *mut *const f32,
                tensor1[b_idx].width,
                tensor1[b_idx].height,
                tensor1[b_idx].stride,
                layer_config,
                tensor2[b_idx].buf.as_mut_ptr(),
                tensor2[b_idx].stride,
            );
        }

        if layer_config.branch_copy_type as i32 == BRANCH_OUTPUT as i32 {
            let active_copy = tensor2[b_idx];
            if !copy_active_tensor_to_branches(&active_copy, layer_config, branch, &mut tensor2) {
                success = false;
                break;
            }
        }

        if layer_config.branch_combine_type as i32 == BRANCH_ADD as i32 {
            for b in 0..CNN_MAX_BRANCHES {
                if branch_config.branches_to_combine & (1 << b) != 0 && b != branch {
                    c_assert!(
                        tensor2[b as usize].equal_size(&tensor2[b_idx]),
                        c"check_tensor_equal_size(&tensor2[b], &tensor2[branch])",
                        c"upstream/aom/av1/encoder/cnn.c",
                        1004,
                        c"av1_cnn_predict_c"
                    );
                    let mut src_bufs = tensor2[b as usize].buf;
                    av1_cnn_add_c(
                        tensor2[b_idx].buf.as_mut_ptr(),
                        tensor2[b_idx].channels,
                        tensor2[b_idx].width,
                        tensor2[b_idx].height,
                        tensor2[b_idx].stride,
                        src_bufs.as_mut_ptr() as *mut *const f32,
                    );
                }
            }
        }

        av1_cnn_activate_c(
            tensor2[b_idx].buf.as_mut_ptr(),
            tensor2[b_idx].channels,
            tensor2[b_idx].width,
            tensor2[b_idx].height,
            tensor2[b_idx].stride,
            layer_config.activation,
        );

        if !layer_config.bn_params.bn_gamma.is_null() {
            av1_cnn_batchnorm_c(
                tensor2[b_idx].buf.as_mut_ptr(),
                tensor2[b_idx].channels,
                tensor2[b_idx].width,
                tensor2[b_idx].height,
                tensor2[b_idx].stride,
                layer_config.bn_params.bn_gamma,
                layer_config.bn_params.bn_beta,
                layer_config.bn_params.bn_mean,
                layer_config.bn_params.bn_std,
            );
        }

        if layer_config.branch_combine_type as i32 == BRANCH_CAT as i32 {
            if output_num == -1 {
                let mut cat_ok = true;
                for b in 0..CNN_MAX_BRANCHES {
                    if branch_config.branches_to_combine & (1 << b) != 0 && b != branch {
                        c_assert!(
                            tensor2[b as usize].equal_dims(&tensor2[b_idx]),
                            c"check_tensor_equal_dims(&tensor2[b], &tensor2[branch])",
                            c"upstream/aom/av1/encoder/cnn.c",
                            1030,
                            c"av1_cnn_predict_c"
                        );
                        c_assert!(
                            tensor2[b as usize].channels > 0,
                            c"tensor2[b].channels > 0",
                            c"upstream/aom/av1/encoder/cnn.c",
                            1031,
                            c"av1_cnn_predict_c"
                        );
                        let src_t = tensor2[b as usize];
                        if !concat_tensor(&src_t, &mut tensor2[b_idx]) {
                            cat_ok = false;
                            break;
                        }
                    }
                }
                if !cat_ok {
                    success = false;
                    break;
                }
            } else {
                let existing_channels = tensor2[b_idx].channels;
                let mut num_chs = existing_channels;
                for b in 0..CNN_MAX_BRANCHES {
                    if branch_config.branches_to_combine & (1 << b) != 0 && b != branch {
                        c_assert!(
                            tensor2[b as usize].equal_dims(&tensor2[b_idx]),
                            c"check_tensor_equal_dims(&tensor2[b], &tensor2[branch])",
                            c"upstream/aom/av1/encoder/cnn.c",
                            1040,
                            c"av1_cnn_predict_c"
                        );
                        num_chs += tensor2[b as usize].channels;
                    }
                }
                assign_tensor(
                    &mut tensor2[b_idx],
                    output[output_num as usize],
                    num_chs,
                    o_width,
                    o_height,
                    *out_stride.offset(output_num as isize),
                );
                num_chs = existing_channels;
                for b in 0..CNN_MAX_BRANCHES {
                    if branch_config.branches_to_combine & (1 << b) != 0 && b != branch {
                        c_assert!(
                            tensor2[b as usize].equal_dims(&tensor2[b_idx]),
                            c"check_tensor_equal_dims(&tensor2[b], &tensor2[branch])",
                            c"upstream/aom/av1/encoder/cnn.c",
                            1051,
                            c"av1_cnn_predict_c"
                        );
                        let src_t = tensor2[b as usize];
                        copy_tensor(&src_t, src_t.channels, num_chs, &mut tensor2[b_idx]);
                        num_chs += src_t.channels;
                    }
                }
            }
        }

        if layer_config.branch_copy_type as i32 == BRANCH_COMBINED as i32 {
            let active_copy = tensor2[b_idx];
            if !copy_active_tensor_to_branches(&active_copy, layer_config, branch, &mut tensor2) {
                success = false;
                break;
            }
        }
    }

    for b in 0..(CNN_MAX_BRANCHES as usize) {
        free_tensor(&mut tensor1[b]);
        free_tensor(&mut tensor2[b]);
    }
    success
}

// SAFETY: caller guarantees `dgd` points to `in_channels` planes covering
// `height x width` (or `(height + 2*ext_height) x (width + 2*ext_width)`
// centered at `(0, 0)` when `strict_bounds == 0`) at `stride`.
unsafe fn cnn_predict_img_multi_out_impl<T: Copy + Into<f32>>(
    dgd: *mut *mut T,
    width: i32,
    height: i32,
    stride: i32,
    max_val: f32,
    cnn_config: *const CNN_CONFIG,
    thread_data: *const CNN_THREAD_DATA,
    output: *mut CNN_MULTI_OUT,
) -> bool {
    let cfg = &*cnn_config;
    let ext_w = cfg.ext_width;
    let ext_h = cfg.ext_height;
    let in_width = width + 2 * ext_w;
    let in_height = height + 2 * ext_h;
    let in_channels = cfg.layer_config[0].in_channels;
    let plane_len = (in_width * in_height) as usize;
    let total_floats = plane_len * (in_channels as usize);
    let input_raw = aom_malloc(total_floats.wrapping_mul(core::mem::size_of::<f32>())) as *mut f32;
    if input_raw.is_null() {
        return false;
    }

    let mut inputs: [*mut f32; 256] = [core::ptr::null_mut(); 256];
    let w_u = width as usize;
    let h_u = height as usize;
    let ext_w_u = ext_w as usize;
    let ext_h_u = ext_h as usize;
    let in_w_u = in_width as usize;
    let in_h_u = in_height as usize;
    let stride_isize = stride as isize;

    for c in 0..(in_channels as usize) {
        let ch_ptr = input_raw.add(c * plane_len);
        inputs[c] = ch_ptr;
        let ch_uninit =
            core::slice::from_raw_parts_mut(ch_ptr.cast::<MaybeUninit<f32>>(), plane_len);
        let src_plane = *dgd.add(c);
        if cfg.strict_bounds != 0 {
            for i in 0..h_u {
                let src_row =
                    core::slice::from_raw_parts(src_plane.offset(i as isize * stride_isize), w_u);
                let dst_start = (ext_h_u + i) * in_w_u + ext_w_u;
                safe::normalize_row(src_row, &mut ch_uninit[dst_start..dst_start + w_u], max_val);
            }
            safe::extend_strict_borders(ch_uninit, w_u, h_u, ext_w_u, ext_h_u);
        } else {
            for row_idx in 0..in_h_u {
                let src_y = row_idx as isize - ext_h as isize;
                let src_row = core::slice::from_raw_parts(
                    src_plane.offset(src_y * stride_isize - ext_w as isize),
                    in_w_u,
                );
                let dst_start = row_idx * in_w_u;
                safe::normalize_row(
                    src_row,
                    &mut ch_uninit[dst_start..dst_start + in_w_u],
                    max_val,
                );
            }
        }
    }

    let success = av1_cnn_predict_c(
        inputs.as_mut_ptr() as *mut *const f32,
        in_width,
        in_height,
        in_width,
        cnn_config,
        thread_data,
        output,
    );
    aom_free(input_raw.cast::<core::ffi::c_void>());
    success
}

// SAFETY: caller guarantees `dgd`, `cnn_config`, `thread_data`, and `output`
// satisfy the preconditions of `cnn_predict_img_multi_out_impl` for 8-bit input.
pub unsafe extern "C-unwind" fn av1_cnn_predict_img_multi_out(
    dgd: *mut *mut u8,
    width: i32,
    height: i32,
    stride: i32,
    cnn_config: *const CNN_CONFIG,
    thread_data: *const CNN_THREAD_DATA,
    output: *mut CNN_MULTI_OUT,
) -> bool {
    cnn_predict_img_multi_out_impl(
        dgd,
        width,
        height,
        stride,
        255.0f32,
        cnn_config,
        thread_data,
        output,
    )
}

// SAFETY: caller guarantees `dgd`, `cnn_config`, `thread_data`, and `output`
// satisfy the preconditions of `cnn_predict_img_multi_out_impl` for HBD input.
pub unsafe extern "C-unwind" fn av1_cnn_predict_img_multi_out_highbd(
    dgd: *mut *mut u16,
    width: i32,
    height: i32,
    stride: i32,
    cnn_config: *const CNN_CONFIG,
    thread_data: *const CNN_THREAD_DATA,
    bit_depth: i32,
    output: *mut CNN_MULTI_OUT,
) -> bool {
    let max_val = ((1 << bit_depth) - 1) as f32;
    cnn_predict_img_multi_out_impl(
        dgd,
        width,
        height,
        stride,
        max_val,
        cnn_config,
        thread_data,
        output,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cnn_convolve_valid_activate_add_and_batchnorm() {
        let in0: [f32; 9] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0];
        let weights: [f32; 4] = [1.0, 0.0, 0.0, 1.0]; // 2x2 identity diagonal
        let bias: [f32; 1] = [0.5];
        // SAFETY: zeroed `CNN_LAYER_CONFIG` is valid before setting required fields.
        let mut layer: CNN_LAYER_CONFIG = unsafe { MaybeUninit::zeroed().assume_init() };
        layer.in_channels = 1;
        layer.out_channels = 1;
        layer.filter_width = 2;
        layer.filter_height = 2;
        layer.skip_width = 1;
        layer.skip_height = 1;
        layer.pad = PADDING_VALID as u8;
        layer.weights = weights.as_ptr();
        layer.bias = bias.as_ptr();

        let mut out_w = 0;
        let mut out_h = 0;
        // SAFETY: valid layer config and writable output pointers.
        unsafe {
            av1_find_cnn_layer_output_size(3, 3, &raw const layer, &raw mut out_w, &raw mut out_h);
        }
        assert_eq!((out_w, out_h), (2, 2));

        let mut out_buf = [MaybeUninit::<f32>::uninit(); 4];
        let inputs: [&[f32]; 1] = [&in0];
        safe::convolve_no_maxpool_padding_valid_ch(
            &inputs,
            3,
            3,
            3,
            &layer,
            &weights,
            bias[0],
            0,
            &mut out_buf,
            2,
            1,
        );
        // Expected: [1+5+0.5, 2+6+0.5, 4+8+0.5, 5+9+0.5] = [6.5, 8.5, 12.5, 14.5]
        let mut out_init = [0.0f32; 4];
        for i in 0..4 {
            // SAFETY: initialized by `convolve_no_maxpool_padding_valid_ch`.
            out_init[i] = unsafe { out_buf[i].assume_init() };
        }
        assert_eq!(out_init, [6.5, 8.5, 12.5, 14.5]);

        let add_vals = [-10.0f32, 1.5, -20.0, 0.5];
        let mut add_ptrs = [add_vals.as_ptr()];
        let mut out_ptrs2 = [out_init.as_mut_ptr()];
        // SAFETY: disjoint 2x2 planes.
        unsafe {
            av1_cnn_add_c(out_ptrs2.as_mut_ptr(), 1, 2, 2, 2, add_ptrs.as_mut_ptr());
            av1_cnn_activate_c(out_ptrs2.as_mut_ptr(), 1, 2, 2, 2, RELU as ACTIVATION);
        }
        assert_eq!(out_init, [0.0, 10.0, 0.0, 15.0]);

        let gamma = [2.0f32];
        let beta = [1.0f32];
        let mean = [5.0f32];
        let std = [5.0f32];
        let mut out_ptrs3 = [out_init.as_mut_ptr()];
        // SAFETY: valid 1-channel batchnorm parameters.
        unsafe {
            av1_cnn_batchnorm_c(
                out_ptrs3.as_mut_ptr(),
                1,
                2,
                2,
                2,
                gamma.as_ptr(),
                beta.as_ptr(),
                mean.as_ptr(),
                std.as_ptr(),
            );
        }
        assert_eq!(out_init, [-1.0, 3.0, -1.0, 5.0]);
    }

    #[test]
    fn cnn_deconvolve_padding_valid() {
        let in0: [f32; 4] = [1.0, 2.0, 3.0, 4.0];
        let mut in_ptrs = [in0.as_ptr()];
        let weights: [f32; 4] = [1.0, 2.0, 3.0, 4.0];
        let bias: [f32; 1] = [0.0];
        // SAFETY: zeroed `CNN_LAYER_CONFIG` is valid before setting required fields.
        let mut layer: CNN_LAYER_CONFIG = unsafe { MaybeUninit::zeroed().assume_init() };
        layer.in_channels = 1;
        layer.out_channels = 1;
        layer.filter_width = 2;
        layer.filter_height = 2;
        layer.skip_width = 1;
        layer.skip_height = 1;
        layer.deconvolve = 1;
        layer.pad = PADDING_VALID as u8;
        layer.weights = weights.as_ptr();
        layer.bias = bias.as_ptr();

        let mut out_buf = [MaybeUninit::<f32>::uninit(); 9];
        let mut out_ptrs = [out_buf.as_mut_ptr().cast::<f32>()];
        // SAFETY: valid 2x2 input, 2x2 filter, 3x3 output.
        unsafe {
            av1_cnn_deconvolve_c(
                in_ptrs.as_mut_ptr(),
                2,
                2,
                2,
                &raw const layer,
                out_ptrs.as_mut_ptr(),
                3,
            );
        }
        let mut out = [0.0f32; 9];
        for i in 0..9 {
            // SAFETY: initialized by `av1_cnn_deconvolve_c`.
            out[i] = unsafe { out_buf[i].assume_init() };
        }
        // Standard 2D full convolution of [[1,2],[3,4]] with [[1,2],[3,4]]:
        // [1, 4, 4,  6, 20, 16,  9, 24, 16]
        assert_eq!(out, [1.0, 4.0, 4.0, 6.0, 20.0, 16.0, 9.0, 24.0, 16.0]);
    }
}
