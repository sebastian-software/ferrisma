/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

//! Thin, documented `unsafe` pointer-to-slice boundary bridging the C-ABI
//! `Dav1dMCDSPContext` function pointers to the safe `#![forbid(unsafe_code)]`
//! scalar kernels in [`crate::mc`].
//!
//! Every pointer offset is computed in `isize` (supporting both positive and
//! negative strides as well as negative tap offsets), per-row slices never
//! borrow inter-row padding (preserving soundness under concurrent tile
//! reconstruction and uninitialized scratch padding), and write-only output
//! buffers are exposed exclusively as `&mut [MaybeUninit<T>]`.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::mem::MaybeUninit;

use crate::mc::{self, McPixel};
use crate::types::{DAV1D_FILTER_8TAP_REGULAR, DAV1D_FILTER_8TAP_SHARP, DAV1D_FILTER_8TAP_SMOOTH};

pub(crate) const FILTER_REGULAR_REGULAR: i32 =
    DAV1D_FILTER_8TAP_REGULAR as i32 | ((DAV1D_FILTER_8TAP_REGULAR as i32) << 2);
pub(crate) const FILTER_REGULAR_SMOOTH: i32 =
    DAV1D_FILTER_8TAP_REGULAR as i32 | ((DAV1D_FILTER_8TAP_SMOOTH as i32) << 2);
pub(crate) const FILTER_REGULAR_SHARP: i32 =
    DAV1D_FILTER_8TAP_REGULAR as i32 | ((DAV1D_FILTER_8TAP_SHARP as i32) << 2);
pub(crate) const FILTER_SHARP_REGULAR: i32 =
    DAV1D_FILTER_8TAP_SHARP as i32 | ((DAV1D_FILTER_8TAP_REGULAR as i32) << 2);
pub(crate) const FILTER_SHARP_SMOOTH: i32 =
    DAV1D_FILTER_8TAP_SHARP as i32 | ((DAV1D_FILTER_8TAP_SMOOTH as i32) << 2);
pub(crate) const FILTER_SHARP_SHARP: i32 =
    DAV1D_FILTER_8TAP_SHARP as i32 | ((DAV1D_FILTER_8TAP_SHARP as i32) << 2);
pub(crate) const FILTER_SMOOTH_REGULAR: i32 =
    DAV1D_FILTER_8TAP_SMOOTH as i32 | ((DAV1D_FILTER_8TAP_REGULAR as i32) << 2);
pub(crate) const FILTER_SMOOTH_SMOOTH: i32 =
    DAV1D_FILTER_8TAP_SMOOTH as i32 | ((DAV1D_FILTER_8TAP_SMOOTH as i32) << 2);
pub(crate) const FILTER_SMOOTH_SHARP: i32 =
    DAV1D_FILTER_8TAP_SMOOTH as i32 | ((DAV1D_FILTER_8TAP_SHARP as i32) << 2);

/// Converts a byte stride (which may be negative) into a sample stride.
#[inline(always)]
fn px_stride<P>(stride_bytes: isize) -> isize {
    let elem_size = core::mem::size_of::<P>();
    if elem_size == 1 {
        stride_bytes
    } else {
        debug_assert_eq!(elem_size, 2);
        assert_eq!(stride_bytes & 1, 0, "odd byte stride for 16-bit plane");
        stride_bytes >> 1
    }
}

/// Builds `num_rows` read-only row slices of `row_len` initialized elements
/// starting at `base` with sample stride `stride`, without borrowing inter-row
/// padding.
///
/// # Safety
/// For every `r` in `0..num_rows`, `base.offset(r as isize * stride)` must
/// point to `row_len` initialized, readable elements of `T` within the same
/// allocation, and `r as isize * stride` must not overflow `isize`.
#[inline(always)]
unsafe fn with_src_rows<const STACK: usize, T, R>(
    base: *const T,
    stride: isize,
    num_rows: usize,
    row_len: usize,
    f: impl FnOnce(&[&[T]]) -> R,
) -> R {
    if num_rows == 0 {
        return f(&[]);
    }
    if num_rows <= STACK {
        let mut stack: [MaybeUninit<&[T]>; STACK] = [const { MaybeUninit::uninit() }; STACK];
        for (r, slot) in stack[..num_rows].iter_mut().enumerate() {
            let off = (r as isize)
                .checked_mul(stride)
                .expect("src row offset overflow");
            // SAFETY: caller guarantees `base.offset(off)` is valid for `row_len`
            // initialized readable elements of `T`.
            let row = unsafe { core::slice::from_raw_parts(base.offset(off), row_len) };
            slot.write(row);
        }
        // SAFETY: `stack[..num_rows]` were initialized above and
        // `MaybeUninit<&[T]>` has the same layout as `&[T]`.
        let rows = unsafe { core::slice::from_raw_parts(stack.as_ptr().cast::<&[T]>(), num_rows) };
        f(rows)
    } else {
        let mut vec = Vec::with_capacity(num_rows);
        for r in 0..num_rows {
            let off = (r as isize)
                .checked_mul(stride)
                .expect("src row offset overflow");
            // SAFETY: same as above.
            let row = unsafe { core::slice::from_raw_parts(base.offset(off), row_len) };
            vec.push(row);
        }
        f(&vec)
    }
}

/// Builds `num_rows` writable (possibly uninitialized) row slices of `row_len`
/// elements starting at `base` with sample stride `stride`, without borrowing
/// inter-row padding.
///
/// # Safety
/// For every `r` in `0..num_rows`, `base.offset(r as isize * stride)` must
/// point to `row_len` writable elements of `T` (may be uninitialized) within
/// the same allocation, disjoint from every other row and from any live read
/// slice, and `r as isize * stride` must not overflow `isize`.
#[inline(always)]
unsafe fn with_dst_rows_uninit<const STACK: usize, T, R>(
    base: *mut T,
    stride: isize,
    num_rows: usize,
    row_len: usize,
    f: impl FnOnce(&mut [&mut [MaybeUninit<T>]]) -> R,
) -> R {
    if num_rows == 0 {
        return f(&mut []);
    }
    if num_rows > 1 {
        assert!(
            stride.unsigned_abs() >= row_len,
            "overlapping destination rows"
        );
    }
    if num_rows <= STACK {
        let mut stack: [MaybeUninit<&mut [MaybeUninit<T>]>; STACK] =
            [const { MaybeUninit::uninit() }; STACK];
        for (r, slot) in stack[..num_rows].iter_mut().enumerate() {
            let off = (r as isize)
                .checked_mul(stride)
                .expect("dst row offset overflow");
            // SAFETY: caller guarantees each row is writable for `row_len`
            // elements and `stride.unsigned_abs() >= row_len` guarantees rows
            // are pairwise disjoint.
            let row = unsafe {
                core::slice::from_raw_parts_mut(base.offset(off).cast::<MaybeUninit<T>>(), row_len)
            };
            slot.write(row);
        }
        // SAFETY: `stack[..num_rows]` were initialized above and
        // `MaybeUninit<&mut [MaybeUninit<T>]>` has the same layout as
        // `&mut [MaybeUninit<T>]`.
        let rows = unsafe {
            core::slice::from_raw_parts_mut(
                stack.as_mut_ptr().cast::<&mut [MaybeUninit<T>]>(),
                num_rows,
            )
        };
        f(rows)
    } else {
        let mut vec = Vec::with_capacity(num_rows);
        for r in 0..num_rows {
            let off = (r as isize)
                .checked_mul(stride)
                .expect("dst row offset overflow");
            // SAFETY: same as above.
            let row = unsafe {
                core::slice::from_raw_parts_mut(base.offset(off).cast::<MaybeUninit<T>>(), row_len)
            };
            vec.push(row);
        }
        f(&mut vec)
    }
}

