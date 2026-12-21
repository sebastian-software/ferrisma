//! End-to-end tests for opt-in selective metadata preservation (EXIF / XMP /
//! IPTC) across all input formats (JPEG, WebP, PNG, AVIF, JPEG XL) and all
//! output formats (WebP, AVIF, JPEG XL, PNG), plus `Recipe` and CLI parity
//! (ADR-0052, Issue #666).
#![cfg(all(
    feature = "jpeg-read",
    feature = "webp-read",
    feature = "webp-write",
    feature = "png-read",
    feature = "png-write",
    feature = "jpeg-xl-read",
    feature = "jpeg-xl-write",
    feature = "avif-read",
    feature = "avif-write",
    feature = "icc"
))]

use std::collections::BTreeMap;

use ferrisma::pipeline::{
    AvifOptions, EncodeError, EncodeRequest, EncodedImage, EncoderBackend, Engine, ImageFormat,
    InputProfilePolicy, JpegXlLossless, JpegXlOptions, MetadataPolicy, NativeYuvPolicy,
    OutputFormat, OutputGeometry, OutputSettings, PngOptions, PreservedMetadata,
    ProcessingErrorKind, RowEncoder, Threads, TransformOptions, WebpOptions, transcode,
    transcode_with,
};
use ferrisma::recipe::{Crop, Quality, Recipe, Source};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const AVIF_DATA: &str = "codecs/libavif-rs/upstream/libavif/tests/data/";
const JXL_DATA: &str = "codecs/libjxl-rs/tests/data/";

fn read(path: &str) -> Vec<u8> {
    std::fs::read(format!("{ROOT}/{path}")).unwrap_or_else(|e| panic!("{path}: {e}"))
}

// ---------------------------------------------------------------------------
// Container read-back parsers for verification (WebP, PNG, JXL, AVIF, TIFF)
// ---------------------------------------------------------------------------

fn extract_webp_chunks(bytes: &[u8]) -> (u8, Option<Vec<u8>>, Option<Vec<u8>>) {
    assert!(bytes.len() >= 30 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP");
    assert_eq!(&bytes[12..16], b"VP8X");
    let flags = bytes[20];
    let mut at = 12_usize;
    let mut exif = None;
    let mut xmp = None;
    while at + 8 <= bytes.len() {
        let kind = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let payload = &bytes[at + 8..at + 8 + size];
        if kind == b"EXIF" {
            exif = Some(payload.to_vec());
        } else if kind == b"XMP " {
            xmp = Some(payload.to_vec());
        }
        at += 8 + size + (size & 1);
    }
    (flags, exif, xmp)
}

fn extract_png_chunks(bytes: &[u8]) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let mut at = 8_usize;
    let mut exif = None;
    let mut xmp = None;
    while at + 12 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let kind = &bytes[at + 4..at + 8];
        let payload = &bytes[at + 8..at + 8 + len];
        if kind == b"eXIf" {
            exif = Some(payload.to_vec());
        } else if kind == b"iTXt"
            && let Some(rest) = payload.strip_prefix(b"XML:com.adobe.xmp\0\0\0\0\0")
        {
            xmp = Some(rest.to_vec());
        }
        at += 12 + len;
    }
    (exif, xmp)
}

fn extract_jxl_boxes(bytes: &[u8]) -> (bool, Option<Vec<u8>>, Option<Vec<u8>>) {
    const JXL_SIG: &[u8] = b"\0\0\0\x0cJXL \r\n\x87\n";
    if !bytes.starts_with(JXL_SIG) {
        return (false, None, None);
    }
    let mut at = 0_usize;
    let mut exif = None;
    let mut xmp = None;
    while at + 8 <= bytes.len() {
        let raw_size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        let kind = &bytes[at + 4..at + 8];
        let (hdr, total) = match raw_size {
            0 => (8, bytes.len() - at),
            1 => (
                16,
                usize::try_from(u64::from_be_bytes(
                    bytes[at + 8..at + 16].try_into().unwrap(),
                ))
                .unwrap(),
            ),
            n => (8, n as usize),
        };
        let payload = &bytes[at + hdr..at + total];
        if kind == b"Exif" {
            assert!(payload.len() >= 4, "JXL Exif box missing 4-byte offset");
            let off = u32::from_be_bytes(payload[..4].try_into().unwrap()) as usize;
            exif = Some(payload[4 + off..].to_vec());
        } else if kind == b"xml " {
            xmp = Some(payload.to_vec());
        }
        at += total;
    }
    (true, exif, xmp)
}

fn extract_avif_metadata(bytes: &[u8]) -> (Option<Vec<u8>>, Option<Vec<u8>>, u32) {
    let (decoder, info) = ferrisma_avif_read::Decoder::parse_strict(
        bytes,
        100_000_000,
        ferrisma_avif_read::Codec::Dav1d,
    )
    .expect("parse written AVIF");
    (
        decoder.exif().map(<[u8]>::to_vec),
        decoder.xmp().map(<[u8]>::to_vec),
        info.transform_flags,
    )
}

