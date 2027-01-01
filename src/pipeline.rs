//! The processing facade. Codec implementations are opt-in and remain
//! private. Output is AVIF, still WebP, PNG, JPEG or JPEG XL
//! ([`OutputFormat`]), in SDR unless [`HdrPolicy::Preserve`] is set;
//! unsupported color fails closed.

use std::fmt;
use std::num::NonZeroUsize;
use std::time::{Duration, Instant};

use crate::cancellation::ProcessingControl;
use crate::codecs::memory::{
    DecoderMemoryContext, EncoderMemoryContext, estimate_decoder_internal_memory,
    estimate_encoder_internal_memory,
};
use crate::color::ColorEncoding;
use crate::decoder::{DecodeAccess, DecodeReport, DecodeSource, DecodedRow, DecoderInfo};
use crate::error::Error;
use crate::fast_execute::execute_fast_with_transfer;
use crate::geometry::{Rect, Size};
use crate::graph::Graph;
#[cfg(feature = "jpeg-write")]
use crate::jpeg_sink::JpegSink;
#[cfg(feature = "jpeg-xl-write")]
use crate::jxl_sink::JxlSink;
use crate::memory::{ExternalReservation, MemoryBudget};
use crate::orientation::{Orientation, OrientedSource};
use crate::output_depth::OutputRow;
#[cfg(feature = "png-write")]
use crate::png_sink::PngSink;
use crate::quality_execute::execute_quality_with_transfer;
#[cfg(feature = "webp-write")]
use crate::webp_sink::WebpSink;

pub use crate::cancellation::CancellationToken;
pub use crate::codecs::memory::CodecMemoryEstimate;
pub use crate::composite::{CompositeBlendMode, CompositeGravity, CompositeLayer, CompositeSource};
pub use crate::decoder::WorkCount;
pub use crate::discarded::{Discarded, DiscardedSet};
pub use crate::encoder_backend::{
    EncodeError, EncodeErrorKind, EncodeRequest, EncodedImage, EncoderBackend, RowEncoder,
};
pub use crate::extend::{ExtendBackground, ExtendOptions};
pub use crate::flatten::FlattenOptions;
pub use crate::hdr::{
    HdrContentLightLevel, HdrOutputReport, HdrPolicy, HdrPrimaries, HdrToneMapOptions,
    HdrToneMappingReport, HdrTransfer, HlgReferenceMode, ToneMapOperator,
};
#[doc(hidden)]
pub use crate::metadata::__fuzz_sanitize_metadata;
pub use crate::metadata::{MetadataPolicy, PreservedMetadata};
pub use crate::orientation::Rotation;
#[cfg(feature = "avif-write")]
pub use crate::own_avif::LibavifBackend;
pub use crate::quality::Filter as ResizeFilter;
pub use crate::resize_geometry::{CoverAnchor, ResizeFit, ResizeOptions};
pub use crate::sharpen::SharpenOptions;

/// One setting of an option type in the construction style of the facade
/// (ADR-0040 amendment of 2026-11-16): a private field, a `with_*` method
/// that returns the changed value, and a getter of the same name as the
/// field. Adding a setting adds two methods and breaks no caller.
macro_rules! setting {
    ($(#[doc = $doc:literal])* $field:ident, $with:ident: $ty:ty) => {
        $(#[doc = $doc])*
        #[must_use]
        pub fn $field(&self) -> $ty {
            self.$field
        }

        #[doc = concat!("The same value with another [`Self::", stringify!($field), "`].")]
        #[must_use]
        pub fn $with(mut self, $field: $ty) -> Self {
            self.$field = $field;
            self
        }
    };
}

/// Chroma layout of AVIF output ([`AvifOptions::chroma`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ChromaSubsampling {
    /// Full-resolution chroma, the AVIF default.
    #[default]
    Yuv444,
    /// Half-resolution chroma horizontally, full-resolution vertically.
    Yuv422,
    /// Half-resolution chroma in both directions, centered 2×2 average.
    Yuv420,
}

/// The encoded container format. Only AVIF and JPEG have a selectable chroma
/// layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum OutputFormat {
    /// Still AVIF; requires `avif-write` (the workspace libavif/AOM writer) or
    /// an AVIF backend.
    #[default]
    Avif,
    /// Still WebP; requires `webp-write` or a WebP backend.
    WebP,
    /// Still PNG (ISO/IEC 15948:2025, 8- or 16-bit lossless, SDR sRGB or HDR
    /// `cICP`+`cLLI`+`mDCV`, ADR-0050); requires `png-write`.
    Png,
    /// Opt-in still JPEG (ITU-T.81 / JFIF 1.01, 8-bit SDR sRGB, no alpha,
    /// ADR-0053); requires `jpeg-write`.
    Jpeg,
    /// A raw JPEG XL codestream (ADR-0039); requires `jpeg-xl-write`.
    JpegXl,
}

/// Bits per sample of the output, one setting of every format that has more
/// than one depth ([`AvifOptions::depth`], [`PngOptions::depth`],
/// [`JpegXlOptions::depth`]; WebP and JPEG output is 8-bit). The rule is ADR-0021's amendment of 2026-11-15:
/// the output follows the input's depth, capped at what the output admits,
/// unless a depth is given. Non-exhaustive (since 2026-11-16; an
/// `Option<u8>` before), so that a later release can add a float output or
/// "follow the input, at most N bits" without breaking a caller.
///
/// ```
/// use ferrisma::pipeline::{AvifOptions, BitDepth};
///
/// let ten_bit = AvifOptions::default().with_depth(BitDepth::Exact(10));
/// assert_eq!(ten_bit.depth(), BitDepth::Exact(10));
/// assert_eq!(AvifOptions::default().depth(), BitDepth::FollowInput);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum BitDepth {
    /// The input's depth, capped at the largest the output admits (AVIF
    /// 12, JPEG XL 16), as the original tools do (`avifenc`, `cjxl`). PNG
    /// holds 8 or 16 bits and writes a 9- to 16-bit input as 16.
    #[default]
    FollowInput,
    /// Exactly this many bits per sample; a depth the output does not
    /// admit is refused with [`ProcessingErrorKind::InvalidOptions`] before
    /// any pixel is decoded.
    Exact(u8),
}

impl BitDepth {
    /// The explicit depth, for the depth rule.
    fn requested(self) -> Option<u8> {
        match self {
            Self::FollowInput => None,
            Self::Exact(depth) => Some(depth),
        }
    }
}

/// Lossless JPEG XL ([`JpegXlOptions::Lossless`]): Modular encoding at
/// libjxl's effort 2 ("thunder"), the only effort the workspace encoder
/// admits.
///
/// ```
/// use ferrisma::pipeline::{BitDepth, JpegXlLossless, JpegXlOptions};
///
/// let lossless = JpegXlOptions::Lossless(JpegXlLossless::default().with_depth(BitDepth::Exact(16)));
/// assert_eq!(lossless.depth(), BitDepth::Exact(16));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct JpegXlLossless {
    effort: u8,
    depth: BitDepth,
}

impl Default for JpegXlLossless {
    /// Effort 2, the depth of the input.
    fn default() -> Self {
        Self {
            effort: 2,
            depth: BitDepth::FollowInput,
        }
    }
}

impl JpegXlLossless {
    setting!(
        /// libjxl effort level; only `2` is admitted today, another value is
        /// refused before decoding.
        effort, with_effort: u8
    );
    setting!(
        /// Bits per sample: [`BitDepth::FollowInput`] (the default) follows
        /// the input (8 to 16, `cjxl`'s rule), [`BitDepth::Exact`] with 8
        /// to 16 is explicit. Lossless color above 12 bits makes libjxl
        /// require codestream level 10, and the output is then the ISOBMFF
        /// container with a `jxll` box, as `cjxl` writes it.
        depth, with_depth: BitDepth
    );
}

/// Lossy JPEG XL ([`JpegXlOptions::Lossy`]): `VarDCT` in XYB at libjxl
/// effort 7 ("squirrel"), with libjxl's patch search always off (the
/// workspace encoder cannot write the patch reference frame yet), so
/// text-like content encodes too.
///
/// Images with alpha below the largest code are admitted: the alpha
/// channel is written as one straight (unassociated) extra channel at the
/// color depth, coded losslessly, and color under fully transparent pixels
/// is not kept (libjxl's `keep_invisible` default). Fully opaque alpha is
/// omitted. Alpha above 12 bits makes the output a container (codestream
/// level 10).
///
/// ```
/// use ferrisma::pipeline::{JpegXlLossy, JpegXlOptions};
///
/// let lossy = JpegXlOptions::Lossy(JpegXlLossy::default().with_distance(0.5));
/// assert!(matches!(lossy, JpegXlOptions::Lossy(ref profile) if profile.distance() == 0.5));
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct JpegXlLossy {
    distance: f32,
    depth: BitDepth,
}

impl Default for JpegXlLossy {
    /// Distance 1.0, libjxl's own default, with patches off (ADR-0039;
    /// owner decision 2026-11-15), at the depth of the input.
    fn default() -> Self {
        Self {
            distance: 1.0,
            depth: BitDepth::FollowInput,
        }
    }
}

impl JpegXlLossy {
    setting!(
        /// Butteraugli distance, libjxl's quality target: the maximum
        /// perceptual difference the encoder aims for, in units of a just
        /// noticeable difference. `1.0` is libjxl's default ("visually
        /// lossless"); lower is closer to the input and larger. Admitted:
        /// `0.05 <= distance < 3.0` ([`JpegXlOptions::MIN_LOSSY_DISTANCE`],
        /// [`JpegXlOptions::MAX_LOSSY_DISTANCE`]; dot detection starts at
        /// 3.0 and is not translated yet).
        distance, with_distance: f32
    );
    setting!(
        /// Bits per sample, as [`JpegXlLossless::depth`]: 8 to 16, or the
        /// input's.
        depth, with_depth: BitDepth
    );
}

/// Settings for the built-in JPEG XL encoder (ADR-0039), one profile per
/// variant. The workspace encoder admits two profiles today; every other
/// value is rejected with [`ProcessingErrorKind::InvalidOptions`] before
/// any pixel is decoded, and the encoder never falls back to another
/// profile. Each variant carries its own settings type, so a profile can
/// gain a setting without breaking a caller (since 2026-11-16; the
/// variants had inline fields before).
///
/// ```
/// use ferrisma::pipeline::{BitDepth, JpegXlLossy, JpegXlOptions, OutputSettings};
///
/// let output = OutputSettings::JpegXl(JpegXlOptions::Lossy(
///     JpegXlLossy::default()
///         .with_distance(0.5)
///         .with_depth(BitDepth::Exact(12)),
/// ));
/// assert!(matches!(output, OutputSettings::JpegXl(JpegXlOptions::Lossy(_))));
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum JpegXlOptions {
    /// Lossless Modular encoding at libjxl's effort 2.
    Lossless(JpegXlLossless),
    /// Lossy `VarDCT` encoding at a Butteraugli distance.
    Lossy(JpegXlLossy),
}

impl JpegXlOptions {
    /// Smallest admitted lossy distance (libjxl's `kMinButteraugliDistance`).
    pub const MIN_LOSSY_DISTANCE: f32 = 0.05;
    /// Exclusive upper bound of the admitted lossy distance.
    pub const MAX_LOSSY_DISTANCE: f32 = 3.0;

    /// The depth setting of either profile.
    #[must_use]
    pub fn depth(&self) -> BitDepth {
        match self {
            Self::Lossless(profile) => profile.depth,
            Self::Lossy(profile) => profile.depth,
        }
    }

    /// The same profile with another depth setting.
    #[must_use]
    pub fn with_depth(self, depth: BitDepth) -> Self {
        match self {
            Self::Lossless(profile) => Self::Lossless(profile.with_depth(depth)),
            Self::Lossy(profile) => Self::Lossy(profile.with_depth(depth)),
        }
    }
}

impl Default for JpegXlOptions {
    /// Lossy at distance 1.0, libjxl's own default, with patches off
    /// (ADR-0039; owner decision 2026-11-15).
    fn default() -> Self {
        Self::Lossy(JpegXlLossy::default())
    }
}

/// Lossy WebP ([`WebpOptions::Lossy`]): VP8 at libwebp's quality and
/// method (`cwebp -q`, `-m`).
///
/// ```
/// use ferrisma::pipeline::{WebpLossy, WebpOptions};
///
/// let lossy = WebpOptions::Lossy(WebpLossy::default().with_quality(80.0).with_method(6));
/// assert!(matches!(lossy, WebpOptions::Lossy(ref profile) if profile.method() == 6));
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct WebpLossy {
    quality: f32,
    method: u8,
}

impl Default for WebpLossy {
    /// libwebp's defaults: quality 75, method 4.
    fn default() -> Self {
        Self {
            quality: 75.0,
            method: WebpOptions::DEFAULT_METHOD,
        }
    }
}

impl WebpLossy {
    setting!(
        /// libwebp quality, 1 through 100; default 75 (libwebp's).
        quality, with_quality: f32
    );
    setting!(
        /// libwebp method, 0 (fastest) through 6 (slowest, smallest);
        /// default 4 (libwebp's `WebPConfigInit`, `cwebp -m`). Every value
        /// is passed unchanged. Until 2026-11-15 this was a `speed` 1–10
        /// mapped onto the methods, which gave three pairs of speeds the
        /// same bytes.
        method, with_method: u8
    );
}

/// Lossless WebP ([`WebpOptions::Lossless`]): VP8L at libwebp's preset
/// level (`WebPConfigLosslessPreset`, `cwebp -z`), which sets libwebp's
/// method and quality itself. There is no default level; the constructor
/// takes it.
///
/// ```
/// use ferrisma::pipeline::{WebpLossless, WebpOptions};
///
/// let smallest = WebpOptions::Lossless(WebpLossless::new(9));
/// assert!(matches!(smallest, WebpOptions::Lossless(ref profile) if profile.level() == 9));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct WebpLossless {
    level: u8,
}

impl WebpLossless {
    /// Lossless at preset `level`, 0 (fastest) through 9 (smallest files);
    /// another value is refused before decoding.
    #[must_use]
    pub fn new(level: u8) -> Self {
        Self { level }
    }

    setting!(
        /// The preset level, 0 through 9.
        level, with_level: u8
    );
}

/// Settings for the built-in still WebP encoder, on libwebp's own scales
/// (ADR-0043 D4: no scale is mapped onto another encoder's), one profile
/// per variant: each libwebp concept has one control. Each variant carries
/// its own settings type, so a profile can gain a setting without breaking
/// a caller (since 2026-11-16; the variants had inline fields before).
///
/// ```
/// use ferrisma::pipeline::{OutputSettings, WebpLossless, WebpOptions};
///
/// let output = OutputSettings::WebP(WebpOptions::Lossless(WebpLossless::new(6)));
/// assert!(matches!(output, OutputSettings::WebP(WebpOptions::Lossless(_))));
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum WebpOptions {
    /// Lossy VP8 at libwebp's quality and method.
    Lossy(WebpLossy),
    /// Lossless VP8L at libwebp's preset level.
    Lossless(WebpLossless),
}

impl WebpOptions {
    /// libwebp's default lossy method (`WebPConfigInit`).
    pub const DEFAULT_METHOD: u8 = 4;
    /// The slowest lossy method libwebp has.
    pub const MAX_METHOD: u8 = 6;
}

impl Default for WebpOptions {
    /// Lossy at libwebp's defaults: quality 75, method 4.
    fn default() -> Self {
        Self::Lossy(WebpLossy::default())
    }
}

/// Compression preset or explicit DEFLATE level for PNG output
/// ([`PngOptions::compression`], ADR-0050).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PngCompression {
    /// Ultra-fast single-block PNG-tuned Huffman + zero-RLE (`fdeflate`).
    Fastest,
    /// Fast DEFLATE (`zlib-rs` level 1).
    Fast,
    /// Balanced speed and file size (`zlib-rs` level 6, default).
    #[default]
    Balanced,
    /// Maximum standard DEFLATE compression (`zlib-rs` level 9).
    Best,
    /// Explicit DEFLATE compression level (`0..=9` via `zlib-rs`); values
    /// above 9 are refused before decoding.
    Level(u8),
}

/// Scanline filter strategy for PNG output ([`PngOptions::filter`], ADR-0050).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PngFilter {
    /// Per-row minimum sum-of-absolute-differences heuristic across all five
    /// PNG filter types (default).
    #[default]
    Adaptive,
    /// Filter 0 (None).
    None,
    /// Filter 1 (Sub).
    Sub,
    /// Filter 2 (Up).
    Up,
    /// Filter 3 (Average).
    Average,
    /// Filter 4 (Paeth).
    Paeth,
}

/// Settings for the built-in still PNG encoder (`ferrisma-png`, ADR-0050).
///
/// PNG is strictly lossless; compression and filter settings affect encode
/// speed and file size without altering decoded pixel values.
///
/// ```
/// use ferrisma::pipeline::{BitDepth, OutputSettings, PngCompression, PngFilter, PngOptions};
///
/// let png = OutputSettings::Png(
///     PngOptions::default()
///         .with_compression(PngCompression::Fastest)
///         .with_filter(PngFilter::Sub)
///         .with_depth(BitDepth::Exact(8)),
/// );
/// assert!(matches!(png, OutputSettings::Png(ref opts) if opts.compression() == PngCompression::Fastest));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PngOptions {
    compression: PngCompression,
    filter: PngFilter,
    depth: BitDepth,
}

impl PngOptions {
    setting!(
        /// DEFLATE compression preset or level; default [`PngCompression::Balanced`].
        compression, with_compression: PngCompression
    );
    setting!(
        /// Scanline filter strategy; default [`PngFilter::Adaptive`].
        filter, with_filter: PngFilter
    );
    setting!(
        /// PNG bit depth: [`BitDepth::FollowInput`] (the default) writes 8-bit
        /// for 1–8-bit inputs and promotes 9–16-bit inputs losslessly to
        /// 16-bit PNG; [`BitDepth::Exact`] accepts `8` or `16` and refuses
        /// any other depth before decoding.
        depth, with_depth: BitDepth
    );
}

/// Scan progression mode for opt-in JPEG output ([`JpegOptions::scan_mode`],
/// ADR-0053).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum JpegScanMode {
    /// Baseline sequential DCT (`SOF0`) with 2-pass optimal Huffman tables
    /// (default for maximum compatibility with legacy email, PDF, and embedded
    /// decoders).
    #[default]
    Baseline,
    /// Progressive DCT (`SOF2`) using a universal 10-scan script with 2-pass
    /// optimal Huffman tables per scan.
    Progressive,
}

/// Settings for the built-in Ferrisma-owned pure-Rust JPEG writer
/// (`ferrisma-jpeg-enc`, ADR-0053), on the standard IJG `1..=100` quality scale
/// (ADR-0043 D4). JPEG is strictly 8-bit SDR sRGB without alpha: non-opaque
/// pixels (`alpha < 255`) are refused with
/// [`RefusalReason::UnsupportedOutputAlpha`] rather than silently composited
/// (ADR-0042).
///
/// ```
/// use ferrisma::pipeline::{ChromaSubsampling, JpegOptions, JpegScanMode, OutputSettings};
///
/// let jpeg = OutputSettings::Jpeg(
///     JpegOptions::default()
///         .with_quality(82)
///         .with_chroma(ChromaSubsampling::Yuv420)
///         .with_scan_mode(JpegScanMode::Progressive),
/// );
/// assert!(matches!(jpeg, OutputSettings::Jpeg(ref opts) if opts.quality() == 82));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct JpegOptions {
    quality: u8,
    chroma: ChromaSubsampling,
    scan_mode: JpegScanMode,
}

impl Default for JpegOptions {
    fn default() -> Self {
        Self {
            quality: 85,
            chroma: ChromaSubsampling::Yuv420,
            scan_mode: JpegScanMode::Baseline,
        }
    }
}

impl JpegOptions {
    setting!(
        /// Standard IJG quality scale (`1..=100`, default `85`); `0` or values
        /// above `100` are refused with [`ProcessingErrorKind::InvalidOptions`]
        /// before decoding.
        quality, with_quality: u8
    );
    setting!(
        /// Chroma subsampling layout; default [`ChromaSubsampling::Yuv420`].
        chroma, with_chroma: ChromaSubsampling
    );
    setting!(
        /// Scan progression mode; default [`JpegScanMode::Baseline`].
        scan_mode, with_scan_mode: JpegScanMode
    );
}

/// Settings for the built-in AVIF writer, libavif with its AOM encoder
/// (ADR-0037), on libavif's own scales (ADR-0043 D4). The defaults are those
/// of the original tool, `avifenc` of the pinned libavif 1.4.2 (ADR-0037,
/// 2026-11-15). External AVIF backends receive it in
/// [`EncodeRequest::output`] and validate it on their own.
///
/// ```
/// use ferrisma::pipeline::{AvifOptions, BitDepth, ChromaSubsampling, OutputSettings};
///
/// let output = OutputSettings::Avif(
///     AvifOptions::default()
///         .with_quality(80)
///         .with_speed(4)
///         .with_depth(BitDepth::Exact(10))
///         .with_chroma(ChromaSubsampling::Yuv420),
/// );
/// assert!(matches!(output, OutputSettings::Avif(ref avif) if avif.quality() == 80));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AvifOptions {
    quality: u8,
    alpha_quality: u8,
    speed: u8,
    depth: BitDepth,
    chroma: ChromaSubsampling,
}

impl Default for AvifOptions {
    fn default() -> Self {
        Self {
            quality: 60,
            alpha_quality: 60,
            speed: 6,
            depth: BitDepth::FollowInput,
            chroma: ChromaSubsampling::Yuv444,
        }
    }
}

impl AvifOptions {
    setting!(
        /// Color quality, libavif's `avifEncoder::quality`: 0 (worst) through
        /// 100 (lossless quantizer); default 60 (`avifenc`).
        quality, with_quality: u8
    );
    setting!(
        /// Alpha quality, libavif's `avifEncoder::qualityAlpha`, on the same
        /// scale; used only when an alpha sample is below 255; default 60.
        /// Explicit: `avifenc` copies the color quality into it when it is not
        /// given, so its default is the color default, and this setting does
        /// not follow `quality` when only that one is changed.
        alpha_quality, with_alpha_quality: u8
    );
    setting!(
        /// AOM speed (`cpu-used`), 0 (slowest) through 10 (fastest); default 6
        /// (`avifenc`).
        speed, with_speed: u8
    );
    setting!(
        /// AV1 bit depth: [`BitDepth::FollowInput`] (the default) follows the
        /// input, as `avifenc` does: the largest of 8, 10 and 12 that is at
        /// most the input's depth (a 16-bit input becomes 12, AVIF's largest,
        /// as `avifenc` writes a 16-bit PNG). [`BitDepth::Exact`] with 8, 10
        /// or 12 is explicit; another value is refused. The samples are
        /// quantized at that depth by the engine (owner decision of
        /// 2026-11-15, ADR-0021 amendment): a deeper input keeps its
        /// precision, and a higher explicit depth carries correctly scaled
        /// content. [`Discarded::PrecisionReduced`] is reported exactly when
        /// the output depth is below the input's.
        depth, with_depth: BitDepth
    );
    setting!(
        /// Chroma layout; default 4:4:4 (`avifenc` for RGB input).
        chroma, with_chroma: ChromaSubsampling
    );
}

/// The output format and its encoder's settings, one variant per format
/// (since 2026-11-16; before, `TransformOptions` carried an output format
/// and the settings of all three formats, and the settings of the formats
/// not selected had to stay at their defaults). Only the selected format's
/// settings exist, so none can be ignored (ADR-0042). Non-exhaustive: new
/// formats are added as variants.
///
/// ```
/// use ferrisma::pipeline::{OutputFormat, OutputSettings, WebpLossy, WebpOptions};
///
/// let webp = OutputSettings::WebP(WebpOptions::Lossy(WebpLossy::default().with_quality(90.0)));
/// assert_eq!(webp.format(), OutputFormat::WebP);
/// assert_eq!(OutputSettings::default().format(), OutputFormat::Avif);
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum OutputSettings {
    /// AVIF through the built-in libavif/AOM writer or an AVIF backend.
    Avif(AvifOptions),
    /// Still WebP through the built-in libwebp encoder or a WebP backend.
    WebP(WebpOptions),
    /// Still PNG through the built-in `ferrisma-png` encoder (ADR-0050).
    Png(PngOptions),
    /// Opt-in still JPEG through the built-in `ferrisma-jpeg-enc` encoder
    /// (ADR-0053).
    Jpeg(JpegOptions),
    /// A JPEG XL codestream through the built-in libjxl encoder.
    JpegXl(JpegXlOptions),
}

