//! Narrow, owned safe boundary to the local libjxl decoder.
//! The public decoder has no crop request; all reads reconstruct a full frame.
//! [`decode_region_into`] retains only a requested upright region of that
//! frame through the decoder's image-out callback.
//!
//! Internal to `ferrisma`: this crate follows no SemVer of its own,
//! `ferrisma` requires exactly the version released with it (an `=`
//! requirement), and any release may change this API. It is not for
//! direct use; enable the matching `ferrisma` feature instead (ADR-0040,
//! problem 7).
#![deny(clippy::undocumented_unsafe_blocks)]

use jxl::brotli::compound_dictionary::CompoundDictionaryBindings;
use jxl::brotli::instance::DecoderInstance as BrotliDecoderInstance;
use jxl::brotli::status::{
    BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT, BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT,
    BROTLI_DECODER_RESULT_SUCCESS,
};
use jxl::jxl::codestream_header::{JxlBasicInfo, JxlFrameHeader, JxlOrientation};
use jxl::jxl::color_encoding::{self as enc, JxlColorEncoding, TransferFunction as RawTransfer};
use jxl::jxl::decode::{
    self as api, JxlColorProfileTarget, JxlDecoder, JxlDecoderFrameLimits,
    JxlDecoderStatus as Status, JxlFrameLimitError,
};
use jxl::jxl::memory_manager::{JxlMemoryManager, ZeroingAllocator};
use jxl::jxl::render_pipeline::stage_from_linear::srgb_from_linear_row;
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
use jxl::threads::thread_parallel_runner::{LazyThreadParallelRunner, RunnerError};
use std::alloc::{Layout, alloc, alloc_zeroed, dealloc};
use std::ffi::c_void;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Upper bound on worker threads created for a single decode, matching the
/// workspace encoder bridges and keeping `num_worker_threads` safely within
/// libjxl's `i32` constructor parameter.
const MAX_THREADS: usize = 256;

/// Bounded streaming Brotli decompression for a JPEG XL `brob` metadata box
/// payload (such as a Brotli-compressed `xml ` XMP box, #546).
///
/// Both the decompressed output (`<= max_bytes`) and Brotli's own internal
/// allocations (decoder state, Huffman tables, and ringbuffer) are bounded:
/// internal allocations run through [`CappedMemoryManager`] with a live cap of
/// `2 * max_bytes.next_power_of_two() + 512 KiB` (enough for any valid stream
/// up to `max_bytes` even with a 24-bit window via canny ringbuffer sizing,
/// while refusing streams that attempt to allocate multi-megabyte ringbuffers
/// ahead of output).
/// Typed error returned by [`decompress_brob_streaming`], distinguishing
/// decompressed output exceeding `max_bytes` from malformed Brotli streams,
/// allocation failure, and caller sink errors (ADR-0042, ADR-0052).
#[derive(Debug)]
pub enum BrobDecompressError<E> {
    /// Decompressed output exceeded `max_bytes`.
    LimitExceeded,
    /// Input Brotli stream is empty, truncated, or structurally invalid.
    Malformed,
    /// OS OOM or internal Brotli decoder allocation cap exceeded.
    Allocation,
    /// Caller sink error (for example, engine `MemoryBudget` exhaustion).
    Sink(E),
}

/// Stream-decompress a Brotli-compressed `brob` metadata payload through an
/// 8 KiB stack buffer into `on_chunk`, distinguishing `LimitExceeded` from
/// `Malformed` without allocating an intermediate `Vec` (ADR-0052).
///
/// # Errors
/// Returns [`BrobDecompressError::LimitExceeded`] if the stream produces more
/// than `max_bytes`, [`BrobDecompressError::Malformed`] if the stream is empty,
/// truncated, or corrupt, [`BrobDecompressError::Allocation`] on allocation
/// failure, or [`BrobDecompressError::Sink`] if `on_chunk` returns an error.
pub fn decompress_brob_streaming<E>(
    compressed: &[u8],
    max_bytes: usize,
    mut on_chunk: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), BrobDecompressError<E>> {
    if compressed.is_empty() {
        return Err(BrobDecompressError::Malformed);
    }
    if max_bytes == 0 {
        return Err(BrobDecompressError::LimitExceeded);
    }
    let ring_budget = (max_bytes as u64)
        .checked_next_power_of_two()
        .unwrap_or(u64::MAX)
        .saturating_mul(2);
    let in_use_cap = ring_budget.saturating_add(512 * 1024);
    let total_cap = in_use_cap.saturating_mul(4);
    // Declared first so `decoder` drops strictly before `memory_manager` on
    // every exit path (reverse declaration order).
    let memory_manager = MemoryManagerGuard::new(in_use_cap, total_cap);
    let opaque = memory_manager.ptr.as_ptr().cast::<c_void>();
    // SAFETY: `capped_alloc`/`capped_free` satisfy Brotli's allocator contract
    // (non-unwinding, atomic-only, heap-pinned `CappedMemoryManager`), and
    // `decoder` is dropped strictly before `memory_manager`.
    let Some(mut decoder) =
        (unsafe { BrotliDecoderInstance::create(Some(capped_alloc), Some(capped_free), opaque) })
    else {
        return Err(BrobDecompressError::Allocation);
    };

    let bindings = CompoundDictionaryBindings::default();
    let mut available_in = compressed.len();
    let mut next_in = compressed.as_ptr();
    let mut total_out = 0usize;
    let mut total_emitted = 0usize;
    let mut chunk_buf = [0_u8; 8192];

    loop {
        let remaining = max_bytes.saturating_sub(total_emitted);
        // When `total_emitted == max_bytes`, offer a 1-byte probe slot so
        // streams ending at exact `max_bytes` finish with `SUCCESS` (`produced == 0`),
        // while any extra byte triggers `LimitExceeded`.
        let out_window = if remaining == 0 {
            1
        } else {
            chunk_buf.len().min(remaining)
        };
        let mut available_out = out_window;
        let mut next_out = chunk_buf.as_mut_ptr();
        // SAFETY: `next_in`/`available_in` stay within `compressed`,
        // `next_out`/`available_out` stay within `chunk_buf[..out_window]`,
        // all cursor cells are distinct locals, and no callbacks are installed.
        let result = unsafe {
            decoder.decompress_stream_raw(
                &bindings,
                &mut available_in,
                &mut next_in,
                &mut available_out,
                &mut next_out,
                &mut total_out,
            )
        };
        let produced = out_window - available_out;
        if produced > 0 {
            if remaining == 0 || produced > remaining {
                return Err(BrobDecompressError::LimitExceeded);
            }
            on_chunk(&chunk_buf[..produced]).map_err(BrobDecompressError::Sink)?;
            total_emitted += produced;
        }

        match result {
            BROTLI_DECODER_RESULT_SUCCESS => return Ok(()),
            BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT => {
                if remaining == 0 {
                    // Probed with 1 byte and still needs output (or produced 1 byte above).
                    return Err(BrobDecompressError::LimitExceeded);
                }
            }
            BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT => {
                return Err(BrobDecompressError::Malformed);
            }
            _ => {
                if memory_manager.manager().allocation_failed() {
                    return Err(BrobDecompressError::Allocation);
                }
                return Err(BrobDecompressError::Malformed);
            }
        }
    }
}

///
/// - `Ok(Some(bytes))`: valid Brotli stream whose full output fits in
///   `max_bytes`.
/// - `Ok(None)`: empty, malformed, truncated, or decompressed output exceeding
///   `max_bytes` (deterministic input properties).
/// - `Err(Error::Allocation)`: OS OOM or internal allocation cap exceeded
///   (never downgraded to `Ok(None)`, ADR-0042 D3).
pub fn decompress_brob_payload(
    compressed: &[u8],
    max_bytes: usize,
) -> Result<Option<Vec<u8>>, Error> {
    let mut out = Vec::new();
    match decompress_brob_streaming(compressed, max_bytes, |chunk| {
        out.try_reserve(chunk.len())
            .map_err(|_| Error::Allocation)?;
        out.extend_from_slice(chunk);
        Ok(())
    }) {
        Ok(()) => Ok(Some(out)),
        Err(BrobDecompressError::LimitExceeded | BrobDecompressError::Malformed) => Ok(None),
        Err(BrobDecompressError::Allocation) => Err(Error::Allocation),
        Err(BrobDecompressError::Sink(err)) => Err(err),
    }
}

/// Maximum internal frames allowed in a single still JPEG XL image (regular
/// layers, hidden reference-only frames, DC frames). Bounds zero-duration
/// layer floods even when individual layers are tiny.
const MAX_STILL_FRAMES: usize = 64;

/// Maximum cumulative upsampled pixels across all frames of a still image as a
/// multiple of `max_pixels` (matching `fuzz/fuzz_targets/jxl_decode.rs`).
const MAX_TOTAL_PIXEL_FACTOR: u64 = 4;

/// Fixed live-memory slack covering decoder state, Huffman/ANS tables, ICC
/// decompression (up to 16 MiB), and small-image scratch buffers.
const MEMORY_BASE_SLACK_BYTES: u64 = 64 * 1024 * 1024;

/// Live-memory allowance per declared pixel for full-frame f32/i32 planes,
/// modular transforms, and up to four reference-frame slots.
const MEMORY_BYTES_PER_PIXEL: u64 = 96;

/// Additional live-memory allowance per active parallel worker thread for
/// group scratch buffers.
const MEMORY_BYTES_PER_THREAD: u64 = 8 * 1024 * 1024;

/// Cumulative allocation cap multiplier over the live-memory cap to permit
/// multi-layer / multi-pass allocation churn while preventing unbounded loops.
const MEMORY_TOTAL_MULTIPLIER: u64 = 4;

/// Alignment of blocks returned by [`CappedMemoryManager`], matching libjxl's
/// default allocator (`align_of::<u128>()`) so placement-new for `JxlDecoder`
/// and `ThreadParallelRunner` always receives an aligned block.
const ALLOC_ALIGN: usize = std::mem::align_of::<u128>();
const ALLOC_HEADER: usize = ALLOC_ALIGN;

const _: () = assert!(ALLOC_ALIGN >= std::mem::align_of::<usize>());
const _: () = assert!(ALLOC_ALIGN >= std::mem::align_of::<JxlDecoder>());

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Decode,
    Unsupported,
    /// The DATA ICC profile is larger than 16 MiB; reported apart from the
    /// layout refusals of [`Self::Unsupported`].
    ProfileTooLarge,
    /// The codestream is an animation; only still images are decoded.
    Animation,
    PixelLimit {
        pixels: u64,
        limit: u64,
    },
    /// A still image contains more internal frames (layers/reference/DC frames)
    /// than allowed.
    FrameLimit {
        frames: usize,
        limit: usize,
    },
    BufferSize,
    Allocation,
    /// Starting the parallel decode worker pool failed.
    ThreadSpawn,
}

#[derive(Clone, Debug)]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    /// The codestream's alpha is associated (premultiplied). The decoded
    /// samples are straight all the same: every decode asks libjxl to
    /// un-premultiply (`JxlDecoderSetUnpremultiplyAlpha`).
    pub alpha_premultiplied: bool,
    /// The DATA profile describes the decoder's emitted float samples.
    pub rendered_icc: Vec<u8>,
    /// Transfer function of the DATA color encoding when it is enum-signalled;
    /// `None` when the emitted samples are described only by an ICC profile.
    pub data_transfer: Option<Transfer>,
    /// The structured (enum) DATA color encoding, from libjxl's
    /// `JxlDecoderGetColorAsEncodedProfile`; `None` when the emitted samples
    /// are described only by an ICC profile.
    pub data_encoding: Option<EncodedColor>,
    /// The codestream signals its color by an embedded ICC profile
    /// (`want_icc`), not by an enum encoding: libjxl's
    /// `JxlDecoderGetColorAsEncodedProfile` fails for the ORIGINAL target.
    /// For an XYB image the DATA encoding can still be an enum (the decoder
    /// renders into linear sRGB then), so this is the only evidence of the
    /// embedded profile.
    pub original_icc: bool,
    /// The codestream codes its color in XYB (lossy `VarDCT` as `cjxl` writes
    /// it), which the decoder renders through linear light, and not in the
    /// original color encoding (`uses_original_profile`, lossless).
    pub xyb_encoded: bool,
    /// Bits per color sample in the codestream header.
    pub bits_per_sample: u32,
    /// Bits per alpha sample; 0 without alpha.
    pub alpha_bits: u32,
    /// The codestream has a preview frame, which is not decoded.
    pub have_preview: bool,
    /// Nominal upper bound on pixel luminance in cd/m² (`JxlBasicInfo::intensity_target`).
    pub intensity_target: f32,
    /// Original codestream orientation tag (`1..=8`, matching EXIF orientation).
    /// Decoded samples and [`Self::width`]/[`Self::height`] are still upright;
    /// this preserves the pre-reorientation tag so stored-coordinate metadata
    /// (such as IPTC XMP regions) maps through the true codestream orientation.
    pub codestream_orientation: u16,
}

/// Transfer function of an enum-signalled color encoding.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Transfer {
    /// SMPTE ST 2084 perceptual quantizer (HDR).
    Pq,
    /// ARIB STD-B67 hybrid log-gamma (HDR).
    Hlg,
    /// Any other transfer function (sRGB, BT.709, linear, DCI, gamma, ...).
    Other,
}

/// A structured JPEG XL color encoding (`JxlColorEncoding`), reduced to
/// the fields that name a color space. Custom chromaticities and the gamma
/// exponent are not carried: an encoding that needs them has no H.273 code
/// point, and its exact description is the synthesized DATA ICC profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EncodedColor {
    pub color_space: ColorSpace,
    pub white_point: WhitePoint,
    pub primaries: Primaries,
    pub transfer: TransferFunction,
}

/// `JxlColorSpace`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ColorSpace {
    Rgb,
    Gray,
    Xyb,
    Unknown,
}

/// `JxlWhitePoint`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WhitePoint {
    D65,
    Dci,
    E,
    Custom,
}

/// `JxlPrimaries`; meaningless for gray.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Primaries {
    Srgb,
    Bt2100,
    P3,
    Custom,
}

/// `JxlTransferFunction`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransferFunction {
    Bt709,
    Linear,
    Srgb,
    Pq,
    Dci,
    Hlg,
    Gamma,
    Unknown,
}

impl EncodedColor {
    fn from_raw(raw: &JxlColorEncoding) -> Self {
        let color_space = match raw.color_space {
            enc::ColorSpace::RGB => ColorSpace::Rgb,
            enc::ColorSpace::GRAY => ColorSpace::Gray,
            enc::ColorSpace::XYB => ColorSpace::Xyb,
            _ => ColorSpace::Unknown,
        };
        let white_point = match raw.white_point {
            enc::WhitePoint::D65 => WhitePoint::D65,
            enc::WhitePoint::DCI => WhitePoint::Dci,
            enc::WhitePoint::E => WhitePoint::E,
            _ => WhitePoint::Custom,
        };
        let primaries = match raw.primaries {
            enc::Primaries::SRGB => Primaries::Srgb,
            enc::Primaries::BT2100 => Primaries::Bt2100,
            enc::Primaries::P3 => Primaries::P3,
            _ => Primaries::Custom,
        };
        let transfer = match raw.transfer_function {
            RawTransfer::BT709 => TransferFunction::Bt709,
            RawTransfer::LINEAR => TransferFunction::Linear,
            RawTransfer::SRGB => TransferFunction::Srgb,
            RawTransfer::PQ => TransferFunction::Pq,
            RawTransfer::DCI => TransferFunction::Dci,
            RawTransfer::HLG => TransferFunction::Hlg,
            RawTransfer::GAMMA => TransferFunction::Gamma,
            _ => TransferFunction::Unknown,
        };
        Self {
            color_space,
            white_point,
            primaries,
            transfer,
        }
    }
}

impl Transfer {
    fn of(encoding: &JxlColorEncoding) -> Self {
        match encoding.transfer_function {
            RawTransfer::PQ => Self::Pq,
            RawTransfer::HLG => Self::Hlg,
            _ => Self::Other,
        }
    }
}

impl ImageInfo {
    pub fn sample_count(&self) -> Result<usize, Error> {
        usize::try_from(self.width)
            .ok()
            .and_then(|w| w.checked_mul(self.height as usize))
            .and_then(|n| n.checked_mul(self.channels as usize))
            .ok_or(Error::BufferSize)
    }

    /// Samples of `region`, or `BufferSize` if it is empty or does not fit
    /// the upright image.
    pub fn region_sample_count(&self, region: Region) -> Result<usize, Error> {
        if !region.fits(self) {
            return Err(Error::BufferSize);
        }
        usize::try_from(region.width)
            .ok()
            .and_then(|w| w.checked_mul(region.height as usize))
            .and_then(|n| n.checked_mul(self.channels as usize))
            .ok_or(Error::BufferSize)
    }

    /// Whether this image's color admits linear output
    /// ([`can_render_linear_srgb`] also reads its frame headers): XYB color
    /// with a plain sRGB enum DATA encoding (gray included), where linear
    /// output only leaves out libjxl's last step, the sRGB transfer function.
    ///
    /// Images in their original encoding are excluded: their samples are the
    /// sRGB codes themselves, and libjxl would need a color management system
    /// to convert them. So is associated alpha, which libjxl divides out in
    /// the output encoding, so that linear output would be another picture.
    #[must_use]
    pub fn renders_linear_srgb(&self) -> bool {
        self.xyb_encoded
            && !self.original_icc
            && !self.alpha_premultiplied
            && self.data_encoding.is_some_and(|encoding| {
                encoding.white_point == WhitePoint::D65
                    && encoding.transfer == TransferFunction::Srgb
                    && match encoding.color_space {
                        ColorSpace::Rgb => encoding.primaries == Primaries::Srgb,
                        ColorSpace::Gray => true,
                        ColorSpace::Xyb | ColorSpace::Unknown => false,
                    }
            })
    }

    fn format(&self) -> JxlPixelFormat {
        JxlPixelFormat {
            num_channels: self.channels,
            data_type: JxlDataType::FLOAT,
            endianness: JxlEndianness::NATIVE,
            align: 0,
        }
    }
}

/// A non-empty rectangle of the upright (orientation-applied) image.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Region {
    /// The whole upright image.
    pub fn full(info: &ImageInfo) -> Self {
        Self {
            x: 0,
            y: 0,
            width: info.width,
            height: info.height,
        }
    }

    fn fits(self, info: &ImageInfo) -> bool {
        self.width != 0
            && self.height != 0
            && self
                .x
                .checked_add(self.width)
                .is_some_and(|r| r <= info.width)
            && self
                .y
                .checked_add(self.height)
                .is_some_and(|b| b <= info.height)
    }
}

/// Lock-free, thread-safe counting and capped `JxlMemoryManager` backing one
/// decoder (and any lazy parallel runner attached to it).
///
/// Each allocated block stores its `physical_size: usize` in a private
/// `ALLOC_HEADER`-byte prefix before the returned payload pointer, matching
/// libjxl's own `default_alloc` layout without a mutex or auxiliary map.
struct CappedMemoryManager {
    in_use_cap: u64,
    total_cap: u64,
    live_bytes: AtomicU64,
    peak_bytes: AtomicU64,
    total_bytes: AtomicU64,
    live_allocs: AtomicU64,
    allocation_failed: AtomicBool,
    #[cfg(test)]
    fail_os_oom_after: AtomicU64,
}

