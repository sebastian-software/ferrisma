//! Safe, narrow still-image encoder boundary over the workspace libavif port.
//! Input rows are straight-alpha sRGB RGBA, 8-bit or (since 2026-11-15) `u16`
//! at the image depth; output uses CICP 1/13/6 and full range.
//!
//! Internal to `ferrisma`: this crate follows no SemVer of its own,
//! `ferrisma` requires exactly the version released with it (an `=`
//! requirement), and any release may change this API. It is not for
//! direct use; enable the matching `ferrisma` feature instead (ADR-0040,
//! problem 7).
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use avif::{avif as image_api, exif as exif_api, rawdata, reformat, write};
use ferrisma_kernels::{Kernels, RgbPlane, RgbToYuvParams, YuvChroma, YuvPlanesMut};
use std::ffi::CStr;
use std::mem::MaybeUninit;

/// Output chroma layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chroma {
    Yuv444,
    Yuv422,
    Yuv420,
}

impl Chroma {
    const fn avif_pixel_format(self) -> u32 {
        match self {
            Self::Yuv444 => AVIF_PIXEL_FORMAT_YUV444,
            Self::Yuv422 => AVIF_PIXEL_FORMAT_YUV422,
            Self::Yuv420 => AVIF_PIXEL_FORMAT_YUV420,
        }
    }

    /// Chroma plane dimensions `(width, height)` for luma dimensions `(w, h)`.
    #[must_use]
    pub const fn chroma_dimensions(self, width: u32, height: u32) -> (u32, u32) {
        match self {
            Self::Yuv444 => (width, height),
            Self::Yuv422 => (width.div_ceil(2), height),
            Self::Yuv420 => (width.div_ceil(2), height.div_ceil(2)),
        }
    }
}

/// Shared AVIF value types re-exported from `ferrisma-libavif`'s safe boundary
/// so the read and write bridges exchange them without duplicate definitions
/// (#547).
pub use avif::safe::{ChromaSamplePosition, ContentLightLevelInfo as ContentLightLevel, YuvRange};

const fn avif_range(range: YuvRange) -> u32 {
    match range {
        YuvRange::Limited => AVIF_RANGE_LIMITED,
        YuvRange::Full => AVIF_RANGE_FULL,
    }
}

fn avif_chroma_sample_position(position: ChromaSamplePosition) -> Result<u32, EncodeError> {
    match position {
        ChromaSamplePosition::Unknown => Ok(AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN),
        ChromaSamplePosition::Vertical => Ok(AVIF_CHROMA_SAMPLE_POSITION_VERTICAL),
        ChromaSamplePosition::Colocated => Ok(AVIF_CHROMA_SAMPLE_POSITION_COLOCATED),
        ChromaSamplePosition::Reserved => Err(EncodeError::new(
            ErrorKind::InvalidOptions,
            "libavif-rs refuses reserved AV1 chroma sample position (3)",
        )),
    }
}

/// Configuration for encoding native planar YUV(A) samples directly into AVIF
/// without an RGB-to-YUV conversion buffer or `avifImageRGBToYUV` pass.
#[derive(Clone, Copy, Debug)]
pub struct YuvConfig {
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    pub quality: u8,
    pub alpha_quality: u8,
    pub speed: u8,
    pub threads: usize,
    pub chroma: Chroma,
    pub depth: u8,
    pub range: YuvRange,
    pub chroma_sample_position: ChromaSamplePosition,
    pub color_primaries: u16,
    pub transfer_characteristics: u16,
    pub matrix_coefficients: u16,
}

/// H.273 CICP color signaling for an AVIF image (`colr` `nclx` and AV1
/// sequence header).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorSignaling {
    pub color_primaries: u16,
    pub transfer_characteristics: u16,
    pub matrix_coefficients: u16,
}

impl ColorSignaling {
    /// Standard full-range sRGB (`1/13/6`, libavif default).
    pub const SRGB: Self = Self {
        color_primaries: AVIF_COLOR_PRIMARIES_BT709,
        transfer_characteristics: AVIF_TRANSFER_CHARACTERISTICS_SRGB,
        matrix_coefficients: AVIF_MATRIX_COEFFICIENTS_BT601,
    };
}

/// Configuration for one still image. `has_alpha` false ignores the row's
/// alpha samples; true treats them as straight alpha. `threads` is clamped
/// to 1–256. Quality, alpha quality and speed use libavif's integer scales and
/// are passed unchanged (`avifEncoder::quality`, `qualityAlpha`, `speed`).
/// `depth` is the AV1 depth, 8, 10 or 12 (12 since 2026-11-15).
/// `sample_depth` is the depth of the RGB rows libavif converts
/// (`avifRGBImage::depth`): 8 (`write_row`, `u8` samples, which libavif
/// scales to `depth`) or `depth` itself (`write_row_u16`, samples
/// `0..=2^depth - 1`), the engine's deep rows (ADR-0021, amendment of
/// 2026-11-15).
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    pub quality: u8,
    pub alpha_quality: u8,
    pub speed: u8,
    pub threads: usize,
    pub chroma: Chroma,
    pub depth: u8,
    pub sample_depth: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    InvalidOptions,
    ResourceExhausted,
    Failed,
}

#[derive(Debug)]
pub struct EncodeError {
    kind: ErrorKind,
    message: String,
}
impl EncodeError {
    fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn into_parts(self) -> (ErrorKind, String) {
        (self.kind, self.message)
    }
}
impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for EncodeError {}

/// Errors that can occur when finishing with an encoded output limit.
#[derive(Debug)]
pub enum BoundedEncodeError {
    /// An error during ordinary encoder operation.
    Encode(EncodeError),
    /// libavif produced more than the requested number of bytes.
    OutputLimitExceeded {
        /// Size of libavif's encoded buffer.
        needed: usize,
        /// Requested maximum encoded size.
        limit: usize,
    },
}

impl std::fmt::Display for BoundedEncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Encode(error) => std::fmt::Display::fmt(error, f),
            Self::OutputLimitExceeded { needed, limit } => write!(
                f,
                "encoded output exceeds max_output_bytes: it needs at least {needed} bytes, and the limit is {limit}"
            ),
        }
    }
}

impl std::error::Error for BoundedEncodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Encode(error) => Some(error),
            Self::OutputLimitExceeded { .. } => None,
        }
    }
}

impl From<EncodeError> for BoundedEncodeError {
    fn from(error: EncodeError) -> Self {
        Self::Encode(error)
    }
}

// Values from libavif's `avif.h`; the generated bindings keep C enums as
// plain integers.
const AVIF_RESULT_OK: u32 = 0;
const AVIF_RESULT_INVALID_ARGUMENT: u32 = 24;
const AVIF_RESULT_OUT_OF_MEMORY: u32 = 26;
const AVIF_PIXEL_FORMAT_YUV444: u32 = 1;
const AVIF_PIXEL_FORMAT_YUV422: u32 = 2;
const AVIF_PIXEL_FORMAT_YUV420: u32 = 3;
const AVIF_RGB_FORMAT_RGB: u32 = 0;
const AVIF_RGB_FORMAT_RGBA: u32 = 1;
const AVIF_RANGE_LIMITED: u32 = 0;
const AVIF_RANGE_FULL: u32 = 1;
const AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN: u32 = 0;
const AVIF_CHROMA_SAMPLE_POSITION_VERTICAL: u32 = 1;
const AVIF_CHROMA_SAMPLE_POSITION_COLOCATED: u32 = 2;
const AVIF_COLOR_PRIMARIES_BT709: u16 = 1;
const AVIF_TRANSFER_CHARACTERISTICS_SRGB: u16 = 13;
const AVIF_MATRIX_COEFFICIENTS_BT601: u16 = 6;
/// libavif's quality range ends at `AVIF_QUALITY_BEST` (lossless quantizer).
const MAX_QUALITY: u8 = 100;
/// libavif's speed range, `AVIF_SPEED_SLOWEST` to `AVIF_SPEED_FASTEST`.
const MAX_SPEED: u8 = 10;
/// Ferrisma caps encoder threads at 256 as well.
const MAX_THREADS: usize = 256;
/// At most this many row bands convert RGB to YUV at once.
const MAX_BANDS: usize = 8;
/// Bands shorter than this cost more in thread start-up than they save.
const MIN_BAND_ROWS: u32 = 64;
/// Bands smaller than this pixel area cost more in thread start-up than they save.
const MIN_PIXELS_PER_BAND: u64 = 65_536;

/// Validate the request and return the simultaneous RGB(A) conversion strip
/// and YUV(A) plane sample bytes for [`Frame::new`].
/// This excludes allocator overhead, codec scratch and compressed output.
///
/// # Errors
/// Returns `InvalidOptions` for unsupported settings or size overflow.
pub fn required_frame_bytes(request: &Config) -> Result<usize, EncodeError> {
    required_frame_bytes_with_mode(request, false)
}

/// Validate the request and return the simultaneous RGB(A) conversion strip
/// and YUV(A) plane sample bytes for [`Frame::new_serial_conversion`], which
/// keeps row-intake conversion single-threaded so callers with an active
/// transform or orientation worker pool do not spawn a second concurrent pool
/// during `write_row` / `write_row_u16`.
///
/// # Errors
/// Returns `InvalidOptions` for unsupported settings or size overflow.
pub fn required_frame_bytes_serial_conversion(request: &Config) -> Result<usize, EncodeError> {
    required_frame_bytes_with_mode(request, true)
}

fn required_frame_bytes_with_mode(
    request: &Config,
    serial_conversion: bool,
) -> Result<usize, EncodeError> {
    let invalid = |message: &str| EncodeError::new(ErrorKind::InvalidOptions, message);
    if !matches!(request.depth, 8 | 10 | 12) {
        return Err(invalid("libavif-rs backend depth must be 8, 10 or 12"));
    }
    if request.sample_depth != 8 && request.sample_depth != request.depth {
        return Err(invalid(
            "libavif-rs backend rows must be 8-bit or at the image depth",
        ));
    }
    if request.quality > MAX_QUALITY {
        return Err(invalid("libavif quality must be between 0 and 100"));
    }
    if request.alpha_quality > MAX_QUALITY {
        return Err(invalid("libavif alpha quality must be between 0 and 100"));
    }
    if request.speed > MAX_SPEED {
        return Err(invalid("libavif speed must be between 0 and 10"));
    }
    if request.width == 0 || request.height == 0 {
        return Err(invalid("output dimensions must be nonzero"));
    }
    request
        .width
        .checked_mul(4)
        .ok_or_else(|| invalid("output row size overflows"))?;
    rgb_row_bytes(request).ok_or_else(|| invalid("output row size overflows"))?;
    let bytes = frame_bytes(request, serial_conversion)
        .ok_or_else(|| invalid("output frame size overflows"))?;
    let rgba_stream_samples = usize::try_from(request.width)
        .ok()
        .and_then(|w| w.checked_mul(usize::try_from(request.height).ok()?))
        .and_then(|px| px.checked_mul(4));
    if isize::try_from(bytes).is_err()
        || rgba_stream_samples.is_none_or(|n| isize::try_from(n).is_err())
    {
        return Err(invalid("output frame size overflows"));
    }
    Ok(bytes)
}

/// Native-depth RGB (opaque) or RGBA (alpha) sample storage. Storing
/// `sample_depth > 8` in `Vec<u16>` guarantees `align_of::<u16>()` alignment
/// for `avifImageRGBToYUV`'s `*const u16` reads (both 3-channel RGB at 6 bytes
/// per pixel and 4-channel RGBA at 8 bytes per pixel stay 2-byte aligned) and
/// avoids per-sample byte serialization.
enum FrameSamples {
    U8(Vec<u8>),
    U16(Vec<u16>),
}

impl FrameSamples {
    fn clear(&mut self) {
        match self {
            Self::U8(samples) => samples.clear(),
            Self::U16(samples) => samples.clear(),
        }
    }

    fn as_band_mut(&mut self) -> BandSamples<'_> {
        match self {
            Self::U8(samples) => BandSamples::U8(samples),
            Self::U16(samples) => BandSamples::U16(samples),
        }
    }
}

/// Mutable view over one or more RGB(A) rows in native sample storage.
enum BandSamples<'a> {
    U8(&'a mut [u8]),
    U16(&'a mut [u16]),
}

impl BandSamples<'_> {
    fn split_at_mut(self, mid: usize) -> (Self, Self) {
        match self {
            Self::U8(slice) => {
                let (head, tail) = slice.split_at_mut(mid);
                (Self::U8(head), Self::U8(tail))
            }
            Self::U16(slice) => {
                let (head, tail) = slice.split_at_mut(mid);
                (Self::U16(head), Self::U16(tail))
            }
        }
    }
}

/// An owned frame accepting each output row exactly once from top to bottom.
/// Rows stream into a bounded RGB (opaque) or RGBA (alpha) strip and convert
/// directly into pre-allocated `avifImage` YUV(A) planes via
/// `avifImageRGBToYUV` as each strip fills, avoiding a full RGB(A) frame
/// allocation while preserving bit-identical samples.
pub struct Frame {
    request: Config,
    /// Pre-allocated `avifImage` receiving converted YUV (and optional alpha)
    /// planes strip by strip.
    image: Image,
    /// Rolling strip of pending RGB (opaque) or RGBA (alpha) samples: `u8` at
    /// `sample_depth` 8, native `u16` above so the buffer satisfies
    /// `align_of::<u16>()` for `avifImageRGBToYUV`.
    strip: FrameSamples,
    /// Maximum rows buffered before flushing to `image` (always even unless
    /// `request.height == 1`).
    strip_rows: u32,
    /// First image row currently buffered in `strip` (always even, as 4:2:0
    /// `avifImageSetViewRect` requires).
    strip_y: u32,
    /// Number of rows currently buffered in `strip`.
    buffered: u32,
    /// Next expected row index `y`.
    next: u32,
    /// Set permanently after a failed strip flush so callers cannot retry rows
    /// or call `finish()` on partially uninitialized YUV(A) planes.
    poisoned: bool,
    /// When true, strip RGB-to-YUV conversion stays on the calling thread
    /// during `write_row` / `write_row_u16` while `finish` still uses
    /// `request.threads` for `avifEncoderWrite`.
    serial_conversion: bool,
}

