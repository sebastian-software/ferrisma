//! A narrow safe reader for the workspace libavif port. Codec-owned scratch
//! memory remains opaque. Only caller-owned RGB output buffers are bounded.
//!
//! Internal to `ferrisma`: this crate follows no SemVer of its own,
//! `ferrisma` requires exactly the version released with it (an `=`
//! requirement), and any release may change this API. It is not for
//! direct use; enable the matching `ferrisma` feature instead (ADR-0040,
//! problem 7).

#![deny(clippy::undocumented_unsafe_blocks)]

use avif::{avif as api, read, reformat};
use std::cell::Cell;
use std::marker::PhantomData;
use std::ptr::NonNull;

const MAX_ICC_BYTES: usize = 16 * 1024 * 1024;

thread_local! {
    static CONTAINER_PARSES: Cell<u64> = const { Cell::new(0) };
}

/// Number of ISOBMFF container parses (`avifDecoderParse`) performed on the
/// current thread.
#[must_use]
pub fn thread_container_parse_count() -> u64 {
    CONTAINER_PARSES.with(Cell::get)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    Allocation,
    InvalidInput,
    Unsupported,
    /// An embedded ICC profile exceeded the reader's 16 MiB cap before copy.
    ProfileTooLarge,
    /// An image sequence (`avis` tracks or several images); only still
    /// images are decoded.
    Animation,
    PixelLimit {
        pixels: u64,
        limit: u64,
    },
    OutputSize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrictReadError {
    Read(ReadError),
    AlphaOrientationMismatch,
    UnsupportedImageTransform,
    UnsupportedEssentialProperty([u8; 4]),
}

/// ISO/IEC 23091-2 `nclx` color information from a primary-item `colr` box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nclx {
    pub primaries: u16,
    pub transfer: u16,
    pub matrix: u16,
    pub full_range: bool,
}

/// Container content that a successful read does not carry into the output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // Independent findings, one flag each.
pub struct ContainerFindings {
    pub gain_map: bool,
    pub exif: bool,
    pub xmp: bool,
    pub other_metadata: bool,
    pub unknown_properties: bool,
}

/// Container-level metadata extracted from the single retained `avifDecoderParse`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContainerInfo {
    /// Explicit container `colr` `nclx` property on the primary item, if present.
    pub nclx: Option<Nclx>,
    /// Anticlockwise rotation in quarter turns (`irot`).
    pub rotation: u8,
    /// Mirror axis (`imir`): 0 exchanges top and bottom, 1 exchanges left and right.
    pub mirror: Option<u8>,
    /// A clean-aperture crop (`clap`) is associated with the primary item.
    pub clean_aperture: bool,
    /// `imir` is associated before `irot` on the primary item.
    pub mirror_before_rotation: bool,
    /// Metadata items, gain maps, and uninterpreted properties on consumed items.
    pub findings: ContainerFindings,
}

#[derive(Clone, Debug)]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub alpha: bool,
    pub alpha_premultiplied: bool,
    pub primaries: u16,
    pub transfer: u16,
    pub matrix: u16,
    pub full_range: bool,
    pub transform_flags: u32,
    pub icc: Option<Vec<u8>>,
    pub image_count: i32,
    pub sequence: SequenceInfo,
    pub container: ContainerInfo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SequenceInfo {
    pub max_width: u32,
    pub max_height: u32,
    pub depth: u8,
    pub monochrome: bool,
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
    pub full_range: bool,
}

/// The interleaved samples libavif writes: its RGB formats, and since
/// libavif 1.3 the gray ones (`AVIF_RGB_FORMAT_GRAY`, `GRAYA`), which carry
/// the converted Y plane of a monochrome image as one channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Samples {
    Gray,
    GrayAlpha,
    Rgb,
    Rgba,
}

impl Samples {
    /// RGB or RGBA.
    #[must_use]
    pub fn rgb(alpha: bool) -> Self {
        if alpha { Self::Rgba } else { Self::Rgb }
    }

    /// Interleaved samples per pixel.
    #[must_use]
    pub fn channels(self) -> usize {
        match self {
            Self::Gray => 1,
            Self::GrayAlpha => 2,
            Self::Rgb => 3,
            Self::Rgba => 4,
        }
    }

    fn format(self) -> api::avifRGBFormat {
        match self {
            Self::Gray => api::AVIF_RGB_FORMAT_GRAY,
            Self::GrayAlpha => api::AVIF_RGB_FORMAT_GRAYA,
            Self::Rgb => api::AVIF_RGB_FORMAT_RGB,
            Self::Rgba => api::AVIF_RGB_FORMAT_RGBA,
        }
    }
}

