// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! Whole encodes with the encoder's SIMD target forced against the original
//! built for the same single Highway target (port ADR 0004, "Encoder path"
//! condition (c), "Encoder selection"): the encoder's counterpart of
//! `tests/simd_public.rs`.
//!
//! Lossy: the public-encoder histories of the scalar `cjxl` gate
//! (`tests/parity/encoder_public.rs`: the admitted lossy families of encoder
//! steps 2 and 4, with alpha and extra channels, one-shot, streaming, output
//! processor and chunked input, and the step-2 gate sizes up to 4000x3000),
//! plus the engine's sequence (effort 7, patches off, d1.0 and d2.0, gray and
//! RGB, with and without alpha). Each history runs through the shared driver
//! (`tests/support/encoder_public.rs`) with
//! `hwy::set_encoder_simd_for_test(Some(true))` and through `epub-run` of the
//! SIMD oracle (`JXL_CPP_ORACLE_SIMD`, NEON or the AVX2 dispatch build); the
//! observations (every call's result and every output byte) must be equal.
//!
//! Lossless: the engine's `LosslessThunderConfig::encode_pixels` (effort 2)
//! over the corpus of the scalar whole-image gate (`tests/parity/whole_image.rs`)
//! and larger images, against the original's `ss-image`/`ss-image-alpha`
//! (WriteCodestreamHeaders and the one-shot Thunder frame) built for the same
//! target; the codestreams must be byte-identical.
//!
//! Every encode also runs with the scalar encoder path forced, to count the
//! encodes in which the paths differ (so the gate can tell them apart), and
//! records the call sites at which the encoder selected the SIMD target
//! (`hwy::encoder_trace_start`): the export dispatch points, and the decoder
//! code and plane padding the encoder runs inside its own scope. A family
//! fails if a dispatch point that its profile reaches (ADR 0004, "Encoder
//! exports the engine's profiles reach") never selected the SIMD target.
//!
//! The decoder's override is never set here: inside an encoder entry point
//! the decoder code follows the encoder's selection.
#![cfg(feature = "cpp-oracle-simd")]

mod simd_common;

#[path = "support/encoder_public.rs"]
mod driver;

#[path = "support/encoder_step1.rs"]
mod encoder_step1_helpers;

use jxl::jxl::enc_frame::{LosslessSampleDepth, LosslessThunderConfig};
use jxl::jxl::hwy;
use simd_common::target;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

/// The encoder override is process-wide; the tests of this binary run one at
/// a time.
static OVERRIDE: Mutex<()> = Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    OVERRIDE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn bits(value: f32) -> u32 {
    value.to_bits()
}

fn run(mm: u32, fail: usize, script: &str) -> String {
    format!("epub-run {mm} {fail} {script}")
}

// ---------------------------------------------------------------------------
// The scalar gate's history generators, copied from
// tests/parity/encoder_public.rs (keep them identical in meaning).

/// A ProcessOutput schedule: 0, 1, 7 and 64 bytes, then doubling, until the
/// sum exceeds `total`.
fn output_schedule(total: usize) -> String {
    let mut ops = vec!["p0".to_string(), "p1".into(), "p7".into()];
    let mut sum = 8;
    let mut avail = 64;
    while sum <= total {
        ops.push(format!("p{avail}"));
        sum += avail;
        avail *= 2;
    }
    ops.join(" ")
}

const LOSSY_TYPES: [(u32, usize, &str); 4] = [
    (2, 1, ""),
    (3, 2, ",bits:16"),
    (5, 2, ",bits:16,exp:5"),
    (0, 4, ",bits:32,exp:8"),
];

const LOSSY_DISTANCES: [f32; 11] = [0.5, 1.0, 0.1, 1.5, 2.9, 0.69, 0.7, 2.0, 0.05, 0.3, 0.001];

#[expect(clippy::too_many_arguments, reason = "One history's fields")]
fn lossy_history(
    xsize: usize,
    ysize: usize,
    gray: bool,
    type_index: usize,
    content: usize,
    distance: f32,
    variant: usize,
    extra_info: &str,
    extra_settings: &str,
) -> String {
    let (data_type, bytes, depth) = LOSSY_TYPES[type_index];
    let channels = if gray { 1 } else { 3 };
    let endianness = variant % 3;
    let align = [0, 1, 4, 16, 3][variant % 5];
    let row = xsize * channels * bytes;
    let stride = if align < 2 || row.is_multiple_of(align) {
        row
    } else {
        row + align - row % align
    };
    let size = stride * (ysize - 1) + row + usize::from(variant % 4 == 3) * 5;
    let mut info = format!("Bw:{xsize},h:{ysize}{depth}{extra_info}");
    if gray {
        info.push_str(",c:1");
    }
    if variant % 7 == 2 {
        info.push_str(&format!(",it:{}", bits(100.0)));
    }
    let color = match variant % 3 {
        0 => String::new(),
        1 => format!(" G{}", u8::from(gray)),
        _ => format!(" g{}", u8::from(gray)),
    };
    let encoded_bound = xsize * ysize * channels * 4 + 2048;
    format!(
        "{info}{color} s- d0,{}{extra_settings} \
         a0,{channels},{data_type},{endianness},{align},{size},{content},{xsize},{ysize} Z {}",
        bits(distance),
        output_schedule(encoded_bound)
    )
}

const ALPHA_DEPTHS: [&str; 4] = [",ab:8", ",ab:12", ",ab:8", ",ab:10"];

#[expect(clippy::too_many_arguments, reason = "One history's fields")]
fn alpha_history(
    xsize: usize,
    ysize: usize,
    gray: bool,
    type_index: usize,
    content: usize,
    alpha_mode: usize,
    distance: f32,
    variant: usize,
    separate: bool,
    extra_info: &str,
    extra_settings: &str,
) -> String {
    let (data_type, bytes, depth) = LOSSY_TYPES[type_index];
    let color_channels = if gray { 1 } else { 3 };
    let channels = if separate {
        color_channels
    } else {
        color_channels + 1
    };
    let endianness = variant % 3;
    let align = [0, 1, 4, 16, 3][variant % 5];
    let stride = |channels: usize| {
        let row = xsize * channels * bytes;
        let stride = if align < 2 || row.is_multiple_of(align) {
            row
        } else {
            row + align - row % align
        };
        stride * (ysize - 1) + row
    };
    let size = stride(channels) + usize::from(variant % 4 == 3) * 5;
    let mut info = format!(
        "Bw:{xsize},h:{ysize}{depth},ec:1{}{extra_info}",
        ALPHA_DEPTHS[type_index]
    );
    if gray {
        info.push_str(",c:1");
    }
    if variant % 7 == 2 {
        info.push_str(&format!(",it:{}", bits(100.0)));
    }
    let color = match variant % 3 {
        0 => String::new(),
        1 => format!(" G{}", u8::from(gray)),
        _ => format!(" g{}", u8::from(gray)),
    };
    let color = if separate && color.is_empty() {
        format!(" G{}", u8::from(gray))
    } else {
        color
    };
    let content = content + 16 * alpha_mode;
    let mut frame =
        format!("a0,{channels},{data_type},{endianness},{align},{size},{content},{xsize},{ysize}");
    if separate {
        frame.push_str(&format!(
            " E0,1,{data_type},{endianness},{align},{},0,{content},{xsize},{ysize}",
            stride(1)
        ));
    }
    let encoded_bound = xsize * ysize * (channels + 1) * 4 + 2048;
    format!(
        "{info}{color} s- d0,{}{extra_settings} {frame} Z {}",
        bits(distance),
        output_schedule(encoded_bound)
    )
}

#[expect(clippy::too_many_arguments, reason = "one argument per history field")]
fn extra_channels_history(
    xsize: usize,
    ysize: usize,
    gray: bool,
    interleaved_alpha: bool,
    infos: &[(u32, u32)],
    distance: f32,
    variant: usize,
    extra_settings: &str,
) -> String {
    let color_channels = if gray { 1 } else { 3 };
    let channels = color_channels + usize::from(interleaved_alpha);
    let alpha = usize::from(interleaved_alpha);
    let num_ec = alpha + infos.len();
    let mut script = format!("Bw:{xsize},h:{ysize},ec:{num_ec}");
    if interleaved_alpha {
        script.push_str(",ab:8");
    }
    if gray {
        script.push_str(",c:1");
    }
    script.push_str(&format!(" G{}", u8::from(gray)));
    let spot = [bits(1.0), bits(0.25), 0, bits(0.5)];
    for (k, &(ec_type, ec_bits)) in infos.iter().enumerate() {
        script.push_str(&format!(
            " K{},{ec_type},{ec_bits},0,0,0,0,{},{},{},{}",
            alpha + k,
            spot[0],
            spot[1],
            spot[2],
            spot[3]
        ));
    }
    script.push_str(&format!(" s- d0,{}{extra_settings}", bits(distance)));
    script.push_str(&format!(
        " a0,{channels},2,0,0,{},{},{xsize},{ysize}",
        xsize * ysize * channels,
        1 + variant % 4 + 16 * (2 + variant % 2)
    ));
    for k in 0..infos.len() {
        script.push_str(&format!(
            " E0,1,2,0,0,{},{},{},{xsize},{ysize}",
            xsize * ysize,
            alpha + k,
            1 + (variant + k) % 4 + 16 * (2 + (variant + k) % 2)
        ));
    }
    format!(
        "{script} Z {}",
        output_schedule(xsize * ysize * (channels + infos.len()) * 4 + 2048)
    )
}

#[expect(clippy::too_many_arguments, reason = "One history's fields")]
fn processor_history(
    xsize: usize,
    ysize: usize,
    gray: bool,
    type_index: usize,
    content: usize,
    distance: f32,
    variant: usize,
    extra_settings: &str,
    processor: &str,
    early: bool,
) -> String {
    let history = lossy_history(
        xsize,
        ysize,
        gray,
        type_index,
        content,
        distance,
        variant,
        "",
        extra_settings,
    );
    let (input, _) = history.split_once(" Z ").unwrap();
    if early {
        let (setup, frame) = input.rsplit_once(" a0,").unwrap();
        format!("{setup} {processor} a0,{frame} Z i r S")
    } else {
        format!("{input} Z {processor} i r S")
    }
}

#[expect(clippy::too_many_arguments, reason = "One history's fields")]
fn chunked_history(
    xsize: usize,
    ysize: usize,
    gray: bool,
    alpha: bool,
    thermal: usize,
    type_index: usize,
    content: usize,
    distance: f32,
    variant: usize,
    settings: &str,
    processor: Option<&str>,
) -> String {
    let (data_type, _, depth) = LOSSY_TYPES[type_index];
    let color_channels = if gray { 1 } else { 3 };
    let channels = color_channels + usize::from(alpha);
    let num_ec = usize::from(alpha) + thermal;
    let mut info = format!("Bw:{xsize},h:{ysize}{depth}");
    if num_ec > 0 {
        info.push_str(&format!(",ec:{num_ec}"));
    }
    if alpha {
        info.push_str(ALPHA_DEPTHS[type_index]);
    }
    if gray {
        info.push_str(",c:1");
    }
    let mut script = format!("{info} G{}", u8::from(gray));
    for k in 0..thermal {
        script.push_str(&format!(" K{},6,8,0,0,0,0,0,0,0,0", usize::from(alpha) + k));
    }
    script.push_str(&format!(" s- d0,{}{settings}", bits(distance)));
    if let Some(processor) = processor {
        script.push_str(&format!(" {processor}"));
    }
    let endianness = variant % 3;
    let align = [0, 1, 4, 16, 128][variant % 5];
    let pad = [0, 3, 0, 8, 1][variant % 5];
    let content = content + 16 * usize::from(alpha) * (1 + variant % 3);
    script.push_str(&format!(
        " c0,1,{channels},{data_type},{endianness},{align},{content},{xsize},{ysize},{pad},0,2,{num_ec}"
    ));
    let encoded_bound = xsize * ysize * (channels + thermal) * 4 + 2048;
    match processor {
        Some(_) => format!("{script} Z r S"),
        None => format!("{script} Z {} S", output_schedule(encoded_bound)),
    }
}

fn gate_histories(xsize: usize, ysize: usize, seed: usize) -> Vec<String> {
    let mut requests = Vec::new();
    let mut k = seed;
    for distance in [1.0f32, 2.0] {
        for gray in [false, true] {
            for processor in [false, true] {
                let buffering = [-1, 0, 1, 2, 3][k % 5];
                let mut settings = if buffering == -1 {
                    String::new()
                } else {
                    format!(" o0,34,{buffering}")
                };
                settings.push_str(&format!(" o0,40,{}", [-1, 1, 0][k % 3]));
                let history =
                    lossy_history(xsize, ysize, gray, k % 4, 4, distance, k, "", &settings);
                let (input, _) = history.split_once(" Z ").unwrap();
                let chunk = 4 << 20;
                let count = (xsize * ysize * if gray { 1 } else { 3 }).div_ceil(chunk) + 1;
                let output = if processor {
                    format!("w{},0,0,0 i r", if k.is_multiple_of(2) { 0 } else { 4 })
                } else {
                    vec![format!("p{chunk}"); count].join(" ")
                };
                requests.push(run(0, 0, &format!("{input} Z {output}")));
                k += 1;
            }
        }
    }
    requests
}

// ---------------------------------------------------------------------------
// The families: the request lists of the scalar gate's admitted tests.

fn lossy_small() -> Vec<String> {
    let mut sizes = vec![(1, 1), (7, 7), (8, 8), (9, 17)];
    sizes.extend((41..=48).map(|x| (x, 15)));
    let mut requests = Vec::new();
    let mut variant = 0;
    for &(xsize, ysize) in &sizes {
        for gray in [false, true] {
            for type_index in 0..4 {
                for content in 1..=4 {
                    let distance = LOSSY_DISTANCES[variant % LOSSY_DISTANCES.len()];
                    requests.push(run(
                        0,
                        0,
                        &lossy_history(
                            xsize, ysize, gray, type_index, content, distance, variant, "", "",
                        ),
                    ));
                    variant += 1;
                }
            }
        }
    }
    requests
}

fn lossy_large() -> Vec<String> {
    let mut requests = Vec::new();
    let mut variant = 0;
    for &(xsize, ysize) in &[(63, 129), (256, 256), (257, 255), (512, 1024)] {
        for gray in [false, true] {
            for content in 1..=4 {
                let distance = [1.0, 2.9, 0.5, 1.5][variant % 4];
                requests.push(run(
                    0,
                    0,
                    &lossy_history(
                        xsize,
                        ysize,
                        gray,
                        variant % 4,
                        content,
                        distance,
                        variant,
                        "",
                        "",
                    ),
                ));
                variant += 1;
            }
        }
    }
    requests
}

fn lossy_settings() -> Vec<String> {
    let sizes = [
        (1, 1),
        (7, 7),
        (8, 8),
        (9, 17),
        (45, 15),
        (63, 129),
        (256, 256),
        (257, 255),
        (512, 1024),
    ];
    let mut requests = Vec::new();
    for (index, &(xsize, ysize)) in sizes.iter().enumerate() {
        for distance in [1.0, 0.5] {
            for base in [0, 2] {
                let variant = base + index * 7;
                requests.push(run(
                    0,
                    0,
                    &lossy_history(xsize, ysize, false, 0, 4, distance, variant, "", ""),
                ));
                requests.push(run(
                    0,
                    0,
                    &lossy_history(xsize, ysize, true, 3, 4, distance, variant, "", ""),
                ));
            }
        }
    }
    for buffering in [-1, 0, 1, 2, 3] {
        requests.push(run(
            0,
            0,
            &lossy_history(
                512,
                1024,
                false,
                0,
                4,
                0.3,
                5,
                "",
                &format!(" o0,34,{buffering}"),
            ),
        ));
    }
    requests.push(run(
        0,
        0,
        &lossy_history(64, 64, false, 1, 2, 0.5, 6, "", " o0,0,7"),
    ));
    requests.push(run(
        0,
        0,
        &lossy_history(1024, 1024, false, 0, 4, 0.5, 0, "", " o0,34,0"),
    ));
    for (info_bits, depth) in [(",bits:12", "1,0,0"), (",bits:16", "2,10,0")] {
        requests.push(run(
            0,
            0,
            &lossy_history(
                19,
                23,
                false,
                1,
                4,
                0.5,
                4,
                info_bits,
                &format!(" W0,{depth}"),
            ),
        ));
    }
    for orientation in [1, 5, 8] {
        requests.push(run(
            0,
            0,
            &lossy_history(
                21,
                13,
                false,
                0,
                2,
                0.5,
                0,
                &format!(",or:{orientation}"),
                "",
            ),
        ));
    }
    // The admitted histories of the admissions family: distances from 0.7
    // (the AR heuristics) and the streaming sizes.
    for (index, distance) in [0.7f32, 1.0, 1.5, 2.9].into_iter().enumerate() {
        for (xsize, ysize) in [(1, 1), (9, 17), (256, 256)] {
            requests.push(run(
                0,
                0,
                &lossy_history(
                    xsize,
                    ysize,
                    index % 2 == 1,
                    index,
                    4,
                    distance,
                    index,
                    "",
                    "",
                ),
            ));
        }
    }
    for (xsize, ysize, buffering) in [(768, 768, -1), (2049, 300, 2), (768, 769, 3)] {
        requests.push(run(
            0,
            0,
            &lossy_history(
                xsize,
                ysize,
                false,
                0,
                2,
                0.5,
                0,
                "",
                &format!(" o0,34,{buffering}"),
            ),
        ));
    }
    let mut smoke = Vec::new();
    for (w, h) in [(8usize, 8usize), (1, 1), (17, 9)] {
        for d in [0.5f32, 0.1, 1.0] {
            let size = w * h * 3;
            smoke.push(run(
                0,
                0,
                &format!(
                    "Bw:{w},h:{h} s- d0,{} a0,3,2,0,0,{size} Z {}",
                    bits(d),
                    output_schedule(4 * size + 1024)
                ),
            ));
        }
    }
    requests.extend(smoke);
    requests
}

/// The streaming cases of the scalar gate with and without alpha.
fn streaming_cases(alpha: bool) -> Vec<String> {
    let cases = [
        (768, 768, -1),
        (768, 769, 0),
        (1000, 700, -1),
        (2049, 300, 1),
        (2049, 300, 2),
        (768, 768, 3),
        (1031, 517, 3),
        (1024, 1024, -1),
    ];
    let mut requests = Vec::new();
    for (index, &(xsize, ysize, buffering)) in cases.iter().enumerate() {
        for gray in [false, true] {
            let variant = index * 2 + usize::from(gray);
            let settings = if buffering == -1 {
                String::new()
            } else {
                format!(" o0,34,{buffering}")
            };
            let history = if alpha {
                alpha_history(
                    xsize,
                    ysize,
                    gray,
                    variant % 2,
                    1 + variant % 4,
                    2 + variant % 2,
                    [1.0, 0.5, 2.9, 1.5][variant % 4],
                    variant,
                    false,
                    "",
                    &settings,
                )
            } else {
                lossy_history(
                    xsize,
                    ysize,
                    gray,
                    variant % 4,
                    1 + variant % 4,
                    [1.0, 0.5, 2.9, 1.5][variant % 4],
                    variant,
                    "",
                    &settings,
                )
            };
            requests.push(run(0, 0, &history));
        }
    }
    requests
}

fn alpha_sizes() -> Vec<String> {
    let mut sizes = vec![(1, 1), (7, 7), (8, 8), (9, 17)];
    sizes.extend((41..=48).map(|x| (x, 15)));
    let mut requests = Vec::new();
    let mut variant = 0;
    for &(xsize, ysize) in &sizes {
        for gray in [false, true] {
            for type_index in 0..2 {
                for alpha_mode in [2, 3] {
                    let distance = LOSSY_DISTANCES[variant % LOSSY_DISTANCES.len()];
                    requests.push(run(
                        0,
                        0,
                        &alpha_history(
                            xsize,
                            ysize,
                            gray,
                            type_index,
                            1 + variant % 4,
                            alpha_mode,
                            distance,
                            variant,
                            false,
                            "",
                            "",
                        ),
                    ));
                    variant += 1;
                }
            }
        }
    }
    let mut variant = 0;
    for &(xsize, ysize) in &[(63, 129), (256, 256), (257, 255), (512, 1024)] {
        for gray in [false, true] {
            for alpha_mode in [2, 3] {
                let distance = [1.0, 2.9, 0.5, 1.5, 0.7][variant % 5];
                requests.push(run(
                    0,
                    0,
                    &alpha_history(
                        xsize,
                        ysize,
                        gray,
                        variant % 2,
                        4,
                        alpha_mode,
                        distance,
                        variant,
                        false,
                        "",
                        "",
                    ),
                ));
                variant += 1;
            }
        }
    }
    requests
}

fn alpha_variants() -> Vec<String> {
    let mut requests = Vec::new();
    let mut push = |history: String| requests.push(run(0, 0, &history));
    for (index, &(xsize, ysize)) in [(1, 1), (9, 17), (45, 15), (256, 256), (768, 768)]
        .iter()
        .enumerate()
    {
        for type_index in 0..4 {
            let variant = index * 4 + type_index;
            let gray = variant % 2 == 1;
            let d = [1.0, 0.5, 2.9, 1.5][variant % 4];
            for settings in ["", " o0,41,2"] {
                push(alpha_history(
                    xsize, ysize, gray, type_index, 4, 1, d, variant, false, "", settings,
                ));
            }
            push(alpha_history(
                xsize, ysize, gray, type_index, 2, 2, d, variant, false, "", "",
            ));
            push(alpha_history(
                xsize,
                ysize,
                gray,
                type_index,
                4,
                2 + variant % 2,
                d,
                variant,
                true,
                "",
                "",
            ));
            push(alpha_history(
                xsize, ysize, gray, type_index, 4, 2, d, variant, false, ",apre:1", "",
            ));
        }
    }
    for (xsize, ysize) in [(7, 7), (63, 129), (257, 255)] {
        for (variant, ab) in [1usize, 4, 7, 12].into_iter().enumerate() {
            let gray = variant % 2 == 0;
            push(alpha_history(
                xsize,
                ysize,
                gray,
                0,
                4,
                2 + variant % 2,
                1.0,
                variant,
                false,
                &format!(",ab:{ab}"),
                "",
            ));
        }
        for settings in [" o0,41,1", " o0,41,0"] {
            push(alpha_history(
                xsize, ysize, false, 0, 4, 1, 1.0, 1, false, "", settings,
            ));
        }
        push(alpha_history(
            xsize, ysize, false, 0, 5, 3, 1.0, 2, false, "", " o0,8,0",
        ));
    }
    for (index, &(xsize, ysize)) in [(1, 1), (9, 17), (45, 15), (63, 129), (257, 255), (768, 768)]
        .iter()
        .enumerate()
    {
        for (k, settings) in [
            " o0,12,1".to_string(),
            " o0,12,0".to_string(),
            format!(" D0,0,{}", bits(1.0)),
            format!(" D0,0,{}", bits(0.5)),
            format!(" D0,0,{}", bits(3.0)),
        ]
        .iter()
        .enumerate()
        {
            let variant = index * 5 + k;
            push(alpha_history(
                xsize,
                ysize,
                variant % 2 == 1,
                variant % 2,
                1 + variant % 4,
                2 + variant % 2,
                [1.0, 0.5, 2.9, 1.5][variant % 4],
                variant,
                false,
                "",
                settings,
            ));
        }
    }
    requests
}

