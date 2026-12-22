//! End-to-end parity tests for opt-in JPEG output (`jpeg-write`, ADR-0053).

#![allow(
    clippy::cast_possible_truncation,
    reason = "synthetic test image pixel and TIFF length helpers use bounded dimensions"
)]
#![cfg(all(
    feature = "jpeg-read",
    feature = "jpeg-write",
    feature = "png-read",
    feature = "png-write",
    feature = "icc"
))]

use ferrisma::pipeline::{
    ChromaSubsampling, CodecMemoryEstimate, Discarded, Engine, HdrPolicy, HdrToneMapOptions,
    ImageFormat, InputProfilePolicy, InspectionLimits, JpegOptions, JpegScanMode, MetadataPolicy,
    OutputFormat, OutputGeometry, OutputSettings, ProcessingErrorKind, RefusalReason, Threads,
    TransformOptions, inspect, transcode,
};
use ferrisma::recipe::{Crop, EncoderOverrides, Layout, Quality, Recipe, Source};

fn make_srgb_png(w: u32, h: u32, alpha: u8) -> Vec<u8> {
    let mut enc = ferrisma_png::StreamingEncoder::new(ferrisma_png::EncoderConfig {
        width: w,
        height: h,
        color_type: ferrisma_png::ColorType::TruecolorAlpha,
        bit_depth: 8,
        compression: ferrisma_png::PngCompression::Fastest,
        filter: ferrisma_png::PngFilter::None,
        color: ferrisma_png::ColorSignal::Srgb,
        max_output_bytes: 16 * 1024 * 1024,
    })
    .unwrap();
    let mut row = vec![0u8; w as usize * 4];
    for y in 0..h {
        for x in 0..w {
            let i = x as usize * 4;
            row[i] = ((x * 255) / w.max(1)) as u8;
            row[i + 1] = ((y * 255) / h.max(1)) as u8;
            row[i + 2] = 128;
            row[i + 3] = alpha;
        }
        enc.write_row_u8(&row).unwrap();
    }
    enc.finish().unwrap()
}

fn make_16bit_png(w: u32, h: u32, hdr_pq: bool) -> Vec<u8> {
    let color = if hdr_pq {
        ferrisma_png::ColorSignal::Cicp {
            cicp: [9, 16, 0, 1],
            clli: None,
            mdcv: None,
        }
    } else {
        ferrisma_png::ColorSignal::Srgb
    };
    let mut enc = ferrisma_png::StreamingEncoder::new(ferrisma_png::EncoderConfig {
        width: w,
        height: h,
        color_type: ferrisma_png::ColorType::Truecolor,
        bit_depth: 16,
        compression: ferrisma_png::PngCompression::Fastest,
        filter: ferrisma_png::PngFilter::None,
        color,
        max_output_bytes: 4 * 1024 * 1024,
    })
    .unwrap();
    let mut row = vec![0u16; w as usize * 3];
    for y in 0..h {
        for x in 0..w {
            let i = x as usize * 3;
            row[i] = ((x * 65_535) / w.max(1)) as u16;
            row[i + 1] = ((y * 65_535) / h.max(1)) as u16;
            row[i + 2] = 32_768;
        }
        enc.write_row_u16(&row).unwrap();
    }
    enc.finish().unwrap()
}

fn make_png_with_exif_and_xmp(w: u32, h: u32) -> Vec<u8> {
    // Minimal little-endian TIFF with IFD0 Artist="Ferrisma" + Orientation=6.
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II*\0");
    tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset
    tiff.extend_from_slice(&2u16.to_le_bytes()); // 2 entries
    // Entry 1: Orientation (0x0112), SHORT (3), count=1, value=6
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&6u16.to_le_bytes());
    tiff.extend_from_slice(&0u16.to_le_bytes());
    // Entry 2: Artist (0x013B), ASCII (2), count=9, offset=8 + 2 + 2*12 + 4 = 38
    let artist = b"Ferrisma\0";
    tiff.extend_from_slice(&0x013Bu16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&(artist.len() as u32).to_le_bytes());
    tiff.extend_from_slice(&38u32.to_le_bytes());
    // Next IFD offset = 0
    tiff.extend_from_slice(&0u32.to_le_bytes());
    tiff.extend_from_slice(artist);

    let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:rights><rdf:Alt><rdf:li xml:lang="x-default">Copyright 2026 Ferrisma</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#;

    let mut enc = ferrisma_png::StreamingEncoder::new_with_metadata(
        ferrisma_png::EncoderConfig {
            width: w,
            height: h,
            color_type: ferrisma_png::ColorType::Truecolor,
            bit_depth: 8,
            compression: ferrisma_png::PngCompression::Fastest,
            filter: ferrisma_png::PngFilter::None,
            color: ferrisma_png::ColorSignal::Srgb,
            max_output_bytes: 4 * 1024 * 1024,
        },
        Some(&tiff),
        Some(xmp),
    )
    .unwrap();
    let row = vec![120u8; w as usize * 3];
    for _ in 0..h {
        enc.write_row_u8(&row).unwrap();
    }
    enc.finish().unwrap()
}

