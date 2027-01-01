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
use std::sync::Mutex;
use std::time::{Duration, Instant};

use ferrisma::pipeline::{
    AvifOptions, BitDepth, CancellationToken, EncodeError, EncodeRequest, EncodedImage,
    EncoderBackend, Engine, ImageFormat, InputProfilePolicy, JpegXlLossless, JpegXlLossy,
    JpegXlOptions, MetadataPolicy, NativeYuvPolicy, OutputFormat, OutputGeometry, OutputSettings,
    PngOptions, PreservedMetadata, ProcessingErrorKind, RowEncoder, Threads, TransformOptions,
    WebpOptions, transcode, transcode_with,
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

type CapturedMetadata = (Option<Vec<u8>>, Option<Vec<u8>>);

struct MetadataAwareDummyBackend {
    captured: Mutex<CapturedMetadata>,
}

impl MetadataAwareDummyBackend {
    fn new() -> Self {
        Self {
            captured: Mutex::new((None, None)),
        }
    }
}

impl EncoderBackend for MetadataAwareDummyBackend {
    fn format(&self) -> OutputFormat {
        OutputFormat::Png
    }
    fn name(&self) -> &'static str {
        "dummy-with-metadata"
    }
    fn supports_metadata(&self) -> bool {
        true
    }
    fn begin(&self, request: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        let mut guard = self.captured.lock().unwrap();
        *guard = (
            request.metadata_exif().map(<[u8]>::to_vec),
            request.metadata_xmp().map(<[u8]>::to_vec),
        );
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

    // 4. External EncoderBackend opting into supports_metadata() == true
    // receives sanitized EXIF and XMP via EncodeRequest::metadata_exif/xmp.
    let aware = MetadataAwareDummyBackend::new();
    let aware_out = transcode_with(&jpeg, ImageFormat::Jpeg, &ext_opts, &aware).unwrap();
    assert!(aware_out.report.preserved_metadata.exif);
    assert!(aware_out.report.preserved_metadata.xmp);
    let (captured_exif, captured_xmp) = aware.captured.lock().unwrap().clone();
    let (ifd0, _, _) = parse_tiff_tags(captured_exif.as_deref().expect("captured exif"));
    assert!(ifd0.contains_key(&0x010F), "Make preserved");
    assert!(!ifd0.contains_key(&0x8825), "GPS stripped");
    let captured_xmp_str =
        std::str::from_utf8(captured_xmp.as_deref().expect("captured xmp")).unwrap();
    assert!(captured_xmp_str.contains("GIMP 2.10"));
    assert!(!captured_xmp_str.contains("image/jpeg"));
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
    assert_eq!(
        base.hash(),
        base.clone()
            .with_metadata_policy(MetadataPolicy::DropAll)
            .hash(),
        "DropAll must keep existing v2 recipe hash unchanged"
    );
    assert!(
        !base.canonical_json().contains("metadata_policy"),
        "DropAll omits metadata_policy from canonical JSON to preserve v2 cache keys: {}",
        base.canonical_json()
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
    #[cfg(feature = "cli")]
    {
        let tmp =
            std::env::temp_dir().join(format!("ferrisma-meta-cli-{}.png", std::process::id()));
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
}

// ---------------------------------------------------------------------------
// 8. JPEG XL level-10 (16-bit lossless & 16-bit alpha) container insertion
// ---------------------------------------------------------------------------

fn inspect_jxl_box_types(bytes: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let mut boxes = Vec::new();
    let mut at = 0_usize;
    while at + 8 <= bytes.len() {
        let raw_size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        let kind: [u8; 4] = bytes[at + 4..at + 8].try_into().unwrap();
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
        boxes.push((kind, bytes[at + hdr..at + total].to_vec()));
        at += total;
    }
    boxes
}

fn png_chunk(kind: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + payload.len());
    out.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(payload);
    // Compute IEEE 802.3 CRC-32 over kind + payload.
    let mut crc = 0xffff_ffff_u32;
    for &b in kind.iter().chain(payload.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
    out
}

fn inject_png_chunks_before_idat(png: &[u8], extra: &[Vec<u8>]) -> Vec<u8> {
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    let mut out = Vec::new();
    out.extend_from_slice(&png[..8]);
    let mut at = 8_usize;
    let mut inserted = false;
    while at + 12 <= png.len() {
        let len = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        let kind = &png[at + 4..at + 8];
        if !inserted && kind == b"IDAT" {
            for chunk in extra {
                out.extend_from_slice(chunk);
            }
            inserted = true;
        }
        out.extend_from_slice(&png[at..at + 12 + len]);
        at += 12 + len;
    }
    assert!(inserted, "PNG missing IDAT");
    out
}

fn jxl_box(kind: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let total = u32::try_from(8 + payload.len()).unwrap();
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(payload);
    out
}

fn build_jxl_container(boxes: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    const JXL_SIG: &[u8] = b"\0\0\0\x0cJXL \r\n\x87\n";
    const JXL_FTYP: &[u8] = b"\0\0\0\x14ftypjxl \0\0\0\0jxl ";
    let mut out = Vec::new();
    out.extend_from_slice(JXL_SIG);
    out.extend_from_slice(JXL_FTYP);
    for &(kind, payload) in boxes {
        out.extend_from_slice(&jxl_box(*kind, payload));
    }
    out
}

#[test]
#[allow(clippy::too_many_lines)]
fn jxl_level10_16bit_lossless_and_high_depth_alpha_round_trip_with_metadata() {
    // 1. 16-bit lossless JPEG XL already emits a level-10 ISOBMFF container
    // (`JXL ` + `ftyp` + `jxll` + `jxlc`). Metadata boxes must be inserted
    // after `jxll` rather than double-wrapping the container inside `jxlc`.
    let jpeg = read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg"));
    let opts16 = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 12,
    })
    .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
        JpegXlLossless::default().with_depth(BitDepth::Exact(16)),
    )))
    .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
    .with_metadata_policy(MetadataPolicy::KeepSafe)
    .with_transform_threads(Threads::ONE);

    let out16 = transcode(&jpeg, ImageFormat::Jpeg, &opts16).expect("encode 16-bit lossless JXL");
    assert!(out16.report.preserved_metadata.exif);
    assert!(out16.report.preserved_metadata.xmp);

    let boxes = inspect_jxl_box_types(&out16.bytes);
    let types: Vec<[u8; 4]> = boxes.iter().map(|(k, _)| *k).collect();
    assert!(
        types.contains(b"jxll"),
        "16-bit lossless JXL should keep its jxll level-10 box: {types:?}"
    );
    assert!(types.contains(b"Exif"));
    assert!(types.contains(b"xml "));
    let jxlc = boxes
        .iter()
        .find(|(k, _)| k == b"jxlc")
        .map(|(_, v)| v.as_slice())
        .expect("jxlc box");
    assert!(
        jxlc.starts_with(b"\xff\x0a"),
        "jxlc payload must hold a raw codestream, never a nested JXL container"
    );

    // Round-trip decode through libjxl-rs decoder and verify preserved metadata.
    let rt_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 12,
    })
    .with_output(fast_settings(OutputFormat::Png))
    .with_profile_policy(InputProfilePolicy::Strict)
    .with_metadata_policy(MetadataPolicy::KeepSafe)
    .with_transform_threads(Threads::ONE);
    let rt16 =
        transcode(&out16.bytes, ImageFormat::JpegXl, &rt_opts).expect("decode 16-bit lossless JXL");
    assert!(rt16.report.preserved_metadata.exif);
    assert!(rt16.report.preserved_metadata.xmp);
    assert!(
        !rt16
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Exif)
    );
    assert!(
        !rt16
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Xmp)
    );

    // Exact max_output_bytes budget uses the actual insertion overhead.
    let err_tight = transcode(
        &jpeg,
        ImageFormat::Jpeg,
        &opts16.clone().with_max_output_bytes(out16.bytes.len() - 1),
    )
    .unwrap_err();
    assert_eq!(err_tight.kind(), ProcessingErrorKind::OutputLimitExceeded);
    assert!(
        transcode(
            &jpeg,
            ImageFormat::Jpeg,
            &opts16.with_max_output_bytes(out16.bytes.len()),
        )
        .is_ok()
    );

    // 2. High-depth (16-bit) translucent alpha lossy JXL also emits a level-10 container.
    let tiff = build_test_tiff(&[(0x013B, 2, 6, b"Clara\0")], &[], false);
    let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:rights><rdf:Alt><rdf:li xml:lang="x-default">Alpha16 Rights</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let rgba_row: Vec<u8> = [200_u8, 120, 40, 128].repeat(4);
    let mut enc = ferrisma_png::StreamingEncoder::new_with_metadata(
        ferrisma_png::EncoderConfig {
            width: 4,
            height: 4,
            color_type: ferrisma_png::ColorType::TruecolorAlpha,
            bit_depth: 8,
            compression: ferrisma_png::PngCompression::Fastest,
            filter: ferrisma_png::PngFilter::None,
            color: ferrisma_png::ColorSignal::Srgb,
            max_output_bytes: 64 * 1024,
        },
        Some(&tiff),
        Some(xmp),
    )
    .expect("create translucent PNG encoder");
    for _ in 0..4 {
        enc.write_row_u8(&rgba_row).expect("write PNG row");
    }
    let alpha_png = enc.finish().expect("finish translucent PNG");

    let alpha_jxl_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 4,
    })
    .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossy(
        JpegXlLossy::default().with_depth(BitDepth::Exact(16)),
    )))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_metadata_policy(MetadataPolicy::KeepSafe)
    .with_transform_threads(Threads::ONE);
    let alpha_jxl = transcode(&alpha_png, ImageFormat::Png, &alpha_jxl_opts)
        .expect("encode 16-bit alpha lossy JXL");
    let alpha_boxes = inspect_jxl_box_types(&alpha_jxl.bytes);
    assert!(alpha_boxes.iter().any(|(k, _)| k == b"jxll"));
    assert!(
        alpha_boxes
            .iter()
            .find(|(k, _)| k == b"jxlc")
            .unwrap()
            .1
            .starts_with(b"\xff\x0a")
    );
    let rt_alpha = transcode(
        &alpha_jxl.bytes,
        ImageFormat::JpegXl,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(fast_settings(OutputFormat::Png))
        .with_profile_policy(InputProfilePolicy::Strict)
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_transform_threads(Threads::ONE),
    )
    .expect("decode 16-bit alpha lossy JXL");
    assert!(rt_alpha.report.preserved_metadata.exif);
    assert!(rt_alpha.report.preserved_metadata.xmp);
}