fn patches_off_and_extra_channels() -> Vec<String> {
    const PATCHES_OFF: &str = " o0,8,0";
    let mut requests = Vec::new();
    let mut variant = 0;
    let mut sizes = vec![(1, 1), (7, 7), (8, 8), (9, 17)];
    sizes.extend((41..=48).step_by(3).map(|x| (x, 15)));
    for &(xsize, ysize) in &sizes {
        for gray in [false, true] {
            for type_index in 0..4 {
                for content in [1 + variant % 4, 5] {
                    let distance = LOSSY_DISTANCES[variant % LOSSY_DISTANCES.len()];
                    requests.push(run(
                        0,
                        0,
                        &lossy_history(
                            xsize,
                            ysize,
                            gray,
                            type_index,
                            content,
                            distance,
                            variant,
                            "",
                            PATCHES_OFF,
                        ),
                    ));
                    variant += 1;
                }
            }
        }
    }
    for &(xsize, ysize) in &[(63, 129), (96, 64), (256, 256), (257, 255), (512, 1024)] {
        for gray in [false, true] {
            for content in [4, 5] {
                let distance = [1.0, 2.9, 0.5, 1.5, 0.7][variant % 5];
                requests.push(run(
                    0,
                    0,
                    &lossy_history(
                        xsize,
                        ysize,
                        gray,
                        variant % 4,
                        content,
                        distance,
                        variant,
                        "",
                        PATCHES_OFF,
                    ),
                ));
                variant += 1;
            }
        }
    }
    for (xsize, ysize, buffering) in [(768, 768, -1), (1031, 517, 3), (2049, 300, 2)] {
        let settings = if buffering == -1 {
            PATCHES_OFF.to_string()
        } else {
            format!("{PATCHES_OFF} o0,34,{buffering}")
        };
        requests.push(run(
            0,
            0,
            &lossy_history(xsize, ysize, false, 0, 5, 1.0, variant, "", &settings),
        ));
        variant += 1;
    }
    // Text-like content with the patches option at 0 (the scalar gate's
    // text-like family).
    for (index, &(xsize, ysize)) in [(64, 64), (96, 64), (63, 129), (256, 256)]
        .iter()
        .enumerate()
    {
        for distance in [0.5f32, 1.0, 2.9] {
            requests.push(
                run(
                    0,
                    0,
                    &lossy_history(xsize, ysize, index % 2 == 1, 0, 5, distance, index, "", ""),
                )
                .replacen(" s- ", " s- o0,8,0 ", 1),
            );
        }
    }
    let sets: [(bool, &[(u32, u32)]); 6] = [
        (true, &[(1, 8), (2, 8)]),
        (false, &[(6, 10)]),
        (false, &[(0, 8), (3, 8)]),
        (true, &[(0, 8)]),
        (true, &[(5, 8), (6, 8), (1, 12)]),
        (false, &[(2, 1)]),
    ];
    for (index, &(xsize, ysize)) in [(1, 1), (9, 17), (63, 129), (257, 255), (768, 768)]
        .iter()
        .enumerate()
    {
        for (k, &(interleaved, infos)) in sets.iter().enumerate() {
            let variant = index * 6 + k;
            let settings = match variant % 5 {
                3 => format!(" D0,0,{}", bits(1.0)),
                _ => String::new(),
            };
            requests.push(run(
                0,
                0,
                &extra_channels_history(
                    xsize,
                    ysize,
                    variant % 2 == 1,
                    interleaved,
                    infos,
                    [1.0, 0.5, 2.9, 1.5][variant % 4],
                    variant,
                    &settings,
                ),
            ));
        }
    }
    requests
}

fn processor_and_chunked() -> Vec<String> {
    let cases = [
        (63, 129, -1, -1),
        (512, 1024, 3, -1),
        (768, 768, -1, -1),
        (768, 768, -1, 1),
        (768, 769, 0, -1),
        (1031, 517, 3, -1),
        (1031, 517, 2, 0),
        (2049, 300, 1, 1),
        (2049, 300, 2, -1),
        (1024, 1024, -1, 0),
        (1024, 1024, -1, 1),
        (1000, 700, 3, 0),
    ];
    let mut requests = Vec::new();
    for (index, &(xsize, ysize, buffering, output_mode)) in cases.iter().enumerate() {
        for gray in [false, true] {
            let variant = index * 2 + usize::from(gray);
            let mut settings = String::new();
            if buffering != -1 {
                settings.push_str(&format!(" o0,34,{buffering}"));
            }
            if output_mode != -1 {
                settings.push_str(&format!(" o0,40,{output_mode}"));
            }
            let mask = if variant % 3 == 1 { 4 } else { 0 };
            let schedule = variant % 4;
            let schedule = if schedule == 1 && xsize * ysize > 600_000 {
                3
            } else {
                schedule
            };
            requests.push(run(
                0,
                0,
                &processor_history(
                    xsize,
                    ysize,
                    gray,
                    variant % 4,
                    1 + variant % 4,
                    [1.0, 2.0, 0.5, 1.5][variant % 4],
                    variant,
                    &settings,
                    &format!("w{mask},{schedule},0,0"),
                    variant % 5 == 2,
                ),
            ));
        }
    }
    let cases: [(usize, usize, i32, bool, usize); 12] = [
        (1, 1, -1, false, 0),
        (17, 19, -1, true, 0),
        (63, 129, 0, false, 2),
        (257, 259, 2, true, 3),
        (257, 259, -1, false, 4),
        (512, 1024, 3, false, 0),
        (768, 768, -1, false, 0),
        (768, 768, 1, true, 1),
        (1031, 517, 3, false, 0),
        (1031, 517, 2, false, 2),
        (2049, 300, 0, false, 0),
        (1024, 1024, 3, true, 0),
    ];
    for (index, &(xsize, ysize, buffering, alpha, thermal)) in cases.iter().enumerate() {
        for gray in [false, true] {
            let variant = index * 2 + usize::from(gray);
            let type_index = if alpha { variant % 2 } else { variant % 4 };
            let settings = if buffering == -1 {
                String::new()
            } else {
                format!(" o0,34,{buffering}")
            };
            for streaming in [false, true] {
                let mask = if variant % 3 == 1 { 4 } else { 0 };
                let schedule = if xsize * ysize > 300_000 {
                    [0, 2, 3][variant % 3]
                } else {
                    variant % 4
                };
                let processor = format!("w{mask},{schedule},0,0");
                requests.push(run(
                    0,
                    0,
                    &chunked_history(
                        xsize,
                        ysize,
                        gray,
                        alpha,
                        thermal,
                        type_index,
                        1 + variant % 4,
                        [1.0, 2.0, 0.5, 1.5][variant % 4],
                        variant,
                        &settings,
                        streaming.then_some(processor.as_str()),
                    ),
                ));
            }
        }
    }
    requests
}

fn streaming_suite() -> Vec<String> {
    let mut requests = Vec::new();
    for bitmask in 0..256usize {
        let (container, large, multiple, fast_lossless) = (
            bitmask & 1 != 0,
            bitmask & 2 != 0,
            bitmask & 4 != 0,
            bitmask & 8 != 0,
        );
        let (seek, extra, alpha, onegroup) = (
            bitmask & 16 != 0,
            bitmask & 32 != 0,
            bitmask & 64 != 0,
            bitmask & 128 != 0,
        );
        if container || multiple || fast_lossless {
            continue;
        }
        for mode in [0, 1] {
            let (xsize, ysize): (usize, usize) = if onegroup { (17, 19) } else { (257, 259) };
            let align: usize = if onegroup { 128 } else { 0 };
            let channels = if alpha { 4 } else { 3 };
            let thermal = if extra { 5 } else { 0 };
            let num_ec = thermal + usize::from(alpha);
            let mut info = format!("Bw:{xsize},h:{ysize}");
            if num_ec > 0 {
                info.push_str(&format!(",ec:{num_ec}"));
            }
            if alpha {
                info.push_str(",ab:8");
            }
            let mut setup = format!("{info} G0");
            for i in 0..thermal {
                setup.push_str(&format!(" K{i},6,8,0,0,0,0,0,0,0,0"));
            }
            let settings = |streaming: bool| {
                format!(
                    " s- o0,34,{} o0,40,{mode} o0,38,0",
                    if streaming { 2 } else { 0 }
                )
            };
            let row = xsize * channels;
            let stride = if align > 1 && !row.is_multiple_of(align) {
                row + align - row % align
            } else {
                row
            };
            let size = stride * (ysize - 1) + row;
            let ec_row = xsize;
            let ec_stride = if align > 1 && !ec_row.is_multiple_of(align) {
                ec_row + align - ec_row % align
            } else {
                ec_row
            };
            let ec_size = ec_stride * (ysize - 1) + ec_row;
            let mut frame = format!("a0,{channels},2,0,{align},{size},3,{xsize},{ysize}");
            for ec in 0..thermal {
                frame.push_str(&format!(
                    " E0,1,2,0,{align},{ec_size},{ec},3,{xsize},{ysize}"
                ));
            }
            let chunked = format!(
                "c0,1,{channels},2,0,{align},3,{xsize},{ysize},{},0,2,{num_ec}",
                stride - row
            );
            let processor = format!(
                "w{},{},0,0",
                if seek { 0 } else { 4 },
                if large { 0 } else { 1 }
            );
            let bound = output_schedule(xsize * ysize * (channels + thermal) * 4 + 2048);
            requests.push(run(
                0,
                0,
                &format!("{setup}{} {frame} Z {bound}", settings(false)),
            ));
            requests.push(run(
                0,
                0,
                &format!("{setup}{} {frame} Z {processor} i r", settings(true)),
            ));
            requests.push(run(
                0,
                0,
                &format!("{setup}{} {chunked} {bound}", settings(true)),
            ));
            requests.push(run(
                0,
                0,
                &format!("{setup}{} {processor} {chunked} r", settings(true)),
            ));
        }
    }
    requests
}

/// The engine's sequence (`crates/ferrisma-jxl-encoder`): effort 7 set
/// explicitly, patches off, 8-bit input, d1.0 and d2.0, gray and RGB, with
/// and without one straight 8-bit alpha channel, one-shot and streaming
/// sizes, the four content kinds.
fn engine_profile() -> Vec<String> {
    const ENGINE: &str = " o0,0,7 o0,8,0";
    let sizes = [
        (1, 1),
        (8, 8),
        (64, 64),
        (255, 257),
        (512, 1024),
        (768, 768),
        (1031, 517),
        (2048, 1536),
    ];
    let mut requests = Vec::new();
    let mut variant = 0;
    for &(xsize, ysize) in &sizes {
        for distance in [1.0f32, 2.0] {
            for gray in [false, true] {
                // 8-bit only (type 0), the engine's alignment and byte order
                // (variant 0) and the gate's rotation.
                let content = 1 + variant % 4;
                requests.push(run(
                    0,
                    0,
                    &lossy_history(xsize, ysize, gray, 0, content, distance, 0, "", ENGINE),
                ));
                requests.push(run(
                    0,
                    0,
                    &alpha_history(
                        xsize,
                        ysize,
                        gray,
                        0,
                        content,
                        2 + variant % 2,
                        distance,
                        0,
                        false,
                        "",
                        ENGINE,
                    ),
                ));
                variant += 1;
            }
        }
    }
    requests
}

// ---------------------------------------------------------------------------
// Running and comparing.

/// One port run of a history with the encoder's selection forced.
struct PortRun {
    text: String,
    admission: Option<usize>,
    trace: BTreeMap<String, u64>,
}

fn port_history(request: &str, simd: bool) -> PortRun {
    hwy::set_encoder_simd_for_test(Some(simd));
    let mut args = request.split_whitespace();
    assert_eq!(args.next(), Some("epub-run"));
    hwy::encoder_trace_start();
    let observation = driver::observe(&mut args);
    let trace = hwy::encoder_trace_stop();
    hwy::set_encoder_simd_for_test(None);
    PortRun {
        text: observation.text,
        admission: observation.admission.map(|(index, _)| index),
        trace,
    }
}

/// The codestream bytes of a history's ProcessOutput results and processor
/// writes (an observation line of either implementation).
fn output_bytes(text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    for field in text.split(' ') {
        let Some(result) = field.strip_prefix("p:") else {
            continue;
        };
        let parts: Vec<&str> = result.split(',').collect();
        let Ok(written) = parts[1].parse::<usize>() else {
            continue;
        };
        let hex = parts[3].split('/').next().unwrap();
        for i in 0..written.min(hex.len() / 2) {
            bytes.push(u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap());
        }
    }
    bytes
}

/// A short description of where two observations first differ.
fn divergence(port: &str, original: &str) -> String {
    let p: Vec<&str> = port.split(' ').collect();
    let o: Vec<&str> = original.split(' ').collect();
    let call = p.iter().zip(&o).position(|(a, b)| a != b);
    let (pb, ob) = (output_bytes(port), output_bytes(original));
    let byte = pb.iter().zip(&ob).position(|(a, b)| a != b);
    let differing = pb.iter().zip(&ob).filter(|(a, b)| a != b).count();
    format!(
        "first differing field {call:?} ({:?} vs {:?}), first differing output byte {byte:?}, \
         {differing} differing bytes, sizes {}/{}",
        call.map(|i| &p[i][..p[i].len().min(24)]),
        call.map(|i| &o[i][..o[i].len().min(24)]),
        pb.len(),
        ob.len()
    )
}

#[derive(Default)]
struct FamilyResult {
    histories: usize,
    exact: usize,
    admissions: usize,
    scalar_differs: usize,
    differing: Vec<String>,
    sites: BTreeMap<String, u64>,
}

/// Runs `requests` through the SIMD oracle (on another thread) and through
/// the port with the SIMD and the scalar encoder path forced.
fn compare_family(family: &str, requests: &[String]) -> FamilyResult {
    let originals = {
        let requests = requests.to_vec();
        std::thread::spawn(move || simd_common::oracle(&requests))
    };
    let mut result = FamilyResult::default();
    let mut port = Vec::with_capacity(requests.len());
    for request in requests {
        let simd = port_history(request, true);
        let scalar = port_history(request, false);
        if scalar.text != simd.text {
            result.scalar_differs += 1;
        }
        for (site, count) in &simd.trace {
            *result.sites.entry(site.clone()).or_default() += count;
        }
        port.push(simd);
    }
    let originals = originals.join().expect("the SIMD oracle thread");
    for ((request, simd), original) in requests.iter().zip(&port).zip(&originals) {
        result.histories += 1;
        let equal = match simd.admission {
            None => simd.text == *original,
            Some(index) => {
                // An admission result: compared up to the admission call, as
                // the scalar gate does (not parity of a whole encode).
                result.admissions += 1;
                let p: Vec<&str> = simd.text.split(' ').collect();
                let o: Vec<&str> = original.split(' ').collect();
                p.len() > index && o.len() > index && p[..=index] == o[..=index]
            }
        };
        if equal {
            if simd.admission.is_none() {
                result.exact += 1;
            }
        } else {
            result.differing.push(format!(
                "{}: {}",
                &request[..request.len().min(200)],
                divergence(&simd.text, original)
            ));
        }
    }
    println!(
        "{family} on {}: {} histories, {} whole encodes byte-identical with the original's {} \
         build, {} admission prefixes, {} differ; the scalar encoder path differs from the SIMD \
         path in {} of {}",
        target().name(),
        result.histories,
        result.exact,
        target().name(),
        result.admissions,
        result.differing.len(),
        result.scalar_differs,
        result.histories
    );
    for line in &result.differing {
        println!("  DIFFERS {line}");
    }
    result
}

/// The dispatch points of the encoder exports and the decoder code a profile
/// reaches (ADR 0004, "Encoder exports the engine's profiles reach"), by
/// source file of the call site.
/// (`enc_transforms` is called inside the target namespace of the other
/// exports, as in the original, not through its own dispatch point.)
const LOSSY_SITES: &[&str] = &[
    "src/jxl/enc_xyb.rs",
    "src/jxl/enc_group.rs",
    "src/jxl/enc_chroma_from_luma.rs",
    "src/jxl/enc_ac_strategy.rs",
    "src/jxl/enc_adaptive_quantization.rs",
    "src/jxl/enc_cluster.rs",
    "src/jxl/enc_entropy_coder.rs",
    "src/jxl/enc_entropy.rs",
    "src/jxl/convolve_symmetric5.rs",
    // The decoder code inside the encoder and its planes (condition (b)).
    "src/jxl/quant_weights.rs",
    "src/jxl/dec_group_render.rs",
    "src/jxl/enc_cache.rs",
    "src/jxl/memory_manager_internal.rs",
];
const ALPHA_SITES: &[&str] = &[
    "src/jxl/modular/encoding/enc_ma.rs",
    "src/jxl/enc_modular_simd.rs",
];
const LOSSLESS_SITES: &[&str] = &[
    "src/jxl/modular/transform/enc_rct.rs",
    "src/jxl/enc_cluster.rs",
    "src/jxl/memory_manager_internal.rs",
];

fn files(sites: &BTreeMap<String, u64>) -> BTreeSet<String> {
    sites
        .keys()
        .map(|site| {
            let file = site.rsplit_once(':').map_or(site.as_str(), |(f, _)| f);
            // Call sites in the crate are relative to the package root.
            file.trim_start_matches("codecs/libjxl-rs/").to_string()
        })
        .collect()
}

fn assert_reached(family: &str, result: &FamilyResult, expected: &[&str]) {
    let reached = files(&result.sites);
    println!(
        "{family}: SIMD selections at {} call sites in {} files: {}",
        result.sites.len(),
        reached.len(),
        reached.iter().cloned().collect::<Vec<_>>().join(", ")
    );
    let missing: Vec<_> = expected
        .iter()
        .filter(|file| !reached.contains(**file))
        .collect();
    assert!(
        missing.is_empty(),
        "{family}: these dispatch points never selected the SIMD target: {missing:?}"
    );
}

fn assert_family(family: &str, result: &FamilyResult) {
    assert!(
        result.differing.is_empty(),
        "{family}: {} whole encodes with the {} target differ from the original's {} build",
        result.differing.len(),
        target().name(),
        target().name()
    );
}

fn lossy_gate(family: &str, requests: Vec<String>, expected: &[&str]) {
    let _guard = lock();
    let result = compare_family(family, &requests);
    assert_reached(family, &result, expected);
    assert_family(family, &result);
}

/// Diagnostics: the histories of the file that JXL_ENCODER_PUBLIC_REQUESTS
/// names, compared as a family (the first divergence of each).
#[test]
#[ignore = "diagnostics for a request file"]
fn enc_public_first_divergence() {
    let Some(path) = std::env::var_os("JXL_ENCODER_PUBLIC_REQUESTS") else {
        return;
    };
    let requests: Vec<String> = std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    let _guard = lock();
    compare_family("requests", &requests);
}

#[test]
fn enc_public_lossy_small_large_and_settings_match_the_original_target() {
    let mut requests = lossy_small();
    requests.extend(lossy_large());
    requests.extend(lossy_settings());
    lossy_gate("lossy", requests, LOSSY_SITES);
}

#[test]
fn enc_public_lossy_streaming_matches_the_original_target() {
    lossy_gate("lossy-streaming", streaming_cases(false), LOSSY_SITES);
}

#[test]
fn enc_public_lossy_alpha_matches_the_original_target() {
    let mut requests = alpha_sizes();
    requests.extend(streaming_cases(true));
    requests.extend(alpha_variants());
    let expected: Vec<&str> = LOSSY_SITES.iter().chain(ALPHA_SITES).copied().collect();
    lossy_gate("lossy-alpha", requests, &expected);
}

#[test]
fn enc_public_progressive_matches_the_original_target() {
    let mut requests = Vec::new();
    // 1. Progressive AC and QProgressive AC across efforts e3, e7, e9 and d1.0, d3.0.
    for (m_idx, mode) in [" o0,17,1", " o0,18,1", " o0,17,1 o0,18,1"]
        .iter()
        .enumerate()
    {
        for (e_idx, &effort) in [3i64, 7, 9].iter().enumerate() {
            for (d_idx, &dist) in [1.0f32, 3.0].iter().enumerate() {
                let gray = (m_idx + e_idx + d_idx) % 2 == 1;
                let (w, h) = if m_idx < 2 && d_idx == 0 && e_idx == 1 {
                    (300, 280)
                } else if gray {
                    (64, 64)
                } else {
                    (47, 39)
                };
                requests.push(run(
                    0,
                    0,
                    &lossy_history(
                        w,
                        h,
                        gray,
                        0,
                        4,
                        dist,
                        m_idx + e_idx + d_idx,
                        "",
                        &format!(" o0,0,{effort}{mode}"),
                    ),
                ));
            }
        }
    }
    // 2. Progressive DC levels 1 and 2 across e3, e7, e9 and d1.0, d3.0, plus multi-DC-group.
    for (idx, &(w, h, gray, effort, dist, pdc, ac)) in [
        (96usize, 80usize, false, 3i64, 1.0f32, 1i64, " o0,17,1"),
        (96, 80, true, 7, 1.0, 1, " o0,18,1 o0,16,1"),
        (96, 80, false, 9, 3.0, 1, " o0,17,1"),
        (130, 110, false, 3, 1.0, 2, " o0,17,1"),
        (130, 110, false, 7, 1.0, 2, " o0,18,1 o0,16,1"),
        (130, 110, false, 9, 3.0, 2, " o0,17,1 o0,16,1"),
        (300, 280, false, 7, 1.0, 2, " o0,17,1 o0,16,1"),
        (2100, 64, true, 7, 1.0, 1, " o0,18,1 o0,16,1"),
        (2100, 64, false, 7, 1.0, 2, " o0,17,1 o0,16,1"),
    ]
    .iter()
    .enumerate()
    {
        requests.push(run(
            0,
            0,
            &lossy_history(
                w,
                h,
                gray,
                0,
                4,
                dist,
                idx,
                "",
                &format!(" o0,0,{effort} o0,19,{pdc}{ac}"),
            ),
        ));
    }
    // 3. Center-first group order with progressive AC, QProgressive AC, and progressive DC 1-2.
    for (idx, &(w, h, cx, cy, effort, dist, prog)) in [
        (512usize, 512usize, -1i64, -1i64, 7i64, 1.0f32, " o0,17,1"),
        (512, 512, 400, 100, 3, 3.0, " o0,18,1"),
        (513, 513, 0, 0, 7, 1.0, " o0,19,1 o0,17,1"),
        (512, 512, 260, 200, 7, 1.0, " o0,19,2 o0,17,1"),
    ]
    .iter()
    .enumerate()
    {
        let mut settings = format!(" o0,0,{effort} o0,13,1{prog}");
        if cx >= 0 {
            settings.push_str(&format!(" o0,14,{cx}"));
        }
        if cy >= 0 {
            settings.push_str(&format!(" o0,15,{cy}"));
        }
        requests.push(run(
            0,
            0,
            &lossy_history(w, h, false, 0, 4, dist, idx, "", &settings),
        ));
    }
    // 4. Responsive VarDCT extra channels (alpha + depth/thermal) with progressive AC/QProgressive.
    for (idx, &(effort, dist, prog, separate)) in [
        (3i64, 1.0f32, " o0,16,1 o0,17,1", false),
        (7, 1.0, " o0,16,1 o0,17,1", false),
        (7, 3.0, " o0,16,1 o0,18,1", true),
        (9, 1.0, " o0,16,1 o0,17,1", false),
    ]
    .iter()
    .enumerate()
    {
        requests.push(run(
            0,
            0,
            &alpha_history(
                72,
                64,
                idx == 1,
                0,
                4,
                2,
                dist,
                idx,
                separate,
                "",
                &format!(" o0,0,{effort}{prog}"),
            ),
        ));
    }
    requests.push(run(
        0,
        0,
        &extra_channels_history(
            80,
            72,
            false,
            true,
            &[(1, 8), (6, 8)],
            1.0,
            0,
            " o0,0,7 o0,16,1 o0,17,1",
        ),
    ));

    let expected: Vec<&str> = LOSSY_SITES
        .iter()
        .chain(&[
            "src/jxl/modular/encoding/enc_ma.rs",
            "src/jxl/modular/transform/squeeze.rs",
        ])
        .copied()
        .collect();
    lossy_gate("progressive", requests, &expected);
}