#[test]
fn jpeg_round_trips_baseline_and_progressive_with_srgb_icc_and_clean_metadata() {
    let input = make_srgb_png(33, 25, 255);
    for (mode, expected_basis) in [
        (JpegScanMode::Baseline, "jpeg-2pass-baseline-tables"),
        (JpegScanMode::Progressive, "jpeg-2pass-progressive-tables"),
    ] {
        for chroma in [
            ChromaSubsampling::Yuv420,
            ChromaSubsampling::Yuv422,
            ChromaSubsampling::Yuv444,
        ] {
            let options = TransformOptions::new(OutputGeometry::Exact {
                width: 33,
                height: 25,
            })
            .with_output(OutputSettings::Jpeg(
                JpegOptions::default()
                    .with_quality(88)
                    .with_chroma(chroma)
                    .with_scan_mode(mode),
            ))
            .with_encoder_threads(Threads::Count(std::num::NonZeroUsize::new(4).unwrap()));

            let out = transcode(&input, ImageFormat::Png, &options).unwrap();
            assert_eq!(out.format, OutputFormat::Jpeg);
            assert!(out.bytes.starts_with(&[0xFF, 0xD8, 0xFF, 0xE0]));
            assert_eq!(out.report.encoder_backend, "ferrisma-jpeg-enc");
            assert_eq!(out.report.encoder_threads, 1);
            assert!(!out.report.opaque_encoder_memory);
            assert!(out.report.encoder_output_frame_bytes > 0);
            assert!(matches!(
                out.report.encoder_internal_memory,
                CodecMemoryEstimate::Estimated { basis, .. } if basis == expected_basis
            ));

            // Round-trip inspect and decode through `jpeg-read` under `UseRenderedIcc`.
            let info =
                inspect(&out.bytes, ImageFormat::Jpeg, &InspectionLimits::default()).unwrap();
            assert_eq!(info.width, 33);
            assert_eq!(info.height, 25);

            let round_trip = transcode(
                &out.bytes,
                ImageFormat::Jpeg,
                &TransformOptions::new(OutputGeometry::Exact {
                    width: 33,
                    height: 25,
                })
                .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
                .with_output(OutputSettings::default_for(OutputFormat::Png)),
            )
            .unwrap();
            assert!(
                !round_trip
                    .report
                    .discarded
                    .contains(Discarded::OtherMetadata),
                "emitted JFIF/ICC JPEG should not report OtherMetadata on round-trip: {:?}",
                round_trip.report.discarded
            );
        }
    }
}

#[test]
fn transparent_input_refuses_with_unsupported_output_alpha_and_opaque_rgba_succeeds() {
    let translucent = make_srgb_png(16, 16, 128);
    let options = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Jpeg));

    let err = transcode(&translucent, ImageFormat::Png, &options).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::UnsupportedOutputAlpha)
    );

    // Fully opaque RGBA PNG (alpha == 255 everywhere) must succeed cleanly.
    let opaque_rgba = make_srgb_png(16, 16, 255);
    let ok = transcode(&opaque_rgba, ImageFormat::Png, &options).unwrap();
    assert_eq!(ok.format, OutputFormat::Jpeg);
}

#[test]
fn hdr_preserve_refuses_and_tonemap_and_deep_sdr_report_expected_discards() {
    let hdr = make_16bit_png(16, 16, true);
    let preserve_err = transcode(
        &hdr,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_hdr_policy(HdrPolicy::Preserve)
        .with_output(OutputSettings::default_for(OutputFormat::Jpeg)),
    )
    .unwrap_err();
    assert_eq!(preserve_err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(
        preserve_err.refusal_reason(),
        Some(RefusalReason::HdrTransfer)
    );

    let tonemapped = transcode(
        &hdr,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
        .with_output(OutputSettings::default_for(OutputFormat::Jpeg)),
    )
    .unwrap();
    assert_eq!(tonemapped.format, OutputFormat::Jpeg);
    assert_eq!(tonemapped.report.output_depth, 8);
    assert!(
        tonemapped
            .report
            .discarded
            .contains(Discarded::HdrDynamicRange)
    );
    assert!(
        tonemapped
            .report
            .discarded
            .contains(Discarded::PrecisionReduced)
    );

    let sdr16 = make_16bit_png(16, 16, false);
    let sdr_out = transcode(
        &sdr16,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Jpeg)),
    )
    .unwrap();
    assert_eq!(sdr_out.report.input_depth, 16);
    assert_eq!(sdr_out.report.output_depth, 8);
    assert!(
        sdr_out
            .report
            .discarded
            .contains(Discarded::PrecisionReduced)
    );
}

#[test]
fn selective_metadata_preservation_round_trips_exif_and_xmp_through_jpeg() {
    let src = make_png_with_exif_and_xmp(16, 12);

    // DropAll omits EXIF and XMP and reports them discarded.
    let dropped = transcode(
        &src,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 12,
            height: 16,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Jpeg)),
    )
    .unwrap();
    assert!(dropped.report.preserved_metadata.is_empty());
    assert!(dropped.report.discarded.contains(Discarded::Exif));
    assert!(dropped.report.discarded.contains(Discarded::Xmp));

    // KeepSafe preserves Artist + XMP rights while stripping non-identity Orientation.
    let kept = transcode(
        &src,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 12,
            height: 16,
        })
        .with_metadata_policy(MetadataPolicy::KeepSafe)
        .with_output(OutputSettings::default_for(OutputFormat::Jpeg)),
    )
    .unwrap();
    assert!(kept.report.preserved_metadata.exif);
    assert!(kept.report.preserved_metadata.xmp);
    assert!(!kept.report.discarded.contains(Discarded::Exif));
    assert!(!kept.report.discarded.contains(Discarded::Xmp));

    // Round-trip inspect confirms upright dimensions (no double rotation!) and preserved EXIF/XMP.
    let info = inspect(&kept.bytes, ImageFormat::Jpeg, &InspectionLimits::default()).unwrap();
    assert_eq!(info.width, 12);
    assert_eq!(info.height, 16);
    assert!(kept.bytes.windows(8).any(|w| w == b"Ferrisma"));
    assert!(
        kept.bytes
            .windows(23)
            .any(|w| w == b"Copyright 2026 Ferrisma")
    );
}

