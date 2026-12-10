// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! Standalone Step 13 integration tests (issue #106): custom `JxlMemoryManager`,
//! `JxlEncoderSetParallelRunner` (thread, resizable, default, out-of-order),
//! `JxlEncoderStats*` / `JxlEncoderCollectStats`, `JxlEncoderSetDebugImageCallback`,
//! and `enc_debug_tree`. Uses only generated buffers and tracked `tests/data/`
//! fixtures (never `upstream/libjxl/testdata/`).

use jxl::jxl::base::data_parallel::{
    JXL_PARALLEL_RET_RUNNER_ERROR, JXL_PARALLEL_RET_SUCCESS, JxlParallelRetCode,
    JxlParallelRunFunction, JxlParallelRunInit,
};
use jxl::jxl::codestream_header::JxlBasicInfo;
use jxl::jxl::color_encoding::JxlColorEncoding;
use jxl::jxl::decode::{
    JxlDecoderStatus, jxl_decoder_close_input, jxl_decoder_create, jxl_decoder_destroy,
    jxl_decoder_get_basic_info, jxl_decoder_image_out_buffer_size, jxl_decoder_process_input,
    jxl_decoder_set_image_out_buffer, jxl_decoder_set_input, jxl_decoder_subscribe_events,
};
use jxl::jxl::encode::{
    JxlEncoder, JxlEncoderError, JxlEncoderFrameSettingId, JxlEncoderStatsKey, JxlEncoderStatus,
    jxl_color_encoding_set_to_srgb, jxl_encoder_add_box, jxl_encoder_add_image_frame,
    jxl_encoder_add_jpeg_frame, jxl_encoder_close_input, jxl_encoder_collect_stats,
    jxl_encoder_create, jxl_encoder_destroy, jxl_encoder_frame_settings_create,
    jxl_encoder_frame_settings_set_option, jxl_encoder_get_error, jxl_encoder_init_basic_info,
    jxl_encoder_process_output, jxl_encoder_reset, jxl_encoder_set_basic_info,
    jxl_encoder_set_color_encoding, jxl_encoder_set_debug_image_callback,
    jxl_encoder_set_frame_distance, jxl_encoder_set_frame_lossless,
    jxl_encoder_set_parallel_runner, jxl_encoder_stats_create, jxl_encoder_stats_destroy,
    jxl_encoder_stats_get, jxl_encoder_stats_merge, jxl_encoder_store_jpeg_metadata,
    jxl_encoder_use_boxes, jxl_encoder_use_container,
};
use jxl::jxl::memory_manager::JxlMemoryManager;
use jxl::jxl::modular::encoding::dec_ma::PropertyDecisionNode;
use jxl::jxl::modular::encoding::enc_debug_tree::{format_tree_dot, print_tree};
use jxl::jxl::modular::options::Predictor;
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
use jxl::threads::resizable_parallel_runner::{
    jxl_resizable_parallel_runner, jxl_resizable_parallel_runner_create,
    jxl_resizable_parallel_runner_destroy, jxl_resizable_parallel_runner_set_threads,
};
use jxl::threads::thread_parallel_runner::{
    jxl_thread_parallel_runner, jxl_thread_parallel_runner_create,
    jxl_thread_parallel_runner_destroy,
};
use std::alloc::{Layout, alloc, dealloc};
use std::collections::BTreeMap;
use std::ffi::{CStr, c_char, c_void};
use std::path::PathBuf;
use std::sync::Mutex;

struct TrackingAlloc {
    allocs: usize,
    frees: usize,
    fail_at: usize,
    live: BTreeMap<usize, Layout>,
}

impl TrackingAlloc {
    fn new(fail_at: usize) -> Self {
        Self {
            allocs: 0,
            frees: 0,
            fail_at,
            live: BTreeMap::new(),
        }
    }
}

