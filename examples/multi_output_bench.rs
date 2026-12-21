//! Reproducible multi-output DAG benchmark: shared-source + shared-intermediate
//! caching versus per-output recomputation (issue #45).
//!
//! Run in release mode:
//! `cargo run --release -p ferrisma --features cli --example multi_output_bench`
//!
//! Optional arguments:
//! - `--reps <N>`: Number of timed repetitions per lane (default: 3, after 1 warm-up)
//! - `--input <P>`: Run workloads against a specific image file on disk instead
//!   of the default deterministic synthetic fixtures

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ferrisma::pipeline::{
    AvifOptions, BatchItem, BitDepth, ChromaSubsampling, Engine, ImageFormat, InputProfilePolicy,
    JpegXlLossy, JpegXlOptions, OutputFormat, OutputGeometry, OutputSettings, ResizeOptions,
    Threads, TransformOptions, WebpLossy, WebpOptions, transcode,
};
use ferrisma::recipe::{Crop, Focus, Layout, Quality, Recipe, Source};
use webp::api::encode::{PixelLayout, PixelRows, encode_lossless};

fn synthetic_rgba(width: u32, height: u32) -> Vec<u8> {
    let w = usize::try_from(width).expect("width");
    let h = usize::try_from(height).expect("height");
    let mut data = Vec::with_capacity(w * h * 4);
    let w_div = u64::from(width.max(2));
    let h_div = u64::from(height.max(2));
    let sum_div = (u64::from(width) + u64::from(height)).max(2);
    for y in 0..height {
        for x in 0..width {
            let hash = x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503);
            let noise = u8::try_from((hash >> 15) & 0x0f).expect("4-bit noise");
            let stripe = u8::from(((x / 32) ^ (y / 32)) & 1 == 0) * 24;
            let red =
                u8::try_from((u64::from(x) * 215) / w_div).expect("u8") ^ noise ^ (stripe >> 1);
            let green = u8::try_from((u64::from(y) * 215) / h_div).expect("u8") ^ (noise >> 1);
            let blue =
                u8::try_from(((u64::from(x) + u64::from(y)) * 215) / sum_div).expect("u8") ^ stripe;
            data.extend_from_slice(&[red, green, blue, 255]);
        }
    }
    data
}

struct BenchInput {
    name: String,
    format: ImageFormat,
    bytes: Vec<u8>,
}

fn build_synthetic_fixtures() -> Result<Vec<BenchInput>, Box<dyn Error>> {
    let rgba_12mp = synthetic_rgba(4000, 3000);
    let webp_12mp = encode_lossless(PixelRows {
        layout: PixelLayout::Rgba,
        data: &rgba_12mp,
        width: 4000,
        height: 3000,
        stride: 4000 * 4,
    })
    .map_err(|err| format!("lossless WebP fixture encode failed: {err:?}"))?;

    let jxl_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 4000,
        height: 3000,
    })
    .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossy(
        JpegXlLossy::default().with_distance(1.0),
    )))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_transform_threads(Threads::Automatic)
    .with_encoder_threads(Threads::Automatic);
    let jxl_12mp = transcode(&webp_12mp, ImageFormat::WebP, &jxl_opts)?.bytes;

    let avif_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 4000,
        height: 3000,
    })
    .with_output(OutputSettings::Avif(
        AvifOptions::default()
            .with_quality(75)
            .with_speed(8)
            .with_chroma(ChromaSubsampling::Yuv420),
    ))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_transform_threads(Threads::Automatic)
    .with_encoder_threads(Threads::Automatic);
    let avif_12mp = transcode(&webp_12mp, ImageFormat::WebP, &avif_opts)?.bytes;

    let rgba_4mp = synthetic_rgba(2400, 1600);
    let webp_4mp = encode_lossless(PixelRows {
        layout: PixelLayout::Rgba,
        data: &rgba_4mp,
        width: 2400,
        height: 1600,
        stride: 2400 * 4,
    })
    .map_err(|err| format!("4MP lossless WebP fixture encode failed: {err:?}"))?;

    let jxl_10bit_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 2400,
        height: 1600,
    })
    .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossy(
        JpegXlLossy::default()
            .with_distance(1.0)
            .with_depth(BitDepth::Exact(10)),
    )))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_transform_threads(Threads::Automatic)
    .with_encoder_threads(Threads::Automatic);
    let jxl_10bit_4mp = transcode(&webp_4mp, ImageFormat::WebP, &jxl_10bit_opts)?.bytes;

    Ok(vec![
        BenchInput {
            name: "12mp-webp".to_owned(),
            format: ImageFormat::WebP,
            bytes: webp_12mp,
        },
        BenchInput {
            name: "12mp-jxl".to_owned(),
            format: ImageFormat::JpegXl,
            bytes: jxl_12mp,
        },
        BenchInput {
            name: "12mp-avif".to_owned(),
            format: ImageFormat::Avif,
            bytes: avif_12mp,
        },
        BenchInput {
            name: "4mp-jxl10".to_owned(),
            format: ImageFormat::JpegXl,
            bytes: jxl_10bit_4mp,
        },
    ])
}