impl Frame {
    /// Allocate the YUV(A) planes and bounded RGB(A) conversion strip after
    /// validating the request. Callers that budget pixels should reserve
    /// `required_frame_bytes` before this call.
    ///
    /// # Errors
    /// Returns an error for invalid options or failed allocation.
    pub fn new(request: Config) -> Result<Self, EncodeError> {
        Self::new_with_mode(request, false, ColorSignaling::SRGB, None)
    }

    /// Like [`Frame::new`], with explicit H.273 CICP [`ColorSignaling`] and
    /// optional [`ContentLightLevel`] (`clli`) metadata (e.g. for 10/12-bit
    /// BT.2100 PQ or HLG HDR encoding).
    ///
    /// # Errors
    /// Returns an error for invalid options or failed allocation.
    pub fn new_with_color(
        request: Config,
        color: ColorSignaling,
        clli: Option<ContentLightLevel>,
    ) -> Result<Self, EncodeError> {
        Self::new_with_mode(request, false, color, clli)
    }

    /// Like [`Frame::new`], but keeps row-intake RGB-to-YUV strip conversion
    /// single-threaded on the calling thread (spawning zero worker threads
    /// during `write_row` / `write_row_u16`), while [`Frame::finish`] still
    /// runs `avifEncoderWrite` with `request.threads`. Callers that budget
    /// pixels should reserve [`required_frame_bytes_serial_conversion`] before
    /// this call.
    ///
    /// # Errors
    /// Returns an error for invalid options or failed allocation.
    pub fn new_serial_conversion(request: Config) -> Result<Self, EncodeError> {
        Self::new_with_mode(request, true, ColorSignaling::SRGB, None)
    }

    /// Like [`Frame::new_serial_conversion`], with explicit H.273 CICP
    /// [`ColorSignaling`] and optional [`ContentLightLevel`] (`clli`) metadata.
    ///
    /// # Errors
    /// Returns an error for invalid options or failed allocation.
    pub fn new_serial_conversion_with_color(
        request: Config,
        color: ColorSignaling,
        clli: Option<ContentLightLevel>,
    ) -> Result<Self, EncodeError> {
        Self::new_with_mode(request, true, color, clli)
    }

    fn new_with_mode(
        request: Config,
        serial_conversion: bool,
        color: ColorSignaling,
        clli: Option<ContentLightLevel>,
    ) -> Result<Self, EncodeError> {
        required_frame_bytes_with_mode(&request, serial_conversion)?;
        let format = request.chroma.avif_pixel_format();
        let image = new_image_with_color(&request, format, color, clli)?;
        allocate_planes(&image, request.has_alpha)?;
        let strip_rows = strip_rows(&request, serial_conversion);
        let samples = request.width as usize * strip_rows as usize * rgb_channels(&request);
        let strip = if request.sample_depth > 8 {
            let mut buf = Vec::new();
            buf.try_reserve_exact(samples).map_err(|_| {
                EncodeError::new(
                    ErrorKind::ResourceExhausted,
                    "cannot allocate the RGB conversion strip for libavif",
                )
            })?;
            FrameSamples::U16(buf)
        } else {
            let mut buf = Vec::new();
            buf.try_reserve_exact(samples).map_err(|_| {
                EncodeError::new(
                    ErrorKind::ResourceExhausted,
                    "cannot allocate the RGB conversion strip for libavif",
                )
            })?;
            FrameSamples::U8(buf)
        };
        Ok(Self {
            request,
            image,
            strip,
            strip_rows,
            strip_y: 0,
            buffered: 0,
            next: 0,
            poisoned: false,
            serial_conversion,
        })
    }

    /// Attach sanitized EXIF (raw TIFF payload) and/or XMP (UTF-8 XML/RDF)
    /// metadata items to this AVIF image before encoding (ADR-0052).
    ///
    /// # Errors
    /// Returns an error if the frame is poisoned or if libavif rejects or
    /// cannot allocate the metadata payload.
    pub fn set_metadata(
        &mut self,
        exif: Option<&[u8]>,
        xmp: Option<&[u8]>,
    ) -> Result<(), EncodeError> {
        self.check_not_poisoned()?;
        attach_image_metadata(&self.image, exif, xmp)
    }

    fn check_not_poisoned(&self) -> Result<(), EncodeError> {
        if self.poisoned {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs frame failed during a previous strip flush",
            ));
        }
        Ok(())
    }

    /// Append exactly one full RGBA8 row in increasing y order.
    ///
    /// # Errors
    /// Returns an error for a poisoned frame, an out-of-order row, an
    /// incorrect row length, or a failed strip conversion.
    pub fn write_row(&mut self, y: u32, rgba: &[u8]) -> Result<(), EncodeError> {
        self.check_not_poisoned()?;
        self.check_row(y, rgba.len(), 8)?;
        let FrameSamples::U8(buf) = &mut self.strip else {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs backend received rows out of order, of the wrong length or depth",
            ));
        };
        if self.request.has_alpha {
            buf.extend_from_slice(rgba);
        } else {
            let start = buf.len();
            let dst_len = self.request.width as usize * 3;
            buf.resize(start + dst_len, 0);
            for (dst, pixel) in buf[start..]
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(rgba.as_chunks::<4>().0)
            {
                *dst = [pixel[0], pixel[1], pixel[2]];
            }
        }
        self.finish_row(y)
    }

    /// Append exactly one full RGBA row of `u16` samples at the image depth
    /// (`sample_depth` = `depth` above 8), in increasing y order.
    ///
    /// # Errors
    /// Returns an error for a poisoned frame, an out-of-order row, an
    /// incorrect row length, an 8-bit frame, a sample above `2^depth - 1`, or
    /// a failed strip conversion.
    pub fn write_row_u16(&mut self, y: u32, rgba: &[u16]) -> Result<(), EncodeError> {
        self.check_not_poisoned()?;
        self.check_row(y, rgba.len(), self.request.depth.max(9))?;
        let max = ((1_u32 << self.request.depth) - 1) as u16;
        // `max` is `2^depth - 1` (`0x03FF` or `0x0FFF`), so any sample above
        // `max` sets a bit outside `max` in the branchless bitwise OR fold.
        if (rgba.iter().fold(0_u16, |acc, &sample| acc | sample) & !max) != 0 {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs backend received a sample above the image depth",
            ));
        }
        let FrameSamples::U16(buf) = &mut self.strip else {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs backend received rows out of order, of the wrong length or depth",
            ));
        };
        if self.request.has_alpha {
            buf.extend_from_slice(rgba);
        } else {
            let start = buf.len();
            let dst_len = self.request.width as usize * 3;
            buf.resize(start + dst_len, 0);
            for (dst, pixel) in buf[start..]
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(rgba.as_chunks::<4>().0)
            {
                *dst = [pixel[0], pixel[1], pixel[2]];
            }
        }
        self.finish_row(y)
    }

    fn finish_row(&mut self, y: u32) -> Result<(), EncodeError> {
        self.buffered += 1;
        if self.buffered == self.strip_rows || y + 1 == self.request.height {
            let count = self.buffered;
            let y_offset = self.strip_y;
            let row_bytes = match rgb_row_bytes(&self.request) {
                Some(bytes) => bytes,
                None => {
                    self.poisoned = true;
                    self.strip.clear();
                    self.buffered = 0;
                    return Err(EncodeError::new(
                        ErrorKind::InvalidOptions,
                        "row size overflows",
                    ));
                }
            };
            let bands = conversion_bands(
                self.request.width,
                count,
                strip_conversion_threads(&self.request, self.serial_conversion),
            );
            let result = rgb_to_yuv_range(
                &self.image,
                &self.request,
                self.strip.as_band_mut(),
                y_offset,
                count,
                row_bytes,
                bands,
            );
            self.strip.clear();
            self.buffered = 0;
            if let Err(err) = result {
                self.poisoned = true;
                return Err(err);
            }
            self.strip_y += count;
        }
        self.next = y + 1;
        Ok(())
    }

    fn check_row(&self, y: u32, samples: usize, depth: u8) -> Result<(), EncodeError> {
        if y != self.next
            || y >= self.request.height
            || samples != 4 * self.request.width as usize
            || (self.request.sample_depth > 8) != (depth > 8)
        {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs backend received rows out of order, of the wrong length or depth",
            ));
        }
        Ok(())
    }

    /// Encode the complete frame. Codec scratch and compressed bytes are not
    /// covered by `required_frame_bytes`.
    ///
    /// # Errors
    /// Returns an error for a poisoned frame, incomplete input, failed
    /// encoding or allocation.
    pub fn finish(self) -> Result<Vec<u8>, EncodeError> {
        self.encode()?.into_bytes()
    }

    /// Encode the complete frame and limit the bytes copied from libavif.
    /// The codec first materializes its own output buffer.
    ///
    /// # Errors
    /// The errors from [`Self::finish`], or
    /// [`BoundedEncodeError::OutputLimitExceeded`] if the encoded buffer is
    /// larger than `max_output_bytes`.
    pub fn finish_with_limit(self, max_output_bytes: usize) -> Result<Vec<u8>, BoundedEncodeError> {
        let output = self.encode()?;
        if output.0.size > max_output_bytes {
            return Err(BoundedEncodeError::OutputLimitExceeded {
                needed: output.0.size,
                limit: max_output_bytes,
            });
        }
        output.into_bytes().map_err(BoundedEncodeError::from)
    }

    fn encode(self) -> Result<Output, EncodeError> {
        self.check_not_poisoned()?;
        if self.next != self.request.height || self.buffered != 0 {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs backend finished before the last row",
            ));
        }
        drop(self.strip);
        encode_image(&self.request, &self.image)
    }
}

/// Channels stored in the RGB(A) conversion strip: 3 for opaque frames
/// (`AVIF_RGB_FORMAT_RGB`), 4 when alpha is encoded (`AVIF_RGB_FORMAT_RGBA`).
fn rgb_channels(request: &Config) -> usize {
    if request.has_alpha { 4 } else { 3 }
}

/// Bytes per RGB(A) sample of the strip: 1 at 8 bits, 2 (`uint16_t`) above.
fn rgb_sample_bytes(request: &Config) -> usize {
    if request.sample_depth > 8 { 2 } else { 1 }
}

/// Byte stride of one RGB(A) row in the conversion strip.
fn rgb_row_bytes(request: &Config) -> Option<u32> {
    let pixel_bytes = u32::try_from(rgb_channels(request) * rgb_sample_bytes(request)).ok()?;
    request.width.checked_mul(pixel_bytes)
}

/// Thread budget for row-intake strip conversion: 1 when the caller selected
/// serial conversion (avoiding nested thread pools during `write_row`),
/// otherwise `request.threads` clamped to `1..=MAX_THREADS`.
fn strip_conversion_threads(request: &Config, serial_conversion: bool) -> usize {
    if serial_conversion {
        1
    } else {
        request.threads.clamp(1, MAX_THREADS)
    }
}

/// Rows buffered in one streaming RGB-to-YUV strip. Single-threaded, narrow, or
/// serial-conversion encodes buffer at most two rows (the 2x2 block height of
/// 4:2:0); standalone multi-threaded encodes whose strips meet
/// `MIN_PIXELS_PER_BAND` buffer enough rows per active conversion band (at
/// least `MIN_BAND_ROWS`, capped at `MIN_BAND_ROWS * min(threads, MAX_BANDS)`)
/// so parallel conversion amortizes worker start-up without materializing a
/// full RGB frame. Always even (unless `height == 1`) so every strip starts on
/// an even row as 4:2:0 `avifImageSetViewRect` requires.
fn strip_rows(request: &Config, serial_conversion: bool) -> u32 {
    let threads = strip_conversion_threads(request, serial_conversion);
    let max_strip = MIN_BAND_ROWS
        .saturating_mul(u32::try_from(threads.min(MAX_BANDS)).unwrap_or(1))
        .min(request.height);
    let bands = conversion_bands(request.width, max_strip, threads);
    if bands == 1 {
        request.height.min(2)
    } else {
        let width = u64::from(request.width).max(1);
        let rows_for_pixels =
            u32::try_from(MIN_PIXELS_PER_BAND.div_ceil(width)).unwrap_or(u32::MAX);
        let rows_per_band = MIN_BAND_ROWS.max(rows_for_pixels).next_multiple_of(2);
        let bands = u32::try_from(bands).unwrap_or(1);
        rows_per_band.saturating_mul(bands).min(max_strip)
    }
}

/// Tightly packed YUV(A) plane bytes without any RGB conversion strip.
fn yuv_planes_bytes(
    width: u32,
    height: u32,
    chroma: Chroma,
    depth: u8,
    has_alpha: bool,
) -> Option<usize> {
    let width = usize::try_from(width).ok()?;
    let height = usize::try_from(height).ok()?;
    let pixels = width.checked_mul(height)?;
    let sample: usize = if depth > 8 { 2 } else { 1 };
    let chroma_samples = match chroma {
        Chroma::Yuv444 => pixels.checked_mul(2)?,
        Chroma::Yuv422 => width.div_ceil(2).checked_mul(height)?.checked_mul(2)?,
        Chroma::Yuv420 => width
            .div_ceil(2)
            .checked_mul(height.div_ceil(2))?
            .checked_mul(2)?,
    };
    let alpha = if has_alpha { pixels } else { 0 };
    pixels
        .checked_add(chroma_samples)?
        .checked_add(alpha)?
        .checked_mul(sample)
}

/// Validate a native YUV encode request and return the tightly packed YUV(A)
/// plane sample bytes required by [`YuvFrame::new`]. Unlike
/// [`required_frame_bytes`], no RGB(A) conversion strip is allocated.
///
/// # Errors
/// Returns `InvalidOptions` for unsupported settings or size overflow.
pub fn required_yuv_frame_bytes(request: &YuvConfig) -> Result<usize, EncodeError> {
    let invalid = |message: &str| EncodeError::new(ErrorKind::InvalidOptions, message);
    if !matches!(request.depth, 8 | 10 | 12) {
        return Err(invalid("libavif-rs backend depth must be 8, 10 or 12"));
    }
    if request.quality > MAX_QUALITY {
        return Err(invalid("libavif quality must be between 0 and 100"));
    }
    if request.alpha_quality > MAX_QUALITY {
        return Err(invalid("libavif alpha quality must be between 0 and 100"));
    }
    if request.speed > MAX_SPEED {
        return Err(invalid("libavif speed must be between 0 and 10"));
    }
    if request.width == 0 || request.height == 0 {
        return Err(invalid("output dimensions must be nonzero"));
    }
    avif_chroma_sample_position(request.chroma_sample_position)?;
    let bytes = yuv_planes_bytes(
        request.width,
        request.height,
        request.chroma,
        request.depth,
        request.has_alpha,
    )
    .ok_or_else(|| invalid("output frame size overflows"))?;
    if isize::try_from(bytes).is_err() {
        return Err(invalid("output frame size overflows"));
    }
    Ok(bytes)
}

