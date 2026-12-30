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

// Ported from upstream/aom/aom_scale/generic/yv12extend.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use ::core::ffi::CStr;
use ::core::mem::MaybeUninit;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::{aom_alloc_frame_buffer, aom_free_frame_buffer};
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::ffi::CStr;
    use ::core::mem::MaybeUninit;

    use crate::platform::c_assert;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct PlaneDims {
        pub width: i32,
        pub height: i32,
        pub crop_width: i32,
        pub crop_height: i32,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct BorderSpec {
        pub top: i32,
        pub left: i32,
        pub bottom: i32,
        pub right: i32,
    }

    #[inline]
    pub(super) fn validate_crop_bounds(
        y_width: i32,
        y_crop_width: i32,
        y_height: i32,
        y_crop_height: i32,
        line_base: u32,
        func: &CStr,
    ) {
        c_assert!(
            y_height - y_crop_height < 16,
            c"ybf->y_height - ybf->y_crop_height < 16",
            c"upstream/aom/aom_scale/generic/yv12extend.c",
            line_base,
            func
        );
        c_assert!(
            y_width - y_crop_width < 16,
            c"ybf->y_width - ybf->y_crop_width < 16",
            c"upstream/aom/aom_scale/generic/yv12extend.c",
            line_base + 1,
            func
        );
        c_assert!(
            y_height - y_crop_height >= 0,
            c"ybf->y_height - ybf->y_crop_height >= 0",
            c"upstream/aom/aom_scale/generic/yv12extend.c",
            line_base + 2,
            func
        );
        c_assert!(
            y_width - y_crop_width >= 0,
            c"ybf->y_width - ybf->y_crop_width >= 0",
            c"upstream/aom/aom_scale/generic/yv12extend.c",
            line_base + 3,
            func
        );
    }

    #[inline]
    pub(super) fn plane_border_spec(
        ext_size: i32,
        ss_x: i32,
        ss_y: i32,
        is_uv: bool,
        dims: PlaneDims,
    ) -> BorderSpec {
        let top = ext_size >> if is_uv { ss_y } else { 0 };
        let left = ext_size >> if is_uv { ss_x } else { 0 };
        let bottom = top + dims.height - dims.crop_height;
        let right = left + dims.width - dims.crop_width;
        BorderSpec {
            top,
            left,
            bottom,
            right,
        }
    }

    #[inline]
    pub(super) fn row_band_borders(
        spec: BorderSpec,
        crop_height: i32,
        v_start: i32,
        v_end: i32,
    ) -> BorderSpec {
        BorderSpec {
            top: if v_start == 0 { spec.top } else { 0 },
            left: spec.left,
            bottom: if v_end == crop_height { spec.bottom } else { 0 },
            right: spec.right,
        }
    }

    #[inline]
    pub(super) fn extend_linesize(width: i32, extend_left: i32, extend_right: i32) -> i32 {
        extend_left + extend_right + width
    }

    #[inline]
    pub(super) fn row_elem_offset(row: i32, stride: i32, col: i32) -> isize {
        (row as isize) * (stride as isize) + (col as isize)
    }

    #[inline]
    pub(super) fn copy_plane_dims(
        width: i32,
        height: i32,
        crop_width: i32,
        crop_height: i32,
        use_crop: i32,
    ) -> (i32, i32) {
        if use_crop != 0 {
            (crop_width, crop_height)
        } else {
            (width, height)
        }
    }

    #[inline]
    pub(super) fn partial_copy_span(
        hstart: i32,
        hend: i32,
        vstart: i32,
        vend: i32,
    ) -> Option<(i32, i32)> {
        let width = hend - hstart;
        let height = vend - vstart;
        (width > 0 && height > 0).then_some((width, height))
    }

    #[inline]
    pub(super) fn extend_row_lr<T: Copy>(
        left_border: &mut [MaybeUninit<T>],
        active: &[T],
        right_border: &mut [MaybeUninit<T>],
    ) {
        let Some(&first) = active.first() else {
            return;
        };
        let last = *active.last().unwrap_or(&first);
        left_border.fill(MaybeUninit::new(first));
        right_border.fill(MaybeUninit::new(last));
    }

    #[inline]
    pub(super) fn copy_uninit_row<T: Copy>(dst: &mut [MaybeUninit<T>], src: &[MaybeUninit<T>]) {
        dst.copy_from_slice(src);
    }
}

