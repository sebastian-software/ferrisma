//! Evidence for `docs/supported-matrix.md` (issue #67): every case below is
//! one claim of the matrix, checked through the public processing API
//! (`transcode` with exact and resize geometry, `inspect`) with a real file from the
//! repository. A supported case decodes and encodes completely; a rejected
//! case asserts the public kind, the message's reason *and* the typed
//! `refusal_reason()` (issue #212; `None` for malformed data, limits and
//! invalid options), because one kind (for example `UnsupportedInput`) is
//! shared by unrelated causes.
//! Header inspection alone is never taken as proof here.
//!
//! Run it with every adapter (`cargo test -p ferrisma --features cli --test
//! supported_matrix`). Without the AVIF features, the JPEG, WebP, and JPEG XL
//! cases still run (for example on x86-64 macOS under Rosetta 2) with
//! `--no-default-features --features portable` (or
//! `--no-default-features --features jpeg-read,webp-read,webp-write,jpeg-xl-read,jpeg-xl-write,icc`).
//! PNG coverage lives in `tests/png_codec.rs`.
#![cfg(all(
    feature = "jpeg-read",
    feature = "webp-read",
    feature = "webp-write",
    feature = "jpeg-xl-read",
    feature = "jpeg-xl-write",
    feature = "icc"
))]

use ferrisma::pipeline::AvifOptions;
use ferrisma::pipeline::Threads;
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use ferrisma::pipeline::{BitDepth, ChromaSubsampling};
use ferrisma::pipeline::{
    Crop, ImageFormat, InputProfilePolicy, InspectionLimits, JpegXlOptions, Output, OutputFormat,
    ProcessingError, ProcessingErrorKind, RefusalReason, SourceAccess, TransformOptions,
    WebpOptions, inspect, transcode,
};
use ferrisma::pipeline::{
    JpegXlLossless, JpegXlLossy, OutputGeometry, OutputSettings, WebpLossless, WebpLossy,
};

// ---------------------------------------------------------------------------
// Fixtures (provenance in each directory's README).

const SAMPLE_JPEG: &[u8] = include_bytes!("fixtures/sample.jpg");
const CMYK_JPEG: &[u8] = include_bytes!("fixtures/cmyk.jpg");
const ICC_JPEG: &[u8] =
    include_bytes!("../codecs/libavif-rs/upstream/libavif/tests/data/paris_exif_xmp_icc.jpg");
const LOSSY_WEBP: &[u8] = include_bytes!("fixtures/webp/reference-lossy.webp");
const ORIENTED_LOSSY_WEBP: &[u8] = include_bytes!("fixtures/decoder-work/paris-o5-lossy.webp");
const ORIENTED_LOSSLESS_WEBP: &[u8] =
    include_bytes!("fixtures/decoder-work/paris-o5-lossless.webp");
const ANIMATED_WEBP: &[u8] = include_bytes!("fixtures/decoder-work/animated.webp");
const SAMPLE_JXL: &[u8] = include_bytes!("fixtures/sample.jxl");
const JXL_DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/codecs/libjxl-rs/tests/data/");
#[cfg(feature = "avif-read")]
const AVIF_DATA: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/codecs/libavif-rs/upstream/libavif/tests/data/"
);
#[cfg(feature = "avif-read")]
const AVIF_ANDROID: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/"
);
const ORIENTATION: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/orientation/");

fn read(path: &str) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

#[cfg(feature = "avif-read")]
fn avif(name: &str) -> Vec<u8> {
    read(&format!("{AVIF_DATA}{name}"))
}

fn jxl(name: &str) -> Vec<u8> {
    read(&format!("{JXL_DATA}{name}"))
}

// ---------------------------------------------------------------------------
// The engine's reasons, as `ProcessingError`'s message prints them.

const ANIMATION: &str = "animated input is not supported; only still images are decoded";
const LAYOUT: &str = "decoder pixel or color layout is not supported";
#[cfg(feature = "avif-read")]
const TRANSFORM: &str = "orientation, mirroring or clean-aperture transforms are not supported yet";
#[cfg(feature = "avif-read")]
const ESSENTIAL: &str = "an essential container property is not supported: 'xyzw'";
const COLOR: &str =
    "unsupported or ambiguous rendered color profile; a color-management transform is required";
const MALFORMED: &str = "decoder rejected input or could not render it";
const LINEAR_SRGB: &str = "linear-sRGB resize requires unambiguous full-range RGB sRGB CICP; ICC/unknown/HDR need a managed transform";
const INPUT_BYTES: &str = "compressed image exceeds max_input_bytes";
const ZERO_LIMIT: &str = "input byte/pixel limits must be nonzero";
const OUTPUT_BYTES: &str = "encoded output exceeds max_output_bytes";
const ENCODER_OPTIONS: &str = "encoder settings or output dimensions are invalid";

// ---------------------------------------------------------------------------
// Helpers.

fn options(output_format: OutputFormat, policy: InputProfilePolicy) -> TransformOptions {
    TransformOptions::new(OutputGeometry::Exact {
        width: 6,
        height: 4,
    })
    .with_output(OutputSettings::default_for(output_format))
    .with_profile_policy(policy)
    .with_transform_threads(Threads::ONE)
}

const ASSUME: InputProfilePolicy = InputProfilePolicy::AssumeSrgbIfMissing;
const RENDERED: InputProfilePolicy = InputProfilePolicy::UseRenderedIcc;
const STRICT: InputProfilePolicy = InputProfilePolicy::Strict;

fn to_webp(bytes: &[u8], format: ImageFormat, policy: InputProfilePolicy) -> Output {
    transcode(bytes, format, &options(OutputFormat::WebP, policy))
        .unwrap_or_else(|error| panic!("{format:?} under {policy:?}: {error}"))
}

/// A rejection that is not a refusal class of `RefusalReason` (malformed
/// data, limits, invalid options): its kind and message, and no reason.
#[track_caller]
fn rejected(
    result: Result<Output, ProcessingError>,
    kind: ProcessingErrorKind,
    reason: &str,
) -> ProcessingError {
    refused(result, kind, reason, None)
}

/// A rejection with its kind, its message prefix and its typed
/// `refusal_reason()` (issue #212); the message stays asserted because the
/// matrix documents it.
#[track_caller]
fn refused(
    result: Result<Output, ProcessingError>,
    kind: ProcessingErrorKind,
    reason: &str,
    refusal: Option<RefusalReason>,
) -> ProcessingError {
    let error = result.expect_err("the configuration must be rejected");
    assert_eq!(error.kind(), kind, "{error}");
    assert!(
        error.to_string().starts_with(reason),
        "expected reason {reason:?}, got {error:?}"
    );
    assert_eq!(error.refusal_reason(), refusal, "{error}");
    error
}

/// The upright display size the pipeline works on: the full display
/// rectangle is a valid crop, one more column or row is not.
#[track_caller]
fn assert_display_size(
    bytes: &[u8],
    format: ImageFormat,
    policy: InputProfilePolicy,
    size: (u32, u32),
) {
    let crop = |width, height| {
        options(OutputFormat::WebP, policy).with_crop(Some(Crop::new(0, 0, width, height)))
    };
    transcode(bytes, format, &crop(size.0, size.1)).unwrap();
    for (width, height) in [(size.0 + 1, size.1), (size.0, size.1 + 1)] {
        rejected(
            transcode(bytes, format, &crop(width, height)),
            ProcessingErrorKind::InvalidOptions,
            "requested region is outside image bounds",
        );
    }
}

