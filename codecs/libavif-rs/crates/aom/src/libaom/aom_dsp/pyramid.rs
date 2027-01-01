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
use crate::av1::common::resize::{av1_resize_plane, av1_resize_plane_to_half};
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

    pub(super) fn run_fill_pyramid(
        mut filled: i32,
        max_l: i32,
        nl: i32,
        fw: i32,
        fh: i32,
        mut fill_level0: impl FnMut(),
        mut fill_level: impl FnMut(usize) -> bool,
        mut set_filled: impl FnMut(i32),
    ) -> i32 {
        validate_fill_dims(nl, max_l, fw, fh);
        if filled >= nl {
            return nl;
        }
        if filled == 0 {
            fill_level0();
            filled = 1;
        }
        for lv in filled as usize..nl as usize {
            if !fill_level(lv) {
                set_filled(nl);
                return -1;
            }
        }
        set_filled(nl);
        nl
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
    let l = core::compute_pyramid_layout(w, h, is_16bit);
    let pyr = aom_calloc(1, ::core::mem::size_of::<ImagePyramid>()).cast::<ImagePyramid>();
    if pyr.is_null() {
        return null_mut();
    }
    let layers = aom_calloc(l.n_levels as usize, ::core::mem::size_of::<PyramidLayer>())
        .cast::<PyramidLayer>();
    if layers.is_null() {
        aom_free(pyr.cast());
        return null_mut();
    }
    ((*pyr).layers, (*pyr).max_levels, (*pyr).filled_levels) = (layers, l.n_levels, 0);
    let buf = aom_memalign(PYRAMID_ALIGNMENT as usize, l.buffer_size).cast::<u8>();
    if buf.is_null() {
        (
            (*pyr).layers = null_mut(),
            aom_free(layers.cast()),
            aom_free(pyr.cast()),
        );
        return null_mut();
    }
    // Global motion can read a reference with the larger size of the source and then reaches bytes
    // between the rows that are never filled. The original leaves them uninitialized.
    buf.write_bytes(0, l.buffer_size);
    ((*pyr).buffer_alloc, (*pyr).buffer_size) = (buf, l.buffer_size);
    core::init_pyramid_layers(
        ::core::slice::from_raw_parts_mut(layers, l.n_levels as usize),
        buf,
        &l,
    );
    sync_op(SyncOp::MutexInit(
        &raw mut (*pyr).mutex,
        null::<pthread_mutexattr_t>(),
    ));
    pyr
}

// SAFETY: caller holds `(*fp).mutex`, guarantees `f` points to a valid
// `YV12_BUFFER_CONFIG`, `fp` points to an allocated `ImagePyramid`, and
// `0 < n_levels <= (*fp).max_levels`. Accesses `layers` strictly via raw
// pointers so concurrent readers on `layers[0..filled_levels]` never alias.
#[inline]
unsafe fn fill_pyramid_locked(
    f: *const YV12_BUFFER_CONFIG,
    bd: i32,
    nl: i32,
    fp: *mut ImagePyramid,
) -> i32 {
    use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};
    let (fw, fh, fs, lp) = (
        (*f).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*f).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        (*f).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*fp).layers,
    );
    core::run_fill_pyramid(
        (*fp).filled_levels,
        (*fp).max_levels,
        nl,
        fw,
        fh,
        || {
            let yb = (*f).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
            if (*f).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
                let (l0, s16) = (
                    *lp,
                    ::core::ptr::with_exposed_provenance::<u16>(yb.addr() << 1),
                );
                let sp = core::hbd_layer0_span(l0, fw, fh, fs);
                core::downshift_hbd_plane(
                    sl(s16, sp.src_len),
                    sp.src_stride,
                    slm(l0.buffer.sub(sp.dst_back).cast(), sp.dst_len),
                    sp.dst_stride,
                    sp.w,
                    sp.h,
                    bd - 8,
                );
            } else {
                lp.write(PyramidLayer {
                    buffer: yb,
                    width: fw,
                    height: fh,
                    stride: fs,
                });
            }
        },
        |lv| {
            let (p, t) = (*lp.add(lv - 1), *lp.add(lv));
            let rs = core::level_resize_spec(t);
            let rfn = if rs.use_half {
                av1_resize_plane_to_half
            } else {
                av1_resize_plane
            };
            let ok = rfn(
                p.buffer, rs.input_h, rs.input_w, p.stride, t.buffer, t.height, t.width, t.stride,
            );
            if ok {
                core::fill_border(
                    slm(t.buffer.sub(rs.dst_back).cast(), rs.dst_len),
                    t.width as usize,
                    t.height as usize,
                    t.stride as usize,
                );
            }
            ok
        },
        |v| (*fp).filled_levels = v,
    )
}

// SAFETY: caller guarantees `pyr` points to an allocated `ImagePyramid` and
// `frame` points to a valid `YV12_BUFFER_CONFIG` matching `pyr`'s dimensions.
pub unsafe extern "C-unwind" fn aom_compute_pyramid(
    frame: *const YV12_BUFFER_CONFIG,
    bd: i32,
    nl: i32,
    pyr: *mut ImagePyramid,
) -> i32 {
    core::assert_pyr_nonnull(pyr.is_null(), 385, c"aom_compute_pyramid");
    sync_op(SyncOp::MutexLock(&raw mut (*pyr).mutex));
    let nl = nl.min((*pyr).max_levels);
    let res = if (*pyr).filled_levels < nl {
        fill_pyramid_locked(frame, bd, nl, pyr)
    } else {
        nl
    };
    core::assert_filled_postcondition(res, (*pyr).filled_levels, nl);
    sync_op(SyncOp::MutexUnlock(&raw mut (*pyr).mutex));
    res
}

// SAFETY: caller guarantees `pyr` points to an allocated `ImagePyramid`.
pub unsafe extern "C-unwind" fn aom_is_pyramid_valid(pyr: *mut ImagePyramid, nl: i32) -> bool {
    core::assert_pyr_nonnull(pyr.is_null(), 425, c"aom_is_pyramid_valid");
    sync_op(SyncOp::MutexLock(&raw mut (*pyr).mutex));
    let ok = (*pyr).filled_levels >= nl;
    sync_op(SyncOp::MutexUnlock(&raw mut (*pyr).mutex));
    ok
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
        (
            aom_free((*pyr).buffer_alloc.cast()),
            aom_free((*pyr).layers.cast()),
            aom_free(pyr.cast()),
        );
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
