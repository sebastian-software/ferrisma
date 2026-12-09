// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Encoder step 1 (#118): the upstream test cases of the step's gate in
// differential form. Each test runs an upstream case's own inputs and
// settings through the original (the `es1-*` requests of
// tools/oracle/encoder_step1.cc) and through the port, and compares every
// output exactly; where the upstream test asserts a property, the property is
// also asserted on the port's output. Exact bytes replace the upstream size,
// Butteraugli and distance expectations (port ADR 0002, "What an encoder
// gate compares"). Every expected value comes from the original.
use super::*;
use jxl::jxl::ac_strategy::{AcStrategyType, NUM_VALID_STRATEGIES};
use jxl::jxl::base::random::Rng;
use jxl::jxl::cms::jxl_cms::get_default_cms;
use jxl::jxl::codestream_header::JxlBasicInfo;
use jxl::jxl::coeff_order::decode_permutation;
use jxl::jxl::coeff_order_fwd::CoeffOrder;
use jxl::jxl::color_encoding::JxlColorEncoding;
use jxl::jxl::color_encoding_internal::ColorEncoding;
use jxl::jxl::enc_coeff_order::encode_permutation;
use jxl::jxl::enc_fields::write_codestream_headers;
use jxl::jxl::enc_frame::{FrameInfo, params_post_init};
use jxl::jxl::enc_frame_vardct::encode_frame_image_bundle;
use jxl::jxl::enc_icc_codec::write_icc;
use jxl::jxl::enc_modular::ModularFrameEncoder;
use jxl::jxl::enc_params::CompressParams;
use jxl::jxl::enc_quant_weights::{
    dequant_matrices_encode, dequant_matrices_set_custom, dequant_matrices_set_custom_dc,
};
use jxl::jxl::encode::{self as api, JxlEncoderAdmission, JxlEncoderStatus};
use jxl::jxl::frame_header::FrameHeader;
use jxl::jxl::image::Image3F;
use jxl::jxl::image_bundle::ImageBundle;
use jxl::jxl::image_metadata::CodecMetadata;
use jxl::jxl::memory_manager_internal::MemoryManagerPtr;
use jxl::jxl::quant_weights::{
    AC_STRATEGY_TO_QUANT_TABLE_MAP, DctQuantWeightParams, DequantMatrices, NUM_QUANT_TABLES,
    QuantEncoding, QuantEncodingData,
};
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};

/// Compares the port's observations with the original's, request by request.
fn compare_step1(family: &str, requests: &[String], rust: impl Fn(&str) -> String) -> usize {
    let originals = super::original_observations(requests);
    for (request, cpp) in requests.iter().zip(&originals) {
        assert_eq!(&rust(request), cpp, "{family}: {request}");
    }
    println!(
        "{family}: {} C++/Rust observations matched exactly",
        requests.len()
    );
    requests.len()
}

// ---------------------------------------------------------------------------
// coeff_order_test.cc, encode halves.

/// TestPermutation's permutation of `kind` and RoundtripPermutation, as the
/// oracle prints them.
fn permutation(kind: u32, len: usize) -> String {
    const SWAPS: usize = 32;
    let mut perm: Vec<CoeffOrder> = (0..len as CoeffOrder).collect();
    let mut rng = Rng::new(0);
    if kind == 1 {
        for _ in 0..SWAPS {
            let a = rng.uniform_u(0, len as u64 - 1) as usize;
            let b = rng.uniform_u(0, len as u64 - 1) as usize;
            perm.swap(a, b);
        }
    }
    if kind == 2 {
        for _ in 0..SWAPS {
            let a = rng.uniform_u(0, len as u64 - 1) as usize;
            let b = rng.uniform_u(0, len as u64 - 1) as usize;
            let from = a.min(b);
            let to = a.max(b);
            let start = perm[from];
            for j in from..to {
                perm[j] = perm[j + 1];
            }
            perm[to] = start;
        }
    }
    if kind == 3 {
        rng.shuffle(&mut perm, len);
    }
    let mut out = format!("P {len}");
    for v in &perm {
        write!(out, " {v}").unwrap();
    }
    let mut writer = BitWriter::new();
    let status = encode_permutation(&perm, 0, len, &mut writer, LayerType::Header, None);
    write!(out, " W {}", status_code(&status)).unwrap();
    if status.is_err() {
        return out;
    }
    pad(&mut writer);
    let bytes = writer.get_span().to_vec();
    write!(out, " {} {}", hex(&bytes), bytes.len()).unwrap();
    let mut decoded: Vec<CoeffOrder> = vec![0; len];
    let mut reader = BitReader::new(&bytes);
    let read = decode_permutation(
        MemoryManagerPtr::NATIVE,
        0,
        len,
        Some(&mut decoded),
        &mut reader,
    );
    let close = reader.close();
    write!(out, " R {} {}", status_code(&read), status_code(&close)).unwrap();
    for v in &decoded {
        write!(out, " {v}").unwrap();
    }
    // The upstream property: the permutation roundtrips.
    assert_eq!(decoded, perm, "permutation {kind} {len} roundtrips");
    out
}

