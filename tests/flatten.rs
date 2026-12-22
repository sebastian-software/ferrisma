//! Integration tests for opt-in linear-light alpha flattening (ADR-0054).

#[cfg(any(
    feature = "png-read",
    all(feature = "avif-read", feature = "avif-write")
))]
use ferrisma::pipeline::OutputSettings;
use ferrisma::pipeline::{
    FlattenOptions, OutputFormat, OutputGeometry, ProcessingErrorKind, TransformOptions,
};
use ferrisma::recipe::{Crop as RecipeCrop, Quality, Recipe, Variant};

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

/// Build an 8-bit or 16-bit PNG with custom extra chunks (e.g., `sRGB` or `cICP`).
#[cfg(feature = "png-read")]
fn build_png(
    width: u32,
    height: u32,
    bit_depth: u8,
    color_type: u8,
    extra_chunks: &[([u8; 4], &[u8])],
    raw_samples_be: &[u8],
) -> Vec<u8> {
    let channels: usize = match color_type {
        0 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => panic!("unsupported color_type {color_type}"),
    };
    let bytes_per_sample = usize::from(bit_depth / 8);
    let row_bytes = usize::try_from(width).unwrap() * channels * bytes_per_sample;
    assert_eq!(
        raw_samples_be.len(),
        row_bytes * usize::try_from(height).unwrap()
    );
    let mut raw = Vec::with_capacity((row_bytes + 1) * usize::try_from(height).unwrap());
    for row in raw_samples_be.chunks_exact(row_bytes) {
        raw.push(0); // Filter None
        raw.extend_from_slice(row);
    }

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(bit_depth);
    ihdr.push(color_type);
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);

    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    png.extend_from_slice(&png_chunk(*b"IHDR", &ihdr));
    for &(tag, payload) in extra_chunks {
        png.extend_from_slice(&png_chunk(tag, payload));
    }
    png.extend_from_slice(&png_chunk(*b"IDAT", &zlib_stored(&raw)));
    png.extend_from_slice(&png_chunk(*b"IEND", &[]));
    png
}

#[cfg(feature = "png-read")]
fn build_srgb_png8(width: u32, height: u32, color_type: u8, pixels: &[u8]) -> Vec<u8> {
    build_png(width, height, 8, color_type, &[(*b"sRGB", &[1])], pixels)
}

#[cfg(feature = "png-read")]
fn build_srgb_png16(width: u32, height: u32, color_type: u8, samples: &[u16]) -> Vec<u8> {
    let mut be = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        be.extend_from_slice(&s.to_be_bytes());
    }
    build_png(width, height, 16, color_type, &[(*b"sRGB", &[1])], &be)
}

#[cfg(feature = "png-read")]
struct CaptureAnyDepth {
    rows_u8: std::sync::Mutex<Vec<u8>>,
    rows_u16: std::sync::Mutex<Vec<u16>>,
    has_alpha: std::sync::Mutex<Option<bool>>,
    depth: std::sync::Mutex<u8>,
}

#[cfg(feature = "png-read")]
impl CaptureAnyDepth {
    fn new() -> Self {
        Self {
            rows_u8: std::sync::Mutex::new(Vec::new()),
            rows_u16: std::sync::Mutex::new(Vec::new()),
            has_alpha: std::sync::Mutex::new(None),
            depth: std::sync::Mutex::new(0),
        }
    }

    fn take_u8(&self) -> Vec<u8> {
        std::mem::take(&mut self.rows_u8.lock().unwrap())
    }

    fn take_u16(&self) -> Vec<u16> {
        std::mem::take(&mut self.rows_u16.lock().unwrap())
    }

    fn has_alpha(&self) -> bool {
        self.has_alpha.lock().unwrap().unwrap()
    }
}

#[cfg(feature = "png-read")]
struct CaptureAnyDepthRows<'a>(&'a CaptureAnyDepth);

#[cfg(feature = "png-read")]
impl ferrisma::pipeline::EncoderBackend for CaptureAnyDepth {
    fn format(&self) -> OutputFormat {
        OutputFormat::Avif
    }

    fn name(&self) -> &'static str {
        "test-capture-any-depth"
    }

    fn row_depths(&self) -> &'static [u8] {
        &[8, 10, 12, 16]
    }

    fn begin(
        &self,
        request: &ferrisma::pipeline::EncodeRequest,
    ) -> Result<Box<dyn ferrisma::pipeline::RowEncoder + '_>, ferrisma::pipeline::EncodeError> {
        self.rows_u8.lock().unwrap().clear();
        self.rows_u16.lock().unwrap().clear();
        *self.has_alpha.lock().unwrap() = Some(request.has_alpha);
        *self.depth.lock().unwrap() = request.depth;
        Ok(Box::new(CaptureAnyDepthRows(self)))
    }
}

#[cfg(feature = "png-read")]
impl ferrisma::pipeline::RowEncoder for CaptureAnyDepthRows<'_> {
    fn write_row(&mut self, _: u32, row: &[u8]) -> Result<(), ferrisma::pipeline::EncodeError> {
        self.0.rows_u8.lock().unwrap().extend_from_slice(row);
        Ok(())
    }

    fn write_row_u16(
        &mut self,
        _: u32,
        row: &[u16],
    ) -> Result<(), ferrisma::pipeline::EncodeError> {
        self.0.rows_u16.lock().unwrap().extend_from_slice(row);
        Ok(())
    }

    fn finish(
        self: Box<Self>,
    ) -> Result<ferrisma::pipeline::EncodedImage, ferrisma::pipeline::EncodeError> {
        Ok(ferrisma::pipeline::EncodedImage::new(
            OutputFormat::Avif,
            Vec::new(),
            0,
            false,
        ))
    }
}

#[test]
fn flatten_options_api_hex_validation_and_recipe_hash() {
    let white = FlattenOptions::white();
    let black = FlattenOptions::black();
    assert_eq!(white, FlattenOptions::rgb(255, 255, 255));
    assert_eq!(black, FlattenOptions::rgb(0, 0, 0));
    assert_eq!(FlattenOptions::default(), white);
    assert!(white.is_achromatic());
    assert!(black.is_achromatic());
    assert!(!FlattenOptions::rgb(255, 254, 255).is_achromatic());

    assert_eq!(FlattenOptions::from_hex("#fff").unwrap(), white);
    assert_eq!(FlattenOptions::from_hex("000").unwrap(), black);
    assert_eq!(
        FlattenOptions::from_hex("#1A2b3C").unwrap(),
        FlattenOptions::rgb(0x1a, 0x2b, 0x3c)
    );
    assert_eq!(
        FlattenOptions::from_hex("abcdef").unwrap(),
        FlattenOptions::rgb(0xab, 0xcd, 0xef)
    );

    for bad in ["", "#", "#12", "#1234", "#12345678", "#zzzzzz", "white"] {
        assert_eq!(
            FlattenOptions::from_hex(bad).unwrap_err().kind(),
            ProcessingErrorKind::InvalidOptions,
            "bad hex {bad:?}"
        );
    }

    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    });
    assert_eq!(opts.flatten(), None);
    let opts = opts.with_flatten(Some(white));
    assert_eq!(opts.flatten(), Some(white));

    // Recipe canonical JSON omits flatten when None (preserving existing hashes).
    let base_recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([320])
        .formats([OutputFormat::WebP])
        .quality(Quality::High);
    assert!(!base_recipe.canonical_json().contains("flatten"));

    // Recipe-wide flatten and equivalent per-variant flatten produce identical hashes.
    let recipe_wide = base_recipe.clone().with_flatten(Some(white));
    let per_variant = Recipe::new().with_variant(
        Variant::new(RecipeCrop::full())
            .with_widths([320])
            .with_formats([OutputFormat::WebP])
            .with_quality(Quality::High)
            .with_flatten(Some(white)),
    );
    assert_eq!(recipe_wide.canonical_json(), per_variant.canonical_json());
    assert_eq!(recipe_wide.hash(), per_variant.hash());
    assert_ne!(recipe_wide.hash(), base_recipe.hash());

    // Disabling recipe-wide flatten on a variant matches no-flatten hash.
    let disabled_override = base_recipe
        .clone()
        .with_flatten(Some(white))
        .variant_flatten(None);
    assert_eq!(disabled_override.hash(), base_recipe.hash());
}

#[cfg(feature = "png-read")]
#[test]
fn linear_light_source_over_midpoint_is_188_not_128() {
    use ferrisma::pipeline::{Discarded, ImageFormat, Threads, transcode_with};

    // 16-bit RGBA PNG (4x1):
    // px 0: 50% white (65535, 65535, 65535, 32768) -> over black = linear 0.5 -> sRGB8 188!
    // px 1: 50% black (0, 0, 0, 32768) -> over white = linear 0.5 -> sRGB8 188!
    // px 2: 0% hidden bright magenta (65535, 0, 65535, 0) -> pure background + HiddenColor!
    // px 3: 100% opaque blue (0, 0, 65535, 65535) -> exact (0, 0, 255)!
    let samples: Vec<u16> = vec![
        65535, 65535, 65535, 32768, //
        0, 0, 0, 32768, //
        65535, 0, 65535, 0, //
        0, 0, 65535, 65535, //
    ];
    let png = build_srgb_png16(4, 1, 6, &samples);

    // Flatten over black.
    let capture = support::backends::Capture::new();
    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 1,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_flatten(Some(FlattenOptions::black()))
    .with_transform_threads(Threads::ONE);
    let out = transcode_with(&png, ImageFormat::Png, &opts, &capture).unwrap();
    assert_eq!(out.report.flatten, Some(FlattenOptions::black()));
    assert!(out.report.discarded.contains(Discarded::HiddenColor));
    let rows = capture.into_rows();
    // px 0: linear 0.5 -> sRGB8 188 (NOT gamma 128!).
    assert_eq!(&rows[0..4], &[188, 188, 188, 255]);
    // px 1: 50% black over black -> 0.
    assert_eq!(&rows[4..8], &[0, 0, 0, 255]);
    // px 2: 0% alpha over black -> pure black (hidden magenta discarded).
    assert_eq!(&rows[8..12], &[0, 0, 0, 255]);
    // px 3: opaque blue preserved.
    assert_eq!(&rows[12..16], &[0, 0, 255, 255]);

    // Flatten over white.
    let capture = support::backends::Capture::new();
    let opts_white = opts.with_flatten(Some(FlattenOptions::white()));
    let out = transcode_with(&png, ImageFormat::Png, &opts_white, &capture).unwrap();
    assert_eq!(out.report.flatten, Some(FlattenOptions::white()));
    let rows = capture.into_rows();
    // px 0: 50% white over white -> 255.
    assert_eq!(&rows[0..4], &[255, 255, 255, 255]);
    // px 1: 50% black over white -> linear 0.5 -> sRGB8 188!
    assert_eq!(&rows[4..8], &[188, 188, 188, 255]);
    // px 2: 0% alpha over white -> pure white.
    assert_eq!(&rows[8..12], &[255, 255, 255, 255]);
    // px 3: opaque blue preserved.
    assert_eq!(&rows[12..16], &[0, 0, 255, 255]);

    // Flatten over custom color #123456: verify exact background on transparent pixel.
    let custom = FlattenOptions::from_hex("#123456").unwrap();
    let capture = CaptureAnyDepth::new();
    let opts_custom = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 1,
    })
    .with_output(OutputSettings::Avif(
        ferrisma::pipeline::AvifOptions::default()
            .with_depth(ferrisma::pipeline::BitDepth::Exact(8)),
    ))
    .with_flatten(Some(custom))
    .with_transform_threads(Threads::ONE);
    transcode_with(&png, ImageFormat::Png, &opts_custom, &capture).unwrap();
    assert!(!capture.has_alpha());
    let rows = capture.take_u8();
    assert_eq!(&rows[8..12], &[0x12, 0x34, 0x56, 255]);
}

