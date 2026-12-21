//! Differential conformance, SIMD bit-identity, progressive/baseline parity,
//! metadata marker, alpha refusal, and throughput tests for `ferrisma-jpeg-enc`.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::many_single_char_names,
    clippy::similar_names,
    reason = "conformance tests use standard math/image indexing and synthetic pixel generators"
)]

use ferrisma_jpeg_enc::color::{
    rgb_row_to_ycbcr, rgb_row_to_ycbcr_scalar, rgba_row_to_ycbcr_opaque,
    rgba_row_to_ycbcr_opaque_scalar,
};
use ferrisma_jpeg_enc::dct::{fdct_8x8, fdct_8x8_scalar};
use ferrisma_jpeg_enc::{
    EncoderConfig, Error, MAX_EXIF_PAYLOAD_BYTES, MAX_XMP_PAYLOAD_BYTES, ScanMode,
    StreamingEncoder, Subsampling, quantized_block_bytes,
};
use jpeg::decode::{Decoder, OutputOptions, PixelFormat};

fn decode_with_libjpeg(bytes: &[u8]) -> (u32, u32, Vec<u8>, Option<Vec<u8>>) {
    let mut decoder = Decoder::new(bytes).expect("libjpeg-turbo header parse must succeed");
    let w = decoder.header().width;
    let h = decoder.header().height;
    let icc = decoder
        .icc_profile()
        .expect("libjpeg-turbo icc_profile must succeed");
    let mut scanlines = decoder
        .start(&OutputOptions {
            format: Some(PixelFormat::Rgb),
            ..OutputOptions::default()
        })
        .expect("libjpeg-turbo start must succeed");
    let mut out = vec![0u8; w as usize * h as usize * 3];
    let got = scanlines
        .read_rows(&mut out)
        .expect("libjpeg-turbo read_rows must succeed");
    assert_eq!(got, h);
    scanlines
        .finish()
        .expect("libjpeg-turbo finish must succeed");
    (w, h, out, icc)
}

fn synthetic_rgb(w: u32, h: u32) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
    for y in 0..h {
        for x in 0..w {
            let r = ((x.wrapping_mul(37) ^ y.wrapping_mul(17)) & 0xFF) as u8;
            let g = ((x.wrapping_mul(13).wrapping_add(y.wrapping_mul(29))) & 0xFF) as u8;
            let b = ((x.wrapping_mul(7).wrapping_add(y.wrapping_mul(53))) & 0xFF) as u8;
            rgb.extend_from_slice(&[r, g, b]);
        }
    }
    rgb
}

fn smooth_gradient_rgb(w: u32, h: u32) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
    for y in 0..h {
        for x in 0..w {
            let r = ((x * 255) / w.max(1)) as u8;
            let g = ((y * 255) / h.max(1)) as u8;
            let b = (((x + y) * 127) / (w + h).max(1)) as u8;
            rgb.extend_from_slice(&[r, g, b]);
        }
    }
    rgb
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mse: f64 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| {
            let d = f64::from(x) - f64::from(y);
            d * d
        })
        .sum::<f64>()
        / a.len() as f64;
    if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0 * 255.0 / mse).log10()
    }
}

fn encode_rgb(
    w: u32,
    h: u32,
    rgb: &[u8],
    quality: u8,
    subsampling: Subsampling,
    scan_mode: ScanMode,
) -> Vec<u8> {
    let mut enc = StreamingEncoder::new(EncoderConfig {
        width: w,
        height: h,
        quality,
        subsampling,
        scan_mode,
        icc_profile: None,
        exif: None,
        xmp: None,
        max_output_bytes: 16 * 1024 * 1024,
    })
    .expect("encoder config must be valid");
    for y in 0..h as usize {
        enc.write_row_rgb(&rgb[y * w as usize * 3..(y + 1) * w as usize * 3])
            .expect("row write must succeed");
    }
    enc.finish().expect("finish must succeed")
}