/// All twelve TEST cases of coeff_order_test.cc: Identity, FewSlides,
/// FewSwaps and Random at 256, 1 << 12 and 1 << 16 entries.
#[test]
fn upstream_coeff_order_test_encode_halves_match_original() {
    let mut requests = Vec::new();
    for len in [256usize, 1 << 12, 1 << 16] {
        for kind in [0u32, 2, 1, 3] {
            requests.push(format!("es1-perm {kind} {len}"));
        }
    }
    let count = compare_step1("es1-coeff-order", &requests, |request| {
        let mut args = request.split_whitespace();
        args.next();
        let kind = number(&mut args);
        let len = number(&mut args);
        permutation(kind, len)
    });
    assert_eq!(count, 12);
}

// ---------------------------------------------------------------------------
// quant_weights_test.cc, encode halves.

fn roundtrip_quant_matrices(encodings: &[QuantEncoding]) -> (DequantMatrices, String) {
    let mut mat = DequantMatrices::default();
    let metadata = CodecMetadata::default();
    let frame_header = FrameHeader::new(Some(&metadata));
    let mut encoder =
        ModularFrameEncoder::create(&frame_header, &CompressParams::default(), false).unwrap();
    let status = dequant_matrices_set_custom(&mut mat, encodings, &mut encoder);
    let mut out = format!("S {} {}", status_code(&status), mat.encodings().len());
    for (e, d) in encodings.iter().zip(mat.encodings()) {
        write!(
            out,
            " {},{},{}",
            d.mode() as i32,
            d.predefined,
            d.dct_params.num_distance_bands
        )
        .unwrap();
        // The upstream properties of RoundtripMatrices.
        assert_eq!(e.mode() as i32, d.mode() as i32);
        assert_eq!(e.predefined, d.predefined);
        assert_eq!(
            e.dct_params.num_distance_bands,
            d.dct_params.num_distance_bands
        );
    }
    (mat, out)
}

fn quant_weights(request: &str) -> String {
    if request == "es1-qw-dc" {
        let mut mat = DequantMatrices::default();
        let dc_quant = [1e+5f32, 1e+3, 1e+1];
        let status = dequant_matrices_set_custom_dc(&mut mat, &dc_quant);
        let mut out = format!("D {}", status_code(&status));
        for (c, &expected) in dc_quant.iter().enumerate() {
            let inv = mat.inv_dc_quant(c);
            write!(out, " {} {}", inv.to_bits(), mat.dc_quant(c).to_bits()).unwrap();
            // The upstream property (CheckSimilar): 10 bits of precision.
            let m = inv.abs().max(expected.abs());
            assert!(
                (inv - expected).abs() <= m / 1024.0,
                "DC {c}: {inv} {expected}"
            );
        }
        return out;
    }
    if request == "es1-qw-default" {
        let encodings = vec![QuantEncoding::library::<0>(); NUM_QUANT_TABLES as usize];
        let (mat, mut out) = roundtrip_quant_matrices(&encodings);
        let mut writer = BitWriter::new();
        let status = dequant_matrices_encode(&mat, &mut writer, LayerType::Header, None, None);
        pad(&mut writer);
        write!(
            out,
            " W {} {}",
            status_code(&status),
            hex(writer.get_span())
        )
        .unwrap();
        return out;
    }
    if let Some(rest) = request.strip_prefix("es1-qw-single ") {
        let table_idx: usize = rest.trim().parse().unwrap();
        let mut encodings = vec![QuantEncoding::library::<0>(); NUM_QUANT_TABLES as usize];
        encodings[table_idx] = DequantMatrices::library()[table_idx].clone();
        let (mat, mut out) = roundtrip_quant_matrices(&encodings);
        let mut writer = BitWriter::new();
        let status = dequant_matrices_encode(&mat, &mut writer, LayerType::Header, None, None);
        pad(&mut writer);
        write!(
            out,
            " W {} {}",
            status_code(&status),
            hex(writer.get_span())
        )
        .unwrap();
        return out;
    }
    if request == "es1-qw-raw" {
        let mut encodings = vec![QuantEncoding::library::<0>(); NUM_QUANT_TABLES as usize];
        let mut matrix = vec![0i32; 3 * 32 * 32];
        let mut rng = Rng::new(0);
        for v in &mut matrix {
            *v = rng.uniform_i(1, 256) as i32;
        }
        let qt_idx = AC_STRATEGY_TO_QUANT_TABLE_MAP[AcStrategyType::DCT32X32.0 as usize] as usize;
        encodings[qt_idx] = QuantEncoding::raw(&matrix, 2);
        let (mat, mut out) = roundtrip_quant_matrices(&encodings);
        let QuantEncodingData::Raw {
            qtable: Some(ref dec_qtable),
            qtable_den,
        } = *mat.encodings()[qt_idx].data()
        else {
            panic!("decoded RAW quant table");
        };
        assert_eq!(dec_qtable, &matrix, "RAW qtable roundtrips exactly");
        write!(out, " Q {} {}", dec_qtable.len(), qtable_den.to_bits()).unwrap();
        let mut writer = BitWriter::new();
        let status = dequant_matrices_encode(&mat, &mut writer, LayerType::Header, None, None);
        pad(&mut writer);
        write!(
            out,
            " W {} {}",
            status_code(&status),
            hex(writer.get_span())
        )
        .unwrap();
        return out;
    }
    if request == "es1-qw-uniform" {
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
        let st_comp = mat.ensure_computed(!0u32);
        let dc_quant = [1.0f32 / UNIFORM_QUANT; 3];
        let st_dc = dequant_matrices_set_custom_dc(&mut mat, &dc_quant);
        let mut writer = BitWriter::new();
        let st_enc = dequant_matrices_encode(&mat, &mut writer, LayerType::Header, None, None);
        pad(&mut writer);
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
            let m0 = mat.matrix(kind, 0)[0];
            assert!(
                (m0 - UNIFORM_QUANT).abs() <= 1e-6,
                "uniform DC quant {i}: {m0}"
            );
            write!(out, " {}", m0.to_bits()).unwrap();
        }
        for &v in &mat.matrix(AcStrategyType::DCT, 0)[..64] {
            write!(out, " {}", v.to_bits()).unwrap();
        }
        for &v in &mat.matrix(AcStrategyType::DCT16X16, 0)[..256] {
            write!(out, " {}", v.to_bits()).unwrap();
        }
        write!(out, " {}", hex(writer.get_span())).unwrap();
        return out;
    }
    panic!("quant weights request: {request}");
}

