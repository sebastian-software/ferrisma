//! Format parity (ADR-0043 D5): one table per property of an image that
//! several formats can carry, with one case per format that can carry it,
//! run through the public `transcode_with`. Each case asserts the same
//! outcome class, error kind, `RefusalReason`, `ColorSignal` and
//! `discarded` entries as the other formats of its row. Where formats
//! differ legitimately, the case asserts the difference and its comment
//! names the format reason; `docs/supported-matrix.md` repeats it. A format
//! that cannot carry a property has no case, and the comment says so.
//!
//! Fixtures are real files from the repository; the ones created for these
//! rows are in `tests/fixtures/parity` (provenance in its README). Run with
//! every adapter: `cargo test -p ferrisma --features cli --test
//! format_parity`; without the AVIF features (x86-64 macOS) the AVIF cases
//! are compiled out and the rest still run.
#![cfg(all(
    feature = "jpeg-read",
    feature = "webp-read",
    feature = "webp-write",
    feature = "jpeg-xl-read",
    feature = "icc"
))]

use std::sync::Mutex;

#[cfg(feature = "avif-read")]
use ferrisma::pipeline::AvifDecoder;
use ferrisma::pipeline::Threads;
#[cfg(feature = "jpeg-xl-write")]
use ferrisma::pipeline::{AvifOptions, BitDepth, JpegXlLossless, JpegXlOptions};
use ferrisma::pipeline::{
    ColorSignal, Crop, Discarded, EncodeError, EncodeRequest, EncodedImage, EncoderBackend, Engine,
    ImageFormat, InputProfilePolicy, InspectionLimits, OutputFormat, OutputGeometry,
    OutputSettings, ProcessingErrorKind, RefusalReason, RowEncoder, TransformOptions, inspect,
    transcode, transcode_with,
};
use ferrisma::recipe::{Crop as RecipeCrop, Recipe, RecipeLimits, Source};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const JXL_DATA: &str = "codecs/libjxl-rs/tests/data/";
const AVIF_DATA: &str = "codecs/libavif-rs/upstream/libavif/tests/data/";

const STRICT: InputProfilePolicy = InputProfilePolicy::Strict;
const ASSUME: InputProfilePolicy = InputProfilePolicy::AssumeSrgbIfMissing;
const RENDERED: InputProfilePolicy = InputProfilePolicy::UseRenderedIcc;
const POLICIES: [InputProfilePolicy; 3] = [STRICT, ASSUME, RENDERED];

fn read(path: &str) -> Vec<u8> {
    std::fs::read(format!("{ROOT}/{path}")).unwrap_or_else(|error| panic!("{path}: {error}"))
}

// ---------------------------------------------------------------------------
// The outcome of one case, reduced to what parity compares.

/// What a transcode did with a property. `Accepted` carries the color
/// signal, the discarded classes the row is about, and what the rows show.
#[derive(Clone, Debug, PartialEq)]
enum Outcome {
    Accepted {
        signal: ColorSignal,
        /// Only the classes the row names; other classes belong to other
        /// properties of the same file (its EXIF, for example).
        discarded: Vec<Discarded>,
        /// Some output alpha is below 255.
        alpha: bool,
    },
    Refused(ProcessingErrorKind, Option<RefusalReason>),
}

struct Capture(Mutex<(Vec<u8>, bool)>);
struct CaptureRows<'a>(&'a Mutex<(Vec<u8>, bool)>);

impl EncoderBackend for Capture {
    fn format(&self) -> OutputFormat {
        OutputFormat::WebP
    }
    fn name(&self) -> &'static str {
        "test-parity-capture"
    }
    fn begin(&self, request: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        self.0.lock().unwrap().1 = request.has_alpha;
        Ok(Box::new(CaptureRows(&self.0)))
    }
}

impl RowEncoder for CaptureRows<'_> {
    fn write_row(&mut self, _: u32, row: &[u8]) -> Result<(), EncodeError> {
        self.0.lock().unwrap().0.extend_from_slice(row);
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        Ok(EncodedImage::new(OutputFormat::WebP, Vec::new(), 0, false))
    }
}

/// The straight RGBA8 rows of one transcode with custom `options`, or its error.
fn rows_with(
    bytes: &[u8],
    format: ImageFormat,
    options: &TransformOptions,
) -> Result<
    (Vec<u8>, ferrisma::pipeline::ProcessingReport),
    (ProcessingErrorKind, Option<RefusalReason>),
> {
    let capture = Capture(Mutex::new((Vec::new(), false)));
    let output = transcode_with(bytes, format, options, &capture)
        .map_err(|error| (error.kind(), error.refusal_reason()))?;
    Ok((capture.0.into_inner().unwrap().0, output.report))
}

/// The straight RGBA8 rows of one transcode at `size`, or its error.
fn rows(
    bytes: &[u8],
    format: ImageFormat,
    policy: InputProfilePolicy,
    size: (u32, u32),
) -> Result<
    (Vec<u8>, ferrisma::pipeline::ProcessingReport),
    (ProcessingErrorKind, Option<RefusalReason>),
> {
    let options = TransformOptions::new(OutputGeometry::Exact {
        width: size.0,
        height: size.1,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_profile_policy(policy)
    .with_transform_threads(Threads::ONE);
    rows_with(bytes, format, &options)
}

/// The outcome of `bytes` under `policy`, keeping the discarded classes in
/// `classes`.
fn outcome(
    bytes: &[u8],
    format: ImageFormat,
    policy: InputProfilePolicy,
    classes: &[Discarded],
) -> Outcome {
    match rows(bytes, format, policy, (4, 4)) {
        Ok((rows, report)) => Outcome::Accepted {
            signal: report.color_signal,
            discarded: report
                .discarded
                .iter()
                .filter(|class| classes.contains(class))
                .collect(),
            alpha: rows.as_chunks::<4>().0.iter().any(|pixel| pixel[3] < 255),
        },
        Err((kind, reason)) => Outcome::Refused(kind, reason),
    }
}

/// One row of the table: every case must have `expected`.
#[track_caller]
fn assert_row(
    property: &str,
    cases: &[(&str, ImageFormat, &[u8])],
    policy: InputProfilePolicy,
    classes: &[Discarded],
    expected: &Outcome,
) {
    for (name, format, bytes) in cases {
        assert_eq!(
            &outcome(bytes, *format, policy, classes),
            expected,
            "{property}: {name} ({format:?}) under {policy:?}"
        );
    }
}

fn accepted(signal: ColorSignal, discarded: &[Discarded], alpha: bool) -> Outcome {
    Outcome::Accepted {
        signal,
        discarded: discarded.to_vec(),
        alpha,
    }
}

fn refused(kind: ProcessingErrorKind, reason: RefusalReason) -> Outcome {
    Outcome::Refused(kind, Some(reason))
}

fn refused_no_reason(kind: ProcessingErrorKind) -> Outcome {
    Outcome::Refused(kind, None)
}

// ---------------------------------------------------------------------------
// Color signaling.

/// A typed sRGB signal, JPEG XL's enum color encoding and AVIF's `nclx`
/// (owner decision 2026-11-15, #222), is read under every policy and named
/// `Cicp`. JPEG and WebP have no typed color signal (format reason: their
/// only color evidence is an ICC profile), so they have no case.
#[test]
fn typed_srgb_is_read_under_every_policy() {
    let jxl = read("tests/fixtures/orientation/jxl-1.jxl");
    let lossy_jxl = read("tests/fixtures/sample.jxl");
    #[allow(unused_mut)]
    let mut cases: Vec<(&str, ImageFormat, &[u8])> = vec![
        ("jxl-1.jxl (lossless)", ImageFormat::JpegXl, &jxl),
        ("sample.jxl (lossy XYB)", ImageFormat::JpegXl, &lossy_jxl),
    ];
    #[cfg(feature = "avif-read")]
    let avif = read(&format!("{AVIF_DATA}colors_sdr_srgb.avif"));
    #[cfg(feature = "avif-read")]
    cases.push(("colors_sdr_srgb.avif", ImageFormat::Avif, &avif));
    for policy in POLICIES {
        assert_row(
            "typed sRGB",
            &cases,
            policy,
            &[Discarded::IccProfile],
            &accepted(ColorSignal::Cicp, &[], false),
        );
    }
}

/// A typed signal outside sRGB, Display P3 and linear sRGB has no
/// conversion in the engine: refused with the same reason in both formats.
#[test]
fn typed_signal_outside_the_supported_families_is_refused_alike() {
    let jxl = read("tests/fixtures/jxl-color/lossless-dci-p3.jxl");
    #[allow(unused_mut)]
    let mut cases: Vec<(&str, ImageFormat, &[u8])> =
        vec![("lossless-dci-p3.jxl", ImageFormat::JpegXl, &jxl)];
    #[cfg(feature = "avif-read")]
    let avif = read(&format!("{AVIF_DATA}colors_text_wcg_sdr_rec2020.avif"));
    #[cfg(feature = "avif-read")]
    cases.push(("colors_text_wcg_sdr_rec2020.avif", ImageFormat::Avif, &avif));
    for (policy, reason) in [
        (STRICT, RefusalReason::UnsupportedColorEncoding),
        (ASSUME, RefusalReason::UnsupportedColorEncoding),
        (RENDERED, RefusalReason::RenderedIccMissing),
    ] {
        assert_row(
            "typed signal outside the families",
            &cases,
            policy,
            &[],
            &refused(ProcessingErrorKind::UnsupportedColor, reason),
        );
    }
}

/// An embedded ICC profile needs `UseRenderedIcc` in every format, which
/// converts it and reports the profile as not written.
#[test]
fn embedded_icc_needs_the_rendered_icc_policy_in_every_format() {
    let jpeg = read("codecs/libavif-rs/upstream/libavif/tests/data/paris_exif_xmp_icc.jpg");
    let jxl = read("tests/fixtures/parity/rgb-p3-icc.jxl");
    // The engine's own WebP output carries an sRGB `ICCP` chunk.
    let webp = transcode(
        &jxl,
        ImageFormat::JpegXl,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(RENDERED),
    )
    .unwrap()
    .bytes;
    #[allow(unused_mut)]
    let mut cases: Vec<(&str, ImageFormat, &[u8])> = vec![
        ("paris_exif_xmp_icc.jpg", ImageFormat::Jpeg, &jpeg),
        ("engine WebP output (ICCP)", ImageFormat::WebP, &webp),
        ("rgb-p3-icc.jxl", ImageFormat::JpegXl, &jxl),
    ];
    #[cfg(feature = "avif-read")]
    let avif = read(&format!("{AVIF_DATA}paris_icc_exif_xmp.avif"));
    #[cfg(feature = "avif-read")]
    cases.push((
        "paris_icc_exif_xmp.avif (nclx 2/2/6)",
        ImageFormat::Avif,
        &avif,
    ));
    for policy in [STRICT, ASSUME] {
        assert_row(
            "embedded ICC",
            &cases,
            policy,
            &[],
            &refused(
                ProcessingErrorKind::UnsupportedColor,
                RefusalReason::RenderedIccRequiresOptIn,
            ),
        );
    }
    assert_row(
        "embedded ICC",
        &cases,
        RENDERED,
        &[Discarded::IccProfile],
        &accepted(ColorSignal::RenderedIcc, &[Discarded::IccProfile], false),
    );
}

/// An ICC profile beside a typed signal: only AVIF can carry both (`colr
/// prof` and `colr nclx`); a JPEG XL codestream signals either an enum or a
/// profile, and JPEG and WebP have no typed signal (format reasons). AVIF
/// follows MIAF since 2026-11-15 (owner decision): the profile governs, so
/// every `nclx` gets the embedded-ICC outcome above, whatever its primaries
/// and transfer. Before, a concrete `nclx` other than sRGB beside the
/// profile was refused with `CicpBesideIcc`.
#[cfg(feature = "avif-read")]
#[test]
fn an_icc_profile_beside_nclx_governs_like_any_embedded_profile() {
    let files = [
        read("tests/fixtures/avif-color/icc-nclx-1-13-6.avif"),
        read("tests/fixtures/avif-color/icc-nclx-1-1-6.avif"),
        read(&format!("{AVIF_DATA}paris_icc_exif_xmp.avif")),
        read("tests/fixtures/parity/icc-nclx-12-13-6.avif"),
    ];
    let names = [
        "nclx 1/13/6",
        "nclx 1/1/6",
        "nclx 2/2/6 (avifenc)",
        "nclx 12/13/6",
    ];
    let cases: Vec<(&str, ImageFormat, &[u8])> = names
        .iter()
        .zip(&files)
        .map(|(name, bytes)| (*name, ImageFormat::Avif, bytes.as_slice()))
        .collect();
    for policy in [STRICT, ASSUME] {
        assert_row(
            "ICC beside nclx",
            &cases,
            policy,
            &[],
            &refused(
                ProcessingErrorKind::UnsupportedColor,
                RefusalReason::RenderedIccRequiresOptIn,
            ),
        );
    }
    assert_row(
        "ICC beside nclx",
        &cases,
        RENDERED,
        &[Discarded::IccProfile],
        &accepted(ColorSignal::RenderedIcc, &[Discarded::IccProfile], false),
    );
}

/// A `cicp` tag inside a profile is part of the profile (ADR-0016): when
/// it contradicts the profile's own transform the file is refused with
/// `CicpBesideIcc` in every format that embeds the profile; the fixture is
/// JPEG (`rgb-icc-cicp-p3.jpg`), the code path is the one rendered-ICC
/// stage for every format.
#[test]
fn a_contradicting_cicp_tag_inside_the_profile_is_refused() {
    let jpeg = read("tests/fixtures/parity/rgb-icc-cicp-p3.jpg");
    assert_row(
        "cicp tag inside the profile",
        &[("rgb-icc-cicp-p3.jpg", ImageFormat::Jpeg, &jpeg)],
        RENDERED,
        &[],
        &refused(
            ProcessingErrorKind::UnsupportedColor,
            RefusalReason::CicpBesideIcc,
        ),
    );
}

/// The engine reads its own JPEG XL output, lossy (the default) and
/// lossless, with default settings: the strict policy (#222). Failed before
/// the owner decision of 2026-11-15 with `RenderedIccRequiresOptIn`.
#[cfg(feature = "jpeg-xl-write")]
#[test]
fn the_engine_reads_its_own_jpeg_xl_output_with_default_settings() {
    let source = read("tests/fixtures/orientation/jxl-1.jxl");
    for jpeg_xl in [
        JpegXlOptions::default(),
        JpegXlOptions::Lossless(JpegXlLossless::default()),
    ] {
        let written = transcode(
            &source,
            ImageFormat::JpegXl,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 24,
                height: 16,
            })
            .with_output(OutputSettings::JpegXl(jpeg_xl.clone())),
        )
        .unwrap_or_else(|error| panic!("{jpeg_xl:?}: {error}"));
        let again = transcode(
            &written.bytes,
            ImageFormat::JpegXl,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 24,
                height: 16,
            })
            .with_output(OutputSettings::default_for(OutputFormat::WebP)),
        )
        .unwrap_or_else(|error| panic!("{jpeg_xl:?} read back: {error}"));
        assert_eq!(again.report.color_signal, ColorSignal::Cicp);
        assert!(again.report.discarded.is_empty(), "{jpeg_xl:?}");
    }
}

