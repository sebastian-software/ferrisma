//! Real photographs through the rendered-ICC policy against `LittleCMS`
//! (issues #17 and #211). See `tests/fixtures/icc/README.md` and
//! `tests/fixtures/parity/README.md` for provenance.
//!
//! - Four tracked photographs cover distinct ICC profiles and decoder paths:
//!   1. `paris_exif_xmp_icc.jpg` (Google sRGB v4, 96 x 64 crop at (150, 100));
//!   2. `apple_gainmap_new.jpg` (native Apple Display P3 v4 with out-of-sRGB
//!      colors, 48 x 32 crop at (80, 120));
//!   3. `seine_sdr_gainmap_srgb.jpg` (ICC v2.1 sRGB, 48 x 32 crop at (40, 160));
//!   4. `dog_exif_extended_xmp_icc.jpg` (12 MP EXIF-6 camera photograph with
//!      sRGB v4, 48 x 32 upright crop at (1800, 1800)).
//! - Wide-gamut `DisplayP3-v4.icc` conversions exercise out-of-sRGB-gamut
//!   samples across all four crops and check cross-format parity across JPEG,
//!   WebP, JPEG XL, and AVIF (ADR-0043).
//! - Real LUT profiles (`sRGB_v4_ICC_preference_displayclass.icc` `mAB `,
//!   `adobe-rgb-lut16.icc` `mft2`) and unsupported LUT profiles
//!   (`cmyk-lut16.icc`, `devicelink-lut16.icc`) are checked through the public
//!   facade.

#![cfg(all(feature = "jpeg-read", feature = "webp-read", feature = "icc"))]
#![allow(
    clippy::chunks_exact_to_as_chunks,
    clippy::cast_possible_truncation,
    clippy::doc_markdown,
    clippy::trivially_copy_pass_by_ref
)]

#[path = "support/resize_oracle.rs"]
#[allow(
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::many_single_char_names
)]
mod resize_oracle;

use ferrisma::pipeline::Threads;
use ferrisma::pipeline::{
    ColorSignal, Crop, Discarded, EncodeError, EncodeRequest, EncodedImage, EncoderBackend,
    ImageFormat, InputProfilePolicy, Output, OutputFormat, ProcessingError, ProcessingErrorKind,
    RefusalReason, ResizeFilter, RowEncoder, TransformOptions, transcode_with,
};
use ferrisma::pipeline::{OutputGeometry, OutputSettings};
use std::sync::Mutex;
use webp::api::encode::{PixelLayout, PixelRows, encode_lossless};

struct Capture(Mutex<Vec<u8>>);
struct CaptureRows<'a>(&'a Mutex<Vec<u8>>);

impl EncoderBackend for Capture {
    fn format(&self) -> OutputFormat {
        OutputFormat::WebP
    }
    fn name(&self) -> &'static str {
        "test-row-capture"
    }
    fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        Ok(Box::new(CaptureRows(&self.0)))
    }
}

impl RowEncoder for CaptureRows<'_> {
    fn write_row(&mut self, _: u32, row: &[u8]) -> Result<(), EncodeError> {
        self.0.lock().unwrap().extend_from_slice(row);
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        Ok(EncodedImage::new(OutputFormat::WebP, Vec::new(), 0, false))
    }
}

const WIDTH: u32 = 96;
const HEIGHT: u32 = 64;
const CORPUS_WIDTH: u32 = 48;
const CORPUS_HEIGHT: u32 = 32;

fn run_sized(
    bytes: &[u8],
    format: ImageFormat,
    size: (u32, u32),
    crop: Option<Crop>,
    filter: ResizeFilter,
    policy: InputProfilePolicy,
) -> Result<(Vec<u8>, Output), ProcessingError> {
    let capture = Capture(Mutex::new(Vec::new()));
    let output = transcode_with(
        bytes,
        format,
        &TransformOptions::new(OutputGeometry::Exact {
            width: size.0,
            height: size.1,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_crop(crop)
        .with_filter(filter)
        .with_profile_policy(policy)
        .with_transform_threads(Threads::ONE),
        &capture,
    )?;
    Ok((capture.0.into_inner().unwrap(), output))
}

fn run(bytes: &[u8], format: ImageFormat, crop: Option<Crop>) -> Vec<u8> {
    run_sized(
        bytes,
        format,
        (WIDTH, HEIGHT),
        crop,
        ResizeFilter::Area,
        InputProfilePolicy::UseRenderedIcc,
    )
    .unwrap()
    .0
}

fn littlecms(name: &str) -> Vec<f64> {
    let path = format!(
        "{}/tests/fixtures/icc/{name}.f32",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&path)
        .unwrap()
        .chunks_exact(4)
        .map(|b| f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])))
        .collect()
}

