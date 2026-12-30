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

//! Safe, bit-depth-generic film grain scaling and row-application orchestration.
//!
//! One implementation for both 8-bit and 10/12-bit content, replacing upstream's
//! duplicated `src/fg_apply_tmpl.c`. The C entry points are the thin wrappers in
//! `b8/fg_apply_tmpl.rs` and `b16/fg_apply_tmpl.rs`.

#![forbid(unsafe_code)]

use core::mem::MaybeUninit;

use crate::filmgrain::FG_BLOCK_SIZE;
use crate::types::{
    Dav1dFilmGrainData, Dav1dPixelLayout, DAV1D_PIXEL_LAYOUT_I400, DAV1D_PIXEL_LAYOUT_I420,
    DAV1D_PIXEL_LAYOUT_I444, SCALING_SIZE,
};

pub(crate) const MAX_SCALING_SIZE: usize = (SCALING_SIZE as usize) << 4;

/// Picture geometry required for preparing and applying film grain.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrameGeometry {
    pub width: usize,
    pub height: usize,
    pub layout: Dav1dPixelLayout,
    pub bpc: i32,
}

/// Callbacks supplied by the bit-depth-specific C-ABI shims to prepare film
/// grain tables and copy untouched planes.
pub(crate) trait PrepGrainBackend {
    fn generate_grain_y(&mut self, data: &Dav1dFilmGrainData);
    fn generate_grain_uv(&mut self, layout_idx: usize, uv: usize, data: &Dav1dFilmGrainData);
    fn write_scaling(&mut self, plane: usize, values: &[u8]);
    fn assert_luma_strides_equal(&self);
    fn assert_chroma_strides_equal(&self);
    fn copy_plane(&mut self, plane: usize, height: usize);
}

/// Callbacks supplied by the bit-depth-specific C-ABI shims to apply one
/// 32-pixel-tall film grain row strip.
pub(crate) trait ApplyGrainRowBackend {
    fn fgy_32x32xn(&mut self, row: usize, bh: usize, width: usize, data: &Dav1dFilmGrainData);
    fn pad_odd_luma_row(&mut self, row: usize, bh_uv: usize, ss_y: usize, width: usize);
    #[allow(clippy::too_many_arguments)]
    fn fguv_32x32xn(
        &mut self,
        layout_idx: usize,
        uv: usize,
        scaling_plane: usize,
        row: usize,
        bh_uv: usize,
        cpw: usize,
        ss_y: usize,
        is_identity: bool,
        data: &Dav1dFilmGrainData,
    );
}

/// Generates the piecewise-linear film grain scaling LUT for `bitdepth` (8, 10,
/// or 12) from `points` into `scaling[..1 << bitdepth]`.
pub(crate) fn generate_scaling(bitdepth: i32, points: &[[u8; 2]], scaling: &mut [u8]) {
    assert!(
        (8..=12).contains(&bitdepth),
        "unsupported film grain bit depth: {bitdepth}"
    );
    let shift_x = (bitdepth - 8) as usize;
    let scaling_size = 1usize << bitdepth;
    let scaling = &mut scaling[..scaling_size];

    if points.is_empty() {
        scaling.fill(0);
        return;
    }

    let first_x = usize::from(points[0][0]) << shift_x;
    scaling[..first_x].fill(points[0][1]);

    for seg in points.windows(2) {
        let bx = i32::from(seg[0][0]);
        let by = i32::from(seg[0][1]);
        let ex = i32::from(seg[1][0]);
        let ey = i32::from(seg[1][1]);
        let dx = ex - bx;
        let dy = ey - by;
        assert!(dx > 0, "film grain scaling points must strictly increase");
        let delta = dy * ((0x10000 + (dx >> 1)) / dx);
        let mut d = 0x8000i32;
        for x in 0..dx {
            scaling[((bx + x) as usize) << shift_x] = (by + (d >> 16)) as u8;
            d += delta;
        }
    }

    let last = points[points.len() - 1];
    let n = usize::from(last[0]) << shift_x;
    scaling[n..scaling_size].fill(last[1]);

    if shift_x > 0 {
        let pad = 1usize << shift_x;
        let rnd = (pad >> 1) as i32;
        for seg in points.windows(2) {
            let bx = usize::from(seg[0][0]) << shift_x;
            let ex = usize::from(seg[1][0]) << shift_x;
            let mut x = bx;
            while x < ex {
                let base = i32::from(scaling[x]);
                let range = i32::from(scaling[x + pad]) - base;
                let mut r = rnd;
                for n in 1..pad {
                    r += range;
                    scaling[x + n] = (base + (r >> shift_x)) as u8;
                }
                x += pad;
            }
        }
    }
}

/// Copies initialized scaling bytes into a potentially uninitialized buffer.
#[inline]
pub(crate) fn write_scaling_bytes(dst: &mut [MaybeUninit<u8>], src: &[u8]) {
    debug_assert_eq!(dst.len(), src.len());
    for (slot, &byte) in dst.iter_mut().zip(src) {
        slot.write(byte);
    }
}

