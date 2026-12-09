// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Encoder step 2 (issue #117): Streaming VarDCT for large images, chunked
// input, output processors, and `PermuteGroups` (center-first group order).
//
// Closes every remaining gap in #117's Scope & Gate:
// - `PermuteGroups` (`GROUP_ORDER = 1`, `GROUP_ORDER_CENTER_X`,
//   `GROUP_ORDER_CENTER_Y`) in one-shot and streaming (modes 0, 1, 2),
//   VarDCT and Modular, across all 4 quadrant sides, corners, exact group
//   centers, and out-of-bounds center rejections.
// - `encode_test` `OutputModeComparisonTest` at effort 3 (and effort 7):
//   modes 0/1/2 x group_order 0/1 with output processor, byte-exact &
//   callback-exact parity, `SameDecodedPixels`, and upstream size invariants.
// - `jxl_test` `JxlStreamingEncodingTest::StreamingSamePixels` — VarDCT
//   instances (efforts 3, 5, 6 and 7; distances 1.0 and 4.0; RGB and RGBA;
//   default buffering vs buffering 3; byte-exact parity and `SamePixels`).
// - Full buffering product (`buffering` -1, 0, 1, 2, 3 x d1.0/d2.0 x
//   gray/RGB x buffer/processor x output modes 0, 1, 2) across `<= 2048`
//   (`768x768`, `1024x1024`) and `> 2048` multi-DC-group shapes (`2049x257`,
//   `257x2049`) so both sides of `buffering == 1`'s 2048 threshold and all
//   buffering/mode combinations run without rotation.
// - `encode_test` `EncoderStreamingTest` remaining admitted instances
//   (`use_container` with `bits_per_sample = 16` + `JXL_TYPE_UINT8`, and
//   `fast_lossless = true` across container, buffer size, seek, alpha,
//   onegroup, output modes 0/1/2) plus multi-DC-group chunked input across
//   all sample types and `row_offset < stride` rejection.

use super::{
    alpha_history, bits, chunked_history, compare_admitted, compare_admitted_chunked,
    compare_admitted_processor, compare_counted, compare_counted_with, driver, encoded_bytes,
    lossy_history, original_runs_and_probes, output_schedule, processor_history, run,
};
use crate::decoder_public;
use jxl::jxl::decode::{self as dapi, JxlDecoderStatus};
use jxl::jxl::encode_internal::JxlEncoderChunkedFrameAdapter;
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};

/// Extracts the final codestream bytes written to an external `Processor`
/// (`r:0;<events>;<pos>,<finalized>,<file_len>;<hex>/<err>`), truncated to
/// `<pos>` exactly as upstream `JxlStreamingAdapter::output()` does.
fn processor_bytes(request: &str) -> Vec<u8> {
    let mut args = request.split_whitespace();
    assert_eq!(args.next(), Some("epub-run"));
    let obs = driver::observe(&mut args);
    assert!(obs.admission.is_none(), "admitted history: {request}");
    for token in obs.text.split(' ') {
        let Some(rest) = token.strip_prefix("r:0;") else {
            continue;
        };
        let parts: Vec<&str> = rest.split(';').collect();
        assert!(parts.len() >= 3, "processor report format: {token}");
        let meta: Vec<&str> = parts[1].split(',').collect();
        let pos: usize = meta[0].parse().unwrap();
        let hex = parts[2].split('/').next().unwrap();
        let mut bytes = driver::unhex(hex);
        assert!(
            bytes.len() >= pos,
            "processor file shorter than position: {} < {pos}",
            bytes.len()
        );
        bytes.truncate(pos);
        return bytes;
    }
    panic!("no processor report in observation for: {request}");
}

/// Decodes a JXL codestream or container to interleaved `f32` pixels using the
/// public Rust decoder so tests can assert `SameDecodedPixels` across output
/// modes, group orders, and buffering levels.
fn decode_float_pixels(codestream: &[u8], channels: u32) -> Vec<f32> {
    // SAFETY: Default memory manager; destroyed before returning.
    let dec_ptr = unsafe { dapi::jxl_decoder_create(std::ptr::null()) };
    assert!(!dec_ptr.is_null());
    let format = JxlPixelFormat {
        num_channels: channels,
        data_type: JxlDataType::FLOAT,
        endianness: JxlEndianness::NATIVE,
        align: 0,
    };
    let mut pixels = Vec::new();
    // SAFETY: Live decoder; `codestream` and `pixels` outlive decoding.
    unsafe {
        let dec = &mut *dec_ptr;
        assert_eq!(
            dapi::jxl_decoder_subscribe_events(
                dec,
                (JxlDecoderStatus::BASIC_INFO.0 | JxlDecoderStatus::FULL_IMAGE.0) as i32,
            ),
            JxlDecoderStatus::SUCCESS
        );
        assert_eq!(
            dapi::jxl_decoder_set_input(dec, codestream.as_ptr(), codestream.len()),
            JxlDecoderStatus::SUCCESS
        );
        dapi::jxl_decoder_close_input(dec);
        loop {
            match dapi::jxl_decoder_process_input(dec) {
                JxlDecoderStatus::BASIC_INFO => {}
                JxlDecoderStatus::NEED_IMAGE_OUT_BUFFER => {
                    let mut size = 0usize;
                    assert_eq!(
                        dapi::jxl_decoder_image_out_buffer_size(
                            dec,
                            Some(&format),
                            Some(&mut size),
                        ),
                        JxlDecoderStatus::SUCCESS
                    );
                    assert_eq!(size % std::mem::size_of::<f32>(), 0);
                    pixels.resize(size / std::mem::size_of::<f32>(), 0.0f32);
                    assert_eq!(
                        dapi::jxl_decoder_set_image_out_buffer(
                            dec,
                            Some(&format),
                            pixels.as_mut_ptr().cast(),
                            size,
                        ),
                        JxlDecoderStatus::SUCCESS
                    );
                }
                JxlDecoderStatus::FULL_IMAGE => {}
                JxlDecoderStatus::SUCCESS => break,
                other => panic!("unexpected decoder status: {other:?}"),
            }
        }
        dapi::jxl_decoder_destroy(dec_ptr);
    }
    assert!(!pixels.is_empty(), "decoder produced pixels");
    pixels
}

