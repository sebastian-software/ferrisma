//! Integration tests for opt-in streaming canvas padding (`extend`, ADR-0056).

use ferrisma::pipeline::{
    ExtendBackground, ExtendOptions, ImageFormat, OutputFormat, OutputGeometry, OutputSettings,
    ProcessingErrorKind, RefusalReason, TransformOptions, transcode,
};
use ferrisma::recipe::{Crop as RecipeCrop, Quality, Recipe, Variant};

#[cfg(feature = "png-read")]
use ferrisma::pipeline::{Engine, Threads};
#[cfg(feature = "png-read")]
use ferrisma::recipe::Source;

mod support;

/// Public API construction, canonical hash, and pre-decode validation work
/// without any optional codec features enabled.
#[test]
fn extend_api_and_pre_decode_validation_without_codec_features() {
    let ext = ExtendOptions::new(1, 2, 3, 4)
        .with_background(ExtendBackground::from_hex("#12345680").unwrap());
    assert_eq!(ext.top(), 1);
    assert_eq!(ext.right(), 2);
    assert_eq!(ext.bottom(), 3);
    assert_eq!(ext.left(), 4);
    assert!(!ext.is_zero());
    assert_eq!(
        ext.background(),
        ExtendBackground::rgba(0x12, 0x34, 0x56, 0x80)
    );

    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 10,
        height: 10,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Jpeg))
    .with_extend(Some(ext));
    assert_eq!(opts.extend(), Some(ext));

    // Translucent extend targeting JPEG fails closed before opening/decoding.
    let err = transcode(b"invalid", ImageFormat::Png, &opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::UnsupportedOutputAlpha)
    );

    // Overflowing extend sum fails closed before decoding.
    let overflow_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 10,
        height: 10,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Png))
    .with_extend(Some(ExtendOptions::new(u32::MAX, 0, 1, 0)));
    let err = transcode(b"invalid", ImageFormat::Png, &overflow_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);

    // Recipe validation & canonical hash work without codec features.
    let recipe_a = Recipe::new()
        .with_extend(Some(
            ExtendOptions::uniform(4).with_background(ExtendBackground::transparent()),
        ))
        .with_variant(
            Variant::new(RecipeCrop::full())
                .with_widths([32])
                .with_formats([OutputFormat::Png])
                .with_quality(Quality::High),
        );
    let recipe_b = Recipe::new()
        .with_extend(Some(
            ExtendOptions::uniform(4).with_background(ExtendBackground::rgba(255, 0, 0, 0)),
        ))
        .with_variant(
            Variant::new(RecipeCrop::full())
                .with_widths([32])
                .with_formats([OutputFormat::Png])
                .with_quality(Quality::High),
        );
    recipe_a.validate().unwrap();
    // Transparent colors with alpha == 0 canonicalize identically.
    assert_eq!(recipe_a.hash(), recipe_b.hash());

    // Recipe targeting JPEG with translucent extend is rejected by validate().
    let bad_jpeg_recipe = Recipe::new()
        .with_extend(Some(ext))
        .variant(RecipeCrop::full())
        .widths([32])
        .formats([OutputFormat::Jpeg]);
    let err = bad_jpeg_recipe.validate().unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::UnsupportedOutputAlpha)
    );
}

#[cfg(feature = "png-read")]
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

#[cfg(feature = "png-read")]
fn png_chunk(kind: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + payload.len());
    out.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(payload);
    let crc = crc32(&out[4..]);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

#[cfg(feature = "png-read")]
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut offset = 0;
    while offset < data.len() || (data.is_empty() && offset == 0) {
        let len = (data.len() - offset).min(65535);
        let is_final = offset + len >= data.len();
        out.push(u8::from(is_final));
        let len16 = u16::try_from(len).unwrap();
        out.extend_from_slice(&len16.to_le_bytes());
        out.extend_from_slice(&(!len16).to_le_bytes());
        out.extend_from_slice(&data[offset..offset + len]);
        offset += len;
        if data.is_empty() {
            break;
        }
    }
    let mut s1 = 1_u32;
    let mut s2 = 0_u32;
    for &b in data {
        s1 = (s1 + u32::from(b)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let adler = (s2 << 16) | s1;
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

/// Build an uncompressed 8-bit sRGB PNG (`color_type`: 0=Gray, 2=RGB, 4=GrayA, 6=RGBA).
#[cfg(feature = "png-read")]
fn build_srgb_png(width: u32, height: u32, color_type: u8, pixels: &[u8]) -> Vec<u8> {
    let channels = match color_type {
        0 => 1_usize,
        2 => 3_usize,
        4 => 2_usize,
        6 => 4_usize,
        _ => panic!("unsupported color_type {color_type}"),
    };
    let row_bytes = usize::try_from(width).unwrap() * channels;
    assert_eq!(pixels.len(), row_bytes * usize::try_from(height).unwrap());
    let mut raw = Vec::with_capacity((row_bytes + 1) * usize::try_from(height).unwrap());
    for row in pixels.chunks_exact(row_bytes) {
        raw.push(0);
        raw.extend_from_slice(row);
    }

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8);
    ihdr.push(color_type);
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);

    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    png.extend_from_slice(&png_chunk(*b"IHDR", &ihdr));
    png.extend_from_slice(&png_chunk(*b"sRGB", &[0]));
    png.extend_from_slice(&png_chunk(*b"IDAT", &zlib_stored(&raw)));
    png.extend_from_slice(&png_chunk(*b"IEND", &[]));
    png
}

/// Build a 16-bit PNG with explicit `cICP` (or `sRGB` when `cicp` is `None`).
#[cfg(feature = "png-read")]
fn build_16bit_png(
    width: u32,
    height: u32,
    color_type: u8,
    cicp: Option<[u8; 4]>,
    samples: &[u16],
) -> Vec<u8> {
    let channels = match color_type {
        2 => 3_usize,
        6 => 4_usize,
        _ => panic!("unsupported 16-bit color_type {color_type}"),
    };
    let row_samples = usize::try_from(width).unwrap() * channels;
    assert_eq!(
        samples.len(),
        row_samples * usize::try_from(height).unwrap()
    );
    let mut raw = Vec::with_capacity((row_samples * 2 + 1) * usize::try_from(height).unwrap());
    for row in samples.chunks_exact(row_samples) {
        raw.push(0);
        for &s in row {
            raw.extend_from_slice(&s.to_be_bytes());
        }
    }

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(16);
    ihdr.push(color_type);
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);

    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    png.extend_from_slice(&png_chunk(*b"IHDR", &ihdr));
    if let Some(c) = cicp {
        png.extend_from_slice(&png_chunk(*b"cICP", &c));
    } else {
        png.extend_from_slice(&png_chunk(*b"sRGB", &[0]));
    }
    png.extend_from_slice(&png_chunk(*b"IDAT", &zlib_stored(&raw)));
    png.extend_from_slice(&png_chunk(*b"IEND", &[]));
    png
}

/// Decode an 8-bit image to RGBA8 pixels via `Capture`.
///
/// Uses `Strict` for typed-CICP formats (PNG, AVIF, JPEG XL) so tests without
/// the `icc` feature run cleanly, and `UseRenderedIcc` for WebP (which embeds
/// `sRGB2014.icc` and requires `feature = "icc"`).
#[cfg(feature = "png-read")]
fn decode_rgba8(bytes: &[u8], format: ImageFormat, width: u32, height: u32) -> Vec<u8> {
    use ferrisma::pipeline::{InputProfilePolicy, transcode_with};
    use support::backends::Capture;

    let policy = match format {
        ImageFormat::WebP => InputProfilePolicy::UseRenderedIcc,
        _ => InputProfilePolicy::Strict,
    };
    let capture = Capture::new();
    let opts = TransformOptions::new(OutputGeometry::Exact { width, height })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(policy)
        .with_transform_threads(Threads::ONE);
    transcode_with(bytes, format, &opts, &capture).unwrap();
    capture.into_rows()
}

/// Exact pixel verification for asymmetric `(top, right, bottom, left)` padding
/// with opaque `Solid`, transparent `Solid`, and semi-transparent `Solid`.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn solid_asymmetric_extend_exact_pixels_opaque_and_transparent() {
    let inner_w = 3_u32;
    let inner_h = 2_u32;
    let mut rgb = Vec::new();
    for y in 0..inner_h {
        for x in 0..inner_w {
            let r = u8::try_from(20 + x * 40).unwrap();
            let g = u8::try_from(50 + y * 70).unwrap();
            let b = u8::try_from(90 + x * 15 + y * 30).unwrap();
            rgb.extend_from_slice(&[r, g, b]);
        }
    }
    let png = build_srgb_png(inner_w, inner_h, 2, &rgb);

    // 1. Opaque solid fill (top=1, right=3, bottom=2, left=2) -> 8x5.
    let ext_opaque = ExtendOptions::new(1, 3, 2, 2)
        .with_background(ExtendBackground::from_hex("#123456").unwrap());
    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: inner_w,
        height: inner_h,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Png))
    .with_extend(Some(ext_opaque))
    .with_transform_threads(Threads::ONE);

    let out = transcode(&png, ImageFormat::Png, &opts).unwrap();
    assert_eq!((out.width, out.height), (8, 5));
    assert_eq!(out.report.extend, Some(ext_opaque));
    assert_eq!(out.report.engine_full_frame_intermediates, 0);

    let decoded = decode_rgba8(&out.bytes, ImageFormat::Png, 8, 5);
    for y in 0..5_u32 {
        for x in 0..8_u32 {
            let idx = (y * 8 + x) as usize * 4;
            let px = &decoded[idx..idx + 4];
            if (2..5).contains(&x) && (1..3).contains(&y) {
                let ix = x - 2;
                let iy = y - 1;
                let s = (iy * inner_w + ix) as usize * 3;
                assert_eq!(
                    px,
                    &[rgb[s], rgb[s + 1], rgb[s + 2], 255],
                    "inner ({x},{y})"
                );
            } else {
                assert_eq!(px, &[0x12, 0x34, 0x56, 255], "border ({x},{y})");
            }
        }
    }

    // 2. Semi-transparent solid fill -> promotes opaque RGB PNG to RGBA PNG.
    let ext_semi = ExtendOptions::new(2, 1, 1, 3)
        .with_background(ExtendBackground::from_hex("#a0b0c080").unwrap());
    let out_semi = transcode(
        &png,
        ImageFormat::Png,
        &opts.clone().with_extend(Some(ext_semi)),
    )
    .unwrap();
    assert_eq!((out_semi.width, out_semi.height), (7, 5));
    let decoded_semi = decode_rgba8(&out_semi.bytes, ImageFormat::Png, 7, 5);
    for y in 0..5_u32 {
        for x in 0..7_u32 {
            let idx = (y * 7 + x) as usize * 4;
            let px = &decoded_semi[idx..idx + 4];
            if (3..6).contains(&x) && (2..4).contains(&y) {
                let ix = x - 3;
                let iy = y - 2;
                let s = (iy * inner_w + ix) as usize * 3;
                assert_eq!(px, &[rgb[s], rgb[s + 1], rgb[s + 2], 255]);
            } else {
                assert_eq!(px, &[0xa0, 0xb0, 0xc0, 0x80]);
            }
        }
    }

    // 3. Fully transparent fill -> canonical transparent black `[0, 0, 0, 0]`.
    let ext_trans =
        ExtendOptions::new(1, 1, 1, 1).with_background(ExtendBackground::rgba(255, 128, 64, 0));
    let out_trans = transcode(&png, ImageFormat::Png, &opts.with_extend(Some(ext_trans))).unwrap();
    assert_eq!((out_trans.width, out_trans.height), (5, 4));
    let decoded_trans = decode_rgba8(&out_trans.bytes, ImageFormat::Png, 5, 4);
    for y in 0..4_u32 {
        for x in 0..5_u32 {
            let idx = (y * 5 + x) as usize * 4;
            let px = &decoded_trans[idx..idx + 4];
            if (1..4).contains(&x) && (1..3).contains(&y) {
                assert_eq!(px[3], 255);
            } else {
                assert_eq!(px, &[0, 0, 0, 0], "transparent border ({x},{y})");
            }
        }
    }
}

