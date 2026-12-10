// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Encoder step 4 (issue #115): Alpha and extra channels with VarDCT —
// subsampled extra channels (`dim_shift` 0..=3) and `ec_resampling` (default,
// 1, 2, 4, 8, and `already_downsampled`), VarDCT + alpha/extra channels across
// efforts 1–10 (including Modular tree learning, palettes, Squeeze, lossy
// extra-channel quantization, negative/zero/positive `ec_distance`,
// `SimplifyInvisible` on `linear_storage` at e8–e10, `keep_invisible`,
// `responsive`, `lossy_palette`), black / CMYK channels combined with alpha
// and other extra channels, and every upstream differential case named in
// #115's gate (`encode_test`, `jxl_test`, `roundtrip_test`).

use super::{
    alpha_history, bits, compare, compare_admitted, compare_counted, compare_counted_with, driver,
    encoded_bytes, original_runs_and_probes, output_schedule, run,
};
use crate::decoder_public;
use crate::encoder_step1::get_some_test_image;
use jxl::jxl::alpha::premultiply_alpha;
use jxl::jxl::base::status::status_code;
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
use jxl::jxl::enc_external_image::convert_from_external_plane_no_size_check;
use jxl::jxl::enc_fields::write_codestream_headers;
use jxl::jxl::enc_frame::{FrameInfo, params_post_init};
use jxl::jxl::enc_frame_vardct::encode_frame_image_bundle;
use jxl::jxl::enc_icc_codec::write_icc;
use jxl::jxl::enc_params::CompressParams;
use jxl::jxl::encode::{self as api, JxlEncoderStatus};
use jxl::jxl::image::{Image3F, Plane};
use jxl::jxl::image_bundle::ImageBundle;
use jxl::jxl::image_metadata::CodecMetadata;
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::encoder_step1::helpers::{
    Encoded, JxlCompressParams, PackedColor, PackedPixelFile, encode_image_jxl,
};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/encoder-step1")
        .join(name)
}

fn read_data_hex(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(rel);
    driver::hex(&std::fs::read(path).expect("fixture must exist"))
}

fn str_hex(s: &str) -> String {
    if s.is_empty() {
        "-".into()
    } else {
        driver::hex(s.as_bytes())
    }
}

/// Subsampled extra channels (`dim_shift` 0..=3) and `ec_resampling` (default
/// `-1`, 1, 2, 4, 8, with `resampling` 1/2/4/8 and `already_downsampled`), in
/// VarDCT (XYB and original-profile) and Modular, with alpha (straight and
/// premultiplied) and non-alpha extra channels (depth, spot color, thermal,
/// black), mixed `dim_shift` across multiple extra channels, plus rejections
/// (`ec_resampling < 1 << dim_shift`, `dim_shift >= 4`, `dim_shift = 40`), and
/// decode-back parity against the original public decoder.
#[test]
fn public_encoder_vardct_dim_shift_and_ec_resampling_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut admitted = Vec::new();
    let mut decode_requests = Vec::new();
    let mut rejections = Vec::new();

    // 1. Valid dim_shift (1, 2, 3) with matching or larger ec_resampling (2, 4, 8)
    // and default ec_resampling (-1 inheriting resampling), in VarDCT and Modular.
    type DimShiftCase = (usize, usize, bool, u32, i32, i32, u32, bool, &'static str);
    let valid_cases: &[DimShiftCase] = &[
        // (w, h, gray, dim_shift, resampling, ec_resampling, ec_type, modular, extra_settings)
        (1, 1, false, 1, 1, 2, 0, false, ""),
        (7, 7, true, 1, 1, 2, 0, false, ""),
        (17, 19, false, 1, 1, 2, 0, false, ""),
        (63, 129, false, 1, 1, 2, 0, false, ""),
        (63, 129, false, 1, 1, 4, 0, false, ""),
        (63, 129, false, 1, 1, 8, 1, false, ""),
        (63, 129, false, 2, 1, 4, 0, false, ""),
        (63, 129, false, 2, 1, 8, 6, false, ""),
        (63, 129, false, 3, 1, 8, 2, false, ""),
        // Default ec_resampling (-1) inherits resampling (2, 4, 8).
        (64, 48, false, 1, 2, -1, 0, false, ""),
        (64, 48, true, 2, 4, -1, 0, false, ""),
        (64, 48, false, 3, 8, -1, 0, false, ""),
        // Premultiplied alpha and lossy extra channel with dim_shift > 0.
        (48, 36, false, 1, 1, 2, 0, false, " D0,0,1065353216"),
        (48, 36, false, 2, 2, 4, 0, false, " o0,0,5 D0,0,1056964608"),
        // Multi-group size (257x255) with dim_shift > 0 (takes one-shot since ec_resampling != 1).
        (257, 255, false, 1, 1, 2, 0, false, ""),
        // Modular lossless with dim_shift > 0 and ec_resampling.
        (33, 29, false, 1, 1, 2, 0, true, " y0,1"),
        (33, 29, false, 2, 1, 4, 1, true, " y0,1"),
    ];

    let spot = [bits(1.0), bits(0.25), 0, bits(0.5)];
    for (idx, &(w, h, gray, dim_shift, resampling, ec_resampling, ec_type, modular, extra_s)) in
        valid_cases.iter().enumerate()
    {
        let color_ch = if gray { 1 } else { 3 };
        let orig = usize::from(modular);
        let mut info = format!("Bw:{w},h:{h},ec:1,orig:{orig}");
        if gray {
            info.push_str(",c:1");
        }
        let premul = usize::from(ec_type == 0 && idx == 12);
        let k_op = format!(
            "K0,{ec_type},8,0,{dim_shift},{premul},0,{},{},{},{}",
            spot[0], spot[1], spot[2], spot[3]
        );
        let mut settings = String::new();
        if !modular {
            settings.push_str(&format!(" d0,{}", bits(1.0)));
        }
        if resampling != 1 {
            settings.push_str(&format!(" o0,2,{resampling}"));
        }
        if ec_resampling != -1 {
            settings.push_str(&format!(" o0,3,{ec_resampling}"));
        }
        settings.push_str(extra_s);
        let color_size = w * h * color_ch;
        let ec_size = w * h;
        let content = 1 + (idx % 4) + 16 * 2;
        let script = format!(
            "{info} G{} {k_op} s-{settings} a0,{color_ch},2,0,0,{color_size},{content},{w},{h} \
             E0,1,2,0,0,{ec_size},0,{content},{w},{h} Z {}",
            u8::from(gray),
            output_schedule(w * h * (color_ch + 1) * 4 + 4096)
        );
        let req = run(0, 0, &script);
        if idx < 10 || idx == 14 || idx == 15 {
            let file = driver::hex(&encoded_bytes(&req));
            let dec_ch = color_ch + usize::from(ec_type == 0);
            decode_requests.push(format!(
                "dpub-run 0 0 {file} s5184 F{dec_ch}.2.0.0.0 L1,1000000,0,1000,1"
            ));
        }
        admitted.push(req);
    }

    // 2. Mixed dim_shift across multiple extra channels (ec0 dim_shift=0 alpha,
    // ec1 dim_shift=1 depth, ec2 dim_shift=1 thermal) with ec_resampling=2 and 4.
    for &(w, h, ec_resamp) in &[(33, 29, 2), (63, 129, 4)] {
        let script = format!(
            "Bw:{w},h:{h},ec:3,ab:8 G0 \
             K0,0,8,0,0,0,0,0,0,0,0 \
             K1,1,8,0,1,0,0,0,0,0,0 n1,{} \
             K2,6,8,0,1,0,0,0,0,0,0 n2,{} \
             s- d0,{} o0,3,{ec_resamp} \
             a0,4,2,0,0,{},36,{w},{h} \
             E0,1,2,0,0,{},1,35,{w},{h} \
             E0,1,2,0,0,{},2,34,{w},{h} Z {}",
            str_hex("depth"),
            str_hex("thermal"),
            bits(1.0),
            w * h * 4,
            w * h,
            w * h,
            output_schedule(w * h * 24 + 4096)
        );
        let req = run(0, 0, &script);
        let file = driver::hex(&encoded_bytes(&req));
        decode_requests.push(format!(
            "dpub-run 0 0 {file} s5184 F4.2.0.0.0 L1,1000000,0,1000,1"
        ));
        admitted.push(req);
    }

    // 3. already_downsampled with resampling=2, ec_resampling=2 and dim_shift=1.
    {
        let (w, h) = (64usize, 48usize);
        let (in_w, in_h) = (w / 2, h / 2);
        let script = format!(
            "Bw:{w},h:{h},ec:1 G0 K0,0,8,0,1,0,0,0,0,0,0 \
             s- d0,{} o0,2,2 o0,3,2 o0,4,1 \
             a0,4,2,0,0,{},36,{in_w},{in_h} Z {}",
            bits(1.0),
            in_w * in_h * 4,
            output_schedule(w * h * 16 + 4096)
        );
        admitted.push(run(0, 0, &script));
    }

    // 4. Rejections: ec_resampling < (1 << dim_shift) and dim_shift > 3 (up to 31,
    // the largest shift defined in C++ `1U << dim_shift` in image_metadata.cc:235).
    for (dim_shift, ec_resampling) in [(1u32, 1i32), (2, 2), (3, 4), (4, 8), (8, 8), (31, 1)] {
        let script = format!(
            "Bw:16,h:16,ec:1 G0 K0,0,8,0,{dim_shift},0,0,0,0,0,0 \
             s- d0,{} o0,3,{ec_resampling} a0,4,2,0,0,1024,36,16,16 Z p4096 S",
            bits(1.0)
        );
        rejections.push(run(0, 0, &script));
    }

    compare_admitted("vardct-dim-shift-ec-resampling", admitted);
    decoder_public::compare("vardct-dim-shift-decode-back", decode_requests);
    let rej_count = rejections.len();
    let rej_exact = compare_counted("vardct-dim-shift-rejections", rejections);
    assert_eq!(
        rej_exact, rej_count,
        "every dim_shift rejection matches without admission"
    );

    // `dim_shift >= 32` (such as 40) triggers C++ UB in upstream's `1U << dim_shift`
    // (`image_metadata.cc:235`) under UBSan; verify the Rust encoder rejects it
    // cleanly without shift overflow or panic.
    let ub_script = format!(
        "0 0 Bw:16,h:16,ec:1 G0 K0,0,8,0,40,0,0,0,0,0,0 \
         s- d0,{} o0,3,1 a0,4,2,0,0,1024,36,16,16 Z p4096 S",
        bits(1.0)
    );
    let ub_obs = driver::observe(&mut ub_script.split_whitespace());
    assert!(
        ub_obs.text.contains(" p:1,"),
        "Rust must reject dim_shift=40 cleanly during ProcessOutput: {}",
        ub_obs.text
    );
}

