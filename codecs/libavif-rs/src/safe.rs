//! The public API of the library.

#![warn(
    clippy::all,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    dead_code,
    unused_assignments,
    unused_mut,
    unused_variables,
    unused_parens,
    unused_must_use,
    unused_unsafe,
    missing_docs
)]
#![forbid(unsafe_code)]

use std::ffi::CString;
use std::fmt;
use std::ops::Range;

use crate::decoder::{self, DecoderData};
use crate::diag::Diagnostics;
use crate::input::Input;
use crate::plane::SamplesMut;
use crate::reformat::YuvModel;
use crate::yuv_to_rgb::Failure;
use crate::{avif, boxes, codec, encoder, image, rgb_to_yuv, yuv_to_rgb};

mod container;
mod resource;
mod rgb;
mod rows;

pub use container::{
    ContainerFindings, ContainerMetadata, Nclx, SequenceHeader, TileHeader, TileHeaders,
};
pub use rgb::RgbImage;
pub use rows::{ImageRowsMut, PlaneMut};

pub use crate::avif::{
    ErrorCode, MAX_AV1_LAYER_COUNT, QUALITY_BEST, QUALITY_DEFAULT, QUALITY_LOSSLESS, QUALITY_WORST,
    REPETITION_COUNT_INFINITE, REPETITION_COUNT_UNKNOWN, SPEED_DEFAULT, SPEED_FASTEST,
    SPEED_SLOWEST,
};
pub use crate::boxes::ContentLightLevelInfo;
pub use crate::codec::{CodecChoice, Resource};
pub use crate::colr::{
    Cicp, ColorPrimaries, MatrixCoefficients, TransferCharacteristics, YuvRange,
};
pub use crate::decoder::{DecoderSource, ImageTiming, IoStats, ProgressiveState, StrictFlags};
pub use crate::encoder::AddImageFlags;
pub use crate::image::{ChromaSamplePosition, PixelFormat};
pub use crate::input::{Extent, IoReadStatus, IoSource, SeekReader};
pub use crate::plane::{Channel, Plane, Planes};
pub use crate::rgb::{ChromaDownsampling, ChromaUpsampling, RgbFormat};

/// Result alias returned by safe libavif operations.
pub type Result<T> = std::result::Result<T, Error>;

// ---------------------------------------------------------------------------
// Error & diagnostics

/// Error returned by safe libavif operations.
///
/// Carries both the typed [`ErrorCode`] (and raw `avifResult`) and the message of the
/// decoder or the encoder, if there is one.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    code: ErrorCode,
    diagnostics: Option<String>,
    missing_resource: Option<Resource>,
}

impl Error {
    /// Typed error code corresponding to the underlying `avifResult`.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        self.code
    }

    /// Raw numeric `avifResult` value returned by libavif.
    #[must_use]
    pub fn raw_result(&self) -> u32 {
        self.code.to_raw()
    }

    /// The description that libavif has for the result.
    #[must_use]
    pub fn result_message(&self) -> &'static str {
        self.code.text()
    }

    /// The resource that the operation lacked. `None` if the data is the reason, or if the
    /// reason is not known.
    #[must_use]
    pub fn missing_resource(&self) -> Option<Resource> {
        self.missing_resource
    }

    /// The message of the decoder or the encoder with the details, if there is one.
    #[must_use]
    pub fn diagnostics(&self) -> Option<&str> {
        self.diagnostics.as_deref()
    }

    fn from_code(code: ErrorCode) -> Self {
        Self::from_code_with_diag(code, None)
    }

    fn from_code_with_diag(code: ErrorCode, diagnostics: Option<String>) -> Self {
        Self {
            code,
            diagnostics: diagnostics.filter(|s| !s.is_empty()),
            missing_resource: (code == ErrorCode::OutOfMemory).then_some(Resource::Memory),
        }
    }

    fn invalid_argument(message: impl Into<String>) -> Self {
        Self::from_code_with_diag(ErrorCode::InvalidArgument, Some(message.into()))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let base = self.result_message();
        match &self.diagnostics {
            Some(diag) if !diag.is_empty() => write!(f, "{base}: {diag}"),
            _ => f.write_str(base),
        }
    }
}

impl std::error::Error for Error {}

// ---------------------------------------------------------------------------
// Value types & enums

/// Transform presence bitflags on an [`Image`] (`avifTransformFlags`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TransformFlags(u32);

impl TransformFlags {
    /// No transformations (`AVIF_TRANSFORM_NONE`).
    pub const NONE: Self = Self(0);
    /// Pixel aspect ratio (`AVIF_TRANSFORM_PASP`).
    pub const PASP: Self = Self(1);
    /// Clean aperture crop (`AVIF_TRANSFORM_CLAP`).
    pub const CLAP: Self = Self(2);
    /// Rotation (`AVIF_TRANSFORM_IROT`).
    pub const IROT: Self = Self(4);
    /// Mirroring (`AVIF_TRANSFORM_IMIR`).
    pub const IMIR: Self = Self(8);

    /// Raw `avifTransformFlags` bitmask.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Test whether all bits in `other` are set.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
}

/// How the YUV samples of an image relate to RGB (`avifYUVColorSpaceInfo`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YuvColorSpace {
    /// The part of red in luma.
    pub kr: f32,
    /// The part of green in luma.
    pub kg: f32,
    /// The part of blue in luma.
    pub kb: f32,
    /// The luma sample of black.
    pub bias_y: f32,
    /// The distance between the luma samples of black and white.
    pub range_y: f32,
    /// The chroma sample of gray.
    pub bias_uv: f32,
    /// The distance between the lowest and the highest chroma sample.
    pub range_uv: f32,
    /// The highest value that a sample can have.
    pub max_sample: u16,
}

// ---------------------------------------------------------------------------
// Image & ImageRef

/// Borrowed immutable view of an [`Image`], or of the decoder's current frame
/// returned by [`Decoder::image`].
#[derive(Clone, Copy)]
pub struct ImageRef<'a>(&'a image::Image);

