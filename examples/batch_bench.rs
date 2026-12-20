//! Multi-scenario batch processing benchmark harness for Ferrisma vs. Sharp
//! comparisons (`docs/benchmarks/batch-sharp-suite.md`, ADR-0007, ADR-0045).
//!
//! Run in release mode:
//! `cargo run --release -p ferrisma --features cli --example batch_bench -- --scenario thumb-webp --input-dir DIR`

use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ferrisma::pipeline::{
    AvifOptions, BatchItem, BitDepth, ChromaSubsampling, Engine, ImageFormat, InputProfilePolicy,
    InspectionLimits, OutputFormat, OutputGeometry, OutputSettings, ResizeFilter, ResizeFit,
    ResizeOptions, Threads, TransformOptions, WebpLossy, WebpOptions, inspect,
};
use ferrisma::recipe::{Crop, Focus, Quality, Recipe, RecipeBatchItem, Sink, Source};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    ThumbWebp,
    ThumbAvif,
    ResizeWebp,
    ResponsiveFanout,
}

impl Scenario {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "thumb-webp" => Ok(Self::ThumbWebp),
            "thumb-avif" => Ok(Self::ThumbAvif),
            "resize-webp" => Ok(Self::ResizeWebp),
            "responsive-fanout" => Ok(Self::ResponsiveFanout),
            _ => Err(format!(
                "unknown scenario '{value}' (expected thumb-webp, thumb-avif, resize-webp, or responsive-fanout)"
            )),
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::ThumbWebp => "thumb-webp",
            Self::ThumbAvif => "thumb-avif",
            Self::ResizeWebp => "resize-webp",
            Self::ResponsiveFanout => "responsive-fanout",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IoMode {
    Memory,
    Disk,
}

impl IoMode {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "memory" => Ok(Self::Memory),
            "disk" => Ok(Self::Disk),
            _ => Err(format!(
                "unknown io mode '{value}' (expected memory or disk)"
            )),
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Disk => "disk",
        }
    }
}

struct Config {
    scenario: Scenario,
    input_dir: PathBuf,
    output_dir: Option<PathBuf>,
    io: IoMode,
    threads: usize,
    fanout_parallel: usize,
    reps: usize,
    warmup: usize,
    webp_quality: f32,
    webp_method: u8,
    avif_quality: u8,
    avif_speed: u8,
    avif_chroma: ChromaSubsampling,
    avif_depth: u8,
}

