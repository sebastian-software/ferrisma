//! Integration tests for opt-in HDR PQ and HLG tone mapping, reference white,
//! cross-format parity (ADR-0043), zero silent loss (ADR-0042), Recipe
//! execution, native YUV interaction, and CLI reporting (ADR-0047).
#![allow(
    dead_code,
    unused_imports,
    clippy::too_many_lines,
    clippy::too_many_arguments
)]

use ferrisma::pipeline::{
    AvifOptions, BitDepth, ColorSignal, Crop, Discarded, HdrContentLightLevel, HdrPolicy,
    HdrPrimaries, HdrToneMapOptions, HdrTransfer, HlgReferenceMode, ImageFormat,
    InputProfilePolicy, JpegXlLossless, JpegXlLossy, JpegXlOptions, OutputFormat, OutputGeometry,
    OutputSettings, ProcessingErrorKind, RefusalReason, ResizeFilter, Threads, ToneMapOperator,
    TransformOptions, WorkingPrecision, transcode,
};
use ferrisma::recipe::{Crop as RecipeCrop, Recipe};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const AVIF_LOCAL: &str = "tests/fixtures/avif-color/";
const AVIF_UPSTREAM: &str = "codecs/libavif-rs/upstream/libavif/tests/data/";
const JXL_LOCAL: &str = "tests/fixtures/jxl-color/";

fn read(path: &str) -> Vec<u8> {
    std::fs::read(format!("{ROOT}/{path}")).unwrap_or_else(|error| panic!("{path}: {error}"))
}

// ---------------------------------------------------------------------------
// Core options & Recipe canonical hash (runs under default features too).

#[test]
fn hdr_policy_defaults_to_refuse_and_validates_options_before_decoding() {
    let default_options = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP));
    assert_eq!(default_options.hdr_policy(), HdrPolicy::Refuse);

    let default_tm = HdrToneMapOptions::default();
    assert_eq!(default_tm.reference_white_nits(), 203.0);
    assert_eq!(default_tm.source_peak_nits(), None);
    assert_eq!(default_tm.operator(), ToneMapOperator::Bt2408Eetf);

    for invalid in [
        HdrToneMapOptions::default().with_reference_white_nits(0.0),
        HdrToneMapOptions::default().with_reference_white_nits(5.0),
        HdrToneMapOptions::default().with_reference_white_nits(20_000.0),
        HdrToneMapOptions::default().with_reference_white_nits(f32::NAN),
        HdrToneMapOptions::default().with_reference_white_nits(f32::INFINITY),
        HdrToneMapOptions::default().with_source_peak_nits(Some(100.0)),
        HdrToneMapOptions::default().with_source_peak_nits(Some(10_001.0)),
        HdrToneMapOptions::default().with_source_peak_nits(Some(f32::NAN)),
        HdrToneMapOptions::default()
            .with_reference_white_nits(500.0)
            .with_source_peak_nits(Some(400.0)),
    ] {
        let opts = default_options
            .clone()
            .with_hdr_policy(HdrPolicy::ToneMapToSdr(invalid));
        let err = transcode(b"not an image", ImageFormat::Avif, &opts).unwrap_err();
        assert_eq!(
            err.kind(),
            ProcessingErrorKind::InvalidOptions,
            "{invalid:?}"
        );
        assert_eq!(err.refusal_reason(), None);
    }
}

#[test]
fn recipe_hash_changes_with_hdr_policy_and_options() {
    let base = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([64])
        .formats([OutputFormat::WebP]);
    assert_eq!(base.hdr_policy(), HdrPolicy::Refuse);

    let preserve = base.clone().with_hdr_policy(HdrPolicy::Preserve);
    let bt2408 = base
        .clone()
        .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()));
    let reinhard = base.clone().with_hdr_policy(HdrPolicy::ToneMapToSdr(
        HdrToneMapOptions::default().with_operator(ToneMapOperator::Reinhard),
    ));
    let white_100 = base.clone().with_hdr_policy(HdrPolicy::ToneMapToSdr(
        HdrToneMapOptions::default().with_reference_white_nits(100.0),
    ));
    let peak_4000 = base.clone().with_hdr_policy(HdrPolicy::ToneMapToSdr(
        HdrToneMapOptions::default().with_source_peak_nits(Some(4000.0)),
    ));
    let hlg_scene = base.clone().with_hdr_policy(HdrPolicy::ToneMapToSdr(
        HdrToneMapOptions::default().with_hlg_mode(HlgReferenceMode::SceneReferred),
    ));

    assert_ne!(base.hash(), preserve.hash());
    assert_ne!(preserve.hash(), bt2408.hash());
    assert_ne!(base.hash(), bt2408.hash());
    assert_ne!(bt2408.hash(), reinhard.hash());
    assert_ne!(bt2408.hash(), white_100.hash());
    assert_ne!(bt2408.hash(), peak_4000.hash());
    assert_ne!(bt2408.hash(), hlg_scene.hash());
    assert!(
        preserve
            .canonical_json()
            .contains("\"hdr_policy\":\"preserve\"")
    );
    assert!(bt2408.canonical_json().contains("\"hdr_policy\""));
    assert!(
        hlg_scene
            .canonical_json()
            .contains("\"hlg_mode\":\"scene\"")
    );
}

// ---------------------------------------------------------------------------
// Real AVIF and JPEG XL HDR fixtures, cross-format parity, and fail-closed
// behavior.

#[cfg(all(
    feature = "avif-read",
    feature = "jpeg-xl-read",
    feature = "webp-write"
))]
mod cross_format_fixtures {
    use super::*;
    use std::num::NonZeroUsize;

    use ferrisma::pipeline::{AvifDecoder, Engine, ResizeOptions};
    use ferrisma::recipe::Source;

    fn webp_options(hdr_policy: HdrPolicy) -> TransformOptions {
        TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 12,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(InputProfilePolicy::Strict)
        .with_hdr_policy(hdr_policy)
        .with_transform_threads(Threads::ONE)
    }

    #[test]
    fn default_refuse_policy_rejects_pq_and_hlg_identically_in_avif_and_jxl() {
        let opts = webp_options(HdrPolicy::Refuse);
        for (format, path) in [
            (
                ImageFormat::Avif,
                format!("{AVIF_LOCAL}cicp-pq-identity.avif"),
            ),
            (ImageFormat::Avif, format!("{AVIF_LOCAL}cicp-p3-hlg.avif")),
            (ImageFormat::Avif, format!("{AVIF_LOCAL}cicp-hlg.avif")),
            (
                ImageFormat::Avif,
                format!("{AVIF_UPSTREAM}colors_hdr_rec2020.avif"),
            ),
            (ImageFormat::JpegXl, format!("{JXL_LOCAL}lossless-pq.jxl")),
            (ImageFormat::JpegXl, format!("{JXL_LOCAL}lossless-hlg.jxl")),
            (ImageFormat::JpegXl, format!("{JXL_LOCAL}xyb-pq.jxl")),
        ] {
            let err = transcode(&read(&path), format, &opts).unwrap_err();
            assert_eq!(
                (err.kind(), err.refusal_reason()),
                (
                    ProcessingErrorKind::UnsupportedColor,
                    Some(RefusalReason::HdrTransfer)
                ),
                "{path}"
            );
        }
    }

    const HDR_FIXTURE_CASES: &[(ImageFormat, &str, &str, HdrTransfer, HdrPrimaries)] = &[
        (
            ImageFormat::Avif,
            AVIF_LOCAL,
            "cicp-pq-identity.avif",
            HdrTransfer::Pq,
            HdrPrimaries::Bt2020,
        ),
        (
            ImageFormat::Avif,
            AVIF_LOCAL,
            "cicp-p3-hlg.avif",
            HdrTransfer::Hlg,
            HdrPrimaries::DisplayP3,
        ),
        (
            ImageFormat::Avif,
            AVIF_LOCAL,
            "cicp-hlg-limited.avif",
            HdrTransfer::Hlg,
            HdrPrimaries::Bt2020,
        ),
        (
            ImageFormat::Avif,
            AVIF_LOCAL,
            "cicp-hlg.avif",
            HdrTransfer::Hlg,
            HdrPrimaries::Bt2020,
        ),
        (
            ImageFormat::Avif,
            AVIF_UPSTREAM,
            "colors_hdr_rec2020.avif",
            HdrTransfer::Pq,
            HdrPrimaries::Bt2020,
        ),
        (
            ImageFormat::Avif,
            AVIF_UPSTREAM,
            "colors_hdr_p3.avif",
            HdrTransfer::Pq,
            HdrPrimaries::DisplayP3,
        ),
        (
            ImageFormat::Avif,
            AVIF_UPSTREAM,
            "colors_hdr_srgb.avif",
            HdrTransfer::Pq,
            HdrPrimaries::Srgb,
        ),
        (
            ImageFormat::Avif,
            AVIF_UPSTREAM,
            "seine_hdr_rec2020.avif",
            HdrTransfer::Pq,
            HdrPrimaries::Bt2020,
        ),
        (
            ImageFormat::JpegXl,
            JXL_LOCAL,
            "lossless-pq.jxl",
            HdrTransfer::Pq,
            HdrPrimaries::Bt2020,
        ),
        (
            ImageFormat::JpegXl,
            JXL_LOCAL,
            "lossless-hlg.jxl",
            HdrTransfer::Hlg,
            HdrPrimaries::Bt2020,
        ),
        (
            ImageFormat::JpegXl,
            JXL_LOCAL,
            "xyb-pq.jxl",
            HdrTransfer::Pq,
            HdrPrimaries::Bt2020,
        ),
    ];

