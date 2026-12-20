//! Integration tests for the ADR-0045 Recipe API (`ferrisma::recipe` and
//! `Engine::run` / `Engine::run_into`).

use ferrisma::pipeline::{
    Engine, ImageFormat, InputProfilePolicy, OutputFormat, ProcessingErrorKind, ResizeFilter,
    Threads,
};
use ferrisma::recipe::{Crop, Focus, Layout, Quality, Recipe, RecipeLimits, Source};

#[test]
fn canonical_hash_normalizes_builder_fields_and_is_deterministic() {
    // Equivalent recipes differing only in builder call order, `quality_for`
    // insertion order, unreduced GCD aspect ratios, or `-0.0` hash identically.
    let a = Recipe::new()
        .variant(Crop::aspect(16, 9).focus(Focus::Point { x: 0.25, y: 0.0 }))
        .layout(Layout::css(480).densities([1, 2, 3]))
        .formats([OutputFormat::Avif, OutputFormat::WebP])
        .quality(Quality::High)
        .quality_for(960, Quality::Medium)
        .quality_for(480, Quality::High)
        .variant(Crop::aspect(4, 3).focus(Focus::Metadata))
        .widths([320, 640, 960])
        .formats([OutputFormat::WebP, OutputFormat::Avif])
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

    let b = Recipe::new()
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .variant(Crop::aspect(32, 18).focus(Focus::Point { x: 0.25, y: -0.0 }))
        .quality(Quality::High)
        .quality_for(480, Quality::High)
        .quality_for(960, Quality::Medium)
        .formats([OutputFormat::Avif, OutputFormat::WebP])
        .layout(Layout::css(480).densities([1, 2, 3]))
        .variant(Crop::aspect(8, 6).focus(Focus::Metadata))
        .formats([OutputFormat::WebP, OutputFormat::Avif])
        .widths([320, 640, 960]);

    assert_eq!(a.canonical_json(), b.canonical_json());
    assert!(a.canonical_json().starts_with("{\"v\":2,"));
    assert_eq!(a.hash(), b.hash());
    assert_eq!(a.hash().to_string().len(), 64);

    // Changing any semantic setting changes the hash.
    let c = b.clone().with_filter(ResizeFilter::Area);
    assert_ne!(a.hash(), c.hash());
}

#[test]
fn canonical_hash_distinguishes_target_order_and_multiplicity() {
    // Reordering variants, widths, formats, or densities changes execution
    // order (`variant_index` and positional `run_into` sinks), so the hash
    // must change too (#492).
    let v1 = Recipe::new()
        .variant(Crop::aspect(16, 9))
        .widths([320])
        .formats([OutputFormat::WebP])
        .variant(Crop::aspect(4, 3))
        .widths([640])
        .formats([OutputFormat::WebP]);
    let v2 = Recipe::new()
        .variant(Crop::aspect(4, 3))
        .widths([640])
        .formats([OutputFormat::WebP])
        .variant(Crop::aspect(16, 9))
        .widths([320])
        .formats([OutputFormat::WebP]);
    assert_ne!(v1.hash(), v2.hash());

    let w1 = Recipe::new()
        .variant(Crop::full())
        .widths([320, 640])
        .formats([OutputFormat::WebP]);
    let w2 = Recipe::new()
        .variant(Crop::full())
        .widths([640, 320])
        .formats([OutputFormat::WebP]);
    assert_ne!(w1.hash(), w2.hash());

    let f1 = Recipe::new()
        .variant(Crop::full())
        .widths([320])
        .formats([OutputFormat::Avif, OutputFormat::WebP]);
    let f2 = Recipe::new()
        .variant(Crop::full())
        .widths([320])
        .formats([OutputFormat::WebP, OutputFormat::Avif]);
    assert_ne!(f1.hash(), f2.hash());

    let d1 = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::css(320).densities([1, 2]))
        .formats([OutputFormat::WebP]);
    let d2 = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::css(320).densities([2, 1]))
        .formats([OutputFormat::WebP]);
    assert_ne!(d1.hash(), d2.hash());

    // Multiplicity changes target count, so duplicates must not collapse to
    // the same hash (#492).
    let single = Recipe::new()
        .variant(Crop::full())
        .widths([32])
        .formats([OutputFormat::WebP]);
    let dup_w = Recipe::new()
        .variant(Crop::full())
        .widths([32, 32, 32])
        .formats([OutputFormat::WebP]);
    let dup_v = single
        .clone()
        .variant(Crop::full())
        .widths([32])
        .formats([OutputFormat::WebP]);
    let dup_f = Recipe::new()
        .variant(Crop::full())
        .widths([32])
        .formats([OutputFormat::WebP, OutputFormat::WebP]);
    assert_ne!(single.hash(), dup_w.hash());
    assert_ne!(single.hash(), dup_v.hash());
    assert_ne!(single.hash(), dup_f.hash());

    let single_d = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::css(320).densities([1]))
        .formats([OutputFormat::WebP]);
    let dup_d = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::css(320).densities([1, 1]))
        .formats([OutputFormat::WebP]);
    assert_ne!(single_d.hash(), dup_d.hash());

    // Plain `Layout::widths` stays distinct from `WidthsWithIgnoredDensities`,
    // even when the ignored density list is empty.
    let plain_w = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([320]))
        .formats([OutputFormat::WebP]);
    let ignored_empty_d = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([320]).densities([]))
        .formats([OutputFormat::WebP]);
    assert_ne!(plain_w.hash(), ignored_empty_d.hash());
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

