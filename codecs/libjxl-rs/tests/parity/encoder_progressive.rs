// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Differential parity suite for encoder step 9 (issue #110): progressive
//! VarDCT and Modular encoding.
//!
//! Covers every Scope and Gate requirement of issue #110:
//! - `JXL_ENC_FRAME_SETTING_PROGRESSIVE_AC` and `QPROGRESSIVE_AC` with
//!   multi-pass `SplitACCoefficients` at efforts `e3` (Falcon), `e7`
//!   (Squirrel), and `e9` (Tortoise) with distances `d1.0` and `d3.0`.
//! - Custom `ProgressiveMode` pass definitions (`kSkipProgressiveMode`,
//!   `kEventProgressiveMode`) through `encode_frame_image_bundle` against
//!   upstream `dti-codestream`.
//! - `JXL_ENC_FRAME_SETTING_PROGRESSIVE_DC` levels 0, 1, and 2 (recursive DC
//!   frames through `EncodeFrame` + `DecodeFrame`), including `e3`/`e7`/`e9`
//!   and `d1.0`/`d3.0`, single-group, multi-group, and multi-DC-group frames.
//! - `JXL_ENC_FRAME_SETTING_RESPONSIVE` for VarDCT extra channels (interleaved
//!   and separate alpha, depth/thermal extra channels, lossless and lossy EC
//!   distances).
//! - Center-first group ordering (`GROUP_ORDER`, `GROUP_ORDER_CENTER_X/Y`)
//!   combined with multi-pass AC and progressive DC 1–2 (`dc_scale`), plus
//!   out-of-bounds center rejections.
//! - Decode-back through progressive decoder events
//!   (`JxlDecoderSetProgressiveDetail` across `kDC`, `kLastPasses`, `kPasses`,
//!   `kDCProgressive`, `kDCGroups`, `kGroups`, flushing intermediate
//!   progressive frames, plus partial prefix decodes) on both the Rust and
//!   upstream C++ decoders.
//! - Upstream cases: `passes_test.cc` (`RoundtripSmallPasses`,
//!   `RoundtripUnalignedPasses`, `RoundtripMultiGroupPasses`,
//!   `RoundtripLargeFastPasses`, `RoundtripProgressiveConsistent`,
//!   `AllDownsampleFeasible`, `AllDownsampleFeasibleQProgressive`,
//!   `ProgressiveDownsample2DegradesCorrectlyGrayscale`,
//!   `ProgressiveDownsample2DegradesCorrectly`, `NonProgressiveDCImage`,
//!   `RoundtripSmallNoGaborishPasses`) and `jxl_test.cc`
//!   (`RoundtripProgressive`, `RoundtripProgressiveLevel2Slow`).

use super::{
    alpha_history, bits, compare, compare_admitted, driver, encoded_bytes, extra_channels_history,
    lossy_history, run,
};
use crate::decoder_public;
use crate::encoder_step1::{EjxlCase, Source, compare_ejxl, get_some_test_image};
use jxl::jxl::base::status::Status;
use jxl::jxl::cms::jxl_cms::get_default_cms;
use jxl::jxl::color_encoding_internal::ColorEncoding;
use jxl::jxl::common::SpeedTier;
use jxl::jxl::decode::{self as dapi, JxlDecoderStatus};
use jxl::jxl::enc_aux_out::LayerType;
use jxl::jxl::enc_bit_writer::BitWriter;
use jxl::jxl::enc_external_image::convert_from_external_bundle;
use jxl::jxl::enc_fields::write_codestream_headers;
use jxl::jxl::enc_frame::FrameInfo;
use jxl::jxl::enc_frame_vardct::encode_frame_image_bundle;
use jxl::jxl::enc_params::CompressParams;
use jxl::jxl::enc_progressive_split::{PassDefinition, ProgressiveMode};
use jxl::jxl::image_bundle::ImageBundle;
use jxl::jxl::image_metadata::CodecMetadata;
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};