impl CappedMemoryManager {
    fn new(in_use_cap: u64, total_cap: u64) -> Self {
        #[cfg(test)]
        let fail_os_oom_after = TEST_OS_OOM_AFTER
            .with(std::cell::Cell::take)
            .map_or(u64::MAX, |n| n as u64);
        Self {
            in_use_cap,
            total_cap,
            live_bytes: AtomicU64::new(0),
            peak_bytes: AtomicU64::new(0),
            total_bytes: AtomicU64::new(0),
            live_allocs: AtomicU64::new(0),
            allocation_failed: AtomicBool::new(false),
            #[cfg(test)]
            fail_os_oom_after: AtomicU64::new(fail_os_oom_after),
        }
    }

    #[cfg(test)]
    fn should_simulate_os_oom(&self) -> bool {
        let mut remaining = self.fail_os_oom_after.load(Ordering::Acquire);
        loop {
            if remaining == u64::MAX {
                return false;
            }
            let next = if remaining == 0 {
                u64::MAX
            } else {
                remaining - 1
            };
            match self.fail_os_oom_after.compare_exchange_weak(
                remaining,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return remaining == 0,
                Err(actual) => remaining = actual,
            }
        }
    }

    fn allocation_failed(&self) -> bool {
        self.allocation_failed.load(Ordering::Acquire)
    }

    fn try_reserve(&self, bytes: u64) -> bool {
        let mut live = self.live_bytes.load(Ordering::Relaxed);
        let next_live = loop {
            let Some(next) = live.checked_add(bytes) else {
                return false;
            };
            if next > self.in_use_cap {
                return false;
            }
            match self.live_bytes.compare_exchange_weak(
                live,
                next,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => break next,
                Err(actual) => live = actual,
            }
        };
        let mut total = self.total_bytes.load(Ordering::Relaxed);
        loop {
            let Some(next) = total.checked_add(bytes) else {
                self.live_bytes.fetch_sub(bytes, Ordering::Release);
                return false;
            };
            if next > self.total_cap {
                self.live_bytes.fetch_sub(bytes, Ordering::Release);
                return false;
            }
            match self.total_bytes.compare_exchange_weak(
                total,
                next,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => total = actual,
            }
        }
        self.peak_bytes.fetch_max(next_live, Ordering::Relaxed);
        self.live_allocs.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn rollback_reserve(&self, bytes: u64) {
        self.live_bytes.fetch_sub(bytes, Ordering::Release);
        self.total_bytes.fetch_sub(bytes, Ordering::Relaxed);
        self.live_allocs.fetch_sub(1, Ordering::Release);
    }

    /// A block of `size` bytes, or null. With `zeroed`, all of them are zero;
    /// the pages of a large fresh block then stay untouched until written.
    fn alloc_block(&self, size: usize, zeroed: bool) -> *mut c_void {
        let Some(physical_size) = size.max(1).checked_add(ALLOC_HEADER) else {
            self.allocation_failed.store(true, Ordering::Release);
            return std::ptr::null_mut();
        };
        let Ok(layout) = Layout::from_size_align(physical_size, ALLOC_ALIGN) else {
            self.allocation_failed.store(true, Ordering::Release);
            return std::ptr::null_mut();
        };
        let bytes = physical_size as u64;
        if !self.try_reserve(bytes) {
            self.allocation_failed.store(true, Ordering::Release);
            return std::ptr::null_mut();
        }
        #[cfg(test)]
        let simulated_oom = self.should_simulate_os_oom();
        #[cfg(not(test))]
        let simulated_oom = false;
        let base = if simulated_oom {
            std::ptr::null_mut()
        } else {
            let allocate = if zeroed { alloc_zeroed } else { alloc };
            // SAFETY: `layout` has non-zero size (`>= 1 + ALLOC_HEADER`) and
            // valid power-of-two alignment `ALLOC_ALIGN`.
            unsafe { allocate(layout) }
        };
        if base.is_null() {
            self.rollback_reserve(bytes);
            self.allocation_failed.store(true, Ordering::Release);
            return std::ptr::null_mut();
        }
        // SAFETY: `base` is `ALLOC_ALIGN`-aligned (`>= align_of::<usize>()`)
        // and writable for `physical_size` bytes. Storing `physical_size` in
        // the private prefix header lets `free_block` reconstruct the exact
        // `Layout` without a mutex or heap metadata table.
        unsafe {
            base.cast::<usize>().write(physical_size);
            base.add(ALLOC_HEADER).cast()
        }
    }

    /// # Safety
    /// `address` must be null or a still-live pointer previously returned by
    /// [`Self::alloc_block`] on this same [`CappedMemoryManager`], and must not
    /// be used after this call.
    unsafe fn free_block(&self, address: *mut c_void) {
        if address.is_null() {
            return;
        }
        // SAFETY: By the caller contract, `address` points `ALLOC_HEADER`
        // bytes into a live block allocated by `alloc_block`. Subtracting
        // `ALLOC_HEADER` stays within the same allocation provenance, reads
        // the initialized `physical_size` header, and releases the exact
        // `Layout` passed to `alloc`.
        let physical_size = unsafe {
            let base = address.cast::<u8>().sub(ALLOC_HEADER);
            let physical_size = base.cast::<usize>().read();
            if let Ok(layout) = Layout::from_size_align(physical_size, ALLOC_ALIGN) {
                dealloc(base, layout);
            }
            physical_size
        };
        self.live_bytes
            .fetch_sub(physical_size as u64, Ordering::Release);
        self.live_allocs.fetch_sub(1, Ordering::Release);
    }
}

/// Allocation callback registered in [`ZeroingAllocator`].
///
/// # Safety
/// `opaque` is null or points to a live, heap-pinned [`CappedMemoryManager`]
/// whose owner outlives the decoder and any parallel runner using it.
unsafe extern "C" fn capped_alloc(opaque: *mut c_void, size: usize) -> *mut c_void {
    // SAFETY: The caller's contract is the same.
    unsafe { capped_alloc_with(opaque, size, false) }
}

/// As [`capped_alloc`], returning a zeroed block.
///
/// # Safety
/// As for [`capped_alloc`].
unsafe extern "C" fn capped_alloc_zeroed(opaque: *mut c_void, size: usize) -> *mut c_void {
    // SAFETY: The caller's contract is the same.
    unsafe { capped_alloc_with(opaque, size, true) }
}

/// # Safety
/// As for [`capped_alloc`].
unsafe fn capped_alloc_with(opaque: *mut c_void, size: usize, zeroed: bool) -> *mut c_void {
    if opaque.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: `opaque` points to a heap-pinned `CappedMemoryManager` owned by
    // `MemoryManagerGuard`, accessed only through shared atomic operations;
    // never unwinds.
    let manager = unsafe { &*opaque.cast_const().cast::<CappedMemoryManager>() };
    manager.alloc_block(size, zeroed)
}

/// Deallocation callback registered in [`ZeroingAllocator`].
///
/// # Safety
/// `opaque` is null or points to the live [`CappedMemoryManager`] that
/// returned `address`; `address` is null or a still-live block from
/// [`capped_alloc`] on that manager.
unsafe extern "C" fn capped_free(opaque: *mut c_void, address: *mut c_void) {
    if opaque.is_null() || address.is_null() {
        return;
    }
    // SAFETY: `opaque` points to the live `CappedMemoryManager` accessed only
    // through shared atomic operations; never unwinds.
    let manager = unsafe { &*opaque.cast_const().cast::<CappedMemoryManager>() };
    // SAFETY: `address` is a still-live block returned by `capped_alloc` on
    // this manager and is not used after this call.
    unsafe { manager.free_block(address) };
}

/// Owns a heap-pinned [`CappedMemoryManager`] behind a raw pointer so moving
/// this guard into [`Decoder`] never retags the allocation under Stacked
/// Borrows after its raw `opaque` pointer has been handed to libjxl.
///
/// Stored as the last field of [`Decoder`] so `Decoder::drop` destroys
/// `JxlDecoder` and Rust drops `_runner` strictly before this guard frees the
/// manager.
struct MemoryManagerGuard {
    ptr: NonNull<CappedMemoryManager>,
    /// The callbacks libjxl holds, pinned like the manager they forward to.
    callbacks: NonNull<ZeroingAllocator>,
}

impl MemoryManagerGuard {
    fn new(in_use_cap: u64, total_cap: u64) -> Self {
        #[cfg(test)]
        let (in_use_cap, total_cap) = TEST_MEMORY_CAP_OVERRIDE
            .with(std::cell::Cell::get)
            .unwrap_or((in_use_cap, total_cap));
        let raw = Box::into_raw(Box::new(CappedMemoryManager::new(in_use_cap, total_cap)));
        let callbacks = Box::into_raw(Box::new(ZeroingAllocator::new(
            raw.cast(),
            capped_alloc,
            capped_alloc_zeroed,
            capped_free,
        )));
        Self {
            // SAFETY: `Box::into_raw` never returns null.
            ptr: unsafe { NonNull::new_unchecked(raw) },
            // SAFETY: As above.
            callbacks: unsafe { NonNull::new_unchecked(callbacks) },
        }
    }

    fn as_jxl(&self) -> JxlMemoryManager {
        // SAFETY: `callbacks` stays pinned and unmodified until this guard
        // drops, after every decoder and runner holding the manager. The
        // callbacks obey the memory manager contract for `ptr`, and
        // `capped_alloc_zeroed` zeroes the whole block.
        unsafe { ZeroingAllocator::manager(self.callbacks.as_ptr()) }
    }

    fn manager(&self) -> &CappedMemoryManager {
        // SAFETY: `self.ptr` is uniquely owned by `self`, heap-pinned for the
        // lifetime of `self`, and only accessed through shared references.
        unsafe { self.ptr.as_ref() }
    }
}

impl Drop for MemoryManagerGuard {
    fn drop(&mut self) {
        // SAFETY: `self.ptr` came from `Box::into_raw`, is uniquely owned
        // here, and every decoder and runner holding its `opaque` pointer has
        // already been destroyed before this guard drops.
        let manager = unsafe { Box::from_raw(self.ptr.as_ptr()) };
        // SAFETY: As for `ptr`.
        drop(unsafe { Box::from_raw(self.callbacks.as_ptr()) });
        #[cfg(test)]
        {
            LAST_PEAK_CODEC_BYTES.with(|cell| cell.set(manager.peak_bytes.load(Ordering::Acquire)));
            LAST_TOTAL_CODEC_BYTES
                .with(|cell| cell.set(manager.total_bytes.load(Ordering::Acquire)));
        }
        debug_assert_eq!(
            manager.live_bytes.load(Ordering::Acquire),
            0,
            "libjxl leaked {} bytes across {} allocation(s)",
            manager.live_bytes.load(Ordering::Acquire),
            manager.live_allocs.load(Ordering::Acquire),
        );
        debug_assert_eq!(manager.live_allocs.load(Ordering::Acquire), 0);
    }
}

/// Derive `(in_use_cap, total_cap)` for codec-internal allocations from the
/// image's declared pixel count (clamped to `max_pixels`) and thread count.
fn decode_memory_caps(declared_pixels: u64, max_pixels: u64, threads: usize) -> (u64, u64) {
    let budget_pixels = declared_pixels.min(max_pixels);
    // Match the lazy parallel runner's work threshold: frames below 65,536 px
    // stay single-threaded, and larger frames use at most one worker per group.
    let active_threads = if budget_pixels < 65_536 {
        1
    } else {
        let max_groups = budget_pixels.div_ceil(16_384).max(1);
        (threads.clamp(1, MAX_THREADS) as u64).min(max_groups)
    };
    let in_use_cap = MEMORY_BASE_SLACK_BYTES
        .saturating_add(budget_pixels.saturating_mul(MEMORY_BYTES_PER_PIXEL))
        .saturating_add(active_threads.saturating_mul(MEMORY_BYTES_PER_THREAD));
    let total_cap = in_use_cap.saturating_mul(MEMORY_TOTAL_MULTIPLIER);
    (in_use_cap, total_cap)
}

/// The events of [`inspect`] and of a decode.
const DECODE_EVENTS: i32 =
    (Status::BASIC_INFO.0 | Status::COLOR_ENCODING.0 | Status::FRAME.0 | Status::FULL_IMAGE.0)
        as i32;

/// Derive `(in_use_cap, total_cap)` for header-only `inspect` (basic info and
/// DATA ICC up to 16 MiB, with no pixel frames decoded).
fn inspect_memory_caps() -> (u64, u64) {
    (
        MEMORY_BASE_SLACK_BYTES,
        MEMORY_BASE_SLACK_BYTES.saturating_mul(2),
    )
}

/// Derive per-frame and cumulative still-image frame bounds from `max_pixels`.
fn frame_limits(max_pixels: u64) -> JxlDecoderFrameLimits {
    JxlDecoderFrameLimits {
        max_frame_pixels: max_pixels,
        max_total_pixels: max_pixels.saturating_mul(MAX_TOTAL_PIXEL_FACTOR),
        max_frames: MAX_STILL_FRAMES,
    }
}

fn map_runner_error(err: RunnerError) -> Error {
    match err {
        RunnerError::Allocation => Error::Allocation,
        RunnerError::ThreadSpawn => Error::ThreadSpawn,
        RunnerError::InvalidMemoryManager => Error::Decode,
    }
}

/// Creates a lazy libjxl parallel runner backed by `memory_manager`.
///
/// # Safety
/// `memory_manager` must obey the `JxlMemoryManager` contract and its backing
/// `MemoryManagerGuard` must outlive the returned runner.
unsafe fn create_parallel_runner(
    threads: usize,
    memory_manager: &JxlMemoryManager,
) -> Result<LazyThreadParallelRunner, Error> {
    #[cfg(test)]
    if let Some(err) = FAIL_RUNNER_CREATE.with(std::cell::Cell::get) {
        return Err(map_runner_error(err));
    }
    let workers = threads.clamp(1, MAX_THREADS);
    // SAFETY: Caller guarantees `memory_manager` outlives the returned runner.
    unsafe { LazyThreadParallelRunner::new_with_memory_manager(memory_manager, workers) }
        .map_err(map_runner_error)
}

#[cfg(test)]
thread_local! {
    /// Test-only fault injection: simulate a `RunnerError` from runner creation
    /// on this test thread.
    static FAIL_RUNNER_CREATE: std::cell::Cell<Option<RunnerError>> =
        const { std::cell::Cell::new(None) };
    /// Test-only override for `(in_use_cap, total_cap)` on `MemoryManagerGuard`.
    static TEST_MEMORY_CAP_OVERRIDE: std::cell::Cell<Option<(u64, u64)>> =
        const { std::cell::Cell::new(None) };
    /// Test-only fault injection: when `Some(n)`, simulate OS `alloc` returning
    /// null on the `n`-th allocation (0-based) of the next `CappedMemoryManager`.
    static TEST_OS_OOM_AFTER: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
    /// Test-only observation: peak live codec-internal bytes recorded by the
    /// last destroyed `MemoryManagerGuard` on this thread.
    static LAST_PEAK_CODEC_BYTES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Test-only observation: cumulative codec-internal bytes recorded by the
    /// last destroyed `MemoryManagerGuard` on this thread.
    static LAST_TOTAL_CODEC_BYTES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Test-only observation: worker threads spawned by the last `drive` call
    /// on this thread.
    static LAST_SPAWNED_THREADS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Test-only observation: whether `region_callback` ran on at least one
    /// non-caller worker thread during the last `decode_region_into*` call.
    static LAST_CALLBACK_ON_WORKER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Owns a decoder while its borrowed encoded input is live. Its Drop runs
/// before its parallel runner, before its memory manager, and before that
/// input can be freed; caller pixel buffers are never retained past
/// `decode_into`.
struct Decoder<'a> {
    raw: NonNull<JxlDecoder>,
    /// Kept alive strictly longer than `raw`: `Decoder::drop` destroys `raw`
    /// first, then Rust drops `_runner`, then `memory_manager`.
    _runner: Option<LazyThreadParallelRunner>,
    /// Kept alive strictly longer than both `raw` and `_runner` (Rust drops
    /// fields in declaration order after `Drop::drop`).
    memory_manager: MemoryManagerGuard,
    _input: PhantomData<&'a [u8]>,
}

impl<'a> Decoder<'a> {
    fn new_for_inspect(input: &'a [u8]) -> Result<Self, Error> {
        let (in_use_cap, total_cap) = inspect_memory_caps();
        // Keep the codestream's original orientation tag during header
        // inspection so `ImageInfo::codestream_orientation` records it;
        // `Decoder::info` still returns upright `width`/`height` for callers.
        Self::new_bounded(input, 1, in_use_cap, total_cap, None, DECODE_EVENTS, true)
    }

    /// Without a FULL_IMAGE subscription the decoder skips the sections of
    /// hidden frames and stops at the visible frame's header. The caps are
    /// those of a decode, so that reading the headers fails only where the
    /// decode would.
    fn new_for_frame_headers(
        input: &'a [u8],
        declared_pixels: u64,
        max_pixels: u64,
    ) -> Result<Self, Error> {
        let (in_use_cap, total_cap) = decode_memory_caps(declared_pixels, max_pixels, 1);
        Self::new_bounded(
            input,
            1,
            in_use_cap,
            total_cap,
            Some(frame_limits(max_pixels)),
            Status::FRAME.0 as i32,
            false,
        )
    }

    fn new_for_decode(
        input: &'a [u8],
        declared_pixels: u64,
        max_pixels: u64,
        threads: usize,
    ) -> Result<Self, Error> {
        let (in_use_cap, total_cap) = decode_memory_caps(declared_pixels, max_pixels, threads);
        Self::new_bounded(
            input,
            threads,
            in_use_cap,
            total_cap,
            Some(frame_limits(max_pixels)),
            DECODE_EVENTS,
            false,
        )
    }

