// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! The exported C ABI of `lib/include/jxl/encode.h` and `lib/include/jxl/stats.h`:
//! every `JXL_EXPORT` function that `lib/jxl/encode.cc` defines (49 functions
//! from `encode.h` and 4 functions from `stats.h`), under its original unmangled
//! name, forwarding to the Rust port in `jxl::jxl::encode`.
//!
//! The wrappers translate only representation: raw C pointers become the Rust
//! references and slices of the ported functions, which perform all of the
//! original's argument checks in its order. Structs crossing the boundary are
//! the `#[repr(C)]` header types; their layouts are asserted below for both
//! 64-bit (LP64 / LLP64) and 32-bit (ILP32 / wasm32) targets and compared with
//! the pinned headers by the test oracle.
//!
//! Language-required deviations, each local to its representation:
//! - The source dereferences `enc` and `frame_settings` without a check (except
//!   `JxlEncoderDestroy(nullptr)`, `JxlEncoderStatsDestroy(nullptr)`,
//!   `JxlEncoderCollectStats(_, nullptr)`, `JxlEncoderStatsGet(nullptr, _)`,
//!   and `JxlEncoderStatsMerge` with either argument null). A null pointer
//!   where the source dereferences therefore panics, which aborts at the C
//!   boundary, instead of being undefined.
//! - An exported call borrows its encoder exclusively, or shared for a `const
//!   JxlEncoder*` getter, for the whole call. Reentering the same encoder from
//!   one of its callbacks (memory manager, parallel runner, output processor,
//!   chunked input source, CMS, or debug image callback) on the calling thread
//!   would alias that borrow, so it aborts.
//! - A panic, which the source does not have, cannot unwind into C: the
//!   `extern "C"` boundary aborts the process.
//!
//! The runner functions of `thread_parallel_runner.h` and
//! `resizable_parallel_runner.h`, which the original exports from its separate
//! `jxl_threads` library, are exported by [`crate::threads`]. The decoder
//! functions of `decode.h` are exported by [`crate::decode`].

use jxl::abi_internals::frame_settings_encoder;
use jxl::jxl::base::data_parallel::JxlParallelRunner;
use jxl::jxl::cms_interface::JxlCmsInterface;
use jxl::jxl::codestream_header::{
    JxlBasicInfo, JxlBlendInfo, JxlExtraChannelInfo, JxlExtraChannelType, JxlFrameHeader,
};
use jxl::jxl::color_encoding::JxlColorEncoding;
use jxl::jxl::encode::{
    self, JxlChunkedFrameInputSource, JxlDebugImageCallback, JxlEncoder, JxlEncoderError,
    JxlEncoderFrameSettingId, JxlEncoderFrameSettings, JxlEncoderOutputProcessor, JxlEncoderStats,
    JxlEncoderStatsKey, JxlEncoderStatus,
};
use jxl::jxl::memory_manager::JxlMemoryManager;
use jxl::jxl::types::{JxlBitDepth, JxlPixelFormat};
use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::mem::{align_of, offset_of, size_of};

// ---------------------------------------------------------------------------
// Layouts of the encoder-specific public structs and enums on the supported
// 64-bit (LP64 / LLP64) and 32-bit (ILP32 / wasm32) targets, as measured from
// the pinned headers by the test oracle and cross-checked with Clang.
// Shared structs (`JxlBasicInfo`, `JxlFrameHeader`, `JxlBlendInfo`,
// `JxlExtraChannelInfo`, `JxlColorEncoding`, `JxlPixelFormat`, `JxlBitDepth`,
// `JxlMemoryManager`, `JxlCmsInterface`, `JxlBoxType`) are asserted in
// `decode_abi.rs`.

macro_rules! assert_c_layout {
    ($ty:ty, $size:expr, $align:expr $(, $($field:ident).+ = $offset:expr)* $(,)?) => {
        const _: () = {
            assert!(size_of::<$ty>() == $size);
            assert!(align_of::<$ty>() == $align);
            $(assert!(offset_of!($ty, $($field).+) == $offset);)*
        };
    };
}

mod layouts {
    use super::*;

    // Every encoder/stats public enum is a 32-bit integer carrier.
    assert_c_layout!(JxlEncoderStatus, 4, 4);
    assert_c_layout!(JxlEncoderError, 4, 4);
    assert_c_layout!(JxlEncoderFrameSettingId, 4, 4);
    assert_c_layout!(JxlEncoderStatsKey, 4, 4);

    #[cfg(target_pointer_width = "64")]
    mod ptr64 {
        use super::*;

