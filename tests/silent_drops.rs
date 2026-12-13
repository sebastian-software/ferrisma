//! Evidence for `docs/silent-drops-audit-2026-11-15.md`: what a successful
//! transcode drops, ignores or changes **without an error and without a
//! report field**, as of 2026-11-15.
//!
//! Read every test here as a record of today's behavior, **not as an
//! endorsement**. The owner's principle (2026-11-15) is that nothing may
//! disappear implicitly; each case below is a place where something does,
//! and the audit proposes how the engine should tell the caller instead. The
//! names end in `_today` for that reason. When the engine starts to refuse
//! or report one of these cases, change the test to the new contract; do
//! not "fix" the engine back to pass it.
//!
//! Since 2026-11-15 (ADR-0042) the cases that would deliver a wrong picture
//! are refused, and their tests here are renamed to the refusal. Many of
//! the remaining `_today` cases are now *reported* in
//! `ProcessingReport::discarded` (proven in `tests/discarded_report.rs`);
//! their test here still pins that the information is not carried into
//! the output.
//!
//! All files are real fixtures from the repository; where a few bytes are
//! patched, the helper says which and why. Run with every adapter:
//! `cargo test -p ferrisma --features cli --test silent_drops`.
#![cfg(all(
    feature = "jpeg-read",
    feature = "webp-read",
    feature = "webp-write",
    feature = "jpeg-xl-read",
    feature = "jpeg-xl-write",
    feature = "icc"
))]

use ferrisma::pipeline::Threads;
use ferrisma::pipeline::{
    AvifOptions, BatchItem, ChromaSubsampling, EncodeError, EncodeRequest, EncodedImage,
    EncoderBackend, Engine, ImageFormat, InputProfilePolicy, InspectionLimits, JpegXlOptions,
    Output, OutputFormat, ProcessingError, ProcessingErrorKind, RefusalReason, RowEncoder,
    TransformOptions, WebpOptions, inspect, transcode, transcode_with,
};
use ferrisma::pipeline::{BitDepth, OutputGeometry, OutputSettings, WebpLossy};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const JXL_DATA: &str = "codecs/libjxl-rs/tests/data/";
const AVIF_DATA: &str = "codecs/libavif-rs/upstream/libavif/tests/data/";

const ASSUME: InputProfilePolicy = InputProfilePolicy::AssumeSrgbIfMissing;
const RENDERED: InputProfilePolicy = InputProfilePolicy::UseRenderedIcc;

