//! Read-only AVIF bridge via the workspace libavif port, decoding AV1 with
//! the chosen [`AvifDecoder`]: the dav1d port by default since 2026-11-22,
//! or the libaom port, the reference decoder every read used before.
//!
//! The constructor only parses container metadata and the AV1 sequence
//! header, so callers can apply their color policy before any pixel decode.
//! A region request decodes a full frame into an engine-budgeted RGB buffer;
//! codec scratch remains opaque and outside that budget.
//!
//! libavif converts YUV to full-range RGB with nearest-neighbor chroma
//! upsampling. The adapter reports that rendered meaning as CICP
//! `[primaries, transfer, 0, 1]`, or, when the item has a `colr` ICC
//! profile, as that profile alone: MIAF gives the profile the color
//! primaries and transfer, and `nclx` only the matrix and range, which
//! libavif has already applied (owner decision 2026-11-15). It fails closed when the container `nclx` disagrees with the
//! bitstream and for `clap`. Monochrome input is emitted as gray (libavif's
//! `GRAY`/`GRAYA` output, the converted Y plane), which the pipeline expands
//! to RGB with every other gray input (ADR-0043 D2). `irot`/`imir` are reported
//! as the source orientation and applied by the pipeline (ADR-0019).
//! 10/12-bit input is emitted as normalized float samples.

use ferrisma_avif_read::{Codec, ContainerFindings, Decoder, ReadError, Samples, StrictReadError};

use super::CodecFailure;
#[cfg(test)]
use super::avif_meta::PrimaryProperties;
use super::avif_meta::{Nclx, SequenceColor};
use crate::color::AlphaMode;
use crate::decoder::{
    ChannelLayout, CodecWork, DecodeAccess, DecodeReport, DecodeSource, DecodedRow, DecoderInfo,
    SampleType,
};
use crate::discarded::{Discarded, DiscardedSet};
use crate::error::Error;
use crate::geometry::{Rect, Size};
use crate::memory::MemoryBudget;
use crate::orientation::Orientation;
use crate::pipeline::AvifDecoder;

fn codec(decoder: AvifDecoder) -> Codec {
    match decoder {
        AvifDecoder::Dav1d => Codec::Dav1d,
        AvifDecoder::Libaom => Codec::Libaom,
    }
}

pub(super) fn map_read_error(error: ReadError) -> CodecFailure {
    match error {
        ReadError::Allocation => CodecFailure::Allocation,
        ReadError::ThreadSpawn => CodecFailure::ThreadSpawn,
        ReadError::InvalidInput | ReadError::OutputSize => CodecFailure::Malformed,
        ReadError::Unsupported => CodecFailure::UnsupportedCodecLayout,
        ReadError::ProfileTooLarge => CodecFailure::ProfileTooLarge,
        ReadError::Animation => CodecFailure::Animation,
        ReadError::PixelLimit { pixels, limit } => CodecFailure::PixelLimit { pixels, limit },
    }
}

pub(super) fn map_strict_error(error: StrictReadError) -> CodecFailure {
    match error {
        StrictReadError::Read(error) => map_read_error(error),
        StrictReadError::AlphaOrientationMismatch => CodecFailure::AlphaOrientationMismatch,
        StrictReadError::UnsupportedImageTransform => CodecFailure::UnsupportedTransform,
        StrictReadError::UnsupportedEssentialProperty(kind) => {
            CodecFailure::UnsupportedEssentialProperty(kind)
        }
    }
}

/// H.273 table 4 treats these matrix codes as equivalent BT.601 transforms.
fn same_decode_matrix(signalled: u16, bitstream: u8) -> bool {
    let bt601 = |code: u16| matches!(code, 2 | 5 | 6);
    signalled == u16::from(bitstream) || (bt601(signalled) && bt601(u16::from(bitstream)))
}

/// Describe the RGB samples emitted for this file as CICP, or `None` when
/// neither the container nor the bitstream specifies primaries or transfer.
fn rendered_cicp_from_signals(
    nclx: Option<Nclx>,
    sequence: SequenceColor,
) -> Result<Option<[u8; 4]>, Error> {
    // Constant-luminance BT.2020 needs a separately verified output contract.
    if sequence.matrix == 10 {
        return Err(CodecFailure::UnsupportedLayout.into());
    }
    let (primaries, transfer) = if let Some(nclx) = nclx {
        let field_conflicts =
            |container: u16, bitstream: u8| bitstream != 2 && container != u16::from(bitstream);
        if !same_decode_matrix(nclx.matrix, sequence.matrix)
            || nclx.full_range != sequence.full_range
            || field_conflicts(nclx.primaries, sequence.primaries)
            || field_conflicts(nclx.transfer, sequence.transfer)
        {
            return Err(CodecFailure::ContradictoryColorSignals.into());
        }
        (
            u8::try_from(nclx.primaries).map_err(|_| CodecFailure::UnsupportedColorEncoding)?,
            u8::try_from(nclx.transfer).map_err(|_| CodecFailure::UnsupportedColorEncoding)?,
        )
    } else {
        (sequence.primaries, sequence.transfer)
    };
    if primaries == 2 && transfer == 2 {
        return Ok(None);
    }
    // Issue #519 (ADR-0043): monochrome samples have no chromaticity primaries.
    // With a D65 white point (H.273 primaries 1, 5, 6, 7, 9, 12, 22) or
    // unspecified primaries (2) beside an explicit transfer, R = G = B in any
    // D65 RGB space, so normalize primaries to sRGB (1) just like gray JPEG XL.
    let primaries = if sequence.monochrome && matches!(primaries, 1 | 2 | 5 | 6 | 7 | 9 | 12 | 22) {
        1
    } else {
        primaries
    };
    // Emitted samples are RGB (identity matrix) at full range.
    Ok(Some([primaries, transfer, 0, 1]))
}

