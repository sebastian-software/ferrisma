//! Unenforced codec-internal memory estimation (ADR-0004, issue #48).
//!
//! Ferrisma strictly budgets engine-managed buffers (`peak_managed_bytes`)
//! against [`TransformOptions::max_managed_bytes`](crate::pipeline::TransformOptions::max_managed_bytes).
//! Allocations inside codec libraries (JPEG, WebP, PNG, JPEG XL, AVIF) happen
//! outside direct engine ownership. This module produces deterministic,
//! documented estimates of those codec-internal allocations from geometry,
//! bit depth, layout, thread count, and codec mode, without ever claiming an
//! estimate is an enforced hard cap or exact process RSS.
//!
//! Estimation logic lives here rather than inside `src/codecs/avif.rs` or the
//! other codec adapters so reporting remains uniform across formats and
//! independent of adapter internals.

use std::fmt;

use crate::decoder::{ChannelLayout, DecodeAccess};
use crate::geometry::Size;
use crate::pipeline::{
    AvifDecoder, ChromaSubsampling, ImageFormat, JpegOptions, JpegScanMode, JpegXlOptions,
    OutputSettings, PngCompression, PngOptions, WebpOptions,
};

/// Unenforced estimate of internal memory allocated inside a decoder or encoder
/// outside Ferrisma's directly budgeted pixel buffers (ADR-0004, issue #48).
///
/// Engine-managed allocations (reported in
/// [`ProcessingReport::peak_managed_bytes`](crate::pipeline::ProcessingReport::peak_managed_bytes))
/// are reserved up front against
/// [`TransformOptions::max_managed_bytes`](crate::pipeline::TransformOptions::max_managed_bytes)
/// and released via RAII. By contrast, codec-internal allocations occur inside
/// the codec library itself:
///
/// - [`Self::Estimated`] reports a deterministic, documented order-of-magnitude
///   estimate derived from dimensions, bit depth, layout, thread count, and
///   codec mode. It is **never** an enforced hard cap or exact allocator/RSS
///   accounting.
/// - [`Self::Opaque`] explicitly states that Ferrisma cannot estimate internal
///   allocations for the active codec or external
///   [`EncoderBackend`](crate::pipeline::EncoderBackend).
///
/// ```
/// use ferrisma::pipeline::CodecMemoryEstimate;
///
/// let est = CodecMemoryEstimate::Estimated {
///     bytes: 65_536,
///     basis: "jpeg-baseline-imcu-strip",
/// };
/// assert_eq!(est.estimated_bytes(), Some(65_536));
/// assert_eq!(est.basis(), Some("jpeg-baseline-imcu-strip"));
/// assert!(!est.is_opaque());
///
/// let opaque = CodecMemoryEstimate::Opaque {
///     note: "external-encoder-backend",
/// };
/// assert_eq!(opaque.estimated_bytes(), None);
/// assert_eq!(opaque.note(), Some("external-encoder-backend"));
/// assert!(opaque.is_opaque());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CodecMemoryEstimate {
    /// Deterministic, unenforced estimate of codec-internal working memory in
    /// bytes, paired with a short identifier naming the model basis.
    ///
    /// For decoders and every encoder but JPEG XL, this models codec-internal
    /// working memory beyond the engine-managed frame buffers already counted
    /// in [`ProcessingReport::peak_managed_bytes`](crate::pipeline::ProcessingReport::peak_managed_bytes).
    /// For the built-in JPEG XL encoder, this reports the measured
    /// codec-internal working-set model (which `JxlSink` also pre-reserves
    /// against the managed budget on macOS `AArch64` measurements, while
    /// libjxl's own heap allocations remain outside an allocator hard cap).
    Estimated {
        /// Estimated codec-internal working memory in bytes.
        bytes: usize,
        /// Short, lowercase hyphenated identifier naming what the estimate
        /// models (for example `"jpeg-baseline-imcu-strip"` or
        /// `"avif-dav1d-frame-buffers"`).
        basis: &'static str,
    },
    /// Codec-internal allocations are not modeled (for example, an external
    /// [`EncoderBackend`](crate::pipeline::EncoderBackend)).
    Opaque {
        /// Short, lowercase hyphenated explanation of why no byte estimate is
        /// reported.
        note: &'static str,
    },
}

impl CodecMemoryEstimate {
    /// Estimated codec-internal bytes when [`Self::Estimated`], or `None` when
    /// [`Self::Opaque`].
    #[must_use]
    pub fn estimated_bytes(&self) -> Option<usize> {
        match *self {
            Self::Estimated { bytes, .. } => Some(bytes),
            Self::Opaque { .. } => None,
        }
    }

    /// True when no byte estimate is available ([`Self::Opaque`]).
    #[must_use]
    pub fn is_opaque(&self) -> bool {
        matches!(self, Self::Opaque { .. })
    }

