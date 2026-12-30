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

//! Collects the reconstructed neighbors that the intra predictors read.
//!
//! One safe `#![forbid(unsafe_code)]` implementation for both pixel sizes of
//! upstream's `src/ipred_prepare_tmpl.c`, called directly by `recon_dsp.rs`.

#![forbid(unsafe_code)]

use core::ffi::{c_int, c_uint};
use core::mem::MaybeUninit;

/// `enum IntraPredMode` of upstream's `levels.h`. The coded mode and the
/// implemented predictor share one numbering, in which 3 to 8 have two meanings.
pub type IntraPredMode = c_uint;

const DC_PRED: IntraPredMode = 0;
const VERT_PRED: IntraPredMode = 1;
const HOR_PRED: IntraPredMode = 2;
const LEFT_DC_PRED: IntraPredMode = 3;
const TOP_DC_PRED: IntraPredMode = 4;
const DC_128_PRED: IntraPredMode = 5;
const Z1_PRED: IntraPredMode = 6;
const Z2_PRED: IntraPredMode = 7;
const Z3_PRED: IntraPredMode = 8;
/// Last coded directional mode, the same number as [`Z3_PRED`].
const VERT_LEFT_PRED: IntraPredMode = 8;
const SMOOTH_PRED: IntraPredMode = 9;
const SMOOTH_V_PRED: IntraPredMode = 10;
const SMOOTH_H_PRED: IntraPredMode = 11;
const PAETH_PRED: IntraPredMode = 12;
const FILTER_PRED: IntraPredMode = 13;

/// `enum EdgeFlags` of upstream's `intra_edge.h`.
pub type EdgeFlags = c_uint;

const EDGE_I444_TOP_HAS_RIGHT: EdgeFlags = 1;
const EDGE_I444_LEFT_HAS_BOTTOM: EdgeFlags = 8;

/// Base angle of the coded modes `VERT_PRED..=VERT_LEFT_PRED`.
const BASE_ANGLES: [u8; 8] = [90, 180, 45, 135, 113, 157, 203, 67];

/// The neighbors that a predictor reads.
#[derive(Clone, Copy, Default)]
struct Neighbors {
    left: bool,
    top: bool,
    top_left: bool,
    top_right: bool,
    bottom_left: bool,
}

impl Neighbors {
    fn read_by(mode: IntraPredMode) -> Self {
        let none = Self::default();
        match mode {
            DC_128_PRED => none,
            VERT_PRED | TOP_DC_PRED => Self { top: true, ..none },
            HOR_PRED | LEFT_DC_PRED => Self { left: true, ..none },
            DC_PRED | SMOOTH_PRED | SMOOTH_V_PRED | SMOOTH_H_PRED => Self {
                left: true,
                top: true,
                ..none
            },
            Z1_PRED => Self {
                top: true,
                top_left: true,
                top_right: true,
                ..none
            },
            Z3_PRED => Self {
                left: true,
                top_left: true,
                bottom_left: true,
                ..none
            },
            Z2_PRED | PAETH_PRED | FILTER_PRED => Self {
                left: true,
                top: true,
                top_left: true,
                ..none
            },
            _ => unreachable!("invalid intra prediction mode {mode}"),
        }
    }
}

/// A picture sample: `u8` for 8-bit content, `u16` for 10-bit and 12-bit.
pub trait Pixel: Copy + Into<c_int> {
    /// Narrows a value that the caller keeps inside the sample range.
    fn from_int(value: c_int) -> Self;
}

impl Pixel for u8 {
    fn from_int(value: c_int) -> Self {
        value as u8
    }
}

impl Pixel for u16 {
    fn from_int(value: c_int) -> Self {
        value as u16
    }
}

/// Output slot for [`prepare`]: implemented for both initialized `P` slices
/// and [`MaybeUninit<P>`] scratch buffers.
pub trait EdgeSlot<P: Copy> {
    fn write_sample(&mut self, value: P);
}

