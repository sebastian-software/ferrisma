//! Idiomatic DIY Rust image pipeline comparator:
//! `image` + `avif-decode` + `moxcms` + `fast_image_resize` (SIMD Lanczos3,
//! linear-light sRGB LUT mapper) + `webp` + `ravif` + `rayon`.
//!
//! Mirrors `examples/batch_bench.rs` across all four canonical scenarios so
//! Ferrisma can be measured head-to-head against a well-built hand-rolled Rust
//! crate stack (single decode + shared resized intermediates on fan-out).

use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use fast_image_resize::images::Image;
use fast_image_resize::{
    FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, create_srgb_mapper,
};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage};
use moxcms::{ColorProfile, Layout, TransformOptions};
use ravif::{ColorModel, Encoder as AvifEncoder, Img};
use rayon::prelude::*;
use rgb::FromSlice;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    ThumbWebp,
    ThumbAvif,
    ResizeWebp,
    ResponsiveFanout,
}

impl Scenario {
    fn parse(v: &str) -> Result<Self, String> {
        match v {
            "thumb-webp" => Ok(Self::ThumbWebp),
            "thumb-avif" => Ok(Self::ThumbAvif),
            "resize-webp" => Ok(Self::ResizeWebp),
            "responsive-fanout" => Ok(Self::ResponsiveFanout),
            _ => Err(format!("unknown scenario '{v}'")),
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
    fn parse(v: &str) -> Result<Self, String> {
        match v {
            "memory" => Ok(Self::Memory),
            "disk" => Ok(Self::Disk),
            _ => Err(format!("unknown io mode '{v}'")),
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
    reps: usize,
    warmup: usize,
    webp_quality: f32,
    avif_quality: f32,
    avif_speed: u8,
}

impl Config {
    fn parse_args() -> Result<Self, Box<dyn Error>> {
        let mut scenario = None;
        let mut input_dir = None;
        let mut output_dir = None;
        let mut io = IoMode::Memory;
        let mut threads: usize = 0;
        let mut reps: usize = 3;
        let mut warmup: usize = 1;
        let mut webp_quality: f32 = 80.0;
        let mut avif_quality: f32 = 60.0;
        let mut avif_speed: u8 = 6;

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
                "--reps" => reps = next_val(&mut idx, flag)?.parse()?,
                "--warmup" => warmup = next_val(&mut idx, flag)?.parse()?,
                "--webp-quality" => webp_quality = next_val(&mut idx, flag)?.parse()?,
                "--avif-quality" => avif_quality = next_val(&mut idx, flag)?.parse()?,
                "--avif-speed" => avif_speed = next_val(&mut idx, flag)?.parse()?,
                other => return Err(format!("unknown argument '{other}'").into()),
            }
            idx += 1;
        }
        Ok(Self {
            scenario: scenario.ok_or("--scenario is required")?,
            input_dir: input_dir.ok_or("--input-dir is required")?,
            output_dir,
            io,
            threads,
            reps,
            warmup,
            webp_quality,
            avif_quality,
            avif_speed,
        })
    }
}

struct InputEntry {
    name: String,
    stem: String,
    path: PathBuf,
    is_avif: bool,
    bytes: Vec<u8>,
    upright_pixels: u64,
}

#[derive(Clone, Debug)]
struct OutputDim {
    key: String,
    width: u32,
    height: u32,
    bytes: usize,
}

struct ItemOutcome {
    elapsed: Duration,
    dims: Vec<OutputDim>,
}

fn aspect_crop_rect(w: u32, h: u32, aw: u32, ah: u32) -> (u32, u32, u32, u32) {
    let lhs = u64::from(w) * u64::from(ah);
    let rhs = u64::from(h) * u64::from(aw);
    let (crop_w, crop_h) = if lhs > rhs {
        let cw = ((u64::from(h) * u64::from(aw)) / u64::from(ah)).clamp(1, u64::from(w)) as u32;
        (cw, h)
    } else if lhs < rhs {
        let ch = ((u64::from(w) * u64::from(ah)) / u64::from(aw)).clamp(1, u64::from(h)) as u32;
        (w, ch)
    } else {
        (w, h)
    };
    ((w - crop_w) / 2, (h - crop_h) / 2, crop_w, crop_h)
}

fn centered_cover_crop(w: u32, h: u32, dst_w: u32, dst_h: u32) -> (u32, u32, u32, u32) {
    let lhs = u64::from(w) * u64::from(dst_h);
    let rhs = u64::from(h) * u64::from(dst_w);
    let (crop_w, crop_h) = if lhs > rhs {
        let cw = ((f64::from(h) * f64::from(dst_w) / f64::from(dst_h)).round() as u32).clamp(1, w);
        (cw, h)
    } else if lhs < rhs {
        let ch = ((f64::from(w) * f64::from(dst_h) / f64::from(dst_w)).round() as u32).clamp(1, h);
        (w, ch)
    } else {
        (w, h)
    };
    ((w - crop_w) / 2, (h - crop_h) / 2, crop_w, crop_h)
}

fn apply_icc_to_srgb_rgb8(rgb: &mut [u8], icc_bytes: &[u8]) {
    let Ok(src_profile) = ColorProfile::new_from_slice(icc_bytes) else {
        return;
    };
    let dst_profile = ColorProfile::new_srgb();
    if let Ok(transform) = src_profile.create_transform_8bit(
        Layout::Rgb,
        &dst_profile,
        Layout::Rgb,
        TransformOptions::default(),
    ) {
        let mut out = vec![0u8; rgb.len()];
        if transform.transform(rgb, &mut out).is_ok() {
            rgb.copy_from_slice(&out);
        }
    }
}

fn decode_to_upright_srgb_rgb8(bytes: &[u8], is_avif: bool) -> Result<RgbImage, Box<dyn Error>> {
    if is_avif {
        let decoder = avif_decode::Decoder::from_avif(bytes)?;
        let img = decoder.to_image()?;
        let rgb = match img {
            avif_decode::Image::Rgb8(im) => {
                let (buf, w, h) = im.into_contiguous_buf();
                let mut flat = Vec::with_capacity(w * h * 3);
                for px in buf {
                    flat.push(px.r);
                    flat.push(px.g);
                    flat.push(px.b);
                }
                RgbImage::from_raw(w as u32, h as u32, flat)
                    .ok_or("failed to construct RgbImage from avif rgb8")?
            }
            avif_decode::Image::Rgba8(im) => {
                let (buf, w, h) = im.into_contiguous_buf();
                let mut flat = Vec::with_capacity(w * h * 3);
                for px in buf {
                    flat.push(px.r);
                    flat.push(px.g);
                    flat.push(px.b);
                }
                RgbImage::from_raw(w as u32, h as u32, flat)
                    .ok_or("failed to construct RgbImage from avif rgba8")?
            }
            avif_decode::Image::Rgb16(im) => {
                let (buf, w, h) = im.into_contiguous_buf();
                let mut flat = Vec::with_capacity(w * h * 3);
                for px in buf {
                    flat.push((px.r >> 8) as u8);
                    flat.push((px.g >> 8) as u8);
                    flat.push((px.b >> 8) as u8);
                }
                RgbImage::from_raw(w as u32, h as u32, flat)
                    .ok_or("failed to construct RgbImage from avif rgb16")?
            }
            avif_decode::Image::Rgba16(im) => {
                let (buf, w, h) = im.into_contiguous_buf();
                let mut flat = Vec::with_capacity(w * h * 3);
                for px in buf {
                    flat.push((px.r >> 8) as u8);
                    flat.push((px.g >> 8) as u8);
                    flat.push((px.b >> 8) as u8);
                }
                RgbImage::from_raw(w as u32, h as u32, flat)
                    .ok_or("failed to construct RgbImage from avif rgba16")?
            }
            avif_decode::Image::Gray8(im) => {
                let (buf, w, h) = im.into_contiguous_buf();
                let mut flat = Vec::with_capacity(w * h * 3);
                for px in buf {
                    let v = px.value();
                    flat.extend_from_slice(&[v, v, v]);
                }
                RgbImage::from_raw(w as u32, h as u32, flat)
                    .ok_or("failed to construct RgbImage from avif gray8")?
            }
            avif_decode::Image::Gray16(im) => {
                let (buf, w, h) = im.into_contiguous_buf();
                let mut flat = Vec::with_capacity(w * h * 3);
                for px in buf {
                    let v = (px.value() >> 8) as u8;
                    flat.extend_from_slice(&[v, v, v]);
                }
                RgbImage::from_raw(w as u32, h as u32, flat)
                    .ok_or("failed to construct RgbImage from avif gray16")?
            }
        };
        return Ok(rgb);
    }

    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let icc = decoder.icc_profile().ok().flatten();
    let mut dyn_img = DynamicImage::from_decoder(decoder)?;
    if orientation != Orientation::NoTransforms {
        dyn_img.apply_orientation(orientation);
    }
    let mut rgb = dyn_img.into_rgb8();
    if let Some(icc_bytes) = icc {
        apply_icc_to_srgb_rgb8(rgb.as_mut(), &icc_bytes);
    }
    Ok(rgb)
}

fn resize_linear_lanczos3(
    src: &RgbImage,
    crop: Option<(u32, u32, u32, u32)>,
    dst_w: u32,
    dst_h: u32,
) -> Result<RgbImage, Box<dyn Error>> {
    let mapper = create_srgb_mapper();
    let src_view = fast_image_resize::images::ImageRef::new(
        src.width(),
        src.height(),
        src.as_raw(),
        PixelType::U8x3,
    )?;

    // Convert source (or cropped sub-region) to linear 16-bit for true linear-light SIMD Lanczos3.
    let (work_w, work_h, linear_src) = if let Some((x, y, cw, ch)) = crop {
        let mut cropped_buf = vec![0u8; (cw as usize) * (ch as usize) * 3];
        let src_raw = src.as_raw();
        let src_stride = (src.width() as usize) * 3;
        let dst_stride = (cw as usize) * 3;
        for row in 0..(ch as usize) {
            let s_off = ((y as usize) + row) * src_stride + (x as usize) * 3;
            let d_off = row * dst_stride;
            cropped_buf[d_off..d_off + dst_stride]
                .copy_from_slice(&src_raw[s_off..s_off + dst_stride]);
        }
        let crop_ref =
            fast_image_resize::images::ImageRef::new(cw, ch, &cropped_buf, PixelType::U8x3)?;
        let mut lin = Image::new(cw, ch, PixelType::U16x3);
        mapper.forward_map(&crop_ref, &mut lin)?;
        (cw, ch, lin)
    } else {
        let mut lin = Image::new(src.width(), src.height(), PixelType::U16x3);
        mapper.forward_map(&src_view, &mut lin)?;
        (src.width(), src.height(), lin)
    };

    if work_w == dst_w && work_h == dst_h {
        let mut out_srgb = Image::new(dst_w, dst_h, PixelType::U8x3);
        mapper.backward_map(&linear_src, &mut out_srgb)?;
        return Ok(RgbImage::from_raw(dst_w, dst_h, out_srgb.into_vec())
            .ok_or("failed to build RgbImage")?);
    }

    let mut linear_dst = Image::new(dst_w, dst_h, PixelType::U16x3);
    let mut resizer = Resizer::new();
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    resizer.resize(&linear_src, &mut linear_dst, &opts)?;

    let mut out_srgb = Image::new(dst_w, dst_h, PixelType::U8x3);
    mapper.backward_map(&linear_dst, &mut out_srgb)?;
    Ok(RgbImage::from_raw(dst_w, dst_h, out_srgb.into_vec()).ok_or("failed to build RgbImage")?)
}

fn encode_webp(img: &RgbImage, quality: f32) -> Vec<u8> {
    let encoder = webp::Encoder::from_rgb(img.as_raw(), img.width(), img.height());
    encoder.encode(quality).to_vec()
}

fn encode_avif(img: &RgbImage, quality: f32, speed: u8) -> Result<Vec<u8>, Box<dyn Error>> {
    let encoded = AvifEncoder::new()
        .with_speed(speed)
        .with_quality(quality)
        .with_num_threads(Some(1))
        .with_internal_color_model(ColorModel::YCbCr)
        .encode_rgb(Img::new(
            img.as_raw().as_rgb(),
            img.width() as usize,
            img.height() as usize,
        ))?;
    Ok(encoded.avif_file)
}

fn write_if_needed(
    out_dir: Option<&Path>,
    key: &str,
    data: &[u8],
    write_outputs: bool,
) -> Result<(), Box<dyn Error>> {
    if write_outputs && let Some(dir) = out_dir {
        fs::write(dir.join(key), data)?;
    }
    Ok(())
}

fn process_entry(
    entry: &InputEntry,
    cfg: &Config,
    write_outputs: bool,
) -> Result<ItemOutcome, Box<dyn Error>> {
    let started = Instant::now();
    let owned_bytes;
    let raw = if cfg.io == IoMode::Disk {
        owned_bytes = fs::read(&entry.path)?;
        owned_bytes.as_slice()
    } else {
        entry.bytes.as_slice()
    };

    let src = decode_to_upright_srgb_rgb8(raw, entry.is_avif)?;
    let (w, h) = src.dimensions();
    let mut dims = Vec::new();

    match cfg.scenario {
        Scenario::ThumbWebp | Scenario::ThumbAvif => {
            let rect = centered_cover_crop(w, h, 400, 400);
            let resized = resize_linear_lanczos3(&src, Some(rect), 400, 400)?;
            if cfg.scenario == Scenario::ThumbWebp {
                let bytes = encode_webp(&resized, cfg.webp_quality);
                let key = format!("{}.webp", entry.stem);
                write_if_needed(cfg.output_dir.as_deref(), &key, &bytes, write_outputs)?;
                dims.push(OutputDim {
                    key,
                    width: 400,
                    height: 400,
                    bytes: bytes.len(),
                });
            } else {
                let bytes = encode_avif(&resized, cfg.avif_quality, cfg.avif_speed)?;
                let key = format!("{}.avif", entry.stem);
                write_if_needed(cfg.output_dir.as_deref(), &key, &bytes, write_outputs)?;
                dims.push(OutputDim {
                    key,
                    width: 400,
                    height: 400,
                    bytes: bytes.len(),
                });
            }
        }
        Scenario::ResizeWebp => {
            let (dst_w, dst_h, resized) = if w > 1200 {
                let dw = 1200u32;
                let dh = ((f64::from(h) * 1200.0 / f64::from(w)).round() as u32).max(1);
                (dw, dh, resize_linear_lanczos3(&src, None, dw, dh)?)
            } else {
                (w, h, src)
            };
            let bytes = encode_webp(&resized, cfg.webp_quality);
            let key = format!("{}.webp", entry.stem);
            write_if_needed(cfg.output_dir.as_deref(), &key, &bytes, write_outputs)?;
            dims.push(OutputDim {
                key,
                width: dst_w,
                height: dst_h,
                bytes: bytes.len(),
            });
        }
        Scenario::ResponsiveFanout => {
            let variants: [(&str, u32, u32, &[u32]); 2] = [
                ("16x9", 16, 9, &[480, 960, 1440]),
                ("4x3", 4, 3, &[320, 640]),
            ];
            for (tag, aw, ah, widths) in variants {
                let rect = aspect_crop_rect(w, h, aw, ah);
                for &dst_w in widths {
                    let dst_h = ((f64::from(rect.3) * f64::from(dst_w) / f64::from(rect.2)).round()
                        as u32)
                        .max(1);
                    let resized = resize_linear_lanczos3(&src, Some(rect), dst_w, dst_h)?;
                    let webp_bytes = encode_webp(&resized, cfg.webp_quality);
                    let webp_key = format!("{}_{}_{}.webp", entry.stem, tag, dst_w);
                    write_if_needed(
                        cfg.output_dir.as_deref(),
                        &webp_key,
                        &webp_bytes,
                        write_outputs,
                    )?;
                    dims.push(OutputDim {
                        key: webp_key,
                        width: dst_w,
                        height: dst_h,
                        bytes: webp_bytes.len(),
                    });

                    let avif_bytes = encode_avif(&resized, cfg.avif_quality, cfg.avif_speed)?;
                    let avif_key = format!("{}_{}_{}.avif", entry.stem, tag, dst_w);
                    write_if_needed(
                        cfg.output_dir.as_deref(),
                        &avif_key,
                        &avif_bytes,
                        write_outputs,
                    )?;
                    dims.push(OutputDim {
                        key: avif_key,
                        width: dst_w,
                        height: dst_h,
                        bytes: avif_bytes.len(),
                    });
                }
            }
        }
    }

    Ok(ItemOutcome {
        elapsed: started.elapsed(),
        dims,
    })
}

fn load_inputs(dir: &Path) -> Result<Vec<InputEntry>, Box<dyn Error>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(ext.as_str(), "jpg" | "jpeg" | "webp" | "avif") {
            paths.push((path, ext == "avif"));
        }
    }
    paths.sort_by(|a, b| a.0.cmp(&b.0));
    if paths.is_empty() {
        return Err(format!("no supported images found in {}", dir.display()).into());
    }
    let mut entries = Vec::with_capacity(paths.len());
    for (path, is_avif) in paths {
        let bytes = fs::read(&path)?;
        let img = decode_to_upright_srgb_rgb8(&bytes, is_avif)?;
        let (w, h) = img.dimensions();
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        entries.push(InputEntry {
            name,
            stem,
            path,
            is_avif,
            bytes,
            upright_pixels: u64::from(w) * u64::from(h),
        });
    }
    Ok(entries)
}

