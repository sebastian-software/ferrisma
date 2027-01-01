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

    /// Calls `on_output` with the index, width, height and channels of each
    /// output. `av1_find_cnn_output_size` of the original ignores that a
    /// `BRANCH_COMBINED` copy gives the other branches the size of its layer;
    /// `combined` states whether to follow these copies, as the prediction does.
    pub(super) fn find_cnn_output_size(
        in_width: i32,
        in_height: i32,
        cnn_config: &CNN_CONFIG,
        combined: bool,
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
            let copy = layer_config.branch_copy_type as i32;
            if copy == BRANCH_OUTPUT as i32 || combined && copy == BRANCH_COMBINED as i32 {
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

    #[derive(Clone, Copy)]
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
        mut write_columns: impl FnMut(usize, usize, usize, &mut dyn FnMut(usize) -> f32),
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
                // The original lets every worker write all channels, with the
                // same values. Each writes its own ones here.
                for ch in (start_idx as usize..out_ch).step_by(channel_step as usize) {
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
                    let in_w_step = (cfg.skip_width * step) as usize;
                    let n = ((in_width - start_w).max(0) as usize).div_ceil(in_w_step);
                    for ch in 0..out_ch {
                        let (mut h, mut u) = (start_h, 0usize);
                        while n > 0 && h < in_height {
                            let in_0 = (h as usize) * in_stride + start_w as usize;
                            write_columns(ch, u, n, &mut |k| {
                                convolve_element_wise_pixel(
                                    inputs,
                                    weights,
                                    bias[ch],
                                    out_ch,
                                    ch,
                                    in_0 + k * in_w_step,
                                )
                            });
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

    /// Floats behind the last plane of a tensor. The AVX2 kernel for 5x5 filters
    /// loads up to this many past a row, and ignores them.
    pub(super) const TENSOR_TAIL: usize = 2;

    /// `channels` contiguous planes, followed by `TENSOR_TAIL` floats. A width
    /// or height below one stands for empty planes, as in the original.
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

        /// Width and height of a plane in floats.
        #[inline]
        fn dims(&self) -> (usize, usize) {
            (self.width.max(0) as usize, self.height.max(0) as usize)
        }

        #[inline]
        fn plane_len(&self) -> usize {
            let (w, h) = self.dims();
            w * h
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
            let need = (channels as usize) * (width.max(0) as usize) * (height.max(0) as usize)
                + TENSOR_TAIL;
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
            let (w, h) = self.dims();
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
            let plane_len = self.plane_len();
            let ch = copy_channels as usize;
            let off = dst_offset as usize;
            self.data[off * plane_len..(off + ch) * plane_len]
                .copy_from_slice(&src.data[..ch * plane_len]);
        }

        fn concat_from(&mut self, src: &Self) -> bool {
            let dst_ch = self.channels;
            let new_ch = dst_ch + src.channels;
            let need = (new_ch as usize) * self.plane_len() + TENSOR_TAIL;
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
            let plane_len = self.plane_len();
            for ch in 0..(self.channels as usize) {
                let slice = &mut self.data[ch * plane_len..(ch + 1) * plane_len];
                cnn_batchnorm_row(slice, gamma[ch], beta[ch], mean[ch], std[ch]);
            }
        }
    }

    /// Contiguous planes of a layer that a kernel or the workers convolve.
    /// `TENSOR_TAIL` floats follow the planes of `input`.
    pub(super) struct ExtConv<'a> {
        pub(super) input: &'a [f32],
        pub(super) in_width: i32,
        pub(super) in_height: i32,
        pub(super) output: &'a mut [f32],
        pub(super) mt: bool,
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
        mut run_external_conv: impl FnMut(usize, ExtConv<'_>),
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

            let in_plane_len = t1[b_idx].plane_len();
            let in_ch = t1[b_idx].channels as usize;
            let out_plane_len = t2[b_idx].plane_len();
            let lw = get_layer(layer);

            let mut call_ext = |mt: bool| {
                // An input smaller than its filter has no output to write.
                if out_plane_len == 0 || lc.out_channels == 0 {
                    return;
                }
                let (input, output) = (&t1[b_idx], &mut t2[b_idx]);
                run_external_conv(
                    layer,
                    ExtConv {
                        input: &input.data,
                        in_width: input.width,
                        in_height: input.height,
                        output: &mut output.data,
                        mt,
                    },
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
                        in_stride: t1[b_idx].dims().0,
                        cfg: lc,
                        weights: lw.weights,
                        bias: lw.bias,
                        out_stride: o_width.max(0),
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
                            in_stride: t1[b_idx].dims().0,
                            cfg: lc,
                            weights: lw.weights,
                            bias: lw.bias,
                            out_stride: o_width.max(0),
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
                            |_, _, _, _| unreachable!(),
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
                let (w, h) = t.dims();
                let pl = w * h;
                for c in 0..(t.channels as usize) {
                    for r in 0..if w == 0 { 0 } else { h } {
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

    /// One operation per worker. The step is the number of workers that run, so
    /// that they cover every channel and column together.
    pub(super) fn build_convolve_ops(
        template: &CONVOLVE_OPS,
        num_workers: i32,
    ) -> ([CONVOLVE_OPS; 32], usize) {
        let active = num_workers.clamp(0, 32) as usize;
        let ops = core::array::from_fn(|th| CONVOLVE_OPS {
            start_idx: th as i32,
            th_step: active as i32,
            ..*template
        });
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
        run_predict: impl FnOnce(&[&[f32]], i32, i32) -> bool,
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
        let mut planes: [&[f32]; 256] = [&[]; 256];
        for (slot, plane) in planes.iter_mut().zip(buf.chunks_exact(pl)).take(ich) {
            *slot = plane;
        }
        run_predict(&planes[..ich], iw, ih)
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
    use core::cell::Cell;
    use core::marker::PhantomData;
    use core::mem::MaybeUninit;
    use core::ptr;
    use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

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

    /// Number of floats behind a layer's `weights` pointer.
    #[inline(always)]
    fn checked_weight_len(lc: &CNN_LAYER_CONFIG) -> usize {
        [
            lc.filter_height,
            lc.filter_width,
            lc.in_channels,
            lc.out_channels,
        ]
        .into_iter()
        .try_fold(1usize, |n, d| n.checked_mul(usize::try_from(d).ok()?))
        .unwrap_or_else(|| fail("cnn invalid layer dims"))
    }

    #[derive(Clone, Copy)]
    pub(super) struct PredictArgs {
        pub(super) in_width: i32,
        pub(super) in_height: i32,
        pub(super) in_stride: i32,
        pub(super) cnn_config: *const CNN_CONFIG,
        pub(super) thread_data: *const CNN_THREAD_DATA,
        pub(super) output: *mut CNN_MULTI_OUT,
    }

    #[derive(Clone, Copy)]
    pub(super) enum RawCnn {
        Add(*mut *mut f32, *mut *const f32, i32, i32, i32, i32),
        Activate(*mut *mut f32, i32, i32, i32, i32, ACTIVATION),
        /// Planes, channels, width, height, stride, `[gamma, beta, mean, std]`.
        Batchnorm(*mut *mut f32, i32, i32, i32, i32, [*const f32; 4]),
        /// Layer arguments (`th_step` is the channel step) and `cstep`.
        LayerValid(CONVOLVE_OPS, i32),
        LayerConvolve(CONVOLVE_OPS),
        LayerDeconvolve(CONVOLVE_OPS),
        Predict(*mut *const f32, PredictArgs),
        PredictImgU8(*mut *mut u8, PredictArgs),
        PredictImgU16(*mut *mut u16, PredictArgs, i32),
    }

    /// How safe code may touch an output plane.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Use {
        /// Nothing may be written.
        No,
        /// Initialized rows, updated in place.
        Rows,
        /// Whole, possibly uninitialized planes of the owned channels.
        Planes,
        /// Every `step`-th column of possibly uninitialized planes.
        Columns,
        /// Only `CnnEnv::exec_kernel`, on the owned channels.
        Kernel,
        /// Rows that are only written.
        Copy,
    }

    /// An output plane table with the geometry `CnnEnv::new` vouches for.
    #[derive(Clone, Copy)]
    struct Out {
        tab: *mut *mut f32,
        ch: usize,
        w: usize,
        h: usize,
        stride: usize,
        start: usize,
        step: usize,
        how: Use,
    }

    impl Out {
        const NONE: Self = Self {
            tab: ptr::null_mut(),
            ch: 0,
            w: 0,
            h: 0,
            stride: 0,
            start: 0,
            step: 1,
            how: Use::No,
        };

        /// Geometry only: `CnnEnv::new` adds the pointer. An empty geometry
        /// has no channels and admits no operation.
        #[inline(always)]
        fn geometry(ch: i32, w: i32, h: i32, stride: i32, how: Use) -> Self {
            if ch <= 0 || w <= 0 || h <= 0 {
                return Self::NONE;
            }
            check(stride >= 0, "cnn negative stride");
            Self {
                ch: ch as usize,
                w: w as usize,
                h: h as usize,
                stride: stride as usize,
                how,
                ..Self::NONE
            }
        }

        /// Validates `len` elements from column `x` of row `y` in channel `c`
        /// and returns the offset of the first one.
        #[inline(always)]
        fn at(&self, how: Use, c: usize, y: usize, x: usize, len: usize) -> usize {
            check(self.how == how, "cnn output op mismatch");
            check(c < self.ch, "cnn output channel OOB");
            check(
                y < self.h && x <= self.w && len <= self.w - x,
                "cnn output row OOB",
            );
            y.checked_mul(self.stride)
                .and_then(|v| v.checked_add(x))
                .unwrap_or_else(|| fail("cnn output offset overflow"))
        }

        /// Validates a whole owned plane and returns its length.
        #[inline(always)]
        fn plane(&self, c: usize) -> usize {
            check(self.how == Use::Planes, "cnn output op mismatch");
            check(c < self.ch, "cnn output channel OOB");
            check(
                c >= self.start && (c - self.start) % self.step == 0,
                "cnn output channel of another worker",
            );
            (self.h - 1)
                .checked_mul(self.stride)
                .and_then(|v| v.checked_add(self.w))
                .unwrap_or_else(|| fail("cnn plane span overflow"))
        }

        /// Validates `n` elements of the worker's columns in row `y`.
        #[inline(always)]
        fn columns(&self, c: usize, y: usize, n: usize) -> usize {
            let last = n
                .checked_sub(1)
                .and_then(|k| k.checked_mul(self.step))
                .and_then(|v| v.checked_add(self.start))
                .unwrap_or_else(|| fail("cnn output column overflow"));
            check(last < self.w, "cnn output column OOB");
            self.at(Use::Columns, c, y, self.start, 1)
        }
    }

    /// A parameter array of a layer.
    #[derive(Clone, Copy)]
    enum Param {
        Weights,
        Bias,
        /// `gamma`, `beta`, `mean`, `std`.
        Bn(usize),
    }

    /// What `CnnEnv::new` derives from a single layer.
    struct LayerGeometry {
        mode: Option<safe::ConvolveMode>,
        in_ch: usize,
        in_span: usize,
        out: Out,
    }

    fn layer_geometry(raw: &RawCnn, o: &CONVOLVE_OPS, lc: &CNN_LAYER_CONFIG) -> LayerGeometry {
        check(
            (0..=256).contains(&lc.in_channels)
                && (0..=256).contains(&lc.out_channels)
                && lc.filter_width >= 0
                && lc.filter_height >= 0
                && o.in_stride >= 0
                && o.out_stride >= 0,
            "cnn invalid layer dims",
        );
        check(o.start_idx >= 0, "cnn valid bad step");
        let mode =
            matches!(raw, RawCnn::LayerConvolve(_)).then(|| safe::classify_convolve(lc, o.th_step));
        let how = match mode {
            Some(safe::ConvolveMode::NoMaxpoolValidRtcd { .. }) => Use::Kernel,
            Some(safe::ConvolveMode::InvalidPadding) => Use::No,
            Some(safe::ConvolveMode::ElementWise) if o.th_step > 1 => Use::Columns,
            _ => Use::Planes,
        };
        let (w, h) = safe::find_cnn_layer_output_size(o.in_width, o.in_height, lc);
        let mut out = Out::geometry(lc.out_channels, w, h, o.out_stride, how);
        (out.start, out.step) = (o.start_idx as usize, o.th_step.max(1) as usize);
        LayerGeometry {
            mode,
            in_ch: lc.in_channels as usize,
            in_span: checked_plane_span(o.in_width, o.in_height, o.in_stride),
            out,
        }
    }

    /// Checks the network and returns the size of each of its outputs.
    fn output_sizes(cfg: &CNN_CONFIG, width: i32, height: i32, n: i32) -> [(i32, i32); 4] {
        check(
            (0..=4).contains(&n)
                && cfg.num_layers >= 0
                && (cfg.num_layers as usize) <= cfg.layer_config.len()
                && (0..=256).contains(&cfg.layer_config[0].in_channels)
                && cfg.ext_width >= 0
                && cfg.ext_height >= 0,
            "cnn predict invalid config",
        );
        let mut dims = [(0, 0); 4];
        if n > 0 {
            safe::find_cnn_output_size(width, height, cfg, true, |i, w, h, _| {
                if let Some(d) = dims.get_mut(i) {
                    *d = (w, h);
                }
            });
        }
        dims
    }

    /// Convolutions of `CnnEnv::exec_kernel`.
    pub(super) enum KernelOp<'b> {
        /// The single layer, by the RTCD kernel.
        Layer,
        /// Layer `l` of the network, by the RTCD kernel or by the workers.
        Tensor(usize, safe::ExtConv<'b>),
    }

    /// Operations of `CnnEnv::exec`. None carries a raw pointer: planes, rows
    /// and arrays are named by index and checked against `CnnEnv::new`.
    enum LowOp<'b> {
        Input(usize),
        /// An array of layer `l` of the network, or of the single layer.
        Param(Option<usize>, Param),
        SrcU8(usize, isize, isize, usize, &'b mut dyn FnMut(&[u8])),
        SrcU16(usize, isize, isize, usize, &'b mut dyn FnMut(&[u16])),
        Row(usize, usize, &'b mut dyn FnMut(&mut [f32])),
        RowAdd(usize, usize, &'b mut dyn FnMut(&mut [f32], &[f32])),
        Plane(usize, &'b mut dyn FnMut(&mut [MaybeUninit<f32>])),
        Columns(usize, usize, usize, &'b mut dyn FnMut(usize) -> f32),
        CopyRow(usize, usize, usize, &'b [f32]),
    }

    pub(super) struct CnnEnv<'a> {
        raw: RawCnn,
        layer: Option<&'a CNN_LAYER_CONFIG>,
        cfg: Option<&'a CNN_CONFIG>,
        mode: Option<safe::ConvolveMode>,
        /// Input plane table, channels, and readable floats per plane.
        input: (*mut *const f32, usize, usize),
        out: [Out; 4],
        workers: (*mut AVxWorker, i32),
        /// Set while `exec` runs, so a callback cannot obtain a second view.
        busy: Cell<bool>,
        _marker: PhantomData<&'a ()>,
    }

    impl<'a> CnnEnv<'a> {
        // SAFETY: caller guarantees for all of `'a` that every non-null pointer
        // in `raw`, and in the configurations it leads to, meets the contract of
        // the `av1_cnn_*` entry point the variant is named after: plane tables
        // hold the stated channels, each plane covers the stated geometry, the
        // parameter arrays have the lengths the layer configuration gives,
        // inputs are initialized and not written, outputs overlap neither
        // inputs nor parameter arrays nor each other and are written by nobody else (for
        // `LayerValid` and `LayerConvolve`: outside the channels or columns
        // `start_idx + k * th_step`, which are this worker's), and `workers`
        // holds `num_workers` idle workers when there is more than one.
        #[inline(always)]
        pub(super) unsafe fn new(raw: RawCnn) -> Self {
            let mut e = Self {
                raw,
                layer: None,
                cfg: None,
                mode: None,
                input: (ptr::null_mut(), 0, 0),
                out: [Out::NONE; 4],
                workers: (ptr::null_mut(), 0),
                busy: Cell::new(false),
                _marker: PhantomData,
            };
            match raw {
                RawCnn::Add(o, a, ch, w, h, st) => {
                    e.out[0] = Out::geometry(ch, w, h, st, Use::Rows);
                    e.out[0].tab = o;
                    e.input = (a, e.out[0].ch, checked_plane_span(w, h, st));
                }
                RawCnn::Activate(o, ch, w, h, st, _) | RawCnn::Batchnorm(o, ch, w, h, st, _) => {
                    e.out[0] = Out::geometry(ch, w, h, st, Use::Rows);
                    e.out[0].tab = o;
                }
                RawCnn::LayerValid(o, _)
                | RawCnn::LayerConvolve(o)
                | RawCnn::LayerDeconvolve(o) => {
                    check(!o.layer_config.is_null(), "cnn null layer_config");
                    let lc = &*o.layer_config;
                    let g = layer_geometry(&raw, &o, lc);
                    (e.layer, e.mode, e.out[0]) = (Some(lc), g.mode, g.out);
                    (e.input, e.out[0].tab) = ((o.input, g.in_ch, g.in_span), o.output);
                }
                RawCnn::Predict(_, a)
                | RawCnn::PredictImgU8(_, a)
                | RawCnn::PredictImgU16(_, a, _) => {
                    if let RawCnn::PredictImgU16(_, _, bd) = raw {
                        check((1..=16).contains(&bd), "cnn img hbd invalid bit depth");
                    }
                    check(
                        !a.cnn_config.is_null() && !a.thread_data.is_null() && !a.output.is_null(),
                        "cnn predict null arg",
                    );
                    let (cfg, m, td) = (&*a.cnn_config, *a.output, *a.thread_data);
                    let (mut w, mut h) = (a.in_width, a.in_height);
                    if let RawCnn::Predict(i, _) = raw {
                        let span = checked_plane_span(w, h, a.in_stride);
                        e.input = (
                            i,
                            cfg.layer_config[0].in_channels.clamp(0, 256) as usize,
                            span,
                        );
                        (w, h) = (w - 2 * cfg.ext_width, h - 2 * cfg.ext_height);
                    }
                    let dims = output_sizes(cfg, w, h, m.num_outputs);
                    (e.cfg, e.workers) = (Some(cfg), (td.workers, td.num_workers));
                    check(
                        m.num_outputs == 0
                            || !(m.output_buffer.is_null()
                                || m.output_channels.is_null()
                                || m.output_strides.is_null()),
                        "cnn predict null output arrays",
                    );
                    let mut tab = m.output_buffer;
                    for (i, d) in dims.iter().take(m.num_outputs as usize).enumerate() {
                        let (ch, st) = (*m.output_channels.add(i), *m.output_strides.add(i));
                        check(ch >= 0 && st >= 0, "cnn predict negative out ch/stride");
                        e.out[i] = Out::geometry(ch, d.0, d.1, st, Use::Copy);
                        e.out[i].tab = tab;
                        tab = tab.wrapping_add(ch as usize);
                    }
                }
            }
            e
        }

        /// Offset of a source row, inside the image and, unless the network has
        /// strict bounds, its extension.
        #[inline(always)]
        fn src_row(&self, a: &PredictArgs, c: usize, y: isize, x: isize, len: usize) -> isize {
            let cfg = self.cfg();
            let (ew, eh) = if cfg.strict_bounds != 0 {
                (0, 0)
            } else {
                (i64::from(cfg.ext_width), i64::from(cfg.ext_height))
            };
            let (y, x, w, h) = (
                y as i64,
                x as i64,
                i64::from(a.in_width),
                i64::from(a.in_height),
            );
            check(
                a.in_stride >= 0
                    && (c as u64) < cfg.layer_config[0].in_channels.max(0) as u64
                    && (-eh..h + eh).contains(&y)
                    && (-ew..=w + ew).contains(&x)
                    && len as u64 <= (w + ew - x) as u64,
                "cnn image row OOB",
            );
            isize::try_from(y * i64::from(a.in_stride) + x)
                .unwrap_or_else(|_| fail("cnn image offset overflow"))
        }

        /// The array `(pointer, length)` that `LowOp::Param` names.
        #[inline(always)]
        fn param(&self, layer: Option<usize>, p: Param) -> (*const f32, usize) {
            if let (RawCnn::Batchnorm(_, _, _, _, _, bn), Param::Bn(k)) = (&self.raw, p) {
                return (bn[k], self.out[0].ch);
            }
            let lc = match layer {
                None => self.layer(),
                Some(l) => &self.cfg().layer_config[..self.cfg().num_layers as usize][l],
            };
            let (bn, n) = (&lc.bn_params, lc.out_channels.max(0) as usize);
            match p {
                Param::Weights => (lc.weights, checked_weight_len(lc)),
                Param::Bias => (lc.bias, n),
                Param::Bn(k) => ([bn.bn_gamma, bn.bn_beta, bn.bn_mean, bn.bn_std][k], n),
            }
        }

        /// Checks a tensor convolution against layer `l` and builds the plane
        /// tables for the kernel.
        #[inline(always)]
        fn tensor_planes(
            &self,
            l: usize,
            t: safe::ExtConv<'_>,
            ip: &mut [*const f32; 256],
            op: &mut [*mut f32; 256],
        ) -> CONVOLVE_OPS {
            let cfg = self.cfg();
            let lc = &cfg.layer_config[..cfg.num_layers as usize][l];
            check(
                (1..=256).contains(&lc.in_channels) && (1..=256).contains(&lc.out_channels),
                "cnn invalid layer dims",
            );
            check(
                t.mt || matches!(
                    safe::classify_convolve(lc, 1),
                    safe::ConvolveMode::NoMaxpoolValidRtcd { .. }
                ),
                "cnn layer has no kernel",
            );
            let (ow, oh) = safe::find_cnn_layer_output_size(t.in_width, t.in_height, lc);
            let (il, ol) = (
                checked_plane_span(t.in_width, t.in_height, t.in_width),
                checked_plane_span(ow, oh, ow),
            );
            check(il > 0 && ol > 0, "cnn empty tensor");
            let (ic, oc) = (lc.in_channels as usize, lc.out_channels as usize);
            check(
                t.input.len().saturating_sub(safe::TENSOR_TAIL) / il >= ic
                    && t.output.len() / ol >= oc,
                "cnn tensor too small",
            );
            // Each pointer may read all of `input`: the NEON kernel reads the
            // planes through the first one, and the AVX2 kernel reads the tail.
            for (c, d) in ip.iter_mut().take(ic).enumerate() {
                *d = t.input.as_ptr().wrapping_add(c * il);
            }
            for (d, s) in op.iter_mut().zip(t.output.chunks_exact_mut(ol).take(oc)) {
                *d = s.as_mut_ptr();
            }
            CONVOLVE_OPS {
                input: ip.as_mut_ptr(),
                in_width: t.in_width,
                in_height: t.in_height,
                in_stride: t.in_width,
                layer_config: lc,
                output: op.as_mut_ptr(),
                out_stride: ow,
                start_idx: 0,
                th_step: 1,
            }
        }

        /// Runs one operation. Reads return their data, which lives for `'a`;
        /// everything else returns an empty slice.
        #[inline(always)]
        fn exec(&self, op: LowOp<'_>) -> &'a [f32] {
            use core::slice::{from_raw_parts as rp, from_raw_parts_mut as rpm};
            use LowOp as O;
            check(!self.busy.replace(true), "cnn env re-entered");
            let (mut out, o0): (&'a [f32], _) = (&[], &self.out[0]);
            // SAFETY: `CnnEnv::new` vouches for the tables, arrays and geometry
            // kept in `self`. Each arm checks the operation against them, in
            // every build, before it forms a pointer: the variant, the index,
            // the range, null, and, for shared outputs, that the plane or column
            // is this worker's. `busy` keeps a callback from obtaining a second
            // view of an output. Kernels and workers need more than that and
            // are left to `exec_kernel`.
            unsafe {
                // Runs after the checks of its arm.
                let plane = |o: &Out, c: usize| {
                    check(!o.tab.is_null(), "cnn null output plane table");
                    let p = *o.tab.add(c);
                    check(!p.is_null(), "cnn null output plane");
                    p
                };
                match op {
                    O::Input(c) => {
                        let (tab, ch, n) = self.input;
                        check(c < ch, "cnn input channel OOB");
                        if n > 0 {
                            check(!tab.is_null(), "cnn null input plane table");
                            let p = *tab.add(c);
                            check(!p.is_null(), "cnn null input plane");
                            out = rp(p, n);
                        }
                    }
                    O::Param(l, k) => {
                        let (p, n) = self.param(l, k);
                        if n > 0 {
                            check(!p.is_null(), "cnn null parameter array");
                            out = rp(p, n);
                        }
                    }
                    O::SrcU8(c, y, x, n, f) => {
                        let RawCnn::PredictImgU8(tab, a) = &self.raw else {
                            fail("cnn env variant mismatch");
                        };
                        let off = self.src_row(a, c, y, x, n);
                        check(
                            !tab.is_null() && !(*tab.add(c)).is_null(),
                            "cnn img null plane",
                        );
                        f(rp((*tab.add(c)).offset(off), n));
                    }
                    O::SrcU16(c, y, x, n, f) => {
                        let RawCnn::PredictImgU16(tab, a, _) = &self.raw else {
                            fail("cnn env variant mismatch");
                        };
                        let off = self.src_row(a, c, y, x, n);
                        check(
                            !tab.is_null() && !(*tab.add(c)).is_null(),
                            "cnn img null plane",
                        );
                        f(rp((*tab.add(c)).offset(off), n));
                    }
                    O::Row(c, y, f) => {
                        let off = o0.at(Use::Rows, c, y, 0, o0.w);
                        f(rpm(plane(o0, c).add(off), o0.w));
                    }
                    O::RowAdd(c, y, f) => {
                        let off = o0.at(Use::Rows, c, y, 0, o0.w);
                        let (tab, ch, n) = self.input;
                        check(c < ch && !tab.is_null(), "cnn input channel OOB");
                        check(off <= n && n - off >= o0.w, "cnn input row OOB");
                        let s = *tab.add(c);
                        check(!s.is_null(), "cnn null input plane");
                        let (d, s) = (plane(o0, c).add(off), s.add(off));
                        check_non_overlapping(d.cast_const(), s, o0.w);
                        f(rpm(d, o0.w), rp(s, o0.w));
                    }
                    O::Plane(c, f) => {
                        let n = o0.plane(c);
                        f(rpm(plane(o0, c).cast(), n));
                    }
                    O::Columns(c, y, n, f) => {
                        let off = o0.columns(c, y, n);
                        let p = plane(o0, c).add(off);
                        for k in 0..n {
                            p.add(k * o0.step).write(f(k));
                        }
                    }
                    O::CopyRow(i, c, y, row) => {
                        let o = &self.out[i];
                        let off = o.at(Use::Copy, c, y, 0, row.len());
                        let p = plane(o, c).add(off);
                        ptr::copy_nonoverlapping(row.as_ptr(), p, row.len());
                    }
                }
            }
            self.busy.set(false);
            out
        }

        /// Convolves with the RTCD kernel, or on the workers.
        ///
        /// # Safety
        ///
        /// `CnnEnv::new` vouches for the lengths behind every non-null pointer,
        /// and this function checks the variant, the padding and the lengths of
        /// a tensor. The kernels need more, which the caller guarantees:
        ///
        /// 1. Nothing the kernel reads is null: the plane tables and every plane
        ///    in them, `weights` and `bias`. The input is at least as large as
        ///    the filter, and the layer has an input channel.
        /// 2. The output rows follow each other without a gap (`out_stride` is
        ///    the output width). The AVX2 kernel stores two rows of 4 at once.
        /// 3. The NEON kernel has its own code for 5x5 filters with skip 4, and
        ///    for 2x2 filters with skip 2 on inputs 8 or at least 16 wide. It
        ///    ignores `start_idx` and the channel step there, so that such a
        ///    layer must run with `start_idx == 0` and `channel_step == 1`, on
        ///    one worker. The C and AVX2 kernels, and the NEON kernel for every
        ///    other layer, take any number of workers. With debug assertions,
        ///    the NEON kernel panics on more than one, as the original does.
        /// 4. In its 2x2 code the NEON kernel reads all input planes as one
        ///    block through the first pointer of the table: they must be
        ///    contiguous, in one allocation, with a stride of `in_width`.
        /// 5. The AVX2 kernel for 5x5 filters with skip 4 loads 2 floats past a
        ///    row if `in_width % 12 == 1`, and 1 if it is 2 (from a width of 13
        ///    on). `safe::TENSOR_TAIL` floats behind each input plane must be
        ///    readable.
        /// 6. The AVX2 kernel computes the offsets in a plane as `i32`: no plane
        ///    may have more than `i32::MAX` floats.
        ///
        /// For `KernelOp::Tensor` this function provides 2, 4 and 5 itself, and
        /// `CnnEnv::new` the idle workers. Independent of safety, the NEON kernel
        /// uses its own copy of the weights of
        /// `av1_intra_mode_cnn_partition_cnn_config` and one input channel for
        /// 5x5 filters.
        // SAFETY: the caller keeps the contract above; the checks here cover the rest.
        pub(super) unsafe fn exec_kernel(&self, op: KernelOp<'_>) {
            check(!self.busy.get(), "cnn env re-entered");
            let kernel = |o: &CONVOLVE_OPS, cstep, channel_step| {
                av1_cnn_convolve_no_maxpool_padding_valid.unwrap()(
                    o.input,
                    o.in_width,
                    o.in_height,
                    o.in_stride,
                    o.layer_config,
                    o.output,
                    o.out_stride,
                    o.start_idx,
                    cstep,
                    channel_step,
                );
            };
            let (l, t) = match op {
                KernelOp::Layer => {
                    check(self.out[0].how == Use::Kernel, "cnn output op mismatch");
                    let (
                        RawCnn::LayerConvolve(o),
                        Some(safe::ConvolveMode::NoMaxpoolValidRtcd {
                            cstep,
                            channel_step,
                        }),
                    ) = (&self.raw, self.mode)
                    else {
                        fail("cnn env variant mismatch");
                    };
                    return kernel(o, cstep, channel_step);
                }
                KernelOp::Tensor(l, t) => (l, t),
            };
            let (mt, (ws, nw)) = (t.mt, self.workers);
            let (mut ip, mut op) = ([ptr::null(); 256], [ptr::null_mut(); 256]);
            let o = self.tensor_planes(l, t, &mut ip, &mut op);
            if !mt {
                let lc = &*o.layer_config;
                return kernel(&o, lc.in_channels * lc.out_channels, 1);
            }
            safe::assert_workers_non_null(!ws.is_null());
            check(!ws.is_null() && nw > 1, "cnn null workers");
            let (mut ops, active) = safe::build_convolve_ops(&o, nw);
            // One pointer for all workers: taking it again would invalidate the
            // one a running worker holds.
            let (wi, ops) = (&*aom_get_worker_interface(), ops.as_mut_ptr());
            // `ops` and the tables outlive every worker, also when the part of
            // this thread unwinds.
            let run = catch_unwind(AssertUnwindSafe(|| {
                for th in 0..active {
                    let w = ws.add(th);
                    (wi.reset).unwrap()(w);
                    (*w).hook = Some(convolve_layer);
                    (*w).data1 = ops.add(th).cast();
                    (*w).data2 = ptr::null_mut();
                    if th as i32 == nw - 1 {
                        (wi.execute).unwrap()(w);
                    } else {
                        (wi.launch).unwrap()(w);
                    }
                }
            }));
            for th in 0..active {
                (wi.sync).unwrap()(ws.add(th));
            }
            if let Err(e) = run {
                resume_unwind(e);
            }
        }

        #[inline(always)]
        fn layer(&self) -> &'a CNN_LAYER_CONFIG {
            self.layer
                .unwrap_or_else(|| fail("cnn env variant mismatch"))
        }

        #[inline(always)]
        fn cfg(&self) -> &'a CNN_CONFIG {
            self.cfg.unwrap_or_else(|| fail("cnn env variant mismatch"))
        }

        /// Runs `f` with the slices of the single layer, unless its output is
        /// empty.
        #[inline(always)]
        fn with_layer(
            &self,
            o: &CONVOLVE_OPS,
            f: impl FnOnce(&safe::LayerConvSpec<'_>, &[&[f32]]),
        ) {
            if self.out[0].how == Use::No {
                return;
            }
            let mut storage: [&[f32]; 256] = [&[]; 256];
            let in_ch = self.input.1;
            for (c, slot) in storage.iter_mut().take(in_ch).enumerate() {
                *slot = self.exec(LowOp::Input(c));
            }
            let spec = safe::LayerConvSpec {
                in_width: o.in_width,
                in_height: o.in_height,
                in_stride: o.in_stride as usize,
                cfg: self.layer(),
                weights: self.exec(LowOp::Param(None, Param::Weights)),
                bias: self.exec(LowOp::Param(None, Param::Bias)),
                out_stride: o.out_stride,
            };
            f(&spec, &storage[..in_ch]);
        }

        pub(super) fn run_add(&self) {
            let RawCnn::Add(_, _, channels, width, height, _) = self.raw else {
                fail("cnn env variant mismatch");
            };
            safe::cnn_add_planes(channels, width, height, |c, y, f| {
                self.exec(LowOp::RowAdd(c, y, f));
            });
        }

        pub(super) fn run_activate(&self) {
            let RawCnn::Activate(_, channels, width, height, _, act) = self.raw else {
                fail("cnn env variant mismatch");
            };
            safe::cnn_activate_planes(channels, width, height, act, |c, y, f| {
                self.exec(LowOp::Row(c, y, f));
            });
        }

        pub(super) fn run_batchnorm(&self) {
            let RawCnn::Batchnorm(_, channels, width, height, _, [gamma, beta, _, std]) = self.raw
            else {
                fail("cnn env variant mismatch");
            };
            safe::assert_batchnorm_non_null(!gamma.is_null() && !beta.is_null() && !std.is_null());
            let [g, b, m, s] = [0, 1, 2, 3].map(|k| self.exec(LowOp::Param(None, Param::Bn(k))));
            safe::cnn_batchnorm_planes(channels, width, height, g, b, m, s, |c, y, f| {
                self.exec(LowOp::Row(c, y, f));
            });
        }

        pub(super) fn run_layer_valid(&self) {
            let RawCnn::LayerValid(o, cstep) = self.raw else {
                fail("cnn env variant mismatch");
            };
            safe::assert_valid_padding_layer(self.layer());
            check(cstep >= 0 && o.th_step > 0, "cnn valid bad step");
            self.with_layer(&o, |spec, inp| {
                safe::convolve_no_maxpool_padding_valid_dispatch(
                    spec,
                    inp,
                    o.start_idx,
                    cstep as usize,
                    o.th_step,
                    |ch, f| {
                        self.exec(LowOp::Plane(ch, f));
                    },
                );
            });
        }

        /// Leaves a layer that only a kernel convolves to `kernel`.
        pub(super) fn run_convolve(&self, kernel: impl FnOnce(KernelOp<'_>)) {
            let (RawCnn::LayerConvolve(o), Some(mode)) = (self.raw, self.mode) else {
                fail("cnn env variant mismatch");
            };
            if self.out[0].how == Use::Kernel {
                return kernel(KernelOp::Layer);
            }
            self.with_layer(&o, |spec, inp| {
                safe::convolve_sliced_dispatch(
                    mode,
                    spec,
                    inp,
                    o.start_idx,
                    o.th_step,
                    |ch, f| {
                        self.exec(LowOp::Plane(ch, f));
                    },
                    |ch, y, n, f| {
                        self.exec(LowOp::Columns(ch, y, n, f));
                    },
                );
            });
        }

        pub(super) fn run_deconvolve(&self) {
            let RawCnn::LayerDeconvolve(o) = self.raw else {
                fail("cnn env variant mismatch");
            };
            if safe::validate_deconvolve_layer(self.layer()) {
                let (ow, oh) = (self.out[0].w as i32, self.out[0].h as i32);
                self.with_layer(&o, |spec, inp| {
                    safe::deconvolve_dispatch(spec, inp, ow, oh, |ch, f| {
                        self.exec(LowOp::Plane(ch, f));
                    });
                });
            }
        }

        #[inline(always)]
        fn predict_planes(
            &self,
            planes: &[&[f32]],
            (w, h, stride): (i32, i32, i32),
            mut kernel: impl FnMut(KernelOp<'_>),
        ) -> bool {
            let cfg = self.cfg();
            safe::cnn_predict_core(
                cfg,
                planes,
                w,
                h,
                stride,
                self.workers.1,
                |l| {
                    let array = |p| self.exec(LowOp::Param(Some(l), p));
                    let bn = &cfg.layer_config[l].bn_params;
                    safe::LayerWeights {
                        weights: array(Param::Weights),
                        bias: array(Param::Bias),
                        bn: (!bn.bn_gamma.is_null()).then(|| {
                            safe::assert_batchnorm_non_null(
                                !bn.bn_beta.is_null() && !bn.bn_std.is_null(),
                            );
                            (
                                array(Param::Bn(0)),
                                array(Param::Bn(1)),
                                array(Param::Bn(2)),
                                array(Param::Bn(3)),
                            )
                        }),
                    }
                },
                |l, t| kernel(KernelOp::Tensor(l, t)),
                |i, c, y, row| {
                    self.exec(LowOp::CopyRow(i, c, y, row));
                },
            )
        }

        /// Runs the network and hands the layers for a kernel or the workers,
        /// whose parameter arrays it has read, to `kernel`.
        pub(super) fn run_predict(&self, kernel: impl FnMut(KernelOp<'_>)) -> bool {
            let RawCnn::Predict(_, a) = self.raw else {
                fail("cnn env variant mismatch");
            };
            let mut planes: [&[f32]; 256] = [&[]; 256];
            let in_ch = self.input.1;
            for (c, slot) in planes.iter_mut().take(in_ch).enumerate() {
                *slot = self.exec(LowOp::Input(c));
            }
            let dims = (a.in_width, a.in_height, a.in_stride);
            self.predict_planes(&planes[..in_ch], dims, kernel)
        }

        /// As `run_predict`, on an image.
        pub(super) fn run_predict_img(&self, kernel: impl FnMut(KernelOp<'_>)) -> bool {
            let cfg = self.cfg();
            match self.raw {
                RawCnn::PredictImgU8(_, a) => safe::predict_img_multi_out_core(
                    cfg,
                    a.in_width,
                    a.in_height,
                    255.0f32,
                    |c, y, x, n, f| {
                        self.exec(LowOp::SrcU8(c, y, x, n, f));
                    },
                    |planes, w, h| self.predict_planes(planes, (w, h, w), kernel),
                ),
                RawCnn::PredictImgU16(_, a, bd) => safe::predict_img_multi_out_core(
                    cfg,
                    a.in_width,
                    a.in_height,
                    ((1u32 << bd) - 1) as f32,
                    |c, y, x, n, f| {
                        self.exec(LowOp::SrcU16(c, y, x, n, f));
                    },
                    |planes, w, h| self.predict_planes(planes, (w, h, w), kernel),
                ),
                _ => fail("cnn env variant mismatch"),
            }
        }
    }

    /// Safe calls of `exec` outside what `CnnEnv::new` vouches for. Each must
    /// panic, in release builds too, before it touches memory.
    #[cfg(test)]
    mod probes {
        use super::*;

        /// Runs `f` on an environment of one 2x2 plane.
        fn with_env(f: impl FnOnce(&CnnEnv<'_>)) {
            let mut plane = [1.0f32; 4];
            let mut planes = [plane.as_mut_ptr()];
            let raw = RawCnn::Activate(planes.as_mut_ptr(), 1, 2, 2, 2, RELU as ACTIVATION);
            // SAFETY: one initialized 2x2 plane at stride 2.
            let e = unsafe { CnnEnv::new(raw) };
            e.run_activate();
            f(&e);
        }

        /// Runs `f` on worker 0 of 2 of a 1x1 layer from 2x2 to two channels.
        fn with_worker(pad: u32, filter: i32, f: impl FnOnce(&CnnEnv<'_>)) {
            let (weights, bias, input) = ([1.0f32; 18], [0.0f32; 2], [1.0f32; 4]);
            // SAFETY: zero is a valid value for every field.
            let mut lc: CNN_LAYER_CONFIG = unsafe { MaybeUninit::zeroed().assume_init() };
            (lc.in_channels, lc.out_channels, lc.pad) = (1, 2, pad as u8);
            (lc.filter_width, lc.filter_height) = (filter, filter);
            (lc.skip_width, lc.skip_height) = (1, 1);
            (lc.weights, lc.bias) = (weights.as_ptr(), bias.as_ptr());
            let (mut a, mut b, mut inputs) = ([0.0f32; 4], [0.0f32; 4], [input.as_ptr()]);
            let mut planes = [a.as_mut_ptr(), b.as_mut_ptr()];
            let o = CONVOLVE_OPS {
                input: inputs.as_mut_ptr(),
                in_width: 2,
                in_height: 2,
                in_stride: 2,
                layer_config: &raw const lc,
                output: planes.as_mut_ptr(),
                out_stride: 2,
                start_idx: 0,
                th_step: 2,
            };
            // SAFETY: every array covers the 2x2 layer.
            f(&unsafe { CnnEnv::new(RawCnn::LayerConvolve(o)) });
        }

        #[test]
        #[should_panic(expected = "cnn output row OOB")]
        fn row_out_of_bounds() {
            with_env(|e| {
                e.exec(LowOp::Row(0, 1000, &mut |r| r[0] = 0.0));
            });
        }

        #[test]
        #[should_panic(expected = "cnn output channel OOB")]
        fn channel_out_of_bounds() {
            with_env(|e| {
                e.exec(LowOp::Row(1, 0, &mut |r| r[0] = 0.0));
            });
        }

        #[test]
        #[should_panic(expected = "cnn output op mismatch")]
        fn initialized_plane_as_uninitialized() {
            with_env(|e| {
                e.exec(LowOp::Plane(0, &mut |p| p[0] = MaybeUninit::uninit()));
            });
        }

        #[test]
        #[should_panic(expected = "cnn env variant mismatch")]
        fn weights_without_a_layer() {
            with_env(|e| {
                e.exec(LowOp::Param(None, Param::Weights));
            });
        }

        #[test]
        #[should_panic(expected = "cnn input channel OOB")]
        fn input_without_a_plane() {
            with_env(|e| {
                e.exec(LowOp::Input(0));
            });
        }

        #[test]
        #[should_panic(expected = "cnn env re-entered")]
        fn second_view_of_a_row() {
            with_env(|e| {
                e.exec(LowOp::Row(0, 0, &mut |_| {
                    e.exec(LowOp::Row(0, 0, &mut |r| r[0] = 0.0));
                }));
            });
        }

        #[test]
        #[should_panic(expected = "cnn output channel of another worker")]
        fn plane_of_another_worker() {
            with_worker(PADDING_SAME_ZERO, 3, |e| {
                e.exec(LowOp::Plane(1, &mut |_| {}));
            });
        }

        #[test]
        #[should_panic(expected = "cnn output column OOB")]
        fn columns_out_of_bounds() {
            with_worker(PADDING_SAME_ZERO, 1, |e| {
                e.exec(LowOp::Columns(0, 0, 2, &mut |_| 0.0));
            });
        }

        #[test]
        #[should_panic(expected = "cnn output op mismatch")]
        fn kernel_for_a_layer_without_one() {
            with_worker(PADDING_SAME_ZERO, 3, |e| {
                // SAFETY: the operation must be refused before the kernel runs.
                unsafe { e.exec_kernel(KernelOp::Layer) };
            });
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
    safe::find_cnn_output_size(iw, ih, &*cfg, false, |i, w, h, c| {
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
    let ops = CONVOLVE_OPS {
        input: i,
        in_width: w,
        in_height: h,
        in_stride: s,
        layer_config: lc,
        output: o,
        out_stride: os,
        start_idx: si,
        th_step: chs,
    };
    env::CnnEnv::new(env::RawCnn::LayerValid(ops, cs)).run_layer_valid();
}

// SAFETY: worker callback invoked by `CnnEnv::exec_kernel` with `arg1` pointing
// to a valid `CONVOLVE_OPS` entry whose slice of `output` does not overlap any
// sibling worker.
unsafe extern "C-unwind" fn convolve_layer(
    arg1: *mut core::ffi::c_void,
    _arg2: *mut core::ffi::c_void,
) -> i32 {
    let e = env::CnnEnv::new(env::RawCnn::LayerConvolve(*arg1.cast::<CONVOLVE_OPS>()));
    // SAFETY: `CnnEnv::exec_kernel` built the operation in its `Tensor` arm, with
    // contiguous planes in front of a readable tail, without row gaps, and only
    // for an output that is not empty. Its caller vouches for the parameter
    // arrays and for a layer whose kernel honors `start_idx` and the step.
    e.run_convolve(|op| unsafe { e.exec_kernel(op) });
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
    env::CnnEnv::new(env::RawCnn::Batchnorm(img, c, w, h, s, [g, b, m, sd])).run_batchnorm();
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
    let ops = CONVOLVE_OPS {
        input: i,
        in_width: w,
        in_height: h,
        in_stride: s,
        layer_config: lc,
        output: o,
        out_stride: os,
        start_idx: 0,
        th_step: 1,
    };
    env::CnnEnv::new(env::RawCnn::LayerDeconvolve(ops)).run_deconvolve();
}

// SAFETY: caller guarantees `input`, `cnn_config`, `thread_data`, and
// `output_struct` are valid and cover the configured layer dimensions.
//
// `thread_data` holds `num_workers` idle workers if there is more than one. With
// the C and AVX2 kernels any number is allowed, of which at most 32 run. With the
// NEON kernel `num_workers` must be 0 or 1 if the network has a layer with valid
// padding and without max pooling that is 5x5 with skip 4, or 2x2 with skip 2 on an
// input 8 or at least 16 wide: that kernel ignores the channel step, as the
// original does, and would write the channels of other workers. Every other
// network may use any number with it.
pub unsafe extern "C-unwind" fn av1_cnn_predict_c(
    i: *mut *const f32,
    w: i32,
    h: i32,
    s: i32,
    cfg: *const CNN_CONFIG,
    td: *const CNN_THREAD_DATA,
    out: *mut CNN_MULTI_OUT,
) -> bool {
    let a = env::PredictArgs {
        in_width: w,
        in_height: h,
        in_stride: s,
        cnn_config: cfg,
        thread_data: td,
        output: out,
    };
    let e = env::CnnEnv::new(env::RawCnn::Predict(i, a));
    // SAFETY: the network driver passes contiguous planes of its own tensors, and
    // no empty one. It has read the parameter arrays of the layer, which refuses a
    // null one. This function's caller vouches for the number of workers.
    e.run_predict(|op| unsafe { e.exec_kernel(op) })
}

// SAFETY: caller guarantees `dgd`, `cnn_config`, `thread_data`, and `output`
// point to valid 8-bit image planes covering `height x width` (plus extension
// borders when `strict_bounds == 0`) at `stride`. The rule for the number of
// workers is that of `av1_cnn_predict_c`.
pub unsafe extern "C-unwind" fn av1_cnn_predict_img_multi_out(
    dgd: *mut *mut u8,
    w: i32,
    h: i32,
    s: i32,
    cfg: *const CNN_CONFIG,
    td: *const CNN_THREAD_DATA,
    out: *mut CNN_MULTI_OUT,
) -> bool {
    let a = env::PredictArgs {
        in_width: w,
        in_height: h,
        in_stride: s,
        cnn_config: cfg,
        thread_data: td,
        output: out,
    };
    let e = env::CnnEnv::new(env::RawCnn::PredictImgU8(dgd, a));
    // SAFETY: as in `av1_cnn_predict_c`.
    e.run_predict_img(|op| unsafe { e.exec_kernel(op) })
}

// SAFETY: caller guarantees `dgd`, `cnn_config`, `thread_data`, and `output`
// point to valid HBD image planes covering `height x width` (plus extension
// borders when `strict_bounds == 0`) at `stride`. The rule for the number of
// workers is that of `av1_cnn_predict_c`.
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
    let a = env::PredictArgs {
        in_width: w,
        in_height: h,
        in_stride: s,
        cnn_config: cfg,
        thread_data: td,
        output: out,
    };
    let e = env::CnnEnv::new(env::RawCnn::PredictImgU16(dgd, a, bd));
    // SAFETY: as in `av1_cnn_predict_c`.
    e.run_predict_img(|op| unsafe { e.exec_kernel(op) })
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
        let e = unsafe {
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
    #[should_panic(expected = "cnn negative stride")]
    fn cnn_env_add_rejects_negative_stride() {
        let mut out_b = [0.0f32; 4];
        let add_b = [1.0f32; 4];
        let mut out_p = [out_b.as_mut_ptr()];
        let mut add_p = [add_b.as_ptr()];
        // SAFETY: tests Rule A negative-stride rejection before entering `unsafe`.
        let e = unsafe {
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
        let e = unsafe {
            env::CnnEnv::new(env::RawCnn::LayerDeconvolve(CONVOLVE_OPS {
                input: core::ptr::null_mut(),
                in_width: 2,
                in_height: 2,
                in_stride: 2,
                layer_config: core::ptr::null(),
                output: core::ptr::null_mut(),
                out_stride: 2,
                start_idx: 0,
                th_step: 1,
            }))
        };
        e.run_deconvolve();
    }

    #[test]
    #[should_panic(expected = "cnn env variant mismatch")]
    fn cnn_env_rejects_variant_mismatch() {
        // SAFETY: tests Rule A variant-mismatch rejection before entering `unsafe`.
        let e = unsafe {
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
    #[should_panic(expected = "cnn img hbd invalid bit depth")]
    fn cnn_env_predict_img_hbd_rejects_bad_bit_depth() {
        let cfg: CNN_CONFIG = unsafe { MaybeUninit::zeroed().assume_init() };
        let mut row = [0u16; 4];
        let mut dgd = [row.as_mut_ptr()];
        // SAFETY: tests Rule A bit-depth guard before shift or dereference.
        let e = unsafe {
            env::CnnEnv::new(env::RawCnn::PredictImgU16(
                dgd.as_mut_ptr(),
                env::PredictArgs {
                    in_width: 2,
                    in_height: 2,
                    in_stride: 2,
                    cnn_config: &raw const cfg,
                    thread_data: core::ptr::null(),
                    output: core::ptr::null_mut(),
                },
                33,
            ))
        };
        let _ = e.run_predict_img(|_| {});
    }

    /// A layer of `out_channels` 3x3 (or 1x1) filters over one channel.
    fn layer(filter: i32, maxpool: bool, weights: &[f32], bias: &[f32]) -> CNN_LAYER_CONFIG {
        // SAFETY: zero is a valid value for every field.
        let mut l: CNN_LAYER_CONFIG = unsafe { MaybeUninit::zeroed().assume_init() };
        (l.in_channels, l.out_channels) = (1, bias.len() as i32);
        (l.filter_width, l.filter_height) = (filter, filter);
        let skip = 1 + i32::from(maxpool);
        (l.skip_width, l.skip_height, l.maxpool) = (skip, skip, i32::from(maxpool));
        l.pad = PADDING_SAME_ZERO as u8;
        (l.weights, l.bias) = (weights.as_ptr(), bias.as_ptr());
        assert_eq!(weights.len(), (filter * filter) as usize * bias.len());
        l
    }

    fn network(l: CNN_LAYER_CONFIG) -> Box<CNN_CONFIG> {
        // SAFETY: zero is a valid value for every field.
        let mut cfg: Box<CNN_CONFIG> = unsafe { Box::new(MaybeUninit::zeroed().assume_init()) };
        (cfg.num_layers, cfg.layer_config[0]) = (1, l);
        cfg
    }

    /// Miri knows none of the `pthread_attr_*` calls of the worker threads, so
    /// that it gets this interface on standard threads instead.
    #[cfg(miri)]
    mod std_workers {
        use std::thread::{spawn, JoinHandle};

        use crate::types::{AVxWorker, AVxWorkerInterface};

        struct SendWorker(*mut AVxWorker);
        // SAFETY: only `launch` sends one, and its caller leaves the worker to
        // the new thread until `sync` has joined it.
        unsafe impl Send for SendWorker {}

        // SAFETY: caller guarantees `w` is writable.
        unsafe extern "C-unwind" fn init(w: *mut AVxWorker) {
            (*w).impl_ = core::ptr::null_mut();
            (*w).had_error = 0;
        }

        // SAFETY: caller guarantees `w` is valid and idle.
        unsafe extern "C-unwind" fn reset(w: *mut AVxWorker) -> i32 {
            (*w).had_error = 0;
            1
        }

        // SAFETY: caller guarantees `w` is valid and its hook fits its data.
        unsafe extern "C-unwind" fn execute(w: *mut AVxWorker) {
            let hook = (*w).hook.unwrap();
            (*w).had_error |= i32::from(hook((*w).data1, (*w).data2) == 0);
        }

        // SAFETY: as for `execute`, and `w` stays untouched until `sync`.
        unsafe extern "C-unwind" fn launch(w: *mut AVxWorker) {
            // `execute` does not touch `impl_`, so that this is no data race.
            let (sent, thread) = (SendWorker(w), &raw mut (*w).impl_);
            let handle = spawn(move || {
                let sent = sent;
                execute(sent.0);
            });
            thread.write(Box::into_raw(Box::new(handle)).cast());
        }

        // SAFETY: caller guarantees `w` is valid; a thread in `impl_` is the one
        // `launch` put there.
        unsafe extern "C-unwind" fn sync(w: *mut AVxWorker) -> i32 {
            let thread = core::mem::replace(&mut (*w).impl_, core::ptr::null_mut());
            if !thread.is_null() {
                let thread = Box::from_raw(thread.cast::<JoinHandle<()>>());
                thread.join().unwrap();
            }
            i32::from((*w).had_error == 0)
        }

        // SAFETY: as for `sync`.
        unsafe extern "C-unwind" fn end(w: *mut AVxWorker) {
            sync(w);
        }

        pub(super) static INTERFACE: AVxWorkerInterface = AVxWorkerInterface {
            init: Some(init),
            reset: Some(reset),
            sync: Some(sync),
            launch: Some(launch),
            execute: Some(execute),
            end: Some(end),
        };
    }

    /// Runs `f` with worker threads that Miri knows.
    fn with_workers(f: impl FnOnce()) {
        #[cfg(miri)]
        // SAFETY: both interfaces are complete, and Miri runs one test at a time.
        let default = unsafe {
            use crate::aom_util::aom_thread as t;
            let default = *t::aom_get_worker_interface();
            t::aom_set_worker_interface(&raw const std_workers::INTERFACE);
            default
        };
        f();
        #[cfg(miri)]
        // SAFETY: as above, and no worker is left.
        unsafe {
            crate::aom_util::aom_thread::aom_set_worker_interface(&raw const default);
        }
    }

    /// The input planes of `predict`, one after the other.
    fn test_input(channels: i32, w: i32, h: i32) -> Vec<f32> {
        (0..channels * w * h)
            .map(|v| (v * 7 % 31) as f32 * 0.125 - 1.5)
            .collect()
    }

    /// Predicts a `w` x `h` image on `num_workers` workers, with the layer as
    /// output 3. The NEON kernel has other weights for the outputs below.
    fn predict(mut l: CNN_LAYER_CONFIG, (w, h): (i32, i32), num_workers: usize) -> Vec<f32> {
        l.output_num = 3;
        let cfg = network(l);
        let (ow, oh) = safe::find_cnn_layer_output_size(w, h, &l);
        let input = test_input(l.in_channels, w, h);
        let mut inputs: Vec<*const f32> = input
            .chunks_exact((w * h) as usize)
            .map(<[f32]>::as_ptr)
            .collect();
        let n = (ow.max(0) * oh.max(0)) as usize;
        let mut out = vec![f32::NAN; n * l.out_channels as usize];
        let base = out.as_mut_ptr();
        let mut planes: Vec<*mut f32> = (0..l.out_channels as usize)
            .map(|c| base.wrapping_add(c * n))
            .collect();
        let (channels, strides) = ([0, 0, 0, l.out_channels], [0, 0, 0, ow.max(0)]);
        let mut multi = CNN_MULTI_OUT {
            num_outputs: 4,
            output_channels: channels.as_ptr(),
            output_strides: strides.as_ptr(),
            output_buffer: planes.as_mut_ptr(),
        };
        let mut workers: Vec<crate::types::AVxWorker> = (0..num_workers)
            // SAFETY: zero is the state `init` expects.
            .map(|_| unsafe { MaybeUninit::zeroed().assume_init() })
            .collect();
        let ws = workers.as_mut_ptr();
        let td = CNN_THREAD_DATA {
            num_workers: num_workers as i32,
            workers: ws,
        };
        // SAFETY: the worker interface is initialized, every array covers the
        // configured geometry, each worker is initialized and ended once, and
        // the tests keep to one worker for the layers the NEON kernel has its
        // own code for.
        unsafe {
            let wi = &*crate::aom_util::aom_thread::aom_get_worker_interface();
            (0..num_workers).for_each(|i| (wi.init).unwrap()(ws.add(i)));
            assert!(av1_cnn_predict_c(
                inputs.as_mut_ptr(),
                w,
                h,
                w,
                &raw const *cfg,
                &raw const td,
                &raw mut multi,
            ));
            (0..num_workers).for_each(|i| (wi.end).unwrap()(ws.add(i)));
        }
        out
    }

    /// All workers of a layer read their operation through one pointer. Miri
    /// with Stacked Borrows fails this if the launch loop takes the pointer
    /// again while a worker holds the previous one.
    #[test]
    fn cnn_workers_match_the_single_threaded_layer() {
        let bias = [0.5f32, 1.5, -2.0];
        let w1 = [1.0f32, -2.0, 0.25];
        let w3: Vec<f32> = (0..27).map(|v| (v % 7) as f32 - 2.5).collect();
        with_workers(|| {
            for l in [
                layer(1, false, &w1, &bias),
                layer(3, false, &w3, &bias),
                layer(3, true, &w3, &bias),
            ] {
                let single = predict(l, (5, 4), 1);
                assert!(single.iter().all(|v| v.is_finite()));
                assert_eq!(predict(l, (5, 4), 2), single);
                assert_eq!(predict(l, (5, 4), 3), single);
            }
        });
    }

    /// At most 32 workers run. They cover every channel and column between them.
    #[test]
    fn cnn_more_workers_than_run_leave_no_gap() {
        let bias: Vec<f32> = (0..70).map(|v| v as f32 * 0.25).collect();
        let w1: Vec<f32> = (0..70).map(|v| (v % 5) as f32 - 1.5).collect();
        let w3: Vec<f32> = (0..630).map(|v| (v % 7) as f32 - 2.5).collect();
        with_workers(|| {
            for (l, size) in [
                (layer(3, true, &w3, &bias), (5, 4)),
                (layer(3, false, &w3, &bias), (5, 4)),
                (layer(1, false, &w1, &bias), (70, 2)),
            ] {
                let single = predict(l, size, 1);
                assert!(single.iter().all(|v| v.is_finite()));
                assert_eq!(predict(l, size, 33), single);
            }
        });
    }

    /// The two layer shapes that the kernels have their own code for, with the
    /// weights of the partition network, which the NEON kernel has built in.
    #[test]
    fn cnn_kernel_shapes_match_the_c_kernel_on_allowed_workers() {
        // SAFETY: the configuration is an immutable static.
        let cfg = unsafe {
            &*crate::av1::encoder::partition_strategy::av1_intra_mode_cnn_partition_cnn_config
                .as_ptr()
        };
        let neon = cfg!(all(target_arch = "aarch64", not(miri)));
        let (five, two) = (cfg.layer_config[0], cfg.layer_config[1]);
        assert_eq!((five.filter_width, five.skip_width), (5, 4));
        assert_eq!((two.filter_width, two.skip_width), (2, 2));
        with_workers(|| {
            // Shape, and whether the NEON kernel runs its own code on it.
            for (l, (w, h), own_neon_code) in [
                (five, (17, 9), true),
                (five, (65, 65), true),
                (two, (16, 16), true),
                (two, (8, 8), true),
                (two, (12, 6), false),
                (two, (4, 4), false),
                // The AVX2 kernel loads 2 and 1 floats past these rows, and the
                // NEON kernel takes no such width.
                (five, (13, 5), true),
                (five, (14, 5), true),
            ] {
                let slow = cfg!(miri) && (w > 16 || (w, h) == (16, 16) || (w, h) == (12, 6));
                if (neon && matches!(w, 13 | 14)) || slow {
                    continue;
                }
                let (ow, oh) = safe::find_cnn_layer_output_size(w, h, &l);
                let n = (ow * oh) as usize;
                let input = test_input(l.in_channels, w, h);
                let planes: Vec<&[f32]> = input.chunks_exact((w * h) as usize).collect();
                let cstep = (l.in_channels * l.out_channels) as usize;
                let size = (l.filter_width * l.filter_height) as usize;
                // SAFETY: the static arrays have the lengths that the layer states.
                let (weights, bias) = unsafe {
                    (
                        core::slice::from_raw_parts(l.weights, size * cstep),
                        core::slice::from_raw_parts(l.bias, l.out_channels as usize),
                    )
                };
                let mut want = vec![f32::NAN; n * l.out_channels as usize];
                for (c, out) in want.chunks_exact_mut(n).enumerate() {
                    // What the C kernel runs for each output channel.
                    safe::convolve_no_maxpool_padding_valid_ch(
                        &planes,
                        w,
                        h,
                        w as usize,
                        &l,
                        weights,
                        bias[c],
                        c,
                        out,
                        ow as usize,
                        cstep,
                    );
                }
                let mut op: Vec<*mut f32> =
                    want.chunks_exact_mut(n).map(<[f32]>::as_mut_ptr).collect();
                // SAFETY: the planes have the size of the output.
                unsafe {
                    av1_cnn_activate_c(op.as_mut_ptr(), l.out_channels, ow, oh, ow, l.activation);
                }
                let single = predict(l, (w, h), 1);
                for (i, (a, b)) in single.iter().zip(&want).enumerate() {
                    assert!(
                        (a - b).abs() <= 1e-4 * b.abs().max(1.0),
                        "{w}x{h} {i}: {a} {b}"
                    );
                }
                // With debug assertions, the NEON kernel takes one worker only.
                if !(neon && (own_neon_code || cfg!(debug_assertions))) {
                    let counts: &[usize] = if cfg!(miri) { &[2] } else { &[2, 3, 33] };
                    for &workers in counts {
                        assert_eq!(predict(l, (w, h), workers), single, "{w}x{h}");
                    }
                }
            }
        });
    }

    /// As in the original, a valid-padding layer on an input smaller than its
    /// filter writes nothing.
    #[test]
    fn cnn_input_smaller_than_the_filter_writes_nothing() {
        let (weights, bias) = ([1.0f32; 75], [0.5f32; 3]);
        let mut l = layer(5, false, &weights, &bias);
        l.pad = PADDING_VALID as u8;
        with_workers(|| {
            for skip in [1, 4] {
                (l.skip_width, l.skip_height) = (skip, skip);
                for size in [(4, 4), (1, 9), (9, 1), (1, 1)] {
                    for workers in [1, 2] {
                        assert!(predict(l, size, workers).is_empty());
                    }
                }
            }
        });
    }

    /// A `BRANCH_COMBINED` copy gives the other branch the size of its layer.
    /// The original predicts such a network, although its
    /// `av1_find_cnn_output_size` does not know the size of the output.
    #[test]
    fn cnn_combined_branch_copy_sets_the_size_of_the_other_branch() {
        let (weights, bias) = ([2.0f32], [0.5f32]);
        let mut cfg = network(layer(1, false, &weights, &bias));
        cfg.num_layers = 2;
        cfg.layer_config[1] = cfg.layer_config[0];
        cfg.layer_config[0].output_num = -1;
        cfg.layer_config[0].branch_copy_type = BRANCH_COMBINED as u8;
        cfg.layer_config[0].branch_config.input_to_branches = 2;
        cfg.layer_config[1].branch = 1;
        let (input, mut out) = ([1.0f32, 2.0, 3.0, 4.0], [0.0f32; 4]);
        let (mut inputs, mut planes) = ([input.as_ptr()], [out.as_mut_ptr()]);
        let (channels, strides) = ([1], [2]);
        let mut multi = CNN_MULTI_OUT {
            num_outputs: 1,
            output_channels: channels.as_ptr(),
            output_strides: strides.as_ptr(),
            output_buffer: planes.as_mut_ptr(),
        };
        let td = CNN_THREAD_DATA {
            num_workers: 1,
            workers: core::ptr::null_mut(),
        };
        let (mut w, mut h, mut c) = (-1, -1, -1);
        // SAFETY: the planes are 2x2, and the one output has one channel.
        unsafe {
            assert!(av1_cnn_predict_c(
                inputs.as_mut_ptr(),
                2,
                2,
                2,
                &raw const *cfg,
                &raw const td,
                &raw mut multi,
            ));
            av1_find_cnn_output_size(2, 2, &raw const *cfg, &raw mut w, &raw mut h, &raw mut c);
        }
        assert_eq!(out, [5.5, 9.5, 13.5, 17.5]);
        assert_eq!((w, h, c), (0, 0, 1));
    }

    /// The AVX2 kernel reads the floats behind the last plane.
    #[test]
    #[should_panic(expected = "cnn tensor too small")]
    fn cnn_kernel_rejects_a_tensor_without_its_tail() {
        let (weights, bias) = ([1.0f32; 4], [0.0f32]);
        let mut l = layer(2, true, &weights, &bias);
        (l.maxpool, l.pad) = (0, PADDING_VALID as u8);
        let cfg = network(l);
        let (input, mut out) = ([0.0f32; 16], [0.0f32; 4]);
        let (mut inputs, mut planes) = ([input.as_ptr()], [out.as_mut_ptr()]);
        let (channels, strides) = ([1], [2]);
        let mut multi = CNN_MULTI_OUT {
            num_outputs: 1,
            output_channels: channels.as_ptr(),
            output_strides: strides.as_ptr(),
            output_buffer: planes.as_mut_ptr(),
        };
        let td = CNN_THREAD_DATA {
            num_workers: 1,
            workers: core::ptr::null_mut(),
        };
        let args = env::PredictArgs {
            in_width: 4,
            in_height: 4,
            in_stride: 4,
            cnn_config: &raw const *cfg,
            thread_data: &raw const td,
            output: &raw mut multi,
        };
        let mut tensor_out = [0.0f32; 4];
        // SAFETY: every pointer covers its 4x4 or 2x2 plane. The tensor must be
        // refused before the kernel runs.
        unsafe {
            let e = env::CnnEnv::new(env::RawCnn::Predict(inputs.as_mut_ptr(), args));
            e.exec_kernel(env::KernelOp::Tensor(
                0,
                safe::ExtConv {
                    input: &input,
                    in_width: 4,
                    in_height: 4,
                    output: &mut tensor_out,
                    mt: false,
                },
            ));
        }
    }

    #[test]
    #[should_panic(expected = "cnn predict null output arrays")]
    fn cnn_env_rejects_null_output_strides() {
        let (weights, bias) = ([1.0f32], [0.0f32]);
        let cfg = network(layer(1, false, &weights, &bias));
        let input = [0.0f32; 4];
        let (mut inputs, channels) = ([input.as_ptr()], [1]);
        let mut multi = CNN_MULTI_OUT {
            num_outputs: 1,
            output_channels: channels.as_ptr(),
            output_strides: core::ptr::null(),
            output_buffer: core::ptr::null_mut(),
        };
        let td = CNN_THREAD_DATA {
            num_workers: 1,
            workers: core::ptr::null_mut(),
        };
        // SAFETY: the null arrays must be refused before they are read.
        unsafe {
            av1_cnn_predict_c(
                inputs.as_mut_ptr(),
                2,
                2,
                2,
                &raw const *cfg,
                &raw const td,
                &raw mut multi,
            );
        }
    }
}