fn read(path: &str) -> Vec<u8> {
    std::fs::read(format!("{ROOT}/{path}")).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn options(policy: InputProfilePolicy) -> TransformOptions {
    TransformOptions::new(OutputGeometry::Exact {
        width: 6,
        height: 4,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_profile_policy(policy)
    .with_transform_threads(Threads::ONE)
}

#[track_caller]
fn accepted(result: Result<Output, ProcessingError>) -> Output {
    result.unwrap_or_else(|error| panic!("accepted today, got {error}"))
}

#[track_caller]
fn refused(result: Result<Output, ProcessingError>, kind: ProcessingErrorKind) -> ProcessingError {
    let error = result.expect_err("refused today");
    assert_eq!(error.kind(), kind, "{error}");
    error
}

fn webp_has_alpha(output: &Output) -> bool {
    inspect(
        &output.bytes,
        ImageFormat::WebP,
        &InspectionLimits::default(),
    )
    .unwrap()
    .has_alpha
}

fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    bytes
        .windows(needle.len())
        .position(|window| window == needle)
}

// ---------------------------------------------------------------------------
// JPEG XL: the reader refuses extra channels the pipeline would drop. Until
// 2026-11-15 the jxl-oxide reader accepted these files and dropped or
// composited the channels without a signal; it was made to refuse them
// (ADR-0042 D1 and D4) and then removed from the runtime (ADR-0032).

/// The reader's refusal of one file under one policy, as (kind, reason).
fn refusal(
    bytes: &[u8],
    policy: InputProfilePolicy,
) -> (ProcessingErrorKind, Option<RefusalReason>) {
    let error = transcode(bytes, ImageFormat::JpegXl, &options(policy)).expect_err("refused");
    (error.kind(), error.refusal_reason())
}

/// Depth (type 1), spot color (2), selection mask (3), black next to RGB
/// color (4), CFA (5), thermal (6) and optional (16) extra channels: the
/// pipeline has no place for them, so the reader refuses the file with
/// `UnsupportedLayout` under every policy, before any pixel is decoded.
/// jxl-oxide used to drop them (and composite spot colors into RGB).
#[test]
fn jpeg_xl_reader_refuses_extra_channels_other_than_alpha() {
    for kind in [1, 2, 3, 4, 5, 6, 16] {
        let bytes = read(&format!("{JXL_DATA}extra-channel-type-{kind}.jxl"));
        for policy in [InputProfilePolicy::Strict, ASSUME, RENDERED] {
            assert_eq!(
                refusal(&bytes, policy),
                (
                    ProcessingErrorKind::UnsupportedInput,
                    Some(RefusalReason::UnsupportedLayout)
                ),
                "type {kind} under {policy:?}"
            );
        }
    }
    // The single alpha channel the pipeline uses is accepted.
    let alpha = read(&format!("{JXL_DATA}extra-channel-type-0.jxl"));
    let output = accepted(transcode(&alpha, ImageFormat::JpegXl, &options(RENDERED)));
    assert!(webp_has_alpha(&output));
}

/// Two alpha channels: the reader refuses the file as `UnsupportedLayout`
/// (jxl-oxide used to render the first and drop the second).
#[test]
fn jpeg_xl_reader_refuses_a_second_alpha_channel() {
    let bytes = read(&format!(
        "{JXL_DATA}extra-channel-alpha-first-unassociated.jxl"
    ));
    for policy in [InputProfilePolicy::Strict, RENDERED] {
        assert_eq!(
            refusal(&bytes, policy),
            (
                ProcessingErrorKind::UnsupportedInput,
                Some(RefusalReason::UnsupportedLayout)
            ),
            "{policy:?}"
        );
    }
}

/// The reserved extra-channel type 15, which libjxl's metadata parser
/// rejects (the fixture's manifest records the original's error): the
/// reader reports `MalformedInput` without a reason (jxl-oxide used to
/// decode it and drop the channel).
#[test]
fn jpeg_xl_reader_rejects_a_reserved_extra_channel_type() {
    let bytes = read(&format!("{JXL_DATA}extra-channel-rejected-15.jxl"));
    for policy in [InputProfilePolicy::Strict, RENDERED] {
        assert_eq!(
            refusal(&bytes, policy),
            (ProcessingErrorKind::MalformedInput, None)
        );
    }
}

/// libjxl's `1x1_exif_xmp.jxl` container carries `Exif`, `xml ` and a
/// `jbrd` (JPEG reconstruction) box beside the codestream. The reader
/// decodes the pixels and ignore the three boxes; nothing reports that the
/// metadata or the means of a bit-exact JPEG recovery existed. Not an
/// endorsement.
#[test]
fn jpeg_xl_container_boxes_are_dropped_today() {
    let bytes = read(&format!("{JXL_DATA}decode-test/1x1_exif_xmp.jxl"));
    for kind in [b"Exif", b"xml ", b"jbrd"] {
        assert!(find(&bytes, kind).is_some());
    }
    accepted(transcode(&bytes, ImageFormat::JpegXl, &options(RENDERED)));
}

/// JPEG XL output is a raw codestream (ADR-0039), which cannot carry EXIF,
/// XMP or ICC boxes: the EXIF and XMP of the source are dropped and the
/// supported matrix does not say so for JPEG XL (it does for AVIF and
/// WebP). Not an endorsement.
#[test]
fn source_exif_and_xmp_are_dropped_from_jpeg_xl_output_today() {
    let jpeg = read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg"));
    assert!(find(&jpeg, b"Exif\0\0").is_some());
    assert!(find(&jpeg, b"http://ns.adobe.com/xap/1.0/").is_some());
    let output = accepted(transcode(
        &jpeg,
        ImageFormat::Jpeg,
        &options(RENDERED).with_output(OutputSettings::JpegXl(JpegXlOptions::default())),
    ));
    assert_eq!(&output.bytes[..2], &[0xff, 0x0a], "raw codestream");
    assert!(find(&output.bytes, b"Exif").is_none());
    assert!(find(&output.bytes, b"xap/1.0").is_none());
}

// ---------------------------------------------------------------------------
// JPEG.

/// Ultra HDR / Apple gain-map JPEGs: the MPF secondary image (the gain map)
/// and its XMP are ignored and the SDR base image is read; the report does
/// not say that a gain map existed. Documented as "MPF secondary images
/// are not read" in the supported matrix, so (B), but nothing tells the
/// caller. Not an endorsement.
#[test]
fn jpeg_gain_maps_are_ignored_and_the_base_image_is_read_today() {
    for name in ["apple_gainmap_new.jpg", "seine_sdr_gainmap_srgb.jpg"] {
        let bytes = read(&format!("{AVIF_DATA}{name}"));
        assert!(find(&bytes, b"MPF\0").is_some(), "{name} has an MPF index");
        accepted(transcode(&bytes, ImageFormat::Jpeg, &options(RENDERED)));
    }
}

/// RIFF chunk tags of a WebP file.
fn webp_chunks(bytes: &[u8]) -> Vec<[u8; 4]> {
    assert_eq!(&bytes[8..12], b"WEBP");
    let mut chunks = Vec::new();
    let mut at = 12;
    while at + 8 <= bytes.len() {
        chunks.push(bytes[at..at + 4].try_into().unwrap());
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        at += 8 + size.next_multiple_of(2);
    }
    chunks
}

/// IPTC (APP13 `Photoshop 3.0` in `seine_sdr_gainmap_srgb.jpg`) and a
/// `COM` segment (`apple_gainmap_new.jpg`) are not read and do not reach
/// the output, whose chunks are the image and the engine's sRGB `ICCP`
/// only. Neither kind is named in the supported matrix. Not an endorsement.
#[test]
fn jpeg_iptc_and_comments_are_dropped_today() {
    for (name, marker) in [
        ("seine_sdr_gainmap_srgb.jpg", &b"Photoshop 3.0\0"[..]),
        ("apple_gainmap_new.jpg", &b"\xff\xfe"[..]),
    ] {
        let bytes = read(&format!("{AVIF_DATA}{name}"));
        assert!(find(&bytes, marker).is_some(), "{name}");
        let output = accepted(transcode(&bytes, ImageFormat::Jpeg, &options(RENDERED)));
        for chunk in webp_chunks(&output.bytes) {
            assert!(
                matches!(&chunk, b"VP8X" | b"ICCP" | b"VP8 " | b"VP8L" | b"ALPH"),
                "{name}: {chunk:?}"
            );
        }
        assert!(find(&output.bytes, b"8BIM").is_none(), "{name}");
    }
}

/// Sixteen bytes inside the entropy-coded scan of a real photograph
/// inverted: the file decodes without an error. The adapter's
/// `fail_on_warning` turns every libjpeg warning (missing EOI, truncation,
/// marker damage) into `MalformedInput`, but Huffman-coded garbage that
/// still parses raises no warning, so there is nothing to turn into an
/// error. As for WebP, the format cannot detect it and the engine swallows
/// nothing; nothing tells the caller either. Not an endorsement.
#[test]
fn corrupted_jpeg_scan_data_decodes_without_an_error_today() {
    let mut bytes = read("tests/fixtures/decoder-work/paris-420.jpg");
    let sos = find(&bytes, &[0xff, 0xda]).unwrap();
    let header = usize::from(u16::from_be_bytes([bytes[sos + 2], bytes[sos + 3]]));
    let scan = sos + 2 + header;
    let middle = scan + (bytes.len() - 2 - scan) / 2;
    for byte in &mut bytes[middle..middle + 16] {
        *byte ^= 0x5a;
    }
    accepted(transcode(&bytes, ImageFormat::Jpeg, &options(ASSUME)));
}

/// `sample.jpg` with its JFIF density patched from 1:1 to 2:1 (byte 15, the
/// low byte of `Xdensity`, units 0 = aspect ratio only): the pixel aspect
/// ratio is ignored. The display size stays the stored pixel size, and no
/// field reports the ratio. Not an endorsement.
#[test]
fn jpeg_pixel_aspect_ratio_is_ignored_today() {
    let mut bytes = read("tests/fixtures/sample.jpg");
    assert_eq!(&bytes[6..11], b"JFIF\0");
    assert_eq!(&bytes[13..18], &[0, 0, 1, 0, 1], "units 0, density 1:1");
    bytes[15] = 2;
    let metadata = inspect(&bytes, ImageFormat::Jpeg, &InspectionLimits::default()).unwrap();
    assert_eq!(
        (metadata.width, metadata.height),
        (metadata.stored_width, metadata.stored_height)
    );
    accepted(transcode(&bytes, ImageFormat::Jpeg, &options(ASSUME)));
}

// ---------------------------------------------------------------------------
// Corruption that the codec cannot detect, and truncation that it does.

/// Sixteen bytes in the middle of a lossy and a lossless WebP inverted:
/// both decode without an error. VP8 and VP8L have no checksum, so the
/// decoder cannot notice; nothing is swallowed by the engine, but nothing
/// tells the caller either. Truncation, by contrast, is an error
/// (`truncated_inputs_are_malformed`). Not an endorsement.
#[test]
fn corrupted_webp_payload_decodes_without_an_error_today() {
    for name in [
        "tests/fixtures/webp/reference-lossy.webp",
        "tests/fixtures/decoder-work/paris-o5-lossless.webp",
    ] {
        let mut bytes = read(name);
        let middle = bytes.len() / 2;
        for byte in &mut bytes[middle..middle + 16] {
            *byte ^= 0x5a;
        }
        accepted(transcode(&bytes, ImageFormat::WebP, &options(ASSUME)));
    }
}

/// Truncated JPEG XL and WebP files are `MalformedInput`, not a partial
/// image: libjxl-rs needs `FULL_IMAGE` and `SUCCESS`. (JPEG:
/// `supported_matrix::jpeg_truncated_is_malformed`; AVIF below.)
#[test]
fn truncated_inputs_are_malformed() {
    let jxl = read("tests/fixtures/jxl-lossless/rgb-300x260.jxl");
    for cut in [jxl.len() - 1, jxl.len() / 2] {
        refused(
            transcode(&jxl[..cut], ImageFormat::JpegXl, &options(RENDERED)),
            ProcessingErrorKind::MalformedInput,
        );
    }
    for name in [
        "tests/fixtures/webp/reference-lossy.webp",
        "tests/fixtures/decoder-work/paris-o5-lossless.webp",
    ] {
        let webp = read(name);
        refused(
            transcode(&webp[..webp.len() - 1], ImageFormat::WebP, &options(ASSUME)),
            ProcessingErrorKind::MalformedInput,
        );
    }
}

// ---------------------------------------------------------------------------
// Options that are accepted but have no (distinct) effect.

/// Until 2026-11-15 `WebpOptions::Lossy` took a `speed` 1–10 mapped onto
/// libwebp's method 0–6 with `(6 * (10 - speed) + 4) / 9`, so speeds 2 and
/// 3, 5 and 6, 8 and 9 gave the same bytes (audit row O8; this test was
/// `webp_lossy_speeds_collapse_in_pairs_today`). Owner decision of
/// 2026-11-15 (ADR-0043 D4): the encoder's own scale, libwebp's `method`,
/// passed unchanged, so every value of it selects its own method and no
/// two give the same bytes here.
#[test]
fn webp_lossy_methods_are_libwebps_own_and_distinct() {
    let jpeg = read("tests/fixtures/decoder-work/paris-420.jpg");
    let encode = |method| {
        accepted(transcode(
            &jpeg,
            ImageFormat::Jpeg,
            &options(ASSUME)
                .with_output(OutputSettings::WebP(WebpOptions::Lossy(
                    WebpLossy::default().with_quality(75.0).with_method(method),
                )))
                .with_geometry(OutputGeometry::Exact {
                    width: 200,
                    height: 133,
                }),
        ))
        .bytes
    };
    let bytes: Vec<Vec<u8>> = (0..=WebpOptions::MAX_METHOD).map(encode).collect();
    for (first, a) in bytes.iter().enumerate() {
        for (second, b) in bytes.iter().enumerate().skip(first + 1) {
            assert_ne!(a, b, "methods {first} and {second}");
        }
    }
    assert_eq!(bytes[usize::from(WebpOptions::DEFAULT_METHOD)], encode(4));
}

/// `Engine::transcode_batch` replaces both thread counts with 1 (documented
/// on `BatchItem::options`, and the report says 1). Until 2026-11-15 a value
/// that `transcode` rejects as `InvalidOptions` (above 256) was accepted and
/// discarded in a batch (audit row Q5). Owner decision of 2026-11-15
/// (ADR-0042): the batch refuses it as `transcode` does, with the same
/// message and no reason; a valid count is still replaced and reported.
#[test]
fn batch_refuses_thread_counts_that_transcode_rejects() {
    // "transform and encoder threads must be between 0 and 256" until
    // 2026-11-16, when 0 stopped being a count (`Threads`).
    const THREADS: &str = "a thread count must be at most 256";
    let jpeg = read("tests/fixtures/sample.jpg");
    for (transform_threads, encoder_threads) in [(1000, 1), (1, 1000), (257, 257)] {
        let item = BatchItem::new(
            &jpeg,
            ImageFormat::Jpeg,
            options(ASSUME)
                .with_transform_threads(
                    std::num::NonZeroUsize::new(transform_threads)
                        .map_or(Threads::Automatic, Threads::Count),
                )
                .with_encoder_threads(
                    std::num::NonZeroUsize::new(encoder_threads)
                        .map_or(Threads::Automatic, Threads::Count),
                ),
        );
        let single = refused(
            transcode(&jpeg, ImageFormat::Jpeg, &item.options().clone()),
            ProcessingErrorKind::InvalidOptions,
        );
        let results = Engine::new(Threads::ONE).unwrap().transcode_batch(&[item]);
        let Err(batched) = &results[0] else {
            panic!("{transform_threads}/{encoder_threads}: accepted in a batch")
        };
        for error in [&single, batched] {
            assert_eq!(error.kind(), ProcessingErrorKind::InvalidOptions);
            assert!(error.to_string().starts_with(THREADS), "{error}");
            assert_eq!(error.refusal_reason(), None);
        }
        // `Engine::new` validates its worker count the same way (since
        // 2026-11-16; before, it clamped a count above 256 silently).
        let engine = Engine::new(Threads::Count(
            std::num::NonZeroUsize::new(transform_threads.max(encoder_threads)).unwrap(),
        ))
        .unwrap_err();
        assert_eq!(engine.kind(), ProcessingErrorKind::InvalidOptions);
        assert!(engine.to_string().starts_with(THREADS), "{engine}");
    }
    // A count `transcode` accepts is replaced by 1, as documented.
    let item = BatchItem::new(
        &jpeg,
        ImageFormat::Jpeg,
        options(ASSUME)
            .with_transform_threads(Threads::Count(std::num::NonZeroUsize::new(256).unwrap())),
    );
    let results = Engine::new(Threads::ONE).unwrap().transcode_batch(&[item]);
    let output = results[0].as_ref().expect("a valid count is accepted");
    assert_eq!(
        (
            output.report.transform_threads,
            output.report.encoder_threads
        ),
        (1, 1)
    );
}

/// A WebP encoder thread count above two has no further effect: libwebp's
/// thread level is a switch that adds one thread (audit row Q10, ADR-0030
/// amendment of 2026-12-03). The count is a ceiling, as for AVIF; the file
/// is the same and the report says two, so nothing is lost silently.
#[test]
fn webp_encoder_thread_counts_above_two_are_capped_and_reported() {
    let jpeg = read("tests/fixtures/sample.jpg");
    let count = |threads| Threads::Count(std::num::NonZeroUsize::new(threads).unwrap());
    let two = accepted(transcode(
        &jpeg,
        ImageFormat::Jpeg,
        &options(ASSUME).with_encoder_threads(count(2)),
    ));
    assert_eq!(two.report.encoder_threads, 2);
    for threads in [3, 64, 256] {
        let more = accepted(transcode(
            &jpeg,
            ImageFormat::Jpeg,
            &options(ASSUME).with_encoder_threads(count(threads)),
        ));
        assert_eq!(more.report.encoder_threads, 2, "{threads}");
        assert_eq!(more.bytes, two.bytes, "{threads}");
    }
}

/// An AVIF backend that records what it is asked for and returns the rows.
struct AvifRecorder(std::sync::Mutex<Vec<EncodeRequest>>);

struct Rows(Vec<u8>);

impl EncoderBackend for AvifRecorder {
    fn format(&self) -> OutputFormat {
        OutputFormat::Avif
    }
    fn name(&self) -> &'static str {
        "avif-recorder"
    }
    fn row_depths(&self) -> &'static [u8] {
        &[8, 10]
    }
    fn begin(&self, request: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        self.0.lock().unwrap().push(request.clone());
        Ok(Box::new(Rows(Vec::new())))
    }
}

