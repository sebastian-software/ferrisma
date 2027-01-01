//! Pure-Rust, bounded EXIF (TIFF IFD), XMP (XML/RDF), and IPTC-IIM metadata
//! sanitization and rewriting for opt-in selective metadata preservation
//! (ADR-0052, Issue #666).
//!
//! All parsing, allowlist filtering, and serialization run without `unsafe`
//! code and without external dependencies under strict input/output byte caps,
//! XML depth/node bounds, and TIFF offset/cycle validation.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::Error;
use crate::pipeline::ProcessingError;

/// Maximum raw EXIF payload bytes accepted for preservation (1 MiB).
pub(crate) const MAX_INPUT_EXIF_BYTES: usize = 1024 * 1024;
/// Maximum raw XMP payload bytes accepted for preservation (1 MiB).
pub(crate) const MAX_INPUT_XMP_BYTES: usize = 1024 * 1024;
/// Maximum raw JPEG APP13 IPTC payload bytes accepted for preservation (256 KiB).
pub(crate) const MAX_INPUT_IPTC_BYTES: usize = 256 * 1024;
/// Maximum sanitized EXIF output payload bytes (64 KiB).
pub(crate) const MAX_OUTPUT_EXIF_BYTES: usize = 64 * 1024;
/// Maximum sanitized XMP output payload bytes (256 KiB).
pub(crate) const MAX_OUTPUT_XMP_BYTES: usize = 256 * 1024;

/// Maximum XML element nesting depth tolerated by the XMP sanitizer.
const MAX_XML_DEPTH: usize = 64;
/// Maximum XML element node count tolerated by the XMP sanitizer.
const MAX_XML_NODES: usize = 8192;

/// Policy governing whether and how non-color image metadata (EXIF, XMP, and
/// JPEG IPTC-IIM attribution) is carried from input to output (ADR-0052).
///
/// The default [`MetadataPolicy::DropAll`] omits all EXIF, XMP, and IPTC
/// metadata and keeps existing output bytes and `ProcessingReport::discarded`
/// behavior unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MetadataPolicy {
    /// Drop all non-color metadata (default).
    #[default]
    DropAll,
    /// Retain only attribution, copyright, and licensing metadata (EXIF
    /// `Artist` and `Copyright`, XMP rights/creator/licensing properties, and
    /// IPTC-IIM attribution/copyright fields mapped into XMP).
    RightsOnly,
    /// Retain safe camera, exposure, lens, date, descriptive, and attribution
    /// metadata while stripping orientation, contradicting dimensions/crops,
    /// color/ICC tags, GPS location, serial numbers, `MakerNote`, and embedded
    /// thumbnails.
    KeepSafe,
}

/// Which sanitized metadata blocks were actually written into the encoded
/// output (ADR-0052).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct PreservedMetadata {
    /// Whether a sanitized EXIF block was written into the output container.
    pub exif: bool,
    /// Whether a sanitized XMP packet was written into the output container.
    pub xmp: bool,
}

impl PreservedMetadata {
    /// No metadata blocks were written to the output.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        !self.exif && !self.xmp
    }
}

/// Sanitized metadata ready to be muxed into output containers (WebP, AVIF,
/// JPEG XL, PNG).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SanitizedMetadata {
    /// Clean raw TIFF EXIF bytes (`II*\0` or `MM\0*`, no `Exif\0\0` prefix and
    /// no 4-byte ISOBMFF offset), or `None` when no EXIF tags survived.
    pub(crate) exif: Option<Vec<u8>>,
    /// Clean UTF-8 XMP XML/RDF packet, or `None` when no XMP properties
    /// survived.
    pub(crate) xmp: Option<Vec<u8>>,
    /// True when input EXIF existed and at least one non-orientation EXIF tag
    /// or sub-IFD/IFD1 was stripped (or zero tags survived).
    pub(crate) exif_dropped_fields: bool,
    /// True when input XMP (or extended XMP) existed and at least one XMP
    /// property or chunk was stripped (or zero properties survived).
    pub(crate) xmp_dropped_fields: bool,
}

impl SanitizedMetadata {
    pub(crate) fn preserved(&self) -> PreservedMetadata {
        PreservedMetadata {
            exif: self.exif.is_some(),
            xmp: self.xmp.is_some(),
        }
    }
}

/// Sanitize raw input EXIF, XMP, and optional JPEG APP13 IPTC-IIM payloads
/// according to `policy` (ADR-0052).
pub(crate) fn sanitize_metadata(
    raw_exif: Option<&[u8]>,
    raw_xmp: Option<&[u8]>,
    raw_iptc: Option<&[u8]>,
    has_extended_xmp: bool,
    has_extra_exif: bool,
    has_extra_xmp: bool,
    policy: MetadataPolicy,
) -> Result<SanitizedMetadata, Error> {
    if policy == MetadataPolicy::DropAll {
        return Ok(SanitizedMetadata::default());
    }

    let (exif, exif_dropped_fields) = match raw_exif {
        Some(bytes) => {
            let res = sanitize_exif(bytes, policy)?;
            let dropped = has_extra_exif || res.dropped_any || res.bytes.is_none();
            (res.bytes, dropped)
        }
        None => (None, has_extra_exif),
    };

    let iptc_fields = match raw_iptc {
        Some(bytes) => parse_iptc_attribution(bytes, policy)?,
        None => IptcAttribution::default(),
    };

    let (xmp, xmp_dropped_fields) = if let Some(bytes) = raw_xmp {
        let res = sanitize_xmp(bytes, &iptc_fields, policy)?;
        let dropped = has_extended_xmp || has_extra_xmp || res.dropped_any || res.bytes.is_none();
        (res.bytes, dropped)
    } else {
        let built = build_xmp_from_iptc(&iptc_fields)?;
        let dropped = has_extended_xmp || has_extra_xmp;
        (built, dropped)
    };

    Ok(SanitizedMetadata {
        exif,
        xmp,
        exif_dropped_fields,
        xmp_dropped_fields,
    })
}

/// Sanitized EXIF, sanitized XMP, and whether any field was dropped.
type FuzzSanitized = (Option<Vec<u8>>, Option<Vec<u8>>, bool);

/// Internal fuzzing entry point for the metadata sanitizers (issue #857).
///
/// Not part of the public API; subject to removal or signature changes without
/// notice.
#[doc(hidden)]
pub fn __fuzz_sanitize_metadata(
    raw_exif: Option<&[u8]>,
    raw_xmp: Option<&[u8]>,
    raw_iptc: Option<&[u8]>,
    policy: MetadataPolicy,
) -> Result<FuzzSanitized, ProcessingError> {
    let sanitized = sanitize_metadata(raw_exif, raw_xmp, raw_iptc, false, false, false, policy)?;
    let dropped = sanitized.exif_dropped_fields || sanitized.xmp_dropped_fields;
    Ok((sanitized.exif, sanitized.xmp, dropped))
}

// ============================================================================
// EXIF (TIFF IFD0 + ExifIFD) parser and rewriter
// ============================================================================

struct SanitizedExif {
    bytes: Option<Vec<u8>>,
    dropped_any: bool,
}

#[derive(Clone, Debug)]
struct TiffEntry {
    tag: u16,
    field_type: u16,
    count: u32,
    value: Vec<u8>,
}

const TAG_ORIENTATION: u16 = 0x0112;
const TAG_EXIF_IFD_POINTER: u16 = 0x8769;

fn is_allowed_ifd0_tag(tag: u16, policy: MetadataPolicy) -> bool {
    match policy {
        MetadataPolicy::DropAll => false,
        MetadataPolicy::RightsOnly => matches!(
            tag,
            0x013B // Artist
            | 0x8298 // Copyright
        ),
        MetadataPolicy::KeepSafe => matches!(
            tag,
            0x010E // ImageDescription
            | 0x010F // Make
            | 0x0110 // Model
            | 0x0131 // Software
            | 0x0132 // DateTime
            | 0x013B // Artist
            | 0x013C // HostComputer
            | 0x8298 // Copyright
        ),
    }
}

fn is_allowed_exif_sub_tag(tag: u16, policy: MetadataPolicy) -> bool {
    match policy {
        MetadataPolicy::DropAll | MetadataPolicy::RightsOnly => false,
        MetadataPolicy::KeepSafe => matches!(
            tag,
            0x829A // ExposureTime
            | 0x829D // FNumber
            | 0x8822 // ExposureProgram
            | 0x8824 // SpectralSensitivity
            | 0x8827 // ISOSpeedRatings / PhotographicSensitivity
            | 0x8830 // SensitivityType
            | 0x8831 // StandardOutputSensitivity
            | 0x8832 // RecommendedExposureIndex
            | 0x8833 // ISOSpeed
            | 0x9000 // ExifVersion
            | 0x9003 // DateTimeOriginal
            | 0x9004 // DateTimeDigitized
            | 0x9010 // OffsetTime
            | 0x9011 // OffsetTimeOriginal
            | 0x9012 // OffsetTimeDigitized
            | 0x9201 // ShutterSpeedValue
            | 0x9202 // ApertureValue
            | 0x9203 // BrightnessValue
            | 0x9204 // ExposureBiasValue
            | 0x9205 // MaxApertureValue
            | 0x9206 // SubjectDistance
            | 0x9207 // MeteringMode
            | 0x9208 // LightSource
            | 0x9209 // Flash
            | 0x920A // FocalLength
            | 0x9286 // UserComment
            | 0x9290 // SubSecTime
            | 0x9291 // SubSecTimeOriginal
            | 0x9292 // SubSecTimeDigitized
            | 0xA000 // FlashpixVersion
            | 0xA215 // ExposureIndex
            | 0xA217 // SensingMethod
            | 0xA300 // FileSource
            | 0xA301 // SceneType
            | 0xA401 // CustomRendered
            | 0xA402 // ExposureMode
            | 0xA403 // WhiteBalance
            | 0xA404 // DigitalZoomRatio
            | 0xA405 // FocalLengthIn35mmFilm
            | 0xA406 // SceneCaptureType
            | 0xA407 // GainControl
            | 0xA408 // Contrast
            | 0xA409 // Saturation
            | 0xA40A // Sharpness
            | 0xA40C // SubjectDistanceRange
            | 0xA420 // ImageUniqueID
            | 0xA430 // CameraOwnerName
            | 0xA432 // LensSpecification
            | 0xA433 // LensMake
            | 0xA434 // LensModel
            | 0xA460 // CompositeImage
        ),
    }
}

fn tiff_type_size(field_type: u16) -> Option<usize> {
    match field_type {
        1 | 2 | 6 | 7 => Some(1), // BYTE, ASCII, SBYTE, UNDEFINED
        3 | 8 => Some(2),         // SHORT, SSHORT
        4 | 9 | 11 => Some(4),    // LONG, SLONG, FLOAT
        5 | 10 | 12 => Some(8),   // RATIONAL, SRATIONAL, DOUBLE
        _ => None,
    }
}

/// Permitted TIFF type and count representation for a retained EXIF tag
/// (TIFF 6.0 / EXIF 2.32 / CIPA DC-008 Table 7).
#[derive(Clone, Copy)]
enum ExifTagSpec {
    /// TIFF ASCII (`type == 2`), `count >= 1`, NUL-terminated.
    Ascii,
    /// Fixed-length TIFF ASCII (`type == 2`), exact `count`, NUL-terminated.
    FixedAscii(u32),
    /// Exact `(field_type, count)`.
    Fixed(u16, u32),
    /// Exact `field_type` with `count >= min_count`.
    AtLeast(u16, u32),
}

fn validate_exif_tag_representation(
    spec: ExifTagSpec,
    field_type: u16,
    count: u32,
    value: &[u8],
) -> Result<(), Error> {
    match spec {
        ExifTagSpec::Ascii => {
            if field_type != 2 || count == 0 || value.last() != Some(&0) {
                return Err(Error::MalformedMetadata(
                    "retained EXIF ASCII tag has invalid type, empty count, or missing NUL terminator",
                ));
            }
        }
        ExifTagSpec::FixedAscii(expected_count) => {
            if field_type != 2 || count != expected_count || value.last() != Some(&0) {
                return Err(Error::MalformedMetadata(
                    "retained fixed-length EXIF ASCII tag has invalid type, count, or missing NUL terminator",
                ));
            }
        }
        ExifTagSpec::Fixed(expected_type, expected_count) => {
            if field_type != expected_type || count != expected_count {
                return Err(Error::MalformedMetadata(
                    "retained EXIF tag has invalid TIFF type or count",
                ));
            }
        }
        ExifTagSpec::AtLeast(expected_type, min_count) => {
            if field_type != expected_type || count < min_count {
                return Err(Error::MalformedMetadata(
                    "retained EXIF tag has invalid TIFF type or count",
                ));
            }
        }
    }
    Ok(())
}

fn ifd0_tag_spec(tag: u16) -> Option<ExifTagSpec> {
    match tag {
        0x0132 // DateTime ("YYYY:MM:DD HH:MM:SS\0")
        => Some(ExifTagSpec::FixedAscii(20)),
        0x010E // ImageDescription
        | 0x010F // Make
        | 0x0110 // Model
        | 0x0131 // Software
        | 0x013B // Artist
        | 0x013C // HostComputer
        | 0x8298 // Copyright
        => Some(ExifTagSpec::Ascii),
        _ => None,
    }
}

fn exif_sub_tag_spec(tag: u16) -> Option<ExifTagSpec> {
    match tag {
        // Fixed-length ASCII tags (CIPA DC-008 Table 7)
        0x9003 // DateTimeOriginal
        | 0x9004 // DateTimeDigitized
        => Some(ExifTagSpec::FixedAscii(20)),
        0x9010..=0x9012 // OffsetTime, OffsetTimeOriginal, OffsetTimeDigitized ("±HH:MM\0")
        => Some(ExifTagSpec::FixedAscii(7)),
        0xA420 // ImageUniqueID (32 ASCII hex chars + NUL)
        => Some(ExifTagSpec::FixedAscii(33)),
        // Variable-length ASCII tags (type 2, NUL-terminated)
        0x8824 // SpectralSensitivity
        | 0x9290 // SubSecTime
        | 0x9291 // SubSecTimeOriginal
        | 0x9292 // SubSecTimeDigitized
        | 0xA430 // CameraOwnerName
        | 0xA433 // LensMake
        | 0xA434 // LensModel
        => Some(ExifTagSpec::Ascii),
        // RATIONAL (type 5), count 1
        0x829A // ExposureTime
        | 0x829D // FNumber
        | 0x9202 // ApertureValue
        | 0x9205 // MaxApertureValue
        | 0x9206 // SubjectDistance
        | 0x920A // FocalLength
        | 0xA215 // ExposureIndex
        | 0xA404 // DigitalZoomRatio
        => Some(ExifTagSpec::Fixed(5, 1)),
        // RATIONAL (type 5), count 4
        0xA432 // LensSpecification
        => Some(ExifTagSpec::Fixed(5, 4)),
        // SRATIONAL (type 10), count 1
        0x9201 // ShutterSpeedValue
        | 0x9203 // BrightnessValue
        | 0x9204 // ExposureBiasValue
        => Some(ExifTagSpec::Fixed(10, 1)),
        // SHORT (type 3), count 1
        0x8822 // ExposureProgram
        | 0x8830 // SensitivityType
        | 0x9207 // MeteringMode
        | 0x9208 // LightSource
        | 0x9209 // Flash
        | 0xA217 // SensingMethod
        | 0xA401 // CustomRendered
        | 0xA402 // ExposureMode
        | 0xA403 // WhiteBalance
        | 0xA405 // FocalLengthIn35mmFilm
        | 0xA406 // SceneCaptureType
        | 0xA407 // GainControl
        | 0xA408 // Contrast
        | 0xA409 // Saturation
        | 0xA40A // Sharpness
        | 0xA40C // SubjectDistanceRange
        | 0xA460 // CompositeImage
        => Some(ExifTagSpec::Fixed(3, 1)),
        // SHORT (type 3), count >= 1
        0x8827 // ISOSpeedRatings / PhotographicSensitivity
        => Some(ExifTagSpec::AtLeast(3, 1)),
        // LONG (type 4), count 1
        0x8831..=0x8833 // StandardOutputSensitivity, RecommendedExposureIndex, ISOSpeed
        => Some(ExifTagSpec::Fixed(4, 1)),
        // UNDEFINED (type 7), fixed or minimum count
        0x9000 // ExifVersion
        | 0xA000 // FlashpixVersion
        => Some(ExifTagSpec::Fixed(7, 4)),
        0xA300 // FileSource
        | 0xA301 // SceneType
        => Some(ExifTagSpec::Fixed(7, 1)),
        0x9286 // UserComment
        => Some(ExifTagSpec::AtLeast(7, 1)),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct ByteOrder {
    little: bool,
}

impl ByteOrder {
    fn u16(self, bytes: [u8; 2]) -> u16 {
        if self.little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        }
    }

    fn u32(self, bytes: [u8; 4]) -> u32 {
        if self.little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        }
    }

    fn push_u16(self, out: &mut Vec<u8>, v: u16) {
        out.extend_from_slice(&if self.little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        });
    }

    fn push_u32(self, out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&if self.little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        });
    }

    fn write_u32(self, dst: &mut [u8], v: u32) {
        dst.copy_from_slice(&if self.little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        });
    }
}

