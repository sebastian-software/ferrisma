//! Metadata sanitizer lane (`sanitize_metadata`, issue #857): raw EXIF, XMP,
//! and IPTC-IIM payloads under both preserving policies (ADR-0052).

use ferrisma::pipeline::{MetadataPolicy, ProcessingError, ProcessingErrorKind};

use super::{MAX_INPUT_BYTES, assert_not_internal};

/// Sanitized EXIF cap (`MAX_OUTPUT_EXIF_BYTES` in `src/metadata.rs`).
const MAX_SANITIZED_EXIF: usize = 64 * 1024;
/// Sanitized XMP cap (`MAX_OUTPUT_XMP_BYTES` in `src/metadata.rs`).
const MAX_SANITIZED_XMP: usize = 256 * 1024;

/// The raw payloads of one input, as a container reader would hand them over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawMetadata<'a> {
    /// TIFF bytes, with or without the `Exif\0\0` prefix.
    pub exif: Option<&'a [u8]>,
    /// The XMP packet.
    pub xmp: Option<&'a [u8]>,
    /// JPEG APP13 bytes, including the `Photoshop 3.0\0` prefix.
    pub iptc: Option<&'a [u8]>,
}

/// What the sanitizers returned for one policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SanitizedCase {
    /// Sanitized TIFF bytes.
    pub exif: Option<Vec<u8>>,
    /// Sanitized XMP packet.
    pub xmp: Option<Vec<u8>>,
    /// At least one field was dropped.
    pub dropped_fields: bool,
}

/// Split one input. The control byte's bits 0–1 select what the rest is: EXIF
/// (0), XMP (1), IPTC (2), or all three (3) as `[exif_len, xmp_len]` in
/// big-endian `u16`, then the EXIF, XMP, and IPTC bytes; lengths beyond the
/// input are clamped. Bits 2–7 are unused, and ignored.
///
/// Returns `None` for a missing control byte or an oversized input.
pub fn split_metadata_case(bytes: &[u8]) -> Option<RawMetadata<'_>> {
    let (&control, payload) = bytes.split_first()?;
    if payload.len() > MAX_INPUT_BYTES {
        return None;
    }
    let none = RawMetadata::default();
    Some(match control & 3 {
        0 => RawMetadata {
            exif: Some(payload),
            ..none
        },
        1 => RawMetadata {
            xmp: Some(payload),
            ..none
        },
        2 => RawMetadata {
            iptc: Some(payload),
            ..none
        },
        _ => {
            let (lengths, rest) = payload.split_first_chunk::<4>()?;
            let take =
                |rest: &'_ [u8], len: [u8; 2]| usize::from(u16::from_be_bytes(len)).min(rest.len());
            let (exif, rest) = rest.split_at(take(rest, [lengths[0], lengths[1]]));
            let (xmp, iptc) = rest.split_at(take(rest, [lengths[2], lengths[3]]));
            RawMetadata {
                exif: Some(exif),
                xmp: Some(xmp),
                iptc: Some(iptc),
            }
        }
    })
}

/// Run the sanitizers once.
///
/// # Errors
/// The sanitizer's refusal, which is an expected outcome.
pub fn sanitize(
    raw: RawMetadata<'_>,
    policy: MetadataPolicy,
) -> Result<SanitizedCase, ProcessingError> {
    let (exif, xmp, dropped_fields) =
        ferrisma::pipeline::__fuzz_sanitize_metadata(raw.exif, raw.xmp, raw.iptc, policy)?;
    Ok(SanitizedCase {
        exif,
        xmp,
        dropped_fields,
    })
}

/// Checks a successful result: both caps hold, and the output is a fixed point.
/// Sanitizing it again under the same policy must accept it, drop nothing, and
/// return the same bytes. A field the policy forbids, a dangling TIFF offset,
/// or XML that the parser refuses would each break that.
///
/// # Panics
/// On any violated invariant.
pub fn assert_sanitized(policy: MetadataPolicy, case: &SanitizedCase) {
    if let Some(exif) = &case.exif {
        assert!(exif.len() <= MAX_SANITIZED_EXIF, "{} bytes", exif.len());
    }
    if let Some(xmp) = &case.xmp {
        assert!(xmp.len() <= MAX_SANITIZED_XMP, "{} bytes", xmp.len());
    }
    let again = sanitize(
        RawMetadata {
            exif: case.exif.as_deref(),
            xmp: case.xmp.as_deref(),
            iptc: None,
        },
        policy,
    )
    .unwrap_or_else(|error| panic!("{policy:?}: sanitized metadata is refused: {error}"));
    assert_eq!(
        again.exif, case.exif,
        "{policy:?}: EXIF is not a fixed point"
    );
    assert_eq!(
        again.xmp.as_deref().map(String::from_utf8_lossy),
        case.xmp.as_deref().map(String::from_utf8_lossy),
        "{policy:?}: XMP is not a fixed point"
    );
    assert!(
        !again.dropped_fields,
        "{policy:?}: sanitized metadata still holds fields to drop"
    );
}

