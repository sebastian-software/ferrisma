//! Integration tests validating AOM encode-only, decode-only, and combined
//! feature configurations in `ferrisma-libavif` (issue #152).

use std::ffi::{CStr, c_char};
#[cfg(feature = "codec-aom-decode")]
use std::path::PathBuf;

use avif::avif as raw_avif;
use avif::codec_aom as raw_codec_aom;
#[cfg(feature = "codec-aom-encode")]
use avif::safe::{QUALITY_LOSSLESS, RgbImage, SPEED_FASTEST};
use avif::safe::{
    Channel, Cicp, CodecChoice, Decoder, Encoder, ErrorCode, Image, PixelFormat, Planes,
    RgbFormat, YuvRange, codec_versions, peek_compatible_file_type,
};

#[cfg(feature = "codec-aom-decode")]
fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("upstream/libavif/tests/data")
        .join(name)
}

#[cfg(feature = "codec-aom-encode")]
fn make_pattern_u8(width: u32, height: u32, with_alpha: bool) -> Vec<u8> {
    let channels = if with_alpha { 4 } else { 3 };
    let mut pixels = Vec::with_capacity(width as usize * height as usize * channels);
    for y in 0..height {
        for x in 0..width {
            pixels.push(((x * 255) / width.max(1)) as u8);
            pixels.push(((y * 255) / height.max(1)) as u8);
            pixels.push((((x + y) * 191) / (width + height).max(1)) as u8);
            if with_alpha {
                pixels.push(if (x + y) % 2 == 0 { 80 } else { 245 });
            }
        }
    }
    pixels
}

#[cfg(feature = "codec-aom-encode")]
fn make_pattern_u16(width: u32, height: u32, depth: u32) -> Vec<u16> {
    let max_val = (1u32 << depth) - 1;
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height {
        for x in 0..width {
            pixels.push(((x * max_val) / width.max(1)) as u16);
            pixels.push(((y * max_val) / height.max(1)) as u16);
            pixels.push((((x + y) * max_val) / (width + height).max(1)) as u16);
        }
    }
    pixels
}

