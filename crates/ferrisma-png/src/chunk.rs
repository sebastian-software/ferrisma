//! PNG (ISO/IEC 15948:2025) chunk parser and single-pass metadata inspector.

use core::ops::Range;

use crate::decode::inflate_bounded;
use crate::error::Error;

/// The 8-byte PNG datastream signature (ISO/IEC 15948 §5.2).
pub const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// PNG 31-bit unsigned integer upper bound (`2^31 - 1`, ISO/IEC 15948 §7.1).
pub const MAX_PNG_U32: u32 = 0x7FFF_FFFF;

/// PNG color types (ISO/IEC 15948 Table 11.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ColorType {
    Grayscale = 0,
    Truecolor = 2,
    Indexed = 3,
    GrayscaleAlpha = 4,
    TruecolorAlpha = 6,
}

impl ColorType {
    /// Parse raw `IHDR` color type byte.
    ///
    /// # Errors
    /// Returns [`Error::Malformed`] if `byte` is not a valid PNG color type.
    pub fn from_byte(byte: u8) -> Result<Self, Error> {
        match byte {
            0 => Ok(Self::Grayscale),
            2 => Ok(Self::Truecolor),
            3 => Ok(Self::Indexed),
            4 => Ok(Self::GrayscaleAlpha),
            6 => Ok(Self::TruecolorAlpha),
            _ => Err(Error::Malformed("unknown PNG color type")),
        }
    }

    /// Number of samples per pixel in the raw PNG scanline before palette expansion.
    #[must_use]
    pub const fn raw_samples_per_pixel(self) -> usize {
        match self {
            Self::Grayscale | Self::Indexed => 1,
            Self::GrayscaleAlpha => 2,
            Self::Truecolor => 3,
            Self::TruecolorAlpha => 4,
        }
    }
}

/// PNG interlace methods (ISO/IEC 15948 §8.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum InterlaceMethod {
    None = 0,
    Adam7 = 1,
}

/// Parsed and validated `IHDR` image header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ihdr {
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub color_type: ColorType,
    pub interlace: InterlaceMethod,
}

impl Ihdr {
    /// Bits per pixel in the raw PNG scanline.
    #[must_use]
    pub const fn raw_bits_per_pixel(self) -> usize {
        self.color_type.raw_samples_per_pixel() * (self.bit_depth as usize)
    }

    /// Filter byte step `bpp` (`ceil(raw_bits_per_pixel / 8)`, ISO/IEC 15948 §9).
    #[must_use]
    pub const fn filter_bpp(self) -> usize {
        self.raw_bits_per_pixel().div_ceil(8)
    }

    /// Raw (unfiltered, excluding the 1-byte filter type) byte length of one
    /// scanline of `width` pixels.
    ///
    /// # Errors
    /// Returns [`Error::Malformed`] on arithmetic overflow.
    pub fn raw_row_bytes_for_width(self, width: u32) -> Result<usize, Error> {
        let width_usize =
            usize::try_from(width).map_err(|_| Error::Malformed("scanline width overflow"))?;
        let bits = width_usize
            .checked_mul(self.raw_bits_per_pixel())
            .ok_or(Error::Malformed("scanline bit count overflow"))?;
        Ok(bits.div_ceil(8))
    }
}

/// Transparency chunk (`tRNS`, ISO/IEC 15948 §11.3.2.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trns<'a> {
    /// Single transparent gray level at the image's raw bit depth.
    Gray(u16),
    /// Single transparent RGB triplet at the image's raw bit depth.
    Rgb([u16; 3]),
    /// Per-palette-entry alpha values (`1..=palette_entries`).
    Palette(&'a [u8]),
}

/// XMP packet discovered in an `iTXt` chunk with keyword `XML:com.adobe.xmp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PngXmp<'a> {
    /// Uncompressed UTF-8 XMP payload slice borrowed from the input PNG.
    Uncompressed(&'a [u8]),
    /// Zlib-compressed XMP payload slice; decompressed on demand only.
    Compressed(&'a [u8]),
}

/// PNG Third Edition Content Light Level Information (`cLLI`, units of `0.0001` cd/m²).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PngClli {
    pub max_cll_0001: u32,
    pub max_fall_0001: u32,
}

