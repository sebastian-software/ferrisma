//! Integration tests for the ADR-0045 Recipe API (`ferrisma::recipe` and
//! `Engine::run` / `Engine::run_into`).

use ferrisma::pipeline::{
    Engine, ImageFormat, InputProfilePolicy, OutputFormat, ProcessingErrorKind, ResizeFilter,
    Threads,
};
use ferrisma::recipe::{Crop, Focus, Layout, Quality, Recipe, RecipeLimits, Source};

#[test]
fn canonical_hash_is_order_independent_and_deterministic() {
    let a = Recipe::new()
        .variant(Crop::aspect(16, 9).focus(Focus::Point { x: 0.25, y: 0.0 }))
        .layout(Layout::css(480).densities([3, 1, 2]))
        .formats([OutputFormat::WebP, OutputFormat::Avif])
        .quality(Quality::High)
        .quality_for(960, Quality::Medium)
        .quality_for(480, Quality::High)
        .variant(Crop::aspect(4, 3).focus(Focus::Metadata))
        .widths([960, 320, 640])
        .formats([OutputFormat::WebP, OutputFormat::Avif])
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

    let b = Recipe::new()
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .variant(Crop::aspect(8, 6).focus(Focus::Metadata))
        .formats([OutputFormat::Avif, OutputFormat::WebP])
        .widths([320, 640, 960])
        .variant(Crop::aspect(32, 18).focus(Focus::Point { x: 0.25, y: -0.0 }))
        .quality(Quality::High)
        .quality_for(480, Quality::High)
        .quality_for(960, Quality::Medium)
        .formats([OutputFormat::Avif, OutputFormat::WebP])
        .layout(Layout::css(480).densities([1, 2, 3]));

    assert_eq!(a.canonical_json(), b.canonical_json());
    assert_eq!(a.hash(), b.hash());
    assert_eq!(a.hash().to_string().len(), 64);

    // Changing any semantic setting changes the hash.
    let c = b.clone().with_filter(ResizeFilter::Area);
    assert_ne!(a.hash(), c.hash());
}

#[test]
fn invalid_recipes_and_limits_are_refused_before_decoding() {
    let engine = Engine::new(Threads::ONE).unwrap();
    let bogus = Source::bytes(b"not a valid image", ImageFormat::Jpeg);

    // Empty recipe.
    let err = engine.run(bogus.clone(), &Recipe::new()).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);

    // Missing formats.
    let no_formats = Recipe::new().variant(Crop::full()).widths([320]);
    assert_eq!(
        engine.run(bogus.clone(), &no_formats).unwrap_err().kind(),
        ProcessingErrorKind::InvalidOptions
    );

    // Zero width.
    let zero_w = Recipe::new()
        .variant(Crop::full())
        .widths([0])
        .formats([OutputFormat::WebP]);
    assert_eq!(
        engine.run(bogus.clone(), &zero_w).unwrap_err().kind(),
        ProcessingErrorKind::InvalidOptions
    );

    // Zero aspect ratio.
    let zero_aspect = Recipe::new()
        .variant(Crop::aspect(16, 0))
        .widths([320])
        .formats([OutputFormat::WebP]);
    assert_eq!(
        engine.run(bogus.clone(), &zero_aspect).unwrap_err().kind(),
        ProcessingErrorKind::InvalidOptions
    );

    // Non-finite or out-of-range focus.
    let bad_focus = Recipe::new()
        .variant(Crop::aspect(1, 1).focus(Focus::Point {
            x: f32::NAN,
            y: 0.5,
        }))
        .widths([64])
        .formats([OutputFormat::WebP]);
    assert_eq!(
        engine.run(bogus.clone(), &bad_focus).unwrap_err().kind(),
        ProcessingErrorKind::InvalidOptions
    );

    // Target count exceeds max_targets -> refused BEFORE touching input bytes.
    let too_many = Recipe::new()
        .variant(Crop::full())
        .widths([100, 200, 300, 400])
        .formats([OutputFormat::WebP, OutputFormat::Avif])
        .with_limits(RecipeLimits::default().with_max_targets(4));
    assert_eq!(
        engine.run(bogus.clone(), &too_many).unwrap_err().kind(),
        ProcessingErrorKind::ResourceExhausted
    );

    // Zero limit -> refused before decoding.
    let zero_limit = Recipe::new()
        .variant(Crop::full())
        .widths([100])
        .formats([OutputFormat::WebP])
        .with_limits(RecipeLimits::default().with_max_output_pixels(0));
    assert_eq!(
        engine.run(bogus, &zero_limit).unwrap_err().kind(),
        ProcessingErrorKind::InvalidOptions
    );
}

#[cfg(all(feature = "jpeg-read", feature = "webp-write"))]
mod webp_execution {
    use super::*;
    use ferrisma::pipeline::{
        OutputGeometry, ResizeOptions, TransformOptions, WebpLossless, WebpOptions, transcode,
    };
    use ferrisma::recipe::{ResolvedFocus, Sink};