/// Exact pixel verification for asymmetric `ExtendBackground::Edge` including
/// all four borders and all four corner quadrants, plus straight-alpha preservation.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn edge_asymmetric_extend_replicates_borders_and_corners() {
    let tl = [10_u8, 20, 30, 255];
    let tm = [40_u8, 50, 60, 200];
    let tr = [70_u8, 80, 90, 150];
    let bl = [110_u8, 120, 130, 100];
    let bm = [140_u8, 150, 160, 180];
    let br = [170_u8, 180, 190, 255];
    let rgba: Vec<u8> = [tl, tm, tr, bl, bm, br].into_iter().flatten().collect();
    let png = build_srgb_png(3, 2, 6, &rgba);

    let ext = ExtendOptions::new(2, 3, 1, 2).with_background(ExtendBackground::Edge);
    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 3,
        height: 2,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Png))
    .with_extend(Some(ext))
    .with_transform_threads(Threads::ONE);

    let out = transcode(&png, ImageFormat::Png, &opts).unwrap();
    assert_eq!((out.width, out.height), (8, 5));
    let decoded = decode_rgba8(&out.bytes, ImageFormat::Png, 8, 5);

    let expected_inner = [[tl, tm, tr], [bl, bm, br]];
    for y in 0..5_usize {
        for x in 0..8_usize {
            let iy = y.saturating_sub(2).min(1);
            let ix = x.saturating_sub(2).min(2);
            let idx = (y * 8 + x) * 4;
            assert_eq!(
                &decoded[idx..idx + 4],
                &expected_inner[iy][ix],
                "edge pixel ({x},{y}) should clamp to inner ({ix},{iy})"
            );
        }
    }
}

/// Zero padding `(0, 0, 0, 0)` is a zero-overhead byte-identical no-op across
/// both `Solid` (even transparent) and `Edge`, and does not trigger JPEG alpha
/// refusal or change `ProcessingReport::extend`.
#[cfg(all(feature = "png-read", feature = "png-write", feature = "jpeg-write"))]
#[test]
fn zero_extend_is_byte_identical_noop() {
    let rgb: Vec<u8> = (0..48)
        .map(|i| u8::try_from((i * 19) % 256).unwrap())
        .collect();
    let png = build_srgb_png(4, 4, 2, &rgb);

    let base_png = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 4,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Png))
    .with_transform_threads(Threads::ONE);
    let expected_png = transcode(&png, ImageFormat::Png, &base_png).unwrap();

    for bg in [
        ExtendBackground::black(),
        ExtendBackground::transparent(),
        ExtendBackground::Edge,
    ] {
        let zero = ExtendOptions::uniform(0).with_background(bg);
        let out = transcode(
            &png,
            ImageFormat::Png,
            &base_png.clone().with_extend(Some(zero)),
        )
        .unwrap();
        assert_eq!(out.bytes, expected_png.bytes);
        assert_eq!((out.width, out.height), (4, 4));
        assert_eq!(out.report.extend, None);
    }

    // Zero transparent extend targeting JPEG must ALSO succeed as a no-op!
    let base_jpeg = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 4,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Jpeg))
    .with_transform_threads(Threads::ONE);
    let expected_jpeg = transcode(&png, ImageFormat::Png, &base_jpeg).unwrap();
    let zero_trans_jpeg = transcode(
        &png,
        ImageFormat::Png,
        &base_jpeg.with_extend(Some(
            ExtendOptions::uniform(0).with_background(ExtendBackground::transparent()),
        )),
    )
    .unwrap();
    assert_eq!(zero_trans_jpeg.bytes, expected_jpeg.bytes);
}

/// Grayscale input extended with achromatic solid keeps `R == G == B` everywhere,
/// with chromatic solid emits exact RGB border around achromatic inner pixels,
/// and with `Edge` replicates border gray values verbatim.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn grayscale_extend_achromatic_and_chromatic_and_alpha_promotion() {
    let gray = [30_u8, 90, 150, 210];
    let gray_png = build_srgb_png(2, 2, 0, &gray);

    let base = TransformOptions::new(OutputGeometry::Exact {
        width: 2,
        height: 2,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Png))
    .with_transform_threads(Threads::ONE);

    // 1. Achromatic solid (r == g == b == 120) -> all pixels remain R == G == B, opaque.
    let gray_solid_out = transcode(
        &gray_png,
        ImageFormat::Png,
        &base.clone().with_extend(Some(
            ExtendOptions::uniform(1).with_background(ExtendBackground::rgb(120, 120, 120)),
        )),
    )
    .unwrap();
    assert_eq!((gray_solid_out.width, gray_solid_out.height), (4, 4));
    let gray_solid_px = decode_rgba8(&gray_solid_out.bytes, ImageFormat::Png, 4, 4);
    for px in gray_solid_px.as_chunks::<4>().0 {
        assert_eq!(px[0], px[1]);
        assert_eq!(px[1], px[2]);
        assert_eq!(px[3], 255);
    }
    assert_eq!(&gray_solid_px[0..4], &[120, 120, 120, 255]);
    assert_eq!(
        &gray_solid_px[(4 + 1) * 4..(4 + 1) * 4 + 4],
        &[30, 30, 30, 255]
    );

    // 2. Chromatic solid (255, 40, 10) -> inner stays achromatic gray, border is exact RGB.
    let color_solid_out = transcode(
        &gray_png,
        ImageFormat::Png,
        &base.clone().with_extend(Some(
            ExtendOptions::uniform(1).with_background(ExtendBackground::rgb(255, 40, 10)),
        )),
    )
    .unwrap();
    let color_solid_px = decode_rgba8(&color_solid_out.bytes, ImageFormat::Png, 4, 4);
    assert_eq!(&color_solid_px[0..4], &[255, 40, 10, 255]);
    assert_eq!(
        &color_solid_px[(4 + 1) * 4..(4 + 1) * 4 + 4],
        &[30, 30, 30, 255]
    );
    assert_eq!(
        &color_solid_px[(8 + 2) * 4..(8 + 2) * 4 + 4],
        &[210, 210, 210, 255]
    );

    // 3. Edge on Gray -> replicates corner/edge gray values cleanly.
    let out_edge = transcode(
        &gray_png,
        ImageFormat::Png,
        &base.with_extend(Some(
            ExtendOptions::uniform(1).with_background(ExtendBackground::Edge),
        )),
    )
    .unwrap();
    let px_edge = decode_rgba8(&out_edge.bytes, ImageFormat::Png, 4, 4);
    assert_eq!(&px_edge[0..4], &[30, 30, 30, 255]);
    assert_eq!(&px_edge[3 * 4..4 * 4], &[90, 90, 90, 255]);
    assert_eq!(&px_edge[12 * 4..13 * 4], &[150, 150, 150, 255]);
    assert_eq!(&px_edge[15 * 4..16 * 4], &[210, 210, 210, 255]);
}

/// Opaque RGB input padded with translucent/transparent `Solid` promotes to
/// RGBA across PNG, WebP (when `icc` is enabled to read WebP's `sRGB2014.icc`),
/// AVIF, and JPEG XL, and fails closed with `RefusalReason::UnsupportedOutputAlpha`
/// on JPEG (ADR-0042, ADR-0053, ADR-0056).
#[cfg(all(
    feature = "png-read",
    feature = "png-write",
    feature = "webp-read",
    feature = "webp-write",
    feature = "jpeg-write",
    feature = "jpeg-xl-read",
    feature = "jpeg-xl-write",
    feature = "avif-read",
    feature = "avif-write"
))]
#[test]
fn transparent_solid_extend_promotes_alpha_and_refuses_jpeg_with_unsupported_output_alpha() {
    use ferrisma::pipeline::{AvifOptions, JpegXlLossless, JpegXlOptions};
    #[cfg(feature = "icc")]
    use ferrisma::pipeline::{WebpLossless, WebpOptions};

    let mut rgb = Vec::with_capacity(4 * 4 * 3);
    for _ in 0..16 {
        rgb.extend_from_slice(&[200, 60, 40]);
    }
    let png = build_srgb_png(4, 4, 2, &rgb);
    let ext = ExtendOptions::uniform(2).with_background(ExtendBackground::rgba(10, 20, 30, 128));

    // PNG, WebP (lossless, decoded when `icc` is compiled in), AVIF (high alpha
    // quality), JPEG XL (lossless) all promote to RGBA!
    let formats: Vec<(OutputSettings, ImageFormat)> = vec![
        (
            OutputSettings::default_for(OutputFormat::Png),
            ImageFormat::Png,
        ),
        #[cfg(feature = "icc")]
        (
            OutputSettings::WebP(WebpOptions::Lossless(WebpLossless::new(2))),
            ImageFormat::WebP,
        ),
        (
            OutputSettings::Avif(
                AvifOptions::default()
                    .with_quality(100)
                    .with_alpha_quality(100)
                    .with_speed(10),
            ),
            ImageFormat::Avif,
        ),
        (
            OutputSettings::JpegXl(JpegXlOptions::Lossless(JpegXlLossless::default())),
            ImageFormat::JpegXl,
        ),
    ];

    for (settings, decode_fmt) in &formats {
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(settings.clone())
        .with_extend(Some(ext))
        .with_transform_threads(Threads::ONE);
        let out = transcode(&png, ImageFormat::Png, &opts).unwrap();
        assert_eq!((out.width, out.height), (8, 8), "{decode_fmt:?}");
        let px = decode_rgba8(&out.bytes, *decode_fmt, 8, 8);
        // Corner pixel (0,0) must carry alpha ~128 (exact for lossless formats).
        let border_a = px[3];
        let inner_a = px[(2 * 8 + 2) * 4 + 3];
        assert!(
            border_a.abs_diff(128) <= 2,
            "{decode_fmt:?}: border alpha={border_a}, expected ~128"
        );
        assert_eq!(inner_a, 255, "{decode_fmt:?}: inner pixel must be opaque");
    }

    // JPEG MUST fail closed with UnsupportedInput + UnsupportedOutputAlpha!
    let jpeg_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 4,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Jpeg))
    .with_extend(Some(ext))
    .with_transform_threads(Threads::ONE);
    let err = transcode(&png, ImageFormat::Png, &jpeg_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::UnsupportedOutputAlpha)
    );

    // Recipe targeting JPEG with transparent extend must ALSO fail closed before decoding!
    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([4])
        .formats([OutputFormat::Jpeg])
        .with_extend(Some(ext));
    let err = engine
        .run(Source::bytes(&png, ImageFormat::Png), &recipe)
        .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::UnsupportedOutputAlpha)
    );

    // Opaque solid extend targeting JPEG succeeds cleanly!
    let jpeg_opaque = jpeg_opts.with_extend(Some(
        ExtendOptions::uniform(2).with_background(ExtendBackground::white()),
    ));
    let out_jpeg = transcode(&png, ImageFormat::Png, &jpeg_opaque).unwrap();
    assert_eq!((out_jpeg.width, out_jpeg.height), (8, 8));
}