// SAFETY: caller guarantees `src` is non-null and aligned for `T`, active rows
// `[v_start..v_end]` have `width` initialized readable samples, and the border
// regions `[-borders.left..width + borders.right]` over rows
// `[-borders.top..height + borders.bottom]` (for active/top/bottom bands) are
// writable and disjoint from any concurrent row-band extension.
unsafe fn extend_plane_raw<T: Copy>(
    src: *mut T,
    src_stride: i32,
    width: i32,
    height: i32,
    borders: core::BorderSpec,
    v_start: i32,
    v_end: i32,
    assert_line: u32,
    assert_func: &CStr,
) {
    let linesize = core::extend_linesize(width, borders.left, borders.right);
    c_assert!(
        linesize <= src_stride,
        c"linesize <= src_stride",
        c"upstream/aom/aom_scale/generic/yv12extend.c",
        assert_line,
        assert_func
    );

    if width > 0 {
        let w = width as usize;
        for row in v_start..v_end {
            let row_ptr = src.offset(core::row_elem_offset(row, src_stride, 0));
            let active = ::core::slice::from_raw_parts(row_ptr.cast_const(), w);
            let left = if borders.left > 0 {
                ::core::slice::from_raw_parts_mut(
                    row_ptr
                        .offset(-(borders.left as isize))
                        .cast::<MaybeUninit<T>>(),
                    borders.left as usize,
                )
            } else {
                &mut []
            };
            let right = if borders.right > 0 {
                ::core::slice::from_raw_parts_mut(
                    row_ptr.add(w).cast::<MaybeUninit<T>>(),
                    borders.right as usize,
                )
            } else {
                &mut []
            };
            core::extend_row_lr(left, active, right);
        }
    }

    if borders.top > 0 && linesize > 0 {
        let len = linesize as usize;
        let src_row_ptr = src
            .offset(-(borders.left as isize))
            .cast::<MaybeUninit<T>>();
        let src_row = ::core::slice::from_raw_parts(src_row_ptr.cast_const(), len);
        for row in -borders.top..0 {
            let dst_ptr = src
                .offset(core::row_elem_offset(row, src_stride, -borders.left))
                .cast::<MaybeUninit<T>>();
            let dst_row = ::core::slice::from_raw_parts_mut(dst_ptr, len);
            core::copy_uninit_row(dst_row, src_row);
        }
    }

    if borders.bottom > 0 && height > 0 && linesize > 0 {
        let len = linesize as usize;
        let src_row_ptr = src
            .offset(core::row_elem_offset(height - 1, src_stride, -borders.left))
            .cast::<MaybeUninit<T>>();
        let src_row = ::core::slice::from_raw_parts(src_row_ptr.cast_const(), len);
        for i in 0..borders.bottom {
            let dst_ptr = src
                .offset(core::row_elem_offset(height + i, src_stride, -borders.left))
                .cast::<MaybeUninit<T>>();
            let dst_row = ::core::slice::from_raw_parts_mut(dst_ptr, len);
            core::copy_uninit_row(dst_row, src_row);
        }
    }
}

// SAFETY: caller guarantees when `width > 0 && height > 0` that `src` and `dst`
// are non-null, properly aligned for `T`, do not overlap, and cover `height`
// rows of `width` readable/writable elements at `src_stride`/`dst_stride`
// (which may be positive or negative).
unsafe fn copy_plane_raw<T: Copy>(
    src: *const T,
    src_stride: i32,
    dst: *mut T,
    dst_stride: i32,
    width: i32,
    height: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let w = width as usize;
    for row in 0..height {
        let src_ptr = src
            .offset(core::row_elem_offset(row, src_stride, 0))
            .cast::<MaybeUninit<T>>();
        let dst_ptr = dst
            .offset(core::row_elem_offset(row, dst_stride, 0))
            .cast::<MaybeUninit<T>>();
        let src_row = ::core::slice::from_raw_parts(src_ptr, w);
        let dst_row = ::core::slice::from_raw_parts_mut(dst_ptr, w);
        core::copy_uninit_row(dst_row, src_row);
    }
}