/// Bridges `put_8tap_*_c` to [`mc::put_8tap`].
///
/// # Safety
/// `dst` must have `h` writable rows of `w` pixels (stride `dst_stride` bytes),
/// disjoint from `src`. `src` must be readable for `[-3..w+4]` horizontally
/// when `mx != 0` (else `[0..w]`) and `[-3..h+4]` vertically when `my != 0`
/// (else `[0..h]`) at stride `src_stride` bytes.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn put_8tap<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    src: *const P,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let dst_s = px_stride::<P>(dst_stride);
    let src_s = px_stride::<P>(src_stride);
    if my == 0 {
        // Row-independent fast path: avoids materializing stack slice tables.
        if let Some(fh) = mc::subpel_filter_h(mx, w, filter_type) {
            // SAFETY: caller guarantees `src` covers `[-3..w+4]` per row and
            // `dst` covers `[0..w]` per row, disjoint from `src`.
            unsafe {
                let src_base = src.offset(-3);
                for y in 0..h {
                    let y = y as isize;
                    let dst_row = core::slice::from_raw_parts_mut(
                        dst.offset(y * dst_s).cast::<MaybeUninit<P>>(),
                        w,
                    );
                    let src_row = core::slice::from_raw_parts(src_base.offset(y * src_s), w + 7);
                    mc::put_8tap_h_row(dst_row, src_row, fh, bitdepth_max);
                }
            }
        } else {
            // SAFETY: caller guarantees `src` and `dst` each cover `h` rows of `w` pixels, disjoint.
            unsafe {
                for y in 0..h {
                    let y = y as isize;
                    let dst_row = core::slice::from_raw_parts_mut(
                        dst.offset(y * dst_s).cast::<MaybeUninit<P>>(),
                        w,
                    );
                    let src_row = core::slice::from_raw_parts(src.offset(y * src_s), w);
                    mc::put_row(dst_row, src_row);
                }
            }
        }
        return;
    }
    let has_h = mx != 0;
    let x_off: isize = if has_h { -3 } else { 0 };
    let src_w = w + if has_h { 7 } else { 0 };
    let src_h = h + 7;
    // SAFETY: caller guarantees the negative tap offsets lie within `src`'s
    // readable reference/emulated-edge buffer, and `dst`/`src` rows are valid
    // and disjoint.
    unsafe {
        let src_base = src.offset(-3 * src_s + x_off);
        with_dst_rows_uninit::<128, P, _>(dst, dst_s, h, w, |dst_rows| {
            with_src_rows::<136, P, _>(src_base, src_s, src_h, src_w, |src_rows| {
                mc::put_8tap(dst_rows, src_rows, w, h, mx, my, filter_type, bitdepth_max);
            });
        });
    }
}

/// Bridges `put_8tap_*_scaled_c` to [`mc::put_8tap_scaled`].
///
/// # Safety
/// `dst` must have `h` writable rows of `w` pixels (stride `dst_stride` bytes),
/// disjoint from `src`. `src` must be readable from `(-3, -3)` through
/// `(max_ioff + 4, max_src_y + 4)` at stride `src_stride` bytes.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn put_8tap_scaled<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    src: *const P,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let dst_s = px_stride::<P>(dst_stride);
    let src_s = px_stride::<P>(src_stride);
    let max_ioff = (i64::from(mx) + (w as i64 - 1) * i64::from(dx)) >> 10;
    let max_src_y = (i64::from(my) + (h as i64 - 1) * i64::from(dy)) >> 10;
    assert!(max_ioff >= 0 && max_src_y >= 0);
    let src_w = max_ioff as usize + 8;
    let src_h = max_src_y as usize + 8;
    // SAFETY: caller guarantees `src` covers `[-3..=max_ioff+4]` horizontally
    // and `[-3..=max_src_y+4]` vertically, disjoint from `dst`.
    unsafe {
        let src_base = src.offset(-3 * src_s - 3);
        with_dst_rows_uninit::<128, P, _>(dst, dst_s, h, w, |dst_rows| {
            with_src_rows::<272, P, _>(src_base, src_s, src_h, src_w, |src_rows| {
                mc::put_8tap_scaled(
                    dst_rows,
                    src_rows,
                    w,
                    h,
                    mx,
                    my,
                    dx,
                    dy,
                    filter_type,
                    bitdepth_max,
                );
            });
        });
    }
}

/// Bridges `prep_8tap_*_c` to [`mc::prep_8tap`].
///
/// # Safety
/// `tmp` must have `w * h` writable `i16` elements, disjoint from `src`. `src`
/// must satisfy the same read bounds as [`put_8tap`].
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn prep_8tap<P: McPixel>(
    tmp: *mut i16,
    src: *const P,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let src_s = px_stride::<P>(src_stride);
    if my == 0 {
        // SAFETY: caller guarantees `tmp` is writable for `w * h` elements and
        // `src` covers `[-3..w+4]` (or `[0..w]` when `mx == 0`) per row.
        unsafe {
            let tmp_slice = core::slice::from_raw_parts_mut(tmp.cast::<MaybeUninit<i16>>(), w * h);
            if let Some(fh) = mc::subpel_filter_h(mx, w, filter_type) {
                let src_base = src.offset(-3);
                for (y, tmp_row) in tmp_slice.chunks_exact_mut(w).enumerate() {
                    let src_row =
                        core::slice::from_raw_parts(src_base.offset(y as isize * src_s), w + 7);
                    mc::prep_8tap_h_row(tmp_row, src_row, fh, bitdepth_max);
                }
            } else {
                for (y, tmp_row) in tmp_slice.chunks_exact_mut(w).enumerate() {
                    let src_row = core::slice::from_raw_parts(src.offset(y as isize * src_s), w);
                    mc::prep_row(tmp_row, src_row, bitdepth_max);
                }
            }
        }
        return;
    }
    let has_h = mx != 0;
    let x_off: isize = if has_h { -3 } else { 0 };
    let src_w = w + if has_h { 7 } else { 0 };
    let src_h = h + 7;
    // SAFETY: caller guarantees `tmp` is writable for `w * h` elements and
    // `src` covers the required filter neighborhood.
    unsafe {
        let tmp_slice = core::slice::from_raw_parts_mut(tmp.cast::<MaybeUninit<i16>>(), w * h);
        let src_base = src.offset(-3 * src_s + x_off);
        with_src_rows::<136, P, _>(src_base, src_s, src_h, src_w, |src_rows| {
            mc::prep_8tap(tmp_slice, src_rows, w, h, mx, my, filter_type, bitdepth_max);
        });
    }
}

