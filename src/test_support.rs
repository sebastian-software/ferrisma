//! Shared test doubles and container builders for engine unit tests (#542).
#![allow(dead_code)]

use std::sync::Mutex;

use crate::pipeline::{
    EncodeError, EncodeRequest, EncodedImage, EncoderBackend, OutputFormat, RowEncoder,
};

/// Container builders shared with integration tests via `#[path]`.
#[path = "../tests/support/containers.rs"]
pub(crate) mod containers;

/// Discards encoded rows so reader and pipeline unit tests can run without a
/// compiled writer backend.
pub(crate) struct Discard;

struct DiscardRows;

impl EncoderBackend for Discard {
    fn format(&self) -> OutputFormat {
        OutputFormat::WebP
    }

    fn name(&self) -> &'static str {
        "test-discard"
    }

    fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        Ok(Box::new(DiscardRows))
    }
}

impl RowEncoder for DiscardRows {
    fn write_row(&mut self, _: u32, _: &[u8]) -> Result<(), EncodeError> {
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        Ok(EncodedImage::new(OutputFormat::WebP, Vec::new(), 0, false))
    }
}

/// Captures straight-alpha RGBA8 rows handed to the encoder backend.
pub(crate) struct Capture(Mutex<Vec<u8>>);

struct CaptureRows<'a>(&'a Mutex<Vec<u8>>);

impl Capture {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    pub(crate) fn into_rows(self) -> Vec<u8> {
        self.0.into_inner().unwrap()
    }
}

impl EncoderBackend for Capture {
    fn format(&self) -> OutputFormat {
        OutputFormat::WebP
    }

    fn name(&self) -> &'static str {
        "test-row-capture"
    }

    fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        self.0.lock().unwrap().clear();
        Ok(Box::new(CaptureRows(&self.0)))
    }
}

impl RowEncoder for CaptureRows<'_> {
    fn write_row(&mut self, _: u32, row: &[u8]) -> Result<(), EncodeError> {
        self.0.lock().unwrap().extend_from_slice(row);
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        Ok(EncodedImage::new(OutputFormat::WebP, Vec::new(), 0, false))
    }
}
