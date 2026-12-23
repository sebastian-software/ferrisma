//! Still JPEG XL output through the workspace libjxl-rs encoder (ADR-0039).
//!
//! Two admitted profiles, selected by [`JpegXlOptions`]:
//!
//! - **Lossless:** the port's public encoder API through the safe
//!   `ferrisma-jxl-encoder` bridge (`encode_lossless`): libjxl's own
//!   lossless setting at effort 2 (Modular, raw codestream, enum sRGB
//!   without ICC, 8-bit RGB with optional unassociated 8-bit alpha) with the
//!   **default buffering**, so that more than 8 groups take the original's
//!   chunked encode (`EncodeFrameStreaming`, one 2048x2048 DC group at a time;
//!   issue #223, ADR-0039 2026-11-15). Its bytes are the original's default
//!   `cjxl -d 0 -e 2 -x color_space=RGB_D65_SRG_Rel_SRG` (issue #249;
//!   `jxl_output_tests` compares them). Until 2026-11-15 the sink used the
//!   port's fixed one-shot `LosslessThunderConfig`, the `--buffering=0`
//!   bytes; at most 8 groups both are the same file. Groups can encode in
//!   parallel; the bytes do not depend on the thread count.
//! - **Lossy:** the port's public encoder API through the safe
//!   `ferrisma-jxl-encoder` bridge: `VarDCT` in XYB at effort 7, distance
//!   0.05 to below 3.0, patches off, 8-bit RGB with enum sRGB and, when any
//!   alpha sample is below 255, one straight 8-bit alpha channel coded
//!   losslessly; one frame, raw codestream, with optional parallel tiles and
//!   groups. The result equals
//!   `cjxl --patches=0 -e 7 -d <distance> -x color_space=RGB_D65_SRG_Rel_SRG`
//!   on the finished rows (byte-identical with pinned libjxl in the port's
//!   own oracle tests; the color hint selects the relative rendering intent
//!   that `JxlColorEncodingSetToSRGB` signals, ADR-0039 2026-11-15).
//!
//! Patches are always off in lossy mode (ADR-0039): the port does not encode
//! the patch reference frame yet, and with the search off every image encodes
//! deterministically, without a content-dependent retry. Fully opaque alpha
//! is omitted by this sink in both modes before the encoder sees it; the
//! encoder's own opaque-alpha stripping is not relied on. Every request
//! outside the admitted profiles is rejected with a typed error instead of
//! falling back; alpha is never dropped silently.

use ferrisma_jxl_encoder as bridge;
use jxl::jxl::enc_frame::{LosslessSampleDepth, LosslessThunderConfig};

use crate::codecs::CodecFailure;
use crate::encoder_backend::{EncodedImage, FrameIntake};
use crate::error::Error;
use crate::geometry::Size;
use crate::memory::{ExternalReservation, ManagedBuffer, MemoryBudget};
use crate::output_depth::OutputRow;

/// Bytes of one frame sample: 1 at 8 bits, 2 (`u16`) above.
#[cfg(test)]
fn sample_bytes(depth: u8) -> usize {
    if depth > 8 { 2 } else { 1 }
}
use crate::pipeline::{JpegXlOptions, OutputFormat, OutputSettings, TransformOptions};

/// Level 5 dimension and area limits (ISO/IEC 18181-2, Annex A). The raw
/// codestream carries no `jxll` level box, so admitted images must also fit
/// the default level a decoder assumes.
const MAX_LEVEL5_DIMENSION: usize = 1 << 18;
const MAX_LEVEL5_PIXELS: usize = 1 << 28;

/// Pixels of one DC group (2048x2048), the unit the streaming encoder works
/// on one at a time.
const DC_GROUP_PIXELS: usize = 2048 * 2048;

/// The measured peak memory of one encode through the bridge, the call this
/// sink makes, as an upper envelope in bytes (ADR-0004, ADR-0042 D3;
/// issue #223). Source: `docs/benchmarks/v1.0-jxl-encoder-memory-2026-11-16.md`:
/// the maximum resident set size of a fresh process (one at a time; runs
/// whose footprint showed compressed or swapped pages repeated) that holds
/// what this sink holds, its frame of four samples per pixel (compacted in
/// place to three when opaque), and calls the bridge as [`JxlSink::finish`]
/// does, on macOS `AArch64`, for a photograph, a 16-bit photograph and
/// uniform noise (the content that compresses worst) from 0.49 to 24 MP,
/// lossless and at lossy distances 0.05, 1.0 and 2.9, plus the records of
/// 2026-11-15. Every recorded peak is at least 10 % below the model
/// (`jxl_output_tests::model_covers_every_measured_peak_with_margin`). The
/// frame is part of the peak; the codec reservation is the peak minus the
/// frame. It is not a bound for other hosts or allocators.
///
/// Peak resident memory is not the live heap: the allocator keeps memory
/// that was freed, so the peak varies between runs of the same encode by up
/// to about 7 % and depends on the shape of the DC groups, which is why
/// the second DC group has a term of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PeakModel {
    /// Bytes that do not scale with the image: process, allocator and the
    /// encoder's fixed tables (they dominate below a megapixel).
    pub(crate) constant: usize,
    /// One-shot path (at most 8 groups of 256x256, where the original does
    /// not stream): bytes per pixel of everything else.
    pub(crate) one_shot: usize,
    /// Streaming path (more than 8 groups): bytes per pixel of the whole
    /// frame, the buffers that live through the whole encode: this sink's
    /// frame, the encoder's copy of it (`JxlEncoderAddImageFrame`), the
    /// frame-wide DC-resolution and section data, and the encoded output.
    /// Fitted as the steepest measured slope above two DC groups, of the
    /// peaks or of the live heap, whichever is larger.
    pub(crate) frame: usize,
    /// Streaming: bytes per pixel of the first DC group (the frame if it is
    /// smaller), the working set the encoder allocates for the one DC group
    /// it encodes at a time.
    pub(crate) dc_group: usize,
    /// Streaming: bytes per pixel of the second DC group (the pixels beyond
    /// the first, at most one DC group): resident memory the allocator kept
    /// from the first group's working set while the second group, usually
    /// of another shape, allocated its own. Later groups reuse what the
    /// first two left, so the term stops after one DC group. The model of
    /// 2026-11-15 had no such term and was up to 10 % below measured
    /// 12.2 MP RGBA peaks.
    pub(crate) retained: usize,
}