#[test]
fn aom_capability_flags_versions_and_vtable_match_selected_features() {
    let has_encode = cfg!(feature = "codec-aom-encode");
    let has_decode = cfg!(feature = "codec-aom-decode");
    assert!(
        has_encode || has_decode,
        "at least one of codec-aom-encode or codec-aom-decode must be enabled"
    );

    // Raw C ABI capability queries via avifCodecName.
    // SAFETY: `avifCodecName` returns either null or a static NUL-terminated C string.
    unsafe {
        let enc_ptr = raw_avif::avifCodecName(
            raw_avif::AVIF_CODEC_CHOICE_AOM,
            raw_avif::AVIF_CODEC_FLAG_CAN_ENCODE,
        );
        let dec_ptr = raw_avif::avifCodecName(
            raw_avif::AVIF_CODEC_CHOICE_AOM,
            raw_avif::AVIF_CODEC_FLAG_CAN_DECODE,
        );
        if has_encode {
            assert!(!enc_ptr.is_null(), "expected AOM CAN_ENCODE capability");
            assert_eq!(CStr::from_ptr(enc_ptr).to_str().unwrap(), "aom");
        } else {
            assert!(
                enc_ptr.is_null(),
                "decode-only build must not claim AOM CAN_ENCODE"
            );
        }
        if has_decode {
            assert!(!dec_ptr.is_null(), "expected AOM CAN_DECODE capability");
            assert_eq!(CStr::from_ptr(dec_ptr).to_str().unwrap(), "aom");
        } else {
            assert!(
                dec_ptr.is_null(),
                "encode-only build must not claim AOM CAN_DECODE"
            );
        }
    }

    // Safe API capability queries.
    assert_eq!(
        CodecChoice::Aom.encode_name(),
        has_encode.then_some("aom")
    );
    assert_eq!(
        CodecChoice::Aom.decode_name(),
        has_decode.then_some("aom")
    );
    assert_eq!(CodecChoice::Dav1d.decode_name(), Some("dav1d"));

    // Version string reports exact AOM capability tag.
    let versions = codec_versions();
    let expected_tag = match (has_encode, has_decode) {
        (true, true) => "aom [enc/dec]:",
        (true, false) => "aom [enc]:",
        (false, true) => "aom [dec]:",
        (false, false) => unreachable!(),
    };
    assert!(
        versions.contains(expected_tag),
        "expected {expected_tag:?} in avifCodecVersions output: {versions:?}"
    );
    for other_tag in ["aom [enc/dec]:", "aom [enc]:", "aom [dec]:"] {
        if other_tag != expected_tag {
            assert!(
                !versions.contains(other_tag),
                "unexpected {other_tag:?} in avifCodecVersions output: {versions:?}"
            );
        }
    }

    // Raw C ABI avifCodecVersions matches the safe wrapper.
    // SAFETY: Buffer has the required 256-byte capacity for `avifCodecVersions`.
    unsafe {
        let mut buf = [0 as c_char; 256];
        raw_avif::avifCodecVersions(buf.as_mut_ptr());
        let raw_versions = CStr::from_ptr(buf.as_ptr()).to_str().unwrap();
        assert_eq!(raw_versions, versions);
    }

    // avifCodecCreateAOM populates only the configured callbacks.
    // SAFETY: `avifCodecCreateAOM` allocates a valid `avifCodec` destroyed below.
    unsafe {
        let codec = raw_codec_aom::avifCodecCreateAOM();
        assert!(!codec.is_null());
        assert_eq!((*codec).getNextImage.is_some(), has_decode);
        assert_eq!((*codec).encodeImage.is_some(), has_encode);
        assert_eq!((*codec).encodeFinish.is_some(), has_encode);
        assert!((*codec).destroyInternal.is_some());
        raw_avif::avifCodecDestroy(codec.cast());
    }

    // avifCodecCreate enforces required flags against the compiled capability set.
    // SAFETY: Out-pointer is valid and any created codec is destroyed before return.
    unsafe {
        for (flag, enabled) in [
            (raw_avif::AVIF_CODEC_FLAG_CAN_ENCODE, has_encode),
            (raw_avif::AVIF_CODEC_FLAG_CAN_DECODE, has_decode),
        ] {
            let mut codec: *mut raw_avif::avifCodec = core::ptr::null_mut();
            let res =
                raw_avif::avifCodecCreate(raw_avif::AVIF_CODEC_CHOICE_AOM, flag, &raw mut codec);
            if enabled {
                assert_eq!(res, raw_avif::AVIF_RESULT_OK);
                assert!(!codec.is_null());
                raw_avif::avifCodecDestroy(codec);
            } else {
                assert_eq!(res, raw_avif::AVIF_RESULT_NO_CODEC_AVAILABLE);
                assert!(codec.is_null());
            }
        }
    }
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn aom_encodes_8bit_and_10bit_avif_cleanly() {
    // 8-bit RGB and RGBA lossless roundtrip verified with dav1d (and AOM when enabled).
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
        let src = make_pattern_u8(width, height, with_alpha);
        let row_bytes = width * format.channel_count();
        let rgb = RgbImage::from_borrowed_u8(width, height, format, &src, row_bytes).unwrap();
        image.from_rgb(&rgb).unwrap();

        let mut encoder = Encoder::new().unwrap();
        encoder
            .set_codec_choice(CodecChoice::Aom)
            .set_max_threads(1)
            .set_speed(SPEED_FASTEST)
            .unwrap()
            .set_quality(QUALITY_LOSSLESS)
            .unwrap()
            .set_quality_alpha(QUALITY_LOSSLESS)
            .unwrap();
        let (encoded, stats) = encoder.write_with_stats(&image).unwrap();
        assert!(!encoded.is_empty());
        assert!(stats.color_obu_size > 0);
        assert_eq!(stats.alpha_obu_size > 0, with_alpha);
        assert!(peek_compatible_file_type(&encoded));

        let mut dav1d_dec = Decoder::new().unwrap();
        dav1d_dec
            .set_codec_choice(CodecChoice::Dav1d)
            .set_max_threads(1);
        let decoded = dav1d_dec.read_memory(&encoded).unwrap();
        assert_eq!(decoded.width(), width);
        assert_eq!(decoded.height(), height);
        assert_eq!(decoded.depth(), 8);
        assert_eq!(decoded.has_alpha_plane(), with_alpha);
        let out_dav1d = decoded.to_rgb_image(format).unwrap();
        let dav1d_pixels = out_dav1d.pixels_u8().unwrap();
        for (idx, (&orig, &got)) in src.iter().zip(dav1d_pixels.iter()).enumerate() {
            let diff = orig.abs_diff(got);
            if with_alpha && idx % 4 == 3 {
                assert_eq!(diff, 0, "8-bit alpha mismatch at byte {idx}");
            } else {
                assert!(
                    diff <= 3,
                    "8-bit channel mismatch at byte {idx}: orig={orig}, got={got}"
                );
            }
        }

        #[cfg(feature = "codec-aom-decode")]
        {
            let mut aom_dec = Decoder::new().unwrap();
            aom_dec
                .set_codec_choice(CodecChoice::Aom)
                .set_max_threads(1);
            let aom_decoded = aom_dec.read_memory(&encoded).unwrap();
            let out_aom = aom_decoded.to_rgb_image(format).unwrap();
            assert_eq!(
                out_aom.pixels_u8().unwrap(),
                dav1d_pixels,
                "AOM and dav1d 8-bit outputs must match identically"
            );
        }
    }

    // 10-bit RGB (YUV444) and direct YUV420 encoding.
    {
        let width = 16;
        let height = 10;
        let mut image = Image::new(width, height, 10, PixelFormat::Yuv444).unwrap();
        image.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Full);
        let src = make_pattern_u16(width, height, 10);
        let rgb = RgbImage::from_borrowed_u16(width, height, 10, RgbFormat::Rgb, &src, width * 6)
            .unwrap();
        image.from_rgb(&rgb).unwrap();

        let mut encoder = Encoder::new().unwrap();
        encoder
            .set_codec_choice(CodecChoice::Aom)
            .set_max_threads(1)
            .set_speed(SPEED_FASTEST)
            .unwrap()
            .set_quality(QUALITY_LOSSLESS)
            .unwrap();
        let encoded = encoder.write(&image).unwrap();
        assert!(peek_compatible_file_type(&encoded));

        let mut dav1d_dec = Decoder::new().unwrap();
        dav1d_dec
            .set_codec_choice(CodecChoice::Dav1d)
            .set_max_threads(1);
        let decoded = dav1d_dec.read_memory(&encoded).unwrap();
        assert_eq!(decoded.width(), width);
        assert_eq!(decoded.height(), height);
        assert_eq!(decoded.depth(), 10);
        let out_dav1d = decoded.to_rgb_image(RgbFormat::Rgb).unwrap();
        let dav1d_samples = out_dav1d.pixels_u16().unwrap();
        for (idx, (&orig, &got)) in src.iter().zip(dav1d_samples.iter()).enumerate() {
            assert!(
                orig.abs_diff(got) <= 4,
                "10-bit sample mismatch at {idx}: orig={orig}, got={got}"
            );
        }

        #[cfg(feature = "codec-aom-decode")]
        {
            let mut aom_dec = Decoder::new().unwrap();
            aom_dec
                .set_codec_choice(CodecChoice::Aom)
                .set_max_threads(1);
            let aom_decoded = aom_dec.read_memory(&encoded).unwrap();
            let out_aom = aom_decoded.to_rgb_image(RgbFormat::Rgb).unwrap();
            assert_eq!(
                out_aom.pixels_u16().unwrap(),
                dav1d_samples,
                "AOM and dav1d 10-bit outputs must match identically"
            );
        }
    }

    // 10-bit YUV420 planar encode.
    {
        let mut image = Image::new(12, 8, 10, PixelFormat::Yuv420).unwrap();
        image.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Limited);
        image.allocate_planes(Planes::YUV).unwrap();
        for y in 0..image.plane_height(Channel::Y) {
            image.plane_row_u16_mut(Channel::Y, y).unwrap().fill(600);
        }
        for ch in [Channel::U, Channel::V] {
            for y in 0..image.plane_height(ch) {
                image.plane_row_u16_mut(ch, y).unwrap().fill(512);
            }
        }
        let mut encoder = Encoder::new().unwrap();
        encoder
            .set_codec_choice(CodecChoice::Aom)
            .set_max_threads(1)
            .set_speed(SPEED_FASTEST)
            .unwrap()
            .set_quality(QUALITY_LOSSLESS)
            .unwrap();
        let encoded = encoder.write(&image).unwrap();
        assert!(peek_compatible_file_type(&encoded));

        let mut dav1d_dec = Decoder::new().unwrap();
        dav1d_dec
            .set_codec_choice(CodecChoice::Dav1d)
            .set_max_threads(1);
        let decoded = dav1d_dec.read_memory(&encoded).unwrap();
        assert_eq!(decoded.depth(), 10);
        assert_eq!(decoded.plane_row_u16(Channel::Y, 0).unwrap(), &[600; 12]);
        assert_eq!(decoded.plane_row_u16(Channel::U, 0).unwrap(), &[512; 6]);
        assert_eq!(decoded.plane_row_u16(Channel::V, 0).unwrap(), &[512; 6]);
    }
}

