//! WP14 pure-Rust end-to-end animation decoder, demuxer, and metadata
//! conformance tests (replacing `abi/tests/wp14_tools.rs` and the still-vector
//! and demuxer suites of `abi/tests/wp14_abi.rs`).
//!
//! Calls `ferrisma-libwebp` directly (no C ABI) and verifies:
//! - `AnimationDecoder` (`webp::api::decode`) against the C oracle's
//!   `probes/wp14/anim_dump` in PAM, TIFF (every 5th input), and PNG (every
//!   23rd input — serialized via the oracle's PNG writer when `WEBP_HAVE_PNG`
//!   or `HAVE_WINCODEC_H` is enabled, or matching upstream's PNG-disabled
//!   empty-file and stderr failure path when disabled), plus the multi-input
//!   failure run (`random_00`, `frame_outside_canvas`, `edges`);
//! - all four `WebPAnimDecoder` color modes with `reset = 1` on every still
//!   vector in `upstream/libwebp-test-data` (including `bryce.webp` and
//!   `lossless_big_random_alpha.webp` in release builds) against
//!   `probes/wp14/anim`;
//! - full `WebPDemux` coverage on every test vector (`allow_partial` 0 and 1,
//!   every truncation point, and offset-one slices) and every synthetic
//!   animation (full and partial truncations) against `probes/wp8/demux`;
//! - the end-to-end `cwebp -metadata` pipeline (`webp_demux` metadata
//!   extraction + decode + `webp_encode` + `webp_mux` chunk attachment) for
//!   `all`, `icc`, `exif,xmp`, and `none` against the C oracle's `cwebp`
//!   bit-for-bit.

#[path = "support/conformance.rs"]
mod conformance;
#[path = "support/oracle.rs"]
mod oracle;
#[path = "wp14_support/mod.rs"]
mod wp14_support;
#[path = "wp8_support/mod.rs"]
mod wp8_support;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use conformance::{WebpMetadata, read_webp, write_pam_rgba, write_tiff_rgba};
use oracle::Oracle;
use webp::api::decode::{AnimationDecoder, AnimationMode, AnimationOptions};
use webp::dec::vp8_dec::webp_get_decoder_version;
use webp::demux::demux::webp_get_demux_version;
use webp::enc::picture_csp_enc::webp_picture_import_rgba;
use webp::enc::webp_enc::webp_encode;
use webp::mux::muxedit::{webp_mux_assemble, webp_mux_set_chunk};
use webp::mux::muxread::webp_mux_create_internal;
use webp::webp::decode::{WebPBitstreamFeatures, webp_get_features};
use webp::webp::encode::{WebPConfig, WebPPicture, webp_config_init, webp_picture_init};
use webp::webp::mux::WEBP_MUX_ABI_VERSION;
use webp::webp::mux_types::WebPData;
use wp8_support::{chunk, riff, top_level_chunks, vp8x_payload};
use wp14_support::{
    AnimCommand, MODES, anim_report, img2webp_animations, split_commands, synthetic_animations,
    work_dir, write_all,
};

fn anim_dump_tool(oracle: &Oracle) -> PathBuf {
    let path = oracle.directory().join("probes/wp14/anim_dump");
    assert!(
        path.is_file(),
        "missing {}; rebuild the oracle with python3 tools/build_oracle.py",
        path.display()
    );
    path
}

/// Clears `dir`, runs `command` with `current_dir(dir)`, and returns
/// `(exit_code, stdout, stderr, written_files)`.
fn run_oracle_in_dir(
    tool: &Path,
    cwd: &Path,
    args: &[&str],
) -> (Option<i32>, String, String, BTreeMap<String, Vec<u8>>) {
    std::fs::create_dir_all(cwd).unwrap();
    for entry in std::fs::read_dir(cwd).unwrap() {
        let _ = std::fs::remove_file(entry.unwrap().path());
    }
    let output = Command::new(tool)
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap_or_else(|e| panic!("failed to run {}: {e}", tool.display()));
    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(cwd).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        files.insert(name, std::fs::read(&path).unwrap());
        std::fs::remove_file(&path).unwrap();
    }
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        files,
    )
}

