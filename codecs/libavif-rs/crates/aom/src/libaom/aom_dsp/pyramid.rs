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

use ::core::mem::MaybeUninit;

use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::av1::common::resize::{
    av1_resize_plane, av1_resize_plane_to_half, should_resize_by_half,
};
use crate::platform::{c_assert, pthread_mutexattr_t};
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::aom_ports::bitops::get_msb;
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

    pub(super) fn get_pyramid_alloc_size(width: i32, height: i32, image_is_16bit: bool) -> usize {
        let layout = compute_pyramid_layout(width, height, image_is_16bit);
        let mut alloc_size = ::core::mem::size_of::<ImagePyramid>();
        alloc_size = alloc_size.wrapping_add(
            (layout.n_levels as usize).wrapping_mul(::core::mem::size_of::<PyramidLayer>()),
        );
        alloc_size.wrapping_add(layout.buffer_size)
    }

    /// Replicates edge pixels into the `PYRAMID_PADDING` border surrounding a
    /// `width x height` image stored at offset `(PYRAMID_PADDING, PYRAMID_PADDING)`
    /// inside `buf` (with row stride `stride`).
    ///
    /// Operates on `&mut [MaybeUninit<u8>]` so uninitialized alignment-padding
    /// columns beyond `width + 2 * PYRAMID_PADDING` are never read or assumed
    /// initialized.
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

    /// Downshifts a high-bit-depth `u16` plane into an 8-bit padded pyramid
    /// buffer and fills its border.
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
    width: i32,
    height: i32,
    image_is_16bit: bool,
) -> *mut ImagePyramid {
    let layout = core::compute_pyramid_layout(width, height, image_is_16bit);
    let pyr = aom_calloc(1, ::core::mem::size_of::<ImagePyramid>()) as *mut ImagePyramid;
    if pyr.is_null() {
        return ::core::ptr::null_mut();
    }
    let layers = aom_calloc(
        layout.n_levels as usize,
        ::core::mem::size_of::<PyramidLayer>(),
    ) as *mut PyramidLayer;
    if layers.is_null() {
        aom_free(pyr.cast());
        return ::core::ptr::null_mut();
    }
    (*pyr).layers = layers;
    (*pyr).max_levels = layout.n_levels;
    (*pyr).filled_levels = 0;

    let buffer_alloc = aom_memalign(PYRAMID_ALIGNMENT as usize, layout.buffer_size) as *mut u8;
    if buffer_alloc.is_null() {
        aom_free(layers.cast());
        aom_free(pyr.cast());
        return ::core::ptr::null_mut();
    }
    (*pyr).buffer_alloc = buffer_alloc;

    let layers_slice = ::core::slice::from_raw_parts_mut(layers, layout.n_levels as usize);
    for level in layout.first_allocated_level as usize..layout.n_levels as usize {
        let spec = layout.levels[level];
        layers_slice[level] = PyramidLayer {
            buffer: buffer_alloc.add(spec.offset),
            width: spec.width,
            height: spec.height,
            stride: spec.stride,
        };
    }

    crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
        &raw mut (*pyr).mutex,
        ::core::ptr::null::<pthread_mutexattr_t>(),
    ));
    pyr
}

