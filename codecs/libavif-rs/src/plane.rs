// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

//! The planes of an [`avifImage`](crate::types::avifImage) as the safe modules
//! read and write them. `avifImage::input_planes` and `avifImage::output_planes`
//! make them.
//!
//! A plane can overlap another one, because the C API allows an operation to write
//! to one of its inputs. An input can be read-only, and the padding between two rows
//! can have no value. So the planes have pointers, not slices, and access only their
//! samples.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::marker::PhantomData;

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

    /// The distance of a row from the first one, or zero if rows have no samples.
    fn row_offset(&self, y: usize) -> usize {
        assert!(y < self.height);
        if self.width == 0 {
            0
        } else {
            y * self.row_bytes
        }
    }

    fn is_u16(&self) -> bool {
        self.depth > 8
    }
}

/// A plane that can be written.
#[derive(Clone, Copy)]
pub(crate) struct OutputPlane<'a> {
    /// Private, because the accesses rely on it.
    layout: PlaneLayout,
    /// Null if the image has no buffer for the plane.
    data: *mut u8,
    lifetime: PhantomData<&'a [u8]>,
}

impl<'a> OutputPlane<'a> {
    /// # Safety
    ///
    /// Unless `data` is null, the samples at the positions of `layout` must be valid
    /// for writes during `'a`, and no other thread may access them. Only planes and
    /// rows access them during `'a`.
    pub unsafe fn new(layout: PlaneLayout, data: *mut u8) -> Self {
        Self {
            layout,
            data,
            lifetime: PhantomData,
        }
    }

    pub fn layout(&self) -> PlaneLayout {
        self.layout
    }

    /// The row `y`, or `None` if the plane has no buffer.
    pub fn row(&self, y: usize) -> Option<OutputRow<'_>> {
        (!self.data.is_null()).then(|| OutputRow {
            layout: &self.layout,
            // SAFETY: `new` guarantees that the plane has the first sample of the row.
            // Without samples, the offset is zero.
            data: unsafe { self.data.add(self.layout.row_offset(y)) },
        })
    }
}

/// The samples of one row of an [`OutputPlane`].
pub(crate) struct OutputRow<'a> {
    layout: &'a PlaneLayout,
    data: *mut u8,
}

impl OutputRow<'_> {
    /// Stores a sample. A sample of one byte keeps the low byte of `value`.
    pub fn set(&self, x: usize, value: u16) {
        assert!(x < self.layout.width);
        // SAFETY: `OutputPlane::new` guarantees that the sample is valid for writes.
        unsafe {
            if self.layout.is_u16() {
                self.data.cast::<u16>().add(x).write_unaligned(value);
            } else {
                self.data.add(x).write(value as u8);
            }
        }
    }
}

/// A plane that can be read.
#[derive(Clone, Copy)]
pub(crate) struct InputPlane<'a> {
    /// Private, because the accesses rely on it.
    layout: PlaneLayout,
    /// Null if the image has no buffer for the plane.
    data: *const u8,
    lifetime: PhantomData<&'a [u8]>,
}

impl<'a> InputPlane<'a> {
    /// # Safety
    ///
    /// Unless `data` is null, the samples at the positions of `layout` must be valid
    /// for reads during `'a`, and no other thread may write to them. Samples that are
    /// read must have values. Only an [`OutputRow`] writes to them during `'a`.
    pub unsafe fn new(layout: PlaneLayout, data: *const u8) -> Self {
        Self {
            layout,
            data,
            lifetime: PhantomData,
        }
    }

    pub fn layout(&self) -> PlaneLayout {
        self.layout
    }

    /// The row `y`, or `None` if the plane has no buffer.
    pub fn row(&self, y: usize) -> Option<InputRow<'a>> {
        (!self.data.is_null()).then(|| InputRow {
            width: self.layout.width,
            is_u16: self.layout.is_u16(),
            // SAFETY: `new` guarantees that the plane has the first sample of the row.
            // Without samples, the offset is zero.
            data: unsafe { self.data.add(self.layout.row_offset(y)) },
            lifetime: PhantomData,
        })
    }
}

/// The samples of one row of an [`InputPlane`].
#[derive(Clone, Copy)]
pub(crate) struct InputRow<'a> {
    width: usize,
    is_u16: bool,
    data: *const u8,
    lifetime: PhantomData<&'a [u8]>,
}

impl InputRow<'_> {
    pub fn get(&self, x: usize) -> u16 {
        assert!(x < self.width);
        // SAFETY: `InputPlane::new` guarantees that the sample is valid for reads and
        // has a value.
        unsafe {
            if self.is_u16 {
                self.data.cast::<u16>().add(x).read_unaligned()
            } else {
                self.data.add(x).read().into()
            }
        }
    }
}

/// Planes of one row for the tests of safe modules.
#[cfg(test)]
pub(crate) mod test {
    use super::*;
    use core::cell::Cell;

    fn layout(width: usize) -> PlaneLayout {
        PlaneLayout {
            width,
            height: 1,
            row_bytes: width,
            depth: 8,
        }
    }

    pub fn output(bytes: &[Cell<u8>]) -> OutputPlane<'_> {
        // SAFETY: the plane has the bytes as samples, and cells can be written.
        unsafe { OutputPlane::new(layout(bytes.len()), bytes.as_ptr().cast_mut().cast()) }
    }

    pub fn input(bytes: &[Cell<u8>]) -> InputPlane<'_> {
        // SAFETY: the plane has the bytes as samples.
        unsafe { InputPlane::new(layout(bytes.len()), bytes.as_ptr().cast()) }
    }

    pub fn input_without_buffer(width: usize) -> InputPlane<'static> {
        // SAFETY: null is allowed.
        unsafe { InputPlane::new(layout(width), core::ptr::null()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;

    #[test]
    fn padding_needs_no_value_and_rows_need_no_alignment() {
        let mut bytes = [MaybeUninit::<u8>::uninit(); 10];
        let layout = PlaneLayout {
            width: 2,
            height: 2,
            row_bytes: 5,
            depth: 10,
        };
        // SAFETY: the array has two rows of four bytes at a distance of five bytes. The
        // loop stores all samples before they are read.
        unsafe {
            let data = bytes.as_mut_ptr().cast::<u8>();
            let output = OutputPlane::new(layout, data);
            let input = InputPlane::new(layout, data);
            for (y, values) in [[1, 2], [3, 0x3ff]].iter().enumerate() {
                for (x, value) in values.iter().enumerate() {
                    output.row(y).unwrap().set(x, *value);
                    assert_eq!(input.row(y).unwrap().get(x), *value);
                }
            }
        }
    }

    #[test]
    fn rows_without_samples_need_no_memory() {
        let layout = PlaneLayout {
            width: 0,
            height: 2,
            row_bytes: usize::MAX,
            depth: 8,
        };
        let mut byte = 0;
        // SAFETY: the planes have no samples.
        let (output, input) = unsafe {
            (
                OutputPlane::new(layout, &mut byte),
                InputPlane::new(layout, &byte),
            )
        };
        assert!(output.row(1).is_some());
        assert!(input.row(1).is_some());
    }

    #[test]
    fn inputs_can_be_read_only() {
        static BYTES: [u8; 3] = [7, 8, 9];
        let layout = PlaneLayout {
            width: 3,
            height: 1,
            row_bytes: 3,
            depth: 8,
        };
        // SAFETY: the plane has the bytes as samples.
        let input = unsafe { InputPlane::new(layout, BYTES.as_ptr()) };
        assert_eq!(input.row(0).unwrap().get(2), 9);
    }
}
