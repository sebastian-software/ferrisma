//! Integration tests for opt-in post-downscale sharpening (unsharp mask, ADR-0051).

use ferrisma::pipeline::{
    Engine, ImageFormat, OutputFormat, OutputGeometry, OutputSettings, ProcessingErrorKind,
    SharpenOptions, Threads, TransformOptions, transcode,
};
use ferrisma::recipe::{Crop as RecipeCrop, Quality, Recipe, Source};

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

/// Build a valid 8-bit sRGB PNG (RGB if `color_type == 2`, RGBA if `color_type == 6`).
#[cfg(feature = "png-read")]
fn build_srgb_png(width: u32, height: u32, color_type: u8, pixels: &[u8]) -> Vec<u8> {
    let channels = match color_type {
        2 => 3_usize,
        6 => 4_usize,
        _ => panic!("unsupported test PNG color_type {color_type}"),
    };
    let row_bytes = usize::try_from(width).unwrap() * channels;
    assert_eq!(pixels.len(), row_bytes * usize::try_from(height).unwrap());
    let mut raw = Vec::with_capacity((row_bytes + 1) * usize::try_from(height).unwrap());
    for row in pixels.chunks_exact(row_bytes) {
        raw.push(0); // Filter None
        raw.extend_from_slice(row);
    }

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(color_type);
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace

    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    png.extend_from_slice(&png_chunk(*b"IHDR", &ihdr));
    png.extend_from_slice(&png_chunk(*b"sRGB", &[0]));
    png.extend_from_slice(&png_chunk(*b"IDAT", &zlib_stored(&raw)));
    png.extend_from_slice(&png_chunk(*b"IEND", &[]));
    png
}

/// Invalid, non-finite, and no-op sharpening options are refused with
/// `InvalidOptions` before decoding any bytes, across both `transcode` and
/// `Recipe::validate` / `Engine::run` (ADR-0042, ADR-0051).
#[test]
fn invalid_sharpen_options_are_refused_before_decoding() {
    let bad_options = [
        SharpenOptions::default().with_sigma(f32::NAN),
        SharpenOptions::default().with_sigma(f32::INFINITY),
        SharpenOptions::default().with_sigma(f32::NEG_INFINITY),
        SharpenOptions::default().with_sigma(0.0),
        SharpenOptions::default().with_sigma(-1.0),
        SharpenOptions::default().with_sigma(0.29),
        SharpenOptions::default().with_sigma(10.01),
        SharpenOptions::default().with_amount(f32::NAN),
        SharpenOptions::default().with_amount(f32::INFINITY),
        SharpenOptions::default().with_amount(f32::NEG_INFINITY),
        SharpenOptions::default().with_amount(0.0),
        SharpenOptions::default().with_amount(-0.0),
        SharpenOptions::default().with_amount(-0.25),
        SharpenOptions::default().with_amount(5.01),
        SharpenOptions::default().with_threshold(f32::NAN),
        SharpenOptions::default().with_threshold(f32::INFINITY),
        SharpenOptions::default().with_threshold(f32::NEG_INFINITY),
        SharpenOptions::default().with_threshold(-0.01),
        SharpenOptions::default().with_threshold(1.01),
    ];

    let engine = Engine::new(Threads::ONE).unwrap();
    for bad in bad_options {
        let tx = TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_sharpen(Some(bad));
        // Pass empty/malformed bytes to confirm validation happens BEFORE decode.
        let err = transcode(&[], ImageFormat::Jpeg, &tx).unwrap_err();
        assert_eq!(
            err.kind(),
            ProcessingErrorKind::InvalidOptions,
            "transcode should refuse {bad:?} before decode, got {err}"
        );
        assert!(err.refusal_reason().is_none());

        let recipe = Recipe::new()
            .variant(RecipeCrop::full())
            .widths([16])
            .formats([OutputFormat::WebP])
            .quality(Quality::High)
            .with_sharpen(Some(bad));
        let val_err = recipe.validate().unwrap_err();
        assert_eq!(
            val_err.kind(),
            ProcessingErrorKind::InvalidOptions,
            "Recipe::validate should refuse {bad:?}, got {val_err}"
        );
        let run_err = engine
            .run(Source::bytes(&[], ImageFormat::Jpeg), &recipe)
            .unwrap_err();
        assert_eq!(
            run_err.kind(),
            ProcessingErrorKind::InvalidOptions,
            "Engine::run should refuse {bad:?} before decode, got {run_err}"
        );
    }

    // Boundary values that ARE admitted must pass `Recipe::validate()`.
    for ok in [
        SharpenOptions::new(SharpenOptions::MIN_SIGMA, 0.001)
            .with_threshold(SharpenOptions::MIN_THRESHOLD),
        SharpenOptions::new(SharpenOptions::MAX_SIGMA, SharpenOptions::MAX_AMOUNT)
            .with_threshold(SharpenOptions::MAX_THRESHOLD),
    ] {
        let recipe = Recipe::new()
            .variant(RecipeCrop::full())
            .widths([16])
            .formats([OutputFormat::WebP])
            .with_sharpen(Some(ok));
        recipe
            .validate()
            .expect("boundary sharpen options are valid");
    }
}

/// Default `TransformOptions` has sharpening disabled (`None`) and produces
/// bit-identical bytes to explicitly passing `with_sharpen(None)`.
#[cfg(all(feature = "jpeg-read", feature = "webp-write"))]
#[test]
fn default_off_sharpen_is_bit_identical_to_unsharpened_output() {
    use ferrisma::pipeline::InputProfilePolicy;

    let jpeg = include_bytes!("fixtures/decoder-work/paris-420.jpg");
    let default_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 128,
        height: 96,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_transform_threads(Threads::ONE);
    assert_eq!(default_opts.sharpen(), None);

    let explicit_none = default_opts.clone().with_sharpen(None);
    let out_default = transcode(jpeg, ImageFormat::Jpeg, &default_opts).unwrap();
    let out_none = transcode(jpeg, ImageFormat::Jpeg, &explicit_none).unwrap();
    assert_eq!(out_default.bytes, out_none.bytes);
    assert_eq!(out_default.report.sharpen, None);
    assert_eq!(out_none.report.sharpen, None);
}