impl RowEncoder for Rows {
    fn write_row(&mut self, _: u32, rgba: &[u8]) -> Result<(), EncodeError> {
        self.0.extend_from_slice(rgba);
        Ok(())
    }
    fn write_row_u16(&mut self, _: u32, rgba: &[u16]) -> Result<(), EncodeError> {
        self.0
            .extend(rgba.iter().flat_map(|sample| sample.to_le_bytes()));
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        Ok(EncodedImage::new(OutputFormat::Avif, self.0, 0, false))
    }
}

/// An external backend receives every encoder setting in its
/// `EncodeRequest` and validates it on its own scale. Until 2026-11-15 the
/// AVIF depth was not part of the request and was refused when nondefault
/// (audit row Q2; this test was
/// `external_backends_refuse_settings_the_request_does_not_carry`); since
/// the owner decision of that day it is the AVIF settings' depth (in
/// `EncodeRequest::output` since 2026-11-16), beside
/// the quality, alpha quality, speed and chroma layout. Since the depth
/// decision of the same day (ADR-0021 amendment) the resolved depth is
/// `EncodeRequest::depth` and the rows arrive at it: an explicit 10 from an
/// 8-bit JPEG gives this backend, which admits 8 and 10, 10-bit rows.
#[test]
fn external_backends_receive_every_encoder_setting() {
    let jpeg = read("tests/fixtures/sample.jpg");
    let avif = AvifOptions::default()
        .with_quality(42)
        .with_alpha_quality(17)
        .with_speed(3)
        .with_depth(BitDepth::Exact(10))
        .with_chroma(ChromaSubsampling::Yuv420);
    let backend = AvifRecorder(std::sync::Mutex::default());
    let output = accepted(transcode_with(
        &jpeg,
        ImageFormat::Jpeg,
        &options(ASSUME).with_output(OutputSettings::Avif(avif.clone())),
        &backend,
    ));
    assert_eq!(output.report.encoder_backend, "avif-recorder");
    let request = backend.0.lock().unwrap()[0].clone();
    // Only the selected output's settings (since 2026-11-16; before, the
    // request also carried the WebP and JPEG XL settings at their
    // defaults).
    assert_eq!(request.output, OutputSettings::Avif(avif));
    assert_eq!(request.depth, 10);
    assert_eq!(output.bytes.len(), 2 * 4 * 6 * 4);
    assert!(
        output
            .bytes
            .chunks(8)
            .all(|pixel| u16::from_le_bytes([pixel[6], pixel[7]]) == 1023),
        "opaque at 10 bits"
    );
    assert_eq!(request.threads, 1);
}