/// PNG Third Edition Mastering Display Color Volume (`mDCV`, raw 24-byte payload).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PngMdcv(pub [u8; 24]);

/// Complete container and metadata summary parsed in one walk from `IHDR` to
/// `IEND`, without touching `IDAT` compressed pixel bytes.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools)]
pub struct PngMetadata<'a> {
    pub ihdr: Ihdr,
    /// Raw RGB triplets from `PLTE` (`len % 3 == 0`, `3..=768`), if present.
    pub palette: Option<&'a [u8]>,
    /// Transparency chunk (`tRNS`), if present.
    pub trns: Option<Trns<'a>>,
    /// PNG 3rd Edition `cICP` `[primaries, transfer, matrix, full_range]`.
    pub cicp: Option<[u8; 4]>,
    /// Decompressed `iCCP` profile bytes (populated when `cicp.is_none()`).
    pub iccp: Option<Vec<u8>>,
    /// True whenever an `iCCP` chunk appeared in the file (even if superseded by `cICP`).
    pub has_iccp: bool,
    /// `sRGB` chunk rendering intent (`0..=3`), if present.
    pub srgb: Option<u8>,
    /// True if a `gAMA` chunk appeared.
    pub has_gama: bool,
    /// True if a `cHRM` chunk appeared.
    pub has_chrm: bool,
    /// PNG 3rd Edition `cLLI` chunk, if present.
    pub clli: Option<PngClli>,
    /// PNG 3rd Edition `mDCV` chunk, if present.
    pub mdcv: Option<PngMdcv>,
    /// Raw TIFF payload from the first `eXIf` chunk (pre- or post-`IDAT`).
    pub exif: Option<&'a [u8]>,
    /// First XMP `iTXt` chunk payload (pre- or post-`IDAT`).
    pub xmp: Option<PngXmp<'a>>,
    pub has_exif: bool,
    pub has_xmp: bool,
    /// True when an empty `XML:com.adobe.xmp` `iTXt` chunk appeared (keeps
    /// `DropAll` reporting `Discarded::OtherMetadata` while preserving opt-in
    /// error / extra-packet tracking).
    pub has_empty_xmp: bool,
    /// True when more than one `eXIf` chunk appeared.
    pub has_extra_exif: bool,
    /// True when more than one `XML:com.adobe.xmp` `iTXt` chunk (populated or empty) appeared.
    pub has_extra_xmp: bool,
    /// True for non-XMP `tEXt`/`iTXt`/`zTXt`, `pHYs`, `bKGD`, `tIME`, `sBIT`, `hIST`, `sPLT`.
    pub has_other_metadata: bool,
    /// True for any unknown ancillary chunk (first byte lowercase).
    pub has_unknown_ancillary: bool,
    /// Byte ranges (chunk-start..chunk-end-before-CRC, i.e., `[type_start..payload_end]`,
    /// where `type_start = payload_start - 4` and CRC sits at `payload_end..payload_end + 4`)
    /// of every contiguous `IDAT` chunk.
    pub(crate) idat_chunks: Vec<Range<usize>>,
}

impl PngMetadata<'_> {
    /// True when the decoded output will carry an alpha channel.
    #[must_use]
    pub fn has_alpha(&self) -> bool {
        matches!(
            self.ihdr.color_type,
            ColorType::GrayscaleAlpha | ColorType::TruecolorAlpha
        ) || self.trns.is_some()
    }
}

/// Compute ISO 3309 CRC-32 over chunk type (4 bytes) + chunk payload.
#[inline]
#[must_use]
pub fn chunk_crc(chunk_type_and_data: &[u8]) -> u32 {
    crc32fast::hash(chunk_type_and_data)
}

fn verify_chunk_crc(bytes: &[u8], type_start: usize, payload_end: usize) -> Result<(), Error> {
    let expected = u32::from_be_bytes([
        bytes[payload_end],
        bytes[payload_end + 1],
        bytes[payload_end + 2],
        bytes[payload_end + 3],
    ]);
    let actual = chunk_crc(&bytes[type_start..payload_end]);
    if actual != expected {
        return Err(Error::Malformed("PNG chunk CRC mismatch"));
    }
    Ok(())
}

