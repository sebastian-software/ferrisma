//! A private, capability-reporting boundary between graph planning and codecs.
//! A requested ROI is NOT proof that the underlying codec avoided other work.
use crate::color::{AlphaMode, ColorEncoding, ImageSemantics};
use crate::color_contract::{ColorSignal, inspect_rendered_color};
use crate::error::Error;
use crate::geometry::{Rect, Size};
use crate::graph::{Graph, NodeId, NodeKind};
use crate::memory::MemoryBudget;
use crate::orientation::Orientation;
use crate::plan::plan_region;
use crate::surface::PixelFormat;

// Preserve the decoder module's import path while keeping channel meaning
// in the shared surface contract used by both graph and codec adapters.
pub(crate) use crate::surface::ChannelLayout;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SampleType {
    U8,
    F32,
}

// A no-codec build can validate region planning without a full-frame adapter.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodeAccess {
    /// Complete decoded frame required even if the sink needs only a crop.
    FullFrameFallback,
    /// Region requested through the codec API; actual skipped work is unknown.
    CodecRegionRequest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DecoderInfo {
    pub size: Size,
    pub layout: ChannelLayout,
    pub sample: SampleType,
    /// Significant bits of the emitted samples (color and alpha: the larger
    /// of the two), 1 to 16: what the output depth follows (ADR-0021,
    /// amendment of 2026-11-15). Float rows carry it too: a 10-bit AVIF
    /// arrives as `f32`, and its depth stays 10.
    pub depth: u8,
    pub access: DecodeAccess,
    /// Alpha association of emitted samples, not of the encoded bitstream.
    pub alpha: AlphaMode,
    /// Describes *emitted* samples. None means unknown, not assumed sRGB.
    pub rendered_icc: Option<Vec<u8>>,
    pub rendered_cicp: Option<[u8; 4]>,
}
impl DecoderInfo {
    /// Inspect actual emitted samples' profile evidence without copying ICC
    /// bytes; input-file tags must not be substituted after decoder conversion.
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "used by test-only architecture experiments")
    )]
    pub(crate) fn rendered_color_signal(&self) -> ColorSignal {
        inspect_rendered_color(self.rendered_icc.as_deref(), self.rendered_cicp)
    }

    pub(crate) fn semantics(&self) -> ImageSemantics {
        ImageSemantics {
            color: ColorEncoding::from_metadata(self.rendered_icc.as_deref(), self.rendered_cicp),
            alpha: self.alpha,
        }
    }

    pub(crate) fn pixel_format(&self) -> PixelFormat {
        match self.sample {
            SampleType::U8 => PixelFormat::InterleavedU8(self.layout),
            SampleType::F32 => PixelFormat::InterleavedF32(self.layout),
        }
    }
}

// Float rows are only constructed by the optional JPEG XL adapter.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) enum DecodedRow<'a> {
    U8(&'a [u8]),
    F32(&'a [f32]),
}
impl DecodedRow<'_> {
    pub(crate) fn len(self) -> usize {
        match self {
            Self::U8(r) => r.len(),
            Self::F32(r) => r.len(),
        }
    }
    pub(crate) fn sample_type(self) -> SampleType {
        match self {
            Self::U8(_) => SampleType::U8,
            Self::F32(_) => SampleType::F32,
        }
    }
}
/// A decoder work count that is either known exactly or only bounded from
/// below. An adapter reports `AtLeast` whenever the codec's internal skipping
/// is not observed: a cropped returned buffer is never evidence of an upper
/// bound (ADR-0012, ADR-0023).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WorkCount {
    /// The adapter controls or observes this amount of work exactly.
    Exact(u64),
    /// The codec did at least this much work; more is possible and unmeasured.
    AtLeast(u64),
}

impl WorkCount {
    /// The proven lower bound of the work.
    #[must_use]
    pub fn at_least(self) -> u64 {
        match self {
            Self::Exact(n) | Self::AtLeast(n) => n,
        }
    }
}

impl std::fmt::Display for WorkCount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exact(n) => write!(f, "{n}"),
            Self::AtLeast(n) => write!(f, ">={n}"),
        }
    }
}