fn infer_format(path: &Path) -> Result<ImageFormat, Box<dyn Error>> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Ok(ImageFormat::Jpeg),
        "webp" => Ok(ImageFormat::WebP),
        "jxl" => Ok(ImageFormat::JpegXl),
        "avif" => Ok(ImageFormat::Avif),
        _ => Err(format!("unsupported extension for {}", path.display()).into()),
    }
}

fn median_ms(values: &[Duration]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted[sorted.len() / 2].as_secs_f64() * 1e3
}

fn min_ms(values: &[Duration]) -> f64 {
    values
        .iter()
        .copied()
        .min()
        .unwrap_or(Duration::ZERO)
        .as_secs_f64()
        * 1e3
}

fn build_workloads(is_12mp: bool) -> Vec<(&'static str, Recipe)> {
    let mut workloads = vec![
        (
            "hero-1x3x3",
            Recipe::new()
                .variant(Crop::aspect(16, 9).focus(Focus::Center))
                .layout(Layout::css(480).densities([1, 2, 3]))
                .formats([OutputFormat::Avif, OutputFormat::WebP, OutputFormat::JpegXl])
                .quality(Quality::High)
                .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing),
        ),
        (
            "artdir-2x2x2",
            Recipe::new()
                .variant(Crop::aspect(16, 9).focus(Focus::Center))
                .layout(Layout::css(480).densities([1, 2]))
                .formats([OutputFormat::Avif, OutputFormat::WebP])
                .quality(Quality::High)
                .variant(Crop::aspect(4, 3).focus(Focus::Center))
                .layout(Layout::css(480).densities([1, 2]))
                .formats([OutputFormat::Avif, OutputFormat::WebP])
                .quality(Quality::High)
                .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing),
        ),
        (
            "hero-1x3x3-fast",
            Recipe::new()
                .variant(Crop::aspect(16, 9).focus(Focus::Center))
                .layout(Layout::css(480).densities([1, 2, 3]))
                .formats([OutputFormat::Avif, OutputFormat::WebP, OutputFormat::JpegXl])
                .quality(Quality::High)
                .with_avif_options(
                    AvifOptions::default()
                        .with_quality(65)
                        .with_speed(8)
                        .with_chroma(ChromaSubsampling::Yuv420),
                )
                .with_webp_options(WebpOptions::Lossy(
                    WebpLossy::default().with_quality(80.0).with_method(0),
                ))
                .with_jpeg_xl_options(JpegXlOptions::Lossy(
                    JpegXlLossy::default().with_distance(2.0),
                ))
                .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing),
        ),
        (
            "single-fmt-1x3x1",
            Recipe::new()
                .variant(Crop::aspect(16, 9).focus(Focus::Center))
                .layout(Layout::css(480).densities([1, 2, 3]))
                .formats([OutputFormat::WebP])
                .quality(Quality::High)
                .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing),
        ),
    ];

    if is_12mp {
        workloads.push((
            "disjoint-2x1x2",
            Recipe::new()
                .variant(Crop::rect(0, 0, 400, 400))
                .widths([200])
                .formats([OutputFormat::Avif, OutputFormat::WebP])
                .quality(Quality::High)
                .variant(Crop::rect(3600, 2600, 400, 400))
                .widths([200])
                .formats([OutputFormat::Avif, OutputFormat::WebP])
                .quality(Quality::High)
                .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing),
        ));
    }

    workloads
}

