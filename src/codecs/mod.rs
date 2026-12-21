//! Optional codec adapters and the engine-internal [`CodecFailure`] vocabulary.
//!
//! Every decoder adapter (`src/codecs/{jpeg,webp,png,jxl,avif}.rs`) and built-in
//! encoder sink (`src/jxl_sink.rs`, `src/webp_sink.rs`, `src/png_sink.rs`,
//! `src/own_avif.rs`, `src/native_yuv.rs`) maps codec-crate errors only into
//! [`CodecFailure`], and
//! one [`From<CodecFailure>`] implementation assigns the engine [`Error`] (and
//! through it the public `ProcessingErrorKind` and `RefusalReason`, ADR-0042 D3
//! and ADR-0043 D3).
#[cfg(any(feature = "jpeg-read", feature = "webp-read", feature = "png-read"))]
pub(crate) mod exif;
#[cfg(feature = "jpeg-read")]
pub(crate) mod jpeg;
#[cfg(feature = "jpeg-xl-read")]
pub(crate) mod jxl;
#[cfg(feature = "jpeg-xl-read")]
mod jxl_container;
pub(crate) mod memory;

#[cfg(feature = "avif-read")]
pub(crate) mod avif;
#[cfg(feature = "avif-read")]
mod avif_meta;
#[cfg(feature = "png-read")]
pub(crate) mod png;
#[cfg(feature = "webp-read")]
pub(crate) mod webp;

use crate::error::Error;

/// Maximum embedded ICC profile size copied by codec readers before color
/// management runs (shared across WebP, PNG, JPEG XL, and AVIF; JPEG's APP2
/// format maximum of `255 * 65_519` bytes is strictly smaller; issue #518).
#[cfg(any(
    feature = "webp-read",
    feature = "png-read",
    all(test, feature = "avif-read")
))]
pub(crate) const MAX_ICC_BYTES: usize = 16 * 1024 * 1024;

