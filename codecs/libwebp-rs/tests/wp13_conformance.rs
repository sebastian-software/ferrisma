//! WP13 pure-Rust end-to-end encoder conformance tests (replacing
//! `abi/tests/wp13_tools.rs`).
//!
//! Calls `ferrisma-libwebp` directly (no C ABI) and verifies against the
//! upstream C oracle's `cwebp`:
//! - All three `test_cwebp.sh` option sets (`default`, `lossless`,
//!   `mt_noalpha_q30_m6` = `-mt -noalpha -q 30 -m 6 -sharp_yuv -af`) on every
//!   test-data file that the oracle's `cwebp` reads (including PNG/TIFF when
//!   the host oracle supports them, decoded once to exact PNM fixtures so Rust
//!   sees the identical RGB/RGBA samples), both with the built-in CPU query
//!   and with `disable_cpu_query()` (`-noasm`): every run must succeed with
//!   non-empty output, and Rust SIMD, Rust `-noasm`, C default, and C `-noasm`
//!   must all be byte-for-byte identical.
//! - The 38-entry `cwebp` option matrix on all oracle-readable inputs up to
//!   1 MB using the exact original index rotation, comparing exit status,
//!   `WebPAuxStats` and distortion reports (with the documented `-alpha_method 0`
//!   uninitialized-alpha exception), and encoded WebP bytes bit-for-bit
//!   against the C oracle's `cwebp`.
//! - Unconditional verification that the Rust build's `simd` feature matches
//!   the oracle variant (`oracle.simd()`), plus `LIBWEBP_SIMD_LEVEL` validation
//!   (replacing `the_cwebp_builds_follow_the_oracle_variant`).

#[path = "support/conformance.rs"]
mod conformance;
#[path = "support/oracle.rs"]
mod oracle;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use conformance::{CpuQueryGuard, read_picture};
use oracle::Oracle;
use webp::enc::config_enc::{webp_config_lossless_preset, webp_validate_config};
use webp::enc::picture_csp_enc::webp_picture_has_transparency;
use webp::enc::picture_psnr_enc::webp_picture_distortion;
use webp::enc::picture_rescale_enc::{webp_picture_copy, webp_picture_crop, webp_picture_rescale};
use webp::enc::picture_tools_enc::webp_blend_alpha;
use webp::enc::webp_enc::webp_encode;
use webp::webp::decode::{WebPBitstreamFeatures, webp_get_features};
use webp::webp::encode::{
    WebPAuxStats, WebPConfig, WebPImageHint, WebPPicture, WebPPreset, webp_config_init,
    webp_config_preset, webp_picture_init,
};

/// The test-data files that the oracle's `cwebp` reads, sorted, matching
/// `cwebp_inputs` in `tools/oracle_baseline.py` and the former `wp13_tools.rs`.
fn cwebp_inputs(cwebp: &Path, include_large: bool) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(oracle::test_data())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| !name.ends_with(".sh") && !name.ends_with(".md5") && !name.ends_with(".txt"))
        .filter(|name| {
            include_large || (name != "bryce.webp" && name != "lossless_big_random_alpha.webp")
        })
        .collect();
    names.sort();
    names
        .into_iter()
        .filter(|name| {
            Command::new(cwebp)
                .args(["-quiet", "-o", "/dev/null"])
                .arg(oracle::test_data().join(name))
                .output()
                .unwrap()
                .status
                .success()
        })
        .collect()
}

/// Resolves an oracle-readable input file to a path readable by `read_picture`
/// (`.webp`, `.pam`, `.ppm`, `.pgm`). For host-supported formats like `.png`
/// or `.tiff`, decodes once via the oracle's `cwebp -lossless -exact -z 0` +
/// `dwebp` into a P6 PPM (opaque) or P7 PAM (alpha) so Rust's `read_pnm`
/// imports the exact same RGB/RGBA pixels as `imageio`.
struct FixtureCache {
    cwebp: PathBuf,
    dwebp: PathBuf,
    dir: PathBuf,
    cache: BTreeMap<String, PathBuf>,
}

impl FixtureCache {
    fn new(oracle: &Oracle, dir: PathBuf) -> Self {
        Self {
            cwebp: oracle.tool("cwebp"),
            dwebp: oracle.tool("dwebp"),
            dir,
            cache: BTreeMap::new(),
        }
    }