#[cfg(test)]
pub(crate) fn rendered_cicp(
    properties: &PrimaryProperties,
    sequence: SequenceColor,
) -> Result<Option<[u8; 4]>, Error> {
    rendered_cicp_from_signals(properties.nclx, sequence)
}

/// The libavif output for an adapter layout.
fn samples(layout: ChannelLayout) -> Samples {
    match layout {
        ChannelLayout::Gray => Samples::Gray,
        ChannelLayout::GrayAlpha => Samples::GrayAlpha,
        ChannelLayout::Rgba => Samples::Rgba,
        _ => Samples::Rgb,
    }
}

/// What the read leaves out of the output (ADR-0042 D2).
/// A precision reduction is the pipeline's to report: it depends on the
/// output depth (ADR-0021, amendment of 2026-11-15).
fn discards(
    findings: ContainerFindings,
    unknown_non_hdr_properties: bool,
    has_icc: bool,
    premultiplied: bool,
) -> DiscardedSet {
    let mut discarded = DiscardedSet::default();
    discarded.insert_if(findings.gain_map, Discarded::GainMap);
    discarded.insert_if(findings.exif, Discarded::Exif);
    discarded.insert_if(findings.xmp, Discarded::Xmp);
    discarded.insert_if(findings.other_metadata, Discarded::OtherMetadata);
    discarded.insert_if(has_icc, Discarded::IccProfile);
    discarded.insert_if(unknown_non_hdr_properties, Discarded::UnknownContainerData);
    // libavif un-premultiplies: the wrapper requests straight RGB.
    discarded.insert_if(premultiplied, Discarded::Unpremultiplied);
    discarded
}

/// Native planar YUV metadata extracted from the parsed AVIF container and
/// AV1 sequence header before any pixel decode (ADR-0046, issue #57).
#[cfg(feature = "avif-write")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AvifNativeYuvInfo {
    pub yuv_format: ferrisma_avif_read::YuvFormat,
    pub yuv_range: ferrisma_avif_read::YuvRange,
    pub chroma_sample_position: ferrisma_avif_read::ChromaSamplePosition,
    pub color_primaries: u16,
    pub transfer_characteristics: u16,
    pub matrix_coefficients: u16,
    pub has_alpha: bool,
    pub alpha_premultiplied: bool,
    pub depth: u8,
}

pub(crate) struct AvifSource<'a> {
    decoder: Decoder<'a>,
    decoded: bool,
    info: DecoderInfo,
    #[cfg(feature = "avif-write")]
    native_yuv: AvifNativeYuvInfo,
    orientation: Orientation,
    discarded: DiscardedSet,
    hdr_metadata: crate::hdr::SourceHdrMetadata,
}