impl<P: Copy> EdgeSlot<P> for P {
    #[inline(always)]
    fn write_sample(&mut self, value: P) {
        *self = value;
    }
}

impl<P: Copy> EdgeSlot<P> for MaybeUninit<P> {
    #[inline(always)]
    fn write_sample(&mut self, value: P) {
        self.write(value);
    }
}

/// Position and size of a transform block in units of four samples, and the
/// availability of its neighbors.
#[derive(Clone, Copy)]
pub struct Block {
    pub x: c_int,
    pub y: c_int,
    /// Exclusive end of the tile in the same units.
    pub tile_width: c_int,
    pub tile_height: c_int,
    pub width: c_int,
    pub height: c_int,
    pub have_left: bool,
    pub have_top: bool,
    pub edge_flags: EdgeFlags,
}

/// Safe read-only view of the reconstructed neighbors of a transform block.
pub trait NeighborSource<P: Pixel> {
    /// Returns a contiguous slice of `len` samples on the row above the block
    /// (from the prefilter top edge when on a superblock boundary, otherwise
    /// row `-1` of the plane), starting `col_offset` samples to the right of
    /// the block's left edge.
    ///
    /// Only called when [`Block::have_top`] is `true`.
    fn top_row(&self, col_offset: usize, len: usize) -> &[P];

    /// Returns the sample immediately above and to the left of the block
    /// (`top_row[-1]`).
    ///
    /// Only called when both [`Block::have_top`] and [`Block::have_left`] are `true`.
    fn top_left_sample(&self) -> P;

    /// Returns the sample immediately to the left of `row` of the block
    /// (`row >= 0`, advancing downwards in picture coordinates).
    ///
    /// Only called when [`Block::have_left`] is `true`.
    fn left_sample(&self, row: usize) -> P;
}

/// Returns the sample offset of the prefilter row above the superblock row of
/// `by`, or `None` if `by` is not at the top of a superblock or has no
/// superblock above it.
///
/// The prefilter buffer holds one row of `128 * sb128w` samples per superblock
/// row. `subsampling` is `1` for a plane with half the rows, else `0`.
#[inline(always)]
pub fn prefilter_row_offset(
    by: c_int,
    subsampling: c_int,
    sb_step: c_int,
    sb_shift: c_int,
    sb128w: c_int,
) -> Option<usize> {
    let superblock_row = by >> sb_shift;
    if by & !subsampling & (sb_step - 1) != 0 || superblock_row == 0 {
        return None;
    }
    Some(sb128w as usize * 128 * (superblock_row as usize - 1))
}

/// Selects the predictor that implements the coded `mode` with the available
/// neighbors, and turns the coded angle delta of a directional mode into its
/// angle in degrees.
fn select_predictor(
    mode: IntraPredMode,
    angle: &mut c_int,
    have_left: bool,
    have_top: bool,
) -> IntraPredMode {
    match mode {
        VERT_PRED..=VERT_LEFT_PRED => {
            *angle = c_int::from(BASE_ANGLES[(mode - VERT_PRED) as usize]) + 3 * *angle;
            if *angle < 90 && have_top {
                Z1_PRED
            } else if *angle <= 90 {
                VERT_PRED
            } else if *angle < 180 {
                Z2_PRED
            } else if *angle > 180 && have_left {
                Z3_PRED
            } else {
                HOR_PRED
            }
        }
        DC_PRED => match (have_left, have_top) {
            (false, false) => DC_128_PRED,
            (false, true) => TOP_DC_PRED,
            (true, false) => LEFT_DC_PRED,
            (true, true) => DC_PRED,
        },
        PAETH_PRED => match (have_left, have_top) {
            (false, false) => DC_128_PRED,
            (false, true) => VERT_PRED,
            (true, false) => HOR_PRED,
            (true, true) => PAETH_PRED,
        },
        _ => mode,
    }
}

/// Number of samples of an edge of `size` samples that lie inside the tile,
/// which continues for `remaining` units of four samples.
fn available(size: usize, remaining: c_int) -> usize {
    size.min(remaining as usize * 4)
}

