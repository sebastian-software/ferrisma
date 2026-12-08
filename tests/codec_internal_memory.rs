//! Integration tests for codec-internal memory reporting (ADR-0004, issue #48).
//!
//! Verifies that every supported decoder (JPEG baseline/progressive, WebP
//! lossy/lossless, JPEG XL, AVIF dav1d/libaom) and every built-in encoder
//! (WebP lossy/lossless, JPEG XL lossy/lossless, AVIF libavif/aom) reports a
//! deterministic, non-zero, unenforced [`CodecMemoryEstimate`] distinct from
//! engine-managed allocations (`peak_managed_bytes`), while external encoder
//! backends report [`CodecMemoryEstimate::Opaque`].
#![cfg(any(
    feature = "jpeg-read",
    feature = "webp-read",
    feature = "jpeg-xl-read",
    feature = "avif-read"
))]
#![allow(dead_code, unused_imports)]

use std::num::NonZeroUsize;

use ferrisma::pipeline::{
    AvifDecoder, AvifOptions, BitDepth, ChromaSubsampling, CodecMemoryEstimate, Crop, EncodeError,
    EncodeRequest, EncodedImage, EncoderBackend, Engine, ImageFormat, InputProfilePolicy,
    JpegXlLossless, JpegXlLossy, JpegXlOptions, OutputFormat, OutputGeometry, OutputSettings,
    RowEncoder, Threads, TransformOptions, WebpLossless, WebpLossy, WebpOptions, transcode,
    transcode_with,
};

/// Minimal external backend that discards rows without modeling internal memory.
struct ExternalDiscard;
struct ExternalDiscardRows;

impl EncoderBackend for ExternalDiscard {
    fn format(&self) -> OutputFormat {
        OutputFormat::WebP
    }
    fn name(&self) -> &'static str {
        "external-discard"
    }
    fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        Ok(Box::new(ExternalDiscardRows))
    }
}

impl RowEncoder for ExternalDiscardRows {
    fn write_row(&mut self, _: u32, _: &[u8]) -> Result<(), EncodeError> {
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        Ok(EncodedImage::new(OutputFormat::WebP, Vec::new(), 0, true))
    }
}

fn exact_options(width: u32, height: u32, output: OutputSettings) -> TransformOptions {
    TransformOptions::new(OutputGeometry::Exact { width, height })
        .with_output(output)
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_transform_threads(Threads::ONE)
        .with_encoder_threads(Threads::ONE)
}

#[cfg(feature = "jpeg-read")]
#[test]
fn jpeg_baseline_and_progressive_decoders_report_distinct_estimates_and_external_backend_is_opaque()
{
    let baseline = include_bytes!("fixtures/decoder-work/paris-420.jpg");
    let progressive = include_bytes!("fixtures/orientation/jpeg-progressive.jpg");
    let opts = exact_options(8, 8, OutputSettings::default_for(OutputFormat::WebP));

    let base_a = transcode_with(baseline, ImageFormat::Jpeg, &opts, &ExternalDiscard).unwrap();
    let base_b = transcode_with(baseline, ImageFormat::Jpeg, &opts, &ExternalDiscard).unwrap();
    assert_eq!(
        base_a.report.decoder_internal_memory, base_b.report.decoder_internal_memory,
        "estimates must be deterministic"
    );
    assert!(base_a.report.opaque_decoder_memory);
    assert_eq!(
        base_a.report.decoder_internal_memory.basis(),
        Some("jpeg-baseline-imcu-strip")
    );
    assert!(
        base_a
            .report
            .decoder_internal_memory
            .estimated_bytes()
            .unwrap()
            > 0
    );

    // External backend must explicitly report Opaque instead of guessing.
    assert!(base_a.report.opaque_encoder_memory);
    assert_eq!(
        base_a.report.encoder_internal_memory,
        CodecMemoryEstimate::Opaque {
            note: "external-encoder-backend",
        }
    );
    assert!(base_a.report.encoder_internal_memory.is_opaque());
    assert_eq!(
        base_a.report.encoder_internal_memory.estimated_bytes(),
        None
    );

    let prog = transcode_with(progressive, ImageFormat::Jpeg, &opts, &ExternalDiscard).unwrap();
    assert_eq!(
        prog.report.decoder_internal_memory.basis(),
        Some("jpeg-progressive-coeff-frame")
    );
    assert!(
        prog.report
            .decoder_internal_memory
            .estimated_bytes()
            .unwrap()
            > 0
    );
}