/// `dpub-run` scripts exercising `JxlDecoderSetProgressiveDetail` with
/// `JXL_DEC_FRAME_PROGRESSION` (`s38400`) and `JxlDecoderFlushImage` (`M2`)
/// plus a truncated partial-prefix progressive flush.
fn push_progressive_decodes(
    decode_requests: &mut Vec<String>,
    codestream: &[u8],
    channels: usize,
    details: &[u32],
    include_prefix: bool,
) {
    let hex = driver::hex(codestream);
    for &detail in details {
        decode_requests.push(format!(
            "dpub-run 0 0 {hex} s38400 D{detail} M2 F{channels}.2.0.0.0 L1,4096,0,1000,1"
        ));
    }
    if include_prefix && codestream.len() > 64 {
        let half = driver::hex(&codestream[..codestream.len() / 2]);
        decode_requests.push(format!(
            "dpub-run 0 0 {half} s38400 D3 M2 F{channels}.2.0.0.0 L2,128,0,1000,1"
        ));
    }
}

/// Decodes a codestream to interleaved `f32` pixels via the Rust public
/// decoder to verify identical decoded pixels across group orders.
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

/// Progressive AC (`PROGRESSIVE_AC = 1`), quantized progressive AC
/// (`QPROGRESSIVE_AC = 1`), combined precedence, and default 1-pass across
/// efforts e3, e7, and e9 with distances d1.0 and d3.0, single-group and
/// multi-group, RGB and grayscale, plus progressive decoder event parity.
#[test]
fn public_encoder_progressive_ac_and_qprogressive_efforts_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();
    let mut decode_requests = Vec::new();

    // Pass modes: progressive_ac=1, qprogressive_ac=1, both (qprogressive wins),
    // and explicit off (baseline 1-pass).
    let modes: &[&str] = &[
        " o0,17,1",
        " o0,18,1",
        " o0,17,1 o0,18,1",
        " o0,17,0 o0,18,0",
    ];
    let efforts = [3i64, 7, 9];
    let distances = [1.0f32, 3.0];

    // Single-group unaligned RGB (47x39) and grayscale (64x64) across the full
    // pass-mode x effort x distance matrix.
    for (m_idx, &mode) in modes.iter().enumerate() {
        for (e_idx, &effort) in efforts.iter().enumerate() {
            for (d_idx, &dist) in distances.iter().enumerate() {
                let gray = (m_idx + e_idx + d_idx) % 2 == 1;
                let (w, h) = if gray { (64, 64) } else { (47, 39) };
                let settings = format!(" o0,0,{effort}{mode}");
                let req = run(
                    0,
                    0,
                    &lossy_history(w, h, gray, 0, 4, dist, m_idx + e_idx + d_idx, "", &settings),
                );
                if m_idx < 2 && d_idx == 0 {
                    let bytes = encoded_bytes(&req);
                    let ch = if gray { 1 } else { 3 };
                    push_progressive_decodes(
                        &mut decode_requests,
                        &bytes,
                        ch,
                        &[1, 2, 3, 6],
                        e_idx == 1,
                    );
                }
                requests.push(req);
            }
        }
    }

    // Multi-group (300x280, 2x2 groups) across progressive_ac and qprogressive_ac
    // at e3, e7, e9 with d1.0 and d3.0.
    for (idx, &(effort, dist, mode, gray)) in [
        (3i64, 1.0f32, " o0,17,1", false),
        (3, 3.0, " o0,18,1", true),
        (7, 1.0, " o0,17,1", false),
        (7, 3.0, " o0,18,1", false),
        (9, 1.0, " o0,17,1", true),
        (9, 3.0, " o0,18,1", false),
    ]
    .iter()
    .enumerate()
    {
        let settings = format!(" o0,0,{effort}{mode}");
        let req = run(
            0,
            0,
            &lossy_history(300, 280, gray, 0, 2, dist, idx, "", &settings),
        );
        let bytes = encoded_bytes(&req);
        let ch = if gray { 1 } else { 3 };
        push_progressive_decodes(&mut decode_requests, &bytes, ch, &[1, 2, 3], idx < 2);
        requests.push(req);
    }

    compare_admitted("progressive-ac-efforts", requests);
    decoder_public::compare("progressive-ac-efforts-decode", decode_requests);
}