    fn new_bounded(
        input: &'a [u8],
        threads: usize,
        in_use_cap: u64,
        total_cap: u64,
        limits: Option<JxlDecoderFrameLimits>,
        events: i32,
        keep_orientation: bool,
    ) -> Result<Self, Error> {
        // Declared first so on any early `?` before `Decoder` is built,
        // `runner` drops before `memory_manager` (reverse declaration order).
        let memory_manager = MemoryManagerGuard::new(in_use_cap, total_cap);
        let jxl_mm = memory_manager.as_jxl();
        // Avoid spawning a worker pool for single-threaded decodes.
        let runner = if threads > 1 {
            // SAFETY: `memory_manager` is declared before `runner` and stored
            // after `_runner` in `Decoder`, so it outlives the runner on both
            // normal and early-return paths.
            Some(unsafe { create_parallel_runner(threads, &jxl_mm) }?)
        } else {
            None
        };
        // SAFETY: `jxl_mm` points to `memory_manager`, which is heap-pinned
        // and stored as the last field of `Decoder` so it outlives both `raw`
        // and `_runner`. The returned pointer is uniquely owned here and
        // destroyed in Drop.
        let raw =
            NonNull::new(unsafe { api::jxl_decoder_create(&jxl_mm) }).ok_or(Error::Allocation)?;
        let runner_ptr = runner.as_ref().map(LazyThreadParallelRunner::as_ptr);
        let mut decoder = Self {
            raw,
            _runner: runner,
            memory_manager,
            _input: PhantomData,
        };
        if let Some(runner_ptr) = runner_ptr {
            // SAFETY: `runner_ptr` comes from
            // `jxl_thread_parallel_runner_create_lazy`, obeys
            // `parallel_runner.h`, and `_runner` outlives `raw` because
            // `Decoder::drop` destroys `raw` before Rust drops `_runner`.
            // `jxl_decoder_set_lazy_thread_parallel_runner` caps the runner
            // from every frame's parsed group count (hidden and visible) at
            // `FrameStage::Toc`, before section decoding begins.
            if unsafe {
                api::jxl_decoder_set_lazy_thread_parallel_runner(decoder.get(), runner_ptr)
            } != Status::SUCCESS
            {
                return Err(decoder.decode_error());
            }
        }
        if let Some(limits) = limits
            && api::jxl_decoder_set_frame_limits(decoder.get(), limits) != Status::SUCCESS
        {
            return Err(decoder.decode_error());
        }
        if api::jxl_decoder_subscribe_events(decoder.get(), events) != Status::SUCCESS {
            return Err(decoder.decode_error());
        }
        // Associated (premultiplied) alpha is converted to straight alpha
        // by libjxl's own step (`JxlDecoderSetUnpremultiplyAlpha`, ported
        // in the render pipeline's write stage), so the samples stay
        // bit-identical with the original's (owner decision 2026-11-15,
        // ADR-0043). It has no effect without associated alpha.
        if api::jxl_decoder_set_unpremultiply_alpha(decoder.get(), 1) != Status::SUCCESS {
            return Err(decoder.decode_error());
        }
        if keep_orientation
            && api::jxl_decoder_set_keep_orientation(decoder.get(), 1) != Status::SUCCESS
        {
            return Err(decoder.decode_error());
        }
        // Decode keeps default keep_orientation=false so dimensions and samples
        // are upright; inspect sets keep_orientation=true to read the original
        // codestream orientation tag before swapping dimensions to upright.
        // SAFETY: `input` is immutable and remains live through this decoder's
        // lifetime; a zero length input still has a valid slice pointer.
        if unsafe { api::jxl_decoder_set_input(decoder.get(), input.as_ptr(), input.len()) }
            != Status::SUCCESS
        {
            return Err(decoder.decode_error());
        }
        api::jxl_decoder_close_input(decoder.get());
        Ok(decoder)
    }

    fn get(&mut self) -> &mut JxlDecoder {
        // SAFETY: `raw` is uniquely owned, live until Drop, and no other
        // reference to the decoder crosses this call.
        unsafe { self.raw.as_mut() }
    }

    fn get_ref(&self) -> &JxlDecoder {
        // SAFETY: `raw` is uniquely owned, live until Drop, and `&self`
        // prevents concurrent mutable access.
        unsafe { self.raw.as_ref() }
    }

    fn runner_error(&self) -> Option<Error> {
        self._runner
            .as_ref()
            .and_then(LazyThreadParallelRunner::last_error)
            .map(map_runner_error)
    }

    /// Classify a `Status::ERROR` from libjxl without masking frame-limit or
    /// allocation-cap violations as `Error::Decode` (ADR-0042 D3).
    fn decode_error(&self) -> Error {
        if let Some(limit_err) = api::jxl_decoder_last_frame_limit_error(self.get_ref()) {
            return match limit_err {
                JxlFrameLimitError::FramePixels { pixels, limit }
                | JxlFrameLimitError::TotalPixels { pixels, limit } => {
                    Error::PixelLimit { pixels, limit }
                }
                JxlFrameLimitError::FrameCount { frames, limit } => {
                    Error::FrameLimit { frames, limit }
                }
            };
        }
        if self.memory_manager.manager().allocation_failed() {
            return Error::Allocation;
        }
        if let Some(err) = self.runner_error() {
            return err;
        }
        Error::Decode
    }

    fn check_frame_header(&mut self, max_pixels: u64) -> Result<(), Error> {
        let mut header = JxlFrameHeader::default();
        if api::jxl_decoder_get_frame_header(self.get(), Some(&mut header)) != Status::SUCCESS {
            return Err(self.decode_error());
        }
        let pixels = u64::from(header.layer_info.xsize) * u64::from(header.layer_info.ysize);
        if pixels > max_pixels {
            return Err(Error::PixelLimit {
                pixels,
                limit: max_pixels,
            });
        }
        Ok(())
    }

    #[cfg(test)]
    fn spawned_threads(&self) -> usize {
        self._runner
            .as_ref()
            .map_or(0, LazyThreadParallelRunner::spawned_threads)
    }

    fn next(&mut self) -> Status {
        // SAFETY: The borrowed input is live and immutable. No output buffer
        // or callback is registered until `drive` asks for one; the buffer or
        // the callback's sink then remains live through the FULL_IMAGE event
        // and decoder destruction, and the callback never unwinds or
        // reenters the decoder (see decode_region_into).
        unsafe { api::jxl_decoder_process_input(self.get()) }
    }

    fn info(&mut self, max_pixels: u64) -> Result<ImageInfo, Error> {
        let mut basic = JxlBasicInfo::zeroed();
        if api::jxl_decoder_get_basic_info(self.get(), Some(&mut basic)) != Status::SUCCESS {
            return Err(self.decode_error());
        }
        let pixels = u64::from(basic.xsize) * u64::from(basic.ysize);
        if pixels == 0 {
            return Err(Error::Decode);
        }
        if pixels > max_pixels {
            return Err(Error::PixelLimit {
                pixels,
                limit: max_pixels,
            });
        }
        if basic.have_animation != 0 {
            return Err(Error::Animation);
        }
        if basic.exponent_bits_per_sample != 0
            || basic.alpha_exponent_bits != 0
            || basic.num_color_channels != 1 && basic.num_color_channels != 3
        {
            return Err(Error::Unsupported);
        }
        let alpha = basic.alpha_bits != 0;
        if basic.num_extra_channels != u32::from(alpha) {
            return Err(Error::Unsupported);
        }
        let channels = basic.num_color_channels + u32::from(alpha);
        let codestream_orientation = u16::try_from(basic.orientation.0)
            .ok()
            .filter(|o| (1..=8).contains(o))
            .unwrap_or(1);
        // When `keep_orientation` is set (during `inspect`), libjxl leaves
        // `xsize`/`ysize` in stored order and preserves `basic.orientation`.
        // Swap back to upright display dimensions so `ImageInfo::{width,height}`
        // always match the upright samples produced by `decode_into`.
        let (width, height) = if basic.orientation.0 >= JxlOrientation::TRANSPOSE.0 {
            (basic.ysize, basic.xsize)
        } else {
            (basic.xsize, basic.ysize)
        };
        Ok(ImageInfo {
            width,
            height,
            channels,
            alpha_premultiplied: alpha && basic.alpha_premultiplied != 0,
            rendered_icc: Vec::new(),
            data_transfer: None,
            data_encoding: None,
            original_icc: false,
            xyb_encoded: basic.uses_original_profile == 0,
            bits_per_sample: basic.bits_per_sample,
            alpha_bits: basic.alpha_bits,
            have_preview: basic.have_preview != 0,
            intensity_target: basic.intensity_target,
            codestream_orientation,
        })
    }

    /// The enum encoding of `target`, if it has one (libjxl's
    /// `JxlDecoderGetColorAsEncodedProfile`, which fails for an ICC-signalled
    /// encoding).
    fn encoded(&mut self, target: JxlColorProfileTarget) -> Option<JxlColorEncoding> {
        let mut encoding = JxlColorEncoding::default();
        (api::jxl_decoder_get_color_as_encoded_profile(self.get(), target, Some(&mut encoding))
            == Status::SUCCESS)
            .then_some(encoding)
    }

    /// Ask for linear sRGB samples (`JxlDecoderSetPreferredColorProfile`), in
    /// the DATA encoding's own color space (RGB or gray).
    fn prefer_linear_srgb(&mut self) -> Result<(), Error> {
        let mut encoding = self
            .encoded(JxlColorProfileTarget::DATA)
            .ok_or(Error::Decode)?;
        encoding.transfer_function = RawTransfer::LINEAR;
        if api::jxl_decoder_set_preferred_color_profile(self.get(), Some(&encoding))
            != Status::SUCCESS
        {
            return Err(self.decode_error());
        }
        Ok(())
    }

    fn data_icc(&mut self) -> Result<Vec<u8>, Error> {
        let mut size = 0;
        if api::jxl_decoder_get_icc_profile_size(
            self.get(),
            JxlColorProfileTarget::DATA,
            Some(&mut size),
        ) != Status::SUCCESS
        {
            return Err(self.decode_error());
        }
        if size > 16 * 1024 * 1024 {
            return Err(Error::ProfileTooLarge);
        }
        let mut profile = Vec::new();
        profile
            .try_reserve_exact(size)
            .map_err(|_| Error::Allocation)?;
        profile.resize(size, 0);
        // SAFETY: The vector is writable for `size` bytes and lives through
        // the getter; the decoder cannot retain this output pointer.
        if unsafe {
            api::jxl_decoder_get_color_as_icc_profile(
                self.get(),
                JxlColorProfileTarget::DATA,
                profile.as_mut_ptr(),
                size,
            )
        } != Status::SUCCESS
        {
            return Err(self.decode_error());
        }
        Ok(profile)
    }
}

impl Drop for Decoder<'_> {
    fn drop(&mut self) {
        // SAFETY: This is the sole owner of a pointer returned by create;
        // destruction also releases any registered input or output pointer.
        unsafe { api::jxl_decoder_destroy(self.raw.as_ptr()) };
    }
}

/// Parse dimensions and emitted color metadata before allocating pixels.
pub fn inspect(input: &[u8], max_pixels: u64) -> Result<ImageInfo, Error> {
    let mut decoder = Decoder::new_for_inspect(input)?;
    let mut info = None;
    loop {
        match decoder.next() {
            Status::BASIC_INFO => info = Some(decoder.info(max_pixels)?),
            Status::COLOR_ENCODING => {
                let mut info = info.ok_or(Error::Decode)?;
                info.rendered_icc = decoder.data_icc()?;
                let data = decoder.encoded(JxlColorProfileTarget::DATA);
                info.data_transfer = data.as_ref().map(Transfer::of);
                info.data_encoding = data.as_ref().map(EncodedColor::from_raw);
                info.original_icc = decoder.encoded(JxlColorProfileTarget::ORIGINAL).is_none();
                return Ok(info);
            }
            Status::ERROR => return Err(decoder.decode_error()),
            Status::NEED_MORE_INPUT | Status::SUCCESS => return Err(Error::Decode),
            _ => return Err(Error::Decode),
        }
    }
}

/// Reconstruct the complete upright image into a caller-owned F32 buffer on
/// one thread. The pixel limit is checked again before registering that buffer.
pub fn decode_into(
    input: &[u8],
    expected: &ImageInfo,
    output: &mut [f32],
    max_pixels: u64,
) -> Result<(), Error> {
    decode_into_with_threads(input, expected, output, max_pixels, 1)
}

/// Reconstruct the complete upright image into a caller-owned F32 buffer,
/// using up to `threads` worker threads when `threads > 1` (and no parallel
/// runner when `threads <= 1`). Output samples are bit-identical across thread
/// counts.
pub fn decode_into_with_threads(
    input: &[u8],
    expected: &ImageInfo,
    output: &mut [f32],
    max_pixels: u64,
    threads: usize,
) -> Result<(), Error> {
    decode_full_into(
        input,
        expected,
        output,
        max_pixels,
        threads,
        EmittedColor::Encoded,
    )
}

/// The color encoding a decode emits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EmittedColor {
    /// The DATA encoding that [`inspect`] reports.
    Encoded,
    /// Linear light with the DATA encoding's color space and primaries.
    LinearSrgb,
}

/// Whether [`decode_linear_srgb_region_into`] can render `input`: an image
/// that [`ImageInfo::renders_linear_srgb`] admits and none of whose frames is
/// blended over other layers. libjxl blends in the original encoding, also
/// for a hidden frame that a later one replaces, and refuses such a frame
/// under any other output encoding.
///
/// Reads the headers only, up to the visible frame.
///
/// # Errors
/// The error of a decode of `input` that fails at the same header: `false`
/// always means an image whose headers were read.
pub fn can_render_linear_srgb(
    input: &[u8],
    expected: &ImageInfo,
    max_pixels: u64,
) -> Result<bool, Error> {
    if !expected.renders_linear_srgb() {
        return Ok(false);
    }
    let declared_pixels = u64::from(expected.width) * u64::from(expected.height);
    let mut decoder = Decoder::new_for_frame_headers(input, declared_pixels, max_pixels)?;
    match decoder.next() {
        Status::FRAME => Ok(!api::jxl_decoder_frames_need_blending(decoder.get_ref())),
        Status::ERROR => Err(decoder.decode_error()),
        _ => Err(Error::Decode),
    }
}

/// `count` zero samples for one of the decode functions, or `None` when the
/// allocation fails. Unlike a reserved and then filled `Vec`, a large buffer
/// comes zeroed from the system, so that the decoder's own writes are the
/// first to touch its pages.
pub fn zeroed_samples(count: usize) -> Option<Vec<f32>> {
    if count == 0 {
        return Some(Vec::new());
    }
    let layout = Layout::array::<f32>(count).ok()?;
    // SAFETY: `layout` has a nonzero size.
    let samples = NonNull::new(unsafe { alloc_zeroed(layout) })?;
    // SAFETY: The global allocator returned this block for the layout of a
    // `Vec<f32>` with capacity `count`, and all-zero bytes are valid samples.
    Some(unsafe { Vec::from_raw_parts(samples.as_ptr().cast(), count, count) })
}

/// Reconstruct `region` as linear sRGB samples, without the round trip
/// through the sRGB transfer function that [`decode_region_into_with_threads`]
/// followed by a caller working in linear light would make. Alpha is
/// unchanged. [`encode_srgb_row`] turns the samples into the ones the other
/// decode functions return.
///
/// # Errors
/// As for [`decode_region_into_with_threads`]; [`Error::Unsupported`] for an
/// image that [`can_render_linear_srgb`] does not admit.
pub fn decode_linear_srgb_region_into(
    input: &[u8],
    expected: &ImageInfo,
    region: Region,
    output: &mut [f32],
    max_pixels: u64,
    threads: usize,
) -> Result<(), Error> {
    if !expected.renders_linear_srgb() {
        return Err(Error::Unsupported);
    }
    let color = EmittedColor::LinearSrgb;
    if region == Region::full(expected) {
        return decode_full_into(input, expected, output, max_pixels, threads, color);
    }
    decode_region_into_inner(
        input,
        expected,
        region,
        output,
        max_pixels,
        threads,
        color,
        #[cfg(test)]
        false,
    )
}

/// Apply the step that [`decode_linear_srgb_region_into`] leaves out to
/// interleaved samples of `channels` channels, in place: the result is bit
/// for bit what [`decode_region_into_with_threads`] returns. An even channel
/// count ends in alpha, which stays.
///
/// # Panics
/// If `channels` is zero.
pub fn encode_srgb_row(samples: &mut [f32], channels: usize) {
    const CHUNK_PIXELS: usize = 64;
    if !channels.is_multiple_of(2) {
        srgb_from_linear_row(samples);
        return;
    }
    let color = channels - 1;
    let mut packed = [0.0f32; CHUNK_PIXELS];
    for chunk in samples.chunks_mut(CHUNK_PIXELS * channels) {
        for channel in 0..color {
            let pixels = chunk.len() / channels;
            for (packed, pixel) in packed.iter_mut().zip(chunk.chunks_exact(channels)) {
                *packed = pixel[channel];
            }
            srgb_from_linear_row(&mut packed[..pixels]);
            for (packed, pixel) in packed.iter().zip(chunk.chunks_exact_mut(channels)) {
                pixel[channel] = *packed;
            }
        }
    }
}

fn decode_full_into(
    input: &[u8],
    expected: &ImageInfo,
    output: &mut [f32],
    max_pixels: u64,
    threads: usize,
    color: EmittedColor,
) -> Result<(), Error> {
    if output.len() != expected.sample_count()? {
        return Err(Error::BufferSize);
    }
    drive(
        input,
        expected,
        max_pixels,
        threads,
        color,
        &mut |decoder, format| {
            let mut bytes = 0;
            if api::jxl_decoder_image_out_buffer_size(decoder, Some(format), Some(&mut bytes))
                != Status::SUCCESS
                || Some(bytes) != output.len().checked_mul(4)
            {
                return Err(Error::BufferSize);
            }
            // SAFETY: output is aligned F32 storage of the exact decoder
            // size; it remains exclusive and live until decoder Drop, which
            // `drive` runs before returning. Concurrent runner tasks write
            // disjoint group-owned coordinates inside `output`.
            if unsafe {
                api::jxl_decoder_set_image_out_buffer(
                    decoder,
                    Some(format),
                    output.as_mut_ptr().cast(),
                    bytes,
                )
            } != Status::SUCCESS
            {
                return Err(Error::Decode);
            }
            Ok(())
        },
        &|| Ok(()),
    )
}

/// Reconstruct the complete upright image on one thread, retaining only
/// `region` in a caller-owned F32 buffer of exactly `region` × channels
/// samples, row major. See [`decode_region_into_with_threads`].
pub fn decode_region_into(
    input: &[u8],
    expected: &ImageInfo,
    region: Region,
    output: &mut [f32],
    max_pixels: u64,
) -> Result<(), Error> {
    decode_region_into_with_threads(input, expected, region, output, max_pixels, 1)
}