#[cfg(feature = "webp-read")]
#[test]
fn webp_decoder_reports_lossy_strip_versus_lossless_full_frame_unbounded_by_crop() {
    let lossy = include_bytes!("fixtures/decoder-work/paris-o5-lossy.webp");
    let lossless = include_bytes!("fixtures/decoder-work/paris-o5-lossless.webp");
    let full_opts = exact_options(16, 16, OutputSettings::default_for(OutputFormat::WebP));
    let crop_opts = full_opts.clone().with_crop(Some(Crop::new(4, 4, 16, 16)));

    let lossy_out = transcode_with(lossy, ImageFormat::WebP, &full_opts, &ExternalDiscard).unwrap();
    let lossless_full =
        transcode_with(lossless, ImageFormat::WebP, &full_opts, &ExternalDiscard).unwrap();
    let lossless_crop =
        transcode_with(lossless, ImageFormat::WebP, &crop_opts, &ExternalDiscard).unwrap();

    assert_eq!(
        lossy_out.report.decoder_internal_memory.basis(),
        Some("webp-lossy-vp8-strip")
    );
    assert_eq!(
        lossless_full.report.decoder_internal_memory.basis(),
        Some("webp-lossless-vp8l-frame")
    );
    assert!(
        lossless_full
            .report
            .decoder_internal_memory
            .estimated_bytes()
            .unwrap()
            > lossy_out
                .report
                .decoder_internal_memory
                .estimated_bytes()
                .unwrap()
    );
    // VP8L internal reconstruction is unbounded by crop, while engine-managed
    // memory responds to the smaller crop.
    assert_eq!(
        lossless_full.report.decoder_internal_memory,
        lossless_crop.report.decoder_internal_memory
    );
    assert!(lossless_crop.report.peak_managed_bytes < lossless_full.report.peak_managed_bytes);
}

