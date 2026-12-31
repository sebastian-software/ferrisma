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

// Dense Inverse Search flow algorithm
// Paper: https://arxiv.org/abs/1603.03590

// Ported from upstream/aom/aom_dsp/flow_estimation/disflow.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::flow_estimation::corner_detect::av1_compute_corner_list;
use crate::aom_dsp::flow_estimation::ransac::ransac;
use crate::aom_dsp::pyramid::aom_compute_pyramid;
use crate::platform::c_assert;
use crate::types::*;

pub const DOWNSAMPLE_SHIFT: i32 = 3;
pub const DOWNSAMPLE_FACTOR: i32 = 1 << DOWNSAMPLE_SHIFT;
pub const FLOW_UPSCALE_TAPS: i32 = 4;
pub const FLOW_BORDER_INNER: i32 = DISFLOW_PATCH_SIZE >> 1 >> DOWNSAMPLE_SHIFT;
pub const FLOW_BORDER_OUTER: i32 = FLOW_UPSCALE_TAPS / 2;
pub const UPSAMPLE_CENTER_OFFSET: i32 = (DOWNSAMPLE_FACTOR - 1) / 2;

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::aom_dsp_common::{clamp, fclamp};
    use crate::platform::c_assert;
    use crate::types::{
        Correspondence, DISFLOW_DERIV_SCALE_LOG2, DISFLOW_INTERP_BITS, DISFLOW_MAX_ITR,
        DISFLOW_PATCH_CENTER, DISFLOW_PATCH_SIZE, DISFLOW_STEP_SIZE, DISFLOW_STEP_SIZE_THRESOLD,
    };

    use super::{
        DOWNSAMPLE_FACTOR, DOWNSAMPLE_SHIFT, FLOW_BORDER_INNER, FLOW_BORDER_OUTER,
        FLOW_UPSCALE_TAPS, UPSAMPLE_CENTER_OFFSET,
    };

    const PATCH: usize = DISFLOW_PATCH_SIZE as usize;
    const FLOW_UPSCALE_FILTER: [[f64; 4]; 2] = [
        [
            -3.0f64 / 128.0f64,
            29.0f64 / 128.0f64,
            111.0f64 / 128.0f64,
            -9.0f64 / 128.0f64,
        ],
        [
            -9.0f64 / 128.0f64,
            111.0f64 / 128.0f64,
            29.0f64 / 128.0f64,
            -3.0f64 / 128.0f64,
        ],
    ];

    pub(super) struct SafeFlowField {
        pub u: Vec<f64>,
        pub v: Vec<f64>,
        pub width: usize,
        pub height: usize,
        pub stride: usize,
    }

    impl SafeFlowField {
        pub(super) fn try_new(frame_width: i32, frame_height: i32) -> Option<Self> {
            // Preserve upstream's two fallible allocations (`FlowField` + `buf0`).
            if crate::platform::faults::fails() {
                return None;
            }
            let width = (frame_width >> DOWNSAMPLE_SHIFT) as usize;
            let height = (frame_height >> DOWNSAMPLE_SHIFT) as usize;
            let outer = FLOW_BORDER_OUTER as usize;
            let stride = width + 2 * outer;
            let flow_size = stride.checked_mul(height + 2 * outer)?;
            if crate::platform::faults::fails() {
                return None;
            }
            let mut u = Vec::new();
            u.try_reserve_exact(flow_size).ok()?;
            u.resize(flow_size, 0.0f64);
            let mut v = Vec::new();
            v.try_reserve_exact(flow_size).ok()?;
            v.resize(flow_size, 0.0f64);
            Some(Self {
                u,
                v,
                width,
                height,
                stride,
            })
        }

        #[inline]
        fn idx(&self, x: isize, y: isize) -> usize {
            let outer = FLOW_BORDER_OUTER as isize;
            ((y + outer) as usize) * self.stride + ((x + outer) as usize)
        }
    }

    #[inline]
    fn get_cubic_kernel_dbl(x: f64) -> [f64; 4] {
        c_assert!(
            0.0f64 <= x && x <= 1.0f64,
            c"0 <= x && x <= 1",
            c"upstream/aom/aom_dsp/flow_estimation/disflow.c",
            73,
            c"get_cubic_kernel_dbl"
        );
        let x2 = x * x;
        let x3 = x2 * x;
        [
            -0.5f64 * x + x2 - 0.5f64 * x3,
            1.0f64 - 2.5f64 * x2 + 1.5f64 * x3,
            0.5f64 * x + 2.0f64 * x2 - 1.5f64 * x3,
            -0.5f64 * x2 + 0.5f64 * x3,
        ]
    }

    #[inline]
    fn get_cubic_kernel_int(x: f64) -> [i32; 4] {
        let kd = get_cubic_kernel_dbl(x);
        let scale = (1 << DISFLOW_INTERP_BITS) as f64;
        [
            (kd[0] * scale).round_ties_even() as i32,
            (kd[1] * scale).round_ties_even() as i32,
            (kd[2] * scale).round_ties_even() as i32,
            (kd[3] * scale).round_ties_even() as i32,
        ]
    }

    #[inline]
    fn get_cubic_value_dbl(p: &[f64], kernel: &[f64; 4]) -> f64 {
        kernel[0] * p[0] + kernel[1] * p[1] + kernel[2] * p[2] + kernel[3] * p[3]
    }

    #[inline]
    fn get_cubic_value_int(p: &[i32; 4], kernel: &[i32; 4]) -> i32 {
        kernel[0] * p[0] + kernel[1] * p[1] + kernel[2] * p[2] + kernel[3] * p[3]
    }

    #[inline]
    fn bicubic_interp_one(
        arr: &[f64],
        center_idx: usize,
        stride: usize,
        h_kernel: &[f64; 4],
        v_kernel: &[f64; 4],
    ) -> f64 {
        let mut tmp = [0.0f64; 4];
        for (slot, row_off) in (-1isize..3).enumerate() {
            let start = (center_idx as isize + row_off * stride as isize - 1) as usize;
            tmp[slot] = get_cubic_value_dbl(&arr[start..start + 4], h_kernel);
        }
        get_cubic_value_dbl(&tmp, v_kernel)
    }

    /// Computes horizontal (`dir != 0`) or vertical (`dir == 0`) Sobel gradient
    /// on the 8x8 interior of a 10x10 `src_patch` (`[y-1..y+9] x [x-1..x+9]`).
    #[inline]
    fn sobel_filter(src_patch: &[u8; 100], dst: &mut [i16; 64], dir: bool) {
        const SOBEL_A: [i16; 3] = [1, 0, -1];
        const SOBEL_B: [i16; 3] = [1, 2, 1];
        let h_kernel = if dir { &SOBEL_A } else { &SOBEL_B };
        let v_kernel = if dir { &SOBEL_B } else { &SOBEL_A };

        // 10 rows of 8 entries (rows -1..9 relative to the 8x8 patch).
        let mut tmp = [0i16; 80];
        for y in 0..PATCH + 2 {
            let src_row = y * 10;
            let tmp_row = y * PATCH;
            for x in 0..PATCH {
                let mut sum = 0i32;
                for k in 0..3 {
                    sum += h_kernel[k] as i32 * src_patch[src_row + x + k] as i32;
                }
                tmp[tmp_row + x] = sum as i16;
            }
        }
        for y in 0..PATCH {
            let dst_row = y * PATCH;
            for x in 0..PATCH {
                let mut sum = 0i32;
                for k in 0..3 {
                    sum += v_kernel[k] as i32 * tmp[(y + k) * PATCH + x] as i32;
                }
                dst[dst_row + x] = sum as i16;
            }
        }
    }

    #[inline]
    fn compute_flow_matrix(dx: &[i16; 64], dy: &[i16; 64]) -> [f64; 4] {
        let mut tmp = [0i32; 4];
        for i in 0..64 {
            let gx = dx[i] as i32;
            let gy = dy[i] as i32;
            tmp[0] += gx * gx;
            tmp[1] += gx * gy;
            tmp[3] += gy * gy;
        }
        tmp[0] += 1;
        tmp[3] += 1;
        tmp[2] = tmp[1];
        [tmp[0] as f64, tmp[1] as f64, tmp[2] as f64, tmp[3] as f64]
    }

    #[inline]
    fn invert_2x2(m: &[f64; 4]) -> [f64; 4] {
        let det = m[0] * m[3] - m[1] * m[2];
        c_assert!(
            det >= 1.0f64,
            c"det >= 1",
            c"upstream/aom/aom_dsp/flow_estimation/disflow.c",
            404,
            c"invert_2x2"
        );
        let det_inv = 1.0f64 / det;
        [
            m[3] * det_inv,
            -m[1] * det_inv,
            -m[2] * det_inv,
            m[0] * det_inv,
        ]
    }

    /// Evaluates one Lucas-Kanade residual vector `b` from the 10x10 `src_patch`
    /// and the 11x11 `ref_patch` (`[y0-1..y0+10] x [x0-1..x0+10]`).
    #[inline]
    fn compute_flow_vector_from_patches(
        src_patch: &[u8; 100],
        ref_patch: &[u8; 121],
        u_frac: f64,
        v_frac: f64,
        dx: &[i16; 64],
        dy: &[i16; 64],
    ) -> [i32; 2] {
        let h_kernel = get_cubic_kernel_int(u_frac);
        let v_kernel = get_cubic_kernel_int(v_frac);

        // 11 rows of 8 horizontally interpolated values (i = -1..10).
        let mut tmp = [0i32; 88];
        for i in 0..PATCH + 3 {
            let ref_row = i * 11;
            let tmp_row = i * PATCH;
            for j in 0..PATCH {
                let arr = [
                    ref_patch[ref_row + j] as i32,
                    ref_patch[ref_row + j + 1] as i32,
                    ref_patch[ref_row + j + 2] as i32,
                    ref_patch[ref_row + j + 3] as i32,
                ];
                tmp[tmp_row + j] =
                    (get_cubic_value_int(&arr, &h_kernel) + (1 << (14 - 6 - 1))) >> (14 - 6);
            }
        }

        let round_bits = DISFLOW_INTERP_BITS + 6 - DISFLOW_DERIV_SCALE_LOG2;
        let round_add = 1 << (round_bits - 1);
        let mut b = [0i32; 2];
        for i in 0..PATCH {
            let p_row = (i + 1) * PATCH;
            let src_row = (i + 1) * 10 + 1;
            for j in 0..PATCH {
                let arr = [
                    tmp[p_row - PATCH + j],
                    tmp[p_row + j],
                    tmp[p_row + PATCH + j],
                    tmp[p_row + 2 * PATCH + j],
                ];
                let result = get_cubic_value_int(&arr, &v_kernel);
                let warped = (result + round_add) >> round_bits;
                let src_px = (src_patch[src_row + j] as i32) << 3;
                let dt = warped - src_px;
                let d_idx = i * PATCH + j;
                b[0] += dx[d_idx] as i32 * dt;
                b[1] += dy[d_idx] as i32 * dt;
            }
        }
        b
    }

    pub(super) fn compute_flow_at_point_with_reader<F>(
        src_patch: &[u8; 100],
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        u: &mut f64,
        v: &mut f64,
        mut read_ref_patch: F,
    ) where
        F: FnMut(i32, i32) -> [u8; 121],
    {
        let mut dx = [0i16; 64];
        let mut dy = [0i16; 64];
        sobel_filter(src_patch, &mut dx, true);
        sobel_filter(src_patch, &mut dy, false);
        let m = compute_flow_matrix(&dx, &dy);
        let m_inv = invert_2x2(&m);

        for _ in 0..DISFLOW_MAX_ITR {
            let u_floor = u.floor();
            let v_floor = v.floor();
            let u_int = u_floor as i32;
            let v_int = v_floor as i32;
            let u_frac = *u - u_floor;
            let v_frac = *v - v_floor;
            let x0 = clamp(x + u_int, -9, width);
            let y0 = clamp(y + v_int, -9, height);
            let ref_patch = read_ref_patch(x0, y0);
            let b =
                compute_flow_vector_from_patches(src_patch, &ref_patch, u_frac, v_frac, &dx, &dy);
            let step_u = m_inv[0] * b[0] as f64 + m_inv[1] * b[1] as f64;
            let step_v = m_inv[2] * b[0] as f64 + m_inv[3] * b[1] as f64;
            *u += fclamp(step_u * DISFLOW_STEP_SIZE, -2.0f64, 2.0f64);
            *v += fclamp(step_v * DISFLOW_STEP_SIZE, -2.0f64, 2.0f64);
            if step_u.abs() + step_v.abs() < DISFLOW_STEP_SIZE_THRESOLD {
                break;
            }
        }
    }

    fn fill_flow_field_borders(flow: &mut [f64], width: usize, height: usize, stride: usize) {
        let outer = FLOW_BORDER_OUTER as usize;
        let inner = FLOW_BORDER_INNER as usize;
        let left_index = inner;
        let right_index = width - inner - 1;
        let top_index = inner;
        let bottom_index = height - inner - 1;

        for i in top_index..bottom_index + 1 {
            let row_start = (i + outer) * stride;
            let left = flow[row_start + outer + left_index];
            flow[row_start..row_start + outer + left_index].fill(left);
        }

        for i in top_index..bottom_index + 1 {
            let row_start = (i + outer) * stride;
            let right = flow[row_start + outer + right_index];
            flow[row_start + outer + right_index + 1..row_start + width + 2 * outer].fill(right);
        }

        let row_len = width + 2 * outer;
        let top_row_start = (top_index + outer) * stride;
        for i in 0..top_index + outer {
            let dst_start = i * stride;
            flow.copy_within(top_row_start..top_row_start + row_len, dst_start);
        }

        let bottom_row_start = (bottom_index + outer) * stride;
        for i in bottom_index + 1 + outer..height + 2 * outer {
            let dst_start = i * stride;
            flow.copy_within(bottom_row_start..bottom_row_start + row_len, dst_start);
        }
    }

    fn upscale_flow_component(
        flow: &mut [f64],
        cur_width: usize,
        cur_height: usize,
        stride: usize,
        tmpbuf: &mut [f64],
    ) {
        let outer = FLOW_BORDER_OUTER as usize;
        let half_len = (FLOW_UPSCALE_TAPS / 2) as usize;
        c_assert!(
            half_len <= outer,
            c"half_len <= FLOW_BORDER_OUTER",
            c"upstream/aom/aom_dsp/flow_estimation/disflow.c",
            548,
            c"upscale_flow_component"
        );

        for i in 0..cur_height {
            let src_row = (i + outer) * stride;
            let dst_row = (i + outer) * stride;
            for j in 0..cur_width {
                let mut left = 0.0f64;
                for k in 0..2 * half_len {
                    left += flow[src_row + outer + j + k - half_len] * FLOW_UPSCALE_FILTER[0][k];
                }
                tmpbuf[dst_row + 2 * j] = 2.0f64 * left;

                let mut right = 0.0f64;
                for k in 0..2 * half_len {
                    right +=
                        flow[src_row + outer + j + k + 1 - half_len] * FLOW_UPSCALE_FILTER[1][k];
                }
                tmpbuf[dst_row + 2 * j + 1] = 2.0f64 * right;
            }
        }

        let upscaled_width = cur_width * 2;
        let top_src = outer * stride;
        for i in 0..outer {
            let dst = i * stride;
            tmpbuf.copy_within(top_src..top_src + upscaled_width, dst);
        }
        let bottom_src = (cur_height - 1 + outer) * stride;
        for i in cur_height + outer..cur_height + 2 * outer {
            let dst = i * stride;
            tmpbuf.copy_within(bottom_src..bottom_src + upscaled_width, dst);
        }

        for i in 0..cur_height {
            let dst_top_row = (2 * i + outer) * stride + outer;
            let dst_bot_row = (2 * i + 1 + outer) * stride + outer;
            for j in 0..upscaled_width {
                let mut top = 0.0f64;
                for k in 0..2 * half_len {
                    top +=
                        tmpbuf[(i + outer + k - half_len) * stride + j] * FLOW_UPSCALE_FILTER[0][k];
                }
                flow[dst_top_row + j] = top;

                let mut bottom = 0.0f64;
                for k in 0..2 * half_len {
                    bottom += tmpbuf[(i + outer + k + 1 - half_len) * stride + j]
                        * FLOW_UPSCALE_FILTER[1][k];
                }
                flow[dst_bot_row + j] = bottom;
            }
        }
    }

    pub(super) fn compute_flow_field<F>(
        layer_dims: &[(i32, i32)],
        flow: &mut SafeFlowField,
        mut compute_point: F,
    ) -> bool
    where
        F: FnMut(usize, i32, i32, &mut f64, &mut f64),
    {
        let n_levels = layer_dims.len();
        let outer = FLOW_BORDER_OUTER as usize;
        let mut tmpbuf = if n_levels >= 2 {
            let layer1_height = (layer_dims[1].1 >> DOWNSAMPLE_SHIFT) as usize;
            let tmpbuf_size = (layer1_height + 2 * outer) * flow.stride;
            if crate::platform::faults::fails() {
                return false;
            }
            let mut v = Vec::new();
            if v.try_reserve_exact(tmpbuf_size).is_err() {
                return false;
            }
            v.resize(tmpbuf_size, 0.0f64);
            v
        } else {
            Vec::new()
        };

        let inner = FLOW_BORDER_INNER as usize;
        let stride = flow.stride;

        for level in (1..n_levels).rev() {
            let (cur_width, cur_height) = layer_dims[level];
            let cur_flow_width = (cur_width >> DOWNSAMPLE_SHIFT) as usize;
            let cur_flow_height = (cur_height >> DOWNSAMPLE_SHIFT) as usize;

            if cur_flow_height > 2 * inner && cur_flow_width > 2 * inner {
                for i in inner..cur_flow_height - inner {
                    for j in inner..cur_flow_width - inner {
                        let flow_idx = flow.idx(j as isize, i as isize);
                        let patch_center_x =
                            ((j as i32) << DOWNSAMPLE_SHIFT) + UPSAMPLE_CENTER_OFFSET;
                        let patch_center_y =
                            ((i as i32) << DOWNSAMPLE_SHIFT) + UPSAMPLE_CENTER_OFFSET;
                        let patch_tl_x = patch_center_x - DISFLOW_PATCH_CENTER;
                        let patch_tl_y = patch_center_y - DISFLOW_PATCH_CENTER;
                        c_assert!(
                            patch_tl_x >= 0,
                            c"patch_tl_x >= 0",
                            c"upstream/aom/aom_dsp/flow_estimation/disflow.c",
                            669,
                            c"compute_flow_field"
                        );
                        c_assert!(
                            patch_tl_y >= 0,
                            c"patch_tl_y >= 0",
                            c"upstream/aom/aom_dsp/flow_estimation/disflow.c",
                            670,
                            c"compute_flow_field"
                        );
                        compute_point(
                            level,
                            patch_tl_x,
                            patch_tl_y,
                            &mut flow.u[flow_idx],
                            &mut flow.v[flow_idx],
                        );
                    }
                }
            }

            fill_flow_field_borders(&mut flow.u, cur_flow_width, cur_flow_height, stride);
            fill_flow_field_borders(&mut flow.v, cur_flow_width, cur_flow_height, stride);

            if level > 0 {
                let upscale_flow_width = cur_flow_width << 1;
                let upscale_flow_height = cur_flow_height << 1;
                upscale_flow_component(
                    &mut flow.u,
                    cur_flow_width,
                    cur_flow_height,
                    stride,
                    &mut tmpbuf,
                );
                upscale_flow_component(
                    &mut flow.v,
                    cur_flow_width,
                    cur_flow_height,
                    stride,
                    &mut tmpbuf,
                );

                let (next_w, next_h) = layer_dims[level - 1];
                let next_flow_width = (next_w >> DOWNSAMPLE_SHIFT) as usize;
                let next_flow_height = (next_h >> DOWNSAMPLE_SHIFT) as usize;

                if next_flow_width > upscale_flow_width {
                    c_assert!(
                        next_flow_width == upscale_flow_width + 1,
                        c"next_flow_width == upscale_flow_width + 1",
                        c"upstream/aom/aom_dsp/flow_estimation/disflow.c",
                        705,
                        c"compute_flow_field"
                    );
                    for i in 0..upscale_flow_height {
                        let idx = flow.idx(upscale_flow_width as isize, i as isize);
                        flow.u[idx] = flow.u[idx - 1];
                        flow.v[idx] = flow.v[idx - 1];
                    }
                }
                if next_flow_height > upscale_flow_height {
                    c_assert!(
                        next_flow_height == upscale_flow_height + 1,
                        c"next_flow_height == upscale_flow_height + 1",
                        c"upstream/aom/aom_dsp/flow_estimation/disflow.c",
                        715,
                        c"compute_flow_field"
                    );
                    for j in 0..next_flow_width {
                        let idx = flow.idx(j as isize, upscale_flow_height as isize);
                        flow.u[idx] = flow.u[idx - stride];
                        flow.v[idx] = flow.v[idx - stride];
                    }
                }
            }
        }
        true
    }

    pub(super) fn determine_disflow_correspondence<F>(
        corners_xy: &[i32],
        num_corners: usize,
        flow: &SafeFlowField,
        mut refine_point: F,
    ) -> Option<Vec<Correspondence>>
    where
        F: FnMut(i32, i32, &mut f64, &mut f64),
    {
        if crate::platform::faults::fails() {
            return None;
        }
        let mut correspondences = Vec::new();
        correspondences.try_reserve_exact(num_corners).ok()?;

        let width = flow.width as i32;
        let height = flow.height as i32;
        let stride = flow.stride;

        for i in 0..num_corners {
            let x0 = corners_xy[2 * i];
            let y0 = corners_xy[2 * i + 1];
            let x = x0 - UPSAMPLE_CENTER_OFFSET;
            let y = y0 - UPSAMPLE_CENTER_OFFSET;
            let flow_x = x >> DOWNSAMPLE_SHIFT;
            let flow_sub_x = (x & (DOWNSAMPLE_FACTOR - 1)) as f64 / DOWNSAMPLE_FACTOR as f64;
            let flow_y = y >> DOWNSAMPLE_SHIFT;
            let flow_sub_y = (y & (DOWNSAMPLE_FACTOR - 1)) as f64 / DOWNSAMPLE_FACTOR as f64;

            if flow_x < 1 || flow_x + 2 >= width {
                continue;
            }
            if flow_y < 1 || flow_y + 2 >= height {
                continue;
            }

            let h_kernel = get_cubic_kernel_dbl(flow_sub_x);
            let v_kernel = get_cubic_kernel_dbl(flow_sub_y);
            let center_idx = flow.idx(flow_x as isize, flow_y as isize);
            let mut flow_u = bicubic_interp_one(&flow.u, center_idx, stride, &h_kernel, &v_kernel);
            let mut flow_v = bicubic_interp_one(&flow.v, center_idx, stride, &h_kernel, &v_kernel);

            let patch_tl_x = x0 - DISFLOW_PATCH_CENTER;
            let patch_tl_y = y0 - DISFLOW_PATCH_CENTER;
            refine_point(patch_tl_x, patch_tl_y, &mut flow_u, &mut flow_v);

            correspondences.push(Correspondence {
                x: x0 as f64,
                y: y0 as f64,
                rx: x0 as f64 + flow_u,
                ry: y0 as f64 + flow_v,
            });
        }
        Some(correspondences)
    }
}

