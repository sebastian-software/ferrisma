//! Integration tests for opt-in linear-light image compositing (ADR-0057).

#[cfg(feature = "png-read")]
use ferrisma::pipeline::CompositeGravity;
use ferrisma::pipeline::{
    CompositeBlendMode, CompositeLayer, CompositeSource, Engine, ImageFormat, OutputFormat,
    OutputGeometry, OutputSettings, ProcessingErrorKind, Threads, TransformOptions, transcode,
};
use ferrisma::recipe::{Crop as RecipeCrop, Recipe, Source};
#[cfg(all(feature = "png-read", feature = "png-write", feature = "webp-write"))]
use ferrisma::recipe::{Quality, Variant};

mod support;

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

/// Build an 8-bit or 16-bit sRGB PNG (`color_type`: 0=Gray, 2=RGB, 4=GrayA, 6=RGBA).
#[cfg(feature = "png-read")]
fn build_srgb_png_ex(
    width: u32,
    height: u32,
    bit_depth: u8,
    color_type: u8,
    pixels: &[u8],
    extra_chunks: &[([u8; 4], Vec<u8>)],
) -> Vec<u8> {
    let channels = match color_type {
        0 => 1_usize,
        2 => 3_usize,
        4 => 2_usize,
        6 => 4_usize,
        _ => panic!("unsupported test PNG color_type {color_type}"),
    };
    let sample_bytes = match bit_depth {
        8 => 1_usize,
        16 => 2_usize,
        _ => panic!("unsupported test PNG bit_depth {bit_depth}"),
    };
    let row_bytes = usize::try_from(width).unwrap() * channels * sample_bytes;
    assert_eq!(pixels.len(), row_bytes * usize::try_from(height).unwrap());
    let mut raw = Vec::with_capacity((row_bytes + 1) * usize::try_from(height).unwrap());
    for row in pixels.chunks_exact(row_bytes) {
        raw.push(0); // Filter None
        raw.extend_from_slice(row);
    }

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(bit_depth);
    ihdr.push(color_type);
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace

    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    png.extend_from_slice(&png_chunk(*b"IHDR", &ihdr));
    png.extend_from_slice(&png_chunk(*b"sRGB", &[0]));
    for (kind, payload) in extra_chunks {
        png.extend_from_slice(&png_chunk(*kind, payload));
    }
    png.extend_from_slice(&png_chunk(*b"IDAT", &zlib_stored(&raw)));
    png.extend_from_slice(&png_chunk(*b"IEND", &[]));
    png
}

#[cfg(feature = "png-read")]
fn build_srgb_png(width: u32, height: u32, color_type: u8, pixels: &[u8]) -> Vec<u8> {
    build_srgb_png_ex(width, height, 8, color_type, pixels, &[])
}

#[cfg(all(feature = "png-read", feature = "png-write"))]
fn build_srgb_png_16(width: u32, height: u32, color_type: u8, samples: &[u16]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        bytes.extend_from_slice(&s.to_be_bytes());
    }
    build_srgb_png_ex(width, height, 16, color_type, &bytes, &[])
}

/// Build minimal little-endian TIFF EXIF with a single Orientation tag (`0x0112`).
#[cfg(all(feature = "png-read", feature = "png-write"))]
fn exif_with_orientation(orientation: u16) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"II"); // little-endian
    buf.extend_from_slice(&42_u16.to_le_bytes());
    buf.extend_from_slice(&8_u32.to_le_bytes()); // IFD0 offset
    buf.extend_from_slice(&1_u16.to_le_bytes()); // 1 entry
    buf.extend_from_slice(&0x0112_u16.to_le_bytes()); // Orientation
    buf.extend_from_slice(&3_u16.to_le_bytes()); // SHORT
    buf.extend_from_slice(&1_u32.to_le_bytes()); // count
    buf.extend_from_slice(&orientation.to_le_bytes());
    buf.extend_from_slice(&0_u16.to_le_bytes());
    buf.extend_from_slice(&0_u32.to_le_bytes()); // next IFD
    buf
}

#[cfg(all(feature = "png-read", feature = "png-write"))]
fn decode_png_rgba8(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let meta = ferrisma_png::parse_metadata(bytes, 1_000_000, 1_000_000).unwrap();
    let fmt = ferrisma_png::OutputFormat::from_metadata(&meta);
    let mut out = Vec::new();
    ferrisma_png::decode_streaming_rows::<std::convert::Infallible>(
        bytes,
        &meta,
        0..meta.ihdr.height,
        |_, row| {
            let ferrisma_png::DecodedRow::U8(samples) = row else {
                panic!("expected 8-bit PNG row");
            };
            match fmt {
                ferrisma_png::OutputFormat::Rgb8 => {
                    for px in samples.as_chunks::<3>().0 {
                        out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                    }
                }
                ferrisma_png::OutputFormat::Rgba8 => out.extend_from_slice(samples),
                other => panic!("unexpected PNG output format {other:?}"),
            }
            Ok(())
        },
    )
    .unwrap();
    (meta.ihdr.width, meta.ihdr.height, out)
}

#[cfg(all(feature = "png-read", feature = "png-write"))]
fn decode_png_rgba16(bytes: &[u8]) -> (u32, u32, Vec<u16>) {
    let meta = ferrisma_png::parse_metadata(bytes, 1_000_000, 1_000_000).unwrap();
    assert_eq!(meta.ihdr.bit_depth, 16);
    let fmt = ferrisma_png::OutputFormat::from_metadata(&meta);
    let mut out = Vec::new();
    ferrisma_png::decode_streaming_rows::<std::convert::Infallible>(
        bytes,
        &meta,
        0..meta.ihdr.height,
        |_, row| {
            let ferrisma_png::DecodedRow::U16(samples) = row else {
                panic!("expected 16-bit PNG row");
            };
            match fmt {
                ferrisma_png::OutputFormat::Rgb16 => {
                    for px in samples.as_chunks::<3>().0 {
                        out.extend_from_slice(&[px[0], px[1], px[2], 65535]);
                    }
                }
                ferrisma_png::OutputFormat::Rgba16 => out.extend_from_slice(samples),
                other => panic!("unexpected PNG output format {other:?}"),
            }
            Ok(())
        },
    )
    .unwrap();
    (meta.ihdr.width, meta.ihdr.height, out)
}

/// Invalid composite options fail closed with `InvalidOptions` before decoding
/// any bytes, across both `transcode` and `Recipe::validate` / `Engine::run`.
#[test]
fn invalid_composite_options_and_overlays_fail_closed() {
    let dummy_src = CompositeSource::bytes(vec![0_u8; 4], ImageFormat::Png);
    let engine = Engine::new(Threads::ONE).unwrap();

    for bad_opacity in [-0.01_f32, 1.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let layer = CompositeLayer::new(dummy_src.clone())
            .with_opacity(bad_opacity)
            .with_blend_mode(CompositeBlendMode::SourceOver);
        let tx = TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_composite(layer.clone());
        let err = transcode(&[], ImageFormat::Jpeg, &tx).unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);
        assert!(err.refusal_reason().is_none());

        let recipe = Recipe::new()
            .variant(RecipeCrop::full())
            .widths([8])
            .formats([OutputFormat::WebP])
            .with_composite(layer.clone());
        assert_eq!(
            recipe.validate().unwrap_err().kind(),
            ProcessingErrorKind::InvalidOptions
        );
        assert_eq!(
            engine
                .run(Source::bytes(&[], ImageFormat::Jpeg), &recipe)
                .unwrap_err()
                .kind(),
            ProcessingErrorKind::InvalidOptions
        );

        let variant_recipe = Recipe::new()
            .variant(RecipeCrop::full())
            .widths([8])
            .formats([OutputFormat::WebP])
            .variant_composite(layer);
        assert_eq!(
            variant_recipe.validate().unwrap_err().kind(),
            ProcessingErrorKind::InvalidOptions
        );
    }
}