#[test]
fn enc_public_animation_matches_the_original_target() {
    let mut requests = Vec::new();
    let sched = output_schedule(128 * 128 * 4 * 2 + 16384);

    // 1. Multi-frame lossy VarDCT animations (RGB8 with timecodes/loops,
    // RGBA8 with alpha blending & references, Gray+Alpha16 BE, RGBA float32).
    requests.push(run(
        0,
        0,
        &format!(
            "Bw:32,h:24,anim:1,tn:1000,td:1,nl:2,tc:1 G0 s- d0,{} \
             h0,100,66051,0,0,0,0,0,0,0,0,0,0,0,1 a0,3,2,0,0,2304,1,32,24 \
             h0,250,66052,0,0,0,0,0,0,0,0,0,0,0,1 a0,3,2,0,0,2304,2,32,24 \
             h0,500,66053,0,1,0,0,0,0,0,0,0,0,0,0 a0,3,2,0,0,2304,3,32,24 Z {sched} S",
            bits(1.0),
        ),
    ));
    requests.push(run(
        0,
        0,
        &format!(
            "Bw:24,h:20,ec:1,ab:8,anim:1,tn:30,td:1001 G0 s- d0,{} \
             h0,33,0,0,0,0,0,0,0,0,0,0,0,0,1 a0,4,2,0,0,1920,10,24,20 \
             h0,67,0,0,0,0,0,0,0,0,2,1,0,1,1 a0,4,2,0,0,1920,11,24,20 \
             h0,100,0,0,1,0,0,0,0,0,2,1,0,0,0 a0,4,2,0,0,1920,12,24,20 Z {sched} S",
            bits(1.2),
        ),
    ));
    requests.push(run(
        0,
        0,
        &format!(
            "L10 Bw:16,h:12,bits:32,exp:8,ec:1,ab:32,aexp:8,anim:1,tn:60,td:1 g0 s- d0,{} \
             h0,10,0,0,0,0,0,0,0,0,0,0,0,0,1 a0,4,0,0,0,3072,18,16,12 \
             h0,20,0,0,1,0,0,0,0,0,2,1,0,0,0 a0,4,0,0,0,3072,19,16,12 Z {sched} S",
            bits(1.0),
        ),
    ));

    // 2. Lossless Modular animation (effort 2 and effort 7) + multi-frame still.
    for effort in [2i64, 7] {
        requests.push(run(
            0,
            0,
            &format!(
                "Bw:20,h:16,ec:1,ab:8,orig:1,anim:1,tn:100,td:1 G0 s- y0,1 o0,0,{effort} \
                 h0,12,0,0,0,0,0,0,0,0,0,0,0,0,1 a0,4,2,0,0,1280,10,20,16 \
                 h0,24,0,0,1,0,0,0,0,0,2,1,0,0,0 a0,4,2,0,0,1280,11,20,16 Z {sched} S"
            ),
        ));
    }
    requests.push(run(
        0,
        0,
        &format!(
            "Bw:16,h:16,orig:1 G0 s- y0,1 o0,0,1 \
             a0,3,2,0,0,768,1,16,16 a0,3,2,0,0,768,2,16,16 Z {sched} S"
        ),
    ));

    // 3. Cropped frames (positive, overhanging, negative larger-than-canvas),
    // blend modes (REPLACE/ADD/BLEND/MULADD/MUL), extra-channel blend info,
    // reference slots 1 & 2, and frame names.
    for (orig, mode_ops) in [(0u8, format!("d0,{}", bits(1.0))), (1, "y0,1".to_string())] {
        requests.push(run(
            0,
            0,
            &format!(
                "Bw:48,h:40,ec:1,ab:8,orig:{orig},anim:1,tn:100,td:1 G0 s- {mode_ops} \
                 h0,10,0,0,0,0,0,0,0,0,0,0,0,0,1 N0,62617365 a0,4,2,0,0,7680,10,48,40 \
                 h0,15,0,0,0,1,10,8,20,16,2,1,0,1,2 t0,0,3,1,0,0 N0,63726f70 a0,4,2,0,0,1280,11,20,16 \
                 h0,20,0,0,1,1,-8,-6,64,52,4,2,0,1,0 a0,4,2,0,0,13312,12,64,52 Z {sched} S"
            ),
        ));
    }

    // 4. Mixed settings per frame (lossless + lossy VarDCT + lossy Modular),
    // JxlEncoderSetFrameBitDepth, JxlEncoderSetUpsamplingMode, and multi-frame jxli.
    requests.push(run(
        0,
        0,
        &format!(
            "U1 Bw:32,h:32,ec:1,ab:8,orig:1,anim:1,tn:100,td:1 G0 \
             s- y0,1 o0,0,7 o0,31,1 h0,10,0,0,0,0,0,0,0,0,0,0,0,0,1 \
             s- y1,0 d1,{} o1,0,5 h1,20,0,0,0,1,4,4,24,24,2,1,0,0,1 \
             s1 o2,11,1 d2,{} o2,0,3 o2,31,1 h2,30,0,0,1,0,0,0,0,0,0,0,0,0,0 \
             a0,4,2,0,0,4096,10,32,32 \
             a1,4,2,0,0,2304,11,24,24 \
             a2,4,2,0,0,4096,12,32,32 Z {sched} S",
            bits(1.5),
            bits(2.0),
        ),
    ));
    requests.push(run(
        0,
        0,
        &format!(
            "Bw:32,h:32 G0 u2,0 s- d0,{} o0,2,2 a0,3,2,0,0,3072,2,32,32 Z {sched} S",
            bits(1.0),
        ),
    ));
    requests.push(run(
        0,
        0,
        &format!(
            "Bw:20,h:16,bits:10,ec:1,ab:10,orig:1,anim:1,tn:10,td:1 G0 \
             s- y0,1 W0,0,0,0 h0,10,0,0,0,0,0,0,0,0,0,0,0,0,0 \
             s0 W1,1,0,0 h1,20,0,0,1,0,0,0,0,0,0,0,0,0,0 \
             a0,4,3,0,0,2560,18,20,16 a1,4,3,0,0,2560,19,20,16 Z {sched} S"
        ),
    ));

    // 5. Cross-frame animation patches (`patches = 1` + `save_as_reference = 1`).
    {
        let make_glyphs = |w: usize, h: usize, variant: usize| -> String {
            let mut out = vec![240u8; w * h * 3];
            let glyphs: [[u8; 6]; 4] = [
                [0b111110, 0b100010, 0b100010, 0b111110, 0b100010, 0b100010],
                [0b111100, 0b100010, 0b111100, 0b100010, 0b100010, 0b111100],
                [0b011110, 0b100000, 0b100000, 0b100000, 0b100000, 0b011110],
                [0b111110, 0b100000, 0b111100, 0b100000, 0b100000, 0b111110],
            ];
            for row in 0..(h - 12) / 12 {
                for col in 0..(w - 12) / 12 {
                    let g_idx = (row * 3 + col + variant) % glyphs.len();
                    let y0 = 6 + row * 12;
                    let x0 = 6 + col * 12;
                    for (dy, &bits_row) in glyphs[g_idx].iter().enumerate() {
                        for dx in 0..6 {
                            if (bits_row >> (5 - dx)) & 1 != 0 {
                                let base = ((y0 + dy) * w + (x0 + dx)) * 3;
                                out[base] = 20 + (g_idx as u8) * 10;
                                out[base + 1] = 18;
                                out[base + 2] = 30;
                            }
                        }
                    }
                }
            }
            driver::hex(&out)
        };
        let p0 = make_glyphs(128, 128, 0);
        let p1 = make_glyphs(96, 96, 1);
        requests.push(run(
            0,
            0,
            &format!(
                "Bw:128,h:128,anim:1,tn:100,td:1 G0 s- d0,{} o0,8,1 \
                 h0,50,0,0,0,0,0,0,0,0,0,0,0,0,1 a0,3,2,0,0,49152,x{p0} \
                 h0,50,0,0,1,1,16,16,96,96,0,1,0,0,0 a0,3,2,0,0,27648,x{p1} Z {sched} S",
                bits(1.0),
            ),
        ));
    }

    // 6. Streaming multi-frame animation (> 8 groups: 768x768, output_mode 2).
    {
        let size = 768 * 768 * 3;
        requests.push(run(
            0,
            0,
            &format!(
                "U1 Bw:768,h:768,anim:1,tn:10,td:1 G0 s- d0,{} o0,34,2 o0,40,2 w0,0,0,0 \
                 h0,5,0,0,0,0,0,0,0,0,0,0,0,0,1 a0,3,2,0,0,{size},2,768,768 \
                 h0,10,0,0,1,0,0,0,0,0,0,0,0,0,0 a0,3,2,0,0,{size},3,768,768 Z i r S",
                bits(1.0),
            ),
        ));
    }

    // 7. Error paths preserving partial output (`save_as_reference = 3`,
    // invalid extra-channel blend source).
    requests.push(run(
        0,
        0,
        &format!(
            "U1 Bw:16,h:16,anim:1,tn:10,td:1 G0 s- d0,{} \
             h0,10,0,0,0,0,0,0,0,0,0,0,0,0,1 a0,3,2,0,0,768,1,16,16 \
             h0,20,0,0,1,0,0,0,0,0,0,0,0,0,3 a0,3,2,0,0,768,2,16,16 Z p4096 S",
            bits(1.0),
        ),
    ));

    let expected: Vec<&str> = LOSSY_SITES.iter().chain(ALPHA_SITES).copied().collect();
    lossy_gate("animation", requests, &expected);
}

#[test]
fn enc_public_brob_and_jpeg_recompression_matches_the_original_target() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixture = |rel: &str| {
        let p = root.join(rel);
        assert!(p.is_file(), "missing JPEG fixture: {}", p.display());
        format!("@{}", p.to_str().expect("UTF-8 path"))
    };

    let mut requests = Vec::new();

    // 1. Compressed brob boxes across brotli_effort levels (with a lossy frame
    // exercising the full VarDCT + brob container path).
    for effort in [-1i64, 0, 4, 9] {
        requests.push(run(
            0,
            0,
            &format!(
                "X Bw:32,h:24 G0 s- d0,{} o0,32,{effort} \
                 O45786966,128,1 a0,3,2,0,0,2304,1,32,24 F O786d6c20,512,1 Y P64 S",
                bits(1.0),
            ),
        ));
    }

    // 2. Lossless JPEG recompression across 4:4:4 (CfL on/off), 4:2:0 (LFS 0/1),
    // 4:2:2, 4:4:0, asymmetric, gray, progressive, restart markers, Exif+XMP+brob,
    // Orientation+ICC, and non-interleaved scans.
    let jpeg_fixtures = [
        "tests/data/jpeg-reconstruction/rgb-baseline.jpg",
        "tests/data/jpeg-reconstruction/rgb-progressive.jpg",
        "tests/data/jpeg-reconstruction/rgb-restarts.jpg",
        "tests/data/jpeg-metadata/gray.jpg",
        "tests/data/ycbcr-jpeg-444-3x257.jpg",
        "tests/data/ycbcr-jpeg-440-1x1.jpg",
        "tests/data/ycbcr-jpeg-422-1x1.jpg",
        "upstream/libjxl/testdata/jxl/jpeg_reconstruction/1x1_exif_xmp.jpg",
        "upstream/libjxl/testdata/jxl/jpeg_reconstruction/sideways_bench.jpg",
        "upstream/libjxl/testdata/jxl/jpeg_reconstruction/bicycles_restarts.jpg",
        "upstream/libjxl/testdata/jxl/flower/flower_cropped.jpg",
        "upstream/libjxl/testdata/jxl/flower/flower_small.q85_420_non_interleaved.jpg",
        "upstream/libjxl/testdata/jxl/flower/flower_small.q85_444_non_interleaved.jpg",
        "upstream/libjxl/testdata/jxl/flower/flower.png.im_q85_asymmetric.jpg",
        "upstream/libjxl/testdata/jxl/flower/flower.png.im_q85_luma_subsample.jpg",
    ];
    for rel in jpeg_fixtures {
        let arg = fixture(rel);
        requests.push(run(0, 0, &format!("s- U1 J1 j0,{arg} Z P64 e")));
    }

    // CfL off vs on on 4:4:4, LFS 0 vs 1 on 4:2:0, progressive AC on JPEG.
    let rgb_base = fixture("tests/data/jpeg-reconstruction/rgb-baseline.jpg");
    let cropped = fixture("upstream/libjxl/testdata/jxl/flower/flower_cropped.jpg");
    requests.push(run(
        0,
        0,
        &format!("s- U1 J1 o0,30,0 j0,{rgb_base} Z P64 e"),
    ));
    requests.push(run(0, 0, &format!("s- U1 J1 o0,42,0 j0,{cropped} Z P64 e")));
    requests.push(run(0, 0, &format!("s- U1 J1 o0,42,1 j0,{cropped} Z P64 e")));
    requests.push(run(0, 0, &format!("s- U1 J1 o0,17,1 j0,{cropped} Z P64 e")));

    // Multi-frame JPEG animation.
    let base_arg = fixture("tests/data/jpeg-metadata/baseline.jpg");
    let prog_arg = fixture("tests/data/jpeg-metadata/progressive.jpg");
    let base_bytes = std::fs::read(root.join("tests/data/jpeg-metadata/baseline.jpg")).unwrap();
    let parsed = jxl::jxl::jpeg::enc_jpeg_data::parse_jpg(&base_bytes).unwrap();
    let (w, h) = (parsed.width as usize, parsed.height as usize);
    requests.push(run(
        0,
        0,
        &format!(
            "U1 Bw:{w},h:{h},orig:1,anim:1,tn:30,td:1 G0 s- \
             h0,10,0,0,0,0,0,0,0,0,0,0,0,0,0 j0,{base_arg} \
             h0,20,0,0,1,0,0,0,0,0,0,0,0,0,0 j0,{prog_arg} Z P64 e"
        ),
    ));

    let expected: &[&str] = &[
        "src/jxl/enc_chroma_from_luma.rs",
        "src/jxl/enc_cluster.rs",
        "src/jxl/enc_entropy_coder.rs",
        "src/jxl/enc_entropy.rs",
        "src/jxl/enc_group.rs",
        "src/jxl/memory_manager_internal.rs",
        "src/jxl/modular/encoding/enc_ma.rs",
    ];
    lossy_gate("brob-and-jpeg-recompression", requests, expected);
}

#[test]
fn enc_public_lossy_patches_off_and_extra_channels_match_the_original_target() {
    let expected: Vec<&str> = LOSSY_SITES.iter().chain(ALPHA_SITES).copied().collect();
    lossy_gate(
        "lossy-patches-off-extra-channels",
        patches_off_and_extra_channels(),
        &expected,
    );
}

#[test]
fn enc_public_fast_lossless_matches_the_original_target() {
    let mut requests = Vec::new();
    let mut variant = 0usize;
    for &(xsize, ysize) in &[
        (1usize, 1usize),
        (7, 9),
        (15, 16),
        (16, 17),
        (31, 33),
        (256, 256),
        (257, 259),
        (513, 300),
    ] {
        for gray in [false, true] {
            for depth in [8usize, 16] {
                for alpha in [false, true] {
                    let (data_type, bytes) = if depth > 8 { (3, 2) } else { (2, 1) };
                    let channels = if gray { 1 } else { 3 } + usize::from(alpha);
                    let endianness = variant % 3;
                    let align = [0, 1, 4, 16, 3][variant % 5];
                    let row = xsize * channels * bytes;
                    let stride = if align < 2 || row.is_multiple_of(align) {
                        row
                    } else {
                        row + align - row % align
                    };
                    let size = stride * (ysize - 1) + row;
                    let mut info = format!("Bw:{xsize},h:{ysize},orig:1");
                    if depth != 8 {
                        info.push_str(&format!(",bits:{depth}"));
                    }
                    if alpha {
                        info.push_str(&format!(",ec:1,ab:{depth}"));
                    }
                    if gray {
                        info.push_str(",c:1");
                    }
                    let prefix = if depth > 12 { "L10 " } else { "" };
                    let content = (variant % 5) + if alpha { 16 * (2 + variant % 2) } else { 0 };
                    let frame = format!(
                        "a0,{channels},{data_type},{endianness},{align},{size},{content},{xsize},{ysize}"
                    );
                    let schedule = output_schedule(size + size / 4 + 4096);
                    requests.push(run(
                        0,
                        0,
                        &format!(
                            "{prefix}{info} G{} s- o0,0,1 y0,1 {frame} Z {schedule}",
                            u8::from(gray)
                        ),
                    ));
                    // Also cover chunked + streaming output processor on multi-group and odd sizes.
                    if (xsize == 15 || xsize == 257) && variant.is_multiple_of(2) {
                        let num_ec = usize::from(alpha);
                        let chunked = format!(
                            "c0,1,{channels},{data_type},{endianness},{align},{content},{xsize},{ysize},{},0,{data_type},{num_ec}",
                            stride - row
                        );
                        requests.push(run(
                            0,
                            0,
                            &format!(
                                "{prefix}{info} G{} s- o0,0,1 y0,1 w0,1,0,0 {chunked} Z r",
                                u8::from(gray)
                            ),
                        ));
                    }
                    variant += 1;
                }
            }
        }
    }
    // Custom 10/12/14/15-bit depths covering all SIMD bit-depth encoders.
    for depth in [10usize, 12, 14, 15] {
        let prefix = if depth > 12 { "L10 " } else { "" };
        let size = 37 * 29 * 4 * 2;
        let schedule = output_schedule(size + size / 4 + 4096);
        requests.push(run(
            0,
            0,
            &format!(
                "{prefix}Bw:37,h:29,orig:1,bits:{depth},ec:1,ab:{depth} G0 s- o0,0,1 y0,1 W0,1,0,0 a0,4,3,0,0,{size},36,37,29 Z {schedule}"
            ),
        ));
    }
    let _guard = lock();
    let result = compare_family("fast-lossless", &requests);
    assert_reached("fast-lossless", &result, &["src/jxl/enc_fast_lossless.rs"]);
    assert_family("fast-lossless", &result);
    assert!(
        result.scalar_differs > 0,
        "scalar (CHUNK_SIZE=8) and {} (CHUNK_SIZE=16) must produce distinct bitstreams on odd/RLE inputs",
        target().name()
    );
}

#[test]
fn enc_public_general_modular_and_patches_match_the_original_target() {
    let mut requests = Vec::new();
    // General Modular lossless across efforts 2–11 (gray, RGB, RGBA, 8/16-bit,
    // float, responsive, RCT, streaming).
    for (idx, effort) in [2, 3, 5, 7, 9, 10, 11].iter().copied().enumerate() {
        let prefix = if effort >= 10 { "A " } else { "" };
        let (w, h) = if effort >= 10 { (16, 16) } else { (49, 37) };
        let gray = idx % 3 == 1;
        let alpha = idx % 2 == 1;
        let channels = if gray { 1 } else { 3 } + usize::from(alpha);
        let size = w * h * channels;
        let mut info = format!("Bw:{w},h:{h},orig:1");
        if gray {
            info.push_str(",c:1");
        }
        if alpha {
            info.push_str(",ec:1,ab:8");
        }
        let content = 4 + if alpha { 32 } else { 0 };
        let responsive = i32::from(idx % 2 == 1);
        let schedule = output_schedule(size + size / 2 + 4096);
        requests.push(run(
            0,
            0,
            &format!(
                "{prefix}{info} G{} s- o0,0,{effort} y0,1 o0,16,{responsive} a0,{channels},2,0,0,{size},{content},{w},{h} Z {schedule}",
                u8::from(gray)
            ),
        ));
    }
    // 16-bit & f32 lossless Modular (effort 7).
    {
        let size16 = 32 * 24 * 3 * 2;
        let sched16 = output_schedule(size16 + 4096);
        requests.push(run(
            0,
            0,
            &format!("L10 Bw:32,h:24,bits:16,orig:1 G0 s- o0,0,7 y0,1 a0,3,3,0,0,{size16},4,32,24 Z {sched16}"),
        ));
        let size32 = 24 * 20 * 3 * 4;
        let sched32 = output_schedule(size32 + 4096);
        requests.push(run(
            0,
            0,
            &format!("L10 Bw:24,h:20,bits:32,exp:8,orig:1 g0 s- o0,0,7 y0,1 a0,3,0,0,0,{size32},4,24,20 Z {sched32}"),
        ));
    }
    // General Modular lossy across efforts 2, 3, 7, 9, 10 (d0.5, d1.0, d3.0,
    // XYB & original-profile, responsive, lossy/delta palette).
    for (idx, (effort, distance, orig, responsive)) in [
        (2, 0.5f32, 0, 0),
        (3, 1.0, 1, 1),
        (7, 1.0, 0, 1),
        (7, 3.0, 0, 0),
        (9, 0.5, 0, 1),
        (10, 1.0, 0, 0),
    ]
    .iter()
    .copied()
    .enumerate()
    {
        let prefix = if effort >= 10 { "A " } else { "" };
        let (w, h) = if effort >= 10 { (16, 16) } else { (48, 36) };
        let size = w * h * 3;
        let schedule = output_schedule(size + 4096);
        let dots = if effort >= 7 && distance >= 3.0 {
            " o0,7,0"
        } else {
            ""
        };
        let extra = if idx == 1 { " o0,23,1 o0,22,0" } else { "" };
        requests.push(run(
            0,
            0,
            &format!(
                "{prefix}Bw:{w},h:{h},orig:{orig} G0 s- o0,0,{effort} o0,11,1 d0,{} o0,16,{responsive}{dots}{extra} a0,3,2,0,0,{size},4,{w},{h} Z {schedule}",
                bits(distance)
            ),
        ));
    }
    // Streaming Modular (>8 groups at effort 3 and 7).
    for effort in [3, 7] {
        let size = 513 * 513 * 3;
        let schedule = output_schedule(size + 4096);
        requests.push(run(
            0,
            0,
            &format!(
                "Bw:513,h:513,orig:1 G0 s- o0,0,{effort} y0,1 o0,26,0 o0,34,3 a0,3,2,0,0,{size},4,513,513 Z {schedule}"
            ),
        ));
    }
    // VarDCT e7 screen/text-like content with default patches (gray & RGB,
    // d0.5, d1.0, d2.9).
    for (idx, &(w, h)) in [(64, 64), (96, 64), (128, 128)].iter().enumerate() {
        for distance in [0.5f32, 1.0, 2.9] {
            requests.push(run(
                0,
                0,
                &lossy_history(w, h, idx % 2 == 1, 0, 5, distance, idx, "", ""),
            ));
        }
    }
    // Modular lossless with patches enabled on text-like content.
    {
        let size = 96 * 96 * 3;
        let schedule = output_schedule(size + 4096);
        requests.push(run(
            0,
            0,
            &format!(
                "Bw:96,h:96,orig:1 G0 s- o0,0,7 y0,1 o0,8,1 a0,3,2,0,0,{size},5,96,96 Z {schedule}"
            ),
        ));
    }
    let expected: Vec<&str> = LOSSY_SITES
        .iter()
        .chain(ALPHA_SITES)
        .chain(LOSSLESS_SITES)
        .copied()
        .collect();
    let _guard = lock();
    let result = compare_family("general-modular-and-patches", &requests);
    assert_eq!(result.admissions, 0, "all histories must be admitted");
    assert_reached("general-modular-and-patches", &result, &expected);
    assert_family("general-modular-and-patches", &result);
}

#[test]
fn enc_public_output_processor_and_chunked_input_match_the_original_target() {
    let mut requests = processor_and_chunked();
    requests.extend(streaming_suite());
    lossy_gate("processor-chunked", requests, LOSSY_SITES);
}

#[test]
fn enc_public_engine_profile_d1_d2_matches_the_original_target() {
    let expected: Vec<&str> = LOSSY_SITES.iter().chain(ALPHA_SITES).copied().collect();
    lossy_gate("engine-e7-d1-d2", engine_profile(), &expected);
}

#[test]
fn enc_public_streaming_gate_sizes_match_the_original_target() {
    let mut requests = Vec::new();
    for (index, (xsize, ysize)) in [(768, 768), (1024, 1024), (2048, 1536)]
        .into_iter()
        .enumerate()
    {
        requests.extend(gate_histories(xsize, ysize, 3 * index));
    }
    requests.extend(gate_histories(2049, 2049, 1));
    lossy_gate("streaming-gate", requests, LOSSY_SITES);
}

#[test]
fn enc_public_streaming_gate_4000x3000_matches_the_original_target() {
    lossy_gate(
        "streaming-gate-4000x3000",
        gate_histories(4000, 3000, 2),
        LOSSY_SITES,
    );
}

// The scalar gate's thin shapes on the SIMD path (ADR-0027, amendment
// 2026-11-17): the gate's eight histories (seed 2) at 2049x257 and 257x2049
// (one DC-group boundary in one direction) and 4097x9 and 9x4097 (three DC
// groups in a row, a side above 2^12). Every encode must match
// (assert_family); unlike the large gates, they do not also require each
// SIMD call site of the lossy profile (assert_reached), which those reach.
fn thin_streaming_gate(family: &str, (xsize, ysize): (usize, usize)) {
    let _guard = lock();
    let result = compare_family(family, &gate_histories(xsize, ysize, 2));
    assert_family(family, &result);
}

#[test]
fn enc_public_streaming_gate_2049x257_matches_the_original_target() {
    thin_streaming_gate("streaming-gate-2049x257", (2049, 257));
}

#[test]
fn enc_public_streaming_gate_257x2049_matches_the_original_target() {
    thin_streaming_gate("streaming-gate-257x2049", (257, 2049));
}

#[test]
fn enc_public_streaming_gate_4097x9_matches_the_original_target() {
    thin_streaming_gate("streaming-gate-4097x9", (4097, 9));
}

#[test]
fn enc_public_streaming_gate_9x4097_matches_the_original_target() {
    thin_streaming_gate("streaming-gate-9x4097", (9, 4097));
}

