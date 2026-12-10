// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Encoder steps 11 & 12 (issues #108 and #107): brob compressed boxes and
// lossless JPEG recompression (`JxlEncoderAddJPEGFrame` and
// `JxlEncoderStoreJPEGMetadata`) against the original public C API and both
// public decoders (`JxlDecoderSetJPEGBuffer` and pixel decode).

#[path = "../support/jpeg_fixtures.rs"]
mod jpeg_fixtures;

use super::driver;
use super::{bits, lossy_history, output_schedule, run};
use jxl::jxl::decode::{
    JxlDecoderStatus, jxl_decoder_close_input, jxl_decoder_create, jxl_decoder_destroy,
    jxl_decoder_process_input, jxl_decoder_release_jpeg_buffer, jxl_decoder_set_input,
    jxl_decoder_set_jpeg_buffer, jxl_decoder_subscribe_events,
};
use std::path::PathBuf;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixture_path(rel: &str) -> String {
    let p = manifest_dir().join(rel);
    assert!(p.is_file(), "missing JPEG fixture: {}", p.display());
    p.to_str().expect("UTF-8 fixture path").to_owned()
}

fn fixture_arg(rel: &str) -> String {
    format!("@{}", fixture_path(rel))
}

fn fixture_bytes(rel: &str) -> Vec<u8> {
    std::fs::read(manifest_dir().join(rel)).expect("read JPEG fixture")
}

/// Reconstructs original JPEG bytes from a JXL container via the Rust public
/// decoder's `JxlDecoderSetJPEGBuffer` path with a growing buffer (starting at
/// `initial_cap`, matching `roundtrip_test::TestJPEGReconstruction`).
fn decode_jpeg_bytes_rust(jxl_bytes: &[u8], initial_cap: usize) -> Vec<u8> {
    // SAFETY: Standard Rust public decoder lifecycle with owned buffers.
    unsafe {
        let dec = jxl_decoder_create(std::ptr::null());
        assert!(!dec.is_null());
        assert_eq!(
            jxl_decoder_subscribe_events(
                &mut *dec,
                (JxlDecoderStatus::JPEG_RECONSTRUCTION.0 | JxlDecoderStatus::FULL_IMAGE.0) as i32,
            ),
            JxlDecoderStatus::SUCCESS
        );
        assert_eq!(
            jxl_decoder_set_input(&mut *dec, jxl_bytes.as_ptr(), jxl_bytes.len()),
            JxlDecoderStatus::SUCCESS
        );
        jxl_decoder_close_input(&mut *dec);
        assert_eq!(
            jxl_decoder_process_input(&mut *dec),
            JxlDecoderStatus::JPEG_RECONSTRUCTION
        );
        let mut buf = vec![0u8; initial_cap.max(1)];
        assert_eq!(
            jxl_decoder_set_jpeg_buffer(&mut *dec, buf.as_mut_ptr(), buf.len()),
            JxlDecoderStatus::SUCCESS
        );
        let mut status = jxl_decoder_process_input(&mut *dec);
        while status == JxlDecoderStatus::JPEG_NEED_MORE_OUTPUT {
            let remaining = jxl_decoder_release_jpeg_buffer(&mut *dec);
            let used = buf.len() - remaining;
            buf.resize(buf.len() * 2, 0);
            assert_eq!(
                jxl_decoder_set_jpeg_buffer(
                    &mut *dec,
                    buf.as_mut_ptr().add(used),
                    buf.len() - used,
                ),
                JxlDecoderStatus::SUCCESS
            );
            status = jxl_decoder_process_input(&mut *dec);
        }
        assert_eq!(status, JxlDecoderStatus::FULL_IMAGE);
        let remaining = jxl_decoder_release_jpeg_buffer(&mut *dec);
        let used = buf.len() - remaining;
        assert_eq!(
            jxl_decoder_process_input(&mut *dec),
            JxlDecoderStatus::SUCCESS
        );
        jxl_decoder_destroy(dec);
        buf.truncate(used);
        buf
    }
}

/// Extracts the final `P64` encoded container bytes from an `epub-run` line.
fn process_encoder_bytes(epub_line: &str) -> Vec<u8> {
    let field = epub_line
        .split(' ')
        .filter_map(|f| f.strip_prefix("P:"))
        .next_back()
        .expect("P: field in epub-run line");
    let (statuses, hex) = field.split_once(';').expect("status;hex");
    let hex = hex.split('/').next().unwrap();
    assert!(
        statuses.rsplit(':').next().unwrap().starts_with("0."),
        "ProcessEncoder did not succeed: {statuses}"
    );
    driver::unhex(hex)
}

