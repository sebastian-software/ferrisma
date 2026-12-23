//! Parity between `transcode` and `Engine::run` (issue #495, ADR-0042,
//! ADR-0043, ADR-0047).
//!
//! Runs representative `format_parity`, `discarded_report`, HDR, ICC, CICP,
//! grayscale, alpha, bit-depth, and refusal fixtures through both `transcode`
//! and an equivalent one-target `Engine::run` recipe, asserting exact equality
//! on `discarded`, `color_signal`, `input_depth`, `output_depth`,
//! `hdr_tone_mapping`, `hdr_output`, `refusal_reason`, error kind, and encoded
//! bytes.

#[cfg(all(feature = "jpeg-read", feature = "webp-write", not(feature = "icc")))]
mod icc_disabled_parity {
    use ferrisma::pipeline::{
        Engine, ImageFormat, InputProfilePolicy, OutputFormat, OutputGeometry, OutputSettings,
        ProcessingErrorKind, ResizeOptions, Threads, TransformOptions, transcode,
    };
    use ferrisma::recipe::{Crop, Recipe, Source};

    #[test]
    fn rendered_icc_without_icc_feature_returns_feature_disabled_in_both_entry_points() {
        let path = format!(
            "{}/codecs/libavif-rs/upstream/libavif/tests/data/paris_exif_xmp_icc.jpg",
            env!("CARGO_MANIFEST_DIR")
        );
        let bytes = std::fs::read(&path).unwrap_or_else(|err| panic!("{path}: {err}"));

        let recipe = Recipe::new()
            .variant(Crop::full())
            .widths([16])
            .formats([OutputFormat::WebP])
            .with_profile_policy(InputProfilePolicy::UseRenderedIcc);
        let engine = Engine::new(Threads::ONE).unwrap();
        let recipe_err = engine
            .run(Source::bytes(&bytes, ImageFormat::Jpeg), &recipe)
            .unwrap_err();

        let transcode_opts = TransformOptions::new(OutputGeometry::Resize(
            ResizeOptions::default().with_width(16),
        ))
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_transform_threads(Threads::ONE);
        let transcode_err = transcode(&bytes, ImageFormat::Jpeg, &transcode_opts).unwrap_err();

        assert_eq!(recipe_err.kind(), ProcessingErrorKind::FeatureDisabled);
        assert_eq!(recipe_err.kind(), transcode_err.kind());
        assert_eq!(recipe_err.refusal_reason(), None);
        assert_eq!(recipe_err.refusal_reason(), transcode_err.refusal_reason());
    }
}

#[cfg(all(
    feature = "jpeg-read",
    feature = "webp-read",
    feature = "webp-write",
    feature = "jpeg-xl-read",
    feature = "icc"
))]
mod parity {
    use ferrisma::pipeline::{
        ColorSignal, Discarded, Engine, HdrOutputReport, HdrPolicy, HdrToneMapOptions,
        HdrToneMappingReport, HlgReferenceMode, ImageFormat, InputProfilePolicy, OutputFormat,
        OutputGeometry, OutputSettings, ProcessingErrorKind, RefusalReason, ResizeOptions, Threads,
        ToneMapOperator, TransformOptions, transcode,
    };
    use ferrisma::recipe::{Crop, Layout, Recipe, RecipeLimits, Source};

    const ROOT: &str = env!("CARGO_MANIFEST_DIR");
    const AVIF_DATA: &str = "codecs/libavif-rs/upstream/libavif/tests/data/";
    const JXL_DATA: &str = "codecs/libjxl-rs/tests/data/";
    const JXL_COLOR: &str = "tests/fixtures/jxl-color/";
    #[cfg(feature = "avif-read")]
    const AVIF_COLOR: &str = "tests/fixtures/avif-color/";
    #[cfg(feature = "avif-read")]
    const AVIF_ANDROID: &str = "codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/";

    const STRICT: InputProfilePolicy = InputProfilePolicy::Strict;
    const ASSUME: InputProfilePolicy = InputProfilePolicy::AssumeSrgbIfMissing;
    const RENDERED: InputProfilePolicy = InputProfilePolicy::UseRenderedIcc;
    const POLICIES: [InputProfilePolicy; 3] = [STRICT, ASSUME, RENDERED];

