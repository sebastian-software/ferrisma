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

// Ported from upstream/aom/av1/encoder/extend.c.

use core::mem::MaybeUninit;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::platform::c_assert;
use crate::types::*;

/// Frame border widths (in pixels) for luma and chroma planes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrameBorders {
    pub et_y: i32,
    pub el_y: i32,
    pub eb_y: i32,
    pub er_y: i32,
    pub et_uv: i32,
    pub el_uv: i32,
    pub eb_uv: i32,
    pub er_uv: i32,
}

/// Computes the luma and chroma border extension sizes for `av1_copy_and_extend_frame`.
#[inline]
pub(crate) fn compute_frame_borders(
    y_crop_width: i32,
    y_crop_height: i32,
    border: i32,
    subsampling_x: i32,
    subsampling_y: i32,
) -> FrameBorders {
    let et_y = border;
    let el_y = border;
    let aligned_w = (y_crop_width + ((1 << 6) - 1)) & !((1 << 6) - 1);
    let er_y = (y_crop_width + border).max(aligned_w) - y_crop_width;
    let aligned_h = (y_crop_height + ((1 << 6) - 1)) & !((1 << 6) - 1);
    let eb_y = (y_crop_height + border).max(aligned_h) - y_crop_height;
    FrameBorders {
        et_y,
        el_y,
        eb_y,
        er_y,
        et_uv: et_y >> subsampling_y,
        el_uv: el_y >> subsampling_x,
        eb_uv: eb_y >> subsampling_y,
        er_uv: er_y >> subsampling_x,
    }
}

/// Copies a single source row into a `MaybeUninit` destination row while
/// replicating the left and right border pixels.
#[inline]
fn copy_and_extend_row<T: Copy>(
    src: &[T],
    dst: &mut [MaybeUninit<T>],
    w: usize,
    extend_left: usize,
    extend_right: usize,
    chroma_step: usize,
) {
    let left_val = src[0];
    let right_val = src[(w - 1) * chroma_step];
    dst[..extend_left].fill(MaybeUninit::new(left_val));
    let mid = &mut dst[extend_left..extend_left + w];
    if chroma_step == 1 {
        for (slot, &val) in mid.iter_mut().zip(&src[..w]) {
            slot.write(val);
        }
    } else {
        for (j, slot) in mid.iter_mut().enumerate() {
            slot.write(src[j * chroma_step]);
        }
    }
    dst[extend_left + w..extend_left + w + extend_right].fill(MaybeUninit::new(right_val));
}

/// Safe slice-based plane copy and border extension supporting both positive
/// and negative signed row strides (`isize`) and uninitialized destination buffers.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn copy_and_extend_plane_slice<T: Copy>(
    src: &[T],
    src_origin: usize,
    src_pitch: isize,
    dst: &mut [MaybeUninit<T>],
    dst_origin: usize,
    dst_pitch: isize,
    w: usize,
    h: usize,
    extend_top: usize,
    extend_left: usize,
    extend_bottom: usize,
    extend_right: usize,
    chroma_step: usize,
) {
    if w == 0 || h == 0 {
        return;
    }
    let linesize = extend_left + extend_right + w;
    assert!(linesize <= dst_pitch.unsigned_abs());
    let src_row_len = if chroma_step == 1 {
        w
    } else {
        (w - 1) * chroma_step + 1
    };

    for row in 0..h {
        let src_start = src_origin
            .checked_add_signed(row as isize * src_pitch)
            .expect("source row start within slice");
        let dst_start = dst_origin
            .checked_add_signed(row as isize * dst_pitch - extend_left as isize)
            .expect("destination row start within slice");
        copy_and_extend_row(
            &src[src_start..src_start + src_row_len],
            &mut dst[dst_start..dst_start + linesize],
            w,
            extend_left,
            extend_right,
            chroma_step,
        );
    }

    let top_src_start = dst_origin
        .checked_add_signed(-(extend_left as isize))
        .expect("top source row start within slice");
    for r in 0..extend_top {
        let dst_start = dst_origin
            .checked_add_signed(
                (r as isize - extend_top as isize) * dst_pitch - extend_left as isize,
            )
            .expect("top border row start within slice");
        dst.copy_within(top_src_start..top_src_start + linesize, dst_start);
    }

    let bot_src_start = dst_origin
        .checked_add_signed((h as isize - 1) * dst_pitch - extend_left as isize)
        .expect("bottom source row start within slice");
    for r in 0..extend_bottom {
        let dst_start = dst_origin
            .checked_add_signed((h as isize + r as isize) * dst_pitch - extend_left as isize)
            .expect("bottom border row start within slice");
        dst.copy_within(bot_src_start..bot_src_start + linesize, dst_start);
    }
}

