//! WP15 pure-Rust end-to-end mux, animation-encoder, and animation-diff
//! conformance tests (replacing `abi/tests/wp15_tools.rs`).
//!
//! Calls `ferrisma-libwebp` directly (no C ABI) and verifies bit-identically
//! against the upstream C oracle tools:
//! - `webpmux` (`probes/wp15/webpmux`): `-info`, `-get`/`-strip`/`-set` for
//!   `ICCP`, `EXIF`, `XMP ` (including empty XMP), `-get frame` (`0`, `1`, `2`,
//!   `99`), `-set loop` (`3`, invalid `70000`), `-set bgcolor`, both
//!   `-duration` edit workflows (`50` and `70,2` + `30,1,0`), all four `-frame`
//!   animation assembly cases, argument files, `-version`, help/CLI errors,
//!   exact `WebPMuxError` variant assertions, and empty-file verification on
//!   failure;
//! - `img2webp` (`libwebp/img2webp`): all 22 option sets across the `opaque`,
//!   `clear`, and `half` PAM sequences (including `-v` verbose stderr comparison,
//!   invalid options, and all single/repeated/mismatch/no-input/no-output/
//!   trailing-option/help cases);
//! - `anim_diff` (`probes/wp15/anim_diff`): default premultiplied comparisons,
//!   `-raw_comparison`, `-min_psnr`, `-max_diff` frame minimization,
//!   `-dump_frames` PAM output, background color comparison, still-image pairs,
//!   `-version`, help/CLI errors, and distinct exit codes (`0`, `1`, `2`).

#[path = "support/conformance.rs"]
mod conformance;
#[path = "support/oracle.rs"]
mod oracle;
#[path = "wp14_support/mod.rs"]
mod wp14_support;
#[path = "wp8_support/mod.rs"]
mod wp8_support;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use conformance::{read_picture, write_pam_rgba};
use oracle::Oracle;
use webp::dec::vp8_dec::webp_get_decoder_version;
use webp::demux::anim_decode::{
    webp_anim_decoder_get_info, webp_anim_decoder_get_next, webp_anim_decoder_has_more_frames,
};
use webp::demux::demux::webp_get_demux_version;
use webp::enc::config_enc::webp_validate_config;
use webp::enc::webp_enc::webp_get_encoder_version;
use webp::mux::anim_encode::{
    webp_anim_encoder_add, webp_anim_encoder_assemble, webp_anim_encoder_new_internal,
};
use webp::mux::muxedit::{
    webp_mux_assemble, webp_mux_delete_chunk, webp_mux_push_frame, webp_mux_set_animation_params,
    webp_mux_set_chunk, webp_mux_set_image, webp_new_internal,
};
use webp::mux::muxinternal::webp_get_mux_version;
use webp::mux::muxread::{
    webp_mux_create_internal, webp_mux_get_animation_params, webp_mux_get_canvas_size,
    webp_mux_get_chunk, webp_mux_get_features, webp_mux_get_frame, webp_mux_num_chunks,
};
use webp::webp::decode::{WEBP_CSP_MODE, WebPBitstreamFeatures, webp_get_features};
use webp::webp::demux::{
    WebPAnimDecoderOptions, webp_anim_decoder_new, webp_anim_decoder_options_init,
};
use webp::webp::encode::{WebPConfig, WebPPicture, webp_config_init, webp_picture_init};
use webp::webp::mux::{
    WEBP_MUX_ABI_VERSION, WebPAnimEncoderOptions, WebPChunkId, WebPMuxAnimParams, WebPMuxError,
    WebPMuxFrameInfo, webp_anim_encoder_options_init,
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

fn collect_files(root: &Path, dir: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_files(root, &path, files);
            std::fs::remove_dir(&path).unwrap();
        } else {
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            files.insert(name, std::fs::read(&path).unwrap());
            std::fs::remove_file(&path).unwrap();
        }
    }
}

/// Runs `tool` in an empty directory `cwd` and captures `(exit_code, stdout,
/// stderr, all_written_files)` — collecting files even on non-zero exit so
/// partial outputs on failure are never ignored.
fn run_c_tool(
    tool: &Path,
    cwd: &Path,
    args: &[&str],
) -> (Option<i32>, String, String, BTreeMap<String, Vec<u8>>) {
    std::fs::create_dir_all(cwd).unwrap();
    let mut leftover = BTreeMap::new();
    collect_files(cwd, cwd, &mut leftover);
    let output = Command::new(tool)
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("oracle tool runs");
    let mut files = BTreeMap::new();
    collect_files(cwd, cwd, &mut files);
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        files,
    )
}

/// Parses `ERROR (WEBP_MUX_...):` from C `webpmux`'s stderr into the exact
/// `WebPMuxError` variant so failures are checked by error code, not just bool.
fn parse_c_mux_error(stderr: &str) -> Option<WebPMuxError> {
    let start = stderr.find("ERROR (")? + "ERROR (".len();
    let end = start + stderr[start..].find(')')?;
    match &stderr[start..end] {
        "WEBP_MUX_NOT_FOUND" => Some(WebPMuxError::WEBP_MUX_NOT_FOUND),
        "WEBP_MUX_INVALID_ARGUMENT" => Some(WebPMuxError::WEBP_MUX_INVALID_ARGUMENT),
        "WEBP_MUX_BAD_DATA" => Some(WebPMuxError::WEBP_MUX_BAD_DATA),
        "WEBP_MUX_MEMORY_ERROR" => Some(WebPMuxError::WEBP_MUX_MEMORY_ERROR),
        "WEBP_MUX_NOT_ENOUGH_DATA" => Some(WebPMuxError::WEBP_MUX_NOT_ENOUGH_DATA),
        _ => None,
    }
}

/// Asserts that a Rust `Result<Vec<u8>, WebPMuxError>` matches a C `webpmux`
/// invocation: exit status, exact output file map (even on failure), and exact
/// `WebPMuxError` variant whenever C reported one.
fn assert_mux_result(
    ctx: &str,
    rust: Result<Vec<u8>, WebPMuxError>,
    c_code: Option<i32>,
    c_stderr: &str,
    c_files: &BTreeMap<String, Vec<u8>>,
) {
    let c_ok = c_code == Some(0);
    assert_eq!(
        rust.is_ok(),
        c_ok,
        "{ctx}: status mismatch (rust={rust:?}, c_code={c_code:?}, c_stderr={c_stderr})"
    );
    match rust {
        Ok(bytes) => {
            let mut expected = BTreeMap::new();
            expected.insert("out.bin".to_owned(), bytes);
            assert_eq!(*c_files, expected, "{ctx}: output files differ");
        }
        Err(err) => {
            assert!(
                c_files.is_empty(),
                "{ctx}: failed C webpmux unexpectedly wrote files: {:?}",
                c_files.keys().collect::<Vec<_>>()
            );
            if let Some(c_err) = parse_c_mux_error(c_stderr) {
                assert_eq!(
                    err, c_err,
                    "{ctx}: WebPMuxError variant differs (c_stderr={c_stderr})"
                );
            }
        }
    }
}