/// Engine-internal vocabulary for failures originating in codec decoders,
/// container/header parsers, and built-in encoder sinks.
///
/// Adapters map codec-specific error types exhaustively into this enum rather
/// than choosing `Error` or `ProcessingErrorKind` independently, so the same
/// underlying failure produces the same public error kind and `RefusalReason`
/// across every format (ADR-0042 D3, ADR-0043 D3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodecFailure {
    /// A codec allocation or memory-manager cap failed.
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "jpeg-read",
                feature = "jpeg-write",
                feature = "webp-read",
                feature = "webp-write",
                feature = "png-read",
                feature = "png-write",
                feature = "jpeg-xl-read",
                feature = "jpeg-xl-write",
                feature = "avif-read",
                feature = "avif-write"
            ))
        ),
        allow(dead_code, reason = "constructed only when a codec adapter is enabled")
    )]
    Allocation,
    /// Starting a codec worker thread failed.
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "jpeg-read",
                feature = "jpeg-xl-read",
                feature = "jpeg-xl-write",
                feature = "avif-read"
            ))
        ),
        allow(dead_code, reason = "constructed only by multithreaded codec adapters")
    )]
    ThreadSpawn,
    /// Declared, rendered, or coded frame area exceeded `max_input_pixels`.
    #[cfg_attr(
        all(
            not(test),
            not(any(feature = "png-read", feature = "jpeg-xl-read", feature = "avif-read"))
        ),
        allow(
            dead_code,
            reason = "constructed only by pixel-bounded decoder adapters"
        )
    )]
    PixelLimit { pixels: u64, limit: u64 },
    /// Progressive JPEG exceeded the decoder's scan budget.
    #[cfg_attr(
        all(not(test), not(feature = "jpeg-read")),
        allow(dead_code, reason = "constructed only by the JPEG adapter")
    )]
    ScanLimit { limit: u32 },
    /// Still JPEG XL exceeded the decoder's internal frame/layer budget.
    #[cfg_attr(
        all(not(test), not(feature = "jpeg-xl-read")),
        allow(dead_code, reason = "constructed only by the JPEG XL reader")
    )]
    FrameLimit { frames: usize, limit: usize },
    /// Animated input; only still images are decoded (no first-frame fallback).
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "webp-read",
                feature = "png-read",
                feature = "jpeg-xl-read",
                feature = "avif-read"
            ))
        ),
        allow(dead_code, reason = "constructed only by animated-format adapters")
    )]
    Animation,
    /// An embedded ICC profile exceeded the reader's size cap before copy.
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "webp-read",
                feature = "png-read",
                feature = "jpeg-xl-read",
                feature = "avif-read"
            ))
        ),
        allow(
            dead_code,
            reason = "constructed only by adapters with an ICC reader cap"
        )
    )]
    ProfileTooLarge,
    /// Container or header color code points outside what the engine represents.
    #[cfg_attr(
        all(not(test), not(feature = "avif-read")),
        allow(dead_code, reason = "constructed only by the AVIF reader")
    )]
    UnsupportedColorEncoding,
    /// A PQ or HLG transfer function outside the active HDR policy.
    #[cfg_attr(
        all(not(test), not(feature = "jpeg-xl-read")),
        allow(dead_code, reason = "constructed only by the JPEG XL reader")
    )]
    HdrTransfer,
    /// Container color signaling contradicts the coded bitstream.
    #[cfg_attr(
        all(not(test), not(feature = "avif-read")),
        allow(dead_code, reason = "constructed only by the AVIF reader")
    )]
    ContradictoryColorSignals,
    /// An unsupported geometric transform (`clap`, `imir` before `irot`, or
    /// EXIF orientation outside 1..=8).
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "jpeg-read",
                feature = "webp-read",
                feature = "png-read",
                feature = "avif-read"
            ))
        ),
        allow(dead_code, reason = "constructed only by oriented decoder adapters")
    )]
    UnsupportedTransform,
    /// AVIF alpha auxiliary item orientation differs from the primary image.
    #[cfg_attr(
        all(not(test), not(feature = "avif-read")),
        allow(dead_code, reason = "constructed only by the AVIF reader")
    )]
    AlphaOrientationMismatch,
    /// Container marks an unknown property or critical chunk as essential on a consumed item.
    #[cfg_attr(
        all(not(test), not(any(feature = "avif-read", feature = "png-read"))),
        allow(dead_code, reason = "constructed only by the AVIF and PNG readers")
    )]
    UnsupportedEssentialProperty([u8; 4]),
    /// A documented unsupported channel layout, sample format, or YUV matrix
    /// (CMYK/YCCK, float or extra channels, constant-luminance BT.2020).
    #[cfg_attr(
        all(
            not(test),
            not(any(feature = "jpeg-read", feature = "jpeg-xl-read", feature = "avif-read"))
        ),
        allow(dead_code, reason = "constructed only by decoder adapters")
    )]
    UnsupportedLayout,
    /// A codec-level unsupported feature or output layout without a documented
    /// `RefusalReason` class.
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "jpeg-read",
                feature = "webp-read",
                feature = "jpeg-xl-read",
                feature = "avif-read"
            ))
        ),
        allow(dead_code, reason = "constructed only by decoder adapters")
    )]
    UnsupportedCodecLayout,
    /// Malformed, truncated, or otherwise undecodable bitstream or metadata.
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "jpeg-read",
                feature = "webp-read",
                feature = "png-read",
                feature = "jpeg-xl-read",
                feature = "avif-read"
            ))
        ),
        allow(dead_code, reason = "constructed only by decoder adapters")
    )]
    Malformed,
    /// Encoded output exceeded `max_output_bytes`.
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "jpeg-write",
                feature = "webp-write",
                feature = "png-read",
                feature = "png-write",
                feature = "jpeg-xl-write",
                feature = "avif-write"
            ))
        ),
        allow(dead_code, reason = "constructed only by built-in encoder sinks")
    )]
    OutputLimit { needed: usize, limit: usize },
    /// Encoder settings or output dimensions rejected by the codec or sink.
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "jpeg-write",
                feature = "webp-write",
                feature = "png-write",
                feature = "jpeg-xl-write",
                feature = "avif-write"
            ))
        ),
        allow(dead_code, reason = "constructed only by built-in encoder sinks")
    )]
    InvalidEncodeOptions,
    /// Non-opaque alpha samples targeting a format without alpha (such as JPEG).
    #[cfg_attr(
        all(not(test), not(feature = "jpeg-write")),
        allow(dead_code, reason = "constructed only by no-alpha encoder sinks")
    )]
    UnsupportedOutputAlpha,
    /// Request outside an admitted built-in encoder profile (for example
    /// JPEG XL effort, distance, or level-5 bounds; ADR-0039).
    #[cfg_attr(
        all(not(test), not(feature = "jpeg-xl-write")),
        allow(dead_code, reason = "constructed only by the JPEG XL sink")
    )]
    UnsupportedEncoderProfile(&'static str),
    /// Codec reported caller/callback cancellation.
    #[cfg_attr(
        all(not(test), not(feature = "webp-write")),
        allow(dead_code, reason = "constructed only by the WebP sink")
    )]
    Cancelled,
    /// Generic encoder or muxer failure not covered by a resource, limit, or
    /// options class.
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "jpeg-write",
                feature = "webp-write",
                feature = "png-write",
                feature = "jpeg-xl-write",
                feature = "avif-write"
            ))
        ),
        allow(dead_code, reason = "constructed only by built-in encoder sinks")
    )]
    EncodeFailed,
}