/// An owned `avifImage` populated directly with native YUV (and optional
/// straight alpha) planes without an RGB conversion buffer or
/// `avifImageRGBToYUV` call.
pub struct YuvFrame {
    request: YuvConfig,
    image: Image,
    y_next: u32,
    u_next: u32,
    v_next: u32,
    a_next: u32,
}

impl YuvFrame {
    /// Validate `request`, create an `avifImage` with the caller's exact CICP,
    /// range, chroma subsampling, and chroma sample position, and allocate its
    /// YUV(A) planes directly (no RGB strip).
    ///
    /// # Errors
    /// Returns an error for invalid options or failed allocation.
    pub fn new(request: YuvConfig) -> Result<Self, EncodeError> {
        Self::new_with_clli(request, None)
    }

    /// Like [`YuvFrame::new`], attaching optional [`ContentLightLevel`] (`clli`)
    /// metadata to the encoded AVIF container.
    ///
    /// # Errors
    /// Returns an error for invalid options or failed allocation.
    pub fn new_with_clli(
        request: YuvConfig,
        clli: Option<ContentLightLevel>,
    ) -> Result<Self, EncodeError> {
        required_yuv_frame_bytes(&request)?;
        let image = new_yuv_image(&request, clli)?;
        allocate_planes(&image, request.has_alpha)?;
        Ok(Self {
            request,
            image,
            y_next: 0,
            u_next: 0,
            v_next: 0,
            a_next: 0,
        })
    }

    /// Attach sanitized EXIF (raw TIFF payload) and/or XMP (UTF-8 XML/RDF)
    /// metadata items to this native YUV AVIF image before encoding (ADR-0052).
    ///
    /// # Errors
    /// Returns an error if libavif rejects or cannot allocate the metadata
    /// payload.
    pub fn set_metadata(
        &mut self,
        exif: Option<&[u8]>,
        xmp: Option<&[u8]>,
    ) -> Result<(), EncodeError> {
        attach_image_metadata(&self.image, exif, xmp)
    }

    /// Append luma (`Y`) row `y` in increasing order as native-endian sample
    /// bytes (`width` bytes at 8-bit, `width * 2` bytes at 10/12-bit).
    ///
    /// # Errors
    /// Returns an error for out-of-order rows, wrong slice length, or samples
    /// exceeding `2^depth - 1`.
    pub fn write_y_row_bytes(&mut self, y: u32, row: &[u8]) -> Result<(), EncodeError> {
        self.write_plane_row_bytes(0, y, row)
    }

    /// Append `U` (`Cb`) row `y` in increasing order as native-endian sample bytes.
    ///
    /// # Errors
    /// Returns an error for out-of-order rows, wrong slice length, or samples
    /// exceeding `2^depth - 1`.
    pub fn write_u_row_bytes(&mut self, y: u32, row: &[u8]) -> Result<(), EncodeError> {
        self.write_plane_row_bytes(1, y, row)
    }

    /// Append `V` (`Cr`) row `y` in increasing order as native-endian sample bytes.
    ///
    /// # Errors
    /// Returns an error for out-of-order rows, wrong slice length, or samples
    /// exceeding `2^depth - 1`.
    pub fn write_v_row_bytes(&mut self, y: u32, row: &[u8]) -> Result<(), EncodeError> {
        self.write_plane_row_bytes(2, y, row)
    }

    /// Append straight-alpha row `y` in increasing order as native-endian
    /// sample bytes.
    ///
    /// # Errors
    /// Returns an error when `has_alpha` is false, for out-of-order rows, wrong
    /// slice length, or samples exceeding `2^depth - 1`.
    pub fn write_alpha_row_bytes(&mut self, y: u32, row: &[u8]) -> Result<(), EncodeError> {
        if !self.request.has_alpha {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs native YUV frame was created without an alpha plane",
            ));
        }
        self.write_plane_row_bytes(3, y, row)
    }

    /// Append luma (`Y`) row `y` of `u16` samples (`depth > 8`).
    ///
    /// # Errors
    /// Returns an error for 8-bit frames, out-of-order rows, wrong length, or
    /// samples exceeding `2^depth - 1`.
    pub fn write_y_row_u16(&mut self, y: u32, row: &[u16]) -> Result<(), EncodeError> {
        self.write_plane_row_u16(0, y, row)
    }

    /// Append `U` (`Cb`) row `y` of `u16` samples (`depth > 8`).
    ///
    /// # Errors
    /// Returns an error for 8-bit frames, out-of-order rows, wrong length, or
    /// samples exceeding `2^depth - 1`.
    pub fn write_u_row_u16(&mut self, y: u32, row: &[u16]) -> Result<(), EncodeError> {
        self.write_plane_row_u16(1, y, row)
    }

    /// Append `V` (`Cr`) row `y` of `u16` samples (`depth > 8`).
    ///
    /// # Errors
    /// Returns an error for 8-bit frames, out-of-order rows, wrong length, or
    /// samples exceeding `2^depth - 1`.
    pub fn write_v_row_u16(&mut self, y: u32, row: &[u16]) -> Result<(), EncodeError> {
        self.write_plane_row_u16(2, y, row)
    }

    /// Append straight-alpha row `y` of `u16` samples (`depth > 8`).
    ///
    /// # Errors
    /// Returns an error when `has_alpha` is false, for 8-bit frames,
    /// out-of-order rows, wrong length, or samples exceeding `2^depth - 1`.
    pub fn write_alpha_row_u16(&mut self, y: u32, row: &[u16]) -> Result<(), EncodeError> {
        if !self.request.has_alpha {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs native YUV frame was created without an alpha plane",
            ));
        }
        self.write_plane_row_u16(3, y, row)
    }

    fn plane_dims(&self, plane: usize) -> (u32, u32) {
        if plane == 0 || plane == 3 {
            (self.request.width, self.request.height)
        } else {
            self.request
                .chroma
                .chroma_dimensions(self.request.width, self.request.height)
        }
    }

    fn plane_next_mut(&mut self, plane: usize) -> &mut u32 {
        match plane {
            0 => &mut self.y_next,
            1 => &mut self.u_next,
            2 => &mut self.v_next,
            _ => &mut self.a_next,
        }
    }

    fn write_plane_row_bytes(
        &mut self,
        plane: usize,
        y: u32,
        row: &[u8],
    ) -> Result<(), EncodeError> {
        let (width, height) = self.plane_dims(plane);
        let sample_bytes: usize = if self.request.depth > 8 { 2 } else { 1 };
        let expected_bytes = width as usize * sample_bytes;
        let expected_y = *self.plane_next_mut(plane);
        if y != expected_y || y >= height || row.len() != expected_bytes {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs native YUV frame received a plane row out of order or of the wrong length",
            ));
        }
        if self.request.depth > 8 {
            let max = (1_u32 << self.request.depth) - 1;
            for &pair in row.as_chunks::<2>().0 {
                let sample = u16::from_ne_bytes(pair);
                if u32::from(sample) > max {
                    return Err(EncodeError::new(
                        ErrorKind::Failed,
                        "libavif-rs native YUV frame received a sample above the image depth",
                    ));
                }
            }
        }
        // SAFETY: `self.image.0` is an exclusively owned `avifImage` whose
        // planes were allocated by `avifImageAllocatePlanes` for `width` x
        // `height` at `self.request.depth`; we verify non-null pointer and
        // row stride before copying `expected_bytes` into row `y`.
        unsafe {
            let image = &*self.image.0;
            let (base, row_bytes) = if plane < 3 {
                (image.yuvPlanes[plane], image.yuvRowBytes[plane] as usize)
            } else {
                (image.alphaPlane, image.alphaRowBytes as usize)
            };
            if base.is_null() || row_bytes < expected_bytes {
                return Err(EncodeError::new(
                    ErrorKind::Failed,
                    "libavif-rs native YUV plane storage is uninitialized or too narrow",
                ));
            }
            let dst = base.add(y as usize * row_bytes);
            std::ptr::copy_nonoverlapping(row.as_ptr(), dst, expected_bytes);
        }
        *self.plane_next_mut(plane) = y + 1;
        Ok(())
    }

    fn write_plane_row_u16(
        &mut self,
        plane: usize,
        y: u32,
        row: &[u16],
    ) -> Result<(), EncodeError> {
        if self.request.depth <= 8 {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs native YUV frame at 8-bit expects byte rows, not u16 rows",
            ));
        }
        let (width, height) = self.plane_dims(plane);
        let expected_y = *self.plane_next_mut(plane);
        if y != expected_y || y >= height || row.len() != width as usize {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs native YUV frame received a plane row out of order or of the wrong length",
            ));
        }
        let max = (1_u32 << self.request.depth) - 1;
        if row.iter().any(|&sample| u32::from(sample) > max) {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs native YUV frame received a sample above the image depth",
            ));
        }
        let expected_bytes = width as usize * 2;
        // SAFETY: `self.image.0` is an exclusively owned `avifImage` whose
        // planes were allocated for `width` x `height` at `depth > 8` (`u16`
        // samples in host byte order); we verify non-null pointer and row
        // stride before copying `expected_bytes` from `row`.
        unsafe {
            let image = &*self.image.0;
            let (base, row_bytes) = if plane < 3 {
                (image.yuvPlanes[plane], image.yuvRowBytes[plane] as usize)
            } else {
                (image.alphaPlane, image.alphaRowBytes as usize)
            };
            if base.is_null() || row_bytes < expected_bytes {
                return Err(EncodeError::new(
                    ErrorKind::Failed,
                    "libavif-rs native YUV plane storage is uninitialized or too narrow",
                ));
            }
            let dst = base.add(y as usize * row_bytes);
            std::ptr::copy_nonoverlapping(row.as_ptr().cast::<u8>(), dst, expected_bytes);
        }
        *self.plane_next_mut(plane) = y + 1;
        Ok(())
    }

    /// Encode the populated native YUV(A) planes into an AVIF byte vector.
    ///
    /// # Errors
    /// Returns an error if any plane is incomplete or if encoding fails.
    pub fn finish(self) -> Result<Vec<u8>, EncodeError> {
        self.encode()?.into_bytes()
    }

    /// Encode the populated native YUV(A) planes and enforce `max_output_bytes`.
    ///
    /// # Errors
    /// Returns an error if any plane is incomplete, encoding fails, or the
    /// encoded output exceeds `max_output_bytes`.
    pub fn finish_with_limit(self, max_output_bytes: usize) -> Result<Vec<u8>, BoundedEncodeError> {
        let output = self.encode()?;
        if output.0.size > max_output_bytes {
            return Err(BoundedEncodeError::OutputLimitExceeded {
                needed: output.0.size,
                limit: max_output_bytes,
            });
        }
        output.into_bytes().map_err(BoundedEncodeError::from)
    }

    fn encode(self) -> Result<Output, EncodeError> {
        let (_, chroma_height) = self
            .request
            .chroma
            .chroma_dimensions(self.request.width, self.request.height);
        let alpha_complete = !self.request.has_alpha || self.a_next == self.request.height;
        if self.y_next != self.request.height
            || self.u_next != chroma_height
            || self.v_next != chroma_height
            || !alpha_complete
        {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs native YUV frame finished before every plane row was written",
            ));
        }
        encode_image_params(
            self.request.quality,
            self.request.alpha_quality,
            self.request.speed,
            self.request.threads,
            &self.image,
        )
    }
}

/// The active RGB(A) strip plus libavif's YUV(A) planes, which are alive
/// together while rows stream into the encoder.
fn frame_bytes(request: &Config, serial_conversion: bool) -> Option<usize> {
    let width = usize::try_from(request.width).ok()?;
    let planes = yuv_planes_bytes(
        request.width,
        request.height,
        request.chroma,
        request.depth,
        request.has_alpha,
    )?;
    let strip_height = usize::try_from(strip_rows(request, serial_conversion)).ok()?;
    let strip_bytes = width
        .checked_mul(strip_height)?
        .checked_mul(rgb_channels(request) * rgb_sample_bytes(request))?;
    strip_bytes.checked_add(planes)
}

fn failure(result: u32, during: &str) -> EncodeError {
    // SAFETY: `avifResultToString` returns a pointer to a static,
    // NUL-terminated string for every value, including unknown ones.
    let text = unsafe { CStr::from_ptr(image_api::avifResultToString(result)) }
        .to_string_lossy()
        .into_owned();
    let kind = match result {
        AVIF_RESULT_OUT_OF_MEMORY => ErrorKind::ResourceExhausted,
        AVIF_RESULT_INVALID_ARGUMENT => ErrorKind::InvalidOptions,
        _ => ErrorKind::Failed,
    };
    EncodeError::new(kind, format!("libavif {during}: {text}"))
}

/// Owns an `avifImage` from `avifImageCreate`.
struct Image(*mut image_api::avifImage);
// SAFETY: `Image` uniquely owns its `avifImage` and its `avifAlloc`-allocated
// YUV/alpha planes; `avifImage` carries only plain metadata and heap pointers
// with no thread-affine state, and `View`s never outlive a synchronous
// conversion call.
unsafe impl Send for Image {}
impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: the pointer came from `avifImageCreate`, is not null
        // (checked at construction) and is destroyed exactly once, here.
        unsafe { image_api::avifImageDestroy(self.0) }
    }
}

