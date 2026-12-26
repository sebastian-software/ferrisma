/*
 *  Copyright 2011 The LibYuv Project Authors. All rights reserved.
 *
 *  Use of this source code is governed by a BSD-style license
 *  that can be found in the LICENSE file in the root of the source
 *  tree. An additional intellectual property rights grant can be found
 *  in the file PATENTS. All contributing project authors may
 *  be found in the AUTHORS file in the root of the source tree.
 */

// Ported from scale.c, scale_any.c, scale_common.c, planar_functions.c and row_common.c in
// upstream/libavif/third_party/libyuv/source.

//! The scaler of libyuv, as far as libavif uses it: `ScalePlane` and `ScalePlane_12` with
//! `kFilterBox`.
//!
//! Positions between samples are numbers with 16 bits after the point. The sizes of the
//! source are at most 16384, as [`Image::scale`](crate::image::Image::scale) checks.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use core::mem::swap;

use crate::plane::{Plane, SampleType};
use crate::types::*;
use crate::utils::vec_with_capacity;

const ONE: usize = 1 << 16;
const HALF: usize = ONE / 2;

/// A sample that the scaler supports.
pub(crate) trait Sample: SampleType + Default {
    /// The sum of one column of samples. It wraps around if there are too many.
    type Sum: Copy + Default + Into<u32>;

    fn add(sum: Self::Sum, sample: Self) -> Self::Sum;

    /// The value between two samples. `fraction` is from 0 to [`ONE`], excluding it.
    fn blend(a: Self, b: Self, fraction: usize) -> Self;
}

impl Sample for u8 {
    type Sum = u16;

    fn add(sum: u16, sample: Self) -> u16 {
        sum.wrapping_add(sample.into())
    }

    /// As in libyuv, each architecture rounds like its assembly.
    #[inline]
    fn blend(a: Self, b: Self, fraction: usize) -> Self {
        let (a, b, fraction) = (i32::from(a), i32::from(b), fraction as i32);
        let change = if cfg!(target_arch = "aarch64") {
            (fraction * (b - a) + 0x8000) >> 16
        } else {
            ((fraction >> 9) * (b - a) + 0x40) >> 7
        };
        (a + change) as Self
    }
}

impl Sample for u16 {
    type Sum = u32;

    fn add(sum: u32, sample: Self) -> u32 {
        sum.wrapping_add(sample.into())
    }