unsafe extern "C" fn track_alloc(opaque: *mut c_void, size: usize) -> *mut c_void {
    let mu = unsafe { &*opaque.cast::<Mutex<TrackingAlloc>>() };
    let mut state = mu.lock().unwrap();
    state.allocs += 1;
    if state.fail_at != 0 && state.allocs == state.fail_at {
        return std::ptr::null_mut();
    }
    let layout = Layout::from_size_align(size.max(1), 16).unwrap();
    let ptr = unsafe { alloc(layout) };
    if !ptr.is_null() {
        state.live.insert(ptr as usize, layout);
    }
    ptr.cast()
}

unsafe extern "C" fn track_free(opaque: *mut c_void, ptr: *mut c_void) {
    let mu = unsafe { &*opaque.cast::<Mutex<TrackingAlloc>>() };
    let mut state = mu.lock().unwrap();
    state.frees += 1;
    if ptr.is_null() {
        return;
    }
    let layout = state
        .live
        .remove(&(ptr as usize))
        .expect("double free or unknown ptr");
    unsafe { dealloc(ptr.cast(), layout) };
}

fn drain_output(enc: &mut JxlEncoder) -> Result<Vec<u8>, JxlEncoderError> {
    let mut out = vec![0u8; 64];
    let mut written = 0usize;
    loop {
        let mut next_out = unsafe { out.as_mut_ptr().add(written) };
        let mut avail_out = out.len() - written;
        let st = unsafe { jxl_encoder_process_output(enc, &mut next_out, &mut avail_out) };
        written = out.len() - avail_out;
        match st {
            JxlEncoderStatus::SUCCESS => {
                out.truncate(written);
                return Ok(out);
            }
            JxlEncoderStatus::NEED_MORE_OUTPUT => {
                out.resize(out.len() * 2, 0);
            }
            _ => return Err(jxl_encoder_get_error(enc)),
        }
    }
}

fn make_rgb_gradient(w: usize, h: usize) -> Vec<u8> {
    let mut buf = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let off = (y * w + x) * 3;
            buf[off] = ((x * 5 + y * 3) & 0xff) as u8;
            buf[off + 1] = ((x * 2 + y * 7 + 41) & 0xff) as u8;
            buf[off + 2] = ((x ^ y).wrapping_mul(13) & 0xff) as u8;
        }
    }
    buf
}

fn make_patch_sheet_128() -> Vec<u8> {
    let mut pixels = vec![0u8; 128 * 128 * 3];
    for px in pixels.as_chunks_mut::<3>().0 {
        px[0] = 240;
        px[1] = 242;
        px[2] = 238;
    }
    let glyphs: [[u8; 6]; 4] = [
        [0b111110, 0b100010, 0b100010, 0b111110, 0b100010, 0b100010],
        [0b111100, 0b100010, 0b111100, 0b100010, 0b100010, 0b111100],
        [0b011110, 0b100000, 0b100000, 0b100000, 0b100000, 0b011110],
        [0b111110, 0b100000, 0b111100, 0b100000, 0b100000, 0b111110],
    ];
    for row in 0..8 {
        for col in 0..8 {
            let glyph = &glyphs[(row * 3 + col) % glyphs.len()];
            let y0 = 18 + row * 12;
            let x0 = 18 + col * 12;
            for (dy, &bits_row) in glyph.iter().enumerate() {
                for dx in 0..6 {
                    if (bits_row >> (5 - dx)) & 1 != 0 {
                        let off = ((y0 + dy) * 128 + (x0 + dx)) * 3;
                        pixels[off] = 20;
                        pixels[off + 1] = 28;
                        pixels[off + 2] = 44;
                    }
                }
            }
        }
    }
    pixels
}

