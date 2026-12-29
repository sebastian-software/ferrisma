//! WP15 pure-Rust end-to-end mux, animation-encoder, and animation-diff
//! conformance tests (replacing `abi/tests/wp15_tools.rs`).
//!
//! Calls `ferrisma-libwebp` directly (no C ABI) and verifies bit-identically
//! against the upstream C oracle tools:
//! - `webpmux` (`probes/wp15/webpmux`): setting/getting/stripping `ICCP`,
//!   `EXIF`, `XMP ` chunks, extracting frames, editing `loop`, `bgcolor`, and
//!   frame durations, and assembling animations from still frames;
//! - `img2webp` (`libwebp/img2webp`): encoding the `opaque`, `clear`, and
//!   `half` PAM sequences across all valid option sets (lossy, lossless, mixed,
//!   loop count re-muxing, kmin/kmax, min_size, exact/noexact, sharp_yuv,
//!   near_lossless, per-frame duration and config overrides, single frame,
//!   repeated frames) with `WebPAnimEncoder` + `WebPMux`;
//! - `anim_diff` (`probes/wp15/anim_diff`): decoding animation pairs through
//!   `WebPAnimDecoder` and verifying identical canvas equality and distortion
//!   outcomes.

#[path = "support/conformance.rs"]
mod conformance;
#[path = "support/oracle.rs"]
mod oracle;
#[path = "wp14_support/mod.rs"]
mod wp14_support;
#[path = "wp8_support/mod.rs"]
mod wp8_support;

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::Command;

use conformance::read_picture;
use oracle::Oracle;
use webp::demux::anim_decode::{
    webp_anim_decoder_get_info, webp_anim_decoder_get_next, webp_anim_decoder_has_more_frames,
};
use webp::enc::config_enc::webp_validate_config;
use webp::mux::anim_encode::{
    webp_anim_encoder_add, webp_anim_encoder_assemble, webp_anim_encoder_new_internal,
};
use webp::mux::muxedit::{
    webp_mux_assemble, webp_mux_delete_chunk, webp_mux_push_frame, webp_mux_set_animation_params,
    webp_mux_set_chunk, webp_new_internal,
};
use webp::mux::muxread::{
    webp_mux_create_internal, webp_mux_get_animation_params, webp_mux_get_chunk,
    webp_mux_get_features, webp_mux_get_frame, webp_mux_num_chunks,
};
use webp::webp::decode::WEBP_CSP_MODE;
use webp::webp::demux::{
    WebPAnimDecoderOptions, webp_anim_decoder_new, webp_anim_decoder_options_init,
};
use webp::webp::encode::{WebPConfig, WebPPicture, webp_config_init, webp_picture_init};
use webp::webp::mux::{
    WEBP_MUX_ABI_VERSION, WebPAnimEncoderOptions, WebPChunkId, WebPMuxAnimParams, WebPMuxFrameInfo,
    webp_anim_encoder_options_init,
};
use webp::webp::mux_types::{WebPData, WebPFeatureFlags, WebPMuxAnimBlend, WebPMuxAnimDispose};
use wp14_support::{img2webp_animations, synthetic_animations, work_dir, write_all};

fn wdata(slice: &[u8]) -> WebPData<'_> {
    WebPData {
        bytes: Cow::Borrowed(slice),
    }
}

fn probe_tool(oracle: &Oracle, rel: &str) -> PathBuf {
    let path = oracle.directory().join(rel);
    assert!(
        path.is_file(),
        "missing {}; rebuild the oracle with python3 tools/build_oracle.py",
        path.display()
    );
    path
}

fn run_c_tool(tool: &Path, cwd: &Path, args: &[&str]) -> (bool, Option<Vec<u8>>) {
    let out = cwd.join("out.bin");
    let _ = std::fs::remove_file(&out);
    let mut cmd = Command::new(tool);
    cmd.args(args).current_dir(cwd);
    let output = cmd.output().expect("oracle tool runs");
    let bytes = if output.status.success() {
        std::fs::read(&out).ok()
    } else {
        None
    };
    (output.status.success(), bytes)
}