fn percentile_ms(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let rank = ((p / 100.0) * sorted.len() as f64).ceil().max(1.0) as usize;
    sorted[(rank - 1).min(sorted.len() - 1)]
}

fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            _ => out.push(ch),
        }
    }
    out
}

fn main() -> Result<(), Box<dyn Error>> {
    let cfg = Config::parse_args()?;
    let threads = if cfg.threads > 0 {
        cfg.threads
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()?;

    let entries = load_inputs(&cfg.input_dir)?;
    let total_input_mp: f64 =
        entries.iter().map(|e| e.upright_pixels as f64).sum::<f64>() / 1_000_000.0;

    struct PassResult {
        wall_s: f64,
        failed: usize,
        item_ms: Vec<f64>,
        dims: Vec<OutputDim>,
    }

    let run_pass = |write_outputs: bool| -> Result<PassResult, Box<dyn Error>> {
        if write_outputs && let Some(dir) = cfg.output_dir.as_deref() {
            fs::create_dir_all(dir)?;
        }
        let failed = AtomicUsize::new(0);
        let started = Instant::now();
        let outcomes: Vec<Option<ItemOutcome>> = pool.install(|| {
            entries
                .par_iter()
                .map(|entry| match process_entry(entry, &cfg, write_outputs) {
                    Ok(res) => Some(res),
                    Err(err) => {
                        failed.fetch_add(1, Ordering::Relaxed);
                        eprintln!("rust-diy failed on {}: {err}", entry.name);
                        None
                    }
                })
                .collect()
        });
        let wall_s = started.elapsed().as_secs_f64();
        let mut item_ms = Vec::new();
        let mut dims = Vec::new();
        for o in outcomes.into_iter().flatten() {
            item_ms.push(o.elapsed.as_secs_f64() * 1000.0);
            dims.extend(o.dims);
        }
        Ok(PassResult {
            wall_s,
            failed: failed.load(Ordering::Relaxed),
            item_ms,
            dims,
        })
    };

    for _ in 0..cfg.warmup {
        let _ = run_pass(cfg.io == IoMode::Disk)?;
    }

    let mut wall_samples = Vec::with_capacity(cfg.reps);
    let mut all_item_ms = Vec::new();
    let mut last_failed = 0usize;
    let mut last_dims = Vec::new();

    for rep in 0..cfg.reps {
        let is_last = rep + 1 == cfg.reps;
        let write_outputs = cfg.io == IoMode::Disk || (is_last && cfg.output_dir.is_some());
        let pass = run_pass(write_outputs)?;
        wall_samples.push(pass.wall_s);
        all_item_ms.extend(pass.item_ms);
        last_failed = pass.failed;
        last_dims = pass.dims;
    }

    let median_wall_s = median(&wall_samples);
    let output_bytes: usize = last_dims.iter().map(|d| d.bytes).sum();
    let outputs = last_dims.len();

    let mut json = String::new();
    writeln!(json, "{{")?;
    writeln!(json, "  \"tool\": \"rust-diy\",")?;
    writeln!(json, "  \"version\": \"image-0.25+fir-5.1\",")?;
    writeln!(json, "  \"mode\": \"parity\",")?;
    writeln!(json, "  \"scenario\": \"{}\",", cfg.scenario.as_str())?;
    writeln!(json, "  \"io\": \"{}\",", cfg.io.as_str())?;
    writeln!(json, "  \"threads\": {threads},")?;
    writeln!(json, "  \"warmup\": {},", cfg.warmup)?;
    writeln!(json, "  \"reps\": {},", cfg.reps)?;
    writeln!(json, "  \"images\": {},", entries.len())?;
    writeln!(json, "  \"outputs\": {outputs},")?;
    writeln!(json, "  \"failed\": {last_failed},")?;
    writeln!(json, "  \"total_input_mp\": {:.4},", total_input_mp)?;
    writeln!(json, "  \"output_bytes\": {output_bytes},")?;
    let samples_str: Vec<String> = wall_samples.iter().map(|s| format!("{s:.6}")).collect();
    writeln!(json, "  \"wall_samples_s\": [{}],", samples_str.join(", "))?;
    writeln!(json, "  \"median_wall_s\": {:.6},", median_wall_s)?;
    writeln!(
        json,
        "  \"images_per_s\": {:.3},",
        entries.len() as f64 / median_wall_s
    )?;
    writeln!(
        json,
        "  \"outputs_per_s\": {:.3},",
        outputs as f64 / median_wall_s
    )?;
    writeln!(
        json,
        "  \"input_mp_per_s\": {:.3},",
        total_input_mp / median_wall_s
    )?;
    writeln!(json, "  \"item_latency_ms\": {{")?;
    writeln!(
        json,
        "    \"p50\": {:.3},",
        percentile_ms(&all_item_ms, 50.0)
    )?;
    writeln!(
        json,
        "    \"p95\": {:.3},",
        percentile_ms(&all_item_ms, 95.0)
    )?;
    writeln!(
        json,
        "    \"p99\": {:.3},",
        percentile_ms(&all_item_ms, 99.0)
    )?;
    writeln!(
        json,
        "    \"max\": {:.3}",
        percentile_ms(&all_item_ms, 100.0)
    )?;
    writeln!(json, "  }},")?;
    writeln!(json, "  \"dimensions\": [")?;
    for (idx, d) in last_dims.iter().enumerate() {
        let comma = if idx + 1 < last_dims.len() { "," } else { "" };
        writeln!(
            json,
            "    {{\"key\": \"{}\", \"width\": {}, \"height\": {}, \"bytes\": {}}}{comma}",
            escape_json(&d.key),
            d.width,
            d.height,
            d.bytes
        )?;
    }
    writeln!(json, "  ]")?;
    writeln!(json, "}}")?;
    print!("{json}");
    if last_failed > 0 {
        std::process::exit(1);
    }
    Ok(())
}