/// 16-bit PNG, 10/12-bit AVIF, and 10/12-bit JPEG XL depth parity for both
/// `Solid` (exact depth scaling) and `Edge` (verbatim deep border replication).
#[cfg(all(
    feature = "png-read",
    feature = "png-write",
    feature = "avif-read",
    feature = "avif-write",
    feature = "jpeg-xl-read",
    feature = "jpeg-xl-write"
))]
#[test]
#[allow(clippy::too_many_lines)]
fn deep_output_depth_parity_16bit_png_and_10_12bit_avif_and_jxl() {
    use ferrisma::pipeline::{
        AvifOptions, BitDepth, EncodeError, EncodeRequest, EncodedImage, EncoderBackend,
        JpegXlLossless, JpegXlOptions, PngOptions, RowEncoder, transcode_with,
    };
    use std::sync::Mutex;

    struct CaptureU16(Mutex<Vec<u16>>);
    struct CaptureU16Rows<'a>(&'a Mutex<Vec<u16>>);
    impl EncoderBackend for CaptureU16 {
        fn format(&self) -> OutputFormat {
            OutputFormat::Png
        }
        fn name(&self) -> &'static str {
            "test-capture-u16"
        }
        fn row_depths(&self) -> &'static [u8] {
            &[8, 10, 12, 16]
        }
        fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
            self.0.lock().unwrap().clear();
            Ok(Box::new(CaptureU16Rows(&self.0)))
        }
    }
    impl RowEncoder for CaptureU16Rows<'_> {
        fn write_row(&mut self, _: u32, _: &[u8]) -> Result<(), EncodeError> {
            unreachable!("expected u16 rows")
        }
        fn write_row_u16(&mut self, _: u32, rgba: &[u16]) -> Result<(), EncodeError> {
            self.0.lock().unwrap().extend_from_slice(rgba);
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
            Ok(EncodedImage::new(OutputFormat::Png, Vec::new(), 0, false))
        }
    }

    // 2x2 16-bit sRGB PNG.
    let samples16: Vec<u16> = vec![
        1000, 2000, 3000, 4000, 5000, 6000, // row 0
        7000, 8000, 9000, 10000, 11000, 12000, // row 1
    ];
    let png16 = build_16bit_png(2, 2, 2, None, &samples16);

    // 1. 16-bit PNG Solid (r=1, g=128, b=255, a=200) -> exact v * 257 scaling.
    let solid =
        ExtendOptions::new(1, 1, 1, 1).with_background(ExtendBackground::rgba(1, 128, 255, 200));
    let out_png16 = transcode(
        &png16,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 2,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(16)),
        ))
        .with_extend(Some(solid))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!((out_png16.width, out_png16.height), (4, 4));
    assert_eq!(out_png16.report.output_depth, 16);

    let cap = CaptureU16(Mutex::new(Vec::new()));
    transcode_with(
        &out_png16.bytes,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(16)),
        ))
        .with_transform_threads(Threads::ONE),
        &cap,
    )
    .unwrap();
    let px16 = cap.0.into_inner().unwrap();
    // Border pixel (0,0): exact v * 257.
    assert_eq!(&px16[0..4], &[257, 128 * 257, 65535, 200 * 257]);
    // Inner pixel (1,1): exact original 16-bit sample with full opaque 65535 alpha.
    assert_eq!(
        &px16[(4 + 1) * 4..(4 + 1) * 4 + 4],
        &[1000, 2000, 3000, 65535]
    );

    // 1b. 16-bit PNG Edge -> verbatim 16-bit corner & border replication.
    let edge = ExtendOptions::new(1, 2, 1, 1).with_background(ExtendBackground::Edge);
    let out_png16_edge = transcode(
        &png16,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 2,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(16)),
        ))
        .with_extend(Some(edge))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!((out_png16_edge.width, out_png16_edge.height), (5, 4));
    let cap_edge = CaptureU16(Mutex::new(Vec::new()));
    transcode_with(
        &out_png16_edge.bytes,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 5,
            height: 4,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(16)),
        ))
        .with_transform_threads(Threads::ONE),
        &cap_edge,
    )
    .unwrap();
    let px16_edge = cap_edge.0.into_inner().unwrap();
    assert_eq!(&px16_edge[0..4], &[1000, 2000, 3000, 65535]);
    assert_eq!(
        &px16_edge[(3 * 5 + 4) * 4..(3 * 5 + 4) * 4 + 4],
        &[10000, 11000, 12000, 65535]
    );

    // 2. 10-bit and 12-bit JXL lossless & AVIF round-trip with BOTH Solid and Edge,
    //    verifying decoded border, corner, and inner pixels at the target bit depth.
    for depth in [10_u8, 12] {
        let max = (1_u16 << depth) - 1;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let expected_r = ((128.0_f64 / 255.0) * f64::from(max)).round() as u16;
        let ext_solid =
            ExtendOptions::uniform(1).with_background(ExtendBackground::rgb(128, 0, 255));
        let ext_edge = ExtendOptions::uniform(1).with_background(ExtendBackground::Edge);

        // JXL Solid
        let jxl = transcode(
            &png16,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 2,
                height: 2,
            })
            .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
                JpegXlLossless::default().with_depth(BitDepth::Exact(depth)),
            )))
            .with_extend(Some(ext_solid))
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert_eq!((jxl.width, jxl.height), (4, 4));
        assert_eq!(jxl.report.output_depth, depth);

        let cap_jxl = CaptureU16(Mutex::new(Vec::new()));
        transcode_with(
            &jxl.bytes,
            ImageFormat::JpegXl,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 4,
                height: 4,
            })
            .with_output(OutputSettings::Png(
                PngOptions::default().with_depth(BitDepth::Exact(depth)),
            ))
            .with_transform_threads(Threads::ONE),
            &cap_jxl,
        )
        .unwrap();
        let px = cap_jxl.0.into_inner().unwrap();
        assert_eq!(
            &px[0..4],
            &[expected_r, 0, max, max],
            "JXL {depth}-bit solid border"
        );

        // JXL Edge
        let jxl_edge = transcode(
            &png16,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 2,
                height: 2,
            })
            .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
                JpegXlLossless::default().with_depth(BitDepth::Exact(depth)),
            )))
            .with_extend(Some(ext_edge))
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert_eq!((jxl_edge.width, jxl_edge.height), (4, 4));
        let cap_jxl_edge = CaptureU16(Mutex::new(Vec::new()));
        transcode_with(
            &jxl_edge.bytes,
            ImageFormat::JpegXl,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 4,
                height: 4,
            })
            .with_output(OutputSettings::Png(
                PngOptions::default().with_depth(BitDepth::Exact(depth)),
            ))
            .with_transform_threads(Threads::ONE),
            &cap_jxl_edge,
        )
        .unwrap();
        let px_jxl_edge = cap_jxl_edge.0.into_inner().unwrap();
        assert_eq!(
            &px_jxl_edge[0..4],
            &px_jxl_edge[(4 + 1) * 4..(4 + 1) * 4 + 4],
            "JXL {depth}-bit edge top-left corner"
        );
        assert_eq!(
            &px_jxl_edge[(3 * 4 + 3) * 4..(3 * 4 + 3) * 4 + 4],
            &px_jxl_edge[(2 * 4 + 2) * 4..(2 * 4 + 2) * 4 + 4],
            "JXL {depth}-bit edge bottom-right corner"
        );

        // AVIF Solid (quality 100, 4:4:4) + decoded pixel verification
        let avif_solid = transcode(
            &png16,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 2,
                height: 2,
            })
            .with_output(OutputSettings::Avif(
                AvifOptions::default()
                    .with_depth(BitDepth::Exact(depth))
                    .with_quality(100)
                    .with_speed(10),
            ))
            .with_extend(Some(ext_solid))
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert_eq!((avif_solid.width, avif_solid.height), (4, 4));
        assert_eq!(avif_solid.report.output_depth, depth);

        let cap_avif_solid = CaptureU16(Mutex::new(Vec::new()));
        transcode_with(
            &avif_solid.bytes,
            ImageFormat::Avif,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 4,
                height: 4,
            })
            .with_output(OutputSettings::Png(
                PngOptions::default().with_depth(BitDepth::Exact(depth)),
            ))
            .with_transform_threads(Threads::ONE),
            &cap_avif_solid,
        )
        .unwrap();
        let px_avif_solid = cap_avif_solid.0.into_inner().unwrap();
        let tol = 4_u16 << (depth - 10);
        assert!(
            px_avif_solid[0].abs_diff(expected_r) <= tol
                && px_avif_solid[1] <= tol
                && px_avif_solid[2].abs_diff(max) <= tol,
            "AVIF {depth}-bit solid border: got {:?}, expected ~[{expected_r}, 0, {max}]",
            &px_avif_solid[0..4]
        );

        // AVIF Edge (quality 100, 4:4:4) + decoded corner/border verification
        let avif_edge = transcode(
            &png16,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 2,
                height: 2,
            })
            .with_output(OutputSettings::Avif(
                AvifOptions::default()
                    .with_depth(BitDepth::Exact(depth))
                    .with_quality(100)
                    .with_speed(10),
            ))
            .with_extend(Some(ext_edge))
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();
        assert_eq!((avif_edge.width, avif_edge.height), (4, 4));
        assert_eq!(avif_edge.report.output_depth, depth);

        let cap_avif_edge = CaptureU16(Mutex::new(Vec::new()));
        transcode_with(
            &avif_edge.bytes,
            ImageFormat::Avif,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 4,
                height: 4,
            })
            .with_output(OutputSettings::Png(
                PngOptions::default().with_depth(BitDepth::Exact(depth)),
            ))
            .with_transform_threads(Threads::ONE),
            &cap_avif_edge,
        )
        .unwrap();
        let px_avif_edge = cap_avif_edge.0.into_inner().unwrap();
        for ch in 0..3 {
            assert!(
                px_avif_edge[ch].abs_diff(px_avif_edge[(4 + 1) * 4 + ch]) <= tol,
                "AVIF {depth}-bit edge top-left corner ch={ch}: got {:?} vs inner {:?}",
                &px_avif_edge[0..4],
                &px_avif_edge[(4 + 1) * 4..(4 + 1) * 4 + 4]
            );
            assert!(
                px_avif_edge[(3 * 4 + 3) * 4 + ch].abs_diff(px_avif_edge[(2 * 4 + 2) * 4 + ch])
                    <= tol,
                "AVIF {depth}-bit edge bottom-right corner ch={ch}"
            );
        }
    }
}