        assert_c_layout!(
            JxlEncoderOutputProcessor,
            40,
            8,
            opaque = 0,
            get_buffer = 8,
            release_buffer = 16,
            seek = 24,
            set_finalized_position = 32,
        );
        assert_c_layout!(
            JxlChunkedFrameInputSource,
            48,
            8,
            opaque = 0,
            get_color_channels_pixel_format = 8,
            get_color_channel_data_at = 16,
            get_extra_channel_pixel_format = 24,
            get_extra_channel_data_at = 32,
            release_buffer = 40,
        );
    }

    #[cfg(target_pointer_width = "32")]
    mod ptr32 {
        use super::*;

        assert_c_layout!(
            JxlEncoderOutputProcessor,
            20,
            4,
            opaque = 0,
            get_buffer = 4,
            release_buffer = 8,
            seek = 12,
            set_finalized_position = 16,
        );
        assert_c_layout!(
            JxlChunkedFrameInputSource,
            24,
            4,
            opaque = 0,
            get_color_channels_pixel_format = 4,
            get_color_channel_data_at = 8,
            get_extra_channel_pixel_format = 12,
            get_extra_channel_data_at = 16,
            release_buffer = 20,
        );
    }
}

// ---------------------------------------------------------------------------
// Encoder borrows.

thread_local! {
    /// The encoders whose exported calls are active on this thread.
    static ACTIVE_ENCODERS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Marks an encoder as borrowed by an exported call on this thread.
struct ActiveEncoder(usize);

impl ActiveEncoder {
    fn enter(enc: *const JxlEncoder) -> Self {
        assert!(!enc.is_null(), "the source dereferences enc");
        let address = enc as usize;
        ACTIVE_ENCODERS.with(|active| {
            let mut active = active.borrow_mut();
            assert!(
                !active.contains(&address),
                "a callback reentered the encoder that invoked it"
            );
            active.push(address);
        });
        Self(address)
    }
}

impl Drop for ActiveEncoder {
    fn drop(&mut self) {
        ACTIVE_ENCODERS.with(|active| {
            let mut active = active.borrow_mut();
            let last = active.pop();
            debug_assert_eq!(last, Some(self.0));
        });
    }
}

/// Runs `f` with the exclusively borrowed encoder.
///
/// # Safety
/// `enc` is null or a live encoder from JxlEncoderCreate that no other thread
/// uses during the call.
unsafe fn with_encoder<R>(enc: *mut JxlEncoder, f: impl FnOnce(&mut JxlEncoder) -> R) -> R {
    let _active = ActiveEncoder::enter(enc);
    // SAFETY: The caller passes a live, non-null (checked above) encoder that
    // no other thread uses. ActiveEncoder excludes a reentrant call on this
    // thread, so no other reference to the encoder exists while `f` runs.
    f(unsafe { &mut *enc })
}

/// Runs `f` with the shared encoder of a `const JxlEncoder*` getter.
///
/// # Safety
/// As for [`with_encoder`].
unsafe fn with_encoder_ref<R>(enc: *const JxlEncoder, f: impl FnOnce(&JxlEncoder) -> R) -> R {
    let _active = ActiveEncoder::enter(enc);
    // SAFETY: As in with_encoder: the encoder is live and non-null, and no
    // exclusive borrow of it is active on this or another thread.
    f(unsafe { &*enc })
}

/// Runs `f` with `frame_settings` after marking its owning encoder active.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate
/// whose owning encoder is live and not used on another thread during the call.
unsafe fn with_settings<R>(
    frame_settings: *const JxlEncoderFrameSettings,
    f: impl FnOnce() -> R,
) -> R {
    assert!(
        !frame_settings.is_null(),
        "the source dereferences frame_settings"
    );
    // SAFETY: `frame_settings` is non-null and live per caller contract.
    let enc = unsafe { frame_settings_encoder(frame_settings) };
    let _active = ActiveEncoder::enter(enc);
    f()
}

// ---------------------------------------------------------------------------
// Exported functions, in the order of encode.h (49 functions).

/// JxlEncoderVersion.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub extern "C" fn JxlEncoderVersion() -> u32 {
    encode::jxl_encoder_version()
}

/// JxlEncoderCreate.
///
/// # Safety
/// A non-null `memory_manager` is readable and its callbacks obey
/// memory_manager.h for the encoder's lifetime, never unwind and never
/// reenter the encoder.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderCreate(
    memory_manager: *const JxlMemoryManager,
) -> *mut JxlEncoder {
    // SAFETY: Forwards the caller's memory manager contract.
    unsafe { encode::jxl_encoder_create(memory_manager) }
}

/// JxlEncoderReset.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderReset(enc: *mut JxlEncoder) {
    // SAFETY: The caller's encoder contract.
    unsafe { with_encoder(enc, encode::jxl_encoder_reset) }
}