impl OutputSettings {
    /// The format these settings encode.
    #[must_use]
    pub fn format(&self) -> OutputFormat {
        match self {
            Self::Avif(_) => OutputFormat::Avif,
            Self::WebP(_) => OutputFormat::WebP,
            Self::Png(_) => OutputFormat::Png,
            Self::Jpeg(_) => OutputFormat::Jpeg,
            Self::JpegXl(_) => OutputFormat::JpegXl,
        }
    }

    /// The default settings of `format`'s encoder.
    #[must_use]
    pub fn default_for(format: OutputFormat) -> Self {
        match format {
            OutputFormat::Avif => Self::Avif(AvifOptions::default()),
            OutputFormat::WebP => Self::WebP(WebpOptions::default()),
            OutputFormat::Png => Self::Png(PngOptions::default()),
            OutputFormat::Jpeg => Self::Jpeg(JpegOptions::default()),
            OutputFormat::JpegXl => Self::JpegXl(JpegXlOptions::default()),
        }
    }

    /// The explicit output depth of the selected format, if it has one.
    pub(crate) fn requested_depth(&self) -> Option<u8> {
        match self {
            Self::Avif(avif) => avif.depth.requested(),
            Self::Png(png) => png.depth.requested(),
            Self::JpegXl(jpeg_xl) => jpeg_xl.depth().requested(),
            Self::WebP(_) | Self::Jpeg(_) => None,
        }
    }
}

impl Default for OutputSettings {
    /// AVIF at `avifenc`'s defaults.
    fn default() -> Self {
        Self::Avif(AvifOptions::default())
    }
}

/// Accepted input codecs. Compile the corresponding Cargo features to enable
/// each adapter; no transitive codec dependencies are required by the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ImageFormat {
    /// JPEG; requires `jpeg-read`.
    Jpeg,
    /// Still WebP; requires `webp-read`.
    WebP,
    /// Still PNG (ISO/IEC 15948:2025, ADR-0050); requires `png-read`.
    Png,
    /// JPEG XL; requires `jpeg-xl-read` (the workspace libjxl-rs reader).
    JpegXl,
    /// Still AVIF; requires `avif-read`.
    Avif,
}

/// Source color handling policy; the default never guesses a color profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum InputProfilePolicy {
    /// Require unambiguous decoder-reported sRGB; never assume or convert.
    #[default]
    Strict,
    /// Explicitly assume sRGB only when the decoder reports *no* output ICC
    /// and *no* output CICP. This must be an informed caller decision.
    AssumeSrgbIfMissing,
    /// Explicitly use the decoder-provided *rendered output* ICC as authoritative.
    /// Requires the optional `icc` feature and supports opaque RGB and RGB
    /// with straight alpha (alpha passes through the color transform
    /// unchanged; premultiplied or unspecified alpha is refused). Input
    /// without a profile whose typed signal is sRGB, Display P3 or linear
    /// sRGB (AVIF `nclx`, JPEG XL enum encoding) is converted as under
    /// [`Self::Strict`] (since 2026-11-15).
    UseRenderedIcc,
}

/// Working precision of the resample chain (ADR-0021). Both produce the same
/// image within ADR-0021's bound; the reference exists for verification and
/// before/after measurements, not for production use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum WorkingPrecision {
    /// Scalar `f32` executor with table-driven transfer functions.
    #[default]
    F32,
    /// The M1 `f64` reference executor, the oracle of the differential tests.
    F64Reference,
}

/// SIMD level of the resample kernels (ADR-0020): the ceiling of
/// [`TransformOptions::kernel_level_ceiling`] and the level reported in
/// [`ProcessingReport::kernel_level`]. Ferrisma's own type since
/// 2026-11-16 (a re-export of `ferrisma_kernels::IsaLevel` before), so a
/// release of the kernels crate cannot change it. Levels are ordered from
/// `Scalar` up; a ceiling the machine does not reach selects the best level
/// below it. Only levels with kernels are offered: SVE2, which the kernels
/// crate detects but has no kernels for, is not a value (ADR-0042: an option
/// value without effect is not offered).
///
/// ```
/// use ferrisma::pipeline::{KernelLevel, OutputGeometry, TransformOptions};
///
/// let scalar = TransformOptions::new(OutputGeometry::Exact { width: 64, height: 64 })
///     .with_kernel_level_ceiling(Some(KernelLevel::Scalar));
/// assert!(KernelLevel::Scalar < KernelLevel::Avx512);
/// # let _ = scalar;
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum KernelLevel {
    /// Portable Rust, the reference body.
    Scalar,
    /// 128-bit Advanced SIMD (the `AArch64` baseline).
    Neon,
    /// 256-bit AVX2 with FMA (x86-64-v3).
    Avx2,
    /// 512-bit AVX-512 F/BW/CD/DQ/VL with AVX2 and FMA (x86-64-v4); selected
    /// by default on AVX-512 x86-64 hosts (ADR-0020 amendment of 2026-12-21,
    /// issue #245).
    Avx512,
}

/// Why [`ProcessingReport::kernel_level`] was selected. Ferrisma's own type
/// since 2026-11-16 (a re-export of `ferrisma_kernels::LevelReason`
/// before).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum KernelLevelReason {
    /// The highest level of the machine, and it has kernels.
    Detected,
    /// The machine supports more, but that level has no kernels (SVE2).
    Fallback,
    /// Limited by [`TransformOptions::kernel_level_ceiling`]; also the
    /// reason of the `f64` reference executor, which is always `Scalar`.
    Ceiling,
    /// Limited by `ferrisma_kernels::DEFAULT_CEILING`: the machine supports an
    /// implemented level above the default ceiling, which runs only on
    /// explicit request.
    DefaultCeiling,
    /// The execution path ran without invoking the `ferrisma-kernels`
    /// resamplers (the 1:1 sRGB identity pass-through, or the opt-in native
    /// AVIF YUV crop/planar-resize paths); [`ProcessingReport::kernel_level`]
    /// is [`KernelLevel::Scalar`] and the CLI prints `kernel_level=none`.
    Bypassed,
}

impl KernelLevel {
    /// The kernels crate's level for a ceiling.
    pub(crate) fn to_kernels(self) -> ferrisma_kernels::IsaLevel {
        match self {
            Self::Scalar => ferrisma_kernels::IsaLevel::Scalar,
            Self::Neon => ferrisma_kernels::IsaLevel::Neon,
            Self::Avx2 => ferrisma_kernels::IsaLevel::Avx2,
            Self::Avx512 => ferrisma_kernels::IsaLevel::Avx512,
        }
    }

    /// The level the kernels selected; `None` for a level without kernels,
    /// which the kernels crate never selects.
    pub(crate) fn from_kernels(level: ferrisma_kernels::IsaLevel) -> Option<Self> {
        match level {
            ferrisma_kernels::IsaLevel::Scalar => Some(Self::Scalar),
            ferrisma_kernels::IsaLevel::Neon => Some(Self::Neon),
            ferrisma_kernels::IsaLevel::Avx2 => Some(Self::Avx2),
            ferrisma_kernels::IsaLevel::Avx512 => Some(Self::Avx512),
            _ => None,
        }
    }
}

impl KernelLevelReason {
    /// The kernels crate's reason.
    pub(crate) fn from_kernels(reason: ferrisma_kernels::LevelReason) -> Option<Self> {
        match reason {
            ferrisma_kernels::LevelReason::Detected => Some(Self::Detected),
            ferrisma_kernels::LevelReason::Fallback => Some(Self::Fallback),
            ferrisma_kernels::LevelReason::Ceiling => Some(Self::Ceiling),
            ferrisma_kernels::LevelReason::DefaultCeiling => Some(Self::DefaultCeiling),
            _ => None,
        }
    }
}

/// The AV1 decoder of the AVIF reader (since 2026-11-22). Both are the
/// workspace's own ports, run through the workspace libavif port, which
/// selects the chosen one explicitly and never falls back to the other.
///
/// [`AvifDecoder::Dav1d`] is the default for 1.0 (owner decision of
/// 2026-11-22, ADR-0025 and ADR-0031 amendments): it decodes in about half
/// the time and with less than half the peak memory of the libaom port, and
/// its output is bit-identical to the libaom port's and to stock dav1d's;
/// a test decodes every AVIF file of the repository with both and compares
/// them. [`AvifDecoder::Libaom`] is the AV1 reference decoder, which every
/// AVIF read used until 2026-11-22; it stays selectable as the verified
/// reference, for verification and bug reports. The choice is reported in
/// [`ProcessingReport::decoder_backend`]. Choosing libaom for an input that
/// is not AVIF is refused with [`ProcessingErrorKind::InvalidOptions`]
/// (ADR-0042, options without effect).
///
/// ```
/// use ferrisma::pipeline::{AvifDecoder, OutputGeometry, TransformOptions};
///
/// let options = TransformOptions::new(OutputGeometry::Exact { width: 64, height: 64 });
/// assert_eq!(options.avif_decoder(), AvifDecoder::Dav1d);
/// let reference = options.with_avif_decoder(AvifDecoder::Libaom);
/// assert_eq!(reference.avif_decoder(), AvifDecoder::Libaom);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AvifDecoder {
    /// The workspace dav1d port; the default.
    #[default]
    Dav1d,
    /// The workspace libaom port, the AV1 reference decoder.
    Libaom,
}

/// How many threads a stage uses: chosen by the engine, or an explicit
/// count (problem 9 of ADR-0040, since 2026-11-16; before, a `usize` with
/// `0` for "automatic"). A count above [`Threads::MAX`] is refused with
/// [`ProcessingErrorKind::InvalidOptions`] wherever it is given, by
/// [`transcode`] and by [`Engine::new`] alike, never clamped.
/// Non-exhaustive, so that a later release can add, for example, "at most
/// N" without breaking a caller.
///
/// ```
/// use std::num::NonZeroUsize;
///
/// use ferrisma::pipeline::{OutputGeometry, Threads, TransformOptions};
///
/// let four = Threads::Count(NonZeroUsize::new(4).unwrap());
/// let options = TransformOptions::new(OutputGeometry::Exact { width: 64, height: 64 })
///     .with_transform_threads(four)
///     .with_encoder_threads(Threads::Automatic);
/// assert_eq!(options.transform_threads(), four);
/// assert_eq!(Threads::ONE, Threads::Count(NonZeroUsize::MIN));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Threads {
    /// The available cores (`std::thread::available_parallelism`), at most
    /// [`Threads::MAX`]; one when the count cannot be determined.
    Automatic,
    /// Exactly this many threads, at most [`Threads::MAX`].
    Count(NonZeroUsize),
}

impl Threads {
    /// One thread: the sequential path.
    pub const ONE: Self = Self::Count(NonZeroUsize::MIN);
    /// The largest count the engine starts for one stage or batch.
    pub const MAX: usize = crate::thread_spawn::MAX_WORKERS;

    /// The count this setting stands for on this machine; refuses an
    /// explicit count above [`Threads::MAX`] (the one validation of every
    /// path).
    fn resolve(self) -> Result<usize, ProcessingError> {
        match self {
            Self::Automatic => Ok(std::thread::available_parallelism()
                .map_or(1, NonZeroUsize::get)
                .min(Self::MAX)),
            Self::Count(count) if count.get() <= Self::MAX => Ok(count.get()),
            Self::Count(_) => Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "a thread count must be at most 256",
            )),
        }
    }
}

/// A rectangle in pixels. [`TransformOptions::crop`] uses post-transform
/// display coordinates (after source EXIF/AVIF auto-orientation and any
/// explicit [`TransformOptions::rotation`], [`TransformOptions::flip`], or
/// [`TransformOptions::flop`], ADR-0055). Each [`DecoderWork`] rectangle
/// documents its frame. Constructed with [`Crop::new`] and read through its
/// getters (since 2026-11-16; public fields before).
///
/// ```
/// use ferrisma::pipeline::Crop;
///
/// let crop = Crop::new(16, 8, 320, 240);
/// assert_eq!((crop.x(), crop.y(), crop.width(), crop.height()), (16, 8, 320, 240));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Crop {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl Crop {
    /// The rectangle with its left edge at `x`, its top edge at `y`, and
    /// `width` by `height` pixels. A zero width or height, or a rectangle
    /// outside the image, is refused by the transcode with
    /// [`ProcessingErrorKind::InvalidOptions`].
    #[must_use]
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Left edge in pixels.
    #[must_use]
    pub fn x(&self) -> u32 {
        self.x
    }

    /// Top edge in pixels.
    #[must_use]
    pub fn y(&self) -> u32 {
        self.y
    }

    /// Width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }
}

/// The size of the output (problem 3 of ADR-0040, since 2026-11-16): an
/// exact size, or aspect-aware thumbnail geometry. It replaces the
/// `output_width`/`output_height` fields, whose default of 1 stood for
/// "not set", and the separate `transcode_resized` entry points.
/// Non-exhaustive: a later release may add geometry (for example the
/// source's own size) as a variant.
///
/// ```
/// use ferrisma::pipeline::{OutputGeometry, ResizeFit, ResizeOptions, TransformOptions};
///
/// let exact = TransformOptions::new(OutputGeometry::Exact { width: 640, height: 480 });
/// let thumbnail = TransformOptions::new(OutputGeometry::Resize(
///     ResizeOptions::default()
///         .with_width(320)
///         .with_height(320)
///         .with_fit(ResizeFit::Cover),
/// ));
/// assert_ne!(exact.geometry(), thumbnail.geometry());
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutputGeometry {
    /// Exactly `width` by `height` pixels; both must be nonzero, or the
    /// transcode is refused with [`ProcessingErrorKind::InvalidOptions`].
    Exact {
        /// Output width in pixels.
        width: u32,
        /// Output height in pixels.
        height: u32,
    },
    /// Aspect-aware thumbnail geometry (ADR-0034); see [`ResizeOptions`]
    /// for integer rounding and crop semantics.
    Resize(ResizeOptions),
}

/// Decode resolution policy, before color management and linear-light resize
/// ([ADR-0023](https://github.com/sebastian-software/ferrisma/blob/main/docs/adr/0023-decode-side-work-and-scaling-policy.md)).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DecodeScaling {
    /// Decode at the original resolution.
    #[default]
    FullResolution,
    /// Allow half-resolution JPEG IDCT for an uncropped, even-sized,
    /// sequential JPEG when at least a 2× linear-light resize remains on
    /// both axes. It changes the samples that reach the linear-light filter.
    /// Other requests decode at full resolution. See [`DecoderWork`] for
    /// the policy that was requested and the scale actually used.
    JpegHalf,
}

/// Explicit opt-in policy for AVIF-to-AVIF native planar YUV execution,
/// avoiding the RGB round-trip (ADR-0046, issue #57).
///
/// The default [`Self::Disabled`] always executes the linear-light RGB
/// working-space pipeline (ADR-0014, ADR-0016, ADR-0021). Native planar YUV
/// processing operates in the input's gamma-encoded YCbCr domain and defines a
/// different image transform from linear-light RGB resampling; it is never
/// enabled silently.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NativeYuvPolicy {
    /// Always execute the default linear-light RGB working-space pipeline.
    #[default]
    Disabled,
    /// Require an eligible AVIF-to-AVIF native planar YUV path; refuse with a
    /// typed error if any precondition is unmet (never fall back silently to
    /// RGB). Even-origin crop-only requests preserve exact chroma phase
    /// without resampling; odd-origin subsampled crop-only requests are
    /// refused with [`RefusalReason::ChromaPhaseRequiresResampling`]. Resize
    /// requests use chroma-siting-aligned gamma-domain planar resampling.
    GammaDomainStrict,
    /// Execute the AVIF-to-AVIF native planar YUV path when every precondition
    /// is met; otherwise fall back explicitly to the linear-light RGB pipeline
    /// and report [`ExecutionPath::LinearRgb`] in
    /// [`ProcessingReport::execution_path`]. Odd-origin subsampled crop-only
    /// requests never shift chroma phase silently; they route to the
    /// linear-light RGB path under this policy.
    GammaDomainOrFallback,
}

/// Pixel-processing domain and execution path that ran for one transcode
/// (ADR-0046, issue #57).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ExecutionPath {
    /// Default linear-light RGB working-space pipeline (ADR-0014, ADR-0016,
    /// ADR-0021).
    #[default]
    LinearRgb,
    /// Opt-in AVIF-to-AVIF native planar YUV crop-only passthrough:
    /// zero-phase-shift aligned plane forwarding with no RGB conversion and no
    /// resampling (ADR-0011, ADR-0046).
    NativeYuvCropPassthrough,
    /// Opt-in AVIF-to-AVIF chroma-aware gamma-domain planar YUV resize:
    /// siting-aligned separable luma/chroma resampling directly on native
    /// YUV(A) planes without an RGB round-trip (ADR-0046).
    NativeYuvPlanarResize,
}

/// Everything one transcode is asked to do: the output and its encoder
/// settings, the geometry, the color policy, the execution and the limits.
/// Encoder scratch allocations are opaque and not constrained by the budget.
///
/// Constructed with [`TransformOptions::new`], which takes the one setting
/// without a default (the geometry), and changed with the `with_*` methods,
/// each of which returns the changed value; read with the getters of the
/// same names (ADR-0040 amendment of 2026-11-16: struct literals, which
/// any added setting would break, are not possible outside the crate).
///
/// ```
/// use ferrisma::pipeline::{
///     AvifOptions, Crop, InputProfilePolicy, OutputGeometry, OutputSettings, TransformOptions,
/// };
///
/// let options = TransformOptions::new(OutputGeometry::Exact { width: 320, height: 240 })
///     .with_output(OutputSettings::Avif(AvifOptions::default().with_quality(70)))
///     .with_crop(Some(Crop::new(0, 0, 1600, 1200)))
///     .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
///     .with_max_managed_bytes(512 << 20);
/// assert_eq!(options.max_managed_bytes(), 512 << 20);
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct TransformOptions {
    output: OutputSettings,
    geometry: OutputGeometry,
    rotation: Rotation,
    flip: bool,
    flop: bool,
    crop: Option<Crop>,
    decode_scaling: DecodeScaling,
    native_yuv_policy: NativeYuvPolicy,
    filter: ResizeFilter,
    sharpen: Option<SharpenOptions>,
    composites: Vec<CompositeLayer>,
    extend: Option<ExtendOptions>,
    flatten: Option<FlattenOptions>,
    precision: WorkingPrecision,
    kernel_level_ceiling: Option<KernelLevel>,
    transform_threads: Threads,
    profile_policy: InputProfilePolicy,
    hdr_policy: HdrPolicy,
    metadata_policy: MetadataPolicy,
    avif_decoder: AvifDecoder,
    encoder_threads: Threads,
    max_managed_bytes: usize,
    max_input_bytes: usize,
    max_input_pixels: u64,
    max_output_bytes: usize,
    cancellation_token: Option<CancellationToken>,
    deadline: Option<Instant>,
}

impl TransformOptions {
    /// Default compressed input limit: 64 MiB.
    pub(crate) const DEFAULT_MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;
    /// Default decoded pixel limit: 100 million pixels.
    pub(crate) const DEFAULT_MAX_INPUT_PIXELS: u64 = 100_000_000;
    /// Default engine-managed memory budget: 2 GiB (since 2026-11-16).
    pub(crate) const DEFAULT_MAX_MANAGED_BYTES: usize = 2 * 1024 * 1024 * 1024;
    /// Default retained output limit: 256 MiB.
    pub(crate) const DEFAULT_MAX_OUTPUT_BYTES: usize = 256 * 1024 * 1024;

    /// The options for `geometry` with every other setting at its default:
    /// AVIF at `avifenc`'s defaults, no crop, full-resolution decode,
    /// Lanczos3, the `f32` executor,
    /// the default kernel ceiling, automatic transform threads, one encoder
    /// thread, the strict color policy, the dav1d AVIF decoder, and the
    /// default limits (a 2 GiB
    /// managed budget, 64 MiB of input, 100 million input pixels, 256 MiB of
    /// output).
    #[must_use]
    pub fn new(geometry: OutputGeometry) -> Self {
        Self {
            output: OutputSettings::default(),
            geometry,
            rotation: Rotation::None,
            flip: false,
            flop: false,
            crop: None,
            decode_scaling: DecodeScaling::FullResolution,
            native_yuv_policy: NativeYuvPolicy::Disabled,
            filter: ResizeFilter::Lanczos3,
            sharpen: None,
            composites: Vec::new(),
            extend: None,
            flatten: None,
            precision: WorkingPrecision::F32,
            kernel_level_ceiling: None,
            transform_threads: Threads::Automatic,
            profile_policy: InputProfilePolicy::Strict,
            hdr_policy: HdrPolicy::Refuse,
            metadata_policy: MetadataPolicy::DropAll,
            avif_decoder: AvifDecoder::Dav1d,
            encoder_threads: Threads::ONE,
            // 2 GiB since 2026-11-16 (owner decision, ADR-0004 amendment);
            // 1 GiB from 2026-11-15, 256 MiB before.
            max_managed_bytes: 2 * 1024 * 1024 * 1024,
            max_input_bytes: Self::DEFAULT_MAX_INPUT_BYTES,
            max_input_pixels: Self::DEFAULT_MAX_INPUT_PIXELS,
            max_output_bytes: Self::DEFAULT_MAX_OUTPUT_BYTES,
            cancellation_token: None,
            deadline: None,
        }
    }

    /// The output format and its encoder's settings, on that encoder's own
    /// scales (ADR-0043 D4).
    #[must_use]
    pub fn output(&self) -> &OutputSettings {
        &self.output
    }

    /// The same options with another output format or encoder settings.
    #[must_use]
    pub fn with_output(mut self, output: OutputSettings) -> Self {
        self.output = output;
        self
    }

    /// The output size: exact, or aspect-aware thumbnail geometry.
    #[must_use]
    pub fn geometry(&self) -> &OutputGeometry {
        &self.geometry
    }

    /// The same options with another output size.
    #[must_use]
    pub fn with_geometry(mut self, geometry: OutputGeometry) -> Self {
        self.geometry = geometry;
        self
    }

    setting!(
        /// Explicit clockwise orthogonal rotation applied after source
        /// EXIF/AVIF auto-orientation and before [`Self::flip`],
        /// [`Self::flop`], and [`Self::crop`] (ADR-0055); default
        /// [`Rotation::None`].
        rotation, with_rotation: Rotation
    );
    setting!(
        /// Mirror vertically (top-to-bottom) after source auto-orientation and
        /// [`Self::rotation`], and before [`Self::crop`] (ADR-0055); default
        /// `false`. Commutes with [`Self::flop`].
        flip, with_flip: bool
    );
    setting!(
        /// Mirror horizontally (left-to-right) after source auto-orientation
        /// and [`Self::rotation`], and before [`Self::crop`] (ADR-0055);
        /// default `false`. Commutes with [`Self::flip`].
        flop, with_flop: bool
    );
    setting!(
        /// Optional crop in post-transform display coordinates, applied after
        /// source auto-orientation and explicit rotation/flip/flop and before
        /// resizing; `None` (the default) is the whole image.
        crop, with_crop: Option<Crop>
    );
    setting!(
        /// Resampling filter; default Lanczos3.
        filter, with_filter: ResizeFilter
    );
    setting!(
        /// Optional post-downscale unsharp-mask sharpening applied in linear
        /// light after vertical resampling and before quantization (ADR-0051);
        /// `None` (the default) disables sharpening.
        sharpen, with_sharpen: Option<SharpenOptions>
    );

    /// Overlay layers composited onto the processed base image in declared
    /// order after resampling and sharpening, right before quantization
    /// (ADR-0057); empty by default.
    #[must_use]
    pub fn composites(&self) -> &[CompositeLayer] {
        &self.composites
    }

    /// Append one [`CompositeLayer`] to be composited on top of previously
    /// added layers (ADR-0057).
    #[must_use]
    pub fn with_composite(mut self, layer: CompositeLayer) -> Self {
        self.composites.push(layer);
        self
    }