/// Issue #117 SIMD gate (NEON & Rosetta 2 AVX2): `PermuteGroups` centerfirst
/// (one-shot & streaming modes 0/1/2, custom centers across all 4 sides),
/// `OutputModeComparisonTest` at effort 3 d=2.0, `StreamingSamePixels` VarDCT
/// instances (efforts 3/5/6/7, d=1.0 & d=4.0, RGB & RGBA, default vs buffering
/// 3), full buffering product (-1..=3 across `<= 2048` and `> 2048`),
/// `EncoderStreamingTest` 16-bit container & `fast_lossless`, and multi-DC-group
/// chunked input across all sample types.
#[test]
fn enc_public_streaming_step2_gate_matches_the_original_target() {
    let mut requests = Vec::new();

    // 1. PermuteGroups (centerfirst) one-shot & streaming (modes 0, 1, 2).
    for (idx, &(w, h, cx, cy, buffering, mode)) in [
        (512usize, 512usize, -1i64, -1i64, 0i32, 0i32),
        (768, 512, 300, 384, 0, 0),
        (768, 512, 384, 460, 0, 0),
        (768, 512, 460, 384, 0, 0),
        (768, 512, 384, 300, 0, 0),
        (768, 768, -1, -1, 2, 0),
        (768, 768, 300, 450, 2, 1),
        (768, 768, 100, 600, 2, 2),
        (2049, 257, 1500, 100, 2, 0),
        (2049, 257, 1500, 100, 2, 2),
    ]
    .iter()
    .enumerate()
    {
        let mut settings = format!(" o0,0,3 o0,34,{buffering} o0,40,{mode} o0,13,1");
        if cx >= 0 {
            settings.push_str(&format!(" o0,14,{cx}"));
        }
        if cy >= 0 {
            settings.push_str(&format!(" o0,15,{cy}"));
        }
        requests.push(run(
            0,
            0,
            &lossy_history(w, h, idx % 4 == 3, idx % 4, 4, 2.0, idx, "", &settings),
        ));
    }

    // 2. OutputModeComparisonTest at effort 3 d=2.0 (modes 0/1/2 x group_order 0/1).
    for output_mode in [0i32, 1, 2] {
        for group_order in [0i32, 1] {
            let settings = format!(" o0,0,3 o0,34,2 o0,40,{output_mode} o0,13,{group_order}");
            let mask = if output_mode == 1 { 0 } else { 4 };
            requests.push(run(
                0,
                0,
                &processor_history(
                    1024,
                    768,
                    false,
                    0,
                    4,
                    2.0,
                    0,
                    &settings,
                    &format!("w{mask},0,0,0"),
                    false,
                ),
            ));
        }
    }

    // 3. StreamingSamePixels VarDCT instances (efforts 3, 5, 6, 7; d=1.0 & d=4.0;
    //    RGB & RGBA; default buffering vs buffering 3).
    for alpha in [false, true] {
        for effort in [3i32, 5, 6, 7] {
            for distance in [1.0f32, 4.0] {
                for buffering in [-1i32, 3] {
                    let mut settings =
                        format!(" o0,0,{effort} o0,26,1 f0,21,{} o0,38,0", bits(-1.0));
                    if buffering != -1 {
                        settings.push_str(&format!(" o0,34,{buffering}"));
                    }
                    let variant = effort as usize + usize::from(alpha) * 4;
                    let hist = if alpha {
                        alpha_history(
                            769, 513, false, 0, 4, 2, distance, variant, false, "", &settings,
                        )
                    } else {
                        lossy_history(769, 513, false, 0, 4, distance, variant, "", &settings)
                    };
                    requests.push(run(0, 0, &hist));
                }
            }
        }
    }

    // 4. Full buffering product (-1, 0, 1, 2, 3) across <= 2048 and > 2048.
    let mut k = 0usize;
    for &(w, h) in &[(768usize, 768usize), (2049, 257)] {
        for buffering in [-1i32, 0, 1, 2, 3] {
            let settings = if buffering == -1 {
                String::new()
            } else {
                format!(" o0,34,{buffering}")
            };
            let hist = lossy_history(
                w,
                h,
                k % 2 == 1,
                k % 4,
                4,
                [1.0, 2.0][k % 2],
                k,
                "",
                &settings,
            );
            let (input, _) = hist.split_once(" Z ").unwrap();
            requests.push(run(0, 0, &format!("{input} Z p4194304 p4194304")));
            let mask = if k.is_multiple_of(2) { 0 } else { 4 };
            requests.push(run(0, 0, &format!("{input} Z w{mask},0,0,0 i r")));
            k += 1;
        }
    }

    // 5. Multi-DC-group chunked input across all 4 sample types + fast-lossless
    //    EncoderStreamingTest instances (output modes 0, 1, 2).
    for (idx, &(w, h, gray, alpha, type_index, buffering, mode)) in [
        (2049usize, 257usize, false, false, 0usize, 2i32, 0i32),
        (2049, 257, true, false, 1, 3, 1),
        (2049, 257, false, false, 2, 2, 2),
        (2049, 257, false, false, 3, 1, 0),
        (257, 2049, false, true, 0, 2, 1),
    ]
    .iter()
    .enumerate()
    {
        let settings = format!(" o0,34,{buffering} o0,40,{mode}");
        let mask = if mode == 1 { 0 } else { 4 };
        let proc_str = format!("w{mask},3,0,0");
        requests.push(run(
            0,
            0,
            &chunked_history(
                w,
                h,
                gray,
                alpha,
                0,
                type_index,
                1 + idx % 4,
                [1.0, 2.0, 0.5, 1.5][idx % 4],
                idx,
                &settings,
                Some(proc_str.as_str()),
            ),
        ));
    }

    let expected: Vec<&str> = LOSSY_SITES.iter().chain(ALPHA_SITES).copied().collect();
    lossy_gate("streaming-step2", requests, &expected);
}

#[test]
fn enc_public_color_icc_and_hdr_matches_the_original_target() {
    let _guard = lock();
    let icc_hex = |rel: &str| {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data")
            .join(rel);
        driver::hex(&std::fs::read(path).expect("ICC fixture must exist"))
    };
    let p3_icc = icc_hex("encoder-color/DisplayP3-v4.icc");
    let rec2020_icc = icc_hex("encoder-color/Rec2020-v4.icc");
    let sgrey_icc = icc_hex("encoder-color/sGrey-v4.icc");
    let cmyk_icc = icc_hex("encoder-color/CGATS001Compat-v2-micro.icc");
    let gamma = (1.0f64 / 2.2).to_bits();

    let mut requests = Vec::new();
    let (w, h) = (33usize, 29usize);
    let enum_cases: [(&str, bool, &str, u32, usize); 6] = [
        ("C0.1.11.13.0.1", false, "", 2, 1),
        ("C0.1.11.8.0.1", false, ",bits:16,exp:5", 5, 2),
        ("C0.1.9.16.0.1", false, ",bits:16", 3, 2),
        ("C0.1.9.18.0.1", false, ",bits:16", 3, 2),
        (&format!("C0.1.1.65535.{gamma}.1"), false, "", 2, 1),
        (&format!("C1.1.1.65535.{gamma}.1"), true, "", 2, 1),
    ];
    for (idx, &(color_op, gray, depth, data_type, bytes)) in enum_cases.iter().enumerate() {
        let channels = if gray { 1 } else { 3 };
        let size = w * h * channels * bytes;
        let bound = size * 4 + 4096;
        for orig in [0u8, 1] {
            let c_field = if gray { ",c:1" } else { "" };
            requests.push(run(
                0,
                0,
                &format!(
                    "Bw:{w},h:{h}{depth}{c_field},orig:{orig} {color_op} s- d0,{} \
                     a0,{channels},{data_type},0,0,{size},{},{w},{h} Z {}",
                    bits(1.0),
                    1 + (idx + orig as usize) % 4,
                    output_schedule(bound),
                ),
            ));
        }
    }
    for (idx, (icc, gray)) in [(&p3_icc, false), (&rec2020_icc, false), (&sgrey_icc, true)]
        .into_iter()
        .enumerate()
    {
        let channels = if gray { 1 } else { 3 };
        let size = w * h * channels;
        let bound = size * 4 + icc.len() + 4096;
        let c_field = if gray { ",c:1" } else { "" };
        for orig in [0u8, 1] {
            requests.push(run(
                0,
                0,
                &format!(
                    "Bw:{w},h:{h}{c_field},orig:{orig} Q{icc} s- d0,{} \
                     a0,{channels},2,0,0,{size},{},{w},{h} Z {}",
                    bits(1.0),
                    1 + (idx + orig as usize) % 4,
                    output_schedule(bound),
                ),
            ));
        }
    }
    // CMYK (XYB + original-profile).
    for orig in [0u8, 1] {
        let cmy_size = w * h * 3;
        let k_size = w * h;
        requests.push(run(
            0,
            0,
            &format!(
                "Bw:{w},h:{h},ec:1,orig:{orig} K0,4,8,0,0,0,0,0,0,0,0 Q{cmyk_icc} s- d0,{} \
                 a0,3,2,0,0,{cmy_size},2,{w},{h} E0,1,2,0,0,{k_size},0,3,{w},{h} Z {}",
                bits(1.0),
                output_schedule(cmy_size * 4 + cmyk_icc.len() + 4096),
            ),
        ));
    }
    let result = compare_family("color-icc-hdr", &requests);
    assert_family("color-icc-hdr", &result);
}

// ---------------------------------------------------------------------------
// Lossless effort 2 (`LosslessThunderConfig::encode_pixels`).

fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

/// tests/parity/whole_image.rs's `pixels`, plus a photo-like mode (5).
fn pixels(w: usize, h: usize, gray: bool, depth: u32, mode: usize) -> Vec<u8> {
    let channels = if gray { 1 } else { 3 };
    let mut seed = 0xc0ffee77119955u64;
    (0..w * h * channels)
        .flat_map(|i| {
            let v = match mode {
                0 => 0,
                1 => {
                    if i % 3 == 0 {
                        65535
                    } else {
                        317
                    }
                }
                2 => (i * 173 + i * i * 29 + 61) as u16,
                3 => ((i * 7) % 5) as u16,
                5 => {
                    let (p, c) = (i / channels, i % channels);
                    let (x, y) = (p % w, p / w);
                    let smooth = (x * 3 + y * 2 + c * 50) % 512;
                    let tri = if smooth < 256 { smooth } else { 511 - smooth };
                    let noise = (next(&mut seed) % 24) as usize;
                    let v = tri + noise + if (x / 13 + y / 9) % 5 == 0 { 60 } else { 0 };
                    if depth == 8 {
                        v.min(255) as u16
                    } else {
                        (v * 257).min(65535) as u16
                    }
                }
                _ => next(&mut seed) as u16,
            };
            if depth == 8 {
                vec![v as u8]
            } else {
                v.to_ne_bytes().to_vec()
            }
        })
        .collect()
}

/// tests/parity/whole_image.rs's `alpha_pixels`.
fn alpha_pixels(w: usize, h: usize, gray: bool, depth: u32, mode: usize) -> Vec<u8> {
    let channels = if gray { 2 } else { 4 };
    let mut seed = 0xaa558811cdef0023;
    (0..w * h * channels)
        .flat_map(|i| {
            let value = if i % channels == channels - 1 {
                match mode {
                    0 => 0,
                    1 => u16::MAX,
                    2 => [0, u16::MAX, 1, 32768, 129][(i / channels) % 5],
                    _ => next(&mut seed) as u16,
                }
            } else {
                match mode {
                    0 => (i * 173 + i * i * 29 + 61) as u16,
                    1 => 0,
                    2 => [1, 65534, 257, 32767][i % 4],
                    3 => ((i / channels) % 5) as u16,
                    _ => next(&mut seed) as u16,
                }
            };
            if depth == 8 {
                vec![value as u8]
            } else {
                value.to_ne_bytes().to_vec()
            }
        })
        .collect()
}

fn lossless_config(
    w: usize,
    h: usize,
    gray: bool,
    depth: u32,
    alpha: bool,
) -> LosslessThunderConfig {
    let depth = if depth == 8 {
        LosslessSampleDepth::Uint8
    } else {
        LosslessSampleDepth::Uint16
    };
    if alpha {
        LosslessThunderConfig::new_with_alpha(w, h, gray, depth).unwrap()
    } else {
        LosslessThunderConfig::new(w, h, gray, depth).unwrap()
    }
}

/// One lossless encode with the encoder's selection forced, and its trace.
fn port_lossless(
    (w, h, gray, depth, alpha): (usize, usize, bool, u32, bool),
    input: &[u8],
    simd: bool,
) -> (Vec<u8>, BTreeMap<String, u64>) {
    hwy::set_encoder_simd_for_test(Some(simd));
    hwy::encoder_trace_start();
    let bytes = lossless_config(w, h, gray, depth, alpha)
        .encode_pixels(input, None)
        .unwrap()
        .as_slice()
        .to_vec();
    let trace = hwy::encoder_trace_stop();
    hwy::set_encoder_simd_for_test(None);
    (bytes, trace)
}

#[test]
fn enc_public_lossless_effort2_matches_the_original_target() {
    let _guard = lock();
    let mut cases = Vec::new();
    for (w, h) in [
        (1, 1),
        (3, 2),
        (17, 9),
        (65, 33),
        (257, 3),
        (513, 3),
        (2049, 2),
        (3, 257),
        (3, 2049),
        (257, 257),
        (300, 260),
        (640, 480),
    ] {
        for gray in [false, true] {
            for depth in [8, 16] {
                for mode in 0..6 {
                    cases.push(((w, h, gray, depth, false), mode));
                    if mode < 5 {
                        cases.push(((w, h, gray, depth, true), mode));
                    }
                }
            }
        }
    }
    // The engine's 8-bit RGB and RGBA at photograph-like sizes.
    for (w, h) in [(1024, 768), (2048, 1536)] {
        cases.push(((w, h, false, 8, false), 5));
        cases.push(((w, h, false, 8, true), 4));
    }
    let mut requests = Vec::new();
    let mut simd_bytes = Vec::new();
    let mut scalar_differs = 0;
    let mut sites = BTreeMap::new();
    for &(shape, mode) in &cases {
        let (w, h, gray, depth, alpha) = shape;
        let input = if alpha {
            alpha_pixels(w, h, gray, depth, mode)
        } else {
            pixels(w, h, gray, depth, mode)
        };
        let (simd, trace) = port_lossless(shape, &input, true);
        let (scalar, _) = port_lossless(shape, &input, false);
        if scalar != simd {
            scalar_differs += 1;
        }
        for (site, count) in trace {
            *sites.entry(site).or_default() += count;
        }
        requests.push(format!(
            "ss-image{} {w} {h} {} {depth} 0 {} {}",
            if alpha { "-alpha" } else { "" },
            u32::from(gray),
            driver::hex(&input),
            driver::hex(&simd)
        ));
        simd_bytes.push(simd);
    }
    let originals = simd_common::oracle(&requests);
    let mut differing = Vec::new();
    for (((shape, mode), simd), original) in cases.iter().zip(&simd_bytes).zip(&originals) {
        let fields: Vec<&str> = original.split_whitespace().collect();
        assert_eq!(fields[0], "0", "the original encodes {shape:?} mode {mode}");
        let original = driver::unhex(fields[1]);
        if original != *simd {
            let byte = simd.iter().zip(&original).position(|(a, b)| a != b);
            differing.push(format!(
                "{shape:?} mode {mode}: first differing byte {byte:?}, sizes {}/{}",
                simd.len(),
                original.len()
            ));
        }
    }
    let result = FamilyResult {
        histories: cases.len(),
        exact: cases.len() - differing.len(),
        scalar_differs,
        differing,
        sites,
        ..FamilyResult::default()
    };
    println!(
        "lossless-e2 on {}: {} encodes, {} byte-identical with the original's {} build, {} \
         differ; the scalar encoder path differs from the SIMD path in {} of {}",
        target().name(),
        result.histories,
        result.exact,
        target().name(),
        result.differing.len(),
        result.scalar_differs,
        result.histories
    );
    for line in &result.differing {
        println!("  DIFFERS {line}");
    }
    assert_reached("lossless-e2", &result, LOSSLESS_SITES);
    assert_family("lossless-e2", &result);
}

// ---------------------------------------------------------------------------
// Photographs (optional): `JXL_ENCODER_GATE_PHOTOS` names binary 8-bit RGB
// PPM files, separated by `:`. Real images contain no NaN or infinite
// sample, so every difference here is a finding. The deep tier sets it
// (`tools/check.py --tier deep`, tests/data/photographs); once it is set, a
// run that compares no photograph fails.