#[test]
fn invalid_jpeg_options_and_limits_fail_closed() {
    let input = make_srgb_png(16, 16, 255);
    for bad_q in [0u8, 101u8] {
        let err = transcode(
            &input,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 16,
                height: 16,
            })
            .with_output(OutputSettings::Jpeg(
                JpegOptions::default().with_quality(bad_q),
            )),
        )
        .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);
    }

    let limit_err = transcode(
        &input,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_max_output_bytes(64)
        .with_output(OutputSettings::default_for(OutputFormat::Jpeg)),
    )
    .unwrap_err();
    assert_eq!(limit_err.kind(), ProcessingErrorKind::OutputLimitExceeded);

    let budget_err = transcode(
        &input,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_max_managed_bytes(256)
        .with_output(OutputSettings::default_for(OutputFormat::Jpeg)),
    )
    .unwrap_err();
    assert_eq!(budget_err.kind(), ProcessingErrorKind::ResourceExhausted);
}

#[test]
fn recipe_supports_jpeg_output_overrides_canonical_hash_and_refuses_lossless() {
    let input = make_srgb_png(32, 32, 255);
    let engine = Engine::new(Threads::ONE).unwrap();

    // Lossless quality targeting JPEG must be refused before decoding.
    let lossless_jpeg = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([16]))
        .formats([OutputFormat::Jpeg])
        .quality(Quality::Lossless);
    let err = engine
        .run(Source::bytes(&input, ImageFormat::Png), &lossless_jpeg)
        .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);

    // Unused JPEG override must be refused.
    let unused_override = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([16]))
        .formats([OutputFormat::Png])
        .with_encoder_overrides(EncoderOverrides::default().with_jpeg(JpegOptions::default()));
    assert_eq!(
        unused_override.validate().unwrap_err().kind(),
        ProcessingErrorKind::InvalidOptions
    );

    // Valid multi-format recipe with JPEG + PNG and deterministic canonical hash.
    let r1 = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([16]))
        .formats([OutputFormat::Jpeg, OutputFormat::Png])
        .quality(Quality::High)
        .with_encoder_overrides(
            EncoderOverrides::default().with_jpeg(
                JpegOptions::default()
                    .with_quality(84)
                    .with_scan_mode(JpegScanMode::Progressive),
            ),
        );
    let r2 = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([16]))
        .formats([OutputFormat::Jpeg, OutputFormat::Png])
        .quality(Quality::High)
        .with_encoder_overrides(
            EncoderOverrides::default().with_jpeg(
                JpegOptions::default()
                    .with_quality(84)
                    .with_scan_mode(JpegScanMode::Baseline),
            ),
        );
    assert_ne!(r1.hash(), r2.hash());

    let out = engine
        .run(Source::bytes(&input, ImageFormat::Png), &r1)
        .unwrap();
    assert_eq!(out.targets.len(), 2);
    assert_eq!(out.targets[0].format, OutputFormat::Jpeg);
    assert_eq!(out.targets[1].format, OutputFormat::Png);
    assert!(out.targets[0].bytes.starts_with(&[0xFF, 0xD8]));

    // Direct `Quality::Lossless.resolve_settings` for JPEG must fail closed too.
    let direct_err = Quality::Lossless
        .resolve_settings(OutputFormat::Jpeg, 1, &EncoderOverrides::default())
        .unwrap_err();
    assert_eq!(direct_err.kind(), ProcessingErrorKind::InvalidOptions);

    // Pin calibrated SSIMULACRA 2 JPEG table (docs/benchmarks/quality-calibration-jpeg-2026-12-22.md).
    let expected = [
        (Quality::Low, 1, 43, ChromaSubsampling::Yuv420),
        (Quality::Low, 2, 18, ChromaSubsampling::Yuv420),
        (Quality::Low, 3, 13, ChromaSubsampling::Yuv420),
        (Quality::Medium, 1, 71, ChromaSubsampling::Yuv420),
        (Quality::Medium, 2, 33, ChromaSubsampling::Yuv420),
        (Quality::Medium, 3, 24, ChromaSubsampling::Yuv420),
        (Quality::High, 1, 87, ChromaSubsampling::Yuv444),
        (Quality::High, 2, 52, ChromaSubsampling::Yuv444),
        (Quality::High, 3, 34, ChromaSubsampling::Yuv444),
    ];
    for (quality, density, expected_q, expected_chroma) in expected {
        let OutputSettings::Jpeg(opts) = quality
            .resolve_settings(OutputFormat::Jpeg, density, &EncoderOverrides::default())
            .unwrap()
        else {
            panic!("expected OutputSettings::Jpeg");
        };
        assert_eq!(opts.quality(), expected_q);
        assert_eq!(opts.chroma(), expected_chroma);
    }
}