    fn read(path: &str) -> Vec<u8> {
        std::fs::read(format!("{ROOT}/{path}")).unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    #[derive(Clone, Debug, PartialEq)]
    enum ParityOutcome {
        Accepted {
            color_signal: ColorSignal,
            discarded: Vec<Discarded>,
            input_depth: u8,
            output_depth: u8,
            hdr_policy: HdrPolicy,
            hdr_tone_mapping: Option<HdrToneMappingReport>,
            hdr_output: Option<HdrOutputReport>,
            width: u32,
            height: u32,
            bytes: Vec<u8>,
        },
        Refused {
            kind: ProcessingErrorKind,
            reason: Option<RefusalReason>,
        },
    }

    /// Run an equivalent one-target `Engine::run` recipe and standalone
    /// `transcode` on `bytes`, assert they produce the exact same
    /// [`ParityOutcome`], and return it for further expected-value assertions.
    #[track_caller]
    fn assert_parity(
        label: &str,
        bytes: &[u8],
        input_format: ImageFormat,
        recipe: &Recipe,
    ) -> ParityOutcome {
        let engine = Engine::new(Threads::ONE).unwrap();
        let recipe_outcome = match engine.run(Source::bytes(bytes, input_format), recipe) {
            Ok(out) => {
                assert_eq!(out.targets.len(), 1, "{label}: expected one-target recipe");
                target_outcome(&out.targets[0])
            }
            Err(err) => ParityOutcome::Refused {
                kind: err.kind(),
                reason: err.refusal_reason(),
            },
        };

        let variant = &recipe.variants()[0];
        let (width, density) = match variant.layout() {
            Layout::Widths(widths) => (widths[0], 1),
            Layout::Css { width, densities } => (*width * u32::from(densities[0]), densities[0]),
            other => panic!("{label}: unexpected layout {other:?}"),
        };
        let output_format = variant.formats()[0];
        let output_settings = variant
            .quality_for(width)
            .resolve_settings(output_format, density, recipe.encoder_overrides())
            .unwrap();
        let transcode_opts = TransformOptions::new(OutputGeometry::Resize(
            ResizeOptions::default()
                .with_width(width)
                .with_without_enlargement(variant.without_enlargement()),
        ))
        .with_output(output_settings)
        .with_profile_policy(recipe.profile_policy())
        .with_hdr_policy(recipe.hdr_policy())
        .with_max_input_pixels(recipe.limits().max_input_pixels())
        .with_max_input_bytes(recipe.limits().max_input_bytes())
        .with_max_output_bytes(recipe.limits().max_output_bytes())
        .with_max_managed_bytes(recipe.limits().max_managed_bytes())
        .with_transform_threads(Threads::ONE);

        let transcode_outcome = match transcode(bytes, input_format, &transcode_opts) {
            Ok(out) => ParityOutcome::Accepted {
                color_signal: out.report.color_signal,
                discarded: out.report.discarded.iter().collect(),
                input_depth: out.report.input_depth,
                output_depth: out.report.output_depth,
                hdr_policy: out.report.hdr_policy,
                hdr_tone_mapping: out.report.hdr_tone_mapping,
                hdr_output: out.report.hdr_output,
                width: out.width,
                height: out.height,
                bytes: out.bytes,
            },
            Err(err) => ParityOutcome::Refused {
                kind: err.kind(),
                reason: err.refusal_reason(),
            },
        };

        assert_eq!(
            recipe_outcome, transcode_outcome,
            "Engine::run drifted from transcode on {label}"
        );
        recipe_outcome
    }

    fn target_outcome(target: &ferrisma::recipe::TargetOutput) -> ParityOutcome {
        ParityOutcome::Accepted {
            color_signal: target.report.color_signal,
            discarded: target.report.discarded.iter().collect(),
            input_depth: target.report.input_depth,
            output_depth: target.report.output_depth,
            hdr_policy: target.report.hdr_policy,
            hdr_tone_mapping: target.report.hdr_tone_mapping,
            hdr_output: target.report.hdr_output,
            width: target.width,
            height: target.height,
            bytes: target.bytes.clone(),
        }
    }

    fn webp_recipe(policy: InputProfilePolicy) -> Recipe {
        Recipe::new()
            .variant(Crop::full())
            .widths([8])
            .formats([OutputFormat::WebP])
            .with_profile_policy(policy)
    }

    /// Run `recipe` with one and four threads and compare every target with
    /// its own transcode under `options` (the geometry is replaced).
    #[cfg(feature = "jpeg-xl-write")]
    #[track_caller]
    fn assert_targets_match(
        name: &str,
        bytes: &[u8],
        recipe: &Recipe,
        options: &TransformOptions,
        depths: &[u8],
    ) {
        for threads in [1_usize, 4] {
            let engine = Engine::new(Threads::Count(threads.try_into().unwrap())).unwrap();
            let output = engine
                .run(Source::bytes(bytes, ImageFormat::JpegXl), recipe)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let mut seen: Vec<u8> = Vec::new();
            for target in &output.targets {
                let settings = recipe.variants()[0]
                    .quality_for(target.width)
                    .resolve_settings(target.format, 1, recipe.encoder_overrides())
                    .unwrap();
                let single =
                    options
                        .clone()
                        .with_output(settings)
                        .with_geometry(OutputGeometry::Resize(
                            ResizeOptions::default().with_width(target.width),
                        ));
                let single = transcode(bytes, ImageFormat::JpegXl, &single)
                    .unwrap_or_else(|error| panic!("{name}: {error}"));
                seen.push(target.report.output_depth);
                assert_eq!(target.report.output_depth, single.report.output_depth);
                assert!(
                    target.bytes == single.bytes,
                    "{name} {:?} {} threads={threads}",
                    target.format,
                    target.width
                );
            }
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen, depths, "{name}");
        }
    }

    #[cfg(feature = "jpeg-xl-write")]
    fn base_options() -> TransformOptions {
        TransformOptions::new(OutputGeometry::Resize(ResizeOptions::default()))
            .with_transform_threads(Threads::ONE)
    }

    #[cfg(feature = "jpeg-xl-write")]
    fn widths_recipe(widths: &[u32], formats: &[OutputFormat]) -> Recipe {
        Recipe::new()
            .variant(Crop::full())
            .widths(widths.iter().copied())
            .without_enlargement(false)
            .formats(formats.iter().copied())
    }

    /// A lossy JPEG XL source is read as linear rows by the resizes that may
    /// (up to 12 bits, or 8 with alpha) and as sRGB rows elsewhere (ADR-0021).
    /// One recipe decode serves both, so every target must still equal its
    /// own transcode: 8-bit, deep, 1:1 and enlarged outputs together, and
    /// 1:1 or deep ones alone.
    #[test]
    #[cfg(feature = "jpeg-xl-write")]
    fn every_target_of_a_lossy_jpeg_xl_recipe_matches_its_transcode() {
        const BOTH: [OutputFormat; 2] = [OutputFormat::WebP, OutputFormat::JpegXl];
        for (name, widths, depth) in [
            ("jxl-deep/d10-37x19-a0-d1", [37, 20, 50], 10),
            ("jxl-deep/d12-37x19-a1-d1", [37, 20, 50], 12),
            ("jxl-deep/d16-37x19-a0-d1", [37, 20, 50], 16),
            ("jxl-deep/d10-2049x40-a0-d1", [2049, 1000, 600], 10),
            ("jxl-linear/extended-d16", [64, 32, 80], 16),
            ("jxl-linear/low-alpha-d12", [64, 32, 80], 12),
        ] {
            let bytes = read(&format!("tests/fixtures/{name}.jxl"));
            let options = base_options();
            let check = |case: &str, widths: &[u32], formats: &[OutputFormat], depths: &[u8]| {
                assert_targets_match(
                    &format!("{name} {case}"),
                    &bytes,
                    &widths_recipe(widths, formats),
                    &options,
                    depths,
                );
            };
            check("mixed", &widths, &BOTH, &[8, depth]);
            if widths[0] > 100 {
                continue; // One case of many groups and rows is enough.
            }
            check("identity", &widths[..1], &BOTH, &[8, depth]);
            check("deep", &widths[1..], &[OutputFormat::JpegXl], &[depth]);
        }
        // Every frame is 8 bits deep; a hidden one is blended.
        let bytes = read("tests/fixtures/jxl-linear/hidden-add.jxl");
        assert_targets_match(
            "hidden-add",
            &bytes,
            &widths_recipe(&[64, 32], &BOTH),
            &base_options(),
            &[8],
        );
    }

