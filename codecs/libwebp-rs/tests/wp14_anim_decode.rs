//! WP14 differential test: the animation decoder of `src/demux/anim_decode.rs`
//! against `src/demux/anim_decode.c`, through the probe
//! `tools/oracle/probes/wp14/anim.c` (ADR 0002).
//!
//! For every input and option set the probe prints `WebPAnimDecoderGetInfo`,
//! the features and metadata chunks of the decoder's demuxer, and for every
//! `WebPAnimDecoderGetNext` the result, the timestamp and the digest of the
//! whole canvas, with `WebPAnimDecoderHasMoreFrames` before each step, a
//! `WebPAnimDecoderReset` in the middle and the frames after it, a whole canvas
//! in hex, and the end state. `wp14_support::anim_report` builds the same lines
//! from the translation; each command is compared on its own.
//!
//! # Checks not applicable
//!
//! These checks do not apply, or cannot be made, with the reason:
//!
//! 1. **The largest vectors in the debug matrix.** The translation's
//!    still-image test decodes the vectors of at most 200,000 pixels; every
//!    still vector in all four modes with reset enabled is checked by
//!    `all_still_vectors_match_the_c_animation_decoder_in_all_modes`
//!    (`tests/wp14_conformance.rs`).

#[path = "support/oracle.rs"]
mod oracle;
#[path = "wp14_support/mod.rs"]
mod wp14_support;
#[path = "wp8_support/mod.rs"]
mod wp8_support;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use oracle::Oracle;
use webp::dec::webp_dec::webp_get_info;
use webp::demux::anim_decode::{
    webp_anim_decoder_has_more_frames, webp_anim_decoder_new_internal,
    webp_anim_decoder_options_init_internal,
};
use webp::demux::demux::{
    webp_demux_get_chunk, webp_demux_get_frame, webp_demux_internal, webp_demux_next_chunk,
    webp_demux_next_frame, webp_demux_prev_chunk, webp_demux_prev_frame, webp_get_demux_version,
};
use webp::webp::decode::WEBP_CSP_MODE;
use webp::webp::demux::{WEBP_DEMUX_ABI_VERSION, WebPAnimDecoderOptions, webp_anim_decoder_new};
use webp::webp::mux_types::WebPData;
use wp14_support::{
    AnimCommand, MODES, OTHER_MODES, anim_commands, anim_report, img2webp_animations,
    split_commands, synthetic_animations, work_dir, write_all,
};

/// Runs `commands` through the C probe and compares each with the translation.
fn compare(oracle: &Oracle, commands: &[AnimCommand]) {
    let input: String = commands.iter().map(|command| command.line(false)).collect();
    let output = oracle
        .probe("wp14", "anim")
        .run::<&str>(&[], input.as_bytes());
    output.success();
    let text = String::from_utf8(output.stdout.clone()).unwrap();
    let expected = split_commands(&text);
    assert_eq!(expected.len(), commands.len(), "probe output: {text}");
    let mut frames = 0;
    for (command, expected) in commands.iter().zip(&expected) {
        let actual = anim_report(command);
        assert_eq!(actual, *expected, "{command:?}");
        frames += expected.matches(".ok=1").count();
    }
    eprintln!(
        "compared {} commands, {frames} decoded frames",
        commands.len()
    );
}

#[test]
fn version_matches_the_c_probe() {
    let Some(oracle) = Oracle::locate("version_matches_the_c_probe") else {
        return;
    };
    let output = oracle.probe("wp14", "anim").run::<&str>(&[], b"version\n");
    output.success();
    assert_eq!(
        String::from_utf8(output.stdout.clone()).unwrap(),
        format!("command=0\nversion={}\n", webp_get_demux_version())
    );
}

#[test]
fn synthetic_animations_match_the_c_decoder() {
    let Some(oracle) = Oracle::locate("synthetic_animations_match_the_c_decoder") else {
        return;
    };
    let directory = work_dir("wp14_anim_decode_synthetic");
    let files = write_all(&directory, &synthetic_animations());
    compare(&oracle, &anim_commands(&files));
}

#[test]
fn img2webp_animations_match_the_c_decoder() {
    let Some(oracle) = Oracle::locate("img2webp_animations_match_the_c_decoder") else {
        return;
    };
    let directory = work_dir("wp14_anim_decode_img2webp");
    let files = img2webp_animations(&oracle, &directory);
    compare(&oracle, &anim_commands(&files));
}

