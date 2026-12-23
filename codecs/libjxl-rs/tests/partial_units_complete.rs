// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Tests for the partial source-map units completed in issue #97:
//! - Custom `JxlMemoryManager` accounting and OOM paths in `enc_bit_writer`,
//!   `enc_entropy`, `enc_ans`, and `padded_bytes`
//! - `PixelCallback`, safe callback adapters, and `ThreadPool` output in
//!   `dec_external_image` across pixel formats, alignments, orientations,
//!   nullable/premultiplied alpha, and scalar + SIMD targets
//! - `ImageBundle` copy, shrink, oriented sizes, alpha/extra-channel helpers,
//!   and `enc_external_image` `ImageBundle`/`BufferToImage*` round-trip import
//!   & export
//! - Diagnostic strings and debug image dumps (`enc_debug_image`, `enc_aux_out`,
//!   `quantizer`, `image_metadata`, `frame_header`, `modular_image`,
//!   `dec_modular`)

use jxl::jxl::base::data_parallel::ThreadPool;
use jxl::jxl::base::status::StatusCode;
use jxl::jxl::color_encoding::JxlColorEncoding;
use jxl::jxl::color_encoding_internal::ColorEncoding;
use jxl::jxl::dec_ans::HybridUintConfig;
use jxl::jxl::dec_bit_reader::BitReader;
use jxl::jxl::dec_cache::PixelCallback;
use jxl::jxl::dec_external_image::{
    convert_channels_to_callback, convert_channels_to_external, convert_float_channels_to_buffer,
    convert_float_to_buffer, convert_to_callback, convert_to_external,
    convert_uint_channels_to_buffer, convert_uint_to_buffer,
};
use jxl::jxl::dec_modular::ModularStreamId;
use jxl::jxl::enc_ans::{EntropyEncodingData, Token, build_and_encode_histograms};
use jxl::jxl::enc_ans_params::{ANSHistogramStrategy, Histogram, HistogramParams};
use jxl::jxl::enc_aux_out::{AuxOut, LayerTotals, LayerType, NUM_IMAGE_LAYERS, layer_name};
use jxl::jxl::enc_bit_writer::BitWriter;
use jxl::jxl::enc_debug_image::{
    dump_image_f32, dump_image_u8, dump_plane_normalized_f32, dump_plane_normalized_u8,
    dump_xyb_image, want_debug_output,
};
use jxl::jxl::enc_external_image::{
    buffer_to_image_bundle, buffer_to_image_f, convert_from_external_bundle,
};
use jxl::jxl::enc_params::CompressParams;
use jxl::jxl::frame_header::{
    BlendMode, BlendingInfo, ColorTransform, FLAG_NOISE, FLAG_PATCHES, FLAG_SPLINES,
    FLAG_USE_DC_FRAME, FrameEncoding, FrameHeader, FrameOrigin, FrameSize, FrameType, Passes,
    YCbCrChromaSubsampling,
};
use jxl::jxl::hwy::{DispatchScope, decoder_default_target};
use jxl::jxl::image::{Image3B, Image3F, ImageI, Plane};
use jxl::jxl::image_bundle::ImageBundle;
use jxl::jxl::image_metadata::{
    BitDepth, CodecMetadata, ExtraChannel, ExtraChannelInfo, ImageMetadata, Orientation,
};
use jxl::jxl::jpeg::jpeg_data::JpegData;
use jxl::jxl::memory_manager::JxlMemoryManager;
use jxl::jxl::memory_manager_internal::MemoryManagerPtr;
use jxl::jxl::modular::modular_image::{Channel as ModularChannel, Image as ModularImage};
use jxl::jxl::padded_bytes::PaddedBytes;
use jxl::jxl::quant_weights::DequantMatrices;
use jxl::jxl::quantizer::Quantizer;
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
use jxl::threads::thread_parallel_runner::{
    jxl_thread_parallel_runner, jxl_thread_parallel_runner_create,
    jxl_thread_parallel_runner_destroy,
};
use std::alloc::{Layout, alloc, dealloc};
use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

// ---------------------------------------------------------------------------
// Custom tracking / fault-injecting JxlMemoryManager test fixture
// ---------------------------------------------------------------------------

struct CountingAllocator {
    alloc_calls: AtomicUsize,
    free_calls: AtomicUsize,
    live_bytes: AtomicUsize,
    peak_bytes: AtomicUsize,
    fail_after: AtomicUsize,
    blocks: Mutex<HashMap<usize, usize>>,
}

impl CountingAllocator {
    fn new(fail_after: usize) -> Box<Self> {
        Box::new(Self {
            alloc_calls: AtomicUsize::new(0),
            free_calls: AtomicUsize::new(0),
            live_bytes: AtomicUsize::new(0),
            peak_bytes: AtomicUsize::new(0),
            fail_after: AtomicUsize::new(fail_after),
            blocks: Mutex::new(HashMap::new()),
        })
    }

    fn set_fail_after(&self, count: usize) {
        self.fail_after.store(count, Ordering::SeqCst);
    }

    fn alloc_calls(&self) -> usize {
        self.alloc_calls.load(Ordering::SeqCst)
    }

    fn free_calls(&self) -> usize {
        self.free_calls.load(Ordering::SeqCst)
    }

    fn live_bytes(&self) -> usize {
        self.live_bytes.load(Ordering::SeqCst)
    }

    fn manager(&self) -> JxlMemoryManager {
        JxlMemoryManager {
            opaque: (self as *const Self).cast_mut().cast::<c_void>(),
            alloc: Some(Self::alloc_fn),
            free: Some(Self::free_fn),
        }
    }

    unsafe extern "C" fn alloc_fn(opaque: *mut c_void, size: usize) -> *mut c_void {
        // SAFETY: `opaque` points to our live `CountingAllocator`.
        let state = unsafe { &*opaque.cast::<Self>() };
        let call_index = state.alloc_calls.fetch_add(1, Ordering::SeqCst);
        if call_index >= state.fail_after.load(Ordering::SeqCst) {
            return std::ptr::null_mut();
        }
        let alloc_size = size.max(1);
        let Ok(layout) = Layout::from_size_align(alloc_size, 16) else {
            return std::ptr::null_mut();
        };
        // SAFETY: `layout` has non-zero size and power-of-two alignment.
        let ptr = unsafe { alloc(layout) };
        if ptr.is_null() {
            return std::ptr::null_mut();
        }
        state
            .blocks
            .lock()
            .unwrap()
            .insert(ptr as usize, alloc_size);
        let live = state.live_bytes.fetch_add(alloc_size, Ordering::SeqCst) + alloc_size;
        state.peak_bytes.fetch_max(live, Ordering::SeqCst);
        ptr.cast::<c_void>()
    }