/// JxlEncoderDestroy.
///
/// # Safety
/// `enc` is null or a live encoder from JxlEncoderCreate that is not used
/// again.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderDestroy(enc: *mut JxlEncoder) {
    if enc.is_null() {
        return;
    }
    // The memory manager's free callback runs during destruction and must not
    // reenter the encoder either.
    let _active = ActiveEncoder::enter(enc);
    // SAFETY: The caller transfers the live encoder, which no other reference
    // aliases (see ActiveEncoder).
    unsafe { encode::jxl_encoder_destroy(enc) }
}

/// JxlEncoderSetCms.
///
/// # Safety
/// `enc` is a live encoder. Every callback and opaque pointer of `cms` obeys
/// cms_interface.h whenever the encoder invokes it.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetCms(enc: *mut JxlEncoder, cms: JxlCmsInterface) {
    // SAFETY: The caller's encoder and CMS contracts.
    unsafe { with_encoder(enc, |enc| encode::jxl_encoder_set_cms(enc, cms)) }
}

/// JxlEncoderSetParallelRunner.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate. A non-null `parallel_runner`
/// and `parallel_runner_opaque` obey parallel_runner.h until the encoder is
/// reset, destroyed or given another runner: the runner calls the supplied
/// init and data functions only with the supplied opaque value, only during
/// that runner call, and never unwinds.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetParallelRunner(
    enc: *mut JxlEncoder,
    parallel_runner: Option<JxlParallelRunner>,
    parallel_runner_opaque: *mut c_void,
) -> JxlEncoderStatus {
    // SAFETY: The caller's encoder and runner contracts.
    unsafe {
        with_encoder(enc, |enc| {
            encode::jxl_encoder_set_parallel_runner(enc, parallel_runner, parallel_runner_opaque)
        })
    }
}

/// JxlEncoderGetError.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderGetError(enc: *mut JxlEncoder) -> JxlEncoderError {
    // SAFETY: The caller's encoder contract.
    unsafe { with_encoder_ref(enc, encode::jxl_encoder_get_error) }
}

/// JxlEncoderProcessOutput.
///
/// # Safety
/// `enc` is a live encoder. `next_out` and `avail_out` are valid, non-null
/// pointers, `*next_out` points to `*avail_out` writable bytes disjoint from
/// the encoder, and any callbacks installed on the encoder obey their
/// contracts and never unwind or reenter the encoder.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderProcessOutput(
    enc: *mut JxlEncoder,
    next_out: *mut *mut u8,
    avail_out: *mut usize,
) -> JxlEncoderStatus {
    assert!(!next_out.is_null(), "the source dereferences next_out");
    assert!(!avail_out.is_null(), "the source dereferences avail_out");
    // SAFETY: The caller's encoder and output pointer contracts.
    unsafe {
        with_encoder(enc, |enc| {
            encode::jxl_encoder_process_output(enc, next_out, avail_out)
        })
    }
}

/// JxlEncoderSetFrameHeader.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
/// `frame_header` is a non-null, readable, initialized JxlFrameHeader.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetFrameHeader(
    frame_settings: *mut JxlEncoderFrameSettings,
    frame_header: *const JxlFrameHeader,
) -> JxlEncoderStatus {
    assert!(
        !frame_header.is_null(),
        "the source dereferences frame_header"
    );
    // SAFETY: The caller's frame-settings and frame-header contracts.
    unsafe {
        with_settings(frame_settings, || {
            encode::jxl_encoder_set_frame_header(frame_settings, &*frame_header)
        })
    }
}

/// JxlEncoderSetExtraChannelBlendInfo.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
/// `blend_info` is a non-null, readable, initialized JxlBlendInfo.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetExtraChannelBlendInfo(
    frame_settings: *mut JxlEncoderFrameSettings,
    index: usize,
    blend_info: *const JxlBlendInfo,
) -> JxlEncoderStatus {
    assert!(!blend_info.is_null(), "the source dereferences blend_info");
    // SAFETY: The caller's frame-settings and blend-info contracts.
    unsafe {
        with_settings(frame_settings, || {
            encode::jxl_encoder_set_extra_channel_blend_info(frame_settings, index, &*blend_info)
        })
    }
}

/// JxlEncoderSetFrameName.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
/// A non-null `frame_name` points to a null-terminated C string.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetFrameName(
    frame_settings: *mut JxlEncoderFrameSettings,
    frame_name: *const c_char,
) -> JxlEncoderStatus {
    // SAFETY: The caller's frame-settings and C-string contracts.
    unsafe {
        with_settings(frame_settings, || {
            let name = if frame_name.is_null() {
                None
            } else {
                Some(CStr::from_ptr(frame_name))
            };
            encode::jxl_encoder_set_frame_name(frame_settings, name)
        })
    }
}

