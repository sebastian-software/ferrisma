// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// General Modular frame encoding and patch dictionary unit & roundtrip tests
// (encoder step 5, issue #114): runs without external C++ oracles.

use jxl::jxl::base::random::Rng;
use jxl::jxl::codestream_header::JxlBasicInfo;
use jxl::jxl::color_encoding::{
    ColorSpace, JxlColorEncoding, Primaries, RenderingIntent, TransferFunction, WhitePoint,
};
use jxl::jxl::color_encoding_internal::ColorEncoding;
use jxl::jxl::dec_bit_reader::BitReader;
use jxl::jxl::dec_patch_dictionary::{
    PatchBlendMode, PatchBlending, PatchDictionary, PatchPosition, PatchReferencePosition,
    ReferenceFrame,
};
use jxl::jxl::decode::{self as dec, JxlDecoderStatus};
use jxl::jxl::enc_aux_out::LayerType;
use jxl::jxl::enc_bit_writer::BitWriter;
use jxl::jxl::enc_patch_dictionary::PatchDictionaryEncoder;
use jxl::jxl::encode::{self as enc, JxlEncoderFrameSettingId, JxlEncoderStatus};
use jxl::jxl::image::{Image3, Plane};
use jxl::jxl::image_bundle::ImageBundle;
use jxl::jxl::image_metadata::ImageMetadata;
use jxl::jxl::memory_manager_internal::MemoryManagerPtr;
use jxl::jxl::modular::encoding::enc_encoding::modular_generic_compress;
use jxl::jxl::modular::encoding::encoding::modular_generic_decompress;
use jxl::jxl::modular::modular_image::{Channel, Image};
use jxl::jxl::modular::options::{ModularOptions, Predictor};
use jxl::jxl::render_pipeline::render_pipeline_stage::{Row, RowBuffers, RowStorage};
use jxl::jxl::types::{JxlBitDepth, JxlBitDepthType, JxlDataType, JxlEndianness, JxlPixelFormat};

fn srgb_encoding(is_gray: bool, linear: bool) -> JxlColorEncoding {
    JxlColorEncoding {
        color_space: if is_gray {
            ColorSpace::GRAY
        } else {
            ColorSpace::RGB
        },
        white_point: WhitePoint::D65,
        primaries: Primaries::SRGB,
        transfer_function: if linear {
            TransferFunction::LINEAR
        } else {
            TransferFunction::SRGB
        },
        rendering_intent: RenderingIntent::RELATIVE,
        ..JxlColorEncoding::default()
    }
}

/// Upstream `PatchDictionaryTest::DecodeReplacesPreviousFrameBlendModes`
/// (`patch_dictionary_test.cc:81-116`): encodes via `PatchDictionaryEncoder`,
/// checks bit-exact bytes, decodes into a reused `PatchDictionary`, and verifies
/// frame 2 replaces frame 1's blend mode.
#[test]
fn patch_dictionary_encode_decode_replaces_previous_frame_blend_modes() {
    let metadata = ImageMetadata::default();
    let references: [ReferenceFrame; 4] = std::array::from_fn(|r| {
        let mut frame = ImageBundle::new(Some(&metadata));
        if r == 0 {
            let mut color = Image3::create(1, 1).unwrap();
            for c in 0..3 {
                color.plane_row_mut(c, 0)[0] = 1.0;
            }
            frame
                .set_from_image(&mut Some(color), ColorEncoding::srgb(false))
                .unwrap();
        }
        ReferenceFrame {
            frame: Some(Box::new(frame)),
            ib_is_in_xyb: r == 0,
        }
    });

    let mut decoded = PatchDictionary::new();
    decoded.bind_own_reference_frames();
    for (mode, expected_bytes, expected_pixel) in [
        (
            PatchBlendMode::ADD,
            [0x12u8, 0x86, 0x24, 0x03, 0x18].as_slice(),
            1.5f32,
        ),
        (
            PatchBlendMode::REPLACE,
            [0x12u8, 0x42, 0x19, 0x20].as_slice(),
            1.0f32,
        ),
    ] {
        let mut pdic = PatchDictionary::new();
        PatchDictionaryEncoder::set_positions(
            &mut pdic,
            vec![PatchPosition {
                x: 0,
                y: 0,
                ref_pos_idx: 0,
            }],
            vec![PatchReferencePosition {
                reference: 0,
                x0: 0,
                y0: 0,
                xsize: 1,
                ysize: 1,
            }],
            vec![PatchBlending {
                mode,
                alpha_channel: 0,
                clamp: false,
            }],
            1,
        );
        let mut writer = BitWriter::new();
        PatchDictionaryEncoder::encode(&pdic, &mut writer, LayerType::Dictionary, None).unwrap();
        writer.zero_pad_to_byte();
        assert_eq!(writer.get_span(), expected_bytes);

        let mut reader = BitReader::new(writer.get_span());
        let mut uses_extra_channels = false;
        decoded
            .decode(
                MemoryManagerPtr::NATIVE,
                &mut reader,
                1,
                1,
                0,
                &mut uses_extra_channels,
                &references,
            )
            .unwrap();
        reader.close().unwrap();

        let mut storage: Vec<_> = (0..3)
            .map(|_| {
                let mut p = Plane::create(1, 1).unwrap();
                p.row_mut(0)[0] = 0.5;
                p
            })
            .collect();
        let rows: Vec<_> = (0..3)
            .map(|c| Row {
                storage: RowStorage::Input,
                channel: c,
                x: 0,
                y: 0,
            })
            .collect();
        decoded
            .add_one_row(
                &rows,
                &mut RowBuffers {
                    input: &mut storage,
                    output: &mut [],
                },
                0,
                0,
                1,
                &[],
                &references,
            )
            .unwrap();
        assert_eq!(storage[0].row(0)[0], expected_pixel);
    }
}