/// Bound in linear light per sample: ADR-0023's moxcms versus LittleCMS
/// bound for the committed matrix-shaper samples, `8e-4`. Check the
/// Preference LUT fixture against that same bound. The identity geometry
/// adds no filter gain.
const BOUND: f64 = 8e-4;

/// Every engine code must lie between the oracle's encodings of
/// `v - BOUND` and `v + BOUND`; returns how many oracle samples are outside
/// `[0, 1]` (out of the sRGB gamut).
fn assert_matches(actual: &[u8], expected: &[f64], label: &str) -> usize {
    assert_eq!(actual.len() / 4, expected.len() / 3, "{label}");
    let mut outside = 0;
    for (px, want) in actual.chunks_exact(4).zip(expected.chunks_exact(3)) {
        assert_eq!(px[3], 255);
        for c in 0..3 {
            outside += usize::from(!(0.0..=1.0).contains(&want[c]));
            let lo = resize_oracle::encode8(want[c] - BOUND);
            let hi = resize_oracle::encode8(want[c] + BOUND);
            assert!(
                (lo..=hi).contains(&px[c]),
                "{label}: code {} outside {lo}..={hi} (LittleCMS {})",
                px[c],
                want[c]
            );
        }
    }
    outside
}

#[test]
fn real_srgb_icc_photograph_matches_littlecms() {
    let jpeg =
        include_bytes!("../codecs/libavif-rs/upstream/libavif/tests/data/paris_exif_xmp_icc.jpg");
    let actual = run(
        jpeg,
        ImageFormat::Jpeg,
        Some(Crop::new(150, 100, WIDTH, HEIGHT)),
    );
    assert_matches(&actual, &littlecms("paris-crop-srgb-icc"), "paris sRGB ICC");
}

#[test]
fn photograph_as_display_p3_matches_littlecms_out_of_gamut() {
    let icc = include_bytes!("fixtures/icc/DisplayP3-v4.icc");
    let actual = run(&photograph_with_icc(icc), ImageFormat::WebP, None);
    let outside = assert_matches(&actual, &littlecms("paris-crop-as-p3"), "paris as P3");
    println!("{outside} LittleCMS samples outside [0, 1]");
    assert!(
        outside > 0,
        "the crop must exercise out-of-sRGB-gamut colors"
    );
}

#[test]
fn photograph_with_preference_lut_matches_littlecms() {
    let icc = include_bytes!("fixtures/icc/sRGB_v4_ICC_preference_displayclass.icc");
    let actual = run(&photograph_with_icc(icc), ImageFormat::WebP, None);
    assert_matches(
        &actual,
        &littlecms("paris-crop-v4-preference"),
        "paris with sRGB v4 Preference",
    );
}

fn photograph_with_icc(icc: &[u8]) -> Vec<u8> {
    webp_with_icc(
        include_bytes!("fixtures/icc/paris-crop.rgb"),
        WIDTH,
        HEIGHT,
        icc,
    )
}

fn webp_with_icc(rgb: &[u8], width: u32, height: u32, icc: &[u8]) -> Vec<u8> {
    let simple = encode_lossless(PixelRows {
        layout: PixelLayout::Rgb,
        data: rgb,
        width,
        height,
        stride: width as usize * 3,
    })
    .unwrap();
    with_icc(&simple, width, height, icc)
}

fn with_icc(simple: &[u8], width: u32, height: u32, icc: &[u8]) -> Vec<u8> {
    fn chunk(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = tag.to_vec();
        out.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_le_bytes());
        out.extend_from_slice(payload);
        if payload.len() % 2 == 1 {
            out.push(0);
        }
        out
    }
    let mut vp8x = vec![0x20, 0, 0, 0];
    vp8x.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    vp8x.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    let mut body = chunk(b"VP8X", &vp8x);
    body.extend(chunk(b"ICCP", icc));
    body.extend_from_slice(&simple[12..]);
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&u32::try_from(body.len() + 4).unwrap().to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend(body);
    out
}