fn make_srgb_rgb_png(w: u32, h: u32) -> Vec<u8> {
    let mut enc = ferrisma_png::StreamingEncoder::new(ferrisma_png::EncoderConfig {
        width: w,
        height: h,
        color_type: ferrisma_png::ColorType::Truecolor,
        bit_depth: 8,
        compression: ferrisma_png::PngCompression::Fastest,
        filter: ferrisma_png::PngFilter::None,
        color: ferrisma_png::ColorSignal::Srgb,
        max_output_bytes: 16 * 1024 * 1024,
    })
    .unwrap();
    let mut row = vec![0u8; w as usize * 3];
    for y in 0..h {
        for x in 0..w {
            let i = x as usize * 3;
            row[i] = ((x * 255) / w.max(1)) as u8;
            row[i + 1] = ((y * 255) / h.max(1)) as u8;
            row[i + 2] = 128;
        }
        enc.write_row_u8(&row).unwrap();
    }
    enc.finish().unwrap()
}

#[test]
fn recipe_tight_budget_two_jpeg_targets_falls_back_cleanly_instead_of_oom() {
    use ferrisma::recipe::RecipeLimits;

    // 403x302 RGB8 input (3 B/px cached region = 365,118 B):
    // Shared RGBA8 frame = 403 * 302 * 4 = 486,824 B.
    // Quality::High 4:4:4 JPEG sink reservation = 753,984 B.
    // Combined shared peak = 1,240,808 B, so a 1,240,807 B budget must decline
    // shared-frame materialization and fall back to direct streaming cleanly.
    let input = make_srgb_rgb_png(403, 302);
    let base_recipe = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([403]))
        .formats([OutputFormat::Jpeg, OutputFormat::Jpeg])
        .quality(Quality::High);

    let engine = Engine::new(Threads::ONE).unwrap();
    let shared = engine
        .run(Source::bytes(&input, ImageFormat::Png), &base_recipe)
        .unwrap();
    assert_eq!(shared.report.shared_intermediates_materialized, 1);
    assert_eq!(shared.report.peak_managed_bytes, 1_240_808);

    let tight_limit = shared.report.peak_managed_bytes - 1;
    let tight_recipe = base_recipe
        .clone()
        .with_limits(RecipeLimits::default().with_max_managed_bytes(tight_limit));
    let out = engine
        .run(Source::bytes(&input, ImageFormat::Png), &tight_recipe)
        .unwrap();
    assert_eq!(out.targets.len(), 2);
    assert_eq!(out.report.shared_intermediates_materialized, 0);
    assert!(out.report.peak_managed_bytes <= tight_limit);
    assert_eq!(out.targets[0].bytes, shared.targets[0].bytes);
    assert_eq!(out.targets[1].bytes, shared.targets[1].bytes);
}

#[test]
fn recipe_parallel_workers_tight_budget_two_jpeg_targets_do_not_oom() {
    use ferrisma::recipe::RecipeLimits;

    // Exact reproduction of Astra round-2 P2 finding:
    // 403x302 RGB8 input (365,118 B CachedRegion), 2 workers, Quality::Medium
    // (4:2:0 JPEG sink = 399,360 B each):
    // - Concurrent shared encoding needs 486,824 + 2 * 399,360 = 1,285,544 B.
    // - At a 1,260,000 B budget, two concurrent consumers would exhaust the
    //   budget unless concurrency scales down or serializes consumers.
    // - At 886,183 B (1 byte below Shared + 1 sink), sharing must also decline
    //   and fall back to direct streaming without OOM.
    let input = make_srgb_rgb_png(403, 302);
    let base_recipe = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([403]))
        .formats([OutputFormat::Jpeg, OutputFormat::Jpeg])
        .quality(Quality::Medium);

    let engine = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();
    let unconstrained = engine
        .run(Source::bytes(&input, ImageFormat::Png), &base_recipe)
        .unwrap();
    assert_eq!(unconstrained.targets.len(), 2);
    assert_eq!(unconstrained.report.shared_intermediates_materialized, 1);

    let tight_parallel_recipe = base_recipe
        .clone()
        .with_limits(RecipeLimits::default().with_max_managed_bytes(1_260_000));
    let tight_parallel = engine
        .run(
            Source::bytes(&input, ImageFormat::Png),
            &tight_parallel_recipe,
        )
        .unwrap();
    assert_eq!(tight_parallel.targets.len(), 2);
    assert!(tight_parallel.report.peak_managed_bytes <= 1_260_000);
    assert_eq!(
        tight_parallel.targets[0].bytes,
        unconstrained.targets[0].bytes
    );
    assert_eq!(
        tight_parallel.targets[1].bytes,
        unconstrained.targets[1].bytes
    );

    let direct_fallback_limit = 886_183;
    let direct_fallback_recipe = base_recipe
        .clone()
        .with_limits(RecipeLimits::default().with_max_managed_bytes(direct_fallback_limit));
    let direct_fallback = engine
        .run(
            Source::bytes(&input, ImageFormat::Png),
            &direct_fallback_recipe,
        )
        .unwrap();
    assert_eq!(direct_fallback.targets.len(), 2);
    assert_eq!(direct_fallback.report.shared_intermediates_materialized, 0);
    assert!(direct_fallback.report.peak_managed_bytes <= direct_fallback_limit);
    assert_eq!(
        direct_fallback.targets[0].bytes,
        unconstrained.targets[0].bytes
    );
    assert_eq!(
        direct_fallback.targets[1].bytes,
        unconstrained.targets[1].bytes
    );

    // Multi-item batch execution with two workers under the same 1,260,000 B
    // per-item budget must also succeed without concurrent-sink OOM.
    let batch_items = [
        ferrisma::recipe::RecipeBatchItem::new(
            Source::bytes(&input, ImageFormat::Png),
            &tight_parallel_recipe,
        ),
        ferrisma::recipe::RecipeBatchItem::new(
            Source::bytes(&input, ImageFormat::Png),
            &tight_parallel_recipe,
        ),
    ];
    for item_res in engine.run_batch(&batch_items) {
        let out = item_res.unwrap();
        assert_eq!(out.targets.len(), 2);
        assert!(out.report.peak_managed_bytes <= 1_260_000);
        assert_eq!(out.targets[0].bytes, unconstrained.targets[0].bytes);
        assert_eq!(out.targets[1].bytes, unconstrained.targets[1].bytes);
    }
}