/// Formats `DisplayInfo` matching `examples/webpmux.c`.
fn rust_webpmux_info(raw: &[u8]) -> Result<String, WebPMuxError> {
    let mux = webp_mux_create_internal(&wdata(raw), 1, WEBP_MUX_ABI_VERSION)
        .ok_or(WebPMuxError::WEBP_MUX_BAD_DATA)?;
    let (width, height) = webp_mux_get_canvas_size(&mux)?;
    let mut out = String::new();
    writeln!(out, "Canvas size: {width} x {height}").unwrap();
    let flag = webp_mux_get_features(&mux)?;
    if flag == 0 {
        writeln!(out, "No features present.").unwrap();
        return Ok(out);
    }
    write!(out, "Features present:").unwrap();
    if flag & WebPFeatureFlags::ANIMATION_FLAG.0 != 0 {
        write!(out, " animation").unwrap();
    }
    if flag & WebPFeatureFlags::ICCP_FLAG.0 != 0 {
        write!(out, " ICC profile").unwrap();
    }
    if flag & WebPFeatureFlags::EXIF_FLAG.0 != 0 {
        write!(out, " EXIF metadata").unwrap();
    }
    if flag & WebPFeatureFlags::XMP_FLAG.0 != 0 {
        write!(out, " XMP metadata").unwrap();
    }
    if flag & WebPFeatureFlags::ALPHA_FLAG.0 != 0 {
        write!(out, " transparency").unwrap();
    }
    writeln!(out).unwrap();

    if flag & WebPFeatureFlags::ANIMATION_FLAG.0 != 0 {
        let params = webp_mux_get_animation_params(&mux)?;
        writeln!(
            out,
            "Background color : 0x{:08X}  Loop Count : {}",
            params.bgcolor, params.loop_count
        )
        .unwrap();
        let n_frames = webp_mux_num_chunks(&mux, WebPChunkId::WEBP_CHUNK_ANMF)?;
        writeln!(out, "Number of frames: {n_frames}").unwrap();
        if n_frames > 0 {
            writeln!(
                out,
                "No.: width height alpha x_offset y_offset duration   dispose blend image_size  compression"
            )
            .unwrap();
            for i in 1..=n_frames {
                let frame = webp_mux_get_frame(&mux, i as u32)?;
                let mut features = WebPBitstreamFeatures::default();
                webp_get_features(&frame.bitstream.bytes, &mut features)
                    .map_err(|_| WebPMuxError::WEBP_MUX_BAD_DATA)?;
                let alpha = if features.has_alpha != 0 { "yes" } else { "no" };
                let dispose = if frame.dispose_method == WebPMuxAnimDispose::WEBP_MUX_DISPOSE_NONE {
                    "none"
                } else {
                    "background"
                };
                let blend = if frame.blend_method == WebPMuxAnimBlend::WEBP_MUX_BLEND {
                    "yes"
                } else {
                    "no"
                };
                let compression = match features.format {
                    1 => "lossy",
                    2 => "lossless",
                    _ => "undefined",
                };
                writeln!(
                    out,
                    "{i:3}: {:5} {:5} {alpha:>5} {:8} {:8} {:8} {dispose:>10} {blend:>5} {:10} {compression:>11}",
                    features.width,
                    features.height,
                    frame.x_offset,
                    frame.y_offset,
                    frame.duration,
                    frame.bitstream.bytes.len(),
                )
                .unwrap();
            }
        }
    }

    if flag & WebPFeatureFlags::ICCP_FLAG.0 != 0 {
        let icc = webp_mux_get_chunk(&mux, b"ICCP")?;
        writeln!(out, "Size of the ICC profile data: {}", icc.bytes.len()).unwrap();
    }
    if flag & WebPFeatureFlags::EXIF_FLAG.0 != 0 {
        let exif = webp_mux_get_chunk(&mux, b"EXIF")?;
        writeln!(out, "Size of the EXIF metadata: {}", exif.bytes.len()).unwrap();
    }
    if flag & WebPFeatureFlags::XMP_FLAG.0 != 0 {
        let xmp = webp_mux_get_chunk(&mux, b"XMP ")?;
        writeln!(out, "Size of the XMP metadata: {}", xmp.bytes.len()).unwrap();
    }
    if (flag & WebPFeatureFlags::ALPHA_FLAG.0 != 0)
        && (flag & WebPFeatureFlags::ANIMATION_FLAG.0 == 0)
    {
        let image = webp_mux_get_frame(&mux, 1)?;
        writeln!(
            out,
            "Size of the image (with alpha): {}",
            image.bitstream.bytes.len()
        )
        .unwrap();
    }
    Ok(out)
}

/// Replays `webpmux -duration ...` matching `ACTION_DURATION` in `webpmux.c`.
fn rust_webpmux_duration(
    raw: &[u8],
    specs: &[(i32, Option<i32>, Option<i32>)],
) -> Result<Vec<u8>, WebPMuxError> {
    let mut mux = webp_mux_create_internal(&wdata(raw), 1, WEBP_MUX_ABI_VERSION)
        .ok_or(WebPMuxError::WEBP_MUX_BAD_DATA)?;
    let num_frames = webp_mux_num_chunks(&mux, WebPChunkId::WEBP_CHUNK_ANMF)?;
    if num_frames == 0 {
        return webp_mux_assemble(&mut mux).map(|d| d.bytes.into_owned());
    }
    let mut new_mux =
        webp_new_internal(WEBP_MUX_ABI_VERSION).ok_or(WebPMuxError::WEBP_MUX_MEMORY_ERROR)?;
    if let Ok(params) = webp_mux_get_animation_params(&mux) {
        webp_mux_set_animation_params(&mut new_mux, &params)?;
    }
    for fourcc in [b"ICCP", b"EXIF", b"XMP "] {
        if let Ok(meta) = webp_mux_get_chunk(&mux, fourcc)
            && !meta.bytes.is_empty()
        {
            webp_mux_set_chunk(&mut new_mux, fourcc, meta, 1)?;
        }
    }
    let mut durations = vec![-1i32; num_frames as usize];
    for &(duration, start_opt, end_opt) in specs {
        if duration < 0 {
            return Err(WebPMuxError::WEBP_MUX_INVALID_ARGUMENT);
        }
        let (start, end) = match start_opt {
            None => (1, num_frames),
            Some(s) => {
                let s = s.clamp(1, num_frames);
                let e = match end_opt {
                    None => s,
                    Some(0) => num_frames,
                    Some(e) => e.min(num_frames),
                };
                (s, e)
            }
        };
        for k in start..=end {
            durations[(k - 1) as usize] = duration;
        }
    }
    for i in 1..=num_frames {
        let mut frame = webp_mux_get_frame(&mux, i as u32)?;
        if frame.id != WebPChunkId::WEBP_CHUNK_ANMF {
            return Err(WebPMuxError::WEBP_MUX_NOT_FOUND);
        }
        if durations[(i - 1) as usize] >= 0 {
            frame.duration = durations[(i - 1) as usize];
        }
        webp_mux_push_frame(&mut new_mux, &frame, 1)?;
    }
    webp_mux_assemble(&mut new_mux).map(|d| d.bytes.into_owned())
}

/// Frame specification for `rust_webpmux_frames`.
struct FrameSpec<'a> {
    bytes: &'a [u8],
    duration: i32,
    x_offset: i32,
    y_offset: i32,
    dispose: WebPMuxAnimDispose,
    blend: WebPMuxAnimBlend,
}

