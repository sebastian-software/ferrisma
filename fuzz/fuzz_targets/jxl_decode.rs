#![no_main]

//! Direct `ferrisma-libjxl` decoder fuzz target (issue #94).
//!
//! Exercises the workspace JPEG XL decoder (`jxl::jxl::decode`) directly on
//! untrusted bytes with a two-byte control prefix selecting pixel formats,
//! streaming vs. one-shot input, callback vs. buffer output, box decoding,
//! alpha/spot-color options, and SIMD vs. scalar dispatch.
//!
//! Every allocation made through `JxlMemoryManager` is bounded and tracked;
//! after `jxl_decoder_destroy`, all allocations must be freed. Malformed
//! inputs must return controlled decoder errors without panicking or UB.

use jxl::jxl::codestream_header::{JxlBasicInfo, JxlExtraChannelInfo, JxlFrameHeader};
use jxl::jxl::color_encoding::JxlColorEncoding;
use jxl::jxl::decode::{
    self as api, JxlBoxType, JxlColorProfileTarget, JxlDecoder, JxlDecoderStatus as St,
    JxlProgressiveDetail,
};
use jxl::jxl::hwy::set_decoder_simd_for_test;
use jxl::jxl::memory_manager::JxlMemoryManager;
use jxl::jxl::types::{JxlBitDepth, JxlBitDepthType, JxlDataType, JxlEndianness, JxlPixelFormat};
use jxl::threads::thread_parallel_runner::{
    jxl_thread_parallel_runner, jxl_thread_parallel_runner_create,
    jxl_thread_parallel_runner_create_lazy, jxl_thread_parallel_runner_default_num_worker_threads,
    jxl_thread_parallel_runner_destroy,
};
use libfuzzer_sys::fuzz_target;
use std::alloc::{Layout, alloc, dealloc};
use std::collections::HashMap;
use std::ffi::c_void;
use std::hint::black_box;
use std::ptr::{self, NonNull};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

const MAX_INPUT_BYTES: usize = 512 * 1024;
const MAX_PIXELS: usize = 1 << 20;
const MAX_TOTAL_PIXELS: usize = 4 * MAX_PIXELS;
const MAX_ICC_BYTES: usize = 4 * 1024 * 1024;
const MAX_JPEG_BYTES: usize = 4 * 1024 * 1024;
const MAX_BOX_BYTES: usize = 1024 * 1024;
const MAX_EVENTS: usize = 2048;
const MEMORY_IN_USE_CAP: u64 = 256 * 1024 * 1024;
const MEMORY_TOTAL_CAP: u64 = 512 * 1024 * 1024;
const ALLOC_ALIGN: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunnerMode {
    None,
    Eager,
    Lazy,
}

struct Options {
    format: JxlPixelFormat,
    streaming: bool,
    use_callback: bool,
    keep_orientation: bool,
    coalescing: bool,
    unpremultiply_alpha: bool,
    render_spotcolors: bool,
    decompress_boxes: bool,
    jpeg_to_pixels: bool,
    force_scalar: bool,
    progressive_groups: bool,
    runner_mode: RunnerMode,
    chunk_seed: u16,
}

impl Options {
    fn from_prefix(c0: u8, c1: u8) -> Self {
        let data_type = match c0 & 3 {
            0 => JxlDataType::FLOAT,
            1 => JxlDataType::UINT8,
            2 => JxlDataType::UINT16,
            _ => JxlDataType::FLOAT16,
        };
        let grayscale = (c0 & 4) != 0;
        let alpha = (c0 & 8) != 0;
        let num_channels = if grayscale { 1 } else { 3 } + u32::from(alpha);
        let (endianness, align) = match c1 & 3 {
            0 => (JxlEndianness::NATIVE, 0),
            1 => (JxlEndianness::LITTLE, 0),
            2 => (JxlEndianness::BIG, 0),
            _ => (JxlEndianness::NATIVE, 16),
        };
        let runner_mode = match (c0 ^ c1) % 3 {
            0 => RunnerMode::None,
            1 => RunnerMode::Eager,
            _ => RunnerMode::Lazy,
        };
        Self {
            format: JxlPixelFormat {
                num_channels,
                data_type,
                endianness,
                align,
            },
            streaming: (c0 & 16) != 0,
            use_callback: (c0 & 32) != 0,
            keep_orientation: (c0 & 64) != 0,
            coalescing: (c0 & 128) != 0,
            unpremultiply_alpha: (c1 & 4) != 0,
            render_spotcolors: (c1 & 8) != 0,
            decompress_boxes: (c1 & 16) != 0,
            jpeg_to_pixels: (c1 & 32) != 0,
            force_scalar: (c1 & 64) != 0,
            progressive_groups: (c1 & 128) != 0,
            runner_mode,
            chunk_seed: u16::from_le_bytes([c0, c1]),
        }
    }
}

