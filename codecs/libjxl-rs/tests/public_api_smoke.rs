// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Pure-Rust smoke roundtrip tests for the public decoder, encoder, stats,
//! and parallel runner APIs of `ferrisma-libjxl`.
//!
//! Replaces the smoke roundtrip previously in the retired `ferrisma-libjxl-abi`
//! crate (`codecs/libjxl-rs/abi/src/lib.rs`, issue #743).

use jxl::jxl::codestream_header::JxlBasicInfo;
use jxl::jxl::color_encoding::JxlColorEncoding;
use jxl::jxl::decode::{
    self, JPEGXL_MAJOR_VERSION, JPEGXL_MINOR_VERSION, JPEGXL_PATCH_VERSION, JxlDecoderStatus,
    JxlSignature,
};
use jxl::jxl::encode::{self, JxlEncoderStatsKey, JxlEncoderStatus};
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
use jxl::threads::resizable_parallel_runner::{
    jxl_resizable_parallel_runner, jxl_resizable_parallel_runner_create,
    jxl_resizable_parallel_runner_destroy, jxl_resizable_parallel_runner_set_threads,
    jxl_resizable_parallel_runner_suggest_threads,
};
use jxl::threads::thread_parallel_runner::{
    jxl_thread_parallel_runner, jxl_thread_parallel_runner_create,
    jxl_thread_parallel_runner_default_num_worker_threads, jxl_thread_parallel_runner_destroy,
};
use std::ffi::c_void;
use std::ptr;

#[derive(Clone, Copy)]
enum SmokeRunner {
    None,
    Thread(usize),
    Resizable(usize),
}

fn roundtrip_2x2_lossless(runner: SmokeRunner) {
    let src_pixels: [u8; 12] = [255, 0, 0, 0, 255, 0, 0, 0, 255, 128, 64, 32];
    let format = JxlPixelFormat {
        num_channels: 3,
        data_type: JxlDataType::UINT8,
        endianness: JxlEndianness::NATIVE,
        align: 0,
    };

    let mut encoded = Vec::new();
    // SAFETY: Every pointer passed to the Rust encoder API is valid, live, and
    // exclusively owned within this function; runners outlive their encoder.
    unsafe {
        let enc = encode::jxl_encoder_create(ptr::null());
        assert!(!enc.is_null());
        let enc_runner: *mut c_void = match runner {
            SmokeRunner::None => ptr::null_mut(),
            SmokeRunner::Thread(n) => {
                let r = jxl_thread_parallel_runner_create(ptr::null(), n);
                assert!(!r.is_null());
                assert_eq!(
                    encode::jxl_encoder_set_parallel_runner(
                        &mut *enc,
                        Some(jxl_thread_parallel_runner),
                        r,
                    ),
                    JxlEncoderStatus::SUCCESS
                );
                r
            }
            SmokeRunner::Resizable(n) => {
                let r = jxl_resizable_parallel_runner_create(ptr::null());
                assert!(!r.is_null());
                jxl_resizable_parallel_runner_set_threads(r, n);
                assert_eq!(
                    encode::jxl_encoder_set_parallel_runner(
                        &mut *enc,
                        Some(jxl_resizable_parallel_runner),
                        r,
                    ),
                    JxlEncoderStatus::SUCCESS
                );
                r
            }
        };

        let stats = encode::jxl_encoder_stats_create();
        assert!(!stats.is_null());

        let mut basic_info = JxlBasicInfo::default();
        encode::jxl_encoder_init_basic_info(&mut basic_info);
        basic_info.xsize = 2;
        basic_info.ysize = 2;
        basic_info.bits_per_sample = 8;
        basic_info.uses_original_profile = 1;
        assert_eq!(
            encode::jxl_encoder_set_basic_info(&mut *enc, &basic_info),
            JxlEncoderStatus::SUCCESS
        );

        let mut color = JxlColorEncoding::default();
        encode::jxl_color_encoding_set_to_srgb(&mut color, 0);
        assert_eq!(
            encode::jxl_encoder_set_color_encoding(&mut *enc, &color),
            JxlEncoderStatus::SUCCESS
        );

        let settings = encode::jxl_encoder_frame_settings_create(enc, ptr::null());
        assert!(!settings.is_null());
        assert_eq!(
            encode::jxl_encoder_set_frame_lossless(settings, 1),
            JxlEncoderStatus::SUCCESS
        );
        encode::jxl_encoder_collect_stats(settings, stats);
        assert_eq!(
            encode::jxl_encoder_add_image_frame(settings, &format, Some(&src_pixels)),
            JxlEncoderStatus::SUCCESS
        );
        encode::jxl_encoder_close_input(&mut *enc);

        let mut chunk = [0u8; 256];
        loop {
            let mut next_out = chunk.as_mut_ptr();
            let mut avail_out = chunk.len();
            let status = encode::jxl_encoder_process_output(
                &mut *enc,
                &raw mut next_out,
                &raw mut avail_out,
            );
            let written = chunk.len() - avail_out;
            encoded.extend_from_slice(&chunk[..written]);
            match status {
                JxlEncoderStatus::SUCCESS => break,
                JxlEncoderStatus::NEED_MORE_OUTPUT => continue,
                other => panic!("unexpected encoder status: {other:?}"),
            }
        }
        assert!(encode::jxl_encoder_stats_get(stats, JxlEncoderStatsKey::HEADER_BITS) > 0);
        encode::jxl_encoder_stats_destroy(stats);
        encode::jxl_encoder_destroy(enc);
        match runner {
            SmokeRunner::None => {}
            SmokeRunner::Thread(_) => jxl_thread_parallel_runner_destroy(enc_runner),
            SmokeRunner::Resizable(_) => jxl_resizable_parallel_runner_destroy(enc_runner),
        }
    }

    let mut dst_pixels = [0u8; 12];
    // SAFETY: Every pointer passed to the Rust decoder API is valid, live, and
    // exclusively owned within this function; runners outlive their decoder.
    unsafe {
        let dec = decode::jxl_decoder_create(ptr::null());
        assert!(!dec.is_null());
        let dec_runner: *mut c_void = match runner {
            SmokeRunner::None => ptr::null_mut(),
            SmokeRunner::Thread(n) => {
                let r = jxl_thread_parallel_runner_create(ptr::null(), n);
                assert!(!r.is_null());
                assert_eq!(
                    decode::jxl_decoder_set_parallel_runner(
                        &mut *dec,
                        Some(jxl_thread_parallel_runner),
                        r,
                    ),
                    JxlDecoderStatus::SUCCESS
                );
                r
            }
            SmokeRunner::Resizable(n) => {
                let r = jxl_resizable_parallel_runner_create(ptr::null());
                assert!(!r.is_null());
                jxl_resizable_parallel_runner_set_threads(r, n);
                assert_eq!(
                    decode::jxl_decoder_set_parallel_runner(
                        &mut *dec,
                        Some(jxl_resizable_parallel_runner),
                        r,
                    ),
                    JxlDecoderStatus::SUCCESS
                );
                r
            }
        };

        let events = JxlDecoderStatus::BASIC_INFO.0 as i32 | JxlDecoderStatus::FULL_IMAGE.0 as i32;
        assert_eq!(
            decode::jxl_decoder_subscribe_events(&mut *dec, events),
            JxlDecoderStatus::SUCCESS
        );
        assert_eq!(
            decode::jxl_decoder_set_input(&mut *dec, encoded.as_ptr(), encoded.len()),
            JxlDecoderStatus::SUCCESS
        );
        decode::jxl_decoder_close_input(&mut *dec);

        let mut saw_basic_info = false;
        let mut saw_full_image = false;
        loop {
            match decode::jxl_decoder_process_input(&mut *dec) {
                JxlDecoderStatus::BASIC_INFO => {
                    let mut info = JxlBasicInfo::default();
                    assert_eq!(
                        decode::jxl_decoder_get_basic_info(&*dec, Some(&mut info)),
                        JxlDecoderStatus::SUCCESS
                    );
                    assert_eq!((info.xsize, info.ysize), (2, 2));
                    saw_basic_info = true;
                }
                JxlDecoderStatus::NEED_IMAGE_OUT_BUFFER => {
                    let mut size = 0usize;
                    assert_eq!(
                        decode::jxl_decoder_image_out_buffer_size(
                            &*dec,
                            Some(&format),
                            Some(&mut size),
                        ),
                        JxlDecoderStatus::SUCCESS
                    );
                    assert_eq!(size, dst_pixels.len());
                    assert_eq!(
                        decode::jxl_decoder_set_image_out_buffer(
                            &mut *dec,
                            Some(&format),
                            dst_pixels.as_mut_ptr().cast(),
                            dst_pixels.len(),
                        ),
                        JxlDecoderStatus::SUCCESS
                    );
                }
                JxlDecoderStatus::FULL_IMAGE => {
                    saw_full_image = true;
                }
                JxlDecoderStatus::SUCCESS => break,
                other => panic!("unexpected decoder status: {other:?}"),
            }
        }
        assert!(saw_basic_info && saw_full_image);
        decode::jxl_decoder_destroy(dec);
        match runner {
            SmokeRunner::None => {}
            SmokeRunner::Thread(_) => jxl_thread_parallel_runner_destroy(dec_runner),
            SmokeRunner::Resizable(_) => jxl_resizable_parallel_runner_destroy(dec_runner),
        }
    }
    assert_eq!(dst_pixels, src_pixels);
}