/// All encode halves of quant_weights_test.cc: DC, AllDefault, all eleven
/// single-table library cases (DCT through AFV0), RAW (via ModularFrameEncoder),
/// and DCTUniform. Invariant has no encode half.
#[test]
fn upstream_quant_weights_test_encode_halves_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = vec!["es1-qw-dc".to_string(), "es1-qw-default".to_string()];
    for table_idx in 0..=10 {
        requests.push(format!("es1-qw-single {table_idx}"));
    }
    requests.push("es1-qw-raw".to_string());
    requests.push("es1-qw-uniform".to_string());
    let count = compare_step1("es1-quant-weights", &requests, quant_weights);
    assert_eq!(count, 15);
}

// ---------------------------------------------------------------------------
// roundtrip_test.cc Float/Uint16/Uint8FrameRoundtripTest, lossy, 1 and 3
// channels, no extra channels, with and without a container.

/// roundtrip_test.cc GetTestImage<T> for `bytes`-wide samples converted by
/// ConvertTestPixel<T>, as native-endian bytes.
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

/// The port's run of the oracle's `es1-rt` request: the tokens up to the
/// encoder output and, unless ProcessOutput returned an admission result, the
/// held expectation and the compressed bytes.
fn roundtrip_encode_half(request: &str) -> (String, Option<JxlEncoderAdmission>) {
    let mut args = request.split_whitespace();
    args.next();
    let data_type: u32 = number(&mut args);
    let channels: u32 = number(&mut args);
    let lossless: i32 = number(&mut args);
    let container: i32 = number(&mut args);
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
    // SAFETY: The live encoder; no other reference while these calls run.
    let enc = unsafe { &mut *enc_ptr };
    write!(out, " {}", api::jxl_encoder_set_codestream_level(enc, 10).0).unwrap();
    write!(out, " {}", api::jxl_encoder_use_container(enc, container).0).unwrap();
    // test_utils.cc JxlBasicInfoSetFromPixelFormat for these formats.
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
        basic_info.num_extra_channels = 1;
    } else {
        basic_info.alpha_exponent_bits = 0;
        basic_info.alpha_bits = 0;
    }
    basic_info.xsize = xsize as u32;
    basic_info.ysize = ysize as u32;
    basic_info.uses_original_profile = lossless;
    let has_interleaved_alpha = u32::from(channels == 2 || channels == 4);
    basic_info.num_extra_channels = has_interleaved_alpha;
    write!(
        out,
        " {}",
        api::jxl_encoder_set_basic_info(enc, &basic_info).0
    )
    .unwrap();
    write!(out, " {}", enc.metadata().m.num_extra_channels).unwrap();
    let mut color_encoding = JxlColorEncoding::default();
    if data_type == 0 {
        api::jxl_color_encoding_set_to_linear_srgb(&mut color_encoding, i32::from(channels < 3));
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
    // SAFETY: The live encoder and a null source.
    let settings = unsafe { api::jxl_encoder_frame_settings_create(enc_ptr, std::ptr::null()) };
    write!(out, " {}", u8::from(!settings.is_null())).unwrap();
    // SAFETY: The live settings of the live encoder.
    let status = unsafe { api::jxl_encoder_set_frame_lossless(settings, lossless) };
    write!(out, " {}", status.0).unwrap();
    // SAFETY: As above; the buffer holds the test image.
    let status =
        unsafe { api::jxl_encoder_add_image_frame(settings, &format, Some(&original_bytes)) };
    write!(out, " {}", status.0).unwrap();
    // SAFETY: The settings calls have returned.
    let enc = unsafe { &mut *enc_ptr };
    write!(out, " {}", u8::from(enc.input_queue().is_empty())).unwrap();
    api::jxl_encoder_close_input(enc);
    // EncodeWithEncoder: a 64-byte buffer that doubles.
    let mut compressed = vec![0u8; 64];
    let mut next_out: *mut u8 = compressed.as_mut_ptr();
    let mut avail_out = compressed.len();
    let mut process_result = JxlEncoderStatus::NEED_MORE_OUTPUT;
    let mut admission = None;
    while process_result == JxlEncoderStatus::NEED_MORE_OUTPUT {
        // SAFETY: next_out points into `compressed` with avail_out bytes.
        process_result =
            unsafe { api::jxl_encoder_process_output(enc, &mut next_out, &mut avail_out) };
        if let Some(&checkpoint) = api::take_admissions().first() {
            admission = Some(checkpoint);
            break;
        }
        if process_result == JxlEncoderStatus::NEED_MORE_OUTPUT {
            // SAFETY: next_out points into `compressed`.
            let offset = unsafe { next_out.offset_from(compressed.as_ptr()) } as usize;
            compressed.resize(compressed.len() * 2, 0);
            // SAFETY: Within the resized buffer.
            next_out = unsafe { compressed.as_mut_ptr().add(offset) };
            avail_out = compressed.len() - offset;
        }
    }
    if admission.is_none() {
        // SAFETY: next_out points into `compressed`.
        let written = unsafe { next_out.offset_from(compressed.as_ptr()) } as usize;
        compressed.truncate(written);
        write!(
            out,
            " {} {}",
            u8::from(process_result == JxlEncoderStatus::SUCCESS),
            hex(&compressed)
        )
        .unwrap();
    }
    // SAFETY: Not used again.
    unsafe { api::jxl_encoder_destroy(enc_ptr) };
    (out, admission)
}