fn decode_rgb8(jxl_bytes: &[u8]) -> (usize, usize, Vec<u8>) {
    unsafe {
        let dec = jxl_decoder_create(std::ptr::null());
        assert!(!dec.is_null());
        assert_eq!(
            jxl_decoder_subscribe_events(
                &mut *dec,
                (JxlDecoderStatus::BASIC_INFO.0 | JxlDecoderStatus::FULL_IMAGE.0) as i32,
            ),
            JxlDecoderStatus::SUCCESS
        );
        assert_eq!(
            jxl_decoder_set_input(&mut *dec, jxl_bytes.as_ptr(), jxl_bytes.len()),
            JxlDecoderStatus::SUCCESS
        );
        jxl_decoder_close_input(&mut *dec);
        let fmt = JxlPixelFormat {
            num_channels: 3,
            data_type: JxlDataType::UINT8,
            endianness: JxlEndianness::NATIVE,
            align: 0,
        };
        let mut info = JxlBasicInfo::default();
        let mut out = Vec::new();
        loop {
            match jxl_decoder_process_input(&mut *dec) {
                JxlDecoderStatus::BASIC_INFO => {
                    assert_eq!(
                        jxl_decoder_get_basic_info(&*dec, Some(&mut info)),
                        JxlDecoderStatus::SUCCESS
                    );
                }
                JxlDecoderStatus::NEED_IMAGE_OUT_BUFFER => {
                    let mut size = 0usize;
                    assert_eq!(
                        jxl_decoder_image_out_buffer_size(&*dec, Some(&fmt), Some(&mut size)),
                        JxlDecoderStatus::SUCCESS
                    );
                    out.resize(size, 0);
                    assert_eq!(
                        jxl_decoder_set_image_out_buffer(
                            &mut *dec,
                            Some(&fmt),
                            out.as_mut_ptr().cast(),
                            out.len()
                        ),
                        JxlDecoderStatus::SUCCESS
                    );
                }
                JxlDecoderStatus::FULL_IMAGE => {}
                JxlDecoderStatus::SUCCESS => break,
                other => panic!("unexpected decode status: {other:?}"),
            }
        }
        jxl_decoder_destroy(dec);
        (info.xsize as usize, info.ysize as usize, out)
    }
}

fn basic_info_rgb8(xsize: u32, ysize: u32, uses_original_profile: bool) -> JxlBasicInfo {
    let mut info = JxlBasicInfo::default();
    jxl_encoder_init_basic_info(&mut info);
    info.xsize = xsize;
    info.ysize = ysize;
    info.bits_per_sample = 8;
    info.num_color_channels = 3;
    info.uses_original_profile = i32::from(uses_original_profile);
    info
}

