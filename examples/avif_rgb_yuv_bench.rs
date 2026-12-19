//! Issue #626 measurement harness: profile `libavif`'s built-in RGB<->YUV
//! conversions (`avifImageRGBToYUV` and `avifImageYUVToRGB`) across 8/10/12-bit
//! 4:2:0, 4:2:2, and 4:4:4 on 12 MP and 48 MP workloads, and measure their
//! share of end-to-end AVIF decode, resize, and encode wall time relative to
//! `dav1d` decode, `ferrisma-kernels` resampling, and `libaom` encode.
//!
//! Run in release mode:
//! `cargo run --locked --release --features cli --example avif_rgb_yuv_bench`

#![forbid(unsafe_code)]

use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Instant;

use ferrisma::pipeline::{
    AvifOptions, BitDepth, ChromaSubsampling, ImageFormat, InputProfilePolicy, OutputGeometry,
    OutputSettings, ResizeFilter, Threads, TransformOptions, WebpLossy, WebpOptions, transcode,
};
use ferrisma_avif_read::{Codec, Decoder, Samples};
use ferrisma_avif_write::{Chroma, Config, Frame};

const WARMUP: usize = 1;
const REPS: usize = 5;

#[derive(Clone, Copy)]
struct E2eCase {
    name: &'static str,
    in_w: u32,
    in_h: u32,
    out_w: u32,
    out_h: u32,
    depth: u8,
    chroma: Chroma,
    speed: u8,
    threads: usize,
}