/// Issue #211: multi-photograph ICC / Display P3 corpus against LittleCMS 2.20.
/// Covers four distinct real photographs (Paris sRGB v4, Apple native Display
/// P3 v4, Seine sRGB v2.1, and 12 MP EXIF-6 Dog sRGB v4) directly through the
/// JPEG adapter and tagged with `DisplayP3-v4.icc` through lossless WebP.
#[test]
fn multi_photograph_icc_and_display_p3_corpus_matches_littlecms() {
    let apple_jpeg =
        include_bytes!("../codecs/libavif-rs/upstream/libavif/tests/data/apple_gainmap_new.jpg");
    let seine_jpeg = include_bytes!(
        "../codecs/libavif-rs/upstream/libavif/tests/data/seine_sdr_gainmap_srgb.jpg"
    );
    let dog_jpeg = include_bytes!(
        "../codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg"
    );

    // Native JPEG embedded profiles: Apple Display P3 (with real out-of-sRGB
    // colors), Seine ICC v2.1 sRGB, and EXIF-6 upright-cropped Dog sRGB v4.
    for (name, bytes, crop, oracle, must_have_oog) in [
        (
            "apple native Display P3 JPEG",
            apple_jpeg.as_slice(),
            Crop::new(80, 120, CORPUS_WIDTH, CORPUS_HEIGHT),
            "apple-crop-native-p3",
            true,
        ),
        (
            "seine ICC v2.1 sRGB JPEG",
            seine_jpeg.as_slice(),
            Crop::new(40, 160, CORPUS_WIDTH, CORPUS_HEIGHT),
            "seine-crop-srgb-v2",
            false,
        ),
        (
            "dog 12MP EXIF-6 sRGB JPEG",
            dog_jpeg.as_slice(),
            Crop::new(1800, 1800, CORPUS_WIDTH, CORPUS_HEIGHT),
            "dog-crop-srgb-icc",
            false,
        ),
    ] {
        let (actual, output) = run_sized(
            bytes,
            ImageFormat::Jpeg,
            (CORPUS_WIDTH, CORPUS_HEIGHT),
            Some(crop),
            ResizeFilter::Area,
            InputProfilePolicy::UseRenderedIcc,
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            output.report.color_signal,
            ColorSignal::RenderedIcc,
            "{name}"
        );
        assert!(
            output
                .report
                .discarded
                .iter()
                .any(|d| d == Discarded::IccProfile),
            "{name}: must report Discarded::IccProfile"
        );
        let outside = assert_matches(&actual, &littlecms(oracle), name);
        if must_have_oog {
            assert!(
                outside > 0,
                "{name}: expected out-of-sRGB-gamut Display P3 samples"
            );
        }
    }

    // All three additional crops tagged with DisplayP3-v4.icc through lossless
    // WebP must preserve out-of-gamut colors and match LittleCMS 2.20.
    let p3_icc = include_bytes!("fixtures/icc/DisplayP3-v4.icc");
    for (name, rgb, oracle) in [
        (
            "apple as DisplayP3-v4 WebP",
            include_bytes!("fixtures/icc/apple-crop.rgb").as_slice(),
            "apple-crop-as-p3",
        ),
        (
            "seine as DisplayP3-v4 WebP",
            include_bytes!("fixtures/icc/seine-crop.rgb").as_slice(),
            "seine-crop-as-p3",
        ),
        (
            "dog as DisplayP3-v4 WebP",
            include_bytes!("fixtures/icc/dog-crop.rgb").as_slice(),
            "dog-crop-as-p3",
        ),
    ] {
        let encoded = webp_with_icc(rgb, CORPUS_WIDTH, CORPUS_HEIGHT, p3_icc);
        let (actual, output) = run_sized(
            &encoded,
            ImageFormat::WebP,
            (CORPUS_WIDTH, CORPUS_HEIGHT),
            None,
            ResizeFilter::Area,
            InputProfilePolicy::UseRenderedIcc,
        )
        .unwrap();
        assert_eq!(
            output.report.color_signal,
            ColorSignal::RenderedIcc,
            "{name}"
        );
        let outside = assert_matches(&actual, &littlecms(oracle), name);
        assert!(outside > 0, "{name}: must exercise out-of-gamut colors");
    }
}