/// Reconstruct the complete upright image using up to `threads` worker threads
/// when `threads > 1` (and no parallel runner when `threads <= 1`), retaining
/// only `region` in a caller-owned F32 buffer of exactly `region` × channels
/// samples, row major. The decoder still reconstructs the full frame (it has
/// no region request); only the retained output shrinks. The samples are
/// bit-identical to the same rectangle of [`decode_into`]'s output across all
/// thread counts.
///
/// # Callback contract
///
/// The rows arrive through `jxl_decoder_set_image_out_callback`, an
/// `unsafe extern "C"` function pointer plus an opaque pointer:
///
/// - **Ownership and lifetime.** The opaque pointer is a shared reference to
///   a stack-owned [`RegionSink`] declared before the decoder is created, and
///   the sink holds the only raw pointer derived from `output`. `drive`
///   destroys the decoder (and joins/destroys any parallel runner) before it
///   returns, so neither pointer is used after the sink and the caller's
///   borrow of `output` end. `output` is not touched through its slice while
///   the decoder exists.
/// - **Arguments.** The port's write stage calls it with upright coordinates
///   `(x, y)`, a pixel count and a pointer to that many initialized pixels in
///   the registered format (one pixel per call for transposing
///   orientations). The sink copies bytes, so it needs no source alignment,
///   and it rejects any run outside the upright image instead of trusting it.
/// - **Panics.** Unwinding out of an `extern "C"` function aborts the
///   process, and the port requires that callbacks never unwind. The body runs
///   under `catch_unwind`; a panic marks the sink failed via `AtomicBool`,
///   later calls are ignored, and the decode returns `Decode` after control
///   returns to Rust.
/// - **Reentrancy and threads.** When `threads <= 1`, no parallel runner is
///   registered and the callback runs synchronously on the calling thread.
///   When `threads > 1`, libjxl's thread parallel runner invokes the callback
///   concurrently from worker threads during `jxl_decoder_process_input` for
///   disjoint group-owned upright pixel rectangles (the same disjointness
///   invariant `WriteToOutputStage` relies on for its direct buffer writes).
///   The callback never calls into the decoder. All geometry fields on
///   [`RegionSink`] are immutable, concurrent byte writes target disjoint
///   ranges of `output`, and mutable progress/failure state lives in
///   [`AtomicU64`] and [`AtomicBool`].
/// - **Completeness.** The decode succeeds only after FULL_IMAGE and SUCCESS
///   and if the number of region pixels written equals the region's area; a
///   truncated or failed decode never returns partly written samples as
///   success.
pub fn decode_region_into_with_threads(
    input: &[u8],
    expected: &ImageInfo,
    region: Region,
    output: &mut [f32],
    max_pixels: u64,
    threads: usize,
) -> Result<(), Error> {
    decode_region_into_inner(
        input,
        expected,
        region,
        output,
        max_pixels,
        threads,
        EmittedColor::Encoded,
        #[cfg(test)]
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn decode_region_into_inner(
    input: &[u8],
    expected: &ImageInfo,
    region: Region,
    output: &mut [f32],
    max_pixels: u64,
    threads: usize,
    color: EmittedColor,
    #[cfg(test)] inject_panic: bool,
) -> Result<(), Error> {
    if output.len() != expected.region_sample_count(region)? {
        return Err(Error::BufferSize);
    }
    let pixel_bytes = expected.channels as usize * 4;
    let sink = RegionSink {
        output: output.as_mut_ptr().cast(),
        output_bytes: output.len() * 4,
        width: expected.width as usize,
        height: expected.height as usize,
        x0: region.x as usize,
        y0: region.y as usize,
        x1: region.x as usize + region.width as usize,
        y1: region.y as usize + region.height as usize,
        pixel_bytes,
        row_bytes: region.width as usize * pixel_bytes,
        written: AtomicU64::new(0),
        failed: AtomicBool::new(false),
        #[cfg(test)]
        inject_panic,
        #[cfg(test)]
        caller_thread: std::thread::current().id(),
        #[cfg(test)]
        saw_worker_thread: AtomicBool::new(false),
    };
    let opaque = std::ptr::from_ref(&sink).cast_mut().cast::<c_void>();
    let drive_result = drive(
        input,
        expected,
        max_pixels,
        threads,
        color,
        &mut |decoder, format| {
            // SAFETY: See the callback contract above: `opaque` points to
            // `sink`, which outlives the decoder (and its parallel runner)
            // that `drive` destroys before returning; the callback only reads
            // it as `&RegionSink`, never unwinds and never reenters the
            // decoder.
            if unsafe {
                api::jxl_decoder_set_image_out_callback(
                    decoder,
                    Some(format),
                    Some(region_callback),
                    opaque,
                )
            } != Status::SUCCESS
            {
                return Err(Error::Decode);
            }
            Ok(())
        },
        &|| {
            if sink.failed.load(Ordering::Acquire) {
                Err(Error::Decode)
            } else {
                Ok(())
            }
        },
    );
    #[cfg(test)]
    LAST_CALLBACK_ON_WORKER.with(|flag| flag.set(sink.saw_worker_thread.load(Ordering::Acquire)));
    drive_result?;
    let pixels = u64::from(region.width) * u64::from(region.height);
    if sink.failed.load(Ordering::Acquire) || sink.written.load(Ordering::Acquire) != pixels {
        return Err(Error::Decode);
    }
    Ok(())
}

/// The retained region of one decode; see [`decode_region_into_with_threads`].
struct RegionSink {
    /// Derived once from the caller's `&mut [f32]`; writable for
    /// `output_bytes` bytes while the decoder exists. Concurrent runner
    /// callbacks write disjoint upright pixel ranges inside this buffer.
    output: *mut u8,
    output_bytes: usize,
    width: usize,
    height: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    pixel_bytes: usize,
    row_bytes: usize,
    written: AtomicU64,
    failed: AtomicBool,
    #[cfg(test)]
    inject_panic: bool,
    #[cfg(test)]
    caller_thread: std::thread::ThreadId,
    #[cfg(test)]
    saw_worker_thread: AtomicBool,
}

impl RegionSink {
    /// Copy the part of one emitted upright run that lies in the region.
    /// Returns false for a run the decoder cannot legitimately emit.
    fn accept(&self, x: usize, y: usize, count: usize, pixels: *const u8) -> bool {
        #[cfg(test)]
        if std::thread::current().id() != self.caller_thread {
            self.saw_worker_thread.store(true, Ordering::Relaxed);
        }
        #[cfg(test)]
        if self.inject_panic {
            panic!("injected image-out callback panic");
        }
        let Some(end) = x.checked_add(count) else {
            return false;
        };
        if pixels.is_null() || y >= self.height || end > self.width {
            return false;
        }
        if y < self.y0 || y >= self.y1 {
            return true;
        }
        let start = x.max(self.x0);
        let stop = end.min(self.x1);
        if start >= stop {
            return true;
        }
        let from = (start - x) * self.pixel_bytes;
        let to = (y - self.y0) * self.row_bytes + (start - self.x0) * self.pixel_bytes;
        let len = (stop - start) * self.pixel_bytes;
        if to + len > self.output_bytes {
            return false;
        }
        // SAFETY: The port passes `count` initialized pixels of
        // `pixel_bytes` each and `from + len <= count * pixel_bytes`.
        // `output` is the caller's exclusive F32 buffer, writable for
        // `output_bytes` (checked above) and disjoint from decoder scratch;
        // libjxl's render pipeline dispatches disjoint upright pixel
        // coordinates across runner threads, so concurrent calls never write
        // overlapping byte ranges. A byte copy needs no alignment of either
        // side.
        unsafe {
            std::ptr::copy_nonoverlapping(pixels.add(from), self.output.add(to), len);
        }
        self.written
            .fetch_add((stop - start) as u64, Ordering::Relaxed);
        true
    }
}

/// The image-out callback registered by [`decode_region_into_with_threads`].
///
/// # Safety
/// `opaque` is the `&RegionSink` registered with the decoder and is live;
/// `pixels` points to `count` initialized pixels of the registered format.
unsafe extern "C" fn region_callback(
    opaque: *mut c_void,
    x: usize,
    y: usize,
    count: usize,
    pixels: *const c_void,
) {
    // SAFETY: The registration in decode_region_into_inner passes a pointer to
    // its stack sink, which outlives the decoder and its parallel runner; only
    // shared access is made, and every mutable field is atomic.
    let sink = unsafe { &*opaque.cast_const().cast::<RegionSink>() };
    if sink.failed.load(Ordering::Acquire) {
        return;
    }
    // Never unwind across this extern "C" boundary or the port's frames.
    let accepted =
        catch_unwind(AssertUnwindSafe(|| sink.accept(x, y, count, pixels.cast()))).unwrap_or(false);
    if !accepted {
        sink.failed.store(true, Ordering::Release);
    }
}

/// The event loop shared by both outputs: header and color checks against
/// `expected`, per-frame and cumulative frame bounds enforced before frame
/// allocation, `FRAME` header verification, one output registration, and
/// FULL_IMAGE then SUCCESS. `poll` runs after every event so a failed callback
/// stops the decode early. The decoder (and any parallel runner and memory
/// manager) is destroyed before this returns.
fn drive(
    input: &[u8],
    expected: &ImageInfo,
    max_pixels: u64,
    threads: usize,
    output_color: EmittedColor,
    register: &mut dyn FnMut(&mut JxlDecoder, &JxlPixelFormat) -> Result<(), Error>,
    poll: &dyn Fn() -> Result<(), Error>,
) -> Result<(), Error> {
    let declared_pixels = u64::from(expected.width) * u64::from(expected.height);
    let mut decoder = Decoder::new_for_decode(input, declared_pixels, max_pixels, threads)?;
    let mut checked = false;
    let mut color = false;
    let mut full = false;
    let result = loop {
        let status = decoder.next();
        if let Err(err) = poll() {
            break Err(err);
        }
        match status {
            Status::BASIC_INFO => {
                let actual = match decoder.info(max_pixels) {
                    Ok(actual) => actual,
                    Err(err) => break Err(err),
                };
                if actual.width != expected.width
                    || actual.height != expected.height
                    || actual.channels != expected.channels
                    || actual.alpha_premultiplied != expected.alpha_premultiplied
                {
                    break Err(Error::Decode);
                }
                checked = true;
            }
            Status::COLOR_ENCODING => {
                let icc = match decoder.data_icc() {
                    Ok(icc) => icc,
                    Err(err) => break Err(err),
                };
                if !checked || icc != expected.rendered_icc {
                    break Err(Error::Decode);
                }
                if output_color == EmittedColor::LinearSrgb
                    && let Err(err) = decoder.prefer_linear_srgb()
                {
                    break Err(err);
                }
                color = true;
            }
            Status::FRAME => {
                if !color || full {
                    break Err(Error::Decode);
                }
                if let Err(err) = decoder.check_frame_header(max_pixels) {
                    break Err(err);
                }
                if output_color == EmittedColor::LinearSrgb
                    && api::jxl_decoder_frames_need_blending(decoder.get_ref())
                {
                    break Err(Error::Unsupported);
                }
            }
            Status::NEED_IMAGE_OUT_BUFFER => {
                if !color || full {
                    break Err(Error::Decode);
                }
                if let Err(err) = register(decoder.get(), &expected.format()) {
                    break Err(if decoder.memory_manager.manager().allocation_failed() {
                        Error::Allocation
                    } else {
                        err
                    });
                }
            }
            Status::FULL_IMAGE => full = true,
            Status::SUCCESS if full => break Ok(()),
            Status::ERROR => {
                break Err(match decoder.decode_error() {
                    // A hidden blended frame fails before a FRAME event.
                    Error::Decode
                        if output_color == EmittedColor::LinearSrgb
                            && api::jxl_decoder_frames_need_blending(decoder.get_ref()) =>
                    {
                        Error::Unsupported
                    }
                    err => err,
                });
            }
            Status::NEED_MORE_INPUT | Status::SUCCESS => break Err(Error::Decode),
            _ => break Err(Error::Unsupported),
        }
    };
    #[cfg(test)]
    LAST_SPAWNED_THREADS.with(|count| count.set(decoder.spawned_threads()));
    result
}

#[cfg(test)]
mod tests {
    use super::{
        Error, FAIL_RUNNER_CREATE, ImageInfo, LAST_CALLBACK_ON_WORKER, LAST_SPAWNED_THREADS,
        Region, RunnerError, Transfer, decode_into, decode_into_with_threads, decode_region_into,
        decode_region_into_inner, decode_region_into_with_threads, inspect,
    };
    use jxl::jxl::frame_header::BlendMode;

    const SAMPLE: &[u8] = include_bytes!("../../../tests/fixtures/sample.jxl");
    const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");

    fn full(bytes: &[u8]) -> (ImageInfo, Vec<f32>) {
        let info = inspect(bytes, 1 << 24).unwrap();
        let mut output = vec![0f32; info.sample_count().unwrap()];
        decode_into(bytes, &info, &mut output, 1 << 24).unwrap();
        (info, output)
    }

    fn region(bytes: &[u8], info: &ImageInfo, region: Region) -> Result<Vec<f32>, Error> {
        let mut output = vec![f32::NAN; info.region_sample_count(region)?];
        decode_region_into(bytes, info, region, &mut output, 1 << 24)?;
        Ok(output)
    }

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Region {
        Region {
            x,
            y,
            width,
            height,
        }
    }

    /// Lossless and lossy fixtures with every EXIF orientation (the
    /// transposing ones reach the callback one pixel per call), gray, gray
    /// with alpha, straight and associated alpha, and XYB.
    fn callback_fixtures() -> Vec<(String, Vec<u8>)> {
        let mut names = vec!["tests/fixtures/sample.jxl".to_owned()];
        for n in 1..=8 {
            names.push(format!("tests/fixtures/orientation/jxl-{n}.jxl"));
            names.push(format!(
                "codecs/libjxl-rs/tests/data/decoder-geometry/orientation-{n}.jxl"
            ));
        }
        for name in [
            "codecs/libjxl-rs/tests/data/jpeg-reconstruction/gray.jxl",
            "codecs/libjxl-rs/tests/data/effects_gray_alpha16.jxl",
            "codecs/libjxl-rs/tests/data/effects_rgb_alpha8.jxl",
            "codecs/libjxl-rs/tests/data/extra-channel-alpha-1-up-1-shift-0.jxl",
            "codecs/libjxl-rs/tests/data/extra-channel-alpha-0-up-1-shift-0.jxl",
            "tests/fixtures/jxl-color/lossless-p3.jxl",
            "tests/fixtures/jxl-color/xyb-p3.jxl",
        ] {
            names.push(name.to_owned());
        }
        names
            .into_iter()
            .map(|name| {
                let bytes = std::fs::read(format!("{ROOT}{name}")).unwrap();
                (name, bytes)
            })
            .collect()
    }

    #[test]
    fn region_callback_matches_the_buffer_path_bit_for_bit() {
        for (name, bytes) in callback_fixtures() {
            let (info, expected) = full(&bytes);
            let (w, h) = (info.width, info.height);
            let channels = info.channels as usize;
            let bits = |samples: &[f32]| samples.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
            let whole = region(&bytes, &info, Region::full(&info)).unwrap();
            assert_eq!(bits(&whole), bits(&expected), "{name}: full region");
            // Corners, 1-pixel crops, odd offsets, the far edges, a single
            // row and a single column.
            let mut regions = vec![
                rect(0, 0, 1, 1),
                rect(w - 1, h - 1, 1, 1),
                rect(w - 1, 0, 1, 1),
                rect(0, h - 1, 1, 1),
                rect(w - 1, 0, 1, h),
                rect(0, h - 1, w, 1),
                rect(0, h / 2, w, 1),
                rect(w / 2, 0, 1, h),
            ];
            if w >= 4 && h >= 4 {
                regions.push(rect(1, 3, w - 2, h - 3));
                // Odd offsets near the center, to the far edges.
                let (x, y) = ((w / 2) | 1, (h / 2) | 1);
                regions.push(rect(x, y, w - x, h - y));
                regions.push(rect(3.min(w - 2), 1, 1.max(w / 3), 1.max(h / 3)));
            }
            for crop in regions {
                let got = region(&bytes, &info, crop).unwrap();
                let mut want = Vec::new();
                for y in crop.y..crop.y + crop.height {
                    let start = (y * w + crop.x) as usize * channels;
                    want.extend_from_slice(
                        &expected[start..start + crop.width as usize * channels],
                    );
                }
                assert_eq!(bits(&got), bits(&want), "{name}: {crop:?}");
            }
        }
    }

    #[test]
    fn region_requests_are_checked_before_decoding() {
        let info = inspect(SAMPLE, 35).unwrap();
        for crop in [
            rect(0, 0, 0, 1),
            rect(0, 0, 1, 0),
            rect(7, 0, 1, 1),
            rect(0, 5, 1, 1),
            rect(6, 0, 2, 1),
            rect(u32::MAX, 0, 2, 1),
            rect(0, u32::MAX, 1, 2),
        ] {
            assert_eq!(info.region_sample_count(crop), Err(Error::BufferSize));
            let mut output = vec![f32::NAN; 3];
            assert_eq!(
                decode_region_into(SAMPLE, &info, crop, &mut output, 35),
                Err(Error::BufferSize),
                "{crop:?}"
            );
        }
        let mut wrong = vec![f32::NAN; 5];
        assert_eq!(
            decode_region_into(SAMPLE, &info, rect(1, 1, 2, 1), &mut wrong, 35),
            Err(Error::BufferSize)
        );
        assert!(wrong.iter().all(|s| s.is_nan()));
    }

    #[test]
    fn region_decode_rejects_truncation_and_foreign_info() {
        let info = inspect(SAMPLE, 35).unwrap();
        let crop = rect(2, 1, 3, 2);
        let mut output = vec![f32::NAN; info.region_sample_count(crop).unwrap()];
        assert_eq!(
            decode_region_into(&SAMPLE[..SAMPLE.len() / 2], &info, crop, &mut output, 35),
            Err(Error::Decode)
        );
        let other = include_bytes!("../../../codecs/libjxl-rs/tests/data/effects_rgb_alpha8.jxl");
        let mut output = vec![f32::NAN; info.region_sample_count(crop).unwrap()];
        assert_eq!(
            decode_region_into(other, &info, crop, &mut output, 1_000),
            Err(Error::Decode)
        );
        // The mismatch is found at basic info, before any callback.
        assert!(output.iter().all(|sample| sample.is_nan()));
        assert_eq!(
            decode_region_into(SAMPLE, &info, crop, &mut output, 34),
            Err(Error::PixelLimit {
                pixels: 35,
                limit: 34
            })
        );
    }

    #[test]
    fn a_panicking_callback_fails_the_decode_without_unwinding_through_the_port() {
        let multigroup = std::fs::read(format!(
            "{ROOT}tests/fixtures/jxl-deep/d10-2049x40-a0-d1.jxl"
        ))
        .unwrap();
        for (name, bytes) in [
            ("sample", SAMPLE),
            ("multigroup-vardct", multigroup.as_slice()),
        ] {
            let info = inspect(bytes, 1 << 24).unwrap();
            let crop = rect(1, 1, info.width - 2, info.height - 2);
            let mut output = vec![0f32; info.region_sample_count(crop).unwrap()];
            for threads in [1, 4] {
                let result = decode_region_into_inner(
                    bytes,
                    &info,
                    crop,
                    &mut output,
                    1 << 24,
                    threads,
                    super::EmittedColor::Encoded,
                    true,
                );
                assert_eq!(result, Err(Error::Decode), "{name} threads={threads}");
                // The decoder (and runner) were destroyed normally; the next
                // decode succeeds cleanly.
                decode_region_into_with_threads(bytes, &info, crop, &mut output, 1 << 24, threads)
                    .unwrap();
                assert!(
                    output.iter().all(|sample| sample.is_finite()),
                    "{name} threads={threads}"
                );
            }
        }
    }

    #[test]
    fn parallel_decode_matches_single_thread_bit_for_bit() {
        let mut fixtures = callback_fixtures();
        for name in [
            "tests/fixtures/jxl-deep/d10-2049x40-a0-d1.jxl",
            "tests/fixtures/jxl-deep/d16-2049x40-a1-lossless.jxl",
            "tests/fixtures/jxl-lossless/rgba-2049x40.jxl",
            "tests/fixtures/jxl-lossless/rgb-2049x40.jxl",
            "tests/fixtures/jxl-lossless/rgb-300x260.jxl",
            "codecs/libjxl-rs/tests/data/jpeg-reconstruction/large-progressive.jxl",
            "codecs/libjxl-rs/tests/data/jpeg-reconstruction/chunked-baseline.jxl",
        ] {
            let bytes = std::fs::read(format!("{ROOT}{name}")).unwrap();
            fixtures.push((name.to_owned(), bytes));
        }
        let bits = |samples: &[f32]| samples.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
        for (name, bytes) in fixtures {
            let info = inspect(&bytes, 1 << 24).unwrap();
            let mut serial_full = vec![0f32; info.sample_count().unwrap()];
            decode_into_with_threads(&bytes, &info, &mut serial_full, 1 << 24, 1).unwrap();
            let expected_full = bits(&serial_full);
            let crop = rect(
                info.width / 5,
                info.height / 5,
                (info.width / 2).max(1),
                (info.height / 2).max(1),
            );
            let mut serial_crop = vec![f32::NAN; info.region_sample_count(crop).unwrap()];
            decode_region_into_with_threads(&bytes, &info, crop, &mut serial_crop, 1 << 24, 1)
                .unwrap();
            let expected_crop = bits(&serial_crop);

            for threads in [0, 2, 4, 8] {
                let mut got_full = vec![f32::NAN; info.sample_count().unwrap()];
                decode_into_with_threads(&bytes, &info, &mut got_full, 1 << 24, threads).unwrap();
                assert_eq!(
                    bits(&got_full),
                    expected_full,
                    "{name}: decode_into threads={threads}"
                );
                let mut got_crop = vec![f32::NAN; info.region_sample_count(crop).unwrap()];
                decode_region_into_with_threads(
                    &bytes,
                    &info,
                    crop,
                    &mut got_crop,
                    1 << 24,
                    threads,
                )
                .unwrap();
                assert_eq!(
                    bits(&got_crop),
                    expected_crop,
                    "{name}: decode_region_into threads={threads}"
                );
            }
        }
    }

    #[test]
    fn checks_pixel_limit_before_output() {
        assert_eq!(
            inspect(SAMPLE, 34).unwrap_err(),
            Error::PixelLimit {
                pixels: 35,
                limit: 34
            }
        );
        let info = inspect(SAMPLE, 35).unwrap();
        assert_eq!((info.width, info.height, info.channels), (7, 5, 3));
        let mut short = [0f32; 1];
        assert_eq!(
            decode_into(SAMPLE, &info, &mut short, 35),
            Err(Error::BufferSize)
        );
    }

    #[test]
    fn rejects_missing_tail_before_returning_pixels() {
        let info = inspect(SAMPLE, 35).unwrap();
        let mut output = vec![0f32; info.sample_count().unwrap()];
        assert_eq!(
            decode_into(&SAMPLE[..SAMPLE.len() / 2], &info, &mut output, 35),
            Err(Error::Decode)
        );
        decode_into(SAMPLE, &info, &mut output, 35).unwrap();
        assert!(output.iter().all(|sample| sample.is_finite()));
    }

    #[test]
    fn rejects_layouts_outside_the_engine_contract_before_pixels() {
        const DATA: &str = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../codecs/libjxl-rs/tests/data/"
        );
        // Float alpha (exponent bits), spot colors and several alpha/spot
        // channels are each reported as Unsupported. The external conformance
        // run covers animation and CMYK rejection.
        for name in [
            "modular-rgb-alpha-float24e7.jxl",
            "extra-channel-spot-signed-extreme-binary-name.jxl",
            "extra-channel-multiple-alpha-spots-float.jxl",
        ] {
            let bytes = std::fs::read(format!("{DATA}{name}")).unwrap();
            assert_eq!(
                inspect(&bytes, 1 << 30).unwrap_err(),
                Error::Unsupported,
                "{name}"
            );
        }
    }

    #[test]
    fn reports_animation_as_its_own_reason() {
        let animated = include_bytes!(
            "../../../codecs/libjxl-rs/tests/data/decoder-geometry/sequence-reference-overwrite-animation-1.jxl"
        );
        assert_eq!(inspect(animated, 1 << 30).unwrap_err(), Error::Animation);
    }

    #[test]
    fn exposes_the_data_transfer_of_enum_encodings() {
        const COLOR: &str = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/jxl-color/"
        );
        for (name, transfer) in [
            ("lossless-p3", Transfer::Other),
            ("lossless-pq", Transfer::Pq),
            ("lossless-hlg", Transfer::Hlg),
            ("lossless-custom-pq", Transfer::Pq),
            ("lossless-custom-hlg", Transfer::Hlg),
            ("lossless-e-white-pq", Transfer::Pq),
            ("xyb-custom-pq", Transfer::Pq),
        ] {
            let bytes = std::fs::read(format!("{COLOR}{name}.jxl")).unwrap();
            let info = inspect(&bytes, 1 << 20).unwrap();
            assert_eq!(info.data_transfer, Some(transfer), "{name}");
        }
    }

    /// Which of libjxl's two color routes a file has (#222): an embedded
    /// profile (`original_icc`, no enum DATA encoding) or an enum encoding,
    /// exposed field by field.
    #[test]
    fn exposes_the_embedded_profile_signal_and_the_enum_data_encoding() {
        use super::{ColorSpace, EncodedColor, Primaries, TransferFunction, WhitePoint};
        let read = |path: &str| std::fs::read(format!("{ROOT}{path}")).unwrap();
        let icc = inspect(&read("tests/fixtures/parity/rgb-p3-icc.jxl"), 1 << 20).unwrap();
        assert!(icc.original_icc);
        assert_eq!(icc.data_encoding, None);
        assert_eq!(icc.data_transfer, None);
        for (path, expected) in [
            (
                "tests/fixtures/jxl-color/lossless-p3.jxl",
                EncodedColor {
                    color_space: ColorSpace::Rgb,
                    white_point: WhitePoint::D65,
                    primaries: Primaries::P3,
                    transfer: TransferFunction::Srgb,
                },
            ),
            (
                "tests/fixtures/jxl-color/lossless-dci-p3.jxl",
                EncodedColor {
                    color_space: ColorSpace::Rgb,
                    white_point: WhitePoint::Dci,
                    primaries: Primaries::P3,
                    transfer: TransferFunction::Dci,
                },
            ),
            (
                "tests/fixtures/sample.jxl",
                EncodedColor {
                    color_space: ColorSpace::Rgb,
                    white_point: WhitePoint::D65,
                    primaries: Primaries::Srgb,
                    transfer: TransferFunction::Srgb,
                },
            ),
        ] {
            let info = inspect(&read(path), 1 << 20).unwrap();
            assert!(!info.original_icc, "{path}");
            assert_eq!(info.data_encoding, Some(expected), "{path}");
        }
        let gray = inspect(
            &read("codecs/libjxl-rs/tests/data/jpeg-reconstruction/gray.jxl"),
            1 << 20,
        )
        .unwrap();
        let gray = gray.data_encoding.unwrap();
        assert_eq!(
            (gray.color_space, gray.white_point, gray.transfer),
            (ColorSpace::Gray, WhitePoint::D65, TransferFunction::Srgb)
        );
    }

    #[test]
    fn decode_rejects_info_from_another_image_without_registering_output() {
        let info = inspect(SAMPLE, 35).unwrap();
        let other = include_bytes!("../../../codecs/libjxl-rs/tests/data/effects_rgb_alpha8.jxl");
        let mut output = vec![f32::NAN; info.sample_count().unwrap()];
        assert_eq!(
            decode_into(other, &info, &mut output, 1_000),
            Err(Error::Decode)
        );
        // The mismatch is found at basic info, before any output buffer.
        assert!(output.iter().all(|sample| sample.is_nan()));
    }

    #[test]
    fn preserves_grayscale_and_alpha_association() {
        let gray =
            include_bytes!("../../../codecs/libjxl-rs/tests/data/jpeg-reconstruction/gray.jxl");
        let gray = inspect(gray, 1_000).unwrap();
        assert_eq!(gray.channels, 1);
        let gray_alpha =
            include_bytes!("../../../codecs/libjxl-rs/tests/data/effects_gray_alpha16.jxl");
        let gray_alpha = inspect(gray_alpha, 1_000).unwrap();
        assert_eq!(gray_alpha.channels, 2);
        let associated = include_bytes!(
            "../../../codecs/libjxl-rs/tests/data/extra-channel-alpha-1-up-1-shift-0.jxl"
        );
        let associated = inspect(associated, 1_000).unwrap();
        assert_eq!(associated.channels, 4);
        assert!(associated.alpha_premultiplied);
        let straight = include_bytes!(
            "../../../codecs/libjxl-rs/tests/data/extra-channel-alpha-0-up-1-shift-0.jxl"
        );
        let straight = inspect(straight, 1_000).unwrap();
        assert_eq!(straight.channels, 4);
        assert!(!straight.alpha_premultiplied);
    }

    /// Encode a synthetic 8-bit sRGB JXL codestream in memory with the local
    /// libjxl-rs encoder so tests can exercise explicit orientations and
    /// modular group sizes without committing large binary fixtures.
    fn encode_test_jxl(
        width: u32,
        height: u32,
        orientation: jxl::jxl::codestream_header::JxlOrientation,
        lossless: bool,
        modular_group_size: Option<i64>,
    ) -> Vec<u8> {
        let mut pixels = vec![0u8; width as usize * height as usize * 3];
        for y in 0..height as usize {
            for x in 0..width as usize {
                let idx = (y * width as usize + x) * 3;
                pixels[idx] = ((x * 7 + y * 3) & 0xff) as u8;
                pixels[idx + 1] = (((x * 5) ^ (y * 11)) & 0xff) as u8;
                pixels[idx + 2] = ((x.wrapping_mul(13).wrapping_add(y * 17)) & 0xff) as u8;
            }
        }
        encode_pixels(
            &pixels,
            super::JxlDataType::UINT8,
            [width, height, 3, 8],
            orientation,
            lossless,
            modular_group_size,
        )
    }

    /// Encode interleaved sRGB samples of `data_type` in native byte order;
    /// `[width, height, channels, bits]`, where the bits are the header's.
    fn encode_pixels(
        pixels: &[u8],
        data_type: super::JxlDataType,
        [width, height, channels, bits]: [u32; 4],
        orientation: jxl::jxl::codestream_header::JxlOrientation,
        lossless: bool,
        modular_group_size: Option<i64>,
    ) -> Vec<u8> {
        use jxl::jxl::codestream_header::JxlBasicInfo;
        use jxl::jxl::color_encoding::JxlColorEncoding;
        use jxl::jxl::encode::{
            self as enc_api, JxlEncoderFrameSettingId as Id, JxlEncoderStatus as EncStatus,
        };
        use jxl::jxl::types::{JxlEndianness, JxlPixelFormat};

        // SAFETY: Null memory manager selects the default allocator; destroyed
        // before returning.
        let enc_ptr = unsafe { enc_api::jxl_encoder_create(std::ptr::null()) };
        assert!(!enc_ptr.is_null());
        struct EncGuard(*mut enc_api::JxlEncoder);
        impl Drop for EncGuard {
            fn drop(&mut self) {
                // SAFETY: Uniquely owned encoder from `jxl_encoder_create`.
                unsafe { enc_api::jxl_encoder_destroy(self.0) };
            }
        }
        let guard = EncGuard(enc_ptr);
        // SAFETY: Uniquely owned live encoder.
        let enc = unsafe { &mut *guard.0 };
        let mut basic = JxlBasicInfo::zeroed();
        enc_api::jxl_encoder_init_basic_info(&mut basic);
        basic.xsize = width;
        basic.ysize = height;
        basic.bits_per_sample = bits;
        basic.num_color_channels = 3;
        if channels == 4 {
            basic.alpha_bits = bits;
            basic.num_extra_channels = 1;
        }
        basic.uses_original_profile = i32::from(lossless);
        basic.orientation = orientation;
        assert_eq!(
            enc_api::jxl_encoder_set_basic_info(enc, &basic),
            EncStatus::SUCCESS
        );
        let mut color = JxlColorEncoding::default();
        enc_api::jxl_color_encoding_set_to_srgb(&mut color, 0);
        assert_eq!(
            enc_api::jxl_encoder_set_color_encoding(enc, &color),
            EncStatus::SUCCESS
        );
        // SAFETY: `enc` is a live encoder and a null source selects defaults.
        let settings = unsafe { enc_api::jxl_encoder_frame_settings_create(enc, std::ptr::null()) };
        assert!(!settings.is_null());
        // SAFETY: `settings` belongs to live `enc` and is not aliased.
        unsafe {
            if lossless {
                assert_eq!(
                    enc_api::jxl_encoder_frame_settings_set_option(settings, Id::EFFORT, 2),
                    EncStatus::SUCCESS
                );
                assert_eq!(
                    enc_api::jxl_encoder_set_frame_lossless(settings, 1),
                    EncStatus::SUCCESS
                );
            } else {
                assert_eq!(
                    enc_api::jxl_encoder_frame_settings_set_option(settings, Id::EFFORT, 7),
                    EncStatus::SUCCESS
                );
                assert_eq!(
                    enc_api::jxl_encoder_frame_settings_set_option(settings, Id::PATCHES, 0),
                    EncStatus::SUCCESS
                );
                assert_eq!(
                    enc_api::jxl_encoder_set_frame_distance(settings, 1.0),
                    EncStatus::SUCCESS
                );
            }
            if let Some(group_size) = modular_group_size {
                assert_eq!(
                    enc_api::jxl_encoder_frame_settings_set_option(
                        settings,
                        Id::MODULAR_GROUP_SIZE,
                        group_size,
                    ),
                    EncStatus::SUCCESS
                );
            }
            let format = JxlPixelFormat {
                num_channels: channels,
                data_type,
                endianness: JxlEndianness::NATIVE,
                align: 0,
            };
            assert_eq!(
                enc_api::jxl_encoder_add_image_frame(settings, &format, Some(pixels)),
                EncStatus::SUCCESS
            );
        }
        enc_api::jxl_encoder_close_input(enc);
        let mut out = Vec::new();
        loop {
            out.reserve(64 * 1024);
            let start = out.len();
            let mut avail = out.spare_capacity_mut().len();
            let mut next = out.spare_capacity_mut().as_mut_ptr().cast::<u8>();
            // SAFETY: `next` points to `avail` writable bytes of spare capacity.
            let status =
                unsafe { enc_api::jxl_encoder_process_output(enc, &raw mut next, &raw mut avail) };
            let produced = out.spare_capacity_mut().len() - avail;
            // SAFETY: `jxl_encoder_process_output` initialized `produced` bytes.
            unsafe { out.set_len(start + produced) };
            match status {
                EncStatus::SUCCESS => return out,
                EncStatus::NEED_MORE_OUTPUT => {}
                other => panic!("unexpected encoder status {other:?}"),
            }
        }
    }

    #[test]
    fn lazy_runner_sizes_workers_from_actual_frame_work() {
        use jxl::jxl::codestream_header::JxlOrientation;

        let bits = |samples: &[f32]| samples.iter().map(|s| s.to_bits()).collect::<Vec<_>>();

        // 1. Single-group 7x5 fixture: requesting 20 threads spawns 0 workers.
        let small = inspect(SAMPLE, 35).unwrap();
        let mut small_out = vec![0f32; small.sample_count().unwrap()];
        decode_into_with_threads(SAMPLE, &small, &mut small_out, 35, 20).unwrap();
        assert_eq!(LAST_SPAWNED_THREADS.with(std::cell::Cell::get), 0);

        // 2. Single-group 128x128 VarDCT frame: even though AdaptiveDCSmoothing
        //    has 14 serialized DC rows, the frame has 1 group so 0 workers spawn.
        let small_vardct = encode_test_jxl(128, 128, JxlOrientation::IDENTITY, false, None);
        let info = inspect(&small_vardct, 1 << 24).unwrap();
        let mut serial = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&small_vardct, &info, &mut serial, 1 << 24, 1).unwrap();
        let mut parallel = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&small_vardct, &info, &mut parallel, 1 << 24, 20).unwrap();
        assert_eq!(
            LAST_SPAWNED_THREADS.with(std::cell::Cell::get),
            0,
            "single-group 128x128 VarDCT must spawn zero workers"
        );
        assert_eq!(bits(&parallel), bits(&serial));

        // 3. 300x300 lossless modular frame: libjxl selects group_size_shift=2
        //    (512x512 group -> 1 actual group despite exceeding 256x256), so
        //    requesting 20 threads spawns 0 workers instead of 4.
        let big_single_group = encode_test_jxl(300, 300, JxlOrientation::IDENTITY, true, None);
        let info = inspect(&big_single_group, 1 << 24).unwrap();
        let mut serial = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&big_single_group, &info, &mut serial, 1 << 24, 1).unwrap();
        let mut parallel = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&big_single_group, &info, &mut parallel, 1 << 24, 20).unwrap();
        assert_eq!(
            LAST_SPAWNED_THREADS.with(std::cell::Cell::get),
            0,
            "single 512x512 modular group must spawn zero worker threads"
        );
        assert_eq!(bits(&parallel), bits(&serial));

        // 4. 401x256 lossless modular frame: libjxl selects group_size_shift=1
        //    (256x256 groups -> 2 actual groups, 102,656 px >= 65,536), so
        //    requesting 20 threads spawns 2 workers rather than 20.
        let two_groups = encode_test_jxl(401, 256, JxlOrientation::IDENTITY, true, None);
        let info = inspect(&two_groups, 1 << 24).unwrap();
        let mut serial = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&two_groups, &info, &mut serial, 1 << 24, 1).unwrap();
        let mut parallel = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&two_groups, &info, &mut parallel, 1 << 24, 20).unwrap();
        assert_eq!(
            LAST_SPAWNED_THREADS.with(std::cell::Cell::get),
            2,
            "two-group modular frame must cap lazy workers at 2"
        );
        assert_eq!(bits(&parallel), bits(&serial));

        // 5. Small multi-group 320x64 VarDCT frame: crosses the 256 px group
        //    boundary (2 groups) but has only 20,480 px (< 65,536), so
        //    requesting 20 threads stays on the caller with 0 workers spawned.
        let small_multigroup = encode_test_jxl(320, 64, JxlOrientation::IDENTITY, false, None);
        let info = inspect(&small_multigroup, 1 << 24).unwrap();
        let mut serial = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&small_multigroup, &info, &mut serial, 1 << 24, 1).unwrap();
        let mut parallel = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&small_multigroup, &info, &mut parallel, 1 << 24, 20).unwrap();
        assert_eq!(
            LAST_SPAWNED_THREADS.with(std::cell::Cell::get),
            0,
            "small 320x64 multigroup VarDCT must spawn zero workers"
        );
        assert_eq!(bits(&parallel), bits(&serial));
    }

    #[test]
    fn oriented_multigroup_region_callback_runs_on_workers_bit_identically() {
        use jxl::jxl::codestream_header::JxlOrientation;

        let bits = |samples: &[f32]| samples.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
        // Transposing orientations 6 (90 CW) and 8 (90 CCW) emit 1 pixel per
        // `region_callback` invocation; 300x300 has 4 groups so worker threads
        // invoke the callback concurrently across a group boundary.
        for orientation in [JxlOrientation::ROTATE_90_CW, JxlOrientation::ROTATE_90_CCW] {
            let bytes = encode_test_jxl(300, 300, orientation, false, None);
            let info = inspect(&bytes, 1 << 24).unwrap();
            assert_eq!((info.width, info.height), (300, 300));
            assert_eq!(
                u32::from(info.codestream_orientation),
                orientation.0,
                "inspect must report original codestream orientation"
            );
            let crop = rect(180, 180, 110, 110);
            let mut serial = vec![f32::NAN; info.region_sample_count(crop).unwrap()];
            decode_region_into_with_threads(&bytes, &info, crop, &mut serial, 1 << 24, 1).unwrap();
            assert!(!LAST_CALLBACK_ON_WORKER.with(std::cell::Cell::get));
            let expected = bits(&serial);

            for threads in [4, 8] {
                let mut got = vec![f32::NAN; info.region_sample_count(crop).unwrap()];
                decode_region_into_with_threads(&bytes, &info, crop, &mut got, 1 << 24, threads)
                    .unwrap();
                assert_eq!(
                    bits(&got),
                    expected,
                    "orientation={orientation:?} threads={threads}"
                );
                assert_eq!(
                    LAST_SPAWNED_THREADS.with(std::cell::Cell::get),
                    4,
                    "300x300 4-group VarDCT should cap lazy workers at 4"
                );
                assert!(
                    LAST_CALLBACK_ON_WORKER.with(std::cell::Cell::get),
                    "oriented multi-group region_callback must execute on worker threads"
                );
            }
        }
    }

    #[test]
    fn runner_errors_distinguish_allocation_from_thread_spawn() {
        let multigroup = std::fs::read(format!(
            "{ROOT}tests/fixtures/jxl-deep/d10-2049x40-a0-d1.jxl"
        ))
        .unwrap();
        let info = inspect(&multigroup, 1 << 24).unwrap();
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                FAIL_RUNNER_CREATE.with(|flag| flag.set(None));
            }
        }
        let _guard = Guard;

        for (injected, expected) in [
            (RunnerError::Allocation, Error::Allocation),
            (RunnerError::ThreadSpawn, Error::ThreadSpawn),
            (RunnerError::InvalidMemoryManager, Error::Decode),
        ] {
            FAIL_RUNNER_CREATE.with(|flag| flag.set(Some(injected)));
            let mut output = vec![f32::NAN; info.sample_count().unwrap()];
            assert_eq!(
                decode_into_with_threads(&multigroup, &info, &mut output, 1 << 24, 4),
                Err(expected),
                "injected={injected:?}"
            );
            assert!(output.iter().all(|s| s.is_nan()));
        }

        // Single-threaded decode never creates a runner, so it still succeeds.
        FAIL_RUNNER_CREATE.with(|flag| flag.set(Some(RunnerError::ThreadSpawn)));
        let small = inspect(SAMPLE, 35).unwrap();
        let mut small_out = vec![0f32; small.sample_count().unwrap()];
        decode_into_with_threads(SAMPLE, &small, &mut small_out, 35, 1).unwrap();
        assert!(small_out.iter().all(|s| s.is_finite()));
    }

    /// Splice a valid two-frame still JXL codestream whose first frame is a
    /// hidden reference frame (`is_last = false`, `save_as_reference = 1`)
    /// built from `hidden_codestream` and whose second frame is the visible
    /// frame of `visible_codestream`.
    fn splice_hidden_and_visible_frames(
        hidden_codestream: &[u8],
        visible_codestream: &[u8],
    ) -> Vec<u8> {
        use jxl::jxl::dec_bit_reader::BitReader;
        use jxl::jxl::enc_bit_writer::BitWriter;
        use jxl::jxl::enc_fields::write_frame_header;
        use jxl::jxl::enc_toc::{write_toc_permutation, write_toc_sizes};
        use jxl::jxl::frame_header::{FrameHeader, FrameSize, read_frame_header};
        use jxl::jxl::headers::read_size_header;
        use jxl::jxl::image_metadata::{CodecMetadata, read_image_metadata};
        use jxl::jxl::memory_manager::JxlMemoryManager;
        use jxl::jxl::memory_manager_internal::MemoryManagerPtr;
        use jxl::jxl::toc::{num_toc_entries, read_toc};

        fn split_codestream(bytes: &[u8]) -> (CodecMetadata, usize) {
            assert_eq!(&bytes[..2], &[0xff, 0x0a]);
            let mut reader = BitReader::new(&bytes[2..]);
            let mut meta = CodecMetadata::default();
            read_size_header(&mut reader, &mut meta.size).unwrap();
            read_image_metadata(&mut reader, &mut meta.m).unwrap();
            meta.transform_data.nonserialized_xyb_encoded = meta.m.xyb_encoded;
            jxl::jxl::fields::bundle::read(&mut reader, &mut meta.transform_data).unwrap();
            reader.jump_to_byte_boundary().unwrap();
            let consumed = 2 + reader.total_bits_consumed() / 8;
            reader.close().unwrap();
            (meta, consumed)
        }

        let (hidden_meta, hidden_frame_offset) = split_codestream(hidden_codestream);
        let (visible_meta, visible_frame_offset) = split_codestream(visible_codestream);

        let hidden_frame_bytes = &hidden_codestream[hidden_frame_offset..];
        let mut reader = BitReader::new(hidden_frame_bytes);
        let mut fh = FrameHeader::new(Some(&hidden_meta));
        read_frame_header(&mut reader, &mut fh).unwrap();
        let dim = fh.to_frame_dimensions();
        let entries = num_toc_entries(
            dim.num_groups,
            dim.num_dc_groups,
            fh.passes.num_passes as usize,
        );
        let mut sizes = Vec::new();
        let mut perm = Vec::new();
        let mm = JxlMemoryManager::default();
        // SAFETY: `mm` is a live `JxlMemoryManager`; our single-group test
        // frame has no TOC permutation, so `read_toc` performs no allocation.
        let mm_ptr = unsafe { MemoryManagerPtr::from_raw(&raw const mm) };
        read_toc(mm_ptr, entries, &mut reader, &mut sizes, &mut perm).unwrap();
        assert!(perm.is_empty());
        let hidden_sections_offset = reader.total_bits_consumed() / 8;
        reader.close().unwrap();
        let hidden_sections = &hidden_frame_bytes[hidden_sections_offset..];

        // Rebuild Frame 0 against `visible_meta` as a hidden reference frame.
        let mut hidden_fh = FrameHeader::new(Some(&visible_meta));
        hidden_fh.encoding = fh.encoding;
        hidden_fh.flags = fh.flags;
        hidden_fh.color_transform = fh.color_transform;
        hidden_fh.loop_filter = fh.loop_filter.clone();
        hidden_fh.passes = fh.passes.clone();
        hidden_fh.is_last = false;
        hidden_fh.save_as_reference = 1;
        if hidden_meta.xsize() != visible_meta.xsize()
            || hidden_meta.ysize() != visible_meta.ysize()
        {
            hidden_fh.custom_size_or_origin = true;
            hidden_fh.frame_size = FrameSize {
                xsize: hidden_meta.xsize() as u32,
                ysize: hidden_meta.ysize() as u32,
            };
        }
        let mut writer = BitWriter::new();
        write_frame_header(&mut hidden_fh, &mut writer, None).unwrap();
        write_toc_permutation(&[], &mut writer, None).unwrap();
        let toc_sizes: Vec<usize> = sizes.iter().map(|&s| s as usize).collect();
        write_toc_sizes(&toc_sizes, &mut writer, None).unwrap();
        writer.zero_pad_to_byte();

        let mut combined = Vec::new();
        combined.extend_from_slice(&visible_codestream[..visible_frame_offset]);
        combined.extend_from_slice(writer.get_span());
        combined.extend_from_slice(hidden_sections);
        combined.extend_from_slice(&visible_codestream[visible_frame_offset..]);
        combined
    }

    #[test]
    fn hidden_reference_frame_respects_per_frame_group_worker_cap() {
        use jxl::jxl::codestream_header::JxlOrientation;

        let bits = |samples: &[f32]| samples.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
        let single_128 = encode_test_jxl(128, 128, JxlOrientation::IDENTITY, false, None);

        // 1. Two single-group 128x128 VarDCT frames (hidden reference frame +
        //    visible frame): neither frame may spawn workers even though
        //    AdaptiveDCSmoothing has 14 rows on each frame.
        let hidden_then_single = splice_hidden_and_visible_frames(&single_128, &single_128);
        let info = inspect(&hidden_then_single, 1 << 24).unwrap();
        assert_eq!((info.width, info.height), (128, 128));
        let mut serial = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&hidden_then_single, &info, &mut serial, 1 << 24, 1).unwrap();
        let mut parallel = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&hidden_then_single, &info, &mut parallel, 1 << 24, 8).unwrap();
        assert_eq!(
            LAST_SPAWNED_THREADS.with(std::cell::Cell::get),
            0,
            "hidden single-group VarDCT reference frame must not spawn workers"
        );
        assert_eq!(bits(&parallel), bits(&serial));

        // 2. Hidden single-group 128x128 reference frame followed by visible
        //    4-group 300x300 VarDCT frame: frame 0 caps at 0, then frame 1
        //    raises the cap back to 4 (<= construction max 8) and matches
        //    serial bit-for-bit.
        let visible_300 = encode_test_jxl(300, 300, JxlOrientation::IDENTITY, false, None);
        let hidden_then_multi = splice_hidden_and_visible_frames(&single_128, &visible_300);
        let info = inspect(&hidden_then_multi, 1 << 24).unwrap();
        assert_eq!((info.width, info.height), (300, 300));
        let mut serial = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&hidden_then_multi, &info, &mut serial, 1 << 24, 1).unwrap();
        let mut parallel = vec![0f32; info.sample_count().unwrap()];
        decode_into_with_threads(&hidden_then_multi, &info, &mut parallel, 1 << 24, 8).unwrap();
        assert_eq!(
            LAST_SPAWNED_THREADS.with(std::cell::Cell::get),
            4,
            "visible 4-group frame after hidden 1-group frame must spawn 4 workers"
        );
        assert_eq!(bits(&parallel), bits(&serial));
    }

    /// Build a single-frame still JXL codestream whose declared image size is
    /// `1x1` (`visible_codestream`) while its single regular frame has
    /// `custom_size_or_origin = true` and the larger dimensions and sections of
    /// `frame_codestream`.
    fn build_custom_size_single_frame(
        canvas_codestream: &[u8],
        frame_codestream: &[u8],
    ) -> Vec<u8> {
        use jxl::jxl::dec_bit_reader::BitReader;
        use jxl::jxl::enc_bit_writer::BitWriter;
        use jxl::jxl::enc_fields::write_frame_header;
        use jxl::jxl::enc_toc::{write_toc_permutation, write_toc_sizes};
        use jxl::jxl::frame_header::{FrameHeader, FrameSize, read_frame_header};
        use jxl::jxl::headers::read_size_header;
        use jxl::jxl::image_metadata::{CodecMetadata, read_image_metadata};
        use jxl::jxl::memory_manager::JxlMemoryManager;
        use jxl::jxl::memory_manager_internal::MemoryManagerPtr;
        use jxl::jxl::toc::{num_toc_entries, read_toc};

        fn split_codestream(bytes: &[u8]) -> (CodecMetadata, usize) {
            assert_eq!(&bytes[..2], &[0xff, 0x0a]);
            let mut reader = BitReader::new(&bytes[2..]);
            let mut meta = CodecMetadata::default();
            read_size_header(&mut reader, &mut meta.size).unwrap();
            read_image_metadata(&mut reader, &mut meta.m).unwrap();
            meta.transform_data.nonserialized_xyb_encoded = meta.m.xyb_encoded;
            jxl::jxl::fields::bundle::read(&mut reader, &mut meta.transform_data).unwrap();
            reader.jump_to_byte_boundary().unwrap();
            let consumed = 2 + reader.total_bits_consumed() / 8;
            reader.close().unwrap();
            (meta, consumed)
        }

        let (canvas_meta, canvas_frame_offset) = split_codestream(canvas_codestream);
        let (frame_meta, frame_offset) = split_codestream(frame_codestream);
        let frame_bytes = &frame_codestream[frame_offset..];

        let mut reader = BitReader::new(frame_bytes);
        let mut fh = FrameHeader::new(Some(&frame_meta));
        read_frame_header(&mut reader, &mut fh).unwrap();
        let dim = fh.to_frame_dimensions();
        let entries = num_toc_entries(
            dim.num_groups,
            dim.num_dc_groups,
            fh.passes.num_passes as usize,
        );
        let mut sizes = Vec::new();
        let mut perm = Vec::new();
        let mm = JxlMemoryManager::default();
        // SAFETY: `mm` is a live `JxlMemoryManager`; our single-group test
        // frame has no TOC permutation, so `read_toc` performs no allocation.
        let mm_ptr = unsafe { MemoryManagerPtr::from_raw(&raw const mm) };
        read_toc(mm_ptr, entries, &mut reader, &mut sizes, &mut perm).unwrap();
        assert!(perm.is_empty());
        let sections_offset = reader.total_bits_consumed() / 8;
        reader.close().unwrap();
        let sections = &frame_bytes[sections_offset..];

        let mut custom_fh = FrameHeader::new(Some(&canvas_meta));
        custom_fh.encoding = fh.encoding;
        custom_fh.flags = fh.flags;
        custom_fh.color_transform = fh.color_transform;
        custom_fh.loop_filter = fh.loop_filter.clone();
        custom_fh.passes = fh.passes.clone();
        custom_fh.is_last = true;
        custom_fh.custom_size_or_origin = true;
        custom_fh.frame_size = FrameSize {
            xsize: frame_meta.xsize() as u32,
            ysize: frame_meta.ysize() as u32,
        };
        let mut writer = BitWriter::new();
        write_frame_header(&mut custom_fh, &mut writer, None).unwrap();
        write_toc_permutation(&[], &mut writer, None).unwrap();
        let toc_sizes: Vec<usize> = sizes.iter().map(|&s| s as usize).collect();
        write_toc_sizes(&toc_sizes, &mut writer, None).unwrap();
        writer.zero_pad_to_byte();

        let mut combined = Vec::new();
        combined.extend_from_slice(&canvas_codestream[..canvas_frame_offset]);
        combined.extend_from_slice(writer.get_span());
        combined.extend_from_slice(sections);
        combined
    }

    #[test]
    fn oversized_custom_size_regular_and_hidden_frames_are_rejected_by_pixel_limit() {
        use jxl::jxl::codestream_header::JxlOrientation;

        let tiny = encode_test_jxl(1, 1, JxlOrientation::IDENTITY, true, None);
        let big = encode_test_jxl(128, 128, JxlOrientation::IDENTITY, true, None);

        // 1. Single regular frame of custom size 128x128 inside a 1x1 image.
        let regular_oversized = build_custom_size_single_frame(&tiny, &big);
        let info = inspect(&regular_oversized, 64).unwrap();
        assert_eq!((info.width, info.height), (1, 1));
        let mut out = vec![0f32; info.sample_count().unwrap()];
        assert_eq!(
            decode_into(&regular_oversized, &info, &mut out, 64),
            Err(Error::PixelLimit {
                pixels: 128 * 128,
                limit: 64,
            })
        );

        // 2. Hidden reference frame of custom size 128x128 followed by a 1x1 visible frame.
        let hidden_oversized = splice_hidden_and_visible_frames(&big, &tiny);
        let info = inspect(&hidden_oversized, 64).unwrap();
        assert_eq!((info.width, info.height), (1, 1));
        let mut out = vec![0f32; info.sample_count().unwrap()];
        assert_eq!(
            decode_into(&hidden_oversized, &info, &mut out, 64),
            Err(Error::PixelLimit {
                pixels: 128 * 128,
                limit: 64,
            })
        );
        // Region callback path enforces the exact same per-frame pixel bound.
        assert_eq!(
            decode_region_into(&hidden_oversized, &info, Region::full(&info), &mut out, 64),
            Err(Error::PixelLimit {
                pixels: 128 * 128,
                limit: 64,
            })
        );
    }

    /// Build a compact still JXL codestream declaring a 1x1 image followed by
    /// one synthetic custom-size frame header (optionally `REFERENCE_ONLY`
    /// and/or upsampled) with a minimal valid TOC and trailing 1x1 frame.
    fn build_synthetic_custom_frame_codestream(
        frame_width: u32,
        frame_height: u32,
        reference_only: bool,
        upsampling: u32,
    ) -> Vec<u8> {
        use jxl::jxl::codestream_header::JxlOrientation;
        use jxl::jxl::dec_bit_reader::BitReader;
        use jxl::jxl::enc_bit_writer::BitWriter;
        use jxl::jxl::enc_fields::write_frame_header;
        use jxl::jxl::enc_toc::{write_toc_permutation, write_toc_sizes};
        use jxl::jxl::frame_header::{
            ColorTransform, FrameEncoding, FrameHeader, FrameSize, FrameType,
        };
        use jxl::jxl::headers::read_size_header;
        use jxl::jxl::image_metadata::{CodecMetadata, read_image_metadata};
        use jxl::jxl::toc::num_toc_entries;

        let tiny = encode_test_jxl(1, 1, JxlOrientation::IDENTITY, true, None);
        let mut reader = BitReader::new(&tiny[2..]);
        let mut meta = CodecMetadata::default();
        read_size_header(&mut reader, &mut meta.size).unwrap();
        read_image_metadata(&mut reader, &mut meta.m).unwrap();
        meta.transform_data.nonserialized_xyb_encoded = meta.m.xyb_encoded;
        jxl::jxl::fields::bundle::read(&mut reader, &mut meta.transform_data).unwrap();
        reader.jump_to_byte_boundary().unwrap();
        let frame_offset = 2 + reader.total_bits_consumed() / 8;
        reader.close().unwrap();

        let mut fh = FrameHeader::new(Some(&meta));
        fh.encoding = FrameEncoding::MODULAR;
        fh.color_transform = ColorTransform::NONE;
        fh.group_size_shift = 3; // 1024x1024 modular groups -> tiny TOC
        fh.upsampling = upsampling;
        fh.custom_size_or_origin = true;
        fh.frame_size = FrameSize {
            xsize: frame_width,
            ysize: frame_height,
        };
        if reference_only {
            fh.frame_type = FrameType::REFERENCE_ONLY;
            fh.save_as_reference = 1;
            fh.is_last = false;
        } else {
            fh.frame_type = FrameType::REGULAR;
            fh.is_last = true;
        }

        let dim = fh.to_frame_dimensions();
        let entries = num_toc_entries(dim.num_groups, dim.num_dc_groups, 1);
        let mut writer = BitWriter::new();
        write_frame_header(&mut fh, &mut writer, None).unwrap();
        if entries <= 65536 {
            write_toc_permutation(&[], &mut writer, None).unwrap();
            let toc_sizes = vec![1usize; entries];
            write_toc_sizes(&toc_sizes, &mut writer, None).unwrap();
        }
        writer.zero_pad_to_byte();

        let mut out = Vec::new();
        out.extend_from_slice(&tiny[..frame_offset]);
        out.extend_from_slice(writer.get_span());
        if entries <= 65536 {
            out.resize(out.len() + entries, 0);
        }
        if reference_only {
            out.extend_from_slice(&tiny[frame_offset..]);
        }
        out
    }

    /// Repeat a single-frame still JXL's frame payload `extra_zero_duration`
    /// times as zero-duration layers (`is_last = false`, `duration = 0`)
    /// followed by one final visible frame (`is_last = true`).
    fn repeat_zero_duration_layers(single: &[u8], extra_zero_duration: usize) -> Vec<u8> {
        layered(
            single,
            &vec![BlendMode::REPLACE; extra_zero_duration],
            BlendMode::REPLACE,
        )
    }

    /// Repeat the frame of `single` as hidden full-canvas layers, each blended
    /// with its mode over the one below, under a visible one of mode `last`.
    fn layered(single: &[u8], hidden: &[BlendMode], last: BlendMode) -> Vec<u8> {
        use jxl::jxl::dec_bit_reader::BitReader;
        use jxl::jxl::enc_bit_writer::BitWriter;
        use jxl::jxl::enc_fields::write_frame_header;
        use jxl::jxl::enc_toc::{write_toc_permutation, write_toc_sizes};
        use jxl::jxl::frame_header::{FrameHeader, read_frame_header};
        use jxl::jxl::headers::read_size_header;
        use jxl::jxl::image_metadata::{CodecMetadata, read_image_metadata};
        use jxl::jxl::memory_manager::JxlMemoryManager;
        use jxl::jxl::memory_manager_internal::MemoryManagerPtr;
        use jxl::jxl::toc::{num_toc_entries, read_toc};

        let mut reader = BitReader::new(&single[2..]);
        let mut meta = CodecMetadata::default();
        read_size_header(&mut reader, &mut meta.size).unwrap();
        read_image_metadata(&mut reader, &mut meta.m).unwrap();
        meta.transform_data.nonserialized_xyb_encoded = meta.m.xyb_encoded;
        jxl::jxl::fields::bundle::read(&mut reader, &mut meta.transform_data).unwrap();
        reader.jump_to_byte_boundary().unwrap();
        let frame_offset = 2 + reader.total_bits_consumed() / 8;
        reader.close().unwrap();

        let frame_bytes = &single[frame_offset..];
        let mut reader = BitReader::new(frame_bytes);
        let mut fh = FrameHeader::new(Some(&meta));
        read_frame_header(&mut reader, &mut fh).unwrap();
        let dim = fh.to_frame_dimensions();
        let entries = num_toc_entries(
            dim.num_groups,
            dim.num_dc_groups,
            fh.passes.num_passes as usize,
        );
        let mut sizes = Vec::new();
        let mut perm = Vec::new();
        let mm = JxlMemoryManager::default();
        // SAFETY: `mm` is a live `JxlMemoryManager`; our single-group test
        // frame has no TOC permutation.
        let mm_ptr = unsafe { MemoryManagerPtr::from_raw(&raw const mm) };
        read_toc(mm_ptr, entries, &mut reader, &mut sizes, &mut perm).unwrap();
        assert!(perm.is_empty());
        let sections = &frame_bytes[reader.total_bits_consumed() / 8..];
        reader.close().unwrap();

        let write_layer = |mode: BlendMode, is_last: bool| {
            let mut layer_fh = FrameHeader::new(Some(&meta));
            layer_fh.encoding = fh.encoding;
            layer_fh.flags = fh.flags;
            layer_fh.color_transform = fh.color_transform;
            layer_fh.loop_filter = fh.loop_filter.clone();
            layer_fh.passes = fh.passes.clone();
            layer_fh.is_last = is_last;
            layer_fh.blending_info.mode = mode;
            if mode != BlendMode::REPLACE {
                layer_fh.blending_info.source = 1;
            }
            if !is_last {
                layer_fh.save_as_reference = 1;
            }
            let mut writer = BitWriter::new();
            write_frame_header(&mut layer_fh, &mut writer, None).unwrap();
            write_toc_permutation(&[], &mut writer, None).unwrap();
            let toc_sizes: Vec<usize> = sizes.iter().map(|&s| s as usize).collect();
            write_toc_sizes(&toc_sizes, &mut writer, None).unwrap();
            writer.zero_pad_to_byte();

            let mut layer = Vec::new();
            layer.extend_from_slice(writer.get_span());
            layer.extend_from_slice(sections);
            layer
        };
        let mut combined = Vec::new();
        combined.extend_from_slice(&single[..frame_offset]);
        for &mode in hidden {
            combined.extend_from_slice(&write_layer(mode, false));
        }
        if last == BlendMode::REPLACE {
            combined.extend_from_slice(frame_bytes);
        } else {
            combined.extend_from_slice(&write_layer(last, true));
        }
        combined
    }

    fn eotf(encoded: f32) -> f64 {
        let magnitude = f64::from(encoded.abs());
        let linear = if magnitude <= 0.040_45 {
            magnitude / 12.92
        } else {
            ((magnitude + 0.055) / 1.055).powf(2.4)
        };
        linear.copysign(f64::from(encoded))
    }

    /// Linear output is the encoded output without libjxl's sRGB transfer
    /// function: decoding the encoded samples gives the same light within
    /// that function's approximation error. Every orientation, region and
    /// thread count gives the same samples.
    #[test]
    fn linear_output_is_the_encoded_output_without_the_transfer_function() {
        use super::{can_render_linear_srgb, decode_linear_srgb_region_into, encode_srgb_row};
        use jxl::jxl::codestream_header::JxlOrientation;
        let bits = |samples: &[f32]| samples.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
        let mut worst = [0.0_f64; 2];
        for bytes in [
            encode_test_jxl(300, 260, JxlOrientation::IDENTITY, false, None),
            encode_test_jxl(300, 260, JxlOrientation::ROTATE_90_CW, false, None),
            std::fs::read(format!("{ROOT}tests/fixtures/jxl-deep/d12-37x19-a1-d1.jxl")).unwrap(),
            std::fs::read(format!(
                "{ROOT}tests/fixtures/jxl-deep/d10-2049x40-a0-d1.jxl"
            ))
            .unwrap(),
        ] {
            let info = inspect(&bytes, 1 << 24).unwrap();
            assert!(info.xyb_encoded && can_render_linear_srgb(&bytes, &info, 1 << 24).unwrap());
            let full = Region::full(&info);
            let crop = rect(info.width / 3, info.height / 3, info.width / 2, 5);
            let mut encoded = vec![f32::NAN; info.sample_count().unwrap()];
            decode_into(&bytes, &info, &mut encoded, 1 << 24).unwrap();
            let decode = |region: Region, threads| {
                let mut out = vec![f32::NAN; info.region_sample_count(region).unwrap()];
                assert_eq!(
                    decode_linear_srgb_region_into(
                        &bytes,
                        &info,
                        region,
                        &mut out,
                        1 << 24,
                        threads
                    ),
                    Ok(())
                );
                out
            };
            let linear = decode(full, 1);
            let channels = info.channels as usize;
            for (encoded, linear) in encoded
                .chunks_exact(channels)
                .zip(linear.chunks_exact(channels))
            {
                for channel in 0..3 {
                    // As a difference of sRGB codes, where the
                    // approximation has a uniform bound.
                    let light = eotf(encoded[channel]);
                    let slope = if encoded[channel].abs() <= 0.040_45 {
                        1.0 / 12.92
                    } else {
                        2.4 / 1.055
                            * ((f64::from(encoded[channel].abs()) + 0.055) / 1.055).powf(1.4)
                    };
                    let error = (f64::from(linear[channel]) - light).abs() / slope;
                    let extended = usize::from(encoded[channel].abs() > 1.0);
                    worst[extended] = worst[extended].max(error);
                }
                assert_eq!(bits(&encoded[3..]), bits(&linear[3..]), "alpha");
            }
            assert_eq!(bits(&decode(full, 4)), bits(&linear));
            let mut encoded_again = linear.clone();
            for row in encoded_again.chunks_exact_mut(info.width as usize * channels) {
                encode_srgb_row(row, channels);
            }
            assert_eq!(bits(&encoded_again), bits(&encoded));
            let row = info.width as usize * channels;
            let expected: Vec<f32> = (crop.y..crop.y + crop.height)
                .flat_map(|y| {
                    let start = y as usize * row + crop.x as usize * channels;
                    linear[start..start + crop.width as usize * channels].to_vec()
                })
                .collect();
            for threads in [1, 4] {
                assert_eq!(bits(&decode(crop, threads)), bits(&expected));
            }
        }
        eprintln!("largest difference in sRGB code values: {worst:?}");
        // libjxl's rational approximation is within 5e-7 in [0, 1]; above 1
        // its error grows with the value. An 8-bit code is 3.9e-3.
        assert!(worst[0] < 5e-7 && worst[1] < 1e-5, "{worst:?}");
    }

    /// Images whose linear output would be another picture, or would need a
    /// color management system, are not admitted.
    #[test]
    fn linear_output_is_admitted_for_plain_srgb_xyb_images_only() {
        use super::{can_render_linear_srgb, decode_linear_srgb_region_into};
        use jxl::jxl::codestream_header::JxlOrientation;
        let lossless = encode_test_jxl(40, 30, JxlOrientation::IDENTITY, true, None);
        let read = |path: &str| std::fs::read(format!("{ROOT}tests/fixtures/{path}")).unwrap();
        for (name, bytes) in [
            ("lossless", lossless),
            ("p3", read("jxl-color/xyb-p3.jxl")),
            ("pq", read("jxl-color/xyb-pq.jxl")),
            ("icc", read("parity/rgb-p3-icc.jxl")),
            ("linear", read("jxl-color/lossless-linear-srgb.jxl")),
        ] {
            let info = inspect(&bytes, 1 << 20).unwrap();
            assert_eq!(
                can_render_linear_srgb(&bytes, &info, 1 << 20),
                Ok(false),
                "{name}"
            );
            let mut out = vec![0f32; info.sample_count().unwrap()];
            assert_eq!(
                decode_linear_srgb_region_into(
                    &bytes,
                    &info,
                    Region::full(&info),
                    &mut out,
                    1 << 20,
                    1
                ),
                Err(Error::Unsupported),
                "{name}"
            );
        }
        let bytes = encode_test_jxl(40, 30, JxlOrientation::IDENTITY, false, None);
        let mut associated = inspect(&bytes, 1 << 20).unwrap();
        assert!(associated.renders_linear_srgb());
        associated.alpha_premultiplied = true;
        assert!(!associated.renders_linear_srgb());
    }

    fn native_bytes(samples: &[f32]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_ne_bytes()).collect()
    }

    /// Writes `tests/fixtures/jxl-linear/` (see the README there).
    #[test]
    #[ignore = "writes the committed fixtures"]
    fn write_linear_fixtures() {
        use super::JxlDataType;
        use jxl::jxl::codestream_header::JxlOrientation;
        let directory = format!("{ROOT}tests/fixtures/jxl-linear");
        let write = |name: &str, bytes: &[u8]| {
            std::fs::write(format!("{directory}/{name}.jxl"), bytes).unwrap();
        };
        let (width, height) = (64_u32, 48_u32);
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        let mut noise = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 40) as f32 / (1 << 24) as f32
        };
        // Highlights of up to eight times white, one per 4x4 block, and
        // colors outside the sRGB gamut, over mid-tones.
        let mut extended = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let peak = 1.0 + (x / 4 + y / 4 * 16) as f32 / 192.0 * 1.5;
                let pixel = match (x % 4, y % 4) {
                    (1, 1) => [peak, peak, peak],
                    (3, 3) if y >= height / 2 => [peak, -0.2, 0.1],
                    _ => std::array::from_fn(|_| 0.2 + 0.5 * noise()),
                };
                extended.extend(pixel);
            }
        }
        let size = [width, height, 3, 16];
        let up = JxlOrientation::IDENTITY;
        let float = JxlDataType::FLOAT;
        write(
            "extended-d16",
            &encode_pixels(&native_bytes(&extended), float, size, up, false, None),
        );
        // Alpha codes 0 to 15 of 4095 beside opaque pixels.
        let mut translucent = Vec::new();
        for y in 0..height {
            for x in 0..width {
                translucent.extend([noise(), noise(), noise()]);
                translucent.push(match (x / 8 + y / 8) % 3 {
                    0 => 1.0,
                    _ => (noise() * 16.0).floor() / 4095.0,
                });
            }
        }
        let size = [width, height, 4, 12];
        write(
            "low-alpha-d12",
            &encode_pixels(&native_bytes(&translucent), float, size, up, false, None),
        );
        let single = encode_test_jxl(width, height, up, false, None);
        write(
            "hidden-add",
            &layered(
                &single,
                &[BlendMode::REPLACE, BlendMode::ADD],
                BlendMode::REPLACE,
            ),
        );
    }

    /// libjxl blends layers in the original encoding, so an image with a
    /// blended frame is not admitted, whether that frame is the visible one or
    /// a hidden one that the visible one replaces.
    #[test]
    fn blended_layers_do_not_render_linear() {
        use super::{can_render_linear_srgb, decode_linear_srgb_region_into};
        use jxl::jxl::codestream_header::JxlOrientation;
        const ADD: BlendMode = BlendMode::ADD;
        const REPLACE: BlendMode = BlendMode::REPLACE;
        let single = encode_test_jxl(40, 30, JxlOrientation::IDENTITY, false, None);
        for (hidden, last) in [
            (vec![REPLACE], REPLACE),
            (vec![REPLACE], ADD),
            (vec![REPLACE, ADD], REPLACE),
            (vec![REPLACE, ADD, REPLACE], REPLACE),
        ] {
            let blended = last == ADD || hidden.contains(&ADD);
            let bytes = layered(&single, &hidden, last);
            let info = inspect(&bytes, 1 << 20).unwrap();
            assert!(info.renders_linear_srgb());
            assert_eq!(
                can_render_linear_srgb(&bytes, &info, 1 << 20),
                Ok(!blended),
                "{hidden:?} {last:?}"
            );
            let mut out = vec![0f32; info.sample_count().unwrap()];
            // The file itself decodes; only its linear form is refused.
            decode_into(&bytes, &info, &mut out, 1 << 20).unwrap();
            assert_eq!(
                decode_linear_srgb_region_into(
                    &bytes,
                    &info,
                    Region::full(&info),
                    &mut out,
                    1 << 20,
                    1
                ),
                if blended {
                    Err(Error::Unsupported)
                } else {
                    Ok(())
                },
                "{hidden:?} {last:?}"
            );
        }
    }

    /// An input whose headers cannot be read is an error of its own kind and
    /// not an image without linear output (ADR-0042 D3).
    #[test]
    fn a_failed_linear_probe_is_not_a_refusal() {
        use super::{TEST_MEMORY_CAP_OVERRIDE, TEST_OS_OOM_AFTER, can_render_linear_srgb};
        use jxl::jxl::codestream_header::JxlOrientation;
        let bytes = encode_test_jxl(40, 30, JxlOrientation::IDENTITY, false, None);
        let info = inspect(&bytes, 1 << 20).unwrap();
        let probe = |bytes: &[u8], max_pixels| can_render_linear_srgb(bytes, &info, max_pixels);
        assert_eq!(probe(&bytes, 1 << 20), Ok(true));
        assert_eq!(probe(&bytes[..8], 1 << 20), Err(Error::Decode));
        assert_eq!(probe(b"no JPEG XL file", 1 << 20), Err(Error::Decode));
        assert_eq!(
            probe(&bytes, 1000),
            Err(Error::PixelLimit {
                pixels: 1200,
                limit: 1000
            })
        );
        // Allocation failures at the decoder's creation and while it reads,
        // up to a cap that is large enough.
        let mut refused = 0;
        for cap in std::iter::once(0).chain((0..20).map(|shift| 1 << shift)) {
            TEST_MEMORY_CAP_OVERRIDE.with(|cell| cell.set(Some((cap, cap))));
            let result = probe(&bytes, 1 << 20);
            TEST_MEMORY_CAP_OVERRIDE.with(|cell| cell.set(None));
            if result != Ok(true) {
                assert_eq!(result, Err(Error::Allocation), "{cap}");
                refused = cap;
            }
        }
        assert!(refused >= 1 << 10, "{refused}");
        TEST_OS_OOM_AFTER.with(|cell| cell.set(Some(0)));
        let result = probe(&bytes, 1 << 20);
        TEST_OS_OOM_AFTER.with(|cell| cell.set(None));
        assert_eq!(result, Err(Error::Allocation));
    }

    #[test]
    fn huge_30000x30000_regular_reference_and_upsampled_frames_fail_fast_without_allocation() {
        const DEFAULT_MAX_PIXELS: u64 = 100_000_000;
        for (name, reference_only, upsampling) in [
            ("regular-30000x30000", false, 1),
            ("reference-only-30000x30000", true, 1),
            ("upsampled-8x-30000x30000", false, 8),
            ("reference-only-upsampled-8x-30000x30000", true, 8),
        ] {
            let bytes =
                build_synthetic_custom_frame_codestream(30_000, 30_000, reference_only, upsampling);
            let info = inspect(&bytes, DEFAULT_MAX_PIXELS).unwrap();
            assert_eq!((info.width, info.height), (1, 1), "{name}");
            let mut out = vec![0f32; info.sample_count().unwrap()];
            assert_eq!(
                decode_into(&bytes, &info, &mut out, DEFAULT_MAX_PIXELS),
                Err(Error::PixelLimit {
                    pixels: 900_000_000,
                    limit: DEFAULT_MAX_PIXELS,
                }),
                "{name}"
            );
            // Frame header rejection happens before TOC or frame buffers are allocated.
            let peak = super::LAST_PEAK_CODEC_BYTES.with(std::cell::Cell::get);
            assert!(
                peak < 1024 * 1024,
                "{name}: expected < 1 MiB peak codec memory, got {peak} bytes"
            );
        }
    }

    #[test]
    fn cumulative_zero_duration_layers_and_frame_count_flood_are_rejected() {
        use jxl::jxl::codestream_header::JxlOrientation;

        // 1. 4 layers of 8x8 (= 256 px == 4 * 64) succeeds under max_pixels = 64.
        let tile = encode_test_jxl(8, 8, JxlOrientation::IDENTITY, true, None);
        let four_layers = repeat_zero_duration_layers(&tile, 3);
        let info = inspect(&four_layers, 64).unwrap();
        let mut out = vec![0f32; info.sample_count().unwrap()];
        decode_into(&four_layers, &info, &mut out, 64).unwrap();

        // 2. 5 layers of 8x8 (= 320 px > 4 * 64 = 256) is rejected as PixelLimit.
        let five_layers = repeat_zero_duration_layers(&tile, 4);
        assert_eq!(
            decode_into(&five_layers, &info, &mut out, 64),
            Err(Error::PixelLimit {
                pixels: 320,
                limit: 256,
            })
        );

        // 3. 65 tiny 1x1 layers (> MAX_STILL_FRAMES = 64) is rejected as FrameLimit
        //    even under the 100 MP default max_pixels.
        let tiny = encode_test_jxl(1, 1, JxlOrientation::IDENTITY, true, None);
        let flood = repeat_zero_duration_layers(&tiny, super::MAX_STILL_FRAMES);
        let tiny_info = inspect(&flood, 100_000_000).unwrap();
        let mut tiny_out = vec![0f32; tiny_info.sample_count().unwrap()];
        assert_eq!(
            decode_into(&flood, &tiny_info, &mut tiny_out, 100_000_000),
            Err(Error::FrameLimit {
                frames: super::MAX_STILL_FRAMES + 1,
                limit: super::MAX_STILL_FRAMES,
            })
        );
    }

    #[test]
    fn capped_memory_manager_enforces_caps_alignment_and_thread_safety() {
        use std::sync::Arc;
        use std::sync::atomic::Ordering;

        let mm = Arc::new(super::CappedMemoryManager::new(4096, 8192));
        // Zero-size allocation returns a non-null, aligned, freeable pointer.
        let z = mm.alloc_block(0, false);
        assert!(!z.is_null());
        assert_eq!((z as usize) % super::ALLOC_ALIGN, 0);
        // SAFETY: `z` was returned by `mm.alloc_block` and has not been freed.
        unsafe { mm.free_block(z) };
        assert_eq!(mm.live_bytes.load(Ordering::Acquire), 0);
        assert_eq!(mm.live_allocs.load(Ordering::Acquire), 0);

        // Exceeding `in_use_cap` fails cleanly and marks `allocation_failed`.
        let p1 = mm.alloc_block(2000, false);
        assert!(!p1.is_null());
        assert_eq!((p1 as usize) % super::ALLOC_ALIGN, 0);
        let p2 = mm.alloc_block(2200, false);
        assert!(p2.is_null());
        assert!(mm.allocation_failed());
        // SAFETY: `p1` was returned by `mm.alloc_block`.
        unsafe { mm.free_block(p1) };
        assert_eq!(mm.live_bytes.load(Ordering::Acquire), 0);

        // Concurrent alloc/free across worker threads leaves zero leaked bytes.
        let mt = Arc::new(super::CappedMemoryManager::new(1 << 20, 8 << 20));
        let mut handles = Vec::new();
        for _ in 0..4 {
            let mt = Arc::clone(&mt);
            handles.push(std::thread::spawn(move || {
                for i in 0..200 {
                    let size = (i % 64) * 32;
                    let ptr = mt.alloc_block(size, false);
                    assert!(!ptr.is_null());
                    assert_eq!((ptr as usize) % super::ALLOC_ALIGN, 0);
                    if size > 0 {
                        // SAFETY: `ptr` is writable for `size` bytes.
                        unsafe { std::ptr::write_bytes(ptr.cast::<u8>(), 0x5a, size) };
                    }
                    // SAFETY: `ptr` came from `mt.alloc_block`.
                    unsafe { mt.free_block(ptr) };
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(mt.live_bytes.load(Ordering::Acquire), 0);
        assert_eq!(mt.live_allocs.load(Ordering::Acquire), 0);
        assert!(mt.peak_bytes.load(Ordering::Acquire) > 0);
    }

    #[test]
    fn zeroed_samples_are_zero_and_fail_without_aborting() {
        assert_eq!(super::zeroed_samples(0), Some(Vec::new()));
        for count in [1, 1000, 1 << 20] {
            let samples = super::zeroed_samples(count).unwrap();
            assert_eq!(samples.len(), count);
            assert!(samples.iter().all(|sample| sample.to_bits() == 0));
        }
        assert_eq!(super::zeroed_samples(usize::MAX), None);
        assert_eq!(super::zeroed_samples(isize::MAX as usize / 4), None);
    }

    #[test]
    fn allocator_cap_exhaustion_reports_allocation_error_without_leaks() {
        struct CapGuard;
        impl Drop for CapGuard {
            fn drop(&mut self) {
                super::TEST_MEMORY_CAP_OVERRIDE.with(|cell| cell.set(None));
            }
        }
        let _guard = CapGuard;

        // 1. Cap too small to even construct `JxlDecoder`: `inspect` returns Allocation.
        super::TEST_MEMORY_CAP_OVERRIDE.with(|cell| cell.set(Some((64, 64))));
        assert_eq!(inspect(SAMPLE, 35).unwrap_err(), Error::Allocation);

        // Reset to inspect normally.
        super::TEST_MEMORY_CAP_OVERRIDE.with(|cell| cell.set(None));
        let multigroup = std::fs::read(format!(
            "{ROOT}tests/fixtures/jxl-deep/d10-2049x40-a0-d1.jxl"
        ))
        .unwrap();
        let info = inspect(&multigroup, 1 << 24).unwrap();

        // 2. Cap large enough for `JxlDecoder` + headers (~64 KiB) but too small
        //    for full frame buffers -> mid-decode OOM returns Error::Allocation
        //    (never Error::Decode) on both single-threaded, multithreaded, and
        //    region-callback paths, with zero leaked allocations.
        super::TEST_MEMORY_CAP_OVERRIDE.with(|cell| cell.set(Some((64 * 1024, 128 * 1024))));
        let mut out = vec![f32::NAN; info.sample_count().unwrap()];
        assert_eq!(
            decode_into_with_threads(&multigroup, &info, &mut out, 1 << 24, 1),
            Err(Error::Allocation)
        );
        assert_eq!(
            decode_into_with_threads(&multigroup, &info, &mut out, 1 << 24, 4),
            Err(Error::Allocation)
        );
        let crop = rect(0, 0, 16, 16);
        let mut crop_out = vec![f32::NAN; info.region_sample_count(crop).unwrap()];
        assert_eq!(
            decode_region_into_with_threads(&multigroup, &info, crop, &mut crop_out, 1 << 24, 4),
            Err(Error::Allocation)
        );

        // 3. Even without any test override, a 1x1 declared image with a
        //    skinny 8x2_000_000 (16 MP <= default 100 MP max_pixels) frame
        //    tries to allocate >96 MiB of 128-byte-aligned rows in
        //    `init_frame_output` and is stopped immediately by the
        //    declared-size-derived codec memory cap (~72 MiB) with
        //    Error::Allocation rather than allocating unbounded memory.
        super::TEST_MEMORY_CAP_OVERRIDE.with(|cell| cell.set(None));
        let skinny_16mp_in_1x1 = build_synthetic_custom_frame_codestream(8, 2_000_000, false, 1);
        let tiny_info = inspect(&skinny_16mp_in_1x1, 100_000_000).unwrap();
        assert_eq!((tiny_info.width, tiny_info.height), (1, 1));
        let mut tiny_out = vec![0f32; tiny_info.sample_count().unwrap()];
        assert_eq!(
            decode_into(&skinny_16mp_in_1x1, &tiny_info, &mut tiny_out, 100_000_000),
            Err(Error::Allocation)
        );
    }

    #[test]
    fn os_oom_inside_memory_manager_reports_allocation_error_without_leaks() {
        struct OomGuard;
        impl Drop for OomGuard {
            fn drop(&mut self) {
                super::TEST_OS_OOM_AFTER.with(|cell| cell.set(None));
            }
        }
        let _guard = OomGuard;

        // 1. OS OOM during `inspect` (both decoder creation and later internal
        //    ICC decompression allocations) must surface as `Error::Allocation`,
        //    never `Error::Decode`.
        let icc_jxl = std::fs::read(format!(
            "{ROOT}tests/fixtures/jxl-color/icc-unrecognized-pq.jxl"
        ))
        .unwrap();
        let mut inspect_oom_hits = 0usize;
        for fail_after in 0..8 {
            super::TEST_OS_OOM_AFTER.with(|cell| cell.set(Some(fail_after)));
            match inspect(&icc_jxl, 1 << 24) {
                Err(Error::Allocation) => inspect_oom_hits += 1,
                Ok(_) => break,
                Err(other) => panic!("inspect fail_after={fail_after} returned {other:?}"),
            }
        }
        assert!(
            inspect_oom_hits >= 2,
            "expected OS OOM to trigger both at decoder creation and mid-inspect"
        );

        // 2. OS OOM mid-decode on a multigroup image (well below the cap) must
        //    roll back reserved bytes cleanly (zero leaks) and report
        //    `Error::Allocation` across 1T, 4T, and region-callback paths.
        let multigroup = std::fs::read(format!(
            "{ROOT}tests/fixtures/jxl-deep/d10-2049x40-a0-d1.jxl"
        ))
        .unwrap();
        let info = inspect(&multigroup, 1 << 24).unwrap();
        let mut out = vec![f32::NAN; info.sample_count().unwrap()];
        for fail_after in [0, 1, 5, 10] {
            super::TEST_OS_OOM_AFTER.with(|cell| cell.set(Some(fail_after)));
            assert_eq!(
                decode_into_with_threads(&multigroup, &info, &mut out, 1 << 24, 1),
                Err(Error::Allocation),
                "1T decode fail_after={fail_after}"
            );
            super::TEST_OS_OOM_AFTER.with(|cell| cell.set(Some(fail_after)));
            assert_eq!(
                decode_into_with_threads(&multigroup, &info, &mut out, 1 << 24, 4),
                Err(Error::Allocation),
                "4T decode fail_after={fail_after}"
            );
        }
        let crop = rect(0, 0, 16, 16);
        let mut crop_out = vec![f32::NAN; info.region_sample_count(crop).unwrap()];
        for fail_after in [0, 5, 10] {
            super::TEST_OS_OOM_AFTER.with(|cell| cell.set(Some(fail_after)));
            assert_eq!(
                decode_region_into_with_threads(
                    &multigroup,
                    &info,
                    crop,
                    &mut crop_out,
                    1 << 24,
                    4
                ),
                Err(Error::Allocation),
                "4T region decode fail_after={fail_after}"
            );
        }
    }

    #[test]
    fn all_supported_repository_jxl_fixtures_decode_under_limits_without_false_positives() {
        fn collect_jxl(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    // Hostile fixtures intentionally test malformed inputs.
                    if path.file_name().is_some_and(|n| n == "hostile") {
                        continue;
                    }
                    collect_jxl(&path, out);
                } else if path.extension().is_some_and(|ext| ext == "jxl") {
                    out.push(path);
                }
            }
        }

        let mut paths = Vec::new();
        collect_jxl(
            std::path::Path::new(&format!("{ROOT}tests/fixtures")),
            &mut paths,
        );
        collect_jxl(
            std::path::Path::new(&format!("{ROOT}codecs/libjxl-rs/tests/data")),
            &mut paths,
        );
        paths.sort();
        assert!(
            paths.len() > 100,
            "expected > 100 JXL fixtures across repository, found {}",
            paths.len()
        );

        let mut decoded = 0usize;
        for path in paths {
            let bytes = std::fs::read(&path).unwrap();
            let info = match inspect(&bytes, 1 << 24) {
                Ok(info) => info,
                Err(Error::Animation | Error::Unsupported | Error::Decode) => continue,
                Err(other) => panic!("unexpected inspect error for {}: {other:?}", path.display()),
            };
            let mut out = vec![0f32; info.sample_count().unwrap()];
            decode_into_with_threads(&bytes, &info, &mut out, 1 << 24, 1)
                .unwrap_or_else(|err| panic!("1T decode failed for {}: {err:?}", path.display()));
            assert!(
                out.iter().all(|s| s.is_finite()),
                "non-finite sample in {}",
                path.display()
            );
            decoded += 1;
        }
        assert!(
            decoded > 50,
            "expected > 50 accepted JXL fixtures to decode cleanly, got {decoded}"
        );
    }

    #[test]
    fn hostile_jxl_regression_fixtures_match_builders() {
        use jxl::jxl::codestream_header::JxlOrientation;

        let tiny = encode_test_jxl(1, 1, JxlOrientation::IDENTITY, true, None);
        let fixtures: [(&str, Vec<u8>); 4] = [
            (
                "jxl-oversized-regular-frame.jxl",
                build_synthetic_custom_frame_codestream(30_000, 30_000, false, 8),
            ),
            (
                "jxl-oversized-reference-frame.jxl",
                build_synthetic_custom_frame_codestream(30_000, 30_000, true, 8),
            ),
            (
                "jxl-zero-duration-layer-flood.jxl",
                repeat_zero_duration_layers(&tiny, super::MAX_STILL_FRAMES),
            ),
            (
                "jxl-skinny-allocator-cap.jxl",
                build_synthetic_custom_frame_codestream(8, 2_000_000, false, 1),
            ),
        ];
        for (name, bytes) in fixtures {
            let path = format!("{ROOT}tests/fixtures/hostile/{name}");
            let on_disk = std::fs::read(&path).unwrap();
            assert_eq!(on_disk, bytes, "{name}");
        }
    }

    #[test]
    fn decompress_brob_payload_handles_valid_growth_cap_and_invalid_inputs() {
        use super::{LAST_PEAK_CODEC_BYTES, TEST_OS_OOM_AFTER, decompress_brob_payload};
        use jxl::brotli::enc::{
            BrotliEncoderMode, brotli_compress_box, brotli_encoder_compress,
            brotli_encoder_max_compressed_size,
        };

        // Small payload.
        let small = b"<x:xmpmeta>hello focus</x:xmpmeta>";
        let small_compressed = brotli_compress_box(5, small).unwrap();
        assert_eq!(
            decompress_brob_payload(&small_compressed, 1024)
                .unwrap()
                .as_deref(),
            Some(small.as_slice())
        );
        // `max_bytes < 4096` must not panic and must enforce exact bounds.
        assert_eq!(
            decompress_brob_payload(&small_compressed, small.len())
                .unwrap()
                .as_deref(),
            Some(small.as_slice())
        );
        assert_eq!(
            decompress_brob_payload(&small_compressed, small.len() - 1),
            Ok(None)
        );

        // Trailing garbage bytes after Brotli EOS are ignored, matching
        // RFC 7932 stream termination.
        let mut with_trailing = small_compressed.clone();
        with_trailing.extend_from_slice(b"trailing garbage bytes");
        assert_eq!(
            decompress_brob_payload(&with_trailing, 1024)
                .unwrap()
                .as_deref(),
            Some(small.as_slice())
        );

        // Truncated Brotli stream returns Ok(None) (not an allocation error).
        assert_eq!(
            decompress_brob_payload(&small_compressed[..small_compressed.len() - 1], 1024),
            Ok(None)
        );

        // Payload larger than the initial 4096-byte buffer to exercise streaming growth.
        let large: Vec<u8> = b"<x:xmpmeta>"
            .iter()
            .copied()
            .cycle()
            .take(12_000)
            .collect();
        let large_compressed = brotli_compress_box(5, &large).unwrap();
        assert!(large_compressed.len() * 4 < large.len());
        assert_eq!(
            decompress_brob_payload(&large_compressed, 64 * 1024)
                .unwrap()
                .as_deref(),
            Some(large.as_slice())
        );
        assert_eq!(
            decompress_brob_payload(&large_compressed, 8 * 1024),
            Ok(None)
        );

        // Large-window (WBITS=24, 16 MiB window) stream with small output
        // succeeds under canny ringbuffer sizing without allocating 16 MiB.
        let mut w24_buf = vec![0u8; brotli_encoder_max_compressed_size(small.len()).max(64)];
        let w24_len =
            brotli_encoder_compress(5, 24, BrotliEncoderMode::Generic, small, &mut w24_buf)
                .expect("WBITS=24 compress");
        let w24_compressed = &w24_buf[..w24_len];
        assert_eq!(
            decompress_brob_payload(w24_compressed, 1024)
                .unwrap()
                .as_deref(),
            Some(small.as_slice())
        );
        let w24_peak = LAST_PEAK_CODEC_BYTES.with(std::cell::Cell::get);
        assert!(
            w24_peak < 512 * 1024,
            "WBITS=24 small-output stream should stay well below 512 KiB internal peak, got {w24_peak}"
        );

        // Hostile WBITS=24 stream declaring an 8 MiB meta-block hits the
        // internal CappedMemoryManager limit and returns Err(Error::Allocation)
        // instead of allocating 8 MiB or silently returning Ok(None).
        // Header bits (LSB-first, RFC 7932 Section 9.1–9.2):
        //   WBITS=24: 4 bits `0b1111` (bit 0 = 1, bits 1..3 = 111 -> 17 + 7 = 24)
        //   ISLAST=0 (1 bit): 0
        //   MNIBBLES=2 (2 bits `10` -> 6 nibbles = 24 bits for MLEN-1)
        //   MLEN-1 = 0x7F_FFFF (8 MiB - 1, 24 bits)
        //   ISUNCOMPRESSED=1 (1 bit)
        let header_bits: u32 = 0b1111_u32 | (0b10_u32 << 5) | (0x7F_FFFF_u32 << 7) | (1_u32 << 31);
        let hostile_w24 = header_bits.to_le_bytes().to_vec();
        assert_eq!(
            decompress_brob_payload(&hostile_w24, 64 * 1024),
            Err(Error::Allocation)
        );

        // Simulated OS OOM propagates Err(Error::Allocation) rather than Ok(None) (ADR-0042 D3).
        TEST_OS_OOM_AFTER.with(|cell| cell.set(Some(0)));
        assert_eq!(
            decompress_brob_payload(&small_compressed, 1024),
            Err(Error::Allocation)
        );
        TEST_OS_OOM_AFTER.with(|cell| cell.set(Some(1)));
        assert_eq!(
            decompress_brob_payload(&small_compressed, 1024),
            Err(Error::Allocation)
        );
        TEST_OS_OOM_AFTER.with(|cell| cell.set(None));

        // Empty / zero cap / corrupt streams return Ok(None).
        assert_eq!(decompress_brob_payload(b"", 1024), Ok(None));
        assert_eq!(decompress_brob_payload(&small_compressed, 0), Ok(None));
        assert_eq!(
            decompress_brob_payload(&[0xff, 0xff, 0xff, 0xff], 1024),
            Ok(None)
        );
    }

    #[test]
    fn inspect_reports_codestream_orientation_and_upright_dimensions_for_non_square_jxl() {
        use jxl::jxl::codestream_header::JxlOrientation;

        for orientation in [
            JxlOrientation::IDENTITY,
            JxlOrientation::FLIP_HORIZONTAL,
            JxlOrientation::ROTATE_180,
            JxlOrientation::FLIP_VERTICAL,
            JxlOrientation::TRANSPOSE,
            JxlOrientation::ROTATE_90_CW,
            JxlOrientation::ANTI_TRANSPOSE,
            JxlOrientation::ROTATE_90_CCW,
        ] {
            let bytes = encode_test_jxl(24, 16, orientation, true, None);
            let info = inspect(&bytes, 1 << 20).unwrap();
            assert_eq!(u32::from(info.codestream_orientation), orientation.0);
            let expected_dims = if orientation.0 >= JxlOrientation::TRANSPOSE.0 {
                (16, 24)
            } else {
                (24, 16)
            };
            assert_eq!((info.width, info.height), expected_dims);
            let mut out = vec![0.0_f32; info.sample_count().unwrap()];
            decode_into(&bytes, &info, &mut out, 1 << 20).unwrap();
        }
    }
}
