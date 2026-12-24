//! Still WebP output through the workspace port's safe encoder API.

use webp::api::encode::{
    Config, EncodeError as WebpError, Encoder, Picture, PixelLayout, PixelRows, Preset, SampleForm,
};
#[cfg(test)]
use webp::webp::mux::WebPMuxError;

use crate::codecs::CodecFailure;
use crate::encoder_backend::{EncodedImage, FrameIntake};
use crate::error::Error;
use crate::geometry::Size;
use crate::memory::{ExternalReservation, ManagedBuffer, MemoryBudget};
use crate::pipeline::{OutputFormat, OutputSettings, TransformOptions, WebpOptions};

// The unchanged ICC sRGB2014 profile (assets/icc/README.md) describes the
// emitted sRGB8 samples. It is a package-local copy so the published crate
// does not depend on the libavif upstream snapshot.
const SRGB_ICC: &[u8] = include_bytes!("../assets/icc/sRGB2014.icc");
const ICC_CHUNK_BYTES: usize = 8 + SRGB_ICC.len().next_multiple_of(2);
const VP8X_CHUNK_BYTES: usize = 18;
const VP8X_FLAG_ICCP: u8 = 0x20;
const VP8X_FLAG_ALPHA: u8 = 0x10;
const VP8X_FLAG_EXIF: u8 = 0x08;
const VP8X_FLAG_XMP: u8 = 0x04;

fn riff_chunk_padded_bytes(payload: Option<&[u8]>) -> Result<usize, Error> {
    let Some(bytes) = payload.filter(|b| !b.is_empty()) else {
        return Ok(0);
    };
    let padded = bytes
        .len()
        .checked_add(bytes.len() & 1)
        .ok_or(Error::GeometryOverflow)?;
    8_usize.checked_add(padded).ok_or(Error::GeometryOverflow)
}

/// Parse the total padded RIFF byte length (`8 + padded_payload`) from the
/// first WebP chunk when it carries a RIFF/WEBP header.
fn riff_total_bytes(first_chunk: &[u8]) -> Option<usize> {
    if first_chunk.len() < 12 || &first_chunk[..4] != b"RIFF" || &first_chunk[8..12] != b"WEBP" {
        return None;
    }
    let payload = usize::try_from(u32::from_le_bytes([
        first_chunk[4],
        first_chunk[5],
        first_chunk[6],
        first_chunk[7],
    ]))
    .ok()?;
    let padded = payload.checked_add(payload & 1)?;
    8_usize.checked_add(padded)
}