impl Config {
    fn parse_args() -> Result<Self, Box<dyn Error>> {
        let mut scenario: Option<Scenario> = None;
        let mut input_dir: Option<PathBuf> = None;
        let mut output_dir: Option<PathBuf> = None;
        let mut io = IoMode::Memory;
        let mut threads: usize = 0;
        let mut fanout_parallel: usize = 1;
        let mut reps: usize = 3;
        let mut warmup: usize = 1;
        let mut webp_quality: f32 = 80.0;
        let mut webp_method: u8 = 4;
        let mut avif_quality: u8 = 60;
        let mut avif_speed: u8 = 6;
        let mut avif_chroma = ChromaSubsampling::Yuv420;
        let mut avif_depth: u8 = 8;

        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut idx = 0;
        while idx < args.len() {
            let flag = args[idx].as_str();
            let next_val = |i: &mut usize, name: &str| -> Result<&str, Box<dyn Error>> {
                *i += 1;
                args.get(*i)
                    .map(String::as_str)
                    .ok_or_else(|| format!("missing value for {name}").into())
            };
            match flag {
                "--scenario" => scenario = Some(Scenario::parse(next_val(&mut idx, flag)?)?),
                "--input-dir" => input_dir = Some(PathBuf::from(next_val(&mut idx, flag)?)),
                "--output-dir" => output_dir = Some(PathBuf::from(next_val(&mut idx, flag)?)),
                "--io" => io = IoMode::parse(next_val(&mut idx, flag)?)?,
                "--threads" => threads = next_val(&mut idx, flag)?.parse()?,
                "--fanout-parallel" => fanout_parallel = next_val(&mut idx, flag)?.parse()?,
                "--reps" => reps = next_val(&mut idx, flag)?.parse()?,
                "--warmup" => warmup = next_val(&mut idx, flag)?.parse()?,
                "--webp-quality" => webp_quality = next_val(&mut idx, flag)?.parse()?,
                "--webp-method" => webp_method = next_val(&mut idx, flag)?.parse()?,
                "--avif-quality" => avif_quality = next_val(&mut idx, flag)?.parse()?,
                "--avif-speed" => avif_speed = next_val(&mut idx, flag)?.parse()?,
                "--avif-chroma" => {
                    avif_chroma = match next_val(&mut idx, flag)? {
                        "420" => ChromaSubsampling::Yuv420,
                        "444" => ChromaSubsampling::Yuv444,
                        other => return Err(format!("invalid --avif-chroma '{other}'").into()),
                    };
                }
                "--avif-depth" => avif_depth = next_val(&mut idx, flag)?.parse()?,
                "--help" | "-h" => {
                    eprintln!(
                        "usage: batch_bench --scenario <thumb-webp|thumb-avif|resize-webp|responsive-fanout> \\\n  \
                         --input-dir DIR [--io memory|disk] [--output-dir DIR] [--threads N] [--fanout-parallel K] \\\n  \
                         [--reps N] [--warmup W] [--webp-quality Q] [--webp-method M] \\\n  \
                         [--avif-quality Q] [--avif-speed S] [--avif-chroma 420|444] [--avif-depth 8|10]"
                    );
                    std::process::exit(0);
                }
                other => return Err(format!("unknown argument '{other}'").into()),
            }
            idx += 1;
        }

        let scenario = scenario.ok_or("--scenario is required")?;
        let input_dir = input_dir.ok_or("--input-dir is required")?;
        if io == IoMode::Disk && output_dir.is_none() {
            return Err("--output-dir is required when --io disk is set".into());
        }
        if reps == 0 {
            return Err("--reps must be at least 1".into());
        }
        if avif_depth != 8 && avif_depth != 10 {
            return Err("--avif-depth must be 8 or 10".into());
        }

        Ok(Self {
            scenario,
            input_dir,
            output_dir,
            io,
            threads,
            fanout_parallel,
            reps,
            warmup,
            webp_quality,
            webp_method,
            avif_quality,
            avif_speed,
            avif_chroma,
            avif_depth,
        })
    }
}

struct InputEntry {
    name: String,
    stem: String,
    path: PathBuf,
    format: ImageFormat,
    bytes: Vec<u8>,
    profile_policy: InputProfilePolicy,
    upright_pixels: u64,
}

#[derive(Clone, Debug)]
struct OutputDim {
    key: String,
    width: u32,
    height: u32,
    bytes: usize,
}

struct PassStats {
    wall_secs: f64,
    failed: usize,
    outputs: usize,
    output_bytes: usize,
    peak_managed_bytes: usize,
    decoder_requests: u64,
    resize_executions: u64,
    shared_intermediate_reuses: u64,
    item_durations_ms: Vec<f64>,
    stage_open_ms: Vec<f64>,
    stage_decode_ms: Vec<f64>,
    stage_transform_ms: Vec<f64>,
    stage_encode_ms: Vec<f64>,
    dims: Vec<OutputDim>,
}

fn infer_format(path: &Path) -> Option<ImageFormat> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
        "webp" => Some(ImageFormat::WebP),
        "avif" => Some(ImageFormat::Avif),
        "jxl" => Some(ImageFormat::JpegXl),
        _ => None,
    }
}

fn format_ext(format: OutputFormat) -> &'static str {
    match format {
        OutputFormat::Avif => "avif",
        OutputFormat::WebP => "webp",
        OutputFormat::JpegXl => "jxl",
        _ => "bin",
    }
}

