//! JPEG XL through the independent local libjxl wrapper. Its decoder has no
//! crop request: each read reconstructs an upright, full-frame F32 image.
//! The wrapper's image-out callback retains only the requested upright
//! region, so the engine-managed buffer is region-sized (ADR-0032).

use super::CodecFailure;
use crate::color::AlphaMode;
use crate::decoder::{
    ChannelLayout, CodecWork, DecodeAccess, DecodeReport, DecodeSource, DecodedRow, DecoderInfo,
    SampleType,
};
use crate::discarded::{Discarded, DiscardedSet};
use crate::error::Error;
use crate::geometry::{Rect, Size};
use crate::memory::MemoryBudget;
use ferrisma_jxl_decoder::{
    ColorSpace, EncodedColor, ImageInfo, Primaries, Region, Transfer, TransferFunction, WhitePoint,
    can_render_linear_srgb, decode_into_with_threads, decode_linear_srgb_region_into,
    decode_region_into_with_threads, encode_srgb_row, inspect, zeroed_samples,
};

pub(crate) struct JxlSource<'a> {
    bytes: &'a [u8],
    image: ImageInfo,
    info: DecoderInfo,
    max_pixels: u64,
    discarded: DiscardedSet,
    xmp: Option<super::jxl_container::JxlXmp<'a>>,
    metadata_exif: Option<super::jxl_container::JxlXmp<'a>>,
    metadata_xmp: Option<super::jxl_container::JxlXmp<'a>>,
    has_extra_exif: bool,
    has_extra_xmp: bool,
    decode_threads: usize,
    linear_srgb: bool,
}

impl<'a> JxlSource<'a> {
    #[cfg(test)]
    pub(crate) fn new(bytes: &'a [u8]) -> Result<Self, Error> {
        Self::new_bounded(bytes, 100_000_000)
    }

    #[cfg(test)]
    pub(crate) fn new_bounded(bytes: &'a [u8], max_pixels: u64) -> Result<Self, Error> {
        Self::new_bounded_with_hdr(bytes, max_pixels, false)
    }

    pub(crate) fn new_bounded_with_hdr(
        bytes: &'a [u8],
        max_pixels: u64,
        allow_hdr: bool,
    ) -> Result<Self, Error> {
        let image = inspect(bytes, max_pixels).map_err(map_inspect_error)?;
        // A structurally signalled (enum) encoding with an H.273 code point
        // is reported as that typed signal, like AVIF `nclx`, and the
        // profile libjxl synthesizes from it is not reported beside it: it
        // is derived from the same enum and adds no evidence (owner
        // decision 2026-11-15, #222, ADR-0015 option 2). A file whose
        // codestream carries a real ICC profile keeps the rendered ICC,
        // whatever its DATA encoding, and so still needs `UseRenderedIcc`.
        let typed = if image.original_icc {
            None
        } else {
            image.data_encoding.and_then(h273)
        };
        // PQ and HLG are refused from the transfer function itself under the
        // default `HdrPolicy::Refuse` (ADR-0016 rule 7, review of 2026-11-12),
        // and also under `HdrPolicy::ToneMapToSdr` whenever the gamut has no
        // supported H.273 code point (such as custom primaries or a non-D65
        // white point), so a synthesized approximation profile is never
        // silently converted as SDR. When `allow_hdr` is set and the enum
        // encoding maps to a supported typed HDR CICP tuple, it passes through
        // as `rendered_cicp` identically to AVIF `nclx` (ADR-0043, ADR-0047).
        if matches!(image.data_transfer, Some(Transfer::Pq | Transfer::Hlg))
            && (!allow_hdr || !typed.is_some_and(crate::hdr::is_supported_hdr_cicp))
        {
            return Err(CodecFailure::HdrTransfer.into());
        }
        let size = Size::new(image.width, image.height)?;
        // The bridge asks libjxl to un-premultiply associated alpha (its own
        // step, so the samples stay identical with the original), so alpha
        // always arrives straight; the conversion is reported below (owner
        // decision 2026-11-15, ADR-0043).
        let layout = match image.channels {
            1 => ChannelLayout::from_parts(true, false),
            2 => ChannelLayout::from_parts(true, true),
            3 => ChannelLayout::from_parts(false, false),
            4 => ChannelLayout::from_parts(false, true),
            _ => return Err(CodecFailure::UnsupportedLayout.into()),
        };
        let info = DecoderInfo {
            // Integer samples only (float is refused at inspection): the
            // deeper of color and alpha, so a deeper alpha is not lost.
            depth: u8::try_from(image.bits_per_sample.max(image.alpha_bits))
                .map_err(|_| CodecFailure::UnsupportedLayout)?,
            size,
            layout,
            sample: SampleType::F32,
            access: DecodeAccess::FullFrameFallback,
            alpha: AlphaMode::for_layout(layout),
            rendered_icc: typed.is_none().then(|| image.rendered_icc.clone()),
            rendered_cicp: typed,
        };
        // `Discarded::IccProfile` is recorded once during source normalization
        // via `DecodeSource::has_embedded_icc` (`image.original_icc`, ADR-0042 D2).
        let container = super::jxl_container::scan_container(bytes);
        let mut discarded = container.discarded;
        discarded.insert_if(image.have_preview, Discarded::Preview);
        discarded.insert_if(image.alpha_premultiplied, Discarded::Unpremultiplied);
        Ok(Self {
            bytes,
            image,
            info,
            max_pixels,
            discarded,
            xmp: container.xmp,
            metadata_exif: container.metadata_exif,
            metadata_xmp: container.metadata_xmp,
            has_extra_exif: container.has_extra_exif,
            has_extra_xmp: container.has_extra_xmp,
            decode_threads: 1,
            linear_srgb: false,
        })
    }
}

