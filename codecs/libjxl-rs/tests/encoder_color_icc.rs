// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Encoder step 6 (issue #113) unit and roundtrip tests: ICC serialization
//! (`enc_icc_codec`), `ImageBundle` color transforms (`enc_image_bundle`),
//! `ToXYB` CMS branch & `RgbToYcbcr` (`enc_xyb`), non-sRGB enum encodings,
//! PQ/HLG intensity targets, ICC/CMYK encoding in XYB and original-profile
//! modes, and the public `JxlEncoderSetCms` callback contract (caller-owned
//! buffers and thread indices).

use jxl::jxl::base::rect::Rect;
use jxl::jxl::cms::jxl_cms::get_default_cms;
use jxl::jxl::cms_interface::{JxlCmsInterface, JxlColorProfile};
use jxl::jxl::codestream_header::{JxlBasicInfo, JxlExtraChannelInfo, JxlExtraChannelType};
use jxl::jxl::color_encoding::{
    ColorSpace, JxlColorEncoding, Primaries, RenderingIntent, TransferFunction, WhitePoint,
};
use jxl::jxl::color_encoding_internal::ColorEncoding;
use jxl::jxl::dec_bit_reader::BitReader;
use jxl::jxl::decode::{self as dec, JxlColorProfileTarget, JxlDecoderStatus};
use jxl::jxl::enc_aux_out::LayerType;
use jxl::jxl::enc_bit_writer::BitWriter;
use jxl::jxl::enc_icc_codec::{predict_icc, unshuffle, write_icc};
use jxl::jxl::enc_image_bundle::{
    apply_color_transform, apply_color_transform_in_place, transform_if_needed,
};
use jxl::jxl::enc_xyb::{rgb_to_ycbcr, rgb_to_ycbcr_in_place, to_xyb_with_cms};
use jxl::jxl::encode::{self as enc, JxlEncoderStatus};
use jxl::jxl::icc_codec::{ICCReader, shuffle, unpredict_icc};
use jxl::jxl::image::{Image3F, ImageF};
use jxl::jxl::image_bundle::ImageBundle;
use jxl::jxl::image_metadata::{ExtraChannel, ExtraChannelInfo, ImageMetadata};
use jxl::jxl::memory_manager_internal::MemoryManagerPtr;
use jxl::jxl::padded_bytes::PaddedBytes;
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
use jxl::threads::thread_parallel_runner::{
    jxl_thread_parallel_runner, jxl_thread_parallel_runner_create,
    jxl_thread_parallel_runner_destroy,
};
use std::ffi::{c_int, c_void};
use std::path::PathBuf;
use std::sync::Mutex;

fn data_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(rel)
}

fn read_icc_fixture(rel: &str) -> Vec<u8> {
    std::fs::read(data_path(rel)).expect("ICC test fixture must exist")
}