#[test]
fn combined_corpus_and_first_eight_other_modes_match_the_c_decoder() {
    let Some(oracle) =
        Oracle::locate("combined_corpus_and_first_eight_other_modes_match_the_c_decoder")
    else {
        return;
    };
    // Exact combined corpus schedule from the former `abi/tests/wp14_abi.rs`:
    // synthetic animations followed by `img2webp` animations (so `img2webp`
    // inherits the 161-fixture index offset), plus the first 8 fixtures across
    // all 13 `OTHER_MODES` with `threads = 1, reset = 2, dump = 1`.
    let directory = work_dir("wp14_anim_decode_combined");
    let mut files = write_all(&directory, &synthetic_animations());
    let synth_len = files.len();
    files.extend(img2webp_animations(&oracle, &directory));
    let mut commands: Vec<AnimCommand> = anim_commands(&files)
        .into_iter()
        .skip(synth_len * MODES.len())
        .collect();
    for (_, path) in files.iter().take(8) {
        for mode in OTHER_MODES {
            commands.push(AnimCommand {
                mode,
                threads: 1,
                reset: 2,
                dump: 1,
                path: path.clone(),
            });
        }
    }
    compare(&oracle, &commands);
}

#[test]
fn nulls_probe_version_and_padding_checks_match_the_c_decoder() {
    let test = "nulls_probe_version_and_padding_checks_match_the_c_decoder";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let directory = work_dir("wp14_anim_decode_nulls");
    let animations: Vec<(String, Vec<u8>)> = synthetic_animations()
        .into_iter()
        .filter(|(name, _)| {
            ["metadata", "edges", "single_small", "still_alpha"].contains(&name.as_str())
        })
        .collect();
    let mut paths: Vec<PathBuf> = write_all(&directory, &animations)
        .into_iter()
        .map(|(_, path)| path)
        .collect();
    for name in ["lossless_vec_1_0.webp", "lossy_alpha1.webp", "test.webp"] {
        paths.push(oracle::test_data().join(name));
    }

    let mut stdin = String::new();
    for path in &paths {
        writeln!(stdin, "nulls {}", path.display()).unwrap();
    }
    let output = oracle
        .probe("wp14", "anim")
        .run::<&str>(&[], stdin.as_bytes());
    output.success();
    let text = String::from_utf8(output.stdout).unwrap();
    let blocks = split_commands(&text);
    assert_eq!(blocks.len(), paths.len());

    for (path, block) in paths.iter().zip(&blocks) {
        let mut c_map = BTreeMap::new();
        for line in block.lines() {
            if let Some((k, v)) = line.split_once('=') {
                c_map.insert(k.to_owned(), v.to_owned());
            }
        }
        let bytes = std::fs::read(path).unwrap();
        let data = WebPData {
            bytes: Cow::Borrowed(&bytes),
        };
        let empty = WebPData {
            bytes: Cow::Borrowed(&[]),
        };

        // 0xA5 pattern matching `memset(&options, 0xA5, sizeof(options))`.
        let pattern_u32 = 0xa5a5_a5a5_u32;
        let mut options = WebPAnimDecoderOptions {
            color_mode: WEBP_CSP_MODE(pattern_u32),
            use_threads: pattern_u32.cast_signed(),
            padding: [pattern_u32; 7],
        };
        let ok_major =
            webp_anim_decoder_options_init_internal(&mut options, WEBP_DEMUX_ABI_VERSION + 0x100);
        assert_eq!(
            i32::from(ok_major).to_string(),
            c_map["opts.major"],
            "{test}: {} opts.major",
            path.display()
        );
        assert_eq!(
            format!(
                "{},{},{}",
                options.color_mode.0, options.use_threads, options.padding[0]
            ),
            c_map["opts.after_major"],
            "{test}: {} opts.after_major",
            path.display()
        );

        let ok_minor =
            webp_anim_decoder_options_init_internal(&mut options, WEBP_DEMUX_ABI_VERSION + 1);
        assert_eq!(
            i32::from(ok_minor).to_string(),
            c_map["opts.minor"],
            "{test}: {} opts.minor",
            path.display()
        );
        assert_eq!(
            format!(
                "{},{},{},{}",
                options.color_mode.0, options.use_threads, options.padding[0], options.padding[6]
            ),
            c_map["opts.after_minor"],
            "{test}: {} opts.after_minor",
            path.display()
        );

        assert_eq!(
            i32::from(
                webp_anim_decoder_new_internal(&data, None, WEBP_DEMUX_ABI_VERSION + 0x100)
                    .is_some()
            )
            .to_string(),
            c_map["new.major"],
            "{test}: {} new.major",
            path.display()
        );
        assert_eq!(
            i32::from(
                webp_anim_decoder_new_internal(&empty, None, WEBP_DEMUX_ABI_VERSION).is_some()
            )
            .to_string(),
            c_map["new.empty"],
            "{test}: {} new.empty",
            path.display()
        );
        options.color_mode = WEBP_CSP_MODE::MODE_RGB;
        assert_eq!(
            i32::from(webp_anim_decoder_new(&data, Some(&options)).is_some()).to_string(),
            c_map["new.mode_rgb"],
            "{test}: {} new.mode_rgb",
            path.display()
        );
        options.color_mode = WEBP_CSP_MODE::MODE_YUV;
        assert_eq!(
            i32::from(webp_anim_decoder_new(&data, Some(&options)).is_some()).to_string(),
            c_map["new.mode_yuv"],
            "{test}: {} new.mode_yuv",
            path.display()
        );
        // Padding still holds 0xA5A5A5A5; `webp_anim_decoder_new_internal` must ignore it.
        options.color_mode = WEBP_CSP_MODE::MODE_bgrA;
        options.use_threads = 1;
        let dec = webp_anim_decoder_new_internal(&data, Some(&options), WEBP_DEMUX_ABI_VERSION + 1);
        assert_eq!(
            i32::from(dec.is_some()).to_string(),
            c_map["new.minor"],
            "{test}: {} new.minor",
            path.display()
        );
        let dec = dec.expect("new.minor succeeds");
        assert_eq!(
            i32::from(webp_anim_decoder_has_more_frames(&dec)).to_string(),
            c_map["more.dec"],
            "{test}: {} more.dec",
            path.display()
        );

        let (d_empty, state) = webp_demux_internal(&empty, true, WEBP_DEMUX_ABI_VERSION);
        assert_eq!(
            i32::from(d_empty.is_some()).to_string(),
            c_map["demux.empty"]
        );
        assert_eq!(state.0.to_string(), c_map["demux.empty.state"]);

        let (d_major, state) = webp_demux_internal(&data, false, WEBP_DEMUX_ABI_VERSION + 0x100);
        assert_eq!(
            i32::from(d_major.is_some()).to_string(),
            c_map["demux.major"]
        );
        assert_eq!(state.0.to_string(), c_map["demux.major.state"]);

        let (dmux, _) = webp_demux_internal(&data, false, WEBP_DEMUX_ABI_VERSION + 1);
        assert_eq!(i32::from(dmux.is_some()).to_string(), c_map["demux.minor"]);
        let dmux = dmux.expect("demux.minor succeeds");

        assert_eq!(
            i32::from(webp_demux_get_frame(&dmux, -1).is_some()).to_string(),
            c_map["frame.negative"]
        );
        assert_eq!(
            i32::from(webp_demux_get_frame(&dmux, 99).is_some()).to_string(),
            c_map["frame.missing"]
        );
        let mut it = webp_demux_get_frame(&dmux, 1)
            .unwrap_or_else(|| panic!("{test}: {} frame 1 lookup failed", path.display()));
        assert_eq!(
            format_iterator(&it, &bytes),
            c_map["frame.missing.next.iter"],
            "{test}: {} frame.missing.next.iter",
            path.display()
        );
        assert_eq!(
            i32::from(webp_demux_prev_frame(&mut it)).to_string(),
            c_map["frame.missing.prev"],
            "{test}: {} frame.missing.prev",
            path.display()
        );
        it.frame_num = -1;
        assert_eq!(
            i32::from(webp_demux_next_frame(&mut it)).to_string(),
            c_map["frame.minus_one.next"],
            "{test}: {} frame.minus_one.next",
            path.display()
        );
        assert_eq!(
            format_iterator(&it, &bytes),
            c_map["frame.minus_one.next.iter"],
            "{test}: {} frame.minus_one.next.iter",
            path.display()
        );
        it.frame_num = 1000;
        assert_eq!(
            i32::from(webp_demux_next_frame(&mut it)).to_string(),
            c_map["frame.beyond.next"],
            "{test}: {} frame.beyond.next",
            path.display()
        );
        assert_eq!(
            i32::from(webp_demux_prev_frame(&mut it)).to_string(),
            c_map["frame.beyond.prev"],
            "{test}: {} frame.beyond.prev",
            path.display()
        );
        assert_eq!(
            format_iterator(&it, &bytes),
            c_map["frame.beyond.iter"],
            "{test}: {} frame.beyond.iter",
            path.display()
        );

        assert_eq!(
            i32::from(webp_demux_get_chunk(&dmux, *b"ICCP", -1).is_some()).to_string(),
            c_map["chunk.negative"]
        );
        let exif = webp_demux_get_chunk(&dmux, *b"EXIF", 0);
        assert_eq!(i32::from(exif.is_some()).to_string(), c_map["chunk.exif"]);
        if let Some(mut chunk) = exif {
            assert_eq!(
                format_chunk(&chunk, &bytes),
                c_map["chunk.exif.iter"],
                "{test}: {} chunk.exif.iter",
                path.display()
            );
            assert_eq!(
                i32::from(webp_demux_prev_chunk(&mut chunk)).to_string(),
                c_map["chunk.exif.prev"],
                "{test}: {} chunk.exif.prev",
                path.display()
            );
            assert_eq!(
                format_chunk(&chunk, &bytes),
                c_map["chunk.exif.prev.iter"],
                "{test}: {} chunk.exif.prev.iter",
                path.display()
            );
            assert_eq!(
                i32::from(webp_demux_next_chunk(&mut chunk)).to_string(),
                c_map["chunk.exif.next"],
                "{test}: {} chunk.exif.next",
                path.display()
            );
            assert_eq!(
                format_chunk(&chunk, &bytes),
                c_map["chunk.exif.next.iter"],
                "{test}: {} chunk.exif.next.iter",
                path.display()
            );
            assert_eq!(
                i32::from(webp_demux_next_chunk(&mut chunk)).to_string(),
                c_map["chunk.exif.next2"],
                "{test}: {} chunk.exif.next2",
                path.display()
            );
            chunk.chunk_num = -1;
            assert_eq!(
                i32::from(webp_demux_next_chunk(&mut chunk)).to_string(),
                c_map["chunk.exif.minus_one.next"],
                "{test}: {} chunk.exif.minus_one.next",
                path.display()
            );
            assert_eq!(
                format_chunk(&chunk, &bytes),
                c_map["chunk.exif.minus_one.iter"],
                "{test}: {} chunk.exif.minus_one.iter",
                path.display()
            );
        }
    }
    eprintln!(
        "{test}: compared all {} files against probes/wp14/anim nulls command",
        paths.len()
    );
}