// ---------------------------------------------------------------------------
// 9. Multiple EXIF / XMP packets across JPEG, PNG, WebP, and JPEG XL
// ---------------------------------------------------------------------------

/// Text directly inside `rdf:RDF` or `rdf:Description` belongs to no property. It
/// is left out of the output, and the report says so (ADR-0042).
#[test]
fn xmp_text_outside_properties_is_reported_as_discarded() {
    let packet = |in_rdf: &str, in_description: &str| {
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">{in_rdf}<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/">{in_description}<dc:rights>Clean Rights</dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#
        )
    };
    let options = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(fast_settings(OutputFormat::Png))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_transform_threads(Threads::ONE);
    let jpeg = read("tests/fixtures/sample.jpg");
    let png = transcode(&jpeg, ImageFormat::Jpeg, &options).unwrap().bytes;

    for policy in [MetadataPolicy::RightsOnly, MetadataPolicy::KeepSafe] {
        let options = options.clone().with_metadata_policy(policy);
        let run = |xmp: &str| {
            let mut itxt = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
            itxt.extend_from_slice(xmp.as_bytes());
            let jpeg = inject_jpeg_segments(&jpeg, None, Some(xmp.as_bytes()), None);
            let png = inject_png_chunks_before_idat(&png, &[png_chunk(*b"iTXt", &itxt)]);
            [(ImageFormat::Jpeg, jpeg), (ImageFormat::Png, png)]
                .map(|(format, input)| transcode(&input, format, &options).unwrap())
        };
        let clean = run(&packet("\n", "\n"));
        for (in_rdf, in_description) in [
            ("stray", ""),
            ("", "stray"),
            ("<![CDATA[stray]]>", ""),
            ("", "<![CDATA[stray]]>"),
        ] {
            let stray = run(&packet(in_rdf, in_description));
            for (clean, stray) in clean.iter().zip(&stray) {
                let xmp = ferrisma::pipeline::Discarded::Xmp;
                assert!(clean.report.preserved_metadata.xmp);
                assert!(!clean.report.discarded.contains(xmp));
                assert!(stray.report.preserved_metadata.xmp);
                assert!(stray.report.discarded.contains(xmp));
                assert_eq!(stray.bytes, clean.bytes, "the text is not carried over");
            }
        }
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn multiple_exif_or_xmp_packets_report_discarded_across_all_container_formats() {
    let clean_tiff = build_test_tiff(&[(0x013B, 2, 6, b"Clara\0")], &[], false);
    let clean_xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:rights><rdf:Alt><rdf:li xml:lang="x-default">Clean Rights</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#;

    let transcode_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(fast_settings(OutputFormat::Png))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_metadata_policy(MetadataPolicy::KeepSafe)
    .with_transform_threads(Threads::ONE);

    // 1. JPEG with duplicate EXIF APP1 and duplicate XMP APP1 segments.
    let base_jpeg = read("tests/fixtures/sample.jpg");
    let once_jpeg = inject_jpeg_segments(&base_jpeg, Some(&clean_tiff), Some(clean_xmp), None);
    let dup_jpeg = inject_jpeg_segments(&once_jpeg, Some(&clean_tiff), Some(clean_xmp), None);
    let out_jpeg = transcode(&dup_jpeg, ImageFormat::Jpeg, &transcode_opts).unwrap();
    assert!(out_jpeg.report.preserved_metadata.exif);
    assert!(out_jpeg.report.preserved_metadata.xmp);
    assert!(
        out_jpeg
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Exif),
        "duplicate JPEG EXIF segment must keep Discarded::Exif reported"
    );
    assert!(
        out_jpeg
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Xmp),
        "duplicate JPEG XMP segment must keep Discarded::Xmp reported"
    );

    // 2. PNG with duplicate eXIf and duplicate XML:com.adobe.xmp iTXt chunks.
    let seed_png = transcode(
        &base_jpeg,
        ImageFormat::Jpeg,
        &transcode_opts
            .clone()
            .with_metadata_policy(MetadataPolicy::DropAll),
    )
    .unwrap();
    let mut itxt = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
    itxt.extend_from_slice(clean_xmp);
    let dup_png = inject_png_chunks_before_idat(
        &seed_png.bytes,
        &[
            png_chunk(*b"eXIf", &clean_tiff),
            png_chunk(*b"eXIf", &clean_tiff),
            png_chunk(*b"iTXt", &itxt),
            png_chunk(*b"iTXt", &itxt),
        ],
    );
    let out_png = transcode(&dup_png, ImageFormat::Png, &transcode_opts).unwrap();
    assert!(out_png.report.preserved_metadata.exif);
    assert!(out_png.report.preserved_metadata.xmp);
    assert!(
        out_png
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Exif),
        "duplicate PNG eXIf chunk must keep Discarded::Exif reported"
    );
    assert!(
        out_png
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Xmp),
        "duplicate PNG XMP iTXt chunk must keep Discarded::Xmp reported"
    );

    // 3. WebP with duplicate EXIF and duplicate XMP RIFF chunks.
    let seed_webp = transcode(
        &once_jpeg,
        ImageFormat::Jpeg,
        &transcode_opts
            .clone()
            .with_output(fast_settings(OutputFormat::WebP)),
    )
    .unwrap();
    let mut dup_webp = seed_webp.bytes.clone();
    let append_riff_chunk = |buf: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]| {
        buf.extend_from_slice(tag);
        buf.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_le_bytes());
        buf.extend_from_slice(payload);
        if payload.len() & 1 == 1 {
            buf.push(0);
        }
    };
    append_riff_chunk(&mut dup_webp, b"EXIF", &clean_tiff);
    append_riff_chunk(&mut dup_webp, b"XMP ", clean_xmp);
    let riff_size = u32::try_from(dup_webp.len() - 8).unwrap();
    dup_webp[4..8].copy_from_slice(&riff_size.to_le_bytes());
    let out_webp = transcode(
        &dup_webp,
        ImageFormat::WebP,
        &transcode_opts
            .clone()
            .with_profile_policy(InputProfilePolicy::UseRenderedIcc),
    )
    .unwrap();
    assert!(out_webp.report.preserved_metadata.exif);
    assert!(out_webp.report.preserved_metadata.xmp);
    assert!(
        out_webp
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Exif),
        "duplicate WebP EXIF chunk must keep Discarded::Exif reported"
    );
    assert!(
        out_webp
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Xmp),
        "duplicate WebP XMP chunk must keep Discarded::Xmp reported"
    );

    // 4. JPEG XL container with duplicate Exif and duplicate xml boxes.
    let bare_jxl = transcode(
        &base_jpeg,
        ImageFormat::Jpeg,
        &transcode_opts
            .clone()
            .with_output(fast_settings(OutputFormat::JpegXl))
            .with_metadata_policy(MetadataPolicy::DropAll),
    )
    .unwrap();
    let mut exif_box_payload = vec![0, 0, 0, 0];
    exif_box_payload.extend_from_slice(&clean_tiff);
    let dup_jxl = build_jxl_container(&[
        (b"Exif", &exif_box_payload),
        (b"Exif", &exif_box_payload),
        (b"xml ", clean_xmp),
        (b"xml ", clean_xmp),
        (b"jxlc", &bare_jxl.bytes),
    ]);
    let out_jxl = transcode(&dup_jxl, ImageFormat::JpegXl, &transcode_opts).unwrap();
    assert!(out_jxl.report.preserved_metadata.exif);
    assert!(out_jxl.report.preserved_metadata.xmp);
    assert!(
        out_jxl
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Exif),
        "duplicate JXL Exif box must keep Discarded::Exif reported"
    );
    assert!(
        out_jxl
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Xmp),
        "duplicate JXL xml box must keep Discarded::Xmp reported"
    );
}