// SAFETY: `src` must be valid for `h` rows separated by `src_pitch` elements
// with `(w - 1) * chroma_step + 1` initialized elements per row; `dst` must be
// valid for rows `-extend_top..h + extend_bottom` separated by `dst_pitch`
// elements with `[-extend_left..w + extend_right]` writable per row, non-aliasing
// with `src`, and `extend_left + w + extend_right <= dst_pitch`.
#[allow(clippy::too_many_arguments)]
unsafe fn copy_and_extend_plane_raw<T: Copy>(
    src: *const T,
    src_pitch: i32,
    dst: *mut T,
    dst_pitch: i32,
    w: i32,
    h: i32,
    extend_top: i32,
    extend_left: i32,
    extend_bottom: i32,
    extend_right: i32,
    chroma_step: i32,
    assert_line: u32,
    assert_fn: &'static core::ffi::CStr,
) {
    let linesize = extend_left + extend_right + w;
    if w <= 0 || h <= 0 {
        c_assert!(
            linesize <= dst_pitch,
            c"linesize <= dst_pitch",
            c"upstream/aom/av1/encoder/extend.c",
            assert_line,
            assert_fn
        );
        return;
    }

    let w_usize = w as usize;
    let h_usize = h as usize;
    let el = extend_left as usize;
    let er = extend_right as usize;
    let et = extend_top as usize;
    let eb = extend_bottom as usize;
    let step = chroma_step as usize;
    let linesize_usize = linesize as usize;
    let src_row_len = if step == 1 {
        w_usize
    } else {
        (w_usize - 1) * step + 1
    };
    let src_pitch_isize = src_pitch as isize;
    let dst_pitch_isize = dst_pitch as isize;

    for row in 0..h_usize {
        let src_row_ptr = src.offset(row as isize * src_pitch_isize);
        let dst_row_ptr = dst
            .offset(row as isize * dst_pitch_isize - el as isize)
            .cast::<MaybeUninit<T>>();
        let src_row = core::slice::from_raw_parts(src_row_ptr, src_row_len);
        let dst_row = core::slice::from_raw_parts_mut(dst_row_ptr, linesize_usize);
        copy_and_extend_row(src_row, dst_row, w_usize, el, er, step);
    }

    c_assert!(
        linesize <= dst_pitch,
        c"linesize <= dst_pitch",
        c"upstream/aom/av1/encoder/extend.c",
        assert_line,
        assert_fn
    );

    let top_src_row = core::slice::from_raw_parts(
        dst.offset(-(el as isize)).cast::<MaybeUninit<T>>(),
        linesize_usize,
    );
    for r in 0..et {
        let dst_row_ptr = dst
            .offset((r as isize - et as isize) * dst_pitch_isize - el as isize)
            .cast::<MaybeUninit<T>>();
        let dst_row = core::slice::from_raw_parts_mut(dst_row_ptr, linesize_usize);
        dst_row.copy_from_slice(top_src_row);
    }

    let bot_src_row = core::slice::from_raw_parts(
        dst.offset((h_usize as isize - 1) * dst_pitch_isize - el as isize)
            .cast::<MaybeUninit<T>>(),
        linesize_usize,
    );
    for r in 0..eb {
        let dst_row_ptr = dst
            .offset((h_usize as isize + r as isize) * dst_pitch_isize - el as isize)
            .cast::<MaybeUninit<T>>();
        let dst_row = core::slice::from_raw_parts_mut(dst_row_ptr, linesize_usize);
        dst_row.copy_from_slice(bot_src_row);
    }
}