/// WebP output metadata through the public header inspection (the output
/// itself is decoded by the cases that use this).
fn webp_has_alpha(output: &Output) -> bool {
    inspect(
        &output.bytes,
        ImageFormat::WebP,
        &InspectionLimits::default(),
    )
    .unwrap()
    .has_alpha
}

/// RIFF chunk tags of a WebP file, in order.
fn webp_chunks(bytes: &[u8]) -> Vec<[u8; 4]> {
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WEBP");
    let mut chunks = Vec::new();
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let tag: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        chunks.push(tag);
        at += 8 + size.next_multiple_of(2);
    }
    assert_eq!(at, bytes.len(), "trailing bytes after the last chunk");
    chunks
}

#[cfg(any(feature = "avif-read", feature = "avif-write"))]
fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    bytes
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
/// The AV1 configuration of the (first) `av1C` property: bit depth and
/// chroma subsampling (x, y), and the monochrome flag.
fn av1_config(bytes: &[u8]) -> (u8, (bool, bool), bool) {
    let at = find(bytes, b"av1C").expect("av1C") + 4;
    let flags = bytes[at + 2];
    let high = flags & 0x40 != 0;
    let twelve = flags & 0x20 != 0;
    let depth = match (high, twelve) {
        (false, _) => 8,
        (true, false) => 10,
        (true, true) => 12,
    };
    (
        depth,
        (flags & 0x08 != 0, flags & 0x04 != 0),
        flags & 0x10 != 0,
    )
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
/// The container's `colr nclx` code points and full-range flag, if any.
fn nclx(bytes: &[u8]) -> Option<(u16, u16, u16, bool)> {
    let at = find(bytes, b"colrnclx")? + 8;
    let u16_at = |i: usize| u16::from_be_bytes([bytes[at + i], bytes[at + i + 1]]);
    Some((u16_at(0), u16_at(2), u16_at(4), bytes[at + 6] & 0x80 != 0))
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
const AVIF_ALPHA_URN: &[u8] = b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha";

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
/// Read an encoded AVIF back through the engine's own AVIF reader under the
/// strict policy: only signalled sRGB passes it.
fn read_back_avif_strict(output: &Output) -> Output {
    transcode(
        &output.bytes,
        ImageFormat::Avif,
        &options(OutputFormat::WebP, STRICT),
    )
    .expect("the AVIF output reads back as signalled sRGB")
}

// ===========================================================================
// Inputs: JPEG.

#[test]
fn jpeg_rgb_is_accepted_when_srgb_is_assumed() {
    let output = to_webp(SAMPLE_JPEG, ImageFormat::Jpeg, ASSUME);
    assert_eq!((output.width, output.height), (6, 4));
    assert_eq!(output.report.input_access, SourceAccess::CodecRegionRequest);
}

#[test]
fn jpeg_untagged_is_rejected_under_the_strict_policy() {
    refused(
        transcode(
            SAMPLE_JPEG,
            ImageFormat::Jpeg,
            &options(OutputFormat::WebP, STRICT),
        ),
        ProcessingErrorKind::UnsupportedColor,
        COLOR,
        Some(RefusalReason::ColorSignalMissing),
    );
}

#[test]
fn jpeg_cmyk_is_rejected_as_a_layout() {
    refused(
        transcode(
            CMYK_JPEG,
            ImageFormat::Jpeg,
            &options(OutputFormat::WebP, ASSUME),
        ),
        ProcessingErrorKind::UnsupportedInput,
        LAYOUT,
        Some(RefusalReason::UnsupportedLayout),
    );
}

#[test]
fn jpeg_grayscale_is_expanded_to_rgb() {
    // The adapter requests RGB output, so an untagged grayscale JPEG
    // behaves like untagged RGB.
    let gray = jxl("ycbcr-jpeg-gray.jpg");
    to_webp(&gray, ImageFormat::Jpeg, ASSUME);
    refused(
        transcode(
            &gray,
            ImageFormat::Jpeg,
            &options(OutputFormat::WebP, STRICT),
        ),
        ProcessingErrorKind::UnsupportedColor,
        COLOR,
        Some(RefusalReason::ColorSignalMissing),
    );
}

#[test]
fn jpeg_truncated_is_malformed() {
    rejected(
        transcode(
            &SAMPLE_JPEG[..SAMPLE_JPEG.len() / 2],
            ImageFormat::Jpeg,
            &options(OutputFormat::WebP, ASSUME),
        ),
        ProcessingErrorKind::MalformedInput,
        MALFORMED,
    );
}

#[test]
fn jpeg_embedded_icc_needs_the_rendered_icc_policy() {
    for policy in [STRICT, ASSUME] {
        refused(
            transcode(
                ICC_JPEG,
                ImageFormat::Jpeg,
                &options(OutputFormat::WebP, policy),
            ),
            ProcessingErrorKind::UnsupportedColor,
            COLOR,
            Some(RefusalReason::RenderedIccRequiresOptIn),
        );
    }
    to_webp(ICC_JPEG, ImageFormat::Jpeg, RENDERED);
}

#[test]
fn jpeg_exif_orientations_are_applied_before_crop() {
    for n in 1..=8 {
        let bytes = read(&format!("{ORIENTATION}jpeg-{n}.jpg"));
        let size = if n >= 5 { (16, 24) } else { (24, 16) };
        assert_display_size(&bytes, ImageFormat::Jpeg, ASSUME, size);
    }
}

/// A transparent source for the cases that need no AVIF reader: a libjxl
/// test image with straight alpha, read through the rendered ICC.
fn transparent_jxl_webp() -> Output {
    to_webp(
        &jxl("effects_rgb_alpha8.jxl"),
        ImageFormat::JpegXl,
        RENDERED,
    )
}

// ===========================================================================
// Inputs: still WebP.

#[test]
fn webp_lossy_still_is_accepted() {
    to_webp(LOSSY_WEBP, ImageFormat::WebP, ASSUME);
}

#[test]
fn webp_exif_orientation_is_applied_lossy_and_lossless() {
    for bytes in [ORIENTED_LOSSY_WEBP, ORIENTED_LOSSLESS_WEBP] {
        assert_display_size(bytes, ImageFormat::WebP, ASSUME, (72, 96));
    }
}

#[test]
fn webp_animation_is_rejected_without_a_first_frame_fallback() {
    refused(
        transcode(
            ANIMATED_WEBP,
            ImageFormat::WebP,
            &options(OutputFormat::WebP, ASSUME),
        ),
        ProcessingErrorKind::UnsupportedInput,
        ANIMATION,
        Some(RefusalReason::Animation),
    );
}

#[test]
fn webp_straight_alpha_input_keeps_alpha() {
    // A transparent WebP written by the engine from a JPEG XL test image.
    let transparent = transparent_jxl_webp();
    assert!(webp_has_alpha(&transparent));
    let again = to_webp(&transparent.bytes, ImageFormat::WebP, RENDERED);
    assert!(webp_has_alpha(&again));
}

#[test]
fn webp_canvas_above_the_pixel_limit_is_rejected_from_the_header() {
    let options = options(OutputFormat::WebP, ASSUME).with_max_input_pixels(96 * 72 - 1);
    rejected(
        transcode(ORIENTED_LOSSY_WEBP, ImageFormat::WebP, &options),
        ProcessingErrorKind::InputLimitExceeded,
        "input has 6912 pixels, exceeding the configured 6911 pixel limit",
    );
}

// ===========================================================================
// Inputs: JPEG XL, through the only reader (libjxl-rs; until 2026-11-15
// these cases also ran on jxl-oxide).

fn jxl_options(policy: InputProfilePolicy) -> TransformOptions {
    options(OutputFormat::WebP, policy)
}

/// Intended change by owner decision of 2026-11-15 (#222): the enum sRGB
/// of `sample.jxl` is a typed signal that every policy reads; only a real
/// embedded profile needs the rendered-ICC policy. (Until then this case
/// was `jpeg_xl_rgb_needs_the_rendered_icc_policy` and refused
/// `sample.jxl` under `Strict` and `AssumeSrgbIfMissing`.)
#[test]
fn jpeg_xl_enum_rgb_is_typed_and_embedded_icc_needs_the_rendered_icc_policy() {
    for policy in [STRICT, ASSUME, RENDERED] {
        let output = transcode(SAMPLE_JXL, ImageFormat::JpegXl, &jxl_options(policy)).unwrap();
        assert_eq!(output.report.input_access, SourceAccess::FullFrameFallback);
    }
    let icc = read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/parity/rgb-p3-icc.jxl"
    ));
    transcode(&icc, ImageFormat::JpegXl, &jxl_options(RENDERED)).unwrap();
    for policy in [STRICT, ASSUME] {
        refused(
            transcode(&icc, ImageFormat::JpegXl, &jxl_options(policy)),
            ProcessingErrorKind::UnsupportedColor,
            COLOR,
            Some(RefusalReason::RenderedIccRequiresOptIn),
        );
    }
}

