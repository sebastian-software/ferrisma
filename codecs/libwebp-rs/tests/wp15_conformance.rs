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
use webp::sharpyuv::sharpyuv::sharp_yuv_get_version;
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

const WEBPMUX_HELP: &str = concat!(
    "Usage: webpmux -get GET_OPTIONS INPUT -o OUTPUT\n",
    "       webpmux -set SET_OPTIONS INPUT -o OUTPUT\n",
    "       webpmux -duration DURATION_OPTIONS [-duration ...]\n",
    "               INPUT -o OUTPUT\n",
    "       webpmux -strip STRIP_OPTIONS INPUT -o OUTPUT\n",
    "       webpmux -frame FRAME_OPTIONS [-frame...] [-loop LOOP_COUNT]\n",
    "               [-bgcolor BACKGROUND_COLOR] -o OUTPUT\n",
    "       webpmux -info INPUT\n",
    "       webpmux [-h|-help]\n",
    "       webpmux -version\n",
    "       webpmux argument_file_name\n",
    "\n",
    "GET_OPTIONS:\n",
    " Extract relevant data:\n",
    "   icc       get ICC profile\n",
    "   exif      get EXIF metadata\n",
    "   xmp       get XMP metadata\n",
    "   frame n   get nth frame\n",
    "\n",
    "SET_OPTIONS:\n",
    " Set color profile/metadata/parameters:\n",
    "   loop LOOP_COUNT            set the loop count\n",
    "   bgcolor BACKGROUND_COLOR   set the animation background color\n",
    "   icc  file.icc              set ICC profile\n",
    "   exif file.exif             set EXIF metadata\n",
    "   xmp  file.xmp              set XMP metadata\n",
    "   where:    'file.icc' contains the ICC profile to be set,\n",
    "             'file.exif' contains the EXIF metadata to be set\n",
    "             'file.xmp' contains the XMP metadata to be set\n",
    "\n",
    "DURATION_OPTIONS:\n",
    " Set duration of selected frames:\n",
    "   duration            set duration for all frames\n",
    "   duration,frame      set duration of a particular frame\n",
    "   duration,start,end  set duration of frames in the\n",
    "                        interval [start,end])\n",
    "   where: 'duration' is the duration in milliseconds\n",
    "          'start' is the start frame index\n",
    "          'end' is the inclusive end frame index\n",
    "           The special 'end' value '0' means: last frame.\n",
    "\n",
    "STRIP_OPTIONS:\n",
    " Strip color profile/metadata:\n",
    "   icc       strip ICC profile\n",
    "   exif      strip EXIF metadata\n",
    "   xmp       strip XMP metadata\n",
    "\n",
    "FRAME_OPTIONS(i):\n",
    " Create animation:\n",
    "   file_i +di[+xi+yi[+mi[bi]]]\n",
    "   where:    'file_i' is the i'th animation frame (WebP format),\n",
    "             'di' is the pause duration before next frame,\n",
    "             'xi','yi' specify the image offset for this frame,\n",
    "             'mi' is the dispose method for this frame (0 or 1),\n",
    "             'bi' is the blending method for this frame (+b or -b)\n",
    "\n",
    "LOOP_COUNT:\n",
    " Number of times to repeat the animation.\n",
    " Valid range is 0 to 65535 [Default: 0 (infinite)].\n",
    "\n",
    "BACKGROUND_COLOR:\n",
    " Background color of the canvas.\n",
    "  A,R,G,B\n",
    "  where:    'A', 'R', 'G' and 'B' are integers in the range 0 to 255 specifying\n",
    "            the Alpha, Red, Green and Blue component values respectively\n",
    "            [Default: 255,255,255,255]\n",
    "\n",
    "INPUT & OUTPUT are in WebP format.\n",
    "\n",
    "Note: The nature of EXIF, XMP and ICC data is not checked and is assumed to be\n",
    "valid.\n",
    "\n",
    "Note: if a single file name is passed as the argument, the arguments will be\n",
    "tokenized from this file. The file name must not start with the character '-'.\n",
);

fn mux_error_name(err: WebPMuxError) -> &'static str {
    match err {
        WebPMuxError::WEBP_MUX_NOT_FOUND => "WEBP_MUX_NOT_FOUND",
        WebPMuxError::WEBP_MUX_INVALID_ARGUMENT => "WEBP_MUX_INVALID_ARGUMENT",
        WebPMuxError::WEBP_MUX_BAD_DATA => "WEBP_MUX_BAD_DATA",
        WebPMuxError::WEBP_MUX_MEMORY_ERROR => "WEBP_MUX_MEMORY_ERROR",
        WebPMuxError::WEBP_MUX_NOT_ENOUGH_DATA => "WEBP_MUX_NOT_ENOUGH_DATA",
        _ => "WEBP_MUX_UNKNOWN",
    }
}

/// Parses `ERROR (WEBP_MUX_...):` from C `webpmux`'s stderr into the exact
/// `WebPMuxError` variant so failures are checked by error code.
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