#[cfg(feature = "png-read")]
#[test]
#[allow(clippy::too_many_lines)]
fn f32_matches_f64_reference_within_one_code_for_8bit_and_16bit() {
    use ferrisma::pipeline::{
        AvifOptions, BitDepth, ImageFormat, ResizeFilter, Threads, WorkingPrecision, transcode_with,
    };

    // 256x4 16-bit RGBA PNG exercising near-zero alpha (0, 1, 2, 16, 257),
    // mid-alpha, near-opaque alpha, dark & bright ramps, and high-ratio 128x downscale!
    let width = 256_u32;
    let height = 4_u32;
    let mut samples = Vec::with_capacity((width * height * 4) as usize);
    let alphas: [u16; 8] = [0, 1, 2, 16, 257, 32768, 65278, 65535];
    for y in 0..height {
        for x in 0..width {
            let a = alphas[((x as usize) + (y as usize) * 3) % alphas.len()];
            let r = u16::try_from((x * 257) & 0xFFFF).unwrap();
            let g = u16::try_from(((255 - x) * 257) & 0xFFFF).unwrap();
            let b = u16::try_from(((x * 131 + y * 97) * 257) & 0xFFFF).unwrap();
            samples.extend_from_slice(&[r, g, b, a]);
        }
    }
    let png16 = build_srgb_png16(width, height, 6, &samples);

    let backgrounds = [
        FlattenOptions::white(),
        FlattenOptions::black(),
        FlattenOptions::rgb(17, 133, 219),
    ];
    let geometries = [(256_u32, 4_u32), (32, 4), (2, 2)];

    for bg in backgrounds {
        for &(out_w, out_h) in &geometries {
            for filter in [ResizeFilter::Area, ResizeFilter::Lanczos3] {
                for depth in [8_u8, 16_u8] {
                    let cap_f32 = CaptureAnyDepth::new();
                    let cap_f64 = CaptureAnyDepth::new();
                    let base = TransformOptions::new(OutputGeometry::Exact {
                        width: out_w,
                        height: out_h,
                    })
                    .with_output(OutputSettings::Avif(
                        AvifOptions::default().with_depth(BitDepth::Exact(depth)),
                    ))
                    .with_filter(filter)
                    .with_flatten(Some(bg))
                    .with_transform_threads(Threads::ONE);

                    transcode_with(
                        &png16,
                        ImageFormat::Png,
                        &base.clone().with_precision(WorkingPrecision::F32),
                        &cap_f32,
                    )
                    .unwrap();
                    transcode_with(
                        &png16,
                        ImageFormat::Png,
                        &base.with_precision(WorkingPrecision::F64Reference),
                        &cap_f64,
                    )
                    .unwrap();

                    assert!(!cap_f32.has_alpha());
                    assert!(!cap_f64.has_alpha());

                    if depth == 8 {
                        let a = cap_f32.take_u8();
                        let b = cap_f64.take_u8();
                        assert_eq!(a.len(), b.len());
                        for (px_idx, (pa, pb)) in a
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .zip(b.as_chunks::<4>().0.iter())
                            .enumerate()
                        {
                            assert_eq!(pa[3], 255);
                            assert_eq!(pb[3], 255);
                            for c in 0..3 {
                                let diff = pa[c].abs_diff(pb[c]);
                                assert!(
                                    diff <= 1,
                                    "8-bit diff={diff} > 1 bg={bg} {out_w}x{out_h} {filter:?} px={px_idx} ch={c} f32={} f64={}",
                                    pa[c],
                                    pb[c]
                                );
                            }
                        }
                    } else {
                        let a = cap_f32.take_u16();
                        let b = cap_f64.take_u16();
                        assert_eq!(a.len(), b.len());
                        for (px_idx, (pa, pb)) in a
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .zip(b.as_chunks::<4>().0.iter())
                            .enumerate()
                        {
                            assert_eq!(pa[3], 65535);
                            assert_eq!(pb[3], 65535);
                            for c in 0..3 {
                                let diff = pa[c].abs_diff(pb[c]);
                                assert!(
                                    diff <= 1,
                                    "16-bit diff={diff} > 1 bg={bg} {out_w}x{out_h} {filter:?} px={px_idx} ch={c} f32={} f64={}",
                                    pa[c],
                                    pb[c]
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(all(feature = "png-read", feature = "jpeg-read", feature = "jpeg-write"))]
fn strip_jpeg_app2_segments(jpeg: &[u8]) -> Vec<u8> {
    assert!(jpeg.len() >= 2 && jpeg[0] == 0xFF && jpeg[1] == 0xD8);
    let mut out = Vec::with_capacity(jpeg.len());
    out.extend_from_slice(&jpeg[..2]);
    let mut pos = 2;
    while pos + 1 < jpeg.len() {
        if jpeg[pos] != 0xFF {
            out.extend_from_slice(&jpeg[pos..]);
            break;
        }
        let marker = jpeg[pos + 1];
        if marker == 0xDA || marker == 0xD9 {
            out.extend_from_slice(&jpeg[pos..]);
            break;
        }
        if (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
            out.extend_from_slice(&jpeg[pos..pos + 2]);
            pos += 2;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([jpeg[pos + 2], jpeg[pos + 3]]));
        let end = pos + 2 + len;
        if marker != 0xE2 {
            out.extend_from_slice(&jpeg[pos..end]);
        }
        pos = end;
    }
    out
}

#[cfg(feature = "png-read")]
#[test]
#[allow(clippy::too_many_lines)]
fn lanczos3_alpha_cancellation_and_long_area_resizes_match_f64_reference() {
    use ferrisma::pipeline::{
        AvifOptions, BitDepth, ImageFormat, ResizeFilter, SharpenOptions, Threads,
        WorkingPrecision, transcode_with,
    };

    // 1. Lanczos3 alpha cancellation counterexample (7x1 -> 6x1 over black):
    //    px 2 = (255, 255, 255, 4), px 3 = (255, 255, 255, 42), px 4 = (0, 0, 0, 195),
    //    all others transparent black. Output px 2 has f64 alpha = -5.78e-9 -> 0,
    //    whereas unpromoted f32 had +3.05e-9 -> RGB8 88 / RGB16 22506!
    let mut row7 = [0_u8; 7 * 4];
    row7[2 * 4..3 * 4].copy_from_slice(&[255, 255, 255, 4]);
    row7[3 * 4..4 * 4].copy_from_slice(&[255, 255, 255, 42]);
    row7[4 * 4..5 * 4].copy_from_slice(&[0, 0, 0, 195]);
    let png7 = build_srgb_png8(7, 1, 6, &row7);

    for sharpen in [None, Some(SharpenOptions::new(1.0, 0.5))] {
        for depth in [8_u8, 16_u8] {
            let fast_cap = CaptureAnyDepth::new();
            let ref_cap = CaptureAnyDepth::new();
            let base = TransformOptions::new(OutputGeometry::Exact {
                width: 6,
                height: 1,
            })
            .with_output(OutputSettings::Avif(
                AvifOptions::default().with_depth(BitDepth::Exact(depth)),
            ))
            .with_filter(ResizeFilter::Lanczos3)
            .with_sharpen(sharpen)
            .with_flatten(Some(FlattenOptions::black()))
            .with_transform_threads(Threads::ONE);

            let r_f32 = transcode_with(
                &png7,
                ImageFormat::Png,
                &base.clone().with_precision(WorkingPrecision::F32),
                &fast_cap,
            )
            .unwrap();
            let r_f64 = transcode_with(
                &png7,
                ImageFormat::Png,
                &base.with_precision(WorkingPrecision::F64Reference),
                &ref_cap,
            )
            .unwrap();

            assert_eq!(
                r_f32.report.working_precision,
                WorkingPrecision::F64Reference,
                "flattened Lanczos3 resize must report F64Reference promotion (depth={depth}, sharpen={sharpen:?})"
            );
            assert_eq!(
                r_f64.report.working_precision,
                WorkingPrecision::F64Reference
            );

            if depth == 8 {
                let got = fast_cap.take_u8();
                let exp = ref_cap.take_u8();
                assert_eq!(got, exp, "8-bit Lanczos3 cancellation mismatch");
                assert_eq!(&got[2 * 4..3 * 4], &[0, 0, 0, 255]);
            } else {
                let got = fast_cap.take_u16();
                let exp = ref_cap.take_u16();
                assert_eq!(got, exp, "16-bit Lanczos3 cancellation mismatch");
                assert_eq!(&got[2 * 4..3 * 4], &[0, 0, 0, 65535]);
            }
        }
    }

    // 2. Long Area downscale counterexamples (opaque black RGBA8 over white):
    //    104x104 -> 1x1, 1000x1 -> 1x1, 40000x1 -> 1x1 must all promote to
    //    F64Reference and emit exact black (0) with zero background leakage!
    for (w, h) in [(104_u32, 104_u32), (1000, 1), (40_000, 1)] {
        let mut rgba = vec![0_u8; (w * h * 4) as usize];
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        let png = build_srgb_png8(w, h, 6, &rgba);
        for depth in [8_u8, 16_u8] {
            let cap_f32 = CaptureAnyDepth::new();
            let cap_f64 = CaptureAnyDepth::new();
            let base = TransformOptions::new(OutputGeometry::Exact {
                width: 1,
                height: 1,
            })
            .with_output(OutputSettings::Avif(
                AvifOptions::default().with_depth(BitDepth::Exact(depth)),
            ))
            .with_filter(ResizeFilter::Area)
            .with_flatten(Some(FlattenOptions::white()))
            .with_transform_threads(Threads::ONE);

            let r_f32 = transcode_with(
                &png,
                ImageFormat::Png,
                &base.clone().with_precision(WorkingPrecision::F32),
                &cap_f32,
            )
            .unwrap();
            let r_f64 = transcode_with(
                &png,
                ImageFormat::Png,
                &base.with_precision(WorkingPrecision::F64Reference),
                &cap_f64,
            )
            .unwrap();

            assert_eq!(
                r_f32.report.working_precision,
                WorkingPrecision::F64Reference,
                "long Area {w}x{h} -> 1x1 (depth={depth}) must promote to F64Reference"
            );
            assert_eq!(
                r_f64.report.working_precision,
                WorkingPrecision::F64Reference
            );

            if depth == 8 {
                let got = cap_f32.take_u8();
                let exp = cap_f64.take_u8();
                assert_eq!(got, &[0, 0, 0, 255], "{w}x{h} -> 1x1 8-bit leaked bg");
                assert_eq!(got, exp);
            } else {
                let got = cap_f32.take_u16();
                let exp = cap_f64.take_u16();
                assert_eq!(got, &[0, 0, 0, 65535], "{w}x{h} -> 1x1 16-bit leaked bg");
                assert_eq!(got, exp);
            }
        }
    }
}

#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn lanczos3_alpha_cancellation_recipe_and_batch_match_f64_reference() {
    use ferrisma::pipeline::{
        BitDepth, Engine, ImageFormat, PngOptions, ResizeFilter, Threads, WorkingPrecision,
        transcode,
    };
    use ferrisma::recipe::{EncoderOverrides, RecipeBatchItem, Source};

    let mut row7 = [0_u8; 7 * 4];
    row7[2 * 4..3 * 4].copy_from_slice(&[255, 255, 255, 4]);
    row7[3 * 4..4 * 4].copy_from_slice(&[255, 255, 255, 42]);
    row7[4 * 4..5 * 4].copy_from_slice(&[0, 0, 0, 195]);
    let png7 = build_srgb_png8(7, 1, 6, &row7);

    let engine = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();
    for depth in [8_u8, 16_u8] {
        let png_override = PngOptions::default().with_depth(BitDepth::Exact(depth));
        let recipe = Recipe::new()
            .with_filter(ResizeFilter::Lanczos3)
            .with_flatten(Some(FlattenOptions::black()))
            .with_encoder_overrides(EncoderOverrides::default().with_png(png_override.clone()))
            .variant(RecipeCrop::full())
            .widths([6])
            .formats([OutputFormat::Png]);

        let solo = transcode(
            &png7,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 6,
                height: 1,
            })
            .with_output(OutputSettings::Png(png_override))
            .with_filter(ResizeFilter::Lanczos3)
            .with_flatten(Some(FlattenOptions::black()))
            .with_precision(WorkingPrecision::F64Reference)
            .with_transform_threads(Threads::ONE),
        )
        .unwrap();

        let run_out = engine
            .run(Source::bytes(&png7, ImageFormat::Png), &recipe)
            .unwrap();
        assert_eq!(run_out.targets.len(), 1);
        assert_eq!(
            run_out.targets[0].report.working_precision,
            WorkingPrecision::F64Reference
        );
        assert_eq!(run_out.targets[0].bytes, solo.bytes);

        let batch = engine.run_batch(&[RecipeBatchItem::new(
            Source::bytes(&png7, ImageFormat::Png),
            &recipe,
        )]);
        let batch_out = batch[0].as_ref().unwrap();
        assert_eq!(
            batch_out.targets[0].report.working_precision,
            WorkingPrecision::F64Reference
        );
        assert_eq!(batch_out.targets[0].bytes, solo.bytes);
    }
}

#[cfg(all(feature = "png-read", feature = "png-write", feature = "icc"))]
fn patch_extended_cancelling_icc(base: &[u8]) -> Vec<u8> {
    let mut icc = base.to_vec();
    let tag_count = usize::try_from(u32::from_be_bytes(icc[128..132].try_into().unwrap())).unwrap();
    let write_xyz = |buf: &mut [u8], offset: usize, xyz: [f64; 3]| {
        assert_eq!(&buf[offset..offset + 4], b"XYZ ");
        for (i, &val) in xyz.iter().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            let fixed = (val * 65536.0).round() as i32;
            let start = offset + 8 + i * 4;
            buf[start..start + 4].copy_from_slice(&fixed.to_be_bytes());
        }
    };
    for i in 0..tag_count {
        let entry = 132 + i * 12;
        let sig = &icc[entry..entry + 4];
        let offset = usize::try_from(u32::from_be_bytes(
            icc[entry + 4..entry + 8].try_into().unwrap(),
        ))
        .unwrap();
        match sig {
            b"rXYZ" => write_xyz(&mut icc, offset, [25_000.0, 0.0, 0.0]),
            b"gXYZ" => write_xyz(&mut icc, offset, [0.001, 0.001, 0.001]),
            b"bXYZ" => write_xyz(&mut icc, offset, [-25_000.0, 0.0, 0.0]),
            _ => {}
        }
    }
    // Zero profile MD5 ID field after patching tags.
    icc[84..100].fill(0);
    icc
}

#[cfg(all(feature = "png-read", feature = "png-write", feature = "icc"))]
#[test]
#[allow(clippy::too_many_lines)]
fn extended_range_icc_short_area_resize_promotes_and_matches_f64_reference() {
    use ferrisma::pipeline::{
        AvifOptions, BitDepth, Engine, ImageFormat, InputProfilePolicy, PngOptions, ResizeFilter,
        Threads, WorkingPrecision, transcode, transcode_with,
    };
    use ferrisma::recipe::{EncoderOverrides, RecipeBatchItem, Source};

    // 1. Synthetic extended-range matrix-shaper ICC profile where px 0 (+large X)
    //    and px 2 (-large X) cancel in linear light, leaving only px 1's small
    //    positive contribution on a short 4x1 -> 1x1 Area resize over black.
    //    Sequential f32 accumulation loses px 1 to 0, while promoted F64Reference
    //    preserves it identically to explicit F64Reference.
    let ext_icc = patch_extended_cancelling_icc(include_bytes!("fixtures/icc/DisplayP3-v4.icc"));
    let mut iccp = Vec::new();
    iccp.extend_from_slice(b"ext\0");
    iccp.push(0); // compression method = zlib
    iccp.extend_from_slice(&zlib_stored(&ext_icc));
    let row4: [u8; 16] = [
        255, 0, 0, 255, // px 0: huge +linear red
        0, 255, 0, 255, // px 1: small positive linear red/green/blue
        0, 0, 255, 255, // px 2: exact opposite huge -linear red
        0, 0, 0, 0, // px 3: fully transparent
    ];
    let ext_png = build_png(4, 1, 8, 6, &[(*b"iCCP", &iccp)], &row4);

    let fast_cap = CaptureAnyDepth::new();
    let ref_cap = CaptureAnyDepth::new();
    let base = TransformOptions::new(OutputGeometry::Exact {
        width: 1,
        height: 1,
    })
    .with_output(OutputSettings::Avif(
        AvifOptions::default().with_depth(BitDepth::Exact(8)),
    ))
    .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
    .with_filter(ResizeFilter::Area)
    .with_flatten(Some(FlattenOptions::black()))
    .with_transform_threads(Threads::ONE);

    let r_f32 = transcode_with(
        &ext_png,
        ImageFormat::Png,
        &base.clone().with_precision(WorkingPrecision::F32),
        &fast_cap,
    )
    .unwrap();
    let r_f64 = transcode_with(
        &ext_png,
        ImageFormat::Png,
        &base.with_precision(WorkingPrecision::F64Reference),
        &ref_cap,
    )
    .unwrap();

    assert_eq!(
        r_f32.report.working_precision,
        WorkingPrecision::F64Reference,
        "extended-range ICC short Area flatten must promote to F64Reference"
    );
    let got = fast_cap.take_u8();
    let exp = ref_cap.take_u8();
    assert_eq!(
        got, exp,
        "extended-range ICC short Area flatten diverged from F64Reference"
    );
    assert!(
        got[0] > 0 && got[1] > 0 && got[2] > 0 && got[3] == 255,
        "surviving small positive sample must not be cancelled to zero: got {got:?}"
    );
    assert_eq!(
        r_f64.report.working_precision,
        WorkingPrecision::F64Reference
    );

    // Verify Recipe::run and Recipe::run_batch also promote and match transcode byte-for-byte.
    let engine = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();
    let png_override = PngOptions::default().with_depth(BitDepth::Exact(8));
    let recipe = Recipe::new()
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_filter(ResizeFilter::Area)
        .with_flatten(Some(FlattenOptions::black()))
        .with_encoder_overrides(EncoderOverrides::default().with_png(png_override.clone()))
        .variant(RecipeCrop::full())
        .widths([1])
        .formats([OutputFormat::Png]);
    let solo = transcode(
        &ext_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 1,
            height: 1,
        })
        .with_output(OutputSettings::Png(png_override))
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_filter(ResizeFilter::Area)
        .with_flatten(Some(FlattenOptions::black()))
        .with_precision(WorkingPrecision::F64Reference)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let run_out = engine
        .run(Source::bytes(&ext_png, ImageFormat::Png), &recipe)
        .unwrap();
    assert_eq!(
        run_out.targets[0].report.working_precision,
        WorkingPrecision::F64Reference
    );
    assert_eq!(run_out.targets[0].bytes, solo.bytes);

    let batch = engine.run_batch(&[RecipeBatchItem::new(
        Source::bytes(&ext_png, ImageFormat::Png),
        &recipe,
    )]);
    let batch_out = batch[0].as_ref().unwrap();
    assert_eq!(
        batch_out.targets[0].report.working_precision,
        WorkingPrecision::F64Reference
    );
    assert_eq!(batch_out.targets[0].bytes, solo.bytes);

    // 2. Display P3 CICP (`cICP = [12, 13, 0, 1]`, wide-gamut negative linear sRGB
    //    channels) on a short 4x1 -> 1x1 Area flatten also promotes to F64Reference.
    let p3_png = build_png(4, 1, 8, 6, &[(*b"cICP", &[12, 13, 0, 1])], &row4);
    let p3_fast = CaptureAnyDepth::new();
    let p3_ref = CaptureAnyDepth::new();
    let p3_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 1,
        height: 1,
    })
    .with_output(OutputSettings::Avif(
        AvifOptions::default().with_depth(BitDepth::Exact(8)),
    ))
    .with_filter(ResizeFilter::Area)
    .with_flatten(Some(FlattenOptions::black()))
    .with_transform_threads(Threads::ONE);
    let p3_r = transcode_with(
        &p3_png,
        ImageFormat::Png,
        &p3_opts.clone().with_precision(WorkingPrecision::F32),
        &p3_fast,
    )
    .unwrap();
    transcode_with(
        &p3_png,
        ImageFormat::Png,
        &p3_opts.with_precision(WorkingPrecision::F64Reference),
        &p3_ref,
    )
    .unwrap();
    assert_eq!(
        p3_r.report.working_precision,
        WorkingPrecision::F64Reference
    );
    assert_eq!(p3_fast.take_u8(), p3_ref.take_u8());
}

#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn opaque_inputs_are_noop_and_preserve_default_png_layout() {
    use ferrisma::pipeline::{ImageFormat, KernelLevelReason, PngOptions, Threads, transcode};

    // 1. Opaque 8-bit RGB PNG: byte-identical with and without flatten, keeps 1:1 bypass.
    let rgb_pixels: Vec<u8> = vec![
        10, 20, 30, 40, 50, 60, //
        70, 80, 90, 100, 110, 120, //
    ];
    let rgb_png = build_srgb_png8(2, 2, 2, &rgb_pixels);
    let base_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 2,
        height: 2,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_transform_threads(Threads::ONE);
    let unflattened = transcode(&rgb_png, ImageFormat::Png, &base_opts).unwrap();
    let flattened = transcode(
        &rgb_png,
        ImageFormat::Png,
        &base_opts
            .clone()
            .with_flatten(Some(FlattenOptions::rgb(255, 0, 0))),
    )
    .unwrap();
    assert_eq!(flattened.bytes, unflattened.bytes);
    assert_eq!(flattened.report.flatten, None);
    assert_eq!(
        flattened.report.kernel_level_reason,
        KernelLevelReason::Bypassed
    );

    // 2. Opaque 8-bit Grayscale PNG: default (`flatten: None`) AND `flatten: Some(...)`
    //    keep main's exact Truecolor PNG layout unchanged and byte-identical.
    let gray8_png = build_srgb_png8(2, 2, 0, &[12, 84, 168, 250]);
    let gray8_unflat = transcode(&gray8_png, ImageFormat::Png, &base_opts).unwrap();
    let gray8_flat = transcode(
        &gray8_png,
        ImageFormat::Png,
        &base_opts
            .clone()
            .with_flatten(Some(FlattenOptions::rgb(255, 0, 128))),
    )
    .unwrap();
    assert_eq!(gray8_flat.bytes, gray8_unflat.bytes);
    assert_eq!(gray8_flat.report.flatten, None);
    let meta8 = ferrisma_png::parse_metadata(&gray8_unflat.bytes, 1_000_000, 16 << 20).unwrap();
    assert_eq!(meta8.ihdr.color_type, ferrisma_png::ColorType::Truecolor);
    assert_eq!(meta8.ihdr.bit_depth, 8);

    // 3. Opaque 16-bit Grayscale PNG: default (`flatten: None`) AND `flatten: Some(...)`
    //    keep main's exact 16-bit Truecolor PNG layout unchanged and byte-identical.
    let gray16_png = build_srgb_png16(2, 2, 0, &[0, 12345, 45678, 65535]);
    let gray16_unflat = transcode(&gray16_png, ImageFormat::Png, &base_opts).unwrap();
    let gray16_flat = transcode(
        &gray16_png,
        ImageFormat::Png,
        &base_opts.with_flatten(Some(FlattenOptions::rgb(0, 255, 0))),
    )
    .unwrap();
    assert_eq!(gray16_flat.bytes, gray16_unflat.bytes);
    assert_eq!(gray16_flat.report.flatten, None);
    let meta16 = ferrisma_png::parse_metadata(&gray16_unflat.bytes, 1_000_000, 16 << 20).unwrap();
    assert_eq!(meta16.ihdr.color_type, ferrisma_png::ColorType::Truecolor);
    assert_eq!(meta16.ihdr.bit_depth, 16);
}