fn parse_ihdr(payload: &[u8]) -> Result<Ihdr, Error> {
    if payload.len() != 13 {
        return Err(Error::Malformed("IHDR chunk length must be 13"));
    }
    let width = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
    let height = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
    if width == 0 || height == 0 || width > MAX_PNG_U32 || height > MAX_PNG_U32 {
        return Err(Error::Malformed("invalid PNG dimensions in IHDR"));
    }
    let bit_depth = payload[8];
    let color_type = ColorType::from_byte(payload[9])?;
    let valid_depth = match color_type {
        ColorType::Grayscale => matches!(bit_depth, 1 | 2 | 4 | 8 | 16),
        ColorType::Indexed => matches!(bit_depth, 1 | 2 | 4 | 8),
        ColorType::Truecolor | ColorType::GrayscaleAlpha | ColorType::TruecolorAlpha => {
            matches!(bit_depth, 8 | 16)
        }
    };
    if !valid_depth {
        return Err(Error::Malformed("invalid bit depth for PNG color type"));
    }
    if payload[10] != 0 {
        return Err(Error::Malformed("unsupported PNG compression method"));
    }
    if payload[11] != 0 {
        return Err(Error::Malformed("unsupported PNG filter method"));
    }
    let interlace = match payload[12] {
        0 => InterlaceMethod::None,
        1 => InterlaceMethod::Adam7,
        _ => return Err(Error::Malformed("unsupported PNG interlace method")),
    };
    Ok(Ihdr {
        width,
        height,
        bit_depth,
        color_type,
        interlace,
    })
}

fn parse_iccp_compressed(payload: &[u8]) -> Result<&[u8], Error> {
    // ISO/IEC 15948 §11.3.3.3: keyword (1..=79 bytes), NUL, compression method (0), zlib stream.
    let nul = payload
        .iter()
        .position(|&b| b == 0)
        .ok_or(Error::Malformed("iCCP missing profile name terminator"))?;
    if nul == 0 || nul > 79 {
        return Err(Error::Malformed("iCCP profile name length out of range"));
    }
    if payload.len() < nul + 2 {
        return Err(Error::Malformed("truncated iCCP chunk"));
    }
    if payload[nul + 1] != 0 {
        return Err(Error::Malformed("unsupported iCCP compression method"));
    }
    Ok(&payload[nul + 2..])
}

enum ItxtClassification<'a> {
    Other,
    XmpEmpty,
    Xmp(PngXmp<'a>),
}

/// Parse an `iTXt` chunk, distinguishing non-XMP text, empty XMP, and populated XMP.
fn parse_itxt_xmp(payload: &[u8]) -> Result<ItxtClassification<'_>, Error> {
    let nul1 = payload
        .iter()
        .position(|&b| b == 0)
        .ok_or(Error::Malformed("iTXt missing keyword terminator"))?;
    let keyword = &payload[..nul1];
    let rest = payload
        .get(nul1 + 1..)
        .ok_or(Error::Malformed("truncated iTXt chunk"))?;
    if rest.len() < 2 {
        return Err(Error::Malformed("truncated iTXt header"));
    }
    let comp_flag = rest[0];
    let comp_method = rest[1];
    if comp_flag > 1 || (comp_flag == 1 && comp_method != 0) {
        return Err(Error::Malformed("invalid iTXt compression fields"));
    }
    let after_flags = &rest[2..];
    let nul2 = after_flags
        .iter()
        .position(|&b| b == 0)
        .ok_or(Error::Malformed("iTXt missing language tag terminator"))?;
    let after_lang = &after_flags[nul2 + 1..];
    let nul3 = after_lang
        .iter()
        .position(|&b| b == 0)
        .ok_or(Error::Malformed(
            "iTXt missing translated keyword terminator",
        ))?;
    let text = &after_lang[nul3 + 1..];
    if keyword != b"XML:com.adobe.xmp" {
        return Ok(ItxtClassification::Other);
    }
    if text.is_empty() {
        return Ok(ItxtClassification::XmpEmpty);
    }
    Ok(ItxtClassification::Xmp(if comp_flag == 0 {
        PngXmp::Uncompressed(text)
    } else {
        PngXmp::Compressed(text)
    }))
}

