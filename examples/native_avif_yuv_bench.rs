//! Benchmark and quality comparison for the opt-in chroma-aware native AVIF
//! YUV pipeline (ADR-0046, issue #57).
//!
//! Compares `NativeYuvPolicy::Disabled` (`ExecutionPath::LinearRgb`) against
//! `NativeYuvPolicy::GammaDomainStrict` (`NativeYuvCropPassthrough` and
//! `NativeYuvPlanarResize`) on realistic 8-bit and 10-bit 4:2:0 photographic
//! AVIF inputs:
//!
//! - Quality vs the linear-light RGB reference (PSNR dB, mean SSIM, MAE, max
//!   8-bit-equivalent channel delta)
//! - Stage timings (median over interleaved repetitions: open, decode,
//!   transform, encode, total)
//! - Peak engine-managed memory, encoder frame bytes, decoded full-frame
//!   buffers, and avoided RGB materialization bytes
//!
//! Run in release mode:
//! `cargo run --release --features cli --example native_avif_yuv_bench`

use std::path::PathBuf;

use ferrisma::pipeline::{
    AvifOptions, BitDepth, ChromaSubsampling, Crop, ImageFormat, InputProfilePolicy,
    NativeYuvPolicy, Output, OutputGeometry, OutputSettings, ResizeFilter, Threads,
    TransformOptions, transcode,
};
use ferrisma_avif_read::Decoder as AvifDecoder;

struct QualityMetrics {
    psnr_db: f64,
    ssim: f64,
    mae_u8: f64,
    max_diff_u8: f64,
}

fn decode_rgb16(avif: &[u8]) -> (u32, u32, Vec<u16>) {
    let (mut dec, info) = AvifDecoder::parse(avif, 100_000_000).unwrap();
    let mut rgb = vec![0_u16; info.width as usize * info.height as usize * 3];
    dec.decode_u16(&mut rgb, info.width, info.height, false)
        .unwrap();
    (info.width, info.height, rgb)
}

/// Compare two decoded 16-bit RGB images (normalized to `[0, 255]` scale for
/// readable PSNR/MAE/max-diff and `[0, 1]` for luminance SSIM in 8x8 blocks).
#[allow(clippy::cast_precision_loss, clippy::similar_names)]
fn compare_rgb16(width: u32, height: u32, reference: &[u16], candidate: &[u16]) -> QualityMetrics {
    assert_eq!(reference.len(), candidate.len());
    let scale = 255.0_f64 / 65_535.0_f64;
    let mut mse = 0.0_f64;
    let mut mae = 0.0_f64;
    let mut max_diff = 0.0_f64;
    for (&ref_s, &cand_s) in reference.iter().zip(candidate) {
        let diff = (f64::from(ref_s) - f64::from(cand_s)).abs() * scale;
        mse += diff * diff;
        mae += diff;
        if diff > max_diff {
            max_diff = diff;
        }
    }
    let sample_count = reference.len() as f64;
    mse /= sample_count;
    mae /= sample_count;
    let psnr_db = if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0_f64 * 255.0_f64 / mse).log10()
    };

    // Blockwise 8x8 luminance SSIM (BT.709 luma in [0, 1]).
    let img_w = width as usize;
    let img_h = height as usize;
    let luma = |buf: &[u16]| -> Vec<f64> {
        buf.as_chunks::<3>()
            .0
            .iter()
            .map(|rgb| {
                let red = f64::from(rgb[0]) / 65_535.0;
                let green = f64::from(rgb[1]) / 65_535.0;
                let blue = f64::from(rgb[2]) / 65_535.0;
                0.2126 * red + 0.7152 * green + 0.0722 * blue
            })
            .collect()
    };
    let ly_ref = luma(reference);
    let ly_cand = luma(candidate);
    let c1 = 0.01_f64 * 0.01_f64;
    let c2 = 0.03_f64 * 0.03_f64;
    let mut ssim_sum = 0.0_f64;
    let mut blocks = 0_u64;
    let blocks_x = (img_w / 8).max(1);
    let blocks_y = (img_h / 8).max(1);
    for by in 0..blocks_y {
        let y0 = by * 8;
        let y1 = (y0 + 8).min(img_h);
        for bx in 0..blocks_x {
            let x0 = bx * 8;
            let x1 = (x0 + 8).min(img_w);
            let mut count = 0.0_f64;
            let mut mean_x = 0.0_f64;
            let mut mean_y = 0.0_f64;
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * img_w + x;
                    mean_x += ly_ref[idx];
                    mean_y += ly_cand[idx];
                    count += 1.0;
                }
            }
            mean_x /= count;
            mean_y /= count;
            let mut var_x = 0.0_f64;
            let mut var_y = 0.0_f64;
            let mut cov_xy = 0.0_f64;
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * img_w + x;
                    let dx = ly_ref[idx] - mean_x;
                    let dy = ly_cand[idx] - mean_y;
                    var_x += dx * dx;
                    var_y += dy * dy;
                    cov_xy += dx * dy;
                }
            }
            var_x /= count;
            var_y /= count;
            cov_xy /= count;
            let num = (2.0 * mean_x * mean_y + c1) * (2.0 * cov_xy + c2);
            let den = (mean_x * mean_x + mean_y * mean_y + c1) * (var_x + var_y + c2);
            ssim_sum += num / den;
            blocks += 1;
        }
    }
    let ssim = ssim_sum / blocks as f64;
    QualityMetrics {
        psnr_db,
        ssim,
        mae_u8: mae,
        max_diff_u8: max_diff,
    }
}