/// Pure-Rust reimplementation of `examples/webpmux.c` built on
/// `ferrisma-libwebp`, returning `(exit_code, stdout, stderr, written_files)`
/// so EVERY `webpmux` invocation is compared verbatim on exit code, stdout,
/// stderr, and written file map against C `probes/wp15/webpmux`.
#[allow(clippy::too_many_lines)]
fn rust_webpmux_run(cli_args: &[&str]) -> (i32, String, String, BTreeMap<String, Vec<u8>>) {
    let mut stdout = String::new();
    let mut stderr = String::new();
    let mut files = BTreeMap::new();

    // Single non-option argument is tokenized from a file (`ExUtilInitCommandLineArguments`).
    let owned_tokens: Vec<String>;
    let args: Vec<&str> = if cli_args.len() == 1 && !cli_args[0].starts_with('-') {
        match std::fs::read_to_string(cli_args[0]) {
            Ok(text) => {
                owned_tokens = text.split_whitespace().map(str::to_owned).collect();
                owned_tokens.iter().map(String::as_str).collect()
            }
            Err(_) => {
                writeln!(stderr, "cannot open input file '{}'", cli_args[0]).unwrap();
                stdout.push_str(WEBPMUX_HELP);
                return (1, stdout, stderr, files);
            }
        }
    } else {
        cli_args.to_vec()
    };

    let parse_fail = |stdout: &mut String, stderr: &mut String, msg: &str| {
        stderr.push_str(msg);
        stderr.push_str("Exiting due to command-line parsing error.\n");
        stdout.push_str(WEBPMUX_HELP);
    };

    let chunk_desc = |flag: &str| -> Option<(&'static [u8; 4], &'static str)> {
        match flag {
            "icc" => Some((b"ICCP", "ICC profile")),
            "exif" => Some((b"EXIF", "EXIF metadata")),
            "xmp" => Some((b"XMP ", "XMP metadata")),
            _ => None,
        }
    };

    let read_file_webp = |path: &str, stderr: &mut String| -> Option<Vec<u8>> {
        match std::fs::read(path) {
            Ok(b) if b.is_empty() => {
                writeln!(stderr, "Could not read 0 bytes of data from file {path}").unwrap();
                None
            }
            Ok(b) => Some(b),
            Err(_) => {
                writeln!(stderr, "cannot open input file '{path}'").unwrap();
                None
            }
        }
    };

    let write_out = |out_name: &str,
                     bytes: Vec<u8>,
                     stderr: &mut String,
                     files: &mut BTreeMap<String, Vec<u8>>| {
        writeln!(stderr, "Saved file {out_name} ({} bytes)", bytes.len()).unwrap();
        files.insert(out_name.to_owned(), bytes);
    };
    let write_webp = |mux: &mut webp::mux::muxi::WebPMux<'_>,
                      out_name: &str,
                      stderr: &mut String,
                      files: &mut BTreeMap<String, Vec<u8>>|
     -> i32 {
        match webp_mux_assemble(mux) {
            Ok(data) => {
                write_out(out_name, data.bytes.into_owned(), stderr, files);
                0
            }
            Err(err) => {
                writeln!(
                    stderr,
                    "Error ({}) assembling the WebP file.",
                    mux_error_name(err)
                )
                .unwrap();
                1
            }
        }
    };

    if args.is_empty() {
        parse_fail(&mut stdout, &mut stderr, "ERROR: No action specified.\n");
        return (1, stdout, stderr, files);
    }

    match args.as_slice() {
        ["-h"] | ["-help"] => {
            stdout.push_str(WEBPMUX_HELP);
            return (0, stdout, stderr, files);
        }
        ["-version"] => {
            let mv = webp_get_mux_version();
            writeln!(
                stdout,
                "{}.{}.{}",
                (mv >> 16) & 0xff,
                (mv >> 8) & 0xff,
                mv & 0xff
            )
            .unwrap();
            return (0, stdout, stderr, files);
        }
        ["-info"] => {
            parse_fail(
                &mut stdout,
                &mut stderr,
                "ERROR: Too few arguments for '-info'.\nERROR: No action specified.\n",
            );
            return (1, stdout, stderr, files);
        }
        ["-info", path] => {
            let Some(raw) = read_file_webp(path, &mut stderr) else {
                return (1, stdout, stderr, files);
            };
            match rust_webpmux_info(&raw) {
                Ok(info) => {
                    stdout.push_str(&info);
                    return (0, stdout, stderr, files);
                }
                Err(_) => {
                    writeln!(stderr, "Failed to create mux object from file {path}.").unwrap();
                    return (1, stdout, stderr, files);
                }
            }
        }
        ["-get", _, _] => {
            parse_fail(
                &mut stdout,
                &mut stderr,
                "ERROR: No output file specified.\n",
            );
            return (1, stdout, stderr, files);
        }
        ["-get", "frame", nth_str, path, "-o", out_name] => {
            let Some(raw) = read_file_webp(path, &mut stderr) else {
                return (1, stdout, stderr, files);
            };
            let Some(mux) = webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION) else {
                writeln!(stderr, "Failed to create mux object from file {path}.").unwrap();
                return (1, stdout, stderr, files);
            };
            let Ok(num) = nth_str.parse::<i32>() else {
                writeln!(stderr, "Error! '{nth_str}' is not an integer.").unwrap();
                return (1, stdout, stderr, files);
            };
            if num < 0 {
                writeln!(stderr, "ERROR: Frame/Fragment index must be non-negative.").unwrap();
                return (1, stdout, stderr, files);
            }
            let res = webp_mux_get_frame(&mux, num as u32).and_then(|info| {
                if info.id != WebPChunkId::WEBP_CHUNK_ANMF {
                    return Err(WebPMuxError::WEBP_MUX_NOT_FOUND);
                }
                Ok(info)
            });
            let info = match res {
                Ok(info) => info,
                Err(err) => {
                    writeln!(
                        stderr,
                        "ERROR ({}): Could not get frame {num}.",
                        mux_error_name(err)
                    )
                    .unwrap();
                    return (1, stdout, stderr, files);
                }
            };
            let Some(mut out_mux) = webp_new_internal(WEBP_MUX_ABI_VERSION) else {
                writeln!(
                    stderr,
                    "ERROR (WEBP_MUX_MEMORY_ERROR): Could not allocate a mux object."
                )
                .unwrap();
                return (1, stdout, stderr, files);
            };
            if let Err(err) = webp_mux_set_image(&mut out_mux, &info.bitstream, 1) {
                writeln!(
                    stderr,
                    "ERROR ({}): Could not create single image mux object.",
                    mux_error_name(err)
                )
                .unwrap();
                return (1, stdout, stderr, files);
            }
            let code = write_webp(&mut out_mux, out_name, &mut stderr, &mut files);
            return (code, stdout, stderr, files);
        }
        ["-get", flag, path, "-o", out_name] => {
            let Some((fourcc, desc)) = chunk_desc(flag) else {
                parse_fail(
                    &mut stdout,
                    &mut stderr,
                    &format!("ERROR at '{path}': Multiple input files specified.\n"),
                );
                return (1, stdout, stderr, files);
            };
            let Some(raw) = read_file_webp(path, &mut stderr) else {
                return (1, stdout, stderr, files);
            };
            let Some(mux) = webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION) else {
                writeln!(stderr, "Failed to create mux object from file {path}.").unwrap();
                return (1, stdout, stderr, files);
            };
            match webp_mux_get_chunk(&mux, fourcc) {
                Ok(chunk) => {
                    write_out(out_name, chunk.bytes.to_vec(), &mut stderr, &mut files);
                    return (0, stdout, stderr, files);
                }
                Err(err) => {
                    writeln!(
                        stderr,
                        "ERROR ({}): Could not get the {desc}.",
                        mux_error_name(err)
                    )
                    .unwrap();
                    return (1, stdout, stderr, files);
                }
            }
        }
        ["-strip", flag, path, "-o", out_name] => {
            let Some((fourcc, desc)) = chunk_desc(flag) else {
                parse_fail(
                    &mut stdout,
                    &mut stderr,
                    &format!("ERROR at '{path}': Multiple input files specified.\n"),
                );
                return (1, stdout, stderr, files);
            };
            let Some(raw) = read_file_webp(path, &mut stderr) else {
                return (1, stdout, stderr, files);
            };
            let Some(mut mux) = webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION)
            else {
                writeln!(stderr, "Failed to create mux object from file {path}.").unwrap();
                return (1, stdout, stderr, files);
            };
            if let Err(err) = webp_mux_delete_chunk(&mut mux, fourcc) {
                writeln!(
                    stderr,
                    "ERROR ({}): Could not strip the {desc}.",
                    mux_error_name(err)
                )
                .unwrap();
                return (1, stdout, stderr, files);
            }
            let code = write_webp(&mut mux, out_name, &mut stderr, &mut files);
            return (code, stdout, stderr, files);
        }
        ["-set", "loop", loop_str, path, "-o", out_name] => {
            let loop_count = match loop_str.parse::<i32>() {
                Ok(v) if (0..=65535).contains(&v) => v,
                Ok(_) => {
                    writeln!(stderr, "ERROR: Loop count must be in the range 0 to 65535.").unwrap();
                    return (1, stdout, stderr, files);
                }
                Err(_) => {
                    writeln!(stderr, "Error! '{loop_str}' is not an integer.").unwrap();
                    writeln!(stderr, "ERROR: Loop count must be in the range 0 to 65535.").unwrap();
                    return (1, stdout, stderr, files);
                }
            };
            let Some(raw) = read_file_webp(path, &mut stderr) else {
                return (1, stdout, stderr, files);
            };
            let Some(mut mux) = webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION)
            else {
                writeln!(stderr, "Failed to create mux object from file {path}.").unwrap();
                return (1, stdout, stderr, files);
            };
            let mut params = match webp_mux_get_animation_params(&mux) {
                Ok(p) => p,
                Err(_) => {
                    writeln!(
                        stderr,
                        "ERROR: input file does not seem to be an animation."
                    )
                    .unwrap();
                    return (1, stdout, stderr, files);
                }
            };
            params.loop_count = loop_count;
            if let Err(err) = webp_mux_set_animation_params(&mut mux, &params) {
                writeln!(
                    stderr,
                    "ERROR ({}): Could not set animation parameters.",
                    mux_error_name(err)
                )
                .unwrap();
                return (1, stdout, stderr, files);
            }
            let code = write_webp(&mut mux, out_name, &mut stderr, &mut files);
            return (code, stdout, stderr, files);
        }
        ["-set", "bgcolor", bg_str, path, "-o", out_name] => {
            let parts: Vec<u32> = bg_str
                .split(',')
                .filter_map(|s| s.parse::<u32>().ok())
                .collect();
            if parts.len() != 4 || parts.iter().any(|&v| v > 255) {
                writeln!(stderr, "ERROR: Could not parse the background color.").unwrap();
                return (1, stdout, stderr, files);
            }
            let bgcolor = (parts[0] << 24) | (parts[1] << 16) | (parts[2] << 8) | parts[3];
            let Some(raw) = read_file_webp(path, &mut stderr) else {
                return (1, stdout, stderr, files);
            };
            let Some(mut mux) = webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION)
            else {
                writeln!(stderr, "Failed to create mux object from file {path}.").unwrap();
                return (1, stdout, stderr, files);
            };
            let mut params = match webp_mux_get_animation_params(&mux) {
                Ok(p) => p,
                Err(_) => {
                    writeln!(
                        stderr,
                        "ERROR: input file does not seem to be an animation."
                    )
                    .unwrap();
                    return (1, stdout, stderr, files);
                }
            };
            params.bgcolor = bgcolor;
            if let Err(err) = webp_mux_set_animation_params(&mut mux, &params) {
                writeln!(
                    stderr,
                    "ERROR ({}): Could not set animation parameters.",
                    mux_error_name(err)
                )
                .unwrap();
                return (1, stdout, stderr, files);
            }
            let code = write_webp(&mut mux, out_name, &mut stderr, &mut files);
            return (code, stdout, stderr, files);
        }
        ["-set", flag, meta_path, path, "-o", out_name] => {
            let Some((fourcc, desc)) = chunk_desc(flag) else {
                writeln!(stderr, "ERROR: Invalid feature for action 'set'.").unwrap();
                return (1, stdout, stderr, files);
            };
            let Some(raw) = read_file_webp(path, &mut stderr) else {
                return (1, stdout, stderr, files);
            };
            let Some(mut mux) = webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION)
            else {
                writeln!(stderr, "Failed to create mux object from file {path}.").unwrap();
                return (1, stdout, stderr, files);
            };
            let Some(payload) = read_file_webp(meta_path, &mut stderr) else {
                return (1, stdout, stderr, files);
            };
            if let Err(err) = webp_mux_set_chunk(&mut mux, fourcc, &wdata(&payload), 1) {
                writeln!(
                    stderr,
                    "ERROR ({}): Could not set the {desc}.",
                    mux_error_name(err)
                )
                .unwrap();
                return (1, stdout, stderr, files);
            }
            let code = write_webp(&mut mux, out_name, &mut stderr, &mut files);
            return (code, stdout, stderr, files);
        }
        _ => {}
    }

    // `-duration ... INPUT -o OUTPUT`
    if args[0] == "-duration" {
        let mut specs = Vec::new();
        let mut i = 0;
        let mut input_path = None;
        let mut out_name = None;
        while i < args.len() {
            match args[i] {
                "-duration" => {
                    let s = args[i + 1];
                    let nums: Vec<i32> = s.split(',').map(|p| p.parse().unwrap()).collect();
                    specs.push((nums[0], nums.get(1).copied(), nums.get(2).copied()));
                    i += 2;
                }
                "-o" => {
                    out_name = Some(args[i + 1]);
                    i += 2;
                }
                p => {
                    input_path = Some(p);
                    i += 1;
                }
            }
        }
        let path = input_path.unwrap();
        let out_name = out_name.unwrap();
        let Some(raw) = read_file_webp(path, &mut stderr) else {
            return (1, stdout, stderr, files);
        };
        let Some(mux) = webp_mux_create_internal(&wdata(&raw), 1, WEBP_MUX_ABI_VERSION) else {
            writeln!(stderr, "Failed to create mux object from file {path}.").unwrap();
            return (1, stdout, stderr, files);
        };
        let num_frames = webp_mux_num_chunks(&mux, WebPChunkId::WEBP_CHUNK_ANMF).unwrap();
        if num_frames == 0 {
            writeln!(
                stderr,
                "Doesn't look like the source is animated. Skipping duration setting."
            )
            .unwrap();
        }
        match rust_webpmux_duration(&raw, &specs) {
            Ok(bytes) => {
                write_out(out_name, bytes, &mut stderr, &mut files);
                return (0, stdout, stderr, files);
            }
            Err(err) => {
                writeln!(
                    stderr,
                    "Error ({}) assembling the WebP file.",
                    mux_error_name(err)
                )
                .unwrap();
                return (1, stdout, stderr, files);
            }
        }
    }

    // `-frame file +opts ... [-loop N] [-bgcolor A,R,G,B] -o OUTPUT`
    if args[0] == "-frame" {
        let mut frame_specs: Vec<(String, String)> = Vec::new();
        let mut loop_count: i32 = 0;
        let mut bgcolor: u32 = 0xffff_ffff;
        let mut out_name = "";
        let mut i = 0;
        while i < args.len() {
            match args[i] {
                "-frame" => {
                    frame_specs.push((args[i + 1].to_owned(), args[i + 2].to_owned()));
                    i += 3;
                }
                "-loop" => {
                    loop_count = args[i + 1].parse().unwrap();
                    i += 2;
                }
                "-bgcolor" => {
                    let parts: Vec<u32> = args[i + 1]
                        .split(',')
                        .map(|s| s.parse::<u32>().unwrap())
                        .collect();
                    bgcolor = (parts[0] << 24) | (parts[1] << 16) | (parts[2] << 8) | parts[3];
                    i += 2;
                }
                "-o" => {
                    out_name = args[i + 1];
                    i += 2;
                }
                other => panic!("unexpected -frame arg {other}"),
            }
        }
        let mut mux = webp_new_internal(WEBP_MUX_ABI_VERSION).unwrap();
        for (idx, (fpath, opt_str)) in frame_specs.iter().enumerate() {
            let Some(bytes) = read_file_webp(fpath, &mut stderr) else {
                return (1, stdout, stderr, files);
            };
            // Parse `+di[+xi+yi[+mi[+b|-b]]]`
            let mut blend = WebPMuxAnimBlend::WEBP_MUX_BLEND;
            let base = if let Some(s) = opt_str.strip_suffix("-b") {
                blend = WebPMuxAnimBlend::WEBP_MUX_NO_BLEND;
                s
            } else if let Some(s) = opt_str.strip_suffix("+b") {
                blend = WebPMuxAnimBlend::WEBP_MUX_BLEND;
                s
            } else {
                opt_str.as_str()
            };
            let nums: Vec<i32> = base
                .trim_start_matches('+')
                .split('+')
                .map(|s| s.parse::<i32>().unwrap())
                .collect();
            let duration = nums[0];
            let x_offset = nums.get(1).copied().unwrap_or(0);
            let y_offset = nums.get(2).copied().unwrap_or(0);
            let dispose = if nums.get(3).copied().unwrap_or(0) == 1 {
                WebPMuxAnimDispose::WEBP_MUX_DISPOSE_BACKGROUND
            } else {
                WebPMuxAnimDispose::WEBP_MUX_DISPOSE_NONE
            };
            if ((x_offset | y_offset) & 1) != 0 {
                writeln!(
                    stderr,
                    "Warning: odd offsets will be snapped to even values ({x_offset}, {y_offset}) -> ({}, {})",
                    x_offset & !1,
                    y_offset & !1
                )
                .unwrap();
            }
            let info = WebPMuxFrameInfo {
                bitstream: WebPData {
                    bytes: Cow::Owned(bytes),
                },
                x_offset,
                y_offset,
                duration,
                id: WebPChunkId::WEBP_CHUNK_ANMF,
                dispose_method: dispose,
                blend_method: blend,
                pad: [0; 1],
            };
            if let Err(err) = webp_mux_push_frame(&mut mux, &info, 1) {
                writeln!(
                    stderr,
                    "ERROR ({}): Could not add a frame at index {idx}.",
                    mux_error_name(err)
                )
                .unwrap();
                return (1, stdout, stderr, files);
            }
        }
        if let Err(err) = webp_mux_set_animation_params(
            &mut mux,
            &WebPMuxAnimParams {
                bgcolor,
                loop_count,
            },
        ) {
            writeln!(
                stderr,
                "ERROR ({}): Could not set animation parameters.",
                mux_error_name(err)
            )
            .unwrap();
            return (1, stdout, stderr, files);
        }
        let code = write_webp(&mut mux, out_name, &mut stderr, &mut files);
        return (code, stdout, stderr, files);
    }

    panic!("unhandled rust_webpmux_run args: {args:?}");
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

    // Verify `-version` via the unified Rust-vs-C `webpmux` runner.
    let mut checks = 0usize;
    let mut exact_err_checks = 0usize;
    let mut check_webpmux = |args: &[&str], label: &str| -> BTreeMap<String, Vec<u8>> {
        let (c_code, c_stdout, c_stderr, c_files) = run_c_tool(&c_tool, &c_cwd, args);
        let (r_code, r_stdout, r_stderr, r_files) = rust_webpmux_run(args);
        assert_eq!(
            Some(r_code),
            c_code,
            "{test}: {label}: exit code differs (c_stderr={c_stderr:?}, r_stderr={r_stderr:?})"
        );
        assert_eq!(r_stdout, c_stdout, "{test}: {label}: stdout differs");
        assert_eq!(r_stderr, c_stderr, "{test}: {label}: stderr differs");
        assert_eq!(r_files, c_files, "{test}: {label}: written files differ");
        if parse_c_mux_error(&c_stderr).is_some() {
            exact_err_checks += 1;
        }
        checks += 1;
        r_files
    };

    check_webpmux(&["-version"], "-version");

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

    for path in stills.iter().chain(&animations) {
        let path_s = path.to_str().unwrap();

        // -info
        check_webpmux(&["-info", path_s], &format!("-info {path_s}"));

        // -get / -strip for icc, exif, xmp
        for flag in ["icc", "exif", "xmp"] {
            check_webpmux(
                &["-get", flag, path_s, "-o", "out.bin"],
                &format!("-get {flag} {path_s}"),
            );
            check_webpmux(
                &["-strip", flag, path_s, "-o", "out.bin"],
                &format!("-strip {flag} {path_s}"),
            );
        }

        // -get frame 0, 1, 2, 99 (explicitly verifies WEBP_MUX_NOT_FOUND on 99 / stills)
        for nth_str in ["0", "1", "2", "99"] {
            check_webpmux(
                &["-get", "frame", nth_str, path_s, "-o", "out.bin"],
                &format!("-get frame {nth_str} {path_s}"),
            );
        }

        // -set icc / exif / empty xmp
        for (flag, file) in [("icc", &icc), ("exif", &exif), ("xmp", &empty)] {
            let file_s = file.to_str().unwrap();
            check_webpmux(
                &["-set", flag, file_s, path_s, "-o", "out.bin"],
                &format!("-set {flag} {path_s}"),
            );
        }

        // -set loop 3 and invalid -set loop 70000
        for loop_str in ["3", "70000"] {
            check_webpmux(
                &["-set", "loop", loop_str, path_s, "-o", "out.bin"],
                &format!("-set loop {loop_str} {path_s}"),
            );
        }

        // -set bgcolor 255,0,128,64
        check_webpmux(
            &["-set", "bgcolor", "255,0,128,64", path_s, "-o", "out.bin"],
            &format!("-set bgcolor {path_s}"),
        );

        // -duration 50
        check_webpmux(
            &["-duration", "50", path_s, "-o", "out.bin"],
            &format!("-duration 50 {path_s}"),
        );

        // -duration 70,2 -duration 30,1,0
        check_webpmux(
            &[
                "-duration",
                "70,2",
                "-duration",
                "30,1,0",
                path_s,
                "-o",
                "out.bin",
            ],
            &format!("-duration 70,2 30,1,0 {path_s}"),
        );
    }

    // All four `-frame` animation assembly cases from the former `wp15_tools.rs`.
    let frame_paths: Vec<&str> = stills.iter().take(6).map(|p| p.to_str().unwrap()).collect();
    let anim0_path = animations[0].to_str().unwrap();

    // Case 1: 2 frames + loop 2 + bgcolor 255,255,255,255
    let anim1_files = check_webpmux(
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
        "-frame case 1",
    );

    // Case 2: odd offsets + duration 16777216 (> MAX_DURATION -> WEBP_MUX_INVALID_ARGUMENT)
    check_webpmux(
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
        "-frame case 2",
    );

    // Case 3: 3 frames with odd offsets and explicit blend/dispose
    check_webpmux(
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
        "-frame case 3",
    );

    // Case 4: animations[0] +10
    check_webpmux(
        &["-frame", anim0_path, "+10", "-o", "out.bin"],
        "-frame case 4",
    );

    // Argument file, help, and CLI error cases from the former `wp15_tools.rs`,
    // compared verbatim on exit code, stdout, stderr, and written files.
    let arg_file = inputs.join("args.txt");
    std::fs::write(&arg_file, format!("-info {}\n", frame_paths[0])).unwrap();
    let arg_file_s = arg_file.to_str().unwrap();
    let empty_str = empty.to_str().unwrap();
    for cli_args in [
        &[arg_file_s][..],
        &["-h"][..],
        &[][..],
        &["-info"][..],
        &["-get", "icc", frame_paths[0]][..],
        &["-set", "loop", "x", frame_paths[0], "-o", "out.bin"][..],
        &["-info", empty_str][..],
        &["-strip", "abc", frame_paths[0], "-o", "out.bin"][..],
        &["-info", "missing.webp"][..],
    ] {
        check_webpmux(cli_args, &format!("cli {cli_args:?}"));
    }
    assert_eq!(
        rust_webpmux_info(&empty_bytes),
        Err(WebPMuxError::WEBP_MUX_BAD_DATA)
    );

    let anim_data = &anim1_files["out.bin"];
    let check_mux = webp_mux_create_internal(&wdata(anim_data), 0, WEBP_MUX_ABI_VERSION).unwrap();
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
        "{test}: {checks} Rust-vs-C webpmux comparisons passed verbatim on exit/stdout/stderr/files ({exact_err_checks} exact WebPMuxError matches)"
    );
}