#[cfg(all(feature = "jpeg-xl-read", feature = "webp-write"))]
#[test]
fn jpeg_xl_decoder_reports_full_frame_estimate_independent_of_crop_and_scales_with_threads() {
    let rgb = include_bytes!("fixtures/jxl-lossless/rgb-300x260.jxl");
    let multigroup = include_bytes!("fixtures/jxl-deep/d10-2049x40-a0-d1.jxl");
    let base_opts = exact_options(16, 16, OutputSettings::default_for(OutputFormat::WebP));
    let crop_opts = base_opts.clone().with_crop(Some(Crop::new(10, 10, 32, 32)));

    let full = transcode_with(rgb, ImageFormat::JpegXl, &base_opts, &ExternalDiscard).unwrap();
    let crop = transcode_with(rgb, ImageFormat::JpegXl, &crop_opts, &ExternalDiscard).unwrap();

    assert_eq!(
        full.report.decoder_internal_memory.basis(),
        Some("jxl-full-frame-decode")
    );
    assert_eq!(
        full.report.decoder_internal_memory, crop.report.decoder_internal_memory,
        "libjxl decodes full frames internally regardless of crop"
    );
    assert!(crop.report.peak_managed_bytes < full.report.peak_managed_bytes);

    let one_thread = transcode_with(
        multigroup,
        ImageFormat::JpegXl,
        &base_opts,
        &ExternalDiscard,
    )
    .unwrap();
    let four_threads = transcode_with(
        multigroup,
        ImageFormat::JpegXl,
        &base_opts
            .clone()
            .with_transform_threads(Threads::Count(NonZeroUsize::new(4).unwrap())),
        &ExternalDiscard,
    )
    .unwrap();
    assert!(
        four_threads
            .report
            .decoder_internal_memory
            .estimated_bytes()
            .unwrap()
            > one_thread
                .report
                .decoder_internal_memory
                .estimated_bytes()
                .unwrap()
    );
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_decoder_distinguishes_dav1d_libaom_and_bit_depth() {
    let avif8 = include_bytes!("fixtures/orientation/avif-1.avif");
    let avif10 = include_bytes!("fixtures/avif-deep/d10-444-q60.avif");
    let avif12_alpha = include_bytes!("fixtures/avif-deep/d12-444-alpha-q60.avif");
    let opts = exact_options(8, 8, OutputSettings::default_for(OutputFormat::WebP));

    let dav1d = transcode_with(avif8, ImageFormat::Avif, &opts, &ExternalDiscard).unwrap();
    let libaom = transcode_with(
        avif8,
        ImageFormat::Avif,
        &opts.clone().with_avif_decoder(AvifDecoder::Libaom),
        &ExternalDiscard,
    )
    .unwrap();
    assert_eq!(
        dav1d.report.decoder_internal_memory.basis(),
        Some("avif-dav1d-frame-buffers")
    );
    assert_eq!(
        libaom.report.decoder_internal_memory.basis(),
        Some("avif-libaom-frame-and-mi-grid")
    );
    assert!(
        libaom
            .report
            .decoder_internal_memory
            .estimated_bytes()
            .unwrap()
            > dav1d
                .report
                .decoder_internal_memory
                .estimated_bytes()
                .unwrap()
    );

    let deep_opaque = transcode_with(avif10, ImageFormat::Avif, &opts, &ExternalDiscard).unwrap();
    let deep_alpha =
        transcode_with(avif12_alpha, ImageFormat::Avif, &opts, &ExternalDiscard).unwrap();
    assert!(
        deep_opaque
            .report
            .decoder_internal_memory
            .estimated_bytes()
            .unwrap()
            > 0
    );
    assert!(
        deep_alpha
            .report
            .decoder_internal_memory
            .estimated_bytes()
            .unwrap()
            > deep_opaque
                .report
                .decoder_internal_memory
                .estimated_bytes()
                .unwrap()
    );
}

#[cfg(all(feature = "jpeg-read", feature = "webp-read", feature = "webp-write"))]
#[test]
fn webp_encoder_reports_lossy_alpha_and_lossless_modes_and_is_not_a_budget_cap() {
    let jpeg = include_bytes!("fixtures/decoder-work/paris-420.jpg");
    let lossy_m4 = transcode(
        jpeg,
        ImageFormat::Jpeg,
        &exact_options(
            64,
            48,
            OutputSettings::WebP(WebpOptions::Lossy(WebpLossy::default().with_method(4))),
        ),
    )
    .unwrap();
    let lossless_l4 = transcode(
        jpeg,
        ImageFormat::Jpeg,
        &exact_options(
            64,
            48,
            OutputSettings::WebP(WebpOptions::Lossless(WebpLossless::new(4))),
        ),
    )
    .unwrap();
    let lossless_l9 = transcode(
        jpeg,
        ImageFormat::Jpeg,
        &exact_options(
            64,
            48,
            OutputSettings::WebP(WebpOptions::Lossless(WebpLossless::new(9))),
        ),
    )
    .unwrap();

    assert_eq!(
        lossy_m4.report.encoder_internal_memory.basis(),
        Some("webp-lossy-vp8-encode")
    );
    assert_eq!(
        lossless_l4.report.encoder_internal_memory.basis(),
        Some("webp-lossless-vp8l-encode")
    );
    assert!(
        lossy_m4
            .report
            .encoder_internal_memory
            .estimated_bytes()
            .unwrap()
            < lossless_l4
                .report
                .encoder_internal_memory
                .estimated_bytes()
                .unwrap()
    );
    assert!(
        lossless_l4
            .report
            .encoder_internal_memory
            .estimated_bytes()
            .unwrap()
            < lossless_l9
                .report
                .encoder_internal_memory
                .estimated_bytes()
                .unwrap()
    );
    // Explicitly demonstrate that the unenforced codec-internal estimate is
    // distinct from `max_managed_bytes`: a tight managed budget that fits the
    // engine's own pixel buffers still succeeds even when the codec-internal
    // estimate exceeds that managed budget.
    let tight_budget = lossy_m4.report.peak_managed_bytes + 4096;
    assert!(
        tight_budget
            < lossy_m4
                .report
                .encoder_internal_memory
                .estimated_bytes()
                .unwrap()
    );
    let under_tight = transcode(
        jpeg,
        ImageFormat::Jpeg,
        &exact_options(
            64,
            48,
            OutputSettings::WebP(WebpOptions::Lossy(WebpLossy::default().with_method(4))),
        )
        .with_max_managed_bytes(tight_budget),
    )
    .unwrap();
    assert!(under_tight.report.peak_managed_bytes <= tight_budget);
    assert_eq!(
        under_tight.report.encoder_internal_memory,
        lossy_m4.report.encoder_internal_memory
    );
}

#[cfg(all(
    feature = "jpeg-xl-read",
    feature = "webp-read",
    feature = "webp-write"
))]
#[test]
fn webp_alpha_encoder_and_decoder_report_alpha_estimates() {
    let rgba_jxl = include_bytes!("fixtures/jxl-lossless/rgba-37x19.jxl");
    let lossy_alpha_m4 = transcode(
        rgba_jxl,
        ImageFormat::JpegXl,
        &exact_options(
            37,
            19,
            OutputSettings::WebP(WebpOptions::Lossy(WebpLossy::default().with_method(4))),
        ),
    )
    .unwrap();
    let lossy_alpha_m6 = transcode(
        rgba_jxl,
        ImageFormat::JpegXl,
        &exact_options(
            37,
            19,
            OutputSettings::WebP(WebpOptions::Lossy(WebpLossy::default().with_method(6))),
        ),
    )
    .unwrap();
    assert_eq!(
        lossy_alpha_m4.report.encoder_internal_memory.basis(),
        Some("webp-lossy-vp8-encode-with-alpha")
    );
    assert!(
        lossy_alpha_m6
            .report
            .encoder_internal_memory
            .estimated_bytes()
            .unwrap()
            > lossy_alpha_m4
                .report
                .encoder_internal_memory
                .estimated_bytes()
                .unwrap()
    );

    let readback = transcode_with(
        &lossy_alpha_m4.bytes,
        ImageFormat::WebP,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_transform_threads(Threads::ONE),
        &ExternalDiscard,
    );
    #[cfg(feature = "icc")]
    {
        let readback = readback.unwrap();
        assert_eq!(
            readback.report.decoder_internal_memory.basis(),
            Some("webp-lossy-vp8-strip-with-alpha")
        );
    }
    #[cfg(not(feature = "icc"))]
    let _ = readback;
}