/// The AV1 decoder libavif runs for the color and alpha items. The reader
/// sets the choice explicitly; libavif's `AUTO` selection is never used, so
/// a decoder that is not available is an error, not a fallback.
///
/// Since 2026-11-22 the dav1d port is the default (owner decision of that
/// day, ADR-0025 and ADR-0031 amendments). Its evidence for 1.0 is bit
/// identity with the libaom port on every input, checked by
/// `dav1d_and_libaom_decode_the_avif_corpus_identically`, and with stock
/// dav1d (libavif-rs ADR 0062). libaom, the AV1 reference decoder, stays
/// selectable as the verified reference. Before 2026-11-22 the reader always
/// selected libaom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Codec {
    /// The workspace dav1d port (`AVIF_CODEC_CHOICE_DAV1D`).
    #[default]
    Dav1d,
    /// The workspace libaom port (`AVIF_CODEC_CHOICE_AOM`), the AV1
    /// reference decoder.
    Libaom,
}

impl Codec {
    fn choice(self) -> api::avifCodecChoice {
        match self {
            Self::Dav1d => api::AVIF_CODEC_CHOICE_DAV1D,
            Self::Libaom => api::AVIF_CODEC_CHOICE_AOM,
        }
    }
}

/// Owns one libavif decoder. The input slice must outlive its memory reader;
/// the borrow checker enforces that the decoder cannot outlive its input:
///
/// ```compile_fail,E0597
/// let decoder = {
///     let bytes = vec![0_u8; 16];
///     ferrisma_avif_read::Decoder::parse(&bytes, 1).map(|(decoder, _)| decoder)
/// };
/// ```
///
/// The raw decoder pointer also keeps the type `!Send` and `!Sync`.
pub struct Decoder<'a> {
    raw: NonNull<read::avifDecoder>,
    /// The AV1 decoder libavif runs for every item.
    codec: Codec,
    /// Row jobs of the YUV-to-RGB conversion, and dav1d's worker threads.
    threads: u32,
    /// Number of times `avifDecoderParse` ran for this decoder instance.
    parse_count: u32,
    _input: PhantomData<&'a [u8]>,
}

impl Drop for Decoder<'_> {
    fn drop(&mut self) {
        // SAFETY: `raw` came from avifDecoderCreate and is destroyed once.
        unsafe { read::avifDecoderDestroy(self.raw.as_ptr()) };
    }
}

impl<'a> Decoder<'a> {
    /// Number of ISOBMFF container parses performed for this retained decoder
    /// (always 1 across preflight, metadata inspection, and pixel decode).
    #[must_use]
    pub fn container_parse_count(&self) -> u32 {
        self.parse_count
    }

    /// [`Self::parse_with`] with the default decoder, [`Codec::Dav1d`].
    pub fn parse(bytes: &'a [u8], max_pixels: u64) -> Result<(Self, ImageInfo), ReadError> {
        Self::parse_with(bytes, max_pixels, Codec::default())
    }

    /// Parse `bytes` for decoding with `codec`, which libavif runs for
    /// every item of the image.
    pub fn parse_with(
        bytes: &'a [u8],
        max_pixels: u64,
        codec: Codec,
    ) -> Result<(Self, ImageInfo), ReadError> {
        let (owner, result) = Self::parse_container(bytes, codec)?;
        // SAFETY: `parse_container` finished `avifDecoderParse`; `owner`
        // exclusively holds the live decoder.
        let meta = unsafe { read::avif_decoder_container_metadata(owner.raw.as_ptr()) };
        Self::finish_parse(owner, result, bytes, max_pixels, meta)
    }