/// Builds the complete 1,715-byte `Help()` text of `examples/img2webp.c`
/// matching the exact enabled input formats in the oracle's `config.h`.
fn img2webp_help(oracle: &Oracle) -> String {
    let config_h = std::fs::read_to_string(oracle.directory().join("libwebp/src/webp/config.h"))
        .unwrap_or_default();
    let has = |macro_name: &str| {
        config_h
            .lines()
            .any(|l| l.trim().starts_with(&format!("#define {macro_name}")))
    };
    let mut formats = String::from("WebP");
    if has("WEBP_HAVE_JPEG") {
        formats.push_str(", JPEG");
    }
    if has("WEBP_HAVE_PNG") {
        formats.push_str(", PNG");
    }
    formats.push_str(", PNM (PGM, PPM, PAM)");
    if has("WEBP_HAVE_TIFF") {
        formats.push_str(", TIFF");
    }
    if has("HAVE_WINCODEC_H") {
        formats.push_str(", Windows Imaging Component (WIC)");
    }
    format!(
        concat!(
            "Usage:\n\n",
            "  img2webp [file_options] [[frame_options] frame_file]... [-o webp_file]\n\n",
            "File-level options (only used at the start of compression):\n",
            " -min_size ............ minimize size\n",
            " -kmax <int> .......... maximum number of frame between key-frames\n",
            "                        (0=only keyframes)\n",
            " -kmin <int> .......... minimum number of frame between key-frames\n",
            "                        (0=disable key-frames altogether)\n",
            " -mixed ............... use mixed lossy/lossless automatic mode\n",
            " -near_lossless <int> . use near-lossless image preprocessing\n",
            "                        (0..100=off), default=100\n",
            " -sharp_yuv ........... use sharper (and slower) RGB->YUV conversion\n",
            "                        (lossy only)\n",
            " -loop <int> .......... loop count (default: 0, = infinite loop)\n",
            " -v ................... verbose mode\n",
            " -h ................... this help\n",
            " -version ............. print version number and exit\n\n",
            "Per-frame options (only used for subsequent images input):\n",
            " -d <int> ............. frame duration in ms (default: 100)\n",
            " -lossless ............ use lossless mode (default)\n",
            " -lossy ............... use lossy mode\n",
            " -q <float> ........... quality\n",
            " -m <int> ............. compression method (0=fast, 6=slowest), default=4\n",
            " -exact, -noexact ..... preserve or alter RGB values in transparent area\n",
            "                        (default: -noexact, may cause artifacts\n",
            "                                  with lossy animations)\n\n",
            "example: img2webp -loop 2 in0.png -lossy in1.jpg\n",
            "                  -d 80 in2.tiff -o out.webp\n\n",
            "Note: if a single file name is passed as the argument, the arguments will be\n",
            "tokenized from this file. The file name must not start with the character '-'.\n\n",
            "Supported input formats:\n  {}\n",
        ),
        formats
    )
}