struct TrackingMemoryManager {
    in_use_cap: u64,
    total_cap: u64,
    state: Mutex<TrackingState>,
}

#[derive(Default)]
struct TrackingState {
    allocations: HashMap<usize, usize>,
    bytes_in_use: u64,
    total_bytes: u64,
}

impl TrackingMemoryManager {
    fn new(in_use_cap: u64, total_cap: u64) -> Self {
        Self {
            in_use_cap,
            total_cap,
            state: Mutex::new(TrackingState::default()),
        }
    }

    fn as_jxl(&self) -> JxlMemoryManager {
        JxlMemoryManager {
            opaque: ptr::from_ref(self).cast_mut().cast(),
            alloc: Some(tracking_alloc),
            free: Some(tracking_free),
        }
    }

    fn assert_all_freed(&self) {
        let state = self.state.lock().unwrap();
        assert!(
            state.allocations.is_empty() && state.bytes_in_use == 0,
            "jxl_decode leaked {} allocation(s) ({} bytes)",
            state.allocations.len(),
            state.bytes_in_use
        );
    }
}

fn alloc_layout(size: usize) -> Option<Layout> {
    if size > isize::MAX as usize - ALLOC_ALIGN {
        return None;
    }
    Layout::from_size_align(size.max(1), ALLOC_ALIGN).ok()
}

unsafe extern "C" fn tracking_alloc(opaque: *mut c_void, size: usize) -> *mut c_void {
    if opaque.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `opaque` points to a boxed `TrackingMemoryManager` that outlives the decoder.
    let manager = unsafe { &*opaque.cast::<TrackingMemoryManager>() };
    let mut state = manager.state.lock().unwrap();
    let size64 = size as u64;
    let Some(next_total) = state.total_bytes.checked_add(size64) else {
        return ptr::null_mut();
    };
    let Some(next_in_use) = state.bytes_in_use.checked_add(size64) else {
        return ptr::null_mut();
    };
    if next_total > manager.total_cap || next_in_use > manager.in_use_cap {
        return ptr::null_mut();
    }
    let Some(layout) = alloc_layout(size) else {
        return ptr::null_mut();
    };
    // SAFETY: `layout` has non-zero size and valid power-of-two alignment.
    let ptr = unsafe { alloc(layout) };
    if ptr.is_null() {
        return ptr::null_mut();
    }
    state.bytes_in_use = next_in_use;
    state.total_bytes = next_total;
    state.allocations.insert(ptr as usize, size);
    ptr.cast()
}

unsafe extern "C" fn tracking_free(opaque: *mut c_void, address: *mut c_void) {
    if address.is_null() || opaque.is_null() {
        return;
    }
    // SAFETY: `opaque` points to the live `TrackingMemoryManager`.
    let manager = unsafe { &*opaque.cast::<TrackingMemoryManager>() };
    let mut state = manager.state.lock().unwrap();
    let size = state
        .allocations
        .remove(&(address as usize))
        .expect("jxl_decode freed an address not allocated by TrackingMemoryManager");
    state.bytes_in_use -= size as u64;
    let layout = alloc_layout(size).expect("previously validated layout");
    // SAFETY: `address` was allocated with `layout` and removed from the live set above.
    unsafe { dealloc(address.cast(), layout) };
}

struct DispatchGuard;

impl DispatchGuard {
    fn set(scalar: bool) -> Self {
        set_decoder_simd_for_test(Some(!scalar));
        Self
    }
}

