//! The planes of an [`Image`](super::Image), to read them.

use std::mem::MaybeUninit;
use std::slice;

use super::{Channel, ImageRef};
use crate::avif;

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

impl<'a> ImageRef<'a> {
    /// The plane of `channel`. `None` if the image does not have it.
    #[must_use]
    pub fn plane(&self, channel: Channel) -> Option<Plane<'a>> {
        let (width, height) = (self.plane_width(channel), self.plane_height(channel));
        let row_bytes = self.plane_row_bytes(channel) as usize;
        let sample_bytes = if self.uses_u16() { 2 } else { 1 };
        // SAFETY: the image is valid.
        let data = unsafe { avif::avifImagePlane(self.raw.as_ptr(), channel.to_raw()) };
        let active = (width as usize).checked_mul(sample_bytes)?;
        if data.is_null() || active == 0 || row_bytes < active {
            return None;
        }
        let len = (height as usize)
            .checked_sub(1)?
            .checked_mul(row_bytes)?
            .checked_add(active)?;
        isize::try_from(len).ok()?;
        Some(Plane {
            // SAFETY: a plane has `row_bytes` bytes for each row and all samples of the last
            // one. It is valid and nothing changes it during `'a`.
            bytes: unsafe { slice::from_raw_parts(data.cast(), len) },
            width,
            height,
            row_bytes,
            sample_bytes,
        })
    }
}

impl<'a> Plane<'a> {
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

#[cfg(test)]
mod tests {
    use super::super::{Image, PixelFormat};
    use super::*;

    /// The padding of a decoded image is not initialized. Miri finds a reference to it
    /// (docs/fuzzing.md).
    #[test]
    fn the_padding_is_never_read() {
        const WIDTH: usize = 5;
        const STRIDE: usize = 8;
        let mut image = Image::new(WIDTH as u32, 3, 10, PixelFormat::Yuv400).unwrap();
        let mut samples = [MaybeUninit::<u16>::uninit(); 2 * STRIDE + WIDTH];
        for (y, row) in samples.chunks_mut(STRIDE).enumerate() {
            for (x, sample) in row[..WIDTH].iter_mut().enumerate() {
                sample.write((100 * y + x) as u16);
            }
        }
        // SAFETY: the image does not own this plane, and nothing changes its samples.
        unsafe {
            let raw = image.raw.as_mut();
            raw.yuvPlanes[0] = samples.as_mut_ptr().cast();
            raw.yuvRowBytes[0] = 2 * STRIDE as u32;
        }
        let plane = image.as_ref().plane(Channel::Y).unwrap();
        assert_eq!(
            (plane.width(), plane.height(), plane.sample_bytes()),
            (5, 3, 2)
        );
        for y in 0..3 {
            let expected: Vec<u16> = (0..5).map(|x| 100 * y as u16 + x).collect();
            assert_eq!(plane.row_u16(y), Some(&expected[..]));
            assert_eq!(plane.row_u8(y), None);
            let bytes = plane.row(y).unwrap();
            assert_eq!(bytes.len(), 10);
            assert_eq!(plane.row_slice(y, 3, 2), Some(&bytes[6..]));
            assert_eq!(plane.row_slice(y, 5, 0), Some(&[][..]));
            for (x, width) in [(4, 2), (5, 1), (6, 0), (u32::MAX, 2)] {
                assert_eq!(plane.row_slice(y, x, width), None);
            }
        }
        assert_eq!(plane.row(3), None);
        for channel in [Channel::U, Channel::V, Channel::A] {
            assert!(image.as_ref().plane(channel).is_none());
        }
        // SAFETY: the image is valid.
        unsafe { image.raw.as_mut() }.yuvPlanes[0] = std::ptr::null_mut();
    }
}