    unsafe extern "C" fn free_fn(opaque: *mut c_void, address: *mut c_void) {
        if address.is_null() {
            return;
        }
        // SAFETY: `opaque` points to our live `CountingAllocator`.
        let state = unsafe { &*opaque.cast::<Self>() };
        state.free_calls.fetch_add(1, Ordering::SeqCst);
        let alloc_size = state
            .blocks
            .lock()
            .unwrap()
            .remove(&(address as usize))
            .expect("freeing unknown or double-freed pointer");
        state.live_bytes.fetch_sub(alloc_size, Ordering::SeqCst);
        let layout = Layout::from_size_align(alloc_size, 16).unwrap();
        // SAFETY: `address` was allocated with `layout` in `alloc_fn`.
        unsafe { dealloc(address.cast::<u8>(), layout) };
    }
}

struct RunnerGuard {
    runner: *mut c_void,
    pool: ThreadPool,
}

impl RunnerGuard {
    fn new(num_threads: usize) -> Self {
        // SAFETY: Null memory manager selects the crate default allocator.
        let runner = unsafe { jxl_thread_parallel_runner_create(std::ptr::null(), num_threads) };
        assert!(!runner.is_null());
        // SAFETY: `runner` stays live until `Drop`.
        let pool = unsafe { ThreadPool::new(Some(jxl_thread_parallel_runner), runner) };
        Self { runner, pool }
    }

    fn pool(&self) -> &ThreadPool {
        &self.pool
    }
}

impl Drop for RunnerGuard {
    fn drop(&mut self) {
        // SAFETY: `self.runner` was created by `jxl_thread_parallel_runner_create`.
        unsafe { jxl_thread_parallel_runner_destroy(self.runner) };
    }
}

// ---------------------------------------------------------------------------
// 1. Custom allocator in enc_bit_writer, padded_bytes, enc_entropy, enc_ans
// ---------------------------------------------------------------------------

#[test]
fn bit_writer_custom_allocator_accounting_and_oom_paths() {
    let state = CountingAllocator::new(usize::MAX);
    let manager = state.manager();
    // SAFETY: `manager` stays alive until all writers/PaddedBytes drop.
    let mm = unsafe { MemoryManagerPtr::from_raw(&raw const manager) };

    {
        let mut writer = BitWriter::new_in(mm);
        assert_eq!(writer.memory_manager(), mm);
        assert_eq!(state.alloc_calls(), 0);

        let mut aux = AuxOut::default();
        writer
            .with_max_bits(
                1024,
                LayerType::Header,
                Some(&mut aux),
                |w, aux_inner| {
                    w.write(16, 0xCAFE);
                    w.with_max_bits(
                        64,
                        LayerType::Toc,
                        aux_inner,
                        |w2, _| {
                            w2.write(8, 0xA5);
                            Ok(())
                        },
                        false,
                    )?;
                    w.zero_pad_to_byte();
                    Ok(())
                },
                false,
            )
            .unwrap();
        assert!(state.alloc_calls() >= 1);
        assert!(state.live_bytes() > 0);
        assert_eq!(writer.get_span(), &[0xFE, 0xCA, 0xA5]);
        assert_eq!(aux.layer(LayerType::Header).total_bits, 16);
        assert_eq!(aux.layer(LayerType::Toc).total_bits, 8);

        // Append byte-aligned slice & another writer with the same manager.
        writer.append_byte_aligned(&[0x11, 0x22, 0x33]).unwrap();
        let mut other = BitWriter::new_in(mm);
        other
            .with_max_bits(
                32,
                LayerType::Dc,
                None,
                |w, _| {
                    w.write(16, 0x5544);
                    Ok(())
                },
                false,
            )
            .unwrap();
        writer.append_byte_aligned_writers(&[&other]).unwrap();

        // Unaligned append.
        let mut unaligned = BitWriter::new_in(mm);
        unaligned
            .with_max_bits(
                16,
                LayerType::Ac,
                None,
                |w, _| {
                    w.write(5, 0b10101);
                    Ok(())
                },
                false,
            )
            .unwrap();
        writer.append_unaligned(&unaligned).unwrap();
        writer.zero_pad_to_byte();
        assert_eq!(
            writer.get_span(),
            &[0xFE, 0xCA, 0xA5, 0x11, 0x22, 0x33, 0x44, 0x55, 0b0001_0101]
        );

        // Shrink allocates through custom manager and releases the old buffer.
        let before_shrink_allocs = state.alloc_calls();
        writer.shrink().unwrap();
        assert_eq!(state.alloc_calls(), before_shrink_allocs + 1);

        // OOM during with_max_bits must leave previous bits intact.
        let snapshot = writer.get_span().to_vec();
        let bits_before = writer.bits_written();
        state.set_fail_after(state.alloc_calls());
        let oom = writer.with_max_bits(
            4096 * 8,
            LayerType::Ac,
            None,
            |w, _| {
                w.write(8, 0xFF);
                Ok(())
            },
            false,
        );
        assert_eq!(oom, Err(StatusCode::GenericError));
        assert_eq!(writer.bits_written(), bits_before);
        assert_eq!(writer.get_span(), snapshot.as_slice());

        // OOM during append_byte_aligned and shrink preserves state.
        let big = vec![0x77u8; 4096];
        assert_eq!(
            writer.append_byte_aligned(&big),
            Err(StatusCode::GenericError)
        );
        assert_eq!(writer.get_span(), snapshot.as_slice());
        assert_eq!(writer.shrink(), Err(StatusCode::GenericError));
        assert_eq!(writer.get_span(), snapshot.as_slice());

        // Transfer ownership via take_bytes and verify reader sees exact bits.
        let bytes = writer.take_bytes();
        assert_eq!(bytes.as_slice(), snapshot.as_slice());
        assert_eq!(bytes.memory_manager(), mm);
        let mut reader = BitReader::new(bytes.as_slice());
        assert_eq!(reader.read_bits(16), 0xCAFE);
        assert_eq!(reader.read_bits(8), 0xA5);
        reader.skip_bits(40);
        assert_eq!(reader.read_bits(5), 0b10101);
        reader.skip_bits(3);
        reader.close().unwrap();
    }

    assert_eq!(state.live_bytes(), 0);
    assert_eq!(state.alloc_calls() - 3, state.free_calls());
}