/// What one codec call produced and which work it necessarily performed, in
/// stored (pre-orientation) coordinates. `request` and `codec_output` are
/// exact; `reconstructed_pixels` and `entropy_rows` are exact only where the
/// adapter can establish them, otherwise lower bounds derived from the codec
/// output and from work the format cannot skip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CodecWork {
    /// The rectangle whose samples the adapter delivers, in the codec's frame
    /// (stored order, or display order for decoders that orient themselves).
    /// Context the adapter adds to its own codec call is excluded, so it
    /// counts as overfetch.
    pub request: Rect,
    /// The rectangle of samples the codec wrote for the adapter, in the same
    /// frame. Its area minus `request`'s is the source overfetch.
    pub codec_output: Rect,
    /// Pixels the codec reconstructed (prediction or inverse transform,
    /// upsampling and color conversion), including discarded context rows.
    pub reconstructed_pixels: WorkCount,
    /// Stored rows whose compressed data the codec parsed.
    pub entropy_rows: WorkCount,
}

impl CodecWork {
    /// A codec that reconstructs the whole stored frame for every request.
    #[cfg_attr(
        not(any(feature = "png-read", feature = "jpeg-xl-read", feature = "avif-read")),
        allow(dead_code, reason = "used by the full-frame codec adapters")
    )]
    pub(crate) fn full_frame(request: Rect, size: Size) -> Self {
        Self {
            request,
            codec_output: Rect {
                x: 0,
                y: 0,
                width: size.width,
                height: size.height,
            },
            reconstructed_pixels: WorkCount::AtLeast(
                u64::from(size.width) * u64::from(size.height),
            ),
            entropy_rows: WorkCount::AtLeast(u64::from(size.height)),
        }
    }

    /// A source that emits exactly the requested samples and whose internal
    /// work beyond them is not observed (synthetic sources and ROI codecs).
    #[cfg(test)]
    pub(crate) fn region_at_least(request: Rect) -> Self {
        Self {
            request,
            codec_output: request,
            reconstructed_pixels: WorkCount::AtLeast(
                u64::from(request.width) * u64::from(request.height),
            ),
            entropy_rows: WorkCount::AtLeast(u64::from(request.height)),
        }
    }

    /// Codec output pixels beyond the request.
    pub(crate) fn overfetch_pixels(&self) -> u64 {
        let area = |r: Rect| u64::from(r.width) * u64::from(r.height);
        area(self.codec_output).saturating_sub(area(self.request))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DecodeReport {
    pub requested: Rect,
    pub access: DecodeAccess,
    pub rows: u64,
    pub output_sample_bytes: u64,
    /// Explicitly known, adapter-allocated full output frames.
    pub known_full_frame_buffers: u32,
    pub peak_engine_managed_bytes: usize,
    /// Codec-managed compressed data, render cache, and scratch are not capped.
    pub opaque_codec_memory_unbounded: bool,
    /// Engine-owned sample buffers materialized by source wrappers, such as
    /// the reorientation region (ADR-0019). Zero for plain decoders.
    pub engine_buffer_bytes: usize,
    /// Sample bytes that source wrappers copied between engine buffers, such
    /// as the reorientation's stored-region fill and upright gather. Zero for
    /// plain decoders.
    pub engine_copied_bytes: u64,
    /// The innermost codec call's request, output and work; wrappers keep it.
    pub work: CodecWork,
}

impl DecodeReport {
    /// Construct a report from a plain codec adapter (zero wrapper buffers or
    /// copies, unbounded opaque codec memory).
    #[cfg_attr(
        not(any(
            feature = "jpeg-read",
            feature = "webp-read",
            feature = "png-read",
            feature = "jpeg-xl-read",
            feature = "avif-read"
        )),
        allow(dead_code, reason = "used by codec decoder adapters")
    )]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_codec(
        requested: Rect,
        access: DecodeAccess,
        rows: u64,
        output_sample_bytes: u64,
        known_full_frame_buffers: u32,
        budget: &MemoryBudget,
        work: CodecWork,
    ) -> Self {
        Self {
            requested,
            access,
            rows,
            output_sample_bytes,
            known_full_frame_buffers,
            peak_engine_managed_bytes: budget.snapshot().peak,
            opaque_codec_memory_unbounded: true,
            engine_buffer_bytes: 0,
            engine_copied_bytes: 0,
            work,
        }
    }
}