    /// Replace the configured composite layers with `layers`, applied in
    /// iterator order (ADR-0057).
    #[must_use]
    pub fn with_composites(mut self, layers: impl IntoIterator<Item = CompositeLayer>) -> Self {
        self.composites = layers.into_iter().collect();
        self
    }
    setting!(
        /// Optional streaming canvas padding (`top`, `right`, `bottom`, `left`
        /// pixels) applied after crop, resize, and post-downscale sharpening,
        /// immediately before output encoding (ADR-0056); `None` (the default)
        /// disables padding. Zero padding on all four sides is treated as a
        /// zero-overhead no-op.
        extend, with_extend: Option<ExtendOptions>
    );
    setting!(
        /// Optional linear-light alpha flattening onto an explicit opaque sRGB
        /// background color, applied after resizing and post-downscale
        /// sharpening and before output quantization (ADR-0054); `None` (the
        /// default) preserves alpha channels.
        flatten, with_flatten: Option<FlattenOptions>
    );
    setting!(
        /// Working precision of the resample chain; default `F32`.
        precision, with_precision: WorkingPrecision
    );
    setting!(
        /// Highest SIMD kernel level to use; `None` (the default) picks the
        /// best implemented level the machine supports up to
        /// `ferrisma_kernels::DEFAULT_CEILING` (AVX-512 on x86-64 and NEON on
        /// aarch64; ADR-0020 amendment of 2026-12-21, issue #245). Setting
        /// `Some(KernelLevel::Avx2)` or `Some(KernelLevel::Scalar)` pins a
        /// lower level when identical `f32` bytes across mixed x86-64 hosts
        /// are desired. Changing it never changes the result beyond the
        /// ADR-0021 bound; it exists for cross-host pinning, verification,
        /// benchmarks and bug reports.
        kernel_level_ceiling, with_kernel_level_ceiling: Option<KernelLevel>
    );
    setting!(
        /// Threads for the decode-transform row pipeline (ADR-0022):
        /// [`Threads::Automatic`] (the default) means all available cores
        /// (at most 256), [`Threads::ONE`] the sequential path; an explicit
        /// count above 256 is refused. Streaming parallel JPEG decode also
        /// receives this ceiling for its own scoped decode workers (up to
        /// `(threads - 1).clamp(1, 4)` for single-pass non-DRI baseline, or up
        /// to `threads` per band for DRI and progressive/multiscan JPEG), so
        /// total live OS threads can exceed this count during streaming JPEG
        /// decode. The output is byte-identical for every value. (A `usize`
        /// with 0 for "automatic" until 2026-11-16.)
        transform_threads, with_transform_threads: Threads
    );
    setting!(
        /// How missing or rendered ICC color is handled; default
        /// [`InputProfilePolicy::Strict`].
        profile_policy, with_profile_policy: InputProfilePolicy
    );
    setting!(
        /// How HDR transfer functions (BT.2100 PQ and HLG) are handled
        /// (ADR-0047); default [`HdrPolicy::Refuse`].
        hdr_policy, with_hdr_policy: HdrPolicy
    );
    setting!(
        /// Opt-in policy governing whether sanitized EXIF, XMP, and IPTC
        /// attribution metadata is preserved into the output (ADR-0052);
        /// default [`MetadataPolicy::DropAll`].
        metadata_policy, with_metadata_policy: MetadataPolicy
    );
    setting!(
        /// The resolution the decoder may use, defaulting to
        /// [`DecodeScaling::FullResolution`].
        decode_scaling, with_decode_scaling: DecodeScaling
    );
    setting!(
        /// Explicit opt-in policy for AVIF-to-AVIF native planar YUV execution
        /// (ADR-0046, issue #57), defaulting to [`NativeYuvPolicy::Disabled`].
        native_yuv_policy, with_native_yuv_policy: NativeYuvPolicy
    );
    setting!(
        /// The AV1 decoder for AVIF input; default [`AvifDecoder::Dav1d`]
        /// (since 2026-11-22; every AVIF read used libaom before). A
        /// nondefault value with an input that is not AVIF is refused with
        /// [`ProcessingErrorKind::InvalidOptions`].
        avif_decoder, with_avif_decoder: AvifDecoder
    );
    setting!(
        /// The most threads the encoder may run: [`Threads::Automatic`]
        /// means the available cores (at most 256), an explicit count must
        /// be at most 256; default [`Threads::ONE`]. Each built-in encoder
        /// uses what its original can:
        ///
        /// - AVIF: libavif uses automatic tiling, and its encoded bytes can
        ///   depend on the selected thread count.
        /// - WebP: libwebp has a switch (`thread_level`), not a count. Any
        ///   count above one turns it on, and the encoder then runs one
        ///   more thread: for the second half of a lossy picture's
        ///   analysis, for the alpha plane beside the lossy picture, and
        ///   for half of the configurations a lossless search tries (level
        ///   9, and level 8 for a palette picture; the other levels try
        ///   one configuration and stay on one thread). The bytes are the
        ///   same for every count, and [`ProcessingReport::encoder_threads`]
        ///   says 2. (Until 2026-12-03 WebP output required
        ///   [`Threads::ONE`].)
        /// - JPEG XL: the encoder works on tiles and groups concurrently.
        ///   Lossy output uses at most one thread per 64x64 tile and
        ///   lossless output (since 2026-12-23) one per 256x256 group of
        ///   the image or its largest streaming DC group; a smaller image
        ///   uses one thread. The thread count does not affect the encoded
        ///   bytes.
        encoder_threads, with_encoder_threads: Threads
    );
    setting!(
        /// Engine-managed memory budget in bytes; default 2 GiB (since
        /// 2026-11-16; 1 GiB from 2026-11-15, 256 MiB before). Opaque codec
        /// scratch memory is not bounded by it; see [`ProcessingReport`].
        max_managed_bytes, with_max_managed_bytes: usize
    );
    setting!(
        /// Maximum compressed input size, checked before initializing any
        /// codec; default 64 MiB.
        max_input_bytes, with_max_input_bytes: usize
    );
    setting!(
        /// Maximum decoded input pixels; AVIF preflights coded frame
        /// dimensions; default 100 million.
        max_input_pixels, with_max_input_pixels: u64
    );
    setting!(
        /// Maximum retained encoded output bytes; default 256 MiB.
        /// WebP, PNG, JPEG and JPEG XL check while producing encoded output.
        /// AVIF first checks the codec-owned output before copying it.
        /// External backends receive the limit and the facade checks what they return.
        max_output_bytes, with_max_output_bytes: usize
    );

    /// The shared cancellation signal, if configured.
    #[must_use]
    pub fn cancellation_token(&self) -> Option<&CancellationToken> {
        self.cancellation_token.as_ref()
    }

    /// Set or clear cooperative cancellation for this image. Options cloned
    /// for a batch item share the signal. Transcoding checks the signal at
    /// stage boundaries and as decoded and transformed rows are delivered.
    /// An opaque codec call can complete before cancellation is observed.
    #[must_use]
    pub fn with_cancellation_token(mut self, token: Option<CancellationToken>) -> Self {
        self.cancellation_token = token;
        self
    }

    setting!(
        /// Optional monotonic deadline for the image, including time queued
        /// in a batch. It is checked at the same points as cancellation.
        deadline, with_deadline: Option<Instant>
    );

    /// The explicit user-requested orthogonal transform fused in `D4`
    /// (`rotation` -> `flip` -> `flop`, ADR-0055).
    pub(crate) fn user_orientation(&self) -> Orientation {
        Orientation::from_user_transform(self.rotation, self.flip, self.flop)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
/// How the decoder delivered the requested source region.
pub enum SourceAccess {
    /// The decoder produced the full frame; the engine selected the region.
    FullFrameFallback,
    /// The decoder honored a region request.
    CodecRegionRequest,
}

/// Wall-clock time per pipeline stage, measured with `std::time::Instant`.
/// These are observations of one run on one machine, not throughput claims;
/// the stages overlap only where documented on each field. Read through its
/// public fields; new fields may be added (`#[non_exhaustive]`), and since
/// 2026-11-16 it is `Clone` but not `Copy`, so that a later field need not
/// be `Copy`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct StageTimings {
    /// Option validation, container and header parsing, orientation and ICC
    /// setup, graph construction: everything before the first decoded pixel.
    pub open: Duration,
    /// Time inside the source's region reader excluding the transform
    /// callback: codec decode, reorientation and ICC conversion.
    pub decode: Duration,
    /// Transfer decode, resampling and quantization (excluding encoder row
    /// intake, which is counted under [`Self::encode`]).
    pub transform: Duration,
    /// Encoder row intake (including streaming RGB-to-YUV strip conversion for
    /// AVIF) plus finalizing the encoded output.
    pub encode: Duration,
    /// From entry to return. Today the stages run one after another inside
    /// it, so it is at least the sum of the other stages; that is an
    /// observation of this release, not a promise (a later release may
    /// overlap decoding and encoding).
    pub total: Duration,
}

/// What the decoder was asked for, what it returned and which work it
/// necessarily performed (ADR-0012, ADR-0023). Counts are pixels and rows,
/// not time. Only [`WorkCount::Exact`] values bound the work from above: a
/// codec that returns a crop may still have decoded far more. Read through
/// its public fields; new fields may be added, and since 2026-11-16 it is
/// not `Copy` (a later report of several regions or tiles need not be).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DecoderWork {
    /// The source crop in post-transform display coordinates (after source
    /// auto-orientation and any explicit rotation, flip, or flop). This is
    /// the whole post-transform image for a half-resolution JPEG decode.
    pub crop: Crop,
    /// The post-transform display rectangle the executor requested from the
    /// source. Today the filters clamp to the crop and the executor sends one
    /// request. The rectangle equals `crop` at full resolution and uses
    /// half-size coordinates when the JPEG decoder produces a smaller image.
    pub requested: Crop,
    /// The rectangle whose samples the codec adapter delivers, in the codec's
    /// own frame: stored order when the engine reorients (JPEG, WebP, PNG,
    /// AVIF; ADR-0019), upright display coordinates when the decoder applies
    /// the orientation itself (JPEG XL). Context an adapter adds
    /// to its codec call, such as the JPEG adapter's extra column on each
    /// side for chroma upsampling, is not part of it; it appears in
    /// `codec_output` and therefore in `overfetch_pixels`. Both codec
    /// rectangles use the achieved decode resolution.
    pub codec_request: Crop,
    /// The rectangle the codec actually wrote, in the same frame as
    /// `codec_request`, including alignment, filter context and full-frame
    /// fallbacks.
    pub codec_output: Crop,
    /// `codec_output` pixels beyond `codec_request`: the source overfetch.
    pub overfetch_pixels: u64,
    /// Pixels the codec reconstructed, as far as the adapter can establish.
    pub reconstructed_pixels: WorkCount,
    /// Original stored rows whose compressed data the codec parsed.
    pub entropy_rows: WorkCount,
    /// Rows the source handed to the executor. Equal to `requested.height`
    /// when no source row is decoded or delivered twice.
    pub delivered_rows: u64,
    /// Sample bytes copied between engine buffers by source wrappers; the
    /// reorientation fill and gather each copy the region once (ADR-0019).
    pub wrapper_copied_bytes: u64,
    /// The resolution policy selected in [`TransformOptions`].
    pub decode_scaling_requested: DecodeScaling,
    /// The resolution the codec actually used for this image.
    pub decode_scaling_achieved: DecodeScaling,
}

pub(crate) fn public_rect(rect: Rect) -> Crop {
    Crop {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }
}

/// The color signal that described the decoded samples when the engine
/// converted them into its linear-sRGB working space (ADR-0015, issue
/// #212). ICC and CICP are never ranked against each other: a conversion
/// either uses one signal, or uses the rendered ICC profile after checking
/// that the CICP beside it agrees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ColorSignal {
    /// The decoder's typed signal alone (sRGB, Display P3 or linear sRGB):
    /// AVIF `nclx` or a JPEG XL enum color encoding; the decoder reported no
    /// ICC profile. The same under every policy.
    Cicp,
    /// The decoder reported neither ICC nor CICP, and
    /// [`InputProfilePolicy::AssumeSrgbIfMissing`] supplied sRGB.
    AssumedSrgb,
    /// [`InputProfilePolicy::UseRenderedIcc`]: the decoder's rendered ICC
    /// profile was converted; the decoder reported no CICP beside it. A
    /// well-formed `cicp` tag inside the profile is checked as part of the
    /// profile.
    RenderedIcc,
    /// [`InputProfilePolicy::UseRenderedIcc`]: the rendered ICC profile was
    /// converted after the decoder's CICP beside it was checked and found to
    /// agree with the profile transform. Disagreement is refused with
    /// [`RefusalReason::CicpBesideIcc`]; neither signal takes precedence.
    /// No built-in reader reports CICP beside a profile since 2026-11-15
    /// (AVIF follows MIAF: the profile governs, owner decision), so this
    /// signal is kept for a reader that does.
    RenderedIccWithAgreeingCicp,
}

/// Report known materializations separately from opaque codec memory.
///
/// Read through its public fields; new fields may be added in a minor
/// release (`#[non_exhaustive]`: it cannot be constructed or exhaustively
/// destructured outside Ferrisma). `Clone` but not `Copy` since 2026-11-16,
/// so that a later field (a list of regions, a name that is not
/// `'static`) does not break callers.
///
/// ```no_run
/// # fn report(output: &ferrisma::pipeline::Output) {
/// let report = &output.report;
/// println!("{} -> {}, peak {} bytes", report.decoder_backend, report.encoder_backend, report.peak_managed_bytes);
/// # }
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ProcessingReport {
    /// How the source region was obtained.
    pub input_access: SourceAccess,
    /// Number of region requests sent to the primary input decoder.
    ///
    /// Distinct composite overlay decodes are reported separately in
    /// [`Self::overlay_decoder_requests`].
    pub decoder_requests: u32,
    /// Known full decoded frames materialized by the primary input decoder
    /// adapter.
    pub decoder_full_frame_buffers: u32,
    /// Full-frame intermediates materialized by the engine for the primary
    /// image.
    ///
    /// Budgeted linear overlay pixel buffers are reported separately in
    /// [`Self::overlay_buffer_bytes`].
    pub engine_full_frame_intermediates: u32,
    /// Engine-managed bytes materialized to apply the fused source orientation
    /// and explicit geometry transform (ADR-0019, ADR-0055). Zero when the
    /// fused transform is identity (including when source orientation and an
    /// explicit transform cancel each other) or when a streaming decoder
    /// applies a horizontal mirror in one row buffer.
    pub orientation_buffer_bytes: usize,
    /// Known pixel-frame bytes materialized by the selected encoder. libavif
    /// reports its active RGB(A) conversion strip and YUV(A) planes. Known bytes are charged to the managed budget.
    pub encoder_output_frame_bytes: usize,
    /// Peak engine-managed bytes charged against `max_managed_bytes`.
    ///
    /// With one transform thread (`Threads::ONE`) this high-water mark is
    /// deterministic for a given input and options. With multiple transform
    /// threads, worker scratch, in-flight row strips, and pooled row buffers
    /// are strictly bounded by the queue and in-flight strip windows
    /// (ADR-0022), but the exact observed peak can still vary slightly between
    /// runs depending on thread scheduling (how soon completed horizontal or
    /// output buffers recycle before the next strip allocates). Output bytes
    /// are unaffected and remain byte-identical across thread counts.
    pub peak_managed_bytes: usize,
    /// Peak engine-managed bytes retained in the batch-scoped ICC lookup-table
    /// cache across the enclosing [`Engine::transcode_batch`] call, charged
    /// against the engine's separate batch cache allowance (ADR-0004,
    /// ADR-0016, ADR-0022). Always zero for single-image [`transcode`],
    /// single-item batches, or when [`Engine::with_icc_cache_bytes`] is zero.
    pub batch_icc_cache_peak_bytes: usize,
    /// The decoder allocated memory that the engine cannot observe or bound.
    pub opaque_decoder_memory: bool,
    /// The encoder allocated memory that the engine cannot observe or bound.
    pub opaque_encoder_memory: bool,
    /// Unenforced estimate of codec-internal working memory allocated inside
    /// the decoder outside [`Self::peak_managed_bytes`] (ADR-0004, issue #48).
    ///
    /// Distinct from engine-managed allocations: this value is derived from
    /// input dimensions, bit depth, layout, thread count, and decoder mode,
    /// and is never an enforced hard cap.
    pub decoder_internal_memory: CodecMemoryEstimate,
    /// Unenforced estimate of codec-internal working memory allocated inside
    /// the encoder outside Ferrisma's direct pixel-buffer ownership (ADR-0004,
    /// issue #48), or [`CodecMemoryEstimate::Opaque`] for external encoder
    /// backends.
    ///
    /// Distinct from [`Self::peak_managed_bytes`] and
    /// [`Self::encoder_output_frame_bytes`]; never an enforced hard cap.
    pub encoder_internal_memory: CodecMemoryEstimate,
    /// Requested versus decoded source regions and the decoder's work.
    pub decoder_work: DecoderWork,
    /// The color signal the conversion into the working space used.
    pub color_signal: ColorSignal,
    /// The executor that produced the pixels.
    pub working_precision: WorkingPrecision,
    /// SIMD level of the resample kernels and why it was chosen; the `f64`
    /// reference executor always reports `Scalar` (`Ceiling`), and the 1:1
    /// sRGB identity pass-through reports `Scalar` (`Bypassed`).
    pub kernel_level: KernelLevel,
    /// Why `kernel_level` was selected.
    pub kernel_level_reason: KernelLevelReason,
    /// Encoder thread ceiling from [`TransformOptions::encoder_threads`],
    /// limited to two for built-in WebP. Built-in JPEG XL reports the
    /// number of runner workers started, or one for caller-thread encoding.
    pub encoder_threads: usize,
    /// Row-pipeline transform worker threads actually used; 1 for the
    /// sequential path and the `f64` reference. Streaming parallel JPEG
    /// decode may run its own scoped decode workers alongside these workers
    /// (ADR-0022, 2026-12-16 amendment).
    pub transform_threads: usize,
    /// The decoder that read the input and produced the source pixels
    /// (issue #217). Built-in readers: `"libjpeg-turbo"` (JPEG),
    /// `"libwebp"` (WebP), `"libjxl"` (JPEG XL), and for AVIF
    /// `"libavif/dav1d"` (the default [`AvifDecoder::Dav1d`], since
    /// 2026-11-22) or `"libavif/aom"` ([`AvifDecoder::Libaom`]; every AVIF
    /// read until 2026-11-22). Each names the original codec the reader is
    /// a port of, not the Rust package, so a renamed package does not change
    /// it (owner decision of 2026-11-16; until then the package names
    /// `"libjpeg-turbo-rs"`, `"libwebp-rs"`, `"libjxl-rs"` and
    /// `"libavif-rs/aom"`). PNG has no original: its reader is Ferrisma's
    /// own, `"ferrisma-png"` (ADR-0050). The strings are observations; new readers add
    /// new values.
    pub decoder_backend: &'static str,
    /// The encoder that wrote the output: `"libavif/aom"` (AVIF),
    /// `"libwebp"` (WebP), `"libjxl"` (JPEG XL), the ported originals as
    /// for [`Self::decoder_backend`] (the package names until 2026-11-16);
    /// Ferrisma's own `"ferrisma-png"` (PNG) and `"ferrisma-jpeg-enc"`
    /// (JPEG); or the [`EncoderBackend::name`] of an external backend (ADR-0024).
    pub encoder_backend: &'static str,
    /// Bits per sample of the decoded input, color and alpha (the larger):
    /// 8 for JPEG and WebP, 8, 10 or 12 for AVIF, 1 to 16 for PNG and JPEG XL
    /// (since 2026-11-15, ADR-0021 amendment).
    pub input_depth: u8,
    /// Bits per sample written: the input's by default, capped at what the
    /// output admits (AVIF 12, JPEG XL 16, WebP and JPEG 8; PNG holds 8 or
    /// 16 and writes deeper than 8 as 16), or the explicit depth setting. When it is below `input_depth`, `discarded` names
    /// [`Discarded::PrecisionReduced`] (since 2026-11-15).
    pub output_depth: u8,
    /// The native AVIF YUV policy requested in [`TransformOptions`] (ADR-0046,
    /// issue #57).
    pub native_yuv_policy: NativeYuvPolicy,
    /// The pixel-processing path that actually executed this image (ADR-0046,
    /// issue #57).
    pub execution_path: ExecutionPath,
    /// Known RGB(A) pixel-buffer bytes avoided by executing on a native YUV
    /// path (decoded full-frame RGB(A) buffer plus encoder RGB(A) conversion
    /// strip); zero when [`Self::execution_path`] is
    /// [`ExecutionPath::LinearRgb`].
    pub avoided_rgb_materialization_bytes: usize,
    /// The HDR policy requested in [`TransformOptions`] (ADR-0047).
    pub hdr_policy: HdrPolicy,
    /// Details of HDR-to-SDR tone mapping when it actually ran for this input,
    /// or `None` for SDR and HDR-preserved outputs (ADR-0047).
    pub hdr_tone_mapping: Option<HdrToneMappingReport>,
    /// Preserved HDR output signaling when [`HdrPolicy::Preserve`] ran on an
    /// HDR input, or `None` for SDR and tone-mapped outputs (ADR-0047).
    pub hdr_output: Option<HdrOutputReport>,
    /// The metadata preservation policy requested in [`TransformOptions`] or
    /// [`crate::recipe::Recipe`] (ADR-0052).
    pub metadata_policy: MetadataPolicy,
    /// Which sanitized metadata blocks were written into the output container
    /// (ADR-0052).
    pub preserved_metadata: PreservedMetadata,
    /// Post-downscale unsharp-mask sharpening settings that ran for this
    /// image, or `None` when sharpening was disabled (ADR-0051).
    pub sharpen: Option<SharpenOptions>,
    /// Background color applied by alpha flattening when the input carried an
    /// alpha channel, or `None` when flattening was disabled or the input was
    /// already opaque (no-op; ADR-0054).
    pub flatten: Option<FlattenOptions>,
    /// Number of composite overlay layers configured for this image (ADR-0057);
    /// `0` when compositing is disabled.
    pub composite_layers: usize,
    /// Number of distinct composite overlay decode requests needed for this
    /// image (ADR-0057); `0` when compositing is disabled.
    pub overlay_decoder_requests: u32,
    /// Engine-managed linear overlay pixel buffer bytes retained for this
    /// image's composite layers (ADR-0057); `0` when compositing is disabled.
    pub overlay_buffer_bytes: usize,
    /// Non-zero canvas padding settings that ran for this image, or `None`
    /// when padding was disabled or all four sides were zero (ADR-0056).
    pub extend: Option<ExtendOptions>,
    /// The classes of input information this transcode left out of a
    /// correct picture (ADR-0042 D2); empty when nothing was left out.
    /// Experimental; see [`Discarded`].
    pub discarded: DiscardedSet,
    /// Wall-clock observations per stage; not a performance claim.
    pub timings: StageTimings,
}

/// One encoded image and its processing report.
#[derive(Debug)]
#[non_exhaustive]
pub struct Output {
    /// Format of `bytes`.
    pub format: OutputFormat,
    /// The complete encoded file.
    pub bytes: Vec<u8>,
    /// Actual encoded dimensions, which may be smaller than requested.
    pub width: u32,
    /// Actual encoded height.
    pub height: u32,
    /// Materialization, memory, backend, and timing observations.
    pub report: ProcessingReport,
}

/// Broad failure categories a caller can match on. The message carries the
/// details; new categories may be added before a stable release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProcessingErrorKind {
    /// Options are invalid: an encoder setting outside its scale or for
    /// another output, zero limits, output geometry, a crop outside the
    /// image, or a geometry calculation that overflows.
    InvalidOptions,
    /// The input exceeds a size, pixel count, or codec work limit.
    InputLimitExceeded,
    /// The codec or color-management Cargo feature is not compiled in.
    FeatureDisabled,
    /// The input is truncated, malformed or rejected by its decoder.
    MalformedInput,
    /// The input uses a layout, alpha mode or geometric transform that is
    /// not supported yet.
    UnsupportedInput,
    /// The rendered color is missing, ambiguous, contradictory, HDR or needs
    /// a color-management transform this build cannot perform.
    UnsupportedColor,
    /// The managed-memory budget is exhausted or an allocation failed.
    ResourceExhausted,
    /// The encoded output is larger than `max_output_bytes`
    /// ([`TransformOptions::max_output_bytes`]). Since 2026-11-16; before,
    /// this was reported as [`Self::ResourceExhausted`], and the WebP and
    /// lossy JPEG XL writers' message described the memory budget. When the
    /// limit is checked (while writing or after the encoder returns) is not
    /// promised; the kind is the same either way. The command line exits
    /// with status 1 for it, as for every processing error.
    OutputLimitExceeded,
    /// The caller or output sink cancelled processing, or the deadline expired.
    Cancelled,
    /// The encoder failed.
    EncodeFailed,
    /// Reading an input file or writing an output file or sink failed with an
    /// I/O error. The underlying [`std::io::Error`] is available through
    /// [`std::error::Error::source`].
    Io,
    /// An internal invariant failed; this indicates a Ferrisma bug.
    Internal,
}

