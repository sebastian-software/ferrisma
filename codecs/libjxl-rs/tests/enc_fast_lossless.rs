// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Integration tests for effort-1 fast lossless encoding (`enc_fast_lossless.rs`,
//! issue #111). Exercises both the scalar (`CHUNK_SIZE = 8`) and host SIMD
//! (`CHUNK_SIZE = 16`, NEON / AVX2) paths with full lossless decode-back
//! roundtrip through `ferrisma-libjxl`'s own decoder, covering:
//! - 8-bit and 16-bit (LE/BE), plus 10/12/14/15-bit custom depths
//! - Gray, Gray+Alpha, RGB, and RGBA
//! - Odd / non-multiple-of-8/16 sizes, single-group, and multi-group (>256x256)
//! - Palette-eligible (including >256 colors and all-zero) and high-entropy images
//! - Buffer mode (tiny `avail_out` schedules), chunked input, output-processor
//!   mode (seekable and non-seekable, single-group and multi-group streaming),
//!   and container mode with metadata boxes
//! - Multi-threaded determinism via `JxlThreadParallelRunner`

use jxl::jxl::codestream_header::JxlBasicInfo;
use jxl::jxl::color_encoding::JxlColorEncoding;
use jxl::jxl::decode::{self as dapi, JxlDecoderStatus};
use jxl::jxl::encode::{
    self as eapi, JxlChunkedFrameInputSource, JxlEncoderFrameSettingId, JxlEncoderOutputProcessor,
    JxlEncoderStatus,
};
use jxl::jxl::hwy::set_encoder_simd_for_test;
use jxl::jxl::types::{JxlBitDepth, JxlBitDepthType, JxlDataType, JxlEndianness, JxlPixelFormat};
use jxl::threads::thread_parallel_runner::{
    jxl_thread_parallel_runner, jxl_thread_parallel_runner_create,
    jxl_thread_parallel_runner_destroy,
};
use std::ffi::c_void;
use std::ptr;
use std::sync::Mutex;

/// Serializes tests that toggle the process-wide encoder SIMD override.
static SIMD_MODE_LOCK: Mutex<()> = Mutex::new(());