/// The admitted instances of the three frame roundtrip tests: lossy, 1 and 3
/// channels, no extra channels, with and without JxlEncoderUseContainer.
/// Each sets JxlEncoderSetCodestreamLevel(10), and the original writes the
/// level in a jxll box, so its output is a container even with
/// JxlEncoderUseContainer false. Encoder container (step 3): every history,
/// container output included, must match the original exactly, and the
/// decoder half runs on the bytes through both public decoders with the
/// test's events and format.
#[test]
fn upstream_roundtrip_test_frame_roundtrips_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();
    for data_type in [0u32, 3, 2] {
        for channels in [1u32, 3] {
            for container in 0..2 {
                requests.push(format!("es1-rt {data_type} {channels} 0 {container}"));
            }
        }
    }
    let originals = super::original_observations(&requests);
    let mut decodes = Vec::new();
    let mut exact = 0;
    for (request, cpp) in requests.iter().zip(&originals) {
        let (rust, admission) = roundtrip_encode_half(request);
        assert_eq!(admission, None, "no admission result: {request}");
        assert_eq!(rust, *cpp, "{request}");
        let c: Vec<&str> = cpp.split(' ').collect();
        assert!(
            c[12] == "1"
                && c[13].starts_with("0000000c4a584c200d0a870a")
                && c[13].contains("6a786c6c"),
            "the original writes a container with a jxll box: {request}"
        );
        exact += 1;
        let data_type = request.split(' ').nth(1).unwrap();
        let nc = request.split(' ').nth(2).unwrap();
        decodes.push(format!(
            "dpub-run 0 0 {} s4416 F{nc}.{data_type}.0.0.0 L1,1000000,0,1000,1",
            c[13]
        ));
    }
    println!("es1-roundtrip: {exact} C++/Rust histories matched exactly");
    assert_eq!(exact, 12);
    super::decoder_public::compare("es1-roundtrip-decode", decodes);
}

// ---------------------------------------------------------------------------
// jxl_test.cc and speed_tier_test.cc: test::Roundtrip's EncodeImageJXL.

#[path = "../support/encoder_step1.rs"]
pub(crate) mod helpers;

use helpers::{Encoded, JxlCompressParams, PackedColor, PackedPixelFile, encode_image_jxl};
use jxl::jxl::codestream_header::{JxlBlendMode, JxlFrameHeader};
use jxl::jxl::color_encoding::{
    ColorSpace, Primaries, RenderingIntent, TransferFunction, WhitePoint,
};

/// The raw fixtures of tools/encoder_step1_fixtures.py.
fn fixture(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/encoder-step1")
        .join(name)
}