/// Walk the PNG chunk stream from signature through `IEND`, validating chunk
/// framing, ordering, non-`IDAT` CRCs, pixel limits, APNG refusal, and `iCCP`
/// size cap without decompressing pixel data.
///
/// `IDAT` chunk CRCs are verified as each `IDAT` chunk is consumed during
/// pixel decoding so `inspect` remains O(number of chunks).
///
/// # Errors
/// Returns [`Error`] for malformed framing, CRC errors on non-`IDAT` chunks,
/// APNG (`acTL`), unknown critical chunks, pixel limit violations, or oversized
/// `iCCP` profiles.
#[allow(clippy::too_many_lines)]
pub fn parse_metadata(
    bytes: &[u8],
    max_pixels: u64,
    max_icc_bytes: usize,
) -> Result<PngMetadata<'_>, Error> {
    if bytes.len() < PNG_SIGNATURE.len() || bytes[..8] != PNG_SIGNATURE {
        return Err(Error::Malformed("invalid PNG signature"));
    }
    let mut pos = 8_usize;

    // First chunk must be IHDR.
    let (ihdr_type, ihdr_payload) = read_next_chunk_checked(bytes, &mut pos, true)?
        .ok_or(Error::Malformed("missing IHDR chunk"))?;
    if &ihdr_type != b"IHDR" {
        return Err(Error::Malformed("first PNG chunk must be IHDR"));
    }
    let ihdr = parse_ihdr(ihdr_payload)?;
    // Verify scanline byte count does not overflow before any work.
    let _ = ihdr.raw_row_bytes_for_width(ihdr.width)?;

    let mut palette: Option<&[u8]> = None;
    let mut trns: Option<Trns<'_>> = None;
    let mut cicp: Option<[u8; 4]> = None;
    let mut raw_iccp: Option<&[u8]> = None;
    let mut has_iccp = false;
    let mut srgb: Option<u8> = None;
    let mut has_gama = false;
    let mut has_chrm = false;
    let mut clli: Option<PngClli> = None;
    let mut mdcv: Option<PngMdcv> = None;
    let mut exif: Option<&[u8]> = None;
    let mut xmp: Option<PngXmp<'_>> = None;
    let mut has_exif = false;
    let mut has_xmp = false;
    let mut has_empty_xmp = false;
    let mut has_extra_exif = false;
    let mut has_extra_xmp = false;
    let mut has_other_metadata = false;
    let mut has_unknown_ancillary = false;
    let mut idat_chunks: Vec<Range<usize>> = Vec::new();
    let mut seen_idat = false;
    let mut finished_idat = false;
    let mut seen_iend = false;

    while pos < bytes.len() {
        let chunk_start = pos;
        let Some(header) = bytes.get(pos..pos + 8) else {
            return Err(Error::Malformed("truncated PNG chunk header"));
        };
        let len_u32 = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        if len_u32 > MAX_PNG_U32 {
            return Err(Error::Malformed("PNG chunk length exceeds 2^31 - 1"));
        }
        let len =
            usize::try_from(len_u32).map_err(|_| Error::Malformed("chunk length overflow"))?;
        let kind = [header[4], header[5], header[6], header[7]];
        if !kind.iter().all(u8::is_ascii_alphabetic) {
            return Err(Error::Malformed("invalid PNG chunk type bytes"));
        }
        let type_start = chunk_start + 4;
        let payload_start = chunk_start + 8;
        let payload_end = payload_start
            .checked_add(len)
            .ok_or(Error::Malformed("chunk payload overflow"))?;
        let chunk_end = payload_end
            .checked_add(4)
            .ok_or(Error::Malformed("chunk CRC overflow"))?;
        if chunk_end > bytes.len() {
            return Err(Error::Malformed("truncated PNG chunk payload or CRC"));
        }
        let payload = &bytes[payload_start..payload_end];
        pos = chunk_end;

        if &kind == b"IDAT" {
            if finished_idat {
                return Err(Error::Malformed("non-contiguous IDAT chunks"));
            }
            seen_idat = true;
            // Store `[type_start..payload_end]`; CRC sits at `payload_end..payload_end + 4`
            // and is verified when streaming IDAT during decode.
            idat_chunks.push(type_start..payload_end);
            continue;
        }

        if seen_idat {
            finished_idat = true;
        }

        // Verify CRC-32 immediately for every non-IDAT chunk.
        verify_chunk_crc(bytes, type_start, payload_end)?;

        match &kind {
            b"IHDR" => return Err(Error::Malformed("duplicate IHDR chunk")),
            b"IEND" => {
                if len != 0 {
                    return Err(Error::Malformed("IEND chunk must be empty"));
                }
                seen_iend = true;
                break;
            }
            b"acTL" => {
                // Refuse APNG before any pixel allocation (ADR-0042, ADR-0043).
                return Err(Error::Animation);
            }
            b"PLTE" => {
                if seen_idat {
                    return Err(Error::Malformed("PLTE chunk after IDAT"));
                }
                if palette.is_some() {
                    return Err(Error::Malformed("duplicate PLTE chunk"));
                }
                if matches!(
                    ihdr.color_type,
                    ColorType::Grayscale | ColorType::GrayscaleAlpha
                ) {
                    return Err(Error::Malformed("PLTE chunk forbidden for grayscale PNG"));
                }
                if payload.is_empty() || !payload.len().is_multiple_of(3) || payload.len() > 256 * 3
                {
                    return Err(Error::Malformed("invalid PLTE chunk length"));
                }
                if ihdr.color_type == ColorType::Indexed {
                    let max_entries = 1_usize << ihdr.bit_depth;
                    if payload.len() / 3 > max_entries {
                        return Err(Error::Malformed("PLTE exceeds bit depth palette size"));
                    }
                }
                palette = Some(payload);
            }
            b"tRNS" => {
                if seen_idat {
                    return Err(Error::Malformed("tRNS chunk after IDAT"));
                }
                if trns.is_some() {
                    return Err(Error::Malformed("duplicate tRNS chunk"));
                }
                // Below 16 bits only the low bits of a sample value count, and the
                // others must be masked (ISO/IEC 15948 §11.3.2.1).
                let sample = |at: usize| {
                    u16::from_be_bytes([payload[at], payload[at + 1]])
                        & (u16::MAX >> (16 - ihdr.bit_depth))
                };
                trns = Some(match ihdr.color_type {
                    ColorType::Grayscale => {
                        if payload.len() != 2 {
                            return Err(Error::Malformed("grayscale tRNS must be 2 bytes"));
                        }
                        Trns::Gray(sample(0))
                    }
                    ColorType::Truecolor => {
                        if payload.len() != 6 {
                            return Err(Error::Malformed("truecolor tRNS must be 6 bytes"));
                        }
                        Trns::Rgb([sample(0), sample(2), sample(4)])
                    }
                    ColorType::Indexed => {
                        let Some(plte) = palette else {
                            return Err(Error::Malformed("tRNS chunk before PLTE"));
                        };
                        if payload.is_empty() || payload.len() > plte.len() / 3 {
                            return Err(Error::Malformed("indexed tRNS length invalid"));
                        }
                        Trns::Palette(payload)
                    }
                    ColorType::GrayscaleAlpha | ColorType::TruecolorAlpha => {
                        return Err(Error::Malformed("tRNS forbidden with alpha color type"));
                    }
                });
            }
            b"cICP" => {
                if seen_idat {
                    return Err(Error::Malformed("cICP chunk after IDAT"));
                }
                if cicp.is_some() {
                    return Err(Error::Malformed("duplicate cICP chunk"));
                }
                if payload.len() != 4 {
                    return Err(Error::Malformed("cICP chunk must be 4 bytes"));
                }
                cicp = Some([payload[0], payload[1], payload[2], payload[3]]);
            }
            b"iCCP" => {
                if seen_idat {
                    return Err(Error::Malformed("iCCP chunk after IDAT"));
                }
                if has_iccp {
                    return Err(Error::Malformed("duplicate iCCP chunk"));
                }
                let compressed = parse_iccp_compressed(payload)?;
                has_iccp = true;
                raw_iccp = Some(compressed);
            }
            b"sRGB" => {
                if seen_idat {
                    return Err(Error::Malformed("sRGB chunk after IDAT"));
                }
                if srgb.is_some() {
                    return Err(Error::Malformed("duplicate sRGB chunk"));
                }
                if payload.len() != 1 || payload[0] > 3 {
                    return Err(Error::Malformed("invalid sRGB chunk"));
                }
                srgb = Some(payload[0]);
            }
            b"gAMA" => {
                if seen_idat {
                    return Err(Error::Malformed("gAMA chunk after IDAT"));
                }
                if payload.len() != 4
                    || u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) == 0
                {
                    return Err(Error::Malformed("invalid gAMA chunk"));
                }
                has_gama = true;
            }
            b"cHRM" => {
                if seen_idat {
                    return Err(Error::Malformed("cHRM chunk after IDAT"));
                }
                if payload.len() != 32 {
                    return Err(Error::Malformed("invalid cHRM chunk length"));
                }
                has_chrm = true;
            }
            b"cLLI" => {
                if seen_idat {
                    return Err(Error::Malformed("cLLI chunk after IDAT"));
                }
                if payload.len() != 8 {
                    return Err(Error::Malformed("invalid cLLI chunk length"));
                }
                clli = Some(PngClli {
                    max_cll_0001: u32::from_be_bytes([
                        payload[0], payload[1], payload[2], payload[3],
                    ]),
                    max_fall_0001: u32::from_be_bytes([
                        payload[4], payload[5], payload[6], payload[7],
                    ]),
                });
            }
            b"mDCV" => {
                if seen_idat {
                    return Err(Error::Malformed("mDCV chunk after IDAT"));
                }
                let raw: [u8; 24] = payload
                    .try_into()
                    .map_err(|_| Error::Malformed("invalid mDCV chunk length"))?;
                mdcv = Some(PngMdcv(raw));
            }
            b"eXIf" => {
                if has_exif {
                    has_extra_exif = true;
                } else {
                    exif = Some(payload);
                }
                has_exif = true;
            }
            b"iTXt" => match parse_itxt_xmp(payload)? {
                ItxtClassification::Xmp(found_xmp) => {
                    if xmp.is_none() {
                        xmp = Some(found_xmp);
                        if has_empty_xmp {
                            has_extra_xmp = true;
                        }
                    } else {
                        has_extra_xmp = true;
                    }
                    has_xmp = true;
                }
                ItxtClassification::XmpEmpty => {
                    // Preserve pre-#666 DropAll reporting (`Discarded::OtherMetadata`)
                    // while tracking the empty XMP chunk for opt-in preservation.
                    has_other_metadata = true;
                    if xmp.is_some() || has_empty_xmp {
                        has_extra_xmp = true;
                    }
                    has_empty_xmp = true;
                }
                ItxtClassification::Other => {
                    has_other_metadata = true;
                }
            },
            b"tEXt" | b"zTXt" | b"pHYs" | b"bKGD" | b"tIME" | b"sBIT" | b"hIST" | b"sPLT" => {
                has_other_metadata = true;
            }
            _ => {
                // ISO/IEC 15948 §5.4: bit 5 of first byte is 0 for critical chunks, 1 for ancillary.
                if (kind[0] & 0x20) == 0 {
                    return Err(Error::UnsupportedCriticalChunk(kind));
                }
                has_unknown_ancillary = true;
            }
        }
    }

    if !seen_iend {
        return Err(Error::Malformed("missing IEND chunk"));
    }
    if idat_chunks.is_empty() {
        return Err(Error::Malformed("missing IDAT chunk"));
    }
    if ihdr.color_type == ColorType::Indexed && palette.is_none() {
        return Err(Error::Malformed("indexed PNG missing PLTE chunk"));
    }

    // Enforce pixel limit after APNG / structural refusal checks and before iCCP inflate.
    let pixels = u64::from(ihdr.width) * u64::from(ihdr.height);
    if pixels > max_pixels {
        return Err(Error::PixelLimit {
            pixels,
            limit: max_pixels,
        });
    }

    // Decompress `iCCP` only when `cICP` does not supersede it (PNG 3rd Edition §11.3.3).
    // If `cICP` is absent, enforce the strict `max_icc_bytes` cap during inflate.
    let iccp = if cicp.is_none()
        && let Some(compressed) = raw_iccp
    {
        Some(inflate_bounded(compressed, max_icc_bytes)?)
    } else {
        None
    };

    Ok(PngMetadata {
        ihdr,
        palette,
        trns,
        cicp,
        iccp,
        has_iccp,
        srgb,
        has_gama,
        has_chrm,
        clli,
        mdcv,
        exif,
        xmp,
        has_exif,
        has_xmp,
        has_empty_xmp,
        has_extra_exif,
        has_extra_xmp,
        has_other_metadata,
        has_unknown_ancillary,
        idat_chunks,
    })
}