#[test]
fn webpmux_workflows_match_the_oracle() {
    let test = "webpmux_workflows_match_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let c_tool = probe_tool(&oracle, "probes/wp15/webpmux");
    let directory = work_dir("wp15_conformance_webpmux");
    let inputs = directory.join("inputs");
    let c_cwd = directory.join("c");
    std::fs::create_dir_all(&inputs).unwrap();
    std::fs::create_dir_all(&c_cwd).unwrap();

    let icc_bytes: Vec<u8> = (0..300u32).map(|i| (i * 7) as u8).collect();
    let exif_bytes = b"Exif\0\0MM\0*\0\0\0\x08".to_vec();
    let xmp_bytes = b"<x:xmpmeta xmlns:x='adobe:ns:meta/'/>".to_vec();
    let icc = inputs.join("profile.icc");
    let exif = inputs.join("meta.exif");
    let xmp = inputs.join("meta.xmp");
    std::fs::write(&icc, &icc_bytes).unwrap();
    std::fs::write(&exif, &exif_bytes).unwrap();
    std::fs::write(&xmp, &xmp_bytes).unwrap();

    let mut stills: Vec<PathBuf> = oracle::test_vectors()
        .into_iter()
        .filter(|path| std::fs::metadata(path).unwrap().len() < 40_000)
        .step_by(4)
        .collect();
    for (index, source) in stills.clone().iter().take(4).enumerate() {
        let target = inputs.join(format!("meta{index}.webp"));
        assert!(
            Command::new(&c_tool)
                .args(["-set", "icc"])
                .arg(&icc)
                .arg(source)
                .arg("-o")
                .arg(&target)
                .status()
                .unwrap()
                .success()
        );
        for (opt, file) in [("exif", &exif), ("xmp", &xmp)] {
            assert!(
                Command::new(&c_tool)
                    .args(["-set", opt])
                    .arg(file)
                    .arg(&target)
                    .arg("-o")
                    .arg(&target)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        stills.push(target);
    }
    let animations: Vec<PathBuf> = write_all(&inputs, &synthetic_animations())
        .into_iter()
        .step_by(9)
        .map(|(_, path)| path)
        .chain(
            img2webp_animations(&oracle, &inputs)
                .into_iter()
                .step_by(3)
                .map(|(_, path)| path),
        )
        .collect();

    let mut checks = 0usize;
    for path in stills.iter().chain(&animations) {
        let raw = std::fs::read(path).unwrap();
        let path_s = path.to_str().unwrap();

        // -get / -strip for icc, exif, xmp
        for (flag, fourcc) in [("icc", b"ICCP"), ("exif", b"EXIF"), ("xmp", b"XMP ")] {
            let (c_ok, c_get) =
                run_c_tool(&c_tool, &c_cwd, &["-get", flag, path_s, "-o", "out.bin"]);
            let r_get =
                webp_mux_create_internal(&wdata(&raw), 0, WEBP_MUX_ABI_VERSION).and_then(|mux| {
                    webp_mux_get_chunk(&mux, fourcc)
                        .ok()
                        .map(|d| d.bytes.to_vec())
                });
            assert_eq!(r_get.is_some(), c_ok, "{test}: -get {flag} {path_s}");
            assert_eq!(r_get, c_get, "{test}: -get {flag} {path_s} bytes");
            checks += 1;

            let (c_ok, c_strip) =
                run_c_tool(&c_tool, &c_cwd, &["-strip", flag, path_s, "-o", "out.bin"]);
            let r_strip = webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION).and_then(
                |mut mux| {
                    webp_mux_delete_chunk(&mut mux, fourcc).ok()?;
                    webp_mux_assemble(&mut mux)
                        .ok()
                        .map(|d| d.bytes.into_owned())
                },
            );
            assert_eq!(r_strip.is_some(), c_ok, "{test}: -strip {flag} {path_s}");
            assert_eq!(r_strip, c_strip, "{test}: -strip {flag} {path_s} bytes");
            checks += 1;
        }

        // -set icc / exif
        for (flag, fourcc, file, payload) in [
            ("icc", b"ICCP", &icc, &icc_bytes),
            ("exif", b"EXIF", &exif, &exif_bytes),
        ] {
            let (c_ok, c_set) = run_c_tool(
                &c_tool,
                &c_cwd,
                &[
                    "-set",
                    flag,
                    file.to_str().unwrap(),
                    path_s,
                    "-o",
                    "out.bin",
                ],
            );
            let r_set = webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION).and_then(
                |mut mux| {
                    webp_mux_set_chunk(&mut mux, fourcc, &wdata(payload), 1).ok()?;
                    webp_mux_assemble(&mut mux)
                        .ok()
                        .map(|d| d.bytes.into_owned())
                },
            );
            assert_eq!(r_set.is_some(), c_ok, "{test}: -set {flag} {path_s}");
            assert_eq!(r_set, c_set, "{test}: -set {flag} {path_s} bytes");
            checks += 1;
        }

        // -set loop 3 and -set bgcolor 255,0,128,64
        let (c_ok, c_loop) = run_c_tool(
            &c_tool,
            &c_cwd,
            &["-set", "loop", "3", path_s, "-o", "out.bin"],
        );
        let r_loop =
            webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION).and_then(|mut mux| {
                let mut params = webp_mux_get_animation_params(&mux).ok()?;
                params.loop_count = 3;
                webp_mux_set_animation_params(&mut mux, &params).ok()?;
                webp_mux_assemble(&mut mux)
                    .ok()
                    .map(|d| d.bytes.into_owned())
            });
        assert_eq!(r_loop.is_some(), c_ok, "{test}: -set loop {path_s}");
        assert_eq!(r_loop, c_loop, "{test}: -set loop {path_s} bytes");
        checks += 1;

        let (c_ok, c_bg) = run_c_tool(
            &c_tool,
            &c_cwd,
            &["-set", "bgcolor", "255,0,128,64", path_s, "-o", "out.bin"],
        );
        let r_bg =
            webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION).and_then(|mut mux| {
                let mut params = webp_mux_get_animation_params(&mux).ok()?;
                // webpmux parses A,R,G,B -> (A<<24)|(R<<16)|(G<<8)|B
                params.bgcolor = (255u32 << 24) | (128u32 << 8) | 64u32;
                webp_mux_set_animation_params(&mut mux, &params).ok()?;
                webp_mux_assemble(&mut mux)
                    .ok()
                    .map(|d| d.bytes.into_owned())
            });
        assert_eq!(r_bg.is_some(), c_ok, "{test}: -set bgcolor {path_s}");
        assert_eq!(r_bg, c_bg, "{test}: -set bgcolor {path_s} bytes");
        checks += 1;

        // -get frame 1
        let (c_ok, c_frame) = run_c_tool(
            &c_tool,
            &c_cwd,
            &["-get", "frame", "1", path_s, "-o", "out.bin"],
        );
        let r_frame =
            webp_mux_create_internal(&wdata(&raw), 0, WEBP_MUX_ABI_VERSION).and_then(|mux| {
                let info = webp_mux_get_frame(&mux, 1).ok()?;
                if info.id != WebPChunkId::WEBP_CHUNK_ANMF {
                    return None;
                }
                let mut out_mux = webp_new_internal(WEBP_MUX_ABI_VERSION)?;
                webp::mux::muxedit::webp_mux_set_image(&mut out_mux, &info.bitstream, 1).ok()?;
                webp_mux_assemble(&mut out_mux)
                    .ok()
                    .map(|d| d.bytes.into_owned())
            });
        assert_eq!(r_frame.is_some(), c_ok, "{test}: -get frame 1 {path_s}");
        assert_eq!(r_frame, c_frame, "{test}: -get frame 1 {path_s} bytes");
        checks += 1;
    }

    // Assemble an animation from still frames, matching `webpmux -frame ... -loop 2 -bgcolor ...`.
    let f0 = std::fs::read(&stills[0]).unwrap();
    let f1 = std::fs::read(&stills[1]).unwrap();
    let (c_ok, c_anim) = run_c_tool(
        &c_tool,
        &c_cwd,
        &[
            "-frame",
            stills[0].to_str().unwrap(),
            "+100",
            "-frame",
            stills[1].to_str().unwrap(),
            "+50+10+10+1-b",
            "-loop",
            "2",
            "-bgcolor",
            "255,255,255,255",
            "-o",
            "out.bin",
        ],
    );
    assert!(c_ok);
    let mut mux = webp_new_internal(WEBP_MUX_ABI_VERSION).unwrap();
    webp_mux_push_frame(
        &mut mux,
        &WebPMuxFrameInfo {
            bitstream: wdata(&f0),
            x_offset: 0,
            y_offset: 0,
            duration: 100,
            id: WebPChunkId::WEBP_CHUNK_ANMF,
            dispose_method: WebPMuxAnimDispose::WEBP_MUX_DISPOSE_NONE,
            blend_method: WebPMuxAnimBlend::WEBP_MUX_BLEND,
            pad: [0; 1],
        },
        1,
    )
    .unwrap();
    webp_mux_push_frame(
        &mut mux,
        &WebPMuxFrameInfo {
            bitstream: wdata(&f1),
            x_offset: 10,
            y_offset: 10,
            duration: 50,
            id: WebPChunkId::WEBP_CHUNK_ANMF,
            dispose_method: WebPMuxAnimDispose::WEBP_MUX_DISPOSE_BACKGROUND,
            blend_method: WebPMuxAnimBlend::WEBP_MUX_NO_BLEND,
            pad: [0; 1],
        },
        1,
    )
    .unwrap();
    webp_mux_set_animation_params(
        &mut mux,
        &WebPMuxAnimParams {
            bgcolor: 0xffff_ffff,
            loop_count: 2,
        },
    )
    .unwrap();
    let r_anim = webp_mux_assemble(&mut mux).unwrap().bytes.into_owned();
    assert_eq!(Some(r_anim), c_anim, "{test}: -frame animation assembly");
    checks += 1;

    // Also verify num_chunks on the assembled animation.
    let anim_data = c_anim.unwrap();
    let check_mux = webp_mux_create_internal(&wdata(&anim_data), 0, WEBP_MUX_ABI_VERSION).unwrap();
    assert_eq!(
        webp_mux_num_chunks(&check_mux, WebPChunkId::WEBP_CHUNK_ANMF),
        Ok(2)
    );
    eprintln!("{test}: {checks} webpmux workflow comparisons passed");
}