/// Linear-light `source-over` math accuracy:
/// - 50% white over black = sRGB 188 (not gamma-domain 128)
/// - semi-transparent overlay over semi-transparent base matches exact linear formula
/// - `opacity` scaling works cleanly
/// - `opacity = 0.0` is an exact pixel no-op
/// - `opacity = 1.0` with opaque overlay performs full replacement
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn linear_source_over_math_opacity_noop_and_replacement() {
    use ferrisma::pipeline::PngOptions;

    // 1. 50% white over black -> sRGB 188
    let black_base = build_srgb_png(4, 4, 2, &[0_u8; 4 * 4 * 3]);
    let white_overlay = build_srgb_png(4, 4, 2, &[255_u8; 4 * 4 * 3]);

    let out_50 = transcode(
        &black_base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(
                white_overlay.clone(),
                ImageFormat::Png,
            ))
            .with_opacity(0.5),
        ),
    )
    .unwrap();
    assert_eq!(out_50.report.composite_layers, 1);
    let (_, _, px_50) = decode_png_rgba8(&out_50.bytes);
    for px in px_50.as_chunks::<4>().0 {
        assert_eq!(*px, [188, 188, 188, 255]);
    }

    // 2. Semi-transparent overlay over semi-transparent base:
    // Base: pure green (0, 255, 0, 128) => a_d = 128/255, c_d = (0, 1, 0)
    // Overlay: pure red (255, 0, 0, 128) with opacity 0.5 => a_s = 64/255, c_s = (1, 0, 0)
    // a_out = a_s + a_d * (1 - a_s)
    // r_out = a_s / a_out
    // g_out = (a_d * (1 - a_s)) / a_out
    let green_base = build_srgb_png(4, 4, 6, &[0, 255, 0, 128].repeat(16));
    let red_overlay = build_srgb_png(4, 4, 6, &[255, 0, 0, 128].repeat(16));
    let out_semi = transcode(
        &green_base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(red_overlay, ImageFormat::Png))
                .with_opacity(0.5),
        ),
    )
    .unwrap();
    let (_, _, px_semi) = decode_png_rgba8(&out_semi.bytes);
    let a_d = 128.0_f64 / 255.0;
    let a_s = (128.0_f64 / 255.0) * 0.5;
    let a_out = a_s + a_d * (1.0 - a_s);
    let r_lin = a_s / a_out;
    let g_lin = (a_d * (1.0 - a_s)) / a_out;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let round_u8 = |v: f64| -> u8 { v.clamp(0.0, 255.0).round() as u8 };
    let encode_srgb8 = |lin: f64| -> u8 {
        let e = if lin <= 0.003_130_8 {
            12.92 * lin
        } else {
            1.055 * lin.powf(1.0 / 2.4) - 0.055
        };
        round_u8(e * 255.0)
    };
    let expected = [
        encode_srgb8(r_lin),
        encode_srgb8(g_lin),
        0,
        round_u8(a_out * 255.0),
    ];
    for px in px_semi.as_chunks::<4>().0 {
        for c in 0..4 {
            assert!(
                px[c].abs_diff(expected[c]) <= 1,
                "semi-transparent mismatch channel {c}: got {px:?}, expected {expected:?}"
            );
        }
    }

    // 3. opacity = 0.0 is a no-op
    let base_only = transcode(
        &green_base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::Png(PngOptions::default())),
    )
    .unwrap();
    let out_zero = transcode(
        &green_base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(
                white_overlay.clone(),
                ImageFormat::Png,
            ))
            .with_opacity(0.0),
        ),
    )
    .unwrap();
    assert_eq!(
        decode_png_rgba8(&base_only.bytes),
        decode_png_rgba8(&out_zero.bytes)
    );

    // 4. opacity = 1.0 opaque overlay replaces base completely
    let out_full = transcode(
        &green_base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 4,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(white_overlay, ImageFormat::Png))
                .with_opacity(1.0),
        ),
    )
    .unwrap();
    let (_, _, px_full) = decode_png_rgba8(&out_full.bytes);
    for px in px_full.as_chunks::<4>().0 {
        assert_eq!(*px, [255, 255, 255, 255]);
    }
}

/// All 9 gravity placements, positive/negative offsets, and partial/complete
/// out-of-bounds clipping produce exact pixel coordinates with no panics.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn all_nine_gravities_offsets_and_clipping_place_exact_pixels() {
    use ferrisma::pipeline::PngOptions;

    let canvas_w = 10_u32;
    let canvas_h = 8_u32;
    let base = build_srgb_png(
        canvas_w,
        canvas_h,
        2,
        &vec![0_u8; (canvas_w * canvas_h * 3) as usize],
    );
    let mark = build_srgb_png(2, 2, 2, &[255, 0, 0].repeat(4));

    let expected_origins = [
        (CompositeGravity::TopLeft, 0_i32, 0_i32),
        (CompositeGravity::Top, 4, 0),
        (CompositeGravity::TopRight, 8, 0),
        (CompositeGravity::Left, 0, 3),
        (CompositeGravity::Center, 4, 3),
        (CompositeGravity::Right, 8, 3),
        (CompositeGravity::BottomLeft, 0, 6),
        (CompositeGravity::Bottom, 4, 6),
        (CompositeGravity::BottomRight, 8, 6),
    ];

    for (gravity, ex, ey) in expected_origins {
        let out = transcode(
            &base,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: canvas_w,
                height: canvas_h,
            })
            .with_output(OutputSettings::Png(PngOptions::default()))
            .with_composite(
                CompositeLayer::new(CompositeSource::bytes(mark.clone(), ImageFormat::Png))
                    .with_gravity(gravity),
            ),
        )
        .unwrap();
        let (_, _, rgba) = decode_png_rgba8(&out.bytes);
        for y in 0..canvas_h {
            for x in 0..canvas_w {
                let idx = ((y * canvas_w + x) * 4) as usize;
                let inside = i32::try_from(x).unwrap() >= ex
                    && i32::try_from(x).unwrap() < ex + 2
                    && i32::try_from(y).unwrap() >= ey
                    && i32::try_from(y).unwrap() < ey + 2;
                let want = if inside {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 0, 255]
                };
                assert_eq!(
                    &rgba[idx..idx + 4],
                    &want,
                    "gravity={gravity:?} at ({x},{y})"
                );
            }
        }
    }

    // Partial clip (negative offset at TopLeft: only bottom-right 1x1 pixel of 2x2 mark lands at (0,0))
    let partial = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: canvas_w,
            height: canvas_h,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(mark.clone(), ImageFormat::Png))
                .with_gravity(CompositeGravity::TopLeft)
                .with_offset(-1, -1),
        ),
    )
    .unwrap();
    let (_, _, rgba_partial) = decode_png_rgba8(&partial.bytes);
    assert_eq!(&rgba_partial[0..4], &[255, 0, 0, 255]);
    assert_eq!(&rgba_partial[4..8], &[0, 0, 0, 255]);
    assert_eq!(
        &rgba_partial[(canvas_w * 4) as usize..(canvas_w * 4 + 4) as usize],
        &[0, 0, 0, 255]
    );

    // Complete out-of-bounds clipping (both negative and positive extreme offsets)
    for (ox, oy) in [(-100, -100), (100, 100), (i32::MIN, 0), (0, i32::MAX)] {
        let clipped = transcode(
            &base,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: canvas_w,
                height: canvas_h,
            })
            .with_output(OutputSettings::Png(PngOptions::default()))
            .with_composite(
                CompositeLayer::new(CompositeSource::bytes(mark.clone(), ImageFormat::Png))
                    .with_offset(ox, oy),
            ),
        )
        .unwrap();
        let (_, _, rgba) = decode_png_rgba8(&clipped.bytes);
        assert!(
            rgba.as_chunks::<4>()
                .0
                .iter()
                .all(|px| *px == [0, 0, 0, 255])
        );
    }
}

/// Multiple layers composite in declared order (`layer 2` over `layer 1` over `base`),
/// and compositing runs AFTER post-downscale sharpening so overlays stay crisp.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn multiple_layers_order_and_post_sharpen_stage_ordering() {
    use ferrisma::pipeline::{PngOptions, SharpenOptions};

    // Base: 16x16 split black (left half) / gray (right half) so sharpening affects the edge
    let mut base_rgb = Vec::with_capacity(16 * 16 * 3);
    for _ in 0..16 {
        for x in 0..16 {
            let v = if x < 8 { 40_u8 } else { 200_u8 };
            base_rgb.extend_from_slice(&[v, v, v]);
        }
    }
    let base = build_srgb_png(16, 16, 2, &base_rgb);
    let layer1 = build_srgb_png(4, 4, 2, &[255, 0, 0].repeat(16)); // Red
    let layer2 = build_srgb_png(4, 4, 2, &[0, 0, 255].repeat(16)); // Blue

    // Layer 1 at (0,0), Layer 2 at (2,0) overlaps right half of Layer 1 -> Blue wins over Red
    let out = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_sharpen(Some(SharpenOptions::new(1.0, 2.0)))
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(layer1, ImageFormat::Png))
                .with_gravity(CompositeGravity::TopLeft),
        )
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(layer2, ImageFormat::Png))
                .with_gravity(CompositeGravity::TopLeft)
                .with_offset(2, 0),
        ),
    )
    .unwrap();
    assert_eq!(out.report.composite_layers, 2);
    let (_, _, rgba) = decode_png_rgba8(&out.bytes);
    // Row 0: x=0..2 is exact Red (not sharpened!), x=2..6 is exact Blue (layer 2 over layer 1, not sharpened!)
    for x in 0..2 {
        assert_eq!(&rgba[x * 4..x * 4 + 4], &[255, 0, 0, 255]);
    }
    for x in 2..6 {
        assert_eq!(&rgba[x * 4..x * 4 + 4], &[0, 0, 255, 255]);
    }
}

