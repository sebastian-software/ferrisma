// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! JxlEncoderSetParallelRunner without the C++ oracle (encoder step 13, port
//! ADR 0003, "Encoder schedules under a runner"): whole encodes through the
//! public encoder with the translated thread runner and resizable runner at
//! 1, 2, 4 and 8 threads must give the bytes of the same encode without a
//! runner. The runners change the order, the threads and the thread ids of
//! every RunOnPool task of the frame encoder, so equal bytes show that no
//! task depends on them: the per-thread scratch is sized by the runner's
//! thread count and indexed by its thread ids, and every task writes only
//! its own part of the shared state.
//!
//! This is the port against itself. That the runner-free bytes are the
//! original's, and that the original's own runners leave them unchanged, is
//! the differential gate in `tests/parity/encoder_public.rs` (the `runners`
//! modules and the smoke tests there), which needs the oracle.
//!
//! The frames cover the schedules of the admitted profiles: one-shot lossy
//! VarDCT with several tiles and groups and the AR heuristics, a lossy frame
//! with alpha (the modular extra-channel streams), a streaming lossy frame
//! (twelve groups in one DC group), and lossless Modular frames with a
//! learned global tree, one-shot and streaming.

use jxl::jxl::codestream_header::{JxlBasicInfo, JxlOrientation};
use jxl::jxl::encode::{
    self as api, JxlEncoder, JxlEncoderError, JxlEncoderFrameSettingId as Id,
    JxlEncoderStatus as Status,
};
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
use jxl::threads::resizable_parallel_runner::{
    jxl_resizable_parallel_runner, jxl_resizable_parallel_runner_create,
    jxl_resizable_parallel_runner_destroy, jxl_resizable_parallel_runner_set_threads,
};
use jxl::threads::thread_parallel_runner::{
    jxl_thread_parallel_runner, jxl_thread_parallel_runner_create,
    jxl_thread_parallel_runner_destroy,
};
use std::ffi::c_void;

/// The runner of one encode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Runner {
    None,
    /// JxlEncoderSetParallelRunner(enc, nullptr, nullptr).
    Null,
    /// The thread runner with this many worker threads.
    Thread(usize),
    /// The resizable runner after SetThreads.
    Resizable(usize),
}

/// One frame of the admitted profiles.
#[derive(Clone, Copy, Debug)]
struct Frame {
    xsize: u32,
    ysize: u32,
    alpha: bool,
    /// `None`: lossless Modular at effort 2; otherwise the VarDCT distance.
    distance: Option<f32>,
}

/// Photograph-like 8-bit content from integer arithmetic: smooth ramps,
/// edges and fine texture, different in every group.
fn pixels(frame: &Frame) -> Vec<u8> {
    let channels: u32 = if frame.alpha { 4 } else { 3 };
    let mut data = Vec::with_capacity((frame.xsize * frame.ysize * channels) as usize);
    let triangle = |t: u32| {
        let m = t % 512;
        if m < 256 { m } else { 511 - m }
    };
    for y in 0..frame.ysize {
        for x in 0..frame.xsize {
            for c in 0..channels {
                let mut hash = x.wrapping_mul(0x9E37_79B1)
                    ^ (y.wrapping_add(0x7F4A_7C15)).wrapping_mul(0x85EB_CA77)
                    ^ (c + 1).wrapping_mul(0xC2B2_AE3D);
                hash ^= hash >> 15;
                hash = hash.wrapping_mul(0x2C1B_3C6D);
                hash ^= hash >> 12;
                let value = if c == 3 {
                    // Alpha: a ramp with fully transparent stripes.
                    if (x + 2 * y) % 23 < 6 {
                        0
                    } else {
                        (40 + x * 200 / frame.xsize + hash % 8).min(255)
                    }
                } else {
                    let mut q =
                        30 + triangle(x * 3 + y * 2 + c * 40) / 2 + triangle(x * 11 / 7) / 4;
                    if (x / 13 + y / 9) % 5 == 0 {
                        q += 30;
                    }
                    (q + hash % 12).min(255)
                };
                data.push(value as u8);
            }
        }
    }
    data
}