/// JxlEncoderSetFrameBitDepth.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
/// `bit_depth` is a non-null, readable, initialized JxlBitDepth.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetFrameBitDepth(
    frame_settings: *mut JxlEncoderFrameSettings,
    bit_depth: *const JxlBitDepth,
) -> JxlEncoderStatus {
    assert!(!bit_depth.is_null(), "the source dereferences bit_depth");
    // SAFETY: The caller's frame-settings and bit-depth contracts.
    unsafe {
        with_settings(frame_settings, || {
            encode::jxl_encoder_set_frame_bit_depth(frame_settings, &*bit_depth)
        })
    }
}

/// JxlEncoderAddJPEGFrame.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
/// When `size` is nonzero, `buffer` is readable for `size` initialized bytes.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderAddJPEGFrame(
    frame_settings: *const JxlEncoderFrameSettings,
    buffer: *const u8,
    size: usize,
) -> JxlEncoderStatus {
    // SAFETY: The caller's frame-settings and input buffer contracts.
    unsafe {
        with_settings(frame_settings, || {
            let bytes = if size == 0 {
                &[][..]
            } else {
                assert!(!buffer.is_null(), "the source dereferences buffer");
                std::slice::from_raw_parts(buffer, size)
            };
            encode::jxl_encoder_add_jpeg_frame(frame_settings, bytes)
        })
    }
}

/// JxlEncoderAddImageFrame.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
/// `pixel_format` is a non-null, readable, initialized JxlPixelFormat. When
/// `buffer` is non-null and `size` is nonzero, `buffer` is readable for `size`
/// initialized bytes.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderAddImageFrame(
    frame_settings: *const JxlEncoderFrameSettings,
    pixel_format: *const JxlPixelFormat,
    buffer: *const c_void,
    size: usize,
) -> JxlEncoderStatus {
    assert!(
        !pixel_format.is_null(),
        "the source dereferences pixel_format"
    );
    // SAFETY: The caller's frame-settings, format and input buffer contracts.
    unsafe {
        with_settings(frame_settings, || {
            let bytes = if buffer.is_null() {
                None
            } else if size == 0 {
                Some(&[][..])
            } else {
                Some(std::slice::from_raw_parts(buffer.cast::<u8>(), size))
            };
            encode::jxl_encoder_add_image_frame(frame_settings, &*pixel_format, bytes)
        })
    }
}

/// JxlEncoderSetOutputProcessor.
///
/// # Safety
/// `enc` is a live encoder. The callbacks and opaque pointer of
/// `output_processor` obey encode.h until the encoder is reset or destroyed
/// and never unwind or reenter the encoder.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetOutputProcessor(
    enc: *mut JxlEncoder,
    output_processor: JxlEncoderOutputProcessor,
) -> JxlEncoderStatus {
    // SAFETY: The caller's encoder and output-processor contracts.
    unsafe {
        with_encoder(enc, |enc| {
            encode::jxl_encoder_set_output_processor(enc, output_processor)
        })
    }
}

/// JxlEncoderFlushInput.
///
/// # Safety
/// `enc` is a live encoder whose registered output processor and callbacks
/// obey their contracts and never unwind or reenter the encoder.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderFlushInput(enc: *mut JxlEncoder) -> JxlEncoderStatus {
    // SAFETY: The caller's encoder and callback contracts.
    unsafe { with_encoder(enc, encode::jxl_encoder_flush_input) }
}

/// JxlEncoderAddChunkedFrame.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
/// The callbacks and opaque pointer of `chunked_frame_input` obey encode.h
/// until the frame is encoded or the encoder is reset/destroyed, and never
/// unwind or reenter the encoder.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderAddChunkedFrame(
    frame_settings: *const JxlEncoderFrameSettings,
    is_last_frame: c_int,
    chunked_frame_input: JxlChunkedFrameInputSource,
) -> JxlEncoderStatus {
    // SAFETY: The caller's frame-settings and chunked-input contracts.
    unsafe {
        with_settings(frame_settings, || {
            encode::jxl_encoder_add_chunked_frame(
                frame_settings,
                is_last_frame,
                chunked_frame_input,
            )
        })
    }
}