/// Opaque base + semi-transparent PNG watermark -> JPEG output succeeds cleanly
/// without `UnsupportedOutputAlpha` because `source-over` onto an opaque base
/// remains opaque (`a_out == 1.0`).
#[cfg(all(feature = "png-read", feature = "jpeg-write", feature = "jpeg-read"))]
#[test]
fn opaque_base_with_translucent_png_watermark_writes_jpeg_cleanly() {
    use ferrisma::pipeline::JpegOptions;

    let base = build_srgb_png(32, 32, 2, &[20, 40, 80].repeat(32 * 32));
    let watermark = build_srgb_png(16, 16, 6, &[255, 255, 255, 128].repeat(16 * 16));

    let out = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 32,
            height: 32,
        })
        .with_output(OutputSettings::Jpeg(
            JpegOptions::default().with_quality(95),
        ))
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(watermark, ImageFormat::Png))
                .with_gravity(CompositeGravity::BottomRight),
        ),
    )
    .unwrap();
    assert_eq!(out.format, OutputFormat::Jpeg);
    assert_eq!(out.report.composite_layers, 1);

    // Round-trip inspect the JPEG to prove it is valid and opaque.
    let meta = ferrisma::pipeline::inspect(
        &out.bytes,
        ImageFormat::Jpeg,
        &ferrisma::pipeline::InspectionLimits::default(),
    )
    .unwrap();
    assert!(!meta.has_alpha);
    assert_eq!((meta.width, meta.height), (32, 32));

    // When `icc` is enabled, also verify decoding the embedded-sRGB-ICC JPEG back through Ferrisma.
    #[cfg(feature = "icc")]
    {
        use ferrisma::pipeline::InputProfilePolicy;

        let roundtrip = transcode(
            &out.bytes,
            ImageFormat::Jpeg,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 32,
                height: 32,
            })
            .with_output(OutputSettings::Jpeg(JpegOptions::default()))
            .with_profile_policy(InputProfilePolicy::UseRenderedIcc),
        )
        .unwrap();
        assert_eq!(roundtrip.format, OutputFormat::Jpeg);
        assert_eq!((roundtrip.width, roundtrip.height), (32, 32));
    }
}

/// Transparent base + overlay preserves combined alpha across PNG, WebP, AVIF,
/// and JPEG XL outputs.
#[cfg(all(
    feature = "png-read",
    feature = "png-write",
    feature = "webp-read",
    feature = "webp-write",
    feature = "avif-read",
    feature = "avif-write",
    feature = "jpeg-xl-read",
    feature = "jpeg-xl-write",
    feature = "icc"
))]
#[test]
fn transparent_base_preserves_combined_alpha_across_all_alpha_formats() {
    use ferrisma::pipeline::{
        AvifOptions, InputProfilePolicy, JpegXlLossless, JpegXlOptions, PngOptions, WebpLossless,
        WebpOptions,
    };

    let base = build_srgb_png(16, 16, 6, &[0, 128, 255, 64].repeat(16 * 16));
    let overlay = build_srgb_png(8, 8, 6, &[255, 0, 0, 128].repeat(8 * 8));

    let outputs = [
        (
            OutputSettings::Png(PngOptions::default()),
            ImageFormat::Png,
            InputProfilePolicy::Strict,
        ),
        (
            OutputSettings::WebP(WebpOptions::Lossless(WebpLossless::new(4))),
            ImageFormat::WebP,
            InputProfilePolicy::UseRenderedIcc,
        ),
        (
            OutputSettings::Avif(
                AvifOptions::default()
                    .with_quality(100)
                    .with_alpha_quality(100),
            ),
            ImageFormat::Avif,
            InputProfilePolicy::Strict,
        ),
        (
            OutputSettings::JpegXl(JpegXlOptions::Lossless(JpegXlLossless::default())),
            ImageFormat::JpegXl,
            InputProfilePolicy::Strict,
        ),
    ];

    for (settings, read_fmt, policy) in outputs {
        let encoded = transcode(
            &base,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 16,
                height: 16,
            })
            .with_output(settings.clone())
            .with_composite(
                CompositeLayer::new(CompositeSource::bytes(overlay.clone(), ImageFormat::Png))
                    .with_gravity(CompositeGravity::TopLeft),
            ),
        )
        .unwrap();

        // Decode back to lossless PNG so we can inspect exact pixels uniformly across all 4 formats.
        let roundtrip = transcode(
            &encoded.bytes,
            read_fmt,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 16,
                height: 16,
            })
            .with_output(OutputSettings::Png(PngOptions::default()))
            .with_profile_policy(policy),
        )
        .unwrap();
        let (_, _, rgba) = decode_png_rgba8(&roundtrip.bytes);
        // Outside overlay at (12, 12): alpha stays ~64
        let outside = &rgba[((12 * 16 + 12) * 4) as usize..((12 * 16 + 12) * 4 + 4) as usize];
        assert!(
            outside[3].abs_diff(64) <= 2,
            "{read_fmt:?}: outside alpha={outside:?}"
        );
        // Inside overlay at (2, 2): a_out = 128/255 + (64/255)*(1 - 128/255) ~= 160/255
        let inside = &rgba[((2 * 16 + 2) * 4) as usize..((2 * 16 + 2) * 4 + 4) as usize];
        assert!(
            inside[3].abs_diff(160) <= 3,
            "{read_fmt:?}: inside pixel={inside:?}"
        );
        assert!(
            inside[0] > 180,
            "{read_fmt:?}: red channel too low: {inside:?}"
        );
    }
}

/// Grayscale base + RGB overlay promotes output pixels to full color RGB;
/// Grayscale base + Grayscale overlay preserves exact neutral gray (`R == G == B`).
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn grayscale_base_with_rgb_vs_gray_overlay() {
    use ferrisma::pipeline::PngOptions;

    let gray_base = build_srgb_png(8, 8, 0, &[100_u8; 64]);
    let gray_overlay = build_srgb_png(4, 4, 4, &[220_u8, 128].repeat(16));
    let rgb_overlay = build_srgb_png(4, 4, 6, &[255, 20, 40, 180].repeat(16));

    // Gray + Gray -> every pixel has R == G == B
    let out_gray = transcode(
        &gray_base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(gray_overlay, ImageFormat::Png))
                .with_gravity(CompositeGravity::Center),
        ),
    )
    .unwrap();
    let (_, _, px_gray) = decode_png_rgba8(&out_gray.bytes);
    for px in px_gray.as_chunks::<4>().0 {
        assert_eq!(px[0], px[1]);
        assert_eq!(px[1], px[2]);
        assert_eq!(px[3], 255);
    }
    // Center pixel was brightened above 100
    let center = &px_gray[((4 * 8 + 4) * 4) as usize..((4 * 8 + 4) * 4 + 4) as usize];
    assert!(center[0] > 150, "expected brightened gray, got {center:?}");

    // Gray + RGB -> overlay area carries distinct R, G, B color; outside stays gray
    let out_rgb = transcode(
        &gray_base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(rgb_overlay, ImageFormat::Png))
                .with_gravity(CompositeGravity::Center),
        ),
    )
    .unwrap();
    let (_, _, px_rgb) = decode_png_rgba8(&out_rgb.bytes);
    assert_eq!(&px_rgb[0..4], &[100, 100, 100, 255]);
    let center_rgb = &px_rgb[((4 * 8 + 4) * 4) as usize..((4 * 8 + 4) * 4 + 4) as usize];
    assert!(
        center_rgb[0] > center_rgb[1] + 100 && center_rgb[0] > center_rgb[2] + 100,
        "expected red-tinted promoted RGB pixel, got {center_rgb:?}"
    );
}