// ---------------------------------------------------------------------------
// 10. Compressed JXL brob error classification and extended XMP stripping
// ---------------------------------------------------------------------------

#[test]
#[allow(clippy::too_many_lines)]
fn compressed_jxl_brob_error_classification_and_extended_xmp_stripping() {
    // 14-byte valid Brotli stream expanding to 1 MiB + 1 KiB of ASCII spaces (> 1 MiB XMP cap).
    const BROTLI_OVER_1MIB: &[u8] = &[159, 255, 3, 16, 248, 37, 64, 226, 177, 64, 32, 119, 255, 1];
    // 142-byte valid Brotli stream expanding to ~64 KiB of valid XMP carrying dc:rights="ok".
    const BROTLI_64K_VALID_XMP: &[u8] = &[
        95, 199, 0, 1, 64, 86, 231, 148, 29, 232, 182, 219, 36, 170, 231, 241, 23, 14, 0, 223, 182,
        177, 175, 10, 162, 138, 55, 26, 65, 167, 113, 138, 198, 17, 218, 219, 51, 119, 239, 148,
        164, 39, 17, 213, 68, 54, 123, 102, 76, 118, 249, 207, 126, 243, 118, 67, 35, 191, 21, 117,
        124, 65, 172, 87, 179, 76, 161, 138, 68, 244, 71, 213, 216, 44, 73, 71, 161, 7, 132, 119,
        113, 154, 180, 215, 65, 194, 161, 12, 25, 3, 80, 193, 249, 47, 87, 254, 193, 114, 202, 36,
        185, 64, 78, 214, 171, 18, 215, 118, 31, 19, 205, 170, 164, 26, 118, 210, 168, 73, 48, 111,
        216, 47, 16, 243, 229, 222, 3, 172, 163, 160, 200, 84, 243, 212, 146, 0, 141, 150, 52, 48,
        192, 35,
    ];

    let base_jpeg = read("tests/fixtures/sample.jpg");
    let bare_jxl = transcode(
        &base_jpeg,
        ImageFormat::Jpeg,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(fast_settings(OutputFormat::JpegXl))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();

    let safe_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(fast_settings(OutputFormat::Png))
    .with_profile_policy(InputProfilePolicy::Strict)
    .with_metadata_policy(MetadataPolicy::KeepSafe)
    .with_transform_threads(Threads::ONE);

    // 1. Over-cap brob/xml must fail closed with InputLimitExceeded (not MalformedInput).
    let mut over_brob = b"xml ".to_vec();
    over_brob.extend_from_slice(BROTLI_OVER_1MIB);
    let over_jxl = build_jxl_container(&[(b"brob", &over_brob), (b"jxlc", &bare_jxl.bytes)]);
    let err_over = transcode(&over_jxl, ImageFormat::JpegXl, &safe_opts).unwrap_err();
    assert_eq!(err_over.kind(), ProcessingErrorKind::InputLimitExceeded);

    // 2. Corrupt Brotli inside brob/xml must fail closed with MalformedInput under KeepSafe,
    // and be ignored under DropAll.
    let mut bad_brob = b"xml ".to_vec();
    bad_brob.extend_from_slice(&[0xff, 0xff, 0xff, 0xff]);
    let bad_jxl = build_jxl_container(&[(b"brob", &bad_brob), (b"jxlc", &bare_jxl.bytes)]);
    let err_bad = transcode(&bad_jxl, ImageFormat::JpegXl, &safe_opts).unwrap_err();
    assert_eq!(err_bad.kind(), ProcessingErrorKind::MalformedInput);
    assert!(
        transcode(
            &bad_jxl,
            ImageFormat::JpegXl,
            &safe_opts
                .clone()
                .with_metadata_policy(MetadataPolicy::DropAll),
        )
        .is_ok()
    );

    // 3. Valid 64 KiB compressed brob/xml streams cleanly into the budgeted buffer and preserves XMP.
    let mut ok_brob = b"xml ".to_vec();
    ok_brob.extend_from_slice(BROTLI_64K_VALID_XMP);
    let ok_jxl = build_jxl_container(&[(b"brob", &ok_brob), (b"jxlc", &bare_jxl.bytes)]);
    let ok_out = transcode(&ok_jxl, ImageFormat::JpegXl, &safe_opts).expect("valid brob/xml");
    assert!(ok_out.report.preserved_metadata.xmp);
    let (_, xmp_out) = extract_output_metadata(OutputFormat::Png, &ok_out.bytes);
    assert!(
        std::str::from_utf8(xmp_out.as_deref().unwrap())
            .unwrap()
            .contains("rights=\"ok\"")
    );

    // 4. Empty compressed brob/Exif, empty compressed brob/xml, zero-length
    // raw Exif, and zero-length raw xml boxes all fail closed as MalformedInput
    // under KeepSafe while succeeding under DropAll.
    for (label, boxes) in [
        (
            "empty brob/Exif",
            vec![(b"brob", b"Exif".as_slice()), (b"jxlc", &bare_jxl.bytes)],
        ),
        (
            "empty brob/xml",
            vec![(b"brob", b"xml ".as_slice()), (b"jxlc", &bare_jxl.bytes)],
        ),
        (
            "zero-length raw Exif",
            vec![(b"Exif", &[][..]), (b"jxlc", &bare_jxl.bytes)],
        ),
        (
            "zero-length raw xml",
            vec![(b"xml ", &[][..]), (b"jxlc", &bare_jxl.bytes)],
        ),
    ] {
        let jxl = build_jxl_container(&boxes);
        assert!(
            transcode(
                &jxl,
                ImageFormat::JpegXl,
                &safe_opts
                    .clone()
                    .with_metadata_policy(MetadataPolicy::DropAll),
            )
            .is_ok(),
            "{label}: DropAll must succeed"
        );
        let err = transcode(&jxl, ImageFormat::JpegXl, &safe_opts).unwrap_err();
        assert_eq!(
            err.kind(),
            ProcessingErrorKind::MalformedInput,
            "{label}: KeepSafe must fail closed with MalformedInput, got {err:?}"
        );
    }

    // 5. Extended XMP JPEGs strip dangling xmpNote:HasExtendedXMP and report Discarded::Xmp.
    for (fixture, profile_policy) in [
        (
            "paris_extended_xmp.jpg",
            InputProfilePolicy::AssumeSrgbIfMissing,
        ),
        (
            "dog_exif_extended_xmp_icc.jpg",
            InputProfilePolicy::UseRenderedIcc,
        ),
    ] {
        let bytes = read(&format!("{AVIF_DATA}{fixture}"));
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 12,
        })
        .with_output(fast_settings(OutputFormat::Png))
        .with_profile_policy(profile_policy)
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_transform_threads(Threads::ONE);
        let out = transcode(&bytes, ImageFormat::Jpeg, &opts)
            .unwrap_or_else(|e| panic!("{fixture}: {e}"));
        assert!(
            out.report
                .discarded
                .contains(ferrisma::pipeline::Discarded::Xmp),
            "{fixture}: extended XMP must keep Discarded::Xmp reported"
        );
        let (_, xmp) = extract_output_metadata(OutputFormat::Png, &out.bytes);
        if let Some(xmp_bytes) = xmp {
            let s = std::str::from_utf8(&xmp_bytes).unwrap();
            assert!(
                !s.contains("HasExtendedXMP"),
                "{fixture}: HasExtendedXMP must be stripped from emitted XMP: {s}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 11. Cancellation token / deadline forwarding, AVIF duplicates, empty PNG XMP
// ---------------------------------------------------------------------------

#[test]
fn cancellation_token_and_deadline_preserve_metadata_in_transcode_and_recipe() {
    let jpeg = read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg"));
    let base_jpeg = read("tests/fixtures/sample.jpg");
    let bad_xmp = b"<!DOCTYPE x><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>";
    let hostile = inject_jpeg_segments(&base_jpeg, None, Some(bad_xmp), None);

    let token = CancellationToken::new();
    let deadline = Instant::now() + Duration::from_secs(60);

    // 1. transcode with uncancelled token & with future deadline preserves EXIF/XMP
    // and still rejects malformed metadata.
    for (label, use_token, use_deadline) in [
        ("token", true, false),
        ("deadline", false, true),
        ("both", true, true),
    ] {
        let mut opts = TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 12,
        })
        .with_output(fast_settings(OutputFormat::Png))
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_transform_threads(Threads::ONE);
        if use_token {
            opts = opts.with_cancellation_token(Some(token.clone()));
        }
        if use_deadline {
            opts = opts.with_deadline(Some(deadline));
        }

        let out = transcode(&jpeg, ImageFormat::Jpeg, &opts)
            .unwrap_or_else(|e| panic!("transcode ({label}): {e}"));
        assert!(out.report.preserved_metadata.exif, "{label} exif");
        assert!(out.report.preserved_metadata.xmp, "{label} xmp");
        let (exif, xmp) = extract_output_metadata(OutputFormat::Png, &out.bytes);
        assert!(exif.is_some(), "{label} emitted exif");
        assert!(xmp.is_some(), "{label} emitted xmp");

        let hostile_opts = opts.with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
        let err = transcode(&hostile, ImageFormat::Jpeg, &hostile_opts).unwrap_err();
        assert_eq!(
            err.kind(),
            ProcessingErrorKind::MalformedInput,
            "{label}: malformed metadata must still fail closed"
        );
    }

    // 2. Recipe with uncancelled token & future deadline preserves EXIF/XMP
    // and still rejects malformed metadata.
    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe = Recipe::new()
        .variant(Crop::full())
        .widths([16])
        .formats([OutputFormat::Png])
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_cancellation_token(Some(token))
        .with_deadline(Some(deadline));
    let out = engine
        .run(Source::bytes(&jpeg, ImageFormat::Jpeg), &recipe)
        .expect("recipe with token+deadline");
    assert_eq!(out.targets.len(), 1);
    assert!(out.targets[0].report.preserved_metadata.exif);
    assert!(out.targets[0].report.preserved_metadata.xmp);
    let (exif, xmp) = extract_output_metadata(OutputFormat::Png, &out.targets[0].bytes);
    assert!(exif.is_some());
    assert!(xmp.is_some());

    let hostile_recipe = recipe.with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
    let err = engine
        .run(Source::bytes(&hostile, ImageFormat::Jpeg), &hostile_recipe)
        .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::MalformedInput);
}