// ---------------------------------------------------------------------------
// Gray (owner decision 2026-11-15): accepted in every format that carries it
// and expanded to RGB (gray with alpha to RGBA) by one copy, R = G = B,
// after color handling (`src/gray.rs`). WebP has no gray layout (format
// reason: VP8 and VP8L code RGB(A) only), so it has no case.

#[cfg(feature = "avif-read")]
const AVIF_ANDROID: &str =
    "codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/";

/// The rows of a gray input at its own size, checked to be R = G = B.
#[track_caller]
fn assert_expanded_gray(
    name: &str,
    bytes: &[u8],
    format: ImageFormat,
    policy: InputProfilePolicy,
    size: (u32, u32),
) -> (Vec<u8>, ferrisma::pipeline::ProcessingReport) {
    let (rows, report) = rows(bytes, format, policy, size)
        .unwrap_or_else(|error| panic!("{name} under {policy:?}: {error:?}"));
    assert_eq!(rows.len(), size.0 as usize * size.1 as usize * 4, "{name}");
    for pixel in rows.as_chunks::<4>().0 {
        assert!(
            pixel[0] == pixel[1] && pixel[1] == pixel[2],
            "{name}: {pixel:?}"
        );
    }
    (rows, report)
}

/// Gray is accepted and expanded in JPEG, JPEG XL and AVIF. Each file's
/// color signal is its own (untagged JPEG and the Android monochrome AVIF
/// files need `AssumeSrgbIfMissing`; the JPEG XL file is enum gray sRGB, a
/// typed signal), which the color-signaling rows cover; this row asserts
/// the layout outcome: accepted, R = G = B, opaque. (Until 2026-11-15 only
/// JPEG was accepted; JPEG XL and AVIF were refused with
/// `UnsupportedLayout`.)
#[test]
fn gray_is_expanded_to_rgb_in_every_format_that_carries_it() {
    let jpeg = read(&format!("{JXL_DATA}ycbcr-jpeg-gray.jpg"));
    let jxl = read(&format!("{JXL_DATA}ycbcr-jpeg-gray.jxl"));
    #[allow(unused_mut)]
    let mut cases: Vec<(String, ImageFormat, Vec<u8>, ColorSignal)> = vec![
        (
            "ycbcr-jpeg-gray.jpg".into(),
            ImageFormat::Jpeg,
            jpeg,
            ColorSignal::AssumedSrgb,
        ),
        (
            "ycbcr-jpeg-gray.jxl".into(),
            ImageFormat::JpegXl,
            jxl,
            ColorSignal::Cicp,
        ),
    ];
    #[cfg(feature = "avif-read")]
    for depth in ["profile0.8bpc", "profile0.10bpc", "profile2.12bpc"] {
        let name = format!("fox.{depth}.yuv420.monochrome.avif");
        let bytes = read(&format!("{AVIF_ANDROID}{name}"));
        cases.push((name, ImageFormat::Avif, bytes, ColorSignal::AssumedSrgb));
    }
    for (name, format, bytes, signal) in &cases {
        let (rows, report) = assert_expanded_gray(name, bytes, *format, ASSUME, (8, 6));
        assert_eq!(report.color_signal, *signal, "{name}");
        assert!(
            rows.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255),
            "{name}"
        );
    }
}

/// Gray with straight alpha is accepted and expanded to RGBA with the alpha
/// kept. JPEG has no alpha (format reason). AVIF can carry a monochrome
/// image with an alpha item, but the repository has no such file and the
/// workspace AVIF writer cannot write one, so AVIF gray with alpha is
/// **untested** (no fixture) and not claimed; the code path is the gray
/// path above plus libavif's `GRAYA` output.
#[test]
fn gray_with_alpha_is_expanded_to_rgba() {
    for name in [
        "modular-gray-alpha12.jxl",
        "effects_gray_alpha16.jxl",
        "vardct-gray-alpha16.jxl",
    ] {
        let bytes = read(&format!("{JXL_DATA}{name}"));
        for policy in POLICIES {
            let (rows, report) =
                assert_expanded_gray(name, &bytes, ImageFormat::JpegXl, policy, (8, 6));
            assert_eq!(report.color_signal, ColorSignal::Cicp, "{name}");
            assert!(
                rows.as_chunks::<4>().0.iter().any(|pixel| pixel[3] < 255),
                "{name}: alpha"
            );
            assert!(
                !report
                    .discarded
                    .iter()
                    .any(|class| class == Discarded::Unpremultiplied)
            );
        }
    }
}

/// A gray ICC profile (`GRAY`, one gamma-2.2 `kTRC` curve) is converted by
/// its own tone curve under `UseRenderedIcc` and needs that policy like any
/// profile. The result is checked against an independent computation,
/// linear = (v / 255)^2.19921875 for every gray sample v, R = G = B, within
/// the 8-bit encoding of a 1e-5 linear bound. For the JPEG XL file
/// (lossless, written by cjxl) the samples are known from
/// `tools/make.py`; the JPEG file is libjxl's gray JPEG with the profile
/// inserted, whose samples are those of the same file without the profile,
/// read as assumed sRGB at its own size (an identity that returns the
/// decoded codes). AVIF can carry a gray profile beside a monochrome image,
/// but no fixture exists: **untested**.
#[test]
fn a_gray_icc_profile_is_converted_by_its_tone_curve() {
    let jpeg = read("tests/fixtures/parity/gray-gray-icc.jpg");
    let jxl = read("tests/fixtures/parity/gray-gray-icc.jxl");
    let cases: [(&str, ImageFormat, &[u8]); 2] = [
        ("gray-gray-icc.jxl", ImageFormat::JpegXl, &jxl),
        ("gray-gray-icc.jpg", ImageFormat::Jpeg, &jpeg),
    ];
    for policy in [STRICT, ASSUME] {
        assert_row(
            "gray ICC",
            &cases,
            policy,
            &[],
            &refused(
                ProcessingErrorKind::UnsupportedColor,
                RefusalReason::RenderedIccRequiresOptIn,
            ),
        );
    }
    let encode = |linear: f64| {
        let encoded = if linear <= 0.003_130_8 {
            12.92 * linear
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let code = (encoded * 255.0).round().clamp(0.0, 255.0) as u8;
        code
    };
    let known: Vec<u8> = (0..8)
        .flat_map(|y| (0..16).map(move |x| u8::try_from((16 * x + 8 * y) % 256).unwrap()))
        .collect();
    let untagged = read(&format!("{JXL_DATA}ycbcr-jpeg-gray.jpg"));
    let header = ferrisma::pipeline::inspect(
        &untagged,
        ImageFormat::Jpeg,
        &ferrisma::pipeline::InspectionLimits::default(),
    )
    .unwrap();
    let jpeg_size = (header.width, header.height);
    let (stored, _) = assert_expanded_gray(
        "ycbcr-jpeg-gray.jpg",
        &untagged,
        ImageFormat::Jpeg,
        ASSUME,
        jpeg_size,
    );
    let stored: Vec<u8> = stored
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[0])
        .collect();
    for ((name, format, bytes), (samples, size)) in cases
        .into_iter()
        .zip([(known, (16, 8)), (stored, jpeg_size)])
    {
        let (rows, report) = assert_expanded_gray(name, bytes, format, RENDERED, size);
        assert_eq!(report.color_signal, ColorSignal::RenderedIcc, "{name}");
        assert!(
            report
                .discarded
                .iter()
                .any(|class| class == Discarded::IccProfile)
        );
        assert_eq!(rows.len(), samples.len() * 4, "{name}");
        for (index, (pixel, &value)) in rows.as_chunks::<4>().0.iter().zip(&samples).enumerate() {
            let linear = (f64::from(value) / 255.0).powf(2.199_218_75);
            let (lo, hi) = (encode(linear - 1e-5), encode(linear + 1e-5));
            assert!(
                (lo..=hi).contains(&pixel[0]) && pixel[3] == 255,
                "{name} pixel {index} (gray {value}): {} not in {lo}..={hi}",
                pixel[0]
            );
        }
    }
}

