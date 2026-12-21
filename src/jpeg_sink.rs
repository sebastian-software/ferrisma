//! Opt-in still JPEG output through the Ferrisma-owned `ferrisma-jpeg-enc`
//! crate (ADR-0053).

use ferrisma_jpeg_enc::{
    EncoderConfig, Error as JpegEncError, MAX_EXIF_PAYLOAD_BYTES, MAX_XMP_PAYLOAD_BYTES,
    ScanMode as CodecScanMode, StreamingEncoder, Subsampling as CodecSubsampling,
    quantized_block_bytes,
};

use crate::codecs::CodecFailure;
use crate::encoder_backend::{EncodedImage, FrameIntake};
use crate::error::Error;
use crate::geometry::Size;
use crate::memory::{ExternalReservation, MemoryBudget};
use crate::pipeline::{
    ChromaSubsampling, JpegOptions, JpegScanMode, OutputFormat, OutputSettings, ProcessingError,
    ProcessingErrorKind, TransformOptions,
};

// Unchanged ICC sRGB2014 profile (assets/icc/README.md) describing emitted sRGB8 samples.
const SRGB_ICC: &[u8] = include_bytes!("../assets/icc/sRGB2014.icc");

#[allow(
    clippy::needless_pass_by_value,
    reason = "used directly with Result::map_err across the JPEG sink"
)]
pub(crate) fn map_encode_error(error: JpegEncError) -> CodecFailure {
    match error {
        JpegEncError::OutputLimit { needed, limit } => CodecFailure::OutputLimit { needed, limit },
        JpegEncError::InvalidOptions(_) => CodecFailure::InvalidEncodeOptions,
        JpegEncError::Allocation => CodecFailure::Allocation,
        JpegEncError::AlphaNotSupported => CodecFailure::UnsupportedOutputAlpha,
        JpegEncError::IncompleteInput => CodecFailure::EncodeFailed,
    }
}

fn to_codec_subsampling(chroma: ChromaSubsampling) -> CodecSubsampling {
    match chroma {
        ChromaSubsampling::Yuv420 => CodecSubsampling::Yuv420,
        ChromaSubsampling::Yuv422 => CodecSubsampling::Yuv422,
        ChromaSubsampling::Yuv444 => CodecSubsampling::Yuv444,
    }
}

fn to_codec_scan_mode(mode: JpegScanMode) -> CodecScanMode {
    match mode {
        JpegScanMode::Baseline => CodecScanMode::Baseline,
        JpegScanMode::Progressive => CodecScanMode::Progressive,
    }
}

pub(crate) struct JpegSink {
    intake: FrameIntake,
    encoder: StreamingEncoder,
    block_bytes: usize,
    reservation: ExternalReservation,
    exif_written: bool,
    xmp_written: bool,
}

impl JpegSink {
    /// JPEG encoding is currently single-threaded (ADR-0053).
    pub(crate) const MAX_THREADS: usize = 1;

    /// Validate JPEG options before opening or decoding any input.
    pub(crate) fn validate(options: &TransformOptions) -> Result<(), ProcessingError> {
        let OutputSettings::Jpeg(jpeg) = options.output() else {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "JPEG sink requires OutputSettings::Jpeg",
            ));
        };
        Self::validate_options(jpeg)
    }

    pub(crate) fn validate_options(jpeg: &JpegOptions) -> Result<(), ProcessingError> {
        if jpeg.quality() == 0 || jpeg.quality() > 100 {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "JPEG quality must be in 1..=100",
            ));
        }
        Ok(())
    }

    pub(crate) fn new(
        size: Size,
        options: &TransformOptions,
        metadata: Option<&crate::metadata::SanitizedMetadata>,
        budget: &MemoryBudget,
    ) -> Result<Self, Error> {
        let OutputSettings::Jpeg(jpeg) = options.output() else {
            return Err(CodecFailure::InvalidEncodeOptions.into());
        };
        if size.width > u32::from(u16::MAX)
            || size.height > u32::from(u16::MAX)
            || jpeg.quality() == 0
            || jpeg.quality() > 100
            || options.max_output_bytes() == 0
        {
            return Err(CodecFailure::InvalidEncodeOptions.into());
        }

        let subsampling = to_codec_subsampling(jpeg.chroma());
        let scan_mode = to_codec_scan_mode(jpeg.scan_mode());
        let block_bytes = quantized_block_bytes(size.width, size.height, subsampling)
            .ok_or(Error::GeometryOverflow)?;
        let (h_y, v_y) = subsampling.luma_factors();
        let mcu_w = usize::from(h_y) * 8;
        let mcu_h = usize::from(v_y) * 8;
        let padded_width = usize::try_from(size.width)
            .map_err(|_| Error::GeometryOverflow)?
            .div_ceil(mcu_w)
            .checked_mul(mcu_w)
            .ok_or(Error::GeometryOverflow)?;
        let strip_bytes = padded_width
            .checked_mul(mcu_h)
            .and_then(|n| n.checked_mul(3))
            .ok_or(Error::GeometryOverflow)?;
        let reserve_bytes = block_bytes
            .checked_add(strip_bytes)
            .ok_or(Error::GeometryOverflow)?;
        let reservation = budget.reserve_external(reserve_bytes)?;

        // JPEG APP1 segments are bounded to 64 KiB (`65527` B TIFF EXIF, `65502` B XMP).
        // Payloads above those limits are omitted and reported as discarded (ADR-0042).
        let exif = metadata
            .and_then(|m| m.exif.as_deref())
            .filter(|b| !b.is_empty() && b.len() <= MAX_EXIF_PAYLOAD_BYTES);
        let xmp = metadata
            .and_then(|m| m.xmp.as_deref())
            .filter(|b| !b.is_empty() && b.len() <= MAX_XMP_PAYLOAD_BYTES);

        let intake = FrameIntake::new(size)?;
        let encoder = StreamingEncoder::new(EncoderConfig {
            width: size.width,
            height: size.height,
            quality: jpeg.quality(),
            subsampling,
            scan_mode,
            icc_profile: Some(SRGB_ICC),
            exif,
            xmp,
            max_output_bytes: options.max_output_bytes(),
        })
        .map_err(map_encode_error)?;

        Ok(Self {
            intake,
            encoder,
            block_bytes,
            reservation,
            exif_written: exif.is_some(),
            xmp_written: xmp.is_some(),
        })
    }

    pub(crate) fn write_row(&mut self, y: u32, bytes: &[u8]) -> Result<(), Error> {
        self.intake.check_next_row(y, bytes.len())?;
        self.encoder
            .write_row_rgba(bytes)
            .map_err(map_encode_error)?;
        self.intake.advance_row(false);
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<(EncodedImage, (bool, bool)), Error> {
        let Self {
            intake,
            encoder,
            block_bytes,
            reservation,
            exif_written,
            xmp_written,
        } = self;
        intake.ensure_complete()?;
        let bytes = encoder.finish().map_err(map_encode_error)?;
        drop(reservation);
        Ok((
            EncodedImage::new(OutputFormat::Jpeg, bytes, block_bytes, false),
            (exif_written, xmp_written),
        ))
    }
}