fn extract_output_metadata(
    format: OutputFormat,
    bytes: &[u8],
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    match format {
        OutputFormat::WebP => {
            let (flags, exif, xmp) = extract_webp_chunks(bytes);
            assert_eq!(flags & 0x08 != 0, exif.is_some(), "WebP VP8X EXIF flag");
            assert_eq!(flags & 0x04 != 0, xmp.is_some(), "WebP VP8X XMP flag");
            (exif, xmp)
        }
        OutputFormat::Png => extract_png_chunks(bytes),
        OutputFormat::JpegXl => {
            let (_is_container, exif, xmp) = extract_jxl_boxes(bytes);
            (exif, xmp)
        }
        OutputFormat::Avif => {
            let (exif, xmp, transform_flags) = extract_avif_metadata(bytes);
            // Orientation is baked into pixels; irot/imir must stay cleared.
            assert_eq!(transform_flags & 0x06, 0, "AVIF must not emit irot/imir");
            (exif, xmp)
        }
        _ => unreachable!(),
    }
}

type ParsedTiff = (BTreeMap<u16, Vec<u8>>, BTreeMap<u16, Vec<u8>>, u32);

/// Parse TIFF IFD0 and optional `ExifIFD` (`0x8769`) tags and raw values for test
/// assertions.
fn parse_tiff_tags(tiff: &[u8]) -> ParsedTiff {
    let little = match &tiff[..2] {
        b"II" => true,
        b"MM" => false,
        other => panic!("invalid TIFF header: {other:?}"),
    };
    let u16_at = |off: usize| -> u16 {
        let b: [u8; 2] = tiff[off..off + 2].try_into().unwrap();
        if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        }
    };
    let u32_at = |off: usize| -> u32 {
        let b: [u8; 4] = tiff[off..off + 4].try_into().unwrap();
        if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }
    };
    assert_eq!(u16_at(2), 42);
    let ifd0_off = u32_at(4) as usize;
    let type_size = |t: u16| -> usize {
        match t {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 | 11 => 4,
            5 | 10 | 12 => 8,
            other => panic!("unexpected TIFF type {other}"),
        }
    };
    let read_ifd = |off: usize| -> (BTreeMap<u16, Vec<u8>>, u32) {
        let count = usize::from(u16_at(off));
        let mut map = BTreeMap::new();
        for i in 0..count {
            let p = off + 2 + i * 12;
            let tag = u16_at(p);
            let ftype = u16_at(p + 2);
            let cnt = u32_at(p + 4) as usize;
            let len = cnt * type_size(ftype);
            let val = if len <= 4 {
                tiff[p + 8..p + 8 + len].to_vec()
            } else {
                let voff = u32_at(p + 8) as usize;
                tiff[voff..voff + len].to_vec()
            };
            map.insert(tag, val);
        }
        let next = u32_at(off + 2 + count * 12);
        (map, next)
    };
    let (ifd0, next_ifd) = read_ifd(ifd0_off);
    let sub = if let Some(ptr) = ifd0.get(&0x8769) {
        let b: [u8; 4] = ptr.as_slice().try_into().unwrap();
        let sub_off = if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        } as usize;
        read_ifd(sub_off).0
    } else {
        BTreeMap::new()
    };
    (ifd0, sub, next_ifd)
}

/// Build a synthetic little-endian TIFF with IFD0 tags, optional `ExifIFD` tags,
/// optional GPS pointer (`0x8825`), and optional IFD1 thumbnail chain.
fn build_test_tiff(
    ifd0_entries: &[(u16, u16, u32, &[u8])],
    exif_entries: &[(u16, u16, u32, &[u8])],
    with_ifd1: bool,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42_u16.to_le_bytes());
    out.extend_from_slice(&8_u32.to_le_bytes());

    let mut all0: Vec<(u16, u16, u32, Vec<u8>)> = ifd0_entries
        .iter()
        .map(|&(t, ty, c, v)| (t, ty, c, v.to_vec()))
        .collect();
    let has_sub = !exif_entries.is_empty();
    if has_sub {
        all0.push((0x8769, 4, 1, vec![0; 4]));
    }
    all0.sort_by_key(|e| e.0);

    let ifd0_table_len = 2 + all0.len() * 12 + 4;
    let mut ifd0_data = Vec::new();
    let mut ptr_patch_pos = None;
    out.extend_from_slice(&u16::try_from(all0.len()).unwrap().to_le_bytes());
    for (tag, ty, cnt, val) in &all0 {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&cnt.to_le_bytes());
        if *tag == 0x8769 {
            ptr_patch_pos = Some(out.len());
            out.extend_from_slice(&0_u32.to_le_bytes());
        } else if val.len() <= 4 {
            let mut inline = [0_u8; 4];
            inline[..val.len()].copy_from_slice(val);
            out.extend_from_slice(&inline);
        } else {
            let off = u32::try_from(8 + ifd0_table_len + ifd0_data.len()).unwrap();
            out.extend_from_slice(&off.to_le_bytes());
            ifd0_data.extend_from_slice(val);
            if val.len() & 1 == 1 {
                ifd0_data.push(0);
            }
        }
    }
    let next_ifd_patch_pos = out.len();
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&ifd0_data);

    if has_sub {
        let sub_off = u32::try_from(out.len()).unwrap();
        let pos = ptr_patch_pos.unwrap();
        out[pos..pos + 4].copy_from_slice(&sub_off.to_le_bytes());
        let mut all_sub: Vec<(u16, u16, u32, Vec<u8>)> = exif_entries
            .iter()
            .map(|&(t, ty, c, v)| (t, ty, c, v.to_vec()))
            .collect();
        all_sub.sort_by_key(|e| e.0);
        let sub_table_len = 2 + all_sub.len() * 12 + 4;
        let mut sub_data = Vec::new();
        out.extend_from_slice(&u16::try_from(all_sub.len()).unwrap().to_le_bytes());
        for (tag, ty, cnt, val) in &all_sub {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&cnt.to_le_bytes());
            if val.len() <= 4 {
                let mut inline = [0_u8; 4];
                inline[..val.len()].copy_from_slice(val);
                out.extend_from_slice(&inline);
            } else {
                let off = u32::try_from(sub_off as usize + sub_table_len + sub_data.len()).unwrap();
                out.extend_from_slice(&off.to_le_bytes());
                sub_data.extend_from_slice(val);
                if val.len() & 1 == 1 {
                    sub_data.push(0);
                }
            }
        }
        out.extend_from_slice(&0_u32.to_le_bytes());
        out.extend_from_slice(&sub_data);
    }

    if with_ifd1 {
        let ifd1_off = u32::try_from(out.len()).unwrap();
        out[next_ifd_patch_pos..next_ifd_patch_pos + 4].copy_from_slice(&ifd1_off.to_le_bytes());
        out.extend_from_slice(&1_u16.to_le_bytes());
        out.extend_from_slice(&0x0201_u16.to_le_bytes());
        out.extend_from_slice(&4_u16.to_le_bytes());
        out.extend_from_slice(&1_u32.to_le_bytes());
        out.extend_from_slice(&0_u32.to_le_bytes());
        out.extend_from_slice(&0_u32.to_le_bytes());
    }
    out
}