/// `PermuteGroups` (`GROUP_ORDER = 1`, `GROUP_ORDER_CENTER_X`,
/// `GROUP_ORDER_CENTER_Y`) in one-shot and streaming (output modes 0, 1, 2),
/// VarDCT and Modular, across default center, all four quadrant sides,
/// exact group center, image corners, decode-back parity + `SameDecodedPixels`,
/// and out-of-bounds center rejections.
#[test]
fn public_encoder_permute_groups_centerfirst_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut buffer_requests = Vec::new();
    let mut proc_requests = Vec::new();
    let mut rejections = Vec::new();
    let mut decode_requests = Vec::new();

    // 1. One-shot multi-group VarDCT (buffering = 0): default center and custom
    //    (center_x, center_y) covering all 4 sides of the central group, exact
    //    group center, and corners, at efforts 3 and 7.
    let one_shot_centers: &[(usize, usize, i64, i64, i64)] = &[
        // (w, h, cx, cy, effort)
        (512, 512, -1, -1, 7),
        (512, 512, 128, 128, 7), // exact group center (dx=0, dy=0 -> direction=0)
        (768, 512, 300, 384, 7), // left of group center (side 0)
        (768, 512, 384, 460, 7), // bottom of group center (side 1)
        (768, 512, 460, 384, 3), // right of group center (side 2)
        (768, 512, 384, 300, 3), // top of group center (side 3)
        (513, 513, 0, 0, 7),     // top-left corner
        (513, 513, 512, 512, 7), // bottom-right corner
        (513, 513, 512, 0, 3),   // top-right corner
        (513, 513, 0, 512, 3),   // bottom-left corner
    ];
    for (idx, &(w, h, cx, cy, effort)) in one_shot_centers.iter().enumerate() {
        let mut settings = format!(" o0,0,{effort} o0,34,0 o0,13,1");
        if cx >= 0 {
            settings.push_str(&format!(" o0,14,{cx}"));
        }
        if cy >= 0 {
            settings.push_str(&format!(" o0,15,{cy}"));
        }
        let req = run(
            0,
            0,
            &lossy_history(w, h, idx % 3 == 2, idx % 4, 4, 1.0, idx, "", &settings),
        );
        if idx == 0 || idx == 2 || idx == 6 {
            // Compare decoded pixels against group_order = 0 and verify decoder parity.
            let default_req = run(
                0,
                0,
                &lossy_history(
                    w,
                    h,
                    idx % 3 == 2,
                    idx % 4,
                    4,
                    1.0,
                    idx,
                    "",
                    &format!(" o0,0,{effort} o0,34,0 o0,13,0"),
                ),
            );
            let cf_bytes = encoded_bytes(&req);
            let def_bytes = encoded_bytes(&default_req);
            assert_ne!(cf_bytes, def_bytes, "centerfirst reorders multi-group TOC");
            let ch = if idx % 3 == 2 { 1 } else { 3 };
            assert_eq!(
                decode_float_pixels(&cf_bytes, ch),
                decode_float_pixels(&def_bytes, ch),
                "centerfirst decodes to identical pixels (one-shot #{idx})"
            );
            decode_requests.push(format!(
                "dpub-run 0 0 {} s5184 F{ch}.0.0.0.0 L1,1000000,0,1000,1",
                driver::hex(&cf_bytes)
            ));
        }
        buffer_requests.push(req);
    }

    // 2. Streaming multi-group VarDCT in output modes 0, 1, and 2 (buffer and
    //    output processor), including multi-DC-group shapes (2049x257, 257x2049).
    let streaming_cases: &[(usize, usize, i64, i64, i32, i32)] = &[
        // (w, h, cx, cy, buffering, output_mode)
        (768, 768, -1, -1, 2, 0),
        (768, 768, 300, 450, 2, 0),
        (768, 768, -1, -1, 3, 1),
        (768, 768, 100, 600, 2, 2),
        (1024, 768, 700, 200, 2, 0),
        (1024, 768, 700, 200, 2, 2),
        (2049, 257, 1500, 100, 2, 0),
        (2049, 257, 1500, 100, 2, 1),
        (2049, 257, 1500, 100, 2, 2),
        (257, 2049, 100, 1500, 2, 0),
        (257, 2049, 100, 1500, 2, 2),
    ];
    for (idx, &(w, h, cx, cy, buffering, mode)) in streaming_cases.iter().enumerate() {
        let mut settings = format!(" o0,0,3 o0,34,{buffering} o0,40,{mode} o0,13,1");
        if cx >= 0 {
            settings.push_str(&format!(" o0,14,{cx}"));
        }
        if cy >= 0 {
            settings.push_str(&format!(" o0,15,{cy}"));
        }
        let gray = idx % 4 == 3;
        let req = run(
            0,
            0,
            &lossy_history(w, h, gray, 0, 4, 2.0, idx, "", &settings),
        );
        if idx < 4 || idx == 6 || idx == 8 {
            let bytes = encoded_bytes(&req);
            let ch = if gray { 1 } else { 3 };
            decode_requests.push(format!(
                "dpub-run 0 0 {} s5184 F{ch}.0.0.0.0 L1,1000000,0,1000,1",
                driver::hex(&bytes)
            ));
        }
        buffer_requests.push(req);

        let mask = if mode == 1 { 0 } else { 4 };
        proc_requests.push(run(
            0,
            0,
            &processor_history(
                w,
                h,
                gray,
                0,
                4,
                2.0,
                idx,
                &settings,
                &format!("w{mask},0,0,0"),
                idx % 2 == 1,
            ),
        ));
    }

    // 3. Modular multi-group (512x512 with modular_group_size = 0 -> 16 groups
    //    of 128x128) with centerfirst in one-shot and streaming modes 0, 1, 2.
    for (idx, &(buffering, mode, cx, cy)) in [
        (0i32, 0i32, -1i64, -1i64),
        (0, 0, 100, 400),
        (2, 0, 300, 200),
        (2, 1, 300, 200),
        (2, 2, 300, 200),
    ]
    .iter()
    .enumerate()
    {
        let (w, h) = (512usize, 512usize);
        let size = w * h * 3;
        let mut settings = format!(" o0,0,3 y0,1 o0,26,0 o0,34,{buffering} o0,40,{mode} o0,13,1");
        if cx >= 0 {
            settings.push_str(&format!(" o0,14,{cx} o0,15,{cy}"));
        }
        let req = run(
            0,
            0,
            &format!(
                "Bw:{w},h:{h},orig:1 G0 s-{settings} a0,3,2,0,0,{size},4,{w},{h} Z {}",
                output_schedule(size * 2 + 4096)
            ),
        );
        if idx == 0 || idx == 2 || idx == 4 {
            let bytes = encoded_bytes(&req);
            decode_requests.push(format!(
                "dpub-run 0 0 {} s5184 F3.2.0.0.0 L1,1000000,0,1000,1",
                driver::hex(&bytes)
            ));
        }
        buffer_requests.push(req);
    }

    // 4. Rejections: center_x >= frame_dim.xsize or center_y >= frame_dim.ysize
    //    in both one-shot (512x512, buffering=0) and streaming (768x768, buffering=2).
    for (w, h, buffering, cx, cy) in [
        (512usize, 512usize, 0i32, 512i64, 100i64),
        (512, 512, 0, 600, 100),
        (512, 512, 0, 100, 512),
        (512, 512, 0, 100, 999),
        (768, 768, 2, 768, 200),
        (768, 768, 2, 200, 768),
    ] {
        let size = w * h * 3;
        rejections.push(run(
            0,
            0,
            &format!(
                "Bw:{w},h:{h} G0 s- d0,{} o0,0,3 o0,34,{buffering} o0,13,1 o0,14,{cx} o0,15,{cy} \
                 a0,3,2,0,0,{size},4,{w},{h} Z p4096 S",
                bits(2.0)
            ),
        ));
    }

    compare_admitted("permute-groups-buffer", buffer_requests);
    compare_admitted_processor("permute-groups-processor", proc_requests);
    decoder_public::compare("permute-groups-decode-back", decode_requests);
    let rej_count = rejections.len();
    let rej_exact = compare_counted("permute-groups-rejections", rejections);
    assert_eq!(
        rej_exact, rej_count,
        "every PermuteGroups out-of-bounds rejection matches without admission"
    );
}