#[test]
fn jpeg_xl_straight_alpha_is_kept_through_rendered_icc() {
    let output = transcode(
        &jxl("effects_rgb_alpha8.jxl"),
        ImageFormat::JpegXl,
        &jxl_options(RENDERED),
    )
    .unwrap();
    assert!(webp_has_alpha(&output));
}

/// Intended change by owner decision of 2026-11-15 (ADR-0043): gray and
/// gray+alpha JPEG XL are accepted and expanded to RGB(A) like grayscale
/// JPEG; their enum gray sRGB is a typed signal, so every policy reads
/// them. (Until then this case was
/// `jpeg_xl_grayscale_is_rejected_under_every_policy`: `UnsupportedColor`
/// `RenderedIccRequiresOptIn` under `Strict`/`AssumeSrgbIfMissing`,
/// `UnsupportedInput` `UnsupportedLayout` under `UseRenderedIcc`.)
#[test]
fn jpeg_xl_grayscale_is_expanded_to_rgb_under_every_policy() {
    for (name, alpha) in [
        ("ycbcr-jpeg-gray.jxl", false),
        ("modular-gray-alpha12.jxl", true),
    ] {
        for policy in [STRICT, ASSUME, RENDERED] {
            let output = to_webp(&jxl(name), ImageFormat::JpegXl, policy);
            assert_eq!(webp_has_alpha(&output), alpha, "{name} {policy:?}");
        }
    }
}

#[test]
fn jpeg_xl_float_alpha_spot_and_extra_channels_are_rejected() {
    for name in [
        "modular-rgb-alpha-float24e7.jxl",
        "extra-channel-spot-signed-extreme-binary-name.jxl",
        "extra-channel-multiple-alpha-spots-float.jxl",
    ] {
        refused(
            transcode(&jxl(name), ImageFormat::JpegXl, &jxl_options(RENDERED)),
            ProcessingErrorKind::UnsupportedInput,
            LAYOUT,
            Some(RefusalReason::UnsupportedLayout),
        );
    }
}

/// CMYK JPEG XL (the Black extra channel): the libjxl conformance corpus's
/// `cmyk_layers` (CC0, `tests/fixtures/jxl-cmyk/README.md`). The decoder
/// port reproduces the corpus reference for it; the engine refuses it before
/// any pixel allocation, under every policy, like CMYK JPEG.
#[test]
fn jpeg_xl_cmyk_is_rejected_as_a_layout() {
    let bytes = read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/jxl-cmyk/cmyk_layers.jxl"
    ));
    for policy in [
        InputProfilePolicy::Strict,
        InputProfilePolicy::AssumeSrgbIfMissing,
        RENDERED,
    ] {
        refused(
            transcode(&bytes, ImageFormat::JpegXl, &jxl_options(policy)),
            ProcessingErrorKind::UnsupportedInput,
            LAYOUT,
            Some(RefusalReason::UnsupportedLayout),
        );
    }
}

#[test]
fn jpeg_xl_animation_is_rejected() {
    let animated = jxl("decoder-geometry/sequence-reference-overwrite-animation-1.jxl");
    refused(
        transcode(&animated, ImageFormat::JpegXl, &jxl_options(RENDERED)),
        ProcessingErrorKind::UnsupportedInput,
        ANIMATION,
        Some(RefusalReason::Animation),
    );
}

#[test]
fn jpeg_xl_pq_and_hlg_are_rejected() {
    let color = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/jxl-color/");
    for name in ["lossless-pq.jxl", "lossless-hlg.jxl", "xyb-pq.jxl"] {
        for policy in [STRICT, ASSUME, RENDERED] {
            let error = transcode(
                &read(&format!("{color}{name}")),
                ImageFormat::JpegXl,
                &jxl_options(policy),
            )
            .expect_err("HDR input must be rejected");
            assert_eq!(
                error.kind(),
                ProcessingErrorKind::UnsupportedColor,
                "{name} {policy:?}: {error}"
            );
            // The reader refuses the transfer function itself, before
            // any profile policy applies.
            assert!(error.to_string().starts_with(LINEAR_SRGB), "{error}");
            assert_eq!(
                error.refusal_reason(),
                Some(RefusalReason::HdrTransfer),
                "{error}"
            );
        }
    }
}

#[test]
fn jpeg_xl_pixel_limit_is_checked_before_decoding() {
    let options = jxl_options(RENDERED).with_max_input_pixels(1);
    // libjxl-rs checks in the adapter, before it decodes a pixel.
    let reason = "input has ";
    rejected(
        transcode(SAMPLE_JXL, ImageFormat::JpegXl, &options),
        ProcessingErrorKind::InputLimitExceeded,
        reason,
    );

    // Oversized custom-size regular/reference frames and zero-duration layer
    // floods are also rejected before frame-buffer allocation, even when the
    // declared 1x1 canvas fits `max_input_pixels`.
    let oversized_regular = include_bytes!("fixtures/hostile/jxl-oversized-regular-frame.jxl");
    rejected(
        transcode(oversized_regular, ImageFormat::JpegXl, &jxl_options(STRICT)),
        ProcessingErrorKind::InputLimitExceeded,
        reason,
    );
    let oversized_ref = include_bytes!("fixtures/hostile/jxl-oversized-reference-frame.jxl");
    rejected(
        transcode(oversized_ref, ImageFormat::JpegXl, &jxl_options(STRICT)),
        ProcessingErrorKind::InputLimitExceeded,
        reason,
    );
    let layer_flood = include_bytes!("fixtures/hostile/jxl-zero-duration-layer-flood.jxl");
    rejected(
        transcode(layer_flood, ImageFormat::JpegXl, &jxl_options(STRICT)),
        ProcessingErrorKind::InputLimitExceeded,
        "JPEG XL still image has 65 frames, exceeding the 64-frame limit",
    );
}

