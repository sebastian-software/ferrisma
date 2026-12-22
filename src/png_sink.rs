//! Streaming `O(width)` still PNG output through `ferrisma-png` (ADR-0050).

use ferrisma_png::{
    ColorSignal as PngColorSignal, ColorType, EncoderConfig, Error as PngError, PngClli,
    PngCompression as CodecCompression, PngFilter as CodecFilter, PngMdcv, StreamingEncoder,
};

use crate::codecs::CodecFailure;
use crate::encoder_backend::{EncodedImage, FrameIntake};
use crate::error::Error;
use crate::geometry::Size;
use crate::hdr::HdrOutputSignal;
use crate::output_depth::OutputRow;
use crate::pipeline::{
    OutputFormat, OutputSettings, PngCompression, PngFilter, PngOptions, ProcessingError,
    ProcessingErrorKind, TransformOptions,
};

#[allow(
    clippy::needless_pass_by_value,
    reason = "used directly with Result::map_err across the PNG sink"
)]
pub(crate) fn map_encode_error(error: PngError) -> CodecFailure {
    match error {
        PngError::OutputLimit { needed, limit } => CodecFailure::OutputLimit { needed, limit },
        PngError::InvalidOptions(_) => CodecFailure::InvalidEncodeOptions,
        PngError::Allocation => CodecFailure::Allocation,
        PngError::Malformed(_)
        | PngError::Animation
        | PngError::UnsupportedCriticalChunk(_)
        | PngError::PixelLimit { .. }
        | PngError::ProfileTooLarge => CodecFailure::EncodeFailed,
    }
}

fn to_codec_compression(compression: PngCompression) -> Result<CodecCompression, CodecFailure> {
    match compression {
        PngCompression::Fastest => Ok(CodecCompression::Fastest),
        PngCompression::Fast => Ok(CodecCompression::Fast),
        PngCompression::Balanced => Ok(CodecCompression::Balanced),
        PngCompression::Best => Ok(CodecCompression::Best),
        PngCompression::Level(n) if n <= 9 => Ok(CodecCompression::Level(n)),
        PngCompression::Level(_) => Err(CodecFailure::InvalidEncodeOptions),
    }
}

fn to_codec_filter(filter: PngFilter) -> CodecFilter {
    match filter {
        PngFilter::Adaptive => CodecFilter::Adaptive,
        PngFilter::None => CodecFilter::None,
        PngFilter::Sub => CodecFilter::Sub,
        PngFilter::Up => CodecFilter::Up,
        PngFilter::Average => CodecFilter::Average,
        PngFilter::Paeth => CodecFilter::Paeth,
    }
}

pub(crate) struct PngSink {
    intake: FrameIntake,
    encoder: StreamingEncoder,
    may_have_alpha: bool,
    grayscale: bool,
    depth: u8,
}

impl PngSink {
    /// PNG encoding is currently single-threaded (ADR-0050).
    pub(crate) const MAX_THREADS: usize = 1;

