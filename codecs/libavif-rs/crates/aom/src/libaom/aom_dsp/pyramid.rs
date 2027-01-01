/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/pyramid.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use ::core::ptr::{null, null_mut};

use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::platform::{pthread_mutexattr_t, sync_op, SyncOp};
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::aom_ports::bitops::get_msb;
    use crate::av1::common::resize::should_resize_by_half;
    use crate::platform::c_assert;
    use crate::types::{ImagePyramid, PyramidLayer, PYRAMID_ALIGNMENT, PYRAMID_PADDING};

    pub(super) const MAX_PYRAMID_LEVELS: usize = 32;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct LevelSpec {
        pub width: i32,
        pub height: i32,
        pub stride: i32,
        pub offset: usize,
    }

    #[derive(Clone, Copy, Debug)]
    pub(super) struct PyramidLayout {
        pub n_levels: i32,
        pub first_allocated_level: i32,
        pub buffer_size: usize,
        pub levels: [LevelSpec; MAX_PYRAMID_LEVELS],
    }

    #[derive(Clone, Copy)]
    pub(super) struct HbdLayer0Span {
        pub src_len: usize,
        pub dst_back: usize,
        pub dst_len: usize,
        pub w: usize,
        pub h: usize,
        pub dst_stride: usize,
        pub src_stride: usize,
    }

    pub(super) struct ResizeLevelSpec {
        pub input_w: i32,
        pub input_h: i32,
        pub use_half: bool,
        pub dst_back: usize,
        pub dst_len: usize,
    }

    #[inline]
    pub(super) fn calc_n_levels(width: i32, height: i32) -> i32 {
        let min_dim = if width < height { width } else { height };
        let msb = get_msb(min_dim as u32);
        if msb - 3 > 1 {
            msb - 3
        } else {
            1
        }
    }

    pub(super) fn compute_pyramid_layout(
        width: i32,
        height: i32,
        image_is_16bit: bool,
    ) -> PyramidLayout {
        let n_levels = calc_n_levels(width, height);
        let first_allocated_level = if image_is_16bit { 0 } else { 1 };
        let first_px_offset =
            ((PYRAMID_PADDING + PYRAMID_ALIGNMENT - 1) & !(PYRAMID_ALIGNMENT - 1)) as usize;
        let extra_bytes = first_px_offset.wrapping_sub(PYRAMID_PADDING as usize);
        let mut buffer_size = extra_bytes;
        let mut levels = [LevelSpec {
            width: 0,
            height: 0,
            stride: 0,
            offset: 0,
        }; MAX_PYRAMID_LEVELS];

        let mut level = first_allocated_level;
        while level < n_levels {
            let level_width = width >> level;
            let level_height = height >> level;
            let padded_width = level_width + 2 * PYRAMID_PADDING;
            let padded_height = level_height + 2 * PYRAMID_PADDING;
            let level_stride = (padded_width + PYRAMID_ALIGNMENT - 1) & !(PYRAMID_ALIGNMENT - 1);
            let level_alloc_start = buffer_size;
            let level_start = level_alloc_start
                .wrapping_add((PYRAMID_PADDING * level_stride) as usize)
                .wrapping_add(PYRAMID_PADDING as usize);
            buffer_size = buffer_size.wrapping_add((level_stride * padded_height) as usize);
            levels[level as usize] = LevelSpec {
                width: level_width,
                height: level_height,
                stride: level_stride,
                offset: level_start,
            };
            level += 1;
        }

        PyramidLayout {
            n_levels,
            first_allocated_level,
            buffer_size,
            levels,
        }
    }

    pub(super) fn init_pyramid_layers(
        layers: &mut [PyramidLayer],
        buffer_alloc: *mut u8,
        layout: &PyramidLayout,
    ) {
        for level in layout.first_allocated_level as usize..layout.n_levels as usize {
            let spec = layout.levels[level];
            layers[level] = PyramidLayer {
                buffer: buffer_alloc.wrapping_add(spec.offset),
                width: spec.width,
                height: spec.height,
                stride: spec.stride,
            };
        }
    }

    pub(super) fn get_pyramid_alloc_size(width: i32, height: i32, image_is_16bit: bool) -> usize {
        let layout = compute_pyramid_layout(width, height, image_is_16bit);
        let mut alloc_size = ::core::mem::size_of::<ImagePyramid>();
        alloc_size = alloc_size.wrapping_add(
            (layout.n_levels as usize).wrapping_mul(::core::mem::size_of::<PyramidLayer>()),
        );
        alloc_size.wrapping_add(layout.buffer_size)
    }

    #[inline]
    pub(super) fn assert_pyr_nonnull(is_null: bool, line: u32, func: &::core::ffi::CStr) {
        c_assert!(
            !is_null,
            c"pyr",
            c"upstream/aom/aom_dsp/pyramid.c",
            line,
            func
        );
    }

    #[inline]
    pub(super) fn assert_filled_postcondition(result: i32, filled_levels: i32, n_levels: i32) {
        c_assert!(
            !(result >= 0) || filled_levels >= n_levels,
            c"IMPLIES(result >= 0, pyr->filled_levels >= n_levels)",
            c"upstream/aom/aom_dsp/pyramid.c",
            405,
            c"aom_compute_pyramid"
        );
    }

    #[inline]
    pub(super) fn validate_fill_dims(
        n_levels: i32,
        max_levels: i32,
        frame_width: i32,
        frame_height: i32,
    ) {
        c_assert!(
            n_levels <= max_levels,
            c"n_levels <= frame_pyr->max_levels",
            c"upstream/aom/aom_dsp/pyramid.c",
            262,
            c"fill_pyramid"
        );
        c_assert!(
            (frame_width >> n_levels) >= 0,
            c"(frame_width >> n_levels) >= 0",
            c"upstream/aom/aom_dsp/pyramid.c",
            271,
            c"fill_pyramid"
        );
        c_assert!(
            (frame_height >> n_levels) >= 0,
            c"(frame_height >> n_levels) >= 0",
            c"upstream/aom/aom_dsp/pyramid.c",
            272,
            c"fill_pyramid"
        );
    }

    #[inline]
    pub(super) fn hbd_layer0_span(
        first_layer: PyramidLayer,
        frame_width: i32,
        frame_height: i32,
        frame_stride: i32,
    ) -> HbdLayer0Span {
        // The original asserts equal sizes, but the frame is smaller than its layer if it reuses the
        // buffer of a larger one (`av1_lookahead_push` after a change to a smaller size).
        assert!(
            frame_width <= first_layer.width && frame_height <= first_layer.height,
            "frame is larger than layer 0 of its pyramid"
        );
        let pad = PYRAMID_PADDING as usize;
        let dst_stride = first_layer.stride as usize;
        let src_stride = frame_stride as usize;
        let (w, h) = (frame_width as usize, frame_height as usize);
        let src_len = if h > 0 && w > 0 {
            (h - 1) * src_stride + w
        } else {
            0
        };
        HbdLayer0Span {
            src_len,
            dst_back: pad * dst_stride + pad,
            dst_len: (h + 2 * pad) * dst_stride,
            w,
            h,
            dst_stride,
            src_stride,
        }
    }

    #[inline]
    pub(super) fn level_resize_spec(this_layer: PyramidLayer) -> ResizeLevelSpec {
        let input_w = this_layer.width << 1;
        let input_h = this_layer.height << 1;
        let use_half = should_resize_by_half(input_h, input_w, this_layer.height, this_layer.width);
        if use_half {
            c_assert!(
                input_h % 2 == 0 && input_w % 2 == 0,
                c"input_layer_height % 2 == 0 && input_layer_width % 2 == 0 && \"Input width or height cannot be odd.\"",
                c"upstream/aom/aom_dsp/pyramid.c",
                346,
                c"fill_pyramid"
            );
        }
        let pad = PYRAMID_PADDING as usize;
        let stride_u = this_layer.stride as usize;
        ResizeLevelSpec {
            input_w,
            input_h,
            use_half,
            dst_back: pad * stride_u + pad,
            dst_len: (this_layer.height as usize + 2 * pad) * stride_u,
        }
    }

    pub(super) fn fill_border(
        buf: &mut [MaybeUninit<u8>],
        width: usize,
        height: usize,
        stride: usize,
    ) {
        let pad = PYRAMID_PADDING as usize;
        let padded_width = width + 2 * pad;

        for row in 0..height {
            let row_start = (row + pad) * stride;
            let left_pixel = buf[row_start + pad];
            buf[row_start..row_start + pad].fill(left_pixel);
            let right_pixel = buf[row_start + pad + width - 1];
            buf[row_start + pad + width..row_start + padded_width].fill(right_pixel);
        }

        let (top_rows, body_and_bottom) = buf.split_at_mut(pad * stride);
        let first_row = &body_and_bottom[..padded_width];
        for row in 0..pad {
            let dst_start = row * stride;
            top_rows[dst_start..dst_start + padded_width].copy_from_slice(first_row);
        }

        let (body_rows, bottom_rows) = body_and_bottom.split_at_mut(height * stride);
        let last_row_start = (height - 1) * stride;
        let last_row = &body_rows[last_row_start..last_row_start + padded_width];
        for row in 0..pad {
            let dst_start = row * stride;
            bottom_rows[dst_start..dst_start + padded_width].copy_from_slice(last_row);
        }
    }

    pub(super) fn downshift_hbd_plane(
        src: &[u16],
        src_stride: usize,
        dst: &mut [MaybeUninit<u8>],
        dst_stride: usize,
        width: usize,
        height: usize,
        shift: i32,
    ) {
        let pad = PYRAMID_PADDING as usize;
        for y in 0..height {
            let src_row = &src[y * src_stride..y * src_stride + width];
            let dst_start = (y + pad) * dst_stride + pad;
            let dst_row = &mut dst[dst_start..dst_start + width];
            for x in 0..width {
                dst_row[x].write(((src_row[x] as i32) >> shift) as u8);
            }
        }
        fill_border(dst, width, height, dst_stride);
    }

    #[inline]
    pub(super) fn downshift_hbd_layer0(
        sp: HbdLayer0Span,
        src: &[u16],
        dst: &mut [MaybeUninit<u8>],
        shift: i32,
    ) {
        downshift_hbd_plane(src, sp.src_stride, dst, sp.dst_stride, sp.w, sp.h, shift);
    }

    #[inline]
    pub(super) fn fill_layer_border(t: PyramidLayer, dst: &mut [MaybeUninit<u8>]) {
        fill_border(dst, t.width as usize, t.height as usize, t.stride as usize);
    }

    #[inline]
    pub(super) fn resize_fn(
        use_half: bool,
    ) -> unsafe extern "C-unwind" fn(*const u8, i32, i32, i32, *mut u8, i32, i32, i32) -> bool {
        if use_half {
            crate::av1::common::resize::av1_resize_plane_to_half
        } else {
            crate::av1::common::resize::av1_resize_plane
        }
    }

    pub(super) enum AllocStep {
        AllocPyr,
        AllocLayers(usize),
        AllocBuf(usize),
        InitLayers(*mut PyramidLayer, usize, *mut u8),
        Finish(*mut ImagePyramid, *mut PyramidLayer, i32, *mut u8),
        Free(*mut ::core::ffi::c_void),
    }

    pub(super) fn alloc_pyramid_flow(
        w: i32,
        h: i32,
        is_16bit: bool,
        mut step: impl FnMut(AllocStep, &PyramidLayout) -> *mut ::core::ffi::c_void,
    ) -> *mut ImagePyramid {
        let l = compute_pyramid_layout(w, h, is_16bit);
        let pyr = step(AllocStep::AllocPyr, &l).cast::<ImagePyramid>();
        if pyr.is_null() {
            return ::core::ptr::null_mut();
        }
        let layers = step(AllocStep::AllocLayers(l.n_levels as usize), &l).cast::<PyramidLayer>();
        if layers.is_null() {
            step(AllocStep::Free(pyr.cast()), &l);
            return ::core::ptr::null_mut();
        }
        let buf = step(AllocStep::AllocBuf(l.buffer_size), &l).cast::<u8>();
        if buf.is_null() {
            step(AllocStep::Free(layers.cast()), &l);
            step(AllocStep::Free(pyr.cast()), &l);
            return ::core::ptr::null_mut();
        }
        step(AllocStep::InitLayers(layers, l.n_levels as usize, buf), &l);
        step(AllocStep::Finish(pyr, layers, l.n_levels, buf), &l);
        pyr
    }

    #[derive(Clone, Copy)]
    pub(super) struct ComputeInfo {
        pub filled: i32,
        pub max_levels: i32,
        pub fw: i32,
        pub fh: i32,
        pub fs: i32,
        pub is_hbd: bool,
        pub y_buf: *mut u8,
        pub layer0: PyramidLayer,
    }

    pub(super) enum ComputeOp {
        FillHbd0(HbdLayer0Span, i32),
        WriteLayer0(PyramidLayer),
        ResizeAndBorder(usize),
        SetFilled(i32),
        Unlock(i32, i32),
    }

    #[inline]
    pub(super) fn make_compute_info(
        filled: i32,
        max_levels: i32,
        fw: i32,
        fh: i32,
        fs: i32,
        flags: i32,
        y_buf: *mut u8,
        layer0: PyramidLayer,
    ) -> ComputeInfo {
        ComputeInfo {
            filled,
            max_levels,
            fw,
            fh,
            fs,
            is_hbd: flags & crate::types::YV12_FLAG_HIGHBITDEPTH != 0,
            y_buf,
            layer0,
        }
    }

    pub(super) fn compute_pyramid_flow(
        pyr_null: bool,
        bd: i32,
        nl_in: i32,
        mut read_info: impl FnMut() -> ComputeInfo,
        mut exec: impl FnMut(ComputeOp) -> bool,
    ) -> i32 {
        assert_pyr_nonnull(pyr_null, 385, c"aom_compute_pyramid");
        let info = read_info();
        let nl = nl_in.min(info.max_levels);
        let res = if info.filled < nl {
            validate_fill_dims(nl, info.max_levels, info.fw, info.fh);
            let mut filled = info.filled;
            if filled == 0 {
                if info.is_hbd {
                    let sp = hbd_layer0_span(info.layer0, info.fw, info.fh, info.fs);
                    exec(ComputeOp::FillHbd0(sp, bd - 8));
                } else {
                    exec(ComputeOp::WriteLayer0(PyramidLayer {
                        buffer: info.y_buf,
                        width: info.fw,
                        height: info.fh,
                        stride: info.fs,
                    }));
                }
                filled = 1;
            }
            let mut ok = true;
            for lv in filled as usize..nl as usize {
                if !exec(ComputeOp::ResizeAndBorder(lv)) {
                    ok = false;
                    break;
                }
            }
            exec(ComputeOp::SetFilled(nl));
            if ok {
                nl
            } else {
                -1
            }
        } else {
            nl
        };
        let filled_after = if info.filled < nl { nl } else { info.filled };
        assert_filled_postcondition(res, filled_after, nl);
        exec(ComputeOp::Unlock(res, nl));
        res
    }

    #[inline]
    pub(super) fn is_pyramid_valid_flow(
        pyr_null: bool,
        nl: i32,
        read_filled: impl FnOnce() -> i32,
    ) -> bool {
        assert_pyr_nonnull(pyr_null, 425, c"aom_is_pyramid_valid");
        read_filled() >= nl
    }
}