    /// Model basis identifier when [`Self::Estimated`], or `None` when
    /// [`Self::Opaque`].
    #[must_use]
    pub fn basis(&self) -> Option<&'static str> {
        match *self {
            Self::Estimated { basis, .. } => Some(basis),
            Self::Opaque { .. } => None,
        }
    }

    /// Explanation token when [`Self::Opaque`], or `None` when
    /// [`Self::Estimated`].
    #[must_use]
    pub fn note(&self) -> Option<&'static str> {
        match *self {
            Self::Estimated { .. } => None,
            Self::Opaque { note } => Some(note),
        }
    }
}

impl fmt::Display for CodecMemoryEstimate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Estimated { bytes, basis } => {
                write!(formatter, "~{bytes} bytes ({basis}, unenforced estimate)")
            }
            Self::Opaque { note } => write!(formatter, "opaque ({note})"),
        }
    }
}

/// Inputs describing one decode for codec-internal memory estimation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DecoderMemoryContext {
    pub(crate) format: ImageFormat,
    pub(crate) avif_decoder: AvifDecoder,
    /// Full frame dimensions in the codec's own decode grid (stored pre-orientation
    /// dimensions for JPEG/WebP/PNG/AVIF; upright dimensions for JPEG XL; half-scale
    /// dimensions when JPEG half-scale IDCT is active).
    pub(crate) stored_size: Size,
    /// Emitted channel layout before pipeline gray-to-RGB expansion.
    pub(crate) layout: ChannelLayout,
    /// Significant bits per sample of the decoded input.
    pub(crate) depth: u8,
    /// Codec access mode (`CodecRegionRequest` vs `FullFrameFallback`; for WebP
    /// this distinguishes lossy VP8 from lossless VP8L).
    pub(crate) access: DecodeAccess,
    /// Decode thread allowance passed to the codec adapter.
    pub(crate) decode_threads: usize,
    /// True only for progressive JPEG streams, which retain full-frame DCT
    /// coefficient arrays inside libjpeg.
    pub(crate) jpeg_progressive: bool,
}

/// Inputs describing one encode for codec-internal memory estimation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EncoderMemoryContext<'a> {
    pub(crate) output: &'a OutputSettings,
    /// Name of the active encoder backend (`"libavif/aom"`, `"libwebp"`,
    /// `"libjxl"`, or an external backend's name).
    pub(crate) encoder_backend: &'static str,
    /// True when the built-in sink or built-in `LibavifBackend` ran; false for
    /// caller-supplied external `EncoderBackend` implementations.
    pub(crate) is_builtin: bool,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Whether an alpha channel was encoded.
    pub(crate) has_alpha: bool,
    /// Resolved output bits per sample.
    pub(crate) depth: u8,
    /// Resolved encoder thread count.
    pub(crate) encoder_threads: usize,
    /// Measured codec-internal working bytes for built-in JPEG XL (computed by
    /// `JxlSink` from its `PeakModel` plus the scratch of parallel workers).
    pub(crate) jxl_codec_internal_bytes: Option<usize>,
}

fn sat_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn sat_pixels(width: u32, height: u32) -> usize {
    sat_usize(width).saturating_mul(sat_usize(height))
}

fn round_up_16(value: u32) -> usize {
    sat_usize(value).div_ceil(16).saturating_mul(16)
}

/// Estimate codec-internal decoder working memory from header geometry, layout,
/// bit depth, thread allowance, and codec mode.
///
/// The result is deterministic and never enforced as a hard cap.
#[must_use]
pub(crate) fn estimate_decoder_internal_memory(ctx: DecoderMemoryContext) -> CodecMemoryEstimate {
    match ctx.format {
        ImageFormat::Jpeg => estimate_jpeg_decoder(ctx),
        ImageFormat::WebP => estimate_webp_decoder(ctx),
        ImageFormat::Png => estimate_png_decoder(ctx),
        ImageFormat::JpegXl => estimate_jxl_decoder(ctx),
        ImageFormat::Avif => estimate_avif_decoder(ctx),
    }
}

/// Estimate codec-internal encoder working memory beyond engine-managed pixel
/// frames (or the measured codec-internal model for built-in JPEG XL).
///
/// External backends return [`CodecMemoryEstimate::Opaque`] because Ferrisma
/// cannot inspect their internal allocations.
#[must_use]
pub(crate) fn estimate_encoder_internal_memory(
    ctx: EncoderMemoryContext<'_>,
) -> CodecMemoryEstimate {
    let is_builtin_avif =
        matches!(ctx.output, OutputSettings::Avif(_)) && ctx.encoder_backend == "libavif/aom";
    if !ctx.is_builtin && !is_builtin_avif {
        return CodecMemoryEstimate::Opaque {
            note: "external-encoder-backend",
        };
    }
    match ctx.output {
        OutputSettings::Avif(avif) => estimate_avif_encoder(ctx, avif.chroma()),
        OutputSettings::WebP(webp) => estimate_webp_encoder(ctx, webp),
        OutputSettings::Png(png) => estimate_png_encoder(ctx, png),
        OutputSettings::Jpeg(jpeg) => estimate_jpeg_encoder(ctx, jpeg),
        OutputSettings::JpegXl(jpeg_xl) => estimate_jxl_encoder(ctx, jpeg_xl),
    }
}

