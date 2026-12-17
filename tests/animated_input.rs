//! Animated input policy (#68, ADR-0019): every supported input format that
//! can carry an animation rejects it through the facade as unsupported input.
//! There is no first-frame fallback; a still image of the same format is
//! accepted. JPEG has no animation; its MPF secondary images are not read.
#![cfg(any(feature = "webp-read", feature = "jpeg-xl-read", feature = "avif-read"))]

mod support;

use ferrisma::pipeline::{
    ImageFormat, InputProfilePolicy, OutputFormat, OutputGeometry, OutputSettings,
    ProcessingErrorKind, RefusalReason, TransformOptions, transcode_with,
};
use support::backends::Discard;

/// Rejects with the public kind, and asserts that the reason is animation
/// rather than an unrelated unsupported layout: the kind alone
/// (`UnsupportedInput`) is shared with those (issue #212).
fn kind(bytes: &[u8], format: ImageFormat, options: TransformOptions) -> ProcessingErrorKind {
    let options = options
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_geometry(OutputGeometry::Exact {
            width: 4,
            height: 4,
        });
    let error = transcode_with(bytes, format, &options, &Discard)
        .expect_err("animated input must be rejected");
    assert_eq!(
        error.refusal_reason(),
        Some(RefusalReason::Animation),
        "{format:?}: {error}"
    );
    error.kind()
}

fn srgb() -> TransformOptions {
    TransformOptions::new(OutputGeometry::Exact {
        width: 1,
        height: 1,
    })
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
}

/// A two-frame lossless animation written by `img2webp` 1.6.0
/// (`tests/fixtures/decoder-work/README.md`).
#[cfg(feature = "webp-read")]
#[test]
fn animated_webp_is_rejected() {
    let animated = include_bytes!("fixtures/decoder-work/animated.webp");
    assert_eq!(
        kind(animated, ImageFormat::WebP, srgb()),
        ProcessingErrorKind::UnsupportedInput
    );
}

#[cfg(feature = "jpeg-xl-read")]
#[test]
fn animated_jpeg_xl_is_rejected() {
    let animated = include_bytes!(
        "../codecs/libjxl-rs/tests/data/decoder-geometry/sequence-reference-overwrite-animation-1.jxl"
    );
    assert_eq!(
        kind(animated, ImageFormat::JpegXl, srgb()),
        ProcessingErrorKind::UnsupportedInput
    );
}

/// An `avis` image sequence from the libavif test data.
#[cfg(feature = "avif-read")]
#[test]
fn animated_avif_is_rejected() {
    let animated = include_bytes!(
        "../codecs/libavif-rs/upstream/libavif/tests/data/colors-animated-8bpc.avif"
    );
    assert_eq!(
        kind(animated, ImageFormat::Avif, srgb()),
        ProcessingErrorKind::UnsupportedInput
    );
}