#[inline(always)]
fn fill_slots<P: Copy, Slot: EdgeSlot<P>>(slots: &mut [Slot], value: P) {
    for slot in slots {
        slot.write_sample(value);
    }
}

/// Copies `row` into the start of `out`, repeats the last sample to the end of
/// `out`, and returns `(first, last)`.
#[inline(always)]
fn copy_row<P: Pixel, Slot: EdgeSlot<P>>(out: &mut [Slot], row: &[P]) -> (P, P) {
    let available = row.len();
    debug_assert!(available >= 1 && available <= out.len());
    let (inside, outside) = out.split_at_mut(available);
    for (dst, &src) in inside.iter_mut().zip(row) {
        dst.write_sample(src);
    }
    let first = row[0];
    let last = row[available - 1];
    fill_slots(outside, last);
    (first, last)
}

/// Copies a column of `available` samples from the end of `out` to its start,
/// repeats the last sample to the start, and returns `(first, last)`.
#[inline(always)]
fn copy_column_reversed<P: Pixel, Slot: EdgeSlot<P>>(
    out: &mut [Slot],
    available: usize,
    read_row: impl Fn(usize) -> P,
) -> (P, P) {
    debug_assert!(available >= 1 && available <= out.len());
    let (outside, inside) = out.split_at_mut(out.len() - available);
    let mut first = P::from_int(0);
    let mut last = P::from_int(0);
    for (row, sample) in inside.iter_mut().rev().enumerate() {
        let px = read_row(row);
        if row == 0 {
            first = px;
        }
        last = px;
        sample.write_sample(px);
    }
    fill_slots(outside, last);
    (first, last)
}