/// Upstream `encode_test.cc` `OutputModeComparisonTest` (lines 2191–2282):
/// output modes 0, 1, and 2 x group order 0 (default) and 1 (centerfirst) at
/// effort 3, distance 2.0, buffering 2, through an output processor with
/// `return_large_buffers = true` and `can_seek = (output_mode == 1)` (plus the
/// same 6-variant matrix at effort 7, distance 1.0, and on a 2-DC-group shape).
///
/// Verifies:
/// 1. Byte-exact and processor-callback-exact parity with the C++ oracle.
/// 2. All 6 variants decode to identical pixels (`SameDecodedPixels`).
/// 3. Upstream size invariants: `m1d == m1p`, `m0d < m0p`, `m2d < m2p`,
///    `m0d < m1d`, `m1d < m2d`.
#[test]
fn upstream_encode_test_output_mode_comparison_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let shapes: &[(usize, usize, i64, f32)] = &[
        // (w, h, effort, distance)
        // 1024x768 = 12 groups (1 DC group) at upstream effort 3 d=2.0
        (1024, 768, 3, 2.0),
        // 2049x513 = 27 groups (2 DC groups) at upstream effort 3 d=2.0
        (2049, 513, 3, 2.0),
        // 1024x768 = 12 groups at default effort 7 d=1.0
        (1024, 768, 7, 1.0),
    ];
    let mut requests = Vec::new();
    let mut group_indices = Vec::new();
    for &(w, h, effort, distance) in shapes {
        let start = requests.len();
        for output_mode in [0i32, 1, 2] {
            for group_order in [0i32, 1] {
                let settings =
                    format!(" o0,0,{effort} o0,34,2 o0,40,{output_mode} o0,13,{group_order}");
                let mask = if output_mode == 1 { 0 } else { 4 };
                requests.push(run(
                    0,
                    0,
                    &processor_history(
                        w,
                        h,
                        false,
                        0,
                        4,
                        distance,
                        0,
                        &settings,
                        &format!("w{mask},0,0,0"),
                        false,
                    ),
                ));
            }
        }
        group_indices.push((w, h, effort, start));
    }

    compare_admitted_processor("output-mode-comparison", requests.clone());

    // Assert upstream OutputModeComparisonTest properties on every shape.
    for (w, h, effort, start) in group_indices {
        let m0d = processor_bytes(&requests[start]);
        let m0p = processor_bytes(&requests[start + 1]);
        let m1d = processor_bytes(&requests[start + 2]);
        let m1p = processor_bytes(&requests[start + 3]);
        let m2d = processor_bytes(&requests[start + 4]);
        let m2p = processor_bytes(&requests[start + 5]);

        // Mode 1 ignores group_order (uses its own streaming permutation).
        assert_eq!(
            m1d, m1p,
            "OutputModeComparisonTest {w}x{h} e{effort}: mode 1 ignores group_order"
        );
        // Centerfirst adds permutation encoding bytes in modes 0 and 2.
        assert!(
            m0d.len() < m0p.len(),
            "OutputModeComparisonTest {w}x{h} e{effort}: m0d ({}) < m0p ({})",
            m0d.len(),
            m0p.len()
        );
        assert!(
            m2d.len() < m2p.len(),
            "OutputModeComparisonTest {w}x{h} e{effort}: m2d ({}) < m2p ({})",
            m2d.len(),
            m2p.len()
        );
        // Mode 1 streaming permutation overhead over mode 0.
        assert!(
            m0d.len() < m1d.len(),
            "OutputModeComparisonTest {w}x{h} e{effort}: m0d ({}) < m1d ({})",
            m0d.len(),
            m1d.len()
        );
        // Mode 2 container jxlp + ftyp overhead over mode 1.
        assert!(
            m1d.len() < m2d.len(),
            "OutputModeComparisonTest {w}x{h} e{effort}: m1d ({}) < m2d ({})",
            m1d.len(),
            m2d.len()
        );

        // All 6 variants must decode to identical pixels.
        let ref_pixels = decode_float_pixels(&m0d, 3);
        for (label, bytes) in [
            ("m0p", &m0p),
            ("m1d", &m1d),
            ("m1p", &m1p),
            ("m2d", &m2d),
            ("m2p", &m2p),
        ] {
            assert_eq!(
                decode_float_pixels(bytes, 3),
                ref_pixels,
                "OutputModeComparisonTest {w}x{h} e{effort}: {label} matches m0d pixels"
            );
        }
    }
}