fn rust_webpmux_frames(
    frames: &[FrameSpec<'_>],
    loop_count: i32,
    bgcolor: u32,
) -> Result<Vec<u8>, WebPMuxError> {
    let mut mux =
        webp_new_internal(WEBP_MUX_ABI_VERSION).ok_or(WebPMuxError::WEBP_MUX_MEMORY_ERROR)?;
    for f in frames {
        webp_mux_push_frame(
            &mut mux,
            &WebPMuxFrameInfo {
                bitstream: wdata(f.bytes),
                x_offset: f.x_offset,
                y_offset: f.y_offset,
                duration: f.duration,
                id: WebPChunkId::WEBP_CHUNK_ANMF,
                dispose_method: f.dispose,
                blend_method: f.blend,
                pad: [0; 1],
            },
            1,
        )?;
    }
    webp_mux_set_animation_params(
        &mut mux,
        &WebPMuxAnimParams {
            bgcolor,
            loop_count,
        },
    )?;
    webp_mux_assemble(&mut mux).map(|d| d.bytes.into_owned())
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

    // Verify `-version` matches `webp_get_mux_version()`.
    let (v_code, v_out, _, v_files) = run_c_tool(&c_tool, &c_cwd, &["-version"]);
    assert_eq!(v_code, Some(0));
    assert!(v_files.is_empty());
    let mv = webp_get_mux_version();
    assert_eq!(
        v_out,
        format!("{}.{}.{}\n", (mv >> 16) & 0xff, (mv >> 8) & 0xff, mv & 0xff),
        "{test}: webpmux -version mismatch"
    );

    let icc_bytes: Vec<u8> = (0..300u32).map(|i| (i * 7) as u8).collect();
    let exif_bytes = b"Exif\0\0MM\0*\0\0\0\x08".to_vec();
    let xmp_bytes = b"<x:xmpmeta xmlns:x='adobe:ns:meta/'/>".to_vec();
    let empty_bytes: Vec<u8> = Vec::new();
    let icc = inputs.join("profile.icc");
    let exif = inputs.join("meta.exif");
    let xmp = inputs.join("meta.xmp");
    let empty = inputs.join("empty.bin");
    std::fs::write(&icc, &icc_bytes).unwrap();
    std::fs::write(&exif, &exif_bytes).unwrap();
    std::fs::write(&xmp, &xmp_bytes).unwrap();
    std::fs::write(&empty, &empty_bytes).unwrap();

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
    let mut exact_err_checks = 0usize;
    for path in stills.iter().chain(&animations) {
        let raw = std::fs::read(path).unwrap();
        let path_s = path.to_str().unwrap();

        // -info
        let (c_code, c_stdout, _, c_files) = run_c_tool(&c_tool, &c_cwd, &["-info", path_s]);
        let r_info = rust_webpmux_info(&raw);
        assert_eq!(r_info.is_ok(), c_code == Some(0), "{test}: -info {path_s}");
        assert!(c_files.is_empty(), "{test}: -info wrote files");
        if let Ok(r_stdout) = r_info {
            assert_eq!(r_stdout, c_stdout, "{test}: -info {path_s} stdout");
        }
        checks += 1;

        // -get / -strip for icc, exif, xmp
        for (flag, fourcc) in [("icc", b"ICCP"), ("exif", b"EXIF"), ("xmp", b"XMP ")] {
            let (c_code, _, c_stderr, c_files) =
                run_c_tool(&c_tool, &c_cwd, &["-get", flag, path_s, "-o", "out.bin"]);
            let r_get: Result<Vec<u8>, WebPMuxError> =
                webp_mux_create_internal(&wdata(&raw), 0, WEBP_MUX_ABI_VERSION)
                    .ok_or(WebPMuxError::WEBP_MUX_BAD_DATA)
                    .and_then(|mux| webp_mux_get_chunk(&mux, fourcc).map(|d| d.bytes.to_vec()));
            if parse_c_mux_error(&c_stderr).is_some() {
                exact_err_checks += 1;
            }
            assert_mux_result(
                &format!("{test}: -get {flag} {path_s}"),
                r_get,
                c_code,
                &c_stderr,
                &c_files,
            );
            checks += 1;

            let (c_code, _, c_stderr, c_files) =
                run_c_tool(&c_tool, &c_cwd, &["-strip", flag, path_s, "-o", "out.bin"]);
            let r_strip: Result<Vec<u8>, WebPMuxError> =
                webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION)
                    .ok_or(WebPMuxError::WEBP_MUX_BAD_DATA)
                    .and_then(|mut mux| {
                        webp_mux_delete_chunk(&mut mux, fourcc)?;
                        webp_mux_assemble(&mut mux).map(|d| d.bytes.into_owned())
                    });
            if parse_c_mux_error(&c_stderr).is_some() {
                exact_err_checks += 1;
            }
            assert_mux_result(
                &format!("{test}: -strip {flag} {path_s}"),
                r_strip,
                c_code,
                &c_stderr,
                &c_files,
            );
            checks += 1;
        }

        // -get frame 0, 1, 2, 99 (explicitly asserts WEBP_MUX_NOT_FOUND on 99 / stills)
        for (nth_str, nth) in [("0", 0u32), ("1", 1), ("2", 2), ("99", 99)] {
            let (c_code, _, c_stderr, c_files) = run_c_tool(
                &c_tool,
                &c_cwd,
                &["-get", "frame", nth_str, path_s, "-o", "out.bin"],
            );
            let r_frame: Result<Vec<u8>, WebPMuxError> =
                webp_mux_create_internal(&wdata(&raw), 0, WEBP_MUX_ABI_VERSION)
                    .ok_or(WebPMuxError::WEBP_MUX_BAD_DATA)
                    .and_then(|mux| {
                        let info = webp_mux_get_frame(&mux, nth)?;
                        if info.id != WebPChunkId::WEBP_CHUNK_ANMF {
                            return Err(WebPMuxError::WEBP_MUX_NOT_FOUND);
                        }
                        let mut out_mux = webp_new_internal(WEBP_MUX_ABI_VERSION)
                            .ok_or(WebPMuxError::WEBP_MUX_MEMORY_ERROR)?;
                        webp_mux_set_image(&mut out_mux, &info.bitstream, 1)?;
                        webp_mux_assemble(&mut out_mux).map(|d| d.bytes.into_owned())
                    });
            if nth == 99 && c_code != Some(0) && parse_c_mux_error(&c_stderr).is_some() {
                assert_eq!(
                    r_frame,
                    Err(WebPMuxError::WEBP_MUX_NOT_FOUND),
                    "{test}: frame 99 must return WEBP_MUX_NOT_FOUND on {path_s}"
                );
            }
            if parse_c_mux_error(&c_stderr).is_some() {
                exact_err_checks += 1;
            }
            assert_mux_result(
                &format!("{test}: -get frame {nth_str} {path_s}"),
                r_frame,
                c_code,
                &c_stderr,
                &c_files,
            );
            checks += 1;
        }

        // -set icc / exif / empty xmp
        for (flag, fourcc, file, payload) in [
            ("icc", b"ICCP", &icc, &icc_bytes),
            ("exif", b"EXIF", &exif, &exif_bytes),
            ("xmp", b"XMP ", &empty, &empty_bytes),
        ] {
            let (c_code, _, c_stderr, c_files) = run_c_tool(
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
            let r_set: Result<Vec<u8>, WebPMuxError> =
                webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION)
                    .ok_or(WebPMuxError::WEBP_MUX_BAD_DATA)
                    .and_then(|mut mux| {
                        webp_mux_set_chunk(&mut mux, fourcc, &wdata(payload), 1)?;
                        webp_mux_assemble(&mut mux).map(|d| d.bytes.into_owned())
                    });
            if parse_c_mux_error(&c_stderr).is_some() {
                exact_err_checks += 1;
            }
            assert_mux_result(
                &format!("{test}: -set {flag} {path_s}"),
                r_set,
                c_code,
                &c_stderr,
                &c_files,
            );
            checks += 1;
        }

        // -set loop 3 and invalid -set loop 70000
        for (loop_str, loop_count) in [("3", 3i32), ("70000", 70_000)] {
            let (c_code, _, c_stderr, c_files) = run_c_tool(
                &c_tool,
                &c_cwd,
                &["-set", "loop", loop_str, path_s, "-o", "out.bin"],
            );
            let r_loop: Result<Vec<u8>, WebPMuxError> =
                webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION)
                    .ok_or(WebPMuxError::WEBP_MUX_BAD_DATA)
                    .and_then(|mut mux| {
                        let mut params = webp_mux_get_animation_params(&mux)?;
                        params.loop_count = loop_count;
                        webp_mux_set_animation_params(&mut mux, &params)?;
                        webp_mux_assemble(&mut mux).map(|d| d.bytes.into_owned())
                    });
            if loop_count == 70_000 && c_code != Some(0) {
                assert!(
                    matches!(
                        r_loop,
                        Err(WebPMuxError::WEBP_MUX_INVALID_ARGUMENT
                            | WebPMuxError::WEBP_MUX_NOT_FOUND
                            | WebPMuxError::WEBP_MUX_BAD_DATA)
                    ),
                    "{test}: unexpected error for loop 70000: {r_loop:?}"
                );
            }
            assert_mux_result(
                &format!("{test}: -set loop {loop_str} {path_s}"),
                r_loop,
                c_code,
                &c_stderr,
                &c_files,
            );
            checks += 1;
        }

        // -set bgcolor 255,0,128,64
        let (c_code, _, c_stderr, c_files) = run_c_tool(
            &c_tool,
            &c_cwd,
            &["-set", "bgcolor", "255,0,128,64", path_s, "-o", "out.bin"],
        );
        let r_bg: Result<Vec<u8>, WebPMuxError> =
            webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION)
                .ok_or(WebPMuxError::WEBP_MUX_BAD_DATA)
                .and_then(|mut mux| {
                    let mut params = webp_mux_get_animation_params(&mux)?;
                    params.bgcolor = (255u32 << 24) | (128u32 << 8) | 64u32;
                    webp_mux_set_animation_params(&mut mux, &params)?;
                    webp_mux_assemble(&mut mux).map(|d| d.bytes.into_owned())
                });
        assert_mux_result(
            &format!("{test}: -set bgcolor {path_s}"),
            r_bg,
            c_code,
            &c_stderr,
            &c_files,
        );
        checks += 1;

        // -duration 50
        let (c_code, _, c_stderr, c_files) = run_c_tool(
            &c_tool,
            &c_cwd,
            &["-duration", "50", path_s, "-o", "out.bin"],
        );
        let r_dur1 = rust_webpmux_duration(&raw, &[(50, None, None)]);
        assert_mux_result(
            &format!("{test}: -duration 50 {path_s}"),
            r_dur1,
            c_code,
            &c_stderr,
            &c_files,
        );
        checks += 1;

        // -duration 70,2 -duration 30,1,0
        let (c_code, _, c_stderr, c_files) = run_c_tool(
            &c_tool,
            &c_cwd,
            &[
                "-duration",
                "70,2",
                "-duration",
                "30,1,0",
                path_s,
                "-o",
                "out.bin",
            ],
        );
        let r_dur2 = rust_webpmux_duration(&raw, &[(70, Some(2), None), (30, Some(1), Some(0))]);
        assert_mux_result(
            &format!("{test}: -duration 70,2 30,1,0 {path_s}"),
            r_dur2,
            c_code,
            &c_stderr,
            &c_files,
        );
        checks += 1;
    }

    // All four `-frame` animation assembly cases from the former `wp15_tools.rs`.
    let frame_bytes: Vec<Vec<u8>> = stills
        .iter()
        .take(6)
        .map(|p| std::fs::read(p).unwrap())
        .collect();
    let frame_paths: Vec<&str> = stills.iter().take(6).map(|p| p.to_str().unwrap()).collect();
    let anim0_bytes = std::fs::read(&animations[0]).unwrap();
    let anim0_path = animations[0].to_str().unwrap();

    // Case 1: 2 frames + loop 2 + bgcolor 255,255,255,255
    let (c_code, _, c_stderr, c_files) = run_c_tool(
        &c_tool,
        &c_cwd,
        &[
            "-frame",
            frame_paths[0],
            "+100",
            "-frame",
            frame_paths[1],
            "+50+10+10+1-b",
            "-loop",
            "2",
            "-bgcolor",
            "255,255,255,255",
            "-o",
            "out.bin",
        ],
    );
    let r_anim1 = rust_webpmux_frames(
        &[
            FrameSpec {
                bytes: &frame_bytes[0],
                duration: 100,
                x_offset: 0,
                y_offset: 0,
                dispose: WebPMuxAnimDispose::WEBP_MUX_DISPOSE_NONE,
                blend: WebPMuxAnimBlend::WEBP_MUX_BLEND,
            },
            FrameSpec {
                bytes: &frame_bytes[1],
                duration: 50,
                x_offset: 10,
                y_offset: 10,
                dispose: WebPMuxAnimDispose::WEBP_MUX_DISPOSE_BACKGROUND,
                blend: WebPMuxAnimBlend::WEBP_MUX_NO_BLEND,
            },
        ],
        2,
        0xffff_ffff,
    );
    assert_mux_result(
        &format!("{test}: -frame case 1"),
        r_anim1.clone(),
        c_code,
        &c_stderr,
        &c_files,
    );
    checks += 1;

    // Case 2: odd offsets + duration 16777216 (> MAX_DURATION -> WEBP_MUX_INVALID_ARGUMENT)
    let (c_code, _, c_stderr, c_files) = run_c_tool(
        &c_tool,
        &c_cwd,
        &[
            "-frame",
            frame_paths[2],
            "+0+3+5",
            "-frame",
            frame_paths[3],
            "+16777216",
            "-o",
            "out.bin",
        ],
    );
    let r_anim2 = rust_webpmux_frames(
        &[
            FrameSpec {
                bytes: &frame_bytes[2],
                duration: 0,
                x_offset: 3,
                y_offset: 5,
                dispose: WebPMuxAnimDispose::WEBP_MUX_DISPOSE_NONE,
                blend: WebPMuxAnimBlend::WEBP_MUX_BLEND,
            },
            FrameSpec {
                bytes: &frame_bytes[3],
                duration: 16_777_216,
                x_offset: 0,
                y_offset: 0,
                dispose: WebPMuxAnimDispose::WEBP_MUX_DISPOSE_NONE,
                blend: WebPMuxAnimBlend::WEBP_MUX_BLEND,
            },
        ],
        0,
        0xffff_ffff,
    );
    assert_eq!(r_anim2, Err(WebPMuxError::WEBP_MUX_INVALID_ARGUMENT));
    assert_mux_result(
        &format!("{test}: -frame case 2"),
        r_anim2,
        c_code,
        &c_stderr,
        &c_files,
    );
    checks += 1;

    // Case 3: 3 frames with odd offsets and explicit blend/dispose
    let (c_code, _, c_stderr, c_files) = run_c_tool(
        &c_tool,
        &c_cwd,
        &[
            "-frame",
            frame_paths[4],
            "+20+0+0+0+b",
            "-frame",
            frame_paths[5],
            "+20+1+1+1",
            "-frame",
            frame_paths[4],
            "+20",
            "-o",
            "out.bin",
        ],
    );
    let r_anim3 = rust_webpmux_frames(
        &[
            FrameSpec {
                bytes: &frame_bytes[4],
                duration: 20,
                x_offset: 0,
                y_offset: 0,
                dispose: WebPMuxAnimDispose::WEBP_MUX_DISPOSE_NONE,
                blend: WebPMuxAnimBlend::WEBP_MUX_BLEND,
            },
            FrameSpec {
                bytes: &frame_bytes[5],
                duration: 20,
                x_offset: 1,
                y_offset: 1,
                dispose: WebPMuxAnimDispose::WEBP_MUX_DISPOSE_BACKGROUND,
                blend: WebPMuxAnimBlend::WEBP_MUX_BLEND,
            },
            FrameSpec {
                bytes: &frame_bytes[4],
                duration: 20,
                x_offset: 0,
                y_offset: 0,
                dispose: WebPMuxAnimDispose::WEBP_MUX_DISPOSE_NONE,
                blend: WebPMuxAnimBlend::WEBP_MUX_BLEND,
            },
        ],
        0,
        0xffff_ffff,
    );
    assert_mux_result(
        &format!("{test}: -frame case 3"),
        r_anim3,
        c_code,
        &c_stderr,
        &c_files,
    );
    checks += 1;

    // Case 4: animations[0] +10
    let (c_code, _, c_stderr, c_files) = run_c_tool(
        &c_tool,
        &c_cwd,
        &["-frame", anim0_path, "+10", "-o", "out.bin"],
    );
    let r_anim4 = rust_webpmux_frames(
        &[FrameSpec {
            bytes: &anim0_bytes,
            duration: 10,
            x_offset: 0,
            y_offset: 0,
            dispose: WebPMuxAnimDispose::WEBP_MUX_DISPOSE_NONE,
            blend: WebPMuxAnimBlend::WEBP_MUX_BLEND,
        }],
        0,
        0xffff_ffff,
    );
    assert_mux_result(
        &format!("{test}: -frame case 4"),
        r_anim4,
        c_code,
        &c_stderr,
        &c_files,
    );
    checks += 1;

    // Argument file, help, and CLI error cases from the former `wp15_tools.rs`.
    let arg_file = inputs.join("args.txt");
    std::fs::write(&arg_file, format!("-info {}\n", frame_paths[0])).unwrap();
    let (c_code, c_stdout, _, c_files) = run_c_tool(&c_tool, &c_cwd, &[arg_file.to_str().unwrap()]);
    assert_eq!(c_code, Some(0));
    assert!(c_files.is_empty());
    assert_eq!(
        rust_webpmux_info(&frame_bytes[0]).unwrap(),
        c_stdout,
        "{test}: argument file -info output differs"
    );
    checks += 1;

    let empty_str = empty.to_str().unwrap();
    for (cli_args, expect_ok) in [
        (&["-h"][..], true),
        (&[][..], false),
        (&["-info"][..], false),
        (&["-get", "icc", frame_paths[0]][..], false),
        (
            &["-set", "loop", "x", frame_paths[0], "-o", "out.bin"][..],
            false,
        ),
        (&["-info", empty_str][..], false),
        (
            &["-strip", "abc", frame_paths[0], "-o", "out.bin"][..],
            false,
        ),
        (&["-info", "missing.webp"][..], false),
    ] {
        let (code, _, _, cli_files) = run_c_tool(&c_tool, &c_cwd, cli_args);
        assert_eq!(
            code == Some(0),
            expect_ok,
            "{test}: webpmux {cli_args:?} exit status"
        );
        assert!(
            cli_files.is_empty(),
            "{test}: webpmux {cli_args:?} wrote unexpected files"
        );
        checks += 1;
    }
    assert_eq!(
        rust_webpmux_info(&empty_bytes),
        Err(WebPMuxError::WEBP_MUX_BAD_DATA)
    );

    let anim_data = r_anim1.unwrap();
    let check_mux = webp_mux_create_internal(&wdata(&anim_data), 0, WEBP_MUX_ABI_VERSION).unwrap();
    assert_eq!(
        webp_mux_num_chunks(&check_mux, WebPChunkId::WEBP_CHUNK_ANMF),
        Ok(2)
    );
    assert!(
        exact_err_checks > 100,
        "expected > 100 exact WebPMuxError checks, got {exact_err_checks}"
    );
    assert!(
        checks > 1_100,
        "expected > 1100 webpmux checks, got {checks}"
    );
    eprintln!(
        "{test}: {checks} webpmux workflow comparisons passed ({exact_err_checks} exact WebPMuxError matches)"
    );
}