impl<'a> AvifSource<'a> {
    /// Parse the ISOBMFF container once into a retained decoder handle and
    /// check frame dimensions, transforms, essential properties, and color
    /// signals *before* the decoder allocates a pixel surface. This is not an
    /// RSS limit: parsing and the later decode can still allocate opaque codec
    /// memory.
    #[allow(clippy::too_many_lines)] // The checks stay in the order they run.
    pub(crate) fn new_bounded(
        bytes: &'a [u8],
        max_pixels: u64,
        avif_decoder: AvifDecoder,
    ) -> Result<Self, Error> {
        let (decoder, decoded_info) = Decoder::parse_strict(bytes, max_pixels, codec(avif_decoder))
            .map_err(map_strict_error)?;
        let container = decoded_info.container;
        // irot/imir are applied by the pipeline (ADR-0019); clap and an imir
        // that precedes irot are not supported yet.
        if container.clean_aperture || container.mirror_before_rotation {
            return Err(CodecFailure::UnsupportedTransform.into());
        }
        let orientation = Orientation::from_avif(container.rotation, container.mirror)
            .ok_or(CodecFailure::UnsupportedTransform)?;
        let size = Size::new(decoded_info.width, decoded_info.height)?;
        let rendered_pixels = u64::from(size.width) * u64::from(size.height);
        if rendered_pixels > max_pixels {
            return Err(CodecFailure::PixelLimit {
                pixels: rendered_pixels,
                limit: max_pixels,
            }
            .into());
        }
        let coded_pixels = u64::from(decoded_info.sequence.max_width)
            .checked_mul(u64::from(decoded_info.sequence.max_height))
            .ok_or(Error::GeometryOverflow)?;
        if coded_pixels > max_pixels {
            return Err(CodecFailure::PixelLimit {
                pixels: coded_pixels,
                limit: max_pixels,
            }
            .into());
        }
        let sequence = SequenceColor {
            bit_depth: decoded_info.sequence.depth,
            monochrome: decoded_info.sequence.monochrome,
            primaries: decoded_info.sequence.primaries,
            transfer: decoded_info.sequence.transfer,
            matrix: decoded_info.sequence.matrix,
            full_range: decoded_info.sequence.full_range,
        };
        let container_nclx = container.nclx.map(|nclx| Nclx {
            primaries: nclx.primaries,
            transfer: nclx.transfer,
            matrix: nclx.matrix,
            full_range: nclx.full_range,
        });
        // The container/bitstream consistency checks run either way.
        let signalled_cicp = rendered_cicp_from_signals(container_nclx, sequence)?;
        // MIAF (ISO/IEC 23000-22, 7.3.6.4): with an ICC `colr` the profile
        // governs color primaries and transfer; matrix coefficients and range
        // come from `nclx`, and libavif's YUV-to-RGB conversion has used
        // them. The emitted RGB samples are therefore described by the
        // profile alone (owner decision 2026-11-15, ADR-0015); without
        // `UseRenderedIcc` the file is refused like any ICC file. Until then
        // the `nclx` primaries and transfer were reported beside the
        // profile and had to agree with it (`CicpBesideIcc`).
        let rendered_cicp = if decoded_info.icc.is_some() {
            None
        } else {
            signalled_cicp
        };
        let has_alpha = decoded_info.alpha;
        if decoded_info.image_count > 1 {
            return Err(CodecFailure::Animation.into());
        }
        if decoded_info.depth != u32::from(sequence.bit_depth)
            || decoded_info.image_count != 1
            || decoded_info.alpha_premultiplied && !has_alpha
        {
            return Err(CodecFailure::Malformed.into());
        }
        if decoded_info.transform_flags & 2 != 0 {
            return Err(CodecFailure::UnsupportedTransform.into());
        }
        // libavif's parsed image describes container signaling. Retain the
        // independent AV1 sequence-header check above for emitted RGB meaning.
        if let Some(nclx) = container.nclx
            && (decoded_info.primaries != nclx.primaries
                || decoded_info.transfer != nclx.transfer
                || decoded_info.matrix != nclx.matrix
                || decoded_info.full_range != nclx.full_range)
        {
            return Err(CodecFailure::ContradictoryColorSignals.into());
        }
        let discarded = discards(
            container.findings,
            decoded_info.unknown_non_hdr_properties,
            decoded_info.icc.is_some(),
            has_alpha && decoded_info.alpha_premultiplied,
        );
        let hdr_metadata = crate::hdr::SourceHdrMetadata {
            clli: decoded_info.clli.map(|c| crate::hdr::HdrContentLightLevel {
                max_cll: c.max_cll,
                max_fall: c.max_pall,
            }),
            has_mdcv: decoded_info.has_mdcv,
            jxl_intensity_target: None,
        };
        let layout = match (sequence.monochrome, has_alpha) {
            (true, false) => ChannelLayout::Gray,
            (true, true) => ChannelLayout::GrayAlpha,
            (false, false) => ChannelLayout::Rgb,
            (false, true) => ChannelLayout::Rgba,
        };
        let info = DecoderInfo {
            // AV1 `BitDepth`; libavif's alpha item has the color depth.
            depth: sequence.bit_depth,
            size,
            layout,
            sample: if sequence.bit_depth > 8 {
                SampleType::F32
            } else {
                SampleType::U8
            },
            alpha: if has_alpha {
                // The wrapper requests straight RGB output from libavif.
                AlphaMode::Straight
            } else {
                AlphaMode::Opaque
            },
            access: DecodeAccess::FullFrameFallback,
            rendered_icc: decoded_info.icc,
            rendered_cicp,
        };
        #[cfg(feature = "avif-write")]
        let native_yuv = AvifNativeYuvInfo {
            yuv_format: decoded_info.yuv_format,
            yuv_range: if container
                .nclx
                .map_or(sequence.full_range, |nclx| nclx.full_range)
            {
                ferrisma_avif_read::YuvRange::Full
            } else {
                ferrisma_avif_read::YuvRange::Limited
            },
            chroma_sample_position: decoded_info.chroma_sample_position,
            color_primaries: container
                .nclx
                .map_or(u16::from(sequence.primaries), |nclx| nclx.primaries),
            transfer_characteristics: container
                .nclx
                .map_or(u16::from(sequence.transfer), |nclx| nclx.transfer),
            matrix_coefficients: container
                .nclx
                .map_or(u16::from(sequence.matrix), |nclx| nclx.matrix),
            has_alpha,
            alpha_premultiplied: has_alpha && decoded_info.alpha_premultiplied,
            depth: sequence.bit_depth,
        };
        Ok(Self {
            decoder,
            decoded: false,
            info,
            #[cfg(feature = "avif-write")]
            native_yuv,
            orientation,
            discarded,
            hdr_metadata,
        })
    }

    #[cfg(feature = "avif-write")]
    pub(crate) fn native_yuv_info(&self) -> AvifNativeYuvInfo {
        self.native_yuv
    }

