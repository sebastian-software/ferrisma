//! Still WebP input through the safe workspace port. Crops bound only the
//! caller-owned output; decoder scratch and lossless ARGB remain opaque.

use webp::api::decode::{self, ColorMode, Config, Container, Features, Format, Output};

use super::CodecFailure;
use crate::color::AlphaMode;
use crate::decoder::{
    ChannelLayout, CodecWork, DecodeAccess, DecodeReport, DecodeSource, DecodedRow, DecoderInfo,
    SampleType, WorkCount,
};
use crate::discarded::{Discarded, DiscardedSet};
use crate::error::Error;
use crate::geometry::{Rect, Size};
use crate::memory::MemoryBudget;
use crate::orientation::Orientation;

// libwebp's normal VP8 filter can need eight luma rows of context.
const VP8_FILTER_CONTEXT: u32 = 8;
const VP8_MACROBLOCK_ROWS: u32 = 16;

pub(crate) struct WebpSource<'a> {
    bytes: &'a [u8],
    features: Features,
    info: DecoderInfo,
    orientation: Orientation,
    discarded: DiscardedSet,
    exif: Option<&'a [u8]>,
    xmp: Option<&'a [u8]>,
    has_extra_exif: bool,
    has_extra_xmp: bool,
    multithreaded: bool,
}

#[allow(
    clippy::match_same_arms,
    reason = "enumerate every known #[non_exhaustive] DecodeError variant before the fallback arm"
)]
pub(super) fn map_decode_error(error: decode::DecodeError) -> CodecFailure {
    match error {
        // libwebp uses `VP8_STATUS_OUT_OF_MEMORY` for both allocation
        // failures and worker thread creation failures (ADR-0042 D3).
        decode::DecodeError::OutOfMemory => CodecFailure::Allocation,
        decode::DecodeError::UnsupportedFeature => CodecFailure::UnsupportedCodecLayout,
        decode::DecodeError::InvalidParam
        | decode::DecodeError::BitstreamError
        | decode::DecodeError::Suspended
        | decode::DecodeError::UserAbort
        | decode::DecodeError::NotEnoughData
        | decode::DecodeError::FrameFailed
        | decode::DecodeError::InvalidCrop { .. }
        | decode::DecodeError::InvalidScale { .. }
        | decode::DecodeError::InvalidStride { .. }
        | decode::DecodeError::BufferTooShort { .. }
        | decode::DecodeError::OutputMismatch { .. }
        | decode::DecodeError::InvalidParameter { .. } => CodecFailure::Malformed,
        // `DecodeError` is `#[non_exhaustive]`.
        _ => CodecFailure::Malformed,
    }
}

impl<'a> WebpSource<'a> {
    pub(crate) fn new_bounded(bytes: &'a [u8], max_pixels: u64) -> Result<Self, Error> {
        let features = Features::parse(bytes).map_err(map_decode_error)?;
        if features.has_animation {
            return Err(CodecFailure::Animation.into());
        }
        let size = Size::new(features.width, features.height)?;
        crate::geometry::check_pixel_limit(
            u64::from(size.width) * u64::from(size.height),
            max_pixels,
        )?;
        let format = features.format.ok_or(CodecFailure::Malformed)?;
        // Container metadata is attached to the image, while the codec's RGB
        // conversion has already produced the samples it describes.
        let container = Container::new(bytes).map_err(map_decode_error)?;
        let orientation = super::exif::orientation_or_identity(
            container
                .exif()
                .map(|payload| payload.strip_prefix(b"Exif\0\0").unwrap_or(payload)),
        )?;
        let access = if format == Format::Lossy {
            DecodeAccess::CodecRegionRequest
        } else {
            DecodeAccess::FullFrameFallback
        };
        let metadata = scan_riff_metadata(bytes);
        // Issue #517: libwebp's demuxer exposes `ICCP` and `EXIF` chunks only
        // when the corresponding VP8X flag is set. A non-conformant container
        // carrying an unflagged `ICCP` or `EXIF` chunk must fail closed rather
        // than silently ignoring the metadata while reporting it as discarded.
        if (metadata.has_iccp && container.icc_profile().is_none())
            || (metadata.has_exif && container.exif().is_none())
        {
            return Err(CodecFailure::Malformed.into());
        }
        // Issue #518: enforce the same 16 MiB reader cap before copy as AVIF
        // and JPEG XL so oversized ICC profiles fail identically across formats.
        let rendered_icc = match container.icc_profile() {
            Some(profile) if profile.len() > super::MAX_ICC_BYTES => {
                return Err(CodecFailure::ProfileTooLarge.into());
            }
            Some(profile) => Some(profile.to_vec()),
            None => None,
        };
        let layout = ChannelLayout::from_parts(false, features.has_alpha);
        Ok(Self {
            bytes,
            features,
            orientation,
            discarded: metadata.discarded,
            exif: metadata.exif,
            xmp: metadata.xmp,
            has_extra_exif: metadata.has_extra_exif,
            has_extra_xmp: metadata.has_extra_xmp,
            multithreaded: false,
            info: DecoderInfo {
                depth: 8,
                size,
                layout,
                sample: SampleType::U8,
                access,
                alpha: AlphaMode::for_layout(layout),
                rendered_icc,
                rendered_cicp: None,
            },
        })
    }