impl<'a> ImageRef<'a> {
    /// Image width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.0.width
    }

    /// Image height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.0.height
    }

    /// Bit depth per channel (typically `8`, `10`, or `12`).
    #[must_use]
    pub fn depth(&self) -> u32 {
        self.0.depth
    }

    /// Whether planes store `u16` samples (`depth > 8`).
    #[must_use]
    pub fn uses_u16(&self) -> bool {
        self.depth() > 8
    }

    /// YUV pixel format.
    #[must_use]
    pub fn yuv_format(&self) -> PixelFormat {
        self.0.format
    }

    /// YUV sample range (limited or full).
    #[must_use]
    pub fn yuv_range(&self) -> YuvRange {
        self.0.color.range
    }

    /// Chroma sample position.
    #[must_use]
    pub fn chroma_sample_position(&self) -> ChromaSamplePosition {
        self.0.chroma_sample_position
    }

    /// Combined CICP color properties.
    #[must_use]
    pub fn cicp(&self) -> Cicp {
        let color = self.0.color;
        Cicp {
            color_primaries: color.primaries,
            transfer_characteristics: color.transfer,
            matrix_coefficients: color.matrix,
        }
    }

    /// How the samples relate to RGB, or `None` if this library cannot convert them.
    ///
    /// The matrices [`IDENTITY`](MatrixCoefficients::IDENTITY) and
    /// [`YCGCO`](MatrixCoefficients::YCGCO) with its variants have no weights for red, green
    /// and blue, so `kr`, `kg` and `kb` do not describe them.
    #[must_use]
    pub fn yuv_color_space(&self) -> Option<YuvColorSpace> {
        let model = YuvModel::of_image(self.0)?;
        let [kr, kg, kb] = model.coefficients;
        Some(YuvColorSpace {
            kr,
            kg,
            kb,
            bias_y: model.luma.bias,
            range_y: model.luma.range,
            bias_uv: model.chroma.bias,
            range_uv: model.chroma.range,
            max_sample: model.max as u16,
        })
    }

    /// Whether the alpha plane is present.
    #[must_use]
    pub fn has_alpha_plane(&self) -> bool {
        self.0.has_plane(Channel::A)
    }

    /// Whether color samples are premultiplied by alpha.
    #[must_use]
    pub fn alpha_premultiplied(&self) -> bool {
        self.0.is_premultiplied
    }

    /// Returns `true` if the image has no alpha plane or all alpha samples are
    /// fully opaque.
    #[must_use]
    pub fn is_opaque(&self) -> bool {
        self.0.is_opaque()
    }

    /// Content Light Level Information (`clli`).
    #[must_use]
    pub fn clli(&self) -> ContentLightLevelInfo {
        self.0.content_light_level
    }

    /// Active transformation flags (`pasp`, `clap`, `irot`, `imir`).
    #[must_use]
    pub fn transform_flags(&self) -> TransformFlags {
        let transforms = &self.0.transforms;
        let flags = [
            (
                transforms.pixel_aspect_ratio.is_some(),
                TransformFlags::PASP,
            ),
            (transforms.clean_aperture.is_some(), TransformFlags::CLAP),
            (transforms.rotation.is_some(), TransformFlags::IROT),
            (transforms.mirror.is_some(), TransformFlags::IMIR),
        ];
        let flags = flags.into_iter().filter(|(is_set, _)| *is_set);
        TransformFlags(flags.fold(0, |all, (_, flag)| all | flag.bits()))
    }

    /// Anticlockwise rotation in quarter turns (`0..=3`), if `IROT` is set.
    #[must_use]
    pub fn rotation(&self) -> Option<u8> {
        self.0.transforms.rotation.map(|irot| irot.angle)
    }

    /// Mirror axis (`0` top-bottom, `1` left-right), if `IMIR` is set.
    #[must_use]
    pub fn mirror(&self) -> Option<u8> {
        self.0.transforms.mirror.map(|imir| imir.axis)
    }

    /// Embedded ICC profile bytes, if present and non-empty.
    #[must_use]
    pub fn icc_profile(&self) -> Option<&'a [u8]> {
        non_empty(self.0.icc())
    }

    /// Embedded EXIF metadata bytes, if present and non-empty.
    #[must_use]
    pub fn exif(&self) -> Option<&'a [u8]> {
        non_empty(self.0.exif())
    }

    /// Embedded XMP metadata bytes, if present and non-empty.
    #[must_use]
    pub fn xmp(&self) -> Option<&'a [u8]> {
        non_empty(self.0.xmp())
    }

    /// Width in samples of `channel` (`0` if the plane is absent).
    #[must_use]
    pub fn plane_width(&self, channel: Channel) -> u32 {
        self.plane_size(channel).0
    }

    /// Height in rows of `channel` (`0` if the plane is absent).
    #[must_use]
    pub fn plane_height(&self, channel: Channel) -> u32 {
        self.plane_size(channel).1
    }

    /// As in C, luma and chroma have the size that the format says, even without samples.
    fn plane_size(&self, channel: Channel) -> (u32, u32) {
        if channel == Channel::A && !self.has_alpha_plane() {
            return (0, 0);
        }
        self.0.plane_size(channel)
    }

    /// Byte stride between consecutive rows of `channel`.
    #[must_use]
    pub fn plane_row_bytes(&self, channel: Channel) -> u32 {
        self.0.row_bytes(channel)
    }

    /// The plane of `channel`. `None` if the image does not have it.
    #[must_use]
    pub fn plane(&self, channel: Channel) -> Option<Plane<'a>> {
        self.0.plane(channel)
    }

    /// Borrow one active row of an 8-bit plane (`depth <= 8`).
    ///
    /// Returns `None` if `depth > 8`, the plane is absent, or `y` is out of range.
    #[must_use]
    pub fn plane_row_u8(&self, channel: Channel, y: u32) -> Option<&'a [u8]> {
        self.plane(channel)?.row_u8(y)
    }

    /// Borrow one active row of a high-bit-depth plane (`depth > 8`).
    ///
    /// Returns `None` if `depth <= 8`, the plane is absent, `y` is out of
    /// range, or the row pointer is not 2-byte aligned.
    #[must_use]
    pub fn plane_row_u16(&self, channel: Channel, y: u32) -> Option<&'a [u16]> {
        self.plane(channel)?.row_u16(y)
    }

    /// Perform a deep copy into a newly owned [`Image`] (including metadata
    /// and selected planes).
    pub fn to_owned_image(&self, planes: Planes) -> Result<Image> {
        let image = self.0.copy(planes);
        image.map(Image).map_err(Error::from_code)
    }

    /// Convert this YUV(A) image into a mutable [`RgbImage`].
    ///
    /// `rgb` must have matching dimensions (`width` and `height`) and a
    /// mutable pixel buffer (either owned or mutably borrowed).
    pub fn to_rgb(&self, rgb: &mut RgbImage<'_>) -> Result<()> {
        if rgb.width() != self.width() || rgb.height() != self.height() {
            return Err(Error::invalid_argument(format!(
                "RGB image dimensions ({}x{}) do not match YUV image ({}x{})",
                rgb.width(),
                rgb.height(),
                self.width(),
                self.height(),
            )));
        }
        yuv_to_rgb::convert(self.0, rgb.to_mut()?).map_err(|failure| match failure {
            Failure::Result(code) => Error::from_code(code),
            Failure::NoThread => Error {
                missing_resource: Some(Resource::Threads),
                ..Error::from_code(ErrorCode::ReformatFailed)
            },
        })
    }

    /// Allocate an owned [`RgbImage`] with matching dimensions and depth and
    /// convert this image into it.
    pub fn to_rgb_image(&self, format: RgbFormat) -> Result<RgbImage<'static>> {
        let mut rgb = RgbImage::from_image(*self, format)?;
        self.to_rgb(&mut rgb)?;
        Ok(rgb)
    }
}