#[cfg(all(feature = "jpeg-read", feature = "jpeg-xl-write"))]
#[test]
fn jpeg_xl_encoder_reports_lossy_and_lossless_measured_models() {
    let jpeg = include_bytes!("fixtures/decoder-work/paris-420.jpg");
    let lossy = transcode(
        jpeg,
        ImageFormat::Jpeg,
        &exact_options(
            64,
            48,
            OutputSettings::JpegXl(JpegXlOptions::Lossy(JpegXlLossy::default())),
        ),
    )
    .unwrap();
    let lossless = transcode(
        jpeg,
        ImageFormat::Jpeg,
        &exact_options(
            64,
            48,
            OutputSettings::JpegXl(JpegXlOptions::Lossless(JpegXlLossless::default())),
        ),
    )
    .unwrap();

    assert!(lossy.report.opaque_encoder_memory);
    assert!(lossless.report.opaque_encoder_memory);
    assert_eq!(
        lossy.report.encoder_internal_memory.basis(),
        Some("jxl-lossy-vardct-measured-model")
    );
    assert_eq!(
        lossless.report.encoder_internal_memory.basis(),
        Some("jxl-lossless-modular-measured-model")
    );
    assert!(
        lossy
            .report
            .encoder_internal_memory
            .estimated_bytes()
            .unwrap()
            > 0
    );
    assert!(
        lossless
            .report
            .encoder_internal_memory
            .estimated_bytes()
            .unwrap()
            > 0
    );
    assert!(
        lossy
            .report
            .encoder_internal_memory
            .estimated_bytes()
            .unwrap()
            > lossless
                .report
                .encoder_internal_memory
                .estimated_bytes()
                .unwrap()
    );
}