/// Byte offset of `sub` inside `base`, or `None` if `sub` does not borrow from
/// `base`.
fn slice_offset(base: &[u8], sub: &[u8]) -> Option<usize> {
    let base_start = base.as_ptr() as usize;
    let base_end = base_start + base.len();
    let sub_start = sub.as_ptr() as usize;
    if sub_start >= base_start && sub_start + sub.len() <= base_end {
        Some(sub_start - base_start)
    } else {
        None
    }
}

/// Formats a Rust [`webp::webp::demux::WebPIterator`] identically to
/// `PrintCIterator` in `tools/oracle/probes/wp14/anim.c`.
fn format_iterator(it: &webp::webp::demux::WebPIterator<'_>, bytes: &[u8]) -> String {
    let frag = it.fragment.bytes.as_ref();
    let (is_null, offset) = match slice_offset(bytes, frag) {
        Some(off) => (0usize, off as isize),
        None => (1usize, -1isize),
    };
    format!(
        "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},1",
        it.frame_num,
        it.num_frames,
        it.x_offset,
        it.y_offset,
        it.width,
        it.height,
        it.duration,
        it.dispose_method.0,
        it.complete,
        it.has_alpha,
        it.blend_method.0,
        it.pad[0],
        it.pad[1],
        is_null,
        offset,
        frag.len(),
    )
}