/// Upstream `jxl_test.cc` `JxlStreamingEncodingTest::StreamingSamePixels`
/// (lines 1910–1985), VarDCT instances:
/// - RGB (no alpha, mirroring `flower.png`) and RGBA (interleaved alpha,
///   mirroring `flower_alpha.png`),
/// - efforts 3, 5, 6 (exact upstream list) plus default effort 7,
/// - distances 1.0 and 4.0 (exact upstream list; `d = 4.0` crosses
///   `kMinButteraugliForDots = 3.0`),
/// - `modular_group_size = 1`, `channel_colors_group_percent = -1`,
///   `use_full_image_heuristics = 0`,
/// - default buffering vs `buffering = 3` (`o0,34,3`).
///
/// Every history matches the C++ oracle byte-for-byte, and every pair where
/// both default buffering and `buffering = 3` stream decodes to identical
/// pixels (`SamePixels`).
#[test]
fn upstream_jxl_test_vardct_streaming_same_pixels_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();
    // (default_idx, streaming_idx, channels, expect_same_pixels, label)
    let mut pairs = Vec::new();

    // 769x513 -> 12 groups (4x3 AC groups, non-aligned on both axes, > 8 groups);
    // all 12 upstream VarDCT instances (2 alpha x 3 efforts {3,5,6} x 2 distances
    // {1.0,4.0}) plus default effort 7.
    for alpha in [false, true] {
        for effort in [3i32, 5, 6, 7] {
            for distance in [1.0f32, 4.0] {
                let (w, h) = (769usize, 513usize);
                let base_settings = format!(" o0,0,{effort} o0,26,1 f0,21,{} o0,38,0", bits(-1.0));
                let streaming_settings = format!("{base_settings} o0,34,3");
                let variant = (effort as usize) + usize::from(alpha) * 4;
                let build = |settings: &str| {
                    if alpha {
                        run(
                            0,
                            0,
                            &alpha_history(
                                w, h, false, 0, 4, 2, distance, variant, false, "", settings,
                            ),
                        )
                    } else {
                        run(
                            0,
                            0,
                            &lossy_history(w, h, false, 0, 4, distance, variant, "", settings),
                        )
                    }
                };
                let default_idx = requests.len();
                requests.push(build(&base_settings));
                let streaming_idx = requests.len();
                requests.push(build(&streaming_settings));
                // At effort 7 (kSquirrel) and d >= 3.0, default buffering (-1)
                // takes one-shot while buffering = 3 forces streaming, so only
                // efforts {3, 5, 6} (all distances) and effort 7 d = 1.0 stream
                // on both sides and produce identical pixels.
                let expect_same = effort < 7 || distance < 3.0;
                pairs.push((
                    default_idx,
                    streaming_idx,
                    if alpha { 4u32 } else { 3u32 },
                    expect_same,
                    format!(
                        "{w}x{h} {} e{effort} d{distance}",
                        if alpha { "RGBA" } else { "RGB" }
                    ),
                ));
            }
        }
    }

    // Multi-DC-group shape (2049x257 -> 18 groups across 2x1 DC groups) for
    // efforts 3 and 6 at d = 1.0 and d = 4.0, RGB and RGBA.
    for alpha in [false, true] {
        for effort in [3i32, 6] {
            for distance in [1.0f32, 4.0] {
                let (w, h) = (2049usize, 257usize);
                let base_settings = format!(" o0,0,{effort} o0,26,1 f0,21,{} o0,38,0", bits(-1.0));
                let streaming_settings = format!("{base_settings} o0,34,3");
                let variant = (effort as usize) + usize::from(alpha) * 2;
                let build = |settings: &str| {
                    if alpha {
                        run(
                            0,
                            0,
                            &alpha_history(
                                w, h, false, 0, 4, 2, distance, variant, false, "", settings,
                            ),
                        )
                    } else {
                        run(
                            0,
                            0,
                            &lossy_history(w, h, false, 0, 4, distance, variant, "", settings),
                        )
                    }
                };
                let default_idx = requests.len();
                requests.push(build(&base_settings));
                let streaming_idx = requests.len();
                requests.push(build(&streaming_settings));
                pairs.push((
                    default_idx,
                    streaming_idx,
                    if alpha { 4u32 } else { 3u32 },
                    true,
                    format!(
                        "{w}x{h} {} e{effort} d{distance}",
                        if alpha { "RGBA" } else { "RGB" }
                    ),
                ));
            }
        }
    }

    compare_admitted("vardct-streaming-same-pixels", requests.clone());

    for (default_idx, streaming_idx, channels, expect_same, label) in pairs {
        if !expect_same {
            continue;
        }
        let default_bytes = encoded_bytes(&requests[default_idx]);
        let streaming_bytes = encoded_bytes(&requests[streaming_idx]);
        assert_eq!(
            decode_float_pixels(&default_bytes, channels),
            decode_float_pixels(&streaming_bytes, channels),
            "StreamingSamePixels mismatch: {label}"
        );
    }
}