impl From<CodecFailure> for Error {
    fn from(failure: CodecFailure) -> Self {
        match failure {
            CodecFailure::Allocation => Self::AllocationFailed,
            CodecFailure::ThreadSpawn => Self::ThreadSpawnFailed,
            CodecFailure::PixelLimit { pixels, limit } => {
                Self::InputPixelLimitExceeded { pixels, limit }
            }
            CodecFailure::ScanLimit { limit } => Self::JpegScanLimitExceeded { limit },
            CodecFailure::FrameLimit { frames, limit } => {
                Self::JxlFrameLimitExceeded { frames, limit }
            }
            CodecFailure::Animation => Self::UnsupportedAnimation,
            CodecFailure::ProfileTooLarge | CodecFailure::UnsupportedColorEncoding => {
                Self::UnsupportedColorEncoding
            }
            CodecFailure::HdrTransfer => Self::HdrTransfer,
            CodecFailure::ContradictoryColorSignals => Self::ContradictoryColorSignals,
            CodecFailure::UnsupportedTransform => Self::UnsupportedImageTransform,
            CodecFailure::AlphaOrientationMismatch => Self::AvifAlphaOrientationMismatch,
            CodecFailure::UnsupportedEssentialProperty(kind) => {
                Self::UnsupportedEssentialProperty(kind)
            }
            CodecFailure::UnsupportedLayout => Self::UnsupportedLayout,
            CodecFailure::UnsupportedCodecLayout => Self::UnsupportedCodecLayout,
            CodecFailure::Malformed => Self::DecodeFailed,
            CodecFailure::OutputLimit { needed, limit } => {
                Self::OutputLimitExceeded { needed, limit }
            }
            CodecFailure::InvalidEncodeOptions => Self::InvalidEncodeOptions,
            CodecFailure::UnsupportedOutputAlpha => Self::UnsupportedOutputAlpha,
            CodecFailure::UnsupportedEncoderProfile(reason) => {
                Self::UnsupportedEncoderProfile(reason)
            }
            CodecFailure::Cancelled => Self::Cancelled,
            CodecFailure::EncodeFailed => Self::EncodeFailed,
        }
    }
}

#[cfg(any(test, feature = "avif-write"))]
impl CodecFailure {
    /// Convert a codec failure plus backend diagnostic text into an
    /// [`crate::encoder_backend::EncodeError`], deriving its [`EncodeErrorKind`]
    /// from the single central [`Error`] → [`ProcessingErrorKind`] mapping.
    pub(crate) fn into_encode_error(self, message: String) -> crate::encoder_backend::EncodeError {
        use crate::encoder_backend::{EncodeError, EncodeErrorKind};
        use crate::pipeline::{ProcessingError, ProcessingErrorKind};

        let kind = match ProcessingError::from(Error::from(self)).kind() {
            ProcessingErrorKind::InvalidOptions => EncodeErrorKind::InvalidOptions,
            ProcessingErrorKind::ResourceExhausted => EncodeErrorKind::ResourceExhausted,
            ProcessingErrorKind::OutputLimitExceeded => EncodeErrorKind::OutputLimitExceeded,
            _ => EncodeErrorKind::Failed,
        };
        EncodeError::new(kind, message)
    }
}

#[cfg(test)]
mod failure_tests {
    use super::CodecFailure;
    use crate::encoder_backend::EncodeErrorKind;
    use crate::error::Error;
    use crate::pipeline::{ProcessingError, ProcessingErrorKind, RefusalReason};

