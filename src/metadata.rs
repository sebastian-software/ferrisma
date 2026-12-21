//! Pure-Rust, bounded EXIF (TIFF IFD), XMP (XML/RDF), and IPTC-IIM metadata
//! sanitization and rewriting for opt-in selective metadata preservation
//! (ADR-0052, Issue #666).
//!
//! All parsing, allowlist filtering, and serialization run without `unsafe`
//! code and without external dependencies under strict input/output byte caps,
//! XML depth/node bounds, and TIFF offset/cycle validation.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::Error;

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
    policy: MetadataPolicy,
) -> Result<SanitizedMetadata, Error> {
    if policy == MetadataPolicy::DropAll {
        return Ok(SanitizedMetadata::default());
    }

    let (exif, exif_dropped_fields) = match raw_exif {
        Some(bytes) => {
            let res = sanitize_exif(bytes, policy)?;
            let dropped = res.dropped_any || res.bytes.is_none();
            (res.bytes, dropped)
        }
        None => (None, false),
    };

    let iptc_fields = match raw_iptc {
        Some(bytes) => parse_iptc_attribution(bytes, policy)?,
        None => IptcAttribution::default(),
    };

    let (xmp, xmp_dropped_fields) = if let Some(bytes) = raw_xmp {
        let res = sanitize_xmp(bytes, &iptc_fields, policy)?;
        let dropped = has_extended_xmp || res.dropped_any || res.bytes.is_none();
        (res.bytes, dropped)
    } else {
        let built = build_xmp_from_iptc(&iptc_fields)?;
        let dropped = has_extended_xmp;
        (built, dropped)
    };

    Ok(SanitizedMetadata {
        exif,
        xmp,
        exif_dropped_fields,
        xmp_dropped_fields,
    })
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
    // Filter XML-illegal ASCII control characters (except tab, LF, CR).
    let clean: String = text
        .chars()
        .filter(|&c| c >= '\u{20}' || matches!(c, '\t' | '\n' | '\r'))
        .collect();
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
            parse_iim_datasets(data, policy, &mut out);
        }
        let next = data_start.saturating_add(data_len.next_multiple_of(2));
        if next >= rest.len() {
            break;
        }
        rest = &rest[next..];
    }
    Ok(out)
}

fn parse_iim_datasets(data: &[u8], policy: MetadataPolicy, out: &mut IptcAttribution) {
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
                        && !out.creators.contains(&s)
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
const NS_CRS: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";
const NS_HDRGM: &str = "http://ns.adobe.com/hdr-gain-map/1.0/";
const NS_GCONTAINER: &str = "http://ns.google.com/photos/1.0/container/";
const NS_GIMAGE: &str = "http://ns.google.com/photos/1.0/image/";
const NS_MWG_RS: &str = "http://www.metadataworkinggroup.com/schemas/regions/";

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

fn split_qname(qname: &str) -> (Option<&str>, &str) {
    match qname.split_once(':') {
        Some((prefix, local)) => (Some(prefix), local),
        None => (None, qname),
    }
}

fn is_xml_name_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || matches!(b, b'_' | b':') || b >= 0x80
}

fn is_xml_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':') || b >= 0x80
}