/// JxlEncoderSetExtraChannelBuffer.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
/// `pixel_format` is a non-null, readable, initialized JxlPixelFormat. When
/// `buffer` is non-null and `size` is nonzero, `buffer` is readable for `size`
/// initialized bytes.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetExtraChannelBuffer(
    frame_settings: *const JxlEncoderFrameSettings,
    pixel_format: *const JxlPixelFormat,
    buffer: *const c_void,
    size: usize,
    index: u32,
) -> JxlEncoderStatus {
    assert!(
        !pixel_format.is_null(),
        "the source dereferences pixel_format"
    );
    // SAFETY: The caller's frame-settings, format and input buffer contracts.
    unsafe {
        with_settings(frame_settings, || {
            let bytes = if buffer.is_null() {
                None
            } else if size == 0 {
                Some(&[][..])
            } else {
                Some(std::slice::from_raw_parts(buffer.cast::<u8>(), size))
            };
            encode::jxl_encoder_set_extra_channel_buffer(
                frame_settings,
                &*pixel_format,
                bytes,
                index,
            )
        })
    }
}

/// JxlEncoderAddBox. The `const JxlBoxType` array parameter decays to a pointer
/// to its first byte, as in C.
///
/// # Safety
/// `enc` is a live encoder. `box_type` is readable for four bytes. When `size`
/// is nonzero, `contents` is readable for `size` initialized bytes.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderAddBox(
    enc: *mut JxlEncoder,
    box_type: *const c_char,
    contents: *const u8,
    size: usize,
    compress_box: c_int,
) -> JxlEncoderStatus {
    assert!(!box_type.is_null(), "the source dereferences type");
    // SAFETY: The caller's encoder, box-type and contents contracts. `[u8; 4]`
    // has alignment one, so the cast pointer is aligned.
    unsafe {
        with_encoder(enc, |enc| {
            let bytes = if size == 0 {
                &[][..]
            } else {
                assert!(!contents.is_null(), "the source dereferences contents");
                std::slice::from_raw_parts(contents, size)
            };
            encode::jxl_encoder_add_box(enc, &*box_type.cast::<[u8; 4]>(), bytes, compress_box)
        })
    }
}

/// JxlEncoderUseBoxes.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderUseBoxes(enc: *mut JxlEncoder) -> JxlEncoderStatus {
    // SAFETY: The caller's encoder contract.
    unsafe { with_encoder(enc, encode::jxl_encoder_use_boxes) }
}

/// JxlEncoderCloseBoxes.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderCloseBoxes(enc: *mut JxlEncoder) {
    // SAFETY: The caller's encoder contract.
    unsafe { with_encoder(enc, encode::jxl_encoder_close_boxes) }
}

/// JxlEncoderCloseFrames.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderCloseFrames(enc: *mut JxlEncoder) {
    // SAFETY: The caller's encoder contract.
    unsafe { with_encoder(enc, encode::jxl_encoder_close_frames) }
}

/// JxlEncoderCloseInput.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderCloseInput(enc: *mut JxlEncoder) {
    // SAFETY: The caller's encoder contract.
    unsafe { with_encoder(enc, encode::jxl_encoder_close_input) }
}

/// JxlEncoderSetColorEncoding.
///
/// # Safety
/// `enc` is a live encoder. `color` is a non-null, readable, initialized
/// JxlColorEncoding.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetColorEncoding(
    enc: *mut JxlEncoder,
    color: *const JxlColorEncoding,
) -> JxlEncoderStatus {
    assert!(!color.is_null(), "the source dereferences color");
    // SAFETY: The caller's encoder and color-encoding contracts.
    unsafe {
        with_encoder(enc, |enc| {
            encode::jxl_encoder_set_color_encoding(enc, &*color)
        })
    }
}

/// JxlEncoderSetICCProfile.
///
/// # Safety
/// `enc` is a live encoder. When `size` is nonzero, `icc_profile` is readable
/// for `size` initialized bytes.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetICCProfile(
    enc: *mut JxlEncoder,
    icc_profile: *const u8,
    size: usize,
) -> JxlEncoderStatus {
    // SAFETY: The caller's encoder and ICC buffer contracts.
    unsafe {
        with_encoder(enc, |enc| {
            let bytes = if size == 0 {
                &[][..]
            } else {
                assert!(
                    !icc_profile.is_null(),
                    "the source dereferences icc_profile"
                );
                std::slice::from_raw_parts(icc_profile, size)
            };
            encode::jxl_encoder_set_icc_profile(enc, bytes)
        })
    }
}

/// JxlEncoderInitBasicInfo.
///
/// # Safety
/// `info` is a non-null, aligned, writable pointer to a JxlBasicInfo. Only
/// writes reach it, so its prior contents may be uninitialized.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderInitBasicInfo(info: *mut JxlBasicInfo) {
    assert!(!info.is_null(), "the source dereferences info");
    // SAFETY: The caller supplies a writable JxlBasicInfo; only writes occur.
    encode::jxl_encoder_init_basic_info(unsafe { &mut *info });
}