#[test]
fn recipe_batch_reduces_per_item_concurrency_before_abandoning_sharing() {
    use ferrisma::pipeline::ResizeFilter;
    use ferrisma::recipe::{RecipeBatchItem, RecipeLimits};

    // Exact reproduction of Astra round-3 P2 finding 1:
    // 1536x1536 RGB8 -> 1024x1024, Area, two High JPEG targets, 16 MB budget,
    // two workers. Sequential sharing fits comfortably (~12 MB), whereas direct
    // encoding needs >17 MB. Batch execution must scale per-item concurrency
    // down to sequential sharing rather than abandoning sharing.
    let input = make_srgb_rgb_png(1536, 1536);
    let recipe = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([1024]))
        .formats([OutputFormat::Jpeg, OutputFormat::Jpeg])
        .quality(Quality::High)
        .with_filter(ResizeFilter::Area)
        .with_limits(RecipeLimits::default().with_max_managed_bytes(16_000_000));

    let engine = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();
    let items = [
        RecipeBatchItem::new(Source::bytes(&input, ImageFormat::Png), &recipe),
        RecipeBatchItem::new(Source::bytes(&input, ImageFormat::Png), &recipe),
    ];
    for res in engine.run_batch(&items) {
        let out = res.unwrap();
        assert_eq!(out.targets.len(), 2);
        assert_eq!(out.report.shared_intermediates_materialized, 1);
        assert!(out.report.peak_managed_bytes <= 16_000_000);
        assert_eq!(out.targets[0].bytes, out.targets[1].bytes);
    }
}

#[test]
fn recipe_multi_group_resize_tap_plan_bounds_parallel_workers() {
    use ferrisma::recipe::{RecipeBatchItem, RecipeLimits};

    // Exact reproduction of Astra round-3 P2 finding 2:
    // 512x512 RGB8 input with High JPEG widths [510, 511] under an 8 MB budget
    // and two workers. Each Lanczos3 tap plan reserves ~4.96 MB, so running
    // both groups concurrently would OOM; both single-recipe and batch
    // execution must serialize cleanly within 8 MB.
    let input = make_srgb_rgb_png(512, 512);
    let recipe = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([510, 511]))
        .formats([OutputFormat::Jpeg])
        .quality(Quality::High)
        .with_limits(RecipeLimits::default().with_max_managed_bytes(8_000_000));

    let engine = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();
    let single = engine
        .run(Source::bytes(&input, ImageFormat::Png), &recipe)
        .unwrap();
    assert_eq!(single.targets.len(), 2);
    assert!(single.report.peak_managed_bytes <= 8_000_000);

    let items = [
        RecipeBatchItem::new(Source::bytes(&input, ImageFormat::Png), &recipe),
        RecipeBatchItem::new(Source::bytes(&input, ImageFormat::Png), &recipe),
    ];
    for res in engine.run_batch(&items) {
        let out = res.unwrap();
        assert_eq!(out.targets.len(), 2);
        assert!(out.report.peak_managed_bytes <= 8_000_000);
        assert_eq!(out.targets[0].bytes, single.targets[0].bytes);
        assert_eq!(out.targets[1].bytes, single.targets[1].bytes);
    }
}

#[cfg(feature = "jpeg-xl-write")]
#[test]
fn recipe_mixed_jpeg_and_jxl_accounts_for_jxl_codec_reservation() {
    use ferrisma::recipe::{RecipeBatchItem, RecipeLimits};

    // Exact reproduction of Astra round-3 P2 finding 3:
    // Mixed JPEG + JPEG XL targets share one geometry group; JXL reserves
    // substantial codec working memory on top of its pixel frame. Under a
    // budget that fits sequentially (1 worker) but not concurrently (2 workers),
    // both `run` and `run_batch` must serialize cleanly without OOM.
    let input = make_srgb_rgb_png(403, 302);
    for formats in [
        [OutputFormat::Jpeg, OutputFormat::JpegXl],
        [OutputFormat::JpegXl, OutputFormat::Jpeg],
    ] {
        let base_recipe = Recipe::new()
            .variant(Crop::full())
            .layout(Layout::widths([403]))
            .formats(formats)
            .quality(Quality::High);

        let engine_1t = Engine::new(Threads::ONE).unwrap();
        let seq = engine_1t
            .run(Source::bytes(&input, ImageFormat::Png), &base_recipe)
            .unwrap();
        // Exact sequential peak fits one consumer at a time, while concurrent
        // JPEG + JXL reservations exceed it by the JPEG sink reservation (753,984 B).
        let tight_limit = seq.report.peak_managed_bytes;
        let tight_recipe = base_recipe
            .clone()
            .with_limits(RecipeLimits::default().with_max_managed_bytes(tight_limit));

        let engine_2t =
            Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();
        let single_2t = engine_2t
            .run(Source::bytes(&input, ImageFormat::Png), &tight_recipe)
            .unwrap();
        assert_eq!(single_2t.targets.len(), 2);
        assert!(single_2t.report.peak_managed_bytes <= tight_limit);
        assert_eq!(single_2t.targets[0].bytes, seq.targets[0].bytes);
        assert_eq!(single_2t.targets[1].bytes, seq.targets[1].bytes);

        let items = [
            RecipeBatchItem::new(Source::bytes(&input, ImageFormat::Png), &tight_recipe),
            RecipeBatchItem::new(Source::bytes(&input, ImageFormat::Png), &tight_recipe),
        ];
        for res in engine_2t.run_batch(&items) {
            let out = res.unwrap();
            assert_eq!(out.targets.len(), 2);
            assert!(out.report.peak_managed_bytes <= tight_limit);
            assert_eq!(out.targets[0].bytes, seq.targets[0].bytes);
            assert_eq!(out.targets[1].bytes, seq.targets[1].bytes);
        }
    }
}