fn read_tiff_value(
    tiff: &[u8],
    bo: ByteOrder,
    field_type: u16,
    count: u32,
    raw_val_off: [u8; 4],
) -> Result<Vec<u8>, Error> {
    let elem_size =
        tiff_type_size(field_type).ok_or(Error::MalformedMetadata("invalid EXIF TIFF tag type"))?;
    let count_usize =
        usize::try_from(count).map_err(|_| Error::MalformedMetadata("EXIF tag count overflow"))?;
    let byte_len = count_usize
        .checked_mul(elem_size)
        .ok_or(Error::MalformedMetadata("EXIF tag byte length overflow"))?;
    if byte_len > MAX_OUTPUT_EXIF_BYTES {
        return Err(Error::OutputLimitExceeded {
            needed: byte_len,
            limit: MAX_OUTPUT_EXIF_BYTES,
        });
    }
    let slice = if byte_len <= 4 {
        &raw_val_off[..byte_len]
    } else {
        let offset = usize::try_from(bo.u32(raw_val_off))
            .map_err(|_| Error::MalformedMetadata("EXIF tag value offset overflow"))?;
        let end = offset
            .checked_add(byte_len)
            .ok_or(Error::MalformedMetadata("EXIF tag value range overflow"))?;
        tiff.get(offset..end)
            .ok_or(Error::MalformedMetadata("EXIF tag value out of bounds"))?
    };
    let mut owned = Vec::new();
    owned
        .try_reserve_exact(slice.len())
        .map_err(|_| Error::AllocationFailed)?;
    owned.extend_from_slice(slice);
    Ok(owned)
}

fn parse_exif_sub_ifd(
    tiff: &[u8],
    bo: ByteOrder,
    sub_off: usize,
    policy: MetadataPolicy,
    dropped_any: &mut bool,
) -> Result<Vec<TiffEntry>, Error> {
    let (sub_count_bytes, mut sub_rest) = tiff
        .get(sub_off..)
        .and_then(<[u8]>::split_first_chunk::<2>)
        .ok_or(Error::MalformedMetadata("EXIF sub-IFD is truncated"))?;
    let sub_count = usize::from(bo.u16(*sub_count_bytes));
    let mut kept_exif = Vec::new();
    let mut seen_exif_tags = BTreeSet::new();
    for _ in 0..sub_count {
        let Some((entry, tail)) = sub_rest.split_first_chunk::<12>() else {
            return Err(Error::MalformedMetadata("EXIF sub-IFD entry is truncated"));
        };
        sub_rest = tail;
        let tag = bo.u16([entry[0], entry[1]]);
        let field_type = bo.u16([entry[2], entry[3]]);
        let count = bo.u32([entry[4], entry[5], entry[6], entry[7]]);
        let raw_val_off = [entry[8], entry[9], entry[10], entry[11]];

        if is_allowed_exif_sub_tag(tag, policy) {
            if !seen_exif_tags.insert(tag) {
                *dropped_any = true;
                continue;
            }
            let value = read_tiff_value(tiff, bo, field_type, count, raw_val_off)?;
            if let Some(spec) = exif_sub_tag_spec(tag) {
                validate_exif_tag_representation(spec, field_type, count, &value)?;
            }
            kept_exif.push(TiffEntry {
                tag,
                field_type,
                count,
                value,
            });
        } else {
            *dropped_any = true;
        }
    }
    Ok(kept_exif)
}

fn parse_tiff_header(tiff: &[u8]) -> Result<(ByteOrder, usize), Error> {
    let Some((header, _)) = tiff.split_first_chunk::<8>() else {
        return Err(Error::MalformedMetadata("EXIF TIFF header is truncated"));
    };
    let bo = match &header[..2] {
        b"II" => ByteOrder { little: true },
        b"MM" => ByteOrder { little: false },
        _ => return Err(Error::MalformedMetadata("EXIF TIFF byte order is invalid")),
    };
    if bo.u16([header[2], header[3]]) != 42 {
        return Err(Error::MalformedMetadata(
            "EXIF TIFF magic number is invalid",
        ));
    }
    let ifd0_off = usize::try_from(bo.u32([header[4], header[5], header[6], header[7]]))
        .map_err(|_| Error::MalformedMetadata("EXIF IFD0 offset overflow"))?;
    if ifd0_off < 8 {
        return Err(Error::MalformedMetadata(
            "EXIF IFD0 offset points into TIFF header",
        ));
    }
    Ok((bo, ifd0_off))
}

fn sanitize_exif(raw: &[u8], policy: MetadataPolicy) -> Result<SanitizedExif, Error> {
    if raw.len() > MAX_INPUT_EXIF_BYTES {
        return Err(Error::MetadataInputLimitExceeded {
            kind: "EXIF",
            bytes: raw.len(),
            limit: MAX_INPUT_EXIF_BYTES,
        });
    }
    let tiff = raw.strip_prefix(b"Exif\0\0").unwrap_or(raw);
    let (bo, ifd0_off) = parse_tiff_header(tiff)?;

    let (ifd0_count_bytes, mut rest) = tiff
        .get(ifd0_off..)
        .and_then(<[u8]>::split_first_chunk::<2>)
        .ok_or(Error::MalformedMetadata("EXIF IFD0 is truncated"))?;
    let ifd0_count = usize::from(bo.u16(*ifd0_count_bytes));

    let mut dropped_any = false;
    let mut kept_ifd0: Vec<TiffEntry> = Vec::new();
    let mut seen_ifd0_tags: BTreeSet<u16> = BTreeSet::new();
    let mut exif_ifd_offset: Option<usize> = None;

    for _ in 0..ifd0_count {
        let Some((entry, tail)) = rest.split_first_chunk::<12>() else {
            return Err(Error::MalformedMetadata("EXIF IFD0 entry is truncated"));
        };
        rest = tail;
        let tag = bo.u16([entry[0], entry[1]]);
        let field_type = bo.u16([entry[2], entry[3]]);
        let count = bo.u32([entry[4], entry[5], entry[6], entry[7]]);
        let raw_val_off = [entry[8], entry[9], entry[10], entry[11]];

        if tag == TAG_ORIENTATION {
            // Orientation is baked into upright pixels (ADR-0019); omit it
            // cleanly so downstream viewers never double-rotate.
            continue;
        }
        if tag == TAG_EXIF_IFD_POINTER {
            if !matches!(field_type, 4 | 13) || count != 1 {
                return Err(Error::MalformedMetadata(
                    "EXIF sub-IFD pointer has invalid type or count",
                ));
            }
            let sub_off = usize::try_from(bo.u32(raw_val_off))
                .map_err(|_| Error::MalformedMetadata("EXIF sub-IFD offset overflow"))?;
            if sub_off < 8 || sub_off == ifd0_off {
                return Err(Error::MalformedMetadata(
                    "EXIF sub-IFD offset is invalid or cyclic",
                ));
            }
            if exif_ifd_offset.is_some() {
                dropped_any = true;
            } else {
                exif_ifd_offset = Some(sub_off);
            }
            continue;
        }
        if is_allowed_ifd0_tag(tag, policy) {
            if !seen_ifd0_tags.insert(tag) {
                dropped_any = true;
                continue;
            }
            let value = read_tiff_value(tiff, bo, field_type, count, raw_val_off)?;
            if let Some(spec) = ifd0_tag_spec(tag) {
                validate_exif_tag_representation(spec, field_type, count, &value)?;
            }
            kept_ifd0.push(TiffEntry {
                tag,
                field_type,
                count,
                value,
            });
        } else {
            dropped_any = true;
        }
    }

    // Check next_ifd_offset (IFD1 thumbnail) if present; never follow it.
    if let Some((next_bytes, _)) = rest.split_first_chunk::<4>()
        && bo.u32(*next_bytes) != 0
    {
        dropped_any = true;
    }

    let mut kept_exif = match exif_ifd_offset {
        Some(sub_off) => parse_exif_sub_ifd(tiff, bo, sub_off, policy, &mut dropped_any)?,
        None => Vec::new(),
    };

    if kept_ifd0.is_empty() && kept_exif.is_empty() {
        return Ok(SanitizedExif {
            bytes: None,
            dropped_any,
        });
    }

    kept_ifd0.sort_by_key(|e| e.tag);
    kept_exif.sort_by_key(|e| e.tag);

    let encoded = serialize_tiff(bo, &kept_ifd0, &kept_exif)?;
    Ok(SanitizedExif {
        bytes: Some(encoded),
        dropped_any,
    })
}

fn serialize_tiff(
    bo: ByteOrder,
    ifd0: &[TiffEntry],
    exif_ifd: &[TiffEntry],
) -> Result<Vec<u8>, Error> {
    let has_exif_sub = !exif_ifd.is_empty();
    let ifd0_entries = ifd0.len() + usize::from(has_exif_sub);

    // Pre-compute exact size to enforce MAX_OUTPUT_EXIF_BYTES before allocation.
    let ifd0_table_len = 2 + ifd0_entries * 12 + 4;
    let mut ifd0_data_len = 0_usize;
    for entry in ifd0 {
        if entry.value.len() > 4 {
            ifd0_data_len = ifd0_data_len
                .checked_add(entry.value.len().next_multiple_of(2))
                .ok_or(Error::GeometryOverflow)?;
        }
    }
    let exif_table_len = if has_exif_sub {
        2 + exif_ifd.len() * 12 + 4
    } else {
        0
    };
    let mut exif_data_len = 0_usize;
    for entry in exif_ifd {
        if entry.value.len() > 4 {
            exif_data_len = exif_data_len
                .checked_add(entry.value.len().next_multiple_of(2))
                .ok_or(Error::GeometryOverflow)?;
        }
    }
    let total_len = 8_usize
        .checked_add(ifd0_table_len)
        .and_then(|n| n.checked_add(ifd0_data_len))
        .and_then(|n| n.checked_add(exif_table_len))
        .and_then(|n| n.checked_add(exif_data_len))
        .ok_or(Error::GeometryOverflow)?;
    if total_len > MAX_OUTPUT_EXIF_BYTES {
        return Err(Error::OutputLimitExceeded {
            needed: total_len,
            limit: MAX_OUTPUT_EXIF_BYTES,
        });
    }

    let mut out = Vec::new();
    out.try_reserve_exact(total_len)
        .map_err(|_| Error::AllocationFailed)?;

    // 8-byte TIFF header.
    out.extend_from_slice(if bo.little { b"II" } else { b"MM" });
    bo.push_u16(&mut out, 42);
    bo.push_u32(&mut out, 8);

    // Build sorted IFD0 list (inserting ExifIFD pointer in ascending tag order).
    let exif_ifd_offset = 8 + ifd0_table_len + ifd0_data_len;
    let ifd0_count_u16 = u16::try_from(ifd0_entries).map_err(|_| Error::GeometryOverflow)?;
    bo.push_u16(&mut out, ifd0_count_u16);

    let mut next_data_offset = 8 + ifd0_table_len;
    let mut emitted_exif_ptr = !has_exif_sub;
    for entry in ifd0 {
        if !emitted_exif_ptr && entry.tag > TAG_EXIF_IFD_POINTER {
            emit_exif_pointer(&mut out, bo, exif_ifd_offset)?;
            emitted_exif_ptr = true;
        }
        emit_ifd_entry(&mut out, bo, entry, &mut next_data_offset)?;
    }
    if !emitted_exif_ptr {
        emit_exif_pointer(&mut out, bo, exif_ifd_offset)?;
    }
    // next_ifd_offset = 0 (never emit IFD1).
    bo.push_u32(&mut out, 0);

    // IFD0 out-of-line data.
    for entry in ifd0 {
        if entry.value.len() > 4 {
            out.extend_from_slice(&entry.value);
            if entry.value.len() & 1 == 1 {
                out.push(0);
            }
        }
    }

    // ExifIFD table + out-of-line data.
    if has_exif_sub {
        debug_assert_eq!(out.len(), exif_ifd_offset);
        let sub_count_u16 = u16::try_from(exif_ifd.len()).map_err(|_| Error::GeometryOverflow)?;
        bo.push_u16(&mut out, sub_count_u16);
        let mut sub_data_offset = exif_ifd_offset + exif_table_len;
        for entry in exif_ifd {
            emit_ifd_entry(&mut out, bo, entry, &mut sub_data_offset)?;
        }
        bo.push_u32(&mut out, 0);
        for entry in exif_ifd {
            if entry.value.len() > 4 {
                out.extend_from_slice(&entry.value);
                if entry.value.len() & 1 == 1 {
                    out.push(0);
                }
            }
        }
    }

    debug_assert_eq!(out.len(), total_len);
    Ok(out)
}

fn emit_exif_pointer(out: &mut Vec<u8>, bo: ByteOrder, offset: usize) -> Result<(), Error> {
    let off_u32 = u32::try_from(offset).map_err(|_| Error::GeometryOverflow)?;
    bo.push_u16(out, TAG_EXIF_IFD_POINTER);
    bo.push_u16(out, 4); // LONG
    bo.push_u32(out, 1);
    bo.push_u32(out, off_u32);
    Ok(())
}

fn emit_ifd_entry(
    out: &mut Vec<u8>,
    bo: ByteOrder,
    entry: &TiffEntry,
    next_data_offset: &mut usize,
) -> Result<(), Error> {
    bo.push_u16(out, entry.tag);
    bo.push_u16(out, entry.field_type);
    bo.push_u32(out, entry.count);
    if entry.value.len() <= 4 {
        let mut inline = [0_u8; 4];
        inline[..entry.value.len()].copy_from_slice(&entry.value);
        out.extend_from_slice(&inline);
    } else {
        let off_u32 = u32::try_from(*next_data_offset).map_err(|_| Error::GeometryOverflow)?;
        let mut buf = [0_u8; 4];
        bo.write_u32(&mut buf, off_u32);
        out.extend_from_slice(&buf);
        *next_data_offset = next_data_offset
            .checked_add(entry.value.len().next_multiple_of(2))
            .ok_or(Error::GeometryOverflow)?;
    }
    Ok(())
}

// ============================================================================
// IPTC-IIM (JPEG APP13 Photoshop 3.0 / 8BIM 0x0404) attribution parser
// ============================================================================

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct IptcAttribution {
    creators: Vec<String>,
    rights: Option<String>,
    credit: Option<String>,
    source: Option<String>,
    title: Option<String>,
    description: Option<String>,
}

impl IptcAttribution {
    fn is_empty(&self) -> bool {
        self.creators.is_empty()
            && self.rights.is_none()
            && self.credit.is_none()
            && self.source.is_none()
            && self.title.is_none()
            && self.description.is_none()
    }
}

fn decode_iptc_string(bytes: &[u8], utf8_declared: bool) -> Option<String> {
    let trimmed = bytes
        .iter()
        .copied()
        .take_while(|&b| b != 0)
        .collect::<Vec<_>>();
    if trimmed.is_empty() {
        return None;
    }
    let text = if let Ok(s) = std::str::from_utf8(&trimmed) {
        s.to_owned()
    } else if utf8_declared {
        return None;
    } else {
        // Legacy IPTC-IIM without 1:90 UTF-8 marker defaults to ISO-8859-1.
        trimmed.iter().map(|&b| char::from(b)).collect()
    };
    // Filter XML-illegal characters (control chars except tab/LF/CR, plus U+FFFE/U+FFFF).
    let clean: String = text.chars().filter(|&c| is_valid_xml_char(c)).collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn parse_iptc_attribution(app13: &[u8], policy: MetadataPolicy) -> Result<IptcAttribution, Error> {
    if app13.len() > MAX_INPUT_IPTC_BYTES {
        return Err(Error::MetadataInputLimitExceeded {
            kind: "IPTC",
            bytes: app13.len(),
            limit: MAX_INPUT_IPTC_BYTES,
        });
    }
    let Some(mut rest) = app13.strip_prefix(b"Photoshop 3.0\0") else {
        return Ok(IptcAttribution::default());
    };
    let mut out = IptcAttribution::default();
    let mut seen_creators = BTreeSet::new();
    while rest.len() >= 12 && &rest[..4] == b"8BIM" {
        let resource_id = u16::from_be_bytes([rest[4], rest[5]]);
        let name_len = usize::from(rest[6]);
        // Pascal string (1 + name_len) padded to an even number of bytes.
        let padded_name = (1 + name_len).next_multiple_of(2);
        let size_off = 6 + padded_name;
        let Some(size_bytes) = rest.get(size_off..size_off + 4) else {
            break;
        };
        let data_len =
            u32::from_be_bytes([size_bytes[0], size_bytes[1], size_bytes[2], size_bytes[3]])
                as usize;
        let data_start = size_off + 4;
        let Some(data_end) = data_start.checked_add(data_len) else {
            break;
        };
        let Some(data) = rest.get(data_start..data_end) else {
            break;
        };
        if resource_id == 0x0404 {
            parse_iim_datasets(data, policy, &mut out, &mut seen_creators);
        }
        let next = data_start.saturating_add(data_len.next_multiple_of(2));
        if next >= rest.len() {
            break;
        }
        rest = &rest[next..];
    }
    Ok(out)
}

fn parse_iim_datasets(
    data: &[u8],
    policy: MetadataPolicy,
    out: &mut IptcAttribution,
    seen_creators: &mut BTreeSet<String>,
) {
    let mut at = 0_usize;
    let mut utf8_declared = false;
    while at + 5 <= data.len() {
        if data[at] != 0x1C {
            break;
        }
        let record = data[at + 1];
        let dataset = data[at + 2];
        let raw_len = u16::from_be_bytes([data[at + 3], data[at + 4]]);
        let (payload_start, payload_len) = if raw_len & 0x8000 == 0 {
            (at + 5, usize::from(raw_len))
        } else {
            let ext_bytes = usize::from(raw_len & 0x7FFF);
            if ext_bytes == 0 || ext_bytes > 4 || at + 5 + ext_bytes > data.len() {
                break;
            }
            let mut ext_len = 0_usize;
            for &b in &data[at + 5..at + 5 + ext_bytes] {
                ext_len = (ext_len << 8) | usize::from(b);
            }
            (at + 5 + ext_bytes, ext_len)
        };
        let Some(payload_end) = payload_start.checked_add(payload_len) else {
            break;
        };
        let Some(payload) = data.get(payload_start..payload_end) else {
            break;
        };
        if record == 1 && dataset == 90 {
            // Coded Character Set: ESC % G (`0x1B 0x25 0x47`) signals UTF-8.
            if payload == b"\x1b%G" {
                utf8_declared = true;
            }
        } else if record == 2 {
            match dataset {
                80 => {
                    // By-line (Creator)
                    if let Some(s) = decode_iptc_string(payload, utf8_declared)
                        && seen_creators.insert(s.clone())
                    {
                        out.creators.push(s);
                    }
                }
                110 => {
                    // Credit
                    if out.credit.is_none() {
                        out.credit = decode_iptc_string(payload, utf8_declared);
                    }
                }
                115 => {
                    // Source
                    if out.source.is_none() {
                        out.source = decode_iptc_string(payload, utf8_declared);
                    }
                }
                116 => {
                    // Copyright Notice
                    if out.rights.is_none() {
                        out.rights = decode_iptc_string(payload, utf8_declared);
                    }
                }
                5 if policy == MetadataPolicy::KeepSafe && out.title.is_none() => {
                    // Object Name (Title)
                    out.title = decode_iptc_string(payload, utf8_declared);
                }
                120 if policy == MetadataPolicy::KeepSafe && out.description.is_none() => {
                    // Caption/Abstract (Description)
                    out.description = decode_iptc_string(payload, utf8_declared);
                }
                _ => {}
            }
        }
        at = payload_end;
    }
}

// ============================================================================
// XMP (XML / RDF) bounded parser, sanitizer, and serializer
// ============================================================================

const NS_X: &str = "adobe:ns:meta/";
const NS_RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const NS_XML: &str = "http://www.w3.org/XML/1998/namespace";
const NS_DC: &str = "http://purl.org/dc/elements/1.1/";
const NS_XMP: &str = "http://ns.adobe.com/xap/1.0/";
const NS_XMP_RIGHTS: &str = "http://ns.adobe.com/xap/1.0/rights/";
const NS_XMP_GIMG: &str = "http://ns.adobe.com/xap/1.0/g/img/";
const NS_PHOTOSHOP: &str = "http://ns.adobe.com/photoshop/1.0/";
const NS_IPTC_CORE: &str = "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/";
const NS_IPTC_EXT: &str = "http://iptc.org/std/Iptc4xmpExt/2008-02-29/";
const NS_PLUS: &str = "http://ns.useplus.org/ldf/xmp/1.0/";
const NS_CC: &str = "http://creativecommons.org/ns#";
const NS_TIFF: &str = "http://ns.adobe.com/tiff/1.0/";
const NS_EXIF: &str = "http://ns.adobe.com/exif/1.0/";
const NS_EXIF_EX: &str = "http://cipa.jp/exif/1.0/";
const NS_AUX: &str = "http://ns.adobe.com/exif/1.0/aux/";
const NS_CRS: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";
const NS_HDRGM: &str = "http://ns.adobe.com/hdr-gain-map/1.0/";
const NS_GCONTAINER: &str = "http://ns.google.com/photos/1.0/container/";
const NS_GIMAGE: &str = "http://ns.google.com/photos/1.0/image/";
const NS_GPANO: &str = "http://ns.google.com/photos/1.0/panorama/";
const NS_MWG_RS: &str = "http://www.metadataworkinggroup.com/schemas/regions/";
const NS_XMP_NOTE: &str = "http://ns.adobe.com/xmp/note/";

struct SanitizedXmp {
    bytes: Option<Vec<u8>>,
    dropped_any: bool,
}

#[derive(Clone, Debug)]
struct XmlElement {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<XmlNode>,
}

#[derive(Clone, Debug)]
enum XmlNode {
    Element(XmlElement),
    Text(String),
}

/// Namespace-resolved XML name carried throughout XMP sanitization so local
/// prefix rebindings can never alter a property's expanded identity during
/// serialization (ADR-0052).
///
/// The parts borrow from the parsed document: one long namespace URI can name
/// tens of thousands of attributes, and a copy for each would multiply a 1 MiB
/// packet into gigabytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExpandedName<'a> {
    ns: Option<&'a str>,
    local: &'a str,
    preferred_prefix: Option<&'a str>,
}

