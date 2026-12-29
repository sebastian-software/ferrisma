//! WP14 pure-Rust end-to-end animation decoder and metadata conformance tests
//! (replacing `abi/tests/wp14_tools.rs` and the large-vector still-image cases
//! of `abi/tests/wp14_abi.rs`).
//!
//! Calls `ferrisma-libwebp` directly (no C ABI) and verifies:
//! - `AnimationDecoder` (`webp::api::decode`) and `webp::demux::anim_decode`
//!   against the C oracle's `probes/wp14/anim_dump` PAM outputs on every
//!   synthetic animation, `img2webp` animation, and test vector;
//! - every remaining large still-image vector (> 200,000 pixels, including
//!   `bryce.webp` and `lossless_big_random_alpha.webp` in release builds)
//!   through `WebPAnimDecoder` against `probes/wp14/anim`;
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
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use conformance::{WebpMetadata, parse_pam_rgba, read_webp};
use oracle::Oracle;
use webp::api::decode::{AnimationDecoder, AnimationMode, AnimationOptions};
use webp::dec::webp_dec::webp_get_info;
use webp::enc::webp_enc::webp_encode;
use webp::mux::muxedit::{webp_mux_assemble, webp_mux_set_chunk};
use webp::mux::muxread::webp_mux_create_internal;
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

/// Runs the C oracle's `anim_dump -folder <cwd> -prefix frame_ -pam <file>` and
/// returns `Some(sorted_pam_files)` on success, or `None` on failure.
fn run_oracle_anim_dump(
    tool: &Path,
    cwd: &Path,
    input: &Path,
) -> Option<BTreeMap<String, Vec<u8>>> {
    std::fs::create_dir_all(cwd).unwrap();
    for entry in std::fs::read_dir(cwd).unwrap() {
        let _ = std::fs::remove_file(entry.unwrap().path());
    }
    let output = Command::new(tool)
        .args(["-folder", ".", "-prefix", "frame_", "-pam"])
        .arg(input)
        .current_dir(cwd)
        .output()
        .expect("anim_dump runs");
    if !output.status.success() {
        for entry in std::fs::read_dir(cwd).unwrap() {
            let _ = std::fs::remove_file(entry.unwrap().path());
        }
        return None;
    }
    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(cwd).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        files.insert(name, std::fs::read(&path).unwrap());
        std::fs::remove_file(&path).unwrap();
    }
    Some(files)
}

#[test]
fn anim_dump_frames_match_the_oracle() {
    let test = "anim_dump_frames_match_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let c_tool = anim_dump_tool(&oracle);
    let directory = work_dir("wp14_conformance_anim_dump");
    let inputs_dir = directory.join("inputs");
    std::fs::create_dir_all(&inputs_dir).unwrap();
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
    let mut decoded_files = 0usize;
    let mut decoded_frames = 0usize;
    let mut failed_files = 0usize;
    for (name, path) in &files {
        let bytes = std::fs::read(path).unwrap();
        let c_pams = run_oracle_anim_dump(&c_tool, &c_cwd, path);
        let options = AnimationOptions {
            mode: AnimationMode::Rgba,
            multithreaded: false,
        };
        let rust_frames: Option<Vec<(usize, usize, Vec<u8>)>> =
            AnimationDecoder::new(&bytes, options)
                .ok()
                .and_then(|mut dec| {
                    let info = dec.info();
                    let w = info.canvas_width as usize;
                    let h = info.canvas_height as usize;
                    let mut frames = Vec::new();
                    while dec.has_more_frames() {
                        match dec.next_frame() {
                            Ok(Some(frame)) => {
                                let mut rgba = frame.canvas.to_vec();
                                // `anim_util.c` calls CleanupTransparentPixels before dumping.
                                for px in rgba.as_chunks_mut::<4>().0 {
                                    if px[3] == 0 {
                                        px[0] = 0;
                                        px[1] = 0;
                                        px[2] = 0;
                                    }
                                }
                                frames.push((w, h, rgba));
                            }
                            Ok(None) => break,
                            Err(_) => return None,
                        }
                    }
                    Some(frames)
                });

        assert_eq!(
            rust_frames.is_some(),
            c_pams.is_some(),
            "{test}: {name}: success/failure disagrees with anim_dump"
        );
        if let (Some(rust_frames), Some(c_pams)) = (rust_frames, c_pams) {
            assert_eq!(
                rust_frames.len(),
                c_pams.len(),
                "{test}: {name}: frame count differs"
            );
            for (idx, ((rw, rh, r_rgba), (fname, pam))) in
                rust_frames.iter().zip(&c_pams).enumerate()
            {
                let (cw, ch, c_rgba) = parse_pam_rgba(pam);
                assert_eq!(
                    (*rw, *rh),
                    (cw, ch),
                    "{test}: {name} frame {idx} ({fname}): dimensions differ"
                );
                assert_eq!(
                    *r_rgba, c_rgba,
                    "{test}: {name} frame {idx} ({fname}): canvas pixels differ"
                );
                decoded_frames += 1;
            }
            decoded_files += 1;
        } else {
            failed_files += 1;
        }
    }
    assert!(decoded_files > 0 && decoded_frames > 0 && failed_files > 0);
    eprintln!("{test}: {decoded_files} decoded ({decoded_frames} frames), {failed_files} failed");
}

