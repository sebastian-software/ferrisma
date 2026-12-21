//! Still PNG input through the Ferrisma-owned `ferrisma-png` crate (ADR-0050).
//!
//! Non-interlaced PNGs stream scanlines in `O(width)` working memory while
//! verifying every `IDAT` CRC-32 and the trailing zlib Adler-32 checksum through
//! `IEND` so truncated or corrupted tails never slip through. Adam7 interlaced
//! PNGs charge their full-frame reconstruction buffer to `MemoryBudget` before
//! allocation and report `DecodeAccess::FullFrameFallback`.

use ferrisma_png::{
    DecodeError, DecodedRow as PngRow, Error as PngError, InflateSinkError, InterlaceMethod,
    OutputFormat as PngFmt, PngMetadata, PngXmp, decode_adam7_rows, decode_streaming_rows,
    inflate_bounded_with, parse_metadata,
};

use super::CodecFailure;
use crate::color::AlphaMode;
use crate::decoder::{
    ChannelLayout, CodecWork, DecodeAccess, DecodeReport, DecodeSource, DecodedRow, DecoderInfo,
    MetadataPacket, SampleType, WorkCount, XmpPacket,
};
use crate::discarded::{Discarded, DiscardedSet};
use crate::error::Error;
use crate::geometry::{Rect, Size};
use crate::hdr::{HdrContentLightLevel, SourceHdrMetadata};
use crate::memory::MemoryBudget;
use crate::orientation::Orientation;

/// Maximum on-demand decompressed XMP `iTXt` payload size (1 MiB, matching JXL `brob`).
const MAX_XMP_BYTES: usize = 1024 * 1024;

pub(crate) struct PngSource<'a> {
    bytes: &'a [u8],
    meta: PngMetadata<'a>,
    out_format: PngFmt,
    info: DecoderInfo,
    orientation: Orientation,
    discarded: DiscardedSet,
    has_iccp: bool,
    hdr_meta: SourceHdrMetadata,
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "used directly with Result::map_err across the PNG adapter"
)]
pub(super) fn map_png_error(error: PngError) -> CodecFailure {
    match error {
        PngError::Malformed(_) | PngError::InvalidOptions(_) => CodecFailure::Malformed,
        PngError::Animation => CodecFailure::Animation,
        PngError::UnsupportedCriticalChunk(kind) => {
            CodecFailure::UnsupportedEssentialProperty(kind)
        }
        PngError::PixelLimit { pixels, limit } => CodecFailure::PixelLimit { pixels, limit },
        PngError::ProfileTooLarge => CodecFailure::ProfileTooLarge,
        PngError::OutputLimit { needed, limit } => CodecFailure::OutputLimit { needed, limit },
        PngError::Allocation => CodecFailure::Allocation,
    }
}