fn estimate_jpeg_decoder(ctx: DecoderMemoryContext) -> CodecMemoryEstimate {
    // Fixed libjpeg-turbo Huffman, quantization, and color-conversion tables.
    const FIXED_TABLES: usize = 64 * 1024;
    let components = usize::from(ctx.layout.channels()).max(1);
    let padded_w = round_up_16(ctx.stored_size.width);
    // One 16-row iMCU strip of sample buffers (+2 upsampling context rows = 18)
    // plus one iMCU row of i16 (2-byte) DCT coefficients (16 * 2 = 32) => 50 B/col/component.
    let strip_bytes = padded_w.saturating_mul(components).saturating_mul(50);

    if ctx.jpeg_progressive {
        // Progressive JPEG allocates full-frame virtual DCT block arrays
        // (`jvirt_barray_control`) holding 16-bit quantized coefficients for
        // every 8x8 block across the entire stored frame. Because the safe
        // header does not expose chroma subsampling factors, this uses the
        // conservative full-resolution component envelope.
        let padded_h = round_up_16(ctx.stored_size.height);
        let coeff_frame = padded_w
            .saturating_mul(padded_h)
            .saturating_mul(components)
            .saturating_mul(2);
        let bytes = FIXED_TABLES
            .saturating_add(strip_bytes)
            .saturating_add(coeff_frame);
        CodecMemoryEstimate::Estimated {
            bytes,
            basis: "jpeg-progressive-coeff-frame",
        }
    } else {
        let bytes = FIXED_TABLES.saturating_add(strip_bytes);
        CodecMemoryEstimate::Estimated {
            bytes,
            basis: "jpeg-baseline-imcu-strip",
        }
    }
}

fn estimate_webp_decoder(ctx: DecoderMemoryContext) -> CodecMemoryEstimate {
    let has_alpha = matches!(ctx.layout, ChannelLayout::Rgba | ChannelLayout::GrayAlpha);
    if ctx.access == DecodeAccess::CodecRegionRequest {
        // Lossy VP8 decodes macroblock rows (16 luma rows + chroma + loop-filter
        // border context) across the full image width; with `use_threads` and
        // width >= 512, libwebp double-buffers the filter worker strip.
        const FIXED_VP8_STATE: usize = 64 * 1024;
        const ALPH_SCRATCH: usize = 64 * 1024;
        let mb_w = round_up_16(ctx.stored_size.width);
        let worker_strips = if ctx.decode_threads > 1 && ctx.stored_size.width >= 512 {
            2
        } else {
            1
        };
        let strip_bytes = mb_w.saturating_mul(64).saturating_mul(worker_strips);
        let base = FIXED_VP8_STATE.saturating_add(strip_bytes);
        if has_alpha {
            // Lossy WebP with an ALPH chunk decompresses the full alpha plane
            // inside libwebp alongside VP8 decoding.
            let alpha_plane = sat_pixels(ctx.stored_size.width, ctx.stored_size.height);
            CodecMemoryEstimate::Estimated {
                bytes: base
                    .saturating_add(alpha_plane)
                    .saturating_add(ALPH_SCRATCH),
                basis: "webp-lossy-vp8-strip-with-alpha",
            }
        } else {
            CodecMemoryEstimate::Estimated {
                bytes: base,
                basis: "webp-lossy-vp8-strip",
            }
        }
    } else {
        // Lossless VP8L reconstructs full-frame ARGB working buffers, spatial
        // predictor / color-transform scratch, and Huffman / color-cache tables,
        // unbounded by the requested crop.
        const FIXED_VP8L_TABLES: usize = 256 * 1024;
        let pixels = sat_pixels(ctx.stored_size.width, ctx.stored_size.height);
        // Full-frame ARGB working buffer (4 B/px) + transform/cache scratch (~1 B/px).
        let bytes = FIXED_VP8L_TABLES.saturating_add(pixels.saturating_mul(5));
        CodecMemoryEstimate::Estimated {
            bytes,
            basis: "webp-lossless-vp8l-frame",
        }
    }
}

fn estimate_jxl_decoder(ctx: DecoderMemoryContext) -> CodecMemoryEstimate {
    // libjxl reconstructs the full frame for every crop (ADR-0032): internal
    // full-frame f32/i32 color + alpha planes, per-thread 256x256 group
    // working sets (VarDCT/Modular render pipeline), and fixed decoder tables.
    const FIXED_TABLES: usize = 1024 * 1024;
    const GROUP_DIM: u32 = 256;
    const GROUP_PIXELS: usize = 256 * 256;

    let pixels = sat_pixels(ctx.stored_size.width, ctx.stored_size.height);
    let channels = usize::from(ctx.layout.channels()).max(1);
    let full_frame_planes = pixels.saturating_mul(channels).saturating_mul(4);

    let groups_x = sat_usize(ctx.stored_size.width.div_ceil(GROUP_DIM)).max(1);
    let groups_y = sat_usize(ctx.stored_size.height.div_ceil(GROUP_DIM)).max(1);
    let total_groups = groups_x.saturating_mul(groups_y).max(1);
    let active_threads = ctx.decode_threads.clamp(1, total_groups);
    let group_pixels = pixels.min(GROUP_PIXELS);
    let group_scratch = active_threads
        .saturating_mul(group_pixels)
        .saturating_mul(channels)
        .saturating_mul(4);

    let bytes = FIXED_TABLES
        .saturating_add(full_frame_planes)
        .saturating_add(group_scratch);
    CodecMemoryEstimate::Estimated {
        bytes,
        basis: "jxl-full-frame-decode",
    }
}