#[test]
fn noop_recipe_settings_are_refused_before_decoding() {
    use ferrisma::pipeline::{AvifOptions, JpegXlOptions, WebpOptions};
    use ferrisma::recipe::Format;

    let engine = Engine::new(Threads::ONE).unwrap();
    let bogus = Source::bytes(b"not a valid image", ImageFormat::Jpeg);

    // 1. Issue #493 reproducer: focus() on a non-aspect crop.
    let rect_focus = Recipe::new()
        .variant(Crop::rect(0, 0, 100, 100).focus(Focus::Point { x: 0.9, y: 0.9 }))
        .widths([64])
        .formats([Format::WebP]);
    assert_eq!(
        engine.run(bogus.clone(), &rect_focus).unwrap_err().kind(),
        ProcessingErrorKind::InvalidOptions
    );

    let full_focus = Recipe::new()
        .variant(Crop::full().focus(Focus::Center))
        .widths([64])
        .formats([Format::WebP]);
    assert_eq!(
        engine.run(bogus.clone(), &full_focus).unwrap_err().kind(),
        ProcessingErrorKind::InvalidOptions
    );

    // 2. quality_for() key matching no expanded target pixel width.
    let unmatched_quality = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::css(480).densities([2]))
        .formats([Format::WebP])
        .quality_for(480, Quality::Lossless);
    assert_eq!(
        engine
            .run(bogus.clone(), &unmatched_quality)
            .unwrap_err()
            .kind(),
        ProcessingErrorKind::InvalidOptions
    );

    // 3. Layout::densities() on a Widths layout.
    let widths_densities = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([320]).densities([1, 2]))
        .formats([Format::WebP]);
    assert_eq!(
        engine
            .run(bogus.clone(), &widths_densities)
            .unwrap_err()
            .kind(),
        ProcessingErrorKind::InvalidOptions
    );

    // 4. Layout::Css density outside documented 1..=4 range.
    let high_density = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::css(480).densities([5]))
        .formats([Format::WebP]);
    assert_eq!(
        engine.run(bogus.clone(), &high_density).unwrap_err().kind(),
        ProcessingErrorKind::InvalidOptions
    );

    // 5. Encoder override for a format no variant emits.
    for unused_override in [
        Recipe::new()
            .variant(Crop::full())
            .widths([64])
            .formats([Format::WebP])
            .with_avif_options(AvifOptions::default()),
        Recipe::new()
            .variant(Crop::full())
            .widths([64])
            .formats([Format::Avif])
            .with_webp_options(WebpOptions::default()),
        Recipe::new()
            .variant(Crop::full())
            .widths([64])
            .formats([Format::WebP])
            .with_jpeg_xl_options(JpegXlOptions::default()),
    ] {
        assert_eq!(
            engine
                .run(bogus.clone(), &unused_override)
                .unwrap_err()
                .kind(),
            ProcessingErrorKind::InvalidOptions
        );
    }

    // `run_into` refuses before touching sinks or input bytes too.
    let mut sinks = [ferrisma::recipe::Sink::Memory];
    assert_eq!(
        engine
            .run_into(bogus, &rect_focus, &mut sinks)
            .unwrap_err()
            .kind(),
        ProcessingErrorKind::InvalidOptions
    );
}