    #[cfg(feature = "avif-write")]
    pub(crate) fn decode_native_yuv(&mut self) -> Result<ferrisma_avif_read::YuvFrame<'_>, Error> {
        let frame = self.decoder.decode_yuv().map_err(map_read_error)?;
        self.decoded = true;
        Ok(frame)
    }

    #[cfg(test)]
    pub(crate) fn new(bytes: &'a [u8]) -> Result<Self, Error> {
        Self::new_bounded(bytes, 100_000_000, AvifDecoder::default())
    }
}

impl DecodeSource for AvifSource<'_> {
    fn info(&self) -> &DecoderInfo {
        &self.info
    }

    fn orientation(&self) -> Orientation {
        self.orientation
    }

    fn discarded(&self) -> DiscardedSet {
        self.discarded
    }

    fn hdr_metadata(&self) -> crate::hdr::SourceHdrMetadata {
        self.hdr_metadata
    }

    fn set_decode_threads(&mut self, threads: usize) {
        // libavif's nearest-neighbor YUV-to-RGB conversion uses them (its
        // jobs own disjoint rows), and with the dav1d default so does the
        // AV1 decode (dav1d's task pool; its output does not depend on the
        // count). The libaom reference keeps its decode on one thread for
        // its memory (see `Decoder::set_threads`).
        self.decoder
            .set_threads(u32::try_from(threads).unwrap_or(u32::MAX));
    }

    fn read_region(
        &mut self,
        region: Rect,
        budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        if !region.fits(self.info.size) {
            return Err(Error::OutOfBounds);
        }
        let size = self.info.size;
        let channels = usize::from(self.info.layout.channels());
        let full_samples = usize::try_from(size.width)
            .map_err(|_| Error::GeometryOverflow)?
            .checked_mul(usize::try_from(size.height).map_err(|_| Error::GeometryOverflow)?)
            .and_then(|pixels| pixels.checked_mul(channels))
            .ok_or(Error::GeometryOverflow)?;
        let row_samples = usize::try_from(region.width)
            .map_err(|_| Error::GeometryOverflow)?
            .checked_mul(channels)
            .ok_or(Error::GeometryOverflow)?;
        let left = usize::try_from(region.x).map_err(|_| Error::GeometryOverflow)?;
        let stride = usize::try_from(size.width)
            .map_err(|_| Error::GeometryOverflow)?
            .checked_mul(channels)
            .ok_or(Error::GeometryOverflow)?;
        if self.info.sample == SampleType::U8 {
            let mut frame = budget.allocate(full_samples)?;
            self.decoder
                .decode_u8_samples(
                    frame.as_mut_slice(),
                    size.width,
                    size.height,
                    samples(self.info.layout),
                )
                .map_err(map_read_error)?;
            self.decoded = true;
            for y in region.y..region.bottom() {
                let start = usize::try_from(y)
                    .map_err(|_| Error::GeometryOverflow)?
                    .checked_mul(stride)
                    .and_then(|n| n.checked_add(left * channels))
                    .ok_or(Error::GeometryOverflow)?;
                sink(
                    y,
                    DecodedRow::U8(&frame.as_slice()[start..start + row_samples]),
                )?;
            }
        } else {
            let mut frame = budget.allocate_typed::<u16>(full_samples)?;
            let mut scratch = budget.allocate_typed::<f32>(row_samples)?;
            self.decoder
                .decode_u16_samples(
                    frame.as_mut_slice(),
                    size.width,
                    size.height,
                    samples(self.info.layout),
                )
                .map_err(map_read_error)?;
            self.decoded = true;
            for y in region.y..region.bottom() {
                let start = usize::try_from(y)
                    .map_err(|_| Error::GeometryOverflow)?
                    .checked_mul(stride)
                    .and_then(|n| n.checked_add(left * channels))
                    .ok_or(Error::GeometryOverflow)?;
                for (dst, &sample) in scratch
                    .as_mut_slice()
                    .iter_mut()
                    .zip(&frame.as_slice()[start..start + row_samples])
                {
                    *dst = f32::from(sample) / 65_535.0;
                }
                sink(y, DecodedRow::F32(scratch.as_slice()))?;
            }
        }
        Ok(DecodeReport {
            requested: region,
            access: DecodeAccess::FullFrameFallback,
            rows: u64::from(region.height),
            output_sample_bytes: u64::from(region.width)
                * u64::from(region.height)
                * channels as u64
                * if self.info.sample == SampleType::F32 {
                    4
                } else {
                    1
                },
            known_full_frame_buffers: 1,
            peak_engine_managed_bytes: budget.snapshot().peak,
            opaque_codec_memory_unbounded: true,
            engine_buffer_bytes: 0,
            engine_copied_bytes: 0,
            // AV1 has no region decode in this path: every request decodes and
            // converts the whole frame (ADR-0031).
            work: CodecWork::full_frame(region, size),
        })
    }
}

#[cfg(all(test, feature = "avif-write"))]
mod tests {
    use super::{AvifSource, Decoder};
    use crate::decoder::{DecodeSource, DecodedRow, SampleType};
    use crate::error::Error;
    use crate::geometry::{Rect, Size};
    use crate::memory::MemoryBudget;

    /// A 6x4 AVIF from the workspace writer (the rav1e sink until
    /// 2026-11-15).
    fn encoded() -> Vec<u8> {
        crate::own_avif::encode_for_test(
            6,
            4,
            crate::pipeline::ChromaSubsampling::Yuv444,
            90.0,
            |_| [200, 40, 90, 255].repeat(6),
        )
    }