/// `kEncodedTestProfile` from upstream `roundtrip_test.cc`.
const ENCODED_TEST_PROFILE: &[u8] = &[
    0x1f, 0x8b, 0x01, 0x13, 0x10, 0x00, 0x00, 0x00, 0x20, 0x4c, 0xcc, 0x03, 0xe7, 0xa0, 0xa5, 0xa2,
    0x90, 0xa4, 0x27, 0xe8, 0x79, 0x1d, 0xe3, 0x26, 0x57, 0x54, 0xef, 0x00, 0xe8, 0x97, 0x02, 0xce,
    0xa1, 0xd7, 0x85, 0x16, 0xb4, 0x29, 0x94, 0x58, 0xf2, 0x56, 0xc0, 0x76, 0xea, 0x23, 0xec, 0x7c,
    0x73, 0x51, 0x41, 0x40, 0x23, 0x21, 0x95, 0x04, 0x75, 0x12, 0xc9, 0xcc, 0x16, 0xbd, 0xb6, 0x99,
    0xad, 0xf8, 0x75, 0x35, 0xb6, 0x42, 0xae, 0xae, 0xae, 0x86, 0x56, 0xf8, 0xcc, 0x16, 0x30, 0xb3,
    0x45, 0xad, 0x0d, 0x40, 0xd6, 0xd1, 0xd6, 0x99, 0x40, 0xbe, 0xe2, 0xdc, 0x31, 0x07, 0xa6, 0xb9,
    0x27, 0x92, 0x38, 0x00, 0x03, 0x5e, 0x2c, 0xbe, 0xe6, 0xfb, 0x19, 0xbf, 0xf3, 0x6d, 0xbc, 0x4d,
    0x64, 0xe5, 0xba, 0x76, 0xde, 0x31, 0x65, 0x66, 0x14, 0xa6, 0x3a, 0xc5, 0x8f, 0xb1, 0xb4, 0xba,
    0x1f, 0xb1, 0xb8, 0xd4, 0x75, 0xba, 0x18, 0x86, 0x95, 0x3c, 0x26, 0xf6, 0x25, 0x62, 0x53, 0xfd,
    0x9c, 0x94, 0x76, 0xf6, 0x95, 0x2c, 0xb1, 0xfd, 0xdc, 0xc0, 0xe4, 0x3f, 0xb3, 0xff, 0x67, 0xde,
    0xd5, 0x94, 0xcc, 0xb0, 0x83, 0x2f, 0x28, 0x93, 0x92, 0x03, 0xa1, 0x41, 0x64, 0x60, 0x62, 0x70,
    0x80, 0x87, 0xaf, 0xe7, 0x60, 0x4a, 0x20, 0x23, 0xb3, 0x11, 0x07, 0x38, 0x38, 0xd4, 0x0a, 0x66,
    0xb5, 0x93, 0x41, 0x90, 0x19, 0x17, 0x18, 0x60, 0xa5, 0x0b, 0x7a, 0x24, 0xaa, 0x20, 0x81, 0xac,
    0xa9, 0xa1, 0x70, 0xa6, 0x12, 0x8a, 0x4a, 0xa3, 0xa0, 0xf9, 0x9a, 0x97, 0xe7, 0xa8, 0xac, 0x08,
    0xa8, 0xc4, 0x2a, 0x86, 0xa7, 0x69, 0x1e, 0x67, 0xe6, 0xbe, 0xa4, 0xd3, 0xff, 0x91, 0x61, 0xf6,
    0x8a, 0xe6, 0xb5, 0xb3, 0x61, 0x9f, 0x19, 0x17, 0x98, 0x27, 0x6b, 0xe9, 0x08, 0x98, 0xe1, 0x21,
    0x4a, 0x09, 0xb5, 0xd7, 0xca, 0xfa, 0x94, 0xd0, 0x69, 0x1a, 0xeb, 0x52, 0x01, 0x4e, 0xf5, 0xf6,
    0xdf, 0x7f, 0xe7, 0x29, 0x70, 0xee, 0x04, 0xda, 0x2f, 0xa4, 0xff, 0xfe, 0xbb, 0x6f, 0xa8, 0xff,
    0xfe, 0xdb, 0xaf, 0x08, 0xf6, 0x72, 0xa1, 0x40, 0x5d, 0xf0, 0x2d, 0x08, 0x82, 0x5b, 0x87, 0xbd,
    0x10, 0x08, 0xe9, 0x07, 0xee, 0x4b, 0x80, 0xda, 0x4a, 0x04, 0xc5, 0x5e, 0xa0, 0xb7, 0x1e, 0x60,
    0xb0, 0x59, 0x76, 0x60, 0x0b, 0x2e, 0x19, 0x8a, 0x2e, 0x1c, 0xe6, 0x06, 0x20, 0xb8, 0x64, 0x18,
    0x2a, 0xcf, 0x51, 0x94, 0xd4, 0xee, 0xc3, 0xfe, 0x39, 0x74, 0xd4, 0x2b, 0x48, 0xc9, 0x83, 0x4c,
    0x9b, 0xd0, 0x4c, 0x35, 0x10, 0xe3, 0x09, 0xf7, 0x72, 0xf0, 0x7a, 0x0e, 0xbf, 0x7d, 0x36, 0x2e,
    0x19, 0x7e, 0x3f, 0x0c, 0xf7, 0x93, 0xe7, 0xf4, 0x1d, 0x32, 0xc6, 0xb0, 0x89, 0xad, 0xe0, 0x28,
    0xc1, 0xa7, 0x59, 0xe3, 0x00,
];

fn encode_process_all(encoder: &mut enc::JxlEncoder) -> Vec<u8> {
    let mut out = vec![0u8; 256];
    let mut written = 0usize;
    loop {
        if written == out.len() {
            out.resize(out.len() * 2, 0);
        }
        let mut next = out[written..].as_mut_ptr();
        let mut avail = out.len() - written;
        // SAFETY: `next` points to `avail` writable bytes inside `out`.
        let status = unsafe { enc::jxl_encoder_process_output(encoder, &mut next, &mut avail) };
        written = out.len() - avail;
        match status {
            JxlEncoderStatus::SUCCESS => {
                out.truncate(written);
                return out;
            }
            JxlEncoderStatus::NEED_MORE_OUTPUT => {}
            other => panic!("unexpected encoder status {other:?}"),
        }
    }
}

fn read_icc(reader: &mut BitReader<'_>, icc: &mut PaddedBytes) {
    let mut icc_reader = ICCReader::new();
    icc_reader.init(reader).unwrap();
    icc_reader.process(reader, icc).unwrap();
}

