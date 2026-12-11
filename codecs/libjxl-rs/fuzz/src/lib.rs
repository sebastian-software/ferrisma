// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! The driver of the `djxl` fuzz target: upstream's `tools/djxl_fuzzer.cc`
//! (with `tools/tracking_memory_manager.cc`) at the pinned revision, over the
//! port's decoder API (`jxl::jxl::decode`).
//!
//! The input is a JPEG XL file followed by four flag bytes, as upstream's: the
//! flags choose the output format (channels, data type, endianness,
//! alignment), streaming input in random chunks with one flush, the image-out
//! callback instead of a buffer, keeping the orientation, coalescing, JPEG
//! reconstruction or pixels, decompressed boxes, and the decoder's dispatch
//! target. Every event the decoder emits is answered as upstream answers it,
//! including the preview, extra-channel, JPEG and box buffers.
//!
//! Limits are upstream's: frames and previews above 2^21 pixels and more than
//! five times that in all are skipped, and every allocation the decoder and
//! the thread runner make through the memory manager is capped at 1 GiB in
//! use and 5 GiB in total. After each input the tracker must have seen every
//! allocation freed. Decoding stops at the first error. A panic (overflow
//! checks are on), a crash, a timeout, a failed check of upstream's or a
//! sanitizer report is a finding.
//!
//! Deviations, none of which changes what reaches the decoder:
//!
//! - upstream's `std::mt19937` with its exponential and uniform
//!   distributions becomes a small xorshift generator with the same
//!   distributions, so chunk sizes and the extra channel picked differ for
//!   the same flags;
//! - `Consume`, which folds output bytes into a global so the compiler keeps
//!   them, becomes `std::hint::black_box`; it no longer reads struct padding;
//! - Highway's target list becomes the port's two decoder selections, the
//!   detected SIMD target and the scalar path
//!   (`set_decoder_simd_for_test`, port ADR 0004);
//! - `abort()` and `__builtin_trap()` become panics, which libFuzzer reports
//!   the same way.

use jxl::jxl::codestream_header::{JxlBasicInfo, JxlExtraChannelInfo, JxlFrameHeader};
use jxl::jxl::decode::{self as api, JxlColorProfileTarget, JxlDecoder, JxlDecoderStatus as St};
use jxl::jxl::hwy::{Target, set_decoder_simd_for_test};
use jxl::jxl::memory_manager::JxlMemoryManager;
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
use jxl::threads::thread_parallel_runner::{
    jxl_thread_parallel_runner, jxl_thread_parallel_runner_create,
    jxl_thread_parallel_runner_create_lazy, jxl_thread_parallel_runner_default_num_worker_threads,
    jxl_thread_parallel_runner_destroy,
};
use std::alloc::{Layout, alloc, dealloc};
use std::collections::HashMap;
use std::ffi::c_void;
use std::hint::black_box;
use std::ptr::{self, NonNull};
use std::sync::Mutex;

/// `kStreamingTargetNumberOfChunks`.
const STREAMING_TARGET_NUMBER_OF_CHUNKS: f64 = 128.0;

/// `kGiB`.
const GIB: u64 = 1 << 30;

/// Upstream's per-frame pixel limit, `1 << 21`.
pub const MAX_PIXELS: usize = 1 << 21;

/// Upstream's limit on the pixels of all frames together.
pub const MAX_TOTAL_PIXELS: usize = 5 * MAX_PIXELS;

/// The options of one decode, upstream's `FuzzSpec`.
#[derive(Clone, Copy, Debug)]
pub struct FuzzSpec {
    pub output_type: JxlDataType,
    pub output_endianness: JxlEndianness,
    pub output_align: usize,
    pub get_alpha: bool,
    pub get_grayscale: bool,
    pub use_streaming: bool,
    /// Decode to pixels even if the file is JPEG-reconstructible.
    pub jpeg_to_pixels: bool,
    /// Use the image-out callback instead of an output buffer.
    pub use_callback: bool,
    pub keep_orientation: bool,
    pub decode_boxes: bool,
    pub coalescing: bool,
    /// Use Ferrisma's lazy parallel runner (`jxl_thread_parallel_runner_create_lazy`
    /// and `jxl_decoder_set_lazy_thread_parallel_runner`, issue #499) instead of the
    /// eager upstream runner.
    pub use_lazy_runner: bool,
    /// Varies chunk sizes and the extra channel requested.
    pub random_seed: u32,
}