// SAFETY: caller guarantees `src` is readable over `[y - 1 .. y + 9] x [x - 1 .. x + 9]`
// at `stride`, `ref_0` is readable over `[y0 - 1 .. y0 + 10] x [x0 - 1 .. x0 + 10]`
// for any clamped `(x0, y0)` in `[-9..=width] x [-9..=height]` reached during
// iteration, and `u` and `v` are valid, initialized, non-overlapping `*mut f64`.
pub unsafe extern "C-unwind" fn aom_compute_flow_at_point_c(
    src: *const u8,
    ref_0: *const u8,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    stride: i32,
    u: *mut f64,
    v: *mut f64,
) {
    let mut src_patch = [0u8; 100];
    for r in 0..10usize {
        let row_ptr = src.offset(((y - 1 + r as i32) * stride + (x - 1)) as isize);
        let row = ::core::slice::from_raw_parts(row_ptr, 10);
        src_patch[r * 10..r * 10 + 10].copy_from_slice(row);
    }

    let mut u_val = *u;
    let mut v_val = *v;
    core::compute_flow_at_point_with_reader(
        &src_patch,
        x,
        y,
        width,
        height,
        &mut u_val,
        &mut v_val,
        |x0, y0| {
            let mut ref_patch = [0u8; 121];
            for i in 0..11usize {
                let row_ptr = ref_0.offset(((y0 - 1 + i as i32) * stride + (x0 - 1)) as isize);
                let row = ::core::slice::from_raw_parts(row_ptr, 11);
                ref_patch[i * 11..i * 11 + 11].copy_from_slice(row);
            }
            ref_patch
        },
    );
    *u = u_val;
    *v = v_val;
}