fn decode_basic_and_icc(
    codestream: &[u8],
    format: JxlPixelFormat,
) -> (JxlBasicInfo, Vec<u8>, Vec<u8>) {
    // SAFETY: Default memory manager.
    let dec_ptr = unsafe { dec::jxl_decoder_create(std::ptr::null()) };
    assert!(!dec_ptr.is_null());
    // SAFETY: Live decoder for this function's duration.
    let decoder = unsafe { &mut *dec_ptr };
    assert_eq!(
        dec::jxl_decoder_subscribe_events(
            decoder,
            (JxlDecoderStatus::BASIC_INFO.0
                | JxlDecoderStatus::COLOR_ENCODING.0
                | JxlDecoderStatus::FULL_IMAGE.0) as i32,
        ),
        JxlDecoderStatus::SUCCESS
    );
    // SAFETY: `codestream` stays alive until decoding completes below.
    assert_eq!(
        unsafe { dec::jxl_decoder_set_input(decoder, codestream.as_ptr(), codestream.len()) },
        JxlDecoderStatus::SUCCESS
    );
    dec::jxl_decoder_close_input(decoder);

    let mut info = JxlBasicInfo::zeroed();
    let mut icc = Vec::new();
    let mut pixels = Vec::new();
    loop {
        // SAFETY: Valid input and output buffers for this decoder.
        match unsafe { dec::jxl_decoder_process_input(decoder) } {
            JxlDecoderStatus::BASIC_INFO => {
                assert_eq!(
                    dec::jxl_decoder_get_basic_info(decoder, Some(&mut info)),
                    JxlDecoderStatus::SUCCESS
                );
            }
            JxlDecoderStatus::COLOR_ENCODING => {
                let mut size = 0usize;
                if dec::jxl_decoder_get_icc_profile_size(
                    decoder,
                    JxlColorProfileTarget::ORIGINAL,
                    Some(&mut size),
                ) == JxlDecoderStatus::SUCCESS
                {
                    icc.resize(size, 0);
                    // SAFETY: `icc` has `size` writable bytes.
                    assert_eq!(
                        unsafe {
                            dec::jxl_decoder_get_color_as_icc_profile(
                                decoder,
                                JxlColorProfileTarget::ORIGINAL,
                                icc.as_mut_ptr(),
                                icc.len(),
                            )
                        },
                        JxlDecoderStatus::SUCCESS
                    );
                }
            }
            JxlDecoderStatus::NEED_IMAGE_OUT_BUFFER => {
                let mut size = 0usize;
                assert_eq!(
                    dec::jxl_decoder_image_out_buffer_size(decoder, Some(&format), Some(&mut size)),
                    JxlDecoderStatus::SUCCESS
                );
                pixels.resize(size, 0);
                // SAFETY: `pixels` stays alive until decoding completes below.
                assert_eq!(
                    unsafe {
                        dec::jxl_decoder_set_image_out_buffer(
                            decoder,
                            Some(&format),
                            pixels.as_mut_ptr().cast(),
                            pixels.len(),
                        )
                    },
                    JxlDecoderStatus::SUCCESS
                );
            }
            JxlDecoderStatus::FULL_IMAGE => {}
            JxlDecoderStatus::SUCCESS => break,
            other => panic!("unexpected decoder status {other:?}"),
        }
    }
    // SAFETY: Matching destroy for `jxl_decoder_create`.
    unsafe { dec::jxl_decoder_destroy(dec_ptr) };
    (info, icc, pixels)
}

fn gradient_u8(xsize: usize, ysize: usize, channels: usize) -> Vec<u8> {
    let mut buf = Vec::with_capacity(xsize * ysize * channels);
    for y in 0..ysize {
        for x in 0..xsize {
            for c in 0..channels {
                let v = match c % 4 {
                    0 => ((y * 255) / ysize.max(1)) as u8,
                    1 => ((x * 255) / xsize.max(1)) as u8,
                    2 => (((x + y) * 255) / (xsize + ysize).max(1)) as u8,
                    _ => (((x * y) * 255) / (xsize * ysize).max(1)) as u8,
                };
                buf.push(v);
            }
        }
    }
    buf
}

#[test]
fn enc_icc_codec_unshuffle_predict_and_write_roundtrip() {
    for width in [1usize, 2, 3, 4, 8] {
        for len in 0..=40 {
            let orig: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let mut buf = orig.clone();
            unshuffle(MemoryManagerPtr::NATIVE, &mut buf, width).unwrap();
            shuffle(MemoryManagerPtr::NATIVE, &mut buf, width).unwrap();
            assert_eq!(buf, orig, "unshuffle/shuffle roundtrip w={width} len={len}");
        }
    }

    // Empty ICC is rejected by WriteICC.
    let mut writer = BitWriter::new();
    assert!(write_icc(&[], &mut writer, LayerType::Header, None).is_err());

    let mut profiles: Vec<Vec<u8>> = vec![
        b"a".to_vec(),
        b"ab".to_vec(),
        vec![0u8; 128],
        ColorEncoding::srgb(false).icc().to_vec(),
        ColorEncoding::srgb(true).icc().to_vec(),
        read_icc_fixture("decode-test/scRGB-v2.icc"),
        read_icc_fixture("encoder-color/CGATS001Compat-v2-micro.icc"),
        read_icc_fixture("encoder-color/DisplayP3-v4.icc"),
        read_icc_fixture("encoder-color/ProPhoto-v4.icc"),
        read_icc_fixture("encoder-color/Rec2020-v4.icc"),
        read_icc_fixture("encoder-color/sGrey-v4.icc"),
        read_icc_fixture("encoder-color/sRGB-D2700.icc"),
    ];
    // Large >16384 profile triggers LZ77b3w3f path in WriteICC.
    let mut large = read_icc_fixture("encoder-color/sRGB-D2700.icc");
    while large.len() < 18_000 {
        let copy = large.clone();
        large.extend_from_slice(&copy);
    }
    profiles.push(large);

    for profile in &profiles {
        let mut predicted = PaddedBytes::default();
        predict_icc(profile, &mut predicted).unwrap();
        let mut restored = PaddedBytes::default();
        unpredict_icc(predicted.as_slice(), &mut restored).unwrap();
        assert_eq!(restored.as_slice(), profile.as_slice());

        let mut writer = BitWriter::new();
        write_icc(profile, &mut writer, LayerType::Header, None).unwrap();
        writer
            .with_max_bits(
                8,
                LayerType::Header,
                None,
                |w, _| {
                    w.zero_pad_to_byte();
                    Ok(())
                },
                false,
            )
            .unwrap();
        let mut reader = BitReader::new(writer.get_span());
        let mut decoded = PaddedBytes::default();
        read_icc(&mut reader, &mut decoded);
        reader.close().unwrap();
        assert_eq!(decoded.as_slice(), profile.as_slice());
    }
}

