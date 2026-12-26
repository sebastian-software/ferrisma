//! Some rows of an [`Image`], to write them.

use std::marker::PhantomData;
use std::mem;
use std::ops::Range;
use std::slice;

use super::{check_result, Channel, Error, Image, Result, RgbImage};
use crate::avif::{
    avifImagePlane, avifImagePlaneHeight, avifImagePlaneRowBytes, avifImagePlaneWidth,
    avifImageSetViewRect,
};
use crate::reformat::avifImageRGBToYUV;
use crate::types::{avifCropRect, avifImage, AVIF_PIXEL_FORMAT_YUV400};

/// Some rows of the planes of an [`Image`].
///
/// [`split_at`](Self::split_at) makes parts of them that different threads can write.
pub struct ImageRowsMut<'a> {
    /// An image with only these rows. Its planes point into those of the [`Image`], and it
    /// has no buffers of its own.
    view: avifImage,
    lifetime: PhantomData<&'a mut Image>,
}

// SAFETY: this is the only access to the samples of these rows, like a mutable slice.
unsafe impl Send for ImageRowsMut<'_> {}

/// Rows of one plane.
pub struct PlaneMut<'a, T> {
    /// The samples from the first one of the first row to the last one of the last row.
    pub samples: &'a mut [T],
    /// The distance between two rows in samples.
    pub stride: usize,
}

impl Image {
    /// The selected rows of all planes that are allocated.
    ///
    /// With 4:2:0, the first row must have an even number, unless there are no rows.
    pub fn rows_mut(&mut self, rows: Range<u32>) -> Result<ImageRowsMut<'_>> {
        Ok(ImageRowsMut {
            // SAFETY: the image is valid, and it is borrowed as long as the rows are.
            view: view(unsafe { self.raw.as_ref() }, rows)?,
            lifetime: PhantomData,
        })
    }
}

fn view(image: &avifImage, rows: Range<u32>) -> Result<avifImage> {
    if rows.start > rows.end || rows.end > image.height {
        return Err(Error::invalid_argument("the range of rows is not valid"));
    }
    let rect = avifCropRect {
        x: 0,
        // No rows can come after a last one with an odd number.
        y: if rows.is_empty() { 0 } else { rows.start },
        width: image.width,
        height: rows.end - rows.start,
    };
    // SAFETY: an image can be all zeros. Then it has no buffers.
    let mut view = unsafe { mem::zeroed() };
    // SAFETY: both images are valid. The rows are in the image.
    check_result(unsafe { avifImageSetViewRect(&mut view, image, &rect) })?;
    Ok(view)
}