/// Full buffering product helper for one size: every `buffering` in
/// `{-1, 0, 1, 2, 3}` x `distance` in `{1.0, 2.0}` x `{RGB, gray}` x
/// `{buffer mode, output processor}`, and optionally every `output_mode` in
/// `{0, 1, 2}` x every `buffering` in `{-1, 0, 1, 2, 3}` in buffer and
/// processor mode.
fn buffering_product_for_size(family: &str, w: usize, h: usize, seed: usize, with_modes: bool) {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut buffer_requests = Vec::new();
    let mut proc_requests = Vec::new();
    let mut k = seed;
    for buffering in [-1i32, 0, 1, 2, 3] {
        let settings = if buffering == -1 {
            String::new()
        } else {
            format!(" o0,34,{buffering}")
        };
        for distance in [1.0f32, 2.0] {
            for gray in [false, true] {
                let hist = lossy_history(w, h, gray, k % 4, 4, distance, k, "", &settings);
                let (input, _) = hist.split_once(" Z ").unwrap();
                let chunk = 4 << 20;
                let count = (w * h * if gray { 1 } else { 3 }).div_ceil(chunk) + 1;
                let out = vec![format!("p{chunk}"); count].join(" ");
                buffer_requests.push(run(0, 0, &format!("{input} Z {out}")));

                let mask = if k.is_multiple_of(2) { 0 } else { 4 };
                proc_requests.push(run(0, 0, &format!("{input} Z w{mask},0,0,0 i r")));
                k += 1;
            }
        }
    }
    if with_modes {
        for buffering in [-1i32, 0, 1, 2, 3] {
            for mode in [0i32, 1, 2] {
                let settings = format!(" o0,34,{buffering} o0,40,{mode}");
                let hist = lossy_history(w, h, false, 0, 4, 1.0, k, "", &settings);
                let (input, _) = hist.split_once(" Z ").unwrap();
                buffer_requests.push(run(0, 0, &format!("{input} Z p4194304 p4194304")));
                let mask = if mode == 1 { 0 } else { 4 };
                proc_requests.push(run(0, 0, &format!("{input} Z w{mask},0,0,0 i r")));
                k += 1;
            }
        }
    }

    compare_admitted(&format!("{family}-buffer"), buffer_requests);
    compare_admitted_processor(&format!("{family}-processor"), proc_requests);
}