#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn gray_alpha_achromatic_emits_gray_and_chromatic_promotes_to_rgb() {
    use ferrisma::pipeline::{
        ImageFormat, InspectionLimits, PngOptions, Threads, inspect, transcode, transcode_with,
    };

    // 8-bit GrayAlpha (3x1): [gray=255, a=0], [gray=255, a=128], [gray=40, a=255]
    let ga8 = build_srgb_png8(3, 1, 4, &[255, 0, 255, 128, 40, 255]);
    // 16-bit GrayAlpha (3x1): [gray=65535, a=0], [gray=65535, a=32768], [gray=10280, a=65535]
    let ga16 = build_srgb_png16(3, 1, 4, &[65535, 0, 65535, 32768, 10280, 65535]);

    for (label, input, expected_depth) in [("8-bit", &ga8, 8_u8), ("16-bit", &ga16, 16_u8)] {
        let base = TransformOptions::new(OutputGeometry::Exact {
            width: 3,
            height: 1,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_transform_threads(Threads::ONE);

        // Achromatic background (neutral gray #808080) -> opaque Grayscale PNG!
        let neutral = FlattenOptions::rgb(128, 128, 128);
        let out_gray = transcode(
            input,
            ImageFormat::Png,
            &base.clone().with_flatten(Some(neutral)),
        )
        .unwrap();
        assert_eq!(out_gray.report.flatten, Some(neutral));
        let meta = ferrisma_png::parse_metadata(&out_gray.bytes, 1_000_000, 16 << 20).unwrap();
        assert_eq!(
            meta.ihdr.color_type,
            ferrisma_png::ColorType::Grayscale,
            "{label} GrayAlpha + neutral bg must emit Grayscale PNG"
        );
        assert_eq!(meta.ihdr.bit_depth, expected_depth);
        let inspected = inspect(
            &out_gray.bytes,
            ImageFormat::Png,
            &InspectionLimits::default(),
        )
        .unwrap();
        assert!(!inspected.has_alpha);

        // Read back the grayscale PNG and verify transparent pixel == 128 and opaque pixel == 40.
        let cap = support::backends::Capture::new();
        transcode_with(
            &out_gray.bytes,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 3,
                height: 1,
            })
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_transform_threads(Threads::ONE),
            &cap,
        )
        .unwrap();
        let rows = cap.into_rows();
        assert_eq!(&rows[0..4], &[128, 128, 128, 255]);
        assert_eq!(&rows[8..12], &[40, 40, 40, 255]);

        // Chromatic background (#ff2040) -> promotes to opaque Truecolor RGB PNG!
        let chromatic = FlattenOptions::rgb(255, 32, 64);
        let out_rgb =
            transcode(input, ImageFormat::Png, &base.with_flatten(Some(chromatic))).unwrap();
        assert_eq!(out_rgb.report.flatten, Some(chromatic));
        let meta_rgb = ferrisma_png::parse_metadata(&out_rgb.bytes, 1_000_000, 16 << 20).unwrap();
        assert_eq!(
            meta_rgb.ihdr.color_type,
            ferrisma_png::ColorType::Truecolor,
            "{label} GrayAlpha + chromatic bg must promote to Truecolor RGB PNG"
        );
        assert_eq!(meta_rgb.ihdr.bit_depth, expected_depth);

        let cap_rgb = support::backends::Capture::new();
        transcode_with(
            &out_rgb.bytes,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 3,
                height: 1,
            })
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_transform_threads(Threads::ONE),
            &cap_rgb,
        )
        .unwrap();
        let rgb_rows = cap_rgb.into_rows();
        assert_eq!(&rgb_rows[0..4], &[255, 32, 64, 255]);
        assert_eq!(&rgb_rows[8..12], &[40, 40, 40, 255]);
    }
}