impl<'a> ImageRowsMut<'a> {
    /// Width of the image in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.view.width
    }

    /// How many rows these are.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.view.height
    }

    /// The first `rows` rows and the others.
    ///
    /// With 4:2:0, `rows` must be even or [`height`](Self::height).
    pub fn split_at(self, rows: u32) -> Result<(Self, Self)> {
        let part = |rows| {
            Ok(Self {
                view: view(&self.view, rows)?,
                lifetime: PhantomData,
            })
        };
        Ok((part(0..rows)?, part(rows..self.view.height)?))
    }

    /// Converts RGB to the samples of these rows, as [`Image::from_rgb`] does.
    ///
    /// All planes that this writes must be allocated.
    pub fn from_rgb(&mut self, rgb: &RgbImage<'_>) -> Result<()> {
        if (rgb.width(), rgb.height()) != (self.width(), self.height()) {
            return Err(Error::invalid_argument(format!(
                "the RGB image has {}x{} pixels, and the rows have {}x{}",
                rgb.width(),
                rgb.height(),
                self.width(),
                self.height(),
            )));
        }
        let [y, u, v] = self.view.yuvPlanes.map(|plane| !plane.is_null());
        let has_color = y && (u && v || self.view.yuvFormat == AVIF_PIXEL_FORMAT_YUV400);
        let has_alpha = !self.view.alphaPlane.is_null();
        if !has_color || rgb.format().has_alpha() && !rgb.ignore_alpha() && !has_alpha {
            return Err(Error::invalid_argument("the image has no planes"));
        }
        check_result(rgb.with_raw_const(|rgb| {
            // SAFETY: the RGB image is valid and has the size of the view. The view has all
            // planes that the function writes, so it does not allocate any.
            unsafe { avifImageRGBToYUV(&mut self.view, rgb) }
        }))
    }

    /// The planes as 8-bit samples, by [`Channel`]. `None` if the image has a higher depth.
    pub fn planes_u8_mut(&mut self) -> Option<[Option<PlaneMut<'_, u8>>; 4]> {
        // SAFETY: samples of images with this depth are `u8`.
        (self.view.depth <= 8).then(|| CHANNELS.map(|channel| unsafe { self.plane(channel) }))
    }

    /// The planes as samples of more than 8 bits, by [`Channel`]. `None` if the image has a
    /// lower depth.
    pub fn planes_u16_mut(&mut self) -> Option<[Option<PlaneMut<'_, u16>>; 4]> {
        // SAFETY: samples of images with this depth are `u16`.
        (self.view.depth > 8).then(|| CHANNELS.map(|channel| unsafe { self.plane(channel) }))
    }

    /// # Safety
    ///
    /// `T` must be the type of the samples. During `'b`, nothing else may access the plane.
    unsafe fn plane<'b, T>(&self, channel: Channel) -> Option<PlaneMut<'b, T>> {
        let channel = channel.to_raw();
        // SAFETY: the view is valid.
        let (data, row_bytes, width, height) = unsafe {
            (
                avifImagePlane(&self.view, channel).cast::<T>(),
                avifImagePlaneRowBytes(&self.view, channel) as usize,
                avifImagePlaneWidth(&self.view, channel) as usize,
                avifImagePlaneHeight(&self.view, channel) as usize,
            )
        };
        let stride = row_bytes / mem::size_of::<T>();
        let is_valid = data.is_aligned() && row_bytes.is_multiple_of(mem::size_of::<T>());
        if data.is_null() || !is_valid || width == 0 || stride < width {
            return None;
        }
        let len = height
            .checked_sub(1)?
            .checked_mul(stride)?
            .checked_add(width)?;
        isize::try_from(len.checked_mul(mem::size_of::<T>())?).ok()?;
        Some(PlaneMut {
            // SAFETY: the plane has these samples. All of them have values, because planes
            // are allocated with zeros. The caller guarantees the rest.
            samples: unsafe { slice::from_raw_parts_mut(data, len) },
            stride,
        })
    }
}

const CHANNELS: [Channel; 4] = [Channel::Y, Channel::U, Channel::V, Channel::A];

#[cfg(test)]
mod tests {
    use super::super::{PixelFormat, Planes, RgbFormat};
    use super::*;

    fn image(depth: u32, format: PixelFormat, planes: Planes) -> Image {
        let mut image = Image::new(5, 7, depth, format).unwrap();
        image.allocate_planes(planes).unwrap();
        image
    }

    #[test]
    fn parts_have_their_own_rows() {
        let mut image = image(8, PixelFormat::Yuv420, Planes::ALL);
        let (mut first, mut second) = image.rows_mut(0..7).unwrap().split_at(4).unwrap();
        assert_eq!((first.height(), second.height()), (4, 3));
        for (rows, value) in [(&mut first, 1), (&mut second, 2)] {
            for plane in rows.planes_u8_mut().unwrap() {
                plane.unwrap().samples.fill(value);
            }
            assert!(rows.planes_u16_mut().is_none());
        }
        for (channel, width, rows) in [
            (Channel::Y, 5, [1, 1, 1, 1, 2, 2, 2].as_slice()),
            (Channel::U, 3, &[1, 1, 2, 2]),
            (Channel::V, 3, &[1, 1, 2, 2]),
            (Channel::A, 5, &[1, 1, 1, 1, 2, 2, 2]),
        ] {
            for (y, value) in (0..).zip(rows) {
                assert_eq!(
                    image.plane_row_u8(channel, y),
                    Some(&vec![*value; width][..])
                );
            }
        }
    }