#[test]
fn bit_writer_null_manager_and_padded_bytes_helpers() {
    let mut null_writer = BitWriter::new_in(MemoryManagerPtr::NULL);
    assert_eq!(
        null_writer.with_max_bits(16, LayerType::Header, None, |_, _| Ok(()), false),
        Err(StatusCode::GenericError)
    );

    let state = CountingAllocator::new(usize::MAX);
    let manager = state.manager();
    // SAFETY: `manager` outlives `bytes`.
    let mm = unsafe { MemoryManagerPtr::from_raw(&raw const manager) };
    {
        let mut bytes = PaddedBytes::new(mm);
        assert_eq!(bytes.capacity(), 0);
        bytes.resize_with(10, 0xAB).unwrap();
        assert_eq!(bytes.len(), 10);
        assert!(bytes.capacity() >= 64);
        assert_eq!(bytes.as_slice(), &[0xAB; 10]);
        bytes.resize_with(14, 0xCD).unwrap();
        assert_eq!(&bytes.as_slice()[..10], &[0xAB; 10]);
        assert_eq!(&bytes.as_slice()[10..14], &[0xCD; 4]);
    }
    assert_eq!(state.live_bytes(), 0);
    assert_eq!(state.alloc_calls(), state.free_calls());
}

#[test]
fn enc_entropy_and_enc_ans_propagate_bit_writer_memory_manager() {
    let state = CountingAllocator::new(usize::MAX);
    let manager = state.manager();
    // SAFETY: `manager` stays alive until all entropy structures drop.
    let mm = unsafe { MemoryManagerPtr::from_raw(&raw const manager) };

    {
        let mut writer = BitWriter::new_in(mm);
        let mut tokens = vec![(0..200u32).map(|i| Token::new(i % 2, i % 16)).collect()];
        let params = HistogramParams {
            streaming_mode: true,
            add_fixed_histograms: true,
            clustering: jxl::jxl::enc_ans_params::ClusteringType::Fast,
            ..Default::default()
        };
        let mut codes = EntropyEncodingData::default();
        let cost = build_and_encode_histograms(
            &params,
            2,
            &mut tokens,
            &mut codes,
            Some(&mut writer),
            LayerType::Ac,
            None,
        )
        .unwrap();
        assert!(cost > 0);
        assert!(!codes.encoded_histograms.is_empty());
        for hw in &codes.encoded_histograms {
            assert_eq!(hw.memory_manager(), mm);
        }

        // Prefix-code cost estimation with writer=None routes tmp_writer through mm.
        let mut prefix_codes = EntropyEncodingData {
            use_prefix_code: true,
            uint_config: vec![HybridUintConfig::default()],
            encoding_info: vec![(0..4).map(|_| Default::default()).collect()],
            ..EntropyEncodingData::default()
        };
        let histo = Histogram {
            counts: vec![5, 3, 2, 1],
            total_count: 11,
            ..Default::default()
        };
        let allocs_before = state.alloc_calls();
        let est = prefix_codes
            .build_and_store_ans_encoding_data_in(mm, ANSHistogramStrategy::Fast, &histo, None)
            .unwrap();
        assert!(est > 0);
        assert!(state.alloc_calls() > allocs_before);

        // OOM during tmp_writer allocation fails cleanly.
        state.set_fail_after(state.alloc_calls());
        assert_eq!(
            prefix_codes.build_and_store_ans_encoding_data_in(
                mm,
                ANSHistogramStrategy::Fast,
                &histo,
                None
            ),
            Err(StatusCode::GenericError)
        );
    }

    assert_eq!(state.live_bytes(), 0);
}

// ---------------------------------------------------------------------------
// 2. Callback pixel adapter in dec_external_image
// ---------------------------------------------------------------------------

struct RawCallbackCapture {
    init_calls: usize,
    destroy_calls: usize,
    init_threads: usize,
    init_stride: usize,
    /// Filled by the run callback, which the pool's threads call concurrently.
    rows: Mutex<HashMap<usize, Vec<u8>>>,
    fail_init: bool,
}

unsafe extern "C" fn capture_init(
    init_opaque: *mut c_void,
    num_threads: usize,
    num_pixels: usize,
) -> *mut c_void {
    // SAFETY: `init_opaque` points to `RawCallbackCapture`.
    let cap = unsafe { &mut *init_opaque.cast::<RawCallbackCapture>() };
    cap.init_calls += 1;
    cap.init_threads = num_threads;
    cap.init_stride = num_pixels;
    if cap.fail_init {
        std::ptr::null_mut()
    } else {
        init_opaque
    }
}

unsafe extern "C" fn capture_run(
    run_opaque: *mut c_void,
    _thread_id: usize,
    x: usize,
    y: usize,
    _num_pixels: usize,
    pixels: *const c_void,
) {
    assert_eq!(x, 0);
    // SAFETY: `run_opaque` points to `RawCallbackCapture`, which is only shared
    // between the init and the destroy call.
    let cap = unsafe { &*run_opaque.cast::<RawCallbackCapture>() };
    // SAFETY: `pixels` holds `cap.init_stride` bytes.
    let bytes = unsafe { std::slice::from_raw_parts(pixels.cast::<u8>(), cap.init_stride) };
    let prev = cap.rows.lock().unwrap().insert(y, bytes.to_vec());
    assert!(prev.is_none(), "duplicate row {y}");
}

unsafe extern "C" fn capture_destroy(run_opaque: *mut c_void) {
    // SAFETY: `run_opaque` points to `RawCallbackCapture`.
    let cap = unsafe { &mut *run_opaque.cast::<RawCallbackCapture>() };
    cap.destroy_calls += 1;
}