#[test]
fn enc_image_bundle_and_xyb_transforms_work_for_hdr_icc_and_cmyk() {
    let cms = get_default_cms();
    let (w, h) = (17usize, 13usize);
    let mut img = Image3F::create(w, h).unwrap();
    for y in 0..h {
        for x in 0..w {
            img.plane_row_mut(0, y)[x] = x as f32 / w as f32;
            img.plane_row_mut(1, y)[x] = y as f32 / h as f32;
            img.plane_row_mut(2, y)[x] = (x + y) as f32 / (w + h) as f32;
        }
    }

    // RgbToYcbcr out-of-place vs in-place must be bit-identical.
    let mut y_out = ImageF::create(w, h).unwrap();
    let mut cb_out = ImageF::create(w, h).unwrap();
    let mut cr_out = ImageF::create(w, h).unwrap();
    rgb_to_ycbcr(
        img.plane(0),
        img.plane(1),
        img.plane(2),
        &mut y_out,
        &mut cb_out,
        &mut cr_out,
        None,
    )
    .unwrap();
    let mut ycbcr_in_place = Image3F::create(w, h).unwrap();
    for c in 0..3 {
        for y in 0..h {
            ycbcr_in_place.plane_row_mut(c, y)[..w].copy_from_slice(&img.plane_row(c, y)[..w]);
        }
    }
    rgb_to_ycbcr_in_place(&mut ycbcr_in_place, None).unwrap();
    for y in 0..h {
        for x in 0..w {
            assert_eq!(
                y_out.row(y)[x].to_bits(),
                ycbcr_in_place.plane_row(0, y)[x].to_bits()
            );
            assert_eq!(
                cb_out.row(y)[x].to_bits(),
                ycbcr_in_place.plane_row(1, y)[x].to_bits()
            );
            assert_eq!(
                cr_out.row(y)[x].to_bits(),
                ycbcr_in_place.plane_row(2, y)[x].to_bits()
            );
        }
    }

    // Display P3 -> Linear sRGB via ApplyColorTransform (out-of-place == in-place).
    let mut p3 = ColorEncoding::default();
    p3.from_external(&JxlColorEncoding {
        color_space: ColorSpace::RGB,
        white_point: WhitePoint::D65,
        primaries: Primaries::P3,
        transfer_function: TransferFunction::SRGB,
        rendering_intent: RenderingIntent::RELATIVE,
        ..JxlColorEncoding::default()
    })
    .unwrap();
    let linear_srgb = ColorEncoding::linear_srgb(false);
    let mut out = Image3F::default();
    // SAFETY: Default CMS is static and satisfies cms_interface.h.
    unsafe {
        apply_color_transform(
            &p3,
            255.0,
            &img,
            None,
            Rect::new(0, 0, w, h),
            linear_srgb,
            cms,
            None,
            &mut out,
        )
    }
    .unwrap();
    let mut in_place = Image3F::create(w, h).unwrap();
    for c in 0..3 {
        for y in 0..h {
            in_place.plane_row_mut(c, y)[..w].copy_from_slice(&img.plane_row(c, y)[..w]);
        }
    }
    // SAFETY: Default CMS.
    unsafe {
        apply_color_transform_in_place(
            &p3,
            255.0,
            &mut in_place,
            None,
            Rect::new(0, 0, w, h),
            linear_srgb,
            cms,
            None,
        )
    }
    .unwrap();
    for c in 0..3 {
        for y in 0..h {
            for x in 0..w {
                assert_eq!(
                    out.plane_row(c, y)[x].to_bits(),
                    in_place.plane_row(c, y)[x].to_bits()
                );
            }
        }
    }

    // ImageBundle::TransformTo and TransformIfNeeded (including CMYK black channel).
    let mut meta = ImageMetadata::default();
    let mut cmyk_icc = read_icc_fixture("encoder-color/CGATS001Compat-v2-micro.icc");
    // SAFETY: Default CMS.
    unsafe { meta.color_encoding.set_icc(&mut cmyk_icc, Some(cms)) }.unwrap();
    assert!(meta.color_encoding.is_cmyk());
    meta.num_extra_channels = 1;
    meta.extra_channel_info = vec![ExtraChannelInfo {
        channel_type: ExtraChannel::BLACK,
        ..ExtraChannelInfo::default()
    }];
    let mut bundle = ImageBundle::new(Some(&meta));
    let mut opt_img = Some(img);
    bundle
        .set_from_image(&mut opt_img, &meta.color_encoding)
        .unwrap();
    let mut black = ImageF::create(w, h).unwrap();
    for y in 0..h {
        for x in 0..w {
            black.row_mut(y)[x] = 0.85;
        }
    }
    bundle.set_extra_channels(vec![black]).unwrap();
    assert!(bundle.has_black());
    let mut store = ImageBundle::new(Some(&meta));
    // SAFETY: Default CMS.
    let transformed =
        unsafe { transform_if_needed(&bundle, linear_srgb, cms, None, &mut store) }.unwrap();
    assert!(transformed.c_current().same_color_encoding(linear_srgb));
    assert!(transformed.has_extra_channels());

    // ToXYB CMS branch with linear output on CMYK + black plane.
    let mut xyb_img = Image3F::create(w, h).unwrap();
    for c in 0..3 {
        for y in 0..h {
            xyb_img.plane_row_mut(c, y)[..w].copy_from_slice(&bundle.color().plane_row(c, y)[..w]);
        }
    }
    let mut lin = Image3F::create(w, h).unwrap();
    // SAFETY: Default CMS.
    unsafe {
        to_xyb_with_cms(
            &meta.color_encoding,
            255.0,
            bundle.black(),
            None,
            &mut xyb_img,
            cms,
            Some(&mut lin),
        )
    }
    .unwrap();
    for c in 0..3 {
        for y in 0..h {
            for x in 0..w {
                assert!(xyb_img.plane_row(c, y)[x].is_finite());
                assert_eq!(
                    lin.plane_row(c, y)[x].to_bits(),
                    transformed.color().plane_row(c, y)[x].to_bits()
                );
            }
        }
    }
}

