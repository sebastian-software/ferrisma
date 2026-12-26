//! Some rows of an [`Image`], to write them.

use std::ops::Range;

use super::{check_result, Error, Image, Result, RgbImage};
use crate::image::Header;
use crate::plane::{Channel, SamplesMut};
use crate::reformat::avifImageRGBToYUV;
use crate::types::AVIF_PIXEL_FORMAT_YUV400;

/// Some rows of the planes of an [`Image`].
///
/// [`split_at`](Self::split_at) makes parts of them that different threads can write.
pub struct ImageRowsMut<'a> {
    /// The header of an image with only these rows
    header: Header,
    /// By [`Channel`]. A plane has the rows that the header says.
    planes: [Option<SamplesMut<'a>>; 4],
}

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
    /// With 4:2:0, the start of the range must be even, and the end must be even or
    /// [`height`](Self::height), unless there are no rows.
    pub fn rows_mut(&mut self, rows: Range<u32>) -> Result<ImageRowsMut<'_>> {
        if rows.start > rows.end || rows.end > self.height() {
            return Err(Error::invalid_argument("the range of rows is not valid"));
        }
        let all = ImageRowsMut {
            header: *self.0,
            planes: self.0.samples_mut(),
        };
        // No rows can come after a last one with an odd number.
        let start = if rows.is_empty() { 0 } else { rows.start };
        let (_, rest) = all.split_at(start)?;
        let (rows, _) = rest.split_at(rows.end - rows.start)?;
        Ok(rows)
    }
}

impl<'a> ImageRowsMut<'a> {
    /// Width of the image in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.header.width
    }

    /// How many rows these are.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.header.height
    }

    /// The first `rows` rows and the others.
    ///
    /// With 4:2:0, `rows` must be even or [`height`](Self::height).
    pub fn split_at(self, rows: u32) -> Result<(Self, Self)> {
        let Some(rest) = self.height().checked_sub(rows) else {
            return Err(Error::invalid_argument("the range of rows is not valid"));
        };
        let has_shared_rows =
            self.header.format != AVIF_PIXEL_FORMAT_YUV400 && self.header.chroma_shift().1 != 0;
        if has_shared_rows && !rows.is_multiple_of(2) && rest != 0 {
            return Err(Error::invalid_argument(
                "both parts have pixels of the same chroma samples",
            ));
        }
        let part = |height| Header {
            height,
            ..self.header
        };
        let (first, second) = (part(rows), part(rest));
        let mut first_planes = [const { None }; 4];
        let mut second_planes = [const { None }; 4];
        for (channel, samples) in Channel::ALL.into_iter().zip(self.planes) {
            let (width, height) = first.plane_size(channel);
            let Some(samples) = samples else { continue };
            let (above, below) = samples.split_at(width as usize * height as usize);
            first_planes[channel as usize] = Some(above);
            second_planes[channel as usize] = Some(below);
        }
        Ok((
            Self {
                header: first,
                planes: first_planes,
            },
            Self {
                header: second,
                planes: second_planes,
            },
        ))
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
        let [y, u, v, a] = self.planes.each_ref().map(Option::is_some);
        let has_color = y && (u && v || self.header.format == AVIF_PIXEL_FORMAT_YUV400);
        if !has_color || rgb.format().has_alpha() && !rgb.ignore_alpha() && !a {
            return Err(Error::invalid_argument("the image has no planes"));
        }
        let mut image = self.header.as_c_mut(&mut self.planes);
        check_result(rgb.with_raw_const(|rgb| {
            // SAFETY: the RGB image is valid and has the size of these rows. The image has all
            // planes that the function writes.
            unsafe { avifImageRGBToYUV(&mut image, rgb) }
        }))
    }

    /// The planes as 8-bit samples, by [`Channel`]. `None` if the image has a higher depth.
    pub fn planes_u8_mut(&mut self) -> Option<[Option<PlaneMut<'_, u8>>; 4]> {
        (self.header.sample_bytes() == 1).then(|| {
            self.planes_mut(|samples| match samples {
                SamplesMut::U8(samples) => Some(samples),
                SamplesMut::U16(_) => None,
            })
        })
    }

    /// The planes as samples of more than 8 bits, by [`Channel`]. `None` if the image has a
    /// lower depth.
    pub fn planes_u16_mut(&mut self) -> Option<[Option<PlaneMut<'_, u16>>; 4]> {
        (self.header.sample_bytes() == 2).then(|| {
            self.planes_mut(|samples| match samples {
                SamplesMut::U8(_) => None,
                SamplesMut::U16(samples) => Some(samples),
            })
        })
    }

    /// The planes with samples of the type that `get` returns.
    fn planes_mut<'b, T>(
        &'b mut self,
        get: impl Fn(&'b mut SamplesMut<'a>) -> Option<&'b mut [T]>,
    ) -> [Option<PlaneMut<'b, T>>; 4] {
        let header = self.header;
        let mut channels = Channel::ALL.into_iter();
        self.planes.each_mut().map(|samples| {
            let (width, _) = header.plane_size(channels.next()?);
            let samples = samples.as_mut().filter(|samples| !samples.is_empty())?;
            Some(PlaneMut {
                samples: get(samples)?,
                stride: width as usize,
            })
        })
    }
}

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
    fn rows_must_be_in_the_image_and_have_whole_rows_of_chroma() {
        let mut image = image(8, PixelFormat::Yuv420, Planes::YUV);
        #[allow(clippy::reversed_empty_ranges)]
        for rows in [0..8, 8..8, 1..3, 0..3, 4..2] {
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
        for channel in Channel::ALL {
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