/// Progressive DC levels 0, 1, and 2 across efforts e3, e7, and e9 with
/// distances d1.0 and d3.0, combined with default AC, `PROGRESSIVE_AC`,
/// `QPROGRESSIVE_AC`, and `RESPONSIVE`, plus multi-DC-group frames and
/// progressive decoder event parity (`kDC`, `kDCProgressive`, `kDCGroups`,
/// `kPasses`).
#[test]
fn public_encoder_progressive_dc_levels_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();
    let mut decode_requests = Vec::new();

    // Full progressive_dc (0, 1, 2) x effort (3, 7, 9) x distance (1.0, 3.0)
    // matrix on 96x80 (non-block-aligned DC frame at level 2) and 130x110.
    for pdc in [0i64, 1, 2] {
        for (e_idx, &effort) in [3i64, 7, 9].iter().enumerate() {
            for (d_idx, &dist) in [1.0f32, 3.0].iter().enumerate() {
                let ac = match (pdc as usize + e_idx + d_idx) % 3 {
                    0 => "",
                    1 => " o0,17,1",
                    _ => " o0,18,1",
                };
                let resp = if pdc > 0 && (e_idx + d_idx) % 2 == 1 {
                    " o0,16,1"
                } else {
                    ""
                };
                let gray = pdc == 1 && e_idx == 1 && d_idx == 0;
                let (w, h) = if pdc == 2 { (130, 110) } else { (96, 80) };
                let settings = format!(" o0,0,{effort} o0,19,{pdc}{ac}{resp}");
                let req = run(
                    0,
                    0,
                    &lossy_history(w, h, gray, 0, 4, dist, e_idx + d_idx, "", &settings),
                );
                if pdc > 0 && d_idx == 0 {
                    let bytes = encoded_bytes(&req);
                    let ch = if gray { 1 } else { 3 };
                    push_progressive_decodes(
                        &mut decode_requests,
                        &bytes,
                        ch,
                        &[1, 3, 4, 5],
                        e_idx == 1,
                    );
                }
                requests.push(req);
            }
        }
    }

    // Multi-group (300x280) with progressive_dc = 1 and 2 + progressive_ac / qprogressive_ac.
    for (idx, &(effort, pdc, ac, gray)) in [
        (3i64, 1i64, " o0,17,1 o0,16,1", false),
        (7, 1, " o0,18,1 o0,16,1", true),
        (7, 2, " o0,17,1 o0,16,1", false),
        (9, 2, " o0,17,1 o0,16,1", false),
    ]
    .iter()
    .enumerate()
    {
        let settings = format!(" o0,0,{effort} o0,19,{pdc}{ac}");
        let req = run(
            0,
            0,
            &lossy_history(300, 280, gray, 0, 2, 1.0, idx, "", &settings),
        );
        let bytes = encoded_bytes(&req);
        let ch = if gray { 1 } else { 3 };
        push_progressive_decodes(&mut decode_requests, &bytes, ch, &[1, 2, 4], idx == 2);
        requests.push(req);
    }

    // Multi-DC-group (2100x64, 2 DC groups) with progressive_dc = 1 and 2,
    // grayscale and RGB.
    for (idx, &(pdc, gray)) in [(1i64, true), (1, false), (2, false)].iter().enumerate() {
        let settings = format!(" o0,0,7 o0,19,{pdc} o0,18,1 o0,16,1");
        let req = run(
            0,
            0,
            &lossy_history(2100, 64, gray, 0, 4, 1.0, idx, "", &settings),
        );
        let bytes = encoded_bytes(&req);
        let ch = if gray { 1 } else { 3 };
        push_progressive_decodes(&mut decode_requests, &bytes, ch, &[1, 4, 5], false);
        requests.push(req);
    }

    // Progressive DC 1 and 2 on an image with alpha: upstream enc_frame.cc
    // resets progressive_dc to 0 when num_extra_channels > 0.
    for pdc in [1i64, 2] {
        requests.push(run(
            0,
            0,
            &alpha_history(
                64,
                64,
                false,
                0,
                4,
                2,
                1.0,
                pdc as usize,
                false,
                "",
                &format!(" o0,0,7 o0,19,{pdc} o0,17,1"),
            ),
        ));
    }

    compare_admitted("progressive-dc-levels", requests);
    decoder_public::compare("progressive-dc-levels-decode", decode_requests);
}