/// The pixel source of an EncodeImageJXL case.
#[derive(Clone, Copy)]
pub(crate) enum Source {
    /// TestImage(): 8-bit RGB, little endian, "RGB_D65_SRG_Rel_SRG", one
    /// AddFrame with a zero frame header, ZeroFill.
    Zero,
    /// A testdata PNG through DecodeFromBytes and ClearMetadata, cropped by
    /// SetDimensions: the raw fixture (8-bit RGB, big endian, its iCCP
    /// profile primary, one frame with the PNG decoder's frame header).
    Png(&'static str, usize),
    /// Same raw pixel crop and PNG frame header as `Png`, with explicit CICP
    /// sRGB color encoding instead of an embedded ICC profile (for lossless
    /// roundtrips where `enc_icc_codec.cc` is not yet ported).
    PngSrgb(&'static str, usize),
}

/// One test::Roundtrip call: its EncodeImageJXL inputs.
#[derive(Clone)]
pub(crate) struct EjxlCase {
    pub(crate) source: Source,
    pub(crate) xsize: usize,
    pub(crate) ysize: usize,
    pub(crate) intensity_target: f32,
    pub(crate) distance: f32,
    pub(crate) allow_expert_options: bool,
    pub(crate) options: Vec<(u32, i64)>,
}

impl EjxlCase {
    pub(crate) fn new(source: Source, xsize: usize, ysize: usize, distance: f32) -> Self {
        Self {
            source,
            xsize,
            ysize,
            // PackedPixelFile's JxlEncoderInitBasicInfo, and DecodeImageAPNG
            // resets it for a non-PQ transfer function.
            intensity_target: 0.0,
            distance,
            allow_expert_options: false,
            options: Vec::new(),
        }
    }

    /// The frame header the case's PackedFrame carries: zero for
    /// TestImage::AddFrame; DecodeImageAPNG's for a still PNG (default
    /// delay 1/10 s, DisposeOp::NONE so save_as_reference, BlendOp::SOURCE so
    /// kReplace, full size, last), cropped by TestImage::CropLayerInfo.
    fn frame_info(&self) -> JxlFrameHeader {
        let mut h = JxlFrameHeader::default();
        if let Source::Png(..) | Source::PngSrgb(..) = self.source {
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
            Source::PngSrgb(name, source_xsize) => write!(
                out,
                " e 0 1 1 13 1 f {} {source_xsize}",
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

    /// The same PackedPixelFile for the port's EncodeImageJXL translation.
    pub(crate) fn ppf(&self) -> PackedPixelFile {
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
            Source::PngSrgb(name, source_xsize) => {
                let source = std::fs::read(fixture(&format!("{name}.u8"))).unwrap();
                let row = self.xsize * channels;
                let mut pixels = Vec::with_capacity(row * self.ysize);
                for y in 0..self.ysize {
                    let start = y * source_xsize * channels;
                    pixels.extend_from_slice(&source[start..start + row]);
                }
                (
                    PackedColor::Encoding(JxlColorEncoding {
                        color_space: ColorSpace(0),
                        white_point: WhitePoint(1),
                        primaries: Primaries(1),
                        transfer_function: TransferFunction(13),
                        rendering_intent: RenderingIntent(1),
                        ..JxlColorEncoding::default()
                    }),
                    pixels,
                    JxlEndianness(2),
                )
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

    pub(crate) fn params(&self) -> JxlCompressParams {
        JxlCompressParams {
            distance: self.distance,
            alpha_distance: 0.0,
            allow_expert_options: self.allow_expert_options,
            options: self.options.clone(),
        }
    }
}

/// A case the step 1 profile does not admit, with the reason.
pub(crate) struct NotAdmitted {
    case: EjxlCase,
    reason: &'static str,
}

/// Runs EncodeImageJXL cases on both encoders. Admitted cases must match the
/// original's result and bytes exactly; every port result that is an
/// admission must be listed in `not_admitted` (and vice versa) and must
/// coincide with an original that succeeds. The exact codestreams are then
/// decoded by both public decoders (float and 8-bit output, whole and
/// 64-byte input), which replaces the tests' Butteraugli and distance checks
/// and compares the decoded basic info (intensity target included).
pub(crate) fn compare_ejxl(
    family: &str,
    cases: &[EjxlCase],
    not_admitted: &[NotAdmitted],
) -> usize {
    let mut all: Vec<&EjxlCase> = cases.iter().collect();
    all.extend(not_admitted.iter().map(|n| &n.case));
    let requests: Vec<String> = all.iter().map(|case| case.request()).collect();
    let originals = super::original_observations(&requests);
    let mut decodes = Vec::new();
    for (index, ((case, request), cpp)) in all.iter().zip(&requests).zip(&originals).enumerate() {
        let rust = encode_image_jxl(&case.params(), &case.ppf());
        let expected_admission = index >= cases.len();
        match rust {
            Encoded::Bytes(bytes) => {
                assert!(
                    !expected_admission,
                    "{family}: listed as not admitted: {request}"
                );
                assert_eq!(format!("J 1 {}", hex(&bytes)), *cpp, "{family}: {request}");
                let file = hex(&bytes);
                decodes.push(format!(
                    "dpub-run 0 0 {file} s5184 F3.0.0.0.0 L1,1000000,0,1000,1"
                ));
                decodes.push(format!(
                    "dpub-run 0 0 {file} s5120 F3.2.0.0.0 L2,64,0,1000,1"
                ));
            }
            Encoded::Failed => panic!("{family}: the port failed: {request}"),
            Encoded::Admission(call, checkpoint) => {
                assert!(
                    expected_admission,
                    "{family}: admission {checkpoint:?} at {call}: {request}"
                );
                assert!(
                    cpp.starts_with("J 1 "),
                    "{family}: the original encodes: {request}"
                );
                println!(
                    "{family}: not admitted ({}): admission {checkpoint:?} at {call}",
                    not_admitted[index - cases.len()].reason
                );
            }
        }
    }
    println!(
        "{family}: {} C++/Rust EncodeImageJXL results matched exactly; {} not admitted",
        cases.len(),
        not_admitted.len()
    );
    super::decoder_public::compare(&format!("{family}-decode"), decodes);
    cases.len()
}

pub(crate) fn encode_image_jxl_for_parity(
    params: &JxlCompressParams,
    ppf: &PackedPixelFile,
) -> Encoded {
    encode_image_jxl(params, ppf)
}

pub(crate) fn encode_image_jxl_bytes(params: &JxlCompressParams, ppf: &PackedPixelFile) -> Vec<u8> {
    match encode_image_jxl(params, ppf) {
        Encoded::Bytes(bytes) => bytes,
        other => panic!("expected admitted EncodeImageJXL bytes, got {other:?}"),
    }
}

/// jxl_test.cc RoundtripSinglePixel, RoundtripSmallD1 (both intensity
/// targets), RoundtripUnalignedD2 and RoundtripD2Consistent (serial: the
/// upstream 8-thread pool does not change the bytes, and the test's property
/// is that two encodes of the same input are identical, which the port must
/// show as well).
#[test]
fn upstream_jxl_test_roundtrips_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let bliznaca = Source::Png("bliznaca", 500);
    let mut cases = vec![
        EjxlCase::new(Source::Zero, 1, 1, 1.0),
        EjxlCase::new(bliznaca, 500 / 8, 500 / 8, 1.0),
    ];
    let mut small_d1_100 = EjxlCase::new(bliznaca, 500 / 8, 500 / 8, 1.0);
    small_d1_100.intensity_target = 100.0;
    cases.push(small_d1_100);
    cases.push(EjxlCase::new(bliznaca, 500 / 12, 500 / 7, 2.0));
    let flower = Source::Png("flower", 48);
    for xsize in (41..=48).rev() {
        let mut case = EjxlCase::new(flower, xsize, 15, 2.0);
        case.options = vec![(0, 7)];
        // Roundtrip twice.
        cases.push(case.clone());
        cases.push(case);
    }
    for xsize in (41..=48).rev() {
        let mut case = EjxlCase::new(flower, xsize, 15, 2.0);
        case.options = vec![(0, 7)];
        let ppf = case.ppf();
        // The test's property on the port alone: identical results.
        assert_eq!(
            encode_image_jxl(&case.params(), &ppf),
            encode_image_jxl(&case.params(), &ppf),
            "RoundtripD2Consistent {xsize}"
        );
    }
    assert_eq!(compare_ejxl("es1-jxl-test", &cases, &[]), 20);
}

/// speed_tier_test.cc, the kSquirrel instances (effort 10 - 3 = 7) with
/// shrink8 true and false, including the shrink8 lossless roundtrip
/// (encoder step 5, issue #114).
#[test]
fn upstream_speed_tier_test_squirrel_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let bliznaca = Source::Png("bliznaca", 500);
    let squirrel = |xsize, ysize, distance| {
        let mut case = EjxlCase::new(bliznaca, xsize, ysize, distance);
        case.allow_expert_options = true;
        case.options = vec![(0, 7)];
        case
    };
    let cases = vec![
        squirrel(500 / 8, 500 / 8, 1.0),
        squirrel(500, 500, 1.0),
        squirrel(500 / 8, 500 / 8, 0.0),
    ];
    assert_eq!(compare_ejxl("es1-speed-tier", &cases, &[]), 3);
}

/// jxl_test.cc RoundtripLossless8LightningGradient (encoder step 8, issue #111;
/// embedded-ICC variant enabled in encoder step 6, issue #113):
/// tmshre_riaphotographs_srgb8.png (500x500 RGB 8-bit), lossless at effort 1
/// (kLightning), both sRGB and embedded-ICC, compared byte-for-byte with the
/// scalar oracle and decoded back.
#[test]
fn upstream_jxl_test_lossless_lightning_gradient_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut srgb_case = EjxlCase::new(Source::PngSrgb("riaphotographs", 500), 500, 500, 0.0);
    srgb_case.options = vec![(0, 1)];
    let mut icc_case = EjxlCase::new(Source::Png("riaphotographs", 500), 500, 500, 0.0);
    icc_case.options = vec![(0, 1)];
    assert_eq!(
        compare_ejxl(
            "es1-jxl-test-lightning-lossless",
            &[srgb_case, icc_case],
            &[]
        ),
        2
    );
}

/// speed_tier_test.cc, the kLightning instances (effort 10 - 9 = 1) on
/// bliznaca (62x62 shrink8 and 500x500 full, both sRGB and embedded ICC,
/// lossless distance 0.0 and lossy VarDCT distance 1.0), issues #111, #112,
/// and #113.
#[test]
fn upstream_speed_tier_test_lightning_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let lightning = |source, xsize, ysize, distance| {
        let mut case = EjxlCase::new(source, xsize, ysize, distance);
        case.allow_expert_options = true;
        case.options = vec![(0, 1)];
        case
    };
    let bliznaca_srgb = Source::PngSrgb("bliznaca", 500);
    let bliznaca_icc = Source::Png("bliznaca", 500);
    let cases = vec![
        lightning(bliznaca_srgb, 500 / 8, 500 / 8, 0.0),
        lightning(bliznaca_srgb, 500, 500, 0.0),
        lightning(bliznaca_icc, 500 / 8, 500 / 8, 0.0),
        lightning(bliznaca_icc, 500 / 8, 500 / 8, 1.0),
        lightning(bliznaca_icc, 500, 500, 1.0),
    ];
    assert_eq!(compare_ejxl("es1-speed-tier-lightning", &cases, &[]), 5);
}

/// modular_test.cc real-image cases (encoder step 5, issue #114):
/// RoundtripLosslessGroups128/512/1024, RoundtripLosslessCustomWpPermuteRCT
/// (bliznaca 100x100, effort 9, RCT 9 permute GBR, Weighted predictor),
/// RoundtripLossyDeltaPalette & RoundtripLossyDeltaPaletteWP (bliznaca
/// 300x100), and RoundtripLossy (bliznaca 500x500, modular d = 2.0).
#[test]
fn upstream_modular_test_real_images_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let bliznaca = Source::Png("bliznaca", 500);
    let ria = Source::Png("riaphotographs", 500);
    let mut cases = Vec::new();
    for gss in [0i64, 2, 3] {
        let mut c = EjxlCase::new(ria, 256, 256, 0.0);
        c.options = vec![(26, gss)];
        cases.push(c);
    }
    // RoundtripLosslessCustomWpPermuteRCT: bliznaca 100x100, RCT 9, Weighted (6), effort 9.
    let mut wp_rct = EjxlCase::new(bliznaca, 100, 100, 0.0);
    wp_rct.options = vec![(25, 9), (27, 6), (0, 9)];
    cases.push(wp_rct);
    // RoundtripLossyDeltaPalette: bliznaca 300x100, modular=1, lossy_palette=1, palette_colors=0.
    let mut dp = EjxlCase::new(bliznaca, 300, 100, 1.0);
    dp.options = vec![(11, 1), (23, 1), (22, 0)];
    cases.push(dp);
    // RoundtripLossyDeltaPaletteWP: bliznaca 300x100, lossless + lossy_palette=1, palette_colors=0, Weighted.
    let mut dp_wp = EjxlCase::new(bliznaca, 300, 100, 0.0);
    dp_wp.options = vec![(23, 1), (22, 0), (27, 6)];
    cases.push(dp_wp);
    // RoundtripLossy: bliznaca 500x500, modular=1, d = 2.0.
    let mut lossy = EjxlCase::new(bliznaca, 500, 500, 2.0);
    lossy.options = vec![(11, 1)];
    cases.push(lossy);

    assert_eq!(compare_ejxl("es5-modular-test", &cases, &[]), cases.len());
}

/// jxl_test.cc lossless variants (encoder step 5, issue #114):
/// RoundtripLossless8 (effort 7), RoundtripLossless8ThunderGradient (effort 2,
/// predictor 5 Gradient), and RoundtripLossless8Falcon (effort 3) on
/// tmshre_riaphotographs_srgb8.png (500x500 RGB 8-bit).
#[test]
fn upstream_jxl_test_lossless_variants_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let ria = Source::Png("riaphotographs", 500);
    let e7 = EjxlCase::new(ria, 500, 500, 0.0);
    let mut thunder_grad = EjxlCase::new(ria, 500, 500, 0.0);
    thunder_grad.options = vec![(0, 2), (27, 5)];
    let mut falcon = EjxlCase::new(ria, 500, 500, 0.0);
    falcon.options = vec![(0, 3)];
    assert_eq!(
        compare_ejxl("es5-jxl-test-lossless", &[e7, thunder_grad, falcon], &[]),
        3
    );
}

/// speed_tier_test.cc Modular lossless instances across all speed tiers
/// (efforts 2–9 on bliznaca 62x62 shrink8, plus effort 10 kGlacier and
/// effort 11 kTectonicPlate on bliznaca 8x8, issue #114).
#[test]
fn upstream_speed_tier_test_modular_all_tiers_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let bliznaca = Source::Png("bliznaca", 500);
    let mut cases = Vec::new();
    for effort in 2..=11i64 {
        let (w, h) = if effort >= 10 {
            (8, 8)
        } else {
            (500 / 8, 500 / 8)
        };
        let mut c = EjxlCase::new(bliznaca, w, h, 0.0);
        c.allow_expert_options = true;
        c.options = vec![(0, effort)];
        cases.push(c);
    }
    assert_eq!(compare_ejxl("es5-speed-tier-modular", &cases, &[]), 10);
}