/// Inject APP1 EXIF, APP1 XMP, and/or APP13 IPTC segments right after SOI of a
/// clean JPEG (`tests/fixtures/sample.jpg`).
fn inject_jpeg_segments(
    base_jpeg: &[u8],
    exif_tiff: Option<&[u8]>,
    xmp: Option<&[u8]>,
    app13_iptc: Option<&[u8]>,
) -> Vec<u8> {
    assert_eq!(&base_jpeg[..2], b"\xff\xd8");
    let mut out = vec![0xff, 0xd8];
    let mut push_seg = |marker: u8, prefix: &[u8], payload: &[u8]| {
        let len = u16::try_from(2 + prefix.len() + payload.len()).unwrap();
        out.push(0xff);
        out.push(marker);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(prefix);
        out.extend_from_slice(payload);
    };
    if let Some(tiff) = exif_tiff {
        push_seg(0xe1, b"Exif\0\0", tiff);
    }
    if let Some(xmp_bytes) = xmp {
        push_seg(0xe1, b"http://ns.adobe.com/xap/1.0/\0", xmp_bytes);
    }
    if let Some(iptc) = app13_iptc {
        push_seg(0xed, b"", iptc);
    }
    out.extend_from_slice(&base_jpeg[2..]);
    out
}

fn fast_settings(format: OutputFormat) -> OutputSettings {
    match format {
        OutputFormat::WebP => OutputSettings::WebP(WebpOptions::default()),
        OutputFormat::Avif => OutputSettings::Avif(AvifOptions::default().with_speed(10)),
        OutputFormat::JpegXl => {
            OutputSettings::JpegXl(JpegXlOptions::Lossless(JpegXlLossless::default()))
        }
        OutputFormat::Png => OutputSettings::Png(PngOptions::default()),
        _ => unreachable!(),
    }
}

fn all_output_formats() -> [OutputFormat; 4] {
    [
        OutputFormat::WebP,
        OutputFormat::Avif,
        OutputFormat::JpegXl,
        OutputFormat::Png,
    ]
}

// ---------------------------------------------------------------------------
// 1. DropAll default unchanged across all formats
// ---------------------------------------------------------------------------