impl fmt::Debug for ImageRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageRef")
            .field("width", &self.width())
            .field("height", &self.height())
            .field("depth", &self.depth())
            .field("yuv_format", &self.yuv_format())
            .field("yuv_range", &self.yuv_range())
            .field("has_alpha_plane", &self.has_alpha_plane())
            .finish()
    }
}

fn non_empty(bytes: &[u8]) -> Option<&[u8]> {
    (!bytes.is_empty()).then_some(bytes)
}

/// An image that owns its planes and its metadata.
///
/// Use [`Image::new`] to create an image for encoding (and populate planes via
/// [`Image::from_rgb`] or [`Image::allocate_planes`]), or obtain one from
/// [`Decoder::read`] / [`ImageRef::to_owned_image`].
pub struct Image(image::Image);

impl Image {
    /// Allocate a new `Image` with the given geometry, bit depth (`8`, `10`, or
    /// `12`), and YUV pixel format.
    ///
    /// Planes are not allocated yet; call [`Image::allocate_planes`] or
    /// [`Image::from_rgb`].
    pub fn new(width: u32, height: u32, depth: u32, yuv_format: PixelFormat) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error::invalid_argument(
                "image width and height must be nonzero",
            ));
        }
        if !matches!(depth, 8 | 10 | 12) {
            return Err(Error::from_code_with_diag(
                ErrorCode::UnsupportedDepth,
                Some(format!(
                    "unsupported AVIF image depth {depth}; expected 8, 10, or 12"
                )),
            ));
        }
        Ok(Self(image::Image::new(width, height, depth, yuv_format)))
    }

    /// An empty `Image` (`0x0`, depth `0`, [`PixelFormat::None`]).
    pub fn new_empty() -> Result<Self> {
        Ok(Self(image::Image::default()))
    }

    /// Borrow this image as an immutable [`ImageRef`].
    #[must_use]
    pub fn as_ref(&self) -> ImageRef<'_> {
        ImageRef(&self.0)
    }

    /// Deep-copy this image into a new owned `Image`.
    pub fn try_clone(&self, planes: Planes) -> Result<Self> {
        self.as_ref().to_owned_image(planes)
    }

    /// Image width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.as_ref().width()
    }

    /// Image height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.as_ref().height()
    }

    /// Bit depth per channel.
    #[must_use]
    pub fn depth(&self) -> u32 {
        self.as_ref().depth()
    }

    /// Whether planes use `u16` samples (`depth > 8`).
    #[must_use]
    pub fn uses_u16(&self) -> bool {
        self.as_ref().uses_u16()
    }

    /// YUV pixel format.
    #[must_use]
    pub fn yuv_format(&self) -> PixelFormat {
        self.as_ref().yuv_format()
    }

    /// YUV sample range.
    #[must_use]
    pub fn yuv_range(&self) -> YuvRange {
        self.as_ref().yuv_range()
    }

    /// Set YUV sample range (`Limited` or `Full`).
    pub fn set_yuv_range(&mut self, range: YuvRange) -> &mut Self {
        self.0.set_color(boxes::Nclx {
            range,
            ..self.0.color
        });
        self
    }

    /// Chroma sample position.
    #[must_use]
    pub fn chroma_sample_position(&self) -> ChromaSamplePosition {
        self.as_ref().chroma_sample_position()
    }

    /// Set chroma sample position.
    pub fn set_chroma_sample_position(&mut self, pos: ChromaSamplePosition) -> &mut Self {
        self.0.set_chroma_sample_position(pos);
        self
    }

    /// Combined CICP color properties.
    #[must_use]
    pub fn cicp(&self) -> Cicp {
        self.as_ref().cicp()
    }

    /// Set CICP color primaries, transfer characteristics, and matrix coefficients.
    pub fn set_cicp(&mut self, cicp: Cicp) -> &mut Self {
        self.0.set_color(boxes::Nclx {
            primaries: cicp.color_primaries,
            transfer: cicp.transfer_characteristics,
            matrix: cicp.matrix_coefficients,
            ..self.0.color
        });
        self
    }

    /// See [`ImageRef::yuv_color_space`].
    #[must_use]
    pub fn yuv_color_space(&self) -> Option<YuvColorSpace> {
        self.as_ref().yuv_color_space()
    }

    /// Whether the alpha plane is allocated/present.
    #[must_use]
    pub fn has_alpha_plane(&self) -> bool {
        self.as_ref().has_alpha_plane()
    }

    /// Whether RGB/YUV color values are premultiplied by alpha.
    #[must_use]
    pub fn alpha_premultiplied(&self) -> bool {
        self.as_ref().alpha_premultiplied()
    }

    /// Set whether color values are premultiplied by alpha.
    pub fn set_alpha_premultiplied(&mut self, premultiplied: bool) -> &mut Self {
        self.0.set_premultiplied(premultiplied);
        self
    }

    /// Returns `true` if the image has no alpha plane or all alpha samples are opaque.
    #[must_use]
    pub fn is_opaque(&self) -> bool {
        self.as_ref().is_opaque()
    }

    /// Content Light Level Information (`clli`).
    #[must_use]
    pub fn clli(&self) -> ContentLightLevelInfo {
        self.as_ref().clli()
    }

    /// Set Content Light Level Information (`clli`).
    pub fn set_clli(&mut self, clli: ContentLightLevelInfo) -> &mut Self {
        self.0.content_light_level = clli;
        self
    }

    /// Active transformation flags (`pasp`, `clap`, `irot`, `imir`).
    #[must_use]
    pub fn transform_flags(&self) -> TransformFlags {
        self.as_ref().transform_flags()
    }

    /// Anticlockwise rotation in quarter turns (`0..=3`), if `IROT` is set.
    #[must_use]
    pub fn rotation(&self) -> Option<u8> {
        self.as_ref().rotation()
    }

    /// Mirror axis (`0` top-bottom, `1` left-right), if `IMIR` is set.
    #[must_use]
    pub fn mirror(&self) -> Option<u8> {
        self.as_ref().mirror()
    }

    /// Embedded ICC profile bytes, if present.
    #[must_use]
    pub fn icc_profile(&self) -> Option<&[u8]> {
        self.as_ref().icc_profile()
    }

    /// Set or clear the embedded ICC profile (an empty slice clears it).
    pub fn set_icc_profile(&mut self, icc: &[u8]) -> Result<&mut Self> {
        self.0.set_icc(icc).map_err(Error::from_code)?;
        Ok(self)
    }

    /// Clear any embedded ICC profile.
    pub fn clear_icc_profile(&mut self) -> Result<&mut Self> {
        self.set_icc_profile(&[])
    }

    /// Embedded EXIF metadata bytes, if present.
    #[must_use]
    pub fn exif(&self) -> Option<&[u8]> {
        self.as_ref().exif()
    }

    /// Set or clear EXIF metadata (an empty slice clears it).
    ///
    /// Note: a valid EXIF payload also sets the rotation and the mirroring to those of its
    /// orientation tag.
    pub fn set_exif(&mut self, exif_bytes: &[u8]) -> Result<&mut Self> {
        self.0.set_exif(exif_bytes).map_err(Error::from_code)?;
        self.0.apply_exif_orientation();
        Ok(self)
    }

    /// Clear any embedded EXIF metadata.
    pub fn clear_exif(&mut self) -> Result<&mut Self> {
        self.set_exif(&[])
    }

    /// Embedded XMP metadata bytes, if present.
    #[must_use]
    pub fn xmp(&self) -> Option<&[u8]> {
        self.as_ref().xmp()
    }

    /// Set or clear XMP metadata (an empty slice clears it).
    pub fn set_xmp(&mut self, xmp_bytes: &[u8]) -> Result<&mut Self> {
        self.0.set_xmp(xmp_bytes).map_err(Error::from_code)?;
        Ok(self)
    }

    /// Clear any embedded XMP metadata.
    pub fn clear_xmp(&mut self) -> Result<&mut Self> {
        self.set_xmp(&[])
    }

    /// Allocate the requested planes. All samples are zero.
    ///
    /// Already-allocated planes are left intact.
    pub fn allocate_planes(&mut self, planes: Planes) -> Result<()> {
        let result = self.0.allocate_planes(planes);
        result.map_err(Error::from_code)
    }

    /// Free the requested planes. Already-freed planes are ignored.
    pub fn free_planes(&mut self, planes: Planes) {
        self.0.free_planes(planes);
    }

    /// Width in samples of `channel`.
    #[must_use]
    pub fn plane_width(&self, channel: Channel) -> u32 {
        self.as_ref().plane_width(channel)
    }

    /// Height in rows of `channel`.
    #[must_use]
    pub fn plane_height(&self, channel: Channel) -> u32 {
        self.as_ref().plane_height(channel)
    }

    /// Byte stride between rows of `channel`.
    #[must_use]
    pub fn plane_row_bytes(&self, channel: Channel) -> u32 {
        self.as_ref().plane_row_bytes(channel)
    }

    /// Borrow one active row of an 8-bit plane (`depth <= 8`).
    #[must_use]
    pub fn plane_row_u8(&self, channel: Channel, y: u32) -> Option<&[u8]> {
        self.as_ref().plane_row_u8(channel, y)
    }

    /// Mutably borrow one active row of an 8-bit plane (`depth <= 8`).
    #[must_use]
    pub fn plane_row_u8_mut(&mut self, channel: Channel, y: u32) -> Option<&mut [u8]> {
        let row = self.row_range(channel, y)?;
        match self.0.samples_mut().into_iter().nth(channel as usize)? {
            Some(SamplesMut::U8(samples)) => samples.get_mut(row),
            _ => None,
        }
    }

    /// Borrow one active row of a high-bit-depth plane (`depth > 8`).
    #[must_use]
    pub fn plane_row_u16(&self, channel: Channel, y: u32) -> Option<&[u16]> {
        self.as_ref().plane_row_u16(channel, y)
    }

    /// Mutably borrow one active row of a high-bit-depth plane (`depth > 8`).
    #[must_use]
    pub fn plane_row_u16_mut(&mut self, channel: Channel, y: u32) -> Option<&mut [u16]> {
        let row = self.row_range(channel, y)?;
        match self.0.samples_mut().into_iter().nth(channel as usize)? {
            Some(SamplesMut::U16(samples)) => samples.get_mut(row),
            _ => None,
        }
    }

    /// The samples of a row. The planes have no padding.
    fn row_range(&self, channel: Channel, y: u32) -> Option<Range<usize>> {
        let (width, height) = self.as_ref().plane_size(channel);
        if y >= height {
            return None;
        }
        let start = (y as usize).checked_mul(width as usize)?;
        Some(start..start.checked_add(width as usize)?)
    }

    /// Populate this image's YUV (and alpha, if present on `rgb`) planes by
    /// converting from an [`RgbImage`].
    pub fn from_rgb(&mut self, rgb: &RgbImage<'_>) -> Result<()> {
        if rgb.width() != self.width() || rgb.height() != self.height() {
            return Err(Error::invalid_argument(format!(
                "RGB image dimensions ({}x{}) do not match YUV image ({}x{})",
                rgb.width(),
                rgb.height(),
                self.width(),
                self.height(),
            )));
        }
        let rgb = rgb.to_ref();
        rgb_to_yuv::needed_planes(&self.0, &rgb.header)
            .and_then(|planes| {
                self.0.write_planes(planes, |header, planes| {
                    rgb_to_yuv::convert(&rgb, header, planes)
                })
            })
            .map_err(Error::from_code)
    }

    /// Convert this image's YUV(A) planes into a mutable [`RgbImage`].
    pub fn to_rgb(&self, rgb: &mut RgbImage<'_>) -> Result<()> {
        self.as_ref().to_rgb(rgb)
    }

    /// Allocate an owned [`RgbImage`] with matching dimensions and depth and
    /// convert this image into it.
    pub fn to_rgb_image(&self, format: RgbFormat) -> Result<RgbImage<'static>> {
        self.as_ref().to_rgb_image(format)
    }

    /// Scale this image's YUV/A planes in place.
    pub fn scale(&mut self, dst_width: u32, dst_height: u32) -> Result<()> {
        let mut diag = Diagnostics::default();
        let result = self.0.scale(
            dst_width,
            dst_height,
            avif::DEFAULT_IMAGE_SIZE_LIMIT,
            avif::DEFAULT_IMAGE_DIMENSION_LIMIT,
            &mut diag,
        );
        result.map_err(|error| Error::from_code_with_diag(error, diag.message()))
    }
}

