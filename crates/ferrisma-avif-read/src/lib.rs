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
use std::mem::MaybeUninit;
use std::ptr::NonNull;

mod rgb;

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
    /// Starting a codec or YUV-to-RGB worker thread failed.
    ThreadSpawn,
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

/// Shared AVIF value types re-exported from `ferrisma-libavif`'s safe boundary.
pub use avif::safe::{ChromaSamplePosition, ContentLightLevelInfo as ContentLightLevel, YuvRange};

/// Container content that a successful read does not carry into the output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // Independent findings, one flag each.
pub struct ContainerFindings {
    pub gain_map: bool,
    pub exif: bool,
    pub xmp: bool,
    pub extra_exif: bool,
    pub extra_xmp: bool,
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

/// Native planar YUV subsampling layout of an AVIF image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum YuvFormat {
    Yuv444,
    Yuv422,
    Yuv420,
    Yuv400,
}

impl YuvFormat {
    fn from_raw(raw: read::avifPixelFormat) -> Result<Self, ReadError> {
        match raw {
            read::AVIF_PIXEL_FORMAT_YUV444 => Ok(Self::Yuv444),
            read::AVIF_PIXEL_FORMAT_YUV422 => Ok(Self::Yuv422),
            read::AVIF_PIXEL_FORMAT_YUV420 => Ok(Self::Yuv420),
            read::AVIF_PIXEL_FORMAT_YUV400 => Ok(Self::Yuv400),
            _ => Err(ReadError::Unsupported),
        }
    }

    /// Chroma plane dimensions `(width, height)` for luma dimensions `(w, h)`,
    /// or `None` for monochrome (`Yuv400`).
    #[must_use]
    pub const fn chroma_dimensions(self, width: u32, height: u32) -> Option<(u32, u32)> {
        match self {
            Self::Yuv444 => Some((width, height)),
            Self::Yuv422 => Some((width.div_ceil(2), height)),
            Self::Yuv420 => Some((width.div_ceil(2), height.div_ceil(2))),
            Self::Yuv400 => None,
        }
    }
}

fn yuv_range_from_raw(raw: read::avifRange) -> YuvRange {
    if raw == read::AVIF_RANGE_FULL {
        YuvRange::Full
    } else {
        YuvRange::Limited
    }
}

fn chroma_sample_position_from_raw(raw: read::avifChromaSamplePosition) -> ChromaSamplePosition {
    match raw {
        read::AVIF_CHROMA_SAMPLE_POSITION_VERTICAL => ChromaSamplePosition::Vertical,
        read::AVIF_CHROMA_SAMPLE_POSITION_COLOCATED => ChromaSamplePosition::Colocated,
        read::AVIF_CHROMA_SAMPLE_POSITION_RESERVED => ChromaSamplePosition::Reserved,
        _ => ChromaSamplePosition::Unknown,
    }
}

/// Borrowed byte-strided plane of a decoded AVIF `avifImage`.
///
/// For 8-bit images each sample is 1 byte (`u8`). For 10-bit and 12-bit images
/// each sample is 2 bytes (`u16` in host byte order).
///
/// Only the active samples of each row are readable. The stride padding between
/// rows is memory the decoder allocated without initializing it, so no `&[u8]`
/// may cover it. The fields are private because [`YuvPlane::row_slice`] relies
/// on them: only `build_yuv_plane` creates a plane.
#[derive(Clone, Copy, Debug)]
pub struct YuvPlane<'a> {
    /// From the first sample to the last active sample. The first
    /// `width * sample_bytes` bytes of every `row_bytes` are initialized.
    bytes: &'a [MaybeUninit<u8>],
    width: u32,
    height: u32,
    row_bytes: usize,
    sample_bytes: usize,
}

impl<'a> YuvPlane<'a> {
    /// Samples per row.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Number of rows.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Bytes per sample: `1` for 8-bit planes, `2` for deeper ones.
    #[must_use]
    pub const fn sample_bytes(&self) -> usize {
        self.sample_bytes
    }

    /// Active sample bytes for row `y` (excluding stride padding).
    #[must_use]
    pub fn row(&self, y: u32) -> Option<&'a [u8]> {
        self.row_slice(y, 0, self.width)
    }

    /// Active sample bytes for row `y`, starting at column `x` for `width`
    /// samples (excluding stride padding).
    #[must_use]
    pub fn row_slice(&self, y: u32, x: u32, width: u32) -> Option<&'a [u8]> {
        if y >= self.height || x.checked_add(width).is_none_or(|end| end > self.width) {
            return None;
        }
        let row_start = usize::try_from(y).ok()?.checked_mul(self.row_bytes)?;
        let col_offset = usize::try_from(x).ok()?.checked_mul(self.sample_bytes)?;
        let span = usize::try_from(width)
            .ok()?
            .checked_mul(self.sample_bytes)?;
        let start = row_start.checked_add(col_offset)?;
        let end = start.checked_add(span)?;
        let active = self.bytes.get(start..end)?;
        // SAFETY: the range starts in row `y < height` and ends at or before
        // column `width`, so it holds active samples only, which
        // `build_yuv_plane`'s caller guaranteed to be initialized.
        Some(unsafe { active.assume_init_ref() })
    }
}

/// Borrowed view over decoded native YUV(A) planes owned by [`Decoder`],
/// avoiding `avifImageYUVToRGB` and any full-frame RGB copy.
#[derive(Clone, Copy, Debug)]
pub struct YuvFrame<'a> {
    pub width: u32,
    pub height: u32,
    pub depth: u8,
    pub yuv_format: YuvFormat,
    pub yuv_range: YuvRange,
    pub chroma_sample_position: ChromaSamplePosition,
    pub color_primaries: u16,
    pub transfer_characteristics: u16,
    pub matrix_coefficients: u16,
    pub alpha_premultiplied: bool,
    pub y: YuvPlane<'a>,
    pub u: Option<YuvPlane<'a>>,
    pub v: Option<YuvPlane<'a>>,
    pub alpha: Option<YuvPlane<'a>>,
}