pub extern "C-unwind" fn aom_get_pyramid_alloc_size(
    width: i32,
    height: i32,
    image_is_16bit: bool,
) -> usize {
    core::get_pyramid_alloc_size(width, height, image_is_16bit)
}

// SAFETY: caller guarantees `width > 0` and `height > 0` (matching upstream
// `get_msb` precondition). Returned pyramid must be freed with
// `aom_free_pyramid`.
pub unsafe extern "C-unwind" fn aom_alloc_pyramid(
    w: i32,
    h: i32,
    is_16bit: bool,
) -> *mut ImagePyramid {
    use core::AllocStep as S;
    core::alloc_pyramid_flow(w, h, is_16bit, |st, l| match st {
        S::AllocPyr => aom_calloc(1, ::core::mem::size_of::<ImagePyramid>()),
        S::AllocLayers(n) => aom_calloc(n, ::core::mem::size_of::<PyramidLayer>()),
        S::AllocBuf(sz) => {
            let buf = aom_memalign(PYRAMID_ALIGNMENT as usize, sz);
            // Fresh memory is often zero already, which would hide a missing `write_bytes` below.
            #[cfg(test)]
            if !buf.is_null() {
                buf.cast::<u8>().write_bytes(0xa5, sz);
            }
            buf
        }
        S::InitLayers(lp, n, b) => {
            core::init_pyramid_layers(::core::slice::from_raw_parts_mut(lp, n), b, l);
            null_mut()
        }
        S::Finish(p, lp, nl, b) => {
            // Global motion can read a reference with the larger size of the source and then
            // reaches bytes between the rows that are never filled. The original leaves them
            // uninitialized.
            b.write_bytes(0, l.buffer_size);
            (
                (*p).layers,
                (*p).max_levels,
                (*p).filled_levels,
                (*p).buffer_alloc,
                (*p).buffer_size,
            ) = (lp, nl, 0, b, l.buffer_size);
            sync_op(SyncOp::MutexInit(
                &raw mut (*p).mutex,
                null::<pthread_mutexattr_t>(),
            ));
            null_mut()
        }
        S::Free(p) => {
            aom_free(p);
            null_mut()
        }
    })
}