/// JxlEncoderInitFrameHeader.
///
/// # Safety
/// `frame_header` is a non-null, aligned, writable pointer to a JxlFrameHeader.
/// Only writes reach it, so its prior contents may be uninitialized.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderInitFrameHeader(frame_header: *mut JxlFrameHeader) {
    assert!(
        !frame_header.is_null(),
        "the source dereferences frame_header"
    );
    // SAFETY: The caller supplies a writable JxlFrameHeader; only writes occur.
    encode::jxl_encoder_init_frame_header(unsafe { &mut *frame_header });
}

/// JxlEncoderInitBlendInfo.
///
/// # Safety
/// `blend_info` is a non-null, aligned, writable pointer to a JxlBlendInfo.
/// Only writes reach it, so its prior contents may be uninitialized.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderInitBlendInfo(blend_info: *mut JxlBlendInfo) {
    assert!(!blend_info.is_null(), "the source dereferences blend_info");
    // SAFETY: The caller supplies a writable JxlBlendInfo; only writes occur.
    encode::jxl_encoder_init_blend_info(unsafe { &mut *blend_info });
}

/// JxlEncoderSetBasicInfo.
///
/// # Safety
/// `enc` is a live encoder. `info` is a non-null, readable, initialized
/// JxlBasicInfo.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetBasicInfo(
    enc: *mut JxlEncoder,
    info: *const JxlBasicInfo,
) -> JxlEncoderStatus {
    assert!(!info.is_null(), "the source dereferences info");
    // SAFETY: The caller's encoder and basic-info contracts.
    unsafe { with_encoder(enc, |enc| encode::jxl_encoder_set_basic_info(enc, &*info)) }
}

/// JxlEncoderSetUpsamplingMode.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetUpsamplingMode(
    enc: *mut JxlEncoder,
    factor: i64,
    mode: i64,
) -> JxlEncoderStatus {
    // SAFETY: The caller's encoder contract.
    unsafe {
        with_encoder(enc, |enc| {
            encode::jxl_encoder_set_upsampling_mode(enc, factor, mode)
        })
    }
}

/// JxlEncoderInitExtraChannelInfo.
///
/// # Safety
/// `info` is a non-null, aligned, writable pointer to a JxlExtraChannelInfo.
/// Only writes reach it, so its prior contents may be uninitialized.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderInitExtraChannelInfo(
    channel_type: JxlExtraChannelType,
    info: *mut JxlExtraChannelInfo,
) {
    assert!(!info.is_null(), "the source dereferences info");
    // SAFETY: The caller supplies a writable JxlExtraChannelInfo; only writes occur.
    encode::jxl_encoder_init_extra_channel_info(channel_type, unsafe { &mut *info });
}

/// JxlEncoderSetExtraChannelInfo.
///
/// # Safety
/// `enc` is a live encoder. `info` is a non-null, readable, initialized
/// JxlExtraChannelInfo.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetExtraChannelInfo(
    enc: *mut JxlEncoder,
    index: usize,
    info: *const JxlExtraChannelInfo,
) -> JxlEncoderStatus {
    assert!(!info.is_null(), "the source dereferences info");
    // SAFETY: The caller's encoder and extra-channel-info contracts.
    unsafe {
        with_encoder(enc, |enc| {
            encode::jxl_encoder_set_extra_channel_info(enc, index, &*info)
        })
    }
}

/// JxlEncoderSetExtraChannelName.
///
/// # Safety
/// `enc` is a live encoder. When `size` is nonzero, `name` is readable for
/// `size` initialized bytes.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetExtraChannelName(
    enc: *mut JxlEncoder,
    index: usize,
    name: *const c_char,
    size: usize,
) -> JxlEncoderStatus {
    // SAFETY: The caller's encoder and name-buffer contracts.
    unsafe {
        with_encoder(enc, |enc| {
            let bytes = if size == 0 {
                &[][..]
            } else {
                assert!(!name.is_null(), "the source dereferences name");
                std::slice::from_raw_parts(name.cast::<u8>(), size)
            };
            encode::jxl_encoder_set_extra_channel_name(enc, index, bytes)
        })
    }
}

/// JxlEncoderFrameSettingsSetOption.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderFrameSettingsSetOption(
    frame_settings: *mut JxlEncoderFrameSettings,
    option: JxlEncoderFrameSettingId,
    value: i64,
) -> JxlEncoderStatus {
    // SAFETY: The caller's frame-settings contract.
    unsafe {
        with_settings(frame_settings, || {
            encode::jxl_encoder_frame_settings_set_option(frame_settings, option, value)
        })
    }
}