/// Recipe settings that would have no effect are refused before decoding with
/// `InvalidOptions` (ADR-0042, issue #493, audit row Q11): `Crop::focus` on
/// non-aspect crops, `quality_for` keys matching no expanded target pixel
/// width, `Layout::densities` on `Layout::widths`, `Layout::Css` densities
/// outside `1..=4`, and `EncoderOverrides` for formats no variant emits.
#[test]
fn recipe_refuses_noop_settings_before_decoding() {
    use ferrisma::recipe::{Crop, Focus, Format, Layout, Quality, Recipe, Source};

    let engine = Engine::new(Threads::ONE).unwrap();
    let bogus = Source::bytes(b"not an image", ImageFormat::Jpeg);

    for recipe in [
        Recipe::new()
            .variant(Crop::rect(0, 0, 100, 100).focus(Focus::Point { x: 0.9, y: 0.9 }))
            .widths([64])
            .formats([Format::WebP]),
        Recipe::new()
            .variant(Crop::full().focus(Focus::Center))
            .widths([64])
            .formats([Format::WebP]),
        Recipe::new()
            .variant(Crop::full())
            .layout(Layout::css(480).densities([2]))
            .formats([Format::WebP])
            .quality_for(480, Quality::Lossless),
        Recipe::new()
            .variant(Crop::full())
            .layout(Layout::widths([320]).densities([1, 2]))
            .formats([Format::WebP]),
        Recipe::new()
            .variant(Crop::full())
            .layout(Layout::css(480).densities([5]))
            .formats([Format::WebP]),
        Recipe::new()
            .variant(Crop::full())
            .widths([64])
            .formats([Format::WebP])
            .with_avif_options(AvifOptions::default()),
    ] {
        let err = engine
            .run(bogus.clone(), &recipe)
            .expect_err("no-op recipe setting must be refused");
        assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions, "{err}");
        assert_eq!(err.refusal_reason(), None);
    }
}