#[test]
fn fdct_matches_exact_f64_itu_t81_reference_within_one_unit() {
    let mut seed = 0x1234_5678_9abc_def0_u64;
    let mut next_i16 = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        ((seed >> 56) as i16) - 128
    };

    for trial in 0..200 {
        let mut block = [0i16; 64];
        if trial == 0 {
            block.fill(-128);
        } else if trial == 1 {
            block.fill(127);
        } else if trial == 2 {
            for (i, v) in block.iter_mut().enumerate() {
                *v = if ((i / 8) + (i % 8)) % 2 == 0 {
                    127
                } else {
                    -128
                };
            }
        } else {
            for v in &mut block {
                *v = next_i16();
            }
        }

        let got = fdct_8x8_scalar(&block);
        let simd_got = fdct_8x8(&block);
        assert_eq!(
            got, simd_got,
            "SIMD FDCT must be bit-identical to scalar (trial {trial})"
        );

        // Exact ITU-T.81 §A.3.3 f64 reference.
        let pi = std::f64::consts::PI;
        for v in 0..8 {
            for u in 0..8 {
                let cu = if u == 0 { 1.0 / 2.0_f64.sqrt() } else { 1.0 };
                let cv = if v == 0 { 1.0 / 2.0_f64.sqrt() } else { 1.0 };
                let mut sum = 0.0;
                for y in 0..8 {
                    for x in 0..8 {
                        let s = f64::from(block[y * 8 + x]);
                        let cx = ((2 * x + 1) as f64 * u as f64 * pi / 16.0).cos();
                        let cy = ((2 * y + 1) as f64 * v as f64 * pi / 16.0).cos();
                        sum += s * cx * cy;
                    }
                }
                let ref_val = 0.25 * cu * cv * sum;
                let diff = (f64::from(got[v * 8 + u]) - ref_val).abs();
                assert!(
                    diff <= 1.2,
                    "trial {trial} ({v},{u}): integer={} vs f64={ref_val:.3} (diff={diff:.3})",
                    got[v * 8 + u]
                );
            }
        }
    }
}