/// Upstream `ModularTest::RoundtripExtraProperties` (`modular_test.cc:292-339`):
/// verifies `modular_generic_compress` / `modular_generic_decompress` with
/// `max_properties = 4` and `Predictor::ZERO`.
#[test]
fn modular_roundtrip_extra_properties() {
    let size = 64usize;
    let mut image = Image::create(size, size, 8, 3).unwrap();
    let mut options = ModularOptions {
        max_properties: 4,
        predictor: Predictor::ZERO,
        ..Default::default()
    };
    let mut rng = Rng::new(0);
    for y in 0..size {
        for x in 0..size {
            let v = rng.uniform_u(0, 9) as i32;
            image.channel[0].plane.row_mut(y)[x] = v;
            image.channel[2].plane.row_mut(y)[x] = v;
        }
    }
    let mut writer = BitWriter::new();
    modular_generic_compress(
        &image,
        &options,
        &mut writer,
        None,
        LayerType::ModularGlobal,
        0,
    )
    .unwrap();
    writer.zero_pad_to_byte();

    let mut decoded = Image::create(size, size, 8, image.channel.len() as i32).unwrap();
    for (i, ch) in image.channel.iter().enumerate() {
        decoded.channel[i] = Channel::create_with_shifts(ch.w, ch.h, ch.hshift, ch.vshift).unwrap();
    }
    let mut reader = BitReader::new(writer.get_span());
    modular_generic_decompress(
        &mut reader,
        &mut decoded,
        None,
        0,
        &mut options,
        true,
        None,
        None,
        None,
        false,
    )
    .unwrap();
    reader.close().unwrap();

    assert_eq!(image.channel.len(), decoded.channel.len());
    for c in 0..image.channel.len() {
        for y in 0..image.channel[c].plane.ysize() {
            assert_eq!(
                image.channel[c].plane.row(y),
                decoded.channel[c].plane.row(y),
                "mismatch in channel {c}, row {y}"
            );
        }
    }
}