impl PeakModel {
    /// The modeled peak for a `width` x `height` frame on the streaming or
    /// the one-shot path.
    fn peak_bytes(&self, width: usize, height: usize, streams: bool) -> Result<usize, Error> {
        let pixels = width.checked_mul(height).ok_or(Error::GeometryOverflow)?;
        let term =
            |count: usize, bytes: usize| count.checked_mul(bytes).ok_or(Error::GeometryOverflow);
        let scaled = if streams {
            let first = pixels.min(DC_GROUP_PIXELS);
            let second = pixels.saturating_sub(DC_GROUP_PIXELS).min(DC_GROUP_PIXELS);
            term(pixels, self.frame)?
                .checked_add(term(first, self.dc_group)?)
                .and_then(|sum| sum.checked_add(term(second, self.retained).ok()?))
                .ok_or(Error::GeometryOverflow)?
        } else {
            term(pixels, self.one_shot)?
        };
        scaled
            .checked_add(self.constant)
            .ok_or(Error::GeometryOverflow)
    }
}

/// The lossless model (effort 2, the default buffering), indexed
/// `[depth above 8 bits][alpha]`. Above 8 bits the samples are `u16` (the
/// widest token and plane case, measured at 16 bits) and cover 9 to 15 bits,
/// whose buffers are the same.
pub(crate) const LOSSLESS_PEAK: [[PeakModel; 2]; 2] = [
    [
        PeakModel {
            constant: 12 << 20,
            one_shot: 87,
            frame: 14,
            dc_group: 51,
            retained: 38,
        },
        PeakModel {
            constant: 12 << 20,
            one_shot: 119,
            frame: 16,
            dc_group: 69,
            retained: 67,
        },
    ],
    [
        PeakModel {
            constant: 12 << 20,
            one_shot: 111,
            frame: 24,
            dc_group: 58,
            retained: 56,
        },
        PeakModel {
            constant: 12 << 20,
            one_shot: 135,
            frame: 34,
            dc_group: 71,
            retained: 69,
        },
    ],
];

/// The lossy model (`VarDCT` at effort 7, patches off, any admitted
/// distance; the measured worst of 0.05, 1.0 and 2.9), indexed like
/// [`LOSSLESS_PEAK`]. It replaces the bridge's source-derived estimate
/// (`ferrisma_jxl_encoder::estimated_codec_bytes`), which covered less than a
/// tenth of the measured peak of a 4 MP frame: it counted one 256x256 group's
/// buffers where the encoder works on a whole DC group, and no tokens,
/// histograms or allocator retention.
pub(crate) const LOSSY_PEAK: [[PeakModel; 2]; 2] = [
    [
        PeakModel {
            constant: 20 << 20,
            one_shot: 100,
            frame: 9,
            dc_group: 102,
            retained: 62,
        },
        PeakModel {
            constant: 20 << 20,
            one_shot: 143,
            frame: 11,
            dc_group: 114,
            retained: 70,
        },
    ],
    [
        PeakModel {
            constant: 20 << 20,
            one_shot: 103,
            frame: 16,
            dc_group: 103,
            retained: 63,
        },
        PeakModel {
            constant: 20 << 20,
            one_shot: 143,
            frame: 25,
            dc_group: 114,
            retained: 70,
        },
    ],
];

/// The model for this request: mode, alpha and depth.
pub(crate) fn peak_model(lossless: bool, alpha: bool, depth: u8) -> PeakModel {
    let table = if lossless {
        &LOSSLESS_PEAK
    } else {
        &LOSSY_PEAK
    };
    table[usize::from(depth > 8)][usize::from(alpha)]
}

/// The engine's frame: `channels` samples per pixel (3 when the input is known
/// opaque, 4 when it may carry alpha), 1 or 2 bytes each.
#[cfg(test)]
pub(crate) fn frame_bytes(
    width: usize,
    height: usize,
    channels: usize,
    depth: u8,
) -> Result<usize, Error> {
    width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(channels.checked_mul(sample_bytes(depth))?))
        .ok_or(Error::GeometryOverflow)
}

/// The modeled peak minus this sink's frame (reserved when the sink is
/// created): what the codec reservation must cover. The bridge decides
/// whether the frame streams ([`bridge::ImageInfo::streaming`]), so the
/// model follows the encoder's own mode switch.
fn codec_reservation_bytes(
    lossless: bool,
    width: usize,
    height: usize,
    alpha: bool,
    depth: u8,
    sink_frame_bytes: usize,
) -> Result<usize, Error> {
    let streams = bridge_image(width, height, alpha, depth)?.streaming();
    let peak = peak_model(lossless, alpha, depth).peak_bytes(width, height, streams)?;
    Ok(peak.saturating_sub(sink_frame_bytes))
}