#[test]
fn recipe_source_path_io_failures_report_io_kind_and_preserve_source() {
    use std::error::Error as _;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct RemoveDirOnDrop(std::path::PathBuf);
    impl Drop for RemoveDirOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    let unique = format!(
        "recipe-io-{}-{}",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    );
    let temp_root = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(unique);
    std::fs::create_dir_all(&temp_root).unwrap();
    let _cleanup = RemoveDirOnDrop(temp_root.clone());

    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe = Recipe::new()
        .variant(Crop::full())
        .widths([32])
        .formats([OutputFormat::WebP])
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

    // 1. Missing input file -> ProcessingErrorKind::Io with NotFound source.
    let missing = temp_root.join("nonexistent.jpg");
    let err = engine.run(Source::path(&missing), &recipe).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::Io, "{err}");
    assert_eq!(err.refusal_reason(), None);
    let io_err = err
        .source()
        .and_then(|source| source.downcast_ref::<std::io::Error>())
        .expect("missing input file error must preserve io::Error source");
    assert_eq!(io_err.kind(), std::io::ErrorKind::NotFound);

    // 2. Directory passed as Source::path (inferred format) and Source::path_with_format.
    let jpg_dir = temp_root.join("folder.jpg");
    std::fs::create_dir(&jpg_dir).unwrap();
    for source in [
        Source::path(&jpg_dir),
        Source::path_with_format(&temp_root, ImageFormat::Jpeg),
    ] {
        let err = engine.run(source, &recipe).unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::Io, "{err}");
        assert_eq!(err.refusal_reason(), None);
        let io_err = err
            .source()
            .and_then(|source| source.downcast_ref::<std::io::Error>())
            .expect("directory input error must preserve io::Error source");
        #[cfg(unix)]
        assert_eq!(io_err.kind(), std::io::ErrorKind::IsADirectory);
        #[cfg(not(unix))]
        let _ = io_err;
    }

    // Non-I/O errors keep their original kind and have no io::Error source.
    let invalid = engine
        .run(
            Source::bytes(b"not a valid image", ImageFormat::Jpeg),
            &Recipe::new(),
        )
        .unwrap_err();
    assert_eq!(invalid.kind(), ProcessingErrorKind::InvalidOptions);
    assert!(invalid.source().is_none());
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
    fn focus_metadata_non_ascii_xmp_straddling_byte_caps_falls_back_without_panicking() {
        let engine = Engine::new(Threads::ONE).unwrap();
        let recipe = Recipe::new()
            .variant(Crop::aspect(1, 2).focus(Focus::Metadata))
            .widths([32])
            .formats([OutputFormat::WebP])
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

        // Issue #489: MWG `<rdf:li>` with a 3-byte CJK character straddling the
        // 4096-byte slice cap must fall back cleanly to center instead of
        // panicking into `ProcessingErrorKind::Internal`.
        let li_prefix = "<rdf:li><mwg-rs:Name>";
        let pad_4096 = "a".repeat(4096 - 1 - li_prefix.len());
        let oversized_mwg_xmp = format!(
            "<x:xmpmeta><rdf:RDF><rdf:Description>\
             <mwg-rs:RegionList><rdf:Bag>{li_prefix}{pad_4096}日</mwg-rs:Name></rdf:li></rdf:Bag></mwg-rs:RegionList>\
             </rdf:Description></rdf:RDF></x:xmpmeta>"
        );
        let mwg_jpeg = jpeg_with_xmp(SAMPLE_JPEG, &oversized_mwg_xmp);
        let mwg_out = engine
            .run(Source::bytes(&mwg_jpeg, ImageFormat::Jpeg), &recipe)
            .expect("non-ASCII MWG XMP straddling 4096 cap must not fail recipe");
        assert_eq!(
            mwg_out.targets[0].focus_used,
            ResolvedFocus::MetadataFallbackCenter
        );

        // Issue #489: IPTC polygon region followed by a long localized Name
        // straddling the 2048-byte slice cap must also fall back cleanly.
        let iptc_prefix = "RegionBoundary><Iptc4xmpExt:Name>";
        let pad_2048 = "a".repeat(2048 - 1 - iptc_prefix.len());
        let oversized_iptc_xmp = format!(
            "<x:xmpmeta><rdf:RDF><rdf:Description>\
             <Iptc4xmpExt:RegionBoundary><Iptc4xmpExt:rbShape>polygon</Iptc4xmpExt:rbShape></Iptc4xmpExt:{iptc_prefix}{pad_2048}日</Iptc4xmpExt:Name>\
             </rdf:Description></rdf:RDF></x:xmpmeta>"
        );
        let iptc_jpeg = jpeg_with_xmp(SAMPLE_JPEG, &oversized_iptc_xmp);
        let iptc_out = engine
            .run(Source::bytes(&iptc_jpeg, ImageFormat::Jpeg), &recipe)
            .expect("non-ASCII IPTC XMP straddling 2048 cap must not fail recipe");
        assert_eq!(
            iptc_out.targets[0].focus_used,
            ResolvedFocus::MetadataFallbackCenter
        );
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
    fn unwritable_file_sink_reports_io_kind_and_preserves_source() {
        use std::error::Error as _;
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct CleanupDir(std::path::PathBuf);
        impl Drop for CleanupDir {
            fn drop(&mut self) {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let ro = self.0.join("readonly");
                    let _ = std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755));
                }
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        let unique = format!(
            "recipe-sink-io-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        );
        let temp_root = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(unique);
        std::fs::create_dir_all(&temp_root).unwrap();
        let _cleanup = CleanupDir(temp_root.clone());

        let engine = Engine::new(Threads::ONE).unwrap();
        let recipe = Recipe::new()
            .variant(Crop::full())
            .widths([32])
            .formats([OutputFormat::WebP])
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

        // 1. Missing parent directory.
        let missing_parent = temp_root.join("does-not-exist").join("out.webp");
        let mut sinks = [Sink::file(&missing_parent)];
        let err = engine
            .run_into(
                Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg),
                &recipe,
                &mut sinks,
            )
            .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::Io, "{err}");
        assert_eq!(err.refusal_reason(), None);
        let io_err = err
            .source()
            .and_then(|source| source.downcast_ref::<std::io::Error>())
            .expect("missing parent sink error must preserve io::Error source");
        assert_eq!(io_err.kind(), std::io::ErrorKind::NotFound);

        // 2. Destination path is an existing directory.
        let existing_dir = temp_root.join("existing-dir");
        std::fs::create_dir(&existing_dir).unwrap();
        let mut dir_sinks = [Sink::file(&existing_dir)];
        let err = engine
            .run_into(
                Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg),
                &recipe,
                &mut dir_sinks,
            )
            .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::Io, "{err}");
        assert_eq!(err.refusal_reason(), None);
        let io_err = err
            .source()
            .and_then(|source| source.downcast_ref::<std::io::Error>())
            .expect("directory destination error must preserve io::Error source");
        assert_eq!(io_err.kind(), std::io::ErrorKind::InvalidInput);

        // 3. Read-only parent directory (skipped if running as a privileged user).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            let ro_dir = temp_root.join("readonly");
            std::fs::create_dir(&ro_dir).unwrap();
            std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
            let probe = ro_dir.join("probe");
            if std::fs::File::create(&probe).is_err() {
                let target = ro_dir.join("out.webp");
                let mut ro_sinks = [Sink::file(&target)];
                let err = engine
                    .run_into(
                        Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg),
                        &recipe,
                        &mut ro_sinks,
                    )
                    .unwrap_err();
                assert_eq!(err.kind(), ProcessingErrorKind::Io, "{err}");
                assert_eq!(err.refusal_reason(), None);
                let io_err = err
                    .source()
                    .and_then(|source| source.downcast_ref::<std::io::Error>())
                    .expect("read-only directory sink error must preserve io::Error source");
                assert_eq!(io_err.kind(), std::io::ErrorKind::PermissionDenied);
            }
        }
    }

    #[test]
    fn failing_writer_sink_reports_io_kind_and_preserves_source() {
        use std::error::Error as _;
        use std::io;

        struct FailOnWrite;
        impl io::Write for FailOnWrite {
            fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
                Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "simulated write failure",
                ))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        struct FailOnFlush(Vec<u8>);
        impl io::Write for FailOnFlush {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                self.0.extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "simulated flush failure",
                ))
            }
        }

        let engine = Engine::new(Threads::ONE).unwrap();
        let recipe = Recipe::new()
            .variant(Crop::full())
            .widths([32])
            .formats([OutputFormat::WebP])
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

        // Failing write().
        let mut fail_write = FailOnWrite;
        let mut write_sinks = [Sink::Writer(&mut fail_write)];
        let err = engine
            .run_into(
                Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg),
                &recipe,
                &mut write_sinks,
            )
            .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::Io, "{err}");
        assert_eq!(err.refusal_reason(), None);
        let io_err = err
            .source()
            .and_then(|source| source.downcast_ref::<io::Error>())
            .expect("failing writer write() must preserve io::Error source");
        assert_eq!(io_err.kind(), io::ErrorKind::BrokenPipe);
        assert!(io_err.to_string().contains("simulated write failure"));

        // Failing flush().
        let mut fail_flush = FailOnFlush(Vec::new());
        let mut flush_sinks = [Sink::Writer(&mut fail_flush)];
        let err = engine
            .run_into(
                Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg),
                &recipe,
                &mut flush_sinks,
            )
            .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::Io, "{err}");
        assert_eq!(err.refusal_reason(), None);
        let io_err = err
            .source()
            .and_then(|source| source.downcast_ref::<io::Error>())
            .expect("failing writer flush() must preserve io::Error source");
        assert_eq!(io_err.kind(), io::ErrorKind::WriteZero);
        assert!(io_err.to_string().contains("simulated flush failure"));

        // Malformed bytes still report MalformedInput with no io::Error source.
        let malformed = engine
            .run(
                Source::bytes(b"not a valid jpeg", ImageFormat::Jpeg),
                &recipe,
            )
            .unwrap_err();
        assert_eq!(malformed.kind(), ProcessingErrorKind::MalformedInput);
        assert!(malformed.source().is_none());
    }

    #[test]
    fn failing_later_sink_leaves_earlier_file_sinks_untouched_and_cleans_staging() {
        use std::io;
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct CleanupDir(std::path::PathBuf);
        impl Drop for CleanupDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        struct FailWriter;
        impl io::Write for FailWriter {
            fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "boom"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        let unique = format!(
            "recipe-staging-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        );
        let temp_root = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(unique);
        std::fs::create_dir_all(&temp_root).unwrap();
        let _cleanup = CleanupDir(temp_root.clone());

        let engine = Engine::new(Threads::ONE).unwrap();
        let recipe3 = Recipe::new()
            .variant(Crop::full())
            .widths([32, 32, 32])
            .formats([OutputFormat::WebP])
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

        // Case 1: third file sink fails (missing parent) -> first new file is
        // never created, second existing file retains its original bytes, and
        // no `.ferrisma-output-*` staging directories are left behind (#513).
        let new_file = temp_root.join("new.webp");
        let existing_file = temp_root.join("existing.webp");
        std::fs::write(&existing_file, b"previous-contents").unwrap();
        let missing_parent = temp_root.join("no-such-dir").join("third.webp");
        let mut sinks = [
            Sink::file(&new_file),
            Sink::file(&existing_file),
            Sink::file(&missing_parent),
        ];
        let err = engine
            .run_into(
                Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg),
                &recipe3,
                &mut sinks,
            )
            .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::Io, "{err}");
        assert!(
            !new_file.exists(),
            "new file must not be published on error"
        );
        assert_eq!(
            std::fs::read(&existing_file).unwrap(),
            b"previous-contents",
            "existing file must stay untouched on error"
        );
        let entries: Vec<_> = std::fs::read_dir(&temp_root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(entries, vec![std::ffi::OsString::from("existing.webp")]);

        // Case 2: a failing writer sink also prevents staged file publication.
        let recipe2 = Recipe::new()
            .variant(Crop::full())
            .widths([32, 32])
            .formats([OutputFormat::WebP])
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
        let mut fail_writer = FailWriter;
        let mut mixed_sinks = [Sink::file(&new_file), Sink::Writer(&mut fail_writer)];
        let err = engine
            .run_into(
                Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg),
                &recipe2,
                &mut mixed_sinks,
            )
            .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::Io, "{err}");
        assert!(!new_file.exists());
        let entries: Vec<_> = std::fs::read_dir(&temp_root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(entries, vec![std::ffi::OsString::from("existing.webp")]);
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

    #[cfg(feature = "webp-read")]
    #[test]
    fn multi_target_recipe_scopes_hidden_color_per_target_crop() {
        use ferrisma::pipeline::{Discarded, OutputSettings};
        use webp::api::encode::{
            Config, Encoder, Picture, PixelLayout, PixelRows, Preset, SampleForm,
        };

        let encode_lossless_exact = |width: u32, height: u32, rgba: &[u8]| {
            let config = Config::preset(Preset::Default, 70.0)
                .unwrap()
                .lossless(true)
                .exact(true);
            let mut picture = Picture::import(
                PixelRows {
                    layout: PixelLayout::Rgba,
                    width,
                    height,
                    stride: (width * 4) as usize,
                    data: rgba,
                },
                SampleForm::Argb,
            )
            .unwrap();
            Encoder::new(&config).encode(&mut picture).unwrap()
        };

        let (w, h) = (32_u32, 16_u32);
        let mut rgba = vec![80_u8; (w * h * 4) as usize];
        for px in rgba.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[80, 120, 160, 255]);
        }
        // Left half (x < 16) has hidden color; right half (x >= 16) has only
        // clean transparent black (0, 0, 0, 0) and opaque pixels.
        let left_idx = ((2 * w + 2) * 4) as usize;
        rgba[left_idx..left_idx + 4].copy_from_slice(&[255, 0, 0, 0]);
        let right_idx = ((4 * w + 20) * 4) as usize;
        rgba[right_idx..right_idx + 4].copy_from_slice(&[0, 0, 0, 0]);
        let encoded_webp = encode_lossless_exact(w, h, &rgba);

        let recipe = Recipe::new()
            .variant(Crop::rect(0, 0, 16, 16))
            .widths([8, 12])
            .formats([OutputFormat::WebP])
            .variant(Crop::rect(16, 0, 16, 16))
            .widths([8, 12])
            .formats([OutputFormat::WebP])
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

        for precision in [
            ferrisma::pipeline::WorkingPrecision::F32,
            ferrisma::pipeline::WorkingPrecision::F64Reference,
        ] {
            let recipe = recipe.clone().with_precision(precision);
            for threads in [Threads::ONE, Threads::Automatic] {
                let engine = Engine::new(threads).unwrap();
                let out = engine
                    .run(Source::bytes(&encoded_webp, ImageFormat::WebP), &recipe)
                    .unwrap();
                assert_eq!(out.targets.len(), 4);
                let flags: Vec<bool> = out
                    .targets
                    .iter()
                    .map(|t| t.report.discarded.contains(Discarded::HiddenColor))
                    .collect();
                assert_eq!(
                    flags,
                    [true, true, false, false],
                    "{precision:?} {threads:?}"
                );
            }
        }

        // Hidden color inside the union bounding box but outside both diagonal
        // crops must not be reported on either target (while full-frame transcode sees it).
        let mut diag_rgba = vec![80_u8; (w * h * 4) as usize];
        for px in diag_rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        let idx = ((2 * w + 24) * 4) as usize;
        diag_rgba[idx..idx + 4].copy_from_slice(&[200, 100, 50, 0]);
        let diag_webp = encode_lossless_exact(w, h, &diag_rgba);
        let full_check = transcode(
            &diag_webp,
            ImageFormat::WebP,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing),
        )
        .unwrap();
        assert!(full_check.report.discarded.contains(Discarded::HiddenColor));
        let diag_recipe = Recipe::new()
            .variant(Crop::rect(0, 0, 8, 8))
            .widths([8])
            .formats([OutputFormat::WebP])
            .variant(Crop::rect(24, 8, 8, 8))
            .widths([8])
            .formats([OutputFormat::WebP])
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
        let diag_out = Engine::new(Threads::ONE)
            .unwrap()
            .run(Source::bytes(&diag_webp, ImageFormat::WebP), &diag_recipe)
            .unwrap();
        assert!(
            diag_out
                .targets
                .iter()
                .all(|t| !t.report.discarded.contains(Discarded::HiddenColor))
        );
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
    assert_eq!(outputs.report.resize_executions, 6);
    assert_eq!(outputs.report.shared_intermediates_materialized, 6);
    assert_eq!(outputs.report.shared_intermediate_reuses, 6);
    assert!(outputs.report.source_buffer_bytes > 0);
    assert!(outputs.report.shared_intermediate_peak_bytes > 0);

    for target in &outputs.targets {
        assert_eq!(target.report.engine_full_frame_intermediates, 1);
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

#[cfg(all(feature = "jpeg-read", feature = "webp-write"))]
#[test]
fn unique_geometries_and_single_target_materialize_zero_shared_intermediates() {
    const SAMPLE_JPEG: &[u8] = include_bytes!("fixtures/sample.jpg");

    let engine = Engine::new(Threads::ONE).unwrap();

    // Single target: streams directly with zero source buffer and zero shared intermediates.
    let single_recipe = Recipe::new()
        .variant(Crop::full())
        .widths([32])
        .formats([OutputFormat::WebP])
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
    let single = engine
        .run(
            Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg),
            &single_recipe,
        )
        .unwrap();
    assert_eq!(single.report.decoder_requests, 1);
    assert_eq!(single.report.source_buffer_bytes, 0);
    assert_eq!(single.report.resize_executions, 1);
    assert_eq!(single.report.shared_intermediates_materialized, 0);
    assert_eq!(single.report.shared_intermediate_reuses, 0);
    assert_eq!(single.report.shared_intermediate_peak_bytes, 0);
    assert_eq!(single.targets[0].report.engine_full_frame_intermediates, 0);

    // Multi-target with unique geometries (1 format x 3 widths): buffers source once,
    // materializes zero resized intermediates.
    let multi_unique = Recipe::new()
        .variant(Crop::full())
        .widths([16, 24, 32])
        .formats([OutputFormat::WebP])
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
    let unique = engine
        .run(Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg), &multi_unique)
        .unwrap();
    assert_eq!(unique.report.decoder_requests, 1);
    assert!(unique.report.source_buffer_bytes > 0);
    assert_eq!(unique.report.resize_executions, 3);
    assert_eq!(unique.report.shared_intermediates_materialized, 0);
    assert_eq!(unique.report.shared_intermediate_reuses, 0);
    assert_eq!(unique.report.shared_intermediate_peak_bytes, 0);
    for target in &unique.targets {
        assert_eq!(target.report.engine_full_frame_intermediates, 0);
    }
}