#[cfg(all(feature = "png-read", feature = "png-write", feature = "icc"))]
#[test]
fn gray_alpha_preserves_grayscale_after_neutral_hdr_tonemap_and_gray_icc() {
    use ferrisma::pipeline::{
        HdrPolicy, HdrToneMapOptions, ImageFormat, InputProfilePolicy, PngOptions, Threads,
        transcode, transcode_with,
    };

    // 1. 16-bit BT.2100 PQ GrayAlpha (`cICP = [9, 16, 0, 1]`, color_type = 4)
    //    tone-mapped to SDR and flattened over white -> emits 16-bit ColorType::Grayscale!
    let pq_203 = 38050_u16;
    let ga_pq_samples = [0_u16, 0, pq_203, 32768, pq_203, 65535];
    let mut ga_pq_be = Vec::with_capacity(ga_pq_samples.len() * 2);
    for s in ga_pq_samples {
        ga_pq_be.extend_from_slice(&s.to_be_bytes());
    }
    let pq_gray_alpha = build_png(3, 1, 16, 4, &[(*b"cICP", &[9, 16, 0, 1])], &ga_pq_be);

    let hdr_base = TransformOptions::new(OutputGeometry::Exact {
        width: 3,
        height: 1,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
    .with_transform_threads(Threads::ONE);

    let pq_gray_out = transcode(
        &pq_gray_alpha,
        ImageFormat::Png,
        &hdr_base.clone().with_flatten(Some(FlattenOptions::white())),
    )
    .unwrap();
    let pq_meta = ferrisma_png::parse_metadata(&pq_gray_out.bytes, 1_000_000, 16 << 20).unwrap();
    assert_eq!(pq_meta.ihdr.color_type, ferrisma_png::ColorType::Grayscale);
    assert_eq!(pq_meta.ihdr.bit_depth, 16);

    // Chromatic background still promotes tone-mapped PQ GrayAlpha to Truecolor RGB.
    let pq_rgb_out = transcode(
        &pq_gray_alpha,
        ImageFormat::Png,
        &hdr_base.with_flatten(Some(FlattenOptions::rgb(255, 32, 64))),
    )
    .unwrap();
    let pq_rgb_meta = ferrisma_png::parse_metadata(&pq_rgb_out.bytes, 1_000_000, 16 << 20).unwrap();
    assert_eq!(
        pq_rgb_meta.ihdr.color_type,
        ferrisma_png::ColorType::Truecolor
    );

    // 2. 8-bit GrayAlpha PNG with a standard TRC gray ICC profile (`gray-gamma22.icc`)
    //    under UseRenderedIcc + FlattenOptions::white() -> emits 8-bit ColorType::Grayscale!
    let gray_icc = include_bytes!("fixtures/parity/gray-gamma22.icc");
    let mut iccp = Vec::new();
    iccp.extend_from_slice(b"gray\0");
    iccp.push(0); // compression method = zlib
    iccp.extend_from_slice(&zlib_stored(gray_icc));
    let icc_gray_alpha = build_png(
        3,
        1,
        8,
        4,
        &[(*b"iCCP", &iccp)],
        &[255, 0, 128, 128, 64, 255],
    );

    let icc_base = TransformOptions::new(OutputGeometry::Exact {
        width: 3,
        height: 1,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
    .with_transform_threads(Threads::ONE);

    let icc_gray_out = transcode(
        &icc_gray_alpha,
        ImageFormat::Png,
        &icc_base.clone().with_flatten(Some(FlattenOptions::white())),
    )
    .unwrap();
    let icc_meta = ferrisma_png::parse_metadata(&icc_gray_out.bytes, 1_000_000, 16 << 20).unwrap();
    assert_eq!(icc_meta.ihdr.color_type, ferrisma_png::ColorType::Grayscale);
    assert_eq!(icc_meta.ihdr.bit_depth, 8);

    // Read back and verify transparent pixel == white (255, 255, 255).
    let cap = support::backends::Capture::new();
    transcode_with(
        &icc_gray_out.bytes,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 3,
            height: 1,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_transform_threads(Threads::ONE),
        &cap,
    )
    .unwrap();
    let rows = cap.into_rows();
    assert_eq!(&rows[0..4], &[255, 255, 255, 255]);

    // Chromatic background promotes gray-ICC GrayAlpha to Truecolor RGB.
    let icc_rgb_out = transcode(
        &icc_gray_alpha,
        ImageFormat::Png,
        &icc_base.with_flatten(Some(FlattenOptions::rgb(255, 32, 64))),
    )
    .unwrap();
    let icc_rgb_meta =
        ferrisma_png::parse_metadata(&icc_rgb_out.bytes, 1_000_000, 16 << 20).unwrap();
    assert_eq!(
        icc_rgb_meta.ihdr.color_type,
        ferrisma_png::ColorType::Truecolor
    );
}

#[cfg(all(feature = "png-read", feature = "jpeg-read", feature = "jpeg-write"))]
#[test]
fn png_transparent_flattens_to_jpeg_and_refuses_without_flatten() {
    use ferrisma::pipeline::{
        ChromaSubsampling, ImageFormat, InputProfilePolicy, JpegOptions, RefusalReason, Threads,
        transcode, transcode_with,
    };

    // 16x16 RGBA PNG: left half opaque red (220, 30, 30, 255), right half transparent.
    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for _y in 0..16 {
        for x in 0..16 {
            if x < 8 {
                rgba.extend_from_slice(&[220, 30, 30, 255]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    let png_bytes = build_srgb_png8(16, 16, 6, &rgba);
    let bg = FlattenOptions::rgb(32, 160, 240);

    let jpeg_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(OutputSettings::Jpeg(
        JpegOptions::default()
            .with_quality(95)
            .with_chroma(ChromaSubsampling::Yuv444),
    ))
    .with_transform_threads(Threads::ONE);

    // 1. Without flatten: MUST refuse with UnsupportedOutputAlpha.
    let err = transcode(&png_bytes, ImageFormat::Png, &jpeg_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::UnsupportedOutputAlpha)
    );

    // 2. With flatten: succeeds and decodes cleanly (even without `feature = "icc"`).
    let flat_out = transcode(
        &png_bytes,
        ImageFormat::Png,
        &jpeg_opts.with_flatten(Some(bg)),
    )
    .unwrap();
    assert_eq!(flat_out.format, OutputFormat::Jpeg);
    assert_eq!(flat_out.report.flatten, Some(bg));

    let decode_bytes = strip_jpeg_app2_segments(&flat_out.bytes);
    let cap = support::backends::Capture::new();
    transcode_with(
        &decode_bytes,
        ImageFormat::Jpeg,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_transform_threads(Threads::ONE),
        &cap,
    )
    .unwrap();
    let decoded = cap.into_rows();
    let right_px = &decoded[(8 * 16 + 12) * 4..(8 * 16 + 12) * 4 + 4];
    assert!(
        right_px[0].abs_diff(bg.r()) <= 4
            && right_px[1].abs_diff(bg.g()) <= 4
            && right_px[2].abs_diff(bg.b()) <= 4
            && right_px[3] == 255,
        "PNG -> JPEG flattened background mismatch: got {right_px:?}, expected {bg}"
    );
    let left_px = &decoded[(8 * 16 + 3) * 4..(8 * 16 + 3) * 4 + 4];
    assert!(
        left_px[0].abs_diff(220) <= 4
            && left_px[1].abs_diff(30) <= 4
            && left_px[2].abs_diff(30) <= 4
            && left_px[3] == 255,
        "PNG -> JPEG foreground mismatch: got {left_px:?}"
    );
}

#[cfg(all(
    feature = "png-read",
    feature = "webp-read",
    feature = "webp-write",
    feature = "avif-read",
    feature = "avif-write",
    feature = "jpeg-xl-read",
    feature = "jpeg-xl-write",
    feature = "jpeg-read",
    feature = "jpeg-write",
    feature = "icc"
))]
#[test]
#[allow(clippy::too_many_lines)]
fn transparent_inputs_flatten_to_jpeg_and_refuse_without_flatten() {
    use ferrisma::pipeline::{
        AvifOptions, ChromaSubsampling, ImageFormat, InputProfilePolicy, JpegOptions,
        JpegXlLossless, JpegXlOptions, RefusalReason, Threads, WebpLossless, WebpOptions,
        transcode, transcode_with,
    };

    // 16x16 RGBA: left half opaque red (220, 30, 30, 255), right half fully transparent (0, 0, 0, 0).
    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for _y in 0..16 {
        for x in 0..16 {
            if x < 8 {
                rgba.extend_from_slice(&[220, 30, 30, 255]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    let png_bytes = build_srgb_png8(16, 16, 6, &rgba);

    // Derive transparent lossless WebP, AVIF, and JPEG XL inputs from the PNG.
    let to_webp = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(OutputSettings::WebP(WebpOptions::Lossless(
        WebpLossless::new(0),
    )))
    .with_transform_threads(Threads::ONE);
    let webp_bytes = transcode(&png_bytes, ImageFormat::Png, &to_webp)
        .unwrap()
        .bytes;

    let to_avif = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(OutputSettings::Avif(
        AvifOptions::default()
            .with_quality(100)
            .with_alpha_quality(100)
            .with_speed(10)
            .with_chroma(ChromaSubsampling::Yuv444),
    ))
    .with_transform_threads(Threads::ONE);
    let avif_bytes = transcode(&png_bytes, ImageFormat::Png, &to_avif)
        .unwrap()
        .bytes;

    let to_jxl = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossless(
        JpegXlLossless::default(),
    )))
    .with_transform_threads(Threads::ONE);
    let jxl_bytes = transcode(&png_bytes, ImageFormat::Png, &to_jxl)
        .unwrap()
        .bytes;

    let bg = FlattenOptions::rgb(32, 160, 240);
    let sources = [
        (
            "PNG",
            &png_bytes[..],
            ImageFormat::Png,
            InputProfilePolicy::Strict,
        ),
        (
            "WebP",
            &webp_bytes[..],
            ImageFormat::WebP,
            InputProfilePolicy::UseRenderedIcc,
        ),
        (
            "AVIF",
            &avif_bytes[..],
            ImageFormat::Avif,
            InputProfilePolicy::Strict,
        ),
        (
            "JXL",
            &jxl_bytes[..],
            ImageFormat::JpegXl,
            InputProfilePolicy::Strict,
        ),
    ];

    for (label, bytes, format, policy) in sources {
        let jpeg_opts = TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Jpeg(
            JpegOptions::default()
                .with_quality(95)
                .with_chroma(ChromaSubsampling::Yuv444),
        ))
        .with_profile_policy(policy)
        .with_transform_threads(Threads::ONE);

        // 1. Without flatten: MUST still fail closed with UnsupportedOutputAlpha.
        let err = transcode(bytes, format, &jpeg_opts).unwrap_err();
        assert_eq!(
            err.kind(),
            ProcessingErrorKind::UnsupportedInput,
            "{label} without flatten must refuse JPEG output"
        );
        assert_eq!(
            err.refusal_reason(),
            Some(RefusalReason::UnsupportedOutputAlpha),
            "{label} without flatten must report UnsupportedOutputAlpha"
        );

        // 2. With flatten: MUST succeed and decode to the expected solid blue background!
        let flat_out = transcode(bytes, format, &jpeg_opts.with_flatten(Some(bg))).unwrap();
        assert_eq!(flat_out.format, OutputFormat::Jpeg);
        assert_eq!(flat_out.report.flatten, Some(bg));

        let cap = support::backends::Capture::new();
        transcode_with(
            &flat_out.bytes,
            ImageFormat::Jpeg,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 16,
                height: 16,
            })
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
            .with_transform_threads(Threads::ONE),
            &cap,
        )
        .unwrap();
        let decoded = cap.into_rows();
        // Check an interior pixel on the right half (x=12, y=8): flattened blue background.
        let right_px = &decoded[(8 * 16 + 12) * 4..(8 * 16 + 12) * 4 + 4];
        assert!(
            right_px[0].abs_diff(bg.r()) <= 4
                && right_px[1].abs_diff(bg.g()) <= 4
                && right_px[2].abs_diff(bg.b()) <= 4
                && right_px[3] == 255,
            "{label} -> JPEG flattened background mismatch: got {right_px:?}, expected {bg}"
        );
        // Check an interior pixel on the left half (x=3, y=8): opaque red foreground.
        let left_px = &decoded[(8 * 16 + 3) * 4..(8 * 16 + 3) * 4 + 4];
        assert!(
            left_px[0].abs_diff(220) <= 4
                && left_px[1].abs_diff(30) <= 4
                && left_px[2].abs_diff(30) <= 4
                && left_px[3] == 255,
            "{label} -> JPEG foreground mismatch: got {left_px:?}"
        );
    }
}

#[cfg(all(
    feature = "png-read",
    feature = "png-write",
    feature = "webp-write",
    feature = "avif-write",
    feature = "jpeg-write"
))]
#[test]
#[allow(clippy::too_many_lines)]
fn recipe_flatten_parity_per_variant_override_shared_intermediates_and_budget() {
    use ferrisma::pipeline::{
        AvifOptions, BitDepth, ChromaSubsampling, Engine, ImageFormat, InspectionLimits,
        JpegOptions, PngOptions, Threads, WebpLossy, WebpOptions, inspect, transcode,
    };
    use ferrisma::recipe::{EncoderOverrides, RecipeLimits, Source};

    // 32x32 16-bit RGBA PNG with semi-transparent gradient + opaque center.
    let mut samples16 = Vec::with_capacity(32 * 32 * 4);
    for y in 0..32_u32 {
        for x in 0..32_u32 {
            let r = u16::try_from((x * 2048).min(65535)).unwrap();
            let g = u16::try_from((y * 2048).min(65535)).unwrap();
            let b = 32768_u16;
            let a = if x < 8 {
                0
            } else if x < 20 {
                32768
            } else {
                65535
            };
            samples16.extend_from_slice(&[r, g, b, a]);
        }
    }
    let png16 = build_srgb_png16(32, 32, 6, &samples16);

    let bg_white = FlattenOptions::white();
    let bg_navy = FlattenOptions::from_hex("#102040").unwrap();
    let avif_override = AvifOptions::default()
        .with_quality(70)
        .with_speed(10)
        .with_depth(BitDepth::Exact(10))
        .with_chroma(ChromaSubsampling::Yuv420);
    let jpeg_override = JpegOptions::default().with_quality(85);
    let webp_override = WebpOptions::Lossy(WebpLossy::default().with_quality(80.0).with_method(2));
    let png_override = PngOptions::default();

    // 1. Mixed-depth shared intermediate (JPEG 8b + WebP 8b + PNG 16b + AVIF 10b) with white flatten.
    let shared_recipe = Recipe::new()
        .with_flatten(Some(bg_white))
        .with_encoder_overrides(
            EncoderOverrides::default()
                .with_jpeg(jpeg_override.clone())
                .with_webp(webp_override.clone())
                .with_png(png_override.clone())
                .with_avif(avif_override.clone()),
        )
        .variant(RecipeCrop::full())
        .widths([16])
        .formats([
            OutputFormat::Jpeg,
            OutputFormat::WebP,
            OutputFormat::Png,
            OutputFormat::Avif,
        ])
        .quality(Quality::High);

    let engine = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();
    let out = engine
        .run(Source::bytes(&png16, ImageFormat::Png), &shared_recipe)
        .unwrap();
    assert_eq!(out.report.decoder_requests, 1);
    assert_eq!(out.targets.len(), 4);
    assert!(
        out.report.shared_intermediates_materialized >= 1
            && out.report.shared_intermediate_reuses >= 1,
        "expected shared flattened intermediate reuse, got {:?}",
        out.report
    );

    // Every target must match standalone `transcode` byte-for-byte!
    let expected_settings = [
        OutputSettings::Jpeg(jpeg_override.clone()),
        OutputSettings::WebP(webp_override.clone()),
        OutputSettings::Png(png_override.clone()),
        OutputSettings::Avif(avif_override.clone()),
    ];
    for (target, settings) in out.targets.iter().zip(expected_settings) {
        assert_eq!(target.report.flatten, Some(bg_white));
        let solo = transcode(
            &png16,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: target.width,
                height: target.height,
            })
            .with_output(settings)
            .with_flatten(Some(bg_white))
            .with_transform_threads(Threads::ONE)
            .with_encoder_threads(Threads::ONE),
        )
        .unwrap();
        assert_eq!(
            target.bytes, solo.bytes,
            "Recipe target {:?} diverged from standalone transcode",
            target.format
        );
    }

    // 2. Per-variant overrides:
    //    - variant 0 inherits recipe-wide white -> JPEG + PNG (opaque)
    //    - variant 1 disables flatten (None) -> PNG (keeps alpha!)
    //    - variant 2 overrides to navy -> PNG (opaque navy)
    let override_recipe = Recipe::new()
        .with_flatten(Some(bg_white))
        .with_encoder_overrides(
            EncoderOverrides::default()
                .with_jpeg(jpeg_override)
                .with_png(png_override.clone()),
        )
        .variant(RecipeCrop::full())
        .widths([16])
        .formats([OutputFormat::Jpeg, OutputFormat::Png])
        .variant(RecipeCrop::full())
        .widths([16])
        .formats([OutputFormat::Png])
        .variant_flatten(None)
        .variant(RecipeCrop::full())
        .widths([16])
        .formats([OutputFormat::Png])
        .variant_flatten(Some(bg_navy));

    let override_out = engine
        .run(Source::bytes(&png16, ImageFormat::Png), &override_recipe)
        .unwrap();
    assert_eq!(override_out.report.decoder_requests, 1);
    assert_eq!(override_out.targets.len(), 4);
    assert_eq!(override_out.targets[0].report.flatten, Some(bg_white));
    assert_eq!(override_out.targets[1].report.flatten, Some(bg_white));
    assert_eq!(override_out.targets[2].report.flatten, None);
    assert_eq!(override_out.targets[3].report.flatten, Some(bg_navy));

    // Variant 1 PNG kept alpha, while variant 0 & 2 PNGs are opaque!
    assert!(
        !inspect(
            &override_out.targets[1].bytes,
            ImageFormat::Png,
            &InspectionLimits::default()
        )
        .unwrap()
        .has_alpha
    );
    assert!(
        inspect(
            &override_out.targets[2].bytes,
            ImageFormat::Png,
            &InspectionLimits::default()
        )
        .unwrap()
        .has_alpha
    );
    assert!(
        !inspect(
            &override_out.targets[3].bytes,
            ImageFormat::Png,
            &InspectionLimits::default()
        )
        .unwrap()
        .has_alpha
    );
    assert_ne!(override_out.targets[1].bytes, override_out.targets[3].bytes);

    // 3. 1:1 flattened mixed-depth Recipe (8-bit JPEG + 16-bit PNG at 32x32):
    //    uses SharedLinearF32 under F32 precision and matches standalone transcode byte-for-byte.
    let one_to_one_recipe = Recipe::new()
        .with_flatten(Some(bg_white))
        .with_encoder_overrides(
            EncoderOverrides::default()
                .with_jpeg(JpegOptions::default().with_quality(85))
                .with_png(png_override.clone()),
        )
        .variant(RecipeCrop::full())
        .widths([32])
        .formats([OutputFormat::Jpeg, OutputFormat::Png])
        .quality(Quality::High);
    let one_to_one_out = engine
        .run(Source::bytes(&png16, ImageFormat::Png), &one_to_one_recipe)
        .unwrap();
    assert_eq!(one_to_one_out.targets.len(), 2);
    assert_eq!(one_to_one_out.report.shared_intermediates_materialized, 1);
    assert_eq!(one_to_one_out.report.shared_intermediate_reuses, 1);
    for (target, settings) in one_to_one_out.targets.iter().zip([
        OutputSettings::Jpeg(JpegOptions::default().with_quality(85)),
        OutputSettings::Png(png_override.clone()),
    ]) {
        assert_eq!(
            target.report.working_precision,
            ferrisma::pipeline::WorkingPrecision::F32
        );
        let solo = transcode(
            &png16,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 32,
                height: 32,
            })
            .with_output(settings)
            .with_flatten(Some(bg_white))
            .with_transform_threads(Threads::ONE)
            .with_encoder_threads(Threads::ONE),
        )
        .unwrap();
        assert_eq!(target.bytes, solo.bytes);
    }

    // 4. `run_batch` parity across transparent + opaque items and mixed overrides.
    let opaque_png8 = build_srgb_png8(32, 32, 2, &[90_u8; 32 * 32 * 3]);
    let batch_items = [
        ferrisma::recipe::RecipeBatchItem::new(
            Source::bytes(&png16, ImageFormat::Png),
            &override_recipe,
        ),
        ferrisma::recipe::RecipeBatchItem::new(
            Source::bytes(&opaque_png8, ImageFormat::Png),
            &shared_recipe,
        ),
    ];
    let batch_results = engine.run_batch(&batch_items);
    let alpha_batch = batch_results[0].as_ref().unwrap();
    assert_eq!(alpha_batch.targets.len(), override_out.targets.len());
    for (got, exp) in alpha_batch.targets.iter().zip(&override_out.targets) {
        assert_eq!(got.bytes, exp.bytes);
        assert_eq!(got.report.flatten, exp.report.flatten);
        assert_eq!(got.report.working_precision, exp.report.working_precision);
    }
    let opaque_batch = batch_results[1].as_ref().unwrap();
    let opaque_solo = engine
        .run(
            Source::bytes(&opaque_png8, ImageFormat::Png),
            &shared_recipe,
        )
        .unwrap();
    for (got, exp) in opaque_batch.targets.iter().zip(&opaque_solo.targets) {
        assert_eq!(got.bytes, exp.bytes);
        assert_eq!(got.report.flatten, None);
    }

    // 5. Tight MemoryBudget: derive the exact budget strictly below the shared
    //    unbounded peak so sharing is genuinely denied (`shared_intermediates_materialized == 0`),
    //    direct fallback succeeds within `tight_budget`, and bytes match identically!
    let big_rgba = vec![120_u8; 128 * 128 * 4];
    let big_png = build_srgb_png8(128, 128, 6, &big_rgba);
    let single_engine = Engine::new(Threads::ONE).unwrap();
    let base_tight_recipe = Recipe::new()
        .with_filter(ferrisma::pipeline::ResizeFilter::Area)
        .with_flatten(Some(bg_white))
        .with_encoder_overrides(
            EncoderOverrides::default()
                .with_jpeg(JpegOptions::default().with_quality(85))
                .with_png(png_override),
        )
        .variant(RecipeCrop::full())
        .widths([128])
        .formats([OutputFormat::Jpeg, OutputFormat::Png])
        .quality(Quality::High);
    let unbounded_out = single_engine
        .run(
            Source::bytes(&big_png, ImageFormat::Png),
            &base_tight_recipe,
        )
        .unwrap();
    assert_eq!(unbounded_out.report.shared_intermediates_materialized, 1);
    assert!(unbounded_out.report.shared_intermediate_peak_bytes > 0);

    let tight_budget = unbounded_out.report.peak_managed_bytes - 1;
    let tight_recipe =
        base_tight_recipe.with_limits(RecipeLimits::default().with_max_managed_bytes(tight_budget));
    let tight_out = single_engine
        .run(Source::bytes(&big_png, ImageFormat::Png), &tight_recipe)
        .unwrap();
    assert_eq!(tight_out.targets.len(), 2);
    assert_eq!(
        tight_out.report.shared_intermediates_materialized, 0,
        "tight budget must force direct fallback instead of materializing a shared intermediate"
    );
    assert!(tight_out.report.peak_managed_bytes <= tight_budget);
    for (tight_t, unbounded_t) in tight_out.targets.iter().zip(&unbounded_out.targets) {
        assert_eq!(tight_t.bytes, unbounded_t.bytes);
    }
}

