//! End-to-end integration tests for PNG input (`png-read`) and PNG output
//! (`png-write`) through the public Ferrisma API (ADR-0050).
#![cfg(all(feature = "png-read", feature = "png-write"))]

use ferrisma::pipeline::{
    BitDepth, ColorSignal, Crop, Discarded, Engine, HdrContentLightLevel, HdrPolicy, HdrPrimaries,
    HdrToneMapOptions, HdrTransfer, ImageFormat, InputProfilePolicy, InspectionLimits,
    OutputFormat, OutputGeometry, OutputSettings, PngCompression, PngFilter, PngOptions,
    ProcessingErrorKind, RefusalReason, SourceAccess, Threads, TransformOptions, inspect,
    transcode, transcode_with,
};
use ferrisma::recipe::{
    Crop as RecipeCrop, EncoderOverrides, Focus, Quality, Recipe, ResolvedFocus, Source,
};

mod support;
use support::backends::Capture;

/// Minimal CRC-32 helper for constructing test PNG chunks without depending on
/// `ferrisma-png` directly from integration tests.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn png_chunk(kind: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + payload.len());
    out.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(payload);
    let crc = crc32(&out[4..]);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

fn inject_chunk(png: &[u8], chunk: &[u8], after_idat: bool) -> Vec<u8> {
    let target = if after_idat { b"IEND" } else { b"IDAT" };
    let mut pos = 8;
    while pos + 8 <= png.len() {
        let len = u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        if &png[pos + 4..pos + 8] == target {
            let mut out = Vec::with_capacity(png.len() + chunk.len());
            out.extend_from_slice(&png[..pos]);
            out.extend_from_slice(chunk);
            out.extend_from_slice(&png[pos..]);
            return out;
        }
        pos += 12 + len;
    }
    panic!("target chunk not found in PNG");
}

fn remove_chunk(png: &[u8], kind: [u8; 4]) -> Vec<u8> {
    let mut out = png[..8].to_vec();
    let mut pos = 8;
    while pos + 8 <= png.len() {
        let len = u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        if &png[pos + 4..pos + 8] != kind.as_slice() {
            out.extend_from_slice(&png[pos..pos + 12 + len]);
        }
        pos += 12 + len;
    }
    out
}

fn tiff_orientation(value: u16) -> Vec<u8> {
    let mut tiff = b"II".to_vec();
    tiff.extend_from_slice(&42_u16.to_le_bytes());
    tiff.extend_from_slice(&8_u32.to_le_bytes());
    tiff.extend_from_slice(&1_u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112_u16.to_le_bytes());
    tiff.extend_from_slice(&3_u16.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&value.to_le_bytes());
    tiff.extend_from_slice(&0_u16.to_le_bytes());
    tiff
}