fn attach_image_metadata(
    image: &Image,
    exif: Option<&[u8]>,
    xmp: Option<&[u8]>,
) -> Result<(), EncodeError> {
    if let Some(exif_bytes) = exif
        && !exif_bytes.is_empty()
    {
        // SAFETY: `image.0` is an exclusively owned valid `avifImage` (same
        // repr(C) struct across the `avif` and `exif` modules), and
        // `exif_bytes` is a valid readable slice for the duration of the call.
        // `avifImageSetMetadataExif` copies the bytes and updates `irot`/`imir`
        // (leaving them cleared when Orientation is absent or 1).
        let result = unsafe {
            exif_api::avifImageSetMetadataExif(
                image.0.cast(),
                exif_bytes.as_ptr(),
                exif_bytes.len(),
            )
        };
        if result != AVIF_RESULT_OK {
            return Err(failure(result, "set EXIF metadata"));
        }
    }
    if let Some(xmp_bytes) = xmp
        && !xmp_bytes.is_empty()
    {
        // SAFETY: `image.0` is an exclusively owned valid `avifImage`, and
        // `xmp_bytes` is a valid readable slice for the duration of the call.
        let result = unsafe {
            image_api::avifImageSetMetadataXMP(image.0, xmp_bytes.as_ptr(), xmp_bytes.len())
        };
        if result != AVIF_RESULT_OK {
            return Err(failure(result, "set XMP metadata"));
        }
    }
    Ok(())
}

fn allocate_planes(image: &Image, has_alpha: bool) -> Result<(), EncodeError> {
    let planes = if has_alpha {
        image_api::AVIF_PLANES_ALL
    } else {
        image_api::AVIF_PLANES_YUV
    };
    // SAFETY: `image.0` is a valid image with nonzero size and a supported
    // depth and format; the planes it allocates belong to `image` and are
    // freed by `Image`.
    let result = unsafe { image_api::avifImageAllocatePlanes(image.0, planes) };
    if result != AVIF_RESULT_OK {
        return Err(failure(result, "plane allocation"));
    }
    Ok(())
}

fn create_view(image: &Image, width: u32, y: u32, height: u32) -> Result<View, EncodeError> {
    // SAFETY: no arguments; a null result is handled below.
    let view = unsafe { image_api::avifImageCreateEmpty() };
    if view.is_null() {
        return Err(EncodeError::new(
            ErrorKind::ResourceExhausted,
            "libavif could not create a band view",
        ));
    }
    let view = View(view);
    let rect = image_api::avifCropRect {
        x: 0,
        y,
        width,
        height,
    };
    // SAFETY: `view.0` and `image.0` are distinct valid images; the rectangle
    // lies inside the image and starts on an even row, as 4:2:0 requires. The
    // view only points into `image`'s pre-allocated planes, which outlive it.
    let result = unsafe { image_api::avifImageSetViewRect(view.0, image.0, &raw const rect) };
    if result != AVIF_RESULT_OK {
        return Err(failure(result, "band view"));
    }
    Ok(view)
}

/// Owns an `avifEncoder` from `avifEncoderCreate`.
struct Encoder(*mut write::avifEncoder);
impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: as for `Image`: non-null, from `avifEncoderCreate`,
        // destroyed once.
        unsafe { write::avifEncoderDestroy(self.0) }
    }
}

/// Owns the output buffer libavif allocates in `avifEncoderWrite`.
struct Output(write::avifRWData);
impl Output {
    fn into_bytes(self) -> Result<Vec<u8>, EncodeError> {
        // SAFETY: encode_image returns this buffer only after libavif
        // initializes its bytes, with a non-null data pointer and valid size.
        let source = unsafe { std::slice::from_raw_parts(self.0.data, self.0.size) };
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(source.len()).map_err(|_| {
            EncodeError::new(
                ErrorKind::ResourceExhausted,
                "cannot allocate the encoded AVIF output",
            )
        })?;
        bytes.extend_from_slice(source);
        Ok(bytes)
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: the struct is zero-initialized (null data, size 0) or
        // filled by `avifEncoderWrite`; `avifRWDataFree` accepts both and
        // resets it. `rawdata::avifRWData` and `write::avifRWData` are the
        // same C struct, generated once per translation unit.
        unsafe { rawdata::avifRWDataFree((&raw mut self.0).cast()) }
    }
}

/// Row bands for the RGB-to-YUV conversion: one per encoder thread, at most
/// `MAX_BANDS`, each at least `MIN_BAND_ROWS` rows and at least
/// `MIN_PIXELS_PER_BAND` pixels. One thread (or a small/narrow strip) keeps
/// the serial conversion path without spawning worker threads.
fn conversion_bands(width: u32, height: u32, threads: usize) -> usize {
    let by_rows = usize::try_from(height / MIN_BAND_ROWS).unwrap_or(1);
    let pixels = u64::from(width).saturating_mul(u64::from(height));
    let by_pixels = usize::try_from(pixels / MIN_PIXELS_PER_BAND).unwrap_or(usize::MAX);
    threads.min(MAX_BANDS).min(by_rows).min(by_pixels).max(1)
}

/// The first row and row count of each band when `height` rows are split
/// into at most `bands` bands. Every band but the last has an even height,
/// so every band starts on an even row: a 4:2:0 view must start on a chroma
/// row, and each 2x2 chroma average then reads the same two rows as in the
/// whole image.
fn band_rows(height: u32, bands: usize) -> Vec<(u32, u32)> {
    let bands = u32::try_from(bands.max(1)).unwrap_or(1);
    let step = height.div_ceil(bands).next_multiple_of(2).max(2);
    let mut rows = Vec::new();
    let mut y = 0;
    while y < height {
        let count = step.min(height - y);
        rows.push((y, count));
        y += count;
    }
    rows
}

/// A view of one row band of an image's planes, from
/// `avifImageSetViewRect`. It points into the parent's planes and never
/// frees them.
struct View(*mut image_api::avifImage);
// SAFETY: a `View` is an `avifImage` struct used by one band thread only.
// Its plane pointers address rows of the parent's planes that no other band
// touches (`band_rows` gives disjoint rows; 4:2:0 bands start on even rows,
// so their chroma rows are disjoint too). The built-in path of
// `avifImageRGBToYUV` keeps its state in locals and per-call allocations,
// not in globals.
unsafe impl Send for View {}
impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: `self.0` came from `avifImageCreateEmpty`, is not null and
        // is destroyed exactly once, here. `avifImageRGBToYUV` marks a view's
        // planes as owned when it "allocates" them (they are already set, so
        // it allocates nothing); clearing the pointers and flags first keeps
        // `avifImageDestroy` from freeing the parent's memory.
        unsafe {
            (*self.0).yuvPlanes = [std::ptr::null_mut(); 3];
            (*self.0).imageOwnsYUVPlanes = 0;
            (*self.0).alphaPlane = std::ptr::null_mut();
            (*self.0).imageOwnsAlphaPlane = 0;
            image_api::avifImageDestroy(self.0);
        }
    }
}

/// Create a scoped worker without panicking when the OS cannot create a thread.
fn spawn_band<'scope, 'env, F, T>(
    scope: &'scope std::thread::Scope<'scope, 'env>,
    worker: F,
) -> std::io::Result<std::thread::ScopedJoinHandle<'scope, T>>
where
    F: FnOnce() -> T + Send + 'scope,
    T: Send + 'scope,
{
    #[cfg(test)]
    if let Some(action) = FAIL_SPAWN_AFTER.with(|remaining| match remaining.get() {
        Some((0, action)) => Some(action),
        Some((n, action)) => {
            remaining.set(Some((n - 1, action)));
            None
        }
        None => None,
    }) {
        match action {
            SpawnFault::Error => {
                return Err(std::io::Error::other(
                    "injected scoped thread spawn failure",
                ));
            }
            SpawnFault::Panic => panic!("injected scoped thread spawn panic"),
        }
    }
    std::thread::Builder::new().spawn_scoped(scope, worker)
}

#[cfg(test)]
#[derive(Clone, Copy)]
enum SpawnFault {
    Error,
    Panic,
}

#[cfg(test)]
thread_local! {
    static FAIL_SPAWN_AFTER: std::cell::Cell<Option<(usize, SpawnFault)>> =
        const { std::cell::Cell::new(None) };
}

/// Keep opaque 8-bit 4:4:4 RGB conversion on libavif's built-in converter even
/// when `libyuv` is linked: previously `AVIF_RGB_FORMAT_RGBA` fell back to the
/// built-in converter because `libyuv` has no full-range RGBA 4:4:4 path,
/// whereas `AVIF_RGB_FORMAT_RGB` would pick `RAWToJ444` with different
/// rounding.
fn should_avoid_libyuv(request: &Config) -> bool {
    request.sample_depth == 8 && request.chroma == Chroma::Yuv444 && !request.has_alpha
}

/// Configure an `avifRGBImage` header for one RGB (opaque) or RGBA (alpha) band.
///
/// # Safety
/// `target` must be a valid `avifImage` pointer.
unsafe fn configure_rgb_image(
    target: *mut image_api::avifImage,
    request: &Config,
    pixels: *mut u8,
    row_bytes: u32,
) -> reformat::avifRGBImage {
    // SAFETY: an all-zero `avifRGBImage` is a valid value of the C struct
    // (integers and a null pointer); it is fully initialized just below.
    let mut rgb: reformat::avifRGBImage = unsafe { std::mem::zeroed() };
    // SAFETY: `rgb` is a valid, writable `avifRGBImage` and `target` a valid
    // image. The `avif` and `reformat` modules translate the same C struct,
    // so the pointer casts keep its layout.
    unsafe { image_api::avifRGBImageSetDefaults((&raw mut rgb).cast(), target.cast()) };
    rgb.format = if request.has_alpha {
        AVIF_RGB_FORMAT_RGBA
    } else {
        AVIF_RGB_FORMAT_RGB
    };
    rgb.depth = u32::from(request.sample_depth);
    rgb.ignoreAlpha = i32::from(!request.has_alpha);
    rgb.alphaPremultiplied = 0;
    rgb.avoidLibYUV = i32::from(should_avoid_libyuv(request));
    rgb.pixels = pixels;
    rgb.rowBytes = row_bytes;
    rgb
}

/// Convert one band of RGB (opaque) or RGBA (alpha) rows into `target`'s planes.
///
/// Uses `ferrisma-kernels`'s bit-identical SIMD `rgb_*_to_yuv_*` kernels for
/// standard `AVIF_REFORMAT_MODE_YUV_COEFFICIENTS` matrices (#626), falling back
/// to `reformat::avifImageRGBToYUV` for special matrices (`Identity`, `YCgCo`).
fn convert_band(
    target: *mut image_api::avifImage,
    request: &Config,
    mut band: BandSamples<'_>,
    row_bytes: u32,
) -> Result<(), EncodeError> {
    if let Some(result) = convert_band_simd(target, request, &band) {
        return result;
    }
    let pixels = match (request.sample_depth > 8, &mut band) {
        (false, BandSamples::U8(slice)) => slice.as_mut_ptr(),
        (true, BandSamples::U16(slice)) => slice.as_mut_ptr().cast::<u8>(),
        _ => {
            return Err(EncodeError::new(
                ErrorKind::Failed,
                "libavif-rs backend sample storage does not match sample depth",
            ));
        }
    };
    // SAFETY: `target` is a valid live `avifImage` owned by the caller.
    let rgb = unsafe { configure_rgb_image(target, request, pixels, row_bytes) };
    // SAFETY: `rgb.pixels` points to `rowBytes * height` initialized bytes
    // of `band` (the target's rows), which outlives the call and is not
    // otherwise accessed during it; libavif only reads the RGB image here.
    // When `sample_depth > 8`, `band` is `BandSamples::U16` (2-byte aligned)
    // and `rowBytes` is a multiple of 6 (opaque RGB) or 8 (RGBA), so every
    // row and sample address is 2-byte aligned for libavif's `*const u16`
    // reads. `image`'s planes are already allocated and are written in place.
    let result = unsafe { reformat::avifImageRGBToYUV(target.cast(), &raw const rgb) };
    if result == AVIF_RESULT_OK {
        Ok(())
    } else {
        Err(failure(result, "RGB to YUV conversion"))
    }
}

/// Extract a mutable `MaybeUninit<u8>` plane slice spanning `rows` rows of at
/// least `width` bytes from a pre-allocated (uninitialized `malloc`-backed)
/// libavif plane pointer and byte stride.
///
/// # Safety
/// `ptr` must point to at least `(rows - 1) * row_bytes + width` writable
/// bytes exclusively owned by the current band for the duration of `'a`.
unsafe fn plane_slice_u8_mut<'a>(
    ptr: *mut u8,
    row_bytes: u32,
    width: usize,
    rows: usize,
) -> Option<(&'a mut [MaybeUninit<u8>], usize)> {
    let stride = usize::try_from(row_bytes).ok()?;
    if ptr.is_null() || rows == 0 || width == 0 || stride < width {
        return None;
    }
    let len = (rows - 1).checked_mul(stride)?.checked_add(width)?;
    if isize::try_from(len).is_err() {
        return None;
    }
    // SAFETY: caller guarantees exclusive access to `len` writable bytes at
    // `ptr`; `MaybeUninit<u8>` imposes no initialization requirement on the
    // freshly `malloc`-allocated libavif plane or its row-stride padding.
    Some((
        unsafe { std::slice::from_raw_parts_mut(ptr.cast::<MaybeUninit<u8>>(), len) },
        stride,
    ))
}

/// Extract a mutable `MaybeUninit<u16>` plane slice spanning `rows` rows of at
/// least `width` samples from a pre-allocated (uninitialized `malloc`-backed)
/// libavif 16-bit plane pointer and byte stride.
///
/// # Safety
/// `ptr` must point to at least `((rows - 1) * (row_bytes / 2) + width) * 2`
/// writable bytes exclusively owned by the current band for the duration of `'a`.
unsafe fn plane_slice_u16_mut<'a>(
    ptr: *mut u8,
    row_bytes: u32,
    width: usize,
    rows: usize,
) -> Option<(&'a mut [MaybeUninit<u16>], usize)> {
    let row_bytes = usize::try_from(row_bytes).ok()?;
    if ptr.is_null()
        || rows == 0
        || width == 0
        || row_bytes % 2 != 0
        || !(ptr as usize).is_multiple_of(align_of::<u16>())
    {
        return None;
    }
    let stride = row_bytes / 2;
    if stride < width {
        return None;
    }
    let len = (rows - 1).checked_mul(stride)?.checked_add(width)?;
    if isize::try_from(len.checked_mul(2)?).is_err() {
        return None;
    }
    // SAFETY: `ptr` is non-null and 2-byte aligned, caller guarantees exclusive
    // access to `len * 2` writable bytes at `ptr`, and `MaybeUninit<u16>`
    // imposes no initialization requirement on the freshly `malloc`-allocated
    // libavif plane or its row-stride padding.
    Some((
        unsafe { std::slice::from_raw_parts_mut(ptr.cast::<MaybeUninit<u16>>(), len) },
        stride,
    ))
}

