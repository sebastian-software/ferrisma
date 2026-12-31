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

use crate::av1::encoder::types::*;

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

    use super::CONVOLVE_OPS;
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

    pub(super) trait FloatSlot: Copy {
        fn set(&mut self, val: f32);
    }

    impl FloatSlot for f32 {
        #[inline(always)]
        fn set(&mut self, val: f32) {
            *self = val;
        }
    }

    impl FloatSlot for MaybeUninit<f32> {
        #[inline(always)]
        fn set(&mut self, val: f32) {
            self.write(val);
        }
    }

    pub(super) fn convolve_maxpool_padding_zero_ch<S: FloatSlot>(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [S],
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
                out[u * out_stride + v].set(best);
                w += skip_w;
                v += 1;
            }
            h += skip_h;
            u += 1;
        }
    }

    pub(super) fn convolve_maxpool_padding_replicate_ch<S: FloatSlot>(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [S],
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
                out[u * out_stride + v].set(best);
                w += skip_w;
                v += 1;
            }
            h += skip_h;
            u += 1;
        }
    }

    pub(super) fn convolve_maxpool_padding_valid_ch<S: FloatSlot>(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [S],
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
                out[u * out_stride + v].set(best);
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

    pub(super) fn convolve_element_wise_ch_single<S: FloatSlot>(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [S],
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
                out[out_index].set(sum);
                w += skip_w;
                out_index += 1;
            }
            h += skip_h;
            u += 1;
        }
    }

    pub(super) fn convolve_no_maxpool_padding_zero_ch<S: FloatSlot>(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [S],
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
                out[out_index].set(sum);
                w += cfg.skip_width;
                out_index += 1;
            }
            h += cfg.skip_height;
            u += 1;
        }
    }

    pub(super) fn convolve_no_maxpool_padding_replicate_ch<S: FloatSlot>(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [S],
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
                out[out_index].set(sum);
                w += cfg.skip_width;
                out_index += 1;
            }
            h += cfg.skip_height;
            u += 1;
        }
    }

    pub(super) fn convolve_no_maxpool_padding_valid_ch<S: FloatSlot>(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [S],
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
                out[out_index].set(sum);
                w += skip_w;
                out_index += 1;
            }
            h += skip_h;
            u += 1;
        }
    }

    pub(super) fn deconvolve_ch<S: FloatSlot>(
        inputs: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: usize,
        cfg: &CNN_LAYER_CONFIG,
        weights: &[f32],
        bias_i: f32,
        out_ch: usize,
        out: &mut [S],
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
                out[(u as usize) * out_stride + v as usize].set(sum);
            }
        }
    }

    pub(super) fn normalize_row<T: Copy + Into<f32>, S: FloatSlot>(
        src: &[T],
        dst: &mut [S],
        max_val: f32,
    ) {
        for (&s, d) in src.iter().zip(dst.iter_mut()) {
            d.set(s.into() / max_val);
        }
    }

    pub(super) fn extend_strict_borders<S: FloatSlot>(
        buf: &mut [S],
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

    pub(super) fn cnn_add_planes(
        channels: i32,
        width: i32,
        height: i32,
        mut with_rows: impl FnMut(usize, usize, &mut dyn FnMut(&mut [f32], &[f32])),
    ) {
        if channels <= 0 || width <= 0 || height <= 0 {
            return;
        }
        for c in 0..(channels as usize) {
            for i in 0..(height as usize) {
                with_rows(c, i, &mut |dst, add| cnn_add_row(dst, add));
            }
        }
    }

    pub(super) fn cnn_activate_planes(
        channels: i32,
        width: i32,
        height: i32,
        layer_activation: ACTIVATION,
        mut with_row: impl FnMut(usize, usize, &mut dyn FnMut(&mut [f32])),
    ) {
        let act = layer_activation as i32;
        if act == SIGMOID as i32 {
            c_assert!(
                false,
                c"0 && \"Sigmoid has not been supported in CNN.\"",
                c"upstream/aom/av1/encoder/cnn.c",
                324,
                c"av1_cnn_activate_c"
            );
            return;
        }
        if act != RELU as i32 && act != SOFTSIGN as i32 && act != NONE as i32 {
            c_assert!(
                false,
                c"0 && \"Unknown activation type\"",
                c"upstream/aom/av1/encoder/cnn.c",
                326,
                c"av1_cnn_activate_c"
            );
            return;
        }
        if channels <= 0 || width <= 0 || height <= 0 || act == NONE as i32 {
            return;
        }
        for c in 0..(channels as usize) {
            for i in 0..(height as usize) {
                if act == RELU as i32 {
                    with_row(c, i, &mut cnn_activate_row_relu);
                } else {
                    with_row(c, i, &mut cnn_activate_row_softsign);
                }
            }
        }
    }

    pub(super) fn cnn_batchnorm_planes(
        channels: i32,
        width: i32,
        height: i32,
        gamma: &[f32],
        beta: &[f32],
        mean: &[f32],
        std: &[f32],
        mut with_row: impl FnMut(usize, usize, &mut dyn FnMut(&mut [f32])),
    ) {
        if channels <= 0 || width <= 0 || height <= 0 {
            return;
        }
        for ch in 0..(channels as usize) {
            let (g, b, m, s) = (gamma[ch], beta[ch], mean[ch], std[ch]);
            for row in 0..(height as usize) {
                with_row(ch, row, &mut |r| cnn_batchnorm_row(r, g, b, m, s));
            }
        }
    }

    pub(super) struct LayerConvSpec<'a> {
        pub(super) in_width: i32,
        pub(super) in_height: i32,
        pub(super) in_stride: usize,
        pub(super) cfg: &'a CNN_LAYER_CONFIG,
        pub(super) weights: &'a [f32],
        pub(super) bias: &'a [f32],
        pub(super) out_stride: i32,
    }

    pub(super) fn assert_valid_padding_layer(cfg: &CNN_LAYER_CONFIG) {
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
    }

    pub(super) fn validate_deconvolve_layer(cfg: &CNN_LAYER_CONFIG) -> bool {
        c_assert!(
            cfg.deconvolve != 0,
            c"layer_config->deconvolve",
            c"upstream/aom/av1/encoder/cnn.c",
            787,
            c"av1_cnn_deconvolve_c"
        );
        if !(0..=2).contains(&(cfg.pad as i32)) {
            c_assert!(
                false,
                c"0 && \"Unknown padding type\"",
                c"upstream/aom/av1/encoder/cnn.c",
                896,
                c"av1_cnn_deconvolve_c"
            );
            return false;
        }
        true
    }

    pub(super) fn assert_batchnorm_non_null(ok: bool) {
        c_assert!(
            ok,
            c"gamma && beta && beta && std && \"batchnorm has null parameter!\"",
            c"upstream/aom/av1/encoder/cnn.c",
            766,
            c"av1_cnn_batchnorm_c"
        );
    }

    pub(super) fn assert_workers_non_null(ok: bool) {
        c_assert!(
            ok,
            c"thread_data->workers",
            c"upstream/aom/av1/encoder/cnn.c",
            729,
            c"convolve_layer_mt"
        );
    }

    pub(super) fn layer_buffer_dims(
        in_width: i32,
        in_height: i32,
        cfg: &CNN_LAYER_CONFIG,
        out_stride: i32,
    ) -> (usize, usize, usize, usize, i32, i32) {
        let in_ch = cfg.in_channels as usize;
        let out_ch = cfg.out_channels as usize;
        let (out_w, out_h) = find_cnn_layer_output_size(in_width, in_height, cfg);
        let out_span = if out_h > 0 && out_w > 0 {
            ((out_h - 1) * out_stride + out_w) as usize
        } else {
            0
        };
        let w_len = (cfg.filter_height as usize) * (cfg.filter_width as usize) * in_ch * out_ch;
        (in_ch, out_ch, w_len, out_span, out_w, out_h)
    }

    pub(super) fn convolve_no_maxpool_padding_valid_dispatch<S: FloatSlot>(
        spec: &LayerConvSpec<'_>,
        inputs: &[&[f32]],
        start_idx: i32,
        cstep: usize,
        channel_step: i32,
        mut with_out_ch: impl FnMut(usize, &mut dyn FnMut(&mut [S])),
    ) {
        let mut i = start_idx;
        while i < spec.cfg.out_channels {
            let ch = i as usize;
            with_out_ch(ch, &mut |out_slice| {
                convolve_no_maxpool_padding_valid_ch(
                    inputs,
                    spec.in_width,
                    spec.in_height,
                    spec.in_stride,
                    spec.cfg,
                    spec.weights,
                    spec.bias[ch],
                    ch,
                    out_slice,
                    spec.out_stride as usize,
                    cstep,
                );
            });
            i += channel_step;
        }
    }

    pub(super) fn deconvolve_dispatch<S: FloatSlot>(
        spec: &LayerConvSpec<'_>,
        inputs: &[&[f32]],
        out_width: i32,
        out_height: i32,
        mut with_out_ch: impl FnMut(usize, &mut dyn FnMut(&mut [S])),
    ) {
        let cstep = (spec.cfg.in_channels as usize) * (spec.cfg.out_channels as usize);
        for ch in 0..(spec.cfg.out_channels as usize) {
            with_out_ch(ch, &mut |out_slice| {
                deconvolve_ch(
                    inputs,
                    spec.in_width,
                    spec.in_height,
                    spec.in_stride,
                    spec.cfg,
                    spec.weights,
                    spec.bias[ch],
                    ch,
                    out_slice,
                    out_width,
                    out_height,
                    spec.out_stride as usize,
                    cstep,
                );
            });
        }
    }

    pub(super) enum ConvolveMode {
        Maxpool,
        ElementWise,
        NoMaxpoolZeroOrReplicate,
        NoMaxpoolValidRtcd { cstep: i32, channel_step: i32 },
        InvalidPadding,
    }

    pub(super) fn classify_convolve(cfg: &CNN_LAYER_CONFIG, step: i32) -> ConvolveMode {
        c_assert!(
            cfg.deconvolve == 0,
            c"!layer_config->deconvolve",
            c"upstream/aom/av1/encoder/cnn.c",
            654,
            c"av1_cnn_convolve"
        );
        let cstep = cfg.in_channels * cfg.out_channels;
        let channel_step = if step > 1 { step } else { 1 };
        if cfg.maxpool != 0 && (cfg.skip_height > 1 || cfg.skip_width > 1) {
            ConvolveMode::Maxpool
        } else if cfg.filter_height == 1 && cfg.filter_width == 1 {
            ConvolveMode::ElementWise
        } else {
            match cfg.pad as i32 {
                0 | 1 => ConvolveMode::NoMaxpoolZeroOrReplicate,
                2 => ConvolveMode::NoMaxpoolValidRtcd {
                    cstep,
                    channel_step,
                },
                _ => {
                    c_assert!(
                        false,
                        c"0 && \"Unknown padding type\"",
                        c"upstream/aom/av1/encoder/cnn.c",
                        707,
                        c"av1_cnn_convolve"
                    );
                    ConvolveMode::InvalidPadding
                }
            }
        }
    }

    pub(super) fn convolve_sliced_dispatch<S: FloatSlot>(
        mode: ConvolveMode,
        spec: &LayerConvSpec<'_>,
        inputs: &[&[f32]],
        start_idx: i32,
        step: i32,
        mut with_out_ch: impl FnMut(usize, &mut dyn FnMut(&mut [S])),
        mut write_elem: impl FnMut(usize, usize, f32),
    ) {
        let (in_width, in_height, in_stride) = (spec.in_width, spec.in_height, spec.in_stride);
        let (cfg, weights, bias, out_stride) = (spec.cfg, spec.weights, spec.bias, spec.out_stride);
        let cstep = (cfg.in_channels * cfg.out_channels) as usize;
        let filter_height_half = cfg.filter_height >> 1;
        let filter_width_half = cfg.filter_width >> 1;
        let channel_step = if step > 1 { step } else { 1 };
        let out_ch = cfg.out_channels as usize;
        match mode {
            ConvolveMode::Maxpool => {
                for ch in 0..out_ch {
                    with_out_ch(ch, &mut |out_slice| match cfg.pad as i32 {
                        0 => convolve_maxpool_padding_zero_ch(
                            inputs,
                            in_width,
                            in_height,
                            in_stride,
                            cfg,
                            weights,
                            bias[ch],
                            ch,
                            out_slice,
                            out_stride as usize,
                            cstep,
                            filter_width_half,
                            filter_height_half,
                        ),
                        1 => convolve_maxpool_padding_replicate_ch(
                            inputs,
                            in_width,
                            in_height,
                            in_stride,
                            cfg,
                            weights,
                            bias[ch],
                            ch,
                            out_slice,
                            out_stride as usize,
                            cstep,
                            filter_width_half,
                            filter_height_half,
                        ),
                        2 => convolve_maxpool_padding_valid_ch(
                            inputs,
                            in_width,
                            in_height,
                            in_stride,
                            cfg,
                            weights,
                            bias[ch],
                            ch,
                            out_slice,
                            out_stride as usize,
                            cstep,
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
                    });
                }
            }
            ConvolveMode::ElementWise => {
                if step <= 1 {
                    for ch in 0..out_ch {
                        with_out_ch(ch, &mut |out_slice| {
                            convolve_element_wise_ch_single(
                                inputs,
                                in_width,
                                in_height,
                                in_stride,
                                cfg,
                                weights,
                                bias[ch],
                                ch,
                                out_slice,
                                out_stride as usize,
                            );
                        });
                    }
                } else {
                    let start_h =
                        get_start_shift_convolve(in_height, cfg.filter_height, cfg.skip_height);
                    let start_w =
                        get_start_shift_convolve(in_width, cfg.filter_width, cfg.skip_width)
                            + start_idx * cfg.skip_width;
                    let out_w_step = step;
                    let in_w_step = cfg.skip_width * out_w_step;
                    for ch in 0..out_ch {
                        let mut h = start_h;
                        let mut u = 0i32;
                        while h < in_height {
                            let in_h = (h as usize) * in_stride;
                            let mut out_index = u * out_stride + start_idx;
                            let mut w = start_w;
                            while w < in_width {
                                let sum = convolve_element_wise_pixel(
                                    inputs,
                                    weights,
                                    bias[ch],
                                    out_ch,
                                    ch,
                                    in_h + w as usize,
                                );
                                write_elem(ch, out_index as usize, sum);
                                w += in_w_step;
                                out_index += out_w_step;
                            }
                            h += cfg.skip_height;
                            u += 1;
                        }
                    }
                }
            }
            ConvolveMode::NoMaxpoolZeroOrReplicate => {
                let ii_shift = filter_height_half - (cfg.filter_height - 1) % 2;
                let jj_shift = filter_width_half - (cfg.filter_width - 1) % 2;
                let pad = cfg.pad as i32;
                let mut i = start_idx;
                while i < cfg.out_channels {
                    let ch = i as usize;
                    with_out_ch(ch, &mut |out_slice| {
                        if pad == 0 {
                            convolve_no_maxpool_padding_zero_ch(
                                inputs,
                                in_width,
                                in_height,
                                in_stride,
                                cfg,
                                weights,
                                bias[ch],
                                ch,
                                out_slice,
                                out_stride as usize,
                                cstep,
                                filter_width_half,
                                filter_height_half,
                                ii_shift,
                                jj_shift,
                            );
                        } else {
                            convolve_no_maxpool_padding_replicate_ch(
                                inputs,
                                in_width,
                                in_height,
                                in_stride,
                                cfg,
                                weights,
                                bias[ch],
                                ch,
                                out_slice,
                                out_stride as usize,
                                cstep,
                                ii_shift,
                                jj_shift,
                            );
                        }
                    });
                    i += channel_step;
                }
            }
            ConvolveMode::NoMaxpoolValidRtcd { .. } | ConvolveMode::InvalidPadding => {}
        }
    }

    pub(super) struct SafeTensor {
        pub(super) data: Vec<f32>,
        pub(super) channels: i32,
        pub(super) width: i32,
        pub(super) height: i32,
    }

    impl SafeTensor {
        fn empty() -> Self {
            Self {
                data: Vec::new(),
                channels: 0,
                width: 0,
                height: 0,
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

        fn realloc(&mut self, channels: i32, width: i32, height: i32) -> bool {
            let need = (channels as usize) * (width as usize) * (height as usize);
            if self.data.capacity() < need
                && self.data.try_reserve_exact(need - self.data.len()).is_err()
            {
                return false;
            }
            self.data.resize(need, 0.0f32);
            self.channels = channels;
            self.width = width;
            self.height = height;
            true
        }

        fn copy_from_external(
            &mut self,
            planes: &[&[f32]],
            stride: usize,
            copy_channels: i32,
            width: i32,
            height: i32,
        ) -> bool {
            if !self.realloc(copy_channels, width, height) {
                return false;
            }
            let (w, h) = (width as usize, height as usize);
            let plane_len = w * h;
            for c in 0..(copy_channels as usize) {
                let dst_plane = &mut self.data[c * plane_len..(c + 1) * plane_len];
                if stride == w {
                    dst_plane.copy_from_slice(&planes[c][..plane_len]);
                } else {
                    for r in 0..h {
                        dst_plane[r * w..(r + 1) * w]
                            .copy_from_slice(&planes[c][r * stride..r * stride + w]);
                    }
                }
            }
            true
        }

        fn copy_from_tensor(&mut self, src: &Self, copy_channels: i32, dst_offset: i32) {
            let plane_len = (self.width as usize) * (self.height as usize);
            let ch = copy_channels as usize;
            let off = dst_offset as usize;
            self.data[off * plane_len..(off + ch) * plane_len]
                .copy_from_slice(&src.data[..ch * plane_len]);
        }

        fn concat_from(&mut self, src: &Self) -> bool {
            let dst_ch = self.channels;
            let new_ch = dst_ch + src.channels;
            let plane_len = (self.width as usize) * (self.height as usize);
            let need = (new_ch as usize) * plane_len;
            if self.data.capacity() < need
                && self.data.try_reserve_exact(need - self.data.len()).is_err()
            {
                return false;
            }
            self.data.resize(need, 0.0f32);
            self.channels = new_ch;
            self.copy_from_tensor(src, src.channels, dst_ch);
            true
        }

        fn add_inplace(&mut self, src: &Self) {
            for (d, &s) in self.data.iter_mut().zip(src.data.iter()) {
                *d += s;
            }
        }

        fn activate_inplace(&mut self, act: ACTIVATION) {
            let a = act as i32;
            if a == SIGMOID as i32 {
                c_assert!(
                    false,
                    c"0 && \"Sigmoid has not been supported in CNN.\"",
                    c"upstream/aom/av1/encoder/cnn.c",
                    324,
                    c"av1_cnn_activate_c"
                );
                return;
            }
            if a != RELU as i32 && a != SOFTSIGN as i32 && a != NONE as i32 {
                c_assert!(
                    false,
                    c"0 && \"Unknown activation type\"",
                    c"upstream/aom/av1/encoder/cnn.c",
                    326,
                    c"av1_cnn_activate_c"
                );
                return;
            }
            if a == RELU as i32 {
                cnn_activate_row_relu(&mut self.data);
            } else if a == SOFTSIGN as i32 {
                cnn_activate_row_softsign(&mut self.data);
            }
        }

        fn batchnorm_inplace(&mut self, gamma: &[f32], beta: &[f32], mean: &[f32], std: &[f32]) {
            let plane_len = (self.width as usize) * (self.height as usize);
            for ch in 0..(self.channels as usize) {
                let slice = &mut self.data[ch * plane_len..(ch + 1) * plane_len];
                cnn_batchnorm_row(slice, gamma[ch], beta[ch], mean[ch], std[ch]);
            }
        }
    }

    pub(super) struct LayerWeights<'a> {
        pub(super) weights: &'a [f32],
        pub(super) bias: &'a [f32],
        pub(super) bn: Option<(&'a [f32], &'a [f32], &'a [f32], &'a [f32])>,
    }

    fn copy_active_to_branches(
        src: &SafeTensor,
        layer_config: &CNN_LAYER_CONFIG,
        branch: i32,
        t2: &mut [SafeTensor; 4],
    ) -> bool {
        let branch_config = &layer_config.branch_config;
        for b in 0..CNN_MAX_BRANCHES {
            if branch_config.input_to_branches & (1 << b) != 0 && b != branch {
                let copy_ch = if branch_config.channels_to_copy > 0 {
                    branch_config.channels_to_copy
                } else {
                    src.channels
                };
                if !t2[b as usize].realloc(copy_ch, src.width, src.height) {
                    return false;
                }
                t2[b as usize].copy_from_tensor(src, copy_ch, 0);
            }
        }
        true
    }

    fn split_two_mut(
        tensors: &mut [SafeTensor; 4],
        dst_idx: usize,
        src_idx: usize,
    ) -> (&mut SafeTensor, &SafeTensor) {
        if dst_idx < src_idx {
            let (left, right) = tensors.split_at_mut(src_idx);
            (&mut left[dst_idx], &right[0])
        } else {
            let (left, right) = tensors.split_at_mut(dst_idx);
            (&mut right[0], &left[src_idx])
        }
    }

    fn copy_branch_to_targets(
        t2: &mut [SafeTensor; 4],
        layer_config: &CNN_LAYER_CONFIG,
        branch: i32,
    ) -> bool {
        let branch_config = &layer_config.branch_config;
        let b_idx = branch as usize;
        for b in 0..CNN_MAX_BRANCHES {
            if branch_config.input_to_branches & (1 << b) != 0 && b != branch {
                let (dst, src) = split_two_mut(t2, b as usize, b_idx);
                let copy_ch = if branch_config.channels_to_copy > 0 {
                    branch_config.channels_to_copy
                } else {
                    src.channels
                };
                if !dst.realloc(copy_ch, src.width, src.height) {
                    return false;
                }
                dst.copy_from_tensor(src, copy_ch, 0);
            }
        }
        true
    }

    #[inline(always)]
    pub(super) fn cnn_predict_core<'a>(
        cfg: &'a CNN_CONFIG,
        in_planes: &[&[f32]],
        in_width: i32,
        in_height: i32,
        in_stride: i32,
        num_workers: i32,
        get_layer: impl Fn(usize) -> LayerWeights<'a>,
        mut run_external_conv: impl FnMut(
            usize,
            &mut [*const f32; 256],
            &mut [*mut f32; 256],
            i32,
            i32,
            i32,
            bool,
        ),
        mut write_output: impl FnMut(usize, usize, usize, &[f32]),
    ) -> bool {
        let mut t1 = [
            SafeTensor::empty(),
            SafeTensor::empty(),
            SafeTensor::empty(),
            SafeTensor::empty(),
        ];
        let mut t2 = [
            SafeTensor::empty(),
            SafeTensor::empty(),
            SafeTensor::empty(),
            SafeTensor::empty(),
        ];
        let mut i_width = in_width;
        let mut i_height = in_height;
        let mut ip: [*const f32; 256] = [core::ptr::null(); 256];
        let mut op: [*mut f32; 256] = [core::ptr::null_mut(); 256];

        for layer in 0..(cfg.num_layers as usize) {
            let lc = &cfg.layer_config[layer];
            let branch = lc.branch;
            let b_idx = branch as usize;
            let branch_config = &lc.branch_config;

            if layer == 0 {
                c_assert!(
                    branch == 0,
                    c"branch == 0",
                    c"upstream/aom/av1/encoder/cnn.c",
                    931,
                    c"av1_cnn_predict_c"
                );
                if !t1[b_idx].copy_from_external(
                    in_planes,
                    in_stride as usize,
                    lc.in_channels,
                    in_width,
                    in_height,
                ) {
                    return false;
                }
            } else {
                core::mem::swap(&mut t1[b_idx], &mut t2[b_idx]);
                i_width = t1[b_idx].width;
                i_height = t1[b_idx].height;
            }

            let (o_width, o_height) = find_cnn_layer_output_size(i_width, i_height, lc);
            let output_num = lc.output_num;
            if !t2[b_idx].realloc(lc.out_channels, o_width, o_height) {
                return false;
            }

            c_assert!(
                !(lc.branch_combine_type as i32 != BRANCH_NOC as i32)
                    || branch_config.branches_to_combine & (1 << branch) == 0,
                c"IMPLIES(layer_config->branch_combine_type != BRANCH_NOC, !(branch_config->branches_to_combine & (1 << branch)))",
                c"upstream/aom/av1/encoder/cnn.c",
                961,
                c"av1_cnn_predict_c"
            );

            if lc.branch_copy_type as i32 == BRANCH_INPUT as i32
                && !copy_active_to_branches(&t1[b_idx], lc, branch, &mut t2)
            {
                return false;
            }

            c_assert!(
                t1[b_idx].channels == lc.in_channels,
                c"tensor1[branch].channels == layer_config->in_channels",
                c"upstream/aom/av1/encoder/cnn.c",
                970,
                c"av1_cnn_predict_c"
            );
            c_assert!(
                t2[b_idx].channels == lc.out_channels,
                c"tensor2[branch].channels == layer_config->out_channels",
                c"upstream/aom/av1/encoder/cnn.c",
                971,
                c"av1_cnn_predict_c"
            );

            let in_plane_len = (t1[b_idx].width as usize) * (t1[b_idx].height as usize);
            let in_ch = t1[b_idx].channels as usize;
            let out_plane_len = (o_width as usize) * (o_height as usize);
            let lw = get_layer(layer);

            let mut call_ext = |mt: bool| {
                for (c, ch_buf) in t1[b_idx]
                    .data
                    .chunks_exact(in_plane_len)
                    .take(in_ch)
                    .enumerate()
                {
                    ip[c] = ch_buf.as_ptr();
                }
                let oc = lc.out_channels as usize;
                if oc > 0 {
                    let pl = t2[b_idx].data.len() / oc;
                    for (c, ch_buf) in t2[b_idx].data.chunks_exact_mut(pl).take(oc).enumerate() {
                        op[c] = ch_buf.as_mut_ptr();
                    }
                }
                run_external_conv(
                    layer,
                    &mut ip,
                    &mut op,
                    t1[b_idx].width,
                    t1[b_idx].height,
                    o_width,
                    mt,
                );
            };
            if lc.deconvolve != 0 {
                if validate_deconvolve_layer(lc) {
                    let mut in_refs: [&[f32]; 256] = [&[]; 256];
                    for c in 0..in_ch {
                        in_refs[c] = &t1[b_idx].data[c * in_plane_len..(c + 1) * in_plane_len];
                    }
                    let spec = LayerConvSpec {
                        in_width: t1[b_idx].width,
                        in_height: t1[b_idx].height,
                        in_stride: t1[b_idx].width as usize,
                        cfg: lc,
                        weights: lw.weights,
                        bias: lw.bias,
                        out_stride: o_width,
                    };
                    let out_data = &mut t2[b_idx].data;
                    deconvolve_dispatch(&spec, &in_refs[..in_ch], o_width, o_height, |ch, f| {
                        f(&mut out_data[ch * out_plane_len..(ch + 1) * out_plane_len]);
                    });
                }
            } else if num_workers > 1 {
                call_ext(true);
            } else {
                let mode = classify_convolve(lc, 1);
                match mode {
                    ConvolveMode::NoMaxpoolValidRtcd { .. } => call_ext(false),
                    ConvolveMode::InvalidPadding => {}
                    _ => {
                        let mut in_refs: [&[f32]; 256] = [&[]; 256];
                        for c in 0..in_ch {
                            in_refs[c] = &t1[b_idx].data[c * in_plane_len..(c + 1) * in_plane_len];
                        }
                        let spec = LayerConvSpec {
                            in_width: t1[b_idx].width,
                            in_height: t1[b_idx].height,
                            in_stride: t1[b_idx].width as usize,
                            cfg: lc,
                            weights: lw.weights,
                            bias: lw.bias,
                            out_stride: o_width,
                        };
                        let out_data = &mut t2[b_idx].data;
                        convolve_sliced_dispatch(
                            mode,
                            &spec,
                            &in_refs[..in_ch],
                            0,
                            1,
                            |ch, f| {
                                f(&mut out_data[ch * out_plane_len..(ch + 1) * out_plane_len]);
                            },
                            |_, _, _| unreachable!(),
                        );
                    }
                }
            }

            if lc.branch_copy_type as i32 == BRANCH_OUTPUT as i32
                && !copy_branch_to_targets(&mut t2, lc, branch)
            {
                return false;
            }

            if lc.branch_combine_type as i32 == BRANCH_ADD as i32 {
                for b in 0..CNN_MAX_BRANCHES {
                    if branch_config.branches_to_combine & (1 << b) != 0 && b != branch {
                        let (dst, src) = split_two_mut(&mut t2, b_idx, b as usize);
                        c_assert!(
                            src.equal_size(dst),
                            c"check_tensor_equal_size(&tensor2[b], &tensor2[branch])",
                            c"upstream/aom/av1/encoder/cnn.c",
                            1004,
                            c"av1_cnn_predict_c"
                        );
                        dst.add_inplace(src);
                    }
                }
            }

            t2[b_idx].activate_inplace(lc.activation);

            if let Some((gamma, beta, mean, std)) = lw.bn {
                t2[b_idx].batchnorm_inplace(gamma, beta, mean, std);
            }

            if lc.branch_combine_type as i32 == BRANCH_CAT as i32 {
                for b in 0..CNN_MAX_BRANCHES {
                    if branch_config.branches_to_combine & (1 << b) != 0 && b != branch {
                        let (dst, src) = split_two_mut(&mut t2, b_idx, b as usize);
                        c_assert!(
                            src.equal_dims(dst),
                            c"check_tensor_equal_dims(&tensor2[b], &tensor2[branch])",
                            c"upstream/aom/av1/encoder/cnn.c",
                            1030,
                            c"av1_cnn_predict_c"
                        );
                        if output_num == -1 {
                            c_assert!(
                                src.channels > 0,
                                c"tensor2[b].channels > 0",
                                c"upstream/aom/av1/encoder/cnn.c",
                                1031,
                                c"av1_cnn_predict_c"
                            );
                        }
                        if !dst.concat_from(src) {
                            return false;
                        }
                    }
                }
            }

            if output_num != -1 {
                let t = &t2[b_idx];
                let (w, h) = (t.width as usize, t.height as usize);
                let pl = w * h;
                for c in 0..(t.channels as usize) {
                    for r in 0..h {
                        write_output(
                            output_num as usize,
                            c,
                            r,
                            &t.data[c * pl + r * w..c * pl + (r + 1) * w],
                        );
                    }
                }
            }

            if lc.branch_copy_type as i32 == BRANCH_COMBINED as i32
                && !copy_branch_to_targets(&mut t2, lc, branch)
            {
                return false;
            }
        }
        true
    }

    #[inline]
    pub(super) fn layer_weight_len(lc: &CNN_LAYER_CONFIG) -> usize {
        (lc.filter_height as usize)
            * (lc.filter_width as usize)
            * (lc.in_channels as usize)
            * (lc.out_channels as usize)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_convolve_ops(
        input: *mut *const f32,
        in_width: i32,
        in_height: i32,
        in_stride: i32,
        layer_config: *const CNN_LAYER_CONFIG,
        output: *mut *mut f32,
        out_stride: i32,
        num_workers: i32,
    ) -> ([CONVOLVE_OPS; 32], usize) {
        let active = num_workers.min(32).max(0) as usize;
        let mut ops = [CONVOLVE_OPS {
            input,
            in_width,
            in_height,
            in_stride,
            layer_config,
            output,
            out_stride,
            start_idx: 0,
            th_step: num_workers,
        }; 32];
        for (th, slot) in ops.iter_mut().take(active).enumerate() {
            slot.start_idx = th as i32;
        }
        (ops, active)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn predict_img_multi_out_core<T: Copy + Into<f32>>(
        cfg: &CNN_CONFIG,
        width: i32,
        height: i32,
        max_val: f32,
        read_src_row: impl FnMut(usize, isize, isize, usize, &mut dyn FnMut(&[T])),
        run_predict: impl FnOnce(&mut [*const f32; 256], i32, i32) -> bool,
    ) -> bool {
        let (iw, ih) = (width + 2 * cfg.ext_width, height + 2 * cfg.ext_height);
        let ich = cfg.layer_config[0].in_channels as usize;
        let pl = (iw * ih) as usize;
        let total = pl * ich;
        let mut buf = Vec::<f32>::new();
        if buf.try_reserve_exact(total).is_err() {
            return false;
        }
        buf.resize(total, 0.0f32);
        fill_normalized_input(
            ich,
            width as usize,
            height as usize,
            cfg.ext_width as usize,
            cfg.ext_height as usize,
            cfg.strict_bounds != 0,
            max_val,
            &mut buf,
            read_src_row,
        );
        let mut inputs = [core::ptr::null::<f32>(); 256];
        for (c, ch_buf) in buf.chunks_exact(pl).take(ich).enumerate() {
            inputs[c] = ch_buf.as_ptr();
        }
        run_predict(&mut inputs, iw, ih)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn fill_normalized_input<T: Copy + Into<f32>, S: FloatSlot>(
        in_channels: usize,
        width: usize,
        height: usize,
        ext_w: usize,
        ext_h: usize,
        strict_bounds: bool,
        max_val: f32,
        dst_all: &mut [S],
        mut read_src_row: impl FnMut(usize, isize, isize, usize, &mut dyn FnMut(&[T])),
    ) {
        let in_w = width + 2 * ext_w;
        let in_h = height + 2 * ext_h;
        let plane_len = in_w * in_h;
        for c in 0..in_channels {
            let ch_uninit = &mut dst_all[c * plane_len..(c + 1) * plane_len];
            if strict_bounds {
                for i in 0..height {
                    let dst_start = (ext_h + i) * in_w + ext_w;
                    let dst_row = &mut ch_uninit[dst_start..dst_start + width];
                    read_src_row(c, i as isize, 0, width, &mut |src_row| {
                        normalize_row(src_row, dst_row, max_val);
                    });
                }
                extend_strict_borders(ch_uninit, width, height, ext_w, ext_h);
            } else {
                for row_idx in 0..in_h {
                    let src_y = row_idx as isize - ext_h as isize;
                    let dst_start = row_idx * in_w;
                    let dst_row = &mut ch_uninit[dst_start..dst_start + in_w];
                    read_src_row(c, src_y, -(ext_w as isize), in_w, &mut |src_row| {
                        normalize_row(src_row, dst_row, max_val);
                    });
                }
            }
        }
    }
}

mod env {
    use core::marker::PhantomData;
    use core::mem::MaybeUninit;
    use core::ptr;

    use crate::aom_util::aom_thread::aom_get_worker_interface;
    use crate::av1::common::av1_rtcd::av1_cnn_convolve_no_maxpool_padding_valid;
    use crate::av1::encoder::types::*;
    use crate::types::AVxWorker;

    use super::{convolve_layer, safe, CONVOLVE_OPS};

    #[cold]
    #[inline(never)]
    fn fail(msg: &'static str) -> ! {
        panic!("{msg}");
    }

    #[inline(always)]
    fn check(cond: bool, msg: &'static str) {
        if !cond {
            fail(msg);
        }
    }

    #[inline(always)]
    fn checked_row_offset(row: isize, stride: i32, col: isize, len: usize) -> isize {
        let row_i64 = i64::try_from(row).unwrap_or_else(|_| fail("cnn row offset overflow"));
        let off = row_i64
            .checked_mul(i64::from(stride))
            .and_then(|v| v.checked_add(i64::try_from(col).ok()?))
            .unwrap_or_else(|| fail("cnn stride offset overflow"));
        let _ = off
            .checked_add(i64::try_from(len).unwrap_or_else(|_| fail("cnn row len overflow")))
            .unwrap_or_else(|| fail("cnn row end overflow"));
        isize::try_from(off).unwrap_or_else(|_| fail("cnn isize offset overflow"))
    }

    #[inline(always)]
    fn checked_plane_span(w: i32, h: i32, stride: i32) -> usize {
        if h <= 0 || w <= 0 {
            return 0;
        }
        check(stride >= 0, "cnn negative stride");
        let rows_m1 = (h as u64) - 1;
        let span = rows_m1
            .checked_mul(stride as u64)
            .and_then(|v| v.checked_add(w as u64))
            .unwrap_or_else(|| fail("cnn plane span overflow"));
        usize::try_from(span).unwrap_or_else(|_| fail("cnn plane span usize overflow"))
    }

    #[inline(always)]
    fn check_non_overlapping<T>(a: *const T, b: *const T, len: usize) {
        if len == 0 {
            return;
        }
        let bytes = len
            .checked_mul(core::mem::size_of::<T>())
            .unwrap_or_else(|| fail("cnn byte span overflow"));
        let (aa, ba) = (a.addr(), b.addr());
        let ae = aa
            .checked_add(bytes)
            .unwrap_or_else(|| fail("cnn ptr end overflow"));
        let be = ba
            .checked_add(bytes)
            .unwrap_or_else(|| fail("cnn ptr end overflow"));
        check(!(aa < be && ba < ae), "cnn overlapping output/add rows");
    }

    pub(super) enum RawCnn {
        Add(*mut *mut f32, *mut *const f32, i32, i32, i32, i32),
        Activate(*mut *mut f32, i32, i32, i32, i32, ACTIVATION),
        Batchnorm(
            *mut *mut f32,
            i32,
            i32,
            i32,
            i32,
            *const f32,
            *const f32,
            *const f32,
            *const f32,
        ),
        LayerValid(
            *mut *const f32,
            i32,
            i32,
            i32,
            *const CNN_LAYER_CONFIG,
            *mut *mut f32,
            i32,
            i32,
            i32,
            i32,
        ),
        LayerConvolve(
            *mut *const f32,
            i32,
            i32,
            i32,
            *const CNN_LAYER_CONFIG,
            *mut *mut f32,
            i32,
            i32,
            i32,
        ),
        LayerDeconvolve(
            *mut *const f32,
            i32,
            i32,
            i32,
            *const CNN_LAYER_CONFIG,
            *mut *mut f32,
            i32,
        ),
        Predict(
            *mut *const f32,
            i32,
            i32,
            i32,
            *const CNN_CONFIG,
            *const CNN_THREAD_DATA,
            *mut CNN_MULTI_OUT,
        ),
        PredictImgU8(
            *mut *mut u8,
            i32,
            i32,
            i32,
            *const CNN_CONFIG,
            *const CNN_THREAD_DATA,
            *mut CNN_MULTI_OUT,
        ),
        PredictImgU16(
            *mut *mut u16,
            i32,
            i32,
            i32,
            *const CNN_CONFIG,
            *const CNN_THREAD_DATA,
            i32,
            *mut CNN_MULTI_OUT,
        ),
    }

    enum LowOp<'b> {
        PtrConst(*mut *const f32, usize),
        PtrMut(*mut *mut f32, usize),
        PtrU8(*mut *mut u8, usize),
        PtrU16(*mut *mut u16, usize),
        SliceF32(*const f32, usize),
        SliceMutF32(*mut f32, usize, &'b mut dyn FnMut(&mut [f32])),
        SlicePairF32(
            *mut f32,
            *const f32,
            usize,
            &'b mut dyn FnMut(&mut [f32], &[f32]),
        ),
        SliceUninitF32(
            *mut MaybeUninit<f32>,
            usize,
            &'b mut dyn FnMut(&mut [MaybeUninit<f32>]),
        ),
        RowU8(*const u8, usize, &'b mut dyn FnMut(&[u8])),
        RowU16(*const u16, usize, &'b mut dyn FnMut(&[u16])),
        LayerCfg(*const CNN_LAYER_CONFIG),
        CnnCfg(*const CNN_CONFIG),
        ThreadData(*const CNN_THREAD_DATA),
        MultiOut(*mut CNN_MULTI_OUT),
        ReadI32(*const i32, usize),
        WriteF32(*mut f32, usize, f32),
        CopyF32(*const f32, *mut f32, usize),
        RtcdValid(
            *mut *const f32,
            i32,
            i32,
            i32,
            *const CNN_LAYER_CONFIG,
            *mut *mut f32,
            i32,
            i32,
            i32,
            i32,
        ),
        WorkerLaunch(*mut AVxWorker, usize, *mut CONVOLVE_OPS, bool),
        WorkerSync(*mut AVxWorker, usize),
    }

    enum LowRes<'b> {
        Unit,
        PtrConst(*const f32),
        PtrMut(*mut f32),
        PtrU8(*mut u8),
        PtrU16(*mut u16),
        SliceF32(&'b [f32]),
        LayerCfg(&'b CNN_LAYER_CONFIG),
        CnnCfg(&'b CNN_CONFIG),
        ThreadData(*mut AVxWorker, i32),
        MultiOut(i32, *mut *mut f32, *const i32, *const i32),
        I32(i32),
    }

    impl LowRes<'_> {
        #[inline(always)]
        fn u<T>(_: T) -> Self {
            Self::Unit
        }
    }

    pub(super) struct CnnEnv<'a> {
        raw: RawCnn,
        _marker: PhantomData<&'a ()>,
    }

    impl<'a> CnnEnv<'a> {
        // SAFETY: caller guarantees all raw pointers inside `raw` satisfy the
        // preconditions of the corresponding `av1_cnn_*` entry point for `'a`,
        // with disjoint readable input and writable output buffers matching the
        // configured dimensions, strides, and worker partition.
        #[inline(always)]
        pub(super) unsafe fn new(raw: RawCnn) -> Self {
            Self {
                raw,
                _marker: PhantomData,
            }
        }

        #[inline(always)]
        fn exec<'b>(&'b self, op: LowOp<'b>) -> LowRes<'b> {
            use core::slice::{from_raw_parts as rp, from_raw_parts_mut as rpm};
            use LowOp as O;
            use LowRes as R;
            // SAFETY: every caller inside `mod env` validates non-null pointers,
            // positive lengths (zero-len ops short-circuit before `exec`),
            // overflow-checked offsets/spans, channel/output bounds, and
            // non-overlapping spans before calling `exec`, relying on
            // `CnnEnv::new`'s contract for backing allocations.
            unsafe {
                match op {
                    O::PtrConst(p, i) => R::PtrConst(*p.add(i)),
                    O::PtrMut(p, i) => R::PtrMut(*p.add(i)),
                    O::PtrU8(p, i) => R::PtrU8(*p.add(i)),
                    O::PtrU16(p, i) => R::PtrU16(*p.add(i)),
                    O::SliceF32(p, n) => R::SliceF32(rp(p, n)),
                    O::SliceMutF32(p, n, f) => R::u(f(rpm(p, n))),
                    O::SlicePairF32(d, s, n, f) => R::u(f(rpm(d, n), rp(s, n))),
                    O::SliceUninitF32(p, n, f) => R::u(f(rpm(p, n))),
                    O::RowU8(p, n, f) => R::u(f(rp(p, n))),
                    O::RowU16(p, n, f) => R::u(f(rp(p, n))),
                    O::LayerCfg(p) => R::LayerCfg(&*p),
                    O::CnnCfg(p) => R::CnnCfg(&*p),
                    O::ThreadData(p) => R::ThreadData((*p).workers, (*p).num_workers),
                    O::MultiOut(p) => {
                        let m = &*p;
                        R::MultiOut(
                            m.num_outputs,
                            m.output_buffer,
                            m.output_channels,
                            m.output_strides,
                        )
                    }
                    O::ReadI32(p, i) => R::I32(*p.add(i)),
                    O::WriteF32(p, i, v) => R::u(p.add(i).write(v)),
                    O::CopyF32(s, d, n) => R::u(ptr::copy_nonoverlapping(s, d, n)),
                    O::RtcdValid(a, b, c, d, e, f, g, h, i, j) => {
                        let rv = av1_cnn_convolve_no_maxpool_padding_valid.unwrap();
                        R::u(rv(a, b, c, d, e, f, g, h, i, j))
                    }
                    O::WorkerLaunch(ws, th, op, last) => {
                        let (wi, w) = (&*aom_get_worker_interface(), ws.add(th));
                        (wi.reset).unwrap()(w);
                        (*w).hook = Some(convolve_layer);
                        ((*w).data1, (*w).data2) = (op.cast(), ptr::null_mut());
                        R::u(if last {
                            (wi.execute).unwrap()(w)
                        } else {
                            (wi.launch).unwrap()(w)
                        })
                    }
                    O::WorkerSync(ws, th) => {
                        R::u(((*aom_get_worker_interface()).sync).unwrap()(ws.add(th)))
                    }
                }
            }
        }

        #[inline(always)]
        fn slice_f32(&self, p: *const f32, len: usize) -> &[f32] {
            if len == 0 {
                return &[];
            }
            check(!p.is_null(), "cnn null f32 slice pointer");
            let LowRes::SliceF32(s) = self.exec(LowOp::SliceF32(p, len)) else {
                unreachable!()
            };
            s
        }

        #[inline(always)]
        fn ptr_const(&self, p: *mut *const f32, idx: usize) -> *const f32 {
            check(!p.is_null(), "cnn null input plane table");
            let LowRes::PtrConst(q) = self.exec(LowOp::PtrConst(p, idx)) else {
                unreachable!()
            };
            q
        }

        #[inline(always)]
        fn ptr_mut(&self, p: *mut *mut f32, idx: usize) -> *mut f32 {
            check(!p.is_null(), "cnn null output plane table");
            let LowRes::PtrMut(q) = self.exec(LowOp::PtrMut(p, idx)) else {
                unreachable!()
            };
            q
        }

        fn with_layer_slices_inner(
            &self,
            input: *mut *const f32,
            in_width: i32,
            in_height: i32,
            in_stride: i32,
            cfg: &CNN_LAYER_CONFIG,
            output: *mut *mut f32,
            out_stride: i32,
            f: impl FnOnce(
                &safe::LayerConvSpec<'_>,
                &[&[f32]],
                i32,
                i32,
                &mut dyn FnMut(usize, &mut dyn FnMut(&mut [MaybeUninit<f32>])),
            ),
        ) {
            check(
                cfg.in_channels >= 0
                    && cfg.in_channels <= 256
                    && cfg.out_channels >= 0
                    && cfg.out_channels <= 256
                    && cfg.filter_width >= 0
                    && cfg.filter_height >= 0
                    && in_stride >= 0
                    && out_stride >= 0,
                "cnn invalid layer dims",
            );
            let (in_ch, out_ch, w_len, _raw_out_span, out_w, out_h) =
                safe::layer_buffer_dims(in_width, in_height, cfg, out_stride);
            let in_span = checked_plane_span(in_width, in_height, in_stride);
            let out_span = checked_plane_span(out_w, out_h, out_stride);
            let mut storage: [&[f32]; 256] = [&[]; 256];
            for (k, slot) in storage.iter_mut().take(in_ch).enumerate() {
                if in_span > 0 {
                    *slot = self.slice_f32(self.ptr_const(input, k), in_span);
                }
            }
            let spec = safe::LayerConvSpec {
                in_width,
                in_height,
                in_stride: in_stride as usize,
                cfg,
                weights: self.slice_f32(cfg.weights, w_len),
                bias: self.slice_f32(cfg.bias, out_ch),
                out_stride,
            };
            let mut out_ch_cb = |ch: usize, cb: &mut dyn FnMut(&mut [MaybeUninit<f32>])| {
                check(ch < out_ch, "cnn output channel OOB");
                if out_span == 0 {
                    cb(&mut []);
                } else {
                    let p = self.ptr_mut(output, ch);
                    check(!p.is_null(), "cnn null output plane");
                    self.exec(LowOp::SliceUninitF32(
                        p.cast::<MaybeUninit<f32>>(),
                        out_span,
                        cb,
                    ));
                }
            };
            f(&spec, &storage[..in_ch], out_w, out_h, &mut out_ch_cb);
        }

        fn run_convolve_mt_inner(
            &self,
            input: *mut *const f32,
            in_width: i32,
            in_height: i32,
            in_stride: i32,
            layer_config: *const CNN_LAYER_CONFIG,
            thread_data: *const CNN_THREAD_DATA,
            output: *mut *mut f32,
            out_stride: i32,
        ) {
            check(!thread_data.is_null(), "cnn null thread_data");
            let LowRes::ThreadData(workers, nw) = self.exec(LowOp::ThreadData(thread_data)) else {
                unreachable!()
            };
            safe::assert_workers_non_null(!workers.is_null());
            let (mut ops, active) = safe::build_convolve_ops(
                input,
                in_width,
                in_height,
                in_stride,
                layer_config,
                output,
                out_stride,
                nw,
            );
            let ops_ptr = ops.as_mut_ptr();
            for th in 0..active {
                check(!workers.is_null(), "cnn null workers");
                self.exec(LowOp::WorkerLaunch(
                    workers,
                    th,
                    ops_ptr.wrapping_add(th),
                    th as i32 == nw - 1,
                ));
            }
            for th in 0..active {
                self.exec(LowOp::WorkerSync(workers, th));
            }
        }

        pub(super) fn run_add(&mut self) {
            let RawCnn::Add(output, add, channels, width, height, stride) = self.raw else {
                fail("cnn env variant mismatch");
            };
            if channels <= 0 || width <= 0 || height <= 0 {
                return;
            }
            check(stride >= 0, "cnn add negative stride");
            let w = width as usize;
            let ch_n = channels as usize;
            safe::cnn_add_planes(channels, width, height, |c, i, f| {
                check(c < ch_n, "cnn add channel OOB");
                let off = checked_row_offset(i as isize, stride, 0, w);
                let dp = self.ptr_mut(output, c);
                let sp = self.ptr_const(add, c);
                check(!dp.is_null() && !sp.is_null(), "cnn add null plane");
                let (dr, sr) = (dp.wrapping_offset(off), sp.wrapping_offset(off));
                check_non_overlapping(dr.cast_const(), sr, w);
                let mut cb = f;
                self.exec(LowOp::SlicePairF32(dr, sr, w, &mut cb));
            });
        }

        pub(super) fn run_activate(&mut self) {
            let RawCnn::Activate(output, channels, width, height, stride, act) = self.raw else {
                fail("cnn env variant mismatch");
            };
            if channels <= 0 || width <= 0 || height <= 0 {
                safe::cnn_activate_planes(channels, width, height, act, |_, _, _| {});
                return;
            }
            check(stride >= 0, "cnn activate negative stride");
            let w = width as usize;
            let ch_n = channels as usize;
            safe::cnn_activate_planes(channels, width, height, act, |c, i, f| {
                check(c < ch_n, "cnn activate channel OOB");
                let off = checked_row_offset(i as isize, stride, 0, w);
                let dp = self.ptr_mut(output, c);
                check(!dp.is_null(), "cnn activate null plane");
                let mut cb = f;
                self.exec(LowOp::SliceMutF32(dp.wrapping_offset(off), w, &mut cb));
            });
        }

        pub(super) fn run_batchnorm(&mut self) {
            let RawCnn::Batchnorm(image, channels, width, height, stride, gamma, beta, mean, std) =
                self.raw
            else {
                fail("cnn env variant mismatch");
            };
            safe::assert_batchnorm_non_null(!gamma.is_null() && !beta.is_null() && !std.is_null());
            if channels <= 0 || width <= 0 || height <= 0 {
                return;
            }
            check(stride >= 0, "cnn batchnorm negative stride");
            let (ch, w) = (channels as usize, width as usize);
            safe::cnn_batchnorm_planes(
                channels,
                width,
                height,
                self.slice_f32(gamma, ch),
                self.slice_f32(beta, ch),
                self.slice_f32(mean, ch),
                self.slice_f32(std, ch),
                |c, row, f| {
                    check(c < ch, "cnn batchnorm channel OOB");
                    let off = checked_row_offset(row as isize, stride, 0, w);
                    let dp = self.ptr_mut(image, c);
                    check(!dp.is_null(), "cnn batchnorm null plane");
                    let mut cb = f;
                    self.exec(LowOp::SliceMutF32(dp.wrapping_offset(off), w, &mut cb));
                },
            );
        }

        pub(super) fn run_layer_valid(&mut self) {
            let RawCnn::LayerValid(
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
            ) = self.raw
            else {
                fail("cnn env variant mismatch");
            };
            check(!layer_config.is_null(), "cnn null layer_config");
            let LowRes::LayerCfg(cfg) = self.exec(LowOp::LayerCfg(layer_config)) else {
                unreachable!()
            };
            safe::assert_valid_padding_layer(cfg);
            check(
                cstep >= 0 && channel_step > 0 && start_idx >= 0,
                "cnn valid bad step",
            );
            self.with_layer_slices_inner(
                input,
                in_width,
                in_height,
                in_stride,
                cfg,
                output,
                out_stride,
                |spec, inp, _, _, cb| {
                    safe::convolve_no_maxpool_padding_valid_dispatch(
                        spec,
                        inp,
                        start_idx,
                        cstep as usize,
                        channel_step,
                        cb,
                    );
                },
            );
        }

        pub(super) fn run_convolve(&mut self) {
            let RawCnn::LayerConvolve(
                input,
                in_width,
                in_height,
                in_stride,
                layer_config,
                output,
                out_stride,
                start_idx,
                step,
            ) = self.raw
            else {
                fail("cnn env variant mismatch");
            };
            check(!layer_config.is_null(), "cnn null layer_config");
            let LowRes::LayerCfg(cfg) = self.exec(LowOp::LayerCfg(layer_config)) else {
                unreachable!()
            };
            match safe::classify_convolve(cfg, step) {
                safe::ConvolveMode::NoMaxpoolValidRtcd {
                    cstep,
                    channel_step,
                } => {
                    self.exec(LowOp::RtcdValid(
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
                    ));
                }
                safe::ConvolveMode::InvalidPadding => {}
                mode => {
                    let out_ch = cfg.out_channels.max(0) as usize;
                    let (ow, oh) = safe::find_cnn_layer_output_size(in_width, in_height, cfg);
                    let out_span = checked_plane_span(ow, oh, out_stride);
                    self.with_layer_slices_inner(
                        input,
                        in_width,
                        in_height,
                        in_stride,
                        cfg,
                        output,
                        out_stride,
                        |spec, inp, _, _, cb| {
                            safe::convolve_sliced_dispatch(
                                mode,
                                spec,
                                inp,
                                start_idx,
                                step,
                                cb,
                                |ch, idx, v| {
                                    check(ch < out_ch && idx < out_span, "cnn convolve write OOB");
                                    let p = self.ptr_mut(output, ch);
                                    check(!p.is_null(), "cnn convolve null output plane");
                                    self.exec(LowOp::WriteF32(p, idx, v));
                                },
                            );
                        },
                    );
                }
            }
        }

        pub(super) fn run_deconvolve(&mut self) {
            let RawCnn::LayerDeconvolve(
                input,
                in_width,
                in_height,
                in_stride,
                layer_config,
                output,
                out_stride,
            ) = self.raw
            else {
                fail("cnn env variant mismatch");
            };
            check(!layer_config.is_null(), "cnn null layer_config");
            let LowRes::LayerCfg(cfg) = self.exec(LowOp::LayerCfg(layer_config)) else {
                unreachable!()
            };
            if safe::validate_deconvolve_layer(cfg) {
                self.with_layer_slices_inner(
                    input,
                    in_width,
                    in_height,
                    in_stride,
                    cfg,
                    output,
                    out_stride,
                    |spec, inp, ow, oh, cb| {
                        safe::deconvolve_dispatch(spec, inp, ow, oh, cb);
                    },
                );
            }
        }

        fn run_predict_inner(
            &self,
            input: *mut *const f32,
            in_width: i32,
            in_height: i32,
            in_stride: i32,
            cnn_config: *const CNN_CONFIG,
            thread_data: *const CNN_THREAD_DATA,
            output_struct: *mut CNN_MULTI_OUT,
        ) -> bool {
            check(
                !cnn_config.is_null() && !thread_data.is_null() && !output_struct.is_null(),
                "cnn predict null arg",
            );
            let LowRes::CnnCfg(cfg) = self.exec(LowOp::CnnCfg(cnn_config)) else {
                unreachable!()
            };
            let LowRes::ThreadData(_, num_workers) = self.exec(LowOp::ThreadData(thread_data))
            else {
                unreachable!()
            };
            let LowRes::MultiOut(num_outputs, out_buf, out_chs, out_strides) =
                self.exec(LowOp::MultiOut(output_struct))
            else {
                unreachable!()
            };
            check(
                (0..=4).contains(&num_outputs)
                    && cfg.num_layers >= 0
                    && (cfg.num_layers as usize) <= cfg.layer_config.len(),
                "cnn predict invalid config",
            );
            let in_ch0 = cfg.layer_config[0].in_channels;
            check(
                (0..=256).contains(&in_ch0),
                "cnn predict invalid in_channels",
            );
            let in_ch0 = in_ch0 as usize;
            let in_span = checked_plane_span(in_width, in_height, in_stride);
            let mut in_planes: [&[f32]; 256] = [&[]; 256];
            for (c, slot) in in_planes.iter_mut().take(in_ch0).enumerate() {
                if in_span > 0 {
                    *slot = self.slice_f32(self.ptr_const(input, c), in_span);
                }
            }
            let mut out_ptrs = [ptr::null_mut::<*mut f32>(); 4];
            let mut out_ch_counts = [0usize; 4];
            let mut out_stride_vals = [0i32; 4];
            if num_outputs > 0 {
                check(
                    !out_buf.is_null() && !out_chs.is_null() && !out_strides.is_null(),
                    "cnn predict null output arrays",
                );
                out_ptrs[0] = out_buf;
                for i in 0..(num_outputs as usize) {
                    let LowRes::I32(ch) = self.exec(LowOp::ReadI32(out_chs, i)) else {
                        unreachable!()
                    };
                    let LowRes::I32(st) = self.exec(LowOp::ReadI32(out_strides, i)) else {
                        unreachable!()
                    };
                    check(ch >= 0 && st >= 0, "cnn predict negative out ch/stride");
                    out_ch_counts[i] = ch as usize;
                    out_stride_vals[i] = st;
                    if i > 0 {
                        out_ptrs[i] = out_ptrs[i - 1].wrapping_add(out_ch_counts[i - 1]);
                    }
                }
            }
            safe::cnn_predict_core(
                cfg,
                &in_planes[..in_ch0],
                in_width,
                in_height,
                in_stride,
                num_workers,
                |l| {
                    let lc = &cfg.layer_config[l];
                    check(
                        lc.out_channels >= 0 && lc.in_channels >= 0,
                        "cnn predict negative channels",
                    );
                    let (oc, wl, bn) = (
                        lc.out_channels as usize,
                        safe::layer_weight_len(lc),
                        &lc.bn_params,
                    );
                    safe::LayerWeights {
                        weights: self.slice_f32(lc.weights, wl),
                        bias: self.slice_f32(lc.bias, oc),
                        bn: (!bn.bn_gamma.is_null()).then(|| {
                            safe::assert_batchnorm_non_null(
                                !bn.bn_beta.is_null() && !bn.bn_std.is_null(),
                            );
                            (
                                self.slice_f32(bn.bn_gamma, oc),
                                self.slice_f32(bn.bn_beta, oc),
                                self.slice_f32(bn.bn_mean, oc),
                                self.slice_f32(bn.bn_std, oc),
                            )
                        }),
                    }
                },
                |l, ip, op, iw, ih, ow, mt| {
                    let lc = &cfg.layer_config[l];
                    if mt {
                        self.run_convolve_mt_inner(
                            ip.as_mut_ptr(),
                            iw,
                            ih,
                            iw,
                            lc,
                            thread_data,
                            op.as_mut_ptr(),
                            ow,
                        );
                    } else {
                        self.exec(LowOp::RtcdValid(
                            ip.as_mut_ptr(),
                            iw,
                            ih,
                            iw,
                            lc,
                            op.as_mut_ptr(),
                            ow,
                            0,
                            lc.in_channels * lc.out_channels,
                            1,
                        ));
                    }
                },
                |oi, c, r, row| {
                    check(
                        oi < num_outputs as usize && c < out_ch_counts[oi],
                        "cnn predict output OOB",
                    );
                    let dst_base = self.ptr_mut(out_ptrs[oi], c);
                    check(!dst_base.is_null(), "cnn predict null output plane");
                    let off = checked_row_offset(r as isize, out_stride_vals[oi], 0, row.len());
                    self.exec(LowOp::CopyF32(
                        row.as_ptr(),
                        dst_base.wrapping_offset(off),
                        row.len(),
                    ));
                },
            )
        }

        pub(super) fn run_predict(&mut self) -> bool {
            let RawCnn::Predict(
                input,
                in_width,
                in_height,
                in_stride,
                cnn_config,
                thread_data,
                output_struct,
            ) = self.raw
            else {
                fail("cnn env variant mismatch");
            };
            self.run_predict_inner(
                input,
                in_width,
                in_height,
                in_stride,
                cnn_config,
                thread_data,
                output_struct,
            )
        }

        pub(super) fn run_predict_img(&mut self) -> bool {
            match self.raw {
                RawCnn::PredictImgU8(
                    dgd,
                    width,
                    height,
                    stride,
                    cnn_config,
                    thread_data,
                    output,
                ) => {
                    check(!cnn_config.is_null() && !dgd.is_null(), "cnn img null arg");
                    let LowRes::CnnCfg(cfg) = self.exec(LowOp::CnnCfg(cnn_config)) else {
                        unreachable!()
                    };
                    let ich = cfg.layer_config[0].in_channels;
                    check(
                        (0..=256).contains(&ich) && stride >= 0,
                        "cnn img invalid dims",
                    );
                    safe::predict_img_multi_out_core(
                        cfg,
                        width,
                        height,
                        255.0f32,
                        |c, y, xo, len, f| {
                            if len == 0 {
                                f(&[]);
                                return;
                            }
                            check(c < ich as usize, "cnn img channel OOB");
                            let LowRes::PtrU8(base) = self.exec(LowOp::PtrU8(dgd, c)) else {
                                unreachable!()
                            };
                            check(!base.is_null(), "cnn img null plane");
                            let off = checked_row_offset(y, stride, xo, len);
                            self.exec(LowOp::RowU8(base.wrapping_offset(off), len, f));
                        },
                        |inp, iw, ih| {
                            self.run_predict_inner(
                                inp.as_mut_ptr(),
                                iw,
                                ih,
                                iw,
                                cnn_config,
                                thread_data,
                                output,
                            )
                        },
                    )
                }
                RawCnn::PredictImgU16(
                    dgd,
                    width,
                    height,
                    stride,
                    cnn_config,
                    thread_data,
                    bit_depth,
                    output,
                ) => {
                    check(
                        !cnn_config.is_null() && !dgd.is_null() && (1..=16).contains(&bit_depth),
                        "cnn img hbd invalid arg",
                    );
                    let LowRes::CnnCfg(cfg) = self.exec(LowOp::CnnCfg(cnn_config)) else {
                        unreachable!()
                    };
                    let ich = cfg.layer_config[0].in_channels;
                    check(
                        (0..=256).contains(&ich) && stride >= 0,
                        "cnn img hbd invalid dims",
                    );
                    safe::predict_img_multi_out_core(
                        cfg,
                        width,
                        height,
                        ((1u32 << bit_depth) - 1) as f32,
                        |c, y, xo, len, f| {
                            if len == 0 {
                                f(&[]);
                                return;
                            }
                            check(c < ich as usize, "cnn img hbd channel OOB");
                            let LowRes::PtrU16(base) = self.exec(LowOp::PtrU16(dgd, c)) else {
                                unreachable!()
                            };
                            check(!base.is_null(), "cnn img hbd null plane");
                            let off = checked_row_offset(y, stride, xo, len);
                            self.exec(LowOp::RowU16(base.wrapping_offset(off), len, f));
                        },
                        |inp, iw, ih| {
                            self.run_predict_inner(
                                inp.as_mut_ptr(),
                                iw,
                                ih,
                                iw,
                                cnn_config,
                                thread_data,
                                output,
                            )
                        },
                    )
                }
                _ => fail("cnn env variant mismatch"),
            }
        }
    }
}

// SAFETY: caller guarantees `layer_config` is valid and `out_width`/`out_height`
// are valid for writes.
pub unsafe extern "C-unwind" fn av1_find_cnn_layer_output_size(
    iw: i32,
    ih: i32,
    lc: *const CNN_LAYER_CONFIG,
    ow: *mut i32,
    oh: *mut i32,
) {
    let (w, h) = safe::find_cnn_layer_output_size(iw, ih, &*lc);
    (ow.write(w), oh.write(h));
}

// SAFETY: caller guarantees `cnn_config` is valid and `out_width`/`out_height`/
// `out_channels` have space for every `output_num` declared in `cnn_config`.
pub unsafe extern "C-unwind" fn av1_find_cnn_output_size(
    iw: i32,
    ih: i32,
    cfg: *const CNN_CONFIG,
    ow: *mut i32,
    oh: *mut i32,
    oc: *mut i32,
) {
    safe::find_cnn_output_size(iw, ih, &*cfg, |i, w, h, c| {
        (ow.add(i).write(w), oh.add(i).write(h), oc.add(i).write(c));
    });
}

// SAFETY: caller guarantees `output` and `add` each point to `channels` plane
// pointers covering `height` rows of `width` floats at `stride`, and `output`
// does not alias `add`.
pub unsafe extern "C-unwind" fn av1_cnn_add_c(
    o: *mut *mut f32,
    c: i32,
    w: i32,
    h: i32,
    s: i32,
    a: *mut *const f32,
) {
    env::CnnEnv::new(env::RawCnn::Add(o, a, c, w, h, s)).run_add();
}

// SAFETY: caller guarantees `output` points to `channels` plane pointers each
// covering `height` rows of `width` initialized writable floats at `stride`.
pub unsafe extern "C-unwind" fn av1_cnn_activate_c(
    o: *mut *mut f32,
    c: i32,
    w: i32,
    h: i32,
    s: i32,
    a: ACTIVATION,
) {
    env::CnnEnv::new(env::RawCnn::Activate(o, c, w, h, s, a)).run_activate();
}

// SAFETY: caller guarantees `layer_config` is valid with `PADDING_VALID`,
// `input` points to `in_channels` readable planes, `output` points to
// `out_channels` writable (possibly uninitialized) planes whose channels
// `start_idx, start_idx + channel_step, ...` are exclusively owned by this thread.
pub unsafe extern "C-unwind" fn av1_cnn_convolve_no_maxpool_padding_valid_c(
    i: *mut *const f32,
    w: i32,
    h: i32,
    s: i32,
    lc: *const CNN_LAYER_CONFIG,
    o: *mut *mut f32,
    os: i32,
    si: i32,
    cs: i32,
    chs: i32,
) {
    env::CnnEnv::new(env::RawCnn::LayerValid(i, w, h, s, lc, o, os, si, cs, chs)).run_layer_valid();
}

// SAFETY: worker callback invoked by `run_convolve_mt_inner` with `arg1` pointing
// to a valid `CONVOLVE_OPS` entry whose slice of `output` does not overlap any
// sibling worker.
unsafe extern "C-unwind" fn convolve_layer(
    arg1: *mut core::ffi::c_void,
    _arg2: *mut core::ffi::c_void,
) -> i32 {
    let o = &*(arg1 as *const CONVOLVE_OPS);
    env::CnnEnv::new(env::RawCnn::LayerConvolve(
        o.input,
        o.in_width,
        o.in_height,
        o.in_stride,
        o.layer_config,
        o.output,
        o.out_stride,
        o.start_idx,
        o.th_step,
    ))
    .run_convolve();
    1
}

// SAFETY: caller guarantees `gamma`, `beta`, `mean`, `std` each point to
// `channels` readable floats and `image` points to `channels` writable planes
// covering `height` rows of `width` floats at `stride`.
pub unsafe extern "C-unwind" fn av1_cnn_batchnorm_c(
    img: *mut *mut f32,
    c: i32,
    w: i32,
    h: i32,
    s: i32,
    g: *const f32,
    b: *const f32,
    m: *const f32,
    sd: *const f32,
) {
    env::CnnEnv::new(env::RawCnn::Batchnorm(img, c, w, h, s, g, b, m, sd)).run_batchnorm();
}

// SAFETY: caller guarantees `layer_config` is valid with `deconvolve != 0`,
// `input` points to `in_channels` readable planes, and `output` points to
// `out_channels` writable (possibly uninitialized) planes at `out_stride`.
pub unsafe extern "C-unwind" fn av1_cnn_deconvolve_c(
    i: *mut *const f32,
    w: i32,
    h: i32,
    s: i32,
    lc: *const CNN_LAYER_CONFIG,
    o: *mut *mut f32,
    os: i32,
) {
    env::CnnEnv::new(env::RawCnn::LayerDeconvolve(i, w, h, s, lc, o, os)).run_deconvolve();
}

// SAFETY: caller guarantees `input`, `cnn_config`, `thread_data`, and
// `output_struct` are valid and cover the configured layer dimensions.
pub unsafe extern "C-unwind" fn av1_cnn_predict_c(
    i: *mut *const f32,
    w: i32,
    h: i32,
    s: i32,
    cfg: *const CNN_CONFIG,
    td: *const CNN_THREAD_DATA,
    out: *mut CNN_MULTI_OUT,
) -> bool {
    env::CnnEnv::new(env::RawCnn::Predict(i, w, h, s, cfg, td, out)).run_predict()
}

// SAFETY: caller guarantees `dgd`, `cnn_config`, `thread_data`, and `output`
// point to valid 8-bit image planes covering `height x width` (plus extension
// borders when `strict_bounds == 0`) at `stride`.
pub unsafe extern "C-unwind" fn av1_cnn_predict_img_multi_out(
    dgd: *mut *mut u8,
    w: i32,
    h: i32,
    s: i32,
    cfg: *const CNN_CONFIG,
    td: *const CNN_THREAD_DATA,
    out: *mut CNN_MULTI_OUT,
) -> bool {
    env::CnnEnv::new(env::RawCnn::PredictImgU8(dgd, w, h, s, cfg, td, out)).run_predict_img()
}

// SAFETY: caller guarantees `dgd`, `cnn_config`, `thread_data`, and `output`
// point to valid HBD image planes covering `height x width` (plus extension
// borders when `strict_bounds == 0`) at `stride`.
pub unsafe extern "C-unwind" fn av1_cnn_predict_img_multi_out_highbd(
    dgd: *mut *mut u16,
    w: i32,
    h: i32,
    s: i32,
    cfg: *const CNN_CONFIG,
    td: *const CNN_THREAD_DATA,
    bd: i32,
    out: *mut CNN_MULTI_OUT,
) -> bool {
    env::CnnEnv::new(env::RawCnn::PredictImgU16(dgd, w, h, s, cfg, td, bd, out)).run_predict_img()
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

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

    #[test]
    #[should_panic(expected = "cnn overlapping output/add rows")]
    fn cnn_env_add_rejects_overlapping_planes() {
        let mut buf = [1.0f32; 4];
        let mut out_p = [buf.as_mut_ptr()];
        let mut add_p = [buf.as_ptr()];
        // SAFETY: tests Rule A overlap rejection before any mutable/shared slice creation.
        let mut e = unsafe {
            env::CnnEnv::new(env::RawCnn::Add(
                out_p.as_mut_ptr(),
                add_p.as_mut_ptr(),
                1,
                2,
                2,
                2,
            ))
        };
        e.run_add();
    }

    #[test]
    #[should_panic(expected = "cnn add negative stride")]
    fn cnn_env_add_rejects_negative_stride() {
        let mut out_b = [0.0f32; 4];
        let add_b = [1.0f32; 4];
        let mut out_p = [out_b.as_mut_ptr()];
        let mut add_p = [add_b.as_ptr()];
        // SAFETY: tests Rule A negative-stride rejection before entering `unsafe`.
        let mut e = unsafe {
            env::CnnEnv::new(env::RawCnn::Add(
                out_p.as_mut_ptr(),
                add_p.as_mut_ptr(),
                1,
                2,
                2,
                -1,
            ))
        };
        e.run_add();
    }

    #[test]
    #[should_panic(expected = "cnn null layer_config")]
    fn cnn_env_deconvolve_rejects_null_config() {
        // SAFETY: tests Rule A null-config rejection before dereferencing `layer_config`.
        let mut e = unsafe {
            env::CnnEnv::new(env::RawCnn::LayerDeconvolve(
                core::ptr::null_mut(),
                2,
                2,
                2,
                core::ptr::null(),
                core::ptr::null_mut(),
                2,
            ))
        };
        e.run_deconvolve();
    }

    #[test]
    #[should_panic(expected = "cnn env variant mismatch")]
    fn cnn_env_rejects_variant_mismatch() {
        // SAFETY: tests Rule A variant-mismatch rejection before entering `unsafe`.
        let mut e = unsafe {
            env::CnnEnv::new(env::RawCnn::Activate(
                core::ptr::null_mut(),
                0,
                0,
                0,
                0,
                NONE as ACTIVATION,
            ))
        };
        e.run_add();
    }

    #[test]
    #[should_panic(expected = "cnn img hbd invalid arg")]
    fn cnn_env_predict_img_hbd_rejects_bad_bit_depth() {
        let cfg: CNN_CONFIG = unsafe { MaybeUninit::zeroed().assume_init() };
        let mut row = [0u16; 4];
        let mut dgd = [row.as_mut_ptr()];
        // SAFETY: tests Rule A bit-depth guard before shift or dereference.
        let mut e = unsafe {
            env::CnnEnv::new(env::RawCnn::PredictImgU16(
                dgd.as_mut_ptr(),
                2,
                2,
                2,
                &raw const cfg,
                core::ptr::null(),
                33,
                core::ptr::null_mut(),
            ))
        };
        let _ = e.run_predict_img();
    }
}