impl fmt::Debug for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Image")
            .field("width", &self.width())
            .field("height", &self.height())
            .field("depth", &self.depth())
            .field("yuv_format", &self.yuv_format())
            .field("yuv_range", &self.yuv_range())
            .field("has_alpha_plane", &self.has_alpha_plane())
            .finish()
    }
}

// ---------------------------------------------------------------------------
// Decoder

/// A decoder for AVIF files.
///
/// The lifetime `'io` ties any borrowed memory slice ([`Decoder::set_io_memory`])
/// or custom [`IoSource`] ([`Decoder::set_io`]) to the decoder, preventing
/// dangling pointers at compile time:
///
/// ```compile_fail,E0597
/// use avif::safe::Decoder;
/// let mut decoder = Decoder::new().unwrap();
/// {
///     let bytes = vec![0_u8; 16];
///     let _ = decoder.set_io_memory(&bytes);
/// }
/// drop(decoder);
/// ```
pub struct Decoder<'io> {
    inner: decoder::Decoder<'io>,
    /// Whether the last attempt to parse or reset the file was successful
    parsed: bool,
}

impl<'io> Decoder<'io> {
    /// Create a new `Decoder` initialized with libavif's default settings.
    pub fn new() -> Result<Self> {
        Ok(Self {
            inner: decoder::Decoder::default(),
            parsed: false,
        })
    }