fn median_ms(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

struct CaseStats {
    decode_ms: f64,
    transform_ms: f64,
    encode_ms: f64,
    total_ms: f64,
    peak_managed_bytes: usize,
    encoder_frame_bytes: usize,
    decoder_full_frames: u32,
    avoided_rgb_bytes: usize,
    output_bytes: usize,
    last_output: Output,
}

fn measure_interleaved(
    input: &[u8],
    linear_opts: &TransformOptions,
    native_opts: &TransformOptions,
    reps: usize,
) -> (CaseStats, CaseStats) {
    // One warm-up run per lane.
    let _ = transcode(input, ImageFormat::Avif, linear_opts).unwrap();
    let _ = transcode(input, ImageFormat::Avif, native_opts).unwrap();

    let mut lin_dec = Vec::with_capacity(reps);
    let mut lin_xform = Vec::with_capacity(reps);
    let mut lin_enc = Vec::with_capacity(reps);
    let mut lin_tot = Vec::with_capacity(reps);
    let mut nat_dec = Vec::with_capacity(reps);
    let mut nat_xform = Vec::with_capacity(reps);
    let mut nat_enc = Vec::with_capacity(reps);
    let mut nat_tot = Vec::with_capacity(reps);

    let mut last_lin = None;
    let mut last_nat = None;

    for i in 0..reps {
        if i % 2 == 0 {
            let l = transcode(input, ImageFormat::Avif, linear_opts).unwrap();
            let n = transcode(input, ImageFormat::Avif, native_opts).unwrap();
            lin_dec.push(l.report.timings.decode.as_secs_f64() * 1e3);
            lin_xform.push(l.report.timings.transform.as_secs_f64() * 1e3);
            lin_enc.push(l.report.timings.encode.as_secs_f64() * 1e3);
            lin_tot.push(l.report.timings.total.as_secs_f64() * 1e3);
            nat_dec.push(n.report.timings.decode.as_secs_f64() * 1e3);
            nat_xform.push(n.report.timings.transform.as_secs_f64() * 1e3);
            nat_enc.push(n.report.timings.encode.as_secs_f64() * 1e3);
            nat_tot.push(n.report.timings.total.as_secs_f64() * 1e3);
            last_lin = Some(l);
            last_nat = Some(n);
        } else {
            let n = transcode(input, ImageFormat::Avif, native_opts).unwrap();
            let l = transcode(input, ImageFormat::Avif, linear_opts).unwrap();
            nat_dec.push(n.report.timings.decode.as_secs_f64() * 1e3);
            nat_xform.push(n.report.timings.transform.as_secs_f64() * 1e3);
            nat_enc.push(n.report.timings.encode.as_secs_f64() * 1e3);
            nat_tot.push(n.report.timings.total.as_secs_f64() * 1e3);
            lin_dec.push(l.report.timings.decode.as_secs_f64() * 1e3);
            lin_xform.push(l.report.timings.transform.as_secs_f64() * 1e3);
            lin_enc.push(l.report.timings.encode.as_secs_f64() * 1e3);
            lin_tot.push(l.report.timings.total.as_secs_f64() * 1e3);
            last_lin = Some(l);
            last_nat = Some(n);
        }
    }

    let last_lin = last_lin.unwrap();
    let last_nat = last_nat.unwrap();
    let to_stats = |dec, xform, enc, tot, out: Output| CaseStats {
        decode_ms: median_ms(dec),
        transform_ms: median_ms(xform),
        encode_ms: median_ms(enc),
        total_ms: median_ms(tot),
        peak_managed_bytes: out.report.peak_managed_bytes,
        encoder_frame_bytes: out.report.encoder_output_frame_bytes,
        decoder_full_frames: out.report.decoder_full_frame_buffers,
        avoided_rgb_bytes: out.report.avoided_rgb_materialization_bytes,
        output_bytes: out.bytes.len(),
        last_output: out,
    };

    (
        to_stats(lin_dec, lin_xform, lin_enc, lin_tot, last_lin),
        to_stats(nat_dec, nat_xform, nat_enc, nat_tot, last_nat),
    )
}

fn repo_file(rel: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read(&path).unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()))
}