#[test]
fn public_encoder_hdr_profiles_cmyk_and_icc_roundtrip() {
    let cases: &[(&str, JxlColorEncoding, f32, bool)] = &[
        (
            "DisplayP3",
            JxlColorEncoding {
                color_space: ColorSpace::RGB,
                white_point: WhitePoint::D65,
                primaries: Primaries::P3,
                transfer_function: TransferFunction::SRGB,
                rendering_intent: RenderingIntent::RELATIVE,
                ..JxlColorEncoding::default()
            },
            255.0,
            false,
        ),
        (
            "Rec2020_PQ",
            JxlColorEncoding {
                color_space: ColorSpace::RGB,
                white_point: WhitePoint::D65,
                primaries: Primaries::BT2100,
                transfer_function: TransferFunction::PQ,
                rendering_intent: RenderingIntent::RELATIVE,
                ..JxlColorEncoding::default()
            },
            10000.0,
            false,
        ),
        (
            "Rec2020_HLG",
            JxlColorEncoding {
                color_space: ColorSpace::RGB,
                white_point: WhitePoint::D65,
                primaries: Primaries::BT2100,
                transfer_function: TransferFunction::HLG,
                rendering_intent: RenderingIntent::RELATIVE,
                ..JxlColorEncoding::default()
            },
            1000.0,
            false,
        ),
        (
            "Gamma22",
            JxlColorEncoding {
                color_space: ColorSpace::RGB,
                white_point: WhitePoint::D65,
                primaries: Primaries::SRGB,
                transfer_function: TransferFunction::GAMMA,
                gamma: 1.0 / 2.2,
                rendering_intent: RenderingIntent::RELATIVE,
                ..JxlColorEncoding::default()
            },
            255.0,
            false,
        ),
        (
            "GrayGamma",
            JxlColorEncoding {
                color_space: ColorSpace::GRAY,
                white_point: WhitePoint::D65,
                primaries: Primaries::SRGB,
                transfer_function: TransferFunction::GAMMA,
                gamma: 1.0 / 2.2,
                rendering_intent: RenderingIntent::RELATIVE,
                ..JxlColorEncoding::default()
            },
            255.0,
            true,
        ),
    ];

    for &(name, ref color, expected_it, is_gray) in cases {
        for orig_profile in [0i32, 1] {
            let channels = if is_gray { 1u32 } else { 3 };
            let (w, h) = (33usize, 29usize);
            let pixels = gradient_u8(w, h, channels as usize);
            let format = JxlPixelFormat {
                num_channels: channels,
                data_type: JxlDataType::UINT8,
                endianness: JxlEndianness::NATIVE,
                align: 0,
            };

            // SAFETY: Default memory manager.
            let enc_ptr = unsafe { enc::jxl_encoder_create(std::ptr::null()) };
            let encoder = unsafe { &mut *enc_ptr };
            let mut info = JxlBasicInfo::zeroed();
            enc::jxl_encoder_init_basic_info(&mut info);
            info.xsize = w as u32;
            info.ysize = h as u32;
            info.num_color_channels = channels;
            info.uses_original_profile = orig_profile;
            assert_eq!(
                enc::jxl_encoder_set_basic_info(encoder, &info),
                JxlEncoderStatus::SUCCESS
            );
            assert_eq!(
                enc::jxl_encoder_set_color_encoding(encoder, color),
                JxlEncoderStatus::SUCCESS
            );
            // SAFETY: Live encoder with null source settings.
            let fs_ptr =
                unsafe { enc::jxl_encoder_frame_settings_create(encoder, std::ptr::null()) };
            // SAFETY: Live frame settings for this encoder.
            let fs = unsafe { &*fs_ptr };
            // SAFETY: Valid pixel format and buffer slice.
            assert_eq!(
                unsafe { enc::jxl_encoder_add_image_frame(fs, &format, Some(pixels.as_slice())) },
                JxlEncoderStatus::SUCCESS
            );
            enc::jxl_encoder_close_input(encoder);
            let codestream = encode_process_all(encoder);
            // SAFETY: Matching destroy.
            unsafe { enc::jxl_encoder_destroy(enc_ptr) };

            let (dec_info, _, dec_pixels) = decode_basic_and_icc(&codestream, format);
            assert_eq!(dec_info.xsize, w as u32, "{name} orig={orig_profile}");
            assert_eq!(dec_info.ysize, h as u32, "{name} orig={orig_profile}");
            assert_eq!(
                dec_info.intensity_target, expected_it,
                "{name} orig={orig_profile}"
            );
            assert_eq!(
                dec_info.uses_original_profile, orig_profile,
                "{name} orig={orig_profile}"
            );
            assert_eq!(dec_pixels.len(), pixels.len());
        }
    }
}

