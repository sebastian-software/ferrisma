//! Integration tests for opt-in HDR PQ and HLG tone mapping, reference white,
//! cross-format parity (ADR-0043), zero silent loss (ADR-0042), Recipe
//! execution, native YUV interaction, and CLI reporting (ADR-0047).
#![allow(dead_code, unused_imports)]

use ferrisma::pipeline::{
    ColorSignal, Discarded, HdrPolicy, HdrPrimaries, HdrToneMapOptions, HdrTransfer, ImageFormat,
    InputProfilePolicy, OutputFormat, OutputGeometry, OutputSettings, ProcessingErrorKind,
    RefusalReason, ResizeFilter, Threads, ToneMapOperator, TransformOptions, WorkingPrecision,
    transcode,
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

    assert_ne!(base.hash(), bt2408.hash());
    assert_ne!(bt2408.hash(), reinhard.hash());
    assert_ne!(bt2408.hash(), white_100.hash());
    assert_ne!(bt2408.hash(), peak_4000.hash());
    assert!(bt2408.canonical_json().contains("\"hdr_policy\""));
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
}