/// Build an uncompressed zlib stored block (RFC 1950 + 1951) for deterministic test PNGs.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01]; // CMF=8, CINFO=7, FCHECK
    let mut offset = 0;
    while offset < data.len() || (data.is_empty() && offset == 0) {
        let end = (offset + 65_535).min(data.len());
        let is_last = end == data.len();
        out.push(u8::from(is_last));
        let len = u16::try_from(end - offset).unwrap();
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(&data[offset..end]);
        offset = end;
        if data.is_empty() {
            break;
        }
    }
    let mut s1 = 1_u32;
    let mut s2 = 0_u32;
    for &b in data {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    let adler = (s2 << 16) | s1;
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn make_raw_png(
    w: u32,
    h: u32,
    depth: u8,
    color_type: u8,
    interlace: u8,
    extra_chunks: &[([u8; 4], &[u8])],
    scanlines: &[u8],
) -> Vec<u8> {
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut ihdr = [0_u8; 13];
    ihdr[0..4].copy_from_slice(&w.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h.to_be_bytes());
    ihdr[8] = depth;
    ihdr[9] = color_type;
    ihdr[12] = interlace;
    out.extend_from_slice(&png_chunk(*b"IHDR", &ihdr));
    for &(kind, payload) in extra_chunks {
        out.extend_from_slice(&png_chunk(kind, payload));
    }
    let z = zlib_stored(scanlines);
    out.extend_from_slice(&png_chunk(*b"IDAT", &z));
    out.extend_from_slice(&png_chunk(*b"IEND", &[]));
    out
}

fn make_srgb_rgba_png(width: u32, height: u32) -> (Vec<u8>, Vec<u8>) {
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    let mut scanlines = Vec::with_capacity((height * (1 + width * 4)) as usize);
    for y in 0..height {
        scanlines.push(0); // filter None
        for x in 0..width {
            let red = u8::try_from((x * 17 + y * 9) % 256).unwrap();
            let green = u8::try_from((x * 31 + y * 5) % 256).unwrap();
            let blue = u8::try_from((x * 7 + y * 23) % 256).unwrap();
            let alpha = if (x + y) % 4 == 0 { 120 } else { 255 };
            pixels.extend_from_slice(&[red, green, blue, alpha]);
            scanlines.extend_from_slice(&[red, green, blue, alpha]);
        }
    }
    let png = make_raw_png(width, height, 8, 6, 0, &[(*b"sRGB", &[1])], &scanlines);
    (png, pixels)
}

#[test]
fn srgb_png_round_trips_losslessly_and_inspect_reports_metadata() {
    let (png, expected_rgba) = make_srgb_rgba_png(19, 13);

    let meta = inspect(&png, ImageFormat::Png, &InspectionLimits::default()).unwrap();
    assert_eq!((meta.stored_width, meta.stored_height), (19, 13));
    assert_eq!((meta.width, meta.height), (19, 13));
    assert!(meta.has_alpha);
    assert!(meta.rendered_icc.is_none());
    let cicp = meta.rendered_cicp.expect("sRGB PNG emits typed CICP");
    assert_eq!(cicp.color_primaries, 1);
    assert_eq!(cicp.transfer_characteristics, 13);
    assert_eq!(cicp.matrix_coefficients, 0);
    assert!(cicp.full_range);

    for compression in [
        PngCompression::Fastest,
        PngCompression::Fast,
        PngCompression::Balanced,
        PngCompression::Best,
        PngCompression::Level(0),
        PngCompression::Level(4),
    ] {
        for filter in [
            PngFilter::Adaptive,
            PngFilter::None,
            PngFilter::Sub,
            PngFilter::Up,
            PngFilter::Average,
            PngFilter::Paeth,
        ] {
            let opts = TransformOptions::new(OutputGeometry::Exact {
                width: 19,
                height: 13,
            })
            .with_output(OutputSettings::Png(
                PngOptions::default()
                    .with_compression(compression)
                    .with_filter(filter),
            ))
            .with_transform_threads(Threads::ONE);
            let out = transcode(&png, ImageFormat::Png, &opts).unwrap();
            assert_eq!(out.format, OutputFormat::Png);
            assert_eq!(out.report.decoder_backend, "ferrisma-png");
            assert_eq!(out.report.encoder_backend, "ferrisma-png");
            assert_eq!(out.report.color_signal, ColorSignal::Cicp);
            assert_eq!(out.report.input_depth, 8);
            assert_eq!(out.report.output_depth, 8);
            assert_eq!(out.report.input_access, SourceAccess::CodecRegionRequest);
            assert_eq!(out.report.decoder_full_frame_buffers, 0);
            assert_eq!(out.report.encoder_output_frame_bytes, 0);
            assert!(out.report.discarded.is_empty());

            // Read back through Capture to verify exact bit-for-bit pixels.
            let capture = Capture::new();
            let readback_opts = TransformOptions::new(OutputGeometry::Exact {
                width: 19,
                height: 13,
            })
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_transform_threads(Threads::ONE);
            transcode_with(&out.bytes, ImageFormat::Png, &readback_opts, &capture).unwrap();
            assert_eq!(
                capture.into_rows(),
                expected_rgba,
                "{compression:?} {filter:?}"
            );
        }
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn color_precedence_and_refusals_follow_adr_0015_and_adr_0050() {
    let (srgb_png, _) = make_srgb_rgba_png(4, 4);
    let untagged = remove_chunk(&srgb_png, *b"sRGB");

    let opts_with = |policy| {
        TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_profile_policy(policy)
    };

    // 1. Untagged PNG refused under Strict (ColorSignalMissing), accepted under AssumeSrgbIfMissing.
    let err = transcode(
        &untagged,
        ImageFormat::Png,
        &opts_with(InputProfilePolicy::Strict),
    )
    .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::ColorSignalMissing)
    );

    let assumed = transcode(
        &untagged,
        ImageFormat::Png,
        &opts_with(InputProfilePolicy::AssumeSrgbIfMissing),
    )
    .unwrap();
    assert_eq!(assumed.report.color_signal, ColorSignal::AssumedSrgb);

    // 2. gAMA-only PNG (power 2.2) is NEVER silently assumed sRGB!
    let gama_only = inject_chunk(
        &untagged,
        &png_chunk(*b"gAMA", &45455_u32.to_be_bytes()),
        false,
    );
    for policy in [
        InputProfilePolicy::Strict,
        InputProfilePolicy::AssumeSrgbIfMissing,
    ] {
        let err = transcode(&gama_only, ImageFormat::Png, &opts_with(policy)).unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
        assert_eq!(
            err.refusal_reason(),
            Some(RefusalReason::UnsupportedColorEncoding),
            "gAMA-only must fail closed under {policy:?}"
        );
    }
    #[cfg(feature = "icc")]
    {
        let err = transcode(
            &gama_only,
            ImageFormat::Png,
            &opts_with(InputProfilePolicy::UseRenderedIcc),
        )
        .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
        assert_eq!(
            err.refusal_reason(),
            Some(RefusalReason::RenderedIccMissing)
        );
    }

    // 3. sRGB chunk takes precedence over legacy gAMA chunk and passes Strict.
    let srgb_and_gama = inject_chunk(
        &srgb_png,
        &png_chunk(*b"gAMA", &45455_u32.to_be_bytes()),
        false,
    );
    let ok = transcode(
        &srgb_and_gama,
        ImageFormat::Png,
        &opts_with(InputProfilePolicy::Strict),
    )
    .unwrap();
    assert_eq!(ok.report.color_signal, ColorSignal::Cicp);

    // 4. Display P3 cICP passes under Strict and overrides an embedded iCCP chunk (recording Discarded::IccProfile).
    let fake_iccp_z = zlib_stored(&[0_u8; 256]);
    let mut iccp_payload = b"fallback\0\0".to_vec();
    iccp_payload.extend_from_slice(&fake_iccp_z);
    let cicp_over_iccp = inject_chunk(
        &inject_chunk(&untagged, &png_chunk(*b"cICP", &[12, 13, 0, 1]), false),
        &png_chunk(*b"iCCP", &iccp_payload),
        false,
    );
    let p3_out = transcode(
        &cicp_over_iccp,
        ImageFormat::Png,
        &opts_with(InputProfilePolicy::Strict),
    )
    .unwrap();
    assert_eq!(p3_out.report.color_signal, ColorSignal::Cicp);
    assert!(p3_out.report.discarded.contains(Discarded::IccProfile));

    // 5. Real embedded sRGB ICC profile requires UseRenderedIcc.
    #[cfg(feature = "icc")]
    {
        let srgb_icc = include_bytes!("../assets/icc/sRGB2014.icc");
        let mut iccp = b"sRGB\0\0".to_vec();
        iccp.extend_from_slice(&zlib_stored(srgb_icc));
        let with_icc = inject_chunk(&untagged, &png_chunk(*b"iCCP", &iccp), false);

        let err = transcode(
            &with_icc,
            ImageFormat::Png,
            &opts_with(InputProfilePolicy::Strict),
        )
        .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
        assert_eq!(
            err.refusal_reason(),
            Some(RefusalReason::RenderedIccRequiresOptIn)
        );

        let converted = transcode(
            &with_icc,
            ImageFormat::Png,
            &opts_with(InputProfilePolicy::UseRenderedIcc),
        )
        .unwrap();
        assert_eq!(converted.report.color_signal, ColorSignal::RenderedIcc);
        assert!(converted.report.discarded.contains(Discarded::IccProfile));
    }
}

#[test]
fn apng_unknown_critical_and_discarded_metadata_follow_adr_0042() {
    let (base, _) = make_srgb_rgba_png(8, 6);
    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 6,
        height: 8,
    })
    .with_output(OutputSettings::Png(PngOptions::default()));

    // 1. APNG (acTL even with num_frames=1) refused with Animation.
    let apng = inject_chunk(
        &base,
        &png_chunk(*b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]),
        false,
    );
    let err = transcode(&apng, ImageFormat::Png, &opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(err.refusal_reason(), Some(RefusalReason::Animation));

    // 2. Unknown critical chunk refused with UnsupportedEssentialProperty.
    let crit = inject_chunk(&base, &png_chunk(*b"FOOo", b"data"), false);
    let err = transcode(&crit, ImageFormat::Png, &opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::UnsupportedEssentialProperty)
    );

    // 3. Post-IDAT eXIf (orientation 6: 8x6 -> 6x8!), iTXt XMP, tEXt, and unknown ancillary chunk.
    let exif = png_chunk(*b"eXIf", &tiff_orientation(6));
    let mut xmp_itxt = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
    xmp_itxt.extend_from_slice(b"<x:xmpmeta/>");
    let xmp = png_chunk(*b"iTXt", &xmp_itxt);
    let text = png_chunk(*b"tEXt", b"Software\0Ferrisma");
    let unk = png_chunk(*b"xyZw", b"custom");
    let full = inject_chunk(
        &inject_chunk(
            &inject_chunk(&inject_chunk(&base, &exif, true), &xmp, true),
            &text,
            true,
        ),
        &unk,
        true,
    );

    // `inspect` sees post-IDAT EXIF orientation!
    let meta = inspect(&full, ImageFormat::Png, &InspectionLimits::default()).unwrap();
    assert_eq!((meta.stored_width, meta.stored_height), (8, 6));
    assert_eq!((meta.width, meta.height), (6, 8));

    let out = transcode(&full, ImageFormat::Png, &opts).unwrap();
    assert_eq!((out.width, out.height), (6, 8));
    assert!(out.report.discarded.contains(Discarded::Exif));
    assert!(out.report.discarded.contains(Discarded::Xmp));
    assert!(out.report.discarded.contains(Discarded::OtherMetadata));
    assert!(
        out.report
            .discarded
            .contains(Discarded::UnknownContainerData)
    );
}