/// A profile of the other color space than the decoded channels (an RGB
/// profile beside gray samples, a gray profile beside RGB samples) is
/// refused under `UseRenderedIcc`, never reinterpreted (new reason
/// `IccColorSpaceMismatch`, 2026-11-15). Only JPEG fixtures exist: JPEG XL
/// requires a gray profile for gray channels in the codestream itself.
#[test]
fn an_icc_profile_of_the_other_color_space_is_refused() {
    let gray_rgb = read("tests/fixtures/parity/gray-rgb-icc.jpg");
    let rgb_gray = read("tests/fixtures/parity/rgb-gray-icc.jpg");
    assert_row(
        "ICC color space mismatch",
        &[
            ("gray-rgb-icc.jpg", ImageFormat::Jpeg, &gray_rgb),
            ("rgb-gray-icc.jpg", ImageFormat::Jpeg, &rgb_gray),
        ],
        RENDERED,
        &[],
        &refused(
            ProcessingErrorKind::UnsupportedColor,
            RefusalReason::IccColorSpaceMismatch,
        ),
    );
}

// ---------------------------------------------------------------------------
// Alpha.

/// Straight alpha is carried in every format that has alpha; JPEG has no
/// alpha (format reason).
#[test]
fn straight_alpha_is_kept_in_every_format() {
    let jxl = read(&format!("{JXL_DATA}effects_rgb_alpha8.jxl"));
    // The engine's own WebP output with alpha (the WebP reader has no
    // association other than straight; VP8L/ALPH are unassociated).
    let webp = transcode(
        &jxl,
        ImageFormat::JpegXl,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 6,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP)),
    )
    .unwrap()
    .bytes;
    #[allow(unused_mut)]
    let mut cases: Vec<(&str, ImageFormat, &[u8])> = vec![
        ("effects_rgb_alpha8.jxl", ImageFormat::JpegXl, &jxl),
        ("engine WebP output with alpha", ImageFormat::WebP, &webp),
    ];
    #[cfg(feature = "avif-read")]
    let avif = read(&format!("{AVIF_DATA}abc_color_irot_alpha_irot.avif"));
    #[cfg(feature = "avif-read")]
    cases.push(("abc_color_irot_alpha_irot.avif", ImageFormat::Avif, &avif));
    // The WebP output carries the engine's sRGB ICCP, so its signal is the
    // rendered ICC and it is read under that policy; the JPEG XL and AVIF
    // files are typed sRGB. The alpha outcome is the row's property.
    for (name, format, bytes) in &cases {
        let policy = if *format == ImageFormat::WebP {
            RENDERED
        } else {
            STRICT
        };
        let Outcome::Accepted {
            alpha, discarded, ..
        } = outcome(bytes, *format, policy, &[Discarded::Unpremultiplied])
        else {
            panic!("{name}: refused");
        };
        assert!(alpha, "{name}: alpha kept");
        assert_eq!(discarded, [], "{name}: nothing converted");
    }
}