#[cfg(all(feature = "png-read", feature = "png-write", feature = "jpeg-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn hdr_preserve_fails_closed_and_tonemap_flattens_cleanly() {
    use ferrisma::pipeline::{
        Discarded, Engine, HdrPolicy, HdrToneMapOptions, ImageFormat, JpegOptions, PngOptions,
        RefusalReason, Threads, transcode, transcode_with,
    };
    use ferrisma::recipe::Source;

    // 16-bit BT.2100 PQ RGBA PNG (`cICP = [9, 16, 0, 1]`):
    // px 0: fully transparent, px 1: 50% diffuse white (~58% PQ = 38050), px 2: opaque diffuse white.
    let pq_203 = 38050_u16;
    let samples = [
        0, 0, 0, 0, //
        pq_203, pq_203, pq_203, 32768, //
        pq_203, pq_203, pq_203, 65535, //
    ];
    let mut be = Vec::with_capacity(samples.len() * 2);
    for s in samples {
        be.extend_from_slice(&s.to_be_bytes());
    }
    let hdr_png = build_png(3, 1, 16, 6, &[(*b"cICP", &[9, 16, 0, 1])], &be);

    let bg = FlattenOptions::rgb(64, 128, 220);

    // 1. HdrPolicy::Preserve + flatten MUST fail closed in both transcode and Recipe.
    let preserve_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 3,
        height: 1,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_hdr_policy(HdrPolicy::Preserve)
    .with_flatten(Some(bg))
    .with_transform_threads(Threads::ONE);
    let err = transcode(&hdr_png, ImageFormat::Png, &preserve_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(err.refusal_reason(), Some(RefusalReason::HdrTransfer));

    let engine = Engine::new(Threads::ONE).unwrap();
    let preserve_recipe = Recipe::new()
        .with_hdr_policy(HdrPolicy::Preserve)
        .with_flatten(Some(bg))
        .variant(RecipeCrop::full())
        .widths([3])
        .formats([OutputFormat::Png]);
    let recipe_err = engine
        .run(Source::bytes(&hdr_png, ImageFormat::Png), &preserve_recipe)
        .unwrap_err();
    assert_eq!(recipe_err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(
        recipe_err.refusal_reason(),
        Some(RefusalReason::HdrTransfer)
    );

    // 1b. Opaque PQ HDR PNG (color_type = 2, no alpha) + HdrPolicy::Preserve + flatten
    //     MUST ALSO fail closed in both transcode and Recipe!
    let opaque_hdr_samples = [pq_203; 3 * 3];
    let mut opaque_hdr_be = Vec::with_capacity(opaque_hdr_samples.len() * 2);
    for s in opaque_hdr_samples {
        opaque_hdr_be.extend_from_slice(&s.to_be_bytes());
    }
    let opaque_hdr_png = build_png(3, 1, 16, 2, &[(*b"cICP", &[9, 16, 0, 1])], &opaque_hdr_be);
    let opaque_err = transcode(&opaque_hdr_png, ImageFormat::Png, &preserve_opts).unwrap_err();
    assert_eq!(opaque_err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(
        opaque_err.refusal_reason(),
        Some(RefusalReason::HdrTransfer)
    );
    let opaque_recipe_err = engine
        .run(
            Source::bytes(&opaque_hdr_png, ImageFormat::Png),
            &preserve_recipe,
        )
        .unwrap_err();
    assert_eq!(
        opaque_recipe_err.kind(),
        ProcessingErrorKind::UnsupportedColor
    );
    assert_eq!(
        opaque_recipe_err.refusal_reason(),
        Some(RefusalReason::HdrTransfer)
    );

    // 2. HdrPolicy::ToneMapToSdr + flatten succeeds cleanly to both PNG and JPEG!
    let tonemap_png_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 3,
        height: 1,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
    .with_flatten(Some(bg))
    .with_transform_threads(Threads::ONE);
    let png_out = transcode(&hdr_png, ImageFormat::Png, &tonemap_png_opts).unwrap();
    assert_eq!(png_out.report.flatten, Some(bg));
    assert!(png_out.report.hdr_tone_mapping.is_some());
    assert!(
        png_out
            .report
            .discarded
            .contains(Discarded::HdrDynamicRange)
    );

    // Decode the flattened tone-mapped PNG and verify transparent pixel == exact SDR bg.
    let cap = support::backends::Capture::new();
    transcode_with(
        &png_out.bytes,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 3,
            height: 1,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_transform_threads(Threads::ONE),
        &cap,
    )
    .unwrap();
    let rows = cap.into_rows();
    assert_eq!(&rows[0..4], &[64, 128, 220, 255]);
    assert_eq!(rows[7], 255);
    assert_eq!(rows[11], 255);

    // Also succeeds targeting JPEG!
    let tonemap_jpeg_opts =
        tonemap_png_opts.with_output(OutputSettings::Jpeg(JpegOptions::default()));
    let jpeg_out = transcode(&hdr_png, ImageFormat::Png, &tonemap_jpeg_opts).unwrap();
    assert_eq!(jpeg_out.format, OutputFormat::Jpeg);
    assert_eq!(jpeg_out.report.flatten, Some(bg));
    assert!(
        jpeg_out
            .report
            .discarded
            .contains(Discarded::HdrDynamicRange)
    );
}

#[cfg(feature = "png-read")]
#[test]
#[allow(clippy::too_many_lines)]
fn flatten_composes_after_resize_and_sharpen_with_parallel_parity() {
    use ferrisma::pipeline::{ImageFormat, SharpenOptions, Threads, transcode_with};

    // 128x128 (> PARALLEL_MIN_ROWS = 64) RGBA PNG: opaque constant red square
    // (200, 40, 40, 255) in [32..96, 32..96] over fully transparent yellow (255, 255, 0, 0).
    let mut rgba = Vec::with_capacity(128 * 128 * 4);
    for y in 0..128 {
        for x in 0..128 {
            if (32..96).contains(&x) && (32..96).contains(&y) {
                rgba.extend_from_slice(&[200, 40, 40, 255]);
            } else {
                rgba.extend_from_slice(&[255, 255, 0, 0]);
            }
        }
    }
    let png = build_srgb_png8(128, 128, 6, &rgba);
    let t4 = Threads::Count(std::num::NonZeroUsize::new(4).unwrap());

    for sharpen in [None, Some(SharpenOptions::new(1.0, 1.5))] {
        // Short 8-bit Area resize stays on F32 SIMD parallel (`transform_threads > 1`)
        // and matches sequential `Threads::ONE` byte-for-byte.
        let base = TransformOptions::new(OutputGeometry::Exact {
            width: 64,
            height: 64,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_filter(ferrisma::pipeline::ResizeFilter::Area)
        .with_sharpen(sharpen)
        .with_flatten(Some(FlattenOptions::white()));

        let cap1 = support::backends::Capture::new();
        let cap4 = support::backends::Capture::new();
        let r1 = transcode_with(
            &png,
            ImageFormat::Png,
            &base.clone().with_transform_threads(Threads::ONE),
            &cap1,
        )
        .unwrap();
        let r4 = transcode_with(
            &png,
            ImageFormat::Png,
            &base.clone().with_transform_threads(t4),
            &cap4,
        )
        .unwrap();
        assert_eq!(r1.report.transform_threads, 1);
        assert!(
            r4.report.transform_threads > 1,
            "parallel Area path must run"
        );
        assert_eq!(
            r4.report.working_precision,
            ferrisma::pipeline::WorkingPrecision::F32
        );
        assert_eq!(
            cap1.into_rows(),
            cap4.into_rows(),
            "parallel vs sequential byte parity failed for sharpen={sharpen:?}"
        );

        // Resizing Lanczos3 with flatten promotes honestly to F64Reference (`transform_threads == 1`).
        let cap_l = support::backends::Capture::new();
        let rl = transcode_with(
            &png,
            ImageFormat::Png,
            &base
                .with_filter(ferrisma::pipeline::ResizeFilter::Lanczos3)
                .with_transform_threads(t4),
            &cap_l,
        )
        .unwrap();
        assert_eq!(
            rl.report.working_precision,
            ferrisma::pipeline::WorkingPrecision::F64Reference
        );
        assert_eq!(rl.report.transform_threads, 1);
    }

    // Verify post-sharpen compositing: sharpening runs BEFORE flattening, so a
    // constant-color opaque square downscaled cleanly with Area (exact alpha=1
    // across [16..48, 16..48]), sharpened with sigma=1.5 (radius=5 reaching
    // across the border), then flattened onto white vs black has ZERO
    // sharpening halo anywhere inside [16..48, 16..48]!
    let cap_white = support::backends::Capture::new();
    let cap_black = support::backends::Capture::new();
    let sharp_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 64,
        height: 64,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_filter(ferrisma::pipeline::ResizeFilter::Area)
    .with_sharpen(Some(SharpenOptions::new(1.5, 2.0)))
    .with_transform_threads(Threads::ONE);
    transcode_with(
        &png,
        ImageFormat::Png,
        &sharp_opts
            .clone()
            .with_flatten(Some(FlattenOptions::white())),
        &cap_white,
    )
    .unwrap();
    transcode_with(
        &png,
        ImageFormat::Png,
        &sharp_opts.with_flatten(Some(FlattenOptions::black())),
        &cap_black,
    )
    .unwrap();
    let w_rows = cap_white.into_rows();
    let b_rows = cap_black.into_rows();
    // Every pixel in the opaque square [16..48, 16..48] (even right at the
    // border within the 5-pixel Gaussian radius) is untouched by bg color!
    for y in 16..48 {
        for x in 16..48 {
            let idx = (y * 64 + x) * 4;
            assert_eq!(
                &w_rows[idx..idx + 4],
                &[200, 40, 40, 255],
                "white bg leaked sharpening halo into opaque square at ({x}, {y})"
            );
            assert_eq!(
                &b_rows[idx..idx + 4],
                &[200, 40, 40, 255],
                "black bg leaked sharpening halo into opaque square at ({x}, {y})"
            );
        }
    }
    // Outer transparent margin (e.g. (2, 2)) is pure background without ringing.
    assert_eq!(
        &w_rows[(2 * 64 + 2) * 4..(2 * 64 + 2) * 4 + 4],
        &[255, 255, 255, 255]
    );
    assert_eq!(
        &b_rows[(2 * 64 + 2) * 4..(2 * 64 + 2) * 4 + 4],
        &[0, 0, 0, 255]
    );
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[test]
fn native_yuv_bypasses_on_transparent_avif_and_keeps_opaque_unaffected() {
    use ferrisma::pipeline::{
        AvifOptions, ChromaSubsampling, ExecutionPath, ImageFormat, NativeYuvPolicy, RefusalReason,
        Threads, transcode,
    };

    // 1. Transparent AVIF + flatten + NativeYuvPolicy:
    let alpha_avif = std::fs::read(format!(
        "{}/tests/fixtures/avif-deep/d10-420-alpha-q60.avif",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let avif_opts = AvifOptions::default()
        .with_chroma(ChromaSubsampling::Yuv420)
        .with_speed(10);
    let strict_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(OutputSettings::Avif(avif_opts.clone()))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
    .with_flatten(Some(FlattenOptions::white()))
    .with_transform_threads(Threads::ONE);
    let err = transcode(&alpha_avif, ImageFormat::Avif, &strict_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::NativeYuvPrecondition)
    );

    let fallback_out = transcode(
        &alpha_avif,
        ImageFormat::Avif,
        &strict_opts.with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback),
    )
    .unwrap();
    assert_eq!(fallback_out.report.execution_path, ExecutionPath::LinearRgb);
    assert_eq!(fallback_out.report.flatten, Some(FlattenOptions::white()));

    // 2. Opaque AVIF + flatten + NativeYuvPolicy::GammaDomainStrict -> stays on native YUV!
    let opaque_avif = std::fs::read(format!(
        "{}/codecs/libavif-rs/upstream/libavif/tests/data/colors_sdr_srgb.avif",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let opaque_meta = ferrisma::pipeline::inspect(
        &opaque_avif,
        ImageFormat::Avif,
        &ferrisma::pipeline::InspectionLimits::default(),
    );
    // `inspect` supports JPEG/WebP/PNG; read exact dimensions from AVIF header via a resize-free crop.
    let _ = opaque_meta;
    let opaque_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_crop(Some(ferrisma::pipeline::Crop::new(0, 0, 16, 16)))
    .with_output(OutputSettings::Avif(
        AvifOptions::default()
            .with_chroma(ChromaSubsampling::Yuv444)
            .with_speed(10),
    ))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
    .with_flatten(Some(FlattenOptions::white()))
    .with_transform_threads(Threads::ONE);
    let opaque_out = transcode(&opaque_avif, ImageFormat::Avif, &opaque_opts).unwrap();
    assert_eq!(
        opaque_out.report.execution_path,
        ExecutionPath::NativeYuvCropPassthrough
    );
    assert_eq!(opaque_out.report.flatten, None);
}

#[cfg(feature = "cli")]
#[test]
fn cli_flatten_parsing_and_end_to_end_execution() {
    use std::process::Command;

    let dir = std::env::temp_dir().join(format!("ferrisma-flatten-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 4x4 transparent PNG (all transparent pixels) and 4x4 opaque PNG.
    let transparent_png = build_srgb_png8(4, 4, 6, &[0_u8; 4 * 4 * 4]);
    let opaque_png = build_srgb_png8(4, 4, 2, &[100_u8; 4 * 4 * 3]);
    let in_alpha = dir.join("alpha.png");
    let in_opaque = dir.join("opaque.png");
    std::fs::write(&in_alpha, &transparent_png).unwrap();
    std::fs::write(&in_opaque, &opaque_png).unwrap();

    let bin = env!("CARGO_BIN_EXE_ferrisma");

    // 1. Valid CLI color forms: white, black, #RGB, RGB, #RRGGBB, RRGGBB.
    for (flag, expected_hex) in [
        ("--flatten=white", "#ffffff"),
        ("--flatten=black", "#000000"),
        ("--flatten=#f08", "#ff0088"),
        ("--flatten=f08", "#ff0088"),
        ("--flatten=1a2b3c", "#1a2b3c"),
        ("--flatten=#1A2B3C", "#1a2b3c"),
    ] {
        let out_jpg = dir.join(format!("out-{}.jpg", expected_hex.trim_start_matches('#')));
        let output = Command::new(bin)
            .args([
                in_alpha.to_str().unwrap(),
                out_jpg.to_str().unwrap(),
                "4",
                "4",
                flag,
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "CLI failed for {flag}: stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains(&format!("flatten={expected_hex}")),
            "expected flatten={expected_hex} in report line, got:\n{stdout}"
        );
        assert!(out_jpg.exists());
    }

    // 2. Opaque input reports flatten=none on the report line.
    let out_opaque_png = dir.join("opaque-out.png");
    let output = Command::new(bin)
        .args([
            in_opaque.to_str().unwrap(),
            out_opaque_png.to_str().unwrap(),
            "4",
            "4",
            "--flatten=#ff0000",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("flatten=none"),
        "opaque input must report flatten=none, got:\n{stdout}"
    );

    // 3. Invalid & repeated --flatten flags fail with exit status 2 before reading input.
    let missing_in = dir.join("does-not-exist.png");
    let out_bad = dir.join("bad.jpg");
    for bad_args in [
        vec!["--flatten="],
        vec!["--flatten=red"],
        vec!["--flatten=#12345678"],
        vec!["--flatten=#ggg"],
        vec!["--flatten=white", "--flatten=black"],
    ] {
        let mut args = vec![
            missing_in.to_str().unwrap(),
            out_bad.to_str().unwrap(),
            "4",
            "4",
        ];
        args.extend(bad_args.iter().copied());
        let output = Command::new(bin).args(&args).output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(2),
            "expected exit status 2 for {bad_args:?}, got {:?} stderr={}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(all(
    feature = "png-read",
    feature = "png-write",
    feature = "jpeg-read",
    feature = "jpeg-write"
))]
#[test]
#[allow(clippy::too_many_lines)]
fn composite_then_flatten_and_flatten_then_extend_interactions() {
    use ferrisma::pipeline::{
        ChromaSubsampling, CompositeGravity, CompositeLayer, CompositeSource, Engine,
        ExtendBackground, ExtendOptions, ImageFormat, InputProfilePolicy, JpegOptions, PngOptions,
        RefusalReason, Threads, WorkingPrecision, transcode, transcode_with,
    };
    use ferrisma::recipe::{Crop, Quality, Recipe, Source};

    // Helper: read PNG IHDR (color_type, width, height) and decode RGBA8 pixels via Ferrisma.
    let decode_png_rgba = |png_bytes: &[u8]| -> (u8, u32, u32, Vec<u8>) {
        let width = u32::from_be_bytes(png_bytes[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(png_bytes[20..24].try_into().unwrap());
        let color_type = png_bytes[25];
        let cap = support::backends::Capture::new();
        transcode_with(
            png_bytes,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact { width, height })
                .with_output(OutputSettings::default_for(OutputFormat::WebP))
                .with_transform_threads(Threads::ONE),
            &cap,
        )
        .unwrap();
        (color_type, width, height, cap.into_rows())
    };

    // 16x16 transparent base: left half transparent black, right half opaque red.
    let mut base_rgba = Vec::with_capacity(16 * 16 * 4);
    for _y in 0..16 {
        for x in 0..16 {
            if x < 8 {
                base_rgba.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                base_rgba.extend_from_slice(&[220, 30, 30, 255]);
            }
        }
    }
    let base_png = build_srgb_png8(16, 16, 6, &base_rgba);

    // 8x8 translucent white watermark overlay (alpha = 128).
    let mut wm_rgba = Vec::with_capacity(8 * 8 * 4);
    for _ in 0..64 {
        wm_rgba.extend_from_slice(&[255, 255, 255, 128]);
    }
    let wm_png = build_srgb_png8(8, 8, 6, &wm_rgba);
    let layer = CompositeLayer::new(CompositeSource::bytes(wm_png, ImageFormat::Png))
        .with_gravity(CompositeGravity::Center);

    let bg = FlattenOptions::rgb(0, 0, 255);

    // 1. composite + flatten -> JPEG succeeds (composite runs before flatten!).
    let comp_flat_jpg_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(OutputSettings::Jpeg(
        JpegOptions::default()
            .with_quality(98)
            .with_chroma(ChromaSubsampling::Yuv444),
    ))
    .with_composite(layer.clone())
    .with_flatten(Some(bg))
    .with_transform_threads(Threads::ONE);
    let comp_flat_jpg = transcode(&base_png, ImageFormat::Png, &comp_flat_jpg_opts).unwrap();
    assert_eq!(comp_flat_jpg.format, OutputFormat::Jpeg);
    assert_eq!(comp_flat_jpg.report.flatten, Some(bg));
    assert_eq!(comp_flat_jpg.report.composite_layers, 1);

    // Verify PNG output matches F64Reference within <= 1 code and check exact linear math.
    let comp_flat_png_f32 = transcode(
        &base_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(layer.clone())
        .with_flatten(Some(bg))
        .with_precision(WorkingPrecision::F32)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let comp_flat_png_f64 = transcode(
        &base_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_composite(layer.clone())
        .with_flatten(Some(bg))
        .with_precision(WorkingPrecision::F64Reference)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let (ct_f32, _, _, pixels_f32) = decode_png_rgba(&comp_flat_png_f32.bytes);
    let (_, _, _, pixels_f64) = decode_png_rgba(&comp_flat_png_f64.bytes);
    assert_eq!(ct_f32, 2); // PNG Truecolor (opaque RGB)
    let max_diff = pixels_f32
        .iter()
        .zip(pixels_f64.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        max_diff <= 1,
        "composite + flatten F32 vs F64Reference max diff = {max_diff}"
    );
    // Pixel (1, 1): transparent base outside centered 8x8 watermark -> solid blue bg.
    assert_eq!(
        &pixels_f32[(16 + 1) * 4..(16 + 1) * 4 + 4],
        &[0, 0, 255, 255]
    );
    // Pixel (6, 6): transparent base inside centered 8x8 watermark (alpha 128/255 white)
    // composited first, then flattened onto blue -> linear ~(0.502, 0.502, 1.0) -> sRGB ~(188, 188, 255).
    let wm_px = &pixels_f32[(6 * 16 + 6) * 4..(6 * 16 + 6) * 4 + 4];
    assert!(
        wm_px[0].abs_diff(188) <= 1
            && wm_px[1].abs_diff(188) <= 1
            && wm_px[2] == 255
            && wm_px[3] == 255,
        "expected linear ~[188, 188, 255, 255] where watermark overlaps transparent base, got {wm_px:?}"
    );

    // Recipe multi-target (PNG + JPEG) matches transcode byte-for-byte.
    let engine = Engine::new(Threads::ONE).unwrap();
    let comp_recipe = Recipe::new()
        .variant(Crop::full())
        .widths([16])
        .formats([OutputFormat::Png, OutputFormat::Jpeg])
        .quality(Quality::High)
        .with_composite(layer)
        .with_flatten(Some(bg));
    let comp_recipe_out = engine
        .run(Source::bytes(&base_png, ImageFormat::Png), &comp_recipe)
        .unwrap();
    assert_eq!(comp_recipe_out.targets.len(), 2);
    assert_eq!(comp_recipe_out.targets[0].report.flatten, Some(bg));
    assert_eq!(comp_recipe_out.targets[0].report.composite_layers, 1);
    assert_eq!(comp_recipe_out.targets[1].format, OutputFormat::Jpeg);
    assert_eq!(comp_recipe_out.targets[1].report.flatten, Some(bg));
    assert_eq!(comp_recipe_out.targets[1].report.composite_layers, 1);

    // 2. flatten + opaque Solid extend -> JPEG succeeds, dimensions 20x20.
    let opaque_ext = ExtendOptions::uniform(2).with_background(ExtendBackground::rgb(240, 40, 20));
    let flat_ext_jpg = transcode(
        &base_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Jpeg(
            JpegOptions::default()
                .with_quality(98)
                .with_chroma(ChromaSubsampling::Yuv444),
        ))
        .with_flatten(Some(bg))
        .with_extend(Some(opaque_ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!(flat_ext_jpg.width, 20);
    assert_eq!(flat_ext_jpg.height, 20);
    assert_eq!(flat_ext_jpg.report.flatten, Some(bg));
    assert_eq!(flat_ext_jpg.report.extend, Some(opaque_ext));

    // Decode JPEG border (0, 0) -> red extend color, interior (4, 4) -> blue flatten color.
    let decode_bytes = strip_jpeg_app2_segments(&flat_ext_jpg.bytes);
    let cap = support::backends::Capture::new();
    transcode_with(
        &decode_bytes,
        ImageFormat::Jpeg,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 20,
            height: 20,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_transform_threads(Threads::ONE),
        &cap,
    )
    .unwrap();
    let dec_jpg = cap.into_rows();
    let border_px = &dec_jpg[0..4];
    assert!(
        border_px[0].abs_diff(240) <= 5
            && border_px[1].abs_diff(40) <= 5
            && border_px[2].abs_diff(20) <= 5,
        "expected opaque extend border ~(240, 40, 20), got {border_px:?}"
    );
    let inner_px = &dec_jpg[(4 * 20 + 4) * 4..(4 * 20 + 4) * 4 + 4];
    assert!(
        inner_px[0] <= 5 && inner_px[1] <= 5 && inner_px[2].abs_diff(255) <= 5,
        "expected flattened interior ~(0, 0, 255), got {inner_px:?}"
    );

    // 3. flatten + Edge extend -> JPEG succeeds.
    let edge_ext = ExtendOptions::uniform(2).with_background(ExtendBackground::Edge);
    let flat_edge_jpg = transcode(
        &base_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Jpeg(JpegOptions::default()))
        .with_flatten(Some(bg))
        .with_extend(Some(edge_ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!(flat_edge_jpg.width, 20);
    assert_eq!(flat_edge_jpg.height, 20);

    // 4. flatten + translucent Solid extend:
    //    - PNG has alpha (TruecolorAlpha, translucent border + opaque flattened interior)
    //    - JPEG refuses with UnsupportedOutputAlpha (transcode AND Recipe)!
    let alpha_ext =
        ExtendOptions::uniform(2).with_background(ExtendBackground::rgba(0, 255, 0, 128));
    let flat_alpha_png = transcode(
        &base_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_flatten(Some(bg))
        .with_extend(Some(alpha_ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let (alpha_ct, alpha_w, alpha_h, alpha_px) = decode_png_rgba(&flat_alpha_png.bytes);
    assert_eq!(alpha_ct, 6); // PNG TruecolorAlpha
    assert_eq!(alpha_w, 20);
    assert_eq!(alpha_h, 20);
    assert_eq!(&alpha_px[0..4], &[0, 255, 0, 128]);
    assert_eq!(
        &alpha_px[(4 * 20 + 4) * 4..(4 * 20 + 4) * 4 + 4],
        &[0, 0, 255, 255]
    );

    let err_transcode = transcode(
        &base_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::Jpeg(JpegOptions::default()))
        .with_flatten(Some(bg))
        .with_extend(Some(alpha_ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap_err();
    assert_eq!(err_transcode.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err_transcode.refusal_reason(),
        Some(RefusalReason::UnsupportedOutputAlpha)
    );

    let alpha_ext_recipe = Recipe::new()
        .variant(Crop::full())
        .widths([16])
        .formats([OutputFormat::Jpeg])
        .with_flatten(Some(bg))
        .with_extend(Some(alpha_ext));
    let err_recipe = engine
        .run(
            Source::bytes(&base_png, ImageFormat::Png),
            &alpha_ext_recipe,
        )
        .unwrap_err();
    assert_eq!(err_recipe.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err_recipe.refusal_reason(),
        Some(RefusalReason::UnsupportedOutputAlpha)
    );

    // 5. GrayAlpha + achromatic flatten + extend / composite grayscale rules:
    //    - achromatic opaque Solid or Edge extend -> Grayscale PNG (color type 0)
    //    - chromatic opaque Solid extend -> Truecolor PNG (color type 2)
    //    - active composite layer -> Truecolor PNG (color type 2)
    let gray_alpha_png = build_srgb_png8(8, 8, 4, &[100, 128].repeat(64));
    let white = FlattenOptions::white();

    let gray_achrom_ext =
        ExtendOptions::uniform(2).with_background(ExtendBackground::rgb(64, 64, 64));
    let out_gray_solid = transcode(
        &gray_alpha_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_flatten(Some(white))
        .with_extend(Some(gray_achrom_ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!(decode_png_rgba(&out_gray_solid.bytes).0, 0);

    let out_gray_edge = transcode(
        &gray_alpha_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_flatten(Some(white))
        .with_extend(Some(edge_ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!(decode_png_rgba(&out_gray_edge.bytes).0, 0);

    let out_gray_chrom_ext = transcode(
        &gray_alpha_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_flatten(Some(white))
        .with_extend(Some(opaque_ext))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let (chrom_ct, _, _, chrom_px) = decode_png_rgba(&out_gray_chrom_ext.bytes);
    assert_eq!(chrom_ct, 2);
    assert_eq!(&chrom_px[0..4], &[240, 40, 20, 255]);

    // Recipe parity for chromatic extend promotion on GrayAlpha + achromatic flatten.
    let gray_chrom_recipe = Recipe::new()
        .variant(Crop::full())
        .widths([8])
        .formats([OutputFormat::Png])
        .with_flatten(Some(white))
        .with_extend(Some(opaque_ext));
    let gray_chrom_recipe_out = engine
        .run(
            Source::bytes(&gray_alpha_png, ImageFormat::Png),
            &gray_chrom_recipe,
        )
        .unwrap();
    assert_eq!(
        gray_chrom_recipe_out.targets[0].bytes,
        out_gray_chrom_ext.bytes
    );

    // GrayAlpha + achromatic flatten + composite layer promotes to Truecolor PNG.
    let red_dot_png = build_srgb_png8(2, 2, 6, &[255, 0, 0, 255].repeat(4));
    let red_layer = CompositeLayer::new(CompositeSource::bytes(red_dot_png, ImageFormat::Png));
    let out_gray_comp = transcode(
        &gray_alpha_png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_flatten(Some(white))
        .with_composite(red_layer)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    let (comp_ct, _, _, comp_px) = decode_png_rgba(&out_gray_comp.bytes);
    assert_eq!(comp_ct, 2);
    assert_eq!(&comp_px[0..4], &[255, 0, 0, 255]);
}