    fn nclx_offset(file: &[u8]) -> usize {
        file.windows(8).position(|w| w == b"colrnclx").unwrap() + 8
    }

    #[test]
    fn real_encoder_output_reports_srgb_before_decoding() {
        let file = encoded();
        let mut source = AvifSource::new(&file).unwrap();
        assert_eq!(source.info().rendered_cicp, Some([1, 13, 0, 1]));
        assert_eq!(source.info().size, Size::new(6, 4).unwrap());
        assert!(!source.decoded, "metadata must not decode pixels");
        let budget = MemoryBudget::new(1 << 16);
        let mut rows = 0;
        source
            .read_region(Rect::new(0, 0, 6, 4).unwrap(), &budget, &mut |_, _| {
                rows += 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(rows, 4);
        assert!(source.decoded);
    }

    #[test]
    fn full_frame_is_budgeted_and_released_on_cancellation() {
        let file = encoded();
        let mut source = AvifSource::new(&file).unwrap();
        let frame_bytes = 6 * 4 * 3 * 2;
        let row_bytes = 2 * 3 * 4;
        let too_small = MemoryBudget::new(frame_bytes - 1);
        assert!(matches!(
            source.read_region(Rect::new(1, 1, 2, 2).unwrap(), &too_small, &mut |_, _| Ok(
                ()
            )),
            Err(Error::BudgetExceeded { .. })
        ));
        assert_eq!(too_small.snapshot().live, 0);

        let budget = MemoryBudget::new(frame_bytes + row_bytes);
        let report = source
            .read_region(Rect::new(1, 1, 2, 2).unwrap(), &budget, &mut |_, _| Ok(()))
            .unwrap();
        assert_eq!(report.known_full_frame_buffers, 1);
        assert_eq!(report.peak_engine_managed_bytes, frame_bytes + row_bytes);
        assert_eq!(budget.snapshot().live, 0);
        assert_eq!(
            source.read_region(Rect::new(1, 1, 2, 2).unwrap(), &budget, &mut |_, _| {
                Err(Error::DecodeFailed)
            }),
            Err(Error::DecodeFailed)
        );
        assert_eq!(budget.snapshot().live, 0);
    }

    /// A 6 x 4, 10-bit, identity-matrix RGB still of one color (200, 40, 90):
    /// identity coding makes the encoder write an explicit `colr` box. The
    /// workspace writer emits BT.601 YCbCr only, so the file is a committed
    /// fixture (`tests/fixtures/avif-color/README.md`).
    fn encoded_with_nclx() -> Vec<u8> {
        include_bytes!("../../tests/fixtures/avif-color/identity-rgb-10bit.avif").to_vec()
    }

    #[test]
    fn explicit_nclx_ten_bit_rgb_is_normalized_and_reported_as_srgb() {
        let file = encoded_with_nclx();
        nclx_offset(&file);
        let mut source = AvifSource::new(&file).unwrap();
        assert_eq!(source.info().rendered_cicp, Some([1, 13, 0, 1]));
        assert_eq!(source.info().sample, SampleType::F32);
        let budget = MemoryBudget::new(1 << 16);
        let mut first = Vec::new();
        source
            .read_region(Rect::new(0, 0, 6, 1).unwrap(), &budget, &mut |_, row| {
                if let DecodedRow::F32(samples) = row {
                    first.extend_from_slice(&samples[..3]);
                }
                Ok(())
            })
            .unwrap();
        for (actual, expected) in first.iter().zip([200.0_f32, 40.0, 90.0]) {
            assert!((actual * 255.0 - expected).abs() < 3.0, "{first:?}");
        }
    }

    #[test]
    fn container_signal_that_contradicts_the_bitstream_is_rejected() {
        let file = encoded_with_nclx();
        let offset = nclx_offset(&file);
        // Declare PQ transfer while the coded sequence header says sRGB.
        let mut pq = file.clone();
        pq[offset + 2..offset + 4].copy_from_slice(&16_u16.to_be_bytes());
        assert_eq!(
            AvifSource::new(&pq).err(),
            Some(Error::ContradictoryColorSignals)
        );
        // Declare a YUV matrix although the payload is identity-coded RGB.
        let mut matrix = file.clone();
        matrix[offset + 4..offset + 6].copy_from_slice(&1_u16.to_be_bytes());
        assert_eq!(
            AvifSource::new(&matrix).err(),
            Some(Error::ContradictoryColorSignals)
        );
    }

    #[test]
    fn pinned_grid_and_twelve_bit_still_images_read_through_engine() {
        let fixtures: &[(&[u8], SampleType)] = &[
            (
                include_bytes!(
                    "../../codecs/libavif-rs/upstream/libavif/tests/data/sofa_grid1x5_420.avif"
                ),
                SampleType::U8,
            ),
            (
                include_bytes!(
                    "../../codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/fox.profile2.12bpc.yuv444.avif"
                ),
                SampleType::F32,
            ),
        ];
        for (bytes, sample) in fixtures {
            let mut source = AvifSource::new(bytes).unwrap();
            assert_eq!(source.info().sample, *sample);
            let size = source.info().size;
            let budget = MemoryBudget::new(64 << 20);
            let mut rows = 0;
            source
                .read_region(
                    Rect::new(0, 0, size.width, size.height).unwrap(),
                    &budget,
                    &mut |_, _| {
                        rows += 1;
                        Ok(())
                    },
                )
                .unwrap();
            assert_eq!(rows, size.height);
        }
    }

    #[test]
    fn twelve_bit_rows_normalize_pinned_c_oracle_sixteen_bit_samples() {
        let bytes = include_bytes!(
            "../../codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/fox.profile2.12bpc.yuv444.avif"
        );
        let (mut decoder, raw_info) = Decoder::parse(bytes, 100_000_000).unwrap();
        let mut raw = vec![0_u16; raw_info.width as usize * raw_info.height as usize * 3];
        decoder
            .decode_u16(&mut raw, raw_info.width, raw_info.height, false)
            .unwrap();
        let mut source = AvifSource::new(bytes).unwrap();
        let budget = MemoryBudget::new(64 << 20);
        source
            .read_region(Rect::new(0, 0, 2, 1).unwrap(), &budget, &mut |_, row| {
                let DecodedRow::F32(samples) = row else {
                    panic!("12-bit samples must be normalized floats");
                };
                for (actual, coded) in samples.iter().zip(&raw[..6]) {
                    assert_eq!(*actual, f32::from(*coded) / 65_535.0);
                }
                Ok(())
            })
            .unwrap();
    }

    /// Every sample of a full-frame read, as bit patterns.
    fn decode_all(bytes: &[u8], threads: usize) -> Vec<u32> {
        decode_all_with(bytes, threads, crate::pipeline::AvifDecoder::default())
    }

    fn decode_all_with(
        bytes: &[u8],
        threads: usize,
        avif_decoder: crate::pipeline::AvifDecoder,
    ) -> Vec<u32> {
        let mut source = AvifSource::new_bounded(bytes, 100_000_000, avif_decoder).unwrap();
        source.set_decode_threads(threads);
        let size = source.info().size;
        let mut samples = Vec::new();
        source
            .read_region(
                Rect::new(0, 0, size.width, size.height).unwrap(),
                &MemoryBudget::new(256 << 20),
                &mut |_, row| {
                    match row {
                        DecodedRow::U8(values) => {
                            samples.extend(values.iter().map(|&v| u32::from(v)));
                        }
                        DecodedRow::F32(values) => {
                            samples.extend(values.iter().map(|v| v.to_bits()));
                        }
                    }
                    Ok(())
                },
            )
            .unwrap();
        samples
    }

    /// Decoding with several threads (dav1d's task pool and libavif's
    /// row-split YUV-to-RGB jobs) emits exactly the single-thread samples.
    #[test]
    fn decode_threads_do_not_change_samples() {
        use crate::pipeline::ChromaSubsampling;
        let (width, height) = (96_u32, 64_u32);
        let mut files = Vec::new();
        for chroma in [ChromaSubsampling::Yuv444, ChromaSubsampling::Yuv420] {
            files.push(crate::own_avif::encode_for_test(
                width,
                height,
                chroma,
                70.0,
                |y| {
                    (0..width)
                        .flat_map(|x| {
                            let v = u8::try_from((x * 7 + y * 3) % 256).unwrap();
                            [v, v.wrapping_mul(3), 255 - v, 255]
                        })
                        .collect()
                },
            ));
        }
        files.push(include_bytes!(
            "../../codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/fox.profile2.12bpc.yuv444.avif"
        ).to_vec());
        for (index, file) in files.iter().enumerate() {
            let single = decode_all(file, 1);
            assert_ne!(single.len(), 0);
            for threads in [2, 3, 8] {
                assert_eq!(
                    single,
                    decode_all(file, threads),
                    "file {index}, {threads} threads"
                );
            }
        }
    }

    /// The engine rows of the dav1d default equal those of the libaom
    /// reference on the engine's AVIF fixtures above 8 bits, with alpha and
    /// with orientation (owner decision of 2026-11-22; the reader crate
    /// compares the whole repository corpus at the bridge).
    #[test]
    fn dav1d_default_rows_equal_the_libaom_reference() {
        use crate::pipeline::AvifDecoder;
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");
        let mut checked = 0;
        for directory in ["avif-deep", "avif-color", "orientation", "parity"] {
            let mut files: Vec<_> = std::fs::read_dir(format!("{root}{directory}"))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "avif"))
                .collect();
            files.sort();
            for path in files {
                let bytes = std::fs::read(&path).unwrap();
                if AvifSource::new(&bytes).is_err() {
                    // Refused before any pixel decode, alike for both.
                    assert!(
                        AvifSource::new_bounded(&bytes, 100_000_000, AvifDecoder::Libaom).is_err(),
                        "{}",
                        path.display()
                    );
                    continue;
                }
                assert_eq!(
                    decode_all_with(&bytes, 1, AvifDecoder::Dav1d),
                    decode_all_with(&bytes, 1, AvifDecoder::Libaom),
                    "{}",
                    path.display()
                );
                checked += 1;
            }
        }
        assert!(checked >= 16, "only {checked} fixtures decoded");
    }
}