/// Verifies both Rust and original C++ `JxlDecoderSetJPEGBuffer` paths
/// reconstruct `expected_jpeg` identically from `jxl_bytes`.
fn verify_jpeg_reconstruction_both_decoders(
    family: &str,
    cases: &[(Vec<u8>, Vec<u8>)],
    initial_cap: usize,
) {
    let mut decode_requests = Vec::new();
    for (jxl_bytes, expected_jpeg) in cases {
        let rust_recon = decode_jpeg_bytes_rust(jxl_bytes, initial_cap);
        assert_eq!(
            rust_recon.len(),
            expected_jpeg.len(),
            "{family}: Rust reconstructed JPEG length mismatch"
        );
        assert_eq!(
            rust_recon, *expected_jpeg,
            "{family}: Rust reconstructed JPEG bytes differ from original"
        );
        let file = driver::hex(jxl_bytes);
        decode_requests.push(format!(
            "dpub-run 0 0 {file} s12288 J{initial_cap} F3.2.0.0.0 L1,1000000,0,1000,1 j"
        ));
    }
    super::super::decoder_public::compare(family, decode_requests);
}

/// `roundtrip_test.cc::TestJPEGReconstructionWithIncompleteHuffmanCode` bytes.
fn incomplete_huffman_jpeg() -> Vec<u8> {
    let mut bytes = vec![
        // SOI
        0xff, 0xd8, // SOF
        0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00,
        // DQT
        0xff, 0xdb, 0x00, 0x43, 0x00, 0x03, 0x02, 0x02, 0x03, 0x02, 0x02, 0x03, 0x03, 0x03, 0x03,
        0x04, 0x03, 0x03, 0x04, 0x05, 0x08, 0x05, 0x05, 0x04, 0x04, 0x05, 0x0a, 0x07, 0x07, 0x06,
        0x08, 0x0c, 0x0a, 0x0c, 0x0c, 0x0b, 0x0a, 0x0b, 0x0b, 0x0d, 0x0e, 0x12, 0x10, 0x0d, 0x0e,
        0x11, 0x0e, 0x0b, 0x0b, 0x10, 0x16, 0x10, 0x11, 0x13, 0x14, 0x15, 0x15, 0x15, 0x0c, 0x0f,
        0x17, 0x18, 0x16, 0x14, 0x18, 0x12, 0x14, 0x15, 0x14, // DHT
        0xff, 0xc4, 0x01, 0x30, 0x00, // DC0 counts (total 12)
        0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, // DC0 symbols 0..11
        0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b,
        // AC3 counts (total 256)
        0x13, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01,
        0x01, 0xf9,
    ];
    bytes.extend(0u8..=255u8);
    bytes.extend_from_slice(&[
        // SOS
        0xff, 0xda, 0x00, 0x08, 0x01, 0x01, 0x03, 0x00, 0x3f, 0x00, // entropy coded data
        0xfc, 0xaa, 0x00, 0x00, // EOI
        0xff, 0xd9,
    ]);
    bytes
}

/// `jxl_test.cc::RoundtripJpegRecompressionEmptyExif` bytes.
fn empty_exif_jpeg() -> Vec<u8> {
    vec![
        // SOI
        0xff, 0xd8, // APP1 (Exif\0\0 with empty TIFF body)
        0xff, 0xe1, 0x00, 0x08, 0x45, 0x78, 0x69, 0x66, 0x00, 0x00, // DQT
        0xff, 0xdb, 0x00, 0x43, 0x00, 0x03, 0x02, 0x02, 0x03, 0x02, 0x02, 0x03, 0x03, 0x03, 0x03,
        0x04, 0x03, 0x03, 0x04, 0x05, 0x08, 0x05, 0x05, 0x04, 0x04, 0x05, 0x0a, 0x07, 0x07, 0x06,
        0x08, 0x0c, 0x0a, 0x0c, 0x0c, 0x0b, 0x0a, 0x0b, 0x0b, 0x0d, 0x0e, 0x12, 0x10, 0x0d, 0x0e,
        0x11, 0x0e, 0x0b, 0x0b, 0x10, 0x16, 0x10, 0x11, 0x13, 0x14, 0x15, 0x15, 0x15, 0x0c, 0x0f,
        0x17, 0x18, 0x16, 0x14, 0x18, 0x12, 0x14, 0x15, 0x14, // SOF
        0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00,
        // DHT
        0xff, 0xc4, 0x00, 0xd2, 0x00, 0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08,
        0x09, 0x0a, 0x0b, 0x10, 0x00, 0x02, 0x01, 0x03, 0x03, 0x02, 0x04, 0x03, 0x05, 0x05, 0x04,
        0x04, 0x00, 0x00, 0x01, 0x7d, 0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31,
        0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23,
        0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16,
        0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38,
        0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57,
        0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76,
        0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94,
        0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa,
        0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7,
        0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3,
        0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
        0xf9, 0xfa, // SOS
        0xff, 0xda, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3f, 0x00, // entropy coded data
        0xfc, 0xaa, 0xaf, // EOI
        0xff, 0xd9,
    ]
}