/// VarDCT + alpha & extra channels across efforts e1–e10 (covering e2–e9
/// Modular tree learning, palettes, Squeeze, lossy extra-channel quantization,
/// `SimplifyInvisible` on `linear_storage` at e8–e10, negative/zero/positive
/// `ec_distance` on alpha and non-alpha channels, `keep_invisible`,
/// `disable_perceptual_optimizations`, `responsive`, `lossy_palette`, and
/// black/CMYK channels combined with alpha and other extra channels in XYB and
/// original-profile VarDCT, one-shot and streaming).
#[test]
fn public_encoder_vardct_alpha_efforts_and_black_channel_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();

    // 1. VarDCT + translucent alpha across efforts 1..=10 (lossless alpha & lossy alpha).
    // Efforts 8..=10 allocate linear_storage, exercising SimplifyInvisible on both
    // color and linear_storage.
    for effort in 1..=10 {
        let (w, h) = if effort >= 10 {
            (16, 16)
        } else if effort >= 8 {
            (24, 24)
        } else {
            (48, 36)
        };
        let prefix = if effort >= 10 { "A " } else { "" };
        // Lossless alpha, straight (triggers SimplifyInvisible on transparent stripes, alpha_mode=2).
        requests.push(run(
            0,
            0,
            &format!(
                "{prefix}{}",
                alpha_history(
                    w,
                    h,
                    effort % 3 == 0,
                    effort % 2,
                    4,
                    2,
                    1.0,
                    effort,
                    false,
                    "",
                    &format!(" o0,0,{effort}"),
                )
            ),
        ));
        // Lossy alpha (ec_distance = 1.0 and -1.0 inheriting frame distance).
        let ec_dist = if effort % 2 == 0 { -1.0f32 } else { 1.0f32 };
        requests.push(run(
            0,
            0,
            &format!(
                "{prefix}{}",
                alpha_history(
                    w,
                    h,
                    false,
                    0,
                    2,
                    2,
                    1.5,
                    effort,
                    false,
                    "",
                    &format!(" o0,0,{effort} D0,0,{}", bits(ec_dist)),
                )
            ),
        ));
    }

    // 2. Extra Modular/alpha settings alongside VarDCT: responsive=1, lossy_palette=1,
    // disable_perceptual_optimizations=1, MA tree learning percent, predictors, nb_prev_channels,
    // negative/zero/positive ec_distance on multiple non-alpha extra channels with names.
    // Note: upstream `enc_heuristics.cc` allocates `initial_quant_masking1x1` at
    // `(frame_dim.xsize, frame_dim.ysize)` when `disable_perceptual_optimizations=true`
    // while `enc_ac_strategy.cc` only bounds-checks `x`, so C++ over-reads past the
    // plane if `ysize % 8 != 0`. Use `37x32` for oracle parity (matching upstream's
    // `flower.png` 2268x1512 where `xsize % 8 != 0` and `ysize % 8 == 0`).
    for &(w, h, extra_info, extra_settings) in &[
        (37, 29, "", " o0,16,1"),
        (37, 29, "", " o0,23,1 o0,22,1024"),
        (37, 32, ",orig:1", " o0,39,1"),
        (37, 29, "", " o0,27,6 o0,29,2 f0,28,1112014848"),
        (37, 29, "", " o0,12,1 D0,0,3212836864"), // ec_distance = -1.0 (inherit frame distance)
        (37, 29, "", " o0,12,0 D0,0,0"),          // ec_distance = 0.0 (explicit lossless)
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

    // Multiple named extra channels (alpha + depth + spot + thermal) with mixed
    // lossless (0.0), explicit lossy (0.5, 2.0), and inherited (-1.0) distances.
    {
        let (w, h) = (39usize, 31usize);
        let spot = [bits(0.8), bits(0.2), bits(0.4), bits(0.6)];
        let script = format!(
            "Bw:{w},h:{h},ec:4,ab:8 G0 \
             n0,{} \
             K1,1,12,0,0,0,0,0,0,0,0 n1,{} \
             K2,2,8,0,0,0,0,{},{},{},{} n2,{} \
             K3,6,10,0,0,0,0,0,0,0,0 n3,{} \
             s- d0,{} D0,0,0 D0,1,{} D0,2,{} D0,3,{} \
             a0,4,2,0,0,{},36,{w},{h} \
             E0,1,2,0,0,{},1,35,{w},{h} \
             E0,1,2,0,0,{},2,34,{w},{h} \
             E0,1,2,0,0,{},3,33,{w},{h} Z {}",
            str_hex("alpha_main"),
            str_hex("depth_map"),
            spot[0],
            spot[1],
            spot[2],
            spot[3],
            str_hex("pantone_spot"),
            str_hex("thermal_ir"),
            bits(1.2),
            bits(0.5),
            bits(-1.0),
            bits(2.0),
            w * h * 4,
            w * h,
            w * h,
            w * h,
            output_schedule(w * h * 32 + 4096)
        );
        requests.push(run(0, 0, &script));
    }

    // 3. Black / CMYK extra channel in VarDCT combined with alpha (straight &
    // premultiplied), depth, and thermal extra channels, in both XYB (orig:0)
    // and original-profile (orig:1), lossless and lossy extra-channel distance,
    // one-shot and streaming (>8 groups: 768x768).
    let cmyk_icc = read_data_hex("encoder-color/CGATS001Compat-v2-micro.icc");
    for orig in [0u8, 1] {
        for premul in [0u8, 1] {
            let (w, h) = (33usize, 29usize);
            let ec_dist = if premul == 1 {
                format!(" D0,0,{} D0,1,{}", bits(0.5), bits(1.0))
            } else {
                String::new()
            };
            let script = format!(
                "Bw:{w},h:{h},ec:3,ab:8,apre:{premul},orig:{orig} \
                 K0,0,8,0,0,{premul},0,0,0,0,0 n0,{} \
                 K1,4,8,0,0,0,0,0,0,0,0 n1,{} \
                 K2,1,8,0,0,0,0,0,0,0,0 n2,{} \
                 M Q{cmyk_icc} s- d0,{}{ec_dist} \
                 a0,4,2,0,0,{},36,{w},{h} \
                 E0,1,2,0,0,{},1,35,{w},{h} \
                 E0,1,2,0,0,{},2,34,{w},{h} Z {}",
                str_hex("alpha"),
                str_hex("black"),
                str_hex("depth"),
                bits(1.0),
                w * h * 4,
                w * h,
                w * h,
                output_schedule(w * h * 24 + cmyk_icc.len() + 8192)
            );
            requests.push(run(0, 0, &script));
        }
    }
    // Streaming (>8 groups) CMYK + alpha (lossless extra channels, XYB).
    {
        let (w, h) = (768usize, 768usize);
        let script = format!(
            "Bw:{w},h:{h},ec:2,ab:8,orig:0 \
             K1,4,8,0,0,0,0,0,0,0,0 n1,{} \
             M Q{cmyk_icc} s- d0,{} \
             a0,4,2,0,0,{},36,{w},{h} \
             E0,1,2,0,0,{},1,35,{w},{h} Z {}",
            str_hex("k_channel"),
            bits(1.5),
            w * h * 4,
            w * h,
            output_schedule(w * h * 20 + cmyk_icc.len() + 16384)
        );
        requests.push(run(0, 0, &script));
    }

    compare_admitted("vardct-alpha-efforts-and-black", requests);
}