    #[test]
    fn real_avif_and_jxl_hdr_fixtures_tonemap_with_identical_reporting() {
        let tm = HdrToneMapOptions::default();
        let opts = webp_options(HdrPolicy::ToneMapToSdr(tm));

        for &(format, dir, file, transfer, primaries) in HDR_FIXTURE_CASES {
            let path = format!("{dir}{file}");
            let output = transcode(&read(&path), format, &opts)
                .unwrap_or_else(|err| panic!("{path}: {err}"));
            assert!(!output.bytes.is_empty(), "{path}");
            assert_eq!(output.report.color_signal, ColorSignal::Cicp, "{path}");
            assert_eq!(
                output.report.hdr_policy,
                HdrPolicy::ToneMapToSdr(tm),
                "{path}"
            );
            let report = output
                .report
                .hdr_tone_mapping
                .unwrap_or_else(|| panic!("{path}: missing hdr_tone_mapping"));
            assert_eq!(report.transfer, transfer, "{path}");
            assert_eq!(report.primaries, primaries, "{path}");
            assert_eq!(report.operator, ToneMapOperator::Bt2408Eetf, "{path}");
            assert_eq!(report.reference_white_nits, 203.0, "{path}");
            assert_eq!(report.source_peak_nits, 1000.0, "{path}");
            assert!(
                output.report.discarded.contains(Discarded::HdrDynamicRange),
                "{path}: discarded={:?}",
                output.report.discarded
            );
        }

        // Gain-map HDR AVIF must report BOTH GainMap and HdrDynamicRange.
        let gainmap = transcode(
            &read(&format!("{AVIF_UPSTREAM}seine_hdr_gainmap_srgb.avif")),
            ImageFormat::Avif,
            &opts,
        )
        .unwrap();
        assert!(gainmap.report.discarded.contains(Discarded::GainMap));
        assert!(
            gainmap
                .report
                .discarded
                .contains(Discarded::HdrDynamicRange)
        );
        assert!(gainmap.report.hdr_tone_mapping.is_some());
    }

    #[test]
    fn sdr_inputs_under_tonemap_policy_do_not_report_hdr_tone_mapping_or_discard() {
        let opts = webp_options(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
            .with_profile_policy(InputProfilePolicy::UseRenderedIcc);

        for (format, path) in [
            (ImageFormat::Avif, "tests/fixtures/orientation/avif-1.avif"),
            (ImageFormat::JpegXl, "tests/fixtures/sample.jxl"),
        ] {
            let output =
                transcode(&read(path), format, &opts).unwrap_or_else(|err| panic!("{path}: {err}"));
            assert_eq!(output.report.hdr_tone_mapping, None, "{path}");
            assert!(
                !output.report.discarded.contains(Discarded::HdrDynamicRange),
                "{path}"
            );
        }
    }

    #[test]
    fn unsupported_hdr_primaries_and_icc_hdr_remain_refused_under_tonemap() {
        let opts = webp_options(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()));

        // Custom primaries / non-D65 white point HDR JXL still fail closed.
        for name in [
            "lossless-custom-pq.jxl",
            "lossless-custom-hlg.jxl",
            "lossless-e-white-pq.jxl",
            "xyb-custom-pq.jxl",
        ] {
            let err = transcode(
                &read(&format!("{JXL_LOCAL}{name}")),
                ImageFormat::JpegXl,
                &opts,
            )
            .unwrap_err();
            assert_eq!(
                (err.kind(), err.refusal_reason()),
                (
                    ProcessingErrorKind::UnsupportedColor,
                    Some(RefusalReason::HdrTransfer)
                ),
                "{name}"
            );
        }

        // Embedded ICC HDR files under Strict still require explicit ICC opt-in
        // rather than silently guessing transfer characteristics.
        for (format, path) in [
            (ImageFormat::Avif, format!("{AVIF_LOCAL}icc-pq.avif")),
            (ImageFormat::Avif, format!("{AVIF_LOCAL}icc-hlg.avif")),
            (
                ImageFormat::JpegXl,
                format!("{JXL_LOCAL}icc-unrecognized-pq.jxl"),
            ),
            (
                ImageFormat::JpegXl,
                format!("{JXL_LOCAL}icc-unrecognized-hlg.jxl"),
            ),
        ] {
            let err = transcode(&read(&path), format, &opts).unwrap_err();
            assert_eq!(
                (err.kind(), err.refusal_reason()),
                (
                    ProcessingErrorKind::UnsupportedColor,
                    Some(RefusalReason::RenderedIccRequiresOptIn)
                ),
                "{path}"
            );
        }
    }