    /// Sharpening, composites and flattening send deep targets to the `f64`
    /// reference, which reads sRGB rows, while the 8-bit targets of the same
    /// recipe read linear ones.
    #[test]
    #[cfg(feature = "jpeg-xl-write")]
    fn mixed_precision_jpeg_xl_recipes_match_their_transcodes() {
        use ferrisma::pipeline::{
            CompositeLayer, CompositeSource, FlattenOptions, ResizeFilter, SharpenOptions,
            WorkingPrecision,
        };

        const BOTH: [OutputFormat; 2] = [OutputFormat::WebP, OutputFormat::JpegXl];
        let layer = CompositeLayer::new(CompositeSource::bytes(
            read("tests/fixtures/orientation/jxl-1.jxl"),
            ImageFormat::JpegXl,
        ))
        .with_opacity(0.5);
        let sharpen = Some(SharpenOptions::default());
        let flatten = Some(FlattenOptions::default());
        for (name, depth) in [
            ("jxl-deep/d10-37x19-a0-d1", 10),
            ("jxl-linear/extended-d16", 16),
            ("jxl-linear/low-alpha-d12", 12),
        ] {
            let bytes = read(&format!("tests/fixtures/{name}.jxl"));
            let recipe = || {
                if name.contains("37x19") {
                    widths_recipe(&[37, 20], &BOTH)
                } else {
                    widths_recipe(&[64, 40], &BOTH)
                }
            };
            for filter in [ResizeFilter::Area, ResizeFilter::Lanczos3] {
                let recipe = || recipe().with_filter(filter);
                let options = base_options().with_filter(filter);
                for (case, recipe, options) in [
                    (
                        "sharpen",
                        recipe().with_sharpen(sharpen),
                        options.clone().with_sharpen(sharpen),
                    ),
                    (
                        "composite",
                        recipe().with_composite(layer.clone()),
                        options.clone().with_composite(layer.clone()),
                    ),
                    (
                        "flatten",
                        recipe().with_flatten(flatten),
                        options.clone().with_flatten(flatten),
                    ),
                    (
                        "reference",
                        recipe().with_precision(WorkingPrecision::F64Reference),
                        options
                            .clone()
                            .with_precision(WorkingPrecision::F64Reference),
                    ),
                ] {
                    let name = format!("{name} {case} {filter:?}");
                    assert_targets_match(&name, &bytes, &recipe, &options, &[8, depth]);
                }
            }
        }
    }

    #[test]
    fn untagged_color_signals_match_transcode() {
        let jpeg = read("tests/fixtures/sample.jpg");
        let webp = read("tests/fixtures/webp/reference-lossy.webp");

        // Untagged inputs: Strict -> ColorSignalMissing, Assume -> AssumedSrgb,
        // UseRenderedIcc -> RenderedIccMissing.
        for (name, format, bytes) in [
            ("sample.jpg", ImageFormat::Jpeg, jpeg.as_slice()),
            ("reference-lossy.webp", ImageFormat::WebP, webp.as_slice()),
        ] {
            assert_eq!(
                assert_parity(
                    &format!("{name} Strict"),
                    bytes,
                    format,
                    &webp_recipe(STRICT)
                ),
                ParityOutcome::Refused {
                    kind: ProcessingErrorKind::UnsupportedColor,
                    reason: Some(RefusalReason::ColorSignalMissing),
                }
            );
            assert!(matches!(
                assert_parity(
                    &format!("{name} Assume"),
                    bytes,
                    format,
                    &webp_recipe(ASSUME)
                ),
                ParityOutcome::Accepted {
                    color_signal: ColorSignal::AssumedSrgb,
                    ref discarded,
                    ..
                } if discarded.is_empty()
            ));
            assert_eq!(
                assert_parity(
                    &format!("{name} Rendered"),
                    bytes,
                    format,
                    &webp_recipe(RENDERED)
                ),
                ParityOutcome::Refused {
                    kind: ProcessingErrorKind::UnsupportedColor,
                    reason: Some(RefusalReason::RenderedIccMissing),
                }
            );
        }
    }

    #[test]
    fn typed_color_signals_match_transcode() {
        let jxl_lossless = read("tests/fixtures/orientation/jxl-1.jxl");
        let jxl_lossy = read("tests/fixtures/sample.jxl");
        let jxl_dci_p3 = read(&format!("{JXL_COLOR}lossless-dci-p3.jxl"));

        // Typed sRGB inputs: Cicp under every policy.
        #[allow(unused_mut)]
        let mut typed_srgb = vec![
            ("jxl-1.jxl", ImageFormat::JpegXl, jxl_lossless.as_slice()),
            ("sample.jxl", ImageFormat::JpegXl, jxl_lossy.as_slice()),
        ];
        #[cfg(feature = "avif-read")]
        let avif_srgb = read(&format!("{AVIF_DATA}colors_sdr_srgb.avif"));
        #[cfg(feature = "avif-read")]
        typed_srgb.push((
            "colors_sdr_srgb.avif",
            ImageFormat::Avif,
            avif_srgb.as_slice(),
        ));
        for (name, format, bytes) in typed_srgb {
            for policy in POLICIES {
                assert!(matches!(
                    assert_parity(
                        &format!("{name} {policy:?}"),
                        bytes,
                        format,
                        &webp_recipe(policy)
                    ),
                    ParityOutcome::Accepted {
                        color_signal: ColorSignal::Cicp,
                        ref discarded,
                        ..
                    } if discarded.is_empty()
                ));
            }
        }

        // Typed signals outside supported working families.
        #[allow(unused_mut)]
        let mut unsupported_typed = vec![(
            "lossless-dci-p3.jxl",
            ImageFormat::JpegXl,
            jxl_dci_p3.as_slice(),
        )];
        #[cfg(feature = "avif-read")]
        let avif_rec2020 = read(&format!("{AVIF_DATA}colors_text_wcg_sdr_rec2020.avif"));
        #[cfg(feature = "avif-read")]
        unsupported_typed.push((
            "colors_text_wcg_sdr_rec2020.avif",
            ImageFormat::Avif,
            avif_rec2020.as_slice(),
        ));
        for (name, format, bytes) in unsupported_typed {
            for (policy, expected_reason) in [
                (STRICT, RefusalReason::UnsupportedColorEncoding),
                (ASSUME, RefusalReason::UnsupportedColorEncoding),
                (RENDERED, RefusalReason::RenderedIccMissing),
            ] {
                assert_eq!(
                    assert_parity(
                        &format!("{name} {policy:?}"),
                        bytes,
                        format,
                        &webp_recipe(policy)
                    ),
                    ParityOutcome::Refused {
                        kind: ProcessingErrorKind::UnsupportedColor,
                        reason: Some(expected_reason),
                    }
                );
            }
        }
    }

