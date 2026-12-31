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

use crate::aom_scale::generic::yv12config::{aom_alloc_frame_buffer, aom_free_frame_buffer};
use crate::types::*;

mod env {
    use ::core::marker::PhantomData;
    use ::core::mem::MaybeUninit;

    use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
    use crate::types::*;

    use super::core;

    struct YbfMeta {
        buffers: [*mut u8; 3],
        strides: [i32; 2],
        widths: [i32; 2],
        heights: [i32; 2],
        crop_widths: [i32; 2],
        crop_heights: [i32; 2],
        border: i32,
        ss_x: i32,
        ss_y: i32,
        flags: i32,
    }

    pub(super) struct YbfHandle<'a>(YbfMeta, PhantomData<&'a mut YV12_BUFFER_CONFIG>);

    #[inline]
    fn meta_from_config(r: &YV12_BUFFER_CONFIG) -> YbfMeta {
        assert!((0..=2).contains(&r.subsampling_x) && (0..=2).contains(&r.subsampling_y));
        // SAFETY: union fields of `YV12_BUFFER_CONFIG` are same-layout arrays/structs of `i32`/`*mut u8`.
        let (buffers, strides, widths, heights, crop_widths, crop_heights) = unsafe {
            (
                r.c2rust_unnamed_4.buffers,
                r.c2rust_unnamed_3.strides,
                r.c2rust_unnamed.widths,
                r.c2rust_unnamed_0.heights,
                r.c2rust_unnamed_1.crop_widths,
                r.c2rust_unnamed_2.crop_heights,
            )
        };
        YbfMeta {
            buffers,
            strides,
            widths,
            heights,
            crop_widths,
            crop_heights,
            border: r.border,
            ss_x: r.subsampling_x,
            ss_y: r.subsampling_y,
            flags: r.flags,
        }
    }

    pub(super) enum PlaneOp<'b> {
        ExtendLr {
            plane: usize,
            row: i32,
            width: i32,
            left: i32,
            right: i32,
        },
        CopyExtendedRow {
            plane: usize,
            src_row: i32,
            dst_row: i32,
            left: i32,
            linesize: i32,
        },
        CopyRectRow {
            src: &'b YbfHandle<'b>,
            plane: usize,
            src_row: i32,
            src_col: i32,
            dst_row: i32,
            dst_col: i32,
            width: i32,
        },
    }

    enum ValidatedOp {
        ExtendLr {
            buf: *mut u8,
            off: isize,
            w: usize,
            l: usize,
            r: usize,
        },
        CopyRow {
            sbuf: *mut u8,
            soff: isize,
            dbuf: *mut u8,
            doff: isize,
            len: usize,
        },
    }

    // SAFETY: caller guarantees `p` is non-null, aligned for `T`, readable for `w` elements,
    // and writable for `l` elements before `p` and `r` elements after `p + w`.
    #[inline]
    unsafe fn extend_lr_raw<T: Copy>(p: *mut T, w: usize, l: usize, r: usize) {
        use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};
        let (lp, rp) = (p.offset(-(l as isize)).cast(), p.add(w).cast());
        core::extend_row_lr(slm(lp, l), sl(p, w), slm(rp, r));
    }

    // SAFETY: caller guarantees `s` and `d` are non-null, aligned for `T`, non-overlapping,
    // and valid for `len` `MaybeUninit<T>` reads and writes respectively.
    #[inline]
    unsafe fn copy_row_raw<T: Copy>(s: *const T, d: *mut T, len: usize) {
        use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};
        core::copy_uninit_row(
            slm(d.cast::<MaybeUninit<T>>(), len),
            sl(s.cast::<MaybeUninit<T>>(), len),
        );
    }

    #[inline]
    fn exec_typed<T: Copy>(vop: ValidatedOp, map: fn(*mut u8) -> *mut T) {
        match vop {
            ValidatedOp::ExtendLr { buf, off, w, l, r } => {
                let p = map(buf).wrapping_offset(off);
                // SAFETY: `run_plane_op` validated non-null, aligned, in-bounds extend spans.
                unsafe { extend_lr_raw(p, w, l, r) }
            }
            ValidatedOp::CopyRow {
                sbuf,
                soff,
                dbuf,
                doff,
                len,
            } => {
                let (s, d) = (
                    map(sbuf).wrapping_offset(soff),
                    map(dbuf).wrapping_offset(doff),
                );
                // SAFETY: `run_plane_op` validated non-null, aligned, in-bounds, non-overlapping spans.
                unsafe { copy_row_raw(s, d, len) }
            }
        }
    }

    pub(super) struct ReallocTarget<'a> {
        ybf: *mut YV12_BUFFER_CONFIG,
        _marker: PhantomData<&'a mut YV12_BUFFER_CONFIG>,
    }

    impl<'a> ReallocTarget<'a> {
        // SAFETY: caller guarantees `ybf` is either null or points to an initialized
        // `YV12_BUFFER_CONFIG` owned by libaom with `np` active planes for `'a`.
        #[inline]
        pub(super) unsafe fn new(ybf: *mut YV12_BUFFER_CONFIG) -> Self {
            Self {
                ybf,
                _marker: PhantomData,
            }
        }

        pub(super) fn realloc_with_new_border(
            self,
            nb: i32,
            align: i32,
            pyr: bool,
            np: i32,
        ) -> i32 {
            if self.ybf.is_null() {
                return -2;
            }
            assert!((0..=3).contains(&np));
            // SAFETY: `self.ybf` is non-null, initialized, and exclusively owned per `ReallocTarget::new`,
            // and `np` was validated to `0..=3` above.
            unsafe {
                let h = YbfHandle::new(self.ybf.cast_const());
                if nb == h.border() {
                    return 0;
                }
                let (d, hbd) = (h.plane_dims(0), h.flags() & YV12_FLAG_HIGHBITDEPTH);
                let (w, ht, sx, sy) = (d.crop_width, d.crop_height, h.ss_x(), h.ss_y());
                let mut cfg: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
                let e = super::aom_alloc_frame_buffer(
                    &raw mut cfg,
                    w,
                    ht,
                    sx,
                    sy,
                    hbd,
                    nb,
                    align,
                    pyr,
                    0,
                );
                if e != 0 {
                    return (super::aom_free_frame_buffer(&raw mut cfg), e).1;
                }
                super::aom_yv12_copy_frame_c(self.ybf, &raw mut cfg, np);
                super::aom_free_frame_buffer(self.ybf);
                *self.ybf = cfg;
                0
            }
        }
    }

    impl<'a> YbfHandle<'a> {
        // SAFETY: caller guarantees `ybf` is non-null and points to a valid
        // `YV12_BUFFER_CONFIG` whose plane buffers remain valid for `'a` over
        // their configured dimensions and borders without aliasing concurrent
        // writers on any rows touched by this handle.
        #[inline]
        pub(super) unsafe fn new(ybf: *const YV12_BUFFER_CONFIG) -> Self {
            assert!(!ybf.is_null());
            Self(meta_from_config(&*ybf), PhantomData)
        }

        #[inline]
        pub(super) fn is_hbd(&self) -> bool {
            self.0.flags & YV12_FLAG_HIGHBITDEPTH != 0
        }

        #[inline]
        pub(super) fn flags(&self) -> i32 {
            self.0.flags
        }

        #[inline]
        pub(super) fn border(&self) -> i32 {
            self.0.border
        }

        #[inline]
        pub(super) fn ss_x(&self) -> i32 {
            self.0.ss_x
        }

        #[inline]
        pub(super) fn ss_y(&self) -> i32 {
            self.0.ss_y
        }

        #[inline]
        pub(super) fn plane_dims(&self, plane: usize) -> core::PlaneDims {
            assert!(plane < 3);
            let i = usize::from(plane > 0);
            core::PlaneDims {
                width: self.0.widths[i],
                height: self.0.heights[i],
                crop_width: self.0.crop_widths[i],
                crop_height: self.0.crop_heights[i],
            }
        }

        #[inline]
        pub(super) fn stride(&self, plane: usize) -> i32 {
            assert!(plane < 3);
            self.0.strides[usize::from(plane > 0)]
        }

        #[inline]
        pub(super) fn has_buf(&self, plane: usize) -> bool {
            assert!(plane < 3);
            !self.0.buffers[plane].is_null()
        }

        fn plane_extents(&self, plane: usize) -> (i64, i64, i64, i64) {
            let i = usize::from(plane > 0);
            let bx = if self.0.border > 0 {
                (self.0.border >> if i != 0 { self.0.ss_x } else { 0 }) as i64
            } else {
                0
            };
            let by = if self.0.border > 0 {
                (self.0.border >> if i != 0 { self.0.ss_y } else { 0 }) as i64
            } else {
                0
            };
            let w = self.0.widths[i].max(self.0.crop_widths[i]) as i64;
            let h = self.0.heights[i].max(self.0.crop_heights[i]) as i64;
            (bx, by, w, h)
        }

        fn checked_row_span(&self, plane: usize, row: i32, col: i32, len: i32) -> (*mut u8, isize) {
            assert!(plane < 3);
            assert!(len > 0);
            let (bx, by, max_w, max_h) = self.plane_extents(plane);
            let r = row as i64;
            let c0 = col as i64;
            let c1 = c0.checked_add(len as i64).expect("col + len overflow");
            assert!(r >= -by && r < max_h + by);
            assert!(c0 >= -bx && c1 <= max_w + bx);
            let buf = self.0.buffers[plane];
            assert!(!buf.is_null());
            let stride = self.0.strides[usize::from(plane > 0)];
            let off = (row as isize)
                .checked_mul(stride as isize)
                .and_then(|v| v.checked_add(col as isize))
                .expect("row offset overflow");
            let _end = off
                .checked_add(len as isize)
                .expect("row end offset overflow");
            (buf, off)
        }

        pub(super) fn run_plane_op(&mut self, op: PlaneOp<'_>) {
            let vop = match op {
                PlaneOp::ExtendLr {
                    plane,
                    row,
                    width,
                    left,
                    right,
                } => {
                    assert!(width > 0 && left >= 0 && right >= 0);
                    let total =
                        i32::try_from(i64::from(width) + i64::from(left) + i64::from(right))
                            .expect("linesize overflow");
                    let (buf, base_off) = self.checked_row_span(plane, row, -left, total);
                    ValidatedOp::ExtendLr {
                        buf,
                        off: base_off
                            .checked_add(left as isize)
                            .expect("extend offset overflow"),
                        w: width as usize,
                        l: left as usize,
                        r: right as usize,
                    }
                }
                PlaneOp::CopyExtendedRow {
                    plane,
                    src_row,
                    dst_row,
                    left,
                    linesize,
                } => {
                    assert!(src_row != dst_row && linesize > 0 && left >= 0);
                    let (buf, soff) = self.checked_row_span(plane, src_row, -left, linesize);
                    let (_, doff) = self.checked_row_span(plane, dst_row, -left, linesize);
                    assert!(soff.abs_diff(doff) >= linesize as usize);
                    ValidatedOp::CopyRow {
                        sbuf: buf,
                        soff,
                        dbuf: buf,
                        doff,
                        len: linesize as usize,
                    }
                }
                PlaneOp::CopyRectRow {
                    src,
                    plane,
                    src_row,
                    src_col,
                    dst_row,
                    dst_col,
                    width,
                } => {
                    assert_eq!(self.is_hbd(), src.is_hbd());
                    let (sbuf, soff) = src.checked_row_span(plane, src_row, src_col, width);
                    let (dbuf, doff) = self.checked_row_span(plane, dst_row, dst_col, width);
                    let hbd = self.is_hbd();
                    let scale = if hbd { 2i128 } else { 1i128 };
                    let s_base = if hbd {
                        CONVERT_TO_SHORTPTR(sbuf).addr() as i128
                    } else {
                        sbuf.addr() as i128
                    };
                    let d_base = if hbd {
                        CONVERT_TO_SHORTPTR(dbuf).addr() as i128
                    } else {
                        dbuf.addr() as i128
                    };
                    let s_start = s_base + (soff as i128) * scale;
                    let s_end = s_start + (width as i128) * scale;
                    let d_start = d_base + (doff as i128) * scale;
                    let d_end = d_start + (width as i128) * scale;
                    assert!(
                        s_end <= d_start || d_end <= s_start,
                        "CopyRectRow src and dst spans overlap"
                    );
                    ValidatedOp::CopyRow {
                        sbuf,
                        soff,
                        dbuf,
                        doff,
                        len: width as usize,
                    }
                }
            };
            if self.is_hbd() {
                exec_typed::<u16>(vop, |p| CONVERT_TO_SHORTPTR(p));
            } else {
                exec_typed::<u8>(vop, |p| p);
            }
        }
    }
}

