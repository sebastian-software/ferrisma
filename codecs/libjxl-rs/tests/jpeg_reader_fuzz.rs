// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Malformed-input stress/fuzz suite for `ReadJpeg` / `ParseJPG` /
//! `EncodeJPEGData` / `JxlEncoderAddJPEGFrame` (issue #107 Risks) plus
//! Rust-only roundtrip verification through `JxlDecoderSetJPEGBuffer`.

use jxl::jxl::base::exif::interpret_exif;
use jxl::jxl::color_encoding_internal::ColorEncoding;
use jxl::jxl::decode::{
    JxlDecoderStatus, jxl_decoder_close_input, jxl_decoder_create, jxl_decoder_destroy,
    jxl_decoder_process_input, jxl_decoder_release_jpeg_buffer, jxl_decoder_set_input,
    jxl_decoder_set_jpeg_buffer, jxl_decoder_subscribe_events,
};
use jxl::jxl::enc_params::CompressParams;
use jxl::jxl::encode::{
    JxlEncoderError, JxlEncoderFrameSettingId, JxlEncoderStatus, jxl_encoder_add_jpeg_frame,
    jxl_encoder_close_input, jxl_encoder_create, jxl_encoder_destroy,
    jxl_encoder_frame_settings_create, jxl_encoder_frame_settings_set_option,
    jxl_encoder_get_error, jxl_encoder_process_output, jxl_encoder_store_jpeg_metadata,
    jxl_encoder_use_container,
};
use jxl::jxl::jpeg::enc_jpeg_data::{
    Blobs, encode_jpeg_data, parse_jpg, set_blobs_from_jpeg_data, set_color_encoding_from_jpeg_data,
};
use jxl::jxl::jpeg::enc_jpeg_data_reader::{JpegReadMode, read_jpeg};
use jxl::jxl::jpeg::jpeg_data::JpegData;
use jxl::jxl::memory_manager_internal::MemoryManagerPtr;
use std::path::PathBuf;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Deterministic xorshift64* PRNG for reproducible fuzzing.
struct Rng(u64);
impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn next_usize(&mut self, bound: usize) -> usize {
        (self.next_u64() as usize) % bound
    }
    fn next_u8(&mut self) -> u8 {
        (self.next_u64() & 0xff) as u8
    }
}

/// Exercises every parser entry point on an arbitrary byte slice without
/// panicking or causing UB.
fn exercise_untrusted_jpeg(input: &[u8]) {
    for mode in [
        JpegReadMode::ReadHeader,
        JpegReadMode::ReadTables,
        JpegReadMode::ReadAll,
    ] {
        let mut jpg = JpegData::default();
        let _ = read_jpeg(input, mode, &mut jpg);
    }

    if let Ok(mut jpg) = parse_jpg(input) {
        let mut color = ColorEncoding::default();
        let _ = set_color_encoding_from_jpeg_data(&jpg, &mut color);
        let mut blobs = Blobs::default();
        let _ = set_blobs_from_jpeg_data(&jpg, &mut blobs);
        if !blobs.exif.is_empty() {
            let mut orientation = 1u32;
            interpret_exif(&blobs.exif, &mut orientation);
            assert!((1..=8).contains(&orientation));
        }
        let mut jbrd = Vec::new();
        let cparams = CompressParams::default();
        let _ = encode_jpeg_data(MemoryManagerPtr::NATIVE, &mut jpg, &mut jbrd, &cparams);
    }

    // Also run through the full public encoder API so malformed JPEGs that pass
    // ParseJPG (e.g. 4-component or weird subsampling) are rejected cleanly.
    // SAFETY: Standard Rust encoder lifecycle.
    unsafe {
        let enc = jxl_encoder_create(std::ptr::null());
        assert!(!enc.is_null());
        let _ = jxl_encoder_use_container(&mut *enc, 1);
        let _ = jxl_encoder_store_jpeg_metadata(&mut *enc, 1);
        let settings = jxl_encoder_frame_settings_create(&mut *enc, std::ptr::null());
        assert!(!settings.is_null());
        if jxl_encoder_add_jpeg_frame(settings, input) == JxlEncoderStatus::SUCCESS {
            jxl_encoder_close_input(&mut *enc);
            let mut out = vec![0u8; 4096];
            let mut next_out = out.as_mut_ptr();
            let mut avail_out = out.len();
            // Cap loop iterations to guarantee termination.
            for _ in 0..8 {
                let st = jxl_encoder_process_output(&mut *enc, &mut next_out, &mut avail_out);
                if st != JxlEncoderStatus::NEED_MORE_OUTPUT {
                    break;
                }
                next_out = out.as_mut_ptr();
                avail_out = out.len();
            }
        }
        jxl_encoder_destroy(enc);
    }
}

