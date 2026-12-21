//! Errors returned by the experimental engine and decoder execution paths.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Error {
    InvalidDimensions,
    CoverAnchorRequiresCover,
    GeometryOverflow,
    OutOfBounds,
    UnknownNode,
    AllocationFailed,
    ThreadSpawnFailed,
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "used by test-only architecture experiments")
    )]
    InvalidPlaneStride,
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "used by test-only architecture experiments")
    )]
    InvalidPlaneDimensions,
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "used by test-only architecture experiments")
    )]
    InsufficientPlaneStorage,
    ChromaPhaseRequiresResampling,
    PixelFormatMismatch,
    SourceBindingMismatch,
    UnsupportedPixelOperation,
    BudgetExceeded {
        requested: usize,
        available: usize,
    },
    /// The encoded output is, or would become, larger than
    /// `max_output_bytes`: `needed` is its size when the encoder finished,
    /// or a lower bound when the writer stopped while writing.
    OutputLimitExceeded {
        needed: usize,
        limit: usize,
    },
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "used by test-only architecture experiments")
    )]
    Cancelled,
    CallerCancelled,
    DeadlineExceeded,
    // Constructed only when an optional real codec is enabled.
    #[allow(dead_code)]
    DecodeFailed,
    IncompleteDecoderOutput,
    NonFinitePixelSample,
    InvalidAlphaValue,
    InputPixelLimitExceeded {
        pixels: u64,
        limit: u64,
    },
    MetadataInputLimitExceeded {
        kind: &'static str,
        bytes: usize,
        limit: usize,
    },
    MalformedMetadata(&'static str),
    JpegScanLimitExceeded {
        limit: u32,
    },
    JxlFrameLimitExceeded {
        frames: usize,
        limit: usize,
    },
    ContradictoryColorSignals,
    /// The primary AVIF item cites a property marked essential that the
    /// container parser does not understand (ISO/IEC 23008-12 section
    /// 10.2.1): a well-formed file the engine cannot process faithfully.
    UnsupportedEssentialProperty([u8; 4]),
    UnsupportedImageTransform,
    AvifAlphaOrientationMismatch,
    InvalidEncodeOptions,
    /// A sink received fewer rows, or rows of another depth, than its plan.
    IncompleteOutput,
    /// An engine-internal invariant failed during planning, scheduling, or
    /// kernel dispatch (not caused by malformed input; issue #514).
    PlanInvariant,
    /// A request outside the admitted JPEG XL encoder profile (ADR-0039).
    UnsupportedEncoderProfile(&'static str),
    EncodeFailed,
    UnsupportedColorEncoding,
    /// A PQ or HLG transfer in the decoder's own color signal (ADR-0016
    /// rule 7); prints as [`Self::UnsupportedColorEncoding`].
    #[cfg_attr(
        not(any(feature = "jpeg-xl-read", feature = "icc")),
        allow(
            dead_code,
            reason = "constructed only by the JPEG XL adapters and the ICC stage"
        )
    )]
    HdrTransfer,
    /// The rendered-ICC policy, but the decoder reports no ICC profile;
    /// prints as [`Self::UnsupportedColorEncoding`].
    #[cfg(feature = "icc")]
    RenderedIccMissing,
    /// CICP evidence beside the rendered ICC profile that the rendered-ICC
    /// stage cannot reconcile with it; the reason names the conflict. ICC is
    /// never given precedence over CICP silently (ADR-0015 rule 4).
    #[cfg(feature = "icc")]
    CicpBesideIcc(&'static str),
    /// The rendered ICC profile's color space (gray or RGB) is not the one
    /// of the decoded channels: an RGB profile beside gray samples or a
    /// gray profile beside RGB samples. Neither is reinterpreted.
    #[cfg(feature = "icc")]
    IccColorSpaceMismatch,
    UnsupportedAlphaMode,
    /// Non-opaque alpha samples (`alpha < 255`) targeting an output format
    /// without an alpha channel (such as JPEG, ADR-0042 / ADR-0053).
    #[cfg_attr(
        all(not(test), not(feature = "jpeg-write")),
        allow(dead_code, reason = "constructed only by no-alpha output sinks")
    )]
    UnsupportedOutputAlpha,
    /// Animated input; only still images are decoded (no first-frame
    /// fallback).
    #[cfg_attr(
        not(any(
            feature = "webp-read",
            feature = "png-read",
            feature = "jpeg-xl-read",
            feature = "avif-read"
        )),
        allow(dead_code, reason = "constructed only by animated-format adapters")
    )]
    UnsupportedAnimation,
    /// A decoder or codec-wrapper refusal without a documented class (for
    /// example an unexpected decoder status or an oversized embedded
    /// profile); prints as [`Self::UnsupportedLayout`].
    #[allow(dead_code)]
    UnsupportedCodecLayout,
    /// A channel layout, sample format or YUV matrix outside the engine's
    /// contract: CMYK/YCCK, float or extra channels, constant-luminance
    /// BT.2020. (Gray is accepted since 2026-11-15.)
    #[cfg_attr(
        not(any(
            feature = "jpeg-read",
            feature = "jpeg-xl-read",
            feature = "avif-read",
            feature = "icc"
        )),
        allow(
            dead_code,
            reason = "constructed only by codec adapters and the ICC stage"
        )
    )]
    UnsupportedLayout,
}

/// One message for the color-encoding refusals that split by reason
/// (issue #212); tests and `docs/` pin its text.
const UNSUPPORTED_COLOR_ENCODING: &str = "linear-sRGB resize requires unambiguous full-range RGB sRGB CICP; ICC/unknown/HDR need a managed transform";