/// A stateless per-row conversion that a source wrapper applies to every
/// row it emits, and that it can hand to the executor instead, so that the
/// conversion runs on the executor's workers rather than on the thread that
/// drives the decoder (ADR-0023). The converted row is what the wrapper's
/// `info()` describes; deferred rows have `input_sample()` and
/// `input_channels()` samples per pixel.
pub(crate) trait RowConversion: Send + Sync {
    /// Sample type of the rows the source emits once the conversion is
    /// deferred.
    fn input_sample(&self) -> SampleType;
    /// Interleaved samples per pixel of the deferred input rows (1–4).
    fn input_channels(&self) -> usize;
    /// Per-pixel `f32` scratch and intermediate converted-row lengths needed
    /// by [`Self::convert`]. Returns `(0, 0)` when
    /// [`Self::convert_to_linear_rgba`] handles every row directly without
    /// intermediate buffers.
    fn scratch_channels(&self) -> (usize, usize);
    /// Convert one deferred row directly into premultiplied linear-light sRGB
    /// RGBA (`4` `f32` per pixel, fourth lane `0.0` for opaque output).
    ///
    /// Returns `Ok(true)` if handled directly without touching scratch
    /// buffers, or `Ok(false)` to fall back to [`Self::convert`] followed by
    /// `linearize_row`.
    fn convert_to_linear_rgba(
        &self,
        _row: DecodedRow<'_>,
        _linear: &mut [f32],
        _kernels: &ferrisma_kernels::Kernels,
    ) -> Result<bool, Error> {
        Ok(false)
    }
    /// Convert one deferred row into `out` (`pixels * output_channels`), using
    /// `scratch` (`pixels * scratch_channels().0`) as working space.
    fn convert(
        &self,
        row: DecodedRow<'_>,
        scratch: &mut [f32],
        out: &mut [f32],
    ) -> Result<(), Error>;
}

/// Raw metadata bytes returned by [`DecodeSource`] metadata getters (ADR-0052):
/// borrowed directly from uncompressed container slices or owned in a budgeted
/// buffer when decompressed or assembled on demand (such as JXL `brob`, PNG
/// compressed `iTXt`, or multi-segment JPEG APP13).
pub(crate) enum MetadataPacket<'a> {
    #[cfg_attr(
        not(any(
            feature = "jpeg-read",
            feature = "webp-read",
            feature = "png-read",
            feature = "jpeg-xl-read",
            feature = "avif-read"
        )),
        allow(dead_code, reason = "constructed by codec adapters")
    )]
    Borrowed(&'a [u8]),
    #[cfg(any(feature = "jpeg-read", feature = "jpeg-xl-read", feature = "png-read"))]
    Owned(crate::memory::ManagedBuffer<u8>),
}

impl std::ops::Deref for MetadataPacket<'_> {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Borrowed(bytes) => bytes,
            #[cfg(any(feature = "jpeg-read", feature = "jpeg-xl-read", feature = "png-read"))]
            Self::Owned(buffer) => buffer.as_slice(),
        }
    }
}

/// XMP bytes returned by [`DecodeSource::xmp_packet`] (#546): borrowed
/// directly from uncompressed container metadata or owned in a budgeted buffer
/// when decompressed on demand (such as a JPEG XL `brob` box).
pub(crate) enum XmpPacket<'a> {
    #[cfg_attr(
        not(any(
            feature = "jpeg-read",
            feature = "webp-read",
            feature = "png-read",
            feature = "jpeg-xl-read",
            feature = "avif-read"
        )),
        allow(dead_code, reason = "constructed by codec adapters")
    )]
    Borrowed(&'a [u8]),
    #[cfg(any(feature = "jpeg-xl-read", feature = "png-read"))]
    Owned(crate::memory::ManagedBuffer<u8>),
}

impl std::ops::Deref for XmpPacket<'_> {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Borrowed(bytes) => bytes,
            #[cfg(any(feature = "jpeg-xl-read", feature = "png-read"))]
            Self::Owned(buffer) => buffer.as_slice(),
        }
    }
}

/// The encoding step that [`DecodeSource::emit_linear_srgb`] leaves out:
/// turns a linear row of the given channel count into the row the source
/// would have emitted, bit for bit, in place.
pub(crate) type EncodeSrgbRow = fn(&mut [f32], usize);