/// Helper: upstream `encode_test.cc` `VerifyFrameEncoding` history (RGBA16 BE
/// `GetSomeTestImage`, level 10, gray color rejection -> RGB color -> 1ch frame
/// rejection -> 4ch frame -> `ProcessEncoder`).
fn verify_frame_encoding_script(
    xsize: usize,
    ysize: usize,
    pixels_hex: &str,
    prefix: &str,
    settings_ops: &str,
    uses_original_profile: bool,
) -> String {
    let orig = u8::from(uses_original_profile);
    let size = xsize * ysize * 8;
    format!(
        "{prefix}s-{settings_ops} L10 Bw:{xsize},h:{ysize},bits:16,ec:1,ab:16,orig:{orig} \
         G1 G0 a0,1,3,2,0,{size},x{pixels_hex} a0,4,3,2,0,{size},x{pixels_hex} Z P64"
    )
}

/// Upstream `encode_test.cc` cases named in issue #115's gate:
/// - `DefaultAllocTest`
/// - `AddFrameBeforeBasicInfoTest`
/// - `AddFrameAfterCloseInputTest`
/// - `FrameEncodingTest`
/// - `EncoderResetTest`
/// - `BasicInfoTest` (with decode-back verification)
/// - `StripAlphaSetting` (opaque/transparent x strip_alpha -1/0/1/2 x d=1.0/0.0,
///   metadata box, single-frame animation, undeclared alpha, float32 exactness,
///   and multi-frame prefix check)
/// - `FrameSettingsTest` (all admitted sub-blocks: effort 5, option bounds
///   sweep, lossless, distance 0.5, negative distance rejection, decoding speed
///   2, group order 1 + center_x 5, photon noise 1777.777, palette/lossy_palette,
///   modular options, JPEG recon CfL 0/1; plus progressive sub-block admission).
#[test]
fn upstream_encode_test_step4_cases_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let pixels_63x129 = driver::hex(&get_some_test_image(63, 129, 4, 0));
    let pixels_64x64 = driver::hex(&get_some_test_image(64, 64, 4, 0));
    let pixels_50x200 = driver::hex(&get_some_test_image(50, 200, 4, 0));
    let pixels_157x77 = driver::hex(&get_some_test_image(157, 77, 4, 0));
    let pixels_1x1 = driver::hex(&get_some_test_image(1, 1, 4, 0));

    let mut exact_requests = Vec::new();
    let mut decode_requests = Vec::new();

    // 1. DefaultAllocTest.
    exact_requests.push(run(0, 0, "S"));

    // 2. AddFrameBeforeBasicInfoTest (64x64 RGBA16 BE).
    exact_requests.push(run(
        0,
        0,
        &format!(
            "G0 s- a0,4,3,2,0,{},x{pixels_64x64} S",
            pixels_64x64.len() / 2
        ),
    ));

    // 3. AddFrameAfterCloseInputTest (64x64 RGBA16 BE).
    exact_requests.push(run(
        0,
        0,
        &format!(
            "Z L10 Bw:64,h:64,bits:16,ec:1,ab:16 G0 s- a0,4,3,2,0,{},x{pixels_64x64} S",
            pixels_64x64.len() / 2
        ),
    ));

    // 4. FrameEncodingTest (63x129 RGBA16 BE).
    exact_requests.push(run(
        0,
        0,
        &verify_frame_encoding_script(63, 129, &pixels_63x129, "", "", false),
    ));

    // 5. EncoderResetTest: VerifyFrameEncoding(50, 200) -> Reset -> VerifyFrameEncoding(157, 77).
    exact_requests.push(run(
        0,
        0,
        &format!(
            "{} x {}",
            verify_frame_encoding_script(50, 200, &pixels_50x200, "", "", false),
            verify_frame_encoding_script(157, 77, &pixels_157x77, "", "", false),
        ),
    ));

    // 6. BasicInfoTest (1x1 RGBA16 BE, have_animation=1, tps=55/77, num_loops=10,
    // have_timecodes=1, intensity_target=123.4, min_nits=5.0, linear_below=12.7,
    // orientation=Rotate90CW (6), intrinsic=88x99, level 10, CloseFrames).
    let basic_info_req = run(
        0,
        0,
        &format!(
            "s- L10 Bw:1,h:1,bits:16,ec:1,ab:16,orig:0,anim:1,it:{},mn:{},lb:{},or:6,ix:88,iy:99,tn:55,td:77,nl:10,tc:1 \
             G0 a0,4,3,2,0,8,x{pixels_1x1} F P64",
            bits(123.4),
            bits(5.0),
            bits(12.7),
        ),
    );
    exact_requests.push(basic_info_req.clone());

    // 7. FrameSettingsTest (all admitted sub-blocks).
    // 7a. Effort 5.
    exact_requests.push(run(
        0,
        0,
        &verify_frame_encoding_script(63, 129, &pixels_63x129, "", " o0,0,5", false),
    ));
    // 7b. Option bounds check + expert effort 11 + float options + VerifyFrameEncoding.
    {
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
        let mut bounds_ops = String::from("s-");
        for &(id, low, high, ok) in &OPTIONS {
            write!(
                bounds_ops,
                " o0,{id},{low} o0,{id},{high} f0,{id},{} o0,{id},{ok}",
                bits(1.0)
            )
            .unwrap();
        }
        // Effort 11 before/after expert options, FILL_ENUM (65535), float options.
        write!(
            bounds_ops,
            " o0,0,11 A o0,0,11 o0,65535,0 f0,65535,0 \
             f0,5,{} f0,5,{} \
             f0,28,{} f0,28,{} f0,28,{} \
             f0,20,{} f0,20,{} f0,20,{} \
             f0,21,{} f0,21,{} f0,21,{} \
             o0,21,50 o0,5,50 S",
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
        exact_requests.push(run(0, 0, &bounds_ops));
    }
    // 7c. Lossless.
    exact_requests.push(run(
        0,
        0,
        &verify_frame_encoding_script(63, 129, &pixels_63x129, "", " y0,1", true),
    ));
    // 7d. Distance 0.5.
    exact_requests.push(run(
        0,
        0,
        &verify_frame_encoding_script(
            63,
            129,
            &pixels_63x129,
            "",
            &format!(" d0,{}", bits(0.5)),
            false,
        ),
    ));
    // 7e. Negative distance rejection.
    exact_requests.push(run(0, 0, &format!("s- d0,{} S", bits(-1.0))));
    // 7f. Decoding speed 2.
    exact_requests.push(run(
        0,
        0,
        &verify_frame_encoding_script(63, 129, &pixels_63x129, "", " o0,1,2", false),
    ));
    // 7g. Group order 1 + center_x 5 (63x129 has 1 group -> admitted!).
    exact_requests.push(run(
        0,
        0,
        &verify_frame_encoding_script(
            63,
            129,
            &pixels_63x129,
            "",
            " o0,13,100 o0,13,1 o0,14,5",
            false,
        ),
    ));
    // 7h. Photon noise 1777.777.
    exact_requests.push(run(
        0,
        0,
        &verify_frame_encoding_script(
            63,
            129,
            &pixels_63x129,
            "",
            &format!(" f0,5,{}", bits(1777.777)),
            false,
        ),
    ));
    // 7i. Palette / channel_colors / lossy_palette = 1.
    exact_requests.push(run(
        0,
        0,
        &verify_frame_encoding_script(
            63,
            129,
            &pixels_63x129,
            "",
            &format!(
                " f0,20,{} f0,21,{} o0,22,70000 o0,23,1",
                bits(55.0),
                bits(25.0)
            ),
            false,
        ),
    ));
    // 7j. Modular options (colorspace=30, group_size=2, predictor=14, ma_tree=77%, nb_prev=7).
    exact_requests.push(run(
        0,
        0,
        &verify_frame_encoding_script(
            63,
            129,
            &pixels_63x129,
            "",
            &format!(" o0,25,30 o0,26,2 o0,27,14 f0,28,{} o0,29,7", bits(77.0)),
            false,
        ),
    ));
    // 7k. JPEG recon CfL 0 and 1.
    for cfl in [0, 1] {
        exact_requests.push(run(
            0,
            0,
            &verify_frame_encoding_script(
                63,
                129,
                &pixels_63x129,
                "",
                &format!(" o0,30,{cfl}"),
                false,
            ),
        ));
    }

    // 8. StripAlphaSetting (all single-frame + undeclared + float32 exactness cases).
    let make_strip_pixels = |opaque: bool| -> String {
        let mut p = vec![0u8; 16 * 16 * 4];
        for y in 0..16 {
            for x in 0..16 {
                let idx = (y * 16 + x) * 4;
                p[idx] = 120;
                p[idx + 1] = 130;
                p[idx + 2] = 140;
                p[idx + 3] = if opaque || !(x == 0 && y == 0) {
                    255
                } else {
                    128
                };
            }
        }
        driver::hex(&p)
    };
    let strip_opaque_hex = make_strip_pixels(true);
    let strip_trans_hex = make_strip_pixels(false);

    let strip_single_cases: &[(bool, i32, f32, bool, bool, u32)] = &[
        // (opaque, strip_alpha, distance, animation, with_box, expected_num_ec)
        (true, -1, 1.0, false, false, 0),
        (true, -1, 0.0, false, false, 1),
        (true, 0, 1.0, false, false, 1),
        (true, 2, 0.0, false, false, 0),
        (true, 1, 0.0, false, false, 0),
        (false, -1, 1.0, false, false, 1),
        (false, 2, 1.0, false, false, 1),
        (false, 1, 1.0, false, false, 0),
        (true, -1, 1.0, false, true, 0),
        (true, 0, 1.0, false, true, 1),
        (true, -1, 1.0, true, false, 1),
        (true, 2, 1.0, true, false, 1),
        (true, 1, 1.0, true, false, 0),
    ];
    let mut strip_checks = Vec::new();
    for &(opaque, strip_alpha, dist, anim, with_box, expected_ec) in strip_single_cases {
        let px = if opaque {
            &strip_opaque_hex
        } else {
            &strip_trans_hex
        };
        let orig = u8::from(dist == 0.0);
        let anim_f = if anim { ",anim:1" } else { "" };
        let dist_op = if dist == 0.0 {
            "y0,1".to_string()
        } else {
            format!("d0,{}", bits(dist))
        };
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
        let req = run(
            0,
            0,
            &format!(
                "s- {dist_op} Bw:16,h:16,bits:8,ec:1,ab:8,orig:{orig}{anim_f} G0 \
                 K0,0,8,0,0,0,0,0,0,0,0{strip_op}{box_op} \
                 a0,4,2,0,0,1024,x{px} F P64"
            ),
        );
        strip_checks.push((exact_requests.len(), expected_ec));
        exact_requests.push(req);
    }

    // StripAlphaSetting undeclared alpha (num_extra_channels=0, RGBA8 input).
    let undeclared_px = driver::hex(&vec![255u8; 16 * 16 * 4]);
    for strip_alpha in [1, 0, 2, -1] {
        let strip_op = if strip_alpha == -1 {
            String::new()
        } else {
            format!(" o0,41,{strip_alpha}")
        };
        exact_requests.push(run(
            0,
            0,
            &format!("s- Bw:16,h:16,ec:0 G0{strip_op} a0,4,2,0,0,1024,x{undeclared_px} S"),
        ));
    }

    // StripAlphaSetting float32 alpha exactness (1.0f stripped, 0.999995f kept).
    for (alpha_val, expected_ec) in [(1.0f32, 0u32), (0.999_995f32, 1u32)] {
        let mut bytes = Vec::with_capacity(16 * 16 * 4 * 4);
        for _ in 0..(16 * 16) {
            bytes.extend_from_slice(&0.5f32.to_ne_bytes());
            bytes.extend_from_slice(&0.5f32.to_ne_bytes());
            bytes.extend_from_slice(&0.5f32.to_ne_bytes());
            bytes.extend_from_slice(&alpha_val.to_ne_bytes());
        }
        let px = driver::hex(&bytes);
        let req = run(
            0,
            0,
            &format!(
                "s- d0,{} Bw:16,h:16,bits:32,exp:8,ec:1,ab:32,aexp:8 G0 \
                 K0,0,32,8,0,0,0,0,0,0,0 o0,41,2 a0,4,0,0,0,4096,x{px} F P64",
                bits(1.0)
            ),
        );
        strip_checks.push((exact_requests.len(), expected_ec));
        exact_requests.push(req);
    }

    let originals = original_runs_and_probes(&exact_requests);
    let total_exact = exact_requests.len();
    let matched = compare_counted_with(
        "upstream-encode-test-step4",
        exact_requests.clone(),
        Some(originals),
    );
    assert_eq!(
        matched, total_exact,
        "every admitted upstream encode_test step-4 history is exact"
    );

    // Decode-back verification for BasicInfoTest (with KeepOrientation=1 -> 'k1'
    // via decoder public) and every StripAlphaSetting encoded file (asserting
    // exact decoded num_extra_channels!).
    let extract_p_bytes = |req: &str| -> String {
        let mut args = req.split_whitespace();
        assert_eq!(args.next(), Some("epub-run"));
        let obs = driver::observe(&mut args);
        let field = obs
            .text
            .split(' ')
            .find_map(|f| f.strip_prefix("P:"))
            .expect("ProcessEncoder output");
        let (_, hex_and_err) = field.split_once(';').unwrap();
        hex_and_err.split('/').next().unwrap().to_string()
    };

    // FrameEncodingTest & BasicInfoTest decode-back.
    let frame_enc_file = extract_p_bytes(&exact_requests[3]);
    decode_requests.push(format!(
        "dpub-run 0 0 {frame_enc_file} s5184 F4.3.2.0.0 L1,1000000,0,1000,1"
    ));
    let basic_info_file = extract_p_bytes(&basic_info_req);
    decode_requests.push(format!(
        "dpub-run 0 0 {basic_info_file} k1 s64 L1,1000000,0,1000,1"
    ));

    for (req_idx, expected_ec) in strip_checks {
        let file_hex = extract_p_bytes(&exact_requests[req_idx]);
        let file_bytes = driver::unhex(&file_hex);
        // Decode basic info with the Rust public decoder and verify num_extra_channels!
        // SAFETY: Default memory manager; destroyed below.
        let dec_ptr = unsafe { jxl::jxl::decode::jxl_decoder_create(std::ptr::null()) };
        assert!(!dec_ptr.is_null());
        // SAFETY: Live decoder; `file_bytes` outlives decoding.
        let info = unsafe {
            let dec = &mut *dec_ptr;
            assert_eq!(
                jxl::jxl::decode::jxl_decoder_subscribe_events(
                    dec,
                    jxl::jxl::decode::JxlDecoderStatus::BASIC_INFO.0 as i32,
                ),
                jxl::jxl::decode::JxlDecoderStatus::SUCCESS
            );
            assert_eq!(
                jxl::jxl::decode::jxl_decoder_set_input(dec, file_bytes.as_ptr(), file_bytes.len()),
                jxl::jxl::decode::JxlDecoderStatus::SUCCESS
            );
            jxl::jxl::decode::jxl_decoder_close_input(dec);
            assert_eq!(
                jxl::jxl::decode::jxl_decoder_process_input(dec),
                jxl::jxl::decode::JxlDecoderStatus::BASIC_INFO
            );
            let mut info = JxlBasicInfo::zeroed();
            assert_eq!(
                jxl::jxl::decode::jxl_decoder_get_basic_info(dec, Some(&mut info)),
                jxl::jxl::decode::JxlDecoderStatus::SUCCESS
            );
            jxl::jxl::decode::jxl_decoder_destroy(dec_ptr);
            info
        };
        assert_eq!(
            info.num_extra_channels, expected_ec,
            "StripAlphaSetting num_extra_channels for request #{req_idx}"
        );
        decode_requests.push(format!("dpub-run 0 0 {file_hex} s64 L1,1000000,0,1000,1"));
    }
    decoder_public::compare("upstream-encode-test-step4-decode", decode_requests);

    // Non-admitted cases of StripAlphaSetting (2 frames, step 10 #109) and
    // FrameSettingsTest (progressive_ac=1 + progressive_dc=2, step 9 #110):
    // verify exact prefix up to admission.
    let mut deferred = Vec::new();
    for strip_alpha in [-1, 2, 1] {
        let strip_op = if strip_alpha == -1 {
            String::new()
        } else {
            format!(" o0,41,{strip_alpha}")
        };
        deferred.push(run(
            0,
            0,
            &format!(
                "s- d0,{} Bw:16,h:16,bits:8,ec:1,ab:8,orig:0 G0 \
                 K0,0,8,0,0,0,0,0,0,0,0{strip_op} \
                 a0,4,2,0,0,1024,x{strip_opaque_hex} a0,4,2,0,0,1024,x{strip_opaque_hex} F p4096",
                bits(1.0)
            ),
        ));
    }
    deferred.push(run(
        0,
        0,
        &format!(
            "s- o0,16,0 o0,17,1 o0,18,-1 o0,19,2 L10 Bw:63,h:129,bits:16,ec:1,ab:16,orig:0 \
             G0 a0,4,3,2,0,{},x{pixels_63x129} Z p65536",
            pixels_63x129.len() / 2
        ),
    ));
    compare("upstream-encode-test-step4-deferred", deferred);

    // Rust safety regression: `disable_perceptual_optimizations=1` with a
    // non-multiple-of-8 height (37x29) must encode without panicking (unlike
    // upstream's unchecked `mask1x1` y-read) and decode back cleanly.
    let non_mult8_req = run(
        0,
        0,
        &alpha_history(37, 29, false, 0, 4, 2, 1.0, 1, false, ",orig:1", " o0,39,1"),
    );
    let non_mult8_bytes = encoded_bytes(&non_mult8_req);
    assert!(
        non_mult8_bytes.len() > 2 && non_mult8_bytes[0] == 0xff && non_mult8_bytes[1] == 0x0a,
        "disable_perceptual_optimizations on 37x29 must produce a valid JXL codestream"
    );
}