/// Replays one `img2webp` invocation in pure Rust using `WebPAnimEncoder` +
/// `WebPMux` (for `loop_count > 0`), matching `examples/img2webp.c`'s two-pass
/// argument parsing. Returns `(ok, written_output_if_dash_o_given, verbose_stderr)`.
fn rust_img2webp(args: &[String]) -> (bool, Option<Vec<u8>>, String) {
    let mut anim_opts = WebPAnimEncoderOptions::default();
    assert!(webp_anim_encoder_options_init(&mut anim_opts));
    let mut config = WebPConfig::default();
    assert!(webp_config_init(&mut config));
    let mut loop_count: i32 = 0;
    let mut output_name: Option<&str> = None;
    let mut verbose = false;
    let mut remaining: Vec<Option<&str>> = args.iter().map(|s| Some(s.as_str())).collect();

    // 1st pass: global options
    let mut i = 0;
    while i < remaining.len() {
        match remaining[i] {
            Some("-o") if i + 1 < remaining.len() => {
                output_name = remaining[i + 1];
                remaining[i] = None;
                remaining[i + 1] = None;
                i += 2;
            }
            Some("-kmin") if i + 1 < remaining.len() => {
                let Some(v) = remaining[i + 1].and_then(|s| s.parse().ok()) else {
                    return (false, None, String::new());
                };
                anim_opts.kmin = v;
                remaining[i] = None;
                remaining[i + 1] = None;
                i += 2;
            }
            Some("-kmax") if i + 1 < remaining.len() => {
                let Some(v) = remaining[i + 1].and_then(|s| s.parse().ok()) else {
                    return (false, None, String::new());
                };
                anim_opts.kmax = v;
                remaining[i] = None;
                remaining[i + 1] = None;
                i += 2;
            }
            Some("-loop") if i + 1 < remaining.len() => {
                let Some(v) = remaining[i + 1].and_then(|s| s.parse().ok()) else {
                    return (false, None, String::new());
                };
                loop_count = v;
                if loop_count < 0 {
                    return (false, None, String::new());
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
                let Some(v) = remaining[i + 1].and_then(|s| s.parse().ok()) else {
                    return (false, None, String::new());
                };
                config.near_lossless = v;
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
                verbose = true;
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
    let mut pic_num = 0usize;
    let mut last_input_idx = 0usize;
    let mut stderr = String::new();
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
                let Some(v) = remaining
                    .get(i + 1)
                    .copied()
                    .flatten()
                    .and_then(|s| s.parse().ok())
                else {
                    return (false, None, stderr);
                };
                config.quality = v;
                i += 2;
            }
            "-m" => {
                let Some(v) = remaining
                    .get(i + 1)
                    .copied()
                    .flatten()
                    .and_then(|s| s.parse().ok())
                else {
                    return (false, None, stderr);
                };
                config.method = v;
                i += 2;
            }
            "-d" => {
                let Some(v) = remaining
                    .get(i + 1)
                    .copied()
                    .flatten()
                    .and_then(|s| s.parse().ok())
                else {
                    return (false, None, stderr);
                };
                duration = v;
                if duration <= 0 {
                    return (false, None, stderr);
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
            other if other.starts_with('-') => return (false, None, stderr),
            file => {
                if !webp_validate_config(&config) {
                    return (false, None, stderr);
                }
                let mut pic = WebPPicture::default();
                assert!(webp_picture_init(&mut pic));
                pic.use_argb = 1;
                if !read_picture(Path::new(file), &mut pic, true, None) {
                    return (false, None, stderr);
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
                let Some(encoder) = enc.as_mut() else {
                    return (false, None, stderr);
                };
                if pic.width != width || pic.height != height {
                    return (false, None, stderr);
                }
                if !webp_anim_encoder_add(encoder, Some(&mut pic), timestamp_ms, Some(&config)) {
                    return (false, None, stderr);
                }
                if verbose {
                    writeln!(
                        stderr,
                        "Added frame #{pic_num:3} at time {timestamp_ms:4} (file: {file})"
                    )
                    .unwrap();
                }
                timestamp_ms += duration;
                pic_num += 1;
                last_input_idx = i;
                i += 1;
            }
        }
    }
    if pic_num == 0 {
        return (false, None, stderr);
    }
    for item in remaining.iter().skip(last_input_idx + 1).flatten() {
        writeln!(
            stderr,
            "Warning: unused option [{item}]! Frame options go before the input frame."
        )
        .unwrap();
    }
    let Some(encoder) = enc.as_mut() else {
        return (false, None, stderr);
    };
    if !webp_anim_encoder_add(encoder, None, timestamp_ms, None) {
        return (false, None, stderr);
    }
    let mut webp_data = WebPData::default();
    if !webp_anim_encoder_assemble(encoder, &mut webp_data) {
        return (false, None, stderr);
    }
    let mut assembled = webp_data.bytes.into_owned();
    if loop_count > 0 {
        let Some(mut mux) = webp_mux_create_internal(&wdata(&assembled), 1, WEBP_MUX_ABI_VERSION)
        else {
            return (false, None, stderr);
        };
        let Ok(features) = webp_mux_get_features(&mux) else {
            return (false, None, stderr);
        };
        if features & WebPFeatureFlags::ANIMATION_FLAG.0 != 0 {
            let Ok(mut params) = webp_mux_get_animation_params(&mux) else {
                return (false, None, stderr);
            };
            params.loop_count = loop_count;
            if webp_mux_set_animation_params(&mut mux, &params).is_err() {
                return (false, None, stderr);
            }
            let Ok(out) = webp_mux_assemble(&mut mux) else {
                return (false, None, stderr);
            };
            assembled = out.bytes.into_owned();
        }
    }
    if let Some(out_name) = output_name {
        write!(stderr, "output file: {out_name}     ").unwrap();
    } else {
        write!(stderr, "[no output file specified]   ").unwrap();
    }
    writeln!(stderr, "[{pic_num} frames, {} bytes].", assembled.len()).unwrap();
    (true, output_name.map(|_| assembled), stderr)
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

    // Sanity-check encoder & mux library versions.
    assert!(webp_get_encoder_version() > 0 && webp_get_mux_version() > 0);

    // Writes the PAM sequences (`opaque_0..7.pam`, `clear_0..7.pam`, `half_0..7.pam`).
    let _ = img2webp_animations(&oracle, &inputs);
    let frames = |bg: &str| -> Vec<String> {
        (0..8)
            .map(|idx| inputs.join(format!("{bg}_{idx}.pam")).display().to_string())
            .collect()
    };

    // All 22 original option sets from `abi/tests/wp15_tools.rs`.
    let option_sets: [&[&str]; 22] = [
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
        &["-v", "-mixed"],
        &["-d", "-5"],
        &["-loop", "-1"],
        &["-unknown"],
        &["-q", "abc"],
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
    // One frame, repeated frame, mismatched dimensions, no input, no output
    // file, and trailing local option.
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
        vec!["-lossy".into(), "-o".into(), "out.bin".into()],
        vec![opaque[0].clone(), opaque[1].clone()],
        vec![
            opaque[0].clone(),
            opaque[1].clone(),
            "-o".into(),
            "out.bin".into(),
            "-lossy".into(),
        ],
    ] {
        commands.push(extra);
    }

    let mut runs = 0usize;
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let mut verbose_checked = 0usize;
    for args in &commands {
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let (c_code, _, c_stderr, c_files) = run_c_tool(&c_tool, &c_cwd, &arg_refs);
        let c_ok = c_code == Some(0);
        let (r_ok, r_bytes, r_stderr) = rust_img2webp(args);
        assert_eq!(
            r_ok,
            c_ok,
            "{test}: status mismatch for img2webp {}",
            args.join(" ")
        );
        let expected_files: BTreeMap<String, Vec<u8>> = r_bytes
            .into_iter()
            .map(|b| ("out.bin".to_owned(), b))
            .collect();
        assert_eq!(
            c_files,
            expected_files,
            "{test}: output files differ for img2webp {}",
            args.join(" ")
        );
        if r_ok {
            assert_eq!(
                r_stderr,
                c_stderr,
                "{test}: stderr diagnostics differ for img2webp {}",
                args.join(" ")
            );
            if args.iter().any(|a| a == "-v") {
                verbose_checked += 1;
            }
            succeeded += 1;
        } else {
            failed += 1;
        }
        runs += 1;
    }
    // Help flag check matching `orig_wp15_tools.rs`.
    let (h_code, _, _, h_files) = run_c_tool(&c_tool, &c_cwd, &["-h"]);
    assert_eq!(h_code, Some(0));
    assert!(h_files.is_empty());

    assert_eq!(runs, 72);
    assert_eq!(verbose_checked, 3);
    assert!(succeeded >= 50 && failed >= 15);
    eprintln!(
        "{test}: {runs} runs ({succeeded} encoded identically to C img2webp, {verbose_checked} verbose stderr matches, {failed} failing)"
    );
}

/// Decoded animation matching `AnimatedImage` in `examples/anim_util.h`.
struct DecodedAnim {
    canvas_width: u32,
    canvas_height: u32,
    loop_count: u32,
    bgcolor: u32,
    frames: Vec<(i32, Vec<u8>)>, // (duration, rgba)
}

/// Decodes a WebP animation matching `ReadAnimatedWebP` in `anim_util.c`
/// (including `CleanupTransparentPixels`, per-frame durations, and optional
/// PAM frame dumping).
fn read_animated_webp(
    path: &Path,
    dumped: Option<&mut BTreeMap<String, Vec<u8>>>,
) -> Option<DecodedAnim> {
    let data = std::fs::read(path).ok()?;
    if !webp::dec::webp_dec::webp_get_info(&data, None, None) {
        return None;
    }
    let mut opts = WebPAnimDecoderOptions::default();
    assert!(webp_anim_decoder_options_init(&mut opts));
    opts.color_mode = WEBP_CSP_MODE::MODE_RGBA;
    let webp_data = wdata(&data);
    let mut dec = webp_anim_decoder_new(&webp_data, Some(&opts))?;
    let info = webp_anim_decoder_get_info(&dec);
    let w = info.canvas_width as usize;
    let h = info.canvas_height as usize;
    let base_name = path.file_name().unwrap().to_str().unwrap();
    let mut prev_ts = 0i32;
    let mut frames = Vec::new();
    let mut dumped = dumped;
    let mut frame_idx = 0u32;
    while webp_anim_decoder_has_more_frames(&dec) {
        let (rgba, ts) = webp_anim_decoder_get_next(&mut dec)?;
        let mut buf = rgba.to_vec();
        for px in buf.as_chunks_mut::<4>().0 {
            if px[3] == 0 {
                px[0] = 0;
                px[1] = 0;
                px[2] = 0;
            }
        }
        if let Some(map) = dumped.as_deref_mut() {
            map.insert(
                format!("{base_name}_frame_{frame_idx}.pam"),
                write_pam_rgba(w, h, &buf, 0, w * 4),
            );
        }
        frames.push((ts - prev_ts, buf));
        prev_ts = ts;
        frame_idx += 1;
    }
    Some(DecodedAnim {
        canvas_width: info.canvas_width,
        canvas_height: info.canvas_height,
        loop_count: info.loop_count,
        bgcolor: info.bgcolor,
        frames,
    })
}

/// Matches `FramesAreSimilar` in `examples/anim_diff.c` (note upstream indexes
/// `rgba[j * stride + i]` as `uint8_t` promoted to `uint32_t`).
fn frames_are_similar(rgba1: &[u8], rgba2: &[u8], width: u32, height: u32, max_diff: i32) -> bool {
    let stride = width as usize * 4;
    for j in 0..height as usize {
        for i in 0..width as usize {
            let offset = j * stride + i;
            let src = u32::from(rgba1[offset]);
            let dst = u32::from(rgba2[offset]);
            let src_a = ((src >> 24) & 0xff) as i32;
            let src_r = ((src >> 16) & 0xff) as i32;
            let src_g = ((src >> 8) & 0xff) as i32;
            let src_b = (src & 0xff) as i32;
            let dst_a = ((dst >> 24) & 0xff) as i32;
            let dst_r = ((dst >> 16) & 0xff) as i32;
            let dst_g = ((dst >> 8) & 0xff) as i32;
            let dst_b = (dst & 0xff) as i32;
            let ok = (src_r * src_a - dst_r * dst_a).abs() <= max_diff * 255
                && (src_g * src_a - dst_g * dst_a).abs() <= max_diff * 255
                && (src_b * src_a - dst_b * dst_a).abs() <= max_diff * 255
                && (src_a - dst_a).abs() <= max_diff;
            if !ok {
                return false;
            }
        }
    }
    true
}

/// Matches `MinimizeAnimationFrames` in `examples/anim_diff.c`.
fn minimize_animation_frames(img: &mut DecodedAnim, max_diff: i32) {
    let mut i = 1usize;
    while i < img.frames.len() {
        let d1 = img.frames[i - 1].0;
        let d2 = img.frames[i].0;
        if d2 > 0 && d1 > i32::MAX - d2 {
            i += 1;
            continue;
        }
        let merge = if max_diff > 0 {
            frames_are_similar(
                &img.frames[i - 1].1,
                &img.frames[i].1,
                img.canvas_width,
                img.canvas_height,
                max_diff,
            )
        } else {
            img.frames[i - 1].1 == img.frames[i].1
        };
        if merge {
            img.frames[i - 1].0 += d2;
            img.frames.remove(i);
        } else {
            i += 1;
        }
    }
}

/// Matches `GetDiffAndPSNR` in `examples/anim_util.c`.
fn get_diff_and_psnr(
    rgba1: &[u8],
    rgba2: &[u8],
    width: u32,
    height: u32,
    premultiply: bool,
) -> (i32, f64) {
    let stride = width as usize * 4;
    let mut f_max_diff = 0.0_f64;
    let mut sse = 0.0_f64;
    let mut accumulate = |v1: f64, v2: f64| {
        let diff = (v1 - v2).abs();
        if diff > f_max_diff {
            f_max_diff = diff;
        }
        sse += diff * diff;
    };
    for y in 0..height as usize {
        for x in (0..stride).step_by(4) {
            let off = y * stride + x;
            let a1 = f64::from(rgba1[off + 3]);
            let a2 = f64::from(rgba2[off + 3]);
            accumulate(a1, a2);
            if !premultiply {
                for k in 0..3 {
                    accumulate(f64::from(rgba1[off + k]), f64::from(rgba2[off + k]));
                }
            } else {
                for k in 0..3 {
                    accumulate(
                        f64::from(rgba1[off + k]) * a1 / 255.0,
                        f64::from(rgba2[off + k]) * a2 / 255.0,
                    );
                }
            }
        }
    }
    let max_diff = f_max_diff as i32;
    let psnr = if max_diff == 0 {
        99.0
    } else {
        sse /= (stride * height as usize) as f64;
        4.342_944_8 * (255.0 * 255.0 / sse).ln()
    };
    (max_diff, psnr)
}

/// Matches `CompareAnimatedImagePair` + `main` exit codes (`0` identical,
/// `1` differ, `2` decode/IO error) in `examples/anim_diff.c`.
fn rust_anim_diff(
    first: &Path,
    second: &Path,
    premultiply: bool,
    min_psnr: f64,
    max_diff: i32,
    dump_frames: bool,
) -> (i32, BTreeMap<String, Vec<u8>>) {
    let mut dumped = BTreeMap::new();
    let Some(mut img1) = read_animated_webp(first, dump_frames.then_some(&mut dumped)) else {
        return (2, dumped);
    };
    minimize_animation_frames(&mut img1, max_diff);
    let Some(mut img2) = read_animated_webp(second, dump_frames.then_some(&mut dumped)) else {
        return (2, dumped);
    };
    minimize_animation_frames(&mut img2, max_diff);

    if img1.canvas_width != img2.canvas_width
        || img1.canvas_height != img2.canvas_height
        || img1.frames.len() != img2.frames.len()
    {
        return (1, dumped);
    }
    let mut ok = true;
    let is_multi = img1.frames.len() > 1;
    if is_multi {
        if img1.loop_count != img2.loop_count {
            ok = false;
        }
        let bg_match = if premultiply
            && ((img1.bgcolor >> 24) & 0xff) == 0
            && ((img2.bgcolor >> 24) & 0xff) == 0
        {
            true
        } else {
            img1.bgcolor == img2.bgcolor
        };
        if !bg_match {
            ok = false;
        }
    }
    for (f1, f2) in img1.frames.iter().zip(&img2.frames) {
        if is_multi && f1.0 != f2.0 {
            ok = false;
        }
        let (diff, psnr) = get_diff_and_psnr(
            &f1.1,
            &f2.1,
            img1.canvas_width,
            img1.canvas_height,
            premultiply,
        );
        if min_psnr > 0.0 {
            if psnr < min_psnr {
                ok = false;
            }
        } else if diff != 0 {
            ok = false;
        }
    }
    (if ok { 0 } else { 1 }, dumped)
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
    let c_cwd = directory.join("c");
    std::fs::create_dir_all(&inputs).unwrap();
    std::fs::create_dir_all(&c_cwd).unwrap();

    // Verify `-version` matches `webp_get_decoder_version()` & `webp_get_demux_version()`.
    let (v_code, v_out, _, v_files) = run_c_tool(&c_tool, &c_cwd, &["-version"]);
    assert_eq!(v_code, Some(0));
    assert!(v_files.is_empty());
    let dec_v = webp_get_decoder_version();
    let dmux_v = webp_get_demux_version();
    assert_eq!(
        v_out,
        format!(
            "WebP Decoder version: {}.{}.{}\nWebP Demux version: {}.{}.{}\n",
            (dec_v >> 16) & 0xff,
            (dec_v >> 8) & 0xff,
            dec_v & 0xff,
            (dmux_v >> 16) & 0xff,
            (dmux_v >> 8) & 0xff,
            dmux_v & 0xff,
        ),
        "{test}: anim_diff -version mismatch"
    );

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
    let still = oracle::test_data().join("lossless1.webp");

    struct DiffCase<'a> {
        first: &'a Path,
        second: &'a Path,
        premultiply: bool,
        min_psnr: f64,
        max_diff: i32,
        dump_frames: bool,
        c_args: Vec<String>,
    }

    let mut cases = Vec::new();
    for (index, pair) in files.windows(2).enumerate() {
        let (first, second) = (&pair[0], &pair[1]);
        let (f_s, s_s) = (first.display().to_string(), second.display().to_string());
        // Default premultiplied comparisons (identical and differing pairs).
        cases.push(DiffCase {
            first,
            second: first,
            premultiply: true,
            min_psnr: 0.0,
            max_diff: 0,
            dump_frames: false,
            c_args: vec![f_s.clone(), f_s.clone()],
        });
        cases.push(DiffCase {
            first,
            second,
            premultiply: true,
            min_psnr: 0.0,
            max_diff: 0,
            dump_frames: false,
            c_args: vec![f_s.clone(), s_s.clone()],
        });
        match index % 4 {
            0 => cases.push(DiffCase {
                first,
                second,
                premultiply: true,
                min_psnr: 30.0,
                max_diff: 0,
                dump_frames: false,
                c_args: vec![f_s, s_s, "-min_psnr".into(), "30".into()],
            }),
            1 => cases.push(DiffCase {
                first,
                second,
                premultiply: false,
                min_psnr: 0.0,
                max_diff: 0,
                dump_frames: false,
                c_args: vec![f_s, s_s, "-raw_comparison".into()],
            }),
            2 => cases.push(DiffCase {
                first,
                second,
                premultiply: true,
                min_psnr: 0.0,
                max_diff: 3,
                dump_frames: false,
                c_args: vec![f_s, s_s, "-max_diff".into(), "3".into()],
            }),
            _ => cases.push(DiffCase {
                first,
                second: first,
                premultiply: true,
                min_psnr: 0.0,
                max_diff: 0,
                dump_frames: true,
                c_args: vec![f_s.clone(), f_s, "-dump_frames".into(), ".".into()],
            }),
        }
    }

    // Still-image pairs and missing-file decode error (exit code 2).
    let missing = inputs.join("missing.webp");
    cases.push(DiffCase {
        first: &files[0],
        second: &still,
        premultiply: true,
        min_psnr: 0.0,
        max_diff: 0,
        dump_frames: false,
        c_args: vec![files[0].display().to_string(), still.display().to_string()],
    });
    cases.push(DiffCase {
        first: &still,
        second: &still,
        premultiply: true,
        min_psnr: 0.0,
        max_diff: 0,
        dump_frames: false,
        c_args: vec![still.display().to_string(), still.display().to_string()],
    });
    cases.push(DiffCase {
        first: &files[0],
        second: &missing,
        premultiply: true,
        min_psnr: 0.0,
        max_diff: 0,
        dump_frames: false,
        c_args: vec![
            files[0].display().to_string(),
            missing.display().to_string(),
        ],
    });

    let mut counts = [0usize; 3];
    let mut dumped_frames_checked = 0usize;
    for case in &cases {
        let arg_refs: Vec<&str> = case.c_args.iter().map(String::as_str).collect();
        let (c_code, _, _, c_files) = run_c_tool(&c_tool, &c_cwd, &arg_refs);
        let (r_code, r_files) = rust_anim_diff(
            case.first,
            case.second,
            case.premultiply,
            case.min_psnr,
            case.max_diff,
            case.dump_frames,
        );
        assert_eq!(
            Some(r_code),
            c_code,
            "{test}: exit code disagrees for anim_diff {:?}",
            case.c_args
        );
        assert_eq!(
            r_files, c_files,
            "{test}: dumped frames differ for anim_diff {:?}",
            case.c_args
        );
        counts[r_code as usize] += 1;
        dumped_frames_checked += r_files.len();
    }

    // Remaining CLI option / help cases from `orig_wp15_tools.rs`.
    let f0 = files[0].display().to_string();
    for (cli_args, expect_code) in [
        (&[f0.as_str()][..], 2),
        (&[f0.as_str(), f0.as_str(), "-min_psnr"][..], 2),
        (&["-h"][..], 0),
    ] {
        let (code, _, _, cli_files) = run_c_tool(&c_tool, &c_cwd, cli_args);
        assert_eq!(code, Some(expect_code), "{test}: anim_diff {cli_args:?}");
        assert!(cli_files.is_empty());
    }

    assert!(
        counts[0] > 0 && counts[1] > 0 && counts[2] > 0,
        "{counts:?}"
    );
    assert!(dumped_frames_checked > 0);
    eprintln!(
        "{test}: {} comparisons (equal={}, differ={}, error={}), {dumped_frames_checked} dumped frames",
        cases.len(),
        counts[0],
        counts[1],
        counts[2],
    );
}