#[test]
fn sixteen_bit_and_hdr_png_preserve_precision_cicp_clli_and_mdcv() {
    // 16-bit BT.2020 PQ RGB PNG with cICP + cLLI + mDCV.
    let width = 8_u32;
    let height = 6_u32;
    let mut scanlines = Vec::new();
    for y in 0..height {
        scanlines.push(0);
        for x in 0..width {
            let red = u16::try_from(10_000 + x * 2000).unwrap();
            let green = u16::try_from(15_000 + y * 2000).unwrap();
            let blue = u16::try_from(20_000 + (x + y) * 1000).unwrap();
            scanlines.extend_from_slice(&red.to_be_bytes());
            scanlines.extend_from_slice(&green.to_be_bytes());
            scanlines.extend_from_slice(&blue.to_be_bytes());
        }
    }
    let mut clli = [0_u8; 8];
    clli[0..4].copy_from_slice(&(1000_u32 * 10_000).to_be_bytes());
    clli[4..8].copy_from_slice(&(400_u32 * 10_000).to_be_bytes());
    let mdcv = [42_u8; 24];
    let hdr_png = make_raw_png(
        width,
        height,
        16,
        2,
        0,
        &[
            (*b"cICP", &[9, 16, 0, 1]),
            (*b"cLLI", &clli),
            (*b"mDCV", &mdcv),
        ],
        &scanlines,
    );

    // 1. Default HdrPolicy::Refuse rejects HDR PNG with HdrTransfer.
    let refuse_opts = TransformOptions::new(OutputGeometry::Exact { width, height })
        .with_output(OutputSettings::Png(PngOptions::default()));
    let err = transcode(&hdr_png, ImageFormat::Png, &refuse_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(err.refusal_reason(), Some(RefusalReason::HdrTransfer));

    // 2. HdrPolicy::Preserve writes 16-bit HDR PNG preserving cICP, cLLI, and mDCV with ZERO discards!
    let preserve_opts = TransformOptions::new(OutputGeometry::Exact { width, height })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_hdr_policy(HdrPolicy::Preserve);
    let preserved = transcode(&hdr_png, ImageFormat::Png, &preserve_opts).unwrap();
    assert_eq!(preserved.report.input_depth, 16);
    assert_eq!(preserved.report.output_depth, 16);
    assert!(preserved.report.discarded.is_empty());
    let hdr_report = preserved.report.hdr_output.expect("HDR output report");
    assert_eq!(hdr_report.primaries, HdrPrimaries::Bt2020);
    assert_eq!(hdr_report.transfer, HdrTransfer::Pq);
    assert_eq!(
        hdr_report.clli,
        Some(HdrContentLightLevel {
            max_cll: 1000,
            max_fall: 400
        })
    );

    // Inspect preserved HDR PNG output.
    let out_meta = inspect(
        &preserved.bytes,
        ImageFormat::Png,
        &InspectionLimits::default(),
    )
    .unwrap();
    let out_cicp = out_meta.rendered_cicp.unwrap();
    assert_eq!(
        (
            out_cicp.color_primaries,
            out_cicp.transfer_characteristics,
            out_cicp.matrix_coefficients,
            out_cicp.full_range
        ),
        (9, 16, 0, true)
    );

    // 3. Explicit 8-bit PNG under HdrPolicy::Preserve is refused with HdrTransfer.
    let bad_hdr_depth = preserve_opts.clone().with_output(OutputSettings::Png(
        PngOptions::default().with_depth(BitDepth::Exact(8)),
    ));
    let err = transcode(&hdr_png, ImageFormat::Png, &bad_hdr_depth).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(err.refusal_reason(), Some(RefusalReason::HdrTransfer));

    // 4. HdrPolicy::ToneMapToSdr produces SDR PNG and reports HdrDynamicRange + HdrMetadata.
    let tonemap_opts = TransformOptions::new(OutputGeometry::Exact { width, height })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(8)),
        ))
        .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()));
    let sdr = transcode(&hdr_png, ImageFormat::Png, &tonemap_opts).unwrap();
    assert_eq!(sdr.report.output_depth, 8);
    assert!(sdr.report.discarded.contains(Discarded::HdrDynamicRange));
    assert!(sdr.report.discarded.contains(Discarded::HdrMetadata));
    assert!(sdr.report.discarded.contains(Discarded::PrecisionReduced));
}