impl fmt::Display for Error {
    #[allow(clippy::too_many_lines)] // One message per variant.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDimensions => write!(f, "image dimensions must be nonzero"),
            Self::CoverAnchorRequiresCover => {
                write!(
                    f,
                    "a noncenter cover anchor requires cover fit and both dimensions"
                )
            }
            Self::GeometryOverflow => write!(f, "image geometry or byte count overflow"),
            Self::OutOfBounds => write!(f, "requested region is outside image bounds"),
            Self::UnknownNode => write!(f, "graph node does not exist"),
            Self::AllocationFailed => write!(f, "could not allocate the requested buffer"),
            Self::ThreadSpawnFailed => write!(f, "could not start an image processing worker"),
            Self::InvalidPlaneStride => write!(f, "plane stride is smaller than its active row"),
            Self::InvalidPlaneDimensions => {
                write!(f, "plane dimensions do not match sampling geometry")
            }
            Self::InsufficientPlaneStorage => {
                write!(f, "plane storage is shorter than its declared extent")
            }
            Self::ChromaPhaseRequiresResampling => {
                write!(f, "unaligned 4:2:0 crop requires chroma phase handling")
            }
            Self::PixelFormatMismatch => write!(
                f,
                "the requested executor does not support this pixel format"
            ),
            Self::SourceBindingMismatch => {
                write!(f, "the borrowed source does not match graph metadata")
            }
            Self::UnsupportedPixelOperation => write!(
                f,
                "the operation has no validated implementation for this pixel format"
            ),
            Self::BudgetExceeded {
                requested,
                available,
            } => write!(
                f,
                "managed buffer needs {requested} bytes with {available} bytes available"
            ),
            Self::OutputLimitExceeded { needed, limit } => write!(
                f,
                "encoded output exceeds max_output_bytes: it needs at least {needed} bytes, \
                 and the limit is {limit}"
            ),
            Self::Cancelled => write!(f, "processing was cancelled by the output sink"),
            Self::CallerCancelled => write!(f, "processing was cancelled by the caller"),
            Self::DeadlineExceeded => write!(f, "processing deadline expired"),
            Self::DecodeFailed => write!(f, "decoder rejected input or could not render it"),
            Self::NonFinitePixelSample => write!(f, "non-finite sample during resampling"),
            Self::InvalidEncodeOptions => {
                write!(f, "encoder settings or output dimensions are invalid")
            }
            Self::IncompleteOutput => write!(f, "output sink has not received every scanline"),
            Self::PlanInvariant => write!(f, "internal execution plan invariant failed"),
            Self::UnsupportedEncoderProfile(reason) => {
                write!(f, "JPEG XL encoder profile: {reason}")
            }
            Self::EncodeFailed => write!(f, "encoder failed"),
            Self::InputPixelLimitExceeded { pixels, limit } => {
                write!(
                    f,
                    "input has {pixels} pixels, exceeding the configured {limit} pixel limit"
                )
            }
            Self::MetadataInputLimitExceeded { kind, bytes, limit } => {
                write!(
                    f,
                    "input {kind} metadata is {bytes} bytes, exceeding the {limit}-byte cap"
                )
            }
            Self::MalformedMetadata(reason) => {
                write!(f, "malformed image metadata: {reason}")
            }
            Self::JpegScanLimitExceeded { limit } => {
                write!(f, "JPEG input exceeds the {limit}-scan limit")
            }
            Self::JxlFrameLimitExceeded { frames, limit } => {
                write!(
                    f,
                    "JPEG XL still image has {frames} frames, exceeding the {limit}-frame limit"
                )
            }
            Self::ContradictoryColorSignals => write!(
                f,
                "container color information contradicts the coded bitstream"
            ),
            Self::UnsupportedEssentialProperty(kind) => write!(
                f,
                "an essential container property is not supported: '{}'",
                kind.escape_ascii()
            ),
            Self::UnsupportedImageTransform => write!(
                f,
                "orientation, mirroring or clean-aperture transforms are not supported yet"
            ),
            Self::AvifAlphaOrientationMismatch => {
                f.write_str("AVIF alpha orientation does not match the primary color image")
            }
            Self::InvalidAlphaValue => {
                write!(f, "straight alpha must be finite and between zero and one")
            }
            Self::UnsupportedColorEncoding | Self::HdrTransfer => {
                f.write_str(UNSUPPORTED_COLOR_ENCODING)
            }
            #[cfg(feature = "icc")]
            Self::RenderedIccMissing => f.write_str(UNSUPPORTED_COLOR_ENCODING),
            #[cfg(feature = "icc")]
            Self::IccColorSpaceMismatch => write!(
                f,
                "the rendered ICC profile's color space does not match the decoded gray or color channels"
            ),
            #[cfg(feature = "icc")]
            Self::CicpBesideIcc(reason) => write!(
                f,
                "CICP beside the rendered ICC profile {reason}; the ICC profile is not given precedence over CICP automatically"
            ),
            Self::UnsupportedAlphaMode => write!(
                f,
                "the channel layout requires an explicit, compatible alpha-association mode"
            ),
            Self::UnsupportedOutputAlpha => write!(
                f,
                "the selected output format does not support non-opaque alpha samples"
            ),
            Self::UnsupportedAnimation => write!(
                f,
                "animated input is not supported; only still images are decoded"
            ),
            Self::IncompleteDecoderOutput => {
                write!(f, "decoder did not provide the complete output region")
            }
            Self::UnsupportedCodecLayout | Self::UnsupportedLayout => {
                write!(f, "decoder pixel or color layout is not supported")
            }
        }
    }
}

impl std::error::Error for Error {}