/// Center-first group order (`GROUP_ORDER = 1`, `GROUP_ORDER_CENTER_X/Y`)
/// combined with multi-pass AC (`PROGRESSIVE_AC`, `QPROGRESSIVE_AC`) and
/// progressive DC levels 1 and 2 (verifying `dc_scale = 1 << (3 * dc_level)`
/// in `PermuteGroups`), across efforts e3, e7, and e9 with distances d1.0
/// and d3.0, plus out-of-bounds center rejections and pixel-identical decode.
#[test]
fn public_encoder_progressive_center_group_orders_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();
    let mut rejections = Vec::new();
    let mut decode_requests = Vec::new();

    let cases = [
        // (w, h, cx, cy, effort, dist, prog_opts, gray)
        (
            512usize, 512usize, -1i64, -1i64, 7i64, 1.0f32, " o0,17,1", false,
        ),
        (512, 512, 128, 128, 3, 1.0, " o0,17,1", false),
        (512, 512, 400, 100, 7, 3.0, " o0,18,1", true),
        (512, 512, 100, 400, 9, 1.0, " o0,17,1", false),
        (513, 513, 0, 0, 7, 1.0, " o0,19,1 o0,17,1", false),
        (513, 513, 512, 512, 3, 3.0, " o0,19,1 o0,18,1", false),
        (512, 512, 260, 200, 7, 1.0, " o0,19,2 o0,17,1", false),
        (512, 512, -1, -1, 9, 3.0, " o0,19,2 o0,18,1", true),
    ];

    for (idx, &(w, h, cx, cy, effort, dist, prog, gray)) in cases.iter().enumerate() {
        let mut settings = format!(" o0,0,{effort} o0,13,1{prog}");
        if cx >= 0 {
            settings.push_str(&format!(" o0,14,{cx}"));
        }
        if cy >= 0 {
            settings.push_str(&format!(" o0,15,{cy}"));
        }
        let req = run(
            0,
            0,
            &lossy_history(w, h, gray, 0, 4, dist, idx, "", &settings),
        );
        if idx == 0 || idx == 4 || idx == 6 {
            // Verify centerfirst changes the multi-group/multi-pass codestream
            // bytes while decoding to identical float pixels.
            let default_req = run(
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
                    &format!(" o0,0,{effort} o0,13,0{prog}"),
                ),
            );
            let cf_bytes = encoded_bytes(&req);
            let def_bytes = encoded_bytes(&default_req);
            assert_ne!(cf_bytes, def_bytes, "centerfirst reorders progressive TOC");
            let ch = if gray { 1 } else { 3 };
            assert_eq!(
                decode_float_pixels(&cf_bytes, ch as u32),
                decode_float_pixels(&def_bytes, ch as u32),
                "centerfirst progressive decodes identically (case #{idx})"
            );
            push_progressive_decodes(&mut decode_requests, &cf_bytes, ch, &[1, 3, 4], false);
        }
        requests.push(req);
    }

    // Out-of-bounds center_x / center_y rejections under progressive AC & DC.
    for (cx, cy, prog) in [
        (512i64, 100, " o0,17,1"),
        (100, 512, " o0,18,1"),
        (512, 100, " o0,19,1 o0,17,1"),
    ] {
        rejections.push(run(
            0,
            0,
            &lossy_history(
                512,
                512,
                false,
                0,
                4,
                1.0,
                0,
                "",
                &format!(" o0,0,7 o0,13,1 o0,14,{cx} o0,15,{cy}{prog}"),
            ),
        ));
    }

    compare_admitted("progressive-center-group-orders", requests);
    compare("progressive-center-group-order-rejections", rejections);
    decoder_public::compare("progressive-center-group-orders-decode", decode_requests);
}