/// Sharpening increases contrast across a downscaled step edge while leaving
/// flat regions unchanged, agrees between `F32` and `F64Reference`, is
/// byte-identical between sequential and multi-threaded execution and between
/// scalar and SIMD kernels, and disables the 1:1 identity bypass so sharpening
/// is never silently skipped (ADR-0042, ADR-0051).
#[cfg(feature = "png-read")]
#[test]
#[allow(clippy::too_many_lines)]
fn sharpening_enhances_downscaled_edge_contrast_and_matches_f64_parallel_and_scalar() {
    use ferrisma::pipeline::{
        KernelLevel, KernelLevelReason, ResizeFilter, WorkingPrecision, transcode_with,
    };
    use std::num::NonZeroUsize;
    use support::backends::Capture;

    // 160x160 RGB image: left half dark gray (60), right half light gray (190).
    let (w, h) = (160_u32, 160_u32);
    let mut rgb = vec![0_u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let v = if x < w / 2 { 60_u8 } else { 190_u8 };
            let idx = ((y * w + x) * 3) as usize;
            rgb[idx] = v;
            rgb[idx + 1] = v;
            rgb[idx + 2] = v;
        }
    }
    let png = build_srgb_png(w, h, 2, &rgb);

    // Use 80x80 output (>= PARALLEL_MIN_ROWS = 64) to exercise `parallel_execute`.
    let sharpen = SharpenOptions::new(1.0, 1.0);
    let base_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 80,
        height: 80,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_filter(ResizeFilter::Area)
    .with_transform_threads(Threads::ONE);

    let capture = Capture::new();
    let unsharpened_out = transcode_with(&png, ImageFormat::Png, &base_opts, &capture).unwrap();
    let unsharpened = capture.take_rows();
    assert_eq!(unsharpened_out.report.sharpen, None);

    let sharp_opts = base_opts.clone().with_sharpen(Some(sharpen));
    let sharp_out = transcode_with(&png, ImageFormat::Png, &sharp_opts, &capture).unwrap();
    let sharpened = capture.take_rows();
    assert_eq!(sharp_out.report.sharpen, Some(sharpen));

    // Check row 40 (middle) across the edge at x=39..40.
    let row_offset = 40 * 80 * 4;
    let unsharp_left = unsharpened[row_offset + 39 * 4];
    let unsharp_right = unsharpened[row_offset + 40 * 4];
    let sharp_left = sharpened[row_offset + 39 * 4];
    let sharp_right = sharpened[row_offset + 40 * 4];
    assert!(
        sharp_left < unsharp_left && sharp_right > unsharp_right,
        "expected unsharp mask to deepen dark side and brighten light side of step edge: \
         unsharp=({unsharp_left}, {unsharp_right}), sharp=({sharp_left}, {sharp_right})"
    );
    assert!(
        i32::from(sharp_right) - i32::from(sharp_left)
            > i32::from(unsharp_right) - i32::from(unsharp_left),
        "edge contrast must strictly increase"
    );

    // Flat interior far from the edge (x = 5 and x = 74) must stay unchanged.
    assert_eq!(sharpened[row_offset + 5 * 4], 60);
    assert_eq!(sharpened[row_offset + 74 * 4], 190);

    // Parallel execution (`Threads::Count(4)`) is 100% byte-identical to sequential.
    let parallel_opts = sharp_opts
        .clone()
        .with_transform_threads(Threads::Count(NonZeroUsize::new(4).unwrap()));
    let par_out = transcode_with(&png, ImageFormat::Png, &parallel_opts, &capture).unwrap();
    let parallel_rows = capture.take_rows();
    assert_eq!(
        sharpened, parallel_rows,
        "parallel sharpened rows must be byte-identical to sequential"
    );
    assert!(par_out.report.transform_threads > 1);

    // Scalar kernel ceiling is 100% byte-identical to default SIMD kernels.
    let scalar_opts = sharp_opts
        .clone()
        .with_kernel_level_ceiling(Some(KernelLevel::Scalar));
    let _ = transcode_with(&png, ImageFormat::Png, &scalar_opts, &capture).unwrap();
    let scalar_rows = capture.take_rows();
    assert_eq!(
        sharpened, scalar_rows,
        "SIMD sharpened rows must be bit-identical to Scalar"
    );

    // F64Reference oracle agrees with F32 within at most 1 sRGB8 code.
    let f64_opts = sharp_opts
        .clone()
        .with_precision(WorkingPrecision::F64Reference);
    let _ = transcode_with(&png, ImageFormat::Png, &f64_opts, &capture).unwrap();
    let f64_rows = capture.take_rows();
    let max_diff = sharpened
        .iter()
        .zip(&f64_rows)
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        max_diff <= 1,
        "F32 sharpened output drifted from F64Reference by {max_diff} codes"
    );

    // 1:1 exact dimensions with sharpen MUST NOT take the identity bypass (ADR-0042).
    let identity_sharp_opts = TransformOptions::new(OutputGeometry::Exact {
        width: w,
        height: h,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_transform_threads(Threads::ONE)
    .with_sharpen(Some(sharpen));
    let id_out = transcode_with(&png, ImageFormat::Png, &identity_sharp_opts, &capture).unwrap();
    let id_rows = capture.take_rows();
    assert_ne!(
        id_out.report.kernel_level_reason,
        KernelLevelReason::Bypassed,
        "sharpening must disable the 1:1 identity bypass"
    );
    let id_row = 80 * 160 * 4;
    assert!(
        id_rows[id_row + 79 * 4] < 60 && id_rows[id_row + 80 * 4] > 190,
        "1:1 sharpened edge must enhance contrast: ({}, {})",
        id_rows[id_row + 79 * 4],
        id_rows[id_row + 80 * 4]
    );
}

/// A nonzero `threshold` suppresses sharpening on subtle/low-contrast edges
/// while still sharpening strong edges in the same image (ADR-0051).
#[cfg(feature = "png-read")]
#[test]
fn threshold_suppresses_low_contrast_regions_while_sharpening_strong_edges() {
    use ferrisma::pipeline::{ResizeFilter, transcode_with};
    use support::backends::Capture;

    // 128x64 RGB image:
    // - Left half (x 0..64): subtle step at x=32 from 120 to 128 (~0.02 linear diff)
    // - Right half (x 64..128): strong step at x=96 from 40 to 220 (~0.70 linear diff)
    let (w, h) = (128_u32, 64_u32);
    let mut rgb = vec![0_u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let v = if x < 32 {
                120_u8
            } else if x < 64 {
                128_u8
            } else if x < 96 {
                40_u8
            } else {
                220_u8
            };
            let idx = ((y * w + x) * 3) as usize;
            rgb[idx] = v;
            rgb[idx + 1] = v;
            rgb[idx + 2] = v;
        }
    }
    let png = build_srgb_png(w, h, 2, &rgb);

    let base_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 64,
        height: 32,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_filter(ResizeFilter::Area)
    .with_transform_threads(Threads::ONE);

    let capture = Capture::new();
    let _ = transcode_with(&png, ImageFormat::Png, &base_opts, &capture).unwrap();
    let unsharpened = capture.take_rows();

    let thresholded_opts = base_opts
        .clone()
        .with_sharpen(Some(SharpenOptions::new(1.0, 1.5).with_threshold(0.08)));
    let _ = transcode_with(&png, ImageFormat::Png, &thresholded_opts, &capture).unwrap();
    let sharpened = capture.take_rows();

    // Every pixel in the subtle region (x in 0..24, well clear of the x=32 transition)
    // must be bit-identical to unsharpened output.
    for y in 0..32_usize {
        for x in 0..24_usize {
            let idx = (y * 64 + x) * 4;
            assert_eq!(
                &sharpened[idx..idx + 4],
                &unsharpened[idx..idx + 4],
                "threshold should suppress sharpening at subtle pixel ({x}, {y})"
            );
        }
    }

    // The strong step edge at x=47..48 (middle of right half) MUST be sharpened.
    let mid = 16 * 64 * 4;
    assert!(
        sharpened[mid + 47 * 4] < unsharpened[mid + 47 * 4]
            && sharpened[mid + 48 * 4] > unsharpened[mid + 48 * 4],
        "strong edge must sharpen despite threshold: unsharp=({}, {}), sharp=({}, {})",
        unsharpened[mid + 47 * 4],
        unsharpened[mid + 48 * 4],
        sharpened[mid + 47 * 4],
        sharpened[mid + 48 * 4]
    );
}

