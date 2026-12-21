//! The ISOBMFF boxes of a JPEG XL container that neither reader decodes
//! (ADR-0042 D2). Both readers see only the codestream; this walk names
//! what the output will not carry.

use crate::discarded::{Discarded, DiscardedSet};

const SIGNATURE: &[u8] = b"\0\0\0\x0cJXL \r\n\x87\n";

/// Classify one box type; `brob` boxes are classified by the type they
/// compress.
fn classify(kind: &[u8], discarded: &mut DiscardedSet) {
    match kind {
        b"Exif" => discarded.insert(Discarded::Exif),
        b"xml " => discarded.insert(Discarded::Xmp),
        b"jumb" => discarded.insert(Discarded::OtherMetadata),
        b"jbrd" => discarded.insert(Discarded::JpegReconstructionData),
        b"jhgm" => discarded.insert(Discarded::GainMap),
        b"JXL " | b"ftyp" | b"jxlc" | b"jxlp" | b"jxll" | b"jxli" | b"free" | b"skip" => {}
        _ => discarded.insert(Discarded::UnknownContainerData),
    }
}

/// Metadata payload found inside a JPEG XL ISOBMFF container (`Exif`/`xml ` or
/// Brotli-compressed `brob` wrapping `Exif`/`xml `, #546, ADR-0052).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JxlXmp<'a> {
    Raw(&'a [u8]),
    Brotli(&'a [u8]),
    /// A metadata box whose declared length exceeded the remaining container bytes.
    Truncated,
}

/// Metadata extracted in one pass over a JPEG XL ISOBMFF container (#546, ADR-0052).
pub(crate) struct JxlContainerMetadata<'a> {
    pub(crate) discarded: DiscardedSet,
    /// First complete, non-empty XMP payload, used by `Focus::Metadata` so
    /// `DropAll` focus selection skips empty or truncated boxes identically to
    /// pre-#666 behavior.
    pub(crate) xmp: Option<JxlXmp<'a>>,
    /// First EXIF box for opt-in metadata preservation (`KeepSafe` /
    /// `RightsOnly`), including complete zero-length or truncated boxes so
    /// opt-in preservation fails closed with `MalformedMetadata`.
    pub(crate) metadata_exif: Option<JxlXmp<'a>>,
    /// First XMP box for opt-in metadata preservation (`KeepSafe` /
    /// `RightsOnly`), including complete zero-length or truncated boxes so
    /// opt-in preservation fails closed with `MalformedMetadata`.
    pub(crate) metadata_xmp: Option<JxlXmp<'a>>,
    pub(crate) has_extra_exif: bool,
    pub(crate) has_extra_xmp: bool,
}