/// Formats a Rust [`webp::webp::demux::WebPChunkIterator`] identically to
/// `PrintCChunk` in `tools/oracle/probes/wp14/anim.c`.
fn format_chunk(it: &webp::webp::demux::WebPChunkIterator<'_>, bytes: &[u8]) -> String {
    let payload = it.chunk.bytes.as_ref();
    let offset = slice_offset(bytes, payload).map_or(-1isize, |off| off as isize);
    format!(
        "{},{},{},{},1,{},{},{},{},{},{}",
        it.chunk_num,
        it.num_chunks,
        offset,
        payload.len(),
        it.pad[0],
        it.pad[1],
        it.pad[2],
        it.pad[3],
        it.pad[4],
        it.pad[5],
    )
}

/// The still images of the test data with at most `limit` pixels.
fn small_vectors(limit: i64) -> Vec<(String, PathBuf)> {
    oracle::test_vectors()
        .into_iter()
        .filter(|path| {
            let bytes = std::fs::read(path).unwrap();
            let (mut width, mut height) = (0, 0);
            !webp_get_info(&bytes, Some(&mut width), Some(&mut height))
                || i64::from(width) * i64::from(height) <= limit
        })
        .map(|path| {
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                path,
            )
        })
        .collect()
}

#[test]
fn still_images_match_the_c_decoder() {
    let Some(oracle) = Oracle::locate("still_images_match_the_c_decoder") else {
        return;
    };
    // One run per vector, the color mode and threads cycling; the large vectors
    // take minutes in a debug build and add nothing that the small ones lack.
    let commands: Vec<AnimCommand> = small_vectors(200_000)
        .into_iter()
        .enumerate()
        .map(|(index, (_, path))| AnimCommand {
            mode: MODES[index % 4],
            threads: (index / 4 % 2) as i32,
            reset: (index % 3 == 0).into(),
            dump: 0,
            path,
        })
        .collect();
    compare(&oracle, &commands);
}

