//! Read-only JPEG source through the workspace codec's safe scanline API.
//! No JPEG encoder or JPEG-first core assumptions.
use std::num::NonZeroU32;

use super::CodecFailure;
use crate::color::AlphaMode;
use crate::discarded::{Discarded, DiscardedSet};
use jpeg::decode::{
    ColorSpace, Decoder, DecoderOptions, OutputOptions, PixelFormat, Scale, Scanlines, StartError,
    StreamError,
};

use crate::decoder::{
    ChannelLayout, CodecWork, DecodeAccess, DecodeReport, DecodeSource, DecodedRow, DecoderInfo,
    SampleType, WorkCount,
};
use crate::error::Error;
use crate::geometry::{Rect, Size};
use crate::memory::MemoryBudget;
use crate::orientation::Orientation;

// The 100-scan budget used by libjpeg-turbo's fuzz decoder. Header inspection does
// not read the entropy-coded scans and therefore does not apply the budget.
const MAX_JPEG_SCANS: NonZeroU32 = NonZeroU32::new(100).unwrap();

// Bounded internal strip working memory for parallel JPEG decode (16 MiB).
const MAX_PARALLEL_CODEC_BYTES: usize = 16 * 1024 * 1024;

#[allow(clippy::struct_excessive_bools)]
pub(crate) struct JpegSource<'a> {
    bytes: &'a [u8],
    info: DecoderInfo,
    orientation: Orientation,
    discarded: DiscardedSet,
    exif: Option<&'a [u8]>,
    xmp: Option<&'a [u8]>,
    has_iptc: bool,
    has_extended_xmp: bool,
    has_extra_exif: bool,
    has_extra_xmp: bool,
    output: OutputOptions,
    stored_height: u32,
    progressive: bool,
    decode_threads: usize,
    downstream_headroom: usize,
}
/// RGB for color JPEG; the component itself for grayscale JPEG, which the
/// pipeline expands to RGB with every other gray input (ADR-0043 D2).
/// libjpeg's own gray-to-RGB output (`gray_rgb_convert`) copies the gray
/// sample into R, G and B, so the result is the same, bit for bit.
fn output_options(layout: ChannelLayout) -> OutputOptions {
    OutputOptions {
        format: Some(if layout == ChannelLayout::Gray {
            PixelFormat::Grayscale
        } else {
            PixelFormat::Rgb
        }),
        ..OutputOptions::default()
    }
}

/// The pixel format and component count the adapter requests for `layout`.
fn expected_output(layout: ChannelLayout) -> (PixelFormat, u32) {
    if layout == ChannelLayout::Gray {
        (PixelFormat::Grayscale, 1)
    } else {
        (PixelFormat::Rgb, 3)
    }
}
pub(super) fn map_jpeg_error(error: jpeg::decode::Error) -> CodecFailure {
    match error {
        jpeg::decode::Error::ThreadSpawn => CodecFailure::ThreadSpawn,
        jpeg::decode::Error::Library(message)
            if message.code == jpeg::jerror::J_MESSAGE_CODE::JERR_OUT_OF_MEMORY =>
        {
            CodecFailure::Allocation
        }
        jpeg::decode::Error::Library(_)
        | jpeg::decode::Error::Warning(_)
        | jpeg::decode::Error::InvalidArgument(_) => CodecFailure::Malformed,
    }
}

pub(super) fn map_jpeg_start_error(error: StartError) -> CodecFailure {
    match error {
        StartError::ScanLimitExceeded { max_scans } => CodecFailure::ScanLimit {
            limit: max_scans.get(),
        },
        StartError::Decode(error) => map_jpeg_error(error),
        // `StartError` is `#[non_exhaustive]`.
        _ => CodecFailure::Malformed,
    }
}

fn decoder(bytes: &[u8]) -> Result<Decoder<'_>, Error> {
    // Missing entropy or EOI markers must not be disguised by libjpeg's
    // synthetic-EOI recovery warning.
    Ok(Decoder::with_options(
        bytes,
        &DecoderOptions {
            fail_on_warning: true,
            ..DecoderOptions::default()
        },
    )
    .map_err(map_jpeg_error)?)
}
fn start_scanlines<'a>(
    decoder: Decoder<'a>,
    output: &OutputOptions,
    max_scans: NonZeroU32,
) -> Result<Scanlines<'a>, Error> {
    Ok(decoder
        .start_with_scan_limit(output, max_scans)
        .map_err(map_jpeg_start_error)?)
}

impl<'a> JpegSource<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Result<Self, Error> {
        let mut decoder = decoder(bytes)?;
        // The port does not emit RGB for CMYK/YCCK. Passing its raw four
        // channels through an RGB contract would mislabel the samples.
        if matches!(
            decoder.header().color_space,
            ColorSpace::Cmyk | ColorSpace::Ycck
        ) {
            return Err(CodecFailure::UnsupportedLayout.into());
        }
        let layout =
            ChannelLayout::from_parts(decoder.header().color_space == ColorSpace::Grayscale, false);
        let output = output_options(layout);
        let info = decoder.output_info(&output).map_err(map_jpeg_error)?;
        let size = Size::new(info.width, info.height)?;
        if (info.format, info.components) != expected_output(layout) {
            return Err(CodecFailure::UnsupportedLayout.into());
        }
        // EXIF orientation describes how the stored samples are displayed;
        // the pipeline applies it (ADR-0019). Unknown values fail closed.
        let orientation = super::exif::orientation_or_identity(decoder.exif())?;
        let metadata = scan_jpeg_metadata(bytes);
        let rendered_icc = decoder.icc_profile().map_err(map_jpeg_error)?;
        Ok(Self {
            bytes,
            orientation,
            discarded: metadata.discarded,
            exif: metadata.exif,
            xmp: metadata.xmp,
            has_iptc: metadata.has_iptc,
            has_extended_xmp: metadata.has_extended_xmp,
            has_extra_exif: metadata.has_extra_exif,
            has_extra_xmp: metadata.has_extra_xmp,
            output,
            stored_height: size.height,
            progressive: decoder.header().progressive,
            decode_threads: 1,
            downstream_headroom: 0,
            info: DecoderInfo {
                depth: 8,
                size,
                layout,
                sample: SampleType::U8,
                access: DecodeAccess::CodecRegionRequest,
                alpha: AlphaMode::for_layout(layout),
                rendered_icc,
                rendered_cicp: None,
            },
        })
    }

    /// Select half-size scanline output for a whole-frame thumbnail. The
    /// caller checks the output geometry. The scanline reader verifies that
    /// libjpeg actually delivers the selected size.
    pub(crate) fn try_half_scale(&mut self) -> bool {
        let Size { width, height } = self.info.size;
        if self.progressive || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return false;
        }
        self.output.scale = Scale { num: 1, denom: 2 };
        self.info.size = Size {
            width: width / 2,
            height: height / 2,
        };
        true
    }
}
const JPEG_XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// Metadata extracted in one pass over JPEG marker segments before SOS (#546).
/// Performs zero heap allocations so `MetadataPolicy::DropAll` has zero
/// metadata-collection overhead (ADR-0052).
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct JpegMetadata<'a> {
    pub(crate) discarded: DiscardedSet,
    pub(crate) exif: Option<&'a [u8]>,
    pub(crate) xmp: Option<&'a [u8]>,
    pub(crate) has_iptc: bool,
    pub(crate) has_extended_xmp: bool,
    pub(crate) has_extra_exif: bool,
    pub(crate) has_extra_xmp: bool,
}

