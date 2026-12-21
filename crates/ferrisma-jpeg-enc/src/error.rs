//! Errors returned by [`crate::StreamingEncoder`].

use std::fmt;

/// Error returned when configuring or encoding a JPEG image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Invalid encoder dimensions, quality, metadata segment length, or row length.
    InvalidOptions(&'static str),
    /// Encoded output exceeded `max_output_bytes`.
    OutputLimit {
        /// Bytes needed (or lower bound reached before stopping).
        needed: usize,
        /// Caller-configured maximum byte count.
        limit: usize,
    },
    /// Memory allocation failed while reserving coefficient or output buffers.
    Allocation,
    /// Input RGBA stream contained at least one non-opaque pixel (`alpha < 255`),
    /// which JPEG cannot represent without silent compositing (ADR-0042).
    AlphaNotSupported,
    /// `finish` was called before all `height` scanlines were written.
    IncompleteInput,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidOptions(msg) => write!(f, "invalid JPEG encoder options: {msg}"),
            Self::OutputLimit { needed, limit } => write!(
                f,
                "JPEG output exceeds max_output_bytes: needs at least {needed} bytes (limit {limit})"
            ),
            Self::Allocation => f.write_str("JPEG encoder allocation failed"),
            Self::AlphaNotSupported => {
                f.write_str("JPEG output does not support non-opaque alpha samples")
            }
            Self::IncompleteInput => {
                f.write_str("JPEG encoder did not receive every scanline before finish")
            }
        }
    }
}

impl std::error::Error for Error {}