fn estimate_avif_decoder(ctx: DecoderMemoryContext) -> CodecMemoryEstimate {
    // Full-frame AV1 decode (ADR-0031). Grounded in the 2026-12-02 AVIF input
    // memory measurements (`docs/benchmarks/avif-input-memory-2026-12-02.md`)
    // and the 2026-11-12 libaom mode-info analysis.
    let pixels = sat_pixels(ctx.stored_size.width, ctx.stored_size.height);
    let sample_bytes: usize = if ctx.depth > 8 { 2 } else { 1 };
    let monochrome = matches!(ctx.layout, ChannelLayout::Gray | ChannelLayout::GrayAlpha);
    let has_alpha = matches!(ctx.layout, ChannelLayout::Rgba | ChannelLayout::GrayAlpha);
    // Conservative 4:4:4 envelope for color (3 planes) since chroma subsampling
    // is not carried on `DecoderInfo`; exact 1 plane for monochrome.
    let yuv_planes: usize = if monochrome { 1 } else { 3 };
    let alpha_planes = usize::from(has_alpha);
    let decoded_planes = pixels
        .saturating_mul(yuv_planes + alpha_planes)
        .saturating_mul(sample_bytes);

    match ctx.avif_decoder {
        AvifDecoder::Dav1d => {
            const FIXED_DAV1D_STATE: usize = 2 * 1024 * 1024;
            const PER_THREAD_SCRATCH: usize = 2 * 1024 * 1024;
            let threads = ctx.decode_threads.clamp(1, 16);
            let bytes = FIXED_DAV1D_STATE
                .saturating_add(decoded_planes)
                .saturating_add(threads.saturating_mul(PER_THREAD_SCRATCH));
            CodecMemoryEstimate::Estimated {
                bytes,
                basis: "avif-dav1d-frame-buffers",
            }
        }
        AvifDecoder::Libaom => {
            // libaom allocates a 4x4 mode-info grid (~12 B/px per AV1 stream;
            // ~271 MiB at 24 MP) in addition to decoded YUV(A) planes, and
            // runs single-threaded in Ferrisma's AVIF reader.
            const FIXED_AOM_STATE: usize = 8 * 1024 * 1024;
            let streams = 1 + alpha_planes;
            let mode_info_grid = pixels.saturating_mul(12).saturating_mul(streams);
            let bytes = FIXED_AOM_STATE
                .saturating_add(decoded_planes)
                .saturating_add(mode_info_grid);
            CodecMemoryEstimate::Estimated {
                bytes,
                basis: "avif-libaom-frame-and-mi-grid",
            }
        }
    }
}

fn estimate_avif_encoder(
    ctx: EncoderMemoryContext<'_>,
    chroma: ChromaSubsampling,
) -> CodecMemoryEstimate {
    // libaom still-image encode state beyond `required_frame_bytes` (the RGB
    // conversion strip + YUV(A) planes already counted in `peak_managed_bytes`).
    // Grounded in `docs/benchmarks/v1.0-jxl-encoder-memory-2026-11-16.md`:
    // reconstructed + padded reference frames, 4x4 mode-info / RD partition
    // state (~16 B/px), CDEF/loop-filter/restoration buffers, optional second
    // monochrome AV1 encoder instance for alpha, and per-thread tile scratch.
    const FIXED_AOM_ENCODE: usize = 16 * 1024 * 1024;
    const EXTRA_THREAD_SCRATCH: usize = 4 * 1024 * 1024;

    let pixels = sat_pixels(ctx.width, ctx.height);
    let sample_bytes: usize = if ctx.depth > 8 { 2 } else { 1 };
    let chroma_planes_x2: usize = match chroma {
        ChromaSubsampling::Yuv444 => 6,
        ChromaSubsampling::Yuv422 => 4,
        ChromaSubsampling::Yuv420 => 3,
    };
    let yuv_bytes = pixels
        .saturating_mul(chroma_planes_x2)
        .saturating_mul(sample_bytes)
        / 2;
    let color_state = yuv_bytes
        .saturating_mul(2)
        .saturating_add(pixels.saturating_mul(16))
        .saturating_add(pixels.saturating_mul(2).saturating_mul(sample_bytes));
    let alpha_state = if ctx.has_alpha {
        pixels
            .saturating_mul(2)
            .saturating_mul(sample_bytes)
            .saturating_add(pixels.saturating_mul(12))
    } else {
        0
    };
    let thread_scratch = ctx
        .encoder_threads
        .saturating_sub(1)
        .min(16)
        .saturating_mul(EXTRA_THREAD_SCRATCH);
    let bytes = FIXED_AOM_ENCODE
        .saturating_add(color_state)
        .saturating_add(alpha_state)
        .saturating_add(thread_scratch);
    CodecMemoryEstimate::Estimated {
        bytes,
        basis: "avif-libaom-encode-state",
    }
}