#[test]
fn drop_all_default_keeps_output_bytes_and_discards_unchanged_across_all_formats() {
    let jpeg = read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg"));
    for fmt in all_output_formats() {
        let opts_default = TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 12,
        })
        .with_output(fast_settings(fmt))
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_transform_threads(Threads::ONE);
        let opts_explicit = opts_default
            .clone()
            .with_metadata_policy(MetadataPolicy::DropAll);

        let a = transcode(&jpeg, ImageFormat::Jpeg, &opts_default).unwrap();
        let b = transcode(&jpeg, ImageFormat::Jpeg, &opts_explicit).unwrap();
        assert_eq!(a.bytes, b.bytes, "{fmt:?} DropAll must be byte-identical");
        assert_eq!(a.report.metadata_policy, MetadataPolicy::DropAll);
        assert_eq!(a.report.preserved_metadata, PreservedMetadata::default());
        assert!(
            a.report
                .discarded
                .contains(ferrisma::pipeline::Discarded::Exif)
        );
        assert!(
            a.report
                .discarded
                .contains(ferrisma::pipeline::Discarded::Xmp)
        );

        let (exif, xmp) = extract_output_metadata(fmt, &a.bytes);
        assert!(exif.is_none(), "{fmt:?} DropAll must emit no EXIF");
        assert!(xmp.is_none(), "{fmt:?} DropAll must emit no XMP");
        if fmt == OutputFormat::JpegXl {
            assert!(
                a.bytes.starts_with(b"\xff\x0a"),
                "JXL DropAll must keep bare codestream"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 2. KeepSafe end-to-end across WebP, AVIF, JPEG XL (lossy & lossless), PNG
// ---------------------------------------------------------------------------

#[test]
#[allow(clippy::too_many_lines)]
fn keep_safe_preserves_sanitized_exif_and_xmp_from_jpeg_to_all_outputs_and_round_trips_cleanly() {
    let jpeg = read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg"));

    for (label, settings) in [
        ("webp", fast_settings(OutputFormat::WebP)),
        ("avif", fast_settings(OutputFormat::Avif)),
        ("jxl-lossless", fast_settings(OutputFormat::JpegXl)),
        (
            "jxl-lossy",
            OutputSettings::JpegXl(JpegXlOptions::default()),
        ),
        ("png", fast_settings(OutputFormat::Png)),
    ] {
        let fmt = settings.format();
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: 24,
            height: 18,
        })
        .with_output(settings)
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_transform_threads(Threads::ONE);

        let out =
            transcode(&jpeg, ImageFormat::Jpeg, &opts).unwrap_or_else(|e| panic!("{label}: {e}"));
        assert_eq!(out.report.metadata_policy, MetadataPolicy::KeepSafe);
        assert!(out.report.preserved_metadata.exif, "{label} exif preserved");
        assert!(out.report.preserved_metadata.xmp, "{label} xmp preserved");
        // paris_exif_xmp_icc.jpg has GPS, PixelX/YDimension, XResolution, dc:Format -> partial drop!
        assert!(
            out.report
                .discarded
                .contains(ferrisma::pipeline::Discarded::Exif),
            "{label}: stripped GPS/dimension EXIF tags must be reported"
        );
        assert!(
            out.report
                .discarded
                .contains(ferrisma::pipeline::Discarded::Xmp),
            "{label}: stripped dc:Format XMP property must be reported"
        );

        let (exif, xmp) = extract_output_metadata(fmt, &out.bytes);
        let exif = exif.unwrap_or_else(|| panic!("{label} missing emitted EXIF"));
        let xmp = xmp.unwrap_or_else(|| panic!("{label} missing emitted XMP"));

        let (ifd0, sub, next_ifd) = parse_tiff_tags(&exif);
        assert_eq!(next_ifd, 0, "{label}: IFD1 must be stripped");
        assert!(
            !ifd0.contains_key(&0x0112),
            "{label}: Orientation must be omitted"
        );
        assert!(
            !ifd0.contains_key(&0x8825),
            "{label}: GPSInfo must be stripped"
        );
        assert!(
            !ifd0.contains_key(&0x011A),
            "{label}: XResolution must be stripped"
        );
        assert!(
            !sub.contains_key(&0xA002),
            "{label}: PixelXDimension must be stripped"
        );
        assert!(
            !sub.contains_key(&0xA003),
            "{label}: PixelYDimension must be stripped"
        );
        assert!(
            !sub.contains_key(&0xA001),
            "{label}: ColorSpace must be stripped"
        );
        assert!(ifd0.contains_key(&0x010F), "{label}: Make preserved");
        assert!(ifd0.contains_key(&0x0110), "{label}: Model preserved");
        assert!(sub.contains_key(&0x8827), "{label}: ISO preserved");
        assert!(sub.contains_key(&0xA434), "{label}: LensModel preserved");

        let xmp_str = std::str::from_utf8(&xmp).expect("valid UTF-8 XMP");
        assert!(xmp_str.contains("GIMP 2.10"), "{label}: safe XMP preserved");
        assert!(
            !xmp_str.contains("image/jpeg"),
            "{label}: stale dc:Format stripped"
        );

        // Second-generation round-trip from the emitted output under KeepSafe:
        // zero EXIF or XMP fields should be dropped, so Discarded::Exif and
        // Discarded::Xmp must both be absent!
        let in_fmt = match fmt {
            OutputFormat::WebP => ImageFormat::WebP,
            OutputFormat::Avif => ImageFormat::Avif,
            OutputFormat::JpegXl => ImageFormat::JpegXl,
            OutputFormat::Png => ImageFormat::Png,
            _ => unreachable!(),
        };
        let rt_opts = TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 12,
        })
        .with_output(fast_settings(OutputFormat::Png))
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_transform_threads(Threads::ONE);
        let rt = transcode(&out.bytes, in_fmt, &rt_opts)
            .unwrap_or_else(|e| panic!("{label} round-trip: {e}"));
        assert!(rt.report.preserved_metadata.exif, "{label} rt exif");
        assert!(rt.report.preserved_metadata.xmp, "{label} rt xmp");
        assert!(
            !rt.report
                .discarded
                .contains(ferrisma::pipeline::Discarded::Exif),
            "{label} round-trip should not report Discarded::Exif: {:?}",
            rt.report.discarded
        );
        assert!(
            !rt.report
                .discarded
                .contains(ferrisma::pipeline::Discarded::Xmp),
            "{label} round-trip should not report Discarded::Xmp: {:?}",
            rt.report.discarded
        );
    }
}