#[forbid(unsafe_code)]
mod core {
    use ::core::ffi::CStr;
    use ::core::mem::MaybeUninit;

    use super::env::{PlaneOp, YbfHandle};
    use crate::platform::c_assert;
    use crate::types::YV12_FLAG_HIGHBITDEPTH;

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

    pub(super) fn extend_plane_band(
        ybf: &mut YbfHandle<'_>,
        plane: usize,
        v_start: i32,
        v_end: i32,
    ) {
        let y_dims = ybf.plane_dims(0);
        validate_crop_bounds(
            y_dims.width,
            y_dims.crop_width,
            y_dims.height,
            y_dims.crop_height,
            118,
            c"aom_extend_frame_borders_plane_row_c",
        );
        let is_uv = plane > 0;
        let dims = ybf.plane_dims(plane);
        let spec = plane_border_spec(ybf.border(), ybf.ss_x(), ybf.ss_y(), is_uv, dims);
        let borders = row_band_borders(spec, dims.crop_height, v_start, v_end);
        let (assert_line, assert_func) = if ybf.is_hbd() {
            (73, c"extend_plane_high")
        } else {
            c_assert!(
                ybf.has_buf(plane),
                c"src != NULL",
                c"upstream/aom/aom_scale/generic/yv12extend.c",
                26,
                c"extend_plane"
            );
            (29, c"extend_plane")
        };
        let linesize = extend_linesize(dims.crop_width, borders.left, borders.right);
        c_assert!(
            linesize <= ybf.stride(plane),
            c"linesize <= src_stride",
            c"upstream/aom/aom_scale/generic/yv12extend.c",
            assert_line,
            assert_func
        );
        if dims.crop_width > 0 {
            for row in v_start..v_end {
                ybf.run_plane_op(PlaneOp::ExtendLr {
                    plane,
                    row,
                    width: dims.crop_width,
                    left: borders.left,
                    right: borders.right,
                });
            }
        }
        if borders.top > 0 && linesize > 0 {
            for row in -borders.top..0 {
                ybf.run_plane_op(PlaneOp::CopyExtendedRow {
                    plane,
                    src_row: 0,
                    dst_row: row,
                    left: borders.left,
                    linesize,
                });
            }
        }
        if borders.bottom > 0 && dims.crop_height > 0 && linesize > 0 {
            let src_row = dims.crop_height - 1;
            for i in 0..borders.bottom {
                ybf.run_plane_op(PlaneOp::CopyExtendedRow {
                    plane,
                    src_row,
                    dst_row: dims.crop_height + i,
                    left: borders.left,
                    linesize,
                });
            }
        }
    }