// SAFETY: caller guarantees `src_bc` and `dst_bc` point to valid
// `YV12_BUFFER_CONFIG` buffers, `plane` is in `0..3`, and the source and
// destination rectangles `(hstart1..hend1, vstart1..vend1)` and
// `(hstart2..hstart2 + width, vstart2..vstart2 + height)` are in-bounds and
// non-overlapping.
unsafe fn copy_yv12_rect(
    src_bc: *const YV12_BUFFER_CONFIG,
    hstart1: i32,
    hend1: i32,
    vstart1: i32,
    vend1: i32,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    hstart2: i32,
    vstart2: i32,
    plane: usize,
) {
    let Some((width, height)) = core::partial_copy_span(hstart1, hend1, vstart1, vend1) else {
        return;
    };
    let src = &*src_bc;
    let dst = &*dst_bc;
    let uv_idx = usize::from(plane > 0);
    let src_stride = src.c2rust_unnamed_3.strides[uv_idx];
    let dst_stride = dst.c2rust_unnamed_3.strides[uv_idx];
    let src_off = core::row_elem_offset(vstart1, src_stride, hstart1);
    let dst_off = core::row_elem_offset(vstart2, dst_stride, hstart2);
    let src_buf = src.c2rust_unnamed_4.buffers[plane];
    let dst_buf = dst.c2rust_unnamed_4.buffers[plane];
    if src.flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let src16 = CONVERT_TO_SHORTPTR(src_buf).cast_const().offset(src_off);
        let dst16 = CONVERT_TO_SHORTPTR(dst_buf).offset(dst_off);
        copy_plane_raw(src16, src_stride, dst16, dst_stride, width, height);
    } else {
        let src8 = src_buf.cast_const().offset(src_off);
        let dst8 = dst_buf.offset(dst_off);
        copy_plane_raw(src8, src_stride, dst8, dst_stride, width, height);
    }
}

// SAFETY: caller guarantees `ybf` points to a valid `YV12_BUFFER_CONFIG`,
// `plane` is in `0..3`, and the selected plane buffer covers `[v_start..v_end]`
// active rows plus its configured borders without aliasing concurrent writers.
pub unsafe extern "C-unwind" fn aom_extend_frame_borders_plane_row_c(
    ybf: *const YV12_BUFFER_CONFIG,
    plane: i32,
    v_start: i32,
    v_end: i32,
) {
    let ybf = &*ybf;
    core::validate_crop_bounds(
        ybf.c2rust_unnamed.c2rust_unnamed.y_width,
        ybf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        ybf.c2rust_unnamed_0.c2rust_unnamed.y_height,
        ybf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        118,
        c"aom_extend_frame_borders_plane_row_c",
    );
    let is_uv = plane > 0;
    let uv_idx = usize::from(is_uv);
    let dims = core::PlaneDims {
        width: ybf.c2rust_unnamed.widths[uv_idx],
        height: ybf.c2rust_unnamed_0.heights[uv_idx],
        crop_width: ybf.c2rust_unnamed_1.crop_widths[uv_idx],
        crop_height: ybf.c2rust_unnamed_2.crop_heights[uv_idx],
    };
    let spec = core::plane_border_spec(
        ybf.border,
        ybf.subsampling_x,
        ybf.subsampling_y,
        is_uv,
        dims,
    );
    let borders = core::row_band_borders(spec, dims.crop_height, v_start, v_end);
    let buf = ybf.c2rust_unnamed_4.buffers[plane as usize];
    let stride = ybf.c2rust_unnamed_3.strides[uv_idx];

    if ybf.flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        extend_plane_raw(
            CONVERT_TO_SHORTPTR(buf),
            stride,
            dims.crop_width,
            dims.crop_height,
            borders,
            v_start,
            v_end,
            73,
            c"extend_plane_high",
        );
    } else {
        c_assert!(
            !buf.is_null(),
            c"src != NULL",
            c"upstream/aom/aom_scale/generic/yv12extend.c",
            26,
            c"extend_plane"
        );
        extend_plane_raw(
            buf,
            stride,
            dims.crop_width,
            dims.crop_height,
            borders,
            v_start,
            v_end,
            29,
            c"extend_plane",
        );
    }
}

