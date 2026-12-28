//! Integration tests for `avif::safe`, covering explicit RAII ownership,
//! roundtrip encoding/decoding across bit depths and metadata, custom
//! `IoSource` callback ownership (including partial reads, EOF, `WaitingOnIo`,
//! error propagation, and panic safety), diagnostics reporting, and drop
//! ordering / reset safety.

use std::cell::Cell;
use std::io;
#[cfg(feature = "codec-aom-encode")]
use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::rc::Rc;

use avif::safe::{
    codec_versions, peek_compatible_file_type, version, CodecChoice, Decoder, DecoderSource,
    Encoder, ErrorCode, Image, IoReadStatus, IoSource, PixelFormat, RgbFormat, RgbImage,
    StrictFlags,
};
#[cfg(feature = "codec-aom-encode")]
use avif::safe::{
    AddImageFlags, Channel, ChromaSamplePosition, Cicp, ColorPrimaries, ContentLightLevelInfo,
    MatrixCoefficients, Planes, SeekReader, TransferCharacteristics, YuvRange, QUALITY_LOSSLESS,
    SPEED_FASTEST,
};

/// Build a small deterministic 8-bit RGB or RGBA pattern.
#[cfg(feature = "codec-aom-encode")]
fn make_pattern_u8(width: u32, height: u32, with_alpha: bool) -> Vec<u8> {
    let channels = if with_alpha { 4 } else { 3 };
    let mut pixels = Vec::with_capacity(width as usize * height as usize * channels);
    for y in 0..height {
        for x in 0..width {
            let r = ((x * 255) / width.max(1)) as u8;
            let g = ((y * 255) / height.max(1)) as u8;
            let b = (((x + y) * 127) / (width + height).max(1)) as u8;
            pixels.push(r);
            pixels.push(g);
            pixels.push(b);
            if with_alpha {
                let a = if (x + y) % 3 == 0 { 96 } else { 240 };
                pixels.push(a);
            }
        }
    }
    pixels
}

/// Build a small deterministic 10-bit or 12-bit RGB/RGBA pattern in `u16`.
#[cfg(feature = "codec-aom-encode")]
fn make_pattern_u16(width: u32, height: u32, depth: u32, with_alpha: bool) -> Vec<u16> {
    let max_val = (1u32 << depth) - 1;
    let channels = if with_alpha { 4 } else { 3 };
    let mut pixels = Vec::with_capacity(width as usize * height as usize * channels);
    for y in 0..height {
        for x in 0..width {
            let r = ((x * max_val) / width.max(1)) as u16;
            let g = ((y * max_val) / height.max(1)) as u16;
            let b = (((x + y) * max_val) / (width + height).max(1)) as u16;
            pixels.push(r);
            pixels.push(g);
            pixels.push(b);
            if with_alpha {
                let a = if (x + y) % 2 == 0 {
                    (max_val / 2) as u16
                } else {
                    max_val as u16
                };
                pixels.push(a);
            }
        }
    }
    pixels
}

/// Minimal valid little-endian TIFF/EXIF payload with one Software tag and no orientation tag.
#[cfg(feature = "codec-aom-encode")]
fn minimal_valid_exif() -> Vec<u8> {
    // TIFF header: "II", 42, offset to IFD0 = 8; IFD0: 0 entries, next IFD = 0.
    vec![
        b'I', b'I', 0x2A, 0x00, // little-endian TIFF magic
        0x08, 0x00, 0x00, 0x00, // offset to IFD0
        0x00, 0x00, // 0 directory entries
        0x00, 0x00, 0x00, 0x00, // next IFD offset = 0
    ]
}

/// Encode a simple 8-bit RGB still image for reuse across tests.
#[cfg(feature = "codec-aom-encode")]
fn encode_simple_rgb_avif(width: u32, height: u32) -> Vec<u8> {
    let mut image = Image::new(width, height, 8, PixelFormat::Yuv444).unwrap();
    image.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Full);

    let pixels = make_pattern_u8(width, height, false);
    let rgb = RgbImage::from_borrowed_u8(width, height, RgbFormat::Rgb, &pixels, width * 3)
        .expect("borrowed RGB view should validate");
    image.from_rgb(&rgb).expect("RGB to YUV should succeed");

    let mut encoder = Encoder::new().unwrap();
    encoder
        .set_codec_choice(CodecChoice::Aom)
        .set_max_threads(1)
        .set_speed(SPEED_FASTEST)
        .unwrap()
        .set_quality(QUALITY_LOSSLESS)
        .unwrap();
    encoder.write(&image).expect("encode should succeed")
}