impl<'a> ExpandedName<'a> {
    fn namespaced(ns: &'a str, local: &'a str, preferred_prefix: Option<&'a str>) -> Self {
        Self {
            ns: Some(ns),
            local,
            preferred_prefix,
        }
    }
}

#[derive(Clone, Debug)]
struct SanitizedElement<'a> {
    name: ExpandedName<'a>,
    attrs: Vec<(ExpandedName<'a>, String)>,
    children: Vec<SanitizedNode<'a>>,
}

#[derive(Clone, Debug)]
enum SanitizedNode<'a> {
    Element(SanitizedElement<'a>),
    Text(String),
}

fn split_qname(qname: &str) -> (Option<&str>, &str) {
    match qname.split_once(':') {
        Some((prefix, local)) => (Some(prefix), local),
        None => (None, qname),
    }
}

/// W3C XML 1.0 (Fifth Edition) §2.3 `NameStartChar` excluding `':'`
/// (`Namespaces in XML 1.0` `NCNameStartChar`).
fn is_xml_ncname_start_char(c: char) -> bool {
    matches!(
        c,
        'A'..='Z'
            | '_'
            | 'a'..='z'
            | '\u{00C0}'..='\u{00D6}'
            | '\u{00D8}'..='\u{00F6}'
            | '\u{00F8}'..='\u{02FF}'
            | '\u{0370}'..='\u{037D}'
            | '\u{037F}'..='\u{1FFF}'
            | '\u{200C}'..='\u{200D}'
            | '\u{2070}'..='\u{218F}'
            | '\u{2C00}'..='\u{2FEF}'
            | '\u{3001}'..='\u{D7FF}'
            | '\u{F900}'..='\u{FDCF}'
            | '\u{FDF0}'..='\u{FFFD}'
            | '\u{10000}'..='\u{EFFFF}'
    )
}

/// W3C XML 1.0 (Fifth Edition) §2.3 `NameChar` excluding `':'`
/// (`Namespaces in XML 1.0` `NCNameChar`).
fn is_xml_ncname_char(c: char) -> bool {
    is_xml_ncname_start_char(c)
        || matches!(
            c,
            '-' | '.' | '0'..='9' | '\u{00B7}' | '\u{0300}'..='\u{036F}' | '\u{203F}'..='\u{2040}'
        )
}

fn is_xml_name_start_char(c: char) -> bool {
    c == ':' || is_xml_ncname_start_char(c)
}

fn is_xml_name_char(c: char) -> bool {
    c == ':' || is_xml_ncname_char(c)
}

/// XML 1.0 §2.11 end-of-line normalization: map literal `\r\n` and standalone
/// `\r` to `\n` before parsing or character-reference resolution.
fn normalize_xml_line_endings(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains('\r') {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                let _ = chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    std::borrow::Cow::Owned(out)
}

/// Unescape XML 1.0 character and predefined entity references.
///
/// When `normalize_attr_ws` is true, literal XML whitespace (`\t`, `\n`, `\r`)
/// outside character references is normalized to `' '` per XML 1.0 §3.3.3
/// before character references (`&#x9;`, `&#xA;`, `&#xD;`) are expanded.
fn unescape_xml(raw: &str, normalize_attr_ws: bool) -> Result<String, Error> {
    let push_literal = |dst: &mut String, seg: &str| {
        if normalize_attr_ws {
            for ch in seg.chars() {
                if matches!(ch, '\t' | '\n' | '\r') {
                    dst.push(' ');
                } else {
                    dst.push(ch);
                }
            }
        } else {
            dst.push_str(seg);
        }
    };
    if !raw.contains('&') {
        if !normalize_attr_ws || !raw.bytes().any(|b| matches!(b, b'\t' | b'\n' | b'\r')) {
            return Ok(raw.to_owned());
        }
        let mut out = String::with_capacity(raw.len());
        push_literal(&mut out, raw);
        return Ok(out);
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        push_literal(&mut out, &rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            return Err(Error::MalformedMetadata("unterminated XML entity in XMP"));
        };
        let entity = &after[..semi];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            // XML 1.0 §4.1 [66]: `&#x` [0-9a-fA-F]+ `;` (lowercase `x`, unsigned digits only).
            s if let Some(digits) = s.strip_prefix("#x") => {
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(Error::MalformedMetadata("invalid hex XML entity in XMP"));
                }
                let code = u32::from_str_radix(digits, 16)
                    .map_err(|_| Error::MalformedMetadata("invalid hex XML entity in XMP"))?;
                let ch = char::from_u32(code)
                    .filter(|&c| is_valid_xml_char(c))
                    .ok_or(Error::MalformedMetadata(
                        "invalid XML character code in XMP",
                    ))?;
                out.push(ch);
            }
            // XML 1.0 §4.1 [66]: `&#` [0-9]+ `;` (unsigned ASCII digits only).
            s if let Some(digits) = s.strip_prefix('#') => {
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(Error::MalformedMetadata(
                        "invalid decimal XML entity in XMP",
                    ));
                }
                let code = digits
                    .parse::<u32>()
                    .map_err(|_| Error::MalformedMetadata("invalid decimal XML entity in XMP"))?;
                let ch = char::from_u32(code)
                    .filter(|&c| is_valid_xml_char(c))
                    .ok_or(Error::MalformedMetadata(
                        "invalid XML character code in XMP",
                    ))?;
                out.push(ch);
            }
            _ => return Err(Error::MalformedMetadata("unknown XML entity in XMP")),
        }
        rest = &after[semi + 1..];
    }
    push_literal(&mut out, rest);
    Ok(out)
}

fn is_valid_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

fn escape_xml_text(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            // XML 1.0 §2.11 normalizes literal CR on reparse; escape it as a
            // character reference so decoded `&#xD;` round-trips verbatim.
            '\r' => out.push_str("&#xD;"),
            _ => out.push(ch),
        }
    }
}

fn escape_xml_attr(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // XML 1.0 §3.3.3 normalizes literal tab/LF/CR in attribute values
            // to spaces on reparse; emit numeric character references so
            // decoded whitespace survives round-trip parsing.
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(ch),
        }
    }
}

struct XmlParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    node_count: usize,
}

impl<'a> XmlParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            node_count: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_name(&mut self) -> Result<&'a str, Error> {
        let start = self.pos;
        let rest = self.src.get(start..).ok_or(Error::MalformedMetadata(
            "invalid UTF-8 boundary in XMP name",
        ))?;
        let mut chars = rest.chars();
        let Some(first) = chars.next() else {
            return Err(Error::MalformedMetadata("unexpected EOF in XMP name"));
        };
        if !is_xml_name_start_char(first) {
            return Err(Error::MalformedMetadata("invalid XML name in XMP"));
        }
        let mut len = first.len_utf8();
        for ch in chars {
            if is_xml_name_char(ch) {
                len += ch.len_utf8();
            } else {
                break;
            }
        }
        self.pos = start + len;
        Ok(&rest[..len])
    }

    fn skip_comment(&mut self) -> Result<(), Error> {
        let body_start = self.pos + 4;
        let Some(end) = self.src[body_start..].find("-->") else {
            return Err(Error::MalformedMetadata("unterminated XML comment in XMP"));
        };
        let body = &self.src[body_start..body_start + end];
        // XML 1.0 §2.5 [15]: `--` is forbidden inside comments, and the body
        // may not end with `-` (which would form `--->`).
        if body.contains("--") || body.ends_with('-') {
            return Err(Error::MalformedMetadata(
                "invalid '--' inside XML comment in XMP",
            ));
        }
        self.pos = body_start + end + 3;
        Ok(())
    }

    /// Parse an XML 1.0 §2.8 `[23] XMLDecl` (`<?xml version="..." ...?>`),
    /// permitted only at byte offset 0 of the document.
    fn skip_xml_decl(&mut self) -> Result<(), Error> {
        fn skip_ws_in(bytes: &[u8], pos: &mut usize, limit: usize) -> bool {
            let before = *pos;
            while *pos < limit && matches!(bytes[*pos], b' ' | b'\t' | b'\r' | b'\n') {
                *pos += 1;
            }
            *pos > before
        }
        fn read_attr<'s>(
            bytes: &[u8],
            src: &'s str,
            pos: &mut usize,
            limit: usize,
            expected: &str,
        ) -> Result<Option<&'s str>, Error> {
            let saved = *pos;
            if !skip_ws_in(bytes, pos, limit) {
                return Ok(None);
            }
            if !src[*pos..limit].starts_with(expected) {
                *pos = saved;
                return Ok(None);
            }
            *pos += expected.len();
            let _ = skip_ws_in(bytes, pos, limit);
            if *pos >= limit || bytes[*pos] != b'=' {
                return Err(Error::MalformedMetadata("malformed XML declaration in XMP"));
            }
            *pos += 1;
            let _ = skip_ws_in(bytes, pos, limit);
            if *pos >= limit || !matches!(bytes[*pos], b'"' | b'\'') {
                return Err(Error::MalformedMetadata("malformed XML declaration in XMP"));
            }
            let quote = bytes[*pos];
            *pos += 1;
            let val_start = *pos;
            while *pos < limit && bytes[*pos] != quote {
                *pos += 1;
            }
            if *pos >= limit {
                return Err(Error::MalformedMetadata("malformed XML declaration in XMP"));
            }
            let val = &src[val_start..*pos];
            *pos += 1;
            Ok(Some(val))
        }

        // Caller verified `self.pos == 0` and `starts_with("<?xml")` + whitespace.
        let body_start = self.pos + 5;
        let Some(rel_end) = self.src[body_start..].find("?>") else {
            return Err(Error::MalformedMetadata(
                "unterminated XML declaration in XMP",
            ));
        };
        let decl_end = body_start + rel_end;
        let mut cursor = body_start;

        let Some(version) = read_attr(self.bytes, self.src, &mut cursor, decl_end, "version")?
        else {
            return Err(Error::MalformedMetadata(
                "XML declaration missing version attribute in XMP",
            ));
        };
        let Some(minor) = version.strip_prefix("1.") else {
            return Err(Error::MalformedMetadata("unsupported XML version in XMP"));
        };
        if minor.is_empty() || !minor.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::MalformedMetadata("invalid XML version in XMP"));
        }

        if let Some(encoding) = read_attr(self.bytes, self.src, &mut cursor, decl_end, "encoding")?
        {
            // XMP packets decoded here are strictly UTF-8; reject incompatible
            // encoding declarations (such as `UTF-16` or `ISO-8859-1`) rather
            // than silently misinterpreting them as UTF-8.
            if !encoding.eq_ignore_ascii_case("UTF-8") {
                return Err(Error::MalformedMetadata(
                    "incompatible XML encoding declaration in XMP",
                ));
            }
        }

        if let Some(standalone) =
            read_attr(self.bytes, self.src, &mut cursor, decl_end, "standalone")?
            && !matches!(standalone, "yes" | "no")
        {
            return Err(Error::MalformedMetadata(
                "invalid XML standalone value in XMP",
            ));
        }

        let _ = skip_ws_in(self.bytes, &mut cursor, decl_end);
        if cursor != decl_end {
            return Err(Error::MalformedMetadata("malformed XML declaration in XMP"));
        }
        self.pos = decl_end + 2;
        Ok(())
    }

    /// Parse and validate an XML 1.0 §2.6 `[16] PI` (`<?PITarget ...?>`),
    /// enforcing a valid `NCName` target, forbidding any case variant of `xml`,
    /// and requiring XML whitespace before any PI body.
    fn skip_pi(&mut self) -> Result<(), Error> {
        self.pos += 2;
        let target = self.parse_name()?;
        if !is_valid_ncname(target) || target.eq_ignore_ascii_case("xml") {
            return Err(Error::MalformedMetadata(
                "invalid XML processing instruction target in XMP",
            ));
        }
        if self.src[self.pos..].starts_with("?>") {
            self.pos += 2;
            return Ok(());
        }
        let ws_start = self.pos;
        self.skip_ws();
        if self.pos == ws_start {
            return Err(Error::MalformedMetadata(
                "missing whitespace after XML processing instruction target in XMP",
            ));
        }
        let Some(end) = self.src[self.pos..].find("?>") else {
            return Err(Error::MalformedMetadata(
                "unterminated XML processing instruction in XMP",
            ));
        };
        self.pos += end + 2;
        Ok(())
    }

    fn skip_misc(&mut self) -> Result<(), Error> {
        loop {
            self.skip_ws();
            if self.src[self.pos..].starts_with("<?") {
                self.skip_pi()?;
            } else if self.src[self.pos..].starts_with("<!--") {
                self.skip_comment()?;
            } else if self.src[self.pos..].starts_with("<!") {
                return Err(Error::MalformedMetadata(
                    "XML declarations (DOCTYPE/ENTITY) are forbidden in XMP",
                ));
            } else {
                break;
            }
        }
        Ok(())
    }

    fn parse_document(&mut self) -> Result<XmlElement, Error> {
        if self.src.starts_with("<?xml")
            && self
                .bytes
                .get(5)
                .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        {
            self.skip_xml_decl()?;
        }
        self.skip_misc()?;
        let root = self.parse_element(0)?;
        self.skip_misc()?;
        if self.pos != self.bytes.len() {
            return Err(Error::MalformedMetadata("trailing content after XMP root"));
        }
        Ok(root)
    }

    fn parse_attributes(&mut self) -> Result<(Vec<(String, String)>, bool), Error> {
        let mut attrs = Vec::new();
        let mut seen_attrs = BTreeSet::new();
        loop {
            let ws_start = self.pos;
            self.skip_ws();
            let saw_ws = self.pos > ws_start;
            match self.bytes.get(self.pos) {
                Some(b'/') if self.bytes.get(self.pos + 1) == Some(&b'>') => {
                    self.pos += 2;
                    return Ok((attrs, true));
                }
                Some(b'>') => {
                    self.pos += 1;
                    return Ok((attrs, false));
                }
                Some(_) => {
                    if !saw_ws {
                        return Err(Error::MalformedMetadata(
                            "missing whitespace before XMP attribute",
                        ));
                    }
                    let attr_name = self.parse_name()?.to_owned();
                    self.skip_ws();
                    if self.bytes.get(self.pos) != Some(&b'=') {
                        return Err(Error::MalformedMetadata(
                            "expected '=' after XMP attribute name",
                        ));
                    }
                    self.pos += 1;
                    self.skip_ws();
                    let Some(&quote @ (b'"' | b'\'')) = self.bytes.get(self.pos) else {
                        return Err(Error::MalformedMetadata("expected quoted XMP attribute"));
                    };
                    self.pos += 1;
                    let val_start = self.pos;
                    let Some(rel_end) = self.bytes[val_start..].iter().position(|&b| b == quote)
                    else {
                        return Err(Error::MalformedMetadata("unterminated XMP attribute value"));
                    };
                    let val_end = val_start + rel_end;
                    let raw_val = self
                        .src
                        .get(val_start..val_end)
                        .ok_or(Error::MalformedMetadata("invalid XMP attribute slice"))?;
                    if raw_val.contains('<') {
                        return Err(Error::MalformedMetadata("unescaped '<' in XMP attribute"));
                    }
                    let val = unescape_xml(raw_val, true)?;
                    self.pos = val_end + 1;
                    if !seen_attrs.insert(attr_name.clone()) {
                        return Err(Error::MalformedMetadata("duplicate XML attribute in XMP"));
                    }
                    attrs.push((attr_name, val));
                }
                None => {
                    return Err(Error::MalformedMetadata("unexpected EOF inside XMP tag"));
                }
            }
        }
    }

    fn parse_children(&mut self, tag_name: &str, depth: usize) -> Result<Vec<XmlNode>, Error> {
        let mut children = Vec::new();
        loop {
            if self.pos >= self.bytes.len() {
                return Err(Error::MalformedMetadata("unclosed XMP element"));
            }
            if self.bytes[self.pos] == b'<' {
                if self.src[self.pos..].starts_with("</") {
                    self.pos += 2;
                    let close_name = self.parse_name()?;
                    self.skip_ws();
                    if self.bytes.get(self.pos) != Some(&b'>') || close_name != tag_name {
                        return Err(Error::MalformedMetadata("mismatched closing tag in XMP"));
                    }
                    self.pos += 1;
                    break;
                } else if self.src[self.pos..].starts_with("<!--") {
                    self.skip_comment()?;
                } else if self.src[self.pos..].starts_with("<?") {
                    self.skip_pi()?;
                } else if self.src[self.pos..].starts_with("<![CDATA[") {
                    let start = self.pos + 9;
                    let Some(rel_end) = self.src[start..].find("]]>") else {
                        return Err(Error::MalformedMetadata("unterminated CDATA in XMP"));
                    };
                    let text = &self.src[start..start + rel_end];
                    if !text.is_empty() {
                        children.push(XmlNode::Text(text.to_owned()));
                    }
                    self.pos = start + rel_end + 3;
                } else if self.src[self.pos..].starts_with("<!") {
                    return Err(Error::MalformedMetadata(
                        "XML declarations (DOCTYPE/ENTITY) are forbidden in XMP",
                    ));
                } else {
                    let child = self.parse_element(depth + 1)?;
                    children.push(XmlNode::Element(child));
                }
            } else {
                let start = self.pos;
                let rel_end = self.bytes[start..]
                    .iter()
                    .position(|&b| b == b'<')
                    .unwrap_or(self.bytes.len() - start);
                let raw_text = &self.src[start..start + rel_end];
                // XML 1.0 §2.4 [14]: literal `]]>` is forbidden in character data.
                if raw_text.contains("]]>") {
                    return Err(Error::MalformedMetadata(
                        "unescaped ']]>' in XMP character data",
                    ));
                }
                self.pos = start + rel_end;
                let text = unescape_xml(raw_text, false)?;
                if !text.is_empty() {
                    children.push(XmlNode::Text(text));
                }
            }
        }
        // Drop whitespace-only text nodes when element children are present so
        // serialized XMP stays compact and canonical.
        if children.iter().any(|n| matches!(n, XmlNode::Element(_))) {
            children.retain(|n| match n {
                XmlNode::Element(_) => true,
                XmlNode::Text(t) => !is_xml_whitespace(t),
            });
        }
        Ok(children)
    }

    fn parse_element(&mut self, depth: usize) -> Result<XmlElement, Error> {
        if depth >= MAX_XML_DEPTH {
            return Err(Error::MalformedMetadata(
                "XMP XML exceeds maximum nesting depth",
            ));
        }
        self.node_count += 1;
        if self.node_count > MAX_XML_NODES {
            return Err(Error::MalformedMetadata(
                "XMP XML exceeds maximum element count",
            ));
        }
        if self.bytes.get(self.pos) != Some(&b'<') {
            return Err(Error::MalformedMetadata(
                "expected '<' starting XMP element",
            ));
        }
        self.pos += 1;
        let name = self.parse_name()?.to_owned();
        let (attrs, self_closing) = self.parse_attributes()?;
        let children = if self_closing {
            Vec::new()
        } else {
            self.parse_children(&name, depth)?
        };
        Ok(XmlElement {
            name,
            attrs,
            children,
        })
    }
}