// SAFETY: `src` and `dst` must point to valid, non-aliasing `YV12_BUFFER_CONFIG`
// frame descriptors whose plane buffers satisfy the dimensions, strides, border
// margins, and high-bitdepth encoding (`CONVERT_TO_SHORTPTR`) implied by their
// metadata fields.
pub unsafe extern "C-unwind" fn av1_copy_and_extend_frame(
    src: *const YV12_BUFFER_CONFIG,
    dst: *mut YV12_BUFFER_CONFIG,
) {
    let src_ref = &*src;
    let dst_ref = &*dst;
    let y_crop_w = src_ref.c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let y_crop_h = src_ref.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let uv_crop_w = src_ref.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width;
    let uv_crop_h = src_ref.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height;
    let borders = compute_frame_borders(
        y_crop_w,
        y_crop_h,
        dst_ref.border,
        src_ref.subsampling_x,
        src_ref.subsampling_y,
    );

    let src_y_stride = src_ref.c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let dst_y_stride = dst_ref.c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let src_uv_stride = src_ref.c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    let dst_uv_stride = dst_ref.c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    let src_y = src_ref.c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let dst_y = dst_ref.c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let src_u = src_ref.c2rust_unnamed_4.c2rust_unnamed.u_buffer;
    let dst_u = dst_ref.c2rust_unnamed_4.c2rust_unnamed.u_buffer;
    let src_v = src_ref.c2rust_unnamed_4.c2rust_unnamed.v_buffer;
    let dst_v = dst_ref.c2rust_unnamed_4.c2rust_unnamed.v_buffer;
    let is_highbd = src_ref.flags & YV12_FLAG_HIGHBITDEPTH != 0;
    let monochrome = src_ref.monochrome != 0;

    if is_highbd {
        copy_and_extend_plane_raw::<u16>(
            CONVERT_TO_SHORTPTR(src_y),
            src_y_stride,
            CONVERT_TO_SHORTPTR(dst_y),
            dst_y_stride,
            y_crop_w,
            y_crop_h,
            borders.et_y,
            borders.el_y,
            borders.eb_y,
            borders.er_y,
            1,
            100,
            c"highbd_copy_and_extend_plane",
        );
        if !monochrome {
            copy_and_extend_plane_raw::<u16>(
                CONVERT_TO_SHORTPTR(src_u),
                src_uv_stride,
                CONVERT_TO_SHORTPTR(dst_u),
                dst_uv_stride,
                uv_crop_w,
                uv_crop_h,
                borders.et_uv,
                borders.el_uv,
                borders.eb_uv,
                borders.er_uv,
                1,
                100,
                c"highbd_copy_and_extend_plane",
            );
            copy_and_extend_plane_raw::<u16>(
                CONVERT_TO_SHORTPTR(src_v),
                src_uv_stride,
                CONVERT_TO_SHORTPTR(dst_v),
                dst_uv_stride,
                uv_crop_w,
                uv_crop_h,
                borders.et_uv,
                borders.el_uv,
                borders.eb_uv,
                borders.er_uv,
                1,
                100,
                c"highbd_copy_and_extend_plane",
            );
        }
        return;
    }

    copy_and_extend_plane_raw::<u8>(
        src_y,
        src_y_stride,
        dst_y,
        dst_y_stride,
        y_crop_w,
        y_crop_h,
        borders.et_y,
        borders.el_y,
        borders.eb_y,
        borders.er_y,
        1,
        56,
        c"copy_and_extend_plane",
    );
    if !monochrome {
        let chroma_step = if !src_v.is_null() { 1 } else { 2 };
        let src_v_buffer = if !src_v.is_null() {
            src_v
        } else {
            src_u.offset(1)
        };
        copy_and_extend_plane_raw::<u8>(
            src_u,
            src_uv_stride,
            dst_u,
            dst_uv_stride,
            uv_crop_w,
            uv_crop_h,
            borders.et_uv,
            borders.el_uv,
            borders.eb_uv,
            borders.er_uv,
            chroma_step,
            56,
            c"copy_and_extend_plane",
        );
        copy_and_extend_plane_raw::<u8>(
            src_v_buffer,
            src_uv_stride,
            dst_v,
            dst_uv_stride,
            uv_crop_w,
            uv_crop_h,
            borders.et_uv,
            borders.el_uv,
            borders.eb_uv,
            borders.er_uv,
            chroma_step,
            56,
            c"copy_and_extend_plane",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_frame_borders_handles_alignment_and_subsampling() {
        // 70x50 with border 16: aligned_w = 128 -> er_y = 58; aligned_h = 64 -> eb_y = 16
        let b = compute_frame_borders(70, 50, 16, 1, 1);
        assert_eq!(b.et_y, 16);
        assert_eq!(b.el_y, 16);
        assert_eq!(b.er_y, 58);
        assert_eq!(b.eb_y, 16);
        assert_eq!(b.et_uv, 8);
        assert_eq!(b.el_uv, 8);
        assert_eq!(b.er_uv, 29);
        assert_eq!(b.eb_uv, 8);

        // 64x64 with border 32 (4:4:4): all borders equal 32
        let b2 = compute_frame_borders(64, 64, 32, 0, 0);
        assert_eq!(
            b2,
            FrameBorders {
                et_y: 32,
                el_y: 32,
                eb_y: 32,
                er_y: 32,
                et_uv: 32,
                el_uv: 32,
                eb_uv: 32,
                er_uv: 32,
            }
        );
    }

    #[test]
    fn copy_and_extend_plane_slice_8bit_positive_and_negative_strides() {
        let w = 4_usize;
        let h = 3_usize;
        let (et, el, eb, er) = (2, 3, 2, 4);
        let dst_stride = 16_usize;
        let total_h = et + h + eb;

        // Source 3x4 with distinct values
        let src: [u8; 12] = [10, 11, 12, 13, 20, 21, 22, 23, 30, 31, 32, 33];

        // Positive src_pitch & dst_pitch into uninitialized buffer
        let mut dst = vec![MaybeUninit::<u8>::uninit(); total_h * dst_stride];
        let dst_origin = et * dst_stride + el;
        copy_and_extend_plane_slice(
            &src,
            0,
            w as isize,
            &mut dst,
            dst_origin,
            dst_stride as isize,
            w,
            h,
            et,
            el,
            eb,
            er,
            1,
        );
        for r in 0..total_h {
            let src_r = r.saturating_sub(et).min(h - 1);
            for c in 0..(el + w + er) {
                let src_c = c.saturating_sub(el).min(w - 1);
                let got = unsafe { dst[r * dst_stride + c].assume_init() };
                assert_eq!(got, src[src_r * w + src_c], "pos mismatch at ({r}, {c})");
            }
        }

        // Negative src_pitch (bottom-up source) & negative dst_pitch:
        // row `-et` lands at `dst_origin_neg + et * dst_stride`, and
        // row `h + eb - 1` lands at `dst_origin_neg - (h + eb - 1) * dst_stride`.
        let mut dst_neg = vec![MaybeUninit::<u8>::uninit(); total_h * dst_stride];
        let src_origin_neg = (h - 1) * w;
        let dst_origin_neg = (h + eb - 1) * dst_stride + el;
        copy_and_extend_plane_slice(
            &src,
            src_origin_neg,
            -(w as isize),
            &mut dst_neg,
            dst_origin_neg,
            -(dst_stride as isize),
            w,
            h,
            et,
            el,
            eb,
            er,
            1,
        );
        for r in -(et as isize)..(h + eb) as isize {
            let logical_src_r = r.clamp(0, (h - 1) as isize) as usize;
            let orig_src_r = (h - 1) - logical_src_r;
            let dst_row_base =
                (dst_origin_neg as isize + r * -(dst_stride as isize) - el as isize) as usize;
            for c in 0..(el + w + er) {
                let src_c = c.saturating_sub(el).min(w - 1);
                let got = unsafe { dst_neg[dst_row_base + c].assume_init() };
                assert_eq!(
                    got,
                    src[orig_src_r * w + src_c],
                    "neg mismatch at ({r}, {c})"
                );
            }
        }
    }

    #[test]
    fn copy_and_extend_plane_raw_interleaved_nv12_and_highbd_10_12bit() {
        // Interleaved UV (chroma_step = 2) directly through production `copy_and_extend_plane_raw`
        let uv_packed: [u8; 12] = [1, 101, 2, 102, 3, 103, 4, 104, 5, 105, 6, 106];
        let mut dst_u = vec![MaybeUninit::<u8>::uninit(); 5 * 8];
        let mut dst_v = vec![MaybeUninit::<u8>::uninit(); 5 * 8];
        unsafe {
            copy_and_extend_plane_raw::<u8>(
                uv_packed.as_ptr(),
                6,
                dst_u.as_mut_ptr().add(8 + 2).cast::<u8>(),
                8,
                3,
                2,
                1,
                2,
                2,
                2,
                2,
                56,
                c"copy_and_extend_plane",
            );
            copy_and_extend_plane_raw::<u8>(
                uv_packed.as_ptr().add(1),
                6,
                dst_v.as_mut_ptr().add(8 + 2).cast::<u8>(),
                8,
                3,
                2,
                1,
                2,
                2,
                2,
                2,
                56,
                c"copy_and_extend_plane",
            );
        }
        for r in 0_usize..5 {
            let sr = r.saturating_sub(1).min(1);
            for c in 0_usize..7 {
                let sc = c.saturating_sub(2).min(2);
                let got_u = unsafe { dst_u[r * 8 + c].assume_init() };
                let got_v = unsafe { dst_v[r * 8 + c].assume_init() };
                assert_eq!(got_u, uv_packed[sr * 6 + sc * 2]);
                assert_eq!(got_v, uv_packed[sr * 6 + sc * 2 + 1]);
            }
        }

        // 10-bit and 12-bit (`u16`) with negative source pitch via production `copy_and_extend_plane_raw`
        let src16: [u16; 6] = [100, 512, 1023, 2048, 3072, 4095];
        let mut dst16 = vec![MaybeUninit::<u16>::uninit(); 4 * 8];
        unsafe {
            copy_and_extend_plane_raw::<u16>(
                src16.as_ptr().add(3),
                -3,
                dst16.as_mut_ptr().add(8 + 2).cast::<u16>(),
                8,
                3,
                2,
                1,
                2,
                1,
                2,
                1,
                100,
                c"highbd_copy_and_extend_plane",
            );
        }
        let expected_rows: [[u16; 7]; 4] = [
            [2048, 2048, 2048, 3072, 4095, 4095, 4095],
            [2048, 2048, 2048, 3072, 4095, 4095, 4095],
            [100, 100, 100, 512, 1023, 1023, 1023],
            [100, 100, 100, 512, 1023, 1023, 1023],
        ];
        for (r, exp_row) in expected_rows.iter().enumerate() {
            for (c, &exp) in exp_row.iter().enumerate() {
                let got = unsafe { dst16[r * 8 + c].assume_init() };
                assert_eq!(got, exp, "12-bit mismatch at ({r}, {c})");
            }
        }

        // Also exercise positive-stride 10-bit `u16` via `copy_and_extend_plane_raw`
        let mut dst16_pos = vec![MaybeUninit::<u16>::uninit(); 4 * 8];
        unsafe {
            copy_and_extend_plane_raw::<u16>(
                src16.as_ptr(),
                3,
                dst16_pos.as_mut_ptr().add(8 + 2).cast::<u16>(),
                8,
                3,
                2,
                1,
                2,
                1,
                2,
                1,
                100,
                c"highbd_copy_and_extend_plane",
            );
        }
        let expected_pos: [[u16; 7]; 4] = [
            [100, 100, 100, 512, 1023, 1023, 1023],
            [100, 100, 100, 512, 1023, 1023, 1023],
            [2048, 2048, 2048, 3072, 4095, 4095, 4095],
            [2048, 2048, 2048, 3072, 4095, 4095, 4095],
        ];
        for (r, exp_row) in expected_pos.iter().enumerate() {
            for (c, &exp) in exp_row.iter().enumerate() {
                let got = unsafe { dst16_pos[r * 8 + c].assume_init() };
                assert_eq!(got, exp, "10-bit pos mismatch at ({r}, {c})");
            }
        }
    }

    #[test]
    fn av1_copy_and_extend_frame_lowbd_and_negative_src_stride() {
        let mut src_y = [0_u8; 4 * 4];
        for (i, p) in src_y.iter_mut().enumerate() {
            *p = (i as u8) + 10;
        }
        let mut dst_y = vec![0_u8; 96 * 96];
        let mut src_cfg: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        let mut dst_cfg: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };

        src_cfg.monochrome = 1;
        src_cfg.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = 4;
        src_cfg.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = 4;
        // Negative source stride pointing at the last row
        src_cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = -4;
        src_cfg.c2rust_unnamed_4.c2rust_unnamed.y_buffer = unsafe { src_y.as_mut_ptr().add(12) };

        dst_cfg.border = 8;
        dst_cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = 96;
        dst_cfg.c2rust_unnamed_4.c2rust_unnamed.y_buffer =
            unsafe { dst_y.as_mut_ptr().add(8 * 96 + 8) };

        unsafe { av1_copy_and_extend_frame(&src_cfg, &mut dst_cfg) };

        // Top-left border pixel should match bottom-left of src_y (index 12 -> 22)
        assert_eq!(dst_y[0], 22);
        // First active row (row 8, cols 8..12) should be [22, 23, 24, 25]
        assert_eq!(&dst_y[8 * 96 + 8..8 * 96 + 12], &[22, 23, 24, 25]);
        // Fourth active row (row 11, cols 8..12) should be [10, 11, 12, 13]
        assert_eq!(&dst_y[11 * 96 + 8..11 * 96 + 12], &[10, 11, 12, 13]);
        // Right border of row 11 should replicate 13
        assert_eq!(dst_y[11 * 96 + 12], 13);
    }
}
