// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// The cases of lib/extras/gain_map_test.cc, and the retained capture of the
// pinned original's answers (tests/data/README.md, "Gain map bundles"), which
// this file replays without compiling, linking or invoking C++.
// tests/parity/gain_map.rs compares the same requests with the live original.

#[path = "common/gain_map.rs"]
mod gain_map_protocol;

use jxl::jxl::color_encoding::JxlColorEncoding;
use jxl::jxl::dec_bit_reader::BitReader;
use jxl::jxl::encode::jxl_color_encoding_set_to_linear_srgb;
use jxl::jxl::gain_map::{
    JxlGainMapBundle, jxl_gain_map_get_bundle_size, jxl_gain_map_read_bundle,
    jxl_gain_map_write_bundle,
};
use jxl::jxl::icc_codec::ICCReader;
use jxl::jxl::padded_bytes::PaddedBytes;
use std::path::PathBuf;

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn retained(name: &str) -> Vec<String> {
    std::fs::read_to_string(data(name))
        .unwrap_or_else(|error| panic!("{name}: {error}"))
        .lines()
        .map(str::to_owned)
        .collect()
}

/// test::GetIccTestProfile().
fn get_icc_test_profile() -> Vec<u8> {
    std::fs::read(data("decode-test/scRGB-v2.icc")).unwrap()
}

/// test::GetCompressedIccTestProfile(). Upstream compresses the test profile
/// with WriteICC, which the port has not translated (enc_icc_codec.cc). The
/// bytes here are the pinned original's answer to that call, the second line
/// of the retained capture.
fn get_compressed_icc_test_profile() -> Vec<u8> {
    let request = &retained("gain-map.requests")[1];
    assert_eq!(
        request,
        &format!("gm-icc {}", gain_map_protocol::hex(&get_icc_test_profile())),
        "the retained capture compresses the pinned test profile"
    );
    let observation = &retained("gain-map.observations")[1];
    gain_map_protocol::unhex(
        observation
            .strip_prefix("ok=1 compressed=")
            .expect("the original compressed the test profile"),
    )
}

/// GoldenTestGainMap.
fn golden_test_gain_map(has_icc: bool, has_color_encoding: bool) -> Vec<u8> {
    // Define the parts of the gain map
    let jhgm_version: u8 = 0x00;
    let gain_map_metadata_size: [u8; 2] = [0x00, 0x58]; // 88 in decimal
    // TODO(firsching): Replace with more realistic data
    let first_placeholder = "placeholder gain map metadata, fill with actual example after (ISO \
                             21496-1) is finalized";

    let color_encoding_size: u8 = if has_color_encoding { 3 } else { 0 };
    let color_encoding: [u8; 3] = [0x50, 0xb4, 0x00];

    let mut icc_size: [u8; 4] = [0x00, 0x00, 0x00, 0x00];
    if has_icc {
        icc_size = [0x00, 0x00, 0x00, 0x88]; // 136 in decimal
    }
    let icc_data = get_compressed_icc_test_profile();
    let second_placeholder = "placeholder for an actual naked JPEG XL codestream";

    // Assemble the gain map
    let mut gain_map = Vec::new();
    gain_map.push(jhgm_version);
    gain_map.extend_from_slice(&gain_map_metadata_size);
    gain_map.extend_from_slice(first_placeholder.as_bytes());
    gain_map.push(color_encoding_size);
    if has_color_encoding {
        gain_map.extend_from_slice(&color_encoding);
    }
    gain_map.extend_from_slice(&icc_size);
    if has_icc {
        gain_map.extend_from_slice(&icc_data);
    }
    gain_map.extend_from_slice(second_placeholder.as_bytes());

    gain_map
}