fn load_inputs(dir: &Path) -> Result<Vec<InputEntry>, Box<dyn Error>> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && infer_format(path).is_some())
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(format!("no supported image files found in {}", dir.display()).into());
    }

    let limits = InspectionLimits::default();
    let mut inputs = Vec::with_capacity(paths.len());
    for path in paths {
        let format = infer_format(&path).ok_or("unsupported format")?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("non-UTF-8 filename")?
            .to_owned();
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("non-UTF-8 file stem")?
            .to_owned();
        let bytes = fs::read(&path)?;
        let (profile_policy, upright_pixels) =
            if matches!(format, ImageFormat::Jpeg | ImageFormat::WebP) {
                let meta = inspect(&bytes, format, &limits)?;
                let policy = if meta.rendered_icc.is_some() {
                    InputProfilePolicy::UseRenderedIcc
                } else {
                    InputProfilePolicy::AssumeSrgbIfMissing
                };
                (policy, u64::from(meta.width) * u64::from(meta.height))
            } else {
                (InputProfilePolicy::UseRenderedIcc, 0)
            };
        inputs.push(InputEntry {
            name,
            stem,
            path,
            format,
            bytes,
            profile_policy,
            upright_pixels,
        });
    }
    Ok(inputs)
}

fn build_single_options(config: &Config, policy: InputProfilePolicy) -> TransformOptions {
    let webp_out = OutputSettings::WebP(WebpOptions::Lossy(
        WebpLossy::default()
            .with_quality(config.webp_quality)
            .with_method(config.webp_method),
    ));
    let avif_out = OutputSettings::Avif(
        AvifOptions::default()
            .with_quality(config.avif_quality)
            .with_speed(config.avif_speed)
            .with_chroma(config.avif_chroma)
            .with_depth(BitDepth::Exact(config.avif_depth)),
    );
    let (geometry, output) = match config.scenario {
        Scenario::ThumbWebp => (
            OutputGeometry::Resize(
                ResizeOptions::default()
                    .with_width(400)
                    .with_height(400)
                    .with_fit(ResizeFit::Cover),
            ),
            webp_out,
        ),
        Scenario::ThumbAvif => (
            OutputGeometry::Resize(
                ResizeOptions::default()
                    .with_width(400)
                    .with_height(400)
                    .with_fit(ResizeFit::Cover),
            ),
            avif_out,
        ),
        Scenario::ResizeWebp => (
            OutputGeometry::Resize(
                ResizeOptions::default()
                    .with_width(1200)
                    .with_fit(ResizeFit::Inside)
                    .with_without_enlargement(true),
            ),
            webp_out,
        ),
        Scenario::ResponsiveFanout => unreachable!("responsive-fanout uses Recipe"),
    };
    TransformOptions::new(geometry)
        .with_filter(ResizeFilter::Lanczos3)
        .with_output(output)
        .with_profile_policy(policy)
}

fn build_fanout_recipe(config: &Config, policy: InputProfilePolicy) -> Recipe {
    let avif = AvifOptions::default()
        .with_quality(config.avif_quality)
        .with_speed(config.avif_speed)
        .with_chroma(config.avif_chroma)
        .with_depth(BitDepth::Exact(config.avif_depth));
    let webp = WebpOptions::Lossy(
        WebpLossy::default()
            .with_quality(config.webp_quality)
            .with_method(config.webp_method),
    );
    Recipe::new()
        .variant(Crop::aspect(16, 9).focus(Focus::Center))
        .widths([480, 960, 1440])
        .formats([OutputFormat::WebP, OutputFormat::Avif])
        .quality(Quality::High)
        .variant(Crop::aspect(4, 3).focus(Focus::Center))
        .widths([320, 640])
        .formats([OutputFormat::WebP, OutputFormat::Avif])
        .quality(Quality::High)
        .with_filter(ResizeFilter::Lanczos3)
        .with_avif_options(avif)
        .with_webp_options(webp)
        .with_profile_policy(policy)
}