/// Walk the boxes of a JPEG XL container once, returning the discarded metadata
/// classes and the first EXIF (`Exif` / `brob`/`Exif`) and XMP (`xml ` /
/// `brob`/`xml `) payloads. Empty for a bare codestream. The readers have
/// validated the file; a walk that stops early reports what it saw.
#[allow(clippy::too_many_lines)]
pub(crate) fn scan_container(bytes: &[u8]) -> JxlContainerMetadata<'_> {
    let mut discarded = DiscardedSet::default();
    let mut xmp = None;
    let mut metadata_exif = None;
    let mut metadata_xmp = None;
    let mut has_extra_exif = false;
    let mut has_extra_xmp = false;
    if !bytes.starts_with(SIGNATURE) {
        return JxlContainerMetadata {
            discarded,
            xmp,
            metadata_exif,
            metadata_xmp,
            has_extra_exif,
            has_extra_xmp,
        };
    }
    let mut rest = bytes;
    while let Some((header, after_header)) = rest.split_at_checked(8) {
        let size = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        let kind = &header[4..8];
        let (header_len, total, body) = match size {
            0 => (8, rest.len(), after_header),
            1 => {
                let Some((large, body)) = after_header.split_at_checked(8) else {
                    break;
                };
                let large = u64::from_be_bytes(large.try_into().unwrap_or_default());
                (16, usize::try_from(large).unwrap_or(usize::MAX), body)
            }
            size => (8, usize::try_from(size).unwrap_or(usize::MAX), after_header),
        };
        let (bounded_body, box_payload) = if total >= header_len {
            let payload_len = total - header_len;
            (
                &body[..payload_len.min(body.len())],
                body.get(..payload_len),
            )
        } else {
            (&[][..], None)
        };
        if kind == b"brob" {
            // Bound classification to this box's declared payload so a short
            // `brob` box never borrows its inner type from the following box.
            if let Some(inner) = bounded_body.get(..4) {
                classify(inner, &mut discarded);
                if inner == b"Exif" {
                    let meta_box = match box_payload.and_then(|p| p.get(4..)) {
                        Some(compressed) => JxlXmp::Brotli(compressed),
                        None => JxlXmp::Truncated,
                    };
                    if metadata_exif.is_none() {
                        metadata_exif = Some(meta_box);
                    } else {
                        has_extra_exif = true;
                    }
                }
                if inner == b"xml " {
                    let meta_box = match box_payload.and_then(|p| p.get(4..)) {
                        Some(compressed) => {
                            if !compressed.is_empty() && xmp.is_none() {
                                xmp = Some(JxlXmp::Brotli(compressed));
                            }
                            JxlXmp::Brotli(compressed)
                        }
                        None => JxlXmp::Truncated,
                    };
                    if metadata_xmp.is_none() {
                        metadata_xmp = Some(meta_box);
                    } else {
                        has_extra_xmp = true;
                    }
                }
            }
        } else {
            classify(kind, &mut discarded);
            if kind == b"Exif" {
                let meta_box = match box_payload {
                    Some(payload) => JxlXmp::Raw(payload),
                    None => JxlXmp::Truncated,
                };
                if metadata_exif.is_none() {
                    metadata_exif = Some(meta_box);
                } else {
                    has_extra_exif = true;
                }
            }
            if kind == b"xml " {
                let meta_box = match box_payload {
                    Some(payload) => {
                        if !payload.is_empty() && xmp.is_none() {
                            xmp = Some(JxlXmp::Raw(payload));
                        }
                        JxlXmp::Raw(payload)
                    }
                    None => JxlXmp::Truncated,
                };
                if metadata_xmp.is_none() {
                    metadata_xmp = Some(meta_box);
                } else {
                    has_extra_xmp = true;
                }
            }
        }
        if total < header_len {
            break;
        }
        let Some(next) = rest.get(total..) else {
            break;
        };
        rest = next;
    }
    JxlContainerMetadata {
        discarded,
        xmp,
        metadata_exif,
        metadata_xmp,
        has_extra_exif,
        has_extra_xmp,
    }
}

/// The classes of the container's boxes; empty for a bare codestream.
#[cfg(test)]
pub(crate) fn container_discards(bytes: &[u8]) -> DiscardedSet {
    scan_container(bytes).discarded
}

#[cfg(test)]
mod tests {
    use super::{SIGNATURE, container_discards};
    use crate::discarded::Discarded;

    fn iso_box(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let size = u32::try_from(body.len() + 8).unwrap();
        let mut out = size.to_be_bytes().to_vec();
        out.extend_from_slice(&kind);
        out.extend_from_slice(body);
        out
    }