/// Recipe file/sink I/O failures must be reported under `ProcessingErrorKind::Io`
/// with the underlying `std::io::Error` preserved via `Error::source()` rather
/// than misclassified as `InvalidOptions`, `MalformedInput`, or `EncodeFailed`
/// (ADR-0042 D3, issue #494).
#[test]
fn recipe_io_failures_report_io_kind_with_source() {
    use ferrisma::recipe::{Crop, Format, Recipe, Sink, Source};
    use std::error::Error as _;
    use std::io;

    struct AlwaysFailWrite;
    impl io::Write for AlwaysFailWrite {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "sink broken"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe = Recipe::new()
        .variant(Crop::full())
        .widths([32])
        .formats([Format::WebP])
        .with_profile_policy(ASSUME);

    let missing = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("silent-drops-missing-{}.jpg", std::process::id()));
    let open_err = engine.run(Source::path(&missing), &recipe).unwrap_err();
    assert_eq!(open_err.kind(), ProcessingErrorKind::Io, "{open_err}");
    assert_eq!(open_err.refusal_reason(), None);
    assert_eq!(
        open_err
            .source()
            .and_then(|source| source.downcast_ref::<io::Error>())
            .map(io::Error::kind),
        Some(io::ErrorKind::NotFound)
    );

    let sample = read("tests/fixtures/sample.jpg");
    let mut writer = AlwaysFailWrite;
    let mut sinks = [Sink::Writer(&mut writer)];
    let write_err = engine
        .run_into(
            Source::bytes(&sample, ImageFormat::Jpeg),
            &recipe,
            &mut sinks,
        )
        .unwrap_err();
    assert_eq!(write_err.kind(), ProcessingErrorKind::Io, "{write_err}");
    assert_eq!(write_err.refusal_reason(), None);
    assert_eq!(
        write_err
            .source()
            .and_then(|source| source.downcast_ref::<io::Error>())
            .map(io::Error::kind),
        Some(io::ErrorKind::BrokenPipe)
    );
}