/// Upstream `EncodeTest::CustomAllocTest` + full encode & OOM sweep with custom allocator.
#[test]
fn custom_alloc_test_and_oom_free_balance() {
    let tracker = Box::new(Mutex::new(TrackingAlloc::new(0)));
    let mm = JxlMemoryManager {
        opaque: (&*tracker as *const Mutex<TrackingAlloc>).cast_mut().cast(),
        alloc: Some(track_alloc),
        free: Some(track_free),
    };
    unsafe {
        let enc = jxl_encoder_create(&mm);
        assert!(!enc.is_null());
        {
            let s = tracker.lock().unwrap();
            assert!(s.allocs >= 1);
            assert_eq!(s.frees, 0);
        }
        let info = basic_info_rgb8(32, 32, false);
        assert_eq!(
            jxl_encoder_set_basic_info(&mut *enc, &info),
            JxlEncoderStatus::SUCCESS
        );
        let mut ce = JxlColorEncoding::default();
        jxl_color_encoding_set_to_srgb(&mut ce, 0);
        assert_eq!(
            jxl_encoder_set_color_encoding(&mut *enc, &ce),
            JxlEncoderStatus::SUCCESS
        );
        assert_eq!(
            jxl_encoder_use_container(&mut *enc, 1),
            JxlEncoderStatus::SUCCESS
        );
        assert_eq!(jxl_encoder_use_boxes(&mut *enc), JxlEncoderStatus::SUCCESS);
        assert_eq!(
            jxl_encoder_add_box(&mut *enc, b"xml ", b"<metadata>step13</metadata>", 1),
            JxlEncoderStatus::SUCCESS
        );
        let settings = jxl_encoder_frame_settings_create(enc, std::ptr::null());
        assert!(!settings.is_null());
        let pixels = make_rgb_gradient(32, 32);
        let fmt = JxlPixelFormat {
            num_channels: 3,
            data_type: JxlDataType::UINT8,
            endianness: JxlEndianness::NATIVE,
            align: 0,
        };
        assert_eq!(
            jxl_encoder_add_image_frame(settings, &fmt, Some(&pixels)),
            JxlEncoderStatus::SUCCESS
        );
        jxl_encoder_close_input(&mut *enc);
        let encoded = drain_output(&mut *enc).expect("encode with custom allocator");
        assert!(!encoded.is_empty());
        jxl_encoder_destroy(enc);
    }
    let s = tracker.lock().unwrap();
    assert!(
        s.allocs > 10,
        "expected encoder image/buffer allocations through manager"
    );
    assert!(s.live.is_empty(), "leaked {} allocations", s.live.len());

    // OOM fault injection: fail at every allocation 1..=30 and verify zero leaks.
    let total_allocs = s.allocs;
    drop(s);
    let pixels = make_rgb_gradient(24, 24);
    for fail_at in 1..=total_allocs.min(30) {
        let tracker = Box::new(Mutex::new(TrackingAlloc::new(fail_at)));
        let mm = JxlMemoryManager {
            opaque: (&*tracker as *const Mutex<TrackingAlloc>).cast_mut().cast(),
            alloc: Some(track_alloc),
            free: Some(track_free),
        };
        unsafe {
            let enc = jxl_encoder_create(&mm);
            if enc.is_null() {
                assert_eq!(fail_at, 1);
                assert!(tracker.lock().unwrap().live.is_empty());
                continue;
            }
            let info = basic_info_rgb8(24, 24, false);
            let _ = jxl_encoder_set_basic_info(&mut *enc, &info);
            let mut ce = JxlColorEncoding::default();
            jxl_color_encoding_set_to_srgb(&mut ce, 0);
            let _ = jxl_encoder_set_color_encoding(&mut *enc, &ce);
            let settings = jxl_encoder_frame_settings_create(enc, std::ptr::null());
            if !settings.is_null() {
                let fmt = JxlPixelFormat {
                    num_channels: 3,
                    data_type: JxlDataType::UINT8,
                    endianness: JxlEndianness::NATIVE,
                    align: 0,
                };
                if jxl_encoder_add_image_frame(settings, &fmt, Some(&pixels))
                    == JxlEncoderStatus::SUCCESS
                {
                    jxl_encoder_close_input(&mut *enc);
                    let _ = drain_output(&mut *enc);
                }
            }
            jxl_encoder_destroy(enc);
        }
        assert!(
            tracker.lock().unwrap().live.is_empty(),
            "leaked allocation on OOM fail_at={fail_at}"
        );
    }
}

/// Upstream `EncodeTest::DefaultParallelRunnerTest` + reset semantics.
#[test]
fn default_parallel_runner_test() {
    unsafe {
        let enc = jxl_encoder_create(std::ptr::null());
        assert!(!enc.is_null());
        assert_eq!(
            jxl_encoder_set_parallel_runner(&mut *enc, None, std::ptr::null_mut()),
            JxlEncoderStatus::SUCCESS
        );
        assert_eq!(
            jxl_encoder_set_parallel_runner(&mut *enc, None, std::ptr::null_mut()),
            JxlEncoderStatus::ERROR
        );
        assert_eq!(jxl_encoder_get_error(&*enc), JxlEncoderError::API_USAGE);
        jxl_encoder_reset(&mut *enc);
        assert_eq!(
            jxl_encoder_set_parallel_runner(&mut *enc, None, std::ptr::null_mut()),
            JxlEncoderStatus::SUCCESS
        );
        jxl_encoder_destroy(enc);
    }
}