// SAFETY: caller holds `(*frame_pyr).mutex`, guarantees `frame` points to a
// valid `YV12_BUFFER_CONFIG`, `frame_pyr` points to an allocated `ImagePyramid`,
// and `0 < n_levels <= (*frame_pyr).max_levels`.
//
// Concurrency contract (`pyramid.h`): sibling worker threads may concurrently
// read already-filled `layers[0..filled_levels]` and their buffers without
// locking `(*frame_pyr).mutex`. Therefore this function accesses `layers`
// strictly via raw pointers and only mutates `layers[0]` when
// `filled_levels == 0` (before any reader can observe it) and only mutates the
// buffers of unfilled layers `already_filled_levels..n_levels`.
#[inline]
unsafe fn fill_pyramid_locked(
    frame: *const YV12_BUFFER_CONFIG,
    bit_depth: i32,
    n_levels: i32,
    frame_pyr: *mut ImagePyramid,
) -> i32 {
    let mut already_filled_levels = (*frame_pyr).filled_levels;
    c_assert!(
        n_levels <= (*frame_pyr).max_levels,
        c"n_levels <= frame_pyr->max_levels",
        c"upstream/aom/aom_dsp/pyramid.c",
        262,
        c"fill_pyramid"
    );
    if already_filled_levels >= n_levels {
        return n_levels;
    }

    let frame_width = (*frame).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let frame_height = (*frame).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let frame_stride = (*frame).c2rust_unnamed_3.c2rust_unnamed.y_stride;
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

    let pad = PYRAMID_PADDING as usize;
    let layers_ptr = (*frame_pyr).layers;

    if already_filled_levels == 0 {
        let first_layer = layers_ptr;
        if (*frame).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
            c_assert!(
                (*first_layer).width == frame_width,
                c"first_layer->width == frame_width",
                c"upstream/aom/aom_dsp/pyramid.c",
                279,
                c"fill_pyramid"
            );
            c_assert!(
                (*first_layer).height == frame_height,
                c"first_layer->height == frame_height",
                c"upstream/aom/aom_dsp/pyramid.c",
                280,
                c"fill_pyramid"
            );
            let frame_buffer = ::core::ptr::with_exposed_provenance::<u16>(
                (*frame).c2rust_unnamed_4.c2rust_unnamed.y_buffer.addr() << 1,
            );
            let pyr_stride = (*first_layer).stride as usize;
            let w = frame_width as usize;
            let h = frame_height as usize;
            let src_len = if h > 0 && w > 0 {
                (h - 1) * (frame_stride as usize) + w
            } else {
                0
            };
            let src = ::core::slice::from_raw_parts(frame_buffer, src_len);
            let dst_base = (*first_layer).buffer.sub(pad * pyr_stride + pad);
            let dst = ::core::slice::from_raw_parts_mut(
                dst_base.cast::<MaybeUninit<u8>>(),
                (h + 2 * pad) * pyr_stride,
            );
            core::downshift_hbd_plane(
                src,
                frame_stride as usize,
                dst,
                pyr_stride,
                w,
                h,
                bit_depth - 8,
            );
        } else {
            (*first_layer).buffer = (*frame).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
            (*first_layer).width = frame_width;
            (*first_layer).height = frame_height;
            (*first_layer).stride = frame_stride;
        }
        already_filled_levels = 1;
    }

    for level in already_filled_levels as usize..n_levels as usize {
        // Read layer descriptors via raw pointers so already-filled layers
        // `[0..already_filled_levels]` are never retagged `&mut`.
        let prev_layer = *layers_ptr.add(level - 1);
        let this_layer = *layers_ptr.add(level);
        let prev_buffer = prev_layer.buffer;
        let prev_stride = prev_layer.stride;
        let this_buffer = this_layer.buffer;
        let this_width = this_layer.width;
        let this_height = this_layer.height;
        let this_stride = this_layer.stride;
        let input_layer_width = this_width << 1;
        let input_layer_height = this_height << 1;
        let mem_status = if should_resize_by_half(
            input_layer_height,
            input_layer_width,
            this_height,
            this_width,
        ) {
            c_assert!(
                input_layer_height % 2 == 0 && input_layer_width % 2 == 0,
                c"input_layer_height % 2 == 0 && input_layer_width % 2 == 0 && \"Input width or height cannot be odd.\"",
                c"upstream/aom/aom_dsp/pyramid.c",
                346,
                c"fill_pyramid"
            );
            av1_resize_plane_to_half(
                prev_buffer,
                input_layer_height,
                input_layer_width,
                prev_stride,
                this_buffer,
                this_height,
                this_width,
                this_stride,
            )
        } else {
            av1_resize_plane(
                prev_buffer,
                input_layer_height,
                input_layer_width,
                prev_stride,
                this_buffer,
                this_height,
                this_width,
                this_stride,
            )
        };
        if !mem_status {
            (*frame_pyr).filled_levels = n_levels;
            return -1;
        }
        let stride_u = this_stride as usize;
        let dst_base = this_buffer.sub(pad * stride_u + pad);
        let dst = ::core::slice::from_raw_parts_mut(
            dst_base.cast::<MaybeUninit<u8>>(),
            (this_height as usize + 2 * pad) * stride_u,
        );
        core::fill_border(dst, this_width as usize, this_height as usize, stride_u);
    }

    (*frame_pyr).filled_levels = n_levels;
    n_levels
}