/// TEST_P(GainMapTest, GainMapRoundtrip).
#[expect(
    clippy::field_reassign_with_default,
    reason = "Keep upstream's statement order; its bundles start uninitialized."
)]
fn gain_map_roundtrip(has_color_encoding: bool, icc_data: &[u8]) {
    let mut bundle_size = 0;
    let golden_gain_map = golden_test_gain_map(!icc_data.is_empty(), has_color_encoding);

    let mut orig_bundle = JxlGainMapBundle::default();
    // Initialize the bundle with some test data
    orig_bundle.jhgm_version = 0;
    let metadata_str = "placeholder gain map metadata, fill with actual example after (ISO \
                        21496-1) is finalized";
    let gain_map_metadata = metadata_str.as_bytes().to_vec();
    orig_bundle.gain_map_metadata_size = gain_map_metadata.len() as u16;
    orig_bundle.gain_map_metadata = gain_map_metadata.as_ptr();

    // Use the ICC profile from the parameter
    orig_bundle.has_color_encoding = i32::from(has_color_encoding);
    if orig_bundle.has_color_encoding != 0 {
        let mut color_encoding = JxlColorEncoding::default();
        jxl_color_encoding_set_to_linear_srgb(&mut color_encoding, /* is_gray= */ 0);
        orig_bundle.color_encoding = color_encoding;
    }

    let alt_icc = icc_data.to_vec();
    orig_bundle.alt_icc = alt_icc.as_ptr();
    orig_bundle.alt_icc_size = alt_icc.len() as u32;

    let gain_map_str = "placeholder for an actual naked JPEG XL codestream";
    let gain_map = gain_map_str.as_bytes().to_vec();
    orig_bundle.gain_map_size = gain_map.len() as u32;
    orig_bundle.gain_map = gain_map.as_ptr();

    assert_eq!(
        jxl_gain_map_get_bundle_size(Some(&orig_bundle), Some(&mut bundle_size)),
        1
    );
    assert_eq!(bundle_size, golden_gain_map.len());

    let mut buffer = vec![0u8; bundle_size];
    let mut bytes_written = 0;
    // SAFETY: The three parts are the live vectors above, with their sizes.
    let written = unsafe {
        jxl_gain_map_write_bundle(Some(&orig_bundle), &mut buffer, Some(&mut bytes_written))
    };
    assert_eq!(written, 1);
    assert_eq!(bytes_written, bundle_size);
    assert_eq!(buffer[0], orig_bundle.jhgm_version);
    assert_eq!(buffer.len(), golden_gain_map.len());
    assert_eq!(buffer, golden_gain_map);

    let mut output_bundle = JxlGainMapBundle::default();
    let mut bytes_read = 0;
    // SAFETY: The input is the whole live buffer.
    let read = unsafe {
        jxl_gain_map_read_bundle(
            Some(&mut output_bundle),
            buffer.as_ptr(),
            buffer.len(),
            Some(&mut bytes_read),
        )
    };
    assert_eq!(read, 1);

    assert_eq!(output_bundle.gain_map_size, orig_bundle.gain_map_size);
    assert_eq!(
        output_bundle.gain_map_metadata_size,
        orig_bundle.gain_map_metadata_size
    );
    assert_eq!(output_bundle.alt_icc_size, orig_bundle.alt_icc_size);
    assert_eq!(
        output_bundle.has_color_encoding,
        i32::from(has_color_encoding)
    );
    assert_eq!(output_bundle.jhgm_version, orig_bundle.jhgm_version);
    // SAFETY: A successful read leaves each pointer inside `buffer`, which is
    // live and unmodified, with its size.
    let (output_gain_map_metadata, output_alt_icc, output_gain_map) = unsafe {
        (
            std::slice::from_raw_parts(
                output_bundle.gain_map_metadata,
                usize::from(output_bundle.gain_map_metadata_size),
            ),
            std::slice::from_raw_parts(output_bundle.alt_icc, output_bundle.alt_icc_size as usize),
            std::slice::from_raw_parts(
                output_bundle.gain_map,
                output_bundle.gain_map_size as usize,
            ),
        )
    };
    assert_eq!(output_gain_map_metadata, gain_map_metadata);
    assert_eq!(output_alt_icc, alt_icc);
    assert_eq!(output_gain_map, gain_map);
}

// GainMapTestCases, named as upstream's instantiation names them.

#[test]
fn gain_map_roundtrip_has_color_encoding_1_icc_size_0() {
    gain_map_roundtrip(true, &[]);
}

#[test]
fn gain_map_roundtrip_has_color_encoding_1_icc_size_136() {
    let icc_data = get_compressed_icc_test_profile();
    assert_eq!(icc_data.len(), 136);
    gain_map_roundtrip(true, &icc_data);
}

#[test]
fn gain_map_roundtrip_has_color_encoding_0_icc_size_136() {
    let icc_data = get_compressed_icc_test_profile();
    assert_eq!(icc_data.len(), 136);
    gain_map_roundtrip(false, &icc_data);
}

#[test]
fn gain_map_roundtrip_has_color_encoding_0_icc_size_0() {
    gain_map_roundtrip(false, &[]);
}

/// The retained compressed profile is the pinned test profile: the port's
/// ICC decoder, which the gain map functions do not call, restores it.
#[test]
fn retained_compressed_test_profile_decodes_to_the_pinned_profile() {
    let compressed = get_compressed_icc_test_profile();
    let mut bits = BitReader::new(&compressed);
    let mut reader = ICCReader::new();
    let mut profile = PaddedBytes::default();
    reader.init(&mut bits).unwrap();
    reader.process(&mut bits, &mut profile).unwrap();
    bits.close().unwrap();
    assert_eq!(profile.as_slice(), get_icc_test_profile());
}

/// Every request of the retained capture that the port answers, against the
/// pinned original's answer: results, sizes, out-parameters, the bytes
/// written and the fields read, for well-formed and malformed bundles.
#[test]
fn port_matches_the_retained_capture_of_the_original() {
    let requests = retained("gain-map.requests");
    let observations = retained("gain-map.observations");
    assert_eq!(requests.len(), observations.len());
    let mut compared = 0;
    for (request, original) in requests.iter().zip(&observations) {
        let kind = request.split_whitespace().next().unwrap();
        // The layout and the 4 GiB buffers are those of the 64-bit targets.
        let applies =
            cfg!(target_pointer_width = "64") || !matches!(kind, "gm-layout" | "gm-read-huge");
        if gain_map_protocol::handles(kind) && applies {
            assert_eq!(
                &gain_map_protocol::observe_line(request),
                original,
                "request: {request}"
            );
            compared += 1;
        }
    }
    if cfg!(target_pointer_width = "64") {
        // Everything but the original-only gm-icc line.
        assert_eq!(compared, requests.len() - 1);
    }
}