#[test]
fn recipe_parallel_resize_retries_sequentially_before_fallback() {
    use ferrisma::pipeline::ResizeFilter;
    use ferrisma::recipe::RecipeLimits;

    // Exact reproduction of Astra round-4 P2 finding 1:
    // 1024x1024 RGB8 -> 512x512, Area, two High JPEG targets, 8 threads,
    // 6,230,000 B budget. Parallel 8-thread resize scratch exceeds the budget
    // while sequential 1-thread resize into the shared frame fits cleanly.
    let input = make_srgb_rgb_png(1024, 1024);
    let recipe = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([512]))
        .formats([OutputFormat::Jpeg, OutputFormat::Jpeg])
        .quality(Quality::High)
        .with_filter(ResizeFilter::Area)
        .with_limits(RecipeLimits::default().with_max_managed_bytes(6_230_000));

    let engine = Engine::new(Threads::Count(std::num::NonZeroUsize::new(8).unwrap())).unwrap();
    let out = engine
        .run(Source::bytes(&input, ImageFormat::Png), &recipe)
        .unwrap();
    assert_eq!(out.targets.len(), 2);
    assert_eq!(out.report.shared_intermediates_materialized, 1);
    assert!(out.report.peak_managed_bytes <= 6_230_000);
    assert_eq!(out.targets[0].bytes, out.targets[1].bytes);
}

#[cfg(feature = "jpeg-xl-write")]
#[test]
fn recipe_mixed_depth_and_opaque_rgba_jpeg_jxl_share_at_exact_sequential_peak() {
    use ferrisma::recipe::{RecipeBatchItem, RecipeLimits};

    // Exact reproductions of Astra round-4 P2 findings 2 & 3:
    // 1) RGB16 512x512 -> 256x256 mixed-depth (SharedLinearF32) High JPEG + JXL:
    //    `out_row` is dropped before `finish()`, so the finish peak must not add
    //    `linear_row_bytes`.
    // 2) Opaque RGBA 403x302 (`alpha == 255`) High JPEG + JXL:
    //    JXL finish uses the opaque 3-channel codec model rather than the 4-channel
    //    alpha model, matching the actual 33,142,120 B sequential peak.
    let rgb16 = make_16bit_png(512, 512, false);
    let opaque_rgba = make_srgb_png(403, 302, 255);
    let engine_1t = Engine::new(Threads::ONE).unwrap();
    let engine_2t = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();

    for (input, width) in [(&rgb16, 256_u32), (&opaque_rgba, 403_u32)] {
        let base_recipe = Recipe::new()
            .variant(Crop::full())
            .layout(Layout::widths([width]))
            .formats([OutputFormat::Jpeg, OutputFormat::JpegXl])
            .quality(Quality::High);
        let seq = engine_1t
            .run(Source::bytes(input, ImageFormat::Png), &base_recipe)
            .unwrap();
        assert_eq!(seq.report.shared_intermediates_materialized, 1);

        let tight_limit = seq.report.peak_managed_bytes;
        let tight_recipe = base_recipe
            .clone()
            .with_limits(RecipeLimits::default().with_max_managed_bytes(tight_limit));

        let single_2t = engine_2t
            .run(Source::bytes(input, ImageFormat::Png), &tight_recipe)
            .unwrap();
        assert_eq!(single_2t.report.shared_intermediates_materialized, 1);
        assert!(single_2t.report.peak_managed_bytes <= tight_limit);
        assert_eq!(single_2t.targets[0].bytes, seq.targets[0].bytes);
        assert_eq!(single_2t.targets[1].bytes, seq.targets[1].bytes);

        let items = [
            RecipeBatchItem::new(Source::bytes(input, ImageFormat::Png), &tight_recipe),
            RecipeBatchItem::new(Source::bytes(input, ImageFormat::Png), &tight_recipe),
        ];
        for res in engine_2t.run_batch(&items) {
            let out = res.unwrap();
            assert_eq!(out.report.shared_intermediates_materialized, 1);
            assert!(out.report.peak_managed_bytes <= tight_limit);
            assert_eq!(out.targets[0].bytes, seq.targets[0].bytes);
            assert_eq!(out.targets[1].bytes, seq.targets[1].bytes);
        }
    }
}