fn with_encoder_mode<R>(simd: bool, f: impl FnOnce() -> R) -> R {
    let _guard = SIMD_MODE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    set_encoder_simd_for_test(Some(simd));
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    set_encoder_simd_for_test(None);
    match res {
        Ok(val) => val,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

#[derive(Clone, Copy)]
enum ContentKind {
    GradientNoise,
    Zero,
    FewColors,
    LargePalette300,
    LongRle,
}

fn generate_pixels(
    width: usize,
    height: usize,
    channels: usize,
    bits: u32,
    big_endian: bool,
    align: usize,
    kind: ContentKind,
) -> (Vec<u8>, usize) {
    let bytes_per_sample = if bits > 8 { 2 } else { 1 };
    let row_bytes = width * channels * bytes_per_sample;
    let stride = if align < 2 || row_bytes.is_multiple_of(align) {
        row_bytes
    } else {
        row_bytes + align - (row_bytes % align)
    };
    let total = if height == 0 {
        0
    } else {
        stride * (height - 1) + row_bytes
    };
    let mut buf = vec![0xA5u8; total];
    let max_val = ((1u32 << bits) - 1) as u16;

    for y in 0..height {
        for x in 0..width {
            let mut samples = [0u16; 4];
            match kind {
                ContentKind::Zero => {}
                ContentKind::FewColors => {
                    let idx = ((x / 3) + (y / 5) * 7) % 6;
                    let lut: [[u16; 4]; 6] = [
                        [0, 0, 0, 255],
                        [255, 10, 20, 255],
                        [10, 200, 30, 128],
                        [40, 50, 240, 64],
                        [200, 200, 10, 200],
                        [120, 120, 120, 0],
                    ];
                    for c in 0..channels {
                        samples[c] = lut[idx][c].min(max_val);
                    }
                }
                ContentKind::LargePalette300 => {
                    let idx = (x + y * 13) % 300;
                    let r = ((idx * 37) % 256) as u16;
                    let g = ((idx * 73 + 11) % 256) as u16;
                    let b = ((idx * 19 + 53) % 256) as u16;
                    let a = ((idx * 5 + 100) % 256) as u16;
                    let vals = [r, g, b, a];
                    for c in 0..channels {
                        samples[c] = vals[c].min(max_val);
                    }
                }
                ContentKind::LongRle => {
                    // Long runs of identical pixels interspersed with spikes to hit
                    // both short cached RLE (<32) and long uncached RLE (>=32).
                    let v = if (x + y * width).is_multiple_of(97) {
                        (((x * 31 + y * 17) as u32) & u32::from(max_val)) as u16
                    } else {
                        (42u16).min(max_val)
                    };
                    samples[..channels].fill(v);
                }
                ContentKind::GradientNoise => {
                    let h = (x as u32)
                        .wrapping_mul(2_654_435_761)
                        .wrapping_add((y as u32).wrapping_mul(2_246_822_519));
                    for (c, sample) in samples.iter_mut().enumerate().take(channels) {
                        let mixed = h.rotate_left((c * 7) as u32)
                            ^ ((x as u32) * 131 + (y as u32) * 257 + (c as u32) * 997);
                        *sample = (mixed as u16) & max_val;
                    }
                }
            }
            let base = y * stride + x * channels * bytes_per_sample;
            if bytes_per_sample == 1 {
                for c in 0..channels {
                    buf[base + c] = samples[c] as u8;
                }
            } else {
                for c in 0..channels {
                    let b = if big_endian {
                        samples[c].to_be_bytes()
                    } else {
                        samples[c].to_le_bytes()
                    };
                    buf[base + 2 * c] = b[0];
                    buf[base + 2 * c + 1] = b[1];
                }
            }
        }
    }
    (buf, stride)
}

/// Extract tightly packed native-endian u16 samples from a strided input buffer.
fn unpack_to_u16(
    buf: &[u8],
    width: usize,
    height: usize,
    channels: usize,
    bits: u32,
    big_endian: bool,
    stride: usize,
) -> Vec<u16> {
    let bytes_per_sample = if bits > 8 { 2 } else { 1 };
    let mut out = Vec::with_capacity(width * height * channels);
    for y in 0..height {
        for x in 0..width {
            let base = y * stride + x * channels * bytes_per_sample;
            for c in 0..channels {
                if bytes_per_sample == 1 {
                    out.push(u16::from(buf[base + c]));
                } else {
                    let raw = [buf[base + 2 * c], buf[base + 2 * c + 1]];
                    out.push(if big_endian {
                        u16::from_be_bytes(raw)
                    } else {
                        u16::from_le_bytes(raw)
                    });
                }
            }
        }
    }
    out
}

/// Decode a JXL codestream or container with `ferrisma-libjxl` and return tightly
/// packed u16 samples matching the requested channel count and bit depth.
fn decode_jxl_to_u16(encoded: &[u8], channels: u32, bits: u32) -> (u32, u32, Vec<u16>) {
    // SAFETY: Null memory manager selects the default allocator.
    let raw = unsafe { dapi::jxl_decoder_create(ptr::null()) };
    assert!(!raw.is_null());
    // SAFETY: `raw` is live and uniquely owned until destroyed below.
    let dec = unsafe { &mut *raw };
    let events = JxlDecoderStatus::BASIC_INFO.0 | JxlDecoderStatus::FULL_IMAGE.0;
    assert_eq!(
        dapi::jxl_decoder_subscribe_events(dec, events as i32),
        JxlDecoderStatus::SUCCESS
    );
    // SAFETY: `encoded` stays valid for the duration of decoding.
    assert_eq!(
        unsafe { dapi::jxl_decoder_set_input(dec, encoded.as_ptr(), encoded.len()) },
        JxlDecoderStatus::SUCCESS
    );
    dapi::jxl_decoder_close_input(dec);

    let data_type = if bits > 8 {
        JxlDataType::UINT16
    } else {
        JxlDataType::UINT8
    };
    let format = JxlPixelFormat {
        num_channels: channels,
        data_type,
        endianness: JxlEndianness::LITTLE,
        align: 0,
    };

    let mut info = JxlBasicInfo::default();
    let mut out_bytes = Vec::new();
    let mut got_frame = false;

    loop {
        // SAFETY: Input and output buffer stay live during processing.
        let status = unsafe { dapi::jxl_decoder_process_input(dec) };
        if status == JxlDecoderStatus::BASIC_INFO {
            assert_eq!(
                dapi::jxl_decoder_get_basic_info(dec, Some(&mut info)),
                JxlDecoderStatus::SUCCESS
            );
            let mut size = 0usize;
            assert_eq!(
                dapi::jxl_decoder_image_out_buffer_size(dec, Some(&format), Some(&mut size)),
                JxlDecoderStatus::SUCCESS
            );
            out_bytes.resize(size, 0);
        } else if status == JxlDecoderStatus::NEED_IMAGE_OUT_BUFFER {
            // SAFETY: `out_bytes` lives until after `jxl_decoder_destroy`.
            assert_eq!(
                unsafe {
                    dapi::jxl_decoder_set_image_out_buffer(
                        dec,
                        Some(&format),
                        out_bytes.as_mut_ptr().cast(),
                        out_bytes.len(),
                    )
                },
                JxlDecoderStatus::SUCCESS
            );
            let bit_depth = JxlBitDepth {
                depth_type: JxlBitDepthType::FROM_CODESTREAM,
                bits_per_sample: 0,
                exponent_bits_per_sample: 0,
            };
            assert_eq!(
                dapi::jxl_decoder_set_image_out_bit_depth(dec, Some(&bit_depth)),
                JxlDecoderStatus::SUCCESS
            );
        } else if status == JxlDecoderStatus::FULL_IMAGE {
            got_frame = true;
        } else {
            assert_eq!(status, JxlDecoderStatus::SUCCESS);
            break;
        }
    }
    assert!(got_frame, "decoder must emit a full image");
    // SAFETY: `raw` came from `jxl_decoder_create`.
    unsafe { dapi::jxl_decoder_destroy(raw) };

    let samples = if bits > 8 {
        out_bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect()
    } else {
        out_bytes.into_iter().map(u16::from).collect()
    };
    (info.xsize, info.ysize, samples)
}

#[allow(clippy::too_many_arguments)]
fn encode_buffer_mode(
    width: usize,
    height: usize,
    channels: usize,
    bits: u32,
    big_endian: bool,
    align: usize,
    pixels: &[u8],
    use_container: bool,
    metadata_box: Option<&[u8]>,
    chunk_schedule: &[usize],
    workers: usize,
) -> Vec<u8> {
    // SAFETY: Null memory manager selects default allocator.
    let raw = unsafe { eapi::jxl_encoder_create(ptr::null()) };
    assert!(!raw.is_null());
    // SAFETY: `raw` is live and uniquely owned until destroyed below.
    let enc = unsafe { &mut *raw };

    let runner = if workers > 0 {
        // SAFETY: Null memory manager selects default allocator.
        let r = unsafe { jxl_thread_parallel_runner_create(ptr::null(), workers) };
        assert!(!r.is_null());
        // SAFETY: Runner outlives encoder.
        assert_eq!(
            unsafe {
                eapi::jxl_encoder_set_parallel_runner(enc, Some(jxl_thread_parallel_runner), r)
            },
            JxlEncoderStatus::SUCCESS
        );
        r
    } else {
        ptr::null_mut()
    };

    if use_container || bits > 12 {
        assert_eq!(
            eapi::jxl_encoder_set_codestream_level(enc, 10),
            JxlEncoderStatus::SUCCESS
        );
    }
    if use_container {
        assert_eq!(
            eapi::jxl_encoder_use_container(enc, 1),
            JxlEncoderStatus::SUCCESS
        );
    }
    if metadata_box.is_some() {
        assert_eq!(eapi::jxl_encoder_use_boxes(enc), JxlEncoderStatus::SUCCESS);
    }

    let mut info = JxlBasicInfo::default();
    eapi::jxl_encoder_init_basic_info(&mut info);
    info.xsize = width as u32;
    info.ysize = height as u32;
    info.bits_per_sample = bits;
    info.uses_original_profile = 1;
    let is_gray = channels <= 2;
    let has_alpha = channels == 2 || channels == 4;
    info.num_color_channels = if is_gray { 1 } else { 3 };
    if has_alpha {
        info.num_extra_channels = 1;
        info.alpha_bits = bits;
    }
    assert_eq!(
        eapi::jxl_encoder_set_basic_info(enc, &info),
        JxlEncoderStatus::SUCCESS
    );

    let mut color = JxlColorEncoding::default();
    eapi::jxl_color_encoding_set_to_srgb(&mut color, i32::from(is_gray));
    assert_eq!(
        eapi::jxl_encoder_set_color_encoding(enc, &color),
        JxlEncoderStatus::SUCCESS
    );

    if let Some(payload) = metadata_box {
        assert_eq!(
            eapi::jxl_encoder_add_box(enc, b"Exif", payload, 0),
            JxlEncoderStatus::SUCCESS
        );
    }

    // SAFETY: Null source selects default frame settings for `enc`.
    let settings = unsafe { eapi::jxl_encoder_frame_settings_create(enc, ptr::null()) };
    assert!(!settings.is_null());
    // SAFETY: `settings` belongs to `enc`.
    unsafe {
        assert_eq!(
            eapi::jxl_encoder_set_frame_lossless(settings, 1),
            JxlEncoderStatus::SUCCESS
        );
        assert_eq!(
            eapi::jxl_encoder_frame_settings_set_option(
                settings,
                JxlEncoderFrameSettingId::EFFORT,
                1,
            ),
            JxlEncoderStatus::SUCCESS
        );
        if !bits.is_multiple_of(8) {
            let bd = JxlBitDepth {
                depth_type: JxlBitDepthType::FROM_CODESTREAM,
                bits_per_sample: 0,
                exponent_bits_per_sample: 0,
            };
            assert_eq!(
                eapi::jxl_encoder_set_frame_bit_depth(settings, &bd),
                JxlEncoderStatus::SUCCESS
            );
        }
    }

    let format = JxlPixelFormat {
        num_channels: channels as u32,
        data_type: if bits > 8 {
            JxlDataType::UINT16
        } else {
            JxlDataType::UINT8
        },
        endianness: if big_endian {
            JxlEndianness::BIG
        } else {
            JxlEndianness::LITTLE
        },
        align,
    };

    // SAFETY: `settings` belongs to `enc` and `pixels` is valid for this call.
    assert_eq!(
        unsafe { eapi::jxl_encoder_add_image_frame(settings, &format, Some(pixels)) },
        JxlEncoderStatus::SUCCESS
    );
    eapi::jxl_encoder_close_input(enc);

    let mut out = Vec::new();
    let mut step = 0usize;
    loop {
        let chunk_len = if step < chunk_schedule.len() {
            chunk_schedule[step]
        } else {
            64 * 1024
        };
        step += 1;
        let mut chunk = vec![0u8; chunk_len];
        let mut next_out = chunk.as_mut_ptr();
        let mut avail_out = chunk.len();
        // SAFETY: `chunk` is live and writable for `avail_out` bytes.
        let status =
            unsafe { eapi::jxl_encoder_process_output(enc, &mut next_out, &mut avail_out) };
        let written = chunk.len() - avail_out;
        out.extend_from_slice(&chunk[..written]);
        if status == JxlEncoderStatus::SUCCESS {
            break;
        }
        assert_eq!(status, JxlEncoderStatus::NEED_MORE_OUTPUT);
    }

    // SAFETY: `raw` came from `jxl_encoder_create`.
    unsafe { eapi::jxl_encoder_destroy(raw) };
    if !runner.is_null() {
        // SAFETY: Encoder is destroyed.
        unsafe { jxl_thread_parallel_runner_destroy(runner) };
    }
    out
}

struct ChunkedInputState<'a> {
    pixels: &'a [u8],
    stride: usize,
    bytes_per_pixel: usize,
    format: JxlPixelFormat,
}

struct OwnedTile {
    data: Vec<u8>,
}

struct ChunkedTileTracker<'a> {
    state: ChunkedInputState<'a>,
    live: Mutex<Vec<OwnedTile>>,
}