    /// Convenience helper to decode a single image from a memory buffer into an
    /// owned [`Image`] using default settings.
    pub fn decode_memory(data: &[u8]) -> Result<Image> {
        let mut decoder = Decoder::new()?;
        decoder.read_memory(data)
    }

    /// Selected AV1/AV2 codec choice.
    #[must_use]
    pub fn codec_choice(&self) -> CodecChoice {
        self.inner.settings.codec_choice
    }

    /// Select the underlying AV1/AV2 decoder codec.
    pub fn set_codec_choice(&mut self, choice: CodecChoice) -> &mut Self {
        self.inner.settings.codec_choice = choice;
        self
    }

    /// Maximum decoder thread count.
    #[must_use]
    pub fn max_threads(&self) -> u32 {
        u32::try_from(self.inner.settings.limits.max_threads).unwrap_or(1)
    }

    /// Set the maximum decoder thread count (clamped to `1..=i32::MAX`).
    pub fn set_max_threads(&mut self, max_threads: u32) -> &mut Self {
        self.inner.settings.limits.max_threads = max_threads.clamp(1, i32::MAX as u32) as i32;
        self
    }

    /// Select whether to decode the primary item, tracks, or auto-detect.
    ///
    /// If the decoder has parsed a file, this also switches the source and resets the decoding
    /// position. Before [`Self::parse`] (or after [`Self::clear_io`] or
    /// [`Self::read_memory`]), it only updates the setting.
    pub fn set_source(&mut self, source: DecoderSource) -> Result<&mut Self> {
        self.inner.settings.source = source;
        if self.parsed {
            self.reset()?;
        }
        Ok(self)
    }

    /// Whether progressive layer decoding is enabled.
    #[must_use]
    pub fn allow_progressive(&self) -> bool {
        self.inner.settings.allow_progressive
    }

    /// Enable or disable progressive layer decoding.
    pub fn set_allow_progressive(&mut self, allow: bool) -> &mut Self {
        self.inner.settings.allow_progressive = allow;
        self
    }

    /// Whether incremental decoding is enabled.
    #[must_use]
    pub fn allow_incremental(&self) -> bool {
        self.inner.settings.allow_incremental
    }

    /// Enable or disable incremental decoding.
    pub fn set_allow_incremental(&mut self, allow: bool) -> &mut Self {
        self.inner.settings.allow_incremental = allow;
        self
    }

    /// Whether EXIF metadata parsing is skipped.
    #[must_use]
    pub fn ignore_exif(&self) -> bool {
        self.inner.settings.ignore_exif
    }

    /// Skip or retain EXIF metadata during parse.
    pub fn set_ignore_exif(&mut self, ignore: bool) -> &mut Self {
        self.inner.settings.ignore_exif = ignore;
        self
    }

    /// Whether XMP metadata parsing is skipped.
    #[must_use]
    pub fn ignore_xmp(&self) -> bool {
        self.inner.settings.ignore_xmp
    }

    /// Skip or retain XMP metadata during parse.
    pub fn set_ignore_xmp(&mut self, ignore: bool) -> &mut Self {
        self.inner.settings.ignore_xmp = ignore;
        self
    }

    /// Whether ICC profile parsing is skipped.
    #[must_use]
    pub fn ignore_icc(&self) -> bool {
        self.inner.settings.ignore_icc
    }

    /// Skip or retain ICC profiles during parse.
    pub fn set_ignore_icc(&mut self, ignore: bool) -> &mut Self {
        self.inner.settings.ignore_icc = ignore;
        self
    }

    /// Maximum pixel count limit (`0` = unlimited).
    #[must_use]
    pub fn image_size_limit(&self) -> u32 {
        self.inner.settings.limits.size_limit
    }

    /// Set the maximum pixel count limit (`0` = unlimited).
    pub fn set_image_size_limit(&mut self, limit: u32) -> &mut Self {
        self.inner.settings.limits.size_limit = limit;
        self
    }

    /// Maximum image dimension (width or height) limit (`0` = unlimited).
    #[must_use]
    pub fn image_dimension_limit(&self) -> u32 {
        self.inner.settings.limits.dimension_limit
    }

    /// Set the maximum image dimension limit (`0` = unlimited).
    pub fn set_image_dimension_limit(&mut self, limit: u32) -> &mut Self {
        self.inner.settings.limits.dimension_limit = limit;
        self
    }

    /// Maximum frame count limit (`0` = unlimited).
    #[must_use]
    pub fn image_count_limit(&self) -> u32 {
        self.inner.settings.image_count_limit
    }

    /// Set the maximum frame count limit (`0` = unlimited).
    pub fn set_image_count_limit(&mut self, limit: u32) -> &mut Self {
        self.inner.settings.image_count_limit = limit;
        self
    }

    /// Active strictness validation flags.
    #[must_use]
    pub fn strict_flags(&self) -> StrictFlags {
        self.inner.settings.strict_flags
    }

    /// Set strictness validation flags.
    pub fn set_strict_flags(&mut self, flags: StrictFlags) -> &mut Self {
        self.inner.settings.strict_flags = flags;
        self
    }

    /// Bind an in-memory AVIF byte slice to this decoder.
    ///
    /// The slice must outlive the decoder (`'io`). Any previously installed
    /// IO source and parsed container state are discarded first while
    /// preserving all decoder settings.
    pub fn set_io_memory(&mut self, data: &'io [u8]) -> Result<&mut Self> {
        self.set_input(Some(Input::Memory(data)));
        Ok(self)
    }