#[cfg(test)]
mod single_parse_tests {
    use super::AvifSource;
    use crate::codecs::avif_meta::primary_properties;
    use crate::decoder::DecodeSource;
    use crate::error::Error;
    use crate::geometry::Rect;
    use crate::memory::MemoryBudget;
    use crate::pipeline::AvifDecoder;
    use ferrisma_avif_read::{Codec, Decoder, thread_container_parse_count};
    use std::path::{Path, PathBuf};

    const LIBAVIF_DATA: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/codecs/libavif-rs/upstream/libavif/tests/data/"
    );

    #[test]
    fn avif_source_parses_container_header_once_across_preflight_and_decode() {
        let bytes = std::fs::read(format!("{LIBAVIF_DATA}paris_icc_exif_xmp.avif")).unwrap();
        let before = thread_container_parse_count();
        let mut source = AvifSource::new(&bytes).unwrap();
        assert_eq!(source.decoder.container_parse_count(), 1);
        assert_eq!(thread_container_parse_count() - before, 1);
        assert!(source.info().rendered_icc.is_some());
        assert!(!source.decoded);

        let size = source.info().size;
        let budget = MemoryBudget::new(64 << 20);
        let mut rows = 0;
        source
            .read_region(
                Rect::new(0, 0, size.width, size.height).unwrap(),
                &budget,
                &mut |_, _| {
                    rows += 1;
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(rows, size.height);
        assert!(source.decoded);
        assert_eq!(source.decoder.container_parse_count(), 1);
        assert_eq!(thread_container_parse_count() - before, 1);

        // Even a second region request reuses the retained decoder without
        // re-parsing the ISOBMFF container.
        source
            .read_region(Rect::new(0, 0, 4, 4).unwrap(), &budget, &mut |_, _| Ok(()))
            .unwrap();
        assert_eq!(source.decoder.container_parse_count(), 1);
        assert_eq!(thread_container_parse_count() - before, 1);
    }

    #[test]
    fn avif_refusals_parse_container_header_once() {
        let cases: &[(&str, Error)] = &[
            (
                "clap_irot_imir_non_essential.avif",
                Error::UnsupportedImageTransform,
            ),
            (
                "abc_color_irot_alpha_NOirot.avif",
                Error::AvifAlphaOrientationMismatch,
            ),
            ("colors-animated-8bpc.avif", Error::UnsupportedAnimation),
        ];
        for (name, expected) in cases {
            let bytes = std::fs::read(format!("{LIBAVIF_DATA}{name}")).unwrap();
            let before = thread_container_parse_count();
            assert_eq!(
                AvifSource::new(&bytes).err().as_ref(),
                Some(expected),
                "{name}"
            );
            assert_eq!(thread_container_parse_count() - before, 1, "{name}");
        }
    }

    #[cfg(feature = "webp-write")]
    #[test]
    fn transcode_avif_parses_container_header_once() {
        use crate::pipeline::{
            ImageFormat, InputProfilePolicy, OutputFormat, OutputGeometry, ResizeFit,
            ResizeOptions, TransformOptions, WebpOptions, transcode,
        };

        let bytes = std::fs::read(format!("{LIBAVIF_DATA}colors_sdr_srgb.avif")).unwrap();
        let options = TransformOptions::new(OutputGeometry::Resize(
            ResizeOptions::default()
                .with_width(32)
                .with_fit(ResizeFit::Inside),
        ))
        .with_output(crate::pipeline::OutputSettings::WebP(WebpOptions::default()))
        .with_profile_policy(InputProfilePolicy::Strict);

        let before = thread_container_parse_count();
        let output = transcode(&bytes, ImageFormat::Avif, &options).unwrap();
        assert_eq!(output.format, OutputFormat::WebP);
        assert_eq!(thread_container_parse_count() - before, 1);
    }

    fn collect_avif(dir: &Path, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                collect_avif(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "avif") {
                out.push(path);
            }
        }
    }

    /// Cross-check the single-parse container metadata returned by
    /// `ferrisma-avif-read` against the test-only independent `avif_meta`
    /// parser across every committed AVIF fixture accepted by `parse_strict`.
    #[test]
    fn single_parse_container_metadata_matches_independent_oracle_across_corpus() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        for rel in [
            "codecs/libavif-rs/upstream/libavif/tests/data",
            "codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif",
            "tests/fixtures",
        ] {
            collect_avif(&root.join(rel), &mut files);
        }

        let mut matched = 0;
        for path in &files {
            let bytes = std::fs::read(path).unwrap();
            let before = thread_container_parse_count();
            let parsed = Decoder::parse_strict(&bytes, 100_000_000, Codec::Dav1d);
            assert_eq!(
                thread_container_parse_count() - before,
                1,
                "{}",
                path.display()
            );
            let Ok((decoder, info)) = parsed else {
                continue;
            };
            assert_eq!(decoder.container_parse_count(), 1, "{}", path.display());
            let oracle = primary_properties(&bytes)
                .unwrap_or_else(|err| panic!("oracle failed on {}: {err:?}", path.display()));
            assert_eq!(
                oracle.extent,
                Some((info.width, info.height)),
                "{}",
                path.display()
            );
            assert_eq!(oracle.icc, info.icc, "{}", path.display());
            assert_eq!(
                oracle.rotation,
                info.container.rotation,
                "{}",
                path.display()
            );
            assert_eq!(oracle.mirror, info.container.mirror, "{}", path.display());
            assert_eq!(
                oracle.clean_aperture,
                info.container.clean_aperture,
                "{}",
                path.display()
            );
            assert_eq!(
                oracle.mirror_before_rotation,
                info.container.mirror_before_rotation,
                "{}",
                path.display()
            );
            assert_eq!(
                oracle
                    .nclx
                    .map(|n| (n.primaries, n.transfer, n.matrix, n.full_range)),
                info.container
                    .nclx
                    .map(|n| (n.primaries, n.transfer, n.matrix, n.full_range)),
                "{}",
                path.display()
            );
            assert_eq!(
                (
                    oracle.findings.gain_map,
                    oracle.findings.exif,
                    oracle.findings.xmp,
                    oracle.findings.other_metadata,
                    oracle.findings.unknown_properties,
                ),
                (
                    info.container.findings.gain_map,
                    info.container.findings.exif,
                    info.container.findings.xmp,
                    info.container.findings.other_metadata,
                    info.container.findings.unknown_properties,
                ),
                "{}",
                path.display()
            );
            // Also verify both AV1 decoders see the exact same container parse.
            let (_, aom_info) = Decoder::parse_strict(&bytes, 100_000_000, Codec::Libaom).unwrap();
            assert_eq!(info.container, aom_info.container, "{}", path.display());
            assert_eq!(
                AvifSource::new_bounded(&bytes, 100_000_000, AvifDecoder::Dav1d).is_ok(),
                AvifSource::new_bounded(&bytes, 100_000_000, AvifDecoder::Libaom).is_ok(),
                "{}",
                path.display()
            );
            matched += 1;
        }
        assert!(matched >= 50, "only {matched} fixtures compared");
    }

    #[test]
    fn resource_errors_map_to_resource_exhausted() {
        use super::super::CodecFailure;
        use crate::pipeline::{ProcessingError, ProcessingErrorKind};
        use ferrisma_avif_read::ReadError;

        let alloc_failure = super::map_read_error(ReadError::Allocation);
        assert_eq!(alloc_failure, CodecFailure::Allocation);
        let alloc = Error::from(alloc_failure);
        assert_eq!(alloc, Error::AllocationFailed);
        assert_eq!(
            ProcessingError::from(alloc).kind(),
            ProcessingErrorKind::ResourceExhausted
        );

        let spawn_failure = super::map_read_error(ReadError::ThreadSpawn);
        assert_eq!(spawn_failure, CodecFailure::ThreadSpawn);
        let spawn = Error::from(spawn_failure);
        assert_eq!(spawn, Error::ThreadSpawnFailed);
        assert_eq!(
            ProcessingError::from(spawn).kind(),
            ProcessingErrorKind::ResourceExhausted
        );

        let corrupt_failure = super::map_read_error(ReadError::InvalidInput);
        assert_eq!(corrupt_failure, CodecFailure::Malformed);
        let corrupt = Error::from(corrupt_failure);
        assert_eq!(corrupt, Error::DecodeFailed);
        assert_eq!(
            ProcessingError::from(corrupt).kind(),
            ProcessingErrorKind::MalformedInput
        );
    }

    #[test]
    fn monochrome_d65_and_unspecified_primaries_normalize_to_srgb_primaries() {
        use super::{Nclx, SequenceColor};

        let seq = |monochrome, primaries, transfer| SequenceColor {
            bit_depth: 8,
            primaries,
            transfer,
            matrix: 1,
            full_range: true,
            monochrome,
        };
        let nclx = |primaries, transfer| {
            Some(Nclx {
                primaries,
                transfer,
                matrix: 1,
                full_range: true,
            })
        };

        // Monochrome with BT.2020 D65 primaries + sRGB transfer normalizes to sRGB primaries (#519).
        assert_eq!(
            super::rendered_cicp_from_signals(nclx(9, 13), seq(true, 2, 2)).unwrap(),
            Some([1, 13, 0, 1])
        );
        // Monochrome with unspecified primaries + sRGB or PQ transfer normalizes to sRGB primaries.
        assert_eq!(
            super::rendered_cicp_from_signals(None, seq(true, 2, 13)).unwrap(),
            Some([1, 13, 0, 1])
        );
        assert_eq!(
            super::rendered_cicp_from_signals(None, seq(true, 2, 16)).unwrap(),
            Some([1, 16, 0, 1])
        );
        // Untagged monochrome (2/2) stays untagged.
        assert_eq!(
            super::rendered_cicp_from_signals(None, seq(true, 2, 2)).unwrap(),
            None
        );
        // Non-D65 primaries (e.g. DCI white point 11) are NOT normalized.
        assert_eq!(
            super::rendered_cicp_from_signals(nclx(11, 13), seq(true, 2, 2)).unwrap(),
            Some([11, 13, 0, 1])
        );
        // Non-monochrome color images keep their declared primaries unchanged.
        assert_eq!(
            super::rendered_cicp_from_signals(nclx(9, 13), seq(false, 2, 2)).unwrap(),
            Some([9, 13, 0, 1])
        );
    }
}