/// Issue #108 gate: compressed `brob` boxes across `brotli_effort` variants
/// (`-1`, `0`, `1`, `4`, `7`, `9`, `11`), empty/small/large (>128 KiB) boxes,
/// boxes before & after frames, double-`brob` passthrough (`compress_box=0`) vs
/// rejection (`compress_box=1`), and decoder-side box decompression parity.
#[test]
fn public_encoder_brob_boxes_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();
    let frame_setup = "Bw:16,h:12 G0 s-";
    let frame_add = format!("d0,{} a0,3,2,0,0,{},1,16,12", bits(1.0), 16 * 12 * 3);

    // 1. brotli_effort variants (option 32) on small, medium, and empty boxes.
    for effort in [-1i64, 0, 1, 4, 7, 9, 11] {
        let xml = driver::hex(
            b"<x:xmpmeta xmlns:x='adobe:ns:meta/'>brob compression effort parity test payload repeated repeated repeated</x:xmpmeta>",
        );
        let xml_len = xml.len() / 2;
        requests.push(run(
            0,
            0,
            &format!(
                "X {frame_setup} o0,32,{effort} O45786966,0,1 O786d6c20,{xml_len},1,{xml} {frame_add} F O6a756d62,512,1 Y P64 S"
            ),
        ));
    }

    // 2. Large box exceeding BrotliCompress's 128 KiB streaming chunk buffer.
    requests.push(run(
        0,
        0,
        &format!(
            "X {frame_setup} o0,32,4 O786d6c20,140000,1 {frame_add} F O45786966,65536,1 Y P64 S"
        ),
    ));
    requests.push(run(
        0,
        0,
        &format!("X {frame_setup} o0,32,0 O786d6c20,140000,1 {frame_add} Z P64 S"),
    ));

    // 3. Double-brob passthrough (already-compressed `brob` with compress_box=0
    // succeeds; compress_box=1 is rejected with API_USAGE).
    let precompressed_brob = {
        let mut payload = b"xml ".to_vec();
        let brotli = jxl::brotli::enc::brotli_compress_box(4, b"<xml>precompressed</xml>")
            .expect("brotli_compress_box");
        payload.extend_from_slice(&brotli);
        payload
    };
    let brob_hex = driver::hex(&precompressed_brob);
    let brob_len = precompressed_brob.len();
    requests.push(run(
        0,
        0,
        &format!(
            "X {frame_setup} O62726f62,{brob_len},0,{brob_hex} O62726f62,{brob_len},1,{brob_hex} {frame_add} Z P64 S"
        ),
    ));

    // 4. Compressed boxes through output processor / FlushInput.
    requests.push(run(
        0,
        0,
        &format!(
            "X {frame_setup} o0,32,5 w0,0,0,0 O45786966,256,1 i {frame_add} F i O786d6c20,1024,1 Y i r S"
        ),
    ));

    // 5. Invalid brotli_effort values rejected before compressing.
    requests.push(run(
        0,
        0,
        &format!("X {frame_setup} o0,32,-2 o0,32,12 o0,32,4 O786d6c20,64,1 {frame_add} Z P64 S"),
    ));

    let originals = super::original_runs_and_probes(&requests);
    let sample_brob_container = process_encoder_bytes(&originals.runs[3]);
    let sample_passthrough = process_encoder_bytes(&originals.runs[9]);
    let count = requests.len();
    let exact = super::compare_counted_with("brob-boxes", requests, Some(originals));
    assert_eq!(exact, count, "every brob box history is exact");

    // Verify both public decoders decompress brob boxes identically.
    let mut dec_reqs = Vec::new();
    for bytes in [&sample_brob_container, &sample_passthrough] {
        let file = driver::hex(bytes);
        dec_reqs.push(format!(
            "dpub-run 0 0 {file} d1 s17472 L1,1000000,64,1000,1"
        ));
        dec_reqs.push(format!(
            "dpub-run 0 0 {file} d0 s17472 L1,1000000,64,1000,1"
        ));
    }
    super::super::decoder_public::compare("brob-boxes-decode", dec_reqs);
}

