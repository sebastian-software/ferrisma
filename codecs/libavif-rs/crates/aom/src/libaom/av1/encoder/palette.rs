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

// Ported from upstream/aom/av1/encoder/palette.c.

use core::mem::MaybeUninit;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::plane_extent;
use crate::av1::common::blockd::{av1_get_block_dimensions, block_signals_txsize};
use crate::av1::common::pred_common::av1_get_palette_cache;
use crate::av1::encoder::intra_mode_search::{av1_count_colors, av1_count_colors_highbd};
use crate::av1::encoder::intra_mode_search_utils::{
    intra_mode_info_cost_uv, intra_mode_info_cost_y,
};
use crate::av1::encoder::rdopt_utils::store_winner_mode_stats;
use crate::av1::encoder::tx_search::{
    av1_pick_uniform_tx_size_type_yrd, av1_txfm_uvrd, tx_size_cost,
};
use crate::av1::encoder::types::*;
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ColorCount {
    pub index: i32,
    pub count: i32,
}

pub const AV1_K_MEANS_DIM: i32 = 1;
pub const AV1_K_MEANS_DIM_0: i32 = 2;

#[forbid(unsafe_code)]
mod safe {
    use core::mem::MaybeUninit;

    use super::ColorCount;
    use crate::aom_dsp::aom_dsp_common::{clip_pixel, clip_pixel_highbd};
    use crate::aom_ports::bitops::aom_ceil_log2;
    use crate::av1::common::blockd::av1_allow_palette;
    use crate::av1::common::common_data::{mi_size_high_log2, mi_size_wide_log2};
    use crate::av1::encoder::random::safe::lcg_rand16;
    use crate::av1::encoder::types::{AV1_PROB_COST_SHIFT, RDDIV_BITS};
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) fn remove_duplicates(centroids: &mut [i16]) -> usize {
        if centroids.is_empty() {
            return 0;
        }
        centroids.sort_unstable();
        let mut num_unique = 1usize;
        for i in 1..centroids.len() {
            if centroids[i] != centroids[i - 1] {
                centroids[num_unique] = centroids[i];
                num_unique += 1;
            }
        }
        num_unique
    }

    pub(super) fn delta_encode_cost(colors: &[i32], bit_depth: i32, min_val: i32) -> i32 {
        let num = colors.len();
        if num == 0 {
            return 0;
        }
        let mut bits_cost = bit_depth;
        if num == 1 {
            return bits_cost;
        }
        bits_cost += 2;
        let mut max_delta = 0i32;
        let mut deltas = [0i32; 8];
        let min_bits = bit_depth - 3;
        for i in 1..num {
            let delta = colors[i] - colors[i - 1];
            deltas[i - 1] = delta;
            c_assert!(
                delta >= min_val,
                c"delta >= min_val",
                c"upstream/aom/av1/encoder/palette.c",
                77,
                c"delta_encode_cost"
            );
            if delta > max_delta {
                max_delta = delta;
            }
        }
        let mut bits_per_delta = aom_ceil_log2(max_delta + 1 - min_val).max(min_bits);
        c_assert!(
            bits_per_delta <= bit_depth,
            c"bits_per_delta <= bit_depth",
            c"upstream/aom/av1/encoder/palette.c",
            81,
            c"delta_encode_cost"
        );
        let mut range = (1 << bit_depth) - colors[0] - min_val;
        for &delta in &deltas[..num - 1] {
            bits_cost += bits_per_delta;
            range -= delta;
            bits_per_delta = bits_per_delta.min(aom_ceil_log2(range));
        }
        bits_cost
    }

    pub(super) fn index_color_cache(
        color_cache: &[u16],
        colors: &[u16],
        cache_color_found: &mut [MaybeUninit<u8>],
        out_cache_colors: &mut [MaybeUninit<i32>],
    ) -> i32 {
        if color_cache.is_empty() {
            for (dst, &c) in out_cache_colors.iter_mut().zip(colors.iter()) {
                dst.write(c as i32);
            }
            return colors.len() as i32;
        }
        cache_color_found.fill(MaybeUninit::new(0));
        let mut n_in_cache = 0usize;
        let mut in_cache_flags = [0u8; 8];
        for (i, &cache_color) in color_cache.iter().enumerate() {
            if n_in_cache >= colors.len() {
                break;
            }
            for (j, &c) in colors.iter().enumerate() {
                if c == cache_color {
                    in_cache_flags[j] = 1;
                    cache_color_found[i].write(1);
                    n_in_cache += 1;
                    break;
                }
            }
        }
        let mut j = 0usize;
        for (i, &c) in colors.iter().enumerate() {
            if in_cache_flags[i] == 0 {
                out_cache_colors[j].write(c as i32);
                j += 1;
            }
        }
        c_assert!(
            j == colors.len() - n_in_cache,
            c"j == n_colors - n_in_cache",
            c"upstream/aom/av1/encoder/palette.c",
            115,
            c"av1_index_color_cache"
        );
        j as i32
    }

    fn index_color_cache_out(
        color_cache: &[u16],
        colors: &[u16],
        out_cache_colors: &mut [i32; 8],
    ) -> usize {
        if color_cache.is_empty() {
            for (dst, &c) in out_cache_colors.iter_mut().zip(colors.iter()) {
                *dst = c as i32;
            }
            return colors.len();
        }
        let mut n_in_cache = 0usize;
        let mut in_cache_flags = [0u8; 8];
        for &cache_color in color_cache {
            if n_in_cache >= colors.len() {
                break;
            }
            for (j, &c) in colors.iter().enumerate() {
                if c == cache_color {
                    in_cache_flags[j] = 1;
                    n_in_cache += 1;
                    break;
                }
            }
        }
        let mut j = 0usize;
        for (i, &c) in colors.iter().enumerate() {
            if in_cache_flags[i] == 0 {
                out_cache_colors[j] = c as i32;
                j += 1;
            }
        }
        c_assert!(
            j == colors.len() - n_in_cache,
            c"j == n_colors - n_in_cache",
            c"upstream/aom/av1/encoder/palette.c",
            115,
            c"av1_index_color_cache"
        );
        j
    }

    pub(super) fn get_palette_delta_bits_v(v_colors: &[u16], bit_depth: i32) -> (i32, i32, i32) {
        let max_val = 1 << bit_depth;
        let min_bits = bit_depth - 4;
        let mut max_d = 0i32;
        let mut zero_count = 0i32;
        for pair in v_colors.windows(2) {
            let delta = pair[1] as i32 - pair[0] as i32;
            let v = delta.abs();
            let d = v.min(max_val - v);
            if d > max_d {
                max_d = d;
            }
            if d == 0 {
                zero_count += 1;
            }
        }
        let bits = aom_ceil_log2(max_d + 1).max(min_bits);
        (bits, zero_count, min_bits)
    }

    pub(super) fn palette_color_cost_y(
        pmi: &PALETTE_MODE_INFO,
        color_cache: &[u16],
        bit_depth: i32,
    ) -> i32 {
        let n = pmi.palette_size[0] as usize;
        let mut out_cache_colors = [0i32; 8];
        let n_out =
            index_color_cache_out(color_cache, &pmi.palette_colors[..n], &mut out_cache_colors);
        let total_bits =
            color_cache.len() as i32 + delta_encode_cost(&out_cache_colors[..n_out], bit_depth, 1);
        total_bits * (1 << AV1_PROB_COST_SHIFT)
    }

    pub(super) fn palette_color_cost_uv(
        pmi: &PALETTE_MODE_INFO,
        color_cache: &[u16],
        bit_depth: i32,
    ) -> i32 {
        let n = pmi.palette_size[1] as usize;
        let u_start = PALETTE_MAX_SIZE as usize;
        let v_start = 2 * PALETTE_MAX_SIZE as usize;
        let mut out_cache_colors = [0i32; 8];
        let n_out = index_color_cache_out(
            color_cache,
            &pmi.palette_colors[u_start..u_start + n],
            &mut out_cache_colors,
        );
        let mut total_bits =
            color_cache.len() as i32 + delta_encode_cost(&out_cache_colors[..n_out], bit_depth, 0);
        let (bits_v, zero_count, _min_bits_v) =
            get_palette_delta_bits_v(&pmi.palette_colors[v_start..v_start + n], bit_depth);
        let bits_using_delta = 2 + bit_depth + (bits_v + 1) * (n as i32 - 1) - zero_count;
        let bits_using_raw = bit_depth * n as i32;
        total_bits += 1 + bits_using_delta.min(bits_using_raw);
        total_bits * (1 << AV1_PROB_COST_SHIFT)
    }

    #[inline]
    pub(super) fn copy_to_uninit_u8(dst: &mut [MaybeUninit<u8>], src: &[u8]) {
        dst.write_copy_of_slice(src);
    }

    pub(super) fn extend_palette_color_map(
        color_map: &mut [MaybeUninit<u8>],
        orig_width: usize,
        orig_height: usize,
        new_width: usize,
        new_height: usize,
    ) {
        c_assert!(
            new_width >= orig_width,
            c"new_width >= orig_width",
            c"upstream/aom/av1/encoder/palette.c",
            184,
            c"extend_palette_color_map"
        );
        c_assert!(
            new_height >= orig_height,
            c"new_height >= orig_height",
            c"upstream/aom/av1/encoder/palette.c",
            185,
            c"extend_palette_color_map"
        );
        if new_width == orig_width && new_height == orig_height {
            return;
        }
        for j in (0..orig_height).rev() {
            color_map.copy_within(j * orig_width..j * orig_width + orig_width, j * new_width);
            let pad = color_map[j * new_width + orig_width - 1];
            color_map[j * new_width + orig_width..(j + 1) * new_width].fill(pad);
        }
        let last_row_start = (orig_height - 1) * new_width;
        let last_row_end = last_row_start + new_width;
        for j in orig_height..new_height {
            color_map.copy_within(last_row_start..last_row_end, j * new_width);
        }
    }

    pub(super) fn optimize_palette_colors(
        color_cache: &[u16],
        n_colors: usize,
        stride: usize,
        centroids: &mut [i16],
        bit_depth: i32,
    ) {
        if color_cache.is_empty() {
            return;
        }
        let min_threshold = 4 << (bit_depth - 8);
        let mut i = 0usize;
        while i < n_colors * stride {
            let cur = centroids[i] as i32;
            let mut min_diff = (cur - color_cache[0] as i32).abs();
            let mut idx = 0usize;
            for (j, &c) in color_cache.iter().enumerate().skip(1) {
                let this_diff = (cur - c as i32).abs();
                if this_diff < min_diff {
                    min_diff = this_diff;
                    idx = j;
                }
            }
            if min_diff <= min_threshold {
                centroids[i] = color_cache[idx] as i16;
            }
            i += stride;
        }
    }

    #[inline]
    pub(super) fn write_clipped_y_palette(
        centroids: &[i16],
        palette_colors: &mut [u16; 24],
        use_highbitdepth: bool,
        bit_depth: i32,
    ) {
        if use_highbitdepth {
            for (dst, &c) in palette_colors.iter_mut().zip(centroids.iter()) {
                *dst = clip_pixel_highbd(c as i32, bit_depth);
            }
        } else {
            for (dst, &c) in palette_colors.iter_mut().zip(centroids.iter()) {
                *dst = clip_pixel(c as i32) as u16;
            }
        }
    }

    #[inline]
    pub(super) fn write_clipped_uv_palette(
        centroids: &[i16],
        n: usize,
        palette_colors: &mut [u16; 24],
        use_highbitdepth: bool,
        bit_depth: i32,
    ) {
        for plane in 1..3usize {
            let base = plane * PALETTE_MAX_SIZE as usize;
            for j in 0..n {
                let val = centroids[j * 2 + plane - 1] as i32;
                palette_colors[base + j] = if use_highbitdepth {
                    clip_pixel_highbd(val, bit_depth)
                } else {
                    clip_pixel(val) as u16
                };
            }
        }
    }

    pub(super) fn sort_uv_centroids(centroids: &mut [i16], n: usize) {
        if n <= 1 {
            return;
        }
        let mut i = 0usize;
        while i < 2 * (n - 1) {
            let mut min_idx = i;
            let mut min_val = centroids[i] as i32;
            let mut j = i + 2;
            while j < 2 * n {
                if (centroids[j] as i32) < min_val {
                    min_val = centroids[j] as i32;
                    min_idx = j;
                }
                j += 2;
            }
            if min_idx != i {
                centroids.swap(i, min_idx);
                centroids.swap(i + 1, min_idx + 1);
            }
            i += 2;
        }
    }

    #[inline]
    pub(super) fn calc_rd(rate: i32, rdmult: i32, dist: i64) -> i64 {
        ((rate as i64 * rdmult as i64 + (1 << 9 >> 1) as i64) >> 9)
            + dist * (1 << RDDIV_BITS) as i64
    }

    #[inline]
    pub(super) fn is_iter_over(curr_idx: i32, end_idx: i32, step_size: i32) -> bool {
        c_assert!(
            step_size != 0,
            c"step_size != 0",
            c"upstream/aom/av1/encoder/palette.c",
            327,
            c"is_iter_over"
        );
        if step_size > 0 {
            curr_idx >= end_idx
        } else {
            curr_idx <= end_idx
        }
    }

    #[inline]
    pub(super) fn set_stage2_params(winner: i32, end_n: i32) -> (i32, i32, i32) {
        let min_n = if winner == PALETTE_MIN_SIZE {
            PALETTE_MIN_SIZE + 1
        } else {
            (winner - 1).max(2)
        };
        let max_n = if winner == end_n {
            winner - 1
        } else {
            (winner + 1).min(8)
        };
        let step_size = (max_n - min_n).max(1);
        (min_n, max_n, step_size)
    }

    #[inline]
    pub(super) fn init_linear_centroids_dim1(
        centroids: &mut [i16],
        lower_bound: i32,
        upper_bound: i32,
        n: i32,
    ) {
        for i in 0..n {
            centroids[i as usize] =
                (lower_bound + (2 * i + 1) * (upper_bound - lower_bound) / n / 2) as i16;
        }
    }

    #[inline]
    pub(super) fn init_linear_centroids_dim2(
        centroids: &mut [i16],
        lb_u: i32,
        ub_u: i32,
        lb_v: i32,
        ub_v: i32,
        n: i32,
    ) {
        for i in 0..n {
            centroids[(i * 2) as usize] = (lb_u + (2 * i + 1) * (ub_u - lb_u) / n / 2) as i16;
            centroids[(i * 2 + 1) as usize] = (lb_v + (2 * i + 1) * (ub_v - lb_v) / n / 2) as i16;
        }
    }

    #[inline]
    pub(super) fn adjusted_color_thresh_palette(
        base_thresh: i32,
        use_nonrd_pick_mode: i32,
        increase_color_thresh_palette: bool,
        high_source_sad: i32,
        source_variance: u32,
        color_sensitivity: [u8; 2],
        min_dist_inter_uv: i64,
        bsize: BLOCK_SIZE,
    ) -> i32 {
        let mut thresh = base_thresh;
        if use_nonrd_pick_mode != 0
            && increase_color_thresh_palette
            && high_source_sad != 0
            && source_variance > 50
        {
            let mut norm_color_dist = 0i64;
            if color_sensitivity[0] != 0 || color_sensitivity[1] != 0 {
                norm_color_dist = min_dist_inter_uv
                    >> (mi_size_wide_log2[bsize as usize] as i32
                        + mi_size_high_log2[bsize as usize] as i32);
                if color_sensitivity[0] != 0 && color_sensitivity[1] != 0 {
                    norm_color_dist >>= 1;
                }
            }
            if norm_color_dist < 8000 {
                thresh += 20;
            }
        }
        thresh
    }

    pub(super) fn find_top_colors(count_buf: &[i32], n_colors: usize, top_colors: &mut [i16; 8]) {
        let mut top_color_counts = [ColorCount { index: 0, count: 0 }; 8];
        let mut n_color_count = 0usize;
        for (i, &cnt) in count_buf.iter().enumerate() {
            if cnt > 0 {
                if n_color_count < n_colors {
                    top_color_counts[n_color_count] = ColorCount {
                        index: i as i32,
                        count: cnt,
                    };
                    n_color_count += 1;
                    if n_color_count == n_colors {
                        top_color_counts[..n_colors].sort_unstable_by(|a, b| {
                            b.count.cmp(&a.count).then_with(|| a.index.cmp(&b.index))
                        });
                    }
                } else if cnt > top_color_counts[n_colors - 1].count {
                    let mut j = n_colors - 1;
                    while j >= 1 && cnt > top_color_counts[j - 1].count {
                        j -= 1;
                    }
                    top_color_counts.copy_within(j..n_colors - 1, j + 1);
                    top_color_counts[j] = ColorCount {
                        index: i as i32,
                        count: cnt,
                    };
                }
            }
        }
        c_assert!(
            n_color_count == n_colors,
            c"n_color_count == n_colors",
            c"upstream/aom/av1/encoder/palette.c",
            533,
            c"find_top_colors"
        );
        for i in 0..n_colors {
            top_colors[i] = top_color_counts[i].index as i16;
        }
    }

    pub(super) fn calc_indices_dim1(
        data: &[i16],
        centroids: &[i16],
        indices: &mut [MaybeUninit<u8>],
        mut dist: Option<&mut i64>,
    ) {
        let mut total_dist = 0i64;
        let c0 = centroids[0] as i32;
        let rest = &centroids[1..];
        for (&val, out_idx) in data.iter().zip(indices.iter_mut()) {
            let v = val as i32;
            let mut min_dist = (v - c0).abs();
            let mut best = 0u8;
            for (j, &c) in rest.iter().enumerate() {
                let d = (v - c as i32).abs();
                if d < min_dist {
                    min_dist = d;
                    best = (j + 1) as u8;
                }
            }
            out_idx.write(best);
            if dist.is_some() {
                total_dist += (min_dist * min_dist) as i64;
            }
        }
        if let Some(d_out) = dist.as_deref_mut() {
            *d_out = total_dist;
        }
    }

    fn calc_indices_dim1_init(data: &[i16], centroids: &[i16], indices: &mut [u8]) -> i64 {
        let mut total_dist = 0i64;
        let c0 = centroids[0] as i32;
        let rest = &centroids[1..];
        for (&val, out_idx) in data.iter().zip(indices.iter_mut()) {
            let v = val as i32;
            let mut min_dist = (v - c0).abs();
            let mut best = 0u8;
            for (j, &c) in rest.iter().enumerate() {
                let d = (v - c as i32).abs();
                if d < min_dist {
                    min_dist = d;
                    best = (j + 1) as u8;
                }
            }
            *out_idx = best;
            total_dist += (min_dist * min_dist) as i64;
        }
        total_dist
    }

    fn calc_centroids_dim1(data: &[i16], centroids: &mut [i16], indices: &[u8]) {
        let n = data.len();
        let k = centroids.len();
        let mut count = [0i32; 8];
        let mut centroids_sum = [0i32; 8];
        let mut rand_state = data[0] as u32;
        c_assert!(
            n <= 32768,
            c"n <= 32768",
            c"upstream/aom/av1/encoder/k_means_template.h",
            79,
            c"calc_centroids_dim1"
        );
        for (&idx_u8, &val) in indices.iter().zip(data.iter()) {
            let index = idx_u8 as usize;
            c_assert!(
                index < k,
                c"index < k",
                c"upstream/aom/av1/encoder/k_means_template.h",
                84,
                c"calc_centroids_dim1"
            );
            count[index] += 1;
            centroids_sum[index] += val as i32;
        }
        for i in 0..k {
            if count[i] == 0 {
                let pick = (lcg_rand16(&mut rand_state).wrapping_rem(n as u32)) as usize;
                centroids[i] = data[pick];
            } else {
                centroids[i] = ((centroids_sum[i] + (count[i] >> 1)) / count[i]) as i16;
            }
        }
    }

    pub(super) fn k_means_dim1_after_init(
        data: &[i16],
        centroids: &mut [i16],
        indices: &mut [u8],
        indices_tmp: &mut [u8],
        mut this_dist: i64,
        max_itr: i32,
    ) {
        let k = centroids.len();
        let mut centroids_tmp = [0i16; 8];
        let mut l = 0usize;
        let mut best_l = 0usize;
        let mut i = 0;
        while i < max_itr {
            let prev_dist = this_dist;
            let prev_l = l;
            l = 1 - l;
            let unchanged = if l == 1 {
                calc_centroids_dim1(data, &mut centroids_tmp[..k], indices);
                centroids_tmp[..k] == *centroids
            } else {
                calc_centroids_dim1(data, centroids, indices_tmp);
                *centroids == centroids_tmp[..k]
            };
            if unchanged {
                break;
            }
            this_dist = if l == 1 {
                calc_indices_dim1_init(data, &centroids_tmp[..k], indices_tmp)
            } else {
                calc_indices_dim1_init(data, centroids, indices)
            };
            if this_dist > prev_dist {
                best_l = prev_l;
                break;
            }
            i += 1;
        }
        if i == max_itr {
            best_l = l;
        }
        if best_l != 0 {
            centroids.copy_from_slice(&centroids_tmp[..k]);
            indices.copy_from_slice(indices_tmp);
        }
    }

    pub(super) fn calc_indices_dim2(
        data: &[i16],
        centroids: &[i16],
        indices: &mut [MaybeUninit<u8>],
        mut dist: Option<&mut i64>,
    ) {
        let mut total_dist = 0i64;
        let c0_0 = centroids[0] as i32;
        let c0_1 = centroids[1] as i32;
        let rest = &centroids[2..];
        for (pair, out_idx) in data.chunks_exact(2).zip(indices.iter_mut()) {
            let p0 = pair[0] as i32;
            let p1 = pair[1] as i32;
            let d0 = p0 - c0_0;
            let d1 = p1 - c0_1;
            let mut min_dist = d0 * d0 + d1 * d1;
            let mut best = 0u8;
            for (j, cp) in rest.chunks_exact(2).enumerate() {
                let dd0 = p0 - cp[0] as i32;
                let dd1 = p1 - cp[1] as i32;
                let d = dd0 * dd0 + dd1 * dd1;
                if d < min_dist {
                    min_dist = d;
                    best = (j + 1) as u8;
                }
            }
            out_idx.write(best);
            if dist.is_some() {
                total_dist += min_dist as i64;
            }
        }
        if let Some(d_out) = dist.as_deref_mut() {
            *d_out = total_dist;
        }
    }

    fn calc_indices_dim2_init(data: &[i16], centroids: &[i16], indices: &mut [u8]) -> i64 {
        let mut total_dist = 0i64;
        let c0_0 = centroids[0] as i32;
        let c0_1 = centroids[1] as i32;
        let rest = &centroids[2..];
        for (pair, out_idx) in data.chunks_exact(2).zip(indices.iter_mut()) {
            let p0 = pair[0] as i32;
            let p1 = pair[1] as i32;
            let d0 = p0 - c0_0;
            let d1 = p1 - c0_1;
            let mut min_dist = d0 * d0 + d1 * d1;
            let mut best = 0u8;
            for (j, cp) in rest.chunks_exact(2).enumerate() {
                let dd0 = p0 - cp[0] as i32;
                let dd1 = p1 - cp[1] as i32;
                let d = dd0 * dd0 + dd1 * dd1;
                if d < min_dist {
                    min_dist = d;
                    best = (j + 1) as u8;
                }
            }
            *out_idx = best;
            total_dist += min_dist as i64;
        }
        total_dist
    }

    fn calc_centroids_dim2(data: &[i16], centroids: &mut [i16], indices: &[u8]) {
        let n = indices.len();
        let k = centroids.len() / 2;
        let mut count = [0i32; 8];
        let mut centroids_sum = [0i32; 16];
        let mut rand_state = data[0] as u32;
        c_assert!(
            n <= 32768,
            c"n <= 32768",
            c"upstream/aom/av1/encoder/k_means_template.h",
            79,
            c"calc_centroids_dim2"
        );
        for (&idx_u8, pair) in indices.iter().zip(data.chunks_exact(2)) {
            let index = idx_u8 as usize;
            c_assert!(
                index < k,
                c"index < k",
                c"upstream/aom/av1/encoder/k_means_template.h",
                84,
                c"calc_centroids_dim2"
            );
            count[index] += 1;
            centroids_sum[index * 2] += pair[0] as i32;
            centroids_sum[index * 2 + 1] += pair[1] as i32;
        }
        for i in 0..k {
            if count[i] == 0 {
                let pick = (lcg_rand16(&mut rand_state).wrapping_rem(n as u32)) as usize;
                centroids[i * 2] = data[pick * 2];
                centroids[i * 2 + 1] = data[pick * 2 + 1];
            } else {
                centroids[i * 2] = ((centroids_sum[i * 2] + (count[i] >> 1)) / count[i]) as i16;
                centroids[i * 2 + 1] =
                    ((centroids_sum[i * 2 + 1] + (count[i] >> 1)) / count[i]) as i16;
            }
        }
    }

    pub(super) fn k_means_dim2_after_init(
        data: &[i16],
        centroids: &mut [i16],
        indices: &mut [u8],
        indices_tmp: &mut [u8],
        mut this_dist: i64,
        max_itr: i32,
    ) {
        let k2 = centroids.len();
        let mut centroids_tmp = [0i16; 16];
        let mut l = 0usize;
        let mut best_l = 0usize;
        let mut i = 0;
        while i < max_itr {
            let prev_dist = this_dist;
            let prev_l = l;
            l = 1 - l;
            let unchanged = if l == 1 {
                calc_centroids_dim2(data, &mut centroids_tmp[..k2], indices);
                centroids_tmp[..k2] == *centroids
            } else {
                calc_centroids_dim2(data, centroids, indices_tmp);
                *centroids == centroids_tmp[..k2]
            };
            if unchanged {
                break;
            }
            this_dist = if l == 1 {
                calc_indices_dim2_init(data, &centroids_tmp[..k2], indices_tmp)
            } else {
                calc_indices_dim2_init(data, centroids, indices)
            };
            if this_dist > prev_dist {
                best_l = prev_l;
                break;
            }
            i += 1;
        }
        if i == max_itr {
            best_l = l;
        }
        if best_l != 0 {
            centroids.copy_from_slice(&centroids_tmp[..k2]);
            indices.copy_from_slice(indices_tmp);
        }
    }

    #[inline]
    fn with_kmeans_scratch(n_u: usize, f: impl FnOnce(&mut [u8], &mut [u8])) {
        if n_u <= 64 {
            let mut idx = [0u8; 64];
            let mut idx_tmp = [0u8; 64];
            f(&mut idx[..n_u], &mut idx_tmp[..n_u]);
        } else if n_u <= 256 {
            let mut idx = [0u8; 256];
            let mut idx_tmp = [0u8; 256];
            f(&mut idx[..n_u], &mut idx_tmp[..n_u]);
        } else if n_u <= 1024 {
            let mut idx = [0u8; 1024];
            let mut idx_tmp = [0u8; 1024];
            f(&mut idx[..n_u], &mut idx_tmp[..n_u]);
        } else {
            let mut idx = [0u8; 4096];
            let mut idx_tmp = [0u8; 4096];
            f(&mut idx[..n_u], &mut idx_tmp[..n_u]);
        }
    }

    pub(super) fn run_k_means_dim1(data: &[i16], centroids: &mut [i16], max_itr: i32) {
        c_assert!(
            data.len() <= 64 * 64,
            c"n <= MAX_PALETTE_BLOCK_WIDTH * MAX_PALETTE_BLOCK_HEIGHT",
            c"upstream/aom/av1/encoder/k_means_template.h",
            115,
            c"av1_k_means_dim1"
        );
        with_kmeans_scratch(data.len(), |idx, idx_tmp| {
            let init_dist = calc_indices_dim1_init(data, centroids, idx);
            k_means_dim1_after_init(data, centroids, idx, idx_tmp, init_dist, max_itr);
        });
    }

    pub(super) fn run_k_means_dim2(data: &[i16], centroids: &mut [i16], max_itr: i32) {
        let n_u = data.len() / 2;
        c_assert!(
            n_u <= 64 * 64,
            c"n <= MAX_PALETTE_BLOCK_WIDTH * MAX_PALETTE_BLOCK_HEIGHT",
            c"upstream/aom/av1/encoder/k_means_template.h",
            115,
            c"av1_k_means_dim2"
        );
        with_kmeans_scratch(n_u, |idx, idx_tmp| {
            let init_dist = calc_indices_dim2_init(data, centroids, idx);
            k_means_dim2_after_init(data, centroids, idx, idx_tmp, init_dist, max_itr);
        });
    }

    pub(super) struct PalMeta {
        pub allow_sct: i32,
        pub is_hbd: bool,
        pub bit_depth: i32,
        pub bw: usize,
        pub bh: usize,
        pub rows: usize,
        pub cols: usize,
        pub rdmult: i32,
        pub color_palette_thresh: i32,
        pub use_nonrd_pick_mode: i32,
        pub inc_color_thresh: bool,
        pub high_source_sad: i32,
        pub source_variance: u32,
        pub color_sensitivity: [u8; 2],
        pub min_dist_inter_uv: i64,
        pub prune_luma_level: i32,
        pub prune_search_level: i32,
        pub early_term_chroma: bool,
    }

    impl PalMeta {
        /// Block size in samples: `(width, height, visible rows, visible columns)`.
        pub(super) fn set_dims(&mut self, dims: (usize, usize, usize, usize)) {
            (self.bw, self.bh, self.rows, self.cols) = dims;
        }

        pub(super) fn set_frame(
            &mut self,
            allow_sct: i32,
            seq: &SequenceHeader,
            sf: &super::SPEED_FEATURES,
            high_source_sad: i32,
        ) {
            self.allow_sct = allow_sct;
            self.is_hbd = seq.use_highbitdepth != 0;
            self.bit_depth = seq.bit_depth as i32;
            self.use_nonrd_pick_mode = sf.rt_sf.use_nonrd_pick_mode;
            self.inc_color_thresh = sf.rt_sf.increase_color_thresh_palette;
            self.high_source_sad = high_source_sad;
            self.prune_luma_level = sf.intra_sf.prune_luma_palette_size_search_level;
            self.prune_search_level = sf.intra_sf.prune_palette_search_level;
            self.early_term_chroma = sf.intra_sf.early_term_chroma_palette_size_search != 0;
        }
    }

    pub(super) enum PalFfi<'a> {
        ReadMbmiState(&'a mut (BLOCK_SIZE, bool, PALETTE_MODE_INFO)),
        ReadMeta(i32, BLOCK_SIZE, &'a mut PalMeta),
        SetPaletteY(&'a [u16]),
        SetPaletteUV(&'a [u16; 24], usize),
        PrepareIntraY,
        PrepareIntraUV,
        RestoreBestY,
        BestPaletteSizeUv,
        CountColorsY(
            i32,
            i32,
            bool,
            i32,
            &'a mut [i32],
            &'a mut [MaybeUninit<i32>; 256],
            &'a mut (i32, i32),
        ),
        CountColorsUV(
            i32,
            i32,
            bool,
            i32,
            &'a mut [MaybeUninit<i32>; 256],
            Option<&'a mut [MaybeUninit<i32>; 4096]>,
            &'a mut (i32, i32, i32, i32),
        ),
        FillYData(usize, usize, bool, &'a mut [i16], &'a mut (i32, i32)),
        FillUVData(
            usize,
            usize,
            bool,
            &'a mut [i16],
            Option<&'a mut (i32, i32, i32, i32)>,
        ),
        GetCache(i32, &'a mut [u16; 16]),
        IntraCostY,
        PickUniformTxY(i64, &'a mut RD_STATS, &'a mut i32),
        StoreWinnerY(i64),
        CommitBestY(i32, i32, i64, u8),
        IntraCostUV,
        TxfmUvRd(i64, &'a mut RD_STATS),
        CommitBestUV(i32, i32, i64, u8),
        CopyBestToMap,
    }

    pub(super) trait PaletteOps {
        fn with_color_map(&mut self, f: impl FnOnce(&mut [MaybeUninit<u8>]));
        fn ffi(&mut self, op: PalFfi<'_>) -> i32;
    }

    pub(super) struct PaletteYConfig {
        pub rows: usize,
        pub cols: usize,
        pub block_width: usize,
        pub block_height: usize,
        pub bit_depth: i32,
        pub use_hbd: bool,
        pub rdmult: i32,
        pub prune_luma_level: i32,
        pub prune_search_level: i32,
    }

    fn palette_rd_y_safe(
        ops: &mut impl PaletteOps,
        cfg: &PaletteYConfig,
        data: &[i16],
        color_cache: &[u16],
        centroids: &mut [i16],
        best_rd: &mut i64,
        do_header_rd_based_gating: bool,
        beat_best_palette_rd: Option<&mut bool>,
        mut do_header_rd_based_breakout: Option<&mut bool>,
    ) {
        if let Some(breakout) = do_header_rd_based_breakout.as_deref_mut() {
            *breakout = false;
        }
        optimize_palette_colors(color_cache, centroids.len(), 1, centroids, cfg.bit_depth);
        let num_unique = remove_duplicates(centroids);
        if (num_unique as i32) < PALETTE_MIN_SIZE {
            return;
        }

        let mut palette_colors = [0u16; 24];
        write_clipped_y_palette(
            &centroids[..num_unique],
            &mut palette_colors,
            cfg.use_hbd,
            cfg.bit_depth,
        );
        ops.ffi(PalFfi::SetPaletteY(&palette_colors[..num_unique]));

        let n_pts = cfg.rows * cfg.cols;
        let unique_centroids = &centroids[..num_unique];
        ops.with_color_map(|map_uninit| {
            calc_indices_dim1(data, unique_centroids, &mut map_uninit[..n_pts], None);
            extend_palette_color_map(
                map_uninit,
                cfg.cols,
                cfg.rows,
                cfg.block_width,
                cfg.block_height,
            );
        });

        let mut tokenonly_rd_stats = RD_STATS {
            rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
            zero_rate: 0,
        };
        let mut tx_size_adj = 0i32;
        let this_rate = if do_header_rd_based_gating {
            c_assert!(
                do_header_rd_based_breakout.is_some(),
                c"do_header_rd_based_breakout != NULL",
                c"upstream/aom/av1/encoder/palette.c",
                272,
                c"palette_rd_y"
            );
            let palette_mode_rate = ops.ffi(PalFfi::IntraCostY);
            let header_rd = calc_rd(palette_mode_rate, cfg.rdmult, 0);
            let header_rd_shift = i32::from(cfg.prune_luma_level == 1);
            if (header_rd >> header_rd_shift) > *best_rd {
                if let Some(breakout) = do_header_rd_based_breakout {
                    *breakout = true;
                }
                return;
            }
            ops.ffi(PalFfi::PickUniformTxY(
                *best_rd,
                &mut tokenonly_rd_stats,
                &mut tx_size_adj,
            ));
            if tokenonly_rd_stats.rate == i32::MAX {
                return;
            }
            tokenonly_rd_stats.rate + palette_mode_rate
        } else {
            ops.ffi(PalFfi::PickUniformTxY(
                *best_rd,
                &mut tokenonly_rd_stats,
                &mut tx_size_adj,
            ));
            if tokenonly_rd_stats.rate == i32::MAX {
                return;
            }
            let mode_cost = ops.ffi(PalFfi::IntraCostY);
            tokenonly_rd_stats.rate + mode_cost
        };

        let this_rd = calc_rd(this_rate, cfg.rdmult, tokenonly_rd_stats.dist);
        tokenonly_rd_stats.rate -= tx_size_adj;
        ops.ffi(PalFfi::StoreWinnerY(this_rd));
        if this_rd < *best_rd {
            *best_rd = this_rd;
            ops.ffi(PalFfi::CommitBestY(
                this_rate,
                tokenonly_rd_stats.rate,
                tokenonly_rd_stats.dist,
                tokenonly_rd_stats.skip_txfm,
            ));
            if let Some(beat) = beat_best_palette_rd {
                *beat = true;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn perform_top_color_palette_search_safe(
        ops: &mut impl PaletteOps,
        cfg: &PaletteYConfig,
        data: &[i16],
        color_cache: &[u16],
        top_colors: &[i16; 8],
        start_n: i32,
        end_n: i32,
        step_size: i32,
        do_header_rd_based_gating: bool,
        best_rd: &mut i64,
        last_n_searched: &mut i32,
    ) -> i32 {
        c_assert!(
            !(step_size < 0) || start_n > end_n,
            c"IMPLIES(step_size < 0, start_n > end_n)",
            c"upstream/aom/av1/encoder/palette.c",
            348,
            c"perform_top_color_palette_search"
        );
        c_assert!(
            !(step_size > 0) || start_n < end_n,
            c"IMPLIES(step_size > 0, start_n < end_n)",
            c"upstream/aom/av1/encoder/palette.c",
            350,
            c"perform_top_color_palette_search"
        );
        let mut centroids = [0i16; 8];
        let mut n = start_n;
        let mut top_color_winner = end_n;
        while !is_iter_over(n, end_n, step_size) {
            let mut beat_best_palette_rd = false;
            let mut do_header_rd_based_breakout = false;
            let n_u = n as usize;
            centroids[..n_u].copy_from_slice(&top_colors[..n_u]);
            palette_rd_y_safe(
                ops,
                cfg,
                data,
                color_cache,
                &mut centroids[..n_u],
                best_rd,
                do_header_rd_based_gating,
                Some(&mut beat_best_palette_rd),
                Some(&mut do_header_rd_based_breakout),
            );
            *last_n_searched = n;
            if do_header_rd_based_breakout {
                *last_n_searched = end_n;
                break;
            }
            if beat_best_palette_rd {
                top_color_winner = n;
            } else if cfg.prune_search_level == 2 {
                return top_color_winner;
            }
            n += step_size;
        }
        top_color_winner
    }

    #[allow(clippy::too_many_arguments)]
    fn perform_k_means_palette_search_safe(
        ops: &mut impl PaletteOps,
        cfg: &PaletteYConfig,
        data: &[i16],
        color_cache: &[u16],
        lower_bound: i32,
        upper_bound: i32,
        start_n: i32,
        end_n: i32,
        step_size: i32,
        do_header_rd_based_gating: bool,
        best_rd: &mut i64,
        last_n_searched: &mut i32,
    ) -> i32 {
        c_assert!(
            !(step_size < 0) || start_n > end_n,
            c"IMPLIES(step_size < 0, start_n > end_n)",
            c"upstream/aom/av1/encoder/palette.c",
            397,
            c"perform_k_means_palette_search"
        );
        c_assert!(
            !(step_size > 0) || start_n < end_n,
            c"IMPLIES(step_size > 0, start_n < end_n)",
            c"upstream/aom/av1/encoder/palette.c",
            399,
            c"perform_k_means_palette_search"
        );
        const MAX_ITR: i32 = 50;
        let mut centroids = [0i16; 8];
        let mut n = start_n;
        let mut top_color_winner = end_n;
        while !is_iter_over(n, end_n, step_size) {
            let mut beat_best_palette_rd = false;
            let mut do_header_rd_based_breakout = false;
            let n_u = n as usize;
            init_linear_centroids_dim1(&mut centroids[..n_u], lower_bound, upper_bound, n);
            run_k_means_dim1(data, &mut centroids[..n_u], MAX_ITR);
            palette_rd_y_safe(
                ops,
                cfg,
                data,
                color_cache,
                &mut centroids[..n_u],
                best_rd,
                do_header_rd_based_gating,
                Some(&mut beat_best_palette_rd),
                Some(&mut do_header_rd_based_breakout),
            );
            *last_n_searched = n;
            if do_header_rd_based_breakout {
                *last_n_searched = end_n;
                break;
            }
            if beat_best_palette_rd {
                top_color_winner = n;
            } else if cfg.prune_search_level == 2 {
                return top_color_winner;
            }
            n += step_size;
        }
        top_color_winner
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn search_palette_y_safe(
        ops: &mut impl PaletteOps,
        cfg: &PaletteYConfig,
        data: &[i16],
        color_cache: &[u16],
        count_slice: &[i32],
        colors: i32,
        lower_bound: i32,
        upper_bound: i32,
        best_rd: &mut i64,
    ) {
        let mut top_colors = [0i16; 8];
        find_top_colors(count_slice, colors.min(8) as usize, &mut top_colors);
        let do_header_rd_based_gating = cfg.prune_luma_level != 0;
        let mut unused = 0i32;

        if cfg.prune_search_level == 1 && colors > PALETTE_MIN_SIZE {
            const START_N_LUT: [u8; 9] = [0, 0, 0, 3, 3, 2, 3, 3, 2];
            const STEP_SIZE_LUT: [u8; 9] = [0, 0, 0, 3, 3, 3, 3, 3, 3];
            let max_n = colors.min(8);
            let min_n = START_N_LUT[max_n as usize] as i32;
            let step_size = STEP_SIZE_LUT[max_n as usize] as i32;
            c_assert!(
                min_n >= 2,
                c"min_n >= PALETTE_MIN_SIZE",
                c"upstream/aom/av1/encoder/palette.c",
                656,
                c"av1_rd_pick_palette_intra_sby"
            );
            let top_color_winner = perform_top_color_palette_search_safe(
                ops,
                cfg,
                data,
                color_cache,
                &top_colors,
                min_n,
                max_n + 1,
                step_size,
                do_header_rd_based_gating,
                best_rd,
                &mut unused,
            );
            if top_color_winner <= max_n {
                let (s2_min, s2_max, s2_step) = set_stage2_params(top_color_winner, max_n);
                perform_top_color_palette_search_safe(
                    ops,
                    cfg,
                    data,
                    color_cache,
                    &top_colors,
                    s2_min,
                    s2_max + 1,
                    s2_step,
                    false,
                    best_rd,
                    &mut unused,
                );
            }
            let k_means_winner = perform_k_means_palette_search_safe(
                ops,
                cfg,
                data,
                color_cache,
                lower_bound,
                upper_bound,
                min_n,
                max_n + 1,
                step_size,
                do_header_rd_based_gating,
                best_rd,
                &mut unused,
            );
            if k_means_winner <= max_n {
                let (s2_min, s2_max, s2_step) = set_stage2_params(k_means_winner, max_n);
                perform_k_means_palette_search_safe(
                    ops,
                    cfg,
                    data,
                    color_cache,
                    lower_bound,
                    upper_bound,
                    s2_min,
                    s2_max + 1,
                    s2_step,
                    false,
                    best_rd,
                    &mut unused,
                );
            }
        } else {
            let max_n = colors.min(8);
            let min_n = PALETTE_MIN_SIZE;
            let mut last_n_searched = min_n;
            perform_top_color_palette_search_safe(
                ops,
                cfg,
                data,
                color_cache,
                &top_colors,
                min_n,
                max_n + 1,
                1,
                do_header_rd_based_gating,
                best_rd,
                &mut last_n_searched,
            );
            if last_n_searched < max_n {
                perform_top_color_palette_search_safe(
                    ops,
                    cfg,
                    data,
                    color_cache,
                    &top_colors,
                    max_n,
                    last_n_searched,
                    -1,
                    false,
                    best_rd,
                    &mut unused,
                );
            }
            if colors == PALETTE_MIN_SIZE {
                c_assert!(
                    colors == 2,
                    c"colors == 2",
                    c"upstream/aom/av1/encoder/palette.c",
                    725,
                    c"av1_rd_pick_palette_intra_sby"
                );
                let mut centroids = [lower_bound as i16, upper_bound as i16];
                palette_rd_y_safe(
                    ops,
                    cfg,
                    data,
                    color_cache,
                    &mut centroids,
                    best_rd,
                    false,
                    None,
                    None,
                );
            } else {
                last_n_searched = min_n;
                perform_k_means_palette_search_safe(
                    ops,
                    cfg,
                    data,
                    color_cache,
                    lower_bound,
                    upper_bound,
                    min_n,
                    max_n + 1,
                    1,
                    do_header_rd_based_gating,
                    best_rd,
                    &mut last_n_searched,
                );
                if last_n_searched < max_n {
                    perform_k_means_palette_search_safe(
                        ops,
                        cfg,
                        data,
                        color_cache,
                        lower_bound,
                        upper_bound,
                        max_n,
                        last_n_searched,
                        -1,
                        false,
                        best_rd,
                        &mut unused,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn search_palette_uv_safe(
        ops: &mut impl PaletteOps,
        data: &[i16],
        color_cache: &[u16],
        rows: usize,
        cols: usize,
        block_width: usize,
        block_height: usize,
        bounds: (i32, i32, i32, i32),
        max_colors: i32,
        is_hbd: bool,
        bit_depth: i32,
        rdmult: i32,
        early_term: bool,
        best_rd: &mut i64,
    ) {
        const MAX_ITR: i32 = 50;
        let (lb_u, ub_u, lb_v, ub_v) = bounds;
        let n_pts = rows * cols;
        let mut centroids = [0i16; 16];
        let mut tokenonly_rd_stats = RD_STATS {
            rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
            zero_rate: 0,
        };

        for n in PALETTE_MIN_SIZE..=max_colors {
            let n_u = n as usize;
            init_linear_centroids_dim2(&mut centroids, lb_u, ub_u, lb_v, ub_v, n);
            run_k_means_dim2(data, &mut centroids[..n_u * 2], MAX_ITR);
            optimize_palette_colors(color_cache, n_u, 2, &mut centroids, bit_depth);
            sort_uv_centroids(&mut centroids, n_u);

            let cent_slice = &centroids[..n_u * 2];
            ops.with_color_map(|map_uninit| {
                calc_indices_dim2(data, cent_slice, &mut map_uninit[..n_pts], None);
                extend_palette_color_map(map_uninit, cols, rows, block_width, block_height);
            });

            let mut palette_colors = [0u16; 24];
            write_clipped_uv_palette(&centroids, n_u, &mut palette_colors, is_hbd, bit_depth);
            ops.ffi(PalFfi::SetPaletteUV(&palette_colors, n_u));

            let this_rate = if early_term {
                let palette_mode_rate = ops.ffi(PalFfi::IntraCostUV);
                let header_rd = calc_rd(palette_mode_rate, rdmult, 0);
                if header_rd >= *best_rd {
                    break;
                }
                ops.ffi(PalFfi::TxfmUvRd(*best_rd, &mut tokenonly_rd_stats));
                if tokenonly_rd_stats.rate == i32::MAX {
                    continue;
                }
                tokenonly_rd_stats.rate + palette_mode_rate
            } else {
                ops.ffi(PalFfi::TxfmUvRd(*best_rd, &mut tokenonly_rd_stats));
                if tokenonly_rd_stats.rate == i32::MAX {
                    continue;
                }
                let mode_cost = ops.ffi(PalFfi::IntraCostUV);
                tokenonly_rd_stats.rate + mode_cost
            };

            let this_rd = calc_rd(this_rate, rdmult, tokenonly_rd_stats.dist);
            if this_rd < *best_rd {
                *best_rd = this_rd;
                ops.ffi(PalFfi::CommitBestUV(
                    this_rate,
                    tokenonly_rd_stats.rate,
                    tokenonly_rd_stats.dist,
                    tokenonly_rd_stats.skip_txfm,
                ));
            }
        }
    }

    fn empty_pal_meta() -> PalMeta {
        PalMeta {
            allow_sct: 0,
            is_hbd: false,
            bit_depth: 8,
            bw: 0,
            bh: 0,
            rows: 0,
            cols: 0,
            rdmult: 0,
            color_palette_thresh: 0,
            use_nonrd_pick_mode: 0,
            inc_color_thresh: false,
            high_source_sad: 0,
            source_variance: 0,
            color_sensitivity: [0; 2],
            min_dist_inter_uv: 0,
            prune_luma_level: 0,
            prune_search_level: 0,
            early_term_chroma: false,
        }
    }

    pub(super) fn rd_pick_palette_intra_sby_safe(
        ops: &mut impl PaletteOps,
        kmeans_data: &mut [i16; 8192],
        bsize: BLOCK_SIZE,
        best_rd: &mut i64,
    ) {
        let mut mbmi_st = (
            BLOCK_4X4,
            false,
            PALETTE_MODE_INFO {
                palette_colors: [0; 24],
                palette_size: [0; 2],
            },
        );
        ops.ffi(PalFfi::ReadMbmiState(&mut mbmi_st));
        let is_inter = mbmi_st.1;
        c_assert!(
            !is_inter,
            c"!is_inter_block(mbmi)",
            c"upstream/aom/av1/encoder/palette.c",
            547,
            c"av1_rd_pick_palette_intra_sby"
        );
        let mut meta = empty_pal_meta();
        ops.ffi(PalFfi::ReadMeta(0, bsize, &mut meta));
        c_assert!(
            av1_allow_palette(meta.allow_sct, bsize) != 0,
            c"av1_allow_palette(cpi->common.features.allow_screen_content_tools, bsize)",
            c"upstream/aom/av1/encoder/palette.c",
            549,
            c"av1_rd_pick_palette_intra_sby"
        );
        let mut counts = (0i32, 0i32);
        let mut count_buf_8 = [0i32; 256];
        let mut count_buf_hbd = if meta.is_hbd {
            Some([0i32; 4096])
        } else {
            None
        };
        let count_slice: &mut [i32] = match &mut count_buf_hbd {
            Some(b) => &mut b[..1usize << meta.bit_depth],
            None => &mut count_buf_8[..256],
        };
        let mut cb8_tmp = [MaybeUninit::<i32>::uninit(); 256];
        ops.ffi(PalFfi::CountColorsY(
            meta.rows as i32,
            meta.cols as i32,
            meta.is_hbd,
            meta.bit_depth,
            count_slice,
            &mut cb8_tmp,
            &mut counts,
        ));
        let (colors, colors_threshold) = counts;
        let color_thresh = adjusted_color_thresh_palette(
            meta.color_palette_thresh,
            meta.use_nonrd_pick_mode,
            meta.inc_color_thresh,
            meta.high_source_sad,
            meta.source_variance,
            meta.color_sensitivity,
            meta.min_dist_inter_uv,
            bsize,
        );
        if colors_threshold > 1 && colors_threshold <= color_thresh {
            let mut bounds = (0i32, 0i32);
            let n_pts = meta.rows * meta.cols;
            ops.ffi(PalFfi::FillYData(
                meta.rows,
                meta.cols,
                meta.is_hbd,
                &mut kmeans_data[..n_pts],
                &mut bounds,
            ));
            ops.ffi(PalFfi::PrepareIntraY);
            let mut color_cache = [0u16; 16];
            let n_cache = ops.ffi(PalFfi::GetCache(0, &mut color_cache)) as usize;
            let cfg = PaletteYConfig {
                rows: meta.rows,
                cols: meta.cols,
                block_width: meta.bw,
                block_height: meta.bh,
                bit_depth: meta.bit_depth,
                use_hbd: meta.is_hbd,
                rdmult: meta.rdmult,
                prune_luma_level: meta.prune_luma_level,
                prune_search_level: meta.prune_search_level,
            };
            search_palette_y_safe(
                ops,
                &cfg,
                &kmeans_data[..n_pts],
                &color_cache[..n_cache],
                count_slice,
                colors,
                bounds.0,
                bounds.1,
                best_rd,
            );
        }
        ops.ffi(PalFfi::RestoreBestY);
    }

    pub(super) fn rd_pick_palette_intra_sbuv_safe(
        ops: &mut impl PaletteOps,
        kmeans_data: &mut [i16; 8192],
        best_rd: &mut i64,
    ) {
        let mut mbmi_st = (
            BLOCK_4X4,
            false,
            PALETTE_MODE_INFO {
                palette_colors: [0; 24],
                palette_size: [0; 2],
            },
        );
        ops.ffi(PalFfi::ReadMbmiState(&mut mbmi_st));
        let (bsize, is_inter) = (mbmi_st.0, mbmi_st.1);
        c_assert!(
            !is_inter,
            c"!is_inter_block(mbmi)",
            c"upstream/aom/av1/encoder/palette.c",
            772,
            c"av1_rd_pick_palette_intra_sbuv"
        );
        let mut meta = empty_pal_meta();
        ops.ffi(PalFfi::ReadMeta(1, bsize, &mut meta));
        c_assert!(
            av1_allow_palette(meta.allow_sct, bsize) != 0,
            c"av1_allow_palette(cpi->common.features.allow_screen_content_tools, mbmi->bsize)",
            c"upstream/aom/av1/encoder/palette.c",
            774,
            c"av1_rd_pick_palette_intra_sbuv"
        );
        ops.ffi(PalFfi::PrepareIntraUV);
        let mut uv_counts = (0i32, 0i32, 0i32, 0i32);
        let mut cb8_uv = [MaybeUninit::<i32>::uninit(); 256];
        let mut cbh_uv = if meta.is_hbd {
            Some([MaybeUninit::<i32>::uninit(); 4096])
        } else {
            None
        };
        ops.ffi(PalFfi::CountColorsUV(
            meta.rows as i32,
            meta.cols as i32,
            meta.is_hbd,
            meta.bit_depth,
            &mut cb8_uv,
            cbh_uv.as_mut(),
            &mut uv_counts,
        ));
        let (cu, cv, ctu, ctv) = uv_counts;
        let mut color_cache = [0u16; 16];
        let n_cache = ops.ffi(PalFfi::GetCache(1, &mut color_cache)) as usize;
        let colors_threshold = ctu.max(ctv);
        if colors_threshold > 1 && colors_threshold <= 64 {
            let n_pts2 = meta.rows * meta.cols * 2;
            let mut bounds = (0i32, 0i32, 0i32, 0i32);
            ops.ffi(PalFfi::FillUVData(
                meta.rows,
                meta.cols,
                meta.is_hbd,
                &mut kmeans_data[..n_pts2],
                Some(&mut bounds),
            ));
            search_palette_uv_safe(
                ops,
                &kmeans_data[..n_pts2],
                &color_cache[..n_cache],
                meta.rows,
                meta.cols,
                meta.bw,
                meta.bh,
                bounds,
                cu.max(cv).min(PALETTE_MAX_SIZE),
                meta.is_hbd,
                meta.bit_depth,
                meta.rdmult,
                meta.early_term_chroma,
                best_rd,
            );
        }
        let best_sz = ops.ffi(PalFfi::BestPaletteSizeUv);
        if best_sz > 0 && meta.bw * meta.bh > 0 {
            ops.ffi(PalFfi::CopyBestToMap);
        }
    }

    pub(super) fn restore_uv_color_map_driver(
        ops: &mut impl PaletteOps,
        kmeans_data: &mut [i16; 8192],
    ) {
        let mut mbmi_st = (
            BLOCK_4X4,
            false,
            PALETTE_MODE_INFO {
                palette_colors: [0; 24],
                palette_size: [0; 2],
            },
        );
        ops.ffi(PalFfi::ReadMbmiState(&mut mbmi_st));
        let (bsize, pmi) = (mbmi_st.0, mbmi_st.2);
        let mut meta = empty_pal_meta();
        ops.ffi(PalFfi::ReadMeta(1, bsize, &mut meta));
        let n_pts2 = meta.rows * meta.cols * 2;
        ops.ffi(PalFfi::FillUVData(
            meta.rows,
            meta.cols,
            meta.is_hbd,
            &mut kmeans_data[..n_pts2],
            None,
        ));
        ops.with_color_map(|map_uninit| {
            restore_uv_color_map_safe(
                &pmi,
                &kmeans_data[..n_pts2],
                map_uninit,
                meta.rows,
                meta.cols,
                meta.bw,
                meta.bh,
            );
        });
    }

    pub(super) fn k_means_dim1_uninit(
        data: &[i16],
        centroids: &mut [i16],
        idx_out: &mut [MaybeUninit<u8>],
        max_itr: i32,
    ) {
        c_assert!(
            data.len() <= 64 * 64,
            c"n <= MAX_PALETTE_BLOCK_WIDTH * MAX_PALETTE_BLOCK_HEIGHT",
            c"upstream/aom/av1/encoder/k_means_template.h",
            115,
            c"av1_k_means_dim1"
        );
        let nu = data.len();
        with_kmeans_scratch(nu, |idx, tmp| {
            let d0 = calc_indices_dim1_init(data, centroids, idx);
            k_means_dim1_after_init(data, centroids, idx, tmp, d0, max_itr);
            copy_to_uninit_u8(&mut idx_out[..nu], idx);
        });
    }

    pub(super) fn k_means_dim2_uninit(
        data: &[i16],
        centroids: &mut [i16],
        idx_out: &mut [MaybeUninit<u8>],
        max_itr: i32,
    ) {
        let nu = data.len() / 2;
        c_assert!(
            nu <= 64 * 64,
            c"n <= MAX_PALETTE_BLOCK_WIDTH * MAX_PALETTE_BLOCK_HEIGHT",
            c"upstream/aom/av1/encoder/k_means_template.h",
            115,
            c"av1_k_means_dim2"
        );
        with_kmeans_scratch(nu, |idx, tmp| {
            let d0 = calc_indices_dim2_init(data, centroids, idx);
            k_means_dim2_after_init(data, centroids, idx, tmp, d0, max_itr);
            copy_to_uninit_u8(&mut idx_out[..nu], idx);
        });
    }

    pub(super) fn fill_y_slice_row<T: Copy + Into<i32>>(
        src: &[T],
        dst: &mut [i16],
        lb: &mut i32,
        ub: &mut i32,
    ) {
        for (&s, d) in src.iter().zip(dst.iter_mut()) {
            let v: i32 = s.into();
            *d = v as i16;
            if v < *lb {
                *lb = v;
            }
            if v > *ub {
                *ub = v;
            }
        }
    }

    pub(super) fn fill_uv_slice_row<T: Copy + Into<i32>>(
        su: &[T],
        sv: &[T],
        dst: &mut [i16],
        bounds: Option<&mut (i32, i32, i32, i32)>,
    ) {
        if let Some((lbu, ubu, lbv, ubv)) = bounds {
            for (c, (&u, &v)) in su.iter().zip(sv.iter()).enumerate() {
                let (ui, vi): (i32, i32) = (u.into(), v.into());
                dst[c * 2] = ui as i16;
                dst[c * 2 + 1] = vi as i16;
                if ui < *lbu {
                    *lbu = ui;
                }
                if ui > *ubu {
                    *ubu = ui;
                }
                if vi < *lbv {
                    *lbv = vi;
                }
                if vi > *ubv {
                    *ubv = vi;
                }
            }
        } else {
            for (c, (&u, &v)) in su.iter().zip(sv.iter()).enumerate() {
                dst[c * 2] = u.into() as i16;
                dst[c * 2 + 1] = v.into() as i16;
            }
        }
    }

    pub(super) fn restore_uv_color_map_safe(
        pmi: &PALETTE_MODE_INFO,
        data: &[i16],
        map_uninit: &mut [MaybeUninit<u8>],
        rows: usize,
        cols: usize,
        block_width: usize,
        block_height: usize,
    ) {
        let n_u = pmi.palette_size[1] as usize;
        let mut centroids = [0i16; 16];
        for plane in 1..3usize {
            let base = plane * PALETTE_MAX_SIZE as usize;
            for c in 0..n_u {
                centroids[c * 2 + plane - 1] = pmi.palette_colors[base + c] as i16;
            }
        }
        calc_indices_dim2(
            data,
            &centroids[..n_u * 2],
            &mut map_uninit[..rows * cols],
            None,
        );
        extend_palette_color_map(map_uninit, cols, rows, block_width, block_height);
    }
}

mod raw_palette {
    use super::safe::{PalFfi as F, PaletteOps};
    use super::*;
    use crate::av1::common::blockd::av1_allow_palette;
    use core::ptr::{null, null_mut};

    pub(super) struct PaletteArgs {
        cpi: *const AV1_COMP,
        x: *mut MACROBLOCK,
        bsize: BLOCK_SIZE,
        dc_mode_cost: i32,
        plane: usize,
        best_mbmi: *mut MB_MODE_INFO,
        best_map: *mut u8,
        rate: *mut i32,
        rate_to: *mut i32,
        dist: *mut i64,
        skip: *mut u8,
        beat: *mut i32,
        ctx: *mut PICK_MODE_CONTEXT,
        tx_map: *mut u8,
    }

    impl PaletteArgs {
        const EMPTY: Self = Self {
            cpi: null(),
            x: null_mut(),
            bsize: BLOCK_4X4,
            dc_mode_cost: 0,
            plane: 0,
            best_mbmi: null_mut(),
            best_map: null_mut(),
            rate: null_mut(),
            rate_to: null_mut(),
            dist: null_mut(),
            skip: null_mut(),
            beat: null_mut(),
            ctx: null_mut(),
            tx_map: null_mut(),
        };
        #[allow(clippy::too_many_arguments)]
        #[inline]
        pub(super) fn for_y(
            cpi: *const AV1_COMP,
            x: *mut MACROBLOCK,
            bsize: BLOCK_SIZE,
            dc_mode_cost: i32,
            best_mbmi: *mut MB_MODE_INFO,
            best_map: *mut u8,
            rate: *mut i32,
            rate_to: *mut i32,
            dist: *mut i64,
            skip: *mut u8,
            beat: *mut i32,
            ctx: *mut PICK_MODE_CONTEXT,
            tx_map: *mut u8,
        ) -> Self {
            Self {
                cpi,
                x,
                bsize,
                dc_mode_cost,
                plane: 0,
                best_mbmi,
                best_map,
                rate,
                rate_to,
                dist,
                skip,
                beat,
                ctx,
                tx_map,
            }
        }
        #[allow(clippy::too_many_arguments)]
        #[inline]
        pub(super) fn for_uv(
            cpi: *const AV1_COMP,
            x: *mut MACROBLOCK,
            dc_mode_cost: i32,
            best_map: *mut u8,
            best_mbmi: *mut MB_MODE_INFO,
            rate: *mut i32,
            rate_to: *mut i32,
            dist: *mut i64,
            skip: *mut u8,
        ) -> Self {
            Self {
                cpi,
                x,
                dc_mode_cost,
                plane: 1,
                best_mbmi,
                best_map,
                rate,
                rate_to,
                dist,
                skip,
                ..Self::EMPTY
            }
        }
        #[inline]
        pub(super) fn for_restore(cpi: *const AV1_COMP, x: *mut MACROBLOCK) -> Self {
            Self {
                cpi,
                x,
                plane: 1,
                ..Self::EMPTY
            }
        }
    }

    pub(super) struct RawPaletteOps {
        a: PaletteArgs,
        area: usize,
        cmap_cap: usize,
        bsize: BLOCK_SIZE,
        hbd: bool,
        meta_read: bool,
        best_committed: bool,
        max_rows: usize,
        max_cols: usize,
        src_w: [usize; 3],
        src_h: [usize; 3],
        src_stride: [usize; 3],
    }

    impl RawPaletteOps {
        // SAFETY: caller guarantees `a.cpi` (when non-null) is valid for concurrent
        // read-only field access, `a.x` and all non-null output pointers (`best_mbmi`,
        // `best_map`, `tx_map`, `ctx`, scalar outs) are exclusively accessible for this
        // block, `plane[p].src` matches the derived bit depth (`hbd`) and extents, and
        // `color_index_map` for `a.plane` covers the block's palette dimensions (<= 64x64).
        #[inline]
        pub(super) unsafe fn new(a: PaletteArgs) -> Self {
            assert!(
                !a.x.is_null() && a.plane < 3,
                "palette x is null or bad plane"
            );
            let xd = &raw const (*a.x).e_mbd;
            let cur_buf = (*xd).cur_buf;
            let hbd = if !a.cpi.is_null() && !(*a.cpi).common.seq_params.is_null() {
                (*(*a.cpi).common.seq_params).use_highbitdepth != 0
            } else if !cur_buf.is_null() {
                ((*cur_buf).flags & YV12_FLAG_HIGHBITDEPTH) != 0
            } else {
                (*xd).bd > 8
            };
            let mut src_w = [0usize; 3];
            let mut src_h = [0usize; 3];
            let mut src_stride = [0usize; 3];
            for p in 0..3usize {
                let s = &raw const (*a.x).plane[p].src;
                let st = (*s).stride.max(0) as usize;
                let (w, h) = if !cur_buf.is_null() {
                    // A block at the edge of a frame can be larger than the frame itself.
                    let [w, h] = plane_extent!(cur_buf, p);
                    (w.max(0) as usize, h.max(0) as usize)
                } else {
                    ((*s).width.max(0) as usize, (*s).height.max(0) as usize)
                };
                src_w[p] = w.min(st);
                src_h[p] = h;
                src_stride[p] = st;
            }
            let expected_bs = if a.plane == 0 {
                Some(a.bsize)
            } else if !(*xd).mi.is_null() && !(*(*xd).mi).is_null() {
                Some((*(*(*xd).mi)).bsize)
            } else {
                None
            };
            let cmap_cap = if let Some(bs) = expected_bs {
                if (bs as usize) < BLOCK_SIZES_ALL as usize && av1_allow_palette(1, bs) != 0 {
                    let (mut bw, mut bh, mut rows, mut cols) = (0, 0, 0, 0);
                    av1_get_block_dimensions(
                        bs,
                        a.plane as i32,
                        xd,
                        &raw mut bw,
                        &raw mut bh,
                        &raw mut rows,
                        &raw mut cols,
                    );
                    ((bw.max(0) as usize).saturating_mul(bh.max(0) as usize)).min(64 * 64)
                } else {
                    0
                }
            } else {
                0
            };
            let bsize = a.bsize;
            Self {
                a,
                area: 0,
                cmap_cap,
                bsize,
                hbd,
                meta_read: false,
                best_committed: false,
                max_rows: 0,
                max_cols: 0,
                src_w,
                src_h,
                src_stride,
            }
        }
    }

    impl PaletteOps for RawPaletteOps {
        #[inline]
        fn with_color_map(&mut self, f: impl FnOnce(&mut [MaybeUninit<u8>])) {
            assert!(
                self.meta_read && self.a.plane < 3 && self.area <= self.cmap_cap,
                "palette with_color_map before ReadMeta or exceeds color_index_map capacity"
            );
            // SAFETY: `self.meta_read`, `self.a.plane < 3`, and `self.area <= self.cmap_cap`
            // are checked above; `cmap` is null-checked when `self.area > 0`.
            let slice = unsafe {
                if self.area == 0 {
                    &mut [][..]
                } else {
                    let cmap = (*self.a.x).e_mbd.plane[self.a.plane].color_index_map;
                    assert!(!cmap.is_null(), "palette color_index_map is null");
                    core::slice::from_raw_parts_mut(cmap.cast(), self.area)
                }
            };
            f(slice);
        }

        #[inline]
        fn ffi(&mut self, op: F<'_>) -> i32 {
            assert!(self.a.plane < 3);
            let (cpi, x, pl, dc, area, bs) = (
                self.a.cpi,
                self.a.x,
                self.a.plane,
                self.a.dc_mode_cost,
                self.area,
                self.bsize,
            );
            let check_y_dims = |rows: usize, cols: usize| {
                assert!(
                    rows <= self.src_h[0] && cols <= self.src_w[0] && cols <= self.src_stride[0],
                    "palette Y dimensions out of source bounds"
                );
                if self.meta_read {
                    assert!(rows <= self.max_rows && cols <= self.max_cols);
                }
            };
            let check_uv_dims = |rows: usize, cols: usize| {
                assert!(
                    rows <= self.src_h[1].min(self.src_h[2])
                        && cols <= self.src_w[1].min(self.src_w[2])
                        && cols <= self.src_stride[1].min(self.src_stride[2]),
                    "palette UV dimensions out of source bounds"
                );
                if self.meta_read {
                    assert!(rows <= self.max_rows && cols <= self.max_cols);
                }
            };
            match &op {
                F::ReadMbmiState(_) | F::PrepareIntraY | F::PrepareIntraUV => {}
                F::SetPaletteY(colors) => {
                    assert!(colors.len() <= PALETTE_MAX_SIZE as usize);
                }
                F::SetPaletteUV(_, n) => {
                    assert!(*n <= PALETTE_MAX_SIZE as usize);
                }
                F::RestoreBestY => {
                    assert!(
                        self.meta_read && pl == 0 && !self.a.best_mbmi.is_null(),
                        "palette RestoreBestY requires ReadMeta and valid best_mbmi"
                    );
                }
                F::BestPaletteSizeUv => {
                    assert!(
                        pl == 1 && !self.a.best_mbmi.is_null(),
                        "palette BestPaletteSizeUv requires UV adapter with valid best_mbmi"
                    );
                }
                F::ReadMeta(p, bsize, _) => {
                    assert!(
                        !cpi.is_null()
                            && *p == pl as i32
                            && (*bsize as usize) < BLOCK_SIZES_ALL as usize
                            && av1_allow_palette(1, *bsize) != 0,
                        "palette ReadMeta invalid plane or disallowed palette block size"
                    );
                }
                F::CountColorsY(rows, cols, hbd, bd, cb, cb8, _) => {
                    assert!(
                        *hbd == self.hbd && *rows >= 0 && *cols >= 0 && (8..=12).contains(bd),
                        "palette CountColorsY bit depth or dimension mismatch"
                    );
                    check_y_dims(*rows as usize, *cols as usize);
                    assert!(cb8.len() >= 256 && cb.len() >= if *hbd { 1usize << *bd } else { 256 });
                }
                F::CountColorsUV(rows, cols, hbd, bd, cb8, cbh, _) => {
                    assert!(
                        *hbd == self.hbd && *rows >= 0 && *cols >= 0 && (8..=12).contains(bd),
                        "palette CountColorsUV bit depth or dimension mismatch"
                    );
                    check_uv_dims(*rows as usize, *cols as usize);
                    assert!(cb8.len() >= 256);
                    if *hbd {
                        assert!(cbh.as_ref().is_some_and(|b| b.len() >= (1usize << *bd)));
                    }
                }
                F::FillYData(rows, cols, hbd, dst, _) => {
                    assert!(
                        *hbd == self.hbd && *rows > 0 && *cols > 0,
                        "palette FillYData bit depth or dimension mismatch"
                    );
                    check_y_dims(*rows, *cols);
                    assert!(dst.len() >= rows.checked_mul(*cols).expect("fill y len"));
                }
                F::FillUVData(rows, cols, hbd, dst, _) => {
                    assert!(
                        *hbd == self.hbd && *rows > 0 && *cols > 0,
                        "palette FillUVData bit depth or dimension mismatch"
                    );
                    check_uv_dims(*rows, *cols);
                    assert!(
                        dst.len()
                            >= rows
                                .checked_mul(*cols)
                                .and_then(|v| v.checked_mul(2))
                                .expect("fill uv len")
                    );
                }
                F::GetCache(p, _) => assert!((0..2).contains(p)),
                F::IntraCostY | F::PickUniformTxY(_, _, _) | F::StoreWinnerY(_) => {
                    assert!(self.meta_read && pl == 0 && !cpi.is_null());
                }
                F::CommitBestY(_, _, _, _) => {
                    assert!(
                        self.meta_read
                            && pl == 0
                            && area <= self.cmap_cap
                            && !self.a.best_mbmi.is_null()
                            && !self.a.ctx.is_null()
                            && (area == 0 || !self.a.best_map.is_null())
                    );
                }
                F::CommitBestUV(_, _, _, _) => {
                    assert!(
                        self.meta_read
                            && pl == 1
                            && area <= self.cmap_cap
                            && !self.a.best_mbmi.is_null()
                            && (area == 0 || !self.a.best_map.is_null())
                    );
                }
                F::IntraCostUV | F::TxfmUvRd(_, _) => {
                    assert!(self.meta_read && pl == 1 && !cpi.is_null());
                }
                F::CopyBestToMap => {
                    assert!(
                        self.meta_read
                            && self.best_committed
                            && area <= self.cmap_cap
                            && (area == 0 || !self.a.best_map.is_null()),
                        "palette CopyBestToMap requires ReadMeta and a prior CommitBest"
                    );
                }
            }
            // SAFETY: adapter pointers (`x`, optional `cpi`/`best_mbmi`/`best_map`/`ctx`),
            // state flags (`meta_read`, `best_committed`), plane index, palette block-size
            // admissibility, `hbd == self.hbd`, and source/destination slice lengths are
            // validated above; `xd.mi`, `*xd.mi`, `src.buf`, `seq_params`, and `cmap` are
            // null-checked before dereference, and `cpi`/`mbmi` fields are accessed via
            // field-level raw pointers without creating whole-struct borrows.
            unsafe {
                let xd = &raw mut (*x).e_mbd;
                let cmap = (*xd).plane[pl].color_index_map;
                match op {
                    F::ReadMbmiState(out) => {
                        let mi_slot = (*xd).mi;
                        assert!(!mi_slot.is_null(), "palette xd.mi is null");
                        let mi = *mi_slot;
                        assert!(!mi.is_null(), "palette xd.mi[0] is null");
                        *out = (
                            (*mi).bsize,
                            i32::from((*mi).ref_frame[0]) > INTRA_FRAME,
                            (&raw const (*mi).palette_mode_info).read(),
                        );
                        0
                    }
                    F::SetPaletteY(colors) => {
                        let mi_slot = (*xd).mi;
                        assert!(!mi_slot.is_null(), "palette xd.mi is null");
                        let mi = *mi_slot;
                        assert!(!mi.is_null(), "palette xd.mi[0] is null");
                        let n = colors.len();
                        let pmi = &raw mut (*mi).palette_mode_info;
                        core::ptr::copy_nonoverlapping(
                            colors.as_ptr(),
                            (&raw mut (*pmi).palette_colors).cast::<u16>(),
                            n,
                        );
                        (*pmi).palette_size[0] = n as u8;
                        0
                    }
                    F::SetPaletteUV(colors, n) => {
                        let mi_slot = (*xd).mi;
                        assert!(!mi_slot.is_null(), "palette xd.mi is null");
                        let mi = *mi_slot;
                        assert!(!mi.is_null(), "palette xd.mi[0] is null");
                        let pmi = &raw mut (*mi).palette_mode_info;
                        (*pmi).palette_size[1] = n as u8;
                        let dst_c = (&raw mut (*pmi).palette_colors).cast::<u16>();
                        core::ptr::copy_nonoverlapping(colors.as_ptr().add(8), dst_c.add(8), n);
                        core::ptr::copy_nonoverlapping(colors.as_ptr().add(16), dst_c.add(16), n);
                        0
                    }
                    F::PrepareIntraY => {
                        let mi_slot = (*xd).mi;
                        assert!(!mi_slot.is_null(), "palette xd.mi is null");
                        let mi = *mi_slot;
                        assert!(!mi.is_null(), "palette xd.mi[0] is null");
                        (*mi).mode = DC_PRED as PREDICTION_MODE;
                        (*mi).filter_intra_mode_info.use_filter_intra = 0;
                        0
                    }
                    F::PrepareIntraUV => {
                        let mi_slot = (*xd).mi;
                        assert!(!mi_slot.is_null(), "palette xd.mi is null");
                        let mi = *mi_slot;
                        assert!(!mi.is_null(), "palette xd.mi[0] is null");
                        (*mi).uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
                        0
                    }
                    F::RestoreBestY => {
                        let mi_slot = (*xd).mi;
                        assert!(!mi_slot.is_null(), "palette xd.mi is null");
                        let mi = *mi_slot;
                        assert!(!mi.is_null(), "palette xd.mi[0] is null");
                        let best_sz = (*self.a.best_mbmi).palette_mode_info.palette_size[0];
                        if best_sz > 0 && area > 0 {
                            assert!(
                                self.best_committed
                                    && area <= self.cmap_cap
                                    && !self.a.best_map.is_null()
                                    && !cmap.is_null(),
                                "palette RestoreBestY requires prior CommitBestY"
                            );
                            safe::copy_to_uninit_u8(
                                core::slice::from_raw_parts_mut(cmap.cast(), area),
                                core::slice::from_raw_parts(self.a.best_map, area),
                            );
                        }
                        core::ptr::copy_nonoverlapping(self.a.best_mbmi, mi, 1);
                        0
                    }
                    F::BestPaletteSizeUv => {
                        i32::from((*self.a.best_mbmi).palette_mode_info.palette_size[1])
                    }
                    F::ReadMeta(p, bsize, m) => {
                        let (mut bw, mut bh, mut rows, mut cols) = (0, 0, 0, 0);
                        av1_get_block_dimensions(
                            bsize,
                            p,
                            xd,
                            &raw mut bw,
                            &raw mut bh,
                            &raw mut rows,
                            &raw mut cols,
                        );
                        assert!(
                            bw >= 0 && bh >= 0 && rows >= 0 && cols >= 0 && bw <= 64 && bh <= 64,
                            "palette block dimensions out of range"
                        );
                        let new_area = (bw as usize)
                            .checked_mul(bh as usize)
                            .expect("palette area overflow");
                        assert!(
                            new_area <= self.cmap_cap && new_area <= 64 * 64,
                            "palette ReadMeta area exceeds color_index_map capacity"
                        );
                        let seq = (*cpi).common.seq_params;
                        assert!(!seq.is_null(), "palette seq_params is null");
                        assert!(
                            ((*seq).use_highbitdepth != 0) == self.hbd,
                            "palette seq_params hbd mismatch"
                        );
                        (
                            self.area,
                            self.bsize,
                            self.max_rows,
                            self.max_cols,
                            self.meta_read,
                        ) = (new_area, bsize, rows as usize, cols as usize, true);
                        m.set_dims((bw as usize, bh as usize, rows as usize, cols as usize));
                        m.set_frame(
                            (*cpi).common.features.allow_screen_content_tools as i32,
                            &*seq,
                            &(*cpi).sf,
                            (*cpi).rc.high_source_sad,
                        );
                        m.rdmult = (*x).rdmult;
                        m.color_palette_thresh = (*x).color_palette_thresh;
                        m.source_variance = (*x).source_variance;
                        m.color_sensitivity = (*x).color_sensitivity;
                        m.min_dist_inter_uv = (*x).min_dist_inter_uv;
                        0
                    }
                    F::CountColorsY(rows, cols, hbd, bd, cb, cb8, out) => {
                        let (s, st, mut c, mut ct) =
                            ((*x).plane[0].src.buf, (*x).plane[0].src.stride, 0, 0);
                        assert!(!s.is_null());
                        if hbd {
                            av1_count_colors_highbd(
                                s,
                                st,
                                rows,
                                cols,
                                bd,
                                cb.as_mut_ptr(),
                                cb8.as_mut_ptr().cast(),
                                &raw mut ct,
                                &raw mut c,
                            );
                        } else {
                            av1_count_colors(s, st, rows, cols, cb.as_mut_ptr(), &raw mut c);
                            ct = c;
                        }
                        *out = (c, ct);
                        0
                    }
                    F::CountColorsUV(rows, cols, hbd, bd, cb8, mut cbh, out) => {
                        let (st, su, sv) = (
                            (*x).plane[1].src.stride,
                            (*x).plane[1].src.buf,
                            (*x).plane[2].src.buf,
                        );
                        assert!(!su.is_null() && !sv.is_null());
                        let (mut cu, mut cv, mut ctu, mut ctv) = (0, 0, 0, 0);
                        let mut run = |s, ct: &mut i32, c: &mut i32| {
                            if hbd {
                                let hp = cbh.as_deref_mut().expect("hbd buf").as_mut_ptr().cast();
                                av1_count_colors_highbd(
                                    s,
                                    st,
                                    rows,
                                    cols,
                                    bd,
                                    hp,
                                    cb8.as_mut_ptr().cast(),
                                    ct,
                                    c,
                                );
                            } else {
                                av1_count_colors(s, st, rows, cols, cb8.as_mut_ptr().cast(), c);
                                *ct = *c;
                            }
                        };
                        run(su, &mut ctu, &mut cu);
                        run(sv, &mut ctv, &mut cv);
                        *out = (cu, cv, ctu, ctv);
                        0
                    }
                    F::FillYData(rows, cols, hbd, dst, bounds) => {
                        let (s, st) = ((*x).plane[0].src.buf, (*x).plane[0].src.stride as isize);
                        assert!(!s.is_null());
                        let v0 = if hbd {
                            *CONVERT_TO_SHORTPTR(s) as i32
                        } else {
                            *s as i32
                        };
                        let (mut lb, mut ub) = (v0, v0);
                        for (r, dr) in dst.chunks_exact_mut(cols).take(rows).enumerate() {
                            let ro = r as isize * st;
                            if hbd {
                                safe::fill_y_slice_row(
                                    core::slice::from_raw_parts(
                                        (CONVERT_TO_SHORTPTR(s) as *const u16).offset(ro),
                                        cols,
                                    ),
                                    dr,
                                    &mut lb,
                                    &mut ub,
                                );
                            } else {
                                safe::fill_y_slice_row(
                                    core::slice::from_raw_parts(s.offset(ro), cols),
                                    dr,
                                    &mut lb,
                                    &mut ub,
                                );
                            }
                        }
                        *bounds = (lb, ub);
                        0
                    }
                    F::FillUVData(rows, cols, hbd, dst, mut bounds) => {
                        let (st, su, sv) = (
                            (*x).plane[1].src.stride as isize,
                            (*x).plane[1].src.buf,
                            (*x).plane[2].src.buf,
                        );
                        assert!(!su.is_null() && !sv.is_null());
                        if let Some(b) = bounds.as_deref_mut() {
                            let (u0, v0) = if hbd {
                                (
                                    *CONVERT_TO_SHORTPTR(su) as i32,
                                    *CONVERT_TO_SHORTPTR(sv) as i32,
                                )
                            } else {
                                (*su as i32, *sv as i32)
                            };
                            *b = (u0, u0, v0, v0);
                        }
                        for (r, dr) in dst.chunks_exact_mut(cols * 2).take(rows).enumerate() {
                            let ro = r as isize * st;
                            if hbd {
                                safe::fill_uv_slice_row(
                                    core::slice::from_raw_parts(
                                        (CONVERT_TO_SHORTPTR(su) as *const u16).offset(ro),
                                        cols,
                                    ),
                                    core::slice::from_raw_parts(
                                        (CONVERT_TO_SHORTPTR(sv) as *const u16).offset(ro),
                                        cols,
                                    ),
                                    dr,
                                    bounds.as_deref_mut(),
                                );
                            } else {
                                safe::fill_uv_slice_row(
                                    core::slice::from_raw_parts(su.offset(ro), cols),
                                    core::slice::from_raw_parts(sv.offset(ro), cols),
                                    dr,
                                    bounds.as_deref_mut(),
                                );
                            }
                        }
                        0
                    }
                    F::GetCache(p, cc) => av1_get_palette_cache(xd, p, cc.as_mut_ptr()),
                    F::IntraCostY => {
                        assert!(!(*xd).mi.is_null() && !(*(*xd).mi).is_null());
                        intra_mode_info_cost_y(
                            cpi,
                            x,
                            *(*xd).mi,
                            bs,
                            dc,
                            (*cpi).sf.rt_sf.discount_color_cost,
                        )
                    }
                    F::PickUniformTxY(brd, st, adj) => {
                        assert!(!(*xd).mi.is_null() && !(*(*xd).mi).is_null());
                        let mbmi = *(*xd).mi;
                        av1_pick_uniform_tx_size_type_yrd(cpi, x, st, bs, brd);
                        *adj = if st.rate != i32::MAX
                            && (*xd).lossless[(*mbmi).segment_id() as usize] == 0
                            && block_signals_txsize((*mbmi).bsize) != 0
                        {
                            tx_size_cost(x, bs, (*mbmi).tx_size)
                        } else {
                            0
                        };
                        0
                    }
                    F::StoreWinnerY(rd) => {
                        assert!(!(*xd).mi.is_null() && !(*(*xd).mi).is_null());
                        store_winner_mode_stats(
                            cpi,
                            x,
                            *(*xd).mi,
                            null_mut(),
                            null_mut(),
                            null_mut(),
                            THR_DC as THR_MODES,
                            cmap,
                            bs,
                            rd,
                            (*cpi).sf.winner_mode_sf.multi_winner_mode_type as i32,
                            1,
                        );
                        0
                    }
                    F::CommitBestY(tr, rto, d, sk) | F::CommitBestUV(tr, rto, d, sk) => {
                        assert!(!(*xd).mi.is_null() && !(*(*xd).mi).is_null());
                        let is_y = pl == 0;
                        core::ptr::copy_nonoverlapping(*(*xd).mi, self.a.best_mbmi, 1);
                        if area > 0 {
                            assert!(!cmap.is_null());
                            safe::copy_to_uninit_u8(
                                core::slice::from_raw_parts_mut(self.a.best_map.cast(), area),
                                core::slice::from_raw_parts(cmap, area),
                            );
                        }
                        if is_y {
                            if !self.a.beat.is_null() {
                                *self.a.beat = 1;
                            }
                            let nb = (*self.a.ctx).num_4x4_blk as usize;
                            if nb > 0 {
                                assert!(!self.a.tx_map.is_null() && !(*xd).tx_type_map.is_null());
                                safe::copy_to_uninit_u8(
                                    core::slice::from_raw_parts_mut(self.a.tx_map.cast(), nb),
                                    core::slice::from_raw_parts((*xd).tx_type_map, nb),
                                );
                            }
                        }
                        if !self.a.rate.is_null() {
                            *self.a.rate = tr;
                        }
                        if !self.a.rate_to.is_null() {
                            *self.a.rate_to = rto;
                        }
                        if !self.a.dist.is_null() {
                            *self.a.dist = d;
                        }
                        if !self.a.skip.is_null() {
                            *self.a.skip = sk;
                        }
                        self.best_committed = true;
                        0
                    }
                    F::IntraCostUV => {
                        assert!(!(*xd).mi.is_null() && !(*(*xd).mi).is_null());
                        intra_mode_info_cost_uv(cpi, x, *(*xd).mi, bs, dc)
                    }
                    F::TxfmUvRd(brd, st) => {
                        av1_txfm_uvrd(cpi, x, st, bs, brd);
                        0
                    }
                    F::CopyBestToMap => {
                        if area > 0 {
                            assert!(!cmap.is_null());
                            safe::copy_to_uninit_u8(
                                core::slice::from_raw_parts_mut(cmap.cast(), area),
                                core::slice::from_raw_parts(self.a.best_map, area),
                            );
                        }
                        0
                    }
                }
            }
        }
    }
}

// SAFETY: caller guarantees `nc >= 0`, `colors` points to `nc` readable `u16`s,
// `out` points to `nc` writable `i32`s, and when `n_cache > 0`, `cache` points
// to `n_cache` readable `u16`s and `found` points to `n_cache` writable `u8`s.
pub unsafe extern "C-unwind" fn av1_index_color_cache(
    cache: *const u16,
    n_cache: i32,
    colors: *const u16,
    nc: i32,
    found: *mut u8,
    out: *mut i32,
) -> i32 {
    let cs = if n_cache > 0 {
        core::slice::from_raw_parts(cache, n_cache as usize)
    } else {
        &[]
    };
    let fs = if n_cache > 0 {
        core::slice::from_raw_parts_mut(found.cast(), n_cache as usize)
    } else {
        &mut []
    };
    let cl = if nc > 0 {
        core::slice::from_raw_parts(colors, nc as usize)
    } else {
        &[]
    };
    let os = if nc > 0 {
        core::slice::from_raw_parts_mut(out.cast(), nc as usize)
    } else {
        &mut []
    };
    safe::index_color_cache(cs, cl, fs, os)
}

// SAFETY: caller guarantees `pmi` points to a valid `PALETTE_MODE_INFO` and
// `zc`/`mb` are valid for writes.
pub unsafe extern "C-unwind" fn av1_get_palette_delta_bits_v(
    pmi: *const PALETTE_MODE_INFO,
    bd: i32,
    zc: *mut i32,
    mb: *mut i32,
) -> i32 {
    let (n, vs) = (
        (*pmi).palette_size[1] as usize,
        2 * PALETTE_MAX_SIZE as usize,
    );
    let (bits, z, m) = safe::get_palette_delta_bits_v(&(&(*pmi).palette_colors)[vs..vs + n], bd);
    (zc.write(z), mb.write(m));
    bits
}

// SAFETY: caller guarantees `pmi` points to a valid `PALETTE_MODE_INFO` and,
// when `n_cache > 0`, `cache` points to `n_cache` readable `u16`s.
pub unsafe extern "C-unwind" fn av1_palette_color_cost_y(
    pmi: *const PALETTE_MODE_INFO,
    cache: *const u16,
    n_cache: i32,
    bd: i32,
) -> i32 {
    safe::palette_color_cost_y(
        &*pmi,
        if n_cache > 0 {
            core::slice::from_raw_parts(cache, n_cache as usize)
        } else {
            &[]
        },
        bd,
    )
}

// SAFETY: caller guarantees `pmi` points to a valid `PALETTE_MODE_INFO` and,
// when `n_cache > 0`, `cache` points to `n_cache` readable `u16`s.
pub unsafe extern "C-unwind" fn av1_palette_color_cost_uv(
    pmi: *const PALETTE_MODE_INFO,
    cache: *const u16,
    n_cache: i32,
    bd: i32,
) -> i32 {
    safe::palette_color_cost_uv(
        &*pmi,
        if n_cache > 0 {
            core::slice::from_raw_parts(cache, n_cache as usize)
        } else {
            &[]
        },
        bd,
    )
}

// SAFETY: caller guarantees `data` points to `n` readable `i16`s, `cent` to `k`
// readable `i16`s (`n > 0`, `k > 0`), `idx` to `n` writable `u8`s, and `dist` is
// null or writable.
pub unsafe extern "C-unwind" fn av1_calc_indices_dim1_c(
    data: *const i16,
    cent: *const i16,
    idx: *mut u8,
    dist: *mut i64,
    n: i32,
    k: i32,
) {
    let mut d = 0i64;
    safe::calc_indices_dim1(
        core::slice::from_raw_parts(data, n as usize),
        core::slice::from_raw_parts(cent, k as usize),
        core::slice::from_raw_parts_mut(idx.cast(), n as usize),
        (!dist.is_null()).then_some(&mut d),
    );
    if !dist.is_null() {
        dist.write(d);
    }
}

// SAFETY: caller guarantees `0 < n <= 4096`, `0 < k <= 8`, `data` points to `n`
// `i16`s, `cent` to `k` writable `i16`s, and `idx` to `n` writable `u8`s.
pub unsafe extern "C-unwind" fn av1_k_means_dim1(
    data: *const i16,
    cent: *mut i16,
    idx: *mut u8,
    n: i32,
    k: i32,
    max_itr: i32,
) {
    safe::k_means_dim1_uninit(
        core::slice::from_raw_parts(data, n as usize),
        core::slice::from_raw_parts_mut(cent, k as usize),
        core::slice::from_raw_parts_mut(idx.cast(), n as usize),
        max_itr,
    );
}

// SAFETY: caller guarantees `data` points to `2 * n` readable `i16`s, `cent` to
// `2 * k` readable `i16`s (`n > 0`, `k > 0`), `idx` to `n` writable `u8`s, and
// `dist` is null or writable.
pub unsafe extern "C-unwind" fn av1_calc_indices_dim2_c(
    data: *const i16,
    cent: *const i16,
    idx: *mut u8,
    dist: *mut i64,
    n: i32,
    k: i32,
) {
    let mut d = 0i64;
    safe::calc_indices_dim2(
        core::slice::from_raw_parts(data, n as usize * 2),
        core::slice::from_raw_parts(cent, k as usize * 2),
        core::slice::from_raw_parts_mut(idx.cast(), n as usize),
        (!dist.is_null()).then_some(&mut d),
    );
    if !dist.is_null() {
        dist.write(d);
    }
}

// SAFETY: caller guarantees `0 < n <= 4096`, `0 < k <= 8`, `data` points to `2 * n`
// `i16`s, `cent` to `2 * k` writable `i16`s, and `idx` to `n` writable `u8`s.
pub unsafe extern "C-unwind" fn av1_k_means_dim2(
    data: *const i16,
    cent: *mut i16,
    idx: *mut u8,
    n: i32,
    k: i32,
    max_itr: i32,
) {
    safe::k_means_dim2_uninit(
        core::slice::from_raw_parts(data, n as usize * 2),
        core::slice::from_raw_parts_mut(cent, k as usize * 2),
        core::slice::from_raw_parts_mut(idx.cast(), n as usize),
        max_itr,
    );
}

// SAFETY: caller guarantees `cpi` is valid, `x` and all output pointers are
// exclusively accessible for this block, and `allow_palette` holds for `bsize`.
pub unsafe extern "C-unwind" fn av1_rd_pick_palette_intra_sby(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    dc_mode_cost: i32,
    best_mbmi: *mut MB_MODE_INFO,
    best_map: *mut u8,
    best_rd: *mut i64,
    rate: *mut i32,
    rate_to: *mut i32,
    dist: *mut i64,
    skip: *mut u8,
    beat: *mut i32,
    ctx: *mut PICK_MODE_CONTEXT,
    tx_map: *mut u8,
) {
    let mut ops = raw_palette::RawPaletteOps::new(raw_palette::PaletteArgs::for_y(
        cpi,
        x,
        bsize,
        dc_mode_cost,
        best_mbmi,
        best_map,
        rate,
        rate_to,
        dist,
        skip,
        beat,
        ctx,
        tx_map,
    ));
    safe::rd_pick_palette_intra_sby_safe(
        &mut ops,
        &mut (*(*x).palette_buffer).kmeans_data_buf,
        bsize,
        &mut *best_rd,
    );
}

// SAFETY: caller guarantees `cpi` is valid, `x` and all output pointers are
// exclusively accessible for this block, and `allow_palette` holds for `(*mbmi).bsize`.
pub unsafe extern "C-unwind" fn av1_rd_pick_palette_intra_sbuv(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    dc_mode_cost: i32,
    best_map: *mut u8,
    best_mbmi: *mut MB_MODE_INFO,
    best_rd: *mut i64,
    rate: *mut i32,
    rate_to: *mut i32,
    dist: *mut i64,
    skip: *mut u8,
) {
    let mut ops = raw_palette::RawPaletteOps::new(raw_palette::PaletteArgs::for_uv(
        cpi,
        x,
        dc_mode_cost,
        best_map,
        best_mbmi,
        rate,
        rate_to,
        dist,
        skip,
    ));
    safe::rd_pick_palette_intra_sbuv_safe(
        &mut ops,
        &mut (*(*x).palette_buffer).kmeans_data_buf,
        &mut *best_rd,
    );
}

// SAFETY: caller guarantees `cpi` is valid, `x` is exclusively accessible, and
// `(*mbmi).palette_mode_info.palette_size[1] >= 1`.
pub unsafe extern "C-unwind" fn av1_restore_uv_color_map(cpi: *const AV1_COMP, x: *mut MACROBLOCK) {
    let mut ops = raw_palette::RawPaletteOps::new(raw_palette::PaletteArgs::for_restore(cpi, x));
    safe::restore_uv_color_map_driver(&mut ops, &mut (*(*x).palette_buffer).kmeans_data_buf);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn k_means_dim1_and_dim2_converge_on_uninit_indices() {
        let data1: [i16; 8] = [10, 12, 11, 9, 200, 205, 198, 202];
        let mut centroids1: [i16; 2] = [50, 150];
        let mut indices1 = [MaybeUninit::<u8>::uninit(); 8];
        // SAFETY: valid buffers; `indices1` may be uninitialized on entry.
        unsafe {
            av1_k_means_dim1(
                data1.as_ptr(),
                centroids1.as_mut_ptr(),
                indices1.as_mut_ptr().cast(),
                8,
                2,
                20,
            );
        }
        assert!((centroids1[0] - 10).abs() <= 2);
        assert!((centroids1[1] - 201).abs() <= 2);
        for i in 0..4 {
            // SAFETY: initialized by `av1_k_means_dim1`.
            assert_eq!(unsafe { indices1[i].assume_init() }, 0);
        }
        for i in 4..8 {
            // SAFETY: initialized by `av1_k_means_dim1`.
            assert_eq!(unsafe { indices1[i].assume_init() }, 1);
        }

        let data2: [i16; 8] = [10, 20, 12, 18, 200, 210, 198, 212];
        let mut centroids2: [i16; 4] = [40, 40, 160, 160];
        let mut indices2 = [MaybeUninit::<u8>::uninit(); 4];
        // SAFETY: valid buffers for dim2 k-means.
        unsafe {
            av1_k_means_dim2(
                data2.as_ptr(),
                centroids2.as_mut_ptr(),
                indices2.as_mut_ptr().cast(),
                4,
                2,
                20,
            );
        }
        // SAFETY: initialized by `av1_k_means_dim2`.
        unsafe {
            assert_eq!(indices2[0].assume_init(), 0);
            assert_eq!(indices2[1].assume_init(), 0);
            assert_eq!(indices2[2].assume_init(), 1);
            assert_eq!(indices2[3].assume_init(), 1);
        }
    }

    #[test]
    fn color_cache_extend_map_and_top_colors() {
        let cache = [10u16, 20, 30];
        let colors = [20u16, 40, 10, 50];
        let mut found = [MaybeUninit::<u8>::uninit(); 3];
        let mut out = [MaybeUninit::<i32>::uninit(); 4];
        // SAFETY: valid buffers matching lengths.
        let n_out = unsafe {
            av1_index_color_cache(
                cache.as_ptr(),
                3,
                colors.as_ptr(),
                4,
                found.as_mut_ptr().cast(),
                out.as_mut_ptr().cast(),
            )
        };
        assert_eq!(n_out, 2);
        // SAFETY: initialized by `av1_index_color_cache`.
        unsafe {
            assert_eq!(found[0].assume_init(), 1);
            assert_eq!(found[1].assume_init(), 1);
            assert_eq!(found[2].assume_init(), 0);
            assert_eq!(out[0].assume_init(), 40);
            assert_eq!(out[1].assume_init(), 50);
        }

        let mut map = [MaybeUninit::<u8>::uninit(); 16];
        map[0].write(1);
        map[1].write(2);
        map[2].write(3);
        map[3].write(4);
        safe::extend_palette_color_map(&mut map, 2, 2, 4, 4);
        let expected = [1, 2, 2, 2, 3, 4, 4, 4, 3, 4, 4, 4, 3, 4, 4, 4];
        for (slot, &exp) in map.iter().zip(expected.iter()) {
            // SAFETY: `extend_palette_color_map` initialized all 16 entries.
            assert_eq!(unsafe { slot.assume_init() }, exp);
        }

        let mut counts = [0i32; 256];
        counts[5] = 10;
        counts[100] = 30;
        counts[42] = 30;
        counts[7] = 5;
        let mut top = [0i16; 8];
        safe::find_top_colors(&counts, 3, &mut top);
        // Tie between 42 and 100 breaks by smaller index (42 before 100).
        assert_eq!(&top[..3], &[42, 100, 5]);
    }

    #[test]
    fn copy_to_uninit_color_map_and_tx_type_map_is_miri_clean() {
        use crate::aom_mem::aom_mem::{aom_free, aom_memalign};

        let src_map = [7u8; 64];
        let src_tx = [3u8; 16];
        let mut uninit_tx = MaybeUninit::<[u8; 1024]>::uninit();
        // SAFETY: `aom_memalign` returns 64 writable (uninitialized) bytes and
        // `uninit_tx` provides 1024 writable (uninitialized) bytes.
        unsafe {
            let uninit_map_ptr = aom_memalign(32, 64) as *mut u8;
            assert!(!uninit_map_ptr.is_null());

            let dst_map =
                core::slice::from_raw_parts_mut(uninit_map_ptr.cast::<MaybeUninit<u8>>(), 64);
            safe::copy_to_uninit_u8(dst_map, &src_map);
            assert_eq!(core::slice::from_raw_parts(uninit_map_ptr, 64), &src_map);

            let dst_tx = core::slice::from_raw_parts_mut(
                uninit_tx.as_mut_ptr().cast::<MaybeUninit<u8>>(),
                16,
            );
            safe::copy_to_uninit_u8(dst_tx, &src_tx);
            assert_eq!(
                core::slice::from_raw_parts(uninit_tx.as_ptr().cast::<u8>(), 16),
                &src_tx
            );

            aom_free(uninit_map_ptr.cast());
        }
    }

    #[test]
    fn raw_palette_rejects_misused_and_oob_ops_miri_clean() {
        use safe::{PalFfi, PalMeta, PaletteOps};

        let mut x: Box<MACROBLOCK> = unsafe { Box::new_zeroed().assume_init() };
        let mut src_y = [0_u8; 8 * 8];
        let mut cmap_y = [0_u8; 8 * 8];
        let mut best_map = [0_u8; 8 * 8];
        x.plane[0].src.buf = src_y.as_mut_ptr();
        x.plane[0].src.width = 8;
        x.plane[0].src.height = 8;
        x.plane[0].src.stride = 8;
        x.e_mbd.bd = 8;
        x.e_mbd.plane[0].color_index_map = cmap_y.as_mut_ptr();
        x.e_mbd.mi_row = 0;
        x.e_mbd.mi_col = 0;
        x.e_mbd.tile.mi_row_end = 16;
        x.e_mbd.tile.mi_col_end = 16;

        let mut ops = unsafe {
            raw_palette::RawPaletteOps::new(raw_palette::PaletteArgs::for_restore(
                core::ptr::null(),
                &raw mut *x,
            ))
        };

        // Round 1 Probe 9: CommitBestUV on for_restore (best_mbmi/best_map null and meta unread).
        let p9 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ops.ffi(PalFfi::CommitBestUV(0, 0, 0, 0));
        }));
        assert!(p9.is_err());

        // Round 1 Probe 10: FillYData(64, 64) on smaller 8x8 src buffer.
        let mut dst = vec![0_i16; 64 * 64];
        let mut bounds = (0_i32, 0_i32);
        let p10 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ops.ffi(PalFfi::FillYData(64, 64, false, &mut dst, &mut bounds));
        }));
        assert!(p10.is_err());

        // Round 1 Probe 11: with_color_map before ReadMeta.
        let p11 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ops.with_color_map(|_| {});
        }));
        assert!(p11.is_err());

        // Round 2 Probe 9: FillYData(8, 8, hbd = true) on 8-bit source.
        let r2_p9 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ops.ffi(PalFfi::FillYData(8, 8, true, &mut dst[..64], &mut bounds));
        }));
        assert!(r2_p9.is_err());

        // Set up an 8x8 Y adapter with heap-zeroed cpi/seq_params/mbmi for Round 2 Probe 8 & CopyBestToMap.
        let mut cpi: Box<AV1_COMP> = unsafe { Box::new_zeroed().assume_init() };
        let mut seq: Box<SequenceHeader> = unsafe { Box::new_zeroed().assume_init() };
        seq.bit_depth = 8;
        seq.use_highbitdepth = 0;
        cpi.common.seq_params = &raw mut *seq;
        let mut best_mbmi: Box<MB_MODE_INFO> = unsafe { Box::new_zeroed().assume_init() };
        let mut ops_y = unsafe {
            raw_palette::RawPaletteOps::new(raw_palette::PaletteArgs::for_y(
                &raw const *cpi,
                &raw mut *x,
                BLOCK_8X8,
                0,
                &raw mut *best_mbmi,
                best_map.as_mut_ptr(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
            ))
        };
        let mut meta = PalMeta {
            allow_sct: 0,
            is_hbd: false,
            bit_depth: 8,
            bw: 0,
            bh: 0,
            rows: 0,
            cols: 0,
            rdmult: 0,
            color_palette_thresh: 0,
            use_nonrd_pick_mode: 0,
            inc_color_thresh: false,
            high_source_sad: 0,
            source_variance: 0,
            color_sensitivity: [0; 2],
            min_dist_inter_uv: 0,
            prune_luma_level: 0,
            prune_search_level: 0,
            early_term_chroma: false,
        };

        // Round 2 Probe 8: ReadMeta(0, BLOCK_128X128) rejected (disallowed palette size & exceeds cmap_cap).
        let r2_p8 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ops_y.ffi(PalFfi::ReadMeta(0, BLOCK_128X128, &mut meta));
        }));
        assert!(r2_p8.is_err());

        // Valid ReadMeta(0, BLOCK_8X8), then CopyBestToMap before any CommitBestY must panic.
        assert_eq!(ops_y.ffi(PalFfi::ReadMeta(0, BLOCK_8X8, &mut meta)), 0);
        let r2_copy_before_commit = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ops_y.ffi(PalFfi::CopyBestToMap);
        }));
        assert!(r2_copy_before_commit.is_err());
    }
}