fn decode_public(
    codestream: &[u8],
    format: JxlPixelFormat,
    bit_depth: Option<JxlBitDepth>,
) -> (JxlBasicInfo, Vec<u8>) {
    // SAFETY: Default memory manager and live slices for this call.
    unsafe {
        let dec_ptr = dec::jxl_decoder_create(std::ptr::null());
        assert!(!dec_ptr.is_null());
        let decoder = &mut *dec_ptr;
        assert_eq!(
            dec::jxl_decoder_subscribe_events(
                decoder,
                (JxlDecoderStatus::BASIC_INFO.0 | JxlDecoderStatus::FULL_IMAGE.0) as i32,
            ),
            JxlDecoderStatus::SUCCESS
        );
        assert_eq!(
            dec::jxl_decoder_set_input(decoder, codestream.as_ptr(), codestream.len()),
            JxlDecoderStatus::SUCCESS
        );
        dec::jxl_decoder_close_input(decoder);

        let mut basic_info = JxlBasicInfo::zeroed();
        let mut out = Vec::new();
        loop {
            match dec::jxl_decoder_process_input(decoder) {
                JxlDecoderStatus::BASIC_INFO => {
                    assert_eq!(
                        dec::jxl_decoder_get_basic_info(decoder, Some(&mut basic_info)),
                        JxlDecoderStatus::SUCCESS
                    );
                }
                JxlDecoderStatus::NEED_IMAGE_OUT_BUFFER => {
                    let mut size = 0usize;
                    assert_eq!(
                        dec::jxl_decoder_image_out_buffer_size(
                            decoder,
                            Some(&format),
                            Some(&mut size),
                        ),
                        JxlDecoderStatus::SUCCESS
                    );
                    out.resize(size, 0);
                    assert_eq!(
                        dec::jxl_decoder_set_image_out_buffer(
                            decoder,
                            Some(&format),
                            out.as_mut_ptr().cast(),
                            out.len(),
                        ),
                        JxlDecoderStatus::SUCCESS
                    );
                    if let Some(bd) = bit_depth {
                        assert_eq!(
                            dec::jxl_decoder_set_image_out_bit_depth(decoder, Some(&bd)),
                            JxlDecoderStatus::SUCCESS
                        );
                    }
                }
                JxlDecoderStatus::FULL_IMAGE => {}
                JxlDecoderStatus::SUCCESS => break,
                other => panic!("unexpected decoder status: {other:?}"),
            }
        }
        dec::jxl_decoder_destroy(dec_ptr);
        (basic_info, out)
    }
}

#[expect(clippy::too_many_arguments, reason = "Public encoder test helper")]
fn encode_public(
    info: &JxlBasicInfo,
    color: &JxlColorEncoding,
    level: Option<i32>,
    expert: bool,
    lossless: bool,
    distance: Option<f32>,
    options: &[(JxlEncoderFrameSettingId, i64)],
    frame_bit_depth: Option<JxlBitDepth>,
    format: &JxlPixelFormat,
    pixels: &[u8],
) -> Vec<u8> {
    // SAFETY: Default memory manager and valid slices for this call.
    unsafe {
        let enc_ptr = enc::jxl_encoder_create(std::ptr::null());
        assert!(!enc_ptr.is_null());
        let encoder = &mut *enc_ptr;
        if expert {
            enc::jxl_encoder_allow_expert_options(encoder);
        }
        if let Some(lvl) = level {
            assert_eq!(
                enc::jxl_encoder_set_codestream_level(encoder, lvl),
                JxlEncoderStatus::SUCCESS
            );
        }
        assert_eq!(
            enc::jxl_encoder_set_basic_info(encoder, info),
            JxlEncoderStatus::SUCCESS
        );
        assert_eq!(
            enc::jxl_encoder_set_color_encoding(encoder, color),
            JxlEncoderStatus::SUCCESS
        );
        let fs_ptr = enc::jxl_encoder_frame_settings_create(encoder, std::ptr::null());
        assert!(!fs_ptr.is_null());
        let fs = &mut *fs_ptr;
        if lossless {
            assert_eq!(
                enc::jxl_encoder_set_frame_lossless(fs, 1),
                JxlEncoderStatus::SUCCESS
            );
        }
        if let Some(d) = distance {
            assert_eq!(
                enc::jxl_encoder_set_frame_distance(fs, d),
                JxlEncoderStatus::SUCCESS
            );
        }
        for &(id, val) in options {
            assert_eq!(
                enc::jxl_encoder_frame_settings_set_option(fs, id, val),
                JxlEncoderStatus::SUCCESS
            );
        }
        if let Some(bd) = frame_bit_depth {
            assert_eq!(
                enc::jxl_encoder_set_frame_bit_depth(fs, &bd),
                JxlEncoderStatus::SUCCESS
            );
        }
        assert_eq!(
            enc::jxl_encoder_add_image_frame(fs, format, Some(pixels)),
            JxlEncoderStatus::SUCCESS
        );
        enc::jxl_encoder_close_input(encoder);

        let mut out = Vec::new();
        let mut buf = vec![0u8; 65536];
        loop {
            let mut next = buf.as_mut_ptr();
            let mut avail = buf.len();
            let status = enc::jxl_encoder_process_output(encoder, &mut next, &mut avail);
            let written = buf.len() - avail;
            out.extend_from_slice(&buf[..written]);
            match status {
                JxlEncoderStatus::NEED_MORE_OUTPUT => continue,
                JxlEncoderStatus::SUCCESS => break,
                other => panic!("unexpected encoder status: {other:?}"),
            }
        }
        enc::jxl_encoder_destroy(enc_ptr);
        out
    }
}

