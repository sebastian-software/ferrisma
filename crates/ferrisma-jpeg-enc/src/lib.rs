//! Ferrisma-owned pure-Rust ITU-T.81 / JFIF 1.01 still JPEG encoder (ADR-0053).
//!
//! `unsafe` is denied across the crate root and permitted only in [`simd`] for
//! runtime-dispatched `core::arch` SIMD kernels (`NEON` on `AArch64`;
//! `SSE2`/`AVX2` on x86-64 via `ferrisma-simd`, zero inline assembly,
//! bit-identical to the scalar reference).

pub(crate) mod bitstream;
pub mod color;
pub mod dct;
pub mod encode;
pub mod error;
pub mod huffman;
pub mod simd;
pub mod tables;

pub use encode::{
    EncoderConfig, MAX_EXIF_PAYLOAD_BYTES, MAX_XMP_PAYLOAD_BYTES, ScanMode, StreamingEncoder,
    Subsampling, quantized_block_bytes,
};
pub use error::Error;