// SAFETY: caller guarantees `pyr` points to an allocated `ImagePyramid` and
// `frame` points to a valid `YV12_BUFFER_CONFIG` matching `pyr`'s dimensions.
// Accesses `layers` strictly via raw pointers so concurrent readers on
// `layers[0..filled_levels]` never alias.
pub unsafe extern "C-unwind" fn aom_compute_pyramid(
    f: *const YV12_BUFFER_CONFIG,
    bd: i32,
    nl: i32,
    pyr: *mut ImagePyramid,
) -> i32 {
    use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};
    use core::ComputeOp as Op;
    let init = || {
        sync_op(SyncOp::MutexLock(&raw mut (*pyr).mutex));
        core::make_compute_info(
            (*pyr).filled_levels,
            (*pyr).max_levels,
            (*f).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
            (*f).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
            (*f).c2rust_unnamed_3.c2rust_unnamed.y_stride,
            (*f).flags,
            (*f).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
            *(*pyr).layers,
        )
    };
    core::compute_pyramid_flow(pyr.is_null(), bd, nl, init, |op| match op {
        Op::FillHbd0(sp, sh) => {
            let (l0, s16) = (
                *(*pyr).layers,
                ::core::ptr::with_exposed_provenance::<u16>(
                    (*f).c2rust_unnamed_4.c2rust_unnamed.y_buffer.addr() << 1,
                ),
            );
            core::downshift_hbd_layer0(
                sp,
                sl(s16, sp.src_len),
                slm(l0.buffer.sub(sp.dst_back).cast(), sp.dst_len),
                sh,
            );
            true
        }
        Op::WriteLayer0(l0) => {
            (*pyr).layers.write(l0);
            true
        }
        Op::ResizeAndBorder(lv) => {
            let (p, t) = (*(*pyr).layers.add(lv - 1), *(*pyr).layers.add(lv));
            let rs = core::level_resize_spec(t);
            let ok = core::resize_fn(rs.use_half)(
                p.buffer, rs.input_h, rs.input_w, p.stride, t.buffer, t.height, t.width, t.stride,
            );
            if ok {
                core::fill_layer_border(t, slm(t.buffer.sub(rs.dst_back).cast(), rs.dst_len));
            }
            ok
        }
        Op::SetFilled(v) => {
            (*pyr).filled_levels = v;
            true
        }
        Op::Unlock(_, _) => {
            sync_op(SyncOp::MutexUnlock(&raw mut (*pyr).mutex));
            true
        }
    })
}