#[test]
fn version_and_codec_queries_work() {
    assert!(!version().is_empty());
    let versions = codec_versions();
    assert!(versions.contains("aom"), "expected aom in {versions}");
    assert!(versions.contains("dav1d"), "expected dav1d in {versions}");
    assert_eq!(
        CodecChoice::Aom.encode_name(),
        cfg!(feature = "codec-aom-encode").then_some("aom")
    );
    assert_eq!(CodecChoice::Dav1d.decode_name(), Some("dav1d"));
    assert_eq!(
        CodecChoice::Aom.decode_name(),
        cfg!(feature = "codec-aom-decode").then_some("aom")
    );
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn roundtrip_8bit_rgb_and_rgba() {
    for with_alpha in [false, true] {
        let width = 16;
        let height = 12;
        let format = if with_alpha {
            RgbFormat::Rgba
        } else {
            RgbFormat::Rgb
        };

        let mut image = Image::new(width, height, 8, PixelFormat::Yuv444).unwrap();
        image.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Full);

        let src_pixels = make_pattern_u8(width, height, with_alpha);
        let mut src_rgb = RgbImage::new(width, height, 8, format).unwrap();
        assert!(src_rgb.is_owned());
        assert!(src_rgb.is_mutable());
        src_rgb
            .pixels_u8_mut()
            .unwrap()
            .copy_from_slice(&src_pixels);

        image.from_rgb(&src_rgb).unwrap();
        assert_eq!(image.has_alpha_plane(), with_alpha);
        assert_eq!(image.is_opaque(), !with_alpha);

        let mut encoder = Encoder::new().unwrap();
        encoder
            .set_codec_choice(CodecChoice::Aom)
            .set_max_threads(2)
            .set_speed(SPEED_FASTEST)
            .unwrap()
            .set_quality(QUALITY_LOSSLESS)
            .unwrap()
            .set_quality_alpha(QUALITY_LOSSLESS)
            .unwrap();
        let (encoded, stats) = encoder.write_with_stats(&image).unwrap();
        assert!(!encoded.is_empty());
        assert!(stats.color_obu_size > 0);
        if with_alpha {
            assert!(stats.alpha_obu_size > 0);
        } else {
            assert_eq!(stats.alpha_obu_size, 0);
        }
        assert!(peek_compatible_file_type(&encoded));

        // Decode with every available AV1 decoder (dav1d, plus libaom when enabled)
        // and verify identical output.
        let mut decoded_dav1d = None;
        let codecs: &[CodecChoice] = if cfg!(feature = "codec-aom-decode") {
            &[CodecChoice::Dav1d, CodecChoice::Aom]
        } else {
            &[CodecChoice::Dav1d]
        };
        for &codec in codecs {
            let mut decoder = Decoder::new().unwrap();
            decoder.set_codec_choice(codec).set_max_threads(2);
            let decoded = decoder.read_memory(&encoded).unwrap();
            assert_eq!(decoded.width(), width);
            assert_eq!(decoded.height(), height);
            assert_eq!(decoded.depth(), 8);
            assert_eq!(decoded.yuv_format(), PixelFormat::Yuv444);
            assert_eq!(decoded.has_alpha_plane(), with_alpha);

            let out_rgb = decoded.to_rgb_image(format).unwrap();
            let out_pixels = out_rgb.pixels_u8().unwrap();
            assert_eq!(out_pixels.len(), src_pixels.len());

            // Check that every channel is close to the original (YUV roundtrip
            // rounding is at most a few levels for BT.601 full-range 8-bit).
            for (idx, (&orig, &got)) in src_pixels.iter().zip(out_pixels.iter()).enumerate() {
                let diff = orig.abs_diff(got);
                if with_alpha && idx % 4 == 3 {
                    assert_eq!(diff, 0, "lossless alpha mismatch at byte {idx}");
                } else {
                    assert!(
                        diff <= 3,
                        "8-bit channel mismatch at byte {idx}: orig={orig}, got={got}"
                    );
                }
            }

            if let Some(prev) = &decoded_dav1d {
                assert_eq!(prev, out_pixels, "dav1d and aom outputs must match");
            } else {
                decoded_dav1d = Some(out_pixels.to_vec());
            }
        }
    }
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn roundtrip_10bit_and_12bit_rgb_and_rgba() {
    for (depth, with_alpha) in [(10, false), (10, true), (12, false)] {
        let width = 16;
        let height = 10;
        let format = if with_alpha {
            RgbFormat::Rgba
        } else {
            RgbFormat::Rgb
        };
        let channels = format.channel_count();

        let mut image = Image::new(width, height, depth, PixelFormat::Yuv444).unwrap();
        image.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Full);

        let src_pixels = make_pattern_u16(width, height, depth, with_alpha);
        let row_bytes = width * channels * 2;
        let borrowed =
            RgbImage::from_borrowed_u16(width, height, depth, format, &src_pixels, row_bytes)
                .unwrap();
        assert!(!borrowed.is_owned());
        assert!(!borrowed.is_mutable());
        assert_eq!(borrowed.pixels_u16().unwrap(), src_pixels.as_slice());

        image.from_rgb(&borrowed).unwrap();
        assert!(image.uses_u16());
        assert!(image.plane_row_u16(Channel::Y, 0).is_some());
        assert!(image.plane_row_u8(Channel::Y, 0).is_none());

        let mut encoder = Encoder::new().unwrap();
        encoder
            .set_codec_choice(CodecChoice::Aom)
            .set_speed(SPEED_FASTEST)
            .unwrap()
            .set_quality(QUALITY_LOSSLESS)
            .unwrap()
            .set_quality_alpha(QUALITY_LOSSLESS)
            .unwrap();
        let encoded = encoder.write(&image).unwrap();

        let decoded = Decoder::decode_memory(&encoded).unwrap();
        assert_eq!(decoded.width(), width);
        assert_eq!(decoded.height(), height);
        assert_eq!(decoded.depth(), depth);
        assert!(decoded.uses_u16());
        assert_eq!(decoded.has_alpha_plane(), with_alpha);

        // Decode into a mutably borrowed u16 slice.
        let mut dst_pixels = vec![0u16; src_pixels.len()];
        {
            let mut dst_rgb = RgbImage::from_borrowed_u16_mut(
                width,
                height,
                depth,
                format,
                &mut dst_pixels,
                row_bytes,
            )
            .unwrap();
            assert!(!dst_rgb.is_owned());
            assert!(dst_rgb.is_mutable());
            decoded.to_rgb(&mut dst_rgb).unwrap();
        }

        let max_diff: u16 = if depth == 10 { 4 } else { 8 };
        for (idx, (&orig, &got)) in src_pixels.iter().zip(dst_pixels.iter()).enumerate() {
            let diff = orig.abs_diff(got);
            if with_alpha && idx % 4 == 3 {
                assert_eq!(diff, 0, "lossless {depth}-bit alpha mismatch at {idx}");
            } else {
                assert!(
                    diff <= max_diff,
                    "{depth}-bit sample mismatch at {idx}: orig={orig}, got={got}"
                );
            }
        }
    }
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn roundtrip_preserves_cicp_icc_exif_xmp_and_clli() {
    let width = 8;
    let height = 8;
    let mut image = Image::new(width, height, 10, PixelFormat::Yuv420).unwrap();
    let cicp = Cicp {
        color_primaries: ColorPrimaries::DCI_P3,
        transfer_characteristics: TransferCharacteristics::SRGB,
        matrix_coefficients: MatrixCoefficients::BT709,
    };
    let clli = ContentLightLevelInfo {
        max_cll: 1000,
        max_pall: 400,
    };
    let icc_payload = b"FAKE-ICC-PROFILE-PAYLOAD-FOR-TEST-ROUNDTRIP-0123456789".to_vec();
    let exif_payload = minimal_valid_exif();
    let xmp_payload =
        b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF>ferrisma</rdf:RDF></x:xmpmeta>".to_vec();

    image
        .set_cicp(cicp)
        .set_yuv_range(YuvRange::Limited)
        .set_chroma_sample_position(ChromaSamplePosition::Colocated)
        .set_clli(clli)
        .set_icc_profile(&icc_payload)
        .unwrap()
        .set_exif(&exif_payload)
        .unwrap()
        .set_xmp(&xmp_payload)
        .unwrap();

    // Populate YUV420 10-bit planes directly via safe mutable row access.
    image.allocate_planes(Planes::YUV).unwrap();
    for y in 0..image.plane_height(Channel::Y) {
        let row = image.plane_row_u16_mut(Channel::Y, y).unwrap();
        row.fill(512);
    }
    for ch in [Channel::U, Channel::V] {
        for y in 0..image.plane_height(ch) {
            let row = image.plane_row_u16_mut(ch, y).unwrap();
            row.fill(512);
        }
    }

    let mut encoder = Encoder::new().unwrap();
    encoder
        .set_speed(SPEED_FASTEST)
        .unwrap()
        .set_quality(90)
        .unwrap();
    let encoded = encoder.write(&image).unwrap();

    // Full decode preserves all metadata.
    let decoded = Decoder::decode_memory(&encoded).unwrap();
    assert_eq!(decoded.cicp(), cicp);
    assert_eq!(decoded.yuv_range(), YuvRange::Limited);
    assert_eq!(
        decoded.chroma_sample_position(),
        ChromaSamplePosition::Colocated
    );
    assert_eq!(decoded.clli(), clli);
    assert_eq!(decoded.icc_profile(), Some(icc_payload.as_slice()));
    assert_eq!(decoded.exif(), Some(exif_payload.as_slice()));
    assert_eq!(decoded.xmp(), Some(xmp_payload.as_slice()));

    // Ignore flags suppress ICC, EXIF, and XMP.
    let mut decoder = Decoder::new().unwrap();
    decoder
        .set_ignore_icc(true)
        .set_ignore_exif(true)
        .set_ignore_xmp(true);
    let stripped = decoder.read_memory(&encoded).unwrap();
    assert_eq!(stripped.icc_profile(), None);
    assert_eq!(stripped.exif(), None);
    assert_eq!(stripped.xmp(), None);
    assert_eq!(stripped.cicp(), cicp);
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn roundtrip_direct_8bit_yuv420_planes() {
    let width = 12;
    let height = 8;
    let mut image = Image::new(width, height, 8, PixelFormat::Yuv420).unwrap();
    image.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Full);
    image.allocate_planes(Planes::ALL).unwrap();

    assert_eq!(image.plane_width(Channel::Y), 12);
    assert_eq!(image.plane_height(Channel::Y), 8);
    assert_eq!(image.plane_width(Channel::U), 6);
    assert_eq!(image.plane_height(Channel::U), 4);
    assert_eq!(image.plane_width(Channel::A), 12);

    // Verify newly allocated planes are zero-initialized.
    assert!(image
        .plane_row_u8(Channel::Y, 0)
        .unwrap()
        .iter()
        .all(|&b| b == 0));

    for y in 0..height {
        image.plane_row_u8_mut(Channel::Y, y).unwrap().fill(180);
        image.plane_row_u8_mut(Channel::A, y).unwrap().fill(200);
    }
    assert!(image.plane_row_u16_mut(Channel::Y, 0).is_none());
    for y in [height, u32::MAX] {
        assert!(image.plane_row_u8_mut(Channel::Y, y).is_none());
    }
    for ch in [Channel::U, Channel::V] {
        for y in 0..image.plane_height(ch) {
            image.plane_row_u8_mut(ch, y).unwrap().fill(128);
        }
    }

    let mut encoder = Encoder::new().unwrap();
    encoder
        .set_speed(SPEED_FASTEST)
        .unwrap()
        .set_quality(QUALITY_LOSSLESS)
        .unwrap()
        .set_quality_alpha(QUALITY_LOSSLESS)
        .unwrap();
    let encoded = encoder.write(&image).unwrap();

    let decoded = Decoder::decode_memory(&encoded).unwrap();
    assert_eq!(decoded.plane_row_u8(Channel::Y, 0).unwrap(), &[180; 12]);
    assert_eq!(decoded.plane_row_u8(Channel::U, 0).unwrap(), &[128; 6]);
    assert_eq!(decoded.plane_row_u8(Channel::V, 0).unwrap(), &[128; 6]);
    assert_eq!(decoded.plane_row_u8(Channel::A, 0).unwrap(), &[200; 12]);
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn multi_frame_sequence_and_reset_safety() {
    let width = 8;
    let height = 8;

    let mut frame0 = Image::new(width, height, 8, PixelFormat::Yuv444).unwrap();
    frame0.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Full);
    let rgb0_bytes = vec![20u8; (width * height * 3) as usize];
    let rgb0 =
        RgbImage::from_borrowed_u8(width, height, RgbFormat::Rgb, &rgb0_bytes, width * 3).unwrap();
    frame0.from_rgb(&rgb0).unwrap();

    let mut frame1 = Image::new(width, height, 8, PixelFormat::Yuv444).unwrap();
    frame1.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Full);
    let rgb1_bytes = vec![220u8; (width * height * 3) as usize];
    let rgb1 =
        RgbImage::from_borrowed_u8(width, height, RgbFormat::Rgb, &rgb1_bytes, width * 3).unwrap();
    frame1.from_rgb(&rgb1).unwrap();

    let mut encoder = Encoder::new().unwrap();
    encoder
        .set_timescale(30)
        .set_repetition_count(0)
        .set_speed(SPEED_FASTEST)
        .unwrap()
        .set_quality(QUALITY_LOSSLESS)
        .unwrap();
    encoder
        .add_image(&frame0, 1, AddImageFlags::FORCE_KEYFRAME)
        .unwrap();
    encoder.add_image(&frame1, 2, AddImageFlags::NONE).unwrap();
    let encoded = encoder.finish().unwrap();

    let mut decoder = Decoder::new().unwrap();
    decoder.set_io_memory(&encoded).unwrap();
    decoder.parse().unwrap();

    assert_eq!(decoder.image_count(), 2);
    assert!(decoder.image_sequence_track_present());
    assert_eq!(decoder.timescale(), 30);
    assert_eq!(decoder.is_keyframe(0), Some(true));
    assert_eq!(decoder.nearest_keyframe(1), Some(0));
    let t1 = decoder.nth_image_timing(1).unwrap();
    assert_eq!(t1.duration_in_timescales, 2);

    decoder.next_image().unwrap();
    let first_pass_frame0 = decoder
        .image()
        .unwrap()
        .to_rgb_image(RgbFormat::Rgb)
        .unwrap()
        .pixels_u8()
        .unwrap()
        .to_vec();

    decoder.next_image().unwrap();
    let first_pass_frame1 = decoder
        .image()
        .unwrap()
        .to_rgb_image(RgbFormat::Rgb)
        .unwrap()
        .pixels_u8()
        .unwrap()
        .to_vec();
    assert_ne!(first_pass_frame0, first_pass_frame1);

    // Next call after the last frame returns NoImagesRemaining.
    let end_err = decoder.next_image().unwrap_err();
    assert_eq!(end_err.code(), ErrorCode::NoImagesRemaining);

    // Reset and re-decode frame 0; pixels must be identical.
    decoder.reset().unwrap();
    decoder.next_image().unwrap();
    let second_pass_frame0 = decoder
        .image()
        .unwrap()
        .to_rgb_image(RgbFormat::Rgb)
        .unwrap()
        .pixels_u8()
        .unwrap()
        .to_vec();
    assert_eq!(first_pass_frame0, second_pass_frame0);

    // Direct random access via nth_image(1).
    decoder.nth_image(1).unwrap();
    let second_pass_frame1 = decoder
        .image()
        .unwrap()
        .to_rgb_image(RgbFormat::Rgb)
        .unwrap()
        .pixels_u8()
        .unwrap()
        .to_vec();
    assert_eq!(first_pass_frame1, second_pass_frame1);
}

