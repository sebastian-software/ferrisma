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
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::platform::libm::{fabs, floor, rint};
use crate::types::*;
use libc::{memcpy, memset};

#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
extern "C-unwind" fn fclamp(value: f64, low: f64, high: f64) -> f64 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
pub const DOWNSAMPLE_SHIFT: i32 = 3;
pub const DOWNSAMPLE_FACTOR: i32 = 1 << DOWNSAMPLE_SHIFT;
pub const FLOW_UPSCALE_TAPS: i32 = 4;
pub const FLOW_BORDER_INNER: i32 = DISFLOW_PATCH_SIZE >> 1 >> DOWNSAMPLE_SHIFT;
pub const FLOW_BORDER_OUTER: i32 = FLOW_UPSCALE_TAPS / 2;
pub const UPSAMPLE_CENTER_OFFSET: i32 = (DOWNSAMPLE_FACTOR - 1) / 2;
static flow_upscale_filter: [[f64; 4]; 2] = [
    [
        -3 as f64 / 128.0f64,
        29 as f64 / 128.0f64,
        111 as f64 / 128.0f64,
        -9 as f64 / 128.0f64,
    ],
    [
        -9 as f64 / 128.0f64,
        111 as f64 / 128.0f64,
        29 as f64 / 128.0f64,
        -3 as f64 / 128.0f64,
    ],
];
#[inline]
unsafe extern "C-unwind" fn get_cubic_kernel_dbl(x: f64, kernel: *mut f64) {
    if cfg!(debug_assertions) as i32 != 0 && !(0 as f64 <= x && x <= 1 as f64) {
        crate::platform::ferrisma_assert_fail(
            b"0 <= x && x <= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/disflow.c\0" as *const u8
                as *const core::ffi::c_char,
            73 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_cubic_kernel_dbl\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let x2: f64 = x * x;
    let x3: f64 = x2 * x;
    *kernel.offset(0) = -0.5f64 * x + x2 - 0.5f64 * x3;
    *kernel.offset(1) = 1.0f64 - 2.5f64 * x2 + 1.5f64 * x3;
    *kernel.offset(2) = 0.5f64 * x + 2.0f64 * x2 - 1.5f64 * x3;
    *kernel.offset(3) = -0.5f64 * x2 + 0.5f64 * x3;
}
#[inline]
unsafe extern "C-unwind" fn get_cubic_kernel_int(x: f64, kernel: *mut i32) {
    let mut kernel_dbl: [f64; 4] = [0.; 4];
    get_cubic_kernel_dbl(x, kernel_dbl.as_mut_ptr());
    *kernel.offset(0) = rint(kernel_dbl[0] * (1 << DISFLOW_INTERP_BITS) as f64) as i32;
    *kernel.offset(1) = rint(kernel_dbl[1] * (1 << DISFLOW_INTERP_BITS) as f64) as i32;
    *kernel.offset(2) = rint(kernel_dbl[2] * (1 << DISFLOW_INTERP_BITS) as f64) as i32;
    *kernel.offset(3) = rint(kernel_dbl[3] * (1 << DISFLOW_INTERP_BITS) as f64) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_cubic_value_dbl(p: *const f64, kernel: *const f64) -> f64 {
    return *kernel.offset(0) * *p.offset(0)
        + *kernel.offset(1) * *p.offset(1)
        + *kernel.offset(2) * *p.offset(2)
        + *kernel.offset(3) * *p.offset(3);
}
#[inline]
unsafe extern "C-unwind" fn get_cubic_value_int(p: *const i32, kernel: *const i32) -> i32 {
    return *kernel.offset(0) * *p.offset(0)
        + *kernel.offset(1) * *p.offset(1)
        + *kernel.offset(2) * *p.offset(2)
        + *kernel.offset(3) * *p.offset(3);
}
#[inline]
unsafe extern "C-unwind" fn bicubic_interp_one(
    arr: *const f64,
    stride: i32,
    h_kernel: *const f64,
    v_kernel: *const f64,
) -> f64 {
    let mut tmp: [f64; 4] = [0.; 4];
    let mut i: i32 = -1;
    while i < 3 {
        tmp[(i + 1) as usize] =
            get_cubic_value_dbl(&*arr.offset((i * stride - 1) as isize), h_kernel);
        i += 1;
    }
    return get_cubic_value_dbl(tmp.as_mut_ptr(), v_kernel);
}
unsafe extern "C-unwind" fn determine_disflow_correspondence(
    src_pyr: *const ImagePyramid,
    ref_pyr: *const ImagePyramid,
    corners: *mut CornerList,
    flow: *const FlowField,
    correspondences: *mut Correspondence,
) -> i32 {
    let width: i32 = (*flow).width;
    let height: i32 = (*flow).height;
    let stride: i32 = (*flow).stride;
    let mut num_correspondences: i32 = 0;
    let mut i: i32 = 0;
    while i < (*corners).num_corners {
        let x0: i32 = (*corners).corners[(2 * i) as usize];
        let y0: i32 = (*corners).corners[(2 * i + 1) as usize];
        let x: i32 = x0 - UPSAMPLE_CENTER_OFFSET;
        let y: i32 = y0 - UPSAMPLE_CENTER_OFFSET;
        let flow_x: i32 = x >> DOWNSAMPLE_SHIFT;
        let flow_sub_x: f64 = (x & DOWNSAMPLE_FACTOR - 1) as f64 / DOWNSAMPLE_FACTOR as f64;
        let flow_y: i32 = y >> DOWNSAMPLE_SHIFT;
        let flow_sub_y: f64 = (y & DOWNSAMPLE_FACTOR - 1) as f64 / DOWNSAMPLE_FACTOR as f64;
        if !(flow_x < 1 || flow_x + 2 >= width) {
            if !(flow_y < 1 || flow_y + 2 >= height) {
                let mut h_kernel: [f64; 4] = [0.; 4];
                let mut v_kernel: [f64; 4] = [0.; 4];
                get_cubic_kernel_dbl(flow_sub_x, h_kernel.as_mut_ptr());
                get_cubic_kernel_dbl(flow_sub_y, v_kernel.as_mut_ptr());
                let mut flow_u: f64 = bicubic_interp_one(
                    &raw mut *((*flow).u).offset((flow_y * stride + flow_x) as isize),
                    stride,
                    h_kernel.as_mut_ptr() as *const f64,
                    v_kernel.as_mut_ptr() as *const f64,
                );
                let mut flow_v: f64 = bicubic_interp_one(
                    &raw mut *((*flow).v).offset((flow_y * stride + flow_x) as isize),
                    stride,
                    h_kernel.as_mut_ptr() as *const f64,
                    v_kernel.as_mut_ptr() as *const f64,
                );
                let patch_tl_x: i32 = x0 - DISFLOW_PATCH_CENTER;
                let patch_tl_y: i32 = y0 - DISFLOW_PATCH_CENTER;
                aom_compute_flow_at_point_c(
                    (*((*src_pyr).layers).offset(0)).buffer,
                    (*((*ref_pyr).layers).offset(0)).buffer,
                    patch_tl_x,
                    patch_tl_y,
                    (*((*src_pyr).layers).offset(0)).width,
                    (*((*src_pyr).layers).offset(0)).height,
                    (*((*src_pyr).layers).offset(0)).stride,
                    &raw mut flow_u,
                    &raw mut flow_v,
                );
                (*correspondences.offset(num_correspondences as isize)).x = x0 as f64;
                (*correspondences.offset(num_correspondences as isize)).y = y0 as f64;
                (*correspondences.offset(num_correspondences as isize)).rx = x0 as f64 + flow_u;
                (*correspondences.offset(num_correspondences as isize)).ry = y0 as f64 + flow_v;
                num_correspondences += 1;
            }
        }
        i += 1;
    }
    return num_correspondences;
}
#[inline]
unsafe extern "C-unwind" fn compute_flow_vector(
    src: *const u8,
    ref_0: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    x: i32,
    y: i32,
    u: f64,
    v: f64,
    dx: *const i16,
    dy: *const i16,
    b: *mut i32,
) {
    memset(
        b as *mut core::ffi::c_void,
        0,
        (2 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    let u_int: i32 = floor(u) as i32;
    let v_int: i32 = floor(v) as i32;
    let u_frac: f64 = u - floor(u) as f64;
    let v_frac: f64 = v - floor(v) as f64;
    let mut h_kernel: [i32; 4] = [0; 4];
    let mut v_kernel: [i32; 4] = [0; 4];
    get_cubic_kernel_int(u_frac, h_kernel.as_mut_ptr());
    get_cubic_kernel_int(v_frac, v_kernel.as_mut_ptr());
    let mut tmp_: [i32; 88] = [0; 88];
    let tmp: *mut i32 = tmp_.as_mut_ptr().offset(DISFLOW_PATCH_SIZE as isize);
    let x0: i32 = clamp(x + u_int, -9, width) as i32;
    let y0: i32 = clamp(y + v_int, -9, height) as i32;
    let mut i: i32 = -1;
    while i < DISFLOW_PATCH_SIZE + 2 {
        let y_w: i32 = y0 + i;
        let mut j: i32 = 0;
        while j < DISFLOW_PATCH_SIZE {
            let x_w: i32 = x0 + j;
            let mut arr: [i32; 4] = [0; 4];
            arr[0] = *ref_0.offset((y_w * stride + (x_w - 1)) as isize) as i32;
            arr[1] = *ref_0.offset((y_w * stride + (x_w + 0)) as isize) as i32;
            arr[2] = *ref_0.offset((y_w * stride + (x_w + 1)) as isize) as i32;
            arr[3] = *ref_0.offset((y_w * stride + (x_w + 2)) as isize) as i32;
            *tmp.offset((i * DISFLOW_PATCH_SIZE + j) as isize) =
                get_cubic_value_int(arr.as_mut_ptr(), h_kernel.as_mut_ptr() as *const i32)
                    + (1 << 14 - 6 >> 1)
                    >> 14 - 6;
            j += 1;
        }
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < DISFLOW_PATCH_SIZE {
        let mut j_0: i32 = 0;
        while j_0 < DISFLOW_PATCH_SIZE {
            let p: *const i32 =
                &raw mut *tmp.offset((i_0 * DISFLOW_PATCH_SIZE + j_0) as isize) as *mut i32;
            let arr_0: [i32; 4] = [
                *p.offset(-DISFLOW_PATCH_SIZE as isize),
                *p.offset(0),
                *p.offset(DISFLOW_PATCH_SIZE as isize),
                *p.offset((2 * DISFLOW_PATCH_SIZE) as isize),
            ];
            let result: i32 =
                get_cubic_value_int(arr_0.as_ptr(), v_kernel.as_mut_ptr() as *const i32) as i32;
            let round_bits: i32 = DISFLOW_INTERP_BITS + 6 - DISFLOW_DERIV_SCALE_LOG2;
            let warped: i32 = result + (1 << round_bits >> 1) >> round_bits;
            let src_px: i32 = (*src.offset((x + j_0 + (y + i_0) * stride) as isize) as i32) << 3;
            let dt: i32 = warped - src_px;
            *b.offset(0) += *dx.offset((i_0 * DISFLOW_PATCH_SIZE + j_0) as isize) as i32 * dt;
            *b.offset(1) += *dy.offset((i_0 * DISFLOW_PATCH_SIZE + j_0) as isize) as i32 * dt;
            j_0 += 1;
        }
        i_0 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn sobel_filter(
    src: *const u8,
    src_stride: i32,
    dst: *mut i16,
    dst_stride: i32,
    dir: i32,
) {
    let mut tmp_: [i16; 80] = [0; 80];
    let tmp: *mut i16 = tmp_.as_mut_ptr().offset(DISFLOW_PATCH_SIZE as isize);
    static sobel_a: [i16; 3] = [1 as i16, 0 as i16, -1 as i16];
    static sobel_b: [i16; 3] = [1 as i16, 2 as i16, 1 as i16];
    let taps: i32 = 3;
    let h_kernel: *const i16 = if dir != 0 {
        core::ptr::addr_of!(sobel_a).cast::<i16>()
    } else {
        core::ptr::addr_of!(sobel_b).cast::<i16>()
    };
    let mut y: i32 = -1;
    while y < DISFLOW_PATCH_SIZE + 1 {
        let mut x: i32 = 0;
        while x < DISFLOW_PATCH_SIZE {
            let mut sum: i32 = 0;
            let mut k: i32 = 0;
            while k < taps {
                sum += *h_kernel.offset(k as isize) as i32
                    * *src.offset((y * src_stride + (x + k - 1)) as isize) as i32;
                k += 1;
            }
            *tmp.offset((y * DISFLOW_PATCH_SIZE + x) as isize) = sum as i16;
            x += 1;
        }
        y += 1;
    }
    let v_kernel: *const i16 = if dir != 0 {
        core::ptr::addr_of!(sobel_b).cast::<i16>()
    } else {
        core::ptr::addr_of!(sobel_a).cast::<i16>()
    };
    let mut y_0: i32 = 0;
    while y_0 < DISFLOW_PATCH_SIZE {
        let mut x_0: i32 = 0;
        while x_0 < DISFLOW_PATCH_SIZE {
            let mut sum_0: i32 = 0;
            let mut k_0: i32 = 0;
            while k_0 < taps {
                sum_0 += *v_kernel.offset(k_0 as isize) as i32
                    * *tmp.offset(((y_0 + k_0 - 1) * DISFLOW_PATCH_SIZE + x_0) as isize) as i32;
                k_0 += 1;
            }
            *dst.offset((y_0 * dst_stride + x_0) as isize) = sum_0 as i16;
            x_0 += 1;
        }
        y_0 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn compute_flow_matrix(
    dx: *const i16,
    dx_stride: i32,
    dy: *const i16,
    dy_stride: i32,
    M: *mut f64,
) {
    let mut tmp: [i32; 4] = [0; 4];
    let mut i: i32 = 0;
    while i < DISFLOW_PATCH_SIZE {
        let mut j: i32 = 0;
        while j < DISFLOW_PATCH_SIZE {
            tmp[0] += *dx.offset((i * dx_stride + j) as isize) as i32
                * *dx.offset((i * dx_stride + j) as isize) as i32;
            tmp[1] += *dx.offset((i * dx_stride + j) as isize) as i32
                * *dy.offset((i * dy_stride + j) as isize) as i32;
            tmp[3] += *dy.offset((i * dy_stride + j) as isize) as i32
                * *dy.offset((i * dy_stride + j) as isize) as i32;
            j += 1;
        }
        i += 1;
    }
    tmp[0] += 1;
    tmp[3] += 1;
    tmp[2] = tmp[1];
    *M.offset(0) = tmp[0] as f64;
    *M.offset(1) = tmp[1] as f64;
    *M.offset(2) = tmp[2] as f64;
    *M.offset(3) = tmp[3] as f64;
}
#[inline]
unsafe extern "C-unwind" fn invert_2x2(M: *const f64, M_inv: *mut f64) {
    let det: f64 = *M.offset(0) * *M.offset(3) - *M.offset(1) * *M.offset(2);
    if cfg!(debug_assertions) as i32 != 0 && !(det >= 1 as f64) {
        crate::platform::ferrisma_assert_fail(
            b"det >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/disflow.c\0" as *const u8
                as *const core::ffi::c_char,
            404 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"invert_2x2\0"))
                .as_ptr(),
        );
    } else {
    };
    let det_inv: f64 = 1 as f64 / det;
    *M_inv.offset(0) = *M.offset(3) * det_inv;
    *M_inv.offset(1) = -*M.offset(1) * det_inv;
    *M_inv.offset(2) = -*M.offset(2) * det_inv;
    *M_inv.offset(3) = *M.offset(0) * det_inv;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_compute_flow_at_point_c"
)]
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
    let mut M: [f64; 4] = [0.; 4];
    let mut M_inv: [f64; 4] = [0.; 4];
    let mut b: [i32; 2] = [0; 2];
    let mut dx: [i16; 64] = [0; 64];
    let mut dy: [i16; 64] = [0; 64];
    let src_patch: *const u8 = &*src.offset((y * stride + x) as isize) as *const u8;
    sobel_filter(src_patch, stride, dx.as_mut_ptr(), DISFLOW_PATCH_SIZE, 1);
    sobel_filter(src_patch, stride, dy.as_mut_ptr(), DISFLOW_PATCH_SIZE, 0);
    compute_flow_matrix(
        dx.as_mut_ptr(),
        DISFLOW_PATCH_SIZE,
        dy.as_mut_ptr(),
        DISFLOW_PATCH_SIZE,
        M.as_mut_ptr(),
    );
    invert_2x2(M.as_mut_ptr(), M_inv.as_mut_ptr());
    let mut itr: i32 = 0;
    while itr < DISFLOW_MAX_ITR {
        compute_flow_vector(
            src,
            ref_0,
            width,
            height,
            stride,
            x,
            y,
            *u,
            *v,
            dx.as_mut_ptr(),
            dy.as_mut_ptr(),
            b.as_mut_ptr(),
        );
        let step_u: f64 = M_inv[0] * b[0] as f64 + M_inv[1] * b[1] as f64;
        let step_v: f64 = M_inv[2] * b[0] as f64 + M_inv[3] * b[1] as f64;
        *u += fclamp(step_u * DISFLOW_STEP_SIZE, -2 as f64, 2 as f64);
        *v += fclamp(step_v * DISFLOW_STEP_SIZE, -2 as f64, 2 as f64);
        if fabs(step_u) + fabs(step_v) < DISFLOW_STEP_SIZE_THRESOLD {
            break;
        }
        itr += 1;
    }
}
unsafe extern "C-unwind" fn fill_flow_field_borders(
    flow: *mut f64,
    width: i32,
    height: i32,
    stride: i32,
) {
    let left_index: i32 = FLOW_BORDER_INNER;
    let right_index: i32 = width - FLOW_BORDER_INNER - 1;
    let top_index: i32 = FLOW_BORDER_INNER;
    let bottom_index: i32 = height - FLOW_BORDER_INNER - 1;
    let mut i: i32 = top_index;
    while i <= bottom_index {
        let row: *mut f64 = flow.offset((i * stride) as isize);
        let left: f64 = *row.offset(left_index as isize);
        let mut j: i32 = -FLOW_BORDER_OUTER;
        while j < left_index {
            *row.offset(j as isize) = left;
            j += 1;
        }
        i += 1;
    }
    let mut i_0: i32 = top_index;
    while i_0 <= bottom_index {
        let row_0: *mut f64 = flow.offset((i_0 * stride) as isize);
        let right: f64 = *row_0.offset(right_index as isize);
        let mut j_0: i32 = right_index + 1;
        while j_0 < width + FLOW_BORDER_OUTER {
            *row_0.offset(j_0 as isize) = right;
            j_0 += 1;
        }
        i_0 += 1;
    }
    let top_row: *const f64 = flow
        .offset((top_index * stride) as isize)
        .offset(-(FLOW_BORDER_OUTER as isize));
    let mut i_1: i32 = -FLOW_BORDER_OUTER;
    while i_1 < top_index {
        let row_1: *mut f64 = flow
            .offset((i_1 * stride) as isize)
            .offset(-(FLOW_BORDER_OUTER as isize));
        let length: usize = (width + 2 * FLOW_BORDER_OUTER) as usize;
        memcpy(
            row_1 as *mut core::ffi::c_void,
            top_row as *const core::ffi::c_void,
            length.wrapping_mul(::core::mem::size_of::<f64>() as usize),
        );
        i_1 += 1;
    }
    let bottom_row: *const f64 = flow
        .offset((bottom_index * stride) as isize)
        .offset(-(FLOW_BORDER_OUTER as isize));
    let mut i_2: i32 = bottom_index + 1;
    while i_2 < height + FLOW_BORDER_OUTER {
        let row_2: *mut f64 = flow
            .offset((i_2 * stride) as isize)
            .offset(-(FLOW_BORDER_OUTER as isize));
        let length_0: usize = (width + 2 * FLOW_BORDER_OUTER) as usize;
        memcpy(
            row_2 as *mut core::ffi::c_void,
            bottom_row as *const core::ffi::c_void,
            length_0.wrapping_mul(::core::mem::size_of::<f64>() as usize),
        );
        i_2 += 1;
    }
}
unsafe extern "C-unwind" fn upscale_flow_component(
    flow: *mut f64,
    cur_width: i32,
    cur_height: i32,
    stride: i32,
    tmpbuf: *mut f64,
) {
    let half_len: i32 = FLOW_UPSCALE_TAPS / 2;
    if cfg!(debug_assertions) as i32 != 0 && !(half_len <= 4 / 2) {
        crate::platform::ferrisma_assert_fail(
            b"half_len <= FLOW_BORDER_OUTER\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/disflow.c\0" as *const u8
                as *const core::ffi::c_char,
            548 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"upscale_flow_component\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    while i < cur_height {
        let mut j: i32 = 0;
        while j < cur_width {
            let mut left: f64 = 0 as f64;
            let mut k: i32 = -half_len;
            while k < half_len {
                left += *flow.offset((i * stride + (j + k)) as isize)
                    * flow_upscale_filter[0][(k + half_len) as usize];
                k += 1;
            }
            *tmpbuf.offset((i * stride + (2 * j + 0)) as isize) = 2.0f64 * left;
            let mut right: f64 = 0 as f64;
            let mut k_0: i32 = -(half_len - 1);
            while k_0 < half_len + 1 {
                right += *flow.offset((i * stride + (j + k_0)) as isize)
                    * flow_upscale_filter[1][(k_0 + (half_len - 1)) as usize];
                k_0 += 1;
            }
            *tmpbuf.offset((i * stride + (2 * j + 1)) as isize) = 2.0f64 * right;
            j += 1;
        }
        i += 1;
    }
    let top_row: *const f64 = &raw mut *tmpbuf.offset(0) as *mut f64;
    let mut i_0: i32 = -FLOW_BORDER_OUTER;
    while i_0 < 0 {
        let row: *mut f64 = &raw mut *tmpbuf.offset((i_0 * stride) as isize) as *mut f64;
        memcpy(
            row as *mut core::ffi::c_void,
            top_row as *const core::ffi::c_void,
            ((2 * cur_width) as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize),
        );
        i_0 += 1;
    }
    let bottom_row: *const f64 =
        &raw mut *tmpbuf.offset(((cur_height - 1) * stride) as isize) as *mut f64;
    let mut i_1: i32 = cur_height;
    while i_1 < cur_height + FLOW_BORDER_OUTER {
        let row_0: *mut f64 = &raw mut *tmpbuf.offset((i_1 * stride) as isize) as *mut f64;
        memcpy(
            row_0 as *mut core::ffi::c_void,
            bottom_row as *const core::ffi::c_void,
            ((2 * cur_width) as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize),
        );
        i_1 += 1;
    }
    let upscaled_width: i32 = cur_width * 2;
    let mut i_2: i32 = 0;
    while i_2 < cur_height {
        let mut j_0: i32 = 0;
        while j_0 < upscaled_width {
            let mut top: f64 = 0 as f64;
            let mut k_1: i32 = -half_len;
            while k_1 < half_len {
                top += *tmpbuf.offset(((i_2 + k_1) * stride + j_0) as isize)
                    * flow_upscale_filter[0][(k_1 + half_len) as usize];
                k_1 += 1;
            }
            *flow.offset((2 * i_2 * stride + j_0) as isize) = top;
            let mut bottom: f64 = 0 as f64;
            let mut k_2: i32 = -(half_len - 1);
            while k_2 < half_len + 1 {
                bottom += *tmpbuf.offset(((i_2 + k_2) * stride + j_0) as isize)
                    * flow_upscale_filter[1][(k_2 + (half_len - 1)) as usize];
                k_2 += 1;
            }
            *flow.offset(((2 * i_2 + 1) * stride + j_0) as isize) = bottom;
            j_0 += 1;
        }
        i_2 += 1;
    }
}
unsafe extern "C-unwind" fn compute_flow_field(
    src_pyr: *const ImagePyramid,
    ref_pyr: *const ImagePyramid,
    n_levels: i32,
    flow: *mut FlowField,
) -> bool {
    let current_block: u64;
    let mut mem_status: bool = 1 != 0;
    let flow_u: *mut f64 = (*flow).u;
    let flow_v: *mut f64 = (*flow).v;
    let mut tmpbuf0: *mut f64 = 0 as *mut f64;
    let mut tmpbuf: *mut f64 = 0 as *mut f64;
    if n_levels < 2 {
        tmpbuf0 = 0 as *mut f64;
        tmpbuf = 0 as *mut f64;
        current_block = 0;
    } else {
        let layer1_height: i32 = (*((*src_pyr).layers).offset(1)).height >> DOWNSAMPLE_SHIFT;
        let tmpbuf_size: usize =
            ((layer1_height + 2 * FLOW_BORDER_OUTER) * (*flow).stride) as usize;
        tmpbuf0 = aom_malloc(tmpbuf_size.wrapping_mul(::core::mem::size_of::<f64>() as usize))
            as *mut f64;
        if tmpbuf0.is_null() {
            mem_status = 0 != 0;
            current_block = 1;
        } else {
            tmpbuf = tmpbuf0.offset((FLOW_BORDER_OUTER * (*flow).stride) as isize);
            current_block = 0;
        }
    }
    match current_block {
        0 => {
            let mut level: i32 = n_levels - 1;
            while level >= 1 {
                let cur_layer: *const PyramidLayer =
                    &raw mut *((*src_pyr).layers).offset(level as isize) as *mut PyramidLayer;
                let cur_width: i32 = (*cur_layer).width;
                let cur_height: i32 = (*cur_layer).height;
                let cur_stride: i32 = (*cur_layer).stride;
                let src_buffer: *const u8 = (*cur_layer).buffer;
                let ref_buffer: *const u8 = (*((*ref_pyr).layers).offset(level as isize)).buffer;
                let cur_flow_width: i32 = cur_width >> DOWNSAMPLE_SHIFT;
                let cur_flow_height: i32 = cur_height >> DOWNSAMPLE_SHIFT;
                let cur_flow_stride: i32 = (*flow).stride;
                let mut i: i32 = FLOW_BORDER_INNER;
                while i < cur_flow_height - FLOW_BORDER_INNER {
                    let mut j: i32 = FLOW_BORDER_INNER;
                    while j < cur_flow_width - FLOW_BORDER_INNER {
                        let flow_field_idx: i32 = i * cur_flow_stride + j;
                        let patch_center_x: i32 = (j << DOWNSAMPLE_SHIFT) + UPSAMPLE_CENTER_OFFSET;
                        let patch_center_y: i32 = (i << DOWNSAMPLE_SHIFT) + UPSAMPLE_CENTER_OFFSET;
                        let patch_tl_x: i32 = patch_center_x - DISFLOW_PATCH_CENTER;
                        let patch_tl_y: i32 = patch_center_y - DISFLOW_PATCH_CENTER;
                        if cfg!(debug_assertions) as i32 != 0 && !(patch_tl_x >= 0) {
                            crate::platform::ferrisma_assert_fail(
                                b"patch_tl_x >= 0\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/aom_dsp/flow_estimation/disflow.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                669 as u32,
                                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                    *b"compute_flow_field\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        if cfg!(debug_assertions) as i32 != 0 && !(patch_tl_y >= 0) {
                            crate::platform::ferrisma_assert_fail(
                                b"patch_tl_y >= 0\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/aom_dsp/flow_estimation/disflow.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                670 as u32,
                                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                    *b"compute_flow_field\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        aom_compute_flow_at_point_c(
                            src_buffer,
                            ref_buffer,
                            patch_tl_x,
                            patch_tl_y,
                            cur_width,
                            cur_height,
                            cur_stride,
                            &raw mut *flow_u.offset(flow_field_idx as isize),
                            &raw mut *flow_v.offset(flow_field_idx as isize),
                        );
                        j += 1;
                    }
                    i += 1;
                }
                fill_flow_field_borders(flow_u, cur_flow_width, cur_flow_height, cur_flow_stride);
                fill_flow_field_borders(flow_v, cur_flow_width, cur_flow_height, cur_flow_stride);
                if level > 0 {
                    let upscale_flow_width: i32 = cur_flow_width << 1;
                    let upscale_flow_height: i32 = cur_flow_height << 1;
                    let upscale_stride: i32 = (*flow).stride;
                    upscale_flow_component(
                        flow_u,
                        cur_flow_width,
                        cur_flow_height,
                        cur_flow_stride,
                        tmpbuf,
                    );
                    upscale_flow_component(
                        flow_v,
                        cur_flow_width,
                        cur_flow_height,
                        cur_flow_stride,
                        tmpbuf,
                    );
                    let next_layer: *const PyramidLayer = &raw mut *((*src_pyr).layers)
                        .offset((level - 1) as isize)
                        as *mut PyramidLayer;
                    let next_flow_width: i32 = (*next_layer).width >> DOWNSAMPLE_SHIFT;
                    let next_flow_height: i32 = (*next_layer).height >> DOWNSAMPLE_SHIFT;
                    if next_flow_width > upscale_flow_width {
                        if cfg!(debug_assertions) as i32 != 0
                            && !(next_flow_width == upscale_flow_width + 1)
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"next_flow_width == upscale_flow_width + 1\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/aom_dsp/flow_estimation/disflow.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                705 as u32,
                                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                    *b"compute_flow_field\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        let mut i_0: i32 = 0;
                        while i_0 < upscale_flow_height {
                            let index: i32 = i_0 * upscale_stride + upscale_flow_width;
                            *flow_u.offset(index as isize) = *flow_u.offset((index - 1) as isize);
                            *flow_v.offset(index as isize) = *flow_v.offset((index - 1) as isize);
                            i_0 += 1;
                        }
                    }
                    if next_flow_height > upscale_flow_height {
                        if cfg!(debug_assertions) as i32 != 0
                            && !(next_flow_height == upscale_flow_height + 1)
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"next_flow_height == upscale_flow_height + 1\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/aom_dsp/flow_estimation/disflow.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                715 as u32,
                                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                    *b"compute_flow_field\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        let mut j_0: i32 = 0;
                        while j_0 < next_flow_width {
                            let index_0: i32 = upscale_flow_height * upscale_stride + j_0;
                            *flow_u.offset(index_0 as isize) =
                                *flow_u.offset((index_0 - upscale_stride) as isize);
                            *flow_v.offset(index_0 as isize) =
                                *flow_v.offset((index_0 - upscale_stride) as isize);
                            j_0 += 1;
                        }
                    }
                }
                level -= 1;
            }
        }
        _ => {}
    }
    aom_free(tmpbuf0 as *mut core::ffi::c_void);
    return mem_status;
}
unsafe extern "C-unwind" fn alloc_flow_field(
    frame_width: i32,
    frame_height: i32,
) -> *mut FlowField {
    let flow: *mut FlowField =
        aom_malloc(::core::mem::size_of::<FlowField>() as usize) as *mut FlowField;
    if flow.is_null() {
        return 0 as *mut FlowField;
    }
    (*flow).width = frame_width >> DOWNSAMPLE_SHIFT;
    (*flow).height = frame_height >> DOWNSAMPLE_SHIFT;
    (*flow).stride = (*flow).width + 2 * FLOW_BORDER_OUTER;
    let flow_size: usize =
        ((*flow).stride as usize).wrapping_mul(((*flow).height + 2 * FLOW_BORDER_OUTER) as usize);
    (*flow).buf0 = aom_calloc(
        (2 as usize).wrapping_mul(flow_size),
        ::core::mem::size_of::<f64>() as usize,
    ) as *mut f64;
    if ((*flow).buf0).is_null() {
        aom_free(flow as *mut core::ffi::c_void);
        return 0 as *mut FlowField;
    }
    (*flow).u = ((*flow).buf0)
        .offset((FLOW_BORDER_OUTER * (*flow).stride) as isize)
        .offset(FLOW_BORDER_OUTER as isize);
    (*flow).v = ((*flow).u).offset(flow_size as isize);
    return flow;
}
unsafe extern "C-unwind" fn free_flow_field(flow: *mut FlowField) {
    aom_free((*flow).buf0 as *mut core::ffi::c_void);
    aom_free(flow as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_global_motion_disflow"
)]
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
    let src_pyramid: *mut ImagePyramid = (*src).y_pyramid as *mut ImagePyramid;
    let src_corners: *mut CornerList = (*src).corners as *mut CornerList;
    let ref_pyramid: *mut ImagePyramid = (*ref_0).y_pyramid as *mut ImagePyramid;
    let src_layers: i32 =
        aom_compute_pyramid(src, bit_depth, DISFLOW_PYRAMID_LEVELS, src_pyramid) as i32;
    let ref_layers: i32 =
        aom_compute_pyramid(ref_0, bit_depth, DISFLOW_PYRAMID_LEVELS, ref_pyramid) as i32;
    if src_layers < 0 || ref_layers < 0 {
        *mem_alloc_failed = 1 != 0;
        return 0 != 0;
    }
    if !av1_compute_corner_list(src, bit_depth, downsample_level, src_corners) {
        *mem_alloc_failed = 1 != 0;
        return 0 != 0;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(src_layers == ref_layers) {
        crate::platform::ferrisma_assert_fail(
            b"src_layers == ref_layers\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/disflow.c\0" as *const u8
                as *const core::ffi::c_char,
            788 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"av1_compute_global_motion_disflow\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let src_width: i32 = (*((*src_pyramid).layers).offset(0)).width;
    let src_height: i32 = (*((*src_pyramid).layers).offset(0)).height;
    if cfg!(debug_assertions) as i32 != 0
        && !((*((*ref_pyramid).layers).offset(0)).width == src_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"ref_pyramid->layers[0].width == src_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/disflow.c\0" as *const u8
                as *const core::ffi::c_char,
            792 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"av1_compute_global_motion_disflow\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*((*ref_pyramid).layers).offset(0)).height == src_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"ref_pyramid->layers[0].height == src_height\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/disflow.c\0" as *const u8
                as *const core::ffi::c_char,
            793 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"av1_compute_global_motion_disflow\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let flow: *mut FlowField = alloc_flow_field(src_width, src_height);
    if flow.is_null() {
        *mem_alloc_failed = 1 != 0;
        return 0 != 0;
    }
    if !compute_flow_field(src_pyramid, ref_pyramid, src_layers, flow) {
        *mem_alloc_failed = 1 != 0;
        free_flow_field(flow);
        return 0 != 0;
    }
    let correspondences: *mut Correspondence = aom_malloc(
        ((*src_corners).num_corners as usize)
            .wrapping_mul(::core::mem::size_of::<Correspondence>() as usize),
    ) as *mut Correspondence;
    if correspondences.is_null() {
        *mem_alloc_failed = 1 != 0;
        free_flow_field(flow);
        return 0 != 0;
    }
    let num_correspondences: i32 = determine_disflow_correspondence(
        src_pyramid,
        ref_pyramid,
        src_corners,
        flow,
        correspondences,
    ) as i32;
    let result: bool = ransac(
        correspondences,
        num_correspondences,
        type_0,
        motion_models,
        num_motion_models,
        mem_alloc_failed,
    );
    aom_free(correspondences as *mut core::ffi::c_void);
    free_flow_field(flow);
    return result;
}