#[allow(clippy::too_many_lines)]
fn run_single_pass(
    config: &Config,
    engine: &Engine,
    inputs: &[InputEntry],
    write_outputs: bool,
) -> Result<PassStats, Box<dyn Error>> {
    if write_outputs && let Some(dir) = &config.output_dir {
        fs::create_dir_all(dir)?;
    }

    let started = Instant::now();
    let disk_buffers: Vec<Vec<u8>> = if config.io == IoMode::Disk {
        inputs
            .iter()
            .map(|entry| fs::read(&entry.path))
            .collect::<Result<_, _>>()?
    } else {
        Vec::new()
    };

    let items: Vec<BatchItem<'_>> = inputs
        .iter()
        .enumerate()
        .map(|(idx, entry)| {
            let bytes = if config.io == IoMode::Disk {
                disk_buffers[idx].as_slice()
            } else {
                entry.bytes.as_slice()
            };
            BatchItem::new(
                bytes,
                entry.format,
                build_single_options(config, entry.profile_policy),
            )
        })
        .collect();

    let results = engine.transcode_batch(&items);

    let mut failed = 0_usize;
    let mut outputs = 0_usize;
    let mut output_bytes = 0_usize;
    let mut peak_managed_bytes = 0_usize;
    let mut decoder_requests = 0_u64;
    let mut item_durations_ms = Vec::with_capacity(inputs.len());
    let mut stage_open_ms = Vec::with_capacity(inputs.len());
    let mut stage_decode_ms = Vec::with_capacity(inputs.len());
    let mut stage_transform_ms = Vec::with_capacity(inputs.len());
    let mut stage_encode_ms = Vec::with_capacity(inputs.len());
    let mut dims = Vec::with_capacity(inputs.len());

    for (entry, result) in inputs.iter().zip(results) {
        match result {
            Ok(out) => {
                outputs += 1;
                output_bytes += out.bytes.len();
                peak_managed_bytes = peak_managed_bytes.max(out.report.peak_managed_bytes);
                decoder_requests += u64::from(out.report.decoder_requests);
                item_durations_ms.push(duration_ms(out.report.timings.total));
                stage_open_ms.push(duration_ms(out.report.timings.open));
                stage_decode_ms.push(duration_ms(out.report.timings.decode));
                stage_transform_ms.push(duration_ms(out.report.timings.transform));
                stage_encode_ms.push(duration_ms(out.report.timings.encode));
                let ext = format_ext(out.format);
                let out_name = format!("{}.{ext}", entry.stem);
                if write_outputs && let Some(dir) = &config.output_dir {
                    fs::write(dir.join(&out_name), &out.bytes)?;
                }
                dims.push(OutputDim {
                    key: out_name,
                    width: out.width,
                    height: out.height,
                    bytes: out.bytes.len(),
                });
            }
            Err(err) => {
                failed += 1;
                eprintln!("ferrisma failed on {}: {err}", entry.name);
            }
        }
    }

    let wall_secs = started.elapsed().as_secs_f64();
    Ok(PassStats {
        wall_secs,
        failed,
        outputs,
        output_bytes,
        peak_managed_bytes,
        decoder_requests,
        resize_executions: outputs as u64,
        shared_intermediate_reuses: 0,
        item_durations_ms,
        stage_open_ms,
        stage_decode_ms,
        stage_transform_ms,
        stage_encode_ms,
        dims,
    })
}

fn fanout_target_filename(
    stem: &str,
    variant_index: usize,
    width: u32,
    format: OutputFormat,
) -> String {
    let tag = match variant_index {
        0 => "16x9",
        1 => "4x3",
        other => return format!("{stem}_v{other}_{width}.{}", format_ext(format)),
    };
    format!("{stem}_{tag}_{width}.{}", format_ext(format))
}