/// Premultiplied (associated) alpha is accepted and converted to straight
/// alpha in both formats that carry it, and reported as
/// `Discarded::Unpremultiplied` (owner decision 2026-11-15; until then
/// JPEG XL refused it with `AlphaAssociation`). Each format uses its
/// original's own step, which ADR-0043 D2 allows only with a format reason,
/// written into the supported matrix: libavif divides 8/10/12-bit integers,
/// `min(round(c * max / a), max)` with color 0 under alpha 0
/// (`avifRGBImageUnpremultiplyAlpha`); libjxl multiplies float samples by
/// `1 / max(a, 2^-26)` without rounding or clamping (`UnpremultiplyAlpha`),
/// so a color above its alpha in lossy data stays above 1 into the
/// working space. The JPEG XL arithmetic is checked bit for bit in
/// `jxl_alpha_tests::associated_alpha_is_unpremultiplied_by_libjxl`.
/// JPEG and WebP have no premultiplied alpha (format reason).
#[test]
fn premultiplied_alpha_is_converted_and_reported_alike() {
    let jxl = read(&format!("{JXL_DATA}extra-channel-alpha-1-up-1-shift-0.jxl"));
    #[allow(unused_mut)]
    let mut cases: Vec<(&str, ImageFormat, &[u8])> = vec![(
        "extra-channel-alpha-1-up-1-shift-0.jxl",
        ImageFormat::JpegXl,
        &jxl,
    )];
    #[cfg(feature = "avif-read")]
    let avif = read("tests/fixtures/parity/premultiplied-alpha.avif");
    #[cfg(feature = "avif-read")]
    cases.push(("premultiplied-alpha.avif", ImageFormat::Avif, &avif));
    for (name, format, bytes) in &cases {
        for policy in [ASSUME, RENDERED] {
            let Outcome::Accepted {
                alpha, discarded, ..
            } = outcome(bytes, *format, policy, &[Discarded::Unpremultiplied])
            else {
                panic!("{name} under {policy:?}: refused");
            };
            assert!(alpha, "{name}: alpha kept");
            assert_eq!(
                discarded,
                [Discarded::Unpremultiplied],
                "{name} under {policy:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Geometry.

/// Orientation is applied before crop in every format that carries it
/// (EXIF in JPEG and WebP, the codestream in JPEG XL, `irot`/`imir` in
/// AVIF): orientation 6 makes the 24 x 16 stored image 16 x 24 upright.
#[test]
fn orientation_is_applied_before_crop_in_every_format() {
    let full = |width, height| {
        TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_crop(Some(Crop::new(0, 0, width, height)))
        .with_profile_policy(ASSUME)
    };
    let o = "tests/fixtures/orientation/";
    #[allow(unused_mut)]
    let mut cases = vec![
        (format!("{o}jpeg-6.jpg"), ImageFormat::Jpeg, (16, 24)),
        (format!("{o}jxl-6.jxl"), ImageFormat::JpegXl, (16, 24)),
        // The WebP fixture is a 96 x 72 photograph with EXIF orientation 5.
        (
            "tests/fixtures/decoder-work/paris-o5-lossy.webp".to_owned(),
            ImageFormat::WebP,
            (72, 96),
        ),
    ];
    #[cfg(feature = "avif-read")]
    cases.push((format!("{o}avif-6.avif"), ImageFormat::Avif, (16, 24)));
    for (path, format, (width, height)) in cases {
        let bytes = read(&path);
        transcode(&bytes, format, &full(width, height)).unwrap_or_else(|e| panic!("{path}: {e}"));
        let error = transcode(&bytes, format, &full(width + 1, height)).unwrap_err();
        assert_eq!(error.kind(), ProcessingErrorKind::InvalidOptions, "{path}");
    }
}

/// Animation is refused without a first-frame fallback in every format
/// that can animate; JPEG cannot (format reason).
#[test]
fn animation_is_refused_alike() {
    let webp = read("tests/fixtures/decoder-work/animated.webp");
    let jxl = read(&format!(
        "{JXL_DATA}decoder-geometry/sequence-reference-overwrite-animation-1.jxl"
    ));
    #[allow(unused_mut)]
    let mut cases: Vec<(&str, ImageFormat, &[u8])> = vec![
        ("animated.webp", ImageFormat::WebP, &webp),
        (
            "sequence-reference-overwrite-animation-1.jxl",
            ImageFormat::JpegXl,
            &jxl,
        ),
    ];
    #[cfg(feature = "avif-read")]
    let avif = read(&format!("{AVIF_DATA}colors-animated-8bpc.avif"));
    #[cfg(feature = "avif-read")]
    cases.push(("colors-animated-8bpc.avif", ImageFormat::Avif, &avif));
    for policy in POLICIES {
        assert_row(
            "animation",
            &cases,
            policy,
            &[],
            &refused(
                ProcessingErrorKind::UnsupportedInput,
                RefusalReason::Animation,
            ),
        );
    }
}

// ---------------------------------------------------------------------------
// Bit depth (ADR-0043 decided application, owner decision of 2026-11-15;
// ADR-0021 amendment): the output depth follows the input's by one rule in
// every format that can represent it, the nearest admitted depth below where
// it cannot, and `PrecisionReduced` exactly when the output holds fewer bits
// than the input. WebP is 8-bit by its format (VP8 and VP8L); AVIF ends at
// 12 bits (AV1's largest); JPEG XL holds 8 to 16 integer bits. These are the
// format reasons of the matrix row "Bit depth".

/// (output depth, `PrecisionReduced`) of one transcode.
#[cfg(feature = "jpeg-xl-write")]
fn depth_outcome(
    bytes: &[u8],
    input: ImageFormat,
    output: OutputFormat,
    depth: Option<u8>,
) -> (u8, u8, bool) {
    let bits = depth.map_or(BitDepth::FollowInput, BitDepth::Exact);
    let settings = match output {
        OutputFormat::JpegXl => OutputSettings::JpegXl(JpegXlOptions::Lossless(
            JpegXlLossless::default().with_depth(bits),
        )),
        OutputFormat::Avif => OutputSettings::Avif(AvifOptions::default().with_depth(bits)),
        _ => {
            assert!(depth.is_none(), "WebP has no depth setting");
            OutputSettings::default_for(output)
        }
    };
    let options = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 9,
    })
    .with_output(settings)
    .with_profile_policy(ASSUME)
    .with_transform_threads(Threads::ONE);
    let result = transcode(bytes, input, &options)
        .unwrap_or_else(|error| panic!("{input:?} to {output:?} at {depth:?}: {error}"));
    let reduced = result
        .report
        .discarded
        .iter()
        .any(|class| class == Discarded::PrecisionReduced);
    (
        result.report.input_depth,
        result.report.output_depth,
        reduced,
    )
}

#[cfg(feature = "jpeg-xl-write")]
#[test]
fn depth_follows_the_input_in_every_output() {
    #[cfg_attr(not(feature = "avif-read"), allow(unused_mut))]
    let mut inputs = vec![
        (read("tests/fixtures/sample.jpg"), ImageFormat::Jpeg, 8),
        (
            read("tests/fixtures/webp/reference-lossy.webp"),
            ImageFormat::WebP,
            8,
        ),
        (
            read("tests/fixtures/jxl-lossless/rgb-37x19.jxl"),
            ImageFormat::JpegXl,
            8,
        ),
        (
            read("tests/fixtures/jxl-deep/d10-37x19-a0-lossless.jxl"),
            ImageFormat::JpegXl,
            10,
        ),
        (
            read("tests/fixtures/jxl-deep/d12-37x19-a1-lossless.jxl"),
            ImageFormat::JpegXl,
            12,
        ),
        (
            read("tests/fixtures/jxl-deep/d16-37x19-a0-lossless.jxl"),
            ImageFormat::JpegXl,
            16,
        ),
    ];
    #[cfg(feature = "avif-read")]
    {
        const ANDROID: &str = "codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/";
        for (file, depth) in [
            ("fox.profile0.8bpc.yuv420.avif", 8),
            ("fox.profile0.10bpc.yuv420.avif", 10),
            ("fox.profile2.12bpc.yuv444.avif", 12),
        ] {
            inputs.push((read(&format!("{ANDROID}{file}")), ImageFormat::Avif, depth));
        }
    }
    let mut outputs = vec![
        (OutputFormat::WebP, &[8_u8][..]),
        (
            OutputFormat::JpegXl,
            &[8, 9, 10, 11, 12, 13, 14, 15, 16][..],
        ),
    ];
    if cfg!(feature = "avif-write") {
        outputs.push((OutputFormat::Avif, &[8, 10, 12][..]));
    }
    for (bytes, input, depth) in &inputs {
        for &(output, admitted) in &outputs {
            // The one rule: the largest admitted depth at most the input's.
            let expected = admitted
                .iter()
                .copied()
                .filter(|d| d <= depth)
                .max()
                .unwrap();
            assert_eq!(
                depth_outcome(bytes, *input, output, None),
                (*depth, expected, expected < *depth),
                "{input:?} {depth}-bit to {output:?}"
            );
            // An explicit depth overrides the rule, in each format that
            // has the setting; below the input it is reported, above it
            // is not (the content is quantized at that depth).
            if output != OutputFormat::WebP {
                for &explicit in admitted {
                    assert_eq!(
                        depth_outcome(bytes, *input, output, Some(explicit)),
                        (*depth, explicit, explicit < *depth),
                        "{input:?} {depth}-bit to {output:?} at {explicit}"
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Synthetic container helpers for metadata, HDR ICC, and oversized-ICC rows.

/// Extract the raw ICC profile bytes from the `colr` `prof` box of an AVIF
/// fixture (e.g. `tests/fixtures/avif-color/icc-pq.avif`).
fn extract_avif_colr_prof(avif: &[u8]) -> Vec<u8> {
    let tag_pos = avif
        .windows(8)
        .position(|window| window == b"colrprof")
        .expect("AVIF fixture must carry a `colr` `prof` box");
    let box_start = tag_pos - 4;
    let size = u32::from_be_bytes(avif[box_start..box_start + 4].try_into().unwrap()) as usize;
    avif[tag_pos + 8..box_start + size].to_vec()
}

/// Build an ICC-shaped byte buffer of `len` bytes (`len >= 128`) starting from
/// the repository's sRGB profile header with its 4-byte declared profile size
/// set to `len`.
fn synthetic_icc(len: usize) -> Vec<u8> {
    assert!(len >= 128);
    let base = read("assets/icc/sRGB2014.icc");
    let mut profile = vec![0_u8; len];
    let copy_len = base.len().min(len);
    profile[..copy_len].copy_from_slice(&base[..copy_len]);
    let declared = u32::try_from(len).unwrap();
    profile[..4].copy_from_slice(&declared.to_be_bytes());
    profile
}

/// Embed `icc` into a JPEG via standard APP2 `ICC_PROFILE\0` chunks right
/// after SOI. JPEG's 1-byte sequence count (`1..=255`) and 16-bit segment
/// length limit a valid JPEG profile to `255 * 65_519 = 16,707,345` bytes.
fn with_jpeg_icc(jpeg: &[u8], icc: &[u8]) -> Vec<u8> {
    const MAX_CHUNK: usize = 65_519;
    assert_eq!(&jpeg[..2], &[0xff, 0xd8]);
    let chunks: Vec<&[u8]> = icc.chunks(MAX_CHUNK).collect();
    let total = u8::try_from(chunks.len()).expect("JPEG supports at most 255 APP2 ICC chunks");
    assert!(total >= 1);
    let mut out = Vec::with_capacity(jpeg.len() + icc.len() + chunks.len() * 18);
    out.extend_from_slice(&jpeg[..2]);
    for (index, chunk) in chunks.into_iter().enumerate() {
        let seq = u8::try_from(index + 1).unwrap();
        let seg_len = u16::try_from(chunk.len() + 16).unwrap();
        out.extend_from_slice(&[0xff, 0xe2]);
        out.extend_from_slice(&seg_len.to_be_bytes());
        out.extend_from_slice(b"ICC_PROFILE\0");
        out.push(seq);
        out.push(total);
        out.extend_from_slice(chunk);
    }
    out.extend_from_slice(&jpeg[2..]);
    out
}

/// Wrap `tests/fixtures/webp/reference-lossy.webp` (128x128) in an extended
/// `VP8X` container carrying optional chunks before (`ICCP`) and after (`EXIF`,
/// `XMP `) the `VP8 ` bitstream.
fn with_webp_extended(
    plain: &[u8],
    flags: u8,
    before_image: &[([u8; 4], &[u8])],
    after_image: &[([u8; 4], &[u8])],
) -> Vec<u8> {
    assert_eq!(&plain[..4], b"RIFF");
    assert_eq!(&plain[8..12], b"WEBP");
    let append_chunk = |dst: &mut Vec<u8>, tag: [u8; 4], payload: &[u8]| {
        dst.extend_from_slice(&tag);
        dst.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_le_bytes());
        dst.extend_from_slice(payload);
        if !payload.len().is_multiple_of(2) {
            dst.push(0);
        }
    };
    let mut body = Vec::new();
    // 128x128 canvas: width - 1 = 127, height - 1 = 127 (24-bit little-endian).
    append_chunk(&mut body, *b"VP8X", &[flags, 0, 0, 0, 127, 0, 0, 127, 0, 0]);
    for &(tag, payload) in before_image {
        append_chunk(&mut body, tag, payload);
    }
    body.extend_from_slice(&plain[12..]);
    for &(tag, payload) in after_image {
        append_chunk(&mut body, tag, payload);
    }
    let mut out = Vec::with_capacity(12 + body.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&u32::try_from(body.len() + 4).unwrap().to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(&body);
    out
}

/// Replace the `colr` `prof` payload inside
/// `tests/fixtures/avif-color/icc-nclx-1-13-6.avif` with `icc`, adjusting box
/// sizes and the `iloc` base offset.
#[cfg(feature = "avif-read")]
fn with_avif_icc(avif: &[u8], icc: &[u8]) -> Vec<u8> {
    let u32_at = |buf: &[u8], at: usize| u32::from_be_bytes(buf[at..at + 4].try_into().unwrap());
    let find_box = |buf: &[u8], kind: &[u8; 4]| {
        buf.windows(4)
            .position(|window| window == kind)
            .expect("expected ISOBMFF box")
            - 4
    };
    let meta = find_box(avif, b"meta");
    let iloc = find_box(avif, b"iloc");
    let iprp = find_box(avif, b"iprp");
    let ipco = find_box(avif, b"ipco");
    let colr = avif
        .windows(8)
        .position(|window| window == b"colrprof")
        .expect("expected `colr` `prof` box")
        - 4;
    let old_colr_size = u32_at(avif, colr) as usize;
    let old_icc_start = colr + 12;
    let old_icc_end = colr + old_colr_size;
    let old_icc_len = old_icc_end - old_icc_start;
    let add_delta = |value: u32| -> u32 {
        let updated = usize::try_from(value).unwrap() + icc.len() - old_icc_len;
        u32::try_from(updated).unwrap()
    };
    let mut out = Vec::with_capacity(avif.len() + icc.len() - old_icc_len);
    out.extend_from_slice(&avif[..old_icc_start]);
    out.extend_from_slice(icc);
    out.extend_from_slice(&avif[old_icc_end..]);
    for offset in [meta, iprp, ipco, colr] {
        let updated = add_delta(u32_at(avif, offset));
        out[offset..offset + 4].copy_from_slice(&updated.to_be_bytes());
    }
    // `icc-nclx-1-13-6.avif` has a version-0 `iloc` with 4-byte `base_offset`
    // at `iloc + 20..iloc + 24` pointing at `mdat`.
    let base_offset_pos = iloc + 20;
    assert_eq!(u32_at(avif, base_offset_pos), 0x036f);
    let updated_base = add_delta(u32_at(avif, base_offset_pos));
    out[base_offset_pos..base_offset_pos + 4].copy_from_slice(&updated_base.to_be_bytes());
    out
}

struct JxlBitReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> JxlBitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn bits(&mut self, count: usize) -> u32 {
        let mut value = 0_u32;
        for i in 0..count {
            let bit = u32::from((self.data[(self.pos + i) / 8] >> ((self.pos + i) % 8)) & 1);
            value |= bit << i;
        }
        self.pos += count;
        value
    }

    fn bool(&mut self) -> bool {
        self.bits(1) == 1
    }

    fn u32(&mut self, dists: &[(bool, u32, usize); 4]) -> u32 {
        let (is_bits, base, width) = dists[self.bits(2) as usize];
        if is_bits {
            base + self.bits(width)
        } else {
            base
        }
    }

    fn enum_val(&mut self) -> u32 {
        const ENUM: [(bool, u32, usize); 4] =
            [(false, 0, 0), (false, 1, 0), (true, 2, 4), (true, 18, 6)];
        self.u32(&ENUM)
    }

    fn skip_size_header(&mut self) {
        const SIZE: [(bool, u32, usize); 4] =
            [(true, 1, 9), (true, 1, 13), (true, 1, 18), (true, 1, 30)];
        let div8 = self.bool();
        if div8 {
            self.bits(5);
        } else {
            self.u32(&SIZE);
        }
        if self.bits(3) == 0 {
            if div8 {
                self.bits(5);
            } else {
                self.u32(&SIZE);
            }
        }
    }
}

struct JxlBitWriter {
    out: Vec<u8>,
    acc: u64,
    bits: u32,
}

impl JxlBitWriter {
    fn with_capacity(bytes: usize) -> Self {
        Self {
            out: Vec::with_capacity(bytes),
            acc: 0,
            bits: 0,
        }
    }

    fn write_bits(&mut self, count: u32, value: u64) {
        let mask = if count == 64 {
            u64::MAX
        } else {
            (1_u64 << count) - 1
        };
        self.acc |= (value & mask) << self.bits;
        self.bits += count;
        while self.bits >= 8 {
            self.out.push((self.acc & 0xff) as u8);
            self.acc >>= 8;
            self.bits -= 8;
        }
    }

    fn write_u64(&mut self, value: u64) {
        if value == 0 {
            self.write_bits(2, 0);
        } else if value <= 16 {
            self.write_bits(2, 1);
            self.write_bits(4, value - 1);
        } else if value <= 272 {
            self.write_bits(2, 2);
            self.write_bits(8, value - 17);
        } else {
            self.write_bits(2, 3);
            self.write_bits(12, value & 0xfff);
            let mut rem = value >> 12;
            let mut shift = 12;
            while rem > 0 {
                self.write_bits(1, 1);
                if shift == 60 {
                    self.write_bits(4, rem & 0xf);
                    return;
                }
                self.write_bits(8, rem & 0xff);
                rem >>= 8;
                shift += 8;
            }
            self.write_bits(1, 0);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.out.push((self.acc & 0xff) as u8);
        }
        self.out
    }
}

fn push_jxl_varint(dst: &mut Vec<u8>, mut value: usize) {
    loop {
        let byte = u8::try_from(value & 0x7f).unwrap();
        value >>= 7;
        if value > 0 {
            dst.push(byte | 0x80);
        } else {
            dst.push(byte);
            return;
        }
    }
}

/// Build the pre-entropy predicted ICC byte stream accepted by libjxl's
/// `unpredict_icc` (mirrors `tests/fixtures/jxl-color/tools/embed_icc.py`).
fn predict_jxl_icc(icc: &[u8]) -> Vec<u8> {
    assert!(icc.len() >= 128);
    let osize = icc.len();
    let mut header = [0_u8; 128];
    header[..4].copy_from_slice(&u32::try_from(osize).unwrap().to_be_bytes());
    header[8] = 4;
    header[12..24].copy_from_slice(b"mntrRGB XYZ ");
    header[36..40].copy_from_slice(b"acsp");
    header[70..80].copy_from_slice(&[246, 214, 0, 1, 0, 0, 0, 0, 211, 45]);

    let mut data = Vec::with_capacity(osize);
    for (i, &byte) in icc[..128].iter().enumerate() {
        if i == 8 {
            header[80..84].copy_from_slice(&icc[4..8]);
        }
        if i == 41 {
            if icc[40] == b'A' {
                header[41..44].copy_from_slice(b"PPL");
            }
            if icc[40] == b'M' {
                header[41..44].copy_from_slice(b"SFT");
            }
        }
        if i == 42 {
            if &icc[40..42] == b"SG" {
                header[42..44].copy_from_slice(b"I ");
            }
            if &icc[40..42] == b"SU" {
                header[42..44].copy_from_slice(b"NW");
            }
        }
        data.push(byte.wrapping_sub(header[i]));
    }
    let rest_len = osize - 128;
    let mut cmds = vec![0_u8];
    if rest_len > 0 {
        cmds.push(1); // COMMAND_INSERT
        push_jxl_varint(&mut cmds, rest_len);
        data.extend_from_slice(&icc[128..]);
    }
    let mut out = Vec::with_capacity(16 + cmds.len() + data.len());
    push_jxl_varint(&mut out, osize);
    push_jxl_varint(&mut out, cmds.len());
    out.extend_from_slice(&cmds);
    out.extend_from_slice(&data);
    out
}

/// Embed an arbitrary ICC profile into a bare non-default JPEG XL codestream
/// (such as `tests/fixtures/orientation/jxl-1.jxl`) with `want_icc = true` and
/// a flat 8-bit prefix-coded ICC stream (ISO/IEC 18181-1).
fn with_jxl_icc(jxl: &[u8], icc: &[u8]) -> Vec<u8> {
    const DEPTH: [(bool, u32, usize); 4] =
        [(false, 8, 0), (false, 10, 0), (false, 12, 0), (true, 1, 6)];
    const EXTRA: [(bool, u32, usize); 4] =
        [(false, 0, 0), (false, 1, 0), (true, 2, 4), (true, 1, 12)];
    assert_eq!(&jxl[..2], &[0xff, 0x0a], "bare JPEG XL codestream required");
    let mut reader = JxlBitReader::new(jxl);
    reader.pos = 16;
    reader.skip_size_header();
    assert!(!reader.bool(), "expected non-default ImageMetadata");
    assert!(!reader.bool(), "extra_fields unsupported in helper");
    assert!(!reader.bool(), "float_sample unsupported in helper");
    reader.u32(&DEPTH);
    reader.bool(); // modular_16bit_buffers
    assert_eq!(
        reader.u32(&EXTRA),
        0,
        "extra channels unsupported in helper"
    );
    reader.bool(); // xyb_encoded
    let ce_start = reader.pos;
    if !reader.bool() {
        assert!(!reader.bool(), "source already has want_icc=true");
        let space = reader.enum_val();
        if space != 3 {
            assert_ne!(reader.enum_val(), 2, "custom white point unsupported");
        }
        if !matches!(space, 1 | 3) {
            assert_ne!(reader.enum_val(), 2, "custom primaries unsupported");
        }
        if reader.bool() {
            reader.bits(24);
        } else {
            reader.enum_val();
        }
        reader.enum_val(); // rendering_intent
    }
    let ce_end = reader.pos;
    assert_eq!(reader.bits(2), 0, "extensions unsupported");
    assert!(reader.bool(), "default_m expected");
    let header_end = reader.pos;

    let enc = predict_jxl_icc(icc);
    let mut writer = JxlBitWriter::with_capacity(jxl.len() + enc.len() + 32);
    for i in 0..ce_start {
        let bit = u64::from((jxl[i / 8] >> (i % 8)) & 1);
        writer.write_bits(1, bit);
    }
    // ColourEncoding: all_default = 0, want_icc = 1, colour_space = RGB (0).
    writer.write_bits(1, 0);
    writer.write_bits(1, 1);
    writer.write_bits(2, 0);
    for i in ce_end..header_end {
        let bit = u64::from((jxl[i / 8] >> (i % 8)) & 1);
        writer.write_bits(1, bit);
    }
    writer.write_u64(u64::try_from(enc.len()).unwrap());
    writer.write_bits(1, 0); // LZ77 disabled
    writer.write_bits(1, 1); // simple context map (41 contexts -> 1 histogram)
    writer.write_bits(2, 0);
    writer.write_bits(1, 1); // use_prefix_code = 1
    writer.write_bits(4, 8); // split_exponent = 8
    writer.write_bits(4, 0); // msb_in_token = 0
    writer.write_bits(4, 0); // lsb_in_token = 0
    // varlen_u16(255): 1, 7 (4 bits), 127 (7 bits).
    writer.write_bits(1, 1);
    writer.write_bits(4, 7);
    writer.write_bits(7, 127);
    // Flat 8-bit Huffman code for all 256 symbols.
    writer.write_bits(2, 0);
    for idx in [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15] {
        if idx == 8 {
            writer.write_bits(4, 0b0111);
        } else {
            writer.write_bits(2, 0b00);
        }
    }
    for byte in enc {
        writer.write_bits(8, u64::from(byte.reverse_bits()));
    }
    let mut out = writer.finish();
    out.extend_from_slice(&jxl[header_end.div_ceil(8)..]);
    out
}

// ---------------------------------------------------------------------------
// HDR refusal under default `HdrPolicy::Refuse` (ADR-0043, ADR-0047).

/// Typed PQ (transfer 16) and HLG (transfer 18) inputs are refused with
/// `UnsupportedColor` + `RefusalReason::HdrTransfer` under default
/// `HdrPolicy::Refuse` and every `InputProfilePolicy`, across both JPEG XL
/// and AVIF (both `Dav1d` and `Libaom`). JPEG and WebP have no typed HDR CICP
/// signal (`docs/supported-matrix.md`, Format parity "Typed HDR").
#[test]
fn hdr_pq_and_hlg_are_refused_alike_under_default_policy() {
    let jxl_pq = read("tests/fixtures/jxl-color/lossless-pq.jxl");
    let jxl_hlg = read("tests/fixtures/jxl-color/lossless-hlg.jxl");
    let jxl_xyb_pq = read("tests/fixtures/jxl-color/xyb-pq.jxl");
    let jxl_custom_pq = read("tests/fixtures/jxl-color/lossless-custom-pq.jxl");
    let jxl_custom_hlg = read("tests/fixtures/jxl-color/lossless-custom-hlg.jxl");
    #[allow(unused_mut)]
    let mut cases: Vec<(&str, ImageFormat, &[u8])> = vec![
        ("lossless-pq.jxl", ImageFormat::JpegXl, &jxl_pq),
        ("lossless-hlg.jxl", ImageFormat::JpegXl, &jxl_hlg),
        ("xyb-pq.jxl", ImageFormat::JpegXl, &jxl_xyb_pq),
        (
            "lossless-custom-pq.jxl",
            ImageFormat::JpegXl,
            &jxl_custom_pq,
        ),
        (
            "lossless-custom-hlg.jxl",
            ImageFormat::JpegXl,
            &jxl_custom_hlg,
        ),
    ];
    #[cfg(feature = "avif-read")]
    let avif_fixtures = [
        (
            "colors_hdr_rec2020.avif",
            read(&format!("{AVIF_DATA}colors_hdr_rec2020.avif")),
        ),
        (
            "colors_hdr_p3.avif",
            read(&format!("{AVIF_DATA}colors_hdr_p3.avif")),
        ),
        (
            "colors_hdr_srgb.avif",
            read(&format!("{AVIF_DATA}colors_hdr_srgb.avif")),
        ),
        (
            "cicp-pq-identity.avif",
            read("tests/fixtures/avif-color/cicp-pq-identity.avif"),
        ),
        (
            "cicp-hlg.avif",
            read("tests/fixtures/avif-color/cicp-hlg.avif"),
        ),
        (
            "cicp-hlg-limited.avif",
            read("tests/fixtures/avif-color/cicp-hlg-limited.avif"),
        ),
        (
            "cicp-p3-hlg.avif",
            read("tests/fixtures/avif-color/cicp-p3-hlg.avif"),
        ),
    ];
    #[cfg(feature = "avif-read")]
    for (name, bytes) in &avif_fixtures {
        cases.push((name, ImageFormat::Avif, bytes.as_slice()));
    }
    let expected = refused(
        ProcessingErrorKind::UnsupportedColor,
        RefusalReason::HdrTransfer,
    );
    for policy in POLICIES {
        assert_row("typed HDR refusal", &cases, policy, &[], &expected);
    }
    // Verify AVIF HDR refusal also matches on the libaom reference decoder.
    #[cfg(feature = "avif-read")]
    for (name, bytes) in &avif_fixtures {
        for policy in POLICIES {
            let options = TransformOptions::new(OutputGeometry::Exact {
                width: 4,
                height: 4,
            })
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_avif_decoder(AvifDecoder::Libaom)
            .with_profile_policy(policy)
            .with_transform_threads(Threads::ONE);
            assert_eq!(
                rows_with(bytes, ImageFormat::Avif, &options).unwrap_err(),
                (
                    ProcessingErrorKind::UnsupportedColor,
                    Some(RefusalReason::HdrTransfer)
                ),
                "typed HDR refusal (libaom): {name} under {policy:?}"
            );
        }
    }
}

/// Embedded ICC profiles carrying a PQ or HLG `cicp` tag fail closed alike in
/// every format: `RenderedIccRequiresOptIn` without opt-in and `CicpBesideIcc`
/// under `UseRenderedIcc` (`docs/supported-matrix.md`, Format parity "Embedded
/// HDR ICC profile").
#[test]
fn embedded_hdr_icc_profiles_are_refused_alike() {
    let pq_icc = extract_avif_colr_prof(&read("tests/fixtures/avif-color/icc-pq.avif"));
    let hlg_icc = extract_avif_colr_prof(&read("tests/fixtures/avif-color/icc-hlg.avif"));
    let base_jpg = read("tests/fixtures/sample.jpg");
    let base_webp = read("tests/fixtures/webp/reference-lossy.webp");
    let jpeg_pq = with_jpeg_icc(&base_jpg, &pq_icc);
    let jpeg_hlg = with_jpeg_icc(&base_jpg, &hlg_icc);
    let webp_pq = with_webp_extended(&base_webp, 0x20, &[(*b"ICCP", &pq_icc)], &[]);
    let webp_hlg = with_webp_extended(&base_webp, 0x20, &[(*b"ICCP", &hlg_icc)], &[]);
    let jxl_pq = read("tests/fixtures/jxl-color/icc-unrecognized-pq.jxl");
    let jxl_hlg = read("tests/fixtures/jxl-color/icc-unrecognized-hlg.jxl");
    #[allow(unused_mut)]
    let mut cases: Vec<(&str, ImageFormat, &[u8])> = vec![
        ("JPEG embedded PQ ICC", ImageFormat::Jpeg, &jpeg_pq),
        ("JPEG embedded HLG ICC", ImageFormat::Jpeg, &jpeg_hlg),
        ("WebP embedded PQ ICC", ImageFormat::WebP, &webp_pq),
        ("WebP embedded HLG ICC", ImageFormat::WebP, &webp_hlg),
        ("JXL embedded PQ ICC", ImageFormat::JpegXl, &jxl_pq),
        ("JXL embedded HLG ICC", ImageFormat::JpegXl, &jxl_hlg),
    ];
    #[cfg(feature = "avif-read")]
    let avif_pq = read("tests/fixtures/avif-color/icc-pq.avif");
    #[cfg(feature = "avif-read")]
    let avif_hlg = read("tests/fixtures/avif-color/icc-hlg.avif");
    #[cfg(feature = "avif-read")]
    {
        cases.push(("AVIF embedded PQ ICC", ImageFormat::Avif, &avif_pq));
        cases.push(("AVIF embedded HLG ICC", ImageFormat::Avif, &avif_hlg));
    }
    for (policy, reason) in [
        (STRICT, RefusalReason::RenderedIccRequiresOptIn),
        (ASSUME, RefusalReason::RenderedIccRequiresOptIn),
        (RENDERED, RefusalReason::CicpBesideIcc),
    ] {
        assert_row(
            "embedded HDR ICC",
            &cases,
            policy,
            &[],
            &refused(ProcessingErrorKind::UnsupportedColor, reason),
        );
    }
}

// ---------------------------------------------------------------------------
// Metadata discards (ADR-0042 D2, ADR-0043 D3): EXIF, XMP, ICC, and preview.
// Each row verifies both presence (reported) and absence (clean baseline) in
// every format that can carry the class (`docs/supported-matrix.md`,
// "Discarded report" and "Format parity").

#[track_caller]
fn assert_discard_presence(
    property: &str,
    class: Discarded,
    present: &[(&str, ImageFormat, InputProfilePolicy, &[u8])],
    absent: &[(&str, ImageFormat, InputProfilePolicy, &[u8])],
) {
    for &(name, format, policy, bytes) in present {
        let Outcome::Accepted { discarded, .. } = outcome(bytes, format, policy, &[class]) else {
            panic!("{property} (present): {name} ({format:?}) under {policy:?} refused");
        };
        assert_eq!(
            discarded,
            [class],
            "{property} (present): {name} ({format:?}) under {policy:?}"
        );
    }
    for &(name, format, policy, bytes) in absent {
        let Outcome::Accepted { discarded, .. } = outcome(bytes, format, policy, &[class]) else {
            panic!("{property} (absent): {name} ({format:?}) under {policy:?} refused");
        };
        assert_eq!(
            discarded,
            [],
            "{property} (absent): {name} ({format:?}) under {policy:?}"
        );
    }
}

/// EXIF is reported as `Discarded::Exif` in every format (even when its
/// orientation is applied) and absent when a file carries no EXIF.
#[test]
fn metadata_exif_discard_is_reported_only_when_present_in_every_format() {
    let jpeg_exif = read("tests/fixtures/orientation/jpeg-6.jpg");
    let jpeg_clean = read("tests/fixtures/sample.jpg");
    let webp_exif = read("tests/fixtures/decoder-work/paris-o5-lossy.webp");
    let webp_clean = read("tests/fixtures/webp/reference-lossy.webp");
    let jxl_exif = read(&format!("{JXL_DATA}decode-test/1x1_exif_xmp.jxl"));
    let jxl_clean = read("tests/fixtures/sample.jxl");
    #[allow(unused_mut)]
    let mut present: Vec<(&str, ImageFormat, InputProfilePolicy, &[u8])> = vec![
        ("jpeg-6.jpg", ImageFormat::Jpeg, ASSUME, &jpeg_exif),
        ("paris-o5-lossy.webp", ImageFormat::WebP, ASSUME, &webp_exif),
        ("1x1_exif_xmp.jxl", ImageFormat::JpegXl, RENDERED, &jxl_exif),
    ];
    #[allow(unused_mut)]
    let mut absent: Vec<(&str, ImageFormat, InputProfilePolicy, &[u8])> = vec![
        ("sample.jpg", ImageFormat::Jpeg, ASSUME, &jpeg_clean),
        (
            "reference-lossy.webp",
            ImageFormat::WebP,
            ASSUME,
            &webp_clean,
        ),
        ("sample.jxl", ImageFormat::JpegXl, STRICT, &jxl_clean),
    ];
    #[cfg(feature = "avif-read")]
    let avif_exif = read(&format!("{AVIF_DATA}paris_icc_exif_xmp.avif"));
    #[cfg(feature = "avif-read")]
    let avif_clean = read(&format!("{AVIF_DATA}colors_sdr_srgb.avif"));
    #[cfg(feature = "avif-read")]
    {
        present.push((
            "paris_icc_exif_xmp.avif",
            ImageFormat::Avif,
            RENDERED,
            &avif_exif,
        ));
        absent.push((
            "colors_sdr_srgb.avif",
            ImageFormat::Avif,
            STRICT,
            &avif_clean,
        ));
    }
    assert_discard_presence("EXIF metadata", Discarded::Exif, &present, &absent);
}

/// XMP (including extended XMP in JPEG and `XMP ` chunks in WebP) is reported
/// as `Discarded::Xmp` in every format and absent when a file carries no XMP.
#[test]
fn metadata_xmp_discard_is_reported_only_when_present_in_every_format() {
    let jpeg_xmp = read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg"));
    let jpeg_ext_xmp = read(&format!("{AVIF_DATA}paris_extended_xmp.jpg"));
    let jpeg_clean = read("tests/fixtures/sample.jpg");
    let webp_clean = read("tests/fixtures/webp/reference-lossy.webp");
    // WebP extended container with XMP flag (bit 2 = 0x04) and an `XMP ` chunk.
    let webp_xmp = with_webp_extended(
        &webp_clean,
        0x04,
        &[],
        &[(*b"XMP ", b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>")],
    );
    let jxl_xmp = read(&format!("{JXL_DATA}decode-test/1x1_exif_xmp.jxl"));
    let jxl_clean = read("tests/fixtures/sample.jxl");
    #[allow(unused_mut)]
    let mut present: Vec<(&str, ImageFormat, InputProfilePolicy, &[u8])> = vec![
        (
            "paris_exif_xmp_icc.jpg",
            ImageFormat::Jpeg,
            RENDERED,
            &jpeg_xmp,
        ),
        (
            "paris_extended_xmp.jpg",
            ImageFormat::Jpeg,
            ASSUME,
            &jpeg_ext_xmp,
        ),
        ("VP8X + XMP WebP", ImageFormat::WebP, ASSUME, &webp_xmp),
        ("1x1_exif_xmp.jxl", ImageFormat::JpegXl, RENDERED, &jxl_xmp),
    ];
    #[allow(unused_mut)]
    let mut absent: Vec<(&str, ImageFormat, InputProfilePolicy, &[u8])> = vec![
        ("sample.jpg", ImageFormat::Jpeg, ASSUME, &jpeg_clean),
        (
            "reference-lossy.webp",
            ImageFormat::WebP,
            ASSUME,
            &webp_clean,
        ),
        ("sample.jxl", ImageFormat::JpegXl, STRICT, &jxl_clean),
    ];
    #[cfg(feature = "avif-read")]
    let avif_xmp = read(&format!("{AVIF_DATA}paris_icc_exif_xmp.avif"));
    #[cfg(feature = "avif-read")]
    let avif_clean = read(&format!("{AVIF_DATA}colors_sdr_srgb.avif"));
    #[cfg(feature = "avif-read")]
    {
        present.push((
            "paris_icc_exif_xmp.avif",
            ImageFormat::Avif,
            RENDERED,
            &avif_xmp,
        ));
        absent.push((
            "colors_sdr_srgb.avif",
            ImageFormat::Avif,
            STRICT,
            &avif_clean,
        ));
    }
    assert_discard_presence("XMP metadata", Discarded::Xmp, &present, &absent);
}

/// Embedded ICC profiles converted under `UseRenderedIcc` are reported as
/// `Discarded::IccProfile` in every format; untagged inputs and enum-only
/// JPEG XL / AVIF inputs never report it.
#[test]
fn metadata_icc_discard_is_reported_only_when_present_in_every_format() {
    let jpeg_icc = read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg"));
    let jpeg_clean = read("tests/fixtures/sample.jpg");
    let webp_clean = read("tests/fixtures/webp/reference-lossy.webp");
    let webp_icc = transcode(
        &webp_clean,
        ImageFormat::WebP,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(ASSUME)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap()
    .bytes;
    let jxl_icc = read("tests/fixtures/parity/rgb-p3-icc.jxl");
    let jxl_clean = read("tests/fixtures/sample.jxl");
    #[allow(unused_mut)]
    let mut present: Vec<(&str, ImageFormat, InputProfilePolicy, &[u8])> = vec![
        (
            "paris_exif_xmp_icc.jpg",
            ImageFormat::Jpeg,
            RENDERED,
            &jpeg_icc,
        ),
        (
            "engine WebP output (ICCP)",
            ImageFormat::WebP,
            RENDERED,
            &webp_icc,
        ),
        ("rgb-p3-icc.jxl", ImageFormat::JpegXl, RENDERED, &jxl_icc),
    ];
    #[allow(unused_mut)]
    let mut absent: Vec<(&str, ImageFormat, InputProfilePolicy, &[u8])> = vec![
        ("sample.jpg", ImageFormat::Jpeg, ASSUME, &jpeg_clean),
        (
            "reference-lossy.webp",
            ImageFormat::WebP,
            ASSUME,
            &webp_clean,
        ),
        (
            "sample.jxl (enum)",
            ImageFormat::JpegXl,
            RENDERED,
            &jxl_clean,
        ),
    ];
    #[cfg(feature = "avif-read")]
    let avif_icc = read(&format!("{AVIF_DATA}paris_icc_exif_xmp.avif"));
    #[cfg(feature = "avif-read")]
    let avif_clean = read(&format!("{AVIF_DATA}colors_sdr_srgb.avif"));
    #[cfg(feature = "avif-read")]
    {
        present.push((
            "paris_icc_exif_xmp.avif",
            ImageFormat::Avif,
            RENDERED,
            &avif_icc,
        ));
        absent.push((
            "colors_sdr_srgb.avif (nclx)",
            ImageFormat::Avif,
            RENDERED,
            &avif_clean,
        ));
    }
    assert_discard_presence("ICC metadata", Discarded::IccProfile, &present, &absent);
}

/// Preview frames are reported as `Discarded::Preview` when present and absent
/// otherwise. Only JPEG XL defines a codestream-level preview frame
/// (`have_preview`); JPEG (any EXIF thumbnail is part of `Discarded::Exif`),
/// WebP (single still image chunk), and AVIF (no separate preview frame class)
/// cannot carry `Discarded::Preview` (`docs/supported-matrix.md`, "Discarded
/// report" and Format parity "Metadata discards: Preview").
#[test]
fn metadata_preview_discard_is_reported_only_when_present() {
    let jxl_preview = read(&format!(
        "{JXL_DATA}decoder-geometry/sequence-preview-main-0-0-0.jxl"
    ));
    let jxl_clean = read("tests/fixtures/sample.jxl");
    assert_discard_presence(
        "preview frame",
        Discarded::Preview,
        &[(
            "sequence-preview-main-0-0-0.jxl",
            ImageFormat::JpegXl,
            RENDERED,
            &jxl_preview,
        )],
        &[("sample.jxl", ImageFormat::JpegXl, RENDERED, &jxl_clean)],
    );
}

// ---------------------------------------------------------------------------
// Oversized ICC profile (#518).

/// An embedded ICC profile above the CMS's 4 MiB cap (`src/cms.rs`) and at or
/// below the 16 MiB reader cap behaves identically across every format:
/// `RenderedIccRequiresOptIn` under `Strict` and `AssumeSrgbIfMissing`, and
/// `UnsupportedColor` with no refusal reason under `UseRenderedIcc`
/// (`docs/supported-matrix.md`, Format parity "Oversized ICC profile (> 4 MiB)").
#[test]
fn oversized_icc_above_cms_cap_is_refused_alike_in_every_format() {
    let over_4_mib = synthetic_icc(4 * 1024 * 1024 + 1);
    let jpeg = with_jpeg_icc(&read("tests/fixtures/sample.jpg"), &over_4_mib);
    let webp = with_webp_extended(
        &read("tests/fixtures/webp/reference-lossy.webp"),
        0x20,
        &[(*b"ICCP", &over_4_mib)],
        &[],
    );
    let jxl = with_jxl_icc(&read("tests/fixtures/orientation/jxl-1.jxl"), &over_4_mib);
    #[allow(unused_mut)]
    let mut cases: Vec<(&str, ImageFormat, &[u8])> = vec![
        ("JPEG > 4 MiB ICC", ImageFormat::Jpeg, &jpeg),
        ("WebP > 4 MiB ICC", ImageFormat::WebP, &webp),
        ("JXL > 4 MiB ICC", ImageFormat::JpegXl, &jxl),
    ];
    #[cfg(feature = "avif-read")]
    let avif = with_avif_icc(
        &read("tests/fixtures/avif-color/icc-nclx-1-13-6.avif"),
        &over_4_mib,
    );
    #[cfg(feature = "avif-read")]
    cases.push(("AVIF > 4 MiB ICC", ImageFormat::Avif, &avif));
    for policy in [STRICT, ASSUME] {
        assert_row(
            "oversized ICC (> 4 MiB)",
            &cases,
            policy,
            &[],
            &refused(
                ProcessingErrorKind::UnsupportedColor,
                RefusalReason::RenderedIccRequiresOptIn,
            ),
        );
    }
    assert_row(
        "oversized ICC (> 4 MiB)",
        &cases,
        RENDERED,
        &[],
        &refused_no_reason(ProcessingErrorKind::UnsupportedColor),
    );
}

/// An embedded ICC profile above the 16 MiB reader cap is refused before copy
/// with `UnsupportedColor` and no refusal reason under every policy in every
/// format that can represent it (WebP, JPEG XL, and AVIF; #518).
///
/// JPEG cannot represent > 16 MiB in APP2 (`255 * 65_519 = 16,707,345` B < 16 MiB;
/// format reason).
#[test]
fn oversized_icc_above_reader_cap_is_refused_alike_in_every_format() {
    let over_16_mib = synthetic_icc(16 * 1024 * 1024 + 1);
    let webp = with_webp_extended(
        &read("tests/fixtures/webp/reference-lossy.webp"),
        0x20,
        &[(*b"ICCP", &over_16_mib)],
        &[],
    );
    let jxl = with_jxl_icc(&read("tests/fixtures/orientation/jxl-1.jxl"), &over_16_mib);
    #[allow(unused_mut)]
    let mut capped_readers: Vec<(&str, ImageFormat, &[u8])> = vec![
        ("WebP > 16 MiB ICC", ImageFormat::WebP, &webp),
        ("JXL > 16 MiB ICC", ImageFormat::JpegXl, &jxl),
    ];
    #[cfg(feature = "avif-read")]
    let avif = with_avif_icc(
        &read("tests/fixtures/avif-color/icc-nclx-1-13-6.avif"),
        &over_16_mib,
    );
    #[cfg(feature = "avif-read")]
    capped_readers.push(("AVIF > 16 MiB ICC", ImageFormat::Avif, &avif));
    for policy in POLICIES {
        assert_row(
            "oversized ICC (> 16 MiB reader cap)",
            &capped_readers,
            policy,
            &[],
            &refused_no_reason(ProcessingErrorKind::UnsupportedColor),
        );
    }
}

/// Issue #517: an extended WebP carrying an `ICCP` or `EXIF` chunk with the
/// corresponding `VP8X` flag cleared must be refused as malformed rather than
/// silently ignoring the metadata while reporting it as discarded.
#[test]
fn webp_unflagged_iccp_or_exif_chunks_are_refused_as_malformed() {
    let base = read("tests/fixtures/webp/reference-lossy.webp");
    let fake_icc = synthetic_icc(256);
    let unflagged_icc = with_webp_extended(&base, 0x00, &[(*b"ICCP", &fake_icc)], &[]);
    // Minimal TIFF-LE header with orientation tag = 6 (90° CW).
    let minimal_exif: [u8; 26] = [
        b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0,
    ];
    let unflagged_exif = with_webp_extended(&base, 0x00, &[], &[(*b"EXIF", &minimal_exif)]);
    let cases: [(&str, ImageFormat, &[u8]); 2] = [
        ("WebP unflagged ICCP", ImageFormat::WebP, &unflagged_icc),
        ("WebP unflagged EXIF", ImageFormat::WebP, &unflagged_exif),
    ];
    for policy in POLICIES {
        assert_row(
            "WebP unflagged ICCP/EXIF (#517)",
            &cases,
            policy,
            &[],
            &refused_no_reason(ProcessingErrorKind::MalformedInput),
        );
    }

    // Trailing bytes past the declared RIFF container boundary resembling an
    // `ICCP` or `EXIF` chunk must NOT trigger a spurious `MalformedInput`
    // because libwebp bounds parsing to the declared RIFF size (#517).
    let mut trailing = base.clone();
    trailing.extend_from_slice(b"ICCP\x04\x00\x00\x00junkEXIF\x04\x00\x00\x00junk");
    assert_eq!(
        outcome(&trailing, ImageFormat::WebP, ASSUME, &[]),
        accepted(ColorSignal::AssumedSrgb, &[], false),
        "trailing bytes past RIFF size must not be mistaken for unflagged chunks"
    );
}

/// Issue #540 (ADR-0043 D1): CICP `[1, 1, 0, 1]` (BT.709 primaries & transfer)
/// is outside `is_typed_working_family` and must be refused identically under
/// every `NativeYuvPolicy` whether the crop/output plan would have been native
/// YUV eligible or not.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[test]
fn bt709_cicp_is_refused_regardless_of_native_yuv_eligibility() {
    use ferrisma::pipeline::{
        AvifOptions, ChromaSubsampling, Crop, NativeYuvPolicy, OutputFormat, OutputGeometry,
        OutputSettings, TransformOptions, transcode,
    };
    use ferrisma_avif_write::{
        Chroma as WriteChroma, ChromaSamplePosition, YuvConfig, YuvFrame, YuvRange,
    };

    let mut frame = YuvFrame::new(YuvConfig {
        width: 16,
        height: 16,
        has_alpha: false,
        quality: 100,
        alpha_quality: 100,
        speed: 10,
        threads: 1,
        chroma: WriteChroma::Yuv420,
        depth: 8,
        range: YuvRange::Full,
        chroma_sample_position: ChromaSamplePosition::Unknown,
        color_primaries: 1,
        transfer_characteristics: 1,
        matrix_coefficients: 1,
    })
    .unwrap();
    let y_row = [128_u8; 16];
    let uv_row = [128_u8; 8];
    for y in 0..16 {
        frame.write_y_row_bytes(y, &y_row).unwrap();
    }
    for cy in 0..8 {
        frame.write_u_row_bytes(cy, &uv_row).unwrap();
        frame.write_v_row_bytes(cy, &uv_row).unwrap();
    }
    let avif_bt709 = frame.finish().unwrap();

    for native_policy in [
        NativeYuvPolicy::Disabled,
        NativeYuvPolicy::GammaDomainStrict,
        NativeYuvPolicy::GammaDomainOrFallback,
    ] {
        for profile_policy in POLICIES {
            let expected_reason = if profile_policy == RENDERED {
                RefusalReason::RenderedIccMissing
            } else {
                RefusalReason::UnsupportedColorEncoding
            };
            // Eligible native YUV crop-passthrough plan (even 0,0,16,16 AVIF 4:2:0)
            // and ineligible plan (odd 1,1,14,14 crop) must refuse identically.
            for (label, crop, size) in [
                ("eligible", Crop::new(0, 0, 16, 16), (16, 16)),
                ("ineligible", Crop::new(1, 1, 14, 14), (14, 14)),
            ] {
                let opts = TransformOptions::new(OutputGeometry::Exact {
                    width: size.0,
                    height: size.1,
                })
                .with_crop(Some(crop))
                .with_profile_policy(profile_policy)
                .with_native_yuv_policy(native_policy)
                .with_output(OutputSettings::Avif(
                    AvifOptions::default()
                        .with_chroma(ChromaSubsampling::Yuv420)
                        .with_speed(10),
                ));
                let err = transcode(&avif_bt709, ImageFormat::Avif, &opts).unwrap_err();
                assert_eq!(
                    err.kind(),
                    ProcessingErrorKind::UnsupportedColor,
                    "{label} {native_policy:?} {profile_policy:?}: {err}"
                );
                assert_eq!(
                    err.refusal_reason(),
                    Some(expected_reason),
                    "{label} {native_policy:?} {profile_policy:?}: {err}"
                );
                // Sanity: general WebP output matches too.
                let webp_opts = opts
                    .with_native_yuv_policy(NativeYuvPolicy::Disabled)
                    .with_output(OutputSettings::default_for(OutputFormat::WebP));
                let webp_err = transcode(&avif_bt709, ImageFormat::Avif, &webp_opts).unwrap_err();
                assert_eq!(webp_err.kind(), err.kind());
                assert_eq!(webp_err.refusal_reason(), err.refusal_reason());
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Input pixel limits (`max_input_pixels`).

/// `max_input_pixels` accepts the exact pixel count and refuses one pixel below
/// with `InputLimitExceeded` and `refusal_reason() == None` under every policy
/// in every format, across `transcode_with`, `Engine::run`, and (for JPEG and
/// WebP, the formats `inspect` supports; `docs/supported-matrix.md`, "Limits
/// and memory") `inspect`. Zero limits are `InvalidOptions` with no reason.
#[test]
fn max_input_pixels_exceeded_is_refused_alike_in_every_format() {
    let jpeg = read("tests/fixtures/sample.jpg"); // 7 x 5 = 35 px
    let webp = read("tests/fixtures/webp/reference-lossy.webp"); // 128 x 128 = 16_384 px
    let jxl = read("tests/fixtures/orientation/jxl-1.jxl"); // 24 x 16 = 384 px
    #[allow(unused_mut)]
    let mut cases: Vec<(&str, ImageFormat, &[u8], u64)> = vec![
        ("sample.jpg", ImageFormat::Jpeg, &jpeg, 7 * 5),
        ("reference-lossy.webp", ImageFormat::WebP, &webp, 128 * 128),
        ("jxl-1.jxl", ImageFormat::JpegXl, &jxl, 24 * 16),
    ];
    #[cfg(feature = "avif-read")]
    let avif = read("tests/fixtures/orientation/avif-1.avif"); // 24 x 16 = 384 px
    #[cfg(feature = "avif-read")]
    cases.push(("avif-1.avif", ImageFormat::Avif, &avif, 24 * 16));

    let engine = Engine::new(Threads::ONE).unwrap();
    for &(name, format, bytes, pixels) in &cases {
        // Exact pixel count succeeds with empty `discarded`.
        let exact = TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(ASSUME)
        .with_max_input_pixels(pixels)
        .with_transform_threads(Threads::ONE);
        let (_, report) = rows_with(bytes, format, &exact)
            .unwrap_or_else(|err| panic!("{name} at exact pixel limit {pixels}: {err:?}"));
        assert!(report.discarded.is_empty(), "{name}");

        // One pixel below refuses with `(InputLimitExceeded, None)` under every
        // policy (before color policy checks).
        for policy in POLICIES {
            let over = exact
                .clone()
                .with_profile_policy(policy)
                .with_max_input_pixels(pixels - 1);
            assert_eq!(
                rows_with(bytes, format, &over).unwrap_err(),
                (ProcessingErrorKind::InputLimitExceeded, None),
                "{name} ({format:?}) over max_input_pixels under {policy:?}"
            );
        }

        // Zero limit is `InvalidOptions` with no reason.
        let zero = exact.clone().with_max_input_pixels(0);
        assert_eq!(
            rows_with(bytes, format, &zero).unwrap_err(),
            (ProcessingErrorKind::InvalidOptions, None),
            "{name} ({format:?}) zero max_input_pixels"
        );

        // `Engine::run` (recipe path) agrees on `(InputLimitExceeded, None)`.
        let recipe = Recipe::new()
            .variant(RecipeCrop::full())
            .widths([4])
            .formats([OutputFormat::WebP])
            .with_profile_policy(ASSUME)
            .with_limits(RecipeLimits::default().with_max_input_pixels(pixels - 1));
        let recipe_err = engine
            .run(Source::bytes(bytes, format), &recipe)
            .unwrap_err();
        assert_eq!(
            (recipe_err.kind(), recipe_err.refusal_reason()),
            (ProcessingErrorKind::InputLimitExceeded, None),
            "Engine::run {name} ({format:?}) over max_input_pixels"
        );

        // `inspect` supports JPEG and WebP only (`docs/supported-matrix.md`).
        if matches!(format, ImageFormat::Jpeg | ImageFormat::WebP) {
            let inspect_err = inspect(
                bytes,
                format,
                &InspectionLimits::default().with_max_input_pixels(pixels - 1),
            )
            .unwrap_err();
            assert_eq!(
                (inspect_err.kind(), inspect_err.refusal_reason()),
                (ProcessingErrorKind::InputLimitExceeded, None),
                "inspect {name} ({format:?}) over max_input_pixels"
            );
        }
    }
    assert_coded_pixel_limit_bypasses();
}

/// Format-specific coded/hidden-frame limit bypasses that surface as
/// `(InputLimitExceeded, None)` (`docs/supported-matrix.md`, "Limits and
/// memory"): JXL oversized internal regular/reference frames and AVIF
/// oversized alpha `ispe` / AV1 sequence headers.
fn assert_coded_pixel_limit_bypasses() {
    let jxl_regular = read("tests/fixtures/hostile/jxl-oversized-regular-frame.jxl");
    let jxl_reference = read("tests/fixtures/hostile/jxl-oversized-reference-frame.jxl");
    #[allow(unused_mut)]
    let mut bypasses: Vec<(&str, ImageFormat, &[u8], u64)> = vec![
        (
            "jxl-oversized-regular-frame.jxl",
            ImageFormat::JpegXl,
            &jxl_regular,
            100_000_000,
        ),
        (
            "jxl-oversized-reference-frame.jxl",
            ImageFormat::JpegXl,
            &jxl_reference,
            100_000_000,
        ),
    ];
    #[cfg(feature = "avif-read")]
    let avif_alpha_ispe = read("tests/fixtures/hostile/avif-oversized-alpha-ispe.avif");
    #[cfg(feature = "avif-read")]
    let avif_alpha_seq = read("tests/fixtures/hostile/avif-oversized-alpha-seqhdr.avif");
    #[cfg(feature = "avif-read")]
    {
        bypasses.push((
            "avif-oversized-alpha-ispe.avif",
            ImageFormat::Avif,
            &avif_alpha_ispe,
            4_000_000,
        ));
        bypasses.push((
            "avif-oversized-alpha-seqhdr.avif",
            ImageFormat::Avif,
            &avif_alpha_seq,
            4_000_000,
        ));
    }
    for (name, format, bytes, limit) in bypasses {
        let options = TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(ASSUME)
        .with_max_input_pixels(limit)
        .with_transform_threads(Threads::ONE);
        assert_eq!(
            rows_with(bytes, format, &options).unwrap_err(),
            (ProcessingErrorKind::InputLimitExceeded, None),
            "coded limit bypass: {name} ({format:?})"
        );
    }
}

// ---------------------------------------------------------------------------
// Resource failures: budget, allocation, and thread-spawn (#491).

/// Resource exhaustion reports `ProcessingErrorKind::ResourceExhausted` with
/// `refusal_reason() == None` across every format (`docs/supported-matrix.md`,
/// Format parity "Resource exhaustion"):
/// - Managed-memory budget exhaustion (`max_managed_bytes`) is verified through
///   `transcode_with` in JPEG, WebP, JPEG XL, and AVIF.
/// - Codec-internal allocation exhaustion via input bytes is verified in JPEG
///   XL (`jxl-skinny-allocator-cap.jxl`, hitting the decoder's capped memory
///   manager); JPEG, WebP, and AVIF cannot induce an OS `ENOMEM` or
///   `pthread_create` failure from input bytes alone (format/runtime reason;
///   cross-format adapter error mappings and engine scoped-worker thread-spawn
///   injection are verified in `codecs::tests::resource_failure_parity_across_adapters`).
#[test]
fn resource_exhaustion_is_reported_alike_in_every_format() {
    let jpeg = read("tests/fixtures/sample.jpg");
    let webp = read("tests/fixtures/webp/reference-lossy.webp");
    let jxl = read("tests/fixtures/sample.jxl");
    #[allow(unused_mut)]
    let mut cases: Vec<(&str, ImageFormat, &[u8])> = vec![
        ("sample.jpg", ImageFormat::Jpeg, &jpeg),
        ("reference-lossy.webp", ImageFormat::WebP, &webp),
        ("sample.jxl", ImageFormat::JpegXl, &jxl),
    ];
    #[cfg(feature = "avif-read")]
    let avif = read("tests/fixtures/orientation/avif-1.avif");
    #[cfg(feature = "avif-read")]
    cases.push(("avif-1.avif", ImageFormat::Avif, &avif));

    let tight_budget = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 4,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_profile_policy(ASSUME)
    .with_max_managed_bytes(1)
    .with_transform_threads(Threads::ONE);
    for (name, format, bytes) in cases {
        assert_eq!(
            rows_with(bytes, format, &tight_budget).unwrap_err(),
            (ProcessingErrorKind::ResourceExhausted, None),
            "managed budget exhaustion: {name} ({format:?})"
        );
    }

    // Codec-internal allocation failure triggered through public `transcode_with`
    // in JPEG XL (`jxl-skinny-allocator-cap.jxl`).
    let jxl_alloc_cap = read("tests/fixtures/hostile/jxl-skinny-allocator-cap.jxl");
    for policy in POLICIES {
        assert_row(
            "codec allocation cap",
            &[(
                "jxl-skinny-allocator-cap.jxl",
                ImageFormat::JpegXl,
                &jxl_alloc_cap,
            )],
            policy,
            &[],
            &refused_no_reason(ProcessingErrorKind::ResourceExhausted),
        );
    }
}

// ---------------------------------------------------------------------------
// Truncated input.

/// Empty input, truncated headers, mid-file truncations, and near-tail
/// truncations fail closed with `ProcessingErrorKind::MalformedInput` and
/// `refusal_reason() == None` in every format (`docs/supported-matrix.md`,
/// Format parity "Truncated input").
#[test]
fn truncated_input_is_malformed_in_every_format() {
    let jpeg = read("tests/fixtures/sample.jpg");
    let webp_lossy = read("tests/fixtures/webp/reference-lossy.webp");
    let webp_lossless = read("tests/fixtures/decoder-work/paris-o5-lossless.webp");
    let jxl_lossy = read("tests/fixtures/sample.jxl");
    let jxl_lossless = read("tests/fixtures/orientation/jxl-1.jxl");
    #[allow(unused_mut)]
    let mut files: Vec<(&str, ImageFormat, &[u8])> = vec![
        ("sample.jpg", ImageFormat::Jpeg, &jpeg),
        ("reference-lossy.webp", ImageFormat::WebP, &webp_lossy),
        ("paris-o5-lossless.webp", ImageFormat::WebP, &webp_lossless),
        ("sample.jxl (lossy)", ImageFormat::JpegXl, &jxl_lossy),
        ("jxl-1.jxl (lossless)", ImageFormat::JpegXl, &jxl_lossless),
    ];
    #[cfg(feature = "avif-read")]
    let avif = read(&format!("{AVIF_DATA}colors_sdr_srgb.avif"));
    #[cfg(feature = "avif-read")]
    files.push(("colors_sdr_srgb.avif", ImageFormat::Avif, &avif));

    let expected = refused_no_reason(ProcessingErrorKind::MalformedInput);
    // Empty input and truncated headers fail at open before color policy checks.
    for policy in POLICIES {
        let empty: Vec<(&str, ImageFormat, &[u8])> = files
            .iter()
            .map(|&(name, format, _)| (name, format, &[][..]))
            .collect();
        assert_row("empty input", &empty, policy, &[], &expected);

        let short_headers: Vec<(&str, ImageFormat, &[u8])> = files
            .iter()
            .map(|&(name, format, bytes)| (name, format, &bytes[..bytes.len().min(8)]))
            .collect();
        assert_row("truncated header", &short_headers, policy, &[], &expected);
    }

    // Mid-file and near-tail truncations fail during decode under an accepting
    // color policy (headers may still be intact, so `Strict` on untagged
    // JPEG/WebP would stop at `ColorSignalMissing` before decoding pixels).
    let half_files: Vec<(&str, ImageFormat, &[u8])> = files
        .iter()
        .map(|&(name, format, bytes)| (name, format, &bytes[..bytes.len() / 2]))
        .collect();
    assert_row(
        "half-truncated payload",
        &half_files,
        ASSUME,
        &[],
        &expected,
    );

    let missing_tail: Vec<(&str, ImageFormat, &[u8])> = files
        .iter()
        .map(|&(name, format, bytes)| (name, format, &bytes[..bytes.len() - 2]))
        .collect();
    assert_row(
        "truncated tail (-2 bytes)",
        &missing_tail,
        ASSUME,
        &[],
        &expected,
    );
}