#[cfg(all(feature = "jpeg-read", feature = "avif-write"))]
#[test]
fn avif_encoder_reports_chroma_depth_and_thread_scaling() {
    let jpeg = include_bytes!("fixtures/decoder-work/paris-420.jpg");
    let run = |chroma: ChromaSubsampling, depth: u8, threads: usize| {
        transcode(
            jpeg,
            ImageFormat::Jpeg,
            &exact_options(
                64,
                48,
                OutputSettings::Avif(
                    AvifOptions::default()
                        .with_chroma(chroma)
                        .with_depth(BitDepth::Exact(depth))
                        .with_speed(10),
                ),
            )
            .with_encoder_threads(Threads::Count(NonZeroUsize::new(threads).unwrap())),
        )
        .unwrap()
    };

    let avif_420_8 = run(ChromaSubsampling::Yuv420, 8, 1);
    let avif_444_8 = run(ChromaSubsampling::Yuv444, 8, 1);
    let avif_444_10 = run(ChromaSubsampling::Yuv444, 10, 1);
    let avif_444_10_2t = run(ChromaSubsampling::Yuv444, 10, 2);

    for out in [&avif_420_8, &avif_444_8, &avif_444_10, &avif_444_10_2t] {
        assert!(out.report.opaque_encoder_memory);
        assert_eq!(
            out.report.encoder_internal_memory.basis(),
            Some("avif-libaom-encode-state")
        );
    }
    let bytes = |out: &ferrisma::pipeline::Output| {
        out.report
            .encoder_internal_memory
            .estimated_bytes()
            .unwrap()
    };
    assert!(bytes(&avif_420_8) < bytes(&avif_444_8));
    assert!(bytes(&avif_444_8) < bytes(&avif_444_10));
    assert!(bytes(&avif_444_10) < bytes(&avif_444_10_2t));
}

#[cfg(all(feature = "jpeg-read", feature = "webp-write", feature = "avif-write"))]
#[test]
fn recipe_reports_decoder_and_per_target_encoder_internal_memory() {
    use ferrisma::recipe::{Crop as RecipeCrop, Layout, Quality, Recipe, Source};

    let jpeg = include_bytes!("fixtures/decoder-work/paris-420.jpg");
    let recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .layout(Layout::widths([32, 64]))
        .formats([OutputFormat::WebP, OutputFormat::Avif])
        .quality(Quality::Medium)
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
    let engine = Engine::new(Threads::ONE).unwrap();
    let out = engine
        .run(Source::bytes(jpeg, ImageFormat::Jpeg), &recipe)
        .unwrap();

    assert_eq!(
        out.report.decoder_internal_memory.basis(),
        Some("jpeg-baseline-imcu-strip")
    );
    assert_eq!(out.targets.len(), 4);
    for target in &out.targets {
        assert_eq!(
            target.report.decoder_internal_memory,
            out.report.decoder_internal_memory
        );
        let expected_basis = match target.format {
            OutputFormat::WebP => "webp-lossy-vp8-encode",
            OutputFormat::Avif => "avif-libaom-encode-state",
            _ => unreachable!(),
        };
        assert_eq!(
            target.report.encoder_internal_memory.basis(),
            Some(expected_basis)
        );
        assert!(
            target
                .report
                .encoder_internal_memory
                .estimated_bytes()
                .unwrap()
                > 0
        );
    }
}