fn estimate_webp_encoder(ctx: EncoderMemoryContext<'_>, webp: &WebpOptions) -> CodecMemoryEstimate {
    // libwebp internal working memory beyond the ARGB frame (+ lossy YUV420(A)
    // planes) reserved by `WebpSink`. Grounded in the indicative WebP writer
    // measurements in `docs/benchmarks/v1.0-jxl-encoder-memory-2026-11-16.md`.
    let pixels = sat_pixels(ctx.width, ctx.height);
    match webp {
        WebpOptions::Lossy(lossy) => {
            const FIXED_VP8_ENCODE: usize = 2 * 1024 * 1024;
            const ALPHA_VP8L_FIXED: usize = 4 * 1024 * 1024;
            const THREAD_SCRATCH: usize = 2 * 1024 * 1024;

            let vp8_work = pixels.saturating_mul(8);
            let thread_extra = if ctx.encoder_threads > 1 {
                THREAD_SCRATCH
            } else {
                0
            };
            let base = FIXED_VP8_ENCODE
                .saturating_add(vp8_work)
                .saturating_add(thread_extra);
            if ctx.has_alpha {
                // Lossy WebP compresses alpha losslessly (VP8L); methods 5–6
                // trigger substantially larger lossless cruncher searches.
                let alpha_per_px: usize = if lossy.method() >= 5 { 40 } else { 20 };
                let alpha_work =
                    ALPHA_VP8L_FIXED.saturating_add(pixels.saturating_mul(alpha_per_px));
                CodecMemoryEstimate::Estimated {
                    bytes: base.saturating_add(alpha_work),
                    basis: "webp-lossy-vp8-encode-with-alpha",
                }
            } else {
                CodecMemoryEstimate::Estimated {
                    bytes: base,
                    basis: "webp-lossy-vp8-encode",
                }
            }
        }
        WebpOptions::Lossless(lossless) => {
            const FIXED_VP8L_ENCODE: usize = 4 * 1024 * 1024;
            const THREAD_SCRATCH: usize = 4 * 1024 * 1024;

            let per_px: usize = if lossless.level() >= 7 {
                48
            } else if lossless.level() >= 4 {
                32
            } else {
                16
            };
            let thread_extra = if ctx.encoder_threads > 1 && lossless.level() >= 8 {
                THREAD_SCRATCH
            } else {
                0
            };
            let bytes = FIXED_VP8L_ENCODE
                .saturating_add(pixels.saturating_mul(per_px))
                .saturating_add(thread_extra);
            CodecMemoryEstimate::Estimated {
                bytes,
                basis: "webp-lossless-vp8l-encode",
            }
        }
    }
}

fn estimate_png_decoder(ctx: DecoderMemoryContext) -> CodecMemoryEstimate {
    // zlib-rs sliding window + inflate tables (~96 KiB) plus 2 raw scanline
    // buffers + unpacked row buffer. For Adam7 interlaced PNGs, the full frame
    // buffer is additionally charged to `MemoryBudget` (`peak_managed_bytes`).
    const FIXED_ZLIB_INFLATE: usize = 96 * 1024;
    let channels = usize::from(ctx.layout.channels()).max(1);
    let sample_bytes: usize = if ctx.depth > 8 { 2 } else { 1 };
    let row_bytes = sat_usize(ctx.stored_size.width)
        .saturating_mul(channels)
        .saturating_mul(sample_bytes);
    let bytes = FIXED_ZLIB_INFLATE.saturating_add(row_bytes.saturating_mul(3));
    let basis = if ctx.access == DecodeAccess::FullFrameFallback {
        "png-adam7-inflate-state"
    } else {
        "png-streaming-scanlines"
    };
    CodecMemoryEstimate::Estimated { bytes, basis }
}

fn estimate_png_encoder(ctx: EncoderMemoryContext<'_>, png: &PngOptions) -> CodecMemoryEstimate {
    // Streaming row-by-row encoder: 4 scanline buffers (prev, cur, filtered,
    // adaptive scratch) + 32 KiB IDAT staging + deflate state (~64 KiB for
    // fdeflate, ~288 KiB for zlib-rs hash/window tables).
    let channels: usize = if ctx.has_alpha { 4 } else { 3 };
    let sample_bytes: usize = if ctx.depth > 8 { 2 } else { 1 };
    let row_bytes = sat_usize(ctx.width)
        .saturating_mul(channels)
        .saturating_mul(sample_bytes);
    let (fixed, basis): (usize, &'static str) = match png.compression() {
        PngCompression::Fastest => (128 * 1024, "png-fdeflate-streaming"),
        _ => (384 * 1024, "png-zlib-streaming"),
    };
    let bytes = fixed.saturating_add(row_bytes.saturating_mul(4));
    CodecMemoryEstimate::Estimated { bytes, basis }
}