#[derive(Clone, Debug)]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub yuv_format: YuvFormat,
    pub chroma_sample_position: ChromaSamplePosition,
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
    /// Non-zero Content Light Level Information (`clli`) box on the primary
    /// item, if present.
    pub clli: Option<ContentLightLevel>,
    /// Mastering Display Colour Volume (`mdcv`) property present on a consumed
    /// item.
    pub has_mdcv: bool,
    /// True when a consumed item carries an uninterpreted property other than
    /// `clli` and `mdcv` (for example `pasp` or custom boxes).
    pub unknown_non_hdr_properties: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SequenceInfo {
    pub max_width: u32,
    pub max_height: u32,
    pub depth: u8,
    pub yuv_format: YuvFormat,
    pub chroma_sample_position: ChromaSamplePosition,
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
            if let Some(pixels) = meta.max_consumed_extent_pixels
                && pixels > max_pixels
            {
                return Err(StrictReadError::Read(ReadError::PixelLimit {
                    pixels,
                    limit: max_pixels,
                }));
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
                extra_exif: meta.findings.extra_exif,
                extra_xmp: meta.findings.extra_xmp,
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
        if result == api::AVIF_RESULT_BMFF_PARSE_FAILED
            && let Some(meta) = meta
        {
            if let Some((w, h)) = meta.extent {
                let rendered = u64::from(w) * u64::from(h);
                if rendered > max_pixels {
                    return Err(ReadError::PixelLimit {
                        pixels: rendered,
                        limit: max_pixels,
                    });
                }
            }
            if let Some(pixels) = meta.max_consumed_extent_pixels
                && pixels > max_pixels
            {
                return Err(ReadError::PixelLimit {
                    pixels,
                    limit: max_pixels,
                });
            }
        }
        if result != api::AVIF_RESULT_OK {
            return Err(ReadError::InvalidInput);
        }
        // SAFETY: Parse succeeded and owns `image` until decoder destruction.
        let (
            width,
            height,
            depth,
            image_yuv_format,
            image_chroma_pos,
            alpha,
            alpha_premultiplied,
            primaries,
            transfer,
            matrix,
            full_range,
            transform_flags,
            image_count,
            clli,
            has_mdcv,
            unknown_non_hdr_properties,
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
            let clli =
                (image.clli.maxCLL != 0 || image.clli.maxPALL != 0).then_some(ContentLightLevel {
                    max_cll: image.clli.maxCLL,
                    max_pall: image.clli.maxPALL,
                });
            let (has_mdcv, unknown_non_hdr_properties) =
                inspect_hdr_and_unknown_properties(decoder);
            (
                image.width,
                image.height,
                image.depth,
                image.yuvFormat,
                image.yuvChromaSamplePosition,
                decoder.alphaPresent != 0,
                image.alphaPremultiplied != 0,
                image.colorPrimaries,
                image.transferCharacteristics,
                image.matrixCoefficients,
                image.yuvRange == read::AVIF_RANGE_FULL,
                image.transformFlags,
                decoder.imageCount,
                clli,
                has_mdcv,
                unknown_non_hdr_properties,
            )
        };
        // SAFETY: Parse succeeded; owner exclusively holds the decoder and
        // keeps the input memory reader alive for sample preparation.
        let parsed_tiles =
            unsafe { read::avif_decoder_tile_headers(owner.raw.as_ptr()) }.map_err(|result| {
                if result == api::AVIF_RESULT_OUT_OF_MEMORY {
                    ReadError::Allocation
                } else {
                    ReadError::InvalidInput
                }
            })?;
        let mut max_decode_pixels = u64::from(width) * u64::from(height);
        let mut max_decode_dimension = width.max(height);
        for (grid_width, grid_height) in parsed_tiles.grid_extents {
            let grid_pixels = u64::from(grid_width) * u64::from(grid_height);
            if grid_pixels == 0 {
                return Err(ReadError::InvalidInput);
            }
            if grid_pixels > max_pixels {
                return Err(ReadError::PixelLimit {
                    pixels: grid_pixels,
                    limit: max_pixels,
                });
            }
            max_decode_pixels = max_decode_pixels.max(grid_pixels);
            max_decode_dimension = max_decode_dimension.max(grid_width).max(grid_height);
        }
        let mut sequence = None;
        for tile in parsed_tiles.tiles {
            let tile_pixels = u64::from(tile.tile_width) * u64::from(tile.tile_height);
            if tile_pixels == 0 {
                return Err(ReadError::InvalidInput);
            }
            if tile_pixels > max_pixels {
                return Err(ReadError::PixelLimit {
                    pixels: tile_pixels,
                    limit: max_pixels,
                });
            }
            let header = tile.sequence;
            let coded_pixels = u64::from(header.maxWidth) * u64::from(header.maxHeight);
            if coded_pixels == 0 {
                return Err(ReadError::InvalidInput);
            }
            if coded_pixels > max_pixels {
                return Err(ReadError::PixelLimit {
                    pixels: coded_pixels,
                    limit: max_pixels,
                });
            }
            max_decode_pixels = max_decode_pixels.max(tile_pixels).max(coded_pixels);
            max_decode_dimension = max_decode_dimension
                .max(tile.tile_width)
                .max(tile.tile_height)
                .max(header.maxWidth)
                .max(header.maxHeight);

            if tile.item_category != read::AVIF_ITEM_COLOR {
                continue;
            }
            let yuv_format = YuvFormat::from_raw(header.yuvFormat)?;
            let current = SequenceInfo {
                max_width: header.maxWidth,
                max_height: header.maxHeight,
                depth: u8::try_from(header.bitDepth).map_err(|_| ReadError::Unsupported)?,
                yuv_format,
                chroma_sample_position: chroma_sample_position_from_raw(
                    header.chromaSamplePosition,
                ),
                monochrome: yuv_format == YuvFormat::Yuv400,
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
        let max_pixels_u32 = u32::try_from(max_pixels).unwrap_or(u32::MAX);
        let decode_size_limit = u32::try_from(max_decode_pixels.min(max_pixels))
            .unwrap_or(u32::MAX)
            .max(1);
        let decode_dimension_limit = max_decode_dimension.min(max_pixels_u32).max(1);
        // SAFETY: `owner` exclusively holds the parsed live decoder. Lower the
        // parser-only limits before any decode entry point (`decode_u8*`,
        // `decode_u16*`, `decode_yuv`) calls `avifDecoderNthImage`, so dav1d's
        // and libaom's `frame_size_limit` and libavif's `avifImageScaleWithLimit`
        // reject crafted frame-size overrides before pixel allocation.
        unsafe {
            let decoder = &mut *owner.raw.as_ptr();
            decoder.imageSizeLimit = decode_size_limit;
            decoder.imageDimensionLimit = decode_dimension_limit;
        }
        let yuv_format = if image_yuv_format == read::AVIF_PIXEL_FORMAT_NONE {
            sequence.yuv_format
        } else {
            YuvFormat::from_raw(image_yuv_format)?
        };
        let chroma_sample_position = if image_yuv_format == read::AVIF_PIXEL_FORMAT_NONE {
            sequence.chroma_sample_position
        } else {
            chroma_sample_position_from_raw(image_chroma_pos)
        };
        let icc = Self::extract_icc(bytes, meta.and_then(|m| m.icc_range))?;
        let info = ImageInfo {
            width,
            height,
            depth,
            yuv_format,
            chroma_sample_position,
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
            clli,
            has_mdcv,
            unknown_non_hdr_properties,
        };
        Ok((owner, info))
    }

    /// Run the decode with up to `threads` threads (clamped to 1..=64).
    ///
    /// The YUV-to-RGB conversion splits the frame into up to `threads` row
    /// jobs, at most eight, both in the SIMD kernels (which use fewer for small
    /// images) and in libavif's own converter (which keeps one job where a job
    /// would depend on its neighbor's rows). Each job owns disjoint output
    /// rows, so the samples do not depend on the count. This holds for both
    /// [`Codec`]s.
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
            // SAFETY: `self.raw` is a live, exclusively accessed decoder
            // immediately after `avifDecoderNthImage` returned `result`.
            let kind =
                unsafe { read::avif_decoder_classify_decode_failure(self.raw.as_ptr(), result) };
            return Err(match kind {
                read::AvifDecodeFailureKind::Allocation => ReadError::Allocation,
                read::AvifDecodeFailureKind::ThreadSpawn => ReadError::ThreadSpawn,
                read::AvifDecodeFailureKind::Decode => ReadError::InvalidInput,
            });
        }
        // SAFETY: NextImage succeeded and the decoder owns the non-null image.
        let image = unsafe { self.raw.as_ref().image };
        NonNull::new(image)
            .map(NonNull::as_ptr)
            .ok_or(ReadError::InvalidInput)
    }

    /// Classify a non-OK status from `avifImageYUVToRGB`, distinguishing
    /// multithreaded worker creation failures (`AVIF_RESULT_REFORMAT_FAILED`
    /// after `avifPrepareReformatState` would succeed) from unsupported layouts.
    ///
    /// # Safety
    /// `image` must point to a live decoded `reformat::avifImage` and `rgb` to
    /// the matching `reformat::avifRGBImage` passed to `avifImageYUVToRGB`.
    unsafe fn classify_reformat_error(
        image: *const reformat::avifImage,
        rgb: &reformat::avifRGBImage,
        result: api::avifResult,
    ) -> ReadError {
        if result == api::AVIF_RESULT_OUT_OF_MEMORY {
            return ReadError::Allocation;
        }
        if result == api::AVIF_RESULT_REFORMAT_FAILED && rgb.maxThreads > 1 {
            // SAFETY: Caller guarantees `image` is a live decoded `avifImage`.
            let img = unsafe { &*image };
            let jobs = u32::try_from(rgb.maxThreads.clamp(1, 8)).unwrap_or(1);
            if jobs > 1
                && img.height / 2 >= jobs
                && !img.yuvPlanes[0].is_null()
                && rgb.width == img.width
                && rgb.height == img.height
            {
                let ycgco_re = u32::from(img.matrixCoefficients)
                    == reformat::AVIF_MATRIX_COEFFICIENTS_YCGCO_RE;
                let ycgco_ro = u32::from(img.matrixCoefficients)
                    == reformat::AVIF_MATRIX_COEFFICIENTS_YCGCO_RO;
                let bit_offset_ok = if ycgco_re {
                    img.depth.wrapping_sub(2) == rgb.depth
                } else if ycgco_ro {
                    img.depth.wrapping_sub(1) == rgb.depth
                } else {
                    true
                };
                if bit_offset_ok {
                    // SAFETY: Both structs are POD `#[repr(C)]` types; zeroed
                    // buffers are valid outputs for libavif's color-space info
                    // checks.
                    let (rgb_ok, yuv_ok) = unsafe {
                        let mut rgb_info: reformat::avifRGBColorSpaceInfo = std::mem::zeroed();
                        let mut yuv_info: reformat::avifYUVColorSpaceInfo = std::mem::zeroed();
                        (
                            reformat::avifGetRGBColorSpaceInfo(rgb, &raw mut rgb_info) != 0,
                            reformat::avifGetYUVColorSpaceInfo(image, &raw mut yuv_info) != 0,
                        )
                    };
                    if rgb_ok && yuv_ok {
                        return ReadError::ThreadSpawn;
                    }
                }
            }
        }
        ReadError::Unsupported
    }

    /// Decode and convert to interleaved samples of `T`'s depth: with the
    /// bit-identical SIMD kernels where they apply (`rgb::ColorPlanes`),
    /// otherwise with the port's `avifImageYUVToRGB`.
    fn rgb<T: rgb::Sample>(
        &mut self,
        pixels: &mut [T],
        width: u32,
        height: u32,
        samples: Samples,
    ) -> Result<(), ReadError> {
        let row_samples = usize::try_from(width)
            .ok()
            .and_then(|n| n.checked_mul(samples.channels()))
            .ok_or(ReadError::OutputSize)?;
        let row_bytes = row_samples
            .checked_mul(size_of::<T>())
            .and_then(|n| u32::try_from(n).ok())
            .ok_or(ReadError::OutputSize)?;
        if Some(pixels.len()) != row_samples.checked_mul(height as usize) {
            return Err(ReadError::OutputSize);
        }
        let image: *mut reformat::avifImage = self.next_image()?.cast();
        // SAFETY: Both modules reproduce the same repr(C) libavif image ABI.
        // The decoder owns the non-null decoded image, whose planes stay valid
        // and unmodified while `self` is borrowed here.
        let planes = unsafe {
            let decoded = &*image;
            if decoded.width != width || decoded.height != height {
                return Err(ReadError::OutputSize);
            }
            rgb::ColorPlanes::<T>::new(decoded, samples)
        };
        if let Some(planes) = planes
            && planes.convert(pixels, self.threads)?
        {
            return Ok(());
        }
        // SAFETY: `image` is as above. `pixels` is a caller-owned buffer with
        // `row_bytes * height` initialized writable bytes, checked above, and
        // the decoder outlives the conversion.
        unsafe {
            let mut rgb: reformat::avifRGBImage = std::mem::zeroed();
            api::avifRGBImageSetDefaults((&raw mut rgb).cast(), image.cast());
            rgb.depth = T::RGB_DEPTH;
            rgb.format = samples.format();
            rgb.alphaPremultiplied = 0;
            rgb.chromaUpsampling = api::AVIF_CHROMA_UPSAMPLING_NEAREST;
            rgb.maxThreads = i32::try_from(self.threads).unwrap_or(1);
            rgb.pixels = pixels.as_mut_ptr().cast();
            rgb.rowBytes = row_bytes;
            let result = reformat::avifImageYUVToRGB(image, &raw mut rgb);
            if result != api::AVIF_RESULT_OK {
                return Err(Self::classify_reformat_error(image, &rgb, result));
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
        self.rgb(pixels, width, height, samples)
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
        self.rgb(pixels, width, height, samples)
    }

    /// Decode the primary still image and borrow its native YUV (and optional
    /// alpha) planes directly from libavif's `avifImage`, without running
    /// `avifImageYUVToRGB` or allocating an RGB frame.
    ///
    /// The returned [`YuvFrame`] borrows `&mut self`, preventing re-decoding
    /// or mutating the decoder while the borrowed planes remain in use.
    pub fn decode_yuv(&mut self) -> Result<YuvFrame<'_>, ReadError> {
        let image_ptr = self.next_image()?;
        // SAFETY: `next_image` returned a non-null `avifImage` owned by `self`
        // whose decoded planes remain valid and immutable for the lifetime of
        // the `&mut self` borrow.
        unsafe {
            let image = &*image_ptr;
            if image.width == 0 || image.height == 0 {
                return Err(ReadError::InvalidInput);
            }
            let depth = u8::try_from(image.depth).map_err(|_| ReadError::Unsupported)?;
            if !matches!(depth, 8 | 10 | 12) {
                return Err(ReadError::Unsupported);
            }
            let sample_bytes = if depth > 8 { 2 } else { 1 };
            let yuv_format = YuvFormat::from_raw(image.yuvFormat)?;
            let yuv_range = yuv_range_from_raw(image.yuvRange);
            let chroma_sample_position =
                chroma_sample_position_from_raw(image.yuvChromaSamplePosition);
            let y = build_yuv_plane(
                image.yuvPlanes[0],
                image.yuvRowBytes[0],
                image.width,
                image.height,
                sample_bytes,
            )?;
            let (u, v) =
                if let Some((cw, ch)) = yuv_format.chroma_dimensions(image.width, image.height) {
                    let u = build_yuv_plane(
                        image.yuvPlanes[1],
                        image.yuvRowBytes[1],
                        cw,
                        ch,
                        sample_bytes,
                    )?;
                    let v = build_yuv_plane(
                        image.yuvPlanes[2],
                        image.yuvRowBytes[2],
                        cw,
                        ch,
                        sample_bytes,
                    )?;
                    (Some(u), Some(v))
                } else {
                    (None, None)
                };
            let alpha = if !image.alphaPlane.is_null() {
                Some(build_yuv_plane(
                    image.alphaPlane,
                    image.alphaRowBytes,
                    image.width,
                    image.height,
                    sample_bytes,
                )?)
            } else {
                None
            };
            Ok(YuvFrame {
                width: image.width,
                height: image.height,
                depth,
                yuv_format,
                yuv_range,
                chroma_sample_position,
                color_primaries: image.colorPrimaries,
                transfer_characteristics: image.transferCharacteristics,
                matrix_coefficients: image.matrixCoefficients,
                alpha_premultiplied: image.alphaPremultiplied != 0,
                y,
                u,
                v,
                alpha,
            })
        }
    }

    /// Borrow the primary item's EXIF metadata parsed during
    /// `avifDecoderParse`, if present and non-empty.
    #[must_use]
    pub fn exif(&self) -> Option<&[u8]> {
        // SAFETY: `self.raw` is a live parsed decoder owned by `self`.
        // `image` and its `exif` buffer remain owned by libavif until drop.
        unsafe {
            let image = self.raw.as_ref().image;
            if image.is_null() {
                return None;
            }
            let exif = &(*image).exif;
            if exif.data.is_null() || exif.size == 0 {
                return None;
            }
            Some(std::slice::from_raw_parts(exif.data, exif.size))
        }
    }

    /// Borrow the primary item's XMP metadata parsed during
    /// `avifDecoderParse`, if present and non-empty.
    #[must_use]
    pub fn xmp(&self) -> Option<&[u8]> {
        // SAFETY: `self.raw` is a live parsed decoder owned by `self`.
        // `image` and its `xmp` buffer remain owned by libavif until drop.
        unsafe {
            let image = self.raw.as_ref().image;
            if image.is_null() {
                return None;
            }
            let xmp = &(*image).xmp;
            if xmp.data.is_null() || xmp.size == 0 {
                return None;
            }
            Some(std::slice::from_raw_parts(xmp.data, xmp.size))
        }
    }
}

/// Inspect consumed item properties (primary, grid cells, alpha auxiliary items)
/// to separate `clli` / `mdcv` HDR metadata from other uninterpreted container
/// properties (`pasp`, custom boxes, unknown `colr` types).
///
/// # Safety
/// `decoder` must point to a live `avifDecoder` whose `avifDecoderParse` has
/// already succeeded.
unsafe fn inspect_hdr_and_unknown_properties(decoder: &read::avifDecoder) -> (bool, bool) {
    const UNDERSTOOD: [&[u8; 4]; 8] = [
        b"av1C", b"ispe", b"colr", b"pixi", b"irot", b"imir", b"clap", b"auxC",
    ];
    const DECODER_PROPS: [&[u8; 4]; 3] = [b"a1op", b"lsel", b"a1lx"];
    const ALPHA_URN_MPEG: &[u8] = b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha";
    const ALPHA_URN_HEVC: &[u8] = b"urn:mpeg:hevc:2015:auxid:1";

    if decoder.data.is_null() {
        return (false, false);
    }
    // SAFETY: `decoder.data` is non-null and owned by the parsed decoder.
    let meta = unsafe { (*decoder.data).meta };
    if meta.is_null() {
        return (false, false);
    }
    // SAFETY: `meta` is non-null and owned by `decoder.data`.
    let meta = unsafe { &*meta };
    let primary_id = meta.primaryItemID;
    if primary_id == 0 || meta.items.count == 0 || meta.items.item.is_null() {
        return (false, false);
    }
    // SAFETY: `meta.items` owns `count` initialized item pointers.
    let items = unsafe { std::slice::from_raw_parts(meta.items.item, meta.items.count as usize) };
    let find_item = |id: u32| -> Option<&read::avifDecoderItem> {
        items.iter().find_map(|&ptr| {
            if ptr.is_null() {
                None
            } else {
                // SAFETY: Non-null entry points to a live parser-owned item.
                let item = unsafe { &*ptr };
                (item.id == id).then_some(item)
            }
        })
    };
    let item_props = |item: &read::avifDecoderItem| -> &[read::avifProperty] {
        if item.properties.count == 0 || item.properties.prop.is_null() {
            &[]
        } else {
            // SAFETY: `item.properties` owns `count` initialized properties.
            unsafe {
                std::slice::from_raw_parts(item.properties.prop, item.properties.count as usize)
            }
        }
    };
    let mut consumed = vec![primary_id];
    let expand_dimg = |consumed: &mut Vec<u32>, start: usize| {
        let mut at = start;
        while at < consumed.len() {
            let id = consumed[at];
            if let Some(item) = find_item(id)
                && item.dimgInputs.count != 0
                && !item.dimgInputs.id.is_null()
            {
                // SAFETY: `item.dimgInputs` owns `count` initialized item IDs.
                let ids = unsafe {
                    std::slice::from_raw_parts(item.dimgInputs.id, item.dimgInputs.count as usize)
                };
                for &target in ids {
                    if !consumed.contains(&target) {
                        consumed.push(target);
                    }
                }
            }
            at += 1;
        }
    };
    expand_dimg(&mut consumed, 0);
    let color_count = consumed.len();
    for &ptr in items {
        if ptr.is_null() {
            continue;
        }
        // SAFETY: Non-null entry points to a live parser-owned item.
        let item = unsafe { &*ptr };
        let refs = if item.references.count == 0 || item.references.ref_0.is_null() {
            &[]
        } else {
            // SAFETY: `item.references` owns `count` initialized references.
            unsafe {
                std::slice::from_raw_parts(item.references.ref_0, item.references.count as usize)
            }
        };
        let references_color = refs
            .iter()
            .any(|r| &r.type_0 == b"auxl" && consumed[..color_count].contains(&r.toID));
        if !references_color {
            continue;
        }
        let is_alpha = item_props(item).iter().any(|prop| {
            if prop.isOpaque != 0 || &prop.type_0 != b"auxC" {
                return false;
            }
            // SAFETY: Non-opaque `auxC` initializes `prop.u.auxC.auxType` as a
            // NUL-terminated C string.
            let raw = unsafe { std::ffi::CStr::from_ptr(prop.u.auxC.auxType.as_ptr()).to_bytes() };
            raw == ALPHA_URN_MPEG || raw == ALPHA_URN_HEVC
        });
        if is_alpha && !consumed.contains(&item.id) {
            consumed.push(item.id);
        }
    }
    expand_dimg(&mut consumed, color_count);

    let mut has_mdcv = false;
    let mut unknown_non_hdr = false;
    for &id in &consumed {
        let Some(item) = find_item(id) else {
            continue;
        };
        for prop in item_props(item) {
            if &prop.type_0 == b"mdcv" {
                has_mdcv = true;
                continue;
            }
            if &prop.type_0 == b"clli" {
                continue;
            }
            let understood = UNDERSTOOD.contains(&&prop.type_0);
            if !understood && !DECODER_PROPS.contains(&&prop.type_0) {
                unknown_non_hdr = true;
            }
            if &prop.type_0 == b"colr" && prop.isOpaque == 0 {
                // SAFETY: Non-opaque `colr` initializes `prop.u.colr`.
                let colr = unsafe { &prop.u.colr };
                if colr.hasICC == 0 && colr.hasNCLX == 0 {
                    unknown_non_hdr = true;
                }
            }
        }
    }
    (has_mdcv, unknown_non_hdr)
}

/// Build a safe borrowed plane view from a decoded `avifImage` plane pointer.
///
/// # Safety
/// `ptr` (when non-null) must point into one allocation that covers
/// `(height - 1) * row_bytes + width * sample_bytes` bytes and remains valid and
/// immutable for `'a`. The first `width * sample_bytes` bytes of each of the
/// `height` rows must be initialized. The padding between them need not be:
/// dav1d and libavif allocate planes without zeroing them.
unsafe fn build_yuv_plane<'a>(
    ptr: *mut u8,
    row_bytes: u32,
    width: u32,
    height: u32,
    sample_bytes: usize,
) -> Result<YuvPlane<'a>, ReadError> {
    if ptr.is_null() || width == 0 || height == 0 {
        return Err(ReadError::InvalidInput);
    }
    let row_bytes = usize::try_from(row_bytes).map_err(|_| ReadError::OutputSize)?;
    let active_row_bytes = usize::try_from(width)
        .ok()
        .and_then(|w| w.checked_mul(sample_bytes))
        .ok_or(ReadError::OutputSize)?;
    if row_bytes < active_row_bytes {
        return Err(ReadError::InvalidInput);
    }
    let last_row_offset = usize::try_from(height - 1)
        .ok()
        .and_then(|rows| rows.checked_mul(row_bytes))
        .ok_or(ReadError::OutputSize)?;
    let span = last_row_offset
        .checked_add(active_row_bytes)
        .ok_or(ReadError::OutputSize)?;
    if isize::try_from(span).is_err() {
        return Err(ReadError::OutputSize);
    }
    // SAFETY: Caller guarantees `ptr` is valid for `span` bytes over lifetime
    // `'a`, and we checked `span <= isize::MAX`. `MaybeUninit<u8>` has the
    // layout of `u8` and may cover the uninitialized stride padding.
    let bytes = unsafe { std::slice::from_raw_parts(ptr.cast_const().cast(), span) };
    Ok(YuvPlane {
        bytes,
        width,
        height,
        row_bytes,
        sample_bytes,
    })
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

    #[test]
    fn decode_yuv_borrows_native_planes_with_metadata_for_8_10_12_bit_and_alpha() {
        use super::{ChromaSamplePosition, Codec, YuvFormat};

        let ten_bit_alpha =
            include_bytes!("../../../tests/fixtures/avif-deep/d10-420-alpha-q60.avif");
        for codec in [Codec::Dav1d, Codec::Libaom] {
            let (mut decoder, info) =
                Decoder::parse_with(ten_bit_alpha, 100_000_000, codec).unwrap();
            assert_eq!(info.depth, 10);
            assert_eq!(info.yuv_format, YuvFormat::Yuv420);
            assert!(info.alpha);
            let frame = decoder.decode_yuv().unwrap();
            assert_eq!(frame.width, info.width);
            assert_eq!(frame.height, info.height);
            assert_eq!(frame.depth, 10);
            assert_eq!(frame.yuv_format, YuvFormat::Yuv420);
            assert_eq!(frame.chroma_sample_position, ChromaSamplePosition::Unknown);
            assert!(!frame.alpha_premultiplied);
            assert_eq!(frame.y.sample_bytes(), 2);
            assert_eq!(frame.y.width, info.width);
            assert_eq!(frame.y.height, info.height);
            let u = frame.u.expect("4:2:0 must expose U plane");
            let v = frame.v.expect("4:2:0 must expose V plane");
            assert_eq!(
                (u.width, u.height),
                (info.width.div_ceil(2), info.height.div_ceil(2))
            );
            assert_eq!((v.width, v.height), (u.width, u.height));
            let alpha = frame.alpha.expect("alpha fixture must expose alpha plane");
            assert_eq!((alpha.width, alpha.height), (info.width, info.height));
            assert!(frame.y.row(0).is_some());
            assert!(frame.y.row(info.height).is_none());
            assert!(u.row(0).is_some());
            assert!(v.row(0).is_some());
            assert!(alpha.row(0).is_some());
        }

        let grid_8bit = include_bytes!(
            "../../../codecs/libavif-rs/upstream/libavif/tests/data/sofa_grid1x5_420.avif"
        );
        let (mut decoder, info) = Decoder::parse(grid_8bit, 100_000_000).unwrap();
        let frame = decoder.decode_yuv().unwrap();
        assert_eq!(frame.depth, 8);
        assert_eq!(frame.yuv_format, YuvFormat::Yuv420);
        assert_eq!(frame.y.sample_bytes(), 1);
        assert_eq!(frame.y.width, info.width);
        assert_eq!(frame.y.height, info.height);
        assert!(frame.u.is_some() && frame.v.is_some());
        assert!(frame.alpha.is_none());

        let twelve_bit = include_bytes!(
            "../../../codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/fox.profile2.12bpc.yuv444.avif"
        );
        let (mut decoder, _) = Decoder::parse(twelve_bit, 100_000_000).unwrap();
        let frame = decoder.decode_yuv().unwrap();
        assert_eq!(frame.depth, 12);
        assert_eq!(frame.yuv_format, YuvFormat::Yuv444);
        assert_eq!(frame.y.sample_bytes(), 2);
        assert_eq!(frame.u.unwrap().width, frame.width);
        assert_eq!(frame.u.unwrap().height, frame.height);

        let mono = include_bytes!(
            "../../../codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/fox.profile0.10bpc.yuv420.monochrome.avif"
        );
        let (mut decoder, _) = Decoder::parse(mono, 100_000_000).unwrap();
        let frame = decoder.decode_yuv().unwrap();
        assert_eq!(frame.yuv_format, YuvFormat::Yuv400);
        assert!(frame.u.is_none() && frame.v.is_none());
    }

    /// Simple MSB-first bitstream writer for crafting minimal AV1 OBUs in tests.
    struct BitWriter {
        bytes: Vec<u8>,
        bit_pos: u8,
    }

    impl BitWriter {
        fn new() -> Self {
            Self {
                bytes: Vec::new(),
                bit_pos: 0,
            }
        }

        fn write_bit(&mut self, bit: bool) {
            if self.bit_pos == 0 {
                self.bytes.push(0);
            }
            if bit {
                let last = self.bytes.last_mut().unwrap();
                *last |= 1 << (7 - self.bit_pos);
            }
            self.bit_pos = (self.bit_pos + 1) & 7;
        }

        fn write_bits(&mut self, value: u32, count: u8) {
            for shift in (0..count).rev() {
                self.write_bit(((value >> shift) & 1) != 0);
            }
        }

        fn write_trailing_bits(&mut self) {
            self.write_bit(true);
            while self.bit_pos != 0 {
                self.write_bit(false);
            }
        }

        fn byte_align(&mut self) {
            while self.bit_pos != 0 {
                self.write_bit(false);
            }
        }

        fn into_bytes(self) -> Vec<u8> {
            self.bytes
        }
    }

    fn write_obu(out: &mut Vec<u8>, obu_type: u8, payload: &[u8]) {
        // obu_forbidden_bit=0, obu_type (4 bits), obu_extension_flag=0, obu_has_size_field=1, reserved=0
        out.push((obu_type << 3) | 0x02);
        let mut remaining = payload.len();
        loop {
            let mut byte = (remaining & 0x7f) as u8;
            remaining >>= 7;
            if remaining != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if remaining == 0 {
                break;
            }
        }
        out.extend_from_slice(payload);
    }

    fn build_av1_seq_hdr_obu(
        max_width: u32,
        max_height: u32,
        reduced_still_picture_header: bool,
        high_bitdepth: bool,
        monochrome: bool,
    ) -> Vec<u8> {
        let mut bw = BitWriter::new();
        bw.write_bits(0, 3); // seq_profile = 0
        bw.write_bit(true); // still_picture = 1
        bw.write_bit(reduced_still_picture_header);
        if reduced_still_picture_header {
            bw.write_bits(0, 5); // seq_level_idx[0]
        } else {
            bw.write_bit(false); // timing_info_present_flag
            bw.write_bit(false); // initial_display_delay_present_flag
            bw.write_bits(0, 5); // operating_points_cnt_minus_1 = 0
            bw.write_bits(0, 12); // operating_point_idc[0]
            bw.write_bits(0, 5); // seq_level_idx[0]
        }
        bw.write_bits(15, 4); // frame_width_bits_minus_1 = 15 (16 bits)
        bw.write_bits(15, 4); // frame_height_bits_minus_1 = 15 (16 bits)
        bw.write_bits(max_width - 1, 16);
        bw.write_bits(max_height - 1, 16);
        if !reduced_still_picture_header {
            bw.write_bit(false); // frame_id_numbers_present_flag
        }
        bw.write_bit(false); // use_128x128_superblock (64x64)
        bw.write_bit(true); // enable_filter_intra
        bw.write_bit(true); // enable_intra_edge_filter
        if !reduced_still_picture_header {
            bw.write_bit(false); // enable_interintra_compound
            bw.write_bit(false); // enable_masked_compound
            bw.write_bit(false); // enable_warped_motion
            bw.write_bit(false); // enable_dual_filter
            bw.write_bit(false); // enable_order_hint
            bw.write_bit(true); // seq_choose_screen_content_tools = SELECT
            bw.write_bit(true); // seq_choose_integer_mv = SELECT
        }
        bw.write_bit(false); // enable_superres
        bw.write_bit(false); // enable_cdef
        bw.write_bit(false); // enable_restoration
        // color_config()
        bw.write_bit(high_bitdepth);
        bw.write_bit(monochrome);
        bw.write_bit(false); // color_description_present_flag
        bw.write_bit(true); // color_range = full
        if !monochrome {
            // For seq_profile == 0, subsampling_x = 1 and subsampling_y = 1 are implied.
            bw.write_bits(0, 2); // chroma_sample_position = unknown
            bw.write_bit(false); // separate_uv_delta_q
        }
        bw.write_bit(false); // film_grain_params_present
        bw.write_trailing_bits();
        bw.into_bytes()
    }

    fn tile_log2(blk_size: u32, target: u32) -> u32 {
        let mut k = 0;
        while (blk_size << k) < target {
            k += 1;
        }
        k
    }

    fn build_av1_frame_override_obu(
        frame_width: u32,
        frame_height: u32,
        monochrome: bool,
    ) -> Vec<u8> {
        let mut bw = BitWriter::new();
        bw.write_bit(false); // show_existing_frame = 0
        bw.write_bits(0, 2); // frame_type = KEY_FRAME
        bw.write_bit(true); // show_frame = 1 (error_resilient_mode implied 1)
        bw.write_bit(false); // disable_cdf_update = 0
        bw.write_bit(false); // allow_screen_content_tools = 0
        bw.write_bit(true); // frame_size_override_flag = 1
        bw.write_bits(frame_width - 1, 16);
        bw.write_bits(frame_height - 1, 16);
        bw.write_bit(false); // render_and_frame_size_different = 0
        bw.write_bit(false); // disable_frame_end_update_cdf = 0
        // tile_info() for 64x64 SBs
        let sb_cols = frame_width.div_ceil(64);
        let sb_rows = frame_height.div_ceil(64);
        let min_log2_tile_cols = tile_log2(64, sb_cols);
        let max_log2_tile_cols = tile_log2(1, sb_cols.min(64));
        let max_log2_tile_rows = tile_log2(1, sb_rows.min(64));
        let min_log2_tiles = min_log2_tile_cols.max(tile_log2(2304, sb_cols * sb_rows));
        bw.write_bit(true); // uniform_tile_spacing_flag = 1
        let tile_cols_log2 = min_log2_tile_cols;
        if tile_cols_log2 < max_log2_tile_cols {
            bw.write_bit(false); // increment_tile_cols_log2 = 0
        }
        let min_log2_tile_rows = min_log2_tiles.saturating_sub(tile_cols_log2);
        let tile_rows_log2 = min_log2_tile_rows;
        if tile_rows_log2 < max_log2_tile_rows {
            bw.write_bit(false); // increment_tile_rows_log2 = 0
        }
        let tile_count = (1_u32 << tile_cols_log2) * (1_u32 << tile_rows_log2);
        if tile_cols_log2 > 0 || tile_rows_log2 > 0 {
            bw.write_bits(0, (tile_cols_log2 + tile_rows_log2) as u8); // context_update_tile_id
            bw.write_bits(0, 2); // tile_size_bytes_minus_1 = 0 (1 byte per tile size)
        }
        // quantization_params(): lossless (base_q_idx = 0, deltas = 0)
        bw.write_bits(0, 8); // base_q_idx = 0
        bw.write_bit(false); // delta_q_y_dc = 0
        if !monochrome {
            bw.write_bit(false); // delta_q_u_dc = 0
            bw.write_bit(false); // delta_q_u_ac = 0
        }
        bw.write_bit(false); // using_qmatrix = 0
        bw.write_bit(false); // segmentation_enabled = 0
        // coded_lossless == true skips delta_q, delta_lf, loop_filter, cdef, lr, tx_mode
        bw.write_bit(false); // reduced_tx_set = 0
        bw.byte_align();
        let mut payload = bw.into_bytes();
        // Provide tile data for each tile so OBU_FRAME has a tile group.
        // Reusing a small valid lossless tile payload lets a same-size override
        // decode end-to-end and ensures an oversized override passes
        // parse_frame_hdr and reaches dav1d's frame_size_limit check.
        let tile_data = &include_bytes!("../../../tests/fixtures/orientation/avif-1.avif")[269..];
        for tile_idx in 0..tile_count {
            if tile_idx + 1 < tile_count {
                let len_minus_1 = u8::try_from(tile_data.len() - 1).unwrap();
                payload.push(len_minus_1);
            }
            payload.extend_from_slice(tile_data);
        }
        payload
    }

    /// Patch `d10-420-alpha-q60.avif` (67x45 color + 67x45 alpha) so item 2
    /// (alpha) points to a separate `ispe` box declaring `alpha_w x alpha_h`.
    fn craft_oversized_alpha_ispe(alpha_w: u32, alpha_h: u32) -> Vec<u8> {
        let base = include_bytes!("../../../tests/fixtures/avif-deep/d10-420-alpha-q60.avif");
        assert_eq!(&base[32..40], b"\x00\x00\x01\x86meta");
        assert_eq!(&base[227..235], b"\x00\x00\x00\xc3iprp");
        assert_eq!(&base[235..243], b"\x00\x00\x00\x9dipco");
        assert_eq!(&base[392..400], b"\x00\x00\x00\x1eipma");
        let mut extra_ispe = Vec::with_capacity(20);
        extra_ispe.extend_from_slice(&20_u32.to_be_bytes());
        extra_ispe.extend_from_slice(b"ispe");
        extra_ispe.extend_from_slice(&0_u32.to_be_bytes());
        extra_ispe.extend_from_slice(&alpha_w.to_be_bytes());
        extra_ispe.extend_from_slice(&alpha_h.to_be_bytes());

        let mut out = Vec::with_capacity(base.len() + 20);
        out.extend_from_slice(&base[..392]);
        out.extend_from_slice(&extra_ispe);
        out.extend_from_slice(&base[392..]);

        // Bump meta, iprp, ipco sizes by +20.
        for offset in [32_usize, 227, 235] {
            let old = u32::from_be_bytes(out[offset..offset + 4].try_into().unwrap());
            out[offset..offset + 4].copy_from_slice(&(old + 20).to_be_bytes());
        }
        // Bump both iloc extent offsets (item 1 at 113..117, item 2 at 127..131).
        for (offset, expected) in [(113_usize, 0x2bb_u32), (127_usize, 0x1ae_u32)] {
            let old = u32::from_be_bytes(out[offset..offset + 4].try_into().unwrap());
            assert_eq!(old, expected);
            out[offset..offset + 4].copy_from_slice(&(old + 20).to_be_bytes());
        }
        // In ipma (now at 412), change item 2's first property index from 1 to 8.
        let ipma_item2_prop0 = 412 + 8 + 18;
        assert_eq!(out[ipma_item2_prop0], 1);
        out[ipma_item2_prop0] = 8;
        out
    }

    /// Replace item 2 (alpha) AV1 payload in `d10-420-alpha-q60.avif` while
    /// keeping both color and alpha `ispe` at 67x45.
    fn craft_alpha_av1_payload(alpha_obus: &[u8]) -> Vec<u8> {
        let base = include_bytes!("../../../tests/fixtures/avif-deep/d10-420-alpha-q60.avif");
        let color_offset = 0x2bb_usize;
        let color_len = 0x204_usize;
        let alpha_offset = 0x1ae_usize;
        assert_eq!(alpha_offset, 430);
        assert_eq!(&base[422..430], b"\x00\x00\x03\x19mdat");

        let mut out = Vec::new();
        out.extend_from_slice(&base[..430]);
        out.extend_from_slice(alpha_obus);
        let new_color_offset = out.len() as u32;
        out.extend_from_slice(&base[color_offset..color_offset + color_len]);

        // Update mdat size.
        let mdat_size = (out.len() - 422) as u32;
        out[422..426].copy_from_slice(&mdat_size.to_be_bytes());
        // Update iloc: item 1 offset (at 113..117), item 2 length (at 131..135).
        assert_eq!(u32::from_be_bytes(out[113..117].try_into().unwrap()), 0x2bb);
        assert_eq!(u32::from_be_bytes(out[131..135].try_into().unwrap()), 0x10d);
        out[113..117].copy_from_slice(&new_color_offset.to_be_bytes());
        out[131..135].copy_from_slice(&(alpha_obus.len() as u32).to_be_bytes());
        out
    }

    /// Replace the single color item's AV1 payload in `avif-1.avif` (24x16)
    /// while keeping its `ispe` at 24x16.
    fn craft_color_av1_payload(color_obus: &[u8]) -> Vec<u8> {
        let base = include_bytes!("../../../tests/fixtures/orientation/avif-1.avif");
        assert_eq!(&base[242..250], b"\x00\x00\x00\xc4mdat");
        let mut out = Vec::new();
        out.extend_from_slice(&base[..250]);
        out.extend_from_slice(color_obus);
        let mdat_size = (out.len() - 242) as u32;
        out[242..246].copy_from_slice(&mdat_size.to_be_bytes());
        // iloc item 1 length is at offset 103..107 (0x000000bc).
        assert_eq!(u32::from_be_bytes(out[103..107].try_into().unwrap()), 0xbc);
        out[103..107].copy_from_slice(&(color_obus.len() as u32).to_be_bytes());
        out
    }

    #[test]
    fn oversized_alpha_ispe_is_rejected_before_decode() {
        use super::{Codec, StrictReadError};

        for (alpha_w, alpha_h, limit) in [
            (256_u32, 256_u32, 10_000_u64),
            (65_535, 65_535, 100_000_000),
            (65_536, 65_536, 100_000_000),
        ] {
            let expected_pixels = u64::from(alpha_w) * u64::from(alpha_h);
            let oversized_alpha_ispe = craft_oversized_alpha_ispe(alpha_w, alpha_h);
            for codec in [Codec::Dav1d, Codec::Libaom] {
                assert_eq!(
                    Decoder::parse_with(&oversized_alpha_ispe, limit, codec).err(),
                    Some(ReadError::PixelLimit {
                        pixels: expected_pixels,
                        limit,
                    }),
                    "alpha ispe {alpha_w}x{alpha_h} must be rejected before decode ({codec:?})"
                );
                assert_eq!(
                    Decoder::parse_strict(&oversized_alpha_ispe, limit, codec).err(),
                    Some(StrictReadError::Read(ReadError::PixelLimit {
                        pixels: expected_pixels,
                        limit,
                    })),
                    "strict alpha ispe {alpha_w}x{alpha_h} must be rejected before decode ({codec:?})"
                );
            }
        }
    }

    #[test]
    fn oversized_alpha_sequence_header_is_rejected_before_decode() {
        use super::{Codec, StrictReadError};

        for (alpha_w, alpha_h, limit) in [
            (256_u32, 256_u32, 10_000_u64),
            (65_535, 65_535, 100_000_000),
            (65_536, 65_536, 100_000_000),
        ] {
            let expected_pixels = u64::from(alpha_w) * u64::from(alpha_h);
            let mut alpha_seq_obus = Vec::new();
            write_obu(&mut alpha_seq_obus, 2, &[]); // TD
            write_obu(
                &mut alpha_seq_obus,
                1,
                &build_av1_seq_hdr_obu(alpha_w, alpha_h, true, true, true),
            );
            let oversized_alpha_seq = craft_alpha_av1_payload(&alpha_seq_obus);
            for codec in [Codec::Dav1d, Codec::Libaom] {
                assert_eq!(
                    Decoder::parse_with(&oversized_alpha_seq, limit, codec).err(),
                    Some(ReadError::PixelLimit {
                        pixels: expected_pixels,
                        limit,
                    }),
                    "alpha seq header {alpha_w}x{alpha_h} must be rejected before decode ({codec:?})"
                );
                assert_eq!(
                    Decoder::parse_strict(&oversized_alpha_seq, limit, codec).err(),
                    Some(StrictReadError::Read(ReadError::PixelLimit {
                        pixels: expected_pixels,
                        limit,
                    })),
                    "strict alpha seq header {alpha_w}x{alpha_h} must be rejected before decode ({codec:?})"
                );
            }
        }
    }

    #[test]
    fn color_frame_size_override_is_bounded_during_decode() {
        use super::Codec;

        // Sanity check: overriding to the sequence size (24x16) decodes cleanly
        // on both decoders, proving the constructed AV1 OBU sequence is valid.
        let mut valid_override_obus = Vec::new();
        write_obu(&mut valid_override_obus, 2, &[]);
        write_obu(
            &mut valid_override_obus,
            1,
            &build_av1_seq_hdr_obu(24, 16, false, false, false),
        );
        write_obu(
            &mut valid_override_obus,
            6,
            &build_av1_frame_override_obu(24, 16, false),
        );
        let valid_override = craft_color_av1_payload(&valid_override_obus);
        for codec in [Codec::Dav1d, Codec::Libaom] {
            let (mut decoder, _) = Decoder::parse_strict(&valid_override, 10_000, codec).unwrap();
            let frame = decoder.decode_yuv().unwrap();
            assert_eq!((frame.width, frame.height), (24, 16), "{codec:?}");
        }

        // Oversized key-frame overrides (both above a tight limit and 65535x65535
        // under the default 100 MP limit) must fail promptly without allocation.
        for (override_w, override_h, limit) in [
            (256_u32, 256_u32, 10_000_u64),
            (65_535, 65_535, 100_000_000),
            (65_536, 65_536, 100_000_000),
        ] {
            let mut override_obus = Vec::new();
            write_obu(&mut override_obus, 2, &[]); // TD
            write_obu(
                &mut override_obus,
                1,
                &build_av1_seq_hdr_obu(24, 16, false, false, false),
            );
            write_obu(
                &mut override_obus,
                6,
                &build_av1_frame_override_obu(override_w, override_h, false),
            );
            let color_override = craft_color_av1_payload(&override_obus);
            for codec in [Codec::Dav1d, Codec::Libaom] {
                let (mut decoder, info) =
                    Decoder::parse_strict(&color_override, limit, codec).unwrap();
                assert_eq!((info.width, info.height), (24, 16));
                // SAFETY: `decoder` exclusively holds its live parsed libavif decoder.
                let (img_size_limit, img_dim_limit) = unsafe {
                    let raw = decoder.raw.as_ref();
                    (raw.imageSizeLimit, raw.imageDimensionLimit)
                };
                assert!(
                    u64::from(img_size_limit) <= limit && img_size_limit > 0,
                    "imageSizeLimit not lowered ({img_size_limit}) for {codec:?}"
                );
                assert!(
                    u64::from(img_dim_limit) <= limit && img_dim_limit > 0,
                    "imageDimensionLimit not lowered ({img_dim_limit}) for {codec:?}"
                );
                assert_eq!(
                    decoder.decode_yuv().unwrap_err(),
                    ReadError::InvalidInput,
                    "YUV decode {override_w}x{override_h} must fail closed ({codec:?})"
                );

                // RGB decode path must enforce the exact same bound.
                let (mut decoder, info) =
                    Decoder::parse_with(&color_override, limit, codec).unwrap();
                let mut rgb = vec![0_u8; info.width as usize * info.height as usize * 3];
                assert_eq!(
                    decoder
                        .decode_u8(&mut rgb, info.width, info.height, false)
                        .unwrap_err(),
                    ReadError::InvalidInput,
                    "RGB decode {override_w}x{override_h} must fail closed ({codec:?})"
                );
            }
        }
    }

    #[test]
    fn alpha_frame_size_override_is_bounded_during_decode() {
        use super::Codec;

        for (override_w, override_h, limit) in [
            (256_u32, 256_u32, 10_000_u64),
            (65_535, 65_535, 100_000_000),
            (65_536, 65_536, 100_000_000),
        ] {
            let mut override_obus = Vec::new();
            write_obu(&mut override_obus, 2, &[]); // TD
            write_obu(
                &mut override_obus,
                1,
                &build_av1_seq_hdr_obu(67, 45, false, true, true),
            );
            write_obu(
                &mut override_obus,
                6,
                &build_av1_frame_override_obu(override_w, override_h, true),
            );
            let alpha_override = craft_alpha_av1_payload(&override_obus);
            for codec in [Codec::Dav1d, Codec::Libaom] {
                let (mut decoder, info) =
                    Decoder::parse_strict(&alpha_override, limit, codec).unwrap();
                assert_eq!((info.width, info.height), (67, 45));
                assert!(info.alpha);
                // SAFETY: `decoder` exclusively holds its live parsed libavif decoder.
                let (img_size_limit, img_dim_limit) = unsafe {
                    let raw = decoder.raw.as_ref();
                    (raw.imageSizeLimit, raw.imageDimensionLimit)
                };
                assert!(
                    u64::from(img_size_limit) <= limit && img_size_limit > 0,
                    "imageSizeLimit not lowered ({img_size_limit}) for {codec:?}"
                );
                assert!(
                    u64::from(img_dim_limit) <= limit && img_dim_limit > 0,
                    "imageDimensionLimit not lowered ({img_dim_limit}) for {codec:?}"
                );
                assert_eq!(
                    decoder.decode_yuv().unwrap_err(),
                    ReadError::InvalidInput,
                    "alpha override YUV decode {override_w}x{override_h} must fail closed ({codec:?})"
                );
            }
        }
    }

    /// Preserves #375: a wide/tall image exceeding libavif's 32768 default
    /// dimension cap (for example 40000x1 = 40,000 pixels) still parses when
    /// within `max_pixels` and reports `ReadError::PixelLimit` (not
    /// `InvalidInput`) when `max_pixels` is lower.
    #[test]
    fn wide_image_above_32768_preserves_pixel_limit_semantics() {
        use super::{Codec, StrictReadError};

        let mut wide_obus = Vec::new();
        write_obu(&mut wide_obus, 2, &[]);
        write_obu(
            &mut wide_obus,
            1,
            &build_av1_seq_hdr_obu(40_000, 1, true, false, false),
        );
        let mut wide = craft_color_av1_payload(&wide_obus);
        // Patch `avif-1.avif` ispe (at 184..204: width at 196..200, height at 200..204).
        assert_eq!(u32::from_be_bytes(wide[196..200].try_into().unwrap()), 24);
        assert_eq!(u32::from_be_bytes(wide[200..204].try_into().unwrap()), 16);
        wide[196..200].copy_from_slice(&40_000_u32.to_be_bytes());
        wide[200..204].copy_from_slice(&1_u32.to_be_bytes());

        for codec in [Codec::Dav1d, Codec::Libaom] {
            let (decoder, info) = Decoder::parse_strict(&wide, 100_000_000, codec).unwrap();
            assert_eq!((info.width, info.height), (40_000, 1));
            // SAFETY: `decoder` exclusively holds its live parsed libavif decoder.
            let (size_limit, dim_limit) = unsafe {
                let raw = decoder.raw.as_ref();
                (raw.imageSizeLimit, raw.imageDimensionLimit)
            };
            assert_eq!(size_limit, 40_000);
            assert_eq!(dim_limit, 40_000);

            assert_eq!(
                Decoder::parse_strict(&wide, 39_999, codec).err(),
                Some(StrictReadError::Read(ReadError::PixelLimit {
                    pixels: 40_000,
                    limit: 39_999,
                }))
            );
        }
    }

    #[test]
    fn decode_and_reformat_resource_failures_are_classified_without_false_positives() {
        use super::{Codec, Samples};
        use avif::{avif as api, codec_aom, codec_dav1d, read, reformat};

        let bytes = include_bytes!(
            "../../../codecs/libavif-rs/upstream/libavif/tests/data/paris_icc_exif_xmp.avif"
        );
        let alpha_bytes = include_bytes!("../../../tests/fixtures/parity/premultiplied-alpha.avif");

        let set_diag = |decoder: *mut read::avifDecoder, msg: &[u8]| {
            // SAFETY: `decoder` is live and `diag.error` is a 256-byte inline buffer.
            unsafe {
                let buf = &mut (*decoder).diag.error;
                buf.fill(0);
                for (dst, &src) in buf.iter_mut().zip(msg) {
                    *dst = src as core::ffi::c_char;
                }
            }
        };

        // 1. Simulated `dav1d_open` failure (color tile): `dav1dContext` stays null
        //    and libavif records `"tile->codec->getNextImage() failed"`.
        {
            let (decoder, _) = Decoder::parse_with(bytes, 100_000_000, Codec::Dav1d).unwrap();
            // SAFETY: Attach a freshly created dav1d codec with null `dav1dContext`
            // to tile 0, matching the exact post-failure state of `dav1d_open`.
            unsafe {
                let raw = decoder.raw.as_ptr();
                let data = (*raw).data;
                let tile = (*data).tiles.tile;
                assert!((*tile).codec.is_null());
                let codec = codec_dav1d::avifCodecCreateDav1d().cast::<read::avifCodec>();
                assert!(!codec.is_null());
                (*tile).codec = codec;
                set_diag(raw, b"tile->codec->getNextImage() failed");

                (*codec).maxThreads = 1;
                assert_eq!(
                    read::avif_decoder_classify_decode_failure(
                        raw,
                        api::AVIF_RESULT_DECODE_COLOR_FAILED,
                    ),
                    read::AvifDecodeFailureKind::Allocation
                );

                (*codec).maxThreads = 4;
                assert_eq!(
                    read::avif_decoder_classify_decode_failure(
                        raw,
                        api::AVIF_RESULT_DECODE_COLOR_FAILED,
                    ),
                    read::AvifDecodeFailureKind::ThreadSpawn
                );
            }
            // Drop destroys `decoder`, which frees `tile.codec` via `avifCodecDestroy`.
            drop(decoder);
        }

        // 2. Simulated `dav1d_open` failure on an alpha tile.
        {
            let (decoder, _) = Decoder::parse_with(alpha_bytes, 100_000_000, Codec::Dav1d).unwrap();
            // SAFETY: Attach a freshly created dav1d codec to the first alpha tile.
            unsafe {
                let raw = decoder.raw.as_ptr();
                let data = (*raw).data;
                let alpha_idx = (*data).tileInfos[read::AVIF_ITEM_ALPHA as usize].firstTileIndex;
                let tile = (*data).tiles.tile.add(alpha_idx as usize);
                assert!((*tile).codec.is_null());
                let codec = codec_dav1d::avifCodecCreateDav1d().cast::<read::avifCodec>();
                assert!(!codec.is_null());
                (*tile).codec = codec;
                set_diag(raw, b"tile->codec->getNextImage() failed");

                (*codec).maxThreads = 4;
                assert_eq!(
                    read::avif_decoder_classify_decode_failure(
                        raw,
                        api::AVIF_RESULT_DECODE_ALPHA_FAILED,
                    ),
                    read::AvifDecodeFailureKind::ThreadSpawn
                );
                (*codec).maxThreads = 1;
                assert_eq!(
                    read::avif_decoder_classify_decode_failure(
                        raw,
                        api::AVIF_RESULT_DECODE_ALPHA_FAILED,
                    ),
                    read::AvifDecodeFailureKind::Allocation
                );
            }
            drop(decoder);
        }

        // 3. Corrupt AV1 payload decoded by dav1d (after `dav1d_open` succeeds)
        //    must still report `ReadError::InvalidInput`, never a resource error.
        {
            let mut corrupt_obus = Vec::new();
            write_obu(&mut corrupt_obus, 2, &[]);
            write_obu(
                &mut corrupt_obus,
                1,
                &build_av1_seq_hdr_obu(24, 16, true, false, false),
            );
            // Frame OBU with truncated/garbage payload.
            write_obu(&mut corrupt_obus, 6, &[0xff, 0xff, 0xff]);
            let corrupt = craft_color_av1_payload(&corrupt_obus);
            for threads in [1_u32, 4] {
                let (mut decoder, _) =
                    Decoder::parse_with(&corrupt, 100_000_000, Codec::Dav1d).unwrap();
                decoder.set_threads(threads);
                assert_eq!(
                    decoder.decode_yuv().unwrap_err(),
                    ReadError::InvalidInput,
                    "corrupt bitstream with threads={threads} must stay InvalidInput"
                );
            }
        }

        // 4. libaom `AOM_CODEC_MEM_ERROR` (via both `decoder.err` and diagnostic)
        //    and libavif scaler OOM diagnostics classify as `Allocation`.
        {
            let (decoder, _) = Decoder::parse_with(bytes, 100_000_000, Codec::Libaom).unwrap();
            // SAFETY: Attach a freshly created AOM codec to tile 0 and inspect
            // both `diag` and `aom_internal.decoder.err`.
            unsafe {
                let raw = decoder.raw.as_ptr();
                let data = (*raw).data;
                let tile = (*data).tiles.tile;
                let codec = codec_aom::avifCodecCreateAOM().cast::<read::avifCodec>();
                assert!(!codec.is_null());
                (*tile).codec = codec;

                set_diag(
                    raw,
                    b"aom_codec_dec_init() failed: Memory allocation error: no error detail",
                );
                assert_eq!(
                    read::avif_decoder_classify_decode_failure(
                        raw,
                        api::AVIF_RESULT_DECODE_COLOR_FAILED,
                    ),
                    read::AvifDecodeFailureKind::Allocation
                );

                // Even with generic diagnostic text, `decoder.err == AOM_CODEC_MEM_ERROR`
                // classifies as `Allocation`.
                set_diag(raw, b"tile->codec->getNextImage() failed");
                let aom_internal = (*codec).internal.cast::<codec_aom::avifCodecInternal>();
                (*aom_internal).decoder.err = codec_aom::AOM_CODEC_MEM_ERROR;
                assert_eq!(
                    read::avif_decoder_classify_decode_failure(
                        raw,
                        api::AVIF_RESULT_DECODE_COLOR_FAILED,
                    ),
                    read::AvifDecodeFailureKind::Allocation
                );

                // Scaler OOM diagnostics also classify as `Allocation`.
                (*aom_internal).decoder.err = 0;
                for msg in [
                    b"Allocation of YUV planes failed: Out of memory".as_slice(),
                    b"Allocation of alpha plane failed: Out of memory".as_slice(),
                    b"ScalePlane() failed (1)".as_slice(),
                    b"ScalePlane_12() failed (1)".as_slice(),
                ] {
                    set_diag(raw, msg);
                    assert_eq!(
                        read::avif_decoder_classify_decode_failure(
                            raw,
                            api::AVIF_RESULT_DECODE_COLOR_FAILED,
                        ),
                        read::AvifDecodeFailureKind::Allocation
                    );
                }

                // Direct `AVIF_RESULT_OUT_OF_MEMORY` classifies as `Allocation`.
                assert_eq!(
                    read::avif_decoder_classify_decode_failure(raw, api::AVIF_RESULT_OUT_OF_MEMORY),
                    read::AvifDecodeFailureKind::Allocation
                );
            }
            drop(decoder);
        }

        // 5. `avifImageYUVToRGB` error classification: OOM -> `Allocation`,
        //    multithreaded `REFORMAT_FAILED` on a valid image -> `ThreadSpawn`,
        //    single-threaded or unsupported matrix -> `Unsupported`.
        {
            let (mut decoder, info) =
                Decoder::parse_with(bytes, 100_000_000, Codec::Dav1d).unwrap();
            let image = decoder.next_image().unwrap();
            // SAFETY: `image` is a live decoded `avifImage` owned by `decoder`.
            unsafe {
                let mut rgb: reformat::avifRGBImage = std::mem::zeroed();
                api::avifRGBImageSetDefaults((&raw mut rgb).cast(), image.cast());
                rgb.depth = 8;
                rgb.format = Samples::Rgb.format();
                rgb.chromaUpsampling = api::AVIF_CHROMA_UPSAMPLING_NEAREST;
                assert!(info.height >= 16);

                rgb.maxThreads = 4;
                assert_eq!(
                    Decoder::classify_reformat_error(
                        image.cast(),
                        &rgb,
                        api::AVIF_RESULT_OUT_OF_MEMORY,
                    ),
                    ReadError::Allocation
                );
                assert_eq!(
                    Decoder::classify_reformat_error(
                        image.cast(),
                        &rgb,
                        api::AVIF_RESULT_REFORMAT_FAILED,
                    ),
                    ReadError::ThreadSpawn
                );

                rgb.maxThreads = 1;
                assert_eq!(
                    Decoder::classify_reformat_error(
                        image.cast(),
                        &rgb,
                        api::AVIF_RESULT_REFORMAT_FAILED,
                    ),
                    ReadError::Unsupported
                );

                // Unsupported constant-luminance BT.2020 matrix stays `Unsupported`
                // even when `maxThreads > 1`.
                let mut bad_image = *image.cast::<reformat::avifImage>();
                bad_image.matrixCoefficients = reformat::AVIF_MATRIX_COEFFICIENTS_BT2020_CL as u16;
                rgb.maxThreads = 4;
                assert_eq!(
                    Decoder::classify_reformat_error(
                        &raw const bad_image,
                        &rgb,
                        api::AVIF_RESULT_REFORMAT_FAILED,
                    ),
                    ReadError::Unsupported
                );
            }
        }
    }

    #[test]
    fn decoder_exposes_xmp_immediately_after_parse() {
        use super::Codec;
        const DATA: &str = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../codecs/libavif-rs/upstream/libavif/tests/data/"
        );

        let with_xmp = std::fs::read(format!("{DATA}paris_icc_exif_xmp.avif")).unwrap();
        let (decoder, info) = Decoder::parse_strict(&with_xmp, 100_000_000, Codec::Dav1d).unwrap();
        assert!(info.container.findings.xmp);
        let xmp = decoder
            .xmp()
            .expect("XMP bytes available right after parse_strict");
        let text = std::str::from_utf8(xmp).expect("UTF-8 XMP packet");
        assert!(
            text.contains("xmpmeta"),
            "expected XMP packet, got {} bytes",
            xmp.len()
        );

        let without_xmp = std::fs::read(format!("{DATA}sofa_grid1x5_420.avif")).unwrap();
        let (decoder, info) =
            Decoder::parse_strict(&without_xmp, 100_000_000, Codec::Dav1d).unwrap();
        assert!(!info.container.findings.xmp);
        assert_eq!(decoder.xmp(), None);
    }
}