/// Frame a still WebP bitstream (`VP8 `, `VP8L`, or `VP8X` + chunks) with an
/// `ICCP` chunk carrying `SRGB_ICC` and optional sanitized `EXIF` and `XMP `
/// chunks (ADR-0052). When `exif` and `xmp` are both `None`, the output matches
/// `libwebp`'s `WebPMuxAssemble` byte-for-byte.
fn frame_webp_with_metadata(
    bytes: &[u8],
    width: usize,
    height: usize,
    exif: Option<&[u8]>,
    xmp: Option<&[u8]>,
    max_output_bytes: usize,
) -> Result<Vec<u8>, Error> {
    if bytes.len() < 20 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return Err(CodecFailure::EncodeFailed.into());
    }
    let exif = exif.filter(|b| !b.is_empty());
    let xmp = xmp.filter(|b| !b.is_empty());
    let extra_flags = if exif.is_some() { VP8X_FLAG_EXIF } else { 0 }
        | if xmp.is_some() { VP8X_FLAG_XMP } else { 0 };

    let has_vp8x = &bytes[12..16] == b"VP8X";
    let (vp8x_flags, payload_tail) = if has_vp8x {
        if bytes.len() < 12 + VP8X_CHUNK_BYTES {
            return Err(CodecFailure::EncodeFailed.into());
        }
        (
            bytes[20] | VP8X_FLAG_ICCP | extra_flags,
            &bytes[12 + VP8X_CHUNK_BYTES..],
        )
    } else {
        // For lossless VP8L bitstreams, bit 28 of the 32-bit bitstream header
        // (byte 4 of the 5-byte VP8L header, at chunk offset 12) records
        // whether alpha is used; libwebp's muxer mirrors it in VP8X.
        let vp8l_alpha = &bytes[12..16] == b"VP8L"
            && bytes.len() >= 25
            && bytes[20] == 0x2f
            && (bytes[24] & 0x10) != 0;
        let flags = VP8X_FLAG_ICCP | extra_flags | if vp8l_alpha { VP8X_FLAG_ALPHA } else { 0 };
        (flags, &bytes[12..])
    };

    let tail_pad = payload_tail.len() & 1;
    let exif_chunk_bytes = riff_chunk_padded_bytes(exif)?;
    let xmp_chunk_bytes = riff_chunk_padded_bytes(xmp)?;
    let total_len = 12_usize
        .checked_add(VP8X_CHUNK_BYTES)
        .and_then(|n| n.checked_add(ICC_CHUNK_BYTES))
        .and_then(|n| n.checked_add(payload_tail.len()))
        .and_then(|n| n.checked_add(tail_pad))
        .and_then(|n| n.checked_add(exif_chunk_bytes))
        .and_then(|n| n.checked_add(xmp_chunk_bytes))
        .ok_or(Error::GeometryOverflow)?;
    if total_len > max_output_bytes {
        return Err(CodecFailure::OutputLimit {
            needed: total_len,
            limit: max_output_bytes,
        }
        .into());
    }

    let riff_size = u32::try_from(total_len - 8).map_err(|_| Error::GeometryOverflow)?;
    let w_minus_1 = u32::try_from(width.checked_sub(1).ok_or(Error::GeometryOverflow)?)
        .map_err(|_| Error::GeometryOverflow)?;
    let h_minus_1 = u32::try_from(height.checked_sub(1).ok_or(Error::GeometryOverflow)?)
        .map_err(|_| Error::GeometryOverflow)?;
    let icc_len = u32::try_from(SRGB_ICC.len()).map_err(|_| Error::GeometryOverflow)?;

    let mut out = Vec::new();
    if out.try_reserve_exact(total_len).is_err() {
        return Err(CodecFailure::Allocation.into());
    }
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(b"VP8X");
    out.extend_from_slice(&10_u32.to_le_bytes());
    out.extend_from_slice(&[vp8x_flags, 0, 0, 0]);
    out.extend_from_slice(&w_minus_1.to_le_bytes()[..3]);
    out.extend_from_slice(&h_minus_1.to_le_bytes()[..3]);
    out.extend_from_slice(b"ICCP");
    out.extend_from_slice(&icc_len.to_le_bytes());
    out.extend_from_slice(SRGB_ICC);
    if SRGB_ICC.len() & 1 == 1 {
        out.push(0);
    }
    out.extend_from_slice(payload_tail);
    if tail_pad == 1 {
        out.push(0);
    }
    if let Some(exif_bytes) = exif {
        let len = u32::try_from(exif_bytes.len()).map_err(|_| Error::GeometryOverflow)?;
        out.extend_from_slice(b"EXIF");
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(exif_bytes);
        if exif_bytes.len() & 1 == 1 {
            out.push(0);
        }
    }
    if let Some(xmp_bytes) = xmp {
        let len = u32::try_from(xmp_bytes.len()).map_err(|_| Error::GeometryOverflow)?;
        out.extend_from_slice(b"XMP ");
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(xmp_bytes);
        if xmp_bytes.len() & 1 == 1 {
            out.push(0);
        }
    }
    Ok(out)
}

pub(crate) struct WebpChunkWriter {
    bytes: Vec<u8>,
    max_output_bytes: usize,
    metadata_chunk_bytes: usize,
    max_codec_bytes: usize,
    failure: Option<Error>,
}

impl WebpChunkWriter {
    #[cfg(all(test, feature = "webp-read"))]
    pub(crate) fn new(max_output_bytes: usize) -> Self {
        Self::with_extra_metadata(max_output_bytes, 0)
    }

    pub(crate) fn with_extra_metadata(
        max_output_bytes: usize,
        extra_metadata_bytes: usize,
    ) -> Self {
        let metadata_chunk_bytes = ICC_CHUNK_BYTES.saturating_add(extra_metadata_bytes);
        Self {
            bytes: Vec::new(),
            max_output_bytes,
            metadata_chunk_bytes,
            max_codec_bytes: max_output_bytes.saturating_sub(metadata_chunk_bytes),
            failure: None,
        }
    }

