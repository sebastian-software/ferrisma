// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

//! The planes of an [`avifImage`](crate::types::avifImage) as the safe modules
//! read and write them. `avifImage::input_planes` and `avifImage::output_planes`
//! make them.
//!
//! The samples are cells because the C API allows an operation to write to one of
//! its inputs. The bytes can have no value yet: those of a new output, and the
//! padding between two rows of any plane.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::cell::Cell;
use core::mem::MaybeUninit;

pub(crate) type PlaneByte = Cell<MaybeUninit<u8>>;

/// The planes that were selected from an image, by channel: Y, U, V, A.
pub(crate) type Planes<P> = [Option<P>; 4];

/// The size of a plane and the position of its samples.
#[derive(Clone, Copy)]
pub(crate) struct PlaneLayout {
    pub width: usize,
    pub height: usize,
    /// The distance between two rows in bytes.
    pub row_bytes: usize,
    /// The number of bits of a sample. A sample of more than eight bits has two
    /// bytes, in the byte order of the target.
    pub depth: u32,
}

impl PlaneLayout {
    pub fn dimensions(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    /// The number of bytes from the first to the last sample.
    pub fn size(&self) -> usize {
        if self.width == 0 || self.height == 0 {
            return 0;
        }
        self.row_bytes * (self.height - 1) + self.width * self.sample_bytes()
    }

    fn sample_bytes(&self) -> usize {
        if self.depth > 8 {
            2
        } else {
            1
        }
    }
}

/// A plane that can be written.
#[derive(Clone, Copy)]
pub(crate) struct OutputPlane<'a> {
    pub layout: PlaneLayout,
    /// The bytes from the first to the last sample, or `None` if the image has no
    /// buffer for the plane.
    bytes: Option<&'a [PlaneByte]>,
}

impl<'a> OutputPlane<'a> {
    pub fn new(layout: PlaneLayout, bytes: Option<&'a [PlaneByte]>) -> Self {
        Self { layout, bytes }
    }

    /// The row `y`, or `None` if the plane has no buffer.
    pub fn row(&self, y: usize) -> Option<OutputRow<'a>> {
        Some(OutputRow(row(&self.layout, self.bytes?, y)))
    }
}

/// A plane whose samples have values.
#[derive(Clone, Copy)]
pub(crate) struct InputPlane<'a>(OutputPlane<'a>);

impl<'a> InputPlane<'a> {
    /// # Safety
    ///
    /// The bytes of all samples must have values.
    pub unsafe fn new(plane: OutputPlane<'a>) -> Self {
        Self(plane)
    }

    /// A plane whose bytes are known to have values.
    #[cfg(test)]
    pub fn of_values(plane: OutputPlane<'a>) -> Self {
        // SAFETY: the tests make the plane from an array of values.
        unsafe { Self::new(plane) }
    }

    pub fn layout(&self) -> &PlaneLayout {
        &self.0.layout
    }

    /// The row `y`, or `None` if the plane has no buffer.
    pub fn row(&self, y: usize) -> Option<InputRow<'a>> {
        self.0.row(y).map(|OutputRow(row)| InputRow(row))
    }
}

#[derive(Clone, Copy)]
enum Row<'a> {
    U8(&'a [PlaneByte]),
    U16(&'a [[PlaneByte; 2]]),
}

fn row<'a>(layout: &PlaneLayout, bytes: &'a [PlaneByte], y: usize) -> Row<'a> {
    let bytes = &bytes[layout.row_bytes * y..][..layout.width * layout.sample_bytes()];
    if layout.depth > 8 {
        Row::U16(bytes.as_chunks().0)
    } else {
        Row::U8(bytes)
    }
}

/// The samples of one row of an [`OutputPlane`].
#[derive(Clone, Copy)]
pub(crate) struct OutputRow<'a>(Row<'a>);

impl OutputRow<'_> {
    /// Stores a sample. A row of bytes keeps the low byte of `value`.
    pub fn set(&self, x: usize, value: u16) {
        match self.0 {
            Row::U8(samples) => samples[x].set(MaybeUninit::new(value as u8)),
            Row::U16(samples) => {
                let [first, second] = value.to_ne_bytes();
                samples[x][0].set(MaybeUninit::new(first));
                samples[x][1].set(MaybeUninit::new(second));
            }
        }
    }
}

/// The samples of one row of an [`InputPlane`].
#[derive(Clone, Copy)]
pub(crate) struct InputRow<'a>(Row<'a>);

impl InputRow<'_> {
    pub fn get(&self, x: usize) -> u16 {
        // SAFETY: `InputPlane::new` guarantees that samples have values, and this
        // module stores only bytes that have one.
        let value = |byte: &PlaneByte| unsafe { byte.get().assume_init() };
        match self.0 {
            Row::U8(samples) => value(&samples[x]).into(),
            Row::U16(samples) => {
                let [first, second] = &samples[x];
                u16::from_ne_bytes([value(first), value(second)])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_needs_no_value_and_rows_need_no_alignment() {
        let bytes = [const { Cell::new(MaybeUninit::uninit()) }; 9];
        let mut layout = PlaneLayout {
            width: 2,
            height: 2,
            row_bytes: 5,
            depth: 10,
        };
        assert_eq!(layout.size(), 9);
        assert!(OutputPlane::new(layout, None).row(0).is_none());

        let output = OutputPlane::new(layout, Some(&bytes));
        for (y, values) in [[1, 2], [3, 0x3ff]].iter().enumerate() {
            for (x, value) in values.iter().enumerate() {
                output.row(y).unwrap().set(x, *value);
            }
        }
        // SAFETY: the loop above stored all samples.
        let input = unsafe { InputPlane::new(output) };
        assert_eq!(input.row(0).unwrap().get(1), 2);
        assert_eq!(input.row(1).unwrap().get(1), 0x3ff);

        layout.depth = 8;
        let output = OutputPlane::new(layout, Some(&bytes));
        output.row(0).unwrap().set(0, 0x1fe);
        // SAFETY: only the sample that was stored is read.
        let input = unsafe { InputPlane::new(output) };
        assert_eq!(input.row(0).unwrap().get(0), 0xfe);
    }
}