#[cfg(all(
    feature = "jpeg-read",
    feature = "avif-write",
    feature = "webp-write",
    feature = "jpeg-xl-write"
))]
#[test]
fn three_format_recipe_reuses_shared_intermediates_with_exact_budget_and_bit_identity() {
    use ferrisma::pipeline::{
        OutputGeometry, ResizeOptions, TransformOptions, WorkingPrecision, transcode,
    };

    const SAMPLE_JPEG: &[u8] = include_bytes!("fixtures/sample.jpg");

    let recipe = Recipe::new()
        .variant(Crop::aspect(16, 9).focus(Focus::Center))
        .layout(Layout::css(16).densities([1, 2, 3]))
        .formats([OutputFormat::Avif, OutputFormat::WebP, OutputFormat::JpegXl])
        .quality(Quality::High)
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

    let engine_1t = Engine::new(Threads::ONE).unwrap();
    let engine_auto = Engine::new(Threads::Automatic).unwrap();

    let out_1t = engine_1t
        .run(Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg), &recipe)
        .unwrap();
    let out_auto = engine_auto
        .run(Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg), &recipe)
        .unwrap();

    for out in [&out_1t, &out_auto] {
        assert_eq!(out.report.decoder_requests, 1);
        assert_eq!(out.targets.len(), 9);
        assert_eq!(out.report.resize_executions, 3);
        assert_eq!(out.report.shared_intermediates_materialized, 3);
        assert_eq!(out.report.shared_intermediate_reuses, 6);
        assert_eq!(
            out.report.resize_executions + out.report.shared_intermediate_reuses,
            9
        );
        let expected_source_bytes = usize::try_from(out.report.union_crop.width()).unwrap()
            * usize::try_from(out.report.union_crop.height()).unwrap()
            * 3;
        assert_eq!(out.report.source_buffer_bytes, expected_source_bytes);
        assert!(out.report.peak_managed_bytes >= out.report.shared_intermediate_peak_bytes);
    }

    // Sequential mode materializes one geometry group at a time and drops it
    // before the next group starts, so peak shared intermediate bytes equal the
    // single largest target's RGBA8 frame (4 B/px).
    let largest_frame_bytes = out_1t
        .targets
        .iter()
        .map(|t| usize::try_from(t.width).unwrap() * usize::try_from(t.height).unwrap() * 4)
        .max()
        .unwrap();
    assert_eq!(
        out_1t.report.shared_intermediate_peak_bytes,
        largest_frame_bytes
    );

    // F64Reference also shares quantized intermediates across formats cleanly.
    let f64_recipe = recipe
        .clone()
        .with_precision(WorkingPrecision::F64Reference);
    let out_f64 = engine_1t
        .run(Source::bytes(SAMPLE_JPEG, ImageFormat::Jpeg), &f64_recipe)
        .unwrap();
    assert_eq!(out_f64.report.resize_executions, 3);
    assert_eq!(out_f64.report.shared_intermediates_materialized, 3);
    assert_eq!(out_f64.report.shared_intermediate_reuses, 6);
    assert_eq!(
        out_f64.report.shared_intermediate_peak_bytes,
        largest_frame_bytes
    );

    for ((t1, ta), tf64) in out_1t
        .targets
        .iter()
        .zip(out_auto.targets.iter())
        .zip(out_f64.targets.iter())
    {
        assert_eq!(t1.bytes, ta.bytes);
        assert_eq!(t1.report.engine_full_frame_intermediates, 1);

        let variant = &recipe.variants()[t1.variant_index];
        let settings = variant.quality_for(t1.width).resolve_settings(
            t1.format,
            t1.density,
            recipe.encoder_overrides(),
        );
        let standalone_opts = TransformOptions::new(OutputGeometry::Resize(
            ResizeOptions::default().with_width(t1.width),
        ))
        .with_crop(Some(t1.crop))
        .with_output(settings.clone())
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
        let standalone = transcode(SAMPLE_JPEG, ImageFormat::Jpeg, &standalone_opts).unwrap();
        assert_eq!(t1.bytes, standalone.bytes);

        let standalone_f64 = transcode(
            SAMPLE_JPEG,
            ImageFormat::Jpeg,
            &standalone_opts.with_precision(WorkingPrecision::F64Reference),
        )
        .unwrap();
        assert_eq!(tf64.bytes, standalone_f64.bytes);
    }
}