    /// Install a custom [`IoSource`] owned by this decoder for lifetime `'io`.
    ///
    /// Any previously installed IO source and parsed container state are
    /// discarded first while preserving all decoder settings.
    pub fn set_io<S: IoSource + 'io>(&mut self, source: S) -> &mut Self {
        self.set_input(Some(Input::from_source(source)));
        self
    }

    /// Detach and drop any active IO source on this decoder, discarding any
    /// parsed container state while preserving decoder settings.
    pub fn clear_io(&mut self) {
        self.set_input(None);
    }

    /// Parse the AVIF container headers from the configured IO source.
    pub fn parse(&mut self) -> Result<()> {
        self.parsed = false;
        let result = self.inner.parse();
        self.check(result)?;
        self.parsed = true;
        Ok(())
    }

    /// Decode the next image frame in the parsed AVIF stream.
    pub fn next_image(&mut self) -> Result<()> {
        self.check_parsed("next_image")?;
        let result = self.inner.session().and_then(|mut file| file.next_image());
        self.check(result)
    }

    /// Decode a specific 0-based frame index in the parsed AVIF stream.
    pub fn nth_image(&mut self, frame_index: u32) -> Result<()> {
        self.check_parsed("nth_image")?;
        let session = self.inner.session();
        let result = session.and_then(|mut file| file.nth_image(frame_index));
        self.check(result)
    }

    /// Reset decoding position back to before the first frame while retaining
    /// parsed container state.
    ///
    /// Requires a preceding successful [`Self::parse`] (or [`Self::read`])
    /// with an active IO source still attached.
    pub fn reset(&mut self) -> Result<()> {
        self.check_parsed("reset")?;
        self.parsed = false;
        let result = self.inner.session().and_then(|mut file| file.reset());
        self.check(result)?;
        self.parsed = true;
        Ok(())
    }

    /// Parse and decode a single image from the currently configured IO source
    /// into a newly owned [`Image`].
    pub fn read(&mut self) -> Result<Image> {
        self.parsed = false;
        let result = self.inner.read();
        let image = self.check(result)?;
        self.parsed = true;
        Ok(Image(image))
    }

    /// Parse and decode a single image from a temporary memory slice into a
    /// newly owned [`Image`].
    ///
    /// Unlike [`Self::set_io_memory`], `data` does not need to outlive `self`:
    /// decoding runs on a temporary decoder with the settings of `self`. Any previous IO
    /// source and parsed state on `self` are cleared.
    pub fn read_memory(&mut self, data: &[u8]) -> Result<Image> {
        self.clear_io();
        let mut decoder = Decoder::new()?;
        decoder.inner.settings = self.inner.settings.clone();
        let result = decoder.set_io_memory(data)?.read();
        self.inner.diag = decoder.inner.diag.clone();
        if result.is_ok() {
            self.inner.info.io_stats = decoder.inner.info.io_stats;
        }
        result
    }

    /// Borrow the decoder's current image (populated with container
    /// metadata after [`Self::parse`] and decoded planes after
    /// [`Self::next_image`] / [`Self::nth_image`]).
    #[must_use]
    pub fn image(&self) -> Option<ImageRef<'_>> {
        let data = self.inner.data.as_ref().filter(|_| self.parsed);
        data.map(|data| ImageRef(&data.image))
    }

    /// 0-based index of the most recently decoded frame (`-1` before the first frame).
    #[must_use]
    pub fn image_index(&self) -> i32 {
        self.inner.info.index
    }

    /// Total number of images/frames reported after [`Self::parse`].
    #[must_use]
    pub fn image_count(&self) -> u32 {
        u32::try_from(self.inner.info.count).unwrap_or(0)
    }

    /// Whether an alpha plane was detected during [`Self::parse`].
    #[must_use]
    pub fn alpha_present(&self) -> bool {
        self.inner.info.has_alpha
    }

    /// Whether an image sequence track (`avis`) was detected during [`Self::parse`].
    #[must_use]
    pub fn image_sequence_track_present(&self) -> bool {
        self.inner.info.has_sequence_track
    }

    /// Progressive state of the parsed source.
    #[must_use]
    pub fn progressive_state(&self) -> ProgressiveState {
        self.inner.info.progressive_state
    }

    /// Media timescale in Hz for image sequences.
    #[must_use]
    pub fn timescale(&self) -> u64 {
        self.inner.info.timescale
    }

    /// Total sequence playback duration in seconds.
    #[must_use]
    pub fn duration(&self) -> f64 {
        self.inner.info.duration
    }

    /// Total sequence playback duration in timescale units.
    #[must_use]
    pub fn duration_in_timescales(&self) -> u64 {
        self.inner.info.duration_in_timescales
    }

    /// Sequence repetition count (may be [`REPETITION_COUNT_INFINITE`] or
    /// [`REPETITION_COUNT_UNKNOWN`]).
    #[must_use]
    pub fn repetition_count(&self) -> i32 {
        self.inner.info.repetition_count
    }

    /// Timing of the currently decoded frame.
    #[must_use]
    pub fn image_timing(&self) -> ImageTiming {
        self.inner.info.timing
    }

    /// OBU byte-size statistics from the most recent read.
    #[must_use]
    pub fn io_stats(&self) -> IoStats {
        self.inner.info.io_stats
    }

    /// Number of decoded top rows available (for incremental decoding).
    ///
    /// Returns `0` when the decoder is not currently in a parsed state.
    #[must_use]
    pub fn decoded_row_count(&self) -> u32 {
        let data = self.inner.data.as_ref().filter(|_| self.parsed);
        data.map_or(0, DecoderData::decoded_row_count)
    }

    /// Whether `frame_index` is a keyframe (requires a successful [`Self::parse`]).
    #[must_use]
    pub fn is_keyframe(&self, frame_index: u32) -> Option<bool> {
        let data = self.inner.data.as_ref().filter(|_| self.parsed);
        data.map(|data| data.tiles.is_keyframe(frame_index as usize))
    }

    /// Nearest keyframe at or before `frame_index` (requires a successful [`Self::parse`]).
    #[must_use]
    pub fn nearest_keyframe(&self, frame_index: u32) -> Option<u32> {
        let data = self.inner.data.as_ref().filter(|_| self.parsed);
        data.map(|data| data.tiles.nearest_keyframe(frame_index))
    }

    /// Query timing for a specific frame index without decoding it.
    pub fn nth_image_timing(&self, frame_index: u32) -> Result<ImageTiming> {
        self.check_parsed("nth_image_timing")?;
        let timing = self.inner.image_timing(frame_index);
        timing.map_err(Error::from_code)
    }

    /// Query the maximal input byte extent needed to decode `frame_index`.
    pub fn nth_image_max_extent(&self, frame_index: u32) -> Result<Extent> {
        self.check_parsed("nth_image_max_extent")?;
        let data = self.inner.data.as_ref();
        let extent = data
            .ok_or(ErrorCode::NoContent)
            .and_then(|data| data.image_extent(frame_index));
        extent.map_err(Error::from_code)
    }

    /// Return the current diagnostic string of the decoder, if non-empty.
    #[must_use]
    pub fn diagnostics(&self) -> Option<String> {
        self.inner.diag.message()
    }

    fn set_input(&mut self, input: Option<Input<'io>>) {
        self.parsed = false;
        self.inner.set_input(input);
    }

    fn check_parsed(&self, function: &str) -> Result<()> {
        if self.parsed {
            return Ok(());
        }
        Err(Error::invalid_argument(format!(
            "Decoder::parse must succeed before calling {function}"
        )))
    }

    /// Adds what the decoder and its source know about an error.
    fn check<T>(&mut self, result: std::result::Result<T, ErrorCode>) -> Result<T> {
        result.map_err(|code| {
            let input = self.inner.input.as_mut();
            let error = input.and_then(Input::take_error);
            Error {
                missing_resource: resource::missing_for_decoding(&self.inner, code),
                ..Error::from_code_with_diag(code, self.inner.diag.message().or(error))
            }
        })
    }
}