/// 8-bit and 16-bit `WorkingPrecision::F32` vs `WorkingPrecision::F64Reference`
/// parity within 1 code (ADR-0021), including near-zero alpha and gradients.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn f32_vs_f64_reference_parity_at_8_bit_and_16_bit_including_near_zero_alpha() {
    use ferrisma::pipeline::{BitDepth, PngOptions, WorkingPrecision};

    // 8-bit RGBA gradient with alpha spanning 0..=255 (including 0, 1, 2)
    let mut base8 = Vec::with_capacity(32 * 16 * 4);
    let mut over8 = Vec::with_capacity(32 * 16 * 4);
    for y in 0..16_u8 {
        for x in 0..32_u8 {
            let a_d = if x < 4 { x } else { x.saturating_mul(8) };
            let a_s = if y < 4 { y } else { y.saturating_mul(16) };
            base8.extend_from_slice(&[x.saturating_mul(8), y.saturating_mul(16), 128, a_d]);
            over8.extend_from_slice(&[
                255 - x.saturating_mul(7),
                x.saturating_mul(5),
                y.saturating_mul(15),
                a_s,
            ]);
        }
    }
    let base8_png = build_srgb_png(32, 16, 6, &base8);
    let over8_png = build_srgb_png(32, 16, 6, &over8);

    let run8 = |precision| {
        transcode(
            &base8_png,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 24,
                height: 12,
            })
            .with_output(OutputSettings::Png(PngOptions::default()))
            .with_precision(precision)
            .with_composite(
                CompositeLayer::new(CompositeSource::bytes(over8_png.clone(), ImageFormat::Png))
                    .with_gravity(CompositeGravity::Center)
                    .with_opacity(0.73),
            ),
        )
        .unwrap()
    };
    let (_, _, f32_8) = decode_png_rgba8(&run8(WorkingPrecision::F32).bytes);
    let (_, _, f64_8) = decode_png_rgba8(&run8(WorkingPrecision::F64Reference).bytes);
    assert_eq!(f32_8.len(), f64_8.len());
    for (p32, p64) in f32_8
        .as_chunks::<4>()
        .0
        .iter()
        .zip(f64_8.as_chunks::<4>().0)
    {
        assert!(
            p32[3].abs_diff(p64[3]) <= 1,
            "8b alpha diff: {p32:?} vs {p64:?}"
        );
        if p32[3] > 0 && p64[3] > 0 {
            for c in 0..3 {
                assert!(
                    p32[c].abs_diff(p64[c]) <= 1,
                    "8b ch{c} diff: {p32:?} vs {p64:?}"
                );
            }
        }
    }

    // 16-bit RGBA gradient including near-zero alpha (0, 1, 2, 10, 65535)
    let mut base16 = Vec::with_capacity(16 * 16 * 4);
    let mut over16 = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16_u16 {
        for x in 0..16_u16 {
            let a_d = match x {
                0 => 0,
                1 => 1,
                2 => 2,
                3 => 16,
                _ => x.saturating_mul(4096),
            };
            let a_s = match y {
                0 => 0,
                1 => 1,
                2 => 3,
                3 => 32,
                _ => y.saturating_mul(4096),
            };
            base16.extend_from_slice(&[x * 4000, y * 4000, 30000, a_d]);
            over16.extend_from_slice(&[65535 - x * 3000, x * 2500, y * 3500, a_s]);
        }
    }
    let base16_png = build_srgb_png_16(16, 16, 6, &base16);
    let over16_png = build_srgb_png_16(16, 16, 6, &over16);

    let run16 = |precision| {
        transcode(
            &base16_png,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 16,
                height: 16,
            })
            .with_output(OutputSettings::Png(
                PngOptions::default().with_depth(BitDepth::Exact(16)),
            ))
            .with_precision(precision)
            .with_composite(
                CompositeLayer::new(CompositeSource::bytes(over16_png.clone(), ImageFormat::Png))
                    .with_opacity(0.85),
            ),
        )
        .unwrap()
    };
    let (_, _, f32_16) = decode_png_rgba16(&run16(WorkingPrecision::F32).bytes);
    let (_, _, f64_16) = decode_png_rgba16(&run16(WorkingPrecision::F64Reference).bytes);
    assert_eq!(f32_16.len(), f64_16.len());
    for (p32, p64) in f32_16
        .as_chunks::<4>()
        .0
        .iter()
        .zip(f64_16.as_chunks::<4>().0)
    {
        assert!(
            p32[3].abs_diff(p64[3]) <= 1,
            "16b alpha diff: {p32:?} vs {p64:?}"
        );
        if p32[3] > 0 && p64[3] > 0 {
            for c in 0..3 {
                assert!(
                    p32[c].abs_diff(p64[c]) <= 1,
                    "16b ch{c} diff: {p32:?} vs {p64:?}"
                );
            }
        }
    }
}

/// Overlay EXIF orientation is applied upright before placement/compositing,
/// and overlay EXIF is reported in `ProcessingReport::discarded` (ADR-0042).
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn overlay_exif_orientation_is_honored_and_discarded_reported() {
    use ferrisma::pipeline::{Discarded, PngOptions};

    let base = build_srgb_png(6, 6, 2, &[0_u8; 6 * 6 * 3]);

    // Stored 4x2 overlay: top-left pixel (0,0) is Red, rest Green.
    // With EXIF orientation 6 (90° CW), display dimensions become 2x4 and
    // stored (0,0) moves to upright top-right (1, 0)!
    let mut stored = vec![0_u8; 4 * 2 * 3];
    for px in stored.as_chunks_mut::<3>().0 {
        px.copy_from_slice(&[0, 255, 0]);
    }
    stored[0..3].copy_from_slice(&[255, 0, 0]);
    let oriented_overlay =
        build_srgb_png_ex(4, 2, 8, 2, &stored, &[(*b"eXIf", exif_with_orientation(6))]);

    let out = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 6,
            height: 6,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(oriented_overlay, ImageFormat::Png))
                .with_gravity(CompositeGravity::TopLeft),
        ),
    )
    .unwrap();
    assert!(out.report.discarded.contains(Discarded::Exif));
    let (_, _, rgba) = decode_png_rgba8(&out.bytes);
    let at = |x: u32, y: u32| -> [u8; 4] {
        let i = ((y * 6 + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };
    // Upright 2x4 overlay at (0,0): (1, 0) is Red; (0, 3) is Green; (2, 0) is Black (outside 2x4).
    assert_eq!(at(1, 0), [255, 0, 0, 255]);
    assert_eq!(at(0, 0), [0, 255, 0, 255]);
    assert_eq!(at(0, 3), [0, 255, 0, 255]);
    assert_eq!(at(1, 3), [0, 255, 0, 255]);
    assert_eq!(at(2, 0), [0, 0, 0, 255]);
    assert_eq!(at(0, 4), [0, 0, 0, 255]);
}

/// Malformed overlays, animated overlays, untagged overlays under `Strict`,
/// and HDR overlays/bases under `HdrPolicy::Preserve` fail closed; HDR
/// `ToneMapToSdr` composites cleanly and reports `Discarded::HdrDynamicRange`.
#[cfg(all(
    feature = "png-read",
    feature = "png-write",
    feature = "webp-read",
    feature = "avif-read",
    feature = "avif-write"
))]
#[test]
#[allow(clippy::too_many_lines)]
fn malformed_animated_hdr_and_native_yuv_overlays_follow_contract() {
    use ferrisma::pipeline::{
        AvifOptions, Discarded, ExecutionPath, HdrPolicy, HdrToneMapOptions, InputProfilePolicy,
        NativeYuvPolicy, PngOptions, RefusalReason,
    };

    let base = build_srgb_png(16, 16, 2, &[64_u8; 16 * 16 * 3]);

    // 1. Malformed overlay fails closed with MalformedInput
    let malformed = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            b"not-a-valid-png".to_vec(),
            ImageFormat::Png,
        ))),
    )
    .unwrap_err();
    assert_eq!(malformed.kind(), ProcessingErrorKind::MalformedInput);

    // 2. Animated WebP overlay fails closed with RefusalReason::Animation
    let animated_webp = std::fs::read("tests/fixtures/decoder-work/animated.webp").unwrap();
    let anim_err = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            animated_webp,
            ImageFormat::WebP,
        ))),
    )
    .unwrap_err();
    assert_eq!(anim_err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(anim_err.refusal_reason(), Some(RefusalReason::Animation));

    // 3. HDR overlay under HdrPolicy::Refuse and HdrPolicy::Preserve fails closed (`HdrTransfer`),
    //    and under HdrPolicy::ToneMapToSdr succeeds with Discarded::HdrDynamicRange.
    let hdr_avif = std::fs::read("tests/fixtures/avif-color/cicp-hlg.avif").unwrap();
    for policy in [HdrPolicy::Refuse, HdrPolicy::Preserve] {
        let err = transcode(
            &base,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 16,
                height: 16,
            })
            .with_output(OutputSettings::Png(PngOptions::default()))
            .with_hdr_policy(policy)
            .with_composite(CompositeLayer::new(CompositeSource::bytes(
                hdr_avif.clone(),
                ImageFormat::Avif,
            ))),
        )
        .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
        assert_eq!(err.refusal_reason(), Some(RefusalReason::HdrTransfer));
    }

    // SDR base + HDR overlay under ToneMapToSdr succeeds and reports HdrDynamicRange.
    let hdr_overlay_tonemapped = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            hdr_avif.clone(),
            ImageFormat::Avif,
        ))),
    )
    .unwrap();
    assert!(
        hdr_overlay_tonemapped
            .report
            .discarded
            .contains(Discarded::HdrDynamicRange)
    );

    // HDR base + SDR overlay under HdrPolicy::Preserve also fails closed (`HdrTransfer`).
    let sdr_overlay = build_srgb_png(4, 4, 2, &[255, 0, 0].repeat(16));
    let hdr_base_preserve_err = transcode(
        &hdr_avif,
        ImageFormat::Avif,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Avif(AvifOptions::default()))
        .with_hdr_policy(HdrPolicy::Preserve)
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            sdr_overlay.clone(),
            ImageFormat::Png,
        ))),
    )
    .unwrap_err();
    assert_eq!(
        hdr_base_preserve_err.kind(),
        ProcessingErrorKind::UnsupportedColor
    );
    assert_eq!(
        hdr_base_preserve_err.refusal_reason(),
        Some(RefusalReason::HdrTransfer)
    );

    // HDR base + SDR overlay under ToneMapToSdr succeeds and reports HdrDynamicRange!
    let hdr_tonemapped = transcode(
        &hdr_avif,
        ImageFormat::Avif,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            sdr_overlay.clone(),
            ImageFormat::Png,
        ))),
    )
    .unwrap();
    assert!(
        hdr_tonemapped
            .report
            .discarded
            .contains(Discarded::HdrDynamicRange)
    );
    let (_, _, rgba_hdr) = decode_png_rgba16(&hdr_tonemapped.bytes);
    assert_eq!(&rgba_hdr[0..4], &[65535, 0, 0, 65535]);

    // 4. Native AVIF YUV fast path: Strict refuses with NativeYuvPrecondition;
    //    GammaDomainOrFallback routes explicitly to ExecutionPath::LinearRgb.
    let sdr_avif = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Avif(AvifOptions::default())),
    )
    .unwrap()
    .bytes;

    let strict_yuv_err = transcode(
        &sdr_avif,
        ImageFormat::Avif,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Avif(AvifOptions::default()))
        .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            sdr_overlay.clone(),
            ImageFormat::Png,
        ))),
    )
    .unwrap_err();
    assert_eq!(strict_yuv_err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        strict_yuv_err.refusal_reason(),
        Some(RefusalReason::NativeYuvPrecondition)
    );

    let fallback_yuv = transcode(
        &sdr_avif,
        ImageFormat::Avif,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Avif(AvifOptions::default()))
        .with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback)
        .with_profile_policy(InputProfilePolicy::Strict)
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            sdr_overlay,
            ImageFormat::Png,
        ))),
    )
    .unwrap();
    assert_eq!(fallback_yuv.report.execution_path, ExecutionPath::LinearRgb);
    assert_eq!(fallback_yuv.report.avoided_rgb_materialization_bytes, 0);
}