#[test]
fn recipe_supports_png_input_output_overrides_and_xmp_focus() {
    let (base, _) = make_srgb_rgba_png(40, 20);
    // Attach an uncompressed XMP iTXt packet with an IPTC region on the right edge.
    let xmp_xml = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
      <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
               xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/">
        <rdf:Description>
          <Iptc4xmpExt:ImageRegion>
            <rdf:Bag>
              <rdf:li rdf:parseType="Resource">
                <Iptc4xmpExt:RegionBoundary rdf:parseType="Resource">
                  <Iptc4xmpExt:rbShape>rectangle</Iptc4xmpExt:rbShape>
                  <Iptc4xmpExt:rbUnit>relative</Iptc4xmpExt:rbUnit>
                  <Iptc4xmpExt:rbX>0.75</Iptc4xmpExt:rbX>
                  <Iptc4xmpExt:rbY>0.0</Iptc4xmpExt:rbY>
                  <Iptc4xmpExt:rbW>0.25</Iptc4xmpExt:rbW>
                  <Iptc4xmpExt:rbH>1.0</Iptc4xmpExt:rbH>
                </Iptc4xmpExt:RegionBoundary>
              </rdf:li>
            </rdf:Bag>
          </Iptc4xmpExt:ImageRegion>
        </rdf:Description>
      </rdf:RDF>
    </x:xmpmeta>"#;
    let mut itxt = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
    itxt.extend_from_slice(xmp_xml.as_bytes());
    let with_xmp = inject_chunk(&base, &png_chunk(*b"iTXt", &itxt), true);

    let recipe = Recipe::new()
        .variant(RecipeCrop::aspect(1, 1).focus(Focus::Metadata))
        .widths([16])
        .formats([OutputFormat::Png])
        .quality(Quality::Lossless)
        .with_encoder_overrides(
            EncoderOverrides::default()
                .with_png(PngOptions::default().with_compression(PngCompression::Fastest)),
        );

    let engine = Engine::new(Threads::ONE).unwrap();
    let out = engine
        .run(Source::bytes(&with_xmp, ImageFormat::Png), &recipe)
        .unwrap();
    assert_eq!(out.targets.len(), 1);
    assert_eq!(out.targets[0].format, OutputFormat::Png);
    assert_eq!(out.targets[0].focus_used, ResolvedFocus::MetadataIptc);
    assert_eq!(out.targets[0].crop, Crop::new(20, 0, 20, 20));
    assert!(out.targets[0].report.discarded.contains(Discarded::Xmp));
}