/// Exact upfront [`MemoryBudget`](crate::memory::MemoryBudget) reservation
/// `(quantized_block_bytes, block_plus_strip_bytes)` used by `JpegSink` and
/// `Recipe`'s shared-frame planner so admission and allocation always agree.
pub(crate) fn jpeg_sink_reservation_bytes(
    size: Size,
    chroma: ChromaSubsampling,
) -> Result<(usize, usize), crate::error::Error> {
    if size.width == 0
        || size.height == 0
        || size.width > u32::from(u16::MAX)
        || size.height > u32::from(u16::MAX)
    {
        return Err(crate::error::Error::GeometryOverflow);
    }
    let (h_y, v_y): (usize, usize) = match chroma {
        ChromaSubsampling::Yuv420 => (2, 2),
        ChromaSubsampling::Yuv422 => (2, 1),
        ChromaSubsampling::Yuv444 => (1, 1),
    };
    let mcu_w = h_y * 8;
    let mcu_h = v_y * 8;
    let w = usize::try_from(size.width).map_err(|_| crate::error::Error::GeometryOverflow)?;
    let h = usize::try_from(size.height).map_err(|_| crate::error::Error::GeometryOverflow)?;
    let mcu_cols = w.div_ceil(mcu_w);
    let mcu_rows = h.div_ceil(mcu_h);
    let y_blocks = mcu_cols
        .checked_mul(h_y)
        .and_then(|n| n.checked_mul(mcu_rows))
        .and_then(|n| n.checked_mul(v_y))
        .ok_or(crate::error::Error::GeometryOverflow)?;
    let c_blocks = mcu_cols
        .checked_mul(mcu_rows)
        .and_then(|n| n.checked_mul(2))
        .ok_or(crate::error::Error::GeometryOverflow)?;
    let block_bytes = y_blocks
        .checked_add(c_blocks)
        .and_then(|n| n.checked_mul(std::mem::size_of::<[i16; 64]>()))
        .ok_or(crate::error::Error::GeometryOverflow)?;
    let padded_width = mcu_cols
        .checked_mul(mcu_w)
        .ok_or(crate::error::Error::GeometryOverflow)?;
    let strip_bytes = padded_width
        .checked_mul(mcu_h)
        .and_then(|n| n.checked_mul(3))
        .ok_or(crate::error::Error::GeometryOverflow)?;
    let total = block_bytes
        .checked_add(strip_bytes)
        .ok_or(crate::error::Error::GeometryOverflow)?;
    Ok((block_bytes, total))
}

fn estimate_jpeg_encoder(ctx: EncoderMemoryContext<'_>, jpeg: &JpegOptions) -> CodecMemoryEstimate {
    // Quantized DCT block planes and MCU strip scratch are reserved upfront in
    // `MemoryBudget` (`encoder_output_frame_bytes`); codec-internal working
    // memory beyond that reservation consists only of Huffman frequency/code
    // tables (~16 KiB) plus progressive EOB correction bit scratch.
    const FIXED_HUFFMAN: usize = 16 * 1024;
    let extra = match jpeg.scan_mode() {
        JpegScanMode::Baseline => 0,
        JpegScanMode::Progressive => sat_pixels(ctx.width, ctx.height) / 32,
    };
    let basis = match jpeg.scan_mode() {
        JpegScanMode::Baseline => "jpeg-2pass-baseline-tables",
        JpegScanMode::Progressive => "jpeg-2pass-progressive-tables",
    };
    CodecMemoryEstimate::Estimated {
        bytes: FIXED_HUFFMAN.saturating_add(extra),
        basis,
    }
}