/// HDR `Preserve` allows `ExtendBackground::Edge` (preserving exact 16-bit
/// PQ/HLG codewords), refuses `ExtendBackground::Solid` with `HdrTransfer`,
/// and `HdrPolicy::ToneMapToSdr` allows `ExtendBackground::Solid` cleanly.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn hdr_preserve_allows_edge_refuses_solid_and_tonemap_allows_solid() {
    use ferrisma::pipeline::{
        BitDepth, EncodeError, EncodeRequest, EncodedImage, EncoderBackend, HdrPolicy,
        HdrToneMapOptions, PngOptions, RowEncoder, transcode_with,
    };
    use std::sync::Mutex;

    struct CaptureHdr16(Mutex<Vec<u16>>);
    struct CaptureHdr16Rows<'a>(&'a Mutex<Vec<u16>>);
    impl EncoderBackend for CaptureHdr16 {
        fn format(&self) -> OutputFormat {
            OutputFormat::Png
        }
        fn name(&self) -> &'static str {
            "test-capture-hdr16"
        }
        fn row_depths(&self) -> &'static [u8] {
            &[8, 16]
        }
        fn supports_hdr_output(&self) -> bool {
            true
        }
        fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
            self.0.lock().unwrap().clear();
            Ok(Box::new(CaptureHdr16Rows(&self.0)))
        }
    }
    impl RowEncoder for CaptureHdr16Rows<'_> {
        fn write_row(&mut self, _: u32, _: &[u8]) -> Result<(), EncodeError> {
            unreachable!("expected 16-bit HDR rows")
        }
        fn write_row_u16(&mut self, _: u32, rgba: &[u16]) -> Result<(), EncodeError> {
            self.0.lock().unwrap().extend_from_slice(rgba);
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
            Ok(EncodedImage::new(OutputFormat::Png, Vec::new(), 0, false))
        }
    }

    // 2x2 16-bit BT.2020 PQ PNG (`cICP = [9, 16, 0, 1]`).
    let pq_samples: Vec<u16> = vec![
        12000, 22000, 32000, 42000, 52000, 62000, // row 0
        15000, 25000, 35000, 45000, 55000, 60000, // row 1
    ];
    let pq_png = build_16bit_png(2, 2, 2, Some([9, 16, 0, 1]), &pq_samples);

    // 1. HDR Preserve + Edge -> succeeds with exact corner/edge replication!
    let preserve_edge = TransformOptions::new(OutputGeometry::Exact {
        width: 2,
        height: 2,
    })
    .with_output(OutputSettings::Png(
        PngOptions::default().with_depth(BitDepth::Exact(16)),
    ))
    .with_hdr_policy(HdrPolicy::Preserve)
    .with_extend(Some(
        ExtendOptions::new(1, 2, 1, 1).with_background(ExtendBackground::Edge),
    ))
    .with_transform_threads(Threads::ONE);

    let out_edge = transcode(&pq_png, ImageFormat::Png, &preserve_edge).unwrap();
    assert_eq!((out_edge.width, out_edge.height), (5, 4));
    assert!(out_edge.report.hdr_output.is_some());

    let cap = CaptureHdr16(Mutex::new(Vec::new()));
    transcode_with(
        &out_edge.bytes,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 5,
            height: 4,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(16)),
        ))
        .with_hdr_policy(HdrPolicy::Preserve)
        .with_transform_threads(Threads::ONE),
        &cap,
    )
    .unwrap();
    let px = cap.0.into_inner().unwrap();
    // Top-left padded corner (0,0) equals top-left inner pixel (1,1).
    assert_eq!(&px[0..4], &px[(5 + 1) * 4..(5 + 1) * 4 + 4]);
    // Bottom-right padded corner (4,3) equals bottom-right inner pixel (2,2).
    assert_eq!(
        &px[(3 * 5 + 4) * 4..(3 * 5 + 4) * 4 + 4],
        &px[(2 * 5 + 2) * 4..(2 * 5 + 2) * 4 + 4]
    );

    // 2. HDR Preserve + Solid -> MUST fail closed with UnsupportedColor + HdrTransfer!
    let preserve_solid = preserve_edge.clone().with_extend(Some(
        ExtendOptions::uniform(1).with_background(ExtendBackground::white()),
    ));
    let err = transcode(&pq_png, ImageFormat::Png, &preserve_solid).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(err.refusal_reason(), Some(RefusalReason::HdrTransfer));

    // Recipe HDR Preserve + Solid must also fail closed with HdrTransfer!
    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([2])
        .formats([OutputFormat::Png])
        .with_hdr_policy(HdrPolicy::Preserve)
        .with_extend(Some(
            ExtendOptions::uniform(1).with_background(ExtendBackground::white()),
        ));
    let err = engine
        .run(Source::bytes(&pq_png, ImageFormat::Png), &recipe)
        .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(err.refusal_reason(), Some(RefusalReason::HdrTransfer));

    // 3. HDR ToneMapToSdr + Solid -> succeeds cleanly on tone-mapped SDR output!
    let tonemap_solid = TransformOptions::new(OutputGeometry::Exact {
        width: 2,
        height: 2,
    })
    .with_output(OutputSettings::Png(
        PngOptions::default().with_depth(BitDepth::Exact(8)),
    ))
    .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
    .with_extend(Some(
        ExtendOptions::uniform(1).with_background(ExtendBackground::rgb(25, 50, 75)),
    ))
    .with_transform_threads(Threads::ONE);
    let out_tm = transcode(&pq_png, ImageFormat::Png, &tonemap_solid).unwrap();
    assert_eq!((out_tm.width, out_tm.height), (4, 4));
    assert!(out_tm.report.hdr_tone_mapping.is_some());
    assert!(out_tm.report.hdr_output.is_none());
    let px_tm = decode_rgba8(&out_tm.bytes, ImageFormat::Png, 4, 4);
    assert_eq!(&px_tm[0..4], &[25, 50, 75, 255]);
}

/// Non-zero `extend` refuses `NativeYuvPolicy::GammaDomainStrict` with
/// `RefusalReason::NativeYuvPrecondition` and routes `GammaDomainOrFallback`
/// cleanly to `ExecutionPath::LinearRgb` (ADR-0046, ADR-0056).
#[cfg(all(feature = "png-read", feature = "avif-read", feature = "avif-write"))]
#[test]
fn native_yuv_strict_refuses_extend_and_fallback_routes_to_linear_rgb() {
    use ferrisma::pipeline::{AvifOptions, ExecutionPath, NativeYuvPolicy};

    let mut rgb = Vec::with_capacity(8 * 8 * 3);
    for y in 0..8_u32 {
        for x in 0..8_u32 {
            rgb.push(u8::try_from(x * 32).unwrap());
            rgb.push(u8::try_from(y * 32).unwrap());
            rgb.push(128);
        }
    }
    let png = build_srgb_png(8, 8, 2, &rgb);
    let avif = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Avif(AvifOptions::default().with_speed(10)))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap()
    .bytes;
    let ext = ExtendOptions::uniform(2).with_background(ExtendBackground::black());

    let strict_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(OutputSettings::Avif(AvifOptions::default().with_speed(10)))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
    .with_extend(Some(ext))
    .with_transform_threads(Threads::ONE);

    let err = transcode(&avif, ImageFormat::Avif, &strict_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::NativeYuvPrecondition)
    );

    let fallback_out = transcode(
        &avif,
        ImageFormat::Avif,
        &strict_opts
            .clone()
            .with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback),
    )
    .unwrap();
    assert_eq!((fallback_out.width, fallback_out.height), (12, 12));
    assert_eq!(fallback_out.report.execution_path, ExecutionPath::LinearRgb);
    assert_eq!(fallback_out.report.avoided_rgb_materialization_bytes, 0);
    assert_eq!(fallback_out.report.extend, Some(ext));

    // Zero extend still allows native YUV strict pass-through!
    let zero_strict = transcode(
        &avif,
        ImageFormat::Avif,
        &strict_opts.with_extend(Some(ExtendOptions::uniform(0))),
    )
    .unwrap();
    assert_eq!((zero_strict.width, zero_strict.height), (8, 8));
    assert_ne!(zero_strict.report.execution_path, ExecutionPath::LinearRgb);
}

/// Overflowing extend dimensions fail closed before decoding with
/// `InvalidOptions`, and a tight `MemoryBudget` accounts for extended encoder
/// dimensions and fails with `ResourceExhausted`.
#[cfg(all(feature = "png-read", feature = "webp-write"))]
#[test]
fn overflow_and_tight_memory_budget_fail_closed() {
    let rgb = vec![100_u8; 4 * 4 * 3];
    let png = build_srgb_png(4, 4, 2, &rgb);

    // 1. Padding sum overflow (`left + right > u32::MAX`) fails before decoding.
    let overflow_sum = ExtendOptions::new(0, u32::MAX, 0, 1);
    let err = transcode(
        b"not-a-valid-png",
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_extend(Some(overflow_sum)),
    )
    .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);

    // 2. Inner + padding overflow (`4 + u32::MAX - 2`) fails before decoding.
    let overflow_dim = ExtendOptions::new(u32::MAX - 2, 0, 0, 0);
    let err = transcode(
        b"not-a-valid-png",
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_extend(Some(overflow_dim)),
    )
    .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);

    // 3. Recipe `max_output_pixels` enforces extended dimensions (not inner dimensions!).
    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([4])
        .formats([OutputFormat::WebP])
        .with_extend(Some(ExtendOptions::uniform(10))) // 24x24 = 576 px > 100 px
        .with_limits(ferrisma::recipe::RecipeLimits::default().with_max_output_pixels(100));
    let err = engine
        .run(Source::bytes(&png, ImageFormat::Png), &recipe)
        .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);

    // 4. Tight `MemoryBudget` succeeds for 4x4 WebP, but fails with `ResourceExhausted`
    //    when extended to 204x204 (WebP sink allocates the extended frame!).
    let tight_budget = 64 * 1024; // Plenty for 4x4, far below 204x204*3 = 124,848 B!
    let base_ok = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_max_managed_bytes(tight_budget)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!((base_ok.width, base_ok.height), (4, 4));

    let extended_oom = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_extend(Some(ExtendOptions::uniform(100)))
        .with_max_managed_bytes(tight_budget)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap_err();
    assert_eq!(extended_oom.kind(), ProcessingErrorKind::ResourceExhausted);
}