#[cfg(all(feature = "codec-aom-encode", not(feature = "codec-aom-decode")))]
#[test]
fn encode_only_rejects_aom_decode_while_auto_decodes_via_dav1d() {
    let mut image = Image::new(8, 8, 8, PixelFormat::Yuv444).unwrap();
    image.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Full);
    image.allocate_planes(Planes::YUV).unwrap();
    for y in 0..8 {
        image.plane_row_u8_mut(Channel::Y, y).unwrap().fill(160);
        image.plane_row_u8_mut(Channel::U, y).unwrap().fill(128);
        image.plane_row_u8_mut(Channel::V, y).unwrap().fill(128);
    }

    let mut encoder = Encoder::new().unwrap();
    encoder
        .set_codec_choice(CodecChoice::Aom)
        .set_max_threads(1)
        .set_speed(SPEED_FASTEST)
        .unwrap()
        .set_quality(QUALITY_LOSSLESS)
        .unwrap();
    let encoded = encoder.write(&image).unwrap();

    // Explicit AOM decode must fail with NoCodecAvailable.
    let mut aom_dec = Decoder::new().unwrap();
    aom_dec
        .set_codec_choice(CodecChoice::Aom)
        .set_max_threads(1);
    let err = aom_dec.read_memory(&encoded).unwrap_err();
    assert_eq!(err.code(), ErrorCode::NoCodecAvailable);

    // Auto codec choice still decodes via dav1d cleanly.
    let decoded = Decoder::decode_memory(&encoded).unwrap();
    assert_eq!(decoded.width(), 8);
    assert_eq!(decoded.height(), 8);
    assert_eq!(decoded.plane_row_u8(Channel::Y, 0).unwrap(), &[160; 8]);
}