// SAFETY: caller guarantees `pyr` points to an allocated `ImagePyramid`.
pub unsafe extern "C-unwind" fn aom_is_pyramid_valid(pyr: *mut ImagePyramid, nl: i32) -> bool {
    core::is_pyramid_valid_flow(pyr.is_null(), nl, || {
        sync_op(SyncOp::MutexLock(&raw mut (*pyr).mutex));
        let f = (*pyr).filled_levels;
        sync_op(SyncOp::MutexUnlock(&raw mut (*pyr).mutex));
        f
    })
}

// SAFETY: caller guarantees `pyr` is either null or points to an allocated
// `ImagePyramid`.
pub unsafe extern "C-unwind" fn aom_invalidate_pyramid(pyr: *mut ImagePyramid) {
    if !pyr.is_null() {
        sync_op(SyncOp::MutexLock(&raw mut (*pyr).mutex));
        (*pyr).filled_levels = 0;
        sync_op(SyncOp::MutexUnlock(&raw mut (*pyr).mutex));
    }
}

// SAFETY: caller guarantees `pyr` is either null or points to an exclusively
// owned `ImagePyramid` allocated by `aom_alloc_pyramid` with no concurrent users.
pub unsafe extern "C-unwind" fn aom_free_pyramid(pyr: *mut ImagePyramid) {
    if !pyr.is_null() {
        sync_op(SyncOp::MutexDestroy(&raw mut (*pyr).mutex));
        aom_free((*pyr).buffer_alloc.cast());
        aom_free((*pyr).layers.cast());
        aom_free(pyr.cast());
    }
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn pyramid_layout_and_border_fill_miri_clean() {
        let size8 = aom_get_pyramid_alloc_size(64, 64, false);
        let size16 = aom_get_pyramid_alloc_size(64, 64, true);
        assert!(size16 > size8);

        let w = 16usize;
        let h = 12usize;
        let pad = PYRAMID_PADDING as usize;
        let stride =
            ((w + 2 * pad) + PYRAMID_ALIGNMENT as usize - 1) & !(PYRAMID_ALIGNMENT as usize - 1);
        let mut buf = vec![MaybeUninit::<u8>::uninit(); (h + 2 * pad) * stride];
        let mut src16 = vec![0u16; h * w];
        for y in 0..h {
            for x in 0..w {
                src16[y * w + x] = (((y * 16 + x) & 0xff) as u16) << 2;
            }
        }
        core::downshift_hbd_plane(&src16, w, &mut buf, stride, w, h, 2);

        unsafe {
            let tl = buf[pad * stride + pad].assume_init();
            assert_eq!(tl, 0);
            assert_eq!(buf[0].assume_init(), tl);
            let br = buf[(pad + h - 1) * stride + pad + w - 1].assume_init();
            assert_eq!(br, ((h - 1) * 16 + (w - 1)) as u8);
            assert_eq!(
                buf[(2 * pad + h - 1) * stride + 2 * pad + w - 1].assume_init(),
                br
            );
        }
    }

    /// Global motion may read samples between the rows, which nothing else fills.
    #[test]
    fn a_new_pyramid_is_zeroed() {
        for is_16bit in [false, true] {
            // SAFETY: the pyramid owns `buffer_size` bytes at `buffer_alloc` until it is freed.
            unsafe {
                let pyr = aom_alloc_pyramid(75, 52, is_16bit);
                assert!(!pyr.is_null());
                let size = (*pyr).buffer_size;
                assert_eq!(
                    size,
                    core::compute_pyramid_layout(75, 52, is_16bit).buffer_size
                );
                let memory = ::core::slice::from_raw_parts((*pyr).buffer_alloc, size);
                assert!(memory.iter().all(|&byte| byte == 0));
                aom_free_pyramid(pyr);
            }
        }
    }

    #[test]
    fn alloc_invalidate_and_free_pyramid() {
        unsafe {
            let pyr = aom_alloc_pyramid(64, 64, false);
            assert!(!pyr.is_null());
            assert!(!aom_is_pyramid_valid(pyr, 1));
            aom_invalidate_pyramid(pyr);
            assert!(!aom_is_pyramid_valid(pyr, 1));
            aom_free_pyramid(pyr);
            aom_free_pyramid(null_mut());
        }
    }

    #[test]
    fn concurrent_reader_on_filled_layer_while_filler_computes_deeper_level() {
        const W: i32 = 64;
        const H: i32 = 64;
        const BORDER: i32 = 32;
        const STRIDE: i32 = W + 2 * BORDER;

        let mut frame_buf = vec![0u8; ((H + 2 * BORDER) * STRIDE) as usize];
        for y in 0..H + 2 * BORDER {
            for x in 0..STRIDE {
                frame_buf[(y * STRIDE + x) as usize] = ((x * 5 + y * 9) & 0xff) as u8;
            }
        }
        let mut frame: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        frame.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = W;
        frame.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = H;
        frame.c2rust_unnamed_3.c2rust_unnamed.y_stride = STRIDE;
        frame.c2rust_unnamed_4.c2rust_unnamed.y_buffer = unsafe {
            frame_buf
                .as_mut_ptr()
                .add((BORDER * STRIDE + BORDER) as usize)
        };

        unsafe {
            let pyr = aom_alloc_pyramid(W, H, false);
            assert!(!pyr.is_null());
            assert_eq!(aom_compute_pyramid(&raw const frame, 8, 1, pyr), 1);

            let pyr_addr = pyr.expose_provenance();
            let frame_addr = (&raw const frame).expose_provenance();
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
            let b_reader = std::sync::Arc::clone(&barrier);

            let reader = std::thread::spawn(move || {
                let p: *const ImagePyramid = ::core::ptr::with_exposed_provenance(pyr_addr);
                b_reader.wait();
                let mut acc = 0u64;
                for _ in 0..32 {
                    let layer0 = *(*p).layers;
                    assert_eq!(layer0.width, W);
                    assert_eq!(layer0.height, H);
                    acc += *layer0.buffer as u64;
                    acc += *layer0.buffer.add((layer0.stride + 1) as usize) as u64;
                    std::thread::yield_now();
                }
                acc
            });

            barrier.wait();
            let filled =
                aom_compute_pyramid(::core::ptr::with_exposed_provenance(frame_addr), 8, 3, pyr);
            assert_eq!(filled, 3);
            let sum = reader.join().unwrap();
            assert!(sum > 0);
            assert!(aom_is_pyramid_valid(pyr, 3));
            aom_free_pyramid(pyr);
        }
    }
}