/// Why an input was refused, beyond its [`ProcessingErrorKind`] (issue
/// #212, ADR-0017 amendments of 2026-11-14 and 2026-11-15). A closed
/// vocabulary by refusal class, not one value per message: each variant
/// names one class of well-formed but unsupported input that the engine
/// detects itself, and callers match on it instead of on message text.
/// Malformed data, limits, I/O, invalid options and internal failures carry
/// no reason. New reasons may be added; an existing reason keeps its
/// meaning. Where one input meets several classes, the reason names the
/// first check that refused it (the order is documented in
/// `docs/supported-matrix.md`), not every class it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RefusalReason {
    /// The input is animated; only still images are decoded and there is no
    /// first-frame fallback. Kind: [`ProcessingErrorKind::UnsupportedInput`].
    Animation,
    /// The decoder reports neither an ICC profile nor CICP for its output,
    /// and the policy is [`InputProfilePolicy::Strict`]. A caller who knows
    /// the input is sRGB may choose
    /// [`InputProfilePolicy::AssumeSrgbIfMissing`]. Kind:
    /// [`ProcessingErrorKind::UnsupportedColor`].
    ColorSignalMissing,
    /// The decoder describes its output with an ICC profile, and the policy
    /// is not [`InputProfilePolicy::UseRenderedIcc`] (which requires the
    /// `icc` feature). Kind: [`ProcessingErrorKind::UnsupportedColor`].
    RenderedIccRequiresOptIn,
    /// Under [`InputProfilePolicy::UseRenderedIcc`], CICP beside the
    /// rendered ICC profile (the profile's own `cicp` tag, or a decoder's
    /// CICP beside it) signals HDR, cannot be checked, or disagrees with
    /// the profile; the profile is not given precedence (ADR-0015 rule 4).
    /// AVIF `nclx` beside a profile is not such evidence since 2026-11-15:
    /// MIAF gives the profile the primaries and transfer. Kind:
    /// [`ProcessingErrorKind::UnsupportedColor`].
    CicpBesideIcc,
    /// The decoder signals a PQ or HLG transfer (JPEG XL enum encoding,
    /// AVIF CICP) under [`HdrPolicy::Refuse`] (the default), or with primaries
    /// outside the supported D65 HDR gamuts (ADR-0016 rule 7, ADR-0047). Opt in
    /// to SDR tone mapping via [`HdrPolicy::ToneMapToSdr`]. A PQ/HLG `cicp`
    /// beside a rendered ICC profile is [`Self::CicpBesideIcc`] instead. Kind:
    /// [`ProcessingErrorKind::UnsupportedColor`].
    HdrTransfer,
    /// The decoder describes its output with an SDR color encoding the
    /// engine cannot convert: CICP outside sRGB, Display P3 and linear sRGB
    /// without an ICC profile. Kind:
    /// [`ProcessingErrorKind::UnsupportedColor`].
    UnsupportedColorEncoding,
    /// The policy is [`InputProfilePolicy::UseRenderedIcc`], but the
    /// decoder reports no ICC profile: untagged input, or a typed signal
    /// outside sRGB, Display P3 and linear sRGB (those three are converted
    /// as under the strict policy since 2026-11-15). Kind:
    /// [`ProcessingErrorKind::UnsupportedColor`].
    RenderedIccMissing,
    /// The AVIF container's color signals (`nclx`, ICC) contradict the AV1
    /// sequence header or libavif's parsed image. Kind:
    /// [`ProcessingErrorKind::UnsupportedColor`].
    ContradictoryColorSignals,
    /// The channel layout, sample format or YUV matrix is outside the
    /// engine's contract: CMYK/YCCK JPEG, constant-luminance BT.2020 AVIF,
    /// CMYK, float or extra channels in JPEG XL. (Grayscale JPEG XL and
    /// monochrome AVIF are accepted since 2026-11-15 and expanded to RGB,
    /// as grayscale JPEG is.) Kind: [`ProcessingErrorKind::UnsupportedInput`].
    UnsupportedLayout,
    /// The alpha channel is premultiplied (associated) or its association
    /// is unspecified; only straight alpha is processed. Kind:
    /// [`ProcessingErrorKind::UnsupportedInput`].
    AlphaAssociation,
    /// A geometric transform the engine does not apply: AVIF clean aperture
    /// (`clap`, essential or not), `imir` associated before `irot`, or an
    /// EXIF orientation outside 1 to 8. Kind:
    /// [`ProcessingErrorKind::UnsupportedInput`].
    GeometricTransform,
    /// The container marks a property of the image as essential (ISO/IEC
    /// 23008-12 section 10.2.1: a reader must understand it to process the
    /// image) and the engine does not understand it; today an unknown
    /// essential property of an AVIF item the reader uses (the primary
    /// item, grid cells, the alpha plane; ADR-0042 D1). The file is well-formed,
    /// so the kind is [`ProcessingErrorKind::UnsupportedInput`], not
    /// `MalformedInput`.
    UnsupportedEssentialProperty,
    /// Under [`InputProfilePolicy::UseRenderedIcc`], the rendered ICC
    /// profile describes another color space than the decoded channels: an
    /// RGB profile beside gray samples, or a gray (`GRAY`) profile beside
    /// RGB samples (since 2026-11-15). A gray profile beside gray samples is
    /// converted. Kind: [`ProcessingErrorKind::UnsupportedColor`].
    IccColorSpaceMismatch,
    /// Under [`NativeYuvPolicy::GammaDomainStrict`], a crop-only request on
    /// subsampled YUV (4:2:0 or 4:2:2) has an odd crop origin on a subsampled
    /// axis, which cannot preserve chroma phase without resampling (ADR-0011,
    /// ADR-0046). Kind: [`ProcessingErrorKind::UnsupportedInput`].
    ChromaPhaseRequiresResampling,
    /// Under [`NativeYuvPolicy::GammaDomainStrict`], an otherwise valid AVIF
    /// input or output option violates a native planar YUV precondition (for
    /// example non-identity orientation, embedded ICC transform, premultiplied
    /// alpha, bit-depth change, chroma-subsampling mismatch, monochrome,
    /// identity RGB matrix, or reserved chroma siting; ADR-0046). Kind:
    /// [`ProcessingErrorKind::UnsupportedInput`].
    NativeYuvPrecondition,
    /// The emitted image contains at least one non-opaque pixel (`alpha < 255`)
    /// and the selected output format has no alpha channel (such as JPEG;
    /// ADR-0042, ADR-0053). Rather than silently compositing transparency onto
    /// a background color, the pipeline refuses. Kind:
    /// [`ProcessingErrorKind::UnsupportedInput`].
    UnsupportedOutputAlpha,
}

/// Public error that never exposes backend-specific types.
///
/// When [`Self::kind`] is [`ProcessingErrorKind::Io`], the underlying
/// [`std::io::Error`] is preserved and accessible through
/// [`std::error::Error::source`].
#[derive(Debug)]
pub struct ProcessingError {
    kind: ProcessingErrorKind,
    reason: Option<RefusalReason>,
    message: String,
    source: Option<std::io::Error>,
}
impl ProcessingError {
    pub(crate) fn new(kind: ProcessingErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            reason: None,
            message: message.into(),
            source: None,
        }
    }

    pub(crate) fn io(message: impl Into<String>, source: std::io::Error) -> Self {
        Self {
            kind: ProcessingErrorKind::Io,
            reason: None,
            message: message.into(),
            source: Some(source),
        }
    }

    pub(crate) fn refused(
        kind: ProcessingErrorKind,
        reason: Option<RefusalReason>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            reason,
            ..Self::new(kind, message)
        }
    }

    /// The failure category, for programmatic handling.
    #[must_use]
    pub fn kind(&self) -> ProcessingErrorKind {
        self.kind
    }

    /// The reason of a refusal, when the engine assigns one of the
    /// documented [`RefusalReason`]s; `None` for every other error and for
    /// refusals that have no stable reason yet (message text is never
    /// stable).
    #[must_use]
    pub fn refusal_reason(&self) -> Option<RefusalReason> {
        self.reason
    }
}
impl fmt::Display for ProcessingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}
impl std::error::Error for ProcessingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_ref()
            .map(|error| error as &(dyn std::error::Error + 'static))
    }
}
impl From<EncodeError> for ProcessingError {
    fn from(value: EncodeError) -> Self {
        let kind = match value.kind() {
            EncodeErrorKind::InvalidOptions => ProcessingErrorKind::InvalidOptions,
            EncodeErrorKind::ResourceExhausted => ProcessingErrorKind::ResourceExhausted,
            EncodeErrorKind::OutputLimitExceeded => {
                return Self::new(ProcessingErrorKind::OutputLimitExceeded, value.to_string());
            }
            EncodeErrorKind::Failed => ProcessingErrorKind::EncodeFailed,
        };
        Self::new(kind, format!("encoder backend: {value}"))
    }
}
impl From<Error> for ProcessingError {
    fn from(value: Error) -> Self {
        use ProcessingErrorKind as Kind;
        let kind = match &value {
            Error::InvalidDimensions
            | Error::CoverAnchorRequiresCover
            | Error::GeometryOverflow
            | Error::OutOfBounds => Kind::InvalidOptions,
            Error::InvalidEncodeOptions => Kind::InvalidOptions,
            Error::InputPixelLimitExceeded { .. }
            | Error::MetadataInputLimitExceeded { .. }
            | Error::JpegScanLimitExceeded { .. }
            | Error::JxlFrameLimitExceeded { .. } => Kind::InputLimitExceeded,
            Error::DecodeFailed
            | Error::IncompleteDecoderOutput
            | Error::NonFinitePixelSample
            | Error::InvalidAlphaValue
            | Error::MalformedMetadata(_) => Kind::MalformedInput,
            Error::UnsupportedAlphaMode
            | Error::UnsupportedOutputAlpha
            | Error::UnsupportedCodecLayout
            | Error::UnsupportedLayout
            | Error::UnsupportedPixelOperation
            | Error::ChromaPhaseRequiresResampling
            | Error::UnsupportedAnimation
            | Error::UnsupportedImageTransform
            | Error::AvifAlphaOrientationMismatch
            | Error::UnsupportedEssentialProperty(_) => Kind::UnsupportedInput,
            Error::UnsupportedColorEncoding
            | Error::HdrTransfer
            | Error::ContradictoryColorSignals => Kind::UnsupportedColor,
            #[cfg(feature = "icc")]
            Error::CicpBesideIcc(_) | Error::RenderedIccMissing | Error::IccColorSpaceMismatch => {
                Kind::UnsupportedColor
            }
            Error::AllocationFailed | Error::ThreadSpawnFailed | Error::BudgetExceeded { .. } => {
                Kind::ResourceExhausted
            }
            Error::OutputLimitExceeded { .. } => Kind::OutputLimitExceeded,
            Error::Cancelled | Error::CallerCancelled | Error::DeadlineExceeded => Kind::Cancelled,
            Error::EncodeFailed => Kind::EncodeFailed,
            Error::IncompleteOutput | Error::PlanInvariant => Kind::Internal,
            Error::UnsupportedEncoderProfile(_) => Kind::InvalidOptions,
            Error::UnknownNode
            | Error::PixelFormatMismatch
            | Error::SourceBindingMismatch
            | Error::InvalidPlaneStride
            | Error::InvalidPlaneDimensions
            | Error::InsufficientPlaneStorage => Kind::Internal,
        };
        let reason = match &value {
            Error::UnsupportedAnimation => Some(RefusalReason::Animation),
            #[cfg(feature = "icc")]
            Error::CicpBesideIcc(_) => Some(RefusalReason::CicpBesideIcc),
            #[cfg(feature = "icc")]
            Error::RenderedIccMissing => Some(RefusalReason::RenderedIccMissing),
            #[cfg(feature = "icc")]
            Error::IccColorSpaceMismatch => Some(RefusalReason::IccColorSpaceMismatch),
            Error::HdrTransfer => Some(RefusalReason::HdrTransfer),
            Error::ContradictoryColorSignals => Some(RefusalReason::ContradictoryColorSignals),
            Error::UnsupportedEssentialProperty(_) => {
                Some(RefusalReason::UnsupportedEssentialProperty)
            }
            Error::UnsupportedLayout => Some(RefusalReason::UnsupportedLayout),
            Error::UnsupportedAlphaMode => Some(RefusalReason::AlphaAssociation),
            Error::UnsupportedOutputAlpha => Some(RefusalReason::UnsupportedOutputAlpha),
            Error::UnsupportedImageTransform | Error::AvifAlphaOrientationMismatch => {
                Some(RefusalReason::GeometricTransform)
            }
            Error::ChromaPhaseRequiresResampling => {
                Some(RefusalReason::ChromaPhaseRequiresResampling)
            }
            // `UnsupportedColorEncoding` and `UnsupportedCodecLayout` remain
            // for profile, transform and wrapper failures without a
            // documented class; the engine-internal pixel-operation errors
            // are not refusals of an input.
            _ => None,
        };
        Self::refused(kind, reason, value.to_string())
    }
}

struct ExplicitSrgb<'a> {
    decoder: Box<dyn DecodeSource + 'a>,
    info: DecoderInfo,
}
impl DecodeSource for ExplicitSrgb<'_> {
    fn info(&self) -> &DecoderInfo {
        &self.info
    }
    fn set_orientation_threads(&mut self, threads: usize) {
        self.decoder.set_orientation_threads(threads);
    }
    fn has_transposing_orientation(&self) -> bool {
        self.decoder.has_transposing_orientation()
    }
    fn streams_rows(&self) -> bool {
        self.decoder.streams_rows()
    }
    fn prepare_conversion(
        &mut self,
        expected_pixels: u64,
        budget: &MemoryBudget,
    ) -> Result<(), Error> {
        self.decoder.prepare_conversion(expected_pixels, budget)
    }
    fn set_downstream_headroom(&mut self, bytes: usize) {
        self.decoder.set_downstream_headroom(bytes);
    }
    fn read_region(
        &mut self,
        rect: Rect,
        budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        self.decoder.read_region(rect, budget, sink)
    }
}

struct HalfScaleGeometry {
    original_crop: Rect,
    target: Size,
}

fn resolve_target(crop: Rect, geometry: &OutputGeometry) -> Result<(Rect, Size), Error> {
    match geometry {
        OutputGeometry::Exact { width, height } => Ok((crop, Size::new(*width, *height)?)),
        OutputGeometry::Resize(resize) => crate::resize_geometry::resolve(crop, resize),
    }
}

#[cfg(feature = "jpeg-read")]
fn jpeg_half_geometry(
    source: &crate::codecs::jpeg::JpegSource<'_>,
    options: &TransformOptions,
) -> Result<Option<HalfScaleGeometry>, Error> {
    let effective_orientation = source.orientation().compose(options.user_orientation());
    let upright = effective_orientation.display_size(source.info().size)?;
    let frame = Rect::new(0, 0, upright.width, upright.height)?;
    // Let the usual full-resolution path report an invalid geometry. The
    // opt-in must not change its precedence relative to color or input limits.
    let Ok((crop, target)) = resolve_target(frame, &options.geometry) else {
        return Ok(None);
    };
    Ok(
        (crop == frame && target.width <= frame.width / 4 && target.height <= frame.height / 4)
            .then_some(HalfScaleGeometry {
                original_crop: frame,
                target,
            }),
    )
}

struct OpenedSource<'a> {
    source: Box<dyn DecodeSource + 'a>,
    half_scale: Option<HalfScaleGeometry>,
}

fn open_transform_source<'a>(
    bytes: &'a [u8],
    format: ImageFormat,
    options: &TransformOptions,
) -> Result<OpenedSource<'a>, ProcessingError> {
    #[cfg(feature = "jpeg-read")]
    if format == ImageFormat::Jpeg
        && options.decode_scaling == DecodeScaling::JpegHalf
        && options.crop.is_none()
    {
        let mut source = crate::codecs::jpeg::JpegSource::new(bytes)?;
        let half_scale = jpeg_half_geometry(&source, options)?.filter(|_| source.try_half_scale());
        return Ok(OpenedSource {
            source: Box::new(source),
            half_scale,
        });
    }
    Ok(OpenedSource {
        source: open_source(
            bytes,
            format,
            options.max_input_pixels,
            options.avif_decoder,
            options.hdr_policy.allows_hdr_input(),
        )?,
        half_scale: None,
    })
}

pub(crate) fn open_source<'a>(
    bytes: &'a [u8],
    format: ImageFormat,
    max_pixels: u64,
    avif_decoder: AvifDecoder,
    allow_hdr: bool,
) -> Result<Box<dyn DecodeSource + 'a>, ProcessingError> {
    #[cfg(not(any(
        feature = "avif-read",
        feature = "webp-read",
        feature = "png-read",
        feature = "jpeg-xl-read"
    )))]
    let _ = max_pixels;
    #[cfg(not(feature = "avif-read"))]
    let _ = avif_decoder;
    #[cfg(not(feature = "jpeg-xl-read"))]
    let _ = allow_hdr;
    match format {
        ImageFormat::Jpeg => {
            #[cfg(feature = "jpeg-read")]
            {
                Ok(Box::new(crate::codecs::jpeg::JpegSource::new(bytes)?))
            }
            #[cfg(not(feature = "jpeg-read"))]
            {
                let _ = bytes;
                Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the jpeg-read Cargo feature",
                ))
            }
        }
        ImageFormat::WebP => {
            #[cfg(feature = "webp-read")]
            {
                Ok(Box::new(crate::codecs::webp::WebpSource::new_bounded(
                    bytes, max_pixels,
                )?))
            }
            #[cfg(not(feature = "webp-read"))]
            {
                let _ = bytes;
                Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the webp-read Cargo feature",
                ))
            }
        }
        ImageFormat::Png => {
            #[cfg(feature = "png-read")]
            {
                Ok(Box::new(crate::codecs::png::PngSource::new_bounded(
                    bytes, max_pixels,
                )?))
            }
            #[cfg(not(feature = "png-read"))]
            {
                let _ = bytes;
                Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the png-read Cargo feature",
                ))
            }
        }
        ImageFormat::JpegXl => {
            #[cfg(feature = "jpeg-xl-read")]
            {
                Ok(Box::new(
                    crate::codecs::jxl::JxlSource::new_bounded_with_hdr(
                        bytes, max_pixels, allow_hdr,
                    )?,
                ))
            }
            #[cfg(not(feature = "jpeg-xl-read"))]
            {
                let _ = bytes;
                Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the jpeg-xl-read Cargo feature",
                ))
            }
        }
        ImageFormat::Avif => {
            #[cfg(feature = "avif-read")]
            {
                Ok(Box::new(crate::codecs::avif::AvifSource::new_bounded(
                    bytes,
                    max_pixels,
                    avif_decoder,
                )?))
            }
            #[cfg(not(feature = "avif-read"))]
            {
                let _ = bytes;
                Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the avif-read Cargo feature",
                ))
            }
        }
    }
}

/// The name reported in [`ProcessingReport::decoder_backend`] for the reader
/// that [`open_source`] opens for `format`, with the AV1 decoder chosen for
/// AVIF; only called after that reader was opened, so the name always
/// belongs to a compiled backend.
pub(crate) fn decoder_backend(format: ImageFormat, avif_decoder: AvifDecoder) -> &'static str {
    match format {
        ImageFormat::Jpeg => "libjpeg-turbo",
        ImageFormat::WebP => "libwebp",
        ImageFormat::Png => "ferrisma-png",
        ImageFormat::JpegXl => "libjxl",
        ImageFormat::Avif => match avif_decoder {
            AvifDecoder::Dav1d => "libavif/dav1d",
            AvifDecoder::Libaom => "libavif/aom",
        },
    }
}

/// Limits [`inspect`] applies before and after parsing a header, in the
/// construction style of [`TransformOptions`] (since 2026-11-16; public
/// fields before).
///
/// ```
/// use ferrisma::pipeline::InspectionLimits;
///
/// let limits = InspectionLimits::default().with_max_input_pixels(50_000_000);
/// assert_eq!(limits.max_input_pixels(), 50_000_000);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct InspectionLimits {
    max_input_bytes: usize,
    max_input_pixels: u64,
}

impl Default for InspectionLimits {
    /// The input limits of [`TransformOptions::new`]: 64 MiB and 100
    /// million pixels.
    fn default() -> Self {
        Self {
            max_input_bytes: TransformOptions::DEFAULT_MAX_INPUT_BYTES,
            max_input_pixels: TransformOptions::DEFAULT_MAX_INPUT_PIXELS,
        }
    }
}

impl InspectionLimits {
    setting!(
        /// Maximum compressed input size in bytes; must be nonzero.
        max_input_bytes, with_max_input_bytes: usize
    );
    setting!(
        /// Maximum stored pixel count; must be nonzero.
        max_input_pixels, with_max_input_pixels: u64
    );
}

/// Metadata [`inspect`] reads for the samples a decoder emits, before any
/// profile assumption or color transform. Dimensions distinguish stored from
/// upright display coordinates; ICC and CICP are evidence, not a conversion.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ImageMetadata {
    /// Coded width before orientation.
    pub stored_width: u32,
    /// Coded height before orientation.
    pub stored_height: u32,
    /// Upright display width after orientation.
    pub width: u32,
    /// Upright display height after orientation.
    pub height: u32,
    /// The decoder emits an alpha channel.
    pub has_alpha: bool,
    /// ICC profile describing the decoder's emitted samples, if any.
    pub rendered_icc: Option<Vec<u8>>,
    /// CICP of the emitted samples, if any (a [`Cicp`] since 2026-11-16;
    /// `[u8; 4]` before).
    pub rendered_cicp: Option<Cicp>,
}

/// Coding-independent code points (ITU-T H.273) that describe decoded
/// samples, as a decoder reports them in [`ImageMetadata::rendered_cicp`]:
/// evidence, not a conversion. Named fields since 2026-11-16 (problem 8 of
/// ADR-0040; a `[u8; 4]` of primaries, transfer, matrix and full range
/// before); `#[non_exhaustive]`, so it cannot be constructed outside
/// Ferrisma and may gain fields.
///
/// ```no_run
/// # fn show(metadata: &ferrisma::pipeline::ImageMetadata) {
/// if let Some(cicp) = metadata.rendered_cicp {
///     let srgb = cicp.color_primaries == 1 && cicp.transfer_characteristics == 13;
///     println!("sRGB: {srgb}, full range: {}", cicp.full_range);
/// }
/// # }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Cicp {
    /// `ColourPrimaries` (H.273 table 2): 1 is BT.709/sRGB, 12 Display P3.
    pub color_primaries: u8,
    /// `TransferCharacteristics` (H.273 table 3): 13 is sRGB, 8 linear,
    /// 16 PQ, 18 HLG.
    pub transfer_characteristics: u8,
    /// `MatrixCoefficients` (H.273 table 4): 0 is identity (RGB).
    pub matrix_coefficients: u8,
    /// `VideoFullRangeFlag`: full-range samples.
    pub full_range: bool,
}

impl Cicp {
    /// The engine's internal order: primaries, transfer, matrix, full range.
    fn from_codes([primaries, transfer, matrix, full_range]: [u8; 4]) -> Self {
        Self {
            color_primaries: primaries,
            transfer_characteristics: transfer,
            matrix_coefficients: matrix,
            full_range: full_range != 0,
        }
    }
}

/// Inspect JPEG, WebP or PNG headers without requesting pixel decoding. Other
/// formats return [`ProcessingErrorKind::UnsupportedInput`]. Limits do not
/// bound opaque codec allocations, and a valid header does not guarantee a
/// complete decodable image or a supported output color. The JPEG scan
/// budget is enforced during pixel decoding.
///
/// # Errors
/// Returns an error for invalid limits, unsupported formats, missing codec
/// features, malformed headers, or an exceeded input limit; a caught panic
/// as [`ProcessingErrorKind::Internal`], as for [`transcode`].
pub fn inspect(
    encoded: &[u8],
    format: ImageFormat,
    limits: &InspectionLimits,
) -> Result<ImageMetadata, ProcessingError> {
    contain_panic(|| inspect_headers(encoded, format, limits))
}