    fn resolve(&mut self, name: &str, original: &Path) -> PathBuf {
        if name.ends_with(".webp")
            || name.ends_with(".pam")
            || name.ends_with(".ppm")
            || name.ends_with(".pgm")
        {
            return original.to_path_buf();
        }
        if let Some(cached) = self.cache.get(name) {
            return cached.clone();
        }
        let tmp_webp = self.dir.join(format!("{name}.fixture.webp"));
        let enc_out = Command::new(&self.cwebp)
            .args(["-quiet", "-lossless", "-exact", "-z", "0"])
            .arg(original)
            .arg("-o")
            .arg(&tmp_webp)
            .output()
            .expect("oracle cwebp decodes PNG/TIFF fixture");
        assert!(
            enc_out.status.success(),
            "failed to convert {name} via oracle cwebp: {}",
            String::from_utf8_lossy(&enc_out.stderr)
        );
        let webp_bytes = std::fs::read(&tmp_webp).unwrap();
        let mut features = WebPBitstreamFeatures::default();
        webp_get_features(&webp_bytes, &mut features).expect("lossless fixture valid");
        let (flag, ext) = if features.has_alpha != 0 {
            ("-pam", "pam")
        } else {
            ("-ppm", "ppm")
        };
        let pnm_path = self.dir.join(format!("{name}.fixture.{ext}"));
        let dec_out = Command::new(&self.dwebp)
            .arg(&tmp_webp)
            .arg(flag)
            .arg("-o")
            .arg(&pnm_path)
            .output()
            .expect("oracle dwebp writes PNM fixture");
        assert!(
            dec_out.status.success(),
            "failed to write PNM fixture for {name}: {}",
            String::from_utf8_lossy(&dec_out.stderr)
        );
        let _ = std::fs::remove_file(&tmp_webp);
        self.cache.insert(name.to_owned(), pnm_path.clone());
        pnm_path
    }
}