// SAFETY: caller guarantees `ybf` points to a valid `YV12_BUFFER_CONFIG` with
// `num_planes` active planes (in `0..=3`), each with initialized active samples
// and writable border storage of width/height `(*ybf).border`.
pub unsafe extern "C-unwind" fn aom_extend_frame_borders_c(
    ybf: *mut YV12_BUFFER_CONFIG,
    num_planes: i32,
) {
    for plane in 0..num_planes {
        let uv_idx = usize::from(plane > 0);
        let crop_height = (*ybf).c2rust_unnamed_2.crop_heights[uv_idx];
        aom_extend_frame_borders_plane_row_c(ybf.cast_const(), plane, 0, crop_height);
    }
}

// SAFETY: caller guarantees `src_bc` and `dst_bc` point to valid non-aliasing
// `YV12_BUFFER_CONFIG` buffers of matching dimensions and bit depth with
// `num_planes` planes (in `0..=3`), and `dst_bc` has writable border storage.
pub unsafe extern "C-unwind" fn aom_yv12_copy_frame_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    num_planes: i32,
) {
    c_assert!(
        (*src_bc).c2rust_unnamed.c2rust_unnamed.y_width
            == (*dst_bc).c2rust_unnamed.c2rust_unnamed.y_width,
        c"src_bc->y_width == dst_bc->y_width",
        c"upstream/aom/aom_scale/generic/yv12extend.c",
        202,
        c"aom_yv12_copy_frame_c"
    );
    c_assert!(
        (*src_bc).c2rust_unnamed_0.c2rust_unnamed.y_height
            == (*dst_bc).c2rust_unnamed_0.c2rust_unnamed.y_height,
        c"src_bc->y_height == dst_bc->y_height",
        c"upstream/aom/aom_scale/generic/yv12extend.c",
        203,
        c"aom_yv12_copy_frame_c"
    );
    c_assert!(
        (*src_bc).flags & YV12_FLAG_HIGHBITDEPTH == (*dst_bc).flags & YV12_FLAG_HIGHBITDEPTH,
        c"(src_bc->flags & YV12_FLAG_HIGHBITDEPTH) == (dst_bc->flags & YV12_FLAG_HIGHBITDEPTH)",
        c"upstream/aom/aom_scale/generic/yv12extend.c",
        207,
        c"aom_yv12_copy_frame_c"
    );
    for plane in 0..num_planes {
        let uv_idx = usize::from(plane > 0);
        let width = (*src_bc).c2rust_unnamed.widths[uv_idx];
        let height = (*src_bc).c2rust_unnamed_0.heights[uv_idx];
        copy_yv12_rect(src_bc, 0, width, 0, height, dst_bc, 0, 0, plane as usize);
    }
    aom_extend_frame_borders_c(dst_bc, num_planes);
}

// SAFETY: caller guarantees `src_ybc` and `dst_ybc` point to valid
// `YV12_BUFFER_CONFIG` buffers whose luma planes do not overlap and cover the
// selected width and height at their respective `y_stride` values.
pub unsafe extern "C-unwind" fn aom_yv12_copy_y_c(
    src_ybc: *const YV12_BUFFER_CONFIG,
    dst_ybc: *mut YV12_BUFFER_CONFIG,
    use_crop: i32,
) {
    let (width, height) = core::copy_plane_dims(
        (*src_ybc).c2rust_unnamed.c2rust_unnamed.y_width,
        (*src_ybc).c2rust_unnamed_0.c2rust_unnamed.y_height,
        (*src_ybc).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*src_ybc).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        use_crop,
    );
    copy_yv12_rect(src_ybc, 0, width, 0, height, dst_ybc, 0, 0, 0);
}

// SAFETY: caller guarantees `src_bc` and `dst_bc` point to valid
// `YV12_BUFFER_CONFIG` buffers whose U planes do not overlap and cover the
// selected width and height at their respective `uv_stride` values.
pub unsafe extern "C-unwind" fn aom_yv12_copy_u_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    use_crop: i32,
) {
    let (width, height) = core::copy_plane_dims(
        (*src_bc).c2rust_unnamed.c2rust_unnamed.uv_width,
        (*src_bc).c2rust_unnamed_0.c2rust_unnamed.uv_height,
        (*src_bc).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
        (*src_bc).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
        use_crop,
    );
    copy_yv12_rect(src_bc, 0, width, 0, height, dst_bc, 0, 0, 1);
}