    fn largesize_box(kind: [u8; 4], declared_size: u64, body: &[u8]) -> Vec<u8> {
        let mut out = 1_u32.to_be_bytes().to_vec();
        out.extend_from_slice(&kind);
        out.extend_from_slice(&declared_size.to_be_bytes());
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn non_container_bytes_report_no_discards() {
        assert!(container_discards(b"").is_empty());
        assert!(container_discards(b"\xff\x0a").is_empty());
    }

    #[test]
    fn crafted_largesize_near_max_does_not_overflow_or_panic() {
        let near_max_sizes = [
            (usize::MAX - 15) as u64,
            (usize::MAX - 12) as u64,
            (usize::MAX - 8) as u64,
            usize::MAX as u64,
            u64::MAX - 15,
            u64::MAX - 7,
            u64::MAX,
        ];
        for declared_size in near_max_sizes {
            let mut bytes = SIGNATURE.to_vec();
            bytes.extend(largesize_box(*b"Exif", declared_size, b"payload"));
            let discards = container_discards(&bytes);
            assert_eq!(
                discards.iter().collect::<Vec<_>>(),
                vec![Discarded::Exif],
                "declared_size={declared_size:#x}"
            );
        }
    }

    #[test]
    fn crafted_largesize_boundary_and_malformed_sizes_terminate_cleanly() {
        // Sizes smaller than the 16-byte largesize header must stop without looping.
        for small in [0_u64, 1, 8, 15] {
            let mut bytes = SIGNATURE.to_vec();
            bytes.extend(largesize_box(*b"Exif", small, b""));
            bytes.extend(iso_box(*b"xml ", b"ignored"));
            assert_eq!(
                container_discards(&bytes).iter().collect::<Vec<_>>(),
                vec![Discarded::Exif],
                "small largesize={small}"
            );
        }

        // Exact 16-byte largesize box advances cleanly to the following box.
        let mut exact_empty = SIGNATURE.to_vec();
        exact_empty.extend(largesize_box(*b"free", 16, b""));
        exact_empty.extend(iso_box(*b"xml ", b"<x/>"));
        assert_eq!(
            container_discards(&exact_empty).iter().collect::<Vec<_>>(),
            vec![Discarded::Xmp]
        );

        // Largesize brob box advances cleanly to a subsequent box.
        let mut brob_large = SIGNATURE.to_vec();
        brob_large.extend(largesize_box(*b"brob", 20, b"Exif"));
        brob_large.extend(iso_box(*b"jhgm", b"gain"));
        assert_eq!(
            container_discards(&brob_large).iter().collect::<Vec<_>>(),
            vec![Discarded::GainMap, Discarded::Exif]
        );

        // Declared size equal to exact remaining length vs one byte past the end.
        let mut exact_eof = SIGNATURE.to_vec();
        exact_eof.extend(largesize_box(*b"jbrd", 20, b"data"));
        assert_eq!(
            container_discards(&exact_eof).iter().collect::<Vec<_>>(),
            vec![Discarded::JpegReconstructionData]
        );
        let mut one_past_eof = SIGNATURE.to_vec();
        one_past_eof.extend(largesize_box(*b"jbrd", 21, b"data"));
        assert_eq!(
            container_discards(&one_past_eof).iter().collect::<Vec<_>>(),
            vec![Discarded::JpegReconstructionData]
        );

        // Truncated largesize header (missing the full 8-byte extended size).
        let mut truncated = SIGNATURE.to_vec();
        truncated.extend_from_slice(&1_u32.to_be_bytes());
        truncated.extend_from_slice(b"Exif");
        truncated.extend_from_slice(&[0, 0, 0, 0]);
        assert!(container_discards(&truncated).is_empty());

        // Box extending to EOF (`size == 0`) stops cleanly after classifying.
        let mut to_eof = SIGNATURE.to_vec();
        to_eof.extend_from_slice(&0_u32.to_be_bytes());
        to_eof.extend_from_slice(b"jumb");
        to_eof.extend_from_slice(b"data");
        assert_eq!(
            container_discards(&to_eof).iter().collect::<Vec<_>>(),
            vec![Discarded::OtherMetadata]
        );

        // Malformed 32-bit box size smaller than 8 bytes stops cleanly.
        let mut small_box = SIGNATURE.to_vec();
        small_box.extend_from_slice(&4_u32.to_be_bytes());
        small_box.extend_from_slice(b"Exif");
        small_box.extend(iso_box(*b"xml ", b"ignored"));
        assert_eq!(
            container_discards(&small_box).iter().collect::<Vec<_>>(),
            vec![Discarded::Exif]
        );
    }

    #[test]
    fn scan_container_extracts_raw_and_brob_xmp_in_one_pass() {
        use super::{JxlXmp, scan_container};

        // Raw `xml ` box yields both `Discarded::Xmp` and `JxlXmp::Raw`.
        let mut raw_doc = SIGNATURE.to_vec();
        raw_doc.extend(iso_box(*b"Exif", b"exif"));
        raw_doc.extend(iso_box(*b"xml ", b"<x:xmpmeta>first</x:xmpmeta>"));
        raw_doc.extend(iso_box(*b"xml ", b"<x:xmpmeta>second</x:xmpmeta>"));
        let meta = scan_container(&raw_doc);
        assert!(meta.discarded.contains(Discarded::Exif));
        assert!(meta.discarded.contains(Discarded::Xmp));
        assert_eq!(meta.xmp, Some(JxlXmp::Raw(b"<x:xmpmeta>first</x:xmpmeta>")));

        // Brotli-compressed `brob` wrapping `xml ` yields `JxlXmp::Brotli`.
        let mut brob_doc = SIGNATURE.to_vec();
        let mut brob_body = b"xml ".to_vec();
        brob_body.extend_from_slice(&[0x1b, 0x05, 0x00]);
        brob_doc.extend(iso_box(*b"brob", &brob_body));
        let meta = scan_container(&brob_doc);
        assert!(meta.discarded.contains(Discarded::Xmp));
        assert_eq!(meta.xmp, Some(JxlXmp::Brotli(&[0x1b, 0x05, 0x00])));

        // Truncated `xml ` box still reports the discard class without exposing
        // a truncated slice for focus selection, while opt-in metadata
        // preservation records `Truncated` so it fails closed.
        let mut truncated = SIGNATURE.to_vec();
        truncated.extend_from_slice(&100_u32.to_be_bytes());
        truncated.extend_from_slice(b"xml ");
        truncated.extend_from_slice(b"<x/>");
        let meta = scan_container(&truncated);
        assert!(meta.discarded.contains(Discarded::Xmp));
        assert_eq!(meta.xmp, None);
        assert_eq!(meta.metadata_xmp, Some(JxlXmp::Truncated));

        // Empty `xml ` followed by a populated `xml ` box preserves focus
        // selection on the populated box while opt-in preservation sees the
        // leading empty box and tracks the extra packet.
        let mut empty_then_populated = SIGNATURE.to_vec();
        empty_then_populated.extend(iso_box(*b"xml ", b""));
        empty_then_populated.extend(iso_box(*b"xml ", b"<x:xmpmeta>ok</x:xmpmeta>"));
        let meta = scan_container(&empty_then_populated);
        assert!(meta.discarded.contains(Discarded::Xmp));
        assert_eq!(meta.xmp, Some(JxlXmp::Raw(b"<x:xmpmeta>ok</x:xmpmeta>")));
        assert_eq!(meta.metadata_xmp, Some(JxlXmp::Raw(b"")));
        assert!(meta.has_extra_xmp);

        // Complete zero-length `brob`/`Exif` and `brob`/`xml ` boxes are
        // distinguished from truncated boxes.
        let mut empty_brobs = SIGNATURE.to_vec();
        empty_brobs.extend(iso_box(*b"brob", b"Exif"));
        empty_brobs.extend(iso_box(*b"brob", b"xml "));
        let meta = scan_container(&empty_brobs);
        assert!(meta.discarded.contains(Discarded::Exif));
        assert!(meta.discarded.contains(Discarded::Xmp));
        assert_eq!(meta.xmp, None);
        assert_eq!(meta.metadata_exif, Some(JxlXmp::Brotli(b"")));
        assert_eq!(meta.metadata_xmp, Some(JxlXmp::Brotli(b"")));

        // A short `brob` box (< 4 bytes of payload) must not borrow its inner
        // box type from the bytes of the following box.
        let mut short_brob = SIGNATURE.to_vec();
        short_brob.extend(iso_box(*b"brob", b"xm")); // only 2 bytes of payload
        short_brob.extend(iso_box(*b"free", b""));
        let meta = scan_container(&short_brob);
        assert!(
            meta.discarded.is_empty(),
            "short brob must not borrow type from next box, got {:?}",
            meta.discarded
        );
        assert_eq!(meta.xmp, None);

        let mut empty_brob = SIGNATURE.to_vec();
        empty_brob.extend(iso_box(*b"brob", b""));
        empty_brob.extend(iso_box(*b"free", b""));
        let meta = scan_container(&empty_brob);
        assert!(meta.discarded.is_empty());
        assert_eq!(meta.xmp, None);
    }
}