/// Bridges `prep_8tap_*_scaled_c` to [`mc::prep_8tap_scaled`].
///
/// # Safety
/// `tmp` must have `w * h` writable `i16` elements, disjoint from `src`. `src`
/// must satisfy the same read bounds as [`put_8tap_scaled`].
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn prep_8tap_scaled<P: McPixel>(
    tmp: *mut i16,
    src: *const P,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let src_s = px_stride::<P>(src_stride);
    let max_ioff = (i64::from(mx) + (w as i64 - 1) * i64::from(dx)) >> 10;
    let max_src_y = (i64::from(my) + (h as i64 - 1) * i64::from(dy)) >> 10;
    assert!(max_ioff >= 0 && max_src_y >= 0);
    let src_w = max_ioff as usize + 8;
    let src_h = max_src_y as usize + 8;
    // SAFETY: caller guarantees `tmp` is writable for `w * h` elements and
    // `src` covers the scaled 8-tap neighborhood.
    unsafe {
        let tmp_slice = core::slice::from_raw_parts_mut(tmp.cast::<MaybeUninit<i16>>(), w * h);
        let src_base = src.offset(-3 * src_s - 3);
        with_src_rows::<272, P, _>(src_base, src_s, src_h, src_w, |src_rows| {
            mc::prep_8tap_scaled(
                tmp_slice,
                src_rows,
                w,
                h,
                mx,
                my,
                dx,
                dy,
                filter_type,
                bitdepth_max,
            );
        });
    }
}

/// Bridges `put_bilin_c` to [`mc::put_bilin`].
///
/// # Safety
/// `dst` must have `h` writable rows of `w` pixels (stride `dst_stride` bytes),
/// disjoint from `src`. `src` must have `h + (my != 0)` readable rows of
/// `w + (mx != 0)` pixels at stride `src_stride` bytes.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn put_bilin<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    src: *const P,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let dst_s = px_stride::<P>(dst_stride);
    let src_s = px_stride::<P>(src_stride);
    if my == 0 {
        // SAFETY: caller guarantees `dst` and `src` bounds and disjointness.
        unsafe {
            if mx != 0 {
                for y in 0..h {
                    let y = y as isize;
                    let dst_row = core::slice::from_raw_parts_mut(
                        dst.offset(y * dst_s).cast::<MaybeUninit<P>>(),
                        w,
                    );
                    let src_row = core::slice::from_raw_parts(src.offset(y * src_s), w + 1);
                    mc::put_bilin_h_row(dst_row, src_row, mx, bitdepth_max);
                }
            } else {
                for y in 0..h {
                    let y = y as isize;
                    let dst_row = core::slice::from_raw_parts_mut(
                        dst.offset(y * dst_s).cast::<MaybeUninit<P>>(),
                        w,
                    );
                    let src_row = core::slice::from_raw_parts(src.offset(y * src_s), w);
                    mc::put_row(dst_row, src_row);
                }
            }
        }
        return;
    }
    let src_w = w + usize::from(mx != 0);
    let src_h = h + 1;
    // SAFETY: caller guarantees `dst` and `src` bounds and disjointness.
    unsafe {
        with_dst_rows_uninit::<128, P, _>(dst, dst_s, h, w, |dst_rows| {
            with_src_rows::<130, P, _>(src, src_s, src_h, src_w, |src_rows| {
                mc::put_bilin(dst_rows, src_rows, w, h, mx, my, bitdepth_max);
            });
        });
    }
}

/// Bridges `put_bilin_scaled_c` to [`mc::put_bilin_scaled`].
///
/// # Safety
/// `dst` must have `h` writable rows of `w` pixels (stride `dst_stride` bytes),
/// disjoint from `src`. `src` must cover `[0..=max_ioff+1]` horizontally and
/// `[0..=max_y+1]` vertically at stride `src_stride` bytes.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn put_bilin_scaled<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    src: *const P,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let dst_s = px_stride::<P>(dst_stride);
    let src_s = px_stride::<P>(src_stride);
    let max_ioff = (i64::from(mx) + (w as i64 - 1) * i64::from(dx)) >> 10;
    let max_y = (i64::from(my) + (h as i64 - 1) * i64::from(dy)) >> 10;
    assert!(max_ioff >= 0 && max_y >= 0);
    let src_w = max_ioff as usize + 2;
    let src_h = max_y as usize + 2;
    // SAFETY: caller guarantees `dst` and `src` bounds and disjointness.
    unsafe {
        with_dst_rows_uninit::<128, P, _>(dst, dst_s, h, w, |dst_rows| {
            with_src_rows::<264, P, _>(src, src_s, src_h, src_w, |src_rows| {
                mc::put_bilin_scaled(dst_rows, src_rows, w, h, mx, my, dx, dy, bitdepth_max);
            });
        });
    }
}

/// Bridges `prep_bilin_c` to [`mc::prep_bilin`].
///
/// # Safety
/// `tmp` must have `w * h` writable `i16` elements, disjoint from `src`. `src`
/// must satisfy the same read bounds as [`put_bilin`].
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn prep_bilin<P: McPixel>(
    tmp: *mut i16,
    src: *const P,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let src_s = px_stride::<P>(src_stride);
    if my == 0 {
        // SAFETY: caller guarantees `tmp` and `src` bounds and disjointness.
        unsafe {
            let tmp_slice = core::slice::from_raw_parts_mut(tmp.cast::<MaybeUninit<i16>>(), w * h);
            if mx != 0 {
                for (y, tmp_row) in tmp_slice.chunks_exact_mut(w).enumerate() {
                    let src_row =
                        core::slice::from_raw_parts(src.offset(y as isize * src_s), w + 1);
                    mc::prep_bilin_h_row(tmp_row, src_row, mx, bitdepth_max);
                }
            } else {
                for (y, tmp_row) in tmp_slice.chunks_exact_mut(w).enumerate() {
                    let src_row = core::slice::from_raw_parts(src.offset(y as isize * src_s), w);
                    mc::prep_row(tmp_row, src_row, bitdepth_max);
                }
            }
        }
        return;
    }
    let src_w = w + usize::from(mx != 0);
    let src_h = h + 1;
    // SAFETY: caller guarantees `tmp` and `src` bounds and disjointness.
    unsafe {
        let tmp_slice = core::slice::from_raw_parts_mut(tmp.cast::<MaybeUninit<i16>>(), w * h);
        with_src_rows::<130, P, _>(src, src_s, src_h, src_w, |src_rows| {
            mc::prep_bilin(tmp_slice, src_rows, w, h, mx, my, bitdepth_max);
        });
    }
}

/// Bridges `prep_bilin_scaled_c` to [`mc::prep_bilin_scaled`].
///
/// # Safety
/// `tmp` must have `w * h` writable `i16` elements, disjoint from `src`. `src`
/// must satisfy the same read bounds as [`put_bilin_scaled`].
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn prep_bilin_scaled<P: McPixel>(
    tmp: *mut i16,
    src: *const P,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let src_s = px_stride::<P>(src_stride);
    let max_ioff = (i64::from(mx) + (w as i64 - 1) * i64::from(dx)) >> 10;
    let max_y = (i64::from(my) + (h as i64 - 1) * i64::from(dy)) >> 10;
    assert!(max_ioff >= 0 && max_y >= 0);
    let src_w = max_ioff as usize + 2;
    let src_h = max_y as usize + 2;
    // SAFETY: caller guarantees `tmp` and `src` bounds and disjointness.
    unsafe {
        let tmp_slice = core::slice::from_raw_parts_mut(tmp.cast::<MaybeUninit<i16>>(), w * h);
        with_src_rows::<264, P, _>(src, src_s, src_h, src_w, |src_rows| {
            mc::prep_bilin_scaled(tmp_slice, src_rows, w, h, mx, my, dx, dy, bitdepth_max);
        });
    }
}