    /// Validate PNG options before opening or decoding any input.
    pub(crate) fn validate(options: &TransformOptions) -> Result<(), ProcessingError> {
        let OutputSettings::Png(png) = options.output() else {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "PNG sink requires OutputSettings::Png",
            ));
        };
        Self::validate_options(png)
    }

    pub(crate) fn validate_options(png: &PngOptions) -> Result<(), ProcessingError> {
        if let PngCompression::Level(level) = png.compression()
            && level > 9
        {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "PNG compression level must be in 0..=9",
            ));
        }
        Ok(())
    }

    pub(crate) fn new(
        size: Size,
        options: &TransformOptions,
        depth: u8,
        may_have_alpha: bool,
        grayscale: bool,
        hdr_output: Option<HdrOutputSignal>,
        metadata: Option<&crate::metadata::SanitizedMetadata>,
    ) -> Result<Self, Error> {
        let OutputSettings::Png(png) = options.output() else {
            return Err(CodecFailure::InvalidEncodeOptions.into());
        };
        if options.max_output_bytes() == 0 || !matches!(depth, 8 | 16) {
            return Err(CodecFailure::InvalidEncodeOptions.into());
        }
        let compression = to_codec_compression(png.compression())?;
        let filter = to_codec_filter(png.filter());
        let grayscale = grayscale && !may_have_alpha && hdr_output.is_none();
        let color_type = if may_have_alpha {
            ColorType::TruecolorAlpha
        } else if grayscale {
            ColorType::Grayscale
        } else {
            ColorType::Truecolor
        };
        let color = if let Some(hdr) = hdr_output {
            let primaries = u8::try_from(hdr.primaries.h273()).map_err(|_| Error::PlanInvariant)?;
            let transfer = u8::try_from(hdr.transfer.h273()).map_err(|_| Error::PlanInvariant)?;
            let clli = hdr.clli.map(|c| PngClli {
                max_cll_0001: u32::from(c.max_cll) * 10_000,
                max_fall_0001: u32::from(c.max_fall) * 10_000,
            });
            let mdcv = hdr.mdcv_png.map(PngMdcv);
            PngColorSignal::Cicp {
                cicp: [primaries, transfer, 0, 1],
                clli,
                mdcv,
            }
        } else {
            PngColorSignal::Srgb
        };

        let intake = FrameIntake::new(size)?;
        let encoder = StreamingEncoder::new_with_metadata(
            EncoderConfig {
                width: size.width,
                height: size.height,
                color_type,
                bit_depth: depth,
                compression,
                filter,
                color,
                max_output_bytes: options.max_output_bytes(),
            },
            metadata.and_then(|m| m.exif.as_deref()),
            metadata.and_then(|m| m.xmp.as_deref()),
        )
        .map_err(map_encode_error)?;

        Ok(Self {
            intake,
            encoder,
            may_have_alpha,
            grayscale,
            depth,
        })
    }

    pub(crate) fn write_output_row(&mut self, y: u32, row: OutputRow<'_>) -> Result<(), Error> {
        match (self.depth, row) {
            (8, OutputRow::U8(bytes)) => {
                self.intake.check_next_row(y, bytes.len())?;
                if self.may_have_alpha {
                    self.encoder.write_row_u8(bytes).map_err(map_encode_error)?;
                } else if self.grayscale {
                    self.encoder
                        .write_row_gray_from_rgba_u8(bytes)
                        .map_err(map_encode_error)?;
                } else {
                    self.encoder
                        .write_row_rgb_from_rgba_u8(bytes)
                        .map_err(map_encode_error)?;
                }
                self.intake.advance_row(self.may_have_alpha);
                Ok(())
            }
            (16, OutputRow::U16(samples)) => {
                self.intake.check_next_row(y, samples.len())?;
                if self.may_have_alpha {
                    self.encoder
                        .write_row_u16(samples)
                        .map_err(map_encode_error)?;
                } else if self.grayscale {
                    self.encoder
                        .write_row_gray_from_rgba_u16(samples)
                        .map_err(map_encode_error)?;
                } else {
                    self.encoder
                        .write_row_rgb_from_rgba_u16(samples)
                        .map_err(map_encode_error)?;
                }
                self.intake.advance_row(self.may_have_alpha);
                Ok(())
            }
            _ => Err(Error::IncompleteOutput),
        }
    }

    pub(crate) fn finish(self) -> Result<(EncodedImage, bool), Error> {
        let Self {
            intake,
            encoder,
            may_have_alpha,
            ..
        } = self;
        intake.ensure_complete()?;
        let bytes = encoder.finish().map_err(map_encode_error)?;
        // Streaming O(width) encoder: no full output pixel frame materialized.
        Ok((
            EncodedImage::new(OutputFormat::Png, bytes, 0, true),
            may_have_alpha,
        ))
    }
}