// ---------------------------------------------------------------------------
// AVIF.

#[cfg(feature = "avif-read")]
/// Rename property `index` (one-based in `ipco`) to `xyzw` and mark every
/// association to it essential (version-0 `ipma` with small indices).
fn mark_unknown_essential(mut bytes: Vec<u8>, index: usize) -> Vec<u8> {
    let ipco = find(&bytes, b"ipco").unwrap();
    let size = u32::from_be_bytes(bytes[ipco - 4..ipco].try_into().unwrap()) as usize;
    let mut at = ipco + 4;
    for _ in 1..index {
        at += u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    }
    assert!(at < ipco - 4 + size);
    bytes[at + 4..at + 8].copy_from_slice(b"xyzw");
    let ipma = find(&bytes, b"ipma").unwrap() + 4;
    assert!(bytes[ipma] == 0 && bytes[ipma + 3] & 1 == 0);
    let entries = u32::from_be_bytes(bytes[ipma + 4..ipma + 8].try_into().unwrap());
    let mut at = ipma + 8;
    let mut marked = 0;
    for _ in 0..entries {
        let count = usize::from(bytes[at + 2]);
        for association in &mut bytes[at + 3..at + 3 + count] {
            if usize::from(*association & 0x7f) == index {
                *association |= 0x80;
                marked += 1;
            }
        }
        at += 3 + count;
    }
    assert!(marked > 0);
    bytes
}