// SAFETY: caller guarantees `pyr` points to an allocated `ImagePyramid` and
// `frame` points to a valid `YV12_BUFFER_CONFIG` matching `pyr`'s dimensions.
// Access to mutable pyramid fields is serialized by `(*pyr).mutex` without
// forming `&mut *pyr`.
pub unsafe extern "C-unwind" fn aom_compute_pyramid(
    frame: *const YV12_BUFFER_CONFIG,
    bit_depth: i32,
    mut n_levels: i32,
    pyr: *mut ImagePyramid,
) -> i32 {
    c_assert!(
        !pyr.is_null(),
        c"pyr",
        c"upstream/aom/aom_dsp/pyramid.c",
        385,
        c"aom_compute_pyramid"
    );
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(&raw mut (*pyr).mutex));
    let max_levels = (*pyr).max_levels;
    if n_levels > max_levels {
        n_levels = max_levels;
    }
    let mut result = n_levels;
    if (*pyr).filled_levels < n_levels {
        result = fill_pyramid_locked(frame, bit_depth, n_levels, pyr);
    }
    c_assert!(
        !(result >= 0) || (*pyr).filled_levels >= n_levels,
        c"IMPLIES(result >= 0, pyr->filled_levels >= n_levels)",
        c"upstream/aom/aom_dsp/pyramid.c",
        405,
        c"aom_compute_pyramid"
    );
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(&raw mut (*pyr).mutex));
    result
}

// SAFETY: caller guarantees `pyr` points to an allocated `ImagePyramid`.
pub unsafe extern "C-unwind" fn aom_is_pyramid_valid(
    pyr: *mut ImagePyramid,
    n_levels: i32,
) -> bool {
    c_assert!(
        !pyr.is_null(),
        c"pyr",
        c"upstream/aom/aom_dsp/pyramid.c",
        425,
        c"aom_is_pyramid_valid"
    );
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(&raw mut (*pyr).mutex));
    let result = (*pyr).filled_levels >= n_levels;
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(&raw mut (*pyr).mutex));
    result
}

// SAFETY: caller guarantees `pyr` is either null or points to an allocated
// `ImagePyramid`.
pub unsafe extern "C-unwind" fn aom_invalidate_pyramid(pyr: *mut ImagePyramid) {
    if !pyr.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(&raw mut (*pyr).mutex));
        (*pyr).filled_levels = 0;
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(&raw mut (*pyr).mutex));
    }
}

// SAFETY: caller guarantees `pyr` is either null or points to an exclusively
// owned `ImagePyramid` allocated by `aom_alloc_pyramid` with no concurrent users.
pub unsafe extern "C-unwind" fn aom_free_pyramid(pyr: *mut ImagePyramid) {
    if !pyr.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(&raw mut (*pyr).mutex));
        aom_free((*pyr).buffer_alloc.cast());
        aom_free((*pyr).layers.cast());
        aom_free(pyr.cast());
    }
}

#[cfg(test)]
mod tests {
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

        // Verify top-left corner, interior, and bottom-right border replication.
        // SAFETY: `downshift_hbd_plane` initialized all pixels in `[0..h+2*pad] x [0..w+2*pad]`.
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

    #[test]
    fn alloc_invalidate_and_free_pyramid() {
        // SAFETY: valid positive dimensions; freed before returning.
        unsafe {
            let pyr = aom_alloc_pyramid(64, 64, false);
            assert!(!pyr.is_null());
            assert!(!aom_is_pyramid_valid(pyr, 1));
            aom_invalidate_pyramid(pyr);
            assert!(!aom_is_pyramid_valid(pyr, 1));
            aom_free_pyramid(pyr);
            aom_free_pyramid(::core::ptr::null_mut());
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
        // SAFETY: all-zero `YV12_BUFFER_CONFIG` with initialized Y plane metadata.
        let mut frame: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        frame.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = W;
        frame.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = H;
        frame.c2rust_unnamed_3.c2rust_unnamed.y_stride = STRIDE;
        // SAFETY: `(BORDER, BORDER)` is strictly inside `frame_buf`.
        frame.c2rust_unnamed_4.c2rust_unnamed.y_buffer = unsafe {
            frame_buf
                .as_mut_ptr()
                .add((BORDER * STRIDE + BORDER) as usize)
        };

        // SAFETY: valid frame and pyramid pointers; thread A reads already-filled
        // layer 0 without locking while thread B fills deeper layers 1..3 under
        // `(*pyr).mutex` (per `pyramid.h` contract).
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