// ---------------------------------------------------------------------------
// 3. RightsOnly allowlist & IPTC-IIM attribution mapping across all outputs
// ---------------------------------------------------------------------------

#[test]
#[allow(clippy::too_many_lines)]
fn rights_only_keeps_only_attribution_and_copyright_across_all_outputs_and_maps_iptc() {
    let base_jpeg = read("tests/fixtures/sample.jpg");
    let orient6 = 6_u16.to_le_bytes();
    let width = 1000_u32.to_le_bytes();
    let cs = 1_u16.to_le_bytes();
    let iso = 200_u16.to_le_bytes();
    let tiff = build_test_tiff(
        &[
            (0x0100, 4, 1, &width),
            (0x010F, 2, 6, b"Nikon\0"),
            (0x0110, 2, 3, b"Z8\0"),
            (0x0112, 3, 1, &orient6),
            (0x013B, 2, 9, b"Jane Doe\0"),
            (0x8298, 2, 18, b"(c) 2026 Jane Doe\0"),
        ],
        &[
            (0x8827, 3, 1, &iso),
            (0x927C, 7, 12, b"MAKERNOTE123"),
            (0xA001, 3, 1, &cs),
            (0xA002, 4, 1, &width),
        ],
        true,
    );
    let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
      <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
        <rdf:Description rdf:about=""
          xmlns:dc="http://purl.org/dc/elements/1.1/"
          xmlns:tiff="http://ns.adobe.com/tiff/1.0/"
          xmlns:exif="http://ns.adobe.com/exif/1.0/"
          xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
          xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/"
          xmlns:xmpRights="http://ns.adobe.com/xap/1.0/rights/"
          tiff:Orientation="6"
          exif:PixelXDimension="1000"
          exif:GPSLatitude="52,31.2N"
          crs:CropTop="0.25"
          photoshop:ICCProfile="Display P3"
          photoshop:Credit="Jane Studio"
          xmpRights:Marked="True">
          <dc:rights><rdf:Alt><rdf:li xml:lang="x-default">All Rights Reserved 2026</rdf:li></rdf:Alt></dc:rights>
          <dc:title><rdf:Alt><rdf:li xml:lang="x-default">Private Draft Title</rdf:li></rdf:Alt></dc:title>
        </rdf:Description>
      </rdf:RDF>
    </x:xmpmeta>"#;

    // Also include IPTC APP13 with By-line (2:80) and Source (2:115) not present in XMP.
    let mut iim = Vec::new();
    let mut push_ds = |rec: u8, ds: u8, val: &[u8]| {
        iim.push(0x1C);
        iim.push(rec);
        iim.push(ds);
        iim.extend_from_slice(&u16::try_from(val.len()).unwrap().to_be_bytes());
        iim.extend_from_slice(val);
    };
    push_ds(1, 90, b"\x1b%G");
    push_ds(2, 80, b"IPTC Photographer");
    push_ds(2, 115, b"IPTC Wire Agency");
    push_ds(2, 120, b"Caption omitted in RightsOnly");

    let mut app13 = b"Photoshop 3.0\08BIM".to_vec();
    app13.extend_from_slice(&0x0404_u16.to_be_bytes());
    app13.extend_from_slice(&[0, 0]);
    app13.extend_from_slice(&u32::try_from(iim.len()).unwrap().to_be_bytes());
    app13.extend_from_slice(&iim);

    let jpeg = inject_jpeg_segments(&base_jpeg, Some(&tiff), Some(xmp), Some(&app13));

    for fmt in all_output_formats() {
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(fast_settings(fmt))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_metadata_policy(MetadataPolicy::RightsOnly)
        .with_transform_threads(Threads::ONE);

        let out =
            transcode(&jpeg, ImageFormat::Jpeg, &opts).unwrap_or_else(|e| panic!("{fmt:?}: {e}"));
        assert_eq!(out.report.metadata_policy, MetadataPolicy::RightsOnly);
        assert!(out.report.preserved_metadata.exif);
        assert!(out.report.preserved_metadata.xmp);
        // Raw APP13 + stripped non-rights EXIF/XMP fields are reported.
        assert!(
            out.report
                .discarded
                .contains(ferrisma::pipeline::Discarded::Exif)
        );
        assert!(
            out.report
                .discarded
                .contains(ferrisma::pipeline::Discarded::Xmp)
        );
        assert!(
            out.report
                .discarded
                .contains(ferrisma::pipeline::Discarded::OtherMetadata)
        );

        let (exif, xmp_out) = extract_output_metadata(fmt, &out.bytes);
        let (ifd0, sub, next_ifd) = parse_tiff_tags(exif.as_deref().unwrap());
        assert_eq!(next_ifd, 0);
        assert_eq!(
            ifd0.keys().copied().collect::<Vec<_>>(),
            vec![0x013B, 0x8298]
        );
        assert!(sub.is_empty());
        assert_eq!(ifd0[&0x013B], b"Jane Doe\0");
        assert_eq!(ifd0[&0x8298], b"(c) 2026 Jane Doe\0");

        let xmp_str = std::str::from_utf8(xmp_out.as_deref().unwrap()).unwrap();
        assert!(xmp_str.contains("All Rights Reserved 2026"));
        assert!(xmp_str.contains("Jane Studio"));
        assert!(xmp_str.contains("Marked=\"True\""));
        // Mapped from IPTC-IIM:
        assert!(xmp_str.contains("IPTC Photographer"));
        assert!(xmp_str.contains("IPTC Wire Agency"));
        // Stripped:
        assert!(!xmp_str.contains("Private Draft Title"));
        assert!(!xmp_str.contains("Caption omitted in RightsOnly"));
        assert!(!xmp_str.contains("Orientation"));
        assert!(!xmp_str.contains("PixelXDimension"));
        assert!(!xmp_str.contains("GPSLatitude"));
        assert!(!xmp_str.contains("CropTop"));
        assert!(!xmp_str.contains("Display P3"));
    }
}