/// Regression for continuous soft-thresholding stability across `F32` vs
/// `F64Reference` and `Scalar` vs SIMD (`Neon`/`Avx2`) when a pixel's
/// `|orig - blurred|` straddles `threshold` by 1 ULP (ADR-0021, ADR-0051).
#[cfg(feature = "png-read")]
#[test]
fn threshold_boundary_is_continuous_between_f32_f64_and_scalar_simd() {
    use ferrisma::pipeline::{KernelLevel, ResizeFilter, WorkingPrecision, transcode_with};
    use support::backends::Capture;

    let capture = Capture::new();
    let cases: &[(&str, &[u8], u32, SharpenOptions)] = &[
        (
            "f32-vs-f64 straddle (4x1 -> 2x1)",
            &[125, 125, 226, 226],
            2,
            SharpenOptions::new(0.75, 1.0).with_threshold(0.13),
        ),
        (
            "scalar-vs-avx2 1-ULP horizontal reduction straddle (8x1 -> 2x1)",
            &[128, 48, 75, 165, 226, 226, 226, 226],
            2,
            SharpenOptions::new(0.75, 1.0).with_threshold(0.137_505_6),
        ),
    ];

    for &(label, gray_row, out_w, sharpen) in cases {
        let in_w = u32::try_from(gray_row.len()).unwrap();
        let mut rgb = Vec::with_capacity(gray_row.len() * 3);
        for &v in gray_row {
            rgb.extend_from_slice(&[v, v, v]);
        }
        let png = build_srgb_png(in_w, 1, 2, &rgb);

        let base = TransformOptions::new(OutputGeometry::Exact {
            width: out_w,
            height: 1,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_filter(ResizeFilter::Area)
        .with_transform_threads(Threads::ONE)
        .with_sharpen(Some(sharpen));

        let _ = transcode_with(&png, ImageFormat::Png, &base, &capture).unwrap();
        let simd_f32 = capture.take_rows();

        let _ = transcode_with(
            &png,
            ImageFormat::Png,
            &base
                .clone()
                .with_kernel_level_ceiling(Some(KernelLevel::Scalar)),
            &capture,
        )
        .unwrap();
        let scalar_f32 = capture.take_rows();

        let _ = transcode_with(
            &png,
            ImageFormat::Png,
            &base.with_precision(WorkingPrecision::F64Reference),
            &capture,
        )
        .unwrap();
        let oracle_f64 = capture.take_rows();

        let diff_scalar = simd_f32
            .iter()
            .zip(&scalar_f32)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        let diff_f64 = simd_f32
            .iter()
            .zip(&oracle_f64)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        let diff_scalar_f64 = scalar_f32
            .iter()
            .zip(&oracle_f64)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);

        assert!(
            diff_scalar <= 1 && diff_f64 <= 1 && diff_scalar_f64 <= 1,
            "{label}: threshold boundary discontinuity exceeded ADR-0021 1-code bound: \
             simd_f32={simd_f32:?}, scalar_f32={scalar_f32:?}, oracle_f64={oracle_f64:?}"
        );
    }
}

/// Regression for near-zero Lanczos3 alpha cancellation in premultiplied blur
/// inputs: rounding sign flips (`-4.70e-10` vs `+1.04e-10`) between `F32` and
/// `F64Reference` or `Scalar`/`Neon` and `Avx2` must stay continuous and within
/// ADR-0021's 1-code bound (ADR-0051).
#[cfg(feature = "png-read")]
#[test]
fn near_zero_lanczos_alpha_cancellation_stays_continuous_across_precision_and_isa() {
    use ferrisma::pipeline::{KernelLevel, ResizeFilter, WorkingPrecision, transcode_with};
    use support::backends::Capture;

    let capture = Capture::new();
    let cases: &[(&str, [u8; 5], [u8; 5])] = &[
        (
            "f32-vs-f64 near-zero alpha sign flip",
            [0, 255, 255, 255, 0],
            [0, 2, 19, 82, 149],
        ),
        (
            "scalar-vs-avx2 near-zero alpha sign flip",
            [0, 255, 255, 255, 0],
            [0, 7, 27, 37, 188],
        ),
        (
            "near-zero positive alpha slope sensitivity",
            [255, 255, 255, 255, 91],
            [16, 0, 34, 18, 252],
        ),
    ];

    for &(label, gray, alphas) in cases {
        let mut rgba = Vec::with_capacity(5 * 4);
        for (&g, &a) in gray.iter().zip(&alphas) {
            rgba.extend_from_slice(&[g, g, g, a]);
        }
        let png = build_srgb_png(5, 1, 6, &rgba);

        let base = TransformOptions::new(OutputGeometry::Exact {
            width: 2,
            height: 1,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_filter(ResizeFilter::Lanczos3)
        .with_transform_threads(Threads::ONE)
        .with_sharpen(Some(SharpenOptions::new(1.0, 5.0).with_threshold(0.0)));

        let _ = transcode_with(&png, ImageFormat::Png, &base, &capture).unwrap();
        let simd_f32 = capture.take_rows();

        let _ = transcode_with(
            &png,
            ImageFormat::Png,
            &base
                .clone()
                .with_kernel_level_ceiling(Some(KernelLevel::Scalar)),
            &capture,
        )
        .unwrap();
        let scalar_f32 = capture.take_rows();

        let _ = transcode_with(
            &png,
            ImageFormat::Png,
            &base.with_precision(WorkingPrecision::F64Reference),
            &capture,
        )
        .unwrap();
        let oracle_f64 = capture.take_rows();

        let diff_scalar = simd_f32
            .iter()
            .zip(&scalar_f32)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        let diff_f64 = simd_f32
            .iter()
            .zip(&oracle_f64)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        let diff_scalar_f64 = scalar_f32
            .iter()
            .zip(&oracle_f64)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);

        assert!(
            diff_scalar <= 1 && diff_f64 <= 1 && diff_scalar_f64 <= 1,
            "{label}: near-zero alpha discontinuity exceeded ADR-0021 1-code bound: \
             simd_f32={simd_f32:?}, scalar_f32={scalar_f32:?}, oracle_f64={oracle_f64:?}"
        );
    }
}

/// 16-bit precision regressions for near-zero Lanczos3 alpha cancellation
/// (both near-zero blurred alpha and near-zero original alpha with large
/// blurred alpha): must stay within ADR-0021's 1-code bound in 16-bit sRGB
/// output across `F32` SIMD, `Scalar`, and `F64Reference` (ADR-0021, ADR-0051).
#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn near_zero_lanczos_alpha_16bit_stays_within_one_code_bound() {
    use ferrisma::pipeline::{
        BitDepth, KernelLevel, PngOptions, ResizeFilter, WorkingPrecision, transcode,
    };

    type Case = (&'static str, [u8; 5], [u8; 5], u32, f32);
    type Case4 = (&'static str, [u8; 4], [u8; 4], u32, f32);

    let decode_rgba16 = |bytes: &[u8]| -> Vec<u16> {
        let meta =
            ferrisma_png::parse_metadata(bytes, 1_000_000, 1_000_000).expect("parse 16-bit PNG");
        assert!(matches!(
            ferrisma_png::OutputFormat::from_metadata(&meta),
            ferrisma_png::OutputFormat::Rgb16 | ferrisma_png::OutputFormat::Rgba16
        ));
        let mut out = Vec::new();
        ferrisma_png::decode_streaming_rows::<std::convert::Infallible>(
            bytes,
            &meta,
            0..meta.ihdr.height,
            |_, row| {
                match row {
                    ferrisma_png::DecodedRow::U16(samples) => out.extend_from_slice(samples),
                    ferrisma_png::DecodedRow::U8(_) => panic!("expected U16 row, got U8"),
                }
                Ok(())
            },
        )
        .expect("decode 16-bit PNG");
        out
    };

    let cases: &[Case] = &[
        (
            "near-zero blurred alpha 5x1->3x1 sigma=0.5",
            [0, 0, 0, 0, 1],
            [0, 1, 0, 58, 236],
            3,
            0.5,
        ),
        (
            "near-zero original alpha 5x1->2x1 sigma=0.75",
            [200, 200, 200, 200, 200],
            [0, 0, 35, 0, 149],
            2,
            0.75,
        ),
        (
            "near-zero original alpha 5x1->2x1 sigma=1.0",
            [200, 200, 200, 200, 200],
            [0, 0, 35, 0, 149],
            2,
            1.0,
        ),
    ];

    let four_px_cases: &[Case4] = &[
        (
            "tapered low original alpha 4x1->3x1 sigma=1.0",
            [0, 243, 255, 160],
            [0, 89, 160, 150],
            3,
            1.0,
        ),
        (
            "large-sigma tapered dark toe 4x1->2x1 sigma=7.5",
            [215, 215, 253, 253],
            [118, 118, 216, 216],
            2,
            7.5,
        ),
        (
            "large-sigma tapered dark toe 4x1->2x1 sigma=10.0",
            [211, 211, 247, 247],
            [119, 119, 219, 219],
            2,
            10.0,
        ),
    ];

    let run_16bit_case = |label: &str, gray: &[u8], alphas: &[u8], out_w: u32, sigma: f32| {
        let in_w = u32::try_from(gray.len()).unwrap();
        let mut rgba = Vec::with_capacity(gray.len() * 4);
        for (&g, &a) in gray.iter().zip(alphas) {
            rgba.extend_from_slice(&[g, g, g, a]);
        }
        let png = build_srgb_png(in_w, 1, 6, &rgba);

        let base = TransformOptions::new(OutputGeometry::Exact {
            width: out_w,
            height: 1,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(16)),
        ))
        .with_filter(ResizeFilter::Lanczos3)
        .with_transform_threads(Threads::ONE)
        .with_sharpen(Some(SharpenOptions::new(sigma, 5.0).with_threshold(0.0)));

        let simd_f32 = decode_rgba16(&transcode(&png, ImageFormat::Png, &base).unwrap().bytes);
        let scalar_f32 = decode_rgba16(
            &transcode(
                &png,
                ImageFormat::Png,
                &base
                    .clone()
                    .with_kernel_level_ceiling(Some(KernelLevel::Scalar)),
            )
            .unwrap()
            .bytes,
        );
        let oracle_f64 = decode_rgba16(
            &transcode(
                &png,
                ImageFormat::Png,
                &base.with_precision(WorkingPrecision::F64Reference),
            )
            .unwrap()
            .bytes,
        );

        let diff_scalar = simd_f32
            .iter()
            .zip(&scalar_f32)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        let diff_f64 = simd_f32
            .iter()
            .zip(&oracle_f64)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        let diff_scalar_f64 = scalar_f32
            .iter()
            .zip(&oracle_f64)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);

        assert!(
            diff_scalar <= 1 && diff_f64 <= 1 && diff_scalar_f64 <= 1,
            "{label}: 16-bit near-zero Lanczos alpha exceeded ADR-0021 1-code bound: \
             simd_f32={simd_f32:?}, scalar_f32={scalar_f32:?}, oracle_f64={oracle_f64:?}"
        );
    };

    for &(label, gray, alphas, out_w, sigma) in cases {
        run_16bit_case(label, &gray, &alphas, out_w, sigma);
    }
    for &(label, gray, alphas, out_w, sigma) in four_px_cases {
        run_16bit_case(label, &gray, &alphas, out_w, sigma);
    }

    // Opaque high-ratio Area downscale (256x1 -> 2x1: 128 pixels at gray 198
    // followed by 128 pixels at gray 248, sigma=1.0, amount=5.0, threshold=0.0,
    // PNG16): deep (>8-bit) sharpened transforms promote to `F64Reference` so
    // pre-sharpening resampling rounding cannot be amplified beyond 1 sRGB16
    // code (ADR-0021, ADR-0051).
    let mut rgb256 = Vec::with_capacity(256 * 3);
    for x in 0..256 {
        let g = if x < 128 { 198_u8 } else { 248_u8 };
        rgb256.extend_from_slice(&[g, g, g]);
    }
    let area_png = build_srgb_png(256, 1, 2, &rgb256);
    let area_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 2,
        height: 1,
    })
    .with_output(OutputSettings::Png(
        PngOptions::default().with_depth(BitDepth::Exact(16)),
    ))
    .with_filter(ResizeFilter::Area)
    .with_transform_threads(Threads::ONE)
    .with_sharpen(Some(SharpenOptions::new(1.0, 5.0).with_threshold(0.0)));
    let area_default = transcode(&area_png, ImageFormat::Png, &area_opts).unwrap();
    let area_oracle = transcode(
        &area_png,
        ImageFormat::Png,
        &area_opts.with_precision(WorkingPrecision::F64Reference),
    )
    .unwrap();
    assert_eq!(
        area_default.report.working_precision,
        WorkingPrecision::F64Reference,
        "deep (>8-bit) sharpened output must honestly report F64Reference working precision"
    );
    assert_eq!(
        decode_rgba16(&area_default.bytes),
        decode_rgba16(&area_oracle.bytes),
        "256x1->2x1 Area PNG16 sharpened output must match F64Reference exactly"
    );

    // Extreme-ratio 8-bit Area downscale (32768x1 -> 2x1: 16384 pixels at gray
    // 198 followed by 16384 pixels at gray 248, sigma=1.0, amount=5.0,
    // threshold=0.0, 8-bit sRGB): combined tap count exceeds the f32 bound so
    // the transform promotes to F64Reference, preventing a 2-code sRGB8 drift
    // (11 vs 9) (ADR-0021, ADR-0051).
    let mut wide_rgb = Vec::with_capacity(32768 * 3);
    for x in 0..32768 {
        let g = if x < 16384 { 198_u8 } else { 248_u8 };
        wide_rgb.extend_from_slice(&[g, g, g]);
    }
    let area32k_png = build_srgb_png(32768, 1, 2, &wide_rgb);
    let area32k_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 2,
        height: 1,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Png))
    .with_filter(ResizeFilter::Area)
    .with_transform_threads(Threads::ONE)
    .with_sharpen(Some(SharpenOptions::new(1.0, 5.0).with_threshold(0.0)));
    let area32k_default = transcode(&area32k_png, ImageFormat::Png, &area32k_opts).unwrap();
    let area32k_oracle = transcode(
        &area32k_png,
        ImageFormat::Png,
        &area32k_opts.with_precision(WorkingPrecision::F64Reference),
    )
    .unwrap();
    assert_eq!(
        area32k_default.report.working_precision,
        WorkingPrecision::F64Reference,
        "extreme-ratio 8-bit sharpened downscale must honestly report F64Reference"
    );
    assert_eq!(
        area32k_default.bytes, area32k_oracle.bytes,
        "32768x1->2x1 Area 8-bit sharpened output must match F64Reference exactly"
    );

    // Mixed-axis Lanczos3 resize (205x6 -> 10x36, 8-bit): X downscales (~123
    // taps) while Y upscales with clamped scale=1.0 (6 taps), totaling 129 > 128
    // taps and promoting cleanly to F64Reference (ADR-0021, ADR-0051).
    let mut mixed_axis_rgb = Vec::with_capacity(205 * 6 * 3);
    for y in 0..6_u32 {
        for x in 0..205_u32 {
            let g = if x < 102 { 198_u8 } else { 248_u8 };
            let b = g.saturating_sub(u8::try_from(y * 10).unwrap());
            mixed_axis_rgb.extend_from_slice(&[g, g, b]);
        }
    }
    let mixed_axis_png = build_srgb_png(205, 6, 2, &mixed_axis_rgb);
    let mixed_axis_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 10,
        height: 36,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Png))
    .with_filter(ResizeFilter::Lanczos3)
    .with_transform_threads(Threads::ONE)
    .with_sharpen(Some(SharpenOptions::new(1.0, 5.0).with_threshold(0.0)));
    let mixed_axis_default =
        transcode(&mixed_axis_png, ImageFormat::Png, &mixed_axis_opts).unwrap();
    let mixed_axis_oracle = transcode(
        &mixed_axis_png,
        ImageFormat::Png,
        &mixed_axis_opts.with_precision(WorkingPrecision::F64Reference),
    )
    .unwrap();
    assert_eq!(
        mixed_axis_default.report.working_precision,
        WorkingPrecision::F64Reference,
        "mixed-axis 205x6->10x36 Lanczos3 sharpened transform must promote to F64Reference"
    );
    assert_eq!(
        mixed_axis_default.bytes, mixed_axis_oracle.bytes,
        "mixed-axis 205x6->10x36 Lanczos3 sharpened output must match F64Reference exactly"
    );
}

