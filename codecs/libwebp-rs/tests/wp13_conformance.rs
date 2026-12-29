//! WP13 pure-Rust end-to-end encoder conformance tests (replacing
//! `abi/tests/wp13_tools.rs`).
//!
//! Calls `ferrisma-libwebp` directly (no C ABI) and verifies against the
//! upstream C oracle's `cwebp`:
//! - All three `test_cwebp.sh` option sets (`default`, `lossless`,
//!   `mt_noalpha_q30_m6` = `-mt -noalpha -q 30 -m 6 -sharp_yuv -af`) on every
//!   WebP and PNM (`pam`, `ppm`, `pgm`) input in `upstream/libwebp-test-data`,
//!   both with the built-in CPU query and with `disable_cpu_query()` (`-noasm`):
//!   the Rust SIMD and scalar outputs must match each other AND match the C
//!   oracle's `cwebp` byte for byte.
//! - The 38-entry `cwebp` option matrix (quality, method, presets, lossless
//!   levels `-z 0`/`-z 9`, near-lossless, exact, alpha options, rate control,
//!   filters, sharp YUV, preprocessing, JPEG-like size emulation, low-memory,
//!   threads, resize, crop, alpha blending, hints, distortion metrics, `-noasm`)
//!   on inputs up to 1 MB, comparing the encoded WebP bytes bit-for-bit against
//!   the C oracle's `cwebp`.
//! - In each `release-simd` gate mode (`neon`, `avx2`, `sse41`, `sse2`), checks
//!   that the Rust build's `simd` feature matches the oracle variant (replacing
//!   `the_cwebp_builds_follow_the_oracle_variant`).

#[path = "support/conformance.rs"]
mod conformance;
#[path = "support/oracle.rs"]
mod oracle;

use std::cell::RefCell;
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
use webp::webp::encode::{
    WebPAuxStats, WebPConfig, WebPImageHint, WebPPicture, WebPPreset, webp_config_init,
    webp_config_preset, webp_picture_init,
};