    /// Parse a still image once into a retained decoder and apply all engine
    /// preflight checks (unknown essential properties on consumed items,
    /// duplicate primary properties, `clap` and `imir`-before-`irot`, rendered
    /// pixel limits, ICC size cap, and matching alpha orientation) directly
    /// against the retained parsed metadata without re-parsing the container.
    pub fn parse_strict(
        bytes: &'a [u8],
        max_pixels: u64,
        codec: Codec,
    ) -> Result<(Self, ImageInfo), StrictReadError> {
        let (owner, result) = Self::parse_container(bytes, codec).map_err(StrictReadError::Read)?;
        // SAFETY: `parse_container` finished `avifDecoderParse`; `owner`
        // exclusively holds the live decoder (including on non-OK parse results,
        // where `data.meta` and `diag` retain parsed box state until drop).
        let meta = unsafe { read::avif_decoder_container_metadata(owner.raw.as_ptr()) };
        if let Some(meta) = meta {
            if let Some(kind) = meta.unsupported_essential_property {
                return Err(StrictReadError::UnsupportedEssentialProperty(kind));
            }
            if meta.duplicate_property {
                return Err(StrictReadError::Read(ReadError::InvalidInput));
            }
            if meta.clean_aperture || meta.mirror_before_rotation {
                return Err(StrictReadError::UnsupportedImageTransform);
            }
            if let Some((width, height)) = meta.extent {
                let rendered = u64::from(width) * u64::from(height);
                if rendered == 0 {
                    return Err(StrictReadError::Read(ReadError::InvalidInput));
                }
                if rendered > max_pixels {
                    return Err(StrictReadError::Read(ReadError::PixelLimit {
                        pixels: rendered,
                        limit: max_pixels,
                    }));
                }
            }
            if let Some((_, icc_size)) = meta.icc_range
                && icc_size > MAX_ICC_BYTES
            {
                return Err(StrictReadError::Read(ReadError::ProfileTooLarge));
            }
        }
        // libavif accepts legacy missing associations and may already refuse
        // certain explicit mismatches. Neither path has decoded pixels yet.
        let alpha_orientation_mismatch = matches!(
            result,
            api::AVIF_RESULT_OK | api::AVIF_RESULT_NOT_IMPLEMENTED
        ) && {
            // SAFETY: Parse returned a supported status for this query. The
            // owner exclusively holds the decoder and its input is still live.
            unsafe { read::avif_decoder_has_mismatched_alpha_orientation(owner.raw.as_ptr()) }
        };
        if alpha_orientation_mismatch {
            return Err(StrictReadError::AlphaOrientationMismatch);
        }
        Self::finish_parse(owner, result, bytes, max_pixels, meta).map_err(StrictReadError::Read)
    }

    fn parse_container(
        bytes: &'a [u8],
        codec: Codec,
    ) -> Result<(Self, api::avifResult), ReadError> {
        // SAFETY: The returned pointer is checked and guarded immediately.
        let raw =
            NonNull::new(unsafe { read::avifDecoderCreate() }).ok_or(ReadError::Allocation)?;
        let mut owner = Self {
            raw,
            codec,
            threads: 1,
            parse_count: 0,
            _input: PhantomData,
        };
        // SAFETY: The decoder is live; `bytes` outlives owner, and libavif's
        // memory reader retains the slice only until the owner is dropped.
        let result = unsafe {
            let decoder = &mut *owner.raw.as_ptr();
            decoder.codecChoice = codec.choice();
            decoder.requestedSource = read::AVIF_DECODER_SOURCE_PRIMARY_ITEM;
            // Parse does not allocate pixel surfaces. Use libavif's largest
            // representable parser limits so exact rendered and coded sizes
            // reach our typed caller limit checks below.
            decoder.imageSizeLimit = u32::MAX;
            decoder.imageDimensionLimit = u32::MAX;
            decoder.imageCountLimit = 1;
            // Skip libavif's eager ICC copy during parse so we enforce
            // MAX_ICC_BYTES on `colr.iccSize` before copying a single byte.
            decoder.ignoreICC = 1;
            read::avifDecoderSetIOMemory(owner.raw.as_ptr(), bytes.as_ptr(), bytes.len())
        };
        if result != api::AVIF_RESULT_OK {
            return Err(if result == api::AVIF_RESULT_OUT_OF_MEMORY {
                ReadError::Allocation
            } else {
                ReadError::InvalidInput
            });
        }
        // SAFETY: The live decoder has a persistent memory reader.
        let result = unsafe { read::avifDecoderParse(owner.raw.as_ptr()) };
        owner.parse_count += 1;
        CONTAINER_PARSES.with(|count| count.set(count.get() + 1));
        Ok((owner, result))
    }

    fn extract_icc(
        bytes: &[u8],
        icc_range: Option<(u64, usize)>,
    ) -> Result<Option<Vec<u8>>, ReadError> {
        let Some((offset, size)) = icc_range else {
            return Ok(None);
        };
        if size == 0 {
            return Err(ReadError::InvalidInput);
        }
        if size > MAX_ICC_BYTES {
            return Err(ReadError::ProfileTooLarge);
        }
        let start = usize::try_from(offset).map_err(|_| ReadError::InvalidInput)?;
        let end = start.checked_add(size).ok_or(ReadError::InvalidInput)?;
        let slice = bytes.get(start..end).ok_or(ReadError::InvalidInput)?;
        let mut profile = Vec::new();
        profile
            .try_reserve_exact(size)
            .map_err(|_| ReadError::Allocation)?;
        profile.extend_from_slice(slice);
        Ok(Some(profile))
    }