    #[test]
    fn parts_can_be_written_by_other_threads() {
        let mut image = image(10, PixelFormat::Yuv444, Planes::YUV);
        let (mut first, mut second) = image.rows_mut(1..7).unwrap().split_at(3).unwrap();
        std::thread::scope(|scope| {
            for (rows, value) in [(&mut first, 0x101), (&mut second, 0x202)] {
                scope.spawn(move || {
                    let [y, u, v, a] = rows.planes_u16_mut().unwrap();
                    assert!(a.is_none());
                    for plane in [y, u, v] {
                        plane.unwrap().samples.fill(value);
                    }
                });
            }
        });
        let rows = (0..7).map(|y| image.plane_row_u16(Channel::V, y).unwrap()[4]);
        assert!(rows.eq([0, 0x101, 0x101, 0x101, 0x202, 0x202, 0x202]));
    }

    #[test]
    fn rows_must_be_in_the_image_and_start_with_a_row_of_chroma() {
        let mut image = image(8, PixelFormat::Yuv420, Planes::YUV);
        #[allow(clippy::reversed_empty_ranges)]
        for rows in [0..8, 8..8, 1..3, 4..2] {
            assert!(image.rows_mut(rows).is_err());
        }
        for rows in [3, 8] {
            assert!(image.rows_mut(0..7).unwrap().split_at(rows).is_err());
        }
        for rows in [0, 7] {
            let (first, second) = image.rows_mut(0..7).unwrap().split_at(rows).unwrap();
            assert_eq!((first.height(), second.height()), (rows, 7 - rows));
            for mut part in [first, second] {
                let [y, ..] = part.planes_u8_mut().unwrap();
                assert_eq!(y.is_some(), part.height() != 0);
            }
        }
    }

    #[test]
    fn parts_give_the_samples_of_the_whole_image() {
        let pixels: Vec<u8> = (0..5 * 7 * 4).map(|i| (i * 37 % 251) as u8).collect();
        let rgb = |rows: Range<usize>| {
            let height = rows.len() as u32;
            let pixels = &pixels[rows.start * 20..rows.end * 20];
            RgbImage::from_borrowed_u8(5, height, RgbFormat::Rgba, pixels, 20).unwrap()
        };
        let mut whole = image(8, PixelFormat::Yuv420, Planes::ALL);
        whole.from_rgb(&rgb(0..7)).unwrap();
        let mut parts = image(8, PixelFormat::Yuv420, Planes::ALL);
        let (mut first, mut second) = parts.rows_mut(0..7).unwrap().split_at(2).unwrap();
        first.from_rgb(&rgb(0..2)).unwrap();
        second.from_rgb(&rgb(2..7)).unwrap();
        assert!(second.from_rgb(&rgb(0..2)).is_err());
        for channel in CHANNELS {
            for y in 0..7 {
                assert_eq!(
                    whole.plane_row_u8(channel, y),
                    parts.plane_row_u8(channel, y)
                );
            }
        }
    }

    #[test]
    fn a_conversion_does_not_add_planes() {
        let pixels = [0; 5 * 7 * 4];
        let mut rgb = RgbImage::from_borrowed_u8(5, 7, RgbFormat::Rgba, &pixels, 20).unwrap();
        let mut empty = Image::new(5, 7, 8, PixelFormat::Yuv444).unwrap();
        assert!(empty.rows_mut(0..7).unwrap().from_rgb(&rgb).is_err());
        let mut opaque = image(8, PixelFormat::Yuv444, Planes::YUV);
        assert!(opaque.rows_mut(0..7).unwrap().from_rgb(&rgb).is_err());
        rgb.set_ignore_alpha(true);
        opaque.rows_mut(0..7).unwrap().from_rgb(&rgb).unwrap();
        assert!(!opaque.has_alpha_plane());
    }
}