#[cfg(feature = "cli")]
#[test]
fn cli_report_line_emits_codec_internal_memory_keys_before_discarded() {
    use std::process::Command;

    let input = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/orientation/avif-1.avif"
    );
    let output =
        std::env::temp_dir().join(format!("ferrisma-codec-mem-{}.webp", std::process::id()));

    let run = |flags: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ferrisma"))
            .args([
                input,
                output.to_str().unwrap(),
                "16",
                "12",
                "--assume-srgb",
                "--transform-threads=1",
                "--encoder-threads=1",
            ])
            .args(flags)
            .output()
            .unwrap()
    };

    let dav1d = run(&["--avif-decoder=dav1d"]);
    assert!(
        dav1d.status.success(),
        "{}",
        String::from_utf8_lossy(&dav1d.stderr)
    );
    let stdout = String::from_utf8_lossy(&dav1d.stdout);
    let stderr = String::from_utf8_lossy(&dav1d.stderr);
    let report = stdout
        .lines()
        .find(|line| line.starts_with("report: "))
        .expect("report line present");
    let tokens: Vec<&str> = report.split_whitespace().collect();
    assert!(
        tokens.last().unwrap().starts_with("discarded="),
        "discarded= must remain the last key: {report}"
    );
    let find = |key: &str| {
        tokens
            .iter()
            .find_map(|token| token.strip_prefix(key))
            .unwrap_or_else(|| panic!("missing {key} in {report}"))
    };
    let dav1d_bytes: usize = find("decoder_internal_bytes=").parse().unwrap();
    assert!(dav1d_bytes > 0);
    assert_eq!(find("decoder_internal_basis="), "avif-dav1d-frame-buffers");
    let webp_bytes: usize = find("encoder_internal_bytes=").parse().unwrap();
    assert!(webp_bytes > 0);
    assert_eq!(find("encoder_internal_basis="), "webp-lossy-vp8-encode");
    assert!(
        stderr.contains("unenforced estimates")
            && stderr.contains("not subject to this memory budget"),
        "stderr note must distinguish unenforced estimates from managed budget: {stderr}"
    );

    let libaom = run(&["--avif-decoder=libaom", "--webp-lossless"]);
    assert!(
        libaom.status.success(),
        "{}",
        String::from_utf8_lossy(&libaom.stderr)
    );
    let libaom_stdout = String::from_utf8_lossy(&libaom.stdout);
    let libaom_report = libaom_stdout
        .lines()
        .find(|line| line.starts_with("report: "))
        .expect("report line present");
    let libaom_tokens: Vec<&str> = libaom_report.split_whitespace().collect();
    let find_aom = |key: &str| {
        libaom_tokens
            .iter()
            .find_map(|token| token.strip_prefix(key))
            .unwrap_or_else(|| panic!("missing {key} in {libaom_report}"))
    };
    let aom_bytes: usize = find_aom("decoder_internal_bytes=").parse().unwrap();
    assert!(aom_bytes > dav1d_bytes);
    assert_eq!(
        find_aom("decoder_internal_basis="),
        "avif-libaom-frame-and-mi-grid"
    );
    let webp_lossless_bytes: usize = find_aom("encoder_internal_bytes=").parse().unwrap();
    assert!(webp_lossless_bytes > webp_bytes);
    assert_eq!(
        find_aom("encoder_internal_basis="),
        "webp-lossless-vp8l-encode"
    );

    let _ = std::fs::remove_file(output);
}