/// Alpha-normalized premultiplied unsharp masking prevents transparent pixels
/// (and hidden RGB behind alpha=0) from bleeding dark or bright halos into
/// constant-color opaque or semi-transparent foreground shapes, for both `Area`
/// and `Lanczos3`, while preserving the alpha channel verbatim (ADR-0051).
#[cfg(feature = "png-read")]
#[test]
fn straight_alpha_sharpening_prevents_transparent_halo_bleeding() {
    use ferrisma::pipeline::{ResizeFilter, transcode_with};
    use support::backends::Capture;

    // 128x128 RGBA image:
    // - Background: fully transparent with bright yellow hidden color (255, 255, 0, 0)
    // - Top-left square (16..56, 16..56): constant opaque red (200, 40, 40, 255)
    // - Bottom-right square (72..112, 72..112): constant semi-transparent teal (30, 180, 170, 128)
    let (w, h) = (128_u32, 128_u32);
    let mut rgba = vec![0_u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let pixel = if (16..56).contains(&x) && (16..56).contains(&y) {
                [200, 40, 40, 255]
            } else if (72..112).contains(&x) && (72..112).contains(&y) {
                [30, 180, 170, 128]
            } else {
                [255, 255, 0, 0]
            };
            let idx = ((y * w + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&pixel);
        }
    }
    let png = build_srgb_png(w, h, 6, &rgba);

    let capture = Capture::new();
    for filter in [ResizeFilter::Area, ResizeFilter::Lanczos3] {
        let base_opts = TransformOptions::new(OutputGeometry::Exact {
            width: 64,
            height: 64,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_filter(filter)
        .with_transform_threads(Threads::ONE);

        let _ = transcode_with(&png, ImageFormat::Png, &base_opts, &capture).unwrap();
        let unsharpened = capture.take_rows();

        let sharp_opts = base_opts
            .clone()
            .with_sharpen(Some(SharpenOptions::new(1.5, 2.0)));
        let _ = transcode_with(&png, ImageFormat::Png, &sharp_opts, &capture).unwrap();
        let sharpened = capture.take_rows();

        for y in 0..64_usize {
            for x in 0..64_usize {
                let idx = (y * 64 + x) * 4;
                let u = &unsharpened[idx..idx + 4];
                let s = &sharpened[idx..idx + 4];
                // Alpha channel must be bit-identical: sharpening never mutates alpha.
                assert_eq!(
                    s[3], u[3],
                    "{filter:?}: alpha changed at ({x}, {y}): unsharp={}, sharp={}",
                    u[3], s[3]
                );
                if s[3] == 0 {
                    assert_eq!(
                        s,
                        &[0, 0, 0, 0],
                        "{filter:?}: transparent pixel at ({x}, {y}) must remain canonical transparent black"
                    );
                } else {
                    // Each shape has constant straight RGB, so alpha-normalized
                    // sharpening must introduce zero halo along the alpha boundary.
                    for c in 0..3 {
                        let diff = s[c].abs_diff(u[c]);
                        assert!(
                            diff <= 1,
                            "{filter:?}: alpha halo bleed at ({x}, {y}) ch={c}: unsharp={u:?}, sharp={s:?}"
                        );
                    }
                }
            }
        }
    }
}

/// The sharpening ring buffer is charged honestly to `MemoryBudget` with zero
/// full-frame engine intermediates, uses `O(radius * width)` memory instead of
/// `O(height * width)`, and fails closed with `ResourceExhausted` when the
/// budget cannot fit the ring buffer (ADR-0004, ADR-0051).
#[cfg(feature = "png-read")]
#[test]
fn streaming_sharpen_charges_ring_buffer_to_memory_budget_without_full_frame_intermediate() {
    use ferrisma::pipeline::{ResizeFilter, transcode_with};
    use support::backends::Capture;

    // Tall image: 64x512 -> 32x256.
    // A full-frame f32 RGBA intermediate would cost 32 * 256 * 16 = 131,072 bytes.
    // With sigma = 2.0 (radius = 6), the sharpen ring holds (6+1) + (12+1) + 2 = 22 rows
    // = 22 * 32 * 16 = 11,264 bytes — far below a full frame!
    let (w, h) = (64_u32, 512_u32);
    let mut rgb = vec![0_u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let v = u8::try_from((x * 3 + y) % 256).unwrap();
            let idx = ((y * w + x) * 3) as usize;
            rgb[idx] = v;
            rgb[idx + 1] = v.wrapping_add(40);
            rgb[idx + 2] = v.wrapping_add(80);
        }
    }
    let png = build_srgb_png(w, h, 2, &rgb);

    let capture = Capture::new();
    let base_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 32,
        height: 256,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_filter(ResizeFilter::Area)
    .with_transform_threads(Threads::ONE);

    let unsharp = transcode_with(&png, ImageFormat::Png, &base_opts, &capture).unwrap();
    let sharp = transcode_with(
        &png,
        ImageFormat::Png,
        &base_opts
            .clone()
            .with_sharpen(Some(SharpenOptions::new(2.0, 0.75))),
        &capture,
    )
    .unwrap();

    assert_eq!(sharp.report.engine_full_frame_intermediates, 0);
    assert!(
        sharp.report.peak_managed_bytes > unsharp.report.peak_managed_bytes,
        "sharpen ring buffer must be charged to peak_managed_bytes: unsharp={}, sharp={}",
        unsharp.report.peak_managed_bytes,
        sharp.report.peak_managed_bytes
    );
    let full_frame_f32_bytes = 32 * 256 * 16;
    let sharpen_delta_bytes = sharp.report.peak_managed_bytes - unsharp.report.peak_managed_bytes;
    assert!(
        sharpen_delta_bytes < full_frame_f32_bytes / 4,
        "streaming sharpen ring delta ({sharpen_delta_bytes} B) must stay O(radius * width), far below full-frame f32 RGBA ({full_frame_f32_bytes} B)"
    );

    // Budget tightly between unsharpened peak and sharpened peak must fail cleanly.
    let tight_budget = unsharp.report.peak_managed_bytes + 64;
    assert!(tight_budget < sharp.report.peak_managed_bytes);
    let err = transcode_with(
        &png,
        ImageFormat::Png,
        &base_opts
            .with_sharpen(Some(SharpenOptions::new(2.0, 0.75)))
            .with_max_managed_bytes(tight_budget),
        &capture,
    )
    .unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);
}