fn unescape_xml(raw: &str) -> Result<String, Error> {
    if !raw.contains('&') {
        return Ok(raw.to_owned());
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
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
            s if s.starts_with("#x") || s.starts_with("#X") => {
                let code = u32::from_str_radix(&s[2..], 16)
                    .map_err(|_| Error::MalformedMetadata("invalid hex XML entity in XMP"))?;
                let ch = char::from_u32(code)
                    .filter(|&c| is_valid_xml_char(c))
                    .ok_or(Error::MalformedMetadata(
                        "invalid XML character code in XMP",
                    ))?;
                out.push(ch);
            }
            s if s.starts_with('#') => {
                let code = s[1..]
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
    out.push_str(rest);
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
        let Some(&first) = self.bytes.get(start) else {
            return Err(Error::MalformedMetadata("unexpected EOF in XMP name"));
        };
        if !is_xml_name_start(first) {
            return Err(Error::MalformedMetadata("invalid XML name in XMP"));
        }
        self.pos += 1;
        while let Some(&b) = self.bytes.get(self.pos) {
            if is_xml_name_char(b) {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.src
            .get(start..self.pos)
            .ok_or(Error::MalformedMetadata(
                "invalid UTF-8 boundary in XMP name",
            ))
    }

    fn skip_misc(&mut self) -> Result<(), Error> {
        loop {
            self.skip_ws();
            if self.src[self.pos..].starts_with("<?") {
                let Some(end) = self.src[self.pos + 2..].find("?>") else {
                    return Err(Error::MalformedMetadata(
                        "unterminated XML processing instruction in XMP",
                    ));
                };
                self.pos += 2 + end + 2;
            } else if self.src[self.pos..].starts_with("<!--") {
                let Some(end) = self.src[self.pos + 4..].find("-->") else {
                    return Err(Error::MalformedMetadata("unterminated XML comment in XMP"));
                };
                self.pos += 4 + end + 3;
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
            self.skip_ws();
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
                    let val = unescape_xml(raw_val)?;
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
                    let Some(end) = self.src[self.pos + 4..].find("-->") else {
                        return Err(Error::MalformedMetadata("unterminated XML comment in XMP"));
                    };
                    self.pos += 4 + end + 3;
                } else if self.src[self.pos..].starts_with("<?") {
                    let Some(end) = self.src[self.pos + 2..].find("?>") else {
                        return Err(Error::MalformedMetadata(
                            "unterminated processing instruction in XMP",
                        ));
                    };
                    self.pos += 2 + end + 2;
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
                self.pos = start + rel_end;
                let text = unescape_xml(raw_text)?;
                if !text.trim().is_empty() || children.is_empty() {
                    children.push(XmlNode::Text(text));
                }
            }
        }
        // Drop whitespace-only text nodes when element children are present so
        // serialized XMP stays compact and canonical.
        if children.iter().any(|n| matches!(n, XmlNode::Element(_))) {
            children.retain(|n| match n {
                XmlNode::Element(_) => true,
                XmlNode::Text(t) => !t.trim().is_empty(),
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

/// Namespace scope map (`prefix -> URI`, empty key for default `xmlns`).
type NsMap = BTreeMap<String, String>;

fn push_ns_scope(parent: &NsMap, elem: &XmlElement) -> NsMap {
    let mut scope = parent.clone();
    for (k, v) in &elem.attrs {
        if k == "xmlns" {
            scope.insert(String::new(), v.clone());
        } else if let Some(prefix) = k.strip_prefix("xmlns:") {
            scope.insert(prefix.to_owned(), v.clone());
        }
    }
    scope
}

fn resolve_elem_ns<'a>(qname: &'a str, scope: &'a NsMap) -> (Option<&'a str>, &'a str) {
    let (prefix, local) = split_qname(qname);
    let uri = match prefix {
        Some("xml") => Some(NS_XML),
        Some(p) => scope.get(p).map(String::as_str),
        None => scope.get("").map(String::as_str),
    };
    (uri, local)
}

fn resolve_attr_ns<'a>(qname: &'a str, scope: &'a NsMap) -> (Option<&'a str>, &'a str) {
    let (prefix, local) = split_qname(qname);
    let uri = match prefix {
        Some("xml") => Some(NS_XML),
        Some(p) => scope.get(p).map(String::as_str),
        None => None,
    };
    (uri, local)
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
                )
        }
        Some(NS_PHOTOSHOP) => matches!(local, "ICCProfile" | "ColorMode"),
        Some(NS_XMP) => local == "Thumbnails",
        Some(NS_DC) => local.eq_ignore_ascii_case("format"),
        Some(NS_IPTC_EXT) => matches!(local, "RegionBoundary" | "ImageRegion"),
        Some(NS_CRS | NS_HDRGM | NS_GCONTAINER | NS_GIMAGE | NS_MWG_RS | NS_XMP_GIMG) => true,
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

fn find_rdf_root<'a>(elem: &'a XmlElement, parent_ns: &NsMap) -> Option<(&'a XmlElement, NsMap)> {
    let scope = push_ns_scope(parent_ns, elem);
    let (uri, local) = resolve_elem_ns(&elem.name, &scope);
    if uri == Some(NS_RDF) && local == "RDF" {
        return Some((elem, scope));
    }
    for child in &elem.children {
        if let XmlNode::Element(child_elem) = child
            && let Some(found) = find_rdf_root(child_elem, &scope)
        {
            return Some(found);
        }
    }
    None
}

fn is_xmlns_attr(name: &str) -> bool {
    name == "xmlns" || name.starts_with("xmlns:")
}

/// Sanitize a descendant subtree inside an already-kept XMP property (e.g.,
/// `<rdf:Seq><rdf:li>...</rdf:li></rdf:Seq>` or a nested struct). Any
/// forbidden property inside the subtree is still stripped.
fn sanitize_kept_subtree(
    elem: &XmlElement,
    parent_ns: &NsMap,
    used_ns: &mut BTreeMap<String, String>,
    dropped_any: &mut bool,
) -> Option<XmlElement> {
    let scope = push_ns_scope(parent_ns, elem);
    let (elem_uri, elem_local) = resolve_elem_ns(&elem.name, &scope);
    if is_forbidden_xmp_property(elem_uri, elem_local) {
        *dropped_any = true;
        return None;
    }
    record_qname_ns(&elem.name, &scope, true, used_ns);

    let mut kept_attrs = Vec::new();
    for (k, v) in &elem.attrs {
        if is_xmlns_attr(k) {
            continue;
        }
        let (attr_uri, attr_local) = resolve_attr_ns(k, &scope);
        if is_forbidden_xmp_property(attr_uri, attr_local) {
            *dropped_any = true;
            continue;
        }
        record_qname_ns(k, &scope, false, used_ns);
        kept_attrs.push((k.clone(), v.clone()));
    }

    let mut kept_children = Vec::new();
    for child in &elem.children {
        match child {
            XmlNode::Text(t) => kept_children.push(XmlNode::Text(t.clone())),
            XmlNode::Element(child_elem) => {
                if let Some(sanitized) =
                    sanitize_kept_subtree(child_elem, &scope, used_ns, dropped_any)
                {
                    kept_children.push(XmlNode::Element(sanitized));
                }
            }
        }
    }

    Some(XmlElement {
        name: elem.name.clone(),
        attrs: kept_attrs,
        children: kept_children,
    })
}

fn record_qname_ns(
    qname: &str,
    scope: &NsMap,
    is_element: bool,
    used_ns: &mut BTreeMap<String, String>,
) {
    let (prefix, _) = split_qname(qname);
    match prefix {
        Some("xml" | "rdf" | "x") => {}
        Some(p) => {
            if let Some(uri) = scope.get(p) {
                used_ns.entry(p.to_owned()).or_insert_with(|| uri.clone());
            }
        }
        None if is_element => {
            if let Some(uri) = scope.get("") {
                used_ns.entry(String::new()).or_insert_with(|| uri.clone());
            }
        }
        None => {}
    }
}

fn sanitize_rdf_description(
    desc: &XmlElement,
    rdf_scope: &NsMap,
    policy: MetadataPolicy,
    used_ns: &mut BTreeMap<String, String>,
    existing_props: &mut BTreeSet<(String, String)>,
    dropped_any: &mut bool,
) -> Option<XmlElement> {
    let desc_scope = push_ns_scope(rdf_scope, desc);
    let (uri, local) = resolve_elem_ns(&desc.name, &desc_scope);
    if uri != Some(NS_RDF) || local != "Description" {
        *dropped_any = true;
        return None;
    }

    let mut kept_attrs: Vec<(String, String)> = Vec::new();
    let mut rdf_about: Option<String> = None;

    for (k, v) in &desc.attrs {
        if is_xmlns_attr(k) {
            continue;
        }
        let (attr_uri, attr_local) = resolve_attr_ns(k, &desc_scope);
        if attr_uri == Some(NS_RDF) && attr_local == "about" {
            rdf_about = Some(v.clone());
            continue;
        }
        if should_keep_xmp_property(attr_uri, attr_local, policy) {
            record_qname_ns(k, &desc_scope, false, used_ns);
            if let Some(u) = attr_uri {
                existing_props.insert((u.to_owned(), attr_local.to_owned()));
            }
            kept_attrs.push((k.clone(), v.clone()));
        } else {
            *dropped_any = true;
        }
    }

    let mut kept_children: Vec<XmlNode> = Vec::new();
    for prop_node in &desc.children {
        let XmlNode::Element(prop) = prop_node else {
            continue;
        };
        let prop_scope = push_ns_scope(&desc_scope, prop);
        let (prop_uri, prop_local) = resolve_elem_ns(&prop.name, &prop_scope);
        if should_keep_xmp_property(prop_uri, prop_local, policy) {
            if let Some(sanitized) = sanitize_kept_subtree(prop, &desc_scope, used_ns, dropped_any)
            {
                if let Some(u) = prop_uri {
                    existing_props.insert((u.to_owned(), prop_local.to_owned()));
                }
                kept_children.push(XmlNode::Element(sanitized));
            }
        } else {
            *dropped_any = true;
        }
    }

    if kept_attrs.is_empty() && kept_children.is_empty() {
        return None;
    }

    let mut final_attrs = Vec::with_capacity(kept_attrs.len() + 1);
    final_attrs.push(("rdf:about".to_owned(), rdf_about.unwrap_or_default()));
    final_attrs.extend(kept_attrs);
    Some(XmlElement {
        name: "rdf:Description".to_owned(),
        attrs: final_attrs,
        children: kept_children,
    })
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

    let mut parser = XmlParser::new(text);
    let root = parser.parse_document()?;

    let root_ns = NsMap::new();
    let Some((rdf_elem, rdf_scope)) = find_rdf_root(&root, &root_ns) else {
        return Err(Error::MalformedMetadata("XMP packet lacks rdf:RDF root"));
    };

    let mut dropped_any = false;
    let mut descriptions: Vec<XmlElement> = Vec::new();
    let mut used_ns: BTreeMap<String, String> = BTreeMap::new();
    let mut existing_props: BTreeSet<(String, String)> = BTreeSet::new();

    for child in &rdf_elem.children {
        if let XmlNode::Element(desc) = child
            && let Some(sanitized) = sanitize_rdf_description(
                desc,
                &rdf_scope,
                policy,
                &mut used_ns,
                &mut existing_props,
                &mut dropped_any,
            )
        {
            descriptions.push(sanitized);
        }
    }

    // Merge missing IPTC-IIM attribution fields into XMP if present.
    if !iptc.is_empty() {
        merge_iptc_into_descriptions(iptc, &existing_props, &mut descriptions, &mut used_ns);
    }

    if descriptions.is_empty() {
        return Ok(SanitizedXmp {
            bytes: None,
            dropped_any,
        });
    }

    let bytes = serialize_xmp(&descriptions, &used_ns)?;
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
    let mut used_ns = BTreeMap::new();
    let existing = BTreeSet::new();
    merge_iptc_into_descriptions(iptc, &existing, &mut descriptions, &mut used_ns);
    if descriptions.is_empty() {
        return Ok(None);
    }
    Ok(Some(serialize_xmp(&descriptions, &used_ns)?))
}

fn ensure_prefix_for_uri(
    used_ns: &mut BTreeMap<String, String>,
    preferred: &str,
    uri: &str,
) -> String {
    if let Some((prefix, _)) = used_ns
        .iter()
        .find(|(p, u)| !p.is_empty() && u.as_str() == uri)
    {
        return prefix.clone();
    }
    let prefix = if used_ns.contains_key(preferred) {
        let mut idx = 1_u32;
        loop {
            let candidate = format!("{preferred}{idx}");
            if !used_ns.contains_key(&candidate) {
                break candidate;
            }
            idx += 1;
        }
    } else {
        preferred.to_owned()
    };
    used_ns.insert(prefix.clone(), uri.to_owned());
    prefix
}

fn make_rdf_alt_element(qname: String, text: &str) -> XmlElement {
    XmlElement {
        name: qname,
        attrs: Vec::new(),
        children: vec![XmlNode::Element(XmlElement {
            name: "rdf:Alt".to_owned(),
            attrs: Vec::new(),
            children: vec![XmlNode::Element(XmlElement {
                name: "rdf:li".to_owned(),
                attrs: vec![("xml:lang".to_owned(), "x-default".to_owned())],
                children: vec![XmlNode::Text(text.to_owned())],
            })],
        })],
    }
}

fn make_rdf_seq_element(qname: String, items: &[String]) -> XmlElement {
    XmlElement {
        name: qname,
        attrs: Vec::new(),
        children: vec![XmlNode::Element(XmlElement {
            name: "rdf:Seq".to_owned(),
            attrs: Vec::new(),
            children: items
                .iter()
                .map(|item| {
                    XmlNode::Element(XmlElement {
                        name: "rdf:li".to_owned(),
                        attrs: Vec::new(),
                        children: vec![XmlNode::Text(item.clone())],
                    })
                })
                .collect(),
        })],
    }
}

fn merge_iptc_into_descriptions(
    iptc: &IptcAttribution,
    existing: &BTreeSet<(String, String)>,
    descriptions: &mut Vec<XmlElement>,
    used_ns: &mut BTreeMap<String, String>,
) {
    let mut added_children = Vec::new();
    let mut added_attrs = Vec::new();

    if !iptc.creators.is_empty() && !existing.contains(&(NS_DC.to_owned(), "creator".to_owned())) {
        let dc = ensure_prefix_for_uri(used_ns, "dc", NS_DC);
        added_children.push(XmlNode::Element(make_rdf_seq_element(
            format!("{dc}:creator"),
            &iptc.creators,
        )));
    }
    if let Some(rights) = &iptc.rights
        && !existing.contains(&(NS_DC.to_owned(), "rights".to_owned()))
    {
        let dc = ensure_prefix_for_uri(used_ns, "dc", NS_DC);
        added_children.push(XmlNode::Element(make_rdf_alt_element(
            format!("{dc}:rights"),
            rights,
        )));
    }
    if let Some(credit) = &iptc.credit
        && !existing.contains(&(NS_PHOTOSHOP.to_owned(), "Credit".to_owned()))
    {
        let ps = ensure_prefix_for_uri(used_ns, "photoshop", NS_PHOTOSHOP);
        added_attrs.push((format!("{ps}:Credit"), credit.clone()));
    }
    if let Some(source) = &iptc.source
        && !existing.contains(&(NS_PHOTOSHOP.to_owned(), "Source".to_owned()))
    {
        let ps = ensure_prefix_for_uri(used_ns, "photoshop", NS_PHOTOSHOP);
        added_attrs.push((format!("{ps}:Source"), source.clone()));
    }
    if let Some(title) = &iptc.title
        && !existing.contains(&(NS_DC.to_owned(), "title".to_owned()))
    {
        let dc = ensure_prefix_for_uri(used_ns, "dc", NS_DC);
        added_children.push(XmlNode::Element(make_rdf_alt_element(
            format!("{dc}:title"),
            title,
        )));
    }
    if let Some(description) = &iptc.description
        && !existing.contains(&(NS_DC.to_owned(), "description".to_owned()))
    {
        let dc = ensure_prefix_for_uri(used_ns, "dc", NS_DC);
        added_children.push(XmlNode::Element(make_rdf_alt_element(
            format!("{dc}:description"),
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
        attrs.push(("rdf:about".to_owned(), String::new()));
        attrs.extend(added_attrs);
        descriptions.push(XmlElement {
            name: "rdf:Description".to_owned(),
            attrs,
            children: added_children,
        });
    }
}

fn serialize_xmp(
    descriptions: &[XmlElement],
    used_ns: &BTreeMap<String, String>,
) -> Result<Vec<u8>, Error> {
    let mut out = String::with_capacity(512);
    out.push_str("<x:xmpmeta xmlns:x=\"");
    out.push_str(NS_X);
    out.push_str("\"><rdf:RDF xmlns:rdf=\"");
    out.push_str(NS_RDF);
    out.push('"');
    for (prefix, uri) in used_ns {
        if prefix.is_empty() {
            out.push_str(" xmlns=\"");
        } else {
            out.push_str(" xmlns:");
            out.push_str(prefix);
            out.push_str("=\"");
        }
        escape_xml_attr(uri, &mut out);
        out.push('"');
    }
    out.push('>');
    for desc in descriptions {
        serialize_element(desc, &mut out);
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

fn serialize_element(elem: &XmlElement, out: &mut String) {
    out.push('<');
    out.push_str(&elem.name);
    for (k, v) in &elem.attrs {
        out.push(' ');
        out.push_str(k);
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
                XmlNode::Text(t) => escape_xml_text(t, out),
                XmlNode::Element(e) => serialize_element(e, out),
            }
        }
        out.push_str("</");
        out.push_str(&elem.name);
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

        let rights =
            sanitize_metadata(Some(&tiff), None, None, false, MetadataPolicy::RightsOnly).unwrap();
        assert!(rights.exif_dropped_fields);
        let out = rights.exif.as_ref().unwrap();
        let (tags0, tags_sub, next_ifd) = list_tiff_tags(out);
        assert_eq!(tags0, vec![0x013B, 0x8298]);
        assert_eq!(tags_sub, [] as [u16; 0]);
        assert_eq!(next_ifd, 0);
        #[cfg(any(feature = "jpeg-read", feature = "webp-read", feature = "png-read"))]
        assert_eq!(crate::codecs::exif::orientation(out), Ok(None));

        // Re-sanitizing already-sanitized EXIF reports zero dropped fields.
        let roundtrip =
            sanitize_metadata(Some(out), None, None, false, MetadataPolicy::RightsOnly).unwrap();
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

            let safe = sanitize_metadata(Some(&tiff), None, None, false, MetadataPolicy::KeepSafe)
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
            let again =
                sanitize_metadata(Some(out), None, None, false, MetadataPolicy::KeepSafe).unwrap();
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

        let rights =
            sanitize_metadata(None, Some(xmp), None, false, MetadataPolicy::RightsOnly).unwrap();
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

        let safe =
            sanitize_metadata(None, Some(xmp), None, false, MetadataPolicy::KeepSafe).unwrap();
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

        let rights =
            sanitize_metadata(None, None, Some(&app13), false, MetadataPolicy::RightsOnly).unwrap();
        let rights_str = std::str::from_utf8(rights.xmp.as_ref().unwrap()).unwrap();
        assert!(rights_str.contains("Ada Lovelace"));
        assert!(rights_str.contains("Archive Credit"));
        assert!(rights_str.contains("(c) 2026 Ada"));
        assert!(!rights_str.contains("Portrait caption"));

        let safe =
            sanitize_metadata(None, None, Some(&app13), false, MetadataPolicy::KeepSafe).unwrap();
        let safe_str = std::str::from_utf8(safe.xmp.as_ref().unwrap()).unwrap();
        assert!(safe_str.contains("Portrait caption"));
    }
}