/// The input split into the file and its decoder options, as
/// `DoTestOneInput` reads them; `None` for fewer than four bytes. The second
/// value selects the scalar path instead of the detected SIMD target.
pub fn parse(data: &[u8]) -> Option<(&[u8], FuzzSpec, bool)> {
    let size = data.len().checked_sub(4)?;
    let (jxl, tail) = data.split_at(size);
    let mut flags = u32::from_ne_bytes(tail.try_into().ok()?);
    let random_seed = flags ^ size as u32;
    let mut used_flag_bits = 0;
    let mut get_flag = |max_value: u32| -> u32 {
        let mut limit: u64 = 1;
        while limit <= u64::from(max_value) {
            limit <<= 1;
            used_flag_bits += 1;
            assert!(used_flag_bits <= 32, "more than 32 flag bits");
        }
        let result = (u64::from(flags) % limit) as u32;
        flags = (u64::from(flags) / limit) as u32;
        result % (max_value + 1)
    };
    let mut get_bool_flag = || get_flag(1) != 0;
    let get_alpha = get_bool_flag();
    let get_grayscale = get_bool_flag();
    let use_streaming = get_bool_flag();
    let jpeg_to_pixels = get_bool_flag();
    let use_callback = get_bool_flag();
    let keep_orientation = get_bool_flag();
    let coalescing = get_bool_flag();
    let output_type = JxlDataType(get_flag(JxlDataType::FLOAT16.0));
    let output_endianness = JxlEndianness(get_flag(JxlEndianness::BIG.0));
    let output_align = get_flag(16) as usize;
    let decode_boxes = get_flag(1) != 0;
    let targets = if Target::detect().is_some() { 2 } else { 1 };
    let scalar = get_flag(targets - 1) == targets - 1;
    let use_lazy_runner = get_flag(1) != 0;
    let spec = FuzzSpec {
        output_type,
        output_endianness,
        output_align,
        get_alpha,
        get_grayscale,
        use_streaming,
        jpeg_to_pixels,
        use_callback,
        keep_orientation,
        decode_boxes,
        coalescing,
        use_lazy_runner,
        random_seed,
    };
    Some((jxl, spec, scalar))
}

/// `DoTestOneInput`: decodes the input as its flags say, then checks that
/// every tracked allocation was freed. Returns whether the decode finished.
pub fn fuzz(data: &[u8]) -> bool {
    let Some((jxl, spec, scalar)) = parse(data) else {
        return false;
    };
    let tracker = Box::new(TrackingMemoryManager::new(GIB, 5 * GIB));
    let memory_manager = tracker.get();
    set_decoder_simd_for_test(Some(!scalar));
    let mut out = Output::default();
    let finished = decode_jpeg_xl(
        jxl,
        &memory_manager,
        MAX_PIXELS,
        MAX_TOTAL_PIXELS,
        &spec,
        &mut out,
    );
    set_decoder_simd_for_test(None);
    assert!(tracker.reset(), "the decoder did not free every allocation");
    black_box(&out);
    finished
}

/// What `DecodeJpegXl` leaves to its caller.
#[derive(Debug, Default)]
pub struct Output {
    pub pixels: Vec<u8>,
    pub jpeg: Vec<u8>,
    pub xsize: usize,
    pub ysize: usize,
    pub icc_profile: Vec<u8>,
}

/// Upstream's `TrackingMemoryManager`: counts the bytes in use and in total,
/// fails allocations above the caps, and remembers every live block.
pub struct TrackingMemoryManager {
    cap: u64,
    total_cap: u64,
    state: Mutex<TrackingState>,
}

#[derive(Default)]
struct TrackingState {
    allocations: HashMap<usize, usize>,
    bytes_in_use: u64,
    num_allocations: u64,
    total_bytes_allocated: u64,
}

/// The inner allocator's alignment, that of `malloc` on the 64-bit targets.
const ALIGNMENT: usize = 16;

impl TrackingMemoryManager {
    pub fn new(cap: u64, total_cap: u64) -> Self {
        Self {
            cap,
            total_cap,
            state: Mutex::new(TrackingState::default()),
        }
    }

    /// `get()`: the manager to hand to the decoder and the runner. `self`
    /// must stay at its address while they use it.
    pub fn get(&self) -> JxlMemoryManager {
        JxlMemoryManager {
            opaque: ptr::from_ref(self).cast_mut().cast(),
            alloc: Some(tracking_alloc),
            free: Some(tracking_free),
        }
    }

    /// `Reset()`: false if any allocation is still live.
    pub fn reset(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.num_allocations != 0 || !state.allocations.is_empty() || state.bytes_in_use != 0 {
            return false;
        }
        state.total_bytes_allocated = 0;
        true
    }
}

fn layout(size: usize) -> Layout {
    Layout::from_size_align(size.max(1), ALIGNMENT).expect("checked against the caps")
}

/// `TrackingMemoryManager::Alloc`.
unsafe extern "C" fn tracking_alloc(opaque: *mut c_void, size: usize) -> *mut c_void {
    assert!(!opaque.is_null(), "Internal logic error");
    // SAFETY: `get` set `opaque` to a manager that outlives the decoder.
    let this = unsafe { &*opaque.cast::<TrackingMemoryManager>() };
    let mut state = this.state.lock().unwrap();
    let size64 = size as u64;
    let new_total = state.total_bytes_allocated.wrapping_add(size64);
    if new_total < size64 || (this.total_cap != 0 && new_total > this.total_cap) {
        // Brittle "OOM": even freeing memory will not undo it.
        state.total_bytes_allocated = this.total_cap;
        return ptr::null_mut();
    }
    let new_bytes_in_use = state.bytes_in_use.wrapping_add(size64);
    if new_bytes_in_use < size64 || (this.cap != 0 && new_bytes_in_use > this.cap) {
        // Soft "OOM".
        return ptr::null_mut();
    }
    if size > isize::MAX as usize - ALIGNMENT {
        return ptr::null_mut();
    }
    // SAFETY: The layout has a nonzero size.
    let Some(block) = NonNull::new(unsafe { alloc(layout(size)) }) else {
        // Hard "OOM".
        return ptr::null_mut();
    };
    state.num_allocations += 1;
    state.bytes_in_use = new_bytes_in_use;
    state.total_bytes_allocated = new_total;
    state.allocations.insert(block.as_ptr() as usize, size);
    block.as_ptr().cast()
}