/// An unknown essential property on any item the reader consumes refuses
/// the file, as on the primary item. Before 2026-11-15 libavif skipped the
/// alpha item (`hasUnsupportedEssentialProperty` in `read.c`) and the image
/// came out opaque without an error; a grid cell made libavif fail the grid,
/// which surfaced as `MalformedInput`.
#[cfg(feature = "avif-read")]
#[track_caller]
fn assert_refused_as_essential(bytes: &[u8]) {
    let error = refused(
        transcode(bytes, ImageFormat::Avif, &options(ASSUME)),
        ProcessingErrorKind::UnsupportedInput,
    );
    assert_eq!(
        error.refusal_reason(),
        Some(RefusalReason::UnsupportedEssentialProperty),
        "{error}"
    );
}

/// libavif's `abc_color_irot_alpha_irot.avif`, whose alpha item has its own
/// `pixi` (property 6; the color item uses property 2): that property
/// renamed to an unknown type and marked essential.
#[cfg(feature = "avif-read")]
#[test]
fn avif_alpha_item_with_an_unknown_essential_property_is_refused() {
    let original = read(&format!("{AVIF_DATA}abc_color_irot_alpha_irot.avif"));
    let output = accepted(transcode(&original, ImageFormat::Avif, &options(ASSUME)));
    assert!(webp_has_alpha(&output), "the unpatched file keeps alpha");
    assert_refused_as_essential(&mark_unknown_essential(original, 6));
}

/// libavif's `sofa_grid1x5_420.avif`: the five grid cells share an `ispe`
/// (property 4) that the grid item itself does not use; renamed to an
/// unknown type and marked essential, it refuses the file.
#[cfg(feature = "avif-read")]
#[test]
fn avif_grid_cell_with_an_unknown_essential_property_is_refused() {
    let original = read(&format!("{AVIF_DATA}sofa_grid1x5_420.avif"));
    accepted(transcode(&original, ImageFormat::Avif, &options(ASSUME)));
    assert_refused_as_essential(&mark_unknown_essential(original, 4));
}

