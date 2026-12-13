// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! C ABI export of libjxl's public headers over the `jxl` library
//! (`ferrisma-libjxl`), for the port's upstream test harnesses only.
//!
//! The C ABI oracle drivers (`jxl_abi_rust`, built by
//! `tools/oracle/CMakeLists.txt`) link this crate's static library in place of
//! `libjxl` and `libjxl_threads` (owner decision 2026-11-08, issue #496); Rust
//! programs and the Ferrisma engine depend on `ferrisma-libjxl` directly and
//! never link this crate.
//!
//! Exported headers:
//! - [`decode`]: 52 `JXL_EXPORT` functions of `lib/include/jxl/decode.h`
//! - [`encode`]: 49 `JXL_EXPORT` functions of `lib/include/jxl/encode.h` and
//!   4 `JXL_EXPORT` functions of `lib/include/jxl/stats.h`
//! - [`threads`]: 4 `JXL_THREADS_EXPORT` functions of
//!   `lib/include/jxl/thread_parallel_runner.h` and 5 of
//!   `lib/include/jxl/resizable_parallel_runner.h`

#![deny(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

pub mod decode;
pub mod encode;
pub mod threads;

#[cfg(test)]
mod tests {
    use super::{decode, encode, threads};
    use jxl::jxl::codestream_header::JxlBasicInfo;
    use jxl::jxl::color_encoding::JxlColorEncoding;
    use jxl::jxl::decode::{
        JPEGXL_MAJOR_VERSION, JPEGXL_MINOR_VERSION, JPEGXL_PATCH_VERSION, JxlDecoderStatus,
        JxlSignature,
    };
    use jxl::jxl::encode::{JxlEncoderStatsKey, JxlEncoderStatus};
    use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
    use std::ptr;

    #[test]
    fn exported_c_abi_symbol_counts_match_pinned_headers() {
        let sources = [
            ("decode.rs", include_str!("decode.rs"), 52usize),
            ("encode.rs", include_str!("encode.rs"), 53usize),
            ("threads.rs", include_str!("threads.rs"), 9usize),
        ];
        let mut total = 0usize;
        for (file, source, expected) in sources {
            let count = source.matches("#[unsafe(no_mangle)]").count();
            assert_eq!(count, expected, "{file}: unexpected no_mangle count");
            total += count;
        }
        assert_eq!(
            total, 114,
            "52 decode + 49 encode + 4 stats + 9 runner exports"
        );
    }