fn inspect_headers(
    encoded: &[u8],
    format: ImageFormat,
    limits: &InspectionLimits,
) -> Result<ImageMetadata, ProcessingError> {
    if limits.max_input_bytes == 0 || limits.max_input_pixels == 0 {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "input byte/pixel limits must be nonzero",
        ));
    }
    if encoded.len() > limits.max_input_bytes {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InputLimitExceeded,
            "compressed image exceeds max_input_bytes",
        ));
    }
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Png
    ) {
        return Err(ProcessingError::new(
            ProcessingErrorKind::UnsupportedInput,
            "header inspection supports JPEG, WebP and PNG",
        ));
    }
    // Header inspection reads JPEG, WebP and PNG only; no AV1 decoder runs.
    let source = open_source(
        encoded,
        format,
        limits.max_input_pixels,
        AvifDecoder::default(),
        false,
    )?;
    let info = source.info();
    let stored = info.size;
    crate::geometry::check_pixel_limit(
        u64::from(stored.width) * u64::from(stored.height),
        limits.max_input_pixels,
    )?;
    let display = source.orientation().display_size(stored)?;
    Ok(ImageMetadata {
        stored_width: stored.width,
        stored_height: stored.height,
        width: display.width,
        height: display.height,
        has_alpha: matches!(
            info.layout,
            crate::decoder::ChannelLayout::Rgba | crate::decoder::ChannelLayout::GrayAlpha
        ),
        rendered_icc: info.rendered_icc.clone(),
        rendered_cicp: info.rendered_cicp.map(Cicp::from_codes),
    })
}

/// Convert one input to the output of `options` (AVIF, WebP, PNG, JPEG or
/// JPEG XL, [`TransformOptions::output`]) at the size of
/// [`TransformOptions::geometry`]: exact, or aspect-aware thumbnail
/// geometry (ADR-0034). Quality and profile constraints are enforced before
/// executing a pixel transform. The encoder's known input frames are
/// reserved in the managed budget and reported. Today the executor requests
/// one decoder region for the output
/// ([`ProcessingReport::decoder_requests`] reports how many it sent); that
/// describes this release, not a promise.
///
/// ```no_run
/// use ferrisma::pipeline::{
///     ImageFormat, InputProfilePolicy, OutputGeometry, OutputSettings, ResizeOptions,
///     TransformOptions, WebpOptions, transcode,
/// };
///
/// let jpeg = std::fs::read("photo.jpg")?;
/// let options = TransformOptions::new(OutputGeometry::Resize(ResizeOptions::default().with_width(320)))
///     .with_output(OutputSettings::WebP(WebpOptions::default()))
///     .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
/// let output = transcode(&jpeg, ImageFormat::Jpeg, &options)?;
/// std::fs::write("thumbnail.webp", &output.bytes)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
/// Returns an error for unsupported codec features, ambiguous profiles,
/// invalid geometry/options, an exceeded input limit, memory exhaustion, or
/// encoder failures. JPEG pixel decoding permits up to 100 scans. A panic
/// inside the engine, a codec or an encoder backend does not unwind out of
/// this function or any other entry point: it is returned as
/// [`ProcessingErrorKind::Internal`] (since 2026-11-16; with
/// `panic = "abort"` the process aborts instead).
pub fn transcode(
    encoded: &[u8],
    format: ImageFormat,
    options: &TransformOptions,
) -> Result<Output, ProcessingError> {
    guarded_run(encoded, format, options, None)
}

/// [`transcode`] with another encoder (ADR-0024): the same decode, color,
/// crop, resample and quantization, then the output rows go to `backend`
/// instead of the built-in sink. The output settings and the encoder
/// threads are passed to the backend in an [`EncodeRequest`]; the backend
/// validates them on its own scale and refuses what it cannot honor.
///
/// # Errors
/// As [`transcode`], plus the backend's errors, mapped to their
/// [`ProcessingErrorKind`].
pub fn transcode_with(
    encoded: &[u8],
    format: ImageFormat,
    options: &TransformOptions,
    backend: &dyn EncoderBackend,
) -> Result<Output, ProcessingError> {
    guarded_run(encoded, format, options, Some(backend))
}

/// The panic boundary of the public entry points (ADR-0040 amendment of
/// 2026-11-16, working decision, delegated, revisable by the owner): a panic
/// inside `body` is returned as [`ProcessingErrorKind::Internal`] instead of
/// unwinding into the caller. A panic is still a defect; this only keeps it
/// from taking the caller's thread (or a whole batch) with it. Under
/// `panic = "abort"` nothing unwinds and the process aborts, as before.
///
/// Why `AssertUnwindSafe` is sound here, that is, why nothing observed after
/// the catch can be inconsistent:
/// - Everything `run` and `inspect` mutate is created inside the call and
///   dropped while unwinding: the `MemoryBudget` (one per call, never shared
///   between calls or batch items), its reservations (released by `Drop`),
///   the graph, the sink, the decoder and encoder contexts, and the scoped
///   transform workers (`std::thread::scope` joins them and re-raises a
///   worker's panic on this thread, where it is caught). No budget accounting
///   outlives the call, so a later call starts from a fresh budget.
/// - What the caller passes in is read-only to the engine: the input bytes,
///   the options (borrowed) and `&dyn EncoderBackend`. The engine holds no lock
///   or counter of its own across the boundary that a panic could leave
///   poisoned or half-updated (the batch's result slots are written only
///   after the catch, with the item's result).
/// - Process-wide state is one-time initialization only: `OnceLock` tables
///   (the resample tables, the kernels' detected ISA level), which a panic
///   during initialization leaves uninitialized for the next caller to
///   retry, and the codec ports' once-initialized dispatch tables. A panic
///   that would have to cross the AVIF port's C-ABI `pthread_once` does not
///   unwind through it; the process aborts there instead of being caught.
/// - Not covered: the state of a caller-supplied [`EncoderBackend`] after
///   its own panic is the backend's concern; in a batch the same backend
///   serves the other items.
pub(crate) fn contain_panic<T>(
    body: impl FnOnce() -> Result<T, ProcessingError>,
) -> Result<T, ProcessingError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)).unwrap_or_else(|payload| {
        let detail = payload
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
        Err(ProcessingError::new(
            ProcessingErrorKind::Internal,
            match detail {
                Some(detail) => {
                    format!(
                        "a panic was caught inside ferrisma (a defect, please report it): {detail}"
                    )
                }
                None => {
                    "a panic was caught inside ferrisma (a defect, please report it)".to_owned()
                }
            },
        ))
    })
}

/// [`run`] behind the panic boundary of the public entry points.
fn guarded_run(
    encoded: &[u8],
    format: ImageFormat,
    options: &TransformOptions,
    backend: Option<&dyn EncoderBackend>,
) -> Result<Output, ProcessingError> {
    contain_panic(|| {
        run(
            encoded,
            format,
            options,
            backend,
            #[cfg(feature = "icc")]
            None,
        )
    })
}

/// Thread counts above 256 are invalid everywhere, in a batch too (owner
/// decision of 2026-11-15: an option is refused rather than ignored); the
/// resolved transform and encoder threads.
fn validate_thread_counts(options: &TransformOptions) -> Result<(usize, usize), ProcessingError> {
    Ok((
        options.transform_threads.resolve()?,
        options.encoder_threads.resolve()?,
    ))
}

/// Finished encode output plus internal accounting details used to compute
/// [`ProcessingReport::encoder_internal_memory`].
pub(crate) struct FinishedEncode {
    pub(crate) image: EncodedImage,
    pub(crate) encoder_threads: usize,
    pub(crate) is_builtin: bool,
    pub(crate) actual_has_alpha: Option<bool>,
    pub(crate) jxl_codec_internal_bytes: Option<usize>,
    /// Optional per-block `(exif_written, xmp_written)` cap override for
    /// formats with smaller container segment limits (such as JPEG 64 KiB APP1).
    pub(crate) metadata_written_override: Option<(bool, bool)>,
}

/// The output side of one transcode: the built-in sink or a backend's.
pub(crate) enum Sink<'b> {
    #[cfg(feature = "webp-write")]
    WebP(Box<WebpSink>),
    #[cfg(feature = "png-write")]
    Png(Box<PngSink>),
    #[cfg(feature = "jpeg-write")]
    Jpeg(Box<JpegSink>),
    #[cfg(feature = "jpeg-xl-write")]
    JpegXl(Box<JxlSink>),
    Backend {
        encoder: Box<dyn RowEncoder + 'b>,
        /// The backend error that stopped the pipeline, if any; the
        /// executor only carries the internal `Error`.
        failure: Option<EncodeError>,
        // Kept after the encoder so dropping a partial sink releases its
        // pixel storage before its reservation.
        frame_reservation: ExternalReservation,
    },
}

impl Sink<'_> {
    pub(crate) fn write_row(&mut self, y: u32, row: OutputRow<'_>) -> Result<(), Error> {
        match (self, row) {
            #[cfg(feature = "webp-write")]
            (Self::WebP(sink), OutputRow::U8(row)) => sink.write_row(y, row),
            #[cfg(feature = "png-write")]
            (Self::Png(sink), row) => sink.write_output_row(y, row),
            #[cfg(feature = "jpeg-write")]
            (Self::Jpeg(sink), OutputRow::U8(row)) => sink.write_row(y, row),
            #[cfg(feature = "jpeg-xl-write")]
            (Self::JpegXl(sink), row) => sink.write_output_row(y, row),
            (
                Self::Backend {
                    encoder, failure, ..
                },
                row,
            ) => match row {
                OutputRow::U8(row) => encoder.write_row(y, row),
                OutputRow::U16(row) => encoder.write_row_u16(y, row),
            }
            .map_err(|error| {
                *failure = Some(error);
                Error::EncodeFailed
            }),
            // A built-in sink receives rows only at a depth it admits.
            #[allow(unreachable_patterns)]
            _ => Err(Error::IncompleteOutput),
        }
    }

    /// The backend error behind `error`, if the backend caused it.
    pub(crate) fn explain(&mut self, error: Error) -> ProcessingError {
        match self {
            Self::Backend { failure, .. } if failure.is_some() => failure
                .take()
                .map_or_else(|| error.into(), ProcessingError::from),
            Self::Backend { .. } => error.into(),
            #[cfg(feature = "webp-write")]
            Self::WebP(_) => error.into(),
            #[cfg(feature = "png-write")]
            Self::Png(_) => error.into(),
            #[cfg(feature = "jpeg-write")]
            Self::Jpeg(_) => error.into(),
            #[cfg(feature = "jpeg-xl-write")]
            Self::JpegXl(_) => error.into(),
        }
    }

    pub(crate) fn finish(self, threads: usize) -> Result<FinishedEncode, ProcessingError> {
        match self {
            #[cfg(feature = "webp-write")]
            Self::WebP(sink) => {
                let (image, has_alpha) = sink.finish_with_alpha()?;
                Ok(FinishedEncode {
                    image,
                    encoder_threads: threads,
                    is_builtin: true,
                    actual_has_alpha: Some(has_alpha),
                    jxl_codec_internal_bytes: None,
                    metadata_written_override: None,
                })
            }
            #[cfg(feature = "png-write")]
            Self::Png(sink) => {
                let (image, has_alpha) = sink.finish()?;
                Ok(FinishedEncode {
                    image,
                    encoder_threads: PngSink::MAX_THREADS,
                    is_builtin: true,
                    actual_has_alpha: Some(has_alpha),
                    jxl_codec_internal_bytes: None,
                    metadata_written_override: None,
                })
            }
            #[cfg(feature = "jpeg-write")]
            Self::Jpeg(sink) => {
                let (image, meta_written) = sink.finish()?;
                Ok(FinishedEncode {
                    image,
                    encoder_threads: JpegSink::MAX_THREADS,
                    is_builtin: true,
                    actual_has_alpha: Some(false),
                    jxl_codec_internal_bytes: None,
                    metadata_written_override: Some(meta_written),
                })
            }
            #[cfg(feature = "jpeg-xl-write")]
            Self::JpegXl(sink) => {
                let (image, actual_threads, codec_internal_bytes) = sink.finish_with_threads()?;
                Ok(FinishedEncode {
                    image,
                    encoder_threads: actual_threads,
                    is_builtin: true,
                    actual_has_alpha: None,
                    jxl_codec_internal_bytes: Some(codec_internal_bytes),
                    metadata_written_override: None,
                })
            }
            Self::Backend {
                encoder,
                frame_reservation,
                ..
            } => {
                let image = encoder.finish()?;
                drop(frame_reservation);
                Ok(FinishedEncode {
                    image,
                    encoder_threads: threads,
                    is_builtin: false,
                    actual_has_alpha: None,
                    jxl_codec_internal_bytes: None,
                    metadata_written_override: None,
                })
            }
        }
    }
}

/// Parameters for opening an output sink for one target (`transcode` or `recipe`, #544).
#[derive(Clone, Copy)]
pub(crate) struct OutputSinkRequest<'a, 'b> {
    pub(crate) options: &'a TransformOptions,
    pub(crate) target_size: Size,
    pub(crate) output_depth: u8,
    pub(crate) transparent: bool,
    #[cfg_attr(not(feature = "png-write"), allow(dead_code))]
    pub(crate) grayscale: bool,
    pub(crate) encoder_threads: usize,
    pub(crate) concurrent_row_producer: bool,
    pub(crate) hdr_output: Option<crate::hdr::HdrOutputSignal>,
    pub(crate) metadata: Option<&'a std::sync::Arc<crate::metadata::SanitizedMetadata>>,
    pub(crate) backend: Option<&'b dyn EncoderBackend>,
    pub(crate) budget: &'a MemoryBudget,
}

/// Human-readable backend name for reports and encoder memory estimates (#544).
pub(crate) fn encoder_backend_name(
    format: OutputFormat,
    backend: Option<&dyn EncoderBackend>,
) -> &'static str {
    backend.map_or(
        match format {
            OutputFormat::Avif => "libavif/aom",
            OutputFormat::WebP => "libwebp",
            OutputFormat::Png => "ferrisma-png",
            OutputFormat::Jpeg => "ferrisma-jpeg-enc",
            OutputFormat::JpegXl => "libjxl",
        },
        EncoderBackend::name,
    )
}

/// Open the output sink for one target, reserving any known backend frame
/// materialization under `request.budget` before decoding begins (#544).
pub(crate) fn open_output_sink<'b>(
    request: OutputSinkRequest<'_, 'b>,
) -> Result<Sink<'b>, ProcessingError> {
    let output_format = request.options.output.format();
    match request.backend {
        None => match output_format {
            // With `avif-write` the AOM writer is the backend above.
            OutputFormat::Avif => Err(ProcessingError::new(
                ProcessingErrorKind::FeatureDisabled,
                "enable the avif-write Cargo feature",
            )),
            OutputFormat::WebP => {
                #[cfg(feature = "webp-write")]
                {
                    Ok(Sink::WebP(Box::new(
                        WebpSink::new_for_alpha(
                            request.target_size,
                            request.options,
                            request.encoder_threads,
                            request.transparent,
                            request.budget,
                        )?
                        .with_metadata(request.metadata.cloned()),
                    )))
                }
                #[cfg(not(feature = "webp-write"))]
                {
                    Err(ProcessingError::new(
                        ProcessingErrorKind::FeatureDisabled,
                        "enable the webp-write Cargo feature",
                    ))
                }
            }
            OutputFormat::Png => {
                #[cfg(feature = "png-write")]
                {
                    Ok(Sink::Png(Box::new(PngSink::new(
                        request.target_size,
                        request.options,
                        request.output_depth,
                        request.transparent,
                        request.grayscale,
                        request.hdr_output,
                        request.metadata.map(std::sync::Arc::as_ref),
                    )?)))
                }
                #[cfg(not(feature = "png-write"))]
                {
                    Err(ProcessingError::new(
                        ProcessingErrorKind::FeatureDisabled,
                        "enable the png-write Cargo feature",
                    ))
                }
            }
            OutputFormat::Jpeg => {
                #[cfg(feature = "jpeg-write")]
                {
                    Ok(Sink::Jpeg(Box::new(JpegSink::new(
                        request.target_size,
                        request.options,
                        request.metadata.map(std::sync::Arc::as_ref),
                        request.budget,
                    )?)))
                }
                #[cfg(not(feature = "jpeg-write"))]
                {
                    Err(ProcessingError::new(
                        ProcessingErrorKind::FeatureDisabled,
                        "enable the jpeg-write Cargo feature",
                    ))
                }
            }
            OutputFormat::JpegXl => {
                #[cfg(feature = "jpeg-xl-write")]
                {
                    Ok(Sink::JpegXl(Box::new(
                        JxlSink::with_depth(
                            request.target_size,
                            request.options,
                            request.budget,
                            request.output_depth,
                            request.transparent,
                        )?
                        .with_encoder_threads(request.encoder_threads)
                        .with_hdr_output(request.hdr_output)
                        .with_metadata(request.metadata.cloned()),
                    )))
                }
                #[cfg(not(feature = "jpeg-xl-write"))]
                {
                    Err(ProcessingError::new(
                        ProcessingErrorKind::FeatureDisabled,
                        "enable the jpeg-xl-write Cargo feature",
                    ))
                }
            }
        },
        Some(backend) => open_backend_sink(backend, request),
    }
}

fn open_backend_sink<'b>(
    backend: &'b dyn EncoderBackend,
    request: OutputSinkRequest<'_, 'b>,
) -> Result<Sink<'b>, ProcessingError> {
    let encode_request = EncodeRequest {
        output: request.options.output.clone(),
        width: request.target_size.width,
        height: request.target_size.height,
        has_alpha: request.transparent,
        depth: request.output_depth,
        threads: request.encoder_threads,
        max_output_bytes: request.options.max_output_bytes,
        concurrent_row_producer: request.concurrent_row_producer,
        hdr_output: request.hdr_output,
        metadata: backend
            .supports_metadata()
            .then(|| request.metadata.cloned())
            .flatten(),
    };
    let frame_reservation = request
        .budget
        .reserve_external(backend.required_frame_bytes(&encode_request)?)?;
    Ok(Sink::Backend {
        encoder: backend.begin(&encode_request)?,
        failure: None,
        frame_reservation,
    })
}

/// Parameters for finalizing an output sink and enforcing format and byte
/// limits (#544).
#[derive(Clone, Copy)]
pub(crate) struct FinishSinkParams<'a> {
    pub(crate) output: &'a OutputSettings,
    pub(crate) encoder_backend: &'static str,
    pub(crate) target_size: Size,
    pub(crate) transparent: bool,
    pub(crate) output_depth: u8,
    pub(crate) encoder_threads: usize,
    pub(crate) max_output_bytes: usize,
    pub(crate) control: &'a ProcessingControl<'a>,
}

/// Validated output produced by [`finish_output_sink`] (#544).
pub(crate) struct CompletedEncode {
    pub(crate) image: EncodedImage,
    pub(crate) encoder_threads: usize,
    pub(crate) encoder_internal_memory: CodecMemoryEstimate,
    pub(crate) encode_elapsed: Duration,
    pub(crate) metadata_written_override: Option<(bool, bool)>,
}

/// Finalize `output_sink`, estimate codec-internal encoder memory, check
/// cancellation, and verify output format and `max_output_bytes` (#544).
pub(crate) fn finish_output_sink(
    output_sink: Sink<'_>,
    params: FinishSinkParams<'_>,
) -> Result<CompletedEncode, ProcessingError> {
    let encode_started = Instant::now();
    let finished_encode = output_sink.finish(params.encoder_threads)?;
    let encoder_internal_memory = estimate_encoder_internal_memory(EncoderMemoryContext {
        output: params.output,
        encoder_backend: params.encoder_backend,
        is_builtin: finished_encode.is_builtin,
        width: params.target_size.width,
        height: params.target_size.height,
        has_alpha: finished_encode
            .actual_has_alpha
            .unwrap_or(params.transparent),
        depth: params.output_depth,
        encoder_threads: finished_encode.encoder_threads,
        jxl_codec_internal_bytes: finished_encode.jxl_codec_internal_bytes,
    });
    let encoded_image = finished_encode.image;
    let encoder_threads = finished_encode.encoder_threads;
    let metadata_written_override = finished_encode.metadata_written_override;
    params.control.check()?;
    if encoded_image.format != params.output.format() {
        return Err(ProcessingError::new(
            ProcessingErrorKind::EncodeFailed,
            "encoder backend returned a different output format",
        ));
    }
    if encoded_image.bytes.len() > params.max_output_bytes {
        return Err(Error::OutputLimitExceeded {
            needed: encoded_image.bytes.len(),
            limit: params.max_output_bytes,
        }
        .into());
    }
    Ok(CompletedEncode {
        image: encoded_image,
        encoder_threads,
        encoder_internal_memory,
        encode_elapsed: encode_started.elapsed(),
        metadata_written_override,
    })
}

/// Shared fields for constructing a [`ProcessingReport`] across `transcode`,
/// `recipe`, and `native_yuv` (#544).
pub(crate) struct ProcessingReportParams {
    pub(crate) input_access: SourceAccess,
    pub(crate) decoder_requests: u32,
    pub(crate) decoder_full_frame_buffers: u32,
    pub(crate) engine_full_frame_intermediates: u32,
    pub(crate) orientation_buffer_bytes: usize,
    pub(crate) encoder_output_frame_bytes: usize,
    pub(crate) peak_managed_bytes: usize,
    pub(crate) opaque_decoder_memory: bool,
    pub(crate) opaque_encoder_memory: bool,
    pub(crate) decoder_internal_memory: CodecMemoryEstimate,
    pub(crate) encoder_internal_memory: CodecMemoryEstimate,
    pub(crate) decoder_work: DecoderWork,
    pub(crate) color_signal: ColorSignal,
    pub(crate) working_precision: WorkingPrecision,
    pub(crate) kernel_level: KernelLevel,
    pub(crate) kernel_level_reason: KernelLevelReason,
    pub(crate) encoder_threads: usize,
    pub(crate) transform_threads: usize,
    pub(crate) decoder_backend: &'static str,
    pub(crate) encoder_backend: &'static str,
    pub(crate) input_depth: u8,
    pub(crate) output_depth: u8,
    pub(crate) native_yuv_policy: NativeYuvPolicy,
    pub(crate) execution_path: ExecutionPath,
    pub(crate) avoided_rgb_materialization_bytes: usize,
    pub(crate) hdr_policy: HdrPolicy,
    pub(crate) hdr_tone_mapping: Option<HdrToneMappingReport>,
    pub(crate) hdr_output: Option<HdrOutputReport>,
    pub(crate) metadata_policy: MetadataPolicy,
    pub(crate) preserved_metadata: PreservedMetadata,
    pub(crate) sharpen: Option<SharpenOptions>,
    pub(crate) flatten: Option<FlattenOptions>,
    pub(crate) composite_layers: usize,
    pub(crate) overlay_decoder_requests: u32,
    pub(crate) overlay_buffer_bytes: usize,
    pub(crate) extend: Option<ExtendOptions>,
    pub(crate) discarded: DiscardedSet,
    pub(crate) timings: StageTimings,
}

/// Construct a [`ProcessingReport`] from explicit fields (single constructor
/// shared by `transcode`, `recipe`, and `native_yuv`, #544).
pub(crate) fn build_processing_report(params: ProcessingReportParams) -> ProcessingReport {
    ProcessingReport {
        input_access: params.input_access,
        decoder_requests: params.decoder_requests,
        decoder_full_frame_buffers: params.decoder_full_frame_buffers,
        engine_full_frame_intermediates: params.engine_full_frame_intermediates,
        orientation_buffer_bytes: params.orientation_buffer_bytes,
        encoder_output_frame_bytes: params.encoder_output_frame_bytes,
        peak_managed_bytes: params.peak_managed_bytes,
        batch_icc_cache_peak_bytes: 0,
        opaque_decoder_memory: params.opaque_decoder_memory,
        opaque_encoder_memory: params.opaque_encoder_memory,
        decoder_internal_memory: params.decoder_internal_memory,
        encoder_internal_memory: params.encoder_internal_memory,
        decoder_work: params.decoder_work,
        color_signal: params.color_signal,
        working_precision: params.working_precision,
        kernel_level: params.kernel_level,
        kernel_level_reason: params.kernel_level_reason,
        encoder_threads: params.encoder_threads,
        transform_threads: params.transform_threads,
        decoder_backend: params.decoder_backend,
        encoder_backend: params.encoder_backend,
        input_depth: params.input_depth,
        output_depth: params.output_depth,
        native_yuv_policy: params.native_yuv_policy,
        execution_path: params.execution_path,
        avoided_rgb_materialization_bytes: params.avoided_rgb_materialization_bytes,
        hdr_policy: params.hdr_policy,
        hdr_tone_mapping: params.hdr_tone_mapping,
        hdr_output: params.hdr_output,
        metadata_policy: params.metadata_policy,
        preserved_metadata: params.preserved_metadata,
        sharpen: params.sharpen,
        flatten: params.flatten,
        composite_layers: params.composite_layers,
        overlay_decoder_requests: params.overlay_decoder_requests,
        overlay_buffer_bytes: params.overlay_buffer_bytes,
        extend: params.extend,
        discarded: params.discarded,
        timings: params.timings,
    }
}