#[cfg(feature = "codec-aom-decode")]
#[test]
fn aom_decodes_upstream_8bit_10bit_12bit_and_alpha_fixtures_identically_to_dav1d() {
    let fixtures = [
        ("draw_points_idat.avif", 8u32),
        ("colors_sdr_srgb.avif", 8u32),
        ("colors_hdr_srgb.avif", 10u32),
        ("colors-animated-12bpc-keyframes-0-2-3.avif", 12u32),
        ("abc_color_irot_alpha_irot.avif", 8u32),
    ];

    for (name, expected_depth) in fixtures {
        let bytes = std::fs::read(fixture_path(name))
            .unwrap_or_else(|e| panic!("failed to read fixture {name}: {e}"));
        assert!(peek_compatible_file_type(&bytes), "{name} should be valid AVIF");

        let mut aom_dec = Decoder::new().unwrap();
        aom_dec
            .set_codec_choice(CodecChoice::Aom)
            .set_max_threads(1);
        let aom_img = aom_dec
            .read_memory(&bytes)
            .unwrap_or_else(|e| panic!("AOM failed to decode {name}: {e}"));

        let mut dav1d_dec = Decoder::new().unwrap();
        dav1d_dec
            .set_codec_choice(CodecChoice::Dav1d)
            .set_max_threads(1);
        let dav1d_img = dav1d_dec
            .read_memory(&bytes)
            .unwrap_or_else(|e| panic!("dav1d failed to decode {name}: {e}"));

        assert_eq!(aom_img.width(), dav1d_img.width(), "{name} width");
        assert_eq!(aom_img.height(), dav1d_img.height(), "{name} height");
        assert_eq!(aom_img.depth(), expected_depth, "{name} depth");
        assert_eq!(aom_img.depth(), dav1d_img.depth(), "{name} depth match");
        assert_eq!(aom_img.yuv_format(), dav1d_img.yuv_format(), "{name} format");
        assert_eq!(
            aom_img.has_alpha_plane(),
            dav1d_img.has_alpha_plane(),
            "{name} alpha"
        );

        // Compare every decoded YUV(+A) plane row-for-row.
        for ch in [Channel::Y, Channel::U, Channel::V, Channel::A] {
            let h = aom_img.plane_height(ch);
            assert_eq!(h, dav1d_img.plane_height(ch), "{name} plane {ch:?} height");
            for y in 0..h {
                if aom_img.uses_u16() {
                    assert_eq!(
                        aom_img.plane_row_u16(ch, y),
                        dav1d_img.plane_row_u16(ch, y),
                        "{name} plane {ch:?} row {y}"
                    );
                } else {
                    assert_eq!(
                        aom_img.plane_row_u8(ch, y),
                        dav1d_img.plane_row_u8(ch, y),
                        "{name} plane {ch:?} row {y}"
                    );
                }
            }
        }

        // Compare converted RGB/RGBA output pixels byte-for-byte.
        let rgb_fmt = if aom_img.has_alpha_plane() {
            RgbFormat::Rgba
        } else {
            RgbFormat::Rgb
        };
        let aom_rgb = aom_img.to_rgb_image(rgb_fmt).unwrap();
        let dav1d_rgb = dav1d_img.to_rgb_image(rgb_fmt).unwrap();
        if aom_img.uses_u16() {
            assert_eq!(
                aom_rgb.pixels_u16().unwrap(),
                dav1d_rgb.pixels_u16().unwrap(),
                "{name} 16-bit RGB mismatch"
            );
        } else {
            assert_eq!(
                aom_rgb.pixels_u8().unwrap(),
                dav1d_rgb.pixels_u8().unwrap(),
                "{name} 8-bit RGB mismatch"
            );
        }
    }
}