/// Combining `resize` + `sharpen` + `extend`: padding runs strictly AFTER
/// resampling and post-downscale sharpening, so every border pixel equals the
/// exact solid color with zero Lanczos/USM halo bleed!
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn extend_after_resize_and_sharpen_has_zero_border_halo_bleed() {
    use ferrisma::pipeline::SharpenOptions;

    // 16x16 high-contrast white/black checkerboard so resize + aggressive sharpen
    // produces strong contrast near the inner image boundary.
    let mut rgb = Vec::with_capacity(16 * 16 * 3);
    for y in 0..16_u32 {
        for x in 0..16_u32 {
            let v = if ((x / 2) + (y / 2)) % 2 == 0 { 255 } else { 0 };
            rgb.extend_from_slice(&[v, v, v]);
        }
    }
    let png = build_srgb_png(16, 16, 2, &rgb);

    let bg = ExtendBackground::rgb(17, 133, 211);
    let ext = ExtendOptions::new(3, 4, 2, 5).with_background(bg);
    let sharpen = SharpenOptions::new(1.5, 2.5);

    // Inner resized size is 8x8 -> extended output is 17x13.
    let inner_only = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_sharpen(Some(sharpen))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let inner_px = decode_rgba8(&inner_only.bytes, ImageFormat::Png, 8, 8);

    let extended = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_sharpen(Some(sharpen))
        .with_extend(Some(ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!((extended.width, extended.height), (17, 13));
    let ext_px = decode_rgba8(&extended.bytes, ImageFormat::Png, 17, 13);

    for y in 0..13_usize {
        for x in 0..17_usize {
            let idx = (y * 17 + x) * 4;
            if (5..13).contains(&x) && (3..11).contains(&y) {
                let inner_idx = ((y - 3) * 8 + (x - 5)) * 4;
                assert_eq!(
                    &ext_px[idx..idx + 4],
                    &inner_px[inner_idx..inner_idx + 4],
                    "inner pixel ({x},{y}) must match unextended resized+sharpened image bit-for-bit"
                );
            } else {
                assert_eq!(
                    &ext_px[idx..idx + 4],
                    &[17, 133, 211, 255],
                    "border pixel ({x},{y}) must have zero sharpening/resampling bleed"
                );
            }
        }
    }
}

/// `Recipe` multi-target execution with recipe-wide `extend` and per-variant
/// `extend` overrides matches standalone `transcode` byte-for-byte, keeps
/// sequential vs parallel byte-parity, and updates `Recipe::hash()`.
#[cfg(all(feature = "png-read", feature = "png-write", feature = "webp-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn recipe_multi_target_and_variant_override_match_transcode_and_parallel_parity() {
    use ferrisma::pipeline::{WebpLossless, WebpOptions};

    let mut rgb = Vec::with_capacity(16 * 12 * 3);
    for y in 0..12_u32 {
        for x in 0..16_u32 {
            rgb.push(u8::try_from((x * 16) % 256).unwrap());
            rgb.push(u8::try_from((y * 20) % 256).unwrap());
            rgb.push(u8::try_from(((x + y) * 11) % 256).unwrap());
        }
    }
    let png = build_srgb_png(16, 12, 2, &rgb);

    let ext_recipe =
        ExtendOptions::new(2, 3, 4, 1).with_background(ExtendBackground::rgba(30, 60, 90, 200));
    let ext_variant = ExtendOptions::uniform(2).with_background(ExtendBackground::Edge);

    // Multi-target recipe:
    // - Variant 0 inherits `ext_recipe` across PNG + WebP (shared intermediate!)
    // - Variant 1 overrides with `ext_variant`
    // - Variant 2 overrides with `ExtendOptions::uniform(0)` (disabled!)
    let recipe = Recipe::new()
        .with_extend(Some(ext_recipe))
        .with_webp_options(WebpOptions::Lossless(WebpLossless::new(2)))
        .with_variant(
            Variant::new(RecipeCrop::full())
                .with_widths([8])
                .with_formats([OutputFormat::Png, OutputFormat::WebP])
                .with_quality(Quality::Lossless),
        )
        .variant(RecipeCrop::full())
        .widths([8])
        .formats([OutputFormat::Png])
        .quality(Quality::Lossless)
        .variant_extend(Some(ext_variant))
        .variant(RecipeCrop::full())
        .widths([8])
        .formats([OutputFormat::Png])
        .quality(Quality::Lossless)
        .variant_extend(Some(ExtendOptions::uniform(0)));

    // Canonical hash changes when extend changes and stays stable on equal recipes.
    let no_ext_recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([8])
        .formats([OutputFormat::Png])
        .quality(Quality::Lossless);
    let with_ext_recipe = no_ext_recipe.clone().with_extend(Some(ext_recipe));
    assert_ne!(no_ext_recipe.hash(), with_ext_recipe.hash());

    let engine_1 = Engine::new(Threads::ONE).unwrap();
    let engine_4 = Engine::new(Threads::Count(std::num::NonZeroUsize::new(4).unwrap())).unwrap();

    let out_1 = engine_1
        .run(Source::bytes(&png, ImageFormat::Png), &recipe)
        .unwrap();
    let out_4 = engine_4
        .run(Source::bytes(&png, ImageFormat::Png), &recipe)
        .unwrap();

    assert_eq!(out_1.report.decoder_requests, 1);
    assert_eq!(out_1.targets.len(), 4);
    assert_eq!(out_4.targets.len(), 4);

    // Parallel vs single-threaded byte-identity for every target!
    for (a, b) in out_1.targets.iter().zip(&out_4.targets) {
        assert_eq!((a.width, a.height), (b.width, b.height));
        assert_eq!(a.bytes, b.bytes);
    }

    // Check dimensions & reports of each target:
    // Inner 8x6:
    // - Target 0 (PNG, ext_recipe 2,3,4,1) -> 12x12
    // - Target 1 (WebP, ext_recipe 2,3,4,1) -> 12x12
    // - Target 2 (PNG, ext_variant uniform 2) -> 12x10
    // - Target 3 (PNG, zero override) -> 8x6
    assert_eq!((out_1.targets[0].width, out_1.targets[0].height), (12, 12));
    assert_eq!(out_1.targets[0].report.extend, Some(ext_recipe));
    assert_eq!((out_1.targets[1].width, out_1.targets[1].height), (12, 12));
    assert_eq!(out_1.targets[1].report.extend, Some(ext_recipe));
    assert_eq!((out_1.targets[2].width, out_1.targets[2].height), (12, 10));
    assert_eq!(out_1.targets[2].report.extend, Some(ext_variant));
    assert_eq!((out_1.targets[3].width, out_1.targets[3].height), (8, 6));
    assert_eq!(out_1.targets[3].report.extend, None);

    // Verify exact byte-parity with standalone `transcode` (sequential and 4-thread)!
    let standalone_png = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 6,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_extend(Some(ext_recipe))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let standalone_png_4 = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 6,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_extend(Some(ext_recipe))
        .with_transform_threads(Threads::Count(std::num::NonZeroUsize::new(4).unwrap())),
    )
    .unwrap();
    assert_eq!(standalone_png.bytes, standalone_png_4.bytes);
    assert_eq!(out_1.targets[0].bytes, standalone_png.bytes);

    let standalone_webp = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 6,
        })
        .with_output(OutputSettings::WebP(WebpOptions::Lossless(
            WebpLossless::new(2),
        )))
        .with_extend(Some(ext_recipe))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!(out_1.targets[1].bytes, standalone_webp.bytes);

    let standalone_edge = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 6,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_extend(Some(ext_variant))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!(out_1.targets[2].bytes, standalone_edge.bytes);
}

/// End-to-end CLI test for `--extend=` and `--extend-background=`.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn cli_extend_and_extend_background_flags_end_to_end() {
    use std::fs;

    let tmp_dir =
        std::env::temp_dir().join(format!("ferrisma-extend-cli-test-{}", std::process::id()));
    let _ = fs::create_dir_all(&tmp_dir);
    let in_path = tmp_dir.join("in.png");
    let out_path = tmp_dir.join("out.png");

    let rgb = [10_u8, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120];
    let png = build_srgb_png(2, 2, 2, &rgb);
    fs::write(&in_path, &png).unwrap();

    let args = vec![
        "ferrisma".to_owned(),
        in_path.to_string_lossy().into_owned(),
        out_path.to_string_lossy().into_owned(),
        "2".to_owned(),
        "2".to_owned(),
        "--extend=1,2,3,4".to_owned(),
        "--extend-background=#112233cc".to_owned(),
    ];
    let code = ferrisma::cli::run(&args, None).unwrap();
    assert_eq!(code, std::process::ExitCode::SUCCESS);

    let out_bytes = fs::read(&out_path).unwrap();
    let decoded = decode_rgba8(&out_bytes, ImageFormat::Png, 8, 6);
    assert_eq!(&decoded[0..4], &[0x11, 0x22, 0x33, 0xcc]);
    assert_eq!(&decoded[(8 + 4) * 4..(8 + 4) * 4 + 4], &[10, 20, 30, 255]);

    let _ = fs::remove_dir_all(&tmp_dir);
}

/// P1 regression: huge horizontal padding + tight managed budget targeting PNG
/// fails closed with `ResourceExhausted` via `ExtendStream` budget admission
/// BEFORE `PngSink` / `ferrisma-png` allocates extended-width scanlines.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn png_huge_extend_tight_budget_refuses_before_encoder_init() {
    let png = build_srgb_png(
        2,
        2,
        2,
        &[10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120],
    );
    // 200,000,002 px wide -> 800 MB per RGBA8 row; must fail on the 64 KiB
    // budget BEFORE `ferrisma-png` allocates 4 × 600 MB scanlines!
    let huge = ExtendOptions::new(0, 100_000_000, 0, 100_000_000)
        .with_background(ExtendBackground::black());

    // First verify our 1-byte `max_output_bytes` sentinel deterministically
    // produces `OutputLimitExceeded` as soon as `open_output_sink` runs
    // (writing the PNG signature / IHDR chunk).
    let sentinel_err = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 2,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_extend(Some(ExtendOptions::uniform(2)))
        .with_max_output_bytes(1)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap_err();
    assert_eq!(
        sentinel_err.kind(),
        ProcessingErrorKind::OutputLimitExceeded
    );

    // With both a tight managed budget AND the 1-byte output limit,
    // `ExtendStream::new` runs BEFORE `open_output_sink`, so we MUST get
    // `ResourceExhausted` rather than `OutputLimitExceeded`!
    for max_output_bytes in [usize::MAX, 1] {
        let err = transcode(
            &png,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 2,
                height: 2,
            })
            .with_output(OutputSettings::default_for(OutputFormat::Png))
            .with_extend(Some(huge))
            .with_max_output_bytes(max_output_bytes)
            .with_max_managed_bytes(64 * 1024)
            .with_transform_threads(Threads::ONE),
        )
        .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);
    }

    // Same via `Recipe` (both default output limit and 1-byte sentinel):
    // rejected during planning BEFORE decoding or opening `PngSink`!
    let engine = Engine::new(Threads::ONE).unwrap();
    for max_output_bytes in [64 * 1024 * 1024, 1] {
        let recipe = Recipe::new()
            .variant(RecipeCrop::full())
            .widths([2])
            .formats([OutputFormat::Png])
            .with_extend(Some(huge))
            .with_limits(
                ferrisma::recipe::RecipeLimits::default()
                    .with_max_output_pixels(u64::MAX)
                    .with_max_output_bytes(max_output_bytes)
                    .with_max_managed_bytes(64 * 1024),
            );
        let err = engine
            .run(Source::bytes(&png, ImageFormat::Png), &recipe)
            .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);
    }
}

