//! Shared `EncoderBackend` test doubles for integration tests (#542).
#![allow(dead_code)]

use std::sync::Mutex;

use ferrisma::pipeline::{
    EncodeError, EncodeRequest, EncodedImage, EncoderBackend, OutputFormat, RowEncoder,
};

/// Discards encoded rows so reader and pipeline tests can run without a
/// compiled writer backend.
pub struct Discard;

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

#[derive(Default)]
struct CaptureState {
    rows: Vec<u8>,
    has_alpha: bool,
}

/// Captures the straight-alpha RGBA8 rows handed to the encoder and records
/// whether the request carried alpha.
pub struct Capture(Mutex<CaptureState>);

struct CaptureRows<'a>(&'a Mutex<CaptureState>);

impl Capture {
    pub fn new() -> Self {
        Self(Mutex::new(CaptureState::default()))
    }

    pub fn into_rows(self) -> Vec<u8> {
        self.0.into_inner().unwrap().rows
    }

    pub fn take_rows(&self) -> Vec<u8> {
        std::mem::take(&mut self.0.lock().unwrap().rows)
    }
}

impl Default for Capture {
    fn default() -> Self {
        Self::new()
    }
}

impl EncoderBackend for Capture {
    fn format(&self) -> OutputFormat {
        OutputFormat::WebP
    }

    fn name(&self) -> &'static str {
        "test-row-capture"
    }

    fn begin(&self, request: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        let mut state = self.0.lock().unwrap();
        state.rows.clear();
        state.has_alpha = request.has_alpha;
        Ok(Box::new(CaptureRows(&self.0)))
    }
}

impl RowEncoder for CaptureRows<'_> {
    fn write_row(&mut self, _: u32, row: &[u8]) -> Result<(), EncodeError> {
        self.0.lock().unwrap().rows.extend_from_slice(row);
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        Ok(EncodedImage::new(OutputFormat::WebP, Vec::new(), 0, false))
    }
}