pub(crate) trait DecodeSource {
    fn info(&self) -> &DecoderInfo;
    /// How emitted (stored-order) samples must be reoriented for display.
    fn orientation(&self) -> Orientation {
        Orientation::IDENTITY
    }
    /// Original codestream orientation for mapping stored-coordinate metadata
    /// (such as IPTC XMP regions) into upright display coordinates.
    ///
    /// Equals [`Self::orientation`] for codecs whose decoded samples stay in
    /// stored order, and carries the codestream's pre-reorientation tag for
    /// decoders that already emit upright samples (such as JPEG XL).
    fn metadata_orientation(&self) -> Orientation {
        self.orientation()
    }
    /// Stored (pre-reorientation) pixel dimensions corresponding to
    /// [`Self::metadata_orientation`], used to convert pixel-unit stored
    /// metadata (such as IPTC `rbUnit="pixel"`) into normalized coordinates.
    fn metadata_stored_size(&self) -> Size {
        self.info().size
    }
    /// Stop applying this source's per-row conversion and return it; the
    /// caller then applies it to every row before using the row. Called
    /// before `read_region`. `None`, the default, means rows arrive
    /// converted.
    fn defer_conversion(&mut self) -> Option<std::sync::Arc<dyn RowConversion>> {
        None
    }
    /// Prepare any deferred conversion resources (such as ICC lookup tables)
    /// once all request, crop, depth, and encoder validations have passed.
    fn prepare_conversion(
        &mut self,
        _expected_pixels: u64,
        _budget: &MemoryBudget,
    ) -> Result<(), Error> {
        Ok(())
    }
    /// Ask a source whose rows are sRGB-encoded for linear sRGB rows instead,
    /// when it can leave out its own encoding step. `Some` means that the
    /// rows of the next `read_region` are linear, although [`Self::info`]
    /// still describes the encoded ones, and returns the step left out. Only
    /// a caller that linearizes the rows itself may ask, after
    /// [`Self::defer_conversion`] returned `None`.
    ///
    /// The step may only approximate the sRGB curve, so linearizing its result
    /// need not give the linear row back; `fast_execute` corrects the samples
    /// beyond `[-1, 1]`, where the difference is large. `Ok(None)` means that
    /// the source looked and has no such rows; a failure to look is an error.
    fn emit_linear_srgb(&mut self) -> Result<Option<EncodeSrgbRow>, Error> {
        Ok(None)
    }
    /// Allow the codec up to `threads` worker threads for its own decode.
    /// Called before `read_region`; the default ignores it. A source may use
    /// threads only where its emitted samples do not depend on the count.
    fn set_decode_threads(&mut self, _threads: usize) {}
    /// Limit any source-side orientation gather threads (ADR-0019, ADR-0023).
    /// Called by the parallel row executor before `read_region` so the gather
    /// does not spawn a nested thread pool alongside transform workers.
    fn set_orientation_threads(&mut self, _threads: usize) {}
    /// True when this source performs a transposing reorientation (EXIF 5–8)
    /// that benefits from parallel row gathering when sharing a thread budget.
    fn has_transposing_orientation(&self) -> bool {
        false
    }
    /// True when this source streams rows directly from a single-row decoder
    /// without holding a multi-row decoded buffer in `budget` while invoking
    /// `sink`. Orientation 2 (`flip_x` only) streams row-by-row only when this
    /// is true; frame-backed decoders keep the region-buffered copy so their
    /// decoded frame is released before downstream resize buffers are
    /// allocated (ADR-0019).
    fn streams_rows(&self) -> bool {
        false
    }
    /// What this source reads past and the output will not carry
    /// (ADR-0042 D2), known from the headers. Asked of the codec source
    /// before any wrapper; the default is nothing.
    fn discarded(&self) -> crate::discarded::DiscardedSet {
        crate::discarded::DiscardedSet::default()
    }
    /// True when the input file carried an embedded ICC profile (as distinct
    /// from a codec-synthesized profile such as libjxl's for non-CICP enum
    /// encodings). Normalization uses this once to record
    /// [`crate::discarded::Discarded::IccProfile`] (ADR-0042 D2, #545).
    fn has_embedded_icc(&self) -> bool {
        self.info().rendered_icc.is_some()
    }
    /// Raw XMP packet discovered during the adapter's single metadata walk,
    /// queried on demand by `Focus::Metadata` before wrapping (#546).
    /// Returns [`XmpPacket::Borrowed`] for uncompressed container slices and
    /// [`XmpPacket::Owned`] (accounted against `budget`) when a compressed box
    /// (such as JXL `brob`) is decompressed on demand.
    ///
    /// Returns `Err` on allocation or memory-budget failure (ADR-0042 D3) so
    /// resource exhaustion never silently changes the resolved crop.
    fn xmp_packet(&self, _budget: &MemoryBudget) -> Result<Option<XmpPacket<'_>>, Error> {
        Ok(None)
    }
    /// Raw EXIF payload (TIFF header with optional `Exif\0\0` prefix) queried
    /// only when [`crate::metadata::MetadataPolicy`] preserves metadata
    /// (ADR-0052). Queried before wrapping.
    fn exif_packet(&self, _budget: &MemoryBudget) -> Result<Option<MetadataPacket<'_>>, Error> {
        Ok(None)
    }
    /// Raw XMP packet queried for metadata preservation (ADR-0052). Unlike
    /// [`Self::xmp_packet`] (which allows best-effort center fallback for
    /// `Focus::Metadata`), compressed XMP errors or >1 MiB overflows fail
    /// closed here. Queried before wrapping.
    fn metadata_xmp_packet(
        &self,
        budget: &MemoryBudget,
    ) -> Result<Option<MetadataPacket<'_>>, Error> {
        Ok(self.xmp_packet(budget)?.map(|pkt| match pkt {
            XmpPacket::Borrowed(bytes) => MetadataPacket::Borrowed(bytes),
            #[cfg(any(feature = "jpeg-xl-read", feature = "png-read"))]
            XmpPacket::Owned(buf) => MetadataPacket::Owned(buf),
        }))
    }
    /// Raw JPEG APP13 (`Photoshop 3.0\0`) IPTC payload queried for attribution
    /// mapping into XMP when metadata preservation is enabled (ADR-0052).
    fn iptc_packet(&self, _budget: &MemoryBudget) -> Result<Option<MetadataPacket<'_>>, Error> {
        Ok(None)
    }
    /// True when the input carried JPEG Extended XMP chunks that are not
    /// reassembled into the preserved XMP packet (ADR-0042, ADR-0052).
    fn has_extended_xmp(&self) -> bool {
        false
    }
    /// True when the input carried additional EXIF blocks beyond the first
    /// captured packet (or an empty/unreadable EXIF block) that are not
    /// carried forward (ADR-0042, ADR-0052).
    fn has_extra_exif_packets(&self) -> bool {
        false
    }
    /// True when the input carried additional XMP blocks beyond the first
    /// captured packet (or an empty/unreadable XMP block) that are not
    /// carried forward (ADR-0042, ADR-0052).
    fn has_extra_xmp_packets(&self) -> bool {
        false
    }
    /// HDR container/codestream metadata read from the input header (AVIF
    /// `clli`/`mdcv`, JPEG XL `intensity_target`), queried before wrapping.
    fn hdr_metadata(&self) -> crate::hdr::SourceHdrMetadata {
        crate::hdr::SourceHdrMetadata::default()
    }
    /// True only for progressive JPEG streams, which retain a full-frame DCT
    /// coefficient array inside libjpeg (queried before wrapping for
    /// codec-internal memory estimation, ADR-0004).
    fn is_progressive_jpeg(&self) -> bool {
        false
    }
    /// Hint the minimum managed-memory working set (bytes) the downstream
    /// executor needs after `read_region` begins delivering callbacks, so a
    /// source with an adjustable pre-allocated window (such as `OrientedSource`'s
    /// parallel gather blocks) stops adding optional blocks before consuming
    /// downstream headroom, keeping budget admission strictly monotonic.
    fn set_downstream_headroom(&mut self, _bytes: usize) {}
    /// Borrows each output row only for the duration of the sink callback.
    fn read_region(
        &mut self,
        region: Rect,
        budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error>;
}