/// Bit-identical SIMD RGB(A)->YUV band conversion via `ferrisma-kernels` (#626).
/// Returns `None` to fall back to `avifImageRGBToYUV` for special matrices
/// (`Identity`, `YCgCo`) or unexpected plane layouts.
fn convert_band_simd(
    target: *mut image_api::avifImage,
    request: &Config,
    band: &BandSamples<'_>,
) -> Option<Result<(), EncodeError>> {
    const AVIF_MATRIX_IDENTITY: u16 = 0;
    const AVIF_MATRIX_YCGCO: u16 = 8;
    const AVIF_MATRIX_YCGCO_RE: u16 = 16;
    const AVIF_MATRIX_YCGCO_RO: u16 = 17;

    // SAFETY: `target` is a valid, exclusively owned `avifImage` or band `View`
    // with pre-allocated YUV (and optional alpha) planes for this band.
    let (width, height, matrix, alpha_premul, y_ptr, u_ptr, v_ptr, a_ptr, y_rb, u_rb, v_rb, a_rb) = unsafe {
        let img = &*target;
        (
            usize::try_from(img.width).ok()?,
            usize::try_from(img.height).ok()?,
            img.matrixCoefficients,
            img.alphaPremultiplied,
            img.yuvPlanes[0],
            img.yuvPlanes[1],
            img.yuvPlanes[2],
            img.alphaPlane,
            img.yuvRowBytes[0],
            img.yuvRowBytes[1],
            img.yuvRowBytes[2],
            img.alphaRowBytes,
        )
    };
    if alpha_premul != 0
        || matches!(
            matrix,
            AVIF_MATRIX_IDENTITY | AVIF_MATRIX_YCGCO | AVIF_MATRIX_YCGCO_RE | AVIF_MATRIX_YCGCO_RO
        )
        || width == 0
        || height == 0
    {
        return None;
    }

    // SAFETY: all-zero `avifYUVColorSpaceInfo` is valid and populated below by
    // `avifGetYUVColorSpaceInfo`.
    let mut yuv_info: reformat::avifYUVColorSpaceInfo = unsafe { std::mem::zeroed() };
    // SAFETY: `target` is a valid `avifImage` and `yuv_info` is writable.
    let ok = unsafe { reformat::avifGetYUVColorSpaceInfo(target.cast(), &raw mut yuv_info) };
    if ok == 0 {
        return None;
    }

    let chroma = match request.chroma {
        Chroma::Yuv444 => YuvChroma::Yuv444,
        Chroma::Yuv422 => YuvChroma::Yuv422,
        Chroma::Yuv420 => YuvChroma::Yuv420,
    };
    let (cw, ch_h) = request
        .chroma
        .chroma_dimensions(u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    let (cw, ch_h) = (usize::try_from(cw).ok()?, usize::try_from(ch_h).ok()?);
    let channels = u8::try_from(rgb_channels(request)).ok()?;
    let src_stride = width.checked_mul(usize::from(channels))?;
    let yuv_max = u16::try_from(yuv_info.maxChannel).ok()?;
    let rgb_max = ((1_u32 << request.sample_depth) - 1) as f32;
    let params = RgbToYuvParams {
        kr: yuv_info.kr,
        kg: yuv_info.kg,
        kb: yuv_info.kb,
        rgb_max,
        range_y: yuv_info.rangeY,
        bias_y: yuv_info.biasY,
        range_uv: yuv_info.rangeUV,
        bias_uv: yuv_info.biasUV,
        yuv_max,
        chroma,
        channels,
    };

    let kernels = Kernels::best();
    let map_err = |err: ferrisma_kernels::KernelError| {
        EncodeError::new(
            ErrorKind::Failed,
            format!("RGB to YUV kernel failed: {err}"),
        )
    };

    match (request.depth > 8, band) {
        (false, BandSamples::U8(src)) => {
            // SAFETY: `y_ptr`, `u_ptr`, `v_ptr` are distinct pre-allocated planes of `target`
            // exclusively owned by this band.
            let (y, y_stride) = unsafe { plane_slice_u8_mut(y_ptr, y_rb, width, height)? };
            // SAFETY: as above.
            let (u, u_stride) = unsafe { plane_slice_u8_mut(u_ptr, u_rb, cw, ch_h)? };
            // SAFETY: as above.
            let (v, v_stride) = unsafe { plane_slice_u8_mut(v_ptr, v_rb, cw, ch_h)? };
            let res = kernels.rgb_u8_to_yuv_u8(
                &params,
                RgbPlane {
                    data: src,
                    stride: src_stride,
                    width,
                    height,
                },
                YuvPlanesMut {
                    y,
                    y_stride,
                    u,
                    u_stride,
                    v,
                    v_stride,
                },
            );
            if let Err(err) = res {
                return Some(Err(map_err(err)));
            }
            if request.has_alpha {
                // SAFETY: `a_ptr` is `target`'s pre-allocated alpha plane for this band.
                let (alpha, a_stride) = unsafe { plane_slice_u8_mut(a_ptr, a_rb, width, height)? };
                for row in 0..height {
                    let s = &src[row * src_stride..row * src_stride + width * 4];
                    let d = &mut alpha[row * a_stride..row * a_stride + width];
                    for (out, px) in d.iter_mut().zip(s.as_chunks::<4>().0) {
                        out.write(px[3]);
                    }
                }
            }
            Some(Ok(()))
        }
        (true, BandSamples::U8(src)) => {
            // SAFETY: `y_ptr`, `u_ptr`, `v_ptr` are distinct 16-bit planes of `target` for this band.
            let (y, y_stride) = unsafe { plane_slice_u16_mut(y_ptr, y_rb, width, height)? };
            // SAFETY: as above.
            let (u, u_stride) = unsafe { plane_slice_u16_mut(u_ptr, u_rb, cw, ch_h)? };
            // SAFETY: as above.
            let (v, v_stride) = unsafe { plane_slice_u16_mut(v_ptr, v_rb, cw, ch_h)? };
            let res = kernels.rgb_u8_to_yuv_u16(
                &params,
                RgbPlane {
                    data: src,
                    stride: src_stride,
                    width,
                    height,
                },
                YuvPlanesMut {
                    y,
                    y_stride,
                    u,
                    u_stride,
                    v,
                    v_stride,
                },
            );
            if let Err(err) = res {
                return Some(Err(map_err(err)));
            }
            if request.has_alpha {
                // SAFETY: `a_ptr` is `target`'s pre-allocated 16-bit alpha plane for this band.
                let (alpha, a_stride) = unsafe { plane_slice_u16_mut(a_ptr, a_rb, width, height)? };
                let dst_max = i32::from(yuv_max);
                let dst_max_f = f32::from(yuv_max);
                let mut lut = [0_u16; 256];
                for (i, slot) in lut.iter_mut().enumerate() {
                    let alpha_f = (i as f32) / 255.0_f32;
                    let scaled = (0.5_f32 + alpha_f * dst_max_f) as i32;
                    *slot = scaled.clamp(0, dst_max) as u16;
                }
                for row in 0..height {
                    let s = &src[row * src_stride..row * src_stride + width * 4];
                    let d = &mut alpha[row * a_stride..row * a_stride + width];
                    for (out, px) in d.iter_mut().zip(s.as_chunks::<4>().0) {
                        out.write(lut[usize::from(px[3])]);
                    }
                }
            }
            Some(Ok(()))
        }
        (true, BandSamples::U16(src)) => {
            // SAFETY: `y_ptr`, `u_ptr`, `v_ptr` are distinct 16-bit planes of `target` for this band.
            let (y, y_stride) = unsafe { plane_slice_u16_mut(y_ptr, y_rb, width, height)? };
            // SAFETY: as above.
            let (u, u_stride) = unsafe { plane_slice_u16_mut(u_ptr, u_rb, cw, ch_h)? };
            // SAFETY: as above.
            let (v, v_stride) = unsafe { plane_slice_u16_mut(v_ptr, v_rb, cw, ch_h)? };
            let res = kernels.rgb_u16_to_yuv_u16(
                &params,
                RgbPlane {
                    data: src,
                    stride: src_stride,
                    width,
                    height,
                },
                YuvPlanesMut {
                    y,
                    y_stride,
                    u,
                    u_stride,
                    v,
                    v_stride,
                },
            );
            if let Err(err) = res {
                return Some(Err(map_err(err)));
            }
            if request.has_alpha {
                // SAFETY: `a_ptr` is `target`'s pre-allocated 16-bit alpha plane for this band.
                let (alpha, a_stride) = unsafe { plane_slice_u16_mut(a_ptr, a_rb, width, height)? };
                for row in 0..height {
                    let s = &src[row * src_stride..row * src_stride + width * 4];
                    let d = &mut alpha[row * a_stride..row * a_stride + width];
                    for (out, px) in d.iter_mut().zip(s.as_chunks::<4>().0) {
                        out.write(px[3]);
                    }
                }
            }
            Some(Ok(()))
        }
        _ => None,
    }
}

/// Convert `count` RGB(A) rows starting at even image row `y_offset` into
/// `image`'s pre-allocated planes in up to `bands` row bands: band 0 runs on
/// the calling thread and bands `1..` run on fallibly spawned scoped threads.
/// libavif's built-in conversion works per pixel for 4:4:4 and per 2x2 block
/// for 4:2:0, so the samples are identical for every strip height and band
/// count (`tests::conversion_bands_do_not_change_samples` and
/// `tests::streaming_and_rgb_format_match_full_frame_rgba`).
fn rgb_to_yuv_range(
    image: &Image,
    request: &Config,
    rgba: BandSamples<'_>,
    y_offset: u32,
    count: u32,
    row_bytes: u32,
    bands: usize,
) -> Result<(), EncodeError> {
    let rows = band_rows(count, bands);
    if rows.len() == 1 {
        if y_offset == 0 && count == request.height {
            return convert_band(image.0, request, rgba, row_bytes);
        }
        let view = create_view(image, request.width, y_offset, count)?;
        return convert_band(view.0, request, rgba, row_bytes);
    }
    let row_samples = request.width as usize * rgb_channels(request);
    let mut jobs = Vec::with_capacity(rows.len());
    let mut rest = rgba;
    for &(local_y, band_count) in &rows {
        let (band, tail) = rest.split_at_mut(row_samples * band_count as usize);
        rest = tail;
        let view = create_view(image, request.width, y_offset + local_y, band_count)?;
        jobs.push((view, band));
    }
    let mut jobs_iter = jobs.into_iter();
    let Some((first_view, first_band)) = jobs_iter.next() else {
        return Ok(());
    };
    let gate = (
        std::sync::Mutex::new(None::<bool>),
        std::sync::Condvar::new(),
    );
    struct GateGuard<'a>(&'a (std::sync::Mutex<Option<bool>>, std::sync::Condvar));
    impl GateGuard<'_> {
        fn release(self, proceed: bool) {
            let (lock, condvar) = self.0;
            let mut state = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *state = Some(proceed);
            condvar.notify_all();
        }
    }
    impl Drop for GateGuard<'_> {
        fn drop(&mut self) {
            let (lock, condvar) = self.0;
            let mut state = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.is_none() {
                *state = Some(false);
                condvar.notify_all();
            }
        }
    }
    std::thread::scope(|scope| {
        // Ensures already-spawned workers waiting on `gate` are cancelled and
        // woken even if the spawn loop unwinds before `release` runs.
        let gate_guard = GateGuard(&gate);
        let mut handles = Vec::with_capacity(rows.len() - 1);
        let mut spawn_error = None;
        for (view, band) in jobs_iter {
            let gate = &gate;
            match spawn_band(scope, move || {
                // Own the whole view, so it is destroyed on this thread
                // after the conversion or if startup is aborted.
                let view = view;
                let proceed = {
                    let (lock, condvar) = gate;
                    let mut state = lock
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    while state.is_none() {
                        state = condvar
                            .wait(state)
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                    }
                    state.unwrap_or(false)
                };
                if !proceed {
                    return Ok(());
                }
                convert_band(view.0, request, band, row_bytes)
            }) {
                Ok(handle) => handles.push(handle),
                Err(error) => {
                    spawn_error = Some(error);
                    break;
                }
            }
        }
        gate_guard.release(spawn_error.is_none());
        if let Some(error) = spawn_error {
            for handle in handles {
                let _ = handle.join();
            }
            drop(first_view);
            return Err(EncodeError::new(
                ErrorKind::ResourceExhausted,
                format!("libavif could not start an RGB to YUV conversion worker: {error}"),
            ));
        }
        let mut result = convert_band(first_view.0, request, first_band, row_bytes);
        drop(first_view);
        for handle in handles {
            let band_result = handle.join().unwrap_or_else(|_| {
                Err(EncodeError::new(
                    ErrorKind::Failed,
                    "libavif RGB to YUV band panicked",
                ))
            });
            if result.is_ok() {
                result = band_result;
            }
        }
        result
    })
}

/// A planeless sRGB image of the request's size, depth and format.
#[cfg_attr(not(test), allow(dead_code))]
fn new_image(request: &Config, format: u32) -> Result<Image, EncodeError> {
    new_image_with_color(request, format, ColorSignaling::SRGB, None)
}

/// A planeless image of the request's size, depth and format with the
/// output's CICP, full range, and optional `clli` metadata.
fn new_image_with_color(
    request: &Config,
    format: u32,
    color: ColorSignaling,
    clli: Option<ContentLightLevel>,
) -> Result<Image, EncodeError> {
    // SAFETY: plain arguments; a null result is handled below.
    let image = unsafe {
        image_api::avifImageCreate(
            request.width,
            request.height,
            u32::from(request.depth),
            format,
        )
    };
    if image.is_null() {
        return Err(EncodeError::new(
            ErrorKind::ResourceExhausted,
            "libavif could not create the image",
        ));
    }
    let image = Image(image);
    // SAFETY: `image.0` is a valid, exclusively owned `avifImage`; these are
    // plain fields of it.
    unsafe {
        (*image.0).colorPrimaries = color.color_primaries;
        (*image.0).transferCharacteristics = color.transfer_characteristics;
        (*image.0).matrixCoefficients = color.matrix_coefficients;
        (*image.0).yuvRange = AVIF_RANGE_FULL;
        if let Some(clli) = clli
            && (clli.max_cll != 0 || clli.max_pall != 0)
        {
            (*image.0).clli.maxCLL = clli.max_cll;
            (*image.0).clli.maxPALL = clli.max_pall;
        }
    }
    Ok(image)
}

