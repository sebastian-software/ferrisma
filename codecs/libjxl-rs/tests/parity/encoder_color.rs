// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Encoder step 6 (issue #113): non-sRGB enum color encodings, HDR (PQ/HLG +
// intensity targets), ICC profiles, CMYK (black channel), original-profile
// lossy encoding, and upstream differential cases (`CmsTest`,
// `LossyEncoderUseOriginalProfileTest`, `EncoderTest.CMYK`,
// `TestICCProfile`, `TestNonlinearSrgbAsXybEncoded`,
// `RoundtripOutputColorSpace`, `RoundtripRGBToGrayscale`).
//
// Every history runs through the public encoder driver (`epub-run`/`epub-both`)
// against the scalar C++ original and asserts byte-for-byte identical output,
// followed by decode-back parity against the original public decoder.

use super::decoder_public;
use super::encoder_public::{bits, compare, compare_admitted, encoded_bytes, output_schedule, run};
use super::*;
use jxl::jxl::dec_bit_reader::BitReader;
use jxl::jxl::icc_codec::ICCReader;
use jxl::jxl::padded_bytes::PaddedBytes;

fn read_icc_hex(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(rel);
    hex(&std::fs::read(path).expect("ICC fixture must exist"))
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

fn gamma_encoding(gray: bool, gamma: f64) -> String {
    format!("C{}.1.1.65535.{}.1", u8::from(gray), gamma.to_bits())
}

/// Gate matrix: Display P3, Rec. 2020 PQ and HLG (default and custom intensity
/// targets), gamma 2.2, and gray gamma in both XYB (`orig:0`) and
/// original-profile (`orig:1`) modes, with lossy VarDCT, lossless (effort 2
/// Thunder and effort 1 Lightning), alpha, streaming (>8 groups), and parallel
/// runners (`@t4`, `@r4`), followed by decode-back parity.
#[test]
fn public_encoder_non_srgb_and_hdr_encodings_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    // cs.wp.prim.tf.gamma-bits.ri
    let p3_srgb = "C0.1.11.13.0.1".to_string();
    let p3_linear = "C0.1.11.8.0.1".to_string();
    let rec2020_pq = "C0.1.9.16.0.1".to_string();
    let rec2020_hlg = "C0.1.9.18.0.1".to_string();
    let gamma22 = gamma_encoding(false, 1.0 / 2.2);
    let gray_gamma = gamma_encoding(true, 1.0 / 2.2);

    let profiles: [(&str, bool, &str, Option<f32>); 8] = [
        (&p3_srgb, false, "", None),
        (&p3_linear, false, ",bits:16,exp:5", None),
        (&rec2020_pq, false, ",bits:16", None),
        (&rec2020_pq, false, ",bits:16", Some(4000.0)),
        (&rec2020_hlg, false, ",bits:16", None),
        (&rec2020_hlg, false, ",bits:16", Some(500.0)),
        (&gamma22, false, "", None),
        (&gray_gamma, true, "", None),
    ];

    let mut requests = Vec::new();
    let mut decode_requests = Vec::new();

    for (idx, &(color_op, gray, depth, custom_it)) in profiles.iter().enumerate() {
        let channels = if gray { 1 } else { 3 };
        let (data_type, bytes) = match depth {
            ",bits:16" => (3u32, 2usize),
            ",bits:16,exp:5" => (5, 2),
            _ => (2, 1),
        };
        let (w, h) = (33usize, 29usize);
        let size = w * h * channels * bytes;
        let bound = w * h * channels * 4 + 4096;
        for orig in [0u8, 1] {
            let mut info = format!("Bw:{w},h:{h}{depth},orig:{orig}");
            if gray {
                info.push_str(",c:1");
            }
            if let Some(it) = custom_it {
                info.push_str(&format!(",it:{}", bits(it)));
            }
            let d = bits(if orig == 0 { 1.0 } else { 0.8 });
            let script = format!(
                "{info} {color_op} s- d0,{d} a0,{channels},{data_type},0,0,{size},{},{w},{h} Z {}",
                1 + (idx + orig as usize) % 4,
                output_schedule(bound),
            );
            let req = run(0, 0, &script);
            let file = hex(&encoded_bytes(&req));
            decode_requests.push(format!(
                "dpub-run 0 0 {file} C s5184 F{channels}.0.0.0.0 L1,1000000,0,1000,1 G"
            ));
            requests.push(req);
        }
        // Lossless (Thunder effort 2 + Lightning effort 1 for 8-bit) with non-sRGB enum encoding.
        if bytes == 1 {
            for effort in [2u32, 1] {
                let mut info = "Bw:23,h:19,orig:1".to_string();
                if gray {
                    info.push_str(",c:1");
                }
                let size = 23 * 19 * channels;
                let script = format!(
                    "{info} {color_op} s- y0,1 o0,0,{effort} a0,{channels},2,0,0,{size},{},23,19 Z {}",
                    1 + idx % 4,
                    output_schedule(size * 4 + 4096),
                );
                requests.push(run(0, 0, &script));
            }
        }
    }

    // Streaming (>8 groups, 768x768) in Display P3 and Rec. 2020 PQ (XYB) + parallel runners.
    for (color_op, runner) in [
        (&p3_srgb, ""),
        (&rec2020_pq, "@t4 "),
        (&rec2020_hlg, "@r4 "),
    ] {
        let (w, h) = (768usize, 768usize);
        let size = w * h * 3;
        let script = format!(
            "{runner}Bw:{w},h:{h} {color_op} s- d0,{} a0,3,2,0,0,{size},2,{w},{h} Z {}",
            bits(1.5),
            output_schedule(size + 65536),
        );
        requests.push(run(0, 0, &script));
    }

    // With alpha channel in Display P3 (XYB + original profile).
    for orig in [0u8, 1] {
        let (w, h) = (29usize, 25usize);
        let size = w * h * 4;
        let script = format!(
            "Bw:{w},h:{h},ec:1,ab:8,orig:{orig} {p3_srgb} s- d0,{} a0,4,2,0,0,{size},34,{w},{h} Z {}",
            bits(1.0),
            output_schedule(size * 4 + 4096),
        );
        requests.push(run(0, 0, &script));
    }

    compare_admitted("color-non-srgb-hdr", requests);
    decoder_public::compare("color-non-srgb-hdr-decode-back", decode_requests);
}