#[cfg(all(
    feature = "jpeg-xl-read",
    feature = "avif-write",
    feature = "webp-write",
    feature = "jpeg-xl-write"
))]
#[test]
fn mixed_output_depths_with_alpha_share_linear_f32_intermediate_bit_identically() {
    use ferrisma::pipeline::{OutputGeometry, ResizeOptions, TransformOptions, transcode};

    // 12-bit RGBA JPEG XL fixture: resolves WebP -> 8-bit, AVIF -> 12-bit, JXL -> 12-bit.
    const DEEP_RGBA_JXL: &[u8] = include_bytes!("fixtures/jxl-deep/d12-37x19-a1-lossless.jxl");

    let recipe = Recipe::new()
        .variant(Crop::full())
        .widths([20, 30])
        .formats([OutputFormat::WebP, OutputFormat::Avif, OutputFormat::JpegXl])
        .quality(Quality::High)
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

    let engine_1t = Engine::new(Threads::ONE).unwrap();
    let engine_auto = Engine::new(Threads::Automatic).unwrap();

    let out_1t = engine_1t
        .run(Source::bytes(DEEP_RGBA_JXL, ImageFormat::JpegXl), &recipe)
        .unwrap();
    let out_auto = engine_auto
        .run(Source::bytes(DEEP_RGBA_JXL, ImageFormat::JpegXl), &recipe)
        .unwrap();

    for out in [&out_1t, &out_auto] {
        assert_eq!(out.report.decoder_requests, 1);
        assert_eq!(out.targets.len(), 6);
        assert_eq!(out.report.resize_executions, 2);
        assert_eq!(out.report.shared_intermediates_materialized, 2);
        assert_eq!(out.report.shared_intermediate_reuses, 4);
    }

    // Sequential mode holds one LinearF32 intermediate (16 B/px) at a time.
    let largest_linear_bytes = out_1t
        .targets
        .iter()
        .map(|t| {
            usize::try_from(t.width).unwrap()
                * usize::try_from(t.height).unwrap()
                * 4
                * std::mem::size_of::<f32>()
        })
        .max()
        .unwrap();
    assert_eq!(
        out_1t.report.shared_intermediate_peak_bytes,
        largest_linear_bytes
    );

    for (t1, ta) in out_1t.targets.iter().zip(out_auto.targets.iter()) {
        assert_eq!(t1.bytes, ta.bytes);
        let variant = &recipe.variants()[t1.variant_index];
        let settings = variant.quality_for(t1.width).resolve_settings(
            t1.format,
            t1.density,
            recipe.encoder_overrides(),
        );
        let standalone_opts = TransformOptions::new(OutputGeometry::Resize(
            ResizeOptions::default().with_width(t1.width),
        ))
        .with_crop(Some(t1.crop))
        .with_output(settings)
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
        let standalone = transcode(DEEP_RGBA_JXL, ImageFormat::JpegXl, &standalone_opts).unwrap();
        assert_eq!(
            t1.bytes, standalone.bytes,
            "mixed-depth linear-f32 shared intermediate mismatch for format={:?} width={}",
            t1.format, t1.width
        );
    }
}