/// The budget reservation for the lossless codec, on top of `sink_frame_bytes`
/// (the engine's RGB or RGBA input frame, reserved when the sink is created):
/// the measured-peak model [`LOSSLESS_PEAK`] minus that frame. For one-shot
/// frames the planes known from the source path (`known_codec_frame_bytes`)
/// stay a floor.
pub(crate) fn lossless_codec_reservation_bytes_for_frame(
    width: usize,
    height: usize,
    alpha: bool,
    depth: u8,
    sink_frame_bytes: usize,
) -> Result<usize, Error> {
    let measured = codec_reservation_bytes(true, width, height, alpha, depth, sink_frame_bytes)?;
    if bridge_image(width, height, alpha, depth)?.streaming() {
        Ok(measured)
    } else {
        Ok(measured.max(known_codec_frame_bytes(width, height, alpha)?))
    }
}

/// The budget reservation for the lossless codec with a 4-channel RGBA input
/// frame (4 B/px at 8 bits, 8 B/px above), as held by the 2026-11-16 memory
/// probe.
#[cfg(test)]
pub(crate) fn lossless_codec_reservation_bytes(
    width: usize,
    height: usize,
    alpha: bool,
    depth: u8,
) -> Result<usize, Error> {
    lossless_codec_reservation_bytes_for_frame(
        width,
        height,
        alpha,
        depth,
        frame_bytes(width, height, 4, depth)?,
    )
}

/// The budget reservation for the lossy codec, on top of `sink_frame_bytes`:
/// the measured-peak model [`LOSSY_PEAK`] minus that frame.
pub(crate) fn lossy_codec_reservation_bytes_for_frame(
    width: usize,
    height: usize,
    alpha: bool,
    depth: u8,
    sink_frame_bytes: usize,
) -> Result<usize, Error> {
    codec_reservation_bytes(false, width, height, alpha, depth, sink_frame_bytes)
}

/// The budget reservation for the lossy codec with a 4-channel RGBA input
/// frame (4 B/px at 8 bits, 8 B/px above), as held by the 2026-11-16 memory
/// probe.
#[cfg(test)]
pub(crate) fn lossy_codec_reservation_bytes(
    width: usize,
    height: usize,
    alpha: bool,
    depth: u8,
) -> Result<usize, Error> {
    lossy_codec_reservation_bytes_for_frame(
        width,
        height,
        alpha,
        depth,
        frame_bytes(width, height, 4, depth)?,
    )
}

/// Codec-allocated planes that exist at the same time as the input frame in
/// the admitted lossless one-shot path (`ComputeEncodingData` and
/// `compute_encoding_data_lossless_thunder` in the port): an `Image3<f32>`
/// color frame padded to whole 8x8 blocks, one `f32` plane per extra
/// channel, and the Modular `i32` channels of every color and alpha plane.
/// This is a lower bound from the source path: row padding, Modular
/// transforms, tree learning and tokens are not in it. It is the floor of
/// `lossless_codec_reservation_bytes` on the one-shot path, no longer the
/// reservation itself (issue #223: about 28 B/px reserved against about
/// 72 B/px measured on 2026-11-13).
pub(crate) fn known_codec_frame_bytes(
    width: usize,
    height: usize,
    alpha: bool,
) -> Result<usize, Error> {
    let padded = width
        .checked_next_multiple_of(8)
        .zip(height.checked_next_multiple_of(8))
        .and_then(|(w, h)| w.checked_mul(h))
        .ok_or(Error::GeometryOverflow)?;
    let pixels = width.checked_mul(height).ok_or(Error::GeometryOverflow)?;
    let planes = 3 + usize::from(alpha);
    let color = padded.checked_mul(3 * 4);
    let extra = pixels.checked_mul(usize::from(alpha) * 4);
    let modular = pixels.checked_mul(planes * 4);
    color
        .zip(extra)
        .zip(modular)
        .and_then(|((color, extra), modular)| color.checked_add(extra)?.checked_add(modular))
        .ok_or(Error::GeometryOverflow)
}

/// The bridge's description of the frame (lossy and lossless): RGB, or
/// RGBA with straight alpha, enum sRGB (or preserved HDR PQ/HLG), at `depth`
/// bits (8 to 16; alpha at the same depth, as `cjxl` writes a PAM).
fn bridge_image(
    width: usize,
    height: usize,
    alpha: bool,
    depth: u8,
) -> Result<bridge::ImageInfo, Error> {
    bridge_image_with_hdr(width, height, alpha, depth, None)
}

fn bridge_image_with_hdr(
    width: usize,
    height: usize,
    alpha: bool,
    depth: u8,
    hdr_output: Option<crate::hdr::HdrOutputSignal>,
) -> Result<bridge::ImageInfo, Error> {
    let width = u32::try_from(width).map_err(|_| Error::GeometryOverflow)?;
    let height = u32::try_from(height).map_err(|_| Error::GeometryOverflow)?;
    let base = if alpha {
        bridge::ImageInfo::srgba8(width, height)
    } else {
        bridge::ImageInfo::srgb8(width, height)
    }
    .with_bits(depth);
    let color = match hdr_output {
        None => bridge::Color::Srgb,
        Some(hdr) => bridge::Color::from_h273(hdr.primaries.h273(), hdr.transfer.h273())
            .ok_or(Error::PlanInvariant)?,
    };
    Ok(base.with_color(color))
}

#[derive(Clone, Copy)]
enum Mode {
    Lossless,
    Lossy { distance: f32 },
}

/// Native-depth frame buffer backed by a budgeted allocation. Storing
/// depths above 8 bits in `ManagedBuffer<u16>` keeps `align_of::<u16>()`
/// alignment and avoids per-sample byte serialization.
enum FrameBuffer {
    U8(ManagedBuffer<u8>),
    U16(ManagedBuffer<u16>),
}