    fn container_info(meta: Option<read::AvifContainerMetadata>) -> ContainerInfo {
        let Some(meta) = meta else {
            return ContainerInfo::default();
        };
        ContainerInfo {
            nclx: meta.nclx.map(|nclx| Nclx {
                primaries: nclx.primaries,
                transfer: nclx.transfer,
                matrix: nclx.matrix,
                full_range: nclx.full_range,
            }),
            rotation: meta.rotation,
            mirror: meta.mirror,
            clean_aperture: meta.clean_aperture,
            mirror_before_rotation: meta.mirror_before_rotation,
            findings: ContainerFindings {
                gain_map: meta.findings.gain_map,
                exif: meta.findings.exif,
                xmp: meta.findings.xmp,
                other_metadata: meta.findings.other_metadata,
                unknown_properties: meta.findings.unknown_properties,
            },
        }
    }

    fn finish_parse(
        owner: Self,
        result: api::avifResult,
        bytes: &[u8],
        max_pixels: u64,
        meta: Option<read::AvifContainerMetadata>,
    ) -> Result<(Self, ImageInfo), ReadError> {
        if result == api::AVIF_RESULT_OUT_OF_MEMORY {
            return Err(ReadError::Allocation);
        }
        // SAFETY: Parse may have initialized decoder data even when no primary
        // item is present (e.g. a track-only `avis` sequence). A file carrying
        // tracks is outside the still-image contract.
        let has_tracks = unsafe {
            let data = owner.raw.as_ref().data;
            !data.is_null() && (*data).tracks.count != 0
        };
        if has_tracks
            && matches!(
                result,
                api::AVIF_RESULT_OK | api::AVIF_RESULT_MISSING_IMAGE_ITEM
            )
        {
            return Err(ReadError::Animation);
        }
        if result != api::AVIF_RESULT_OK {
            return Err(ReadError::InvalidInput);
        }
        // SAFETY: Parse succeeded and owns `image` until decoder destruction.
        let (
            width,
            height,
            depth,
            alpha,
            alpha_premultiplied,
            primaries,
            transfer,
            matrix,
            full_range,
            transform_flags,
            image_count,
        ) = unsafe {
            let decoder = owner.raw.as_ref();
            if decoder.codecChoice != owner.codec.choice() || decoder.image.is_null() {
                return Err(ReadError::InvalidInput);
            }
            let image = &*decoder.image;
            let pixels = u64::from(image.width) * u64::from(image.height);
            if pixels == 0 {
                return Err(ReadError::InvalidInput);
            }
            if pixels > max_pixels {
                return Err(ReadError::PixelLimit {
                    pixels,
                    limit: max_pixels,
                });
            }
            if decoder.imageCount > 1 {
                return Err(ReadError::Animation);
            }
            if decoder.imageCount != 1 || image.depth != 8 && image.depth != 10 && image.depth != 12
            {
                return Err(ReadError::Unsupported);
            }
            (
                image.width,
                image.height,
                image.depth,
                decoder.alphaPresent != 0,
                image.alphaPremultiplied != 0,
                image.colorPrimaries,
                image.transferCharacteristics,
                image.matrixCoefficients,
                image.yuvRange == read::AVIF_RANGE_FULL,
                image.transformFlags,
                decoder.imageCount,
            )
        };
        // SAFETY: Parse succeeded; owner exclusively holds the decoder and
        // keeps the input memory reader alive for sample preparation.
        let headers = unsafe { read::avif_decoder_color_sequence_headers(owner.raw.as_ptr()) }
            .map_err(|result| {
                if result == api::AVIF_RESULT_OUT_OF_MEMORY {
                    ReadError::Allocation
                } else {
                    ReadError::InvalidInput
                }
            })?;
        let mut sequence = None;
        for header in headers {
            let current = SequenceInfo {
                max_width: header.maxWidth,
                max_height: header.maxHeight,
                depth: u8::try_from(header.bitDepth).map_err(|_| ReadError::Unsupported)?,
                monochrome: header.yuvFormat == read::AVIF_PIXEL_FORMAT_YUV400,
                primaries: u8::try_from(header.colorPrimaries)
                    .map_err(|_| ReadError::Unsupported)?,
                transfer: u8::try_from(header.transferCharacteristics)
                    .map_err(|_| ReadError::Unsupported)?,
                matrix: u8::try_from(header.matrixCoefficients)
                    .map_err(|_| ReadError::Unsupported)?,
                full_range: header.range == read::AVIF_RANGE_FULL,
            };
            if let Some(first) = sequence {
                if first != current {
                    return Err(ReadError::Unsupported);
                }
            } else {
                sequence = Some(current);
            }
        }
        let sequence = sequence.ok_or(ReadError::InvalidInput)?;
        let coded_pixels = u64::from(sequence.max_width) * u64::from(sequence.max_height);
        if coded_pixels == 0 {
            return Err(ReadError::InvalidInput);
        }
        if coded_pixels > max_pixels {
            return Err(ReadError::PixelLimit {
                pixels: coded_pixels,
                limit: max_pixels,
            });
        }
        let icc = Self::extract_icc(bytes, meta.and_then(|m| m.icc_range))?;
        let info = ImageInfo {
            width,
            height,
            depth,
            alpha,
            alpha_premultiplied,
            primaries,
            transfer,
            matrix,
            full_range,
            transform_flags,
            icc,
            image_count,
            sequence,
            container: Self::container_info(meta),
        };
        Ok((owner, info))
    }

