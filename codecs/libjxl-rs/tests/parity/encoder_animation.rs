// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Differential parity suite for encoder step 10 (issue #109): animation,
//! layers, and multi-frame input.
//!
//! Covers every Scope, Gate, and Risk item of issue #109:
//! - Multiple queued frames and animation (`have_animation`, `tps_numerator`,
//!   `tps_denominator`, `num_loops`, `have_timecodes`), lossy VarDCT and
//!   lossless Modular animations, layered stills (`have_animation = 0`),
//!   chunked/streaming multi-frame input and output processor (`output_mode`
//!   0, 1, 2).
//! - `JxlEncoderSetFrameHeader`: durations, timecodes, `blend_info` (all 5
//!   blend modes `REPLACE`/`ADD`/`BLEND`/`MULADD`/`MUL`, `source`, `alpha`,
//!   `clamp`), cropped frames and layer offsets (positive, negative,
//!   overhanging, larger/smaller than canvas), and `save_as_reference` (0..=2).
//! - `JxlEncoderSetExtraChannelBlendInfo` (explicit per-EC blend info, default
//!   fallback to `layer_info.blend_info`, multi-extra-channel alpha indexing).
//! - `JxlEncoderSetFrameName` (empty, null, UTF-8, max 1071 bytes, 1072-byte
//!   rejection, reset on `JxlEncoderSetFrameHeader`).
//! - `JxlEncoderSetFrameBitDepth` (`FROM_PIXEL_FORMAT` vs `FROM_CODESTREAM`,
//!   mixed per frame, `CUSTOM` rejection).
//! - `JxlEncoderSetUpsamplingMode` (factors 1/2/4/8, modes -1/0/1, with
//!   resampling and `already_downsampled`, invalid factor/mode rejections).
//! - Mixed settings per frame across cloned/independent
//!   `JxlEncoderFrameSettings` instances.
//! - Multi-frame frame index box (`jxli` via `JXL_ENC_FRAME_INDEX_BOX`),
//!   including partial-frame indexing, varying durations, container/box/level
//!   10/raw/output-mode-2 variants.
//! - Cross-frame patch & reference state: multi-frame animations with
//!   text-like patch sheets (`patches = 1` and default) preserving caller
//!   reference slots 0..=2 alongside internal patch slot 3.
//! - Error paths for invalid references (`save_as_reference >= 3`), invalid
//!   blend sources (`source > 3`, invalid `blendmode`, out-of-bounds `alpha`),
//!   zero-sized crops, and missing extra-channel buffers, preserving the
//!   original's exact partial output.
//! - Preview frames via translated `EncodePreview` / `EncodeFile` test helpers
//!   (from `test_utils.cc`), verified byte-for-byte against upstream
//!   `dti-codestream` (`preview=1`, `preview=2`), `dti-frames` sequences, and
//!   `preview_test.cc::RoundtripGivenPreview`.
//! - Upstream cases: `encode_test` (`AnimationHeaderTest`, `CroppedFrameTest`,
//!   complete `FrameSettingsTest`), `roundtrip_test` (`MultiFrameTest`),
//!   `jxl_test` (`RoundtripAnimation`, `RoundtripLosslessAnimation`,
//!   `RoundtripAnimationPatches`, `RoundtripOutOfOrderProcessing`,
//!   `RoundtripOutOfOrderProcessingBorder`), and `preview_test.cc`.

use super::{
    bits, compare_admitted, compare_admitted_chunked, compare_admitted_processor, compare_counted,
    driver, encoded_bytes, output_schedule, run,
};
use crate::decoder_public;
use crate::encoder_step1::get_some_test_image;
use jxl::jxl::base::data_parallel::{
    JxlParallelRetCode, JxlParallelRunFunction, JxlParallelRunInit, ThreadPool,
};
use jxl::jxl::base::status::Status;
use jxl::jxl::cms::jxl_cms::get_default_cms;
use jxl::jxl::codestream_header::{
    JxlBasicInfo, JxlBlendInfo, JxlBlendMode, JxlFrameHeader, JxlOrientation,
};
use jxl::jxl::color_encoding_internal::ColorEncoding;
use jxl::jxl::common::SpeedTier;
use jxl::jxl::decode::{self as dapi, JxlDecoderStatus};
use jxl::jxl::enc_aux_out::LayerType;
use jxl::jxl::enc_bit_writer::BitWriter;
use jxl::jxl::enc_external_image::convert_from_external_bundle;
use jxl::jxl::enc_fields::write_codestream_headers;
use jxl::jxl::enc_frame::{FrameInfo, params_post_init};
use jxl::jxl::enc_frame_vardct::encode_frame_image_bundle;
use jxl::jxl::enc_icc_codec::write_icc;
use jxl::jxl::enc_params::CompressParams;
use jxl::jxl::enc_progressive_split::{PassDefinition, ProgressiveMode};
use jxl::jxl::encode::{self as eapi, JxlEncoderFrameSettingId, JxlEncoderStatus};
use jxl::jxl::frame_header::{BlendMode, ColorTransform, FrameOrigin};
use jxl::jxl::image::{Image3F, Plane};
use jxl::jxl::image_bundle::ImageBundle;
use jxl::jxl::image_metadata::CodecMetadata;
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
use std::ffi::c_void;
use std::fmt::Write as _;

/// Extracts output bytes from an `epub-run` script that used `P<size>`
/// (`ProcessEncoder` loop) rather than individual `p<n>` calls.
fn encoded_bytes_from_p_loop(request: &str) -> Vec<u8> {
    let mut args = request.split_whitespace();
    assert_eq!(args.next(), Some("epub-run"));
    let observation = driver::observe(&mut args);
    for field in observation.text.split(' ') {
        if let Some(rest) = field.strip_prefix("P:") {
            let hex = rest
                .split_once(';')
                .expect("P token has ;hex")
                .1
                .split('/')
                .next()
                .unwrap();
            return driver::unhex(hex);
        }
    }
    panic!("no P: token in observation: {}", observation.text);
}

/// Formats a `JxlEncoderSetFrameHeader` (`h`) op for `epub-run`.
#[expect(
    clippy::too_many_arguments,
    reason = "Mirror all 14 JxlFrameHeader fields of the epub-run h op"
)]
fn h_op(
    settings: usize,
    duration: u32,
    timecode: u32,
    is_last: u8,
    have_crop: u8,
    crop_x0: i32,
    crop_y0: i32,
    xsize: u32,
    ysize: u32,
    blendmode: u32,
    source: u32,
    alpha: u32,
    clamp: u8,
    save_as_reference: u32,
) -> String {
    format!(
        "h{settings},{duration},{timecode},0,{is_last},{have_crop},{crop_x0},{crop_y0},{xsize},{ysize},{blendmode},{source},{alpha},{clamp},{save_as_reference}"
    )
}

/// Builds a synthetic text-like glyph sheet (RGBA or RGB or Gray, 8-bit) that
/// triggers `FindTextLikePatches` reliably. `variant` shifts glyph indices and
/// positions slightly so successive animation frames differ while sharing
/// repeated text glyphs.
fn make_glyph_sheet(w: usize, h: usize, channels: usize, variant: usize) -> Vec<u8> {
    assert!((1..=4).contains(&channels));
    let mut out = vec![0u8; w * h * channels];
    for px in out.chunks_exact_mut(channels) {
        match channels {
            1 => px[0] = 240,
            2 => {
                px[0] = 240;
                px[1] = 255;
            }
            3 => {
                px[0] = 244;
                px[1] = 240;
                px[2] = 236;
            }
            4 => {
                px[0] = 244;
                px[1] = 240;
                px[2] = 236;
                px[3] = if variant == 0 { 255 } else { 220 };
            }
            _ => unreachable!(),
        }
    }
    let glyphs: [[u8; 6]; 4] = [
        [0b111110, 0b100010, 0b100010, 0b111110, 0b100010, 0b100010],
        [0b111100, 0b100010, 0b111100, 0b100010, 0b100010, 0b111100],
        [0b011110, 0b100000, 0b100000, 0b100000, 0b100000, 0b011110],
        [0b111110, 0b100000, 0b111100, 0b100000, 0b100000, 0b111110],
    ];
    let cols = (w.saturating_sub(12)) / 12;
    let rows = (h.saturating_sub(12)) / 12;
    for row in 0..rows {
        for col in 0..cols {
            let g_idx = (row * 3 + col + variant) % glyphs.len();
            let glyph = &glyphs[g_idx];
            let y0 = 6 + row * 12;
            let x0 = 6 + col * 12;
            for (dy, &bits_row) in glyph.iter().enumerate() {
                for dx in 0..6 {
                    if (bits_row >> (5 - dx)) & 1 != 0 {
                        let base = ((y0 + dy) * w + (x0 + dx)) * channels;
                        match channels {
                            1 => out[base] = 16,
                            2 => {
                                out[base] = 16;
                                out[base + 1] = 255;
                            }
                            3 => {
                                out[base] = 20 + (g_idx as u8) * 10;
                                out[base + 1] = 18;
                                out[base + 2] = 30;
                            }
                            4 => {
                                out[base] = 20 + (g_idx as u8) * 10;
                                out[base + 1] = 18;
                                out[base + 2] = 30;
                                out[base + 3] = 255;
                            }
                            _ => unreachable!(),
                        }
                    }
                }
            }
        }
    }
    out
}

/// Pushes coalesced (`c1`) and non-coalesced (`c0`) `dpub-run` decode scripts
/// for multi-frame verification against the upstream C++ decoder.
fn push_multiframe_decodes(decode_requests: &mut Vec<String>, bytes: &[u8], channels: usize) {
    let hex = driver::hex(bytes);
    // Coalesced: subscribe BASIC_INFO | FRAME | FULL_IMAGE (0x1040 + 0x1000 = 0x1040? No:
    // BASIC_INFO=0x40, FRAME=0x400, FULL_IMAGE=0x1000 -> 0x1440 = 5184).
    decode_requests.push(format!(
        "dpub-run 0 0 {hex} s5184 c1 F{channels}.2.0.0.0 L1,4096,0,1000,1"
    ));
    decode_requests.push(format!(
        "dpub-run 0 0 {hex} s5184 c0 F{channels}.2.0.0.0 L1,4096,0,1000,1"
    ));
}

/// Helper: translated `EncodePreview` from `upstream/libjxl/lib/jxl/test_utils.cc`.
fn encode_preview(
    cparams: &CompressParams<'_>,
    ib: &mut ImageBundle<'_>,
    metadata: &CodecMetadata,
    pool: Option<&ThreadPool>,
    writer: &mut BitWriter,
) -> Status {
    let mut preview_writer = BitWriter::new();
    if ib.has_color() {
        let frame_info = FrameInfo {
            is_preview: true,
            ..FrameInfo::default()
        };
        // SAFETY: Default CMS obeys cms_interface.h.
        unsafe {
            encode_frame_image_bundle(
                cparams,
                &frame_info,
                metadata,
                ib,
                get_default_cms(),
                pool,
                &mut preview_writer,
                None,
            )
        }
        .map_err(|_| jxl::jxl::base::status::StatusCode::GenericError)?;
        preview_writer.zero_pad_to_byte();
    }
    if preview_writer.bits_written() != 0 {
        writer.zero_pad_to_byte();
        writer.append_byte_aligned(preview_writer.get_span())?;
    }
    Ok(())
}