/// Upstream `ModularTest::RoundtripLosslessCustomFloat` (`modular_test.cc:444-487`):
/// 18-bit 6-exp linear RGB float lossless roundtrip through the public API.
#[test]
fn modular_roundtrip_lossless_custom_float_18bit_6exp() {
    let (w, h) = (64usize, 48usize);
    let mut info = JxlBasicInfo::zeroed();
    enc::jxl_encoder_init_basic_info(&mut info);
    info.xsize = w as u32;
    info.ysize = h as u32;
    info.bits_per_sample = 18;
    info.exponent_bits_per_sample = 6;
    info.uses_original_profile = 1;
    let color = srgb_encoding(false, true);

    let factor = 1.0f32 / (1u32 << 14) as f32;
    let mut floats = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            for _ in 0..3 {
                floats.push(factor * (x ^ y) as f32);
            }
        }
    }
    let bytes: Vec<u8> = floats.iter().flat_map(|v| v.to_ne_bytes()).collect();
    let fmt = JxlPixelFormat {
        num_channels: 3,
        data_type: JxlDataType::FLOAT,
        endianness: JxlEndianness::NATIVE,
        align: 0,
    };
    let jxl = encode_public(
        &info,
        &color,
        Some(10),
        false,
        true,
        None,
        &[
            (JxlEncoderFrameSettingId::EFFORT, 2),
            (JxlEncoderFrameSettingId::MODULAR_PREDICTOR, 0),
            (JxlEncoderFrameSettingId::DECODING_SPEED, 2),
        ],
        None,
        &fmt,
        &bytes,
    );
    let (_, decoded) = decode_public(&jxl, fmt, None);
    assert_eq!(decoded, bytes);
}