#[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
fn bench_workload(
    input_name: &str,
    workload_name: &str,
    encoded: &[u8],
    format: ImageFormat,
    recipe: &Recipe,
    reps: usize,
) -> Result<(), Box<dyn Error>> {
    let engine_1t = Engine::new(Threads::ONE)?;
    let engine_auto = Engine::new(Threads::Automatic)?;

    // Warm up and collect canonical target descriptors for independent recomputation.
    let warmup_1t = engine_1t.run(Source::bytes(encoded, format), recipe)?;
    let warmup_auto = engine_auto.run(Source::bytes(encoded, format), recipe)?;
    assert_eq!(warmup_1t.targets.len(), warmup_auto.targets.len());
    for (a, b) in warmup_1t.targets.iter().zip(warmup_auto.targets.iter()) {
        assert_eq!(
            a.bytes, b.bytes,
            "{input_name}/{workload_name}: recipe-1t vs recipe-auto mismatch"
        );
    }

    let standalone_options: Vec<TransformOptions> = warmup_1t
        .targets
        .iter()
        .map(|target| {
            let variant = &recipe.variants()[target.variant_index];
            let settings = variant
                .quality_for(target.width)
                .resolve_settings(target.format, target.density, recipe.encoder_overrides())
                .expect("benchmark recipe quality resolution must succeed");
            TransformOptions::new(OutputGeometry::Resize(
                ResizeOptions::default().with_width(target.width),
            ))
            .with_crop(Some(target.crop))
            .with_output(settings)
            .with_filter(recipe.filter())
            .with_precision(recipe.precision())
            .with_profile_policy(recipe.profile_policy())
            .with_transform_threads(Threads::ONE)
            .with_encoder_threads(Threads::ONE)
        })
        .collect();

    // Warm up independent recomputation and verify bit-identity on every target.
    let mut recompute_peak_single = 0_usize;
    let mut recompute_peaks = Vec::with_capacity(standalone_options.len());
    for (idx, opts) in standalone_options.iter().enumerate() {
        let out = transcode(encoded, format, opts)?;
        assert_eq!(
            out.bytes, warmup_1t.targets[idx].bytes,
            "{input_name}/{workload_name} target {idx}: recipe output must be bit-identical to independent transcode"
        );
        recompute_peak_single = recompute_peak_single.max(out.report.peak_managed_bytes);
        recompute_peaks.push(out.report.peak_managed_bytes);
    }

    // Also warm up parallel independent recomputation via `transcode_batch`.
    let batch_items: Vec<BatchItem<'_>> = standalone_options
        .iter()
        .map(|opts| BatchItem::new(encoded, format, opts.clone()))
        .collect();
    let batch_warmup = engine_auto.transcode_batch(&batch_items);
    for (idx, item) in batch_warmup.into_iter().enumerate() {
        let out = item?;
        assert_eq!(
            out.bytes, warmup_1t.targets[idx].bytes,
            "{input_name}/{workload_name} target {idx}: batch recompute mismatch"
        );
    }

    // Measure:
    // 1. Independent recompute (1T sequential)
    let mut recompute_1t_times = Vec::with_capacity(reps);
    let mut recompute_decode_ms = Vec::with_capacity(reps);
    let mut recompute_xform_ms = Vec::with_capacity(reps);
    let mut recompute_encode_ms = Vec::with_capacity(reps);
    for _ in 0..reps {
        let t0 = Instant::now();
        let mut dec = Duration::ZERO;
        let mut xfm = Duration::ZERO;
        let mut enc = Duration::ZERO;
        for opts in &standalone_options {
            let out = transcode(encoded, format, opts)?;
            dec += out.report.timings.decode;
            xfm += out.report.timings.transform;
            enc += out.report.timings.encode;
        }
        recompute_1t_times.push(t0.elapsed());
        recompute_decode_ms.push(dec);
        recompute_xform_ms.push(xfm);
        recompute_encode_ms.push(enc);
    }

    // 2. Independent recompute (Automatic threads via `transcode_batch`)
    let mut recompute_auto_times = Vec::with_capacity(reps);
    for _ in 0..reps {
        let t0 = Instant::now();
        let results = engine_auto.transcode_batch(&batch_items);
        for res in results {
            let _ = res?;
        }
        recompute_auto_times.push(t0.elapsed());
    }

    // 3. Recipe (1T)
    let mut recipe_1t_times = Vec::with_capacity(reps);
    let mut recipe_1t_peak = 0_usize;
    let mut recipe_1t_report = warmup_1t.report.clone();
    for _ in 0..reps {
        let t0 = Instant::now();
        let out = engine_1t.run(Source::bytes(encoded, format), recipe)?;
        recipe_1t_times.push(t0.elapsed());
        recipe_1t_peak = out.report.peak_managed_bytes;
        recipe_1t_report = out.report;
    }

    // 4. Recipe (Automatic threads)
    let mut recipe_auto_times = Vec::with_capacity(reps);
    let mut recipe_auto_peak = 0_usize;
    let mut recipe_auto_shared_peak = 0_usize;
    for _ in 0..reps {
        let t0 = Instant::now();
        let out = engine_auto.run(Source::bytes(encoded, format), recipe)?;
        recipe_auto_times.push(t0.elapsed());
        recipe_auto_peak = recipe_auto_peak.max(out.report.peak_managed_bytes);
        recipe_auto_shared_peak =
            recipe_auto_shared_peak.max(out.report.shared_intermediate_peak_bytes);
    }

    let logical_cpus = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let mut sorted_peaks = recompute_peaks;
    sorted_peaks.sort_unstable_by(|a, b| b.cmp(a));
    let batch_peak_upper: usize = sorted_peaks
        .iter()
        .take(logical_cpus.min(sorted_peaks.len()))
        .sum();

    let single_recompute_ms = median_ms(&recompute_1t_times);
    let single_recompute_min = min_ms(&recompute_1t_times);
    let batch_recompute_ms = median_ms(&recompute_auto_times);
    let batch_recompute_min = min_ms(&recompute_auto_times);
    let single_recipe_ms = median_ms(&recipe_1t_times);
    let single_recipe_min = min_ms(&recipe_1t_times);
    let parallel_recipe_ms = median_ms(&recipe_auto_times);
    let parallel_recipe_min = min_ms(&recipe_auto_times);

    println!(
        "{input_name:10} | {workload_name:16} | n={:2} | rsz={}/{} reuse={} src={:5.1}MB sh1={:4.1}MB shA={:4.1}MB | \
         recomp1={single_recompute_ms:7.1}ms (min={single_recompute_min:6.1} dec={:6.1} xfm={:5.1} enc={:6.1}) peak={:5.1}MB | \
         recipe1={single_recipe_ms:7.1}ms (min={single_recipe_min:6.1} {:4.2}x) peak={:5.1}MB | \
         recompA={batch_recompute_ms:7.1}ms (min={batch_recompute_min:6.1}) peak<={:6.1}MB | \
         recipeA={parallel_recipe_ms:7.1}ms (min={parallel_recipe_min:6.1} {:4.2}x) peak={:5.1}MB",
        warmup_1t.targets.len(),
        recipe_1t_report.resize_executions,
        warmup_1t.targets.len(),
        recipe_1t_report.shared_intermediate_reuses,
        recipe_1t_report.source_buffer_bytes as f64 / 1e6,
        recipe_1t_report.shared_intermediate_peak_bytes as f64 / 1e6,
        recipe_auto_shared_peak as f64 / 1e6,
        median_ms(&recompute_decode_ms),
        median_ms(&recompute_xform_ms),
        median_ms(&recompute_encode_ms),
        recompute_peak_single as f64 / 1e6,
        single_recompute_ms / single_recipe_ms,
        recipe_1t_peak as f64 / 1e6,
        batch_peak_upper as f64 / 1e6,
        batch_recompute_ms / parallel_recipe_ms,
        recipe_auto_peak as f64 / 1e6,
    );

    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let mut reps = 3_usize;
    let mut input_path: Option<PathBuf> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--reps" => {
                i += 1;
                reps = args
                    .get(i)
                    .ok_or("--reps requires a number")?
                    .parse::<usize>()?;
            }
            "--input" => {
                i += 1;
                input_path = Some(PathBuf::from(args.get(i).ok_or("--input requires a path")?));
            }
            other => return Err(format!("unknown argument: {other}").into()),
        }
        i += 1;
    }

    let inputs = if let Some(path) = input_path {
        let format = infer_format(&path)?;
        let bytes = std::fs::read(&path)?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("input")
            .to_owned();
        vec![BenchInput {
            name,
            format,
            bytes,
        }]
    } else {
        build_synthetic_fixtures()?
    };

    for input in &inputs {
        let is_12mp = input.name.starts_with("12mp");
        let workloads = if input.name == "4mp-jxl10" {
            vec![(
                "deep10-1x2x3",
                Recipe::new()
                    .variant(Crop::aspect(16, 9).focus(Focus::Center))
                    .layout(Layout::css(480).densities([1, 2]))
                    .formats([OutputFormat::WebP, OutputFormat::Avif, OutputFormat::JpegXl])
                    .quality(Quality::High)
                    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing),
            )]
        } else {
            build_workloads(is_12mp)
        };
        for (wname, recipe) in &workloads {
            bench_workload(&input.name, wname, &input.bytes, input.format, recipe, reps)?;
        }
    }

    Ok(())
}
