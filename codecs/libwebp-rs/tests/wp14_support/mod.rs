//! Shared helpers of the WP14 differential tests: the animated inputs and the
//! report that reproduces the `anim` command of
//! `tools/oracle/probes/wp14/anim.c` with the Rust translation.
//!
//! The inputs come from two sources, because `upstream/libwebp-test-data` has
//! no animated file:
//!
//! - hand-assembled containers (the RIFF builders of `tests/wp8_support`)
//!   around frame bitstreams from the translation's `webp_encode_rgba` and
//!   `webp_encode_lossless_rgba`, which WP13 showed byte-identical to C, so the
//!   frames need no oracle;
//! - the oracle's own `img2webp` on generated PAM frame sequences, so that the
//!   animation encoder's sub-rectangle, blend and dispose choices are covered.
//!
//! Include it after `wp8_support` and `oracle`:
//! `#[path = "wp8_support/mod.rs"] mod wp8_support;`,
//! `#[path = "support/oracle.rs"] mod oracle;` and
//! `#[path = "wp14_support/mod.rs"] mod wp14_support;`.

#![allow(
    dead_code,
    reason = "each test crate uses a different subset of the helpers"
)]

use std::borrow::Cow;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use webp::demux::anim_decode::{
    webp_anim_decoder_get_demuxer, webp_anim_decoder_get_info, webp_anim_decoder_get_next,
    webp_anim_decoder_has_more_frames, webp_anim_decoder_reset,
};
use webp::demux::demux::{
    WebPDemuxer, webp_demux_get_chunk, webp_demux_get_i, webp_demux_next_chunk,
};
use webp::enc::picture_enc::{webp_encode_lossless_rgba, webp_encode_rgba};
use webp::webp::decode::WEBP_CSP_MODE;
use webp::webp::demux::{
    WebPAnimDecoderOptions, WebPFormatFeature, webp_anim_decoder_new,
    webp_anim_decoder_options_init,
};
use webp::webp::mux_types::WebPData;

use super::oracle::Oracle;
use super::wp8_support::{
    Rng, anim_payload, anmf, chunk, digest, hex, riff, top_level_chunks, vp8x_payload,
};

mod fixtures;
pub use fixtures::*;

/// The directory for the files of one test, per process, so that runs at the
/// same time do not share it. It is removed when the test passes and kept for
/// inspection when it fails.
pub struct WorkDir(PathBuf);

impl WorkDir {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl std::ops::Deref for WorkDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// A fresh [`WorkDir`] named after the test.
pub fn work_dir(name: &str) -> WorkDir {
    let base = option_env!("CARGO_TARGET_TMPDIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp"),
        PathBuf::from,
    );
    let directory = base.join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    WorkDir(directory)
}

// Hand-assembled animations live in `fixtures.rs` so crate-internal tests in
// `src/demux/anim_decode.rs` share the exact same fixtures and command schedule.

//------------------------------------------------------------------------------
// img2webp animations

/// Writes a PAM image (`TUPLTYPE RGB_ALPHA`).
fn write_pam(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    let mut bytes = format!(
        "P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
    )
    .into_bytes();
    bytes.extend_from_slice(rgba);
    std::fs::write(path, bytes).unwrap();
}

/// A frame sequence: a moving disc and square over a background, which is
/// opaque, transparent or half transparent.
fn sequence_frame(width: u32, height: u32, index: u32, background_alpha: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    let cx = (index * 7 % width) as i64;
    let cy = (index * 3 % height) as i64;
    let sx = (width - 1 - index * 5 % width) as i64;
    for y in 0..i64::from(height) {
        for x in 0..i64::from(width) {
            let disc = (x - cx).pow(2) + (y - cy).pow(2) <= 49;
            let square = (x - sx).abs() <= 4 && (y - i64::from(height) / 2).abs() <= 4;
            let pixel = if disc {
                [250, 40, 30, 255]
            } else if square {
                [30, 200, 60, 160]
            } else {
                [(x * 4) as u8, (y * 5) as u8, 120, background_alpha]
            };
            out.extend_from_slice(&pixel);
        }
    }
    out
}