    pub(super) fn extend_frame_borders(ybf: &mut YbfHandle<'_>, num_planes: i32) {
        for plane in 0..num_planes {
            let p = plane as usize;
            let crop_height = ybf.plane_dims(p).crop_height;
            extend_plane_band(ybf, p, 0, crop_height);
        }
    }

    pub(super) fn copy_yv12_rect(
        src: &YbfHandle<'_>,
        hstart1: i32,
        hend1: i32,
        vstart1: i32,
        vend1: i32,
        dst: &mut YbfHandle<'_>,
        hstart2: i32,
        vstart2: i32,
        plane: usize,
    ) {
        let Some((width, height)) = partial_copy_span(hstart1, hend1, vstart1, vend1) else {
            return;
        };
        for row in 0..height {
            dst.run_plane_op(PlaneOp::CopyRectRow {
                src,
                plane,
                src_row: vstart1 + row,
                src_col: hstart1,
                dst_row: vstart2 + row,
                dst_col: hstart2,
                width,
            });
        }
    }

    pub(super) fn copy_frame(src: &YbfHandle<'_>, dst: &mut YbfHandle<'_>, num_planes: i32) {
        let sy = src.plane_dims(0);
        let dy = dst.plane_dims(0);
        c_assert!(
            sy.width == dy.width,
            c"src_bc->y_width == dst_bc->y_width",
            c"upstream/aom/aom_scale/generic/yv12extend.c",
            202,
            c"aom_yv12_copy_frame_c"
        );
        c_assert!(
            sy.height == dy.height,
            c"src_bc->y_height == dst_bc->y_height",
            c"upstream/aom/aom_scale/generic/yv12extend.c",
            203,
            c"aom_yv12_copy_frame_c"
        );
        c_assert!(
            src.flags() & YV12_FLAG_HIGHBITDEPTH == dst.flags() & YV12_FLAG_HIGHBITDEPTH,
            c"(src_bc->flags & YV12_FLAG_HIGHBITDEPTH) == (dst_bc->flags & YV12_FLAG_HIGHBITDEPTH)",
            c"upstream/aom/aom_scale/generic/yv12extend.c",
            207,
            c"aom_yv12_copy_frame_c"
        );
        for plane in 0..num_planes {
            let p = plane as usize;
            let d = src.plane_dims(p);
            copy_yv12_rect(src, 0, d.width, 0, d.height, dst, 0, 0, p);
        }
        extend_frame_borders(dst, num_planes);
    }