    /// Run the decode with up to `threads` threads (clamped to 1..=64).
    ///
    /// libavif's YUV-to-RGB conversion splits the frame into up to `threads`
    /// row jobs (libavif caps it at eight and keeps one job where a job would
    /// depend on its neighbor's rows). Each job owns disjoint output rows, so
    /// the samples do not depend on the count. This holds for both [`Codec`]s.
    ///
    /// With [`Codec::Dav1d`] the AV1 decode runs on `threads` threads too:
    /// libavif's `maxThreads`, which its dav1d glue passes as `n_threads`
    /// with `max_frame_delay` 1, so dav1d runs one frame context and spreads
    /// its tile and superblock-row tasks (reconstruction, loop filter, CDEF,
    /// loop restoration) over a pool of `threads` workers. dav1d's output
    /// does not depend on the thread count; the reader checks that on the
    /// committed corpus (`dav1d_threads_decode_the_avif_corpus_identically`)
    /// and the 2026-11-23 record measured it on 12 and 24 MP photographs
    /// (docs/benchmarks/v1.0-avif-dav1d-threads-2026-11-23.md).
    ///
    /// With [`Codec::Libaom`] the AV1 decode stays on one thread (`maxThreads`
    /// keeps libavif's default of one). With more than one thread libaom's
    /// row-based multithreading keeps coefficient buffers for every
    /// superblock of the frame, about 1.4 GB of opaque memory for a 24 MP
    /// image on the 2026-11-12 measurement, whatever the thread count.
    ///
    /// Call it after [`Self::parse_with`] and before the first decode:
    /// libavif opens the AV1 decoder, and dav1d its thread pool, on the
    /// first decode.
    pub fn set_threads(&mut self, threads: u32) {
        self.threads = threads.clamp(1, 64);
        if self.codec == Codec::Dav1d {
            // SAFETY: The decoder is live and owned by `self`; libavif copies
            // `maxThreads` into each item's codec before that codec decodes.
            unsafe {
                (*self.raw.as_ptr()).maxThreads = i32::try_from(self.threads).unwrap_or(1);
            }
        }
    }

    fn next_image(&mut self) -> Result<*mut read::avifImage, ReadError> {
        // SAFETY: The live decoder has a parsed image and a valid memory reader.
        let result = unsafe { read::avifDecoderNthImage(self.raw.as_ptr(), 0) };
        if result != api::AVIF_RESULT_OK {
            return Err(if result == api::AVIF_RESULT_OUT_OF_MEMORY {
                ReadError::Allocation
            } else {
                ReadError::InvalidInput
            });
        }
        // SAFETY: NextImage succeeded and the decoder owns the non-null image.
        let image = unsafe { self.raw.as_ref().image };
        NonNull::new(image)
            .map(NonNull::as_ptr)
            .ok_or(ReadError::InvalidInput)
    }