// ---------------------------------------------------------------------------
// jxl_test.cc RoundtripGrayscale (through test::EncodeFile / ImageBundle).

/// Mirrors lib/jxl/test_utils.cc `EncodeFile` for an 8-bit grayscale sRGB
/// raw fixture using `encode_frame_image_bundle`.
fn encode_file_grayscale(
    path: &std::path::Path,
    xsize: usize,
    ysize: usize,
    distance: f32,
) -> String {
    let raw = std::fs::read(path).unwrap();
    assert_eq!(raw.len(), xsize * ysize);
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
                panic!("unexpected admission in RoundtripGrayscale: {a:?}")
            }
        })?;
        Ok(())
    })();
    format!("G {} {}", status_code(&st), hex(writer.get_span()))
}

/// jxl_test.cc RoundtripGrayscale: cvo9xd_keong_macan_grayscale.png (128x128
/// 8-bit sRGB grayscale) through the internal test::EncodeFile / ImageBundle
/// path at d1.0 (step 1 gate) and d8.0, compared byte-for-byte with the
/// scalar oracle and decoded back in both grayscale and RGB through both
/// public decoders.
#[test]
fn upstream_jxl_test_roundtrip_grayscale_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let path = fixture("keong_macan_gray.u8");
    let distances = [1.0f32, 8.0];
    let requests: Vec<String> = distances
        .iter()
        .map(|d| format!("es1-gray-ef {} 128 128 {}", path.display(), d.to_bits()))
        .collect();
    let originals = super::original_observations(&requests);
    let mut decodes = Vec::new();
    for ((request, &distance), cpp) in requests.iter().zip(&distances).zip(&originals) {
        let rust = encode_file_grayscale(&path, 128, 128, distance);
        assert_eq!(rust, *cpp, "es1-grayscale: {request}");
        let parts: Vec<&str> = cpp.split(' ').collect();
        assert_eq!(parts[0], "G");
        assert_eq!(parts[1], "0", "EncodeFile succeeds: {request}");
        let file = parts[2];
        // Decode as grayscale (1-channel float) and as RGB (3-channel float,
        // matching RoundtripGrayscale's third block with RGB_D65_SRG_Rel_SRG).
        decodes.push(format!(
            "dpub-run 0 0 {file} s5184 F1.0.0.0.0 L1,1000000,0,1000,1"
        ));
        decodes.push(format!(
            "dpub-run 0 0 {file} s5184 F3.0.0.0.0 L1,1000000,0,1000,1"
        ));
    }
    println!(
        "es1-grayscale: {} C++/Rust EncodeFile observations matched exactly",
        requests.len()
    );
    super::decoder_public::compare("es1-grayscale-decode", decodes);
}