/// Parameters for building a linear-RGB [`ProcessingReport`] from a
/// [`DecodeReport`] and [`CompletedEncode`] (#544).
pub(crate) struct LinearProcessingReportParams<'a> {
    pub(crate) crop: Rect,
    pub(crate) decoder: &'a crate::decoder::DecodeReport,
    pub(crate) decoder_requests: u32,
    pub(crate) engine_full_frame_intermediates: u32,
    pub(crate) completed: &'a CompletedEncode,
    pub(crate) peak_managed_bytes: usize,
    pub(crate) decoder_internal_memory: CodecMemoryEstimate,
    pub(crate) decode_scaling_requested: DecodeScaling,
    pub(crate) decode_scaling_achieved: DecodeScaling,
    pub(crate) color_signal: ColorSignal,
    pub(crate) working_precision: WorkingPrecision,
    pub(crate) kernel_level: KernelLevel,
    pub(crate) kernel_level_reason: KernelLevelReason,
    pub(crate) transform_threads: usize,
    pub(crate) decoder_backend: &'static str,
    pub(crate) encoder_backend: &'static str,
    pub(crate) input_depth: u8,
    pub(crate) output_depth: u8,
    pub(crate) native_yuv_policy: NativeYuvPolicy,
    pub(crate) hdr_policy: HdrPolicy,
    pub(crate) hdr_tone_mapping: Option<HdrToneMappingReport>,
    pub(crate) hdr_output: Option<crate::hdr::HdrOutputSignal>,
    pub(crate) metadata_policy: MetadataPolicy,
    pub(crate) preserved_metadata: PreservedMetadata,
    pub(crate) sharpen: Option<SharpenOptions>,
    pub(crate) flatten: Option<FlattenOptions>,
    pub(crate) composite_layers: usize,
    pub(crate) overlay_decoder_requests: u32,
    pub(crate) overlay_buffer_bytes: usize,
    pub(crate) extend: Option<ExtendOptions>,
    pub(crate) discarded: DiscardedSet,
    pub(crate) timings: StageTimings,
}

/// Build [`DecoderWork`] from a [`DecodeReport`] and crop/scaling metadata (#544).
pub(crate) fn build_decoder_work(
    crop: Rect,
    decoder: &crate::decoder::DecodeReport,
    decode_scaling_requested: DecodeScaling,
    decode_scaling_achieved: DecodeScaling,
) -> DecoderWork {
    DecoderWork {
        crop: public_rect(crop),
        requested: public_rect(decoder.requested),
        codec_request: public_rect(decoder.work.request),
        codec_output: public_rect(decoder.work.codec_output),
        overfetch_pixels: decoder.work.overfetch_pixels(),
        reconstructed_pixels: decoder.work.reconstructed_pixels,
        entropy_rows: decoder.work.entropy_rows,
        delivered_rows: decoder.rows,
        wrapper_copied_bytes: decoder.engine_copied_bytes,
        decode_scaling_requested,
        decode_scaling_achieved,
    }
}

/// Build a linear-RGB [`ProcessingReport`] shared by `transcode` and both
/// `recipe` execution paths (#544).
pub(crate) fn build_linear_processing_report(
    params: LinearProcessingReportParams<'_>,
) -> ProcessingReport {
    let input_access = match params.decoder.access {
        DecodeAccess::FullFrameFallback => SourceAccess::FullFrameFallback,
        DecodeAccess::CodecRegionRequest => SourceAccess::CodecRegionRequest,
    };
    let decoder_work = build_decoder_work(
        params.crop,
        params.decoder,
        params.decode_scaling_requested,
        params.decode_scaling_achieved,
    );
    build_processing_report(ProcessingReportParams {
        input_access,
        decoder_requests: params.decoder_requests,
        decoder_full_frame_buffers: params.decoder.known_full_frame_buffers,
        engine_full_frame_intermediates: params.engine_full_frame_intermediates,
        orientation_buffer_bytes: params.decoder.engine_buffer_bytes,
        encoder_output_frame_bytes: params.completed.image.frame_materialization_bytes,
        peak_managed_bytes: params.peak_managed_bytes,
        opaque_decoder_memory: params.decoder.opaque_codec_memory_unbounded,
        opaque_encoder_memory: params.completed.image.opaque_memory,
        decoder_internal_memory: params.decoder_internal_memory,
        encoder_internal_memory: params.completed.encoder_internal_memory,
        decoder_work,
        color_signal: params.color_signal,
        working_precision: params.working_precision,
        kernel_level: params.kernel_level,
        kernel_level_reason: params.kernel_level_reason,
        encoder_threads: params.completed.encoder_threads,
        transform_threads: params.transform_threads,
        decoder_backend: params.decoder_backend,
        encoder_backend: params.encoder_backend,
        input_depth: params.input_depth,
        output_depth: params.output_depth,
        native_yuv_policy: params.native_yuv_policy,
        execution_path: ExecutionPath::LinearRgb,
        avoided_rgb_materialization_bytes: 0,
        hdr_policy: params.hdr_policy,
        hdr_tone_mapping: params.hdr_tone_mapping,
        hdr_output: params
            .hdr_output
            .map(crate::hdr::HdrOutputSignal::to_report),
        metadata_policy: params.metadata_policy,
        preserved_metadata: params.preserved_metadata,
        sharpen: params.sharpen,
        flatten: params.flatten,
        composite_layers: params.composite_layers,
        overlay_decoder_requests: params.overlay_decoder_requests,
        overlay_buffer_bytes: params.overlay_buffer_bytes,
        extend: params.extend,
        discarded: params.discarded,
        timings: params.timings,
    })
}

pub(crate) fn admitted_output_depths(
    backend: Option<&dyn EncoderBackend>,
    output_format: OutputFormat,
) -> &[u8] {
    match (backend, output_format) {
        (Some(backend), _) => backend.row_depths(),
        // PNG admits 8 and 16 bits (ADR-0050).
        (None, OutputFormat::Png) => &[crate::output_depth::EIGHT, crate::output_depth::MAX_DEPTH],
        // cjxl's integer depths (ADR-0021 amendment of 2026-11-15).
        (None, OutputFormat::JpegXl) => &[8, 9, 10, 11, 12, 13, 14, 15, 16],
        // WebP is 8-bit by its format.
        (None, _) => &[crate::output_depth::EIGHT],
    }
}

/// Resolve the output sample bit depth, enforcing HDR output constraints when
/// `hdr_preserve` is true (ADR-0042, ADR-0043, ADR-0047).
///
/// For SDR outputs (`!hdr_preserve`) this is the standard depth rule
/// ([`crate::output_depth::resolve`]). For HDR pass-through (`hdr_preserve == true`):
/// - The output format/backend must support HDR signaling (built-in JPEG XL or
///   an [`EncoderBackend`] with [`EncoderBackend::supports_hdr_output`] == `true`,
///   such as [`LibavifBackend`]). WebP and SDR-only backends are refused with
///   [`ProcessingErrorKind::UnsupportedColor`] and [`RefusalReason::HdrTransfer`].
/// - BT.2100 PQ/HLG output requires at least 10 bits per channel: an explicit
///   8-bit or 9-bit request is refused with `UnsupportedColor` + `HdrTransfer`
///   rather than silently collapsing HDR into 8-bit, while
///   [`BitDepth::FollowInput`] promotes an 8-bit HDR input to 10-bit.
pub(crate) fn resolve_output_depth_for_hdr(
    requested: Option<u8>,
    input_depth: u8,
    admitted: &[u8],
    output_format: OutputFormat,
    backend: Option<&dyn EncoderBackend>,
    hdr_preserve: bool,
) -> Result<u8, ProcessingError> {
    let resolve_depth = |req: Option<u8>, depth: u8| {
        if output_format == OutputFormat::Png && backend.is_none() {
            crate::output_depth::resolve_preserving(req, depth, admitted)
        } else {
            crate::output_depth::resolve(req, depth, admitted)
        }
    };
    if !hdr_preserve {
        return resolve_depth(requested, input_depth).map_err(|_| {
            ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "the requested output depth is not one this encoder writes",
            )
        });
    }

    let supports_hdr = match backend {
        Some(backend) => backend.supports_hdr_output(),
        None => match output_format {
            OutputFormat::JpegXl | OutputFormat::Png => true,
            OutputFormat::Avif => {
                return Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the avif-write Cargo feature",
                ));
            }
            OutputFormat::WebP | OutputFormat::Jpeg => false,
        },
    };
    if !supports_hdr {
        return Err(ProcessingError::refused(
            ProcessingErrorKind::UnsupportedColor,
            Some(RefusalReason::HdrTransfer),
            "HDR pass-through requires an HDR-capable output format (AVIF 10/12-bit, PNG 16-bit, or JPEG XL 10-16-bit); WebP and SDR-only backends require HdrPolicy::ToneMapToSdr",
        ));
    }

    let effective_input_depth = input_depth.max(10);
    let resolved = resolve_depth(requested, effective_input_depth).map_err(|_| {
        ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "the requested output depth is not one this encoder writes",
        )
    })?;
    if resolved < 10 {
        return Err(ProcessingError::refused(
            ProcessingErrorKind::UnsupportedColor,
            Some(RefusalReason::HdrTransfer),
            "HDR pass-through requires at least 10 bits per channel; use 10-bit+ output or HdrPolicy::ToneMapToSdr",
        ));
    }
    Ok(resolved)
}

/// Inputs for [`prepare_source_stack`], shared by [`transcode`] and
/// [`Engine::run`] so both entry points enforce the same alpha-mode,
/// orientation, input-pixel, HDR, color-policy, and discard contract
/// (ADR-0042, ADR-0043, ADR-0047).
#[derive(Clone, Copy)]
pub(crate) struct SourceStackOptions<'a> {
    pub(crate) decode_threads: usize,
    pub(crate) max_input_pixels: u64,
    /// Full-resolution pixel count when decode-side half-scaling already
    /// shrank the decoded dimensions.
    pub(crate) pixel_count_override: Option<u64>,
    /// Explicit user-requested orthogonal transform fused after source
    /// EXIF/AVIF auto-orientation in `D4` (ADR-0055).
    pub(crate) user_orientation: Orientation,
    pub(crate) profile_policy: InputProfilePolicy,
    pub(crate) hdr_policy: HdrPolicy,
    pub(crate) metadata_policy: MetadataPolicy,
    pub(crate) budget: &'a MemoryBudget,
    pub(crate) control: ProcessingControl<'a>,
    #[cfg(feature = "icc")]
    pub(crate) icc_cache: Option<&'a crate::cms::IccTableCache>,
}

/// Source-side HDR metadata and classification carried from
/// [`prepare_source_stack`] into per-target output planning.
#[derive(Clone, Copy)]
pub(crate) struct HdrSourceContext {
    metadata: crate::hdr::SourceHdrMetadata,
    preserve_pair: Option<(HdrPrimaries, HdrTransfer)>,
    input_transfer: Option<HdrTransfer>,
}

impl HdrSourceContext {
    /// True when [`HdrPolicy::Preserve`] is active on a supported typed HDR
    /// input.
    pub(crate) fn is_preserving(self) -> bool {
        self.preserve_pair.is_some()
    }

    /// Resolve per-target HDR output signaling and whether input HDR metadata
    /// is discarded by `output_format` (ADR-0042, ADR-0047).
    pub(crate) fn resolve_target_output(
        self,
        output_format: OutputFormat,
    ) -> (Option<crate::hdr::HdrOutputSignal>, bool) {
        if let Some((primaries, transfer)) = self.preserve_pair {
            let (signal, drops_meta) = crate::hdr::resolve_hdr_preserve_output(
                primaries,
                transfer,
                self.metadata,
                output_format,
            );
            (Some(signal), drops_meta)
        } else {
            (
                None,
                crate::hdr::sdr_drops_hdr_metadata(self.metadata, self.input_transfer),
            )
        }
    }
}

/// A decode source validated and wrapped through the full engine stack
/// (cancellation, straight-alpha check, hidden-color probe, orientation,
/// pixel limit, HDR, ICC/CICP color policy, and gray-to-RGB expansion).
pub(crate) struct PreparedSource<'a> {
    pub(crate) source: Box<dyn DecodeSource + 'a>,
    pub(crate) source_is_gray: bool,
    pub(crate) color_signal: ColorSignal,
    pub(crate) base_discarded: DiscardedSet,
    pub(crate) hidden_color: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(crate) hidden_color_crops: crate::discarded::HiddenColorCropProbes,
    pub(crate) hdr_tone_mapping: Option<HdrToneMappingReport>,
    pub(crate) hdr: HdrSourceContext,
    pub(crate) sanitized_metadata: Option<std::sync::Arc<crate::metadata::SanitizedMetadata>>,
}

fn color_refusal_error(color: &ColorEncoding) -> ProcessingError {
    // Under `UseRenderedIcc` the ICC stage emits linear sRGB, so ICC
    // reaches this check only under the other two policies.
    let reason = match color {
        ColorEncoding::Unspecified => Some(RefusalReason::ColorSignalMissing),
        ColorEncoding::Icc(_) | ColorEncoding::IccAndCicp { .. } => {
            Some(RefusalReason::RenderedIccRequiresOptIn)
        }
        ColorEncoding::Cicp([_, 16 | 18, ..]) => Some(RefusalReason::HdrTransfer),
        ColorEncoding::Cicp(_) => Some(RefusalReason::UnsupportedColorEncoding),
    };
    ProcessingError::refused(
        ProcessingErrorKind::UnsupportedColor,
        reason,
        "unsupported or ambiguous rendered color profile; a color-management transform is required",
    )
}

fn apply_color_and_hdr_stack<'a>(
    source: Box<dyn DecodeSource + 'a>,
    options: SourceStackOptions<'a>,
    mut base_discarded: DiscardedSet,
    hidden_color: std::sync::Arc<std::sync::atomic::AtomicBool>,
    hidden_color_crops: crate::discarded::HiddenColorCropProbes,
    hdr_metadata: crate::hdr::SourceHdrMetadata,
    sanitized_metadata: Option<std::sync::Arc<crate::metadata::SanitizedMetadata>>,
) -> Result<PreparedSource<'a>, ProcessingError> {
    #[cfg_attr(not(feature = "icc"), allow(unused_mut))]
    let mut source_is_gray = matches!(
        source.info().layout,
        crate::decoder::ChannelLayout::Gray | crate::decoder::ChannelLayout::GrayAlpha
    );
    let mut color_signal = ColorSignal::Cicp;
    // Explicitly opt-in HDR (BT.2100 PQ/HLG) handling (ADR-0047):
    // - `HdrPolicy::ToneMapToSdr`: tone-map into linear-light sRGB `[1, 8, 0, 1]`
    //   and record `Discarded::HdrDynamicRange` (ADR-0042).
    // - `HdrPolicy::Preserve`: decode into optical linear light in the source's
    //   native primaries (`HdrLinearSource`), resample in linear light, and
    //   re-encode with the exact same PQ/HLG transfer and primaries at 10+ bits
    //   into AVIF or JPEG XL (ADR-0043).
    let mut hdr_tone_mapping = None;
    let mut hdr_preserve_pair: Option<(HdrPrimaries, HdrTransfer)> = None;
    let mut hdr_input_transfer: Option<HdrTransfer> = None;
    let hdr_classified = if source.info().rendered_icc.is_none()
        && let Some(cicp) = source.info().rendered_cicp
    {
        crate::hdr::classify_hdr_cicp(cicp)
    } else {
        None
    };
    let source: Box<dyn DecodeSource + 'a> = match (options.hdr_policy, hdr_classified) {
        (HdrPolicy::ToneMapToSdr(hdr_opts), Some((primaries, transfer))) => {
            let (wrapped, hdr_report) =
                crate::hdr::HdrToneMapSource::new(source, primaries, transfer, hdr_opts)?;
            hdr_tone_mapping = Some(hdr_report);
            hdr_input_transfer = Some(transfer);
            base_discarded.insert(Discarded::HdrDynamicRange);
            Box::new(wrapped)
        }
        (HdrPolicy::Preserve, Some((primaries, transfer))) => {
            hdr_preserve_pair = Some((primaries, transfer));
            hdr_input_transfer = Some(transfer);
            Box::new(crate::hdr::HdrLinearSource::new(source, transfer)?)
        }
        _ => source,
    };
    // A typed signal the engine converts itself (sRGB, Display P3, linear
    // sRGB) without a profile beside it takes the same route under every
    // policy: `UseRenderedIcc` permits a profile conversion, it does not
    // require one (working decision 2026-11-15, delegated, revisable by the
    // owner; ADR-0043 D1 for JPEG XL enum and AVIF `nclx`, ADR-0015).
    let typed = source.info().rendered_icc.is_none()
        && source
            .info()
            .rendered_cicp
            .is_some_and(crate::color_contract::is_typed_working_family);
    let source: Box<dyn DecodeSource + 'a> =
        if options.profile_policy == InputProfilePolicy::UseRenderedIcc && !typed {
            #[cfg(feature = "icc")]
            {
                color_signal = if source.info().rendered_cicp.is_some() {
                    ColorSignal::RenderedIccWithAgreeingCicp
                } else {
                    ColorSignal::RenderedIcc
                };
                // Validate the ICC profile and any CICP signal here to keep
                // color-error precedence intact, while deferring lookup-table
                // setup and budget admission until after all request, crop,
                // depth, and encoder validations succeed.
                let icc_source =
                    crate::cms::IccSrgbSource::new_deferred(source, options.icc_cache)?;
                source_is_gray = icc_source.is_neutral_gray();
                Box::new(icc_source)
            }
            #[cfg(not(feature = "icc"))]
            {
                return Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the icc Cargo feature",
                ));
            }
        } else {
            source
        };
    let actual: Box<dyn DecodeSource + 'a> = if source.info().rendered_icc.is_none()
        && source.info().rendered_cicp.is_none()
        && options.profile_policy == InputProfilePolicy::AssumeSrgbIfMissing
    {
        let mut info = source.info().clone();
        info.rendered_cicp = Some([1, 13, 0, 1]);
        color_signal = ColorSignal::AssumedSrgb;
        Box::new(ExplicitSrgb {
            decoder: source,
            info,
        })
    } else {
        source
    };
    let color = actual.info().semantics().color;
    if !matches!(color, ColorEncoding::Cicp(cicp) if crate::color_contract::is_typed_working_family(cicp))
    {
        return Err(color_refusal_error(&color));
    }
    // Gray reaches the graph as RGB: the one expansion of every format
    // (ADR-0043 D2), after color handling (a gray ICC profile was already
    // converted to RGB by the rendered-ICC stage). `source_is_gray` retains
    // grayscale provenance through neutral D65 HDR tone mapping and neutral
    // TRC gray ICC profiles while clearing for chromatic or LUT ICC transforms.
    let source = crate::gray::GrayToRgb::wrap(actual);
    Ok(PreparedSource {
        source,
        source_is_gray,
        color_signal,
        base_discarded,
        hidden_color,
        hidden_color_crops,
        hdr_tone_mapping,
        hdr: HdrSourceContext {
            metadata: hdr_metadata,
            preserve_pair: hdr_preserve_pair,
            input_transfer: hdr_input_transfer,
        },
        sanitized_metadata,
    })
}

/// Extract and sanitize EXIF, XMP, and optional JPEG APP13 IPTC metadata once
/// from a raw codec source before wrapping (ADR-0052). Returns `Ok(None)` when
/// `policy` is [`MetadataPolicy::DropAll`].
pub(crate) fn extract_and_sanitize_metadata(
    source: &dyn DecodeSource,
    policy: MetadataPolicy,
    budget: &MemoryBudget,
) -> Result<Option<std::sync::Arc<crate::metadata::SanitizedMetadata>>, ProcessingError> {
    if policy == MetadataPolicy::DropAll {
        return Ok(None);
    }
    let exif = source.exif_packet(budget)?;
    let xmp = source.metadata_xmp_packet(budget)?;
    let iptc = source.iptc_packet(budget)?;
    let has_extended_xmp = source.has_extended_xmp();
    let has_extra_exif = source.has_extra_exif_packets();
    let has_extra_xmp = source.has_extra_xmp_packets();
    let sanitized = crate::metadata::sanitize_metadata(
        exif.as_deref(),
        xmp.as_deref(),
        iptc.as_deref(),
        has_extended_xmp,
        has_extra_exif,
        has_extra_xmp,
        policy,
    )?;
    Ok(Some(std::sync::Arc::new(sanitized)))
}

/// Wrap an opened codec source with cancellation, alpha-mode validation,
/// hidden-color probing, upright orientation, input-pixel limit enforcement,
/// HDR/ICC/CICP color handling, and gray-to-RGB expansion.
pub(crate) fn prepare_source_stack<'a>(
    source: Box<dyn DecodeSource + 'a>,
    options: SourceStackOptions<'a>,
) -> Result<PreparedSource<'a>, ProcessingError> {
    let mut source = options.control.wrap_source(source);
    // Alpha is processed straight (ADR-0014); an association the reader
    // did not convert is refused under every policy, before color, rather
    // than guessed (ADR-0015).
    if matches!(
        source.info().layout,
        crate::decoder::ChannelLayout::Rgba | crate::decoder::ChannelLayout::GrayAlpha
    ) && source.info().alpha != crate::color::AlphaMode::Straight
    {
        return Err(Error::UnsupportedAlphaMode.into());
    }
    source.set_decode_threads(options.decode_threads);
    // ADR-0042 D2: what the codec reads past, from its headers, and hidden
    // color under zero alpha, noticed in the rows it delivers. Embedded ICC
    // profiles are recorded here once across every format (#545).
    let mut base_discarded = source.discarded();
    base_discarded.insert_if(source.has_embedded_icc(), Discarded::IccProfile);
    let hdr_metadata = source.hdr_metadata();
    let sanitized_metadata =
        extract_and_sanitize_metadata(&*source, options.metadata_policy, options.budget)?;
    let hidden_color = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hidden_color_crops = std::sync::Arc::new(std::sync::OnceLock::new());
    let source: Box<dyn DecodeSource + 'a> = if matches!(
        source.info().layout,
        crate::decoder::ChannelLayout::Rgba | crate::decoder::ChannelLayout::GrayAlpha
    ) {
        Box::new(crate::discarded::HiddenColorProbe::with_crop_probes(
            source,
            hidden_color.clone(),
            hidden_color_crops.clone(),
        ))
    } else {
        source
    };
    // Fuse source EXIF/AVIF orientation with explicit user transform in D4 so
    // `OrientedSource` performs at most one materialization pass (zero when
    // they cancel to identity, ADR-0055). Wrap the reoriented source with
    // `options.control` as well so cancellation/deadline aborts mid-gather
    // even after all stored rows have been decoded.
    let effective_orientation = source.orientation().compose(options.user_orientation);
    let source: Box<dyn DecodeSource + 'a> = if effective_orientation.is_identity() {
        source
    } else {
        options.control.wrap_source(Box::new(
            OrientedSource::new_with_orientation(source, effective_orientation)?
                .with_threads(options.decode_threads),
        ))
    };
    let dimensions = source.info().size;
    let pixels = options
        .pixel_count_override
        .unwrap_or_else(|| u64::from(dimensions.width) * u64::from(dimensions.height));
    crate::geometry::check_pixel_limit(pixels, options.max_input_pixels)?;
    apply_color_and_hdr_stack(
        source,
        options,
        base_discarded,
        hidden_color,
        hidden_color_crops,
        hdr_metadata,
        sanitized_metadata,
    )
}

/// Combine source-level discards with per-target `HdrMetadata`,
/// `PrecisionReduced`, observed `HiddenColor`, and selective metadata
/// preservation outcomes (ADR-0042 D2, ADR-0052).
#[allow(
    clippy::fn_params_excessive_bools,
    clippy::too_many_arguments,
    reason = "per-target discard and metadata flags match ADR-0042 / ADR-0052 report semantics"
)]
pub(crate) fn finalize_target_discarded(
    mut base_discarded: DiscardedSet,
    discard_hdr_metadata: bool,
    input_depth: u8,
    output_depth: u8,
    has_hidden_color: bool,
    sanitized_metadata: Option<&crate::metadata::SanitizedMetadata>,
    supports_metadata: bool,
    metadata_written_override: Option<(bool, bool)>,
) -> (DiscardedSet, PreservedMetadata) {
    base_discarded.insert_if(discard_hdr_metadata, Discarded::HdrMetadata);
    base_discarded.insert_if(output_depth < input_depth, Discarded::PrecisionReduced);
    base_discarded.insert_if(has_hidden_color, Discarded::HiddenColor);
    let preserved = if supports_metadata && let Some(meta) = sanitized_metadata {
        let preserved = match metadata_written_override {
            Some((exif, xmp)) => PreservedMetadata { exif, xmp },
            None => meta.preserved(),
        };
        if preserved.exif && !meta.exif_dropped_fields {
            base_discarded.remove(Discarded::Exif);
        }
        if preserved.xmp && !meta.xmp_dropped_fields {
            base_discarded.remove(Discarded::Xmp);
        }
        preserved
    } else {
        PreservedMetadata::default()
    };
    (base_discarded, preserved)
}