/// JxlEncoderFrameSettingsSetFloatOption.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderFrameSettingsSetFloatOption(
    frame_settings: *mut JxlEncoderFrameSettings,
    option: JxlEncoderFrameSettingId,
    value: f32,
) -> JxlEncoderStatus {
    // SAFETY: The caller's frame-settings contract.
    unsafe {
        with_settings(frame_settings, || {
            encode::jxl_encoder_frame_settings_set_float_option(frame_settings, option, value)
        })
    }
}

/// JxlEncoderUseContainer.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderUseContainer(
    enc: *mut JxlEncoder,
    use_container: c_int,
) -> JxlEncoderStatus {
    // SAFETY: The caller's encoder contract.
    unsafe {
        with_encoder(enc, |enc| {
            encode::jxl_encoder_use_container(enc, use_container)
        })
    }
}

/// JxlEncoderStoreJPEGMetadata.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderStoreJPEGMetadata(
    enc: *mut JxlEncoder,
    store_jpeg_metadata: c_int,
) -> JxlEncoderStatus {
    // SAFETY: The caller's encoder contract.
    unsafe {
        with_encoder(enc, |enc| {
            encode::jxl_encoder_store_jpeg_metadata(enc, store_jpeg_metadata)
        })
    }
}

/// JxlEncoderSetCodestreamLevel.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetCodestreamLevel(
    enc: *mut JxlEncoder,
    level: c_int,
) -> JxlEncoderStatus {
    // SAFETY: The caller's encoder contract.
    unsafe {
        with_encoder(enc, |enc| {
            encode::jxl_encoder_set_codestream_level(enc, level)
        })
    }
}

/// JxlEncoderGetRequiredCodestreamLevel.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderGetRequiredCodestreamLevel(enc: *const JxlEncoder) -> c_int {
    // SAFETY: The caller's encoder contract.
    unsafe { with_encoder_ref(enc, encode::jxl_encoder_get_required_codestream_level) }
}

/// JxlEncoderSetFrameLossless.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetFrameLossless(
    frame_settings: *mut JxlEncoderFrameSettings,
    lossless: c_int,
) -> JxlEncoderStatus {
    // SAFETY: The caller's frame-settings contract.
    unsafe {
        with_settings(frame_settings, || {
            encode::jxl_encoder_set_frame_lossless(frame_settings, lossless)
        })
    }
}

/// JxlEncoderSetFrameDistance.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetFrameDistance(
    frame_settings: *mut JxlEncoderFrameSettings,
    distance: f32,
) -> JxlEncoderStatus {
    // SAFETY: The caller's frame-settings contract.
    unsafe {
        with_settings(frame_settings, || {
            encode::jxl_encoder_set_frame_distance(frame_settings, distance)
        })
    }
}

/// JxlEncoderSetExtraChannelDistance.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetExtraChannelDistance(
    frame_settings: *mut JxlEncoderFrameSettings,
    index: usize,
    distance: f32,
) -> JxlEncoderStatus {
    // SAFETY: The caller's frame-settings contract.
    unsafe {
        with_settings(frame_settings, || {
            encode::jxl_encoder_set_extra_channel_distance(frame_settings, index, distance)
        })
    }
}

/// JxlEncoderDistanceFromQuality.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub extern "C" fn JxlEncoderDistanceFromQuality(quality: f32) -> f32 {
    encode::jxl_encoder_distance_from_quality(quality)
}

/// JxlEncoderFrameSettingsCreate.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate. A non-null `source` is a
/// live settings object of a live encoder.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderFrameSettingsCreate(
    enc: *mut JxlEncoder,
    source: *const JxlEncoderFrameSettings,
) -> *mut JxlEncoderFrameSettings {
    let _active = ActiveEncoder::enter(enc);
    // SAFETY: `enc` is non-null (checked above) and exclusively borrowed for
    // this call; `source` obeys the caller's contract.
    unsafe { encode::jxl_encoder_frame_settings_create(enc, source) }
}

/// JxlColorEncodingSetToSRGB.
///
/// # Safety
/// `color_encoding` is a non-null, aligned, writable pointer to a
/// JxlColorEncoding. Only writes reach it, so its prior contents may be
/// uninitialized.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlColorEncodingSetToSRGB(
    color_encoding: *mut JxlColorEncoding,
    is_gray: c_int,
) {
    assert!(
        !color_encoding.is_null(),
        "the source dereferences color_encoding"
    );
    // SAFETY: The caller supplies a writable JxlColorEncoding; only writes occur.
    encode::jxl_color_encoding_set_to_srgb(unsafe { &mut *color_encoding }, is_gray);
}