/// Replays one `img2webp` invocation in pure Rust using `WebPAnimEncoder` +
/// `WebPMux` (for `loop_count > 0`), matching `examples/img2webp.c`'s two-pass
/// argument parsing, exit code, stdout, stderr diagnostics, and written output.
#[allow(clippy::too_many_lines)]
fn rust_img2webp(
    args: &[String],
    help_text: &str,
) -> (i32, String, String, BTreeMap<String, Vec<u8>>) {
    let mut stdout = String::new();
    let mut stderr = String::new();
    let mut files = BTreeMap::new();

    let mut anim_opts = WebPAnimEncoderOptions::default();
    assert!(webp_anim_encoder_options_init(&mut anim_opts));
    let mut config = WebPConfig::default();
    assert!(webp_config_init(&mut config));
    let mut loop_count: i32 = 0;
    let mut output_name: Option<&str> = None;
    let mut verbose = false;
    let mut have_input = false;
    let mut remaining: Vec<Option<&str>> = args.iter().map(|s| Some(s.as_str())).collect();

    // 1st pass: global options
    let mut i = 0;
    while i < remaining.len() {
        let Some(arg) = remaining[i] else {
            i += 1;
            continue;
        };
        if arg.starts_with('-') {
            match arg {
                "-o" if i + 1 < remaining.len() => {
                    output_name = remaining[i + 1];
                    remaining[i] = None;
                    remaining[i + 1] = None;
                    i += 2;
                }
                "-kmin" if i + 1 < remaining.len() => {
                    let s = remaining[i + 1].unwrap_or("");
                    let Ok(v) = s.parse() else {
                        writeln!(stderr, "Error! '{s}' is not an integer.").unwrap();
                        return (1, stdout, stderr, files);
                    };
                    anim_opts.kmin = v;
                    remaining[i] = None;
                    remaining[i + 1] = None;
                    i += 2;
                }
                "-kmax" if i + 1 < remaining.len() => {
                    let s = remaining[i + 1].unwrap_or("");
                    let Ok(v) = s.parse() else {
                        writeln!(stderr, "Error! '{s}' is not an integer.").unwrap();
                        return (1, stdout, stderr, files);
                    };
                    anim_opts.kmax = v;
                    remaining[i] = None;
                    remaining[i + 1] = None;
                    i += 2;
                }
                "-loop" if i + 1 < remaining.len() => {
                    let s = remaining[i + 1].unwrap_or("");
                    let Ok(v) = s.parse() else {
                        writeln!(stderr, "Error! '{s}' is not an integer.").unwrap();
                        return (1, stdout, stderr, files);
                    };
                    loop_count = v;
                    if loop_count < 0 {
                        writeln!(stderr, "Invalid non-positive loop-count ({loop_count})").unwrap();
                        return (1, stdout, stderr, files);
                    }
                    remaining[i] = None;
                    remaining[i + 1] = None;
                    i += 2;
                }
                "-min_size" => {
                    anim_opts.minimize_size = 1;
                    remaining[i] = None;
                    i += 1;
                }
                "-mixed" => {
                    anim_opts.allow_mixed = 1;
                    config.lossless = 0;
                    remaining[i] = None;
                    i += 1;
                }
                "-near_lossless" if i + 1 < remaining.len() => {
                    let s = remaining[i + 1].unwrap_or("");
                    let Ok(v) = s.parse() else {
                        writeln!(stderr, "Error! '{s}' is not an integer.").unwrap();
                        return (1, stdout, stderr, files);
                    };
                    config.near_lossless = v;
                    remaining[i] = None;
                    remaining[i + 1] = None;
                    i += 2;
                }
                "-sharp_yuv" => {
                    config.use_sharp_yuv = 1;
                    remaining[i] = None;
                    i += 1;
                }
                "-v" => {
                    verbose = true;
                    remaining[i] = None;
                    i += 1;
                }
                "-h" | "-help" => {
                    stdout.push_str(help_text);
                    return (0, stdout, stderr, files);
                }
                "-version" => {
                    let enc_v = webp_get_encoder_version();
                    let mux_v = webp_get_mux_version();
                    let syuv_v = sharp_yuv_get_version();
                    writeln!(
                        stdout,
                        "WebP Encoder version: {}.{}.{}\nWebP Mux version: {}.{}.{}\nlibsharpyuv: {}.{}.{}",
                        (enc_v >> 16) & 0xff,
                        (enc_v >> 8) & 0xff,
                        enc_v & 0xff,
                        (mux_v >> 16) & 0xff,
                        (mux_v >> 8) & 0xff,
                        mux_v & 0xff,
                        (syuv_v >> 24) & 0xff,
                        (syuv_v >> 16) & 0xffff,
                        syuv_v & 0xff,
                    )
                    .unwrap();
                    // Upstream `img2webp.c` jumps to `goto End;` on `-version`,
                    // which prints the `[no output file specified]   [0 frames, 0 bytes].`
                    // summary line to stderr.
                    writeln!(stderr, "[no output file specified]   [0 frames, 0 bytes].").unwrap();
                    return (0, stdout, stderr, files);
                }
                _ => i += 1,
            }
        } else {
            have_input = true;
            i += 1;
        }
    }

    if !have_input {
        writeln!(stderr, "No input file(s) for generating animation!").unwrap();
        stdout.push_str(help_text);
        return (1, stdout, stderr, files);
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
            "-q" if i + 1 < remaining.len() => {
                let s = remaining[i + 1].unwrap_or("");
                let Ok(v) = s.parse() else {
                    writeln!(stderr, "Error! '{s}' is not a floating point number.").unwrap();
                    return (1, stdout, stderr, files);
                };
                config.quality = v;
                i += 2;
            }
            "-m" if i + 1 < remaining.len() => {
                let s = remaining[i + 1].unwrap_or("");
                let Ok(v) = s.parse() else {
                    writeln!(stderr, "Error! '{s}' is not an integer.").unwrap();
                    return (1, stdout, stderr, files);
                };
                config.method = v;
                i += 2;
            }
            "-d" if i + 1 < remaining.len() => {
                let s = remaining[i + 1].unwrap_or("");
                let Ok(v) = s.parse() else {
                    writeln!(stderr, "Error! '{s}' is not an integer.").unwrap();
                    return (1, stdout, stderr, files);
                };
                duration = v;
                if duration <= 0 {
                    writeln!(stderr, "Invalid negative duration ({duration})").unwrap();
                    return (1, stdout, stderr, files);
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
            other if other.starts_with('-') => {
                writeln!(stderr, "Unknown option [{other}]").unwrap();
                return (1, stdout, stderr, files);
            }
            file => {
                if !webp_validate_config(&config) {
                    writeln!(stderr, "Invalid configuration.").unwrap();
                    return (1, stdout, stderr, files);
                }
                let mut pic = WebPPicture::default();
                assert!(webp_picture_init(&mut pic));
                pic.use_argb = 1;
                if !read_picture(Path::new(file), &mut pic, true, None) {
                    writeln!(stderr, "cannot open input file '{file}'").unwrap();
                    return (1, stdout, stderr, files);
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
                    writeln!(stderr, "Could not create WebPAnimEncoder object.").unwrap();
                    return (1, stdout, stderr, files);
                };
                if pic.width != width || pic.height != height {
                    writeln!(
                        stderr,
                        "Frame #{pic_num} dimension mismatched! Got {} x {}. Was expecting {width} x {height}.",
                        pic.width, pic.height
                    )
                    .unwrap();
                    return (1, stdout, stderr, files);
                }
                if !webp_anim_encoder_add(encoder, Some(&mut pic), timestamp_ms, Some(&config)) {
                    writeln!(stderr, "Error while adding frame #{pic_num}").unwrap();
                    return (1, stdout, stderr, files);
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
    for item in remaining.iter().skip(last_input_idx + 1).flatten() {
        writeln!(
            stderr,
            "Warning: unused option [{item}]! Frame options go before the input frame."
        )
        .unwrap();
    }
    let Some(encoder) = enc.as_mut() else {
        writeln!(stderr, "Error during final animation assembly.").unwrap();
        return (1, stdout, stderr, files);
    };
    if !webp_anim_encoder_add(encoder, None, timestamp_ms, None) {
        writeln!(stderr, "Error during final animation assembly.").unwrap();
        return (1, stdout, stderr, files);
    }
    let mut webp_data = WebPData::default();
    if !webp_anim_encoder_assemble(encoder, &mut webp_data) {
        writeln!(stderr, "Error during final animation assembly.").unwrap();
        return (1, stdout, stderr, files);
    }
    let mut assembled = webp_data.bytes.into_owned();
    if loop_count > 0 {
        let loop_ok = (|| -> Option<()> {
            let mut mux = webp_mux_create_internal(&wdata(&assembled), 1, WEBP_MUX_ABI_VERSION)?;
            let features = webp_mux_get_features(&mux).ok()?;
            if features & WebPFeatureFlags::ANIMATION_FLAG.0 != 0 {
                let mut params = webp_mux_get_animation_params(&mux).ok()?;
                params.loop_count = loop_count;
                webp_mux_set_animation_params(&mut mux, &params).ok()?;
                let out = webp_mux_assemble(&mut mux).ok()?;
                assembled = out.bytes.into_owned();
            }
            Some(())
        })()
        .is_some();
        if !loop_ok {
            writeln!(stderr, "Error during loop-count setting").unwrap();
            return (1, stdout, stderr, files);
        }
    }
    if let Some(out_name) = output_name {
        files.insert(out_name.to_owned(), assembled.clone());
        write!(stderr, "output file: {out_name}     ").unwrap();
    } else {
        write!(stderr, "[no output file specified]   ").unwrap();
    }
    writeln!(stderr, "[{pic_num} frames, {} bytes].", assembled.len()).unwrap();
    (0, stdout, stderr, files)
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

    let help_text = img2webp_help(&oracle);
    let mut runs = 0usize;
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let mut verbose_checked = 0usize;
    for args in &commands {
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let (c_code, c_stdout, c_stderr, c_files) = run_c_tool(&c_tool, &c_cwd, &arg_refs);
        let (r_code, r_stdout, r_stderr, r_files) = rust_img2webp(args, &help_text);
        assert_eq!(
            Some(r_code),
            c_code,
            "{test}: exit code mismatch for img2webp {}",
            args.join(" ")
        );
        assert_eq!(
            r_files,
            c_files,
            "{test}: output files differ for img2webp {}",
            args.join(" ")
        );
        assert_eq!(
            r_stdout,
            c_stdout,
            "{test}: stdout differs for img2webp {}",
            args.join(" ")
        );
        assert_eq!(
            r_stderr,
            c_stderr,
            "{test}: stderr diagnostics differ for img2webp {}",
            args.join(" ")
        );
        if r_code == 0 {
            if args.iter().any(|a| a == "-v") {
                verbose_checked += 1;
            }
            succeeded += 1;
        } else {
            failed += 1;
        }
        runs += 1;
    }
    // Help and version flag checks compared verbatim between Rust and C.
    for cli in [vec!["-h".to_owned()], vec!["-version".to_owned()]] {
        let refs: Vec<&str> = cli.iter().map(String::as_str).collect();
        let (c_code, c_stdout, c_stderr, c_files) = run_c_tool(&c_tool, &c_cwd, &refs);
        let (r_code, r_stdout, r_stderr, r_files) = rust_img2webp(&cli, &help_text);
        assert_eq!(Some(r_code), c_code, "{test}: img2webp {cli:?} exit code");
        assert_eq!(r_files, c_files, "{test}: img2webp {cli:?} files");
        assert_eq!(r_stdout, c_stdout, "{test}: img2webp {cli:?} stdout");
        assert_eq!(r_stderr, c_stderr, "{test}: img2webp {cli:?} stderr");
    }

    assert_eq!(runs, 72);
    assert_eq!(verbose_checked, 3);
    assert!(succeeded >= 50 && failed >= 15);
    eprintln!(
        "{test}: {runs} Rust-vs-C runs ({succeeded} encoded identically, {verbose_checked} verbose stderr matches, {failed} failing with exact stderr)"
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

/// Decodes a WebP animation matching `ReadAnimatedImage`/`ReadAnimatedWebP` in
/// `anim_util.c` (including `CleanupTransparentPixels`, per-frame durations,
/// exact stderr diagnostics, and optional PAM frame dumping).
fn read_animated_webp(
    path: &Path,
    dumped: Option<&mut BTreeMap<String, Vec<u8>>>,
    stderr: &mut String,
) -> Option<DecodedAnim> {
    let path_s = path.display();
    let Ok(data) = std::fs::read(path) else {
        writeln!(stderr, "cannot open input file '{path_s}'").unwrap();
        writeln!(stderr, "Error reading file: {path_s}").unwrap();
        return None;
    };
    if !webp::dec::webp_dec::webp_get_info(&data, None, None) {
        writeln!(
            stderr,
            "Unknown file type: {path_s}. Supported file types are WebP and GIF"
        )
        .unwrap();
        return None;
    }
    let mut opts = WebPAnimDecoderOptions::default();
    assert!(webp_anim_decoder_options_init(&mut opts));
    opts.color_mode = WEBP_CSP_MODE::MODE_RGBA;
    let webp_data = wdata(&data);
    let Some(mut dec) = webp_anim_decoder_new(&webp_data, Some(&opts)) else {
        writeln!(stderr, "Error parsing image: {path_s}").unwrap();
        return None;
    };
    let info = webp_anim_decoder_get_info(&dec);
    let w = info.canvas_width as usize;
    let h = info.canvas_height as usize;
    let base_name = path.file_name().unwrap().to_str().unwrap();
    let mut prev_ts = 0i32;
    let mut frames = Vec::new();
    let mut dumped = dumped;
    let mut frame_idx = 0u32;
    while webp_anim_decoder_has_more_frames(&dec) {
        let Some((rgba, ts)) = webp_anim_decoder_get_next(&mut dec) else {
            writeln!(stderr, "Error decoding frame #{frame_idx}").unwrap();
            return None;
        };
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

/// Pure-Rust reimplementation of `examples/anim_diff.c` built on
/// `ferrisma-libwebp`, returning `(exit_code, stdout, stderr, dumped_files)`
/// (`0` identical, `1` differ, `2` error) so exit codes, both output streams,
/// and dumped frames are compared verbatim against C `anim_diff`.
#[allow(clippy::too_many_lines)]
fn rust_anim_diff_cli(args: &[&str]) -> (i32, String, String, BTreeMap<String, Vec<u8>>) {
    const HELP: &str = concat!(
        "Usage: anim_diff <image1> <image2> [options]\n\n",
        "Options:\n",
        "  -dump_frames <folder> dump decoded frames in PAM format\n",
        "  -min_psnr <float> ... minimum per-frame PSNR\n",
        "  -raw_comparison ..... if this flag is not used, RGB is\n",
        "                        premultiplied before comparison\n",
        "  -max_diff <int> ..... maximum allowed difference per channel\n",
        "                        between corresponding pixels in subsequent\n",
        "                        frames\n",
        "  -h .................. this help\n",
        "  -version ............ print version number and exit\n",
    );

    let mut stdout = String::new();
    let mut stderr = String::new();
    let mut dumped = BTreeMap::new();

    let mut dump_frames = false;
    let mut dump_folder = "";
    let mut min_psnr = 0.0_f64;
    let mut premultiply = true;
    let mut max_diff = 0_i32;
    let mut file1: Option<&str> = None;
    let mut file2: Option<&str> = None;

    let mut i = 0;
    while i < args.len() {
        let mut parse_error = false;
        match args[i] {
            "-dump_frames" => {
                if i + 1 < args.len() {
                    dump_frames = true;
                    i += 1;
                    dump_folder = args[i];
                } else {
                    parse_error = true;
                }
            }
            "-min_psnr" => {
                if i + 1 < args.len() {
                    i += 1;
                    match args[i].parse::<f32>() {
                        Ok(v) => min_psnr = f64::from(v),
                        Err(_) => {
                            writeln!(
                                stderr,
                                "Error! '{}' is not a floating point number.",
                                args[i]
                            )
                            .unwrap();
                            parse_error = true;
                        }
                    }
                } else {
                    parse_error = true;
                }
            }
            "-raw_comparison" => premultiply = false,
            "-max_diff" => {
                if i + 1 < args.len() {
                    i += 1;
                    match args[i].parse::<i32>() {
                        Ok(v) => max_diff = v,
                        Err(_) => {
                            writeln!(stderr, "Error! '{}' is not an integer.", args[i]).unwrap();
                            parse_error = true;
                        }
                    }
                } else {
                    parse_error = true;
                }
            }
            "-h" | "-help" => {
                stdout.push_str(HELP);
                return (0, stdout, stderr, dumped);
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
                return (0, stdout, stderr, dumped);
            }
            arg => {
                if file1.is_none() {
                    file1 = Some(arg);
                } else if file2.is_none() {
                    file2 = Some(arg);
                } else {
                    parse_error = true;
                }
            }
        }
        if parse_error {
            stdout.push_str(HELP);
            return (2, stdout, stderr, dumped);
        }
        i += 1;
    }

    let (Some(f1), Some(f2)) = (file1, file2) else {
        stdout.push_str(HELP);
        return (2, stdout, stderr, dumped);
    };

    if dump_frames {
        writeln!(stdout, "Dumping decoded frames in: {dump_folder}").unwrap();
    }

    writeln!(stdout, "Decoding file: {f1}").unwrap();
    let Some(mut img1) = read_animated_webp(
        Path::new(f1),
        dump_frames.then_some(&mut dumped),
        &mut stderr,
    ) else {
        writeln!(stderr, "Error decoding file: {f1}\n Aborting.").unwrap();
        return (2, stdout, stderr, dumped);
    };
    minimize_animation_frames(&mut img1, max_diff);

    writeln!(stdout, "Decoding file: {f2}").unwrap();
    let Some(mut img2) = read_animated_webp(
        Path::new(f2),
        dump_frames.then_some(&mut dumped),
        &mut stderr,
    ) else {
        writeln!(stderr, "Error decoding file: {f2}\n Aborting.").unwrap();
        return (2, stdout, stderr, dumped);
    };
    minimize_animation_frames(&mut img2, max_diff);

    let cmp_val = |a: u32, b: u32, label: &str, stderr: &mut String| -> bool {
        if a != b {
            writeln!(stderr, "{label}: {} vs {}", a as i32, b as i32).unwrap();
            false
        } else {
            true
        }
    };

    let mut ok = true;
    ok = cmp_val(
        img1.canvas_width,
        img2.canvas_width,
        "Canvas width mismatch",
        &mut stderr,
    ) && ok;
    ok = cmp_val(
        img1.canvas_height,
        img2.canvas_height,
        "Canvas height mismatch",
        &mut stderr,
    ) && ok;
    ok = cmp_val(
        img1.frames.len() as u32,
        img2.frames.len() as u32,
        "Frame count mismatch",
        &mut stderr,
    ) && ok;

    if ok {
        let is_multi = img1.frames.len() > 1;
        if is_multi {
            ok = cmp_val(
                img1.loop_count,
                img2.loop_count,
                "Loop count mismatch",
                &mut stderr,
            ) && ok;
            let bg_match = if premultiply
                && ((img1.bgcolor >> 24) & 0xff) == 0
                && ((img2.bgcolor >> 24) & 0xff) == 0
            {
                true
            } else if img1.bgcolor != img2.bgcolor {
                writeln!(
                    stderr,
                    "Background color mismatch: 0x{:08x} vs 0x{:08x}",
                    img1.bgcolor, img2.bgcolor
                )
                .unwrap();
                false
            } else {
                true
            };
            ok = bg_match && ok;
        }
        for (idx, (fr1, fr2)) in img1.frames.iter().zip(&img2.frames).enumerate() {
            if is_multi {
                let label = format!("Frame #{idx}, duration mismatch");
                ok = ok && cmp_val(fr1.0 as u32, fr2.0 as u32, &label, &mut stderr);
            }
            let (diff, psnr) = get_diff_and_psnr(
                &fr1.1,
                &fr2.1,
                img1.canvas_width,
                img1.canvas_height,
                premultiply,
            );
            if min_psnr > 0.0 {
                if psnr < min_psnr {
                    writeln!(
                        stderr,
                        "Frame #{idx}, psnr = {psnr:.2} (min_psnr = {min_psnr:.6})"
                    )
                    .unwrap();
                    ok = false;
                }
            } else if diff != 0 {
                writeln!(stderr, "Frame #{idx}, max pixel diff: {diff}").unwrap();
                ok = false;
            }
        }
    }

    if ok {
        writeln!(stdout, "\nFiles {f1} and {f2} are identical.").unwrap();
        (0, stdout, stderr, dumped)
    } else {
        writeln!(stderr, "\nFiles {f1} and {f2} differ.").unwrap();
        (1, stdout, stderr, dumped)
    }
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

    let mut cases: Vec<Vec<String>> = Vec::new();
    for (index, pair) in files.windows(2).enumerate() {
        let (first, second) = (&pair[0], &pair[1]);
        let (f_s, s_s) = (first.display().to_string(), second.display().to_string());
        // Default premultiplied comparisons (identical and differing pairs).
        cases.push(vec![f_s.clone(), f_s.clone()]);
        cases.push(vec![f_s.clone(), s_s.clone()]);
        match index % 4 {
            0 => cases.push(vec![f_s, s_s, "-min_psnr".into(), "30".into()]),
            1 => cases.push(vec![f_s, s_s, "-raw_comparison".into()]),
            2 => cases.push(vec![f_s, s_s, "-max_diff".into(), "3".into()]),
            _ => cases.push(vec![f_s.clone(), f_s, "-dump_frames".into(), ".".into()]),
        }
    }

    // Still-image pairs and missing-file decode error (exit code 2).
    let missing = inputs.join("missing.webp");
    cases.push(vec![
        files[0].display().to_string(),
        still.display().to_string(),
    ]);
    cases.push(vec![
        still.display().to_string(),
        still.display().to_string(),
    ]);
    cases.push(vec![
        files[0].display().to_string(),
        missing.display().to_string(),
    ]);

    let mut counts = [0usize; 3];
    let mut dumped_frames_checked = 0usize;
    for c_args in &cases {
        let arg_refs: Vec<&str> = c_args.iter().map(String::as_str).collect();
        let (c_code, c_stdout, c_stderr, c_files) = run_c_tool(&c_tool, &c_cwd, &arg_refs);
        let (r_code, r_stdout, r_stderr, r_files) = rust_anim_diff_cli(&arg_refs);
        assert_eq!(
            Some(r_code),
            c_code,
            "{test}: exit code disagrees for anim_diff {c_args:?}"
        );
        assert_eq!(
            r_stdout, c_stdout,
            "{test}: stdout differs for anim_diff {c_args:?}"
        );
        assert_eq!(
            r_stderr, c_stderr,
            "{test}: stderr differs for anim_diff {c_args:?}"
        );
        assert_eq!(
            r_files, c_files,
            "{test}: dumped frames differ for anim_diff {c_args:?}"
        );
        counts[r_code as usize] += 1;
        dumped_frames_checked += r_files.len();
    }

    // Remaining CLI option / help / version cases compared directly between Rust and C.
    let f0 = files[0].display().to_string();
    for cli_args in [
        &[f0.as_str()][..],
        &[f0.as_str(), f0.as_str(), "-min_psnr"][..],
        &["-h"][..],
        &["-version"][..],
    ] {
        let (c_code, c_stdout, c_stderr, c_files) = run_c_tool(&c_tool, &c_cwd, cli_args);
        let (r_code, r_stdout, r_stderr, r_files) = rust_anim_diff_cli(cli_args);
        assert_eq!(Some(r_code), c_code, "{test}: anim_diff {cli_args:?} exit");
        assert_eq!(r_stdout, c_stdout, "{test}: anim_diff {cli_args:?} stdout");
        assert_eq!(r_stderr, c_stderr, "{test}: anim_diff {cli_args:?} stderr");
        assert_eq!(r_files, c_files, "{test}: anim_diff {cli_args:?} files");
    }

    assert!(
        counts[0] > 0 && counts[1] > 0 && counts[2] > 0,
        "{counts:?}"
    );
    assert!(dumped_frames_checked > 0);
    eprintln!(
        "{test}: {} Rust-vs-C comparisons (exit/stdout/stderr/files: equal={}, differ={}, error={}), {dumped_frames_checked} dumped frames",
        cases.len(),
        counts[0],
        counts[1],
        counts[2],
    );
}