    fn color_mode(&self) -> ColorMode {
        if self.features.has_alpha {
            ColorMode::Rgba
        } else {
            ColorMode::Rgb
        }
    }

    fn decode_config(&self, left: u32, top: u32, width: u32, height: u32) -> Config {
        Config::new(self.color_mode())
            .crop(left, top, width, height)
            .multithreaded(self.multithreaded)
    }

    fn decode_contiguous(
        &self,
        window: Rect,
        stride: usize,
        output: &mut [u8],
    ) -> Result<(), Error> {
        let config = self.decode_config(window.x, window.y, window.width, window.height);
        let output_size = config
            .output_size(&self.features)
            .map_err(map_decode_error)?;
        if output_size != (window.width, window.height) {
            return Err(CodecFailure::UnsupportedCodecLayout.into());
        }
        decode::decode_into(
            self.bytes,
            &config,
            Output::Rows {
                data: output,
                stride,
            },
        )
        .map_err(map_decode_error)?;
        Ok(())
    }

    fn output_window(&self, region: Rect, lossy: bool) -> Result<Rect, Error> {
        if lossy {
            let bottom = region
                .bottom()
                .saturating_add(VP8_FILTER_CONTEXT)
                .min(self.info.size.height);
            let mut top = 0;
            if !self.features.has_alpha {
                let start = region.y.saturating_sub(VP8_FILTER_CONTEXT);
                top = start - start % VP8_MACROBLOCK_ROWS;
            }
            Rect::new(0, top, self.info.size.width, bottom - top)
        } else {
            let left = region.x & !1;
            let top = region.y & !1;
            Rect::new(left, top, region.right() - left, region.bottom() - top)
        }
    }
}