#[allow(clippy::too_many_lines)]
fn run_fanout_pass(
    config: &Config,
    total_threads: usize,
    inputs: &[InputEntry],
    write_outputs: bool,
) -> Result<PassStats, Box<dyn Error>> {
    if write_outputs && let Some(dir) = &config.output_dir {
        fs::create_dir_all(dir)?;
    }

    let workers = config.fanout_parallel.min(inputs.len()).max(1);
    let threads_per_worker = (total_threads / workers).max(1);
    let worker_threads = NonZeroUsize::new(threads_per_worker).map_or(Threads::ONE, Threads::Count);

    let started = Instant::now();
    let per_input_results: Vec<
        Result<ferrisma::recipe::RecipeOutput, ferrisma::pipeline::ProcessingError>,
    > = if config.fanout_parallel == 0 {
        let threads = NonZeroUsize::new(total_threads).map_or(Threads::ONE, Threads::Count);
        let engine = Engine::new(threads)?;
        let recipes: Vec<Recipe> = inputs
            .iter()
            .map(|entry| build_fanout_recipe(config, entry.profile_policy))
            .collect();
        let batch_items: Vec<RecipeBatchItem<'_>> = inputs
            .iter()
            .zip(&recipes)
            .map(|(entry, recipe)| {
                let source = match config.io {
                    IoMode::Memory => Source::bytes(&entry.bytes, entry.format),
                    IoMode::Disk => Source::path_with_format(&entry.path, entry.format),
                };
                RecipeBatchItem::new(source, recipe)
            })
            .collect();
        let mut results = engine.run_batch(&batch_items);
        if write_outputs && let Some(dir) = &config.output_dir {
            for (entry, res) in inputs.iter().zip(&mut results) {
                if let Ok(out) = res {
                    for target in &out.targets {
                        let fname = fanout_target_filename(
                            &entry.stem,
                            target.variant_index,
                            target.width,
                            target.format,
                        );
                        fs::write(dir.join(&fname), &target.bytes)?;
                    }
                }
            }
        }
        results
    } else if workers == 1 {
        let engine = Engine::new(worker_threads)?;
        inputs
            .iter()
            .map(|entry| run_single_fanout_item(config, &engine, entry, write_outputs))
            .collect()
    } else {
        let next_idx = std::sync::atomic::AtomicUsize::new(0);
        let slots: Vec<
            std::sync::Mutex<
                Option<Result<ferrisma::recipe::RecipeOutput, ferrisma::pipeline::ProcessingError>>,
            >,
        > = (0..inputs.len())
            .map(|_| std::sync::Mutex::new(None))
            .collect();
        std::thread::scope(|scope| -> Result<(), Box<dyn Error>> {
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                let engine = Engine::new(worker_threads)?;
                let next_ref = &next_idx;
                let slots_ref = &slots;
                handles.push(scope.spawn(move || {
                    loop {
                        let idx = next_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if idx >= inputs.len() {
                            break;
                        }
                        let res =
                            run_single_fanout_item(config, &engine, &inputs[idx], write_outputs);
                        *slots_ref[idx].lock().expect("slot lock") = Some(res);
                    }
                }));
            }
            for handle in handles {
                handle.join().map_err(|_| "fanout worker panicked")?;
            }
            Ok(())
        })?;
        slots
            .into_iter()
            .map(|slot| slot.into_inner().expect("slot lock").expect("slot filled"))
            .collect()
    };

    let wall_secs = started.elapsed().as_secs_f64();

    let mut failed = 0_usize;
    let mut outputs = 0_usize;
    let mut output_bytes = 0_usize;
    let mut peak_managed_bytes = 0_usize;
    let mut decoder_requests = 0_u64;
    let mut resize_executions = 0_u64;
    let mut shared_intermediate_reuses = 0_u64;
    let mut item_durations_ms = Vec::with_capacity(inputs.len());
    let mut dims = Vec::new();

    for (entry, result) in inputs.iter().zip(per_input_results) {
        match result {
            Ok(out) => {
                peak_managed_bytes = peak_managed_bytes.max(out.report.peak_managed_bytes);
                decoder_requests += u64::from(out.report.decoder_requests);
                resize_executions += u64::from(out.report.resize_executions);
                shared_intermediate_reuses += u64::from(out.report.shared_intermediate_reuses);
                item_durations_ms.push(duration_ms(out.report.total_duration));
                for target in out.targets {
                    outputs += 1;
                    let fname = fanout_target_filename(
                        &entry.stem,
                        target.variant_index,
                        target.width,
                        target.format,
                    );
                    let byte_len = if target.bytes.is_empty() && write_outputs {
                        if let Some(dir) = &config.output_dir {
                            usize::try_from(fs::metadata(dir.join(&fname))?.len())?
                        } else {
                            0
                        }
                    } else {
                        target.bytes.len()
                    };
                    output_bytes += byte_len;
                    dims.push(OutputDim {
                        key: fname,
                        width: target.width,
                        height: target.height,
                        bytes: byte_len,
                    });
                }
            }
            Err(err) => {
                failed += 1;
                eprintln!("ferrisma recipe failed on {}: {err}", entry.name);
            }
        }
    }

    Ok(PassStats {
        wall_secs,
        failed,
        outputs,
        output_bytes,
        peak_managed_bytes,
        decoder_requests,
        resize_executions,
        shared_intermediate_reuses,
        item_durations_ms,
        stage_open_ms: Vec::new(),
        stage_decode_ms: Vec::new(),
        stage_transform_ms: Vec::new(),
        stage_encode_ms: Vec::new(),
        dims,
    })
}