fn make_test_bundle<'a>(
    metadata: &'a ImageMetadata,
    w: usize,
    h: usize,
    mm: MemoryManagerPtr,
    with_alpha: bool,
) -> ImageBundle<'a> {
    let mut ib = ImageBundle::new_in(mm, Some(metadata));
    let mut color = Image3F::create_in(w, h, mm).unwrap();
    for y in 0..h {
        for x in 0..w {
            let fx = (x as f32 + 0.25) / (w as f32 + 1.0);
            let fy = (y as f32 + 0.5) / (h as f32 + 1.0);
            color.plane_row_mut(0, y)[x] = fx;
            color.plane_row_mut(1, y)[x] = fy;
            color.plane_row_mut(2, y)[x] = (fx * 0.5 + fy * 0.5).clamp(0.0, 1.0);
        }
    }
    let mut color_opt = Some(color);
    ib.set_from_image(&mut color_opt, &metadata.color_encoding)
        .unwrap();
    if with_alpha {
        let mut alpha = Plane::create_in(w, h, 0, mm).unwrap();
        for y in 0..h {
            for x in 0..w {
                alpha.row_mut(y)[x] = ((x + y) as f32 + 1.0) / ((w + h) as f32 + 1.0);
            }
        }
        ib.set_alpha(alpha).unwrap();
    }
    ib
}

#[test]
fn dec_external_image_callback_matches_buffer_across_formats_orientations_and_simd() {
    let mut metadata = ImageMetadata {
        color_encoding: ColorEncoding::srgb(false).clone(),
        ..Default::default()
    };
    metadata.set_alpha_bits(8, true);

    let alloc_state = CountingAllocator::new(usize::MAX);
    let manager = alloc_state.manager();
    // SAFETY: `manager` outlives `ib` and all temporary allocations.
    let mm = unsafe { MemoryManagerPtr::from_raw(&raw const manager) };
    let runner = RunnerGuard::new(4);

    let targets = [None, decoder_default_target()];

    for target in targets {
        DispatchScope::decoding(target).enter(|| {
            let ib = make_test_bundle(&metadata, 11, 7, mm, true);
            let formats = [
                (8usize, false, JxlEndianness::LITTLE),
                (12usize, false, JxlEndianness::LITTLE),
                (16usize, false, JxlEndianness::BIG),
                (16usize, true, JxlEndianness::LITTLE),
                (16usize, true, JxlEndianness::BIG),
                (32usize, true, JxlEndianness::LITTLE),
                (32usize, true, JxlEndianness::BIG),
            ];
            let orientations = [
                Orientation::IDENTITY,
                Orientation::FLIP_HORIZONTAL,
                Orientation::ROTATE_180,
                Orientation::FLIP_VERTICAL,
                Orientation::TRANSPOSE,
                Orientation::ROTATE_90,
                Orientation::ANTI_TRANSPOSE,
                Orientation::ROTATE_270,
            ];

            for &(bits, float_out, endianness) in &formats {
                for &orientation in &orientations {
                    for &num_channels in &[1usize, 2, 3, 4] {
                        for &unpremul in &[false, true] {
                            let (out_w, out_h) = if orientation.0 > 4 {
                                (ib.ysize(), ib.xsize())
                            } else {
                                (ib.xsize(), ib.ysize())
                            };
                            let bpp = num_channels * bits.div_ceil(8);
                            let row_size = out_w * bpp;
                            let stride = row_size + 7; // non-zero alignment padding
                            let buf_size = stride * out_h;

                            let mut ref_buf = vec![0u8; buf_size];
                            if float_out {
                                convert_float_to_buffer(
                                    &ib,
                                    bits,
                                    num_channels,
                                    endianness,
                                    stride,
                                    &mut ref_buf,
                                    buf_size,
                                    orientation,
                                    unpremul,
                                )
                                .unwrap();
                            } else {
                                convert_uint_to_buffer(
                                    &ib,
                                    bits,
                                    num_channels,
                                    endianness,
                                    stride,
                                    &mut ref_buf,
                                    buf_size,
                                    orientation,
                                    unpremul,
                                )
                                .unwrap();
                            }

                            // 1. Raw PixelCallback with multi-threaded ThreadPool.
                            let mut cap = RawCallbackCapture {
                                init_calls: 0,
                                destroy_calls: 0,
                                init_threads: 0,
                                init_stride: 0,
                                rows: Mutex::new(HashMap::new()),
                                fail_init: false,
                            };
                            let cb = PixelCallback::new(
                                Some(capture_init),
                                Some(capture_run),
                                Some(capture_destroy),
                                (&raw mut cap).cast::<c_void>(),
                            );
                            // SAFETY: `cap` stays alive and callbacks uphold `jxl/decode.h`.
                            unsafe {
                                convert_to_external(
                                    &ib,
                                    bits,
                                    float_out,
                                    num_channels,
                                    endianness,
                                    stride,
                                    Some(runner.pool()),
                                    None,
                                    0,
                                    cb,
                                    orientation,
                                    unpremul,
                                )
                                .unwrap();
                            }
                            assert_eq!(cap.init_calls, 1);
                            assert_eq!(cap.destroy_calls, 1);
                            assert_eq!(cap.init_stride, stride);
                            let rows = cap.rows.into_inner().unwrap();
                            assert_eq!(rows.len(), out_h);
                            for y in 0..out_h {
                                assert_eq!(
                                    &rows[&y][..row_size],
                                    &ref_buf[y * stride..y * stride + row_size],
                                    "mismatch bits={bits} float={float_out} ch={num_channels} ori={} unpremul={unpremul} y={y}",
                                    orientation.0
                                );
                                // Padding tail stays zeroed.
                                assert!(rows[&y][row_size..stride].iter().all(|&b| b == 0));
                            }

                            // 2. Safe callback wrapper matches identically.
                            let mut safe_rows = vec![vec![0u8; stride]; out_h];
                            convert_to_callback(
                                &ib,
                                bits,
                                float_out,
                                num_channels,
                                endianness,
                                stride,
                                Some(runner.pool()),
                                orientation,
                                unpremul,
                                |_tid, x, y, num_pixels, bytes| {
                                    assert_eq!(x, 0);
                                    assert_eq!(num_pixels, out_w);
                                    assert_eq!(bytes.len(), stride);
                                    safe_rows[y].copy_from_slice(bytes);
                                },
                            )
                            .unwrap();
                            for y in 0..out_h {
                                assert_eq!(
                                    &safe_rows[y][..row_size],
                                    &ref_buf[y * stride..y * stride + row_size]
                                );
                            }
                        }
                    }
                }
            }
        });
    }
    assert_eq!(alloc_state.live_bytes(), 0);
}