    #[test]
    fn embedded_icc_and_cicp_beside_icc_match_transcode() {
        let jpeg_icc = read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg"));
        let jxl_icc = read("tests/fixtures/parity/rgb-p3-icc.jxl");
        let webp_icc = transcode(
            &jxl_icc,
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
        let bad_cicp_in_icc = read("tests/fixtures/parity/rgb-icc-cicp-p3.jpg");

        // Embedded ICC profiles across every format (including AVIF ICC beside nclx).
        #[allow(unused_mut)]
        let mut icc_cases = vec![
            (
                "paris_exif_xmp_icc.jpg",
                ImageFormat::Jpeg,
                jpeg_icc.as_slice(),
            ),
            ("engine WebP ICCP", ImageFormat::WebP, webp_icc.as_slice()),
            ("rgb-p3-icc.jxl", ImageFormat::JpegXl, jxl_icc.as_slice()),
        ];
        #[cfg(feature = "avif-read")]
        let avif_icc = read(&format!("{AVIF_DATA}paris_icc_exif_xmp.avif"));
        #[cfg(feature = "avif-read")]
        let avif_icc_p3_nclx = read("tests/fixtures/parity/icc-nclx-12-13-6.avif");
        #[cfg(feature = "avif-read")]
        {
            icc_cases.push((
                "paris_icc_exif_xmp.avif",
                ImageFormat::Avif,
                avif_icc.as_slice(),
            ));
            icc_cases.push((
                "icc-nclx-12-13-6.avif",
                ImageFormat::Avif,
                avif_icc_p3_nclx.as_slice(),
            ));
        }
        for (name, format, bytes) in icc_cases {
            for policy in [STRICT, ASSUME] {
                assert_eq!(
                    assert_parity(
                        &format!("{name} {policy:?}"),
                        bytes,
                        format,
                        &webp_recipe(policy)
                    ),
                    ParityOutcome::Refused {
                        kind: ProcessingErrorKind::UnsupportedColor,
                        reason: Some(RefusalReason::RenderedIccRequiresOptIn),
                    }
                );
            }
            assert!(matches!(
                assert_parity(
                    &format!("{name} Rendered"),
                    bytes,
                    format,
                    &webp_recipe(RENDERED)
                ),
                ParityOutcome::Accepted {
                    color_signal: ColorSignal::RenderedIcc,
                    ref discarded,
                    ..
                } if discarded.contains(&Discarded::IccProfile)
            ));
        }

        // Contradicting cicp tag inside an ICC profile.
        assert_eq!(
            assert_parity(
                "rgb-icc-cicp-p3.jpg",
                &bad_cicp_in_icc,
                ImageFormat::Jpeg,
                &webp_recipe(RENDERED),
            ),
            ParityOutcome::Refused {
                kind: ProcessingErrorKind::UnsupportedColor,
                reason: Some(RefusalReason::CicpBesideIcc),
            }
        );
    }

    #[test]
    fn grayscale_expansion_matches_transcode() {
        let gray_jpeg = read(&format!("{JXL_DATA}ycbcr-jpeg-gray.jpg"));
        let gray_jxl = read(&format!("{JXL_DATA}ycbcr-jpeg-gray.jxl"));
        let gray_alpha_jxl = read(&format!("{JXL_DATA}modular-gray-alpha12.jxl"));

        assert!(matches!(
            assert_parity(
                "ycbcr-jpeg-gray.jpg",
                &gray_jpeg,
                ImageFormat::Jpeg,
                &webp_recipe(ASSUME)
            ),
            ParityOutcome::Accepted {
                color_signal: ColorSignal::AssumedSrgb,
                ..
            }
        ));
        assert!(matches!(
            assert_parity(
                "ycbcr-jpeg-gray.jxl",
                &gray_jxl,
                ImageFormat::JpegXl,
                &webp_recipe(STRICT)
            ),
            ParityOutcome::Accepted {
                color_signal: ColorSignal::Cicp,
                ..
            }
        ));
        assert!(matches!(
            assert_parity(
                "modular-gray-alpha12.jxl",
                &gray_alpha_jxl,
                ImageFormat::JpegXl,
                &webp_recipe(STRICT)
            ),
            ParityOutcome::Accepted {
                color_signal: ColorSignal::Cicp,
                ref discarded,
                ..
            } if discarded.contains(&Discarded::PrecisionReduced)
        ));

        #[cfg(feature = "avif-read")]
        {
            let mono_avif = read(&format!(
                "{AVIF_ANDROID}fox.profile0.8bpc.yuv420.monochrome.avif"
            ));
            assert!(matches!(
                assert_parity(
                    "fox.profile0.8bpc.yuv420.monochrome.avif",
                    &mono_avif,
                    ImageFormat::Avif,
                    &webp_recipe(ASSUME)
                ),
                ParityOutcome::Accepted {
                    color_signal: ColorSignal::AssumedSrgb,
                    ..
                }
            ));
        }
    }

    #[test]
    fn gray_icc_and_icc_color_space_mismatch_match_transcode() {
        // Gray ICC profiles.
        for (name, format, path) in [
            (
                "gray-gray-icc.jpg",
                ImageFormat::Jpeg,
                "tests/fixtures/parity/gray-gray-icc.jpg",
            ),
            (
                "gray-gray-icc.jxl",
                ImageFormat::JpegXl,
                "tests/fixtures/parity/gray-gray-icc.jxl",
            ),
        ] {
            let bytes = read(path);
            for policy in [STRICT, ASSUME] {
                assert_eq!(
                    assert_parity(
                        &format!("{name} {policy:?}"),
                        &bytes,
                        format,
                        &webp_recipe(policy)
                    ),
                    ParityOutcome::Refused {
                        kind: ProcessingErrorKind::UnsupportedColor,
                        reason: Some(RefusalReason::RenderedIccRequiresOptIn),
                    }
                );
            }
            assert!(matches!(
                assert_parity(
                    &format!("{name} Rendered"),
                    &bytes,
                    format,
                    &webp_recipe(RENDERED)
                ),
                ParityOutcome::Accepted {
                    color_signal: ColorSignal::RenderedIcc,
                    ref discarded,
                    ..
                } if discarded.contains(&Discarded::IccProfile)
            ));
        }

        // ICC color-space mismatch (RGB profile on gray channels, gray profile on RGB).
        for path in [
            "tests/fixtures/parity/gray-rgb-icc.jpg",
            "tests/fixtures/parity/rgb-gray-icc.jpg",
        ] {
            let bytes = read(path);
            assert_eq!(
                assert_parity(path, &bytes, ImageFormat::Jpeg, &webp_recipe(RENDERED)),
                ParityOutcome::Refused {
                    kind: ProcessingErrorKind::UnsupportedColor,
                    reason: Some(RefusalReason::IccColorSpaceMismatch),
                }
            );
        }
    }

    #[track_caller]
    fn assert_discarded_parity(
        label: &str,
        bytes: &[u8],
        format: ImageFormat,
        policy: InputProfilePolicy,
        expected: &[Discarded],
    ) {
        let outcome = assert_parity(label, bytes, format, &webp_recipe(policy));
        match outcome {
            ParityOutcome::Accepted { discarded, .. } => {
                assert_eq!(discarded, expected, "{label}");
            }
            ParityOutcome::Refused { kind, reason } => {
                panic!("{label} unexpectedly refused: {kind:?} / {reason:?}");
            }
        }
    }

    #[test]
    fn jpeg_and_webp_discarded_reports_match_transcode() {
        use Discarded::{Exif, GainMap, IccProfile, OtherMetadata, UnknownContainerData, Xmp};

        // JPEG: EXIF, XMP, extended XMP, JFIF density, gain maps, IPTC, COM, ICC.
        assert_discarded_parity(
            "sample.jpg",
            &read("tests/fixtures/sample.jpg"),
            ImageFormat::Jpeg,
            ASSUME,
            &[],
        );
        assert_discarded_parity(
            "orientation/jpeg-6.jpg",
            &read("tests/fixtures/orientation/jpeg-6.jpg"),
            ImageFormat::Jpeg,
            ASSUME,
            &[Exif],
        );
        assert_discarded_parity(
            "paris_exif_xmp_icc.jpg",
            &read(&format!("{AVIF_DATA}paris_exif_xmp_icc.jpg")),
            ImageFormat::Jpeg,
            RENDERED,
            &[Exif, Xmp, OtherMetadata, IccProfile],
        );
        assert_discarded_parity(
            "paris_extended_xmp.jpg",
            &read(&format!("{AVIF_DATA}paris_extended_xmp.jpg")),
            ImageFormat::Jpeg,
            ASSUME,
            &[Xmp, OtherMetadata],
        );
        assert_discarded_parity(
            "paris-420.jpg",
            &read("tests/fixtures/decoder-work/paris-420.jpg"),
            ImageFormat::Jpeg,
            ASSUME,
            &[OtherMetadata],
        );
        assert_discarded_parity(
            "seine_sdr_gainmap_srgb.jpg",
            &read(&format!("{AVIF_DATA}seine_sdr_gainmap_srgb.jpg")),
            ImageFormat::Jpeg,
            RENDERED,
            &[GainMap, Exif, Xmp, OtherMetadata, IccProfile],
        );
        assert_discarded_parity(
            "apple_gainmap_new.jpg",
            &read(&format!("{AVIF_DATA}apple_gainmap_new.jpg")),
            ImageFormat::Jpeg,
            RENDERED,
            &[GainMap, Exif, OtherMetadata, IccProfile],
        );

        // WebP: plain, EXIF, unknown chunk.
        let plain_webp = read("tests/fixtures/webp/reference-lossy.webp");
        assert_discarded_parity(
            "reference-lossy.webp",
            &plain_webp,
            ImageFormat::WebP,
            ASSUME,
            &[],
        );
        let exif_webp = read("tests/fixtures/decoder-work/paris-o5-lossy.webp");
        assert_discarded_parity(
            "paris-o5-lossy.webp",
            &exif_webp,
            ImageFormat::WebP,
            ASSUME,
            &[Exif],
        );
        let mut unknown_chunk_webp = exif_webp;
        assert_eq!(&unknown_chunk_webp[1888..1892], b"EXIF");
        unknown_chunk_webp[1888..1892].copy_from_slice(b"XYZW");
        assert_discarded_parity(
            "webp unknown chunk",
            &unknown_chunk_webp,
            ImageFormat::WebP,
            ASSUME,
            &[UnknownContainerData],
        );
    }

    #[test]
    fn jxl_and_avif_discarded_reports_match_transcode() {
        use Discarded::{
            Exif, HiddenColor, JpegReconstructionData, PrecisionReduced, Preview, Unpremultiplied,
            Xmp,
        };
        #[cfg(feature = "avif-read")]
        use Discarded::{GainMap, IccProfile, UnknownContainerData};

        // JPEG XL: container boxes, preview, precision, hidden color, premultiplied alpha.
        assert_discarded_parity(
            "1x1_exif_xmp.jxl",
            &read(&format!("{JXL_DATA}decode-test/1x1_exif_xmp.jxl")),
            ImageFormat::JpegXl,
            RENDERED,
            &[Exif, Xmp, JpegReconstructionData],
        );
        assert_discarded_parity(
            "sequence-preview-main-0-0-0.jxl",
            &read(&format!(
                "{JXL_DATA}decoder-geometry/sequence-preview-main-0-0-0.jxl"
            )),
            ImageFormat::JpegXl,
            RENDERED,
            &[Preview],
        );
        assert_discarded_parity(
            "modular-palette16.jxl",
            &read(&format!("{JXL_DATA}modular-palette16.jxl")),
            ImageFormat::JpegXl,
            RENDERED,
            &[PrecisionReduced],
        );
        assert_discarded_parity(
            "rgba-37x19.jxl",
            &read("tests/fixtures/jxl-lossless/rgba-37x19.jxl"),
            ImageFormat::JpegXl,
            RENDERED,
            &[HiddenColor],
        );
        assert_discarded_parity(
            "extra-channel-alpha-1-up-1-shift-0.jxl",
            &read(&format!("{JXL_DATA}extra-channel-alpha-1-up-1-shift-0.jxl")),
            ImageFormat::JpegXl,
            ASSUME,
            &[HiddenColor, Unpremultiplied],
        );

        // AVIF: metadata items, gain maps, custom properties, pasp, precision,
        // hidden color, premultiplied alpha.
        #[cfg(feature = "avif-read")]
        {
            assert_discarded_parity(
                "paris_icc_exif_xmp.avif",
                &read(&format!("{AVIF_DATA}paris_icc_exif_xmp.avif")),
                ImageFormat::Avif,
                RENDERED,
                &[Exif, Xmp, IccProfile],
            );
            assert_discarded_parity(
                "seine_sdr_gainmap_srgb.avif",
                &read(&format!("{AVIF_DATA}seine_sdr_gainmap_srgb.avif")),
                ImageFormat::Avif,
                STRICT,
                &[GainMap, Exif, Xmp],
            );
            assert_discarded_parity(
                "circle_custom_properties.avif",
                &read(&format!("{AVIF_DATA}circle_custom_properties.avif")),
                ImageFormat::Avif,
                ASSUME,
                &[UnknownContainerData, HiddenColor],
            );
            assert_discarded_parity(
                "fox.profile0.8bpc.yuv420.avif",
                &read(&format!("{AVIF_ANDROID}fox.profile0.8bpc.yuv420.avif")),
                ImageFormat::Avif,
                ASSUME,
                &[UnknownContainerData],
            );
            assert_discarded_parity(
                "fox.profile0.10bpc.yuv420.avif",
                &read(&format!("{AVIF_ANDROID}fox.profile0.10bpc.yuv420.avif")),
                ImageFormat::Avif,
                ASSUME,
                &[UnknownContainerData, PrecisionReduced],
            );
            assert_discarded_parity(
                "premultiplied-alpha.avif",
                &read("tests/fixtures/parity/premultiplied-alpha.avif"),
                ImageFormat::Avif,
                ASSUME,
                &[Unpremultiplied],
            );
        }
    }

    #[test]
    fn animation_and_pixel_limit_refusals_match_transcode() {
        let animated_webp = read("tests/fixtures/decoder-work/animated.webp");
        let animated_jxl = read(&format!(
            "{JXL_DATA}decoder-geometry/sequence-reference-overwrite-animation-1.jxl"
        ));
        #[allow(unused_mut)]
        let mut animated_cases = vec![
            ("animated.webp", ImageFormat::WebP, animated_webp.as_slice()),
            (
                "sequence-reference-overwrite-animation-1.jxl",
                ImageFormat::JpegXl,
                animated_jxl.as_slice(),
            ),
        ];
        #[cfg(feature = "avif-read")]
        let animated_avif = read(&format!("{AVIF_DATA}colors-animated-8bpc.avif"));
        #[cfg(feature = "avif-read")]
        animated_cases.push((
            "colors-animated-8bpc.avif",
            ImageFormat::Avif,
            animated_avif.as_slice(),
        ));
        for (name, format, bytes) in animated_cases {
            for policy in POLICIES {
                assert_eq!(
                    assert_parity(
                        &format!("{name} {policy:?}"),
                        bytes,
                        format,
                        &webp_recipe(policy)
                    ),
                    ParityOutcome::Refused {
                        kind: ProcessingErrorKind::UnsupportedInput,
                        reason: Some(RefusalReason::Animation),
                    }
                );
            }
        }

        // Input pixel limit refusal matches across entry points.
        let sample = read("tests/fixtures/sample.jpg");
        let tight_pixels =
            webp_recipe(ASSUME).with_limits(RecipeLimits::default().with_max_input_pixels(4));
        assert_eq!(
            assert_parity(
                "max_input_pixels",
                &sample,
                ImageFormat::Jpeg,
                &tight_pixels
            ),
            ParityOutcome::Refused {
                kind: ProcessingErrorKind::InputLimitExceeded,
                reason: None,
            }
        );
    }

    #[test]
    fn hdr_refusal_tone_mapping_and_sdr_output_refusal_match_transcode() {
        let jxl_pq = read(&format!("{JXL_COLOR}lossless-pq.jxl"));
        let jxl_hlg = read(&format!("{JXL_COLOR}lossless-hlg.jxl"));
        let jxl_xyb_pq = read(&format!("{JXL_COLOR}xyb-pq.jxl"));
        #[allow(unused_mut)]
        let mut hdr_cases = vec![
            ("lossless-pq.jxl", ImageFormat::JpegXl, jxl_pq.as_slice()),
            ("lossless-hlg.jxl", ImageFormat::JpegXl, jxl_hlg.as_slice()),
            ("xyb-pq.jxl", ImageFormat::JpegXl, jxl_xyb_pq.as_slice()),
        ];
        #[cfg(feature = "avif-read")]
        let avif_pq = read(&format!("{AVIF_COLOR}cicp-pq-identity.avif"));
        #[cfg(feature = "avif-read")]
        let avif_hlg = read(&format!("{AVIF_COLOR}cicp-p3-hlg.avif"));
        #[cfg(feature = "avif-read")]
        let avif_rec2020 = read(&format!("{AVIF_DATA}colors_hdr_rec2020.avif"));
        #[cfg(feature = "avif-read")]
        {
            hdr_cases.push((
                "cicp-pq-identity.avif",
                ImageFormat::Avif,
                avif_pq.as_slice(),
            ));
            hdr_cases.push(("cicp-p3-hlg.avif", ImageFormat::Avif, avif_hlg.as_slice()));
            hdr_cases.push((
                "colors_hdr_rec2020.avif",
                ImageFormat::Avif,
                avif_rec2020.as_slice(),
            ));
        }

        let tonemap_default = HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default());
        let tonemap_reinhard_scene = HdrPolicy::ToneMapToSdr(
            HdrToneMapOptions::default()
                .with_operator(ToneMapOperator::Reinhard)
                .with_hlg_mode(HlgReferenceMode::SceneReferred),
        );

        for (name, format, bytes) in hdr_cases {
            // Default HdrPolicy::Refuse -> UnsupportedColor + HdrTransfer.
            assert_eq!(
                assert_parity(
                    &format!("{name} Refuse"),
                    bytes,
                    format,
                    &webp_recipe(STRICT).with_hdr_policy(HdrPolicy::Refuse),
                ),
                ParityOutcome::Refused {
                    kind: ProcessingErrorKind::UnsupportedColor,
                    reason: Some(RefusalReason::HdrTransfer),
                }
            );

            // HdrPolicy::Preserve to SDR-only WebP -> UnsupportedColor + HdrTransfer.
            assert_eq!(
                assert_parity(
                    &format!("{name} Preserve->WebP"),
                    bytes,
                    format,
                    &webp_recipe(STRICT).with_hdr_policy(HdrPolicy::Preserve),
                ),
                ParityOutcome::Refused {
                    kind: ProcessingErrorKind::UnsupportedColor,
                    reason: Some(RefusalReason::HdrTransfer),
                }
            );

            // HdrPolicy::ToneMapToSdr -> exact report & bytes match.
            for (policy_name, hdr_policy) in [
                ("BT.2408", tonemap_default),
                ("Reinhard+SceneHLG", tonemap_reinhard_scene),
            ] {
                assert!(matches!(
                    assert_parity(
                        &format!("{name} {policy_name}"),
                        bytes,
                        format,
                        &webp_recipe(STRICT).with_hdr_policy(hdr_policy),
                    ),
                    ParityOutcome::Accepted {
                        color_signal: ColorSignal::Cicp,
                        ref discarded,
                        hdr_tone_mapping: Some(_),
                        hdr_output: None,
                        ..
                    } if discarded.contains(&Discarded::HdrDynamicRange)
                ));
            }
        }
    }

