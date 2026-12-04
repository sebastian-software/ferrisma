#![cfg(all(feature = "jpeg-read", feature = "webp-read", feature = "webp-write"))]

use ferrisma::pipeline::{
    Crop, DecodeScaling, ImageFormat, InputProfilePolicy, InspectionLimits, Output, OutputFormat,
    OutputGeometry, OutputSettings, ProcessingErrorKind, ResizeFit, ResizeOptions, Threads,
    TransformOptions, WorkCount, inspect, transcode,
};

const ROTATED: &[u8] = include_bytes!("fixtures/orientation/jpeg-6.jpg");
const ODD: &[u8] = include_bytes!("fixtures/sample.jpg");
const PROGRESSIVE: &[u8] = include_bytes!("fixtures/orientation/jpeg-progressive.jpg");

fn exact(width: u32, height: u32) -> OutputGeometry {
    OutputGeometry::Exact { width, height }
}

fn options(geometry: OutputGeometry) -> TransformOptions {
    TransformOptions::new(geometry)
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_transform_threads(Threads::ONE)
}

fn jpeg(bytes: &[u8], options: &TransformOptions) -> Output {
    transcode(bytes, ImageFormat::Jpeg, options).unwrap()
}

#[test]
fn half_decode_uses_original_upright_geometry_and_entropy_count() {
    let geometry = OutputGeometry::Resize(ResizeOptions::default().with_width(4));
    let opts = options(geometry);
    let full = jpeg(ROTATED, &opts);
    let output = jpeg(ROTATED, &opts.with_decode_scaling(DecodeScaling::JpegHalf));
    let work = &output.report.decoder_work;
    assert_eq!(work.decode_scaling_requested, DecodeScaling::JpegHalf);
    assert_eq!(work.decode_scaling_achieved, DecodeScaling::JpegHalf);
    assert_eq!(work.crop, Crop::new(0, 0, 16, 24));
    assert_eq!(work.requested, Crop::new(0, 0, 8, 12));
    assert_eq!(work.codec_request, Crop::new(0, 0, 12, 8));
    assert_eq!(work.codec_output, work.codec_request);
    assert_eq!(work.entropy_rows, WorkCount::Exact(16));
    assert_eq!(work.delivered_rows, 12);
    assert_eq!(
        full.report.decoder_work.decode_scaling_requested,
        DecodeScaling::FullResolution
    );
    assert_eq!(
        full.report.decoder_work.decode_scaling_achieved,
        DecodeScaling::FullResolution
    );
    assert_eq!(full.report.decoder_work.crop, work.crop);
    assert_eq!(full.report.decoder_work.requested, work.crop);
    assert_eq!(full.report.color_signal, output.report.color_signal);

    let input = inspect(ROTATED, ImageFormat::Jpeg, &InspectionLimits::default()).unwrap();
    assert_eq!((input.width, input.height), (16, 24));
    let thumbnail = inspect(
        &output.bytes,
        ImageFormat::WebP,
        &InspectionLimits::default(),
    )
    .unwrap();
    assert_eq!((thumbnail.width, thumbnail.height), (4, 6));
}

#[test]
fn ineligible_jpeg_requests_use_the_unchanged_full_decode() {
    let cover = OutputGeometry::Resize(
        ResizeOptions::default()
            .with_width(4)
            .with_height(4)
            .with_fit(ResizeFit::Cover),
    );
    let opts = options(exact(4, 6));
    for (bytes, opts) in [
        (ROTATED, opts.clone().with_geometry(exact(5, 6))),
        (ROTATED, opts.clone().with_geometry(exact(4, 7))),
        (ROTATED, opts.clone().with_geometry(cover)),
        (ROTATED, opts.with_crop(Some(Crop::new(1, 1, 8, 10)))),
        (ODD, options(exact(1, 1))),
        (PROGRESSIVE, options(exact(4, 6))),
    ] {
        let full = jpeg(bytes, &opts);
        let output = jpeg(bytes, &opts.with_decode_scaling(DecodeScaling::JpegHalf));
        let mut expected = full.report.decoder_work;
        expected.decode_scaling_requested = DecodeScaling::JpegHalf;
        assert_eq!(output.report.decoder_work, expected);
        assert_eq!(output.bytes, full.bytes);
    }
}

#[test]
fn half_decode_rejects_a_truncated_jpeg() {
    let opts = options(exact(4, 6)).with_decode_scaling(DecodeScaling::JpegHalf);
    let bytes = ROTATED.strip_suffix(&[0xff, 0xd9]).unwrap();
    let error = transcode(bytes, ImageFormat::Jpeg, &opts).unwrap_err();
    assert_eq!(error.kind(), ProcessingErrorKind::MalformedInput);
}

#[test]
fn other_decoders_report_full_resolution_when_jpeg_half_is_requested() {
    let source = include_bytes!("fixtures/decoder-work/paris-o5-lossless.webp");
    let opts = options(exact(4, 6));
    let full = transcode(source, ImageFormat::WebP, &opts).unwrap();
    let output = transcode(
        source,
        ImageFormat::WebP,
        &opts.with_decode_scaling(DecodeScaling::JpegHalf),
    )
    .unwrap();
    let mut expected = full.report.decoder_work;
    expected.decode_scaling_requested = DecodeScaling::JpegHalf;
    assert_eq!(output.report.decoder_work, expected);
    assert_eq!(output.bytes, full.bytes);
}

#[test]
fn half_decode_keeps_the_original_input_limit_and_managed_budget() {
    let opts = options(exact(4, 6)).with_decode_scaling(DecodeScaling::JpegHalf);
    let error = transcode(
        ROTATED,
        ImageFormat::Jpeg,
        &opts.clone().with_max_input_pixels(16 * 24 - 1),
    )
    .unwrap_err();
    assert_eq!(error.kind(), ProcessingErrorKind::InputLimitExceeded);
    assert_eq!(
        jpeg(ROTATED, &opts.clone().with_max_input_pixels(16 * 24))
            .report
            .decoder_work
            .decode_scaling_achieved,
        DecodeScaling::JpegHalf
    );

    let error = transcode(ROTATED, ImageFormat::Jpeg, &opts.with_max_managed_bytes(1)).unwrap_err();
    assert_eq!(error.kind(), ProcessingErrorKind::ResourceExhausted);
}