/// Rust mirror of `es1-alpha-ef` (`jxl_test.cc` `RoundtripAlpha` and
/// `RoundtripAlphaPremultiplied` through `test::EncodeFile` / `ImageBundle`).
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

    let format = JxlPixelFormat {
        num_channels: 4,
        data_type: JxlDataType::UINT8,
        endianness: JxlEndianness::BIG,
        align: 0,
    };
    let mut color = Image3F::create(xsize, ysize).unwrap();
    for c in 0..3 {
        convert_from_external_plane_no_size_check(
            &cropped,
            xsize,
            ysize,
            xsize * 4,
            8,
            format,
            c,
            None,
            color.plane_mut(c),
        )
        .unwrap();
    }
    let mut alpha = Plane::<f32>::create(xsize, ysize).unwrap();
    convert_from_external_plane_no_size_check(
        &cropped,
        xsize,
        ysize,
        xsize * 4,
        8,
        format,
        3,
        None,
        &mut alpha,
    )
    .unwrap();

    if premul {
        let mut r = vec![0.0f32; xsize];
        let mut g = vec![0.0f32; xsize];
        let mut b = vec![0.0f32; xsize];
        for y in 0..ysize {
            r.copy_from_slice(&color.plane_row(0, y)[..xsize]);
            g.copy_from_slice(&color.plane_row(1, y)[..xsize]);
            b.copy_from_slice(&color.plane_row(2, y)[..xsize]);
            let mut rgb = [r.as_mut_slice(), g.as_mut_slice(), b.as_mut_slice()];
            premultiply_alpha(&mut rgb, &alpha.row(y)[..xsize], xsize);
            color.plane_mut(0).row_mut(y)[..xsize].copy_from_slice(&r);
            color.plane_mut(1).row_mut(y)[..xsize].copy_from_slice(&g);
            color.plane_mut(2).row_mut(y)[..xsize].copy_from_slice(&b);
        }
        metadata.m.extra_channel_info[0].alpha_associated = true;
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
        }?;
        Ok(())
    })();
    format!("A {} {}", status_code(&st), driver::hex(writer.get_span()))
}