/// `RESPONSIVE = 1` (and `0`) for VarDCT extra channels: interleaved alpha
/// (straight and premultiplied), separate alpha, multiple extra channels
/// (alpha + depth + thermal), lossless and lossy extra-channel distances,
/// combined with default AC, `PROGRESSIVE_AC`, and `QPROGRESSIVE_AC` across
/// efforts e3, e7, and e9 with distances d1.0 and d3.0.
#[test]
fn public_encoder_progressive_responsive_vardct_extra_channels_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();
    let mut decode_requests = Vec::new();

    for (idx, &(effort, dist, prog, resp, separate, premul, ec_dist)) in [
        (3i64, 1.0f32, "", 1i64, false, false, 0.0f32),
        (7, 1.0, "", 1, false, false, 0.0),
        (7, 1.0, " o0,17,1", 1, false, true, 0.0),
        (7, 3.0, " o0,18,1", 1, true, false, 1.5),
        (9, 1.0, " o0,17,1", 1, false, false, 1.5),
        (9, 3.0, " o0,18,1", 0, false, false, 0.0),
        (3, 3.0, " o0,17,1", 1, true, false, 0.0),
    ]
    .iter()
    .enumerate()
    {
        let extra_info = if premul { ",apre:1" } else { "" };
        let ec_opt = if ec_dist > 0.0 {
            format!(" D0,0,{}", bits(ec_dist))
        } else {
            String::new()
        };
        let settings = format!(" o0,0,{effort} o0,16,{resp}{prog}{ec_opt}");
        let (w, h) = if idx == 2 { (280, 270) } else { (72, 64) };
        let req = run(
            0,
            0,
            &alpha_history(
                w,
                h,
                idx % 3 == 1,
                0,
                4,
                2,
                dist,
                idx,
                separate,
                extra_info,
                &settings,
            ),
        );
        if idx == 1 || idx == 2 || idx == 4 {
            let bytes = encoded_bytes(&req);
            let ch = if idx % 3 == 1 { 2 } else { 4 };
            push_progressive_decodes(&mut decode_requests, &bytes, ch, &[1, 2, 3], idx == 2);
        }
        requests.push(req);
    }

    // Multiple extra channels (interleaved alpha + depth + thermal) with
    // responsive=1 and progressive_ac / qprogressive_ac.
    for (idx, &(effort, prog)) in [
        (3i64, " o0,16,1 o0,17,1"),
        (7, " o0,16,1 o0,17,1"),
        (7, " o0,16,1 o0,18,1"),
        (9, " o0,16,1 o0,17,1"),
    ]
    .iter()
    .enumerate()
    {
        let settings = format!(" o0,0,{effort}{prog}");
        let req = run(
            0,
            0,
            &extra_channels_history(80, 72, false, true, &[(1, 8), (6, 8)], 1.0, idx, &settings),
        );
        if idx == 1 {
            let bytes = encoded_bytes(&req);
            push_progressive_decodes(&mut decode_requests, &bytes, 4, &[1, 3], false);
        }
        requests.push(req);
    }

    compare_admitted("progressive-responsive-vardct-ec", requests);
    decoder_public::compare("progressive-responsive-vardct-ec-decode", decode_requests);
}