#[test]
fn invalid_png_options_are_refused_before_decoding() {
    let (png, _) = make_srgb_rgba_png(4, 4);

    // Invalid compression level 10.
    let bad_level = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 4,
    })
    .with_output(OutputSettings::Png(
        PngOptions::default().with_compression(PngCompression::Level(10)),
    ));
    assert_eq!(
        transcode(&png, ImageFormat::Png, &bad_level)
            .unwrap_err()
            .kind(),
        ProcessingErrorKind::InvalidOptions
    );

    // Invalid bit depth 10 (PNG only admits 8 and 16).
    let bad_depth = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 4,
    })
    .with_output(OutputSettings::Png(
        PngOptions::default().with_depth(BitDepth::Exact(10)),
    ));
    assert_eq!(
        transcode(&png, ImageFormat::Png, &bad_depth)
            .unwrap_err()
            .kind(),
        ProcessingErrorKind::InvalidOptions
    );
}

#[test]
fn sub_byte_grayscale_palette_trns_and_gray_alpha_decode_accurately() {
    // 1. 2-bit grayscale (4x2) with tRNS (level 1 is transparent) and sRGB chunk.
    // Row 0 pixels: [0, 1, 2, 3] -> byte 0b00_01_10_11 = 0x1B
    // Row 1 pixels: [3, 2, 1, 0] -> byte 0b11_10_01_00 = 0xE4
    let g2_scanlines = [0_u8, 0x1B, 0_u8, 0xE4];
    let g2_png = make_raw_png(
        4,
        2,
        2,
        0,
        0,
        &[(*b"sRGB", &[1]), (*b"tRNS", &[0, 1])],
        &g2_scanlines,
    );
    let g2_meta = inspect(&g2_png, ImageFormat::Png, &InspectionLimits::default()).unwrap();
    assert!(g2_meta.has_alpha, "grayscale + tRNS has alpha");
    let capture = Capture::new();
    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 2,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_transform_threads(Threads::ONE);
    let out = transcode_with(&g2_png, ImageFormat::Png, &opts, &capture).unwrap();
    // Pixel value 1 becomes transparent (alpha 0) with nonzero gray (85) -> HiddenColor!
    assert!(out.report.discarded.contains(Discarded::HiddenColor));
    let rows = capture.into_rows();
    // 2-bit scaling: 0->0, 1->85 (transparent -> canonical black), 2->170, 3->255.
    assert_eq!(
        rows,
        vec![
            0, 0, 0, 255, 0, 0, 0, 0, 170, 170, 170, 255, 255, 255, 255, 255, // row 0
            255, 255, 255, 255, 170, 170, 170, 255, 0, 0, 0, 0, 0, 0, 0, 255, // row 1
        ]
    );

    // 2. 4-bit indexed PLTE + tRNS (4x1): palette [red, green, blue, white], tRNS [255, 128].
    let plte = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
    let trns = [255_u8, 128];
    let idx_scanlines = [0_u8, 0x01, 0x23];
    let idx_png = make_raw_png(
        4,
        1,
        4,
        3,
        0,
        &[(*b"sRGB", &[1]), (*b"PLTE", &plte), (*b"tRNS", &trns)],
        &idx_scanlines,
    );
    let idx_meta = inspect(&idx_png, ImageFormat::Png, &InspectionLimits::default()).unwrap();
    assert!(idx_meta.has_alpha);
    let capture = Capture::new();
    let idx_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 1,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_transform_threads(Threads::ONE);
    transcode_with(&idx_png, ImageFormat::Png, &idx_opts, &capture).unwrap();
    assert_eq!(
        capture.into_rows(),
        vec![
            255, 0, 0, 255, // index 0
            0, 255, 0, 128, // index 1
            0, 0, 255, 255, // index 2 (default 255)
            255, 255, 255, 255, // index 3
        ]
    );

    // 3. 8-bit Grayscale+Alpha (2x1) exercises `ChannelLayout::GrayAlpha` in `inspect()` and decode.
    let gray_alpha_scanlines = [0_u8, 100, 200, 50, 255];
    let gray_alpha_png = make_raw_png(2, 1, 8, 4, 0, &[(*b"sRGB", &[1])], &gray_alpha_scanlines);
    let gray_alpha_meta = inspect(
        &gray_alpha_png,
        ImageFormat::Png,
        &InspectionLimits::default(),
    )
    .unwrap();
    assert!(
        gray_alpha_meta.has_alpha,
        "GrayAlpha must report has_alpha=true"
    );
    let capture = Capture::new();
    let gray_alpha_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 2,
        height: 1,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_transform_threads(Threads::ONE);
    transcode_with(
        &gray_alpha_png,
        ImageFormat::Png,
        &gray_alpha_opts,
        &capture,
    )
    .unwrap();
    assert_eq!(
        capture.into_rows(),
        vec![100, 100, 100, 200, 50, 50, 50, 255]
    );
}