fn roundtrip_alpha16_pixels(xsize: usize, ysize: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(xsize * ysize * 8);
    for y in 0..ysize {
        for x in 0..xsize {
            let r = (y * 65535 / ysize) as u16;
            let g = (x * 65535 / xsize) as u16;
            let b = ((y + x) * 65535 / (xsize + ysize)) as u16;
            for v in [r, g, b, g] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    out
}

/// Upstream `jxl_test.cc` alpha cases named in issue #115's gate:
/// - `RoundtripSinglePixelWithAlpha` (1x1 RGBA8 zero-filled)
/// - `RoundtripAlpha` (`tmshre_riaphotographs_alpha.png` 300x300, d1.0,
///   straight alpha, decode with unpremultiply false/true)
/// - `RoundtripAlphaPremultiplied` (`tmshre_riaphotographs_alpha.png` 300x300,
///   premultiplied alpha, d1.0, decode float/uint8 x premul/unpremul)
/// - `RoundtripAlphaNonMultipleOf8` (`tmshre_riaphotographs_alpha.png` 12x12)
/// - `RoundtripAlpha16` (1200x160 RGBA16 synthetic ramp, effort 6, d0.5,
///   alpha_distance 0.5, serial and 4-thread runner parity)
/// - `RoundtripAlphaResampling` (`tmshre_riaphotographs_alpha.png` 500x500,
///   effort 5, resampling=2, ec_resampling=2, alpha_distance=1.0)
/// - `RoundtripAlphaResamplingOnlyAlpha` (`tmshre_riaphotographs_alpha.png`
///   500x500, effort 3, ec_resampling=2, alpha_distance=1.0)
#[test]
fn upstream_jxl_test_alpha_cases_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let alpha_u8 = fixture("riaphotographs_alpha.u8");
    let alpha_icc = fixture("riaphotographs_alpha.icc");
    let mut decodes = Vec::new();

    // 1. RoundtripAlpha & RoundtripAlphaPremultiplied through test::EncodeFile.
    {
        let ef_requests = vec![
            format!(
                "es1-alpha-ef {} 500 300 300 0 {}",
                alpha_u8.display(),
                bits(1.0)
            ),
            format!(
                "es1-alpha-ef {} 500 300 300 1 {}",
                alpha_u8.display(),
                bits(1.0)
            ),
        ];
        let originals = super::super::original_observations(&ef_requests);
        for ((req, premul), cpp) in ef_requests.iter().zip([false, true]).zip(&originals) {
            let rust = encode_file_rgba(&alpha_u8, 500, 300, 300, premul, 1.0);
            assert_eq!(rust, *cpp, "es1-alpha-ef: {req}");
            let parts: Vec<&str> = cpp.split(' ').collect();
            assert_eq!(parts[0], "A");
            assert_eq!(parts[1], "0", "EncodeFile succeeds: {req}");
            let file = parts[2];
            // Decode float & uint8 with and without unpremultiply_alpha (`u0` / `u1`).
            decodes.push(format!(
                "dpub-run 0 0 {file} s5184 F4.0.0.0.0 L1,1000000,0,1000,1"
            ));
            decodes.push(format!(
                "dpub-run 0 0 {file} u1 s5184 F4.0.0.0.0 L1,1000000,0,1000,1"
            ));
            if premul {
                decodes.push(format!(
                    "dpub-run 0 0 {file} s5184 F4.2.0.0.0 L1,1000000,0,1000,1"
                ));
                decodes.push(format!(
                    "dpub-run 0 0 {file} u1 s5184 F4.2.0.0.0 L1,1000000,0,1000,1"
                ));
            }
        }
    }

    // 2. EncodeImageJXL alpha cases: RoundtripSinglePixelWithAlpha,
    // RoundtripAlphaNonMultipleOf8, RoundtripAlpha16, RoundtripAlphaResampling,
    // RoundtripAlphaResamplingOnlyAlpha.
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

    let mut ejxl_cases: Vec<(String, JxlCompressParams, PackedPixelFile)> = Vec::new();

    // 2a. RoundtripSinglePixelWithAlpha (1x1 RGBA8 zero-filled).
    {
        let h = JxlFrameHeader::default();
        let req = format!(
            "es1-ejxl-alpha 0 {} {} 0 1 1 4 8 2 1 {} e 0 1 1 13 1 z {}",
            bits(1.0),
            bits(0.0),
            bits(0.0),
            header_tokens(&h)
        );
        let fmt = JxlPixelFormat {
            num_channels: 4,
            data_type: JxlDataType::UINT8,
            endianness: JxlEndianness(1),
            align: 0,
        };
        let mut ppf = PackedPixelFile::new(
            fmt,
            vec![0u8; 4],
            PackedColor::Encoding(srgb_encoding.clone()),
        );
        ppf.info.xsize = 1;
        ppf.info.ysize = 1;
        ppf.info.num_color_channels = 3;
        ppf.info.num_extra_channels = 1;
        ppf.info.bits_per_sample = 8;
        ppf.info.alpha_bits = 8;
        ppf.info.intensity_target = 0.0;
        ppf.frame_info = h;
        let params = JxlCompressParams {
            distance: 1.0,
            alpha_distance: 0.0,
            allow_expert_options: false,
            options: Vec::new(),
        };
        ejxl_cases.push((req, params, ppf));
    }

    // 2b. RoundtripAlphaNonMultipleOf8 (12x12 crop of riaphotographs_alpha).
    // 2c. RoundtripAlphaResampling (500x500, effort 5, resampling=2, ec_resampling=2, alpha_dist=1.0).
    // 2d. RoundtripAlphaResamplingOnlyAlpha (500x500, effort 3, ec_resampling=2, alpha_dist=1.0).
    let raw_alpha = std::fs::read(&alpha_u8).unwrap();
    let raw_icc = std::fs::read(&alpha_icc).unwrap();
    for (xsize, ysize, alpha_dist, opts) in [
        (12usize, 12usize, 0.0f32, vec![]),
        (500, 500, 1.0, vec![(0u32, 5i64), (2, 2), (3, 2)]),
        (500, 500, 1.0, vec![(0u32, 3i64), (3, 2)]),
    ] {
        let h = png_frame_header(xsize, ysize);
        let mut opt_str = format!("{}", opts.len());
        for &(id, val) in &opts {
            write!(opt_str, " {id} {val}").unwrap();
        }
        let req = format!(
            "es1-ejxl-alpha 0 {} {} {opt_str} {xsize} {ysize} 4 8 2 2 {} i {} f {} 500 {}",
            bits(1.0),
            bits(alpha_dist),
            bits(0.0),
            alpha_icc.display(),
            alpha_u8.display(),
            header_tokens(&h)
        );
        let row = xsize * 4;
        let mut pixels = Vec::with_capacity(row * ysize);
        for y in 0..ysize {
            let start = y * 500 * 4;
            pixels.extend_from_slice(&raw_alpha[start..start + row]);
        }
        let fmt = JxlPixelFormat {
            num_channels: 4,
            data_type: JxlDataType::UINT8,
            endianness: JxlEndianness(2),
            align: 0,
        };
        let mut ppf = PackedPixelFile::new(fmt, pixels, PackedColor::Icc(raw_icc.clone()));
        ppf.info.xsize = xsize as u32;
        ppf.info.ysize = ysize as u32;
        ppf.info.num_color_channels = 3;
        ppf.info.num_extra_channels = 1;
        ppf.info.bits_per_sample = 8;
        ppf.info.alpha_bits = 8;
        ppf.info.intensity_target = 0.0;
        ppf.frame_info = h;
        let params = JxlCompressParams {
            distance: 1.0,
            alpha_distance: alpha_dist,
            allow_expert_options: false,
            options: opts,
        };
        ejxl_cases.push((req, params, ppf));
    }

    // 2e. RoundtripAlpha16 (1200x160 16-bit RGBA synthetic pattern, effort 6,
    // distance 0.5, alpha_distance 0.5).
    {
        let (xsize, ysize) = (1200usize, 160usize);
        let h = JxlFrameHeader::default();
        let req = format!(
            "es1-ejxl-alpha 0 {} {} 1 0 6 {xsize} {ysize} 4 16 3 1 {} e 0 1 1 13 1 r16 {}",
            bits(0.5),
            bits(0.5),
            bits(0.0),
            header_tokens(&h)
        );
        let fmt = JxlPixelFormat {
            num_channels: 4,
            data_type: JxlDataType::UINT16,
            endianness: JxlEndianness(1),
            align: 0,
        };
        let pixels = roundtrip_alpha16_pixels(xsize, ysize);
        let mut ppf = PackedPixelFile::new(fmt, pixels, PackedColor::Encoding(srgb_encoding));
        ppf.info.xsize = xsize as u32;
        ppf.info.ysize = ysize as u32;
        ppf.info.num_color_channels = 3;
        ppf.info.num_extra_channels = 1;
        ppf.info.bits_per_sample = 16;
        ppf.info.alpha_bits = 16;
        ppf.info.intensity_target = 0.0;
        ppf.frame_info = h;
        let params = JxlCompressParams {
            distance: 0.5,
            alpha_distance: 0.5,
            allow_expert_options: false,
            options: vec![(0, 6)],
        };
        ejxl_cases.push((req, params, ppf));
    }

    let reqs: Vec<String> = ejxl_cases.iter().map(|(r, _, _)| r.clone()).collect();
    let originals = super::super::original_observations(&reqs);
    for ((req, params, ppf), cpp) in ejxl_cases.iter().zip(&originals) {
        let Encoded::Bytes(bytes) = encode_image_jxl(params, ppf) else {
            panic!("es1-ejxl-alpha must encode without admission: {req}");
        };
        assert_eq!(
            format!("JA 1 {}", driver::hex(&bytes)),
            *cpp,
            "es1-ejxl-alpha: {req}"
        );
        let file = driver::hex(&bytes);
        decodes.push(format!(
            "dpub-run 0 0 {file} s5184 F4.0.0.0.0 L1,1000000,0,1000,1"
        ));
    }

    // 2f. RoundtripAlpha16 with a 4-thread parallel runner (upstream uses
    // ThreadPoolForTests pool(4)).
    {
        let (xsize, ysize) = (1200usize, 160usize);
        let pixels_hex = driver::hex(&roundtrip_alpha16_pixels(xsize, ysize));
        let size = xsize * ysize * 8;
        let req = run(
            0,
            0,
            &format!(
                "@t4 Bw:{xsize},h:{ysize},bits:16,ec:1,ab:16 G0 s- o0,0,6 d0,{} D0,0,{} \
                 a0,4,3,1,0,{size},x{pixels_hex} Z P64",
                bits(0.5),
                bits(0.5),
            ),
        );
        let count = compare_counted("upstream-jxl-test-alpha16-t4", vec![req]);
        assert_eq!(count, 1);
    }

    decoder_public::compare("upstream-jxl-test-alpha-decode", decodes);
}

/// Rust mirror of `roundtrip_test.cc` `GetTestImage<T>`.
fn roundtrip_test_image(xsize: usize, ysize: usize, channels: usize, data_type: u32) -> Vec<u8> {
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
                    3 => {
                        bytes.extend_from_slice(&((val * f32::from(u16::MAX)) as u16).to_ne_bytes())
                    }
                    _ => bytes.push((val * f32::from(u8::MAX)) as u8),
                }
            }
        }
    }
    bytes
}