/// libavif writes the content light level of a sequence through a null pointer, and so did the
/// translation of it (libavif-rs ADR 0059).
#[cfg(feature = "codec-aom-encode")]
#[test]
fn sequences_can_have_a_content_light_level() {
    let clli = ContentLightLevelInfo {
        max_cll: 1000,
        max_pall: 400,
    };
    let mut encoder = Encoder::new().unwrap();
    encoder.set_speed(SPEED_FASTEST).unwrap();
    for value in [20, 220] {
        let mut frame = Image::new(8, 8, 8, PixelFormat::Yuv444).unwrap();
        frame.set_clli(clli);
        let pixels = [value; 8 * 8 * 3];
        let rgb = RgbImage::from_borrowed_u8(8, 8, RgbFormat::Rgb, &pixels, 8 * 3).unwrap();
        frame.from_rgb(&rgb).unwrap();
        encoder.add_image(&frame, 1, AddImageFlags::NONE).unwrap();
    }
    let encoded = encoder.finish().unwrap();

    let mut decoder = Decoder::new().unwrap();
    decoder.set_source(DecoderSource::Tracks).unwrap();
    decoder.set_io_memory(&encoded).unwrap();
    decoder.parse().unwrap();
    assert_eq!(decoder.image_count(), 2);
    assert_eq!(decoder.image().unwrap().clli(), clli);
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn sequence_timestamps_are_configurable_and_deterministic() {
    let encode = |creation_time: u64, modification_time: u64| {
        let mut encoder = Encoder::new().unwrap();
        assert_eq!(encoder.creation_time(), 0);
        assert_eq!(encoder.modification_time(), 0);
        encoder
            .set_speed(SPEED_FASTEST)
            .unwrap()
            .set_creation_time(creation_time)
            .set_modification_time(modification_time);
        assert_eq!(encoder.creation_time(), creation_time);
        assert_eq!(encoder.modification_time(), modification_time);
        for value in [20, 220] {
            let mut frame = Image::new(8, 8, 8, PixelFormat::Yuv444).unwrap();
            let pixels = [value; 8 * 8 * 3];
            let rgb = RgbImage::from_borrowed_u8(8, 8, RgbFormat::Rgb, &pixels, 8 * 3).unwrap();
            frame.from_rgb(&rgb).unwrap();
            encoder.add_image(&frame, 1, AddImageFlags::NONE).unwrap();
        }
        encoder.finish().unwrap()
    };

    let first = encode(1_700_000_000, 1_700_000_100);
    let second = encode(1_700_000_000, 1_700_000_100);
    assert_eq!(first, second);

    let inherited = encode(0, 1_700_000_100);
    let explicit_same = encode(1_700_000_100, 1_700_000_100);
    assert_eq!(inherited, explicit_same);
    assert_ne!(first, explicit_same);
}

/// The chroma quantization matrix level used to run past libaom's tables here,
/// and the panic ended the process (libavif-rs ADR 0059).
#[cfg(feature = "codec-aom-encode")]
#[test]
fn sequence_with_the_highest_chroma_matrix_level_round_trips() {
    let sample = |x: usize, y: u32, frame: u32| (60 + x as u32 * 3 + y * 8 + frame * 10) as u8;
    let channels = [Channel::Y, Channel::U, Channel::V];
    let mut encoder = Encoder::new().unwrap();
    encoder.set_speed(5).unwrap().set_quality(0).unwrap();
    for (key, value) in [
        ("aq-mode", "1"),
        ("qm-max", "15"),
        ("enable-chroma-deltaq", "1"),
        ("enable-qm", "1"),
        ("enable-tx64", "0"),
    ] {
        encoder.set_codec_specific_option(key, Some(value)).unwrap();
    }
    for frame in 0..4 {
        let mut image = Image::new(33, 3, 8, PixelFormat::Yuv422).unwrap();
        image.set_yuv_range(YuvRange::Full);
        image.allocate_planes(Planes::YUV).unwrap();
        for channel in channels {
            for y in 0..image.plane_height(channel) {
                let row = image.plane_row_u8_mut(channel, y).unwrap();
                for (x, value) in row.iter_mut().enumerate() {
                    *value = sample(x, y, frame);
                }
            }
        }
        encoder.add_image(&image, 1, AddImageFlags::NONE).unwrap();
    }
    let encoded = encoder.finish().unwrap();

    let mut decoder = Decoder::new().unwrap();
    decoder.set_io_memory(&encoded).unwrap();
    decoder.parse().unwrap();
    assert_eq!(decoder.image_count(), 4);
    for frame in 0..4 {
        decoder.next_image().unwrap();
        let image = decoder.image().unwrap();
        for channel in channels {
            let (mut error, mut count) = (0, 0);
            for y in 0..image.plane_height(channel) {
                for (x, value) in image.plane_row_u8(channel, y).unwrap().iter().enumerate() {
                    error += u32::from(value.abs_diff(sample(x, y, frame)));
                    count += 1;
                }
            }
            // The lowest quality keeps little more than the mean of a gradient.
            assert!(
                error < 32 * count,
                "frame {frame} {channel:?}: {error}/{count}"
            );
        }
    }
}

/// Custom `IoSource` that caps each read to `max_chunk` bytes, tracks read
/// counts and drops, and optionally hides its `size_hint`.
#[cfg(feature = "codec-aom-encode")]
struct ChunkedSource<'a> {
    data: &'a [u8],
    max_chunk: usize,
    expose_size_hint: bool,
    read_calls: Rc<Cell<usize>>,
    drops: Rc<Cell<usize>>,
}