/// Test-data files that both `cwebp` and our pure-Rust loader read (`.webp`,
/// `.pam`, `.ppm`, `.pgm`), sorted by name.
///
/// In unoptimized debug builds (`cfg(debug_assertions)`), skips the two
/// multi-megapixel vectors (`bryce.webp` 11158×2156 and
/// `lossless_big_random_alpha.webp` 2048×2048) that take minutes per unoptimized
/// encode; release builds (`--release`, always run by `tools/check.py --oracle`)
/// encode every file including both large vectors.
fn conformance_inputs(include_large: bool) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(oracle::test_data())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| {
            name.ends_with(".webp")
                || name.ends_with(".pam")
                || name.ends_with(".ppm")
                || name.ends_with(".pgm")
        })
        .filter(|name| {
            include_large || (name != "bryce.webp" && name != "lossless_big_random_alpha.webp")
        })
        .collect();
    names.sort();
    names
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
    collect_stats: bool,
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
            collect_stats: true,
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
                    i += 1;
                }
                "-quiet" => {
                    opts.collect_stats = false;
                    i += 1;
                }
                "-d" => {
                    opts.config.show_compressed = 1;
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

/// Encodes `path` through `ferrisma-libwebp` matching `examples/cwebp.c`.
fn rust_cwebp(path: &Path, args: &[&str], force_noasm: bool) -> Option<Vec<u8>> {
    let opts = CwebpOpts::from_args(args);
    let _guard = if force_noasm || opts.noasm {
        CpuQueryGuard::disabled()
    } else {
        CpuQueryGuard::builtin()
    };
    if !webp_validate_config(&opts.config) {
        return None;
    }

    let mut stats = WebPAuxStats::default();
    let out = Rc::new(RefCell::new(Vec::new()));
    let mut picture = WebPPicture::default();
    if !webp_picture_init(&mut picture) {
        return None;
    }
    let has_resize = opts.resize.is_some_and(|(w, h)| (w | h) > 0);
    picture.use_argb = i32::from(
        opts.config.lossless != 0
            || opts.config.use_sharp_yuv != 0
            || opts.config.preprocessing > 0
            || opts.crop.is_some()
            || has_resize,
    );
    if !read_picture(path, &mut picture, opts.keep_alpha, None) {
        return None;
    }
    if let Some(bg) = opts.blend_alpha {
        webp_blend_alpha(&mut picture, bg);
    }
    if let Some((x, y, w, h)) = opts.crop
        && !webp_picture_crop(&mut picture, x, y, w, h)
    {
        return None;
    }
    if let Some((rw, rh)) = opts.resize
        && (rw | rh) > 0
    {
        if opts.config.exact != 0 {
            let mut no_alpha = WebPPicture::default();
            if webp_picture_copy(&picture, &mut no_alpha).is_err() {
                return None;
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
                return None;
            }
            if webp_picture_rescale(&mut picture, rw, rh).is_err() {
                return None;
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
            return None;
        }
    }

    let mut original = WebPPicture::default();
    if opts.print_distortion.is_some()
        && opts.config.lossless == 0
        && webp_picture_copy(&picture, &mut original).is_err()
    {
        return None;
    }

    {
        let out_ref = Rc::clone(&out);
        picture.writer = Some(Box::new(move |data: &[u8]| {
            out_ref.borrow_mut().extend_from_slice(data);
            true
        }));
        if opts.collect_stats {
            picture.stats = Some(&mut stats);
        }
        if !webp_encode(&opts.config, &mut picture) {
            return None;
        }
        picture.writer = None;
        picture.stats = None;
    }

    // Exercise the distortion path when requested, just like `cwebp -print_*`.
    if let Some(metric) = opts.print_distortion {
        let mut values = [0.0f32; 5];
        if opts.config.lossless == 0 {
            assert!(webp_picture_distortion(
                &picture,
                &original,
                metric,
                &mut values
            ));
        } else if opts.config.near_lossless == 100 {
            assert!(webp_picture_distortion(
                &picture,
                &picture,
                metric,
                &mut values
            ));
        } else {
            let encoded = out.borrow();
            let mut decoded = WebPPicture::default();
            assert!(webp_picture_init(&mut decoded));
            decoded.use_argb = 1;
            let keep = webp_picture_has_transparency(&picture);
            assert!(conformance::read_webp(&encoded, &mut decoded, keep, None));
            assert!(webp_picture_distortion(
                &decoded,
                &picture,
                metric,
                &mut values
            ));
        }
    }

    let bytes = out.borrow().clone();
    Some(bytes)
}

/// Runs the oracle's C `cwebp` and returns `Some(output_bytes)` on success.
fn oracle_cwebp(cwebp: &Path, args: &[&str], input: &Path, out: &Path) -> Option<Vec<u8>> {
    let _ = std::fs::remove_file(out);
    let output = Command::new(cwebp)
        .arg("-quiet")
        .args(args)
        .arg(input)
        .arg("-o")
        .arg(out)
        .output()
        .expect("cwebp runs");
    if output.status.success() {
        Some(std::fs::read(out).unwrap())
    } else {
        None
    }
}

/// Runs one `test_cwebp.sh` option set across all test-data inputs, checking:
/// 1. Rust default == Rust `-noasm` (SIMD vs scalar consistency)
/// 2. Rust default == C oracle `cwebp` (bit-identical output)
/// 3. Rust `-noasm` == C oracle `cwebp -noasm` (bit-identical scalar output)
fn run_cwebp_option_set(test: &str, name: &str, args: &[&str]) {
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let c_cwebp = oracle.tool("cwebp");
    let dir = scratch(&oracle, &format!("set-{name}"));
    let c_out = dir.join("c.webp");
    let inputs = conformance_inputs(!cfg!(debug_assertions));

    let mut noasm_args: Vec<&str> = args.to_vec();
    noasm_args.push("-noasm");

    let mut checked = 0usize;
    for input in &inputs {
        let path = oracle::test_data().join(input);
        let c_default = oracle_cwebp(&c_cwebp, args, &path, &c_out);
        let c_noasm = oracle_cwebp(&c_cwebp, &noasm_args, &path, &c_out);
        assert_eq!(
            c_default, c_noasm,
            "{test}: oracle cwebp differs between default and -noasm on {input}"
        );
        let rust_default = rust_cwebp(&path, args, false);
        let rust_noasm = rust_cwebp(&path, args, true);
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
        checked >= 130,
        "{test}: expected >= 130 inputs, got {checked}"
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
    // When LIBWEBP_SIMD_LEVEL is set (the `release-simd` gate modes of
    // `tools/check.py --oracle`), the Rust test binary must be compiled with
    // the `simd` feature so a SIMD gate can never silently test a scalar build.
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
    let inputs = conformance_inputs(true);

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
        let path = oracle::test_data().join(input);
        let size = std::fs::metadata(&path).unwrap().len();
        let others = option_sets.len() - 1;
        let picks: &[usize] = if size > 1_000_000 {
            &[]
        } else if size > 200_000 {
            &[0]
        } else {
            &[0, 1 + (2 * index) % others, 1 + (2 * index + 1) % others]
        };
        for &pick in picks {
            let args = option_sets[pick];
            let c_bytes = oracle_cwebp(&c_cwebp, args, &path, &c_out);
            let rust_bytes = rust_cwebp(&path, args, false);
            assert_eq!(
                rust_bytes.is_some(),
                c_bytes.is_some(),
                "{test}: status mismatch for {input} {args:?}"
            );
            assert_eq!(
                rust_bytes, c_bytes,
                "{test}: encoded bytes differ for {input} {args:?}"
            );
            runs += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(runs > 350, "{test}: expected > 350 runs, got {runs}");
    eprintln!("{test}: {runs} runs on {} inputs", inputs.len());
}