/// The metadata segments before the first scan that the output will not
/// carry (ADR-0042 D2), plus the first standard XMP packet for recipe focus
/// (#546), from the raw marker structure: EXIF, XMP (and extended XMP), MPF
/// secondary images (gain maps), and other metadata: IPTC (APP13), comments
/// (COM), JUMBF/C2PA (APP11), any other application segment, and a JFIF
/// density other than "aspect ratio 1:1". JFIF, Adobe (APP14) and ICC
/// (reported from the decoder) are not metadata here. The decoder has
/// validated the structure; a scan that stops early reports what it saw.
pub(crate) fn scan_jpeg_metadata(bytes: &[u8]) -> JpegMetadata<'_> {
    let mut discarded = DiscardedSet::default();
    let mut exif = None;
    let mut xmp = None;
    let mut has_iptc = false;
    let mut has_extended_xmp = false;
    let mut has_extra_exif = false;
    let mut has_extra_xmp = false;
    if bytes.len() < 2 || bytes[0] != 0xff || bytes[1] != 0xd8 {
        return JpegMetadata {
            discarded,
            exif,
            xmp,
            has_iptc,
            has_extended_xmp,
            has_extra_exif,
            has_extra_xmp,
        };
    }
    let mut at = 2;
    while let (Some(&0xff), Some(&marker)) = (bytes.get(at), bytes.get(at + 1)) {
        if marker == 0xff {
            at += 1;
            continue;
        }
        // Start of scan or EOI ends header markers.
        if marker == 0xda || marker == 0xd9 {
            break;
        }
        // Standalone markers (TEM, RST0..RST7) have no length field.
        if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            at += 2;
            continue;
        }
        let Some(length) = bytes
            .get(at + 2..at + 4)
            .map(|length| usize::from(u16::from_be_bytes([length[0], length[1]])))
        else {
            break;
        };
        if length < 2 {
            break;
        }
        let Some(next) = at.checked_add(2).and_then(|end| end.checked_add(length)) else {
            break;
        };
        let Some(payload) = bytes.get(at + 4..next) else {
            break;
        };
        match marker {
            0xe0 if payload.starts_with(b"JFIF\0") => {
                // units, Xdensity, Ydensity after the version.
                let density = payload.get(7..12);
                discarded.insert_if(
                    density.is_some_and(|density| density != [0, 0, 1, 0, 1]),
                    Discarded::OtherMetadata,
                );
            }
            0xe0 if payload.starts_with(b"JFXX\0") => {}
            0xe1 if payload.starts_with(b"Exif\0") => {
                discarded.insert(Discarded::Exif);
                if exif.is_none() && payload.starts_with(b"Exif\0\0") {
                    exif = Some(payload);
                } else {
                    has_extra_exif = true;
                }
            }
            0xe1 if payload.starts_with(JPEG_XMP_PREFIX) => {
                discarded.insert(Discarded::Xmp);
                let packet = &payload[JPEG_XMP_PREFIX.len()..];
                if xmp.is_none() && !packet.is_empty() {
                    xmp = Some(packet);
                } else {
                    has_extra_xmp = true;
                }
            }
            0xe1 if payload.starts_with(b"http://ns.adobe.com/xmp/extension/\0") => {
                discarded.insert(Discarded::Xmp);
                has_extended_xmp = true;
            }
            0xe2 if payload.starts_with(b"ICC_PROFILE\0") => {}
            0xe2 if payload.starts_with(b"MPF\0") => discarded.insert(Discarded::GainMap),
            0xed if payload.starts_with(b"Photoshop 3.0\0") => {
                discarded.insert(Discarded::OtherMetadata);
                has_iptc = true;
            }
            0xee if payload.starts_with(b"Adobe") => {}
            0xe0..=0xef | 0xfe => discarded.insert(Discarded::OtherMetadata),
            _ => {}
        }
        at = next;
    }
    JpegMetadata {
        discarded,
        exif,
        xmp,
        has_iptc,
        has_extended_xmp,
        has_extra_exif,
        has_extra_xmp,
    }
}

/// Lazily collect `Photoshop 3.0\0` APP13 segments only when metadata
/// preservation is enabled and `has_iptc` is true (zero work under `DropAll`).
fn collect_jpeg_iptc_segments(bytes: &[u8]) -> Vec<&[u8]> {
    let mut segments = Vec::new();
    if bytes.len() < 2 || bytes[0] != 0xff || bytes[1] != 0xd8 {
        return segments;
    }
    let mut at = 2;
    while let (Some(&0xff), Some(&marker)) = (bytes.get(at), bytes.get(at + 1)) {
        if marker == 0xff {
            at += 1;
            continue;
        }
        if marker == 0xda || marker == 0xd9 {
            break;
        }
        if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            at += 2;
            continue;
        }
        let Some(length) = bytes
            .get(at + 2..at + 4)
            .map(|length| usize::from(u16::from_be_bytes([length[0], length[1]])))
        else {
            break;
        };
        if length < 2 {
            break;
        }
        let Some(next) = at.checked_add(2).and_then(|end| end.checked_add(length)) else {
            break;
        };
        let Some(payload) = bytes.get(at + 4..next) else {
            break;
        };
        if marker == 0xed && payload.starts_with(b"Photoshop 3.0\0") {
            segments.push(payload);
        }
        at = next;
    }
    segments
}