impl FrameBuffer {
    fn allocated_bytes(&self) -> usize {
        match self {
            Self::U8(buf) => buf.reserved_bytes(),
            Self::U16(buf) => buf.reserved_bytes(),
        }
    }
}

fn extend_rgba_row_to_rgb<T: Copy + Default>(
    src: &[T],
    dst: &mut ManagedBuffer<T>,
) -> Result<(), Error> {
    const CHUNK_PIXELS: usize = 64;
    debug_assert_eq!(src.len() % 4, 0);
    let mut chunk = [T::default(); CHUNK_PIXELS * 3];
    for pixels in src.as_chunks::<4>().0.chunks(CHUNK_PIXELS) {
        let out_len = pixels.len() * 3;
        for (out, rgba) in chunk[..out_len]
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(pixels)
        {
            *out = [rgba[0], rgba[1], rgba[2]];
        }
        dst.extend_from_slice(&chunk[..out_len])?;
    }
    Ok(())
}

pub(crate) fn compact_rgba_to_rgb<T: Copy>(frame: &mut [T], pixels: usize) {
    // Opaque output carries no alpha channel. Compact in place in a single
    // linear pass: reading 4 pixels (16 samples) into a stack array before
    // writing 12 RGB samples never overwrites unread data because
    // `12 * i + 12 <= 16 * (i + 1)` for every `i >= 0`.
    if pixels <= 1 {
        return;
    }
    let cells = std::cell::Cell::from_mut(&mut frame[..pixels * 4]).as_slice_of_cells();
    let (dst_quads, dst_rem) = cells[..pixels * 3].as_chunks::<12>();
    let (src_quads, src_rem) = cells[..pixels * 4].as_chunks::<16>();
    for (out, rgba) in dst_quads.iter().zip(src_quads) {
        let rgb = [
            rgba[0].get(),
            rgba[1].get(),
            rgba[2].get(),
            rgba[4].get(),
            rgba[5].get(),
            rgba[6].get(),
            rgba[8].get(),
            rgba[9].get(),
            rgba[10].get(),
            rgba[12].get(),
            rgba[13].get(),
            rgba[14].get(),
        ];
        for (cell, value) in out.iter().zip(rgb) {
            cell.set(value);
        }
    }
    for (out, rgba) in dst_rem
        .as_chunks::<3>()
        .0
        .iter()
        .zip(src_rem.as_chunks::<4>().0)
    {
        let rgb = [rgba[0].get(), rgba[1].get(), rgba[2].get()];
        out[0].set(rgb[0]);
        out[1].set(rgb[1]);
        out[2].set(rgb[2]);
    }
}

pub(crate) struct JxlSink {
    intake: FrameIntake,
    /// Output bits per sample, 8 to 16 (ADR-0021 amendment of 2026-11-15).
    depth: u8,
    /// `true` when the input layout carries an alpha channel and the frame
    /// stores 4-channel RGBA rows (compacted to RGB in place if every pixel
    /// turns out opaque); `false` when the pipeline guarantees opaque output
    /// and the frame stores 3-channel RGB rows directly.
    may_have_alpha: bool,
    /// RGB (when `!may_have_alpha`) or straight-alpha RGBA rows (`u8` at 8
    /// bits, native `u16` above 8 bits), compacted to RGB in place when
    /// `may_have_alpha && !intake.has_alpha()`.
    frame: FrameBuffer,
    budget: MemoryBudget,
    mode: Mode,
    encoder_threads: usize,
    max_output_bytes: usize,
    hdr_output: Option<crate::hdr::HdrOutputSignal>,
    metadata: Option<std::sync::Arc<crate::metadata::SanitizedMetadata>>,
}

impl JxlSink {
    /// Check the size-independent settings against the admitted profiles;
    /// the facade calls this before it opens the input.
    pub(crate) fn validate(options: &TransformOptions) -> Result<(), Error> {
        Self::mode(options)?;
        if options.max_output_bytes() == 0 {
            return Err(CodecFailure::InvalidEncodeOptions.into());
        }
        Ok(())
    }

    fn mode(options: &TransformOptions) -> Result<Mode, Error> {
        // Another output's settings never reach this sink: the facade
        // selects it by the settings' format.
        let OutputSettings::JpegXl(jpeg_xl) = options.output() else {
            return Err(CodecFailure::InvalidEncodeOptions.into());
        };
        match jpeg_xl {
            JpegXlOptions::Lossless(lossless) if lossless.effort() == 2 => Ok(Mode::Lossless),
            JpegXlOptions::Lossless(_) => Err(CodecFailure::UnsupportedEncoderProfile(
                "only lossless effort 2 is admitted by the workspace encoder",
            )
            .into()),
            // `contains` is false for NaN.
            JpegXlOptions::Lossy(lossy)
                if (JpegXlOptions::MIN_LOSSY_DISTANCE..JpegXlOptions::MAX_LOSSY_DISTANCE)
                    .contains(&lossy.distance()) =>
            {
                Ok(Mode::Lossy {
                    distance: lossy.distance(),
                })
            }
            JpegXlOptions::Lossy(_) => Err(CodecFailure::UnsupportedEncoderProfile(
                "the lossy distance must be at least 0.05 and below 3.0",
            )
            .into()),
        }
    }

    /// Validate the request against the admitted profile and reserve the
    /// engine-owned input frame before any pixel is decoded.
    /// An 8-bit alpha-capable sink (the contract of the 8-bit tests).
    #[cfg(test)]
    pub(crate) fn new(
        size: Size,
        options: &TransformOptions,
        budget: &MemoryBudget,
    ) -> Result<Self, Error> {
        Self::with_depth(size, options, budget, crate::output_depth::EIGHT, true)
    }