    #[inline]
    fn blend(a: Self, b: Self, fraction: usize) -> Self {
        let (a, b) = (i64::from(a), i64::from(b));
        (a + ((fraction as i64 * (b - a) + 0x8000) >> 16)) as Self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filter {
    /// The average of all samples that a new one covers
    Box,
    /// Between the four nearest samples
    Bilinear,
    /// Between the two nearest samples of a row
    Linear,
    /// The nearest sample
    Nearest,
}

impl Filter {
    /// Boxes are only for less than half the size, and a simpler filter is chosen where it
    /// is enough.
    fn new((width, height): (usize, usize), (new_width, new_height): (usize, usize)) -> Self {
        let is_simple = |from, to| from == 1 || from == to || from == 3 * to;
        if 2 * new_width < width && 2 * new_height < height {
            Self::Box
        } else if width == 1 {
            Self::Nearest
        } else if !is_simple(height, new_height) {
            Self::Bilinear
        } else if !is_simple(width, new_width) {
            Self::Linear
        } else {
            Self::Nearest
        }
    }
}

/// The positions of the new samples of a row or a column in the old one
#[derive(Clone, Copy)]
struct Positions {
    first: usize,
    step: usize,
}

impl Positions {
    /// To take the sample at each position
    fn nearest(from: usize, to: usize) -> Self {
        let step = from * ONE / to;
        let first = step / 2;
        Self { first, step }
    }

    /// To blend the samples before and after each position. If `from` is more than 1 and not
    /// `to`, every position is before the last sample, so there is always one after it.
    fn between(from: usize, to: usize) -> Self {
        let (first, step) = if to <= from {
            let step = from * ONE / to;
            (step / 2 - HALF, step)
        } else if from > 1 {
            (0, (from * ONE - ONE - 1) / (to - 1))
        } else {
            (0, 0)
        };
        Self { first, step }
    }

    fn iter(self) -> impl Iterator<Item = usize> {
        (0..).map(move |index| self.first + index * self.step)
    }

    /// Sets each sample to the value at its position.
    #[inline(always)]
    fn fill<T>(self, new_row: &mut [T], value: impl Fn(usize) -> T) {
        let mut position = self.first;
        let mut set = |sample: &mut T| {
            *sample = value(position);
            position += self.step;
        };
        // Two at a time are faster.
        let (pairs, rest) = new_row.as_chunks_mut();
        for [first, second] in pairs {
            set(first);
            set(second);
        }
        rest.iter_mut().for_each(set);
    }
}

/// Scales `source` to rows of `width` samples, which fill `target`.
pub(crate) fn scale<T: Sample>(
    source: &Plane,
    target: &mut [T],
    width: usize,
) -> Result<(), avifResult> {
    let size @ (old_width, old_height) = (source.width() as usize, source.height() as usize);
    let new_size @ (_, height) = (width, target.len() / width);
    let filter = Filter::new(size, new_size);
    let is_double_width = width.div_ceil(2) == old_width;
    let is_double_height = height.div_ceil(2) == old_height;

    let row = |y: usize| T::row(source, y as u32).ok_or(AVIF_RESULT_UNKNOWN_ERROR);
    let columns = Positions::between(old_width, width);
    let rows = Positions::between(old_height, height);
    let nearest_rows = Positions::nearest(old_height, height);
    let new_rows = target.chunks_exact_mut(width);
    match filter {
        _ if size == new_size => {
            for (y, new_row) in new_rows.enumerate() {
                new_row.copy_from_slice(row(y)?);
            }
        }
        _ if width == old_width => {
            for (new_row, y) in new_rows.zip(rows.iter()) {
                let near = row(y / ONE)?;
                if filter == Filter::Nearest {
                    new_row.copy_from_slice(near);
                } else {
                    blend_rows(near, row(y / ONE + 1)?, y, new_row);
                }
            }
        }
        Filter::Box => shrink(row, size, target, new_size)?,
        Filter::Linear if is_double_width => {
            // There are as many old rows as new ones, or three times as many, or only one.
            let step = (old_height - 1) * ONE / (height - 1).max(1);
            for (y, new_row) in new_rows.enumerate() {
                let y = if height == 1 {
                    (old_height - 1) / 2
                } else {
                    (HALF - 1 + y * step) / ONE
                };
                double_width(row(y)?, new_row);
            }
        }
        Filter::Bilinear if is_double_width && is_double_height => {
            for (y, new_row) in new_rows.enumerate() {
                let near = y / 2;
                let far = if y % 2 == 0 {
                    near.saturating_sub(1)
                } else {
                    (near + 1).min(old_height - 1)
                };
                double_size(row(near)?, row(far)?, new_row);
            }
        }
        Filter::Bilinear if height > old_height => {
            let mut near = zeros(width)?;
            let mut far = zeros(width)?;
            blend_columns(row(0)?, columns, &mut near);
            blend_columns(row(1)?, columns, &mut far);
            let mut current = 0;
            for (new_row, y) in new_rows.zip(rows.iter()) {
                // There are more new rows than old ones, so no old row is left out.
                if y / ONE != current {
                    current = y / ONE;
                    swap(&mut near, &mut far);
                    blend_columns(row(current + 1)?, columns, &mut far);
                }
                blend_rows(&near, &far, y, new_row);
            }
        }
        Filter::Bilinear => {
            let mut blended = zeros(old_width)?;
            for (new_row, y) in new_rows.zip(rows.iter()) {
                blend_rows(row(y / ONE)?, row(y / ONE + 1)?, y, &mut blended);
                blend_columns(&blended, columns, new_row);
            }
        }
        Filter::Linear => {
            for (new_row, y) in new_rows.zip(nearest_rows.iter()) {
                blend_columns(row(y / ONE)?, columns, new_row);
            }
        }
        Filter::Nearest => {
            let columns = Positions::nearest(old_width, width);
            for (new_row, y) in new_rows.zip(nearest_rows.iter()) {
                let row = row(y / ONE)?;
                columns.fill(new_row, |x| row[x / ONE]);
            }
        }
    }
    Ok(())
}

fn zeros<T: Copy + Default>(count: usize) -> Result<Vec<T>, avifResult> {
    let mut values = vec_with_capacity(count)?;
    values.resize(count, T::default());
    Ok(values)
}

/// `ScalePlaneBox`: each new sample is the average of a box of old ones.
fn shrink<'a, T: Sample + 'a>(
    row: impl Fn(usize) -> Result<&'a [T], avifResult>,
    (old_width, old_height): (usize, usize),
    target: &mut [T],
    (width, height): (usize, usize),
) -> Result<(), avifResult> {
    let column_step = old_width * ONE / width;
    let row_step = old_height * ONE / height;
    let min_width = column_step / ONE;
    let mut sums = zeros::<T::Sum>(old_width)?;
    for (y, new_row) in target.chunks_exact_mut(width).enumerate() {
        let rows = y * row_step / ONE..(y + 1) * row_step / ONE;
        // The boxes have at most two widths.
        let factors = [min_width, min_width + 1].map(|width| (ONE / (width * rows.len())) as u32);
        sums.fill(T::Sum::default());
        for y in rows {
            for (sum, sample) in sums.iter_mut().zip(row(y)?) {
                *sum = T::add(*sum, *sample);
            }
        }
        for (x, sample) in new_row.iter_mut().enumerate() {
            let sums = &sums[x * column_step / ONE..(x + 1) * column_step / ONE];
            let sum = sums
                .iter()
                .fold(0_u32, |total, sum| total.wrapping_add((*sum).into()));
            let factor = factors[sums.len() - min_width];
            *sample = T::from_level(sum.wrapping_mul(factor) >> 16);
        }
    }
    Ok(())
}

/// `InterpolateRow`: the row between `near` and `far` at the position `y`
fn blend_rows<T: Sample>(near: &[T], far: &[T], y: usize, new_row: &mut [T]) {
    let fraction = (y >> 8 & 0xff) as u32;
    if fraction == 0 {
        new_row.copy_from_slice(near);
        return;
    }
    for (sample, (near, far)) in new_row.iter_mut().zip(near.iter().zip(far)) {
        let (near, far): (u32, u32) = ((*near).into(), (*far).into());
        *sample = T::from_level((near * (256 - fraction) + far * fraction + 128) >> 8);
    }
}

/// `ScaleFilterCols`
fn blend_columns<T: Sample>(row: &[T], positions: Positions, new_row: &mut [T]) {
    let next = &row[1..];
    let row = &row[..next.len()];
    positions.fill(new_row, |x| T::blend(row[x / ONE], next[x / ONE], x % ONE));
}

/// `ScaleRowUp2_Linear`: twice as many samples, or one less
fn double_width<T: Sample>(row: &[T], new_row: &mut [T]) {
    double(row, row, new_row, |a, b, _, _| (3 * a + b + 2) >> 2);
}

/// `ScaleRowUp2_Bilinear` for one row: twice as many samples, or one less. `near` counts
/// three times as much as `far`.
fn double_size<T: Sample>(near: &[T], far: &[T], new_row: &mut [T]) {
    double(near, far, new_row, |a, b, c, d| {
        (9 * a + 3 * b + 3 * c + d + 8) >> 4
    });
}

/// `blend` gets the nearer and the farther sample of `near`, and then those of `far`.
#[inline(always)]
fn double<T: Sample>(
    near: &[T],
    far: &[T],
    new_row: &mut [T],
    blend: impl Fn(u32, u32, u32, u32) -> u32,
) {
    // At the edges, the farther sample is missing, so the nearer one takes its place.
    let edge = |index: usize| {
        let (near, far) = (near[index].into(), far[index].into());
        T::from_level(blend(near, near, far, far))
    };
    let last = new_row.len() - 1;
    new_row[0] = edge(0);
    let pairs = new_row[1..].as_chunks_mut().0.iter_mut();
    let near = near.iter().zip(&near[1..]);
    let far = far.iter().zip(&far[1..]);
    for ([first, second], ((a, b), (c, d))) in pairs.zip(near.zip(far)) {
        let [a, b, c, d] = [*a, *b, *c, *d].map(Into::into);
        *first = T::from_level(blend(a, b, c, d));
        *second = T::from_level(blend(b, a, d, c));
    }
    new_row[last] = edge(last / 2);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Diagnostics;
    use crate::image::Image;
    use crate::plane::{Channel, SamplesMut};

    /// Scales a gray image.
    fn scaled(samples: &[u16], depth: u32, size: (u32, u32), new_size: (u32, u32)) -> Vec<u16> {
        let mut image = Image::new(size.0, size.1, depth, AVIF_PIXEL_FORMAT_YUV400);
        image.allocate_planes(AVIF_PLANES_YUV).unwrap();
        match &mut image.samples_mut()[Channel::Y as usize] {
            Some(SamplesMut::U8(target)) => {
                assert_eq!(target.len(), samples.len());
                for (target, sample) in target.iter_mut().zip(samples) {
                    *target = *sample as u8;
                }
            }
            Some(SamplesMut::U16(target)) => target.copy_from_slice(samples),
            None => unreachable!(),
        }
        let diag = &mut Diagnostics::default();
        let result = image.scale(new_size.0, new_size.1, u32::MAX, u32::MAX, diag);
        assert_eq!(result, Ok(()));
        match &image.samples_mut()[Channel::Y as usize] {
            Some(SamplesMut::U8(samples)) => samples.iter().copied().map(u16::from).collect(),
            Some(SamplesMut::U16(samples)) => samples.to_vec(),
            None => unreachable!(),
        }
    }

    #[test]
    fn the_filter_depends_on_the_sizes() {
        for (size, new_size, filter) in [
            ((9, 9), (4, 4), Filter::Box),
            ((9, 9), (4, 5), Filter::Bilinear),
            ((9, 9), (5, 4), Filter::Bilinear),
            ((9, 9), (20, 4), Filter::Bilinear),
            ((9, 9), (9, 4), Filter::Bilinear),
            ((9, 9), (3, 4), Filter::Box),
            ((9, 9), (6, 3), Filter::Linear),
            ((9, 9), (6, 9), Filter::Linear),
            ((9, 1), (6, 4), Filter::Linear),
            ((9, 1), (3, 4), Filter::Nearest),
            ((9, 9), (3, 9), Filter::Nearest),
            ((1, 9), (4, 4), Filter::Nearest),
        ] {
            assert_eq!(Filter::new(size, new_size), filter, "{size:?} {new_size:?}");
        }
    }

    /// This reads every position that a filter can have.
    #[test]
    fn one_color_stays_the_same() {
        let sizes = [1, 2, 3, 5, 6, 9];
        for (width, height) in sizes.iter().flat_map(|w| sizes.map(|h| (*w, h))) {
            for (depth, color) in [(8, 200), (12, 4000)] {
                let samples = vec![color; (width * height) as usize];
                for new_size in (1..=11).flat_map(|w| [1, 2, 3, 4, 5, 9, 10, 11].map(|h| (w, h))) {
                    let result = scaled(&samples, depth, (width, height), new_size);
                    assert_eq!(result.len() as u32, new_size.0 * new_size.1);
                    let old_size = (width as usize, height as usize);
                    let filter = Filter::new(old_size, (new_size.0 as usize, new_size.1 as usize));
                    let expected = match filter {
                        // The factor of a box is rounded down.
                        Filter::Box => color - color / 100..=color,
                        _ => color..=color,
                    };
                    assert!(result.iter().all(|sample| expected.contains(sample)));
                }
            }
        }
    }

    /// A plane for color can keep its size if the image does not.
    #[test]
    fn a_plane_of_the_same_size_is_a_copy() {
        let mut image = Image::new(4, 4, 8, AVIF_PIXEL_FORMAT_YUV420);
        image.allocate_planes(AVIF_PLANES_YUV).unwrap();
        for samples in image.samples_mut().into_iter().flatten() {
            let SamplesMut::U8(samples) = samples else {
                unreachable!()
            };
            (1..)
                .zip(samples)
                .for_each(|(value, sample)| *sample = value);
        }
        let diag = &mut Diagnostics::default();
        let result = image.scale(3, 3, u32::MAX, u32::MAX, diag);
        assert_eq!(result, Ok(()));
        for channel in [Channel::U, Channel::V] {
            let Some(SamplesMut::U8(samples)) = &image.samples_mut()[channel as usize] else {
                unreachable!()
            };
            assert_eq!(**samples, [1, 2, 3, 4]);
        }
    }

    #[test]
    fn twice_the_size_blends_each_sample_with_its_neighbors() {
        let expected = [
            [0, 40, 120, 160],
            [20, 55, 125, 160],
            [60, 85, 135, 160],
            [80, 100, 140, 160],
        ];
        for depth in [8, 10] {
            let result = scaled(&[0, 160, 80, 160], depth, (2, 2), (4, 4));
            assert_eq!(result, expected.concat());
        }
    }

    #[test]
    fn a_box_has_the_average_of_its_samples() {
        let samples: Vec<u16> = (0..36).collect();
        for depth in [8, 10] {
            assert_eq!(scaled(&samples, depth, (6, 6), (2, 2)), [6, 9, 24, 27]);
        }
    }

    /// As in C, a column of 8-bit samples has a sum of 16 bits.
    #[test]
    fn the_sum_of_a_high_box_wraps_around() {
        let average = |sum: u32| [(3 * sum * (65536 / 900) / 65536) as u16];
        let sum = 300 * 255 % 65536;
        assert_eq!(scaled(&[255; 900], 8, (3, 300), (1, 1)), average(sum));
        let sum = 300 * 1023;
        assert_eq!(scaled(&[1023; 900], 10, (3, 300), (1, 1)), average(sum));
    }
}