    pub(crate) fn push_chunk(&mut self, chunk: &[u8]) -> bool {
        let Some(new_len) = self.bytes.len().checked_add(chunk.len()) else {
            self.failure = Some(Error::GeometryOverflow);
            return false;
        };
        // The ICC chunk (and any preserved EXIF/XMP chunks) are always added.
        if new_len > self.max_codec_bytes {
            self.failure = Some(
                CodecFailure::OutputLimit {
                    needed: new_len.saturating_add(self.metadata_chunk_bytes),
                    limit: self.max_output_bytes,
                }
                .into(),
            );
            return false;
        }
        if self.bytes.is_empty()
            && let Some(riff_total) = riff_total_bytes(chunk)
        {
            if riff_total > self.max_codec_bytes {
                self.failure = Some(
                    CodecFailure::OutputLimit {
                        needed: riff_total.saturating_add(self.metadata_chunk_bytes),
                        limit: self.max_output_bytes,
                    }
                    .into(),
                );
                return false;
            }
            if self
                .bytes
                .try_reserve_exact(riff_total.max(chunk.len()))
                .is_err()
            {
                self.failure = Some(CodecFailure::Allocation.into());
                return false;
            }
        } else if self.bytes.try_reserve(chunk.len()).is_err() {
            self.failure = Some(CodecFailure::Allocation.into());
            return false;
        }
        self.bytes.extend_from_slice(chunk);
        true
    }

    #[cfg(all(test, feature = "webp-read"))]
    pub(crate) fn bytes(&self) -> &Vec<u8> {
        &self.bytes
    }

    #[cfg(all(test, feature = "webp-read"))]
    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

#[allow(
    clippy::match_same_arms,
    reason = "enumerate every known #[non_exhaustive] EncodeError variant before the fallback arm"
)]
pub(crate) fn map_encode_error(error: WebpError) -> CodecFailure {
    match error {
        WebpError::OutOfMemory | WebpError::BitstreamOutOfMemory => CodecFailure::Allocation,
        WebpError::InvalidConfiguration
        | WebpError::InvalidParameter { .. }
        | WebpError::InvalidDimensions { .. }
        | WebpError::BadDimension => CodecFailure::InvalidEncodeOptions,
        WebpError::UserAbort => CodecFailure::Cancelled,
        WebpError::NullParameter
        | WebpError::Partition0Overflow
        | WebpError::PartitionOverflow
        | WebpError::BadWrite
        | WebpError::FileTooBig
        | WebpError::Unreported
        | WebpError::InvalidStride { .. }
        | WebpError::BufferTooShort { .. } => CodecFailure::EncodeFailed,
        // `webp::api::encode::EncodeError` is `#[non_exhaustive]`.
        _ => CodecFailure::EncodeFailed,
    }
}

#[cfg(test)]
#[allow(
    clippy::match_same_arms,
    reason = "enumerate every known WebPMuxError code before the fallback arm"
)]
pub(crate) fn map_mux_error(error: WebPMuxError) -> CodecFailure {
    match error {
        WebPMuxError::WEBP_MUX_MEMORY_ERROR => CodecFailure::Allocation,
        WebPMuxError::WEBP_MUX_INVALID_ARGUMENT
        | WebPMuxError::WEBP_MUX_BAD_DATA
        | WebPMuxError::WEBP_MUX_NOT_FOUND
        | WebPMuxError::WEBP_MUX_NOT_ENOUGH_DATA => CodecFailure::EncodeFailed,
        // `WebPMuxError` is a C-compatible newtype over `i32`.
        _ => CodecFailure::EncodeFailed,
    }
}