/// Duplicate the `Exif` and `mime` (`application/rdf+xml`) items in a simple
/// `libavif`-written ISOBMFF AVIF (`iloc` v0, `off_sz=4`, `len_sz=4`,
/// `base_sz=0`, `iinf` v0, `iref` v0) so both RGB and native YUV paths see two
/// EXIF items and two XMP items referencing the primary image item.
#[allow(clippy::too_many_lines)]
fn duplicate_avif_metadata_items(avif: &[u8]) -> Vec<u8> {
    type IlocItem = (u16, u16, Vec<(u32, u32)>);

    let mut top_boxes: Vec<([u8; 4], &[u8])> = Vec::new();
    let mut p = 0_usize;
    while p + 8 <= avif.len() {
        let sz = u32::from_be_bytes(avif[p..p + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = avif[p + 4..p + 8].try_into().unwrap();
        let total = if sz == 0 { avif.len() - p } else { sz };
        top_boxes.push((kind, &avif[p + 8..p + total]));
        p += total;
    }

    let make_box = |kind: [u8; 4], payload: &[u8]| -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + payload.len());
        out.extend_from_slice(&u32::try_from(8 + payload.len()).unwrap().to_be_bytes());
        out.extend_from_slice(&kind);
        out.extend_from_slice(payload);
        out
    };

    let meta_payload = top_boxes
        .iter()
        .find(|(k, _)| k == b"meta")
        .expect("meta box")
        .1;
    let meta_vf = &meta_payload[..4];
    let mut meta_children: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    let mut mp = 4_usize;
    while mp + 8 <= meta_payload.len() {
        let sz = u32::from_be_bytes(meta_payload[mp..mp + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = meta_payload[mp + 4..mp + 8].try_into().unwrap();
        meta_children.push((kind, meta_payload[mp + 8..mp + sz].to_vec()));
        mp += sz;
    }

    // Parse `iinf` (v0) to find the Exif and mime infe entries and duplicate them as IDs 4 and 5.
    let mut dup_pairs: Vec<(u16, u16)> = Vec::new(); // (orig_id, new_id)
    let mut next_id = 1_u16;
    for (kind, payload) in &mut meta_children {
        if kind != b"iinf" {
            continue;
        }
        assert_eq!(payload[0], 0, "expected iinf v0");
        let count = u16::from_be_bytes(payload[4..6].try_into().unwrap());
        let mut ip = 6_usize;
        let mut infes: Vec<Vec<u8>> = Vec::new();
        for _ in 0..count {
            let sz = u32::from_be_bytes(payload[ip..ip + 4].try_into().unwrap()) as usize;
            let entry = payload[ip..ip + sz].to_vec();
            let item_id = u16::from_be_bytes(entry[12..14].try_into().unwrap());
            next_id = next_id.max(item_id + 1);
            infes.push(entry);
            ip += sz;
        }
        let mut extra = Vec::new();
        for entry in &infes {
            let item_type = &entry[16..20];
            if item_type == b"Exif" || item_type == b"mime" {
                let orig_id = u16::from_be_bytes(entry[12..14].try_into().unwrap());
                let new_id = next_id;
                next_id += 1;
                let mut cloned = entry.clone();
                cloned[12..14].copy_from_slice(&new_id.to_be_bytes());
                extra.push(cloned);
                dup_pairs.push((orig_id, new_id));
            }
        }
        let new_count = count + u16::try_from(extra.len()).unwrap();
        let mut new_iinf = Vec::new();
        new_iinf.extend_from_slice(&payload[..4]);
        new_iinf.extend_from_slice(&new_count.to_be_bytes());
        for entry in infes.into_iter().chain(extra) {
            new_iinf.extend_from_slice(&entry);
        }
        *payload = new_iinf;
    }
    assert_eq!(dup_pairs.len(), 2, "expected Exif + mime items");

    // Duplicate `cdsc` entries in `iref` (v0).
    for (kind, payload) in &mut meta_children {
        if kind != b"iref" {
            continue;
        }
        assert_eq!(payload[0], 0, "expected iref v0");
        let mut rp = 4_usize;
        let mut extra = Vec::new();
        while rp + 8 <= payload.len() {
            let sz = u32::from_be_bytes(payload[rp..rp + 4].try_into().unwrap()) as usize;
            let rkind = &payload[rp + 4..rp + 8];
            let entry = &payload[rp..rp + sz];
            if rkind == b"cdsc" {
                let from_id = u16::from_be_bytes(entry[8..10].try_into().unwrap());
                if let Some(&(_, new_id)) = dup_pairs.iter().find(|&&(o, _)| o == from_id) {
                    let mut cloned = entry.to_vec();
                    cloned[8..10].copy_from_slice(&new_id.to_be_bytes());
                    extra.extend_from_slice(&cloned);
                }
            }
            rp += sz;
        }
        payload.extend_from_slice(&extra);
    }

    // Duplicate matching entries in `iloc` (v0, off_sz=4, len_sz=4, base_sz=0),
    // then shift all extent offsets by the exact `meta` box growth delta.
    let iloc_idx = meta_children
        .iter()
        .position(|(k, _)| k == b"iloc")
        .expect("iloc box");
    let iloc = &meta_children[iloc_idx].1;
    assert_eq!(iloc[0], 0, "expected iloc v0");
    assert_eq!(iloc[4], 0x44, "expected 4-byte offset and length");
    assert_eq!(iloc[5], 0x00, "expected 0-byte base_offset");
    let item_count = u16::from_be_bytes(iloc[6..8].try_into().unwrap());
    let mut lp = 8_usize;
    let mut items: Vec<IlocItem> = Vec::new();
    for _ in 0..item_count {
        let id = u16::from_be_bytes(iloc[lp..lp + 2].try_into().unwrap());
        let dref = u16::from_be_bytes(iloc[lp + 2..lp + 4].try_into().unwrap());
        let ext_cnt = u16::from_be_bytes(iloc[lp + 4..lp + 6].try_into().unwrap());
        lp += 6;
        let mut exts = Vec::new();
        for _ in 0..ext_cnt {
            let off = u32::from_be_bytes(iloc[lp..lp + 4].try_into().unwrap());
            let len = u32::from_be_bytes(iloc[lp + 4..lp + 8].try_into().unwrap());
            exts.push((off, len));
            lp += 8;
        }
        items.push((id, dref, exts));
    }
    let mut extra_iloc = Vec::new();
    for &(orig_id, new_id) in &dup_pairs {
        let (_, dref, exts) = items.iter().find(|(id, _, _)| *id == orig_id).unwrap();
        extra_iloc.push((new_id, *dref, exts.clone()));
    }
    items.extend(extra_iloc);

    let encode_iloc = |items: &[IlocItem], shift: u32| -> Vec<u8> {
        let mut out = vec![0, 0, 0, 0, 0x44, 0x00];
        out.extend_from_slice(&u16::try_from(items.len()).unwrap().to_be_bytes());
        for (id, dref, exts) in items {
            out.extend_from_slice(&id.to_be_bytes());
            out.extend_from_slice(&dref.to_be_bytes());
            out.extend_from_slice(&u16::try_from(exts.len()).unwrap().to_be_bytes());
            for &(off, len) in exts {
                out.extend_from_slice(&(off + shift).to_be_bytes());
                out.extend_from_slice(&len.to_be_bytes());
            }
        }
        out
    };

    // First pass with shift=0 to compute exact meta growth delta.
    meta_children[iloc_idx].1 = encode_iloc(&items, 0);
    let new_meta_len: usize = 4 + meta_children
        .iter()
        .map(|(_, p)| 8 + p.len())
        .sum::<usize>();
    let shift = u32::try_from(new_meta_len - meta_payload.len()).unwrap();
    meta_children[iloc_idx].1 = encode_iloc(&items, shift);

    let mut new_meta = Vec::with_capacity(new_meta_len);
    new_meta.extend_from_slice(meta_vf);
    for (kind, payload) in &meta_children {
        new_meta.extend_from_slice(&make_box(*kind, payload));
    }

    let mut out = Vec::with_capacity(avif.len() + shift as usize);
    for (kind, payload) in top_boxes {
        if &kind == b"meta" {
            out.extend_from_slice(&make_box(kind, &new_meta));
        } else {
            out.extend_from_slice(&make_box(kind, payload));
        }
    }
    out
}

#[test]
fn avif_duplicate_metadata_items_report_discarded_on_rgb_and_native_yuv_paths() {
    let base_jpeg = read("tests/fixtures/sample.jpg");
    let clean_tiff = build_test_tiff(&[(0x013B, 2, 6, b"Clara\0")], &[], false);
    let clean_xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:rights><rdf:Alt><rdf:li xml:lang="x-default">Clean Rights</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let seed_jpeg = inject_jpeg_segments(&base_jpeg, Some(&clean_tiff), Some(clean_xmp), None);

    let seed_avif = transcode(
        &seed_jpeg,
        ImageFormat::Jpeg,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Avif(
            AvifOptions::default()
                .with_speed(10)
                .with_chroma(ferrisma::pipeline::ChromaSubsampling::Yuv420),
        ))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_transform_threads(Threads::ONE),
    )
    .expect("seed clean AVIF");

    let dup_avif = duplicate_avif_metadata_items(&seed_avif.bytes);

    // 1. RGB path (`Avif -> Png`): preserves EXIF/XMP AND keeps Discarded::Exif/Xmp reported.
    let rgb_out = transcode(
        &dup_avif,
        ImageFormat::Avif,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(fast_settings(OutputFormat::Png))
        .with_profile_policy(InputProfilePolicy::Strict)
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_transform_threads(Threads::ONE),
    )
    .expect("decode duplicate-metadata AVIF on RGB path");
    assert!(rgb_out.report.preserved_metadata.exif);
    assert!(rgb_out.report.preserved_metadata.xmp);
    assert!(
        rgb_out
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Exif),
        "duplicate AVIF Exif item must keep Discarded::Exif reported on RGB path"
    );
    assert!(
        rgb_out
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Xmp),
        "duplicate AVIF XMP item must keep Discarded::Xmp reported on RGB path"
    );

    // 2. Native YUV path (`Avif -> Avif` with `GammaDomainStrict`): same contract.
    let yuv_out = transcode(
        &dup_avif,
        ImageFormat::Avif,
        &TransformOptions::new(OutputGeometry::Exact {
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
        .with_transform_threads(Threads::ONE),
    )
    .expect("decode duplicate-metadata AVIF on native YUV path");
    assert!(yuv_out.report.preserved_metadata.exif);
    assert!(yuv_out.report.preserved_metadata.xmp);
    assert!(
        yuv_out
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Exif),
        "duplicate AVIF Exif item must keep Discarded::Exif reported on native YUV path"
    );
    assert!(
        yuv_out
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Xmp),
        "duplicate AVIF XMP item must keep Discarded::Xmp reported on native YUV path"
    );
}