/// Encodes `frame` with `runner` and returns the codestream.
fn encode(frame: &Frame, runner: Runner) -> Vec<u8> {
    let data = pixels(frame);
    // SAFETY (all encoder calls below): `enc` is a live encoder from
    // jxl_encoder_create with the default manager, destroyed at the end of
    // this function; no Rust reference to it outlives a single call, and
    // `settings` is owned by it and used only while it lives.
    let enc: *mut JxlEncoder = unsafe { api::jxl_encoder_create(std::ptr::null()) };
    assert!(!enc.is_null());
    // The runner outlives every encoder call that can reach it.
    let handle: *mut c_void = match runner {
        Runner::None => std::ptr::null_mut(),
        Runner::Null => {
            // SAFETY: No runner.
            let status = unsafe {
                api::jxl_encoder_set_parallel_runner(&mut *enc, None, std::ptr::null_mut())
            };
            assert_eq!(status, Status::SUCCESS);
            std::ptr::null_mut()
        }
        Runner::Thread(threads) => {
            // SAFETY: A null manager selects the default allocator; the
            // translated runner obeys parallel_runner.h.
            let handle = unsafe { jxl_thread_parallel_runner_create(std::ptr::null(), threads) };
            let status = unsafe {
                api::jxl_encoder_set_parallel_runner(
                    &mut *enc,
                    Some(jxl_thread_parallel_runner),
                    handle,
                )
            };
            assert_eq!(status, Status::SUCCESS);
            handle
        }
        Runner::Resizable(threads) => {
            let handle = jxl_resizable_parallel_runner_create(std::ptr::null());
            // SAFETY: The new runner is idle and obeys parallel_runner.h.
            let status = unsafe {
                jxl_resizable_parallel_runner_set_threads(handle, threads);
                api::jxl_encoder_set_parallel_runner(
                    &mut *enc,
                    Some(jxl_resizable_parallel_runner),
                    handle,
                )
            };
            assert_eq!(status, Status::SUCCESS);
            handle
        }
    };
    let mut info = JxlBasicInfo::zeroed();
    api::jxl_encoder_init_basic_info(&mut info);
    info.xsize = frame.xsize;
    info.ysize = frame.ysize;
    info.orientation = JxlOrientation::IDENTITY;
    if frame.alpha {
        info.num_extra_channels = 1;
        info.alpha_bits = 8;
    }
    if frame.distance.is_none() {
        info.uses_original_profile = 1;
    }
    let status = api::jxl_encoder_set_basic_info(unsafe { &mut *enc }, &info);
    assert_eq!(status, Status::SUCCESS, "JxlEncoderSetBasicInfo");
    let settings = unsafe { api::jxl_encoder_frame_settings_create(enc, std::ptr::null()) };
    assert!(!settings.is_null());
    let status = match frame.distance {
        Some(distance) => unsafe { api::jxl_encoder_set_frame_distance(settings, distance) },
        None => {
            let status =
                unsafe { api::jxl_encoder_frame_settings_set_option(settings, Id::EFFORT, 2) };
            assert_eq!(status, Status::SUCCESS, "effort");
            unsafe { api::jxl_encoder_set_frame_lossless(settings, 1) }
        }
    };
    assert_eq!(status, Status::SUCCESS, "distance or lossless");
    let format = JxlPixelFormat {
        num_channels: if frame.alpha { 4 } else { 3 },
        data_type: JxlDataType::UINT8,
        endianness: JxlEndianness::NATIVE,
        align: 0,
    };
    let status = unsafe { api::jxl_encoder_add_image_frame(settings, &format, Some(&data)) };
    assert_eq!(status, Status::SUCCESS, "JxlEncoderAddImageFrame");
    api::jxl_encoder_close_input(unsafe { &mut *enc });

    let mut compressed = vec![0u8; 1 << 16];
    let mut next_out = compressed.as_mut_ptr();
    let mut avail_out = compressed.len();
    loop {
        // SAFETY: `next_out` points into `compressed` with `avail_out`
        // writable bytes after it; both variables outlive the call.
        let status =
            unsafe { api::jxl_encoder_process_output(&mut *enc, &mut next_out, &mut avail_out) };
        // SAFETY: The encoder advanced `next_out` within `compressed`.
        let offset = unsafe { next_out.offset_from(compressed.as_ptr()) } as usize;
        if status == Status::NEED_MORE_OUTPUT {
            compressed.resize(compressed.len() * 2, 0);
            // SAFETY: `offset` is within the resized buffer.
            next_out = unsafe { compressed.as_mut_ptr().add(offset) };
            avail_out = compressed.len() - offset;
            continue;
        }
        assert_eq!(
            status,
            Status::SUCCESS,
            "JxlEncoderProcessOutput, error {:#x}: {frame:?} {runner:?}",
            api::jxl_encoder_get_error(unsafe { &*enc }).0
        );
        compressed.truncate(offset);
        break;
    }
    // SAFETY: The encoder is not used again; then its runner, if any.
    unsafe {
        api::jxl_encoder_destroy(enc);
        match runner {
            Runner::Thread(_) => jxl_thread_parallel_runner_destroy(handle),
            Runner::Resizable(_) => jxl_resizable_parallel_runner_destroy(handle),
            Runner::None | Runner::Null => {}
        }
    }
    compressed
}