type ChunkRef<'a> = ([u8; 4], &'a [u8]);

fn read_next_chunk_checked<'a>(
    bytes: &'a [u8],
    pos: &mut usize,
    check_crc: bool,
) -> Result<Option<ChunkRef<'a>>, Error> {
    if *pos >= bytes.len() {
        return Ok(None);
    }
    let chunk_start = *pos;
    let Some(header) = bytes.get(chunk_start..chunk_start + 8) else {
        return Err(Error::Malformed("truncated PNG chunk header"));
    };
    let len_u32 = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
    if len_u32 > MAX_PNG_U32 {
        return Err(Error::Malformed("PNG chunk length exceeds 2^31 - 1"));
    }
    let len = usize::try_from(len_u32).map_err(|_| Error::Malformed("chunk length overflow"))?;
    let kind = [header[4], header[5], header[6], header[7]];
    let type_start = chunk_start + 4;
    let payload_start = chunk_start + 8;
    let payload_end = payload_start
        .checked_add(len)
        .ok_or(Error::Malformed("chunk payload overflow"))?;
    let chunk_end = payload_end
        .checked_add(4)
        .ok_or(Error::Malformed("chunk CRC overflow"))?;
    if chunk_end > bytes.len() {
        return Err(Error::Malformed("truncated PNG chunk payload or CRC"));
    }
    if check_crc {
        verify_chunk_crc(bytes, type_start, payload_end)?;
    }
    *pos = chunk_end;
    Ok(Some((kind, &bytes[payload_start..payload_end])))
}