/// Read to the end of the image and finish the decoder; returns the number
/// of rows reconstructed below the request (0 or 1).
///
/// A small ROI still validates the encoded tail. `jpeg_skip_scanlines` to the
/// last row marks EOI as reached without entropy-decoding the skipped tail,
/// so a file truncated below the request would finish cleanly. Skipping all
/// but the last row entropy-decodes the whole iMCU rows in between; reading
/// that row reconstructs only the final iMCU row of the cropped columns and
/// lets `finish` look for EOI.
fn finish_with_tail(
    mut scanlines: jpeg::decode::Scanlines<'_>,
    row: &mut [u8],
    height: u32,
) -> Result<u64, Error> {
    let remaining = height - scanlines.next_row();
    let mut tail_rows = 0;
    if remaining > 0 {
        if scanlines.skip_rows(remaining - 1).map_err(map_jpeg_error)? != remaining - 1
            || scanlines.read_rows(row).map_err(map_jpeg_error)? != 1
        {
            return Err(CodecFailure::Malformed.into());
        }
        tail_rows = 1;
    }
    scanlines.finish().map_err(map_jpeg_error)?;
    Ok(tail_rows)
}

/// Pixel width of one RGB8 scanline of `row_bytes`.
fn scanlines_width(row_bytes: usize, channels: usize) -> Result<u32, Error> {
    u32::try_from(row_bytes / channels).map_err(|_| Error::GeometryOverflow)
}

#[allow(clippy::too_many_arguments)]
fn deliver_region_rows(
    scanlines: &mut Scanlines<'_>,
    region: Rect,
    x_bytes: usize,
    output_row_bytes: usize,
    row_bytes: usize,
    decode_threads: usize,
    extra_headroom: usize,
    row_buf: &mut [u8],
    sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
) -> Result<u64, Error> {
    let mut rows = 0_u64;
    if decode_threads > 1 && extra_headroom >= row_bytes.saturating_mul(16) {
        scanlines.set_threads(decode_threads);
        scanlines.set_parallel_memory_limit(Some(extra_headroom.min(MAX_PARALLEL_CODEC_BYTES)));
        let delivered = scanlines
            .for_each_row(region.height, |y, decoded_row| {
                sink(
                    y,
                    DecodedRow::U8(&decoded_row[x_bytes..x_bytes + output_row_bytes]),
                )?;
                rows += 1;
                Ok(())
            })
            .map_err(|error| match error {
                StreamError::Decode(err) => Error::from(map_jpeg_error(err)),
                StreamError::Sink(err) => err,
            })?;
        if delivered != region.height {
            return Err(CodecFailure::Malformed.into());
        }
    } else {
        for y in region.y..region.bottom() {
            if scanlines.read_rows(row_buf).map_err(map_jpeg_error)? != 1 {
                return Err(CodecFailure::Malformed.into());
            }
            sink(
                y,
                DecodedRow::U8(&row_buf[x_bytes..x_bytes + output_row_bytes]),
            )?;
            rows += 1;
        }
    }
    Ok(rows)
}