/// A PPM's size and RGB samples.
fn read_ppm(path: &str) -> (usize, usize, Vec<u8>) {
    let data = std::fs::read(path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    let mut fields = Vec::new();
    let mut at = 0;
    while fields.len() < 4 {
        while data[at].is_ascii_whitespace() {
            at += 1;
        }
        let start = at;
        while !data[at].is_ascii_whitespace() {
            at += 1;
        }
        fields.push(String::from_utf8(data[start..at].to_vec()).unwrap());
    }
    assert_eq!(
        (fields[0].as_str(), fields[3].as_str()),
        ("P6", "255"),
        "{path}: 8-bit binary PPM"
    );
    let (w, h): (usize, usize) = (fields[1].parse().unwrap(), fields[2].parse().unwrap());
    (w, h, data[at + 1..at + 1 + w * h * 3].to_vec())
}

/// tools/oracle/encoder_selection.cc's EselAlpha.
fn esel_alpha(x: usize, y: usize) -> u8 {
    if (x + 2 * y) % 23 < 5 {
        return 0;
    }
    ((x * 7 + y * 3) % 256) as u8
}

/// The rectangle of an RGB image as interleaved RGB or RGBA (esel-ppm's input).
fn crop(
    image: &(usize, usize, Vec<u8>),
    (x0, y0, xsize, ysize): (usize, usize, usize, usize),
    alpha: bool,
) -> Vec<u8> {
    let channels = if alpha { 4 } else { 3 };
    let mut out = Vec::with_capacity(xsize * ysize * channels);
    for y in 0..ysize {
        for x in 0..xsize {
            let at = ((y0 + y) * image.0 + x0 + x) * 3;
            out.extend_from_slice(&image.2[at..at + 3]);
            if alpha {
                out.push(esel_alpha(x, y));
            }
        }
    }
    out
}

/// The engine's lossy encode (esel-ppm's sequence) through the port's public
/// encoder with the encoder's selection forced.
fn port_photo(
    pixels: &[u8],
    xsize: usize,
    ysize: usize,
    alpha: bool,
    distance: f32,
    simd: bool,
) -> (Vec<u8>, BTreeMap<String, u64>) {
    use jxl::jxl::codestream_header::{JxlBasicInfo, JxlOrientation};
    use jxl::jxl::color_encoding::JxlColorEncoding;
    use jxl::jxl::encode::{
        self as api, JxlEncoderFrameSettingId as Id, JxlEncoderStatus as Status,
    };
    use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
    hwy::set_encoder_simd_for_test(Some(simd));
    hwy::encoder_trace_start();
    // SAFETY: A null manager selects the default allocator; the encoder is
    // destroyed below and no reference to it outlives that.
    let raw = unsafe { api::jxl_encoder_create(std::ptr::null()) };
    assert!(!raw.is_null());
    // SAFETY: `raw` is live and uniquely owned until destroyed below.
    let enc = unsafe { &mut *raw };
    let mut info = JxlBasicInfo::zeroed();
    api::jxl_encoder_init_basic_info(&mut info);
    info.xsize = xsize as u32;
    info.ysize = ysize as u32;
    info.bits_per_sample = 8;
    info.num_color_channels = 3;
    info.uses_original_profile = 0;
    info.orientation = JxlOrientation::IDENTITY;
    if alpha {
        info.num_extra_channels = 1;
        info.alpha_bits = 8;
    }
    assert_eq!(api::jxl_encoder_set_basic_info(enc, &info), Status::SUCCESS);
    let mut color = JxlColorEncoding::default();
    api::jxl_color_encoding_set_to_srgb(&mut color, 0);
    assert_eq!(
        api::jxl_encoder_set_color_encoding(enc, &color),
        Status::SUCCESS
    );
    // SAFETY: The settings belong to the live encoder and are released with
    // it; no reference is held across these calls.
    let settings = unsafe { api::jxl_encoder_frame_settings_create(raw, std::ptr::null()) };
    assert!(!settings.is_null());
    // SAFETY: As above.
    unsafe {
        assert_eq!(
            api::jxl_encoder_frame_settings_set_option(settings, Id::EFFORT, 7),
            Status::SUCCESS
        );
        assert_eq!(
            api::jxl_encoder_frame_settings_set_option(settings, Id::PATCHES, 0),
            Status::SUCCESS
        );
        assert_eq!(
            api::jxl_encoder_set_frame_distance(settings, distance),
            Status::SUCCESS
        );
    }
    let format = JxlPixelFormat {
        num_channels: if alpha { 4 } else { 3 },
        data_type: JxlDataType::UINT8,
        endianness: JxlEndianness::NATIVE,
        align: 0,
    };
    // SAFETY: As above; the buffer is copied before the call returns.
    let status = unsafe { api::jxl_encoder_add_image_frame(settings, &format, Some(pixels)) };
    assert_eq!(status, Status::SUCCESS);
    // SAFETY: `raw` is live.
    api::jxl_encoder_close_input(unsafe { &mut *raw });
    let mut out = vec![0u8; pixels.len() + 65536];
    let mut next_out = out.as_mut_ptr();
    let mut avail_out = out.len();
    // SAFETY: `next_out` points to `avail_out` writable bytes of `out`, which
    // is not otherwise referenced during the call.
    let status = unsafe {
        api::jxl_encoder_process_output(&mut *raw, &raw mut next_out, &raw mut avail_out)
    };
    assert_eq!(status, Status::SUCCESS);
    out.truncate(out.len() - avail_out);
    // SAFETY: `raw` came from jxl_encoder_create and is not used again.
    unsafe { api::jxl_encoder_destroy(raw) };
    let trace = hwy::encoder_trace_stop();
    hwy::set_encoder_simd_for_test(None);
    (out, trace)
}

#[test]
fn enc_public_photographs_match_the_original_target() {
    let Ok(paths) = std::env::var("JXL_ENCODER_GATE_PHOTOS") else {
        println!("JXL_ENCODER_GATE_PHOTOS is not set: no photograph is compared");
        return;
    };
    let _guard = lock();
    let mut lossy = Vec::new();
    let mut lossless = Vec::new();
    let paths: Vec<&str> = paths.split(':').filter(|p| !p.is_empty()).collect();
    assert!(
        !paths.is_empty(),
        "JXL_ENCODER_GATE_PHOTOS is set but names no photograph"
    );
    for path in paths {
        let image = read_ppm(path);
        let (w, h) = (image.0, image.1);
        let mut rects = vec![(0, 0, w, h)];
        for (cw, ch) in [(1024, 768), (1031, 517), (257, 255)] {
            if cw <= w && ch <= h {
                rects.push(((w - cw) / 2, (h - ch) / 3, cw, ch));
            }
        }
        for (k, &rect) in rects.iter().enumerate() {
            for distance in [1.0f32, 2.0] {
                // Alpha on the crops (the whole image keeps the engine's RGB).
                for alpha in [false, k > 0] {
                    lossy.push((path.to_string(), rect, alpha, distance));
                }
            }
            if k > 0 || w * h <= 4_000_000 {
                lossless.push((path.to_string(), rect, false));
                lossless.push((path.to_string(), rect, true));
            }
        }
        lossy.dedup();
        let mut requests = Vec::new();
        let mut port = Vec::new();
        let mut scalar_differs = 0;
        let mut sites = BTreeMap::new();
        for (p, rect, alpha, distance) in lossy.drain(..) {
            requests.push(format!(
                "esel-ppm {p} {} {} {} {} {} {}",
                rect.0,
                rect.1,
                rect.2,
                rect.3,
                bits(distance),
                u8::from(alpha)
            ));
            let pixels = crop(&image, rect, alpha);
            let (simd, trace) = port_photo(&pixels, rect.2, rect.3, alpha, distance, true);
            let (scalar, _) = port_photo(&pixels, rect.2, rect.3, alpha, distance, false);
            scalar_differs += usize::from(scalar != simd);
            for (site, count) in trace {
                *sites.entry(site).or_default() += count;
            }
            port.push(((rect, alpha, distance), simd));
        }
        let originals = simd_common::oracle(&requests);
        let mut differing = Vec::new();
        for ((case, simd), original) in port.iter().zip(&originals) {
            let (status, hex) = original.split_once(' ').unwrap();
            assert_eq!(status, "0", "the original encodes {path} {case:?}");
            let original = driver::unhex(hex);
            if original != *simd {
                let byte = simd.iter().zip(&original).position(|(a, b)| a != b);
                differing.push(format!(
                    "{path} {case:?}: first differing byte {byte:?}, sizes {}/{}",
                    simd.len(),
                    original.len()
                ));
            }
        }
        let result = FamilyResult {
            histories: port.len(),
            exact: port.len() - differing.len(),
            scalar_differs,
            differing,
            sites,
            ..FamilyResult::default()
        };
        println!(
            "photograph {path} ({w}x{h}) lossy on {}: {} encodes, {} byte-identical with the \
             original's {} build; the scalar encoder path differs in {} of {}",
            target().name(),
            result.histories,
            result.exact,
            target().name(),
            result.scalar_differs,
            result.histories
        );
        for line in &result.differing {
            println!("  DIFFERS {line}");
        }
        let expected: Vec<&str> = LOSSY_SITES.iter().chain(ALPHA_SITES).copied().collect();
        assert_reached("photographs", &result, &expected);
        assert_family("photographs", &result);
        // Lossless effort 2 on the same pixels.
        let mut requests = Vec::new();
        let mut port = Vec::new();
        let mut scalar_differs = 0;
        for (_, rect, alpha) in lossless.drain(..) {
            let input = crop(&image, rect, alpha);
            let shape = (rect.2, rect.3, false, 8, alpha);
            let (simd, _) = port_lossless(shape, &input, true);
            let (scalar, _) = port_lossless(shape, &input, false);
            scalar_differs += usize::from(scalar != simd);
            requests.push(format!(
                "ss-image{} {} {} 0 8 0 {} {}",
                if alpha { "-alpha" } else { "" },
                rect.2,
                rect.3,
                driver::hex(&input),
                driver::hex(&simd)
            ));
            port.push(((rect, alpha), simd));
        }
        let originals = simd_common::oracle(&requests);
        let mut differing = 0;
        for ((case, simd), original) in port.iter().zip(&originals) {
            let fields: Vec<&str> = original.split_whitespace().collect();
            assert_eq!(
                fields[0], "0",
                "the original encodes {path} {case:?} losslessly"
            );
            if driver::unhex(fields[1]) != *simd {
                differing += 1;
                println!("  DIFFERS lossless {path} {case:?}");
            }
        }
        println!(
            "photograph {path} lossless e2 on {}: {} encodes, {} byte-identical; the scalar \
             encoder path differs in {scalar_differs} of {}",
            target().name(),
            port.len(),
            port.len() - differing,
            port.len()
        );
        assert_eq!(
            differing, 0,
            "lossless photograph encodes differ from the original"
        );
    }
}

// ---------------------------------------------------------------------------
// Encoder step 1 checkpoints: the state after LossyFrameHeuristics,
// InitializePassesEncoder and ComputeARHeuristics (`es1-ckpt`, through the
// read-only observer `jxl::jxl::enc_checkpoints`), word for word against the
// original's SIMD build. The rendering and the cases are copied from
// tests/parity/encoder_step1_checkpoints.rs (keep them identical in meaning).
mod checkpoints {
    use super::{driver, hwy, simd_common, target};
    use jxl::jxl::ac_context::BlockCtxMap;
    use jxl::jxl::ac_strategy::AcStrategyImage;
    use jxl::jxl::dct_util::AcImage;
    use jxl::jxl::enc_cache::PassesEncoderState;
    use jxl::jxl::enc_checkpoints::{Checkpoint, set_checkpoint_observer};
    use jxl::jxl::frame_header::FrameHeader;
    use jxl::jxl::image::{Image3F, ImageF, Plane};
    use jxl::jxl::quantizer::Quantizer;
    use std::cell::RefCell;
    use std::fmt::Write as _;
    use std::rc::Rc;

    fn plane(out: &mut String, plane: &ImageF) {
        write!(out, " P {} {}", plane.xsize(), plane.ysize()).unwrap();
        for y in 0..plane.ysize() {
            for v in &plane.row(y)[..plane.xsize()] {
                write!(out, " {}", v.to_bits()).unwrap();
            }
        }
    }

    fn ints<T: jxl::jxl::image::Sample + Into<i64>>(out: &mut String, plane: &Plane<T>) {
        write!(out, " I {} {}", plane.xsize(), plane.ysize()).unwrap();
        for y in 0..plane.ysize() {
            for &v in &plane.row(y)[..plane.xsize()] {
                write!(out, " {}", v.into()).unwrap();
            }
        }
    }

    fn strategy(out: &mut String, acs: &AcStrategyImage) {
        out.push_str(" S");
        for y in 0..acs.ysize() {
            let row = acs.const_row(y, 0);
            for x in 0..acs.xsize() {
                let a = row.get(x);
                write!(
                    out,
                    " {}:{}",
                    a.raw_strategy(),
                    u8::from(a.is_first_block())
                )
                .unwrap();
            }
        }
    }

    fn quantizer(out: &mut String, q: &Quantizer) {
        let params = q.get_params();
        write!(
            out,
            " Q {} {} {} {} {}",
            params.global_scale,
            params.quant_dc,
            q.scale().to_bits(),
            q.inv_global_scale().to_bits(),
            q.inv_quant_dc().to_bits()
        )
        .unwrap();
        for c in 0..3 {
            write!(out, " {}", q.mul_dc()[c].to_bits()).unwrap();
        }
        for c in 0..3 {
            write!(out, " {}", q.inv_mul_dc()[c].to_bits()).unwrap();
        }
    }

    fn block_ctx_map(out: &mut String, map: &BlockCtxMap) {
        write!(out, " K {} {}", map.num_ctxs, map.num_dc_ctxs).unwrap();
        for t in &map.dc_thresholds {
            write!(out, " {}", t.len()).unwrap();
            for v in t {
                write!(out, " {v}").unwrap();
            }
        }
        write!(out, " {}", map.qf_thresholds.len()).unwrap();
        for v in &map.qf_thresholds {
            write!(out, " {v}").unwrap();
        }
        write!(out, " {}", map.ctx_map.len()).unwrap();
        for v in &map.ctx_map {
            write!(out, " {v}").unwrap();
        }
    }

    /// The oracle's rendering of one checkpoint.
    fn checkpoint(
        out: &mut String,
        checkpoint: Checkpoint,
        header: &FrameHeader<'_>,
        state: &PassesEncoderState<'_>,
        image: &Image3F,
    ) {
        let shared = &state.shared;
        match checkpoint {
            Checkpoint::LossyFrameHeuristics => {
                write!(
                    out,
                    " H 0 F {} {} {} {}",
                    u8::from(header.loop_filter.gab),
                    header.loop_filter.epf_iters,
                    header.x_qm_scale,
                    header.b_qm_scale
                )
                .unwrap();
                for c in 0..3 {
                    plane(out, image.plane(c));
                }
                plane(out, &state.initial_quant_masking1x1);
                strategy(out, &shared.ac_strategy);
                ints(out, &shared.raw_quant_field);
                quantizer(out, &shared.quantizer);
                {
                    let base = shared.cmap.base();
                    write!(
                        out,
                        " B {} {} {} {} {} {}",
                        base.y_to_x_dc(),
                        base.y_to_b_dc(),
                        base.raw_color_factor(),
                        base.color_scale().to_bits(),
                        base.base_correlation_x().to_bits(),
                        base.base_correlation_b().to_bits()
                    )
                    .unwrap();
                    for v in base.dc_factors() {
                        write!(out, " {}", v.to_bits()).unwrap();
                    }
                }
                ints(out, &shared.cmap.ytox_map);
                ints(out, &shared.cmap.ytob_map);
                ints(out, &shared.epf_sharpness);
                block_ctx_map(out, &shared.block_ctx_map);
                out.push_str(" M");
                for e in shared.matrices.encodings() {
                    write!(out, " {},{}", e.mode() as i32, e.predefined).unwrap();
                }
                for c in 0..3 {
                    write!(out, " {}", shared.matrices.dc_quant(c).to_bits()).unwrap();
                }
                write!(
                    out,
                    " X {} {}",
                    u8::from(shared.image_features.splines.borrow().has_any()),
                    u8::from(shared.image_features.patches.borrow().has_any())
                )
                .unwrap();
            }
            Checkpoint::InitializePassesEncoder => {
                out.push_str(" I 0");
                for c in 0..3 {
                    plane(out, shared.dc_storage.plane(c));
                }
                ints(out, &shared.quant_dc);
                // One row per group; the first 64 words per block are written.
                let frame_dim = &shared.frame_dim;
                write!(out, " C {}", state.coeffs.len()).unwrap();
                for coeffs in &state.coeffs {
                    let Some(AcImage::I32(image)) = coeffs.as_deref() else {
                        panic!("the encoder's coefficients are 32-bit");
                    };
                    for g in 0..frame_dim.num_groups {
                        let r = frame_dim.block_group_rect(g);
                        let n = r.xsize() * r.ysize() * 64;
                        write!(out, " G {g} {n}").unwrap();
                        for c in 0..3 {
                            for v in &image.plane(c).row(g)[..n] {
                                write!(out, " {v}").unwrap();
                            }
                        }
                    }
                }
            }
            Checkpoint::ArHeuristics => {
                out.push_str(" A 0");
                ints(out, &shared.epf_sharpness);
            }
        }
    }

    /// One checkpoint history: float32 samples of `content`, enum sRGB or linear
    /// sRGB, one frame, CloseInput and enough output.
    struct Case {
        xsize: usize,
        ysize: usize,
        gray: bool,
        linear: bool,
        content: u32,
        distance: f32,
        intensity: f32,
    }

    impl Case {
        fn request(&self) -> String {
            format!(
                "es1-ckpt {} {} {} {} {} {} {}",
                self.xsize,
                self.ysize,
                u8::from(self.gray),
                u8::from(self.linear),
                self.content,
                self.distance.to_bits(),
                self.intensity.to_bits()
            )
        }

        /// The same frame as a public encoder history (tests/parity/encoder_public.rs
        /// protocol): bits 32, exponent 8, the color encoding, the distance, an
        /// interleaved native float32 frame with the generated content.
        fn history(&self) -> String {
            let channels = if self.gray { 1 } else { 3 };
            let mut info = format!("Bw:{},h:{},bits:32,exp:8", self.xsize, self.ysize);
            if self.gray {
                info.push_str(",c:1");
            }
            if self.intensity != 0.0 {
                write!(info, ",it:{}", self.intensity.to_bits()).unwrap();
            }
            let color = if self.linear { 'g' } else { 'G' };
            let size = self.xsize * self.ysize * channels * 4;
            // ProcessOutput with 0, 1, 7 and 64 bytes, then doubling.
            let mut schedule = String::from("p0 p1 p7");
            let (mut sum, mut avail) = (8usize, 64usize);
            while sum <= size + 2048 {
                write!(schedule, " p{avail}").unwrap();
                sum += avail;
                avail *= 2;
            }
            format!(
                "epub-run 0 0 {info} {color}{} s- d0,{} a0,{channels},0,0,0,{size},{},{},{} Z {schedule}",
                u8::from(self.gray),
                self.distance.to_bits(),
                self.content,
                self.xsize,
                self.ysize
            )
        }
    }

    /// The codestream that one epub-run observation's ProcessOutput calls wrote.
    fn public_bytes(observation: &str) -> String {
        let mut bytes = String::new();
        let mut last = "";
        for field in observation.split(' ') {
            let Some(result) = field.strip_prefix("p:") else {
                continue;
            };
            let parts: Vec<&str> = result.split(',').collect();
            let written: usize = parts[1].parse().unwrap();
            let hex = parts[3].split('/').next().unwrap();
            bytes.push_str(&hex[..2 * written]);
            last = parts[0];
        }
        assert_eq!(last, "0", "the encoder finishes");
        bytes
    }

    /// The port's checkpoints of one history with the encoder's selection
    /// forced, and its public observation.
    fn port(history: &str, simd: bool) -> (String, String) {
        hwy::set_encoder_simd_for_test(Some(simd));
        let text = Rc::new(RefCell::new(String::from("E 0")));
        let sink = Rc::clone(&text);
        let previous = set_checkpoint_observer(Some(Box::new(move |c, h, s, i| {
            checkpoint(&mut sink.borrow_mut(), c, h, s, i);
        })));
        assert!(previous.is_none());
        let mut args = history.split_whitespace();
        assert_eq!(args.next(), Some("epub-run"));
        let rust = driver::observe(&mut args);
        set_checkpoint_observer(None);
        hwy::set_encoder_simd_for_test(None);
        assert!(rust.admission.is_none(), "admitted history: {history}");
        let checkpoints = text.borrow().clone();
        (checkpoints, rust.text)
    }

    #[test]
    fn enc_public_step1_checkpoints_match_the_original_target() {
        let _guard = super::lock();
        let mut sizes = vec![(1, 1), (7, 7), (8, 8), (9, 17)];
        sizes.extend((41..=48).map(|x| (x, 15)));
        sizes.extend([(63, 129), (256, 256), (257, 255)]);
        let distances = [1.0f32, 0.5, 1.5, 2.9];
        let mut cases = Vec::new();
        let mut variant = 0usize;
        for &(xsize, ysize) in &sizes {
            for gray in [false, true] {
                cases.push(Case {
                    xsize,
                    ysize,
                    gray,
                    linear: variant % 3 == 1,
                    content: 1 + (variant % 4) as u32,
                    distance: distances[variant % 4],
                    intensity: if variant % 5 == 2 { 100.0 } else { 0.0 },
                });
                variant += 1;
            }
        }
        // Eight groups at d1.0 and d2.9.
        for (gray, distance) in [(false, 1.0f32), (true, 2.9)] {
            cases.push(Case {
                xsize: 512,
                ysize: 1024,
                gray,
                linear: false,
                content: 4,
                distance,
                intensity: 0.0,
            });
        }
        let requests: Vec<String> = cases.iter().map(Case::request).collect();
        let histories: Vec<String> = cases.iter().map(Case::history).collect();
        let originals = simd_common::oracle(&requests);
        let public = simd_common::oracle(&histories);
        let (mut words, mut scalar_differs, mut differing) = (0usize, 0usize, Vec::new());
        for ((request, history), (cpp, public)) in requests
            .iter()
            .zip(&histories)
            .zip(originals.iter().zip(&public))
        {
            let (expected, bytes) = cpp.rsplit_once(" W ").expect("checkpoint bytes");
            assert_eq!(
                bytes,
                public_bytes(public),
                "the oracle run equals the public encode: {request}"
            );
            let (simd, simd_public) = port(history, true);
            let (scalar, _) = port(history, false);
            scalar_differs += usize::from(scalar != simd);
            if simd != expected || simd_public != *public {
                let r: Vec<&str> = simd.split(' ').collect();
                let c: Vec<&str> = expected.split(' ').collect();
                let at = r.iter().zip(&c).position(|(a, b)| a != b);
                differing.push(format!(
                    "{request}: first differing checkpoint word {at:?}, public observation equal: {}",
                    simd_public == *public
                ));
            }
            words += expected.split(' ').count();
        }
        println!(
            "step1-checkpoints on {}: {} histories ({words} words), {} match the original's {} \
             build; the scalar encoder path differs in {scalar_differs} of {}",
            target().name(),
            cases.len(),
            cases.len() - differing.len(),
            target().name(),
            cases.len()
        );
        for line in &differing {
            println!("  DIFFERS {line}");
        }
        assert!(
            differing.is_empty(),
            "checkpoint histories differ from the original's {} build",
            target().name()
        );
    }
}

mod step7_vardct_all {
    use super::driver;
    use super::simd_common;
    use super::target;
    use jxl::jxl::base::rect::Rect;
    use jxl::jxl::base::status::status_code;
    use jxl::jxl::butteraugli::{ButteraugliParams, butteraugli_interface};
    use jxl::jxl::convolve::WeightsSeparable5;
    use jxl::jxl::enc_convolve_separable5::separable5;
    use jxl::jxl::hwy;
    use jxl::jxl::image::{Image3F, ImageF};
    use std::fmt::Write as _;

    fn next_u32(state: &mut u64) -> u32 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*state >> 32) as u32
    }

    fn fill_linear_image(img: &mut Image3F, seed: u64) {
        let mut s = seed;
        let xs = img.xsize();
        let ys = img.ysize();
        for c in 0..3 {
            for y in 0..ys {
                let row = img.plane_row_mut(c, y);
                for (x, slot) in row.iter_mut().enumerate().take(xs) {
                    let r = next_u32(&mut s);
                    let mut base = (r & 0xFFFF) as f32 * (1.0f32 / 65535.0f32);
                    if (((x >> 2) + (y >> 2)) & 1) != 0 {
                        base = base * 0.5f32 + 0.25f32 * (c as f32);
                    }
                    *slot = base;
                }
            }
        }
    }

    fn hex_f32(f: f32) -> String {
        format!("{:08x}", f.to_bits())
    }

    fn hex_f64(d: f64) -> String {
        format!("{:016x}", d.to_bits())
    }

    #[expect(clippy::too_many_arguments, reason = "test script builder")]
    fn make_epub_script(
        xsize: usize,
        ysize: usize,
        gray: bool,
        alpha: bool,
        content: usize,
        distance: f32,
        extra_encoder_ops: &str,
        extra_settings: &str,
        already_downsampled_factor: Option<usize>,
    ) -> String {
        let channels = (if gray { 1usize } else { 3usize }) + usize::from(alpha);
        let (in_x, in_y) = match already_downsampled_factor {
            Some(f) => (xsize.div_ceil(f), ysize.div_ceil(f)),
            None => (xsize, ysize),
        };
        let size = in_x * in_y * channels;
        let mut info = format!("Bw:{xsize},h:{ysize}");
        if gray {
            info.push_str(",c:1");
        }
        if alpha {
            info.push_str(",ec:1,ab:8");
        }
        let color = if gray { "G1" } else { "G0" };
        let dist_op = if distance == 0.0 {
            "y0,1".to_string()
        } else {
            format!("d0,{}", distance.to_bits())
        };
        let out_cap = (size * 4).max(65536);
        format!(
            "epub-run 0 0 A {extra_encoder_ops} {info} {color} s- {dist_op} {extra_settings} a0,{channels},2,0,0,{size},{content},{in_x},{in_y} Z p{out_cap}"
        )
    }

    #[test]
    fn enc_public_vardct_all_efforts_and_butteraugli_match_the_original_target() {
        let _guard = super::lock();
        hwy::set_encoder_simd_for_test(Some(true));

        // 1. Bit-exact Butteraugli diffmap words under SIMD target.
        let b_cases: &[(usize, usize, f32, f32, f32, u64, u64)] = &[
            (8, 8, 80.0, 1.0, 1.0, 1, 2),
            (17, 13, 80.0, 0.8, 1.0, 21, 22),
            (33, 29, 80.0, 1.5, 1.25, 31, 32),
            (24, 24, 1000.0, 1.0, 1.0, 41, 42),
            (48, 32, 80.0, 1.0, 1.0, 51, 52),
        ];
        let b_reqs: Vec<String> = b_cases
            .iter()
            .map(|&(xs, ys, it, hf, xm, s0, s1)| {
                format!(
                    "butteraugli-diffmap {xs} {ys} {} {} {} {s0} {s1}",
                    hex_f32(it),
                    hex_f32(hf),
                    hex_f32(xm)
                )
            })
            .collect();
        let b_cpp = simd_common::oracle(&b_reqs);
        for ((&(xs, ys, it, hf, xm, s0, s1), cpp), req) in b_cases.iter().zip(&b_cpp).zip(&b_reqs) {
            let mut rgb0 = Image3F::create(xs, ys).unwrap();
            let mut rgb1 = Image3F::create(xs, ys).unwrap();
            fill_linear_image(&mut rgb0, s0);
            fill_linear_image(&mut rgb1, s1);
            let params = ButteraugliParams {
                hf_asymmetry: hf,
                xmul: xm,
                intensity_target: it,
            };
            let mut diffmap = ImageF::default();
            let mut diffvalue = 0.0f64;
            let st = butteraugli_interface(&rgb0, &rgb1, &params, &mut diffmap, &mut diffvalue);
            let mut out = format!("{} {}", status_code(&st), hex_f64(diffvalue));
            if st.is_ok() {
                for y in 0..diffmap.ysize() {
                    let row = diffmap.row(y);
                    for &v in row.iter().take(diffmap.xsize()) {
                        write!(out, " {}", hex_f32(v)).unwrap();
                    }
                }
            }
            assert_eq!(
                out,
                *cpp,
                "SIMD ({}) butteraugli mismatch: {req}",
                target().name()
            );
        }

        // 2. Bit-exact Separable5 words under SIMD target.
        let s_cases: &[(usize, usize, u64, f32, f32, f32)] = &[
            (5, 7, 3, 0.36, 0.24, 0.08),
            (15, 13, 6, 0.5, 0.18, 0.07),
            (17, 17, 8, 0.38, 0.23, 0.08),
            (33, 19, 9, 0.4, 0.22, 0.08),
        ];
        let s_reqs: Vec<String> = s_cases
            .iter()
            .map(|&(xs, ys, seed, w0, w1, w2)| {
                format!(
                    "enc-separable5 {xs} {ys} {seed} {} {} {}",
                    hex_f32(w0),
                    hex_f32(w1),
                    hex_f32(w2)
                )
            })
            .collect();
        let s_cpp = simd_common::oracle(&s_reqs);
        for ((&(xs, ys, seed, w0, w1, w2), cpp), req) in s_cases.iter().zip(&s_cpp).zip(&s_reqs) {
            let mut img = ImageF::create(xs, ys).unwrap();
            let mut out_img = ImageF::create(xs, ys).unwrap();
            let mut s = seed;
            for y in 0..ys {
                let row = img.row_mut(y);
                for slot in row.iter_mut().take(xs) {
                    *slot =
                        ((next_u32(&mut s) & 0xFFFF) as i32 - 32768) as f32 * (1.0f32 / 4096.0f32);
                }
            }
            let w = [w0, w0, w0, w0, w1, w1, w1, w1, w2, w2, w2, w2];
            let weights = WeightsSeparable5 { horz: w, vert: w };
            let st = separable5(&img, Rect::new(0, 0, xs, ys), &weights, None, &mut out_img);
            let mut out = format!("{}", status_code(&st));
            if st.is_ok() {
                for y in 0..ys {
                    let row = out_img.row(y);
                    for &v in row.iter().take(xs) {
                        write!(out, " {}", hex_f32(v)).unwrap();
                    }
                }
            }
            assert_eq!(
                out,
                *cpp,
                "SIMD ({}) separable5 mismatch: {req}",
                target().name()
            );
        }

        // 3. Byte-exact VarDCT encodes across efforts e1-e11, distances, dots,
        // resampling, noise, photon noise, Gaborish/EPF, disable_perceptual,
        // decoding_speed_tier, alpha resampling, and grayscale d8.
        let mut reqs = Vec::new();
        for effort in 1..=11 {
            let (xs, ys) = if effort >= 10 {
                (16, 16)
            } else if effort >= 8 {
                (24, 17)
            } else {
                (48, 33)
            };
            for d in [0.1f32, 1.0, 3.5, 12.0] {
                reqs.push(make_epub_script(
                    xs,
                    ys,
                    false,
                    false,
                    4,
                    d,
                    "",
                    &format!("o0,0,{effort}"),
                    None,
                ));
            }
        }
        reqs.push(make_epub_script(
            64, 64, false, false, 3, 3.5, "", "o0,7,1", None,
        ));
        reqs.push(make_epub_script(
            64, 64, false, false, 4, 1.5, "", "o0,6,1", None,
        ));
        reqs.push(make_epub_script(
            48,
            48,
            false,
            false,
            4,
            1.0,
            "",
            &format!("f0,5,{}", 800.0f32.to_bits()),
            None,
        ));
        reqs.push(make_epub_script(
            32, 32, false, false, 4, 1.0, "", "o0,39,1", None,
        ));
        reqs.push(make_epub_script(
            32,
            32,
            false,
            false,
            4,
            1.0,
            "",
            "o0,10,0 o0,9,0",
            None,
        ));
        reqs.push(make_epub_script(
            32, 32, false, false, 4, 1.0, "", "o0,1,3", None,
        ));
        reqs.push(make_epub_script(
            64,
            64,
            false,
            true,
            4,
            1.0,
            "",
            "o0,2,2 o0,3,2",
            None,
        ));
        reqs.push(make_epub_script(64, 64, true, false, 4, 8.0, "", "", None));
        reqs.push(make_epub_script(
            32,
            32,
            false,
            false,
            4,
            1.0,
            "",
            "o0,0,9 o0,2,2",
            None,
        ));
        reqs.push(make_epub_script(
            16,
            16,
            false,
            false,
            4,
            1.0,
            "",
            "o0,0,10 o0,2,2",
            None,
        ));

        let originals = simd_common::oracle(&reqs);
        for (req, cpp) in reqs.iter().zip(&originals) {
            let mut args = req.split_whitespace();
            assert_eq!(args.next(), Some("epub-run"));
            let rust = driver::observe(&mut args);
            assert!(rust.admission.is_none(), "admitted history: {req}");
            assert_eq!(
                rust.text,
                *cpp,
                "SIMD ({}) VarDCT byte mismatch: {req}",
                target().name()
            );
        }
        hwy::set_encoder_simd_for_test(None);
    }
}