/// Bridges `avg_c` to [`mc::avg_row`].
///
/// # Safety
/// `dst` must have `h` writable rows of `w` pixels (stride `dst_stride` bytes),
/// disjoint from `tmp1` and `tmp2`, each holding `w * h` readable `i16` values.
#[inline(always)]
pub(crate) unsafe fn avg<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    tmp1: *const i16,
    tmp2: *const i16,
    w: i32,
    h: i32,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let dst_s = px_stride::<P>(dst_stride);
    // SAFETY: caller guarantees `dst`, `tmp1`, and `tmp2` bounds and disjointness.
    unsafe {
        let t1 = core::slice::from_raw_parts(tmp1, w * h);
        let t2 = core::slice::from_raw_parts(tmp2, w * h);
        for (y, (t1_row, t2_row)) in t1.chunks_exact(w).zip(t2.chunks_exact(w)).enumerate() {
            let dst_row = core::slice::from_raw_parts_mut(
                dst.offset(y as isize * dst_s).cast::<MaybeUninit<P>>(),
                w,
            );
            mc::avg_row(dst_row, t1_row, t2_row, bitdepth_max);
        }
    }
}

/// Bridges `w_avg_c` to [`mc::w_avg_row`].
///
/// # Safety
/// Same as [`avg`].
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn w_avg<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    tmp1: *const i16,
    tmp2: *const i16,
    w: i32,
    h: i32,
    weight: i32,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let dst_s = px_stride::<P>(dst_stride);
    // SAFETY: caller guarantees `dst`, `tmp1`, and `tmp2` bounds and disjointness.
    unsafe {
        let t1 = core::slice::from_raw_parts(tmp1, w * h);
        let t2 = core::slice::from_raw_parts(tmp2, w * h);
        for (y, (t1_row, t2_row)) in t1.chunks_exact(w).zip(t2.chunks_exact(w)).enumerate() {
            let dst_row = core::slice::from_raw_parts_mut(
                dst.offset(y as isize * dst_s).cast::<MaybeUninit<P>>(),
                w,
            );
            mc::w_avg_row(dst_row, t1_row, t2_row, weight, bitdepth_max);
        }
    }
}

/// Bridges `mask_c` to [`mc::mask_row`].
///
/// # Safety
/// Same as [`avg`], plus `mask` must hold `w * h` readable bytes.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn mask<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    tmp1: *const i16,
    tmp2: *const i16,
    w: i32,
    h: i32,
    mask: *const u8,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let dst_s = px_stride::<P>(dst_stride);
    // SAFETY: caller guarantees `dst`, `tmp1`, `tmp2`, and `mask` bounds and disjointness.
    unsafe {
        let t1 = core::slice::from_raw_parts(tmp1, w * h);
        let t2 = core::slice::from_raw_parts(tmp2, w * h);
        let m = core::slice::from_raw_parts(mask, w * h);
        for (y, ((t1_row, t2_row), m_row)) in t1
            .chunks_exact(w)
            .zip(t2.chunks_exact(w))
            .zip(m.chunks_exact(w))
            .enumerate()
        {
            let dst_row = core::slice::from_raw_parts_mut(
                dst.offset(y as isize * dst_s).cast::<MaybeUninit<P>>(),
                w,
            );
            mc::mask_row(dst_row, t1_row, t2_row, m_row, bitdepth_max);
        }
    }
}

/// Bridges `w_mask_{444,422,420}_c` to [`mc::w_mask_444_row`],
/// [`mc::w_mask_422_row`], and [`mc::w_mask_420_pair`].
///
/// # Safety
/// `dst` must have `h` writable rows of `w` pixels (stride `dst_stride` bytes),
/// `mask` must have `(w >> ss_hor) * (h >> ss_ver)` writable bytes (may be
/// uninitialized), disjoint from `dst`, `tmp1`, and `tmp2`, and `tmp1`/`tmp2`
/// must each hold `w * h` readable `i16` values.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn w_mask<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    tmp1: *const i16,
    tmp2: *const i16,
    w: i32,
    h: i32,
    mask: *mut u8,
    sign: i32,
    ss_hor: bool,
    ss_ver: bool,
    bitdepth_max: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let dst_s = px_stride::<P>(dst_stride);
    let mask_len = (w >> usize::from(ss_hor)) * (h >> usize::from(ss_ver));
    // SAFETY: caller guarantees all buffer bounds and disjointness between
    // writable (`dst`, `mask`) and readable (`tmp1`, `tmp2`) regions.
    unsafe {
        let t1 = core::slice::from_raw_parts(tmp1, w * h);
        let t2 = core::slice::from_raw_parts(tmp2, w * h);
        let m = core::slice::from_raw_parts_mut(mask.cast::<MaybeUninit<u8>>(), mask_len);
        match (ss_hor, ss_ver) {
            (false, false) => {
                for (y, ((t1_row, t2_row), m_row)) in t1
                    .chunks_exact(w)
                    .zip(t2.chunks_exact(w))
                    .zip(m.chunks_exact_mut(w))
                    .enumerate()
                {
                    let dst_row = core::slice::from_raw_parts_mut(
                        dst.offset(y as isize * dst_s).cast::<MaybeUninit<P>>(),
                        w,
                    );
                    mc::w_mask_444_row(dst_row, t1_row, t2_row, m_row, bitdepth_max);
                }
            }
            (true, false) => {
                let mw = w >> 1;
                for (y, ((t1_row, t2_row), m_row)) in t1
                    .chunks_exact(w)
                    .zip(t2.chunks_exact(w))
                    .zip(m.chunks_exact_mut(mw))
                    .enumerate()
                {
                    let dst_row = core::slice::from_raw_parts_mut(
                        dst.offset(y as isize * dst_s).cast::<MaybeUninit<P>>(),
                        w,
                    );
                    mc::w_mask_422_row(dst_row, t1_row, t2_row, m_row, sign, bitdepth_max);
                }
            }
            (true, true) => {
                assert_eq!(h & 1, 0, "w_mask_420 requires even height");
                assert!(dst_s.unsigned_abs() >= w, "overlapping w_mask_420 dst rows");
                let mw = w >> 1;
                for (y_pair, ((t1_pair, t2_pair), m_row)) in t1
                    .chunks_exact(w * 2)
                    .zip(t2.chunks_exact(w * 2))
                    .zip(m.chunks_exact_mut(mw))
                    .enumerate()
                {
                    let y0 = (y_pair * 2) as isize;
                    let dst0 = core::slice::from_raw_parts_mut(
                        dst.offset(y0 * dst_s).cast::<MaybeUninit<P>>(),
                        w,
                    );
                    let dst1 = core::slice::from_raw_parts_mut(
                        dst.offset((y0 + 1) * dst_s).cast::<MaybeUninit<P>>(),
                        w,
                    );
                    let (t1_0, t1_1) = t1_pair.split_at(w);
                    let (t2_0, t2_1) = t2_pair.split_at(w);
                    mc::w_mask_420_pair(
                        dst0,
                        dst1,
                        t1_0,
                        t1_1,
                        t2_0,
                        t2_1,
                        m_row,
                        sign,
                        bitdepth_max,
                    );
                }
            }
            (false, true) => unreachable!("unsupported chroma subsampling"),
        }
    }
}

