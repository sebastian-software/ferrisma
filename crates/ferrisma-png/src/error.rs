//! Typed errors for `ferrisma-png`.

use core::fmt;

/// Errors returned by PNG parsing, decoding, and encoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Malformed, truncated, or non-conformant PNG structure, CRC, or zlib stream.
    Malformed(&'static str),
    /// Animated PNG (`acTL` chunk); only still PNG images are decoded.
    Animation,
    /// Unknown critical chunk (first byte uppercase per ISO/IEC 15948 §5.4).
    UnsupportedCriticalChunk([u8; 4]),
    /// Declared image area exceeds the caller's pixel limit.
    PixelLimit { pixels: u64, limit: u64 },
    /// Embedded `iCCP` profile exceeds the reader's decompressed size cap.
    ProfileTooLarge,
    /// Encoded output exceeds `max_output_bytes`.
    OutputLimit { needed: usize, limit: usize },
    /// Invalid encoder configuration or dimensions.
    InvalidOptions(&'static str),
    /// Memory allocation failed.
    Allocation,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(detail) => write!(f, "malformed PNG: {detail}"),
            Self::Animation => write!(f, "animated PNG (acTL) is not supported"),
            Self::UnsupportedCriticalChunk(kind) => write!(
                f,
                "unsupported critical PNG chunk: '{}'",
                kind.escape_ascii()
            ),
            Self::PixelLimit { pixels, limit } => {
                write!(f, "PNG pixel count {pixels} exceeds limit {limit}")
            }
            Self::ProfileTooLarge => write!(f, "PNG iCCP profile exceeds reader size limit"),
            Self::OutputLimit { needed, limit } => {
                write!(
                    f,
                    "PNG output needs at least {needed} bytes (limit {limit})"
                )
            }
            Self::InvalidOptions(detail) => write!(f, "invalid PNG encoder options: {detail}"),
            Self::Allocation => write!(f, "PNG allocation failed"),
        }
    }
}

impl std::error::Error for Error {}

/// Error returned by callback-driven streaming decoders, preserving the
/// caller's callback error type directly (for example cancellation or memory
/// budget exhaustion).
#[derive(Debug)]
pub enum DecodeError<E> {
    /// Error from the PNG codec itself.
    Png(Error),
    /// Error returned by the caller's row sink or allocation callback.
    Callback(E),
}

impl<E> From<Error> for DecodeError<E> {
    fn from(error: Error) -> Self {
        Self::Png(error)
    }
}
