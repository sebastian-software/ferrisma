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
use crate::av1::common::blockd::{
    av1_allow_palette, av1_get_block_dimensions, block_signals_txsize, is_inter_block,
};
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
use crate::platform::c_assert;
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
    pub(super) fn fill_y_row<T: Copy + Into<i32>>(
        src_row: &[T],
        dst_row: &mut [MaybeUninit<i16>],
        lower_bound: &mut i32,
        upper_bound: &mut i32,
    ) {
        for (&s, dst) in src_row.iter().zip(dst_row.iter_mut()) {
            let val: i32 = s.into();
            dst.write(val as i16);
            if val < *lower_bound {
                *lower_bound = val;
            }
            if val > *upper_bound {
                *upper_bound = val;
            }
        }
    }

    #[inline]
    pub(super) fn fill_uv_row_with_bounds<T: Copy + Into<i32>>(
        src_u: &[T],
        src_v: &[T],
        dst_row: &mut [MaybeUninit<i16>],
        lb_u: &mut i32,
        ub_u: &mut i32,
        lb_v: &mut i32,
        ub_v: &mut i32,
    ) {
        for ((&su, &sv), dst_pair) in src_u
            .iter()
            .zip(src_v.iter())
            .zip(dst_row.chunks_exact_mut(2))
        {
            let vu: i32 = su.into();
            let vv: i32 = sv.into();
            dst_pair[0].write(vu as i16);
            dst_pair[1].write(vv as i16);
            if vu < *lb_u {
                *lb_u = vu;
            } else if vu > *ub_u {
                *ub_u = vu;
            }
            if vv < *lb_v {
                *lb_v = vv;
            } else if vv > *ub_v {
                *ub_v = vv;
            }
        }
    }

    #[inline]
    pub(super) fn fill_uv_row<T: Copy + Into<i32>>(
        src_u: &[T],
        src_v: &[T],
        dst_row: &mut [MaybeUninit<i16>],
    ) {
        for ((&su, &sv), dst_pair) in src_u
            .iter()
            .zip(src_v.iter())
            .zip(dst_row.chunks_exact_mut(2))
        {
            let vu: i32 = su.into();
            let vv: i32 = sv.into();
            dst_pair[0].write(vu as i16);
            dst_pair[1].write(vv as i16);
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
}

// SAFETY: caller guarantees `n_colors >= 0`, `colors` points to `n_colors`
// readable `u16`s, `out_cache_colors` points to `n_colors` writable `i32`s,
// and when `n_cache > 0`, `color_cache` points to `n_cache` readable `u16`s
// and `cache_color_found` points to `n_cache` writable `u8`s.
pub unsafe extern "C-unwind" fn av1_index_color_cache(
    color_cache: *const u16,
    n_cache: i32,
    colors: *const u16,
    n_colors: i32,
    cache_color_found: *mut u8,
    out_cache_colors: *mut i32,
) -> i32 {
    let cache_slice = if n_cache > 0 {
        core::slice::from_raw_parts(color_cache, n_cache as usize)
    } else {
        &[]
    };
    let found_slice = if n_cache > 0 {
        core::slice::from_raw_parts_mut(
            cache_color_found.cast::<MaybeUninit<u8>>(),
            n_cache as usize,
        )
    } else {
        &mut []
    };
    let colors_slice = if n_colors > 0 {
        core::slice::from_raw_parts(colors, n_colors as usize)
    } else {
        &[]
    };
    let out_slice = if n_colors > 0 {
        core::slice::from_raw_parts_mut(
            out_cache_colors.cast::<MaybeUninit<i32>>(),
            n_colors as usize,
        )
    } else {
        &mut []
    };
    safe::index_color_cache(cache_slice, colors_slice, found_slice, out_slice)
}

// SAFETY: caller guarantees `pmi` points to a valid `PALETTE_MODE_INFO` and
// `zero_count`/`min_bits` are valid for writes.
pub unsafe extern "C-unwind" fn av1_get_palette_delta_bits_v(
    pmi: *const PALETTE_MODE_INFO,
    bit_depth: i32,
    zero_count: *mut i32,
    min_bits: *mut i32,
) -> i32 {
    let n = (*pmi).palette_size[1] as usize;
    let v_start = 2 * PALETTE_MAX_SIZE as usize;
    let (bits, zc, mb) =
        safe::get_palette_delta_bits_v(&(&(*pmi).palette_colors)[v_start..v_start + n], bit_depth);
    zero_count.write(zc);
    min_bits.write(mb);
    bits
}

// SAFETY: caller guarantees `pmi` points to a valid `PALETTE_MODE_INFO` and,
// when `n_cache > 0`, `color_cache` points to `n_cache` readable `u16`s.
pub unsafe extern "C-unwind" fn av1_palette_color_cost_y(
    pmi: *const PALETTE_MODE_INFO,
    color_cache: *const u16,
    n_cache: i32,
    bit_depth: i32,
) -> i32 {
    let cache = if n_cache > 0 {
        core::slice::from_raw_parts(color_cache, n_cache as usize)
    } else {
        &[]
    };
    safe::palette_color_cost_y(&*pmi, cache, bit_depth)
}

// SAFETY: caller guarantees `pmi` points to a valid `PALETTE_MODE_INFO` and,
// when `n_cache > 0`, `color_cache` points to `n_cache` readable `u16`s.
pub unsafe extern "C-unwind" fn av1_palette_color_cost_uv(
    pmi: *const PALETTE_MODE_INFO,
    color_cache: *const u16,
    n_cache: i32,
    bit_depth: i32,
) -> i32 {
    let cache = if n_cache > 0 {
        core::slice::from_raw_parts(color_cache, n_cache as usize)
    } else {
        &[]
    };
    safe::palette_color_cost_uv(&*pmi, cache, bit_depth)
}

// SAFETY: caller guarantees `data` points to `n` readable `i16` values,
// `centroids` points to `k` readable `i16` values (`n > 0`, `k > 0`),
// `indices` points to `n` writable (possibly uninitialized) `u8` values, and
// `dist` is either null or valid for writes.
pub unsafe extern "C-unwind" fn av1_calc_indices_dim1_c(
    data: *const i16,
    centroids: *const i16,
    indices: *mut u8,
    dist: *mut i64,
    n: i32,
    k: i32,
) {
    let data_s = core::slice::from_raw_parts(data, n as usize);
    let cent_s = core::slice::from_raw_parts(centroids, k as usize);
    let idx_s = core::slice::from_raw_parts_mut(indices.cast::<MaybeUninit<u8>>(), n as usize);
    let mut dist_val = 0i64;
    if dist.is_null() {
        safe::calc_indices_dim1(data_s, cent_s, idx_s, None);
    } else {
        safe::calc_indices_dim1(data_s, cent_s, idx_s, Some(&mut dist_val));
        dist.write(dist_val);
    }
}

// SAFETY: caller guarantees `n > 0`, `n <= 4096`, `k > 0`, `k <= 8`, `data`
// points to `n` readable `i16` values, `centroids` points to `k` initialized
// writable `i16` values, and `indices` points to `n` writable (possibly
// uninitialized) `u8` values.
pub unsafe extern "C-unwind" fn av1_k_means_dim1(
    data: *const i16,
    centroids: *mut i16,
    indices: *mut u8,
    n: i32,
    k: i32,
    max_itr: i32,
) {
    c_assert!(
        n <= 64 * 64,
        c"n <= MAX_PALETTE_BLOCK_WIDTH * MAX_PALETTE_BLOCK_HEIGHT",
        c"upstream/aom/av1/encoder/k_means_template.h",
        115,
        c"av1_k_means_dim1"
    );
    let n_u = n as usize;
    let k_u = k as usize;
    let data_s = core::slice::from_raw_parts(data, n_u);
    let cent_s = core::slice::from_raw_parts_mut(centroids, k_u);
    let idx_uninit = core::slice::from_raw_parts_mut(indices.cast::<MaybeUninit<u8>>(), n_u);
    let mut init_dist = 0i64;
    safe::calc_indices_dim1(data_s, cent_s, idx_uninit, Some(&mut init_dist));

    // All `n_u` bytes of `indices` are now initialized; initialize only the
    // active `n_u` bytes of `indices_tmp` to avoid zeroing 4 KiB on small blocks.
    let mut indices_tmp_storage = [MaybeUninit::<u8>::uninit(); 4096];
    let tmp_ptr = indices_tmp_storage.as_mut_ptr().cast::<u8>();
    core::ptr::write_bytes(tmp_ptr, 0, n_u);
    let idx_init = core::slice::from_raw_parts_mut(indices, n_u);
    let idx_tmp = core::slice::from_raw_parts_mut(tmp_ptr, n_u);
    safe::k_means_dim1_after_init(data_s, cent_s, idx_init, idx_tmp, init_dist, max_itr);
}

// SAFETY: caller guarantees `data` points to `2 * n` readable `i16` values,
// `centroids` points to `2 * k` readable `i16` values (`n > 0`, `k > 0`),
// `indices` points to `n` writable (possibly uninitialized) `u8` values, and
// `dist` is either null or valid for writes.
pub unsafe extern "C-unwind" fn av1_calc_indices_dim2_c(
    data: *const i16,
    centroids: *const i16,
    indices: *mut u8,
    dist: *mut i64,
    n: i32,
    k: i32,
) {
    let data_s = core::slice::from_raw_parts(data, (n as usize) * 2);
    let cent_s = core::slice::from_raw_parts(centroids, (k as usize) * 2);
    let idx_s = core::slice::from_raw_parts_mut(indices.cast::<MaybeUninit<u8>>(), n as usize);
    let mut dist_val = 0i64;
    if dist.is_null() {
        safe::calc_indices_dim2(data_s, cent_s, idx_s, None);
    } else {
        safe::calc_indices_dim2(data_s, cent_s, idx_s, Some(&mut dist_val));
        dist.write(dist_val);
    }
}

// SAFETY: caller guarantees `n > 0`, `n <= 4096`, `k > 0`, `k <= 8`, `data`
// points to `2 * n` readable `i16` values, `centroids` points to `2 * k`
// initialized writable `i16` values, and `indices` points to `n` writable
// (possibly uninitialized) `u8` values.
pub unsafe extern "C-unwind" fn av1_k_means_dim2(
    data: *const i16,
    centroids: *mut i16,
    indices: *mut u8,
    n: i32,
    k: i32,
    max_itr: i32,
) {
    c_assert!(
        n <= 64 * 64,
        c"n <= MAX_PALETTE_BLOCK_WIDTH * MAX_PALETTE_BLOCK_HEIGHT",
        c"upstream/aom/av1/encoder/k_means_template.h",
        115,
        c"av1_k_means_dim2"
    );
    let n_u = n as usize;
    let k2 = (k as usize) * 2;
    let data_s = core::slice::from_raw_parts(data, n_u * 2);
    let cent_s = core::slice::from_raw_parts_mut(centroids, k2);
    let idx_uninit = core::slice::from_raw_parts_mut(indices.cast::<MaybeUninit<u8>>(), n_u);
    let mut init_dist = 0i64;
    safe::calc_indices_dim2(data_s, cent_s, idx_uninit, Some(&mut init_dist));

    let mut indices_tmp_storage = [MaybeUninit::<u8>::uninit(); 4096];
    let tmp_ptr = indices_tmp_storage.as_mut_ptr().cast::<u8>();
    core::ptr::write_bytes(tmp_ptr, 0, n_u);
    let idx_init = core::slice::from_raw_parts_mut(indices, n_u);
    let idx_tmp = core::slice::from_raw_parts_mut(tmp_ptr, n_u);
    safe::k_means_dim2_after_init(data_s, cent_s, idx_init, idx_tmp, init_dist, max_itr);
}

struct PaletteYSearchCtx {
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mbmi: *mut MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    dc_mode_cost: i32,
    data: *const i16,
    rows: i32,
    cols: i32,
    block_width: i32,
    block_height: i32,
    color_cache: *const u16,
    n_cache: usize,
    best_mbmi: *mut MB_MODE_INFO,
    best_palette_color_map: *mut u8,
    best_rd: *mut i64,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    beat_best_rd: *mut i32,
    ctx: *mut PICK_MODE_CONTEXT,
    tx_type_map: *mut u8,
    discount_color_cost: i32,
}

// SAFETY: caller guarantees all pointers in `s` are valid for the duration of
// the palette Y search and `centroids` has length `n`.
unsafe fn palette_rd_y(
    s: &PaletteYSearchCtx,
    centroids: &mut [i16],
    do_header_rd_based_gating: bool,
    beat_best_palette_rd: Option<&mut bool>,
    do_header_rd_based_breakout: Option<&mut bool>,
) {
    if let Some(breakout) = do_header_rd_based_breakout {
        *breakout = false;
        return palette_rd_y_inner(
            s,
            centroids,
            do_header_rd_based_gating,
            beat_best_palette_rd,
            Some(breakout),
        );
    }
    palette_rd_y_inner(
        s,
        centroids,
        do_header_rd_based_gating,
        beat_best_palette_rd,
        None,
    );
}

// SAFETY: same preconditions as `palette_rd_y`.
unsafe fn palette_rd_y_inner(
    s: &PaletteYSearchCtx,
    centroids: &mut [i16],
    do_header_rd_based_gating: bool,
    beat_best_palette_rd: Option<&mut bool>,
    do_header_rd_based_breakout: Option<&mut bool>,
) {
    let seq = (&raw const (*s.cpi).common.seq_params).read();
    let bit_depth = (&raw const (*seq).bit_depth).read() as i32;
    let use_hbd = (&raw const (*seq).use_highbitdepth).read() != 0;
    let cache = if s.n_cache > 0 {
        core::slice::from_raw_parts(s.color_cache, s.n_cache)
    } else {
        &[]
    };
    safe::optimize_palette_colors(cache, centroids.len(), 1, centroids, bit_depth);
    let num_unique = safe::remove_duplicates(centroids);
    if (num_unique as i32) < PALETTE_MIN_SIZE {
        return;
    }

    let pmi = &mut (*s.mbmi).palette_mode_info;
    safe::write_clipped_y_palette(
        &centroids[..num_unique],
        &mut pmi.palette_colors,
        use_hbd,
        bit_depth,
    );
    pmi.palette_size[0] = num_unique as u8;

    let xd = &raw mut (*s.x).e_mbd;
    let color_map = (*xd).plane[0].color_index_map;
    let n_pts = (s.rows * s.cols) as usize;
    let data_s = core::slice::from_raw_parts(s.data, n_pts);
    let map_uninit = core::slice::from_raw_parts_mut(
        color_map.cast::<MaybeUninit<u8>>(),
        (s.block_width * s.block_height) as usize,
    );
    safe::calc_indices_dim1(
        data_s,
        &centroids[..num_unique],
        &mut map_uninit[..n_pts],
        None,
    );
    safe::extend_palette_color_map(
        map_uninit,
        s.cols as usize,
        s.rows as usize,
        s.block_width as usize,
        s.block_height as usize,
    );

    let mut tokenonly_rd_stats: RD_STATS = core::mem::zeroed();
    let this_rate: i32;
    if do_header_rd_based_gating {
        c_assert!(
            do_header_rd_based_breakout.is_some(),
            c"do_header_rd_based_breakout != NULL",
            c"upstream/aom/av1/encoder/palette.c",
            272,
            c"palette_rd_y"
        );
        let palette_mode_rate = intra_mode_info_cost_y(
            s.cpi,
            s.x,
            s.mbmi,
            s.bsize,
            s.dc_mode_cost,
            s.discount_color_cost,
        );
        let header_rd = safe::calc_rd(palette_mode_rate, (*s.x).rdmult, 0);
        let header_rd_shift = i32::from(
            (&raw const (*s.cpi).sf.intra_sf.prune_luma_palette_size_search_level).read() == 1,
        );
        if (header_rd >> header_rd_shift) > *s.best_rd {
            if let Some(breakout) = do_header_rd_based_breakout {
                *breakout = true;
            }
            return;
        }
        av1_pick_uniform_tx_size_type_yrd(
            s.cpi,
            s.x,
            &raw mut tokenonly_rd_stats,
            s.bsize,
            *s.best_rd,
        );
        if tokenonly_rd_stats.rate == i32::MAX {
            return;
        }
        this_rate = tokenonly_rd_stats.rate + palette_mode_rate;
    } else {
        av1_pick_uniform_tx_size_type_yrd(
            s.cpi,
            s.x,
            &raw mut tokenonly_rd_stats,
            s.bsize,
            *s.best_rd,
        );
        if tokenonly_rd_stats.rate == i32::MAX {
            return;
        }
        this_rate = tokenonly_rd_stats.rate
            + intra_mode_info_cost_y(
                s.cpi,
                s.x,
                s.mbmi,
                s.bsize,
                s.dc_mode_cost,
                s.discount_color_cost,
            );
    }

    let this_rd = safe::calc_rd(this_rate, (*s.x).rdmult, tokenonly_rd_stats.dist);
    if (*xd).lossless[(*s.mbmi).segment_id() as usize] == 0
        && block_signals_txsize((*s.mbmi).bsize) != 0
    {
        tokenonly_rd_stats.rate -= tx_size_cost(s.x, s.bsize, (*s.mbmi).tx_size);
    }
    store_winner_mode_stats(
        s.cpi,
        s.x,
        s.mbmi,
        core::ptr::null_mut(),
        core::ptr::null_mut(),
        core::ptr::null_mut(),
        THR_DC as THR_MODES,
        color_map,
        s.bsize,
        this_rd,
        (&raw const (*s.cpi).sf.winner_mode_sf.multi_winner_mode_type).read() as i32,
        1,
    );
    if this_rd < *s.best_rd {
        *s.best_rd = this_rd;
        if !s.beat_best_rd.is_null() {
            *s.beat_best_rd = 1;
        }
        let area = (s.block_width * s.block_height) as usize;
        if area > 0 {
            let src_map = core::slice::from_raw_parts(color_map, area);
            let dst_map = core::slice::from_raw_parts_mut(
                s.best_palette_color_map.cast::<MaybeUninit<u8>>(),
                area,
            );
            safe::copy_to_uninit_u8(dst_map, src_map);
        }
        *s.best_mbmi = *s.mbmi;
        let num_blk = (*s.ctx).num_4x4_blk as usize;
        if num_blk > 0 {
            let src_tx = core::slice::from_raw_parts((*xd).tx_type_map, num_blk);
            let dst_tx =
                core::slice::from_raw_parts_mut(s.tx_type_map.cast::<MaybeUninit<u8>>(), num_blk);
            safe::copy_to_uninit_u8(dst_tx, src_tx);
        }
        if !s.rate.is_null() {
            *s.rate = this_rate;
        }
        if !s.rate_tokenonly.is_null() {
            *s.rate_tokenonly = tokenonly_rd_stats.rate;
        }
        if !s.distortion.is_null() {
            *s.distortion = tokenonly_rd_stats.dist;
        }
        if !s.skippable.is_null() {
            *s.skippable = tokenonly_rd_stats.skip_txfm;
        }
        if let Some(beat) = beat_best_palette_rd {
            *beat = true;
        }
    }
}

// SAFETY: caller guarantees `s` is valid and `top_colors` covers up to `max(start_n, end_n)`.
unsafe fn perform_top_color_palette_search(
    s: &PaletteYSearchCtx,
    top_colors: &[i16; 8],
    start_n: i32,
    end_n: i32,
    step_size: i32,
    do_header_rd_based_gating: bool,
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
    let prune_level = (&raw const (*s.cpi).sf.intra_sf.prune_palette_search_level).read();
    let mut centroids = [0i16; 8];
    let mut n = start_n;
    let mut top_color_winner = end_n;
    while !safe::is_iter_over(n, end_n, step_size) {
        let mut beat_best_palette_rd = false;
        let mut do_header_rd_based_breakout = false;
        let n_u = n as usize;
        centroids[..n_u].copy_from_slice(&top_colors[..n_u]);
        palette_rd_y(
            s,
            &mut centroids[..n_u],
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
        } else if prune_level == 2 {
            return top_color_winner;
        }
        n += step_size;
    }
    top_color_winner
}

// SAFETY: caller guarantees `s` is valid and `color_map` covers `rows * cols` writable bytes.
unsafe fn perform_k_means_palette_search(
    s: &PaletteYSearchCtx,
    lower_bound: i32,
    upper_bound: i32,
    start_n: i32,
    end_n: i32,
    step_size: i32,
    do_header_rd_based_gating: bool,
    last_n_searched: &mut i32,
    color_map: *mut u8,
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
    let prune_level = (&raw const (*s.cpi).sf.intra_sf.prune_palette_search_level).read();
    let data_points = s.rows * s.cols;
    let mut centroids = [0i16; 8];
    let mut n = start_n;
    let mut top_color_winner = end_n;
    while !safe::is_iter_over(n, end_n, step_size) {
        let mut beat_best_palette_rd = false;
        let mut do_header_rd_based_breakout = false;
        let n_u = n as usize;
        safe::init_linear_centroids_dim1(&mut centroids[..n_u], lower_bound, upper_bound, n);
        av1_k_means_dim1(
            s.data,
            centroids.as_mut_ptr(),
            color_map,
            data_points,
            n,
            MAX_ITR,
        );
        palette_rd_y(
            s,
            &mut centroids[..n_u],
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
        } else if prune_level == 2 {
            return top_color_winner;
        }
        n += step_size;
    }
    top_color_winner
}

// SAFETY: caller guarantees `src` covers `rows` rows of `cols` samples at
// `src_stride` (encoded via `CONVERT_TO_BYTEPTR` when `is_high_bitdepth`),
// and `data` points to `rows * cols` writable (possibly uninitialized) `i16`s.
unsafe fn fill_y_data_and_bounds(
    src: *const u8,
    src_stride: i32,
    rows: i32,
    cols: i32,
    is_high_bitdepth: bool,
    data: *mut i16,
) -> (i32, i32) {
    let r_u = rows as usize;
    let c_u = cols as usize;
    let stride = src_stride as isize;
    let dst_base = data.cast::<MaybeUninit<i16>>();
    if is_high_bitdepth {
        let src16 = CONVERT_TO_SHORTPTR(src) as *const u16;
        let first = *src16 as i32;
        let mut lb = first;
        let mut ub = first;
        for r in 0..r_u {
            let s_row = core::slice::from_raw_parts(src16.offset(r as isize * stride), c_u);
            let d_row = core::slice::from_raw_parts_mut(dst_base.add(r * c_u), c_u);
            safe::fill_y_row(s_row, d_row, &mut lb, &mut ub);
        }
        (lb, ub)
    } else {
        let first = *src as i32;
        let mut lb = first;
        let mut ub = first;
        for r in 0..r_u {
            let s_row = core::slice::from_raw_parts(src.offset(r as isize * stride), c_u);
            let d_row = core::slice::from_raw_parts_mut(dst_base.add(r * c_u), c_u);
            safe::fill_y_row(s_row, d_row, &mut lb, &mut ub);
        }
        (lb, ub)
    }
}

// SAFETY: caller guarantees `cpi` is valid, `x` and all output pointers are
// exclusively accessible for this block, and `allow_palette` holds for `bsize`.
pub unsafe extern "C-unwind" fn av1_rd_pick_palette_intra_sby(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    dc_mode_cost: i32,
    best_mbmi: *mut MB_MODE_INFO,
    best_palette_color_map: *mut u8,
    best_rd: *mut i64,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    beat_best_rd: *mut i32,
    ctx: *mut PICK_MODE_CONTEXT,
    tx_type_map: *mut u8,
) {
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    c_assert!(
        is_inter_block(mbmi) == 0,
        c"!is_inter_block(mbmi)",
        c"upstream/aom/av1/encoder/palette.c",
        547,
        c"av1_rd_pick_palette_intra_sby"
    );
    let allow_sct = (&raw const (*cpi).common.features.allow_screen_content_tools).read() as i32;
    c_assert!(
        av1_allow_palette(allow_sct, bsize) != 0,
        c"av1_allow_palette(cpi->common.features.allow_screen_content_tools, bsize)",
        c"upstream/aom/av1/encoder/palette.c",
        549,
        c"av1_rd_pick_palette_intra_sby"
    );
    let src_stride = (*x).plane[0].src.stride;
    let src = (*x).plane[0].src.buf;
    let mut block_width = 0i32;
    let mut block_height = 0i32;
    let mut rows = 0i32;
    let mut cols = 0i32;
    av1_get_block_dimensions(
        bsize,
        0,
        xd,
        &raw mut block_width,
        &raw mut block_height,
        &raw mut rows,
        &raw mut cols,
    );
    let seq_params = (&raw const (*cpi).common.seq_params).read();
    let is_hbd = (&raw const (*seq_params).use_highbitdepth).read() != 0;
    let bit_depth = (&raw const (*seq_params).bit_depth).read() as i32;
    let discount_color_cost = (&raw const (*cpi).sf.rt_sf.discount_color_cost).read();

    let mut count_buf = MaybeUninit::<[i32; 4096]>::uninit();
    let mut colors = 0i32;
    let mut colors_threshold = 0i32;
    if is_hbd {
        let mut count_buf_8bit = MaybeUninit::<[i32; 256]>::uninit();
        av1_count_colors_highbd(
            src,
            src_stride,
            rows,
            cols,
            bit_depth,
            count_buf.as_mut_ptr().cast::<i32>(),
            count_buf_8bit.as_mut_ptr().cast::<i32>(),
            &raw mut colors_threshold,
            &raw mut colors,
        );
    } else {
        av1_count_colors(
            src,
            src_stride,
            rows,
            cols,
            count_buf.as_mut_ptr().cast::<i32>(),
            &raw mut colors,
        );
        colors_threshold = colors;
    }

    let color_map = (*xd).plane[0].color_index_map;
    let color_thresh_palette = safe::adjusted_color_thresh_palette(
        (*x).color_palette_thresh,
        (&raw const (*cpi).sf.rt_sf.use_nonrd_pick_mode).read(),
        (&raw const (*cpi).sf.rt_sf.increase_color_thresh_palette).read(),
        (&raw const (*cpi).rc.high_source_sad).read(),
        (*x).source_variance,
        (*x).color_sensitivity,
        (*x).min_dist_inter_uv,
        bsize,
    );

    if colors_threshold > 1 && colors_threshold <= color_thresh_palette {
        let data = ((*(*x).palette_buffer).kmeans_data_buf).as_mut_ptr();
        let (lower_bound, upper_bound) =
            fill_y_data_and_bounds(src, src_stride, rows, cols, is_hbd, data);
        (*mbmi).mode = DC_PRED as PREDICTION_MODE;
        (*mbmi).filter_intra_mode_info.use_filter_intra = 0;

        let mut color_cache = [0u16; 16];
        let n_cache = av1_get_palette_cache(xd, 0, color_cache.as_mut_ptr()) as usize;
        let mut top_colors = [0i16; 8];
        let count_len = 1usize << bit_depth;
        let count_slice = core::slice::from_raw_parts(count_buf.as_ptr().cast::<i32>(), count_len);
        safe::find_top_colors(count_slice, colors.min(8) as usize, &mut top_colors);

        let search = PaletteYSearchCtx {
            cpi,
            x,
            mbmi,
            bsize,
            dc_mode_cost,
            data,
            rows,
            cols,
            block_width,
            block_height,
            color_cache: color_cache.as_ptr(),
            n_cache,
            best_mbmi,
            best_palette_color_map,
            best_rd,
            rate,
            rate_tokenonly,
            distortion,
            skippable,
            beat_best_rd,
            ctx,
            tx_type_map,
            discount_color_cost,
        };
        let do_header_rd_based_gating =
            (&raw const (*cpi).sf.intra_sf.prune_luma_palette_size_search_level).read() != 0;
        let prune_palette_search_level =
            (&raw const (*cpi).sf.intra_sf.prune_palette_search_level).read();
        let mut unused = 0i32;

        if prune_palette_search_level == 1 && colors > PALETTE_MIN_SIZE {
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
            let top_color_winner = perform_top_color_palette_search(
                &search,
                &top_colors,
                min_n,
                max_n + 1,
                step_size,
                do_header_rd_based_gating,
                &mut unused,
            );
            if top_color_winner <= max_n {
                let (s2_min, s2_max, s2_step) = safe::set_stage2_params(top_color_winner, max_n);
                perform_top_color_palette_search(
                    &search,
                    &top_colors,
                    s2_min,
                    s2_max + 1,
                    s2_step,
                    false,
                    &mut unused,
                );
            }
            let k_means_winner = perform_k_means_palette_search(
                &search,
                lower_bound,
                upper_bound,
                min_n,
                max_n + 1,
                step_size,
                do_header_rd_based_gating,
                &mut unused,
                color_map,
            );
            if k_means_winner <= max_n {
                let (s2_min, s2_max, s2_step) = safe::set_stage2_params(k_means_winner, max_n);
                perform_k_means_palette_search(
                    &search,
                    lower_bound,
                    upper_bound,
                    s2_min,
                    s2_max + 1,
                    s2_step,
                    false,
                    &mut unused,
                    color_map,
                );
            }
        } else {
            let max_n = colors.min(8);
            let min_n = PALETTE_MIN_SIZE;
            let mut last_n_searched = min_n;
            perform_top_color_palette_search(
                &search,
                &top_colors,
                min_n,
                max_n + 1,
                1,
                do_header_rd_based_gating,
                &mut last_n_searched,
            );
            if last_n_searched < max_n {
                perform_top_color_palette_search(
                    &search,
                    &top_colors,
                    max_n,
                    last_n_searched,
                    -1,
                    false,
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
                palette_rd_y(&search, &mut centroids, false, None, None);
            } else {
                last_n_searched = min_n;
                perform_k_means_palette_search(
                    &search,
                    lower_bound,
                    upper_bound,
                    min_n,
                    max_n + 1,
                    1,
                    do_header_rd_based_gating,
                    &mut last_n_searched,
                    color_map,
                );
                if last_n_searched < max_n {
                    perform_k_means_palette_search(
                        &search,
                        lower_bound,
                        upper_bound,
                        max_n,
                        last_n_searched,
                        -1,
                        false,
                        &mut unused,
                        color_map,
                    );
                }
            }
        }
    }

    if (*best_mbmi).palette_mode_info.palette_size[0] > 0 {
        let area = (block_width * block_height) as usize;
        if area > 0 {
            let src_map = core::slice::from_raw_parts(best_palette_color_map, area);
            let dst_map =
                core::slice::from_raw_parts_mut(color_map.cast::<MaybeUninit<u8>>(), area);
            safe::copy_to_uninit_u8(dst_map, src_map);
        }
    }
    *mbmi = *best_mbmi;
}

// SAFETY: caller guarantees `cpi` is valid, `x` and all output pointers are
// exclusively accessible for this block, and `allow_palette` holds for `(*mbmi).bsize`.
pub unsafe extern "C-unwind" fn av1_rd_pick_palette_intra_sbuv(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    dc_mode_cost: i32,
    best_palette_color_map: *mut u8,
    best_mbmi: *mut MB_MODE_INFO,
    best_rd: *mut i64,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
) {
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    c_assert!(
        is_inter_block(mbmi) == 0,
        c"!is_inter_block(mbmi)",
        c"upstream/aom/av1/encoder/palette.c",
        772,
        c"av1_rd_pick_palette_intra_sbuv"
    );
    let allow_sct = (&raw const (*cpi).common.features.allow_screen_content_tools).read() as i32;
    c_assert!(
        av1_allow_palette(allow_sct, (*mbmi).bsize) != 0,
        c"av1_allow_palette(cpi->common.features.allow_screen_content_tools, mbmi->bsize)",
        c"upstream/aom/av1/encoder/palette.c",
        774,
        c"av1_rd_pick_palette_intra_sbuv"
    );
    let pmi = &raw mut (*mbmi).palette_mode_info;
    let bsize = (*mbmi).bsize;
    let seq_params = (&raw const (*cpi).common.seq_params).read();
    let is_hbd = (&raw const (*seq_params).use_highbitdepth).read() != 0;
    let bit_depth = (&raw const (*seq_params).bit_depth).read() as i32;

    let src_stride = (*x).plane[1].src.stride;
    let src_u = (*x).plane[1].src.buf;
    let src_v = (*x).plane[2].src.buf;
    let color_map = (*xd).plane[1].color_index_map;
    let mut plane_block_width = 0i32;
    let mut plane_block_height = 0i32;
    let mut rows = 0i32;
    let mut cols = 0i32;
    av1_get_block_dimensions(
        bsize,
        1,
        xd,
        &raw mut plane_block_width,
        &raw mut plane_block_height,
        &raw mut rows,
        &raw mut cols,
    );
    (*mbmi).uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;

    let mut colors_u = 0i32;
    let mut colors_v = 0i32;
    let mut colors_threshold_u = 0i32;
    let mut colors_threshold_v = 0i32;
    if is_hbd {
        let mut count_buf = MaybeUninit::<[i32; 4096]>::uninit();
        let mut count_buf_8bit = MaybeUninit::<[i32; 256]>::uninit();
        av1_count_colors_highbd(
            src_u,
            src_stride,
            rows,
            cols,
            bit_depth,
            count_buf.as_mut_ptr().cast::<i32>(),
            count_buf_8bit.as_mut_ptr().cast::<i32>(),
            &raw mut colors_threshold_u,
            &raw mut colors_u,
        );
        av1_count_colors_highbd(
            src_v,
            src_stride,
            rows,
            cols,
            bit_depth,
            count_buf.as_mut_ptr().cast::<i32>(),
            count_buf_8bit.as_mut_ptr().cast::<i32>(),
            &raw mut colors_threshold_v,
            &raw mut colors_v,
        );
    } else {
        let mut count_buf = MaybeUninit::<[i32; 256]>::uninit();
        av1_count_colors(
            src_u,
            src_stride,
            rows,
            cols,
            count_buf.as_mut_ptr().cast::<i32>(),
            &raw mut colors_u,
        );
        av1_count_colors(
            src_v,
            src_stride,
            rows,
            cols,
            count_buf.as_mut_ptr().cast::<i32>(),
            &raw mut colors_v,
        );
        colors_threshold_u = colors_u;
        colors_threshold_v = colors_v;
    }

    let mut color_cache = [0u16; 16];
    let n_cache = av1_get_palette_cache(xd, 1, color_cache.as_mut_ptr()) as usize;
    let colors_threshold = colors_threshold_u.max(colors_threshold_v);
    let area = (plane_block_width * plane_block_height) as usize;

    if colors_threshold > 1 && colors_threshold <= 64 {
        const MAX_ITR: i32 = 50;
        let data = ((*(*x).palette_buffer).kmeans_data_buf).as_mut_ptr();
        let r_u = rows as usize;
        let c_u = cols as usize;
        let stride = src_stride as isize;
        let dst_base = data.cast::<MaybeUninit<i16>>();

        let (lb_u, ub_u, lb_v, ub_v) = if is_hbd {
            let u16p = CONVERT_TO_SHORTPTR(src_u) as *const u16;
            let v16p = CONVERT_TO_SHORTPTR(src_v) as *const u16;
            let mut lbu = *u16p as i32;
            let mut ubu = lbu;
            let mut lbv = *v16p as i32;
            let mut ubv = lbv;
            for r in 0..r_u {
                let u_row = core::slice::from_raw_parts(u16p.offset(r as isize * stride), c_u);
                let v_row = core::slice::from_raw_parts(v16p.offset(r as isize * stride), c_u);
                let d_row = core::slice::from_raw_parts_mut(dst_base.add(r * c_u * 2), c_u * 2);
                safe::fill_uv_row_with_bounds(
                    u_row, v_row, d_row, &mut lbu, &mut ubu, &mut lbv, &mut ubv,
                );
            }
            (lbu, ubu, lbv, ubv)
        } else {
            let mut lbu = *src_u as i32;
            let mut ubu = lbu;
            let mut lbv = *src_v as i32;
            let mut ubv = lbv;
            for r in 0..r_u {
                let u_row = core::slice::from_raw_parts(src_u.offset(r as isize * stride), c_u);
                let v_row = core::slice::from_raw_parts(src_v.offset(r as isize * stride), c_u);
                let d_row = core::slice::from_raw_parts_mut(dst_base.add(r * c_u * 2), c_u * 2);
                safe::fill_uv_row_with_bounds(
                    u_row, v_row, d_row, &mut lbu, &mut ubu, &mut lbv, &mut ubv,
                );
            }
            (lbu, ubu, lbv, ubv)
        };

        let n_pts = r_u * c_u;
        let data_s = core::slice::from_raw_parts(data, n_pts * 2);
        let max_colors = colors_u.max(colors_v).min(PALETTE_MAX_SIZE);
        let early_term =
            (&raw const (*cpi).sf.intra_sf.early_term_chroma_palette_size_search).read() != 0;
        let mut centroids = [0i16; 16];
        let mut tokenonly_rd_stats: RD_STATS = core::mem::zeroed();

        for n in PALETTE_MIN_SIZE..=max_colors {
            let n_u = n as usize;
            safe::init_linear_centroids_dim2(&mut centroids, lb_u, ub_u, lb_v, ub_v, n);
            av1_k_means_dim2(
                data,
                centroids.as_mut_ptr(),
                color_map,
                rows * cols,
                n,
                MAX_ITR,
            );
            safe::optimize_palette_colors(
                &color_cache[..n_cache],
                n_u,
                2,
                &mut centroids,
                bit_depth,
            );
            safe::sort_uv_centroids(&mut centroids, n_u);

            let map_uninit =
                core::slice::from_raw_parts_mut(color_map.cast::<MaybeUninit<u8>>(), area);
            safe::calc_indices_dim2(
                data_s,
                &centroids[..n_u * 2],
                &mut map_uninit[..n_pts],
                None,
            );
            safe::extend_palette_color_map(
                map_uninit,
                c_u,
                r_u,
                plane_block_width as usize,
                plane_block_height as usize,
            );

            (*pmi).palette_size[1] = n as u8;
            safe::write_clipped_uv_palette(
                &centroids,
                n_u,
                &mut (*pmi).palette_colors,
                is_hbd,
                bit_depth,
            );

            let this_rate = if early_term {
                let palette_mode_rate = intra_mode_info_cost_uv(cpi, x, mbmi, bsize, dc_mode_cost);
                let header_rd = safe::calc_rd(palette_mode_rate, (*x).rdmult, 0);
                if header_rd >= *best_rd {
                    break;
                }
                av1_txfm_uvrd(cpi, x, &raw mut tokenonly_rd_stats, bsize, *best_rd);
                if tokenonly_rd_stats.rate == i32::MAX {
                    continue;
                }
                tokenonly_rd_stats.rate + palette_mode_rate
            } else {
                av1_txfm_uvrd(cpi, x, &raw mut tokenonly_rd_stats, bsize, *best_rd);
                if tokenonly_rd_stats.rate == i32::MAX {
                    continue;
                }
                tokenonly_rd_stats.rate + intra_mode_info_cost_uv(cpi, x, mbmi, bsize, dc_mode_cost)
            };

            let this_rd = safe::calc_rd(this_rate, (*x).rdmult, tokenonly_rd_stats.dist);
            if this_rd < *best_rd {
                *best_rd = this_rd;
                *best_mbmi = *mbmi;
                if area > 0 {
                    let src_map = core::slice::from_raw_parts(color_map, area);
                    let dst_map = core::slice::from_raw_parts_mut(
                        best_palette_color_map.cast::<MaybeUninit<u8>>(),
                        area,
                    );
                    safe::copy_to_uninit_u8(dst_map, src_map);
                }
                *rate = this_rate;
                *distortion = tokenonly_rd_stats.dist;
                *rate_tokenonly = tokenonly_rd_stats.rate;
                *skippable = tokenonly_rd_stats.skip_txfm;
            }
        }
    }

    if (*best_mbmi).palette_mode_info.palette_size[1] > 0 && area > 0 {
        let src_map = core::slice::from_raw_parts(best_palette_color_map, area);
        let dst_map = core::slice::from_raw_parts_mut(color_map.cast::<MaybeUninit<u8>>(), area);
        safe::copy_to_uninit_u8(dst_map, src_map);
    }
}

// SAFETY: caller guarantees `cpi` is valid, `x` is exclusively accessible, and
// `(*mbmi).palette_mode_info.palette_size[1] >= 1`.
pub unsafe extern "C-unwind" fn av1_restore_uv_color_map(cpi: *const AV1_COMP, x: *mut MACROBLOCK) {
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    let pmi = &(*mbmi).palette_mode_info;
    let bsize = (*mbmi).bsize;
    let src_stride = (*x).plane[1].src.stride;
    let src_u = (*x).plane[1].src.buf;
    let src_v = (*x).plane[2].src.buf;
    let data = ((*(*x).palette_buffer).kmeans_data_buf).as_mut_ptr();
    let color_map = (*xd).plane[1].color_index_map;
    let is_hbd = (&raw const (*(*cpi).common.seq_params).use_highbitdepth).read() != 0;

    let mut plane_block_width = 0i32;
    let mut plane_block_height = 0i32;
    let mut rows = 0i32;
    let mut cols = 0i32;
    av1_get_block_dimensions(
        bsize,
        1,
        xd,
        &raw mut plane_block_width,
        &raw mut plane_block_height,
        &raw mut rows,
        &raw mut cols,
    );

    let r_u = rows as usize;
    let c_u = cols as usize;
    let stride = src_stride as isize;
    let dst_base = data.cast::<MaybeUninit<i16>>();
    if is_hbd {
        let u16p = CONVERT_TO_SHORTPTR(src_u) as *const u16;
        let v16p = CONVERT_TO_SHORTPTR(src_v) as *const u16;
        for r in 0..r_u {
            let u_row = core::slice::from_raw_parts(u16p.offset(r as isize * stride), c_u);
            let v_row = core::slice::from_raw_parts(v16p.offset(r as isize * stride), c_u);
            let d_row = core::slice::from_raw_parts_mut(dst_base.add(r * c_u * 2), c_u * 2);
            safe::fill_uv_row(u_row, v_row, d_row);
        }
    } else {
        for r in 0..r_u {
            let u_row = core::slice::from_raw_parts(src_u.offset(r as isize * stride), c_u);
            let v_row = core::slice::from_raw_parts(src_v.offset(r as isize * stride), c_u);
            let d_row = core::slice::from_raw_parts_mut(dst_base.add(r * c_u * 2), c_u * 2);
            safe::fill_uv_row(u_row, v_row, d_row);
        }
    }

    let n_u = pmi.palette_size[1] as usize;
    let mut centroids = [0i16; 16];
    for plane in 1..3usize {
        let base = plane * PALETTE_MAX_SIZE as usize;
        for c in 0..n_u {
            centroids[c * 2 + plane - 1] = pmi.palette_colors[base + c] as i16;
        }
    }
    let n_pts = r_u * c_u;
    let area = (plane_block_width * plane_block_height) as usize;
    let data_s = core::slice::from_raw_parts(data, n_pts * 2);
    let map_uninit = core::slice::from_raw_parts_mut(color_map.cast::<MaybeUninit<u8>>(), area);
    safe::calc_indices_dim2(
        data_s,
        &centroids[..n_u * 2],
        &mut map_uninit[..n_pts],
        None,
    );
    safe::extend_palette_color_map(
        map_uninit,
        c_u,
        r_u,
        plane_block_width as usize,
        plane_block_height as usize,
    );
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
}