    const SAMPLE_JPEG: &[u8] = include_bytes!("fixtures/sample.jpg");

    /// Inject an XMP APP1 segment right after the JPEG SOI (`0xFF 0xD8`).
    fn jpeg_with_xmp(jpeg: &[u8], xmp: &str) -> Vec<u8> {
        const PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
        let payload_len = PREFIX.len() + xmp.len() + 2;
        let mut out = Vec::with_capacity(jpeg.len() + payload_len + 2);
        out.extend_from_slice(&jpeg[..2]);
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&u16::try_from(payload_len).unwrap().to_be_bytes());
        out.extend_from_slice(PREFIX);
        out.extend_from_slice(xmp.as_bytes());
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    #[test]
    fn multi_variant_recipe_decodes_once_and_matches_separate_transcodes_bit_for_bit() {
        let recipe = Recipe::new()
            .variant(Crop::aspect(16, 9).focus(Focus::Point { x: 0.2, y: 0.3 }))
            .layout(Layout::css(32).densities([1, 2, 3]))
            .formats([OutputFormat::WebP])
            .quality(Quality::High)
            .variant(Crop::aspect(4, 3).focus(Focus::Center))
            .widths([24, 48, 72])
            .formats([OutputFormat::WebP])
            .quality(Quality::Medium)
            .quality_for(72, Quality::Lossless)
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

        let engine_multi = Engine::new(Threads::Automatic).unwrap();
        let engine_single = Engine::new(Threads::ONE).unwrap();
        let out_multi = engine_multi
            .run(Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg), &recipe)
            .unwrap();
        let out_single = engine_single
            .run(Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg), &recipe)
            .unwrap();

        // Single decode guarantee (ADR-0045 decision 2).
        assert_eq!(out_multi.report.decoder_requests, 1);
        assert_eq!(out_single.report.decoder_requests, 1);
        assert_eq!(out_multi.report.recipe_hash, recipe.hash());
        assert_eq!(out_multi.targets.len(), 6);

        for (target, single_target) in out_multi.targets.iter().zip(out_single.targets.iter()) {
            assert_eq!(target.bytes, single_target.bytes);

            let variant = &recipe.variants()[target.variant_index];
            let effective_quality = variant.quality_for(target.width);
            let output_settings = effective_quality.resolve_settings(
                target.format,
                target.density,
                recipe.encoder_overrides(),
            );
            let standalone_opts = TransformOptions::new(OutputGeometry::Resize(
                ResizeOptions::default().with_width(target.width),
            ))
            .with_crop(Some(target.crop))
            .with_output(output_settings)
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

            let standalone = transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &standalone_opts).unwrap();
            assert_eq!(target.width, standalone.width);
            assert_eq!(target.height, standalone.height);
            assert_eq!(
                target.bytes, standalone.bytes,
                "target variant={} width={} density={} must match standalone transcode bit-for-bit",
                target.variant_index, target.width, target.density
            );
        }
    }

    #[test]
    fn focus_metadata_reads_iptc_and_mwg_and_falls_back_to_center() {
        let engine = Engine::new(Threads::ONE).unwrap();
        let recipe = Recipe::new()
            .variant(Crop::aspect(1, 2).focus(Focus::Metadata))
            .widths([32])
            .formats([OutputFormat::WebP])
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

        // No XMP -> fallback to center.
        let plain = engine
            .run(Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg), &recipe)
            .unwrap();
        assert_eq!(
            plain.targets[0].focus_used,
            ResolvedFocus::MetadataFallbackCenter
        );

        // IPTC Image Region on the far right (x=0.8..0.95).
        let iptc_xmp = r#"<x:xmpmeta><rdf:RDF><rdf:Description>
            <Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" Iptc4xmpExt:rbUnit="relative"
                Iptc4xmpExt:rbX="0.80" Iptc4xmpExt:rbY="0.10" Iptc4xmpExt:rbW="0.15" Iptc4xmpExt:rbH="0.20"/>
        </rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let iptc_jpeg = jpeg_with_xmp(SAMPLE_JPEG, iptc_xmp);
        let iptc_out = engine
            .run(Source::bytes(&iptc_jpeg, ImageFormat::Jpeg), &recipe)
            .unwrap();
        assert_eq!(iptc_out.targets[0].focus_used, ResolvedFocus::MetadataIptc);
        assert!(
            iptc_out.targets[0].crop.x() > plain.targets[0].crop.x(),
            "IPTC focus on right side should shift crop right: iptc={} vs center={}",
            iptc_out.targets[0].crop.x(),
            plain.targets[0].crop.x()
        );

        // MWG Face region on the far left (center x=0.10).
        let mwg_xmp = r#"<x:xmpmeta><rdf:RDF><rdf:Description>
            <mwg-rs:RegionList><rdf:Bag><rdf:li>
                <mwg-rs:Type>Face</mwg-rs:Type>
                <mwg-rs:Area stArea:x="0.10" stArea:y="0.50" stArea:w="0.10" stArea:h="0.10" stArea:unit="normalized"/>
            </rdf:li></rdf:Bag></mwg-rs:RegionList>
        </rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let mwg_jpeg = jpeg_with_xmp(SAMPLE_JPEG, mwg_xmp);
        let mwg_out = engine
            .run(Source::bytes(&mwg_jpeg, ImageFormat::Jpeg), &recipe)
            .unwrap();
        assert_eq!(mwg_out.targets[0].focus_used, ResolvedFocus::MetadataMwg);
        assert_eq!(mwg_out.targets[0].crop.x(), 0);
    }

    #[test]
    fn source_path_and_sinks_and_encoder_overrides_work_end_to_end() {
        let engine = Engine::new(Threads::Automatic).unwrap();
        let fixture_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.jpg");
        let temp_file = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("recipe-sink-{}.webp", std::process::id()));

        let recipe = Recipe::new()
            .variant(Crop::full())
            .widths([32, 32, 32])
            .formats([OutputFormat::WebP])
            .with_webp_options(WebpOptions::Lossless(WebpLossless::new(4)))
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

        let mut writer_buf = Vec::new();
        let mut sinks = [
            Sink::Memory,
            Sink::file(&temp_file),
            Sink::Writer(&mut writer_buf),
        ];
        let output = engine
            .run_into(Source::path(&fixture_path), &recipe, &mut sinks)
            .unwrap();

        assert_eq!(output.report.decoder_requests, 1);
        assert_ne!(output.targets[0].bytes, [] as [u8; 0]);
        assert_eq!(output.targets[1].bytes, [] as [u8; 0]);
        assert_eq!(output.targets[2].bytes, [] as [u8; 0]);

        let file_bytes = std::fs::read(&temp_file).unwrap();
        assert_eq!(output.targets[0].bytes, file_bytes);
        assert_eq!(output.targets[0].bytes, writer_buf);
        std::fs::remove_file(&temp_file).unwrap();
    }

    #[test]
    fn max_output_pixels_limit_refuses_before_decoding() {
        let engine = Engine::new(Threads::ONE).unwrap();
        let recipe = Recipe::new()
            .variant(Crop::full())
            .widths([200, 400])
            .formats([OutputFormat::WebP])
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
            .with_limits(RecipeLimits::default().with_max_output_pixels(1_000));
        let err = engine
            .run(Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg), &recipe)
            .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);
    }
}