// SAFETY: caller guarantees `src` and `ref_0` point to valid
// `YV12_BUFFER_CONFIG` buffers with allocated `y_pyramid` (and `src.corners`),
// `motion_models` points to `num_motion_models` writable `MotionModel` entries,
// and `mem_alloc_failed` is valid for writes. Shared reads of `src`/`ref_0`
// pyramids and corners never take `&mut` references to shared structs.
pub unsafe extern "C-unwind" fn av1_compute_global_motion_disflow(
    type_0: TransformationType,
    src: *mut YV12_BUFFER_CONFIG,
    ref_0: *mut YV12_BUFFER_CONFIG,
    bit_depth: i32,
    downsample_level: i32,
    motion_models: *mut MotionModel,
    num_motion_models: i32,
    mem_alloc_failed: *mut bool,
) -> bool {
    let src_pyramid = (*src).y_pyramid;
    let src_corners = (*src).corners;
    let ref_pyramid = (*ref_0).y_pyramid;
    let src_layers = aom_compute_pyramid(src, bit_depth, DISFLOW_PYRAMID_LEVELS, src_pyramid);
    let ref_layers = aom_compute_pyramid(ref_0, bit_depth, DISFLOW_PYRAMID_LEVELS, ref_pyramid);
    if src_layers < 0 || ref_layers < 0 {
        *mem_alloc_failed = true;
        return false;
    }
    if !av1_compute_corner_list(src, bit_depth, downsample_level, src_corners) {
        *mem_alloc_failed = true;
        return false;
    }
    c_assert!(
        src_layers == ref_layers,
        c"src_layers == ref_layers",
        c"upstream/aom/aom_dsp/flow_estimation/disflow.c",
        788,
        c"av1_compute_global_motion_disflow"
    );

    let n_levels = src_layers as usize;
    let src_layer_slice = ::core::slice::from_raw_parts((*src_pyramid).layers, n_levels);
    let ref_layer_slice = ::core::slice::from_raw_parts((*ref_pyramid).layers, n_levels);
    let src_width = src_layer_slice[0].width;
    let src_height = src_layer_slice[0].height;
    c_assert!(
        ref_layer_slice[0].width == src_width,
        c"ref_pyramid->layers[0].width == src_width",
        c"upstream/aom/aom_dsp/flow_estimation/disflow.c",
        792,
        c"av1_compute_global_motion_disflow"
    );
    c_assert!(
        ref_layer_slice[0].height == src_height,
        c"ref_pyramid->layers[0].height == src_height",
        c"upstream/aom/aom_dsp/flow_estimation/disflow.c",
        793,
        c"av1_compute_global_motion_disflow"
    );

    let Some(mut flow) = core::SafeFlowField::try_new(src_width, src_height) else {
        *mem_alloc_failed = true;
        return false;
    };

    let mut layer_dims = [(0i32, 0i32); 32];
    for (lvl, layer) in src_layer_slice.iter().enumerate() {
        layer_dims[lvl] = (layer.width, layer.height);
    }

    let ok = core::compute_flow_field(&layer_dims[..n_levels], &mut flow, |level, x, y, u, v| {
        let s = src_layer_slice[level];
        let r = ref_layer_slice[level];
        aom_compute_flow_at_point_c(
            s.buffer,
            r.buffer,
            x,
            y,
            s.width,
            s.height,
            s.stride,
            u as *mut f64,
            v as *mut f64,
        );
    });
    if !ok {
        *mem_alloc_failed = true;
        return false;
    }

    let num_corners = (*src_corners).num_corners.max(0) as usize;
    let corners_xy = ::core::slice::from_raw_parts(
        (&raw const (*src_corners).corners).cast::<i32>(),
        2 * num_corners,
    );
    let s0 = src_layer_slice[0];
    let r0 = ref_layer_slice[0];
    let Some(correspondences) = core::determine_disflow_correspondence(
        corners_xy,
        num_corners,
        &flow,
        |patch_tl_x, patch_tl_y, flow_u, flow_v| {
            aom_compute_flow_at_point_c(
                s0.buffer,
                r0.buffer,
                patch_tl_x,
                patch_tl_y,
                s0.width,
                s0.height,
                s0.stride,
                flow_u as *mut f64,
                flow_v as *mut f64,
            );
        },
    ) else {
        *mem_alloc_failed = true;
        return false;
    };

    ransac(
        correspondences.as_ptr(),
        correspondences.len() as i32,
        type_0,
        motion_models,
        num_motion_models,
        mem_alloc_failed,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_flow_at_point_recovers_small_translation() {
        const W: i32 = 48;
        const H: i32 = 48;
        let mut src = vec![0u8; (W * H) as usize];
        let mut ref_img = vec![0u8; (W * H) as usize];
        for y in 0..H {
            for x in 0..W {
                let fx = x as f64 * 0.25;
                let fy = y as f64 * 0.30;
                src[(y * W + x) as usize] = (128.0 + 60.0 * (fx.sin() * fy.cos()))
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
        // Shift reference by (+1, +1) so src(x, y) matches ref(x + 1, y + 1).
        for y in 0..H {
            for x in 0..W {
                let sx = (x - 1).clamp(0, W - 1);
                let sy = (y - 1).clamp(0, H - 1);
                ref_img[(y * W + x) as usize] = src[(sy * W + sx) as usize];
            }
        }
        let mut u = 0.0f64;
        let mut v = 0.0f64;
        // SAFETY: (20, 20) is well inside the 48x48 frame for 8x8 patches + borders.
        unsafe {
            aom_compute_flow_at_point_c(
                src.as_ptr(),
                ref_img.as_ptr(),
                20,
                20,
                W,
                H,
                W,
                &raw mut u,
                &raw mut v,
            );
        }
        assert!((u - 1.0).abs() < 0.2, "expected u ~ 1.0, got {u}");
        assert!((v - 1.0).abs() < 0.2, "expected v ~ 1.0, got {v}");
    }
}