#[cfg(feature = "codec-aom-encode")]
impl IoSource for ChunkedSource<'_> {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus> {
        self.read_calls.set(self.read_calls.get() + 1);
        let len = self.data.len() as u64;
        if offset > len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "offset past EOF",
            ));
        }
        let start = offset as usize;
        let remaining = &self.data[start..];
        if remaining.is_empty() {
            return Ok(IoReadStatus::Read(0));
        }
        let n = remaining.len().min(buf.len()).min(self.max_chunk);
        buf[..n].copy_from_slice(&remaining[..n]);
        Ok(IoReadStatus::Read(n))
    }

    fn size_hint(&self) -> u64 {
        if self.expose_size_hint {
            self.data.len() as u64
        } else {
            0
        }
    }
}

#[cfg(feature = "codec-aom-encode")]
impl Drop for ChunkedSource<'_> {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn custom_io_partial_reads_eof_and_clean_drop() {
    let encoded = encode_simple_rgb_avif(16, 12);
    let reference = Decoder::decode_memory(&encoded)
        .unwrap()
        .to_rgb_image(RgbFormat::Rgb)
        .unwrap();

    for expose_size_hint in [true, false] {
        let read_calls = Rc::new(Cell::new(0));
        let drops = Rc::new(Cell::new(0));

        let decoded_pixels = {
            let mut decoder = Decoder::new().unwrap();
            decoder.set_io(ChunkedSource {
                data: &encoded,
                max_chunk: 13,
                expose_size_hint,
                read_calls: Rc::clone(&read_calls),
                drops: Rc::clone(&drops),
            });
            decoder.parse().unwrap();
            decoder.next_image().unwrap();
            assert_eq!(drops.get(), 0, "source must stay alive while decoder lives");
            decoder
                .image()
                .unwrap()
                .to_rgb_image(RgbFormat::Rgb)
                .unwrap()
                .pixels_u8()
                .unwrap()
                .to_vec()
        };

        assert_eq!(drops.get(), 1, "source must be dropped exactly once");
        assert!(
            read_calls.get() > 1,
            "chunked source should perform multiple reads"
        );
        assert_eq!(decoded_pixels, reference.pixels_u8().unwrap());
    }
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn custom_io_seek_reader_roundtrip() {
    let encoded = encode_simple_rgb_avif(10, 10);
    let expected = Decoder::decode_memory(&encoded)
        .unwrap()
        .to_rgb_image(RgbFormat::Rgb)
        .unwrap();

    let reader = SeekReader::new(Cursor::new(encoded.to_vec())).unwrap();
    let mut decoder = Decoder::new().unwrap();
    decoder.set_io(reader);
    let decoded = decoder.read().unwrap();
    let actual = decoded.to_rgb_image(RgbFormat::Rgb).unwrap();
    assert_eq!(actual.pixels_u8().unwrap(), expected.pixels_u8().unwrap());
}