#[cfg(test)]
mod tests {
    use super::{PngXmp, chunk_crc, parse_metadata};

    fn make_chunk(kind: [u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + payload.len());
        out.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
        out.extend_from_slice(&kind);
        out.extend_from_slice(payload);
        let crc = chunk_crc(&out[4..]);
        out.extend_from_slice(&crc.to_be_bytes());
        out
    }

    fn minimal_png_with_extra_chunks(extra: &[Vec<u8>]) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        // 1x1 8-bit grayscale IHDR.
        let ihdr = [0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0];
        png.extend_from_slice(&make_chunk(*b"IHDR", &ihdr));
        for chunk in extra {
            png.extend_from_slice(chunk);
        }
        // Minimal valid zlib stream for 1 scanline [0x00, 0x00].
        let idat = [0x78, 0x01, 0x63, 0x60, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01];
        png.extend_from_slice(&make_chunk(*b"IDAT", &idat));
        png.extend_from_slice(&make_chunk(*b"IEND", &[]));
        png
    }

    #[test]
    fn empty_and_populated_xmp_flags_are_independent_of_chunk_order() {
        let empty = make_chunk(*b"iTXt", b"XML:com.adobe.xmp\0\0\0\0\0");
        let populated = make_chunk(*b"iTXt", b"XML:com.adobe.xmp\0\0\0\0\0<x/>");

        let empty_first = minimal_png_with_extra_chunks(&[empty.clone(), populated.clone()]);
        let populated_first = minimal_png_with_extra_chunks(&[populated, empty.clone()]);

        let m1 = parse_metadata(&empty_first, 1024, 1024).unwrap();
        let m2 = parse_metadata(&populated_first, 1024, 1024).unwrap();

        for (label, m) in [("empty-first", m1), ("populated-first", m2)] {
            assert_eq!(m.xmp, Some(PngXmp::Uncompressed(b"<x/>")), "{label}");
            assert!(m.has_xmp, "{label}: has_xmp");
            assert!(m.has_empty_xmp, "{label}: has_empty_xmp");
            assert!(m.has_extra_xmp, "{label}: has_extra_xmp");
            assert!(m.has_other_metadata, "{label}: has_other_metadata");
        }

        // Two empty XMP chunks also set `has_empty_xmp` and `has_extra_xmp`.
        let two_empty = minimal_png_with_extra_chunks(&[empty.clone(), empty]);
        let m3 = parse_metadata(&two_empty, 1024, 1024).unwrap();
        assert_eq!(m3.xmp, None);
        assert!(!m3.has_xmp);
        assert!(m3.has_empty_xmp);
        assert!(m3.has_extra_xmp);
        assert!(m3.has_other_metadata);
    }
}