    #[test]
    fn all_operators_decoders_precisions_and_thread_counts_are_consistent() {
        let avif_bytes = read(&format!("{AVIF_UPSTREAM}colors_hdr_rec2020.avif"));
        let jxl_bytes = read(&format!("{JXL_LOCAL}lossless-hlg.jxl"));

        for operator in [
            ToneMapOperator::Bt2408Eetf,
            ToneMapOperator::Reinhard,
            ToneMapOperator::Hable,
        ] {
            let tm = HdrToneMapOptions::default()
                .with_operator(operator)
                .with_reference_white_nits(150.0)
                .with_source_peak_nits(Some(2000.0));
            let single = webp_options(HdrPolicy::ToneMapToSdr(tm));
            let multi = single
                .clone()
                .with_transform_threads(Threads::Count(NonZeroUsize::new(4).unwrap()));
            let f64_ref = single
                .clone()
                .with_precision(WorkingPrecision::F64Reference);

            for (format, bytes) in [
                (ImageFormat::Avif, avif_bytes.as_slice()),
                (ImageFormat::JpegXl, jxl_bytes.as_slice()),
            ] {
                let single_out = transcode(bytes, format, &single).unwrap();
                let multi_out = transcode(bytes, format, &multi).unwrap();
                let ref_out = transcode(bytes, format, &f64_ref).unwrap();

                assert_eq!(
                    single_out.bytes, multi_out.bytes,
                    "single-thread and 4-thread must be bit-identical ({format:?}, {operator:?})"
                );
                assert_eq!(
                    single_out.report.hdr_tone_mapping, ref_out.report.hdr_tone_mapping,
                    "{format:?}, {operator:?}"
                );
                let report = single_out.report.hdr_tone_mapping.unwrap();
                assert_eq!(report.operator, operator);
                assert_eq!(report.reference_white_nits, 150.0);
                assert_eq!(report.source_peak_nits, 2000.0);
            }
        }

        // Both AVIF decoder backends (dav1d and libaom) agree on tone-mapping report.
        let dav1d = transcode(
            &avif_bytes,
            ImageFormat::Avif,
            &webp_options(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
                .with_avif_decoder(AvifDecoder::Dav1d),
        )
        .unwrap();
        let libaom = transcode(
            &avif_bytes,
            ImageFormat::Avif,
            &webp_options(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
                .with_avif_decoder(AvifDecoder::Libaom),
        )
        .unwrap();
        assert_eq!(
            dav1d.report.hdr_tone_mapping,
            libaom.report.hdr_tone_mapping
        );
        assert_eq!(dav1d.bytes, libaom.bytes);
    }

    #[test]
    fn recipe_tonemaps_hdr_avif_and_jxl_in_one_decode_matching_transcode() {
        let engine = Engine::new(Threads::ONE).unwrap();
        let tm = HdrToneMapOptions::default()
            .with_reference_white_nits(203.0)
            .with_source_peak_nits(Some(1000.0));
        let recipe = Recipe::new()
            .variant(RecipeCrop::full())
            .widths([12, 8])
            .formats([OutputFormat::WebP])
            .with_filter(ResizeFilter::Lanczos3)
            .with_profile_policy(InputProfilePolicy::Strict)
            .with_hdr_policy(HdrPolicy::ToneMapToSdr(tm));

        for (format, path, transfer, primaries) in [
            (
                ImageFormat::Avif,
                format!("{AVIF_UPSTREAM}colors_hdr_rec2020.avif"),
                HdrTransfer::Pq,
                HdrPrimaries::Bt2020,
            ),
            (
                ImageFormat::JpegXl,
                format!("{JXL_LOCAL}lossless-hlg.jxl"),
                HdrTransfer::Hlg,
                HdrPrimaries::Bt2020,
            ),
        ] {
            let bytes = read(&path);
            let run = engine
                .run(Source::bytes(&bytes, format), &recipe)
                .unwrap_or_else(|err| panic!("{path}: {err}"));
            assert_eq!(run.report.decoder_requests, 1, "{path}");
            assert_eq!(run.targets.len(), 2, "{path}");

            for target in &run.targets {
                assert!(
                    target.report.discarded.contains(Discarded::HdrDynamicRange),
                    "{path}"
                );
                let tm_report = target.report.hdr_tone_mapping.expect("HDR tone mapping");
                assert_eq!(tm_report.transfer, transfer);
                assert_eq!(tm_report.primaries, primaries);

                let variant = &recipe.variants()[target.variant_index];
                let settings = variant.quality_for(target.width).resolve_settings(
                    target.format,
                    target.density,
                    recipe.encoder_overrides(),
                );
                let standalone = transcode(
                    &bytes,
                    format,
                    &TransformOptions::new(OutputGeometry::Resize(
                        ResizeOptions::default().with_width(target.width),
                    ))
                    .with_crop(Some(target.crop))
                    .with_output(settings)
                    .with_filter(ResizeFilter::Lanczos3)
                    .with_profile_policy(InputProfilePolicy::Strict)
                    .with_hdr_policy(HdrPolicy::ToneMapToSdr(tm))
                    .with_transform_threads(Threads::ONE),
                )
                .unwrap();
                assert_eq!(target.bytes, standalone.bytes, "{path}");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Quantitative synthetic 10-bit lossless PQ/HLG AVIF tests + straight alpha +
// native YUV interaction.

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
mod synthetic_hdr_and_native_yuv {
    use super::*;
    use ferrisma::pipeline::{
        EncodeError, EncodeRequest, EncodedImage, EncoderBackend, ExecutionPath, NativeYuvPolicy,
        RowEncoder, transcode_with,
    };
    use ferrisma_avif_write::{
        Chroma as WriteChroma, ChromaSamplePosition as WriteChromaPos, YuvConfig, YuvFrame,
        YuvRange as WriteYuvRange,
    };

    /// Captures emitted sRGB U8 RGB/RGBA rows directly from the engine so tests
    /// can inspect exact tone-mapped pixels and straight alpha without a second
    /// codec round-trip.
    struct CaptureRgba;
    struct CaptureRgbaRows {
        width: usize,
        has_alpha: bool,
        bytes: Vec<u8>,
    }

    impl EncoderBackend for CaptureRgba {
        fn format(&self) -> OutputFormat {
            OutputFormat::WebP
        }
        fn name(&self) -> &'static str {
            "test-capture-rgba"
        }
        fn begin(&self, req: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
            Ok(Box::new(CaptureRgbaRows {
                width: req.width as usize,
                has_alpha: req.has_alpha,
                bytes: Vec::with_capacity(req.width as usize * req.height as usize * 4),
            }))
        }
    }

    impl RowEncoder for CaptureRgbaRows {
        fn write_row(&mut self, _y: u32, row: &[u8]) -> Result<(), EncodeError> {
            let channels = if self.has_alpha { 4 } else { 3 };
            assert_eq!(row.len(), self.width * channels);
            for px in row.chunks_exact(channels) {
                self.bytes.extend_from_slice(&[
                    px[0],
                    px[1],
                    px[2],
                    if self.has_alpha { px[3] } else { 255 },
                ]);
            }
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
            Ok(EncodedImage::new(
                OutputFormat::WebP,
                self.bytes,
                0,
                self.has_alpha,
            ))
        }
    }

    /// Encode a lossless 10-bit RGB (matrix=0, 4:4:4 full-range) AVIF with exact
    /// PQ (transfer=16) or HLG (transfer=18) codewords and optional straight alpha.
    fn encode_10bit_hdr_rgb_avif(
        width: u32,
        height: u32,
        primaries: u16,
        transfer: u16,
        has_alpha: bool,
        pixel_fn: impl Fn(u32, u32) -> [u16; 4],
    ) -> Vec<u8> {
        let config = YuvConfig {
            width,
            height,
            has_alpha,
            quality: 100,
            alpha_quality: 100,
            speed: 10,
            threads: 1,
            chroma: WriteChroma::Yuv444,
            depth: 10,
            range: WriteYuvRange::Full,
            chroma_sample_position: WriteChromaPos::Unknown,
            color_primaries: primaries,
            transfer_characteristics: transfer,
            matrix_coefficients: 0, // Identity (GBR) -> Y=G, U=B, V=R
        };
        let mut frame = YuvFrame::new(config).unwrap();
        let mut g_row = vec![0_u16; width as usize];
        let mut b_row = vec![0_u16; width as usize];
        let mut r_row = vec![0_u16; width as usize];
        let mut a_row = vec![0_u16; width as usize];
        for y in 0..height {
            for x in 0..width {
                let [r, g, b, a] = pixel_fn(x, y);
                r_row[x as usize] = r;
                g_row[x as usize] = g;
                b_row[x as usize] = b;
                a_row[x as usize] = a;
            }
            frame.write_y_row_u16(y, &g_row).unwrap();
            frame.write_u_row_u16(y, &b_row).unwrap();
            frame.write_v_row_u16(y, &r_row).unwrap();
            if has_alpha {
                frame.write_alpha_row_u16(y, &a_row).unwrap();
            }
        }
        frame.finish().unwrap()
    }

    fn rgba_pixels(bytes: &[u8]) -> Vec<[u8; 4]> {
        bytes.as_chunks::<4>().0.to_vec()
    }

    #[test]
    fn reference_white_controls_pq_midtone_brightness_and_preserves_alpha() {
        // ST 2084 PQ codewords (10-bit, 0..=1023):
        //   ~203 cd/m^2 (diffuse white) -> E' ~= 0.580689 -> 594
        //   ~1000 cd/m^2 (HDR peak)     -> E' ~= 0.751827 -> 769
        // Left half: diffuse white with alpha = 512/1023 (~50%).
        // Right half: 1000-nit HDR highlight with alpha = 1023/1023 (100%),
        // except top-right pixel which is fully transparent with nonzero RGB
        // (must report Discarded::HiddenColor as well as HdrDynamicRange).
        let avif = encode_10bit_hdr_rgb_avif(8, 8, 9, 16, true, |x, y| {
            if x == 7 && y == 0 {
                [769, 769, 769, 0]
            } else if x < 4 {
                [594, 594, 594, 512]
            } else {
                [769, 769, 769, 1023]
            }
        });

        let run_with_white = |white: f32| {
            let opts = TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_profile_policy(InputProfilePolicy::Strict)
            .with_hdr_policy(HdrPolicy::ToneMapToSdr(
                HdrToneMapOptions::default()
                    .with_reference_white_nits(white)
                    .with_source_peak_nits(Some(1000.0)),
            ))
            .with_transform_threads(Threads::ONE);
            transcode_with(&avif, ImageFormat::Avif, &opts, &CaptureRgba).unwrap()
        };

        let out_203 = run_with_white(203.0);
        let out_400 = run_with_white(400.0);

        assert!(
            out_203
                .report
                .discarded
                .contains(Discarded::HdrDynamicRange)
        );
        assert!(out_203.report.discarded.contains(Discarded::HiddenColor));

        let px_203 = rgba_pixels(&out_203.bytes);
        let px_400 = rgba_pixels(&out_400.bytes);

        // Semi-transparent 203-nit diffuse white pixel (x=1, y=4):
        let mid_203 = px_203[4 * 8 + 1];
        let mid_400 = px_400[4 * 8 + 1];
        // Neutral gray (R == G == B within 1 LSB) and straight alpha ~128.
        assert!(
            (i16::from(mid_203[0]) - i16::from(mid_203[1])).abs() <= 1,
            "{mid_203:?}"
        );
        assert!(
            (i16::from(mid_203[1]) - i16::from(mid_203[2])).abs() <= 1,
            "{mid_203:?}"
        );
        assert!(
            (i16::from(mid_203[3]) - 128).abs() <= 2,
            "alpha={mid_203:?}"
        );
        // Higher reference white maps the same 203-nit signal darker than 203 nits.
        assert!(
            mid_203[0] > mid_400[0] + 20,
            "mid_203={mid_203:?} mid_400={mid_400:?}"
        );

        // 1000-nit highlight (x=5, y=4) must be brighter than diffuse white and opaque.
        let peak_203 = px_203[4 * 8 + 5];
        assert_eq!(peak_203[3], 255);
        assert!(
            peak_203[0] > mid_203[0],
            "peak={peak_203:?} mid={mid_203:?}"
        );
        // Fully transparent pixel (x=7, y=0) stays alpha == 0.
        assert_eq!(px_203[7][3], 0);
    }

    #[test]
    fn native_yuv_strict_refuses_hdr_avif_while_fallback_tonemaps_in_linear_rgb() {
        let avif = read(&format!("{AVIF_UPSTREAM}colors_hdr_rec2020.avif"));
        let base = TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 12,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Avif))
        .with_profile_policy(InputProfilePolicy::Strict)
        .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
        .with_transform_threads(Threads::ONE);

        // GammaDomainStrict must refuse HDR AVIF with NativeYuvPrecondition.
        let strict_err = transcode(
            &avif,
            ImageFormat::Avif,
            &base
                .clone()
                .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict),
        )
        .unwrap_err();
        assert_eq!(
            (strict_err.kind(), strict_err.refusal_reason()),
            (
                ProcessingErrorKind::UnsupportedInput,
                Some(RefusalReason::NativeYuvPrecondition)
            )
        );

        // GammaDomainOrFallback falls back cleanly to LinearRgb and tone-maps.
        let fallback = transcode(
            &avif,
            ImageFormat::Avif,
            &base.with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback),
        )
        .unwrap();
        assert_eq!(fallback.report.execution_path, ExecutionPath::LinearRgb);
        assert!(
            fallback
                .report
                .discarded
                .contains(Discarded::HdrDynamicRange)
        );
        assert!(fallback.report.hdr_tone_mapping.is_some());
    }
}

// ---------------------------------------------------------------------------
// End-to-end CLI tests (`--hdr=...`, `--hdr-operator=...`,
// `--hdr-reference-white=...`, `--hdr-peak-nits=...`).

#[cfg(feature = "cli")]
mod cli_hdr {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::process::{Command, Output};

    fn temp(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("cli-hdr-{}-{name}", std::process::id()))
    }