#[test]
fn adam7_interlaced_png_reports_full_frame_fallback_and_respects_budget() {
    // 2x2 RGB Adam7 image:
    // Pass 1 (x=0,y=0): pixel (0,0) = (10,20,30)
    // Pass 2 (x=4,y=0): empty
    // Pass 3 (x=0,y=4): empty
    // Pass 4 (x=2,y=0): empty
    // Pass 5 (x=0,y=2): empty
    // Pass 6 (x=1,y=0): pixel (1,0) = (40,50,60)
    // Pass 7 (x=0..2,y=1): pixels (0,1)=(70,80,90), (1,1)=(100,110,120)
    let scanlines = [
        0, 10, 20, 30, // pass 1
        0, 40, 50, 60, // pass 6
        0, 70, 80, 90, 100, 110, 120, // pass 7
    ];
    let adam7 = make_raw_png(2, 2, 8, 2, 1, &[(*b"sRGB", &[1])], &scanlines);

    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 2,
        height: 2,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_transform_threads(Threads::ONE);

    let capture = Capture::new();
    let out = transcode_with(&adam7, ImageFormat::Png, &opts, &capture).unwrap();
    assert_eq!(out.report.input_access, SourceAccess::FullFrameFallback);
    assert_eq!(out.report.decoder_full_frame_buffers, 1);
    assert_eq!(
        capture.into_rows(),
        vec![
            10, 20, 30, 255, 40, 50, 60, 255, // row 0
            70, 80, 90, 255, 100, 110, 120, 255, // row 1
        ]
    );

    // Budget smaller than the Adam7 reconstruction buffer refuses with ResourceExhausted.
    let tight = opts.with_max_managed_bytes(4);
    let err = transcode_with(&adam7, ImageFormat::Png, &tight, &Capture::new()).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);
    assert_eq!(err.refusal_reason(), None);
}