struct OutOfOrderRunner {
    seed: u64,
    num_threads: usize,
}

unsafe extern "C" fn out_of_order_runner(
    runner_opaque: *mut c_void,
    jpegxl_opaque: *mut c_void,
    init: JxlParallelRunInit,
    func: JxlParallelRunFunction,
    start_range: u32,
    end_range: u32,
) -> JxlParallelRetCode {
    let r = unsafe { &*runner_opaque.cast::<OutOfOrderRunner>() };
    if unsafe { init(jpegxl_opaque, r.num_threads) } != JXL_PARALLEL_RET_SUCCESS {
        return JXL_PARALLEL_RET_RUNNER_ERROR;
    }
    let mut order: Vec<u32> = (start_range..end_range).collect();
    let mut s = r.seed ^ (u64::from(start_range) << 32) ^ u64::from(end_range);
    if s == 0 {
        s = 0x9e37_79b9_7f4a_7c15;
    }
    for i in (1..order.len()).rev() {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let j = (s % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    for idx in order {
        unsafe { func(jpegxl_opaque, idx, (idx as usize) % r.num_threads) };
    }
    JXL_PARALLEL_RET_SUCCESS
}

/// Upstream `JxlTest::RoundtripResample2MT` + `RoundtripOutOfOrderProcessing`
/// + multi-thread consistency at 1, 2, 4, 8 threads for thread & resizable runners.
#[test]
fn roundtrip_resample2_mt_and_runner_consistency() {
    let pixels = make_rgb_gradient(516, 516);
    let encode_with = |runner_kind: &str, threads: usize| -> Vec<u8> {
        unsafe {
            let enc = jxl_encoder_create(std::ptr::null());
            assert!(!enc.is_null());
            let mut thread_runner = std::ptr::null_mut();
            let mut resizable_runner = std::ptr::null_mut();
            let mut fake_box: Option<Box<OutOfOrderRunner>> = None;
            match runner_kind {
                "serial" => {}
                "thread" => {
                    thread_runner = jxl_thread_parallel_runner_create(std::ptr::null(), threads);
                    assert_eq!(
                        jxl_encoder_set_parallel_runner(
                            &mut *enc,
                            Some(jxl_thread_parallel_runner),
                            thread_runner,
                        ),
                        JxlEncoderStatus::SUCCESS
                    );
                }
                "resizable" => {
                    resizable_runner = jxl_resizable_parallel_runner_create(std::ptr::null());
                    jxl_resizable_parallel_runner_set_threads(resizable_runner, threads);
                    assert_eq!(
                        jxl_encoder_set_parallel_runner(
                            &mut *enc,
                            Some(jxl_resizable_parallel_runner),
                            resizable_runner,
                        ),
                        JxlEncoderStatus::SUCCESS
                    );
                }
                "fake" => {
                    let mut b = Box::new(OutOfOrderRunner {
                        seed: 123,
                        num_threads: threads,
                    });
                    let ptr = (&mut *b as *mut OutOfOrderRunner).cast();
                    fake_box = Some(b);
                    assert_eq!(
                        jxl_encoder_set_parallel_runner(&mut *enc, Some(out_of_order_runner), ptr),
                        JxlEncoderStatus::SUCCESS
                    );
                }
                _ => unreachable!(),
            }
            let info = basic_info_rgb8(516, 516, false);
            assert_eq!(
                jxl_encoder_set_basic_info(&mut *enc, &info),
                JxlEncoderStatus::SUCCESS
            );
            let mut ce = JxlColorEncoding::default();
            jxl_color_encoding_set_to_srgb(&mut ce, 0);
            assert_eq!(
                jxl_encoder_set_color_encoding(&mut *enc, &ce),
                JxlEncoderStatus::SUCCESS
            );
            let settings = jxl_encoder_frame_settings_create(enc, std::ptr::null());
            assert_eq!(
                jxl_encoder_frame_settings_set_option(
                    settings,
                    JxlEncoderFrameSettingId::RESAMPLING,
                    2,
                ),
                JxlEncoderStatus::SUCCESS
            );
            assert_eq!(
                jxl_encoder_frame_settings_set_option(
                    settings,
                    JxlEncoderFrameSettingId::EFFORT,
                    3,
                ),
                JxlEncoderStatus::SUCCESS
            );
            let fmt = JxlPixelFormat {
                num_channels: 3,
                data_type: JxlDataType::UINT8,
                endianness: JxlEndianness::NATIVE,
                align: 0,
            };
            assert_eq!(
                jxl_encoder_add_image_frame(settings, &fmt, Some(&pixels)),
                JxlEncoderStatus::SUCCESS
            );
            jxl_encoder_close_input(&mut *enc);
            let bytes = drain_output(&mut *enc).expect("encode resample2 MT");
            jxl_encoder_destroy(enc);
            if !thread_runner.is_null() {
                jxl_thread_parallel_runner_destroy(thread_runner);
            }
            if !resizable_runner.is_null() {
                jxl_resizable_parallel_runner_destroy(resizable_runner);
            }
            drop(fake_box);
            bytes
        }
    };

    let serial = encode_with("serial", 0);
    let (dw, dh, decoded) = decode_rgb8(&serial);
    assert_eq!((dw, dh), (516, 516));
    assert_eq!(decoded.len(), 516 * 516 * 3);

    for threads in [1, 2, 4, 8] {
        assert_eq!(
            encode_with("thread", threads),
            serial,
            "thread({threads}) mismatch"
        );
        assert_eq!(
            encode_with("resizable", threads),
            serial,
            "resizable({threads}) mismatch"
        );
    }
    assert_eq!(
        encode_with("fake", 8),
        serial,
        "out-of-order fake(8) mismatch"
    );
}

/// Tests `JxlEncoderStats*` collection, merging, and null safety across VarDCT,
/// Modular, and JPEG recompression (using tracked `tests/data/jpeg-writer/baseline.jpg`).
#[test]
fn encoder_stats_collect_merge_and_null_safety() {
    unsafe {
        assert_eq!(
            jxl_encoder_stats_get(std::ptr::null(), JxlEncoderStatsKey::HEADER_BITS),
            0
        );
        jxl_encoder_stats_merge(std::ptr::null_mut(), std::ptr::null());
        jxl_encoder_stats_destroy(std::ptr::null_mut());

        let stats_a = jxl_encoder_stats_create();
        let stats_b = jxl_encoder_stats_create();
        assert!(!stats_a.is_null() && !stats_b.is_null());

        let encode_into_stats = |stats: *mut _, lossless: bool| {
            let enc = jxl_encoder_create(std::ptr::null());
            let info = basic_info_rgb8(48, 48, lossless);
            assert_eq!(
                jxl_encoder_set_basic_info(&mut *enc, &info),
                JxlEncoderStatus::SUCCESS
            );
            let mut ce = JxlColorEncoding::default();
            jxl_color_encoding_set_to_srgb(&mut ce, 0);
            assert_eq!(
                jxl_encoder_set_color_encoding(&mut *enc, &ce),
                JxlEncoderStatus::SUCCESS
            );
            let settings = jxl_encoder_frame_settings_create(enc, std::ptr::null());
            jxl_encoder_collect_stats(settings, stats);
            if lossless {
                assert_eq!(
                    jxl_encoder_set_frame_lossless(settings, 1),
                    JxlEncoderStatus::SUCCESS
                );
                assert_eq!(
                    jxl_encoder_frame_settings_set_option(
                        settings,
                        JxlEncoderFrameSettingId::EFFORT,
                        5,
                    ),
                    JxlEncoderStatus::SUCCESS
                );
            } else {
                assert_eq!(
                    jxl_encoder_set_frame_distance(settings, 1.0),
                    JxlEncoderStatus::SUCCESS
                );
                assert_eq!(
                    jxl_encoder_frame_settings_set_option(
                        settings,
                        JxlEncoderFrameSettingId::EFFORT,
                        7,
                    ),
                    JxlEncoderStatus::SUCCESS
                );
            }
            let pixels = make_rgb_gradient(48, 48);
            let fmt = JxlPixelFormat {
                num_channels: 3,
                data_type: JxlDataType::UINT8,
                endianness: JxlEndianness::NATIVE,
                align: 0,
            };
            assert_eq!(
                jxl_encoder_add_image_frame(settings, &fmt, Some(&pixels)),
                JxlEncoderStatus::SUCCESS
            );
            jxl_encoder_close_input(&mut *enc);
            let _ = drain_output(&mut *enc).expect("encode for stats");
            jxl_encoder_destroy(enc);
        };

        encode_into_stats(stats_a, false);
        encode_into_stats(stats_b, true);

        let header_a = jxl_encoder_stats_get(stats_a, JxlEncoderStatsKey::HEADER_BITS);
        let header_b = jxl_encoder_stats_get(stats_b, JxlEncoderStatsKey::HEADER_BITS);
        let ac_a = jxl_encoder_stats_get(stats_a, JxlEncoderStatsKey::AC_BITS);
        let mod_a = jxl_encoder_stats_get(stats_a, JxlEncoderStatsKey::MODULAR_GLOBAL_BITS)
            + jxl_encoder_stats_get(stats_a, JxlEncoderStatsKey::MODULAR_AC_GROUP_BITS);
        let mod_b = jxl_encoder_stats_get(stats_b, JxlEncoderStatsKey::MODULAR_GLOBAL_BITS)
            + jxl_encoder_stats_get(stats_b, JxlEncoderStatsKey::MODULAR_AC_GROUP_BITS);
        assert!(header_a > 0 && header_b > 0);
        assert!(ac_a > 0);
        assert!(mod_b > 0);
        assert_eq!(
            jxl_encoder_stats_get(stats_a, JxlEncoderStatsKey::NUM_STATS),
            0
        );

        jxl_encoder_stats_merge(stats_a, stats_b);
        assert_eq!(
            jxl_encoder_stats_get(stats_a, JxlEncoderStatsKey::HEADER_BITS),
            header_a + header_b
        );
        assert_eq!(
            jxl_encoder_stats_get(stats_a, JxlEncoderStatsKey::MODULAR_GLOBAL_BITS)
                + jxl_encoder_stats_get(stats_a, JxlEncoderStatsKey::MODULAR_AC_GROUP_BITS),
            mod_a + mod_b
        );

        jxl_encoder_stats_destroy(stats_a);
        jxl_encoder_stats_destroy(stats_b);

        // Also test JPEG recompression with custom allocator on tracked fixture.
        let jpg_path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/jpeg-writer/baseline.jpg");
        let jpg_bytes = std::fs::read(&jpg_path).expect("read tracked baseline.jpg");
        let tracker = Box::new(Mutex::new(TrackingAlloc::new(0)));
        let mm = JxlMemoryManager {
            opaque: (&*tracker as *const Mutex<TrackingAlloc>).cast_mut().cast(),
            alloc: Some(track_alloc),
            free: Some(track_free),
        };
        let enc = jxl_encoder_create(&mm);
        assert_eq!(
            jxl_encoder_use_container(&mut *enc, 1),
            JxlEncoderStatus::SUCCESS
        );
        assert_eq!(
            jxl_encoder_store_jpeg_metadata(&mut *enc, 1),
            JxlEncoderStatus::SUCCESS
        );
        let settings = jxl_encoder_frame_settings_create(enc, std::ptr::null());
        assert_eq!(
            jxl_encoder_add_jpeg_frame(settings, &jpg_bytes),
            JxlEncoderStatus::SUCCESS
        );
        jxl_encoder_close_input(&mut *enc);
        let jxl = drain_output(&mut *enc).expect("JPEG recompression with custom alloc");
        assert!(!jxl.is_empty());
        jxl_encoder_destroy(enc);
        assert!(tracker.lock().unwrap().live.is_empty());
    }
}

/// Tests `JxlEncoderSetDebugImageCallback` emits all 5 patch debug images and
/// `enc_debug_tree::print_tree` writes exact Graphviz DOT output.
#[test]
fn debug_image_callback_and_debug_tree() {
    let labels = Box::new(Vec::<(String, usize, usize)>::new());
    unsafe extern "C" fn cb(
        opaque: *mut c_void,
        label: *const c_char,
        xsize: usize,
        ysize: usize,
        _color: *const JxlColorEncoding,
        pixels: *const u16,
    ) {
        let log = unsafe { &mut *opaque.cast::<Vec<(String, usize, usize)>>() };
        let name = unsafe { CStr::from_ptr(label) }
            .to_str()
            .unwrap()
            .to_owned();
        assert!(!pixels.is_null());
        log.push((name, xsize, ysize));
    }

    let pixels = make_patch_sheet_128();
    let opaque = (&*labels as *const Vec<(String, usize, usize)>)
        .cast_mut()
        .cast();
    unsafe {
        let enc = jxl_encoder_create(std::ptr::null());
        let info = basic_info_rgb8(128, 128, false);
        assert_eq!(
            jxl_encoder_set_basic_info(&mut *enc, &info),
            JxlEncoderStatus::SUCCESS
        );
        let mut ce = JxlColorEncoding::default();
        jxl_color_encoding_set_to_srgb(&mut ce, 0);
        assert_eq!(
            jxl_encoder_set_color_encoding(&mut *enc, &ce),
            JxlEncoderStatus::SUCCESS
        );
        let settings = jxl_encoder_frame_settings_create(enc, std::ptr::null());
        jxl_encoder_set_debug_image_callback(settings, Some(cb), opaque);
        assert_eq!(
            jxl_encoder_frame_settings_set_option(settings, JxlEncoderFrameSettingId::EFFORT, 7,),
            JxlEncoderStatus::SUCCESS
        );
        assert_eq!(
            jxl_encoder_frame_settings_set_option(settings, JxlEncoderFrameSettingId::PATCHES, 1,),
            JxlEncoderStatus::SUCCESS
        );
        let fmt = JxlPixelFormat {
            num_channels: 3,
            data_type: JxlDataType::UINT8,
            endianness: JxlEndianness::NATIVE,
            align: 0,
        };
        assert_eq!(
            jxl_encoder_add_image_frame(settings, &fmt, Some(&pixels)),
            JxlEncoderStatus::SUCCESS
        );
        jxl_encoder_close_input(&mut *enc);
        let _ = drain_output(&mut *enc).expect("encode with debug callback");
        jxl_encoder_destroy(enc);
    }

    let names: Vec<&str> = labels.iter().map(|(n, _, _)| n.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "screenshot_like",
            "is_background",
            "background",
            "ccs",
            "patch_reference"
        ]
    );

    // Verify `enc_debug_tree::print_tree` writes `<path>.dot` matching `format_tree_dot`.
    let tree = vec![
        PropertyDecisionNode::split(0, 1, 1, 2),
        PropertyDecisionNode::leaf(Predictor::LEFT, -2, 1),
        PropertyDecisionNode::leaf(Predictor::TOP, 4, 2),
    ];
    let tmp = std::env::temp_dir().join(format!(
        "ferrisma_libjxl_step13_tree_{}",
        std::process::id()
    ));
    print_tree(&tree, &tmp).expect("write dot file");
    let dot_path = format!("{}.dot", tmp.display());
    let content = std::fs::read_to_string(&dot_path).expect("read dot file");
    assert_eq!(content, format_tree_dot(&tree));
    let _ = std::fs::remove_file(&dot_path);
}