#[test]
fn dec_external_image_callback_nullable_channel_and_error_guards() {
    let mut r = Plane::<f32>::create(4, 3).unwrap();
    let mut g = Plane::<f32>::create(4, 3).unwrap();
    let mut b = Plane::<f32>::create(4, 3).unwrap();
    for y in 0..3 {
        for x in 0..4 {
            r.row_mut(y)[x] = 0.25;
            g.row_mut(y)[x] = 0.5;
            b.row_mut(y)[x] = 0.75;
        }
    }
    // Nullable 4th channel synthesizes alpha=1.0 -> 255 in u8.
    let channels = [Some(&r), Some(&g), Some(&b), None];
    let mut ref_buf = vec![0u8; 4 * 4 * 3];
    let ref_len = ref_buf.len();
    convert_uint_channels_to_buffer(
        &channels,
        8,
        JxlEndianness::LITTLE,
        16,
        &mut ref_buf,
        ref_len,
        Orientation::IDENTITY,
    )
    .unwrap();
    let mut collected = Vec::new();
    convert_channels_to_callback(
        &channels,
        8,
        false,
        JxlEndianness::LITTLE,
        16,
        None,
        Orientation::IDENTITY,
        |_tid, _x, _y, _n, row| collected.extend_from_slice(row),
    )
    .unwrap();
    assert_eq!(collected, ref_buf);
    for px in collected.as_chunks::<4>().0 {
        assert_eq!(px[3], 255);
    }

    // XOR guard: neither buffer nor callback -> GenericError.
    let status = unsafe {
        convert_channels_to_external(
            &channels,
            8,
            false,
            JxlEndianness::LITTLE,
            16,
            None,
            None,
            0,
            PixelCallback::default(),
            Orientation::IDENTITY,
        )
    };
    assert_eq!(status, Err(StatusCode::GenericError));

    // XOR guard: both buffer and callback -> GenericError.
    let mut cap = RawCallbackCapture {
        init_calls: 0,
        destroy_calls: 0,
        init_threads: 0,
        init_stride: 0,
        rows: Mutex::new(HashMap::new()),
        fail_init: false,
    };
    let cb = PixelCallback::new(
        Some(capture_init),
        Some(capture_run),
        Some(capture_destroy),
        (&raw mut cap).cast::<c_void>(),
    );
    let mut scratch = vec![0u8; 48];
    let status = unsafe {
        convert_channels_to_external(
            &channels,
            8,
            false,
            JxlEndianness::LITTLE,
            16,
            None,
            Some(&mut scratch),
            48,
            cb,
            Orientation::IDENTITY,
        )
    };
    assert_eq!(status, Err(StatusCode::GenericError));
    assert_eq!(cap.init_calls, 0);
    assert_eq!(cap.destroy_calls, 0);

    // Failing init callback returns GenericError without calling destroy.
    cap.fail_init = true;
    let status = unsafe {
        convert_channels_to_external(
            &channels,
            8,
            false,
            JxlEndianness::LITTLE,
            16,
            None,
            None,
            0,
            cb,
            Orientation::IDENTITY,
        )
    };
    assert_eq!(status, Err(StatusCode::GenericError));
    assert_eq!(cap.init_calls, 1);
    assert_eq!(cap.destroy_calls, 0);

    // Zero-height image skips init/run/destroy cleanly.
    cap.fail_init = false;
    cap.init_calls = 0;
    let empty = Plane::<f32>::create(4, 0).unwrap();
    let status = unsafe {
        convert_channels_to_external(
            &[Some(&empty)],
            8,
            false,
            JxlEndianness::LITTLE,
            4,
            None,
            None,
            0,
            cb,
            Orientation::IDENTITY,
        )
    };
    assert_eq!(status, Ok(()));
    assert_eq!(cap.init_calls, 0);
    assert_eq!(cap.destroy_calls, 0);

    // Safe callback propagates panic cleanly across the extern "C" boundary.
    let panicked = std::panic::catch_unwind(|| {
        let _ = convert_channels_to_callback(
            &channels,
            8,
            false,
            JxlEndianness::LITTLE,
            16,
            None,
            Orientation::IDENTITY,
            |_tid, _x, _y, _n, _row| panic!("intentional callback panic"),
        );
    });
    assert!(panicked.is_err());
}

// ---------------------------------------------------------------------------
// 3. ImageBundle import/export/copy/shrink/alpha helpers
// ---------------------------------------------------------------------------