/// Upstream `encode_test` and `roundtrip_test` JPEG recompression cases:
/// - `encode_test`: `AddJPEGAfterCloseTest`, `JPEGReconstructionTest`,
///   `ProgressiveJPEGReconstructionTest`, `JPEGFrameTest`
/// - `roundtrip_test`: `TestJPEGReconstruction`,
///   `TestJPEGReconstructionNon444LFS`,
///   `TestJPEGReconstructionWithIncompleteHuffmanCode`
#[test]
fn upstream_encode_and_roundtrip_jpeg_tests_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let flower420_rel = "tests/data/decode-test/flower.png.im_q85_420.jpg";
    let flower420_arg = fixture_arg(flower420_rel);
    let flower420_bytes = fixture_bytes(flower420_rel);
    let cropped_rel = "tests/data/ycbcr-jpeg-420.jpg";
    let cropped_arg = fixture_arg(cropped_rel);
    let incomplete_bytes = incomplete_huffman_jpeg();
    let incomplete_hex = driver::hex(&incomplete_bytes);

    let mut requests = Vec::new();

    // 0. encode_test::AddJPEGAfterCloseTest
    requests.push(run(0, 0, &format!("Z s- j0,{flower420_arg} e")));

    // 1. encode_test::JPEGReconstructionTest
    requests.push(run(0, 0, &format!("s- J1 j0,{flower420_arg} Z P64 e")));

    // 2. encode_test::ProgressiveJPEGReconstructionTest
    requests.push(run(
        0,
        0,
        &format!("s- o0,17,1 J1 j0,{flower420_arg} Z P64 e"),
    ));

    // 3..5. encode_test::JPEGFrameTest (3 valid skip_basic_info / skip_color_encoding combinations)
    // ycbcr-jpeg-420.jpg is 65x33 (4:2:0).
    requests.push(run(
        0,
        0,
        &format!("s- o0,0,1 Bw:65,h:33,orig:1 G0 j0,{cropped_arg} Z P64 e"),
    ));
    requests.push(run(
        0,
        0,
        &format!("s- o0,0,1 Bw:65,h:33,orig:1 j0,{cropped_arg} Z P64 e"),
    ));
    requests.push(run(0, 0, &format!("s- o0,0,1 j0,{cropped_arg} Z P64 e")));

    // 6. roundtrip_test::TestJPEGReconstruction
    requests.push(run(0, 0, &format!("s- U1 J1 j0,{flower420_arg} Z P64 e")));

    // 7..8. roundtrip_test::TestJPEGReconstructionNon444LFS (lfs=0 and lfs=1)
    requests.push(run(
        0,
        0,
        &format!("s- o0,42,0 U1 J1 j0,{flower420_arg} Z P64 e"),
    ));
    requests.push(run(
        0,
        0,
        &format!("s- o0,42,1 U1 J1 j0,{flower420_arg} Z P64 e"),
    ));

    // 9. roundtrip_test::TestJPEGReconstructionWithIncompleteHuffmanCode
    requests.push(run(0, 0, &format!("s- U1 J1 j0,{incomplete_hex} Z P64 e")));

    let originals = super::original_runs_and_probes(&requests);
    let recon_cases = vec![
        (
            process_encoder_bytes(&originals.runs[1]),
            flower420_bytes.clone(),
        ),
        (
            process_encoder_bytes(&originals.runs[2]),
            flower420_bytes.clone(),
        ),
        (
            process_encoder_bytes(&originals.runs[6]),
            flower420_bytes.clone(),
        ),
        (
            process_encoder_bytes(&originals.runs[7]),
            flower420_bytes.clone(),
        ),
        (
            process_encoder_bytes(&originals.runs[8]),
            flower420_bytes.clone(),
        ),
        (
            process_encoder_bytes(&originals.runs[9]),
            incomplete_bytes.clone(),
        ),
    ];
    let lfs0_jxl = process_encoder_bytes(&originals.runs[7]);
    let lfs1_jxl = process_encoder_bytes(&originals.runs[8]);
    let jpeg_frame_jxl = process_encoder_bytes(&originals.runs[5]);

    let count = requests.len();
    let exact =
        super::compare_counted_with("upstream-encode-roundtrip-jpeg", requests, Some(originals));
    assert_eq!(
        exact, count,
        "every upstream encode/roundtrip JPEG case is exact"
    );

    // Verify exact JPEG byte reconstruction through BOTH Rust and C++ decoders.
    verify_jpeg_reconstruction_both_decoders(
        "upstream-encode-roundtrip-jpeg-recon",
        &recon_cases,
        128,
    );

    // Verify pixel decode parity for JPEGFrameTest and Non444LFS (and confirm
    // LFS 0 vs LFS 1 produce distinct pixel decodes as in roundtrip_test).
    let mut pixel_reqs = Vec::new();
    for jxl_bytes in [&lfs0_jxl, &lfs1_jxl, &jpeg_frame_jxl] {
        let file = driver::hex(jxl_bytes);
        pixel_reqs.push(format!(
            "dpub-run 0 0 {file} s4096 F3.2.0.0.0 L1,1000000,0,1000,1"
        ));
    }
    let pixel_origs = super::super::original_observations(&pixel_reqs);
    assert_ne!(
        pixel_origs[0], pixel_origs[1],
        "Non444LFS: lfs=0 and lfs=1 must decode to distinct pixels"
    );
    super::super::decoder_public::compare("upstream-encode-roundtrip-jpeg-pixels", pixel_reqs);
}

