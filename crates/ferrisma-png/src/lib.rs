//! Ferrisma-owned streaming PNG (ISO/IEC 15948:2025, Third Edition) decoder
//! and encoder (ADR-0050).
//!
//! `unsafe` is denied across the crate root and permitted only in [`filter`]
//! for runtime-dispatched `core::arch` SIMD scanline filter/unfilter kernels
//! (zero inline assembly, bit-identical to scalar).

pub mod chunk;
pub mod decode;
pub mod encode;
pub mod error;
pub mod filter;

pub use chunk::{
    ColorType, Ihdr, InterlaceMethod, PNG_SIGNATURE, PngClli, PngMdcv, PngMetadata, PngXmp, Trns,
    parse_metadata,
};
pub use decode::{
    DecodedRow, InflateSinkError, OutputFormat, decode_adam7_rows, decode_streaming_rows,
    inflate_bounded, inflate_bounded_with,
};
pub use encode::{ColorSignal, EncoderConfig, PngCompression, PngFilter, StreamingEncoder};
pub use error::{DecodeError, Error};