/// Encode `picture` into a `Vec<u8>`, reserving the checked padded RIFF size
/// from the first header chunk so subsequent chunks (including a trailing
/// 1-byte RIFF pad byte) do not reallocate.
fn encode_webp_chunks_observed(
    config: &Config,
    picture: &mut Picture<'_>,
    max_output_bytes: usize,
    extra_metadata_bytes: usize,
    mut on_chunk: impl FnMut(&[u8], &Vec<u8>),
) -> Result<Vec<u8>, Error> {
    let mut writer = WebpChunkWriter::with_extra_metadata(max_output_bytes, extra_metadata_bytes);
    let result = Encoder::new(config).encode_to(picture, |chunk| {
        let ok = writer.push_chunk(chunk);
        if ok {
            on_chunk(chunk, &writer.bytes);
        }
        ok
    });
    if let Some(error) = writer.failure {
        return Err(error);
    }
    result.map_err(map_encode_error)?;
    Ok(writer.bytes)
}

#[cfg(all(test, feature = "webp-read"))]
pub(crate) fn encode_webp_chunks_for_test(
    config: &Config,
    picture: &mut Picture<'_>,
    max_output_bytes: usize,
    on_chunk: impl FnMut(&[u8], &Vec<u8>),
) -> Result<Vec<u8>, Error> {
    encode_webp_chunks_observed(config, picture, max_output_bytes, 0, on_chunk)
}

enum WebpFrame {
    /// Lossless WebP: `Picture::from_argb` borrows packed `0xAARRGGBB` pixels.
    Argb(ManagedBuffer<u32>),
    /// Lossy opaque WebP: packed `RGB24` (`3 B/px`), enabling `libwebp`'s
    /// SIMD `webp_convert_rgb24_to_y` path via `Picture::import(..., Yuva)`
    /// without `argb_bytes()` reallocation, and dropped before VP8 encoding.
    Rgb(ManagedBuffer<[u8; 3]>),
    /// Lossy WebP with potential alpha: raw `RGBA` (`4 B/px`), imported
    /// directly via `Picture::import(..., Yuva)` without `argb_bytes()`
    /// reallocation, and dropped before VP8 encoding.
    Rgba(ManagedBuffer<u8>),
}

pub(crate) struct WebpSink {
    intake: FrameIntake,
    frame: WebpFrame,
    budget: MemoryBudget,
    config: Config,
    max_output_bytes: usize,
    metadata: Option<std::sync::Arc<crate::metadata::SanitizedMetadata>>,
}

/// Append the color channels of `pixels`. They are packed into an array first:
/// LLVM vectorizes that loop, but not one that grows a buffer pixel by pixel.
fn extend_rgb(buf: &mut ManagedBuffer<[u8; 3]>, pixels: &[[u8; 4]]) -> Result<(), Error> {
    const CHUNK_PIXELS: usize = 64;
    let mut packed = [[0_u8; 3]; CHUNK_PIXELS];
    for pixels in pixels.chunks(CHUNK_PIXELS) {
        let packed = &mut packed[..pixels.len()];
        for (rgb, rgba) in packed.iter_mut().zip(pixels) {
            *rgb = [rgba[0], rgba[1], rgba[2]];
        }
        buf.extend_from_slice(packed)?;
    }
    Ok(())
}

impl WebpSink {
    /// The most threads libwebp runs at once: its `thread_level` is a
    /// switch, not a count, and adds one thread to the calling one. With it
    /// on, the encoder analyzes the two halves of a lossy picture at once,
    /// compresses the alpha plane beside the lossy picture, and tries the
    /// two halves of a lossless search's configurations at once (level 9,
    /// and level 8 for a palette picture; the other levels try one). The
    /// bytes are the same with the switch on and off.
    pub(crate) const MAX_THREADS: usize = 2;

    /// `threads` is the resolved `encoder_threads` (at least 1); any count
    /// above one turns libwebp's thread level on.
    #[cfg(all(test, feature = "webp-read"))]
    pub(crate) fn new(
        size: Size,
        options: &TransformOptions,
        threads: usize,
        budget: &MemoryBudget,
    ) -> Result<Self, Error> {
        Self::new_for_alpha(size, options, threads, true, budget)
    }