#[test]
fn png_limits_corruption_hidden_color_and_iccp_cap_match_contract() {
    let (base, _) = make_srgb_rgba_png(16, 12);

    // 1. max_input_pixels checked from IHDR before decode.
    let over_pixels = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 6,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_max_input_pixels(16 * 12 - 1);
    let err = transcode(&base, ImageFormat::Png, &over_pixels).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::InputLimitExceeded);
    assert_eq!(err.refusal_reason(), None);

    // 2. max_output_bytes enforces exact byte ceiling incrementally.
    let exact_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 12,
    })
    .with_output(OutputSettings::Png(PngOptions::default()));
    let full = transcode(&base, ImageFormat::Png, &exact_opts).unwrap();
    let at_limit = exact_opts.clone().with_max_output_bytes(full.bytes.len());
    assert_eq!(
        transcode(&base, ImageFormat::Png, &at_limit)
            .unwrap()
            .bytes
            .len(),
        full.bytes.len()
    );
    let under_limit = exact_opts
        .clone()
        .with_max_output_bytes(full.bytes.len() - 1);
    let err = transcode(&base, ImageFormat::Png, &under_limit).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::OutputLimitExceeded);
    assert_eq!(err.refusal_reason(), None);

    // 3. encoder_threads > 1 is capped to 1 and reported.
    let threaded = exact_opts
        .clone()
        .with_encoder_threads(Threads::Count(std::num::NonZeroUsize::new(4).unwrap()));
    let out = transcode(&base, ImageFormat::Png, &threaded).unwrap();
    assert_eq!(out.report.encoder_threads, 1);

    // 4. Truncated PNG and bad CRC both fail closed with MalformedInput.
    let err = transcode(&base[..base.len() - 2], ImageFormat::Png, &exact_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::MalformedInput);
    let mut bad_crc = base.clone();
    let last = bad_crc.len() - 1;
    bad_crc[last] ^= 0x01;
    let err = transcode(&bad_crc, ImageFormat::Png, &exact_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::MalformedInput);

    // 5. HiddenColor reported when RGBA pixel has alpha=0 and nonzero RGB; absent when RGB=0.
    let hidden_png = make_raw_png(
        2,
        1,
        8,
        6,
        0,
        &[(*b"sRGB", &[1])],
        &[0, 123, 45, 67, 0, 10, 20, 30, 255],
    );
    let hidden_out = transcode(
        &hidden_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 1,
        })
        .with_output(OutputSettings::Png(PngOptions::default())),
    )
    .unwrap();
    assert!(hidden_out.report.discarded.contains(Discarded::HiddenColor));
    // Re-encoding Ferrisma's canonicalized output no longer has hidden color!
    let clean_out = transcode(
        &hidden_out.bytes,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 1,
        })
        .with_output(OutputSettings::Png(PngOptions::default())),
    )
    .unwrap();
    assert!(!clean_out.report.discarded.contains(Discarded::HiddenColor));

    // 6. Oversized iCCP (> 16 MiB decompressed) fails closed with UnsupportedColor, no reason.
    // Compress 16 MiB + 1024 zero bytes with zlib (tiny compressed size, trips the 16 MiB cap).
    let oversized_profile = vec![0_u8; 16 * 1024 * 1024 + 1024];
    let mut compressed_iccp = b"huge\0\0".to_vec();
    {
        // Build a compact zlib stream using flate2-compatible stored/deflate? Even simpler:
        // Use a valid PNG encoder to write 16 MiB + 1024 bytes is huge, or just raw chunk > 16 MiB?
        // Wait: `parse_metadata` checks `inflate_bounded(..., max_icc_bytes)` during inflate!
        // Since we don't depend on flate2 in root `ferrisma` dev-deps, let's check if stored zlib
        // works (16 MiB stored is only ~16 MB in memory and takes ~5 ms!).
        compressed_iccp.extend_from_slice(&zlib_stored(&oversized_profile));
    }
    let untagged = remove_chunk(&base, *b"sRGB");
    let huge_iccp_png = inject_chunk(&untagged, &png_chunk(*b"iCCP", &compressed_iccp), false);
    let err = transcode(
        &huge_iccp_png,
        ImageFormat::Png,
        &exact_opts.clone().with_max_input_bytes(32 * 1024 * 1024),
    )
    .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(err.refusal_reason(), None);
}