fn estimate_jxl_encoder(
    ctx: EncoderMemoryContext<'_>,
    jpeg_xl: &JpegXlOptions,
) -> CodecMemoryEstimate {
    let basis = match jpeg_xl {
        JpegXlOptions::Lossless(_) => "jxl-lossless-modular-measured-model",
        JpegXlOptions::Lossy(_) => "jxl-lossy-vardct-measured-model",
    };
    if let Some(bytes) = ctx.jxl_codec_internal_bytes {
        return CodecMemoryEstimate::Estimated { bytes, basis };
    }
    CodecMemoryEstimate::Opaque {
        note: "jxl-encoder-model-unavailable",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{AvifOptions, JpegXlLossless, JpegXlLossy, WebpLossless, WebpLossy};

    fn size(w: u32, h: u32) -> Size {
        Size::new(w, h).unwrap()
    }

    #[test]
    fn jpeg_baseline_scales_with_width_and_progressive_scales_with_area() {
        let base_short = estimate_decoder_internal_memory(DecoderMemoryContext {
            format: ImageFormat::Jpeg,
            avif_decoder: AvifDecoder::Dav1d,
            stored_size: size(1024, 64),
            layout: ChannelLayout::Rgb,
            depth: 8,
            access: DecodeAccess::CodecRegionRequest,
            decode_threads: 1,
            jpeg_progressive: false,
        });
        let base_tall = estimate_decoder_internal_memory(DecoderMemoryContext {
            format: ImageFormat::Jpeg,
            avif_decoder: AvifDecoder::Dav1d,
            stored_size: size(1024, 4096),
            layout: ChannelLayout::Rgb,
            depth: 8,
            access: DecodeAccess::CodecRegionRequest,
            decode_threads: 1,
            jpeg_progressive: false,
        });
        let prog_tall = estimate_decoder_internal_memory(DecoderMemoryContext {
            format: ImageFormat::Jpeg,
            avif_decoder: AvifDecoder::Dav1d,
            stored_size: size(1024, 4096),
            layout: ChannelLayout::Rgb,
            depth: 8,
            access: DecodeAccess::CodecRegionRequest,
            decode_threads: 1,
            jpeg_progressive: true,
        });
        assert_eq!(base_short.basis(), Some("jpeg-baseline-imcu-strip"));
        assert_eq!(base_short, base_tall);
        assert_eq!(prog_tall.basis(), Some("jpeg-progressive-coeff-frame"));
        assert!(prog_tall.estimated_bytes().unwrap() > base_tall.estimated_bytes().unwrap());
    }

    #[test]
    fn webp_decoder_distinguishes_lossy_strip_alpha_and_lossless_full_frame() {
        let lossy_rgb = estimate_decoder_internal_memory(DecoderMemoryContext {
            format: ImageFormat::WebP,
            avif_decoder: AvifDecoder::Dav1d,
            stored_size: size(1000, 1000),
            layout: ChannelLayout::Rgb,
            depth: 8,
            access: DecodeAccess::CodecRegionRequest,
            decode_threads: 1,
            jpeg_progressive: false,
        });
        let lossy_rgba = estimate_decoder_internal_memory(DecoderMemoryContext {
            format: ImageFormat::WebP,
            avif_decoder: AvifDecoder::Dav1d,
            stored_size: size(1000, 1000),
            layout: ChannelLayout::Rgba,
            depth: 8,
            access: DecodeAccess::CodecRegionRequest,
            decode_threads: 1,
            jpeg_progressive: false,
        });
        let lossless = estimate_decoder_internal_memory(DecoderMemoryContext {
            format: ImageFormat::WebP,
            avif_decoder: AvifDecoder::Dav1d,
            stored_size: size(1000, 1000),
            layout: ChannelLayout::Rgb,
            depth: 8,
            access: DecodeAccess::FullFrameFallback,
            decode_threads: 1,
            jpeg_progressive: false,
        });
        assert_eq!(lossy_rgb.basis(), Some("webp-lossy-vp8-strip"));
        assert_eq!(lossy_rgba.basis(), Some("webp-lossy-vp8-strip-with-alpha"));
        assert_eq!(lossless.basis(), Some("webp-lossless-vp8l-frame"));
        assert!(lossy_rgb.estimated_bytes().unwrap() < lossy_rgba.estimated_bytes().unwrap());
        assert!(lossy_rgba.estimated_bytes().unwrap() < lossless.estimated_bytes().unwrap());
    }

    #[test]
    fn avif_decoder_distinguishes_dav1d_libaom_depth_monochrome_and_alpha() {
        let make = |avif_decoder, layout, depth, decode_threads| {
            estimate_decoder_internal_memory(DecoderMemoryContext {
                format: ImageFormat::Avif,
                avif_decoder,
                stored_size: size(4000, 3000),
                layout,
                depth,
                access: DecodeAccess::FullFrameFallback,
                decode_threads,
                jpeg_progressive: false,
            })
        };
        let dav1d_8 = make(AvifDecoder::Dav1d, ChannelLayout::Rgb, 8, 1);
        let dav1d_10 = make(AvifDecoder::Dav1d, ChannelLayout::Rgb, 10, 1);
        let dav1d_gray = make(AvifDecoder::Dav1d, ChannelLayout::Gray, 8, 1);
        let dav1d_multithread = make(AvifDecoder::Dav1d, ChannelLayout::Rgb, 8, 4);
        let aom_8 = make(AvifDecoder::Libaom, ChannelLayout::Rgb, 8, 1);
        let aom_rgba = make(AvifDecoder::Libaom, ChannelLayout::Rgba, 8, 1);

        assert_eq!(dav1d_8.basis(), Some("avif-dav1d-frame-buffers"));
        assert_eq!(aom_8.basis(), Some("avif-libaom-frame-and-mi-grid"));
        assert!(dav1d_gray.estimated_bytes().unwrap() < dav1d_8.estimated_bytes().unwrap());
        assert!(dav1d_8.estimated_bytes().unwrap() < dav1d_10.estimated_bytes().unwrap());
        assert!(dav1d_8.estimated_bytes().unwrap() < dav1d_multithread.estimated_bytes().unwrap());
        assert!(dav1d_8.estimated_bytes().unwrap() < aom_8.estimated_bytes().unwrap());
        assert!(aom_8.estimated_bytes().unwrap() < aom_rgba.estimated_bytes().unwrap());
    }

    #[test]
    fn encoder_estimates_distinguish_codecs_modes_and_external_backends() {
        let avif_420 =
            OutputSettings::Avif(AvifOptions::default().with_chroma(ChromaSubsampling::Yuv420));
        let avif_444 =
            OutputSettings::Avif(AvifOptions::default().with_chroma(ChromaSubsampling::Yuv444));
        let e_420 = estimate_encoder_internal_memory(EncoderMemoryContext {
            output: &avif_420,
            encoder_backend: "libavif/aom",
            is_builtin: true,
            width: 1000,
            height: 1000,
            has_alpha: false,
            depth: 8,
            encoder_threads: 1,
            jxl_codec_internal_bytes: None,
        });
        let e_444 = estimate_encoder_internal_memory(EncoderMemoryContext {
            output: &avif_444,
            encoder_backend: "libavif/aom",
            is_builtin: true,
            width: 1000,
            height: 1000,
            has_alpha: false,
            depth: 8,
            encoder_threads: 1,
            jxl_codec_internal_bytes: None,
        });
        assert!(e_420.estimated_bytes().unwrap() < e_444.estimated_bytes().unwrap());

        let webp_lossy = OutputSettings::WebP(WebpOptions::Lossy(WebpLossy::default()));
        let webp_lossless = OutputSettings::WebP(WebpOptions::Lossless(WebpLossless::new(6)));
        let w_lossy = estimate_encoder_internal_memory(EncoderMemoryContext {
            output: &webp_lossy,
            encoder_backend: "libwebp",
            is_builtin: true,
            width: 1000,
            height: 1000,
            has_alpha: false,
            depth: 8,
            encoder_threads: 1,
            jxl_codec_internal_bytes: None,
        });
        let w_lossless = estimate_encoder_internal_memory(EncoderMemoryContext {
            output: &webp_lossless,
            encoder_backend: "libwebp",
            is_builtin: true,
            width: 1000,
            height: 1000,
            has_alpha: false,
            depth: 8,
            encoder_threads: 1,
            jxl_codec_internal_bytes: None,
        });
        assert!(w_lossy.estimated_bytes().unwrap() < w_lossless.estimated_bytes().unwrap());

        let jxl_lossy = OutputSettings::JpegXl(JpegXlOptions::Lossy(JpegXlLossy::default()));
        let jxl_lossless =
            OutputSettings::JpegXl(JpegXlOptions::Lossless(JpegXlLossless::default()));
        let j_lossy = estimate_encoder_internal_memory(EncoderMemoryContext {
            output: &jxl_lossy,
            encoder_backend: "libjxl",
            is_builtin: true,
            width: 1000,
            height: 1000,
            has_alpha: false,
            depth: 8,
            encoder_threads: 1,
            jxl_codec_internal_bytes: Some(25_000_000),
        });
        let j_lossless = estimate_encoder_internal_memory(EncoderMemoryContext {
            output: &jxl_lossless,
            encoder_backend: "libjxl",
            is_builtin: true,
            width: 1000,
            height: 1000,
            has_alpha: false,
            depth: 8,
            encoder_threads: 1,
            jxl_codec_internal_bytes: Some(20_000_000),
        });
        assert_eq!(j_lossy.basis(), Some("jxl-lossy-vardct-measured-model"));
        assert_eq!(
            j_lossless.basis(),
            Some("jxl-lossless-modular-measured-model")
        );

        let external = estimate_encoder_internal_memory(EncoderMemoryContext {
            output: &webp_lossy,
            encoder_backend: "custom-third-party",
            is_builtin: false,
            width: 1000,
            height: 1000,
            has_alpha: false,
            depth: 8,
            encoder_threads: 1,
            jxl_codec_internal_bytes: None,
        });
        assert!(external.is_opaque());
        assert_eq!(external.note(), Some("external-encoder-backend"));
        assert_eq!(external.estimated_bytes(), None);
    }

    #[test]
    fn extreme_dimensions_saturate_without_overflow() {
        for format in [
            ImageFormat::Jpeg,
            ImageFormat::WebP,
            ImageFormat::Png,
            ImageFormat::JpegXl,
            ImageFormat::Avif,
        ] {
            let est = estimate_decoder_internal_memory(DecoderMemoryContext {
                format,
                avif_decoder: AvifDecoder::Libaom,
                stored_size: size(u32::MAX, u32::MAX),
                layout: ChannelLayout::Rgba,
                depth: 12,
                access: DecodeAccess::FullFrameFallback,
                decode_threads: 256,
                jpeg_progressive: true,
            });
            assert!(est.estimated_bytes().unwrap() > 0);
        }
    }
}