#[test]
fn large_still_vectors_match_the_c_animation_decoder() {
    let test = "large_still_vectors_match_the_c_animation_decoder";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    // Covers the still vectors above `wp14_anim_decode`'s 200,000-pixel cap.
    // The two multi-megapixel files run in release builds (as `wp14_abi` did
    // through its release-compiled staticlib).
    let mut commands = Vec::new();
    for (index, path) in oracle::test_vectors().into_iter().enumerate() {
        let name = path.file_name().unwrap().to_str().unwrap();
        if cfg!(debug_assertions)
            && (name == "bryce.webp" || name == "lossless_big_random_alpha.webp")
        {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let (mut width, mut height) = (0, 0);
        if webp_get_info(&bytes, Some(&mut width), Some(&mut height))
            && i64::from(width) * i64::from(height) > 200_000
        {
            commands.push(AnimCommand {
                mode: MODES[index % 4],
                threads: (index % 2) as i32,
                reset: 1,
                dump: 0,
                path,
            });
        }
    }
    assert!(
        !commands.is_empty(),
        "{test}: expected > 200k-pixel vectors"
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
    eprintln!("{test}: compared {} large still vectors", commands.len());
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

/// Runs the `cwebp -metadata` pipeline in pure Rust: demux metadata + decode +
/// encode + attach selected metadata chunks through `WebPMux`.
fn rust_cwebp_with_metadata(data: &[u8], metadata_opt: &str, lossless: bool) -> Option<Vec<u8>> {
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
        return None;
    }

    let encoded = Rc::new(RefCell::new(Vec::new()));
    {
        let out_ref = Rc::clone(&encoded);
        picture.writer = Some(Box::new(move |chunk_bytes: &[u8]| {
            out_ref.borrow_mut().extend_from_slice(chunk_bytes);
            true
        }));
        if !webp_encode(&config, &mut picture) {
            return None;
        }
        picture.writer = None;
    }
    let encoded = encoded.borrow().clone();

    let has_any = (keep_icc && meta.iccp.as_ref().is_some_and(|v| !v.is_empty()))
        || (keep_exif && meta.exif.as_ref().is_some_and(|v| !v.is_empty()))
        || (keep_xmp && meta.xmp.as_ref().is_some_and(|v| !v.is_empty()));
    if !has_any {
        return Some(encoded);
    }

    let src_data = WebPData {
        bytes: Cow::Borrowed(&encoded),
    };
    let mut mux = webp_mux_create_internal(&src_data, 1, WEBP_MUX_ABI_VERSION)?;
    if keep_icc && let Some(iccp) = meta.iccp.as_deref().filter(|v| !v.is_empty()) {
        webp_mux_set_chunk(
            &mut mux,
            b"ICCP",
            &WebPData {
                bytes: Cow::Borrowed(iccp),
            },
            1,
        )
        .ok()?;
    }
    if keep_exif && let Some(exif) = meta.exif.as_deref().filter(|v| !v.is_empty()) {
        webp_mux_set_chunk(
            &mut mux,
            b"EXIF",
            &WebPData {
                bytes: Cow::Borrowed(exif),
            },
            1,
        )
        .ok()?;
    }
    if keep_xmp && let Some(xmp) = meta.xmp.as_deref().filter(|v| !v.is_empty()) {
        webp_mux_set_chunk(
            &mut mux,
            b"XMP ",
            &WebPData {
                bytes: Cow::Borrowed(xmp),
            },
            1,
        )
        .ok()?;
    }
    let assembled = webp_mux_assemble(&mut mux).ok()?;
    Some(assembled.bytes.into_owned())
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

    let c_out = directory.join("c.webp");
    let mut runs = 0usize;
    for (name, path) in &inputs {
        let bytes = std::fs::read(path).unwrap();
        for metadata in ["all", "icc", "exif,xmp", "none"] {
            for (lossless, extra) in [
                (false, &["-q", "60"][..]),
                (true, &["-lossless", "-m", "1"]),
            ] {
                let _ = std::fs::remove_file(&c_out);
                let output = Command::new(&c_tool)
                    .args(["-quiet", "-metadata", metadata])
                    .args(extra)
                    .arg(path)
                    .arg("-o")
                    .arg(&c_out)
                    .output()
                    .expect("cwebp runs");
                let c_bytes = if output.status.success() {
                    Some(std::fs::read(&c_out).unwrap())
                } else {
                    None
                };
                let rust_bytes = rust_cwebp_with_metadata(&bytes, metadata, lossless);
                assert_eq!(
                    rust_bytes.is_some(),
                    c_bytes.is_some(),
                    "{test}: {name} -metadata {metadata} {extra:?} status mismatch"
                );
                assert_eq!(
                    rust_bytes, c_bytes,
                    "{test}: {name} -metadata {metadata} {extra:?} bytes differ"
                );
                if name == "still_with_metadata" && metadata == "all" {
                    let out = rust_bytes.as_ref().unwrap();
                    for tag in [b"ICCP", b"EXIF", b"XMP "] {
                        assert!(out.windows(4).any(|w| w == tag), "missing {tag:?}");
                    }
                }
                runs += 1;
            }
        }
    }
    assert_eq!(runs, 40);
    eprintln!("{test}: compared {runs} metadata-preserving encode runs");
}
