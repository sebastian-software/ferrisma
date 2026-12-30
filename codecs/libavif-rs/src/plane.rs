// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

//! The samples of one plane of an [`Image`](crate::image::Image).

#![warn(
    nonstandard_style,
    unused,
    missing_docs,
    unsafe_op_in_unsafe_fn,
    clippy::all
)]

use core::mem::MaybeUninit;
use core::ops::{BitAnd, BitOr};
use core::slice;

/// Image plane selection mask (`avifPlanesFlags`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Planes(u32);

impl Planes {
    /// YUV color planes (`AVIF_PLANES_YUV`).
    pub const YUV: Self = Self(1);
    /// Alpha plane (`AVIF_PLANES_A`).
    pub const ALPHA: Self = Self(2);
    /// All planes (`AVIF_PLANES_ALL`).
    pub const ALL: Self = Self(255);

    /// Raw `avifPlanesFlags` bitmask.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    pub(crate) const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
}

impl BitOr for Planes {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for Planes {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

/// The name of a plane of an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    /// Luma
    Y,
    /// Chroma U / Cb
    U,
    /// Chroma V / Cr
    V,
    /// Alpha
    A,
}

impl Channel {
    pub(crate) const ALL: [Self; 4] = [Self::Y, Self::U, Self::V, Self::A];

    pub(crate) fn is_chroma(self) -> bool {
        matches!(self, Self::U | Self::V)
    }

    /// Whether `planes` selects the plane.
    pub(crate) fn is_in(self, planes: Planes) -> bool {
        let flag = match self {
            Self::A => Planes::ALPHA,
            _ => Planes::YUV,
        };
        planes.contains(flag)
    }
}

/// One plane of an image.
///
/// Only the samples can be read. A decoder does not initialize the padding between two rows,
/// so no slice of bytes may contain it.
#[derive(Clone, Copy, Debug)]
pub struct Plane<'a> {
    /// From the first sample to the last one of the last row. The first
    /// `width * sample_bytes` bytes of every `row_bytes` are initialized.
    bytes: &'a [MaybeUninit<u8>],
    width: u32,
    height: u32,
    row_bytes: usize,
    sample_bytes: usize,
}

impl<'a> Plane<'a> {
    /// `None` if there are no samples, or if the rows overlap.
    ///
    /// # Safety
    ///
    /// `data` must point to `height` rows at a distance of `row_bytes` bytes. In each of them,
    /// `width` samples of `sample_bytes` bytes must have values. During `'a`, the plane must be
    /// valid, and nothing may change it.
    pub(crate) unsafe fn new(
        data: *const u8,
        (width, height): (u32, u32),
        row_bytes: usize,
        sample_bytes: usize,
    ) -> Option<Self> {
        let active = (width as usize).checked_mul(sample_bytes)?;
        if active == 0 || row_bytes < active {
            return None;
        }
        let len = (height as usize)
            .checked_sub(1)?
            .checked_mul(row_bytes)?
            .checked_add(active)?;
        isize::try_from(len).ok()?;
        Some(Self {
            // SAFETY: the caller guarantees it. The padding needs no values.
            bytes: unsafe { slice::from_raw_parts(data.cast(), len) },
            width,
            height,
            row_bytes,
            sample_bytes,
        })
    }

    #[cfg(feature = "codec-aom-encode")]
    pub(crate) fn as_ptr(&self) -> *const u8 {
        self.bytes.as_ptr().cast()
    }

    #[cfg(feature = "codec-aom-encode")]
    pub(crate) fn row_bytes(&self) -> usize {
        self.row_bytes
    }

    #[cfg(feature = "codec-aom-encode")]
    pub(crate) fn byte_len(&self) -> usize {
        self.bytes.len()
    }

    /// Samples per row.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Number of rows.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Bytes per sample: 1 for images with 8 bits, and 2 for higher depths.
    #[must_use]
    pub const fn sample_bytes(&self) -> usize {
        self.sample_bytes
    }

    /// The bytes of row `y`. Samples of two bytes have the byte order of the machine.
    #[must_use]
    pub fn row(&self, y: u32) -> Option<&'a [u8]> {
        self.row_slice(y, 0, self.width)
    }

    /// The bytes of `width` samples of row `y`, starting with sample `x`.
    #[must_use]
    pub fn row_slice(&self, y: u32, x: u32, width: u32) -> Option<&'a [u8]> {
        if y >= self.height || x.checked_add(width)? > self.width {
            return None;
        }
        // The products are not larger than the length of `bytes`.
        let start = y as usize * self.row_bytes + x as usize * self.sample_bytes;
        let samples = self
            .bytes
            .get(start..start + width as usize * self.sample_bytes)?;
        // SAFETY: these are samples of row `y`, and samples are initialized.
        Some(unsafe { samples.assume_init_ref() })
    }

    /// The samples of row `y`. `None` if they have more than 8 bits.
    #[must_use]
    pub fn row_u8(&self, y: u32) -> Option<&'a [u8]> {
        if self.sample_bytes == 1 {
            self.row(y)
        } else {
            None
        }
    }

    /// The samples of row `y`. `None` if they have 8 bits.
    #[must_use]
    pub fn row_u16(&self, y: u32) -> Option<&'a [u16]> {
        if self.sample_bytes != 2 {
            return None;
        }
        // SAFETY: two initialized bytes are always a valid `u16`.
        let (before, samples, after) = unsafe { self.row(y)?.align_to() };
        (before.is_empty() && after.is_empty()).then_some(samples)
    }
}