/// Full buffering product at `768x768` (9 groups, `<= 2048`: `buffering == 1`
/// stays one-shot) plus all `output_mode` 0/1/2 x `buffering` -1..=3.
#[test]
fn public_encoder_streaming_buffering_product_768_matches_original() {
    buffering_product_for_size("streaming-buffering-768", 768, 768, 0, true);
}

/// Full buffering product at `1024x1024` (16 groups, `<= 2048`).
#[test]
fn public_encoder_streaming_buffering_product_1024_matches_original() {
    buffering_product_for_size("streaming-buffering-1024", 1024, 1024, 20, false);
}

/// Full buffering product at `2049x257` (18 groups across 2x1 DC groups,
/// `> 2048`: `buffering == 1` streams) plus all `output_mode` 0/1/2 x
/// `buffering` -1..=3.
#[test]
fn public_encoder_streaming_buffering_product_2049x257_matches_original() {
    buffering_product_for_size("streaming-buffering-2049x257", 2049, 257, 40, true);
}

/// Full buffering product at `257x2049` (18 groups across 1x2 DC groups,
/// `> 2048`: `buffering == 1` streams).
#[test]
fn public_encoder_streaming_buffering_product_257x2049_matches_original() {
    buffering_product_for_size("streaming-buffering-257x2049", 257, 2049, 60, false);
}