    #[test]
    fn decoder_encoder_stats_and_runner_c_abi_smoke_roundtrip() {
        let expected_version =
            JPEGXL_MAJOR_VERSION * 1_000_000 + JPEGXL_MINOR_VERSION * 1_000 + JPEGXL_PATCH_VERSION;
        assert_eq!(decode::JxlDecoderVersion(), expected_version);
        assert_eq!(encode::JxlEncoderVersion(), expected_version);

        // Signature check on minimal codestream header bytes.
        let codestream_sig = [0xffu8, 0x0a];
        // SAFETY: `codestream_sig` is readable for 2 bytes.
        let sig =
            unsafe { decode::JxlSignatureCheck(codestream_sig.as_ptr(), codestream_sig.len()) };
        assert_eq!(sig, JxlSignature::CODESTREAM);

        // Runner creation, thread-count helpers, and destruction.
        assert!(threads::JxlThreadParallelRunnerDefaultNumWorkerThreads() >= 1);
        assert!(threads::JxlResizableParallelRunnerSuggestThreads(1024, 1024) >= 1);
        // SAFETY: Null memory manager uses the default allocator; runner is destroyed once.
        unsafe {
            let runner = threads::JxlThreadParallelRunnerCreate(ptr::null(), 2);
            assert!(!runner.is_null());
            threads::JxlThreadParallelRunnerDestroy(runner);

            let resizable = threads::JxlResizableParallelRunnerCreate(ptr::null());
            assert!(!resizable.is_null());
            threads::JxlResizableParallelRunnerSetThreads(resizable, 2);
            threads::JxlResizableParallelRunnerDestroy(resizable);
        }

        // Lossless 2x2 RGB encode -> decode roundtrip through the exported C ABI symbols.
        let src_pixels: [u8; 12] = [255, 0, 0, 0, 255, 0, 0, 0, 255, 128, 64, 32];
        let format = JxlPixelFormat {
            num_channels: 3,
            data_type: JxlDataType::UINT8,
            endianness: JxlEndianness::NATIVE,
            align: 0,
        };
        let mut encoded = Vec::new();
        // SAFETY: Every pointer passed to the C ABI is valid and exclusively owned here.
        unsafe {
            let enc = encode::JxlEncoderCreate(ptr::null());
            assert!(!enc.is_null());
            let stats = encode::JxlEncoderStatsCreate();
            assert!(!stats.is_null());

            let mut basic_info = JxlBasicInfo::default();
            encode::JxlEncoderInitBasicInfo(&raw mut basic_info);
            basic_info.xsize = 2;
            basic_info.ysize = 2;
            basic_info.bits_per_sample = 8;
            basic_info.uses_original_profile = 1;
            assert_eq!(
                encode::JxlEncoderSetBasicInfo(enc, &raw const basic_info),
                JxlEncoderStatus::SUCCESS
            );

            let mut color = JxlColorEncoding::default();
            encode::JxlColorEncodingSetToSRGB(&raw mut color, 0);
            assert_eq!(
                encode::JxlEncoderSetColorEncoding(enc, &raw const color),
                JxlEncoderStatus::SUCCESS
            );

            let settings = encode::JxlEncoderFrameSettingsCreate(enc, ptr::null());
            assert!(!settings.is_null());
            assert_eq!(
                encode::JxlEncoderSetFrameLossless(settings, 1),
                JxlEncoderStatus::SUCCESS
            );
            encode::JxlEncoderCollectStats(settings, stats);
            assert_eq!(
                encode::JxlEncoderAddImageFrame(
                    settings,
                    &raw const format,
                    src_pixels.as_ptr().cast(),
                    src_pixels.len(),
                ),
                JxlEncoderStatus::SUCCESS
            );
            encode::JxlEncoderCloseInput(enc);

            let mut chunk = [0u8; 256];
            loop {
                let mut next_out = chunk.as_mut_ptr();
                let mut avail_out = chunk.len();
                let status =
                    encode::JxlEncoderProcessOutput(enc, &raw mut next_out, &raw mut avail_out);
                let written = chunk.len() - avail_out;
                encoded.extend_from_slice(&chunk[..written]);
                match status {
                    JxlEncoderStatus::SUCCESS => break,
                    JxlEncoderStatus::NEED_MORE_OUTPUT => continue,
                    other => panic!("unexpected encoder status: {other:?}"),
                }
            }
            assert!(encode::JxlEncoderStatsGet(stats, JxlEncoderStatsKey::HEADER_BITS) > 0);
            encode::JxlEncoderStatsDestroy(stats);
            encode::JxlEncoderDestroy(enc);
        }

        // Decode the encoded codestream back through the decoder C ABI.
        let mut dst_pixels = [0u8; 12];
        // SAFETY: Every pointer passed to the C ABI is valid and exclusively owned here.
        unsafe {
            let dec = decode::JxlDecoderCreate(ptr::null());
            assert!(!dec.is_null());
            let events =
                JxlDecoderStatus::BASIC_INFO.0 as i32 | JxlDecoderStatus::FULL_IMAGE.0 as i32;
            assert_eq!(
                decode::JxlDecoderSubscribeEvents(dec, events),
                JxlDecoderStatus::SUCCESS
            );
            assert_eq!(
                decode::JxlDecoderSetInput(dec, encoded.as_ptr(), encoded.len()),
                JxlDecoderStatus::SUCCESS
            );
            decode::JxlDecoderCloseInput(dec);

            let mut saw_basic_info = false;
            let mut saw_full_image = false;
            loop {
                match decode::JxlDecoderProcessInput(dec) {
                    JxlDecoderStatus::BASIC_INFO => {
                        let mut info = JxlBasicInfo::default();
                        assert_eq!(
                            decode::JxlDecoderGetBasicInfo(dec, &raw mut info),
                            JxlDecoderStatus::SUCCESS
                        );
                        assert_eq!((info.xsize, info.ysize), (2, 2));
                        saw_basic_info = true;
                    }
                    JxlDecoderStatus::NEED_IMAGE_OUT_BUFFER => {
                        let mut size = 0usize;
                        assert_eq!(
                            decode::JxlDecoderImageOutBufferSize(
                                dec,
                                &raw const format,
                                &raw mut size
                            ),
                            JxlDecoderStatus::SUCCESS
                        );
                        assert_eq!(size, dst_pixels.len());
                        assert_eq!(
                            decode::JxlDecoderSetImageOutBuffer(
                                dec,
                                &raw const format,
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
            decode::JxlDecoderDestroy(dec);
        }
        assert_eq!(dst_pixels, src_pixels);
    }
}