impl DecodeSource for WebpSource<'_> {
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

    fn has_extra_exif_packets(&self) -> bool {
        self.has_extra_exif
    }

    fn has_extra_xmp_packets(&self) -> bool {
        self.has_extra_xmp
    }

    fn set_decode_threads(&mut self, threads: usize) {
        // libwebp's `use_threads` runs a second thread for lossy filtering and
        // output when the frame is wide enough (at least 512 pixels), producing
        // bit-identical samples; lossless ignores it.
        self.multithreaded = threads > 1;
    }

    fn read_region(
        &mut self,
        region: Rect,
        budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        region.ensure_fits(self.info.size)?;
        let lossy = self.features.format == Some(Format::Lossy);
        let window = self.output_window(region, lossy)?;
        let channels = usize::from(self.info.layout.channels());
        let mut scratch_len = None;
        if lossy {
            let scratch = decode::lossy_rows_scratch_size(self.info.size.width, self.color_mode())
                .map_err(map_decode_error)?;
            // The complete frame and small crops can use less memory without
            // a callback. VP8 dimensions are at most 16383 in either axis.
            let retained = (region.width as usize) * (region.height as usize) * channels;
            let contiguous = (window.width as usize) * (window.height as usize) * channels;
            if retained + scratch < contiguous {
                scratch_len = Some(scratch);
            }
        }
        let retained = if scratch_len.is_some() {
            region
        } else {
            window
        };
        let stride = crate::geometry::row_samples(retained.width, channels)?;
        let bytes = crate::geometry::sample_count(retained.width, retained.height, channels)?;
        let row_bytes = crate::geometry::row_samples(region.width, channels)?;
        let skip_bytes = crate::geometry::row_samples(region.x - retained.x, channels)?;
        let mut decoded = budget.allocate(bytes)?;
        let codec_output = if let Some(scratch_len) = scratch_len {
            let x = crate::geometry::row_samples(region.x, channels)?;
            let mut scratch = budget.allocate(scratch_len)?;
            decode::decode_lossy_rows(
                self.bytes,
                self.color_mode(),
                window.bottom(),
                self.multithreaded,
                scratch.as_mut_slice(),
                |y, row| {
                    if (region.y..region.bottom()).contains(&y) {
                        let start = (y - region.y) as usize * stride;
                        decoded.as_mut_slice()[start..start + row_bytes]
                            .copy_from_slice(&row[x..x + row_bytes]);
                    }
                    true
                },
            )
            .map_err(map_decode_error)?;
            Rect::new(0, 0, self.info.size.width, window.bottom())?
        } else {
            self.decode_contiguous(window, stride, decoded.as_mut_slice())?;
            window
        };
        let mut rows = 0_u64;
        for y in region.y..region.bottom() {
            let local_y = usize::try_from(y - retained.y).map_err(|_| Error::GeometryOverflow)?;
            let start = local_y
                .checked_mul(stride)
                .and_then(|n| n.checked_add(skip_bytes))
                .ok_or(Error::GeometryOverflow)?;
            sink(
                y,
                DecodedRow::U8(&decoded.as_slice()[start..start + row_bytes]),
            )?;
            rows += 1;
        }
        let output_sample_bytes = rows
            .checked_mul(u64::try_from(row_bytes).map_err(|_| Error::GeometryOverflow)?)
            .ok_or(Error::GeometryOverflow)?;
        Ok(DecodeReport::from_codec(
            region,
            self.info.access,
            rows,
            output_sample_bytes,
            u32::from(
                retained.width == self.info.size.width && retained.height == self.info.size.height,
            ),
            budget,
            webp_work(region, self.info.size, codec_output),
        ))
    }
}

/// Metadata extracted in one bounded pass over WebP RIFF chunks (#517, #546).
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct WebpMetadata<'a> {
    pub(crate) discarded: DiscardedSet,
    pub(crate) exif: Option<&'a [u8]>,
    pub(crate) xmp: Option<&'a [u8]>,
    pub(crate) has_iccp: bool,
    pub(crate) has_exif: bool,
    pub(crate) has_extra_exif: bool,
    pub(crate) has_extra_xmp: bool,
}