    /// Like [`WebpSink::new`], using a compact `RGB24` intake buffer for lossy
    /// outputs when `may_have_alpha` is `false`.
    pub(crate) fn new_for_alpha(
        size: Size,
        options: &TransformOptions,
        threads: usize,
        may_have_alpha: bool,
        budget: &MemoryBudget,
    ) -> Result<Self, Error> {
        let OutputSettings::WebP(webp) = options.output() else {
            return Err(CodecFailure::InvalidEncodeOptions.into());
        };
        if size.width > 16_383
            || size.height > 16_383
            || threads == 0
            || options.max_output_bytes() == 0
        {
            return Err(CodecFailure::InvalidEncodeOptions.into());
        }
        let intake = FrameIntake::new(size)?;
        let config = match webp {
            WebpOptions::Lossless(lossless) if lossless.level() <= 9 => {
                Config::new().lossless_level(lossless.level())
            }
            // libwebp's own method, passed unchanged (ADR-0043 D4).
            WebpOptions::Lossy(lossy)
                if lossy.quality().is_finite()
                    && (1.0..=100.0).contains(&lossy.quality())
                    && lossy.method() <= WebpOptions::MAX_METHOD =>
            {
                Config::preset(Preset::Default, lossy.quality())
                    .map(|config| config.method(lossy.method()))
            }
            _ => return Err(CodecFailure::InvalidEncodeOptions.into()),
        }
        .map_err(map_encode_error)?
        .exact(true)
        .multithreaded(threads > 1);
        let lossy = matches!(webp, WebpOptions::Lossy(_));
        let frame = if !lossy {
            WebpFrame::Argb(budget.allocate_with_capacity::<u32>(intake.pixels())?)
        } else if !may_have_alpha {
            WebpFrame::Rgb(budget.allocate_with_capacity::<[u8; 3]>(intake.pixels())?)
        } else {
            let rgba_bytes = intake
                .pixels()
                .checked_mul(4)
                .ok_or(Error::GeometryOverflow)?;
            WebpFrame::Rgba(budget.allocate_with_capacity::<u8>(rgba_bytes)?)
        };
        Ok(Self {
            frame,
            intake,
            budget: budget.clone(),
            config,
            max_output_bytes: options.max_output_bytes(),
            metadata: None,
        })
    }

    pub(crate) fn with_metadata(
        mut self,
        metadata: Option<std::sync::Arc<crate::metadata::SanitizedMetadata>>,
    ) -> Self {
        self.metadata = metadata;
        self
    }

    pub(crate) fn write_row(&mut self, y: u32, bytes: &[u8]) -> Result<(), Error> {
        self.intake.check_next_row(y, bytes.len())?;
        let mut row_has_alpha = false;
        match &mut self.frame {
            WebpFrame::Argb(buf) => {
                buf.extend_exact(bytes.as_chunks::<4>().0.iter().map(|rgba| {
                    row_has_alpha |= rgba[3] != 255;
                    u32::from_be_bytes([rgba[3], rgba[0], rgba[1], rgba[2]])
                }))?;
            }
            WebpFrame::Rgb(buf) => {
                debug_assert!(
                    bytes.as_chunks::<4>().0.iter().all(|rgba| rgba[3] == 255),
                    "opaque WebP sink received non-opaque pixel"
                );
                extend_rgb(buf, bytes.as_chunks::<4>().0)?;
            }
            WebpFrame::Rgba(buf) => {
                row_has_alpha = bytes.as_chunks::<4>().0.iter().any(|rgba| rgba[3] != 255);
                buf.extend_from_slice(bytes)?;
            }
        }
        self.intake.advance_row(row_has_alpha);
        Ok(())
    }

    #[cfg(all(test, feature = "webp-read"))]
    pub(crate) fn finish(self) -> Result<EncodedImage, Error> {
        self.finish_with_alpha().map(|(image, _)| image)
    }