/// Tight `MemoryBudget` rejects oversized overlays cleanly (`ResourceExhausted`),
/// proving overlay storage is honestly reserved in `MemoryBudget`.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn tight_memory_budget_rejects_oversized_overlay_cleanly() {
    use ferrisma::pipeline::PngOptions;

    let base = build_srgb_png(16, 16, 2, &[10_u8; 16 * 16 * 3]);
    // 256x256 overlay needs 256 * 256 * 4 * 4 = 1,048,576 bytes in F32 linear RGBA!
    let big_overlay = build_srgb_png(256, 256, 2, &vec![200_u8; 256 * 256 * 3]);

    // 256 KiB budget easily fits the 16x16 base alone, but must reject the 1 MiB overlay.
    let base_ok = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_max_managed_bytes(256 * 1024),
    );
    assert!(base_ok.is_ok());

    let err = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_max_managed_bytes(256 * 1024)
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            big_overlay.clone(),
            ImageFormat::Png,
        ))),
    )
    .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);

    // Raising the budget allows the same request to succeed and reports peak >= 1 MiB.
    let ok = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_max_managed_bytes(4 * 1024 * 1024)
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            big_overlay,
            ImageFormat::Png,
        ))),
    )
    .unwrap();
    assert!(ok.report.peak_managed_bytes >= 256 * 256 * 16);
}

/// Multi-threaded (`parallel_execute`) vs single-threaded (`Threads::ONE`)
/// byte-parity (both with and without sharpening), plus `Recipe` multi-target
/// byte-parity with `transcode`, per-variant composites, and canonical hash.
#[cfg(all(feature = "png-read", feature = "png-write", feature = "webp-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn parallel_recipe_byte_parity_and_canonical_hash() {
    use ferrisma::pipeline::{PngOptions, SharpenOptions};
    use std::num::NonZeroUsize;

    // 96x96 (> PARALLEL_MIN_ROWS = 64) so `parallel_execute` actually spawns workers.
    let mut base_rgb = Vec::with_capacity(96 * 96 * 3);
    for y in 0..96_u8 {
        for x in 0..96_u8 {
            base_rgb.extend_from_slice(&[x * 2, y * 2, x.wrapping_add(y) % 255]);
        }
    }
    let base = build_srgb_png(96, 96, 2, &base_rgb);
    let watermark = build_srgb_png(24, 16, 6, &[255, 220, 40, 160].repeat(24 * 16));
    let badge = build_srgb_png(12, 12, 6, &[30, 200, 255, 200].repeat(12 * 12));

    let layer_wm = CompositeLayer::new(CompositeSource::bytes(watermark.clone(), ImageFormat::Png))
        .with_gravity(CompositeGravity::BottomRight)
        .with_offset(-4, -4)
        .with_opacity(0.8);
    let layer_badge = CompositeLayer::new(CompositeSource::bytes(badge, ImageFormat::Png))
        .with_gravity(CompositeGravity::TopLeft)
        .with_offset(2, 2);

    // 1. Sequential vs 4-thread parallel byte-identity (plain and paired with sharpen)
    for sharpen in [None, Some(SharpenOptions::new(1.0, 0.5))] {
        let seq = transcode(
            &base,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 80,
                height: 80,
            })
            .with_output(OutputSettings::Png(PngOptions::default()))
            .with_sharpen(sharpen)
            .with_transform_threads(Threads::ONE)
            .with_composite(layer_wm.clone()),
        )
        .unwrap();
        let par = transcode(
            &base,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 80,
                height: 80,
            })
            .with_output(OutputSettings::Png(PngOptions::default()))
            .with_sharpen(sharpen)
            .with_transform_threads(Threads::Count(NonZeroUsize::new(4).unwrap()))
            .with_composite(layer_wm.clone()),
        )
        .unwrap();
        assert_eq!(
            seq.bytes, par.bytes,
            "seq vs par mismatch (sharpen={sharpen:?})"
        );
        assert!(par.report.transform_threads > 1);
    }

    // 2. Multi-target Recipe with recipe-wide + per-variant composites matches standalone `transcode`
    let recipe = Recipe::new()
        .with_composite(layer_wm.clone())
        .with_variant(
            Variant::new(RecipeCrop::full())
                .with_widths([64, 48])
                .with_formats([OutputFormat::Png, OutputFormat::WebP])
                .with_quality(Quality::High),
        )
        .with_variant(
            Variant::new(RecipeCrop::full())
                .with_widths([64])
                .with_formats([OutputFormat::Png])
                .with_quality(Quality::High)
                .with_composite(layer_badge.clone()),
        );
    let engine = Engine::new(Threads::Count(NonZeroUsize::new(4).unwrap())).unwrap();
    let outputs = engine
        .run(Source::bytes(&base, ImageFormat::Png), &recipe)
        .unwrap();
    assert_eq!(outputs.report.decoder_requests, 1);
    assert_eq!(outputs.targets.len(), 5);

    // Check every target matches standalone `transcode` byte-for-byte!
    for target in &outputs.targets {
        let expected_layers: Vec<CompositeLayer> = if target.variant_index == 0 {
            vec![layer_wm.clone()]
        } else {
            vec![layer_wm.clone(), layer_badge.clone()]
        };
        assert_eq!(target.report.composite_layers, expected_layers.len());
        let output_settings = Quality::High
            .resolve_settings(target.format, target.density, recipe.encoder_overrides())
            .unwrap();
        let standalone = transcode(
            &base,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: target.width,
                height: target.height,
            })
            .with_output(output_settings)
            .with_composites(expected_layers),
        )
        .unwrap();
        assert_eq!(
            target.bytes, standalone.bytes,
            "Recipe target mismatch (variant={}, {}x{}, {:?})",
            target.variant_index, target.width, target.height, target.format
        );
    }

    // 3. Canonical JSON / hash: uncomposited recipe hash is unchanged; adding or changing a composite changes hash.
    let plain_recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([64])
        .formats([OutputFormat::Png]);
    assert!(!plain_recipe.canonical_json().contains("composites"));
    let comp_a = plain_recipe.clone().with_composite(layer_wm.clone());
    let comp_b = plain_recipe
        .clone()
        .with_composite(layer_wm.clone().with_offset(-5, -4));
    assert_ne!(plain_recipe.hash(), comp_a.hash());
    assert_ne!(comp_a.hash(), comp_b.hash());
}