/// Custom `ProgressiveMode` pass definitions (`kSkipProgressiveMode` with 4
/// mixed spectral/shift passes and `kEventProgressiveMode` with 5 passes)
/// encoded through `encode_frame_image_bundle` and compared byte-for-byte with
/// upstream `dti-codestream`, plus progressive decoder event parity.
#[test]
fn public_encoder_progressive_custom_pass_definitions_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    // Exact upstream pass definitions from tools/oracle/decode_test_inputs.cc
    // (SkipCurrentFrameTest and ProgressiveEventTest).
    const SKIP_PASSES: [PassDefinition; 4] = [
        PassDefinition {
            num_coefficients: 2,
            shift: 0,
            suitable_for_downsampling_of_at_least: 4,
        },
        PassDefinition {
            num_coefficients: 4,
            shift: 0,
            suitable_for_downsampling_of_at_least: 4,
        },
        PassDefinition {
            num_coefficients: 8,
            shift: 2,
            suitable_for_downsampling_of_at_least: 2,
        },
        PassDefinition {
            num_coefficients: 8,
            shift: 0,
            suitable_for_downsampling_of_at_least: 1,
        },
    ];
    const EVENT_PASSES: [PassDefinition; 5] = [
        PassDefinition {
            num_coefficients: 2,
            shift: 0,
            suitable_for_downsampling_of_at_least: 4,
        },
        PassDefinition {
            num_coefficients: 4,
            shift: 0,
            suitable_for_downsampling_of_at_least: 4,
        },
        PassDefinition {
            num_coefficients: 8,
            shift: 2,
            suitable_for_downsampling_of_at_least: 2,
        },
        PassDefinition {
            num_coefficients: 8,
            shift: 1,
            suitable_for_downsampling_of_at_least: 2,
        },
        PassDefinition {
            num_coefficients: 8,
            shift: 0,
            suitable_for_downsampling_of_at_least: 1,
        },
    ];
    let skip_mode = ProgressiveMode::new(&SKIP_PASSES);
    let event_mode = ProgressiveMode::new(&EVENT_PASSES);

    let icc_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/decode-test/scRGB-v2.icc");
    let icc_hex = driver::hex(&std::fs::read(icc_path).unwrap());

    // (w, h, channels, seed, tier, distance, pdc, passes_name)
    let cases = [
        (
            64usize,
            64usize,
            3usize,
            1u16,
            SpeedTier::Falcon,
            1.0f32,
            0i32,
            "skip",
        ),
        (64, 64, 3, 2, SpeedTier::Squirrel, 1.0, 0, "event"),
        (64, 64, 3, 3, SpeedTier::Tortoise, 1.0, 0, "skip"),
        (64, 64, 3, 4, SpeedTier::Squirrel, 3.0, 0, "event"),
        (64, 64, 1, 5, SpeedTier::Squirrel, 1.0, 0, "event"),
        (128, 96, 3, 6, SpeedTier::Squirrel, 1.0, 1, "event"),
        (128, 96, 3, 7, SpeedTier::Tortoise, 1.0, 2, "skip"),
        (280, 270, 3, 8, SpeedTier::Squirrel, 1.0, 1, "event"),
    ];

    let requests: Vec<String> = cases
        .iter()
        .map(|&(w, h, ch, seed, tier, dist, pdc, passes)| {
            format!(
                "dti-codestream {icc_hex} {w} {h} {ch} {seed} tier={} distance={dist} pdc={pdc} passes={passes}",
                tier as i32
            )
        })
        .collect();
    let expected = crate::original_observations(&requests);
    let mut decode_requests = Vec::new();

    for ((&(w, h, ch, seed, tier, dist, pdc, passes), cpp), req) in
        cases.iter().zip(&expected).zip(&requests)
    {
        let grayscale = ch <= 2;
        let pixels = get_some_test_image(w, h, ch, seed);
        let mut metadata = CodecMetadata::default();
        metadata.size.set(w, h).unwrap();
        metadata.m.set_uint_samples(16);
        let color_encoding = ColorEncoding::srgb(grayscale);
        metadata.m.color_encoding = color_encoding.clone();
        metadata.m.xyb_encoded = true;

        let mut writer = BitWriter::new();
        write_codestream_headers(&mut metadata, &mut writer, None).unwrap();
        writer
            .with_max_bits(
                8,
                LayerType::Header,
                None,
                |w, _| -> Status {
                    w.zero_pad_to_byte();
                    Ok(())
                },
                false,
            )
            .unwrap();

        let format = JxlPixelFormat {
            num_channels: ch as u32,
            data_type: JxlDataType::UINT16,
            endianness: JxlEndianness::BIG,
            align: 0,
        };
        let mut ib = ImageBundle::new(Some(&metadata.m));
        convert_from_external_bundle(
            &pixels,
            w,
            h,
            color_encoding,
            16,
            format,
            None,
            &mut ib,
            false,
        )
        .unwrap();

        let mode = if passes == "skip" {
            &skip_mode
        } else {
            &event_mode
        };
        let cparams = CompressParams {
            speed_tier: tier,
            butteraugli_distance: dist,
            progressive_dc: pdc,
            custom_progressive_mode: Some(mode),
            ..CompressParams::default()
        };
        let frame_info = FrameInfo {
            is_last: true,
            ..FrameInfo::default()
        };

        // SAFETY: The translated default CMS is static and satisfies `cms_interface.h`.
        unsafe {
            encode_frame_image_bundle(
                &cparams,
                &frame_info,
                &metadata,
                &mut ib,
                get_default_cms(),
                None,
                &mut writer,
                None,
            )
        }
        .unwrap();
        let rust_bytes = writer.take_bytes();
        assert_eq!(
            driver::hex(rust_bytes.as_slice()),
            *cpp,
            "custom progressive mode mismatch: {req}"
        );
        push_progressive_decodes(
            &mut decode_requests,
            rust_bytes.as_slice(),
            ch,
            &[1, 2, 3, 4],
            passes == "event" && pdc == 0 && w == 64 && ch == 3,
        );
    }

    decoder_public::compare("progressive-custom-passes-decode", decode_requests);
}