/// Shared C-ABI `blend` DSP entry point for both 8-bit and 16-bit contexts.
///
/// # Safety
/// `dst` must have `h` initialized, readable/writable rows of `w` pixels
/// (stride `dst_stride` bytes), disjoint from `tmp` (`w * h` readable pixels)
/// and `mask` (`w * h` readable bytes).
pub(crate) unsafe extern "C" fn blend_c<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    tmp: *const P,
    w: i32,
    h: i32,
    mask: *const u8,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let dst_s = px_stride::<P>(dst_stride);
    // SAFETY: caller guarantees `dst` is initialized and disjoint from `tmp` and `mask`.
    unsafe {
        let tmp_slice = core::slice::from_raw_parts(tmp, w * h);
        let mask_slice = core::slice::from_raw_parts(mask, w * h);
        for (y, (tmp_row, mask_row)) in tmp_slice
            .chunks_exact(w)
            .zip(mask_slice.chunks_exact(w))
            .enumerate()
        {
            let dst_row = core::slice::from_raw_parts_mut(dst.offset(y as isize * dst_s), w);
            mc::blend_row(dst_row, tmp_row, mask_row);
        }
    }
}

/// Shared C-ABI `blend_v` DSP entry point for both 8-bit and 16-bit contexts.
///
/// # Safety
/// `dst` must have `h` initialized, readable/writable rows of `(w * 3) >> 2`
/// pixels (stride `dst_stride` bytes), disjoint from `tmp` (`h` rows with
/// stride `w`, each readable for at least `(w * 3) >> 2` pixels).
pub(crate) unsafe extern "C" fn blend_v_c<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    tmp: *const P,
    w: i32,
    h: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let w_eff = (w * 3) >> 2;
    let dst_s = px_stride::<P>(dst_stride);
    // SAFETY: caller guarantees `dst` is initialized and disjoint from `tmp`.
    unsafe {
        for y in 0..h {
            let dst_row = core::slice::from_raw_parts_mut(dst.offset(y as isize * dst_s), w_eff);
            let tmp_row = core::slice::from_raw_parts(tmp.add(y * w), w_eff);
            mc::blend_v_row(dst_row, tmp_row, w);
        }
    }
}

/// Shared C-ABI `blend_h` DSP entry point for both 8-bit and 16-bit contexts.
///
/// # Safety
/// `dst` must have `(h * 3) >> 2` initialized, readable/writable rows of `w`
/// pixels (stride `dst_stride` bytes), disjoint from `tmp` (`((h * 3) >> 2) * w`
/// readable pixels).
pub(crate) unsafe extern "C" fn blend_h_c<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    tmp: *const P,
    w: i32,
    h: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w = w as usize;
    let h = h as usize;
    let h_eff = (h * 3) >> 2;
    let dst_s = px_stride::<P>(dst_stride);
    let mask = mc::obmc_h_mask(h);
    // SAFETY: caller guarantees `dst` is initialized and disjoint from `tmp`.
    unsafe {
        let tmp_slice = core::slice::from_raw_parts(tmp, h_eff * w);
        for (y, (tmp_row, &m)) in tmp_slice.chunks_exact(w).zip(mask.iter()).enumerate() {
            let dst_row = core::slice::from_raw_parts_mut(dst.offset(y as isize * dst_s), w);
            mc::blend_h_row(dst_row, tmp_row, i32::from(m));
        }
    }
}

/// Bridges `warp_affine_8x8_c` to [`mc::warp_affine_8x8`].
///
/// # Safety
/// `dst` must have 8 writable rows of 8 pixels (stride `dst_stride` bytes),
/// disjoint from `src`. `src` must be readable for the 15x15 neighborhood
/// starting at `(-3, -3)` at stride `src_stride` bytes. `abcd` must point to 4
/// readable `i16` values.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn warp_affine_8x8<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    src: *const P,
    src_stride: isize,
    abcd: *const i16,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    let dst_s = px_stride::<P>(dst_stride);
    let src_s = px_stride::<P>(src_stride);
    assert!(dst_s.unsigned_abs() >= 8, "overlapping warp8x8 dst rows");
    // SAFETY: caller guarantees the 15x15 `src` window, 8x8 `dst` block, and
    // 4-element `abcd` array are valid and `dst` is disjoint from `src`.
    unsafe {
        let src_base = src.offset(-3 * src_s - 3);
        let src_rows: [&[P]; 15] = core::array::from_fn(|r| {
            core::slice::from_raw_parts(src_base.offset(r as isize * src_s), 15)
        });
        let mut dst_rows: [&mut [MaybeUninit<P>]; 8] = core::array::from_fn(|r| {
            core::slice::from_raw_parts_mut(
                dst.offset(r as isize * dst_s).cast::<MaybeUninit<P>>(),
                8,
            )
        });
        let abcd = &*abcd.cast::<[i16; 4]>();
        mc::warp_affine_8x8(&mut dst_rows, &src_rows, abcd, mx, my, bitdepth_max);
    }
}

/// Bridges `warp_affine_8x8t_c` to [`mc::warp_affine_8x8t`].
///
/// # Safety
/// `tmp` must have 8 writable rows of 8 `i16` elements with stride `tmp_stride`
/// in **elements** (not bytes), disjoint from `src`. `src` and `abcd` must
/// satisfy the same preconditions as [`warp_affine_8x8`].
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn warp_affine_8x8t<P: McPixel>(
    tmp: *mut i16,
    tmp_stride: isize,
    src: *const P,
    src_stride: isize,
    abcd: *const i16,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    let src_s = px_stride::<P>(src_stride);
    assert!(
        tmp_stride.unsigned_abs() >= 8,
        "overlapping warp8x8t tmp rows"
    );
    // SAFETY: caller guarantees the 15x15 `src` window, 8x8 `tmp` block, and
    // 4-element `abcd` array are valid and `tmp` is disjoint from `src`.
    unsafe {
        let src_base = src.offset(-3 * src_s - 3);
        let src_rows: [&[P]; 15] = core::array::from_fn(|r| {
            core::slice::from_raw_parts(src_base.offset(r as isize * src_s), 15)
        });
        let mut tmp_rows: [&mut [MaybeUninit<i16>]; 8] = core::array::from_fn(|r| {
            core::slice::from_raw_parts_mut(
                tmp.offset(r as isize * tmp_stride)
                    .cast::<MaybeUninit<i16>>(),
                8,
            )
        });
        let abcd = &*abcd.cast::<[i16; 4]>();
        mc::warp_affine_8x8t(&mut tmp_rows, &src_rows, abcd, mx, my, bitdepth_max);
    }
}

