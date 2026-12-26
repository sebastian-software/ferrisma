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

    fn value(channel: Channel, x: usize, y: usize) -> u8 {
        (100 * channel as usize + 20 * y + x) as u8
    }

    /// A plane whose padding is not initialized, like in a decoded image.
    fn padded_plane<T: Copy + From<u8>>(
        channel: Channel,
        width: usize,
        height: usize,
        stride: usize,
    ) -> Vec<MaybeUninit<T>> {
        let mut samples = vec![MaybeUninit::uninit(); (height - 1) * stride + width];
        for (y, row) in samples.chunks_mut(stride).enumerate() {
            for (x, sample) in row[..width].iter_mut().enumerate() {
                sample.write(value(channel, x, y).into());
            }
        }
        samples
    }

    fn check(plane: Plane, channel: Channel) {
        let (width, size) = (plane.width(), plane.sample_bytes());
        for y in 0..plane.height() {
            let expected: Vec<u8> = (0..width as usize)
                .map(|x| value(channel, x, y as usize))
                .collect();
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
        const CHANNELS: [Channel; 4] = [Channel::Y, Channel::U, Channel::V, Channel::A];
        for (depth, format, chroma) in [
            (8, PixelFormat::Yuv444, (5, 3)),
            (8, PixelFormat::Yuv420, (3, 2)),
            (10, PixelFormat::Yuv422, (3, 3)),
            (12, PixelFormat::Yuv400, (0, 0)),
        ] {
            let mut image = Image::new(5, 3, depth, format).unwrap();
            let (mut bytes, mut words) = (Vec::new(), Vec::new());
            for (index, channel) in CHANNELS.into_iter().enumerate() {
                let (width, height) = match channel {
                    Channel::Y | Channel::A => (5, 3),
                    _ => chroma,
                };
                if width == 0 {
                    continue;
                }
                let stride = width + 3 + index;
                let (data, row_bytes) = if depth == 8 {
                    bytes.push(padded_plane::<u8>(channel, width, height, stride));
                    (bytes.last_mut().unwrap().as_mut_ptr().cast(), stride)
                } else {
                    words.push(padded_plane::<u16>(channel, width, height, stride));
                    let plane = words.last_mut().unwrap();
                    (plane.as_mut_ptr().cast(), 2 * stride)
                };
                // SAFETY: the image does not own this plane, and nothing changes its samples.
                let raw = unsafe { image.raw.as_mut() };
                match channel {
                    Channel::A => (raw.alphaPlane, raw.alphaRowBytes) = (data, row_bytes as u32),
                    _ => {
                        raw.yuvPlanes[index] = data;
                        raw.yuvRowBytes[index] = row_bytes as u32;
                    }
                }
            }
            for channel in CHANNELS {
                let plane = image.as_ref().plane(channel);
                let is_missing =
                    format == PixelFormat::Yuv400 && matches!(channel, Channel::U | Channel::V);
                assert_eq!(plane.is_none(), is_missing);
                if let Some(plane) = plane {
                    check(plane, channel);
                }
            }
        }
    }

    #[test]
    fn a_plane_with_odd_addresses_has_no_samples_of_16_bits() {
        let mut image = Image::new(2, 2, 10, PixelFormat::Yuv400).unwrap();
        let mut words = [0x0101_u16; 6];
        // SAFETY: the plane has 11 bytes, and needs 8. The image does not own it.
        unsafe {
            let raw = image.raw.as_mut();
            raw.yuvPlanes[0] = words.as_mut_ptr().cast::<u8>().add(1);
            raw.yuvRowBytes[0] = 4;
        }
        let plane = image.as_ref().plane(Channel::Y).unwrap();
        for y in 0..2 {
            assert_eq!(plane.row_u16(y), None);
            assert_eq!(plane.row(y), Some(&[1; 4][..]));
        }
    }
}