/// The type of a sample.
pub(crate) trait SampleType: Copy + Into<u32> + Send + Sync {
    /// The samples of row `y`. `None` if the plane does not have it, or has another type.
    fn row<'a>(plane: &Plane<'a>, y: u32) -> Option<&'a [Self]>;

    /// Drops the bits that do not fit.
    fn from_level(level: u32) -> Self;

    /// Rounds down. Values that do not fit become the nearest one that does.
    fn from_float(value: f32) -> Self;
}

impl SampleType for u8 {
    fn row<'a>(plane: &Plane<'a>, y: u32) -> Option<&'a [Self]> {
        plane.row_u8(y)
    }

    fn from_level(level: u32) -> Self {
        level as Self
    }

    fn from_float(value: f32) -> Self {
        value as Self
    }
}

impl SampleType for u16 {
    fn row<'a>(plane: &Plane<'a>, y: u32) -> Option<&'a [Self]> {
        plane.row_u16(y)
    }

    fn from_level(level: u32) -> Self {
        level as Self
    }

    fn from_float(value: f32) -> Self {
        value as Self
    }
}

/// Some rows of a plane that belongs to its image, to write them. There is no padding.
pub(crate) enum SamplesMut<'a> {
    U8(&'a mut [u8]),
    U16(&'a mut [u16]),
}

impl SamplesMut<'_> {
    pub fn len(&self) -> usize {
        match self {
            Self::U8(samples) => samples.len(),
            Self::U16(samples) => samples.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The first `count` samples and the others.
    pub fn split_at(self, count: usize) -> (Self, Self) {
        match self {
            Self::U8(samples) => {
                let (first, second) = samples.split_at_mut(count);
                (Self::U8(first), Self::U8(second))
            }
            Self::U16(samples) => {
                let (first, second) = samples.split_at_mut(count);
                (Self::U16(first), Self::U16(second))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(x: usize, y: usize) -> u8 {
        (20 * y + x) as u8
    }

    /// Rows whose padding is not initialized, like in a decoded image.
    fn padded_rows<T: Copy + From<u8>>(
        width: usize,
        height: usize,
        stride: usize,
    ) -> Vec<MaybeUninit<T>> {
        let mut samples = vec![MaybeUninit::uninit(); (height - 1) * stride + width];
        for (y, row) in samples.chunks_mut(stride).enumerate() {
            for (x, sample) in row[..width].iter_mut().enumerate() {
                sample.write(value(x, y).into());
            }
        }
        samples
    }

    fn check(plane: Plane) {
        let (width, size) = (plane.width(), plane.sample_bytes());
        for y in 0..plane.height() {
            let expected: Vec<u8> = (0..width as usize).map(|x| value(x, y as usize)).collect();
            let bytes = plane.row(y).unwrap();
            assert_eq!(bytes.len(), width as usize * size);
            if size == 1 {
                assert_eq!(plane.row_u8(y), Some(&expected[..]));
                assert_eq!(plane.row_u16(y), None);
            } else {
                let expected: Vec<u16> = expected.into_iter().map(u16::from).collect();
                assert_eq!(plane.row_u16(y), Some(&expected[..]));
                assert_eq!(plane.row_u8(y), None);
            }
            assert_eq!(plane.row_slice(y, 1, width - 1), Some(&bytes[size..]));
            assert_eq!(plane.row_slice(y, width, 0), Some(&[][..]));
            for (x, width) in [(width - 1, 2), (width, 1), (width + 1, 0), (u32::MAX, 2)] {
                assert_eq!(plane.row_slice(y, x, width), None);
            }
        }
        assert_eq!(plane.row(plane.height()), None);
    }

    /// The padding of a decoded image is not initialized. Miri finds a reference to it
    /// (docs/fuzzing.md).
    #[test]
    fn the_padding_is_never_read() {
        for (width, height, stride) in [(5, 3, 8), (3, 2, 7), (1, 1, 1), (4, 4, 4)] {
            let size = (width as u32, height as u32);
            let bytes = padded_rows::<u8>(width, height, stride);
            let words = padded_rows::<u16>(width, height, stride);
            // SAFETY: the vectors have these rows, and the samples have values.
            let planes = unsafe {
                [
                    Plane::new(bytes.as_ptr().cast(), size, stride, 1),
                    Plane::new(words.as_ptr().cast(), size, 2 * stride, 2),
                ]
            };
            for plane in planes {
                check(plane.unwrap());
            }
        }
    }

    #[test]
    fn a_plane_with_odd_addresses_has_no_samples_of_16_bits() {
        let words = [0x0101_u16; 6];
        // SAFETY: the plane has 11 bytes, and needs 8.
        let plane = unsafe { Plane::new(words.as_ptr().cast::<u8>().add(1), (2, 2), 4, 2) };
        let plane = plane.unwrap();
        for y in 0..2 {
            assert_eq!(plane.row_u16(y), None);
            assert_eq!(plane.row(y), Some(&[1; 4][..]));
        }
    }

    #[test]
    fn a_plane_has_samples_in_rows_that_do_not_overlap() {
        let bytes = [0; 8];
        for (size, row_bytes) in [
            ((0, 2), 4),
            ((4, 0), 4),
            ((4, 2), 3),
            ((4, u32::MAX), usize::MAX),
        ] {
            // SAFETY: there are no samples, or the function finds out that there cannot be a
            // plane like this.
            let plane = unsafe { Plane::new(bytes.as_ptr(), size, row_bytes, 1) };
            assert!(plane.is_none());
        }
    }
}