/// `Recipe::with_sharpen` matches standalone `transcode` byte-for-byte across
/// shared multi-format intermediates and single-target execution, and
/// `Recipe::hash()` / `canonical_json()` reflect sharpening accurately while
/// leaving default (`None`) hashes unchanged (ADR-0045, ADR-0051).
#[cfg(all(feature = "png-read", feature = "png-write", feature = "webp-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn recipe_sharpen_matches_transcode_and_updates_canonical_hash() {
    use ferrisma::pipeline::WorkingPrecision;
    use std::num::NonZeroUsize;

    let base_recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([64])
        .formats([OutputFormat::Png, OutputFormat::WebP])
        .quality(Quality::High);
    assert!(!base_recipe.canonical_json().contains("\"sharpen\""));

    let with_default_sharpen = base_recipe
        .clone()
        .with_sharpen(Some(SharpenOptions::default()));
    assert!(
        with_default_sharpen
            .canonical_json()
            .contains("\"sharpen\":")
    );
    assert_ne!(base_recipe.hash(), with_default_sharpen.hash());

    // Changing any of sigma, amount, or threshold produces a distinct hash.
    let diff_sigma = base_recipe
        .clone()
        .with_sharpen(Some(SharpenOptions::default().with_sigma(1.5)));
    let diff_amount = base_recipe
        .clone()
        .with_sharpen(Some(SharpenOptions::default().with_amount(1.0)));
    let diff_threshold = base_recipe
        .clone()
        .with_sharpen(Some(SharpenOptions::default().with_threshold(0.05)));
    assert_ne!(with_default_sharpen.hash(), diff_sigma.hash());
    assert_ne!(with_default_sharpen.hash(), diff_amount.hash());
    assert_ne!(with_default_sharpen.hash(), diff_threshold.hash());

    // `-0.0` threshold canonicalizes identically to `+0.0`.
    let neg_zero = base_recipe
        .clone()
        .with_sharpen(Some(SharpenOptions::default().with_threshold(-0.0)));
    assert_eq!(with_default_sharpen.hash(), neg_zero.hash());

    // End-to-end Recipe vs transcode byte-identity across shared PNG + WebP targets.
    let (w, h) = (128_u32, 128_u32);
    let mut rgb = vec![0_u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let checker = ((x / 16) + (y / 16)) % 2 == 0;
            let idx = ((y * w + x) * 3) as usize;
            rgb[idx] = if checker { 40 } else { 215 };
            rgb[idx + 1] = if checker { 90 } else { 190 };
            rgb[idx + 2] = if checker { 160 } else { 70 };
        }
    }
    let png = build_srgb_png(w, h, 2, &rgb);

    let sharpen = SharpenOptions::new(1.2, 0.85).with_threshold(0.02);
    let engine = Engine::new(Threads::Count(NonZeroUsize::new(2).unwrap())).unwrap();

    let webp_override = ferrisma::pipeline::WebpOptions::Lossy(
        ferrisma::pipeline::WebpLossy::default()
            .with_quality(85.0)
            .with_method(4),
    );
    for precision in [WorkingPrecision::F32, WorkingPrecision::F64Reference] {
        let recipe = Recipe::new()
            .variant(RecipeCrop::full())
            .widths([64])
            .formats([OutputFormat::Png, OutputFormat::WebP])
            .quality(Quality::High)
            .with_webp_options(webp_override.clone())
            .with_precision(precision)
            .with_sharpen(Some(sharpen));
        let recipe_out = engine
            .run(Source::bytes(&png, ImageFormat::Png), &recipe)
            .unwrap();
        assert_eq!(recipe_out.targets.len(), 2);

        for target in &recipe_out.targets {
            assert_eq!(target.report.sharpen, Some(sharpen));
            let output_settings = match target.format {
                OutputFormat::Png => OutputSettings::default_for(OutputFormat::Png),
                OutputFormat::WebP => OutputSettings::WebP(webp_override.clone()),
                _ => unreachable!(),
            };
            let tx_opts = TransformOptions::new(OutputGeometry::Exact {
                width: target.width,
                height: target.height,
            })
            .with_output(output_settings)
            .with_precision(precision)
            .with_transform_threads(Threads::ONE)
            .with_encoder_threads(Threads::ONE)
            .with_sharpen(Some(sharpen));
            let tx_out = transcode(&png, ImageFormat::Png, &tx_opts).unwrap();
            assert_eq!(
                target.bytes, tx_out.bytes,
                "Recipe output for {:?} ({precision:?}) must match transcode byte-for-byte",
                target.format
            );
        }
    }

    // Mixed-depth sharpened Recipe (16-bit PNG input -> 8-bit WebP + 16-bit PNG):
    // 8-bit stays on F32 while 16-bit promotes to F64Reference, matching
    // standalone transcode byte-for-byte.
    let png16 = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: w,
            height: h,
        })
        .with_output(OutputSettings::Png(
            ferrisma::pipeline::PngOptions::default()
                .with_depth(ferrisma::pipeline::BitDepth::Exact(16)),
        ))
        .with_transform_threads(Threads::ONE),
    )
    .unwrap()
    .bytes;
    let mixed_recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([64])
        .formats([OutputFormat::Png, OutputFormat::WebP])
        .quality(Quality::High)
        .with_webp_options(webp_override.clone())
        .with_sharpen(Some(sharpen));
    let mixed_out = engine
        .run(Source::bytes(&png16, ImageFormat::Png), &mixed_recipe)
        .unwrap();
    assert_eq!(mixed_out.targets.len(), 2);
    for target in &mixed_out.targets {
        let (output_settings, expected_prec) = match target.format {
            OutputFormat::Png => (
                OutputSettings::default_for(OutputFormat::Png),
                WorkingPrecision::F64Reference,
            ),
            OutputFormat::WebP => (
                OutputSettings::WebP(webp_override.clone()),
                WorkingPrecision::F32,
            ),
            _ => unreachable!(),
        };
        assert_eq!(target.report.working_precision, expected_prec);
        let tx_out = transcode(
            &png16,
            ImageFormat::Png,
            &TransformOptions::new(OutputGeometry::Exact {
                width: target.width,
                height: target.height,
            })
            .with_output(output_settings)
            .with_transform_threads(Threads::ONE)
            .with_encoder_threads(Threads::ONE)
            .with_sharpen(Some(sharpen)),
        )
        .unwrap();
        assert_eq!(
            target.bytes, tx_out.bytes,
            "Mixed-depth sharpened Recipe {:?} must match transcode byte-for-byte",
            target.format
        );
    }
}