/// Remaining admitted `EncoderStreamingTest` instances (`encode_test.cc:1844-2124`)
/// and chunked-input / output-processor boundary coverage:
/// - `use_container = true` with `bits_per_sample = 16` and `JXL_TYPE_UINT8`
///   (matching `encode_test.cc:1969`), across output modes 0/1/2, alpha,
///   extra channels, seek/no-seek, large/1-byte buffers, 1-group & multi-group.
/// - `fast_lossless = true` (`effort = 1, lossless = 1`) instances of
///   `EncoderStreamingTest` across `use_container`, `return_large_buffers`
///   (large and 1-byte), `can_seek`, `alpha`, `onegroup`, output modes 0/1/2,
///   for reference, `OutputCallback`, `ChunkedFrame`, and
///   `ChunkedAndOutputCallback`.
/// - Multi-DC-group chunked input (`2049x257`, `257x2049`) across `Uint8`,
///   `Uint16`, `Float16`, `Float`, with and without alpha/extra channels,
///   in buffer mode and output processor mode (tiny 1-byte / cycle / large
///   buffers, seekable and non-seekable).
/// - `row_offset < stride` rejection in `JxlEncoderChunkedFrameAdapter`.
#[test]
fn public_encoder_streaming_suite_fast_lossless_and_bitdepth_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut suite_requests = Vec::new();

    // 1. EncoderStreamingTest with use_container = true and bits_per_sample = 16
    //    (JXL_TYPE_UINT8 input, exact match to encode_test.cc:1969).
    for (idx, &(onegroup, alpha, extra, large, seek, mode)) in [
        (true, false, false, true, true, 0i32),
        (true, true, false, false, false, 1),
        (true, true, true, true, true, 2),
        (false, false, false, true, true, 0),
        (false, true, false, true, false, 1),
        (false, false, true, false, true, 2),
        (false, true, true, true, false, 2),
    ]
    .iter()
    .enumerate()
    {
        let (xsize, ysize): (usize, usize) = if onegroup { (17, 19) } else { (257, 259) };
        let align: usize = if onegroup { 128 } else { 0 };
        let channels = if alpha { 4 } else { 3 };
        let thermal = if extra { 5 } else { 0 };
        let num_ec = thermal + usize::from(alpha);
        let mut info = format!("Bw:{xsize},h:{ysize},bits:16");
        if num_ec > 0 {
            info.push_str(&format!(",ec:{num_ec}"));
        }
        if alpha {
            info.push_str(",ab:16");
        }
        let mut setup = format!("{info} G0");
        for i in 0..thermal {
            setup.push_str(&format!(" K{i},6,8,0,0,0,0,0,0,0,0"));
        }
        let settings = |streaming: bool| {
            format!(
                " s- o0,34,{} o0,40,{mode} o0,38,0 L10",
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
        let schedule = if !large && !onegroup {
            // 1-byte buffers on 257x259 produce ~100k callback events; use
            // schedule 3 (3/64/4096 cycle) there and 1-byte on 17x19.
            3
        } else if large {
            0
        } else {
            1
        };
        let processor = format!("w{},{schedule},0,0", if seek { 0 } else { 4 });
        let bound = output_schedule(xsize * ysize * (channels + thermal) * 4 + 4096);
        // Non-streaming reference, OutputCallback, ChunkedFrame, ChunkedAndOutputCallback.
        suite_requests.push(run(
            0,
            0,
            &format!("{setup}{} {frame} Z {bound}", settings(false)),
        ));
        suite_requests.push(run(
            0,
            0,
            &format!("{setup}{} {frame} Z {processor} i r", settings(true)),
        ));
        suite_requests.push(run(
            0,
            0,
            &format!("{setup}{} {chunked} {bound}", settings(true)),
        ));
        suite_requests.push(run(
            0,
            0,
            &format!("{setup}{} {processor} {chunked} r", settings(true)),
        ));
        let _ = idx;
    }

    // 2. EncoderStreamingTest with fast_lossless = true (effort = 1, lossless = 1,
    //    uses_original_profile = 1), single-frame, across container, large/tiny
    //    buffers, seek/no-seek, alpha, onegroup, and output modes 0, 1, 2.
    for container in [false, true] {
        for onegroup in [true, false] {
            for alpha in [false, true] {
                for &(large, seek, mode) in &[
                    (true, true, 0i32),
                    (false, false, 1),
                    (true, false, 2),
                    (false, true, 2),
                ] {
                    let (xsize, ysize): (usize, usize) =
                        if onegroup { (17, 19) } else { (257, 259) };
                    let align: usize = if onegroup { 128 } else { 0 };
                    let channels = if alpha { 4 } else { 3 };
                    let num_ec = usize::from(alpha);
                    let mut info = format!("Bw:{xsize},h:{ysize},orig:1");
                    if num_ec > 0 {
                        info.push_str(&format!(",ec:{num_ec},ab:8"));
                    }
                    let setup = format!("{info} G0");
                    let settings = |streaming: bool| {
                        format!(
                            " s- y0,1 o0,0,1 o0,34,{} o0,40,{mode} o0,38,0{}",
                            if streaming { 2 } else { 0 },
                            if container { " L10" } else { "" }
                        )
                    };
                    let row = xsize * channels;
                    let stride = if align > 1 && !row.is_multiple_of(align) {
                        row + align - row % align
                    } else {
                        row
                    };
                    let size = stride * (ysize - 1) + row;
                    let frame = format!("a0,{channels},2,0,{align},{size},3,{xsize},{ysize}");
                    let chunked = format!(
                        "c0,1,{channels},2,0,{align},3,{xsize},{ysize},{},0,2,{num_ec}",
                        stride - row
                    );
                    let schedule = if !large && !onegroup {
                        3
                    } else if large {
                        0
                    } else {
                        1
                    };
                    let processor = format!("w{},{schedule},0,0", if seek { 0 } else { 4 });
                    let bound = output_schedule(xsize * ysize * channels * 3 + 4096);
                    suite_requests.push(run(
                        0,
                        0,
                        &format!("{setup}{} {frame} Z {bound}", settings(false)),
                    ));
                    suite_requests.push(run(
                        0,
                        0,
                        &format!("{setup}{} {frame} Z {processor} i r", settings(true)),
                    ));
                    suite_requests.push(run(
                        0,
                        0,
                        &format!("{setup}{} {chunked} {bound}", settings(true)),
                    ));
                    suite_requests.push(run(
                        0,
                        0,
                        &format!("{setup}{} {processor} {chunked} r", settings(true)),
                    ));
                }
            }
        }
    }

    let suite_count = suite_requests.len();
    let originals = original_runs_and_probes(&suite_requests);
    let suite_exact = compare_counted_with(
        "streaming-suite-fast-lossless-and-16bit",
        suite_requests,
        Some(originals),
    );
    assert_eq!(
        suite_exact, suite_count,
        "every admitted EncoderStreamingTest container-16bit and fast-lossless history is exact"
    );

    // 3. Multi-DC-group chunked input across all 4 sample types (Uint8, Uint16,
    //    Float16, Float), gray & RGB, with & without alpha/extra channels, in
    //    buffer mode and streaming output-processor mode (seek & no-seek, large
    //    & cycle schedules), output modes 0, 1, 2.
    let mut chunked_requests = Vec::new();
    for (idx, &(w, h, gray, alpha, thermal, type_index, buffering, mode)) in [
        (
            2049usize, 257usize, false, false, 0usize, 0usize, 2i32, 0i32,
        ),
        (2049, 257, true, false, 0, 1, 3, 1),
        (2049, 257, false, false, 0, 2, 2, 2),
        (2049, 257, false, false, 0, 3, 1, 0),
        (257, 2049, false, true, 1, 0, 2, 0),
        (257, 2049, true, true, 0, 1, 3, 1),
        (257, 2049, false, false, 2, 0, 2, 2),
        (768, 768, false, true, 0, 0, 2, 1),
    ]
    .iter()
    .enumerate()
    {
        let settings = format!(" o0,34,{buffering} o0,40,{mode}");
        let mask = if mode == 1 { 0 } else { 4 };
        let schedule = if idx % 2 == 0 { 0 } else { 3 };
        let proc_str = format!("w{mask},{schedule},0,0");
        chunked_requests.push(run(
            0,
            0,
            &chunked_history(
                w,
                h,
                gray,
                alpha,
                thermal,
                type_index,
                1 + idx % 4,
                [1.0, 2.0, 0.5, 1.5][idx % 4],
                idx,
                &settings,
                None,
            ),
        ));
        chunked_requests.push(run(
            0,
            0,
            &chunked_history(
                w,
                h,
                gray,
                alpha,
                thermal,
                type_index,
                1 + idx % 4,
                [1.0, 2.0, 0.5, 1.5][idx % 4],
                idx,
                &settings,
                Some(proc_str.as_str()),
            ),
        ));
    }
    compare_admitted_chunked("chunked-multi-dc-group", chunked_requests);

    // 4. ChunkedFrameAdapter `row_offset < stride` rejection: CopyBuffers must
    //    return false (and not read out of bounds) when a chunked input
    //    callback returns a `row_offset` smaller than `xsize * bytes_per_pixel`.
    {
        use jxl::jxl::encode::JxlChunkedFrameInputSource;
        use std::ffi::c_void;

        struct ShortStrideSource {
            buf: Vec<u8>,
            released: usize,
        }
        unsafe extern "C" fn get_fmt(_opaque: *mut c_void, fmt: *mut JxlPixelFormat) {
            // SAFETY: Valid pointer from encoder adapter.
            unsafe {
                *fmt = JxlPixelFormat {
                    num_channels: 3,
                    data_type: JxlDataType::UINT8,
                    endianness: JxlEndianness::NATIVE,
                    align: 0,
                };
            }
        }
        unsafe extern "C" fn get_data_short_stride(
            opaque: *mut c_void,
            _x: usize,
            _y: usize,
            xs: usize,
            _ys: usize,
            row_offset: *mut usize,
        ) -> *const c_void {
            // SAFETY: Valid pointers from encoder adapter.
            unsafe {
                let src = &*opaque.cast::<ShortStrideSource>();
                // Return a stride 1 byte shorter than `xs * 3`.
                *row_offset = xs * 3 - 1;
                src.buf.as_ptr().cast()
            }
        }
        unsafe extern "C" fn release(opaque: *mut c_void, _buf: *const c_void) {
            // SAFETY: Valid pointer from encoder adapter.
            unsafe {
                (*opaque.cast::<ShortStrideSource>()).released += 1;
            }
        }

        let mut src = ShortStrideSource {
            buf: vec![0u8; 64],
            released: 0,
        };
        let mut adapter = JxlEncoderChunkedFrameAdapter::new(4, 2, 0);
        let input = JxlChunkedFrameInputSource {
            opaque: (&mut src as *mut ShortStrideSource).cast(),
            get_color_channels_pixel_format: Some(get_fmt),
            get_color_channel_data_at: Some(get_data_short_stride),
            get_extra_channel_pixel_format: None,
            get_extra_channel_data_at: None,
            release_buffer: Some(release),
        };
        // SAFETY: `src` outlives `adapter` and follows the callback contract.
        unsafe { adapter.set_input_source(input) };
        assert!(
            !adapter.copy_buffers(),
            "CopyBuffers must reject row_offset < stride"
        );
        assert_eq!(
            src.released, 1,
            "rejected buffer must still be released via release_buffer"
        );
    }
}

/// Parallel runner gates for the new encoder step 2 families (issue #117).
mod runners {
    runner_gates! {
        public_encoder_permute_groups_centerfirst_matches_original;
        upstream_encode_test_output_mode_comparison_matches_original;
        upstream_jxl_test_vardct_streaming_same_pixels_match_original;
        public_encoder_streaming_suite_fast_lossless_and_bitdepth_match_original;
    }
}