/// Returns whether the C oracle was compiled with PNG output support
/// (`WEBP_HAVE_PNG` or `HAVE_WINCODEC_H` in `libwebp/src/webp/config.h`).
fn oracle_has_png(oracle: &Oracle) -> bool {
    let config_h = oracle.directory().join("libwebp/src/webp/config.h");
    let text = std::fs::read_to_string(&config_h)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", config_h.display()));
    text.lines().any(|line| {
        let trimmed = line.trim();
        trimmed == "#define WEBP_HAVE_PNG 1" || trimmed == "#define HAVE_WINCODEC_H 1"
    })
}

/// Decodes all frames of `path` with `AnimationDecoder` in RGBA mode,
/// canonicalizes transparent pixels (`CleanupTransparentPixels` in
/// `anim_util.c`), and appends exact `anim_util.c` diagnostics to `stderr`.
fn rust_read_animated_image(
    path: &str,
    stderr: &mut String,
) -> Option<Vec<(usize, usize, Vec<u8>)>> {
    let Ok(bytes) = std::fs::read(path) else {
        writeln!(stderr, "Error reading file: {path}").unwrap();
        return None;
    };
    if !webp::dec::webp_dec::webp_get_info(&bytes, None, None) {
        writeln!(
            stderr,
            "Unknown file type: {path}. Supported file types are WebP and GIF"
        )
        .unwrap();
        return None;
    }
    let options = AnimationOptions {
        mode: AnimationMode::Rgba,
        multithreaded: false,
    };
    let Ok(mut dec) = AnimationDecoder::new(&bytes, options) else {
        writeln!(stderr, "Error parsing image: {path}").unwrap();
        return None;
    };
    let info = dec.info();
    let w = info.canvas_width as usize;
    let h = info.canvas_height as usize;
    let mut frames = Vec::new();
    let mut frame_index = 0u32;
    while dec.has_more_frames() {
        match dec.next_frame() {
            Ok(Some(frame)) => {
                let mut rgba = frame.canvas.to_vec();
                for px in rgba.as_chunks_mut::<4>().0 {
                    if px[3] == 0 {
                        px[0] = 0;
                        px[1] = 0;
                        px[2] = 0;
                    }
                }
                frames.push((w, h, rgba));
                frame_index += 1;
            }
            Ok(None) => break,
            Err(_) => {
                writeln!(stderr, "Error decoding frame #{frame_index}").unwrap();
                return None;
            }
        }
    }
    Some(frames)
}