    pub(super) fn copy_plane(
        src: &YbfHandle<'_>,
        dst: &mut YbfHandle<'_>,
        plane: usize,
        use_crop: i32,
    ) {
        let d = src.plane_dims(plane);
        let (width, height) =
            copy_plane_dims(d.width, d.height, d.crop_width, d.crop_height, use_crop);
        copy_yv12_rect(src, 0, width, 0, height, dst, 0, 0, plane);
    }
}

use env::YbfHandle as H;

macro_rules! define_plane_copy_shims {
    ($(($copy_fn:ident, $part_fn:ident, $coloc_fn:ident, $plane:expr)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `s` and `d` point to valid `YV12_BUFFER_CONFIG`
            // buffers whose plane `$plane` does not overlap and covers the selected dimensions.
            pub unsafe extern "C-unwind" fn $copy_fn(
                s: *const YV12_BUFFER_CONFIG,
                d: *mut YV12_BUFFER_CONFIG,
                crop: i32,
            ) {
                core::copy_plane(&H::new(s), &mut H::new(d), $plane, crop);
            }

            // SAFETY: caller guarantees `s` and `d` point to valid `YV12_BUFFER_CONFIG`
            // buffers whose plane `$plane` rectangles are in-bounds and non-overlapping.
            pub unsafe extern "C-unwind" fn $part_fn(
                s: *const YV12_BUFFER_CONFIG,
                h1: i32,
                he: i32,
                v1: i32,
                ve: i32,
                d: *mut YV12_BUFFER_CONFIG,
                h2: i32,
                v2: i32,
            ) {
                core::copy_yv12_rect(&H::new(s), h1, he, v1, ve, &mut H::new(d), h2, v2, $plane);
            }

            // SAFETY: caller guarantees `s` and `d` satisfy `$part_fn` for `(hs..he, vs..ve)`.
            pub unsafe extern "C-unwind" fn $coloc_fn(
                s: *const YV12_BUFFER_CONFIG,
                d: *mut YV12_BUFFER_CONFIG,
                hs: i32,
                he: i32,
                vs: i32,
                ve: i32,
            ) {
                $part_fn(s, hs, he, vs, ve, d, hs, vs);
            }
        )*
    };
}