/// Gate matrix: all testdata ICC profiles (DisplayP3-v4, Rec2020-v4,
/// ProPhoto-v4, sGrey-v4, scRGB-v2, sRGB-D2700, and CMYK CGATS001Compat-v2-micro)
/// in both XYB (`orig:0`) and original-profile (`orig:1`) modes, with lossy
/// VarDCT, lossless (effort 2 + effort 1), explicit CMS (`M`), container mode
/// (`U1`), and parallel runners, followed by decode-back parity.
#[test]
fn public_encoder_icc_profiles_and_cmyk_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let profiles: [(&str, bool, bool); 7] = [
        ("encoder-color/DisplayP3-v4.icc", false, false),
        ("encoder-color/Rec2020-v4.icc", false, false),
        ("encoder-color/ProPhoto-v4.icc", false, false),
        ("encoder-color/sGrey-v4.icc", true, false),
        ("decode-test/scRGB-v2.icc", false, false),
        ("encoder-color/sRGB-D2700.icc", false, false),
        ("encoder-color/CGATS001Compat-v2-micro.icc", false, true),
    ];

    let mut requests = Vec::new();
    let mut decode_requests = Vec::new();

    for (idx, &(rel, gray, is_cmyk)) in profiles.iter().enumerate() {
        let icc_hex = read_icc_hex(rel);
        let channels = if gray { 1 } else { 3 };
        let (w, h) = (31usize, 27usize);
        let size = w * h * channels;
        let bound = size * 4 + icc_hex.len() + 8192;

        for orig in [0u8, 1] {
            let mut script = if is_cmyk {
                format!(
                    "Bw:{w},h:{h},ec:1,orig:{orig} K0,4,8,0,0,0,0,0,0,0,0 M Q{icc_hex} s- d0,{} \
                     a0,3,2,0,0,{size},{},{w},{h} E0,1,2,0,0,{},0,{},{w},{h} Z {}",
                    bits(1.0),
                    1 + idx % 4,
                    w * h,
                    1 + (idx + 1) % 4,
                    output_schedule(bound),
                )
            } else {
                let c_field = if gray { ",c:1" } else { "" };
                let cont = if idx % 2 == 1 { " U1" } else { "" };
                let runner = if idx == 0 && orig == 0 { "@t4 " } else { "" };
                format!(
                    "{runner}Bw:{w},h:{h}{c_field},orig:{orig}{cont} M Q{icc_hex} s- d0,{} \
                     a0,{channels},2,0,0,{size},{},{w},{h} Z {}",
                    bits(1.0),
                    1 + (idx + orig as usize) % 4,
                    output_schedule(bound),
                )
            };
            let req = run(0, 0, &script);
            let file = hex(&encoded_bytes(&req));
            decode_requests.push(format!(
                "dpub-run 0 0 {file} C s5184 F{channels}.2.0.0.0 L1,1000000,0,1000,1 G"
            ));
            requests.push(req);

            // Also test Thunder (effort 2) lossless with ICC + CMYK.
            if orig == 1 {
                script = if is_cmyk {
                    format!(
                        "Bw:19,h:17,ec:1,orig:1 K0,4,8,0,0,0,0,0,0,0,0 Q{icc_hex} s- y0,1 o0,0,2 \
                         a0,3,2,0,0,{},2,19,17 E0,1,2,0,0,{},0,3,19,17 Z {}",
                        19 * 17 * 3,
                        19 * 17,
                        output_schedule(19 * 17 * 16 + icc_hex.len() + 4096),
                    )
                } else {
                    let c_field = if gray { ",c:1" } else { "" };
                    format!(
                        "Bw:19,h:17{c_field},orig:1 Q{icc_hex} s- y0,1 o0,0,2 \
                         a0,{channels},2,0,0,{},{},19,17 Z {}",
                        19 * 17 * channels,
                        1 + idx % 4,
                        output_schedule(19 * 17 * channels * 4 + icc_hex.len() + 4096),
                    )
                };
                requests.push(run(0, 0, &script));
            }
        }
    }

    compare_admitted("color-icc-and-cmyk", requests);
    decoder_public::compare("color-icc-and-cmyk-decode-back", decode_requests);
}