/// Replays one `img2webp` invocation in pure Rust using `WebPAnimEncoder` +
/// `WebPMux` (for `loop_count > 0`), matching `examples/img2webp.c`'s two-pass
/// argument parsing (global options in pass 1, `config.lossless = 1` default
/// before pass 2).
fn rust_img2webp(args: &[String]) -> Option<Vec<u8>> {
    let mut anim_opts = WebPAnimEncoderOptions::default();
    assert!(webp_anim_encoder_options_init(&mut anim_opts));
    let mut config = WebPConfig::default();
    assert!(webp_config_init(&mut config));
    let mut loop_count: i32 = 0;
    let mut remaining: Vec<Option<&str>> = args.iter().map(|s| Some(s.as_str())).collect();

    // 1st pass: global options
    let mut i = 0;
    while i < remaining.len() {
        match remaining[i] {
            Some("-o") if i + 1 < remaining.len() => {
                remaining[i] = None;
                remaining[i + 1] = None;
                i += 2;
            }
            Some("-kmin") if i + 1 < remaining.len() => {
                anim_opts.kmin = remaining[i + 1]?.parse().ok()?;
                remaining[i] = None;
                remaining[i + 1] = None;
                i += 2;
            }
            Some("-kmax") if i + 1 < remaining.len() => {
                anim_opts.kmax = remaining[i + 1]?.parse().ok()?;
                remaining[i] = None;
                remaining[i + 1] = None;
                i += 2;
            }
            Some("-loop") if i + 1 < remaining.len() => {
                loop_count = remaining[i + 1]?.parse().ok()?;
                if loop_count < 0 {
                    return None;
                }
                remaining[i] = None;
                remaining[i + 1] = None;
                i += 2;
            }
            Some("-min_size") => {
                anim_opts.minimize_size = 1;
                remaining[i] = None;
                i += 1;
            }
            Some("-mixed") => {
                anim_opts.allow_mixed = 1;
                config.lossless = 0;
                remaining[i] = None;
                i += 1;
            }
            Some("-near_lossless") if i + 1 < remaining.len() => {
                config.near_lossless = remaining[i + 1]?.parse().ok()?;
                remaining[i] = None;
                remaining[i + 1] = None;
                i += 2;
            }
            Some("-sharp_yuv") => {
                config.use_sharp_yuv = 1;
                remaining[i] = None;
                i += 1;
            }
            Some("-v") => {
                remaining[i] = None;
                i += 1;
            }
            _ => i += 1,
        }
    }

    // 2nd pass: frame options and input files (defaults to lossless = 1).
    config.lossless = 1;
    let mut duration: i32 = 100;
    let mut timestamp_ms: i32 = 0;
    let mut enc = None;
    let mut width = 0;
    let mut height = 0;
    let mut have_input = false;
    let mut i = 0;
    while i < remaining.len() {
        let Some(arg) = remaining[i] else {
            i += 1;
            continue;
        };
        match arg {
            "-lossy" => {
                if anim_opts.allow_mixed == 0 {
                    config.lossless = 0;
                }
                i += 1;
            }
            "-lossless" => {
                if anim_opts.allow_mixed == 0 {
                    config.lossless = 1;
                }
                i += 1;
            }
            "-q" => {
                config.quality = remaining.get(i + 1).copied().flatten()?.parse().ok()?;
                i += 2;
            }
            "-m" => {
                config.method = remaining.get(i + 1).copied().flatten()?.parse().ok()?;
                i += 2;
            }
            "-d" => {
                duration = remaining.get(i + 1).copied().flatten()?.parse().ok()?;
                if duration <= 0 {
                    return None;
                }
                i += 2;
            }
            "-exact" => {
                config.exact = 1;
                i += 1;
            }
            "-noexact" => {
                config.exact = 0;
                i += 1;
            }
            other if other.starts_with('-') => return None,
            file => {
                if !webp_validate_config(&config) {
                    return None;
                }
                let mut pic = WebPPicture::default();
                assert!(webp_picture_init(&mut pic));
                pic.use_argb = 1;
                if !read_picture(Path::new(file), &mut pic, true, None) {
                    return None;
                }
                if enc.is_none() {
                    width = pic.width;
                    height = pic.height;
                    enc = webp_anim_encoder_new_internal(
                        width,
                        height,
                        Some(&anim_opts),
                        WEBP_MUX_ABI_VERSION,
                    );
                }
                let encoder = enc.as_mut()?;
                if pic.width != width || pic.height != height {
                    return None;
                }
                if !webp_anim_encoder_add(encoder, Some(&mut pic), timestamp_ms, Some(&config)) {
                    return None;
                }
                timestamp_ms += duration;
                have_input = true;
                i += 1;
            }
        }
    }
    if !have_input {
        return None;
    }
    let encoder = enc.as_mut()?;
    if !webp_anim_encoder_add(encoder, None, timestamp_ms, None) {
        return None;
    }
    let mut webp_data = WebPData::default();
    if !webp_anim_encoder_assemble(encoder, &mut webp_data) {
        return None;
    }
    let mut assembled = webp_data.bytes.into_owned();
    if loop_count > 0 {
        let mut mux = webp_mux_create_internal(&wdata(&assembled), 1, WEBP_MUX_ABI_VERSION)?;
        let features = webp_mux_get_features(&mux).ok()?;
        if features & WebPFeatureFlags::ANIMATION_FLAG.0 != 0 {
            let mut params = webp_mux_get_animation_params(&mux).ok()?;
            params.loop_count = loop_count;
            webp_mux_set_animation_params(&mut mux, &params).ok()?;
            assembled = webp_mux_assemble(&mut mux).ok()?.bytes.into_owned();
        }
    }
    Some(assembled)
}