#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
fn main() {
    let reps = 5_usize;

    // 1. Build realistic 10-bit 4:2:0 photographic AVIFs from the checked-in
    //    12 MP camera JPEG (`dog_exif_extended_xmp_icc.jpg`, 3024x4032 upright)
    //    at 1920x2560 (4.9 MP) and 1200x1600 (1.9 MP), high quality (q90).
    let dog_jpeg =
        repo_file("codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg");
    let make_10bit_photo = |w: u32, h: u32| -> Vec<u8> {
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: w,
            height: h,
        })
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_output(OutputSettings::Avif(
            AvifOptions::default()
                .with_depth(BitDepth::Exact(10))
                .with_chroma(ChromaSubsampling::Yuv420)
                .with_quality(90)
                .with_speed(8),
        ))
        .with_transform_threads(Threads::ONE)
        .with_encoder_threads(Threads::ONE);
        transcode(&dog_jpeg, ImageFormat::Jpeg, &opts)
            .unwrap()
            .bytes
    };

    let dog_10b_420_large = make_10bit_photo(1920, 2560);
    let dog_10b_420_med = make_10bit_photo(1200, 1600);
    let kodim03_8b_420 =
        repo_file("codecs/libavif-rs/upstream/libavif/tests/data/io/kodim03_yuv420_8bpc.avif");

    println!("Inputs prepared:");
    println!("  dog_10b_420_1920x2560: {} bytes", dog_10b_420_large.len());
    println!("  dog_10b_420_1200x1600: {} bytes", dog_10b_420_med.len());
    println!("  kodim03_8b_420_768x512: {} bytes\n", kodim03_8b_420.len());

    #[allow(clippy::type_complexity)]
    let cases: Vec<(
        &str,
        &[u8],
        Option<Crop>,
        u32,
        u32,
        ResizeFilter,
        u8,
        InputProfilePolicy,
    )> = vec![
        (
            "dog-10b-crop-1280x1600-q100",
            &dog_10b_420_large,
            Some(Crop::new(320, 480, 1280, 1600)),
            1280,
            1600,
            ResizeFilter::Lanczos3,
            100,
            InputProfilePolicy::Strict,
        ),
        (
            "dog-10b-crop-1280x1600-q80",
            &dog_10b_420_large,
            Some(Crop::new(320, 480, 1280, 1600)),
            1280,
            1600,
            ResizeFilter::Lanczos3,
            80,
            InputProfilePolicy::Strict,
        ),
        (
            "dog-10b-resize-960x1280-lanczos3-q100",
            &dog_10b_420_large,
            None,
            960,
            1280,
            ResizeFilter::Lanczos3,
            100,
            InputProfilePolicy::Strict,
        ),
        (
            "dog-10b-resize-960x1280-lanczos3-q80",
            &dog_10b_420_large,
            None,
            960,
            1280,
            ResizeFilter::Lanczos3,
            80,
            InputProfilePolicy::Strict,
        ),
        (
            "dog-10b-resize-480x640-area-q100",
            &dog_10b_420_med,
            None,
            480,
            640,
            ResizeFilter::Area,
            100,
            InputProfilePolicy::Strict,
        ),
        (
            "kodim03-8b-crop-512x384-q100",
            &kodim03_8b_420,
            Some(Crop::new(128, 64, 512, 384)),
            512,
            384,
            ResizeFilter::Lanczos3,
            100,
            InputProfilePolicy::AssumeSrgbIfMissing,
        ),
        (
            "kodim03-8b-resize-384x256-lanczos3-q100",
            &kodim03_8b_420,
            None,
            384,
            256,
            ResizeFilter::Lanczos3,
            100,
            InputProfilePolicy::AssumeSrgbIfMissing,
        ),
    ];

    println!(
        "| Case | Lane | Decode ms | Transform ms | Encode ms | Total ms | Peak managed | Enc frame | Avoided RGB | Out bytes | PSNR dB | SSIM | MAE (u8) | Max diff (u8) |"
    );
    println!(
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    );

    for (name, input, crop, out_w, out_h, filter, quality, profile_policy) in cases {
        let base = TransformOptions::new(OutputGeometry::Exact {
            width: out_w,
            height: out_h,
        })
        .with_crop(crop)
        .with_filter(filter)
        .with_profile_policy(profile_policy)
        .with_output(OutputSettings::Avif(
            AvifOptions::default()
                .with_chroma(ChromaSubsampling::Yuv420)
                .with_quality(quality)
                .with_speed(8),
        ))
        .with_transform_threads(Threads::ONE)
        .with_encoder_threads(Threads::ONE);

        let linear_opts = base
            .clone()
            .with_native_yuv_policy(NativeYuvPolicy::Disabled);
        let native_opts = base.with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict);

        let (lin, nat) = measure_interleaved(input, &linear_opts, &native_opts, reps);
        let (lw, lh, lin_rgb) = decode_rgb16(&lin.last_output.bytes);
        let (nw, nh, nat_rgb) = decode_rgb16(&nat.last_output.bytes);
        assert_eq!((lw, lh), (nw, nh));
        let q = compare_rgb16(lw, lh, &lin_rgb, &nat_rgb);

        let fmt_mib = |b: usize| format!("{:.2} MiB", b as f64 / (1024.0 * 1024.0));
        let psnr_str = if q.psnr_db.is_infinite() {
            "inf".to_owned()
        } else {
            format!("{:.2}", q.psnr_db)
        };

        println!(
            "| {name} | linear-rgb | {:.2} | {:.2} | {:.2} | {:.2} | {} (dec_frames={}) | {} | {} | {} | ref | 1.0000 | 0.000 | 0.00 |",
            lin.decode_ms,
            lin.transform_ms,
            lin.encode_ms,
            lin.total_ms,
            fmt_mib(lin.peak_managed_bytes),
            lin.decoder_full_frames,
            fmt_mib(lin.encoder_frame_bytes),
            fmt_mib(lin.avoided_rgb_bytes),
            lin.output_bytes,
        );
        println!(
            "| {name} | {:?} | {:.2} | {:.2} | {:.2} | {:.2} | {} (dec_frames={}) | {} | {} | {} | {} | {:.4} | {:.3} | {:.2} |",
            nat.last_output.report.execution_path,
            nat.decode_ms,
            nat.transform_ms,
            nat.encode_ms,
            nat.total_ms,
            fmt_mib(nat.peak_managed_bytes),
            nat.decoder_full_frames,
            fmt_mib(nat.encoder_frame_bytes),
            fmt_mib(nat.avoided_rgb_bytes),
            nat.output_bytes,
            psnr_str,
            q.ssim,
            q.mae_u8,
            q.max_diff_u8,
        );
    }
}