// ---------------------------------------------------------------------------
// Step 1 gate: GetSomeTestImage content across all gate sizes.

/// Mirrors lib/jxl/test_image.cc `GetSomeTestImage`: 16-bit big-endian
/// interleaved samples generated with `jxl::Rng(seed)`.
pub(crate) fn get_some_test_image(
    xsize: usize,
    ysize: usize,
    num_channels: usize,
    seed: u16,
) -> Vec<u8> {
    let mut generator = Rng::new(u64::from(seed));
    let mut rng = |max_value: usize| -> usize { generator.uniform_u(0, max_value as u64) as usize };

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
    // SAFETY: The live encoder; no other reference while these calls run.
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
    // SAFETY: The live encoder and a null source.
    let settings = unsafe { api::jxl_encoder_frame_settings_create(enc_ptr, std::ptr::null()) };
    ok &= !settings.is_null();
    // SAFETY: The live settings of the live encoder.
    ok &= unsafe { api::jxl_encoder_set_frame_distance(settings, distance) }
        == JxlEncoderStatus::SUCCESS;
    let format = JxlPixelFormat {
        num_channels: channels,
        data_type: JxlDataType::UINT16,
        endianness: JxlEndianness::BIG,
        align: 0,
    };
    // SAFETY: As above; `pixels` holds the generated image.
    ok &= unsafe { api::jxl_encoder_add_image_frame(settings, &format, Some(&pixels)) }
        == JxlEncoderStatus::SUCCESS;
    // SAFETY: The settings calls have returned.
    let enc = unsafe { &mut *enc_ptr };
    api::jxl_encoder_close_input(enc);
    let mut compressed = vec![0u8; 64];
    let mut next_out = compressed.as_mut_ptr();
    let mut avail_out = compressed.len();
    let mut process_result = JxlEncoderStatus::NEED_MORE_OUTPUT;
    while process_result == JxlEncoderStatus::NEED_MORE_OUTPUT {
        // SAFETY: next_out points into `compressed` with avail_out bytes.
        process_result =
            unsafe { api::jxl_encoder_process_output(enc, &mut next_out, &mut avail_out) };
        assert!(
            api::take_admissions().is_empty(),
            "unexpected admission in es1-some"
        );
        if process_result == JxlEncoderStatus::NEED_MORE_OUTPUT {
            // SAFETY: next_out points into `compressed`.
            let offset = unsafe { next_out.offset_from(compressed.as_ptr()) } as usize;
            compressed.resize(compressed.len() * 2, 0);
            // SAFETY: Within the resized buffer.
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
    format!("T {} {}", u8::from(ok), hex(&compressed))
}

/// Step 1 gate (#118): GetSomeTestImage content across all gate sizes
/// (1x1, 7x7, 8x8, 9x17, 41..=48 x 15, 63x129, 256x256, 257x255, 512x1024),
/// in gray (1 channel) and RGB (3 channels), across d1.0, d0.5, d1.5, d2.9
/// and intensity targets 255 and 100.
#[test]
fn step1_gate_get_some_test_image_sizes_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    // Verify the Rust GetSomeTestImage generator matches the original byte-for-byte.
    let ref_pixels = super::original_observations(&["ectr-pixels 43 15 3 0".into()]).remove(0);
    assert_eq!(hex(&get_some_test_image(43, 15, 3, 0)), ref_pixels);

    let mut sizes = vec![(1, 1), (7, 7), (8, 8), (9, 17)];
    sizes.extend((41..=48).map(|x| (x, 15)));
    sizes.extend([(63, 129), (256, 256), (257, 255), (512, 1024)]);
    let distances = [1.0f32, 0.5, 1.5, 2.9];
    let intensities = [255.0f32, 100.0];
    let mut requests = Vec::new();
    let mut variant = 0usize;
    for &(xsize, ysize) in &sizes {
        for channels in [1u32, 3] {
            let distance = distances[variant % distances.len()];
            let intensity = intensities[variant % intensities.len()];
            let seed = (variant % 7) as u16;
            requests.push(format!(
                "es1-some {xsize} {ysize} {channels} {seed} {} {}",
                distance.to_bits(),
                intensity.to_bits()
            ));
            variant += 1;
        }
    }
    let count = compare_step1("es1-some", &requests, |request| {
        let mut args = request.split_whitespace();
        args.next();
        let xsize: usize = number(&mut args);
        let ysize: usize = number(&mut args);
        let channels: u32 = number(&mut args);
        let seed: u16 = number(&mut args);
        let dist_bits: u32 = number(&mut args);
        let intensity_bits: u32 = number(&mut args);
        encode_some_test_image(
            xsize,
            ysize,
            channels,
            seed,
            f32::from_bits(dist_bits),
            f32::from_bits(intensity_bits),
        )
    });
    assert_eq!(count, sizes.len() * 2);
}