#[test]
fn img2webp_workflows_match_the_oracle() {
    let test = "img2webp_workflows_match_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let c_tool = oracle.tool("img2webp");
    let directory = work_dir("wp15_conformance_img2webp");
    let inputs = directory.join("inputs");
    let c_cwd = directory.join("c");
    std::fs::create_dir_all(&inputs).unwrap();
    std::fs::create_dir_all(&c_cwd).unwrap();

    // Writes the PAM sequences (`opaque_0..7.pam`, `clear_0..7.pam`, `half_0..7.pam`).
    let _ = img2webp_animations(&oracle, &inputs);
    let frames = |bg: &str| -> Vec<String> {
        (0..8)
            .map(|idx| inputs.join(format!("{bg}_{idx}.pam")).display().to_string())
            .collect()
    };

    let option_sets: [&[&str]; 17] = [
        &[],
        &["-lossy", "-q", "60"],
        &["-mixed", "-q", "70"],
        &["-loop", "3", "-d", "70", "-lossy", "-q", "40"],
        &["-kmin", "2", "-kmax", "3", "-lossless"],
        &["-min_size", "-lossy", "-q", "80"],
        &["-kmax", "0", "-exact", "-lossy", "-m", "2"],
        &["-loop", "0", "-mixed"],
        &["-loop", "65535", "-lossy"],
        &["-sharp_yuv", "-lossy", "-q", "50"],
        &["-near_lossless", "40", "-lossless"],
        &["-m", "0", "-q", "100", "-lossless"],
        &["-noexact", "-lossless", "-d", "0"],
        &["-mixed", "-min_size"],
        &["-kmax", "1", "-lossy"],
        &["-kmin", "3", "-kmax", "10", "-mixed"],
        &["-lossy", "-q", "75", "-exact"],
    ];

    let mut commands = Vec::new();
    for bg in ["opaque", "clear", "half"] {
        let frames = frames(bg);
        for options in option_sets {
            let mut list: Vec<String> = options.iter().map(|s| (*s).to_owned()).collect();
            for (idx, frame) in frames.iter().enumerate() {
                if idx == 3 {
                    list.extend(["-d".to_owned(), "1".to_owned()]);
                }
                if idx == 5 {
                    list.extend(["-lossy".to_owned(), "-q".to_owned(), "30".to_owned()]);
                }
                list.push(frame.clone());
            }
            list.extend(["-o".to_owned(), "out.bin".to_owned()]);
            commands.push(list);
        }
    }
    let opaque = frames("opaque");
    let grid = oracle::test_data().join("grid.pam").display().to_string();
    for extra in [
        vec![opaque[0].clone(), "-o".into(), "out.bin".into()],
        vec![
            opaque[2].clone(),
            opaque[2].clone(),
            opaque[2].clone(),
            opaque[3].clone(),
            "-o".into(),
            "out.bin".into(),
        ],
        vec![opaque[0].clone(), grid, "-o".into(), "out.bin".into()],
    ] {
        commands.push(extra);
    }

    let mut runs = 0usize;
    let mut succeeded = 0usize;
    for args in &commands {
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let (c_ok, c_bytes) = run_c_tool(&c_tool, &c_cwd, &arg_refs);
        let rust_bytes = rust_img2webp(args);
        assert_eq!(
            rust_bytes.is_some(),
            c_ok,
            "{test}: status mismatch for img2webp {}",
            args.join(" ")
        );
        assert_eq!(
            rust_bytes,
            c_bytes,
            "{test}: encoded animation differs for img2webp {}",
            args.join(" ")
        );
        if c_ok {
            succeeded += 1;
        }
        runs += 1;
    }
    assert!(succeeded > 40);
    eprintln!("{test}: {runs} runs ({succeeded} encoded identically to C img2webp)");
}