/// JxlColorEncodingSetToLinearSRGB.
///
/// # Safety
/// `color_encoding` is a non-null, aligned, writable pointer to a
/// JxlColorEncoding. Only writes reach it, so its prior contents may be
/// uninitialized.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlColorEncodingSetToLinearSRGB(
    color_encoding: *mut JxlColorEncoding,
    is_gray: c_int,
) {
    assert!(
        !color_encoding.is_null(),
        "the source dereferences color_encoding"
    );
    // SAFETY: The caller supplies a writable JxlColorEncoding; only writes occur.
    encode::jxl_color_encoding_set_to_linear_srgb(unsafe { &mut *color_encoding }, is_gray);
}

/// JxlEncoderAllowExpertOptions.
///
/// # Safety
/// `enc` is a live encoder from JxlEncoderCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderAllowExpertOptions(enc: *mut JxlEncoder) {
    // SAFETY: The caller's encoder contract.
    unsafe { with_encoder(enc, encode::jxl_encoder_allow_expert_options) }
}

/// JxlEncoderSetDebugImageCallback.
///
/// # Safety
/// `frame_settings` is a live settings object from JxlEncoderFrameSettingsCreate.
/// A non-null `callback` and `opaque` obey encode.h whenever the encoder
/// invokes them and never unwind or reenter the encoder.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderSetDebugImageCallback(
    frame_settings: *mut JxlEncoderFrameSettings,
    callback: Option<JxlDebugImageCallback>,
    opaque: *mut c_void,
) {
    // SAFETY: The caller's frame-settings and debug-callback contracts.
    unsafe {
        with_settings(frame_settings, || {
            encode::jxl_encoder_set_debug_image_callback(frame_settings, callback, opaque);
        });
    }
}

/// JxlEncoderCollectStats.
///
/// # Safety
/// When `stats` is non-null, `frame_settings` is a live settings object from
/// JxlEncoderFrameSettingsCreate and `stats` is a live object from
/// JxlEncoderStatsCreate that outlives all encoding using `frame_settings`.
#[unsafe(no_mangle)] // SAFETY: The only definition of this encode.h symbol.
pub unsafe extern "C" fn JxlEncoderCollectStats(
    frame_settings: *mut JxlEncoderFrameSettings,
    stats: *mut JxlEncoderStats,
) {
    // Matches encode.cc: returns before dereferencing `frame_settings` when
    // `stats` is null.
    if stats.is_null() {
        return;
    }
    // SAFETY: The caller's frame-settings and stats contracts.
    unsafe {
        with_settings(frame_settings, || {
            encode::jxl_encoder_collect_stats(frame_settings, stats);
        });
    }
}

// ---------------------------------------------------------------------------
// Exported functions, in the order of stats.h (4 functions).

/// JxlEncoderStatsCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this stats.h symbol.
pub extern "C" fn JxlEncoderStatsCreate() -> *mut JxlEncoderStats {
    encode::jxl_encoder_stats_create()
}

/// JxlEncoderStatsDestroy.
///
/// # Safety
/// `stats` is null or a live object from JxlEncoderStatsCreate that is not
/// used again.
#[unsafe(no_mangle)] // SAFETY: The only definition of this stats.h symbol.
pub unsafe extern "C" fn JxlEncoderStatsDestroy(stats: *mut JxlEncoderStats) {
    // SAFETY: Forwards the caller's ownership contract.
    unsafe { encode::jxl_encoder_stats_destroy(stats) }
}

/// JxlEncoderStatsGet.
///
/// # Safety
/// `stats` is null or a live object from JxlEncoderStatsCreate.
#[unsafe(no_mangle)] // SAFETY: The only definition of this stats.h symbol.
pub unsafe extern "C" fn JxlEncoderStatsGet(
    stats: *const JxlEncoderStats,
    key: JxlEncoderStatsKey,
) -> usize {
    // SAFETY: Forwards the caller's stats contract.
    unsafe { encode::jxl_encoder_stats_get(stats, key) }
}

/// JxlEncoderStatsMerge.
///
/// # Safety
/// Each non-null pointer is a live object from JxlEncoderStatsCreate, and if
/// both are non-null they do not alias.
#[unsafe(no_mangle)] // SAFETY: The only definition of this stats.h symbol.
pub unsafe extern "C" fn JxlEncoderStatsMerge(
    stats: *mut JxlEncoderStats,
    other: *const JxlEncoderStats,
) {
    // SAFETY: Forwards the caller's stats contract.
    unsafe { encode::jxl_encoder_stats_merge(stats, other) }
}