/// Enforce built-in encoder dimension ceilings before pixel decoding so
/// invalid target or extended dimensions fail closed across both standalone
/// [`transcode`] and [`crate::recipe::Recipe`] execution.
pub(crate) fn validate_builtin_output_dimensions(
    format: OutputFormat,
    target_size: Size,
) -> Result<(), ProcessingError> {
    match format {
        OutputFormat::WebP => {
            if target_size.width > 16_383 || target_size.height > 16_383 {
                return Err(Error::InvalidEncodeOptions.into());
            }
        }
        OutputFormat::Jpeg => {
            if target_size.width > u32::from(u16::MAX) || target_size.height > u32::from(u16::MAX) {
                return Err(Error::InvalidEncodeOptions.into());
            }
        }
        OutputFormat::Png => {
            if target_size.width > i32::MAX as u32 || target_size.height > i32::MAX as u32 {
                return Err(Error::InvalidEncodeOptions.into());
            }
            usize::try_from(target_size.width)
                .map_err(|_| Error::GeometryOverflow)?
                .checked_mul(8)
                .and_then(|n| n.checked_add(1))
                .ok_or(Error::GeometryOverflow)?;
        }
        OutputFormat::JpegXl => {
            const MAX_JXL_LEVEL5_DIM: u32 = 1 << 18;
            const MAX_JXL_LEVEL5_PIXELS: u64 = 1 << 28;
            let pixels = u64::from(target_size.width) * u64::from(target_size.height);
            if target_size.width > MAX_JXL_LEVEL5_DIM
                || target_size.height > MAX_JXL_LEVEL5_DIM
                || pixels > MAX_JXL_LEVEL5_PIXELS
            {
                return Err(Error::UnsupportedEncoderProfile(
                    "output exceeds the JPEG XL level 5 dimension or pixel limit",
                )
                .into());
            }
        }
        OutputFormat::Avif => {
            const MAX_AV1_DIM: u32 = 65_536;
            if target_size.width > MAX_AV1_DIM || target_size.height > MAX_AV1_DIM {
                return Err(Error::InvalidEncodeOptions.into());
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_lines)] // The stages stay visible in a small facade.
fn run(
    encoded: &[u8],
    format: ImageFormat,
    options: &TransformOptions,
    backend: Option<&dyn EncoderBackend>,
    #[cfg(feature = "icc")] icc_cache: Option<&crate::cms::IccTableCache>,
) -> Result<Output, ProcessingError> {
    let started = Instant::now();
    options.hdr_policy.validate()?;
    if let Some(sharpen) = options.sharpen {
        sharpen.validate()?;
    }
    crate::composite::validate_layers(&options.composites)?;
    if options.max_output_bytes == 0 {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "max_output_bytes must be nonzero",
        ));
    }
    // Only the selected output's settings exist (since 2026-11-16), so no
    // other output's setting can be ignored (ADR-0043 D4, ADR-0042).
    let output_format = options.output.format();
    let (transform_threads, encoder_threads) = validate_thread_counts(options)?;
    // libwebp runs at most one thread beside the calling one, whatever the
    // count, so the report states at most two for the built-in WebP encoder
    // (ADR-0030, amendment of 2026-12-03).
    #[cfg(feature = "webp-write")]
    let encoder_threads = if backend.is_none() && output_format == OutputFormat::WebP {
        encoder_threads.min(WebpSink::MAX_THREADS)
    } else {
        encoder_threads
    };
    #[cfg(feature = "png-write")]
    let encoder_threads = if backend.is_none() && output_format == OutputFormat::Png {
        encoder_threads.min(PngSink::MAX_THREADS)
    } else {
        encoder_threads
    };
    #[cfg(feature = "jpeg-write")]
    let encoder_threads = if backend.is_none() && output_format == OutputFormat::Jpeg {
        encoder_threads.min(JpegSink::MAX_THREADS)
    } else {
        encoder_threads
    };
    // The built-in AVIF writer is the workspace libavif/AOM backend; it
    // reads every AVIF setting from the request.
    let has_external_backend = backend.is_some();
    #[cfg(feature = "avif-write")]
    let own = (backend.is_none() && output_format == OutputFormat::Avif).then(LibavifBackend::new);
    #[cfg(feature = "avif-write")]
    let backend = backend.or(own.as_ref().map(|encoder| encoder as &dyn EncoderBackend));
    if let Some(backend) = backend
        && backend.format() != output_format
    {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "output format does not match encoder backend",
        ));
    }
    #[cfg(feature = "jpeg-xl-write")]
    if backend.is_none() && output_format == OutputFormat::JpegXl {
        JxlSink::validate(options)?;
    }
    #[cfg(feature = "png-write")]
    if backend.is_none() && output_format == OutputFormat::Png {
        PngSink::validate(options)?;
    }
    #[cfg(feature = "jpeg-write")]
    if backend.is_none() && output_format == OutputFormat::Jpeg {
        JpegSink::validate(options)?;
    }
    let active_extend = options.extend.filter(|ext| !ext.is_zero());
    if let Some(ext) = active_extend {
        ext.validate_padding_sums()?;
        ext.validate_output_alpha(output_format, has_external_backend)?;
    }
    match &options.geometry {
        OutputGeometry::Exact { width, height } => {
            let exact = Size::new(*width, *height)?;
            if let Some(ext) = active_extend {
                ext.extended_size(exact)?;
            }
        }
        OutputGeometry::Resize(resize) => {
            crate::resize_geometry::validate(resize)?;
            if let Some(ext) = active_extend
                && matches!(resize.fit(), ResizeFit::Fill | ResizeFit::Cover)
                && !resize.without_enlargement()
                && let (Some(width), Some(height)) = (resize.width(), resize.height())
            {
                let fixed = Size::new(width, height)?;
                ext.extended_size(fixed)?;
            }
        }
    }
    if options.max_input_bytes == 0 || options.max_input_pixels == 0 {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "input byte/pixel limits must be nonzero",
        ));
    }
    // The AV1 decoder choice has no effect on other inputs (ADR-0042).
    if format != ImageFormat::Avif
        && !crate::composite::any_layer_is_avif(&options.composites)
        && options.avif_decoder != AvifDecoder::default()
    {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "avif_decoder applies to AVIF input only",
        ));
    }
    if options.native_yuv_policy == NativeYuvPolicy::GammaDomainStrict
        && (format != ImageFormat::Avif
            || output_format != OutputFormat::Avif
            || has_external_backend)
    {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "NativeYuvPolicy::GammaDomainStrict requires AVIF input and the built-in AVIF output",
        ));
    }
    if encoded.len() > options.max_input_bytes {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InputLimitExceeded,
            "compressed image exceeds max_input_bytes",
        ));
    }
    let transform_threads = match options.precision {
        WorkingPrecision::F64Reference => 1,
        WorkingPrecision::F32 => transform_threads,
    };
    let control = ProcessingControl {
        token: options.cancellation_token(),
        deadline: options.deadline(),
    };
    control.check()?;
    // Explicitly opt-in AVIF-to-AVIF native planar YUV path (ADR-0046, issue #57).
    // Opens the AVIF container once and either executes directly on native YUV
    // planes or reuses the already-opened source on fallback to the linear-light
    // RGB path.
    #[cfg(all(feature = "avif-read", feature = "avif-write"))]
    let preopened_avif: Option<Box<dyn DecodeSource + '_>> = if options.native_yuv_policy
        != NativeYuvPolicy::Disabled
        && format == ImageFormat::Avif
        && output_format == OutputFormat::Avif
        && !has_external_backend
    {
        let OutputSettings::Avif(avif_options) = &options.output else {
            return Err(ProcessingError::new(
                ProcessingErrorKind::Internal,
                "AVIF output format did not carry AvifOptions",
            ));
        };
        let avif_source = crate::codecs::avif::AvifSource::new_bounded(
            encoded,
            options.max_input_pixels,
            options.avif_decoder,
        )?;
        control.check()?;
        let effective_orientation = avif_source
            .orientation()
            .compose(options.user_orientation());
        let display_size = effective_orientation.display_size(avif_source.info().size)?;
        let display_pixels = u64::from(display_size.width) * u64::from(display_size.height);
        crate::geometry::check_pixel_limit(display_pixels, options.max_input_pixels)?;
        // Preserve standard color-error precedence (ADR-0015, ADR-0016, ADR-0042).
        let has_icc = avif_source.info().rendered_icc.is_some();
        let native_color_signal = if has_icc {
            if options.profile_policy != InputProfilePolicy::UseRenderedIcc {
                return Err(ProcessingError::refused(
                    ProcessingErrorKind::UnsupportedColor,
                    Some(RefusalReason::RenderedIccRequiresOptIn),
                    "unsupported or ambiguous rendered color profile; a color-management transform is required",
                ));
            }
            None
        } else if let Some(cicp) = avif_source.info().rendered_cicp {
            if matches!(cicp, [_, 16 | 18, ..]) {
                if options.hdr_policy == HdrPolicy::Refuse {
                    return Err(ProcessingError::refused(
                        ProcessingErrorKind::UnsupportedColor,
                        Some(RefusalReason::HdrTransfer),
                        "unsupported or ambiguous rendered color profile; a color-management transform is required",
                    ));
                }
                if options.native_yuv_policy == NativeYuvPolicy::GammaDomainStrict {
                    return Err(crate::native_yuv::strict_ineligible_error(
                        &crate::native_yuv::NativeYuvIneligible::Precondition(
                            "native YUV does not run on HDR inputs; use LinearRgb or GammaDomainOrFallback",
                        ),
                    ));
                }
                None
            } else if crate::color_contract::is_typed_working_family(cicp) {
                // Admit the same typed SDR working family (sRGB, Display P3,
                // linear sRGB) as the general path so acceptance never depends
                // on native YUV plan eligibility (ADR-0043 D1, issue #540).
                Some(ColorSignal::Cicp)
            } else if options.profile_policy == InputProfilePolicy::UseRenderedIcc {
                #[cfg(feature = "icc")]
                {
                    return Err(ProcessingError::refused(
                        ProcessingErrorKind::UnsupportedColor,
                        Some(RefusalReason::RenderedIccMissing),
                        "unsupported or ambiguous rendered color profile; a color-management transform is required",
                    ));
                }
                #[cfg(not(feature = "icc"))]
                {
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::FeatureDisabled,
                        "enable the icc Cargo feature",
                    ));
                }
            } else {
                return Err(ProcessingError::refused(
                    ProcessingErrorKind::UnsupportedColor,
                    Some(RefusalReason::UnsupportedColorEncoding),
                    "unsupported or ambiguous rendered color profile; a color-management transform is required",
                ));
            }
        } else {
            match options.profile_policy {
                InputProfilePolicy::AssumeSrgbIfMissing => Some(ColorSignal::AssumedSrgb),
                InputProfilePolicy::Strict => {
                    return Err(ProcessingError::refused(
                        ProcessingErrorKind::UnsupportedColor,
                        Some(RefusalReason::ColorSignalMissing),
                        "unsupported or ambiguous rendered color profile; a color-management transform is required",
                    ));
                }
                InputProfilePolicy::UseRenderedIcc => None,
            }
        };
        let crop = if let Some(crop) = options.crop {
            Rect::new(crop.x, crop.y, crop.width, crop.height)?
        } else {
            Rect::new(0, 0, display_size.width, display_size.height)?
        };
        if !crop.fits(display_size) {
            return Err(Error::OutOfBounds.into());
        }
        let (crop, target_size) = resolve_target(crop, &options.geometry)?;
        let admitted = admitted_output_depths(backend, output_format);
        let output_depth = crate::output_depth::resolve(
            options.output.requested_depth(),
            avif_source.info().depth,
            admitted,
        )
        .map_err(|_| {
            ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "the requested output depth is not one this encoder writes",
            )
        })?;
        if let Some(color_signal) = native_color_signal {
            if options.sharpen.is_some() || active_extend.is_some() {
                if options.native_yuv_policy == NativeYuvPolicy::GammaDomainStrict {
                    let msg = if options.sharpen.is_some() {
                        "native YUV cannot execute post-downscale linear-light sharpening; use LinearRgb or GammaDomainOrFallback"
                    } else {
                        "native YUV cannot execute canvas extend padding; use LinearRgb or GammaDomainOrFallback"
                    };
                    return Err(crate::native_yuv::strict_ineligible_error(
                        &crate::native_yuv::NativeYuvIneligible::Precondition(msg),
                    ));
                }
                Some(Box::new(avif_source))
            } else if !options.composites.is_empty() {
                if options.native_yuv_policy == NativeYuvPolicy::GammaDomainStrict {
                    return Err(crate::native_yuv::strict_ineligible_error(
                        &crate::native_yuv::NativeYuvIneligible::Precondition(
                            "native YUV cannot execute linear-light image compositing; use LinearRgb or GammaDomainOrFallback",
                        ),
                    ));
                }
                Some(Box::new(avif_source))
            } else if options.flatten.is_some() && avif_source.native_yuv_info().has_alpha {
                if options.native_yuv_policy == NativeYuvPolicy::GammaDomainStrict {
                    return Err(crate::native_yuv::strict_ineligible_error(
                        &crate::native_yuv::NativeYuvIneligible::Precondition(
                            "native YUV cannot execute linear-light alpha flattening; use LinearRgb or GammaDomainOrFallback",
                        ),
                    ));
                }
                Some(Box::new(avif_source))
            } else {
                match crate::native_yuv::plan_native_yuv(
                    avif_source.native_yuv_info(),
                    effective_orientation.is_identity(),
                    has_icc,
                    color_signal,
                    avif_options,
                    output_depth,
                    crop,
                    target_size,
                ) {
                    Ok(plan) => {
                        return crate::native_yuv::execute_native_yuv(
                            avif_source,
                            plan,
                            avif_options,
                            options,
                            color_signal,
                            crop,
                            target_size,
                            transform_threads,
                            encoder_threads,
                            control,
                            started,
                        );
                    }
                    Err(ineligible) => {
                        if options.native_yuv_policy == NativeYuvPolicy::GammaDomainStrict {
                            return Err(crate::native_yuv::strict_ineligible_error(&ineligible));
                        }
                        Some(Box::new(avif_source))
                    }
                }
            }
        } else {
            if options.native_yuv_policy == NativeYuvPolicy::GammaDomainStrict {
                if has_icc {
                    return Err(crate::native_yuv::strict_ineligible_error(
                        &crate::native_yuv::NativeYuvIneligible::Precondition(
                            "native YUV cannot execute an embedded ICC color transform",
                        ),
                    ));
                }
                return Err(ProcessingError::refused(
                    ProcessingErrorKind::UnsupportedColor,
                    Some(RefusalReason::RenderedIccMissing),
                    "unsupported or ambiguous rendered color profile; a color-management transform is required",
                ));
            }
            Some(Box::new(avif_source))
        }
    } else {
        None
    };
    #[cfg(not(all(feature = "avif-read", feature = "avif-write")))]
    let preopened_avif: Option<Box<dyn DecodeSource + '_>> = None;
    let OpenedSource { source, half_scale } = if let Some(source) = preopened_avif {
        OpenedSource {
            source,
            half_scale: None,
        }
    } else {
        open_transform_source(encoded, format, options)?
    };
    control.check()?;
    let decoder_internal_memory = estimate_decoder_internal_memory(DecoderMemoryContext {
        format,
        avif_decoder: options.avif_decoder,
        stored_size: source.info().size,
        layout: source.info().layout,
        depth: source.info().depth,
        access: source.info().access,
        decode_threads: transform_threads,
        jpeg_progressive: source.is_progressive_jpeg(),
    });
    let decoder_backend = decoder_backend(format, options.avif_decoder);
    let budget = MemoryBudget::new(options.max_managed_bytes);
    let PreparedSource {
        source: mut actual,
        source_is_gray,
        color_signal,
        base_discarded,
        hidden_color,
        hidden_color_crops: _,
        hdr_tone_mapping,
        hdr,
        sanitized_metadata,
    } = prepare_source_stack(
        source,
        SourceStackOptions {
            decode_threads: transform_threads,
            max_input_pixels: options.max_input_pixels,
            pixel_count_override: half_scale.as_ref().map(|scale| {
                u64::from(scale.original_crop.width) * u64::from(scale.original_crop.height)
            }),
            user_orientation: options.user_orientation(),
            profile_policy: options.profile_policy,
            hdr_policy: options.hdr_policy,
            metadata_policy: options.metadata_policy,
            budget: &budget,
            control,
            #[cfg(feature = "icc")]
            icc_cache,
        },
    )?;
    if !options.composites.is_empty() && hdr.is_preserving() {
        return Err(crate::composite::refuse_hdr_preserve_composite(
            "HDR images",
        ));
    }
    let size = actual.info().size;
    let crop = if let Some(crop) = options.crop {
        Rect::new(crop.x, crop.y, crop.width, crop.height)?
    } else {
        Rect::new(0, 0, size.width, size.height)?
    };
    if !crop.fits(size) {
        return Err(Error::OutOfBounds.into());
    }
    let (crop, target_size) = match &half_scale {
        Some(scale) => (crop, scale.target),
        None => resolve_target(crop, &options.geometry)?,
    };
    let output_size = match active_extend {
        Some(ext) => ext.extended_size(target_size)?,
        None => target_size,
    };
    if !has_external_backend {
        let builtin_enabled = match output_format {
            OutputFormat::Avif => cfg!(feature = "avif-write"),
            OutputFormat::WebP => cfg!(feature = "webp-write"),
            OutputFormat::Png => cfg!(feature = "png-write"),
            OutputFormat::Jpeg => cfg!(feature = "jpeg-write"),
            OutputFormat::JpegXl => cfg!(feature = "jpeg-xl-write"),
        };
        if builtin_enabled {
            validate_builtin_output_dimensions(output_format, output_size)?;
        }
    }

    let mut graph = Graph::new();
    let input = graph.decoded_source(
        size,
        actual.info().pixel_format(),
        actual.info().semantics(),
    )?;
    let cropped = graph.crop(input, crop)?;
    let linear = graph.add_linear_srgb(cropped)?;
    let resized = graph.resize_working(linear, target_size, options.filter)?;
    let finished = graph.add_srgb8(resized)?;

    if hdr.is_preserving() && options.flatten.is_some() {
        return Err(ProcessingError::refused(
            ProcessingErrorKind::UnsupportedColor,
            Some(RefusalReason::HdrTransfer),
            "alpha flattening with an sRGB background cannot be combined with HdrPolicy::Preserve on an HDR input; use HdrPolicy::ToneMapToSdr to flatten into SDR",
        ));
    }

    let input_has_alpha = actual.info().layout == crate::decoder::ChannelLayout::Rgba;
    let effective_flatten = if input_has_alpha {
        options.flatten
    } else {
        None
    };
    let transparent = input_has_alpha && effective_flatten.is_none();
    let output_transparent = transparent || active_extend.is_some_and(ExtendOptions::adds_alpha);
    // Emit 1-channel PNG Grayscale only when achromatically flattening a
    // GrayAlpha input with no overlays and no chromatic or translucent extend;
    // default (`flatten: None`) and opaque inputs retain main's exact
    // Truecolor output layout unchanged (ADR-0054).
    let output_grayscale = source_is_gray
        && effective_flatten.is_some_and(FlattenOptions::is_achromatic)
        && !output_transparent
        && options.composites.is_empty()
        && active_extend.is_none_or(|ext| ext.background().preserves_grayscale());
    // The depth rule (ADR-0021 amendment, ADR-0043 decided application of
    // 2026-11-15), one for every output: the input's depth, capped at what
    // the output admits; a reduction is the pipeline's to report.
    let input_depth = actual.info().depth;
    let admitted = admitted_output_depths(backend, output_format);
    let output_depth = resolve_output_depth_for_hdr(
        options.output.requested_depth(),
        input_depth,
        admitted,
        output_format,
        backend,
        hdr.is_preserving(),
    )?;
    if let Some(ext) = active_extend {
        ext.validate_hdr_preserve(hdr.is_preserving())?;
    }
    let (hdr_output, discard_hdr_metadata) = hdr.resolve_target_output(output_format);
    let output_transfer = hdr_output.map_or(
        crate::hdr::OutputTransfer::Srgb,
        crate::hdr::HdrOutputSignal::output_transfer,
    );
    let has_extended_linear = crate::sharpen::source_may_have_extended_linear(actual.info());
    let effective_precision = crate::sharpen::effective_working_precision(
        options.precision,
        output_depth,
        Size {
            width: crop.width,
            height: crop.height,
        },
        target_size,
        options.filter,
        options.sharpen,
        !options.composites.is_empty(),
        effective_flatten,
        has_extended_linear,
    );
    let transform_threads = match effective_precision {
        WorkingPrecision::F64Reference => 1,
        WorkingPrecision::F32 => transform_threads,
    };
    let request_rect = Rect::new(0, 0, target_size.width, target_size.height)?;
    control.check()?;
    let concurrent_row_producer = if backend.is_some() {
        let has_deferred_conversion = matches!(
            color_signal,
            ColorSignal::RenderedIcc | ColorSignal::RenderedIccWithAgreeingCicp
        ) || hdr_tone_mapping.is_some()
            || hdr_output.is_some();
        crate::fast_execute::has_concurrent_row_producer(
            &graph,
            finished,
            input,
            &*actual,
            request_rect,
            has_deferred_conversion,
            options.sharpen.is_some(),
            !options.composites.is_empty(),
            effective_flatten.is_some(),
            effective_precision == WorkingPrecision::F32,
            actual.has_transposing_orientation(),
            transform_threads,
        )?
    } else {
        false
    };
    let supports_metadata = backend.is_none_or(EncoderBackend::supports_metadata);
    // Reserve the budgeted `ExtendStream` row BEFORE initializing the output
    // sink so tight managed budgets fail closed prior to any encoder-internal
    // scanline allocation (such as `ferrisma-png`'s working scanlines).
    let mut extend_stream = active_extend
        .map(|ext| crate::extend::ExtendStream::new(target_size, ext, output_depth, &budget))
        .transpose()?;
    let mut output_sink = open_output_sink(OutputSinkRequest {
        options,
        target_size: output_size,
        output_depth,
        transparent: output_transparent,
        grayscale: output_grayscale,
        encoder_threads,
        concurrent_row_producer,
        hdr_output,
        metadata: sanitized_metadata.as_ref(),
        backend,
        budget: &budget,
    })?;
    // All request, crop, resize, depth, and encoder options have now been
    // validated; prepare any deferred ICC lookup tables under the image budget.
    control.check()?;
    let crop_pixels = u64::from(crop.width).saturating_mul(u64::from(crop.height));
    actual.prepare_conversion(crop_pixels, &budget)?;
    control.check()?;
    let encoder_backend = encoder_backend_name(output_format, backend);
    let open = started.elapsed();
    let request = request_rect;
    let kernels = match options.kernel_level_ceiling {
        Some(ceiling) => ferrisma_kernels::Kernels::with_ceiling(ceiling.to_kernels()),
        None => ferrisma_kernels::Kernels::best(),
    };
    let (kernel_level, kernel_level_reason) = match effective_precision {
        WorkingPrecision::F32 => (
            KernelLevel::from_kernels(kernels.level()),
            KernelLevelReason::from_kernels(kernels.reason()),
        ),
        WorkingPrecision::F64Reference => {
            (Some(KernelLevel::Scalar), Some(KernelLevelReason::Ceiling))
        }
    };
    // The kernels select only levels they implement, with one of the four
    // reasons; anything else is a defect of this mapping, not of the input.
    let (Some(kernel_level), Some(kernel_level_reason)) = (kernel_level, kernel_level_reason)
    else {
        return Err(ProcessingError::new(
            ProcessingErrorKind::Internal,
            "the kernels selected a level or reason this release does not name",
        ));
    };
    let prepared_composite = crate::composite::prepare_single_target_composite(
        &options.composites,
        target_size,
        effective_precision,
        crate::composite::OverlayDecodeContext {
            max_input_bytes: options.max_input_bytes,
            max_input_pixels: options.max_input_pixels,
            profile_policy: options.profile_policy,
            hdr_policy: options.hdr_policy,
            avif_decoder: options.avif_decoder,
            kernels: &kernels,
            budget: &budget,
            control,
            #[cfg(feature = "icc")]
            icc_cache,
        },
    )?;
    let overlay_discarded = prepared_composite.discarded;
    let overlay_max_depth = prepared_composite.max_depth;
    let overlay_decoder_requests = prepared_composite.overlay_decoder_requests;
    let overlay_buffer_bytes = prepared_composite.overlay_buffer_bytes;
    let composite_f32 = prepared_composite.plan_f32;
    let composite_f64 = prepared_composite.plan_f64;
    let mut sink_time = Duration::ZERO;
    let processed = match effective_precision {
        WorkingPrecision::F32 => execute_fast_with_transfer(
            &graph,
            finished,
            input,
            &mut *actual,
            request,
            &budget,
            &kernels,
            transform_threads,
            output_depth,
            output_transfer,
            options.sharpen,
            composite_f32,
            effective_flatten,
            |y, row| {
                if let Some(ext) = extend_stream.as_mut() {
                    ext.push_row(y, row, |out_y, out_row| {
                        control.check()?;
                        let row_started = Instant::now();
                        let result = output_sink.write_row(out_y, out_row);
                        sink_time += row_started.elapsed();
                        result
                    })
                } else {
                    control.check()?;
                    let row_started = Instant::now();
                    let result = output_sink.write_row(y, row);
                    sink_time += row_started.elapsed();
                    result
                }
            },
        ),
        WorkingPrecision::F64Reference => execute_quality_with_transfer(
            &graph,
            finished,
            input,
            &mut *actual,
            request,
            &budget,
            output_depth,
            output_transfer,
            options.sharpen,
            composite_f64.as_ref(),
            effective_flatten,
            |y, row| {
                if let Some(ext) = extend_stream.as_mut() {
                    ext.push_row(y, row, |out_y, out_row| {
                        control.check()?;
                        let row_started = Instant::now();
                        let result = output_sink.write_row(out_y, out_row);
                        sink_time += row_started.elapsed();
                        result
                    })
                } else {
                    control.check()?;
                    let row_started = Instant::now();
                    let result = output_sink.write_row(y, row);
                    sink_time += row_started.elapsed();
                    result
                }
            },
        ),
    };
    drop(composite_f64);
    let processed = processed.map_err(|error| output_sink.explain(error))?;
    let mut extend_finish_time = Duration::ZERO;
    if let Some(ext) = extend_stream {
        let ext_started = Instant::now();
        ext.finish(|out_y, out_row| {
            control.check()?;
            let row_started = Instant::now();
            let result = output_sink.write_row(out_y, out_row);
            sink_time += row_started.elapsed();
            result
        })
        .map_err(|error| output_sink.explain(error))?;
        extend_finish_time = ext_started.elapsed();
    }
    control.check()?;
    let (kernel_level, kernel_level_reason) =
        if effective_precision == WorkingPrecision::F32 && !processed.used_kernels {
            (KernelLevel::Scalar, KernelLevelReason::Bypassed)
        } else {
            (kernel_level, kernel_level_reason)
        };
    let completed = finish_output_sink(
        output_sink,
        FinishSinkParams {
            output: &options.output,
            encoder_backend,
            target_size: output_size,
            transparent: output_transparent,
            output_depth,
            encoder_threads,
            max_output_bytes: options.max_output_bytes,
            control: &control,
        },
    )?;
    let (transform, encode) = attribute_stage_timings(
        processed.transform_time + extend_finish_time,
        sink_time,
        completed.encode_elapsed,
    );
    let (mut discarded, preserved_metadata) = finalize_target_discarded(
        base_discarded,
        discard_hdr_metadata,
        input_depth,
        output_depth,
        hidden_color.load(std::sync::atomic::Ordering::Relaxed),
        sanitized_metadata.as_deref(),
        supports_metadata,
        completed.metadata_written_override,
    );
    discarded = crate::composite::union_discarded(discarded, overlay_discarded);
    discarded.insert_if(
        output_depth < overlay_max_depth,
        Discarded::PrecisionReduced,
    );
    let report = build_linear_processing_report(LinearProcessingReportParams {
        crop: half_scale
            .as_ref()
            .map_or(crop, |scale| scale.original_crop),
        decoder: &processed.decoder,
        decoder_requests: processed.decoder_requests,
        engine_full_frame_intermediates: processed.explicit_full_frame_intermediates,
        completed: &completed,
        peak_managed_bytes: budget.snapshot().peak,
        decoder_internal_memory,
        decode_scaling_requested: options.decode_scaling,
        decode_scaling_achieved: if half_scale.is_some() {
            DecodeScaling::JpegHalf
        } else {
            DecodeScaling::FullResolution
        },
        color_signal,
        working_precision: effective_precision,
        kernel_level,
        kernel_level_reason,
        transform_threads: processed.transform_threads,
        decoder_backend,
        encoder_backend,
        input_depth,
        output_depth,
        native_yuv_policy: options.native_yuv_policy,
        hdr_policy: options.hdr_policy,
        hdr_tone_mapping,
        hdr_output,
        metadata_policy: options.metadata_policy,
        preserved_metadata,
        sharpen: options.sharpen,
        flatten: effective_flatten,
        composite_layers: options.composites.len(),
        overlay_decoder_requests,
        overlay_buffer_bytes,
        extend: active_extend,
        discarded,
        timings: StageTimings {
            open,
            decode: processed.source_time,
            transform,
            encode,
            total: started.elapsed(),
        },
    });
    Ok(Output {
        format: output_format,
        bytes: completed.image.bytes,
        width: output_size.width,
        height: output_size.height,
        report,
    })
}