/// Crop-only graph execution through the existing backwards region planner.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "used by test-only architecture experiments")
)]
/// A separate transform executor is required before resizing these layouts.
pub(crate) fn execute_decoded(
    graph: &Graph,
    target: NodeId,
    source_node: NodeId,
    source: &mut dyn DecodeSource,
    output: Rect,
    budget: &MemoryBudget,
    mut sink: impl FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
) -> Result<DecodeReport, Error> {
    let steps = plan_region(graph, target, output)?;
    let first = steps.first().ok_or(Error::UnknownNode)?;
    let node = graph.node(first.node)?;
    let info = source.info();
    if first.node != source_node
        || node.kind != NodeKind::DecoderSource
        || node.size != info.size
        || node.format != info.pixel_format()
        || node.semantics != info.semantics()
    {
        return Err(Error::SourceBindingMismatch);
    }
    if steps.iter().skip(1).any(
        |step| !matches!(graph.node(step.node), Ok(n) if matches!(n.kind, NodeKind::Crop { .. })),
    ) {
        return Err(Error::UnsupportedPixelOperation);
    }
    let expected_samples =
        crate::geometry::row_samples(first.region.width, usize::from(info.layout.channels()))?;
    let expected_type = info.sample;
    let mut expected_y = first.region.y;
    let mut delivered = 0_u32;
    let report = source.read_region(first.region, budget, &mut |y, row| {
        if y != expected_y || row.len() != expected_samples || row.sample_type() != expected_type {
            return Err(Error::IncompleteDecoderOutput);
        }
        let output_y = output
            .y
            .checked_add(delivered)
            .ok_or(Error::GeometryOverflow)?;
        sink(output_y, row)?;
        delivered += 1;
        expected_y += 1;
        Ok(())
    })?;
    if delivered != output.height || report.rows != u64::from(delivered) {
        return Err(Error::IncompleteDecoderOutput);
    }
    Ok(report)
}