/// Namespace bindings in scope at one element (`prefix -> URI`, empty key for
/// default `xmlns`): the element's own declarations, and the scope of its parent.
///
/// A lookup walks at most [`MAX_XML_DEPTH`] links. Copying the parent's bindings
/// into every element instead would cost declarations times elements.
#[derive(Debug, Default)]
struct NsScope<'p, 'a> {
    parent: Option<&'p NsScope<'p, 'a>>,
    /// `None` is the removed default namespace (`xmlns=""`).
    own: BTreeMap<&'a str, Option<&'a str>>,
}

impl<'a> NsScope<'_, 'a> {
    fn get(&self, prefix: &str) -> Option<&'a str> {
        let mut scope = Some(self);
        while let Some(current) = scope {
            if let Some(&uri) = current.own.get(prefix) {
                return uri;
            }
            scope = current.parent;
        }
        None
    }

    /// The same bindings without a link to the parent.
    fn flatten<'q>(&self) -> NsScope<'q, 'a> {
        let mut own = BTreeMap::new();
        let mut scope = Some(self);
        while let Some(current) = scope {
            for (&prefix, &uri) in &current.own {
                own.entry(prefix).or_insert(uri);
            }
            scope = current.parent;
        }
        NsScope { parent: None, own }
    }
}

fn is_valid_ncname(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    is_xml_ncname_start_char(first) && chars.all(is_xml_ncname_char)
}

const NS_XMLNS: &str = "http://www.w3.org/2000/xmlns/";

fn push_ns_scope<'p, 'a>(
    parent: &'p NsScope<'p, 'a>,
    elem: &'a XmlElement,
) -> Result<NsScope<'p, 'a>, Error> {
    let mut own = BTreeMap::new();
    for (k, v) in &elem.attrs {
        if k == "xmlns" {
            if v == NS_XML || v == NS_XMLNS {
                return Err(Error::MalformedMetadata(
                    "illegal default XML namespace binding to reserved URI in XMP",
                ));
            }
            own.insert("", (!v.is_empty()).then_some(v.as_str()));
        } else if let Some(prefix) = k.strip_prefix("xmlns:") {
            if !is_valid_ncname(prefix) || v.is_empty() {
                return Err(Error::MalformedMetadata(
                    "invalid XML namespace declaration in XMP",
                ));
            }
            if prefix == "xmlns" || v == NS_XMLNS {
                return Err(Error::MalformedMetadata(
                    "illegal declaration of reserved xmlns prefix or URI in XMP",
                ));
            }
            if (prefix == "xml") != (v == NS_XML) {
                return Err(Error::MalformedMetadata(
                    "illegal binding of reserved xml prefix or URI in XMP",
                ));
            }
            own.insert(prefix, Some(v.as_str()));
        }
    }
    Ok(NsScope {
        parent: Some(parent),
        own,
    })
}

/// Validate W3C XML Namespaces 1.0 constraints and `rdf:RDF` root uniqueness
/// across the entire parsed XMP document BEFORE policy filtering (including
/// inside subtrees that will later be stripped): reserved URI bindings, bound
/// prefixes, valid `NCNames`, expanded-name uniqueness across attributes on
/// every element, and at most one `rdf:RDF` element anywhere in the document.
fn validate_xml_namespaces(
    elem: &XmlElement,
    parent_ns: &NsScope<'_, '_>,
    rdf_root_count: &mut usize,
) -> Result<(), Error> {
    let scope = push_ns_scope(parent_ns, elem)?;
    let expanded_elem = resolve_elem_expanded(&elem.name, &scope)?;
    if expanded_elem.ns == Some(NS_RDF) && expanded_elem.local == "RDF" {
        *rdf_root_count += 1;
        if *rdf_root_count > 1 {
            return Err(Error::MalformedMetadata(
                "XMP packet contains multiple rdf:RDF roots",
            ));
        }
    }
    // Local name first: it usually decides the comparison, without a look at two
    // equal and possibly long URIs.
    let mut seen_expanded_attrs: BTreeSet<(&str, Option<&str>)> = BTreeSet::new();
    for (k, _) in &elem.attrs {
        if is_xmlns_attr(k) {
            continue;
        }
        let expanded = resolve_attr_expanded(k, &scope)?;
        if !seen_expanded_attrs.insert((expanded.local, expanded.ns)) {
            return Err(Error::MalformedMetadata(
                "duplicate expanded XML attribute name in XMP",
            ));
        }
    }
    for child in &elem.children {
        if let XmlNode::Element(child_elem) = child {
            validate_xml_namespaces(child_elem, &scope, rdf_root_count)?;
        }
    }
    Ok(())
}

fn split_validated_qname(qname: &str) -> Result<(Option<&str>, &str), Error> {
    let (prefix, local) = split_qname(qname);
    if !is_valid_ncname(local) {
        return Err(Error::MalformedMetadata("invalid XML local name in XMP"));
    }
    if let Some(p) = prefix
        && !is_valid_ncname(p)
    {
        return Err(Error::MalformedMetadata("invalid XML prefix in XMP"));
    }
    Ok((prefix, local))
}

fn resolve_elem_expanded<'a>(
    qname: &'a str,
    scope: &NsScope<'_, 'a>,
) -> Result<ExpandedName<'a>, Error> {
    let (prefix, local) = split_validated_qname(qname)?;
    let ns = match prefix {
        Some("xml") => Some(NS_XML),
        Some(p) => Some(scope.get(p).ok_or(Error::MalformedMetadata(
            "unbound XML namespace prefix in XMP",
        ))?),
        None => scope.get(""),
    };
    Ok(ExpandedName {
        ns,
        local,
        preferred_prefix: prefix,
    })
}

fn resolve_attr_expanded<'a>(
    qname: &'a str,
    scope: &NsScope<'_, 'a>,
) -> Result<ExpandedName<'a>, Error> {
    let (prefix, local) = split_validated_qname(qname)?;
    let ns = match prefix {
        Some("xml") => Some(NS_XML),
        Some(p) => Some(scope.get(p).ok_or(Error::MalformedMetadata(
            "unbound XML namespace prefix in XMP",
        ))?),
        None => None,
    };
    Ok(ExpandedName {
        ns,
        local,
        preferred_prefix: prefix,
    })
}

fn is_forbidden_xmp_property(ns: Option<&str>, local: &str) -> bool {
    match ns {
        Some(NS_TIFF) => matches!(
            local,
            "Orientation"
                | "ImageWidth"
                | "ImageLength"
                | "BitsPerSample"
                | "Compression"
                | "PhotometricInterpretation"
                | "SamplesPerPixel"
                | "PlanarConfiguration"
                | "YCbCrSubSampling"
                | "YCbCrPositioning"
                | "XResolution"
                | "YResolution"
                | "ResolutionUnit"
                | "TransferFunction"
                | "WhitePoint"
                | "PrimaryChromaticities"
                | "YCbCrCoefficients"
                | "ReferenceBlackWhite"
        ),
        Some(NS_EXIF) => {
            local.starts_with("GPS")
                || matches!(
                    local,
                    "PixelXDimension"
                        | "PixelYDimension"
                        | "ColorSpace"
                        | "Gamma"
                        | "ComponentsConfiguration"
                        | "CompressedBitsPerPixel"
                        | "FocalPlaneXResolution"
                        | "FocalPlaneYResolution"
                        | "FocalPlaneResolutionUnit"
                        | "BodySerialNumber"
                        | "LensSerialNumber"
                )
        }
        Some(NS_EXIF_EX) => matches!(
            local,
            "BodySerialNumber"
                | "LensSerialNumber"
                | "Gamma"
                | "InteroperabilityIndex"
                | "RelatedImageWidth"
                | "RelatedImageLength"
        ),
        Some(NS_AUX) => matches!(local, "SerialNumber" | "LensSerialNumber"),
        Some(NS_PHOTOSHOP) => {
            matches!(
                local,
                "ICCProfile" | "ColorMode" | "City" | "State" | "Country"
            )
        }
        Some(NS_XMP) => local == "Thumbnails",
        Some(NS_XMP_NOTE) => local == "HasExtendedXMP",
        Some(NS_DC) => local.eq_ignore_ascii_case("format"),
        Some(NS_IPTC_CORE) => matches!(local, "Location" | "CountryCode"),
        Some(NS_IPTC_EXT) => matches!(
            local,
            "RegionBoundary"
                | "ImageRegion"
                | "LocationCreated"
                | "LocationShown"
                | "Sublocation"
                | "City"
                | "ProvinceState"
                | "CountryName"
                | "CountryCode"
                | "WorldRegion"
                | "LocationId"
                | "LocationName"
                | "GPSAltitude"
                | "GPSLatitude"
                | "GPSLongitude"
        ),
        Some(
            NS_CRS | NS_HDRGM | NS_GCONTAINER | NS_GIMAGE | NS_GPANO | NS_MWG_RS | NS_XMP_GIMG,
        ) => true,
        _ => false,
    }
}

fn is_rights_xmp_property(ns: Option<&str>, local: &str) -> bool {
    match ns {
        Some(NS_DC) => matches!(local, "rights" | "creator" | "contributor" | "publisher"),
        Some(NS_XMP_RIGHTS | NS_PLUS | NS_CC) => true,
        Some(NS_PHOTOSHOP) => matches!(local, "Credit" | "Source" | "AuthorsPosition"),
        Some(NS_IPTC_CORE) => matches!(
            local,
            "CreatorContactInfo" | "IntellectualGenre" | "RightsUsageTerms"
        ),
        Some(NS_IPTC_EXT) => matches!(local, "DigitalSourceType" | "CreditLine"),
        _ => false,
    }
}

fn is_creator_contact_field(ns: Option<&str>, local: &str) -> bool {
    ns == Some(NS_IPTC_CORE)
        && matches!(
            local,
            "CiAdrCity"
                | "CiAdrCtry"
                | "CiAdrExtadr"
                | "CiAdrPcode"
                | "CiAdrRegion"
                | "CiEmailWork"
                | "CiTelWork"
                | "CiUrlWork"
        )
}

fn is_rdf_structural_element(ns: Option<&str>, local: &str) -> bool {
    ns == Some(NS_RDF)
        && matches!(
            local,
            "Seq" | "Bag" | "Alt" | "li" | "Description" | "value" | "type"
        )
}

fn is_rdf_structural_attr(ns: Option<&str>, local: &str) -> bool {
    (ns == Some(NS_RDF)
        && matches!(
            local,
            "parseType" | "resource" | "about" | "nodeID" | "datatype"
        ))
        || (ns == Some(NS_XML) && local == "lang")
}

fn should_keep_xmp_property(ns: Option<&str>, local: &str, policy: MetadataPolicy) -> bool {
    if is_forbidden_xmp_property(ns, local) {
        return false;
    }
    match policy {
        MetadataPolicy::DropAll => false,
        MetadataPolicy::RightsOnly => is_rights_xmp_property(ns, local),
        MetadataPolicy::KeepSafe => true,
    }
}

fn should_keep_nested_element(
    ns: Option<&str>,
    local: &str,
    policy: MetadataPolicy,
    in_creator_contact_info: bool,
) -> bool {
    if is_forbidden_xmp_property(ns, local) {
        return false;
    }
    match policy {
        MetadataPolicy::DropAll => false,
        MetadataPolicy::KeepSafe => true,
        MetadataPolicy::RightsOnly => {
            is_rdf_structural_element(ns, local)
                || is_rights_xmp_property(ns, local)
                || (in_creator_contact_info && is_creator_contact_field(ns, local))
        }
    }
}

fn should_keep_nested_attr(
    ns: Option<&str>,
    local: &str,
    policy: MetadataPolicy,
    in_creator_contact_info: bool,
) -> bool {
    if is_forbidden_xmp_property(ns, local) {
        return false;
    }
    match policy {
        MetadataPolicy::DropAll => false,
        MetadataPolicy::KeepSafe => true,
        MetadataPolicy::RightsOnly => {
            is_rdf_structural_attr(ns, local)
                || is_rights_xmp_property(ns, local)
                || (in_creator_contact_info && is_creator_contact_field(ns, local))
        }
    }
}

struct RdfRootLookup<'a> {
    rdf: Option<(&'a XmlElement, NsScope<'a, 'a>)>,
    has_unpreserved_siblings: bool,
}