/// Step 1 (#118) upstream differential cases and GetSomeTestImage gate sizes
/// under the encoder's SIMD target (NEON and Rosetta 2 AVX2), compared
/// byte-for-byte with the SIMD oracle (`es1-ejxl`, `es1-rt`, `es1-gray-ef`,
/// `es1-some`, and `es1-qw-uniform`).
mod step1_upstream {
    use super::encoder_step1_helpers::{
        Encoded, JxlCompressParams, PackedColor, PackedPixelFile, encode_image_jxl,
    };
    use super::{driver, hwy, simd_common, target};
    use jxl::jxl::ac_strategy::{AcStrategyType, NUM_VALID_STRATEGIES};
    use jxl::jxl::base::random::Rng;
    use jxl::jxl::base::status::status_code;
    use jxl::jxl::cms::jxl_cms::get_default_cms;
    use jxl::jxl::codestream_header::{JxlBasicInfo, JxlBlendMode, JxlFrameHeader};
    use jxl::jxl::color_encoding::{
        ColorSpace, JxlColorEncoding, Primaries, RenderingIntent, TransferFunction, WhitePoint,
    };
    use jxl::jxl::color_encoding_internal::ColorEncoding;
    use jxl::jxl::enc_aux_out::LayerType;
    use jxl::jxl::enc_bit_writer::BitWriter;
    use jxl::jxl::enc_fields::write_codestream_headers;
    use jxl::jxl::enc_frame::{FrameInfo, params_post_init};
    use jxl::jxl::enc_frame_vardct::encode_frame_image_bundle;
    use jxl::jxl::enc_icc_codec::write_icc;
    use jxl::jxl::enc_modular::ModularFrameEncoder;
    use jxl::jxl::enc_params::CompressParams;
    use jxl::jxl::enc_quant_weights::{
        dequant_matrices_encode, dequant_matrices_set_custom, dequant_matrices_set_custom_dc,
    };
    use jxl::jxl::encode::{self as api, JxlEncoderStatus};
    use jxl::jxl::frame_header::FrameHeader;
    use jxl::jxl::image::Image3F;
    use jxl::jxl::image_bundle::ImageBundle;
    use jxl::jxl::image_metadata::CodecMetadata;
    use jxl::jxl::quant_weights::{
        DctQuantWeightParams, DequantMatrices, NUM_QUANT_TABLES, QuantEncoding,
    };
    use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
    use std::fmt::Write as _;

    fn fixture(name: &str) -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/encoder-step1")
            .join(name)
    }

    #[derive(Clone, Copy)]
    enum Source {
        Zero,
        Png(&'static str, usize),
    }

    #[derive(Clone)]
    struct EjxlCase {
        source: Source,
        xsize: usize,
        ysize: usize,
        intensity_target: f32,
        distance: f32,
        allow_expert_options: bool,
        options: Vec<(u32, i64)>,
    }

    impl EjxlCase {
        fn new(source: Source, xsize: usize, ysize: usize, distance: f32) -> Self {
            Self {
                source,
                xsize,
                ysize,
                intensity_target: 0.0,
                distance,
                allow_expert_options: false,
                options: Vec::new(),
            }
        }

        fn frame_info(&self) -> JxlFrameHeader {
            let mut h = JxlFrameHeader::default();
            if let Source::Png(..) = self.source {
                h.duration = 100;
                h.is_last = 1;
                h.layer_info.xsize = self.xsize as u32;
                h.layer_info.ysize = self.ysize as u32;
                h.layer_info.blend_info.blendmode = JxlBlendMode(0);
                h.layer_info.blend_info.source = 1;
                h.layer_info.save_as_reference = 1;
            }
            h
        }

        fn request(&self) -> String {
            let mut out = format!(
                "es1-ejxl {} {} {}",
                u8::from(self.allow_expert_options),
                self.distance.to_bits(),
                self.options.len()
            );
            for (id, value) in &self.options {
                write!(out, " {id} {value}").unwrap();
            }
            let endianness = if matches!(self.source, Source::Zero) {
                1
            } else {
                2
            };
            write!(
                out,
                " {} {} 3 8 2 {endianness} {}",
                self.xsize,
                self.ysize,
                self.intensity_target.to_bits()
            )
            .unwrap();
            match self.source {
                Source::Zero => out.push_str(" e 0 1 1 13 1 z"),
                Source::Png(name, source_xsize) => write!(
                    out,
                    " i {} f {} {source_xsize}",
                    fixture(&format!("{name}.icc")).display(),
                    fixture(&format!("{name}.u8")).display()
                )
                .unwrap(),
            }
            let h = self.frame_info();
            let l = &h.layer_info;
            write!(
                out,
                " {} {} {} {} {} {} {} {} {} {} {} {}",
                h.duration,
                h.is_last,
                l.have_crop,
                l.crop_x0,
                l.crop_y0,
                l.xsize,
                l.ysize,
                l.blend_info.blendmode.0,
                l.blend_info.source,
                l.blend_info.alpha,
                l.blend_info.clamp,
                l.save_as_reference
            )
            .unwrap();
            out
        }

        fn ppf(&self) -> PackedPixelFile {
            let channels = 3usize;
            let (color, pixels, endianness) = match self.source {
                Source::Zero => (
                    PackedColor::Encoding(JxlColorEncoding {
                        color_space: ColorSpace(0),
                        white_point: WhitePoint(1),
                        primaries: Primaries(1),
                        transfer_function: TransferFunction(13),
                        rendering_intent: RenderingIntent(1),
                        ..JxlColorEncoding::default()
                    }),
                    vec![0u8; self.xsize * self.ysize * channels],
                    JxlEndianness(1),
                ),
                Source::Png(name, source_xsize) => {
                    let icc = std::fs::read(fixture(&format!("{name}.icc"))).unwrap();
                    let source = std::fs::read(fixture(&format!("{name}.u8"))).unwrap();
                    let row = self.xsize * channels;
                    let mut pixels = Vec::with_capacity(row * self.ysize);
                    for y in 0..self.ysize {
                        let start = y * source_xsize * channels;
                        pixels.extend_from_slice(&source[start..start + row]);
                    }
                    (PackedColor::Icc(icc), pixels, JxlEndianness(2))
                }
            };
            let format = JxlPixelFormat {
                num_channels: channels as u32,
                data_type: JxlDataType::UINT8,
                endianness,
                align: 0,
            };
            let mut ppf = PackedPixelFile::new(format, pixels, color);
            ppf.info.xsize = self.xsize as u32;
            ppf.info.ysize = self.ysize as u32;
            ppf.info.num_color_channels = 3;
            ppf.info.num_extra_channels = 0;
            ppf.info.bits_per_sample = 8;
            ppf.info.exponent_bits_per_sample = 0;
            ppf.info.alpha_bits = 0;
            ppf.info.alpha_exponent_bits = 0;
            ppf.info.intensity_target = self.intensity_target;
            ppf.frame_info = self.frame_info();
            ppf
        }

        fn params(&self) -> JxlCompressParams {
            JxlCompressParams {
                distance: self.distance,
                alpha_distance: 0.0,
                allow_expert_options: self.allow_expert_options,
                options: self.options.clone(),
            }
        }
    }

    fn roundtrip_test_image(
        xsize: usize,
        ysize: usize,
        channels: usize,
        data_type: u32,
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        for y in 0..ysize {
            for x in 0..xsize {
                for chan in 0..channels {
                    let val = match chan % 4 {
                        0 => y as f32 / ysize as f32,
                        1 => x as f32 / xsize as f32,
                        2 => (x + y) as f32 / (xsize + ysize) as f32,
                        _ => (x * y) as f32 / (xsize * ysize) as f32,
                    };
                    match data_type {
                        0 => bytes.extend_from_slice(&val.to_ne_bytes()),
                        3 => bytes
                            .extend_from_slice(&((val * f32::from(u16::MAX)) as u16).to_ne_bytes()),
                        _ => bytes.push((val * f32::from(u8::MAX)) as u8),
                    }
                }
            }
        }
        bytes
    }

    fn roundtrip_encode_half(data_type: u32, channels: u32, container: i32) -> String {
        let (xsize, ysize) = (63usize, 129usize);
        let format = JxlPixelFormat {
            num_channels: channels,
            data_type: JxlDataType(data_type),
            endianness: JxlEndianness::NATIVE,
            align: 0,
        };
        let original_bytes = roundtrip_test_image(xsize, ysize, channels as usize, data_type);
        api::take_admissions();
        // SAFETY: The default manager.
        let enc_ptr = unsafe { api::jxl_encoder_create(std::ptr::null()) };
        let mut out = format!("R {}", u8::from(!enc_ptr.is_null()));
        // SAFETY: The live encoder.
        let enc = unsafe { &mut *enc_ptr };
        write!(out, " {}", api::jxl_encoder_set_codestream_level(enc, 10).0).unwrap();
        write!(out, " {}", api::jxl_encoder_use_container(enc, container).0).unwrap();
        let mut basic_info = JxlBasicInfo::zeroed();
        api::jxl_encoder_init_basic_info(&mut basic_info);
        (
            basic_info.bits_per_sample,
            basic_info.exponent_bits_per_sample,
        ) = match data_type {
            0 => (32, 8),
            2 => (8, 0),
            _ => (16, 0),
        };
        basic_info.num_color_channels = if channels < 3 { 1 } else { 3 };
        basic_info.alpha_exponent_bits = 0;
        basic_info.alpha_bits = 0;
        basic_info.xsize = xsize as u32;
        basic_info.ysize = ysize as u32;
        basic_info.uses_original_profile = 0;
        basic_info.num_extra_channels = 0;
        write!(
            out,
            " {}",
            api::jxl_encoder_set_basic_info(enc, &basic_info).0
        )
        .unwrap();
        write!(out, " {}", enc.metadata().m.num_extra_channels).unwrap();
        let mut color_encoding = JxlColorEncoding::default();
        if data_type == 0 {
            api::jxl_color_encoding_set_to_linear_srgb(
                &mut color_encoding,
                i32::from(channels < 3),
            );
        } else {
            api::jxl_color_encoding_set_to_srgb(&mut color_encoding, i32::from(channels < 3));
        }
        write!(
            out,
            " {}",
            api::jxl_encoder_set_color_encoding(enc, &color_encoding).0
        )
        .unwrap();
        write!(
            out,
            " {}",
            api::jxl_encoder_set_upsampling_mode(enc, 1, -1).0
        )
        .unwrap();
        // SAFETY: The live encoder and null source.
        let settings = unsafe { api::jxl_encoder_frame_settings_create(enc_ptr, std::ptr::null()) };
        write!(out, " {}", u8::from(!settings.is_null())).unwrap();
        // SAFETY: Live settings.
        let status = unsafe { api::jxl_encoder_set_frame_lossless(settings, 0) };
        write!(out, " {}", status.0).unwrap();
        // SAFETY: Live settings and buffer.
        let status =
            unsafe { api::jxl_encoder_add_image_frame(settings, &format, Some(&original_bytes)) };
        write!(out, " {}", status.0).unwrap();
        // SAFETY: Settings calls have returned.
        let enc = unsafe { &mut *enc_ptr };
        write!(out, " {}", u8::from(enc.input_queue().is_empty())).unwrap();
        api::jxl_encoder_close_input(enc);
        let mut compressed = vec![0u8; 64];
        let mut next_out = compressed.as_mut_ptr();
        let mut avail_out = compressed.len();
        let mut process_result = JxlEncoderStatus::NEED_MORE_OUTPUT;
        while process_result == JxlEncoderStatus::NEED_MORE_OUTPUT {
            // SAFETY: next_out points into `compressed`.
            process_result =
                unsafe { api::jxl_encoder_process_output(enc, &mut next_out, &mut avail_out) };
            assert!(api::take_admissions().is_empty());
            if process_result == JxlEncoderStatus::NEED_MORE_OUTPUT {
                // SAFETY: next_out points into `compressed`.
                let offset = unsafe { next_out.offset_from(compressed.as_ptr()) } as usize;
                compressed.resize(compressed.len() * 2, 0);
                // SAFETY: Within resized buffer.
                next_out = unsafe { compressed.as_mut_ptr().add(offset) };
                avail_out = compressed.len() - offset;
            }
        }
        // SAFETY: next_out points into `compressed`.
        let written = unsafe { next_out.offset_from(compressed.as_ptr()) } as usize;
        compressed.truncate(written);
        write!(
            out,
            " {} {}",
            u8::from(process_result == JxlEncoderStatus::SUCCESS),
            driver::hex(&compressed)
        )
        .unwrap();
        // SAFETY: Not used again.
        unsafe { api::jxl_encoder_destroy(enc_ptr) };
        out
    }

    fn encode_file_grayscale(
        path: &std::path::Path,
        xsize: usize,
        ysize: usize,
        distance: f32,
    ) -> String {
        let raw = std::fs::read(path).unwrap();
        let mut metadata = CodecMetadata::default();
        metadata.size.set(xsize, ysize).unwrap();
        metadata.m.set_uint_samples(8);
        metadata.m.color_encoding = ColorEncoding::srgb(true).clone();
        metadata.m.xyb_encoded = true;

        let mut color = Image3F::create(xsize, ysize).unwrap();
        let scale = 1.0f32 / 255.0f32;
        for y in 0..ysize {
            let r0 = color.plane_row_mut(0, y);
            for (x, slot) in r0.iter_mut().enumerate().take(xsize) {
                *slot = f32::from(raw[y * xsize + x]) * scale;
            }
            let src: Vec<f32> = color.plane_row(0, y)[..xsize].to_vec();
            color.plane_row_mut(1, y)[..xsize].copy_from_slice(&src);
            color.plane_row_mut(2, y)[..xsize].copy_from_slice(&src);
        }

        let mut cparams = CompressParams {
            butteraugli_distance: distance,
            ..CompressParams::default()
        };
        params_post_init(&mut cparams).unwrap();
        let cms = get_default_cms();
        let mut writer = BitWriter::new();
        let st = (|| -> jxl::jxl::base::status::Status {
            write_codestream_headers(&mut metadata, &mut writer, None)?;
            if metadata.m.color_encoding.want_icc() {
                write_icc(
                    metadata.m.color_encoding.icc(),
                    &mut writer,
                    LayerType::Header,
                    None,
                )?;
            }
            writer.with_max_bits(
                8,
                LayerType::Header,
                None,
                |writer, _| {
                    writer.zero_pad_to_byte();
                    Ok(())
                },
                false,
            )?;
            let mut ib = ImageBundle::new(Some(&metadata.m));
            let mut color_opt = Some(color);
            ib.set_from_image(&mut color_opt, ColorEncoding::srgb(true))?;
            let frame_info = FrameInfo {
                is_last: true,
                ..FrameInfo::default()
            };
            // SAFETY: `cms` is the default CMS.
            unsafe {
                encode_frame_image_bundle(
                    &cparams,
                    &frame_info,
                    &metadata,
                    &mut ib,
                    cms,
                    None,
                    &mut writer,
                    None,
                )
            }
            .map_err(|e| match e {
                jxl::jxl::enc_frame_vardct::EncodeFrameError::Status(s) => s,
                jxl::jxl::enc_frame_vardct::EncodeFrameError::Admission(a) => {
                    panic!("unexpected admission in RoundtripGrayscale SIMD: {a:?}")
                }
            })?;
            Ok(())
        })();
        format!("G {} {}", status_code(&st), driver::hex(writer.get_span()))
    }

    fn get_some_test_image(xsize: usize, ysize: usize, num_channels: usize, seed: u16) -> Vec<u8> {
        let mut generator = Rng::new(u64::from(seed));
        let mut rng =
            |max_value: usize| -> usize { generator.uniform_u(0, max_value as u64) as usize };
        let r0 = rng(32768);
        let g0 = rng(32768);
        let b0 = rng(32768);
        let a0 = rng(32768);
        let r1 = rng(32768);
        let g1 = rng(32768);
        let b1 = rng(32768);
        let a1 = rng(32768);
        let circle_x = rng(xsize);
        let circle_y = rng(ysize);
        let circle_r = rng(xsize.min(ysize));
        let mut rect_x0 = rng(xsize);
        let mut rect_y0 = rng(ysize);
        let mut rect_x1 = rng(xsize);
        let mut rect_y1 = rng(ysize);
        if rect_x1 < rect_x0 {
            std::mem::swap(&mut rect_x0, &mut rect_x1);
        }
        if rect_y1 < rect_y0 {
            std::mem::swap(&mut rect_y0, &mut rect_y1);
        }
        let mut pixels = vec![0u8; xsize * ysize * num_channels * 2];
        let seed_usize = usize::from(seed);
        for y in 0..ysize {
            for x in 0..xsize {
                let mut r = (r0 * (ysize - y - 1) / ysize + r1 * y / ysize) as u16;
                let mut g = (g0 * (ysize - y - 1) / ysize + g1 * y / ysize) as u16;
                let mut b = (b0 * (ysize - y - 1) / ysize + b1 * y / ysize) as u16;
                let mut a = (a0 * (ysize - y - 1) / ysize + a1 * y / ysize) as u16;
                let dx = x.wrapping_sub(circle_x);
                let dy = y.wrapping_sub(circle_y);
                if dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) < circle_r * circle_r {
                    r = (65535usize.wrapping_sub(x.wrapping_mul(y)) ^ seed_usize) as u16;
                    g = ((x << 8).wrapping_add(y).wrapping_add(seed_usize)) as u16;
                    b = ((y << 8).wrapping_add(x.wrapping_mul(seed_usize))) as u16;
                    a = (32768usize.wrapping_add(x.wrapping_mul(256)).wrapping_sub(y)) as u16;
                } else if x > rect_x0 && x < rect_x1 && y > rect_y0 && y < rect_y1 {
                    r = rng(65536) as u16;
                    g = rng(65536) as u16;
                    b = rng(65536) as u16;
                    a = rng(65536) as u16;
                }
                let i = (y * xsize + x) * 2 * num_channels;
                pixels[i] = (r >> 8) as u8;
                pixels[i + 1] = (r & 255) as u8;
                if num_channels >= 2 {
                    pixels[i + 2] = (g >> 8) as u8;
                    pixels[i + 3] = (g & 255) as u8;
                }
                if num_channels >= 3 {
                    pixels[i + 4] = (b >> 8) as u8;
                    pixels[i + 5] = (b & 255) as u8;
                }
                if num_channels >= 4 {
                    pixels[i + 6] = (a >> 8) as u8;
                    pixels[i + 7] = (a & 255) as u8;
                }
            }
        }
        pixels
    }

    fn encode_some_test_image(
        xsize: usize,
        ysize: usize,
        channels: u32,
        seed: u16,
        distance: f32,
        intensity: f32,
    ) -> String {
        let pixels = get_some_test_image(xsize, ysize, channels as usize, seed);
        api::take_admissions();
        // SAFETY: The default manager.
        let enc_ptr = unsafe { api::jxl_encoder_create(std::ptr::null()) };
        let mut ok = !enc_ptr.is_null();
        // SAFETY: The live encoder.
        let enc = unsafe { &mut *enc_ptr };
        let mut info = JxlBasicInfo::zeroed();
        api::jxl_encoder_init_basic_info(&mut info);
        info.xsize = xsize as u32;
        info.ysize = ysize as u32;
        info.bits_per_sample = 16;
        info.exponent_bits_per_sample = 0;
        info.num_color_channels = channels;
        info.num_extra_channels = 0;
        info.alpha_bits = 0;
        info.alpha_exponent_bits = 0;
        info.intensity_target = intensity;
        let mut color = JxlColorEncoding::default();
        api::jxl_color_encoding_set_to_srgb(&mut color, i32::from(channels == 1));
        ok &= api::jxl_encoder_set_basic_info(enc, &info) == JxlEncoderStatus::SUCCESS;
        ok &= api::jxl_encoder_set_color_encoding(enc, &color) == JxlEncoderStatus::SUCCESS;
        // SAFETY: Live encoder and null source.
        let settings = unsafe { api::jxl_encoder_frame_settings_create(enc_ptr, std::ptr::null()) };
        ok &= !settings.is_null();
        // SAFETY: Live settings.
        ok &= unsafe { api::jxl_encoder_set_frame_distance(settings, distance) }
            == JxlEncoderStatus::SUCCESS;
        let format = JxlPixelFormat {
            num_channels: channels,
            data_type: JxlDataType::UINT16,
            endianness: JxlEndianness::BIG,
            align: 0,
        };
        // SAFETY: Live settings and buffer.
        ok &= unsafe { api::jxl_encoder_add_image_frame(settings, &format, Some(&pixels)) }
            == JxlEncoderStatus::SUCCESS;
        // SAFETY: Settings calls have returned.
        let enc = unsafe { &mut *enc_ptr };
        api::jxl_encoder_close_input(enc);
        let mut compressed = vec![0u8; 64];
        let mut next_out = compressed.as_mut_ptr();
        let mut avail_out = compressed.len();
        let mut process_result = JxlEncoderStatus::NEED_MORE_OUTPUT;
        while process_result == JxlEncoderStatus::NEED_MORE_OUTPUT {
            // SAFETY: next_out points into `compressed`.
            process_result =
                unsafe { api::jxl_encoder_process_output(enc, &mut next_out, &mut avail_out) };
            assert!(api::take_admissions().is_empty());
            if process_result == JxlEncoderStatus::NEED_MORE_OUTPUT {
                // SAFETY: next_out points into `compressed`.
                let offset = unsafe { next_out.offset_from(compressed.as_ptr()) } as usize;
                compressed.resize(compressed.len() * 2, 0);
                // SAFETY: Within resized buffer.
                next_out = unsafe { compressed.as_mut_ptr().add(offset) };
                avail_out = compressed.len() - offset;
            }
        }
        // SAFETY: next_out points into `compressed`.
        let written = unsafe { next_out.offset_from(compressed.as_ptr()) } as usize;
        compressed.truncate(written);
        ok &= process_result == JxlEncoderStatus::SUCCESS;
        // SAFETY: Not used again.
        unsafe { api::jxl_encoder_destroy(enc_ptr) };
        format!("T {} {}", u8::from(ok), driver::hex(&compressed))
    }

    fn quant_weights_uniform() -> String {
        const UNIFORM_QUANT: f32 = 4.0;
        let weights = [
            [1.0f32 / UNIFORM_QUANT, 0.0],
            [1.0f32 / UNIFORM_QUANT, 0.0],
            [1.0f32 / UNIFORM_QUANT, 0.0],
        ];
        let dct_params = DctQuantWeightParams::from_bands(&weights);
        let encodings = vec![QuantEncoding::dct(&dct_params); NUM_QUANT_TABLES as usize];
        let mut mat = DequantMatrices::default();
        let metadata = CodecMetadata::default();
        let frame_header = FrameHeader::new(Some(&metadata));
        let mut encoder =
            ModularFrameEncoder::create(&frame_header, &CompressParams::default(), false).unwrap();
        let st_custom = dequant_matrices_set_custom(&mut mat, &encodings, &mut encoder);
        let st_comp = mat.ensure_computed_for_target(
            jxl::jxl::memory_manager_internal::MemoryManagerPtr::NATIVE,
            !0u32,
            Some(target()),
        );
        let dc_quant = [1.0f32 / UNIFORM_QUANT; 3];
        let st_dc = dequant_matrices_set_custom_dc(&mut mat, &dc_quant);
        let mut writer = BitWriter::new();
        let st_enc = dequant_matrices_encode(&mat, &mut writer, LayerType::Header, None, None);
        writer
            .with_max_bits(
                8,
                LayerType::Header,
                None,
                |writer, _| {
                    writer.zero_pad_to_byte();
                    Ok(())
                },
                false,
            )
            .unwrap();
        let mut out = format!(
            "U {} {} {} {}",
            status_code(&st_custom),
            status_code(&st_comp),
            status_code(&st_dc),
            status_code(&st_enc),
        );
        for c in 0..3 {
            write!(
                out,
                " {} {}",
                mat.inv_dc_quant(c).to_bits(),
                mat.dc_quant(c).to_bits()
            )
            .unwrap();
        }
        for i in 0..NUM_VALID_STRATEGIES {
            let kind = AcStrategyType(u32::from(i));
            write!(out, " {}", mat.matrix(kind, 0)[0].to_bits()).unwrap();
        }
        for &v in &mat.matrix(AcStrategyType::DCT, 0)[..64] {
            write!(out, " {}", v.to_bits()).unwrap();
        }
        for &v in &mat.matrix(AcStrategyType::DCT16X16, 0)[..256] {
            write!(out, " {}", v.to_bits()).unwrap();
        }
        write!(out, " {}", driver::hex(writer.get_span())).unwrap();
        out
    }

    #[test]
    fn enc_public_step1_upstream_and_some_test_image_match_the_original_target() {
        let _guard = super::lock();
        hwy::set_encoder_simd_for_test(Some(true));

        // 1. jxl_test (SinglePixel, SmallD1 255 & 100, UnalignedD2, D2Consistent)
        //    and speed_tier_test (kSquirrel shrink8 & full, plus shrink8 lossless).
        let bliznaca = Source::Png("bliznaca", 500);
        let flower = Source::Png("flower", 48);
        let mut small_d1_100 = EjxlCase::new(bliznaca, 500 / 8, 500 / 8, 1.0);
        small_d1_100.intensity_target = 100.0;
        let mut ejxl_cases = vec![
            EjxlCase::new(Source::Zero, 1, 1, 1.0),
            EjxlCase::new(bliznaca, 500 / 8, 500 / 8, 1.0),
            small_d1_100,
            EjxlCase::new(bliznaca, 500 / 12, 500 / 7, 2.0),
        ];
        for xsize in (41..=48).rev() {
            let mut case = EjxlCase::new(flower, xsize, 15, 2.0);
            case.options = vec![(0, 7)];
            ejxl_cases.push(case);
        }
        for (w, h, d) in [
            (500 / 8, 500 / 8, 1.0),
            (500, 500, 1.0),
            (500 / 8, 500 / 8, 0.0),
        ] {
            let mut case = EjxlCase::new(bliznaca, w, h, d);
            case.allow_expert_options = true;
            case.options = vec![(0, 7)];
            ejxl_cases.push(case);
        }
        let ejxl_reqs: Vec<String> = ejxl_cases.iter().map(EjxlCase::request).collect();
        let ejxl_cpp = simd_common::oracle(&ejxl_reqs);
        for ((case, req), cpp) in ejxl_cases.iter().zip(&ejxl_reqs).zip(&ejxl_cpp) {
            let Encoded::Bytes(bytes) = encode_image_jxl(&case.params(), &case.ppf()) else {
                panic!("SIMD ({}) step1 ejxl failed: {req}", target().name());
            };
            assert_eq!(
                format!("J 1 {}", driver::hex(&bytes)),
                *cpp,
                "SIMD ({}) step1 ejxl mismatch: {req}",
                target().name()
            );
        }

        // 2. roundtrip_test (lossy Float/Uint16/Uint8, 1 & 3 channels, with/without container).
        let mut rt_specs = Vec::new();
        let mut rt_reqs = Vec::new();
        for data_type in [0u32, 3, 2] {
            for channels in [1u32, 3] {
                for container in 0..2 {
                    rt_specs.push((data_type, channels, container));
                    rt_reqs.push(format!("es1-rt {data_type} {channels} 0 {container}"));
                }
            }
        }
        let rt_cpp = simd_common::oracle(&rt_reqs);
        for ((&(dt, ch, cont), req), cpp) in rt_specs.iter().zip(&rt_reqs).zip(&rt_cpp) {
            assert_eq!(
                roundtrip_encode_half(dt, ch, cont),
                *cpp,
                "SIMD ({}) step1 roundtrip mismatch: {req}",
                target().name()
            );
        }

        // 3. jxl_test::RoundtripGrayscale (test::EncodeFile / ImageBundle at d1.0 and d8.0).
        let gray_path = fixture("keong_macan_gray.u8");
        let gray_dists = [1.0f32, 8.0];
        let gray_reqs: Vec<String> = gray_dists
            .iter()
            .map(|d| {
                format!(
                    "es1-gray-ef {} 128 128 {}",
                    gray_path.display(),
                    d.to_bits()
                )
            })
            .collect();
        let gray_cpp = simd_common::oracle(&gray_reqs);
        for ((&dist, req), cpp) in gray_dists.iter().zip(&gray_reqs).zip(&gray_cpp) {
            assert_eq!(
                encode_file_grayscale(&gray_path, 128, 128, dist),
                *cpp,
                "SIMD ({}) RoundtripGrayscale mismatch: {req}",
                target().name()
            );
        }

        // 4. quant_weights_test::DCTUniform under Highway target.
        let qw_cpp = simd_common::oracle(&["es1-qw-uniform".into()]);
        assert_eq!(
            quant_weights_uniform(),
            qw_cpp[0],
            "SIMD ({}) quant_weights DCTUniform mismatch",
            target().name()
        );

        // 5. GetSomeTestImage across all Step 1 gate sizes in gray and RGB.
        let mut sizes = vec![(1, 1), (7, 7), (8, 8), (9, 17)];
        sizes.extend((41..=48).map(|x| (x, 15)));
        sizes.extend([(63, 129), (256, 256), (257, 255), (512, 1024)]);
        let distances = [1.0f32, 0.5, 1.5, 2.9];
        let intensities = [255.0f32, 100.0];
        let mut some_specs = Vec::new();
        let mut some_reqs = Vec::new();
        let mut variant = 0usize;
        for &(xsize, ysize) in &sizes {
            for channels in [1u32, 3] {
                let distance = distances[variant % distances.len()];
                let intensity = intensities[variant % intensities.len()];
                let seed = (variant % 7) as u16;
                some_specs.push((xsize, ysize, channels, seed, distance, intensity));
                some_reqs.push(format!(
                    "es1-some {xsize} {ysize} {channels} {seed} {} {}",
                    distance.to_bits(),
                    intensity.to_bits()
                ));
                variant += 1;
            }
        }
        let some_cpp = simd_common::oracle(&some_reqs);
        for ((&(xs, ys, ch, seed, dist, it), req), cpp) in
            some_specs.iter().zip(&some_reqs).zip(&some_cpp)
        {
            assert_eq!(
                encode_some_test_image(xs, ys, ch, seed, dist, it),
                *cpp,
                "SIMD ({}) GetSomeTestImage mismatch: {req}",
                target().name()
            );
        }

        hwy::set_encoder_simd_for_test(None);
        println!(
            "step1-upstream on {}: {} ejxl + {} roundtrip + {} grayscale + 1 quant_weights + {} GetSomeTestImage matched byte-for-byte",
            target().name(),
            ejxl_cases.len(),
            rt_specs.len(),
            gray_dists.len(),
            some_specs.len()
        );
    }
}