const RUNNERS: [Runner; 9] = [
    Runner::Null,
    Runner::Thread(1),
    Runner::Thread(2),
    Runner::Thread(4),
    Runner::Thread(8),
    Runner::Resizable(1),
    Runner::Resizable(2),
    Runner::Resizable(4),
    Runner::Resizable(8),
];

/// Every runner gives the runner-free bytes of `frame`.
fn runners_give_the_runner_free_bytes(frame: Frame) {
    let serial = encode(&frame, Runner::None);
    assert!(serial.len() > 16, "an encoded codestream: {frame:?}");
    for runner in RUNNERS {
        let bytes = encode(&frame, runner);
        assert!(
            bytes == serial,
            "{runner:?} changes the bytes of {frame:?}: {} bytes against {} without a runner, \
             first difference at {:?}",
            bytes.len(),
            serial.len(),
            bytes.iter().zip(&serial).position(|(a, b)| a != b)
        );
    }
}

#[test]
fn lossy_one_shot_frames_do_not_depend_on_the_runner() {
    // 600x300: 2 tiles and 6 groups, one-shot; the AR heuristics run from
    // distance 0.7.
    for distance in [1.0, 2.0, 0.5] {
        runners_give_the_runner_free_bytes(Frame {
            xsize: 600,
            ysize: 300,
            alpha: false,
            distance: Some(distance),
        });
    }
}

#[test]
fn lossy_frames_with_alpha_do_not_depend_on_the_runner() {
    // Several groups, and a single group (see the lossless frames).
    for (xsize, ysize) in [(520, 300), (200, 150)] {
        runners_give_the_runner_free_bytes(Frame {
            xsize,
            ysize,
            alpha: true,
            distance: Some(1.0),
        });
    }
}

#[test]
fn lossy_streaming_frames_do_not_depend_on_the_runner() {
    // 800x600: 12 groups, so EncodeFrame takes its streaming path.
    runners_give_the_runner_free_bytes(Frame {
        xsize: 800,
        ysize: 600,
        alpha: false,
        distance: Some(1.0),
    });
}

#[test]
fn lossless_frames_do_not_depend_on_the_runner() {
    // 200x150 is a single group: ChooseParams then has a third task for the
    // global stream, which shares its options with the other two.
    for (xsize, ysize, alpha) in [
        (520, 300, false),
        (300, 520, true),
        (800, 600, false),
        (200, 150, false),
        (200, 150, true),
    ] {
        runners_give_the_runner_free_bytes(Frame {
            xsize,
            ysize,
            alpha,
            distance: None,
        });
    }
}

/// JxlEncoderSetParallelRunner's contract: a second call fails with
/// JXL_ENC_ERR_API_USAGE, and Reset removes the pool.
#[test]
fn a_second_runner_is_refused_until_reset() {
    // SAFETY: A live encoder with the default manager, destroyed below; a
    // null runner needs no opaque value.
    unsafe {
        let enc = api::jxl_encoder_create(std::ptr::null());
        assert!(!enc.is_null());
        let set = |enc: *mut JxlEncoder| {
            api::jxl_encoder_set_parallel_runner(&mut *enc, None, std::ptr::null_mut())
        };
        assert_eq!(set(enc), Status::SUCCESS);
        assert!((*enc).scalars().thread_pool_set);
        assert_eq!(set(enc), Status::ERROR);
        assert_eq!(
            api::jxl_encoder_get_error(&*enc),
            JxlEncoderError::API_USAGE
        );
        api::jxl_encoder_reset(&mut *enc);
        assert!(!(*enc).scalars().thread_pool_set);
        assert_eq!(set(enc), Status::SUCCESS);
        api::jxl_encoder_destroy(enc);
    }
}