/// Upstream `passes_test.cc` small/medium/unaligned/consistent/downsampling
/// cases on the pinned upstream photographic fixtures (`bliznaca`, `flower`),
/// compared byte-for-byte with the C++ `EncodeImageJXL` oracle and decoded
/// back through progressive decoder events on both decoders.
#[test]
fn upstream_passes_test_progressive_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let bliznaca = Source::Png("bliznaca", 500);
    let flower = Source::Png("flower", 48);

    let mut cases = Vec::new();

    // PassesTest.RoundtripSmallPasses: bliznaca shrink8 (62x62), d=1.0, PROGRESSIVE_AC=1.
    let mut small = EjxlCase::new(bliznaca, 500 / 8, 500 / 8, 1.0);
    small.options = vec![(17, 1)];
    cases.push(small);

    // PassesTest.RoundtripUnalignedPasses: bliznaca (41x71), d=2.0, PROGRESSIVE_AC=1.
    let mut unaligned = EjxlCase::new(bliznaca, 500 / 12, 500 / 7, 2.0);
    unaligned.options = vec![(17, 1)];
    cases.push(unaligned);

    // PassesTest.RoundtripSmallNoGaborishPasses: bliznaca shrink8 (62x62), GABORISH=0, d=1.0, PROGRESSIVE_AC=1.
    let mut no_gab = EjxlCase::new(bliznaca, 500 / 8, 500 / 8, 1.0);
    no_gab.options = vec![(10, 0), (17, 1)];
    cases.push(no_gab);

    // PassesTest.RoundtripProgressiveConsistent: flower 41..=48 x 15, e7, d=2.0, PROGRESSIVE_AC=1.
    for xsize in (41..=48).rev() {
        let mut c = EjxlCase::new(flower, xsize, 15, 2.0);
        c.options = vec![(0, 7), (17, 1)];
        let ppf = c.ppf();
        let params = c.params();
        assert_eq!(
            crate::encoder_step1::encode_image_jxl_for_parity(&params, &ppf),
            crate::encoder_step1::encode_image_jxl_for_parity(&params, &ppf),
            "RoundtripProgressiveConsistent determinism for xsize={xsize}"
        );
        cases.push(c);
    }

    // PassesTest.AllDownsampleFeasible: bliznaca 500x500, e7, d=1.0, PROGRESSIVE_AC=1.
    let mut all_ds = EjxlCase::new(bliznaca, 500, 500, 1.0);
    all_ds.options = vec![(0, 7), (17, 1)];
    cases.push(all_ds.clone());

    // PassesTest.AllDownsampleFeasibleQProgressive: bliznaca 500x500, e7, d=1.0, QPROGRESSIVE_AC=1.
    let mut all_ds_q = EjxlCase::new(bliznaca, 500, 500, 1.0);
    all_ds_q.options = vec![(0, 7), (18, 1)];
    cases.push(all_ds_q.clone());

    // PassesTest.NonProgressiveDCImage: bliznaca 500x500, e7, d=1.0, PROGRESSIVE_DC=0.
    let mut non_pdc = EjxlCase::new(bliznaca, 500, 500, 1.0);
    non_pdc.options = vec![(0, 7), (19, 0)];
    cases.push(non_pdc);

    let count = compare_ejxl("step9-passes-test", &cases, &[]);
    assert_eq!(count, cases.len());

    // Progressive decoder event parity on AllDownsampleFeasible and
    // AllDownsampleFeasibleQProgressive codestreams.
    let mut decode_requests = Vec::new();
    for case in [&all_ds, &all_ds_q] {
        let bytes = crate::encoder_step1::encode_image_jxl_bytes(&case.params(), &case.ppf());
        push_progressive_decodes(&mut decode_requests, &bytes, 3, &[1, 2, 3], true);
    }
    decoder_public::compare("step9-passes-test-progressive-decode", decode_requests);
}