impl<'a> PngSource<'a> {
    pub(crate) fn new_bounded(bytes: &'a [u8], max_pixels: u64) -> Result<Self, Error> {
        let meta =
            parse_metadata(bytes, max_pixels, super::MAX_ICC_BYTES).map_err(map_png_error)?;
        let size = Size::new(meta.ihdr.width, meta.ihdr.height)?;
        let out_format = PngFmt::from_metadata(&meta);
        let layout = ChannelLayout::from_parts(out_format.is_gray(), out_format.has_alpha());
        let sample = if out_format.is_16bit() {
            SampleType::F32
        } else {
            SampleType::U8
        };
        let depth = match meta.ihdr.color_type {
            // Indexed palettes always store 8-bit sRGB/RGB triplets (and 8-bit tRNS alpha).
            ferrisma_png::ColorType::Indexed => 8,
            _ => meta.ihdr.bit_depth,
        };

        // Orientation from pre- or post-IDAT `eXIf` chunk (ADR-0019, ADR-0043).
        let orientation = super::exif::orientation_or_identity(
            meta.exif
                .map(|payload| payload.strip_prefix(b"Exif\0\0").unwrap_or(payload)),
        )?;

        // Color signaling precedence (ISO/IEC 15948:2025 §11.3.3, ADR-0015, ADR-0050):
        //   cICP > iCCP > sRGB > gAMA/cHRM (explicit refusal) > untagged (Unspecified)
        let (rendered_icc, rendered_cicp) = if let Some(mut cicp) = meta.cicp {
            // H.273 video_full_range_flag must be 0 or 1.
            if cicp[3] > 1 {
                return Err(CodecFailure::Malformed.into());
            }
            // Grayscale PNG with unspecified primaries (2) beside an explicit
            // transfer normalizes primaries to sRGB (1), matching monochrome AVIF/JXL (#519).
            if out_format.is_gray() && cicp[0] == 2 && matches!(cicp[1], 1 | 8 | 13 | 16 | 18) {
                cicp[0] = 1;
            }
            (None, Some(cicp))
        } else if let Some(ref icc) = meta.iccp {
            (Some(icc.clone()), None)
        } else if meta.srgb.is_some() {
            (None, Some([1, 13, 0, 1]))
        } else if meta.has_gama || meta.has_chrm {
            // Color metadata exists (`gAMA`/`cHRM`) without `cICP`/`iCCP`/`sRGB`.
            // Never silently treat it as untagged sRGB (`gAMA=45455` is power 2.2,
            // not piecewise sRGB); signal H.273 unspecified so `Strict` and
            // `AssumeSrgbIfMissing` refuse with `UnsupportedColorEncoding` and
            // `UseRenderedIcc` refuses with `RenderedIccMissing`.
            (None, Some([2, 2, 0, 1]))
        } else {
            (None, None)
        };

        let mut discarded = DiscardedSet::default();
        discarded.insert_if(meta.has_exif, Discarded::Exif);
        discarded.insert_if(meta.has_xmp, Discarded::Xmp);
        discarded.insert_if(meta.has_other_metadata, Discarded::OtherMetadata);
        discarded.insert_if(meta.has_unknown_ancillary, Discarded::UnknownContainerData);

        let clli = meta.clli.and_then(|c| {
            // PNG 3rd Edition stores cLLI in 0.0001 cd/m² units; round to integer nits.
            let max_cll =
                u16::try_from((u64::from(c.max_cll_0001) + 5_000) / 10_000).unwrap_or(u16::MAX);
            let max_fall =
                u16::try_from((u64::from(c.max_fall_0001) + 5_000) / 10_000).unwrap_or(u16::MAX);
            if max_cll == 0 && max_fall == 0 {
                None
            } else {
                Some(HdrContentLightLevel { max_cll, max_fall })
            }
        });
        let mdcv_png = meta.mdcv.map(|m| m.0);
        let hdr_meta = SourceHdrMetadata {
            clli,
            has_mdcv: mdcv_png.is_some(),
            mdcv_png,
            jxl_intensity_target: None,
        };

        let access = match meta.ihdr.interlace {
            InterlaceMethod::None => DecodeAccess::CodecRegionRequest,
            InterlaceMethod::Adam7 => DecodeAccess::FullFrameFallback,
        };
        let has_iccp = meta.has_iccp;

        Ok(Self {
            bytes,
            meta,
            out_format,
            info: DecoderInfo {
                size,
                layout,
                sample,
                depth,
                access,
                alpha: AlphaMode::for_layout(layout),
                rendered_icc,
                rendered_cicp,
            },
            orientation,
            discarded,
            has_iccp,
            hdr_meta,
        })
    }
}