/// All 18 upstream `jxl_test::RoundtripJpegRecompression*` cases (including
/// `RoundtripJpegRecompressionMetadata`, `EmptyExif`, `Restarts`,
/// `OrientationICC`, and all `ToPixels*` variants).
#[test]
fn upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let file_cases = [
        (
            "444",
            "upstream/libjxl/testdata/jxl/flower/flower.png.im_q85_444.jpg",
        ),
        (
            "gray",
            "upstream/libjxl/testdata/jxl/flower/flower.png.im_q85_gray.jpg",
        ),
        (
            "420",
            "upstream/libjxl/testdata/jxl/flower/flower.png.im_q85_420.jpg",
        ),
        (
            "luma_subsample",
            "upstream/libjxl/testdata/jxl/flower/flower.png.im_q85_luma_subsample.jpg",
        ),
        (
            "444_1x2",
            "upstream/libjxl/testdata/jxl/flower/flower.png.im_q85_444_1x2.jpg",
        ),
        (
            "422",
            "upstream/libjxl/testdata/jxl/flower/flower.png.im_q85_422.jpg",
        ),
        (
            "440",
            "upstream/libjxl/testdata/jxl/flower/flower.png.im_q85_440.jpg",
        ),
        (
            "asymmetric",
            "upstream/libjxl/testdata/jxl/flower/flower.png.im_q85_asymmetric.jpg",
        ),
        (
            "420_progr",
            "upstream/libjxl/testdata/jxl/flower/flower.png.im_q85_420_progr.jpg",
        ),
        (
            "metadata",
            "upstream/libjxl/testdata/jxl/jpeg_reconstruction/1x1_exif_xmp.jpg",
        ),
        (
            "restarts",
            "upstream/libjxl/testdata/jxl/jpeg_reconstruction/bicycles_restarts.jpg",
        ),
        (
            "orientation_icc",
            "upstream/libjxl/testdata/jxl/jpeg_reconstruction/sideways_bench.jpg",
        ),
        (
            "420_mul16",
            "upstream/libjxl/testdata/jxl/flower/flower_cropped.jpg",
        ),
    ];

    let empty_exif = empty_exif_jpeg();
    let empty_exif_hex = driver::hex(&empty_exif);

    let mut requests = Vec::new();
    let mut orig_jpegs = Vec::new();
    for &(_name, rel) in &file_cases {
        let arg = fixture_arg(rel);
        requests.push(run(0, 0, &format!("s- U1 J1 j0,{arg} Z P64 e")));
        orig_jpegs.push(fixture_bytes(rel));
    }
    // RoundtripJpegRecompressionEmptyExif
    requests.push(run(0, 0, &format!("s- U1 J1 j0,{empty_exif_hex} Z P64 e")));
    orig_jpegs.push(empty_exif);

    let originals = super::original_runs_and_probes(&requests);
    let mut recon_cases = Vec::new();
    for (orig_run, jpeg) in originals.runs.iter().zip(orig_jpegs) {
        recon_cases.push((process_encoder_bytes(orig_run), jpeg));
    }

    let count = requests.len();
    let exact = super::compare_counted_with(
        "upstream-jxl-test-roundtrip-jpeg",
        requests,
        Some(originals),
    );
    assert_eq!(
        exact, count,
        "all upstream jxl_test RoundtripJpegRecompression* cases are exact"
    );

    // Exact JPEG byte reconstruction through BOTH Rust and C++ decoders.
    verify_jpeg_reconstruction_both_decoders(
        "upstream-jxl-test-roundtrip-jpeg-recon",
        &recon_cases,
        256,
    );

    // Pixel decode parity for the 5 ToPixels* cases (444, 420, 420 early flush,
    // 420 mul16 / flower_cropped, asymmetric) plus metadata/orientation_icc.
    let mut pixel_reqs = Vec::new();
    for idx in [0usize, 2, 7, 9, 11, 12] {
        let file = driver::hex(&recon_cases[idx].0);
        pixel_reqs.push(format!(
            "dpub-run 0 0 {file} s4096 F3.2.0.0.0 L1,1000000,0,1000,1"
        ));
    }
    // RoundtripJpegRecompressionToPixels420EarlyFlush (flush / progressive DC):
    let file_420 = driver::hex(&recon_cases[2].0);
    pixel_reqs.push(format!(
        "dpub-run 0 0 {file_420} s4096 F3.2.0.0.0 L2,256,0,1000,1"
    ));
    super::super::decoder_public::compare("upstream-jxl-test-roundtrip-jpeg-pixels", pixel_reqs);
}

