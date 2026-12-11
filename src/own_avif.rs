//! Ferrisma's row contract over the independent libavif writer boundary.

use crate::codecs::CodecFailure;
use crate::encoder_backend::{
    EncodeError, EncodeRequest, EncodedImage, EncoderBackend, RowEncoder,
};
use crate::pipeline::{ChromaSubsampling, OutputFormat, OutputSettings};
use ferrisma_avif_write as writer;

/// Workspace libavif with its AOM encoder, available with `avif-write`; the
/// engine's built-in AVIF writer, also usable through `transcode_with`.
///
/// Every setting comes from the request's [`AvifOptions`] on libavif's own
/// scales (quality and alpha quality 0–100, speed 0–10); the depth is the
/// request's resolved [`EncodeRequest::depth`], 8, 10 or 12, at which the
/// rows arrive (since 2026-11-15; before, rows were always 8-bit and the
/// depth was the AV1 container's only).
/// Until 2026-11-15 the backend carried the depth itself
/// (`LibavifBackend { depth }`), a second control for the same setting.
///
/// Constructed with [`LibavifBackend::new`] or [`Default`]; since
/// 2026-11-16 it is no longer a unit struct a dependent names as a value,
/// so a later release can give it state.
///
/// ```
/// use ferrisma::pipeline::{EncoderBackend, LibavifBackend, OutputFormat};
///
/// let backend = LibavifBackend::new();
/// assert_eq!(backend.format(), OutputFormat::Avif);
/// ```
///
/// [`AvifOptions`]: crate::pipeline::AvifOptions
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct LibavifBackend;

impl LibavifBackend {
    /// The workspace libavif/AOM writer.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

pub(crate) fn map_writer_error_kind(kind: writer::ErrorKind) -> CodecFailure {
    match kind {
        writer::ErrorKind::InvalidOptions => CodecFailure::InvalidEncodeOptions,
        writer::ErrorKind::ResourceExhausted => CodecFailure::Allocation,
        writer::ErrorKind::Failed => CodecFailure::EncodeFailed,
    }
}

pub(crate) fn map_writer_error(error: writer::EncodeError) -> EncodeError {
    let (error_kind, message) = error.into_parts();
    map_writer_error_kind(error_kind).into_encode_error(message)
}

pub(crate) fn map_bounded_writer_error(error: writer::BoundedEncodeError) -> EncodeError {
    match error {
        writer::BoundedEncodeError::Encode(error) => map_writer_error(error),
        writer::BoundedEncodeError::OutputLimitExceeded { needed, limit } => {
            let message =
                writer::BoundedEncodeError::OutputLimitExceeded { needed, limit }.to_string();
            CodecFailure::OutputLimit { needed, limit }.into_encode_error(message)
        }
    }
}

impl LibavifBackend {
    fn config(request: &EncodeRequest) -> Result<writer::Config, EncodeError> {
        let OutputSettings::Avif(avif) = &request.output else {
            return Err(CodecFailure::InvalidEncodeOptions
                .into_encode_error("libavif-rs backend requires AVIF output".to_owned()));
        };
        Ok(writer::Config {
            width: request.width,
            height: request.height,
            has_alpha: request.has_alpha,
            quality: avif.quality(),
            alpha_quality: avif.alpha_quality(),
            speed: avif.speed(),
            threads: request.threads,
            chroma: match avif.chroma() {
                ChromaSubsampling::Yuv444 => writer::Chroma::Yuv444,
                ChromaSubsampling::Yuv422 => writer::Chroma::Yuv422,
                ChromaSubsampling::Yuv420 => writer::Chroma::Yuv420,
            },
            // The rows arrive at the image depth, quantized by the engine
            // (ADR-0021 amendment of 2026-11-15): libavif converts RGB to
            // YUV at that depth and never scales 8-bit rows up.
            depth: request.depth,
            sample_depth: request.depth,
        })
    }
}

impl EncoderBackend for LibavifBackend {
    fn format(&self) -> OutputFormat {
        OutputFormat::Avif
    }
    fn name(&self) -> &'static str {
        "libavif/aom"
    }
    fn row_depths(&self) -> &'static [u8] {
        &[8, 10, 12]
    }
    fn supports_hdr_output(&self) -> bool {
        true
    }
    fn required_frame_bytes(&self, request: &EncodeRequest) -> Result<usize, EncodeError> {
        let config = Self::config(request)?;
        let bytes = if request.concurrent_row_producer {
            writer::required_frame_bytes_serial_conversion(&config)
        } else {
            writer::required_frame_bytes(&config)
        };
        bytes.map_err(map_writer_error)
    }
    fn begin(&self, request: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        let config = Self::config(request)?;
        let (color, clli) = match request.hdr_output {
            None => (writer::ColorSignaling::SRGB, None),
            Some(hdr) => {
                let color = writer::ColorSignaling {
                    color_primaries: match hdr.primaries {
                        crate::hdr::HdrPrimaries::Srgb => 1,
                        crate::hdr::HdrPrimaries::Bt2020 => 9,
                        crate::hdr::HdrPrimaries::DisplayP3 => 12,
                    },
                    transfer_characteristics: match hdr.transfer {
                        crate::hdr::HdrTransfer::Pq => 16,
                        crate::hdr::HdrTransfer::Hlg => 18,
                    },
                    // BT.2100 uses BT.2020 NCL (9) for BT.2020 primaries and
                    // BT.709 (1) for Display P3 / BT.709 primaries.
                    matrix_coefficients: match hdr.primaries {
                        crate::hdr::HdrPrimaries::Bt2020 => 9,
                        crate::hdr::HdrPrimaries::Srgb | crate::hdr::HdrPrimaries::DisplayP3 => 1,
                    },
                };
                let clli = hdr.clli.map(|c| writer::ContentLightLevel {
                    max_cll: c.max_cll,
                    max_pall: c.max_fall,
                });
                (color, clli)
            }
        };
        let (bytes, frame) = if request.concurrent_row_producer {
            (
                writer::required_frame_bytes_serial_conversion(&config)
                    .map_err(map_writer_error)?,
                writer::Frame::new_serial_conversion_with_color(config, color, clli)
                    .map_err(map_writer_error)?,
            )
        } else {
            (
                writer::required_frame_bytes(&config).map_err(map_writer_error)?,
                writer::Frame::new_with_color(config, color, clli).map_err(map_writer_error)?,
            )
        };
        Ok(Box::new(AvifRowEncoder {
            frame,
            bytes,
            max_output_bytes: request.max_output_bytes,
        }))
    }
}