    /// A sink at `depth` bits per sample (8 to 16). When `may_have_alpha` is
    /// `false`, the caller guarantees every finished pixel is opaque so the
    /// sink allocates a 3-channel RGB frame and skips alpha scanning and
    /// finish-time compaction.
    pub(crate) fn with_depth(
        size: Size,
        options: &TransformOptions,
        budget: &MemoryBudget,
        depth: u8,
        may_have_alpha: bool,
    ) -> Result<Self, Error> {
        if !(8..=16).contains(&depth) {
            return Err(CodecFailure::InvalidEncodeOptions.into());
        }
        Self::validate(options)?;
        let mode = Self::mode(options)?;
        let intake = FrameIntake::new(size)?;
        let width = intake.width();
        let height = intake.height();
        let pixels = intake.pixels();
        if width > MAX_LEVEL5_DIMENSION
            || height > MAX_LEVEL5_DIMENSION
            || pixels > MAX_LEVEL5_PIXELS
        {
            return Err(CodecFailure::UnsupportedEncoderProfile(
                "output exceeds the JPEG XL level 5 dimension or pixel limit",
            )
            .into());
        }
        if let Mode::Lossless = mode {
            // Size-header admission happens in the codec's own metadata setter.
            LosslessThunderConfig::new(width, height, false, LosslessSampleDepth::Uint8).map_err(
                |_| CodecFailure::UnsupportedEncoderProfile("the encoder rejected the image size"),
            )?;
        }
        let stored_channels = if may_have_alpha { 4 } else { 3 };
        let samples = pixels
            .checked_mul(stored_channels)
            .ok_or(Error::GeometryOverflow)?;
        let frame = if depth > 8 {
            FrameBuffer::U16(budget.allocate_with_capacity::<u16>(samples)?)
        } else {
            FrameBuffer::U8(budget.allocate_with_capacity::<u8>(samples)?)
        };
        Ok(Self {
            intake,
            depth,
            may_have_alpha,
            frame,
            budget: budget.clone(),
            mode,
            encoder_threads: 1,
            max_output_bytes: options.max_output_bytes(),
            hdr_output: None,
            metadata: None,
        })
    }

    /// Apply the thread ceiling already resolved by the facade.
    pub(crate) fn with_encoder_threads(mut self, threads: usize) -> Self {
        self.encoder_threads = threads;
        self
    }

    /// Configure preserved HDR enum color signaling and `intensity_target`
    /// (`HdrPolicy::Preserve`, ADR-0047).
    pub(crate) fn with_hdr_output(
        mut self,
        hdr_output: Option<crate::hdr::HdrOutputSignal>,
    ) -> Self {
        self.hdr_output = hdr_output;
        self
    }

    /// Attach optional sanitized EXIF/XMP metadata. When present and non-empty,
    /// the finished codestream is wrapped in an ISO/IEC 18181-2 JPEG XL
    /// ISOBMFF container carrying `Exif` and/or `xml ` boxes (ADR-0052).
    pub(crate) fn with_metadata(
        mut self,
        metadata: Option<std::sync::Arc<crate::metadata::SanitizedMetadata>>,
    ) -> Self {
        self.metadata = metadata;
        self
    }

    /// One 8-bit row (the contract of the 8-bit tests).
    #[cfg(test)]
    pub(crate) fn write_row(&mut self, y: u32, bytes: &[u8]) -> Result<(), Error> {
        self.write_output_row(y, OutputRow::U8(bytes))
    }

    /// Bytes allocated for the sink's frame buffer.
    #[cfg(test)]
    pub(crate) fn allocated_frame_bytes(&self) -> usize {
        self.frame.allocated_bytes()
    }

    /// Whether this sink stores native `u16` samples and their buffer alignment.
    #[cfg(test)]
    pub(crate) fn is_u16_aligned(&self) -> bool {
        match &self.frame {
            FrameBuffer::U16(buf) => {
                buf.as_slice()
                    .as_ptr()
                    .align_offset(std::mem::align_of::<u16>())
                    == 0
            }
            FrameBuffer::U8(_) => false,
        }
    }