/// A planeless image of the native YUV request's size, depth, format, CICP,
/// sample range, chroma sample position, and optional `clli` metadata.
fn new_yuv_image(
    request: &YuvConfig,
    clli: Option<ContentLightLevel>,
) -> Result<Image, EncodeError> {
    let chroma_position = avif_chroma_sample_position(request.chroma_sample_position)?;
    // SAFETY: plain arguments; a null result is handled below.
    let image = unsafe {
        image_api::avifImageCreate(
            request.width,
            request.height,
            u32::from(request.depth),
            request.chroma.avif_pixel_format(),
        )
    };
    if image.is_null() {
        return Err(EncodeError::new(
            ErrorKind::ResourceExhausted,
            "libavif could not create the image",
        ));
    }
    let image = Image(image);
    // SAFETY: `image.0` is a valid, exclusively owned `avifImage`; these are
    // plain fields of it.
    unsafe {
        (*image.0).colorPrimaries = request.color_primaries;
        (*image.0).transferCharacteristics = request.transfer_characteristics;
        (*image.0).matrixCoefficients = request.matrix_coefficients;
        (*image.0).yuvRange = avif_range(request.range);
        (*image.0).yuvChromaSamplePosition = chroma_position;
        (*image.0).alphaPremultiplied = 0;
        if let Some(clli) = clli
            && (clli.max_cll != 0 || clli.max_pall != 0)
        {
            (*image.0).clli.maxCLL = clli.max_cll;
            (*image.0).clli.maxPALL = clli.max_pall;
        }
    }
    Ok(image)
}

fn encode_image(request: &Config, image: &Image) -> Result<Output, EncodeError> {
    encode_image_params(
        request.quality,
        request.alpha_quality,
        request.speed,
        request.threads,
        image,
    )
}