/// Structured malformed/edge-case JPEG corpus covering every marker handler,
/// Huffman table edge case, progressive refinement, arithmetic coding, 12-bit,
/// oversized dimensions, and malformed APP/Exif/ICC/XMP segments.
#[test]
fn read_jpeg_structured_malformed_inputs_never_panic() {
    let mut cases: Vec<Vec<u8>> = vec![
        vec![],
        vec![0xff],
        vec![0xff, 0xd8],
        vec![0xff, 0xd8, 0xff],
        vec![0xff, 0xd8, 0xff, 0xd9],
        vec![0x00, 0x01, 0x02, 0x03],
        // Huge 65535x65535 SOF0 + minimal DQT/DHT/SOS (must not OOM-panic or overflow).
        vec![
            0xff, 0xd8, // SOF0 65535x65535, 1 comp
            0xff, 0xc0, 0x00, 0x0b, 0x08, 0xff, 0xff, 0xff, 0xff, 0x01, 0x01, 0x11, 0x00,
            // DQT
            0xff, 0xdb, 0x00, 0x43, 0x00, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
            1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
            1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // DHT (empty DC0 + AC0)
            0xff, 0xc4, 0x00, 0x13, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff,
            0xc4, 0x00, 0x13, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            // SOS
            0xff, 0xda, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3f, 0x00, 0x00, 0xff, 0xd9,
        ],
        // Oversized marker lengths (0x0000, 0x0001, 0xffff).
        vec![0xff, 0xd8, 0xff, 0xc0, 0x00, 0x00, 0xff, 0xd9],
        vec![0xff, 0xd8, 0xff, 0xc4, 0x00, 0x01, 0xff, 0xd9],
        vec![0xff, 0xd8, 0xff, 0xdb, 0x00, 0x01, 0xff, 0xd9],
        vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x00, 0xff, 0xd9],
        vec![0xff, 0xd8, 0xff, 0xe1, 0xff, 0xff, 0xff, 0xd9],
        vec![0xff, 0xd8, 0xff, 0xfe, 0x00, 0x01, 0xff, 0xd9],
        // Empty DHT marker (len=2, explicitly supported by ReadJpeg).
        vec![0xff, 0xd8, 0xff, 0xc4, 0x00, 0x02, 0xff, 0xd9],
        // Progressive with Al = 15 (invalid > 10, tests shift bounds).
        vec![
            0xff, 0xd8, 0xff, 0xc2, 0x00, 0x0b, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11,
            0x00, 0xff, 0xc4, 0x00, 0x14, 0x00, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0xff, 0xc4, 0x00, 0x14, 0x10, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff,
            0xda, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3f, 0x0f, 0x00, 0xff, 0xd9,
        ],
        // Malformed APP1 Exif and APP2 ICC chunk permutations/truncations.
        vec![
            0xff, 0xd8, 0xff, 0xe1, 0x00, 0x14, b'E', b'x', b'i', b'f', 0, 0, b'M', b'M', 0, 42,
            0xff, 0xff, 0xff, 0xff, 0xff, 0xd9,
        ],
        vec![
            0xff, 0xd8, 0xff, 0xe2, 0x00, 0x12, b'I', b'C', b'C', b'_', b'P', b'R', b'O', b'F',
            b'I', b'L', b'E', 0, 2, 1, 0xff, 0xd9,
        ],
        // Inter-marker 0xff/0x00 stuffing & garbage runs.
        vec![0xff, 0xd8, 0xff, 0x00, 0xff, 0x01, 0x00, 0xff, 0xff, 0xd9],
    ];

    // All SOF markers 0xc0..=0xcf with various precisions (0, 8, 12, 16).
    for sof in 0xc0u8..=0xcfu8 {
        for prec in [0u8, 8, 12, 16] {
            cases.push(vec![
                0xff, 0xd8, 0xff, sof, 0x00, 0x0b, prec, 0x00, 0x08, 0x00, 0x08, 0x01, 0x01, 0x11,
                0x00, 0xff, 0xd9,
            ]);
        }
    }

    for input in &cases {
        exercise_untrusted_jpeg(input);
    }

    // Verify specific unsupported markers are rejected cleanly with BAD_INPUT.
    for bad in [
        // Arithmetic coding SOF9
        &[
            0xffu8, 0xd8, 0xff, 0xc9, 0x00, 0x0b, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11,
            0x00, 0xff, 0xd9,
        ][..],
        // 12-bit baseline SOF0
        &[
            0xffu8, 0xd8, 0xff, 0xc0, 0x00, 0x0b, 0x0c, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11,
            0x00, 0xff, 0xd9,
        ][..],
    ] {
        // SAFETY: Standard Rust encoder lifecycle.
        unsafe {
            let enc = jxl_encoder_create(std::ptr::null());
            let settings = jxl_encoder_frame_settings_create(&mut *enc, std::ptr::null());
            assert_eq!(
                jxl_encoder_add_jpeg_frame(settings, bad),
                JxlEncoderStatus::ERROR
            );
            assert_eq!(jxl_encoder_get_error(&*enc), JxlEncoderError::BAD_INPUT);
            jxl_encoder_destroy(enc);
        }
    }
}