fn median_ms(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

fn time_median_ms(warmup: usize, reps: usize, mut f: impl FnMut()) -> f64 {
    for _ in 0..warmup {
        f();
    }
    let mut times = Vec::with_capacity(reps);
    for _ in 0..reps {
        let start = Instant::now();
        f();
        times.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    median_ms(times)
}

/// Deterministic photographic-like RGB gradient + high-frequency texture so
/// chroma subsampling and AV1 coding see non-trivial sample variation.
#[allow(clippy::cast_possible_truncation)]
fn synth_rgba_u8(width: u32, height: u32) -> Vec<u8> {
    let img_w = width as usize;
    let img_h = height as usize;
    let mut out = vec![0_u8; img_w * img_h * 4];
    for y in 0..img_h {
        let row = &mut out[y * img_w * 4..(y + 1) * img_w * 4];
        for x in 0..img_w {
            let red = ((x * 255 / img_w.max(1)) ^ ((y & 31) * 3)) as u8;
            let green = ((y * 255 / img_h.max(1)) ^ ((x & 31) * 5)) as u8;
            let blue = (((x + y) * 127 / (img_w + img_h).max(1)) + ((x ^ y) & 63)) as u8;
            let base = x * 4;
            row[base] = red;
            row[base + 1] = green;
            row[base + 2] = blue;
            row[base + 3] = 255;
        }
    }
    out
}

fn synth_rgba_u16(rgba8: &[u8], depth: u8) -> Vec<u16> {
    let shift = depth - 8;
    rgba8
        .iter()
        .map(|&v| (u16::from(v) << shift) | (u16::from(v) >> (8 - shift)))
        .collect()
}

fn chroma_label(chroma: Chroma) -> &'static str {
    match chroma {
        Chroma::Yuv420 => "4:2:0",
        Chroma::Yuv422 => "4:2:2",
        Chroma::Yuv444 => "4:4:4",
    }
}

/// Encode a minimal valid AVIF at the exact `(width, height, depth, chroma)`
/// so `Decoder::decode_yuv` + `Decoder::decode_u8/u16` exercise the real
/// `avifImageYUVToRGB` path on real decoded planes.
fn encode_seed_avif(
    width: u32,
    height: u32,
    depth: u8,
    chroma: Chroma,
    has_alpha: bool,
    rgba8: &[u8],
    rgba16: Option<&[u16]>,
) -> Vec<u8> {
    let cfg = Config {
        width,
        height,
        has_alpha,
        quality: 60,
        alpha_quality: 60,
        speed: 10,
        threads: 8,
        chroma,
        depth,
        sample_depth: depth,
    };
    let mut frame = Frame::new(cfg).expect("seed frame");
    let row_elems = width as usize * 4;
    if depth == 8 {
        for y in 0..height {
            let start = y as usize * row_elems;
            frame
                .write_row(y, &rgba8[start..start + row_elems])
                .expect("write_row");
        }
    } else {
        let buf = rgba16.expect("u16 buffer");
        for y in 0..height {
            let start = y as usize * row_elems;
            frame
                .write_row_u16(y, &buf[start..start + row_elems])
                .expect("write_row_u16");
        }
    }
    frame.finish().expect("seed finish")
}

fn measure_rgb_to_yuv_ms(cfg: Config, rgba8: &[u8], rgba16: Option<&[u16]>) -> f64 {
    let row_elems = cfg.width as usize * 4;
    time_median_ms(WARMUP, REPS, || {
        let mut frame = Frame::new(cfg).expect("frame");
        if cfg.depth == 8 {
            for y in 0..cfg.height {
                let start = y as usize * row_elems;
                frame
                    .write_row(y, &rgba8[start..start + row_elems])
                    .expect("write_row");
            }
        } else {
            let buf = rgba16.expect("u16 buffer");
            for y in 0..cfg.height {
                let start = y as usize * row_elems;
                frame
                    .write_row_u16(y, &buf[start..start + row_elems])
                    .expect("write_row_u16");
            }
        }
        std::hint::black_box(frame);
    })
}

fn measure_yuv_to_rgb_ms(
    avif: &[u8],
    width: u32,
    height: u32,
    depth: u8,
    has_alpha: bool,
    threads: u32,
) -> f64 {
    let (mut dec, info) = Decoder::parse_with(avif, 100_000_000, Codec::Dav1d).expect("parse");
    assert_eq!((info.width, info.height), (width, height));
    dec.set_threads(threads);
    // Decode AV1 once so subsequent `decode_u8`/`decode_u16` calls measure
    // pure `avifImageYUVToRGB` (libavif caches decoded frame 0).
    let _ = dec.decode_yuv().expect("decode_yuv");
    let channels = if has_alpha { 4 } else { 3 };
    let samples = Samples::rgb(has_alpha);
    if depth == 8 {
        let mut dst = vec![0_u8; width as usize * height as usize * channels];
        time_median_ms(WARMUP, REPS, || {
            dec.decode_u8_samples(&mut dst, width, height, samples)
                .expect("decode_u8");
            std::hint::black_box(dst[0]);
        })
    } else {
        let mut dst = vec![0_u16; width as usize * height as usize * channels];
        time_median_ms(WARMUP, REPS, || {
            dec.decode_u16_samples(&mut dst, width, height, samples)
                .expect("decode_u16");
            std::hint::black_box(dst[0]);
        })
    }
}

fn load_photo_rgba8(target_w: u32, target_h: u32) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg");
    let jpeg = std::fs::read(&path).expect("read committed 12 MP dog JPEG");
    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: target_w,
        height: target_h,
    })
    .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
    .with_filter(ResizeFilter::Lanczos3)
    .with_output(OutputSettings::Avif(
        AvifOptions::default()
            .with_depth(BitDepth::Exact(8))
            .with_chroma(ChromaSubsampling::Yuv444)
            .with_quality(95)
            .with_speed(9),
    ))
    .with_encoder_threads(Threads::Count(NonZeroUsize::new(8).unwrap()));
    let avif = transcode(&jpeg, ImageFormat::Jpeg, &opts)
        .expect("transcode dog JPEG to upright sRGB")
        .bytes;
    let (mut dec, info) = Decoder::parse_with(&avif, 100_000_000, Codec::Dav1d).unwrap();
    assert_eq!((info.width, info.height), (target_w, target_h));
    dec.set_threads(8);
    let mut rgba = vec![0_u8; target_w as usize * target_h as usize * 4];
    dec.decode_u8_samples(&mut rgba, target_w, target_h, Samples::rgb(true))
        .unwrap();
    rgba
}

fn tile_2x2_rgba8(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    let sw = w as usize;
    let sh = h as usize;
    let dw = sw * 2;
    let dh = sh * 2;
    let mut out = vec![0_u8; dw * dh * 4];
    for y in 0..dh {
        let sy = if y < sh { y } else { sh - 1 - (y - sh) };
        let src_row = &src[sy * sw * 4..(sy + 1) * sw * 4];
        let dst_row = &mut out[y * dw * 4..(y + 1) * dw * 4];
        dst_row[..sw * 4].copy_from_slice(src_row);
        for x in 0..sw {
            let sx = sw - 1 - x;
            let dst_off = (sw + x) * 4;
            let src_off = sx * 4;
            dst_row[dst_off..dst_off + 4].copy_from_slice(&src_row[src_off..src_off + 4]);
        }
    }
    out
}