/// Issue #211: real `mft2` LUT16 Adobe RGB (1998) profile and fail-closed
/// refusal of real unsupported LUT profiles (`cmyk-lut16.icc` and
/// `devicelink-lut16.icc`) through the public facade.
#[test]
fn real_lut16_profile_matches_littlecms_and_unsupported_luts_fail_closed() {
    let rgb = include_bytes!("fixtures/icc/apple-crop.rgb");
    let lut16 = include_bytes!("fixtures/icc/adobe-rgb-lut16.icc");
    let encoded = webp_with_icc(rgb, CORPUS_WIDTH, CORPUS_HEIGHT, lut16);
    let (actual, output) = run_sized(
        &encoded,
        ImageFormat::WebP,
        (CORPUS_WIDTH, CORPUS_HEIGHT),
        None,
        ResizeFilter::Area,
        InputProfilePolicy::UseRenderedIcc,
    )
    .unwrap();
    assert_eq!(output.report.color_signal, ColorSignal::RenderedIcc);
    let outside = assert_matches(
        &actual,
        &littlecms("apple-crop-adobe-lut16"),
        "apple Adobe RGB LUT16",
    );
    assert!(
        outside > 0,
        "Adobe RGB LUT16 crop must exercise out-of-sRGB-gamut colors"
    );

    // CMYK LUT16 beside RGB samples -> IccColorSpaceMismatch.
    let cmyk_webp = webp_with_icc(
        rgb,
        CORPUS_WIDTH,
        CORPUS_HEIGHT,
        include_bytes!("fixtures/icc/cmyk-lut16.icc"),
    );
    let err = run_sized(
        &cmyk_webp,
        ImageFormat::WebP,
        (CORPUS_WIDTH, CORPUS_HEIGHT),
        None,
        ResizeFilter::Area,
        InputProfilePolicy::UseRenderedIcc,
    )
    .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::IccColorSpaceMismatch)
    );

    // DeviceLink LUT16 profile class -> UnsupportedColor (fail closed).
    let link_webp = webp_with_icc(
        rgb,
        CORPUS_WIDTH,
        CORPUS_HEIGHT,
        include_bytes!("fixtures/icc/devicelink-lut16.icc"),
    );
    let err = run_sized(
        &link_webp,
        ImageFormat::WebP,
        (CORPUS_WIDTH, CORPUS_HEIGHT),
        None,
        ResizeFilter::Area,
        InputProfilePolicy::UseRenderedIcc,
    )
    .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
}

/// Issue #211 / ADR-0043: cross-format Display P3 ICC parity across WebP,
/// JPEG XL, and AVIF on two real photographic crops (`apple` and `seine`)
/// storing identical lossless samples and identical `DisplayP3-v4.icc` bytes.
/// Verifies identical opt-in refusals, identical `ColorSignal`/`Discarded`
/// reports, LittleCMS agreement, and consistent linear-light resampling
/// (identity, Area, and Lanczos3).
#[cfg(feature = "jpeg-xl-read")]
struct P3ParityCase<'a> {
    name: &'a str,
    rgb: &'a [u8],
    jxl: &'a [u8],
    avif: &'a [u8],
    oracle: &'a str,
}

#[cfg(feature = "jpeg-xl-read")]
fn assert_opt_in_refused(name: &str, inputs: &[(&str, ImageFormat, &[u8])]) {
    for &(fmt_name, format, bytes) in inputs {
        for policy in [
            InputProfilePolicy::Strict,
            InputProfilePolicy::AssumeSrgbIfMissing,
        ] {
            let err = run_sized(
                bytes,
                format,
                (CORPUS_WIDTH, CORPUS_HEIGHT),
                None,
                ResizeFilter::Area,
                policy,
            )
            .unwrap_err();
            assert_eq!(
                (err.kind(), err.refusal_reason()),
                (
                    ProcessingErrorKind::UnsupportedColor,
                    Some(RefusalReason::RenderedIccRequiresOptIn)
                ),
                "{name} {fmt_name} {policy:?}"
            );
        }
    }
}