    #[cfg(feature = "jpeg-xl-write")]
    #[test]
    fn bit_depth_and_hdr_preserve_to_jpeg_xl_match_transcode() {
        use ferrisma::pipeline::{BitDepth, JpegXlLossless, JpegXlOptions};

        let jxl_12 = read("tests/fixtures/jxl-deep/d12-37x19-a1-lossless.jxl");
        for (depth, expect_reduced) in [
            (BitDepth::FollowInput, false),
            (BitDepth::Exact(8), true),
            (BitDepth::Exact(16), false),
        ] {
            let recipe = Recipe::new()
                .variant(Crop::full())
                .widths([16])
                .formats([OutputFormat::JpegXl])
                .with_jpeg_xl_options(JpegXlOptions::Lossless(
                    JpegXlLossless::default().with_depth(depth),
                ))
                .with_profile_policy(ASSUME);
            let outcome = assert_parity(
                &format!("d12 JXL->JXL {depth:?}"),
                &jxl_12,
                ImageFormat::JpegXl,
                &recipe,
            );
            assert!(matches!(
                outcome,
                ParityOutcome::Accepted { ref discarded, .. }
                    if discarded.contains(&Discarded::PrecisionReduced) == expect_reduced
            ));
        }

        // HDR preserve to JXL lossless: FollowInput accepted, explicit 8-bit refused.
        for name in ["lossless-pq.jxl", "lossless-hlg.jxl"] {
            let bytes = read(&format!("{JXL_COLOR}{name}"));
            let preserve_recipe = Recipe::new()
                .variant(Crop::full())
                .widths([16])
                .formats([OutputFormat::JpegXl])
                .with_jpeg_xl_options(JpegXlOptions::Lossless(JpegXlLossless::default()))
                .with_hdr_policy(HdrPolicy::Preserve);
            assert!(matches!(
                assert_parity(
                    &format!("{name} Preserve->JXL"),
                    &bytes,
                    ImageFormat::JpegXl,
                    &preserve_recipe,
                ),
                ParityOutcome::Accepted {
                    color_signal: ColorSignal::Cicp,
                    hdr_tone_mapping: None,
                    hdr_output: Some(_),
                    ..
                }
            ));

            let eight_bit_recipe = preserve_recipe.with_jpeg_xl_options(JpegXlOptions::Lossless(
                JpegXlLossless::default().with_depth(BitDepth::Exact(8)),
            ));
            assert_eq!(
                assert_parity(
                    &format!("{name} Preserve->JXL 8-bit"),
                    &bytes,
                    ImageFormat::JpegXl,
                    &eight_bit_recipe,
                ),
                ParityOutcome::Refused {
                    kind: ProcessingErrorKind::UnsupportedColor,
                    reason: Some(RefusalReason::HdrTransfer),
                }
            );
        }
    }