/// The RIFF chunks the output will not carry (ADR-0042 D2): `EXIF`,
/// `XMP `, `ICCP` (converted, see [`Discarded::IccProfile`]) and chunks
/// the format lets a reader ignore, plus the first `XMP ` payload for recipe
/// focus (#546). Also reports whether raw `ICCP` or `EXIF` chunks appeared
/// inside the declared RIFF payload so unflagged chunks can be rejected
/// instead of silently ignored (issue #517).
pub(crate) fn scan_riff_metadata(bytes: &[u8]) -> WebpMetadata<'_> {
    let mut discarded = DiscardedSet::default();
    let mut exif = None;
    let mut xmp = None;
    let mut has_iccp = false;
    let mut has_exif = false;
    let mut has_extra_exif = false;
    let mut has_extra_xmp = false;
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return WebpMetadata {
            discarded,
            exif,
            xmp,
            has_iccp,
            has_exif,
            has_extra_exif,
            has_extra_xmp,
        };
    }
    // Bound the walk to the declared RIFF container length (matching libwebp's
    // demuxer) so trailing bytes past EOF cannot trigger false hits (#517).
    let riff_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let limit = 8_usize.saturating_add(riff_size).min(bytes.len());
    let mut at = 12_usize;
    while at.checked_add(8).is_some_and(|end| end <= limit) {
        let header = &bytes[at..at + 8];
        let kind = &header[..4];
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let payload_start = at + 8;
        let payload_end = payload_start.checked_add(size).filter(|&end| end <= limit);
        match kind {
            b"EXIF" => {
                has_exif = true;
                discarded.insert(Discarded::Exif);
                if exif.is_none()
                    && size > 0
                    && let Some(end) = payload_end
                {
                    exif = Some(&bytes[payload_start..end]);
                } else {
                    has_extra_exif = true;
                }
            }
            b"XMP " => {
                discarded.insert(Discarded::Xmp);
                if xmp.is_none()
                    && size > 0
                    && let Some(end) = payload_end
                {
                    xmp = Some(&bytes[payload_start..end]);
                } else {
                    has_extra_xmp = true;
                }
            }
            b"ICCP" => {
                // `Discarded::IccProfile` is recorded once during source
                // normalization via `DecodeSource::has_embedded_icc` (#545).
                has_iccp = true;
            }
            b"VP8 " | b"VP8L" | b"VP8X" | b"ALPH" | b"ANIM" | b"ANMF" => {}
            _ => discarded.insert(Discarded::UnknownContainerData),
        }
        let Some(next) = size
            .checked_add(size & 1)
            .and_then(|padded| payload_start.checked_add(padded))
        else {
            break;
        };
        at = next;
    }
    WebpMetadata {
        discarded,
        exif,
        xmp,
        has_iccp,
        has_exif,
        has_extra_exif,
        has_extra_xmp,
    }
}