    fn ferrisma(args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_ferrisma"))
            .args(args)
            .output()
            .unwrap()
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    #[test]
    fn cli_default_refuses_hdr_and_opt_in_tonemap_reports_metadata_and_discard() {
        let avif_in = format!("{ROOT}/{AVIF_UPSTREAM}colors_hdr_rec2020.avif");
        let jxl_in = format!("{ROOT}/{JXL_LOCAL}lossless-hlg.jxl");
        let out_avif = temp("hdr-avif.webp");
        let out_jxl = temp("hdr-jxl.webp");

        // Default refuses both AVIF PQ and JXL HLG with exit status 1 and hdr-transfer.
        for input in [&avif_in, &jxl_in] {
            let res = ferrisma(&[input, out_avif.to_str().unwrap(), "16", "12"]);
            assert_eq!(res.status.code(), Some(1), "{input}");
            let stderr = text(&res.stderr);
            assert!(
                stderr.contains("failure: kind=unsupported-color reason=hdr-transfer"),
                "{input}: {stderr}"
            );
        }

        // Opt-in --hdr=tonemap succeeds on AVIF PQ with default BT.2408 parameters.
        let res = ferrisma(&[
            &avif_in,
            out_avif.to_str().unwrap(),
            "16",
            "12",
            "--hdr=tonemap",
        ]);
        assert_eq!(res.status.code(), Some(0), "{}", text(&res.stderr));
        let stdout = text(&res.stdout);
        let report_line = stdout
            .lines()
            .find(|l| l.starts_with("report: "))
            .expect("report line");
        assert!(report_line.contains("hdr_policy=tonemap"), "{report_line}");
        assert!(
            report_line.contains("hdr_tone_mapping=pq:bt2020:bt2408:white=203:peak=1000"),
            "{report_line}"
        );
        assert!(
            report_line.contains("discarded=") && report_line.contains("hdr-dynamic-range"),
            "{report_line}"
        );

        // Custom operator, reference white, and source peak on JXL HLG.
        let res = ferrisma(&[
            &jxl_in,
            out_jxl.to_str().unwrap(),
            "16",
            "12",
            "--hdr=tonemap",
            "--hdr-operator=reinhard",
            "--hdr-reference-white=150",
            "--hdr-peak-nits=4000",
        ]);
        assert_eq!(res.status.code(), Some(0), "{}", text(&res.stderr));
        let stdout = text(&res.stdout);
        let report_line = stdout
            .lines()
            .find(|l| l.starts_with("report: "))
            .expect("report line");
        assert!(
            report_line.contains("hdr_tone_mapping=hlg:bt2020:reinhard:white=150:peak=4000"),
            "{report_line}"
        );
        assert!(
            report_line.ends_with("discarded=hdr-dynamic-range"),
            "{report_line}"
        );

        // Out-of-range reference white fails with exit status 2 and invalid-options.
        let bad_range = ferrisma(&[
            &avif_in,
            out_avif.to_str().unwrap(),
            "16",
            "12",
            "--hdr=tonemap",
            "--hdr-reference-white=5",
        ]);
        assert_eq!(bad_range.status.code(), Some(2));
        assert!(
            text(&bad_range.stderr).contains("failure: kind=invalid-options reason=none"),
            "{}",
            text(&bad_range.stderr)
        );

        // Sub-flag without --hdr=tonemap is a usage error (exit 2).
        let bad_usage = ferrisma(&[
            &avif_in,
            out_avif.to_str().unwrap(),
            "16",
            "12",
            "--hdr-reference-white=203",
        ]);
        assert_eq!(bad_usage.status.code(), Some(2));

        let _ = fs::remove_file(out_avif);
        let _ = fs::remove_file(out_jxl);
    }

    #[test]
    fn cli_hdr_preserve_and_hlg_scene_mode_end_to_end() {
        let avif_in = format!("{ROOT}/{AVIF_UPSTREAM}colors_hdr_rec2020.avif");
        let jxl_in = format!("{ROOT}/{JXL_LOCAL}lossless-hlg.jxl");
        let out_avif = temp("preserve-out.avif");
        let out_jxl = temp("preserve-out.jxl");
        let out_webp = temp("preserve-out.webp");

        // AVIF PQ -> AVIF PQ with --hdr=preserve.
        let res = ferrisma(&[
            &avif_in,
            out_avif.to_str().unwrap(),
            "16",
            "12",
            "--hdr=preserve",
        ]);
        assert_eq!(res.status.code(), Some(0), "{}", text(&res.stderr));
        let stdout = text(&res.stdout);
        let report = stdout
            .lines()
            .find(|l| l.starts_with("report: "))
            .expect("report line");
        assert!(report.contains("hdr_policy=preserve"), "{report}");
        assert!(report.contains("hdr_tone_mapping=none"), "{report}");
        assert!(report.contains("hdr_output=pq:bt2020"), "{report}");
        assert!(!report.contains("hdr-dynamic-range"), "{report}");

        // Cross-format AVIF PQ -> JXL PQ with --hdr=preserve.
        let res = ferrisma(&[
            &avif_in,
            out_jxl.to_str().unwrap(),
            "16",
            "12",
            "--hdr=preserve",
            "--jxl-lossless",
        ]);
        assert_eq!(res.status.code(), Some(0), "{}", text(&res.stderr));
        let stdout = text(&res.stdout);
        let report = stdout
            .lines()
            .find(|l| l.starts_with("report: "))
            .expect("report line");
        assert!(report.contains("hdr_policy=preserve"), "{report}");
        assert!(
            report.contains("hdr_output=pq:bt2020:target=10000"),
            "{report}"
        );

        // --hdr=preserve refuses WebP and explicit 8-bit AVIF/JXL with exit 1 + hdr-transfer.
        for args in [
            vec![
                avif_in.as_str(),
                out_webp.to_str().unwrap(),
                "16",
                "12",
                "--hdr=preserve",
            ],
            vec![
                jxl_in.as_str(),
                out_webp.to_str().unwrap(),
                "16",
                "12",
                "--hdr=preserve",
            ],
            vec![
                avif_in.as_str(),
                out_avif.to_str().unwrap(),
                "16",
                "12",
                "--hdr=preserve",
                "--avif-depth=8",
            ],
            vec![
                jxl_in.as_str(),
                out_jxl.to_str().unwrap(),
                "16",
                "12",
                "--hdr=preserve",
                "--jxl-depth=8",
            ],
        ] {
            let res = ferrisma(&args);
            assert_eq!(
                res.status.code(),
                Some(1),
                "{args:?}: {}",
                text(&res.stderr)
            );
            assert!(
                text(&res.stderr).contains("failure: kind=unsupported-color reason=hdr-transfer"),
                "{args:?}: {}",
                text(&res.stderr)
            );
        }

        // --hdr=tonemap --hdr-hlg-mode=scene reports :scene on JXL HLG.
        let res = ferrisma(&[
            &jxl_in,
            out_webp.to_str().unwrap(),
            "16",
            "12",
            "--hdr=tonemap",
            "--hdr-hlg-mode=scene",
        ]);
        assert_eq!(res.status.code(), Some(0), "{}", text(&res.stderr));
        let stdout = text(&res.stdout);
        let report = stdout
            .lines()
            .find(|l| l.starts_with("report: "))
            .expect("report line");
        assert!(report.contains(":scene "), "{report}");

        // --hdr-hlg-mode without --hdr=tonemap (or with --hdr=preserve) is exit 2.
        for args in [
            vec![
                jxl_in.as_str(),
                out_webp.to_str().unwrap(),
                "16",
                "12",
                "--hdr-hlg-mode=scene",
            ],
            vec![
                jxl_in.as_str(),
                out_jxl.to_str().unwrap(),
                "16",
                "12",
                "--hdr=preserve",
                "--hdr-hlg-mode=scene",
            ],
        ] {
            let res = ferrisma(&args);
            assert_eq!(res.status.code(), Some(2), "{args:?}");
        }

        let _ = fs::remove_file(out_avif);
        let _ = fs::remove_file(out_jxl);
        let _ = fs::remove_file(out_webp);
    }
}

// ---------------------------------------------------------------------------
// HDR-to-HDR pass-through, cross-format AVIF <-> JXL roundtrip, linear-light
// HDR resizing, scene vs display HLG, reference white symmetry, HDR metadata
// (clli / intensity_target), and Recipe multi-target HDR preservation.

#[cfg(all(
    feature = "avif-read",
    feature = "avif-write",
    feature = "jpeg-xl-read",
    feature = "jpeg-xl-write",
    feature = "webp-write"
))]
mod hdr_passthrough_and_symmetry {
    use super::*;
    use std::num::NonZeroUsize;

    use ferrisma::pipeline::{
        EncodeError, EncodeRequest, EncodedImage, EncoderBackend, Engine, ExecutionPath,
        NativeYuvPolicy, ResizeOptions, RowEncoder, transcode_with,
    };
    use ferrisma::recipe::Source;
    use ferrisma_avif_read::{Codec as AvifCodec, Decoder as AvifReader, Samples as AvifSamples};
    use ferrisma_avif_write::{
        Chroma as WriteChroma, ChromaSamplePosition as WriteChromaPos,
        ContentLightLevel as WriteClli, YuvConfig, YuvFrame, YuvRange as WriteYuvRange,
    };
    use ferrisma_jxl_decoder::{
        ColorSpace as JxlColorSpace, Primaries as JxlPrimaries, TransferFunction as JxlTransferFn,
        WhitePoint as JxlWhitePoint,
    };
    use ferrisma_jxl_encoder::{
        Alpha as JxlAlpha, Color as JxlColor, ColorChannels as JxlChannels,
        ImageInfo as JxlImageInfo, encode_lossless_u16_with_intensity,
    };