#[test]
fn image_bundle_roundtrip_import_export_copy_and_helpers() {
    let alloc_state = CountingAllocator::new(usize::MAX);
    let manager = alloc_state.manager();
    // SAFETY: `manager` outlives all bundles and planes below.
    let mm = unsafe { MemoryManagerPtr::from_raw(&raw const manager) };
    let runner = RunnerGuard::new(2);

    // 3a. RGBA u8 + u16 + f32 round-trip through buffer_to_image_bundle -> convert_to_external.
    let mut metadata = ImageMetadata {
        color_encoding: ColorEncoding::srgb(false).clone(),
        ..Default::default()
    };
    metadata.set_uint_samples(16);
    metadata.set_alpha_bits(16, false);
    metadata.orientation = Orientation::ROTATE_90.0;

    let (w, h) = (7usize, 5usize);
    {
        // U8 RGBA with row alignment = 16.
        let format_u8 = JxlPixelFormat {
            num_channels: 4,
            data_type: JxlDataType::UINT8,
            endianness: JxlEndianness::LITTLE,
            align: 16,
        };
        let row_bytes = w * 4;
        let stride_u8 = row_bytes.div_ceil(16) * 16;
        let mut src_u8 = vec![0u8; stride_u8 * h];
        for y in 0..h {
            for x in 0..w {
                let off = y * stride_u8 + x * 4;
                src_u8[off] = ((x * 37 + y * 13) & 0xFF) as u8;
                src_u8[off + 1] = ((x * 19 + y * 41) & 0xFF) as u8;
                src_u8[off + 2] = ((x * 7 + y * 53) & 0xFF) as u8;
                src_u8[off + 3] = ((x * 29 + y * 11 + 64) & 0xFF) as u8;
            }
        }
        let mut ib = ImageBundle::new_in(mm, Some(&metadata));
        buffer_to_image_bundle(
            &format_u8,
            w as u32,
            h as u32,
            &src_u8,
            Some(runner.pool()),
            &metadata.color_encoding,
            &mut ib,
            true,
        )
        .unwrap();
        assert!(ib.is_srgb());
        assert!(!ib.is_gray());
        assert!(!ib.is_linear_srgb());
        assert!(!ib.is_jpeg());
        assert_eq!(ib.detect_real_bitdepth(), 16);
        assert_eq!(ib.xsize(), w);
        assert_eq!(ib.ysize(), h);
        // Orientation is ROTATE_90 (> 4), so oriented dimensions swap.
        assert_eq!(ib.oriented_xsize(), h);
        assert_eq!(ib.oriented_ysize(), w);

        let mut dst_u8 = vec![0u8; stride_u8 * h];
        let dst_len = dst_u8.len();
        convert_uint_to_buffer(
            &ib,
            8,
            4,
            JxlEndianness::LITTLE,
            stride_u8,
            &mut dst_u8,
            dst_len,
            Orientation::IDENTITY,
            false,
        )
        .unwrap();
        for y in 0..h {
            assert_eq!(
                &dst_u8[y * stride_u8..y * stride_u8 + row_bytes],
                &src_u8[y * stride_u8..y * stride_u8 + row_bytes]
            );
        }

        // Deep copy via ImageBundle::copy() preserves planes, metadata, and extra fields independently.
        ib.color_transform = ColorTransform::YCBCR;
        let jpeg = JpegData {
            width: w as i32,
            height: h as i32,
            ..Default::default()
        };
        ib.jpeg_data = Some(Box::new(jpeg));
        assert!(ib.is_jpeg());
        let mut cloned = ib.copy().unwrap();
        assert!(cloned.is_jpeg());
        assert_eq!(cloned.color_transform, ColorTransform::YCBCR);
        assert_eq!(cloned.xsize(), w);
        assert_eq!(cloned.ysize(), h);
        cloned.jpeg_data = None;
        // Mutating cloned alpha/color must not affect original.
        cloned.color_mut().plane_row_mut(0, 0)[0] = -1.0;
        cloned.alpha_mut().unwrap().row_mut(0)[0] = -1.0;
        assert_ne!(ib.color().plane_row(0, 0)[0], -1.0);
        assert_ne!(ib.alpha().unwrap().row(0)[0], -1.0);

        // ShrinkTo shrinks color and extra channels together.
        cloned.shrink_to(3, 2).unwrap();
        assert_eq!(cloned.xsize(), 3);
        assert_eq!(cloned.ysize(), 2);
        assert_eq!(cloned.alpha().unwrap().xsize(), 3);
        assert_eq!(cloned.alpha().unwrap().ysize(), 2);

        // ClearExtraChannels empties extra channels cleanly.
        cloned.clear_extra_channels();
        assert!(!cloned.has_extra_channels());

        // SetAlpha with RGB-only input (set_alpha = true, num_channels = 3) fills opaque 1.0 alpha.
        let format_rgb_f32 = JxlPixelFormat {
            num_channels: 3,
            data_type: JxlDataType::FLOAT,
            endianness: JxlEndianness::BIG,
            align: 0,
        };
        let mut src_f32 = Vec::with_capacity(w * h * 3 * 4);
        for i in 0..(w * h * 3) {
            let v = (i as f32) * 0.01;
            src_f32.extend_from_slice(&v.to_be_bytes());
        }
        let mut ib_opaque = ImageBundle::new_in(mm, Some(&metadata));
        convert_from_external_bundle(
            &src_f32,
            w,
            h,
            &metadata.color_encoding,
            32,
            format_rgb_f32,
            None,
            &mut ib_opaque,
            true,
        )
        .unwrap();
        for y in 0..h {
            assert!(
                ib_opaque.alpha().unwrap().row(y)[..w]
                    .iter()
                    .all(|&a| a == 1.0)
            );
        }
        let mut out_f32 = vec![0u8; src_f32.len()];
        let out_f32_len = out_f32.len();
        convert_float_channels_to_buffer(
            &[
                Some(ib_opaque.color().plane(0)),
                Some(ib_opaque.color().plane(1)),
                Some(ib_opaque.color().plane(2)),
            ],
            32,
            JxlEndianness::BIG,
            w * 12,
            &mut out_f32,
            out_f32_len,
            Orientation::IDENTITY,
        )
        .unwrap();
        assert_eq!(out_f32, src_f32);

        // Grayscale import replicates plane 0 into planes 1 and 2.
        let gray_meta = ImageMetadata {
            color_encoding: ColorEncoding::linear_srgb(true).clone(),
            ..Default::default()
        };
        let gray_fmt = JxlPixelFormat {
            num_channels: 1,
            data_type: JxlDataType::UINT16,
            endianness: JxlEndianness::LITTLE,
            align: 0,
        };
        let gray_src: Vec<u8> = (0..(w * h))
            .flat_map(|i| (((i * 257) & 0xFFFF) as u16).to_le_bytes())
            .collect();
        let mut gray_ib = ImageBundle::new_in(mm, Some(&gray_meta));
        buffer_to_image_bundle(
            &gray_fmt,
            w as u32,
            h as u32,
            &gray_src,
            None,
            &gray_meta.color_encoding,
            &mut gray_ib,
            false,
        )
        .unwrap();
        assert!(gray_ib.is_gray());
        assert!(gray_ib.is_linear_srgb());
        for y in 0..h {
            assert_eq!(
                &gray_ib.color().plane_row(0, y)[..w],
                &gray_ib.color().plane_row(1, y)[..w]
            );
            assert_eq!(
                &gray_ib.color().plane_row(0, y)[..w],
                &gray_ib.color().plane_row(2, y)[..w]
            );
        }

        // BufferToImageF standalone plane helper.
        let mut plane = Plane::<f32>::create_in(w, h, 0, mm).unwrap();
        buffer_to_image_f(&gray_fmt, w, h, &gray_src, None, &mut plane).unwrap();
        for y in 0..h {
            assert_eq!(&plane.row(y)[..w], &gray_ib.color().plane_row(0, y)[..w]);
        }

        // SetAlpha error when metadata has no alpha channel.
        let alpha_plane = Plane::<f32>::create_in(w, h, 0, mm).unwrap();
        assert_eq!(
            gray_ib.set_alpha(alpha_plane),
            Err(StatusCode::GenericError)
        );
    }

    assert_eq!(alloc_state.live_bytes(), 0);
}

// ---------------------------------------------------------------------------
// 4. Diagnostics and debug dumps
// ---------------------------------------------------------------------------

struct DebugDumpRecord {
    label: String,
    xsize: usize,
    ysize: usize,
    color: JxlColorEncoding,
    pixels: Vec<u16>,
}

