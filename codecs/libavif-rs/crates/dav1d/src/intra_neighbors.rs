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
//! One implementation for both pixel sizes of upstream's
//! `src/ipred_prepare_tmpl.c`. The C entry points are the thin wrappers in
//! `b8/ipred_prepare_tmpl.rs` and `b16/ipred_prepare_tmpl.rs`.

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

/// The picture plane that the neighbors come from.
#[derive(Clone, Copy)]
pub struct Plane<P> {
    /// First sample of the block.
    pub dst: *const P,
    /// Distance between two rows in samples.
    pub stride: isize,
    /// If not null, the row above the superblock row before the loop filters,
    /// starting at the left picture edge. It replaces the row above the block.
    pub prefilter_top: *const P,
    /// Half the sample range, `1 << (bit depth - 1)`.
    pub mid_gray: c_int,
}

/// Returns the row above the superblock row of `by` as it was before the loop
/// filters, or null if `by` is not at the top of a superblock or has no
/// superblock above it.
///
/// `rows` holds one such row of `128 * sb128w` samples for each superblock row.
/// `subsampling` is 1 for a plane with half the rows, else 0.
///
/// # Safety
/// `rows` must point to the rows of all superblock rows above that of `by`.
pub unsafe fn prefilter_row<P>(
    rows: *const P,
    by: c_int,
    subsampling: c_int,
    sb_step: c_int,
    sb_shift: c_int,
    sb128w: c_int,
) -> *const P {
    let superblock_row = by >> sb_shift;
    if by & !subsampling & (sb_step - 1) != 0 || superblock_row == 0 {
        return core::ptr::null();
    }
    // SAFETY: the row of the superblock row above is inside `rows`.
    unsafe { rows.offset(sb128w as isize * 128 * (superblock_row as isize - 1)) }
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

/// Copies a row of `available` samples, repeats the last one to the end of
/// `out`, and returns it.
///
/// # Safety
/// `row` must be readable for `available` samples, `1 <= available <= out.len()`,
/// and `out` must not overlap the row.
#[inline(always)]
unsafe fn copy_row<P: Pixel>(out: &mut [MaybeUninit<P>], row: *const P, available: usize) -> P {
    let (inside, outside) = out.split_at_mut(available);
    // SAFETY: the caller guarantees the readable and separate row, and
    // `MaybeUninit<P>` has the layout of `P`.
    let last = unsafe {
        core::ptr::copy_nonoverlapping(row, inside.as_mut_ptr().cast::<P>(), available);
        *row.add(available - 1)
    };
    outside.fill(MaybeUninit::new(last));
    last
}

/// Copies a column of `available` samples from the end of `out` to its start,
/// repeats the last one to the start, and returns it.
///
/// # Safety
/// `column` must be readable at `available` steps of `stride` samples,
/// `1 <= available <= out.len()`, and `out` must not overlap the column.
#[inline(always)]
unsafe fn copy_column_reversed<P: Pixel>(
    out: &mut [MaybeUninit<P>],
    column: *const P,
    stride: isize,
    available: usize,
) -> P {
    let (outside, inside) = out.split_at_mut(out.len() - available);
    for (row, sample) in inside.iter_mut().rev().enumerate() {
        // SAFETY: `row < available`, which the caller guarantees to be readable.
        *sample = MaybeUninit::new(unsafe { *column.offset(row as isize * stride) });
    }
    // SAFETY: as above, for the last of the `available` rows.
    let last = unsafe { *column.offset((available as isize - 1) * stride) };
    outside.fill(MaybeUninit::new(last));
    last
}

/// Writes the neighbors that the predictor of `mode` reads around
/// `top_left_out` and returns this predictor.
///
/// The left column runs upwards in memory: `top_left_out[-1]` is the sample
/// next to the first row. The row above starts at `top_left_out[1]`.
///
/// # Safety
/// - `block.width` and `block.height` must be positive.
/// - The neighbors that `block` describes as available must be readable in
///   `plane`, and those above the block also in a non-null `prefilter_top`.
/// - The output must not overlap `plane` and must be writable for the edges
///   that the returned predictor reads: `4 * block.height` samples before
///   `top_left_out` and `4 * block.width` after it, and twice as many on the
///   side that `Z3_PRED` or `Z1_PRED` extends. It may be uninitialized.
#[inline(always)]
pub unsafe fn prepare<P: Pixel>(
    block: Block,
    plane: Plane<P>,
    mode: IntraPredMode,
    angle: &mut c_int,
    filter_edge: bool,
    top_left_out: *mut P,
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
    let Plane {
        dst,
        stride,
        prefilter_top,
        mid_gray,
    } = plane;
    assert!(y < tile_height && x < tile_width);

    let mode = select_predictor(mode, angle, have_left, have_top);
    let needs = Neighbors::read_by(mode);

    // SAFETY, for every access below: the caller guarantees that the picture is
    // readable at the neighbors that `block` declares as available, and that
    // the output is writable for every edge in `needs`.
    let top_row = have_top.then(|| {
        if prefilter_top.is_null() {
            unsafe { dst.offset(-stride) }
        } else {
            unsafe { prefilter_top.offset(x as isize * 4) }
        }
    });

    if needs.left {
        let size = height as usize * 4;
        let len = if needs.bottom_left { 2 * size } else { size };
        let edge = unsafe {
            core::slice::from_raw_parts_mut(top_left_out.sub(len).cast::<MaybeUninit<P>>(), len)
        };
        let (below, left) = edge.split_at_mut(len - size);
        let last = if have_left {
            let inside = available(size, tile_height - y);
            unsafe { copy_column_reversed(left, dst.offset(-1), stride, inside) }
        } else {
            let sample = match top_row {
                Some(row) => unsafe { *row },
                None => P::from_int(mid_gray + 1),
            };
            left.fill(MaybeUninit::new(sample));
            sample
        };
        if needs.bottom_left {
            let remaining = tile_height - y - height;
            if have_left && remaining > 0 && edge_flags & EDGE_I444_LEFT_HAS_BOTTOM != 0 {
                let column = unsafe { dst.offset(size as isize * stride - 1) };
                let inside = available(size, remaining);
                unsafe { copy_column_reversed(below, column, stride, inside) };
            } else {
                below.fill(MaybeUninit::new(last));
            }
        }
    }

    if needs.top {
        let size = width as usize * 4;
        let len = if needs.top_right { 2 * size } else { size };
        let edge = unsafe {
            core::slice::from_raw_parts_mut(top_left_out.add(1).cast::<MaybeUninit<P>>(), len)
        };
        let (top, right) = edge.split_at_mut(size);
        let last = if let Some(row) = top_row {
            unsafe { copy_row(top, row, available(size, tile_width - x)) }
        } else {
            let sample = if have_left {
                unsafe { *dst.offset(-1) }
            } else {
                P::from_int(mid_gray - 1)
            };
            top.fill(MaybeUninit::new(sample));
            sample
        };
        if needs.top_right {
            let remaining = tile_width - x - width;
            match top_row {
                Some(row) if remaining > 0 && edge_flags & EDGE_I444_TOP_HAS_RIGHT != 0 => unsafe {
                    copy_row(right, row.add(size), available(size, remaining));
                },
                _ => right.fill(MaybeUninit::new(last)),
            }
        }
    }

    if needs.top_left {
        let mut corner = match top_row {
            Some(row) if have_left => unsafe { *row.offset(-1) },
            Some(row) => unsafe { *row },
            None if have_left => unsafe { *dst.offset(-1) },
            None => P::from_int(mid_gray),
        };
        if mode == Z2_PRED && width + height >= 6 && filter_edge {
            // `Z2_PRED` reads both edges, so their first samples are written.
            let (left, top): (c_int, c_int) =
                unsafe { ((*top_left_out.sub(1)).into(), (*top_left_out.add(1)).into()) };
            corner = P::from_int(((left + top) * 5 + corner.into() * 6 + 8) >> 4);
        }
        unsafe { *top_left_out = corner };
    }

    mode
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRIDE: usize = 32;
    /// Marks edge samples that `prepare` must not write.
    const UNTOUCHED: u16 = 0xffff;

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
        // SAFETY: the block and its neighbors lie inside `picture`, and `edge`
        // holds eight samples on either side of index 8.
        let predictor = unsafe {
            prepare(
                block,
                Plane {
                    dst: picture.as_ptr().add(4 * STRIDE + 4),
                    stride: STRIDE as isize,
                    prefilter_top: core::ptr::null(),
                    mid_gray: 512,
                },
                mode,
                &mut angle,
                false,
                edge.as_mut_ptr().add(8),
            )
        };
        (predictor, edge)
    }

    #[test]
    fn prefilter_rows_exist_below_the_first_superblock_row() {
        let rows = [0u8; 3 * 128];
        let offset = |by, subsampling| {
            // SAFETY: `rows` holds the rows of three superblock rows of 64 samples.
            let row = unsafe { prefilter_row(rows.as_ptr(), by, subsampling, 16, 4, 1) };
            (!row.is_null()).then(|| row as usize - rows.as_ptr() as usize)
        };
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
}