#[cfg(feature = "avif-read")]
#[test]
fn ten_bit_avif_promotes_to_sixteen_bit_png_under_follow_input() {
    let ten_bit = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/fox.profile0.10bpc.yuv420.avif"
    ))
    .unwrap();
    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 12,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_transform_threads(Threads::ONE);

    let out = transcode(&ten_bit, ImageFormat::Avif, &opts).unwrap();
    assert_eq!(out.report.input_depth, 10);
    assert_eq!(out.report.output_depth, 16);
    assert!(
        !out.report.discarded.contains(Discarded::PrecisionReduced),
        "10-bit input promotes losslessly to 16-bit PNG"
    );

    // Explicit 8-bit PNG reports PrecisionReduced.
    let eight = transcode(
        &ten_bit,
        ImageFormat::Avif,
        &opts.with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(8)),
        )),
    )
    .unwrap();
    assert_eq!(eight.report.output_depth, 8);
    assert!(eight.report.discarded.contains(Discarded::PrecisionReduced));
}

#[cfg(feature = "cli")]
#[test]
fn cli_transcodes_png_end_to_end() {
    let (png, _) = make_srgb_rgba_png(12, 8);
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let in_path = dir.join(format!("cli-in-{}.png", std::process::id()));
    let out_path = dir.join(format!("cli-out-{}.png", std::process::id()));
    std::fs::write(&in_path, &png).unwrap();

    let result = std::process::Command::new(env!("CARGO_BIN_EXE_ferrisma"))
        .arg(&in_path)
        .arg(&out_path)
        .args([
            "6",
            "4",
            "--png-compression=fast",
            "--png-filter=paeth",
            "--png-depth=8",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains("encoder=ferrisma-png"), "{stdout}");
    assert!(stdout.contains("decoder=ferrisma-png"), "{stdout}");
    assert!(stdout.contains("discarded=none"), "{stdout}");

    let written = std::fs::read(&out_path).unwrap();
    let meta = inspect(&written, ImageFormat::Png, &InspectionLimits::default()).unwrap();
    assert_eq!((meta.width, meta.height), (6, 4));
    assert!(meta.has_alpha);

    let _ = std::fs::remove_file(in_path);
    let _ = std::fs::remove_file(out_path);
}