/// P2 regression: multi-target recipes reject known encoder dimension limits
/// (WebP 16,383-pixel cap, AVIF 65,536-pixel cap) and unavoidable minimum
/// target budgets during planning BEFORE decoding any pixels.
#[cfg(all(feature = "png-read", feature = "png-write", feature = "webp-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn multi_target_recipe_rejects_exceeded_encoder_dimension_and_unavoidable_budget_before_decoding() {
    // Valid 4x4 sRGB PNG header with intentionally corrupted IDAT payload:
    // header open succeeds, while any pixel decode fails with `MalformedInput`.
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&4_u32.to_be_bytes());
    ihdr.extend_from_slice(&4_u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut corrupt_idat_png = Vec::new();
    corrupt_idat_png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    corrupt_idat_png.extend_from_slice(&png_chunk(*b"IHDR", &ihdr));
    corrupt_idat_png.extend_from_slice(&png_chunk(*b"sRGB", &[0]));
    corrupt_idat_png.extend_from_slice(&png_chunk(*b"IDAT", b"not-valid-zlib"));
    corrupt_idat_png.extend_from_slice(&png_chunk(*b"IEND", &[]));

    let engine = Engine::new(Threads::ONE).unwrap();
    let multi_engine =
        Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();

    // 1. 1x1 target + 16,383 right padding = 16,384x1 (> WebP 16,383 limit).
    //    Must fail with `InvalidOptions` (NOT `MalformedInput` from decoding!).
    let dim_recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([1])
        .formats([OutputFormat::Png, OutputFormat::WebP])
        .with_extend(Some(ExtendOptions::new(0, 16_383, 0, 0)));
    let err = engine
        .run(
            Source::bytes(&corrupt_idat_png, ImageFormat::Png),
            &dim_recipe,
        )
        .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);

    // Multi-item multi-worker `run_batch` exercises the real batch scheduler.
    let batch_res = multi_engine.run_batch(&[
        ferrisma::recipe::RecipeBatchItem::new(
            Source::bytes(&corrupt_idat_png, ImageFormat::Png),
            &dim_recipe,
        ),
        ferrisma::recipe::RecipeBatchItem::new(
            Source::bytes(&corrupt_idat_png, ImageFormat::Png),
            &dim_recipe,
        ),
    ]);
    assert_eq!(batch_res.len(), 2);
    for item in &batch_res {
        assert_eq!(
            item.as_ref().unwrap_err().kind(),
            ProcessingErrorKind::InvalidOptions
        );
    }

    // 2. 1x1 target + 65,536 right/bottom padding = 65,537x1 and 1x65,537
    //    (> AVIF/libaom 65,536 limit). Must fail with `InvalidOptions` (NOT
    //    `MalformedInput` from decoding!) across standalone `transcode`,
    //    `Engine::run`, and multi-item `Engine::run_batch`.
    #[cfg(feature = "avif-write")]
    {
        for ext in [
            ExtendOptions::new(0, 65_536, 0, 0),
            ExtendOptions::new(0, 0, 65_536, 0),
        ] {
            let err = transcode(
                &corrupt_idat_png,
                ImageFormat::Png,
                &TransformOptions::new(OutputGeometry::Exact {
                    width: 1,
                    height: 1,
                })
                .with_output(OutputSettings::default_for(OutputFormat::Avif))
                .with_extend(Some(ext))
                .with_transform_threads(Threads::ONE),
            )
            .unwrap_err();
            assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);
        }

        let avif_dim_recipe = Recipe::new()
            .variant(RecipeCrop::full())
            .widths([1])
            .formats([OutputFormat::Png, OutputFormat::Avif])
            .with_extend(Some(ExtendOptions::new(0, 65_536, 0, 0)));
        let err = engine
            .run(
                Source::bytes(&corrupt_idat_png, ImageFormat::Png),
                &avif_dim_recipe,
            )
            .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);

        let batch_res = multi_engine.run_batch(&[
            ferrisma::recipe::RecipeBatchItem::new(
                Source::bytes(&corrupt_idat_png, ImageFormat::Png),
                &avif_dim_recipe,
            ),
            ferrisma::recipe::RecipeBatchItem::new(
                Source::bytes(&corrupt_idat_png, ImageFormat::Png),
                &avif_dim_recipe,
            ),
        ]);
        assert_eq!(batch_res.len(), 2);
        for item in &batch_res {
            assert_eq!(
                item.as_ref().unwrap_err().kind(),
                ProcessingErrorKind::InvalidOptions
            );
        }
    }

    // 3. Unavoidable minimum extension-row budget exceeds `max_managed_bytes`.
    //    Must fail with `ResourceExhausted` (NOT `MalformedInput` from decoding!).
    let budget_recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([1])
        .formats([OutputFormat::Png, OutputFormat::Png])
        .with_extend(Some(ExtendOptions::new(0, 100_000, 0, 0)))
        .with_limits(
            ferrisma::recipe::RecipeLimits::default()
                .with_max_output_pixels(1_000_000)
                .with_max_managed_bytes(64 * 1024),
        );
    let err = engine
        .run(
            Source::bytes(&corrupt_idat_png, ImageFormat::Png),
            &budget_recipe,
        )
        .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);

    let batch_res = multi_engine.run_batch(&[
        ferrisma::recipe::RecipeBatchItem::new(
            Source::bytes(&corrupt_idat_png, ImageFormat::Png),
            &budget_recipe,
        ),
        ferrisma::recipe::RecipeBatchItem::new(
            Source::bytes(&corrupt_idat_png, ImageFormat::Png),
            &budget_recipe,
        ),
    ]);
    assert_eq!(batch_res.len(), 2);
    for item in &batch_res {
        assert_eq!(
            item.as_ref().unwrap_err().kind(),
            ProcessingErrorKind::ResourceExhausted
        );
    }
}

/// P2 regression: tight-budget recipes schedule geometry groups by extended
/// sink reservation rather than inner dimensions in both `Engine::run` and
/// `Engine::run_batch` (including multi-worker reduction).
#[cfg(all(feature = "png-read", feature = "png-write", feature = "webp-write"))]
#[test]
fn tight_budget_recipe_schedules_heavy_padded_group_last_in_run_and_batch() {
    use ferrisma::pipeline::{WebpLossless, WebpOptions};

    // 512x512 RGB8 source (`CachedRegion` = 768 KiB) under a 4.5 MiB budget:
    // - Variant 0: 64x64 shared PNG + lossless WebP padded 480px -> 1024x1024
    //   (lossless WebP ARGB frame = 4.0 MiB; fits ONLY if `CachedRegion` drops first!)
    // - Variant 1: 128x128 unpadded PNG (larger inner pixels, 0 B sink frame;
    //   MUST run first so Variant 0 runs last and releases `CachedRegion`!).
    let mut rgb = Vec::with_capacity(512 * 512 * 3);
    for y in 0..512_u32 {
        for x in 0..512_u32 {
            rgb.push(u8::try_from((x ^ y) & 0xff).unwrap());
            rgb.push(u8::try_from((x.wrapping_mul(3) + y) & 0xff).unwrap());
            rgb.push(u8::try_from(y.wrapping_mul(5) & 0xff).unwrap());
        }
    }
    let png = build_srgb_png(512, 512, 2, &rgb);
    let budget_bytes = 4_718_592; // 4.5 MiB

    let recipe = Recipe::new()
        .with_webp_options(WebpOptions::Lossless(WebpLossless::new(0)))
        .with_limits(ferrisma::recipe::RecipeLimits::default().with_max_managed_bytes(budget_bytes))
        .with_variant(
            Variant::new(RecipeCrop::full())
                .with_widths([64])
                .with_formats([OutputFormat::Png, OutputFormat::WebP])
                .with_quality(Quality::Lossless)
                .with_extend(Some(
                    ExtendOptions::uniform(480).with_background(ExtendBackground::black()),
                )),
        )
        .with_variant(
            Variant::new(RecipeCrop::full())
                .with_widths([128])
                .with_formats([OutputFormat::Png])
                .with_quality(Quality::Lossless),
        );

    for threads in [
        Threads::ONE,
        Threads::Count(std::num::NonZeroUsize::new(4).unwrap()),
    ] {
        let engine = Engine::new(threads).unwrap();

        let run_out = engine
            .run(Source::bytes(&png, ImageFormat::Png), &recipe)
            .unwrap();
        assert_eq!(run_out.report.decoder_requests, 1);
        assert!(run_out.report.peak_managed_bytes <= budget_bytes);
        assert_eq!(run_out.targets.len(), 3);
        assert_eq!(
            (run_out.targets[0].width, run_out.targets[0].height),
            (1024, 1024)
        );
        assert_eq!(
            (run_out.targets[1].width, run_out.targets[1].height),
            (1024, 1024)
        );
        assert_eq!(
            (run_out.targets[2].width, run_out.targets[2].height),
            (128, 128)
        );

        // Submit 2 items so `run_batch` exercises the batch scheduler rather
        // than short-circuiting through `run_recipe_inner`.
        let batch_out = engine.run_batch(&[
            ferrisma::recipe::RecipeBatchItem::new(Source::bytes(&png, ImageFormat::Png), &recipe),
            ferrisma::recipe::RecipeBatchItem::new(Source::bytes(&png, ImageFormat::Png), &recipe),
        ]);
        assert_eq!(batch_out.len(), 2);
        for res in &batch_out {
            let item = res.as_ref().unwrap();
            assert_eq!(item.report.decoder_requests, 1);
            assert!(item.report.peak_managed_bytes <= budget_bytes);
            assert_eq!(
                (item.targets[0].width, item.targets[0].height),
                (1024, 1024)
            );
            assert_eq!(
                (item.targets[1].width, item.targets[1].height),
                (1024, 1024)
            );
            assert_eq!((item.targets[2].width, item.targets[2].height), (128, 128));
        }
    }
}