/// Locate the unique `rdf:RDF` subtree in the XMP document.
///
/// Fails closed if more than one `rdf:RDF` element exists (ISO 16684-1 §7.3.3),
/// and reports `has_unpreserved_siblings` whenever non-`rdf:RDF` sibling
/// elements or non-whitespace text sit outside the `rdf:RDF` subtree so
/// ADR-0042 never silently drops content.
fn find_rdf_root<'a>(
    elem: &'a XmlElement,
    parent_ns: &NsScope<'_, 'a>,
) -> Result<RdfRootLookup<'a>, Error> {
    fn walk<'a>(
        elem: &'a XmlElement,
        parent_ns: &NsScope<'_, 'a>,
        found: &mut Option<(&'a XmlElement, NsScope<'a, 'a>)>,
        has_extra: &mut bool,
    ) -> Result<bool, Error> {
        let scope = push_ns_scope(parent_ns, elem)?;
        let expanded = resolve_elem_expanded(&elem.name, &scope)?;
        if expanded.ns == Some(NS_RDF) && expanded.local == "RDF" {
            if found.is_some() {
                return Err(Error::MalformedMetadata(
                    "XMP packet contains multiple rdf:RDF roots",
                ));
            }
            *found = Some((elem, scope.flatten()));
            return Ok(true);
        }
        let mut contains_rdf = false;
        for child in &elem.children {
            match child {
                XmlNode::Element(child_elem) => {
                    if walk(child_elem, &scope, found, has_extra)? {
                        contains_rdf = true;
                    } else {
                        *has_extra = true;
                    }
                }
                XmlNode::Text(t) => *has_extra |= !is_xml_whitespace(t),
            }
        }
        Ok(contains_rdf)
    }

    let mut found = None;
    let mut has_extra = false;
    let _ = walk(elem, parent_ns, &mut found, &mut has_extra)?;
    Ok(RdfRootLookup {
        rdf: found,
        has_unpreserved_siblings: has_extra,
    })
}

/// Whether `text` holds nothing but XML white space (XML 1.0 §2.3 `S`). Unlike
/// `str::trim`, this treats other Unicode spaces, such as U+00A0, as content.
fn is_xml_whitespace(text: &str) -> bool {
    text.bytes()
        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
}

fn is_xmlns_attr(name: &str) -> bool {
    name == "xmlns" || name.starts_with("xmlns:")
}

/// Recursively sanitize a kept XMP property and its descendants, enforcing both
/// the common forbidden-property set and `policy` (so `RightsOnly` strips
/// disallowed properties even inside nested `<rdf:Description>` or structs),
/// while preserving resolved [`ExpandedName`] identities.
fn sanitize_kept_subtree<'a>(
    elem: &'a XmlElement,
    parent_ns: &NsScope<'_, 'a>,
    policy: MetadataPolicy,
    in_creator_contact_info: bool,
    is_top_level_property: bool,
    dropped_any: &mut bool,
) -> Result<Option<SanitizedElement<'a>>, Error> {
    let scope = push_ns_scope(parent_ns, elem)?;
    let elem_name = resolve_elem_expanded(&elem.name, &scope)?;
    let elem_ns = elem_name.ns;
    if !is_top_level_property
        && !should_keep_nested_element(elem_ns, elem_name.local, policy, in_creator_contact_info)
    {
        *dropped_any = true;
        return Ok(None);
    }

    let next_contact_ctx = in_creator_contact_info
        || (elem_ns == Some(NS_IPTC_CORE) && elem_name.local == "CreatorContactInfo");

    let mut had_meaningful_content = false;
    let mut kept_attrs = Vec::new();
    for (k, v) in &elem.attrs {
        if is_xmlns_attr(k) {
            continue;
        }
        let attr_name = resolve_attr_expanded(k, &scope)?;
        let attr_ns = attr_name.ns;
        if !is_rdf_structural_attr(attr_ns, attr_name.local) {
            had_meaningful_content = true;
        }
        if should_keep_nested_attr(attr_ns, attr_name.local, policy, next_contact_ctx) {
            kept_attrs.push((attr_name, v.clone()));
        } else {
            *dropped_any = true;
        }
    }

    let mut kept_children = Vec::new();
    for child in &elem.children {
        match child {
            XmlNode::Text(t) => {
                had_meaningful_content |= !is_xml_whitespace(t);
                kept_children.push(SanitizedNode::Text(t.clone()));
            }
            XmlNode::Element(child_elem) => {
                had_meaningful_content = true;
                if let Some(sanitized) = sanitize_kept_subtree(
                    child_elem,
                    &scope,
                    policy,
                    next_contact_ctx,
                    false,
                    dropped_any,
                )? {
                    kept_children.push(SanitizedNode::Element(sanitized));
                }
            }
        }
    }

    // If stripping disallowed descendants left a non-empty container/property
    // with no kept payload (no non-structural attrs, no rdf:resource, and no
    // kept children), drop the empty shell too.
    let has_kept_payload = !kept_children.is_empty()
        || kept_attrs.iter().any(|(n, _)| {
            let ns = n.ns;
            !is_rdf_structural_attr(ns, n.local) || (ns == Some(NS_RDF) && n.local == "resource")
        });
    if had_meaningful_content && !has_kept_payload {
        return Ok(None);
    }

    Ok(Some(SanitizedElement {
        name: elem_name,
        attrs: kept_attrs,
        children: kept_children,
    }))
}

fn sanitize_rdf_description<'a>(
    desc: &'a XmlElement,
    rdf_scope: &NsScope<'_, 'a>,
    policy: MetadataPolicy,
    existing_props: &mut BTreeSet<(&'a str, &'a str)>,
    dropped_any: &mut bool,
) -> Result<Option<SanitizedElement<'a>>, Error> {
    let desc_scope = push_ns_scope(rdf_scope, desc)?;
    let desc_name = resolve_elem_expanded(&desc.name, &desc_scope)?;
    if desc_name.ns != Some(NS_RDF) || desc_name.local != "Description" {
        *dropped_any = true;
        return Ok(None);
    }

    let mut kept_attrs: Vec<(ExpandedName<'a>, String)> = Vec::new();
    let mut rdf_about: Option<String> = None;

    for (k, v) in &desc.attrs {
        if is_xmlns_attr(k) {
            continue;
        }
        let attr_name = resolve_attr_expanded(k, &desc_scope)?;
        let attr_ns = attr_name.ns;
        if attr_ns == Some(NS_RDF) && attr_name.local == "about" {
            rdf_about = Some(v.clone());
            continue;
        }
        if should_keep_xmp_property(attr_ns, attr_name.local, policy) {
            if let Some(u) = attr_ns {
                existing_props.insert((attr_name.local, u));
            }
            kept_attrs.push((attr_name, v.clone()));
        } else {
            *dropped_any = true;
        }
    }

    let mut kept_children: Vec<SanitizedNode> = Vec::new();
    for prop_node in &desc.children {
        let prop = match prop_node {
            XmlNode::Element(prop) => prop,
            XmlNode::Text(t) => {
                // Character data between properties belongs to none of them.
                *dropped_any |= !is_xml_whitespace(t);
                continue;
            }
        };
        let prop_scope = push_ns_scope(&desc_scope, prop)?;
        let prop_name = resolve_elem_expanded(&prop.name, &prop_scope)?;
        let prop_ns = prop_name.ns;
        if should_keep_xmp_property(prop_ns, prop_name.local, policy) {
            if let Some(sanitized) =
                sanitize_kept_subtree(prop, &desc_scope, policy, false, true, dropped_any)?
            {
                if let Some(u) = prop_ns {
                    existing_props.insert((prop_name.local, u));
                }
                kept_children.push(SanitizedNode::Element(sanitized));
            }
        } else {
            *dropped_any = true;
        }
    }

    if kept_attrs.is_empty() && kept_children.is_empty() {
        return Ok(None);
    }

    let mut final_attrs = Vec::with_capacity(kept_attrs.len() + 1);
    final_attrs.push((
        ExpandedName::namespaced(NS_RDF, "about", Some("rdf")),
        rdf_about.unwrap_or_default(),
    ));
    final_attrs.extend(kept_attrs);
    Ok(Some(SanitizedElement {
        name: ExpandedName::namespaced(NS_RDF, "Description", Some("rdf")),
        attrs: final_attrs,
        children: kept_children,
    }))
}

fn sanitize_xmp(
    raw: &[u8],
    iptc: &IptcAttribution,
    policy: MetadataPolicy,
) -> Result<SanitizedXmp, Error> {
    if raw.len() > MAX_INPUT_XMP_BYTES {
        return Err(Error::MetadataInputLimitExceeded {
            kind: "XMP",
            bytes: raw.len(),
            limit: MAX_INPUT_XMP_BYTES,
        });
    }
    // Trim trailing NUL padding written by some legacy tools (e.g.,
    // `paris_xmp_trailing_null.jpg`). Interior NULs remain rejected below.
    let mut trimmed = raw;
    while trimmed.last() == Some(&0) {
        trimmed = &trimmed[..trimmed.len() - 1];
    }
    let text =
        std::str::from_utf8(trimmed).map_err(|_| Error::MalformedMetadata("XMP is not UTF-8"))?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    if text.chars().any(|c| !is_valid_xml_char(c)) {
        return Err(Error::MalformedMetadata(
            "XMP contains invalid XML characters",
        ));
    }

    let normalized = normalize_xml_line_endings(text);
    let mut parser = XmlParser::new(&normalized);
    let root = parser.parse_document()?;

    let root_ns = NsScope::default();
    let mut rdf_root_count = 0_usize;
    validate_xml_namespaces(&root, &root_ns, &mut rdf_root_count)?;
    let lookup = find_rdf_root(&root, &root_ns)?;
    let Some((rdf_elem, rdf_scope)) = lookup.rdf else {
        return Err(Error::MalformedMetadata("XMP packet lacks rdf:RDF root"));
    };

    let mut dropped_any = lookup.has_unpreserved_siblings;
    let mut descriptions: Vec<SanitizedElement> = Vec::new();
    // Kept properties as (local name, namespace URI).
    let mut existing_props: BTreeSet<(&str, &str)> = BTreeSet::new();

    for child in &rdf_elem.children {
        match child {
            XmlNode::Element(desc) => descriptions.extend(sanitize_rdf_description(
                desc,
                &rdf_scope,
                policy,
                &mut existing_props,
                &mut dropped_any,
            )?),
            XmlNode::Text(t) => dropped_any |= !is_xml_whitespace(t),
        }
    }

    // Merge missing IPTC-IIM attribution fields into XMP if present.
    if !iptc.is_empty() {
        merge_iptc_into_descriptions(iptc, &existing_props, &mut descriptions);
    }

    if descriptions.is_empty() {
        return Ok(SanitizedXmp {
            bytes: None,
            dropped_any,
        });
    }

    let bytes = serialize_xmp(&descriptions)?;
    Ok(SanitizedXmp {
        bytes: Some(bytes),
        dropped_any,
    })
}

fn build_xmp_from_iptc(iptc: &IptcAttribution) -> Result<Option<Vec<u8>>, Error> {
    if iptc.is_empty() {
        return Ok(None);
    }
    let mut descriptions = Vec::new();
    let existing = BTreeSet::new();
    merge_iptc_into_descriptions(iptc, &existing, &mut descriptions);
    if descriptions.is_empty() {
        return Ok(None);
    }
    Ok(Some(serialize_xmp(&descriptions)?))
}

fn make_rdf_alt_element<'a>(name: ExpandedName<'a>, text: &str) -> SanitizedElement<'a> {
    SanitizedElement {
        name,
        attrs: Vec::new(),
        children: vec![SanitizedNode::Element(SanitizedElement {
            name: ExpandedName::namespaced(NS_RDF, "Alt", Some("rdf")),
            attrs: Vec::new(),
            children: vec![SanitizedNode::Element(SanitizedElement {
                name: ExpandedName::namespaced(NS_RDF, "li", Some("rdf")),
                attrs: vec![(
                    ExpandedName::namespaced(NS_XML, "lang", Some("xml")),
                    "x-default".to_owned(),
                )],
                children: vec![SanitizedNode::Text(text.to_owned())],
            })],
        })],
    }
}

fn make_rdf_seq_element<'a>(name: ExpandedName<'a>, items: &[String]) -> SanitizedElement<'a> {
    SanitizedElement {
        name,
        attrs: Vec::new(),
        children: vec![SanitizedNode::Element(SanitizedElement {
            name: ExpandedName::namespaced(NS_RDF, "Seq", Some("rdf")),
            attrs: Vec::new(),
            children: items
                .iter()
                .map(|item| {
                    SanitizedNode::Element(SanitizedElement {
                        name: ExpandedName::namespaced(NS_RDF, "li", Some("rdf")),
                        attrs: Vec::new(),
                        children: vec![SanitizedNode::Text(item.clone())],
                    })
                })
                .collect(),
        })],
    }
}

fn merge_iptc_into_descriptions(
    iptc: &IptcAttribution,
    existing: &BTreeSet<(&str, &str)>,
    descriptions: &mut Vec<SanitizedElement<'_>>,
) {
    let mut added_children = Vec::new();
    let mut added_attrs = Vec::new();

    if !iptc.creators.is_empty() && !existing.contains(&("creator", NS_DC)) {
        added_children.push(SanitizedNode::Element(make_rdf_seq_element(
            ExpandedName::namespaced(NS_DC, "creator", Some("dc")),
            &iptc.creators,
        )));
    }
    if let Some(rights) = &iptc.rights
        && !existing.contains(&("rights", NS_DC))
    {
        added_children.push(SanitizedNode::Element(make_rdf_alt_element(
            ExpandedName::namespaced(NS_DC, "rights", Some("dc")),
            rights,
        )));
    }
    if let Some(credit) = &iptc.credit
        && !existing.contains(&("Credit", NS_PHOTOSHOP))
    {
        added_attrs.push((
            ExpandedName::namespaced(NS_PHOTOSHOP, "Credit", Some("photoshop")),
            credit.clone(),
        ));
    }
    if let Some(source) = &iptc.source
        && !existing.contains(&("Source", NS_PHOTOSHOP))
    {
        added_attrs.push((
            ExpandedName::namespaced(NS_PHOTOSHOP, "Source", Some("photoshop")),
            source.clone(),
        ));
    }
    if let Some(title) = &iptc.title
        && !existing.contains(&("title", NS_DC))
    {
        added_children.push(SanitizedNode::Element(make_rdf_alt_element(
            ExpandedName::namespaced(NS_DC, "title", Some("dc")),
            title,
        )));
    }
    if let Some(description) = &iptc.description
        && !existing.contains(&("description", NS_DC))
    {
        added_children.push(SanitizedNode::Element(make_rdf_alt_element(
            ExpandedName::namespaced(NS_DC, "description", Some("dc")),
            description,
        )));
    }

    if added_children.is_empty() && added_attrs.is_empty() {
        return;
    }

    if let Some(first) = descriptions.first_mut() {
        first.attrs.extend(added_attrs);
        first.children.extend(added_children);
    } else {
        let mut attrs = Vec::with_capacity(added_attrs.len() + 1);
        attrs.push((
            ExpandedName::namespaced(NS_RDF, "about", Some("rdf")),
            String::new(),
        ));
        attrs.extend(added_attrs);
        descriptions.push(SanitizedElement {
            name: ExpandedName::namespaced(NS_RDF, "Description", Some("rdf")),
            attrs,
            children: added_children,
        });
    }
}

/// Collision-free URI-to-prefix allocator for sanitized XMP serialization.
/// Every distinct non-reserved namespace URI receives its own unique explicit
/// prefix on `<rdf:RDF>`, preventing local rebindings or reserved-prefix
/// shadowing from altering expanded names on output.
struct PrefixAllocator<'a> {
    uri_to_prefix: BTreeMap<&'a str, String>,
    prefix_to_uri: BTreeMap<String, &'a str>,
    /// Lowest index not tried yet for a taken prefix, so that many URIs with the
    /// same preferred prefix do not count up from 1 each time.
    next_index: BTreeMap<&'a str, u32>,
}

impl<'a> PrefixAllocator<'a> {
    fn new() -> Self {
        let mut uri_to_prefix = BTreeMap::new();
        let mut prefix_to_uri = BTreeMap::new();
        for (prefix, uri) in [("xml", NS_XML), ("x", NS_X), ("rdf", NS_RDF)] {
            uri_to_prefix.insert(uri, prefix.to_owned());
            prefix_to_uri.insert(prefix.to_owned(), uri);
        }
        Self {
            uri_to_prefix,
            prefix_to_uri,
            next_index: BTreeMap::new(),
        }
    }

    fn assign(&mut self, name: &ExpandedName<'a>) {
        let Some(uri) = name.ns else {
            return;
        };
        if self.uri_to_prefix.contains_key(uri) {
            return;
        }
        let base = name
            .preferred_prefix
            .filter(|p| {
                !p.is_empty() && !matches!(*p, "xml" | "xmlns" | "x" | "rdf") && is_valid_ncname(p)
            })
            .unwrap_or("ns");
        let chosen = if self.prefix_to_uri.contains_key(base) {
            let idx = self.next_index.entry(base).or_insert(1);
            loop {
                let candidate = format!("{base}{idx}");
                *idx += 1;
                if !self.prefix_to_uri.contains_key(&candidate) {
                    break candidate;
                }
            }
        } else {
            base.to_owned()
        };
        self.uri_to_prefix.insert(uri, chosen.clone());
        self.prefix_to_uri.insert(chosen, uri);
    }

    fn collect_element(&mut self, elem: &SanitizedElement<'a>) {
        self.assign(&elem.name);
        for (attr_name, _) in &elem.attrs {
            self.assign(attr_name);
        }
        for child in &elem.children {
            if let SanitizedNode::Element(child_elem) = child {
                self.collect_element(child_elem);
            }
        }
    }

    fn format_qname(&self, name: &ExpandedName<'_>, out: &mut String) {
        if let Some(uri) = name.ns {
            let prefix = self
                .uri_to_prefix
                .get(uri)
                .expect("namespace URI assigned before serialization");
            out.push_str(prefix);
            out.push(':');
        }
        out.push_str(name.local);
    }
}