/// Encoder step 4 (issue #115): alpha and extra channels with VarDCT on the
/// SIMD targets (NEON and AVX2): subsampled extra channels (`dim_shift` 0..=3,
/// `ec_resampling`), VarDCT + alpha across efforts 1..=10, black / CMYK +
/// alpha + extra channels (XYB, original-profile, streaming), upstream
/// `encode_test` step-4 histories, `jxl_test` alpha cases, and `roundtrip_test`
/// extra-channel cases.
mod step4 {
    use super::driver;
    use super::encoder_step1_helpers::{
        Encoded, JxlCompressParams, PackedColor, PackedPixelFile, encode_image_jxl,
    };
    use super::simd_common::{self, target};
    use super::{ALPHA_SITES, LOSSY_SITES, alpha_history, bits, lossy_gate, output_schedule, run};
    use jxl::jxl::alpha::premultiply_alpha;
    use jxl::jxl::base::status::{Status, status_code};
    use jxl::jxl::cms::jxl_cms::get_default_cms;
    use jxl::jxl::codestream_header::{
        JxlBasicInfo, JxlBlendMode, JxlExtraChannelInfo, JxlExtraChannelType, JxlFrameHeader,
    };
    use jxl::jxl::color_encoding::{
        ColorSpace, JxlColorEncoding, Primaries, RenderingIntent, TransferFunction, WhitePoint,
    };
    use jxl::jxl::color_encoding_internal::ColorEncoding;
    use jxl::jxl::enc_aux_out::LayerType;
    use jxl::jxl::enc_bit_writer::BitWriter;
    use jxl::jxl::enc_fields::write_codestream_headers;
    use jxl::jxl::enc_frame::{FrameInfo, params_post_init};
    use jxl::jxl::enc_frame_vardct::encode_frame_image_bundle;
    use jxl::jxl::enc_icc_codec::write_icc;
    use jxl::jxl::enc_params::CompressParams;
    use jxl::jxl::encode::{self as api, JxlEncoderStatus};
    use jxl::jxl::hwy;
    use jxl::jxl::image::{Image3F, ImageF};
    use jxl::jxl::image_bundle::ImageBundle;
    use jxl::jxl::image_metadata::CodecMetadata;
    use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
    use std::fmt::Write as _;
    use std::path::{Path, PathBuf};

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/encoder-step1")
            .join(name)
    }

    fn read_data_hex(rel: &str) -> String {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data")
            .join(rel);
        driver::hex(&std::fs::read(&path).unwrap())
    }

    fn str_hex(s: &str) -> String {
        driver::hex(s.as_bytes())
    }

    #[test]
    fn enc_public_step4_dim_shift_efforts_black_and_encode_test_match_the_original_target() {
        let mut requests = Vec::new();
        let spot = [bits(0.75), bits(0.25), bits(0.5), bits(1.0)];

        // 1. Subsampled extra channels (dim_shift 1..=3) & ec_resampling (2, 4, 8, -1,
        //    already_downsampled), mixed dim_shift, and multi-group 257x255.
        for (idx, &(w, h, gray, dim_shift, res, ec_res, ec_type, extra_s)) in [
            (32usize, 32usize, false, 1u32, 1i32, 2i32, 0u32, ""),
            (32, 32, false, 2, 1, 4, 0, ""),
            (32, 32, false, 3, 1, 8, 0, ""),
            (33, 29, false, 1, 2, -1, 0, ""),
            (33, 29, true, 1, 1, 2, 0, ""),
            (33, 29, false, 1, 1, 4, 1, ""),
            (33, 29, false, 2, 1, 4, 6, ""),
            (33, 29, false, 1, 1, 2, 2, ""),
            (33, 29, false, 1, 1, 2, 0, " D0,0,1065353216"),
            (257, 255, false, 1, 1, 2, 0, ""),
        ]
        .iter()
        .enumerate()
        {
            let ch = if gray { 1 } else { 3 };
            let premul = u32::from(idx == 8);
            let mut script = format!("Bw:{w},h:{h},ec:1");
            if ec_type == 0 {
                script.push_str(",ab:8");
            }
            if gray {
                script.push_str(",c:1");
            }
            script.push_str(&format!(
                " G{} K0,{ec_type},8,0,{dim_shift},{premul},0,{},{},{},{} s- d0,{}",
                u8::from(gray),
                spot[0],
                spot[1],
                spot[2],
                spot[3],
                bits(1.0),
            ));
            if res != 1 {
                script.push_str(&format!(" o0,2,{res}"));
            }
            if ec_res != -1 {
                script.push_str(&format!(" o0,3,{ec_res}"));
            }
            script.push_str(extra_s);
            let ec_w = w.div_ceil(1usize << dim_shift);
            let ec_h = h.div_ceil(1usize << dim_shift);
            script.push_str(&format!(
                " a0,{ch},2,0,0,{},{},{w},{h} E0,1,2,0,0,{},0,{},{ec_w},{ec_h} Z {}",
                w * h * ch,
                1 + idx % 4,
                ec_w * ec_h,
                33 + (idx % 4),
                output_schedule(w * h * (ch + 1) * 8 + 4096)
            ));
            requests.push(run(0, 0, &script));
        }

        // Mixed dim_shift (ec0=0 alpha, ec1=1 depth, ec2=1 thermal) + already_downsampled.
        {
            let (w, h) = (35usize, 27usize);
            let (ew, eh) = (w.div_ceil(2), h.div_ceil(2));
            requests.push(run(
                0,
                0,
                &format!(
                    "Bw:{w},h:{h},ec:3,ab:8 G0 \
                     K0,0,8,0,0,0,0,0,0,0,0 K1,1,8,0,1,0,0,0,0,0,0 K2,6,8,0,1,0,0,0,0,0,0 \
                     s- d0,{} o0,3,2 \
                     a0,4,2,0,0,{},36,{w},{h} \
                     E0,1,2,0,0,{},1,35,{ew},{eh} \
                     E0,1,2,0,0,{},2,34,{ew},{eh} Z {}",
                    bits(1.0),
                    w * h * 4,
                    ew * eh,
                    ew * eh,
                    output_schedule(w * h * 24 + 4096)
                ),
            ));
            let (dw, dh) = (32usize, 24usize);
            requests.push(run(
                0,
                0,
                &format!(
                    "Bw:{dw},h:{dh},ec:1,ab:8 G0 K0,0,8,0,1,0,0,0,0,0,0 \
                     s- d0,{} o0,2,2 o0,3,2 o0,4,1 \
                     a0,3,2,0,0,{},4,{},{} E0,1,2,0,0,{},0,36,{},{} Z {}",
                    bits(1.0),
                    (dw / 2) * (dh / 2) * 3,
                    dw / 2,
                    dh / 2,
                    (dw / 2) * (dh / 2),
                    dw / 2,
                    dh / 2,
                    output_schedule(dw * dh * 8 + 4096)
                ),
            ));
        }

        // 2. VarDCT + alpha across efforts 1..=10 (straight/premul, lossless/lossy/inherited,
        //    responsive=1, lossy_palette=1, disable_perceptual_optimizations=1 on 37x32).
        for effort in 1..=10 {
            let prefix = if effort == 10 { "X " } else { "" };
            let ec_dist = if effort % 2 == 0 { -1.0f32 } else { 0.0f32 };
            requests.push(run(
                0,
                0,
                &format!(
                    "{prefix}{}",
                    alpha_history(
                        37,
                        29,
                        effort % 3 == 0,
                        effort % 2,
                        4,
                        2,
                        1.0,
                        effort,
                        false,
                        "",
                        &format!(" o0,0,{effort} D0,0,{}", bits(ec_dist)),
                    )
                ),
            ));
        }
        for &(w, h, extra_info, extra_settings) in &[
            (37, 29, "", " o0,16,1"),
            (37, 29, "", " o0,23,1 o0,22,1024"),
            (37, 32, ",orig:1", " o0,39,1"),
            (37, 29, "", " o0,27,6 o0,29,2 f0,28,1112014848"),
            (37, 29, "", " o0,12,1 D0,0,3212836864"),
        ] {
            requests.push(run(
                0,
                0,
                &alpha_history(
                    w,
                    h,
                    false,
                    0,
                    4,
                    2,
                    1.0,
                    1,
                    false,
                    extra_info,
                    extra_settings,
                ),
            ));
        }

        // 3. Black / CMYK + alpha + depth extra channels (XYB & original-profile, one-shot &
        //    streaming 768x768).
        let cmyk_icc = read_data_hex("encoder-color/CGATS001Compat-v2-micro.icc");
        for orig in [0u8, 1] {
            let (w, h) = (33usize, 29usize);
            requests.push(run(
                0,
                0,
                &format!(
                    "Bw:{w},h:{h},ec:3,ab:8,apre:{orig},orig:{orig} \
                     K0,0,8,0,0,{orig},0,0,0,0,0 n0,{} \
                     K1,4,8,0,0,0,0,0,0,0,0 n1,{} \
                     K2,1,8,0,0,0,0,0,0,0,0 n2,{} \
                     M Q{cmyk_icc} s- d0,{} D0,1,{} \
                     a0,4,2,0,0,{},36,{w},{h} \
                     E0,1,2,0,0,{},1,35,{w},{h} \
                     E0,1,2,0,0,{},2,34,{w},{h} Z {}",
                    str_hex("alpha"),
                    str_hex("black"),
                    str_hex("depth"),
                    bits(1.0),
                    bits(0.5),
                    w * h * 4,
                    w * h,
                    w * h,
                    output_schedule(w * h * 24 + cmyk_icc.len() + 8192)
                ),
            ));
        }
        {
            let (w, h) = (768usize, 768usize);
            requests.push(run(
                0,
                0,
                &format!(
                    "Bw:{w},h:{h},ec:2,ab:8,orig:0 K1,4,8,0,0,0,0,0,0,0,0 n1,{} \
                     M Q{cmyk_icc} s- d0,{} \
                     a0,4,2,0,0,{},36,{w},{h} \
                     E0,1,2,0,0,{},1,35,{w},{h} Z {}",
                    str_hex("k_channel"),
                    bits(1.5),
                    w * h * 4,
                    w * h,
                    output_schedule(w * h * 20 + cmyk_icc.len() + 16384)
                ),
            ));
        }

        // 4. Upstream encode_test StripAlphaSetting (opaque vs transparent, float32 exactness,
        //    container box, animation flag) & BasicInfoTest (have_animation + intrinsic + orientation).
        let mut opaque_rgba = vec![0u8; 16 * 16 * 4];
        for px in opaque_rgba.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[120, 130, 140, 255]);
        }
        let mut trans_rgba = opaque_rgba.clone();
        trans_rgba[3] = 128;
        let opaque_hex = driver::hex(&opaque_rgba);
        let trans_hex = driver::hex(&trans_rgba);
        for &(opaque, strip_alpha, with_box, anim) in &[
            (true, -1, false, false),
            (true, 2, false, false),
            (true, 1, true, false),
            (true, 2, false, true),
            (false, 2, false, false),
        ] {
            let px = if opaque { &opaque_hex } else { &trans_hex };
            let strip_op = if strip_alpha == -1 {
                String::new()
            } else {
                format!(" o0,41,{strip_alpha}")
            };
            let box_op = if with_box {
                " X O45786966,4,0,01020304 Y"
            } else {
                ""
            };
            let anim_f = if anim { ",anim:1" } else { "" };
            requests.push(run(
                0,
                0,
                &format!(
                    "s- d0,{} Bw:16,h:16,bits:8,ec:1,ab:8,orig:0{anim_f} G0 \
                     K0,0,8,0,0,0,0,0,0,0,0{strip_op}{box_op} \
                     a0,4,2,0,0,1024,x{px} F P64",
                    bits(1.0)
                ),
            ));
        }
        for alpha_val in [1.0f32, 0.999_995f32] {
            let mut bytes = Vec::with_capacity(16 * 16 * 16);
            for _ in 0..(16 * 16) {
                for v in [0.5f32, 0.5, 0.5, alpha_val] {
                    bytes.extend_from_slice(&v.to_ne_bytes());
                }
            }
            requests.push(run(
                0,
                0,
                &format!(
                    "s- d0,{} Bw:16,h:16,bits:32,exp:8,ec:1,ab:32,aexp:8 G0 \
                     K0,0,32,8,0,0,0,0,0,0,0 o0,41,2 a0,4,0,0,0,4096,x{} F P64",
                    bits(1.0),
                    driver::hex(&bytes)
                ),
            ));
        }

        let expected: Vec<&str> = LOSSY_SITES.iter().chain(ALPHA_SITES).copied().collect();
        lossy_gate("step4-alpha-extra", requests, &expected);
    }

    fn encode_file_rgba(
        path: &Path,
        source_xsize: usize,
        xsize: usize,
        ysize: usize,
        premul: bool,
        distance: f32,
    ) -> String {
        let source = std::fs::read(path).unwrap();
        let mut cropped = Vec::with_capacity(xsize * ysize * 4);
        for y in 0..ysize {
            let start = y * source_xsize * 4;
            cropped.extend_from_slice(&source[start..start + xsize * 4]);
        }
        let mut metadata = CodecMetadata::default();
        metadata.size.set(xsize, ysize).unwrap();
        metadata.m.set_uint_samples(8);
        metadata.m.set_alpha_bits(8, false);
        metadata.m.color_encoding = ColorEncoding::srgb(false).clone();
        metadata.m.xyb_encoded = true;

        let mut color = Image3F::create(xsize, ysize).unwrap();
        let mut alpha = ImageF::create(xsize, ysize).unwrap();
        let scale = 1.0f32 / 255.0f32;
        for y in 0..ysize {
            for x in 0..xsize {
                let p = (y * xsize + x) * 4;
                color.plane_row_mut(0, y)[x] = f32::from(cropped[p]) * scale;
                color.plane_row_mut(1, y)[x] = f32::from(cropped[p + 1]) * scale;
                color.plane_row_mut(2, y)[x] = f32::from(cropped[p + 2]) * scale;
                alpha.row_mut(y)[x] = f32::from(cropped[p + 3]) * scale;
            }
        }
        if premul {
            metadata.m.set_alpha_bits(8, true);
            for y in 0..ysize {
                let mut r = color.plane_row(0, y)[..xsize].to_vec();
                let mut g = color.plane_row(1, y)[..xsize].to_vec();
                let mut b = color.plane_row(2, y)[..xsize].to_vec();
                let mut rgb = [r.as_mut_slice(), g.as_mut_slice(), b.as_mut_slice()];
                premultiply_alpha(&mut rgb, &alpha.row(y)[..xsize], xsize);
                color.plane_row_mut(0, y)[..xsize].copy_from_slice(&r);
                color.plane_row_mut(1, y)[..xsize].copy_from_slice(&g);
                color.plane_row_mut(2, y)[..xsize].copy_from_slice(&b);
            }
        }
        let mut cparams = CompressParams {
            butteraugli_distance: distance,
            ..CompressParams::default()
        };
        params_post_init(&mut cparams).unwrap();
        let cms = get_default_cms();
        let mut writer = BitWriter::new();
        let st = (|| -> Status {
            write_codestream_headers(&mut metadata, &mut writer, None)?;
            if metadata.m.color_encoding.want_icc() {
                write_icc(
                    metadata.m.color_encoding.icc(),
                    &mut writer,
                    LayerType::Header,
                    None,
                )?;
            }
            writer.with_max_bits(
                8,
                LayerType::Header,
                None,
                |writer, _| {
                    writer.zero_pad_to_byte();
                    Ok(())
                },
                false,
            )?;
            let mut ib = ImageBundle::new(Some(&metadata.m));
            let mut color_opt = Some(color);
            ib.set_from_image(&mut color_opt, ColorEncoding::srgb(false))?;
            ib.set_extra_channels(vec![alpha])?;
            let frame_info = FrameInfo {
                is_last: true,
                ..FrameInfo::default()
            };
            // SAFETY: `cms` is the default CMS.
            unsafe {
                encode_frame_image_bundle(
                    &cparams,
                    &frame_info,
                    &metadata,
                    &mut ib,
                    cms,
                    None,
                    &mut writer,
                    None,
                )
            }
            .map_err(|e| match e {
                jxl::jxl::enc_frame_vardct::EncodeFrameError::Status(s) => s,
                jxl::jxl::enc_frame_vardct::EncodeFrameError::Admission(a) => {
                    panic!("unexpected admission in RoundtripAlpha SIMD: {a:?}")
                }
            })?;
            Ok(())
        })();
        format!("A {} {}", status_code(&st), driver::hex(writer.get_span()))
    }

    fn roundtrip_extra_encode(
        data_type: u32,
        channels: u32,
        lossless: bool,
        container: bool,
        extra_channels: &[(u32, &str)],
    ) -> String {
        let (xsize, ysize) = (63usize, 129usize);
        let format = JxlPixelFormat {
            num_channels: channels,
            data_type: JxlDataType(data_type),
            endianness: JxlEndianness::NATIVE,
            align: 0,
        };
        let mut ec_format = format;
        ec_format.num_channels = 1;
        let make_buf = |num_ch: usize| -> Vec<u8> {
            let mut bytes = Vec::new();
            for y in 0..ysize {
                for x in 0..xsize {
                    for chan in 0..num_ch {
                        let val = match chan % 4 {
                            0 => y as f32 / ysize as f32,
                            1 => x as f32 / xsize as f32,
                            2 => (x + y) as f32 / (xsize + ysize) as f32,
                            _ => (x * y) as f32 / (xsize * ysize) as f32,
                        };
                        match data_type {
                            0 => bytes.extend_from_slice(&val.to_ne_bytes()),
                            3 => bytes.extend_from_slice(
                                &((val * f32::from(u16::MAX)) as u16).to_ne_bytes(),
                            ),
                            _ => bytes.push((val * f32::from(u8::MAX)) as u8),
                        }
                    }
                }
            }
            bytes
        };
        let original_bytes = make_buf(channels as usize);
        let ec_bytes = make_buf(1);
        let has_alpha = usize::from(channels == 2 || channels == 4);
        api::take_admissions();
        // SAFETY: Default memory manager.
        let enc_ptr = unsafe { api::jxl_encoder_create(std::ptr::null()) };
        let mut ok = !enc_ptr.is_null();
        // SAFETY: Live encoder.
        let enc = unsafe { &mut *enc_ptr };
        ok &= api::jxl_encoder_set_codestream_level(enc, 10) == JxlEncoderStatus::SUCCESS;
        ok &=
            api::jxl_encoder_use_container(enc, i32::from(container)) == JxlEncoderStatus::SUCCESS;
        let mut basic_info = JxlBasicInfo::zeroed();
        api::jxl_encoder_init_basic_info(&mut basic_info);
        (
            basic_info.bits_per_sample,
            basic_info.exponent_bits_per_sample,
        ) = match data_type {
            0 => (32, 8),
            2 => (8, 0),
            _ => (16, 0),
        };
        basic_info.num_color_channels = if channels < 3 { 1 } else { 3 };
        if has_alpha != 0 {
            basic_info.alpha_exponent_bits = basic_info.exponent_bits_per_sample;
            basic_info.alpha_bits = basic_info.bits_per_sample;
        } else {
            basic_info.alpha_exponent_bits = 0;
            basic_info.alpha_bits = 0;
        }
        basic_info.xsize = xsize as u32;
        basic_info.ysize = ysize as u32;
        basic_info.uses_original_profile = i32::from(lossless);
        basic_info.num_extra_channels = (extra_channels.len() + has_alpha) as u32;
        ok &= api::jxl_encoder_set_basic_info(enc, &basic_info) == JxlEncoderStatus::SUCCESS;
        let actual_num_ec = enc.metadata().m.num_extra_channels;
        for (idx, &(ec_type, name)) in extra_channels.iter().enumerate() {
            let mut info = JxlExtraChannelInfo::default();
            api::jxl_encoder_init_extra_channel_info(JxlExtraChannelType(ec_type), &mut info);
            info.bits_per_sample = if lossless {
                basic_info.bits_per_sample
            } else {
                8
            };
            info.exponent_bits_per_sample = if lossless {
                basic_info.exponent_bits_per_sample
            } else {
                0
            };
            ok &= api::jxl_encoder_set_extra_channel_info(enc, idx + has_alpha, &info)
                == JxlEncoderStatus::SUCCESS;
            ok &= api::jxl_encoder_set_extra_channel_name(enc, idx + has_alpha, name.as_bytes())
                == JxlEncoderStatus::SUCCESS;
        }
        let mut color_encoding = JxlColorEncoding::default();
        if data_type == 0 {
            api::jxl_color_encoding_set_to_linear_srgb(
                &mut color_encoding,
                i32::from(channels < 3),
            );
        } else {
            api::jxl_color_encoding_set_to_srgb(&mut color_encoding, i32::from(channels < 3));
        }
        ok &=
            api::jxl_encoder_set_color_encoding(enc, &color_encoding) == JxlEncoderStatus::SUCCESS;
        ok &= api::jxl_encoder_set_upsampling_mode(enc, 1, -1) == JxlEncoderStatus::SUCCESS;
        // SAFETY: Live encoder.
        let settings = unsafe { api::jxl_encoder_frame_settings_create(enc_ptr, std::ptr::null()) };
        ok &= !settings.is_null();
        // SAFETY: Live settings.
        ok &= unsafe { api::jxl_encoder_set_frame_lossless(settings, i32::from(lossless)) }
            == JxlEncoderStatus::SUCCESS;
        // SAFETY: Live settings and buffer.
        ok &= unsafe { api::jxl_encoder_add_image_frame(settings, &format, Some(&original_bytes)) }
            == JxlEncoderStatus::SUCCESS;
        // SAFETY: Settings calls have returned.
        let enc_ref = unsafe { &*enc_ptr };
        ok &= !enc_ref.input_queue().is_empty();
        for idx in 0..extra_channels.len() {
            // SAFETY: Live settings and buffer.
            ok &= unsafe {
                api::jxl_encoder_set_extra_channel_buffer(
                    settings,
                    &ec_format,
                    Some(&ec_bytes),
                    (idx + has_alpha) as u32,
                )
            } == JxlEncoderStatus::SUCCESS;
        }
        // SAFETY: Settings calls have returned.
        let enc = unsafe { &mut *enc_ptr };
        api::jxl_encoder_close_input(enc);
        let mut compressed = vec![0u8; 64];
        let mut next_out = compressed.as_mut_ptr();
        let mut avail_out = compressed.len();
        let mut process_result = JxlEncoderStatus::NEED_MORE_OUTPUT;
        while process_result == JxlEncoderStatus::NEED_MORE_OUTPUT {
            // SAFETY: next_out points into `compressed`.
            process_result =
                unsafe { api::jxl_encoder_process_output(enc, &mut next_out, &mut avail_out) };
            assert!(api::take_admissions().is_empty());
            if process_result == JxlEncoderStatus::NEED_MORE_OUTPUT {
                // SAFETY: next_out points into `compressed`.
                let offset = unsafe { next_out.offset_from(compressed.as_ptr()) } as usize;
                compressed.resize(compressed.len() * 2, 0);
                // SAFETY: Within resized buffer.
                next_out = unsafe { compressed.as_mut_ptr().add(offset) };
                avail_out = compressed.len() - offset;
            }
        }
        // SAFETY: next_out points into `compressed`.
        let written = unsafe { next_out.offset_from(compressed.as_ptr()) } as usize;
        compressed.truncate(written);
        ok &= process_result == JxlEncoderStatus::SUCCESS;
        // SAFETY: Not used again.
        unsafe { api::jxl_encoder_destroy(enc_ptr) };
        format!(
            "RE {} {} {}",
            u8::from(ok),
            actual_num_ec,
            driver::hex(&compressed)
        )
    }

    #[test]
    fn enc_public_step4_upstream_alpha_and_roundtrip_extra_channels_match_the_original_target() {
        let _guard = super::lock();
        hwy::set_encoder_simd_for_test(Some(true));

        let ria_path = fixture("riaphotographs_alpha.u8");
        let ria_icc = std::fs::read(fixture("riaphotographs_alpha.icc")).unwrap();
        let ria_raw = std::fs::read(&ria_path).unwrap();

        // 1. jxl_test: RoundtripAlpha & RoundtripAlphaPremultiplied (500x500).
        let ef_cases = [(500usize, 500usize, false, 1.0f32), (500, 500, true, 1.0)];
        let ef_reqs: Vec<String> = ef_cases
            .iter()
            .map(|&(w, h, premul, dist)| {
                format!(
                    "es1-alpha-ef {} 500 {w} {h} {} {}",
                    ria_path.display(),
                    u8::from(premul),
                    dist.to_bits()
                )
            })
            .collect();
        let ef_cpp = simd_common::oracle(&ef_reqs);
        for ((&(w, h, premul, dist), req), cpp) in ef_cases.iter().zip(&ef_reqs).zip(&ef_cpp) {
            assert_eq!(
                encode_file_rgba(&ria_path, 500, w, h, premul, dist),
                *cpp,
                "SIMD ({}) jxl_test alpha-ef mismatch: {req}",
                target().name()
            );
        }

        // 2. jxl_test: RoundtripSinglePixelWithAlpha, RoundtripAlphaNonMultipleOf8,
        //    RoundtripAlpha16 (1200x160), RoundtripAlphaResampling, RoundtripAlphaResamplingOnlyAlpha.
        let srgb_encoding = JxlColorEncoding {
            color_space: ColorSpace(0),
            white_point: WhitePoint(1),
            primaries: Primaries(1),
            transfer_function: TransferFunction(13),
            rendering_intent: RenderingIntent(1),
            ..JxlColorEncoding::default()
        };
        let png_frame_header = |xsize: usize, ysize: usize| -> JxlFrameHeader {
            let mut h = JxlFrameHeader {
                duration: 100,
                is_last: 1,
                ..JxlFrameHeader::default()
            };
            h.layer_info.xsize = xsize as u32;
            h.layer_info.ysize = ysize as u32;
            h.layer_info.blend_info.blendmode = JxlBlendMode(0);
            h.layer_info.blend_info.source = 1;
            h.layer_info.save_as_reference = 1;
            h
        };
        let header_tokens = |h: &JxlFrameHeader| -> String {
            let l = &h.layer_info;
            format!(
                "{} {} {} {} {} {} {} {} {} {} {} {}",
                h.duration,
                h.is_last,
                l.have_crop,
                l.crop_x0,
                l.crop_y0,
                l.xsize,
                l.ysize,
                l.blend_info.blendmode.0,
                l.blend_info.source,
                l.blend_info.alpha,
                l.blend_info.clamp,
                l.save_as_reference
            )
        };
        let mut ejxl_reqs = Vec::new();
        let mut ejxl_cases: Vec<(JxlCompressParams, PackedPixelFile)> = Vec::new();
        // 2a. RoundtripSinglePixelWithAlpha (1x1 RGBA8).
        {
            let h = JxlFrameHeader::default();
            ejxl_reqs.push(format!(
                "es1-ejxl-alpha 0 {} {} 0 1 1 4 8 2 1 {} e 0 1 1 13 1 z {}",
                bits(1.0),
                bits(0.0),
                bits(0.0),
                header_tokens(&h)
            ));
            let mut ppf = PackedPixelFile::new(
                JxlPixelFormat {
                    num_channels: 4,
                    data_type: JxlDataType::UINT8,
                    endianness: JxlEndianness(1),
                    align: 0,
                },
                vec![0u8; 4],
                PackedColor::Encoding(srgb_encoding.clone()),
            );
            ppf.info.xsize = 1;
            ppf.info.ysize = 1;
            ppf.info.num_color_channels = 3;
            ppf.info.num_extra_channels = 1;
            ppf.info.bits_per_sample = 8;
            ppf.info.alpha_bits = 8;
            ppf.frame_info = h;
            ejxl_cases.push((
                JxlCompressParams {
                    distance: 1.0,
                    alpha_distance: 0.0,
                    allow_expert_options: false,
                    options: Vec::new(),
                },
                ppf,
            ));
        }
        // 2b. RoundtripAlphaNonMultipleOf8 (12x12) + Resampling (500x500) + ResamplingOnlyAlpha.
        for (w, h, alpha_dist, opts) in [
            (12usize, 12usize, 0.0f32, vec![]),
            (500, 500, 1.0, vec![(0u32, 5i64), (2, 2), (3, 2)]),
            (500, 500, 1.0, vec![(0u32, 3i64), (3, 2)]),
        ] {
            let fh = png_frame_header(w, h);
            let mut opt_str = format!("{}", opts.len());
            for &(id, val) in &opts {
                write!(opt_str, " {id} {val}").unwrap();
            }
            let ria_icc_path = fixture("riaphotographs_alpha.icc");
            ejxl_reqs.push(format!(
                "es1-ejxl-alpha 0 {} {} {opt_str} {w} {h} 4 8 2 2 {} i {} f {} 500 {}",
                bits(1.0),
                bits(alpha_dist),
                bits(0.0),
                ria_icc_path.display(),
                ria_path.display(),
                header_tokens(&fh)
            ));
            let mut pixels = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                let start = y * 500 * 4;
                pixels.extend_from_slice(&ria_raw[start..start + w * 4]);
            }
            let mut ppf = PackedPixelFile::new(
                JxlPixelFormat {
                    num_channels: 4,
                    data_type: JxlDataType::UINT8,
                    endianness: JxlEndianness(2),
                    align: 0,
                },
                pixels,
                PackedColor::Icc(ria_icc.clone()),
            );
            ppf.info.xsize = w as u32;
            ppf.info.ysize = h as u32;
            ppf.info.num_color_channels = 3;
            ppf.info.num_extra_channels = 1;
            ppf.info.bits_per_sample = 8;
            ppf.info.alpha_bits = 8;
            ppf.frame_info = fh;
            ejxl_cases.push((
                JxlCompressParams {
                    distance: 1.0,
                    alpha_distance: alpha_dist,
                    allow_expert_options: false,
                    options: opts,
                },
                ppf,
            ));
        }
        // 2c. RoundtripAlpha16 (1200x160 16-bit RGBA, effort 6, d0.5, alpha_distance 0.5).
        {
            let (w, h) = (1200usize, 160usize);
            let fh = JxlFrameHeader::default();
            ejxl_reqs.push(format!(
                "es1-ejxl-alpha 0 {} {} 1 0 6 {w} {h} 4 16 3 1 {} e 0 1 1 13 1 r16 {}",
                bits(0.5),
                bits(0.5),
                bits(0.0),
                header_tokens(&fh)
            ));
            let mut pixels = Vec::with_capacity(w * h * 8);
            for y in 0..h {
                for x in 0..w {
                    let r = ((y * 65535) / h) as u16;
                    let g = ((x * 65535) / w) as u16;
                    let b = (((y + x) * 65535) / (w + h)) as u16;
                    for sample in [r, g, b, g] {
                        pixels.extend_from_slice(&sample.to_le_bytes());
                    }
                }
            }
            let mut ppf = PackedPixelFile::new(
                JxlPixelFormat {
                    num_channels: 4,
                    data_type: JxlDataType::UINT16,
                    endianness: JxlEndianness(1),
                    align: 0,
                },
                pixels,
                PackedColor::Encoding(srgb_encoding),
            );
            ppf.info.xsize = w as u32;
            ppf.info.ysize = h as u32;
            ppf.info.num_color_channels = 3;
            ppf.info.num_extra_channels = 1;
            ppf.info.bits_per_sample = 16;
            ppf.info.alpha_bits = 16;
            ppf.frame_info = fh;
            ejxl_cases.push((
                JxlCompressParams {
                    distance: 0.5,
                    alpha_distance: 0.5,
                    allow_expert_options: false,
                    options: vec![(0, 6)],
                },
                ppf,
            ));
        }

        let ejxl_cpp = simd_common::oracle(&ejxl_reqs);
        for (((params, ppf), req), cpp) in ejxl_cases.iter().zip(&ejxl_reqs).zip(&ejxl_cpp) {
            let Encoded::Bytes(bytes) = encode_image_jxl(params, ppf) else {
                panic!("SIMD ({}) step4 ejxl failed: {req}", target().name());
            };
            assert_eq!(
                format!("JA 1 {}", driver::hex(&bytes)),
                *cpp,
                "SIMD ({}) step4 ejxl mismatch: {req}",
                target().name()
            );
        }

        // 3. roundtrip_test extra-channel matrix across Float/Uint16/Uint8, 1..=4 channels,
        //    extra channels with names, lossless/lossy, container on/off.
        let ec_depth: &[(u32, &str)] = &[(1, "depth_ec")];
        let ec_two: &[(u32, &str)] = &[(1, "depth"), (6, "thermal")];
        let ec_five: &[(u32, &str)] = &[
            (1, "depth"),
            (2, "spot"),
            (6, "thermal"),
            (16, "optional"),
            (1, "depth2"),
        ];
        type RoundtripSpec<'a> = (u32, u32, bool, bool, &'a [(u32, &'a str)]);
        let rt_specs: Vec<RoundtripSpec<'_>> = vec![
            (0, 2, false, false, &[]),
            (0, 4, false, true, &[]),
            (0, 3, false, false, ec_two),
            (0, 4, false, true, ec_five),
            (0, 2, true, false, ec_depth),
            (3, 2, false, false, &[]),
            (3, 4, false, true, &[]),
            (3, 1, false, false, ec_two),
            (3, 4, false, true, ec_five),
            (3, 4, true, true, ec_two),
            (2, 2, false, false, &[]),
            (2, 4, false, true, &[]),
            (2, 3, false, false, ec_two),
            (2, 4, false, true, ec_five),
            (2, 4, true, false, ec_two),
        ];
        let rt_reqs: Vec<String> = rt_specs
            .iter()
            .map(|&(dt, ch, ll, cont, ecs)| {
                let mut req = format!(
                    "es1-rt-ec {dt} {ch} {} {} {}",
                    u8::from(ll),
                    u8::from(cont),
                    ecs.len()
                );
                for &(ec_type, name) in ecs {
                    let name_hex = if name.is_empty() {
                        "-".to_string()
                    } else {
                        str_hex(name)
                    };
                    write!(req, " {ec_type} {name_hex}").unwrap();
                }
                req
            })
            .collect();
        let rt_cpp = simd_common::oracle(&rt_reqs);
        for ((&(dt, ch, ll, cont, ecs), req), cpp) in rt_specs.iter().zip(&rt_reqs).zip(&rt_cpp) {
            assert_eq!(
                roundtrip_extra_encode(dt, ch, ll, cont, ecs),
                *cpp,
                "SIMD ({}) step4 roundtrip_test mismatch: {req}",
                target().name()
            );
        }

        hwy::set_encoder_simd_for_test(None);
        println!(
            "step4-upstream on {}: {} alpha-ef + {} ejxl-alpha + {} roundtrip-ec matched byte-for-byte",
            target().name(),
            ef_cases.len(),
            ejxl_cases.len(),
            rt_specs.len()
        );
    }
}