#[cfg(all(feature = "codec-aom-decode", not(feature = "codec-aom-encode")))]
#[test]
fn decode_only_rejects_aom_encode() {
    let mut image = Image::new(8, 8, 8, PixelFormat::Yuv444).unwrap();
    image.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Full);
    image.allocate_planes(Planes::YUV).unwrap();

    // Explicit AOM encode must fail with NoCodecAvailable.
    let mut aom_enc = Encoder::new().unwrap();
    aom_enc
        .set_codec_choice(CodecChoice::Aom)
        .set_max_threads(1);
    let err = aom_enc.write(&image).unwrap_err();
    assert_eq!(err.code(), ErrorCode::NoCodecAvailable);

    // Auto encode has no other encoder to fall back to.
    let mut auto_enc = Encoder::new().unwrap();
    auto_enc
        .set_codec_choice(CodecChoice::Auto)
        .set_max_threads(1);
    let auto_err = auto_enc.write(&image).unwrap_err();
    assert_eq!(auto_err.code(), ErrorCode::NoCodecAvailable);
}

#[test]
fn engines_outside_the_port_are_not_available() {
    for choice in [
        CodecChoice::Libgav1,
        CodecChoice::Rav1e,
        CodecChoice::Svt,
        CodecChoice::Avm,
    ] {
        assert_eq!(choice.decode_name(), None, "{choice:?}");
        assert_eq!(choice.encode_name(), None, "{choice:?}");
    }
}

#[cfg(feature = "codec-aom-encode")]
#[test]
fn aom_vmaf_tuning_and_model_path_options_match_adr_0057() {
    let mut image = Image::new(64, 64, 8, PixelFormat::Yuv420).unwrap();
    image.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Full);
    image.allocate_planes(Planes::YUV).unwrap();
    let pixels = make_pattern_u8(64, 64, false);
    let rgb = RgbImage::from_borrowed_u8(64, 64, RgbFormat::Rgb, &pixels, 64 * 3).unwrap();
    image.from_rgb(&rgb).unwrap();

    // Under ADR 0057 (`CONFIG_TUNE_VMAF=0`), requesting any VMAF tuning mode
    // or `vmaf-model-path` must fail with `InvalidCodecSpecificOption`.
    for (key, value) in [
        ("tune", "vmaf_with_preprocessing"),
        ("tune", "vmaf_without_preprocessing"),
        ("tune", "vmaf"),
        ("tune", "vmaf_neg"),
        ("vmaf-model-path", "/usr/local/share/model/vmaf_v0.6.1.json"),
        ("vmaf-model-path", "/nonexistent/vmaf_float_v0.6.1.json"),
    ] {
        let mut enc = Encoder::new().unwrap();
        enc.set_codec_choice(CodecChoice::Aom)
            .set_max_threads(2)
            .set_speed(SPEED_FASTEST)
            .unwrap()
            .set_quality(70)
            .unwrap();
        enc.set_codec_specific_option(key, Some(value)).unwrap();
        let err = enc.write(&image).unwrap_err();
        assert_eq!(
            err.code(),
            ErrorCode::InvalidCodecSpecificOption,
            "expected InvalidCodecSpecificOption for {key}={value}, got {err:?}"
        );
    }

    // Supported non-VMAF tuning modes must encode cleanly under multi-threading.
    for tune in ["psnr", "ssim", "iq", "ssimulacra2"] {
        let mut enc = Encoder::new().unwrap();
        enc.set_codec_choice(CodecChoice::Aom)
            .set_max_threads(2)
            .set_speed(SPEED_FASTEST)
            .unwrap()
            .set_quality(70)
            .unwrap();
        enc.set_codec_specific_option("tune", Some(tune)).unwrap();
        let encoded = enc.write(&image).unwrap_or_else(|e| {
            panic!("expected tune={tune} to encode cleanly, got {e:?}");
        });
        assert!(!encoded.is_empty(), "empty AVIF output for tune={tune}");
    }
}