#[test]
fn decoder_encoder_stats_and_runner_smoke_roundtrip() {
    // Keep default SIMD dispatch on native builds (matching the retired
    // `abi/src/lib.rs` smoke test); force scalar only under Miri so it checks
    // pure-Rust pointer provenance and concurrency without platform intrinsics.
    #[cfg(miri)]
    {
        jxl::jxl::hwy::select_scalar_decoder_for_test();
        jxl::jxl::hwy::select_scalar_encoder_for_test();
    }

    let expected_version =
        JPEGXL_MAJOR_VERSION * 1_000_000 + JPEGXL_MINOR_VERSION * 1_000 + JPEGXL_PATCH_VERSION;
    assert_eq!(decode::jxl_decoder_version(), expected_version);
    assert_eq!(encode::jxl_encoder_version(), expected_version);

    assert_eq!(
        decode::jxl_signature_check(&[0xffu8, 0x0a]),
        JxlSignature::CODESTREAM
    );

    assert!(jxl_thread_parallel_runner_default_num_worker_threads() >= 1);
    assert!(jxl_resizable_parallel_runner_suggest_threads(1024, 1024) >= 1);
    // SAFETY: Null memory manager selects the default allocator; each runner is
    // destroyed once.
    unsafe {
        let runner = jxl_thread_parallel_runner_create(ptr::null(), 2);
        assert!(!runner.is_null());
        jxl_thread_parallel_runner_destroy(runner);

        let resizable = jxl_resizable_parallel_runner_create(ptr::null());
        assert!(!resizable.is_null());
        jxl_resizable_parallel_runner_set_threads(resizable, 2);
        jxl_resizable_parallel_runner_destroy(resizable);
    }

    roundtrip_2x2_lossless(SmokeRunner::None);
    roundtrip_2x2_lossless(SmokeRunner::Thread(2));
    roundtrip_2x2_lossless(SmokeRunner::Resizable(2));
}