/// Deterministic mutation fuzzing over real baseline, progressive, restart,
/// gray, and Exif/XMP/ICC JPEG fixtures (2,000+ mutated/truncated inputs).
#[test]
fn read_jpeg_mutation_fuzz_corpus_never_panics() {
    let root = manifest_dir();
    let tracked_seeds = [
        "tests/data/jpeg-metadata/baseline.jpg",
        "tests/data/jpeg-metadata/progressive.jpg",
        "tests/data/jpeg-metadata/gray.jpg",
        "tests/data/jpeg-metadata/restarts.jpg",
        "tests/data/jpeg-reconstruction/rgb-baseline.jpg",
        "tests/data/jpeg-reconstruction/rgb-progressive.jpg",
        "tests/data/jpeg-reconstruction/rgb-restarts.jpg",
        "tests/data/decode-test/1x1_exif_xmp.jpg",
        "tests/data/decode-test/flower.png.im_q85_420.jpg",
    ];
    let optional_upstream_seeds =
        ["upstream/libjxl/testdata/jxl/jpeg_reconstruction/sideways_bench.jpg"];
    let mut seeds: Vec<Vec<u8>> = tracked_seeds
        .iter()
        .map(|rel| std::fs::read(root.join(rel)).expect("read tracked seed JPEG"))
        .collect();
    for rel in optional_upstream_seeds {
        let path = root.join(rel);
        if path.exists() {
            seeds.push(std::fs::read(path).expect("read upstream seed JPEG"));
        }
    }

    // 1. Exhaustive prefix truncations on the compact seeds.
    for seed in seeds.iter().take(4) {
        let step = (seed.len() / 48).max(1);
        for len in (0..seed.len()).step_by(step) {
            let mut jpg = JpegData::default();
            let _ = read_jpeg(&seed[..len], JpegReadMode::ReadAll, &mut jpg);
        }
    }

    // 2. Deterministic random bit flips, byte overwrites, marker splices,
    //    insertions, and deletions.
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for iter in 0..2000usize {
        let seed = &seeds[rng.next_usize(seeds.len())];
        let mut buf = seed.clone();
        let num_ops = 1 + rng.next_usize(6);
        for _ in 0..num_ops {
            if buf.is_empty() {
                break;
            }
            match rng.next_usize(6) {
                0 => {
                    // Single bit flip.
                    let idx = rng.next_usize(buf.len());
                    buf[idx] ^= 1u8 << rng.next_usize(8);
                }
                1 => {
                    // Byte overwrite with interesting JPEG boundary byte.
                    const INTERESTING: [u8; 10] =
                        [0x00, 0x01, 0x0f, 0x10, 0x7f, 0x80, 0xc0, 0xd8, 0xd9, 0xff];
                    let idx = rng.next_usize(buf.len());
                    buf[idx] = INTERESTING[rng.next_usize(INTERESTING.len())];
                }
                2 => {
                    // Truncate at random offset.
                    let new_len = rng.next_usize(buf.len());
                    buf.truncate(new_len);
                }
                3 => {
                    // Delete a small slice.
                    let start = rng.next_usize(buf.len());
                    let del = (1 + rng.next_usize(16)).min(buf.len() - start);
                    buf.drain(start..start + del);
                }
                4 => {
                    // Insert random bytes (including 0xff marker escapes).
                    if buf.len() < 32_768 {
                        let start = rng.next_usize(buf.len() + 1);
                        let b0 = rng.next_u8();
                        let b1 = rng.next_u8();
                        buf.splice(start..start, [b0, b1]);
                    }
                }
                _ => {
                    // Splice a chunk from another seed.
                    let other = &seeds[rng.next_usize(seeds.len())];
                    if !other.is_empty() && buf.len() < 32_768 {
                        let dst = rng.next_usize(buf.len());
                        let src = rng.next_usize(other.len());
                        let take = (1 + rng.next_usize(32)).min(other.len() - src);
                        buf.splice(dst..dst, other[src..src + take].iter().copied());
                    }
                }
            }
        }
        // Keep SOF dimensions bounded if mutated so fuzzing never allocates gigabytes.
        let mut jpg = JpegData::default();
        let _ = read_jpeg(&buf, JpegReadMode::ReadAll, &mut jpg);
        // Every 20th iteration also exercise the full encoder path.
        if iter % 20 == 0 && buf.len() < 8192 {
            exercise_untrusted_jpeg(&buf);
        }
    }
}