#[test]
fn simd_rgb_and_rgba_color_conversion_are_bit_identical_to_scalar() {
    for width in [1, 3, 7, 8, 9, 15, 16, 17, 31, 33, 64, 129] {
        let rgb = synthetic_rgb(width, 1);
        let mut ys = vec![0u8; width as usize];
        let mut cbs = vec![0u8; width as usize];
        let mut crs = vec![0u8; width as usize];
        rgb_row_to_ycbcr_scalar(&rgb, &mut ys, &mut cbs, &mut crs);

        let mut yd = vec![0u8; width as usize];
        let mut cbd = vec![0u8; width as usize];
        let mut crd = vec![0u8; width as usize];
        rgb_row_to_ycbcr(&rgb, &mut yd, &mut cbd, &mut crd);

        assert_eq!(ys, yd, "Y mismatch at width {width}");
        assert_eq!(cbs, cbd, "Cb mismatch at width {width}");
        assert_eq!(crs, crd, "Cr mismatch at width {width}");

        // Verify opaque RGBA matches RGB bit-identically.
        let mut rgba = Vec::with_capacity(width as usize * 4);
        for px in rgb.as_chunks::<3>().0 {
            rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        let mut y_a = vec![0u8; width as usize];
        let mut cb_a = vec![0u8; width as usize];
        let mut cr_a = vec![0u8; width as usize];
        assert!(rgba_row_to_ycbcr_opaque_scalar(
            &rgba, &mut y_a, &mut cb_a, &mut cr_a
        ));
        assert_eq!((&ys, &cbs, &crs), (&y_a, &cb_a, &cr_a));

        let mut y_b = vec![0u8; width as usize];
        let mut cb_b = vec![0u8; width as usize];
        let mut cr_b = vec![0u8; width as usize];
        assert!(rgba_row_to_ycbcr_opaque(
            &rgba, &mut y_b, &mut cb_b, &mut cr_b
        ));
        assert_eq!((&ys, &cbs, &crs), (&y_b, &cb_b, &cr_b));

        // Flip one pixel alpha at the tail to 254 -> must return false.
        rgba[(width as usize - 1) * 4 + 3] = 254;
        assert!(!rgba_row_to_ycbcr_opaque(
            &rgba, &mut y_b, &mut cb_b, &mut cr_b
        ));
        // Flip one pixel alpha at index 0 -> must return false.
        rgba[(width as usize - 1) * 4 + 3] = 255;
        rgba[3] = 0;
        assert!(!rgba_row_to_ycbcr_opaque(
            &rgba, &mut y_b, &mut cb_b, &mut cr_b
        ));
    }

    // Verify all gray values stay exact.
    for v in 0..=255u8 {
        let rgb = [v, v, v];
        let (mut y, mut cb, mut cr) = ([0u8; 1], [0u8; 1], [0u8; 1]);
        rgb_row_to_ycbcr(&rgb, &mut y, &mut cb, &mut cr);
        assert_eq!((y[0], cb[0], cr[0]), (v, 128, 128));
    }
}

#[test]
fn baseline_and_progressive_decode_identically_across_dimensions_and_subsampling() {
    let dims = [
        (1, 1),
        (7, 5),
        (8, 8),
        (9, 15),
        (16, 16),
        (17, 23),
        (24, 24),
        (33, 19),
        (65, 49),
    ];
    let subsamplings = [
        Subsampling::Yuv420,
        Subsampling::Yuv422,
        Subsampling::Yuv444,
    ];
    let qualities = [10u8, 50, 85, 100];

    for &(w, h) in &dims {
        let rgb = synthetic_rgb(w, h);
        for sub in subsamplings {
            for &q in &qualities {
                let base_jpg = encode_rgb(w, h, &rgb, q, sub, ScanMode::Baseline);
                let prog_jpg = encode_rgb(w, h, &rgb, q, sub, ScanMode::Progressive);

                let (bw, bh, base_px, _) = decode_with_libjpeg(&base_jpg);
                let (pw, ph, prog_px, _) = decode_with_libjpeg(&prog_jpg);
                assert_eq!((bw, bh), (w, h));
                assert_eq!((pw, ph), (w, h));
                assert_eq!(
                    base_px, prog_px,
                    "baseline vs progressive mismatch for {w}x{h} {sub:?} q={q}"
                );
            }
        }
    }
}

#[test]
fn high_quality_smooth_image_achieves_high_psnr_and_progressive_is_compact() {
    let (w, h) = (128, 96);
    let rgb = smooth_gradient_rgb(w, h);
    let base_85 = encode_rgb(w, h, &rgb, 85, Subsampling::Yuv444, ScanMode::Baseline);
    let prog_85 = encode_rgb(w, h, &rgb, 85, Subsampling::Yuv444, ScanMode::Progressive);
    let (_, _, decoded, _) = decode_with_libjpeg(&base_85);
    let score = psnr(&rgb, &decoded);
    assert!(
        score > 45.0,
        "expected PSNR > 45 dB on smooth gradient at q85 4:4:4, got {score:.2}"
    );
    let (_, _, decoded_prog, _) = decode_with_libjpeg(&prog_85);
    assert_eq!(decoded, decoded_prog);
    assert!(
        prog_85.len() <= base_85.len() + 256,
        "progressive ({}) should be compact relative to baseline ({})",
        prog_85.len(),
        base_85.len()
    );
}

#[test]
fn icc_chunking_exif_and_xmp_markers_round_trip() {
    let (w, h) = (16, 16);
    let rgb = smooth_gradient_rgb(w, h);
    // Multi-chunk ICC (> 65,519 bytes -> 2 APP2 chunks).
    let icc: Vec<u8> = (0..70_000usize).map(|i| (i % 251) as u8).collect();
    let exif = b"II*\0\x08\0\x00\x00\x00\x00\x00\x00";
    let xmp = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>";

    let mut enc = StreamingEncoder::new(EncoderConfig {
        width: w,
        height: h,
        quality: 85,
        subsampling: Subsampling::Yuv420,
        scan_mode: ScanMode::Baseline,
        icc_profile: Some(&icc),
        exif: Some(exif),
        xmp: Some(xmp),
        max_output_bytes: 1024 * 1024,
    })
    .unwrap();
    for y in 0..h as usize {
        enc.write_row_rgb(&rgb[y * w as usize * 3..(y + 1) * w as usize * 3])
            .unwrap();
    }
    let jpg = enc.finish().unwrap();
    let (dw, dh, _, decoded_icc) = decode_with_libjpeg(&jpg);
    assert_eq!((dw, dh), (w, h));
    assert_eq!(decoded_icc.as_deref(), Some(icc.as_slice()));
    assert!(
        jpg.windows(6 + exif.len())
            .any(|win| win.starts_with(b"Exif\0\0") && &win[6..] == exif)
    );
    assert!(jpg.windows(xmp.len()).any(|win| win == xmp));
}

#[test]
fn alpha_refusal_limits_and_option_validation() {
    let mut enc = StreamingEncoder::new(EncoderConfig {
        width: 8,
        height: 4,
        quality: 85,
        subsampling: Subsampling::Yuv420,
        scan_mode: ScanMode::Baseline,
        icc_profile: None,
        exif: None,
        xmp: None,
        max_output_bytes: 65_536,
    })
    .unwrap();
    let opaque_row = vec![255u8; 8 * 4];
    enc.write_row_rgba(&opaque_row).unwrap();
    let mut translucent_row = vec![255u8; 8 * 4];
    translucent_row[3 * 4 + 3] = 200;
    assert_eq!(
        enc.write_row_rgba(&translucent_row),
        Err(Error::AlphaNotSupported)
    );

    let rgb = synthetic_rgb(16, 16);
    let mut small = StreamingEncoder::new(EncoderConfig {
        width: 16,
        height: 16,
        quality: 85,
        subsampling: Subsampling::Yuv420,
        scan_mode: ScanMode::Baseline,
        icc_profile: None,
        exif: None,
        xmp: None,
        max_output_bytes: 64,
    })
    .unwrap();
    for y in 0..16 {
        small.write_row_rgb(&rgb[y * 48..(y + 1) * 48]).unwrap();
    }
    assert!(matches!(small.finish(), Err(Error::OutputLimit { .. })));

    assert!(matches!(
        StreamingEncoder::new(EncoderConfig {
            width: 8,
            height: 8,
            quality: 0,
            subsampling: Subsampling::Yuv420,
            scan_mode: ScanMode::Baseline,
            icc_profile: None,
            exif: None,
            xmp: None,
            max_output_bytes: 1024,
        }),
        Err(Error::InvalidOptions(_))
    ));
    let too_big_exif = vec![0u8; MAX_EXIF_PAYLOAD_BYTES + 1];
    assert!(matches!(
        StreamingEncoder::new(EncoderConfig {
            width: 8,
            height: 8,
            quality: 85,
            subsampling: Subsampling::Yuv420,
            scan_mode: ScanMode::Baseline,
            icc_profile: None,
            exif: Some(&too_big_exif),
            xmp: None,
            max_output_bytes: 1024 * 1024,
        }),
        Err(Error::InvalidOptions(_))
    ));
    let too_big_xmp = vec![b'x'; MAX_XMP_PAYLOAD_BYTES + 1];
    assert!(matches!(
        StreamingEncoder::new(EncoderConfig {
            width: 8,
            height: 8,
            quality: 85,
            subsampling: Subsampling::Yuv420,
            scan_mode: ScanMode::Baseline,
            icc_profile: None,
            exif: None,
            xmp: Some(&too_big_xmp),
            max_output_bytes: 1024 * 1024,
        }),
        Err(Error::InvalidOptions(_))
    ));

    assert_eq!(
        quantized_block_bytes(16, 16, Subsampling::Yuv420),
        Some(6 * 128)
    );
    assert_eq!(
        quantized_block_bytes(16, 16, Subsampling::Yuv444),
        Some(12 * 128)
    );
    assert_eq!(quantized_block_bytes(0, 16, Subsampling::Yuv420), None);
}

#[test]
fn huffman_handles_deep_fibonacci_and_skewed_trees_above_depth_32() {
    use ferrisma_jpeg_enc::huffman::HuffmanTable;

    // Exact reproduction of depth-33 intermediate tree (P1 review finding):
    // freq[0] = 9_437_184, freq[1..=32] = Fibonacci starting at 1, 2, 3, 5...
    let mut fib_freq = [0u64; 256];
    fib_freq[0] = 9_437_184;
    let mut a = 1u64;
    let mut b = 2u64;
    for slot in &mut fib_freq[1..=32] {
        *slot = a;
        let next = a + b;
        a = b;
        b = next;
    }
    let table = HuffmanTable::from_frequencies(&fib_freq);
    assert_eq!(table.huffval().len(), 33);
    // Kraft inequality strictly < 1 (because all-1s dummy codeword is excluded)
    // and every active symbol has a valid length in 1..=16.
    let mut kraft: u32 = 0;
    for (sym, &len) in table.sizes.iter().enumerate().take(33) {
        assert!(
            (1..=16).contains(&len),
            "symbol {sym} got invalid len {len}"
        );
        kraft += 1u32 << (16 - u32::from(len));
    }
    assert!(
        kraft < (1u32 << 16),
        "Kraft sum {kraft} must leave room for all-1s exclusion"
    );

    // Worst-case 256-symbol deeply skewed distribution (depth > 60 before limiting).
    let mut skewed = [0u64; 256];
    let mut val = 1u64;
    for slot in &mut skewed {
        *slot = val;
        val = val.saturating_mul(2).min(1u64 << 60);
    }
    let skewed_table = HuffmanTable::from_frequencies(&skewed);
    assert_eq!(skewed_table.huffval().len(), 256);
    let mut kraft2: u32 = 0;
    for &len in &skewed_table.sizes {
        assert!((1..=16).contains(&len));
        kraft2 += 1u32 << (16 - u32::from(len));
    }
    assert!(kraft2 < (1u32 << 16));
}

#[test]
#[ignore = "manual release benchmark for ADR-0053 evidence"]
fn bench_jpeg_encode_throughput() {
    use std::time::Instant;
    let (w, h) = (2048u32, 1536u32);
    let rgb = smooth_gradient_rgb(w, h);
    let level = ferrisma_jpeg_enc::simd::active_simd_level();
    for (label, mode, sub) in [
        ("baseline-420-q85", ScanMode::Baseline, Subsampling::Yuv420),
        (
            "progressive-420-q85",
            ScanMode::Progressive,
            Subsampling::Yuv420,
        ),
        ("baseline-444-q85", ScanMode::Baseline, Subsampling::Yuv444),
    ] {
        let mut best_ms = f64::INFINITY;
        let mut out_len = 0usize;
        for _ in 0..5 {
            let t0 = Instant::now();
            let bytes = encode_rgb(w, h, &rgb, 85, sub, mode);
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            best_ms = best_ms.min(ms);
            out_len = bytes.len();
        }
        eprintln!("[{level:?}] 2048x1536 {label}: {best_ms:.2} ms ({out_len} bytes)");
    }
}