/// Writes the neighbors that the predictor of `mode` reads around
/// `edge_buf[top_left_idx]` and returns this predictor.
///
/// The left column runs upwards in memory: `edge_buf[top_left_idx - 1]` is the
/// sample next to the first row. The row above starts at
/// `edge_buf[top_left_idx + 1]`.
///
/// `edge_buf` may be uninitialized on entry (via [`MaybeUninit<P>`]); only the
/// edges read by the returned predictor are written.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub fn prepare<P: Pixel, S: NeighborSource<P>, Slot: EdgeSlot<P>>(
    block: Block,
    source: &S,
    mid_gray: c_int,
    mode: IntraPredMode,
    angle: &mut c_int,
    filter_edge: bool,
    edge_buf: &mut [Slot],
    top_left_idx: usize,
) -> IntraPredMode {
    let Block {
        x,
        y,
        tile_width,
        tile_height,
        width,
        height,
        have_left,
        have_top,
        edge_flags,
    } = block;
    assert!(y < tile_height && x < tile_width);
    assert!(width > 0 && height > 0);

    let mode = select_predictor(mode, angle, have_left, have_top);
    let needs = Neighbors::read_by(mode);

    let mut first_left: Option<P> = None;
    let mut first_top: Option<P> = None;

    if needs.left {
        let size = height as usize * 4;
        let len = if needs.bottom_left { 2 * size } else { size };
        let edge = &mut edge_buf[top_left_idx - len..top_left_idx];
        let (below, left) = edge.split_at_mut(len - size);
        let (first, last) = if have_left {
            let inside = available(size, tile_height - y);
            copy_column_reversed(left, inside, |row| source.left_sample(row))
        } else {
            let sample = if have_top {
                source.top_row(0, 1)[0]
            } else {
                P::from_int(mid_gray + 1)
            };
            fill_slots(left, sample);
            (sample, sample)
        };
        first_left = Some(first);
        if needs.bottom_left {
            let remaining = tile_height - y - height;
            if have_left && remaining > 0 && edge_flags & EDGE_I444_LEFT_HAS_BOTTOM != 0 {
                let inside = available(size, remaining);
                copy_column_reversed(below, inside, |row| source.left_sample(size + row));
            } else {
                fill_slots(below, last);
            }
        }
    }

    if needs.top {
        let size = width as usize * 4;
        let len = if needs.top_right { 2 * size } else { size };
        let edge = &mut edge_buf[top_left_idx + 1..top_left_idx + 1 + len];
        let (top, right) = edge.split_at_mut(size);
        let (first, last) = if have_top {
            let inside = available(size, tile_width - x);
            copy_row(top, source.top_row(0, inside))
        } else {
            let sample = if have_left {
                source.left_sample(0)
            } else {
                P::from_int(mid_gray - 1)
            };
            fill_slots(top, sample);
            (sample, sample)
        };
        first_top = Some(first);
        if needs.top_right {
            let remaining = tile_width - x - width;
            if have_top && remaining > 0 && edge_flags & EDGE_I444_TOP_HAS_RIGHT != 0 {
                let inside = available(size, remaining);
                copy_row(right, source.top_row(size, inside));
            } else {
                fill_slots(right, last);
            }
        }
    }

    if needs.top_left {
        let mut corner = match (have_top, have_left) {
            (true, true) => source.top_left_sample(),
            (true, false) => source.top_row(0, 1)[0],
            (false, true) => source.left_sample(0),
            (false, false) => P::from_int(mid_gray),
        };
        if mode == Z2_PRED && width + height >= 6 && filter_edge {
            // `Z2_PRED` reads both edges, so their first samples were written above.
            let left: c_int = first_left.expect("Z2_PRED populates left edge").into();
            let top: c_int = first_top.expect("Z2_PRED populates top edge").into();
            corner = P::from_int(((left + top) * 5 + corner.into() * 6 + 8) >> 4);
        }
        edge_buf[top_left_idx].write_sample(corner);
    }

    mode
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRIDE: usize = 32;
    /// Marks edge samples that `prepare` must not write.
    const UNTOUCHED: u16 = 0xffff;

    struct SlicePlane<'a, P> {
        data: &'a [P],
        dst_off: usize,
        stride: isize,
        prefilter_top: Option<(&'a [P], usize)>,
    }

    impl<P: Pixel> NeighborSource<P> for SlicePlane<'_, P> {
        fn top_row(&self, col_offset: usize, len: usize) -> &[P] {
            if let Some((buf, base)) = self.prefilter_top {
                &buf[base + col_offset..base + col_offset + len]
            } else {
                let base = self.dst_off.checked_add_signed(-self.stride).unwrap() + col_offset;
                &self.data[base..base + len]
            }
        }

        fn top_left_sample(&self) -> P {
            if let Some((buf, base)) = self.prefilter_top {
                buf[base - 1]
            } else {
                let idx = self.dst_off.checked_add_signed(-self.stride - 1).unwrap();
                self.data[idx]
            }
        }

        fn left_sample(&self, row: usize) -> P {
            let idx = self
                .dst_off
                .checked_add_signed(row as isize * self.stride - 1)
                .unwrap();
            self.data[idx]
        }
    }

    /// Runs `prepare` for a 4×4 block at (1, 1) of a 3×3-unit tile whose sample
    /// at (column, row) is `100 * row + column`, and returns the predictor and
    /// the edge, with the top-left sample at index 8.
    fn prepare_4x4(
        mode: IntraPredMode,
        delta: c_int,
        change: impl FnOnce(&mut Block),
    ) -> (IntraPredMode, [u16; 17]) {
        let picture: Vec<u16> = (0..STRIDE * STRIDE)
            .map(|i| (100 * (i / STRIDE) + i % STRIDE) as u16)
            .collect();
        let mut block = Block {
            x: 1,
            y: 1,
            tile_width: 3,
            tile_height: 3,
            width: 1,
            height: 1,
            have_left: true,
            have_top: true,
            edge_flags: EDGE_I444_TOP_HAS_RIGHT | EDGE_I444_LEFT_HAS_BOTTOM,
        };
        change(&mut block);
        let mut edge = [UNTOUCHED; 17];
        let mut angle = delta;
        let plane = SlicePlane {
            data: &picture,
            dst_off: 4 * STRIDE + 4,
            stride: STRIDE as isize,
            prefilter_top: None,
        };
        let predictor = prepare(block, &plane, 512, mode, &mut angle, false, &mut edge, 8);
        (predictor, edge)
    }

    #[test]
    fn prefilter_rows_exist_below_the_first_superblock_row() {
        let offset = |by, subsampling| prefilter_row_offset(by, subsampling, 16, 4, 1);
        assert_eq!(offset(0, 0), None);
        assert_eq!(offset(1, 1), None);
        assert_eq!(offset(16, 0), Some(0));
        assert_eq!(offset(17, 0), None);
        assert_eq!(offset(17, 1), Some(0));
        assert_eq!(offset(48, 0), Some(256));
    }

    #[test]
    fn dc_prediction_follows_the_available_neighbors() {
        let predictor = |have_left, have_top| {
            prepare_4x4(DC_PRED, 0, |block| {
                block.have_left = have_left;
                block.have_top = have_top;
            })
            .0
        };
        assert_eq!(predictor(true, true), DC_PRED);
        assert_eq!(predictor(true, false), LEFT_DC_PRED);
        assert_eq!(predictor(false, true), TOP_DC_PRED);
        assert_eq!(predictor(false, false), DC_128_PRED);
    }

    #[test]
    fn angles_select_the_directional_predictor() {
        let select = |mode, delta, have_left, have_top| {
            let mut angle = delta;
            (
                select_predictor(mode, &mut angle, have_left, have_top),
                angle,
            )
        };
        assert_eq!(select(VERT_PRED, 0, true, true), (VERT_PRED, 90));
        assert_eq!(select(VERT_PRED, -1, true, true), (Z1_PRED, 87));
        assert_eq!(select(VERT_PRED, -1, true, false), (VERT_PRED, 87));
        assert_eq!(select(VERT_PRED, 1, true, true), (Z2_PRED, 93));
        assert_eq!(select(HOR_PRED, 0, true, true), (HOR_PRED, 180));
        assert_eq!(select(HOR_PRED, 1, true, true), (Z3_PRED, 183));
        assert_eq!(select(HOR_PRED, 1, false, true), (HOR_PRED, 183));
    }

    #[test]
    fn only_the_neighbors_of_the_predictor_are_written() {
        let u = UNTOUCHED;
        let (predictor, edge) = prepare_4x4(DC_PRED, 0, |_| ());
        assert_eq!(predictor, DC_PRED);
        assert_eq!(
            edge,
            [u, u, u, u, 703, 603, 503, 403, u, 304, 305, 306, 307, u, u, u, u]
        );
    }

    #[test]
    fn diagonal_edges_continue_past_the_block_or_repeat_the_last_sample() {
        let u = UNTOUCHED;
        // 67° - 3° reads the row above, up to the block on its right.
        let (predictor, edge) = prepare_4x4(VERT_LEFT_PRED, -1, |_| ());
        assert_eq!(predictor, Z1_PRED);
        assert_eq!(edge[..8], [u; 8]);
        assert_eq!(edge[8..], [303, 304, 305, 306, 307, 308, 309, 310, 311]);
        let (_, edge) = prepare_4x4(VERT_LEFT_PRED, -1, |block| block.tile_width = 2);
        assert_eq!(edge[8..], [303, 304, 305, 306, 307, 307, 307, 307, 307]);

        // 203° reads the column on the left, down to the block below.
        let (predictor, edge) = prepare_4x4(7, 0, |_| ());
        assert_eq!(predictor, Z3_PRED);
        assert_eq!(edge[..9], [1103, 1003, 903, 803, 703, 603, 503, 403, 303]);
        assert_eq!(edge[9..], [u; 8]);
        let (_, edge) = prepare_4x4(7, 0, |block| block.edge_flags = 0);
        assert_eq!(edge[..9], [703, 703, 703, 703, 703, 603, 503, 403, 303]);
    }

    #[test]
    fn missing_neighbors_fall_back_to_the_other_edge_or_mid_gray() {
        let smooth = |have_left, have_top| {
            let (_, edge) = prepare_4x4(SMOOTH_PRED, 0, |block| {
                block.have_left = have_left;
                block.have_top = have_top;
            });
            (edge[4..8].to_vec(), edge[9..13].to_vec())
        };
        assert_eq!(
            smooth(false, true),
            (vec![304; 4], vec![304, 305, 306, 307])
        );
        assert_eq!(
            smooth(true, false),
            (vec![703, 603, 503, 403], vec![403; 4])
        );
        assert_eq!(smooth(false, false), (vec![513; 4], vec![511; 4]));
    }

    #[test]
    fn z2_corner_filter_and_negative_stride_match() {
        let rows = 32usize;
        let mut pos = vec![0u16; rows * STRIDE];
        let mut neg = vec![0u16; rows * STRIDE];
        for r in 0..rows {
            for c in 0..STRIDE {
                let val = (10 * r + c) as u16;
                pos[r * STRIDE + c] = val;
                neg[(rows - 1 - r) * STRIDE + c] = val;
            }
        }
        let block = Block {
            x: 1,
            y: 1,
            tile_width: 8,
            tile_height: 8,
            width: 4,
            height: 2,
            have_left: true,
            have_top: true,
            edge_flags: 0,
        };
        let pos_plane = SlicePlane {
            data: &pos,
            dst_off: 4 * STRIDE + 4,
            stride: STRIDE as isize,
            prefilter_top: None,
        };
        let neg_plane = SlicePlane {
            data: &neg,
            dst_off: (rows - 1 - 4) * STRIDE + 4,
            stride: -(STRIDE as isize),
            prefilter_top: None,
        };
        let mut edge_pos = [UNTOUCHED; 64];
        let mut edge_neg = [UNTOUCHED; 64];
        let mut angle_pos = 1;
        let mut angle_neg = 1;
        let m_pos = prepare(
            block,
            &pos_plane,
            512,
            VERT_PRED,
            &mut angle_pos,
            true,
            &mut edge_pos,
            32,
        );
        let m_neg = prepare(
            block,
            &neg_plane,
            512,
            VERT_PRED,
            &mut angle_neg,
            true,
            &mut edge_neg,
            32,
        );
        assert_eq!(m_pos, Z2_PRED);
        assert_eq!(m_pos, m_neg);
        assert_eq!(angle_pos, angle_neg);
        assert_eq!(edge_pos, edge_neg);
        // Expected filtered corner: ((left=43 + top=34) * 5 + corner=33 * 6 + 8) >> 4
        let expected_corner = (((43 + 34) * 5 + 33 * 6 + 8) >> 4) as u16;
        assert_eq!(edge_pos[32], expected_corner);
    }

    #[test]
    fn prefilter_top_replaces_plane_row_above() {
        let picture = vec![0u16; STRIDE * STRIDE];
        let mut prefilter = vec![0u16; STRIDE];
        for (i, slot) in prefilter.iter_mut().enumerate() {
            *slot = (700 + i) as u16;
        }
        let block = Block {
            x: 1,
            y: 1,
            tile_width: 3,
            tile_height: 3,
            width: 1,
            height: 1,
            have_left: true,
            have_top: true,
            edge_flags: 0,
        };
        let plane = SlicePlane {
            data: &picture,
            dst_off: 4 * STRIDE + 4,
            stride: STRIDE as isize,
            prefilter_top: Some((&prefilter, 4)),
        };
        let mut edge = [UNTOUCHED; 17];
        let mut angle = 0;
        let mode = prepare(
            block, &plane, 512, PAETH_PRED, &mut angle, false, &mut edge, 8,
        );
        assert_eq!(mode, PAETH_PRED);
        assert_eq!(edge[8], 703);
        assert_eq!(&edge[9..13], &[704, 705, 706, 707]);
    }
}