/// CLI `--sharpen`, `--sharpen-sigma=`, `--sharpen-amount=`, and
/// `--sharpen-threshold=` run end-to-end, match the library API byte-for-byte,
/// and reject invalid/incomplete/repeated combinations with exit status 2.
#[cfg(all(feature = "jpeg-read", feature = "webp-write"))]
#[test]
fn cli_sharpen_flags_run_end_to_end_and_match_api() {
    use ferrisma::pipeline::InputProfilePolicy;
    use std::process::ExitCode;

    let tmp_dir =
        std::env::temp_dir().join(format!("ferrisma-sharpen-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let in_path = tmp_dir.join("in.jpg");
    let out_path = tmp_dir.join("out.webp");
    let jpeg = include_bytes!("fixtures/decoder-work/paris-420.jpg");
    std::fs::write(&in_path, jpeg).unwrap();

    let args: Vec<String> = [
        "ferrisma",
        in_path.to_str().unwrap(),
        out_path.to_str().unwrap(),
        "96",
        "64",
        "--assume-srgb",
        "--sharpen-sigma=1.25",
        "--sharpen-amount=0.8",
        "--sharpen-threshold=0.03",
        "--transform-threads=1",
    ]
    .map(String::from)
    .to_vec();

    let code = ferrisma::cli::main(&args, None);
    assert_eq!(code, ExitCode::SUCCESS);
    let cli_bytes = std::fs::read(&out_path).unwrap();

    let expected = transcode(
        jpeg,
        ImageFormat::Jpeg,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 96,
            height: 64,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_transform_threads(Threads::ONE)
        .with_sharpen(Some(SharpenOptions::new(1.25, 0.8).with_threshold(0.03))),
    )
    .unwrap();
    assert_eq!(cli_bytes, expected.bytes);

    // Invalid CLI flags (including out-of-range decimals that would round back
    // into bounds in f32) return exit code 2 before opening the input file.
    let missing_input = tmp_dir.join("does-not-exist.jpg");
    let bad_cli_cases: &[&[&str]] = &[
        &["--sharpen-amount=0"],
        &["--sharpen-amount=5.00000001"],
        &["--sharpen-sigma=10.0000001"],
        &["--sharpen-sigma=0.29999999"],
        &["--sharpen", "--sharpen-threshold=1.00000001"],
        &["--sharpen-amount=1e-50"],
    ];
    for extra in bad_cli_cases {
        let mut bad_args: Vec<String> = vec![
            "ferrisma".to_owned(),
            missing_input.to_str().unwrap().to_owned(),
            out_path.to_str().unwrap().to_owned(),
            "96".to_owned(),
            "64".to_owned(),
        ];
        bad_args.extend(extra.iter().map(|s| (*s).to_owned()));
        assert_eq!(
            ferrisma::cli::main(&bad_args, None),
            ExitCode::from(2),
            "CLI must reject {extra:?} with exit code 2 before opening input"
        );
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Multi-format output parity: PNG (8/16-bit), WebP, JPEG XL, and AVIF all
/// apply linear-light sharpening identically and report `report.sharpen`
/// (ADR-0043, ADR-0051).
#[cfg(feature = "png-read")]
#[test]
fn multi_format_sharpen_outputs_produce_distinct_sharpened_files() {
    let (w, h) = (96_u32, 96_u32);
    let mut rgb = vec![0_u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let stripe = (x / 12) % 2 == 0;
            let idx = ((y * w + x) * 3) as usize;
            rgb[idx] = if stripe { 50 } else { 210 };
            rgb[idx + 1] = if stripe { 100 } else { 180 };
            rgb[idx + 2] = if stripe { 150 } else { 90 };
        }
    }
    let png = build_srgb_png(w, h, 2, &rgb);
    let sharpen = SharpenOptions::new(1.0, 0.9);

    #[allow(unused_mut)]
    let mut formats: Vec<OutputSettings> = Vec::new();
    #[cfg(feature = "png-write")]
    formats.push(OutputSettings::default_for(OutputFormat::Png));
    #[cfg(feature = "webp-write")]
    formats.push(OutputSettings::default_for(OutputFormat::WebP));
    #[cfg(feature = "jpeg-xl-write")]
    formats.push(OutputSettings::default_for(OutputFormat::JpegXl));
    #[cfg(feature = "avif-write")]
    formats.push(OutputSettings::default_for(OutputFormat::Avif));

    for output_settings in formats {
        let format = output_settings.format();
        let base_opts = TransformOptions::new(OutputGeometry::Exact {
            width: 48,
            height: 48,
        })
        .with_output(output_settings)
        .with_transform_threads(Threads::ONE);
        let unsharp = transcode(&png, ImageFormat::Png, &base_opts).unwrap();
        let sharp = transcode(
            &png,
            ImageFormat::Png,
            &base_opts.with_sharpen(Some(sharpen)),
        )
        .unwrap();
        assert_eq!(unsharp.report.sharpen, None, "{format:?}");
        assert_eq!(sharp.report.sharpen, Some(sharpen), "{format:?}");
        assert_ne!(
            unsharp.bytes, sharp.bytes,
            "{format:?} sharpened output must differ from unsharpened output"
        );
    }
}

/// AVIF-to-AVIF `NativeYuvPolicy` interaction (ADR-0042, ADR-0046, ADR-0051):
/// `GammaDomainStrict` refuses sharpening with `NativeYuvPrecondition`, while
/// `GammaDomainOrFallback` explicitly falls back to `ExecutionPath::LinearRgb`
/// and matches `NativeYuvPolicy::Disabled` byte-for-byte.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[test]
fn native_yuv_policy_strict_refuses_and_fallback_routes_to_linear_rgb_when_sharpening() {
    use ferrisma::pipeline::{ExecutionPath, NativeYuvPolicy, RefusalReason};

    let avif = include_bytes!("fixtures/avif-color/identity-rgb-10bit.avif");
    let sharpen = SharpenOptions::new(1.0, 0.75);

    let disabled_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(OutputSettings::default_for(OutputFormat::Avif))
    .with_transform_threads(Threads::ONE)
    .with_sharpen(Some(sharpen));
    let disabled_out = transcode(avif, ImageFormat::Avif, &disabled_opts).unwrap();
    assert_eq!(disabled_out.report.execution_path, ExecutionPath::LinearRgb);
    assert_eq!(disabled_out.report.sharpen, Some(sharpen));

    let strict_err = transcode(
        avif,
        ImageFormat::Avif,
        &disabled_opts
            .clone()
            .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict),
    )
    .unwrap_err();
    assert_eq!(strict_err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        strict_err.refusal_reason(),
        Some(RefusalReason::NativeYuvPrecondition)
    );

    let fallback_out = transcode(
        avif,
        ImageFormat::Avif,
        &disabled_opts.with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback),
    )
    .unwrap();
    assert_eq!(fallback_out.report.execution_path, ExecutionPath::LinearRgb);
    assert_eq!(fallback_out.report.avoided_rgb_materialization_bytes, 0);
    assert_eq!(fallback_out.report.sharpen, Some(sharpen));
    assert_eq!(fallback_out.bytes, disabled_out.bytes);
}

/// HDR inputs (`HdrPolicy::ToneMapToSdr` and `HdrPolicy::Preserve` for PQ and
/// HLG) and Display P3 extended-gamut inputs compose cleanly with linear-light
/// sharpening, verify pixel-level sharpening enhancement and linear-light
/// threshold suppression (ADR-0047, ADR-0051).
#[cfg(all(feature = "avif-read", feature = "png-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn hdr_preserve_tonemap_hlg_and_display_p3_sharpen_pixels_and_respect_thresholds() {
    use ferrisma::pipeline::{
        BitDepth, EncodeError, EncodeRequest, EncodedImage, EncoderBackend, HdrPolicy,
        HdrToneMapOptions, PngOptions, RowEncoder, transcode_with,
    };
    use std::sync::Mutex;
    use support::backends::Capture;

    struct Capture16(Mutex<Vec<u16>>);
    struct Capture16Rows<'a>(&'a Mutex<Vec<u16>>);
    impl EncoderBackend for Capture16 {
        fn format(&self) -> OutputFormat {
            OutputFormat::Png
        }
        fn name(&self) -> &'static str {
            "test-capture-16-hdr"
        }
        fn row_depths(&self) -> &'static [u8] {
            &[8, 16]
        }
        fn supports_hdr_output(&self) -> bool {
            true
        }
        fn begin(&self, _request: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
            self.0.lock().unwrap().clear();
            Ok(Box::new(Capture16Rows(&self.0)))
        }
    }
    impl RowEncoder for Capture16Rows<'_> {
        fn write_row(&mut self, _: u32, _: &[u8]) -> Result<(), EncodeError> {
            unreachable!("Capture16 test always requests 16-bit depth")
        }
        fn write_row_u16(&mut self, _: u32, rgba: &[u16]) -> Result<(), EncodeError> {
            self.0.lock().unwrap().extend_from_slice(rgba);
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
            Ok(EncodedImage::new(OutputFormat::Png, Vec::new(), 0, false))
        }
    }

    let pq_avif = include_bytes!("fixtures/avif-color/cicp-pq-identity.avif");
    let hlg_avif = include_bytes!("fixtures/avif-color/cicp-hlg.avif");
    let display_p3_avif = include_bytes!("fixtures/avif-color/identity-display-p3.avif");
    let sharpen = SharpenOptions::new(0.8, 1.2);
    let capture16 = Capture16(Mutex::new(Vec::new()));
    let capture8 = Capture::new();

    // 1. PQ HDR Preserve -> 16-bit PNG & pixel-level Capture16 check.
    let pq_base = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 12,
    })
    .with_output(OutputSettings::Png(
        PngOptions::default().with_depth(BitDepth::Exact(16)),
    ))
    .with_hdr_policy(HdrPolicy::Preserve)
    .with_transform_threads(Threads::ONE);

    let pq_unsharp_png = transcode(pq_avif, ImageFormat::Avif, &pq_base).unwrap();
    let pq_sharp_png = transcode(
        pq_avif,
        ImageFormat::Avif,
        &pq_base.clone().with_sharpen(Some(sharpen)),
    )
    .unwrap();
    assert_eq!(pq_sharp_png.report.sharpen, Some(sharpen));
    assert!(pq_sharp_png.report.hdr_output.is_some());
    assert_eq!(pq_sharp_png.report.output_depth, 16);
    assert_ne!(pq_unsharp_png.bytes, pq_sharp_png.bytes);

    let _ = transcode_with(pq_avif, ImageFormat::Avif, &pq_base, &capture16).unwrap();
    let pq_unsharp_px = std::mem::take(&mut *capture16.0.lock().unwrap());
    let _ = transcode_with(
        pq_avif,
        ImageFormat::Avif,
        &pq_base.clone().with_sharpen(Some(sharpen)),
        &capture16,
    )
    .unwrap();
    let pq_sharp_px = std::mem::take(&mut *capture16.0.lock().unwrap());
    let pq_max_delta = pq_unsharp_px
        .iter()
        .zip(&pq_sharp_px)
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        pq_max_delta > 0,
        "PQ Preserve sharpening must alter 16-bit HDR pixel codes"
    );

    // High PQ linear threshold (0.5 of 10,000 nits = 5,000 nits) suppresses sharpening.
    let _ = transcode_with(
        pq_avif,
        ImageFormat::Avif,
        &pq_base
            .clone()
            .with_sharpen(Some(sharpen.with_threshold(0.5))),
        &capture16,
    )
    .unwrap();
    let pq_suppressed_px = std::mem::take(&mut *capture16.0.lock().unwrap());
    assert_eq!(
        pq_suppressed_px, pq_unsharp_px,
        "PQ linear threshold 0.5 must suppress smaller normalized-nit differences"
    );

    // 2. HLG HDR Preserve -> 16-bit pixel-level check & scene-linear threshold suppression.
    let _ = transcode_with(hlg_avif, ImageFormat::Avif, &pq_base, &capture16).unwrap();
    let hlg_unsharp_px = std::mem::take(&mut *capture16.0.lock().unwrap());
    let hlg_sharp_out = transcode_with(
        hlg_avif,
        ImageFormat::Avif,
        &pq_base.clone().with_sharpen(Some(sharpen)),
        &capture16,
    )
    .unwrap();
    let hlg_sharp_px = std::mem::take(&mut *capture16.0.lock().unwrap());
    assert_eq!(hlg_sharp_out.report.sharpen, Some(sharpen));
    assert!(hlg_sharp_out.report.hdr_output.is_some());
    assert_ne!(
        hlg_sharp_px, hlg_unsharp_px,
        "HLG Preserve sharpening must alter 16-bit HDR pixel codes"
    );
    let _ = transcode_with(
        hlg_avif,
        ImageFormat::Avif,
        &pq_base
            .clone()
            .with_sharpen(Some(sharpen.with_threshold(1.0))),
        &capture16,
    )
    .unwrap();
    let hlg_suppressed_px = std::mem::take(&mut *capture16.0.lock().unwrap());
    assert_eq!(
        hlg_suppressed_px, hlg_unsharp_px,
        "HLG scene-linear threshold 1.0 must suppress sharpening"
    );

    // 3. PQ HDR ToneMapToSdr -> 8-bit SDR pixel check.
    let tonemap_base = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 12,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
    .with_transform_threads(Threads::ONE);
    let _ = transcode_with(pq_avif, ImageFormat::Avif, &tonemap_base, &capture8).unwrap();
    let tm_unsharp_px = capture8.take_rows();
    let tm_sharp_out = transcode_with(
        pq_avif,
        ImageFormat::Avif,
        &tonemap_base.with_sharpen(Some(sharpen)),
        &capture8,
    )
    .unwrap();
    let tm_sharp_px = capture8.take_rows();
    assert_eq!(tm_sharp_out.report.sharpen, Some(sharpen));
    assert!(tm_sharp_out.report.hdr_tone_mapping.is_some());
    assert_ne!(
        tm_sharp_px, tm_unsharp_px,
        "ToneMapToSdr sharpening must alter 8-bit SDR pixels"
    );

    // 4. Display P3 extended-gamut input -> linear sRGB sharpening + nonzero threshold.
    let display_p3_base = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 12,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_transform_threads(Threads::ONE);
    let _ = transcode_with(
        display_p3_avif,
        ImageFormat::Avif,
        &display_p3_base,
        &capture8,
    )
    .unwrap();
    let display_p3_unsharp_px = capture8.take_rows();
    let _ = transcode_with(
        display_p3_avif,
        ImageFormat::Avif,
        &display_p3_base.clone().with_sharpen(Some(sharpen)),
        &capture8,
    )
    .unwrap();
    let display_p3_sharp_px = capture8.take_rows();
    assert_ne!(
        display_p3_sharp_px, display_p3_unsharp_px,
        "Display P3 sharpening must alter output pixels"
    );
    let _ = transcode_with(
        display_p3_avif,
        ImageFormat::Avif,
        &display_p3_base
            .clone()
            .with_sharpen(Some(sharpen.with_threshold(0.08))),
        &capture8,
    )
    .unwrap();
    let display_p3_thresh_px = capture8.take_rows();
    let display_p3_diff_zero: u32 = display_p3_unsharp_px
        .iter()
        .zip(&display_p3_sharp_px)
        .map(|(&a, &b)| u32::from(a.abs_diff(b)))
        .sum();
    let display_p3_diff_thresh: u32 = display_p3_unsharp_px
        .iter()
        .zip(&display_p3_thresh_px)
        .map(|(&a, &b)| u32::from(a.abs_diff(b)))
        .sum();
    assert!(
        display_p3_diff_thresh < display_p3_diff_zero,
        "nonzero threshold (0.08) on Display P3 must attenuate sharpening: zero={display_p3_diff_zero}, thresh={display_p3_diff_thresh}"
    );
}