// ===========================================================================
// Inputs: still AVIF.

#[cfg(feature = "avif-read")]
#[test]
fn avif_irot_and_imir_are_applied_for_all_eight_orientations() {
    for n in 1..=8 {
        let bytes = read(&format!("{ORIENTATION}avif-{n}.avif"));
        let size = if n >= 5 { (16, 24) } else { (24, 16) };
        assert_display_size(&bytes, ImageFormat::Avif, ASSUME, size);
    }
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_clean_aperture_is_rejected() {
    for bytes in [
        avif("clap_irot_imir_non_essential.avif"),
        read(&format!("{AVIF_ANDROID}avif/blue-and-magenta-crop.avif")),
    ] {
        refused(
            transcode(
                &bytes,
                ImageFormat::Avif,
                &options(OutputFormat::WebP, ASSUME),
            ),
            ProcessingErrorKind::UnsupportedInput,
            TRANSFORM,
            Some(RefusalReason::GeometricTransform),
        );
    }
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_mismatched_alpha_orientation_is_rejected() {
    use ferrisma::pipeline::AvifDecoder;

    for name in ["abc_color_irot_alpha_NOirot.avif", "clop_irot_imor.avif"] {
        let bytes = avif(name);
        for decoder in [AvifDecoder::Dav1d, AvifDecoder::Libaom] {
            refused(
                transcode(
                    &bytes,
                    ImageFormat::Avif,
                    &options(OutputFormat::WebP, ASSUME).with_avif_decoder(decoder),
                ),
                ProcessingErrorKind::UnsupportedInput,
                "AVIF alpha orientation does not match the primary color image",
                Some(RefusalReason::GeometricTransform),
            );
        }
    }
}

#[cfg(feature = "avif-read")]
/// Swap the `irot` and `imir` associations of every item in `ipma`, so the
/// mirror precedes the rotation.
fn mirror_before_rotation(mut bytes: Vec<u8>) -> Vec<u8> {
    let ipco = find(&bytes, b"ipco").unwrap();
    let ipco_size = u32::from_be_bytes(bytes[ipco - 4..ipco].try_into().unwrap()) as usize;
    let mut kinds = Vec::new();
    let mut at = ipco + 4;
    while at < ipco - 4 + ipco_size {
        let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        kinds.push(bytes[at + 4..at + 8].to_vec());
        at += size;
    }
    let index = |kind: &[u8]| kinds.iter().position(|k| k == kind).unwrap() + 1;
    let (irot, imir) = (index(b"irot"), index(b"imir"));
    let ipma = find(&bytes, b"ipma").unwrap() + 4;
    let (version, flags) = (bytes[ipma], bytes[ipma + 3]);
    assert!(
        version == 0 && flags & 1 == 0,
        "test helper expects small ipma entries"
    );
    let entries = u32::from_be_bytes(bytes[ipma + 4..ipma + 8].try_into().unwrap());
    let mut at = ipma + 8;
    let mut swapped = 0;
    for _ in 0..entries {
        let count = usize::from(bytes[at + 2]);
        let associations = at + 3..at + 3 + count;
        let rot = associations
            .clone()
            .find(|&i| usize::from(bytes[i] & 0x7f) == irot);
        let mir = associations
            .clone()
            .find(|&i| usize::from(bytes[i] & 0x7f) == imir);
        if let (Some(rot), Some(mir)) = (rot, mir) {
            bytes.swap(rot, mir);
            swapped += 1;
        }
        at = associations.end;
    }
    assert!(swapped > 0);
    bytes
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_imir_before_irot_is_rejected() {
    let reordered = mirror_before_rotation(read(&format!("{ORIENTATION}avif-5.avif")));
    refused(
        transcode(
            &reordered,
            ImageFormat::Avif,
            &options(OutputFormat::WebP, ASSUME),
        ),
        ProcessingErrorKind::UnsupportedInput,
        TRANSFORM,
        Some(RefusalReason::GeometricTransform),
    );
}

/// Rename the `pixi` property of a real file to an unknown type and mark
/// its association essential.
#[cfg(feature = "avif-read")]
fn unknown_essential_property(mut bytes: Vec<u8>) -> Vec<u8> {
    let ipco = find(&bytes, b"ipco").unwrap();
    let ipco_size = u32::from_be_bytes(bytes[ipco - 4..ipco].try_into().unwrap()) as usize;
    let mut index = 0;
    let mut at = ipco + 4;
    let mut pixi = None;
    while at < ipco - 4 + ipco_size {
        let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        index += 1;
        if &bytes[at + 4..at + 8] == b"pixi" {
            pixi = Some((at + 4, index));
        }
        at += size;
    }
    let (kind, pixi) = pixi.unwrap();
    bytes[kind..kind + 4].copy_from_slice(b"xyzw");
    let ipma = find(&bytes, b"ipma").unwrap() + 4;
    assert!(bytes[ipma] == 0 && bytes[ipma + 3] & 1 == 0);
    let entries = u32::from_be_bytes(bytes[ipma + 4..ipma + 8].try_into().unwrap());
    let mut at = ipma + 8;
    let mut marked = 0;
    for _ in 0..entries {
        let count = usize::from(bytes[at + 2]);
        for association in &mut bytes[at + 3..at + 3 + count] {
            if usize::from(*association & 0x7f) == pixi {
                *association |= 0x80;
                marked += 1;
            }
        }
        at += 3 + count;
    }
    assert!(marked > 0);
    bytes
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_unknown_essential_property_is_refused_as_unsupported() {
    let patched = unknown_essential_property(read(&format!("{ORIENTATION}avif-1.avif")));
    refused(
        transcode(
            &patched,
            ImageFormat::Avif,
            &options(OutputFormat::WebP, ASSUME),
        ),
        ProcessingErrorKind::UnsupportedInput,
        ESSENTIAL,
        Some(RefusalReason::UnsupportedEssentialProperty),
    );
}

/// The same box, really malformed: the primary item's association points
/// past the end of `ipco`. The container is broken, so this stays
/// `MalformedInput` without a reason.
#[cfg(feature = "avif-read")]
#[test]
fn avif_property_association_outside_ipco_is_malformed() {
    let mut bytes = read(&format!("{ORIENTATION}avif-1.avif"));
    let ipma = find(&bytes, b"ipma").unwrap() + 4;
    // Version 0, small indices, one item with three associations; the
    // last one (`pixi`, index 3) now names a property 0x7f that `ipco`,
    // with three properties, does not have.
    assert_eq!(&bytes[ipma..ipma + 11], &[0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 3]);
    bytes[ipma + 13] = 0x7f;
    rejected(
        transcode(
            &bytes,
            ImageFormat::Avif,
            &options(OutputFormat::WebP, ASSUME),
        ),
        ProcessingErrorKind::MalformedInput,
        MALFORMED,
    );
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_image_sequences_are_rejected_without_a_first_frame_fallback() {
    for bytes in [
        avif("colors-animated-8bpc.avif"),
        avif("colors-animated-8bpc-alpha-exif-xmp.avif"),
        avif("colors-animated-8bpc-audio.avif"),
        avif("colors-animated-8bpc-depth-exif-xmp.avif"),
        avif("colors-animated-12bpc-keyframes-0-2-3.avif"),
        read(&format!("{AVIF_ANDROID}animated_avif/alpha_video.avif")),
    ] {
        refused(
            transcode(
                &bytes,
                ImageFormat::Avif,
                &options(OutputFormat::WebP, ASSUME),
            ),
            ProcessingErrorKind::UnsupportedInput,
            ANIMATION,
            Some(RefusalReason::Animation),
        );
    }
}

/// Intended change by owner decision of 2026-11-15 (ADR-0043): monochrome
/// AVIF is accepted and expanded to RGB like grayscale JPEG. (Until then
/// this case was `avif_monochrome_is_rejected_at_every_depth`:
/// `UnsupportedInput`, `UnsupportedLayout`.)
#[cfg(feature = "avif-read")]
#[test]
fn avif_monochrome_is_expanded_to_rgb_at_every_depth() {
    for name in [
        "fox.profile0.8bpc.yuv420.monochrome.avif",
        "fox.profile0.10bpc.yuv420.monochrome.avif",
        "fox.profile2.12bpc.yuv420.monochrome.avif",
    ] {
        let bytes = read(&format!("{AVIF_ANDROID}avif/{name}"));
        to_webp(&bytes, ImageFormat::Avif, ASSUME);
    }
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_eight_ten_and_twelve_bit_in_every_chroma_layout_are_accepted() {
    for name in [
        "fox.profile0.8bpc.yuv420.avif",
        "fox.profile0.10bpc.yuv420.avif",
        "fox.profile1.8bpc.yuv444.avif",
        "fox.profile1.10bpc.yuv444.avif",
        "fox.profile2.8bpc.yuv422.avif",
        "fox.profile2.10bpc.yuv422.avif",
        "fox.profile2.12bpc.yuv420.avif",
        "fox.profile2.12bpc.yuv422.avif",
        "fox.profile2.12bpc.yuv444.avif",
    ] {
        let bytes = read(&format!("{AVIF_ANDROID}avif/{name}"));
        transcode(
            &bytes,
            ImageFormat::Avif,
            &options(OutputFormat::WebP, ASSUME),
        )
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_alpha_and_grid_stills_are_accepted() {
    let alpha = to_webp(
        &avif("abc_color_irot_alpha_irot.avif"),
        ImageFormat::Avif,
        ASSUME,
    );
    assert!(webp_has_alpha(&alpha));
    for name in [
        "color_grid_alpha_grid_shared_tiles.avif",
        "sofa_grid1x5_420.avif",
    ] {
        to_webp(&avif(name), ImageFormat::Avif, ASSUME);
    }
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_gain_map_is_ignored_and_the_base_image_is_read() {
    to_webp(
        &avif("seine_sdr_gainmap_srgb.avif"),
        ImageFormat::Avif,
        STRICT,
    );
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_pq_is_rejected_under_every_policy() {
    for name in ["colors_hdr_rec2020.avif", "seine_hdr_rec2020.avif"] {
        for policy in [STRICT, ASSUME, RENDERED] {
            let error = transcode(
                &avif(name),
                ImageFormat::Avif,
                &options(OutputFormat::WebP, policy),
            )
            .expect_err("PQ must be rejected");
            assert_eq!(
                error.kind(),
                ProcessingErrorKind::UnsupportedColor,
                "{name} {policy:?}: {error}"
            );
            // Rendered CICP 9/16 fails the sRGB check; the rendered-ICC
            // stage refuses the file because it carries no ICC profile. The
            // reason names the PQ transfer under every policy.
            let reason = if policy == RENDERED {
                LINEAR_SRGB
            } else {
                COLOR
            };
            assert!(error.to_string().starts_with(reason), "{error}");
            assert_eq!(
                error.refusal_reason(),
                Some(RefusalReason::HdrTransfer),
                "{error}"
            );
        }
    }
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_container_icc_needs_the_rendered_icc_policy() {
    let bytes = avif("paris_icc_exif_xmp.avif");
    for policy in [STRICT, ASSUME] {
        refused(
            transcode(
                &bytes,
                ImageFormat::Avif,
                &options(OutputFormat::WebP, policy),
            ),
            ProcessingErrorKind::UnsupportedColor,
            COLOR,
            Some(RefusalReason::RenderedIccRequiresOptIn),
        );
    }
    to_webp(&bytes, ImageFormat::Avif, RENDERED);
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_signalled_srgb_passes_the_strict_policy() {
    to_webp(&avif("colors_sdr_srgb.avif"), ImageFormat::Avif, STRICT);
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_pixel_limit_checks_the_rendered_and_the_coded_size() {
    let bytes = avif("sofa_grid1x5_420.avif");
    let options = options(OutputFormat::WebP, ASSUME).with_max_input_pixels(1);
    rejected(
        transcode(&bytes, ImageFormat::Avif, &options),
        ProcessingErrorKind::InputLimitExceeded,
        "input has ",
    );
}

// ===========================================================================
// Limits.

#[test]
fn input_byte_limit_accepts_the_exact_size_and_rejects_one_byte_less() {
    let exact = options(OutputFormat::WebP, ASSUME).with_max_input_bytes(SAMPLE_JPEG.len());
    transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &exact).unwrap();
    let below = exact.clone().with_max_input_bytes(SAMPLE_JPEG.len() - 1);
    rejected(
        transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &below),
        ProcessingErrorKind::InputLimitExceeded,
        INPUT_BYTES,
    );
}

#[test]
fn zero_input_limits_are_invalid_options() {
    for (bytes, pixels) in [(0, 1), (1, 0)] {
        let options = options(OutputFormat::WebP, ASSUME)
            .with_max_input_bytes(bytes)
            .with_max_input_pixels(pixels);
        rejected(
            transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &options),
            ProcessingErrorKind::InvalidOptions,
            ZERO_LIMIT,
        );
    }
}

#[test]
fn jpeg_pixel_limit_is_checked_after_the_header() {
    let options = options(OutputFormat::WebP, ASSUME).with_max_input_pixels(7 * 5 - 1);
    rejected(
        transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &options),
        ProcessingErrorKind::InputLimitExceeded,
        "input has 35 pixels, exceeding the configured 34 pixel limit",
    );
}

/// The exact output size passes, one byte less fails with
/// `OutputLimitExceeded` and `reason` (since 2026-11-16; `ResourceExhausted`
/// before, with the memory budget's message for WebP and lossy JPEG XL).
#[track_caller]
fn assert_exact_output_limit(base: TransformOptions, reason: &str) {
    let output = transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &base).unwrap();
    let exact = base.clone().with_max_output_bytes(output.bytes.len());
    transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &exact).unwrap();
    let below = base.with_max_output_bytes(output.bytes.len() - 1);
    rejected(
        transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &below),
        ProcessingErrorKind::OutputLimitExceeded,
        reason,
    );
}

/// WebP and both JPEG XL profiles stop while draining encoded output.
/// Every path has the same kind and
/// message prefix since 2026-11-16 (before, WebP and lossy JPEG XL said
/// "managed buffer needs …", the memory budget's message).
#[test]
fn output_byte_limit_applies_at_the_exact_byte_for_webp_and_jpeg_xl() {
    assert_exact_output_limit(options(OutputFormat::WebP, ASSUME), OUTPUT_BYTES);
    assert_exact_output_limit(options(OutputFormat::JpegXl, ASSUME), OUTPUT_BYTES);
    assert_exact_output_limit(
        options(OutputFormat::JpegXl, ASSUME).with_output(OutputSettings::JpegXl(
            JpegXlOptions::Lossless(JpegXlLossless::default()),
        )),
        OUTPUT_BYTES,
    );
}

/// The AVIF writer checks the codec buffer before copying it.
#[cfg(feature = "avif-write")]
#[test]
fn output_byte_limit_applies_at_the_exact_byte_for_avif() {
    assert_exact_output_limit(options(OutputFormat::Avif, ASSUME), OUTPUT_BYTES);
}

#[test]
fn managed_budget_exhaustion_is_reported() {
    let options = options(OutputFormat::WebP, ASSUME).with_max_managed_bytes(64);
    rejected(
        transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &options),
        ProcessingErrorKind::ResourceExhausted,
        "managed buffer needs ",
    );
}

#[test]
fn default_budget_rejects_lossless_jpeg_xl_above_about_126_megapixels() {
    // The reservation is the measured peak of the lossless encode (issue
    // #223; since 2026-11-16 `docs/benchmarks/v1.0-jxl-encoder-memory-2026-11-16.md`):
    // for opaque 8-bit output above two DC groups 14 B/px plus 51 B/px of
    // the first 2048x2048 DC group, 38 B/px of the second and 12 MiB, so
    // the default 2 GiB budget (owner decision of 2026-11-16, ADR-0004
    // amendment) holds at most 125,829,120 pixels, an extrapolation of the
    // model fitted up to 24 MP. 11300 x 11200 = 126,560,000 pixels is just
    // above. Under the 1 GiB default of 2026-11-15 the limit was 49,133,275
    // pixels and this test was
    // `default_budget_rejects_lossless_jpeg_xl_above_about_49_megapixels`
    // with 7100 x 7000; under the 256 MiB default before it, 3,655,036
    // pixels (`…_above_about_3_7_megapixels`, 1920 x 1920); before the
    // chunked encode about 3.5 MP and 2000 x 2000. The expectation changed
    // by owner decision.
    let options = options(OutputFormat::JpegXl, ASSUME)
        .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
            JpegXlLossless::default(),
        )))
        .with_geometry(OutputGeometry::Exact {
            width: 11_300,
            height: 11_200,
        });
    rejected(
        transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &options),
        ProcessingErrorKind::ResourceExhausted,
        "managed buffer needs ",
    );
}

/// (Until 2026-12-03 this test was
/// `thread_counts_above_256_and_parallel_webp_encoding_are_invalid`: WebP
/// and JPEG XL output refused every encoder thread count but one.)
#[test]
fn thread_counts_above_256_are_invalid_and_each_encoder_uses_what_it_can() {
    for (transform, encoder) in [(257, 1), (1, 257)] {
        let options = options(OutputFormat::Avif, ASSUME)
            .with_transform_threads(
                std::num::NonZeroUsize::new(transform).map_or(Threads::Automatic, Threads::Count),
            )
            .with_encoder_threads(
                std::num::NonZeroUsize::new(encoder).map_or(Threads::Automatic, Threads::Count),
            );
        rejected(
            transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &options),
            ProcessingErrorKind::InvalidOptions,
            // "transform and encoder threads must be between 0 and 256"
            // until 2026-11-16, when 0 stopped being a count (`Threads`).
            "a thread count must be at most 256",
        );
    }
    // WebP: any count above one turns libwebp's thread level on; the file
    // is the same and the report states libwebp's limit of two threads.
    let serial = to_webp(SAMPLE_JPEG, ImageFormat::Jpeg, ASSUME);
    assert_eq!(serial.report.encoder_threads, 1);
    for threads in [2, 8] {
        let options = options(OutputFormat::WebP, ASSUME).with_encoder_threads(Threads::Count(
            std::num::NonZeroUsize::new(threads).unwrap(),
        ));
        let threaded = transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &options)
            .unwrap_or_else(|error| panic!("{threads} WebP encoder threads: {error}"));
        assert_eq!(threaded.bytes, serial.bytes, "{threads}");
        assert_eq!(threaded.report.encoder_threads, 2, "{threads}");
    }
    // JPEG XL: two 64x64 tiles can run concurrently in a 128x64 lossy
    // image. Lossless output and single-tile lossy output run on the caller.
    for (width, height, output, ceiling) in [
        (128, 64, JpegXlOptions::default(), 2),
        (64, 64, JpegXlOptions::default(), 1),
        (
            128,
            64,
            JpegXlOptions::Lossless(JpegXlLossless::default()),
            1,
        ),
    ] {
        let options = options(OutputFormat::JpegXl, ASSUME)
            .with_geometry(OutputGeometry::Exact { width, height })
            .with_output(OutputSettings::JpegXl(output));
        let run = |threads| {
            transcode(
                SAMPLE_JPEG,
                ImageFormat::Jpeg,
                &options.clone().with_encoder_threads(threads),
            )
            .unwrap()
        };
        let serial = run(Threads::ONE);
        assert_eq!(serial.report.encoder_threads, 1);
        if ceiling > 1 {
            rejected(
                transcode(
                    SAMPLE_JPEG,
                    ImageFormat::Jpeg,
                    &options
                        .clone()
                        .with_encoder_threads(Threads::Count(
                            std::num::NonZeroUsize::new(8).unwrap(),
                        ))
                        .with_max_managed_bytes(serial.report.peak_managed_bytes),
                ),
                ProcessingErrorKind::ResourceExhausted,
                "managed buffer needs ",
            );
        }
        for (requested, threads) in [
            (8, Threads::Count(std::num::NonZeroUsize::new(8).unwrap())),
            (
                std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get),
                Threads::Automatic,
            ),
        ] {
            let threaded = run(threads);
            assert_eq!(
                threaded.bytes, serial.bytes,
                "{width}x{height}, cap {ceiling}"
            );
            assert_eq!(threaded.report.encoder_threads, requested.min(ceiling));
            if requested.min(ceiling) > 1 {
                assert!(threaded.report.peak_managed_bytes > serial.report.peak_managed_bytes);
            }
            assert!(threaded.report.opaque_encoder_memory);
        }
    }
}