/// Large upstream progressive gate cases from `passes_test.cc` and
/// `jxl_test.cc`:
/// - `PassesTest.RoundtripMultiGroupPasses` (600x1024, d=1.0 and d=2.05, PROGRESSIVE_AC=1)
/// - `PassesTest.RoundtripLargeFastPasses` (600x1024, e7, d=1.0, PROGRESSIVE_AC=1)
/// - `PassesTest.ProgressiveDownsample2DegradesCorrectlyGrayscale` (4242x128 gray, e7, d=1.0, PROGRESSIVE_DC=1, RESPONSIVE=1, QPROGRESSIVE_AC=1)
/// - `PassesTest.ProgressiveDownsample2DegradesCorrectly` (4242x128 RGB, e7, d=1.0, PROGRESSIVE_DC=1, RESPONSIVE=1, QPROGRESSIVE_AC=1)
/// - `JxlTest.RoundtripProgressive` (600x1024, PROGRESSIVE_DC=1, PROGRESSIVE_AC=1, RESPONSIVE=1)
/// - `JxlTest.RoundtripProgressiveLevel2Slow` (600x1024, e9, PROGRESSIVE_DC=2, PROGRESSIVE_AC=1, RESPONSIVE=1)
#[test]
fn upstream_passes_and_jxl_test_progressive_large_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();
    let mut decode_requests = Vec::new();

    // PassesTest.RoundtripMultiGroupPasses (d=1.0 and d=2.05) + RoundtripLargeFastPasses.
    for (idx, dist) in [1.0f32, 2.05].iter().enumerate() {
        let req = run(
            0,
            0,
            &lossy_history(600, 1024, false, 0, 4, *dist, idx, "", " o0,0,7 o0,17,1"),
        );
        if idx == 0 {
            let bytes = encoded_bytes(&req);
            push_progressive_decodes(&mut decode_requests, &bytes, 3, &[1, 2, 3], false);
        }
        requests.push(req);
    }

    // PassesTest.ProgressiveDownsample2DegradesCorrectlyGrayscale & RGB (4242x128, 2 DC groups).
    for (idx, gray) in [true, false].iter().enumerate() {
        let req = run(
            0,
            0,
            &lossy_history(
                4242,
                128,
                *gray,
                0,
                4,
                1.0,
                idx,
                "",
                " o0,0,7 o0,19,1 o0,16,1 o0,18,1",
            ),
        );
        let bytes = encoded_bytes(&req);
        let ch = if *gray { 1 } else { 3 };
        push_progressive_decodes(&mut decode_requests, &bytes, ch, &[1, 2, 4], false);
        requests.push(req);
    }

    // JxlTest.RoundtripProgressive (600x1024, progressive_dc=1, progressive_ac=1, responsive=1).
    let rt_prog = run(
        0,
        0,
        &lossy_history(
            600,
            1024,
            false,
            0,
            4,
            1.0,
            0,
            "",
            " o0,19,1 o0,17,1 o0,16,1",
        ),
    );
    {
        let bytes = encoded_bytes(&rt_prog);
        push_progressive_decodes(&mut decode_requests, &bytes, 3, &[1, 2, 3, 4], false);
    }
    requests.push(rt_prog);

    // JxlTest.RoundtripProgressiveLevel2Slow (600x1024, e9, progressive_dc=2, progressive_ac=1, responsive=1).
    let rt_prog_l2 = run(
        0,
        0,
        &lossy_history(
            600,
            1024,
            false,
            0,
            4,
            1.0,
            1,
            "",
            " o0,0,9 o0,19,2 o0,17,1 o0,16,1",
        ),
    );
    {
        let bytes = encoded_bytes(&rt_prog_l2);
        push_progressive_decodes(&mut decode_requests, &bytes, 3, &[1, 2, 3, 4], true);
    }
    requests.push(rt_prog_l2);

    compare_admitted("upstream-progressive-large", requests);
    decoder_public::compare("upstream-progressive-large-decode", decode_requests);
}

mod runners {
    runner_gates! {
        public_encoder_progressive_ac_and_qprogressive_efforts_match_original;
        public_encoder_progressive_dc_levels_match_original;
        public_encoder_progressive_center_group_orders_match_original;
        public_encoder_progressive_responsive_vardct_extra_channels_match_original;
    }
}