/// VP8 and VP8L both decode from the first row and across the full width:
/// VP8 needs intra prediction and loop-filter context, VP8L its spatial
/// predictors and backward references. Every stored row above the bottom of
/// the codec output is therefore reconstructed at full width, however small
/// the returned crop is. Rows below it may be skipped; that is not observed.
fn webp_work(request: Rect, size: Size, codec_output: Rect) -> CodecWork {
    let rows = u64::from(codec_output.bottom());
    CodecWork {
        request,
        codec_output,
        reconstructed_pixels: WorkCount::AtLeast(rows * u64::from(size.width)),
        entropy_rows: WorkCount::AtLeast(rows),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use webp::api::encode::{PixelLayout, PixelRows, encode_lossless, encode_lossy};

    fn image(alpha: bool, lossy: bool) -> Vec<u8> {
        let channels = if alpha { 4 } else { 3 };
        let mut pixels = Vec::new();
        for y in 0..5_u8 {
            for x in 0..7_u8 {
                pixels.extend_from_slice(&[x * 31, y * 41, x * 13 + y * 9]);
                if alpha {
                    pixels.push(100 + x * 10);
                }
            }
        }
        let rows = PixelRows {
            layout: if alpha {
                PixelLayout::Rgba
            } else {
                PixelLayout::Rgb
            },
            data: &pixels,
            width: 7,
            height: 5,
            stride: 7 * channels,
        };
        if lossy {
            encode_lossy(rows, 90.0).unwrap()
        } else {
            encode_lossless(rows).unwrap()
        }
    }

    use crate::test_support::containers::{riff_chunk as chunk, tiff_orientation};

    fn extended(image: &[u8], flags: u8, icc: Option<&[u8]>, exif: Option<&[u8]>) -> Vec<u8> {
        let mut body = chunk(*b"VP8X", &[flags, 0, 0, 0, 6, 0, 0, 4, 0, 0]);
        if let Some(icc) = icc {
            body.extend(chunk(*b"ICCP", icc));
        }
        body.extend_from_slice(&image[12..]);
        if let Some(exif) = exif {
            body.extend(chunk(*b"EXIF", exif));
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&u32::try_from(body.len() + 4).unwrap().to_le_bytes());
        out.extend_from_slice(b"WEBP");
        out.extend(body);
        out
    }

    #[test]
    fn odd_crops_match_full_decode_and_report_access_honestly() {
        for (alpha, lossy) in [(false, true), (false, false), (true, false), (true, true)] {
            let image = image(alpha, lossy);
            let mut source = WebpSource::new_bounded(&image, 35).unwrap();
            let channels = if alpha { 4 } else { 3 };
            assert_eq!(
                source.info().access,
                if lossy {
                    DecodeAccess::CodecRegionRequest
                } else {
                    DecodeAccess::FullFrameFallback
                }
            );
            assert_eq!(
                source.info().alpha,
                if alpha {
                    AlphaMode::Straight
                } else {
                    AlphaMode::Opaque
                }
            );
            let budget = MemoryBudget::new(7 * 5 * channels);
            let full = Rect::new(0, 0, 7, 5).unwrap();
            let mut rows = Vec::new();
            let full_report = source
                .read_region(full, &budget, &mut |_, row| {
                    let DecodedRow::U8(row) = row else {
                        panic!("unexpected sample type")
                    };
                    rows.extend_from_slice(row);
                    Ok(())
                })
                .unwrap();
            assert_eq!(full_report.known_full_frame_buffers, 1);
            let crop = Rect::new(1, 1, 4, 3).unwrap();
            let mut actual = Vec::new();
            let report = source
                .read_region(crop, &budget, &mut |_, row| {
                    let DecodedRow::U8(row) = row else {
                        panic!("unexpected sample type")
                    };
                    actual.extend_from_slice(row);
                    Ok(())
                })
                .unwrap();
            let expected: Vec<u8> = (1..4)
                .flat_map(|y| {
                    rows[(y * 7 + 1) * channels..(y * 7 + 5) * channels]
                        .iter()
                        .copied()
                })
                .collect();
            assert_eq!(actual, expected);
            assert_eq!(report.rows, 3);
            assert_eq!(report.output_sample_bytes, (3 * 4 * channels) as u64);
            assert_eq!(report.known_full_frame_buffers, u32::from(lossy));
            assert!(report.opaque_codec_memory_unbounded);
            assert_eq!(budget.snapshot().live, 0);
        }
    }

    #[test]
    fn checks_budget_and_propagates_sink_cancellation() {
        let image = image(false, false);
        let mut source = WebpSource::new_bounded(&image, 35).unwrap();
        let region = Rect::new(1, 1, 4, 3).unwrap();
        let budget = MemoryBudget::new(59);
        assert!(matches!(
            source.read_region(region, &budget, &mut |_, _| Ok(())),
            Err(Error::BudgetExceeded { .. })
        ));
        let budget = MemoryBudget::new(60);
        let mut calls = 0;
        assert_eq!(
            source.read_region(region, &budget, &mut |_, _| {
                calls += 1;
                Err(Error::Cancelled)
            }),
            Err(Error::Cancelled)
        );
        assert_eq!(calls, 1);
        assert_eq!(budget.snapshot().live, 0);
    }

    #[test]
    fn lossy_interior_crops_keep_full_decode_filter_context() {
        let mut pixels = Vec::new();
        for y in 0..33_u8 {
            for x in 0..35_u8 {
                pixels.extend_from_slice(&[x.wrapping_mul(17), y.wrapping_mul(19), x ^ y]);
            }
        }
        let image = encode_lossy(
            PixelRows {
                layout: PixelLayout::Rgb,
                data: &pixels,
                width: 35,
                height: 33,
                stride: 35 * 3,
            },
            72.0,
        )
        .unwrap();
        let mut source = WebpSource::new_bounded(&image, 35 * 33).unwrap();
        let budget = MemoryBudget::new(35 * 33 * 3);
        let mut full = Vec::new();
        source
            .read_region(Rect::new(0, 0, 35, 33).unwrap(), &budget, &mut |_, row| {
                let DecodedRow::U8(row) = row else {
                    panic!("unexpected sample type")
                };
                full.extend_from_slice(row);
                Ok(())
            })
            .unwrap();
        for crop in [
            Rect::new(1, 1, 9, 7).unwrap(),
            Rect::new(10, 8, 11, 9).unwrap(),
            Rect::new(21, 19, 13, 12).unwrap(),
        ] {
            let mut actual = Vec::new();
            source
                .read_region(crop, &budget, &mut |_, row| {
                    let DecodedRow::U8(row) = row else {
                        panic!("unexpected sample type")
                    };
                    actual.extend_from_slice(row);
                    Ok(())
                })
                .unwrap();
            let expected: Vec<u8> = (crop.y..crop.bottom())
                .flat_map(|y| {
                    full[((y * 35 + crop.x) * 3) as usize..((y * 35 + crop.right()) * 3) as usize]
                        .iter()
                        .copied()
                })
                .collect();
            assert_eq!(actual, expected, "{crop:?}");
        }
    }

    #[test]
    fn opaque_lossy_low_crop_preserves_pixels_with_a_smaller_buffer() {
        use webp::api::encode::{Config as EncodeConfig, Encoder, Picture, SampleForm};

        let (width, height) = (545, 99);
        let mut pixels = Vec::new();
        for y in 0..height {
            for x in 0..width {
                pixels.extend([
                    u8::try_from((x * 7 + y * 13) % 256).unwrap(),
                    u8::try_from((x * 17 + y * 19) % 256).unwrap(),
                    u8::try_from((x * y) % 256).unwrap(),
                ]);
            }
        }
        let full = Rect::new(0, 0, width, height).unwrap();
        let crops = [
            Rect::new(17, 33, 257, 21).unwrap(),
            Rect::new(23, 55, 181, 24).unwrap(),
            Rect::new(513, 82, 32, 17).unwrap(),
        ];
        for (filter_type, strength) in [(0, 0), (0, 60), (1, 60)] {
            let mut raw = *EncodeConfig::new().as_raw();
            raw.filter_type = filter_type;
            raw.filter_strength = strength;
            let config = EncodeConfig::from(raw);
            let mut picture = Picture::import(
                PixelRows {
                    layout: PixelLayout::Rgb,
                    data: &pixels,
                    width,
                    height,
                    stride: width as usize * 3,
                },
                SampleForm::Yuva,
            )
            .unwrap();
            let image = Encoder::new(&config).encode(&mut picture).unwrap();
            let reference = decode_region_with_threads(&image, full, 1);
            for crop in crops {
                let bottom = (crop.bottom() + 8).min(height);
                let retained = (crop.width * crop.height * 3) as usize;
                let scratch = decode::lossy_rows_scratch_size(width, ColorMode::Rgb).unwrap();
                let budget_bytes = retained + scratch;
                for threads in [1, 2] {
                    let budget = MemoryBudget::new(budget_bytes);
                    let mut source =
                        WebpSource::new_bounded(&image, u64::from(width * height)).unwrap();
                    source.set_decode_threads(threads);
                    let report = source
                        .read_region(crop, &budget, &mut |y, row| {
                            assert_eq!(budget.snapshot().live, retained);
                            let DecodedRow::U8(row) = row else {
                                panic!("expected RGB bytes");
                            };
                            let start = ((y * width + crop.x) * 3) as usize;
                            let end = start + (crop.width * 3) as usize;
                            assert_eq!(row, &reference[start..end], "{crop:?}, row {y}");
                            Ok(())
                        })
                        .unwrap();
                    assert_eq!(report.rows, u64::from(crop.height));
                    assert_eq!(
                        report.work.codec_output,
                        Rect::new(0, 0, width, bottom).unwrap()
                    );
                    assert_eq!(
                        report.work.entropy_rows,
                        WorkCount::AtLeast(u64::from(bottom))
                    );
                    assert_eq!(
                        report.work.reconstructed_pixels,
                        WorkCount::AtLeast(u64::from(width * bottom))
                    );
                    assert_eq!(budget.snapshot().peak, budget_bytes);
                    assert_eq!(budget.snapshot().live, 0);
                }
            }
        }
    }

    #[test]
    fn lossy_alpha_crop_fits_its_pixel_budget_and_releases_it_after_cancellation() {
        let (width, height) = (545, 81);
        let file = wide_image(width, height, true, true);
        let full = Rect::new(0, 0, width, height).unwrap();
        let reference = decode_region_with_threads(&file, full, 1);
        let crop = Rect::new(31, 51, 125, 19).unwrap();
        let bytes = (crop.width * crop.height * 4) as usize;
        let scratch = decode::lossy_rows_scratch_size(width, ColorMode::Rgba).unwrap();
        let budget = MemoryBudget::new(bytes + scratch);
        let mut source = WebpSource::new_bounded(&file, u64::from(width * height)).unwrap();
        source.set_decode_threads(2);
        let mut seen = 0;
        let cancelled = source.read_region(crop, &budget, &mut |_, _| {
            assert_eq!(budget.snapshot().live, bytes);
            seen += 1;
            Err(Error::Cancelled)
        });
        assert!(matches!(cancelled, Err(Error::Cancelled)));
        assert_eq!(seen, 1);
        assert_eq!(budget.snapshot().live, 0);
        let report = source
            .read_region(crop, &budget, &mut |y, row| {
                let DecodedRow::U8(row) = row else {
                    panic!("expected RGBA bytes");
                };
                let start = ((y * width + crop.x) * 4) as usize;
                assert_eq!(row, &reference[start..start + crop.width as usize * 4]);
                Ok(())
            })
            .unwrap();
        assert_eq!(report.rows, u64::from(crop.height));
        assert_eq!(budget.snapshot().peak, bytes + scratch);
        assert_eq!(budget.snapshot().live, 0);
    }

    #[test]
    fn retained_libwebp_reference_matches_full_and_cropped_rgb() {
        let image = include_bytes!("../../tests/fixtures/webp/reference-lossy.webp");
        let expected = include_bytes!("../../tests/fixtures/webp/reference-lossy.rgb");
        let mut source = WebpSource::new_bounded(image, 128 * 128).unwrap();
        let budget = MemoryBudget::new(128 * 128 * 3);
        let mut full = Vec::new();
        source
            .read_region(
                Rect::new(0, 0, 128, 128).unwrap(),
                &budget,
                &mut |_, row| {
                    let DecodedRow::U8(row) = row else {
                        panic!("unexpected sample type")
                    };
                    full.extend_from_slice(row);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(full, expected);
        let crop = Rect::new(17, 23, 43, 51).unwrap();
        let mut actual = Vec::new();
        let report = source
            .read_region(crop, &budget, &mut |_, row| {
                let DecodedRow::U8(row) = row else {
                    panic!("unexpected sample type")
                };
                actual.extend_from_slice(row);
                Ok(())
            })
            .unwrap();
        let expected_crop: Vec<u8> = (crop.y..crop.bottom())
            .flat_map(|y| {
                expected[((y * 128 + crop.x) * 3) as usize..((y * 128 + crop.right()) * 3) as usize]
                    .iter()
                    .copied()
            })
            .collect();
        assert_eq!(actual, expected_crop);
        assert_eq!(report.known_full_frame_buffers, 0);
        assert!(report.opaque_codec_memory_unbounded);
    }

    #[test]
    fn rejects_malformed_animation_and_excessive_canvas_before_output() {
        assert_eq!(
            WebpSource::new_bounded(b"garbage", 35).err(),
            Some(Error::DecodeFailed)
        );
        let image = image(false, false);
        assert!(matches!(
            WebpSource::new_bounded(&image, 34).err(),
            Some(Error::InputPixelLimitExceeded {
                pixels: 35,
                limit: 34
            })
        ));
        let animated = extended(&image, 0x02, None, None);
        assert_eq!(
            WebpSource::new_bounded(&animated, 35).err(),
            Some(Error::UnsupportedAnimation)
        );
    }

    #[test]
    fn keeps_rgb_icc_and_reports_source_orientation() {
        let image = image(false, false);
        let tiff = tiff_orientation(6);
        let file = extended(&image, 0x20 | 0x08, Some(b"profile"), Some(&tiff));
        let source = WebpSource::new_bounded(&file, 35).unwrap();
        assert_eq!(
            source.info().rendered_icc.as_deref(),
            Some(b"profile".as_slice())
        );
        assert_eq!(source.info().rendered_cicp, None);
        assert_eq!(source.orientation(), Orientation::from_exif(6).unwrap());
        let prefixed = [b"Exif\0\0".as_slice(), &tiff].concat();
        let prefixed_file = extended(&image, 0x08, None, Some(&prefixed));
        let prefixed_source = WebpSource::new_bounded(&prefixed_file, 35).unwrap();
        assert_eq!(
            prefixed_source.orientation(),
            Orientation::from_exif(6).unwrap()
        );
        let bad = extended(&image, 0x08, None, Some(&tiff_orientation(9)));
        assert_eq!(
            WebpSource::new_bounded(&bad, 35).err(),
            Some(Error::UnsupportedImageTransform)
        );
    }

    fn wide_image(width: u32, height: u32, alpha: bool, lossy: bool) -> Vec<u8> {
        let channels = if alpha { 4 } else { 3 };
        let mut pixels = Vec::with_capacity(width as usize * height as usize * channels);
        for y in 0..height {
            for x in 0..width {
                let r = u8::try_from((x * 7 + y * 13) % 256).unwrap();
                let g = u8::try_from(((x * 19) ^ (y * 29)) % 256).unwrap();
                let b = u8::try_from((x.wrapping_mul(y) + x * 3 + y * 5) % 256).unwrap();
                pixels.extend_from_slice(&[r, g, b]);
                if alpha {
                    pixels.push(u8::try_from((x * 11 + y * 17) % 256).unwrap());
                }
            }
        }
        let rows = PixelRows {
            layout: if alpha {
                PixelLayout::Rgba
            } else {
                PixelLayout::Rgb
            },
            data: &pixels,
            width,
            height,
            stride: width as usize * channels,
        };
        if lossy {
            encode_lossy(rows, 78.0).unwrap()
        } else {
            encode_lossless(rows).unwrap()
        }
    }

    fn decode_region_with_threads(bytes: &[u8], region: Rect, threads: usize) -> Vec<u8> {
        let mut source = WebpSource::new_bounded(bytes, 1_000_000).unwrap();
        source.set_decode_threads(threads);
        let size = source.info().size;
        let channels = usize::from(source.info().layout.channels());
        let budget = MemoryBudget::new(size.width as usize * size.height as usize * channels);
        let mut out = Vec::new();
        source
            .read_region(region, &budget, &mut |_, row| {
                let DecodedRow::U8(row) = row else {
                    panic!("unexpected sample type")
                };
                out.extend_from_slice(row);
                Ok(())
            })
            .unwrap();
        assert_eq!(budget.snapshot().live, 0);
        out
    }

    #[test]
    fn set_decode_threads_controls_libwebp_use_threads() {
        let image = image(false, true);
        let mut source = WebpSource::new_bounded(&image, 35).unwrap();
        assert_eq!(source.decode_config(0, 0, 7, 5).as_raw().use_threads, 0);

        for (threads, expected) in [(0, 0), (1, 0), (2, 1), (8, 1), (1, 0), (0, 0)] {
            source.set_decode_threads(threads);
            assert_eq!(
                source.decode_config(0, 0, 7, 5).as_raw().use_threads,
                expected,
                "threads={threads}"
            );
        }
    }

    #[test]
    fn decode_threads_do_not_change_samples_for_lossy_and_lossless() {
        // Width >= 512 activates libwebp's `mt_method == 2` worker thread on
        // lossy frames; non-multiple-of-16 dimensions cover edge macroblocks.
        let (width, height) = (545, 81);
        let full = Rect::new(0, 0, width, height).unwrap();
        let crop = Rect::new(17, 19, 257, 41).unwrap();
        for (alpha, lossy) in [(false, true), (true, true), (false, false), (true, false)] {
            let file = wide_image(width, height, alpha, lossy);
            for region in [full, crop] {
                let single = decode_region_with_threads(&file, region, 1);
                for threads in [0, 2, 8] {
                    let actual = decode_region_with_threads(&file, region, threads);
                    assert_eq!(
                        actual, single,
                        "alpha={alpha} lossy={lossy} region={region:?} threads={threads}"
                    );
                }
            }
        }
    }

    #[test]
    fn out_of_memory_decode_error_maps_to_allocation_failed() {
        assert_eq!(
            map_decode_error(decode::DecodeError::OutOfMemory),
            CodecFailure::Allocation
        );
        assert_eq!(
            Error::from(map_decode_error(decode::DecodeError::OutOfMemory)),
            Error::AllocationFailed
        );
        assert_eq!(
            map_decode_error(decode::DecodeError::UnsupportedFeature),
            CodecFailure::UnsupportedCodecLayout
        );
        assert_eq!(
            Error::from(map_decode_error(decode::DecodeError::BitstreamError)),
            Error::DecodeFailed
        );
    }
}