impl Drop for DispatchGuard {
    fn drop(&mut self) {
        set_decoder_simd_for_test(None);
    }
}

struct DecoderGuard(NonNull<JxlDecoder>);

impl DecoderGuard {
    fn get(&mut self) -> &mut JxlDecoder {
        // SAFETY: Uniquely owned live decoder for the duration of `DecoderGuard`.
        unsafe { self.0.as_mut() }
    }
}

impl Drop for DecoderGuard {
    fn drop(&mut self) {
        // SAFETY: Created via `jxl_decoder_create` and destroyed exactly once.
        unsafe { api::jxl_decoder_destroy(self.0.as_ptr()) };
    }
}

struct RunnerGuard(NonNull<c_void>);

impl Drop for RunnerGuard {
    fn drop(&mut self) {
        // SAFETY: Created by `jxl_thread_parallel_runner_create*`; declared before
        // `DecoderGuard`, so the decoder is destroyed before the runner.
        unsafe { jxl_thread_parallel_runner_destroy(self.0.as_ptr()) };
    }
}

#[derive(Default)]
struct CallbackState {
    xsize: AtomicUsize,
    ysize: AtomicUsize,
    checksum: AtomicU64,
    calls: AtomicUsize,
}

unsafe extern "C" fn image_out_callback(
    opaque: *mut c_void,
    x: usize,
    y: usize,
    num_pixels: usize,
    pixels: *const c_void,
) {
    // SAFETY: `opaque` points to `CallbackState` declared before `DecoderGuard`;
    // all fields are atomics so concurrent worker-thread callbacks are data-race free.
    let state = unsafe { &*opaque.cast::<CallbackState>() };
    let xsize = state.xsize.load(Ordering::Acquire);
    let ysize = state.ysize.load(Ordering::Acquire);
    assert!(y < ysize, "callback y={y} out of bounds {ysize}");
    assert!(
        x.checked_add(num_pixels).is_some_and(|end| end <= xsize),
        "callback span x={x} len={num_pixels} out of bounds {xsize}"
    );
    state.calls.fetch_add(1, Ordering::Relaxed);
    if num_pixels > 0 {
        assert!(!pixels.is_null(), "non-empty callback with null pixels");
        // SAFETY: Decoder guarantees at least one readable pixel byte when `num_pixels > 0`.
        let first = unsafe { *pixels.cast::<u8>() };
        state
            .checksum
            .fetch_add(u64::from(first).wrapping_add(1), Ordering::Relaxed);
    }
}

fn next_chunk_size(rng: &mut u32, remaining: usize) -> usize {
    *rng ^= *rng << 13;
    *rng ^= *rng >> 17;
    *rng ^= *rng << 5;
    // Mix tiny (1..=64) and medium (65..=4096) chunks to stress incremental parsing.
    let raw = if (*rng & 3) == 0 {
        ((*rng as usize) % 4096) + 1
    } else {
        ((*rng as usize) % 64) + 1
    };
    raw.min(remaining).max(1)
}