    fn rgb(
        &mut self,
        pixels: *mut u8,
        row_bytes: u32,
        width: u32,
        height: u32,
        depth: u32,
        samples: Samples,
    ) -> Result<(), ReadError> {
        let image = self.next_image()?;
        // SAFETY: Both modules reproduce the same repr(C) libavif image ABI.
        // `pixels` points to a caller-owned buffer with `row_bytes * height`
        // initialized writable bytes. The decoder outlives the conversion.
        unsafe {
            let mut rgb: reformat::avifRGBImage = std::mem::zeroed();
            api::avifRGBImageSetDefaults((&raw mut rgb).cast(), image.cast());
            if rgb.width != width || rgb.height != height {
                return Err(ReadError::OutputSize);
            }
            rgb.depth = depth;
            rgb.format = samples.format();
            rgb.alphaPremultiplied = 0;
            rgb.chromaUpsampling = api::AVIF_CHROMA_UPSAMPLING_NEAREST;
            rgb.maxThreads = i32::try_from(self.threads).unwrap_or(1);
            rgb.pixels = pixels;
            rgb.rowBytes = row_bytes;
            let result = reformat::avifImageYUVToRGB(image.cast(), &raw mut rgb);
            if result != api::AVIF_RESULT_OK {
                return Err(if result == api::AVIF_RESULT_OUT_OF_MEMORY {
                    ReadError::Allocation
                } else {
                    ReadError::Unsupported
                });
            }
        }
        Ok(())
    }

    pub fn decode_u8(
        &mut self,
        pixels: &mut [u8],
        width: u32,
        height: u32,
        alpha: bool,
    ) -> Result<(), ReadError> {
        self.decode_u8_samples(pixels, width, height, Samples::rgb(alpha))
    }

    /// [`Self::decode_u8`] into the given interleaved samples.
    pub fn decode_u8_samples(
        &mut self,
        pixels: &mut [u8],
        width: u32,
        height: u32,
        samples: Samples,
    ) -> Result<(), ReadError> {
        let channels = samples.channels();
        let row_bytes = usize::try_from(width)
            .ok()
            .and_then(|n| n.checked_mul(channels))
            .ok_or(ReadError::OutputSize)?;
        if pixels.len()
            != row_bytes
                .checked_mul(height as usize)
                .ok_or(ReadError::OutputSize)?
        {
            return Err(ReadError::OutputSize);
        }
        self.rgb(
            pixels.as_mut_ptr(),
            u32::try_from(row_bytes).map_err(|_| ReadError::OutputSize)?,
            width,
            height,
            8,
            samples,
        )
    }

    pub fn decode_u16(
        &mut self,
        pixels: &mut [u16],
        width: u32,
        height: u32,
        alpha: bool,
    ) -> Result<(), ReadError> {
        self.decode_u16_samples(pixels, width, height, Samples::rgb(alpha))
    }

    /// [`Self::decode_u16`] into the given interleaved samples.
    pub fn decode_u16_samples(
        &mut self,
        pixels: &mut [u16],
        width: u32,
        height: u32,
        samples: Samples,
    ) -> Result<(), ReadError> {
        let channels = samples.channels();
        let row_samples = usize::try_from(width)
            .ok()
            .and_then(|n| n.checked_mul(channels))
            .ok_or(ReadError::OutputSize)?;
        let row_bytes = row_samples.checked_mul(2).ok_or(ReadError::OutputSize)?;
        if pixels.len()
            != row_samples
                .checked_mul(height as usize)
                .ok_or(ReadError::OutputSize)?
        {
            return Err(ReadError::OutputSize);
        }
        self.rgb(
            pixels.as_mut_ptr().cast(),
            u32::try_from(row_bytes).map_err(|_| ReadError::OutputSize)?,
            width,
            height,
            16,
            samples,
        )
    }
}

#[cfg(test)]
mod codec_identity_tests;

#[cfg(test)]
mod tests {
    use super::{Decoder, ReadError, api, read, reformat};
    use std::mem::{align_of, offset_of, size_of};