/// Shared C-ABI `emu_edge` DSP entry point for both 8-bit and 16-bit contexts.
///
/// # Safety
/// `dst` must have `bh` writable rows of `bw` pixels (stride `dst_stride`
/// bytes), disjoint from `ref_0`. `ref_0` must have `ih` readable rows of `iw`
/// pixels (stride `ref_stride` bytes).
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe extern "C" fn emu_edge_c<P: McPixel>(
    bw: isize,
    bh: isize,
    iw: isize,
    ih: isize,
    x: isize,
    y: isize,
    dst: *mut P,
    dst_stride: isize,
    ref_0: *const P,
    ref_stride: isize,
) {
    let params = mc::emu_edge_params(bw, bh, iw, ih, x, y);
    let bw = bw as usize;
    let bh = bh as usize;
    let dst_s = px_stride::<P>(dst_stride);
    let ref_s = px_stride::<P>(ref_stride);
    if bh > 1 {
        assert!(dst_s.unsigned_abs() >= bw, "overlapping emu_edge dst rows");
        let _ = ((bh - 1) as isize)
            .checked_mul(dst_s)
            .expect("emu_edge dst offset overflow");
    }
    if params.center_h > 1 {
        let _ = ((params.center_h - 1) as isize)
            .checked_mul(ref_s)
            .expect("emu_edge ref offset overflow");
    }
    // SAFETY: `params.start_x + params.center_w <= iw` and
    // `params.start_y + params.center_h <= ih`, so every sliced row lies inside
    // `ref_0`'s readable `[0..ih) x [0..iw)` plane; `dst` rows are pairwise
    // disjoint and disjoint from `ref_0`.
    unsafe {
        let ref_base = ref_0.offset(params.start_y * ref_s + params.start_x);
        let center_dst_base = dst.offset(params.top_ext as isize * dst_s);
        for r in 0..params.center_h {
            let r = r as isize;
            let dst_row = core::slice::from_raw_parts_mut(
                center_dst_base.offset(r * dst_s).cast::<MaybeUninit<P>>(),
                bw,
            );
            let src_row = core::slice::from_raw_parts(ref_base.offset(r * ref_s), params.center_w);
            mc::emu_edge_center_row(dst_row, src_row, params.left_ext, params.right_ext);
        }
        if params.top_ext != 0 {
            let first_center =
                core::slice::from_raw_parts(center_dst_base.cast::<MaybeUninit<P>>(), bw);
            for r in 0..params.top_ext {
                let dst_row = core::slice::from_raw_parts_mut(
                    dst.offset(r as isize * dst_s).cast::<MaybeUninit<P>>(),
                    bw,
                );
                mc::copy_uninit_row(dst_row, first_center);
            }
        }
        if params.bottom_ext != 0 {
            let last_center = core::slice::from_raw_parts(
                center_dst_base
                    .offset((params.center_h - 1) as isize * dst_s)
                    .cast::<MaybeUninit<P>>(),
                bw,
            );
            for r in (params.top_ext + params.center_h)..bh {
                let dst_row = core::slice::from_raw_parts_mut(
                    dst.offset(r as isize * dst_s).cast::<MaybeUninit<P>>(),
                    bw,
                );
                mc::copy_uninit_row(dst_row, last_center);
            }
        }
    }
}