    #[allow(
        clippy::too_many_lines,
        reason = "exhaustive CodecFailure -> (Error, ProcessingErrorKind, Option<RefusalReason>) test oracle"
    )]
    fn expected_outcome(
        failure: CodecFailure,
    ) -> (Error, ProcessingErrorKind, Option<RefusalReason>) {
        match failure {
            CodecFailure::Allocation => (
                Error::AllocationFailed,
                ProcessingErrorKind::ResourceExhausted,
                None,
            ),
            CodecFailure::ThreadSpawn => (
                Error::ThreadSpawnFailed,
                ProcessingErrorKind::ResourceExhausted,
                None,
            ),
            CodecFailure::PixelLimit { pixels, limit } => (
                Error::InputPixelLimitExceeded { pixels, limit },
                ProcessingErrorKind::InputLimitExceeded,
                None,
            ),
            CodecFailure::ScanLimit { limit } => (
                Error::JpegScanLimitExceeded { limit },
                ProcessingErrorKind::InputLimitExceeded,
                None,
            ),
            CodecFailure::FrameLimit { frames, limit } => (
                Error::JxlFrameLimitExceeded { frames, limit },
                ProcessingErrorKind::InputLimitExceeded,
                None,
            ),
            CodecFailure::Animation => (
                Error::UnsupportedAnimation,
                ProcessingErrorKind::UnsupportedInput,
                Some(RefusalReason::Animation),
            ),
            CodecFailure::ProfileTooLarge | CodecFailure::UnsupportedColorEncoding => (
                Error::UnsupportedColorEncoding,
                ProcessingErrorKind::UnsupportedColor,
                None,
            ),
            CodecFailure::HdrTransfer => (
                Error::HdrTransfer,
                ProcessingErrorKind::UnsupportedColor,
                Some(RefusalReason::HdrTransfer),
            ),
            CodecFailure::ContradictoryColorSignals => (
                Error::ContradictoryColorSignals,
                ProcessingErrorKind::UnsupportedColor,
                Some(RefusalReason::ContradictoryColorSignals),
            ),
            CodecFailure::UnsupportedTransform => (
                Error::UnsupportedImageTransform,
                ProcessingErrorKind::UnsupportedInput,
                Some(RefusalReason::GeometricTransform),
            ),
            CodecFailure::AlphaOrientationMismatch => (
                Error::AvifAlphaOrientationMismatch,
                ProcessingErrorKind::UnsupportedInput,
                Some(RefusalReason::GeometricTransform),
            ),
            CodecFailure::UnsupportedEssentialProperty(kind) => (
                Error::UnsupportedEssentialProperty(kind),
                ProcessingErrorKind::UnsupportedInput,
                Some(RefusalReason::UnsupportedEssentialProperty),
            ),
            CodecFailure::UnsupportedLayout => (
                Error::UnsupportedLayout,
                ProcessingErrorKind::UnsupportedInput,
                Some(RefusalReason::UnsupportedLayout),
            ),
            CodecFailure::UnsupportedCodecLayout => (
                Error::UnsupportedCodecLayout,
                ProcessingErrorKind::UnsupportedInput,
                None,
            ),
            CodecFailure::Malformed => (
                Error::DecodeFailed,
                ProcessingErrorKind::MalformedInput,
                None,
            ),
            CodecFailure::OutputLimit { needed, limit } => (
                Error::OutputLimitExceeded { needed, limit },
                ProcessingErrorKind::OutputLimitExceeded,
                None,
            ),
            CodecFailure::InvalidEncodeOptions => (
                Error::InvalidEncodeOptions,
                ProcessingErrorKind::InvalidOptions,
                None,
            ),
            CodecFailure::UnsupportedOutputAlpha => (
                Error::UnsupportedOutputAlpha,
                ProcessingErrorKind::UnsupportedInput,
                Some(RefusalReason::UnsupportedOutputAlpha),
            ),
            CodecFailure::UnsupportedEncoderProfile(reason) => (
                Error::UnsupportedEncoderProfile(reason),
                ProcessingErrorKind::InvalidOptions,
                None,
            ),
            CodecFailure::Cancelled => (Error::Cancelled, ProcessingErrorKind::Cancelled, None),
            CodecFailure::EncodeFailed => {
                (Error::EncodeFailed, ProcessingErrorKind::EncodeFailed, None)
            }
        }
    }

    /// Exhaustive verification of the single `CodecFailure -> Error ->
    /// (ProcessingErrorKind, Option<RefusalReason>)` table (ADR-0042 D3,
    /// ADR-0043 D3). Adding a new `CodecFailure` variant without updating
    /// `expected_outcome` fails to compile.
    #[test]
    fn codec_failure_table_assigns_exact_error_kind_and_refusal_reason() {
        let cases = [
            CodecFailure::Allocation,
            CodecFailure::ThreadSpawn,
            CodecFailure::PixelLimit {
                pixels: 101,
                limit: 100,
            },
            CodecFailure::ScanLimit { limit: 100 },
            CodecFailure::FrameLimit {
                frames: 65,
                limit: 64,
            },
            CodecFailure::Animation,
            CodecFailure::ProfileTooLarge,
            CodecFailure::UnsupportedColorEncoding,
            CodecFailure::HdrTransfer,
            CodecFailure::ContradictoryColorSignals,
            CodecFailure::UnsupportedTransform,
            CodecFailure::AlphaOrientationMismatch,
            CodecFailure::UnsupportedEssentialProperty(*b"xyzw"),
            CodecFailure::UnsupportedLayout,
            CodecFailure::UnsupportedCodecLayout,
            CodecFailure::Malformed,
            CodecFailure::OutputLimit {
                needed: 17,
                limit: 16,
            },
            CodecFailure::InvalidEncodeOptions,
            CodecFailure::UnsupportedOutputAlpha,
            CodecFailure::UnsupportedEncoderProfile("test profile"),
            CodecFailure::Cancelled,
            CodecFailure::EncodeFailed,
        ];

        for failure in cases {
            let (expected_error, expected_kind, expected_reason) = expected_outcome(failure);
            let error = Error::from(failure);
            assert_eq!(error, expected_error, "{failure:?}");
            let public = ProcessingError::from(error);
            assert_eq!(
                (public.kind(), public.refusal_reason()),
                (expected_kind, expected_reason),
                "{failure:?}"
            );
        }
    }

    #[test]
    fn encode_error_bridge_derives_kind_from_central_mapping() {
        for (failure, expected_encode_kind, expected_public_kind) in [
            (
                CodecFailure::InvalidEncodeOptions,
                EncodeErrorKind::InvalidOptions,
                ProcessingErrorKind::InvalidOptions,
            ),
            (
                CodecFailure::Allocation,
                EncodeErrorKind::ResourceExhausted,
                ProcessingErrorKind::ResourceExhausted,
            ),
            (
                CodecFailure::ThreadSpawn,
                EncodeErrorKind::ResourceExhausted,
                ProcessingErrorKind::ResourceExhausted,
            ),
            (
                CodecFailure::OutputLimit {
                    needed: 17,
                    limit: 16,
                },
                EncodeErrorKind::OutputLimitExceeded,
                ProcessingErrorKind::OutputLimitExceeded,
            ),
            (
                CodecFailure::EncodeFailed,
                EncodeErrorKind::Failed,
                ProcessingErrorKind::EncodeFailed,
            ),
        ] {
            let encode_err = failure.into_encode_error("detail".to_owned());
            assert_eq!(encode_err.kind(), expected_encode_kind, "{failure:?}");
            let public = ProcessingError::from(encode_err);
            assert_eq!(
                (public.kind(), public.refusal_reason()),
                (expected_public_kind, None),
                "{failure:?}"
            );
        }
    }

    #[cfg(feature = "jpeg-read")]
    #[test]
    fn jpeg_adapter_maps_every_codec_error_variant() {
        use std::num::NonZeroU32;

        use ::jpeg::decode::{Error as JpegError, Message, StartError};
        use ::jpeg::jerror::J_MESSAGE_CODE;

        assert_eq!(
            super::jpeg::map_jpeg_error(JpegError::ThreadSpawn),
            CodecFailure::ThreadSpawn
        );
        assert_eq!(
            super::jpeg::map_jpeg_error(JpegError::Library(Message {
                code: J_MESSAGE_CODE::JERR_OUT_OF_MEMORY,
                text: "oom".to_owned(),
            })),
            CodecFailure::Allocation
        );
        assert_eq!(
            super::jpeg::map_jpeg_error(JpegError::Library(Message {
                code: J_MESSAGE_CODE::JERR_NO_SOI,
                text: "no soi".to_owned(),
            })),
            CodecFailure::Malformed
        );
        assert_eq!(
            super::jpeg::map_jpeg_error(JpegError::Warning(Message {
                code: J_MESSAGE_CODE::JWRN_HIT_MARKER,
                text: "warning".to_owned(),
            })),
            CodecFailure::Malformed
        );
        assert_eq!(
            super::jpeg::map_jpeg_error(JpegError::InvalidArgument("bad")),
            CodecFailure::Malformed
        );
        assert_eq!(
            super::jpeg::map_jpeg_start_error(StartError::ScanLimitExceeded {
                max_scans: NonZeroU32::new(100).unwrap(),
            }),
            CodecFailure::ScanLimit { limit: 100 }
        );
        assert_eq!(
            super::jpeg::map_jpeg_start_error(StartError::Decode(JpegError::ThreadSpawn)),
            CodecFailure::ThreadSpawn
        );
    }

    #[cfg(feature = "webp-read")]
    #[test]
    fn webp_adapter_maps_every_decode_error_variant() {
        use ::webp::api::decode::{ColorMode, DecodeError, Plane};

        assert_eq!(
            super::webp::map_decode_error(DecodeError::OutOfMemory),
            CodecFailure::Allocation
        );
        assert_eq!(
            super::webp::map_decode_error(DecodeError::UnsupportedFeature),
            CodecFailure::UnsupportedCodecLayout
        );
        for malformed in [
            DecodeError::InvalidParam,
            DecodeError::BitstreamError,
            DecodeError::Suspended,
            DecodeError::UserAbort,
            DecodeError::NotEnoughData,
            DecodeError::FrameFailed,
            DecodeError::InvalidCrop {
                left: 1,
                top: 1,
                width: 2,
                height: 2,
            },
            DecodeError::InvalidScale {
                width: 0,
                height: 0,
            },
            DecodeError::InvalidStride {
                plane: Plane::Rows,
                stride: 0,
            },
            DecodeError::BufferTooShort {
                plane: Plane::Rows,
                len: 0,
                needed: 16,
            },
            DecodeError::OutputMismatch {
                mode: ColorMode::Rgba,
            },
            DecodeError::InvalidParameter { name: "dithering" },
        ] {
            assert_eq!(
                super::webp::map_decode_error(malformed),
                CodecFailure::Malformed,
                "{malformed:?}"
            );
        }
    }

    #[cfg(feature = "jpeg-xl-read")]
    #[test]
    fn jxl_adapter_maps_every_decoder_error_variant() {
        use ferrisma_jxl_decoder::Error as JxlError;

        assert_eq!(
            super::jxl::map_inspect_error(JxlError::Unsupported),
            CodecFailure::UnsupportedLayout
        );
        assert_eq!(
            super::jxl::map_decode_error(JxlError::Unsupported),
            CodecFailure::UnsupportedCodecLayout
        );
        for (err, expected) in [
            (JxlError::ProfileTooLarge, CodecFailure::ProfileTooLarge),
            (JxlError::Animation, CodecFailure::Animation),
            (
                JxlError::PixelLimit {
                    pixels: 20,
                    limit: 10,
                },
                CodecFailure::PixelLimit {
                    pixels: 20,
                    limit: 10,
                },
            ),
            (
                JxlError::FrameLimit {
                    frames: 65,
                    limit: 64,
                },
                CodecFailure::FrameLimit {
                    frames: 65,
                    limit: 64,
                },
            ),
            (JxlError::BufferSize, CodecFailure::Malformed),
            (JxlError::Decode, CodecFailure::Malformed),
            (JxlError::Allocation, CodecFailure::Allocation),
            (JxlError::ThreadSpawn, CodecFailure::ThreadSpawn),
        ] {
            assert_eq!(super::jxl::map_inspect_error(err), expected, "{err:?}");
            assert_eq!(super::jxl::map_decode_error(err), expected, "{err:?}");
        }
    }

    #[cfg(feature = "avif-read")]
    #[test]
    fn avif_adapter_maps_every_reader_error_variant() {
        use ferrisma_avif_read::{ReadError, StrictReadError};

        for (err, expected) in [
            (ReadError::Allocation, CodecFailure::Allocation),
            (ReadError::ThreadSpawn, CodecFailure::ThreadSpawn),
            (ReadError::InvalidInput, CodecFailure::Malformed),
            (ReadError::OutputSize, CodecFailure::Malformed),
            (ReadError::Unsupported, CodecFailure::UnsupportedCodecLayout),
            (ReadError::ProfileTooLarge, CodecFailure::ProfileTooLarge),
            (ReadError::Animation, CodecFailure::Animation),
            (
                ReadError::PixelLimit {
                    pixels: 20,
                    limit: 10,
                },
                CodecFailure::PixelLimit {
                    pixels: 20,
                    limit: 10,
                },
            ),
        ] {
            assert_eq!(super::avif::map_read_error(err), expected, "{err:?}");
            assert_eq!(
                super::avif::map_strict_error(StrictReadError::Read(err)),
                expected,
                "{err:?}"
            );
        }
        assert_eq!(
            super::avif::map_strict_error(StrictReadError::AlphaOrientationMismatch),
            CodecFailure::AlphaOrientationMismatch
        );
        assert_eq!(
            super::avif::map_strict_error(StrictReadError::UnsupportedImageTransform),
            CodecFailure::UnsupportedTransform
        );
        assert_eq!(
            super::avif::map_strict_error(StrictReadError::UnsupportedEssentialProperty(*b"xyzw")),
            CodecFailure::UnsupportedEssentialProperty(*b"xyzw")
        );
    }

    #[cfg(feature = "webp-write")]
    #[test]
    fn webp_sink_maps_every_encode_and_mux_error() {
        use ::webp::api::encode::{EncodeError as WebpEncodeError, Plane};
        use ::webp::webp::mux::WebPMuxError;

        for (err, expected) in [
            (WebpEncodeError::OutOfMemory, CodecFailure::Allocation),
            (
                WebpEncodeError::BitstreamOutOfMemory,
                CodecFailure::Allocation,
            ),
            (
                WebpEncodeError::InvalidConfiguration,
                CodecFailure::InvalidEncodeOptions,
            ),
            (
                WebpEncodeError::InvalidParameter { name: "quality" },
                CodecFailure::InvalidEncodeOptions,
            ),
            (
                WebpEncodeError::InvalidDimensions {
                    width: 0,
                    height: 0,
                },
                CodecFailure::InvalidEncodeOptions,
            ),
            (
                WebpEncodeError::BadDimension,
                CodecFailure::InvalidEncodeOptions,
            ),
            (WebpEncodeError::UserAbort, CodecFailure::Cancelled),
            (WebpEncodeError::NullParameter, CodecFailure::EncodeFailed),
            (
                WebpEncodeError::Partition0Overflow,
                CodecFailure::EncodeFailed,
            ),
            (
                WebpEncodeError::PartitionOverflow,
                CodecFailure::EncodeFailed,
            ),
            (WebpEncodeError::BadWrite, CodecFailure::EncodeFailed),
            (WebpEncodeError::FileTooBig, CodecFailure::EncodeFailed),
            (WebpEncodeError::Unreported, CodecFailure::EncodeFailed),
            (
                WebpEncodeError::InvalidStride {
                    plane: Plane::Argb,
                    stride: 0,
                },
                CodecFailure::EncodeFailed,
            ),
            (
                WebpEncodeError::BufferTooShort {
                    plane: Plane::Argb,
                    len: 0,
                    needed: 16,
                },
                CodecFailure::EncodeFailed,
            ),
        ] {
            assert_eq!(crate::webp_sink::map_encode_error(err), expected, "{err:?}");
        }

        assert_eq!(
            crate::webp_sink::map_mux_error(WebPMuxError::WEBP_MUX_MEMORY_ERROR),
            CodecFailure::Allocation
        );
        for mux_err in [
            WebPMuxError::WEBP_MUX_INVALID_ARGUMENT,
            WebPMuxError::WEBP_MUX_BAD_DATA,
            WebPMuxError::WEBP_MUX_NOT_FOUND,
            WebPMuxError::WEBP_MUX_NOT_ENOUGH_DATA,
        ] {
            assert_eq!(
                crate::webp_sink::map_mux_error(mux_err),
                CodecFailure::EncodeFailed,
                "{mux_err:?}"
            );
        }
    }

    #[cfg(feature = "jpeg-xl-write")]
    #[test]
    fn jxl_sink_maps_every_bridge_error_variant() {
        use ferrisma_jxl_encoder::{Admission, Error as BridgeError, Stage};

        for (err, expected) in [
            (
                BridgeError::NotAdmitted(Admission::FrameProfile),
                CodecFailure::UnsupportedEncoderProfile("reason"),
            ),
            (
                BridgeError::OutputLimit { limit: 64 },
                CodecFailure::OutputLimit {
                    needed: 65,
                    limit: 64,
                },
            ),
            (BridgeError::OutOfMemory, CodecFailure::Allocation),
            (BridgeError::ThreadSpawn, CodecFailure::ThreadSpawn),
            (
                BridgeError::ApiUsage(Stage::AddFrame),
                CodecFailure::EncodeFailed,
            ),
            (BridgeError::Misuse("bad"), CodecFailure::EncodeFailed),
            (
                BridgeError::Failed(Stage::ProcessOutput),
                CodecFailure::EncodeFailed,
            ),
        ] {
            assert_eq!(
                crate::jxl_sink::map_bridge_error(err, "reason"),
                expected,
                "{err:?}"
            );
        }
    }

    #[cfg(feature = "png-read")]
    #[test]
    fn png_adapter_maps_every_codec_error_variant() {
        use ferrisma_png::Error as PngError;

        for (err, expected) in [
            (PngError::Malformed("bad"), CodecFailure::Malformed),
            (PngError::InvalidOptions("bad"), CodecFailure::Malformed),
            (PngError::Animation, CodecFailure::Animation),
            (
                PngError::UnsupportedCriticalChunk(*b"FOOo"),
                CodecFailure::UnsupportedEssentialProperty(*b"FOOo"),
            ),
            (
                PngError::PixelLimit {
                    pixels: 20,
                    limit: 10,
                },
                CodecFailure::PixelLimit {
                    pixels: 20,
                    limit: 10,
                },
            ),
            (PngError::ProfileTooLarge, CodecFailure::ProfileTooLarge),
            (
                PngError::OutputLimit {
                    needed: 17,
                    limit: 16,
                },
                CodecFailure::OutputLimit {
                    needed: 17,
                    limit: 16,
                },
            ),
            (PngError::Allocation, CodecFailure::Allocation),
        ] {
            assert_eq!(super::png::map_png_error(err), expected);
        }
    }

    #[cfg(feature = "jpeg-write")]
    #[test]
    fn jpeg_sink_maps_every_encode_error_variant() {
        use ferrisma_jpeg_enc::Error as JpegEncError;

        for (err, expected) in [
            (
                JpegEncError::OutputLimit {
                    needed: 17,
                    limit: 16,
                },
                CodecFailure::OutputLimit {
                    needed: 17,
                    limit: 16,
                },
            ),
            (
                JpegEncError::InvalidOptions("bad"),
                CodecFailure::InvalidEncodeOptions,
            ),
            (JpegEncError::Allocation, CodecFailure::Allocation),
            (
                JpegEncError::AlphaNotSupported,
                CodecFailure::UnsupportedOutputAlpha,
            ),
            (JpegEncError::IncompleteInput, CodecFailure::EncodeFailed),
        ] {
            assert_eq!(crate::jpeg_sink::map_encode_error(err), expected);
        }
    }

    #[cfg(feature = "png-write")]
    #[test]
    fn png_sink_maps_every_encode_error_variant() {
        use ferrisma_png::Error as PngError;

        for (err, expected) in [
            (
                PngError::OutputLimit {
                    needed: 17,
                    limit: 16,
                },
                CodecFailure::OutputLimit {
                    needed: 17,
                    limit: 16,
                },
            ),
            (
                PngError::InvalidOptions("bad"),
                CodecFailure::InvalidEncodeOptions,
            ),
            (PngError::Allocation, CodecFailure::Allocation),
            (PngError::Malformed("bad"), CodecFailure::EncodeFailed),
            (PngError::Animation, CodecFailure::EncodeFailed),
            (
                PngError::UnsupportedCriticalChunk(*b"FOOo"),
                CodecFailure::EncodeFailed,
            ),
            (
                PngError::PixelLimit {
                    pixels: 20,
                    limit: 10,
                },
                CodecFailure::EncodeFailed,
            ),
            (PngError::ProfileTooLarge, CodecFailure::EncodeFailed),
        ] {
            assert_eq!(crate::png_sink::map_encode_error(err), expected);
        }
    }

    #[cfg(feature = "avif-write")]
    #[test]
    fn avif_sink_maps_every_writer_error_kind() {
        use ferrisma_avif_write::{BoundedEncodeError, ErrorKind};

        assert_eq!(
            crate::own_avif::map_writer_error_kind(ErrorKind::InvalidOptions),
            CodecFailure::InvalidEncodeOptions
        );
        assert_eq!(
            crate::own_avif::map_writer_error_kind(ErrorKind::ResourceExhausted),
            CodecFailure::Allocation
        );
        assert_eq!(
            crate::own_avif::map_writer_error_kind(ErrorKind::Failed),
            CodecFailure::EncodeFailed
        );
        let limited =
            crate::own_avif::map_bounded_writer_error(BoundedEncodeError::OutputLimitExceeded {
                needed: 128,
                limit: 64,
            });
        assert_eq!(limited.kind(), EncodeErrorKind::OutputLimitExceeded);
        let public = ProcessingError::from(limited);
        assert_eq!(
            (public.kind(), public.refusal_reason()),
            (ProcessingErrorKind::OutputLimitExceeded, None)
        );
    }
}