unsafe extern "C" fn record_debug_image(
    opaque: *mut c_void,
    label: *const c_char,
    xsize: usize,
    ysize: usize,
    color: *const JxlColorEncoding,
    pixels: *const u16,
) {
    // SAFETY: `opaque` points to `Vec<DebugDumpRecord>`, `label` is a valid C
    // string, `color` is valid, and `pixels` has `3 * xsize * ysize` words.
    unsafe {
        let records = &mut *opaque.cast::<Vec<DebugDumpRecord>>();
        let label = CStr::from_ptr(label).to_string_lossy().into_owned();
        let slice = std::slice::from_raw_parts(pixels, 3 * xsize * ysize);
        records.push(DebugDumpRecord {
            label,
            xsize,
            ysize,
            color: (*color).clone(),
            pixels: slice.to_vec(),
        });
    }
}

#[test]
fn debug_image_dumps_and_diagnostics_match_upstream() {
    let mut cparams = CompressParams::default();
    assert!(!want_debug_output(&cparams));

    // No-op when callback is absent.
    let img_f = Image3F::create(2, 2).unwrap();
    // SAFETY: Callback is `None`.
    unsafe {
        dump_image_f32(&cparams, "noop", &img_f).unwrap();
    }

    let mut records: Vec<DebugDumpRecord> = Vec::new();
    cparams.debug_image = Some(record_debug_image);
    cparams.debug_image_opaque = (&raw mut records).cast::<c_void>();
    assert!(want_debug_output(&cparams));

    let mut img_u8 = Image3B::create(2, 1).unwrap();
    img_u8.plane_row_mut(0, 0)[0] = 255;
    img_u8.plane_row_mut(1, 0)[0] = 0;
    img_u8.plane_row_mut(2, 0)[0] = 255;
    img_u8.plane_row_mut(0, 0)[1] = 0;
    img_u8.plane_row_mut(1, 0)[1] = 255;
    img_u8.plane_row_mut(2, 0)[1] = 0;

    let mut plane_f = Plane::<f32>::create(3, 1).unwrap();
    plane_f.row_mut(0)[0] = -2.0;
    plane_f.row_mut(0)[1] = 0.0;
    plane_f.row_mut(0)[2] = 2.0;

    let mut plane_u8 = Plane::<u8>::create(2, 1).unwrap();
    plane_u8.row_mut(0)[0] = 42;
    plane_u8.row_mut(0)[1] = 42; // constant plane -> min == max -> all zeros

    let mut xyb = Image3F::create(1, 1).unwrap();
    xyb.plane_row_mut(0, 0)[0] = 0.0;
    xyb.plane_row_mut(1, 0)[0] = 0.5;
    xyb.plane_row_mut(2, 0)[0] = 0.5;

    // SAFETY: `records` stays alive for all dump calls and `record_debug_image`
    // obeys `JxlDebugImageCallback`.
    unsafe {
        dump_image_f32(&cparams, "f32_zero", &img_f).unwrap();
        dump_image_u8(&cparams, "u8_rgb", &img_u8).unwrap();
        dump_xyb_image(&cparams, "xyb_mid", &xyb).unwrap();
        dump_plane_normalized_f32(&cparams, "norm_f32", &plane_f).unwrap();
        dump_plane_normalized_u8(&cparams, "norm_u8_const", &plane_u8).unwrap();
    }

    assert_eq!(records.len(), 5);
    assert_eq!(records[0].label, "f32_zero");
    assert_eq!((records[0].xsize, records[0].ysize), (2, 2));
    assert!(records[0].pixels.iter().all(|&w| w == 0));

    assert_eq!(records[1].label, "u8_rgb");
    assert_eq!(records[1].pixels, vec![0xFFFF, 0, 0xFFFF, 0, 0xFFFF, 0]);
    assert_eq!(
        records[1].color.transfer_function,
        ColorEncoding::srgb(false).to_external().transfer_function
    );

    assert_eq!(records[2].label, "xyb_mid");
    assert_eq!(
        records[2].color.transfer_function,
        ColorEncoding::linear_srgb(false)
            .to_external()
            .transfer_function
    );

    assert_eq!(records[3].label, "norm_f32");
    // Pixel 0 -> 0, Pixel 2 -> 255 -> 0xFFFF.
    assert_eq!(records[3].pixels[0], 0);
    assert_eq!(records[3].pixels[6], 0xFFFF);

    assert_eq!(records[4].label, "norm_u8_const");
    assert!(records[4].pixels.iter().all(|&w| w == 0));
}