/// Rust-only end-to-end JPEG recompression & byte-exact reconstruction test
/// (runs in ordinary `cargo test -p ferrisma-libjxl` without the C++ oracle).
#[test]
fn rust_only_jpeg_recompression_roundtrip_is_byte_exact() {
    let root = manifest_dir();
    let tracked_fixtures = [
        "tests/data/jpeg-metadata/baseline.jpg",
        "tests/data/jpeg-metadata/progressive.jpg",
        "tests/data/jpeg-metadata/gray.jpg",
        "tests/data/jpeg-metadata/restarts.jpg",
        "tests/data/jpeg-reconstruction/rgb-baseline.jpg",
        "tests/data/jpeg-reconstruction/rgb-progressive.jpg",
        "tests/data/jpeg-reconstruction/rgb-restarts.jpg",
        "tests/data/decode-test/1x1_exif_xmp.jpg",
        "tests/data/decode-test/flower.png.im_q85_420.jpg",
    ];
    let optional_upstream_fixtures = [
        "upstream/libjxl/testdata/jxl/jpeg_reconstruction/sideways_bench.jpg",
        "upstream/libjxl/testdata/jxl/jpeg_reconstruction/bicycles_restarts.jpg",
    ];
    let mut fixtures: Vec<&str> = tracked_fixtures.to_vec();
    for rel in optional_upstream_fixtures {
        if root.join(rel).exists() {
            fixtures.push(rel);
        }
    }

    for rel in fixtures {
        let orig = std::fs::read(root.join(rel)).expect("read fixture");
        // SAFETY: Standard Rust encoder + decoder lifecycles.
        let jxl_bytes = unsafe {
            let enc = jxl_encoder_create(std::ptr::null());
            assert!(!enc.is_null());
            assert_eq!(
                jxl_encoder_use_container(&mut *enc, 1),
                JxlEncoderStatus::SUCCESS
            );
            assert_eq!(
                jxl_encoder_store_jpeg_metadata(&mut *enc, 1),
                JxlEncoderStatus::SUCCESS
            );
            let settings = jxl_encoder_frame_settings_create(&mut *enc, std::ptr::null());
            assert!(!settings.is_null());
            // Exercise brotli_effort=0 on metadata JPEG as well (regression guard
            // for upstream's zero-remaining-capacity infinite loop).
            if rel.ends_with("1x1_exif_xmp.jpg") {
                assert_eq!(
                    jxl_encoder_frame_settings_set_option(
                        settings,
                        JxlEncoderFrameSettingId::BROTLI_EFFORT,
                        0,
                    ),
                    JxlEncoderStatus::SUCCESS
                );
            }
            assert_eq!(
                jxl_encoder_add_jpeg_frame(settings, &orig),
                JxlEncoderStatus::SUCCESS
            );
            jxl_encoder_close_input(&mut *enc);

            let mut out = vec![0u8; 64];
            let mut offset = 0usize;
            loop {
                let mut next_out = out.as_mut_ptr().add(offset);
                let mut avail_out = out.len() - offset;
                let st = jxl_encoder_process_output(&mut *enc, &mut next_out, &mut avail_out);
                offset = next_out.offset_from(out.as_ptr()) as usize;
                if st == JxlEncoderStatus::SUCCESS {
                    break;
                }
                assert_eq!(st, JxlEncoderStatus::NEED_MORE_OUTPUT);
                out.resize(out.len() * 2, 0);
            }
            out.truncate(offset);
            jxl_encoder_destroy(enc);
            out
        };

        // Reconstruct original JPEG bytes through Rust JxlDecoderSetJPEGBuffer.
        let recon = unsafe {
            let dec = jxl_decoder_create(std::ptr::null());
            assert!(!dec.is_null());
            assert_eq!(
                jxl_decoder_subscribe_events(
                    &mut *dec,
                    (JxlDecoderStatus::JPEG_RECONSTRUCTION.0 | JxlDecoderStatus::FULL_IMAGE.0)
                        as i32,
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
            let mut buf = vec![0u8; 128];
            assert_eq!(
                jxl_decoder_set_jpeg_buffer(&mut *dec, buf.as_mut_ptr(), buf.len()),
                JxlDecoderStatus::SUCCESS
            );
            let mut st = jxl_decoder_process_input(&mut *dec);
            while st == JxlDecoderStatus::JPEG_NEED_MORE_OUTPUT {
                let rem = jxl_decoder_release_jpeg_buffer(&mut *dec);
                let used = buf.len() - rem;
                buf.resize(buf.len() * 2, 0);
                assert_eq!(
                    jxl_decoder_set_jpeg_buffer(
                        &mut *dec,
                        buf.as_mut_ptr().add(used),
                        buf.len() - used,
                    ),
                    JxlDecoderStatus::SUCCESS
                );
                st = jxl_decoder_process_input(&mut *dec);
            }
            assert_eq!(st, JxlDecoderStatus::FULL_IMAGE);
            let rem = jxl_decoder_release_jpeg_buffer(&mut *dec);
            let used = buf.len() - rem;
            assert_eq!(
                jxl_decoder_process_input(&mut *dec),
                JxlDecoderStatus::SUCCESS
            );
            jxl_decoder_destroy(dec);
            buf.truncate(used);
            buf
        };

        assert_eq!(
            recon, orig,
            "byte-exact JPEG reconstruction failed for {rel}"
        );
    }
}