/// Streaming `IoSource` backed by a shared growing byte limit to test
/// `IoReadStatus::WaitingOnIo` followed by successful completion.
#[cfg(feature = "codec-aom-encode")]
struct StreamingSource {
    data: Vec<u8>,
    available: Rc<Cell<usize>>,
    drops: Rc<Cell<usize>>,
}

#[cfg(feature = "codec-aom-encode")]
impl IoSource for StreamingSource {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus> {
        let total = self.data.len() as u64;
        if offset > total {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "offset past EOF",
            ));
        }
        let avail = self.available.get().min(self.data.len()) as u64;
        let end = offset.saturating_add(buf.len() as u64).min(total);
        if end > avail {
            return Ok(IoReadStatus::WaitingOnIo);
        }
        let n = (end - offset) as usize;
        let start = offset as usize;
        buf[..n].copy_from_slice(&self.data[start..start + n]);
        Ok(IoReadStatus::Read(n))
    }

    fn size_hint(&self) -> u64 {
        self.data.len() as u64
    }
}

#[cfg(feature = "codec-aom-encode")]
impl Drop for StreamingSource {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn custom_io_waiting_on_io_then_completes() {
    let encoded = encode_simple_rgb_avif(8, 8);
    let available = Rc::new(Cell::new(16));
    let drops = Rc::new(Cell::new(0));

