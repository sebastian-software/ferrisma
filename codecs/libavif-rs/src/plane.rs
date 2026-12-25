// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

//! The planes of an [`avifImage`](crate::types::avifImage) as the safe modules
//! read and write them. `avifImage::planes` makes them.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use core::cell::Cell;

/// Planes that were selected from one image, in the order Y, U, V, A.
pub(crate) struct Planes<'a> {
    pub depth: u32,
    pub planes: Vec<Plane<'a>>,
}

/// One plane of an image.
///
/// The samples are cells because the C API allows an operation to write to one of
/// its inputs.
#[derive(Clone, Copy)]
pub(crate) struct Plane<'a> {
    pub width: usize,
    pub height: usize,
    /// The distance between two rows in bytes.
    pub row_bytes: usize,
    /// Whether a sample has two bytes, in the byte order of the target.
    pub is_u16: bool,
    /// All bytes from the first to the last sample, or `None` if the image has no
    /// buffer for the plane.
    pub bytes: Option<&'a [Cell<u8>]>,
}

/// The samples of one row of a plane.
#[derive(Clone, Copy)]
pub(crate) enum Row<'a> {
    U8(&'a [Cell<u8>]),
    U16(&'a [[Cell<u8>; 2]]),
}

impl<'a> Plane<'a> {
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// The number of bytes from the first to the last sample.
    pub fn size(&self) -> usize {
        if self.is_empty() {
            return 0;
        }
        self.row_bytes * (self.height - 1) + self.width * self.sample_bytes()
    }

    /// The row `y`, or `None` if the plane has no buffer.
    pub fn row(&self, y: usize) -> Option<Row<'a>> {
        let bytes = &self.bytes?[self.row_bytes * y..][..self.width * self.sample_bytes()];
        Some(if self.is_u16 {
            Row::U16(bytes.as_chunks().0)
        } else {
            Row::U8(bytes)
        })
    }

    fn sample_bytes(&self) -> usize {
        if self.is_u16 {
            2
        } else {
            1
        }
    }
}

impl Row<'_> {
    pub fn get(&self, x: usize) -> u16 {
        match self {
            Row::U8(samples) => samples[x].get().into(),
            Row::U16(samples) => {
                let [first, second] = &samples[x];
                u16::from_ne_bytes([first.get(), second.get()])
            }
        }
    }

    /// Stores a sample. A row of bytes keeps the low byte of `value`.
    pub fn set(&self, x: usize, value: u16) {
        match self {
            Row::U8(samples) => samples[x].set(value as u8),
            Row::U16(samples) => {
                let [first, second] = value.to_ne_bytes();
                samples[x][0].set(first);
                samples[x][1].set(second);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_skip_the_padding_and_need_no_alignment() {
        let bytes: Vec<Cell<u8>> = (0..12).map(Cell::new).collect();
        let mut plane = Plane {
            width: 2,
            height: 2,
            row_bytes: 5,
            is_u16: true,
            bytes: None,
        };
        assert_eq!(plane.size(), 9);
        assert!(plane.row(0).is_none());

        plane.bytes = Some(&bytes[..9]);
        let row = plane.row(1).unwrap();
        assert_eq!(row.get(1), u16::from_ne_bytes([7, 8]));
        row.set(0, u16::from_ne_bytes([50, 60]));
        assert_eq!((bytes[5].get(), bytes[6].get()), (50, 60));

        plane.is_u16 = false;
        plane.row(0).unwrap().set(1, 0x1ff);
        assert_eq!(bytes[1].get(), 0xff);
    }
}