/// `TrackingMemoryManager::Free`.
unsafe extern "C" fn tracking_free(opaque: *mut c_void, address: *mut c_void) {
    assert!(!opaque.is_null(), "Internal logic error");
    if address.is_null() {
        return;
    }
    // SAFETY: As in `tracking_alloc`.
    let this = unsafe { &*opaque.cast::<TrackingMemoryManager>() };
    let mut state = this.state.lock().unwrap();
    let size = state
        .allocations
        .remove(&(address as usize))
        .expect("Internal logic error: freeing a block this manager did not allocate");
    state.num_allocations -= 1;
    state.bytes_in_use -= size as u64;
    // SAFETY: `tracking_alloc` returned this block with this layout, and the
    // map entry removed above shows it was not freed before.
    unsafe { dealloc(address.cast(), layout(size)) };
}

/// The generator standing in for `std::mt19937` (xorshift64*).
struct Rng(u64);

impl Rng {
    fn new(seed: u32) -> Self {
        // SplitMix64 of the seed, so that no seed gives the all-zero state.
        let mut z = u64::from(seed).wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Self((z ^ (z >> 31)) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// `std::exponential_distribution<>(lambda)`.
    fn exponential(&mut self, lambda: f64) -> f64 {
        let unit = (self.next() >> 11) as f64 / (1u64 << 53) as f64;
        -(1.0 - unit).ln() / lambda
    }

    /// `std::uniform_int_distribution<>(0, max)`.
    fn uniform(&mut self, max: u32) -> u32 {
        (self.next() % (u64::from(max) + 1)) as u32
    }
}

/// One row of the callback's record.
#[derive(Default)]
struct CalledRow {
    /// The prefix sum up to `i` counts the callbacks that covered pixel `i`.
    delta: Vec<i32>,
    /// Uses the pixel values.
    value: u32,
}

/// `DecodeCallbackData`.
#[derive(Default)]
struct DecodeCallbackData {
    xsize: usize,
    ysize: usize,
    /// Upstream's `called_rows` with its per-row mutex.
    called_rows: Vec<Mutex<CalledRow>>,
}

/// The `decode_callback` lambda.
unsafe extern "C" fn decode_callback(
    opaque: *mut c_void,
    x: usize,
    y: usize,
    num_pixels: usize,
    pixels: *const c_void,
) {
    // SAFETY: The decoder passes back the `DecodeCallbackData` it was given,
    // which outlives the decoder; callbacks only lock its rows.
    let data = unsafe { &*opaque.cast::<DecodeCallbackData>() };
    assert!(num_pixels <= data.xsize);
    assert!(x + num_pixels <= data.xsize);
    assert!(y < data.ysize);
    assert!(num_pixels == 0 || !pixels.is_null());
    let mut called_row = data.called_rows[y].lock().unwrap();
    called_row.delta[x] += 1;
    called_row.delta[x + num_pixels] -= 1;
    // SAFETY: The decoder passes `num_pixels` readable pixels; upstream reads
    // the first byte whatever `num_pixels` is.
    let first = unsafe { *pixels.cast::<u8>() };
    called_row.value = called_row.value.wrapping_add(u32::from(first));
}

/// Owns a decoder from `jxl_decoder_create`.
struct Decoder(NonNull<JxlDecoder>);

impl Decoder {
    fn get(&mut self) -> &mut JxlDecoder {
        // SAFETY: The decoder is live and only reached through this owner.
        unsafe { self.0.as_mut() }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: Created by `jxl_decoder_create` and destroyed once.
        unsafe { api::jxl_decoder_destroy(self.0.as_ptr()) };
    }
}

/// Owns a runner from `jxl_thread_parallel_runner_create`.
struct Runner(NonNull<c_void>);

impl Drop for Runner {
    fn drop(&mut self) {
        // SAFETY: Created by `jxl_thread_parallel_runner_create`; the decoder
        // that used it is destroyed first (it is declared later).
        unsafe { jxl_thread_parallel_runner_destroy(self.0.as_ptr()) };
    }
}

/// Upstream's `Check` on a status the decoder must accept.
#[track_caller]
fn expect_success(status: St) {
    assert!(status == St::SUCCESS, "unexpected status {status:?}");
}

/// `DecodeJpegXl`: true when the decoder reported success.
#[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
pub fn decode_jpeg_xl(
    data: &[u8],
    memory_manager: &JxlMemoryManager,
    max_pixels: usize,
    max_total_pixels: usize,
    spec: &FuzzSpec,
    out: &mut Output,
) -> bool {
    let size = data.len();
    let mut total_pixels: usize = 0;
    let mut retry_pixel_tax: usize = 0;
    // Multi-threaded parallel runner (eager or Ferrisma's lazy runner, issue #499).
    // Limit to max 2 threads since the fuzzer itself is already multithreaded.
    let num_threads = jxl_thread_parallel_runner_default_num_worker_threads().min(2);
    let raw_runner = if spec.use_lazy_runner {
        // SAFETY: The manager's opaque outlives the runner (`fuzz`).
        unsafe { jxl_thread_parallel_runner_create_lazy(memory_manager, num_threads) }.ok()
    } else {
        // SAFETY: The manager's opaque outlives the runner (`fuzz`).
        Some(unsafe { jxl_thread_parallel_runner_create(memory_manager, num_threads) })
    };
    let Some(runner) = raw_runner.and_then(NonNull::new) else {
        return false;
    };
    let runner = Runner(runner);

    let mut mt = Rng::new(spec.random_seed);

    // Every buffer the decoder may hold a pointer to is declared before it,
    // so that it outlives the decoder.
    let mut preview_pixels: Vec<u8> = Vec::new();
    let mut extra_channel_pixels: Vec<u8> = Vec::new();
    let mut decode_callback_data = DecodeCallbackData::default();
    let mut box_buffer: Vec<u8> = Vec::new();

    // SAFETY: As for the runner.
    let Some(dec) = NonNull::new(unsafe { api::jxl_decoder_create(memory_manager) }) else {
        return false;
    };
    let mut dec = Decoder(dec);
    let events = St::BASIC_INFO.0
        | St::COLOR_ENCODING.0
        | St::PREVIEW_IMAGE.0
        | St::FRAME.0
        | St::FULL_IMAGE.0
        | St::JPEG_RECONSTRUCTION.0
        | St::BOX.0;
    if api::jxl_decoder_subscribe_events(dec.get(), events as i32) != St::SUCCESS {
        return false;
    }
    let runner_status = if spec.use_lazy_runner {
        // SAFETY: The runner was created by `jxl_thread_parallel_runner_create_lazy`
        // and stays live until after the decoder is destroyed.
        unsafe { api::jxl_decoder_set_lazy_thread_parallel_runner(dec.get(), runner.0.as_ptr()) }
    } else {
        // SAFETY: The runner is live until after the decoder is destroyed.
        unsafe {
            api::jxl_decoder_set_parallel_runner(
                dec.get(),
                Some(jxl_thread_parallel_runner),
                runner.0.as_ptr(),
            )
        }
    };
    if runner_status != St::SUCCESS {
        return false;
    }
    expect_success(api::jxl_decoder_set_keep_orientation(
        dec.get(),
        i32::from(spec.keep_orientation),
    ));
    expect_success(api::jxl_decoder_set_coalescing(
        dec.get(),
        i32::from(spec.coalescing),
    ));
    let mut info = JxlBasicInfo::zeroed();
    let channels = if spec.get_grayscale { 1 } else { 3 } + u32::from(spec.get_alpha);
    let format = JxlPixelFormat {
        num_channels: channels,
        data_type: spec.output_type,
        endianness: spec.output_endianness,
        align: spec.output_align,
    };

    // The part of `data` not yet released by the decoder.
    let mut offset = 0usize;
    if !spec.use_streaming {
        // Set all input at once.
        // SAFETY: `data` outlives the decoder.
        unsafe { api::jxl_decoder_set_input(dec.get(), data.as_ptr(), size) };
        api::jxl_decoder_close_input(dec.get());
    }

    let mut seen_basic_info = false;
    let mut seen_color_encoding = false;
    let mut seen_preview = false;
    let mut seen_need_image_out = false;
    let mut seen_full_image = false;
    let mut seen_frame = false;
    let mut num_frames: u32 = 0;
    let mut seen_jpeg_reconstruction = false;
    let mut seen_jpeg_need_more_output = false;
    // If streaming and seen around half the input, test flushing.
    let mut tested_flush = false;

    // Size made available for the streaming input, emulating a subset of
    // the full input size.
    let mut streaming_size: usize = 0;
    let mut leftover = size;
    let mut want_preview = false;

    if spec.decode_boxes {
        // Error ignored: the fuzzer can still run if it does not
        // brotli-decompress brob boxes.
        let _ = api::jxl_decoder_set_decompress_boxes(dec.get(), 1);
    }

    loop {
        // SAFETY: Every buffer set on the decoder is live and unmoved.
        let status = unsafe { api::jxl_decoder_process_input(dec.get()) };
        if status == St::ERROR {
            return false;
        } else if status == St::NEED_MORE_INPUT {
            if !spec.use_streaming {
                return false;
            }
            if total_pixels > max_total_pixels {
                return false;
            }
            total_pixels += retry_pixel_tax;
            let remaining = api::jxl_decoder_release_input(dec.get());
            // Move any remaining bytes to the front if necessary.
            let used = streaming_size - remaining;
            offset += used;
            leftover -= used;
            streaming_size -= used;
            let fraction = mt.exponential(STREAMING_TARGET_NUMBER_OF_CHUNKS).min(1.0);
            let chunk_size = ((size as f64 * fraction) as usize).max(1);
            let add_size = chunk_size.min(leftover - streaming_size);
            if add_size == 0 {
                // End of the streaming data reached.
                return false;
            }
            streaming_size += add_size;
            // SAFETY: `data[offset..offset + streaming_size]` is in bounds and
            // outlives the decoder.
            if unsafe {
                api::jxl_decoder_set_input(dec.get(), data[offset..].as_ptr(), streaming_size)
            } != St::SUCCESS
            {
                return false;
            }
            if leftover == streaming_size {
                // All possible input bytes given.
                api::jxl_decoder_close_input(dec.get());
            }
            if !tested_flush && seen_frame {
                // Test flush max once to avoid too slow fuzzer run.
                tested_flush = true;
                // SAFETY: As for `process_input`.
                unsafe { api::jxl_decoder_flush_image(dec.get()) };
            }
        } else if status == St::JPEG_NEED_MORE_OUTPUT {
            assert!(!want_preview, "expected preview before frame");
            assert!(!spec.jpeg_to_pixels);
            assert!(seen_jpeg_reconstruction);
            seen_jpeg_need_more_output = true;
            let used_jpeg_output = out.jpeg.len() - api::jxl_decoder_release_jpeg_buffer(dec.get());
            let new_len = (out.jpeg.len() * 2).max(4096);
            out.jpeg.resize(new_len, 0);
            let jpeg_buffer = out.jpeg[used_jpeg_output..].as_mut_ptr();
            let jpeg_buffer_size = out.jpeg.len() - used_jpeg_output;
            // SAFETY: The buffer is not touched again until it is released.
            if unsafe { api::jxl_decoder_set_jpeg_buffer(dec.get(), jpeg_buffer, jpeg_buffer_size) }
                != St::SUCCESS
            {
                return false;
            }
        } else if status == St::BASIC_INFO {
            assert!(!seen_basic_info, "already seen basic info");
            seen_basic_info = true;

            info = JxlBasicInfo::zeroed();
            if api::jxl_decoder_get_basic_info(dec.get(), Some(&mut info)) != St::SUCCESS {
                return false;
            }
            black_box(&info);

            out.xsize = info.xsize as usize;
            out.ysize = info.ysize as usize;
            let Some(num_pixels) = out.xsize.checked_mul(out.ysize) else {
                return false;
            };
            // Limit max memory of this fuzzer test.
            if num_pixels > max_pixels {
                return false;
            }
            retry_pixel_tax = num_pixels;

            if info.have_preview != 0 {
                want_preview = true;
                let preview_xsize = info.preview.xsize as usize;
                let preview_ysize = info.preview.ysize as usize;
                let Some(preview_num_pixels) = preview_xsize.checked_mul(preview_ysize) else {
                    return false;
                };
                if preview_num_pixels > max_pixels {
                    return false;
                }
            }

            for ec in 0..info.num_extra_channels as usize {
                let mut extra_channel_info = JxlExtraChannelInfo::default();
                expect_success(api::jxl_decoder_get_extra_channel_info(
                    dec.get(),
                    ec,
                    Some(&mut extra_channel_info),
                ));
                black_box(&extra_channel_info);
                let mut ec_name = vec![0u8; extra_channel_info.name_length as usize + 1];
                // SAFETY: The name buffer is writable for its length.
                expect_success(unsafe {
                    api::jxl_decoder_get_extra_channel_name(
                        dec.get(),
                        ec,
                        ec_name.as_mut_ptr(),
                        ec_name.len(),
                    )
                });
                black_box(&ec_name);
            }
        } else if status == St::COLOR_ENCODING {
            assert!(seen_basic_info, "expected basic info first");
            assert!(!seen_color_encoding, "already seen color encoding");
            seen_color_encoding = true;

            // Get the ICC color profile of the pixel data.
            let mut icc_size = 0usize;
            if api::jxl_decoder_get_icc_profile_size(
                dec.get(),
                JxlColorProfileTarget::DATA,
                Some(&mut icc_size),
            ) != St::SUCCESS
            {
                return false;
            }
            out.icc_profile.resize(icc_size, 0);
            // SAFETY: The profile buffer is writable for its length.
            if unsafe {
                api::jxl_decoder_get_color_as_icc_profile(
                    dec.get(),
                    JxlColorProfileTarget::DATA,
                    out.icc_profile.as_mut_ptr(),
                    out.icc_profile.len(),
                )
            } != St::SUCCESS
            {
                return false;
            }
        } else if status == St::NEED_PREVIEW_OUT_BUFFER {
            assert!(!seen_preview);
            assert!(want_preview);
            assert!(seen_color_encoding);
            let mut preview_size = 0usize;
            if api::jxl_decoder_preview_out_buffer_size(
                dec.get(),
                Some(&format),
                Some(&mut preview_size),
            ) != St::SUCCESS
            {
                return false;
            }
            preview_pixels.resize(preview_size, 0);
            // SAFETY: The buffer outlives the decoder and is not resized
            // while the decoder holds it.
            expect_success(unsafe {
                api::jxl_decoder_set_preview_out_buffer(
                    dec.get(),
                    Some(&format),
                    preview_pixels.as_mut_ptr().cast(),
                    preview_pixels.len(),
                )
            });
        } else if status == St::PREVIEW_IMAGE {
            assert!(!seen_preview);
            assert!(want_preview);
            assert!(seen_color_encoding);
            want_preview = false;
            seen_preview = true;
            black_box(&preview_pixels);
        } else if status == St::FRAME || status == St::NEED_IMAGE_OUT_BUFFER {
            assert!(!want_preview, "expected preview before frame");
            assert!(seen_color_encoding, "expected color encoding first");
            if status == St::FRAME {
                assert!(!seen_frame, "already seen JXL_DEC_FRAME");
                seen_frame = true;
                let mut frame_header = JxlFrameHeader::default();
                expect_success(api::jxl_decoder_get_frame_header(
                    dec.get(),
                    Some(&mut frame_header),
                ));
                decode_callback_data.xsize = frame_header.layer_info.xsize as usize;
                decode_callback_data.ysize = frame_header.layer_info.ysize as usize;
                let num_pixels = decode_callback_data.xsize * decode_callback_data.ysize;
                if num_pixels > max_pixels {
                    return false;
                }
                if total_pixels > max_total_pixels {
                    return false;
                }
                total_pixels += num_pixels;
                if !spec.coalescing {
                    decode_callback_data.called_rows.clear();
                }
                decode_callback_data
                    .called_rows
                    .resize_with(decode_callback_data.ysize, Mutex::default);
                for row in &mut decode_callback_data.called_rows {
                    let row = row.get_mut().unwrap();
                    row.delta.clear();
                    row.delta.resize(decode_callback_data.xsize + 1, 0);
                }
                black_box(&frame_header);
                let mut frame_name = vec![0u8; frame_header.name_length as usize + 1];
                // SAFETY: The name buffer is writable for its length.
                expect_success(unsafe {
                    api::jxl_decoder_get_frame_name(
                        dec.get(),
                        frame_name.as_mut_ptr(),
                        frame_name.len(),
                    )
                });
                black_box(&frame_name);
                // When not testing streaming, test that NEED_IMAGE_OUT_BUFFER
                // occurs instead, so do not set the buffer now.
                if !spec.use_streaming {
                    continue;
                }
            }
            if status == St::NEED_IMAGE_OUT_BUFFER {
                assert!(seen_frame, "expected JXL_DEC_FRAME instead");
                assert!(
                    !spec.use_streaming,
                    "already should have set buffer if streaming"
                );
                assert!(!seen_need_image_out, "already seen need image out");
                seen_need_image_out = true;
            }

            if info.num_extra_channels > 0 {
                let ec_index = mt.uniform(info.num_extra_channels);
                // There is also a probability no extra channel is chosen.
                if ec_index < info.num_extra_channels {
                    // Upstream: "TODO(eustas): that looks suspicious to me";
                    // it always requests the last channel.
                    let last_ec_index = info.num_extra_channels - 1;
                    let mut ec_size = 0usize;
                    if api::jxl_decoder_extra_channel_buffer_size(
                        dec.get(),
                        Some(&format),
                        Some(&mut ec_size),
                        last_ec_index,
                    ) != St::SUCCESS
                    {
                        return false;
                    }
                    extra_channel_pixels.resize(ec_size, 0);
                    // SAFETY: As for the preview buffer.
                    if unsafe {
                        api::jxl_decoder_set_extra_channel_buffer(
                            dec.get(),
                            Some(&format),
                            extra_channel_pixels.as_mut_ptr().cast(),
                            ec_size,
                            last_ec_index,
                        )
                    } != St::SUCCESS
                    {
                        return false;
                    }
                }
            }

            if spec.use_callback {
                let opaque = ptr::from_mut(&mut decode_callback_data).cast::<c_void>();
                // SAFETY: The callback data outlives the decoder and is only
                // changed at JXL_DEC_FRAME, between the callback's calls.
                if unsafe {
                    api::jxl_decoder_set_image_out_callback(
                        dec.get(),
                        Some(&format),
                        Some(decode_callback),
                        opaque,
                    )
                } != St::SUCCESS
                {
                    return false;
                }
            } else {
                // Use the pixels output buffer.
                let mut buffer_size = 0usize;
                if api::jxl_decoder_image_out_buffer_size(
                    dec.get(),
                    Some(&format),
                    Some(&mut buffer_size),
                ) != St::SUCCESS
                {
                    return false;
                }
                out.pixels.resize(buffer_size, 0);
                // SAFETY: As for the preview buffer.
                if unsafe {
                    api::jxl_decoder_set_image_out_buffer(
                        dec.get(),
                        Some(&format),
                        out.pixels.as_mut_ptr().cast(),
                        out.pixels.len(),
                    )
                } != St::SUCCESS
                {
                    return false;
                }
            }
        } else if status == St::JPEG_RECONSTRUCTION {
            // Do not check preview precedence here, since this event only
            // declares that JPEG is going to be decoded; when the first byte
            // of JPEG arrives (JPEG_NEED_MORE_OUTPUT) the preview must have
            // been produced already.
            assert!(!seen_jpeg_reconstruction);
            seen_jpeg_reconstruction = true;
            if !spec.jpeg_to_pixels {
                // Make sure a buffer is allocated, but too small to contain a
                // valid JPEG.
                out.jpeg.resize(1, 0);
                // SAFETY: As for the JPEG buffer above.
                if unsafe {
                    api::jxl_decoder_set_jpeg_buffer(
                        dec.get(),
                        out.jpeg.as_mut_ptr(),
                        out.jpeg.len(),
                    )
                } != St::SUCCESS
                {
                    return false;
                }
            }
        } else if status == St::FULL_IMAGE {
            assert!(!want_preview, "expected preview before frame");
            if !spec.jpeg_to_pixels && seen_jpeg_reconstruction {
                assert!(seen_jpeg_need_more_output);
                let unused = api::jxl_decoder_release_jpeg_buffer(dec.get());
                out.jpeg.truncate(out.jpeg.len() - unused);
            } else {
                assert!(
                    seen_need_image_out || seen_frame,
                    "expected need image out or frame first"
                );
            }

            seen_full_image = true; // there may be multiple if animated

            // There may be a next animation frame so expect those again.
            seen_need_image_out = false;
            seen_frame = false;
            num_frames += 1;

            // "Use" all the pixels.
            black_box(&out.pixels);
            black_box(&out.jpeg);

            // Upstream checks the callback's coverage here only while
            // `seen_need_image_out`, which it has just reset; kept as is.
            if seen_need_image_out && spec.use_callback && spec.coalescing {
                check_called_rows(&mut decode_callback_data, 1);
            }
        } else if status == St::SUCCESS {
            assert!(seen_full_image, "expected full image before finishing");
            if seen_need_image_out && spec.use_callback && spec.coalescing {
                check_called_rows(&mut decode_callback_data, num_frames as i32);
            }
            // All decoding successfully finished.
            return true;
        } else if status == St::BOX {
            if spec.decode_boxes {
                if !box_buffer.is_empty() {
                    let remaining = api::jxl_decoder_release_box_buffer(dec.get());
                    let box_size = box_buffer.len() - remaining;
                    if box_size != 0 {
                        black_box(&box_buffer[..box_size]);
                        box_buffer.clear();
                    }
                }
                box_buffer.resize(64, 0);
                // SAFETY: The buffer is not touched again until released.
                unsafe {
                    api::jxl_decoder_set_box_buffer(
                        dec.get(),
                        box_buffer.as_mut_ptr(),
                        box_buffer.len(),
                    )
                };
            }
        } else if status == St::BOX_NEED_MORE_OUTPUT {
            assert!(
                spec.decode_boxes,
                "not expected when not setting output buffer"
            );
            let remaining = api::jxl_decoder_release_box_buffer(dec.get());
            let box_size = box_buffer.len() - remaining;
            box_buffer.resize(box_buffer.len() * 2, 0);
            // SAFETY: As above.
            unsafe {
                api::jxl_decoder_set_box_buffer(
                    dec.get(),
                    box_buffer[box_size..].as_mut_ptr(),
                    box_buffer.len() - box_size,
                )
            };
        } else {
            return false;
        }
    }
}

/// Checks that the callback sent every pixel of every row `frames` times.
fn check_called_rows(data: &mut DecodeCallbackData, frames: i32) {
    let xsize = data.xsize;
    for row in &mut data.called_rows {
        let deltas = &row.get_mut().unwrap().delta;
        assert_eq!(deltas[0], frames);
        assert_eq!(deltas[xsize], -1);
        assert!(deltas[1..xsize].iter().all(|&delta| delta == 0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    // `fuzz` mutates the process-wide `set_decoder_simd_for_test` override,
    // which changes plane row padding (`max_vector_size`). Serialize test
    // invocations so parallel `cargo test` threads never race on that override.
    static DISPATCH_LOCK: Mutex<()> = Mutex::new(());

    fn fuzz_locked(data: &[u8]) -> bool {
        let _guard = DISPATCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        fuzz(data)
    }

    fn data(name: &str) -> Vec<u8> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/data")
            .join(name);
        std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    fn with_flags(file: &[u8], flags: u32) -> Vec<u8> {
        let mut input = file.to_vec();
        input.extend_from_slice(&flags.to_ne_bytes());
        input
    }

    /// Flag words in `parse`'s bit order: alpha, gray, streaming, JPEG to
    /// pixels, callback, keep orientation, coalescing (one bit each), the
    /// data type (3 bits), endianness (2), alignment (5), boxes (1), the
    /// scalar path (1, where SIMD is detected), and the lazy runner (1).
    fn flags(bits: &[(u32, u32)]) -> u32 {
        let mut shift = 0;
        let mut word = 0;
        for &(value, width) in bits {
            word |= value << shift;
            shift += width;
        }
        word
    }

    #[test]
    fn short_inputs_are_skipped() {
        assert!(parse(&[1, 2, 3]).is_none());
        assert!(!fuzz_locked(&[1, 2, 3]));
        assert!(!fuzz_locked(&[0, 0, 0, 0]));
    }

    #[test]
    fn flags_are_read_in_upstream_order() {
        let word = flags(&[
            (1, 1),
            (0, 1),
            (1, 1),
            (0, 1),
            (1, 1),
            (1, 1),
            (1, 1),
            (3, 3),
            (2, 2),
            (16, 5),
            (1, 1),
        ]);
        let input = with_flags(b"abc", word);
        let (file, spec, _) = parse(&input).unwrap();
        assert_eq!(file, b"abc");
        assert!(
            spec.get_alpha && !spec.get_grayscale && spec.use_streaming && !spec.jpeg_to_pixels
        );
        assert!(spec.use_callback && spec.keep_orientation && spec.coalescing && spec.decode_boxes);
        assert_eq!(spec.output_type, JxlDataType::UINT16);
        assert_eq!(spec.output_endianness, JxlEndianness::BIG);
        assert_eq!(spec.output_align, 16);
        assert!(!spec.use_lazy_runner);
        assert_eq!(spec.random_seed, word ^ 3);

        // Verify the lazy-runner bit is parsed after the SIMD/scalar bit.
        let scalar_bits = if Target::detect().is_some() { 1 } else { 0 };
        let lazy_word = flags(&[
            (0, 7),
            (0, 3),
            (0, 2),
            (0, 5),
            (0, 1),
            (0, scalar_bits),
            (1, 1),
        ]);
        let (_, lazy_spec, _) = parse(&with_flags(b"abc", lazy_word)).unwrap();
        assert!(lazy_spec.use_lazy_runner);
    }

    /// A still image, with alpha, through the buffer and the callback, in one
    /// piece and streamed, on both dispatch targets and both eager/lazy runners.
    #[test]
    fn known_images_finish_in_every_mode() {
        let scalar_bits = if Target::detect().is_some() { 1 } else { 0 };
        for name in [
            "vardct-rgb8.jxl",
            "effects_rgb_alpha8.jxl",
            "modular-palette16.jxl",
        ] {
            let file = data(name);
            for streaming in 0..2 {
                for callback in 0..2 {
                    for coalescing in 0..2 {
                        for scalar in 0..2 {
                            for lazy_runner in 0..2 {
                                let word = flags(&[
                                    (1, 1),
                                    (0, 1),
                                    (streaming, 1),
                                    (0, 1),
                                    (callback, 1),
                                    (0, 1),
                                    (coalescing, 1),
                                    (2, 3),
                                    (0, 2),
                                    (0, 5),
                                    (1, 1),
                                    (scalar & scalar_bits, scalar_bits),
                                    (lazy_runner, 1),
                                ]);
                                assert!(
                                    fuzz_locked(&with_flags(&file, word)),
                                    "{name} with flags {word:#x} (lazy={lazy_runner})"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn lazy_runner_decodes_multigroup_image_in_buffer_and_callback_modes() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/fixtures/jxl-lossless/rgb-300x260.jxl");
        let file =
            std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let scalar_bits = if Target::detect().is_some() { 1 } else { 0 };
        for callback in 0..2 {
            // One-shot decodes finish unconditionally under the lazy runner
            // (multi-group 300x260 spawns workers on demand and frees all memory).
            let word = flags(&[
                (0, 1),
                (0, 1),
                (0, 1),
                (0, 1),
                (callback, 1),
                (0, 1),
                (1, 1),
                (0, 3),
                (0, 2),
                (0, 5),
                (0, 1),
                (0, scalar_bits),
                (1, 1),
            ]);
            let (_, spec, _) = parse(&with_flags(&file, word)).unwrap();
            assert!(spec.use_lazy_runner);
            assert!(
                fuzz_locked(&with_flags(&file, word)),
                "rgb-300x260.jxl failed under lazy runner (callback={callback})"
            );

            // Streamed decode with identical random_seed must match eager runner.
            let _guard = DISPATCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let mut eager_spec = spec;
            eager_spec.use_streaming = true;
            eager_spec.use_lazy_runner = false;
            let mut lazy_spec = eager_spec;
            lazy_spec.use_lazy_runner = true;
            let tracker_eager = Box::new(TrackingMemoryManager::new(GIB, 5 * GIB));
            let tracker_lazy = Box::new(TrackingMemoryManager::new(GIB, 5 * GIB));
            let mut out_eager = Output::default();
            let mut out_lazy = Output::default();
            let eager_done = decode_jpeg_xl(
                &file,
                &tracker_eager.get(),
                MAX_PIXELS,
                MAX_TOTAL_PIXELS,
                &eager_spec,
                &mut out_eager,
            );
            let lazy_done = decode_jpeg_xl(
                &file,
                &tracker_lazy.get(),
                MAX_PIXELS,
                MAX_TOTAL_PIXELS,
                &lazy_spec,
                &mut out_lazy,
            );
            assert!(tracker_eager.reset());
            assert!(tracker_lazy.reset());
            assert_eq!(lazy_done, eager_done);
            assert_eq!(out_lazy.pixels, out_eager.pixels);
        }
    }

    #[test]
    fn every_output_type_finishes() {
        let file = data("vardct-rgb8.jxl");
        for (data_type, finishes) in [
            (0, true),
            (1, false),
            (2, true),
            (3, true),
            (4, false),
            (5, true),
        ] {
            for endianness in 0..3 {
                let word = flags(&[(0, 7), (data_type, 3), (endianness, 2), (7, 5)]);
                assert_eq!(
                    fuzz_locked(&with_flags(&file, word)),
                    finishes,
                    "type {data_type}"
                );
            }
        }
    }

    #[test]
    fn non_jxl_data_is_an_error() {
        assert!(!fuzz_locked(&with_flags(b"not a JPEG XL file", 0)));
    }

    /// Runs every starting seed in `LIBJXL_FUZZ_SEEDS`, written by
    /// `fuzz/seed_corpus.py`: none may fail a check, and the seeds that
    /// finish are reported.
    #[test]
    fn seeds_are_classified() {
        let Some(root) = std::env::var_os("LIBJXL_FUZZ_SEEDS") else {
            eprintln!("LIBJXL_FUZZ_SEEDS is unset; no seeds classified");
            return;
        };
        let mut paths: Vec<PathBuf> = std::fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        paths.sort();
        assert!(!paths.is_empty());
        let mut finished = 0;
        for path in &paths {
            let done = fuzz_locked(&std::fs::read(path).unwrap());
            finished += usize::from(done);
            eprintln!(
                "{}: {}",
                path.file_name().unwrap().to_string_lossy(),
                if done { "finished" } else { "stopped" }
            );
        }
        eprintln!("{finished} of {} seeds finished", paths.len());
        assert!(finished > 0);
    }
}