// SAFETY: caller guarantees `ybf` points to a valid `YV12_BUFFER_CONFIG`,
// `p` is in `0..3`, and the selected plane buffer covers `[vs..ve]` active rows
// plus its configured borders without aliasing concurrent writers.
pub unsafe extern "C-unwind" fn aom_extend_frame_borders_plane_row_c(
    ybf: *const YV12_BUFFER_CONFIG,
    p: i32,
    vs: i32,
    ve: i32,
) {
    core::extend_plane_band(&mut H::new(ybf), p as usize, vs, ve);
}

// SAFETY: caller guarantees `ybf` points to a valid `YV12_BUFFER_CONFIG` with
// `np` active planes (in `0..=3`), each with initialized active samples and
// writable border storage of width/height `(*ybf).border`.
pub unsafe extern "C-unwind" fn aom_extend_frame_borders_c(ybf: *mut YV12_BUFFER_CONFIG, np: i32) {
    core::extend_frame_borders(&mut H::new(ybf.cast_const()), np);
}

// SAFETY: caller guarantees `s` and `d` point to valid non-aliasing
// `YV12_BUFFER_CONFIG` buffers of matching dimensions and bit depth with `np`
// planes (in `0..=3`), and `d` has writable border storage.
pub unsafe extern "C-unwind" fn aom_yv12_copy_frame_c(
    s: *const YV12_BUFFER_CONFIG,
    d: *mut YV12_BUFFER_CONFIG,
    np: i32,
) {
    core::copy_frame(&H::new(s), &mut H::new(d), np);
}