/// A fresh scratch directory per process inside the oracle's variant directory.
fn scratch(oracle: &Oracle, name: &str) -> PathBuf {
    let dir = oracle
        .directory()
        .join("wp13-conformance")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Parsed `cwebp` options for pure-Rust replay.
#[derive(Default)]
struct CwebpOpts {
    config: WebPConfig,
    keep_alpha: bool,
    blend_alpha: Option<u32>,
    crop: Option<(i32, i32, i32, i32)>,
    resize: Option<(i32, i32)>,
    noasm: bool,
    print_distortion: Option<i32>,
    short_output: bool,
    quiet: bool,
    dump_file: bool,
}

impl CwebpOpts {
    fn from_args(args: &[&str]) -> Self {
        let mut opts = Self {
            config: WebPConfig::default(),
            keep_alpha: true,
            blend_alpha: None,
            crop: None,
            resize: None,
            noasm: false,
            print_distortion: None,
            short_output: false,
            quiet: false,
            dump_file: false,
        };
        assert!(webp_config_init(&mut opts.config));
        let mut lossless_preset: Option<i32> = None;
        let mut disable_lossless_preset = false;
        let mut i = 0;
        while i < args.len() {
            match args[i] {
                "-q" => {
                    opts.config.quality = args[i + 1].parse().unwrap();
                    disable_lossless_preset = true;
                    i += 2;
                }
                "-m" => {
                    opts.config.method = args[i + 1].parse().unwrap();
                    disable_lossless_preset = true;
                    i += 2;
                }
                "-z" => {
                    lossless_preset = Some(args[i + 1].parse().unwrap());
                    i += 2;
                }
                "-preset" => {
                    let preset = match args[i + 1] {
                        "default" => WebPPreset::WEBP_PRESET_DEFAULT,
                        "photo" => WebPPreset::WEBP_PRESET_PHOTO,
                        "picture" => WebPPreset::WEBP_PRESET_PICTURE,
                        "drawing" => WebPPreset::WEBP_PRESET_DRAWING,
                        "icon" => WebPPreset::WEBP_PRESET_ICON,
                        "text" => WebPPreset::WEBP_PRESET_TEXT,
                        other => panic!("unknown preset {other}"),
                    };
                    let quality = opts.config.quality;
                    assert!(webp_config_preset(&mut opts.config, preset, quality));
                    i += 2;
                }
                "-lossless" => {
                    opts.config.lossless = 1;
                    i += 1;
                }
                "-near_lossless" => {
                    opts.config.near_lossless = args[i + 1].parse().unwrap();
                    opts.config.lossless = 1;
                    i += 2;
                }
                "-exact" => {
                    opts.config.exact = 1;
                    i += 1;
                }
                "-alpha_q" => {
                    opts.config.alpha_quality = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-alpha_method" => {
                    opts.config.alpha_compression = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-alpha_filter" => {
                    opts.config.alpha_filtering = match args[i + 1] {
                        "none" => 0,
                        "fast" => 1,
                        "best" => 2,
                        other => panic!("unknown alpha_filter {other}"),
                    };
                    i += 2;
                }
                "-noalpha" => {
                    opts.keep_alpha = false;
                    i += 1;
                }
                "-size" => {
                    opts.config.target_size = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-psnr" => {
                    opts.config.target_psnr = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-pass" => {
                    opts.config.pass = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-qrange" => {
                    opts.config.qmin = args[i + 1].parse::<i32>().unwrap().max(0);
                    opts.config.qmax = args[i + 2].parse::<i32>().unwrap().min(100);
                    i += 3;
                }
                "-segments" => {
                    opts.config.segments = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-partition_limit" => {
                    opts.config.partition_limit = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-sns" => {
                    opts.config.sns_strength = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-f" => {
                    opts.config.filter_strength = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-sharpness" => {
                    opts.config.filter_sharpness = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-strong" => {
                    opts.config.filter_type = 1;
                    i += 1;
                }
                "-nostrong" => {
                    opts.config.filter_type = 0;
                    i += 1;
                }
                "-af" => {
                    opts.config.autofilter = 1;
                    i += 1;
                }
                "-sharp_yuv" => {
                    opts.config.use_sharp_yuv = 1;
                    i += 1;
                }
                "-pre" => {
                    opts.config.preprocessing = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-jpeg_like" => {
                    opts.config.emulate_jpeg_size = 1;
                    i += 1;
                }
                "-low_memory" => {
                    opts.config.low_memory = 1;
                    i += 1;
                }
                "-mt" => {
                    opts.config.thread_level += 1;
                    i += 1;
                }
                "-resize" => {
                    opts.resize =
                        Some((args[i + 1].parse().unwrap(), args[i + 2].parse().unwrap()));
                    i += 3;
                }
                "-crop" => {
                    opts.crop = Some((
                        args[i + 1].parse().unwrap(),
                        args[i + 2].parse().unwrap(),
                        args[i + 3].parse().unwrap(),
                        args[i + 4].parse().unwrap(),
                    ));
                    i += 5;
                }
                "-blend_alpha" => {
                    let raw = args[i + 1].trim_start_matches("0x");
                    opts.blend_alpha = Some(u32::from_str_radix(raw, 16).unwrap() & 0x00ff_ffff);
                    i += 2;
                }
                "-hint" => {
                    opts.config.image_hint = match args[i + 1] {
                        "photo" => WebPImageHint::WEBP_HINT_PHOTO,
                        "picture" => WebPImageHint::WEBP_HINT_PICTURE,
                        "graph" => WebPImageHint::WEBP_HINT_GRAPH,
                        other => panic!("unknown hint {other}"),
                    };
                    i += 2;
                }
                "-print_psnr" => {
                    opts.config.show_compressed = 1;
                    opts.print_distortion = Some(0);
                    i += 1;
                }
                "-print_ssim" => {
                    opts.config.show_compressed = 1;
                    opts.print_distortion = Some(1);
                    i += 1;
                }
                "-print_lsim" => {
                    opts.config.show_compressed = 1;
                    opts.print_distortion = Some(2);
                    i += 1;
                }
                "-short" => {
                    opts.short_output = true;
                    i += 1;
                }
                "-quiet" => {
                    opts.quiet = true;
                    i += 1;
                }
                "-d" => {
                    opts.config.show_compressed = 1;
                    opts.dump_file = true;
                    i += 2;
                }
                "-noasm" => {
                    opts.noasm = true;
                    i += 1;
                }
                other => panic!("unhandled cwebp option {other}"),
            }
        }
        if let Some(level) = lossless_preset
            && !disable_lossless_preset
        {
            assert!(webp_config_lossless_preset(&mut opts.config, level));
        }
        if (opts.config.target_size > 0 || opts.config.target_psnr > 0.0) && opts.config.pass == 1 {
            opts.config.pass = 6;
        }
        opts
    }
}

/// Formats `PrintByteCount` matching `examples/cwebp.c`.
fn fmt_byte_count(
    out: &mut String,
    bytes: &[i32; 4],
    total_size: i32,
    totals: Option<&mut [i32; 4]>,
) {
    let mut total = 0i32;
    let mut totals = totals;
    for (s, &b) in bytes.iter().enumerate() {
        write!(out, "| {b:7} ").unwrap();
        total += b;
        if let Some(t) = totals.as_deref_mut() {
            t[s] += b;
        }
    }
    let pct = 100.0_f32 * total as f32 / total_size as f32;
    writeln!(out, "| {total:7}  ({pct:.1}%)").unwrap();
}

/// Formats `PrintPercents` matching `examples/cwebp.c`.
fn fmt_percents(out: &mut String, counts: &[i32; 4]) {
    let total: i32 = counts.iter().sum();
    for &c in counts {
        let pct = (100.0_f64 * f64::from(c) / f64::from(total) + 0.5) as i32;
        write!(out, "|     {pct:3}%").unwrap();
    }
    writeln!(out, "| {total:7}").unwrap();
}

/// Formats `PrintValues` matching `examples/cwebp.c`.
fn fmt_values(out: &mut String, values: &[i32; 4]) {
    for &v in values {
        write!(out, "| {v:7} ").unwrap();
    }
    writeln!(out, "|").unwrap();
}

/// Formats `PrintFullLosslessInfo` matching `examples/cwebp.c`.
fn fmt_full_lossless_info(out: &mut String, stats: &WebPAuxStats, description: &str) {
    writeln!(
        out,
        "Lossless-{description} compressed size: {} bytes",
        stats.lossless_size
    )
    .unwrap();
    writeln!(
        out,
        "  * Header size: {} bytes, image data size: {}",
        stats.lossless_hdr_size, stats.lossless_data_size
    )
    .unwrap();
    if stats.lossless_features != 0 {
        write!(out, "  * Lossless features used:").unwrap();
        if stats.lossless_features & 1 != 0 {
            write!(out, " PREDICTION").unwrap();
        }
        if stats.lossless_features & 2 != 0 {
            write!(out, " CROSS-COLOR-TRANSFORM").unwrap();
        }
        if stats.lossless_features & 4 != 0 {
            write!(out, " SUBTRACT-GREEN").unwrap();
        }
        if stats.lossless_features & 8 != 0 {
            write!(out, " PALETTE").unwrap();
        }
        writeln!(out).unwrap();
    }
    write!(
        out,
        "  * Precision Bits: histogram={}",
        stats.histogram_bits
    )
    .unwrap();
    if stats.lossless_features & 1 != 0 {
        write!(out, " prediction={}", stats.transform_bits).unwrap();
    }
    if stats.lossless_features & 2 != 0 {
        write!(out, " cross-color={}", stats.cross_color_transform_bits).unwrap();
    }
    writeln!(out, " cache={}", stats.cache_bits).unwrap();
    if stats.palette_size > 0 {
        writeln!(out, "  * Palette size:   {}", stats.palette_size).unwrap();
    }
}

/// Formats `PrintExtraInfoLossless` matching `examples/cwebp.c`.
fn fmt_extra_info_lossless(
    out: &mut String,
    width: i32,
    height: i32,
    stats: &WebPAuxStats,
    short_output: bool,
    file_name: &str,
) {
    if short_output {
        writeln!(out, "{:7} {:.2}", stats.coded_size, stats.psnr[3]).unwrap();
    } else {
        let bpp = 8.0_f32 * stats.coded_size as f32 / width as f32 / height as f32;
        writeln!(out, "File:      {file_name}").unwrap();
        writeln!(out, "Dimension: {width} x {height}").unwrap();
        writeln!(out, "Output:    {} bytes ({bpp:.2} bpp)", stats.coded_size).unwrap();
        fmt_full_lossless_info(out, stats, "ARGB");
    }
}

/// Formats `PrintExtraInfoLossy` matching `examples/cwebp.c`.
fn fmt_extra_info_lossy(
    out: &mut String,
    width: i32,
    height: i32,
    stats: &WebPAuxStats,
    short_output: bool,
    full_details: bool,
    file_name: &str,
) {
    if short_output {
        writeln!(out, "{:7} {:.2}", stats.coded_size, stats.psnr[3]).unwrap();
        return;
    }
    let num_i4 = stats.block_count[0];
    let num_i16 = stats.block_count[1];
    let num_skip = stats.block_count[2];
    let total = num_i4 + num_i16;
    let alpha_suffix = if stats.alpha_data_size != 0 {
        " (with alpha)"
    } else {
        ""
    };
    let bpp = 8.0_f32 * stats.coded_size as f32 / width as f32 / height as f32;
    writeln!(out, "File:      {file_name}").unwrap();
    writeln!(out, "Dimension: {width} x {height}{alpha_suffix}").unwrap();
    writeln!(
        out,
        "Output:    {} bytes Y-U-V-All-PSNR {:.2} {:.2} {:.2}   {:.2} dB\n           ({bpp:.2} bpp)",
        stats.coded_size, stats.psnr[0], stats.psnr[1], stats.psnr[2], stats.psnr[3]
    )
    .unwrap();
    if total > 0 {
        let mut totals = [0i32; 4];
        writeln!(
            out,
            "block count:  intra4:     {:6}  ({:.2}%)\n              intra16:    {:6}  ({:.2}%)\n              skipped:    {:6}  ({:.2}%)",
            num_i4,
            100.0_f32 * num_i4 as f32 / total as f32,
            num_i16,
            100.0_f32 * num_i16 as f32 / total as f32,
            num_skip,
            100.0_f32 * num_skip as f32 / total as f32,
        )
        .unwrap();
        writeln!(
            out,
            "bytes used:  header:         {:6}  ({:.1}%)\n             mode-partition: {:6}  ({:.1}%)",
            stats.header_bytes[0],
            100.0_f32 * stats.header_bytes[0] as f32 / stats.coded_size as f32,
            stats.header_bytes[1],
            100.0_f32 * stats.header_bytes[1] as f32 / stats.coded_size as f32,
        )
        .unwrap();
        if stats.alpha_data_size > 0 {
            writeln!(
                out,
                "             transparency:   {:6} ({:.1} dB)",
                stats.alpha_data_size, stats.psnr[4]
            )
            .unwrap();
        }
        writeln!(
            out,
            " Residuals bytes  |segment 1|segment 2|segment 3|segment 4|  total"
        )
        .unwrap();
        if full_details {
            write!(out, "  intra4-coeffs:  ").unwrap();
            fmt_byte_count(
                out,
                &stats.residual_bytes[0],
                stats.coded_size,
                Some(&mut totals),
            );
            write!(out, " intra16-coeffs:  ").unwrap();
            fmt_byte_count(
                out,
                &stats.residual_bytes[1],
                stats.coded_size,
                Some(&mut totals),
            );
            write!(out, "  chroma coeffs:  ").unwrap();
            fmt_byte_count(
                out,
                &stats.residual_bytes[2],
                stats.coded_size,
                Some(&mut totals),
            );
        }
        write!(out, "    macroblocks:  ").unwrap();
        fmt_percents(out, &stats.segment_size);
        write!(out, "      quantizer:  ").unwrap();
        fmt_values(out, &stats.segment_quant);
        write!(out, "   filter level:  ").unwrap();
        fmt_values(out, &stats.segment_level);
        if full_details {
            writeln!(
                out,
                "------------------+---------+---------+---------+---------+-----------------"
            )
            .unwrap();
            write!(out, " segments total:  ").unwrap();
            fmt_byte_count(out, &totals, stats.coded_size, None);
        }
    }
    if stats.lossless_size > 0 {
        fmt_full_lossless_info(out, stats, "alpha");
    }
}

/// Encodes `pixel_path` through `ferrisma-libwebp` matching `examples/cwebp.c`,
/// returning `(encoded_bytes, formatted_stderr_report, exit_code)`.
fn rust_cwebp(
    pixel_path: &Path,
    display_path: &str,
    args: &[&str],
    force_noasm: bool,
) -> (Vec<u8>, String, i32) {
    let opts = CwebpOpts::from_args(args);
    let _guard = if force_noasm || opts.noasm {
        CpuQueryGuard::disabled()
    } else {
        CpuQueryGuard::builtin()
    };
    let mut stderr = String::new();
    if !webp_validate_config(&opts.config) {
        writeln!(stderr, "Error! Invalid configuration.").unwrap();
        return (Vec::new(), stderr, 1);
    }

    let mut stats = WebPAuxStats::default();
    let out = Rc::new(RefCell::new(Vec::new()));
    let mut picture = WebPPicture::default();
    if !webp_picture_init(&mut picture) {
        return (Vec::new(), stderr, 1);
    }
    let has_resize = opts.resize.is_some_and(|(w, h)| (w | h) > 0);
    picture.use_argb = i32::from(
        opts.config.lossless != 0
            || opts.config.use_sharp_yuv != 0
            || opts.config.preprocessing > 0
            || opts.crop.is_some()
            || has_resize,
    );
    if !read_picture(pixel_path, &mut picture, opts.keep_alpha, None) {
        return (Vec::new(), stderr, 1);
    }
    if let Some(bg) = opts.blend_alpha {
        webp_blend_alpha(&mut picture, bg);
    }

    if !opts.short_output && !opts.quiet {
        writeln!(stderr, "Saving file 'OUT'").unwrap();
    }

    if let Some((x, y, w, h)) = opts.crop
        && !webp_picture_crop(&mut picture, x, y, w, h)
    {
        writeln!(stderr, "Error! Cannot crop picture").unwrap();
        return (Vec::new(), stderr, 1);
    }
    if let Some((rw, rh)) = opts.resize
        && (rw | rh) > 0
    {
        if opts.config.exact != 0 {
            let mut no_alpha = WebPPicture::default();
            if webp_picture_copy(&picture, &mut no_alpha).is_err() {
                writeln!(stderr, "Error! Cannot copy temporary picture").unwrap();
                return (Vec::new(), stderr, 1);
            }
            let n_plane = no_alpha.argb.unwrap();
            let stride = no_alpha.argb_stride as usize;
            let buf = no_alpha.argb_storage.region_mut(n_plane.region).unwrap();
            for y in 0..no_alpha.height as usize {
                for x in 0..no_alpha.width as usize {
                    buf[n_plane.offset + y * stride + x] |= 0xff00_0000;
                }
            }
            if webp_picture_rescale(&mut no_alpha, rw, rh).is_err() {
                writeln!(stderr, "Error! Cannot resize temporary picture").unwrap();
                return (Vec::new(), stderr, 1);
            }
            if webp_picture_rescale(&mut picture, rw, rh).is_err() {
                writeln!(stderr, "Error! Cannot resize picture").unwrap();
                return (Vec::new(), stderr, 1);
            }
            let p_plane = picture.argb.unwrap();
            let p_stride = picture.argb_stride as usize;
            let n_plane = no_alpha.argb.unwrap();
            let n_stride = no_alpha.argb_stride as usize;
            let p_buf = picture.argb_storage.region_mut(p_plane.region).unwrap();
            let n_buf = no_alpha.argb_storage.region(n_plane.region).unwrap();
            for y in 0..picture.height as usize {
                for x in 0..picture.width as usize {
                    let a = p_buf[p_plane.offset + y * p_stride + x] & 0xff00_0000;
                    let rgb = n_buf[n_plane.offset + y * n_stride + x] & 0x00ff_ffff;
                    p_buf[p_plane.offset + y * p_stride + x] = a | rgb;
                }
            }
        } else if webp_picture_rescale(&mut picture, rw, rh).is_err() {
            writeln!(stderr, "Error! Cannot resize picture").unwrap();
            return (Vec::new(), stderr, 1);
        }
    }

    let mut original = WebPPicture::default();
    if opts.print_distortion.is_some()
        && opts.config.lossless == 0
        && webp_picture_copy(&picture, &mut original).is_err()
    {
        writeln!(stderr, "Error! Cannot copy temporary picture").unwrap();
        return (Vec::new(), stderr, 1);
    }

    {
        let out_ref = Rc::clone(&out);
        picture.writer = Some(Box::new(move |data: &[u8]| {
            out_ref.borrow_mut().extend_from_slice(data);
            true
        }));
        if !opts.quiet {
            picture.stats = Some(&mut stats);
        }
        if !webp_encode(&opts.config, &mut picture) {
            writeln!(stderr, "Error! Cannot encode picture as WebP").unwrap();
            return (Vec::new(), stderr, 1);
        }
        picture.writer = None;
        picture.stats = None;
    }

    if opts.dump_file && picture.use_argb != 0 {
        writeln!(
            stderr,
            "Warning: can't dump file (-d option) in lossless mode."
        )
        .unwrap();
    }

    let bytes = out.borrow().clone();
    let width = picture.width;
    let height = picture.height;

    let distortion_values = opts.print_distortion.map(|metric| {
        let mut values = [0.0f32; 5];
        let ok = if opts.config.lossless == 0 {
            webp_picture_distortion(&picture, &original, metric, &mut values)
        } else if opts.config.near_lossless == 100 {
            webp_picture_distortion(&picture, &picture, metric, &mut values)
        } else {
            let mut decoded = WebPPicture::default();
            assert!(webp_picture_init(&mut decoded));
            decoded.use_argb = 1;
            let keep = webp_picture_has_transparency(&picture);
            assert!(conformance::read_webp(&bytes, &mut decoded, keep, None));
            webp_picture_distortion(&decoded, &picture, metric, &mut values)
        };
        assert!(ok, "WebPPictureDistortion failed");
        (metric, values)
    });

    drop(picture);
    drop(original);

    if !opts.quiet {
        if !opts.short_output || opts.print_distortion.is_none() {
            if opts.config.lossless != 0 {
                fmt_extra_info_lossless(
                    &mut stderr,
                    width,
                    height,
                    &stats,
                    opts.short_output,
                    display_path,
                );
            } else {
                fmt_extra_info_lossy(
                    &mut stderr,
                    width,
                    height,
                    &stats,
                    opts.short_output,
                    opts.config.low_memory != 0,
                    display_path,
                );
            }
        }
        if let Some((metric, values)) = distortion_values {
            let names = ["PSNR", "SSIM", "LSIM"];
            if !opts.short_output {
                writeln!(
                    stderr,
                    "{}: B:{:.2} G:{:.2} R:{:.2} A:{:.2}  Total:{:.2}",
                    names[metric as usize], values[0], values[1], values[2], values[3], values[4]
                )
                .unwrap();
            } else {
                writeln!(stderr, "{:7} {:.4}", stats.coded_size, values[4]).unwrap();
            }
        }
    }

    (bytes, stderr, 0)
}

/// Runs the oracle's C `cwebp` with `-quiet` for `test_cwebp.sh`-equivalent
/// bulk comparisons, returning `Ok(bytes)` or `Err(diagnostics)`.
fn oracle_cwebp_strict(
    cwebp: &Path,
    args: &[&str],
    input: &Path,
    out: &Path,
) -> Result<Vec<u8>, String> {
    let _ = std::fs::remove_file(out);
    let output = Command::new(cwebp)
        .arg("-quiet")
        .args(args)
        .arg(input)
        .arg("-o")
        .arg(out)
        .output()
        .expect("cwebp runs");
    if !output.status.success() {
        return Err(format!(
            "exit={:?}, stderr={}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let bytes = std::fs::read(out).map_err(|e| format!("missing output file: {e}"))?;
    if bytes.is_empty() {
        return Err("cwebp wrote an empty output file".to_owned());
    }
    Ok(bytes)
}

/// Runs the oracle's C `cwebp` capturing `(output_bytes, stderr, exit_code)`
/// without forcing `-quiet`, matching `run_cwebp` in the former `wp13_tools.rs`.
fn run_oracle_cwebp_report(
    cwebp: &Path,
    args: &[&str],
    out: &Path,
) -> (Vec<u8>, String, Option<i32>) {
    let _ = std::fs::remove_file(out);
    let output = Command::new(cwebp)
        .args(args)
        .arg("-o")
        .arg(out)
        .output()
        .expect("cwebp runs");
    let file = std::fs::read(out).unwrap_or_default();
    let stderr = String::from_utf8_lossy(&output.stderr).replace(&out.display().to_string(), "OUT");
    (file, stderr, output.status.code())
}

/// Runs one `test_cwebp.sh` option set across all oracle-readable test-data
/// inputs, requiring EVERY run (default and `-noasm`, C and Rust) to succeed
/// with non-empty output (never accepting `fail == fail`):
/// 1. C oracle default == C oracle `-noasm`
/// 2. Rust default == Rust `-noasm`
/// 3. Rust default == C oracle default (bit-identical)
fn run_cwebp_option_set(test: &str, name: &str, args: &[&str]) {
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let c_cwebp = oracle.tool("cwebp");
    let dir = scratch(&oracle, &format!("set-{name}"));
    let c_out = dir.join("c.webp");
    let inputs = cwebp_inputs(&c_cwebp, !cfg!(debug_assertions));
    let mut fixtures = FixtureCache::new(&oracle, dir.clone());

    let mut noasm_args: Vec<&str> = args.to_vec();
    noasm_args.push("-noasm");

    let mut checked = 0usize;
    for input in &inputs {
        let orig_path = oracle::test_data().join(input);
        let pixel_path = fixtures.resolve(input, &orig_path);
        let display_path = orig_path.to_str().unwrap();

        let c_default =
            oracle_cwebp_strict(&c_cwebp, args, &orig_path, &c_out).unwrap_or_else(|diag| {
                panic!("{test}: oracle cwebp (default/fail1) failed on {input}: {diag}")
            });
        let c_noasm = oracle_cwebp_strict(&c_cwebp, &noasm_args, &orig_path, &c_out)
            .unwrap_or_else(|diag| {
                panic!("{test}: oracle cwebp (-noasm/fail2) failed on {input}: {diag}")
            });
        assert_eq!(
            c_default, c_noasm,
            "{test}: oracle cwebp differs between default and -noasm on {input}"
        );

        let (rust_default, r_def_err, r_def_code) =
            rust_cwebp(&pixel_path, display_path, args, false);
        assert_eq!(
            r_def_code, 0,
            "{test}: Rust encoder (default/fail1) failed on {input}: {r_def_err}"
        );
        assert!(
            !rust_default.is_empty(),
            "{test}: Rust encoder (default) produced empty output on {input}"
        );

        let (rust_noasm, r_noasm_err, r_noasm_code) =
            rust_cwebp(&pixel_path, display_path, args, true);
        assert_eq!(
            r_noasm_code, 0,
            "{test}: Rust encoder (-noasm/fail2) failed on {input}: {r_noasm_err}"
        );
        assert!(
            !rust_noasm.is_empty(),
            "{test}: Rust encoder (-noasm) produced empty output on {input}"
        );

        assert_eq!(
            rust_default, rust_noasm,
            "{test}: Rust encoder differs between default and -noasm on {input}"
        );
        assert_eq!(
            rust_default, c_default,
            "{test}: Rust encoder differs from C oracle on {input} (args {args:?})"
        );
        checked += 1;
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        checked >= 138,
        "{test}: expected >= 138 inputs, got {checked}"
    );
    eprintln!(
        "{test}: {checked} inputs, {} identical outputs",
        2 * checked
    );
}

#[test]
fn cwebp_conformance_default_matches_the_oracle() {
    run_cwebp_option_set(
        "cwebp_conformance_default_matches_the_oracle",
        "default",
        &[],
    );
}

#[test]
fn cwebp_conformance_lossless_matches_the_oracle() {
    run_cwebp_option_set(
        "cwebp_conformance_lossless_matches_the_oracle",
        "lossless",
        &["-lossless"],
    );
}

#[test]
fn cwebp_conformance_mt_noalpha_q30_m6_matches_the_oracle() {
    run_cwebp_option_set(
        "cwebp_conformance_mt_noalpha_q30_m6_matches_the_oracle",
        "mt_noalpha_q30_m6",
        &[
            "-mt",
            "-noalpha",
            "-q",
            "30",
            "-m",
            "6",
            "-sharp_yuv",
            "-af",
        ],
    );
}

#[test]
fn build_features_follow_the_oracle_variant() {
    let test = "build_features_follow_the_oracle_variant";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    // Unconditionally enforce that a scalar oracle is only compared against a
    // scalar Rust build and a SIMD oracle only against a SIMD Rust build.
    assert_eq!(
        cfg!(feature = "simd"),
        oracle.simd(),
        "{test}: Rust build has simd={}, but the oracle variant is {}",
        cfg!(feature = "simd"),
        if oracle.simd() {
            "libwebp's SIMD build"
        } else {
            "libwebp's scalar build"
        }
    );
    if std::env::var_os("LIBWEBP_SIMD_LEVEL").is_some_and(|v| !v.is_empty()) {
        assert!(
            cfg!(feature = "simd") && oracle.simd(),
            "{test}: LIBWEBP_SIMD_LEVEL requires both the Rust `simd` feature and a SIMD oracle"
        );
    }
}

#[test]
fn cwebp_option_matrix_matches_the_oracle() {
    let test = "cwebp_option_matrix_matches_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let c_cwebp = oracle.tool("cwebp");
    let dir = scratch(&oracle, "matrix");
    let c_out = dir.join("c.webp");
    let inputs = cwebp_inputs(&c_cwebp, true);
    let mut fixtures = FixtureCache::new(&oracle, dir.clone());

    let option_sets: &[&[&str]] = &[
        &[],
        &["-q", "0", "-m", "0"],
        &["-q", "100", "-m", "6"],
        &["-preset", "photo", "-q", "50"],
        &["-preset", "drawing"],
        &["-preset", "icon", "-m", "3"],
        &["-preset", "text", "-q", "90"],
        &["-preset", "picture", "-af"],
        &["-lossless", "-q", "100", "-m", "6"],
        &["-z", "0"],
        &["-z", "9"],
        &["-near_lossless", "40"],
        &["-lossless", "-exact"],
        &["-alpha_q", "50", "-alpha_filter", "best"],
        &["-alpha_q", "0", "-alpha_method", "0"],
        &["-alpha_filter", "none", "-exact"],
        &["-noalpha"],
        &["-size", "2000", "-pass", "6"],
        &["-psnr", "38", "-pass", "3"],
        &["-qrange", "20", "60", "-size", "1500"],
        &["-segments", "1", "-partition_limit", "50", "-sns", "100"],
        &["-f", "100", "-sharpness", "7", "-strong"],
        &["-nostrong", "-f", "0"],
        &["-sharp_yuv", "-pre", "4"],
        &["-pre", "2", "-q", "20"],
        &["-jpeg_like", "-q", "60"],
        &["-low_memory", "-mt"],
        &["-mt", "-lossless"],
        &["-resize", "50", "0"],
        &["-crop", "3", "5", "40", "30"],
        &["-blend_alpha", "0xff00ff"],
        &["-hint", "graph", "-lossless"],
        &["-print_psnr"],
        &["-print_ssim", "-lossless"],
        &["-print_lsim", "-q", "40"],
        &["-short"],
        &["-noasm", "-m", "5"],
        &["-quiet", "-d", "/dev/null"],
    ];

    let mut runs = 0usize;
    for (index, input) in inputs.iter().enumerate() {
        let orig_path = oracle::test_data().join(input);
        let size = std::fs::metadata(&orig_path).unwrap().len();
        let display_path = orig_path.to_str().unwrap();
        let others = option_sets.len() - 1;
        let picks: &[usize] = if size > 1_000_000 {
            &[]
        } else if size > 200_000 {
            &[0]
        } else {
            &[0, 1 + (2 * index) % others, 1 + (2 * index + 1) % others]
        };
        if picks.is_empty() {
            continue;
        }
        let pixel_path = fixtures.resolve(input, &orig_path);
        for &pick in picks {
            let opt_args = option_sets[pick];
            let mut c_args: Vec<&str> = opt_args.to_vec();
            c_args.push(display_path);
            let (c_bytes, mut c_report, c_code) =
                run_oracle_cwebp_report(&c_cwebp, &c_args, &c_out);
            let (r_bytes, mut r_report, r_code) =
                rust_cwebp(&pixel_path, display_path, opt_args, false);

            assert_eq!(
                c_code,
                Some(r_code),
                "{test}: exit status of cwebp {c_args:?}\n  C stderr:\n{c_report}\n  Rust stderr:\n{r_report}"
            );
            if opt_args
                .windows(2)
                .any(|pair| pair == ["-alpha_method", "0"])
            {
                // Uncompressed alpha: C reports the lossless statistics of an
                // uninitialized FilterTrial (undefined, see `src/enc/alpha_enc.rs`,
                // `# Excluded undefined behavior`), the translation zeros, which
                // cwebp does not print.
                for report in [&mut c_report, &mut r_report] {
                    if let Some(at) = report.find("Lossless-alpha compressed size") {
                        report.truncate(at);
                    }
                }
            }
            assert_eq!(
                c_report, r_report,
                "{test}: report of cwebp {c_args:?} differs"
            );
            assert!(
                c_bytes == r_bytes,
                "{test}: output of cwebp {c_args:?} differs (C {} bytes vs Rust {} bytes)",
                c_bytes.len(),
                r_bytes.len()
            );
            runs += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(runs >= 405, "{test}: expected >= 405 runs, got {runs}");
    eprintln!("{test}: {runs} runs on {} inputs", inputs.len());
}