    /// One row at the sink's depth.
    pub(crate) fn write_output_row(&mut self, y: u32, row: OutputRow<'_>) -> Result<(), Error> {
        let row_len = match row {
            OutputRow::U8(bytes) => bytes.len(),
            OutputRow::U16(values) => values.len(),
        };
        self.intake.check_next_row(y, row_len)?;
        if !self.may_have_alpha {
            match (&mut self.frame, row) {
                (FrameBuffer::U8(frame), OutputRow::U8(bytes)) => {
                    extend_rgba_row_to_rgb(bytes, frame)?;
                }
                (FrameBuffer::U16(frame), OutputRow::U16(values)) => {
                    extend_rgba_row_to_rgb(values, frame)?;
                }
                _ => return Err(Error::IncompleteOutput),
            }
            self.intake.advance_row(false);
            return Ok(());
        }
        let already_has_alpha = self.intake.has_alpha();
        let transparent = match (&mut self.frame, row) {
            (FrameBuffer::U8(frame), OutputRow::U8(bytes)) => {
                frame.extend_from_slice(bytes)?;
                !already_has_alpha && bytes.as_chunks::<4>().0.iter().any(|rgba| rgba[3] != 255)
            }
            (FrameBuffer::U16(frame), OutputRow::U16(values)) => {
                frame.extend_from_slice(values)?;
                let max = crate::output_depth::max_code(self.depth);
                !already_has_alpha && values.as_chunks::<4>().0.iter().any(|rgba| rgba[3] != max)
            }
            _ => return Err(Error::IncompleteOutput),
        };
        self.intake.advance_row(transparent);
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn finish(self) -> Result<EncodedImage, Error> {
        self.finish_with_threads().map(|(image, _, _)| image)
    }

    pub(crate) fn finish_with_threads(mut self) -> Result<(EncodedImage, usize, usize), Error> {
        self.intake.ensure_complete()?;
        let pixels = self.intake.pixels();
        let has_alpha = self.intake.has_alpha();
        let channels = if has_alpha { 4 } else { 3 };
        if self.may_have_alpha && !has_alpha {
            match &mut self.frame {
                FrameBuffer::U8(frame) => compact_rgba_to_rgb(frame.as_mut_slice(), pixels),
                FrameBuffer::U16(frame) => compact_rgba_to_rgb(frame.as_mut_slice(), pixels),
            }
        }
        let samples = pixels * channels;
        match self.mode {
            Mode::Lossless => self.finish_lossless(samples),
            Mode::Lossy { distance } => self.finish_lossy(samples, distance),
        }
    }

    fn finish_lossless(&self, samples: usize) -> Result<(EncodedImage, usize, usize), Error> {
        let image = self.bridge_image()?;
        let parallel_bytes = image
            .estimated_parallel_lossless_bytes(self.encoder_threads)
            .ok_or(Error::GeometryOverflow)?;
        let codec_bytes = lossless_codec_reservation_bytes_for_frame(
            self.intake.width(),
            self.intake.height(),
            self.intake.has_alpha(),
            self.depth,
            self.frame.allocated_bytes(),
        )?;
        // Not reachable for the admitted request (effort 2, 8-to-16-bit RGB
        // with optional straight alpha, enum sRGB); typed, never a fallback.
        self.finish_frame(
            samples,
            codec_bytes,
            parallel_bytes,
            "the workspace encoder does not admit this lossless request",
            |intensity_target| {
                bridge::Encoder::new_lossless_with_threads_and_intensity(
                    image,
                    self.encoder_threads,
                    intensity_target,
                )
            },
        )
    }

    fn finish_lossy(
        &self,
        samples: usize,
        distance: f32,
    ) -> Result<(EncodedImage, usize, usize), Error> {
        let image = self.bridge_image()?;
        let parallel_bytes = image
            .estimated_parallel_lossy_bytes(self.encoder_threads)
            .ok_or(Error::GeometryOverflow)?;
        let codec_bytes = lossy_codec_reservation_bytes_for_frame(
            self.intake.width(),
            self.intake.height(),
            self.intake.has_alpha(),
            self.depth,
            self.frame.allocated_bytes(),
        )?;
        // Not reachable for the admitted request (patches off, 8-to-16-bit
        // straight alpha, enum sRGB); kept typed, never a fallback.
        self.finish_frame(
            samples,
            codec_bytes,
            parallel_bytes,
            "the workspace encoder does not admit this lossy request",
            |intensity_target| {
                let mut encoder = bridge::Encoder::new_lossy_with_threads_and_intensity(
                    image,
                    self.encoder_threads,
                    intensity_target,
                )?;
                // Patches off, always: see the module documentation.
                encoder.set_frame_options(
                    bridge::FrameOptions::with_distance(distance).with_patches(false),
                )?;
                Ok(encoder)
            },
        )
    }

    fn bridge_image(&self) -> Result<bridge::ImageInfo, Error> {
        bridge_image_with_hdr(
            self.intake.width(),
            self.intake.height(),
            self.intake.has_alpha(),
            self.depth,
            self.hdr_output,
        )
    }

    /// Reserve the codec's memory, encode the finished frame with the encoder
    /// `configure` returns, and wrap the metadata. Returns the image, the
    /// encoder's workers and the reserved codec bytes.
    fn finish_frame(
        &self,
        samples: usize,
        codec_bytes: usize,
        parallel_bytes: usize,
        not_admitted_reason: &'static str,
        configure: impl FnOnce(Option<f32>) -> Result<bridge::Encoder, bridge::Error>,
    ) -> Result<(EncodedImage, usize, usize), Error> {
        let total_codec_bytes = codec_bytes
            .checked_add(parallel_bytes)
            .ok_or(Error::GeometryOverflow)?;
        let _codec_frames: ExternalReservation = self.budget.reserve_external(total_codec_bytes)?;
        let codestream_limit = self.codestream_output_limit(self.intake.has_alpha())?;
        let intensity_target = self.hdr_output.and_then(|hdr| hdr.intensity_target_nits);
        let mut bytes = Vec::new();
        let threads = configure(intensity_target)
            .and_then(|encoder| self.encode_frame(encoder, samples, codestream_limit, &mut bytes))
            .map_err(|error| self.map_jxl_error(error, not_admitted_reason))?;
        let bytes = self.wrap_metadata_container(bytes)?;
        Ok((
            EncodedImage::new(
                OutputFormat::JpegXl,
                bytes,
                self.frame.allocated_bytes() + codec_bytes,
                true,
            ),
            threads,
            total_codec_bytes,
        ))
    }

    fn encode_frame(
        &self,
        mut encoder: bridge::Encoder,
        samples: usize,
        codestream_limit: usize,
        bytes: &mut Vec<u8>,
    ) -> Result<usize, bridge::Error> {
        match &self.frame {
            FrameBuffer::U8(frame) => encoder.add_frame(&frame.as_slice()[..samples])?,
            FrameBuffer::U16(frame) => encoder.add_frame_u16(&frame.as_slice()[..samples])?,
        }
        encoder.close_input();
        encoder.process_output_into(bytes, codestream_limit)?;
        Ok(encoder.encoder_threads())
    }

    fn map_jxl_error(
        &self,
        error: bridge::Error,
        not_admitted_reason: &'static str,
    ) -> CodecFailure {
        match error {
            bridge::Error::OutputLimit { .. } => CodecFailure::OutputLimit {
                needed: self.max_output_bytes.saturating_add(1),
                limit: self.max_output_bytes,
            },
            other => map_bridge_error(other, not_admitted_reason),
        }
    }

    fn metadata_slices(&self) -> (Option<&[u8]>, Option<&[u8]>) {
        let Some(meta) = self.metadata.as_deref() else {
            return (None, None);
        };
        (
            meta.exif.as_deref().filter(|b| !b.is_empty()),
            meta.xmp.as_deref().filter(|b| !b.is_empty()),
        )
    }

    fn will_emit_container(&self, has_alpha: bool) -> bool {
        // Matches `ferrisma-jxl-encoder` / libjxl `VerifyLevelSettings`:
        // lossless color above 12 bits or alpha above 12 bits requires codestream
        // level 10, so the encoder emits an ISOBMFF container with `jxll`.
        self.depth > 12 && (matches!(self.mode, Mode::Lossless) || has_alpha)
    }

    fn codestream_output_limit(&self, has_alpha: bool) -> Result<usize, Error> {
        let (exif, xmp) = self.metadata_slices();
        if exif.is_none() && xmp.is_none() {
            return Ok(self.max_output_bytes);
        }
        let overhead = if self.will_emit_container(has_alpha) {
            // Encoder already writes `JXL ` + `ftyp` + `jxll` + `jxlc`/`jxlp`;
            // we only insert the `Exif` and/or `xml ` boxes.
            jxl_metadata_boxes_overhead(exif, xmp)?
        } else {
            // Signature (12) + ftyp (20) + Exif box (8 + 4 + len) + xml box (8 + len)
            // + jxlc header (at least 8).
            jxl_container_overhead(exif, xmp, 0)?
        };
        if overhead >= self.max_output_bytes {
            return Err(CodecFailure::OutputLimit {
                needed: overhead.saturating_add(1),
                limit: self.max_output_bytes,
            }
            .into());
        }
        Ok(self.max_output_bytes - overhead)
    }

    fn wrap_metadata_container(&self, codestream: Vec<u8>) -> Result<Vec<u8>, Error> {
        let (exif, xmp) = self.metadata_slices();
        if exif.is_none() && xmp.is_none() {
            return Ok(codestream);
        }
        if codestream.starts_with(JXL_SIGNATURE_BOX) {
            insert_jxl_container_metadata(&codestream, exif, xmp, self.max_output_bytes)
        } else {
            wrap_jxl_isobmff_container(&codestream, exif, xmp, self.max_output_bytes)
        }
    }
}

const JXL_SIGNATURE_BOX: &[u8] = b"\0\0\0\x0cJXL \r\n\x87\n";
const JXL_FTYP_BOX: &[u8] = b"\0\0\0\x14ftypjxl \0\0\0\0jxl ";

fn isobmff_box_header_len(payload_len: usize) -> usize {
    if payload_len
        .checked_add(8)
        .is_some_and(|total| u32::try_from(total).is_ok())
    {
        8
    } else {
        16
    }
}

fn jxl_metadata_boxes_overhead(exif: Option<&[u8]>, xmp: Option<&[u8]>) -> Result<usize, Error> {
    let mut total = 0_usize;
    if let Some(exif_bytes) = exif {
        let payload = exif_bytes
            .len()
            .checked_add(4)
            .ok_or(Error::GeometryOverflow)?;
        let box_len = payload
            .checked_add(isobmff_box_header_len(payload))
            .ok_or(Error::GeometryOverflow)?;
        total = total.checked_add(box_len).ok_or(Error::GeometryOverflow)?;
    }
    if let Some(xmp_bytes) = xmp {
        let box_len = xmp_bytes
            .len()
            .checked_add(isobmff_box_header_len(xmp_bytes.len()))
            .ok_or(Error::GeometryOverflow)?;
        total = total.checked_add(box_len).ok_or(Error::GeometryOverflow)?;
    }
    Ok(total)
}

fn jxl_container_overhead(
    exif: Option<&[u8]>,
    xmp: Option<&[u8]>,
    codestream_len: usize,
) -> Result<usize, Error> {
    let base = JXL_SIGNATURE_BOX
        .len()
        .checked_add(JXL_FTYP_BOX.len())
        .and_then(|n| n.checked_add(jxl_metadata_boxes_overhead(exif, xmp).ok()?))
        .ok_or(Error::GeometryOverflow)?;
    base.checked_add(isobmff_box_header_len(codestream_len))
        .ok_or(Error::GeometryOverflow)
}

/// Find the byte offset in an existing JPEG XL ISOBMFF container immediately
/// after `JXL `, `ftyp`, and any `jxll` level box so inserted `Exif`/`xml `
/// boxes preserve the container framing and level box required by ISO/IEC 18181-2.
fn jxl_container_metadata_insert_offset(container: &[u8]) -> Result<usize, Error> {
    if !container.starts_with(JXL_SIGNATURE_BOX) {
        return Err(Error::PlanInvariant);
    }
    let mut pos = 0_usize;
    let mut seen_ftyp = false;
    let mut insert_at = JXL_SIGNATURE_BOX.len();
    while pos < container.len() {
        let Some(header) = container.get(pos..pos + 8) else {
            return Err(Error::PlanInvariant);
        };
        let size = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        let kind = &header[4..8];
        let (header_len, total) = match size {
            0 => (8, container.len() - pos),
            1 => {
                let Some(large) = container.get(pos + 8..pos + 16) else {
                    return Err(Error::PlanInvariant);
                };
                let large = u64::from_be_bytes(large.try_into().unwrap_or_default());
                let total = usize::try_from(large).map_err(|_| Error::PlanInvariant)?;
                (16, total)
            }
            n => (8, usize::try_from(n).map_err(|_| Error::PlanInvariant)?),
        };
        if total < header_len {
            return Err(Error::PlanInvariant);
        }
        let next = pos.checked_add(total).ok_or(Error::GeometryOverflow)?;
        if next > container.len() {
            return Err(Error::PlanInvariant);
        }
        match kind {
            b"JXL " => {
                insert_at = next;
            }
            b"ftyp" => {
                seen_ftyp = true;
                insert_at = next;
            }
            b"jxll" if seen_ftyp => {
                insert_at = next;
            }
            _ => break,
        }
        pos = next;
    }
    if !seen_ftyp {
        return Err(Error::PlanInvariant);
    }
    Ok(insert_at)
}

fn insert_jxl_container_metadata(
    container: &[u8],
    exif: Option<&[u8]>,
    xmp: Option<&[u8]>,
    max_output_bytes: usize,
) -> Result<Vec<u8>, Error> {
    let insert_at = jxl_container_metadata_insert_offset(container)?;
    let extra = jxl_metadata_boxes_overhead(exif, xmp)?;
    let total = container
        .len()
        .checked_add(extra)
        .ok_or(Error::GeometryOverflow)?;
    if total > max_output_bytes {
        return Err(CodecFailure::OutputLimit {
            needed: total,
            limit: max_output_bytes,
        }
        .into());
    }
    let mut out = Vec::new();
    if out.try_reserve_exact(total).is_err() {
        return Err(CodecFailure::Allocation.into());
    }
    out.extend_from_slice(&container[..insert_at]);
    if let Some(exif_bytes) = exif {
        // ISO/IEC 18181-2: 4-byte big-endian TIFF header offset (0 = TIFF starts immediately).
        push_isobmff_box(&mut out, *b"Exif", &0_u32.to_be_bytes(), exif_bytes);
    }
    if let Some(xmp_bytes) = xmp {
        push_isobmff_box(&mut out, *b"xml ", &[], xmp_bytes);
    }
    out.extend_from_slice(&container[insert_at..]);
    debug_assert_eq!(out.len(), total);
    Ok(out)
}

fn push_isobmff_box(out: &mut Vec<u8>, kind: [u8; 4], prefix: &[u8], payload: &[u8]) {
    let body_len = prefix.len() + payload.len();
    let header_len = isobmff_box_header_len(body_len);
    let total = header_len + body_len;
    if header_len == 8 {
        #[allow(clippy::cast_possible_truncation)]
        out.extend_from_slice(&(total as u32).to_be_bytes());
        out.extend_from_slice(&kind);
    } else {
        out.extend_from_slice(&1_u32.to_be_bytes());
        out.extend_from_slice(&kind);
        out.extend_from_slice(&(total as u64).to_be_bytes());
    }
    out.extend_from_slice(prefix);
    out.extend_from_slice(payload);
}

fn wrap_jxl_isobmff_container(
    codestream: &[u8],
    exif: Option<&[u8]>,
    xmp: Option<&[u8]>,
    max_output_bytes: usize,
) -> Result<Vec<u8>, Error> {
    let overhead = jxl_container_overhead(exif, xmp, codestream.len())?;
    let total = overhead
        .checked_add(codestream.len())
        .ok_or(Error::GeometryOverflow)?;
    if total > max_output_bytes {
        return Err(CodecFailure::OutputLimit {
            needed: total,
            limit: max_output_bytes,
        }
        .into());
    }
    let mut out = Vec::new();
    if out.try_reserve_exact(total).is_err() {
        return Err(CodecFailure::Allocation.into());
    }
    out.extend_from_slice(JXL_SIGNATURE_BOX);
    out.extend_from_slice(JXL_FTYP_BOX);
    if let Some(exif_bytes) = exif {
        // ISO/IEC 18181-2: 4-byte big-endian TIFF header offset (0 = TIFF starts immediately).
        push_isobmff_box(&mut out, *b"Exif", &0_u32.to_be_bytes(), exif_bytes);
    }
    if let Some(xmp_bytes) = xmp {
        push_isobmff_box(&mut out, *b"xml ", &[], xmp_bytes);
    }
    push_isobmff_box(&mut out, *b"jxlc", &[], codestream);
    debug_assert_eq!(out.len(), total);
    Ok(out)
}

#[allow(
    clippy::match_same_arms,
    reason = "enumerate every known #[non_exhaustive] bridge::Error variant before the fallback arm"
)]
pub(crate) fn map_bridge_error(
    error: bridge::Error,
    not_admitted_reason: &'static str,
) -> CodecFailure {
    match error {
        bridge::Error::NotAdmitted(_) => {
            CodecFailure::UnsupportedEncoderProfile(not_admitted_reason)
        }
        bridge::Error::OutputLimit { limit } => CodecFailure::OutputLimit {
            needed: limit.saturating_add(1),
            limit,
        },
        bridge::Error::OutOfMemory => CodecFailure::Allocation,
        bridge::Error::ThreadSpawn => CodecFailure::ThreadSpawn,
        bridge::Error::ApiUsage(_) | bridge::Error::Misuse(_) | bridge::Error::Failed(_) => {
            CodecFailure::EncodeFailed
        }
        // `ferrisma_jxl_encoder::Error` is `#[non_exhaustive]`.
        _ => CodecFailure::EncodeFailed,
    }
}