// SAFETY: caller guarantees `src_bc` and `dst_bc` point to valid
// `YV12_BUFFER_CONFIG` buffers whose V planes do not overlap and cover the
// selected width and height at their respective `uv_stride` values.
pub unsafe extern "C-unwind" fn aom_yv12_copy_v_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    use_crop: i32,
) {
    let (width, height) = core::copy_plane_dims(
        (*src_bc).c2rust_unnamed.c2rust_unnamed.uv_width,
        (*src_bc).c2rust_unnamed_0.c2rust_unnamed.uv_height,
        (*src_bc).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
        (*src_bc).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
        use_crop,
    );
    copy_yv12_rect(src_bc, 0, width, 0, height, dst_bc, 0, 0, 2);
}

// SAFETY: caller guarantees `src_ybc` and `dst_ybc` point to valid
// `YV12_BUFFER_CONFIG` buffers whose luma rectangles `(hstart1..hend1,
// vstart1..vend1)` and `(hstart2..hstart2 + width, vstart2..vstart2 + height)`
// are in-bounds and non-overlapping.
pub unsafe extern "C-unwind" fn aom_yv12_partial_copy_y_c(
    src_ybc: *const YV12_BUFFER_CONFIG,
    hstart1: i32,
    hend1: i32,
    vstart1: i32,
    vend1: i32,
    dst_ybc: *mut YV12_BUFFER_CONFIG,
    hstart2: i32,
    vstart2: i32,
) {
    copy_yv12_rect(
        src_ybc, hstart1, hend1, vstart1, vend1, dst_ybc, hstart2, vstart2, 0,
    );
}

// SAFETY: caller guarantees `src_ybc` and `dst_ybc` satisfy the bounds and
// non-overlap preconditions of `aom_yv12_partial_copy_y_c` for `(hstart..hend,
// vstart..vend)`.
pub unsafe extern "C-unwind" fn aom_yv12_partial_coloc_copy_y_c(
    src_ybc: *const YV12_BUFFER_CONFIG,
    dst_ybc: *mut YV12_BUFFER_CONFIG,
    hstart: i32,
    hend: i32,
    vstart: i32,
    vend: i32,
) {
    aom_yv12_partial_copy_y_c(src_ybc, hstart, hend, vstart, vend, dst_ybc, hstart, vstart);
}

// SAFETY: caller guarantees `src_bc` and `dst_bc` point to valid
// `YV12_BUFFER_CONFIG` buffers whose U rectangles `(hstart1..hend1,
// vstart1..vend1)` and `(hstart2..hstart2 + width, vstart2..vstart2 + height)`
// are in-bounds and non-overlapping.
pub unsafe extern "C-unwind" fn aom_yv12_partial_copy_u_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    hstart1: i32,
    hend1: i32,
    vstart1: i32,
    vend1: i32,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    hstart2: i32,
    vstart2: i32,
) {
    copy_yv12_rect(
        src_bc, hstart1, hend1, vstart1, vend1, dst_bc, hstart2, vstart2, 1,
    );
}

// SAFETY: caller guarantees `src_bc` and `dst_bc` satisfy the bounds and
// non-overlap preconditions of `aom_yv12_partial_copy_u_c` for `(hstart..hend,
// vstart..vend)`.
pub unsafe extern "C-unwind" fn aom_yv12_partial_coloc_copy_u_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    hstart: i32,
    hend: i32,
    vstart: i32,
    vend: i32,
) {
    aom_yv12_partial_copy_u_c(src_bc, hstart, hend, vstart, vend, dst_bc, hstart, vstart);
}

// SAFETY: caller guarantees `src_bc` and `dst_bc` point to valid
// `YV12_BUFFER_CONFIG` buffers whose V rectangles `(hstart1..hend1,
// vstart1..vend1)` and `(hstart2..hstart2 + width, vstart2..vstart2 + height)`
// are in-bounds and non-overlapping.
pub unsafe extern "C-unwind" fn aom_yv12_partial_copy_v_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    hstart1: i32,
    hend1: i32,
    vstart1: i32,
    vend1: i32,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    hstart2: i32,
    vstart2: i32,
) {
    copy_yv12_rect(
        src_bc, hstart1, hend1, vstart1, vend1, dst_bc, hstart2, vstart2, 2,
    );
}