/// CLI `--composite=<path>` with gravity, offset, and opacity executes end-to-end
/// and matches the Rust API byte-for-byte.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn cli_composite_flags_run_end_to_end_and_match_api() {
    use ferrisma::pipeline::PngOptions;
    use std::process::ExitCode;

    let dir = std::env::temp_dir().join(format!("ferrisma-cli-composite-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let base_path = dir.join("base.png");
    let mark_path = dir.join("mark.png");
    let out_path = dir.join("out.png");

    let base_bytes = build_srgb_png(16, 16, 2, &[20, 30, 40].repeat(16 * 16));
    let mark_bytes = build_srgb_png(6, 4, 6, &[255, 255, 255, 200].repeat(6 * 4));
    std::fs::write(&base_path, &base_bytes).unwrap();
    std::fs::write(&mark_path, &mark_bytes).unwrap();

    let args: Vec<String> = vec![
        "ferrisma".into(),
        base_path.to_string_lossy().into_owned(),
        out_path.to_string_lossy().into_owned(),
        "16".into(),
        "16".into(),
        format!("--composite={}", mark_path.display()),
        "--composite-gravity=bottom-right".into(),
        "--composite-offset=-2,-1".into(),
        "--composite-opacity=0.5".into(),
    ];
    let code = ferrisma::cli::main(&args, None);
    assert_eq!(code, ExitCode::SUCCESS);

    let cli_bytes = std::fs::read(&out_path).unwrap();
    let api_out = transcode(
        &base_bytes,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(
            CompositeLayer::new(CompositeSource::path(&mark_path))
                .with_gravity(CompositeGravity::BottomRight)
                .with_offset(-2, -1)
                .with_opacity(0.5),
        ),
    )
    .unwrap();
    assert_eq!(cli_bytes, api_out.bytes);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Overlays honor the parent pipeline's `InputProfilePolicy`: untagged overlays
/// fail closed under `Strict` (`ColorSignalMissing`) and succeed under
/// `AssumeSrgbIfMissing`; ICC-tagged overlays require `UseRenderedIcc`
/// (`RenderedIccRequiresOptIn` otherwise) and report `Discarded::IccProfile`.
#[cfg(all(
    feature = "png-read",
    feature = "png-write",
    feature = "jpeg-read",
    feature = "icc"
))]
#[test]
fn untagged_and_icc_overlays_honor_parent_profile_policy() {
    use ferrisma::pipeline::{Discarded, InputProfilePolicy, PngOptions, RefusalReason};

    let base = build_srgb_png(32, 32, 2, &[40, 40, 40].repeat(32 * 32));
    let untagged_jpg = std::fs::read("tests/fixtures/sample.jpg").unwrap();
    let icc_jpg =
        std::fs::read("codecs/libavif-rs/upstream/libavif/tests/data/paris_exif_xmp_icc.jpg")
            .unwrap();

    // Untagged overlay under Strict -> ColorSignalMissing
    let err_untagged = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 32,
            height: 32,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_profile_policy(InputProfilePolicy::Strict)
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            untagged_jpg.clone(),
            ImageFormat::Jpeg,
        ))),
    )
    .unwrap_err();
    assert_eq!(err_untagged.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(
        err_untagged.refusal_reason(),
        Some(RefusalReason::ColorSignalMissing)
    );

    // Same untagged overlay under AssumeSrgbIfMissing succeeds!
    let ok_untagged = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 32,
            height: 32,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            untagged_jpg,
            ImageFormat::Jpeg,
        ))),
    )
    .unwrap();
    assert_eq!(ok_untagged.report.composite_layers, 1);

    // ICC-tagged overlay under Strict -> RenderedIccRequiresOptIn
    let err_icc = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 32,
            height: 32,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_profile_policy(InputProfilePolicy::Strict)
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            icc_jpg.clone(),
            ImageFormat::Jpeg,
        ))),
    )
    .unwrap_err();
    assert_eq!(err_icc.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(
        err_icc.refusal_reason(),
        Some(RefusalReason::RenderedIccRequiresOptIn)
    );

    // Same ICC-tagged overlay under UseRenderedIcc succeeds and reports IccProfile + Exif + Xmp discards!
    let ok_icc = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 32,
            height: 32,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            icc_jpg,
            ImageFormat::Jpeg,
        ))),
    )
    .unwrap();
    assert!(ok_icc.report.discarded.contains(Discarded::IccProfile));
    assert!(ok_icc.report.discarded.contains(Discarded::Exif));
    assert!(ok_icc.report.discarded.contains(Discarded::Xmp));
}

/// Overlay using a disabled codec Cargo feature fails closed with `FeatureDisabled`.
#[cfg(all(
    feature = "png-read",
    feature = "png-write",
    not(feature = "avif-read")
))]
#[test]
fn disabled_overlay_codec_feature_fails_closed() {
    use ferrisma::pipeline::PngOptions;

    let base = build_srgb_png(8, 8, 2, &[0_u8; 8 * 8 * 3]);
    let err = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            vec![0_u8; 16],
            ImageFormat::Avif,
        ))),
    )
    .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::FeatureDisabled);
}

/// Regression tests for ADR-0021 precision bounds under compositing:
/// 1. 5x1 Lanczos3 -> 4x1 where resampled alpha crosses zero (-4.4e-9 in `F32`
///    vs +5.0e-10 in `F64Reference`) with 50% opaque black overlay.
/// 2. 50,000x1 opaque white Area -> 1x1 with 50% opaque black overlay (scalar
///    and default kernels).
///
/// Both must agree within `<= 1` code between `F32` and `F64Reference` at both
/// 8-bit and 16-bit across both `transcode` and `Recipe`.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn lanczos3_zero_crossing_alpha_and_long_tap_area_meet_adr_0021_bound() {
    use ferrisma::pipeline::{BitDepth, KernelLevel, PngOptions, ResizeFilter, WorkingPrecision};
    use ferrisma::recipe::EncoderOverrides;

    let engine = Engine::new(Threads::ONE).unwrap();
    let black_overlay = build_srgb_png(4, 1, 6, &[0, 0, 0, 255].repeat(4));
    let layer = CompositeLayer::new(CompositeSource::bytes(black_overlay, ImageFormat::Png))
        .with_opacity(0.5);

    // 1. 5x1 Lanczos3 -> 4x1 counterexample (8-bit and 16-bit, transcode + Recipe)
    let base_5x1 = build_srgb_png(
        5,
        1,
        6,
        &[
            0, 0, 0, 1, // px 0
            255, 0, 0, 63, // px 1
            0, 0, 0, 174, // px 2
            0, 0, 0, 44, // px 3
            0, 0, 0, 0, // px 4
        ],
    );
    for depth in [8_u8, 16_u8] {
        let png_opts = PngOptions::default().with_depth(BitDepth::Exact(depth));
        let run_tx = |precision| {
            transcode(
                &base_5x1,
                ImageFormat::Png,
                &TransformOptions::new(OutputGeometry::Exact {
                    width: 4,
                    height: 1,
                })
                .with_filter(ResizeFilter::Lanczos3)
                .with_output(OutputSettings::Png(png_opts.clone()))
                .with_precision(precision)
                .with_composite(layer.clone()),
            )
            .unwrap()
            .bytes
        };
        let run_recipe = |precision| {
            let recipe = Recipe::new()
                .variant(RecipeCrop::full())
                .widths([4])
                .formats([OutputFormat::Png])
                .with_filter(ResizeFilter::Lanczos3)
                .with_precision(precision)
                .with_encoder_overrides(EncoderOverrides::default().with_png(png_opts.clone()))
                .with_composite(layer.clone());
            engine
                .run(Source::bytes(&base_5x1, ImageFormat::Png), &recipe)
                .unwrap()
                .targets
                .pop()
                .unwrap()
                .bytes
        };
        let tx32 = run_tx(WorkingPrecision::F32);
        let tx64 = run_tx(WorkingPrecision::F64Reference);
        let rec32 = run_recipe(WorkingPrecision::F32);
        let rec64 = run_recipe(WorkingPrecision::F64Reference);
        assert_eq!(tx32, rec32, "Lanczos3 {depth}b F32 recipe/transcode parity");
        assert_eq!(tx64, rec64, "Lanczos3 {depth}b F64 recipe/transcode parity");
        if depth == 8 {
            let (_, _, p32) = decode_png_rgba8(&tx32);
            let (_, _, p64) = decode_png_rgba8(&tx64);
            for (a, b) in p32.as_chunks::<4>().0.iter().zip(p64.as_chunks::<4>().0) {
                for c in 0..4 {
                    assert!(
                        a[c].abs_diff(b[c]) <= 1,
                        "Lanczos3 8b ch{c}: f32={a:?} vs f64={b:?}"
                    );
                }
            }
        } else {
            let (_, _, p32) = decode_png_rgba16(&tx32);
            let (_, _, p64) = decode_png_rgba16(&tx64);
            for (a, b) in p32.as_chunks::<4>().0.iter().zip(p64.as_chunks::<4>().0) {
                for c in 0..4 {
                    assert!(
                        a[c].abs_diff(b[c]) <= 1,
                        "Lanczos3 16b ch{c}: f32={a:?} vs f64={b:?}"
                    );
                }
            }
        }
    }

    // 2. 50,000x1 opaque white -> 1x1 Area + 50% black overlay (8-bit and 16-bit, scalar & default)
    let base_50k = build_srgb_png(50_000, 1, 2, &vec![255_u8; 50_000 * 3]);
    let black_1x1 = build_srgb_png(1, 1, 6, &[0, 0, 0, 255]);
    let layer_1x1 =
        CompositeLayer::new(CompositeSource::bytes(black_1x1, ImageFormat::Png)).with_opacity(0.5);
    for depth in [8_u8, 16_u8] {
        let png_opts = PngOptions::default().with_depth(BitDepth::Exact(depth));
        let tx32_scalar = transcode(
            &base_50k,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 1,
                height: 1,
            })
            .with_filter(ResizeFilter::Area)
            .with_kernel_level_ceiling(Some(KernelLevel::Scalar))
            .with_output(OutputSettings::Png(png_opts.clone()))
            .with_precision(WorkingPrecision::F32)
            .with_composite(layer_1x1.clone()),
        )
        .unwrap()
        .bytes;
        let tx64 = transcode(
            &base_50k,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 1,
                height: 1,
            })
            .with_filter(ResizeFilter::Area)
            .with_output(OutputSettings::Png(png_opts.clone()))
            .with_precision(WorkingPrecision::F64Reference)
            .with_composite(layer_1x1.clone()),
        )
        .unwrap()
        .bytes;
        let rec32 = {
            let recipe = Recipe::new()
                .variant(RecipeCrop::full())
                .widths([1])
                .formats([OutputFormat::Png])
                .with_filter(ResizeFilter::Area)
                .with_kernel_level_ceiling(Some(KernelLevel::Scalar))
                .with_precision(WorkingPrecision::F32)
                .with_encoder_overrides(EncoderOverrides::default().with_png(png_opts))
                .with_composite(layer_1x1.clone());
            engine
                .run(Source::bytes(&base_50k, ImageFormat::Png), &recipe)
                .unwrap()
                .targets
                .pop()
                .unwrap()
                .bytes
        };
        assert_eq!(tx32_scalar, tx64, "50k Area {depth}b F32 vs F64 parity");
        assert_eq!(tx32_scalar, rec32, "50k Area {depth}b recipe parity");
    }
}