/// Genuine cjpeg fixtures, non-interleaved / partially-interleaved / RGB JPEGs,
/// encoder options (efforts 1/3/7/9, CfL on/off, LFS 0/1, compress_boxes 0/1,
/// keep_exif/xmp 0/1, brotli_effort, lossless flag, output processor), and
/// multi-frame JPEG input.
#[test]
fn public_encoder_jpeg_corpus_options_and_multiframe_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let corpus = [
        "tests/data/jpeg-metadata/baseline.jpg",
        "tests/data/jpeg-metadata/progressive.jpg",
        "tests/data/jpeg-metadata/gray.jpg",
        "tests/data/jpeg-metadata/restarts.jpg",
        "tests/data/jpeg-reconstruction/rgb-baseline.jpg",
        "tests/data/jpeg-reconstruction/rgb-progressive.jpg",
        "tests/data/jpeg-reconstruction/rgb-restarts.jpg",
        "tests/data/jpeg-writer/chunked-baseline.jpg",
        "tests/data/jpeg-writer/large-progressive.jpg",
        "tests/data/ycbcr-jpeg-420.jpg",
        "tests/data/ycbcr-jpeg-444-3x257.jpg",
        "tests/data/ycbcr-jpeg-440-1x1.jpg",
        "tests/data/ycbcr-jpeg-422-1x1.jpg",
    ];

    let mut requests = Vec::new();
    let mut recon_indices = Vec::new();
    let mut recon_jpegs = Vec::new();

    for &rel in &corpus {
        let arg = fixture_arg(rel);
        recon_indices.push(requests.len());
        recon_jpegs.push(fixture_bytes(rel));
        requests.push(run(0, 0, &format!("s- U1 J1 j0,{arg} Z P64 e")));
    }

    let icc_bytes = fixture_bytes("tests/data/decode-test/scRGB-v2.icc");
    let synthetic_corpus = [
        jpeg_fixtures::non_interleaved_420(),
        jpeg_fixtures::partially_interleaved_420(),
        jpeg_fixtures::non_interleaved_444(),
        jpeg_fixtures::partially_interleaved_444(),
        jpeg_fixtures::asymmetric_ycbcr(),
        jpeg_fixtures::luma_subsample_ycbcr(),
        jpeg_fixtures::restarts_420(),
        jpeg_fixtures::orientation_icc_jpeg(&icc_bytes),
    ];
    for bytes in synthetic_corpus {
        let hex = driver::hex(&bytes);
        recon_indices.push(requests.len());
        recon_jpegs.push(bytes);
        requests.push(run(0, 0, &format!("s- U1 J1 j0,{hex} Z P64 e")));
    }

    // Effort & option sweeps on baseline 4:4:4 and metadata JPEG.
    let rgb_base = fixture_arg("tests/data/jpeg-reconstruction/rgb-baseline.jpg");
    let meta_jpg = fixture_arg("tests/data/decode-test/1x1_exif_xmp.jpg");
    let meta_bytes = fixture_bytes("tests/data/decode-test/1x1_exif_xmp.jpg");
    for effort in [1i64, 3, 7, 9] {
        requests.push(run(
            0,
            0,
            &format!("s- U1 J1 o0,0,{effort} j0,{rgb_base} Z P64 e"),
        ));
    }
    // CfL off vs on (option 30), LFS 0 vs 1 (option 42), lossless flag on JPEG.
    requests.push(run(
        0,
        0,
        &format!("s- U1 J1 o0,30,0 j0,{rgb_base} Z P64 e"),
    ));
    requests.push(run(
        0,
        0,
        &format!("s- U1 J1 o0,30,1 j0,{rgb_base} Z P64 e"),
    ));
    requests.push(run(
        0,
        0,
        &format!("s- U1 J1 o0,42,0 j0,{rgb_base} Z P64 e"),
    ));
    requests.push(run(
        0,
        0,
        &format!("s- U1 J1 o0,42,1 j0,{rgb_base} Z P64 e"),
    ));
    requests.push(run(0, 0, &format!("s- U1 J1 y0,1 j0,{rgb_base} Z P64 e")));
    // Metadata options: compress_boxes=0, brotli_effort=2/4/9/11 on meta_jpg
    // and brotli_effort=0 on rgb_base, keep_exif=0/keep_xmp=0 (without jbrd).
    recon_indices.push(requests.len());
    recon_jpegs.push(meta_bytes.clone());
    requests.push(run(
        0,
        0,
        &format!("s- U1 J1 o0,33,0 j0,{meta_jpg} Z P64 e"),
    ));
    for brotli_effort in [2i64, 4, 9, 11] {
        recon_indices.push(requests.len());
        recon_jpegs.push(meta_bytes.clone());
        requests.push(run(
            0,
            0,
            &format!("s- U1 J1 o0,32,{brotli_effort} j0,{meta_jpg} Z P64 e"),
        ));
    }
    requests.push(run(
        0,
        0,
        &format!("s- U1 J1 o0,32,0 j0,{rgb_base} Z P64 e"),
    ));
    requests.push(run(
        0,
        0,
        &format!("s- U1 J0 o0,35,0 j0,{meta_jpg} Z P64 e"),
    ));
    requests.push(run(
        0,
        0,
        &format!("s- U1 J0 o0,36,0 j0,{meta_jpg} Z P64 e"),
    ));
    requests.push(run(
        0,
        0,
        &format!("s- U1 J0 o0,35,0 o0,36,0 j0,{meta_jpg} Z P64 e"),
    ));
    // Raw codestream without container (J0 U0) and with output processor.
    requests.push(run(0, 0, &format!("s- U0 J0 j0,{rgb_base} Z P64 e")));
    requests.push(run(
        0,
        0,
        &format!("s- U1 J1 w0,0,0,0 j0,{meta_jpg} Z i r e"),
    ));

    // Multi-frame JPEG input (animation of 2 JPEG frames + mixed JPEG & pixel
    // frame in an original-profile animation).
    let base_arg = fixture_arg("tests/data/jpeg-metadata/baseline.jpg");
    let prog_arg = fixture_arg("tests/data/jpeg-metadata/progressive.jpg");
    let base_bytes = fixture_bytes("tests/data/jpeg-metadata/baseline.jpg");
    let parsed_base =
        jxl::jxl::jpeg::enc_jpeg_data::parse_jpg(&base_bytes).expect("parse baseline.jpg");
    let (w, h) = (parsed_base.width as usize, parsed_base.height as usize);
    requests.push(run(
        0,
        0,
        &format!(
            "Bw:{w},h:{h},orig:1,anim:1,tn:30,td:1 G0 s- \
             h0,10,0,0,0,0,0,0,0,0,0,0,0,0,0 j0,{base_arg} \
             h0,20,0,0,1,0,0,0,0,0,0,0,0,0,0 j0,{prog_arg} Z P64 S"
        ),
    ));
    requests.push(run(
        0,
        0,
        &format!(
            "U1 Bw:{w},h:{h},orig:1,anim:1,tn:30,td:1 G0 s- \
             h0,15,0,0,0,0,0,0,0,0,0,0,0,0,0 j0,{base_arg} \
             h0,15,0,0,1,0,0,0,0,0,0,0,0,0,0 y0,1 a0,3,2,0,0,{},1,{w},{h} Z P64 S",
            w * h * 3
        ),
    ));

    let originals = super::original_runs_and_probes(&requests);
    let recon_cases: Vec<(Vec<u8>, Vec<u8>)> = recon_indices
        .iter()
        .zip(recon_jpegs)
        .map(|(&idx, orig)| (process_encoder_bytes(&originals.runs[idx]), orig))
        .collect();

    let count = requests.len();
    let exact =
        super::compare_counted_with("jpeg-corpus-options-multiframe", requests, Some(originals));
    assert_eq!(
        exact, count,
        "every JPEG corpus/options/multiframe history is exact"
    );

    verify_jpeg_reconstruction_both_decoders("jpeg-corpus-options-recon", &recon_cases, 256);
}