#[test]
fn upstream_roundtrip_test_icc_profile_and_cmyk() {
    // 1) roundtrip_test.cc TestICCProfile
    let mut reader = BitReader::new(ENCODED_TEST_PROFILE);
    let mut icc = PaddedBytes::default();
    read_icc(&mut reader, &mut icc);
    reader.close().unwrap();
    let icc_bytes = icc.as_slice().to_vec();

    let (w, h) = (25usize, 37usize);
    let format = JxlPixelFormat {
        num_channels: 3,
        data_type: JxlDataType::UINT8,
        endianness: JxlEndianness::NATIVE,
        align: 0,
    };
    let pixels = gradient_u8(w, h, 3);
    // SAFETY: Default memory manager.
    let enc_ptr = unsafe { enc::jxl_encoder_create(std::ptr::null()) };
    let encoder = unsafe { &mut *enc_ptr };
    let mut info = JxlBasicInfo::zeroed();
    enc::jxl_encoder_init_basic_info(&mut info);
    info.xsize = w as u32;
    info.ysize = h as u32;
    info.uses_original_profile = 1;
    assert_eq!(
        enc::jxl_encoder_set_basic_info(encoder, &info),
        JxlEncoderStatus::SUCCESS
    );
    assert_eq!(
        enc::jxl_encoder_set_icc_profile(encoder, &icc_bytes),
        JxlEncoderStatus::SUCCESS
    );
    let fs_ptr = unsafe { enc::jxl_encoder_frame_settings_create(encoder, std::ptr::null()) };
    let fs = unsafe { &*fs_ptr };
    assert_eq!(
        unsafe { enc::jxl_encoder_add_image_frame(fs, &format, Some(pixels.as_slice())) },
        JxlEncoderStatus::SUCCESS
    );
    enc::jxl_encoder_close_input(encoder);
    let codestream = encode_process_all(encoder);
    unsafe { enc::jxl_encoder_destroy(enc_ptr) };

    let (dec_info, dec_icc, dec_pixels) = decode_basic_and_icc(&codestream, format);
    assert_eq!(dec_info.xsize, w as u32);
    assert_eq!(dec_info.ysize, h as u32);
    assert_eq!(dec_icc, icc_bytes);
    assert_eq!(dec_pixels.len(), pixels.len());

    // 2) encode_test.cc EncoderTest.CMYK (both original-profile and XYB)
    let cmyk_icc = read_icc_fixture("encoder-color/CGATS001Compat-v2-micro.icc");
    for orig_profile in [1i32, 0] {
        let (cw, ch) = (37usize, 29usize);
        let cmy_pixels = gradient_u8(cw, ch, 3);
        let k_pixels = gradient_u8(cw, ch, 1);
        let ec_format = JxlPixelFormat {
            num_channels: 1,
            data_type: JxlDataType::UINT8,
            endianness: JxlEndianness::NATIVE,
            align: 0,
        };
        let enc_ptr = unsafe { enc::jxl_encoder_create(std::ptr::null()) };
        let encoder = unsafe { &mut *enc_ptr };
        let mut info = JxlBasicInfo::zeroed();
        enc::jxl_encoder_init_basic_info(&mut info);
        info.xsize = cw as u32;
        info.ysize = ch as u32;
        info.num_extra_channels = 1;
        info.uses_original_profile = orig_profile;
        assert_eq!(
            enc::jxl_encoder_set_basic_info(encoder, &info),
            JxlEncoderStatus::SUCCESS
        );
        let mut ec_info = JxlExtraChannelInfo::default();
        enc::jxl_encoder_init_extra_channel_info(JxlExtraChannelType::BLACK, &mut ec_info);
        assert_eq!(
            enc::jxl_encoder_set_extra_channel_info(encoder, 0, &ec_info),
            JxlEncoderStatus::SUCCESS
        );
        assert_eq!(
            enc::jxl_encoder_set_icc_profile(encoder, &cmyk_icc),
            JxlEncoderStatus::SUCCESS
        );
        let fs_ptr = unsafe { enc::jxl_encoder_frame_settings_create(encoder, std::ptr::null()) };
        let fs = unsafe { &*fs_ptr };
        assert_eq!(
            unsafe { enc::jxl_encoder_add_image_frame(fs, &format, Some(cmy_pixels.as_slice())) },
            JxlEncoderStatus::SUCCESS
        );
        assert_eq!(
            unsafe {
                enc::jxl_encoder_set_extra_channel_buffer(
                    fs,
                    &ec_format,
                    Some(k_pixels.as_slice()),
                    0,
                )
            },
            JxlEncoderStatus::SUCCESS
        );
        enc::jxl_encoder_close_input(encoder);
        let codestream = encode_process_all(encoder);
        unsafe { enc::jxl_encoder_destroy(enc_ptr) };

        let (dec_info, dec_icc, _) = decode_basic_and_icc(&codestream, format);
        assert_eq!(dec_info.xsize, cw as u32);
        assert_eq!(dec_info.ysize, ch as u32);
        assert_eq!(dec_info.num_extra_channels, 1);
        assert_eq!(dec_icc, cmyk_icc);
    }
}