/// File-backed overlays stream into `MemoryBudget` in bounded chunks and check
/// cancellation, while caller-owned `CompositeSource::Bytes` borrows without
/// reserving the compressed buffer.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn file_backed_overlay_charges_compressed_bytes_to_budget_and_checks_cancellation() {
    use ferrisma::pipeline::{CancellationToken, PngOptions};

    let base = build_srgb_png(8, 8, 2, &[10_u8; 8 * 8 * 3]);
    // Small 4x4 PNG carrying a 180 KiB benign text chunk so compressed size
    // (~180 KiB) dominates decoded linear RGBA size (4 * 4 * 16 = 256 B).
    let mut text_payload = b"Comment\0".to_vec();
    text_payload.extend(std::iter::repeat_n(b'A', 180 * 1024));
    let padded_overlay = build_srgb_png_ex(
        4,
        4,
        8,
        2,
        &[200_u8; 4 * 4 * 3],
        &[(*b"tEXt", text_payload)],
    );
    assert!(padded_overlay.len() > 180 * 1024);

    let dir = std::env::temp_dir().join(format!(
        "ferrisma-composite-budget-file-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let overlay_path = dir.join("padded.png");
    std::fs::write(&overlay_path, &padded_overlay).unwrap();

    // 128 KiB budget fits the decoded 8x8 base + 4x4 overlay, but CANNOT fit
    // buffering the 180 KiB compressed file from disk.
    let file_err = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_max_managed_bytes(128 * 1024)
        .with_composite(CompositeLayer::new(CompositeSource::path(&overlay_path))),
    )
    .unwrap_err();
    assert_eq!(file_err.kind(), ProcessingErrorKind::ResourceExhausted);

    // Caller-owned `Bytes` borrows allocation-free and succeeds under the same 128 KiB budget.
    let bytes_ok = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_max_managed_bytes(128 * 1024)
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            padded_overlay.clone(),
            ImageFormat::Png,
        ))),
    )
    .unwrap();
    assert_eq!(bytes_ok.report.overlay_decoder_requests, 1);
    assert_eq!(bytes_ok.report.overlay_buffer_bytes, 4 * 4 * 16);

    // Pre-cancelled token fails closed with Cancelled on both Path and Bytes overlays.
    let token = CancellationToken::new();
    token.cancel();
    for src in [
        CompositeSource::path(&overlay_path),
        CompositeSource::bytes(padded_overlay, ImageFormat::Png),
    ] {
        let err = transcode(
            &base,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 8,
                height: 8,
            })
            .with_output(OutputSettings::Png(PngOptions::default()))
            .with_cancellation_token(Some(token.clone()))
            .with_composite(CompositeLayer::new(src)),
        )
        .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::Cancelled);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Two same-size variants with different overlays cannot use the identity
/// bypass; worker admission scales down cleanly under a tight budget permitting
/// only one active resize across both `Engine::run` and `Engine::run_batch`.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn recipe_same_size_different_overlays_tight_budget_run_and_run_batch() {
    use ferrisma::pipeline::PngOptions;
    use ferrisma::recipe::{RecipeBatchItem, RecipeLimits};
    use std::num::NonZeroUsize;

    let base = build_srgb_png(128, 128, 2, &[60, 80, 100].repeat(128 * 128));
    let mark_a = build_srgb_png(16, 16, 6, &[255, 0, 0, 160].repeat(16 * 16));
    let mark_b = build_srgb_png(16, 16, 6, &[0, 255, 0, 160].repeat(16 * 16));
    let layer_a = CompositeLayer::new(CompositeSource::bytes(mark_a, ImageFormat::Png))
        .with_gravity(CompositeGravity::TopLeft);
    let layer_b = CompositeLayer::new(CompositeSource::bytes(mark_b, ImageFormat::Png))
        .with_gravity(CompositeGravity::BottomRight);

    let make_recipe = |budget_bytes: usize| {
        Recipe::new()
            .variant(RecipeCrop::full())
            .widths([128])
            .formats([OutputFormat::Png])
            .variant_composite(layer_a.clone())
            .variant(RecipeCrop::full())
            .widths([128])
            .formats([OutputFormat::Png])
            .variant_composite(layer_b.clone())
            .with_limits(RecipeLimits::default().with_max_managed_bytes(budget_bytes))
    };

    // Measure single-threaded sequential peak, then pin budget tightly enough
    // that 1 active resize succeeds while 2 concurrent resizes would overflow.
    let seq_engine = Engine::new(Threads::ONE).unwrap();
    let probe = seq_engine
        .run(
            Source::bytes(&base, ImageFormat::Png),
            &make_recipe(16 * 1024 * 1024),
        )
        .unwrap();
    let tight_budget = probe.report.peak_managed_bytes + 4096;
    let tight_recipe = make_recipe(tight_budget);

    let par_engine = Engine::new(Threads::Count(NonZeroUsize::new(4).unwrap())).unwrap();
    let run_out = par_engine
        .run(Source::bytes(&base, ImageFormat::Png), &tight_recipe)
        .unwrap();
    assert_eq!(run_out.targets.len(), 2);
    assert_eq!(run_out.report.overlay_decoder_requests, 2);
    assert_eq!(run_out.report.overlay_buffer_bytes, 2 * 16 * 16 * 16);

    // Same tight budget through `Engine::run_batch` with two items.
    let batch = par_engine.run_batch(&[
        RecipeBatchItem::new(Source::bytes(&base, ImageFormat::Png), &tight_recipe),
        RecipeBatchItem::new(Source::bytes(&base, ImageFormat::Png), &tight_recipe),
    ]);
    assert_eq!(batch.len(), 2);
    for item in &batch {
        let out = item.as_ref().unwrap();
        assert_eq!(out.targets.len(), 2);
        assert_eq!(out.targets[0].bytes, run_out.targets[0].bytes);
        assert_eq!(out.targets[1].bytes, run_out.targets[1].bytes);
    }

    // Verify byte-parity with standalone `transcode`.
    for (idx, layer) in [layer_a, layer_b].into_iter().enumerate() {
        let tx = transcode(
            &base,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 128,
                height: 128,
            })
            .with_output(OutputSettings::Png(PngOptions::default()))
            .with_composite(layer),
        )
        .unwrap();
        assert_eq!(run_out.targets[idx].bytes, tx.bytes);
    }
}