/// Character data of an accepted XMP packet without XML white space: text,
/// character references, and CDATA sections, but no markup, comments, or
/// processing instructions. The sanitizer has checked that the packet is well
/// formed, so this scanner does not.
fn character_data(packet: &[u8]) -> String {
    fn after<'a>(body: &'a str, end: &str) -> &'a str {
        body.split_once(end).expect("closed markup").1
    }

    let packet = std::str::from_utf8(packet).expect("accepted XMP is UTF-8");
    let mut rest = packet.trim_end_matches('\0');
    rest = rest.strip_prefix('\u{FEFF}').unwrap_or(rest);
    let mut out = String::new();
    while let Some(first) = rest.chars().next() {
        rest = if let Some(body) = rest.strip_prefix("<!--") {
            after(body, "-->")
        } else if let Some(body) = rest.strip_prefix("<?") {
            after(body, "?>")
        } else if let Some(body) = rest.strip_prefix("<![CDATA[") {
            let (data, rest) = body.split_once("]]>").expect("closed CDATA");
            out.push_str(data);
            rest
        } else if first == '<' {
            // A quoted attribute value may contain `>`.
            let mut quote = None;
            let end = rest.find(|c| match quote {
                Some(open) => {
                    if c == open {
                        quote = None;
                    }
                    false
                }
                None => {
                    if matches!(c, '"' | '\'') {
                        quote = Some(c);
                    }
                    c == '>'
                }
            });
            &rest[end.expect("closed tag") + 1..]
        } else if first == '&' {
            let (reference, rest) = rest[1..].split_once(';').expect("closed reference");
            out.push(match reference {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let number = reference.strip_prefix('#').expect("character reference");
                    let code = match number.strip_prefix('x') {
                        Some(hex) => u32::from_str_radix(hex, 16),
                        None => number.parse(),
                    };
                    code.ok().and_then(char::from_u32).expect("a character")
                }
            });
            rest
        } else {
            let end = rest.find(['<', '&']).unwrap_or(rest.len());
            out.push_str(&rest[..end]);
            &rest[end..]
        };
    }
    out.retain(|c| !matches!(c, ' ' | '\t' | '\r' | '\n'));
    out
}

/// Checks that no text of the packet `xmp` disappeared without a report
/// (ADR-0042): when nothing is reported as dropped, the output holds all of it.
/// Only for input without IPTC, whose fields are merged into the output.
///
/// # Panics
/// When text is missing from the output and not reported.
pub fn assert_no_silent_text_loss(policy: MetadataPolicy, xmp: &[u8], case: &SanitizedCase) {
    if !case.dropped_fields {
        let output = case.xmp.as_deref().expect("no output counts as dropped");
        assert_eq!(
            character_data(output),
            character_data(xmp),
            "{policy:?}: XMP text was dropped without a report"
        );
    }
}