fn run_single_fanout_item(
    config: &Config,
    engine: &Engine,
    entry: &InputEntry,
    write_outputs: bool,
) -> Result<ferrisma::recipe::RecipeOutput, ferrisma::pipeline::ProcessingError> {
    let recipe = build_fanout_recipe(config, entry.profile_policy);
    let source = match config.io {
        IoMode::Memory => Source::bytes(&entry.bytes, entry.format),
        IoMode::Disk => Source::path_with_format(&entry.path, entry.format),
    };
    if write_outputs && let Some(dir) = &config.output_dir {
        // Deterministic target order matches build_fanout_recipe:
        // variant 0 (16:9): [480, 960, 1440] x [WebP, Avif]
        // variant 1 (4:3):  [320, 640]       x [WebP, Avif]
        let specs: &[(usize, u32, OutputFormat)] = &[
            (0, 480, OutputFormat::WebP),
            (0, 480, OutputFormat::Avif),
            (0, 960, OutputFormat::WebP),
            (0, 960, OutputFormat::Avif),
            (0, 1440, OutputFormat::WebP),
            (0, 1440, OutputFormat::Avif),
            (1, 320, OutputFormat::WebP),
            (1, 320, OutputFormat::Avif),
            (1, 640, OutputFormat::WebP),
            (1, 640, OutputFormat::Avif),
        ];
        let mut sinks: Vec<Sink<'_>> = specs
            .iter()
            .map(|&(v, w, fmt)| {
                Sink::file(dir.join(fanout_target_filename(&entry.stem, v, w, fmt)))
            })
            .collect();
        return engine.run_into(source, &recipe, &mut sinks);
    }
    engine.run(source, &recipe)
}

fn duration_ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = ((p / 100.0) * (sorted.len() as f64)).ceil().max(1.0) as usize;
    sorted[(rank - 1).min(sorted.len() - 1)]
}

fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        f64::midpoint(sorted[mid - 1], sorted[mid])
    }
}

fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
fn main() -> Result<(), Box<dyn Error>> {
    let config = Config::parse_args()?;
    let inputs = load_inputs(&config.input_dir)?;
    let engine =
        Engine::new(NonZeroUsize::new(config.threads).map_or(Threads::Automatic, Threads::Count))?;
    let total_threads = engine.threads();

    for _ in 0..config.warmup {
        let write = config.io == IoMode::Disk;
        let _ = match config.scenario {
            Scenario::ResponsiveFanout => run_fanout_pass(&config, total_threads, &inputs, write)?,
            _ => run_single_pass(&config, &engine, &inputs, write)?,
        };
    }

    let mut passes = Vec::with_capacity(config.reps);
    for rep in 0..config.reps {
        let is_last = rep + 1 == config.reps;
        let write = config.io == IoMode::Disk || (is_last && config.output_dir.is_some());
        let stats = match config.scenario {
            Scenario::ResponsiveFanout => run_fanout_pass(&config, total_threads, &inputs, write)?,
            _ => run_single_pass(&config, &engine, &inputs, write)?,
        };
        passes.push(stats);
    }

    let wall_samples: Vec<f64> = passes.iter().map(|p| p.wall_secs).collect();
    let median_wall_s = median(&wall_samples);
    let last = passes.last().ok_or("no passes ran")?;
    let total_input_mp = inputs.iter().map(|i| i.upright_pixels).sum::<u64>() as f64 / 1_000_000.0;
    let images_per_s = if median_wall_s > 0.0 {
        inputs.len() as f64 / median_wall_s
    } else {
        0.0
    };
    let outputs_per_s = if median_wall_s > 0.0 {
        last.outputs as f64 / median_wall_s
    } else {
        0.0
    };
    let mp_per_s = if median_wall_s > 0.0 {
        total_input_mp / median_wall_s
    } else {
        0.0
    };

    let mut all_item_ms = Vec::new();
    let mut all_open_ms = Vec::new();
    let mut all_decode_ms = Vec::new();
    let mut all_transform_ms = Vec::new();
    let mut all_encode_ms = Vec::new();
    for p in &passes {
        all_item_ms.extend_from_slice(&p.item_durations_ms);
        all_open_ms.extend_from_slice(&p.stage_open_ms);
        all_decode_ms.extend_from_slice(&p.stage_decode_ms);
        all_transform_ms.extend_from_slice(&p.stage_transform_ms);
        all_encode_ms.extend_from_slice(&p.stage_encode_ms);
    }

    let mut json = String::new();
    let _ = writeln!(json, "{{");
    let _ = writeln!(json, "  \"tool\": \"ferrisma\",");
    let _ = writeln!(
        json,
        "  \"version\": {},",
        json_escape(env!("CARGO_PKG_VERSION"))
    );
    let _ = writeln!(json, "  \"mode\": \"parity\",");
    let _ = writeln!(
        json,
        "  \"scenario\": {},",
        json_escape(config.scenario.as_str())
    );
    let _ = writeln!(json, "  \"io\": {},", json_escape(config.io.as_str()));
    let _ = writeln!(json, "  \"threads\": {total_threads},");
    let _ = writeln!(json, "  \"fanout_parallel\": {},", config.fanout_parallel);
    let _ = writeln!(json, "  \"warmup\": {},", config.warmup);
    let _ = writeln!(json, "  \"reps\": {},", config.reps);
    let _ = writeln!(json, "  \"images\": {},", inputs.len());
    let _ = writeln!(json, "  \"outputs\": {},", last.outputs);
    let _ = writeln!(json, "  \"failed\": {},", last.failed);
    let _ = writeln!(json, "  \"total_input_mp\": {total_input_mp:.4},");
    let _ = writeln!(json, "  \"output_bytes\": {},", last.output_bytes);
    let _ = writeln!(
        json,
        "  \"peak_managed_bytes\": {},",
        last.peak_managed_bytes
    );
    let _ = writeln!(json, "  \"decoder_requests\": {},", last.decoder_requests);
    let _ = writeln!(json, "  \"resize_executions\": {},", last.resize_executions);
    let _ = writeln!(
        json,
        "  \"shared_intermediate_reuses\": {},",
        last.shared_intermediate_reuses
    );
    let _ = write!(json, "  \"wall_samples_s\": [");
    for (idx, sample) in wall_samples.iter().enumerate() {
        if idx > 0 {
            json.push_str(", ");
        }
        let _ = write!(json, "{sample:.6}");
    }
    let _ = writeln!(json, "],");
    let _ = writeln!(json, "  \"median_wall_s\": {median_wall_s:.6},");
    let _ = writeln!(json, "  \"images_per_s\": {images_per_s:.3},");
    let _ = writeln!(json, "  \"outputs_per_s\": {outputs_per_s:.3},");
    let _ = writeln!(json, "  \"input_mp_per_s\": {mp_per_s:.3},");
    let _ = writeln!(
        json,
        "  \"item_latency_ms\": {{\"p50\": {:.3}, \"p95\": {:.3}, \"p99\": {:.3}, \"max\": {:.3}}},",
        percentile(&all_item_ms, 50.0),
        percentile(&all_item_ms, 95.0),
        percentile(&all_item_ms, 99.0),
        percentile(&all_item_ms, 100.0),
    );
    let _ = writeln!(
        json,
        "  \"stage_median_ms\": {{\"open\": {:.3}, \"decode\": {:.3}, \"transform\": {:.3}, \"encode\": {:.3}}},",
        median(&all_open_ms),
        median(&all_decode_ms),
        median(&all_transform_ms),
        median(&all_encode_ms),
    );
    let _ = writeln!(json, "  \"dimensions\": [");
    for (idx, dim) in last.dims.iter().enumerate() {
        let comma = if idx + 1 == last.dims.len() { "" } else { "," };
        let _ = writeln!(
            json,
            "    {{\"key\": {}, \"width\": {}, \"height\": {}, \"bytes\": {}}}{comma}",
            json_escape(&dim.key),
            dim.width,
            dim.height,
            dim.bytes
        );
    }
    let _ = writeln!(json, "  ]");
    let _ = writeln!(json, "}}");

    print!("{json}");
    if last.failed > 0 {
        return Err(format!("{} batch items failed", last.failed).into());
    }
    Ok(())
}