impl DecodeSource for PngSource<'_> {
    fn info(&self) -> &DecoderInfo {
        &self.info
    }

    fn orientation(&self) -> Orientation {
        self.orientation
    }

    fn streams_rows(&self) -> bool {
        self.meta.ihdr.interlace == InterlaceMethod::None
    }

    fn discarded(&self) -> DiscardedSet {
        self.discarded
    }

    fn has_embedded_icc(&self) -> bool {
        self.has_iccp
    }

    fn hdr_metadata(&self) -> SourceHdrMetadata {
        self.hdr_meta
    }

    fn xmp_packet(&self, budget: &MemoryBudget) -> Result<Option<XmpPacket<'_>>, Error> {
        let Some(xmp) = self.meta.xmp else {
            return Ok(None);
        };
        match xmp {
            PngXmp::Uncompressed(slice) => Ok(Some(XmpPacket::Borrowed(slice))),
            PngXmp::Compressed(z) => {
                let mut managed = budget.allocate_empty::<u8>();
                match inflate_bounded_with(z, MAX_XMP_BYTES, |chunk| {
                    managed.try_extend_budgeted(budget, chunk)
                }) {
                    Ok(()) => Ok(Some(XmpPacket::Owned(managed))),
                    Err(InflateSinkError::Sink(err)) => Err(err),
                    Err(InflateSinkError::Decode(PngError::Allocation)) => {
                        Err(CodecFailure::Allocation.into())
                    }
                    // Malformed or >1 MiB compressed XMP falls back to center focus, matching JXL `brob`.
                    Err(InflateSinkError::Decode(_)) => Ok(None),
                }
            }
        }
    }

    fn exif_packet(&self, _budget: &MemoryBudget) -> Result<Option<MetadataPacket<'_>>, Error> {
        Ok(self.meta.exif.map(MetadataPacket::Borrowed))
    }

    fn metadata_xmp_packet(
        &self,
        budget: &MemoryBudget,
    ) -> Result<Option<MetadataPacket<'_>>, Error> {
        let Some(xmp) = self.meta.xmp else {
            return Ok(self
                .meta
                .has_empty_xmp
                .then_some(MetadataPacket::Borrowed(&[])));
        };
        match xmp {
            PngXmp::Uncompressed(slice) => Ok(Some(MetadataPacket::Borrowed(slice))),
            PngXmp::Compressed(z) => {
                let mut managed = budget.allocate_empty::<u8>();
                match inflate_bounded_with(z, crate::metadata::MAX_INPUT_XMP_BYTES, |chunk| {
                    managed.try_extend_budgeted(budget, chunk)
                }) {
                    Ok(()) => Ok(Some(MetadataPacket::Owned(managed))),
                    Err(InflateSinkError::Sink(err)) => Err(err),
                    Err(InflateSinkError::Decode(PngError::Allocation)) => {
                        Err(CodecFailure::Allocation.into())
                    }
                    Err(InflateSinkError::Decode(PngError::ProfileTooLarge)) => {
                        Err(Error::MetadataInputLimitExceeded {
                            kind: "XMP",
                            bytes: crate::metadata::MAX_INPUT_XMP_BYTES + 1,
                            limit: crate::metadata::MAX_INPUT_XMP_BYTES,
                        })
                    }
                    Err(InflateSinkError::Decode(_)) => Err(Error::MalformedMetadata(
                        "compressed PNG XMP iTXt payload is malformed",
                    )),
                }
            }
        }
    }

    fn has_extra_exif_packets(&self) -> bool {
        self.meta.has_extra_exif
    }

    fn has_extra_xmp_packets(&self) -> bool {
        self.meta.has_extra_xmp
    }

    #[allow(clippy::too_many_lines)]
    fn read_region(
        &mut self,
        region: Rect,
        budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        region.ensure_fits(self.info.size)?;
        let channels = usize::from(self.info.layout.channels());
        let x_start = crate::geometry::row_samples(region.x, channels)?;
        let row_samples = crate::geometry::row_samples(region.width, channels)?;
        let x_end = x_start
            .checked_add(row_samples)
            .ok_or(Error::GeometryOverflow)?;

        let mut f32_row = if self.out_format.is_16bit() {
            Some(budget.allocate_typed::<f32>(row_samples)?)
        } else {
            None
        };

        let mut delivered_rows = 0_u64;
        let sample_bytes: u64 = if self.out_format.is_16bit() { 4 } else { 1 };

        let mut emit_row = |y: u32, row: PngRow<'_>| -> Result<(), Error> {
            match row {
                PngRow::U8(samples) => {
                    sink(y, DecodedRow::U8(&samples[x_start..x_end]))?;
                }
                PngRow::U16(samples) => {
                    const INV_U16_MAX: f32 = 1.0 / 65535.0;
                    let buf = f32_row.as_mut().ok_or(Error::PlanInvariant)?.as_mut_slice();
                    for (dst, &src) in buf.iter_mut().zip(&samples[x_start..x_end]) {
                        *dst = f32::from(src) * INV_U16_MAX;
                    }
                    sink(y, DecodedRow::F32(buf))?;
                }
            }
            delivered_rows += 1;
            Ok(())
        };

        let (known_full_frame_buffers, _adam7_reservation) = match self.meta.ihdr.interlace {
            InterlaceMethod::None => {
                decode_streaming_rows(
                    self.bytes,
                    &self.meta,
                    region.y..region.bottom(),
                    &mut emit_row,
                )
                .map_err(|err| match err {
                    DecodeError::Png(e) => Error::from(map_png_error(e)),
                    DecodeError::Callback(e) => e,
                })?;
                (0_u32, None)
            }
            InterlaceMethod::Adam7 => {
                let frame_bytes =
                    ferrisma_png::decode::adam7_frame_bytes(&self.meta).map_err(map_png_error)?;
                let reservation = budget.reserve_external(frame_bytes)?;
                decode_adam7_rows(
                    self.bytes,
                    &self.meta,
                    region.y..region.bottom(),
                    |n| {
                        let mut v = Vec::new();
                        v.try_reserve_exact(n)
                            .map_err(|_| Error::from(CodecFailure::Allocation))?;
                        v.resize(n, 0);
                        Ok(v)
                    },
                    |n| {
                        let mut v = Vec::new();
                        v.try_reserve_exact(n)
                            .map_err(|_| Error::from(CodecFailure::Allocation))?;
                        v.resize(n, 0);
                        Ok(v)
                    },
                    &mut emit_row,
                )
                .map_err(|err| match err {
                    DecodeError::Png(e) => Error::from(map_png_error(e)),
                    DecodeError::Callback(e) => e,
                })?;
                (1_u32, Some(reservation))
            }
        };

        let output_sample_bytes = delivered_rows
            .checked_mul(u64::try_from(row_samples).map_err(|_| Error::GeometryOverflow)?)
            .and_then(|n| n.checked_mul(sample_bytes))
            .ok_or(Error::GeometryOverflow)?;

        let work = match self.meta.ihdr.interlace {
            InterlaceMethod::None => CodecWork {
                request: region,
                codec_output: Rect {
                    x: 0,
                    y: 0,
                    width: self.info.size.width,
                    height: self.info.size.height,
                },
                reconstructed_pixels: WorkCount::Exact(
                    u64::from(self.info.size.width) * u64::from(self.info.size.height),
                ),
                entropy_rows: WorkCount::Exact(u64::from(self.info.size.height)),
            },
            InterlaceMethod::Adam7 => CodecWork::full_frame(region, self.info.size),
        };

        Ok(DecodeReport::from_codec(
            region,
            self.info.access,
            delivered_rows,
            output_sample_bytes,
            known_full_frame_buffers,
            budget,
            work,
        ))
    }
}