/// Runs the full `sanitize_metadata` target body.
///
/// # Panics
/// On an unexpected error kind or any violated output invariant.
pub fn fuzz_sanitize_metadata(bytes: &[u8]) {
    let Some(raw) = split_metadata_case(bytes) else {
        return;
    };
    for policy in [MetadataPolicy::RightsOnly, MetadataPolicy::KeepSafe] {
        match sanitize(raw, policy) {
            Ok(case) => {
                assert_sanitized(policy, &case);
                if let (Some(xmp), None) = (raw.xmp, raw.iptc) {
                    assert_no_silent_text_loss(policy, xmp, &case);
                }
            }
            Err(error) => {
                assert_not_internal(&error);
                assert!(
                    matches!(
                        error.kind(),
                        ProcessingErrorKind::MalformedInput
                            | ProcessingErrorKind::InputLimitExceeded
                            | ProcessingErrorKind::OutputLimitExceeded
                            | ProcessingErrorKind::ResourceExhausted
                    ),
                    "{policy:?}: metadata refused as {:?}: {error}",
                    error.kind()
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XMP: &str = concat!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">"#,
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">"#,
        r#"<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/""#,
        r#" xmlns:tiff="http://ns.adobe.com/tiff/1.0/" tiff:Orientation="6">"#,
        r#"<dc:rights><rdf:Alt><rdf:li xml:lang="x-default">Owner</rdf:li></rdf:Alt></dc:rights>"#,
        r#"</rdf:Description></rdf:RDF></x:xmpmeta>"#,
    );

    /// Little-endian TIFF with an orientation and an `Artist` tag.
    fn tiff() -> Vec<u8> {
        let mut out = b"II*\0\x08\0\0\0\x02\0".to_vec();
        out.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0]);
        out.extend_from_slice(&[0x3B, 0x01, 2, 0, 3, 0, 0, 0, b'M', b'e', 0, 0]);
        out.extend_from_slice(&[0; 4]);
        out
    }

    fn iptc() -> Vec<u8> {
        let mut out = b"Photoshop 3.0\x008BIM\x04\x04\0\0\0\0\0\x0B".to_vec();
        out.extend_from_slice(b"\x1C\x02\x6E\0\x06Credit");
        out
    }

    fn framed(control: u8, payload: &[u8]) -> Vec<u8> {
        let mut bytes = vec![control];
        bytes.extend_from_slice(payload);
        bytes
    }

    #[test]
    fn each_kind_reaches_its_sanitizer() {
        for policy in [MetadataPolicy::RightsOnly, MetadataPolicy::KeepSafe] {
            for (control, payload) in [(0, tiff()), (1, XMP.into()), (2, iptc())] {
                let bytes = framed(control, &payload);
                fuzz_sanitize_metadata(&bytes);
                let case = sanitize(split_metadata_case(&bytes).unwrap(), policy).unwrap();
                assert_eq!(case.exif.is_some(), control == 0);
                assert_eq!(case.xmp.is_some(), control != 0);
            }
        }
    }

    #[test]
    fn combined_framing_merges_iptc_into_xmp_and_clamps_lengths() {
        let (tiff, iptc) = (tiff(), iptc());
        let mut payload = Vec::new();
        for len in [tiff.len(), XMP.len()] {
            payload.extend_from_slice(&u16::try_from(len).unwrap().to_be_bytes());
        }
        payload.extend_from_slice(&tiff);
        payload.extend_from_slice(XMP.as_bytes());
        payload.extend_from_slice(&iptc);
        let bytes = framed(3, &payload);
        fuzz_sanitize_metadata(&bytes);
        let raw = split_metadata_case(&bytes).unwrap();
        assert_eq!(raw.exif, Some(tiff.as_slice()));
        assert_eq!(raw.xmp, Some(XMP.as_bytes()));
        assert_eq!(raw.iptc, Some(iptc.as_slice()));
        let case = sanitize(raw, MetadataPolicy::KeepSafe).unwrap();
        let xmp = String::from_utf8(case.xmp.unwrap()).unwrap();
        assert!(xmp.contains("Owner") && xmp.contains("Credit") && !xmp.contains("Orientation"));
        assert!(case.dropped_fields);

        let clamped = split_metadata_case(&[3, 0xFF, 0xFF, 0xFF, 0xFF, 7]).unwrap();
        assert_eq!(clamped.exif, Some([7_u8].as_slice()));
        assert_eq!(clamped.xmp, Some([].as_slice()));
        assert!(split_metadata_case(&[]).is_none());
        assert!(split_metadata_case(&vec![0; MAX_INPUT_BYTES + 2]).is_none());
    }

    #[test]
    fn character_data_sees_text_and_skips_markup() {
        let packet = "\u{FEFF}<?xpacket a='>'?><a b='>'>1 &amp;<!-- x --><![CDATA[<2>]]>\n&#x41;&#66;\u{A0}</a>\0";
        assert_eq!(character_data(packet.as_bytes()), "1&<2>AB\u{A0}");
    }

    #[test]
    fn stray_text_is_reported_and_an_unreported_loss_would_be_found() {
        let xmp = XMP
            .replace("<rdf:Description", "stray<rdf:Description")
            .replace(" tiff:Orientation=\"6\"", "");
        let bytes = framed(1, xmp.as_bytes());
        fuzz_sanitize_metadata(&bytes);
        for policy in [MetadataPolicy::RightsOnly, MetadataPolicy::KeepSafe] {
            let mut case = sanitize(split_metadata_case(&bytes).unwrap(), policy).unwrap();
            assert!(case.dropped_fields, "{policy:?}");
            case.dropped_fields = false;
            let check = || assert_no_silent_text_loss(policy, xmp.as_bytes(), &case);
            assert!(std::panic::catch_unwind(check).is_err(), "{policy:?}");
        }
    }

    #[test]
    #[should_panic(expected = "not a fixed point")]
    fn a_kept_orientation_would_be_reported() {
        let case = SanitizedCase {
            exif: Some(tiff()),
            xmp: None,
            dropped_fields: false,
        };
        assert_sanitized(MetadataPolicy::KeepSafe, &case);
    }
}