/// Malformed, truncated, and unsupported JPEG rejections compared against the
/// original C++ encoder for identical statuses and error codes.
#[test]
fn public_encoder_jpeg_rejections_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let valid_base = fixture_bytes("tests/data/jpeg-metadata/baseline.jpg");
    let valid_prog = fixture_bytes("tests/data/jpeg-metadata/progressive.jpg");
    let valid_rest = fixture_bytes("tests/data/jpeg-metadata/restarts.jpg");
    let cmyk_hex = driver::hex(&jpeg_fixtures::cmyk_4comp_jpeg());
    let base_arg = fixture_arg("tests/data/jpeg-metadata/baseline.jpg");
    let meta_arg = fixture_arg("tests/data/decode-test/1x1_exif_xmp.jpg");

    let mut malformed: Vec<Vec<u8>> = vec![
        // Empty, 1-byte, bad SOI.
        vec![],
        vec![0xff],
        vec![0xff, 0xd9],
        vec![0x00, 0x00, 0xff, 0xd8],
        // SOI only (missing SOF/SOS/EOI).
        vec![0xff, 0xd8],
        vec![0xff, 0xd8, 0xff, 0xd9],
        // Arithmetic coding SOF9 (0xc9) and SOF10 (0xca).
        vec![
            0xff, 0xd8, 0xff, 0xc9, 0x00, 0x0b, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11,
            0x00, 0xff, 0xd9,
        ],
        vec![
            0xff, 0xd8, 0xff, 0xca, 0x00, 0x0b, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11,
            0x00, 0xff, 0xd9,
        ],
        // 12-bit precision SOF0.
        vec![
            0xff, 0xd8, 0xff, 0xc0, 0x00, 0x0b, 0x0c, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11,
            0x00, 0xff, 0xd9,
        ],
        // Zero width / zero height / 0 components / 5 components.
        vec![
            0xff, 0xd8, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x00, 0x00, 0x01, 0x01, 0x01, 0x11,
            0x00, 0xff, 0xd9,
        ],
        vec![
            0xff, 0xd8, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x01, 0x00, 0x00, 0x01, 0x01, 0x11,
            0x00, 0xff, 0xd9,
        ],
        vec![
            0xff, 0xd8, 0xff, 0xc0, 0x00, 0x08, 0x08, 0x00, 0x01, 0x00, 0x01, 0x00, 0xff, 0xd9,
        ],
        // Duplicate component ID in SOF.
        vec![
            0xff, 0xd8, 0xff, 0xc0, 0x00, 0x0e, 0x08, 0x00, 0x08, 0x00, 0x08, 0x02, 0x01, 0x11,
            0x00, 0x01, 0x11, 0x00, 0xff, 0xd9,
        ],
        // Non-integral subsampling ratio (h=2 and h=3).
        vec![
            0xff, 0xd8, 0xff, 0xc0, 0x00, 0x0e, 0x08, 0x00, 0x08, 0x00, 0x08, 0x02, 0x01, 0x21,
            0x00, 0x02, 0x31, 0x00, 0xff, 0xd9,
        ],
        // Empty DQT (len=2) and zero quant value.
        vec![0xff, 0xd8, 0xff, 0xdb, 0x00, 0x02, 0xff, 0xd9],
        {
            let mut d = vec![0xff, 0xd8, 0xff, 0xdb, 0x00, 0x43, 0x00];
            d.extend([0u8; 64]);
            d.extend([0xff, 0xd9]);
            d
        },
        // Bad DHT: invalid slot_id 0x20, oversubscribed counts.
        {
            let mut d = vec![0xff, 0xd8, 0xff, 0xc4, 0x00, 0x13, 0x20];
            d.extend([0u8; 16]);
            d.extend([0xff, 0xd9]);
            d
        },
        {
            let mut d = vec![0xff, 0xd8, 0xff, 0xc4, 0x00, 0x16, 0x00, 0x03];
            d.extend([0u8; 15]);
            d.extend([0u8, 1, 2, 0xff, 0xd9]);
            d
        },
        // Duplicate DRI.
        vec![
            0xff, 0xd8, 0xff, 0xdd, 0x00, 0x04, 0x00, 0x01, 0xff, 0xdd, 0x00, 0x04, 0x00, 0x01,
            0xff, 0xd9,
        ],
        // SOS before SOF.
        vec![
            0xff, 0xd8, 0xff, 0xda, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3f, 0x00, 0xff, 0xd9,
        ],
    ];

    // Truncated prefixes of real baseline, progressive, and restart JPEGs.
    for sample in [&valid_base, &valid_prog, &valid_rest] {
        for frac in [
            2usize,
            10,
            30,
            80,
            sample.len() / 2,
            sample.len() - 3,
            sample.len() - 1,
        ] {
            if frac < sample.len() {
                malformed.push(sample[..frac].to_vec());
            }
        }
    }

    let mut requests = Vec::new();
    for bad in &malformed {
        let payload = if bad.is_empty() {
            "-".to_string()
        } else {
            driver::hex(bad)
        };
        requests.push(run(0, 0, &format!("s- U1 J1 j0,{payload} e")));
    }

    // Unsupported CMYK JPEG (4 components): with J1 (fails JBRD) and J0 (fails at ProcessOutput).
    requests.push(run(0, 0, &format!("s- U1 J1 j0,{cmyk_hex} e")));
    requests.push(run(0, 0, &format!("s- U1 J0 j0,{cmyk_hex} e Z P64 e")));
    // Unsupported subsampled RGB JPEG (color_transform=NONE with subsampling).
    let rgb_sub_hex = driver::hex(&jpeg_fixtures::rgb_subsample_blue_jpeg());
    requests.push(run(0, 0, &format!("s- U1 J1 j0,{rgb_sub_hex} Z P64 e")));

    // API usage errors:
    // 1. Adding JPEG frame to XYB codestream (orig:0).
    requests.push(run(
        0,
        0,
        &format!("Bw:16,h:16,orig:0 G0 s- j0,{base_arg} e"),
    ));
    // 2. Dimension mismatch between basic info and JPEG frame.
    requests.push(run(
        0,
        0,
        &format!("Bw:100,h:100,orig:1 G0 s- j0,{base_arg} e"),
    ));
    // 3. store_jpeg_metadata=1 with jpeg_keep_exif=0 or jpeg_keep_xmp=0.
    requests.push(run(0, 0, &format!("s- U1 J1 o0,35,0 j0,{meta_arg} e")));
    requests.push(run(0, 0, &format!("s- U1 J1 o0,36,0 j0,{meta_arg} e")));
    // 4. Adding JPEG after CloseFrames.
    requests.push(run(0, 0, &format!("s- F j0,{base_arg} e")));

    // 5. Mixing lossy pixel frame + brob + invalid box types.
    let sched = output_schedule(4096);
    requests.push(run(
        0,
        0,
        &format!(
            "X {} O6a627264,16,1 Z {sched} e S",
            lossy_history(8, 8, false, 0, 1, 1.0, 0, "", "")
        ),
    ));

    let count = requests.len();
    let exact = super::compare_counted("jpeg-rejections", requests);
    assert_eq!(exact, count, "every JPEG rejection history is exact");
}