/// Animations that the oracle's `img2webp` assembles from generated PAM
/// sequences, with the encoder choosing sub-rectangles, blending and disposal.
pub fn img2webp_animations(oracle: &Oracle, directory: &Path) -> Vec<(String, PathBuf)> {
    let img2webp = oracle.tool("img2webp");
    let (width, height) = (48, 32);
    let mut out = Vec::new();
    for (background_name, background_alpha) in [("opaque", 255u8), ("clear", 0), ("half", 128)] {
        let mut frames = Vec::new();
        for index in 0..8 {
            let path = directory.join(format!("{background_name}_{index}.pam"));
            write_pam(
                &path,
                width,
                height,
                &sequence_frame(width, height, index, background_alpha),
            );
            frames.push(path);
        }
        // (name, file-level options, per-frame options for frames 1 and 5)
        let option_sets: [(&str, &[&str], &[&str]); 7] = [
            ("lossless", &[], &["-lossless"]),
            ("lossy", &[], &["-lossy", "-q", "60"]),
            ("mixed", &["-mixed"], &["-q", "70"]),
            (
                "loop_d",
                &["-loop", "3"],
                &["-d", "70", "-lossy", "-q", "40"],
            ),
            ("kmax", &["-kmin", "2", "-kmax", "3"], &["-lossless"]),
            ("min_size", &["-min_size"], &["-lossy", "-q", "80"]),
            ("exact", &["-kmax", "0"], &["-exact", "-lossy", "-m", "2"]),
        ];
        for (options_name, global, frame_options) in option_sets {
            let name = format!("img2webp_{background_name}_{options_name}");
            let output = directory.join(format!("{name}.webp"));
            let mut command = Command::new(&img2webp);
            command.args(global);
            for (index, frame) in frames.iter().enumerate() {
                if index == 0 || index == 4 {
                    command.args(frame_options);
                }
                if index == 5 {
                    command.args(["-d", "1"]);
                }
                command.arg(frame);
            }
            command.arg("-o").arg(&output);
            let result = command.output().unwrap();
            assert!(
                result.status.success(),
                "img2webp {name} failed: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            out.push((name, output));
        }
    }
    out
}

//------------------------------------------------------------------------------
// The report of the probe's anim command

/// The features that the probe asks the demuxer for.
const FEATURES: [u32; 8] = [0, 1, 2, 3, 4, 5, 6, 99];

/// The report of `PrintDemuxer`.
fn print_demuxer(out: &mut String, dmux: &WebPDemuxer<'_>) {
    writeln!(out, "demux=1").unwrap();
    for feature in FEATURES {
        writeln!(
            out,
            "demux.feature{feature}={}",
            webp_demux_get_i(dmux, WebPFormatFeature(feature))
        )
        .unwrap();
    }
    for (index, tag) in [b"ICCP", b"EXIF", b"XMP "].into_iter().enumerate() {
        let mut count = 0;
        if let Some(mut it) = webp_demux_get_chunk(dmux, *tag, 1) {
            loop {
                writeln!(
                    out,
                    "demux.meta{index}.{count}={},{},{},{:016x}",
                    it.chunk_num,
                    it.num_chunks,
                    it.chunk.bytes.len(),
                    digest(&it.chunk.bytes)
                )
                .unwrap();
                count += 1;
                if !webp_demux_next_chunk(&mut it) {
                    break;
                }
            }
        }
        writeln!(out, "demux.meta{index}.count={count}").unwrap();
    }
}

// `AnimCommand`, `anim_commands`, and `split_commands` are re-exported from `fixtures.rs`.

/// The lines that the probe prints for an `anim` command without `PARTIAL`,
/// from the Rust translation.
pub fn anim_report(command: &AnimCommand) -> String {
    let bytes = std::fs::read(&command.path).unwrap();
    let mut out = String::new();
    let data = WebPData {
        bytes: Cow::Borrowed(&bytes),
    };
    let mut options = WebPAnimDecoderOptions::default();
    if command.mode >= 0 {
        assert!(webp_anim_decoder_options_init(&mut options));
        options.color_mode = WEBP_CSP_MODE(command.mode as u32);
        options.use_threads = command.threads;
    }
    let dec = webp_anim_decoder_new(&data, (command.mode >= 0).then_some(&options));
    writeln!(out, "new={}", i32::from(dec.is_some())).unwrap();
    let Some(mut dec) = dec else {
        return out;
    };
    let info = webp_anim_decoder_get_info(&dec);
    writeln!(
        out,
        "info={},{},{},{},{},{},{},{},{}",
        info.canvas_width,
        info.canvas_height,
        info.loop_count,
        info.bgcolor,
        info.frame_count,
        info.pad[0],
        info.pad[1],
        info.pad[2],
        info.pad[3]
    )
    .unwrap();
    print_demuxer(&mut out, webp_anim_decoder_get_demuxer(&dec));
    let canvas_size = info.canvas_width as usize * 4 * info.canvas_height as usize;

    let (mut pass, mut frame, mut failed) = (0, 0, false);
    loop {
        let more = webp_anim_decoder_has_more_frames(&dec);
        writeln!(out, "pass.{pass}.{}.more={}", frame + 1, i32::from(more)).unwrap();
        if !more {
            break;
        }
        frame += 1;
        let Some((canvas, timestamp)) = webp_anim_decoder_get_next(&mut dec) else {
            writeln!(out, "pass.{pass}.{frame}.ok=0").unwrap();
            failed = true;
            break;
        };
        assert_eq!(canvas.len(), canvas_size);
        writeln!(out, "pass.{pass}.{frame}.ok=1").unwrap();
        writeln!(out, "pass.{pass}.{frame}.timestamp={timestamp}").unwrap();
        writeln!(out, "pass.{pass}.{frame}.digest={:016x}", digest(canvas)).unwrap();
        if pass == 0 && frame == command.dump {
            writeln!(out, "pass.{pass}.{frame}.canvas={}", hex(canvas)).unwrap();
        }
        if pass == 0 && frame == command.reset {
            webp_anim_decoder_reset(&mut dec);
            writeln!(
                out,
                "reset={}",
                i32::from(webp_anim_decoder_has_more_frames(&dec))
            )
            .unwrap();
            pass = 1;
            frame = 0;
        }
    }
    writeln!(out, "failed={}", i32::from(failed)).unwrap();
    let more = webp_anim_decoder_has_more_frames(&dec);
    let next = webp_anim_decoder_get_next(&mut dec);
    writeln!(out, "end.more={}", i32::from(more)).unwrap();
    writeln!(out, "end.next={}", i32::from(next.is_some())).unwrap();
    if let Some((canvas, timestamp)) = next {
        writeln!(out, "end.timestamp={timestamp}").unwrap();
        writeln!(out, "end.digest={:016x}", digest(canvas)).unwrap();
    }
    out
}