impl fmt::Debug for Decoder<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Decoder")
            .field("codec_choice", &self.codec_choice())
            .field("max_threads", &self.max_threads())
            .field("parsed", &self.parsed)
            .field("image_count", &self.image_count())
            .field("alpha_present", &self.alpha_present())
            .finish()
    }
}

// ---------------------------------------------------------------------------
// Encoder

/// Encodes images to an AVIF file.
///
/// Consuming methods ([`Encoder::write`] and [`Encoder::finish`]) enforce
/// libavif's single-use encoder contract at compile time:
///
/// ```compile_fail,E0382
/// use avif::safe::{Encoder, Image, PixelFormat};
/// let img = Image::new(4, 4, 8, PixelFormat::Yuv444).unwrap();
/// let enc = Encoder::new().unwrap();
/// let _ = enc.write(&img);
/// let _ = enc.write(&img);
/// ```
pub struct Encoder {
    inner: encoder::Encoder,
}

impl Encoder {
    /// Create a new `Encoder` initialized with libavif's default settings.
    pub fn new() -> Result<Self> {
        Ok(Self {
            inner: encoder::Encoder::default(),
        })
    }

    /// Selected encoder codec choice.
    #[must_use]
    pub fn codec_choice(&self) -> CodecChoice {
        self.inner.settings.fixed.codec_choice
    }

    /// Select the underlying AV1/AV2 encoder codec.
    pub fn set_codec_choice(&mut self, choice: CodecChoice) -> &mut Self {
        self.inner.settings.fixed.codec_choice = choice;
        self
    }

    /// Maximum thread count configured on the encoder.
    #[must_use]
    pub fn max_threads(&self) -> u32 {
        let threads = self.inner.settings.fixed.max_threads;
        u32::try_from(threads.max(1)).unwrap_or(1)
    }

    /// Set the maximum thread count (clamped to `1..=i32::MAX`).
    pub fn set_max_threads(&mut self, max_threads: u32) -> &mut Self {
        let clamped = max_threads.max(1).min(i32::MAX as u32) as i32;
        self.inner.settings.fixed.max_threads = clamped;
        self
    }

    /// Configured encoder speed (`SPEED_DEFAULT` or `0..=10`).
    #[must_use]
    pub fn speed(&self) -> i32 {
        self.inner.settings.fixed.speed
    }

    /// Set encoder speed (`SPEED_DEFAULT` (`-1`) or `0..=10`).
    pub fn set_speed(&mut self, speed: i32) -> Result<&mut Self> {
        if speed != SPEED_DEFAULT && !(SPEED_SLOWEST..=SPEED_FASTEST).contains(&speed) {
            return Err(Error::invalid_argument(format!(
                "speed ({speed}) must be SPEED_DEFAULT (-1) or in 0..=10"
            )));
        }
        self.inner.settings.fixed.speed = speed;
        Ok(self)
    }

    /// Configured color quality (`QUALITY_DEFAULT` or `0..=100`).
    #[must_use]
    pub fn quality(&self) -> i32 {
        self.inner.settings.quality
    }

    /// Set color quality (`QUALITY_DEFAULT` (`-1`) or `0..=100`).
    pub fn set_quality(&mut self, quality: i32) -> Result<&mut Self> {
        if quality != QUALITY_DEFAULT && !(QUALITY_WORST..=QUALITY_BEST).contains(&quality) {
            return Err(Error::invalid_argument(format!(
                "quality ({quality}) must be QUALITY_DEFAULT (-1) or in 0..=100"
            )));
        }
        self.inner.settings.quality = quality;
        Ok(self)
    }

    /// Configured alpha quality (`QUALITY_DEFAULT` or `0..=100`).
    #[must_use]
    pub fn quality_alpha(&self) -> i32 {
        self.inner.settings.quality_alpha
    }

    /// Set alpha quality (`QUALITY_DEFAULT` (`-1`) or `0..=100`).
    pub fn set_quality_alpha(&mut self, quality: i32) -> Result<&mut Self> {
        if quality != QUALITY_DEFAULT && !(QUALITY_WORST..=QUALITY_BEST).contains(&quality) {
            return Err(Error::invalid_argument(format!(
                "quality_alpha ({quality}) must be QUALITY_DEFAULT (-1) or in 0..=100"
            )));
        }
        self.inner.settings.quality_alpha = quality;
        Ok(self)
    }

    /// Keyframe interval for image sequences (`0` = unrestricted).
    #[must_use]
    pub fn keyframe_interval(&self) -> i32 {
        self.inner.settings.fixed.keyframe_interval
    }

    /// Set keyframe interval for image sequences (`>= 0`).
    pub fn set_keyframe_interval(&mut self, interval: i32) -> Result<&mut Self> {
        if interval < 0 {
            return Err(Error::invalid_argument(
                "keyframe_interval must be non-negative",
            ));
        }
        self.inner.settings.fixed.keyframe_interval = interval;
        Ok(self)
    }

    /// Media timescale in Hz for image sequences.
    #[must_use]
    pub fn timescale(&self) -> u64 {
        self.inner.settings.fixed.timescale
    }

    /// Set media timescale in Hz for image sequences.
    pub fn set_timescale(&mut self, timescale: u64) -> &mut Self {
        self.inner.settings.fixed.timescale = timescale;
        self
    }

    /// Sequence repetition count.
    #[must_use]
    pub fn repetition_count(&self) -> i32 {
        self.inner.settings.fixed.repetition_count
    }

    /// Set sequence repetition count (non-negative or [`REPETITION_COUNT_INFINITE`]).
    pub fn set_repetition_count(&mut self, count: i32) -> &mut Self {
        self.inner.settings.fixed.repetition_count = count;
        self
    }

    /// Creation time for image sequences, in seconds since the Unix epoch (`0` = use modification time).
    #[must_use]
    pub fn creation_time(&self) -> u64 {
        self.inner.settings.creation_time
    }

    /// Set creation time for image sequences, in seconds since the Unix epoch.
    ///
    /// If set to `0` (the default), the creation time matches the modification time.
    pub fn set_creation_time(&mut self, creation_time: u64) -> &mut Self {
        self.inner.settings.creation_time = creation_time;
        self
    }

    /// Modification time for image sequences, in seconds since the Unix epoch (`0` = use current time).
    #[must_use]
    pub fn modification_time(&self) -> u64 {
        self.inner.settings.modification_time
    }

    /// Set modification time for image sequences, in seconds since the Unix epoch.
    ///
    /// If set to `0` (the default), the current time is used when finishing.
    pub fn set_modification_time(&mut self, modification_time: u64) -> &mut Self {
        self.inner.settings.modification_time = modification_time;
        self
    }

    /// Log2 of horizontal tile rows (`0..=6`).
    #[must_use]
    pub fn tile_rows_log2(&self) -> i32 {
        self.inner.settings.tile_rows_log2
    }