    {
        let mut decoder = Decoder::new().unwrap();
        decoder.set_io(StreamingSource {
            data: encoded.to_vec(),
            available: Rc::clone(&available),
            drops: Rc::clone(&drops),
        });

        let err = decoder.parse().unwrap_err();
        assert_eq!(err.code(), ErrorCode::WaitingOnIo);

        // Reveal the rest of the stream and retry parse + decode.
        available.set(encoded.len());
        decoder.parse().unwrap();
        decoder.next_image().unwrap();
        assert_eq!(decoder.image().unwrap().width(), 8);
    }

    assert_eq!(drops.get(), 1);
}

struct FailingSource {
    drops: Rc<Cell<usize>>,
}

impl IoSource for FailingSource {
    fn read_at(&mut self, _offset: u64, _buf: &mut [u8]) -> io::Result<IoReadStatus> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "simulated disk I/O failure",
        ))
    }
}

impl Drop for FailingSource {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}

#[test]
fn custom_io_error_propagation_and_drop() {
    let drops = Rc::new(Cell::new(0));
    {
        let mut decoder = Decoder::new().unwrap();
        decoder.set_io(FailingSource {
            drops: Rc::clone(&drops),
        });
        let err = decoder.parse().unwrap_err();
        assert_eq!(err.code(), ErrorCode::IoError);
        let msg = err.to_string();
        assert!(
            msg.contains("simulated disk I/O failure") || err.diagnostics().is_some(),
            "expected diagnostic message, got: {msg}"
        );
    }
    assert_eq!(drops.get(), 1);
}

struct PanickingSource {
    drops: Rc<Cell<usize>>,
}

impl IoSource for PanickingSource {
    fn read_at(&mut self, _offset: u64, _buf: &mut [u8]) -> io::Result<IoReadStatus> {
        panic!("intentional IoSource panic inside callback");
    }
}

impl Drop for PanickingSource {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}

#[test]
fn custom_io_panic_is_caught_across_ffi_and_drops_cleanly() {
    let drops = Rc::new(Cell::new(0));
    let drops_inner = Rc::clone(&drops);

    let outcome = catch_unwind(AssertUnwindSafe(move || {
        let mut decoder = Decoder::new().unwrap();
        decoder.set_io(PanickingSource { drops: drops_inner });
        let _ = decoder.parse();
    }));

    let payload = outcome.expect_err("panic from IoSource must resume on Rust side");
    let msg = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("");
    assert!(
        msg.contains("intentional IoSource panic"),
        "unexpected panic payload: {msg}"
    );
    assert_eq!(
        drops.get(),
        1,
        "PanickingSource must be dropped cleanly during unwind without leaking"
    );
}

#[test]
fn invalid_inputs_and_error_diagnostics() {
    // Decode without IO set -> IoNotSet.
    let mut decoder = Decoder::new().unwrap();
    let err = decoder.parse().unwrap_err();
    assert_eq!(err.code(), ErrorCode::IoNotSet);
    assert!(!err.result_message().is_empty());
    let _: &dyn std::error::Error = &err;

    // Calling next_image before parse -> InvalidArgument with diagnostics.
    let err = decoder.next_image().unwrap_err();
    assert_eq!(err.code(), ErrorCode::InvalidArgument);
    assert!(err.diagnostics().is_some());

    // Invalid ftyp / garbage bytes.
    assert!(!peek_compatible_file_type(b"not an avif file at all"));
    let err = Decoder::decode_memory(b"not an avif file at all").unwrap_err();
    assert!(
        matches!(
            err.code(),
            ErrorCode::InvalidFtyp | ErrorCode::BmffParseFailed | ErrorCode::TruncatedData
        ),
        "unexpected error code for garbage input: {:?}",
        err.code()
    );

    // Truncated real AVIF reports a parse/truncation error.
    #[cfg(feature = "codec-aom-encode")]
    let valid = encode_simple_rgb_avif(8, 8);
    #[cfg(feature = "codec-aom-encode")]
    {
        let truncated = &valid[..valid.len() / 2];
        let err = Decoder::decode_memory(truncated).unwrap_err();
        assert!(
            matches!(
                err.code(),
                ErrorCode::TruncatedData
                    | ErrorCode::BmffParseFailed
                    | ErrorCode::MissingImageItem
                    | ErrorCode::DecodeColorFailed
            ),
            "unexpected error code for truncated AVIF: {:?}",
            err.code()
        );
        assert!(!err.to_string().is_empty());

        // Invalid EXIF payload triggers InvalidExifPayload on encode.
        let mut bad_exif_img = Image::new(4, 4, 8, PixelFormat::Yuv444).unwrap();
        bad_exif_img.allocate_planes(Planes::YUV).unwrap();
        bad_exif_img.set_exif(b"not-a-tiff-header").unwrap();
        let enc_err = Encoder::new().unwrap().write(&bad_exif_img).unwrap_err();
        assert_eq!(enc_err.code(), ErrorCode::InvalidExifPayload);
    }

    // Invalid Image / RgbImage / Encoder arguments.
    assert_eq!(
        Image::new(0, 8, 8, PixelFormat::Yuv444).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        Image::new(8, 8, 9, PixelFormat::Yuv444).unwrap_err().code(),
        ErrorCode::UnsupportedDepth
    );

    let short_buf = [0u8; 4];
    assert_eq!(
        RgbImage::from_borrowed_u8(8, 8, RgbFormat::Rgb, &short_buf, 24)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidArgument
    );

    // Writing into an immutably borrowed RgbImage is rejected safely.
    #[cfg(feature = "codec-aom-encode")]
    {
        let decoded = Decoder::decode_memory(&valid).unwrap();
        let ro_buf = vec![0u8; 8 * 8 * 3];
        let mut ro_rgb = RgbImage::from_borrowed_u8(8, 8, RgbFormat::Rgb, &ro_buf, 8 * 3).unwrap();
        assert_eq!(
            decoded.to_rgb(&mut ro_rgb).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
    }

    // Out-of-range encoder parameters are rejected safely.
    let mut encoder = Encoder::new().unwrap();
    assert_eq!(
        encoder.set_quality(101).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        encoder.set_speed(11).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        encoder.set_tile_rows_log2(7).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        encoder
            .set_codec_specific_option("bad\0key", Some("1"))
            .unwrap_err()
            .code(),
        ErrorCode::InvalidArgument
    );
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn drop_ordering_io_replacement_and_rwdata_lifecycle() {
    let encoded = encode_simple_rgb_avif(8, 8);

    // 1. Owned Image from Decoder::read outlives the Decoder cleanly.
    let owned_image = {
        let mut decoder = Decoder::new().unwrap();
        decoder.set_strict_flags(StrictFlags::ENABLED);
        decoder.set_io_memory(&encoded).unwrap();
        decoder.read().unwrap()
    };
    let rgb = owned_image.to_rgb_image(RgbFormat::Rgba).unwrap();
    assert_eq!(rgb.width(), 8);
    assert_eq!(rgb.height(), 8);

    // 2. Replacing IO sources drops the old custom IoSource immediately.
    let drops1 = Rc::new(Cell::new(0));
    let drops2 = Rc::new(Cell::new(0));
    {
        let mut decoder = Decoder::new().unwrap();
        decoder.set_io(ChunkedSource {
            data: &encoded,
            max_chunk: 32,
            expose_size_hint: true,
            read_calls: Rc::new(Cell::new(0)),
            drops: Rc::clone(&drops1),
        });
        decoder.parse().unwrap();
        assert_eq!(drops1.get(), 0);

        // Replacing with a second custom IO drops the first immediately.
        decoder.set_io(ChunkedSource {
            data: &encoded,
            max_chunk: 64,
            expose_size_hint: true,
            read_calls: Rc::new(Cell::new(0)),
            drops: Rc::clone(&drops2),
        });
        assert_eq!(drops1.get(), 1);
        assert_eq!(drops2.get(), 0);
        decoder.parse().unwrap();

        // Switching to memory IO drops the second custom IO immediately.
        decoder.set_io_memory(&encoded).unwrap();
        assert_eq!(drops2.get(), 1);
        decoder.parse().unwrap();

        // read_memory detaches its temporary slice before returning.
        let temp_copy = encoded.to_vec();
        let img = decoder.read_memory(&temp_copy).unwrap();
        drop(temp_copy);
        assert_eq!(img.width(), 8);

        // After read_memory, no IO is attached (no dangling pointer).
        assert_eq!(decoder.parse().unwrap_err().code(), ErrorCode::IoNotSet);
    }
}

fn upstream_test_data(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("upstream/libavif/tests/data")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()))
}