    #[cfg(all(feature = "avif-read", feature = "avif-write"))]
    fn synthetic_pq_avif_with_clli() -> Vec<u8> {
        use ferrisma_avif_write::{
            Chroma as WriteChroma, ChromaSamplePosition as WriteChromaPos,
            ContentLightLevel as WriteClli, YuvConfig, YuvFrame, YuvRange as WriteYuvRange,
        };

        let config = YuvConfig {
            width: 8,
            height: 8,
            has_alpha: false,
            quality: 100,
            alpha_quality: 100,
            speed: 10,
            threads: 1,
            chroma: WriteChroma::Yuv444,
            depth: 10,
            range: WriteYuvRange::Full,
            chroma_sample_position: WriteChromaPos::Unknown,
            color_primaries: 9,
            transfer_characteristics: 16,
            matrix_coefficients: 0,
        };
        let mut frame = YuvFrame::new_with_clli(
            config,
            Some(WriteClli {
                max_cll: 1000,
                max_pall: 400,
            }),
        )
        .unwrap();
        let row = [594_u16; 8];
        for y in 0..8 {
            frame.write_y_row_u16(y, &row).unwrap();
            frame.write_u_row_u16(y, &row).unwrap();
            frame.write_v_row_u16(y, &row).unwrap();
        }
        frame.finish().unwrap()
    }