    #[allow(clippy::too_many_lines)] // Reservations, encode, and framing stay in one lifetime scope.
    pub(crate) fn finish_with_alpha(self) -> Result<(EncodedImage, bool), Error> {
        let Self {
            intake,
            frame,
            budget,
            config,
            max_output_bytes,
            metadata,
        } = self;
        intake.ensure_complete()?;
        let width = intake.width();
        let height = intake.height();
        let pixels = intake.pixels();
        let has_alpha = intake.has_alpha();
        let width_u32 = u32::try_from(width).map_err(|_| Error::GeometryOverflow)?;
        let height_u32 = u32::try_from(height).map_err(|_| Error::GeometryOverflow)?;
        let exif = metadata.as_deref().and_then(|m| m.exif.as_deref());
        let xmp = metadata.as_deref().and_then(|m| m.xmp.as_deref());
        let extra_metadata_bytes = riff_chunk_padded_bytes(exif)?
            .checked_add(riff_chunk_padded_bytes(xmp)?)
            .ok_or(Error::GeometryOverflow)?;

        let (bytes, input_bytes, actual_converted) = match frame {
            WebpFrame::Argb(mut argb) => {
                let input_bytes = pixels.checked_mul(4).ok_or(Error::GeometryOverflow)?;
                let mut picture =
                    Picture::from_argb(argb.as_mut_slice(), width_u32, height_u32, width)
                        .map_err(map_encode_error)?;
                let bytes = encode_webp_chunks_observed(
                    &config,
                    &mut picture,
                    max_output_bytes,
                    extra_metadata_bytes,
                    |_, _| {},
                )?;
                let actual_converted = picture.owned_sample_bytes();
                (bytes, input_bytes, actual_converted)
            }
            WebpFrame::Rgb(rgb) => {
                let input_bytes = pixels.checked_mul(3).ok_or(Error::GeometryOverflow)?;
                let converted_bytes = lossy_yuva_bytes(width, height, pixels, false)?;
                let _converted: ExternalReservation = budget.reserve_external(converted_bytes)?;
                let stride = width.checked_mul(3).ok_or(Error::GeometryOverflow)?;
                let rows = PixelRows {
                    layout: PixelLayout::Rgb,
                    data: rgb.as_slice().as_flattened(),
                    width: width_u32,
                    height: height_u32,
                    stride,
                };
                let mut picture =
                    Picture::import(rows, SampleForm::Yuva).map_err(map_encode_error)?;
                // Drop the RGB24 intake frame before VP8 encoding to lower peak RSS.
                drop(rgb);
                let bytes = encode_webp_chunks_observed(
                    &config,
                    &mut picture,
                    max_output_bytes,
                    extra_metadata_bytes,
                    |_, _| {},
                )?;
                let actual_converted = picture.owned_sample_bytes();
                (bytes, input_bytes, actual_converted)
            }
            WebpFrame::Rgba(rgba) => {
                let input_bytes = pixels.checked_mul(4).ok_or(Error::GeometryOverflow)?;
                let converted_bytes = lossy_yuva_bytes(width, height, pixels, has_alpha)?;
                let _converted: ExternalReservation = budget.reserve_external(converted_bytes)?;
                let stride = width.checked_mul(4).ok_or(Error::GeometryOverflow)?;
                let layout = if has_alpha {
                    PixelLayout::Rgba
                } else {
                    PixelLayout::Rgbx
                };
                let rows = PixelRows {
                    layout,
                    data: rgba.as_slice(),
                    width: width_u32,
                    height: height_u32,
                    stride,
                };
                let mut picture =
                    Picture::import(rows, SampleForm::Yuva).map_err(map_encode_error)?;
                // Drop the RGBA intake frame before VP8 encoding to lower peak RSS.
                drop(rgba);
                let bytes = encode_webp_chunks_observed(
                    &config,
                    &mut picture,
                    max_output_bytes,
                    extra_metadata_bytes,
                    |_, _| {},
                )?;
                let actual_converted = picture.owned_sample_bytes();
                (bytes, input_bytes, actual_converted)
            }
        };

        let encoded = frame_webp_with_metadata(&bytes, width, height, exif, xmp, max_output_bytes)?;
        Ok((
            EncodedImage::new(
                OutputFormat::WebP,
                encoded,
                input_bytes + actual_converted,
                true,
            ),
            has_alpha,
        ))
    }
}

fn lossy_yuva_bytes(
    width: usize,
    height: usize,
    pixels: usize,
    has_alpha: bool,
) -> Result<usize, Error> {
    pixels
        .checked_add(
            width
                .div_ceil(2)
                .checked_mul(height.div_ceil(2))
                .and_then(|chroma| chroma.checked_mul(2))
                .ok_or(Error::GeometryOverflow)?,
        )
        .and_then(|samples| samples.checked_add(if has_alpha { pixels } else { 0 }))
        .ok_or(Error::GeometryOverflow)
}