#[cfg(all(feature = "jpeg-read", feature = "webp-write"))]
#[test]
fn tight_budget_gracefully_falls_back_from_shared_intermediate_and_stays_bit_identical() {
    const PARIS_JPEG: &[u8] = include_bytes!("fixtures/decoder-work/paris-420.jpg");

    // Two identical-geometry 403x302 WebP targets (different qualities):
    // - Shared intermediate path holds `SharedResizedFrame` (487 KB) + `WebpSink`
    //   (487 KB) simultaneously (~974 KB peak).
    // - Direct fallback holds `CachedRegion` (365 KB) + `WebpSink` (487 KB)
    //   (~853 KB peak), so a tight budget in between cleanly degrades to direct
    //   streaming with bit-identical output and zero leaked reservations.
    let base_recipe = Recipe::new()
        .variant(Crop::full())
        .widths([403])
        .formats([OutputFormat::WebP])
        .quality(Quality::High)
        .variant(Crop::full())
        .widths([403])
        .formats([OutputFormat::WebP])
        .quality(Quality::Low)
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

    let engine = Engine::new(Threads::ONE).unwrap();
    let shared = engine
        .run(Source::bytes(PARIS_JPEG, ImageFormat::Jpeg), &base_recipe)
        .unwrap();
    assert_eq!(shared.report.resize_executions, 1);
    assert_eq!(shared.report.shared_intermediates_materialized, 1);
    assert_eq!(shared.report.shared_intermediate_reuses, 1);
    let shared_frame_bytes = usize::try_from(shared.targets[0].width).unwrap()
        * usize::try_from(shared.targets[0].height).unwrap()
        * 4;
    assert_eq!(
        shared.report.shared_intermediate_peak_bytes,
        shared_frame_bytes
    );

    // Budget just below `shared.report.peak_managed_bytes` cannot hold both the
    // shared intermediate and the encoder sink frame simultaneously, so it
    // degrades cleanly to direct streaming.
    let tight_limit = shared.report.peak_managed_bytes.saturating_sub(1);
    let tight_recipe = base_recipe
        .clone()
        .with_limits(RecipeLimits::default().with_max_managed_bytes(tight_limit));
    let fallback = engine
        .run(Source::bytes(PARIS_JPEG, ImageFormat::Jpeg), &tight_recipe)
        .unwrap();
    assert_eq!(fallback.report.decoder_requests, 1);
    assert_eq!(fallback.report.shared_intermediates_materialized, 0);
    assert_eq!(fallback.report.shared_intermediate_reuses, 0);
    assert_eq!(fallback.report.resize_executions, 2);
    assert!(fallback.report.peak_managed_bytes <= tight_limit);
    for (a, b) in shared.targets.iter().zip(fallback.targets.iter()) {
        assert_eq!(a.bytes, b.bytes);
    }

    // Budget smaller than `CachedRegion` itself refuses cleanly.
    let impossible =
        base_recipe
            .with_limits(RecipeLimits::default().with_max_managed_bytes(
                shared.report.source_buffer_bytes.saturating_sub(1).max(1),
            ));
    let err = engine
        .run(Source::bytes(PARIS_JPEG, ImageFormat::Jpeg), &impossible)
        .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);
}