fn encode_image_params(
    quality: u8,
    alpha_quality: u8,
    speed: u8,
    threads: usize,
    image: &Image,
) -> Result<Output, EncodeError> {
    // SAFETY: no arguments; a null result is handled below.
    let encoder = unsafe { write::avifEncoderCreate() };
    if encoder.is_null() {
        return Err(EncodeError::new(
            ErrorKind::ResourceExhausted,
            "libavif could not create the encoder",
        ));
    }
    let encoder = Encoder(encoder);
    let threads = threads.clamp(1, MAX_THREADS);
    // SAFETY: `encoder.0` is a valid, exclusively owned `avifEncoder`; these
    // are plain fields of it.
    unsafe {
        // Select the reference encoder explicitly even if Cargo feature
        // unification enables additional libavif codecs.
        (*encoder.0).codecChoice = write::AVIF_CODEC_CHOICE_AOM;
        (*encoder.0).quality = i32::from(quality);
        (*encoder.0).qualityAlpha = i32::from(alpha_quality);
        (*encoder.0).speed = i32::from(speed);
        (*encoder.0).maxThreads = i32::try_from(threads).unwrap_or(1);
        (*encoder.0).autoTiling = i32::from(threads != 1);
    }
    // SAFETY: an all-zero `avifRWData` is the empty buffer libavif expects.
    let mut output = Output(unsafe { std::mem::zeroed() });
    // SAFETY: `encoder.0` and `image.0` are valid; the `avif` and `write`
    // modules translate the same `avifImage` struct. libavif writes a newly
    // allocated buffer into `output`, which `Output` frees.
    let result = unsafe { write::avifEncoderWrite(encoder.0, image.0.cast(), &raw mut output.0) };
    if result != AVIF_RESULT_OK {
        return Err(failure(result, "encoding"));
    }
    if output.0.data.is_null() || output.0.size > isize::MAX as usize {
        return Err(EncodeError::new(
            ErrorKind::Failed,
            "libavif returned an invalid output buffer",
        ));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finish_applies_the_output_limit_to_the_codec_buffer() {
        let config = Config {
            width: 8,
            height: 8,
            has_alpha: false,
            quality: 60,
            alpha_quality: 60,
            speed: 10,
            threads: 1,
            chroma: Chroma::Yuv444,
            depth: 8,
            sample_depth: 8,
        };
        let encode = |limit| {
            let mut frame = Frame::new(config).unwrap();
            let row = [9, 18, 27, 255].repeat(config.width as usize);
            for y in 0..config.height {
                frame.write_row(y, &row).unwrap();
            }
            frame.finish_with_limit(limit)
        };
        let full = encode(usize::MAX).unwrap();
        assert_eq!(encode(full.len()).unwrap(), full);
        assert!(matches!(
            encode(full.len() - 1).unwrap_err(),
            BoundedEncodeError::OutputLimitExceeded { needed, limit }
                if needed == full.len() && limit == needed - 1
        ));
    }

    /// Every plane's sample bytes, row by row without padding.
    fn planes(image: &Image, request: &Config) -> Vec<Vec<u8>> {
        let sample = if request.depth > 8 { 2 } else { 1 };
        let (chroma_width, chroma_height) = request
            .chroma
            .chroma_dimensions(request.width, request.height);
        // SAFETY: `image.0` is a valid image whose planes `rgb_to_yuv`
        // allocated with these dimensions; the reads stay inside them.
        unsafe {
            let image = &*image.0;
            let mut planes: Vec<(*mut u8, u32, u32, u32)> = (0..3)
                .map(|plane| {
                    let (width, height) = if plane == 0 {
                        (request.width, request.height)
                    } else {
                        (chroma_width, chroma_height)
                    };
                    (
                        image.yuvPlanes[plane],
                        image.yuvRowBytes[plane],
                        width,
                        height,
                    )
                })
                .collect();
            if request.has_alpha {
                planes.push((
                    image.alphaPlane,
                    image.alphaRowBytes,
                    request.width,
                    request.height,
                ));
            } else {
                assert!(image.alphaPlane.is_null());
            }
            planes
                .into_iter()
                .map(|(base, row_bytes, width, height)| {
                    assert!(!base.is_null());
                    (0..height as usize)
                        .flat_map(|y| {
                            std::slice::from_raw_parts(
                                base.add(y * row_bytes as usize),
                                width as usize * sample,
                            )
                            .to_vec()
                        })
                        .collect()
                })
                .collect()
        }
    }

    /// Reference full-frame RGBA conversion (`AVIF_RGB_FORMAT_RGBA`), matching
    /// the pre-streaming baseline (`main` at `503007eb`).
    fn full_frame_rgba_image(request: &Config, rgba: &FrameSamples) -> Image {
        let format = request.chroma.avif_pixel_format();
        let image = new_image(request, format).unwrap();
        let mut copy = match rgba {
            FrameSamples::U8(buf) => FrameSamples::U8(buf.clone()),
            FrameSamples::U16(buf) => FrameSamples::U16(buf.clone()),
        };
        let pixels = match &mut copy {
            FrameSamples::U8(buf) => buf.as_mut_ptr(),
            FrameSamples::U16(buf) => buf.as_mut_ptr().cast::<u8>(),
        };
        // SAFETY: zero-initialized `avifRGBImage` filled immediately below.
        let mut rgb: reformat::avifRGBImage = unsafe { std::mem::zeroed() };
        // SAFETY: `rgb` and `image.0` are valid; pointer casts keep C layout.
        unsafe { image_api::avifRGBImageSetDefaults((&raw mut rgb).cast(), image.0.cast()) };
        rgb.format = AVIF_RGB_FORMAT_RGBA;
        rgb.depth = u32::from(request.sample_depth);
        rgb.ignoreAlpha = i32::from(!request.has_alpha);
        rgb.alphaPremultiplied = 0;
        rgb.pixels = pixels;
        rgb.rowBytes = request.width * 4 * u32::try_from(rgb_sample_bytes(request)).unwrap();
        // SAFETY: `rgb.pixels` holds the complete RGBA frame for `image`.
        let result = unsafe { reformat::avifImageRGBToYUV(image.0.cast(), &raw const rgb) };
        assert_eq!(result, AVIF_RESULT_OK);
        image
    }

    #[test]
    fn conversion_bands_do_not_change_samples() {
        // Odd and even sizes, so that 4:2:0 has a partial last chroma row
        // and column; a pseudo-random frame with varying alpha.
        for (width, height) in [(67_u32, 131_u32), (130, 256), (33, 7)] {
            let mut state = 0x2545_f491_u32;
            let rgba: Vec<u8> = (0..width * height * 4)
                .map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (state >> 24) as u8
                })
                .collect();
            for chroma in [Chroma::Yuv444, Chroma::Yuv420] {
                for (depth, sample_depth) in [(8, 8), (10, 8), (10, 10), (12, 12)] {
                    for has_alpha in [false, true] {
                        let request = Config {
                            width,
                            height,
                            has_alpha,
                            quality: 75,
                            alpha_quality: 75,
                            speed: 6,
                            threads: 1,
                            chroma,
                            depth,
                            sample_depth,
                        };
                        let format = chroma.avif_pixel_format();
                        // Deep rows: native u16 samples masked to the depth.
                        let full_rgba: FrameSamples = if sample_depth > 8 {
                            FrameSamples::U16(
                                rgba.chunks(2)
                                    .cycle()
                                    .take(rgba.len())
                                    .map(|pair| {
                                        u16::from_ne_bytes([pair[0], pair[1 % pair.len()]])
                                            & ((1 << sample_depth) - 1)
                                    })
                                    .collect(),
                            )
                        } else {
                            FrameSamples::U8(rgba.clone())
                        };
                        // Packed strip storage: 3 channels for opaque, 4 for alpha.
                        let packed: FrameSamples = match &full_rgba {
                            FrameSamples::U8(buf) if !has_alpha => FrameSamples::U8(
                                buf.as_chunks::<4>()
                                    .0
                                    .iter()
                                    .flat_map(|p| [p[0], p[1], p[2]])
                                    .collect(),
                            ),
                            FrameSamples::U16(buf) if !has_alpha => FrameSamples::U16(
                                buf.as_chunks::<4>()
                                    .0
                                    .iter()
                                    .flat_map(|p| [p[0], p[1], p[2]])
                                    .collect(),
                            ),
                            FrameSamples::U8(buf) => FrameSamples::U8(buf.clone()),
                            FrameSamples::U16(buf) => FrameSamples::U16(buf.clone()),
                        };
                        let reference =
                            planes(&full_frame_rgba_image(&request, &full_rgba), &request);
                        let row_bytes = rgb_row_bytes(&request).unwrap();
                        let convert = |bands| {
                            let image = new_image(&request, format).unwrap();
                            allocate_planes(&image, has_alpha).unwrap();
                            let mut frame = match &packed {
                                FrameSamples::U8(buf) => FrameSamples::U8(buf.clone()),
                                FrameSamples::U16(buf) => FrameSamples::U16(buf.clone()),
                            };
                            rgb_to_yuv_range(
                                &image,
                                &request,
                                frame.as_band_mut(),
                                0,
                                height,
                                row_bytes,
                                bands,
                            )
                            .unwrap();
                            planes(&image, &request)
                        };
                        assert_eq!(
                            convert(1),
                            reference,
                            "{width}x{height} {chroma:?} {depth}-bit alpha {has_alpha} RGB vs RGBA"
                        );
                        for bands in [2, 3, 8] {
                            assert!(band_rows(height, bands).len() > 1);
                            assert_eq!(
                                convert(bands),
                                reference,
                                "{width}x{height} {chroma:?} {depth}-bit alpha {has_alpha} bands {bands}"
                            );
                        }
                        // Streaming row-by-row Frame (1, 2, 4, 8 threads) must
                        // produce bit-identical planes to full-frame RGBA.
                        for threads in [1, 2, 4, 8] {
                            let mut streamed = Frame::new(Config { threads, ..request }).unwrap();
                            match &full_rgba {
                                FrameSamples::U8(buf) => {
                                    for (y, row) in buf.chunks_exact(width as usize * 4).enumerate()
                                    {
                                        streamed.write_row(u32::try_from(y).unwrap(), row).unwrap();
                                    }
                                }
                                FrameSamples::U16(buf) => {
                                    for (y, row) in buf.chunks_exact(width as usize * 4).enumerate()
                                    {
                                        streamed
                                            .write_row_u16(u32::try_from(y).unwrap(), row)
                                            .unwrap();
                                    }
                                }
                            }
                            assert_eq!(
                                planes(&streamed.image, &request),
                                reference,
                                "{width}x{height} {chroma:?} {depth}-bit alpha {has_alpha} streamed threads={threads}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn streamed_encoded_avif_bytes_match_full_frame_rgba_baseline() {
        for (width, height) in [(1, 1), (33, 19), (67, 131)] {
            let mut state = 0x1234_5678_u32;
            let rgba: Vec<u8> = (0..width * height * 4)
                .map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (state >> 24) as u8
                })
                .collect();
            for chroma in [Chroma::Yuv444, Chroma::Yuv420] {
                for depth in [8_u8, 10, 12] {
                    for has_alpha in [false, true] {
                        for threads in [1, 4] {
                            let request = Config {
                                width,
                                height,
                                has_alpha,
                                quality: 65,
                                alpha_quality: 65,
                                speed: 9,
                                threads,
                                chroma,
                                depth,
                                sample_depth: depth,
                            };
                            let full_rgba = if depth > 8 {
                                FrameSamples::U16(
                                    rgba.chunks(2)
                                        .cycle()
                                        .take(rgba.len())
                                        .map(|pair| {
                                            u16::from_ne_bytes([pair[0], pair[1 % pair.len()]])
                                                & ((1 << depth) - 1)
                                        })
                                        .collect(),
                                )
                            } else {
                                FrameSamples::U8(rgba.clone())
                            };
                            let ref_image = full_frame_rgba_image(&request, &full_rgba);
                            let expected_bytes = encode_image(&request, &ref_image)
                                .unwrap()
                                .into_bytes()
                                .unwrap();
                            let mut frame = Frame::new(request).unwrap();
                            match &full_rgba {
                                FrameSamples::U8(buf) => {
                                    for (y, row) in buf.chunks_exact(width as usize * 4).enumerate()
                                    {
                                        frame.write_row(u32::try_from(y).unwrap(), row).unwrap();
                                    }
                                }
                                FrameSamples::U16(buf) => {
                                    for (y, row) in buf.chunks_exact(width as usize * 4).enumerate()
                                    {
                                        frame
                                            .write_row_u16(u32::try_from(y).unwrap(), row)
                                            .unwrap();
                                    }
                                }
                            }
                            let got_bytes = frame.finish().unwrap();
                            assert_eq!(
                                got_bytes, expected_bytes,
                                "{width}x{height} {chroma:?} {depth}-bit alpha={has_alpha} threads={threads}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// The budget charge: the active RGB (opaque) or RGBA (alpha) conversion
    /// strip at 1 or 2 bytes per sample plus the YUV(A) planes at the depth.
    #[test]
    fn frame_bytes_count_deep_rows_and_planes() {
        let config = |depth, sample_depth, chroma, has_alpha, threads| Config {
            width: 10,
            height: 6,
            has_alpha,
            quality: 60,
            alpha_quality: 60,
            speed: 6,
            threads,
            chroma,
            depth,
            sample_depth,
        };
        let px = 60;
        // Single-threaded strip is 2 rows: 10 * 2 * 3 (opaque) or * 4 (alpha).
        assert_eq!(
            required_frame_bytes(&config(8, 8, Chroma::Yuv444, false, 1)).unwrap(),
            10 * 2 * 3 + px * 3
        );
        assert_eq!(
            required_frame_bytes(&config(10, 8, Chroma::Yuv444, true, 1)).unwrap(),
            10 * 2 * 4 + px * 4 * 2
        );
        assert_eq!(
            required_frame_bytes(&config(12, 12, Chroma::Yuv420, true, 1)).unwrap(),
            10 * 2 * 4 * 2 + (px + 5 * 3 * 2 + px) * 2
        );
        // Tall multi-threaded image uses a bounded 64 * bands strip (<= 512 rows).
        let tall = Config {
            width: 6000,
            height: 4000,
            has_alpha: false,
            quality: 60,
            alpha_quality: 60,
            speed: 6,
            threads: 8,
            chroma: Chroma::Yuv420,
            depth: 10,
            sample_depth: 10,
        };
        assert_eq!(
            required_frame_bytes(&tall).unwrap(),
            6000 * 512 * 3 * 2 + (6000 * 4000 + 3000 * 2000 * 2) * 2
        );
        assert!(required_frame_bytes(&config(12, 10, Chroma::Yuv444, false, 1)).is_err());
        assert!(required_frame_bytes(&config(16, 16, Chroma::Yuv444, false, 1)).is_err());
        let mut frame = Frame::new(config(10, 10, Chroma::Yuv444, false, 1)).unwrap();
        assert!(
            frame.write_row(0, &[0; 40]).is_err(),
            "8-bit row into a deep frame"
        );
        assert!(
            frame.write_row_u16(0, &[1024; 40]).is_err(),
            "above 10 bits"
        );
        assert!(frame.write_row_u16(0, &[1023; 40]).is_ok());
    }

    /// The test pattern of `tests/fixtures/avif-deep/rows16.py`.
    fn deep_pattern(width: u32, height: u32, depth: u8, alpha: bool) -> Vec<Vec<u16>> {
        let m = (1_u32 << depth) - 1;
        (0..height)
            .map(|y| {
                (0..width)
                    .flat_map(|x| {
                        let hash = x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503);
                        let noise = (hash >> 13) & 0x3F;
                        let r = (x * m / (width - 1)) ^ noise;
                        let g = y * m / (height - 1);
                        let b = ((x + y) * 37) & m;
                        let a = if !alpha {
                            m
                        } else if x == 0 {
                            0
                        } else {
                            (x * 13 * (m / 255) + y * 5) % (m + 1)
                        };
                        [r, g, b, a].map(|v| u16::try_from(v).unwrap())
                    })
                    .collect()
            })
            .collect()
    }

    /// Deep rows give the C original's bytes (ADR-0041): every fixture in
    /// `tests/fixtures/avif-deep/` was written by `encode_deep.c` linked to
    /// the pinned C libavif 1.4.2 and the portable libaom reference, from
    /// the same samples and settings (README.md there). Never refreshed from
    /// this crate's output.
    #[test]
    fn deep_output_equals_the_c_original() {
        const DIR: &str = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/avif-deep/"
        );
        let (width, height) = (67, 45);
        for (name, depth, chroma, alpha, quality) in [
            ("d10-444-q60", 10, Chroma::Yuv444, false, 60),
            ("d10-420-alpha-q60", 10, Chroma::Yuv420, true, 60),
            ("d10-444-q100", 10, Chroma::Yuv444, false, 100),
            ("d12-444-alpha-q60", 12, Chroma::Yuv444, true, 60),
            ("d12-420-q60", 12, Chroma::Yuv420, false, 60),
        ] {
            let mut frame = Frame::new(Config {
                width,
                height,
                has_alpha: alpha,
                quality,
                alpha_quality: quality,
                speed: 6,
                threads: 1,
                chroma,
                depth,
                sample_depth: depth,
            })
            .unwrap();
            for (y, row) in deep_pattern(width, height, depth, alpha).iter().enumerate() {
                frame.write_row_u16(u32::try_from(y).unwrap(), row).unwrap();
            }
            let bytes = frame.finish().unwrap();
            let expected = std::fs::read(format!("{DIR}{name}.avif")).unwrap();
            assert!(
                bytes == expected,
                "{name}: {} bytes, the C original wrote {}",
                bytes.len(),
                expected.len()
            );
        }
    }

    #[test]
    fn bands_cover_the_rows_once_and_start_on_even_rows() {
        for height in [1, 2, 3, 63, 64, 127, 128, 129, 1067, 4000] {
            for bands in 1..=9 {
                let rows = band_rows(height, bands);
                assert!(rows.len() <= bands.max(1));
                let mut next = 0;
                for &(y, count) in &rows {
                    assert_eq!(y, next);
                    assert_eq!(y % 2, 0);
                    assert!(count > 0);
                    next += count;
                }
                assert_eq!(next, height);
            }
        }
        assert_eq!(conversion_bands(1600, 1067, 1), 1);
        assert_eq!(conversion_bands(1600, 1067, 20), 8);
        assert_eq!(conversion_bands(1600, 100, 20), 1);
        assert_eq!(conversion_bands(1600, 130, 20), 2);
        // Narrow strips stay single-banded even with many rows and threads.
        assert_eq!(conversion_bands(16, 512, 8), 1);
        assert_eq!(conversion_bands(16, 8192, 8), 2);
        assert_eq!(conversion_bands(512, 512, 8), 4);
        assert_eq!(conversion_bands(4000, 512, 8), 8);
    }

    struct FailSpawnGuard(Option<(usize, SpawnFault)>);
    impl Drop for FailSpawnGuard {
        fn drop(&mut self) {
            FAIL_SPAWN_AFTER.with(|limit| limit.set(self.0));
        }
    }

    fn fail_spawn_after(successful: usize) -> FailSpawnGuard {
        let previous =
            FAIL_SPAWN_AFTER.with(|limit| limit.replace(Some((successful, SpawnFault::Error))));
        FailSpawnGuard(previous)
    }

    fn panic_spawn_after(successful: usize) -> FailSpawnGuard {
        let previous =
            FAIL_SPAWN_AFTER.with(|limit| limit.replace(Some((successful, SpawnFault::Panic))));
        FailSpawnGuard(previous)
    }

    #[test]
    fn deep_frame_uses_aligned_u16_storage() {
        for (depth, has_alpha, expected_channels) in [(10, true, 4), (12, true, 4), (10, false, 3)]
        {
            let mut frame = Frame::new(Config {
                width: 9,
                height: 5,
                has_alpha,
                quality: 60,
                alpha_quality: 60,
                speed: 6,
                threads: 1,
                chroma: Chroma::Yuv444,
                depth,
                sample_depth: depth,
            })
            .unwrap();
            let row = vec![(1_u16 << depth) - 1; 9 * 4];
            // Row 0 buffers into the 2-row strip without flushing yet.
            frame.write_row_u16(0, &row).unwrap();
            match &frame.strip {
                FrameSamples::U16(samples) => {
                    assert_eq!(samples.len(), 9 * expected_channels);
                    assert_eq!(samples.capacity(), 9 * 2 * expected_channels);
                    assert_eq!(
                        samples.as_ptr().align_offset(std::mem::align_of::<u16>()),
                        0
                    );
                }
                FrameSamples::U8(_) => panic!("deep frame must store native u16 samples"),
            }
            for y in 1..5 {
                frame.write_row_u16(y, &row).unwrap();
            }
            assert_eq!(frame.buffered, 0);
        }
    }

    #[test]
    fn band_spawn_failure_returns_resource_exhausted_and_band_zero_runs_on_caller() {
        let (width, height) = (1024_u32, 260_u32);
        let request = Config {
            width,
            height,
            has_alpha: true,
            quality: 60,
            alpha_quality: 60,
            speed: 6,
            threads: 4,
            chroma: Chroma::Yuv420,
            depth: 10,
            sample_depth: 10,
        };
        let bands = conversion_bands(width, height, request.threads);
        let actual_bands = band_rows(height, bands).len();
        assert_eq!(actual_bands, 4);
        let samples: Vec<u16> = (0..(width * height * 4) as usize)
            .map(|i| (i as u16).wrapping_mul(13) & 1023)
            .collect();
        let row_bytes = rgb_row_bytes(&request).unwrap();

        let serial_image = new_image(&request, AVIF_PIXEL_FORMAT_YUV420).unwrap();
        allocate_planes(&serial_image, request.has_alpha).unwrap();
        let mut serial_frame = FrameSamples::U16(samples.clone());
        rgb_to_yuv_range(
            &serial_image,
            &request,
            serial_frame.as_band_mut(),
            0,
            height,
            row_bytes,
            1,
        )
        .unwrap();
        let expected_planes = planes(&serial_image, &request);

        // Failing on spawn 0, 1, or 2 (out of 3 worker spawns) returns
        // ResourceExhausted without panicking or leaking views.
        for successful_spawns in 0..(actual_bands - 1) {
            let _guard = fail_spawn_after(successful_spawns);
            let image = new_image(&request, AVIF_PIXEL_FORMAT_YUV420).unwrap();
            allocate_planes(&image, request.has_alpha).unwrap();
            let mut frame = FrameSamples::U16(samples.clone());
            let err = rgb_to_yuv_range(
                &image,
                &request,
                frame.as_band_mut(),
                0,
                height,
                row_bytes,
                bands,
            )
            .unwrap_err();
            let (kind, message) = err.into_parts();
            assert_eq!(
                kind,
                ErrorKind::ResourceExhausted,
                "spawn failure after {successful_spawns} workers must report ResourceExhausted: {message}"
            );
        }

        // Allowing exactly `actual_bands - 1` spawns succeeds because band 0
        // runs on the calling thread instead of spawning a dedicated worker.
        let _guard = fail_spawn_after(actual_bands - 1);
        let image = new_image(&request, AVIF_PIXEL_FORMAT_YUV420).unwrap();
        allocate_planes(&image, request.has_alpha).unwrap();
        let mut frame = FrameSamples::U16(samples.clone());
        rgb_to_yuv_range(
            &image,
            &request,
            frame.as_band_mut(),
            0,
            height,
            row_bytes,
            bands,
        )
        .unwrap();
        assert_eq!(planes(&image, &request), expected_planes);

        // If the spawn loop unwinds after at least one worker is waiting on the
        // startup gate, the drop guard cancels and wakes it so `thread::scope`
        // joins without deadlocking.
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = panic_spawn_after(1);
            let image = new_image(&request, AVIF_PIXEL_FORMAT_YUV420).unwrap();
            allocate_planes(&image, request.has_alpha).unwrap();
            let mut frame = FrameSamples::U16(samples);
            let _ = rgb_to_yuv_range(
                &image,
                &request,
                frame.as_band_mut(),
                0,
                height,
                row_bytes,
                bands,
            );
        }));
        assert!(panicked.is_err());
    }

    #[test]
    fn failed_strip_flush_poisons_frame_against_retry_and_finish() {
        let (width, height) = (1024_u32, 260_u32);
        for (depth, has_alpha) in [(8_u8, false), (10_u8, true)] {
            let request = Config {
                width,
                height,
                has_alpha,
                quality: 60,
                alpha_quality: 60,
                speed: 9,
                threads: 4,
                chroma: Chroma::Yuv420,
                depth,
                sample_depth: depth,
            };
            let mut frame = Frame::new(request).unwrap();
            assert_eq!(frame.strip_rows, 256);
            let row_u8 = vec![128_u8; width as usize * 4];
            let row_u16 = vec![512_u16; width as usize * 4];

            // Buffer rows 0..255 without flushing yet.
            for y in 0..255 {
                if depth > 8 {
                    frame.write_row_u16(y, &row_u16).unwrap();
                } else {
                    frame.write_row(y, &row_u8).unwrap();
                }
            }

            // Fail worker spawn on row 255, which triggers the 256-row strip flush.
            let flush_err = {
                let _guard = fail_spawn_after(0);
                if depth > 8 {
                    frame.write_row_u16(255, &row_u16).unwrap_err()
                } else {
                    frame.write_row(255, &row_u8).unwrap_err()
                }
            };
            assert_eq!(flush_err.into_parts().0, ErrorKind::ResourceExhausted);
            assert!(frame.poisoned);

            // Even after spawn failures are cleared, retrying row 255, advancing
            // to row 256, or calling finish() must fail without encoding
            // uninitialized plane rows.
            for retry_y in [255_u32, 256_u32] {
                let retry_err = if depth > 8 {
                    frame.write_row_u16(retry_y, &row_u16).unwrap_err()
                } else {
                    frame.write_row(retry_y, &row_u8).unwrap_err()
                };
                let (kind, msg) = retry_err.into_parts();
                assert_eq!(kind, ErrorKind::Failed, "depth={depth} retry_y={retry_y}");
                assert!(msg.contains("previous strip flush"), "{msg}");
            }
            let (kind, msg) = frame.finish().unwrap_err().into_parts();
            assert_eq!(kind, ErrorKind::Failed);
            assert!(msg.contains("previous strip flush"), "{msg}");
        }
    }

    #[test]
    fn opaque_8bit_444_rgb_avoids_libyuv_for_conversion_parity() {
        for (depth, chroma, has_alpha, expect_avoid) in [
            (8_u8, Chroma::Yuv444, false, true),
            (8_u8, Chroma::Yuv444, true, false),
            (10_u8, Chroma::Yuv444, false, false),
            (8_u8, Chroma::Yuv420, false, false),
            (8_u8, Chroma::Yuv420, true, false),
        ] {
            let request = Config {
                width: 8,
                height: 8,
                has_alpha,
                quality: 60,
                alpha_quality: 60,
                speed: 9,
                threads: 1,
                chroma,
                depth,
                sample_depth: depth,
            };
            let pixel_format = chroma.avif_pixel_format();
            let image = new_image(&request, pixel_format).unwrap();
            let mut dummy = vec![0_u8; 8 * 8 * 8];
            // SAFETY: `image.0` is a valid live `avifImage`.
            let rgb = unsafe { configure_rgb_image(image.0, &request, dummy.as_mut_ptr(), 32) };
            assert_eq!(
                rgb.avoidLibYUV,
                i32::from(expect_avoid),
                "depth={depth} chroma={chroma:?} has_alpha={has_alpha}"
            );
            assert_eq!(
                rgb.format,
                if has_alpha {
                    AVIF_RGB_FORMAT_RGBA
                } else {
                    AVIF_RGB_FORMAT_RGB
                }
            );
        }
    }

    #[test]
    fn tall_narrow_frame_stays_single_band_and_encodes_identically_across_threads() {
        assert_eq!(conversion_bands(16, 512, 8), 1);
        assert_eq!(conversion_bands(4000, 512, 8), 8);
        let make_config = |threads| Config {
            width: 16,
            height: 8192,
            has_alpha: false,
            quality: 60,
            alpha_quality: 60,
            speed: 10,
            threads,
            chroma: Chroma::Yuv444,
            depth: 8,
            sample_depth: 8,
        };
        assert_eq!(strip_rows(&make_config(8), false), 2);

        let encode = |threads| {
            let mut frame = Frame::new(make_config(threads)).unwrap();
            let mut row = vec![0_u8; 16 * 4];
            for y in 0..8192_u32 {
                for x in 0..16_u32 {
                    let idx = x as usize * 4;
                    row[idx] = ((x * 17 + y) & 0xff) as u8;
                    row[idx + 1] = ((y.wrapping_mul(3) ^ x) & 0xff) as u8;
                    row[idx + 2] = (((x + y) * 5) & 0xff) as u8;
                    row[idx + 3] = 255;
                }
                frame.write_row(y, &row).unwrap();
            }
            frame.finish().unwrap()
        };

        let serial = encode(1);
        // Any conversion worker spawn would fail immediately under `fail_spawn_after(0)`.
        let parallel = {
            let _guard = fail_spawn_after(0);
            encode(8)
        };
        assert_eq!(parallel, serial);
    }

    #[test]
    fn concurrent_row_producer_keeps_strip_conversion_serial_and_byte_identical() {
        let wide_config = Config {
            width: 4000,
            height: 512,
            has_alpha: false,
            quality: 60,
            alpha_quality: 60,
            speed: 10,
            threads: 8,
            chroma: Chroma::Yuv444,
            depth: 8,
            sample_depth: 8,
        };
        // Standalone multi-threaded config uses full 512-row 8-band strips;
        // serial-conversion mode keeps a compact 2-row serial strip.
        assert_eq!(strip_rows(&wide_config, false), 512);
        assert_eq!(strip_rows(&wide_config, true), 2);
        assert!(
            required_frame_bytes_serial_conversion(&wide_config).unwrap()
                < required_frame_bytes(&wide_config).unwrap()
        );

        // Full 4000x512 strip intake under `fail_spawn_after(0)` proves zero
        // conversion workers spawn during `write_row` when `new_serial_conversion`
        // is used, while producing identical YUV planes.
        let mut standalone_wide = Frame::new(wide_config).unwrap();
        let mut producer_wide = Frame::new_serial_conversion(wide_config).unwrap();
        let mut wide_row = vec![0_u8; 4000 * 4];
        for y in 0..512_u32 {
            for x in 0..4000_u32 {
                let idx = x as usize * 4;
                wide_row[idx] = ((x.wrapping_mul(7) + y) & 0xff) as u8;
                wide_row[idx + 1] = ((y.wrapping_mul(11) ^ x) & 0xff) as u8;
                wide_row[idx + 2] = (((x + y) * 3) & 0xff) as u8;
                wide_row[idx + 3] = 255;
            }
            standalone_wide.write_row(y, &wide_row).unwrap();
            let _guard = fail_spawn_after(0);
            producer_wide.write_row(y, &wide_row).unwrap();
        }
        assert_eq!(
            planes(&producer_wide.image, &wide_config),
            planes(&standalone_wide.image, &wide_config),
        );
        drop(standalone_wide);
        drop(producer_wide);

        // Full encode (including multi-threaded `avifEncoderWrite` in `finish`)
        // on a 1024x260 multi-band frame is 100% byte-identical between
        // standalone parallel conversion and `new_serial_conversion`.
        let encode = |serial_conversion| {
            let config = Config {
                width: 1024,
                height: 260,
                has_alpha: false,
                quality: 60,
                alpha_quality: 60,
                speed: 10,
                threads: 8,
                chroma: Chroma::Yuv444,
                depth: 8,
                sample_depth: 8,
            };
            let mut frame = if serial_conversion {
                Frame::new_serial_conversion(config).unwrap()
            } else {
                Frame::new(config).unwrap()
            };
            let mut row = vec![0_u8; 1024 * 4];
            for y in 0..260_u32 {
                for x in 0..1024_u32 {
                    let idx = x as usize * 4;
                    row[idx] = ((x.wrapping_mul(5) + y) & 0xff) as u8;
                    row[idx + 1] = ((y.wrapping_mul(9) ^ x) & 0xff) as u8;
                    row[idx + 2] = (((x + y) * 13) & 0xff) as u8;
                    row[idx + 3] = 255;
                }
                if serial_conversion {
                    let _guard = fail_spawn_after(0);
                    frame.write_row(y, &row).unwrap();
                } else {
                    frame.write_row(y, &row).unwrap();
                }
            }
            frame.finish().unwrap()
        };
        let standalone = encode(false);
        let concurrent = encode(true);
        assert_eq!(concurrent, standalone);
    }

    #[test]
    fn native_yuv_frame_encodes_without_rgb_strip_and_validates_bounds() {
        let yuv_config = YuvConfig {
            width: 16,
            height: 12,
            has_alpha: true,
            quality: 90,
            alpha_quality: 90,
            speed: 10,
            threads: 1,
            chroma: Chroma::Yuv420,
            depth: 10,
            range: YuvRange::Limited,
            chroma_sample_position: ChromaSamplePosition::Vertical,
            color_primaries: AVIF_COLOR_PRIMARIES_BT709,
            transfer_characteristics: AVIF_TRANSFER_CHARACTERISTICS_SRGB,
            matrix_coefficients: 1,
        };
        let rgb_config = Config {
            width: 16,
            height: 12,
            has_alpha: true,
            quality: 90,
            alpha_quality: 90,
            speed: 10,
            threads: 1,
            chroma: Chroma::Yuv420,
            depth: 10,
            sample_depth: 10,
        };
        let yuv_bytes = required_yuv_frame_bytes(&yuv_config).unwrap();
        let rgb_bytes = required_frame_bytes(&rgb_config).unwrap();
        assert!(
            yuv_bytes < rgb_bytes,
            "native YUV omits RGB strip: {yuv_bytes} vs {rgb_bytes}"
        );

        let mut frame = YuvFrame::new(yuv_config).unwrap();
        // Out-of-range 10-bit sample (1024 > 1023) is rejected.
        let bad_row = vec![1024_u16; 16];
        assert!(frame.write_y_row_u16(0, &bad_row).is_err());

        let y_row = vec![512_u16; 16];
        let c_row = vec![512_u16; 8];
        let a_row = vec![1023_u16; 16];
        for y in 0..12 {
            frame.write_y_row_u16(y, &y_row).unwrap();
            frame.write_alpha_row_u16(y, &a_row).unwrap();
        }
        for cy in 0..6 {
            frame.write_u_row_u16(cy, &c_row).unwrap();
            frame.write_v_row_u16(cy, &c_row).unwrap();
        }
        let encoded = frame.finish().unwrap();
        assert!(!encoded.is_empty());

        // Incomplete frame is rejected before encoding.
        let mut partial = YuvFrame::new(yuv_config).unwrap();
        partial.write_y_row_u16(0, &y_row).unwrap();
        assert!(partial.finish().is_err());

        // Reserved AV1 chroma sample position (3) is rejected up front.
        let reserved = YuvConfig {
            chroma_sample_position: ChromaSamplePosition::Reserved,
            ..yuv_config
        };
        let err = required_yuv_frame_bytes(&reserved).unwrap_err();
        assert_eq!(err.into_parts().0, ErrorKind::InvalidOptions);
        let err = YuvFrame::new(reserved).err().unwrap();
        assert_eq!(err.into_parts().0, ErrorKind::InvalidOptions);
    }

    #[test]
    fn simd_rgb_to_yuv_band_is_bit_identical_to_libavif_across_depths_chromas_and_matrices() {
        let depth_pairs = [(8_u8, 8_u8), (10, 8), (12, 8), (10, 10), (12, 12)];
        let chromas = [Chroma::Yuv444, Chroma::Yuv422, Chroma::Yuv420];
        let matrices = [
            ColorSignaling::SRGB, // BT.601 (6)
            ColorSignaling {
                color_primaries: 1,
                transfer_characteristics: 13,
                matrix_coefficients: 1, // BT.709
            },
            ColorSignaling {
                color_primaries: 9,
                transfer_characteristics: 16,
                matrix_coefficients: 9, // BT.2020 NCL
            },
        ];
        let dims = [(17_u32, 13_u32), (32, 18), (33, 19)];

        let mut seed = 0x517C_C1B7_2722_0A95_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };

        for &(depth, sample_depth) in &depth_pairs {
            for &chroma in &chromas {
                for has_alpha in [false, true] {
                    for &color in &matrices {
                        for &(width, height) in &dims {
                            let req = Config {
                                width,
                                height,
                                has_alpha,
                                quality: 80,
                                alpha_quality: 80,
                                speed: 10,
                                threads: 1,
                                chroma,
                                depth,
                                sample_depth,
                            };
                            let px_fmt = chroma.avif_pixel_format();
                            let simd_img = new_image_with_color(&req, px_fmt, color, None).unwrap();
                            let ref_img = new_image_with_color(&req, px_fmt, color, None).unwrap();
                            allocate_planes(&simd_img, has_alpha).unwrap();
                            allocate_planes(&ref_img, has_alpha).unwrap();

                            let channels = rgb_channels(&req);
                            let row_bytes = rgb_row_bytes(&req).unwrap();
                            let count = width as usize * height as usize * channels;
                            let max_sample = (1_u64 << sample_depth) - 1;

                            if sample_depth == 8 {
                                let mut buf: Vec<u8> =
                                    (0..count).map(|_| (next() & 0xFF) as u8).collect();
                                let simd_res =
                                    convert_band_simd(simd_img.0, &req, &BandSamples::U8(&mut buf))
                                        .expect("standard YUV matrix must take SIMD path");
                                simd_res.unwrap();
                                // SAFETY: `ref_img.0` is a valid live `avifImage` and `buf` holds
                                // `row_bytes * height` bytes.
                                let rgb = unsafe {
                                    configure_rgb_image(
                                        ref_img.0,
                                        &req,
                                        buf.as_mut_ptr(),
                                        row_bytes,
                                    )
                                };
                                // SAFETY: `ref_img.0` and `rgb` are valid and disjoint.
                                let rc = unsafe {
                                    reformat::avifImageRGBToYUV(ref_img.0.cast(), &raw const rgb)
                                };
                                assert_eq!(rc, AVIF_RESULT_OK);
                            } else {
                                let mut buf: Vec<u16> =
                                    (0..count).map(|_| (next() & max_sample) as u16).collect();
                                let simd_res = convert_band_simd(
                                    simd_img.0,
                                    &req,
                                    &BandSamples::U16(&mut buf),
                                )
                                .expect("standard YUV matrix must take SIMD path");
                                simd_res.unwrap();
                                // SAFETY: `ref_img.0` is a valid live `avifImage` and `buf` holds
                                // `row_bytes * height` bytes (2-byte aligned).
                                let rgb = unsafe {
                                    configure_rgb_image(
                                        ref_img.0,
                                        &req,
                                        buf.as_mut_ptr().cast::<u8>(),
                                        row_bytes,
                                    )
                                };
                                // SAFETY: `ref_img.0` and `rgb` are valid and disjoint.
                                let rc = unsafe {
                                    reformat::avifImageRGBToYUV(ref_img.0.cast(), &raw const rgb)
                                };
                                assert_eq!(rc, AVIF_RESULT_OK);
                            }

                            assert_eq!(
                                planes(&simd_img, &req),
                                planes(&ref_img, &req),
                                "mismatch depth={depth} sample_depth={sample_depth} chroma={chroma:?} alpha={has_alpha} mc={} {width}x{height}",
                                color.matrix_coefficients
                            );
                        }
                    }
                }
            }
        }

        // Identity matrix (0) must return `None` from `convert_band_simd` so
        // `convert_band` delegates cleanly to `avifImageRGBToYUV`.
        let id_req = Config {
            width: 8,
            height: 8,
            has_alpha: false,
            quality: 100,
            alpha_quality: 100,
            speed: 10,
            threads: 1,
            chroma: Chroma::Yuv444,
            depth: 8,
            sample_depth: 8,
        };
        let id_color = ColorSignaling {
            color_primaries: 1,
            transfer_characteristics: 13,
            matrix_coefficients: 0,
        };
        let id_img =
            new_image_with_color(&id_req, Chroma::Yuv444.avif_pixel_format(), id_color, None)
                .unwrap();
        allocate_planes(&id_img, false).unwrap();
        let mut id_buf = vec![42_u8; 8 * 8 * 3];
        assert!(convert_band_simd(id_img.0, &id_req, &BandSamples::U8(&mut id_buf)).is_none());
        let rb = rgb_row_bytes(&id_req).unwrap();
        convert_band(id_img.0, &id_req, BandSamples::U8(&mut id_buf), rb).unwrap();
    }
}