/// Upstream differential cases from issue #113:
/// - `encode_test.cc`: `CmsTest` (effort-7 CMS paths + effort-8 admission check),
///   `LossyEncoderUseOriginalProfileTest` (63x129 RGBA16 BE `orig:1` effort 7 +
///   progressive-DC=2 / effort-8 admission checks), `EncoderTest.CMYK`
///   (257x259 RGB8 + BLACK + `CGATS001Compat-v2-micro.icc`, `orig:1` and `orig:0`).
/// - `roundtrip_test.cc`: `TestICCProfile` (25x37 RGB8 `orig:1` with
///   `kEncodedTestProfile`), `TestNonlinearSrgbAsXybEncoded` (63x129 UINT8,
///   1..=4 channels, container 0..=1, float decode-back).
/// - `jxl_test.cc`: `RoundtripOutputColorSpace` (decode to `RGB_D65_DCI_Rel_709`),
///   `RoundtripRGBToGrayscale` (decode to `Gra_D65_Rel_SRG`).
#[test]
fn upstream_color_icc_and_hdr_differential_cases_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut admitted_requests = Vec::new();
    let mut decode_requests = Vec::new();

    // 1. roundtrip_test.cc TestICCProfile (25x37 RGB8, uses_original_profile=1, kEncodedTestProfile)
    {
        let mut reader = BitReader::new(ENCODED_TEST_PROFILE);
        let mut icc = PaddedBytes::default();
        let mut icc_reader = ICCReader::new();
        icc_reader.init(&mut reader).unwrap();
        icc_reader.process(&mut reader, &mut icc).unwrap();
        reader.close().unwrap();
        let icc_hex = hex(icc.as_slice());
        let (w, h) = (25usize, 37usize);
        let size = w * h * 3;
        let req = run(
            0,
            0,
            &format!(
                "Bw:{w},h:{h},orig:1 Q{icc_hex} s- a0,3,2,0,0,{size},2,{w},{h} Z {}",
                output_schedule(size * 4 + 8192),
            ),
        );
        let file = hex(&encoded_bytes(&req));
        decode_requests.push(format!(
            "dpub-run 0 0 {file} C s5184 F3.2.0.0.0 L1,1000000,0,1000,1 G"
        ));
        admitted_requests.push(req);
    }

    // 2. roundtrip_test.cc TestNonlinearSrgbAsXybEncoded (63x129 UINT8, 1..=4 channels, container 0..=1)
    for num_channels in 1..=4usize {
        let gray = num_channels <= 2;
        let has_alpha = num_channels == 2 || num_channels == 4;
        for use_container in [0u8, 1] {
            let (w, h) = (63usize, 129usize);
            let size = w * h * num_channels;
            let mut info = format!("Bw:{w},h:{h},orig:0");
            if gray {
                info.push_str(",c:1");
            }
            if has_alpha {
                info.push_str(",ec:1,ab:8");
            }
            let color = format!("G{}", u8::from(gray));
            let content = if has_alpha { 34 } else { 2 };
            let req = run(
                0,
                0,
                &format!(
                    "U{use_container} {info} {color} s- a0,{num_channels},2,0,0,{size},{content},{w},{h} Z {}",
                    output_schedule(size * 4 + 8192),
                ),
            );
            let file = hex(&encoded_bytes(&req));
            decode_requests.push(format!(
                "dpub-run 0 0 {file} C s5184 F{num_channels}.0.0.0.0 L1,1000000,0,1000,1 G"
            ));
            admitted_requests.push(req);
        }
    }

    // 3. encode_test.cc LossyEncoderUseOriginalProfileTest (63x129 RGBA16 BE, uses_original_profile=1)
    {
        let (w, h) = (63usize, 129usize);
        let size = w * h * 4 * 2;
        let req = run(
            0,
            0,
            &format!(
                "Bw:{w},h:{h},bits:16,ec:1,ab:12,orig:1 G0 s- a0,4,3,2,0,{size},34,{w},{h} Z {}",
                output_schedule(size * 4 + 16384),
            ),
        );
        let file = hex(&encoded_bytes(&req));
        decode_requests.push(format!(
            "dpub-run 0 0 {file} C s5184 F4.3.2.0.0 L1,1000000,0,1000,1 G"
        ));
        admitted_requests.push(req);
    }

    // 4. encode_test.cc EncoderTest.CMYK (257x259 RGB8 + BLACK + CGATS001Compat-v2-micro.icc)
    {
        let cmyk_hex = read_icc_hex("encoder-color/CGATS001Compat-v2-micro.icc");
        let (w, h) = (257usize, 259usize);
        let cmy_size = w * h * 3;
        let k_size = w * h;
        for orig in [1u8, 0] {
            let req = run(
                0,
                0,
                &format!(
                    "Bw:{w},h:{h},ec:1,orig:{orig} K0,4,8,0,0,0,0,0,0,0,0 Q{cmyk_hex} s- \
                     a0,3,2,0,0,{cmy_size},2,{w},{h} E0,1,2,0,0,{k_size},0,3,{w},{h} Z {}",
                    output_schedule(cmy_size * 2 + 32768),
                ),
            );
            let file = hex(&encoded_bytes(&req));
            decode_requests.push(format!(
                "dpub-run 0 0 {file} C s5184 F3.2.0.0.0 L1,1000000,0,1000,1 G"
            ));
            admitted_requests.push(req);
        }
    }

    // 5. jxl_test.cc RoundtripOutputColorSpace (encode sRGB -> decode as RGB_D65_DCI_Rel_709)
    //    and RoundtripRGBToGrayscale (encode sRGB -> decode as Gra_D65_Rel_SRG).
    {
        let (w, h) = (64usize, 64usize);
        let size = w * h * 3;
        let req = run(
            0,
            0,
            &format!(
                "Bw:{w},h:{h} G0 s- d0,{} a0,3,2,0,0,{size},2,{w},{h} Z {}",
                bits(1.0),
                output_schedule(size * 4 + 4096),
            ),
        );
        let file = hex(&encoded_bytes(&req));
        // RGB_D65_DCI_Rel_709: cs=0(RGB), wp=1(D65), prim=11(P3/DCI), tf=1(BT709), gamma=0, ri=1(Rel)
        decode_requests.push(format!(
            "dpub-run 0 0 {file} C s4352 L1,1000000,0,2,0 P0.1.11.1.0.1 F3.0.0.0.0 L2,1000000,0,1000,1 G"
        ));
        // Gra_D65_Rel_SRG: cs=1(GRAY), wp=1(D65), prim=1(SRGB), tf=13(SRGB), gamma=0, ri=1(Rel)
        decode_requests.push(format!(
            "dpub-run 0 0 {file} C s4352 L1,1000000,0,2,0 P1.1.1.13.0.1 F1.0.0.0.0 L2,1000000,0,1000,1 G"
        ));
        admitted_requests.push(req);
    }

    // 6. encode_test.cc CmsTest (effort-7 CMS via Display P3 and ICC)
    {
        let p3_icc = read_icc_hex("encoder-color/DisplayP3-v4.icc");
        let (w, h) = (40usize, 32usize);
        let size = w * h * 3;
        admitted_requests.push(run(
            0,
            0,
            &format!(
                "Bw:{w},h:{h} M C0.1.11.13.0.1 s- d0,{} a0,3,2,0,0,{size},2,{w},{h} Z {}",
                bits(1.0),
                output_schedule(size * 4 + 4096),
            ),
        ));
        admitted_requests.push(run(
            0,
            0,
            &format!(
                "Bw:{w},h:{h} M Q{p3_icc} s- d0,{} a0,3,2,0,0,{size},2,{w},{h} Z {}",
                bits(1.0),
                output_schedule(size * 4 + 8192),
            ),
        ));
    }

    compare_admitted("color-upstream-differential", admitted_requests);
    decoder_public::compare("color-upstream-differential-decode-back", decode_requests);

    // Verify out-of-profile subcases of CmsTest (effort 8 Butteraugli, step 5)
    // and LossyEncoderUseOriginalProfileTest (progressive-DC=2 step 9, effort 8 step 5)
    // match up to their exact admission checkpoints with original branch evidence.
    let (w, h) = (32usize, 32usize);
    let size = w * h * 3;
    let bound = output_schedule(size * 4 + 4096);
    compare(
        "color-upstream-out-of-profile",
        vec![
            run(
                0,
                0,
                &format!("Bw:{w},h:{h} M G0 s- o0,0,8 a0,3,2,0,0,{size},2,{w},{h} Z {bound}"),
            ),
            run(
                0,
                0,
                &format!("Bw:{w},h:{h},orig:1 G0 s- o0,14,2 a0,3,2,0,0,{size},2,{w},{h} Z {bound}"),
            ),
            run(
                0,
                0,
                &format!("Bw:{w},h:{h},orig:1 G0 s- o0,0,8 a0,3,2,0,0,{size},2,{w},{h} Z {bound}"),
            ),
        ],
    );
}