/// P2 regression: shared-intermediate `Recipe` execution (`U8`, `U16`, and
/// `LinearF32` mixed-depth) attributes extend padding vs encoder row-intake
/// timings without double-counting `sink_time`, and matches standalone
/// `transcode` byte-for-byte.
#[cfg(all(feature = "png-read", feature = "png-write", feature = "webp-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn shared_recipe_extend_does_not_double_count_encoder_intake_timings() {
    use ferrisma::pipeline::{
        BitDepth, EncodeError, EncodeRequest, EncodedImage, EncoderBackend, PngCompression,
        PngOptions, RowEncoder, WebpLossless, WebpOptions, transcode_with,
    };
    use ferrisma::recipe::EncoderOverrides;
    use std::time::Duration;

    struct SlowRowBackend(Duration);
    struct SlowRows(Duration);
    impl EncoderBackend for SlowRowBackend {
        fn format(&self) -> OutputFormat {
            OutputFormat::WebP
        }
        fn name(&self) -> &'static str {
            "test-slow-row-intake"
        }
        fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
            Ok(Box::new(SlowRows(self.0)))
        }
    }
    impl RowEncoder for SlowRows {
        fn write_row(&mut self, _: u32, _: &[u8]) -> Result<(), EncodeError> {
            std::thread::sleep(self.0);
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
            Ok(EncodedImage::new(OutputFormat::WebP, Vec::new(), 0, false))
        }
    }

    let mut samples = Vec::with_capacity(16 * 16 * 3);
    let mut rng16 = 0x9e37_79b9_u32;
    for _ in 0..(16 * 16 * 3) {
        rng16 = rng16.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        samples.push(u16::try_from(rng16 >> 16).unwrap());
    }
    let png16 = build_16bit_png(16, 16, 2, None, &samples);
    let ext = ExtendOptions::new(64, 64, 64, 64).with_background(ExtendBackground::Edge);

    // 1. Direct `transcode_with` timing proof with a slow `RowEncoder` (5 ms per
    //    row across 8 rows = 40 ms of encoder intake): `encode` absorbs the
    //    row-intake time, `transform` stays far smaller, and
    //    `transform + encode <= total`.
    let slow_src = build_srgb_png(
        2,
        2,
        2,
        &[10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120],
    );
    let slow_out = transcode_with(
        &slow_src,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 2,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_extend(Some(ExtendOptions::new(3, 1, 3, 1)))
        .with_transform_threads(Threads::ONE),
        &SlowRowBackend(Duration::from_millis(5)),
    )
    .unwrap();
    let st = &slow_out.report.timings;
    assert!(
        st.encode >= Duration::from_millis(35),
        "expected >= 35ms encode intake, got {:?}",
        st.encode
    );
    assert!(
        st.transform < Duration::from_millis(20),
        "transform should exclude slow RowEncoder intake, got {:?}",
        st.transform
    );
    assert!(
        st.transform + st.encode <= st.total,
        "transform ({:?}) + encode ({:?}) > total ({:?})",
        st.transform,
        st.encode,
        st.total
    );

    // 2. Shared-intermediate `LinearF32` (16-bit PNG Best + 8-bit WebP):
    //    Both targets share the same `meta.transform_time` `M`. Since
    //    `t_png.total >= Q_png + E_png` and `t_webp.transform = M + Q_webp >= M`,
    //    `t_png.transform + t_png.encode <= t_png.total + t_webp.transform` holds
    //    strictly and fails immediately if streaming PNG `sink_time` is
    //    double-counted in `quantize_time`.
    let recipe = Recipe::new()
        .with_extend(Some(ext))
        .with_encoder_overrides(
            EncoderOverrides::default()
                .with_png(
                    PngOptions::default()
                        .with_depth(BitDepth::Exact(16))
                        .with_compression(PngCompression::Best),
                )
                .with_webp(WebpOptions::Lossless(WebpLossless::new(2))),
        )
        .variant(RecipeCrop::full())
        .widths([8])
        .formats([OutputFormat::Png, OutputFormat::WebP])
        .quality(Quality::Lossless);

    let engine = Engine::new(Threads::ONE).unwrap();
    let out = engine
        .run(Source::bytes(&png16, ImageFormat::Png), &recipe)
        .unwrap();
    assert_eq!(out.report.shared_intermediates_materialized, 1);
    assert_eq!(out.report.shared_intermediate_reuses, 1);

    let t0 = &out.targets[0].report.timings;
    let t1 = &out.targets[1].report.timings;
    assert!(
        t0.encode <= t0.total,
        "t0 encode={:?} > total={:?}",
        t0.encode,
        t0.total
    );
    assert!(
        t1.encode <= t1.total,
        "t1 encode={:?} > total={:?}",
        t1.encode,
        t1.total
    );
    assert!(
        t0.transform + t0.encode <= t0.total + t1.transform,
        "LinearF32 PNG double-counted sink_time: transform={:?}, encode={:?}, total={:?}, sibling_transform={:?}",
        t0.transform,
        t0.encode,
        t0.total,
        t1.transform
    );
    assert!(
        t1.transform + t1.encode <= t1.total + t0.transform,
        "LinearF32 WebP double-counted sink_time: transform={:?}, encode={:?}, total={:?}, sibling_transform={:?}",
        t1.transform,
        t1.encode,
        t1.total,
        t0.transform
    );

    let standalone_png16 = transcode(
        &png16,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default()
                .with_depth(BitDepth::Exact(16))
                .with_compression(PngCompression::Best),
        ))
        .with_extend(Some(ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!(out.targets[0].bytes, standalone_png16.bytes);

    let standalone_webp = transcode(
        &png16,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::WebP(WebpOptions::Lossless(
            WebpLossless::new(2),
        )))
        .with_extend(Some(ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!(out.targets[1].bytes, standalone_webp.bytes);

    // 3. Shared-intermediate `U8` (8-bit PNG Best + 8-bit WebP) with a noisy
    //    `Edge`-extended frame so streaming PNG `write_row` zlib work is large
    //    and would decisively violate the attribution invariant if double-counted.
    let mut noisy_rgb = Vec::with_capacity(16 * 16 * 3);
    let mut state = 0x1234_5678_u32;
    for _ in 0..(16 * 16 * 3) {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        noisy_rgb.push(u8::try_from((state >> 24) & 0xff).unwrap());
    }
    let noisy_png = build_srgb_png(16, 16, 2, &noisy_rgb);
    let edge_ext = ExtendOptions::uniform(128).with_background(ExtendBackground::Edge);
    let u8_recipe = Recipe::new()
        .with_extend(Some(edge_ext))
        .with_encoder_overrides(
            EncoderOverrides::default()
                .with_png(PngOptions::default().with_compression(PngCompression::Best))
                .with_webp(WebpOptions::Lossless(WebpLossless::new(0))),
        )
        .variant(RecipeCrop::full())
        .widths([8])
        .formats([OutputFormat::Png, OutputFormat::WebP])
        .quality(Quality::Lossless);
    let u8_out = engine
        .run(Source::bytes(&noisy_png, ImageFormat::Png), &u8_recipe)
        .unwrap();
    assert_eq!(u8_out.report.shared_intermediates_materialized, 1);
    assert_eq!(u8_out.report.shared_intermediate_reuses, 1);
    let u8_t0 = &u8_out.targets[0].report.timings;
    let u8_t1 = &u8_out.targets[1].report.timings;
    assert!(u8_t0.encode <= u8_t0.total);
    assert!(u8_t1.encode <= u8_t1.total);
    assert!(
        u8_t0.transform + u8_t0.encode <= u8_t0.total + u8_t1.transform,
        "U8 PNG double-counted sink_time: transform={:?}, encode={:?}, total={:?}, sibling_transform={:?}",
        u8_t0.transform,
        u8_t0.encode,
        u8_t0.total,
        u8_t1.transform
    );
    assert!(
        u8_t1.transform + u8_t1.encode <= u8_t1.total + u8_t0.transform,
        "U8 WebP double-counted sink_time: transform={:?}, encode={:?}, total={:?}, sibling_transform={:?}",
        u8_t1.transform,
        u8_t1.encode,
        u8_t1.total,
        u8_t0.transform
    );
    let standalone_u8_png = transcode(
        &noisy_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_compression(PngCompression::Best),
        ))
        .with_extend(Some(edge_ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!(u8_out.targets[0].bytes, standalone_u8_png.bytes);

    // 4. Shared-intermediate `U16` (16-bit PNG Best + 16-bit JXL).
    #[cfg(feature = "jpeg-xl-write")]
    {
        use ferrisma::pipeline::{JpegXlLossless, JpegXlOptions};
        let u16_recipe = Recipe::new()
            .with_extend(Some(ext))
            .with_encoder_overrides(
                EncoderOverrides::default()
                    .with_png(
                        PngOptions::default()
                            .with_depth(BitDepth::Exact(16))
                            .with_compression(PngCompression::Best),
                    )
                    .with_jpeg_xl(JpegXlOptions::Lossless(
                        JpegXlLossless::default().with_depth(BitDepth::Exact(16)),
                    )),
            )
            .variant(RecipeCrop::full())
            .widths([8])
            .formats([OutputFormat::Png, OutputFormat::JpegXl])
            .quality(Quality::Lossless);
        let u16_out = engine
            .run(Source::bytes(&png16, ImageFormat::Png), &u16_recipe)
            .unwrap();
        assert_eq!(u16_out.report.shared_intermediates_materialized, 1);
        assert_eq!(u16_out.report.shared_intermediate_reuses, 1);
        assert_eq!(u16_out.targets[0].bytes, standalone_png16.bytes);
        let u16_t0 = &u16_out.targets[0].report.timings;
        let u16_t1 = &u16_out.targets[1].report.timings;
        assert!(u16_t0.encode <= u16_t0.total);
        assert!(u16_t1.encode <= u16_t1.total);
        assert!(
            u16_t0.transform + u16_t0.encode <= u16_t0.total + u16_t1.transform,
            "U16 PNG double-counted sink_time: transform={:?}, encode={:?}, total={:?}, sibling_transform={:?}",
            u16_t0.transform,
            u16_t0.encode,
            u16_t0.total,
            u16_t1.transform
        );
        assert!(
            u16_t1.transform + u16_t1.encode <= u16_t1.total + u16_t0.transform,
            "U16 JXL double-counted sink_time: transform={:?}, encode={:?}, total={:?}, sibling_transform={:?}",
            u16_t1.transform,
            u16_t1.encode,
            u16_t1.total,
            u16_t0.transform
        );
    }
}

/// P3 expanded edge-case coverage: 1x1 `Edge` + `Solid`, `GrayAlpha`,
/// `F64Reference` parity, HLG HDR (`Preserve` + `ToneMapToSdr`), and
/// cooperative `CancellationToken` cancellation during border emission.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn edge_cases_1x1_gray_alpha_f64_hlg_hdr_and_cancellation() {
    use ferrisma::pipeline::{
        BitDepth, CancellationToken, EncodeError, EncodeRequest, EncodedImage, EncoderBackend,
        HdrPolicy, HdrToneMapOptions, PngOptions, RowEncoder, WorkingPrecision, transcode_with,
    };
    use std::sync::Mutex;

    struct CaptureHlg16(Mutex<Vec<u16>>);
    struct CaptureHlg16Rows<'a>(&'a Mutex<Vec<u16>>);
    impl EncoderBackend for CaptureHlg16 {
        fn format(&self) -> OutputFormat {
            OutputFormat::Png
        }
        fn name(&self) -> &'static str {
            "test-capture-hlg16"
        }
        fn row_depths(&self) -> &'static [u8] {
            &[8, 16]
        }
        fn supports_hdr_output(&self) -> bool {
            true
        }
        fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
            self.0.lock().unwrap().clear();
            Ok(Box::new(CaptureHlg16Rows(&self.0)))
        }
    }
    impl RowEncoder for CaptureHlg16Rows<'_> {
        fn write_row(&mut self, _: u32, _: &[u8]) -> Result<(), EncodeError> {
            unreachable!()
        }
        fn write_row_u16(&mut self, _: u32, rgba: &[u16]) -> Result<(), EncodeError> {
            self.0.lock().unwrap().extend_from_slice(rgba);
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
            Ok(EncodedImage::new(OutputFormat::Png, Vec::new(), 0, false))
        }
    }

    struct CancelOnRow {
        token: CancellationToken,
        trigger_y: u32,
    }
    struct CancelRows {
        token: CancellationToken,
        trigger_y: u32,
    }
    impl EncoderBackend for CancelOnRow {
        fn format(&self) -> OutputFormat {
            OutputFormat::WebP
        }
        fn name(&self) -> &'static str {
            "test-cancel-on-row"
        }
        fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
            Ok(Box::new(CancelRows {
                token: self.token.clone(),
                trigger_y: self.trigger_y,
            }))
        }
    }
    impl RowEncoder for CancelRows {
        fn write_row(&mut self, y: u32, _: &[u8]) -> Result<(), EncodeError> {
            if y == self.trigger_y {
                self.token.cancel();
            }
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
            Ok(EncodedImage::new(OutputFormat::WebP, Vec::new(), 0, false))
        }
    }

    // 1. 1x1 image with asymmetric `Edge` and `Solid`.
    let one_px = build_srgb_png(1, 1, 6, &[42, 84, 126, 200]);
    let ext_edge = ExtendOptions::new(2, 3, 1, 2).with_background(ExtendBackground::Edge);
    let out_1x1_edge = transcode(
        &one_px,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 1,
            height: 1,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_extend(Some(ext_edge))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!((out_1x1_edge.width, out_1x1_edge.height), (6, 4));
    let px_1x1 = decode_rgba8(&out_1x1_edge.bytes, ImageFormat::Png, 6, 4);
    for px in px_1x1.as_chunks::<4>().0 {
        assert_eq!(px, &[42, 84, 126, 200]);
    }

    let ext_solid = ExtendOptions::new(1, 2, 1, 1).with_background(ExtendBackground::rgb(9, 8, 7));
    let out_1x1_solid = transcode(
        &one_px,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 1,
            height: 1,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_extend(Some(ext_solid))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!((out_1x1_solid.width, out_1x1_solid.height), (4, 3));
    let px_1x1_solid = decode_rgba8(&out_1x1_solid.bytes, ImageFormat::Png, 4, 3);
    for y in 0..3_usize {
        for x in 0..4_usize {
            let idx = (y * 4 + x) * 4;
            if x == 1 && y == 1 {
                assert_eq!(&px_1x1_solid[idx..idx + 4], &[42, 84, 126, 200]);
            } else {
                assert_eq!(&px_1x1_solid[idx..idx + 4], &[9, 8, 7, 255]);
            }
        }
    }

    // 2. GrayAlpha (`color_type = 4`) with chromatic Solid and Edge.
    let ga_png = build_srgb_png(2, 1, 4, &[50, 120, 200, 255]);
    let ga_edge = transcode(
        &ga_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 1,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_extend(Some(
            ExtendOptions::new(1, 1, 1, 1).with_background(ExtendBackground::Edge),
        ))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let ga_px = decode_rgba8(&ga_edge.bytes, ImageFormat::Png, 4, 3);
    assert_eq!(&ga_px[0..4], &[50, 50, 50, 120]);
    assert_eq!(&ga_px[3 * 4..4 * 4], &[200, 200, 200, 255]);

    let ga_chrom = transcode(
        &ga_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 1,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_extend(Some(
            ExtendOptions::uniform(1).with_background(ExtendBackground::rgba(255, 10, 20, 90)),
        ))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let ga_chrom_px = decode_rgba8(&ga_chrom.bytes, ImageFormat::Png, 4, 3);
    assert_eq!(&ga_chrom_px[0..4], &[255, 10, 20, 90]);
    assert_eq!(
        &ga_chrom_px[(4 + 1) * 4..(4 + 1) * 4 + 4],
        &[50, 50, 50, 120]
    );

    // 3. `WorkingPrecision::F64Reference` matches `F32` on padded resized output.
    let grad: Vec<u8> = (0..8 * 8 * 3)
        .map(|i| u8::try_from((i * 7) % 256).unwrap())
        .collect();
    let grad_png = build_srgb_png(8, 8, 2, &grad);
    let pad = ExtendOptions::new(2, 3, 1, 4).with_background(ExtendBackground::rgb(11, 22, 33));
    let f32_out = transcode(
        &grad_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_extend(Some(pad))
        .with_precision(WorkingPrecision::F32)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let f64_out = transcode(
        &grad_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_extend(Some(pad))
        .with_precision(WorkingPrecision::F64Reference)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!((f64_out.width, f64_out.height), (11, 7));
    let f32_px = decode_rgba8(&f32_out.bytes, ImageFormat::Png, 11, 7);
    let f64_px = decode_rgba8(&f64_out.bytes, ImageFormat::Png, 11, 7);
    for (a, b) in f32_px.iter().zip(&f64_px) {
        assert!(a.abs_diff(*b) <= 1, "F32 vs F64Reference delta > 1");
    }
    assert_eq!(&f64_px[0..4], &[11, 22, 33, 255]);

    // 4. HLG HDR (`cICP = [9, 18, 0, 1]`): Preserve+Edge succeeds, Preserve+Solid refuses,
    //    ToneMapToSdr+Solid succeeds.
    let hlg_samples: Vec<u16> = vec![
        10000, 20000, 30000, 40000, 50000, 60000, // row 0
        14000, 24000, 34000, 44000, 54000, 58000, // row 1
    ];
    let hlg_png = build_16bit_png(2, 2, 2, Some([9, 18, 0, 1]), &hlg_samples);

    let hlg_edge_out = transcode(
        &hlg_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 2,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(16)),
        ))
        .with_hdr_policy(HdrPolicy::Preserve)
        .with_extend(Some(
            ExtendOptions::uniform(1).with_background(ExtendBackground::Edge),
        ))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!((hlg_edge_out.width, hlg_edge_out.height), (4, 4));
    let cap_hlg = CaptureHlg16(Mutex::new(Vec::new()));
    transcode_with(
        &hlg_edge_out.bytes,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(16)),
        ))
        .with_hdr_policy(HdrPolicy::Preserve)
        .with_transform_threads(Threads::ONE),
        &cap_hlg,
    )
    .unwrap();
    let hlg_px = cap_hlg.0.into_inner().unwrap();
    assert_eq!(&hlg_px[0..4], &hlg_px[(4 + 1) * 4..(4 + 1) * 4 + 4]);

    let hlg_solid_err = transcode(
        &hlg_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 2,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(16)),
        ))
        .with_hdr_policy(HdrPolicy::Preserve)
        .with_extend(Some(
            ExtendOptions::uniform(1).with_background(ExtendBackground::black()),
        ))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap_err();
    assert_eq!(hlg_solid_err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(
        hlg_solid_err.refusal_reason(),
        Some(RefusalReason::HdrTransfer)
    );

    let hlg_tm = transcode(
        &hlg_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 2,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(8)),
        ))
        .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
        .with_extend(Some(
            ExtendOptions::uniform(1).with_background(ExtendBackground::rgb(5, 10, 15)),
        ))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let hlg_tm_px = decode_rgba8(&hlg_tm.bytes, ImageFormat::Png, 4, 4);
    assert_eq!(&hlg_tm_px[0..4], &[5, 10, 15, 255]);

    // 5. Cooperative cancellation mid-padding (`top` / `bottom` border emission).
    // Trigger cancellation inside the bottom padding region (y = 5 of 0..10).
    let token = CancellationToken::new();
    let cancel_backend = CancelOnRow {
        token: token.clone(),
        trigger_y: 5,
    };
    let cancel_err = transcode_with(
        &one_px,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 1,
            height: 1,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_extend(Some(
            ExtendOptions::new(2, 0, 7, 0).with_background(ExtendBackground::black()),
        ))
        .with_cancellation_token(Some(token))
        .with_transform_threads(Threads::ONE),
        &cancel_backend,
    )
    .unwrap_err();
    assert_eq!(cancel_err.kind(), ProcessingErrorKind::Cancelled);
}