#[cfg(all(feature = "jpeg-xl-read", feature = "webp-write"))]
#[test]
fn focus_metadata_reads_jxl_raw_and_brob_xmp_and_respects_budget() {
    use ferrisma::pipeline::{Discarded, InputProfilePolicy};
    use ferrisma::recipe::{RecipeLimits, ResolvedFocus};

    fn iso_box(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let size = u32::try_from(body.len() + 8).unwrap();
        let mut out = size.to_be_bytes().to_vec();
        out.extend_from_slice(&kind);
        out.extend_from_slice(body);
        out
    }

    // RFC 7932 uncompressed Brotli meta-block followed by empty last block (`0x03`).
    fn brotli_uncompressed(payload: &[u8]) -> Vec<u8> {
        let mlen_minus_1 = u32::try_from(payload.len() - 1).unwrap();
        let header = (mlen_minus_1 << 4) | (1_u32 << 20);
        let mut out = Vec::with_capacity(3 + payload.len() + 1);
        out.extend_from_slice(&header.to_le_bytes()[..3]);
        out.extend_from_slice(payload);
        out.push(0x03);
        out
    }

    // 300x260 landscape-ish JXL codestream so a 1:2 portrait aspect crop has
    // horizontal freedom to shift left/right when metadata focus is applied.
    let codestream = include_bytes!("fixtures/jxl-lossless/rgb-300x260.jxl");
    let right_iptc_xmp = br#"<x:xmpmeta><rdf:RDF><rdf:Description>
        <Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" Iptc4xmpExt:rbUnit="relative"
            Iptc4xmpExt:rbX="0.80" Iptc4xmpExt:rbY="0.10" Iptc4xmpExt:rbW="0.15" Iptc4xmpExt:rbH="0.20"/>
    </rdf:Description></rdf:RDF></x:xmpmeta>"#;

    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe = Recipe::new()
        .variant(Crop::aspect(1, 2).focus(Focus::Metadata))
        .widths([64])
        .formats([OutputFormat::WebP])
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

    // Bare codestream without XMP falls back to center.
    let plain = engine
        .run(Source::bytes(codestream, ImageFormat::JpegXl), &recipe)
        .unwrap();
    assert_eq!(
        plain.targets[0].focus_used,
        ResolvedFocus::MetadataFallbackCenter
    );
    assert!(!plain.targets[0].report.discarded.contains(Discarded::Xmp));

    let mut base = b"\0\0\0\x0cJXL \r\n\x87\n".to_vec();
    base.extend(iso_box(*b"ftyp", b"jxl \0\0\0\0jxl "));

    // Uncompressed `xml ` box shifts crop right and still reports Discarded::Xmp.
    let mut raw_jxl = base.clone();
    raw_jxl.extend(iso_box(*b"xml ", right_iptc_xmp));
    raw_jxl.extend(iso_box(*b"jxlc", codestream));
    let raw_out = engine
        .run(Source::bytes(&raw_jxl, ImageFormat::JpegXl), &recipe)
        .unwrap();
    assert_eq!(raw_out.targets[0].focus_used, ResolvedFocus::MetadataIptc);
    assert!(raw_out.targets[0].crop.x() > plain.targets[0].crop.x());
    assert!(raw_out.targets[0].report.discarded.contains(Discarded::Xmp));

    // Brotli-compressed `brob`/`xml ` box produces the exact same shifted crop
    // and still reports Discarded::Xmp.
    let mut brob_body = b"xml ".to_vec();
    brob_body.extend(brotli_uncompressed(right_iptc_xmp));
    let mut brob_jxl = base;
    brob_jxl.extend(iso_box(*b"brob", &brob_body));
    brob_jxl.extend(iso_box(*b"jxlc", codestream));
    let brob_out = engine
        .run(Source::bytes(&brob_jxl, ImageFormat::JpegXl), &recipe)
        .unwrap();
    assert_eq!(brob_out.targets[0].focus_used, ResolvedFocus::MetadataIptc);
    assert_eq!(brob_out.targets[0].crop, raw_out.targets[0].crop);
    assert!(
        brob_out.targets[0]
            .report
            .discarded
            .contains(Discarded::Xmp)
    );

    // A managed budget smaller than the decompressed `brob` XMP must fail with
    // ResourceExhausted rather than silently falling back to center (ADR-0042 D3).
    let tiny_budget_recipe = recipe
        .clone()
        .with_limits(RecipeLimits::default().with_max_managed_bytes(32));
    let err = engine
        .run(
            Source::bytes(&brob_jxl, ImageFormat::JpegXl),
            &tiny_budget_recipe,
        )
        .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);
}

