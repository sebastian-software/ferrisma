//! Interleaved pixels with red, green and blue, or with gray.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::plane::SamplesMut;

/// Interleaved RGB or grayscale format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RgbFormat {
    /// 3-channel RGB.
    Rgb,
    /// 4-channel RGBA.
    Rgba,
    /// 4-channel ARGB.
    Argb,
    /// 3-channel BGR.
    Bgr,
    /// 4-channel BGRA.
    Bgra,
    /// 4-channel ABGR.
    Abgr,
    /// Packed 16-bit RGB565 (decode only, depth 8).
    Rgb565,
    /// 1-channel gray.
    Gray,
    /// 2-channel gray + alpha.
    GrayAlpha,
    /// 2-channel alpha + gray.
    AGray,
}

/// Chroma upsampling filter for YUV-to-RGB conversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChromaUpsampling {
    /// The same as [`Self::Bilinear`].
    Automatic,
    /// The same as [`Self::Nearest`].
    Fastest,
    /// The same as [`Self::Bilinear`].
    BestQuality,
    /// Pixels with the same chroma sample have the same chroma.
    Nearest,
    /// The chroma of a pixel is a mix of the four nearest samples.
    Bilinear,
}

/// Chroma downsampling filter for RGB-to-YUV conversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChromaDownsampling {
    /// The same as [`Self::Average`].
    Automatic,
    /// The same as [`Self::Average`].
    Fastest,
    /// The same as [`Self::Average`].
    BestQuality,
    /// The average of the pixels that share a chroma sample.
    Average,
    /// `SharpYUV` for 4:2:0, which is slower and keeps edges sharper.
    SharpYuv,
}

impl RgbFormat {
    /// Number of channels per pixel.
    #[must_use]
    pub fn channel_count(self) -> u32 {
        match self {
            Self::Gray => 1,
            Self::GrayAlpha | Self::AGray => 2,
            Self::Rgb | Self::Bgr | Self::Rgb565 => 3,
            Self::Rgba | Self::Argb | Self::Bgra | Self::Abgr => 4,
        }
    }

    /// Whether this format carries an alpha channel.
    #[must_use]
    pub fn has_alpha(self) -> bool {
        self.alpha_position().is_some()
    }

    /// Whether this format is a grayscale format.
    #[must_use]
    pub fn is_gray(self) -> bool {
        self.gray_position().is_some()
    }

    /// Bytes per pixel for a given bit depth (`8`, `10`, `12`, or `16`).
    #[must_use]
    pub fn pixel_size(self, depth: u32) -> u32 {
        if self == Self::Rgb565 {
            2
        } else {
            self.channel_count() * if depth > 8 { 2 } else { 1 }
        }
    }

    /// How many samples a pixel has. RGB565 has one with 16 bits.
    pub(crate) fn pixel_samples(self) -> usize {
        match self {
            Self::Rgb565 => 1,
            _ => self.channel_count() as usize,
        }
    }

    /// Whether the samples have 16 bits.
    pub(crate) fn has_wide_samples(self, depth: u32) -> bool {
        depth > 8 || self == Self::Rgb565
    }

    /// The positions of red, green and blue in a pixel, if they have their own samples.
    pub(crate) fn color_positions(self) -> Option<[usize; 3]> {
        match self {
            Self::Rgb | Self::Rgba => Some([0, 1, 2]),
            Self::Argb => Some([1, 2, 3]),
            Self::Bgr | Self::Bgra => Some([2, 1, 0]),
            Self::Abgr => Some([3, 2, 1]),
            Self::Rgb565 | Self::Gray | Self::GrayAlpha | Self::AGray => None,
        }
    }

    pub(crate) fn gray_position(self) -> Option<usize> {
        match self {
            Self::Gray | Self::GrayAlpha => Some(0),
            Self::AGray => Some(1),
            _ => None,
        }
    }

    pub(crate) fn alpha_position(self) -> Option<usize> {
        match self {
            Self::Argb | Self::Abgr | Self::AGray => Some(0),
            Self::GrayAlpha => Some(1),
            Self::Rgba | Self::Bgra => Some(3),
            Self::Rgb | Self::Bgr | Self::Rgb565 | Self::Gray => None,
        }
    }
}

/// How to use the samples. [`RgbImage`](crate::safe::RgbImage) has checked the depth.
#[derive(Clone, Copy)]
pub(crate) struct RgbHeader {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub format: RgbFormat,
    pub upsampling: ChromaUpsampling,
    pub downsampling: ChromaDownsampling,
    pub ignore_alpha: bool,
    /// Whether the color values are already multiplied with alpha
    pub is_premultiplied: bool,
    /// Whether the samples are floating-point numbers with 16 bits
    pub is_float: bool,
    pub max_threads: u32,
}

pub(crate) enum Samples<'a> {
    U8(&'a [u8]),
    U16(&'a [u16]),
}

/// Pixels to read. All rows are in `samples`, at a distance of `stride` samples.
pub(crate) struct RgbRef<'a> {
    pub header: RgbHeader,
    pub samples: Samples<'a>,
    pub stride: usize,
}

/// Pixels to write. All rows are in `samples`, at a distance of `stride` samples.
pub(crate) struct RgbMut<'a> {
    pub header: RgbHeader,
    pub samples: SamplesMut<'a>,
    pub stride: usize,
}

impl RgbHeader {
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The highest value of a channel.
    pub fn max_value(&self) -> u32 {
        (1 << self.depth) - 1
    }

    /// The samples of a row without its padding.
    pub fn row_samples(&self) -> usize {
        self.width as usize * self.format.pixel_samples()
    }

    /// The rows without their padding.
    pub fn rows<'a, T>(&self, samples: &'a [T], stride: usize) -> impl Iterator<Item = &'a [T]> {
        let len = self.row_samples();
        let rows = samples.chunks(stride).take(self.height as usize);
        rows.map(move |row| &row[..len])
    }

    /// The rows without their padding.
    pub fn rows_mut<'a, T>(
        &self,
        samples: &'a mut [T],
        stride: usize,
    ) -> impl Iterator<Item = &'a mut [T]> {
        let len = self.row_samples();
        let rows = samples.chunks_mut(stride).take(self.height as usize);
        rows.map(move |row| &mut row[..len])
    }

    /// The position of alpha in a pixel, unless it must be ignored.
    pub fn used_alpha_position(&self) -> Option<usize> {
        let position = self.format.alpha_position();
        position.filter(|_| !self.ignore_alpha)
    }
}