fn assert_unparsed_decoder_rejects_queries(decoder: &mut Decoder<'_>) {
    assert_eq!(
        decoder.reset().unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        decoder.next_image().unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        decoder.nth_image(0).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        decoder.nth_image_timing(0).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        decoder.nth_image_max_extent(0).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert!(decoder.image().is_none());
    assert_eq!(decoder.is_keyframe(0), None);
    assert_eq!(decoder.nearest_keyframe(0), None);
    assert_eq!(decoder.decoded_row_count(), 0);
}

#[test]
fn reset_and_sibling_methods_after_read_memory_with_exif_and_grid_reject_safely() {
    for fixture in ["paris_icc_exif_xmp.avif", "sofa_grid1x5_420.avif"] {
        let mut decoder = Decoder::new().unwrap();
        decoder
            .set_codec_choice(CodecChoice::Dav1d)
            .set_max_threads(2)
            .set_allow_progressive(true)
            .set_allow_incremental(true)
            .set_ignore_xmp(true)
            .set_ignore_icc(true)
            .set_image_size_limit(16_000_000)
            .set_image_dimension_limit(8192)
            .set_image_count_limit(64)
            .set_strict_flags(StrictFlags::DISABLED);

        let decoded = {
            let mut bytes = upstream_test_data(fixture);
            let img = decoder.read_memory(&bytes).unwrap();
            // Overwrite before drop to make any stale pointer read obvious.
            bytes.fill(0xA5);
            img
        };
        assert!(decoded.width() > 0 && decoded.height() > 0);
        if fixture == "paris_icc_exif_xmp.avif" {
            assert!(decoded.exif().is_some());
            assert!(decoded.xmp().is_none());
            assert!(decoded.icc_profile().is_none());
        }

        // Churn the heap so freed memory is unlikely to remain intact.
        let _churn: Vec<Vec<u8>> = (0..32).map(|_| vec![0x5Au8; 64 * 1024]).collect();

        // Issue #486: reset(), set_source(), and sibling queries must never
        // dereference cached pointers from the dropped read_memory() slice.
        assert_unparsed_decoder_rejects_queries(&mut decoder);
        decoder.set_source(DecoderSource::PrimaryItem).unwrap();
        assert_eq!(decoder.parse().unwrap_err().code(), ErrorCode::IoNotSet);

        // Caller-configured settings must survive read_memory().
        assert_eq!(decoder.codec_choice(), CodecChoice::Dav1d);
        assert_eq!(decoder.max_threads(), 2);
        assert!(decoder.allow_progressive());
        assert!(decoder.allow_incremental());
        assert!(!decoder.ignore_exif());
        assert!(decoder.ignore_xmp());
        assert!(decoder.ignore_icc());
        assert_eq!(decoder.image_size_limit(), 16_000_000);
        assert_eq!(decoder.image_dimension_limit(), 8192);
        assert_eq!(decoder.image_count_limit(), 64);
        assert_eq!(decoder.strict_flags(), StrictFlags::DISABLED);

        // Decoder remains reusable with its preserved settings.
        let bytes = upstream_test_data("paris_icc_exif_xmp.avif");
        let second = decoder.read_memory(&bytes).unwrap();
        assert!(second.exif().is_some());
        assert!(second.xmp().is_none());
        assert!(second.icc_profile().is_none());
    }
}

#[test]
fn reset_and_sibling_methods_after_parse_and_clear_io_on_avis_track_reject_safely() {
    let avis_bytes = upstream_test_data("colors-animated-8bpc-alpha-exif-xmp.avif");

    let mut decoder = Decoder::new().unwrap();
    decoder
        .set_codec_choice(CodecChoice::Dav1d)
        .set_max_threads(2)
        .set_ignore_xmp(true)
        .set_image_dimension_limit(4096)
        .set_strict_flags(StrictFlags::DISABLED);

    decoder.set_io_memory(&avis_bytes).unwrap();
    decoder.parse().unwrap();
    assert!(decoder.image_sequence_track_present());
    assert!(decoder.image_count() > 1);
    assert_eq!(decoder.decoded_row_count(), 0);

    decoder.next_image().unwrap();
    let frame_height = decoder.image().unwrap().height();
    assert_eq!(decoder.decoded_row_count(), frame_height);

    // Detaching IO must invalidate parsed state so reset() / set_source()
    // cannot dereference a null decoder->io on track data.
    decoder.clear_io();

    assert_unparsed_decoder_rejects_queries(&mut decoder);
    decoder.set_source(DecoderSource::Tracks).unwrap();
    assert_eq!(decoder.image_count(), 0);
    assert!(!decoder.alpha_present());
    assert!(!decoder.image_sequence_track_present());
    assert_eq!(decoder.parse().unwrap_err().code(), ErrorCode::IoNotSet);

    // Settings must survive clear_io().
    assert_eq!(decoder.codec_choice(), CodecChoice::Dav1d);
    assert_eq!(decoder.max_threads(), 2);
    assert!(decoder.ignore_xmp());
    assert_eq!(decoder.image_dimension_limit(), 4096);
    assert_eq!(decoder.strict_flags(), StrictFlags::DISABLED);

    // Re-attaching IO and parsing again works cleanly with preserved settings.
    decoder.set_io_memory(&avis_bytes).unwrap();
    decoder.parse().unwrap();
    assert!(decoder.image_sequence_track_present());
    decoder.next_image().unwrap();
    assert!(decoder.image().unwrap().xmp().is_none());
}

#[test]
fn fresh_rebound_and_failed_set_source_decoder_guards() {
    let avis_bytes = upstream_test_data("colors-animated-8bpc.avif");
    let still_bytes = upstream_test_data("paris_icc_exif_xmp.avif");

    // 1. Fresh decoder: reset() rejects and decoded_row_count() returns 0 safely.
    let mut decoder = Decoder::new().unwrap();
    assert_unparsed_decoder_rejects_queries(&mut decoder);
    decoder.set_source(DecoderSource::Auto).unwrap();

    // 2. Rebinding IO via set_io_memory() invalidates prior parsed state.
    decoder.set_io_memory(&avis_bytes).unwrap();
    decoder.parse().unwrap();
    assert!(decoder.image_sequence_track_present());

    decoder.set_io_memory(&still_bytes).unwrap();
    assert_unparsed_decoder_rejects_queries(&mut decoder);
    decoder.set_source(DecoderSource::PrimaryItem).unwrap();

    // 3. Parse still-only AVIF, then request Tracks (which fails inside avifDecoderReset).
    //    Failed set_source must clear parsed state and allow clean recovery.
    decoder.parse().unwrap();
    assert_eq!(decoder.image_count(), 1);
    let err = decoder.set_source(DecoderSource::Tracks).unwrap_err();
    assert_eq!(err.code(), ErrorCode::NoContent);
    assert_unparsed_decoder_rejects_queries(&mut decoder);

    // Recover by switching back to PrimaryItem and parsing again.
    decoder.set_source(DecoderSource::PrimaryItem).unwrap();
    decoder.parse().unwrap();
    decoder.next_image().unwrap();
    assert_eq!(
        decoder.decoded_row_count(),
        decoder.image().unwrap().height()
    );
}

/// The planes of an image can belong to the codec. An image that did not get decoded must not
/// leave the caller with those of the image before it.
#[test]
fn a_failed_image_leaves_no_planes() {
    let mut bytes = upstream_test_data("colors-animated-8bpc.avif");
    let mut choices = vec![CodecChoice::Dav1d];
    if cfg!(feature = "codec-aom-decode") {
        choices.push(CodecChoice::Aom);
    }
    let has_planes = |decoder: &Decoder| {
        let image = decoder.image().unwrap();
        image.plane(avif::safe::Channel::Y).is_some()
    };

    for &choice in &choices {
        // Going back needs a new codec, which the limit keeps from decoding.
        let mut decoder = Decoder::new().unwrap();
        decoder.set_codec_choice(choice);
        let limit = decoder.image_size_limit();
        decoder.set_io_memory(&bytes).unwrap().parse().unwrap();
        while decoder.next_image().is_ok() {}
        // There is no image after the last one, which stays.
        assert!(has_planes(&decoder));
        decoder.set_image_size_limit(1);
        decoder.nth_image(0).unwrap_err();
        assert!(!has_planes(&decoder));
        decoder.set_image_size_limit(limit).reset().unwrap();
        decoder.next_image().unwrap();
        assert!(has_planes(&decoder));
    }

    // The codec stays the same, but the data of the next image is broken.
    let mut decoder = Decoder::new().unwrap();
    decoder.set_io_memory(&bytes).unwrap().parse().unwrap();
    // The extent of an image starts with its keyframe.
    let [first, second] = [0, 1].map(|index| {
        let extent = decoder.nth_image_max_extent(index).unwrap();
        extent.offset as usize + extent.size
    });
    drop(decoder);
    bytes[first..second].fill(0xff);
    for &choice in &choices {
        let mut decoder = Decoder::new().unwrap();
        decoder.set_codec_choice(choice);
        decoder.set_io_memory(&bytes).unwrap().parse().unwrap();
        decoder.next_image().unwrap();
        assert!(has_planes(&decoder));
        // The codec that is there stays, whatever the setting is. The error must not take it
        // for another one.
        for choice in [choice, CodecChoice::Aom, CodecChoice::Dav1d] {
            decoder.set_codec_choice(choice);
            let error = decoder.next_image().unwrap_err();
            assert_eq!(error.code(), ErrorCode::DecodeColorFailed);
            assert_eq!(error.missing_resource(), None);
            assert!(!has_planes(&decoder));
        }
    }
}