/// Serializes a Rust-decoded RGBA frame to PNG through the oracle's own
/// `dwebp -pixel_format RGBA` (`imageio/image_enc.c` `WebPWritePNG` — the
/// exact same PNG writer that `anim_dump` uses), so the written PNG file bytes
/// can be compared byte-for-byte against C `anim_dump`.
fn write_png_rgba_via_oracle_writer(
    oracle: &Oracle,
    scratch: &Path,
    w: usize,
    h: usize,
    rgba: &[u8],
) -> Vec<u8> {
    // Encode with `lossless = 1, exact = 1` so transparent pixels keep their
    // exact `(0, 0, 0, 0)` RGB values through the round-trip into `dwebp`.
    let mut cfg = WebPConfig::default();
    assert!(webp_config_init(&mut cfg));
    cfg.lossless = 1;
    cfg.exact = 1;
    cfg.method = 0;
    let mut pic = WebPPicture::default();
    assert!(webp_picture_init(&mut pic));
    pic.use_argb = 1;
    pic.width = w as i32;
    pic.height = h as i32;
    assert!(webp_picture_import_rgba(&mut pic, rgba, (w * 4) as i32));
    let buf = Rc::new(RefCell::new(Vec::new()));
    let handle = Rc::clone(&buf);
    pic.writer = Some(Box::new(move |chunk: &[u8]| {
        handle.borrow_mut().extend_from_slice(chunk);
        true
    }));
    assert!(webp_encode(&cfg, &mut pic));
    pic.writer = None;
    let lossless_webp = buf.borrow().clone();

    let webp_path = scratch.join("rust_frame.webp");
    let png_path = scratch.join("rust_frame.png");
    let _ = std::fs::remove_file(&png_path);
    std::fs::write(&webp_path, &lossless_webp).unwrap();
    let out = Command::new(oracle.tool("dwebp"))
        .args(["-quiet", "-pixel_format", "RGBA"])
        .arg(&webp_path)
        .arg("-o")
        .arg(&png_path)
        .output()
        .expect("dwebp writes PNG");
    let _ = std::fs::remove_file(&webp_path);
    assert!(
        out.status.success(),
        "dwebp PNG serialization failed despite WEBP_HAVE_PNG/HAVE_WINCODEC_H: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let png_bytes = std::fs::read(&png_path).unwrap();
    let _ = std::fs::remove_file(&png_path);
    png_bytes
}

/// Pure-Rust implementation of `examples/anim_dump.c` built on
/// `ferrisma-libwebp`. Returns `(exit_code, stdout, stderr, written_files)`
/// with exact PAM, TIFF, and PNG file bytes (or upstream's empty-file and
/// stderr failure path when the oracle was built without PNG support).
fn rust_anim_dump(
    args: &[&str],
    oracle: &Oracle,
    png_supported: bool,
    png_scratch: &Path,
) -> (i32, String, String, BTreeMap<String, Vec<u8>>) {
    const HELP: &str = concat!(
        "Usage: anim_dump [options] files...\n\n",
        "Options:\n",
        "  -folder <string> .... dump folder (default: '.')\n",
        "  -prefix <string> .... prefix for dumped frames (default: 'dump_')\n",
        "  -tiff ............... save frames as TIFF\n",
        "  -pam ................ save frames as PAM\n",
        "  -h .................. this help\n",
        "  -version ............ print version number and exit\n",
    );

    let mut stdout = String::new();
    let mut stderr = String::new();
    let mut files = BTreeMap::new();

    if args.is_empty() {
        stdout.push_str(HELP);
        return (1, stdout, stderr, files);
    }

    let mut dump_folder = ".";
    let mut prefix = "dump_";
    let mut suffix = "png";
    let mut error = false;
    let mut i = 0;
    while !error && i < args.len() {
        match args[i] {
            "-folder" => {
                if i + 1 == args.len() {
                    writeln!(stderr, "missing argument after option '{}'", args[i]).unwrap();
                    error = true;
                    break;
                }
                i += 1;
                dump_folder = args[i];
            }
            "-prefix" => {
                if i + 1 == args.len() {
                    writeln!(stderr, "missing argument after option '{}'", args[i]).unwrap();
                    error = true;
                    break;
                }
                i += 1;
                prefix = args[i];
            }
            "-tiff" => suffix = "tiff",
            "-pam" => suffix = "pam",
            "-h" | "-help" => {
                stdout.push_str(HELP);
                return (0, stdout, stderr, files);
            }
            "-version" => {
                let dec_v = webp_get_decoder_version();
                let dmux_v = webp_get_demux_version();
                writeln!(
                    stdout,
                    "WebP Decoder version: {}.{}.{}\nWebP Demux version: {}.{}.{}",
                    (dec_v >> 16) & 0xff,
                    (dec_v >> 8) & 0xff,
                    dec_v & 0xff,
                    (dmux_v >> 16) & 0xff,
                    (dmux_v >> 8) & 0xff,
                    dmux_v & 0xff,
                )
                .unwrap();
                return (0, stdout, stderr, files);
            }
            file => {
                writeln!(
                    stdout,
                    "Decoding file: {file} as {dump_folder}/{prefix}xxxx.{suffix}"
                )
                .unwrap();
                let Some(frames) = rust_read_animated_image(file, &mut stderr) else {
                    writeln!(stderr, "Error decoding file: {file}\n Aborting.").unwrap();
                    error = true;
                    break;
                };
                for (idx, (w, h, rgba)) in frames.into_iter().enumerate() {
                    if error {
                        break;
                    }
                    let fname = format!("{prefix}{idx:04}.{suffix}");
                    match suffix {
                        "pam" => {
                            files.insert(fname, write_pam_rgba(w, h, &rgba, 0, w * 4));
                        }
                        "tiff" => {
                            files.insert(fname, write_tiff_rgba(w, h, &rgba));
                        }
                        "png" => {
                            if !png_supported {
                                // `imageio/image_enc.c` `WebPSaveImage` opens `out_file_name`
                                // with `"wb"` before `WebPWritePNG` prints the unsupported-PNG
                                // diagnostic and returns 0, leaving an empty 0-byte file.
                                files.insert(fname.clone(), Vec::new());
                                stderr.push_str(
                                    "PNG support not compiled. Please install the libpng \
                                     development package before building.\n\
                                     You can run with -ppm flag to decode in PPM format.\n",
                                );
                                writeln!(
                                    stderr,
                                    "Error while saving image '{dump_folder}/{fname}'"
                                )
                                .unwrap();
                                error = true;
                            } else {
                                let png_bytes = write_png_rgba_via_oracle_writer(
                                    oracle,
                                    png_scratch,
                                    w,
                                    h,
                                    &rgba,
                                );
                                files.insert(fname, png_bytes);
                            }
                        }
                        _ => unreachable!(),
                    }
                }
            }
        }
        i += 1;
    }

    (i32::from(error), stdout, stderr, files)
}

#[test]
fn anim_dump_frames_match_the_oracle() {
    let test = "anim_dump_frames_match_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let c_tool = anim_dump_tool(&oracle);
    let png_supported = oracle_has_png(&oracle);
    let directory = work_dir("wp14_conformance_anim_dump");
    let inputs_dir = directory.join("inputs");
    let png_scratch = directory.join("png_check");
    std::fs::create_dir_all(&inputs_dir).unwrap();
    std::fs::create_dir_all(&png_scratch).unwrap();
    let mut files = write_all(&inputs_dir, &synthetic_animations());
    files.extend(img2webp_animations(&oracle, &inputs_dir));
    for name in [
        "lossless_vec_1_0.webp",
        "lossy_alpha1.webp",
        "test.webp",
        "very_short.webp",
    ] {
        files.push((name.to_owned(), oracle::test_data().join(name)));
    }

    let c_cwd = directory.join("c");
    let (mut runs, mut written, mut failed) = (0usize, 0usize, 0usize);
    for (index, (name, path)) in files.iter().enumerate() {
        let path_s = path.to_str().unwrap();

        let mut formats = vec![("pam", Some("-pam"))];
        if index % 5 == 0 {
            formats.push(("tiff", Some("-tiff")));
        }
        if index % 23 == 0 {
            formats.push(("png", None));
        }
        for (ext, flag) in formats {
            let mut args = vec!["-folder", ".", "-prefix", "frame_"];
            if let Some(f) = flag {
                args.push(f);
            }
            args.push(path_s);
            let (c_code, c_stdout, c_stderr, c_files) = run_oracle_in_dir(&c_tool, &c_cwd, &args);
            let (r_code, r_stdout, r_stderr, r_files) =
                rust_anim_dump(&args, &oracle, png_supported, &png_scratch);

            assert_eq!(
                Some(r_code),
                c_code,
                "{test}: {name} ({ext}): exit code disagrees with anim_dump (c_stderr: {c_stderr})"
            );
            assert_eq!(
                r_stdout, c_stdout,
                "{test}: {name} ({ext}): stdout disagrees with anim_dump"
            );
            assert_eq!(
                r_stderr, c_stderr,
                "{test}: {name} ({ext}): stderr disagrees with anim_dump"
            );
            assert_eq!(
                r_files, c_files,
                "{test}: {name} ({ext}): written files differ byte-for-byte"
            );
            written += r_files.len();
            if r_code != 0 {
                failed += 1;
            }
            runs += 1;
        }
    }

    // Multi-input run where the second file fails in the middle: matches
    // `anim_dump -pam random_00 frame_outside_canvas edges`.
    let several: Vec<&Path> = ["random_00", "frame_outside_canvas", "edges"]
        .iter()
        .map(|name| {
            files
                .iter()
                .find(|(found, _)| found == name)
                .unwrap()
                .1
                .as_path()
        })
        .collect();
    let mut c_args = vec!["-pam"];
    c_args.extend(several.iter().map(|p| p.to_str().unwrap()));
    let (c_code, c_stdout, c_stderr, c_multi_files) = run_oracle_in_dir(&c_tool, &c_cwd, &c_args);
    let (r_code, r_stdout, r_stderr, r_multi_files) =
        rust_anim_dump(&c_args, &oracle, png_supported, &png_scratch);
    assert_eq!(
        Some(r_code),
        c_code,
        "{test}: multi-input exit code differs"
    );
    assert_eq!(r_code, 1, "{test}: multi-input must fail");
    assert_eq!(r_stdout, c_stdout, "{test}: multi-input stdout differs");
    assert_eq!(r_stderr, c_stderr, "{test}: multi-input stderr differs");
    assert_eq!(
        r_multi_files, c_multi_files,
        "{test}: multi-input dumped files differ before abort"
    );

    // Version and CLI option checks compared directly between Rust and C.
    for cli_args in [
        &["-version"][..],
        &["-h"][..],
        &[][..],
        &["-folder"][..],
        &["-prefix"][..],
    ] {
        let (c_code, c_stdout, c_stderr, c_cli_files) =
            run_oracle_in_dir(&c_tool, &c_cwd, cli_args);
        let (r_code, r_stdout, r_stderr, r_cli_files) =
            rust_anim_dump(cli_args, &oracle, png_supported, &png_scratch);
        assert_eq!(
            Some(r_code),
            c_code,
            "{test}: anim_dump {cli_args:?} exit code differs"
        );
        assert_eq!(
            r_stdout, c_stdout,
            "{test}: anim_dump {cli_args:?} stdout differs"
        );
        assert_eq!(
            r_stderr, c_stderr,
            "{test}: anim_dump {cli_args:?} stderr differs"
        );
        assert_eq!(
            r_cli_files, c_cli_files,
            "{test}: anim_dump {cli_args:?} files differ"
        );
    }

    assert!(runs > 200 && written > 900 && failed > 0);
    eprintln!(
        "{test}: compared {runs} Rust-vs-C anim_dump runs (exit/stdout/stderr/files), {written} written frames, {failed} failed runs"
    );
}

#[test]
fn all_still_vectors_match_the_c_animation_decoder_in_all_modes() {
    let test = "all_still_vectors_match_the_c_animation_decoder_in_all_modes";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    // Exercises all four `WebPAnimDecoder` color modes with `reset = 1` on
    // every still vector in `upstream/libwebp-test-data` (matching
    // `abi_animation_decoder_matches_the_c_library` in the former `wp14_abi.rs`).
    // In unoptimized debug builds, skip the two multi-megapixel files; release
    // oracle gates run every vector in full.
    let mut commands = Vec::new();
    for path in oracle::test_vectors() {
        let name = path.file_name().unwrap().to_str().unwrap();
        if cfg!(debug_assertions)
            && (name == "bryce.webp" || name == "lossless_big_random_alpha.webp")
        {
            continue;
        }
        for (mode_idx, mode) in MODES.into_iter().enumerate() {
            commands.push(AnimCommand {
                mode,
                threads: (mode_idx % 2) as i32,
                reset: 1,
                dump: 0,
                path: path.clone(),
            });
        }
    }
    assert!(
        commands.len() >= 360,
        "{test}: expected >= 360 still-vector commands (4 modes per vector), got {}",
        commands.len()
    );
    let input: String = commands.iter().map(|c| c.line(false)).collect();
    let output = oracle
        .probe("wp14", "anim")
        .run::<&str>(&[], input.as_bytes());
    output.success();
    let expected = split_commands(&String::from_utf8(output.stdout).unwrap());
    assert_eq!(expected.len(), commands.len());
    for (command, expected) in commands.iter().zip(&expected) {
        assert_eq!(anim_report(command), *expected, "{command:?}");
    }
    eprintln!(
        "{test}: compared {} still-vector commands across all 4 modes with reset",
        commands.len()
    );
}

#[test]
fn demux_vectors_truncations_and_animations_match_the_oracle() {
    let test = "demux_vectors_truncations_and_animations_match_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    // Exact pure-Rust replacement for `abi_demuxer_matches_the_c_library` in
    // the former `wp14_abi.rs`: every test vector with allow_partial in [0, 1],
    // every truncation point, offset-one slices, and every synthetic animation
    // (full + partial truncations).
    let directory = work_dir("wp14_conformance_demux");
    let mut input = String::from("version\n");
    let mut expected = format!("version={}\n", webp_get_demux_version());
    let mut count = 1usize;

    for path in oracle::test_vectors() {
        let bytes = std::fs::read(&path).unwrap();
        let size = bytes.len();
        for allow in [false, true] {
            writeln!(
                input,
                "file {} 0 {size} {}",
                path.display(),
                u8::from(allow)
            )
            .unwrap();
            expected.push_str(&wp8_support::report(&bytes, allow));
            count += 1;
        }
        for point in wp8_support::truncation_points(&bytes) {
            writeln!(input, "file {} 0 {point} 1", path.display()).unwrap();
            expected.push_str(&wp8_support::report(&bytes[..point], true));
            count += 1;
        }
        writeln!(input, "file {} 1 {} 0", path.display(), size - 1).unwrap();
        expected.push_str(&wp8_support::report(&bytes[1..], false));
        count += 1;
    }

    for (_, path) in write_all(&directory, &synthetic_animations()) {
        let bytes = std::fs::read(&path).unwrap();
        let size = bytes.len();
        writeln!(input, "file {} 0 {size} 0", path.display()).unwrap();
        expected.push_str(&wp8_support::report(&bytes, false));
        count += 1;
        for point in wp8_support::truncation_points(&bytes)
            .into_iter()
            .step_by(3)
        {
            writeln!(input, "file {} 0 {point} 1", path.display()).unwrap();
            expected.push_str(&wp8_support::report(&bytes[..point], true));
            count += 1;
        }
    }

    let output = oracle
        .probe("wp8", "demux")
        .run::<&str>(&[], input.as_bytes());
    output.success();
    let c_text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(c_text, expected, "{test}: demux output differs");
    eprintln!("{test}: compared {count} demux commands");
}

/// A still image in an extended container with ICC, EXIF and XMP chunks around
/// the image of `test.webp`.
fn still_with_metadata() -> Vec<u8> {
    let file = std::fs::read(oracle::test_data().join("test.webp")).unwrap();
    let (_, vp8) = top_level_chunks(&file)
        .into_iter()
        .find(|(tag, _)| tag == b"VP8 ")
        .unwrap();
    let mut body = chunk(b"VP8X", &vp8x_payload(0x20 | 0x08 | 0x04, 128, 128));
    body.extend_from_slice(&chunk(b"ICCP", b"an ICC profile that nobody parses"));
    body.extend_from_slice(&chunk(b"VP8 ", &vp8));
    body.extend_from_slice(&chunk(b"EXIF", b"Exif\0\0MM\0*"));
    body.extend_from_slice(&chunk(b"XMP ", b"<x:xmpmeta xmlns:x='adobe:ns:meta/'/>"));
    riff(&body)
}

/// Runs the `cwebp -quiet -metadata` pipeline in pure Rust: demux metadata +
/// decode + encode + attach selected metadata chunks through `WebPMux`,
/// returning `(exit_code, stdout, stderr, written_file)`.
fn rust_cwebp_with_metadata(
    path: &Path,
    data: &[u8],
    metadata_opt: &str,
    lossless: bool,
) -> (i32, String, String, Option<Vec<u8>>) {
    let stdout = String::new();
    let mut stderr = String::new();
    let path_s = path.display();
    let mut config = WebPConfig::default();
    assert!(webp_config_init(&mut config));
    if lossless {
        config.lossless = 1;
        config.method = 1;
    } else {
        config.quality = 60.0;
    }
    let keep_icc = matches!(metadata_opt, "all" | "icc");
    let keep_exif = matches!(metadata_opt, "all" | "exif,xmp");
    let keep_xmp = matches!(metadata_opt, "all" | "exif,xmp");
    let want_meta = keep_icc || keep_exif || keep_xmp;

    let mut features = WebPBitstreamFeatures::default();
    if let Err(status) = webp_get_features(data, &mut features) {
        writeln!(
            stderr,
            "Decoding of input data failed.\nStatus: {}({status:?})\nError! Could not process file {path_s}\nError! Cannot read input picture file '{path_s}'",
            status.0
        )
        .unwrap();
        return (1, stdout, stderr, None);
    }
    if features.has_animation != 0 {
        stderr.push_str(concat!(
            "Error! Decoding of an animated WebP file is not supported.\n",
            "       Use webpmux to extract the individual frames or\n",
            "       vwebp to view this image.\n",
            "Decoding of input data failed.\n",
            "Status: 4(UNSUPPORTED_FEATURE)\n",
        ));
        writeln!(
            stderr,
            "Error! Could not process file {path_s}\nError! Cannot read input picture file '{path_s}'"
        )
        .unwrap();
        return (1, stdout, stderr, None);
    }

    let mut picture = WebPPicture::default();
    assert!(webp_picture_init(&mut picture));
    picture.use_argb = i32::from(config.lossless != 0);
    let mut meta = WebpMetadata::default();
    if !read_webp(
        data,
        &mut picture,
        true,
        if want_meta { Some(&mut meta) } else { None },
    ) {
        writeln!(
            stderr,
            "Error! Could not process file {path_s}\nError! Cannot read input picture file '{path_s}'"
        )
        .unwrap();
        return (1, stdout, stderr, None);
    }

    let encoded = Rc::new(RefCell::new(Vec::new()));
    {
        let out_ref = Rc::clone(&encoded);
        picture.writer = Some(Box::new(move |chunk_bytes: &[u8]| {
            out_ref.borrow_mut().extend_from_slice(chunk_bytes);
            true
        }));
        if !webp_encode(&config, &mut picture) {
            return (1, stdout, stderr, None);
        }
        picture.writer = None;
    }
    let encoded = encoded.borrow().clone();

    let has_any = (keep_icc && meta.iccp.as_ref().is_some_and(|v| !v.is_empty()))
        || (keep_exif && meta.exif.as_ref().is_some_and(|v| !v.is_empty()))
        || (keep_xmp && meta.xmp.as_ref().is_some_and(|v| !v.is_empty()));
    if !has_any {
        return (0, stdout, stderr, Some(encoded));
    }

    let src_data = WebPData {
        bytes: Cow::Borrowed(&encoded),
    };
    let Some(mut mux) = webp_mux_create_internal(&src_data, 1, WEBP_MUX_ABI_VERSION) else {
        return (1, stdout, stderr, None);
    };
    if keep_icc
        && let Some(iccp) = meta.iccp.as_deref().filter(|v| !v.is_empty())
        && webp_mux_set_chunk(
            &mut mux,
            b"ICCP",
            &WebPData {
                bytes: Cow::Borrowed(iccp),
            },
            1,
        )
        .is_err()
    {
        return (1, stdout, stderr, None);
    }
    if keep_exif
        && let Some(exif) = meta.exif.as_deref().filter(|v| !v.is_empty())
        && webp_mux_set_chunk(
            &mut mux,
            b"EXIF",
            &WebPData {
                bytes: Cow::Borrowed(exif),
            },
            1,
        )
        .is_err()
    {
        return (1, stdout, stderr, None);
    }
    if keep_xmp
        && let Some(xmp) = meta.xmp.as_deref().filter(|v| !v.is_empty())
        && webp_mux_set_chunk(
            &mut mux,
            b"XMP ",
            &WebPData {
                bytes: Cow::Borrowed(xmp),
            },
            1,
        )
        .is_err()
    {
        return (1, stdout, stderr, None);
    }
    let Ok(assembled) = webp_mux_assemble(&mut mux) else {
        return (1, stdout, stderr, None);
    };
    (0, stdout, stderr, Some(assembled.bytes.into_owned()))
}

#[test]
fn cwebp_metadata_pipeline_matches_the_oracle() {
    let test = "cwebp_metadata_pipeline_matches_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let c_tool = oracle.tool("cwebp");
    let directory = work_dir("wp14_conformance_cwebp_meta");
    let inputs_dir = directory.join("inputs");
    std::fs::create_dir_all(&inputs_dir).unwrap();
    let mut inputs = write_all(
        &inputs_dir,
        &[("still_with_metadata".to_owned(), still_with_metadata())],
    );
    let animated: Vec<(String, Vec<u8>)> = synthetic_animations()
        .into_iter()
        .filter(|(name, _)| name == "metadata" || name == "still_alpha")
        .collect();
    inputs.extend(write_all(&inputs_dir, &animated));
    for name in ["lossy_alpha1.webp", "lossless_vec_1_0.webp"] {
        inputs.push((name.to_owned(), oracle::test_data().join(name)));
    }

    let c_cwd = directory.join("c");
    let mut runs = 0usize;
    for (name, path) in &inputs {
        let bytes = std::fs::read(path).unwrap();
        let path_s = path.to_str().unwrap();
        for metadata in ["all", "icc", "exif,xmp", "none"] {
            for (lossless, extra) in [
                (false, &["-q", "60"][..]),
                (true, &["-lossless", "-m", "1"]),
            ] {
                let mut c_args = vec!["-quiet", "-metadata", metadata];
                c_args.extend_from_slice(extra);
                c_args.extend_from_slice(&[path_s, "-o", "c.webp"]);
                let (c_code, c_stdout, c_stderr, c_files) =
                    run_oracle_in_dir(&c_tool, &c_cwd, &c_args);
                let (r_code, r_stdout, r_stderr, rust_bytes) =
                    rust_cwebp_with_metadata(path, &bytes, metadata, lossless);
                let mut r_files = BTreeMap::new();
                if let Some(out) = rust_bytes {
                    r_files.insert("c.webp".to_owned(), out);
                }
                assert_eq!(
                    Some(r_code),
                    c_code,
                    "{test}: {name} -metadata {metadata} {extra:?} exit code mismatch"
                );
                assert_eq!(
                    r_stdout, c_stdout,
                    "{test}: {name} -metadata {metadata} {extra:?} stdout mismatch"
                );
                assert_eq!(
                    r_stderr, c_stderr,
                    "{test}: {name} -metadata {metadata} {extra:?} stderr mismatch"
                );
                assert_eq!(
                    r_files, c_files,
                    "{test}: {name} -metadata {metadata} {extra:?} written file map differs"
                );
                if name == "still_with_metadata" && metadata == "all" {
                    let out = r_files.get("c.webp").expect("c.webp written");
                    for tag in [b"ICCP", b"EXIF", b"XMP "] {
                        assert!(out.windows(4).any(|w| w == tag), "missing {tag:?}");
                    }
                }
                runs += 1;
            }
        }
    }
    assert_eq!(runs, 40);
    eprintln!("{test}: compared {runs} metadata-preserving encode runs (exit/stdout/stderr/files)");
}