/// Step 13 (#106) SIMD parity: parallel runners (`@t1..@t8`, `@r1..@r8`,
/// deterministic out-of-order `@f123,8`), custom `JxlMemoryManager` exact
/// size-tracking allocation histories & OOM paths (including SIMD vector-width
/// scratch allocations in `enc_group_simd`, `enc_xyb_simd`, `enc_ac_strategy`,
/// `enc_chroma_from_luma`, and `enc_modular_simd_simd`), `JxlEncoderStats*` /
/// `JxlEncoderCollectStats`, and `JxlEncoderSetDebugImageCallback` (including
/// SIMD `DumpXybImage` and `ConvertChannelsToExternal`) against the SIMD oracle
/// (NEON on AArch64, AVX2 under Rosetta 2 x86-64).
#[test]
fn enc_public_step13_runner_alloc_stats_debug_match_the_original_target() {
    let _guard = lock();
    hwy::set_encoder_simd_for_test(Some(true));

    fn observe_simd(req: &str) -> String {
        let mut args = req.split_whitespace();
        assert_eq!(args.next(), Some("epub-run"));
        let obs = driver::observe(&mut args);
        assert!(obs.admission.is_none(), "unexpected admission in {req}");
        obs.text
    }

    fn rgb_patch_sheet_128() -> Vec<u8> {
        let mut pixels = vec![0u8; 128 * 128 * 3];
        for px in pixels.as_chunks_mut::<3>().0 {
            px[0] = 240;
            px[1] = 242;
            px[2] = 238;
        }
        let glyphs: [[u8; 6]; 4] = [
            [0b111110, 0b100010, 0b100010, 0b111110, 0b100010, 0b100010],
            [0b111100, 0b100010, 0b111100, 0b100010, 0b100010, 0b111100],
            [0b011110, 0b100000, 0b100000, 0b100000, 0b100000, 0b011110],
            [0b111110, 0b100000, 0b111100, 0b100000, 0b100000, 0b111110],
        ];
        for row in 0..8 {
            for col in 0..8 {
                let glyph = &glyphs[(row * 3 + col) % glyphs.len()];
                let y0 = 18 + row * 12;
                let x0 = 18 + col * 12;
                for (dy, &bits_row) in glyph.iter().enumerate() {
                    for dx in 0..6 {
                        if (bits_row >> (5 - dx)) & 1 != 0 {
                            let off = ((y0 + dy) * 128 + (x0 + dx)) * 3;
                            pixels[off] = 20;
                            pixels[off + 1] = 28;
                            pixels[off + 2] = 44;
                        }
                    }
                }
            }
        }
        pixels
    }

    let baseline_jpg = format!(
        "@{}",
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/jpeg-writer/baseline.jpg")
            .to_str()
            .expect("UTF-8 fixture path")
    );
    let patch_hex = driver::hex(&rgb_patch_sheet_128());

    let mut reqs = Vec::new();

    // 1. Custom allocator size-tracking (mm = 3) across SIMD VarDCT (e3/e7/e8,
    //    resampling=2, streaming, alpha), Modular (exercises SIMD EstimateCost
    //    AlignedMemory), brob container, and JPEG jbrd recompression.
    reqs.push(run(3, 0, "V"));
    reqs.push(run(3, 0, "@0 @0 x @0"));
    reqs.push(run(
        3,
        0,
        &lossy_history(33, 29, false, 0, 1, 1.0, 0, "", " o0,0,3"),
    ));
    reqs.push(run(
        3,
        0,
        &lossy_history(41, 37, false, 0, 2, 1.0, 1, "", " o0,0,7"),
    ));
    reqs.push(run(
        3,
        0,
        &lossy_history(32, 32, false, 0, 3, 1.5, 0, "", " o0,0,8"),
    ));
    reqs.push(run(
        3,
        0,
        &lossy_history(64, 64, false, 0, 4, 2.0, 0, "", " o0,0,5 o0,2,2"),
    ));
    reqs.push(run(
        3,
        0,
        &lossy_history(257, 257, false, 0, 1, 1.0, 0, "", " o0,0,3 o0,34,1 o0,40,1"),
    ));
    reqs.push(run(
        3,
        0,
        &format!(
            "Bw:48,h:48,orig:1 G0 s- y0,1 o0,0,7 a0,3,2,0,0,{},2,48,48 Z P64",
            48 * 48 * 3,
        ),
    ));
    reqs.push(run(
        3,
        0,
        &format!(
            "U1 X Bw:16,h:16 G0 s- o0,0,3 d0,{} O786d6c20,256,1 a0,3,2,0,0,{},1,16,16 Z P64",
            bits(1.0),
            16 * 16 * 3,
        ),
    ));
    reqs.push(run(3, 0, &format!("U1 J1 s- j0,{baseline_jpg} Z P64")));

    // 2. Custom allocator OOM fault injection under SIMD.
    reqs.push(run(3, 1, "V"));
    reqs.push(run(3, 2, "s-"));
    let oom_vardct = lossy_history(24, 24, false, 0, 1, 1.0, 0, "", " o0,0,3");
    for fail in 3..=25 {
        reqs.push(run(3, fail, &oom_vardct));
    }
    let oom_modular = format!(
        "Bw:24,h:24,orig:1 G0 s- y0,1 o0,0,5 a0,3,2,0,0,{},1,24,24 Z P64",
        24 * 24 * 3,
    );
    for fail in 3..=20 {
        reqs.push(run(3, fail, &oom_modular));
    }

    // 3. JxlEncoderStats* & JxlEncoderCollectStats under SIMD (VarDCT e7/e8,
    //    Modular, multi-frame merge, and parallel runner).
    reqs.push(run(
        0,
        0,
        &format!(
            "$c Bw:64,h:64 G0 s- $a0,0 o0,0,7 d0,{} a0,3,2,0,0,{},2,64,64 Z P64 $g0 $d0",
            bits(1.0),
            64 * 64 * 3,
        ),
    ));
    reqs.push(run(
        0,
        0,
        &format!(
            "$c Bw:128,h:128 G0 s- $a0,0 o0,0,8 o0,6,1 o0,8,1 d0,{} \
             a0,3,2,0,0,{},x{patch_hex} Z P64 $g0 $d0",
            bits(1.0),
            128 * 128 * 3,
        ),
    ));
    reqs.push(run(
        0,
        0,
        &format!(
            "$c $c Bw:48,h:48,anim:1,tn:1,td:10 G0 \
             s- $a0,0 o0,0,7 d0,{} h0,1,0,0,0,0,0,0,0,0,0,0,0,0,0 \
             s- $a1,1 o1,0,5 d1,{} h1,2,0,0,0,0,0,0,0,0,0,0,0,0,0 \
             a0,3,2,0,0,{},1,48,48 a1,3,2,0,0,{},2,48,48 Z P64 \
             $g0 $g1 $m0,1 $g0 $d0 $d1",
            bits(1.0),
            bits(1.5),
            48 * 48 * 3,
            48 * 48 * 3,
        ),
    ));
    let mt_stats = format!(
        "@t4 $c Bw:260,h:260 G0 s- $a0,0 o0,0,7 d0,{} a0,3,2,0,0,{},2,260,260 Z P64 $g0 $d0",
        bits(1.0),
        260 * 260 * 3,
    );
    reqs.push(run(0, 0, &mt_stats));

    // 4. JxlEncoderSetDebugImageCallback under SIMD (XYB + original-profile,
    //    exercising SIMD DumpXybImage and ConvertChannelsToExternal, mm=0 & mm=3).
    let xyb_debug = format!(
        "Bw:128,h:128 G0 s- !s0,1 o0,0,7 o0,8,1 d0,{} \
         a0,3,2,0,0,{},x{patch_hex} Z P64 !r",
        bits(1.0),
        128 * 128 * 3,
    );
    let orig_debug = format!(
        "Bw:128,h:128,orig:1 G0 s- !s0,1 y0,1 o0,0,7 o0,8,1 \
         a0,3,2,0,0,{},x{patch_hex} Z P64 !r",
        128 * 128 * 3,
    );
    reqs.push(run(0, 0, &xyb_debug));
    reqs.push(run(3, 0, &xyb_debug));
    reqs.push(run(0, 0, &orig_debug));

    let originals = simd_common::oracle(&reqs);
    for (req, cpp) in reqs.iter().zip(&originals) {
        let rust = observe_simd(req);
        assert_eq!(
            rust,
            *cpp,
            "SIMD ({}) step13 mismatch: {req}",
            target().name()
        );
    }

    // 5. Parallel runner independence under SIMD (RoundtripResample2MT,
    //    multi-group VarDCT EPF=3, and multi-group Modular across @t1..@t8,
    //    @r1..@r8, and deterministic out-of-order @f123,8).
    let mt_bases = [
        format!(
            "Bw:516,h:516 G0 s- o0,2,2 o0,0,3 d0,{} a0,3,2,0,0,{},1,516,516 Z P64",
            bits(1.0),
            516 * 516 * 3,
        ),
        format!(
            "Bw:260,h:260 G0 s- o0,9,3 d0,{} a0,3,2,0,0,{},2,260,260 Z P64",
            bits(1.0),
            260 * 260 * 3,
        ),
        format!(
            "Bw:300,h:300,orig:1 G0 s- y0,1 o0,0,5 a0,3,2,0,0,{},3,300,300 Z P64",
            300 * 300 * 3,
        ),
    ];
    let serial_reqs: Vec<String> = mt_bases.iter().map(|b| run(0, 0, b)).collect();
    let serial_cpp = simd_common::oracle(&serial_reqs);
    for (base, cpp_serial) in mt_bases.iter().zip(&serial_cpp) {
        assert_eq!(
            observe_simd(&run(0, 0, base)),
            *cpp_serial,
            "SIMD ({}) step13 serial mismatch",
            target().name()
        );
        for runner in [
            "@t1", "@t2", "@t4", "@t8", "@r1", "@r2", "@r4", "@r8", "@f123,8",
        ] {
            let runner_req = run(0, 0, &format!("{runner} {base}"));
            let rust_mt = observe_simd(&runner_req).replacen(" @:0/0", "", 1);
            assert_eq!(
                rust_mt,
                *cpp_serial,
                "SIMD ({}) step13 runner {runner} diverged from serial original",
                target().name()
            );
        }
    }

    hwy::set_encoder_simd_for_test(None);
    println!(
        "step13 on {}: {} alloc/oom/stats/debug histories + {}x9 runner histories matched byte-for-byte",
        target().name(),
        reqs.len(),
        mt_bases.len(),
    );
}