#[cfg(feature = "webp-write")]
#[test]
fn recipe_rgb_jpeg_and_webp_shares_under_exact_900k_budget() {
    use ferrisma::recipe::{RecipeBatchItem, RecipeLimits};

    // Exact reproduction of Astra round-5 P2 finding 1:
    // 403x302 RGB8 identity recipe with Medium JPEG + WebP and a 900,000 B
    // budget. WebP lossy allocates 3 B/px RGB intake (365,118 B, not 4 B/px),
    // so shared encoding fits at 886,184 B while direct WebP requires 912,946 B.
    let input = make_srgb_rgb_png(403, 302);
    let engine_1t = Engine::new(Threads::ONE).unwrap();
    let engine_2t = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();

    for formats in [
        [OutputFormat::Jpeg, OutputFormat::WebP],
        [OutputFormat::WebP, OutputFormat::Jpeg],
    ] {
        let base_recipe = Recipe::new()
            .variant(Crop::full())
            .layout(Layout::widths([403]))
            .formats(formats)
            .quality(Quality::Medium);
        let unconstrained = engine_1t
            .run(Source::bytes(&input, ImageFormat::Png), &base_recipe)
            .unwrap();
        let tight_recipe = base_recipe
            .clone()
            .with_limits(RecipeLimits::default().with_max_managed_bytes(900_000));

        for engine in [&engine_1t, &engine_2t] {
            let out = engine
                .run(Source::bytes(&input, ImageFormat::Png), &tight_recipe)
                .unwrap();
            assert_eq!(out.report.shared_intermediates_materialized, 1);
            assert!(out.report.peak_managed_bytes <= 900_000);
            assert_eq!(out.targets[0].bytes, unconstrained.targets[0].bytes);
            assert_eq!(out.targets[1].bytes, unconstrained.targets[1].bytes);
        }

        let items = [
            RecipeBatchItem::new(Source::bytes(&input, ImageFormat::Png), &tight_recipe),
            RecipeBatchItem::new(Source::bytes(&input, ImageFormat::Png), &tight_recipe),
        ];
        for res in engine_2t.run_batch(&items) {
            let out = res.unwrap();
            assert_eq!(out.report.shared_intermediates_materialized, 1);
            assert!(out.report.peak_managed_bytes <= 900_000);
            assert_eq!(out.targets[0].bytes, unconstrained.targets[0].bytes);
            assert_eq!(out.targets[1].bytes, unconstrained.targets[1].bytes);
        }
    }
}

#[cfg(feature = "jpeg-xl-write")]
#[test]
fn recipe_emitted_opaque_alpha_after_resize_shares_jpeg_jxl() {
    use ferrisma::pipeline::ResizeFilter;
    use ferrisma::recipe::{RecipeBatchItem, RecipeLimits};

    // Exact reproduction of Astra round-5 P2 finding 2:
    // 512x512 RGBA8 with one alpha-254 pixel and otherwise opaque pixels
    // quantizes to fully opaque 256x256 under Area downscaling, so High
    // JPEG + JXL fits shared encoding at 27,525,120 B instead of assuming
    // the 30,343,168 B translucent JXL model.
    let mut enc = ferrisma_png::StreamingEncoder::new(ferrisma_png::EncoderConfig {
        width: 512,
        height: 512,
        color_type: ferrisma_png::ColorType::TruecolorAlpha,
        bit_depth: 8,
        compression: ferrisma_png::PngCompression::Fastest,
        filter: ferrisma_png::PngFilter::None,
        color: ferrisma_png::ColorSignal::Srgb,
        max_output_bytes: 4 * 1024 * 1024,
    })
    .unwrap();
    let mut row = vec![0u8; 512 * 4];
    for y in 0..512u32 {
        for x in 0..512u32 {
            let i = x as usize * 4;
            row[i] = ((x * 255) / 512) as u8;
            row[i + 1] = ((y * 255) / 512) as u8;
            row[i + 2] = 128;
            row[i + 3] = if x == 0 && y == 0 { 254 } else { 255 };
        }
        enc.write_row_u8(&row).unwrap();
    }
    let input = enc.finish().unwrap();

    let base_recipe = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([256]))
        .formats([OutputFormat::Jpeg, OutputFormat::JpegXl])
        .quality(Quality::High)
        .with_filter(ResizeFilter::Area);

    let engine_1t = Engine::new(Threads::ONE).unwrap();
    let engine_2t = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();
    let seq = engine_1t
        .run(Source::bytes(&input, ImageFormat::Png), &base_recipe)
        .unwrap();
    assert_eq!(seq.report.shared_intermediates_materialized, 1);

    let tight_limit = seq.report.peak_managed_bytes;
    let tight_recipe = base_recipe
        .clone()
        .with_limits(RecipeLimits::default().with_max_managed_bytes(tight_limit));

    for engine in [&engine_1t, &engine_2t] {
        let out = engine
            .run(Source::bytes(&input, ImageFormat::Png), &tight_recipe)
            .unwrap();
        assert_eq!(out.report.shared_intermediates_materialized, 1);
        assert!(out.report.peak_managed_bytes <= tight_limit);
        assert_eq!(out.targets[0].bytes, seq.targets[0].bytes);
        assert_eq!(out.targets[1].bytes, seq.targets[1].bytes);
    }

    let items = [
        RecipeBatchItem::new(Source::bytes(&input, ImageFormat::Png), &tight_recipe),
        RecipeBatchItem::new(Source::bytes(&input, ImageFormat::Png), &tight_recipe),
    ];
    for res in engine_2t.run_batch(&items) {
        let out = res.unwrap();
        assert_eq!(out.report.shared_intermediates_materialized, 1);
        assert!(out.report.peak_managed_bytes <= tight_limit);
        assert_eq!(out.targets[0].bytes, seq.targets[0].bytes);
        assert_eq!(out.targets[1].bytes, seq.targets[1].bytes);
    }
}