#[allow(clippy::too_many_lines, clippy::cast_possible_truncation)]
fn main() {
    println!("=== Issue #626: libavif RGB<->YUV conversion benchmark ===");
    println!(
        "arch={} os={} cpus={} warmup={} reps={}",
        std::env::consts::ARCH,
        std::env::consts::OS,
        std::thread::available_parallelism().map_or(1, NonZeroUsize::get),
        WARMUP,
        REPS
    );
    println!();

    // Part 1: Isolated micro-profile across 8/10/12-bit x 4:2:0 / 4:2:2 / 4:4:4 at 12 MP and 48 MP.
    println!("## Part 1: Isolated avifImageYUVToRGB and avifImageRGBToYUV (median ms)");
    println!(
        "| Size | Depth | Chroma | Alpha | Threads | YUV->RGB ms | YUV->RGB MP/s | RGB->YUV ms | RGB->YUV MP/s |"
    );
    println!("| --- | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: |");

    for (label, width, height) in [
        ("12 MP (4000x3000)", 4000_u32, 3000_u32),
        ("48 MP (8000x6000)", 8000_u32, 6000_u32),
    ] {
        let mp = f64::from(width) * f64::from(height) / 1_000_000.0;
        let rgba8 = synth_rgba_u8(width, height);
        for depth in [8_u8, 10, 12] {
            let rgba16 = (depth > 8).then(|| synth_rgba_u16(&rgba8, depth));
            for chroma in [Chroma::Yuv420, Chroma::Yuv422, Chroma::Yuv444] {
                let alpha_cases: &[bool] =
                    if (depth == 8 || depth == 10) && chroma == Chroma::Yuv420 {
                        &[false, true]
                    } else {
                        &[false]
                    };
                for &has_alpha in alpha_cases {
                    let seed = encode_seed_avif(
                        width,
                        height,
                        depth,
                        chroma,
                        has_alpha,
                        &rgba8,
                        rgba16.as_deref(),
                    );
                    for threads in [1_usize, 4] {
                        let y2r = measure_yuv_to_rgb_ms(
                            &seed,
                            width,
                            height,
                            depth,
                            has_alpha,
                            threads as u32,
                        );
                        let r2y = measure_rgb_to_yuv_ms(
                            Config {
                                width,
                                height,
                                has_alpha,
                                quality: 60,
                                alpha_quality: 60,
                                speed: 10,
                                threads,
                                chroma,
                                depth,
                                sample_depth: depth,
                            },
                            &rgba8,
                            rgba16.as_deref(),
                        );
                        println!(
                            "| {label} | {depth} | {} | {} | {threads} | {y2r:.2} | {:.1} | {r2y:.2} | {:.1} |",
                            chroma_label(chroma),
                            if has_alpha { "yes" } else { "no" },
                            mp / (y2r / 1_000.0),
                            mp / (r2y / 1_000.0),
                        );
                    }
                }
            }
        }
    }

    println!();
    println!(
        "## Part 2: Modeled AVIF stage breakdown on 12 MP (3024x4032) & 48 MP (6048x8064) photograph (warmup=1; reps=3 for dav1d/transform/RGB->YUV/libaom, reps=5 for YUV->RGB)"
    );
    println!(
        "| Workload | Depth/Chroma | Speed | Threads | dav1d ms | YUV->RGB ms | Y2R %dec | Transform ms | RGB->YUV ms | libaom ms | Stage sum ms | Conv %sum |"
    );
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");

    let photo12 = load_photo_rgba8(3024, 4032);
    let photo48 = tile_2x2_rgba8(&photo12, 3024, 4032);
    let photo3 = load_photo_rgba8(1512, 2016);

    let cases = [
        E2eCase {
            name: "12MP->12MP",
            in_w: 3024,
            in_h: 4032,
            out_w: 3024,
            out_h: 4032,
            depth: 8,
            chroma: Chroma::Yuv420,
            speed: 6,
            threads: 1,
        },
        E2eCase {
            name: "12MP->12MP",
            in_w: 3024,
            in_h: 4032,
            out_w: 3024,
            out_h: 4032,
            depth: 8,
            chroma: Chroma::Yuv420,
            speed: 6,
            threads: 4,
        },
        E2eCase {
            name: "12MP->12MP",
            in_w: 3024,
            in_h: 4032,
            out_w: 3024,
            out_h: 4032,
            depth: 10,
            chroma: Chroma::Yuv420,
            speed: 6,
            threads: 1,
        },
        E2eCase {
            name: "12MP->12MP",
            in_w: 3024,
            in_h: 4032,
            out_w: 3024,
            out_h: 4032,
            depth: 10,
            chroma: Chroma::Yuv420,
            speed: 6,
            threads: 4,
        },
        E2eCase {
            name: "12MP->12MP",
            in_w: 3024,
            in_h: 4032,
            out_w: 3024,
            out_h: 4032,
            depth: 10,
            chroma: Chroma::Yuv444,
            speed: 6,
            threads: 1,
        },
        E2eCase {
            name: "12MP->12MP",
            in_w: 3024,
            in_h: 4032,
            out_w: 3024,
            out_h: 4032,
            depth: 10,
            chroma: Chroma::Yuv444,
            speed: 6,
            threads: 4,
        },
        E2eCase {
            name: "12MP->12MP",
            in_w: 3024,
            in_h: 4032,
            out_w: 3024,
            out_h: 4032,
            depth: 12,
            chroma: Chroma::Yuv444,
            speed: 6,
            threads: 4,
        },
        E2eCase {
            name: "12MP->12MP",
            in_w: 3024,
            in_h: 4032,
            out_w: 3024,
            out_h: 4032,
            depth: 8,
            chroma: Chroma::Yuv420,
            speed: 9,
            threads: 4,
        },
        E2eCase {
            name: "12MP->3MP",
            in_w: 3024,
            in_h: 4032,
            out_w: 1512,
            out_h: 2016,
            depth: 8,
            chroma: Chroma::Yuv420,
            speed: 6,
            threads: 4,
        },
        E2eCase {
            name: "12MP->3MP",
            in_w: 3024,
            in_h: 4032,
            out_w: 1512,
            out_h: 2016,
            depth: 10,
            chroma: Chroma::Yuv420,
            speed: 6,
            threads: 4,
        },
        E2eCase {
            name: "48MP->12MP",
            in_w: 6048,
            in_h: 8064,
            out_w: 3024,
            out_h: 4032,
            depth: 8,
            chroma: Chroma::Yuv420,
            speed: 6,
            threads: 4,
        },
        E2eCase {
            name: "48MP->12MP",
            in_w: 6048,
            in_h: 8064,
            out_w: 3024,
            out_h: 4032,
            depth: 10,
            chroma: Chroma::Yuv420,
            speed: 6,
            threads: 4,
        },
    ];

    for E2eCase {
        name,
        in_w,
        in_h,
        out_w,
        out_h,
        depth,
        chroma,
        speed,
        threads,
    } in cases
    {
        let src_rgba8 = if in_w == 3024 { &photo12 } else { &photo48 };
        let src_rgba16 = (depth > 8).then(|| synth_rgba_u16(src_rgba8, depth));
        // Encode realistic q=75 AVIF input once.
        let input_avif = {
            let cfg = Config {
                width: in_w,
                height: in_h,
                has_alpha: false,
                quality: 75,
                alpha_quality: 75,
                speed: 8,
                threads: 8,
                chroma,
                depth,
                sample_depth: depth,
            };
            let mut frame = Frame::new(cfg).expect("input frame");
            let row_elems = in_w as usize * 4;
            if depth == 8 {
                for y in 0..in_h {
                    let s = y as usize * row_elems;
                    frame.write_row(y, &src_rgba8[s..s + row_elems]).unwrap();
                }
            } else {
                let b = src_rgba16.as_ref().unwrap();
                for y in 0..in_h {
                    let s = y as usize * row_elems;
                    frame.write_row_u16(y, &b[s..s + row_elems]).unwrap();
                }
            }
            frame.finish().unwrap()
        };

        let reps_e2e = 3;
        // 1. dav1d decode only
        let dav1d_ms = time_median_ms(1, reps_e2e, || {
            let (mut dec, _) = Decoder::parse_with(&input_avif, 100_000_000, Codec::Dav1d).unwrap();
            dec.set_threads(threads as u32);
            let yuv = dec.decode_yuv().unwrap();
            std::hint::black_box(yuv.width);
        });
        // 2. YUV->RGB only
        let y2r_ms = measure_yuv_to_rgb_ms(&input_avif, in_w, in_h, depth, false, threads as u32);

        // 3. Real engine transform stage (linear-light Lanczos3 via ferrisma-kernels)
        let transform_ms = if (in_w, in_h) == (out_w, out_h) {
            0.0
        } else {
            let thread_opt = Threads::Count(NonZeroUsize::new(threads).unwrap());
            let opts = TransformOptions::new(OutputGeometry::Exact {
                width: out_w,
                height: out_h,
            })
            .with_filter(ResizeFilter::Lanczos3)
            .with_transform_threads(thread_opt)
            .with_encoder_threads(Threads::ONE)
            .with_output(OutputSettings::WebP(WebpOptions::Lossy(
                WebpLossy::default().with_quality(80.0).with_method(0),
            )));
            let _ = transcode(&input_avif, ImageFormat::Avif, &opts).unwrap();
            let mut xform = Vec::with_capacity(reps_e2e);
            for _ in 0..reps_e2e {
                let out = transcode(&input_avif, ImageFormat::Avif, &opts).unwrap();
                xform.push(out.report.timings.transform.as_secs_f64() * 1_000.0);
            }
            median_ms(xform)
        };

        let out_rgba8 = match out_w {
            3024 => &photo12,
            1512 => &photo3,
            _ => unreachable!(),
        };
        let out_rgba16 = (depth > 8).then(|| synth_rgba_u16(out_rgba8, depth));

        // 4. RGB->YUV only & 5. libaom encode only
        let enc_cfg = Config {
            width: out_w,
            height: out_h,
            has_alpha: false,
            quality: 75,
            alpha_quality: 75,
            speed,
            threads,
            chroma,
            depth,
            sample_depth: depth,
        };
        let mut r2y_samples = Vec::with_capacity(reps_e2e);
        let mut aom_samples = Vec::with_capacity(reps_e2e);
        let row_elems = out_w as usize * 4;
        for iter in 0..=reps_e2e {
            let t0 = Instant::now();
            let mut frame = Frame::new(enc_cfg).unwrap();
            if depth == 8 {
                for y in 0..out_h {
                    let s = y as usize * row_elems;
                    frame.write_row(y, &out_rgba8[s..s + row_elems]).unwrap();
                }
            } else {
                let b = out_rgba16.as_ref().unwrap();
                for y in 0..out_h {
                    let s = y as usize * row_elems;
                    frame.write_row_u16(y, &b[s..s + row_elems]).unwrap();
                }
            }
            let r2y_t = t0.elapsed().as_secs_f64() * 1_000.0;
            let t1 = Instant::now();
            let encoded = frame.finish().unwrap();
            let aom_t = t1.elapsed().as_secs_f64() * 1_000.0;
            std::hint::black_box(encoded.len());
            if iter > 0 {
                r2y_samples.push(r2y_t);
                aom_samples.push(aom_t);
            }
        }
        let r2y_ms = median_ms(r2y_samples);
        let aom_ms = median_ms(aom_samples);
        let total_ms = dav1d_ms + y2r_ms + transform_ms + r2y_ms + aom_ms;
        let y2r_pct_dec = 100.0 * y2r_ms / (dav1d_ms + y2r_ms);
        let conv_pct_total = 100.0 * (y2r_ms + r2y_ms) / total_ms;
        println!(
            "| {name} | {depth}b {} | {speed} | {threads} | {dav1d_ms:.1} | {y2r_ms:.1} | {y2r_pct_dec:.1}% | {transform_ms:.1} | {r2y_ms:.1} | {aom_ms:.1} | {total_ms:.1} | {conv_pct_total:.1}% |",
            chroma_label(chroma)
        );
    }

    println!();
    println!(
        "## Part 3: Actual end-to-end AVIF->AVIF transcode() wall time & peak managed memory (warmup=1, reps=3)"
    );
    println!(
        "| Workload | Depth/Chroma | Speed | Threads | Decode ms | Transform ms | Encode ms | Total ms | Peak managed MiB | Enc frame MiB |"
    );
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");

    let actual_cases = [
        cases[1],  // 12MP->12MP 8b 4:2:0 s6 4T
        cases[3],  // 12MP->12MP 10b 4:2:0 s6 4T
        cases[7],  // 12MP->12MP 8b 4:2:0 s9 4T
        cases[8],  // 12MP->3MP 8b 4:2:0 s6 4T
        cases[10], // 48MP->12MP 8b 4:2:0 s6 4T
    ];
    for case in actual_cases {
        let E2eCase {
            name,
            in_w,
            in_h,
            out_w,
            out_h,
            depth,
            chroma,
            speed,
            threads,
        } = case;
        let src_rgba8 = if in_w == 3024 { &photo12 } else { &photo48 };
        let src_rgba16 = (depth > 8).then(|| synth_rgba_u16(src_rgba8, depth));
        let input_avif = {
            let cfg = Config {
                width: in_w,
                height: in_h,
                has_alpha: false,
                quality: 75,
                alpha_quality: 75,
                speed: 8,
                threads: 8,
                chroma,
                depth,
                sample_depth: depth,
            };
            let mut frame = Frame::new(cfg).expect("input frame");
            let row_elems = in_w as usize * 4;
            if depth == 8 {
                for y in 0..in_h {
                    let s = y as usize * row_elems;
                    frame.write_row(y, &src_rgba8[s..s + row_elems]).unwrap();
                }
            } else {
                let b = src_rgba16.as_ref().unwrap();
                for y in 0..in_h {
                    let s = y as usize * row_elems;
                    frame.write_row_u16(y, &b[s..s + row_elems]).unwrap();
                }
            }
            frame.finish().unwrap()
        };
        let bit_depth = BitDepth::Exact(depth);
        let subsampling = match chroma {
            Chroma::Yuv444 => ChromaSubsampling::Yuv444,
            Chroma::Yuv422 => ChromaSubsampling::Yuv422,
            Chroma::Yuv420 => ChromaSubsampling::Yuv420,
        };
        let thread_opt = Threads::Count(NonZeroUsize::new(threads).unwrap());
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: out_w,
            height: out_h,
        })
        .with_filter(ResizeFilter::Lanczos3)
        .with_transform_threads(thread_opt)
        .with_encoder_threads(thread_opt)
        .with_output(OutputSettings::Avif(
            AvifOptions::default()
                .with_quality(75)
                .with_speed(speed)
                .with_depth(bit_depth)
                .with_chroma(subsampling),
        ));
        let warmup_out = transcode(&input_avif, ImageFormat::Avif, &opts).unwrap();
        #[allow(clippy::cast_precision_loss)]
        let peak_mib = warmup_out.report.peak_managed_bytes as f64 / (1024.0 * 1024.0);
        #[allow(clippy::cast_precision_loss)]
        let enc_frame_mib = warmup_out.report.encoder_output_frame_bytes as f64 / (1024.0 * 1024.0);
        let mut dec_s = Vec::with_capacity(3);
        let mut xform_s = Vec::with_capacity(3);
        let mut enc_s = Vec::with_capacity(3);
        let mut tot_s = Vec::with_capacity(3);
        for _ in 0..3 {
            let out = transcode(&input_avif, ImageFormat::Avif, &opts).unwrap();
            dec_s.push(out.report.timings.decode.as_secs_f64() * 1_000.0);
            xform_s.push(out.report.timings.transform.as_secs_f64() * 1_000.0);
            enc_s.push(out.report.timings.encode.as_secs_f64() * 1_000.0);
            tot_s.push(out.report.timings.total.as_secs_f64() * 1_000.0);
            std::hint::black_box(out.bytes.len());
        }
        println!(
            "| {name} | {depth}b {} | {speed} | {threads} | {:.1} | {:.1} | {:.1} | {:.1} | {:.2} | {:.2} |",
            chroma_label(chroma),
            median_ms(dec_s),
            median_ms(xform_s),
            median_ms(enc_s),
            median_ms(tot_s),
            peak_mib,
            enc_frame_mib,
        );
    }
}