/// Mixed-precision recipes allocate ONLY the required precision (`F32` or
/// `F64Reference`) per distinct overlay source instead of allocating both
/// representations for every overlay.
#[cfg(all(feature = "png-read", feature = "png-write", feature = "webp-write"))]
#[test]
fn mixed_precision_recipe_allocates_only_required_overlay_precision_per_source() {
    // 16-bit base: WebP target stays 8-bit (`F32`), PNG target stays 16-bit (promotes to `F64Reference`).
    let base16 = build_srgb_png_16(16, 16, 2, &[10_000_u16; 16 * 16 * 3]);
    let overlay_f32_only = build_srgb_png(32, 32, 6, &[255, 0, 0, 128].repeat(32 * 32));
    let overlay_f64_only = build_srgb_png(32, 32, 6, &[0, 255, 0, 128].repeat(32 * 32));
    let overlay_shared = build_srgb_png(16, 16, 6, &[0, 0, 255, 128].repeat(16 * 16));

    let recipe = Recipe::new()
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            overlay_shared,
            ImageFormat::Png,
        )))
        .variant(RecipeCrop::full())
        .widths([16])
        .formats([OutputFormat::WebP])
        .variant_composite(CompositeLayer::new(CompositeSource::bytes(
            overlay_f32_only,
            ImageFormat::Png,
        )))
        .variant(RecipeCrop::full())
        .widths([16])
        .formats([OutputFormat::Png])
        .variant_composite(CompositeLayer::new(CompositeSource::bytes(
            overlay_f64_only,
            ImageFormat::Png,
        )));

    let engine = Engine::new(Threads::ONE).unwrap();
    let out = engine
        .run(Source::bytes(&base16, ImageFormat::Png), &recipe)
        .unwrap();

    // Shared 16x16 needs both F32 + F64: 256 * (16 + 32) = 12,288 B
    // WebP-only 32x32 needs ONLY F32: 1024 * 16 = 16,384 B
    // PNG-only 32x32 needs ONLY F64: 1024 * 32 = 32,768 B
    let expected_total = 16 * 16 * (16 + 32) + 32 * 32 * 16 + 32 * 32 * 32;
    assert_eq!(out.report.overlay_decoder_requests, 3);
    assert_eq!(out.report.overlay_buffer_bytes, expected_total);
    assert_eq!(out.targets[0].report.overlay_decoder_requests, 2);
    assert_eq!(
        out.targets[0].report.overlay_buffer_bytes,
        16 * 16 * 16 + 32 * 32 * 16
    );
    assert_eq!(out.targets[1].report.overlay_decoder_requests, 2);
    assert_eq!(
        out.targets[1].report.overlay_buffer_bytes,
        16 * 16 * 32 + 32 * 32 * 32
    );
}

/// Overlay `Discarded::HiddenColor`, overlay `Discarded::PrecisionReduced`,
/// overlay `max_input_pixels` refusal, and deduplicated overlay accounting.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn overlay_hidden_color_precision_reduced_and_pixel_limit_reporting() {
    use ferrisma::pipeline::{BitDepth, Discarded, PngOptions};

    let base8 = build_srgb_png(8, 8, 2, &[40_u8; 8 * 8 * 3]);

    // 1. Overlay with hidden RGB behind alpha == 0 reports Discarded::HiddenColor
    let hidden_overlay = build_srgb_png(4, 4, 6, &[200, 100, 50, 0].repeat(16));
    let out_hidden = transcode(
        &base8,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            hidden_overlay.clone(),
            ImageFormat::Png,
        )))
        // Duplicate identical source placed twice -> 2 composite layers, 1 decode!
        .with_composite(
            CompositeLayer::new(CompositeSource::bytes(hidden_overlay, ImageFormat::Png))
                .with_gravity(CompositeGravity::BottomRight),
        ),
    )
    .unwrap();
    assert!(out_hidden.report.discarded.contains(Discarded::HiddenColor));
    assert_eq!(out_hidden.report.composite_layers, 2);
    assert_eq!(out_hidden.report.overlay_decoder_requests, 1);
    assert_eq!(out_hidden.report.overlay_buffer_bytes, 4 * 4 * 16);

    // 2. 16-bit overlay onto 8-bit base writing 8-bit PNG reports PrecisionReduced,
    //    while explicit 16-bit PNG output does NOT report PrecisionReduced.
    let overlay16 = build_srgb_png_16(4, 4, 6, &[40_000, 20_000, 10_000, 32_768].repeat(16));
    let out_8 = transcode(
        &base8,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(8)),
        ))
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            overlay16.clone(),
            ImageFormat::Png,
        ))),
    )
    .unwrap();
    assert!(out_8.report.discarded.contains(Discarded::PrecisionReduced));

    let out_16 = transcode(
        &base8,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(16)),
        ))
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            overlay16,
            ImageFormat::Png,
        ))),
    )
    .unwrap();
    assert!(
        !out_16
            .report
            .discarded
            .contains(Discarded::PrecisionReduced)
    );

    // 3. Overlay exceeding max_input_pixels fails closed with InputLimitExceeded.
    let big_overlay = build_srgb_png(32, 32, 2, &[255_u8; 32 * 32 * 3]);
    let limit_err = transcode(
        &base8,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_max_input_pixels(256)
        .with_composite(CompositeLayer::new(CompositeSource::bytes(
            big_overlay,
            ImageFormat::Png,
        ))),
    )
    .unwrap_err();
    assert_eq!(limit_err.kind(), ProcessingErrorKind::InputLimitExceeded);
}

/// File-backed overlay just above a power-of-two size (`128 KiB + 1 byte`)
/// pre-reserves its exact file length so tight budgets retain headroom for
/// decoded overlay pixels; and trailing-slash paths (`mark.png` vs `mark.png/`)
/// never deduplicate onto the valid file.
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn file_backed_overlay_exact_length_budget_and_trailing_slash_no_dedup() {
    use ferrisma::pipeline::PngOptions;

    let base = build_srgb_png(8, 8, 2, &[20_u8; 8 * 8 * 3]);

    // Build a valid 16x16 RGBA PNG whose exact compressed file length is
    // 128 KiB + 1 byte (131,073 B): decoded linear RGBA is 16*16*16 = 4,096 B.
    let base_overlay = build_srgb_png(16, 16, 6, &[255, 128, 0, 180].repeat(16 * 16));
    let target_len = 128 * 1024 + 1;
    // tEXt chunk overhead = 12 bytes (len + type + crc) + 8 bytes ("Comment\0").
    let pad_len = target_len - base_overlay.len() - 20;
    let mut text_payload = b"Comment\0".to_vec();
    text_payload.extend(std::iter::repeat_n(b'P', pad_len));
    let exact_overlay = build_srgb_png_ex(
        16,
        16,
        8,
        6,
        &[255, 128, 0, 180].repeat(16 * 16),
        &[(*b"tEXt", text_payload)],
    );
    assert_eq!(exact_overlay.len(), target_len);

    let dir = std::env::temp_dir().join(format!(
        "ferrisma-composite-exact-len-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mark_path = dir.join("mark.png");
    std::fs::write(&mark_path, &exact_overlay).unwrap();

    // Budget = 192 KiB: enough for exact 128 KiB + 1 B compressed file + PNG
    // decode scratch + 4 KiB linear RGBA, whereas geometric 256 KiB doubling
    // would grab all 192 KiB and starve decoding.
    let ok = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_max_managed_bytes(192 * 1024)
        .with_composite(CompositeLayer::new(CompositeSource::path(&mark_path))),
    )
    .unwrap();
    assert_eq!(ok.report.overlay_decoder_requests, 1);
    assert_eq!(ok.report.overlay_buffer_bytes, 16 * 16 * 16);

    // Trailing slash (`mark.png/`) must NOT deduplicate with valid `mark.png`
    // in `transcode` or `Recipe` and must fail cleanly with `Io`.
    let mut trailing_os = mark_path.as_os_str().to_os_string();
    trailing_os.push(std::path::MAIN_SEPARATOR_STR);
    let trailing_path = std::path::PathBuf::from(trailing_os);

    let tx_err = transcode(
        &base,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(CompositeLayer::new(CompositeSource::path(&mark_path)))
        .with_composite(CompositeLayer::new(CompositeSource::path(&trailing_path))),
    )
    .unwrap_err();
    assert_eq!(tx_err.kind(), ProcessingErrorKind::Io);

    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([8])
        .formats([OutputFormat::Png])
        .variant_composite(CompositeLayer::new(CompositeSource::path(&mark_path)))
        .variant(RecipeCrop::full())
        .widths([8])
        .formats([OutputFormat::Png])
        .variant_composite(CompositeLayer::new(CompositeSource::path(&trailing_path)));
    let rec_err = engine
        .run(Source::bytes(&base, ImageFormat::Png), &recipe)
        .unwrap_err();
    assert_eq!(rec_err.kind(), ProcessingErrorKind::Io);

    let _ = std::fs::remove_dir_all(&dir);
}