/// End-to-end public encode + decode roundtrip for lossless Modular across
/// efforts 2–11 (including Glacier & TectonicPlate), custom bit depths (3..=16),
/// responsive Squeeze, and `RoundtripSmallPatches` (256x256 RGB linear sRGB).
#[test]
fn modular_and_patches_public_roundtrip() {
    // 1. Lossless efforts 2..=11 exact pixel roundtrip (8x8 for e10/e11 in debug builds).
    let make_rgb = |w: usize, h: usize| -> Vec<u8> {
        let mut out = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                out.push(((x * 13 + y * 7) % 256) as u8);
                out.push(((x * 5 + y * 19) % 256) as u8);
                out.push((((x ^ y) * 11) % 256) as u8);
            }
        }
        out
    };
    let (w, h) = (16usize, 16usize);
    let rgb16 = make_rgb(w, h);
    let rgb8 = make_rgb(8, 8);
    let mut info = JxlBasicInfo::zeroed();
    enc::jxl_encoder_init_basic_info(&mut info);
    info.xsize = w as u32;
    info.ysize = h as u32;
    info.uses_original_profile = 1;
    let color = srgb_encoding(false, false);
    let fmt = JxlPixelFormat {
        num_channels: 3,
        data_type: JxlDataType::UINT8,
        endianness: JxlEndianness::NATIVE,
        align: 0,
    };
    for effort in 2..=11 {
        let (mut e_info, pixels) = if effort >= 10 {
            let mut small = info;
            small.xsize = 8;
            small.ysize = 8;
            (small, rgb8.as_slice())
        } else {
            (info, rgb16.as_slice())
        };
        e_info.uses_original_profile = 1;
        let jxl = encode_public(
            &e_info,
            &color,
            None,
            effort >= 10,
            true,
            None,
            &[
                (JxlEncoderFrameSettingId::EFFORT, effort),
                (
                    JxlEncoderFrameSettingId::RESPONSIVE,
                    i64::from(effort % 2 == 1),
                ),
            ],
            None,
            &fmt,
            pixels,
        );
        let (_, decoded) = decode_public(&jxl, fmt, None);
        assert_eq!(
            decoded, pixels,
            "lossless roundtrip failed at effort {effort}"
        );
    }

    // 2. Custom bit depths 3..=16 lossless exact pixel roundtrip with FROM_CODESTREAM.
    for bitdepth in [3u32, 7, 10, 12, 15, 16] {
        let mut bd_info = info;
        bd_info.bits_per_sample = bitdepth;
        let data_type = if bitdepth <= 8 {
            JxlDataType::UINT8
        } else {
            JxlDataType::UINT16
        };
        let bd_fmt = JxlPixelFormat {
            num_channels: 3,
            data_type,
            endianness: JxlEndianness::LITTLE,
            align: 0,
        };
        let mask = (1u32 << bitdepth) - 1;
        let mut pixels = Vec::new();
        for y in 0..h {
            for x in 0..w {
                for c in 0..3 {
                    let v = ((x * 31 + y * 47 + c * 97) as u32) & mask;
                    if bitdepth <= 8 {
                        pixels.push(v as u8);
                    } else {
                        pixels.extend_from_slice(&(v as u16).to_le_bytes());
                    }
                }
            }
        }
        let codestream_bd = JxlBitDepth {
            depth_type: JxlBitDepthType::FROM_CODESTREAM,
            bits_per_sample: 0,
            exponent_bits_per_sample: 0,
        };
        let jxl = encode_public(
            &bd_info,
            &color,
            (bitdepth > 12).then_some(10),
            false,
            true,
            None,
            &[(JxlEncoderFrameSettingId::EFFORT, 7)],
            Some(codestream_bd),
            &bd_fmt,
            &pixels,
        );
        let (_, decoded) = decode_public(&jxl, bd_fmt, Some(codestream_bd));
        assert_eq!(decoded, pixels, "custom {bitdepth}-bit roundtrip failed");
    }

    // 3. RoundtripSmallPatches (256x256 RGB linear sRGB, e7, d = 0.1).
    let mut patch_info = JxlBasicInfo::zeroed();
    enc::jxl_encoder_init_basic_info(&mut patch_info);
    patch_info.xsize = 256;
    patch_info.ysize = 256;
    let lin_color = srgb_encoding(false, true);
    let mut patch_rgb = vec![0u8; 256 * 256 * 3];
    for y in 0..256 {
        for x in 0..256 {
            if x % 4 == 0 && (y / 32) % 4 == 0 {
                patch_rgb[(y * 256 + x) * 3 + 1] = 127;
            }
        }
    }
    let jxl_patches = encode_public(
        &patch_info,
        &lin_color,
        None,
        false,
        false,
        Some(0.1),
        &[(JxlEncoderFrameSettingId::EFFORT, 7)],
        None,
        &fmt,
        &patch_rgb,
    );
    let jxl_no_patches = encode_public(
        &patch_info,
        &lin_color,
        None,
        false,
        false,
        Some(0.1),
        &[
            (JxlEncoderFrameSettingId::EFFORT, 7),
            (JxlEncoderFrameSettingId::PATCHES, 0),
        ],
        None,
        &fmt,
        &patch_rgb,
    );
    assert!(
        jxl_patches.len() < jxl_no_patches.len(),
        "expected patches ({}) to beat patches-off ({})",
        jxl_patches.len(),
        jxl_no_patches.len()
    );
    let (dec_info, dec_pixels) = decode_public(&jxl_patches, fmt, None);
    assert_eq!((dec_info.xsize, dec_info.ysize), (256, 256));
    assert_eq!(dec_pixels.len(), patch_rgb.len());
    let max_err = patch_rgb
        .iter()
        .zip(&dec_pixels)
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap();
    assert!(
        max_err <= 4,
        "patch roundtrip max error too high: {max_err}"
    );
}