// SAFETY: caller guarantees `src_bc` and `dst_bc` satisfy the bounds and
// non-overlap preconditions of `aom_yv12_partial_copy_v_c` for `(hstart..hend,
// vstart..vend)`.
pub unsafe extern "C-unwind" fn aom_yv12_partial_coloc_copy_v_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    hstart: i32,
    hend: i32,
    vstart: i32,
    vend: i32,
) {
    aom_yv12_partial_copy_v_c(src_bc, hstart, hend, vstart, vend, dst_bc, hstart, vstart);
}

// SAFETY: caller guarantees `ybf` is either null or points to an initialized
// `YV12_BUFFER_CONFIG` owned by libaom with `num_planes` active planes.
pub unsafe extern "C-unwind" fn aom_yv12_realloc_with_new_border_c(
    ybf: *mut YV12_BUFFER_CONFIG,
    new_border: i32,
    byte_alignment: i32,
    alloc_pyramid: bool,
    num_planes: i32,
) -> i32 {
    if ybf.is_null() {
        return -2;
    }
    if new_border == (*ybf).border {
        return 0;
    }
    let mut new_buf: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
    let error = aom_alloc_frame_buffer(
        &raw mut new_buf,
        (*ybf).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*ybf).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        (*ybf).subsampling_x,
        (*ybf).subsampling_y,
        (*ybf).flags & YV12_FLAG_HIGHBITDEPTH,
        new_border,
        byte_alignment,
        alloc_pyramid,
        0,
    );
    if error != 0 {
        aom_free_frame_buffer(&raw mut new_buf);
        return error;
    }
    aom_yv12_copy_frame_c(ybf, &raw mut new_buf, num_planes);
    aom_free_frame_buffer(ybf);
    *ybf = new_buf;
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zeroed_ybf() -> YV12_BUFFER_CONFIG {
        // SAFETY: `YV12_BUFFER_CONFIG` is a C POD struct where all-zeros is valid.
        unsafe { ::core::mem::zeroed() }
    }

    #[test]
    fn extend_plane_8bit_uninit_borders_and_odd_dimensions() {
        // Allocate an uninitialized plane buffer with left/right/top/bottom borders
        // so Miri catches any `&mut [u8]` formed over uninitialized border bytes.
        let width = 5i32;
        let height = 3i32;
        let top = 2i32;
        let bottom = 3i32;
        let left = 4i32;
        let right = 5i32;
        let stride = 16i32; // extra inter-row padding beyond `left + width + right == 14`
        let total_rows = (top + height + bottom) as usize;
        let mut storage = vec![MaybeUninit::<u8>::uninit(); total_rows * stride as usize];

        let origin = (top as usize) * (stride as usize) + (left as usize);
        for r in 0..height as usize {
            for c in 0..width as usize {
                storage[origin + r * stride as usize + c].write((10 * r + c + 1) as u8);
            }
        }

        // SAFETY: `src` points to the active `(0, 0)` pixel inside `storage`
        // with full border margins on all four sides.
        unsafe {
            let src = storage.as_mut_ptr().add(origin).cast::<u8>();
            extend_plane_raw(
                src,
                stride,
                width,
                height,
                core::BorderSpec {
                    top,
                    left,
                    bottom,
                    right,
                },
                0,
                height,
                29,
                c"extend_plane",
            );
        }

        for r in -top..(height + bottom) {
            let clamped_r = r.clamp(0, height - 1) as usize;
            for c in -left..(width + right) {
                let clamped_c = c.clamp(0, width - 1) as usize;
                let expected = (10 * clamped_r + clamped_c + 1) as u8;
                let idx = ((r + top) as usize) * (stride as usize) + ((c + left) as usize);
                // SAFETY: `extend_plane_raw` initialized every pixel in the extended rectangle.
                let actual = unsafe { storage[idx].assume_init() };
                assert_eq!(actual, expected, "mismatch at ({r}, {c})");
            }
        }
    }

    #[test]
    fn extend_frame_borders_8bit_and_highbd_subsampled_and_row_bands() {
        for &use_highbd in &[0i32, 1i32] {
            let mut ybf = zeroed_ybf();
            // Odd crop dimensions (11x7) with 4:2:0 subsampling (chroma crop 6x4, aligned 8x4).
            // SAFETY: allocates, fills, extends, and frees a local frame buffer.
            unsafe {
                assert_eq!(
                    aom_alloc_frame_buffer(&raw mut ybf, 11, 7, 1, 1, use_highbd, 32, 32, false, 0),
                    0
                );

                // Fill active crop pixels on Y, U, V.
                for plane in 0..3usize {
                    let is_uv = usize::from(plane > 0);
                    let w = ybf.c2rust_unnamed_1.crop_widths[is_uv] as usize;
                    let h = ybf.c2rust_unnamed_2.crop_heights[is_uv] as usize;
                    let stride = ybf.c2rust_unnamed_3.strides[is_uv] as usize;
                    let buf = ybf.c2rust_unnamed_4.buffers[plane];
                    for r in 0..h {
                        for c in 0..w {
                            let val = (plane * 100 + r * 17 + c + 1) as u16;
                            if use_highbd != 0 {
                                *CONVERT_TO_SHORTPTR(buf).add(r * stride + c) = val;
                            } else {
                                *buf.add(r * stride + c) = (val & 0xff) as u8;
                            }
                        }
                    }
                }

                // Extend in two disjoint row bands per plane via `aom_extend_frame_borders_plane_row_c`.
                for plane in 0..3i32 {
                    let is_uv = usize::from(plane > 0);
                    let crop_h = ybf.c2rust_unnamed_2.crop_heights[is_uv];
                    let mid = crop_h / 2;
                    aom_extend_frame_borders_plane_row_c(&raw const ybf, plane, 0, mid);
                    aom_extend_frame_borders_plane_row_c(&raw const ybf, plane, mid, crop_h);
                }

                // Verify top/bottom/left/right borders (including right/bottom alignment padding).
                for plane in 0..3usize {
                    let is_uv = usize::from(plane > 0);
                    let crop_w = ybf.c2rust_unnamed_1.crop_widths[is_uv];
                    let crop_h = ybf.c2rust_unnamed_2.crop_heights[is_uv];
                    let top = ybf.border >> if is_uv != 0 { ybf.subsampling_y } else { 0 };
                    let left = ybf.border >> if is_uv != 0 { ybf.subsampling_x } else { 0 };
                    let bottom = top + ybf.c2rust_unnamed_0.heights[is_uv] - crop_h;
                    let right = left + ybf.c2rust_unnamed.widths[is_uv] - crop_w;
                    let stride = ybf.c2rust_unnamed_3.strides[is_uv];
                    let buf = ybf.c2rust_unnamed_4.buffers[plane];

                    for r in [-top, -1, 0, crop_h - 1, crop_h, crop_h + bottom - 1] {
                        let cr = r.clamp(0, crop_h - 1) as usize;
                        for c in [-left, -1, 0, crop_w - 1, crop_w, crop_w + right - 1] {
                            let cc = c.clamp(0, crop_w - 1) as usize;
                            let expected = (plane * 100 + cr * 17 + cc + 1) as u16;
                            let off = core::row_elem_offset(r, stride, c);
                            let actual = if use_highbd != 0 {
                                *CONVERT_TO_SHORTPTR(buf).offset(off)
                            } else {
                                u16::from(*buf.offset(off))
                            };
                            let expected = if use_highbd != 0 {
                                expected
                            } else {
                                expected & 0xff
                            };
                            assert_eq!(
                                actual, expected,
                                "highbd={use_highbd} plane={plane} ({r},{c})"
                            );
                        }
                    }
                }

                // Realloc with a larger border and verify content is preserved.
                assert_eq!(
                    aom_yv12_realloc_with_new_border_c(&raw mut ybf, 64, 32, false, 3),
                    0
                );
                assert_eq!(ybf.border, 64);
                let y00 = if use_highbd != 0 {
                    *CONVERT_TO_SHORTPTR(ybf.c2rust_unnamed_4.c2rust_unnamed.y_buffer)
                } else {
                    u16::from(*ybf.c2rust_unnamed_4.c2rust_unnamed.y_buffer)
                };
                assert_eq!(y00, 1);

                assert_eq!(aom_free_frame_buffer(&raw mut ybf), 0);
            }
        }
    }

    #[test]
    fn copy_plane_different_and_negative_strides_and_partial_copy() {
        // Test copy_plane_raw directly with positive and negative strides and uninit destination.
        let width = 6i32;
        let height = 4i32;
        let src_stride = 10i32;
        let dst_stride = -8i32;
        let mut src = vec![0u16; (height * src_stride) as usize];
        for r in 0..height as usize {
            for c in 0..width as usize {
                src[r * src_stride as usize + c] = (r * 100 + c + 1) as u16;
            }
        }
        let mut dst = vec![MaybeUninit::<u16>::uninit(); (height * 8) as usize];
        let dst_last_row = ((height - 1) * 8) as usize;

        // SAFETY: `dst` has 4 rows spaced by `-8` starting at `dst_last_row`.
        unsafe {
            copy_plane_raw(
                src.as_ptr(),
                src_stride,
                dst.as_mut_ptr().add(dst_last_row).cast::<u16>(),
                dst_stride,
                width,
                height,
            );
        }
        for r in 0..height as usize {
            let dst_row_idx = (height as usize - 1 - r) * 8;
            for c in 0..width as usize {
                // SAFETY: row `r` columns `0..width` were initialized by `copy_plane_raw`.
                let actual = unsafe { dst[dst_row_idx + c].assume_init() };
                assert_eq!(actual, (r * 100 + c + 1) as u16);
            }
        }

        // Exercise partial copy and copy_y/u/v across different strides on highbd buffers.
        let mut src_fb = zeroed_ybf();
        let mut dst_fb = zeroed_ybf();
        // SAFETY: allocates, copies between, and frees two local frame buffers.
        unsafe {
            assert_eq!(
                aom_alloc_frame_buffer(&raw mut src_fb, 16, 16, 1, 1, 1, 32, 32, false, 0),
                0
            );
            assert_eq!(
                aom_alloc_frame_buffer(&raw mut dst_fb, 16, 16, 1, 1, 1, 64, 32, false, 0),
                0
            );
            assert_ne!(
                src_fb.c2rust_unnamed_3.c2rust_unnamed.y_stride,
                dst_fb.c2rust_unnamed_3.c2rust_unnamed.y_stride
            );

            let sy = CONVERT_TO_SHORTPTR(src_fb.c2rust_unnamed_4.c2rust_unnamed.y_buffer);
            let sy_stride = src_fb.c2rust_unnamed_3.c2rust_unnamed.y_stride as usize;
            for r in 0..16usize {
                for c in 0..16usize {
                    *sy.add(r * sy_stride + c) = (r * 32 + c + 10) as u16;
                }
            }

            aom_yv12_partial_copy_y_c(&raw const src_fb, 2, 10, 3, 9, &raw mut dst_fb, 4, 5);
            let dy = CONVERT_TO_SHORTPTR(dst_fb.c2rust_unnamed_4.c2rust_unnamed.y_buffer);
            let dy_stride = dst_fb.c2rust_unnamed_3.c2rust_unnamed.y_stride as usize;
            for r in 0..6usize {
                for c in 0..8usize {
                    assert_eq!(
                        *dy.add((5 + r) * dy_stride + (4 + c)),
                        ((3 + r) * 32 + (2 + c) + 10) as u16
                    );
                }
            }

            aom_yv12_copy_y_c(&raw const src_fb, &raw mut dst_fb, 1);
            aom_yv12_copy_u_c(&raw const src_fb, &raw mut dst_fb, 1);
            aom_yv12_copy_v_c(&raw const src_fb, &raw mut dst_fb, 1);
            for r in 0..16usize {
                for c in 0..16usize {
                    assert_eq!(*dy.add(r * dy_stride + c), (r * 32 + c + 10) as u16);
                }
            }

            assert_eq!(aom_free_frame_buffer(&raw mut src_fb), 0);
            assert_eq!(aom_free_frame_buffer(&raw mut dst_fb), 0);
        }
    }
}