impl DecodeSource for JpegSource<'_> {
    fn info(&self) -> &DecoderInfo {
        &self.info
    }

    fn orientation(&self) -> Orientation {
        self.orientation
    }

    fn discarded(&self) -> DiscardedSet {
        self.discarded
    }

    fn xmp_packet(
        &self,
        _budget: &MemoryBudget,
    ) -> Result<Option<crate::decoder::XmpPacket<'_>>, Error> {
        Ok(self.xmp.map(crate::decoder::XmpPacket::Borrowed))
    }

    fn exif_packet(
        &self,
        _budget: &MemoryBudget,
    ) -> Result<Option<crate::decoder::MetadataPacket<'_>>, Error> {
        Ok(self.exif.map(crate::decoder::MetadataPacket::Borrowed))
    }

    fn iptc_packet(
        &self,
        budget: &MemoryBudget,
    ) -> Result<Option<crate::decoder::MetadataPacket<'_>>, Error> {
        const PREFIX: &[u8] = b"Photoshop 3.0\0";
        if !self.has_iptc {
            return Ok(None);
        }
        let segments = collect_jpeg_iptc_segments(self.bytes);
        match segments.as_slice() {
            [] => Ok(None),
            [only] => Ok(Some(crate::decoder::MetadataPacket::Borrowed(only))),
            many => {
                let mut total = PREFIX.len();
                for seg in many {
                    let body = seg.strip_prefix(PREFIX).unwrap_or(seg);
                    total = total.saturating_add(body.len());
                    if total > crate::metadata::MAX_INPUT_IPTC_BYTES {
                        return Err(Error::MetadataInputLimitExceeded {
                            kind: "IPTC",
                            bytes: total,
                            limit: crate::metadata::MAX_INPUT_IPTC_BYTES,
                        });
                    }
                }
                let mut buf = budget.allocate_with_capacity::<u8>(total)?;
                buf.extend_from_slice(PREFIX)?;
                for seg in many {
                    let body = seg.strip_prefix(PREFIX).unwrap_or(seg);
                    buf.extend_from_slice(body)?;
                }
                Ok(Some(crate::decoder::MetadataPacket::Owned(buf)))
            }
        }
    }

    fn has_extended_xmp(&self) -> bool {
        self.has_extended_xmp
    }

    fn has_extra_exif_packets(&self) -> bool {
        self.has_extra_exif
    }

    fn has_extra_xmp_packets(&self) -> bool {
        self.has_extra_xmp
    }

    fn is_progressive_jpeg(&self) -> bool {
        self.progressive
    }

    fn streams_rows(&self) -> bool {
        true
    }

    fn set_decode_threads(&mut self, threads: usize) {
        self.decode_threads = threads.max(1);
    }

    fn set_downstream_headroom(&mut self, bytes: usize) {
        self.downstream_headroom = bytes;
    }

    fn read_region(
        &mut self,
        region: Rect,
        budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        region.ensure_fits(self.info.size)?;
        let decoder = decoder(self.bytes)?;
        let mut scanlines = start_scanlines(decoder, &self.output, MAX_JPEG_SCANS)?;
        let channels = usize::from(self.info.layout.channels());
        if scanlines.info().width != self.info.size.width
            || scanlines.info().height != self.info.size.height
            || (scanlines.info().format, scanlines.info().components)
                != expected_output(self.info.layout)
        {
            return Err(CodecFailure::UnsupportedCodecLayout.into());
        }
        // libjpeg expands the horizontal request to an iMCU boundary. The
        // returned offset, not the requested x, locates the sink's samples.
        // Fancy chroma upsampling needs adjacent columns at both edges;
        // without them an iMCU-aligned crop can change RGB edge samples.
        let crop_x = region.x.saturating_sub(1);
        let crop_right = region.right() + u32::from(region.right() < self.info.size.width);
        let crop_width = crop_right - crop_x;
        let (decoded_x, _) = scanlines.crop(crop_x, crop_width).map_err(map_jpeg_error)?;
        let row_bytes = scanlines.info().row_bytes();
        let mut row = budget.allocate(row_bytes)?;
        let skipped = scanlines.skip_rows(region.y).map_err(map_jpeg_error)?;
        if skipped != region.y {
            return Err(CodecFailure::Malformed.into());
        }
        let decoded_offset = region
            .x
            .checked_sub(decoded_x)
            .ok_or(CodecFailure::UnsupportedCodecLayout)?;
        let x_bytes = crate::geometry::row_samples(decoded_offset, channels)?;
        let output_row_bytes = crate::geometry::row_samples(region.width, channels)?;
        if x_bytes
            .checked_add(output_row_bytes)
            .is_none_or(|end| end > row_bytes)
        {
            return Err(CodecFailure::UnsupportedCodecLayout.into());
        }
        let extra_headroom = budget.available().saturating_sub(self.downstream_headroom);
        let rows = deliver_region_rows(
            &mut scanlines,
            region,
            x_bytes,
            output_row_bytes,
            row_bytes,
            self.decode_threads,
            extra_headroom,
            row.as_mut_slice(),
            sink,
        )?;
        let tail_rows = finish_with_tail(scanlines, row.as_mut_slice(), self.info.size.height)?;
        let decoded_width = scanlines_width(row_bytes, channels)?;
        let output_sample_bytes = rows
            .checked_mul(u64::try_from(output_row_bytes).map_err(|_| Error::GeometryOverflow)?)
            .ok_or(Error::GeometryOverflow)?;
        Ok(DecodeReport::from_codec(
            region,
            DecodeAccess::CodecRegionRequest,
            rows,
            output_sample_bytes,
            0,
            budget,
            CodecWork {
                // The delivered region, not the libjpeg call: the adapter
                // asked libjpeg for `crop_x..crop_right`, one context column
                // wider on each side. Those columns are overfetch and appear
                // in `codec_output` below.
                request: region,
                // The iMCU-aligned columns libjpeg returned, over the rows
                // the adapter read; the final validation row is extra.
                codec_output: Rect {
                    x: decoded_x,
                    y: region.y,
                    width: decoded_width,
                    height: region.height,
                },
                // Skipped partial iMCU rows and fancy-upsampling context rows
                // are reconstructed and discarded inside libjpeg; they are
                // not observable through the scanline API.
                reconstructed_pixels: WorkCount::AtLeast(
                    u64::from(decoded_width)
                        .checked_mul(rows + tail_rows)
                        .ok_or(Error::GeometryOverflow)?,
                ),
                // Baseline skips call the entropy decoder for each skipped
                // MCU, the last row's read and `finish` consume the tail, and
                // a progressive start decodes every scan: every row's
                // compressed data is parsed.
                entropy_rows: WorkCount::Exact(u64::from(self.stored_height)),
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::JpegSource;
    use crate::error::Error;
    use crate::test_support::containers::tiff_single_tag as tiff;

    /// Insert an APP1 EXIF segment directly after SOI.
    fn with_exif(tiff: &[u8]) -> Vec<u8> {
        let jpeg = include_bytes!("../../tests/fixtures/sample.jpg");
        let length = u16::try_from(tiff.len() + 8).unwrap().to_be_bytes();
        [
            &jpeg[..2],
            &[0xff, 0xe1],
            &length,
            b"Exif\0\0",
            tiff,
            &jpeg[2..],
        ]
        .concat()
    }

    #[test]
    fn reports_embedded_icc_without_changing_rgb_samples() {
        use crate::decoder::{DecodeSource, DecodedRow};
        use crate::geometry::Rect;
        use crate::memory::MemoryBudget;

        let jpeg = include_bytes!("../../tests/fixtures/sample.jpg");
        let profile = include_bytes!("../../assets/icc/sRGB2014.icc");
        let payload = [b"ICC_PROFILE\0\x01\x01".as_slice(), profile].concat();
        let length = u16::try_from(payload.len() + 2).unwrap().to_be_bytes();
        let tagged = [&jpeg[..2], &[0xff, 0xe2], &length, &payload, &jpeg[2..]].concat();
        let mut plain = JpegSource::new(jpeg).unwrap();
        let mut tagged = JpegSource::new(&tagged).unwrap();
        assert_eq!(
            tagged.info().rendered_icc.as_deref(),
            Some(profile.as_slice())
        );
        let region = Rect::new(1, 1, 4, 3).unwrap();
        let read = |source: &mut JpegSource<'_>| {
            let mut pixels = Vec::new();
            source
                .read_region(region, &MemoryBudget::new(21), &mut |_, row| {
                    let DecodedRow::U8(samples) = row else {
                        panic!("RGB8 expected")
                    };
                    pixels.extend_from_slice(samples);
                    Ok(())
                })
                .unwrap();
            pixels
        };
        assert_eq!(read(&mut plain), read(&mut tagged));
    }

    #[test]
    fn does_not_label_cmyk_samples_as_rgb() {
        assert_eq!(
            JpegSource::new(include_bytes!("../../tests/fixtures/cmyk.jpg")).err(),
            Some(Error::UnsupportedLayout)
        );
    }

    #[test]
    fn jpeg_scan_limit_maps_to_input_limit_and_leaves_headers_inspectable() {
        use std::num::NonZeroU32;

        use crate::decoder::DecodeSource;
        use crate::geometry::Rect;
        use crate::memory::MemoryBudget;
        use crate::pipeline::{
            ImageFormat, InspectionLimits, ProcessingError, ProcessingErrorKind, inspect,
        };

        let bytes = include_bytes!(
            "../../codecs/libjxl-rs/tests/data/jpeg-reconstruction/rgb-progressive.jpg"
        );
        let metadata = inspect(bytes, ImageFormat::Jpeg, &InspectionLimits::default()).unwrap();
        assert_eq!((metadata.width, metadata.height), (31, 19));
        let mut source = JpegSource::new(bytes).unwrap();
        let error = super::start_scanlines(
            super::decoder(bytes).unwrap(),
            &source.output,
            NonZeroU32::MIN,
        )
        .err()
        .expect("a progressive JPEG exceeds one scan");
        let error = ProcessingError::from(error);
        assert_eq!(error.kind(), ProcessingErrorKind::InputLimitExceeded);
        assert_eq!(error.refusal_reason(), None);
        assert_eq!(error.to_string(), "JPEG input exceeds the 1-scan limit");

        let mut rows = 0;
        source
            .read_region(
                Rect::new(0, 0, metadata.width, metadata.height).unwrap(),
                &MemoryBudget::new(4096),
                &mut |_, _| {
                    rows += 1;
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(rows, metadata.height);
    }

    #[test]
    fn cropped_read_rejects_a_truncated_tail() {
        use crate::decoder::DecodeSource;
        use crate::geometry::Rect;
        use crate::memory::MemoryBudget;

        let complete = include_bytes!("../../tests/fixtures/sample.jpg");
        let missing_eoi = &complete[..complete.len() - 2];
        let mut source = JpegSource::new(missing_eoi).unwrap();
        assert_eq!(
            source.read_region(
                Rect::new(0, 0, 2, 1).unwrap(),
                &MemoryBudget::new(21),
                &mut |_, _| Ok(())
            ),
            Err(Error::DecodeFailed)
        );
    }

    /// Grayscale JPEG is emitted as one gray sample per pixel (2026-11-15),
    /// and a crop returns the same samples as the same rectangle of the
    /// full read, at odd offsets and at the far edges; libjpeg's
    /// gray-to-RGB output of the same file would repeat each sample three
    /// times (`gray_rgb_convert`), which is what the pipeline's expansion
    /// does.
    #[test]
    fn grayscale_is_emitted_as_gray_and_crops_match_the_full_read() {
        use crate::decoder::{ChannelLayout, DecodeSource, DecodedRow};
        use crate::geometry::Rect;
        use crate::memory::MemoryBudget;

        let bytes = include_bytes!("../../codecs/libjxl-rs/tests/data/ycbcr-jpeg-gray.jpg");
        let read = |region: Rect| {
            let mut source = JpegSource::new(bytes).unwrap();
            assert_eq!(source.info().layout, ChannelLayout::Gray);
            let mut rows = Vec::new();
            source
                .read_region(region, &MemoryBudget::new(1 << 20), &mut |_, row| {
                    let DecodedRow::U8(row) = row else {
                        panic!("JPEG rows are 8-bit")
                    };
                    assert_eq!(row.len(), region.width as usize);
                    rows.extend_from_slice(row);
                    Ok(())
                })
                .unwrap();
            rows
        };
        let size = JpegSource::new(bytes).unwrap().info().size;
        let (width, height) = (size.width, size.height);
        let full = read(Rect::new(0, 0, width, height).unwrap());
        // Odd offsets near the center, to the far edges.
        let (cx, cy) = ((width / 2) | 1, (height / 2) | 1);
        for (x, y, w, h) in [
            (1, 1, 5, 3),
            (cx, cy, width - cx, height - cy),
            (width - 1, 0, 1, height),
            (0, height - 1, width, 1),
            (7, 3, 9, 2),
        ] {
            let crop = read(Rect::new(x, y, w, h).unwrap());
            let mut want = Vec::new();
            for row in y..y + h {
                let start = (row * width + x) as usize;
                want.extend_from_slice(&full[start..start + w as usize]);
            }
            assert_eq!(crop, want, "({x}, {y}) {w} x {h}");
        }
        // libjpeg's own RGB output of the same file repeats each gray sample.
        let mut scanlines = super::decoder(bytes)
            .unwrap()
            .start(&super::output_options(ChannelLayout::Rgb))
            .unwrap();
        let mut row = vec![0_u8; scanlines.info().row_bytes()];
        for y in 0..height as usize {
            assert_eq!(scanlines.read_rows(&mut row).unwrap(), 1);
            let gray = &full[y * width as usize..(y + 1) * width as usize];
            for (rgb, &value) in row.as_chunks::<3>().0.iter().zip(gray) {
                assert_eq!(*rgb, [value; 3], "row {y}");
            }
        }
    }

    const PARIS_444: &[u8] = include_bytes!(
        "../../codecs/libavif-rs/upstream/libavif/tests/data/paris_exif_xmp_icc.jpg"
    );
    const PARIS_420: &[u8] = include_bytes!("../../tests/fixtures/decoder-work/paris-420.jpg");

    fn read_work(
        bytes: &[u8],
        region: crate::geometry::Rect,
    ) -> Result<crate::decoder::DecodeReport, Error> {
        use crate::decoder::DecodeSource;
        use crate::memory::MemoryBudget;
        JpegSource::new(bytes)?.read_region(region, &MemoryBudget::new(1 << 20), &mut |_, _| Ok(()))
    }

    /// Regression: skipping to the last row made libjpeg mark EOI as reached
    /// without parsing the skipped tail, so a top crop of a file truncated in
    /// its lower half finished cleanly. Both the 4:4:4 path and the 4:2:0
    /// context-row path must now fail closed.
    #[test]
    fn a_top_crop_of_a_file_truncated_below_it_fails_closed() {
        use crate::geometry::Rect;
        for bytes in [PARIS_444, PARIS_420] {
            let truncated = &bytes[..bytes.len() * 6 / 10];
            for region in [
                Rect::new(0, 0, 403, 8).unwrap(),
                Rect::new(50, 3, 20, 17).unwrap(),
            ] {
                assert!(read_work(bytes, region).is_ok());
                assert_eq!(
                    read_work(truncated, region).err(),
                    Some(Error::DecodeFailed),
                    "{region:?}"
                );
            }
        }
    }

    /// The codec output is libjpeg's iMCU-aligned column range over the
    /// requested rows; every row is entropy-decoded; reconstruction is only a
    /// lower bound because skipped partial iMCU rows and context rows are
    /// reconstructed inside libjpeg without being observable.
    #[test]
    fn crop_reports_codec_columns_overfetch_and_entropy_rows() {
        use crate::decoder::{CodecWork, WorkCount};
        use crate::geometry::Rect;
        let region = Rect::new(101, 50, 40, 20).unwrap();
        for (bytes, imcu) in [(PARIS_444, 8), (PARIS_420, 16)] {
            let report = read_work(bytes, region).unwrap();
            // One adapter context column on each side, then iMCU alignment of
            // the left edge; libjpeg keeps the requested right edge.
            let x = (region.x - 1) / imcu * imcu;
            let width = region.right() + 1 - x;
            assert_eq!(
                report.work,
                CodecWork {
                    request: region,
                    codec_output: Rect::new(x, 50, width, 20).unwrap(),
                    reconstructed_pixels: WorkCount::AtLeast(u64::from(width) * 21),
                    entropy_rows: WorkCount::Exact(302),
                },
                "iMCU width {imcu}"
            );
            assert_eq!(
                report.work.overfetch_pixels(),
                u64::from(width - 40) * 20,
                "iMCU width {imcu}"
            );
            assert_eq!(report.known_full_frame_buffers, 0);
            assert_eq!(report.peak_engine_managed_bytes, width as usize * 3);
        }
        // A full-width request has no column overfetch and no extra tail row
        // when it ends at the bottom.
        let full = read_work(PARIS_444, Rect::new(0, 0, 403, 302).unwrap()).unwrap();
        assert_eq!(full.work.overfetch_pixels(), 0);
        assert_eq!(
            full.work.reconstructed_pixels,
            WorkCount::AtLeast(403 * 302)
        );
    }

    #[test]
    fn malformed_icc_is_not_treated_as_untagged_color() {
        let jpeg = include_bytes!("../../tests/fixtures/sample.jpg");
        // The marker promises two ICC chunks, but only the first is present.
        let payload = b"ICC_PROFILE\0\x01\x02bad";
        let length = u16::try_from(payload.len() + 2).unwrap().to_be_bytes();
        let tagged = [&jpeg[..2], &[0xff, 0xe2], &length, payload, &jpeg[2..]].concat();
        assert_eq!(JpegSource::new(&tagged).err(), Some(Error::DecodeFailed));
    }

    #[test]
    fn reads_an_orientation_stored_as_long() {
        use crate::decoder::DecodeSource;
        use crate::orientation::Orientation;
        // Some cameras write the tag as LONG; such photos must not fail closed.
        let file = with_exif(&tiff(true, 0x0112, 4, 1, 6));
        assert_eq!(
            JpegSource::new(&file).unwrap().orientation(),
            Orientation::from_exif(6).unwrap()
        );
    }

    #[test]
    fn exif_orientation_is_reported_and_invalid_values_fail_closed() {
        use crate::decoder::DecodeSource;
        use crate::orientation::Orientation;
        for orientation in 1..=8 {
            let file = with_exif(&tiff(true, 0x0112, 3, 1, orientation));
            let source = JpegSource::new(&file).unwrap();
            assert_eq!(
                source.orientation(),
                Orientation::from_exif(orientation).unwrap()
            );
        }
        for invalid in [0, 9] {
            assert_eq!(
                JpegSource::new(&with_exif(&tiff(false, 0x0112, 3, 1, invalid))).err(),
                Some(Error::UnsupportedImageTransform)
            );
        }
        let untagged_file = with_exif(&tiff(true, 0x010f, 2, 4, 0));
        let untagged = JpegSource::new(&untagged_file).unwrap();
        assert!(untagged.orientation().is_identity());
        assert_eq!(
            JpegSource::new(&with_exif(b"MM\0*garbage")).err(),
            Some(Error::DecodeFailed)
        );
    }

    struct SynthBitWriter<'a>(&'a mut Vec<u8>, u32, u8);

    impl SynthBitWriter<'_> {
        fn bits(&mut self, val: u32, n: u8) {
            if n == 0 {
                return;
            }
            self.1 = (self.1 << n) | (val & ((1u32 << n) - 1));
            self.2 += n;
            while self.2 >= 8 {
                self.2 -= 8;
                let b = ((self.1 >> self.2) & 0xFF) as u8;
                self.0.push(b);
                if b == 0xFF {
                    self.0.push(0x00);
                }
            }
        }

        fn flush(&mut self) {
            if self.2 > 0 {
                let pad = 8 - self.2;
                self.bits((1u32 << pad) - 1, pad);
            }
        }
    }

    struct SynthTables {
        dc_bits: [u8; 16],
        dc_vals: [u8; 12],
        ac_bits: [u8; 16],
        ac_vals: [u8; 162],
        dc_codes: [(u16, u8); 256],
        ac_codes: [(u16, u8); 256],
    }

    fn synth_huffman_tables() -> SynthTables {
        const DC_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
        const DC_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        const AC_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
        const AC_VALS: [u8; 162] = [
            0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51,
            0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1,
            0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18,
            0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39,
            0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57,
            0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75,
            0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92,
            0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
            0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3,
            0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8,
            0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2,
            0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
        ];
        fn build_codes(bits: &[u8; 16], vals: &[u8]) -> [(u16, u8); 256] {
            let mut codes = [(0u16, 0u8); 256];
            let mut code = 0u32;
            let mut idx = 0usize;
            for (l, &cnt) in bits.iter().enumerate() {
                for _ in 0..cnt {
                    codes[usize::from(vals[idx])] =
                        (u16::try_from(code).unwrap(), u8::try_from(l + 1).unwrap());
                    code += 1;
                    idx += 1;
                }
                code <<= 1;
            }
            codes
        }
        SynthTables {
            dc_bits: DC_BITS,
            dc_vals: DC_VALS,
            ac_bits: AC_BITS,
            ac_vals: AC_VALS,
            dc_codes: build_codes(&DC_BITS, &DC_VALS),
            ac_codes: build_codes(&AC_BITS, &AC_VALS),
        }
    }

    fn synth_cat_bits(val: i16) -> (u8, u32) {
        if val == 0 {
            return (0, 0);
        }
        let abs = val.unsigned_abs();
        let cat = u8::try_from(16 - abs.leading_zeros()).unwrap();
        let bits = if val > 0 {
            u32::from(abs)
        } else {
            u32::from(abs ^ ((1u16 << cat) - 1))
        };
        (cat, bits)
    }

    fn synth_dc_val(ci: usize, bx: usize, by: usize) -> i16 {
        i16::try_from((bx * 5 + by * 7 + ci * 13) % 37).unwrap() - 18
    }

    fn synth_ac1_val(ci: usize, bx: usize, by: usize) -> i16 {
        i16::try_from((bx * 3 + by * 11 + ci * 5) % 15).unwrap() - 7
    }

    fn write_synth_headers(
        out: &mut Vec<u8>,
        tables: &SynthTables,
        width: u16,
        height: u16,
        comps: &[(u8, u8, u8)],
        restart_interval: u16,
        progressive: bool,
    ) {
        out.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xDB, 0x00, 67, 0x00]);
        out.extend_from_slice(&[8u8; 64]);
        let dc_len = u16::try_from(19 + tables.dc_vals.len())
            .unwrap()
            .to_be_bytes();
        out.extend_from_slice(&[0xFF, 0xC4, dc_len[0], dc_len[1], 0x00]);
        out.extend_from_slice(&tables.dc_bits);
        out.extend_from_slice(&tables.dc_vals);
        let ac_len = u16::try_from(19 + tables.ac_vals.len())
            .unwrap()
            .to_be_bytes();
        out.extend_from_slice(&[0xFF, 0xC4, ac_len[0], ac_len[1], 0x10]);
        out.extend_from_slice(&tables.ac_bits);
        out.extend_from_slice(&tables.ac_vals);

        let sof_marker = if progressive { 0xC2 } else { 0xC0 };
        let frame_len = u16::try_from(8 + 3 * comps.len()).unwrap().to_be_bytes();
        out.extend_from_slice(&[0xFF, sof_marker, frame_len[0], frame_len[1], 8]);
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.push(u8::try_from(comps.len()).unwrap());
        for &(id, h, v) in comps {
            out.extend_from_slice(&[id, (h << 4) | v, 0]);
        }
        if !progressive && restart_interval > 0 {
            out.extend_from_slice(&[0xFF, 0xDD, 0x00, 0x04]);
            out.extend_from_slice(&restart_interval.to_be_bytes());
        }
    }

    /// Minimal pure-Rust Annex-K JPEG generator for large parallel decode tests
    /// inside the engine crate (no external binary or large binary fixtures).
    fn synth_large_jpeg(
        width: u16,
        height: u16,
        comps: &[(u8, u8, u8)],
        restart_interval: u16,
        progressive: bool,
    ) -> Vec<u8> {
        let tables = synth_huffman_tables();
        let max_h = comps.iter().map(|c| usize::from(c.1)).max().unwrap();
        let max_v = comps.iter().map(|c| usize::from(c.2)).max().unwrap();
        let mcu_cols = usize::from(width).div_ceil(max_h * 8);
        let mcu_rows = usize::from(height).div_ceil(max_v * 8);

        let mut out = Vec::new();
        write_synth_headers(
            &mut out,
            &tables,
            width,
            height,
            comps,
            restart_interval,
            progressive,
        );

        let scan_len = u16::try_from(6 + 2 * comps.len()).unwrap().to_be_bytes();
        out.extend_from_slice(&[0xFF, 0xDA, scan_len[0], scan_len[1]]);
        out.push(u8::try_from(comps.len()).unwrap());
        for &(id, _, _) in comps {
            out.extend_from_slice(&[id, 0x00]);
        }
        out.extend_from_slice(if progressive {
            &[0x00, 0x00, 0x00]
        } else {
            &[0x00, 0x3F, 0x00]
        });

        let total_mcus = mcu_cols * mcu_rows;
        let mut mcu_idx = 0usize;
        let mut rst = 0u8;
        let mut last_dc = [0i16; 4];
        {
            let mut w = SynthBitWriter(&mut out, 0, 0);
            for my in 0..mcu_rows {
                for mx in 0..mcu_cols {
                    for (ci, &(_, h, v)) in comps.iter().enumerate() {
                        for dy in 0..usize::from(v) {
                            for dx in 0..usize::from(h) {
                                let bx = mx * usize::from(h) + dx;
                                let by = my * usize::from(v) + dy;
                                let dc = synth_dc_val(ci, bx, by);
                                let (cat, bits) = synth_cat_bits(dc - last_dc[ci]);
                                last_dc[ci] = dc;
                                let (c, l) = tables.dc_codes[usize::from(cat)];
                                w.bits(u32::from(c), l);
                                w.bits(bits, cat);
                                if !progressive {
                                    let ac = synth_ac1_val(ci, bx, by);
                                    if ac != 0 {
                                        let (acat, abits) = synth_cat_bits(ac);
                                        let (c, l) = tables.ac_codes[usize::from(acat)];
                                        w.bits(u32::from(c), l);
                                        w.bits(abits, acat);
                                    }
                                    let (eob_c, eob_l) = tables.ac_codes[0];
                                    w.bits(u32::from(eob_c), eob_l);
                                }
                            }
                        }
                    }
                    mcu_idx += 1;
                    if !progressive
                        && restart_interval > 0
                        && mcu_idx < total_mcus
                        && mcu_idx.is_multiple_of(usize::from(restart_interval))
                    {
                        w.flush();
                        w.0.push(0xFF);
                        w.0.push(0xD0 + (rst & 7));
                        rst = (rst + 1) & 7;
                        last_dc = [0; 4];
                    }
                }
            }
            w.flush();
        }
        if progressive {
            for (ci, &(id, h, v)) in comps.iter().enumerate() {
                let wb = (usize::from(width) * usize::from(h)).div_ceil(max_h * 8);
                let hb = (usize::from(height) * usize::from(v)).div_ceil(max_v * 8);
                out.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 0x01, id, 0x00, 0x01, 0x3F, 0x00]);
                let mut w = SynthBitWriter(&mut out, 0, 0);
                for by in 0..hb {
                    for bx in 0..wb {
                        let ac = synth_ac1_val(ci, bx, by);
                        if ac != 0 {
                            let (acat, abits) = synth_cat_bits(ac);
                            let (c, l) = tables.ac_codes[usize::from(acat)];
                            w.bits(u32::from(c), l);
                            w.bits(abits, acat);
                        }
                        let (eob_c, eob_l) = tables.ac_codes[0];
                        w.bits(u32::from(eob_c), eob_l);
                    }
                }
                w.flush();
            }
        }
        out.extend_from_slice(&[0xFF, 0xD9]);
        out
    }

    #[test]
    fn parallel_jpeg_source_is_bit_identical_across_modes_crops_and_budgets() {
        use crate::decoder::{DecodeSource, DecodedRow};
        use crate::geometry::Rect;
        use crate::memory::MemoryBudget;

        let yuv420 = &[(1, 2, 2), (2, 1, 1), (3, 1, 1)];
        let yuv444 = &[(1, 1, 1), (2, 1, 1), (3, 1, 1)];
        let gray = &[(1, 1, 1)];

        let cases = [
            (
                "non-dri-420-odd",
                synth_large_jpeg(641, 513, yuv420, 0, false),
            ),
            ("dri-420-row", synth_large_jpeg(641, 513, yuv420, 41, false)),
            (
                "dri-420-odd-mcu",
                synth_large_jpeg(641, 513, yuv420, 17, false),
            ),
            (
                "non-dri-444-odd",
                synth_large_jpeg(643, 515, yuv444, 0, false),
            ),
            ("dri-gray-odd", synth_large_jpeg(647, 521, gray, 81, false)),
            (
                "progressive-420",
                synth_large_jpeg(641, 513, yuv420, 0, true),
            ),
        ];

        let read_with = |bytes: &[u8],
                         region: Rect,
                         threads: usize,
                         limit: usize,
                         headroom: usize,
                         half: bool| {
            let mut src = JpegSource::new(bytes).unwrap();
            if half {
                assert!(src.try_half_scale());
            }
            src.set_decode_threads(threads);
            src.set_downstream_headroom(headroom);
            let mut pixels = Vec::new();
            let mut expected_y = region.y;
            let report = src
                .read_region(region, &MemoryBudget::new(limit), &mut |y, row| {
                    assert_eq!(y, expected_y);
                    expected_y += 1;
                    let DecodedRow::U8(samples) = row else {
                        panic!("8-bit JPEG expected")
                    };
                    pixels.extend_from_slice(samples);
                    Ok(())
                })
                .unwrap();
            (pixels, report)
        };

        for (label, bytes) in &cases {
            let size = JpegSource::new(bytes).unwrap().info().size;
            let full = Rect::new(0, 0, size.width, size.height).unwrap();
            let crop = Rect::new(19, 23, size.width - 41, size.height - 55).unwrap();
            for region in [full, crop] {
                let (ref_px, ref_rep) = read_with(bytes, region, 1, 64 << 20, 0, false);
                for threads in [0, 2, 4, 8] {
                    let (par_px, par_rep) = read_with(bytes, region, threads, 64 << 20, 0, false);
                    assert_eq!(par_px, ref_px, "{label} {region:?} threads={threads}");
                    assert_eq!(par_rep.work, ref_rep.work, "{label} work report");
                    assert_eq!(par_rep.rows, ref_rep.rows, "{label} rows");
                }
                // Tight budget + downstream headroom falls back cleanly without BudgetExceeded.
                let exact_row_budget = ref_rep.peak_engine_managed_bytes;
                let (tight_px, _) =
                    read_with(bytes, region, 4, exact_row_budget, exact_row_budget, false);
                assert_eq!(tight_px, ref_px, "{label} tight budget fallback");
            }
        }

        // Half-scale parallel decode (1024x1024 -> 512x512) matches 1 thread bit-for-bit.
        let even = synth_large_jpeg(1024, 1024, yuv420, 64, false);
        let half_rect = Rect::new(0, 0, 512, 512).unwrap();
        let (h1, _) = read_with(&even, half_rect, 1, 64 << 20, 0, true);
        let (h4, _) = read_with(&even, half_rect, 4, 64 << 20, 0, true);
        assert_eq!(h4, h1, "half-scale DRI parallel mismatch");

        // Truncated tail with decode_threads > 1 still fails closed.
        let truncated = &cases[1].1[..cases[1].1.len() * 7 / 10];
        let mut src = JpegSource::new(truncated).unwrap();
        src.set_decode_threads(4);
        assert_eq!(
            src.read_region(
                Rect::new(0, 0, 641, 400).unwrap(),
                &MemoryBudget::new(64 << 20),
                &mut |_, _| Ok(())
            ),
            Err(Error::DecodeFailed)
        );
    }

    #[test]
    fn thread_spawn_and_oom_errors_map_to_resource_exhausted() {
        use super::CodecFailure;
        use crate::pipeline::{ProcessingError, ProcessingErrorKind};
        use jpeg::decode::Message;
        use jpeg::jerror::J_MESSAGE_CODE;

        let spawn_failure = super::map_jpeg_error(jpeg::decode::Error::ThreadSpawn);
        assert_eq!(spawn_failure, CodecFailure::ThreadSpawn);
        let spawn_err = Error::from(spawn_failure);
        assert_eq!(spawn_err, Error::ThreadSpawnFailed);
        assert_eq!(
            ProcessingError::from(spawn_err).kind(),
            ProcessingErrorKind::ResourceExhausted
        );

        let oom_failure = super::map_jpeg_error(jpeg::decode::Error::Library(Message {
            code: J_MESSAGE_CODE::JERR_OUT_OF_MEMORY,
            text: "Insufficient memory".to_owned(),
        }));
        assert_eq!(oom_failure, CodecFailure::Allocation);
        let oom_err = Error::from(oom_failure);
        assert_eq!(oom_err, Error::AllocationFailed);
        assert_eq!(
            ProcessingError::from(oom_err).kind(),
            ProcessingErrorKind::ResourceExhausted
        );

        let corrupt_failure = super::map_jpeg_error(jpeg::decode::Error::Library(Message {
            code: J_MESSAGE_CODE::JERR_NO_SOI,
            text: "Not a JPEG file".to_owned(),
        }));
        assert_eq!(corrupt_failure, CodecFailure::Malformed);
        let corrupt_err = Error::from(corrupt_failure);
        assert_eq!(corrupt_err, Error::DecodeFailed);
        assert_eq!(
            ProcessingError::from(corrupt_err).kind(),
            ProcessingErrorKind::MalformedInput
        );
    }
}