/// Release-mode throughput benchmark for ADR-0051 evidence (run with
/// `cargo test --release --all-features --test sharpen -- --ignored --nocapture`).
#[cfg(feature = "png-read")]
#[test]
#[ignore = "manual release-mode benchmark for ADR-0051 measurements"]
fn bench_post_downscale_sharpening_throughput() {
    use ferrisma::pipeline::{ResizeFilter, transcode_with};
    use std::time::Instant;
    use support::backends::Discard;

    // Synthesize a 2400x1600 textured photo-like sRGB PNG (3.84 MP) and downscale
    // to 1200x800 (0.96 MP) with Lanczos3, isolating transform+decode cost via `Discard`.
    let (w, h) = (2400_u32, 1600_u32);
    let mut rgb = vec![0_u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 3) as usize;
            let gx = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(2_246_822_519)) >> 24;
            let wave = (((x / 7) ^ (y / 5)) & 0x3F) * 3;
            rgb[idx] = u8::try_from((wave + (gx & 0x3F)) & 0xFF).unwrap();
            rgb[idx + 1] = u8::try_from(((x / 10) + (y / 8) + (gx & 0x1F)) & 0xFF).unwrap();
            rgb[idx + 2] = u8::try_from(((y * 255 / h) ^ (gx & 0x1F)) & 0xFF).unwrap();
        }
    }
    let png = build_srgb_png(w, h, 2, &rgb);
    let discard = Discard;

    let cases: &[(&str, Option<SharpenOptions>, Threads)] = &[
        ("unsharpened (1T)", None, Threads::ONE),
        (
            "sharpen sigma=1.0 amount=0.5 (1T)",
            Some(SharpenOptions::new(1.0, 0.5)),
            Threads::ONE,
        ),
        (
            "sharpen sigma=1.5 amount=0.75 thresh=0.02 (1T)",
            Some(SharpenOptions::new(1.5, 0.75).with_threshold(0.02)),
            Threads::ONE,
        ),
        ("unsharpened (autoT)", None, Threads::Automatic),
        (
            "sharpen sigma=1.0 amount=0.5 (autoT)",
            Some(SharpenOptions::new(1.0, 0.5)),
            Threads::Automatic,
        ),
        (
            "sharpen sigma=1.5 amount=0.75 thresh=0.02 (autoT)",
            Some(SharpenOptions::new(1.5, 0.75).with_threshold(0.02)),
            Threads::Automatic,
        ),
    ];

    println!("Benchmark: 2400x1600 -> 1200x800 Lanczos3 (Discard sink, 7 runs, median)");
    for &(label, sharpen, threads) in cases {
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: 1200,
            height: 800,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_filter(ResizeFilter::Lanczos3)
        .with_transform_threads(threads)
        .with_sharpen(sharpen);

        // Warm-up
        let warm = transcode_with(&png, ImageFormat::Png, &opts, &discard).unwrap();
        let mut transform_ms = Vec::new();
        let mut total_ms = Vec::new();
        for _ in 0..7 {
            let t0 = Instant::now();
            let out = transcode_with(&png, ImageFormat::Png, &opts, &discard).unwrap();
            total_ms.push(t0.elapsed().as_secs_f64() * 1e3);
            transform_ms.push(out.report.timings.transform.as_secs_f64() * 1e3);
        }
        transform_ms.sort_by(f64::total_cmp);
        total_ms.sort_by(f64::total_cmp);
        println!(
            "  {label:<50} transform={:.2} ms  total={:.2} ms  peak_managed={} B  threads={}  kernel={:?}",
            transform_ms[3],
            total_ms[3],
            warm.report.peak_managed_bytes,
            warm.report.transform_threads,
            warm.report.kernel_level,
        );
    }
}