/// Custom CMS callback contract test (caller-owned per-thread buffers and
/// thread indices, serial and parallel runner).
#[test]
fn custom_cms_callback_contract_caller_owned_buffers_and_thread_indices() {
    struct CmsRecorder {
        inner: JxlCmsInterface,
        set_fields_calls: usize,
        init_calls: usize,
        destroy_calls: usize,
        run_calls: usize,
        max_thread_seen: usize,
        last_num_threads: usize,
        last_pixels_per_thread: usize,
        last_intensity_target: f32,
        src_buf_checks_passed: usize,
        dst_buf_checks_passed: usize,
    }

    struct CmsContext {
        recorder: *const Mutex<CmsRecorder>,
        inner_ctx: *mut c_void,
        inner: JxlCmsInterface,
        num_threads: usize,
        pixels_per_thread: usize,
        in_channels: usize,
        out_channels: usize,
        // Caller-owned per-thread buffers (distinct from inner CMS buffers!).
        caller_src: Vec<Vec<f32>>,
        caller_dst: Vec<Vec<f32>>,
    }

    unsafe extern "C" fn cb_set_fields(
        data: *mut c_void,
        icc: *const u8,
        size: usize,
        out: *mut JxlColorEncoding,
        cmyk: *mut c_int,
    ) -> c_int {
        let rec = unsafe { &*data.cast::<Mutex<CmsRecorder>>() };
        let inner = {
            let mut g = rec.lock().unwrap();
            g.set_fields_calls += 1;
            g.inner
        };
        unsafe { inner.set_fields_from_icc.unwrap()(inner.set_fields_data, icc, size, out, cmyk) }
    }

    unsafe extern "C" fn cb_init(
        init_data: *mut c_void,
        num_threads: usize,
        pixels_per_thread: usize,
        input_profile: *const JxlColorProfile,
        output_profile: *const JxlColorProfile,
        intensity_target: f32,
    ) -> *mut c_void {
        let rec_ptr = init_data.cast::<Mutex<CmsRecorder>>();
        let inner = {
            let mut g = unsafe { &*rec_ptr }.lock().unwrap();
            g.init_calls += 1;
            g.last_num_threads = num_threads;
            g.last_pixels_per_thread = pixels_per_thread;
            g.last_intensity_target = intensity_target;
            g.inner
        };
        let inner_ctx = unsafe {
            inner.init.unwrap()(
                inner.init_data,
                num_threads,
                pixels_per_thread,
                input_profile,
                output_profile,
                intensity_target,
            )
        };
        if inner_ctx.is_null() {
            return std::ptr::null_mut();
        }
        let in_channels = unsafe { (*input_profile).num_channels };
        let out_channels = unsafe { (*output_profile).num_channels };
        let ctx = Box::new(CmsContext {
            recorder: rec_ptr,
            inner_ctx,
            inner,
            num_threads,
            pixels_per_thread,
            in_channels,
            out_channels,
            caller_src: vec![vec![0.0f32; pixels_per_thread * in_channels.max(1)]; num_threads],
            caller_dst: vec![vec![0.0f32; pixels_per_thread * out_channels.max(1)]; num_threads],
        });
        Box::into_raw(ctx).cast()
    }

    unsafe extern "C" fn cb_get_src(user_data: *mut c_void, thread: usize) -> *mut f32 {
        let ctx = unsafe { &mut *user_data.cast::<CmsContext>() };
        assert!(thread < ctx.num_threads, "thread {thread} out of bounds");
        ctx.caller_src[thread].as_mut_ptr()
    }

    unsafe extern "C" fn cb_get_dst(user_data: *mut c_void, thread: usize) -> *mut f32 {
        let ctx = unsafe { &mut *user_data.cast::<CmsContext>() };
        assert!(thread < ctx.num_threads, "thread {thread} out of bounds");
        ctx.caller_dst[thread].as_mut_ptr()
    }

    unsafe extern "C" fn cb_run(
        user_data: *mut c_void,
        thread: usize,
        input: *const f32,
        output: *mut f32,
        num_pixels: usize,
    ) -> c_int {
        let ctx = unsafe { &mut *user_data.cast::<CmsContext>() };
        assert!(thread < ctx.num_threads);
        assert!(num_pixels <= ctx.pixels_per_thread);
        let src_is_caller_owned = input == ctx.caller_src[thread].as_ptr();
        let dst_is_caller_owned = output == ctx.caller_dst[thread].as_mut_ptr();
        assert!(dst_is_caller_owned, "dst buffer must be caller-owned");
        if ctx.in_channels > 1 {
            assert!(
                src_is_caller_owned,
                "RGB/CMYK src buffer must be caller-owned"
            );
        }
        {
            let mut g = unsafe { &*ctx.recorder }.lock().unwrap();
            g.run_calls += 1;
            g.max_thread_seen = g.max_thread_seen.max(thread);
            if src_is_caller_owned {
                g.src_buf_checks_passed += 1;
            }
            if dst_is_caller_owned {
                g.dst_buf_checks_passed += 1;
            }
        }
        // Forward into inner default CMS using inner's buffers so caller-owned
        // buffer decoupling is genuinely tested end-to-end.
        let inner_src = unsafe { ctx.inner.get_src_buf.unwrap()(ctx.inner_ctx, thread) };
        let inner_dst = unsafe { ctx.inner.get_dst_buf.unwrap()(ctx.inner_ctx, thread) };
        let in_len = num_pixels * ctx.in_channels;
        let out_len = num_pixels * ctx.out_channels;
        unsafe {
            std::ptr::copy_nonoverlapping(input, inner_src, in_len);
            let ok =
                ctx.inner.run.unwrap()(ctx.inner_ctx, thread, inner_src, inner_dst, num_pixels);
            if ok != 0 {
                std::ptr::copy_nonoverlapping(inner_dst, output, out_len);
            }
            ok
        }
    }

    unsafe extern "C" fn cb_destroy(user_data: *mut c_void) {
        let ctx = unsafe { Box::from_raw(user_data.cast::<CmsContext>()) };
        unsafe { ctx.inner.destroy.unwrap()(ctx.inner_ctx) };
        let mut g = unsafe { &*ctx.recorder }.lock().unwrap();
        g.destroy_calls += 1;
    }

    let (w, h) = (37usize, 29usize);
    let pixels = gradient_u8(w, h, 3);
    let format = JxlPixelFormat {
        num_channels: 3,
        data_type: JxlDataType::UINT8,
        endianness: JxlEndianness::NATIVE,
        align: 0,
    };
    let icc = read_icc_fixture("encoder-color/ProPhoto-v4.icc");

    let run_encode = |threads: Option<usize>| -> (Vec<u8>, usize, usize, usize, usize, usize) {
        let recorder = Mutex::new(CmsRecorder {
            inner: *get_default_cms(),
            set_fields_calls: 0,
            init_calls: 0,
            destroy_calls: 0,
            run_calls: 0,
            max_thread_seen: 0,
            last_num_threads: 0,
            last_pixels_per_thread: 0,
            last_intensity_target: 0.0,
            src_buf_checks_passed: 0,
            dst_buf_checks_passed: 0,
        });
        let rec_ptr = std::ptr::from_ref(&recorder).cast_mut().cast::<c_void>();
        let custom_cms = JxlCmsInterface {
            set_fields_data: rec_ptr,
            set_fields_from_icc: Some(cb_set_fields),
            init_data: rec_ptr,
            init: Some(cb_init),
            get_src_buf: Some(cb_get_src),
            get_dst_buf: Some(cb_get_dst),
            run: Some(cb_run),
            destroy: Some(cb_destroy),
        };

        let enc_ptr = unsafe { enc::jxl_encoder_create(std::ptr::null()) };
        let encoder = unsafe { &mut *enc_ptr };
        let runner =
            threads.map(|n| unsafe { jxl_thread_parallel_runner_create(std::ptr::null(), n) });
        if let Some(runner) = runner {
            assert_eq!(
                unsafe {
                    enc::jxl_encoder_set_parallel_runner(
                        encoder,
                        Some(jxl_thread_parallel_runner),
                        runner,
                    )
                },
                JxlEncoderStatus::SUCCESS
            );
        }
        unsafe { enc::jxl_encoder_set_cms(encoder, custom_cms) };

        let mut info = JxlBasicInfo::zeroed();
        enc::jxl_encoder_init_basic_info(&mut info);
        info.xsize = w as u32;
        info.ysize = h as u32;
        info.uses_original_profile = 0;
        assert_eq!(
            enc::jxl_encoder_set_basic_info(encoder, &info),
            JxlEncoderStatus::SUCCESS
        );
        assert_eq!(
            enc::jxl_encoder_set_icc_profile(encoder, &icc),
            JxlEncoderStatus::SUCCESS
        );
        let fs_ptr = unsafe { enc::jxl_encoder_frame_settings_create(encoder, std::ptr::null()) };
        let fs = unsafe { &*fs_ptr };
        assert_eq!(
            unsafe { enc::jxl_encoder_add_image_frame(fs, &format, Some(pixels.as_slice())) },
            JxlEncoderStatus::SUCCESS
        );
        enc::jxl_encoder_close_input(encoder);
        let bytes = encode_process_all(encoder);
        unsafe { enc::jxl_encoder_destroy(enc_ptr) };
        if let Some(runner) = runner {
            unsafe { jxl_thread_parallel_runner_destroy(runner) };
        }
        let g = recorder.lock().unwrap();
        assert!(g.set_fields_calls >= 1);
        assert_eq!(g.init_calls, 1);
        assert_eq!(g.destroy_calls, 1);
        assert_eq!(g.run_calls, h);
        assert_eq!(g.src_buf_checks_passed, h);
        assert_eq!(g.dst_buf_checks_passed, h);
        assert_eq!(g.last_pixels_per_thread, w);
        assert_eq!(g.last_intensity_target, 255.0);
        (
            bytes,
            g.last_num_threads,
            g.max_thread_seen,
            g.init_calls,
            g.destroy_calls,
            g.run_calls,
        )
    };

    let (serial_bytes, serial_threads, _, _, _, _) = run_encode(None);
    assert_eq!(serial_threads, 1);
    let (parallel_bytes, parallel_threads, max_tid, _, _, _) = run_encode(Some(4));
    assert_eq!(parallel_threads, 4);
    assert!(max_tid < 4);
    assert_eq!(serial_bytes, parallel_bytes);
}