/// An item the reader never decodes is no reason to refuse:
/// `abc_color_irot_alpha_irot.avif` with the alpha item's `auxC` type
/// changed from `…auxiliary:alpha` to `…auxiliary:alphx` (an auxiliary
/// image of unknown kind, which libavif does not read) and that item's own
/// `pixi` (property 6) renamed and marked essential: the color image is
/// still read.
#[cfg(feature = "avif-read")]
#[test]
fn avif_unknown_essential_property_on_an_unused_item_is_not_a_refusal() {
    let mut bytes = read(&format!("{AVIF_DATA}abc_color_irot_alpha_irot.avif"));
    let urn = find(&bytes, b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha").unwrap();
    bytes[urn + 42] = b'x';
    let output = accepted(transcode(
        &mark_unknown_essential(bytes, 6),
        ImageFormat::Avif,
        &options(ASSUME),
    ));
    assert!(!webp_has_alpha(&output));
}

/// Non-essential properties the parser does not know (`1234`, `abcd` and a
/// `uuid` box in libavif's `circle_custom_properties.avif`) are ignored, as
/// ISO/IEC 23008-12 allows; nothing reports that they existed. The same
/// path ignores `pasp` (pixel aspect ratio), for which the repository has
/// no fixture. Not an endorsement.
#[cfg(feature = "avif-read")]
#[test]
fn avif_non_essential_unknown_properties_are_ignored_today() {
    let output = accepted(transcode(
        &read(&format!("{AVIF_DATA}circle_custom_properties.avif")),
        ImageFormat::Avif,
        &options(ASSUME),
    ));
    assert!(webp_has_alpha(&output));
}

/// libavif's `weld_sato_12B_8B_q0.avif`: the primary item is a 12-bit image;
/// an alternative `sato` (sample transform) item would reconstruct 16 bits
/// from it and an 8-bit residual. The engine reads the 12-bit primary
/// (libavif without its experimental sample-transform support) and, like
/// every input, hands 8-bit rows to the encoder; nothing reports that a
/// higher-precision alternative existed. Not an endorsement.
#[cfg(feature = "avif-read")]
#[test]
fn avif_sample_transform_alternative_is_ignored_today() {
    let bytes = read(&format!("{AVIF_DATA}weld_sato_12B_8B_q0.avif"));
    assert!(find(&bytes, b"satoSampleTransform").is_some());
    accepted(transcode(&bytes, ImageFormat::Avif, &options(ASSUME)));
}

/// Truncated AVIF is `MalformedInput`, not a partial image.
#[cfg(feature = "avif-read")]
#[test]
fn truncated_avif_is_malformed() {
    let bytes = read(&format!("{AVIF_DATA}paris_icc_exif_xmp.avif"));
    for cut in [bytes.len() - 1, bytes.len() / 2] {
        refused(
            transcode(&bytes[..cut], ImageFormat::Avif, &options(RENDERED)),
            ProcessingErrorKind::MalformedInput,
        );
    }
}

// ---------------------------------------------------------------------------
// The command line.

/// Until 2026-11-15 the CLI applied flags in order and a later flag of the
/// same kind silently replaced an earlier one (only `--avif-depth` was
/// refused when repeated), so `--use-rendered-icc --assume-srgb` or two
/// `--transform-threads=` values succeeded with the last one (audit row
/// Q7). Owner decision of 2026-11-15 (ADR-0042): a repeated flag and a
/// pair of contradictory flags are errors that name the flags, before any
/// input is read; the binary exits with status 2 (a usage error, since
/// 2026-11-16; status 1 before).
#[cfg(feature = "cli")]
#[test]
fn cli_refuses_repeated_and_contradictory_flags() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let out = dir.join(format!("silent-drops-{}.webp", std::process::id()));
    let run = |input: &str, flags: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_ferrisma"))
            .arg(format!("{ROOT}/{input}"))
            .arg(&out)
            .args(["6", "4"])
            .args(flags)
            .output()
            .unwrap()
    };
    for (input, flags, message) in [
        (
            "tests/fixtures/sample.jxl",
            &[
                "--use-rendered-icc",
                "--transform-threads=4",
                "--transform-threads=1",
            ][..],
            "--transform-threads may only be given once",
        ),
        (
            "tests/fixtures/sample.jpg",
            &["--use-rendered-icc", "--assume-srgb"],
            "--assume-srgb and --use-rendered-icc are mutually exclusive",
        ),
    ] {
        let result = run(input, flags);
        assert_eq!(result.status.code(), Some(2), "{flags:?}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        // One `error: <message>` line (since 2026-11-16; Rust's `Error: `
        // and the message's `Debug` before).
        assert_eq!(stderr, format!("error: {message}\n"), "{flags:?}");
        assert!(
            result.stdout.is_empty(),
            "{flags:?}: nothing was transcoded"
        );
    }
    // Each flag once still works.
    let result = run(
        "tests/fixtures/sample.jxl",
        &["--use-rendered-icc", "--transform-threads=1"],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        String::from_utf8_lossy(&result.stdout).contains(" transform_threads=1 "),
        "one flag each"
    );
    let _ = std::fs::remove_file(out);
}