    #[cfg(all(feature = "avif-read", feature = "avif-write"))]
    #[test]
    fn avif_depth_and_hdr_clli_metadata_match_transcode() {
        use ferrisma::pipeline::{AvifOptions, BitDepth};

        // 10-bit AVIF -> AVIF depth rule parity.
        let ten = read(&format!("{AVIF_ANDROID}fox.profile0.10bpc.yuv420.avif"));
        for (depth, expect_reduced) in [
            (BitDepth::FollowInput, false),
            (BitDepth::Exact(12), false),
            (BitDepth::Exact(8), true),
        ] {
            let recipe = Recipe::new()
                .variant(Crop::full())
                .widths([8])
                .formats([OutputFormat::Avif])
                .with_avif_options(AvifOptions::default().with_speed(10).with_depth(depth))
                .with_profile_policy(ASSUME);
            let outcome = assert_parity(
                &format!("10-bit AVIF->AVIF {depth:?}"),
                &ten,
                ImageFormat::Avif,
                &recipe,
            );
            assert!(matches!(
                outcome,
                ParityOutcome::Accepted { ref discarded, .. }
                    if discarded.contains(&Discarded::PrecisionReduced) == expect_reduced
            ));
        }

        let with_clli = synthetic_pq_avif_with_clli();

        // AVIF -> AVIF under HdrPolicy::Preserve preserves clli (no HdrMetadata discard).
        let avif_preserve = Recipe::new()
            .variant(Crop::full())
            .widths([8])
            .formats([OutputFormat::Avif])
            .with_avif_options(AvifOptions::default().with_speed(10))
            .with_hdr_policy(HdrPolicy::Preserve);
        assert!(matches!(
            assert_parity("clli AVIF->AVIF Preserve", &with_clli, ImageFormat::Avif, &avif_preserve),
            ParityOutcome::Accepted {
                ref discarded,
                hdr_output: Some(report),
                ..
            } if discarded.is_empty() && report.clli.is_some()
        ));

        // Explicit 8-bit AVIF under HdrPolicy::Preserve is refused with HdrTransfer.
        let avif_preserve_8bit = avif_preserve.clone().with_avif_options(
            AvifOptions::default()
                .with_speed(10)
                .with_depth(BitDepth::Exact(8)),
        );
        assert_eq!(
            assert_parity(
                "clli AVIF->AVIF 8-bit Preserve",
                &with_clli,
                ImageFormat::Avif,
                &avif_preserve_8bit
            ),
            ParityOutcome::Refused {
                kind: ProcessingErrorKind::UnsupportedColor,
                reason: Some(RefusalReason::HdrTransfer),
            }
        );

        // AVIF -> WebP under HdrPolicy::ToneMapToSdr reports PrecisionReduced +
        // HdrDynamicRange + HdrMetadata.
        let webp_tonemap = webp_recipe(STRICT)
            .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()));
        assert!(matches!(
            assert_parity("clli AVIF->WebP ToneMap", &with_clli, ImageFormat::Avif, &webp_tonemap),
            ParityOutcome::Accepted { ref discarded, .. }
                if discarded.as_slice()
                    == [
                        Discarded::PrecisionReduced,
                        Discarded::HdrDynamicRange,
                        Discarded::HdrMetadata,
                    ]
        ));

        // AVIF -> JXL under HdrPolicy::Preserve drops clli and reports HdrMetadata.
        #[cfg(feature = "jpeg-xl-write")]
        {
            use ferrisma::pipeline::{JpegXlLossless, JpegXlOptions};

            let jxl_preserve = Recipe::new()
                .variant(Crop::full())
                .widths([8])
                .formats([OutputFormat::JpegXl])
                .with_jpeg_xl_options(JpegXlOptions::Lossless(JpegXlLossless::default()))
                .with_hdr_policy(HdrPolicy::Preserve);
            assert!(matches!(
                assert_parity("clli AVIF->JXL Preserve", &with_clli, ImageFormat::Avif, &jxl_preserve),
                ParityOutcome::Accepted {
                    ref discarded,
                    hdr_output: Some(report),
                    ..
                } if discarded.as_slice() == [Discarded::HdrMetadata] && report.clli.is_none()
            ));
        }
    }

    #[cfg(all(
        feature = "avif-read",
        feature = "avif-write",
        feature = "jpeg-xl-write"
    ))]
    #[test]
    fn multi_target_shared_intermediate_recipes_match_per_target_transcode_reports() {
        use ferrisma::pipeline::{AvifOptions, JpegXlLossless, JpegXlOptions};

        let engine = Engine::new(Threads::ONE).unwrap();

        // 1. Multi-target HDR preserve (AVIF + JXL) on PQ AVIF with clli:
        //    AVIF preserves clli (discarded == []), JXL drops clli ([HdrMetadata]).
        let with_clli = synthetic_pq_avif_with_clli();
        let hdr_recipe = Recipe::new()
            .variant(Crop::full())
            .widths([8])
            .formats([OutputFormat::Avif, OutputFormat::JpegXl])
            .with_avif_options(AvifOptions::default().with_speed(10))
            .with_jpeg_xl_options(JpegXlOptions::Lossless(JpegXlLossless::default()))
            .with_hdr_policy(HdrPolicy::Preserve);
        let hdr_out = engine
            .run(Source::bytes(&with_clli, ImageFormat::Avif), &hdr_recipe)
            .unwrap();
        assert_eq!(hdr_out.targets.len(), 2);
        for target in &hdr_out.targets {
            let single = Recipe::new()
                .variant(Crop::full())
                .widths([target.width])
                .formats([target.format])
                .with_hdr_policy(HdrPolicy::Preserve);
            let single = match target.format {
                OutputFormat::Avif => {
                    single.with_avif_options(AvifOptions::default().with_speed(10))
                }
                OutputFormat::JpegXl => {
                    single.with_jpeg_xl_options(JpegXlOptions::Lossless(JpegXlLossless::default()))
                }
                OutputFormat::WebP => single,
                _ => unreachable!("unexpected output format {:?}", target.format),
            };
            let expected = assert_parity(
                &format!("multi-target HDR {:?}", target.format),
                &with_clli,
                ImageFormat::Avif,
                &single,
            );
            assert_eq!(
                target_outcome(target),
                expected,
                "multi-target HDR {:?} drifted from standalone transcode",
                target.format
            );
        }

        // 2. Multi-target mixed-depth recipe (WebP 8-bit + JXL 12-bit) on a
        //    12-bit RGBA JXL (exercises `SharedLinearF32` -> `encode_from_shared`)
        //    and same-depth recipe on an 8-bit RGBA JXL with `HiddenColor`
        //    (exercises `SharedQuantized` -> `encode_from_shared`).
        for (name, path) in [
            (
                "d12-37x19-a1-lossless.jxl",
                "tests/fixtures/jxl-deep/d12-37x19-a1-lossless.jxl",
            ),
            (
                "rgba-37x19.jxl",
                "tests/fixtures/jxl-lossless/rgba-37x19.jxl",
            ),
        ] {
            let bytes = read(path);
            let multi = Recipe::new()
                .variant(Crop::full())
                .widths([16])
                .formats([OutputFormat::WebP, OutputFormat::JpegXl])
                .with_profile_policy(ASSUME);
            let out = engine
                .run(Source::bytes(&bytes, ImageFormat::JpegXl), &multi)
                .unwrap();
            assert_eq!(out.targets.len(), 2);
            for target in &out.targets {
                let single = Recipe::new()
                    .variant(Crop::full())
                    .widths([target.width])
                    .formats([target.format])
                    .with_profile_policy(ASSUME);
                let expected = assert_parity(
                    &format!("multi-target {name} {:?}", target.format),
                    &bytes,
                    ImageFormat::JpegXl,
                    &single,
                );
                assert_eq!(
                    target_outcome(target),
                    expected,
                    "multi-target {name} {:?} drifted from standalone transcode",
                    target.format
                );
            }
        }
    }
}