/// Bridges `resize_c` to [`mc::resize_row`].
///
/// # Safety
/// `dst` must have `h` writable rows of `dst_w` pixels (stride `dst_stride`
/// bytes), disjoint from `src`. `src` must have `h` readable rows of `src_w`
/// pixels (stride `src_stride` bytes).
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(crate) unsafe fn resize<P: McPixel>(
    dst: *mut P,
    dst_stride: isize,
    src: *const P,
    src_stride: isize,
    dst_w: i32,
    h: i32,
    src_w: i32,
    dx: i32,
    mx0: i32,
    bitdepth_max: i32,
) {
    if dst_w <= 0 || h <= 0 || src_w <= 0 {
        return;
    }
    let dst_w = dst_w as usize;
    let h = h as usize;
    let src_w = src_w as usize;
    let dst_s = px_stride::<P>(dst_stride);
    let src_s = px_stride::<P>(src_stride);
    for y in 0..h {
        let dst_off = (y as isize)
            .checked_mul(dst_s)
            .expect("resize dst offset overflow");
        let src_off = (y as isize)
            .checked_mul(src_s)
            .expect("resize src offset overflow");
        // SAFETY: caller guarantees each row of `dst` is writable for `dst_w`
        // pixels, each row of `src` is readable for `src_w` pixels, and the two
        // planes do not overlap.
        let (dst_row, src_row) = unsafe {
            (
                core::slice::from_raw_parts_mut(
                    dst.offset(dst_off).cast::<MaybeUninit<P>>(),
                    dst_w,
                ),
                core::slice::from_raw_parts(src.offset(src_off), src_w),
            )
        };
        mc::resize_row(dst_row, src_row, dx, mx0, bitdepth_max);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tables::dav1d_mc_warp_filter;

    #[test]
    fn put_8tap_handles_uninit_dst_and_negative_strides() {
        // 15x15 source buffer so (-3..w+4) x (-3..h+4) is valid for 8x8 block.
        let mut src = vec![0u8; 15 * 15];
        for (i, v) in src.iter_mut().enumerate() {
            *v = ((i * 37 + 11) & 0xff) as u8;
        }
        // Positive-stride run into uninitialized buffer.
        let mut dst_pos = [MaybeUninit::<u8>::uninit(); 8 * 8];
        // SAFETY: `src` has 15x15 readable pixels around `(3, 3)` and `dst_pos`
        // has 8x8 writable pixels.
        unsafe {
            put_8tap(
                dst_pos.as_mut_ptr().cast::<u8>(),
                8,
                src.as_ptr().add(3 * 15 + 3),
                15,
                8,
                8,
                7,
                5,
                FILTER_REGULAR_SHARP,
                255,
            );
        }

        // Flip `src` vertically and run with negative `src_stride` and negative `dst_stride`.
        let mut src_flipped = vec![0u8; 15 * 15];
        for y in 0..15 {
            src_flipped[y * 15..(y + 1) * 15].copy_from_slice(&src[(14 - y) * 15..(15 - y) * 15]);
        }
        let mut dst_neg = [MaybeUninit::<u8>::uninit(); 8 * 8];
        // Row 0 of flipped src is at index 14 - 3 = 11, stepping by -15.
        // Row 0 of flipped dst is at row 7, stepping by -8.
        // SAFETY: `src_flipped` rows `14` down to `0` cover `[-3..11]` around row 11,
        // and `dst_neg` rows `7` down to `0` are valid and pairwise disjoint.
        unsafe {
            put_8tap(
                dst_neg.as_mut_ptr().add(7 * 8).cast::<u8>(),
                -8,
                src_flipped.as_ptr().add(11 * 15 + 3),
                -15,
                8,
                8,
                7,
                5,
                FILTER_REGULAR_SHARP,
                255,
            );
        }

        for y in 0..8 {
            for x in 0..8 {
                // SAFETY: both `dst_pos` and `dst_neg` were fully initialized by `put_8tap`.
                let (p, n) = unsafe {
                    (
                        dst_pos[y * 8 + x].assume_init(),
                        dst_neg[(7 - y) * 8 + x].assume_init(),
                    )
                };
                assert_eq!(p, n, "mismatch at ({x}, {y})");
            }
        }
    }

    #[test]
    fn emu_edge_handles_uninit_dst_and_negative_strides_16bpc() {
        let src = [100u16, 200, 300, 400]; // 2x2
        let mut dst = [MaybeUninit::<u16>::uninit(); 5 * 5];
        // SAFETY: `src` is 2x2 (stride 4 bytes) and `dst` is 5x5 (stride 10 bytes).
        unsafe {
            emu_edge_c::<u16>(
                5,
                5,
                2,
                2,
                -1,
                -1,
                dst.as_mut_ptr().cast::<u16>(),
                10,
                src.as_ptr(),
                4,
            );
        }
        let expected = [
            [100, 100, 200, 200, 200],
            [100, 100, 200, 200, 200],
            [300, 300, 400, 400, 400],
            [300, 300, 400, 400, 400],
            [300, 300, 400, 400, 400],
        ];
        for y in 0..5 {
            for x in 0..5 {
                // SAFETY: `emu_edge_c` initializes all `bw * bh` output samples.
                assert_eq!(unsafe { dst[y * 5 + x].assume_init() }, expected[y][x]);
            }
        }

        // Negative stride on both `ref` and `dst`:
        let src_flipped = [300u16, 400, 100, 200];
        let mut dst_neg = [MaybeUninit::<u16>::uninit(); 5 * 5];
        // SAFETY: `src_flipped` starts at row 1 with stride -4 bytes; `dst_neg`
        // starts at row 4 with stride -10 bytes.
        unsafe {
            emu_edge_c::<u16>(
                5,
                5,
                2,
                2,
                -1,
                -1,
                dst_neg.as_mut_ptr().add(4 * 5).cast::<u16>(),
                -10,
                src_flipped.as_ptr().add(2),
                -4,
            );
        }
        for y in 0..5 {
            for x in 0..5 {
                // SAFETY: `emu_edge_c` initializes all `bw * bh` output samples.
                let actual = unsafe { dst_neg[(4 - y) * 5 + x].assume_init() };
                assert_eq!(actual, expected[y][x]);
            }
        }
    }

    #[test]
    fn warp8x8_and_warp8x8t_match_exact_12bit_reference() {
        let mut src = [0u16; 15 * 15];
        for (i, v) in src.iter_mut().enumerate() {
            *v = ((i * 97 + 13) & 0xfff) as u16;
        }
        let abcd = [64i16, -32, 48, -16];
        let mx0 = 128i32;
        let my0 = -64i32;
        let bitdepth_max = 0xfff;

        // Direct reference per AV1 12-bit warp equations (intermediate_bits = 2, PREP_BIAS = 8192).
        let mut mid = [[0i16; 8]; 15];
        let mut mx = mx0;
        for y in 0..15 {
            let mut tmx = mx;
            for x in 0..8 {
                let f = &dav1d_mc_warp_filter.0[(64 + ((tmx + 512) >> 10)) as usize];
                let sum: i32 = (0..8)
                    .map(|k| i32::from(f[k]) * i32::from(src[y * 15 + x + k]))
                    .sum();
                mid[y][x] = ((sum + (1 << 4)) >> 5) as i16;
                tmx += i32::from(abcd[0]);
            }
            mx += i32::from(abcd[1]);
        }
        let mut expected_dst = [0u16; 64];
        let mut expected_tmp = [0i16; 64];
        let mut my = my0;
        for y in 0..8 {
            let mut tmy = my;
            for x in 0..8 {
                let f = &dav1d_mc_warp_filter.0[(64 + ((tmy + 512) >> 10)) as usize];
                let sum: i32 = (0..8)
                    .map(|k| i32::from(f[k]) * i32::from(mid[y + k][x]))
                    .sum();
                expected_dst[y * 8 + x] = ((sum + (1 << 8)) >> 9).clamp(0, bitdepth_max) as u16;
                expected_tmp[y * 8 + x] = (((sum + (1 << 6)) >> 7) - 8192) as i16;
                tmy += i32::from(abcd[2]);
            }
            my += i32::from(abcd[3]);
        }

        let mut dst = [MaybeUninit::<u16>::uninit(); 8 * 8];
        let mut tmp = [MaybeUninit::<i16>::uninit(); 8 * 8];
        // SAFETY: `src` holds 15x15 samples around `(3, 3)` and outputs are 8x8.
        unsafe {
            warp_affine_8x8::<u16>(
                dst.as_mut_ptr().cast::<u16>(),
                16,
                src.as_ptr().add(3 * 15 + 3),
                30,
                abcd.as_ptr(),
                mx0,
                my0,
                bitdepth_max,
            );
            warp_affine_8x8t::<u16>(
                tmp.as_mut_ptr().cast::<i16>(),
                8,
                src.as_ptr().add(3 * 15 + 3),
                30,
                abcd.as_ptr(),
                mx0,
                my0,
                bitdepth_max,
            );
        }
        for i in 0..64 {
            // SAFETY: both outputs were completely written above.
            let (dst_val, tmp_val) = unsafe { (dst[i].assume_init(), tmp[i].assume_init()) };
            assert_eq!(dst_val, expected_dst[i], "warp8x8 mismatch at {i}");
            assert_eq!(tmp_val, expected_tmp[i], "warp8x8t mismatch at {i}");
        }
    }

    #[test]
    fn w_mask_matches_exact_dst_and_mask_across_layouts_signs_and_bitdepths() {
        let tmp1: [i16; 16] = [
            -4000, -1500, 0, 500, 1200, 3400, -250, 7700, 900, -3100, 4200, -800, 100, 2600, -5000,
            6100,
        ];
        let tmp2: [i16; 16] = [
            2000, -100, 100, -2000, 300, 3300, 4000, -1000, -1500, 2900, -300, 1200, -900, 100,
            1500, -2400,
        ];

        fn ref_w_mask<P: McPixel>(
            t1: &[i16; 16],
            t2: &[i16; 16],
            sign: i32,
            ss_hor: bool,
            ss_ver: bool,
            bitdepth_max: i32,
        ) -> ([P; 16], Vec<u8>) {
            let ib = P::intermediate_bits(bitdepth_max);
            let bd = P::bitdepth(bitdepth_max);
            let sh = ib + 6;
            let rnd = (32 << ib) + P::PREP_BIAS * 64;
            let mask_sh = bd + ib - 4;
            let mask_rnd = 1 << (mask_sh - 5);
            let mut dst = [P::from_i32(0); 16];
            let mut m_full = [0i32; 16];
            for i in 0..16 {
                let diff = i32::from(t1[i]) - i32::from(t2[i]);
                let m = (38 + ((diff.abs() + mask_rnd) >> mask_sh)).min(64);
                dst[i] = P::clip((diff * m + i32::from(t2[i]) * 64 + rnd) >> sh, bitdepth_max);
                m_full[i] = m;
            }
            let mask = match (ss_hor, ss_ver) {
                (false, false) => m_full.iter().map(|&m| m as u8).collect(),
                (true, false) => (0..4)
                    .flat_map(|y| {
                        (0..2).map(move |k| {
                            ((m_full[y * 4 + k * 2] + m_full[y * 4 + k * 2 + 1] + 1 - sign) >> 1)
                                as u8
                        })
                    })
                    .collect(),
                (true, true) => (0..2)
                    .flat_map(|yp| {
                        (0..2).map(move |k| {
                            let y0 = yp * 2;
                            let sum = m_full[y0 * 4 + k * 2]
                                + m_full[y0 * 4 + k * 2 + 1]
                                + m_full[(y0 + 1) * 4 + k * 2]
                                + m_full[(y0 + 1) * 4 + k * 2 + 1];
                            ((sum + 2 - sign) >> 2) as u8
                        })
                    })
                    .collect(),
                _ => unreachable!(),
            };
            (dst, mask)
        }

        for &(ss_hor, ss_ver) in &[(false, false), (true, false), (true, true)] {
            let mask_len = (4 >> usize::from(ss_hor)) * (4 >> usize::from(ss_ver));
            for sign in [0, 1] {
                // 8-bit
                let (exp_dst8, exp_mask8) =
                    ref_w_mask::<u8>(&tmp1, &tmp2, sign, ss_hor, ss_ver, 255);
                let mut dst8 = [MaybeUninit::<u8>::uninit(); 16];
                let mut mask8 = vec![MaybeUninit::<u8>::uninit(); mask_len];
                // SAFETY: 4x4 block with matching mask buffer size.
                unsafe {
                    w_mask::<u8>(
                        dst8.as_mut_ptr().cast::<u8>(),
                        4,
                        tmp1.as_ptr(),
                        tmp2.as_ptr(),
                        4,
                        4,
                        mask8.as_mut_ptr().cast::<u8>(),
                        sign,
                        ss_hor,
                        ss_ver,
                        255,
                    );
                }
                for i in 0..16 {
                    // SAFETY: initialized by `w_mask`.
                    assert_eq!(unsafe { dst8[i].assume_init() }, exp_dst8[i]);
                }
                for i in 0..mask_len {
                    // SAFETY: initialized by `w_mask`.
                    assert_eq!(unsafe { mask8[i].assume_init() }, exp_mask8[i]);
                }

                // 10-bit and 12-bit
                for bitdepth_max in [0x3ff, 0xfff] {
                    let (exp_dst16, exp_mask16) =
                        ref_w_mask::<u16>(&tmp1, &tmp2, sign, ss_hor, ss_ver, bitdepth_max);
                    let mut dst16 = [MaybeUninit::<u16>::uninit(); 16];
                    let mut mask16 = vec![MaybeUninit::<u8>::uninit(); mask_len];
                    // SAFETY: 4x4 16-bit block (stride 8 bytes) with matching mask buffer size.
                    unsafe {
                        w_mask::<u16>(
                            dst16.as_mut_ptr().cast::<u16>(),
                            8,
                            tmp1.as_ptr(),
                            tmp2.as_ptr(),
                            4,
                            4,
                            mask16.as_mut_ptr().cast::<u8>(),
                            sign,
                            ss_hor,
                            ss_ver,
                            bitdepth_max,
                        );
                    }
                    for i in 0..16 {
                        // SAFETY: initialized by `w_mask`.
                        assert_eq!(unsafe { dst16[i].assume_init() }, exp_dst16[i]);
                    }
                    for i in 0..mask_len {
                        // SAFETY: initialized by `w_mask`.
                        assert_eq!(unsafe { mask16[i].assume_init() }, exp_mask16[i]);
                    }
                }
            }
        }
    }

    #[test]
    fn scaled_8tap_bilin_and_resize_handle_negative_strides_and_uninit_dst() {
        // 32x32 source plane so scaled 8-tap with (-3, -3) and dx/dy <= 1536 fits easily.
        let mut src = vec![0u16; 32 * 32];
        for (i, v) in src.iter_mut().enumerate() {
            *v = ((i * 53 + 7) & 0x3ff) as u16;
        }
        let mut src_flipped = vec![0u16; 32 * 32];
        for y in 0..32 {
            src_flipped[y * 32..(y + 1) * 32].copy_from_slice(&src[(31 - y) * 32..(32 - y) * 32]);
        }

        let mut dst_pos = [MaybeUninit::<u16>::uninit(); 8 * 8];
        let mut dst_neg = [MaybeUninit::<u16>::uninit(); 8 * 8];
        // SAFETY: `src` around `(3, 3)` covers `[-3..=19]` in both axes for w=h=8, dx=dy=1536.
        unsafe {
            put_8tap_scaled::<u16>(
                dst_pos.as_mut_ptr().cast::<u16>(),
                16,
                src.as_ptr().add(3 * 32 + 3),
                64,
                8,
                8,
                512,
                256,
                1536,
                1536,
                FILTER_SMOOTH_SHARP,
                0x3ff,
            );
            put_8tap_scaled::<u16>(
                dst_neg.as_mut_ptr().add(7 * 8).cast::<u16>(),
                -16,
                src_flipped.as_ptr().add((31 - 3) * 32 + 3),
                -64,
                8,
                8,
                512,
                256,
                1536,
                1536,
                FILTER_SMOOTH_SHARP,
                0x3ff,
            );
        }
        for y in 0..8 {
            for x in 0..8 {
                // SAFETY: fully initialized by `put_8tap_scaled`.
                let (p, n) = unsafe {
                    (
                        dst_pos[y * 8 + x].assume_init(),
                        dst_neg[(7 - y) * 8 + x].assume_init(),
                    )
                };
                assert_eq!(p, n, "scaled 8tap mismatch at ({x}, {y})");
            }
        }

        // Bilinear scaled into uninit buffer, positive vs negative stride.
        let mut bilin_pos = [MaybeUninit::<u16>::uninit(); 8 * 8];
        let mut bilin_neg = [MaybeUninit::<u16>::uninit(); 8 * 8];
        // SAFETY: `src` has 32x32 readable samples; output is 8x8.
        unsafe {
            put_bilin_scaled::<u16>(
                bilin_pos.as_mut_ptr().cast::<u16>(),
                16,
                src.as_ptr(),
                64,
                8,
                8,
                320,
                640,
                1280,
                1280,
                0x3ff,
            );
            put_bilin_scaled::<u16>(
                bilin_neg.as_mut_ptr().add(7 * 8).cast::<u16>(),
                -16,
                src_flipped.as_ptr().add(31 * 32),
                -64,
                8,
                8,
                320,
                640,
                1280,
                1280,
                0x3ff,
            );
        }
        for y in 0..8 {
            for x in 0..8 {
                // SAFETY: fully initialized by `put_bilin_scaled`.
                let (p, n) = unsafe {
                    (
                        bilin_pos[y * 8 + x].assume_init(),
                        bilin_neg[(7 - y) * 8 + x].assume_init(),
                    )
                };
                assert_eq!(p, n, "scaled bilin mismatch at ({x}, {y})");
            }
        }

        // Super-resolution resize with negative strides.
        let mut res_pos = [MaybeUninit::<u16>::uninit(); 12 * 4];
        let mut res_neg = [MaybeUninit::<u16>::uninit(); 12 * 4];
        // SAFETY: `src` has 4 rows of 8 samples; `res_*` has 4 rows of 12 samples.
        unsafe {
            resize::<u16>(
                res_pos.as_mut_ptr().cast::<u16>(),
                24,
                src.as_ptr(),
                64,
                12,
                4,
                8,
                10923,
                2048,
                0x3ff,
            );
            resize::<u16>(
                res_neg.as_mut_ptr().add(3 * 12).cast::<u16>(),
                -24,
                src_flipped.as_ptr().add(31 * 32),
                -64,
                12,
                4,
                8,
                10923,
                2048,
                0x3ff,
            );
        }
        for y in 0..4 {
            for x in 0..12 {
                // SAFETY: fully initialized by `resize`.
                let (p, n) = unsafe {
                    (
                        res_pos[y * 12 + x].assume_init(),
                        res_neg[(3 - y) * 12 + x].assume_init(),
                    )
                };
                assert_eq!(p, n, "resize mismatch at ({x}, {y})");
            }
        }
    }
}