fn validate_serialized_xmp_limits(descriptions: &[SanitizedElement<'_>]) -> Result<(), Error> {
    fn walk(elem: &SanitizedElement<'_>, depth: usize, count: &mut usize) -> Result<(), Error> {
        if depth >= MAX_XML_DEPTH {
            return Err(Error::MalformedMetadata(
                "XMP XML exceeds maximum nesting depth",
            ));
        }
        *count += 1;
        if *count > MAX_XML_NODES {
            return Err(Error::MalformedMetadata(
                "XMP XML exceeds maximum element count",
            ));
        }
        for child in &elem.children {
            if let SanitizedNode::Element(child_elem) = child {
                walk(child_elem, depth + 1, count)?;
            }
        }
        Ok(())
    }

    // Account for the emitted `<x:xmpmeta>` (depth 0) and `<rdf:RDF>` (depth 1) wrappers.
    let mut count = 2_usize;
    for desc in descriptions {
        walk(desc, 2, &mut count)?;
    }
    Ok(())
}

fn serialize_xmp(descriptions: &[SanitizedElement<'_>]) -> Result<Vec<u8>, Error> {
    validate_serialized_xmp_limits(descriptions)?;
    let mut prefixes = PrefixAllocator::new();
    for desc in descriptions {
        prefixes.collect_element(desc);
    }

    let mut out = String::with_capacity(512);
    out.push_str("<x:xmpmeta xmlns:x=\"");
    out.push_str(NS_X);
    out.push_str("\"><rdf:RDF xmlns:rdf=\"");
    out.push_str(NS_RDF);
    out.push('"');
    for (prefix, uri) in &prefixes.prefix_to_uri {
        if matches!(prefix.as_str(), "xml" | "x" | "rdf") {
            continue;
        }
        out.push_str(" xmlns:");
        out.push_str(prefix);
        out.push_str("=\"");
        escape_xml_attr(uri, &mut out);
        out.push('"');
    }
    out.push('>');
    for desc in descriptions {
        serialize_element(desc, &prefixes, &mut out);
        if out.len() > MAX_OUTPUT_XMP_BYTES {
            return Err(Error::OutputLimitExceeded {
                needed: out.len(),
                limit: MAX_OUTPUT_XMP_BYTES,
            });
        }
    }
    out.push_str("</rdf:RDF></x:xmpmeta>");
    if out.len() > MAX_OUTPUT_XMP_BYTES {
        return Err(Error::OutputLimitExceeded {
            needed: out.len(),
            limit: MAX_OUTPUT_XMP_BYTES,
        });
    }
    Ok(out.into_bytes())
}

fn serialize_element(
    elem: &SanitizedElement<'_>,
    prefixes: &PrefixAllocator<'_>,
    out: &mut String,
) {
    out.push('<');
    prefixes.format_qname(&elem.name, out);
    for (k, v) in &elem.attrs {
        out.push(' ');
        prefixes.format_qname(k, out);
        out.push_str("=\"");
        escape_xml_attr(v, out);
        out.push('"');
    }
    if elem.children.is_empty() {
        out.push_str("/>");
    } else {
        out.push('>');
        for child in &elem.children {
            match child {
                SanitizedNode::Text(t) => escape_xml_text(t, out),
                SanitizedNode::Element(e) => serialize_element(e, prefixes, out),
            }
        }
        out.push_str("</");
        prefixes.format_qname(&elem.name, out);
        out.push('>');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put16(out: &mut Vec<u8>, little: bool, v: u16) {
        out.extend_from_slice(&if little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        });
    }

    fn put32(out: &mut Vec<u8>, little: bool, v: u32) {
        out.extend_from_slice(&if little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        });
    }

    fn build_tiff(
        little: bool,
        ifd0_tags: &[(u16, u16, u32, &[u8])],
        exif_tags: &[(u16, u16, u32, &[u8])],
        with_fake_ifd1: bool,
    ) -> Vec<u8> {
        let mut entries0: Vec<TiffEntry> = ifd0_tags
            .iter()
            .map(|&(tag, field_type, count, val)| TiffEntry {
                tag,
                field_type,
                count,
                value: val.to_vec(),
            })
            .collect();
        entries0.sort_by_key(|e| e.tag);
        let mut entries_sub: Vec<TiffEntry> = exif_tags
            .iter()
            .map(|&(tag, field_type, count, val)| TiffEntry {
                tag,
                field_type,
                count,
                value: val.to_vec(),
            })
            .collect();
        entries_sub.sort_by_key(|e| e.tag);
        let bo = ByteOrder { little };
        let mut tiff = serialize_tiff(bo, &entries0, &entries_sub).unwrap();
        if with_fake_ifd1 {
            // Patch IFD0's next_ifd_offset to point to a 1-entry IFD1 at EOF.
            let next_ifd_pos = 8 + 2 + (entries0.len() + usize::from(!entries_sub.is_empty())) * 12;
            let ifd1_off = u32::try_from(tiff.len()).unwrap();
            bo.write_u32(&mut tiff[next_ifd_pos..next_ifd_pos + 4], ifd1_off);
            put16(&mut tiff, little, 1);
            put16(&mut tiff, little, 0x0201); // JPEGInterchangeFormat
            put16(&mut tiff, little, 4);
            put32(&mut tiff, little, 1);
            put32(&mut tiff, little, 0);
            put32(&mut tiff, little, 0);
        }
        tiff
    }

    fn list_tiff_tags(tiff: &[u8]) -> (Vec<u16>, Vec<u16>, u32) {
        let bo = ByteOrder {
            little: &tiff[..2] == b"II",
        };
        let ifd0_off = bo.u32(tiff[4..8].try_into().unwrap()) as usize;
        let cnt0 = bo.u16(tiff[ifd0_off..ifd0_off + 2].try_into().unwrap()) as usize;
        let mut tags0 = Vec::new();
        let mut sub_off = None;
        for i in 0..cnt0 {
            let p = ifd0_off + 2 + i * 12;
            let tag = bo.u16(tiff[p..p + 2].try_into().unwrap());
            tags0.push(tag);
            if tag == TAG_EXIF_IFD_POINTER {
                sub_off = Some(bo.u32(tiff[p + 8..p + 12].try_into().unwrap()) as usize);
            }
        }
        let next_pos = ifd0_off + 2 + cnt0 * 12;
        let next_ifd = bo.u32(tiff[next_pos..next_pos + 4].try_into().unwrap());
        let mut tags_sub = Vec::new();
        if let Some(off) = sub_off {
            let cnt = bo.u16(tiff[off..off + 2].try_into().unwrap()) as usize;
            for i in 0..cnt {
                let p = off + 2 + i * 12;
                tags_sub.push(bo.u16(tiff[p..p + 2].try_into().unwrap()));
            }
        }
        (tags0, tags_sub, next_ifd)
    }

    #[test]
    fn exif_rights_only_keeps_only_artist_and_copyright_and_strips_orientation_and_ifd1() {
        let orient6 = 6_u16.to_le_bytes();
        let width = 4000_u32.to_le_bytes();
        let cs = 1_u16.to_le_bytes();
        let iso = 100_u16.to_le_bytes();
        let tiff = build_tiff(
            true,
            &[
                (0x0100, 4, 1, &width),
                (0x010F, 2, 6, b"Canon\0"),
                (0x0112, 3, 1, &orient6),
                (0x013B, 2, 9, b"Jane Doe\0"),
                (0x8298, 2, 15, b"Copyright 2026\0"),
            ],
            &[
                (0x8827, 3, 1, &iso),
                (0x927C, 7, 10, b"MAKERNOTE!"),
                (0xA001, 3, 1, &cs),
                (0xA002, 4, 1, &width),
            ],
            true,
        );

        let rights = sanitize_metadata(
            Some(&tiff),
            None,
            None,
            false,
            false,
            false,
            MetadataPolicy::RightsOnly,
        )
        .unwrap();
        assert!(rights.exif_dropped_fields);
        let out = rights.exif.as_ref().unwrap();
        let (tags0, tags_sub, next_ifd) = list_tiff_tags(out);
        assert_eq!(tags0, vec![0x013B, 0x8298]);
        assert_eq!(tags_sub, [] as [u16; 0]);
        assert_eq!(next_ifd, 0);
        #[cfg(any(feature = "jpeg-read", feature = "webp-read", feature = "png-read"))]
        assert_eq!(crate::codecs::exif::orientation(out), Ok(None));

        // Re-sanitizing already-sanitized EXIF reports zero dropped fields.
        let roundtrip = sanitize_metadata(
            Some(out),
            None,
            None,
            false,
            false,
            false,
            MetadataPolicy::RightsOnly,
        )
        .unwrap();
        assert!(!roundtrip.exif_dropped_fields);
        assert_eq!(roundtrip.exif.as_deref(), Some(out.as_slice()));
    }

    #[test]
    fn exif_keep_safe_preserves_camera_tags_and_strips_conflicting_tags_in_both_endiannesses() {
        for little in [true, false] {
            let orient8 = if little {
                8_u16.to_le_bytes()
            } else {
                8_u16.to_be_bytes()
            };
            let dim = if little {
                3024_u32.to_le_bytes()
            } else {
                3024_u32.to_be_bytes()
            };
            let iso = if little {
                400_u16.to_le_bytes()
            } else {
                400_u16.to_be_bytes()
            };
            let cs = if little {
                1_u16.to_le_bytes()
            } else {
                1_u16.to_be_bytes()
            };
            let tiff = build_tiff(
                little,
                &[
                    (0x0100, 4, 1, &dim),
                    (0x0101, 4, 1, &dim),
                    (0x010F, 2, 6, b"Leica\0"),
                    (0x0110, 2, 4, b"M11\0"),
                    (0x0112, 3, 1, &orient8),
                    (0x013B, 2, 6, b"Alice\0"),
                    (0x8773, 7, 4, b"ICC!"),
                ],
                &[
                    (0x8827, 3, 1, &iso),
                    (0x9003, 2, 20, b"2026:12:20 10:00:00\0"),
                    (0x927C, 7, 8, b"SECRET!!"),
                    (0xA001, 3, 1, &cs),
                    (0xA002, 4, 1, &dim),
                    (0xA003, 4, 1, &dim),
                    (0xA431, 2, 7, b"SN1234\0"),
                    (0xA434, 2, 14, b"Summilux 50mm\0"),
                ],
                true,
            );

            let safe = sanitize_metadata(
                Some(&tiff),
                None,
                None,
                false,
                false,
                false,
                MetadataPolicy::KeepSafe,
            )
            .unwrap();
            assert!(safe.exif_dropped_fields);
            let out = safe.exif.as_ref().unwrap();
            let (tags0, tags_sub, next_ifd) = list_tiff_tags(out);
            assert_eq!(tags0, vec![0x010F, 0x0110, 0x013B, TAG_EXIF_IFD_POINTER]);
            assert_eq!(tags_sub, vec![0x8827, 0x9003, 0xA434]);
            assert_eq!(next_ifd, 0);
            #[cfg(any(feature = "jpeg-read", feature = "webp-read", feature = "png-read"))]
            assert_eq!(crate::codecs::exif::orientation(out), Ok(None));

            // Re-sanitizing reports zero dropped fields and identical bytes.
            let again = sanitize_metadata(
                Some(out),
                None,
                None,
                false,
                false,
                false,
                MetadataPolicy::KeepSafe,
            )
            .unwrap();
            assert!(!again.exif_dropped_fields);
            assert_eq!(again.exif.as_deref(), Some(out.as_slice()));
        }
    }

    #[test]
    fn exif_malformed_and_cyclic_inputs_fail_closed() {
        assert!(matches!(
            sanitize_exif(b"BAD", MetadataPolicy::KeepSafe),
            Err(Error::MalformedMetadata(_))
        ));
        // Cyclic ExifIFD pointer pointing back to IFD0 (offset 8).
        let mut cyclic = b"II".to_vec();
        put16(&mut cyclic, true, 42);
        put32(&mut cyclic, true, 8);
        put16(&mut cyclic, true, 1);
        put16(&mut cyclic, true, TAG_EXIF_IFD_POINTER);
        put16(&mut cyclic, true, 4);
        put32(&mut cyclic, true, 1);
        put32(&mut cyclic, true, 8);
        put32(&mut cyclic, true, 0);
        assert!(matches!(
            sanitize_exif(&cyclic, MetadataPolicy::KeepSafe),
            Err(Error::MalformedMetadata(_))
        ));
        // Input cap enforcement.
        let oversized = vec![0_u8; MAX_INPUT_EXIF_BYTES + 1];
        assert!(matches!(
            sanitize_exif(&oversized, MetadataPolicy::KeepSafe),
            Err(Error::MetadataInputLimitExceeded { kind: "EXIF", .. })
        ));
    }

    #[test]
    fn xmp_sanitizer_strips_conflicting_tags_even_under_aliased_prefixes() {
        let xmp = br#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:t="http://ns.adobe.com/tiff/1.0/"
      xmlns:e="http://ns.adobe.com/exif/1.0/"
      xmlns:ps="http://ns.adobe.com/photoshop/1.0/"
      xmlns:cam="http://ns.adobe.com/camera-raw-settings/1.0/"
      xmlns:dc="http://purl.org/dc/elements/1.1/"
      xmlns:xmpRights="http://ns.adobe.com/xap/1.0/rights/"
      t:Orientation="6"
      t:ImageWidth="4000"
      e:PixelXDimension="4000"
      e:GPSLatitude="48,51.4N"
      ps:ICCProfile="Display P3"
      ps:Credit="Studio Alpha"
      cam:CropTop="0.1"
      dc:format="image/jpeg"
      xmpRights:Marked="True">
      <dc:rights><rdf:Alt><rdf:li xml:lang="x-default">All Rights Reserved</rdf:li></rdf:Alt></dc:rights>
      <dc:title><rdf:Alt><rdf:li xml:lang="x-default">Sunset</rdf:li></rdf:Alt></dc:title>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#;

        let rights = sanitize_metadata(
            None,
            Some(xmp),
            None,
            false,
            false,
            false,
            MetadataPolicy::RightsOnly,
        )
        .unwrap();
        assert!(rights.xmp_dropped_fields);
        let rights_str = std::str::from_utf8(rights.xmp.as_ref().unwrap()).unwrap();
        assert!(rights_str.contains("Studio Alpha"));
        assert!(rights_str.contains("All Rights Reserved"));
        assert!(rights_str.contains("Marked=\"True\""));
        assert!(!rights_str.contains("Sunset"));
        assert!(!rights_str.contains("Orientation"));
        assert!(!rights_str.contains("ImageWidth"));
        assert!(!rights_str.contains("PixelXDimension"));
        assert!(!rights_str.contains("GPSLatitude"));
        assert!(!rights_str.contains("ICCProfile"));
        assert!(!rights_str.contains("CropTop"));
        assert!(!rights_str.contains("image/jpeg"));

        let safe = sanitize_metadata(
            None,
            Some(xmp),
            None,
            false,
            false,
            false,
            MetadataPolicy::KeepSafe,
        )
        .unwrap();
        assert!(safe.xmp_dropped_fields);
        let safe_str = std::str::from_utf8(safe.xmp.as_ref().unwrap()).unwrap();
        assert!(safe_str.contains("Sunset"));
        assert!(safe_str.contains("Studio Alpha"));
        assert!(!safe_str.contains("Orientation"));
        assert!(!safe_str.contains("GPSLatitude"));
        assert!(!safe_str.contains("CropTop"));
        assert!(!safe_str.contains("ICCProfile"));
        assert!(!safe_str.contains("image/jpeg"));

        // Re-sanitizing already-sanitized XMP drops zero fields.
        let again = sanitize_metadata(
            None,
            safe.xmp.as_deref(),
            None,
            false,
            false,
            false,
            MetadataPolicy::KeepSafe,
        )
        .unwrap();
        assert!(!again.xmp_dropped_fields);
    }

    #[test]
    fn xmp_rejects_doctype_and_deep_nesting() {
        let xxe = b"<!DOCTYPE foo [<!ENTITY xxe \"boom\">]><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>";
        assert!(matches!(
            sanitize_xmp(xxe, &IptcAttribution::default(), MetadataPolicy::KeepSafe),
            Err(Error::MalformedMetadata(_))
        ));

        let mut deep = String::from(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
        );
        for _ in 0..70 {
            deep.push_str("<a:b xmlns:a=\"urn:test\">");
        }
        for _ in 0..70 {
            deep.push_str("</a:b>");
        }
        deep.push_str("</rdf:RDF></x:xmpmeta>");
        assert!(matches!(
            sanitize_xmp(
                deep.as_bytes(),
                &IptcAttribution::default(),
                MetadataPolicy::KeepSafe
            ),
            Err(Error::MalformedMetadata(_))
        ));
    }

    #[test]
    fn iptc_iim_attribution_maps_into_xmp() {
        let mut iim = Vec::new();
        let mut push_ds = |rec: u8, ds: u8, val: &[u8]| {
            iim.push(0x1C);
            iim.push(rec);
            iim.push(ds);
            iim.extend_from_slice(&u16::try_from(val.len()).unwrap().to_be_bytes());
            iim.extend_from_slice(val);
        };
        push_ds(1, 90, b"\x1b%G");
        push_ds(2, 80, b"Ada Lovelace");
        push_ds(2, 110, b"Archive Credit");
        push_ds(2, 116, b"(c) 2026 Ada");
        push_ds(2, 120, b"Portrait caption");

        let mut app13 = b"Photoshop 3.0\08BIM".to_vec();
        app13.extend_from_slice(&0x0404_u16.to_be_bytes());
        app13.extend_from_slice(&[0, 0]); // empty Pascal name
        app13.extend_from_slice(&u32::try_from(iim.len()).unwrap().to_be_bytes());
        app13.extend_from_slice(&iim);

        let rights = sanitize_metadata(
            None,
            None,
            Some(&app13),
            false,
            false,
            false,
            MetadataPolicy::RightsOnly,
        )
        .unwrap();
        let rights_str = std::str::from_utf8(rights.xmp.as_ref().unwrap()).unwrap();
        assert!(rights_str.contains("Ada Lovelace"));
        assert!(rights_str.contains("Archive Credit"));
        assert!(rights_str.contains("(c) 2026 Ada"));
        assert!(!rights_str.contains("Portrait caption"));

        let safe = sanitize_metadata(
            None,
            None,
            Some(&app13),
            false,
            false,
            false,
            MetadataPolicy::KeepSafe,
        )
        .unwrap();
        let safe_str = std::str::from_utf8(safe.xmp.as_ref().unwrap()).unwrap();
        assert!(safe_str.contains("Portrait caption"));
    }

    /// Inputs within the byte and element limits whose cost once grew with the
    /// square of their size (issue #857): many URIs with one preferred prefix,
    /// many declarations in scope of many elements, and many IPTC creators. They
    /// took more than 100 seconds in a debug build and now take 0.3, so the
    /// deadline leaves room for a slow or busy machine.
    #[test]
    fn hostile_xmp_and_iptc_within_the_limits_stay_cheap() {
        use std::fmt::Write as _;

        fn packet(declarations: &str, body: &str) -> Vec<u8> {
            format!(
                "<x:xmpmeta xmlns:x=\"{NS_X}\"><rdf:RDF xmlns:rdf=\"{NS_RDF}\"{declarations}>\
                 {body}</rdf:RDF></x:xmpmeta>"
            )
            .into_bytes()
        }

        let started = std::time::Instant::now();
        let none = IptcAttribution::default();

        let mut body = String::from("<rdf:Description rdf:about=\"\">");
        for i in 0..7000 {
            write!(body, "<a:p xmlns:a=\"u{i}\"/>").unwrap();
        }
        body.push_str("</rdf:Description>");
        let out = sanitize_xmp(&packet("", &body), &none, MetadataPolicy::KeepSafe).unwrap();
        let xml = String::from_utf8(out.bytes.unwrap()).unwrap();
        // The first URI keeps the prefix, and every later one gets the next index.
        assert!(xml.contains(" xmlns:a=\"u0\" xmlns:a1=\"u1\""));
        assert!(xml.contains(" xmlns:a6999=\"u6999\"") && xml.contains("<a6999:p/>"));

        let mut declarations = String::new();
        for i in 0..40_000 {
            write!(declarations, " xmlns:n{i}=\"u\"").unwrap();
        }
        let elements = packet(&declarations, &"<rdf:li/>".repeat(8000));
        let out = sanitize_xmp(&elements, &none, MetadataPolicy::KeepSafe).unwrap();
        assert!(out.bytes.is_none() && out.dropped_any);

        let mut datasets = Vec::new();
        for i in 0..25_000 {
            datasets.extend_from_slice(&[0x1C, 2, 80, 0, 5]);
            datasets.extend_from_slice(format!("{i:05}").as_bytes());
        }
        let mut app13 = b"Photoshop 3.0\x008BIM\x04\x04\0\0".to_vec();
        app13.extend_from_slice(&u32::try_from(datasets.len()).unwrap().to_be_bytes());
        app13.extend_from_slice(&datasets);
        let iptc = parse_iptc_attribution(&app13, MetadataPolicy::RightsOnly).unwrap();
        assert_eq!(iptc.creators.len(), 25_000);

        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }

    fn collect_expanded_properties(
        elem: &XmlElement,
        parent_ns: &NsScope<'_, '_>,
        out: &mut Vec<(Option<String>, String)>,
    ) {
        let scope = push_ns_scope(parent_ns, elem).unwrap();
        let name = resolve_elem_expanded(&elem.name, &scope).unwrap();
        out.push((name.ns.map(str::to_owned), name.local.to_owned()));
        for (k, _) in &elem.attrs {
            if is_xmlns_attr(k) {
                continue;
            }
            let attr = resolve_attr_expanded(k, &scope).unwrap();
            out.push((attr.ns.map(str::to_owned), attr.local.to_owned()));
        }
        for child in &elem.children {
            if let XmlNode::Element(c) = child {
                collect_expanded_properties(c, &scope, out);
            }
        }
    }

    #[test]
    fn xmp_prefix_rebinding_preserves_expanded_names_and_never_creates_tiff_orientation() {
        // First Description binds `p` to NS_TIFF (with a safe property `p:Make`),
        // second Description rebinds `p` to a custom safe namespace and has
        // `p:Orientation="6"`, plus a third element rebinds `x` to a custom URI.
        // Flattening prefixes naively would turn `custom:Orientation` into
        // `tiff:Orientation`!
        let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about="" xmlns:p="http://ns.adobe.com/tiff/1.0/" p:Make="Leica"/>
    <rdf:Description rdf:about="" xmlns:p="https://example.com/custom/" p:Orientation="6">
      <x:CustomTag xmlns:x="https://example.com/x-shadow/">hello</x:CustomTag>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>"#;

        let safe = sanitize_metadata(
            None,
            Some(xmp),
            None,
            false,
            false,
            false,
            MetadataPolicy::KeepSafe,
        )
        .unwrap();
        let xml = std::str::from_utf8(safe.xmp.as_ref().unwrap()).unwrap();
        let mut parser = XmlParser::new(xml);
        let reparsed = parser.parse_document().unwrap();
        let mut expanded = Vec::new();
        collect_expanded_properties(&reparsed, &NsScope::default(), &mut expanded);

        assert!(expanded.contains(&(Some(NS_TIFF.to_owned()), "Make".to_owned())));
        assert!(expanded.contains(&(
            Some("https://example.com/custom/".to_owned()),
            "Orientation".to_owned()
        )));
        assert!(expanded.contains(&(
            Some("https://example.com/x-shadow/".to_owned()),
            "CustomTag".to_owned()
        )));
        assert!(
            !expanded.contains(&(Some(NS_TIFF.to_owned()), "Orientation".to_owned())),
            "prefix collision must never turn custom:Orientation into tiff:Orientation: {xml}"
        );
    }

    #[test]
    fn xmp_keep_safe_strips_serials_locations_panorama_and_extended_xmp_refs() {
        let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:aux="http://ns.adobe.com/exif/1.0/aux/"
      xmlns:exifEX="http://cipa.jp/exif/1.0/"
      xmlns:Iptc4xmpCore="http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/"
      xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/"
      xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/"
      xmlns:GPano="http://ns.google.com/photos/1.0/panorama/"
      xmlns:xmpNote="http://ns.adobe.com/xmp/note/"
      xmlns:dc="http://purl.org/dc/elements/1.1/"
      aux:SerialNumber="BODY-ATTR-123"
      aux:LensSerialNumber="LENS-ATTR-456"
      exifEX:BodySerialNumber="EX-BODY-789"
      Iptc4xmpCore:Location="Secret Alley"
      photoshop:City="Berlin"
      photoshop:Credit="Kept Credit"
      GPano:FullPanoWidthPixels="8000"
      xmpNote:HasExtendedXMP="0123456789ABCDEF0123456789ABCDEF">
      <aux:LensSerialNumber>LENS-ELEM-456</aux:LensSerialNumber>
      <exifEX:LensSerialNumber>EX-LENS-789</exifEX:LensSerialNumber>
      <Iptc4xmpExt:LocationCreated><rdf:Bag><rdf:li>Hidden Place</rdf:li></rdf:Bag></Iptc4xmpExt:LocationCreated>
      <Iptc4xmpExt:LocationShown><rdf:Bag><rdf:li>Shown Place</rdf:li></rdf:Bag></Iptc4xmpExt:LocationShown>
      <GPano:CroppedAreaImageWidthPixels>4000</GPano:CroppedAreaImageWidthPixels>
      <xmpNote:HasExtendedXMP>FEDCBA9876543210FEDCBA9876543210</xmpNote:HasExtendedXMP>
      <dc:title><rdf:Alt><rdf:li xml:lang="x-default">Kept Title</rdf:li></rdf:Alt></dc:title>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>"#;

        let safe = sanitize_metadata(
            None,
            Some(xmp),
            None,
            true,
            false,
            false,
            MetadataPolicy::KeepSafe,
        )
        .unwrap();
        assert!(safe.xmp_dropped_fields);
        let xml = std::str::from_utf8(safe.xmp.as_ref().unwrap()).unwrap();
        assert!(xml.contains("Kept Credit"));
        assert!(xml.contains("Kept Title"));
        for forbidden in [
            "BODY-ATTR-123",
            "LENS-ATTR-456",
            "LENS-ELEM-456",
            "EX-BODY-789",
            "EX-LENS-789",
            "Secret Alley",
            "Berlin",
            "Hidden Place",
            "Shown Place",
            "FullPanoWidthPixels",
            "CroppedAreaImageWidthPixels",
            "HasExtendedXMP",
        ] {
            assert!(
                !xml.contains(forbidden),
                "KeepSafe must strip {forbidden}, got: {xml}"
            );
        }
    }

    #[test]
    fn xmp_rights_only_filters_nested_descendants_recursively() {
        let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:dc="http://purl.org/dc/elements/1.1/"
      xmlns:exif="http://ns.adobe.com/exif/1.0/"
      xmlns:tiff="http://ns.adobe.com/tiff/1.0/"
      xmlns:Iptc4xmpCore="http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/">
      <dc:creator>
        <rdf:Seq>
          <rdf:li>Jane Doe</rdf:li>
          <rdf:li>
            <rdf:Description tiff:Make="SmuggledCam" exif:Model="SmuggledModel">
              <dc:description>SmuggledDesc</dc:description>
            </rdf:Description>
          </rdf:li>
        </rdf:Seq>
      </dc:creator>
      <Iptc4xmpCore:CreatorContactInfo rdf:parseType="Resource" Iptc4xmpCore:CiEmailWork="jane@example.com" tiff:Software="SmuggledSoft">
        <exif:FNumber>28/10</exif:FNumber>
      </Iptc4xmpCore:CreatorContactInfo>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>"#;

        let rights = sanitize_metadata(
            None,
            Some(xmp),
            None,
            false,
            false,
            false,
            MetadataPolicy::RightsOnly,
        )
        .unwrap();
        assert!(rights.xmp_dropped_fields);
        let xml = std::str::from_utf8(rights.xmp.as_ref().unwrap()).unwrap();
        assert!(xml.contains("Jane Doe"));
        assert!(xml.contains("jane@example.com"));
        for smuggled in [
            "SmuggledCam",
            "SmuggledModel",
            "SmuggledDesc",
            "SmuggledSoft",
            "FNumber",
        ] {
            assert!(
                !xml.contains(smuggled),
                "RightsOnly must recursively strip {smuggled}, got: {xml}"
            );
        }
    }

    #[test]
    fn exif_rejects_invalid_retained_tag_representations() {
        // 1. Numeric-typed Artist (LONG instead of ASCII).
        let num = 42_u32.to_le_bytes();
        let bad_artist_type = build_tiff(true, &[(0x013B, 4, 1, &num)], &[], false);
        assert!(matches!(
            sanitize_exif(&bad_artist_type, MetadataPolicy::RightsOnly),
            Err(Error::MalformedMetadata(_))
        ));

        // 2. Non-NUL-terminated Copyright ASCII string.
        let bad_copyright_nul = build_tiff(true, &[(0x8298, 2, 4, b"ABCD")], &[], false);
        assert!(matches!(
            sanitize_exif(&bad_copyright_nul, MetadataPolicy::RightsOnly),
            Err(Error::MalformedMetadata(_))
        ));

        // 3. Wrong count for FNumber (count=2 RATIONAL instead of count=1).
        let two_rationals = [0_u8; 16];
        let bad_fnumber = build_tiff(true, &[], &[(0x829D, 5, 2, &two_rationals)], false);
        assert!(matches!(
            sanitize_exif(&bad_fnumber, MetadataPolicy::KeepSafe),
            Err(Error::MalformedMetadata(_))
        ));

        // 4. Wrong type for ExifVersion (SHORT instead of UNDEFINED count 4).
        let bad_ver = build_tiff(true, &[], &[(0x9000, 3, 2, &[1, 0, 2, 0])], false);
        assert!(matches!(
            sanitize_exif(&bad_ver, MetadataPolicy::KeepSafe),
            Err(Error::MalformedMetadata(_))
        ));

        // 5. Fixed-length ASCII tags with invalid counts (CIPA DC-008 Table 7):
        // DateTime (20), DateTimeOriginal (20), OffsetTime (7), ImageUniqueID (33).
        let bad_datetime = build_tiff(true, &[(0x0132, 2, 5, b"2026\0")], &[], false);
        assert!(matches!(
            sanitize_exif(&bad_datetime, MetadataPolicy::KeepSafe),
            Err(Error::MalformedMetadata(_))
        ));
        let bad_orig_time = build_tiff(true, &[], &[(0x9003, 2, 2, b"A\0")], false);
        assert!(matches!(
            sanitize_exif(&bad_orig_time, MetadataPolicy::KeepSafe),
            Err(Error::MalformedMetadata(_))
        ));
        let bad_offset = build_tiff(true, &[], &[(0x9010, 2, 4, b"+01\0")], false);
        assert!(matches!(
            sanitize_exif(&bad_offset, MetadataPolicy::KeepSafe),
            Err(Error::MalformedMetadata(_))
        ));
        let bad_unique_id = build_tiff(true, &[], &[(0xA420, 2, 4, b"abc\0")], false);
        assert!(matches!(
            sanitize_exif(&bad_unique_id, MetadataPolicy::KeepSafe),
            Err(Error::MalformedMetadata(_))
        ));

        // Valid fixed-length ASCII counts succeed.
        let valid_fixed = build_tiff(
            true,
            &[(0x0132, 2, 20, b"2026:12:21 08:00:00\0")],
            &[
                (0x9003, 2, 20, b"2026:12:21 08:00:00\0"),
                (0x9010, 2, 7, b"+01:00\0"),
                (0xA420, 2, 33, b"0123456789abcdef0123456789abcdef\0"),
            ],
            false,
        );
        let kept = sanitize_exif(&valid_fixed, MetadataPolicy::KeepSafe).unwrap();
        assert!(kept.bytes.is_some());
        assert!(!kept.dropped_any);
    }

    #[test]
    fn xmp_rejects_reserved_namespace_uris_and_duplicate_expanded_attrs_even_in_discarded_subtrees()
    {
        let bad_packets: &[(&str, &[u8])] = &[
            (
                "default xmlns bound to xml URI",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns="http://www.w3.org/XML/1998/namespace" xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "default xmlns bound to xmlns URI",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns="http://www.w3.org/2000/xmlns/" xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "non-xml prefix bound to xml URI",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:foo="http://www.w3.org/XML/1998/namespace" xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "prefix bound to xmlns URI",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:foo="http://www.w3.org/2000/xmlns/" xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "duplicate expanded attribute via aliased prefixes",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:a="urn:example:dup" xmlns:b="urn:example:dup" a:k="1" b:k="2"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "duplicate expanded attribute inside discarded crs subtree",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" dc:rights="ok"><crs:ToneCurve xmlns:a="urn:ex" xmlns:b="urn:ex" a:k="1" b:k="2"/></rdf:Description></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "reserved URI inside discarded subtree under RightsOnly",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:tiff="http://ns.adobe.com/tiff/1.0/" dc:rights="ok"><tiff:Make xmlns:foo="http://www.w3.org/XML/1998/namespace">Cam</tiff:Make></rdf:Description></rdf:RDF></x:xmpmeta>"#,
            ),
        ];

        for &(label, packet) in bad_packets {
            for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
                assert!(
                    matches!(
                        sanitize_xmp(packet, &IptcAttribution::default(), policy),
                        Err(Error::MalformedMetadata(_))
                    ),
                    "{label} under {policy:?} must fail closed as MalformedMetadata"
                );
            }
        }
    }

    #[test]
    fn xmp_enforces_unicode_xml_ncname_rules() {
        let bad_packets: &[(&str, &str)] = &[
            (
                "middle dot as local-name start",
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:·example="bad"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "middle dot as prefix start",
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:·p="http://purl.org/dc/elements/1.1/" ·p:rights="bad"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "multiplication sign (U+00D7) in name",
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:×bad="bad"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "combining mark (U+0301) as local-name start",
                "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:dc=\"http://purl.org/dc/elements/1.1/\" dc:\u{0301}bad=\"bad\"/></rdf:RDF></x:xmpmeta>",
            ),
            (
                "ideographic space (U+3000) in element name",
                "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:\u{3000}bad>x</dc:\u{3000}bad></rdf:Description></rdf:RDF></x:xmpmeta>",
            ),
        ];
        for &(label, packet) in bad_packets {
            for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
                assert!(
                    matches!(
                        sanitize_xmp(packet.as_bytes(), &IptcAttribution::default(), policy),
                        Err(Error::MalformedMetadata(_))
                    ),
                    "{label} under {policy:?} must fail closed as MalformedMetadata"
                );
            }
        }

        // Valid Unicode NCNames (U+00E9 start/continuation, U+00B7 middle dot as non-initial)
        // must still be accepted under KeepSafe.
        let valid = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:café="http://purl.org/dc/elements/1.1/" café:rights="ok" xmlns:p·1="urn:example:custom"><p·1:tag·name>v</p·1:tag·name></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let kept = sanitize_xmp(
            valid.as_bytes(),
            &IptcAttribution::default(),
            MetadataPolicy::KeepSafe,
        )
        .expect("valid Unicode NCNames must pass validation");
        assert!(kept.bytes.is_some());
    }

    #[test]
    fn xmp_preserves_whitespace_character_references_and_rejects_adjacent_attrs() {
        // 1. Decoded tab/LF/CR in attributes and CR in text must be re-escaped
        // as numeric character references so conforming XML readers preserve them.
        let packet = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" photoshop:Credit="A&#x9;B&#xA;C&#xD;D"><dc:rights><rdf:Alt><rdf:li xml:lang="x-default">Line1&#xD;Line2</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let out = sanitize_xmp(
            packet,
            &IptcAttribution::default(),
            MetadataPolicy::RightsOnly,
        )
        .expect("valid XMP with whitespace character references");
        let xml = std::str::from_utf8(out.bytes.as_deref().unwrap()).unwrap();
        assert!(
            xml.contains(r#"photoshop:Credit="A&#x9;B&#xA;C&#xD;D""#),
            "attribute tab/LF/CR must be emitted as numeric references: {xml}"
        );
        assert!(
            xml.contains("Line1&#xD;Line2"),
            "text CR must be emitted as &#xD;: {xml}"
        );

        // Reparsing the emitted XMP succeeds and preserves the exact strings.
        let reparsed = sanitize_xmp(
            xml.as_bytes(),
            &IptcAttribution::default(),
            MetadataPolicy::RightsOnly,
        )
        .expect("reparse emitted XMP");
        assert_eq!(reparsed.bytes.as_deref().unwrap(), xml.as_bytes());

        // 2. Adjacent attributes without intervening XML whitespace must fail
        // closed under both KeepSafe and RightsOnly.
        let missing_ws = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="A"dc:creator="B"/></rdf:RDF></x:xmpmeta>"#;
        for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
            assert!(
                matches!(
                    sanitize_xmp(missing_ws, &IptcAttribution::default(), policy),
                    Err(Error::MalformedMetadata(_))
                ),
                "missing whitespace between attributes under {policy:?} must fail closed"
            );
        }

        // 3. Literal attribute whitespace (\t, \r\n, \r, \n) normalizes to single
        // spaces per XML 1.0 §2.11 + §3.3.3, while referenced whitespace stays
        // encoded as numeric character references; literal text and CDATA CRLF/CR
        // normalize to LF while referenced &#xD; stays &#xD;.
        let mixed = concat!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">",
            "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
            "<rdf:Description rdf:about=\"\" ",
            "xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\" ",
            "xmlns:dc=\"http://purl.org/dc/elements/1.1/\" ",
            "photoshop:Credit=\"A\tB\r\nC\rD\nE&#x9;F&#xA;G&#xD;H\">",
            "<dc:rights><rdf:Alt><rdf:li xml:lang=\"x-default\">T1\r\nT2\rT3&#xD;T4</rdf:li></rdf:Alt></dc:rights>",
            "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\"><![CDATA[C1\r\nC2\rC3]]></rdf:li></rdf:Alt></dc:description>",
            "</rdf:Description></rdf:RDF></x:xmpmeta>",
        );
        let mixed_out = sanitize_xmp(
            mixed.as_bytes(),
            &IptcAttribution::default(),
            MetadataPolicy::KeepSafe,
        )
        .expect("mixed literal and referenced whitespace");
        let mixed_xml = std::str::from_utf8(mixed_out.bytes.as_deref().unwrap()).unwrap();
        assert!(
            mixed_xml.contains(r#"photoshop:Credit="A B C D E&#x9;F&#xA;G&#xD;H""#),
            "literal attr ws must normalize to single spaces while refs remain refs: {mixed_xml}"
        );
        assert!(
            mixed_xml.contains("T1\nT2\nT3&#xD;T4"),
            "literal text CRLF/CR must normalize to LF while &#xD; stays &#xD;: {mixed_xml}"
        );
        assert!(
            mixed_xml.contains("C1\nC2\nC3"),
            "CDATA CRLF/CR must normalize to LF: {mixed_xml}"
        );

        // 4. Malformed numeric character references (`&#X41;`, `&#x+41;`, `&#+65;`,
        // empty `&#x;` / `&#;`) must fail closed under both policies.
        let bad_char_refs: &[(&str, &[u8])] = &[
            (
                "uppercase #X hex prefix",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="&#X41;"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "signed hex char ref",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="&#x+41;"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "signed decimal char ref",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="&#+65;"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "empty hex char ref",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="&#x;"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "empty decimal char ref",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="&#;"/></rdf:RDF></x:xmpmeta>"#,
            ),
        ];
        for &(label, packet) in bad_char_refs {
            for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
                assert!(
                    matches!(
                        sanitize_xmp(packet, &IptcAttribution::default(), policy),
                        Err(Error::MalformedMetadata(_))
                    ),
                    "{label} under {policy:?} must fail closed as MalformedMetadata"
                );
            }
        }
    }

    #[test]
    fn xmp_preserves_cdata_whitespace_and_rejects_malformed_comments_and_cdata_end() {
        // 1. Whitespace text fragments between CDATA / text nodes must be
        // preserved under both KeepSafe and RightsOnly (not dropped as
        // element-indentation whitespace).
        let cdata_ws = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:creator><rdf:Seq><rdf:li><![CDATA[Jane]]>&#x20;<![CDATA[Doe]]></rdf:li></rdf:Seq></dc:creator></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
            let out = sanitize_xmp(cdata_ws, &IptcAttribution::default(), policy)
                .expect("valid CDATA + whitespace fragment");
            let xml = std::str::from_utf8(out.bytes.as_deref().unwrap()).unwrap();
            assert!(
                xml.contains("<rdf:li>Jane Doe</rdf:li>"),
                "{policy:?}: space between CDATA fragments must be preserved: {xml}"
            );
        }

        // 6. XML 1.0 §§2.4-2.5: reject `--` inside comments (both inside elements
        // and outside root) and literal `]]>` in character data, while accepting
        // escaped `]]&gt;`.
        let escaped_cdata_end = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:rights><rdf:Alt><rdf:li xml:lang="x-default">Jane]]&gt;Doe</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
            let out = sanitize_xmp(escaped_cdata_end, &IptcAttribution::default(), policy)
                .expect("escaped ]]&gt; in character data must succeed");
            let xml = std::str::from_utf8(out.bytes.as_deref().unwrap()).unwrap();
            assert!(
                xml.contains("Jane]]&gt;Doe"),
                "{policy:?}: escaped ]]&gt; must round-trip safely: {xml}"
            );
        }

        let bad_xml_syntax: &[(&str, &[u8])] = &[
            (
                "double hyphen inside element comment",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:rights><rdf:Alt><rdf:li xml:lang="x-default">Jane<!--credit--author-->Doe</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "trailing hyphen in element comment",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><!--bad---><dc:rights>ok</dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "double hyphen in prolog comment outside root",
                br#"<!--prolog--bad--><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "double hyphen in epilog comment outside root",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta><!--epilog--bad-->"#,
            ),
            (
                "unescaped ]]> in character data",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:rights><rdf:Alt><rdf:li xml:lang="x-default">Jane]]>Doe</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#,
            ),
        ];
        for &(label, packet) in bad_xml_syntax {
            for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
                assert!(
                    matches!(
                        sanitize_xmp(packet, &IptcAttribution::default(), policy),
                        Err(Error::MalformedMetadata(_))
                    ),
                    "{label} under {policy:?} must fail closed as MalformedMetadata"
                );
            }
        }
    }

    #[test]
    fn xmp_validates_processing_instructions_and_xml_declaration_placement() {
        // Valid XMLDecl at byte 0 + xpacket PIs before and after root succeed.
        let valid_xpacket = concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
            "<?xpacket begin=\"\u{FEFF}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>",
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">",
            "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
            "<rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">",
            "<dc:rights><?empty-pi?><rdf:Alt><rdf:li xml:lang=\"x-default\">OK</rdf:li></rdf:Alt></dc:rights>",
            "</rdf:Description></rdf:RDF></x:xmpmeta>",
            "<?xpacket end=\"w\"?>",
        );
        for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
            let out = sanitize_xmp(
                valid_xpacket.as_bytes(),
                &IptcAttribution::default(),
                policy,
            )
            .expect("valid XMLDecl + xpacket PIs must succeed");
            let xml = std::str::from_utf8(out.bytes.as_deref().unwrap()).unwrap();
            assert!(xml.contains(">OK<"), "{policy:?}: {xml}");
        }

        // Malformed PIs and misplaced/invalid XML declarations must fail closed.
        let bad_pis: &[(&str, &[u8])] = &[
            (
                "empty PI inside element",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:rights>Jane<??>Doe</dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "empty PI in prolog",
                br#"<??><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "colon in PI target",
                br#"<?ns:pi data?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "missing whitespace after PI target",
                br#"<?xpacket=1?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "XMLDecl preceded by whitespace",
                br#" <?xml version="1.0"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "XMLDecl after xpacket PI",
                br#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><?xml version="1.0"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "XMLDecl inside element",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:rights><?xml version="1.0"?>ok</dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "XMLDecl in epilog",
                br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta><?xml version="1.0"?>"#,
            ),
            (
                "uppercase XML PI target at start",
                br#"<?XML version="1.0"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "empty xml PI at start",
                br#"<?xml?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "malformed XMLDecl missing version",
                br#"<?xml encoding="UTF-8"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "incompatible UTF-16 encoding declaration on UTF-8 bytes",
                br#"<?xml version="1.0" encoding="UTF-16"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
            (
                "incompatible ISO-8859-1 encoding declaration on UTF-8 bytes",
                br#"<?xml version="1.0" encoding="ISO-8859-1"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:rights="ok"/></rdf:RDF></x:xmpmeta>"#,
            ),
        ];
        for &(label, packet) in bad_pis {
            for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
                assert!(
                    matches!(
                        sanitize_xmp(packet, &IptcAttribution::default(), policy),
                        Err(Error::MalformedMetadata(_))
                    ),
                    "{label} under {policy:?} must fail closed as MalformedMetadata"
                );
            }
        }
    }

    #[test]
    fn xmp_enforces_node_and_depth_limits_on_serialized_output() {
        // A bare <rdf:RDF> with 8,188 <rdf:li> elements has exactly 8,192 input
        // elements (rdf:RDF + rdf:Description + dc:creator + rdf:Seq + 8188 li).
        // Wrapping it in <x:xmpmeta> during serialization would emit 8,193
        // elements and fail retranscode; serialization must reject it up front.
        let mut bare = String::from(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/"><rdf:Description rdf:about=""><dc:creator><rdf:Seq>"#,
        );
        for _ in 0..8188 {
            bare.push_str("<rdf:li>a</rdf:li>");
        }
        bare.push_str("</rdf:Seq></dc:creator></rdf:Description></rdf:RDF>");
        for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
            assert!(
                matches!(
                    sanitize_xmp(bare.as_bytes(), &IptcAttribution::default(), policy),
                    Err(Error::MalformedMetadata(_))
                ),
                "bare RDF exceeding MAX_XML_NODES after x:xmpmeta wrapping under {policy:?} must fail closed"
            );
        }

        // Same when IPTC merge adds elements pushing total over MAX_XML_NODES
        // (8,187 li + x:xmpmeta + rdf:RDF + rdf:Description + dc:creator + rdf:Seq = 8,192;
        // merging IPTC dc:rights adds 3 elements -> 8,195 > 8,192).
        let mut with_iptc = String::from(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/"><rdf:Description rdf:about=""><dc:creator><rdf:Seq>"#,
        );
        for _ in 0..8187 {
            with_iptc.push_str("<rdf:li>a</rdf:li>");
        }
        with_iptc.push_str("</rdf:Seq></dc:creator></rdf:Description></rdf:RDF>");
        let iptc = IptcAttribution {
            rights: Some("Copyright".to_owned()),
            ..IptcAttribution::default()
        };
        assert!(matches!(
            sanitize_xmp(with_iptc.as_bytes(), &iptc, MetadataPolicy::RightsOnly),
            Err(Error::MalformedMetadata(_))
        ));

        // Bare RDF at exact input depth 63 (`rdf:RDF`=0, `rdf:Description`=1,
        // `dc:creator`=2, 30 `<rdf:Bag><rdf:li>` pairs -> 3..=62, `<rdf:value>`=63)
        // parses cleanly, then hits depth 64 (`MAX_XML_DEPTH`) once wrapped in
        // `<x:xmpmeta>` during serialization and must fail closed.
        let mut deep = String::from(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/"><rdf:Description rdf:about=""><dc:creator>"#,
        );
        for _ in 0..30 {
            deep.push_str("<rdf:Bag><rdf:li>");
        }
        deep.push_str("<rdf:value>x</rdf:value>");
        for _ in 0..30 {
            deep.push_str("</rdf:li></rdf:Bag>");
        }
        deep.push_str("</dc:creator></rdf:Description></rdf:RDF>");
        assert!(
            XmlParser::new(&deep).parse_document().is_ok(),
            "depth-63 bare RDF input must pass parser so serialization depth guard is exercised"
        );
        assert!(matches!(
            sanitize_xmp(
                deep.as_bytes(),
                &IptcAttribution::default(),
                MetadataPolicy::RightsOnly
            ),
            Err(Error::MalformedMetadata(_))
        ));

        // Multiple `rdf:RDF` roots (sibling OR nested inside the first `rdf:RDF`)
        // in a single XMP packet must fail closed under both policies.
        let dual_rdf = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/"><rdf:Description rdf:about="" dc:rights="First"/></rdf:RDF><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/"><rdf:Description rdf:about="" dc:rights="Second"/></rdf:RDF></x:xmpmeta>"#;
        let nested_rdf = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/"><rdf:Description rdf:about="" dc:rights="Outer"><rdf:RDF><rdf:Description rdf:about="" dc:rights="Nested"/></rdf:RDF></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        for (label, packet) in [
            ("sibling rdf:RDF", dual_rdf.as_slice()),
            ("nested rdf:RDF", nested_rdf.as_slice()),
        ] {
            for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
                assert!(
                    matches!(
                        sanitize_xmp(packet, &IptcAttribution::default(), policy),
                        Err(Error::MalformedMetadata(_))
                    ),
                    "{label} under {policy:?} must fail closed"
                );
            }
        }

        // A non-RDF sibling element outside `rdf:RDF` inside `x:xmpmeta` must
        // report `dropped_any = true` so nothing is silently lost (ADR-0042).
        let extra_sibling = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/"><rdf:Description rdf:about="" dc:rights="Kept"/></rdf:RDF><x:extra>dropped</x:extra></x:xmpmeta>"#;
        for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
            let out = sanitize_xmp(extra_sibling, &IptcAttribution::default(), policy)
                .expect("valid XMP with non-RDF sibling");
            assert!(out.bytes.is_some());
            assert!(
                out.dropped_any,
                "unpreserved non-RDF sibling under {policy:?} must set dropped_any"
            );
        }
    }

    /// Character data outside any property has no place in the sanitized packet,
    /// so its loss is reported (ADR-0042), and the properties around it are kept.
    #[test]
    fn character_data_outside_properties_is_reported_as_dropped() {
        let packet = |in_rdf: &str, in_description: &str| {
            format!(
                "<x:xmpmeta xmlns:x=\"{NS_X}\">\n <rdf:RDF xmlns:rdf=\"{NS_RDF}\">\n  {in_rdf}\
                 <rdf:Description xmlns:dc=\"{NS_DC}\">\n   {in_description}\
                 <dc:rights>Kept</dc:rights>\n  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>"
            )
        };
        for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
            let run = |in_rdf: &str, in_description: &str| {
                let none = IptcAttribution::default();
                sanitize_xmp(packet(in_rdf, in_description).as_bytes(), &none, policy).unwrap()
            };
            let clean = run("", "");
            assert!(!clean.dropped_any, "{policy:?}: indentation is not content");

            for insignificant in [" \t\r\n", "&#x20;&#xA;", "<![CDATA[ ]]>", "<![CDATA[]]>"] {
                for out in [run(insignificant, ""), run("", insignificant)] {
                    assert!(!out.dropped_any, "{policy:?}: {insignificant:?}");
                    assert_eq!(out.bytes, clean.bytes);
                }
            }
            // XML white space is only space, tab, CR, and LF, so a no-break space
            // is content.
            for stray in ["stray", "<![CDATA[stray]]>", "&#x41;", "\u{A0}", "&#x3000;"] {
                for (place, out) in [
                    ("rdf:RDF", run(stray, "")),
                    ("rdf:Description", run("", stray)),
                ] {
                    assert!(out.dropped_any, "{policy:?}: {stray:?} in {place}");
                    assert_eq!(out.bytes, clean.bytes, "{policy:?}: {stray:?} in {place}");
                }
            }
        }
    }

    /// Text next to the child elements of a kept property stays in the packet,
    /// whatever it consists of, as long as XML does not call it white space.
    #[test]
    fn character_data_next_to_elements_of_a_property_is_kept() {
        for text in ["mixed", "\u{A0}"] {
            let packet = format!(
                "<x:xmpmeta xmlns:x=\"{NS_X}\"><rdf:RDF xmlns:rdf=\"{NS_RDF}\">\
                 <rdf:Description xmlns:dc=\"{NS_DC}\"><dc:rights>{text}<rdf:Alt> \
                 <rdf:li>Kept</rdf:li></rdf:Alt></dc:rights></rdf:Description>\
                 </rdf:RDF></x:xmpmeta>"
            );
            let none = IptcAttribution::default();
            let out = sanitize_xmp(packet.as_bytes(), &none, MetadataPolicy::KeepSafe).unwrap();
            let xml = String::from_utf8(out.bytes.unwrap()).unwrap();
            assert!(!out.dropped_any);
            assert!(
                xml.contains(&format!("<dc:rights>{text}<rdf:Alt><rdf:li>")),
                "{xml}"
            );
        }
    }

    #[test]
    fn iptc_filters_non_xml_unicode_noncharacters_for_clean_retranscode() {
        let mut raw = b"Credit ".to_vec();
        raw.extend_from_slice("\u{FFFE}\u{FFFF}".as_bytes());
        raw.extend_from_slice(b"OK");
        let decoded = decode_iptc_string(&raw, true).expect("non-empty IPTC string");
        assert_eq!(decoded, "Credit OK");

        let iptc = IptcAttribution {
            credit: Some(decoded),
            ..IptcAttribution::default()
        };
        let xmp = build_xmp_from_iptc(&iptc)
            .expect("build XMP from filtered IPTC")
            .expect("non-empty XMP");
        // Emitted XMP must pass Ferrisma's own XMP validation on retranscode.
        let retranscoded =
            sanitize_xmp(&xmp, &IptcAttribution::default(), MetadataPolicy::KeepSafe)
                .expect("IPTC-derived XMP must reparse cleanly");
        assert!(retranscoded.bytes.is_some());
    }
}