    /// Set log2 of tile rows (`0..=6`).
    pub fn set_tile_rows_log2(&mut self, log2: i32) -> Result<&mut Self> {
        if !(0..=6).contains(&log2) {
            return Err(Error::invalid_argument(format!(
                "tile_rows_log2 ({log2}) must be in 0..=6"
            )));
        }
        self.inner.settings.tile_rows_log2 = log2;
        Ok(self)
    }

    /// Log2 of vertical tile columns (`0..=6`).
    #[must_use]
    pub fn tile_cols_log2(&self) -> i32 {
        self.inner.settings.tile_columns_log2
    }

    /// Set log2 of tile columns (`0..=6`).
    pub fn set_tile_cols_log2(&mut self, log2: i32) -> Result<&mut Self> {
        if !(0..=6).contains(&log2) {
            return Err(Error::invalid_argument(format!(
                "tile_cols_log2 ({log2}) must be in 0..=6"
            )));
        }
        self.inner.settings.tile_columns_log2 = log2;
        Ok(self)
    }

    /// Whether automatic tiling is enabled.
    #[must_use]
    pub fn auto_tiling(&self) -> bool {
        self.inner.settings.auto_tiling
    }

    /// Enable or disable automatic tiling.
    pub fn set_auto_tiling(&mut self, auto: bool) -> &mut Self {
        self.inner.settings.auto_tiling = auto;
        self
    }

    /// Number of extra spatial layers (`0..MAX_AV1_LAYER_COUNT`).
    #[must_use]
    pub fn extra_layer_count(&self) -> u32 {
        self.inner.settings.fixed.extra_layer_count
    }

    /// Set the number of extra spatial layers (`0..MAX_AV1_LAYER_COUNT`).
    pub fn set_extra_layer_count(&mut self, count: u32) -> Result<&mut Self> {
        if count >= MAX_AV1_LAYER_COUNT {
            return Err(Error::invalid_argument(format!(
                "extra_layer_count ({count}) must be < {MAX_AV1_LAYER_COUNT}"
            )));
        }
        self.inner.settings.fixed.extra_layer_count = count;
        Ok(self)
    }

    /// Set or clear (`value = None`) a codec-specific string option.
    pub fn set_codec_specific_option(
        &mut self,
        key: &str,
        value: Option<&str>,
    ) -> Result<&mut Self> {
        let key = CString::new(key).map_err(|_| {
            Error::invalid_argument("codec-specific option key contains interior NUL")
        })?;
        let value = value.map(CString::new).transpose().map_err(|_| {
            Error::invalid_argument("codec-specific option value contains interior NUL")
        })?;
        self.inner.set_option(&key, value.as_deref());
        Ok(self)
    }

    /// Add one image frame to the encoder (for multi-frame sequences or custom
    /// flags).
    pub fn add_image(
        &mut self,
        image: &Image,
        duration_in_timescales: u64,
        flags: AddImageFlags,
    ) -> Result<()> {
        self.add_image_ref(image.as_ref(), duration_in_timescales, flags)
    }

    /// Add one borrowed [`ImageRef`] frame to the encoder.
    pub fn add_image_ref(
        &mut self,
        image: ImageRef<'_>,
        duration_in_timescales: u64,
        flags: AddImageFlags,
    ) -> Result<()> {
        let result = self.inner.add_image(image.0, duration_in_timescales, flags);
        result.map_err(|result| self.error_from_result(result))
    }

    /// Finish encoding all added frames and return the encoded AVIF bytes.
    ///
    /// Consumes `self`, because an encoder cannot take more images afterwards.
    pub fn finish(self) -> Result<Vec<u8>> {
        let (data, _) = self.finish_with_stats()?;
        Ok(data)
    }

    /// Finish encoding all added frames and return both the encoded AVIF bytes
    /// and [`IoStats`].
    pub fn finish_with_stats(mut self) -> Result<(Vec<u8>, IoStats)> {
        match self.inner.finish() {
            Ok(file) => Ok((file, self.io_stats())),
            Err(result) => Err(self.error_from_result(result)),
        }
    }

    /// Encode a single still [`Image`] and return the encoded AVIF bytes.
    ///
    /// Consumes `self`, because an encoder cannot take more images afterwards.
    pub fn write(self, image: &Image) -> Result<Vec<u8>> {
        self.write_ref(image.as_ref())
    }

    /// Encode a single still [`ImageRef`] and return the encoded AVIF bytes.
    pub fn write_ref(self, image: ImageRef<'_>) -> Result<Vec<u8>> {
        let (data, _) = self.write_ref_with_stats(image)?;
        Ok(data)
    }

    /// Encode a single still [`Image`] and return both the encoded AVIF bytes
    /// and [`IoStats`].
    pub fn write_with_stats(self, image: &Image) -> Result<(Vec<u8>, IoStats)> {
        self.write_ref_with_stats(image.as_ref())
    }

    /// Encode a single still [`ImageRef`] and return both the encoded AVIF
    /// bytes and [`IoStats`].
    pub fn write_ref_with_stats(mut self, image: ImageRef<'_>) -> Result<(Vec<u8>, IoStats)> {
        match self.inner.write(image.0) {
            Ok(file) => Ok((file, self.io_stats())),
            Err(result) => Err(self.error_from_result(result)),
        }
    }

    /// OBU byte-size statistics from the most recent write.
    #[must_use]
    pub fn io_stats(&self) -> IoStats {
        self.inner.io_stats
    }

    /// Return the message about the last error, if there is one.
    #[must_use]
    pub fn diagnostics(&self) -> Option<String> {
        self.inner.diag.message()
    }

    fn error_from_result(&self, code: ErrorCode) -> Error {
        Error::from_code_with_diag(code, self.diagnostics())
    }
}

impl fmt::Debug for Encoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Encoder")
            .field("codec_choice", &self.codec_choice())
            .field("max_threads", &self.max_threads())
            .field("speed", &self.speed())
            .field("quality", &self.quality())
            .field("quality_alpha", &self.quality_alpha())
            .finish()
    }
}

// ---------------------------------------------------------------------------
// Free helper functions

/// How [`Encoder::set_auto_tiling`] divides an image: the base 2 logarithms of the number of
/// rows and columns of tiles.
#[must_use]
pub fn auto_tiling_log2(width: u32, height: u32) -> (i32, i32) {
    encoder::tile_configuration(encoder::AUTO_TILING_THREADS, width, height)
}

/// Check whether `input` starts with a compatible AVIF/AVIS `ftyp` box without
/// allocating.
#[must_use]
pub fn peek_compatible_file_type(input: &[u8]) -> bool {
    boxes::is_compatible_file(input)
}

/// Return libavif's version string (e.g. `"1.4.2"`).
#[must_use]
pub fn version() -> &'static str {
    avif::VERSION
}

/// Return a human-readable summary of available codec versions.
#[must_use]
pub fn codec_versions() -> String {
    codec::versions()
}