#[test]
fn diagnostic_formatters_match_upstream_strings() {
    // AuxOut::layer_name + format_summary
    let expected_names = [
        (LayerType::Header, "Headers"),
        (LayerType::Toc, "TOC"),
        (LayerType::Dictionary, "Patches"),
        (LayerType::Splines, "Splines"),
        (LayerType::Noise, "Noise"),
        (LayerType::Quant, "Quantizer"),
        (LayerType::ModularTree, "ModularTree"),
        (LayerType::ModularGlobal, "ModularGlobal"),
        (LayerType::Dc, "DC"),
        (LayerType::ModularDcGroup, "ModularDcGroup"),
        (LayerType::ControlFields, "ControlFields"),
        (LayerType::Order, "CoeffOrder"),
        (LayerType::Ac, "ACHistograms"),
        (LayerType::AcTokens, "ACTokens"),
        (LayerType::ModularAcGroup, "ModularAcGroup"),
    ];
    assert_eq!(expected_names.len(), NUM_IMAGE_LAYERS);
    for (layer, name) in expected_names {
        assert_eq!(layer_name(layer), name);
    }
    let mut aux = AuxOut::default();
    assert_eq!(aux.format_summary(0), "");
    aux.num_butteraugli_iters = 4;
    aux.layers[LayerType::Header as usize] = LayerTotals {
        num_clustered_histograms: 0,
        extra_bits: 0,
        histogram_bits: 0,
        total_bits: 80,
        clustered_entropy: 0.0,
    };
    aux.layers[LayerType::AcTokens as usize] = LayerTotals {
        num_clustered_histograms: 4,
        extra_bits: 16,
        histogram_bits: 24,
        total_bits: 320,
        clustered_entropy: 40.0,
    };
    let summary = aux.format_summary(2);
    assert!(summary.contains("Average butteraugli iters:       2.00\n"));
    assert!(summary.contains("Total layer bits Headers   \t 20.000000%        80\n"));
    assert!(summary.contains("Total layer bits ACTokens  \t 80.000000%       320   [c/i:  2.00 | hst:       3 | ex:       2 | h+c+e:      10.000]\n"));
    assert!(summary.contains("Total image size                  400"));

    // Quantizer::format_quantization_map
    let dequant = DequantMatrices::default();
    let quantizer = Quantizer::with_values(&dequant, 32, 65536);
    let mut rqf = ImageI::create(2, 2).unwrap();
    rqf.row_mut(0)[0] = 1;
    rqf.row_mut(0)[1] = 12;
    rqf.row_mut(1)[0] = 123;
    rqf.row_mut(1)[1] = 5;
    assert_eq!(
        quantizer.format_quantization_map(&rqf),
        "Global scale: 65536 (1.0000000)\nDC quant: 32\nAC quantization Map:\n   1  12\n 123   5\n"
    );

    // ImageMetadata / BitDepth / ExtraChannelInfo / CodecMetadata::debug_string
    let mut codec_meta = CodecMetadata::default();
    codec_meta.size.set(64, 32).unwrap();
    codec_meta.m.set_float16_samples();
    codec_meta.m.set_alpha_bits(8, true);
    codec_meta.m.orientation = Orientation::ROTATE_90.0;
    assert_eq!(codec_meta.m.bit_depth.debug_string(), "F16.5");
    assert_eq!(
        codec_meta.m.extra_channel_info[0].debug_string(),
        "Alpha(premul) U8 shift: 0"
    );
    let cm_str = codec_meta.debug_string();
    assert!(cm_str.starts_with("64x32 F16.5 xyb encoded "));
    assert!(cm_str.contains("extra channels: (Alpha(premul) U8 shift: 0)"));
    assert!(cm_str.ends_with(" orientation: 6"));
    let depth_ec = ExtraChannelInfo {
        channel_type: ExtraChannel::DEPTH,
        dim_shift: 2,
        ..Default::default()
    };
    assert_eq!(depth_ec.debug_string(), "Depth U8 shift: 2");
    assert_eq!(
        BitDepth {
            floating_point_sample: false,
            bits_per_sample: 12,
            exponent_bits_per_sample: 0
        }
        .debug_string(),
        "U12"
    );

    // FrameHeader / Passes / BlendingInfo / YCbCrChromaSubsampling::debug_string
    let mut cs = YCbCrChromaSubsampling::default();
    assert_eq!(cs.debug_string(), "444");
    cs.set(&[2, 1, 1], &[2, 1, 1]).unwrap();
    assert_eq!(cs.debug_string(), "420");
    cs.set(&[2, 1, 1], &[1, 1, 1]).unwrap();
    assert_eq!(cs.debug_string(), "422");
    cs.set(&[1, 1, 1], &[2, 1, 1]).unwrap();
    assert_eq!(cs.debug_string(), "440");

    let mut passes = Passes {
        num_passes: 3,
        num_downsample: 2,
        ..Default::default()
    };
    passes.last_pass[0] = 0;
    passes.downsample[0] = 4;
    passes.last_pass[1] = 1;
    passes.downsample[1] = 2;
    passes.shift[0] = 2;
    passes.shift[1] = 1;
    assert_eq!(passes.debug_string(), "p=3,ds=0:4;1:2,shifts=2;1;0");

    let bi = BlendingInfo {
        mode: BlendMode::BLEND,
        nonserialized_num_extra_channels: 1,
        alpha_channel: 0,
        clamp: true,
        source: 2,
        ..Default::default()
    };
    assert_eq!(bi.debug_string(), "Blend,alpha=0,clamp=1,source=2");

    let mut fh = FrameHeader::new(Some(&codec_meta));
    fh.encoding = FrameEncoding::VAR_DCT;
    fh.frame_type = FrameType::REGULAR;
    fh.flags = FLAG_NOISE | FLAG_PATCHES | FLAG_SPLINES | FLAG_USE_DC_FRAME;
    fh.color_transform = ColorTransform::XYB;
    fh.x_qm_scale = 3;
    fh.b_qm_scale = 2;
    fh.passes = passes;
    fh.custom_size_or_origin = true;
    fh.frame_size = FrameSize {
        xsize: 32,
        ysize: 16,
    };
    fh.frame_origin = FrameOrigin { x0: 4, y0: -2 };
    fh.upsampling = 2;
    fh.loop_filter.gab = true;
    fh.loop_filter.epf_iters = 2;
    fh.animation_frame.duration = 10;
    fh.blending_info = bi.clone();
    fh.extra_channel_blending_info = vec![bi];
    fh.save_as_reference = 1;
    fh.save_before_color_transform = false;
    fh.is_last = true;
    assert_eq!(
        fh.debug_string(),
        "VarDCT,Regular,Noise|Patches|Splines|UseDcFrame,XYB,qm=3;2,p=3,ds=0:4;1:2,shifts=2;1;0,xs=32,ys=16,x0=4,y0=-2,up=2,Gaborish,epf=2,dur=10,Blend,alpha=0,clamp=1,source=2[Blend,alpha=0,clamp=1,source=2],ref=1,after_ct,last"
    );

    // Modular Image::debug_string
    let mut mod_img = ModularImage::create(16, 8, 8, 0).unwrap();
    mod_img
        .channel
        .push(ModularChannel::create_with_shifts(4, 1, -1, -1).unwrap());
    mod_img
        .channel
        .push(ModularChannel::create_with_shifts(16, 8, 0, 0).unwrap());
    mod_img.nb_meta_channels = 1;
    assert_eq!(
        mod_img.debug_string(),
        "16x8, depth: 8, channels: 4x1(shift: -1,-1)* 16x8(shift: 0,0)"
    );

    // ModularStreamId::debug_string
    assert_eq!(ModularStreamId::global().debug_string(), "ModularGlobal");
    assert_eq!(
        ModularStreamId::var_dct_dc(3).debug_string(),
        "VarDCTDC group 3"
    );
    assert_eq!(
        ModularStreamId::modular_dc(1).debug_string(),
        "ModularDC group 1"
    );
    assert_eq!(
        ModularStreamId::ac_metadata(2).debug_string(),
        "ACMeta group 2"
    );
    assert_eq!(
        ModularStreamId::quant_table(4).unwrap().debug_string(),
        "QuantTable 4"
    );
    assert_eq!(
        ModularStreamId::modular_ac(5, 2).debug_string(),
        "ModularAC group 5 pass 2"
    );
}