// ---------------------------------------------------------------------------
// 4. Oriented inputs never emit non-identity Orientation after auto-orient
// ---------------------------------------------------------------------------

#[test]
fn oriented_inputs_never_emit_non_identity_orientation_after_auto_orient() {
    // 1. Real oriented JPEG carrying only Orientation=6 -> no EXIF block emitted.
    let orient_only = read("tests/fixtures/orientation/jpeg-6.jpg");
    for fmt in all_output_formats() {
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(fast_settings(fmt))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_transform_threads(Threads::ONE);
        let out = transcode(&orient_only, ImageFormat::Jpeg, &opts).unwrap();
        assert!(
            !out.report.preserved_metadata.exif,
            "{fmt:?}: orientation-only EXIF should emit no EXIF block"
        );
        let (exif, _) = extract_output_metadata(fmt, &out.bytes);
        assert!(exif.is_none());
    }

    // 2. Oriented JPEG (`paris_exif_orientation_5.jpg`) with camera metadata ->
    // pixels upright, Orientation tag omitted, camera tags preserved.
    let paris_o5 = read(&format!("{AVIF_DATA}paris_exif_orientation_5.jpg"));
    for fmt in all_output_formats() {
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(fast_settings(fmt))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_transform_threads(Threads::ONE);
        let out = transcode(&paris_o5, ImageFormat::Jpeg, &opts).unwrap();
        let (exif, _) = extract_output_metadata(fmt, &out.bytes);
        if let Some(tiff) = exif {
            let (ifd0, _, _) = parse_tiff_tags(&tiff);
            assert!(
                !ifd0.contains_key(&0x0112),
                "{fmt:?}: Orientation must never be emitted as 5/6/8"
            );
        }
    }

    // 3. Minimal clean EXIF with ONLY Artist + Orientation=6 -> after
    // orientation is applied, Artist survives and Discarded::Exif is CLEARED!
    let base_jpeg = read("tests/fixtures/sample.jpg");
    let orient6 = 6_u16.to_le_bytes();
    let tiff = build_test_tiff(
        &[(0x0112, 3, 1, &orient6), (0x013B, 2, 6, b"Clara\0")],
        &[],
        false,
    );
    let jpeg = inject_jpeg_segments(&base_jpeg, Some(&tiff), None, None);
    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(fast_settings(OutputFormat::Png))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_metadata_policy(MetadataPolicy::RightsOnly)
    .with_transform_threads(Threads::ONE);
    let out = transcode(&jpeg, ImageFormat::Jpeg, &opts).unwrap();
    assert!(out.report.preserved_metadata.exif);
    assert!(
        !out.report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Exif),
        "all non-orientation EXIF tags survived, so Discarded::Exif must be absent"
    );
    let (exif, _) = extract_output_metadata(OutputFormat::Png, &out.bytes);
    let (ifd0, _, _) = parse_tiff_tags(exif.as_deref().unwrap());
    assert_eq!(ifd0.keys().copied().collect::<Vec<_>>(), vec![0x013B]);
}

// ---------------------------------------------------------------------------
// 5. Real AVIF, PNG, and JPEG XL inputs + NativeYuvPolicy AVIF-to-AVIF
// ---------------------------------------------------------------------------