/// Move per-row encoder intake time (such as AVIF strip RGB-to-YUV conversion
/// performed inside `RowEncoder::write_row`) out of the transform execution
/// window and into `StageTimings::encode`. Clamped to `transform_time` so clock
/// quantization can never underflow `transform` or break stage-sum bounds.
pub(crate) fn attribute_stage_timings(
    transform_time: Duration,
    sink_time: Duration,
    finish_time: Duration,
) -> (Duration, Duration) {
    let row_encode = sink_time.min(transform_time);
    let transform = transform_time.saturating_sub(row_encode);
    let encode = row_encode + finish_time;
    (transform, encode)
}

/// One image of a batch: compressed bytes, their format and the options,
/// constructed with [`BatchItem::new`] and read through its getters (since
/// 2026-11-16; public fields before).
///
/// The engine replaces both thread counts of the options with 1 and reports
/// the 1. A count that [`transcode`] refuses (above 256) is refused for this
/// item with [`ProcessingErrorKind::InvalidOptions`] (until 2026-11-15 it was
/// accepted and replaced).
///
/// ```
/// use ferrisma::pipeline::{BatchItem, ImageFormat, OutputGeometry, TransformOptions};
///
/// let jpeg: &[u8] = &[0xff, 0xd8];
/// let options = TransformOptions::new(OutputGeometry::Exact { width: 64, height: 64 });
/// let item = BatchItem::new(jpeg, ImageFormat::Jpeg, options);
/// assert_eq!(item.format(), ImageFormat::Jpeg);
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct BatchItem<'a> {
    encoded: &'a [u8],
    format: ImageFormat,
    options: TransformOptions,
}

impl<'a> BatchItem<'a> {
    /// The image `encoded` in `format`, transcoded with `options`.
    #[must_use]
    pub fn new(encoded: &'a [u8], format: ImageFormat, options: TransformOptions) -> Self {
        Self {
            encoded,
            format,
            options,
        }
    }

    /// Compressed input bytes.
    #[must_use]
    pub fn encoded(&self) -> &'a [u8] {
        self.encoded
    }

    /// Input format.
    #[must_use]
    pub fn format(&self) -> ImageFormat {
        self.format
    }

    /// The options, before the engine replaces the thread counts.
    #[must_use]
    pub fn options(&self) -> &TransformOptions {
        &self.options
    }
}

/// Runs many images in parallel (ADR-0022). The engine schedules whole
/// images across its workers and runs each with one transform thread and
/// one encoder thread: across many images this keeps every core busy with
/// the smallest files (one AV1 tile per image), and the output of every
/// image is identical to `transcode` with those two options set to 1.
///
/// Each image keeps its own `max_managed_bytes` budget, and multi-item batches
/// carry a separate, `MemoryBudget`-backed batch ICC lookup-table cache
/// allowance (default `min(512 KiB, smallest_item_budget / 16)`, configurable
/// via [`Engine::with_icc_cache_bytes`], `0` for single-item batches). The
/// engine's combined managed memory during [`Engine::transcode_batch`] is
/// therefore bounded by `workers * largest_item_budget + batch_icc_cache_allowance`,
/// with the observed cache peak reported in
/// [`ProcessingReport::batch_icc_cache_peak_bytes`]. Only validated ICC
/// profile keys and lookup tables (`ChannelTable` / `GrayTable`, never
/// `moxcms` executors) are cached, and the cache is dropped before
/// `transcode_batch` returns so `Engine` retains zero bytes between calls
/// (ADR-0004, ADR-0016, ADR-0022). `Clone` but not `Copy` since 2026-11-16, so
/// that an engine can later own state such as a worker pool.
#[derive(Clone, Debug)]
pub struct Engine {
    threads: usize,
    icc_cache_bytes: Option<usize>,
}

impl Engine {
    /// An engine with `threads` workers: [`Threads::Automatic`] for the
    /// available cores (at most 256), or an explicit count.
    ///
    /// ```
    /// use ferrisma::pipeline::{Engine, Threads};
    ///
    /// let engine = Engine::new(Threads::Automatic)?;
    /// assert!((1..=Threads::MAX).contains(&engine.threads()));
    /// # Ok::<(), ferrisma::pipeline::ProcessingError>(())
    /// ```
    ///
    /// # Errors
    /// [`ProcessingErrorKind::InvalidOptions`] for a count above
    /// [`Threads::MAX`], the same validation as [`transcode`]'s thread
    /// counts (since 2026-11-16; before, `Engine::new(usize)` took 0 for
    /// "automatic" and clamped a larger count to 256 silently).
    pub fn new(threads: Threads) -> Result<Self, ProcessingError> {
        Ok(Self {
            threads: threads.resolve()?,
            icc_cache_bytes: None,
        })
    }

    /// Number of workers.
    #[must_use]
    pub fn threads(&self) -> usize {
        self.threads
    }

    /// Set an explicit byte allowance for the batch-scoped ICC lookup-table
    /// cache used during multi-item [`Engine::transcode_batch`] calls. Pass
    /// `0` to disable batch ICC caching completely (combined managed memory
    /// bound becomes strictly `workers * largest_item_budget`).
    #[must_use]
    pub fn with_icc_cache_bytes(mut self, bytes: usize) -> Self {
        self.icc_cache_bytes = Some(bytes);
        self
    }

    /// Explicit batch ICC cache byte allowance, or `None` for the automatic
    /// default (`min(512 KiB, smallest_item_budget / 16)` on multi-item
    /// batches, `0` on single-item batches).
    #[must_use]
    pub fn icc_cache_bytes(&self) -> Option<usize> {
        self.icc_cache_bytes
    }

    /// Transcode every item; results come back in input order. A failing
    /// image does not stop the others, and neither does a panicking one: it
    /// gets [`ProcessingErrorKind::Internal`] (since 2026-11-16).
    ///
    /// Combined managed memory is bounded by
    /// `workers * largest_item_budget + batch_icc_cache_allowance`, where
    /// `batch_icc_cache_allowance` is `0` for single-item batches or
    /// [`Engine::with_icc_cache_bytes`]`(0)` and defaults to
    /// `min(512 KiB, smallest_item_budget / 16)` otherwise. Validated ICC
    /// profile keys and lookup tables (never `moxcms` executors) are dropped
    /// before returning, and the observed cache peak is reported in
    /// [`ProcessingReport::batch_icc_cache_peak_bytes`].
    #[must_use]
    pub fn transcode_batch(&self, items: &[BatchItem<'_>]) -> Vec<Result<Output, ProcessingError>> {
        batch(self.threads, self.icc_cache_bytes, items, None)
    }

    /// [`Engine::transcode_batch`] with another encoder (ADR-0024); every
    /// image gets its own encoder from `backend`.
    #[must_use]
    pub fn transcode_batch_with(
        &self,
        items: &[BatchItem<'_>],
        backend: &dyn EncoderBackend,
    ) -> Vec<Result<Output, ProcessingError>> {
        batch(self.threads, self.icc_cache_bytes, items, Some(backend))
    }

    /// Execute a [`Recipe`](crate::recipe::Recipe) against a single
    /// [`Source`](crate::recipe::Source) (ADR-0045).
    ///
    /// Validates the recipe and its limits before decoding, decodes the source
    /// once covering the union region required by all variants, and resizes
    /// each target directly from the source (no cascading). Multi-target
    /// recipes encode targets in parallel across this engine's worker threads.
    ///
    /// # Errors
    /// Returns a [`ProcessingError`] for invalid recipe options, exceeded
    /// limits, input file I/O errors ([`ProcessingErrorKind::Io`], with the
    /// underlying [`std::io::Error`] attached as
    /// [`std::error::Error::source`]), unsupported or malformed input,
    /// unsupported color profiles, resource exhaustion, cancellation, or
    /// encoder failures. Panics inside the engine or codecs are caught and
    /// returned as [`ProcessingErrorKind::Internal`].
    pub fn run(
        &self,
        source: crate::recipe::Source<'_>,
        recipe: &crate::recipe::Recipe,
    ) -> Result<crate::recipe::RecipeOutput, ProcessingError> {
        crate::recipe::execute::run_recipe(self.threads, source, recipe, None)
    }

    /// Execute a [`Recipe`](crate::recipe::Recipe) and write each target's
    /// bytes into the corresponding [`Sink`](crate::recipe::Sink)
    /// (ADR-0045 decision 3).
    ///
    /// `sinks.len()` must equal [`Recipe::target_count`](crate::recipe::Recipe::target_count).
    /// Targets paired with [`Sink::Memory`](crate::recipe::Sink::Memory) keep
    /// their bytes in [`TargetOutput::bytes`](crate::recipe::TargetOutput::bytes);
    /// targets written to a file or writer sink return an empty `bytes` vector.
    ///
    /// # Delivery semantics
    ///
    /// Every [`Sink::File`](crate::recipe::Sink::File) output is staged and
    /// synced in a private sibling directory before any file is published, and
    /// [`Sink::Writer`](crate::recipe::Sink::Writer) sinks are written and
    /// flushed before staged files are renamed into place. If staging a file
    /// sink or writing a writer sink fails, earlier file destinations remain
    /// untouched and all staged temporary files are removed. Publication across
    /// multiple file renames or multiple arbitrary `Writer` streams is still
    /// not globally transactional: an error during a later rename or a second
    /// writer cannot roll back an already-published rename or an earlier writer.
    /// If multiple sinks point to the same file path, they are published in
    /// target order so the last matching target wins.
    ///
    /// # Errors
    /// As [`Engine::run`], plus [`ProcessingErrorKind::InvalidOptions`] when
    /// `sinks.len()` does not match the recipe target count, or
    /// [`ProcessingErrorKind::Io`] when creating, writing, or flushing a file
    /// or writer sink fails (with the underlying [`std::io::Error`] attached as
    /// [`std::error::Error::source`]).
    pub fn run_into(
        &self,
        source: crate::recipe::Source<'_>,
        recipe: &crate::recipe::Recipe,
        sinks: &mut [crate::recipe::Sink<'_>],
    ) -> Result<crate::recipe::RecipeOutput, ProcessingError> {
        crate::recipe::execute::run_recipe(self.threads, source, recipe, Some(sinks))
    }

    /// Execute a batch of `(source, recipe)` items across this engine's shared
    /// worker pool; results come back in exact input order.
    ///
    /// Unlike running separate per-image engines, `run_batch` schedules
    /// decodes, shared-intermediate resizes, and target encodes on one shared
    /// pool with a bounded active-decode window: slow high-resolution encodes
    /// (such as AVIF) overlap with the next image's decode and resize while
    /// keeping live decoded source buffers bounded. Each item keeps its own
    /// [`RecipeLimits`](crate::recipe::RecipeLimits) memory budget,
    /// cancellation/deadline, error isolation, and panic containment, and
    /// every target output is bit-identical to calling [`Engine::run`] on that
    /// item individually.
    #[must_use]
    pub fn run_batch(
        &self,
        items: &[crate::recipe::RecipeBatchItem<'_>],
    ) -> Vec<Result<crate::recipe::RecipeOutput, ProcessingError>> {
        crate::recipe::execute::run_recipe_batch(self.threads, self.icc_cache_bytes, items)
    }
}

#[cfg(feature = "icc")]
fn batch_icc_cache(
    icc_cache_bytes: Option<usize>,
    items: &[BatchItem<'_>],
) -> crate::cms::IccTableCache {
    let limit = if items.len() < 2 {
        0
    } else if let Some(explicit) = icc_cache_bytes {
        explicit
    } else {
        let min_budget = items
            .iter()
            .map(|item| item.options.max_managed_bytes)
            .min()
            .unwrap_or(0);
        (min_budget / 16).min(crate::cms::MAX_CACHE_BYTES)
    };
    crate::cms::IccTableCache::with_max_bytes(limit)
}

/// Longest-Processing-Time-first (LPT) work order for multi-worker batches.
/// Single-worker batches keep exact input order.
fn batch_work_order(items: &[BatchItem<'_>], workers: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    if workers > 1 && items.len() > workers {
        order.sort_by_key(|&idx| {
            let item = &items[idx];
            let out_weight: u8 = match item.options.output().format() {
                OutputFormat::Avif => 3,
                OutputFormat::JpegXl => 2,
                OutputFormat::WebP | OutputFormat::Png | OutputFormat::Jpeg => 1,
            };
            let in_weight: u8 = match item.format {
                ImageFormat::Avif | ImageFormat::JpegXl => 2,
                ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Png => 1,
            };
            (
                std::cmp::Reverse(out_weight),
                std::cmp::Reverse(in_weight),
                std::cmp::Reverse(item.encoded.len()),
                idx,
            )
        });
    }
    order
}

/// Schedule whole images over `threads` scoped workers.
fn batch(
    threads: usize,
    icc_cache_bytes: Option<usize>,
    items: &[BatchItem<'_>],
    backend: Option<&dyn EncoderBackend>,
) -> Vec<Result<Output, ProcessingError>> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    if items.is_empty() {
        return Vec::new();
    }
    #[cfg(not(feature = "icc"))]
    let _ = icc_cache_bytes;
    #[cfg(feature = "icc")]
    let icc_cache = batch_icc_cache(icc_cache_bytes, items);
    let next = AtomicUsize::new(0);
    let results: Vec<Mutex<Option<Result<Output, ProcessingError>>>> =
        items.iter().map(|_| Mutex::new(None)).collect();
    let workers = threads.min(items.len()).max(1);
    let work_order = batch_work_order(items, workers);
    let work_order = &work_order;
    // No image starts until every worker is created. Closing this gate
    // after a partial spawn failure releases and joins all started workers.
    let (start, receiver) = std::sync::mpsc::channel::<()>();
    let receiver = Mutex::new(receiver);
    let started = std::thread::scope(|scope| {
        for _ in 0..workers {
            let receiver = &receiver;
            #[cfg(feature = "icc")]
            let icc_cache = &icc_cache;
            if crate::thread_spawn::spawn(scope, || {
                if receiver.lock().ok().and_then(|rx| rx.recv().ok()).is_none() {
                    return;
                }
                loop {
                    let slot_idx = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&index) = work_order.get(slot_idx) else {
                        break;
                    };
                    let item = &items[index];
                    // Counts that `transcode` refuses are refused here
                    // before they are replaced by 1.
                    // Each item has its own panic boundary: a panicking
                    // image gets `Internal` and the others keep their
                    // results (until 2026-11-16 the scope re-panicked).
                    let result = contain_panic(|| {
                        validate_thread_counts(&item.options)?;
                        let options = item
                            .options
                            .clone()
                            .with_transform_threads(Threads::ONE)
                            .with_encoder_threads(Threads::ONE);
                        run(
                            item.encoded,
                            item.format,
                            &options,
                            backend,
                            #[cfg(feature = "icc")]
                            Some(icc_cache),
                        )
                    });
                    if let Ok(mut slot) = results[index].lock() {
                        *slot = Some(result);
                    }
                }
            })
            .is_err()
            {
                drop(start);
                return false;
            }
        }
        for _ in 0..workers {
            if start.send(()).is_err() {
                return false;
            }
        }
        true
    });
    if !started {
        return items
            .iter()
            .map(|_| {
                Err(ProcessingError::new(
                    ProcessingErrorKind::ResourceExhausted,
                    "could not start a batch worker",
                ))
            })
            .collect();
    }
    #[cfg(feature = "icc")]
    let cache_peak = icc_cache.peak_bytes();
    #[cfg(not(feature = "icc"))]
    let cache_peak = 0_usize;
    results
        .into_iter()
        .map(|slot| {
            let mut result = slot.into_inner().ok().flatten().unwrap_or_else(|| {
                Err(ProcessingError::new(
                    ProcessingErrorKind::Internal,
                    "a batch worker stopped before finishing its image",
                ))
            });
            if let Ok(output) = &mut result {
                output.report.batch_icc_cache_peak_bytes = cache_peak;
            }
            result
        })
        .collect()
}

#[cfg(test)]
mod worker_limit_tests {
    use super::{Engine, ProcessingError, ProcessingErrorKind};
    use crate::error::Error;

    /// `Engine::new` refuses a count above 256 as `transcode` does, with
    /// the same validation, instead of clamping it (since 2026-11-16; before,
    /// `Engine::new(usize::MAX).threads()` was 256).
    #[test]
    fn batch_worker_count_is_validated_for_explicit_and_automatic_requests() {
        use super::Threads;
        use std::num::NonZeroUsize;
        assert_eq!(Engine::new(Threads::ONE).unwrap().threads(), 1);
        let count = |n| Threads::Count(NonZeroUsize::new(n).unwrap());
        assert_eq!(Engine::new(count(256)).unwrap().threads(), 256);
        for refused in [count(257), Threads::Count(NonZeroUsize::MAX)] {
            let error = Engine::new(refused).unwrap_err();
            assert_eq!(error.kind(), ProcessingErrorKind::InvalidOptions);
            assert_eq!(error.to_string(), "a thread count must be at most 256");
        }
        assert!((1..=256).contains(&Engine::new(Threads::Automatic).unwrap().threads()));
        assert!(
            Engine::new(count(256))
                .unwrap()
                .transcode_batch(&[])
                .is_empty()
        );
        assert_eq!(
            ProcessingError::from(Error::ThreadSpawnFailed).kind(),
            ProcessingErrorKind::ResourceExhausted
        );
    }
}

#[cfg(test)]
mod kernel_level_tests {
    use super::{KernelLevel, KernelLevelReason};
    use ferrisma_kernels::{IsaLevel, LevelReason};

    /// Ferrisma's own kernel enums map onto the kernels crate's: every
    /// offered ceiling round-trips, every level with kernels and every
    /// reason has a name, and SVE2, which has no kernels, is not offered.
    #[test]
    fn the_own_kernel_enums_map_onto_the_kernels_crate() {
        for level in [
            KernelLevel::Scalar,
            KernelLevel::Neon,
            KernelLevel::Avx2,
            KernelLevel::Avx512,
        ] {
            assert!(level.to_kernels().is_implemented(), "{level:?}");
            assert_eq!(KernelLevel::from_kernels(level.to_kernels()), Some(level));
        }
        assert_eq!(KernelLevel::from_kernels(IsaLevel::Sve2), None);
        assert!(!IsaLevel::Sve2.is_implemented());
        assert!(KernelLevel::Scalar < KernelLevel::Neon && KernelLevel::Avx2 < KernelLevel::Avx512);
        for (reason, own) in [
            (LevelReason::Detected, KernelLevelReason::Detected),
            (LevelReason::Fallback, KernelLevelReason::Fallback),
            (LevelReason::Ceiling, KernelLevelReason::Ceiling),
            (
                LevelReason::DefaultCeiling,
                KernelLevelReason::DefaultCeiling,
            ),
        ] {
            assert_eq!(KernelLevelReason::from_kernels(reason), Some(own));
        }
        let best = ferrisma_kernels::Kernels::best();
        assert!(KernelLevel::from_kernels(best.level()).is_some());
    }
}

#[cfg(test)]
mod cicp_tests {
    use super::Cicp;

    #[test]
    fn cicp_names_the_four_code_points_in_order() {
        let srgb = Cicp::from_codes([1, 13, 0, 1]);
        assert_eq!(
            (
                srgb.color_primaries,
                srgb.transfer_characteristics,
                srgb.matrix_coefficients,
                srgb.full_range
            ),
            (1, 13, 0, true)
        );
        assert!(!Cicp::from_codes([12, 16, 9, 0]).full_range);
    }
}