/// Copies raw plane bytes (which may include uninitialized row padding).
#[inline]
pub(crate) fn copy_plane_bytes(dst: &mut [MaybeUninit<u8>], src: &[MaybeUninit<u8>]) {
    dst.copy_from_slice(src);
}

/// Replicates the last visible sample on an odd-width luma row into the
/// adjacent padding slot `row[w] = row[w - 1]`, preserving soundness even when
/// the padding slot is uninitialized on entry.
#[inline]
pub(crate) fn pad_odd_luma_edge<P: Copy>(row: &mut [MaybeUninit<P>]) {
    debug_assert!(row.len() >= 2);
    let last = row.len() - 1;
    row[last] = row[last - 1];
}

/// Computes the lowest-addressed byte offset relative to `data[plane]` and the
/// total byte count for a plane of `height` rows with signed byte `stride`.
///
/// For negative strides, row 0 sits at the highest address and row `height - 1`
/// sits at `(height - 1) * stride`, so the returned offset never steps before
/// the start of the allocation.
#[inline]
pub(crate) fn plane_byte_span(height: usize, stride: isize) -> Option<(isize, usize)> {
    if height == 0 || stride == 0 {
        return None;
    }
    let abs_stride = stride.unsigned_abs();
    let len = height.checked_mul(abs_stride)?;
    let start_off = if stride < 0 {
        let rows_minus_one = isize::try_from(height - 1).ok()?;
        rows_minus_one.checked_mul(stride)?
    } else {
        0
    };
    Some((start_off, len))
}

/// Computes the pixel offset for grain row `row` with `block_height` pixels per
/// row strip and signed pixel stride `px_stride`, widening to `isize` before
/// multiplying.
#[inline]
pub(crate) fn row_pixel_offset(row: usize, block_height: usize, px_stride: isize) -> isize {
    let row_px = (row as isize)
        .checked_mul(block_height as isize)
        .expect("grain row pixel index overflow");
    row_px
        .checked_mul(px_stride)
        .expect("grain row stride offset overflow")
}

/// Number of 32-pixel-tall film grain row strips needed to cover `height`.
#[inline]
pub(crate) fn grain_row_count(height: usize) -> usize {
    height.div_ceil(FG_BLOCK_SIZE)
}

/// Prepares the grain LUTs and scaling tables and copies any planes without
/// film grain from `in` to `out`.
pub(crate) fn prep_grain(
    geom: FrameGeometry,
    data: &Dav1dFilmGrainData,
    backend: &mut impl PrepGrainBackend,
) {
    backend.generate_grain_y(data);
    if geom.layout != DAV1D_PIXEL_LAYOUT_I400 {
        let layout_idx = (geom.layout - 1) as usize;
        if data.num_uv_points[0] != 0 || data.chroma_scaling_from_luma != 0 {
            backend.generate_grain_uv(layout_idx, 0, data);
        }
        if data.num_uv_points[1] != 0 || data.chroma_scaling_from_luma != 0 {
            backend.generate_grain_uv(layout_idx, 1, data);
        }
    }

    let scaling_size = 1usize << geom.bpc;
    let mut scaling_buf = [0u8; MAX_SCALING_SIZE];
    if data.num_y_points != 0 || data.chroma_scaling_from_luma != 0 {
        let num = data.num_y_points as usize;
        generate_scaling(geom.bpc, &data.y_points[..num], &mut scaling_buf);
        backend.write_scaling(0, &scaling_buf[..scaling_size]);
    }
    if data.num_uv_points[0] != 0 {
        let num = data.num_uv_points[0] as usize;
        generate_scaling(geom.bpc, &data.uv_points[0][..num], &mut scaling_buf);
        backend.write_scaling(1, &scaling_buf[..scaling_size]);
    }
    if data.num_uv_points[1] != 0 {
        let num = data.num_uv_points[1] as usize;
        generate_scaling(geom.bpc, &data.uv_points[1][..num], &mut scaling_buf);
        backend.write_scaling(2, &scaling_buf[..scaling_size]);
    }

    backend.assert_luma_strides_equal();
    if data.num_y_points == 0 {
        backend.copy_plane(0, geom.height);
    }

    if geom.layout != DAV1D_PIXEL_LAYOUT_I400 && data.chroma_scaling_from_luma == 0 {
        backend.assert_chroma_strides_equal();
        let ss_ver = usize::from(geom.layout == DAV1D_PIXEL_LAYOUT_I420);
        let chroma_h = (geom.height + ss_ver) >> ss_ver;
        if data.num_uv_points[0] == 0 {
            backend.copy_plane(1, chroma_h);
        }
        if data.num_uv_points[1] == 0 {
            backend.copy_plane(2, chroma_h);
        }
    }
}