#[test]
#[allow(clippy::too_many_lines)]
fn avif_and_png_and_jxl_inputs_preserve_metadata_into_every_output_format() {
    // Seed a standard PNG (with `eXIf` + `iTXt` `XML:com.adobe.xmp`) from the real JPEG fixture,
    // and also test the repository's post-IDAT `eXIf` PNG fixture (`paris_icc_exif_xmp_at_end.png`).
    let jpeg = read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg"));
    let seed_png_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(fast_settings(OutputFormat::Png))
    .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
    .with_metadata_policy(MetadataPolicy::KeepSafe)
    .with_transform_threads(Threads::ONE);
    let std_png = transcode(&jpeg, ImageFormat::Jpeg, &seed_png_opts).unwrap();

    let avif_bytes = read(&format!("{AVIF_DATA}paris_icc_exif_xmp.avif"));
    let jxl_bytes = read(&format!("{JXL_DATA}decode-test/1x1_exif_xmp.jxl"));
    let post_idat_png = read(&format!("{AVIF_DATA}paris_icc_exif_xmp_at_end.png"));

    let inputs: [(&str, &[u8], ImageFormat, InputProfilePolicy, bool); 4] = [
        (
            "paris_icc_exif_xmp.avif",
            &avif_bytes,
            ImageFormat::Avif,
            InputProfilePolicy::UseRenderedIcc,
            true,
        ),
        (
            "standard_exif_xmp.png",
            &std_png.bytes,
            ImageFormat::Png,
            InputProfilePolicy::Strict,
            true,
        ),
        (
            "paris_icc_exif_xmp_at_end.png",
            &post_idat_png,
            ImageFormat::Png,
            InputProfilePolicy::UseRenderedIcc,
            false,
        ),
        (
            "1x1_exif_xmp.jxl",
            &jxl_bytes,
            ImageFormat::JpegXl,
            InputProfilePolicy::Strict,
            true,
        ),
    ];

    for (label, bytes, in_fmt, profile_policy, expect_xmp) in inputs {
        for out_fmt in all_output_formats() {
            let opts = TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(fast_settings(out_fmt))
            .with_profile_policy(profile_policy)
            .with_metadata_policy(MetadataPolicy::KeepSafe)
            .with_transform_threads(Threads::ONE);
            let out = transcode(bytes, in_fmt, &opts)
                .unwrap_or_else(|e| panic!("{in_fmt:?}->{out_fmt:?} ({label}): {e}"));
            assert!(
                out.report.preserved_metadata.exif,
                "{in_fmt:?}->{out_fmt:?} ({label}) should preserve EXIF"
            );
            assert_eq!(
                out.report.preserved_metadata.xmp, expect_xmp,
                "{in_fmt:?}->{out_fmt:?} ({label}) XMP preservation mismatch"
            );
            let (exif, xmp) = extract_output_metadata(out_fmt, &out.bytes);
            assert!(
                exif.is_some(),
                "{in_fmt:?}->{out_fmt:?} ({label}) EXIF chunk/box"
            );
            assert_eq!(
                xmp.is_some(),
                expect_xmp,
                "{in_fmt:?}->{out_fmt:?} ({label}) XMP chunk/box mismatch"
            );
        }
    }

    // NativeYuvPolicy::GammaDomainStrict AVIF-to-AVIF preserves sanitized EXIF & XMP!
    // Build a clean sRGB CICP AVIF with EXIF & XMP first via KeepSafe from paris_exif_xmp_icc.jpg.
    let seed_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(OutputSettings::Avif(
        AvifOptions::default()
            .with_speed(10)
            .with_chroma(ferrisma::pipeline::ChromaSubsampling::Yuv420),
    ))
    .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
    .with_metadata_policy(MetadataPolicy::KeepSafe)
    .with_transform_threads(Threads::ONE);
    let seed_avif = transcode(&jpeg, ImageFormat::Jpeg, &seed_opts).unwrap();

    let native_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(OutputSettings::Avif(
        AvifOptions::default()
            .with_speed(10)
            .with_chroma(ferrisma::pipeline::ChromaSubsampling::Yuv420),
    ))
    .with_profile_policy(InputProfilePolicy::Strict)
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
    .with_metadata_policy(MetadataPolicy::KeepSafe)
    .with_transform_threads(Threads::ONE);
    let native_out = transcode(&seed_avif.bytes, ImageFormat::Avif, &native_opts).unwrap();
    assert!(native_out.report.preserved_metadata.exif);
    assert!(native_out.report.preserved_metadata.xmp);
    assert!(
        !native_out
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Exif)
    );
    assert!(
        !native_out
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Xmp)
    );
    let (exif, xmp) = extract_output_metadata(OutputFormat::Avif, &native_out.bytes);
    assert!(exif.is_some());
    assert!(xmp.is_some());
}

struct DummyBackend;
struct DummyRowEncoder;

impl RowEncoder for DummyRowEncoder {
    fn write_row(&mut self, _y: u32, _rgba: &[u8]) -> Result<(), EncodeError> {
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        Ok(EncodedImage::new(
            OutputFormat::Png,
            vec![1, 2, 3],
            0,
            false,
        ))
    }
}

impl EncoderBackend for DummyBackend {
    fn format(&self) -> OutputFormat {
        OutputFormat::Png
    }
    fn name(&self) -> &'static str {
        "dummy-no-metadata"
    }
    fn begin(&self, _request: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        Ok(Box::new(DummyRowEncoder))
    }
}

// ---------------------------------------------------------------------------
// 6. max_output_bytes, malformed metadata, and external backend contract
// ---------------------------------------------------------------------------