/// The H.273 code point (primaries, transfer, identity matrix, full range)
/// of an enum DATA encoding, or `None` when it has none (custom primaries or
/// white point, a gamma exponent, an unknown transfer). Only the code point
/// is named here; whether the engine converts it is the color policy's
/// decision, exactly as for AVIF `nclx`. JPEG XL's primaries and transfer
/// enums use the H.273 values; its P3 primaries are DCI-P3 (11) with the
/// DCI white point and Display P3 (12) with D65. A gray encoding has no
/// primaries: with the D65 white point its samples mean R = G = B in any
/// D65 RGB space, so it is named with sRGB primaries (1), as a monochrome
/// AVIF's `nclx` usually is, and follows the same policy rules as its RGB
/// counterpart (owner decision 2026-11-15, ADR-0043).
fn h273(encoding: EncodedColor) -> Option<[u8; 4]> {
    let primaries = match (
        encoding.color_space,
        encoding.white_point,
        encoding.primaries,
    ) {
        (ColorSpace::Rgb, WhitePoint::D65, Primaries::Srgb)
        | (ColorSpace::Gray, WhitePoint::D65, _) => 1,
        (ColorSpace::Rgb, WhitePoint::D65, Primaries::Bt2100) => 9,
        (ColorSpace::Rgb, WhitePoint::D65, Primaries::P3) => 12,
        (ColorSpace::Rgb, WhitePoint::Dci, Primaries::P3) => 11,
        _ => return None,
    };
    let transfer = match encoding.transfer {
        TransferFunction::Bt709 => 1,
        TransferFunction::Linear => 8,
        TransferFunction::Srgb => 13,
        TransferFunction::Pq => 16,
        TransferFunction::Dci => 17,
        TransferFunction::Hlg => 18,
        TransferFunction::Gamma | TransferFunction::Unknown => return None,
    };
    Some([primaries, transfer, 0, 1])
}

pub(super) fn map_inspect_error(error: ferrisma_jxl_decoder::Error) -> CodecFailure {
    match error {
        // At inspection the wrapper's `Unsupported` means a layout outside
        // the engine contract: float or exponent samples, a color channel
        // count other than one or three, or extra channels besides one alpha.
        ferrisma_jxl_decoder::Error::Unsupported => CodecFailure::UnsupportedLayout,
        error => map_decode_error(error),
    }
}