#[cfg(all(feature = "avif-read", feature = "webp-write", feature = "icc"))]
#[test]
fn focus_metadata_reads_avif_xmp_item_via_decoder() {
    use ferrisma::pipeline::{Discarded, InputProfilePolicy};
    use ferrisma::recipe::ResolvedFocus;

    let mut avif =
        std::fs::read("codecs/libavif-rs/upstream/libavif/tests/data/paris_icc_exif_xmp.avif")
            .unwrap();
    let start = avif
        .windows(9)
        .position(|w| w == b"<?xpacket")
        .expect("XMP packet start in paris_icc_exif_xmp.avif");
    let end_tag = b"</x:xmpmeta>";
    let end = avif[start..]
        .windows(end_tag.len())
        .position(|w| w == end_tag)
        .map(|off| start + off + end_tag.len())
        .expect("XMP packet end");
    let slot_len = end - start;

    let left_mwg_xmp = br#"<x:xmpmeta><rdf:RDF><rdf:Description>
        <mwg-rs:RegionList><rdf:Bag><rdf:li>
            <mwg-rs:Type>Face</mwg-rs:Type>
            <mwg-rs:Area stArea:x="0.10" stArea:y="0.50" stArea:w="0.10" stArea:h="0.10" stArea:unit="normalized"/>
        </rdf:li></rdf:Bag></mwg-rs:RegionList>
    </rdf:Description></rdf:RDF></x:xmpmeta>"#;
    assert!(left_mwg_xmp.len() <= slot_len);
    let mut patched_xmp = vec![b' '; slot_len];
    patched_xmp[..left_mwg_xmp.len()].copy_from_slice(left_mwg_xmp);
    avif[start..end].copy_from_slice(&patched_xmp);

    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe = Recipe::new()
        .variant(Crop::aspect(1, 2).focus(Focus::Metadata))
        .widths([64])
        .formats([OutputFormat::WebP])
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc);

    let out = engine
        .run(Source::bytes(&avif, ImageFormat::Avif), &recipe)
        .unwrap();
    assert_eq!(out.targets[0].focus_used, ResolvedFocus::MetadataMwg);
    assert_eq!(out.targets[0].crop.x(), 0);
    assert!(out.targets[0].report.discarded.contains(Discarded::Xmp));
}

#[cfg(all(feature = "jpeg-read", feature = "webp-write", feature = "avif-write"))]
#[test]
fn run_batch_matches_individual_run_bit_for_bit_and_isolates_errors() {
    use std::num::NonZeroUsize;

    use ferrisma::recipe::RecipeBatchItem;

    let sample_jpeg: &[u8] = include_bytes!("fixtures/sample.jpg");
    let bad_jpeg: &[u8] = b"\xff\xd8\xff\xe0\x00\x04truncated";

    let recipe_multi = Recipe::new()
        .variant(Crop::aspect(16, 9))
        .widths([64, 128])
        .formats([OutputFormat::WebP, OutputFormat::Avif])
        .quality(Quality::Medium)
        .variant(Crop::aspect(4, 3))
        .widths([48])
        .formats([OutputFormat::WebP, OutputFormat::Avif])
        .quality(Quality::Medium)
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

    let recipe_single = Recipe::new()
        .variant(Crop::full())
        .widths([64])
        .formats([OutputFormat::WebP])
        .quality(Quality::Medium)
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

    let engine = Engine::new(Threads::Count(NonZeroUsize::new(4).unwrap())).unwrap();

    // Empty batch returns empty vec.
    assert!(engine.run_batch(&[]).is_empty());

    let items = [
        RecipeBatchItem::new(Source::bytes(sample_jpeg, ImageFormat::Jpeg), &recipe_multi),
        RecipeBatchItem::new(
            Source::bytes(sample_jpeg, ImageFormat::Jpeg),
            &recipe_single,
        ),
        RecipeBatchItem::new(Source::bytes(bad_jpeg, ImageFormat::Jpeg), &recipe_multi),
        RecipeBatchItem::new(Source::bytes(sample_jpeg, ImageFormat::Jpeg), &recipe_multi),
    ];

    let batch_results = engine.run_batch(&items);
    assert_eq!(batch_results.len(), items.len());

    // Error isolation: malformed item fails in its own slot without aborting siblings.
    let bad_err = batch_results[2]
        .as_ref()
        .expect_err("malformed input must fail in its own slot");
    assert_eq!(bad_err.kind(), ProcessingErrorKind::MalformedInput);

    // Every valid slot matches individual `Engine::run` byte-for-byte.
    for idx in [0_usize, 1, 3] {
        let batch_out = batch_results[idx]
            .as_ref()
            .unwrap_or_else(|e| panic!("batch item {idx} unexpectedly failed: {e}"));
        let single_out = engine
            .run(items[idx].source().clone(), items[idx].recipe())
            .unwrap();
        assert_eq!(batch_out.report.decoder_requests, 1);
        assert_eq!(
            batch_out.report.shared_intermediate_reuses,
            single_out.report.shared_intermediate_reuses
        );
        assert_eq!(batch_out.targets.len(), single_out.targets.len());
        for (b, s) in batch_out.targets.iter().zip(&single_out.targets) {
            assert_eq!((b.format, b.width, b.height), (s.format, s.width, s.height));
            assert_eq!(
                b.bytes, s.bytes,
                "batch item {idx} target {:?} {}x{} must be bit-identical to Engine::run",
                b.format, b.width, b.height
            );
        }
    }
}