/// Applies film grain to one 32-pixel-tall row strip `row` across Y and (if
/// enabled) U/V planes.
pub(crate) fn apply_grain_row(
    geom: FrameGeometry,
    data: &Dav1dFilmGrainData,
    is_identity: bool,
    row: usize,
    backend: &mut impl ApplyGrainRowBackend,
) {
    let ss_y = usize::from(geom.layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_x = usize::from(geom.layout != DAV1D_PIXEL_LAYOUT_I444);
    let cpw = (geom.width + ss_x) >> ss_x;
    let remaining_h = geom.height.saturating_sub(row * FG_BLOCK_SIZE);
    let bh_y = remaining_h.min(FG_BLOCK_SIZE);

    if data.num_y_points != 0 {
        backend.fgy_32x32xn(row, bh_y, geom.width, data);
    }

    if data.num_uv_points[0] == 0
        && data.num_uv_points[1] == 0
        && data.chroma_scaling_from_luma == 0
    {
        return;
    }

    let bh_uv = (bh_y + ss_y) >> ss_y;
    if (geom.width & ss_x) != 0 {
        backend.pad_odd_luma_row(row, bh_uv, ss_y, geom.width);
    }

    let layout_idx = (geom.layout - 1) as usize;
    if data.chroma_scaling_from_luma != 0 {
        for uv in 0..2 {
            backend.fguv_32x32xn(layout_idx, uv, 0, row, bh_uv, cpw, ss_y, is_identity, data);
        }
    } else {
        for uv in 0..2 {
            if data.num_uv_points[uv] != 0 {
                backend.fguv_32x32xn(
                    layout_idx,
                    uv,
                    1 + uv,
                    row,
                    bh_uv,
                    cpw,
                    ss_y,
                    is_identity,
                    data,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_scaling_empty_single_and_piecewise_8_10_12bit() {
        // Empty points zero-fill the entire bitdepth range.
        for bpc in [8, 10, 12] {
            let sz = 1usize << bpc;
            let mut scaling = vec![0xaa; sz];
            generate_scaling(bpc, &[], &mut scaling);
            assert!(scaling.iter().all(|&b| b == 0));
        }

        // Single point fills constant value across the full range.
        for bpc in [8, 10, 12] {
            let sz = 1usize << bpc;
            let mut scaling = vec![0; sz];
            generate_scaling(bpc, &[[42, 137]], &mut scaling);
            assert!(scaling.iter().all(|&b| b == 137));
        }

        // Piecewise linear endpoints and high-bitdepth sub-step interpolation.
        let pts = [[10u8, 20u8], [110, 220], [200, 100]];
        let mut s8 = [0u8; 256];
        generate_scaling(8, &pts, &mut s8);
        assert!(s8[..10].iter().all(|&v| v == 20));
        assert_eq!(s8[10], 20);
        assert_eq!(s8[60], 120);
        assert_eq!(s8[110], 220);
        assert_eq!(s8[200], 100);
        assert!(s8[200..].iter().all(|&v| v == 100));

        for bpc in [10, 12] {
            let shift = (bpc - 8) as usize;
            let sz = 1usize << bpc;
            let mut s = vec![0u8; sz];
            generate_scaling(bpc, &pts, &mut s);
            // Anchor points match 8-bit scaling exactly.
            for x in 0..256usize {
                assert_eq!(s[x << shift], s8[x], "anchor mismatch at {x} for {bpc}-bit");
            }
            // Monotonic interpolation between adjacent anchors.
            let pad = 1usize << shift;
            for x in 10..110usize {
                let lo = s[x << shift];
                let hi = s[(x + 1) << shift];
                for k in 1..pad {
                    let v = s[(x << shift) + k];
                    assert!(
                        v >= lo.min(hi) && v <= lo.max(hi),
                        "interpolated value {v} outside [{lo}, {hi}]"
                    );
                }
            }
        }
    }

    #[test]
    fn plane_byte_span_and_row_pixel_offset_handle_negative_strides() {
        assert_eq!(plane_byte_span(0, 64), None);
        assert_eq!(plane_byte_span(0, -64), None);
        assert_eq!(plane_byte_span(4, 0), None);
        assert_eq!(plane_byte_span(4, 64), Some((0, 256)));
        assert_eq!(plane_byte_span(1, -64), Some((0, 64)));
        assert_eq!(plane_byte_span(4, -64), Some((-192, 256)));

        assert_eq!(row_pixel_offset(0, 32, -128), 0);
        assert_eq!(row_pixel_offset(3, 32, -128), -12288);
        assert_eq!(row_pixel_offset(3, 16, -64), -3072);
        // Large row index widens to isize before multiplying.
        let large_row = 1usize << 20;
        assert_eq!(
            row_pixel_offset(large_row, 32, -64),
            -(large_row as isize) * 32 * 64
        );
    }

    #[test]
    fn grain_row_count_rounds_up() {
        assert_eq!(grain_row_count(0), 0);
        assert_eq!(grain_row_count(1), 1);
        assert_eq!(grain_row_count(32), 1);
        assert_eq!(grain_row_count(33), 2);
        assert_eq!(grain_row_count(64), 2);
        assert_eq!(grain_row_count(65), 3);
    }
}