/// Rust mirror of `es1-rt-ec` (`roundtrip_test.cc` `VerifyRoundtripCompression<T>`
/// encoder half with arbitrary extra channels and names).
fn roundtrip_ec_encode_half(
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
    let ec_bytes = roundtrip_test_image(xsize, ysize, 1, data_type);
    let original_bytes = roundtrip_test_image(xsize, ysize, channels as usize, data_type);

    // SAFETY: Default memory manager.
    let enc_ptr = unsafe { api::jxl_encoder_create(std::ptr::null()) };
    let mut ok = !enc_ptr.is_null();
    // SAFETY: Live encoder, exclusively owned here.
    let enc = unsafe { &mut *enc_ptr };
    ok &= api::jxl_encoder_set_codestream_level(enc, 10) == JxlEncoderStatus::SUCCESS;
    ok &= api::jxl_encoder_use_container(enc, i32::from(container)) == JxlEncoderStatus::SUCCESS;

    let mut basic_info = JxlBasicInfo::zeroed();
    api::jxl_encoder_init_basic_info(&mut basic_info);
    (
        basic_info.bits_per_sample,
        basic_info.exponent_bits_per_sample,
    ) = match data_type {
        0 => (32, 8),
        5 => (16, 5),
        2 => (8, 0),
        _ => (16, 0),
    };
    basic_info.num_color_channels = if channels < 3 { 1 } else { 3 };
    if channels == 2 || channels == 4 {
        basic_info.alpha_exponent_bits = basic_info.exponent_bits_per_sample;
        basic_info.alpha_bits = basic_info.bits_per_sample;
    } else {
        basic_info.alpha_exponent_bits = 0;
        basic_info.alpha_bits = 0;
    }
    basic_info.xsize = xsize as u32;
    basic_info.ysize = ysize as u32;
    basic_info.uses_original_profile = i32::from(lossless);
    let has_interleaved_alpha = usize::from(channels == 2 || channels == 4);
    basic_info.num_extra_channels = (extra_channels.len() + has_interleaved_alpha) as u32;
    ok &= api::jxl_encoder_set_basic_info(enc, &basic_info) == JxlEncoderStatus::SUCCESS;
    let actual_num_ec = enc.metadata().m.num_extra_channels;

    let mut color_encoding = JxlColorEncoding::default();
    if data_type == 0 {
        api::jxl_color_encoding_set_to_linear_srgb(&mut color_encoding, i32::from(channels < 3));
    } else {
        api::jxl_color_encoding_set_to_srgb(&mut color_encoding, i32::from(channels < 3));
    }
    for (idx, &(ec_type, name)) in extra_channels.iter().enumerate() {
        let mut channel_info = JxlExtraChannelInfo::default();
        api::jxl_encoder_init_extra_channel_info(JxlExtraChannelType(ec_type), &mut channel_info);
        channel_info.bits_per_sample = if lossless {
            basic_info.bits_per_sample
        } else {
            8
        };
        channel_info.exponent_bits_per_sample = if lossless {
            basic_info.exponent_bits_per_sample
        } else {
            0
        };
        ok &= api::jxl_encoder_set_extra_channel_info(
            enc,
            idx + has_interleaved_alpha,
            &channel_info,
        ) == JxlEncoderStatus::SUCCESS;
        ok &= api::jxl_encoder_set_extra_channel_name(
            enc,
            idx + has_interleaved_alpha,
            name.as_bytes(),
        ) == JxlEncoderStatus::SUCCESS;
    }
    ok &= api::jxl_encoder_set_color_encoding(enc, &color_encoding) == JxlEncoderStatus::SUCCESS;
    ok &= api::jxl_encoder_set_upsampling_mode(enc, 1, -1) == JxlEncoderStatus::SUCCESS;

    // SAFETY: Live encoder, null source.
    let settings = unsafe { api::jxl_encoder_frame_settings_create(enc_ptr, std::ptr::null()) };
    ok &= !settings.is_null();
    // SAFETY: Live settings of live encoder.
    ok &= unsafe { api::jxl_encoder_set_frame_lossless(settings, i32::from(lossless)) }
        == JxlEncoderStatus::SUCCESS;
    // SAFETY: As above; buffer holds original_bytes.
    ok &= unsafe { api::jxl_encoder_add_image_frame(settings, &format, Some(&original_bytes)) }
        == JxlEncoderStatus::SUCCESS;
    // SAFETY: Settings calls have returned.
    let enc_ref = unsafe { &*enc_ptr };
    ok &= !enc_ref.input_queue().is_empty();
    for idx in 0..extra_channels.len() {
        // SAFETY: Live settings; buffer holds ec_bytes.
        ok &= unsafe {
            api::jxl_encoder_set_extra_channel_buffer(
                settings,
                &ec_format,
                Some(&ec_bytes),
                (idx + has_interleaved_alpha) as u32,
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
        // SAFETY: next_out points into `compressed` with `avail_out` bytes.
        process_result =
            unsafe { api::jxl_encoder_process_output(enc, &mut next_out, &mut avail_out) };
        if process_result == JxlEncoderStatus::NEED_MORE_OUTPUT {
            // SAFETY: next_out points into `compressed`.
            let offset = unsafe { next_out.offset_from(compressed.as_ptr()) } as usize;
            compressed.resize(compressed.len() * 2, 0);
            // SAFETY: offset within resized `compressed`.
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

/// ALL 220 upstream instances of `roundtrip_test.cc`:
/// - `FloatFrameRoundtripTest` (44 instances: 1..4ch float, lossy/lossless,
///   container 0/1, 5 extra-channel combinations including 5-channel
///   DEPTH+MASK+BLACK+CFA+OPTIONAL)
/// - `Uint16FrameRoundtripTest` (80 instances: 1..4ch uint16, lossy/lossless,
///   container 0/1, 5 extra-channel combinations including CFA+BLACK)
/// - `Uint8FrameRoundtripTest` (96 instances: 1..4ch uint8, lossy/lossless,
///   container 0/1, 6 extra-channel combinations including THERMAL, ALPHA,
///   CFA, CFA+BLACK, DEPTH)
///
/// Compared byte-for-byte against the scalar C++ original, plus decode-back
/// parity on representative extra-channel outputs.
#[test]
fn upstream_roundtrip_test_all_frame_roundtrips_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    const FLOAT_ECS: &[&[(u32, &str)]] = &[
        &[],
        &[(0, "my extra alpha channel")],
        &[(5, "my cfa channel")],
        &[
            (1, "depth"),
            (3, "mask"),
            (4, "black"),
            (5, "my cfa channel"),
            (16, "optional channel"),
        ],
        &[(1, "very deep")],
    ];
    const UINT16_ECS: &[&[(u32, &str)]] = &[
        &[],
        &[(0, "my extra alpha channel")],
        &[(5, "my cfa channel")],
        &[(5, "my cfa channel"), (4, "k_channel")],
        &[(1, "very deep")],
    ];
    const UINT8_ECS: &[&[(u32, &str)]] = &[
        &[],
        &[(6, "temperature")],
        &[(0, "my extra alpha channel")],
        &[(5, "my cfa channel")],
        &[(5, "my cfa channel"), (4, "k_channel")],
        &[(1, "very deep")],
    ];

    type RtCase = (u32, u32, bool, bool, &'static [(u32, &'static str)]);
    let mut cases: Vec<RtCase> = Vec::new();

    for &(data_type, ec_sets) in &[(0u32, FLOAT_ECS), (3u32, UINT16_ECS), (2u32, UINT8_ECS)] {
        for container in [false, true] {
            for lossless in [false, true] {
                for channels in 1..=4u32 {
                    for &ecs in ec_sets {
                        let has_alpha = usize::from(channels.is_multiple_of(2));
                        if data_type == 0 && lossless && (has_alpha + ecs.len() > 0) {
                            continue;
                        }
                        cases.push((data_type, channels, lossless, container, ecs));
                    }
                }
            }
        }
    }
    assert_eq!(cases.len(), 44 + 80 + 96, "all 220 roundtrip_test cases");

    let requests: Vec<String> = cases
        .iter()
        .map(|&(dt, ch, lossless, cont, ecs)| {
            let mut s = format!(
                "es1-rt-ec {dt} {ch} {} {} {}",
                u8::from(lossless),
                u8::from(cont),
                ecs.len()
            );
            for &(ec_type, name) in ecs {
                write!(s, " {ec_type} {}", str_hex(name)).unwrap();
            }
            s
        })
        .collect();

    let originals = super::super::original_observations(&requests);
    let mut decodes = Vec::new();

    for (idx, ((&(dt, ch, lossless, cont, ecs), req), cpp)) in
        cases.iter().zip(&requests).zip(&originals).enumerate()
    {
        let rust = roundtrip_ec_encode_half(dt, ch, lossless, cont, ecs);
        assert_eq!(rust, *cpp, "es1-rt-ec #{idx}: {req}");
        let parts: Vec<&str> = cpp.split(' ').collect();
        assert_eq!(parts[0], "RE");
        assert_eq!(parts[1], "1", "original roundtrip_test succeeds: {req}");
        // Representative decode-back across all data types, alpha & named extra channels.
        if !cont
            && ((dt == 0 && !lossless && ch == 4 && ecs.len() == 5)
                || (dt == 3 && ch == 2 && ecs.len() == 2)
                || (dt == 2 && ch == 3 && !ecs.is_empty() && ecs[0].0 == 0)
                || (dt == 2 && !lossless && ch == 4 && ecs.len() == 2))
        {
            let file = parts[3];
            let has_interleaved_alpha = ch == 2 || ch == 4;
            let alpha_in_ecs = ecs.iter().any(|&(t, _)| t == 0);
            let dec_ch = ch + u32::from(alpha_in_ecs && !has_interleaved_alpha);
            decodes.push(format!(
                "dpub-run 0 0 {file} s4416 F{dec_ch}.{dt}.0.0.0 L1,1000000,0,1000,1"
            ));
        }
    }
    println!(
        "es1-rt-ec: {} C++/Rust roundtrip_test instances matched byte-for-byte",
        cases.len()
    );
    decoder_public::compare("es1-rt-ec-decode", decodes);
}

// encoder runners (encoder step 13)
mod runners {
    runner_gates! {
        public_encoder_vardct_dim_shift_and_ec_resampling_match_original;
        public_encoder_vardct_alpha_efforts_and_black_channel_match_original;
    }
}
// end encoder runners