    /// The `rgb` pointer casts rely on each generated module's own copy of
    /// these `repr(C)` structs having the same layout (issue #54).
    #[test]
    fn cross_module_image_layouts_match() {
        macro_rules! same_layout {
            ($a:ty, $b:ty, [$($field:ident),*]) => {
                assert_eq!(size_of::<$a>(), size_of::<$b>());
                assert_eq!(align_of::<$a>(), align_of::<$b>());
                $(assert_eq!(offset_of!($a, $field), offset_of!($b, $field), stringify!($field));)*
            };
        }
        macro_rules! image_fields {
            ($a:ty, $b:ty) => {
                same_layout!(
                    $a,
                    $b,
                    [
                        width,
                        height,
                        depth,
                        yuvFormat,
                        yuvRange,
                        yuvChromaSamplePosition,
                        yuvPlanes,
                        yuvRowBytes,
                        imageOwnsYUVPlanes,
                        alphaPlane,
                        alphaRowBytes,
                        imageOwnsAlphaPlane,
                        alphaPremultiplied,
                        icc,
                        colorPrimaries,
                        transferCharacteristics,
                        matrixCoefficients,
                        clli,
                        transformFlags,
                        pasp,
                        clap,
                        irot,
                        imir,
                        exif,
                        xmp,
                        properties,
                        numProperties,
                        gainMap
                    ]
                );
            };
        }
        image_fields!(read::avifImage, api::avifImage);
        image_fields!(reformat::avifImage, api::avifImage);
        same_layout!(
            reformat::avifRGBImage,
            api::avifRGBImage,
            [
                width,
                height,
                depth,
                format,
                chromaUpsampling,
                chromaDownsampling,
                avoidLibYUV,
                ignoreAlpha,
                alphaPremultiplied,
                isFloat,
                maxThreads,
                pixels,
                rowBytes
            ]
        );
    }

    #[test]
    fn selected_grid_color_tiles_have_matching_sequence_headers() {
        let bytes = include_bytes!(
            "../../../codecs/libavif-rs/upstream/libavif/tests/data/sofa_grid1x5_420.avif"
        );
        let (mut decoder, info) = Decoder::parse(bytes, 100_000_000).unwrap();
        assert_eq!(info.depth, 8);
        let mut pixels = vec![0; info.width as usize * info.height as usize * 3];
        decoder
            .decode_u8(&mut pixels, info.width, info.height, false)
            .unwrap();
        assert!(pixels.iter().any(|sample| *sample != 0));
    }

    #[test]
    fn twelve_bit_native_fixture_emits_sixteen_bit_rgb() {
        let bytes = include_bytes!(
            "../../../codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/fox.profile2.12bpc.yuv444.avif"
        );
        let (mut decoder, info) = Decoder::parse(bytes, 100_000_000).unwrap();
        assert_eq!(info.depth, 12);
        let mut pixels = vec![0; info.width as usize * info.height as usize * 3];
        decoder
            .decode_u16(&mut pixels, info.width, info.height, false)
            .unwrap();
        assert!(pixels.iter().any(|sample| *sample != 0));
    }

    #[test]
    fn coded_pixel_limit_reports_exact_sequence_geometry() {
        let bytes = include_bytes!(
            "../../../codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/fox.profile2.12bpc.yuv444.avif"
        );
        let (_, info) = Decoder::parse(bytes, 100_000_000).unwrap();
        let coded = u64::from(info.sequence.max_width) * u64::from(info.sequence.max_height);
        assert!(coded > 1);
        assert!(matches!(
            Decoder::parse(bytes, coded - 1),
            Err(ReadError::PixelLimit { pixels, limit }) if pixels == coded && limit == coded - 1
        ));
    }

    #[test]
    fn animation_is_not_accepted_as_a_still_image() {
        let bytes = include_bytes!(
            "../../../codecs/libavif-rs/upstream/libavif/tests/data/colors-animated-8bpc.avif"
        );
        assert!(matches!(
            Decoder::parse(bytes, 100_000_000),
            Err(ReadError::Animation)
        ));
        // libavif AUTO would select tracks for `avis` and for this non-avif
        // major brand. Explicit primary selection must still reject both.
        let mut other_brand = bytes.to_vec();
        assert_eq!(&other_brand[4..8], b"ftyp");
        other_brand[8..12].copy_from_slice(b"mif1");
        assert!(matches!(
            Decoder::parse(&other_brand, 100_000_000),
            Err(ReadError::Animation)
        ));
    }