pub(super) fn map_decode_error(error: ferrisma_jxl_decoder::Error) -> CodecFailure {
    match error {
        ferrisma_jxl_decoder::Error::Unsupported => CodecFailure::UnsupportedCodecLayout,
        ferrisma_jxl_decoder::Error::ProfileTooLarge => CodecFailure::ProfileTooLarge,
        ferrisma_jxl_decoder::Error::Animation => CodecFailure::Animation,
        ferrisma_jxl_decoder::Error::PixelLimit { pixels, limit } => {
            CodecFailure::PixelLimit { pixels, limit }
        }
        ferrisma_jxl_decoder::Error::FrameLimit { frames, limit } => {
            CodecFailure::FrameLimit { frames, limit }
        }
        ferrisma_jxl_decoder::Error::BufferSize | ferrisma_jxl_decoder::Error::Decode => {
            CodecFailure::Malformed
        }
        ferrisma_jxl_decoder::Error::Allocation => CodecFailure::Allocation,
        ferrisma_jxl_decoder::Error::ThreadSpawn => CodecFailure::ThreadSpawn,
    }
}

impl DecodeSource for JxlSource<'_> {
    fn info(&self) -> &DecoderInfo {
        &self.info
    }

    fn metadata_orientation(&self) -> crate::orientation::Orientation {
        crate::orientation::Orientation::from_exif(self.image.codestream_orientation)
            .unwrap_or(crate::orientation::Orientation::IDENTITY)
    }

    fn metadata_stored_size(&self) -> Size {
        // `self.info.size` is upright (post-codestream-orientation); applying
        // `display_size` (which swaps width/height iff transposing) recovers
        // the original stored pixel dimensions.
        self.metadata_orientation()
            .display_size(self.info.size)
            .unwrap_or(self.info.size)
    }

    fn discarded(&self) -> DiscardedSet {
        self.discarded
    }

    fn has_embedded_icc(&self) -> bool {
        // ADR-0042 D2: report only an embedded input profile, not a
        // synthesized `rendered_icc` produced for custom enum encodings.
        self.image.original_icc
    }

    fn xmp_packet(
        &self,
        budget: &MemoryBudget,
    ) -> Result<Option<crate::decoder::XmpPacket<'_>>, Error> {
        const MAX_BROB_XMP_BYTES: usize = 1024 * 1024;
        let Some(xmp) = self.xmp else {
            return Ok(None);
        };
        match xmp {
            super::jxl_container::JxlXmp::Raw(raw) => {
                Ok(Some(crate::decoder::XmpPacket::Borrowed(raw)))
            }
            super::jxl_container::JxlXmp::Truncated => Ok(None),
            super::jxl_container::JxlXmp::Brotli(compressed) => {
                let mut managed = budget.allocate_empty::<u8>();
                match ferrisma_jxl_decoder::decompress_brob_streaming(
                    compressed,
                    MAX_BROB_XMP_BYTES,
                    |chunk| managed.try_extend_budgeted(budget, chunk),
                ) {
                    Ok(()) => Ok(Some(crate::decoder::XmpPacket::Owned(managed))),
                    Err(
                        ferrisma_jxl_decoder::BrobDecompressError::LimitExceeded
                        | ferrisma_jxl_decoder::BrobDecompressError::Malformed,
                    ) => Ok(None),
                    Err(ferrisma_jxl_decoder::BrobDecompressError::Allocation) => {
                        Err(CodecFailure::Allocation.into())
                    }
                    Err(ferrisma_jxl_decoder::BrobDecompressError::Sink(err)) => Err(err),
                }
            }
        }
    }

    fn exif_packet(
        &self,
        budget: &MemoryBudget,
    ) -> Result<Option<crate::decoder::MetadataPacket<'_>>, Error> {
        // ISO/IEC 18181-2: `Exif` box begins with a 4-byte big-endian u32
        // TIFF header offset.
        fn tiff_start_offset(payload: &[u8]) -> Result<usize, Error> {
            if payload.len() < 4 {
                return Err(Error::MalformedMetadata("JPEG XL Exif box is truncated"));
            }
            let offset =
                u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
            let start = 4_usize.checked_add(offset).ok_or(Error::MalformedMetadata(
                "JPEG XL Exif TIFF offset overflow",
            ))?;
            if start >= payload.len() {
                return Err(Error::MalformedMetadata(
                    "JPEG XL Exif TIFF offset out of bounds",
                ));
            }
            Ok(start)
        }
        let Some(exif) = self.metadata_exif else {
            return Ok(None);
        };
        match exif {
            super::jxl_container::JxlXmp::Truncated => {
                Err(Error::MalformedMetadata("JPEG XL Exif box is truncated"))
            }
            super::jxl_container::JxlXmp::Raw(raw) => {
                if raw.len() > crate::metadata::MAX_INPUT_EXIF_BYTES + 4 {
                    return Err(Error::MetadataInputLimitExceeded {
                        kind: "EXIF",
                        bytes: raw.len(),
                        limit: crate::metadata::MAX_INPUT_EXIF_BYTES,
                    });
                }
                let start = tiff_start_offset(raw)?;
                Ok(Some(crate::decoder::MetadataPacket::Borrowed(
                    &raw[start..],
                )))
            }
            super::jxl_container::JxlXmp::Brotli(compressed) => {
                let cap = crate::metadata::MAX_INPUT_EXIF_BYTES + 4;
                let mut managed = budget.allocate_empty::<u8>();
                match ferrisma_jxl_decoder::decompress_brob_streaming(compressed, cap, |chunk| {
                    managed.try_extend_budgeted(budget, chunk)
                }) {
                    Ok(()) => {
                        let start = tiff_start_offset(managed.as_slice())?;
                        managed.drain_prefix(start);
                        Ok(Some(crate::decoder::MetadataPacket::Owned(managed)))
                    }
                    Err(ferrisma_jxl_decoder::BrobDecompressError::LimitExceeded) => {
                        Err(Error::MetadataInputLimitExceeded {
                            kind: "EXIF",
                            bytes: cap + 1,
                            limit: crate::metadata::MAX_INPUT_EXIF_BYTES,
                        })
                    }
                    Err(ferrisma_jxl_decoder::BrobDecompressError::Malformed) => Err(
                        Error::MalformedMetadata("compressed JPEG XL brob/Exif box is malformed"),
                    ),
                    Err(ferrisma_jxl_decoder::BrobDecompressError::Allocation) => {
                        Err(CodecFailure::Allocation.into())
                    }
                    Err(ferrisma_jxl_decoder::BrobDecompressError::Sink(err)) => Err(err),
                }
            }
        }
    }

    fn metadata_xmp_packet(
        &self,
        budget: &MemoryBudget,
    ) -> Result<Option<crate::decoder::MetadataPacket<'_>>, Error> {
        let Some(xmp) = self.metadata_xmp else {
            return Ok(None);
        };
        match xmp {
            super::jxl_container::JxlXmp::Truncated => {
                Err(Error::MalformedMetadata("JPEG XL XMP box is truncated"))
            }
            super::jxl_container::JxlXmp::Raw(raw) => {
                Ok(Some(crate::decoder::MetadataPacket::Borrowed(raw)))
            }
            super::jxl_container::JxlXmp::Brotli(compressed) => {
                let cap = crate::metadata::MAX_INPUT_XMP_BYTES;
                let mut managed = budget.allocate_empty::<u8>();
                match ferrisma_jxl_decoder::decompress_brob_streaming(compressed, cap, |chunk| {
                    managed.try_extend_budgeted(budget, chunk)
                }) {
                    Ok(()) => Ok(Some(crate::decoder::MetadataPacket::Owned(managed))),
                    Err(ferrisma_jxl_decoder::BrobDecompressError::LimitExceeded) => {
                        Err(Error::MetadataInputLimitExceeded {
                            kind: "XMP",
                            bytes: cap + 1,
                            limit: cap,
                        })
                    }
                    Err(ferrisma_jxl_decoder::BrobDecompressError::Malformed) => Err(
                        Error::MalformedMetadata("compressed JPEG XL brob/xml box is malformed"),
                    ),
                    Err(ferrisma_jxl_decoder::BrobDecompressError::Allocation) => {
                        Err(CodecFailure::Allocation.into())
                    }
                    Err(ferrisma_jxl_decoder::BrobDecompressError::Sink(err)) => Err(err),
                }
            }
        }
    }

    fn has_extra_exif_packets(&self) -> bool {
        self.has_extra_exif
    }

    fn has_extra_xmp_packets(&self) -> bool {
        self.has_extra_xmp
    }

    fn hdr_metadata(&self) -> crate::hdr::SourceHdrMetadata {
        crate::hdr::SourceHdrMetadata {
            clli: None,
            has_mdcv: false,
            mdcv_png: None,
            jxl_intensity_target: Some(self.image.intensity_target),
        }
    }

    fn set_decode_threads(&mut self, threads: usize) {
        self.decode_threads = threads.max(1);
    }

    fn emit_linear_srgb(&mut self) -> Result<Option<crate::decoder::EncodeSrgbRow>, Error> {
        self.linear_srgb = can_render_linear_srgb(self.bytes, &self.image, self.max_pixels)
            .map_err(map_decode_error)?;
        Ok(self.linear_srgb.then_some(encode_srgb_row))
    }

    fn read_region(
        &mut self,
        region: Rect,
        budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        region.ensure_fits(self.info.size)?;
        // The decoder reconstructs the full frame; only the requested
        // upright rows and columns are retained, in a budgeted buffer. A
        // full-frame request uses the output-buffer path, which yields the
        // same samples without a callback per run (per pixel for the
        // transposing orientations).
        let wanted = Region {
            x: region.x,
            y: region.y,
            width: region.width,
            height: region.height,
        };
        let full_frame = wanted == Region::full(&self.image);
        let samples = self
            .image
            .region_sample_count(wanted)
            .map_err(map_decode_error)?;
        // The decoder writes every sample. Taking the buffer zeroed from the
        // allocator saves clearing a full frame before that.
        let mut retained = budget.allocate_zeroed_by(samples, zeroed_samples)?;
        if self.linear_srgb {
            decode_linear_srgb_region_into(
                self.bytes,
                &self.image,
                wanted,
                retained.as_mut_slice(),
                self.max_pixels,
                self.decode_threads,
            )
        } else if full_frame {
            decode_into_with_threads(
                self.bytes,
                &self.image,
                retained.as_mut_slice(),
                self.max_pixels,
                self.decode_threads,
            )
        } else {
            decode_region_into_with_threads(
                self.bytes,
                &self.image,
                wanted,
                retained.as_mut_slice(),
                self.max_pixels,
                self.decode_threads,
            )
        }
        .map_err(map_decode_error)?;
        let row_len = region.width as usize * self.image.channels as usize;
        for (y, row) in (region.y..).zip(retained.as_slice().chunks_exact(row_len)) {
            sink(y, DecodedRow::F32(row))?;
        }
        Ok(DecodeReport::from_codec(
            region,
            DecodeAccess::FullFrameFallback,
            u64::from(region.height),
            u64::from(region.width) * u64::from(region.height) * u64::from(self.image.channels) * 4,
            // Only a full-frame request retains a full-frame buffer.
            u32::from(full_frame),
            budget,
            CodecWork::full_frame(region, self.info.size),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::JxlSource;
    use crate::decoder::{DecodeSource, DecodedRow};
    use crate::geometry::Rect;
    use crate::memory::MemoryBudget;

    fn decode_bits(bytes: &[u8], region: Rect, threads: usize) -> Vec<u32> {
        let mut source = JxlSource::new_bounded(bytes, 1 << 24).unwrap();
        source.set_decode_threads(threads);
        let budget = MemoryBudget::new(64 << 20);
        let mut out = Vec::new();
        source
            .read_region(region, &budget, &mut |_, row| {
                let DecodedRow::F32(samples) = row else {
                    panic!("expected F32 rows from JxlSource");
                };
                out.extend(samples.iter().map(|sample| sample.to_bits()));
                Ok(())
            })
            .unwrap();
        assert_eq!(budget.snapshot().live, 0);
        out
    }

    #[test]
    fn thread_spawn_and_allocation_errors_map_to_distinct_engine_errors() {
        use super::CodecFailure;
        use crate::error::Error;
        use crate::pipeline::{ProcessingError, ProcessingErrorKind};

        let spawn_failure = super::map_decode_error(ferrisma_jxl_decoder::Error::ThreadSpawn);
        assert_eq!(spawn_failure, CodecFailure::ThreadSpawn);
        let spawn = Error::from(spawn_failure);
        assert_eq!(spawn, Error::ThreadSpawnFailed);
        assert_eq!(
            ProcessingError::from(spawn).kind(),
            ProcessingErrorKind::ResourceExhausted
        );

        let alloc_failure = super::map_decode_error(ferrisma_jxl_decoder::Error::Allocation);
        assert_eq!(alloc_failure, CodecFailure::Allocation);
        let alloc = Error::from(alloc_failure);
        assert_eq!(alloc, Error::AllocationFailed);
        assert_eq!(
            ProcessingError::from(alloc).kind(),
            ProcessingErrorKind::ResourceExhausted
        );
        assert_eq!(
            Error::from(super::map_decode_error(
                ferrisma_jxl_decoder::Error::PixelLimit {
                    pixels: 900_000_000,
                    limit: 100_000_000,
                }
            )),
            Error::InputPixelLimitExceeded {
                pixels: 900_000_000,
                limit: 100_000_000,
            }
        );
        assert_eq!(
            Error::from(super::map_decode_error(
                ferrisma_jxl_decoder::Error::FrameLimit {
                    frames: 65,
                    limit: 64,
                }
            )),
            Error::JxlFrameLimitExceeded {
                frames: 65,
                limit: 64,
            }
        );
    }

    #[test]
    fn set_decode_threads_clamps_to_at_least_one() {
        let bytes = include_bytes!("../../tests/fixtures/sample.jxl");
        let mut source = JxlSource::new_bounded(bytes, 35).unwrap();
        assert_eq!(source.decode_threads, 1);
        for (threads, expected) in [(0, 1), (1, 1), (4, 4), (8, 8), (0, 1)] {
            source.set_decode_threads(threads);
            assert_eq!(source.decode_threads, expected);
        }
    }

    #[test]
    fn decode_threads_do_not_change_samples_for_multigroup_full_and_crop() {
        for (name, bytes) in [
            (
                "vardct-multigroup",
                include_bytes!("../../tests/fixtures/jxl-deep/d10-2049x40-a0-d1.jxl").as_slice(),
            ),
            (
                "lossless-alpha-multigroup",
                include_bytes!("../../tests/fixtures/jxl-lossless/rgba-2049x40.jxl").as_slice(),
            ),
            (
                "lossless-rgb-multigroup",
                include_bytes!("../../tests/fixtures/jxl-lossless/rgb-300x260.jxl").as_slice(),
            ),
        ] {
            let source = JxlSource::new_bounded(bytes, 1 << 24).unwrap();
            let size = source.info().size;
            let full = Rect::new(0, 0, size.width, size.height).unwrap();
            let crop = Rect::new(
                size.width / 5,
                size.height / 5,
                (size.width / 2).max(1),
                (size.height / 2).max(1),
            )
            .unwrap();
            for region in [full, crop] {
                let serial = decode_bits(bytes, region, 1);
                for threads in [0, 2, 4, 8] {
                    assert_eq!(
                        decode_bits(bytes, region, threads),
                        serial,
                        "{name} region={region:?} threads={threads}"
                    );
                }
            }
        }
    }

    #[test]
    fn jxl_source_exposes_raw_and_brob_xmp_packets_for_focus() {
        use crate::discarded::Discarded;

        fn iso_box(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
            let size = u32::try_from(body.len() + 8).unwrap();
            let mut out = size.to_be_bytes().to_vec();
            out.extend_from_slice(&kind);
            out.extend_from_slice(body);
            out
        }

        // Encode an RFC 7932 uncompressed Brotli meta-block followed by an
        // empty last meta-block (`0x03`) for payloads of 1..=65536 bytes.
        fn brotli_uncompressed(payload: &[u8]) -> Vec<u8> {
            assert!(!payload.is_empty() && payload.len() <= 65536);
            let mlen_minus_1 = u32::try_from(payload.len() - 1).unwrap();
            // bit 0: WBITS=16 (0)
            // bit 1: ISLAST=0 (0)
            // bits 2..3: MNIBBLES=0 (00 -> 4 nibbles = 16 bits)
            // bits 4..19: MLEN-1
            // bit 20: ISUNCOMPRESSED=1
            // bits 21..23: zero padding to byte boundary
            let header = (mlen_minus_1 << 4) | (1_u32 << 20);
            let mut out = Vec::with_capacity(3 + payload.len() + 1);
            out.extend_from_slice(&header.to_le_bytes()[..3]);
            out.extend_from_slice(payload);
            // Final empty last meta-block: ISLAST=1, ISLASTEMPTY=1 (0b11).
            out.push(0x03);
            out
        }

        let codestream = include_bytes!("../../tests/fixtures/sample.jxl");
        let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
            <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
                <rdf:Description xmlns:mwg-rs="http://www.metadataworkinggroup.com/schemas/regions/"
                                 xmlns:stArea="http://ns.adobe.com/xmp/sType/Area#">
                    <mwg-rs:RegionList>
                        <rdf:Bag>
                            <rdf:li stArea:x="0.25" stArea:y="0.75" stArea:w="0.2" stArea:h="0.2"/>
                        </rdf:Bag>
                    </mwg-rs:RegionList>
                </rdf:Description>
            </rdf:RDF>
        </x:xmpmeta>"#;

        let mut base = b"\0\0\0\x0cJXL \r\n\x87\n".to_vec();
        base.extend(iso_box(*b"ftyp", b"jxl \0\0\0\0jxl "));

        // 1. Uncompressed `xml ` box (borrowed; zero managed-budget usage).
        let mut raw_container = base.clone();
        raw_container.extend(iso_box(*b"xml ", xmp));
        raw_container.extend(iso_box(*b"jxlc", codestream));
        let raw_source = JxlSource::new_bounded(&raw_container, 1 << 20).unwrap();
        assert!(raw_source.discarded().contains(Discarded::Xmp));
        let raw_budget = MemoryBudget::new(64);
        let raw_packet = raw_source
            .xmp_packet(&raw_budget)
            .unwrap()
            .expect("raw xml box XMP");
        assert_eq!(&*raw_packet, xmp);
        assert_eq!(raw_budget.snapshot().peak, 0);

        // 2. Brotli-compressed `brob` wrapping `xml ` (accounted in `MemoryBudget`).
        let mut brob_body = b"xml ".to_vec();
        brob_body.extend(brotli_uncompressed(xmp));
        let mut brob_container = base;
        brob_container.extend(iso_box(*b"brob", &brob_body));
        brob_container.extend(iso_box(*b"jxlc", codestream));
        let brob_source = JxlSource::new_bounded(&brob_container, 1 << 20).unwrap();
        assert!(brob_source.discarded().contains(Discarded::Xmp));
        let brob_budget = MemoryBudget::new(64 << 10);
        {
            let brob_packet = brob_source
                .xmp_packet(&brob_budget)
                .unwrap()
                .expect("brob xml box XMP");
            assert_eq!(&*brob_packet, xmp);
            assert!(brob_budget.snapshot().live >= xmp.len());
        }
        assert_eq!(brob_budget.snapshot().live, 0);
        assert!(brob_budget.snapshot().peak >= xmp.len());

        // Tight budget fails with `BudgetExceeded` instead of returning `Ok(None)`.
        let tiny_budget = MemoryBudget::new(16);
        assert!(matches!(
            brob_source.xmp_packet(&tiny_budget),
            Err(crate::error::Error::BudgetExceeded { .. })
        ));
    }
}