/// Compact multi-threaded runner gate covering JPEG CfL, non-444, progressive,
/// restarts, metadata, and multi-frame JPEG encoding across all parallel runners.
#[test]
fn public_encoder_jpeg_parallel_runner_gate_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let cases = [
        "tests/data/jpeg-reconstruction/rgb-baseline.jpg",
        "tests/data/jpeg-reconstruction/rgb-progressive.jpg",
        "tests/data/jpeg-reconstruction/rgb-restarts.jpg",
        "tests/data/jpeg-metadata/gray.jpg",
        "tests/data/decode-test/1x1_exif_xmp.jpg",
        "tests/data/jpeg-writer/chunked-baseline.jpg",
        "tests/data/jpeg-writer/large-progressive.jpg",
    ];
    let mut requests = Vec::new();
    for rel in cases {
        let arg = fixture_arg(rel);
        requests.push(run(0, 0, &format!("s- U1 J1 j0,{arg} Z P64 e")));
    }
    let icc_bytes = fixture_bytes("tests/data/decode-test/scRGB-v2.icc");
    let orient_hex = driver::hex(&jpeg_fixtures::orientation_icc_jpeg(&icc_bytes));
    requests.push(run(0, 0, &format!("s- U1 J1 j0,{orient_hex} Z P64 e")));
    let count = requests.len();
    let exact = super::compare_counted("jpeg-parallel-runner-gate", requests);
    assert_eq!(exact, count, "every JPEG runner-gate history is exact");
}

// encoder runners (encoder step 13)
mod runners {
    runner_gates! {
        public_encoder_brob_boxes_match_original;
        public_encoder_jpeg_parallel_runner_gate_matches_original;
    }
}
// end encoder runners