// ===========================================================================
// Outputs: AVIF through libavif/AOM, the only AVIF writer (rav1e was a second
// one until 2026-11-15).

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
/// A transparent source: libavif's alpha still, decoded by the engine.
fn transparent_avif_source() -> Vec<u8> {
    avif("abc_color_irot_alpha_irot.avif")
}

/// The defaults are `avifenc`'s for 8-bit input (owner decision of
/// 2026-11-15, ADR-0037): quality and alpha quality 60, speed 6, 8 bits,
/// 4:4:4. Until 2026-11-15 the default was 10 bits at quality 75 (intended
/// change; this test was `libavif_is_the_default_avif_encoder_at_ten_bit_444_with_nclx`).
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[test]
fn libavif_is_the_default_avif_encoder_at_avifenc_defaults_with_nclx() {
    let output = transcode(
        SAMPLE_JPEG,
        ImageFormat::Jpeg,
        &options(OutputFormat::Avif, ASSUME),
    )
    .unwrap();
    assert_eq!(output.report.encoder_backend, "libavif/aom");
    assert_eq!(av1_config(&output.bytes), (8, (false, false), false));
    assert_eq!(nclx(&output.bytes), Some((1, 13, 6, true)));
    assert!(
        find(&output.bytes, AVIF_ALPHA_URN).is_none(),
        "opaque: no alpha item"
    );
    read_back_avif_strict(&output);
    let avifenc = AvifOptions::default()
        .with_quality(60)
        .with_alpha_quality(60)
        .with_speed(6)
        .with_chroma(ChromaSubsampling::Yuv444);
    assert_eq!(AvifOptions::default(), avifenc);
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[test]
fn libavif_writes_ten_bit_and_420_on_request() {
    let output = transcode(
        SAMPLE_JPEG,
        ImageFormat::Jpeg,
        &options(OutputFormat::Avif, ASSUME).with_output(OutputSettings::Avif(
            AvifOptions::default()
                .with_depth(BitDepth::Exact(10))
                .with_chroma(ChromaSubsampling::Yuv420),
        )),
    )
    .unwrap();
    assert_eq!(av1_config(&output.bytes), (10, (true, true), false));
    assert_eq!(nclx(&output.bytes), Some((1, 13, 6, true)));
    read_back_avif_strict(&output);
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[test]
fn libavif_writes_an_alpha_item_only_for_transparent_input() {
    let output = transcode(
        &transparent_avif_source(),
        ImageFormat::Avif,
        &options(OutputFormat::Avif, ASSUME),
    )
    .unwrap();
    assert!(find(&output.bytes, AVIF_ALPHA_URN).is_some());
    let back = read_back_avif_strict(&output);
    assert!(webp_has_alpha(&back));
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[test]
fn libavif_quality_alpha_quality_speed_and_depth_ranges() {
    let run = |depth, quality, alpha_quality, speed| {
        transcode(
            SAMPLE_JPEG,
            ImageFormat::Jpeg,
            &options(OutputFormat::Avif, ASSUME).with_output(OutputSettings::Avif(
                AvifOptions::default()
                    .with_quality(quality)
                    .with_alpha_quality(alpha_quality)
                    .with_speed(speed)
                    .with_depth(BitDepth::Exact(depth)),
            )),
        )
    };
    run(10, 0, 0, 10).unwrap();
    run(12, 0, 0, 10).unwrap();
    run(8, 100, 100, 0).unwrap();
    rejected(
        run(8, 101, 60, 6),
        ProcessingErrorKind::InvalidOptions,
        "encoder backend: libavif quality must be between 0 and 100",
    );
    rejected(
        run(8, 60, 101, 6),
        ProcessingErrorKind::InvalidOptions,
        "encoder backend: libavif alpha quality must be between 0 and 100",
    );
    rejected(
        run(8, 60, 60, 11),
        ProcessingErrorKind::InvalidOptions,
        "encoder backend: libavif speed must be between 0 and 10",
    );
    // 12 bits is admitted since 2026-11-15 (the depth decision); a depth
    // AVIF does not have is refused by the engine before decoding (until
    // then the writer refused 12 with "depth must be 8 or 10").
    for depth in [0, 9, 11, 16] {
        rejected(
            run(depth, 60, 60, 6),
            ProcessingErrorKind::InvalidOptions,
            "the requested output depth is not one this encoder writes",
        );
    }
}

/// The alpha quality is its own setting (owner decision of 2026-11-15):
/// it changes the alpha item of a transparent image and nothing of an
/// opaque one, and it does not follow the color quality.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[test]
fn libavif_alpha_quality_is_its_own_setting() {
    let run = |source: &[u8], format, quality, alpha_quality| {
        transcode(
            source,
            format,
            &options(OutputFormat::Avif, ASSUME).with_output(OutputSettings::Avif(
                AvifOptions::default()
                    .with_quality(quality)
                    .with_alpha_quality(alpha_quality),
            )),
        )
        .unwrap()
        .bytes
    };
    let transparent = transparent_avif_source();
    assert_ne!(
        run(&transparent, ImageFormat::Avif, 60, 60),
        run(&transparent, ImageFormat::Avif, 60, 10),
        "alpha quality changes the alpha item"
    );
    assert_eq!(
        run(SAMPLE_JPEG, ImageFormat::Jpeg, 60, 60),
        run(SAMPLE_JPEG, ImageFormat::Jpeg, 60, 10),
        "opaque output has no alpha item"
    );
}

#[cfg(feature = "avif-write")]
#[test]
fn avif_output_drops_source_metadata_and_writes_upright_pixels() {
    // EXIF orientation 6 (24x16 stored): output is upright, without an
    // EXIF/XMP item or an irot/imir property.
    let oriented = read(&format!("{ORIENTATION}jpeg-6.jpg"));
    {
        let output = transcode(
            &oriented,
            ImageFormat::Jpeg,
            &options(OutputFormat::Avif, ASSUME).with_crop(Some(Crop::new(0, 0, 16, 24))),
        )
        .unwrap();
        for absent in [&b"Exif"[..], b"mime", b"irot", b"imir", b"clap"] {
            assert!(
                find(&output.bytes, absent).is_none(),
                "{}",
                String::from_utf8_lossy(absent)
            );
        }
        let source_metadata = transcode(
            ICC_JPEG,
            ImageFormat::Jpeg,
            &options(OutputFormat::Avif, RENDERED),
        )
        .unwrap();
        for absent in [&b"Exif"[..], b"mime", b"prof"] {
            assert!(
                find(&source_metadata.bytes, absent).is_none(),
                "{}",
                String::from_utf8_lossy(absent)
            );
        }
    }
}

/// Every AVIF setting belongs to AVIF output (ADR-0043 D4). Until
/// 2026-11-16 the options carried every format's settings, and an AVIF
/// setting beside WebP or JPEG XL output was refused ("encoder options do
/// not match the selected output format"; this test was
/// `avif_settings_conflict_with_other_outputs`, before that
/// `avif_depth_conflicts_with_other_outputs`). Since then the settings are
/// one `OutputSettings` value, which selects the output: there is no other
/// format's setting to refuse.
#[test]
fn avif_settings_select_avif_output() {
    for avif in [
        AvifOptions::default().with_quality(70),
        AvifOptions::default().with_alpha_quality(80),
    ] {
        let output = transcode(
            SAMPLE_JPEG,
            ImageFormat::Jpeg,
            &options(OutputFormat::WebP, ASSUME).with_output(OutputSettings::Avif(avif)),
        );
        #[cfg(feature = "avif-write")]
        assert_eq!(output.unwrap().format, OutputFormat::Avif);
        #[cfg(not(feature = "avif-write"))]
        assert_eq!(
            output.unwrap_err().kind(),
            ProcessingErrorKind::FeatureDisabled
        );
    }
}

// ===========================================================================
// Outputs: still WebP.

#[test]
fn webp_lossy_and_lossless_carry_srgb_icc_and_no_exif_or_xmp() {
    for (webp, image_chunk) in [
        (WebpOptions::default(), *b"VP8 "),
        (WebpOptions::Lossless(WebpLossless::new(6)), *b"VP8L"),
    ] {
        let output = transcode(
            ICC_JPEG,
            ImageFormat::Jpeg,
            &options(OutputFormat::WebP, RENDERED).with_output(OutputSettings::WebP(webp)),
        )
        .unwrap();
        let chunks = webp_chunks(&output.bytes);
        assert!(chunks.contains(b"ICCP"), "{chunks:?}");
        assert!(chunks.contains(&image_chunk), "{chunks:?}");
        assert!(
            !chunks.contains(b"EXIF") && !chunks.contains(b"XMP "),
            "{chunks:?}"
        );
        let metadata = inspect(
            &output.bytes,
            ImageFormat::WebP,
            &InspectionLimits::default(),
        )
        .unwrap();
        assert_eq!(&metadata.rendered_icc.unwrap()[36..40], b"acsp");
        // The engine reads its own output back through the rendered ICC.
        to_webp(&output.bytes, ImageFormat::WebP, RENDERED);
    }
}

#[test]
fn webp_straight_alpha_output_in_both_profiles() {
    let source = jxl("effects_rgb_alpha8.jxl");
    for webp in [
        WebpOptions::default(),
        WebpOptions::Lossless(WebpLossless::new(6)),
    ] {
        let output = transcode(
            &source,
            ImageFormat::JpegXl,
            &options(OutputFormat::WebP, RENDERED).with_output(OutputSettings::WebP(webp.clone())),
        )
        .unwrap();
        assert!(webp_has_alpha(&output), "{webp:?}");
        let chunks = webp_chunks(&output.bytes);
        match webp {
            WebpOptions::Lossy { .. } => assert!(chunks.contains(b"ALPH"), "{chunks:?}"),
            _ => assert!(chunks.contains(b"VP8L"), "{chunks:?}"),
        }
    }
}

/// libwebp's own scales (ADR-0043 D4): quality 1-100 and method 0-6 for
/// lossy output, the preset level 0-9 for lossless output. (Until
/// 2026-11-15 a `speed` 1-10 mapped onto the method; this test was
/// `webp_quality_speed_and_level_ranges`.)
#[test]
fn webp_quality_method_and_level_ranges() {
    let run = |webp: WebpOptions| {
        transcode(
            SAMPLE_JPEG,
            ImageFormat::Jpeg,
            &options(OutputFormat::WebP, ASSUME).with_output(OutputSettings::WebP(webp.clone())),
        )
    };
    for webp in [
        WebpOptions::Lossy(WebpLossy::default().with_quality(1.0).with_method(0)),
        WebpOptions::Lossy(WebpLossy::default().with_quality(100.0).with_method(6)),
        WebpOptions::Lossless(WebpLossless::new(0)),
        WebpOptions::Lossless(WebpLossless::new(9)),
    ] {
        run(webp.clone()).unwrap_or_else(|error| panic!("{webp:?}: {error}"));
    }
    for webp in [
        WebpOptions::Lossy(WebpLossy::default().with_quality(0.0).with_method(4)),
        WebpOptions::Lossy(WebpLossy::default().with_quality(100.5).with_method(4)),
        WebpOptions::Lossy(WebpLossy::default().with_quality(75.0).with_method(7)),
        WebpOptions::Lossless(WebpLossless::new(10)),
    ] {
        rejected(
            run(webp),
            ProcessingErrorKind::InvalidOptions,
            ENCODER_OPTIONS,
        );
    }
    assert_eq!(
        WebpOptions::default(),
        WebpOptions::Lossy(WebpLossy::default().with_quality(75.0).with_method(4)),
        "libwebp's defaults"
    );
}

// ===========================================================================
// Outputs: JPEG XL.

fn jxl_output(source: &[u8], format: ImageFormat, jpeg_xl: &JpegXlOptions) -> Output {
    transcode(
        source,
        format,
        &options(OutputFormat::JpegXl, ASSUME).with_output(OutputSettings::JpegXl(jpeg_xl.clone())),
    )
    .unwrap_or_else(|error| panic!("{jpeg_xl:?}: {error}"))
}

#[test]
fn jpeg_xl_output_is_a_raw_codestream_that_reads_back() {
    for jpeg_xl in [
        JpegXlOptions::default(),
        JpegXlOptions::Lossless(JpegXlLossless::default()),
    ] {
        let output = jxl_output(SAMPLE_JPEG, ImageFormat::Jpeg, &jpeg_xl);
        assert_eq!(&output.bytes[..2], &[0xff, 0x0a], "{jpeg_xl:?}");
        assert_eq!(output.report.encoder_backend, "libjxl");
        transcode(&output.bytes, ImageFormat::JpegXl, &jxl_options(RENDERED))
            .unwrap_or_else(|error| panic!("{jpeg_xl:?}: {error}"));
        // jxl-oxide, test-only since 2026-11-15, reads it independently.
        let image = jxl_oxide::JxlImage::builder()
            .read(output.bytes.as_slice())
            .unwrap_or_else(|error| panic!("{jpeg_xl:?}: jxl-oxide: {error}"));
        image
            .render_frame(0)
            .unwrap_or_else(|error| panic!("{jpeg_xl:?}: jxl-oxide: {error}"));
    }
}

#[test]
fn jpeg_xl_output_keeps_straight_alpha_in_both_profiles() {
    for jpeg_xl in [
        JpegXlOptions::default(),
        JpegXlOptions::Lossless(JpegXlLossless::default()),
    ] {
        let output = transcode(
            &jxl("effects_rgb_alpha8.jxl"),
            ImageFormat::JpegXl,
            &options(OutputFormat::JpegXl, RENDERED)
                .with_output(OutputSettings::JpegXl(jpeg_xl.clone())),
        )
        .unwrap();
        let back = transcode(&output.bytes, ImageFormat::JpegXl, &jxl_options(RENDERED)).unwrap();
        assert!(webp_has_alpha(&back), "{jpeg_xl:?}");
    }
}

#[test]
fn jpeg_xl_output_is_written_upright() {
    let oriented = read(&format!("{ORIENTATION}jpeg-6.jpg"));
    let output = transcode(
        &oriented,
        ImageFormat::Jpeg,
        &options(OutputFormat::JpegXl, ASSUME).with_geometry(OutputGeometry::Exact {
            width: 16,
            height: 24,
        }),
    )
    .unwrap();
    // Read back without any orientation left to apply: 16 x 24 upright.
    assert_display_size(&output.bytes, ImageFormat::JpegXl, RENDERED, (16, 24));
}

/// The distance and effort are checked before decoding. (Until 2026-11-16
/// this test was `jpeg_xl_distance_effort_and_foreign_settings_are_checked_before_decoding`
/// and also refused AVIF settings beside JPEG XL output, which the options
/// can no longer express.)
#[test]
fn jpeg_xl_distance_and_effort_are_checked_before_decoding() {
    let run = |jpeg_xl| {
        transcode(
            SAMPLE_JPEG,
            ImageFormat::Jpeg,
            &options(OutputFormat::JpegXl, ASSUME).with_output(OutputSettings::JpegXl(jpeg_xl)),
        )
    };
    run(JpegXlOptions::Lossy(
        JpegXlLossy::default().with_distance(0.05),
    ))
    .unwrap();
    run(JpegXlOptions::Lossy(
        JpegXlLossy::default().with_distance(2.99),
    ))
    .unwrap();
    for jpeg_xl in [
        JpegXlOptions::Lossy(JpegXlLossy::default().with_distance(0.049)),
        JpegXlOptions::Lossy(JpegXlLossy::default().with_distance(3.0)),
        JpegXlOptions::Lossless(JpegXlLossless::default().with_effort(3)),
    ] {
        let error = run(jpeg_xl.clone()).unwrap_err();
        assert_eq!(
            error.kind(),
            ProcessingErrorKind::InvalidOptions,
            "{jpeg_xl:?}: {error}"
        );
        assert!(
            error.to_string().starts_with("JPEG XL encoder profile: "),
            "{jpeg_xl:?}: {error}"
        );
    }
}