/// ADR-0045 Validation 1 exact prototype: 2 aspect crops × 3 widths × 2 formats
/// (AVIF + WebP) = 12 targets, decoded once, bit-identical to 12 separate runs.
#[cfg(all(feature = "jpeg-read", feature = "avif-write", feature = "webp-write"))]
#[test]
fn twelve_target_avif_and_webp_recipe_decodes_once_and_is_bit_identical() {
    use ferrisma::pipeline::{OutputGeometry, ResizeOptions, TransformOptions, transcode};

    const SAMPLE_JPEG: &[u8] = include_bytes!("fixtures/sample.jpg");

    let recipe = Recipe::new()
        .variant(Crop::aspect(16, 9).focus(Focus::Metadata))
        .layout(Layout::css(16).densities([1, 2, 3]))
        .formats([OutputFormat::Avif, OutputFormat::WebP])
        .quality(Quality::High)
        .variant(Crop::aspect(4, 3).focus(Focus::Metadata))
        .widths([16, 32, 48])
        .formats([OutputFormat::Avif, OutputFormat::WebP])
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

    let engine = Engine::new(Threads::Automatic).unwrap();
    let outputs = engine
        .run(Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg), &recipe)
        .unwrap();

    assert_eq!(outputs.report.decoder_requests, 1);
    assert_eq!(outputs.targets.len(), 12);

    for target in &outputs.targets {
        let variant = &recipe.variants()[target.variant_index];
        let settings = variant.quality_for(target.width).resolve_settings(
            target.format,
            target.density,
            recipe.encoder_overrides(),
        );
        let standalone_opts = TransformOptions::new(OutputGeometry::Resize(
            ResizeOptions::default().with_width(target.width),
        ))
        .with_crop(Some(target.crop))
        .with_output(settings)
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
        let standalone = transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &standalone_opts).unwrap();
        assert_eq!(target.width, standalone.width);
        assert_eq!(target.height, standalone.height);
        assert_eq!(
            target.bytes, standalone.bytes,
            "12-target mismatch at variant={} format={:?} width={} density={}",
            target.variant_index, target.format, target.width, target.density
        );
    }
}