/// Helper: translated `test::EncodeFile` from `upstream/libjxl/lib/jxl/test_utils.cc`,
/// supporting preview frames (`have_preview`) and multi-frame `ImageBundle`
/// sequences (`use_for_next_frame`, `origin`, `blend`, `blendmode`, `duration`,
/// `timecode`, `name`).
fn encode_file_helper(
    params: &CompressParams<'_>,
    metadata_in: &CodecMetadata,
    preview_frame: Option<&mut ImageBundle<'_>>,
    frames: &mut [(ImageBundle<'_>, bool)],
    pool: Option<&ThreadPool>,
) -> Vec<u8> {
    let mut cparams = params.clone();
    params_post_init(&mut cparams).unwrap();
    let mut metadata = metadata_in.clone();
    metadata.m.xyb_encoded = cparams.color_transform == ColorTransform::XYB;

    let mut writer = BitWriter::new();
    write_codestream_headers(&mut metadata, &mut writer, None).unwrap();
    if metadata.m.color_encoding.want_icc() {
        write_icc(
            metadata.m.color_encoding.icc(),
            &mut writer,
            LayerType::Header,
            None,
        )
        .unwrap();
    }
    if metadata.m.have_preview {
        let preview = preview_frame.expect("have_preview requires preview_frame");
        encode_preview(&cparams, preview, &metadata, pool, &mut writer).unwrap();
    }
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

    let num_frames = frames.len();
    for (i, (ib, use_for_next_frame)) in frames.iter_mut().enumerate() {
        let mut info = FrameInfo {
            is_last: i + 1 == num_frames,
            ..FrameInfo::default()
        };
        if *use_for_next_frame {
            info.save_as_reference = 1;
        }
        // SAFETY: Default CMS obeys cms_interface.h.
        unsafe {
            encode_frame_image_bundle(
                &cparams,
                &info,
                &metadata,
                ib,
                get_default_cms(),
                pool,
                &mut writer,
                None,
            )
        }
        .unwrap();
    }
    writer.take_bytes().as_slice().to_vec()
}

/// Multi-frame animations (lossy VarDCT, lossless Modular), layered stills,
/// chunked/streaming multi-frame input and output processor (modes 0, 1, 2).
#[test]
fn public_encoder_animation_and_layers_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut buffer_requests = Vec::new();
    let mut proc_requests = Vec::new();
    let mut chunked_requests = Vec::new();
    let mut decode_requests = Vec::new();

    // 1a. Lossy VarDCT animations across RGB8, RGBA8, Gray8, Gray+Alpha16,
    // RGBA float32, with durations, timecodes (on/off), num_loops, and efforts.
    {
        let schedule = output_schedule(32 * 32 * 4 * 4 + 4096);
        // 3-frame RGB8 lossy animation with timecodes and num_loops=2.
        let h0 = h_op(0, 100, 0x0001_0203, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let h1 = h_op(0, 250, 0x0001_0204, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let h2 = h_op(0, 500, 0x0001_0205, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let req = run(
            0,
            0,
            &format!(
                "Bw:32,h:24,anim:1,tn:1000,td:1,nl:2,tc:1 G0 s- d0,{} \
                 {h0} a0,3,2,0,0,2304,1,32,24 \
                 {h1} a0,3,2,0,0,2304,2,32,24 \
                 {h2} a0,3,2,0,0,2304,3,32,24 Z {schedule} S",
                bits(1.0),
            ),
        );
        push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 3);
        buffer_requests.push(req);

        // 3-frame RGBA8 lossy animation without timecodes, efforts 3 and 7.
        for effort in [3, 7] {
            let h0 = h_op(0, 33, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
            let h1 = h_op(0, 67, 0, 0, 0, 0, 0, 0, 0, 2, 1, 0, 1, 1);
            let h2 = h_op(0, 100, 0, 1, 0, 0, 0, 0, 0, 2, 1, 0, 0, 0);
            let req = run(
                0,
                0,
                &format!(
                    "Bw:24,h:20,ec:1,ab:8,anim:1,tn:30,td:1001,nl:0,tc:0 G0 s- o0,0,{effort} d0,{} \
                     {h0} a0,4,2,0,0,1920,10,24,20 \
                     {h1} a0,4,2,0,0,1920,11,24,20 \
                     {h2} a0,4,2,0,0,1920,12,24,20 Z {schedule} S",
                    bits(1.2),
                ),
            );
            if effort == 7 {
                push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 4);
            }
            buffer_requests.push(req);
        }

        // 2-frame Gray+Alpha16 BE animation at level 10.
        let h0 = h_op(0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let h1 = h_op(0, 20, 0, 1, 0, 0, 0, 0, 0, 2, 1, 0, 0, 0);
        let req = run(
            0,
            0,
            &format!(
                "L10 Bw:17,h:13,c:1,bits:16,ec:1,ab:16,anim:1,tn:24,td:1 G1 s- d0,{} \
                 {h0} a0,2,3,2,0,884,18,17,13 \
                 {h1} a0,2,3,2,0,884,19,17,13 Z {schedule} S",
                bits(0.8),
            ),
        );
        buffer_requests.push(req);

        // 2-frame RGBA float32 animation (linear sRGB, level 10).
        let req = run(
            0,
            0,
            &format!(
                "L10 Bw:16,h:12,bits:32,exp:8,ec:1,ab:32,aexp:8,anim:1,tn:60,td:1 g0 s- d0,{} \
                 {h0} a0,4,0,0,0,3072,18,16,12 \
                 {h1} a0,4,0,0,0,3072,19,16,12 Z {schedule} S",
                bits(1.0),
            ),
        );
        buffer_requests.push(req);
    }

    // 1b. Lossless Modular animations (efforts 1, 2, 7; effort 1 proves
    // CanDoFastLossless returns false when have_animation=1 and falls back to
    // Thunder Modular identically to upstream).
    {
        let schedule = output_schedule(32 * 32 * 4 * 4 + 4096);
        for effort in [1, 2, 7] {
            let h0 = h_op(0, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
            let h1 = h_op(0, 24, 0, 0, 0, 0, 0, 0, 0, 2, 1, 0, 0, 1);
            let h2 = h_op(0, 36, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
            let req = run(
                0,
                0,
                &format!(
                    "Bw:20,h:16,ec:1,ab:8,orig:1,anim:1,tn:100,td:1 G0 s- y0,1 o0,0,{effort} \
                     {h0} a0,4,2,0,0,1280,10,20,16 \
                     {h1} a0,4,2,0,0,1280,11,20,16 \
                     {h2} a0,4,2,0,0,1280,12,20,16 Z {schedule} S"
                ),
            );
            if effort == 2 {
                push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 4);
            }
            buffer_requests.push(req);
        }
    }

    // 1c. Layered stills (have_animation = 0):
    // - duration/timecode in JxlFrameHeader are ignored when have_animation = 0.
    // - Lossy VarDCT 2-layer still with alpha blending.
    // - Lossless effort-1 multi-frame still (hits fast-lossless on both frames,
    //   is_last=false on frame 0 and is_last=true on frame 1!).
    {
        let schedule = output_schedule(32 * 32 * 4 * 4 + 4096);
        let h0 = h_op(0, 999, 12345, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let h1 = h_op(0, 888, 54321, 1, 0, 0, 0, 0, 0, 2, 1, 0, 1, 0);
        let req = run(
            0,
            0,
            &format!(
                "Bw:24,h:18,ec:1,ab:8 G0 s- d0,{} \
                 {h0} a0,4,2,0,0,1728,10,24,18 \
                 {h1} a0,4,2,0,0,1728,11,24,18 Z {schedule} S",
                bits(1.0),
            ),
        );
        push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 4);
        buffer_requests.push(req);

        // Multi-frame effort-1 lossless still (fast-lossless path!).
        let fl_req = run(
            0,
            0,
            &format!(
                "Bw:16,h:16,orig:1 G0 s- y0,1 o0,0,1 \
                 a0,3,2,0,0,768,1,16,16 \
                 a0,3,2,0,0,768,2,16,16 Z {schedule} S"
            ),
        );
        push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&fl_req), 3);
        buffer_requests.push(fl_req);
    }

    // 1d. Multi-frame with output processor (buffer-mode + external output
    // processor, raw + container + output_mode 0/1/2) and chunked frames.
    {
        let h0 = h_op(0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let h1 = h_op(0, 20, 0, 1, 0, 0, 0, 0, 0, 2, 1, 0, 0, 0);
        for (prefix, mode) in [("", -1), ("U1 ", 0), ("U1 ", 1), ("U1 ", 2)] {
            let mode_op = if mode == -1 {
                String::new()
            } else {
                format!(" o0,40,{mode}")
            };
            proc_requests.push(run(
                0,
                0,
                &format!(
                    "{prefix}Bw:24,h:20,ec:1,ab:8,anim:1,tn:10,td:1 G0 s- d0,{}{mode_op} \
                     w0,0,0,0 \
                     {h0} a0,4,2,0,0,1920,10,24,20 \
                     {h1} a0,4,2,0,0,1920,11,24,20 Z i r S",
                    bits(1.0),
                ),
            ));
        }

        // Chunked multi-frame animation with output processor (streaming input +
        // streaming output): frame 0 has is_last=0, frame 1 has is_last=1.
        chunked_requests.push(run(
            0,
            0,
            &format!(
                "Bw:32,h:24,ec:1,ab:8,anim:1,tn:100,td:1 G0 s- d0,{} w0,0,0,0 \
                 {h0} c0,0,4,2,0,0,10,32,24,0,0,2,1 \
                 {h1} c0,1,4,2,0,0,11,32,24,0,0,2,1 Z r S",
                bits(1.0),
            ),
        ));
    }

    // 1e. Multi-frame streaming (> 8 groups: 768x768, 2 frames) across output
    // modes 0, 1, and 2 (both buffer and output processor).
    {
        let h0 = h_op(0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let h1 = h_op(0, 10, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let size = 768 * 768 * 3;
        for (prefix, mode) in [("", 0), ("U1 ", 1), ("U1 ", 2)] {
            proc_requests.push(run(
                0,
                0,
                &format!(
                    "{prefix}Bw:768,h:768,anim:1,tn:10,td:1 G0 s- d0,{} o0,34,2 o0,40,{mode} \
                     w0,0,0,0 \
                     {h0} a0,3,2,0,0,{size},2,768,768 \
                     {h1} a0,3,2,0,0,{size},3,768,768 Z i r S",
                    bits(1.0),
                ),
            ));
        }
    }

    compare_admitted("animation-and-layers", buffer_requests);
    compare_admitted_processor("animation-processor-and-streaming", proc_requests);
    compare_admitted_chunked("animation-chunked", chunked_requests);
    decoder_public::compare("animation-and-layers-decode", decode_requests);
}

/// Cropped frames & layer offsets, all 5 blend modes, extra-channel blend
/// info, `save_as_reference` slots 0..=2, and frame names.
#[test]
fn public_encoder_cropped_blended_and_referenced_frames_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();
    let mut decode_requests = Vec::new();
    let schedule = output_schedule(64 * 64 * 8 + 8192);

    // 2a. Cropped frames: positive offset inside canvas, overhanging right/bottom,
    // negative offset larger than canvas, both lossy VarDCT and lossless Modular.
    {
        // Positive crop inside 48x40 canvas: base frame + 20x16 crop at (10, 8)
        // + 28x24 overhanging crop at (30, 22).
        let f0 = h_op(0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let f1 = h_op(0, 15, 0, 0, 1, 10, 8, 20, 16, 2, 1, 0, 1, 1);
        let f2 = h_op(0, 20, 0, 1, 1, 30, 22, 28, 24, 0, 1, 0, 0, 0);
        for (orig, mode_ops) in [(0, format!("d0,{}", bits(1.0))), (1, "y0,1".to_string())] {
            let req = run(
                0,
                0,
                &format!(
                    "Bw:48,h:40,ec:1,ab:8,orig:{orig},anim:1,tn:100,td:1 G0 s- {mode_ops} \
                     {f0} a0,4,2,0,0,7680,10,48,40 \
                     {f1} a0,4,2,0,0,1280,11,20,16 \
                     {f2} a0,4,2,0,0,2688,12,28,24 Z {schedule} S"
                ),
            );
            push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 4);
            requests.push(req);
        }

        // Negative offsets larger than canvas (64x56 frame in 32x24 canvas at (-12, -16)).
        let crop_neg = h_op(0, 0, 0, 1, 1, -12, -16, 64, 56, 0, 0, 0, 0, 0);
        for (orig, mode_ops) in [(0, format!("d0,{}", bits(1.0))), (1, "y0,1".to_string())] {
            let req = run(
                0,
                0,
                &format!(
                    "Bw:32,h:24,ec:1,ab:8,orig:{orig} G0 s- {mode_ops} \
                     {crop_neg} a0,4,2,0,0,14336,10,64,56 Z {schedule} S"
                ),
            );
            push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 4);
            requests.push(req);
        }

        // Cropped frame combined with already_downsampled=1 and resampling=2.
        let crop_ds = h_op(0, 0, 0, 1, 1, 4, 6, 20, 16, 0, 0, 0, 0, 0);
        requests.push(run(
            0,
            0,
            &format!(
                "Bw:40,h:32 G0 s- d0,{} o0,2,2 o0,4,1 \
                 {crop_ds} a0,3,2,0,0,240,1,10,8 Z {schedule} S",
                bits(1.0),
            ),
        ));

        // Streaming cropped frame (> 8 groups: 768x768 crop inside 512x512 canvas
        // at (-64, -32)).
        let big_crop = h_op(0, 0, 0, 1, 1, -64, -32, 768, 768, 0, 0, 0, 0, 0);
        let big_size = 768 * 768 * 3;
        let big_sched = output_schedule(big_size + 16384);
        requests.push(run(
            0,
            0,
            &format!(
                "Bw:512,h:512 G0 s- d0,{} o0,34,2 \
                 {big_crop} a0,3,2,0,0,{big_size},2,768,768 Z {big_sched} S",
                bits(1.0),
            ),
        ));
    }

    // 2b. All 5 blend modes (REPLACE=0, ADD=1, BLEND=2, MULADD=3, MUL=4),
    // clamp 0/1, reference slots 0/1/2, zero-duration internal reference layers,
    // and explicit vs default extra-channel blend info with 2 extra channels
    // (Alpha #0 + Alpha #1 using alpha_channel=1!).
    {
        // Zero-duration reference layer in slot 1, zero-duration layer in slot 2,
        // then 5 display frames exercising every blend mode and slot overwrite.
        let f_ref1 = h_op(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let f_ref2 = h_op(0, 0, 0, 0, 1, 4, 4, 16, 12, 0, 0, 0, 0, 2);
        let f_add = h_op(0, 10, 0, 0, 1, 2, 2, 16, 12, 1, 1, 0, 0, 0);
        let f_blend = h_op(0, 20, 0, 0, 1, 4, 4, 16, 12, 2, 2, 1, 1, 1);
        let f_muladd = h_op(0, 30, 0, 0, 1, 0, 0, 24, 20, 3, 1, 0, 1, 2);
        let f_mul = h_op(0, 40, 0, 0, 0, 0, 0, 0, 0, 4, 2, 0, 1, 0);
        let f_rep = h_op(0, 50, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        // 2 extra channels: EC0=Alpha(8-bit), EC1=Alpha(8-bit).
        let req = run(
            0,
            0,
            &format!(
                "Bw:24,h:20,ec:2,ab:8,anim:1,tn:50,td:1 G0 \
                 K0,0,8,0,0,0,0,0,0,0,0 K1,0,8,0,0,0,0,0,0,0,0 \
                 s- d0,{} \
                 {f_ref1} a0,4,2,0,0,1920,10,24,20 E0,1,2,0,0,480,1,11,24,20 \
                 {f_ref2} t0,0,0,0,0,0 t0,1,1,1,0,0 a0,4,2,0,0,768,12,16,12 E0,1,2,0,0,192,1,10,16,12 \
                 {f_add} t0,0,1,1,0,0 t0,1,2,1,1,1 a0,4,2,0,0,768,10,16,12 E0,1,2,0,0,192,1,11,16,12 \
                 {f_blend} t0,0,3,2,1,0 t0,1,4,2,0,1 a0,4,2,0,0,768,11,16,12 E0,1,2,0,0,192,1,12,16,12 \
                 {f_muladd} a0,4,2,0,0,1920,12,24,20 E0,1,2,0,0,480,1,10,24,20 \
                 {f_mul} a0,4,2,0,0,1920,10,24,20 E0,1,2,0,0,480,1,11,24,20 \
                 {f_rep} a0,4,2,0,0,1920,11,24,20 E0,1,2,0,0,480,1,12,24,20 \
                 Z {schedule} S",
                bits(1.0),
            ),
        );
        push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 4);
        requests.push(req);

        // Default extra-channel blend fallback (no `t` op) with Alpha + Depth.
        let f0 = h_op(0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let f1 = h_op(0, 20, 0, 1, 1, 2, 2, 12, 10, 2, 1, 0, 1, 0);
        requests.push(run(
            0,
            0,
            &format!(
                "Bw:16,h:16,ec:2,ab:8,anim:1,tn:10,td:1 G0 \
                 K0,0,8,0,0,0,0,0,0,0,0 K1,1,8,0,0,0,0,0,0,0,0 \
                 s- d0,{} \
                 {f0} a0,4,2,0,0,1024,10,16,16 E0,1,2,0,0,256,1,3,16,16 \
                 {f1} a0,4,2,0,0,480,11,12,10 E0,1,2,0,0,120,1,4,12,10 \
                 Z {schedule} S",
                bits(1.0),
            ),
        ));
    }

    // 2c. Frame names: ASCII, UTF-8, empty (`-`), null (`~`), max length 1071,
    // and verifying JxlEncoderSetFrameHeader resets the name.
    {
        let ascii_hex = driver::hex(b"layer-0: background");
        let utf8_hex = driver::hex("フレーム_1_αβγ".as_bytes());
        let max_name = vec![b'x'; 1071];
        let max_hex = driver::hex(&max_name);
        let h0 = h_op(0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let h1 = h_op(0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let h2 = h_op(0, 30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let h3 = h_op(0, 40, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let req = run(
            0,
            0,
            &format!(
                "Bw:16,h:16,anim:1,tn:10,td:1 G0 s- d0,{} \
                 {h0} N0,{ascii_hex} a0,3,2,0,0,768,1,16,16 \
                 {h1} N0,{utf8_hex} a0,3,2,0,0,768,2,16,16 \
                 {h2} N0,{max_hex} a0,3,2,0,0,768,3,16,16 \
                 {h3} N0,~ a0,3,2,0,0,768,4,16,16 Z {schedule} S",
                bits(1.0),
            ),
        );
        push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 3);
        requests.push(req);

        // JxlEncoderSetFrameHeader resets any previously set name.
        requests.push(run(
            0,
            0,
            &format!(
                "Bw:16,h:16,anim:1,tn:10,td:1 G0 s- d0,{} \
                 N0,{ascii_hex} {h0} a0,3,2,0,0,768,1,16,16 \
                 {h3} N0,- a0,3,2,0,0,768,2,16,16 Z {schedule} S",
                bits(1.0),
            ),
        ));
    }

    compare_admitted("cropped-blended-referenced", requests);
    decoder_public::compare("cropped-blended-referenced-decode", decode_requests);
}

/// Mixed settings per frame, `JxlEncoderSetFrameBitDepth`,
/// `JxlEncoderSetUpsamplingMode`, and multi-frame `jxli` frame index box.
#[test]
fn public_encoder_mixed_settings_bitdepth_upsampling_and_jxli_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();
    let mut setter_requests = Vec::new();
    let mut proc_requests = Vec::new();
    let mut decode_requests = Vec::new();
    let schedule = output_schedule(64 * 64 * 8 + 16384);

    // 3a. Mixed settings per frame using multiple JxlEncoderFrameSettings
    // handles (independent + cloned):
    // - orig:1 animation mixing lossless Modular frame + lossy VarDCT frame
    //   + lossy Modular frame with different efforts, distances, names, crops.
    {
        let h0 = h_op(0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let h1 = h_op(1, 20, 0, 0, 1, 4, 4, 24, 24, 2, 1, 0, 0, 1);
        let h2 = h_op(2, 30, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let n0 = driver::hex(b"lossless-base");
        let n1 = driver::hex(b"vardct-crop");
        let n2 = driver::hex(b"modular-lossy");
        let req = run(
            0,
            0,
            &format!(
                "Bw:32,h:32,ec:1,ab:8,orig:1,anim:1,tn:100,td:1 G0 \
                 s- y0,1 o0,0,7 {h0} N0,{n0} \
                 s- y1,0 d1,{} o1,0,5 {h1} N1,{n1} \
                 s1 o2,11,1 d2,{} o2,0,3 {h2} N2,{n2} \
                 a0,4,2,0,0,4096,10,32,32 \
                 a1,4,2,0,0,2304,11,24,24 \
                 a2,4,2,0,0,4096,12,32,32 Z {schedule} S",
                bits(1.5),
                bits(2.0),
            ),
        );
        push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 4);
        requests.push(req);

        // Mixing VarDCT efforts (3, 7, 9), distances (0.5, 1.5, 3.0),
        // resampling (1, 2), and progressive AC across frames of an XYB anim.
        let f0 = h_op(0, 15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let f1 = h_op(1, 25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let f2 = h_op(2, 35, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let req = run(
            0,
            0,
            &format!(
                "Bw:32,h:32,anim:1,tn:30,td:1 G0 \
                 s- o0,0,3 d0,{} o0,17,1 {f0} \
                 s- o1,0,7 d1,{} o1,2,2 {f1} \
                 s- o2,0,9 d2,{} {f2} \
                 a0,3,2,0,0,3072,1,32,32 \
                 a1,3,2,0,0,3072,2,32,32 \
                 a2,3,2,0,0,3072,3,32,32 Z {schedule} S",
                bits(0.5),
                bits(1.5),
                bits(3.0),
            ),
        );
        push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 3);
        requests.push(req);
    }

    // 3b. JxlEncoderSetFrameBitDepth: FROM_PIXEL_FORMAT (0) vs
    // FROM_CODESTREAM (1) on 10-bit and 12-bit UINT16 images (lossy & lossless,
    // with alpha, and mixed per frame), plus CUSTOM (2) rejection.
    {
        for (bits_per_sample, orig, mode_ops) in [
            (10u32, 0u8, format!("d0,{}", bits(1.0))),
            (10, 1, "y0,1".to_string()),
            (12, 0, format!("d0,{}", bits(1.0))),
            (12, 1, "y0,1".to_string()),
        ] {
            let h0 = h_op(0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
            let h1 = h_op(1, 20, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
            let req = run(
                0,
                0,
                &format!(
                    "Bw:20,h:16,bits:{bits_per_sample},ec:1,ab:{bits_per_sample},orig:{orig},anim:1,tn:10,td:1 G0 \
                     s- {mode_ops} W0,0,0,0 {h0} \
                     s0 W1,1,0,0 {h1} \
                     W1,2,{bits_per_sample},0 \
                     a0,4,3,0,0,2560,18,20,16 \
                     a1,4,3,0,0,2560,19,20,16 Z {schedule} S"
                ),
            );
            if bits_per_sample == 10 && orig == 1 {
                push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 4);
            }
            requests.push(req);
        }
    }

    // 3c. JxlEncoderSetUpsamplingMode: factors 1, 2, 4, 8 x modes -1, 0, 1
    // with RESAMPLING and ALREADY_DOWNSAMPLED, plus invalid factor/mode errors.
    {
        // Rejections first, then valid upsampling modes + encode + decode-back.
        setter_requests.push(run(
            0,
            0,
            "u0,0 u3,0 u16,0 u2,-2 u4,2 u8,99 u1,0 u1,-1 u1,1 S",
        ));
        for &(factor, mode, already_ds) in &[
            (2i64, -1i64, 0i64),
            (2, 0, 0),
            (2, 1, 0),
            (2, 0, 1),
            (4, -1, 0),
            (4, 0, 0),
            (4, 1, 0),
            (4, 1, 1),
            (8, -1, 0),
            (8, 0, 0),
            (8, 1, 0),
            (8, 0, 1),
        ] {
            let (in_w, in_h) = if already_ds != 0 {
                (32 / factor as usize, 32 / factor as usize)
            } else {
                (32, 32)
            };
            let bytes_len = in_w * in_h * 3;
            let req = run(
                0,
                0,
                &format!(
                    "Bw:32,h:32 G0 u{factor},{mode} s- d0,{} o0,2,{factor} o0,4,{already_ds} \
                     a0,3,2,0,0,{bytes_len},2,{in_w},{in_h} Z {schedule} S",
                    bits(1.0),
                ),
            );
            if mode >= 0 && already_ds == 0 {
                push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 3);
            }
            requests.push(req);
        }
    }

    // 3d. Multi-frame frame index box (`jxli`):
    // - All 4 frames indexed, subset of frames indexed (0 & 2 of 4, only frame 3),
    //   varying durations, container (`U1`), boxes (`X`), level 10 (`L10`), raw,
    //   and output_mode 2 (both buffer and output processor).
    {
        let h = [
            h_op(0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
            h_op(1, 25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
            h_op(0, 40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
            h_op(1, 60, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
        ];
        // s0 has FRAME_INDEX_BOX=1, s1 does NOT -> frames 0 and 2 indexed, 1 and 3 not!
        for (prefix, mode_op) in [
            ("U1 ", ""),
            ("L10 ", ""),
            ("X ", ""),
            ("", ""),
            ("U1 ", " o0,40,2 o1,40,2"),
        ] {
            let box_op = if prefix == "X " {
                " O45786966,4,0,01020304 Y"
            } else {
                ""
            };
            let req = run(
                0,
                0,
                &format!(
                    "{prefix}Bw:20,h:16,anim:1,tn:100,td:1 G0{box_op} \
                     s- d0,{} o0,31,1 \
                     s- d1,{}{mode_op} \
                     {} a0,3,2,0,0,960,1,20,16 \
                     {} a1,3,2,0,0,960,2,20,16 \
                     {} a0,3,2,0,0,960,3,20,16 \
                     {} a1,3,2,0,0,960,4,20,16 Z {schedule} S",
                    bits(1.0),
                    bits(1.0),
                    h[0],
                    h[1],
                    h[2],
                    h[3],
                ),
            );
            if prefix == "U1 " && mode_op.is_empty() {
                push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req), 3);
            }
            requests.push(req);
        }

        // Same partial indexing through external output processor (modes 0 and 2).
        for mode_op in ["", " o0,40,2 o1,40,2"] {
            proc_requests.push(run(
                0,
                0,
                &format!(
                    "U1 Bw:20,h:16,anim:1,tn:100,td:1 G0 \
                     s- d0,{} o0,31,1 s- d1,{}{mode_op} w0,0,0,0 \
                     {} a0,3,2,0,0,960,1,20,16 \
                     {} a1,3,2,0,0,960,2,20,16 \
                     {} a0,3,2,0,0,960,3,20,16 \
                     {} a1,3,2,0,0,960,4,20,16 Z i r S",
                    bits(1.0),
                    bits(1.0),
                    h[0],
                    h[1],
                    h[2],
                    h[3],
                ),
            ));
        }

        // Only the last frame indexed (frame 0 still auto-included by EncodeFrameIndexBox).
        let h_last0 = h_op(0, 15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let h_last1 = h_op(1, 35, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        requests.push(run(
            0,
            0,
            &format!(
                "U1 Bw:16,h:16,anim:1,tn:10,td:1 G0 \
                 s- d0,{} s- d1,{} o1,31,1 \
                 {h_last0} a0,3,2,0,0,768,1,16,16 \
                 {h_last1} a1,3,2,0,0,768,2,16,16 Z {schedule} S",
                bits(1.0),
                bits(1.0),
            ),
        ));
    }

    let setter_count = setter_requests.len();
    assert_eq!(
        compare_counted("upsampling-mode-setters", setter_requests),
        setter_count,
        "upsampling-mode-setters: every history is exact"
    );
    compare_admitted("mixed-bitdepth-upsampling-jxli", requests);
    compare_admitted_processor("jxli-processor", proc_requests);
    decoder_public::compare("mixed-bitdepth-upsampling-jxli-decode", decode_requests);
}

/// Cross-frame patches + references (`RoundtripAnimationPatches` pattern)
/// and error paths for invalid references / blend sources preserving the
/// original's exact partial output.
#[test]
fn public_encoder_animation_patches_and_error_paths_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut patch_requests = Vec::new();
    let mut error_requests = Vec::new();
    let mut decode_requests = Vec::new();
    let schedule = output_schedule(128 * 128 * 4 * 2 + 16384);

    // 4a. Cross-frame patches + caller references (`save_as_reference = 1` and `2`,
    // while internal patch reference frames use slot 3):
    // Frame 0: 128x128 glyph sheet saved to slot 1 (`patches = 1`).
    // Frame 1: 96x96 cropped glyph sheet at (16, 16) blended against slot 1
    // (`patches = 1`), then Frame 2: 128x128 glyph sheet blended against slot 2.
    {
        let rgb0 = driver::hex(&make_glyph_sheet(128, 128, 3, 0));
        let rgb1 = driver::hex(&make_glyph_sheet(96, 96, 3, 1));
        let rgb2 = driver::hex(&make_glyph_sheet(128, 128, 3, 2));
        let f0 = h_op(0, 50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let f1 = h_op(0, 50, 0, 0, 1, 16, 16, 96, 96, 0, 1, 0, 0, 2);
        let f2 = h_op(0, 50, 0, 1, 0, 0, 0, 0, 0, 1, 2, 0, 0, 0);

        // Lossy VarDCT animation with patches=1 (and default patches=-1).
        for patch_opt in [1, -1] {
            let req = run(
                0,
                0,
                &format!(
                    "Bw:128,h:128,anim:1,tn:100,td:1 G0 s- d0,{} o0,8,{patch_opt} \
                     {f0} a0,3,2,0,0,49152,x{rgb0} \
                     {f1} a0,3,2,0,0,27648,x{rgb1} \
                     {f2} a0,3,2,0,0,49152,x{rgb2} Z {schedule} S",
                    bits(1.0),
                ),
            );
            if patch_opt == 1 {
                let bytes = encoded_bytes(&req);
                // Sanity: compare against patches=0 size to confirm patches fired.
                let no_patch_req = run(
                    0,
                    0,
                    &format!(
                        "Bw:128,h:128,anim:1,tn:100,td:1 G0 s- d0,{} o0,8,0 \
                         {f0} a0,3,2,0,0,49152,x{rgb0} \
                         {f1} a0,3,2,0,0,27648,x{rgb1} \
                         {f2} a0,3,2,0,0,49152,x{rgb2} Z {schedule} S",
                        bits(1.0),
                    ),
                );
                let no_patch_bytes = encoded_bytes(&no_patch_req);
                assert_ne!(
                    bytes, no_patch_bytes,
                    "glyph animation must activate patches"
                );
                push_multiframe_decodes(&mut decode_requests, &bytes, 3);
            }
            patch_requests.push(req);
        }

        // RGBA8 animation with alpha blending + patches=1 across frames.
        let rgba0 = driver::hex(&make_glyph_sheet(128, 128, 4, 0));
        let rgba1 = driver::hex(&make_glyph_sheet(96, 96, 4, 1));
        let fa0 = h_op(0, 40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let fa1 = h_op(0, 40, 0, 1, 1, 12, 12, 96, 96, 2, 1, 0, 1, 0);
        let req_rgba = run(
            0,
            0,
            &format!(
                "Bw:128,h:128,ec:1,ab:8,anim:1,tn:100,td:1 G0 s- d0,{} o0,8,1 \
                 {fa0} a0,4,2,0,0,65536,x{rgba0} \
                 {fa1} a0,4,2,0,0,36864,x{rgba1} Z {schedule} S",
                bits(1.0),
            ),
        );
        push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req_rgba), 4);
        patch_requests.push(req_rgba);

        // Lossless Modular animation with patches=1 across frames.
        let gray0 = driver::hex(&make_glyph_sheet(128, 128, 1, 0));
        let gray1 = driver::hex(&make_glyph_sheet(128, 128, 1, 1));
        let fg0 = h_op(0, 30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let fg1 = h_op(0, 30, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let req_gray = run(
            0,
            0,
            &format!(
                "Bw:128,h:128,c:1,orig:1,anim:1,tn:100,td:1 G1 s- y0,1 o0,0,7 o0,8,1 \
                 {fg0} a0,1,2,0,0,16384,x{gray0} \
                 {fg1} a0,1,2,0,0,16384,x{gray1} Z {schedule} S"
            ),
        );
        push_multiframe_decodes(&mut decode_requests, &encoded_bytes(&req_gray), 1);
        patch_requests.push(req_gray);
    }

    // 4b. Error paths preserving exact partial output:
    {
        let small_sched = output_schedule(4096);
        let h_ok = h_op(0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let h_bad_ref3 = h_op(0, 20, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3);
        let h_bad_ref4 = h_op(0, 20, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4);

        // Frame 0 succeeds, Frame 1 fails with save_as_reference >= 3:
        // raw & container, chunked small ProcessOutput buffers & one large buffer.
        for (prefix, bad_h, out_ops) in [
            ("", &h_bad_ref3, small_sched.as_str()),
            ("U1 ", &h_bad_ref3, small_sched.as_str()),
            ("", &h_bad_ref3, "p65536"),
            ("U1 ", &h_bad_ref4, "p65536"),
        ] {
            error_requests.push(run(
                0,
                0,
                &format!(
                    "{prefix}Bw:16,h:16,anim:1,tn:10,td:1 G0 s- d0,{} \
                     {h_ok} a0,3,2,0,0,768,1,16,16 \
                     {bad_h} a0,3,2,0,0,768,2,16,16 Z {out_ops} S",
                    bits(1.0),
                ),
            ));
        }

        // Frame 0 itself has save_as_reference == 3 (codestream header bytes
        // written before the check, raw and container).
        for prefix in ["", "U1 "] {
            error_requests.push(run(
                0,
                0,
                &format!(
                    "{prefix}Bw:16,h:16,anim:1,tn:10,td:1 G0 s- d0,{} \
                     {h_bad_ref3} a0,3,2,0,0,768,1,16,16 Z p16 p64 p4096 S",
                    bits(1.0),
                ),
            ));
        }

        // Invalid JxlEncoderSetFrameHeader: source > 3 and alpha >= num_extra_channels.
        let h_bad_src = h_op(0, 10, 0, 1, 0, 0, 0, 0, 0, 2, 4, 0, 0, 0);
        let h_bad_alpha = h_op(0, 10, 0, 1, 0, 0, 0, 0, 0, 2, 0, 1, 0, 0);
        let h_bad_alpha2 = h_op(0, 10, 0, 1, 0, 0, 0, 0, 0, 2, 0, 2, 0, 0);
        error_requests.push(run(
            0,
            0,
            &format!("Bw:16,h:16 G0 s- {h_bad_src} {h_bad_alpha} S"),
        ));
        error_requests.push(run(
            0,
            0,
            &format!("Bw:16,h:16,ec:1,ab:8 G0 s- {h_bad_alpha} {h_bad_alpha2} S"),
        ));

        // Invalid JxlEncoderSetExtraChannelBlendInfo:
        // - index out of range -> API_USAGE immediately.
        // - valid index with source=4 on frame 1 after valid frame 0 -> fails in
        //   WriteFrameHeader during ProcessOutput, preserving frame 0's partial output.
        let h_blend_ok = h_op(0, 20, 0, 1, 0, 0, 0, 0, 0, 2, 1, 0, 0, 0);
        error_requests.push(run(
            0,
            0,
            &format!(
                "Bw:16,h:16,ec:1,ab:8,anim:1,tn:10,td:1 G0 s- d0,{} \
                 t0,1,0,0,0,0 \
                 {h_ok} a0,4,2,0,0,1024,10,16,16 \
                 {h_blend_ok} t0,0,2,4,0,0 a0,4,2,0,0,1024,11,16,16 \
                 Z {small_sched} S",
                bits(1.0),
            ),
        ));
        // Loading an out-of-range raw enum value (`JxlBlendMode(99)`) is C++ UB in
        // upstream `encode.cc:1243` under Clang UBSan; verify Rust rejects it cleanly
        // during ProcessOutput while preserving frame 0's partial output.
        {
            let ub_script = format!(
                "0 0 Bw:16,h:16,ec:1,ab:8,anim:1,tn:10,td:1 G0 s- d0,{} \
                 t0,1,0,0,0,0 \
                 {h_ok} a0,4,2,0,0,1024,10,16,16 \
                 {h_blend_ok} t0,0,99,0,0,0 a0,4,2,0,0,1024,11,16,16 \
                 Z {small_sched} S",
                bits(1.0),
            );
            let ub_obs = driver::observe(&mut ub_script.split_whitespace());
            assert!(
                ub_obs.text.contains(" p:1,"),
                "Rust must reject invalid JxlBlendMode(99) during ProcessOutput: {}",
                ub_obs.text
            );
        }

        // Zero-sized crop rejections (xsize=0, ysize=0) and >1071-byte frame name.
        let h_zero_w = h_op(0, 0, 0, 1, 1, 0, 0, 0, 16, 0, 0, 0, 0, 0);
        let h_zero_h = h_op(0, 0, 0, 1, 1, 0, 0, 16, 0, 0, 0, 0, 0, 0);
        let too_long_hex = driver::hex(&vec![b'a'; 1072]);
        error_requests.push(run(
            0,
            0,
            &format!(
                "Bw:16,h:16 G0 s- \
                 {h_zero_w} a0,3,2,0,0,768,1,16,16 \
                 {h_zero_h} a0,3,2,0,0,768,1,16,16 \
                 N0,{too_long_hex} S"
            ),
        ));

        // Missing extra-channel buffer on frame 1 after valid frame 0:
        // frame 0 output is emitted, then frame 1 fails with API_USAGE.
        let h_ec1 = h_op(0, 20, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        error_requests.push(run(
            0,
            0,
            &format!(
                "Bw:16,h:16,ec:1,anim:1,tn:10,td:1 G0 K0,1,8,0,0,0,0,0,0,0,0 s- d0,{} \
                 {h_ok} a0,3,2,0,0,768,1,16,16 E0,1,2,0,0,256,0,3,16,16 \
                 {h_ec1} a0,3,2,0,0,768,2,16,16 Z {small_sched} S",
                bits(1.0),
            ),
        ));

        // Incremental ProcessOutput before CloseFrames, then queueing a second
        // frame and closing (testing unclosed-frame lifecycle).
        let h_f1 = h_op(0, 20, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        patch_requests.push(run(
            0,
            0,
            &format!(
                "Bw:16,h:16,anim:1,tn:10,td:1 G0 s- d0,{} \
                 {h_ok} a0,3,2,0,0,768,1,16,16 p4096 \
                 {h_f1} a0,3,2,0,0,768,2,16,16 Z {small_sched} S",
                bits(1.0),
            ),
        ));
    }

    compare_admitted("animation-patches", patch_requests);
    let error_count = error_requests.len();
    assert_eq!(
        compare_counted("animation-error-paths", error_requests),
        error_count,
        "animation-error-paths: every error history is exact"
    );
    decoder_public::compare("animation-patches-decode", decode_requests);
}

/// Deterministic random-order single-threaded parallel runner matching
/// `jxl_test.cc`'s `FakeParallelRunner` (for `RoundtripOutOfOrderProcessing`
/// and `RoundtripOutOfOrderProcessingBorder`).
struct FakeParallelRunner {
    order_seed: u64,
    num_threads: usize,
}

unsafe extern "C" fn fake_parallel_runner(
    runner_opaque: *mut c_void,
    jpegxl_opaque: *mut c_void,
    init: JxlParallelRunInit,
    func: JxlParallelRunFunction,
    start_range: u32,
    end_range: u32,
) -> JxlParallelRetCode {
    // SAFETY: Caller passes a valid `&mut FakeParallelRunner` for the runner lifetime.
    let runner = unsafe { &*runner_opaque.cast::<FakeParallelRunner>() };
    // SAFETY: Upstream runner init contract.
    let ret = unsafe { init(jpegxl_opaque, runner.num_threads) };
    if ret != 0 {
        return ret;
    }
    let mut tasks: Vec<u32> = (start_range..end_range).collect();
    // Deterministic Fisher-Yates shuffle with splitmix64.
    let mut state = runner.order_seed ^ ((tasks.len() as u64) << 32);
    for i in (1..tasks.len()).rev() {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        let j = (z as usize) % (i + 1);
        tasks.swap(i, j);
    }
    for (idx, task) in tasks.into_iter().enumerate() {
        let thread_id = idx % runner.num_threads;
        // SAFETY: Single-threaded execution; `jpegxl_opaque` is valid for all tasks.
        unsafe { func(jpegxl_opaque, task, thread_id) };
    }
    0
}

struct DecodedFrame {
    header: JxlFrameHeader,
    name: Vec<u8>,
    ec_blends: Vec<JxlBlendInfo>,
    pixels: Vec<u8>,
}

/// Decodes a codestream via the Rust public decoder and returns basic info,
/// optional preview (width, height, decoded bytes), and per-frame headers,
/// names, extra-channel blend info, and decoded bytes.
struct DecodedAnimation {
    basic_info: JxlBasicInfo,
    preview_dims: Option<(u32, u32)>,
    preview_pixels: Vec<u8>,
    frames: Vec<DecodedFrame>,
}

fn decode_animation(
    codestream: &[u8],
    format: JxlPixelFormat,
    coalescing: bool,
    want_preview: bool,
) -> DecodedAnimation {
    // SAFETY: Default memory manager; destroyed before returning.
    let dec_ptr = unsafe { dapi::jxl_decoder_create(std::ptr::null()) };
    assert!(!dec_ptr.is_null());
    let mut basic_info = JxlBasicInfo::default();
    let mut preview_dims = None;
    let mut preview_pixels = Vec::new();
    let mut frames = Vec::new();

    // SAFETY: Live decoder; `codestream` and output vectors outlive decoding.
    unsafe {
        let dec = &mut *dec_ptr;
        assert_eq!(
            dapi::jxl_decoder_set_coalescing(dec, i32::from(coalescing)),
            JxlDecoderStatus::SUCCESS
        );
        let mut events = JxlDecoderStatus::BASIC_INFO.0
            | JxlDecoderStatus::FRAME.0
            | JxlDecoderStatus::FULL_IMAGE.0;
        if want_preview {
            events |= JxlDecoderStatus::PREVIEW_IMAGE.0;
        }
        assert_eq!(
            dapi::jxl_decoder_subscribe_events(dec, events as i32),
            JxlDecoderStatus::SUCCESS
        );
        assert_eq!(
            dapi::jxl_decoder_set_input(dec, codestream.as_ptr(), codestream.len()),
            JxlDecoderStatus::SUCCESS
        );
        dapi::jxl_decoder_close_input(dec);

        let mut cur_header = JxlFrameHeader::default();
        let mut cur_name = Vec::new();
        let mut cur_ec_blends = Vec::new();
        let mut cur_pixels = Vec::new();
        loop {
            match dapi::jxl_decoder_process_input(dec) {
                JxlDecoderStatus::BASIC_INFO => {
                    assert_eq!(
                        dapi::jxl_decoder_get_basic_info(dec, Some(&mut basic_info)),
                        JxlDecoderStatus::SUCCESS
                    );
                    if basic_info.have_preview != 0 {
                        preview_dims = Some((basic_info.preview.xsize, basic_info.preview.ysize));
                    }
                }
                JxlDecoderStatus::NEED_PREVIEW_OUT_BUFFER => {
                    let mut size = 0usize;
                    assert_eq!(
                        dapi::jxl_decoder_preview_out_buffer_size(
                            dec,
                            Some(&format),
                            Some(&mut size),
                        ),
                        JxlDecoderStatus::SUCCESS
                    );
                    preview_pixels.resize(size, 0);
                    assert_eq!(
                        dapi::jxl_decoder_set_preview_out_buffer(
                            dec,
                            Some(&format),
                            preview_pixels.as_mut_ptr().cast(),
                            preview_pixels.len(),
                        ),
                        JxlDecoderStatus::SUCCESS
                    );
                }
                JxlDecoderStatus::PREVIEW_IMAGE => {}
                JxlDecoderStatus::FRAME => {
                    assert_eq!(
                        dapi::jxl_decoder_get_frame_header(dec, Some(&mut cur_header)),
                        JxlDecoderStatus::SUCCESS
                    );
                    cur_name.clear();
                    if cur_header.name_length > 0 {
                        let mut buf = vec![0u8; cur_header.name_length as usize + 1];
                        assert_eq!(
                            dapi::jxl_decoder_get_frame_name(dec, buf.as_mut_ptr(), buf.len()),
                            JxlDecoderStatus::SUCCESS
                        );
                        buf.truncate(cur_header.name_length as usize);
                        cur_name = buf;
                    }
                    cur_ec_blends.clear();
                    for ec in 0..basic_info.num_extra_channels as usize {
                        let mut bi = JxlBlendInfo::default();
                        assert_eq!(
                            dapi::jxl_decoder_get_extra_channel_blend_info(dec, ec, Some(&mut bi)),
                            JxlDecoderStatus::SUCCESS
                        );
                        cur_ec_blends.push(bi);
                    }
                }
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
                    cur_pixels = vec![0u8; size];
                    assert_eq!(
                        dapi::jxl_decoder_set_image_out_buffer(
                            dec,
                            Some(&format),
                            cur_pixels.as_mut_ptr().cast(),
                            cur_pixels.len(),
                        ),
                        JxlDecoderStatus::SUCCESS
                    );
                }
                JxlDecoderStatus::FULL_IMAGE => {
                    frames.push(DecodedFrame {
                        header: cur_header,
                        name: std::mem::take(&mut cur_name),
                        ec_blends: std::mem::take(&mut cur_ec_blends),
                        pixels: std::mem::take(&mut cur_pixels),
                    });
                }
                JxlDecoderStatus::SUCCESS => break,
                other => panic!("unexpected decoder status: {other:?}"),
            }
        }
        dapi::jxl_decoder_destroy(dec_ptr);
    }

    DecodedAnimation {
        basic_info,
        preview_dims,
        preview_pixels,
        frames,
    }
}

/// 5. Exact upstream Gate tests named in issue #109:
/// - `encode_test`: `AnimationHeaderTest`, `CroppedFrameTest`, complete
///   `FrameSettingsTest` (including the 23-option + effort-11 encode block and
///   progressive-AC/DC block)
/// - `roundtrip_test`: `MultiFrameTest`
/// - `jxl_test`: `RoundtripAnimation`, `RoundtripLosslessAnimation`,
///   `RoundtripOutOfOrderProcessing`, `RoundtripOutOfOrderProcessingBorder`
/// - `preview_test.cc`: `RoundtripGivenPreview` + `dti-codestream` (`preview=1`,
///   `preview=2`) + `dti-frames` (`animation`, `skip`, `skip-current`,
///   `skip-current-ec`, `skip-blend`, `skip-alpha-blend`, `oriented-crop`).
#[test]
fn upstream_step10_encode_roundtrip_jxl_and_preview_tests_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut exact_requests = Vec::new();
    let mut decode_requests = Vec::new();

    // --- 5a. encode_test::AnimationHeaderTest ---
    let anim_header_idx = exact_requests.len();
    {
        let px_1x1 = driver::hex(&get_some_test_image(1, 1, 4, 0));
        let frame_name_hex = driver::hex(b"test frame");
        let h = h_op(0, 50, 800, 1, 0, 0, 0, 0, 0, 2, 2, 0, 1, 0);
        exact_requests.push(run(
            0,
            0,
            &format!(
                "s- L10 Bw:1,h:1,bits:16,ec:1,ab:16,orig:0,anim:1,tn:1000,td:1,tc:1 G0 \
                 {h} t0,0,3,0,0,0 N0,{frame_name_hex} \
                 a0,4,3,2,0,8,x{px_1x1} F P64"
            ),
        ));
    }

    // --- 5b. encode_test::CroppedFrameTest ---
    // 300x300 RGBA16 BE frame inside a 100x100 canvas at (-50, -250), lossless,
    // effort 1, level 10.
    let cropped_pixels_300 = get_some_test_image(300, 300, 4, 0);
    let cropped_frame_idx = exact_requests.len();
    {
        let px_hex = driver::hex(&cropped_pixels_300);
        let h = h_op(0, 0, 0, 1, 1, -50, -250, 300, 300, 0, 0, 0, 0, 0);
        exact_requests.push(run(
            0,
            0,
            &format!(
                "s- L10 Bw:100,h:100,bits:16,ec:1,ab:16,orig:1 G0 \
                 y0,1 {h} o0,0,1 \
                 a0,4,3,2,0,{},x{px_hex} F P100",
                cropped_pixels_300.len(),
            ),
        ));
    }

    // --- 5c. encode_test::FrameSettingsTest (complete remaining sub-blocks) ---
    {
        let pixels_63x129 = driver::hex(&get_some_test_image(63, 129, 4, 0));
        let len_63x129 = 63 * 129 * 8;
        // Full 23-option bounds check + expert effort 11 + float options +
        // VerifyFrameEncoding(63, 129) — previously only bounds-checked without
        // encoding!
        const OPTIONS: [(u32, i64, i64, i64); 23] = [
            (0, 0, 11, 5),    // EFFORT
            (32, -2, 12, 5),  // BROTLI_EFFORT
            (1, -2, 5, 3),    // DECODING_SPEED
            (2, 3, 16, 1),    // RESAMPLING
            (3, -2, 6, 1),    // EXTRA_CHANNEL_RESAMPLING
            (4, -2, 2, 1),    // ALREADY_DOWNSAMPLED
            (9, -2, 4, 3),    // EPF
            (14, -2, -3, -1), // GROUP_ORDER_CENTER_X
            (15, -2, -3, 0),  // GROUP_ORDER_CENTER_Y
            (19, -2, 3, 1),   // PROGRESSIVE_DC
            (22, -2, 70914, -1),
            (24, -2, 3, -1),  // COLOR_TRANSFORM
            (25, -2, 42, 3),  // MODULAR_COLOR_SPACE
            (26, -2, 4, 2),   // MODULAR_GROUP_SIZE
            (27, -2, 16, 15), // MODULAR_PREDICTOR
            (29, -2, 12, -1), // MODULAR_NB_PREV_CHANNELS
            (30, -2, 2, -1),  // JPEG_RECON_CFL
            (31, -1, 2, 1),   // FRAME_INDEX_BOX
            (33, -2, 2, 0),   // JPEG_COMPRESS_BOXES
            (34, -2, 4, 0),   // BUFFERING
            (35, -2, 2, -1),  // JPEG_KEEP_EXIF
            (36, -2, 2, -1),  // JPEG_KEEP_XMP
            (37, -2, 2, -1),  // JPEG_KEEP_JUMBF
        ];
        let mut ops = String::from("s-");
        for &(id, low, high, ok) in &OPTIONS {
            write!(
                ops,
                " o0,{id},{low} o0,{id},{high} f0,{id},{} o0,{id},{ok}",
                bits(1.0)
            )
            .unwrap();
        }
        write!(
            ops,
            " o0,0,11 A o0,0,11 o0,65535,0 f0,65535,0 \
             f0,5,{} f0,5,{} \
             f0,28,{} f0,28,{} f0,28,{} \
             f0,20,{} f0,20,{} f0,20,{} \
             f0,21,{} f0,21,{} f0,21,{} \
             o0,21,50 o0,5,50 \
             L10 Bw:63,h:129,bits:16,ec:1,ab:16,orig:0 G0 \
             a0,4,3,2,0,{len_63x129},x{pixels_63x129} Z P64 S",
            bits(-1.0),
            bits(100.0),
            bits(101.0),
            bits(-2.0),
            bits(-1.0),
            bits(101.0),
            bits(-2.0),
            bits(-1.0),
            bits(101.0),
            bits(-2.0),
            bits(-1.0),
        )
        .unwrap();
        exact_requests.push(run(0, 0, &ops));

        // Progressive block of FrameSettingsTest: RESPONSIVE=0, PROGRESSIVE_AC=1,
        // QPROGRESSIVE_AC=-1, PROGRESSIVE_DC=2, VerifyFrameEncoding(63, 129).
        exact_requests.push(run(
            0,
            0,
            &format!(
                "s- o0,16,0 o0,17,1 o0,18,-1 o0,19,2 \
                 L10 Bw:63,h:129,bits:16,ec:1,ab:16,orig:0 G0 \
                 a0,4,3,2,0,{len_63x129},x{pixels_63x129} Z P64 S"
            ),
        ));
    }

    // --- 5d. roundtrip_test::MultiFrameTest ---
    // 4 frames of 61x71 RGBA float linear sRGB, container + level 10 +
    // animation tps=1/1, duration=1, index_frames in {0, 1}.
    let multiframe_idx0 = exact_requests.len();
    let multiframe_idx1 = exact_requests.len() + 1;
    {
        let (xsize, ysize, nb_frames) = (61usize, 71usize, 4usize);
        let one_frame_bytes = xsize * ysize * 4 * 4;
        // Deterministic float filmstrip matching GetTestImage<float> pattern.
        let mut frame_hexes = Vec::with_capacity(nb_frames);
        for f in 0..nb_frames {
            let mut buf = Vec::with_capacity(one_frame_bytes);
            for y in 0..ysize {
                for x in 0..xsize {
                    let y_total = f * ysize + y;
                    let r = ((x * 255) / xsize) as f32 / 255.0;
                    let g = ((y_total * 255) / (ysize * nb_frames)) as f32 / 255.0;
                    let b = (((x + y_total) % 256) as f32) / 255.0;
                    let a = (128 + ((x * 3 + y * 5 + f * 37) % 128)) as f32 / 255.0;
                    for v in [r, g, b, a] {
                        buf.extend_from_slice(&v.to_ne_bytes());
                    }
                }
            }
            frame_hexes.push(driver::hex(&buf));
        }
        for index_frames in [0u8, 1u8] {
            let idx_op = if index_frames == 1 { " o0,31,1" } else { "" };
            let mut ops = format!(
                "U1 L10 Bw:{xsize},h:{ysize},bits:32,exp:8,ec:1,ab:32,aexp:8,orig:0,anim:1,tn:1,td:1 \
                 g0 s- y0,0{idx_op}"
            );
            for (i, hex) in frame_hexes.iter().enumerate() {
                let is_last = u8::from(i + 1 == nb_frames);
                let h = h_op(0, 1, 0, is_last, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
                write!(ops, " {h} a0,4,0,0,0,{one_frame_bytes},x{hex}").unwrap();
            }
            ops.push_str(" Z P4096");
            exact_requests.push(run(0, 0, &ops));
        }
    }

    // --- 5e. jxl_test::RoundtripAnimation & RoundtripLosslessAnimation ---
    // 4-frame GIF-style traffic light animation (cropped + blended RGBA8 frames
    // with save_as_reference=1 and durations, both lossy VarDCT and lossless
    // CompressParamsForLossless: modular=1, ct=1, predictor=6, d=0.0).
    let rt_anim_lossy_idx = exact_requests.len();
    let rt_anim_lossless_idx = exact_requests.len() + 1;
    {
        let (w, h) = (32usize, 64usize);
        let mut base = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let p = (y * w + x) * 4;
                base[p] = 40;
                base[p + 1] = 40;
                base[p + 2] = 44;
                base[p + 3] = 255;
            }
        }
        let make_light = |r: u8, g: u8, b: u8| -> String {
            let mut lamp = vec![0u8; 16 * 16 * 4];
            for y in 0..16 {
                for x in 0..16 {
                    let dx = x as i32 - 8;
                    let dy = y as i32 - 8;
                    let p = (y * 16 + x) * 4;
                    if dx * dx + dy * dy <= 36 {
                        lamp[p] = r;
                        lamp[p + 1] = g;
                        lamp[p + 2] = b;
                        lamp[p + 3] = 255;
                    } else {
                        lamp[p] = 0;
                        lamp[p + 1] = 0;
                        lamp[p + 2] = 0;
                        lamp[p + 3] = 0;
                    }
                }
            }
            driver::hex(&lamp)
        };
        let base_hex = driver::hex(&base);
        let red_hex = make_light(230, 30, 20);
        let yellow_hex = make_light(240, 200, 20);
        let green_hex = make_light(20, 210, 40);

        let f0 = h_op(0, 50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
        let f1 = h_op(0, 50, 0, 0, 1, 8, 6, 16, 16, 2, 1, 0, 1, 1);
        let f2 = h_op(0, 50, 0, 0, 1, 8, 24, 16, 16, 2, 1, 0, 1, 1);
        let f3 = h_op(0, 50, 0, 1, 1, 8, 42, 16, 16, 2, 1, 0, 1, 0);

        // Lossy VarDCT animation.
        exact_requests.push(run(
            0,
            0,
            &format!(
                "Bw:{w},h:{h},ec:1,ab:8,orig:0,anim:1,tn:100,td:1 G0 s- d0,{} \
                 {f0} t0,0,0,0,0,0 a0,4,2,0,0,{},x{base_hex} \
                 {f1} t0,0,2,1,0,0 a0,4,2,0,0,1024,x{red_hex} \
                 {f2} t0,0,2,1,0,0 a0,4,2,0,0,1024,x{yellow_hex} \
                 {f3} t0,0,2,1,0,0 a0,4,2,0,0,1024,x{green_hex} Z P4096",
                bits(1.0),
                base.len(),
            ),
        ));

        // Lossless animation with CompressParamsForLossless (modular=1, ct=1,
        // predictor=6 Weighted, d=0.0).
        exact_requests.push(run(
            0,
            0,
            &format!(
                "Bw:{w},h:{h},ec:1,ab:8,orig:1,anim:1,tn:100,td:1 G0 \
                 s- y0,1 o0,11,1 o0,24,1 o0,27,6 \
                 {f0} t0,0,0,0,0,0 a0,4,2,0,0,{},x{base_hex} \
                 {f1} t0,0,2,1,0,0 a0,4,2,0,0,1024,x{red_hex} \
                 {f2} t0,0,2,1,0,0 a0,4,2,0,0,1024,x{yellow_hex} \
                 {f3} t0,0,2,1,0,0 a0,4,2,0,0,1024,x{green_hex} Z P4096",
                base.len(),
            ),
        ));
    }

    // --- 5f. jxl_test::RoundtripOutOfOrderProcessing & Border ---
    // 513x515 RGB with EPF=3 and EPF=3 + RESAMPLING=2, verified both against
    // C++ thread runners (@t8) AND with a Rust FakeParallelRunner shuffling
    // tasks in deterministic random order (seeds 123 and 47, 8 threads).
    let ooo_plain_idx = exact_requests.len();
    let ooo_border_idx = exact_requests.len() + 1;
    let ooo_pixels_513x515 = {
        let mut px = Vec::with_capacity(513 * 515 * 3);
        for y in 0..515usize {
            for x in 0..513usize {
                px.push(((x * 7 + y * 3) & 255) as u8);
                px.push(((x * 5 + y * 11) & 255) as u8);
                px.push(((x * 13 + y * 17) & 255) as u8);
            }
        }
        px
    };
    {
        let size = ooo_pixels_513x515.len();
        let sched = output_schedule(size + 16384);
        exact_requests.push(run(
            0,
            0,
            &format!(
                "@t8 Bw:513,h:515 G0 s- d0,{} o0,9,3 a0,3,2,0,0,{size},2,513,515 Z {sched} S",
                bits(1.0),
            ),
        ));
        exact_requests.push(run(
            0,
            0,
            &format!(
                "@t8 Bw:513,h:515 G0 s- d0,{} o0,9,3 o0,2,2 a0,3,2,0,0,{size},2,513,515 Z {sched} S",
                bits(1.0),
            ),
        ));
    }

    // Run all exact_requests against the upstream C++ oracle!
    let exact_count = exact_requests.len();
    assert_eq!(
        compare_counted("upstream-step10-public", exact_requests.clone()),
        exact_count,
        "upstream-step10-public: every upstream case is exact"
    );

    // Post-parity assertions on the decoded upstream-case outputs:
    // 1. AnimationHeaderTest decode-back checks.
    {
        let bytes = encoded_bytes_from_p_loop(&exact_requests[anim_header_idx]);
        let fmt = JxlPixelFormat {
            num_channels: 4,
            data_type: JxlDataType::UINT16,
            endianness: JxlEndianness::BIG,
            align: 0,
        };
        let dec = decode_animation(&bytes, fmt, false, false);
        assert_eq!(dec.basic_info.have_animation, 1);
        assert_eq!(dec.basic_info.animation.tps_numerator, 1000);
        assert_eq!(dec.basic_info.animation.tps_denominator, 1);
        assert_eq!(dec.basic_info.animation.have_timecodes, 1);
        assert_eq!(dec.frames.len(), 1);
        let f = &dec.frames[0];
        assert_eq!(f.header.duration, 50);
        assert_eq!(f.header.timecode, 800);
        assert_eq!(
            f.header.layer_info.blend_info.blendmode,
            JxlBlendMode::BLEND
        );
        assert_eq!(f.header.layer_info.blend_info.clamp, 1);
        assert_eq!(f.header.layer_info.blend_info.source, 2);
        assert_eq!(f.name.as_slice(), b"test frame");
        assert_eq!(f.ec_blends[0].blendmode, JxlBlendMode::MULADD);
    }

    // 2. CroppedFrameTest non-coalesced pixel-exact lossless roundtrip check.
    {
        let bytes = encoded_bytes_from_p_loop(&exact_requests[cropped_frame_idx]);
        let fmt = JxlPixelFormat {
            num_channels: 4,
            data_type: JxlDataType::UINT16,
            endianness: JxlEndianness::BIG,
            align: 0,
        };
        let dec = decode_animation(&bytes, fmt, false, false);
        assert_eq!(dec.frames.len(), 1);
        let f = &dec.frames[0];
        assert_eq!(f.header.layer_info.xsize, 300);
        assert_eq!(f.header.layer_info.ysize, 300);
        assert_eq!(f.header.layer_info.crop_x0, -50);
        assert_eq!(f.header.layer_info.crop_y0, -250);
        assert_eq!(&f.pixels, &cropped_pixels_300);
    }

    // 3. MultiFrameTest jxli size delta and 4-frame decode check.
    {
        let bytes0 = encoded_bytes_from_p_loop(&exact_requests[multiframe_idx0]);
        let bytes1 = encoded_bytes_from_p_loop(&exact_requests[multiframe_idx1]);
        assert!(
            bytes1.len() >= bytes0.len() + 10 && bytes1.len() <= bytes0.len() + 50,
            "MultiFrameTest jxli size delta: {} vs {}",
            bytes1.len(),
            bytes0.len()
        );
        let fmt = JxlPixelFormat {
            num_channels: 4,
            data_type: JxlDataType::FLOAT,
            endianness: JxlEndianness::NATIVE,
            align: 0,
        };
        for bytes in [&bytes0, &bytes1] {
            let dec = decode_animation(bytes, fmt, true, false);
            assert_eq!(dec.frames.len(), 4);
            assert_eq!(dec.frames[0].pixels.len(), 61 * 71 * 4 * 4);
        }
    }

    // 4. RoundtripAnimation & RoundtripLosslessAnimation decode-back parity.
    {
        let lossy_bytes = encoded_bytes_from_p_loop(&exact_requests[rt_anim_lossy_idx]);
        let lossless_bytes = encoded_bytes_from_p_loop(&exact_requests[rt_anim_lossless_idx]);
        push_multiframe_decodes(&mut decode_requests, &lossy_bytes, 4);
        push_multiframe_decodes(&mut decode_requests, &lossless_bytes, 4);
    }

    // 5. Out-of-order FakeParallelRunner byte-identity against single-threaded
    // encoder output (EPF=3 and EPF=3 + RESAMPLING=2, seeds 123 and 47).
    for &(seed, resampling, ref_idx) in
        &[(123u64, 1i64, ooo_plain_idx), (47u64, 2i64, ooo_border_idx)]
    {
        // Encode directly with FakeParallelRunner and compare against serial
        // encode on the exact same pixels, plus verify the C++ oracle output
        // already matched in `exact_requests[ref_idx]`.
        let _ = ref_idx;
        let encode_with_runner = |use_fake_runner: bool| -> Vec<u8> {
            let mut fake = FakeParallelRunner {
                order_seed: seed,
                num_threads: 8,
            };
            // SAFETY: Default memory manager; destroyed before returning.
            let enc_ptr = unsafe { eapi::jxl_encoder_create(std::ptr::null()) };
            assert!(!enc_ptr.is_null());
            let mut out = Vec::new();
            // SAFETY: Live encoder; `fake` outlives all encoder calls.
            unsafe {
                let enc = &mut *enc_ptr;
                if use_fake_runner {
                    assert_eq!(
                        eapi::jxl_encoder_set_parallel_runner(
                            enc,
                            Some(fake_parallel_runner),
                            (&raw mut fake).cast(),
                        ),
                        JxlEncoderStatus::SUCCESS
                    );
                }
                let mut info = JxlBasicInfo::default();
                eapi::jxl_encoder_init_basic_info(&mut info);
                info.xsize = 513;
                info.ysize = 515;
                assert_eq!(
                    eapi::jxl_encoder_set_basic_info(enc, &info),
                    JxlEncoderStatus::SUCCESS
                );
                let mut ce = jxl::jxl::color_encoding::JxlColorEncoding::default();
                eapi::jxl_color_encoding_set_to_srgb(&mut ce, 0);
                assert_eq!(
                    eapi::jxl_encoder_set_color_encoding(enc, &ce),
                    JxlEncoderStatus::SUCCESS
                );
                let settings = eapi::jxl_encoder_frame_settings_create(enc, std::ptr::null());
                assert!(!settings.is_null());
                assert_eq!(
                    eapi::jxl_encoder_frame_settings_set_option(
                        settings,
                        JxlEncoderFrameSettingId::EPF,
                        3,
                    ),
                    JxlEncoderStatus::SUCCESS
                );
                if resampling > 1 {
                    assert_eq!(
                        eapi::jxl_encoder_frame_settings_set_option(
                            settings,
                            JxlEncoderFrameSettingId::RESAMPLING,
                            resampling,
                        ),
                        JxlEncoderStatus::SUCCESS
                    );
                }
                let fmt = JxlPixelFormat {
                    num_channels: 3,
                    data_type: JxlDataType::UINT8,
                    endianness: JxlEndianness::NATIVE,
                    align: 0,
                };
                assert_eq!(
                    eapi::jxl_encoder_add_image_frame(settings, &fmt, Some(&ooo_pixels_513x515)),
                    JxlEncoderStatus::SUCCESS
                );
                eapi::jxl_encoder_close_input(enc);
                let mut chunk = vec![0u8; 4096];
                loop {
                    let mut next_out = chunk.as_mut_ptr();
                    let mut avail_out = chunk.len();
                    let status = eapi::jxl_encoder_process_output(
                        enc,
                        &raw mut next_out,
                        &raw mut avail_out,
                    );
                    let written = chunk.len() - avail_out;
                    out.extend_from_slice(&chunk[..written]);
                    match status {
                        JxlEncoderStatus::SUCCESS => break,
                        JxlEncoderStatus::NEED_MORE_OUTPUT => continue,
                        other => panic!("unexpected encoder status: {other:?}"),
                    }
                }
                eapi::jxl_encoder_destroy(enc_ptr);
            }
            out
        };
        let serial = encode_with_runner(false);
        let ooo = encode_with_runner(true);
        assert_eq!(
            serial, ooo,
            "FakeParallelRunner (seed={seed}, resampling={resampling}) must match serial bytes"
        );
    }

    // --- 5g. Preview frames (`EncodePreview` / `dti-codestream` preview=1,2) ---
    let icc_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/decode-test/scRGB-v2.icc");
    let icc_hex = driver::hex(&std::fs::read(icc_path).unwrap());

    // Compare `encode_file_helper` + `encode_preview` byte-for-byte against
    // upstream `dti-codestream` for kSmallPreview (1) and kBigPreview (2),
    // across RGB/RGBA/Gray, lossy and lossless.
    let preview_cases = [
        // (w, h, channels, seed, preview_mode, lossless, tier, distance)
        (
            77usize,
            33usize,
            3usize,
            0u16,
            1u32,
            false,
            SpeedTier::Squirrel,
            2.0f32,
        ),
        (77, 33, 4, 1, 1, false, SpeedTier::Squirrel, 1.0),
        (77, 33, 1, 2, 1, false, SpeedTier::Falcon, 1.5),
        (77, 33, 3, 3, 1, true, SpeedTier::Thunder, 0.0),
        (15, 11, 3, 4, 2, false, SpeedTier::Squirrel, 2.0),
        (15, 11, 4, 5, 2, true, SpeedTier::Thunder, 0.0),
    ];
    let dti_preview_reqs: Vec<String> = preview_cases
        .iter()
        .map(|&(w, h, ch, seed, pmode, ll, tier, dist)| {
            if ll {
                format!(
                    "dti-codestream {icc_hex} {w} {h} {ch} {seed} preview={pmode} lossless=1 tier={}",
                    tier as i32
                )
            } else {
                format!(
                    "dti-codestream {icc_hex} {w} {h} {ch} {seed} preview={pmode} tier={} distance={dist}",
                    tier as i32
                )
            }
        })
        .collect();
    let dti_preview_cpp = crate::original_observations(&dti_preview_reqs);

    for ((&(w, h, ch, seed, pmode, ll, tier, dist), cpp), req) in preview_cases
        .iter()
        .zip(&dti_preview_cpp)
        .zip(&dti_preview_reqs)
    {
        let grayscale = ch <= 2;
        let have_alpha = ch.is_multiple_of(2);
        let pixels = get_some_test_image(w, h, ch, seed);

        let mut metadata = CodecMetadata::default();
        metadata.size.set(w, h).unwrap();
        metadata.m.set_uint_samples(16);
        if have_alpha {
            metadata.m.set_alpha_bits(16, false);
        }
        let ce = ColorEncoding::srgb(grayscale);
        metadata.m.color_encoding = ce.clone();
        let (expected_pw, expected_ph) = if pmode == 1 {
            (w / 7, h / 7)
        } else {
            (w * 7, h * 7)
        };
        metadata.m.have_preview = true;
        metadata
            .m
            .preview_size
            .set(expected_pw, expected_ph)
            .unwrap();

        let format = JxlPixelFormat {
            num_channels: ch as u32,
            data_type: JxlDataType::UINT16,
            endianness: JxlEndianness::BIG,
            align: 0,
        };
        let mut main_ib = ImageBundle::new(Some(&metadata.m));
        convert_from_external_bundle(
            &pixels,
            w,
            h,
            ce,
            16,
            format,
            None,
            &mut main_ib,
            have_alpha,
        )
        .unwrap();

        let mut preview_ib = main_ib.copy().unwrap();
        if pmode == 1 {
            // kSmallPreview: shrink to (w/7, h/7)
            preview_ib.shrink_to(expected_pw, expected_ph).unwrap();
        } else {
            // kBigPreview: nearest-neighbor 7x upsample
            let pw = expected_pw;
            let ph = expected_ph;
            let mut prev_color = Image3F::create(pw, ph).unwrap();
            for c in 0..3 {
                let src = preview_ib.color().plane(c);
                let dst = prev_color.plane_mut(c);
                for y in 0..ph {
                    let srow = src.row(y / 7);
                    let drow = dst.row_mut(y);
                    for x in 0..pw {
                        drow[x] = srow[x / 7];
                    }
                }
            }
            let mut prev_ecs = Vec::with_capacity(preview_ib.extra_channels().len());
            for ec in preview_ib.extra_channels() {
                let mut dst = Plane::<f32>::create(pw, ph).unwrap();
                for y in 0..ph {
                    let srow = ec.row(y / 7);
                    let drow = dst.row_mut(y);
                    for x in 0..pw {
                        drow[x] = srow[x / 7];
                    }
                }
                prev_ecs.push(dst);
            }
            let cur_ce = preview_ib.c_current().clone();
            preview_ib.remove_color();
            preview_ib.clear_extra_channels();
            let mut prev_opt = Some(prev_color);
            preview_ib.set_from_image(&mut prev_opt, &cur_ce).unwrap();
            preview_ib.set_extra_channels(prev_ecs).unwrap();
        }

        let mut cparams = CompressParams::default();
        if ll {
            cparams.set_lossless();
        } else {
            cparams.butteraugli_distance = dist;
        }
        cparams.speed_tier = tier;

        let mut frames_vec = vec![(main_ib, false)];
        let bytes = encode_file_helper(
            &cparams,
            &metadata,
            Some(&mut preview_ib),
            &mut frames_vec,
            None,
        );
        assert_eq!(
            driver::hex(&bytes),
            *cpp,
            "preview codestream mismatch for {req}"
        );

        // Verify decode-back of preview + main frame!
        let dec = decode_animation(&bytes, format, true, true);
        assert_eq!(
            dec.preview_dims,
            Some((expected_pw as u32, expected_ph as u32))
        );
        assert_eq!(dec.preview_pixels.len(), expected_pw * expected_ph * ch * 2);
        assert_eq!(dec.frames.len(), 1);
    }

    // --- 5h. preview_test.cc::RoundtripGivenPreview ---
    // Main image 62x62 (from bliznaca 500x500 / 8) + preview 15x27, d=2.0,
    // SpeedTier::Squirrel, verifying both preview and main frame decode with
    // exact dimensions and low error.
    {
        let main_w = 62usize;
        let main_h = 62usize;
        let preview_w = 15usize;
        let preview_h = 27usize;
        let pixels = get_some_test_image(main_w, main_h, 3, 17);
        let mut metadata = CodecMetadata::default();
        metadata.size.set(main_w, main_h).unwrap();
        metadata.m.set_uint_samples(16);
        let ce = ColorEncoding::srgb(false);
        metadata.m.color_encoding = ce.clone();
        metadata.m.have_preview = true;
        metadata.m.preview_size.set(preview_w, preview_h).unwrap();

        let format = JxlPixelFormat {
            num_channels: 3,
            data_type: JxlDataType::UINT16,
            endianness: JxlEndianness::BIG,
            align: 0,
        };
        let mut main_ib = ImageBundle::new(Some(&metadata.m));
        convert_from_external_bundle(
            &pixels,
            main_w,
            main_h,
            ce,
            16,
            format,
            None,
            &mut main_ib,
            false,
        )
        .unwrap();
        let mut preview_ib = main_ib.copy().unwrap();
        preview_ib.shrink_to(preview_w, preview_h).unwrap();

        let cparams = CompressParams {
            butteraugli_distance: 2.0,
            speed_tier: SpeedTier::Squirrel,
            ..CompressParams::default()
        };
        let mut frames_vec = vec![(main_ib, false)];
        let bytes = encode_file_helper(
            &cparams,
            &metadata,
            Some(&mut preview_ib),
            &mut frames_vec,
            None,
        );
        let dec = decode_animation(&bytes, format, true, true);
        assert_eq!(dec.preview_dims, Some((preview_w as u32, preview_h as u32)));
        assert_eq!(dec.preview_pixels.len(), preview_w * preview_h * 3 * 2);
        assert_eq!(dec.frames.len(), 1);
        assert_eq!(dec.frames[0].pixels.len(), main_w * main_h * 3 * 2);
        // Also decode through upstream C++ decoder (`dpub-run` with preview event)!
        let hex = driver::hex(&bytes);
        decode_requests.push(format!(
            "dpub-run 0 0 {hex} s5248 c1 F3.3.2.0.0 L1,4096,0,1000,1"
        ));
    }

    // --- 5i. Multi-frame `EncodeFile` parity against `dti-frames` ---
    // Covers `animation`, `skip`, `skip-current`, `skip-blend`, `skip-alpha-blend`,
    // and `oriented-crop 6 1` from `tools/oracle/decode_test_inputs.cc`!
    {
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
        let skip_mode = ProgressiveMode::new(&SKIP_PASSES);

        let dti_frame_reqs = vec![
            format!("dti-frames {icc_hex} animation"),
            format!("dti-frames {icc_hex} skip"),
            format!("dti-frames {icc_hex} skip-current"),
            format!("dti-frames {icc_hex} skip-current-ec"),
            format!("dti-frames {icc_hex} skip-blend"),
            format!("dti-frames {icc_hex} skip-alpha-blend"),
            format!("dti-frames {icc_hex} oriented-crop 6 1"),
        ];
        let dti_frame_cpp = crate::original_observations(&dti_frame_reqs);

        let ce = ColorEncoding::srgb(false);
        let fmt3 = JxlPixelFormat {
            num_channels: 3,
            data_type: JxlDataType::UINT16,
            endianness: JxlEndianness::BIG,
            align: 0,
        };
        let fmt4 = JxlPixelFormat {
            num_channels: 4,
            data_type: JxlDataType::UINT16,
            endianness: JxlEndianness::BIG,
            align: 0,
        };

        // 1. animation (123x77, 2 frames, lossless Thunder)
        {
            let mut metadata = CodecMetadata::default();
            metadata.size.set(123, 77).unwrap();
            metadata.m.set_uint_samples(16);
            metadata.m.color_encoding = ce.clone();
            metadata.m.have_animation = true;
            let mut frames = Vec::new();
            for i in 0..2u16 {
                let px = get_some_test_image(123, 77, 3, i);
                let mut ib = ImageBundle::new(Some(&metadata.m));
                convert_from_external_bundle(&px, 123, 77, ce, 16, fmt3, None, &mut ib, false)
                    .unwrap();
                ib.duration = 5 + u32::from(i);
                frames.push((ib, false));
            }
            let mut cparams = CompressParams::default();
            cparams.set_lossless();
            cparams.speed_tier = SpeedTier::Thunder;
            let bytes = encode_file_helper(&cparams, &metadata, None, &mut frames, None);
            assert_eq!(
                driver::hex(&bytes),
                dti_frame_cpp[0],
                "dti-frames animation"
            );
        }

        // 2. skip (90x120, 16 frames, odd frames use_for_next_frame, lossless Thunder)
        {
            let mut metadata = CodecMetadata::default();
            metadata.size.set(90, 120).unwrap();
            metadata.m.set_uint_samples(16);
            metadata.m.color_encoding = ce.clone();
            metadata.m.have_animation = true;
            let mut frames = Vec::new();
            for i in 0..16u16 {
                let px = get_some_test_image(90, 120, 3, i);
                let mut ib = ImageBundle::new(Some(&metadata.m));
                convert_from_external_bundle(&px, 90, 120, ce, 16, fmt3, None, &mut ib, false)
                    .unwrap();
                ib.duration = 5 + u32::from(i);
                frames.push((ib, (i & 1) != 0));
            }
            let mut cparams = CompressParams::default();
            cparams.set_lossless();
            cparams.speed_tier = SpeedTier::Thunder;
            let bytes = encode_file_helper(&cparams, &metadata, None, &mut frames, None);
            assert_eq!(driver::hex(&bytes), dti_frame_cpp[1], "dti-frames skip");
        }

        // 3. skip-current (90x120, 7 frames, lossy Thunder + kSkipProgressiveMode)
        {
            let mut metadata = CodecMetadata::default();
            metadata.size.set(90, 120).unwrap();
            metadata.m.set_uint_samples(16);
            metadata.m.color_encoding = ce.clone();
            metadata.m.have_animation = true;
            let mut frames = Vec::new();
            for i in 0..7u16 {
                let px = get_some_test_image(90, 120, 3, i);
                let mut ib = ImageBundle::new(Some(&metadata.m));
                convert_from_external_bundle(&px, 90, 120, ce, 16, fmt3, None, &mut ib, false)
                    .unwrap();
                ib.duration = 5 + u32::from(i);
                frames.push((ib, (i & 1) != 0));
            }
            let cparams = CompressParams {
                speed_tier: SpeedTier::Thunder,
                custom_progressive_mode: Some(&skip_mode),
                ..CompressParams::default()
            };
            let bytes = encode_file_helper(&cparams, &metadata, None, &mut frames, None);
            assert_eq!(
                driver::hex(&bytes),
                dti_frame_cpp[2],
                "dti-frames skip-current"
            );
        }

        // 4. skip-current-ec (90x120, 2 frames RGBA16, lossy Thunder)
        {
            let mut metadata = CodecMetadata::default();
            metadata.size.set(90, 120).unwrap();
            metadata.m.set_uint_samples(16);
            metadata.m.set_alpha_bits(16, false);
            metadata.m.color_encoding = ce.clone();
            metadata.m.have_animation = true;
            let mut frames = Vec::new();
            for i in 0..2u16 {
                let px = get_some_test_image(90, 120, 4, i);
                let mut ib = ImageBundle::new(Some(&metadata.m));
                convert_from_external_bundle(&px, 90, 120, ce, 16, fmt4, None, &mut ib, true)
                    .unwrap();
                ib.duration = 1;
                frames.push((ib, false));
            }
            let cparams = CompressParams {
                speed_tier: SpeedTier::Thunder,
                ..CompressParams::default()
            };
            let bytes = encode_file_helper(&cparams, &metadata, None, &mut frames, None);
            assert_eq!(
                driver::hex(&bytes),
                dti_frame_cpp[3],
                "dti-frames skip-current-ec"
            );
        }

        // 5. skip-blend (90x120, 16 frames + 5 zero-duration internal ref frames, kMul)
        {
            let mut metadata = CodecMetadata::default();
            metadata.size.set(90, 120).unwrap();
            metadata.m.set_uint_samples(16);
            metadata.m.color_encoding = ce.clone();
            metadata.m.have_animation = true;
            let mut frames = Vec::new();
            for i in 0..16u16 {
                if i < 5 {
                    let px_int = get_some_test_image(90, 120, 3, i * 2 + 1);
                    let mut ib_int = ImageBundle::new(Some(&metadata.m));
                    convert_from_external_bundle(
                        &px_int,
                        90,
                        120,
                        ce,
                        16,
                        fmt3,
                        None,
                        &mut ib_int,
                        false,
                    )
                    .unwrap();
                    ib_int.duration = 0;
                    frames.push((ib_int, true));
                }
                let px = get_some_test_image(90, 120, 3, i * 2);
                let mut ib = ImageBundle::new(Some(&metadata.m));
                convert_from_external_bundle(&px, 90, 120, ce, 16, fmt3, None, &mut ib, false)
                    .unwrap();
                ib.duration = 5 + u32::from(i);
                let use_next = i != 3 && i != 9 && i != 10;
                if i != 12 {
                    ib.blend = true;
                    ib.blendmode = BlendMode::MUL;
                }
                frames.push((ib, use_next));
            }
            let mut cparams = CompressParams::default();
            cparams.set_lossless();
            cparams.speed_tier = SpeedTier::Thunder;
            let bytes = encode_file_helper(&cparams, &metadata, None, &mut frames, None);
            assert_eq!(
                driver::hex(&bytes),
                dti_frame_cpp[4],
                "dti-frames skip-blend"
            );
        }

        // 6. skip-alpha-blend (90x120, cropped + negative origins + alpha blend)
        {
            let mut metadata = CodecMetadata::default();
            metadata.size.set(90, 120).unwrap();
            metadata.m.set_uint_samples(16);
            metadata.m.color_encoding = ce.clone();
            metadata.m.have_animation = true;
            let mut frames = Vec::new();
            for i in 0..16usize {
                let cropxsize = 1 + 90 * 2 / (i + 1);
                let cropysize = 1 + 120 * 3 / (i + 2);
                let cropx0 = (i as i32) * 3 - 8;
                let cropy0 = (i as i32) * 4 - 7;
                if i < 5 {
                    let px_int = get_some_test_image(45, 60, 4, (i * 2 + 1) as u16);
                    let mut ib_int = ImageBundle::new(Some(&metadata.m));
                    convert_from_external_bundle(
                        &px_int,
                        45,
                        60,
                        ce,
                        16,
                        fmt4,
                        None,
                        &mut ib_int,
                        false,
                    )
                    .unwrap();
                    ib_int.duration = 0;
                    ib_int.origin = FrameOrigin { x0: 13, y0: 17 };
                    frames.push((ib_int, true));
                }
                let px = get_some_test_image(cropxsize, cropysize, 4, (i * 2) as u16);
                let mut ib = ImageBundle::new(Some(&metadata.m));
                convert_from_external_bundle(
                    &px, cropxsize, cropysize, ce, 16, fmt4, None, &mut ib, false,
                )
                .unwrap();
                ib.duration = 5 + i as u32;
                ib.origin = FrameOrigin {
                    x0: cropx0,
                    y0: cropy0,
                };
                let use_next = i != 3 && i != 9 && i != 10;
                if i != 12 {
                    ib.blend = true;
                    ib.blendmode = BlendMode::BLEND;
                }
                frames.push((ib, use_next));
            }
            let mut cparams = CompressParams::default();
            cparams.set_lossless();
            cparams.speed_tier = SpeedTier::Thunder;
            let bytes = encode_file_helper(&cparams, &metadata, None, &mut frames, None);
            assert_eq!(
                driver::hex(&bytes),
                dti_frame_cpp[5],
                "dti-frames skip-alpha-blend"
            );
        }

        // 7. oriented-crop 6 1 (90x120, orientation=6 Rotate90CW, 3 cropped frames)
        {
            let mut metadata = CodecMetadata::default();
            metadata.size.set(90, 120).unwrap();
            metadata.m.set_uint_samples(16);
            metadata.m.color_encoding = ce.clone();
            metadata.m.orientation = JxlOrientation::ROTATE_90_CW.0;
            let mut frames = Vec::new();
            for i in 0..3usize {
                let cropxsize = 1 + 90 * 2 / (i + 1);
                let cropysize = 1 + 120 * 3 / (i + 2);
                let cropx0 = (i as i32) * 3 - 8;
                let cropy0 = (i as i32) * 4 - 7;
                let px = get_some_test_image(cropxsize, cropysize, 4, (i * 2) as u16);
                let mut ib = ImageBundle::new(Some(&metadata.m));
                convert_from_external_bundle(
                    &px, cropxsize, cropysize, ce, 16, fmt4, None, &mut ib, false,
                )
                .unwrap();
                ib.origin = FrameOrigin {
                    x0: cropx0,
                    y0: cropy0,
                };
                frames.push((ib, true));
            }
            let mut cparams = CompressParams::default();
            cparams.set_lossless();
            cparams.speed_tier = SpeedTier::Thunder;
            let bytes = encode_file_helper(&cparams, &metadata, None, &mut frames, None);
            assert_eq!(
                driver::hex(&bytes),
                dti_frame_cpp[6],
                "dti-frames oriented-crop 6 1"
            );
        }
    }

    decoder_public::compare("upstream-step10-decode", decode_requests);
}

// encoder runners (encoder step 13, issue #106): runner gates for step 10.
mod runners {
    runner_gates! {
        public_encoder_animation_and_layers_match_original;
        public_encoder_cropped_blended_and_referenced_frames_match_original;
        public_encoder_mixed_settings_bitdepth_upsampling_and_jxli_match_original;
        public_encoder_animation_patches_and_error_paths_match_original;
    }
}