unsafe extern "C" fn cb_get_format_tracked(opaque: *mut c_void, format: *mut JxlPixelFormat) {
    // SAFETY: `opaque` points to `ChunkedTileTracker`.
    let tracker = unsafe { &*opaque.cast::<ChunkedTileTracker<'_>>() };
    // SAFETY: `format` is valid for writes.
    unsafe { *format = tracker.state.format };
}

unsafe extern "C" fn cb_get_data_tracked(
    opaque: *mut c_void,
    xpos: usize,
    ypos: usize,
    xsize: usize,
    ysize: usize,
    row_offset: *mut usize,
) -> *const c_void {
    // SAFETY: `opaque` points to `ChunkedTileTracker`.
    let tracker = unsafe { &*opaque.cast::<ChunkedTileTracker<'_>>() };
    let row_bytes = xsize * tracker.state.bytes_per_pixel;
    let mut data = vec![0u8; row_bytes * ysize];
    for y in 0..ysize {
        let src = (ypos + y) * tracker.state.stride + xpos * tracker.state.bytes_per_pixel;
        data[y * row_bytes..(y + 1) * row_bytes]
            .copy_from_slice(&tracker.state.pixels[src..src + row_bytes]);
    }
    let ptr = data.as_ptr().cast::<c_void>();
    tracker.live.lock().unwrap().push(OwnedTile { data });
    // SAFETY: `row_offset` is valid for writes.
    unsafe { *row_offset = row_bytes };
    ptr
}

unsafe extern "C" fn cb_release_data_tracked(opaque: *mut c_void, buf: *const c_void) {
    if buf.is_null() {
        return;
    }
    // SAFETY: `opaque` points to `ChunkedTileTracker`.
    let tracker = unsafe { &*opaque.cast::<ChunkedTileTracker<'_>>() };
    let mut live = tracker.live.lock().unwrap();
    let idx = live
        .iter()
        .position(|tile| tile.data.as_ptr().cast::<c_void>() == buf)
        .expect("released buffer must be live");
    live.swap_remove(idx);
}

struct OutputProcessorState {
    data: Vec<u8>,
    pos: usize,
    finalized: usize,
    max_chunk: usize,
    scratch: Vec<u8>,
}

unsafe extern "C" fn op_get_buffer(opaque: *mut c_void, size: *mut usize) -> *mut c_void {
    // SAFETY: `opaque` points to `OutputProcessorState`.
    let st = unsafe { &mut *opaque.cast::<OutputProcessorState>() };
    // SAFETY: `size` is valid.
    let req = unsafe { *size };
    let grant = req.min(st.max_chunk).max(32);
    st.scratch.resize(grant, 0);
    // SAFETY: `size` is valid.
    unsafe { *size = grant };
    st.scratch.as_mut_ptr().cast()
}

unsafe extern "C" fn op_release_buffer(opaque: *mut c_void, written_bytes: usize) {
    // SAFETY: `opaque` points to `OutputProcessorState`.
    let st = unsafe { &mut *opaque.cast::<OutputProcessorState>() };
    let end = st.pos + written_bytes;
    if end > st.data.len() {
        st.data.resize(end, 0);
    }
    st.data[st.pos..end].copy_from_slice(&st.scratch[..written_bytes]);
    st.pos = end;
}

unsafe extern "C" fn op_seek(opaque: *mut c_void, position: u64) {
    // SAFETY: `opaque` points to `OutputProcessorState`.
    let st = unsafe { &mut *opaque.cast::<OutputProcessorState>() };
    st.pos = position as usize;
}

unsafe extern "C" fn op_set_finalized(opaque: *mut c_void, finalized_position: u64) {
    // SAFETY: `opaque` points to `OutputProcessorState`.
    let st = unsafe { &mut *opaque.cast::<OutputProcessorState>() };
    st.finalized = finalized_position as usize;
}

#[allow(clippy::too_many_arguments)]
fn encode_chunked_mode(
    width: usize,
    height: usize,
    channels: usize,
    bits: u32,
    big_endian: bool,
    pixels: &[u8],
    stride: usize,
    use_output_processor: bool,
    seekable: bool,
    max_chunk: usize,
    workers: usize,
) -> Vec<u8> {
    // SAFETY: Null memory manager selects default allocator.
    let raw = unsafe { eapi::jxl_encoder_create(ptr::null()) };
    assert!(!raw.is_null());
    // SAFETY: `raw` is live and uniquely owned until destroyed below.
    let enc = unsafe { &mut *raw };

    let runner = if workers > 0 {
        // SAFETY: Null memory manager selects default allocator.
        let r = unsafe { jxl_thread_parallel_runner_create(ptr::null(), workers) };
        assert!(!r.is_null());
        // SAFETY: Runner outlives encoder.
        assert_eq!(
            unsafe {
                eapi::jxl_encoder_set_parallel_runner(enc, Some(jxl_thread_parallel_runner), r)
            },
            JxlEncoderStatus::SUCCESS
        );
        r
    } else {
        ptr::null_mut()
    };

    if bits > 12 {
        assert_eq!(
            eapi::jxl_encoder_set_codestream_level(enc, 10),
            JxlEncoderStatus::SUCCESS
        );
    }

    let mut op_state = Box::new(OutputProcessorState {
        data: Vec::new(),
        pos: 0,
        finalized: 0,
        max_chunk,
        scratch: Vec::new(),
    });
    if use_output_processor {
        let processor = JxlEncoderOutputProcessor {
            opaque: (&mut *op_state as *mut OutputProcessorState).cast(),
            get_buffer: Some(op_get_buffer),
            release_buffer: Some(op_release_buffer),
            seek: if seekable { Some(op_seek) } else { None },
            set_finalized_position: Some(op_set_finalized),
        };
        // SAFETY: `op_state` outlives `enc`.
        assert_eq!(
            unsafe { eapi::jxl_encoder_set_output_processor(enc, processor) },
            JxlEncoderStatus::SUCCESS
        );
    }

    let mut info = JxlBasicInfo::default();
    eapi::jxl_encoder_init_basic_info(&mut info);
    info.xsize = width as u32;
    info.ysize = height as u32;
    info.bits_per_sample = bits;
    info.uses_original_profile = 1;
    let is_gray = channels <= 2;
    let has_alpha = channels == 2 || channels == 4;
    info.num_color_channels = if is_gray { 1 } else { 3 };
    if has_alpha {
        info.num_extra_channels = 1;
        info.alpha_bits = bits;
    }
    assert_eq!(
        eapi::jxl_encoder_set_basic_info(enc, &info),
        JxlEncoderStatus::SUCCESS
    );

    let mut color = JxlColorEncoding::default();
    eapi::jxl_color_encoding_set_to_srgb(&mut color, i32::from(is_gray));
    assert_eq!(
        eapi::jxl_encoder_set_color_encoding(enc, &color),
        JxlEncoderStatus::SUCCESS
    );

    // SAFETY: Null source selects default frame settings for `enc`.
    let settings = unsafe { eapi::jxl_encoder_frame_settings_create(enc, ptr::null()) };
    assert!(!settings.is_null());
    // SAFETY: `settings` belongs to `enc`.
    unsafe {
        assert_eq!(
            eapi::jxl_encoder_set_frame_lossless(settings, 1),
            JxlEncoderStatus::SUCCESS
        );
        assert_eq!(
            eapi::jxl_encoder_frame_settings_set_option(
                settings,
                JxlEncoderFrameSettingId::EFFORT,
                1,
            ),
            JxlEncoderStatus::SUCCESS
        );
    }

    let bytes_per_sample = if bits > 8 { 2 } else { 1 };
    let tracker = Box::new(ChunkedTileTracker {
        state: ChunkedInputState {
            pixels,
            stride,
            bytes_per_pixel: channels * bytes_per_sample,
            format: JxlPixelFormat {
                num_channels: channels as u32,
                data_type: if bits > 8 {
                    JxlDataType::UINT16
                } else {
                    JxlDataType::UINT8
                },
                endianness: if big_endian {
                    JxlEndianness::BIG
                } else {
                    JxlEndianness::LITTLE
                },
                align: 0,
            },
        },
        live: Mutex::new(Vec::new()),
    });

    let input_source = JxlChunkedFrameInputSource {
        opaque: (&*tracker as *const ChunkedTileTracker<'_>)
            .cast_mut()
            .cast(),
        get_color_channels_pixel_format: Some(cb_get_format_tracked),
        get_color_channel_data_at: Some(cb_get_data_tracked),
        get_extra_channel_pixel_format: None,
        get_extra_channel_data_at: None,
        release_buffer: Some(cb_release_data_tracked),
    };

    // SAFETY: `settings` belongs to `enc`; `tracker` stays live until after encoding.
    assert_eq!(
        unsafe { eapi::jxl_encoder_add_chunked_frame(settings, 1, input_source) },
        JxlEncoderStatus::SUCCESS
    );

    let out = if use_output_processor {
        assert_eq!(op_state.finalized, op_state.data.len());
        op_state.data.clone()
    } else {
        eapi::jxl_encoder_close_input(enc);
        let mut out = Vec::new();
        loop {
            let mut chunk = vec![0u8; 4096];
            let mut next_out = chunk.as_mut_ptr();
            let mut avail_out = chunk.len();
            // SAFETY: `chunk` is live and writable.
            let status =
                unsafe { eapi::jxl_encoder_process_output(enc, &mut next_out, &mut avail_out) };
            let written = chunk.len() - avail_out;
            out.extend_from_slice(&chunk[..written]);
            if status == JxlEncoderStatus::SUCCESS {
                break;
            }
            assert_eq!(status, JxlEncoderStatus::NEED_MORE_OUTPUT);
        }
        out
    };

    assert!(
        tracker.live.lock().unwrap().is_empty(),
        "every chunked tile buffer must be released"
    );

    // SAFETY: `raw` came from `jxl_encoder_create`.
    unsafe { eapi::jxl_encoder_destroy(raw) };
    if !runner.is_null() {
        // SAFETY: Encoder is destroyed.
        unsafe { jxl_thread_parallel_runner_destroy(runner) };
    }
    out
}

fn verify_roundtrip_both_modes(
    width: usize,
    height: usize,
    channels: usize,
    bits: u32,
    big_endian: bool,
    align: usize,
    kind: ContentKind,
) {
    let (pixels, stride) = generate_pixels(width, height, channels, bits, big_endian, align, kind);
    let expected = unpack_to_u16(&pixels, width, height, channels, bits, big_endian, stride);
    let schedule = [1, 7, 31, 32, 64, 128];

    for simd in [false, true] {
        let encoded = with_encoder_mode(simd, || {
            encode_buffer_mode(
                width, height, channels, bits, big_endian, align, &pixels, false, None, &schedule,
                0,
            )
        });
        let (dw, dh, decoded) = decode_jxl_to_u16(&encoded, channels as u32, bits);
        assert_eq!(
            (dw as usize, dh as usize),
            (width, height),
            "dims mismatch (simd={simd}, {width}x{height}, ch={channels}, bits={bits})"
        );
        assert_eq!(
            decoded, expected,
            "pixel mismatch (simd={simd}, {width}x{height}, ch={channels}, bits={bits}, be={big_endian}, align={align})"
        );
    }
}

#[test]
fn fast_lossless_8bit_and_16bit_all_channel_layouts() {
    for channels in [1usize, 2, 3, 4] {
        for &(bits, big_endian) in &[(8u32, false), (16, false), (16, true)] {
            for &(w, h) in &[
                (1, 1),
                (1, 17),
                (17, 1),
                (7, 9),
                (15, 16),
                (16, 17),
                (31, 33),
            ] {
                verify_roundtrip_both_modes(
                    w,
                    h,
                    channels,
                    bits,
                    big_endian,
                    if w == 15 { 3 } else { 0 },
                    ContentKind::GradientNoise,
                );
            }
        }
    }
}

#[test]
fn fast_lossless_custom_bit_depths_cover_all_depth_classes() {
    // UpTo8 (8), From9To13 (10, 12), Exactly14 (14), MoreThan14 (15, 16).
    for bits in [8u32, 10, 12, 14, 15, 16] {
        for channels in [1usize, 3, 4] {
            verify_roundtrip_both_modes(
                37,
                29,
                channels,
                bits,
                bits == 14 || bits == 15,
                16,
                ContentKind::GradientNoise,
            );
        }
    }
}

#[test]
fn fast_lossless_palette_rle_and_zero_content() {
    for channels in [1usize, 2, 3, 4] {
        for kind in [
            ContentKind::Zero,
            ContentKind::FewColors,
            ContentKind::LargePalette300,
            ContentKind::LongRle,
        ] {
            verify_roundtrip_both_modes(45, 39, channels, 8, false, 0, kind);
        }
    }
    // Multi-group palette (>256x256).
    verify_roundtrip_both_modes(263, 259, 4, 8, false, 0, ContentKind::FewColors);
    verify_roundtrip_both_modes(263, 259, 3, 8, false, 0, ContentKind::LargePalette300);
}

#[test]
fn fast_lossless_multi_group_and_odd_sizes() {
    for &(w, h) in &[(255, 257), (256, 256), (257, 259), (513, 300)] {
        for &(channels, bits) in &[(1usize, 8u32), (3, 8), (4, 8), (3, 16), (4, 16)] {
            verify_roundtrip_both_modes(w, h, channels, bits, false, 0, ContentKind::GradientNoise);
        }
    }
}

#[test]
fn fast_lossless_chunked_and_output_processor_modes() {
    for &(w, h, channels, bits) in &[
        (33usize, 29usize, 3usize, 8u32),
        (33, 29, 4, 16),
        (257, 259, 3, 8),
        (257, 259, 4, 8),
        (261, 263, 1, 16),
    ] {
        let (pixels, stride) =
            generate_pixels(w, h, channels, bits, false, 0, ContentKind::GradientNoise);
        let expected = unpack_to_u16(&pixels, w, h, channels, bits, false, stride);

        for simd in [false, true] {
            for &(use_op, seekable, max_chunk) in &[
                (false, false, 0usize),
                (true, false, 64),
                (true, true, 64),
                (true, true, 1 << 16),
            ] {
                let encoded = with_encoder_mode(simd, || {
                    encode_chunked_mode(
                        w, h, channels, bits, false, &pixels, stride, use_op, seekable, max_chunk,
                        0,
                    )
                });
                let (dw, dh, decoded) = decode_jxl_to_u16(&encoded, channels as u32, bits);
                assert_eq!((dw as usize, dh as usize), (w, h));
                assert_eq!(
                    decoded, expected,
                    "chunked mismatch (simd={simd}, op={use_op}, seek={seekable}, {w}x{h})"
                );
            }
        }
    }
}

#[test]
fn fast_lossless_container_and_metadata_boxes() {
    let (w, h, channels, bits) = (37, 29, 4, 8);
    let (pixels, stride) =
        generate_pixels(w, h, channels, bits, false, 0, ContentKind::GradientNoise);
    let expected = unpack_to_u16(&pixels, w, h, channels, bits, false, stride);
    let exif = b"\0\0\0\0Exif\0\0test-payload";

    for simd in [false, true] {
        let encoded = with_encoder_mode(simd, || {
            encode_buffer_mode(
                w,
                h,
                channels,
                bits,
                false,
                0,
                &pixels,
                true,
                Some(exif),
                &[1, 5, 19, 64],
                0,
            )
        });
        assert_eq!(&encoded[..12], b"\x00\x00\x00\x0CJXL \x0D\x0A\x87\x0A");
        let (dw, dh, decoded) = decode_jxl_to_u16(&encoded, channels as u32, bits);
        assert_eq!((dw as usize, dh as usize), (w, h));
        assert_eq!(decoded, expected);
    }
}

#[test]
fn fast_lossless_parallel_runner_determinism() {
    let (w, h, channels, bits) = (520, 520, 4, 8);
    let (pixels, stride) =
        generate_pixels(w, h, channels, bits, false, 0, ContentKind::GradientNoise);
    let expected = unpack_to_u16(&pixels, w, h, channels, bits, false, stride);

    for simd in [false, true] {
        let serial = with_encoder_mode(simd, || {
            encode_buffer_mode(
                w,
                h,
                channels,
                bits,
                false,
                0,
                &pixels,
                false,
                None,
                &[64 * 1024],
                0,
            )
        });
        let serial_streaming = with_encoder_mode(simd, || {
            encode_chunked_mode(
                w, h, channels, bits, false, &pixels, stride, true, true, 4096, 0,
            )
        });
        for workers in [1usize, 2, 4, 8] {
            let parallel = with_encoder_mode(simd, || {
                encode_buffer_mode(
                    w,
                    h,
                    channels,
                    bits,
                    false,
                    0,
                    &pixels,
                    false,
                    None,
                    &[64 * 1024],
                    workers,
                )
            });
            assert_eq!(
                parallel, serial,
                "buffer mode must be deterministic across {workers} threads (simd={simd})"
            );
            let parallel_streaming = with_encoder_mode(simd, || {
                encode_chunked_mode(
                    w, h, channels, bits, false, &pixels, stride, true, true, 4096, workers,
                )
            });
            assert_eq!(
                parallel_streaming, serial_streaming,
                "streaming mode must be deterministic across {workers} threads (simd={simd})"
            );
        }
        let (dw, dh, decoded) = decode_jxl_to_u16(&serial, channels as u32, bits);
        assert_eq!((dw as usize, dh as usize), (w, h));
        assert_eq!(decoded, expected);
    }
}
