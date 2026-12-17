//! `ProcessingReport::decoder_backend` and `encoder_backend` (issue #217,
//! ADR-0017 amendment of 2026-11-14): every reader and writer the compiled
//! features can select names itself in the report.
#![cfg(any(
    feature = "jpeg-read",
    feature = "webp-read",
    feature = "jpeg-xl-read",
    feature = "avif-read"
))]
// Each test needs its own feature combination; with some features alone the
// shared helpers are compiled but unused.
#![allow(dead_code, unused_imports)]

mod support;

use ferrisma::pipeline::{AvifDecoder, ProcessingErrorKind, Threads};
use ferrisma::pipeline::{AvifOptions, OutputGeometry, OutputSettings};
use ferrisma::pipeline::{
    ImageFormat, InputProfilePolicy, Output, OutputFormat, TransformOptions, transcode,
    transcode_with,
};
use support::backends::Discard;

fn read(bytes: &[u8], format: ImageFormat, options: TransformOptions) -> Output {
    transcode_with(
        bytes,
        format,
        &options
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_geometry(OutputGeometry::Exact {
                width: 4,
                height: 4,
            })
            .with_transform_threads(Threads::ONE),
        &Discard,
    )
    .unwrap()
}

fn srgb() -> TransformOptions {
    TransformOptions::new(OutputGeometry::Exact {
        width: 1,
        height: 1,
    })
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
}

/// The JPEG XL reader describes its output with an ICC profile.
fn rendered_icc() -> TransformOptions {
    TransformOptions::new(OutputGeometry::Exact {
        width: 1,
        height: 1,
    })
    .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
}

#[cfg(feature = "jpeg-read")]
#[test]
fn jpeg_reader_is_reported() {
    let jpeg = include_bytes!("fixtures/decoder-work/paris-420.jpg");
    let report = read(jpeg, ImageFormat::Jpeg, srgb()).report;
    assert_eq!(report.decoder_backend, "libjpeg-turbo");
    assert_eq!(report.encoder_backend, "test-discard");
}

#[cfg(feature = "webp-read")]
#[test]
fn webp_reader_is_reported() {
    let webp = include_bytes!("fixtures/decoder-work/paris-o5-lossless.webp");
    let report = read(webp, ImageFormat::WebP, srgb()).report;
    assert_eq!(report.decoder_backend, "libwebp");
}

/// One JPEG XL reader since 2026-11-15 (ADR-0032), named in the report.
/// (Before, the default reader followed the compiled features, issue #217.)
#[cfg(all(feature = "jpeg-xl-read", feature = "icc"))]
#[test]
fn jpeg_xl_reader_is_reported() {
    let jxl = include_bytes!("fixtures/orientation/jxl-1.jxl");
    let report = read(jxl, ImageFormat::JpegXl, rendered_icc()).report;
    assert_eq!(report.decoder_backend, "libjxl");
}

/// The AVIF reader names its AV1 decoder: dav1d by default since
/// 2026-11-22 (owner decision; `libavif/aom` for every AVIF read before),
/// libaom when selected as the reference.
#[cfg(feature = "avif-read")]
#[test]
fn avif_reader_is_reported() {
    let avif = include_bytes!("fixtures/orientation/avif-6.avif");
    let report = read(avif, ImageFormat::Avif, srgb()).report;
    assert_eq!(report.decoder_backend, "libavif/dav1d");
    let report = read(
        avif,
        ImageFormat::Avif,
        srgb().with_avif_decoder(AvifDecoder::Libaom),
    )
    .report;
    assert_eq!(report.decoder_backend, "libavif/aom");
    let report = read(
        avif,
        ImageFormat::Avif,
        srgb().with_avif_decoder(AvifDecoder::Dav1d),
    )
    .report;
    assert_eq!(report.decoder_backend, "libavif/dav1d");
}

/// An AV1 decoder choice other than the default has no effect on a JPEG
/// and is refused before decoding (ADR-0042, options without effect).
#[cfg(feature = "jpeg-read")]
#[test]
fn avif_decoder_choice_for_other_input_is_refused() {
    let jpeg = include_bytes!("fixtures/decoder-work/paris-420.jpg");
    let options = srgb()
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_avif_decoder(AvifDecoder::Libaom);
    let error = transcode_with(jpeg, ImageFormat::Jpeg, &options, &Discard).unwrap_err();
    assert_eq!(error.kind(), ProcessingErrorKind::InvalidOptions);
    // The default is no choice of its own and is accepted.
    let options = options.with_avif_decoder(AvifDecoder::Dav1d);
    transcode_with(jpeg, ImageFormat::Jpeg, &options, &Discard).unwrap();
}

/// One small JPEG through a built-in writer; `speed` applies to AVIF only.
#[cfg(feature = "jpeg-read")]
fn write(output_format: OutputFormat, speed: u8) -> Output {
    let jpeg = include_bytes!("fixtures/decoder-work/paris-420.jpg");
    transcode(
        jpeg,
        ImageFormat::Jpeg,
        &srgb()
            .with_output(match output_format {
                OutputFormat::Avif => {
                    OutputSettings::Avif(AvifOptions::default().with_speed(speed))
                }
                other => OutputSettings::default_for(other),
            })
            .with_geometry(OutputGeometry::Exact {
                width: 16,
                height: 12,
            })
            .with_transform_threads(Threads::ONE),
    )
    .unwrap()
}

#[cfg(all(feature = "jpeg-read", feature = "webp-write"))]
#[test]
fn webp_writer_is_reported() {
    let output = write(OutputFormat::WebP, 6);
    assert_eq!(output.report.decoder_backend, "libjpeg-turbo");
    assert_eq!(output.report.encoder_backend, "libwebp");
}

#[cfg(all(feature = "jpeg-read", feature = "jpeg-xl-write"))]
#[test]
fn jpeg_xl_writer_is_reported() {
    let output = write(OutputFormat::JpegXl, 6);
    assert_eq!(output.report.encoder_backend, "libjxl");
}

#[cfg(all(feature = "jpeg-read", feature = "avif-write"))]
#[test]
fn avif_writer_is_reported() {
    let output = write(OutputFormat::Avif, 10);
    assert_eq!(output.report.encoder_backend, "libavif/aom");
}
