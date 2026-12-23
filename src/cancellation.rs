use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::decoder::{DecodeReport, DecodeSource, DecodedRow, DecoderInfo, RowConversion};
use crate::discarded::DiscardedSet;
use crate::error::Error;
use crate::geometry::{Rect, Size};
use crate::memory::MemoryBudget;
use crate::orientation::Orientation;

/// A shared cancellation signal for one or more transcoding requests.
/// Clones observe the same signal, which starts unset and stays set after
/// [`Self::cancel`] is called.
#[derive(Clone, Debug, Default)]
pub struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    /// Create a signal that has yet to be cancelled.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Request cancellation of every transcode using this signal.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Whether cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ProcessingControl<'a> {
    pub(crate) token: Option<&'a CancellationToken>,
    pub(crate) deadline: Option<Instant>,
}

impl<'a> ProcessingControl<'a> {
    pub(crate) fn check(self) -> Result<(), Error> {
        if self.token.is_some_and(CancellationToken::is_cancelled) {
            return Err(Error::CallerCancelled);
        }
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(Error::DeadlineExceeded);
        }
        Ok(())
    }

    pub(crate) fn wrap_source(
        self,
        source: Box<dyn DecodeSource + 'a>,
    ) -> Box<dyn DecodeSource + 'a> {
        if self.token.is_none() && self.deadline.is_none() {
            return source;
        }
        Box::new(ControlledSource {
            source,
            control: self,
        })
    }
}

struct ControlledSource<'a> {
    source: Box<dyn DecodeSource + 'a>,
    control: ProcessingControl<'a>,
}

impl DecodeSource for ControlledSource<'_> {
    fn info(&self) -> &DecoderInfo {
        self.source.info()
    }

    fn orientation(&self) -> Orientation {
        self.source.orientation()
    }

    fn metadata_orientation(&self) -> Orientation {
        self.source.metadata_orientation()
    }

    fn metadata_stored_size(&self) -> Size {
        self.source.metadata_stored_size()
    }

    fn defer_conversion(&mut self) -> Option<Arc<dyn RowConversion>> {
        self.source.defer_conversion()
    }

    fn prepare_conversion(
        &mut self,
        expected_pixels: u64,
        budget: &MemoryBudget,
    ) -> Result<(), Error> {
        self.source.prepare_conversion(expected_pixels, budget)
    }

    fn emit_linear_srgb(&mut self) -> Result<Option<crate::decoder::EncodeSrgbRow>, Error> {
        self.source.emit_linear_srgb()
    }

    fn set_decode_threads(&mut self, threads: usize) {
        self.source.set_decode_threads(threads);
    }

    fn set_orientation_threads(&mut self, threads: usize) {
        self.source.set_orientation_threads(threads);
    }

    fn has_transposing_orientation(&self) -> bool {
        self.source.has_transposing_orientation()
    }

    fn streams_rows(&self) -> bool {
        self.source.streams_rows()
    }

    fn discarded(&self) -> DiscardedSet {
        self.source.discarded()
    }

    fn has_embedded_icc(&self) -> bool {
        self.source.has_embedded_icc()
    }

    fn xmp_packet(
        &self,
        budget: &MemoryBudget,
    ) -> Result<Option<crate::decoder::XmpPacket<'_>>, Error> {
        self.source.xmp_packet(budget)
    }

    fn exif_packet(
        &self,
        budget: &MemoryBudget,
    ) -> Result<Option<crate::decoder::MetadataPacket<'_>>, Error> {
        self.source.exif_packet(budget)
    }

    fn metadata_xmp_packet(
        &self,
        budget: &MemoryBudget,
    ) -> Result<Option<crate::decoder::MetadataPacket<'_>>, Error> {
        self.source.metadata_xmp_packet(budget)
    }

    fn iptc_packet(
        &self,
        budget: &MemoryBudget,
    ) -> Result<Option<crate::decoder::MetadataPacket<'_>>, Error> {
        self.source.iptc_packet(budget)
    }

    fn has_extended_xmp(&self) -> bool {
        self.source.has_extended_xmp()
    }

    fn has_extra_exif_packets(&self) -> bool {
        self.source.has_extra_exif_packets()
    }

    fn has_extra_xmp_packets(&self) -> bool {
        self.source.has_extra_xmp_packets()
    }

    fn hdr_metadata(&self) -> crate::hdr::SourceHdrMetadata {
        self.source.hdr_metadata()
    }

    fn is_progressive_jpeg(&self) -> bool {
        self.source.is_progressive_jpeg()
    }

    fn set_downstream_headroom(&mut self, bytes: usize) {
        self.source.set_downstream_headroom(bytes);
    }

    fn read_region(
        &mut self,
        region: Rect,
        budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        let control = self.control;
        control.check()?;
        self.source.read_region(region, budget, &mut |y, row| {
            control.check()?;
            sink(y, row)
        })
    }
}