#[test]
fn max_output_bytes_and_malformed_metadata_fail_closed() {
    let jpeg = read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg"));

    // 1. max_output_bytes enforced when metadata pushes output over the limit.
    for fmt in all_output_formats() {
        let base_opts = TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(fast_settings(fmt))
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_transform_threads(Threads::ONE);
        let full = transcode(&jpeg, ImageFormat::Jpeg, &base_opts).unwrap();
        let tight = base_opts.with_max_output_bytes(full.bytes.len() - 1);
        let err = transcode(&jpeg, ImageFormat::Jpeg, &tight).unwrap_err();
        assert_eq!(
            err.kind(),
            ProcessingErrorKind::OutputLimitExceeded,
            "{fmt:?}: expected OutputLimitExceeded, got {err:?}"
        );
    }

    // 2. Malformed XMP (DOCTYPE/XXE) fails closed under KeepSafe, ignored under DropAll.
    let base_jpeg = read("tests/fixtures/sample.jpg");
    let bad_xmp = b"<!DOCTYPE x [<!ENTITY a \"b\">]><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>";
    let hostile = inject_jpeg_segments(&base_jpeg, None, Some(bad_xmp), None);

    let drop_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(fast_settings(OutputFormat::Png))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_metadata_policy(MetadataPolicy::DropAll);
    assert!(transcode(&hostile, ImageFormat::Jpeg, &drop_opts).is_ok());

    let safe_opts = drop_opts.with_metadata_policy(MetadataPolicy::KeepSafe);
    let err = transcode(&hostile, ImageFormat::Jpeg, &safe_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::MalformedInput);

    // 3. External EncoderBackend with default supports_metadata() == false
    // must keep Discarded::Exif/Xmp reported and preserved_metadata empty.
    let ext_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(fast_settings(OutputFormat::Png))
    .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
    .with_metadata_policy(MetadataPolicy::KeepSafe);
    let ext_out = transcode_with(&jpeg, ImageFormat::Jpeg, &ext_opts, &DummyBackend).unwrap();
    assert_eq!(
        ext_out.report.preserved_metadata,
        PreservedMetadata::default()
    );
    assert!(
        ext_out
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Exif)
    );
    assert!(
        ext_out
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Xmp)
    );
}

// ---------------------------------------------------------------------------
// 7. Recipe and CLI parity + RecipeHash determinism
// ---------------------------------------------------------------------------

#[test]
fn recipe_and_cli_metadata_policy_parity_and_hash_stability() {
    let base = Recipe::new()
        .variant(Crop::full())
        .widths([16])
        .formats([OutputFormat::Png, OutputFormat::WebP])
        .quality(Quality::High)
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc);
    let rights = base
        .clone()
        .with_metadata_policy(MetadataPolicy::RightsOnly);
    let safe = base.clone().with_metadata_policy(MetadataPolicy::KeepSafe);

    assert_ne!(base.hash(), rights.hash());
    assert_ne!(rights.hash(), safe.hash());
    assert_ne!(base.hash(), safe.hash());
    assert!(
        base.canonical_json()
            .contains("\"metadata_policy\":\"drop\"")
    );
    assert!(
        rights
            .canonical_json()
            .contains("\"metadata_policy\":\"rights\"")
    );
    assert!(
        safe.canonical_json()
            .contains("\"metadata_policy\":\"safe\"")
    );

    let jpeg = read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg"));
    let engine = Engine::new(Threads::ONE).unwrap();
    let out = engine
        .run(Source::bytes(&jpeg, ImageFormat::Jpeg), &safe)
        .unwrap();
    assert_eq!(out.targets.len(), 2);
    for target in &out.targets {
        assert_eq!(target.report.metadata_policy, MetadataPolicy::KeepSafe);
        assert!(target.report.preserved_metadata.exif);
        assert!(target.report.preserved_metadata.xmp);
        let (exif, xmp) = extract_output_metadata(target.format, &target.bytes);
        assert!(exif.is_some());
        assert!(xmp.is_some());
    }

    // CLI parity: `--metadata=safe` writes sanitized EXIF & XMP and reports
    // `metadata_policy=safe metadata_preserved=exif,xmp`.
    let tmp = std::env::temp_dir().join(format!("ferrisma-meta-cli-{}.png", std::process::id()));
    let bin = env!("CARGO_BIN_EXE_ferrisma");
    let cmd_out = std::process::Command::new(bin)
        .args([
            &format!("{ROOT}/{AVIF_DATA}paris_exif_xmp_icc.jpg"),
            tmp.to_str().unwrap(),
            "16",
            "12",
            "--use-rendered-icc",
            "--metadata=safe",
        ])
        .output()
        .expect("run ferrisma cli");
    assert!(
        cmd_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&cmd_out.stderr)
    );
    let report = String::from_utf8(cmd_out.stdout).unwrap();
    assert!(report.contains("metadata_policy=safe"), "{report}");
    assert!(report.contains("metadata_preserved=exif,xmp"), "{report}");

    let cli_bytes = std::fs::read(&tmp).unwrap();
    let _ = std::fs::remove_file(&tmp);
    let (exif, xmp) = extract_output_metadata(OutputFormat::Png, &cli_bytes);
    assert!(exif.is_some());
    assert!(xmp.is_some());

    // Duplicate `--metadata=` flag is rejected with exit status 2 before reading input.
    let dup_out = std::process::Command::new(bin)
        .args([
            "nonexistent.jpg",
            "out.png",
            "16",
            "12",
            "--metadata=drop",
            "--metadata=safe",
        ])
        .output()
        .expect("run ferrisma cli with duplicate --metadata");
    assert_eq!(dup_out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&dup_out.stderr).contains("--metadata"),
        "stderr: {}",
        String::from_utf8_lossy(&dup_out.stderr)
    );
}