#[cfg(feature = "jpeg-xl-write")]
#[test]
fn recipe_mixed_depth_emitted_alpha_per_target_depth_shares_jpeg_jxl() {
    use ferrisma::pipeline::ResizeFilter;
    use ferrisma::recipe::{RecipeBatchItem, RecipeLimits};

    // Exact reproduction of Astra round-6 P2 finding:
    // Mixed-depth group (16-bit PNG + 8-bit JPEG + 8-bit JPEG XL) on a 16-bit
    // 512x512 RGBA input with one alpha-65278 (8-bit 254) pixel resized 256x256
    // Area: minimum alpha quantizes to 255 at 8 bits and 65471 at 16 bits, so
    // 8-bit JXL uses the opaque 27,525,120 B model rather than the 16-bit
    // non-opaque alpha flag.
    let engine_1t = Engine::new(Threads::ONE).unwrap();
    let engine_2t = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();
    let mut enc16 = ferrisma_png::StreamingEncoder::new(ferrisma_png::EncoderConfig {
        width: 512,
        height: 512,
        color_type: ferrisma_png::ColorType::TruecolorAlpha,
        bit_depth: 16,
        compression: ferrisma_png::PngCompression::Fastest,
        filter: ferrisma_png::PngFilter::None,
        color: ferrisma_png::ColorSignal::Srgb,
        max_output_bytes: 8 * 1024 * 1024,
    })
    .unwrap();
    let mut row16 = vec![0u16; 512 * 4];
    for y in 0..512u32 {
        for x in 0..512u32 {
            let i = x as usize * 4;
            row16[i] = ((x * 65_535) / 512) as u16;
            row16[i + 1] = ((y * 65_535) / 512) as u16;
            row16[i + 2] = 32_768;
            row16[i + 3] = if x == 0 && y == 0 { 65_278 } else { 65_535 };
        }
        enc16.write_row_u16(&row16).unwrap();
    }
    let input16 = enc16.finish().unwrap();

    let mixed_base = Recipe::new()
        .variant(Crop::full())
        .layout(Layout::widths([256]))
        .formats([OutputFormat::Png, OutputFormat::Jpeg, OutputFormat::JpegXl])
        .quality(Quality::High)
        .with_filter(ResizeFilter::Area)
        .with_encoder_overrides(
            EncoderOverrides::default().with_jpeg_xl(
                ferrisma::pipeline::JpegXlOptions::default()
                    .with_depth(ferrisma::pipeline::BitDepth::Exact(8)),
            ),
        );
    let mixed_seq = engine_1t
        .run(Source::bytes(&input16, ImageFormat::Png), &mixed_base)
        .unwrap();
    assert_eq!(mixed_seq.report.shared_intermediates_materialized, 1);

    let mixed_limit = mixed_seq.report.peak_managed_bytes;
    let mixed_tight = mixed_base
        .clone()
        .with_limits(RecipeLimits::default().with_max_managed_bytes(mixed_limit));
    for engine in [&engine_1t, &engine_2t] {
        let out = engine
            .run(Source::bytes(&input16, ImageFormat::Png), &mixed_tight)
            .unwrap();
        assert_eq!(out.report.shared_intermediates_materialized, 1);
        assert!(out.report.peak_managed_bytes <= mixed_limit);
        for (a, b) in out.targets.iter().zip(mixed_seq.targets.iter()) {
            assert_eq!(a.bytes, b.bytes);
        }
    }
    let mixed_items = [
        RecipeBatchItem::new(Source::bytes(&input16, ImageFormat::Png), &mixed_tight),
        RecipeBatchItem::new(Source::bytes(&input16, ImageFormat::Png), &mixed_tight),
    ];
    for res in engine_2t.run_batch(&mixed_items) {
        let out = res.unwrap();
        assert_eq!(out.report.shared_intermediates_materialized, 1);
        assert!(out.report.peak_managed_bytes <= mixed_limit);
        for (a, b) in out.targets.iter().zip(mixed_seq.targets.iter()) {
            assert_eq!(a.bytes, b.bytes);
        }
    }
}

#[test]
fn cli_transcodes_jpeg_end_to_end() {
    let dir = std::env::temp_dir().join(format!("ferrisma-jpeg-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let in_path = dir.join("in.png");
    let out_path = dir.join("out.jpg");
    std::fs::write(&in_path, make_srgb_png(24, 16, 255)).unwrap();

    let args = vec![
        "ferrisma".to_owned(),
        in_path.to_str().unwrap().to_owned(),
        out_path.to_str().unwrap().to_owned(),
        "12".to_owned(),
        "8".to_owned(),
        "--jpeg-quality=80".to_owned(),
        "--jpeg-chroma=444".to_owned(),
        "--jpeg-progressive".to_owned(),
    ];
    let code = ferrisma::cli::main(&args, None);
    assert_eq!(code, std::process::ExitCode::SUCCESS);
    let bytes = std::fs::read(&out_path).unwrap();
    let info = inspect(&bytes, ImageFormat::Jpeg, &InspectionLimits::default()).unwrap();
    assert_eq!((info.width, info.height), (12, 8));
    let _ = std::fs::remove_dir_all(&dir);
}