define_plane_copy_shims!(
    (
        aom_yv12_copy_y_c,
        aom_yv12_partial_copy_y_c,
        aom_yv12_partial_coloc_copy_y_c,
        0
    ),
    (
        aom_yv12_copy_u_c,
        aom_yv12_partial_copy_u_c,
        aom_yv12_partial_coloc_copy_u_c,
        1
    ),
    (
        aom_yv12_copy_v_c,
        aom_yv12_partial_copy_v_c,
        aom_yv12_partial_coloc_copy_v_c,
        2
    ),
);

// SAFETY: caller guarantees `ybf` is either null or points to an initialized
// `YV12_BUFFER_CONFIG` owned by libaom with `np` active planes.
pub unsafe extern "C-unwind" fn aom_yv12_realloc_with_new_border_c(
    ybf: *mut YV12_BUFFER_CONFIG,
    nb: i32,
    align: i32,
    pyr: bool,
    np: i32,
) -> i32 {
    env::ReallocTarget::new(ybf).realloc_with_new_border(nb, align, pyr, np)
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;
    use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

    fn zeroed_ybf() -> YV12_BUFFER_CONFIG {
        // SAFETY: `YV12_BUFFER_CONFIG` is a C POD struct where all-zeros is valid.
        unsafe { ::core::mem::zeroed() }
    }

    #[test]
    fn extend_plane_8bit_uninit_borders_and_odd_dimensions() {
        let width = 5i32;
        let height = 3i32;
        let border = 4i32;
        let aligned_w = 8i32;
        let aligned_h = 4i32;
        let stride = 16i32;
        let total_rows = (border + aligned_h + border) as usize;
        let mut storage = vec![MaybeUninit::<u8>::uninit(); total_rows * stride as usize];

        let origin = (border as usize) * (stride as usize) + (border as usize);
        for r in 0..height as usize {
            for c in 0..width as usize {
                storage[origin + r * stride as usize + c].write((10 * r + c + 1) as u8);
            }
        }

        let mut ybf = zeroed_ybf();
        ybf.c2rust_unnamed.c2rust_unnamed.y_width = aligned_w;
        ybf.c2rust_unnamed_0.c2rust_unnamed.y_height = aligned_h;
        ybf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = width;
        ybf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = height;
        ybf.c2rust_unnamed_3.c2rust_unnamed.y_stride = stride;
        ybf.border = border;
        unsafe {
            ybf.c2rust_unnamed_4.c2rust_unnamed.y_buffer =
                storage.as_mut_ptr().add(origin).cast::<u8>();
            aom_extend_frame_borders_plane_row_c(&raw const ybf, 0, 0, height);
        }

        let right = border + aligned_w - width;
        let bottom = border + aligned_h - height;
        for r in -border..(height + bottom) {
            let clamped_r = r.clamp(0, height - 1) as usize;
            for c in -border..(width + right) {
                let clamped_c = c.clamp(0, width - 1) as usize;
                let expected = (10 * clamped_r + clamped_c + 1) as u8;
                let idx = ((r + border) as usize) * (stride as usize) + ((c + border) as usize);
                let actual = unsafe { storage[idx].assume_init() };
                assert_eq!(actual, expected, "mismatch at ({r}, {c})");
            }
        }
    }

    #[test]
    fn extend_frame_borders_8bit_and_highbd_subsampled_and_row_bands() {
        for &use_highbd in &[0i32, 1i32] {
            let mut ybf = zeroed_ybf();
            unsafe {
                assert_eq!(
                    aom_alloc_frame_buffer(&raw mut ybf, 11, 7, 1, 1, use_highbd, 32, 32, false, 0),
                    0
                );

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

                for plane in 0..3i32 {
                    let is_uv = usize::from(plane > 0);
                    let crop_h = ybf.c2rust_unnamed_2.crop_heights[is_uv];
                    let mid = crop_h / 2;
                    aom_extend_frame_borders_plane_row_c(&raw const ybf, plane, 0, mid);
                    aom_extend_frame_borders_plane_row_c(&raw const ybf, plane, mid, crop_h);
                }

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
                            let off = (r as isize) * (stride as isize) + (c as isize);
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
        let width = 6i32;
        let height = 4i32;
        let src_stride = 10i32;
        let dst_stride = -8i32;
        let mut src = vec![0u8; (height * src_stride) as usize];
        for r in 0..height as usize {
            for c in 0..width as usize {
                src[r * src_stride as usize + c] = (r * 10 + c + 1) as u8;
            }
        }
        let mut dst = vec![MaybeUninit::<u8>::uninit(); (height * 8) as usize];
        let dst_last_row = ((height - 1) * 8) as usize;

        let mut src_cfg = zeroed_ybf();
        src_cfg.c2rust_unnamed.c2rust_unnamed.y_width = width;
        src_cfg.c2rust_unnamed_0.c2rust_unnamed.y_height = height;
        src_cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = src_stride;
        src_cfg.c2rust_unnamed_4.c2rust_unnamed.y_buffer = src.as_mut_ptr();

        let mut dst_cfg = zeroed_ybf();
        dst_cfg.c2rust_unnamed.c2rust_unnamed.y_width = width;
        dst_cfg.c2rust_unnamed_0.c2rust_unnamed.y_height = height;
        dst_cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = dst_stride;

        unsafe {
            dst_cfg.c2rust_unnamed_4.c2rust_unnamed.y_buffer =
                dst.as_mut_ptr().add(dst_last_row).cast::<u8>();
            aom_yv12_copy_y_c(&raw const src_cfg, &raw mut dst_cfg, 0);
        }
        for r in 0..height as usize {
            let dst_row_idx = (height as usize - 1 - r) * 8;
            for c in 0..width as usize {
                let actual = unsafe { dst[dst_row_idx + c].assume_init() };
                assert_eq!(actual, (r * 10 + c + 1) as u8);
            }
        }

        let mut src_fb = zeroed_ybf();
        let mut dst_fb = zeroed_ybf();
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

    #[test]
    #[should_panic]
    fn ybf_handle_rejects_null_ptr() {
        let _ = unsafe { env::YbfHandle::new(::core::ptr::null()) };
    }

    #[test]
    #[should_panic]
    fn ybf_handle_rejects_oob_row() {
        let mut buf = [0u8; 16];
        let mut cfg = zeroed_ybf();
        cfg.c2rust_unnamed.c2rust_unnamed.y_width = 4;
        cfg.c2rust_unnamed_0.c2rust_unnamed.y_height = 4;
        cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = 4;
        cfg.c2rust_unnamed_4.c2rust_unnamed.y_buffer = buf.as_mut_ptr();
        let mut h = unsafe { env::YbfHandle::new(&raw const cfg) };
        h.run_plane_op(env::PlaneOp::ExtendLr {
            plane: 0,
            row: 4,
            width: 4,
            left: 0,
            right: 0,
        });
    }

    #[test]
    #[should_panic]
    fn ybf_handle_rejects_same_row_copy() {
        let mut buf = [0u8; 16];
        let mut cfg = zeroed_ybf();
        cfg.c2rust_unnamed.c2rust_unnamed.y_width = 4;
        cfg.c2rust_unnamed_0.c2rust_unnamed.y_height = 4;
        cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = 4;
        cfg.c2rust_unnamed_4.c2rust_unnamed.y_buffer = buf.as_mut_ptr();
        let mut h = unsafe { env::YbfHandle::new(&raw const cfg) };
        h.run_plane_op(env::PlaneOp::CopyExtendedRow {
            plane: 0,
            src_row: 0,
            dst_row: 0,
            left: 0,
            linesize: 4,
        });
    }

    #[test]
    #[should_panic]
    fn ybf_handle_rejects_zero_stride_overlap() {
        let mut buf = [0u8; 16];
        let mut cfg = zeroed_ybf();
        cfg.c2rust_unnamed.c2rust_unnamed.y_width = 4;
        cfg.c2rust_unnamed_0.c2rust_unnamed.y_height = 4;
        cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = 0;
        cfg.c2rust_unnamed_4.c2rust_unnamed.y_buffer = buf.as_mut_ptr();
        let mut h = unsafe { env::YbfHandle::new(&raw const cfg) };
        h.run_plane_op(env::PlaneOp::CopyExtendedRow {
            plane: 0,
            src_row: 0,
            dst_row: 1,
            left: 0,
            linesize: 4,
        });
    }

    #[test]
    #[should_panic]
    fn ybf_handle_rejects_extend_linesize_overflow() {
        let mut buf = [0u8; 16];
        let mut cfg = zeroed_ybf();
        cfg.c2rust_unnamed.c2rust_unnamed.y_width = 4;
        cfg.c2rust_unnamed_0.c2rust_unnamed.y_height = 4;
        cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = 4;
        cfg.c2rust_unnamed_4.c2rust_unnamed.y_buffer = buf.as_mut_ptr();
        let mut h = unsafe { env::YbfHandle::new(&raw const cfg) };
        h.run_plane_op(env::PlaneOp::ExtendLr {
            plane: 0,
            row: 0,
            width: i32::MAX,
            left: 1,
            right: 1,
        });
    }

    #[test]
    #[should_panic]
    fn ybf_handle_rejects_overlapping_copy_rect_row_same_buf() {
        // Probe A6 (8-bit): overlapping CopyRectRow across two handles on the same buffer must panic.
        let mut buf = [0u8; 32];
        let mut cfg = zeroed_ybf();
        cfg.c2rust_unnamed.c2rust_unnamed.y_width = 8;
        cfg.c2rust_unnamed_0.c2rust_unnamed.y_height = 4;
        cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = 8;
        cfg.c2rust_unnamed_4.c2rust_unnamed.y_buffer = buf.as_mut_ptr();
        let src = unsafe { env::YbfHandle::new(&raw const cfg) };
        let mut dst = unsafe { env::YbfHandle::new(&raw const cfg) };
        dst.run_plane_op(env::PlaneOp::CopyRectRow {
            src: &src,
            plane: 0,
            src_row: 0,
            src_col: 0,
            dst_row: 0,
            dst_col: 2,
            width: 4,
        });
    }

    #[test]
    #[should_panic]
    fn ybf_handle_rejects_overlapping_copy_rect_row_hbd() {
        // Probe A6 (HBD): overlapping CopyRectRow across two handles on the same HBD buffer must panic.
        let mut fb = zeroed_ybf();
        unsafe {
            assert_eq!(
                aom_alloc_frame_buffer(&raw mut fb, 16, 16, 1, 1, 1, 32, 32, false, 0),
                0
            );
        }
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let src = unsafe { env::YbfHandle::new(&raw const fb) };
            let mut dst = unsafe { env::YbfHandle::new(&raw const fb) };
            dst.run_plane_op(env::PlaneOp::CopyRectRow {
                src: &src,
                plane: 0,
                src_row: 0,
                src_col: 1,
                dst_row: 0,
                dst_col: 3,
                width: 4,
            });
        }));
        unsafe {
            assert_eq!(aom_free_frame_buffer(&raw mut fb), 0);
        }
        if let Err(err) = res {
            std::panic::resume_unwind(err);
        }
    }
}