    /// libavif's gray output of a monochrome image is the converted Y plane,
    /// and its RGB output of the same image copies that value into R, G and
    /// B: channel 0 of the RGB output equals the gray output, bit for bit,
    /// at 8, 10 and 12 bits (ADR-0043 D2: the engine expands gray to RGB by
    /// the same copy for every format).
    #[test]
    fn monochrome_gray_output_equals_each_channel_of_the_rgb_output() {
        use super::Samples;
        const ASSETS: &str = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/"
        );
        for name in [
            "fox.profile0.8bpc.yuv420.monochrome.avif",
            "fox.profile0.10bpc.yuv420.monochrome.avif",
            "fox.profile2.12bpc.yuv420.monochrome.avif",
        ] {
            let bytes = std::fs::read(format!("{ASSETS}{name}")).unwrap();
            let (_, info) = Decoder::parse(&bytes, 100_000_000).unwrap();
            assert!(info.sequence.monochrome, "{name}");
            let pixels = info.width as usize * info.height as usize;
            let decode = |samples: Samples| {
                let (mut decoder, _) = Decoder::parse(&bytes, 100_000_000).unwrap();
                let mut out = vec![0_u16; pixels * samples.channels()];
                if info.depth == 8 {
                    let mut bytes = vec![0_u8; out.len()];
                    decoder
                        .decode_u8_samples(&mut bytes, info.width, info.height, samples)
                        .unwrap();
                    out = bytes.into_iter().map(u16::from).collect();
                } else {
                    decoder
                        .decode_u16_samples(&mut out, info.width, info.height, samples)
                        .unwrap();
                }
                out
            };
            let gray = decode(Samples::Gray);
            let rgb = decode(Samples::Rgb);
            assert!(gray.iter().any(|&v| v != gray[0]), "{name}: not flat");
            for (pixel, value) in rgb.as_chunks::<3>().0.iter().zip(&gray) {
                assert_eq!(*pixel, [*value; 3], "{name}");
            }
        }
    }

    #[test]
    fn container_header_is_parsed_once_across_preflight_and_decode() {
        use super::{Codec, MAX_ICC_BYTES, StrictReadError, thread_container_parse_count};

        const DATA: &str = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../codecs/libavif-rs/upstream/libavif/tests/data/"
        );
        const ANDROID: &str = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/"
        );

        let fixtures = [
            format!("{DATA}paris_icc_exif_xmp.avif"),
            format!("{DATA}sofa_grid1x5_420.avif"),
            format!("{DATA}abc_color_irot_alpha_irot.avif"),
            format!("{DATA}seine_sdr_gainmap_srgb.avif"),
            format!("{ANDROID}fox.profile2.12bpc.yuv444.avif"),
        ];

        for path in &fixtures {
            let bytes = std::fs::read(path).unwrap();
            for codec in [Codec::Dav1d, Codec::Libaom] {
                let before = thread_container_parse_count();
                let (mut decoder, info) = Decoder::parse_strict(&bytes, 100_000_000, codec)
                    .unwrap_or_else(|err| panic!("{path} ({codec:?}): {err:?}"));
                assert_eq!(decoder.container_parse_count(), 1, "{path}");
                assert_eq!(thread_container_parse_count() - before, 1, "{path}");

                let channels = if info.alpha { 4 } else { 3 };
                let samples = info.width as usize * info.height as usize * channels;
                if info.depth == 8 {
                    let mut pixels = vec![0_u8; samples];
                    decoder
                        .decode_u8(&mut pixels, info.width, info.height, info.alpha)
                        .unwrap();
                    // A second decode from the retained decoder still never re-parses.
                    decoder
                        .decode_u8(&mut pixels, info.width, info.height, info.alpha)
                        .unwrap();
                } else {
                    let mut pixels = vec![0_u16; samples];
                    decoder
                        .decode_u16(&mut pixels, info.width, info.height, info.alpha)
                        .unwrap();
                }
                assert_eq!(decoder.container_parse_count(), 1, "{path}");
                assert_eq!(thread_container_parse_count() - before, 1, "{path}");
            }
        }

        // Strict preflight refusals also perform exactly one container parse.
        let clap = std::fs::read(format!("{DATA}clap_irot_imir_non_essential.avif")).unwrap();
        let before = thread_container_parse_count();
        assert_eq!(
            Decoder::parse_strict(&clap, 100_000_000, Codec::Dav1d).err(),
            Some(StrictReadError::UnsupportedImageTransform)
        );
        assert_eq!(thread_container_parse_count() - before, 1);

        let mismatch = std::fs::read(format!("{DATA}abc_color_irot_alpha_NOirot.avif")).unwrap();
        let before = thread_container_parse_count();
        assert_eq!(
            Decoder::parse_strict(&mismatch, 100_000_000, Codec::Dav1d).err(),
            Some(StrictReadError::AlphaOrientationMismatch)
        );
        assert_eq!(thread_container_parse_count() - before, 1);

        // ICC size cap fails closed before any copy.
        assert_eq!(
            Decoder::extract_icc(&[], Some((0, MAX_ICC_BYTES + 1))),
            Err(ReadError::ProfileTooLarge)
        );
    }
}