/// Regression test for ADR-0057 (`composite`) + ADR-0056 (`extend`):
/// compositing executes on the inner canvas before quantization while
/// `ExtendStream` pads after quantization, so overlays anchor strictly to the
/// inner canvas, `Solid` borders stay exact padding with zero overlay bleed,
/// `Edge` borders replicate the composited inner boundary, and `Recipe`
/// targets share the composited inner intermediate cleanly.
#[cfg(all(feature = "png-read", feature = "png-write", feature = "webp-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn composite_and_extend_interact_cleanly_in_transcode_and_recipe() {
    use ferrisma::pipeline::{
        CompositeGravity, CompositeLayer, CompositeSource, WebpLossless, WebpOptions,
    };

    // 4x4 solid dark-blue base canvas + 2x2 opaque bright-red overlay anchored
    // at BottomRight of the 4x4 inner canvas (occupies inner x=2..4, y=2..4).
    let base_rgb: Vec<u8> = [20_u8, 40, 120].repeat(4 * 4);
    let base_png = build_srgb_png(4, 4, 2, &base_rgb);
    let overlay_rgba: Vec<u8> = [240_u8, 10, 20, 255].repeat(2 * 2);
    let overlay_png = build_srgb_png(2, 2, 6, &overlay_rgba);

    let layer = CompositeLayer::new(CompositeSource::bytes(overlay_png, ImageFormat::Png))
        .with_gravity(CompositeGravity::BottomRight);
    let solid_bg = ExtendBackground::rgb(15, 200, 90);
    let solid_ext = ExtendOptions::new(2, 3, 1, 2).with_background(solid_bg);

    // 1. Standalone `transcode` (sequential & parallel parity) with Solid padding.
    let seq = transcode(
        &base_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_composite(layer.clone())
        .with_extend(Some(solid_ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let par = transcode(
        &base_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_composite(layer.clone())
        .with_extend(Some(solid_ext))
        .with_transform_threads(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())),
    )
    .unwrap();
    assert_eq!(seq.bytes, par.bytes);
    assert_eq!((seq.width, seq.height), (9, 7));
    assert_eq!(seq.report.composite_layers, 1);
    assert_eq!(seq.report.overlay_decoder_requests, 1);
    assert!(seq.report.overlay_buffer_bytes > 0);
    assert_eq!(seq.report.extend, Some(solid_ext));

    // Verify every single pixel of the 9x7 extended canvas:
    // - Border outside x in 2..6, y in 2..6 must be exact pure Solid padding
    // - Inner top-left / non-overlay region must be exact base color
    // - Inner bottom-right (x in 4..6, y in 4..6) must be exact overlay color
    let px = decode_rgba8(&seq.bytes, ImageFormat::Png, 9, 7);
    for y in 0..7_usize {
        for x in 0..9_usize {
            let idx = (y * 9 + x) * 4;
            let got = &px[idx..idx + 4];
            let expected: &[u8] = if !(2..6).contains(&x) || !(2..6).contains(&y) {
                &[15, 200, 90, 255]
            } else if x >= 4 && y >= 4 {
                &[240, 10, 20, 255]
            } else {
                &[20, 40, 120, 255]
            };
            assert_eq!(got, expected, "mismatch at ({x}, {y})");
        }
    }

    // 2. Edge padding replicates the composited inner pixels (so the bottom-right
    //    corner replicates the red overlay, while the top-left replicates base blue).
    let edge_ext = ExtendOptions::new(1, 2, 2, 1).with_background(ExtendBackground::Edge);
    let edge_out = transcode(
        &base_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::default_for(OutputFormat::Png))
        .with_composite(layer.clone())
        .with_extend(Some(edge_ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!((edge_out.width, edge_out.height), (7, 7));
    let edge_px = decode_rgba8(&edge_out.bytes, ImageFormat::Png, 7, 7);
    assert_eq!(&edge_px[0..4], &[20, 40, 120, 255]); // top-left corner -> base
    let br_idx = (6 * 7 + 6) * 4;
    assert_eq!(&edge_px[br_idx..br_idx + 4], &[240, 10, 20, 255]); // bottom-right corner -> overlay

    // 3. Multi-target `Recipe`: two variants sharing `(crop, target_size, composite)`
    //    with different `extend` padding reuse the composited inner intermediate
    //    and match standalone `transcode` byte-for-byte.
    let recipe = Recipe::new()
        .with_composite(layer)
        .with_webp_options(WebpOptions::Lossless(WebpLossless::new(0)))
        .with_variant(
            Variant::new(RecipeCrop::full())
                .with_widths([4])
                .with_formats([OutputFormat::Png, OutputFormat::WebP])
                .with_quality(Quality::Lossless)
                .with_extend(Some(solid_ext)),
        )
        .with_variant(
            Variant::new(RecipeCrop::full())
                .with_widths([4])
                .with_formats([OutputFormat::Png])
                .with_quality(Quality::Lossless)
                .with_extend(Some(edge_ext)),
        );
    let engine = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();
    let rec = engine
        .run(Source::bytes(&base_png, ImageFormat::Png), &recipe)
        .unwrap();
    assert_eq!(rec.report.decoder_requests, 1);
    assert_eq!(rec.report.shared_intermediates_materialized, 1);
    assert_eq!(rec.report.shared_intermediate_reuses, 2);
    assert_eq!(rec.targets[0].bytes, seq.bytes);
    assert_eq!(rec.targets[0].report.composite_layers, 1);
    assert_eq!(rec.targets[0].report.extend, Some(solid_ext));
    assert_eq!((rec.targets[1].width, rec.targets[1].height), (9, 7));
    assert_eq!(rec.targets[2].bytes, edge_out.bytes);
    assert_eq!(rec.targets[2].report.composite_layers, 1);
    assert_eq!(rec.targets[2].report.extend, Some(edge_ext));
}