#[test]
fn empty_png_xmp_preserves_drop_all_report_and_tracks_opt_in_preservation() {
    let base_jpeg = read("tests/fixtures/sample.jpg");
    let seed_png = transcode(
        &base_jpeg,
        ImageFormat::Jpeg,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(fast_settings(OutputFormat::Png))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();

    let empty_itxt = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
    let clean_xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:rights><rdf:Alt><rdf:li xml:lang="x-default">Clean Rights</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let mut populated_itxt = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
    populated_itxt.extend_from_slice(clean_xmp);

    // 1. PNG with ONLY an empty XMP iTXt chunk:
    // - DropAll preserves pre-#666 reporting (OtherMetadata, NOT Xmp).
    // - KeepSafe fails closed with MalformedInput.
    let only_empty =
        inject_png_chunks_before_idat(&seed_png.bytes, &[png_chunk(*b"iTXt", &empty_itxt)]);
    let drop_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(fast_settings(OutputFormat::Png))
    .with_profile_policy(InputProfilePolicy::Strict)
    .with_transform_threads(Threads::ONE);
    let drop_out = transcode(&only_empty, ImageFormat::Png, &drop_opts).unwrap();
    assert!(
        drop_out
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::OtherMetadata),
        "empty PNG XMP iTXt under DropAll must keep Discarded::OtherMetadata"
    );
    assert!(
        !drop_out
            .report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Xmp),
        "empty PNG XMP iTXt under DropAll must not report Discarded::Xmp"
    );

    let safe_opts = drop_opts
        .clone()
        .with_metadata_policy(MetadataPolicy::KeepSafe);
    let err = transcode(&only_empty, ImageFormat::Png, &safe_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::MalformedInput);

    // 2. PNG with both an empty XMP iTXt chunk and a clean populated XMP iTXt chunk
    // (in either order) preserves the populated XMP AND keeps Discarded::Xmp reported.
    for (label, chunks) in [
        (
            "empty-before-populated",
            vec![
                png_chunk(*b"iTXt", &empty_itxt),
                png_chunk(*b"iTXt", &populated_itxt),
            ],
        ),
        (
            "populated-before-empty",
            vec![
                png_chunk(*b"iTXt", &populated_itxt),
                png_chunk(*b"iTXt", &empty_itxt),
            ],
        ),
    ] {
        let png = inject_png_chunks_before_idat(&seed_png.bytes, &chunks);
        let out = transcode(&png, ImageFormat::Png, &safe_opts)
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        assert!(out.report.preserved_metadata.xmp, "{label}: xmp preserved");
        assert!(
            out.report
                .discarded
                .contains(ferrisma::pipeline::Discarded::Xmp),
            "{label}: omitted empty XMP chunk must keep Discarded::Xmp reported"
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn jxl_empty_xmp_before_populated_preserves_drop_all_focus_and_fails_closed_on_keep_safe() {
    use ferrisma::recipe::Focus;

    fn jxl_iso_box(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let size = u32::try_from(body.len() + 8).unwrap();
        let mut out = size.to_be_bytes().to_vec();
        out.extend_from_slice(&kind);
        out.extend_from_slice(body);
        out
    }

    // Build a 32x16 JXL whose left and right halves have visibly distinct colors
    // so an off-center `Focus::Metadata` crop differs from center focus.
    let mut base_pixels = Vec::with_capacity(32 * 16 * 3);
    for _y in 0..16 {
        for x in 0..32 {
            if x < 16 {
                base_pixels.extend_from_slice(&[220_u8, 40, 40]);
            } else {
                base_pixels.extend_from_slice(&[40_u8, 40, 220]);
            }
        }
    }
    let seed_png = {
        let mut raw = Vec::new();
        // Encode via ferrisma from a synthetic PNG fixture.
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&32_u32.to_be_bytes());
        ihdr.extend_from_slice(&16_u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
        png.extend_from_slice(&png_chunk(*b"IHDR", &ihdr));
        for y in 0..16 {
            raw.push(0); // filter None
            raw.extend_from_slice(&base_pixels[y * 32 * 3..(y + 1) * 32 * 3]);
        }
        // Uncompressed stored zlib blocks (RFC 1950 + RFC 1951).
        let mut z = vec![0x78, 0x01];
        let len = u16::try_from(raw.len()).unwrap();
        z.push(0x01); // BFINAL=1, BTYPE=00
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(&raw);
        let mut s1: u32 = 1;
        let mut s2: u32 = 0;
        for &b in &raw {
            s1 = (s1 + u32::from(b)) % 65521;
            s2 = (s2 + s1) % 65521;
        }
        let adler = (s2 << 16) | s1;
        z.extend_from_slice(&adler.to_be_bytes());
        png.extend_from_slice(&png_chunk(*b"IDAT", &z));
        png.extend_from_slice(&png_chunk(*b"IEND", &[]));
        png
    };

    let codestream = transcode(
        &seed_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 32,
            height: 16,
        })
        .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
            JpegXlLossless::default(),
        )))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_transform_threads(Threads::ONE),
    )
    .expect("encode lossless JXL codestream")
    .bytes;

    let region_xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
        <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description rdf:about=""
                xmlns:mwg-rs="http://www.metadataworkinggroup.com/schemas/regions/"
                xmlns:stArea="http://ns.adobe.com/xmp/sType/Area#">
                <mwg-rs:RegionList>
                    <rdf:Bag>
                        <rdf:li stArea:x="0.125" stArea:y="0.5" stArea:w="0.2" stArea:h="0.2"/>
                    </rdf:Bag>
                </mwg-rs:RegionList>
            </rdf:Description>
        </rdf:RDF>
    </x:xmpmeta>"#;

    let mut header = b"\0\0\0\x0cJXL \r\n\x87\n".to_vec();
    header.extend_from_slice(&jxl_iso_box(*b"ftyp", b"jxl \0\0\0\0jxl "));

    let mut populated_only = header.clone();
    populated_only.extend_from_slice(&jxl_iso_box(*b"xml ", region_xmp));
    populated_only.extend_from_slice(&jxl_iso_box(*b"jxlc", &codestream));

    let mut empty_then_populated = header.clone();
    empty_then_populated.extend_from_slice(&jxl_iso_box(*b"xml ", b""));
    empty_then_populated.extend_from_slice(&jxl_iso_box(*b"xml ", region_xmp));
    empty_then_populated.extend_from_slice(&jxl_iso_box(*b"jxlc", &codestream));

    let mut no_xmp = header;
    no_xmp.extend_from_slice(&jxl_iso_box(*b"jxlc", &codestream));

    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe = Recipe::new()
        .variant(Crop::aspect(1, 1).focus(Focus::Metadata))
        .widths([8])
        .formats([OutputFormat::Png])
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

    let out_populated = engine
        .run(Source::bytes(&populated_only, ImageFormat::JpegXl), &recipe)
        .expect("DropAll recipe with populated XMP");
    let out_empty_then_populated = engine
        .run(
            Source::bytes(&empty_then_populated, ImageFormat::JpegXl),
            &recipe,
        )
        .expect("DropAll recipe with empty-then-populated XMP");
    let out_center = engine
        .run(Source::bytes(&no_xmp, ImageFormat::JpegXl), &recipe)
        .expect("DropAll recipe without XMP (center fallback)");

    assert_ne!(
        out_populated.targets[0].bytes, out_center.targets[0].bytes,
        "sanity: metadata focus must crop a different region from center fallback"
    );
    assert_eq!(
        out_empty_then_populated.targets[0].bytes, out_populated.targets[0].bytes,
        "DropAll Focus::Metadata must skip a leading empty xml box and match populated XMP"
    );

    // Under KeepSafe, the leading empty `xml ` box fails closed as MalformedInput.
    let safe_recipe = recipe.with_metadata_policy(MetadataPolicy::KeepSafe);
    let safe_err = engine
        .run(
            Source::bytes(&empty_then_populated, ImageFormat::JpegXl),
            &safe_recipe,
        )
        .unwrap_err();
    assert_eq!(safe_err.kind(), ProcessingErrorKind::MalformedInput);
}