    /// Encode a lossless 10-bit or 12-bit identity-RGB AVIF with explicit CICP
    /// and optional `clli`.
    fn encode_hdr_avif(
        width: u32,
        height: u32,
        depth: u8,
        primaries: u16,
        transfer: u16,
        has_alpha: bool,
        clli: Option<(u16, u16)>,
        pixel_fn: impl Fn(u32, u32) -> [u16; 4],
    ) -> Vec<u8> {
        let config = YuvConfig {
            width,
            height,
            has_alpha,
            quality: 100,
            alpha_quality: 100,
            speed: 10,
            threads: 1,
            chroma: WriteChroma::Yuv444,
            depth,
            range: WriteYuvRange::Full,
            chroma_sample_position: WriteChromaPos::Unknown,
            color_primaries: primaries,
            transfer_characteristics: transfer,
            matrix_coefficients: 0, // Identity GBR -> Y=G, U=B, V=R
        };
        let write_clli = clli.map(|(max_cll, max_pall)| WriteClli { max_cll, max_pall });
        let mut frame = YuvFrame::new_with_clli(config, write_clli).unwrap();
        let mut g_row = vec![0_u16; width as usize];
        let mut b_row = vec![0_u16; width as usize];
        let mut r_row = vec![0_u16; width as usize];
        let mut a_row = vec![0_u16; width as usize];
        for y in 0..height {
            for x in 0..width {
                let [r, g, b, a] = pixel_fn(x, y);
                r_row[x as usize] = r;
                g_row[x as usize] = g;
                b_row[x as usize] = b;
                a_row[x as usize] = a;
            }
            frame.write_y_row_u16(y, &g_row).unwrap();
            frame.write_u_row_u16(y, &b_row).unwrap();
            frame.write_v_row_u16(y, &r_row).unwrap();
            if has_alpha {
                frame.write_alpha_row_u16(y, &a_row).unwrap();
            }
        }
        frame.finish().unwrap()
    }

    /// Encode a lossless 10-bit or 12-bit HDR JPEG XL with explicit enum color
    /// and optional `intensity_target`.
    fn encode_hdr_jxl(
        width: u32,
        height: u32,
        depth: u8,
        color: JxlColor,
        has_alpha: bool,
        intensity_target: Option<f32>,
        pixel_fn: impl Fn(u32, u32) -> [u16; 4],
    ) -> Vec<u8> {
        let info = JxlImageInfo {
            width,
            height,
            channels: JxlChannels::Rgb,
            color,
            alpha: if has_alpha {
                JxlAlpha::Straight8
            } else {
                JxlAlpha::None
            },
            bits_per_sample: depth,
        };
        let channels = if has_alpha { 4 } else { 3 };
        let mut pixels = Vec::with_capacity(width as usize * height as usize * channels);
        for y in 0..height {
            for x in 0..width {
                let [r, g, b, a] = pixel_fn(x, y);
                pixels.push(r);
                pixels.push(g);
                pixels.push(b);
                if has_alpha {
                    pixels.push(a);
                }
            }
        }
        let mut out = Vec::new();
        encode_lossless_u16_with_intensity(info, intensity_target, &pixels, &mut out, 1 << 24)
            .unwrap();
        out
    }

    /// Decode an AVIF output into `(info, normalized_f32_samples, channels)`.
    fn decode_avif_f32(bytes: &[u8]) -> (ferrisma_avif_read::ImageInfo, Vec<f32>, usize) {
        let (mut reader, info) = AvifReader::parse_with(bytes, 1 << 24, AvifCodec::Dav1d).unwrap();
        let samples = AvifSamples::rgb(info.alpha);
        let ch = samples.channels();
        let mut raw = vec![0_u16; info.width as usize * info.height as usize * ch];
        reader
            .decode_u16(&mut raw, info.width, info.height, info.alpha)
            .unwrap();
        let norm: Vec<f32> = raw.into_iter().map(|v| f32::from(v) / 65535.0).collect();
        (info, norm, ch)
    }

    /// Decode a JPEG XL output into `(info, f32_samples, channels)`.
    fn decode_jxl_f32(bytes: &[u8]) -> (ferrisma_jxl_decoder::ImageInfo, Vec<f32>, usize) {
        let info = ferrisma_jxl_decoder::inspect(bytes, 1 << 24).unwrap();
        let mut out = vec![0_f32; info.sample_count().unwrap()];
        ferrisma_jxl_decoder::decode_into(bytes, &info, &mut out, 1 << 24).unwrap();
        let ch = info.channels as usize;
        (info, out, ch)
    }

    fn pixel_at(samples: &[f32], width: u32, ch: usize, x: u32, y: u32) -> [f32; 4] {
        let base = (y as usize * width as usize + x as usize) * ch;
        [
            samples[base],
            samples[base + 1],
            samples[base + 2],
            if ch == 4 { samples[base + 3] } else { 1.0 },
        ]
    }

    /// ST 2084 PQ EOTF in cd/m^2 for verifying decoded HDR output luminance.
    fn pq_nits(e: f32) -> f64 {
        let e = f64::from(e.clamp(0.0, 1.0));
        let m1 = 2610.0 / 16384.0;
        let m2 = (2523.0 / 4096.0) * 128.0;
        let c1 = 3424.0 / 4096.0;
        let c2 = (2413.0 / 4096.0) * 32.0;
        let c3 = (2392.0 / 4096.0) * 32.0;
        let ep = e.powf(1.0 / m2);
        let num = (ep - c1).max(0.0);
        let den = c2 - c3 * ep;
        (num / den).powf(1.0 / m1) * 10_000.0
    }

    #[test]
    fn hdr_passthrough_roundtrips_pq_and_hlg_across_avif_and_jxl_with_crop_and_linear_resize() {
        // 16x16 image with:
        //   left half (x < 8): diffuse white (~203 nits: PQ 10-bit code 594; HLG 75% code 767)
        //   right half (x >= 8): bright HDR peak (4000 nits: PQ 10-bit code 922; HLG 100% code 1023)
        let pq_avif = encode_hdr_avif(16, 16, 10, 9, 16, false, None, |x, _| {
            if x < 8 {
                [594, 594, 594, 1023]
            } else {
                [922, 922, 922, 1023]
            }
        });
        let pq_jxl = encode_hdr_jxl(16, 16, 10, JxlColor::Bt2100Pq, false, None, |x, _| {
            if x < 8 {
                [594, 594, 594, 1023]
            } else {
                [922, 922, 922, 1023]
            }
        });
        let hlg_avif = encode_hdr_avif(16, 16, 10, 9, 18, false, None, |x, _| {
            if x < 8 {
                [767, 767, 767, 1023]
            } else {
                [1023, 1023, 1023, 1023]
            }
        });
        let hlg_jxl = encode_hdr_jxl(16, 16, 10, JxlColor::Bt2100Hlg, false, None, |x, _| {
            if x < 8 {
                [767, 767, 767, 1023]
            } else {
                [1023, 1023, 1023, 1023]
            }
        });

        let avif_high_q =
            OutputSettings::Avif(AvifOptions::default().with_quality(95).with_speed(8));
        let jxl_lossless =
            OutputSettings::JpegXl(JpegXlOptions::Lossless(JpegXlLossless::default()));
        let jxl_lossy = OutputSettings::JpegXl(JpegXlOptions::Lossy(
            JpegXlLossy::default().with_distance(0.2),
        ));

        // Crop central 12x12 (x=2..14, y=2..14) so left half (x<6) is diffuse white
        // and right half (x>=6) is HDR peak, then resize to 8x8 with linear-light Lanczos3.
        let crop = Crop::new(2, 2, 12, 12);

        for (label, in_fmt, in_bytes, expected_transfer) in [
            (
                "pq-avif",
                ImageFormat::Avif,
                pq_avif.as_slice(),
                HdrTransfer::Pq,
            ),
            (
                "pq-jxl",
                ImageFormat::JpegXl,
                pq_jxl.as_slice(),
                HdrTransfer::Pq,
            ),
            (
                "hlg-avif",
                ImageFormat::Avif,
                hlg_avif.as_slice(),
                HdrTransfer::Hlg,
            ),
            (
                "hlg-jxl",
                ImageFormat::JpegXl,
                hlg_jxl.as_slice(),
                HdrTransfer::Hlg,
            ),
        ] {
            for (out_label, out_settings) in [
                ("avif", avif_high_q.clone()),
                ("jxl-lossless", jxl_lossless.clone()),
                ("jxl-lossy", jxl_lossy.clone()),
            ] {
                let opts = TransformOptions::new(OutputGeometry::Exact {
                    width: 8,
                    height: 8,
                })
                .with_crop(Some(crop))
                .with_filter(ResizeFilter::Lanczos3)
                .with_output(out_settings)
                .with_profile_policy(InputProfilePolicy::Strict)
                .with_hdr_policy(HdrPolicy::Preserve)
                .with_transform_threads(Threads::ONE);
                let out = transcode(in_bytes, in_fmt, &opts)
                    .unwrap_or_else(|e| panic!("{label} -> {out_label}: {e}"));

                assert_eq!(
                    out.report.hdr_policy,
                    HdrPolicy::Preserve,
                    "{label} -> {out_label}"
                );
                assert_eq!(out.report.hdr_tone_mapping, None, "{label} -> {out_label}");
                assert_eq!(out.report.output_depth, 10, "{label} -> {out_label}");
                assert!(
                    !out.report.discarded.contains(Discarded::HdrDynamicRange),
                    "{label} -> {out_label}"
                );
                let hdr_out = out.report.hdr_output.expect("hdr_output report");
                assert_eq!(
                    hdr_out.transfer, expected_transfer,
                    "{label} -> {out_label}"
                );
                assert_eq!(
                    hdr_out.primaries,
                    HdrPrimaries::Bt2020,
                    "{label} -> {out_label}"
                );

                // Single-thread vs multi-thread bit-identity for lossless JXL & AVIF.
                if out_label == "jxl-lossless" {
                    let mt = transcode(
                        in_bytes,
                        in_fmt,
                        &opts
                            .clone()
                            .with_transform_threads(Threads::Count(NonZeroUsize::new(4).unwrap())),
                    )
                    .unwrap();
                    assert_eq!(out.bytes, mt.bytes, "MT parity {label} -> {out_label}");
                }

                // Verify decoded container CICP + preserved HDR highlight luminance!
                let (diffuse, peak) = match out.format {
                    OutputFormat::Avif => {
                        let (info, samples, ch) = decode_avif_f32(&out.bytes);
                        assert_eq!(info.depth, 10, "{label} -> {out_label}");
                        assert_eq!(info.primaries, 9, "{label} -> {out_label}");
                        assert_eq!(
                            info.transfer,
                            if expected_transfer == HdrTransfer::Pq {
                                16
                            } else {
                                18
                            },
                            "{label} -> {out_label}"
                        );
                        assert_eq!(info.matrix, 9, "{label} -> {out_label}");
                        assert!(info.full_range, "{label} -> {out_label}");
                        (
                            pixel_at(&samples, info.width, ch, 1, 4)[0],
                            pixel_at(&samples, info.width, ch, 6, 4)[0],
                        )
                    }
                    OutputFormat::JpegXl => {
                        let (info, samples, ch) = decode_jxl_f32(&out.bytes);
                        assert_eq!(info.bits_per_sample, 10, "{label} -> {out_label}");
                        let enc = info.data_encoding.expect("enum encoding");
                        assert_eq!(enc.color_space, JxlColorSpace::Rgb);
                        assert_eq!(enc.white_point, JxlWhitePoint::D65);
                        assert_eq!(enc.primaries, JxlPrimaries::Bt2100);
                        assert_eq!(
                            enc.transfer,
                            if expected_transfer == HdrTransfer::Pq {
                                JxlTransferFn::Pq
                            } else {
                                JxlTransferFn::Hlg
                            },
                            "{label} -> {out_label}"
                        );
                        (
                            pixel_at(&samples, info.width, ch, 1, 4)[0],
                            pixel_at(&samples, info.width, ch, 6, 4)[0],
                        )
                    }
                    _ => unreachable!(),
                };

                if expected_transfer == HdrTransfer::Pq {
                    // Diffuse white ~203 nits, HDR peak ~4000 nits (definitely NOT clipped to SDR!).
                    let diffuse_nits = pq_nits(diffuse);
                    let peak_nits = pq_nits(peak);
                    assert!(
                        (diffuse_nits - 203.0).abs() < 25.0,
                        "{label} -> {out_label}: diffuse={diffuse_nits:.1} nits (signal={diffuse})"
                    );
                    assert!(
                        peak_nits > 3200.0 && peak_nits < 4500.0,
                        "{label} -> {out_label}: peak={peak_nits:.1} nits (signal={peak})"
                    );
                } else {
                    // HLG 75% diffuse vs 100% peak remain well separated.
                    assert!(
                        (diffuse - 0.75).abs() < 0.04,
                        "{label} -> {out_label}: hlg diffuse={diffuse}"
                    );
                    assert!(peak > 0.95, "{label} -> {out_label}: hlg peak={peak}");
                }
            }
        }
    }