fn run_jxl_decode(bytes: &[u8]) {
    if bytes.len() < 3 || bytes.len() > MAX_INPUT_BYTES + 2 {
        return;
    }
    let opts = Options::from_prefix(bytes[0], bytes[1]);
    let data = &bytes[2..];

    black_box(api::jxl_signature_check(data));

    let _dispatch = DispatchGuard::set(opts.force_scalar);
    let tracker = Box::new(TrackingMemoryManager::new(
        MEMORY_IN_USE_CAP,
        MEMORY_TOTAL_CAP,
    ));
    let memory_manager = tracker.as_jxl();

    {
        // Declare all caller-owned buffers and any parallel runner before `dec`
        // so they outlive the decoder.
        let mut pixels: Vec<u8> = Vec::new();
        let mut preview_pixels: Vec<u8> = Vec::new();
        let mut extra_pixels: Vec<u8> = Vec::new();
        let mut jpeg_buf: Vec<u8> = Vec::new();
        let mut box_buf: Vec<u8> = Vec::new();
        let mut icc_buf: Vec<u8> = Vec::new();
        let callback_state = CallbackState::default();

        let num_threads = jxl_thread_parallel_runner_default_num_worker_threads().min(2);
        let runner = match opts.runner_mode {
            RunnerMode::None => None,
            RunnerMode::Eager => {
                // SAFETY: `tracker` stays pinned in its `Box` until after `runner` drops.
                let Some(ptr) = NonNull::new(unsafe {
                    jxl_thread_parallel_runner_create(&memory_manager, num_threads)
                }) else {
                    return;
                };
                Some(RunnerGuard(ptr))
            }
            RunnerMode::Lazy => {
                // SAFETY: `tracker` stays pinned in its `Box` until after `runner` drops.
                let Ok(raw) = (unsafe {
                    jxl_thread_parallel_runner_create_lazy(&memory_manager, num_threads)
                }) else {
                    return;
                };
                let Some(ptr) = NonNull::new(raw) else {
                    return;
                };
                Some(RunnerGuard(ptr))
            }
        };

        // SAFETY: `tracker` stays pinned in its `Box` until after `dec` is dropped.
        let Some(raw_dec) = NonNull::new(unsafe { api::jxl_decoder_create(&memory_manager) })
        else {
            return;
        };
        let mut dec = DecoderGuard(raw_dec);

        if let Some(ref runner_guard) = runner {
            let status = match opts.runner_mode {
                RunnerMode::Lazy => {
                    // SAFETY: `runner_guard` outlives `dec` and was created lazily.
                    unsafe {
                        api::jxl_decoder_set_lazy_thread_parallel_runner(
                            dec.get(),
                            runner_guard.0.as_ptr(),
                        )
                    }
                }
                RunnerMode::Eager => {
                    // SAFETY: `runner_guard` outlives `dec`.
                    unsafe {
                        api::jxl_decoder_set_parallel_runner(
                            dec.get(),
                            Some(jxl_thread_parallel_runner),
                            runner_guard.0.as_ptr(),
                        )
                    }
                }
                RunnerMode::None => St::SUCCESS,
            };
            if status != St::SUCCESS {
                return;
            }
        }

        let events = St::BASIC_INFO.0
            | St::COLOR_ENCODING.0
            | St::PREVIEW_IMAGE.0
            | St::FRAME.0
            | St::FULL_IMAGE.0
            | St::JPEG_RECONSTRUCTION.0
            | St::BOX.0;
        if api::jxl_decoder_subscribe_events(dec.get(), events as i32) != St::SUCCESS {
            return;
        }
        let _ = api::jxl_decoder_set_keep_orientation(dec.get(), i32::from(opts.keep_orientation));
        let _ = api::jxl_decoder_set_coalescing(dec.get(), i32::from(opts.coalescing));
        let _ = api::jxl_decoder_set_unpremultiply_alpha(
            dec.get(),
            i32::from(opts.unpremultiply_alpha),
        );
        let _ =
            api::jxl_decoder_set_render_spotcolors(dec.get(), i32::from(opts.render_spotcolors));
        if opts.decompress_boxes {
            let _ = api::jxl_decoder_set_decompress_boxes(dec.get(), 1);
        }
        if opts.progressive_groups {
            let _ =
                api::jxl_decoder_set_progressive_detail(dec.get(), JxlProgressiveDetail::GROUPS);
            let bit_depth = JxlBitDepth {
                depth_type: JxlBitDepthType::FROM_CODESTREAM,
                bits_per_sample: 0,
                exponent_bits_per_sample: 0,
            };
            let _ = api::jxl_decoder_set_image_out_bit_depth(dec.get(), Some(&bit_depth));
        }

        let mut offset = 0usize;
        let mut active_len = 0usize;
        let mut rng = u32::from(opts.chunk_seed) ^ (data.len() as u32) ^ 0x9e37_79b9;
        if rng == 0 {
            rng = 1;
        }

        if !opts.streaming {
            // SAFETY: `data` outlives `dec` and is immutable for the entire run.
            if unsafe { api::jxl_decoder_set_input(dec.get(), data.as_ptr(), data.len()) }
                != St::SUCCESS
            {
                return;
            }
            api::jxl_decoder_close_input(dec.get());
        }

        let mut info = JxlBasicInfo::zeroed();
        let mut total_pixels = 0usize;
        let mut seen_frame = false;
        let mut flushed_once = false;
        let mut jpeg_active = false;
        let mut box_active = false;

        for _ in 0..MAX_EVENTS {
            // SAFETY: Every registered buffer/callback outlives `dec` and stays unmoved while bound.
            let status = unsafe { api::jxl_decoder_process_input(dec.get()) };
            if status == St::SUCCESS || status == St::ERROR {
                break;
            } else if status == St::NEED_MORE_INPUT {
                if !opts.streaming {
                    break;
                }
                let remaining = api::jxl_decoder_release_input(dec.get());
                let consumed = active_len.saturating_sub(remaining);
                offset = offset.saturating_add(consumed);
                let leftover = data.len().saturating_sub(offset);
                let unprovided = leftover.saturating_sub(remaining);
                if unprovided == 0 {
                    break;
                }
                let chunk = next_chunk_size(&mut rng, unprovided);
                active_len = remaining + chunk;
                // SAFETY: `data[offset..offset + active_len]` is in bounds and outlives `dec`.
                if unsafe {
                    api::jxl_decoder_set_input(dec.get(), data[offset..].as_ptr(), active_len)
                } != St::SUCCESS
                {
                    break;
                }
                if offset + active_len == data.len() {
                    api::jxl_decoder_close_input(dec.get());
                }
                if seen_frame && !flushed_once {
                    flushed_once = true;
                    // SAFETY: Registered output buffers/callbacks are live.
                    let _ = unsafe { api::jxl_decoder_flush_image(dec.get()) };
                }
            } else if status == St::BASIC_INFO {
                info = JxlBasicInfo::zeroed();
                if api::jxl_decoder_get_basic_info(dec.get(), Some(&mut info)) != St::SUCCESS {
                    break;
                }
                let Some(frame_pixels) = (info.xsize as usize).checked_mul(info.ysize as usize)
                else {
                    break;
                };
                if frame_pixels > MAX_PIXELS {
                    break;
                }
                if info.have_preview != 0 {
                    let Some(preview_px) =
                        (info.preview.xsize as usize).checked_mul(info.preview.ysize as usize)
                    else {
                        break;
                    };
                    if preview_px > MAX_PIXELS {
                        break;
                    }
                }
                let num_ec = (info.num_extra_channels as usize).min(16);
                for ec in 0..num_ec {
                    let mut ec_info = JxlExtraChannelInfo::default();
                    if api::jxl_decoder_get_extra_channel_info(dec.get(), ec, Some(&mut ec_info))
                        == St::SUCCESS
                    {
                        let name_len = (ec_info.name_length as usize).min(4096) + 1;
                        let mut ec_name = vec![0u8; name_len];
                        // SAFETY: `ec_name` is writable for `ec_name.len()` bytes.
                        let _ = unsafe {
                            api::jxl_decoder_get_extra_channel_name(
                                dec.get(),
                                ec,
                                ec_name.as_mut_ptr(),
                                ec_name.len(),
                            )
                        };
                        black_box(&ec_name);
                    }
                }
            } else if status == St::COLOR_ENCODING {
                let mut enc = JxlColorEncoding::default();
                let _ = api::jxl_decoder_get_color_as_encoded_profile(
                    dec.get(),
                    JxlColorProfileTarget::ORIGINAL,
                    Some(&mut enc),
                );
                let _ = api::jxl_decoder_get_color_as_encoded_profile(
                    dec.get(),
                    JxlColorProfileTarget::DATA,
                    Some(&mut enc),
                );
                black_box(&enc);

                let mut icc_size = 0usize;
                if api::jxl_decoder_get_icc_profile_size(
                    dec.get(),
                    JxlColorProfileTarget::DATA,
                    Some(&mut icc_size),
                ) == St::SUCCESS
                    && icc_size <= MAX_ICC_BYTES
                {
                    icc_buf.resize(icc_size, 0);
                    // SAFETY: `icc_buf` is writable for `icc_size` bytes.
                    let _ = unsafe {
                        api::jxl_decoder_get_color_as_icc_profile(
                            dec.get(),
                            JxlColorProfileTarget::DATA,
                            icc_buf.as_mut_ptr(),
                            icc_buf.len(),
                        )
                    };
                    black_box(&icc_buf);
                }
            } else if status == St::NEED_PREVIEW_OUT_BUFFER {
                let mut size = 0usize;
                if api::jxl_decoder_preview_out_buffer_size(
                    dec.get(),
                    Some(&opts.format),
                    Some(&mut size),
                ) != St::SUCCESS
                    || size > MAX_PIXELS.saturating_mul(16)
                {
                    break;
                }
                preview_pixels.resize(size, 0);
                // SAFETY: `preview_pixels` outlives `dec` and is not resized until preview completes.
                if unsafe {
                    api::jxl_decoder_set_preview_out_buffer(
                        dec.get(),
                        Some(&opts.format),
                        preview_pixels.as_mut_ptr().cast(),
                        preview_pixels.len(),
                    )
                } != St::SUCCESS
                {
                    break;
                }
            } else if status == St::PREVIEW_IMAGE {
                black_box(&preview_pixels);
            } else if status == St::FRAME {
                seen_frame = true;
                let mut header = JxlFrameHeader::default();
                if api::jxl_decoder_get_frame_header(dec.get(), Some(&mut header)) != St::SUCCESS {
                    break;
                }
                let xsize = header.layer_info.xsize as usize;
                let ysize = header.layer_info.ysize as usize;
                let Some(frame_pixels) = xsize.checked_mul(ysize) else {
                    break;
                };
                if frame_pixels > MAX_PIXELS {
                    break;
                }
                total_pixels = total_pixels.saturating_add(frame_pixels);
                if total_pixels > MAX_TOTAL_PIXELS {
                    break;
                }
                callback_state.xsize.store(xsize, Ordering::Release);
                callback_state.ysize.store(ysize, Ordering::Release);

                let name_len = (header.name_length as usize).min(4096) + 1;
                let mut frame_name = vec![0u8; name_len];
                // SAFETY: `frame_name` is writable for `frame_name.len()` bytes.
                let _ = unsafe {
                    api::jxl_decoder_get_frame_name(
                        dec.get(),
                        frame_name.as_mut_ptr(),
                        frame_name.len(),
                    )
                };
                black_box(&frame_name);
            } else if status == St::NEED_IMAGE_OUT_BUFFER {
                if info.num_extra_channels > 0 {
                    let ec_index = info.num_extra_channels - 1;
                    let mut ec_size = 0usize;
                    if api::jxl_decoder_extra_channel_buffer_size(
                        dec.get(),
                        Some(&opts.format),
                        Some(&mut ec_size),
                        ec_index,
                    ) == St::SUCCESS
                        && ec_size <= MAX_PIXELS.saturating_mul(16)
                    {
                        extra_pixels.resize(ec_size, 0);
                        // SAFETY: `extra_pixels` outlives `dec` and stays pinned for this frame.
                        let _ = unsafe {
                            api::jxl_decoder_set_extra_channel_buffer(
                                dec.get(),
                                Some(&opts.format),
                                extra_pixels.as_mut_ptr().cast(),
                                extra_pixels.len(),
                                ec_index,
                            )
                        };
                    }
                }

                if opts.use_callback
                    && callback_state.xsize.load(Ordering::Acquire) > 0
                    && callback_state.ysize.load(Ordering::Acquire) > 0
                {
                    let opaque = ptr::from_ref(&callback_state).cast_mut().cast::<c_void>();
                    // SAFETY: `callback_state` outlives `dec` and uses atomic fields.
                    if unsafe {
                        api::jxl_decoder_set_image_out_callback(
                            dec.get(),
                            Some(&opts.format),
                            Some(image_out_callback),
                            opaque,
                        )
                    } != St::SUCCESS
                    {
                        break;
                    }
                } else {
                    let mut size = 0usize;
                    if api::jxl_decoder_image_out_buffer_size(
                        dec.get(),
                        Some(&opts.format),
                        Some(&mut size),
                    ) != St::SUCCESS
                        || size > MAX_PIXELS.saturating_mul(16)
                    {
                        break;
                    }
                    pixels.resize(size, 0);
                    // SAFETY: `pixels` outlives `dec` and is not resized while bound.
                    if unsafe {
                        api::jxl_decoder_set_image_out_buffer(
                            dec.get(),
                            Some(&opts.format),
                            pixels.as_mut_ptr().cast(),
                            pixels.len(),
                        )
                    } != St::SUCCESS
                    {
                        break;
                    }
                }
            } else if status == St::FULL_IMAGE {
                if jpeg_active {
                    let remaining = api::jxl_decoder_release_jpeg_buffer(dec.get());
                    let used = jpeg_buf.len().saturating_sub(remaining);
                    black_box(&jpeg_buf[..used]);
                    jpeg_active = false;
                }
                black_box(&pixels);
                black_box(&extra_pixels);
                black_box(callback_state.checksum.load(Ordering::Relaxed));
            } else if status == St::JPEG_RECONSTRUCTION {
                if !opts.jpeg_to_pixels {
                    jpeg_buf.resize(4096, 0);
                    // SAFETY: `jpeg_buf` outlives `dec` until released on `FULL_IMAGE` or `JPEG_NEED_MORE_OUTPUT`.
                    if unsafe {
                        api::jxl_decoder_set_jpeg_buffer(
                            dec.get(),
                            jpeg_buf.as_mut_ptr(),
                            jpeg_buf.len(),
                        )
                    } != St::SUCCESS
                    {
                        break;
                    }
                    jpeg_active = true;
                }
            } else if status == St::JPEG_NEED_MORE_OUTPUT {
                let remaining = api::jxl_decoder_release_jpeg_buffer(dec.get());
                let used = jpeg_buf.len().saturating_sub(remaining);
                let next_len = jpeg_buf.len().saturating_mul(2).max(4096);
                if next_len > MAX_JPEG_BYTES || used >= next_len {
                    break;
                }
                jpeg_buf.resize(next_len, 0);
                // SAFETY: `jpeg_buf[used..]` is writable and outlives `dec` until next release.
                if unsafe {
                    api::jxl_decoder_set_jpeg_buffer(
                        dec.get(),
                        jpeg_buf[used..].as_mut_ptr(),
                        jpeg_buf.len() - used,
                    )
                } != St::SUCCESS
                {
                    break;
                }
            } else if status == St::BOX {
                if box_active {
                    let _ = api::jxl_decoder_release_box_buffer(dec.get());
                    box_active = false;
                }
                let mut box_type: JxlBoxType = [0; 4];
                let _ = api::jxl_decoder_get_box_type(
                    dec.get(),
                    Some(&mut box_type),
                    i32::from(opts.decompress_boxes),
                );
                let mut raw_size = 0u64;
                let mut content_size = 0u64;
                let _ = api::jxl_decoder_get_box_size_raw(dec.get(), Some(&mut raw_size));
                let _ = api::jxl_decoder_get_box_size_contents(dec.get(), Some(&mut content_size));
                black_box((box_type, raw_size, content_size));

                box_buf.resize(4096, 0);
                // SAFETY: `box_buf` outlives `dec` until released on next `BOX`/`BOX_NEED_MORE_OUTPUT`.
                if unsafe {
                    api::jxl_decoder_set_box_buffer(dec.get(), box_buf.as_mut_ptr(), box_buf.len())
                } == St::SUCCESS
                {
                    box_active = true;
                }
            } else if status == St::BOX_NEED_MORE_OUTPUT {
                let remaining = api::jxl_decoder_release_box_buffer(dec.get());
                let used = box_buf.len().saturating_sub(remaining);
                let next_len = box_buf.len().saturating_mul(2).max(4096);
                if next_len > MAX_BOX_BYTES || used >= next_len {
                    break;
                }
                box_buf.resize(next_len, 0);
                // SAFETY: `box_buf[used..]` is writable until next release.
                if unsafe {
                    api::jxl_decoder_set_box_buffer(
                        dec.get(),
                        box_buf[used..].as_mut_ptr(),
                        box_buf.len() - used,
                    )
                } != St::SUCCESS
                {
                    break;
                }
            }
        }
    }

    tracker.assert_all_freed();
}

fuzz_target!(|bytes: &[u8]| {
    run_jxl_decode(bytes);
});