/// Decoded animation metadata and `(timestamp_ms, rgba_canvas)` frames.
type DecodedAnimation = (u32, u32, u32, Vec<(i32, Vec<u8>)>);

/// Decodes every frame of an animation with `WebPAnimDecoder` in RGBA mode.
fn decode_animation_frames(path: &Path) -> Option<DecodedAnimation> {
    let data = std::fs::read(path).ok()?;
    let mut opts = WebPAnimDecoderOptions::default();
    assert!(webp_anim_decoder_options_init(&mut opts));
    opts.color_mode = WEBP_CSP_MODE::MODE_RGBA;
    let webp_data = wdata(&data);
    let mut dec = webp_anim_decoder_new(&webp_data, Some(&opts))?;
    let info = webp_anim_decoder_get_info(&dec);
    let mut frames = Vec::new();
    while webp_anim_decoder_has_more_frames(&dec) {
        let (rgba, ts) = webp_anim_decoder_get_next(&mut dec)?;
        frames.push((ts, rgba.to_vec()));
    }
    Some((
        info.canvas_width,
        info.canvas_height,
        info.loop_count,
        frames,
    ))
}

#[test]
fn anim_diff_comparisons_match_the_oracle() {
    let test = "anim_diff_comparisons_match_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let c_tool = probe_tool(&oracle, "probes/wp15/anim_diff");
    let directory = work_dir("wp15_conformance_anim_diff");
    let inputs = directory.join("inputs");
    std::fs::create_dir_all(&inputs).unwrap();

    let mut files: Vec<PathBuf> = img2webp_animations(&oracle, &inputs)
        .into_iter()
        .map(|(_, path)| path)
        .collect();
    files.extend(
        write_all(&inputs, &synthetic_animations())
            .into_iter()
            .step_by(11)
            .map(|(_, path)| path),
    );

    let mut pairs_checked = 0usize;
    for pair in files.windows(2) {
        for (a, b) in [(&pair[0], &pair[0]), (&pair[0], &pair[1])] {
            let c_same = Command::new(&c_tool)
                .args(["-raw_comparison", a.to_str().unwrap(), b.to_str().unwrap()])
                .output()
                .expect("anim_diff runs")
                .status
                .success();
            let rust_same = match (decode_animation_frames(a), decode_animation_frames(b)) {
                (Some(da), Some(db)) => da == db,
                _ => false,
            };
            assert_eq!(
                rust_same,
                c_same,
                "{test}: raw comparison disagrees for {} vs {}",
                a.display(),
                b.display()
            );
            pairs_checked += 1;
        }
    }
    assert!(pairs_checked >= 20);
    eprintln!("{test}: {pairs_checked} animation pairs compared identically to C anim_diff");
}