    #[test]
    fn hdr_passthrough_linear_light_resize_averages_optical_luminance_not_gamma_codewords() {
        // Alternating black (0 nits, PQ 0) and 1000-nit (PQ 769/1023) vertical
        // stripes resized 2x horizontally with Area filter:
        //   - True optical linear-light average = 500 nits -> PQ signal ~= 0.6765 (code ~692)
        //   - Naive gamma-domain average would be (0 + 0.7518)/2 = 0.3759 (code ~385, ~26 nits!)
        let pq_avif = encode_hdr_avif(16, 8, 10, 9, 16, false, None, |x, _| {
            if x % 2 == 0 {
                [0, 0, 0, 1023]
            } else {
                [769, 769, 769, 1023]
            }
        });
        let pq_jxl = encode_hdr_jxl(16, 8, 10, JxlColor::Bt2100Pq, false, None, |x, _| {
            if x % 2 == 0 {
                [0, 0, 0, 1023]
            } else {
                [769, 769, 769, 1023]
            }
        });

        for precision in [WorkingPrecision::F32, WorkingPrecision::F64Reference] {
            let opts = TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_filter(ResizeFilter::Area)
            .with_precision(precision)
            .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
                JpegXlLossless::default(),
            )))
            .with_profile_policy(InputProfilePolicy::Strict)
            .with_hdr_policy(HdrPolicy::Preserve)
            .with_transform_threads(Threads::ONE);

            let from_avif = transcode(&pq_avif, ImageFormat::Avif, &opts).unwrap();
            let from_jxl = transcode(&pq_jxl, ImageFormat::JpegXl, &opts).unwrap();
            assert_eq!(
                from_avif.bytes, from_jxl.bytes,
                "AVIF and JXL inputs with identical 10-bit PQ codewords must produce byte-identical lossless HDR JXL ({precision:?})"
            );

            let (info, samples, ch) = decode_jxl_f32(&from_avif.bytes);
            let px = pixel_at(&samples, info.width, ch, 4, 4);
            let nits = pq_nits(px[0]);
            assert!(
                (nits - 500.0).abs() < 12.0,
                "expected ~500 nits optical average, got {nits:.1} nits (signal={}) under {precision:?}",
                px[0]
            );
        }
    }

    #[test]
    fn hdr_passthrough_preserves_12bit_and_straight_alpha_and_all_primaries() {
        // 12-bit Display P3 PQ with 50% straight alpha -> 12-bit AVIF and 12-bit JXL.
        // 203 nits in 12-bit PQ: 0.580689 * 4095 ~= 2378; alpha 50% = 2048.
        let p3_pq_12 = encode_hdr_avif(8, 8, 12, 12, 16, true, None, |_, _| {
            [2378, 2378, 2378, 2048]
        });

        // 12-bit AVIF -> 12-bit AVIF
        let avif_out = transcode(
            &p3_pq_12,
            ImageFormat::Avif,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::Avif(
                AvifOptions::default()
                    .with_quality(100)
                    .with_alpha_quality(100)
                    .with_speed(10),
            ))
            .with_hdr_policy(HdrPolicy::Preserve)
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert_eq!(avif_out.report.input_depth, 12);
        assert_eq!(avif_out.report.output_depth, 12);
        assert!(
            !avif_out
                .report
                .discarded
                .contains(Discarded::PrecisionReduced)
        );
        let (a_info, a_samples, a_ch) = decode_avif_f32(&avif_out.bytes);
        assert_eq!(a_info.depth, 12);
        assert_eq!(a_info.primaries, 12);
        assert_eq!(a_info.transfer, 16);
        assert_eq!(a_info.matrix, 1); // BT.709 matrix for Display P3
        assert!(a_info.alpha);
        let a_px = pixel_at(&a_samples, a_info.width, a_ch, 4, 4);
        assert!((pq_nits(a_px[0]) - 203.0).abs() < 15.0, "avif px={a_px:?}");
        assert!((a_px[3] - 0.5).abs() < 0.02, "avif alpha={a_px:?}");

        // 12-bit AVIF -> 12-bit lossless JXL
        let jxl_out = transcode(
            &p3_pq_12,
            ImageFormat::Avif,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
                JpegXlLossless::default(),
            )))
            .with_hdr_policy(HdrPolicy::Preserve)
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert_eq!(jxl_out.report.output_depth, 12);
        let (j_info, j_samples, j_ch) = decode_jxl_f32(&jxl_out.bytes);
        assert_eq!(j_info.bits_per_sample, 12);
        let enc = j_info.data_encoding.unwrap();
        assert_eq!(enc.primaries, JxlPrimaries::P3);
        assert_eq!(enc.transfer, JxlTransferFn::Pq);
        let j_px = pixel_at(&j_samples, j_info.width, j_ch, 4, 4);
        assert!((pq_nits(j_px[0]) - 203.0).abs() < 3.0, "jxl px={j_px:?}");
        assert!((j_px[3] - 0.5).abs() < 0.005, "jxl alpha={j_px:?}");

        // Also verify sRGB primaries (1) + HLG (18) roundtrips across JXL -> AVIF.
        let srgb_hlg = encode_hdr_jxl(8, 8, 10, JxlColor::SrgbHlg, false, None, |_, _| {
            [767, 767, 767, 1023]
        });
        let srgb_hlg_avif = transcode(
            &srgb_hlg,
            ImageFormat::JpegXl,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::Avif(AvifOptions::default().with_speed(10)))
            .with_hdr_policy(HdrPolicy::Preserve)
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        let (sh_info, _, _) = decode_avif_f32(&srgb_hlg_avif.bytes);
        assert_eq!(
            (sh_info.primaries, sh_info.transfer, sh_info.matrix),
            (1, 18, 1)
        );
    }

    #[test]
    fn hdr_passthrough_refuses_sdr_only_outputs_and_8bit_depth_identically_across_avif_and_jxl() {
        struct SdrOnlyAvifBackend;
        impl EncoderBackend for SdrOnlyAvifBackend {
            fn format(&self) -> OutputFormat {
                OutputFormat::Avif
            }
            fn name(&self) -> &'static str {
                "test-sdr-only-avif"
            }
            fn row_depths(&self) -> &'static [u8] {
                &[8, 10]
            }
            fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
                unreachable!("must be refused before begin()")
            }
        }

        let avif_pq = read(&format!("{AVIF_UPSTREAM}colors_hdr_rec2020.avif"));
        let jxl_hlg = read(&format!("{JXL_LOCAL}lossless-hlg.jxl"));

        let refused_outputs = [
            ("webp", OutputSettings::default_for(OutputFormat::WebP)),
            (
                "avif-8bit",
                OutputSettings::Avif(AvifOptions::default().with_depth(BitDepth::Exact(8))),
            ),
            (
                "jxl-8bit",
                OutputSettings::JpegXl(JpegXlOptions::Lossy(
                    JpegXlLossy::default().with_depth(BitDepth::Exact(8)),
                )),
            ),
            (
                "jxl-9bit",
                OutputSettings::JpegXl(JpegXlOptions::Lossless(
                    JpegXlLossless::default().with_depth(BitDepth::Exact(9)),
                )),
            ),
        ];

        for (in_label, in_fmt, in_bytes) in [
            ("avif-pq", ImageFormat::Avif, avif_pq.as_slice()),
            ("jxl-hlg", ImageFormat::JpegXl, jxl_hlg.as_slice()),
        ] {
            for (out_label, out_settings) in &refused_outputs {
                let opts = TransformOptions::new(OutputGeometry::Exact {
                    width: 8,
                    height: 8,
                })
                .with_output(out_settings.clone())
                .with_hdr_policy(HdrPolicy::Preserve)
                .with_transform_threads(Threads::ONE);
                let err = transcode(in_bytes, in_fmt, &opts).unwrap_err();
                assert_eq!(
                    (err.kind(), err.refusal_reason()),
                    (
                        ProcessingErrorKind::UnsupportedColor,
                        Some(RefusalReason::HdrTransfer)
                    ),
                    "{in_label} -> {out_label}"
                );
            }

            // SDR-only external backend is refused before begin().
            let opts = TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::Avif(
                AvifOptions::default().with_depth(BitDepth::Exact(10)),
            ))
            .with_hdr_policy(HdrPolicy::Preserve)
            .with_transform_threads(Threads::ONE);
            let err = transcode_with(in_bytes, in_fmt, &opts, &SdrOnlyAvifBackend).unwrap_err();
            assert_eq!(
                (err.kind(), err.refusal_reason()),
                (
                    ProcessingErrorKind::UnsupportedColor,
                    Some(RefusalReason::HdrTransfer)
                ),
                "{in_label} -> SdrOnlyAvifBackend"
            );
        }

        // 8-bit HDR fixture (lossless-pq.jxl) with FollowInput promotes to 10-bit cleanly!
        let jxl_8bit_pq = read(&format!("{JXL_LOCAL}lossless-pq.jxl"));
        let promoted = transcode(
            &jxl_8bit_pq,
            ImageFormat::JpegXl,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::Avif(AvifOptions::default().with_speed(10)))
            .with_hdr_policy(HdrPolicy::Preserve)
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert_eq!(promoted.report.output_depth, 10);
        assert_eq!(
            promoted.report.hdr_output.unwrap().transfer,
            HdrTransfer::Pq
        );

        // SDR inputs under HdrPolicy::Preserve succeed unaffected even to WebP.
        for (fmt, path) in [
            (
                ImageFormat::Avif,
                format!("{AVIF_UPSTREAM}colors_sdr_srgb.avif"),
            ),
            (ImageFormat::JpegXl, "tests/fixtures/sample.jxl".to_owned()),
        ] {
            let out = transcode(
                &read(&path),
                fmt,
                &TransformOptions::new(OutputGeometry::Exact {
                    width: 8,
                    height: 8,
                })
                .with_output(OutputSettings::default_for(OutputFormat::WebP))
                .with_hdr_policy(HdrPolicy::Preserve)
                .with_transform_threads(Threads::ONE),
            )
            .unwrap();
            assert_eq!(out.report.hdr_output, None, "{path}");
            assert_eq!(out.report.hdr_tone_mapping, None, "{path}");
            assert!(!out.report.discarded.contains(Discarded::HdrDynamicRange));
        }

        // Unsupported HDR primaries and embedded HDR ICC remain refused under Preserve.
        for name in ["lossless-custom-pq.jxl", "lossless-e-white-pq.jxl"] {
            let err = transcode(
                &read(&format!("{JXL_LOCAL}{name}")),
                ImageFormat::JpegXl,
                &TransformOptions::new(OutputGeometry::Exact {
                    width: 8,
                    height: 8,
                })
                .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
                    JpegXlLossless::default(),
                )))
                .with_hdr_policy(HdrPolicy::Preserve)
                .with_transform_threads(Threads::ONE),
            )
            .unwrap_err();
            assert_eq!(
                (err.kind(), err.refusal_reason()),
                (
                    ProcessingErrorKind::UnsupportedColor,
                    Some(RefusalReason::HdrTransfer)
                ),
                "{name}"
            );
        }
    }

    #[test]
    fn hdr_tonemap_reference_white_and_hlg_scene_vs_display_mode_match_identically_across_avif_and_jxl()
     {
        // Identical 10-bit PQ & HLG images in AVIF and JXL.
        let pq_avif = encode_hdr_avif(8, 8, 10, 9, 16, false, None, |x, _| {
            if x < 4 {
                [594, 594, 594, 1023]
            } else {
                [769, 769, 769, 1023]
            }
        });
        let pq_jxl = encode_hdr_jxl(8, 8, 10, JxlColor::Bt2100Pq, false, None, |x, _| {
            if x < 4 {
                [594, 594, 594, 1023]
            } else {
                [769, 769, 769, 1023]
            }
        });
        let hlg_avif = encode_hdr_avif(8, 8, 10, 9, 18, false, None, |x, _| {
            if x < 4 {
                [512, 512, 512, 1023]
            } else {
                [767, 767, 767, 1023]
            }
        });
        let hlg_jxl = encode_hdr_jxl(8, 8, 10, JxlColor::Bt2100Hlg, false, None, |x, _| {
            if x < 4 {
                [512, 512, 512, 1023]
            } else {
                [767, 767, 767, 1023]
            }
        });

        // Reference whites 100, 203, 300 nits on PQ: exact byte-identity between AVIF and JXL
        // and monotonic diffuse-white brightness (100 > 203 > 300).
        let mut diffuse_levels = Vec::new();
        for white in [100.0_f32, 203.0, 300.0] {
            let opts = TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
                JpegXlLossless::default().with_depth(BitDepth::Exact(8)),
            )))
            .with_hdr_policy(HdrPolicy::ToneMapToSdr(
                HdrToneMapOptions::default().with_reference_white_nits(white),
            ))
            .with_transform_threads(Threads::ONE);
            let a = transcode(&pq_avif, ImageFormat::Avif, &opts).unwrap();
            let j = transcode(&pq_jxl, ImageFormat::JpegXl, &opts).unwrap();
            assert_eq!(a.bytes, j.bytes, "PQ tonemap parity at white={white}");
            assert_eq!(a.report.hdr_tone_mapping, j.report.hdr_tone_mapping);
            assert_eq!(a.report.hdr_tone_mapping.unwrap().hlg_mode, None);

            let (info, samples, ch) = decode_jxl_f32(&a.bytes);
            diffuse_levels.push(pixel_at(&samples, info.width, ch, 1, 4)[0]);
        }
        assert!(
            diffuse_levels[0] > diffuse_levels[1] && diffuse_levels[1] > diffuse_levels[2],
            "expected white=100 > white=203 > white=300, got {diffuse_levels:?}"
        );

        // HLG DisplayReferred (OOTF gamma 1.2) vs SceneReferred (no OOTF):
        // exact byte-identity between AVIF and JXL, distinct tones between modes!
        let mut hlg_midtones = Vec::new();
        for mode in [
            HlgReferenceMode::DisplayReferred,
            HlgReferenceMode::SceneReferred,
        ] {
            let opts = TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
                JpegXlLossless::default().with_depth(BitDepth::Exact(8)),
            )))
            .with_hdr_policy(HdrPolicy::ToneMapToSdr(
                HdrToneMapOptions::default().with_hlg_mode(mode),
            ))
            .with_transform_threads(Threads::ONE);
            let a = transcode(&hlg_avif, ImageFormat::Avif, &opts).unwrap();
            let j = transcode(&hlg_jxl, ImageFormat::JpegXl, &opts).unwrap();
            assert_eq!(a.bytes, j.bytes, "HLG tonemap parity under {mode:?}");
            assert_eq!(a.report.hdr_tone_mapping, j.report.hdr_tone_mapping);
            assert_eq!(a.report.hdr_tone_mapping.unwrap().hlg_mode, Some(mode));

            let (info, samples, ch) = decode_jxl_f32(&a.bytes);
            hlg_midtones.push(pixel_at(&samples, info.width, ch, 1, 4)[0]);
        }
        // Display-referred HLG applies gamma 1.2 OOTF (< 1 on midtones), so scene-referred
        // midtones (E'=0.5 -> E=1/12) are brighter than display-referred (Y^0.2 * E)!
        assert!(
            hlg_midtones[1] > hlg_midtones[0] + 0.05,
            "expected SceneReferred > DisplayReferred on HLG midtone, got {hlg_midtones:?}"
        );
    }

    #[test]
    fn hdr_metadata_clli_and_jxl_intensity_target_preserved_or_reported_as_discarded() {
        // 1. 10-bit PQ AVIF carrying clli (maxCLL=1000, maxFALL=400).
        let avif_with_clli = encode_hdr_avif(8, 8, 10, 9, 16, false, Some((1000, 400)), |_, _| {
            [594, 594, 594, 1023]
        });

        // AVIF -> AVIF Preserve: clli roundtrips verbatim, HdrMetadata & UnknownContainerData absent!
        let avif_to_avif = transcode(
            &avif_with_clli,
            ImageFormat::Avif,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::Avif(AvifOptions::default().with_speed(10)))
            .with_hdr_policy(HdrPolicy::Preserve)
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert!(
            !avif_to_avif
                .report
                .discarded
                .contains(Discarded::HdrMetadata)
        );
        assert!(
            !avif_to_avif
                .report
                .discarded
                .contains(Discarded::UnknownContainerData)
        );
        assert_eq!(
            avif_to_avif.report.hdr_output.unwrap().clli,
            Some(HdrContentLightLevel {
                max_cll: 1000,
                max_fall: 400,
            })
        );
        let (decoded_avif_info, _, _) = decode_avif_f32(&avif_to_avif.bytes);
        assert_eq!(
            decoded_avif_info.clli,
            Some(ferrisma_avif_read::ContentLightLevel {
                max_cll: 1000,
                max_pall: 400,
            })
        );

        // AVIF (with clli) -> JXL Preserve: JXL cannot carry clli -> Discarded::HdrMetadata!
        let avif_to_jxl = transcode(
            &avif_with_clli,
            ImageFormat::Avif,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
                JpegXlLossless::default(),
            )))
            .with_hdr_policy(HdrPolicy::Preserve)
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert!(
            avif_to_jxl
                .report
                .discarded
                .contains(Discarded::HdrMetadata)
        );
        assert!(
            !avif_to_jxl
                .report
                .discarded
                .contains(Discarded::UnknownContainerData)
        );
        assert_eq!(avif_to_jxl.report.hdr_output.unwrap().clli, None);

        // AVIF (with clli) -> WebP ToneMapToSdr: BOTH HdrDynamicRange AND HdrMetadata!
        let avif_to_sdr = transcode(
            &avif_with_clli,
            ImageFormat::Avif,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert!(
            avif_to_sdr
                .report
                .discarded
                .contains(Discarded::HdrDynamicRange)
        );
        assert!(
            avif_to_sdr
                .report
                .discarded
                .contains(Discarded::HdrMetadata)
        );

        // 2. 10-bit PQ JXL carrying custom intensity_target = 4000.0 cd/m^2.
        let jxl_4000 = encode_hdr_jxl(8, 8, 10, JxlColor::Bt2100Pq, false, Some(4000.0), |_, _| {
            [594, 594, 594, 1023]
        });

        // JXL -> JXL Preserve (lossless & lossy): preserves 4000.0, HdrMetadata absent!
        for jxl_opts in [
            JpegXlOptions::Lossless(JpegXlLossless::default()),
            JpegXlOptions::Lossy(JpegXlLossy::default()),
        ] {
            let j2j = transcode(
                &jxl_4000,
                ImageFormat::JpegXl,
                &TransformOptions::new(OutputGeometry::Exact {
                    width: 8,
                    height: 8,
                })
                .with_output(OutputSettings::JpegXl(jxl_opts))
                .with_hdr_policy(HdrPolicy::Preserve)
                .with_transform_threads(Threads::ONE),
            )
            .unwrap();
            assert!(!j2j.report.discarded.contains(Discarded::HdrMetadata));
            assert_eq!(
                j2j.report.hdr_output.unwrap().intensity_target_nits,
                Some(4000.0)
            );
            let (j_info, _, _) = decode_jxl_f32(&j2j.bytes);
            assert_eq!(j_info.intensity_target, 4000.0);
        }

        // JXL (custom 4000.0) -> AVIF Preserve: AVIF cannot carry intensity_target -> Discarded::HdrMetadata!
        let j2a = transcode(
            &jxl_4000,
            ImageFormat::JpegXl,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::Avif(AvifOptions::default().with_speed(10)))
            .with_hdr_policy(HdrPolicy::Preserve)
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert!(j2a.report.discarded.contains(Discarded::HdrMetadata));

        // Standard 10000.0 PQ JXL -> AVIF Preserve: standard ST 2084 peak, NOT reported as discarded!
        let jxl_std = encode_hdr_jxl(
            8,
            8,
            10,
            JxlColor::Bt2100Pq,
            false,
            Some(10_000.0),
            |_, _| [594, 594, 594, 1023],
        );
        let j_std_to_avif = transcode(
            &jxl_std,
            ImageFormat::JpegXl,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::Avif(AvifOptions::default().with_speed(10)))
            .with_hdr_policy(HdrPolicy::Preserve)
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert!(
            !j_std_to_avif
                .report
                .discarded
                .contains(Discarded::HdrMetadata)
        );
    }

    #[test]
    fn recipe_hdr_preserve_produces_avif_and_jxl_in_one_decode_and_refuses_webp() {
        let engine = Engine::new(Threads::ONE).unwrap();
        let avif_with_clli =
            encode_hdr_avif(16, 16, 10, 9, 16, false, Some((1000, 400)), |x, _| {
                if x < 8 {
                    [594, 594, 594, 1023]
                } else {
                    [922, 922, 922, 1023]
                }
            });

        let recipe = Recipe::new()
            .variant(RecipeCrop::full())
            .widths([12, 8])
            .formats([OutputFormat::Avif, OutputFormat::JpegXl])
            .with_filter(ResizeFilter::Lanczos3)
            .with_profile_policy(InputProfilePolicy::Strict)
            .with_hdr_policy(HdrPolicy::Preserve);

        let run = engine
            .run(Source::bytes(&avif_with_clli, ImageFormat::Avif), &recipe)
            .unwrap();
        assert_eq!(run.report.decoder_requests, 1);
        assert_eq!(run.targets.len(), 4);

        for target in &run.targets {
            let hdr_out = target.report.hdr_output.expect("hdr_output");
            assert_eq!(hdr_out.transfer, HdrTransfer::Pq);
            assert_eq!(hdr_out.primaries, HdrPrimaries::Bt2020);
            assert!(!target.report.discarded.contains(Discarded::HdrDynamicRange));
            match target.format {
                OutputFormat::Avif => {
                    assert_eq!(
                        hdr_out.clli,
                        Some(HdrContentLightLevel {
                            max_cll: 1000,
                            max_fall: 400
                        })
                    );
                    assert!(!target.report.discarded.contains(Discarded::HdrMetadata));
                }
                OutputFormat::JpegXl => {
                    assert_eq!(hdr_out.clli, None);
                    assert!(target.report.discarded.contains(Discarded::HdrMetadata));
                }
                _ => unreachable!(),
            }

            // Byte-identical to standalone transcode!
            let variant = &recipe.variants()[target.variant_index];
            let settings = variant.quality_for(target.width).resolve_settings(
                target.format,
                target.density,
                recipe.encoder_overrides(),
            );
            let standalone = transcode(
                &avif_with_clli,
                ImageFormat::Avif,
                &TransformOptions::new(OutputGeometry::Resize(
                    ResizeOptions::default().with_width(target.width),
                ))
                .with_crop(Some(target.crop))
                .with_output(settings)
                .with_filter(ResizeFilter::Lanczos3)
                .with_profile_policy(InputProfilePolicy::Strict)
                .with_hdr_policy(HdrPolicy::Preserve)
                .with_transform_threads(Threads::ONE),
            )
            .unwrap();
            assert_eq!(target.bytes, standalone.bytes);
        }

        // Including WebP in an HdrPolicy::Preserve recipe refuses HDR input cleanly!
        let bad_recipe = Recipe::new()
            .variant(RecipeCrop::full())
            .widths([8])
            .formats([OutputFormat::Avif, OutputFormat::WebP])
            .with_hdr_policy(HdrPolicy::Preserve);
        let err = engine
            .run(
                Source::bytes(&avif_with_clli, ImageFormat::Avif),
                &bad_recipe,
            )
            .unwrap_err();
        assert_eq!(
            (err.kind(), err.refusal_reason()),
            (
                ProcessingErrorKind::UnsupportedColor,
                Some(RefusalReason::HdrTransfer)
            )
        );
    }

    #[test]
    fn native_yuv_strict_refuses_hdr_preserve_while_fallback_preserves_hdr_in_linear_rgb() {
        let avif = read(&format!("{AVIF_UPSTREAM}colors_hdr_rec2020.avif"));
        let base = TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 12,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Avif))
        .with_profile_policy(InputProfilePolicy::Strict)
        .with_hdr_policy(HdrPolicy::Preserve)
        .with_transform_threads(Threads::ONE);

        let strict_err = transcode(
            &avif,
            ImageFormat::Avif,
            &base
                .clone()
                .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict),
        )
        .unwrap_err();
        assert_eq!(
            (strict_err.kind(), strict_err.refusal_reason()),
            (
                ProcessingErrorKind::UnsupportedInput,
                Some(RefusalReason::NativeYuvPrecondition)
            )
        );

        let fallback = transcode(
            &avif,
            ImageFormat::Avif,
            &base.with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback),
        )
        .unwrap();
        assert_eq!(fallback.report.execution_path, ExecutionPath::LinearRgb);
        assert_eq!(
            fallback.report.hdr_output.unwrap().transfer,
            HdrTransfer::Pq
        );
        assert!(
            !fallback
                .report
                .discarded
                .contains(Discarded::HdrDynamicRange)
        );
    }
}
