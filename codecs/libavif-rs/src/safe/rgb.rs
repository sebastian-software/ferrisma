//! Interleaved RGB or gray pixels.

use std::fmt;

use super::{Error, ImageRef, Result};
use crate::alpha::AlphaChange;
use crate::mem::zeroed_vec;
use crate::plane::SamplesMut;
use crate::rgb::{ChromaDownsampling, ChromaUpsampling, RgbFormat, RgbHeader};
use crate::rgb::{RgbMut, RgbRef, Samples};
use crate::types;

enum Pixels<'a> {
    OwnedU8(Vec<u8>),
    /// For a depth of more than 8 bits, and for RGB565
    OwnedU16(Vec<u16>),
    U8(&'a [u8]),
    U8Mut(&'a mut [u8]),
    U16(&'a [u16]),
    U16Mut(&'a mut [u16]),
}

/// Interleaved RGB or gray pixels with their own buffer or a borrowed one.
///
/// Every constructor checks the depth, the distance between two rows and the length of the
/// buffer.
pub struct RgbImage<'a> {
    header: RgbHeader,
    row_bytes: u32,
    pixels: Pixels<'a>,
}

fn default_header(width: u32, height: u32, depth: u32, format: RgbFormat) -> RgbHeader {
    RgbHeader {
        width,
        height,
        depth,
        format,
        upsampling: ChromaUpsampling::Automatic,
        downsampling: ChromaDownsampling::Automatic,
        ignore_alpha: false,
        is_premultiplied: false,
        is_float: false,
        max_threads: 1,
    }
}

/// Returns the bytes of a row without padding.
fn check_header(header: &RgbHeader) -> Result<u32> {
    let (depth, format) = (header.depth, header.format);
    if header.width == 0 || header.height == 0 {
        return Err(Error::invalid_argument(
            "RGB image width and height must be nonzero",
        ));
    }
    if !matches!(depth, 8 | 10 | 12 | 16) {
        return Err(Error::from_result_with_diag(
            types::AVIF_RESULT_UNSUPPORTED_DEPTH,
            Some(format!(
                "unsupported RGB depth {depth}; expected 8, 10, 12, or 16"
            )),
        ));
    }
    if format == RgbFormat::Rgb565 && depth != 8 {
        return Err(Error::invalid_argument(
            "RgbFormat::Rgb565 requires depth 8",
        ));
    }
    let row_bytes = header.width.checked_mul(format.pixel_size(depth));
    row_bytes.ok_or_else(|| Error::invalid_argument("RGB row byte size overflows u32"))
}

/// Returns the bytes of all rows.
fn check_size(row_bytes: u32, height: u32) -> Result<usize> {
    let bytes = (row_bytes as usize).checked_mul(height as usize);
    let bytes =
        bytes.ok_or_else(|| Error::invalid_argument("RGB buffer byte size overflows usize"))?;
    if isize::try_from(bytes).is_err() {
        return Err(Error::invalid_argument(
            "RGB buffer byte size exceeds isize::MAX",
        ));
    }
    Ok(bytes)
}

impl RgbImage<'static> {
    /// An image with its own buffer. All samples are zero.
    pub fn new(width: u32, height: u32, depth: u32, format: RgbFormat) -> Result<Self> {
        let header = default_header(width, height, depth, format);
        let row_bytes = check_header(&header)?;
        let bytes = check_size(row_bytes, height)?;
        let pixels = if format.has_wide_samples(depth) {
            zeroed_vec(bytes / 2).map(Pixels::OwnedU16)
        } else {
            zeroed_vec(bytes).map(Pixels::OwnedU8)
        };
        Ok(Self {
            header,
            row_bytes,
            pixels: pixels.map_err(Error::from_result)?,
        })
    }

    /// An image with its own buffer, and with the size and the depth of `image`.
    pub fn from_image(image: ImageRef<'_>, format: RgbFormat) -> Result<Self> {
        Self::new(image.width(), image.height(), image.depth(), format)
    }
}

impl<'a> RgbImage<'a> {
    fn borrowed(header: RgbHeader, row_bytes: u32, pixels: Pixels<'a>) -> Result<Self> {
        let min_row_bytes = check_header(&header)?;
        if row_bytes < min_row_bytes {
            return Err(Error::invalid_argument(format!(
                "row_bytes ({row_bytes}) is smaller than minimum required ({min_row_bytes})"
            )));
        }
        let is_wide = header.format.has_wide_samples(header.depth);
        if is_wide && !row_bytes.is_multiple_of(2) {
            return Err(Error::invalid_argument(format!(
                "row_bytes ({row_bytes}) must be a multiple of 2 for 16-bit pixel storage"
            )));
        }
        let required_bytes = check_size(row_bytes, header.height)?;
        let (bytes, has_wide_samples) = match &pixels {
            Pixels::OwnedU8(samples) => (samples.len(), false),
            Pixels::U8(samples) => (samples.len(), false),
            Pixels::U8Mut(samples) => (samples.len(), false),
            Pixels::OwnedU16(samples) => (size_of_val(&samples[..]), true),
            Pixels::U16(samples) => (size_of_val(*samples), true),
            Pixels::U16Mut(samples) => (size_of_val(*samples), true),
        };
        if is_wide != has_wide_samples {
            return Err(Error::invalid_argument(if is_wide {
                "RgbFormat::Rgb565 requires u16-aligned storage; use u16 samples"
            } else {
                "u16 samples require depth > 8 (10, 12, or 16) or RgbFormat::Rgb565"
            }));
        }
        if bytes < required_bytes {
            return Err(Error::invalid_argument(format!(
                "borrowed RGB buffer too small: got {bytes} bytes, need at least {required_bytes}"
            )));
        }
        Ok(Self {
            header,
            row_bytes,
            pixels,
        })
    }

    /// Wrap an immutably borrowed 8-bit pixel slice for RGB-to-YUV input.
    ///
    /// Rejects `RgbFormat::Rgb565` (use [`Self::from_borrowed_u16`]).
    pub fn from_borrowed_u8(
        width: u32,
        height: u32,
        format: RgbFormat,
        pixels: &'a [u8],
        row_bytes: u32,
    ) -> Result<Self> {
        let header = default_header(width, height, 8, format);
        Self::borrowed(header, row_bytes, Pixels::U8(pixels))
    }

    /// Wrap a mutably borrowed 8-bit pixel slice for YUV-to-RGB output or
    /// RGB-to-YUV input.
    pub fn from_borrowed_u8_mut(
        width: u32,
        height: u32,
        format: RgbFormat,
        pixels: &'a mut [u8],
        row_bytes: u32,
    ) -> Result<Self> {
        let header = default_header(width, height, 8, format);
        Self::borrowed(header, row_bytes, Pixels::U8Mut(pixels))
    }

    /// Wrap an immutably borrowed `u16` pixel slice for high-bit-depth
    /// (`10`, `12`, or `16`) RGB-to-YUV input (or `Rgb565` at depth 8).
    pub fn from_borrowed_u16(
        width: u32,
        height: u32,
        depth: u32,
        format: RgbFormat,
        pixels: &'a [u16],
        row_bytes: u32,
    ) -> Result<Self> {
        let header = default_header(width, height, depth, format);
        Self::borrowed(header, row_bytes, Pixels::U16(pixels))
    }

    /// Wrap a mutably borrowed `u16` pixel slice for high-bit-depth (`10`,
    /// `12`, or `16`) YUV-to-RGB output or RGB-to-YUV input (or `Rgb565` at
    /// depth 8).
    pub fn from_borrowed_u16_mut(
        width: u32,
        height: u32,
        depth: u32,
        format: RgbFormat,
        pixels: &'a mut [u16],
        row_bytes: u32,
    ) -> Result<Self> {
        let header = default_header(width, height, depth, format);
        Self::borrowed(header, row_bytes, Pixels::U16Mut(pixels))
    }

    /// Returns `true` if this `RgbImage` owns its pixel buffer.
    #[must_use]
    pub fn is_owned(&self) -> bool {
        matches!(self.pixels, Pixels::OwnedU8(_) | Pixels::OwnedU16(_))
    }

    /// Returns `true` if the backing pixel buffer can be written to.
    #[must_use]
    pub fn is_mutable(&self) -> bool {
        !matches!(self.pixels, Pixels::U8(_) | Pixels::U16(_))
    }

    /// Image width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.header.width
    }

    /// Image height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.header.height
    }

    /// Bit depth per channel (`8`, `10`, `12`, or `16`).
    #[must_use]
    pub fn depth(&self) -> u32 {
        self.header.depth
    }

    /// RGB/gray channel format.
    #[must_use]
    pub fn format(&self) -> RgbFormat {
        self.header.format
    }

    /// Stride in bytes between consecutive pixel rows.
    #[must_use]
    pub fn row_bytes(&self) -> u32 {
        self.row_bytes
    }

    /// Chroma upsampling filter used for YUV-to-RGB conversion.
    #[must_use]
    pub fn chroma_upsampling(&self) -> ChromaUpsampling {
        self.header.upsampling
    }

    /// Set chroma upsampling filter used for YUV-to-RGB conversion.
    pub fn set_chroma_upsampling(&mut self, upsampling: ChromaUpsampling) -> &mut Self {
        self.header.upsampling = upsampling;
        self
    }

    /// Chroma downsampling filter used for RGB-to-YUV conversion.
    #[must_use]
    pub fn chroma_downsampling(&self) -> ChromaDownsampling {
        self.header.downsampling
    }

    /// Set chroma downsampling filter used for RGB-to-YUV conversion.
    pub fn set_chroma_downsampling(&mut self, downsampling: ChromaDownsampling) -> &mut Self {
        self.header.downsampling = downsampling;
        self
    }

    /// Whether the alpha channel is ignored during conversions.
    #[must_use]
    pub fn ignore_alpha(&self) -> bool {
        self.header.ignore_alpha
    }

    /// Set whether to ignore the alpha channel during conversions.
    pub fn set_ignore_alpha(&mut self, ignore: bool) -> &mut Self {
        self.header.ignore_alpha = ignore;
        self
    }

    /// Whether RGB values are premultiplied by alpha.
    #[must_use]
    pub fn alpha_premultiplied(&self) -> bool {
        self.header.is_premultiplied
    }

    /// Set whether RGB values are premultiplied by alpha.
    pub fn set_alpha_premultiplied(&mut self, premultiplied: bool) -> &mut Self {
        self.header.is_premultiplied = premultiplied;
        self
    }

    /// Whether 16-bit pixels are half-float (`f16`).
    #[must_use]
    pub fn is_float(&self) -> bool {
        self.header.is_float
    }

    /// Enable or disable half-float (`f16`) interpretation (valid only when `depth == 16`).
    pub fn set_is_float(&mut self, is_float: bool) -> Result<&mut Self> {
        if is_float && self.header.depth != 16 {
            return Err(Error::invalid_argument("is_float requires depth == 16"));
        }
        self.header.is_float = is_float;
        Ok(self)
    }

    /// Number of threads used for YUV-to-RGB conversion.
    #[must_use]
    pub fn max_threads(&self) -> u32 {
        self.header.max_threads
    }

    /// Set the number of threads used for YUV-to-RGB conversion (at least one).
    pub fn set_max_threads(&mut self, threads: u32) -> &mut Self {
        self.header.max_threads = threads.max(1);
        self
    }

    /// View 8-bit pixel data as `&[u8]`.
    ///
    /// Returns `None` for high-bit-depth (`depth > 8`) or `Rgb565` images.
    #[must_use]
    pub fn pixels_u8(&self) -> Option<&[u8]> {
        match self.samples() {
            Samples::U8(samples) => Some(samples),
            Samples::U16(_) => None,
        }
    }

    /// Mutably view 8-bit pixel data as `&mut [u8]`.
    ///
    /// Returns `None` for immutably borrowed, high-bit-depth, or `Rgb565` images.
    #[must_use]
    pub fn pixels_u8_mut(&mut self) -> Option<&mut [u8]> {
        match self.samples_mut()? {
            SamplesMut::U8(samples) => Some(samples),
            SamplesMut::U16(_) => None,
        }
    }

    /// View 16-bit pixel data (`depth > 8` or `Rgb565`) as `&[u16]`.
    #[must_use]
    pub fn pixels_u16(&self) -> Option<&[u16]> {
        match self.samples() {
            Samples::U8(_) => None,
            Samples::U16(samples) => Some(samples),
        }
    }

    /// Mutably view 16-bit pixel data (`depth > 8` or `Rgb565`) as `&mut [u16]`.
    ///
    /// Returns `None` for immutably borrowed or 8-bit non-`Rgb565` images.
    #[must_use]
    pub fn pixels_u16_mut(&mut self) -> Option<&mut [u16]> {
        match self.samples_mut()? {
            SamplesMut::U8(_) => None,
            SamplesMut::U16(samples) => Some(samples),
        }
    }

    /// Premultiply RGB channels by alpha in place.
    pub fn premultiply_alpha(&mut self) -> Result<()> {
        let result = AlphaChange::Multiply.apply_to_image(self.to_mut()?);
        result.map_err(Error::from_result)?;
        self.header.is_premultiplied = true;
        Ok(())
    }

    /// Unpremultiply RGB channels by alpha in place.
    pub fn unpremultiply_alpha(&mut self) -> Result<()> {
        let result = AlphaChange::Unmultiply.apply_to_image(self.to_mut()?);
        result.map_err(Error::from_result)?;
        self.header.is_premultiplied = false;
        Ok(())
    }

    fn samples(&self) -> Samples<'_> {
        match &self.pixels {
            Pixels::OwnedU8(samples) => Samples::U8(samples),
            Pixels::U8(samples) => Samples::U8(samples),
            Pixels::U8Mut(samples) => Samples::U8(samples),
            Pixels::OwnedU16(samples) => Samples::U16(samples),
            Pixels::U16(samples) => Samples::U16(samples),
            Pixels::U16Mut(samples) => Samples::U16(samples),
        }
    }

    /// `None` if the buffer cannot be written.
    fn samples_mut(&mut self) -> Option<SamplesMut<'_>> {
        match &mut self.pixels {
            Pixels::OwnedU8(samples) => Some(SamplesMut::U8(samples)),
            Pixels::U8Mut(samples) => Some(SamplesMut::U8(samples)),
            Pixels::OwnedU16(samples) => Some(SamplesMut::U16(samples)),
            Pixels::U16Mut(samples) => Some(SamplesMut::U16(samples)),
            Pixels::U8(_) | Pixels::U16(_) => None,
        }
    }

    /// The distance between two rows in samples.
    fn stride(&self) -> usize {
        let is_wide = self.header.format.has_wide_samples(self.header.depth);
        self.row_bytes as usize / if is_wide { 2 } else { 1 }
    }

    pub(super) fn to_ref(&self) -> RgbRef<'_> {
        RgbRef {
            header: self.header,
            samples: self.samples(),
            stride: self.stride(),
        }
    }

    /// Returns an error if the buffer cannot be written.
    pub(super) fn to_mut(&mut self) -> Result<RgbMut<'_>> {
        let (header, stride) = (self.header, self.stride());
        let samples = self.samples_mut().ok_or_else(|| {
            Error::invalid_argument("cannot mutate an immutably borrowed RgbImage")
        })?;
        Ok(RgbMut {
            header,
            samples,
            stride,
        })
    }
}

impl fmt::Debug for RgbImage<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RgbImage")
            .field("width", &self.width())
            .field("height", &self.height())
            .field("depth", &self.depth())
            .field("format", &self.format())
            .field("row_bytes", &self.row_bytes())
            .field("is_owned", &self.is_owned())
            .field("is_mutable", &self.is_mutable())
            .finish()
    }
}
