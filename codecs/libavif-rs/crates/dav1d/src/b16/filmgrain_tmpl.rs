/*
 * Copyright © 2018, Niklas Haas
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

//! Thin C-ABI DSP shims for 10-bit and 12-bit film grain synthesis and
//! application, delegating to the safe generic implementation in
//! [`crate::filmgrain`].

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::mem::MaybeUninit;

use super::types::*;
use crate::filmgrain::{
    self, FG_BLOCK_SIZE, GRAIN_HEIGHT, GRAIN_WIDTH, SUB_GRAIN_HEIGHT, SUB_GRAIN_WIDTH,
};
use crate::types::*;

#[inline]
fn px_stride(byte_stride: isize) -> isize {
    assert!(byte_stride & 1 == 0, "!(stride & 1)");
    byte_stride >> 1
}

/// # Safety
/// - `buf` must be writable for `GRAIN_HEIGHT` rows of `[entry; GRAIN_WIDTH]`
///   (may be uninitialized on entry).
/// - `data` must point to a valid `Dav1dFilmGrainData` with its luma grain
///   generation fields initialized.
unsafe extern "C" fn generate_grain_y_c(
    buf: *mut [entry; GRAIN_WIDTH],
    data: *const Dav1dFilmGrainData,
    bitdepth_max: i32,
) {
    let mut out = [[0 as entry; GRAIN_WIDTH]; GRAIN_HEIGHT];
    // SAFETY: caller upholds `data` validity for the fields read by `generate_grain_y`.
    let data_ref = unsafe { &*data };
    filmgrain::generate_grain_y(&mut out, data_ref, bitdepth_max);
    // SAFETY: `buf` is writable for `GRAIN_HEIGHT` rows and disjoint from stack `out`.
    unsafe {
        core::ptr::copy_nonoverlapping(out.as_ptr(), buf, GRAIN_HEIGHT);
    }
}

/// # Safety
/// - `buf` must be writable for `chroma_h` rows of at least `chroma_w` entries
///   (may be uninitialized on entry, including unused padding columns/rows).
/// - When `(*data).num_y_points != 0`, `buf_y` must point to `GRAIN_HEIGHT`
///   initialized rows of `[entry; GRAIN_WIDTH]`.
/// - `data` must point to a valid `Dav1dFilmGrainData` with its chroma grain
///   generation fields initialized for plane `uv` (`0` or `1`).
#[inline(never)]
unsafe fn generate_grain_uv_c(
    buf: *mut [entry; GRAIN_WIDTH],
    buf_y: *const [entry; GRAIN_WIDTH],
    data: *const Dav1dFilmGrainData,
    uv: isize,
    subx: bool,
    suby: bool,
    bitdepth_max: i32,
) {
    // SAFETY: caller upholds `data` validity for the fields read by `generate_grain_uv`.
    let data_ref = unsafe { &*data };
    let buf_y_ref = if data_ref.num_y_points != 0 {
        // SAFETY: caller guarantees `buf_y` is readable for `GRAIN_HEIGHT x GRAIN_WIDTH`.
        Some(unsafe { &*buf_y.cast::<[[entry; GRAIN_WIDTH]; GRAIN_HEIGHT]>() })
    } else {
        None
    };

    let chroma_w = if subx { SUB_GRAIN_WIDTH } else { GRAIN_WIDTH };
    let chroma_h = if suby { SUB_GRAIN_HEIGHT } else { GRAIN_HEIGHT };
    let mut out = [[0 as entry; GRAIN_WIDTH]; GRAIN_HEIGHT];
    filmgrain::generate_grain_uv(
        &mut out[..chroma_h],
        buf_y_ref,
        data_ref,
        uv as usize,
        subx,
        suby,
        bitdepth_max,
    );

    for y in 0..chroma_h {
        // SAFETY: `buf` is writable for `chroma_h` rows of `chroma_w` entries and
        // disjoint from stack `out`. Copying only `chroma_w` entries avoids forming
        // mutable references over uninitialized padding columns.
        unsafe {
            core::ptr::copy_nonoverlapping(out[y].as_ptr(), buf.add(y).cast::<entry>(), chroma_w);
        }
    }
}

unsafe extern "C" fn generate_grain_uv_420_c(
    buf: *mut [entry; GRAIN_WIDTH],
    buf_y: *const [entry; GRAIN_WIDTH],
    data: *const Dav1dFilmGrainData,
    uv: isize,
    bitdepth_max: i32,
) {
    // SAFETY: forwarded from C-ABI DSP caller with matching invariants.
    unsafe { generate_grain_uv_c(buf, buf_y, data, uv, true, true, bitdepth_max) };
}

unsafe extern "C" fn generate_grain_uv_422_c(
    buf: *mut [entry; GRAIN_WIDTH],
    buf_y: *const [entry; GRAIN_WIDTH],
    data: *const Dav1dFilmGrainData,
    uv: isize,
    bitdepth_max: i32,
) {
    // SAFETY: forwarded from C-ABI DSP caller with matching invariants.
    unsafe { generate_grain_uv_c(buf, buf_y, data, uv, true, false, bitdepth_max) };
}

unsafe extern "C" fn generate_grain_uv_444_c(
    buf: *mut [entry; GRAIN_WIDTH],
    buf_y: *const [entry; GRAIN_WIDTH],
    data: *const Dav1dFilmGrainData,
    uv: isize,
    bitdepth_max: i32,
) {
    // SAFETY: forwarded from C-ABI DSP caller with matching invariants.
    unsafe { generate_grain_uv_c(buf, buf_y, data, uv, false, false, bitdepth_max) };
}

/// # Safety
/// - `dst_row` and `src_row` must be disjoint and valid for `bh` (`<= 32`) rows
///   of `pw` samples spaced by signed `stride` bytes (`stride % 64 == 0`).
///   `dst_row` may be uninitialized on entry.
/// - `scaling` must be readable for `bitdepth_max + 1` bytes.
/// - `grain_lut` must be readable for `GRAIN_HEIGHT` rows of `[entry; GRAIN_WIDTH]`.
/// - `data` must point to a valid `Dav1dFilmGrainData`.
unsafe extern "C" fn fgy_32x32xn_c(
    dst_row: *mut pixel,
    src_row: *const pixel,
    stride: isize,
    data: *const Dav1dFilmGrainData,
    pw: usize,
    scaling: *const u8,
    grain_lut: *const [entry; GRAIN_WIDTH],
    bh: i32,
    row_num: i32,
    bitdepth_max: i32,
) {
    assert!(
        stride.unsigned_abs() % (FG_BLOCK_SIZE * core::mem::size_of::<pixel>()) == 0,
        "stride % (FG_BLOCK_SIZE * sizeof(pixel)) == 0"
    );
    if bh <= 0 || pw == 0 {
        return;
    }
    let bh = bh as usize;
    assert!(bh <= FG_BLOCK_SIZE);
    let pstride = px_stride(stride);
    assert!(bh <= 1 || pstride.unsigned_abs() >= pw);

    let mut dst_rows: [&mut [MaybeUninit<pixel>]; FG_BLOCK_SIZE] = core::array::from_fn(|y| {
        if y < bh {
            let row_off = (y as isize) * pstride;
            // SAFETY: caller guarantees `dst_row` is writable for `bh` non-overlapping
            // rows of `pw` samples spaced by `pstride`, disjoint from `src_row`.
            unsafe {
                core::slice::from_raw_parts_mut(
                    dst_row.offset(row_off).cast::<MaybeUninit<pixel>>(),
                    pw,
                )
            }
        } else {
            &mut []
        }
    });
    let src_rows: [&[pixel]; FG_BLOCK_SIZE] = core::array::from_fn(|y| {
        if y < bh {
            let row_off = (y as isize) * pstride;
            // SAFETY: caller guarantees `src_row` is readable for `bh` rows of `pw` samples.
            unsafe { core::slice::from_raw_parts(src_row.offset(row_off), pw) }
        } else {
            &[]
        }
    });
    let grain_rows: [&[entry]; GRAIN_HEIGHT] = core::array::from_fn(|y| {
        // SAFETY: caller guarantees `grain_lut` has `GRAIN_HEIGHT x GRAIN_WIDTH` initialized entries.
        unsafe { core::slice::from_raw_parts(grain_lut.add(y).cast::<entry>(), GRAIN_WIDTH) }
    });
    // SAFETY: caller guarantees `scaling` has `bitdepth_max + 1` initialized bytes
    // (1024 for 10-bit, 4096 for 12-bit).
    let scaling_slice =
        unsafe { core::slice::from_raw_parts(scaling, (bitdepth_max + 1) as usize) };
    // SAFETY: caller guarantees `data` points to a valid `Dav1dFilmGrainData`.
    let data_ref = unsafe { &*data };

    filmgrain::fgy_32x32xn(
        &mut dst_rows[..bh],
        &src_rows[..bh],
        data_ref,
        pw,
        scaling_slice,
        &grain_rows,
        row_num,
        bitdepth_max,
    );
}

/// # Safety
/// - `dst_row` and `src_row` must be disjoint and valid for `bh` rows of `pw`
///   samples spaced by signed `stride` bytes (`stride % 64 == 0`). `dst_row`
///   may be uninitialized on entry.
/// - `luma_row` must be disjoint from `dst_row` and readable for `(bh << sy)`
///   rows spaced by even signed `luma_stride` bytes, with at least `pw << sx`
///   initialized samples on each `(y << sy)`-th row.
/// - `scaling` must be readable for `bitdepth_max + 1` bytes.
/// - `grain_lut` must have its leading `chroma_h x chroma_w` sub-rectangle
///   initialized.
/// - `data` must point to a valid `Dav1dFilmGrainData`.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
unsafe fn fguv_32x32xn_c<const SX: usize, const SY: usize>(
    dst_row: *mut pixel,
    src_row: *const pixel,
    stride: isize,
    data: *const Dav1dFilmGrainData,
    pw: usize,
    scaling: *const u8,
    grain_lut: *const [entry; GRAIN_WIDTH],
    bh: i32,
    row_num: i32,
    luma_row: *const pixel,
    luma_stride: isize,
    uv: i32,
    is_id: i32,
    bitdepth_max: i32,
) {
    assert!(
        stride.unsigned_abs() % (FG_BLOCK_SIZE * core::mem::size_of::<pixel>()) == 0,
        "stride % (FG_BLOCK_SIZE * sizeof(pixel)) == 0"
    );
    if bh <= 0 || pw == 0 {
        return;
    }
    let bh = bh as usize;
    assert!(bh <= (FG_BLOCK_SIZE >> SY));
    let pstride = px_stride(stride);
    let luma_pstride = px_stride(luma_stride);
    assert!(bh <= 1 || pstride.unsigned_abs() >= pw);

    let mut dst_rows: [&mut [MaybeUninit<pixel>]; FG_BLOCK_SIZE] = core::array::from_fn(|y| {
        if y < bh {
            let row_off = (y as isize) * pstride;
            // SAFETY: caller guarantees `dst_row` is writable for `bh` non-overlapping
            // rows of `pw` samples spaced by `pstride`, disjoint from `src_row`/`luma_row`.
            unsafe {
                core::slice::from_raw_parts_mut(
                    dst_row.offset(row_off).cast::<MaybeUninit<pixel>>(),
                    pw,
                )
            }
        } else {
            &mut []
        }
    });
    let src_rows: [&[pixel]; FG_BLOCK_SIZE] = core::array::from_fn(|y| {
        if y < bh {
            let row_off = (y as isize) * pstride;
            // SAFETY: caller guarantees `src_row` is readable for `bh` rows of `pw` samples.
            unsafe { core::slice::from_raw_parts(src_row.offset(row_off), pw) }
        } else {
            &[]
        }
    });
    let luma_w = pw << SX;
    let luma_rows: [&[pixel]; FG_BLOCK_SIZE] = core::array::from_fn(|y| {
        if y < bh {
            let row_off = ((y << SY) as isize) * luma_pstride;
            // SAFETY: caller guarantees `luma_row` has `pw << SX` initialized samples
            // at every `(y << SY)`-th row.
            unsafe { core::slice::from_raw_parts(luma_row.offset(row_off), luma_w) }
        } else {
            &[]
        }
    });
    let chroma_w = if SX != 0 {
        SUB_GRAIN_WIDTH
    } else {
        GRAIN_WIDTH
    };
    let chroma_h = if SY != 0 {
        SUB_GRAIN_HEIGHT
    } else {
        GRAIN_HEIGHT
    };
    let grain_rows: [&[entry]; GRAIN_HEIGHT] = core::array::from_fn(|y| {
        if y < chroma_h {
            // SAFETY: caller guarantees `grain_lut` has `chroma_h x chroma_w` initialized entries.
            unsafe { core::slice::from_raw_parts(grain_lut.add(y).cast::<entry>(), chroma_w) }
        } else {
            &[]
        }
    });
    // SAFETY: caller guarantees `scaling` has `bitdepth_max + 1` initialized bytes.
    let scaling_slice =
        unsafe { core::slice::from_raw_parts(scaling, (bitdepth_max + 1) as usize) };
    // SAFETY: caller guarantees `data` points to a valid `Dav1dFilmGrainData`.
    let data_ref = unsafe { &*data };

    filmgrain::fguv_32x32xn::<pixel, MaybeUninit<pixel>, SX, SY>(
        &mut dst_rows[..bh],
        &src_rows[..bh],
        &luma_rows[..bh],
        data_ref,
        pw,
        scaling_slice,
        &grain_rows[..chroma_h],
        row_num,
        uv as usize,
        is_id != 0,
        bitdepth_max,
    );
}

unsafe extern "C" fn fguv_32x32xn_420_c(
    dst_row: *mut pixel,
    src_row: *const pixel,
    stride: isize,
    data: *const Dav1dFilmGrainData,
    pw: usize,
    scaling: *const u8,
    grain_lut: *const [entry; GRAIN_WIDTH],
    bh: i32,
    row_num: i32,
    luma_row: *const pixel,
    luma_stride: isize,
    uv_pl: i32,
    is_id: i32,
    bitdepth_max: i32,
) {
    // SAFETY: forwarded from C-ABI DSP caller with matching invariants.
    unsafe {
        fguv_32x32xn_c::<1, 1>(
            dst_row,
            src_row,
            stride,
            data,
            pw,
            scaling,
            grain_lut,
            bh,
            row_num,
            luma_row,
            luma_stride,
            uv_pl,
            is_id,
            bitdepth_max,
        );
    }
}

unsafe extern "C" fn fguv_32x32xn_422_c(
    dst_row: *mut pixel,
    src_row: *const pixel,
    stride: isize,
    data: *const Dav1dFilmGrainData,
    pw: usize,
    scaling: *const u8,
    grain_lut: *const [entry; GRAIN_WIDTH],
    bh: i32,
    row_num: i32,
    luma_row: *const pixel,
    luma_stride: isize,
    uv_pl: i32,
    is_id: i32,
    bitdepth_max: i32,
) {
    // SAFETY: forwarded from C-ABI DSP caller with matching invariants.
    unsafe {
        fguv_32x32xn_c::<1, 0>(
            dst_row,
            src_row,
            stride,
            data,
            pw,
            scaling,
            grain_lut,
            bh,
            row_num,
            luma_row,
            luma_stride,
            uv_pl,
            is_id,
            bitdepth_max,
        );
    }
}

unsafe extern "C" fn fguv_32x32xn_444_c(
    dst_row: *mut pixel,
    src_row: *const pixel,
    stride: isize,
    data: *const Dav1dFilmGrainData,
    pw: usize,
    scaling: *const u8,
    grain_lut: *const [entry; GRAIN_WIDTH],
    bh: i32,
    row_num: i32,
    luma_row: *const pixel,
    luma_stride: isize,
    uv_pl: i32,
    is_id: i32,
    bitdepth_max: i32,
) {
    // SAFETY: forwarded from C-ABI DSP caller with matching invariants.
    unsafe {
        fguv_32x32xn_c::<0, 0>(
            dst_row,
            src_row,
            stride,
            data,
            pw,
            scaling,
            grain_lut,
            bh,
            row_num,
            luma_row,
            luma_stride,
            uv_pl,
            is_id,
            bitdepth_max,
        );
    }
}

/// Initializes the 10/12-bit film grain DSP function table.
///
/// # Safety
/// `c` must point to a valid, writable `Dav1dFilmGrainDSPContext`.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_film_grain_dsp_init_16bpc(c: *mut Dav1dFilmGrainDSPContext) {
    // SAFETY: caller guarantees `c` is a valid mutable `Dav1dFilmGrainDSPContext`.
    let c = unsafe { &mut *c };
    c.generate_grain_y = Some(generate_grain_y_c);
    c.generate_grain_uv[(DAV1D_PIXEL_LAYOUT_I420 - 1) as usize] = Some(generate_grain_uv_420_c);
    c.generate_grain_uv[(DAV1D_PIXEL_LAYOUT_I422 - 1) as usize] = Some(generate_grain_uv_422_c);
    c.generate_grain_uv[(DAV1D_PIXEL_LAYOUT_I444 - 1) as usize] = Some(generate_grain_uv_444_c);
    c.fgy_32x32xn = Some(fgy_32x32xn_c);
    c.fguv_32x32xn[(DAV1D_PIXEL_LAYOUT_I420 - 1) as usize] = Some(fguv_32x32xn_420_c);
    c.fguv_32x32xn[(DAV1D_PIXEL_LAYOUT_I422 - 1) as usize] = Some(fguv_32x32xn_422_c);
    c.fguv_32x32xn[(DAV1D_PIXEL_LAYOUT_I444 - 1) as usize] = Some(fguv_32x32xn_444_c);
}