struct AvifRowEncoder {
    frame: writer::Frame,
    bytes: usize,
    max_output_bytes: usize,
}
impl RowEncoder for AvifRowEncoder {
    fn write_row(&mut self, y: u32, rgba: &[u8]) -> Result<(), EncodeError> {
        self.frame.write_row(y, rgba).map_err(map_writer_error)
    }
    fn write_row_u16(&mut self, y: u32, rgba: &[u16]) -> Result<(), EncodeError> {
        self.frame.write_row_u16(y, rgba).map_err(map_writer_error)
    }
    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        let bytes = self
            .frame
            .finish_with_limit(self.max_output_bytes)
            .map_err(map_bounded_writer_error)?;
        Ok(EncodedImage::new(
            OutputFormat::Avif,
            bytes,
            self.bytes,
            true,
        ))
    }
}

/// Opaque 10-bit AVIF from the workspace writer at speed 10, one thread:
/// the test fixtures of the AVIF reader (the rav1e sink wrote them until
/// 2026-11-15). `row(y)` returns RGBA8 row `y`. `quality` stays an `f32`
/// of whole numbers, so the reader tests need no change; it is converted to
/// libavif's integer scale.
#[cfg(all(test, feature = "avif-read"))]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Test literals 0-100.
pub(crate) fn encode_for_test(
    width: u32,
    height: u32,
    chroma: ChromaSubsampling,
    quality: f32,
    row: impl Fn(u32) -> Vec<u8>,
) -> Vec<u8> {
    let mut frame = writer::Frame::new(writer::Config {
        width,
        height,
        has_alpha: false,
        quality: quality as u8,
        alpha_quality: quality as u8,
        speed: 10,
        threads: 1,
        chroma: match chroma {
            ChromaSubsampling::Yuv444 => writer::Chroma::Yuv444,
            ChromaSubsampling::Yuv422 => writer::Chroma::Yuv422,
            ChromaSubsampling::Yuv420 => writer::Chroma::Yuv420,
        },
        depth: 10,
        sample_depth: 8,
    })
    .unwrap();
    for y in 0..height {
        frame.write_row(y, &row(y)).unwrap();
    }
    frame.finish().unwrap()
}