#[cfg(feature = "jpeg-xl-read")]
fn assert_cross_format_p3_case(case: &P3ParityCase<'_>, p3_icc: &[u8]) {
    let oxide = jxl_oxide::JxlImage::builder()
        .read(case.jxl)
        .unwrap_or_else(|e| panic!("{}: jxl-oxide rejected fixture: {e}", case.name));
    assert_eq!(
        oxide.rendered_icc().as_slice(),
        p3_icc,
        "{}: jxl-oxide must recover the exact embedded DisplayP3-v4.icc",
        case.name
    );

    let webp_bytes = webp_with_icc(case.rgb, CORPUS_WIDTH, CORPUS_HEIGHT, p3_icc);
    let oracle = littlecms(case.oracle);

    #[cfg(not(feature = "avif-read"))]
    let _ = case.avif;
    let inputs: &[(&str, ImageFormat, &[u8])] = &[
        ("WebP", ImageFormat::WebP, webp_bytes.as_slice()),
        ("JpegXl", ImageFormat::JpegXl, case.jxl),
        #[cfg(feature = "avif-read")]
        ("Avif", ImageFormat::Avif, case.avif),
    ];

    assert_opt_in_refused(case.name, inputs);

    let (webp_id, webp_out) = run_sized(
        &webp_bytes,
        ImageFormat::WebP,
        (CORPUS_WIDTH, CORPUS_HEIGHT),
        None,
        ResizeFilter::Area,
        InputProfilePolicy::UseRenderedIcc,
    )
    .unwrap();
    assert_eq!(webp_out.report.color_signal, ColorSignal::RenderedIcc);
    assert_matches(&webp_id, &oracle, &format!("{} WebP identity", case.name));

    for &(fmt_name, format, bytes) in &inputs[1..] {
        let (rows, out) = run_sized(
            bytes,
            format,
            (CORPUS_WIDTH, CORPUS_HEIGHT),
            None,
            ResizeFilter::Area,
            InputProfilePolicy::UseRenderedIcc,
        )
        .unwrap();
        assert_eq!(
            out.report.color_signal,
            ColorSignal::RenderedIcc,
            "{} {fmt_name}",
            case.name
        );
        assert!(
            out.report
                .discarded
                .iter()
                .any(|d| d == Discarded::IccProfile),
            "{} {fmt_name}: Discarded::IccProfile",
            case.name
        );
        assert_matches(
            &rows,
            &oracle,
            &format!("{} {fmt_name} identity", case.name),
        );
        assert_parity_against_webp(case.name, fmt_name, format, "identity", &rows, &webp_id);
    }

    for filter in [ResizeFilter::Area, ResizeFilter::Lanczos3] {
        let (webp_resized, _) = run_sized(
            &webp_bytes,
            ImageFormat::WebP,
            (25, 17),
            None,
            filter,
            InputProfilePolicy::UseRenderedIcc,
        )
        .unwrap();
        for &(fmt_name, format, bytes) in &inputs[1..] {
            let (rows, _) = run_sized(
                bytes,
                format,
                (25, 17),
                None,
                filter,
                InputProfilePolicy::UseRenderedIcc,
            )
            .unwrap();
            assert_parity_against_webp(
                case.name,
                fmt_name,
                format,
                &format!("{filter:?}"),
                &rows,
                &webp_resized,
            );
        }
    }
}

#[cfg(feature = "jpeg-xl-read")]
fn assert_parity_against_webp(
    name: &str,
    fmt_name: &str,
    format: ImageFormat,
    stage: &str,
    rows: &[u8],
    webp: &[u8],
) {
    if format == ImageFormat::Avif {
        assert_eq!(rows, webp, "{name} {stage}: AVIF must match WebP bytes");
    } else {
        let max_diff = rows
            .iter()
            .zip(webp)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(
            max_diff <= 1,
            "{name} {fmt_name} {stage} vs WebP max diff {max_diff}"
        );
    }
}

#[cfg(feature = "jpeg-xl-read")]
#[test]
fn cross_format_display_p3_icc_photos_agree_across_webp_jxl_and_avif() {
    let p3_icc = include_bytes!("fixtures/icc/DisplayP3-v4.icc");
    let corpus = [
        P3ParityCase {
            name: "apple",
            rgb: include_bytes!("fixtures/icc/apple-crop.rgb"),
            jxl: include_bytes!("fixtures/parity/apple-p3-icc.jxl"),
            avif: include_bytes!("fixtures/parity/apple-p3-icc.avif"),
            oracle: "apple-crop-as-p3",
        },
        P3ParityCase {
            name: "seine",
            rgb: include_bytes!("fixtures/icc/seine-crop.rgb"),
            jxl: include_bytes!("fixtures/parity/seine-p3-icc.jxl"),
            avif: include_bytes!("fixtures/parity/seine-p3-icc.avif"),
            oracle: "seine-crop-as-p3",
        },
    ];
    for case in &corpus {
        assert_cross_format_p3_case(case, p3_icc);
    }
}