#[cfg(test)]
#[cfg(any(
    feature = "jpeg-read",
    feature = "webp-read",
    feature = "png-read",
    feature = "jpeg-xl-read",
    feature = "avif-read"
))]
mod tests {
    use super::CodecFailure;
    use crate::error::Error;
    use crate::pipeline::{
        ImageFormat, InputProfilePolicy, OutputFormat, OutputGeometry, OutputSettings,
        ProcessingError, ProcessingErrorKind, Threads, TransformOptions, transcode_with,
    };
    use crate::test_support::Discard;

    /// Cross-format resource-failure parity (#491, #541, ADR-0042 D3, ADR-0043 D3):
    /// every compiled adapter maps both codec allocation failure and worker
    /// thread-spawn failure to `ResourceExhausted` with `refusal_reason() == None`,
    /// and every format reports an injected engine worker thread-spawn failure
    /// identically through `transcode_with`.
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "cross-format resource-failure parity covering all five decoder adapters"
    )]
    fn resource_failure_parity_across_adapters() {
        let mut cases: Vec<(&str, CodecFailure)> = Vec::new();
        #[cfg(feature = "jpeg-read")]
        {
            cases.push((
                "jpeg allocation",
                super::jpeg::map_jpeg_error(::jpeg::decode::Error::Library(
                    ::jpeg::decode::Message {
                        code: ::jpeg::jerror::J_MESSAGE_CODE::JERR_OUT_OF_MEMORY,
                        text: "Insufficient memory".to_owned(),
                    },
                )),
            ));
            cases.push((
                "jpeg thread spawn",
                super::jpeg::map_jpeg_error(::jpeg::decode::Error::ThreadSpawn),
            ));
        }
        #[cfg(feature = "webp-read")]
        {
            // libwebp uses `VP8_STATUS_OUT_OF_MEMORY` for both allocation
            // failures and worker thread creation failures (ADR-0042 D3).
            cases.push((
                "webp allocation / thread spawn",
                super::webp::map_decode_error(::webp::api::decode::DecodeError::OutOfMemory),
            ));
        }
        #[cfg(feature = "png-read")]
        {
            cases.push((
                "png allocation",
                super::png::map_png_error(ferrisma_png::Error::Allocation),
            ));
        }
        #[cfg(feature = "jpeg-xl-read")]
        {
            cases.push((
                "jxl allocation",
                super::jxl::map_decode_error(ferrisma_jxl_decoder::Error::Allocation),
            ));
            cases.push((
                "jxl thread spawn",
                super::jxl::map_decode_error(ferrisma_jxl_decoder::Error::ThreadSpawn),
            ));
        }
        #[cfg(feature = "avif-read")]
        {
            cases.push((
                "avif allocation",
                super::avif::map_read_error(ferrisma_avif_read::ReadError::Allocation),
            ));
            cases.push((
                "avif thread spawn",
                super::avif::map_read_error(ferrisma_avif_read::ReadError::ThreadSpawn),
            ));
        }
        assert_ne!(cases.len(), 0);
        for (label, failure) in cases {
            let public = ProcessingError::from(Error::from(failure));
            assert_eq!(
                (public.kind(), public.refusal_reason()),
                (ProcessingErrorKind::ResourceExhausted, None),
                "{label}"
            );
        }

        // End-to-end thread-spawn failure through `transcode_with` via the
        // crate-internal worker-spawn fault hook (`src/thread_spawn.rs`),
        // triggered identically across every compiled format by parallel
        // resampling at >= 2 transform threads on inputs with height >= 64
        // (`fast_execute::PARALLEL_MIN_ROWS`).
        #[cfg(feature = "png-read")]
        let png_bytes: Vec<u8> = {
            let mut enc = ferrisma_png::StreamingEncoder::new(ferrisma_png::EncoderConfig {
                width: 128,
                height: 128,
                color_type: ferrisma_png::ColorType::Truecolor,
                bit_depth: 8,
                compression: ferrisma_png::PngCompression::Fastest,
                filter: ferrisma_png::PngFilter::None,
                color: ferrisma_png::ColorSignal::Srgb,
                max_output_bytes: 1 << 20,
            })
            .unwrap();
            let row = vec![128_u8; 128 * 3];
            for _ in 0..128 {
                enc.write_row_u8(&row).unwrap();
            }
            enc.finish().unwrap()
        };
        let inputs: Vec<(&str, ImageFormat, &[u8])> = vec![
            #[cfg(feature = "jpeg-read")]
            (
                "paris-420.jpg",
                ImageFormat::Jpeg,
                include_bytes!("../../tests/fixtures/decoder-work/paris-420.jpg"),
            ),
            #[cfg(feature = "webp-read")]
            (
                "reference-lossy.webp",
                ImageFormat::WebP,
                include_bytes!("../../tests/fixtures/webp/reference-lossy.webp"),
            ),
            #[cfg(feature = "png-read")]
            ("synthetic-64x64.png", ImageFormat::Png, &png_bytes),
            #[cfg(feature = "jpeg-xl-read")]
            (
                "rgb-300x260.jxl",
                ImageFormat::JpegXl,
                include_bytes!("../../tests/fixtures/jxl-lossless/rgb-300x260.jxl"),
            ),
            #[cfg(feature = "avif-read")]
            (
                "colors_sdr_srgb.avif",
                ImageFormat::Avif,
                include_bytes!(
                    "../../codecs/libavif-rs/upstream/libavif/tests/data/colors_sdr_srgb.avif"
                ),
            ),
        ];
        let options = TransformOptions::new(OutputGeometry::Exact {
            width: 64,
            height: 64,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_transform_threads(Threads::Count(std::num::NonZeroUsize::new(2).unwrap()));
        for (name, format, bytes) in inputs {
            let _guard = crate::thread_spawn::fail_after(0);
            let error = transcode_with(bytes, format, &options, &Discard)
                .expect_err("injected thread spawn failure must fail closed");
            assert_eq!(
                (error.kind(), error.refusal_reason()),
                (ProcessingErrorKind::ResourceExhausted, None),
                "{name} ({format:?})"
            );
        }
    }
}