#[test]
fn unsupported_options_match_the_c_decoder() {
    let Some(oracle) = Oracle::locate("unsupported_options_match_the_c_decoder") else {
        return;
    };
    let directory = work_dir("wp14_anim_decode_options");
    let animations = synthetic_animations();
    let chosen: Vec<(String, Vec<u8>)> = animations
        .into_iter()
        .filter(|(name, _)| name == "edges" || name == "metadata" || name == "still_alpha")
        .collect();
    let files = write_all(&directory, &chosen);
    let mut commands = Vec::new();
    for (_, path) in &files {
        for mode in OTHER_MODES {
            for threads in [0, 1, -3] {
                commands.push(AnimCommand {
                    mode,
                    threads,
                    reset: 1,
                    dump: 1,
                    path: path.clone(),
                });
            }
        }
    }
    compare(&oracle, &commands);
}

#[test]
fn invalid_inputs_match_the_c_decoder() {
    let Some(oracle) = Oracle::locate("invalid_inputs_match_the_c_decoder") else {
        return;
    };
    let directory = work_dir("wp14_anim_decode_invalid");
    let mut inputs: Vec<(String, Vec<u8>)> = vec![
        ("empty".to_owned(), Vec::new()),
        ("one_byte".to_owned(), vec![0x52]),
        ("riff_only".to_owned(), b"RIFF\x04\0\0\0WEBP".to_vec()),
        (
            "not_webp".to_owned(),
            b"GIF89a, not a WebP file at all".to_vec(),
        ),
    ];
    // Truncations of an animation and of a still image at chunk boundaries and
    // inside payloads: WebPAnimDecoderNew() parses with WebPDemux(), which
    // refuses incomplete files, and WebPGetFeatures() comes first.
    let animations = synthetic_animations();
    for name in ["edges", "metadata"] {
        let (_, bytes) = animations.iter().find(|(found, _)| found == name).unwrap();
        for point in wp8_support::truncation_points(bytes) {
            inputs.push((format!("{name}_cut_{point}"), bytes[..point].to_vec()));
        }
    }
    let still = std::fs::read(oracle::test_data().join("lossy_alpha1.webp")).unwrap();
    for point in wp8_support::truncation_points(&still) {
        inputs.push((format!("lossy_alpha1_cut_{point}"), still[..point].to_vec()));
    }
    // Raw bitstreams without the RIFF header, which the demuxer accepts.
    for (tag, payload) in wp8_support::top_level_chunks(&still) {
        if &tag == b"VP8 " {
            inputs.push(("raw_vp8".to_owned(), payload));
        }
    }
    let lossless = std::fs::read(oracle::test_data().join("lossless_vec_1_0.webp")).unwrap();
    inputs.push(("raw_vp8l".to_owned(), lossless[20..].to_vec()));
    // Seeded mutations of an animation.
    let (_, base) = animations
        .iter()
        .find(|(name, _)| name == "random_03")
        .unwrap();
    let mut rng = wp8_support::Rng(0x0a11_ce55);
    for index in 0..64 {
        let mut bytes = base.clone();
        for _ in 0..1 + rng.below(4) {
            let at = rng.below(bytes.len() as u64) as usize;
            bytes[at] ^= 1 << rng.below(8);
        }
        inputs.push((format!("mutation_{index:02}"), bytes));
    }
    let files = write_all(&directory, &inputs);
    let commands: Vec<AnimCommand> = files
        .iter()
        .enumerate()
        .map(|(index, (_, path))| AnimCommand {
            mode: MODES[index % 4],
            threads: (index % 2) as i32,
            reset: 0,
            dump: 0,
            path: path.clone(),
        })
        .collect();
    compare(&oracle, &commands);
}
