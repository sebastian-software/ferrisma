//! Shared decoder/encoder fuzz driver.
//!
//! Two framing modes are accepted so legacy 1-byte seeds remain compatible
//! while extended seeds exercise multi-threaded decode/transform/encode paths
//! and every opt-in reader/pipeline feature (issue #499):
//!
//! - **Legacy framing** (`bytes[0] != 0xFF`, or short inputs): `bytes[0]` is
//!   the control byte `c0` and `bytes[1..]` are unchanged encoded image bytes.
//!   JPEG/WebP inputs also run header inspection (`pipeline::inspect`), and
//!   transforms use 2 threads (or 1 for `F64Reference`) rather than pinning
//!   `Threads::ONE`.
//! - **Extended framing** (`bytes[0] == 0xFF`):
//!   - For `transcode`: `[0xFF, c0, c1, c2]` followed by unchanged encoded
//!     image bytes, controlling thread counts (`1..=4` transform, `1..=2`
//!     encoder), `AvifDecoder::Libaom`, `HdrPolicy` (`Refuse` / `ToneMapToSdr` /
//!     `Preserve`), `NativeYuvPolicy` (`Disabled` / `GammaDomainOrFallback` /
//!     `GammaDomainStrict`), `DecodeScaling::JpegHalf`, explicit upright crops
//!     (even- and odd-origin, including 1:1 crop-passthrough output), managed
//!     memory budget classes, `pipeline::inspect`, and `Engine::run` recipes.
//!   - For `transcode_jxl_out`: `[0xFF, c0, c1]` followed by unchanged encoded
//!     image bytes, controlling thread counts (`1..=4` transform, `1..=2`
//!     encoder), `AvifDecoder::Libaom`, `HdrPolicy`, `DecodeScaling::JpegHalf`,
//!     and upright crop.
//!
//! The PNG lanes ([`run_png_decode_case`], [`run_png_case`]) and the metadata
//! sanitizer lane ([`split_metadata_case`]) have their own control byte
//! (issue #857): the format bits above are all taken, and the seeds that use
//! them keep their meaning.
//!
//! Every execution asserts `error.kind() != ProcessingErrorKind::Internal` on
//! `Err` and checks output invariants on `Ok`.

use std::num::NonZeroUsize;

use ferrisma::pipeline::{
    AvifDecoder, AvifOptions, BitDepth, ChromaSubsampling, Crop, DecodeScaling, Engine, HdrPolicy,
    HdrToneMapOptions, ImageFormat, ImageMetadata, InputProfilePolicy, InspectionLimits,
    JpegXlLossless, JpegXlLossy, JpegXlOptions, NativeYuvPolicy, Output, OutputFormat,
    OutputGeometry, OutputSettings, ProcessingError, ProcessingErrorKind, ResizeFit, ResizeOptions,
    Threads, ToneMapOperator, TransformOptions, WorkingPrecision, inspect, transcode,
};
use ferrisma::recipe::{
    Crop as RecipeCrop, Focus, Quality, Recipe, RecipeLimits, RecipeOutput, Source, Variant,
};

mod metadata;
mod png;

pub use metadata::*;
pub use png::*;

/// Leading tag byte selecting the multi-byte extended control header.
pub const EXTENDED_FRAME_TAG: u8 = 0xFF;

const MAX_INPUT_BYTES: usize = 512 * 1024;
const MAX_INPUT_PIXELS: u64 = 1_000_000;
const MAX_OUTPUT_BYTES: usize = 512 * 1024;
const MAX_MANAGED_BYTES: usize = 2 * 1024 * 1024;

/// Engine-managed memory of the JPEG XL output lane. The lossless sink
/// reserves its measured one-shot peak, about 76 bytes per opaque pixel and
/// 101 with alpha (issue #223), on top of the 4-byte input frame. 32 MiB
/// admits 320x320 with alpha (about 10 MiB) and the resample plan of the
/// 8192x1 and 1x8192 classes (about 18 MB for a small input), so those
/// reach the encoder. A request that does not fit is rejected with
/// `ResourceExhausted`, which the lane accepts.
const JXL_OUT_MAX_MANAGED_BYTES: usize = 32 * 1024 * 1024;

const EXTENDED_MANAGED_BUDGETS: [usize; 4] = [
    8 * 1024 * 1024,
    2 * 1024 * 1024,
    16 * 1024 * 1024,
    32 * 1024 * 1024,
];

fn threads_count(n: usize) -> Threads {
    Threads::Count(NonZeroUsize::new(n.clamp(1, 4)).expect("clamped nonzero"))
}

fn transform_threads_from_bits(bits: u8) -> Threads {
    match bits & 3 {
        0 => Threads::ONE,
        1 => threads_count(2),
        2 => threads_count(3),
        _ => threads_count(4),
    }
}

fn encoder_threads_from_bit(bit: bool) -> Threads {
    if bit { threads_count(2) } else { Threads::ONE }
}

fn image_format_from_bits(bits: u8) -> ImageFormat {
    match bits & 3 {
        0 => ImageFormat::Jpeg,
        1 => ImageFormat::JpegXl,
        2 => ImageFormat::Avif,
        _ => ImageFormat::WebP,
    }
}

fn profile_policy_from_bits(kind: ImageFormat, bits: u8) -> InputProfilePolicy {
    // Select an explicit policy; no profile is guessed when one is present.
    // Policy 0 keeps the rendered-ICC policy for JPEG XL, which before
    // 2026-11-15 described every file by an ICC profile; it now reads enum
    // encodings as typed signals under every policy (owner decision, #222).
    match bits & 3 {
        0 if kind == ImageFormat::JpegXl => InputProfilePolicy::UseRenderedIcc,
        0 | 2 => InputProfilePolicy::AssumeSrgbIfMissing,
        1 => InputProfilePolicy::Strict,
        _ => InputProfilePolicy::UseRenderedIcc,
    }
}

fn hdr_policy_from_bits(bits: u8) -> HdrPolicy {
    match bits & 3 {
        0 => HdrPolicy::Refuse,
        1 => HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()),
        2 => HdrPolicy::Preserve,
        _ => HdrPolicy::ToneMapToSdr(
            HdrToneMapOptions::default().with_operator(ToneMapOperator::Reinhard),
        ),
    }
}

fn crop_from_bits(bits: u8) -> Option<Crop> {
    match bits & 3 {
        0 => None,
        // Even-origin 4x4 fits even tiny 7x5 fixtures and enables aligned YUV passthrough.
        1 => Some(Crop::new(0, 0, 4, 4)),
        // Even-origin interior crop fits medium/large fixtures and multi-group JXL regions.
        2 => Some(Crop::new(2, 2, 16, 16)),
        // Odd-origin interior crop exercises odd subsampled chroma and JXL region offsets.
        _ => Some(Crop::new(1, 1, 15, 13)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryMode {
    Transcode,
    InspectAndTranscode,
    Recipe,
    InspectAndRecipe,
}

impl EntryMode {
    fn from_bits(bits: u8) -> Self {
        match bits & 3 {
            0 => Self::Transcode,
            1 => Self::InspectAndTranscode,
            2 => Self::Recipe,
            _ => Self::InspectAndRecipe,
        }
    }

    fn is_recipe(self) -> bool {
        matches!(self, Self::Recipe | Self::InspectAndRecipe)
    }

    fn runs_inspect(self) -> bool {
        matches!(self, Self::InspectAndTranscode | Self::InspectAndRecipe)
    }
}

struct ParsedTranscode<'a> {
    extended: bool,
    c0: u8,
    kind: ImageFormat,
    output_format: OutputFormat,
    profile_policy: InputProfilePolicy,
    precision: WorkingPrecision,
    transform_threads: Threads,
    encoder_threads: Threads,
    avif_decoder: AvifDecoder,
    hdr_policy: HdrPolicy,
    native_yuv_policy: NativeYuvPolicy,
    decode_scaling: DecodeScaling,
    crop: Option<Crop>,
    match_crop_output: bool,
    entry_mode: EntryMode,
    max_managed_bytes: usize,
    encoded: &'a [u8],
}

fn parse_transcode(bytes: &[u8]) -> Option<ParsedTranscode<'_>> {
    let (&first, rest) = bytes.split_first()?;
    if first == EXTENDED_FRAME_TAG && rest.len() >= 4 {
        let c0 = rest[0];
        let c1 = rest[1];
        let c2 = rest[2];
        let encoded = &rest[3..];
        if encoded.is_empty() || encoded.len() > MAX_INPUT_BYTES {
            return None;
        }
        let kind = image_format_from_bits(c0);
        let output_format = if c0 & 4 == 0 {
            OutputFormat::Avif
        } else {
            OutputFormat::WebP
        };
        let profile_policy = profile_policy_from_bits(kind, c0 >> 3);
        let precision = if c0 & 0x20 == 0 {
            WorkingPrecision::F32
        } else {
            WorkingPrecision::F64Reference
        };
        let transform_threads = transform_threads_from_bits(c1);
        let encoder_threads = encoder_threads_from_bit(c1 & 4 != 0);
        let avif_decoder = if kind == ImageFormat::Avif && (c1 & 8 != 0) {
            AvifDecoder::Libaom
        } else {
            AvifDecoder::Dav1d
        };
        let hdr_policy = hdr_policy_from_bits(c1 >> 4);
        let native_yuv_policy = match (c1 >> 6) & 3 {
            0 => NativeYuvPolicy::Disabled,
            1 => NativeYuvPolicy::GammaDomainOrFallback,
            2 if kind == ImageFormat::Avif && output_format == OutputFormat::Avif => {
                NativeYuvPolicy::GammaDomainStrict
            }
            2 => NativeYuvPolicy::GammaDomainOrFallback,
            _ => NativeYuvPolicy::GammaDomainStrict,
        };
        let decode_scaling = if c2 & 1 != 0 {
            DecodeScaling::JpegHalf
        } else {
            DecodeScaling::FullResolution
        };
        let crop = crop_from_bits(c2 >> 1);
        let match_crop_output = c2 & 8 != 0;
        let entry_mode = EntryMode::from_bits(c2 >> 4);
        let max_managed_bytes = EXTENDED_MANAGED_BUDGETS[usize::from((c2 >> 6) & 3)];
        Some(ParsedTranscode {
            extended: true,
            c0,
            kind,
            output_format,
            profile_policy,
            precision,
            transform_threads,
            encoder_threads,
            avif_decoder,
            hdr_policy,
            native_yuv_policy,
            decode_scaling,
            crop,
            match_crop_output,
            entry_mode,
            max_managed_bytes,
            encoded,
        })
    } else {
        let encoded = rest;
        if encoded.is_empty() || encoded.len() > MAX_INPUT_BYTES {
            return None;
        }
        let kind = image_format_from_bits(first);
        let output_format = if first & 4 == 0 {
            OutputFormat::Avif
        } else {
            OutputFormat::WebP
        };
        let profile_policy = profile_policy_from_bits(kind, first >> 3);
        let precision = if first & 0x20 == 0 {
            WorkingPrecision::F32
        } else {
            WorkingPrecision::F64Reference
        };
        // Exercise multi-threaded decode/transform even on legacy 1-byte seeds
        // (such as the inline smoke corpus) while preserving F64 single-thread
        // semantics and the 2 MiB budget invariant.
        let transform_threads = if precision == WorkingPrecision::F32 {
            threads_count(2)
        } else {
            Threads::ONE
        };
        Some(ParsedTranscode {
            extended: false,
            c0: first,
            kind,
            output_format,
            profile_policy,
            precision,
            transform_threads,
            encoder_threads: Threads::ONE,
            avif_decoder: AvifDecoder::Dav1d,
            hdr_policy: HdrPolicy::Refuse,
            native_yuv_policy: NativeYuvPolicy::Disabled,
            decode_scaling: DecodeScaling::FullResolution,
            crop: None,
            match_crop_output: false,
            entry_mode: if matches!(kind, ImageFormat::Jpeg | ImageFormat::WebP) {
                EntryMode::InspectAndTranscode
            } else {
                EntryMode::Transcode
            },
            max_managed_bytes: MAX_MANAGED_BYTES,
            encoded,
        })
    }
}

/// Requested output parameters for `transcode`, used to verify output invariants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TranscodeRequest {
    /// Requested output format.
    pub output_format: OutputFormat,
    /// Requested exact width.
    pub width: u32,
    /// Requested exact height.
    pub height: u32,
}

/// Panics when `error` is [`ProcessingErrorKind::Internal`], which signals an
/// internal engine defect or caught panic rather than a controlled refusal.
///
/// # Panics
/// Always panics when `error.kind() == ProcessingErrorKind::Internal`.
pub fn assert_not_internal(error: &ProcessingError) {
    assert_kind_not_internal(error.kind(), &error.to_string());
}

fn assert_kind_not_internal(kind: ProcessingErrorKind, detail: &str) {
    assert_ne!(
        kind,
        ProcessingErrorKind::Internal,
        "engine reported ProcessingErrorKind::Internal: {detail}"
    );
}

/// Checks public output invariants on a successful `transcode` call.
///
/// # Panics
/// When output dimensions, format, byte limit, or decode count are violated.
pub fn assert_transcode_output(request: &TranscodeRequest, output: &Output) {
    assert_eq!(output.format, request.output_format);
    assert!(output.width > 0 && output.height > 0);
    assert_eq!(
        (output.width, output.height),
        (request.width, request.height)
    );
    assert!(!output.bytes.is_empty(), "empty encoded output");
    assert!(
        output.bytes.len() <= MAX_OUTPUT_BYTES,
        "output length {} exceeds limit {}",
        output.bytes.len(),
        MAX_OUTPUT_BYTES
    );
    assert!(
        output.report.decoder_requests >= 1,
        "expected at least one decoder request"
    );
}

/// Checks public metadata invariants on a successful `pipeline::inspect` call.
///
/// # Panics
/// When reported dimensions are zero or exceed `MAX_INPUT_PIXELS`.
pub fn assert_inspect_output(meta: &ImageMetadata) {
    assert!(meta.width > 0 && meta.height > 0);
    assert!(meta.stored_width > 0 && meta.stored_height > 0);
    let stored_pixels = u64::from(meta.stored_width) * u64::from(meta.stored_height);
    assert!(
        stored_pixels <= MAX_INPUT_PIXELS,
        "inspect admitted {stored_pixels} pixels above limit {MAX_INPUT_PIXELS}"
    );
}

/// Checks public invariants on a successful [`Engine::run`] recipe execution.
///
/// # Panics
/// When the recipe produces no targets, zero dimensions, empty bytes, oversized
/// target output, or zero decoder requests.
pub fn assert_recipe_output(output: &RecipeOutput) {
    assert!(!output.targets.is_empty(), "recipe returned no targets");
    assert!(
        output.report.decoder_requests >= 1,
        "recipe recorded zero decoder requests"
    );
    for target in &output.targets {
        assert!(target.width > 0 && target.height > 0);
        assert!(!target.bytes.is_empty(), "empty recipe target output");
        assert!(
            target.bytes.len() <= MAX_OUTPUT_BYTES,
            "recipe target length {} exceeds limit {}",
            target.bytes.len(),
            MAX_OUTPUT_BYTES
        );
    }
}

/// Runs the full `transcode` fuzz target body on `bytes`, asserting every
/// outcome (never discarding results with `let _ = ...`).
///
/// # Panics
/// On `ProcessingErrorKind::Internal` or any violated output invariant.
pub fn fuzz_transcode(bytes: &[u8]) {
    let Some(parsed) = parse_transcode(bytes) else {
        return;
    };
    if parsed.entry_mode.runs_inspect() {
        let limits = InspectionLimits::default()
            .with_max_input_bytes(MAX_INPUT_BYTES)
            .with_max_input_pixels(MAX_INPUT_PIXELS);
        match inspect(parsed.encoded, parsed.kind, &limits) {
            Ok(meta) => assert_inspect_output(&meta),
            Err(error) => assert_not_internal(&error),
        }
    }
    if parsed.entry_mode.is_recipe() {
        match run_recipe_parsed(&parsed) {
            Ok(output) => assert_recipe_output(&output),
            Err(error) => assert_not_internal(&error),
        }
        return;
    }
    for &depth in avif_depths(bytes) {
        let (request, result) = run_parsed_with_depth(&parsed, depth);
        match result {
            Ok(output) => assert_transcode_output(&request, &output),
            Err(error) => assert_not_internal(&error),
        }
    }
}

/// Returns `None` for a missing selector or an oversized input. Other errors
/// are expected fuzz outcomes; a successful result reached the output encoder.
///
/// Every lane pins its AVIF depth explicitly, so the engine default never
/// changes what a lane covers. This runs the 10-bit writer; [`avif_depths`]
/// lists the depths the `transcode` target runs for one input.
pub fn run_case(bytes: &[u8]) -> Option<Result<Output, ProcessingError>> {
    run_case_at_depth(bytes, 10)
}

/// The AVIF depths the `transcode` target runs for `bytes`: 10 and 8 for an
/// AVIF-output selector (bit 2 clear) in transcode mode, only the default
/// otherwise.
pub fn avif_depths(bytes: &[u8]) -> &'static [u8] {
    let Some(parsed) = parse_transcode(bytes) else {
        return &[10];
    };
    if parsed.entry_mode.is_recipe() {
        return &[10];
    }
    if parsed.output_format == OutputFormat::Avif {
        &[10, 8]
    } else {
        &[10]
    }
}

/// [`run_case`] with AVIF output at `depth` (8 or 10); WebP output keeps the
/// default depth, which it requires.
pub fn run_case_at_depth(bytes: &[u8], depth: u8) -> Option<Result<Output, ProcessingError>> {
    let parsed = parse_transcode(bytes)?;
    let (_, result) = run_parsed_with_depth(&parsed, depth);
    Some(result)
}

/// Runs [`pipeline::inspect`] on `bytes` using the driver's input limits.
pub fn run_inspect_case(bytes: &[u8]) -> Option<Result<ImageMetadata, ProcessingError>> {
    let parsed = parse_transcode(bytes)?;
    let limits = InspectionLimits::default()
        .with_max_input_bytes(MAX_INPUT_BYTES)
        .with_max_input_pixels(MAX_INPUT_PIXELS);
    Some(inspect(parsed.encoded, parsed.kind, &limits))
}

/// Runs [`Engine::run`] (recipe path) on `bytes` using the driver's options
/// and limits.
pub fn run_recipe_case(bytes: &[u8]) -> Option<Result<RecipeOutput, ProcessingError>> {
    let parsed = parse_transcode(bytes)?;
    Some(run_recipe_parsed(&parsed))
}

/// True when `bytes` uses extended framing with recipe entry mode selected.
pub fn is_recipe_case(bytes: &[u8]) -> bool {
    parse_transcode(bytes).is_some_and(|parsed| parsed.entry_mode.is_recipe())
}

fn run_parsed_with_depth(
    parsed: &ParsedTranscode<'_>,
    depth: u8,
) -> (TranscodeRequest, Result<Output, ProcessingError>) {
    let (output_width, output_height) = match (parsed.crop, parsed.match_crop_output) {
        (Some(crop), true) => (crop.width(), crop.height()),
        _ => match parsed.c0 >> 6 {
            0 => (
                1 + u32::from(parsed.c0 & 7),
                1 + u32::from(parsed.encoded[0] % 8),
            ),
            1 => (8192, 1),
            2 => (1, 8192),
            _ => (64, 64),
        },
    };
    // The AVIF lane pins quality, speed and depth explicitly (the engine
    // defaults follow `avifenc` since 2026-11-15); WebP keeps its defaults.
    // When native YUV is requested on the primary pass (`depth == 10`), follow
    // the input AVIF bit depth so 8-, 10-, and 12-bit AVIFs all reach the
    // planar YUV path instead of stopping at depth-mismatch preflight.
    let avif_depth = if parsed.native_yuv_policy != NativeYuvPolicy::Disabled && depth == 10 {
        BitDepth::FollowInput
    } else {
        BitDepth::Exact(depth)
    };
    let avif_chroma = if parsed.native_yuv_policy != NativeYuvPolicy::Disabled {
        if parsed.precision == WorkingPrecision::F64Reference {
            ChromaSubsampling::Yuv444
        } else {
            ChromaSubsampling::Yuv420
        }
    } else {
        ChromaSubsampling::Yuv444
    };
    let output = match parsed.output_format {
        OutputFormat::Avif => OutputSettings::Avif(
            AvifOptions::default()
                .with_quality(60)
                .with_alpha_quality(60)
                .with_speed(10)
                .with_chroma(avif_chroma)
                .with_depth(avif_depth),
        ),
        other => OutputSettings::default_for(other),
    };
    let mut options = TransformOptions::new(OutputGeometry::Exact {
        width: output_width,
        height: output_height,
    })
    .with_output(output)
    .with_profile_policy(parsed.profile_policy)
    .with_hdr_policy(parsed.hdr_policy)
    .with_precision(parsed.precision)
    .with_transform_threads(parsed.transform_threads)
    .with_encoder_threads(parsed.encoder_threads)
    .with_avif_decoder(parsed.avif_decoder)
    .with_native_yuv_policy(parsed.native_yuv_policy)
    .with_decode_scaling(parsed.decode_scaling)
    .with_crop(parsed.crop)
    .with_max_input_bytes(MAX_INPUT_BYTES)
    .with_max_input_pixels(MAX_INPUT_PIXELS)
    .with_max_output_bytes(MAX_OUTPUT_BYTES)
    .with_max_managed_bytes(parsed.max_managed_bytes);
    if !parsed.extended {
        // Legacy 1-byte seeds stay focused on the default reader/policy options.
        options = options
            .with_avif_decoder(AvifDecoder::Dav1d)
            .with_hdr_policy(HdrPolicy::Refuse)
            .with_native_yuv_policy(NativeYuvPolicy::Disabled)
            .with_decode_scaling(DecodeScaling::FullResolution)
            .with_crop(None);
    }
    let request = TranscodeRequest {
        output_format: parsed.output_format,
        width: output_width,
        height: output_height,
    };
    (request, transcode(parsed.encoded, parsed.kind, &options))
}

fn run_recipe_parsed(parsed: &ParsedTranscode<'_>) -> Result<RecipeOutput, ProcessingError> {
    let engine = Engine::new(parsed.transform_threads)?;
    let secondary_variant = matches!(parsed.entry_mode, EntryMode::InspectAndRecipe);
    let preserve_hdr = parsed.hdr_policy == HdrPolicy::Preserve;
    let formats: Vec<OutputFormat> = match (secondary_variant, preserve_hdr) {
        (false, true) => vec![OutputFormat::Avif],
        (true, true) => vec![OutputFormat::JpegXl],
        (false, false) => vec![OutputFormat::Avif, OutputFormat::WebP],
        (true, false) => vec![OutputFormat::JpegXl, OutputFormat::WebP],
    };
    let widths: Vec<u32> = if secondary_variant {
        vec![32]
    } else {
        vec![16, 32]
    };
    let aspect_crop = if secondary_variant {
        RecipeCrop::aspect(1, 1).focus(Focus::Metadata)
    } else {
        RecipeCrop::aspect(16, 9).focus(Focus::Metadata)
    };
    let variant_aspect = Variant::new(aspect_crop)
        .with_widths(widths.clone())
        .with_formats(formats.clone())
        .with_quality(Quality::Low)
        .with_without_enlargement(true);
    let variant_full = Variant::new(RecipeCrop::full())
        .with_widths(widths)
        .with_formats(formats.clone())
        .with_quality(Quality::Low)
        .with_without_enlargement(true);

    let limits = RecipeLimits::default()
        .with_max_targets(8)
        .with_max_output_pixels(262_144)
        .with_max_input_bytes(MAX_INPUT_BYTES)
        .with_max_input_pixels(MAX_INPUT_PIXELS)
        .with_max_managed_bytes(parsed.max_managed_bytes)
        .with_max_output_bytes(MAX_OUTPUT_BYTES);

    let mut recipe = Recipe::new()
        .with_variant(variant_aspect)
        .with_profile_policy(parsed.profile_policy)
        .with_hdr_policy(parsed.hdr_policy)
        .with_precision(parsed.precision)
        .with_avif_decoder(parsed.avif_decoder)
        .with_limits(limits);
    if !secondary_variant {
        recipe = recipe.with_variant(variant_full);
    }
    if formats.contains(&OutputFormat::Avif) {
        recipe = recipe.with_avif_options(
            AvifOptions::default()
                .with_quality(60)
                .with_alpha_quality(60)
                .with_speed(10)
                .with_depth(BitDepth::Exact(10)),
        );
    }
    engine.run(Source::bytes(parsed.encoded, parsed.kind), &recipe)
}

/// What the JPEG XL output lane asked for, so the target can check the result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JxlOutRequest {
    /// Lossless effort 2 rather than lossy VarDCT.
    pub lossless: bool,
    /// The requested output size.
    pub geometry: JxlOutGeometry,
}

/// Output geometry of the JPEG XL output lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JxlOutGeometry {
    /// Exactly this width and height (`transcode`).
    Exact(u32, u32),
    /// Fit inside a square of this edge, never enlarged
    /// (`OutputGeometry::Resize`):
    /// small inputs keep their own size, so their alpha edges stay intact.
    Inside(u32),
}

/// The JPEG XL output lane.
///
/// Legacy 1-byte framing (`bytes[0] != 0xFF` or `bytes.len() < 4`) uses one
/// control byte `c0` followed by unchanged image bytes:
///
/// - bits 0–1: input JPEG (0), JPEG XL (1), AVIF (2), WebP (3);
/// - bit 2: lossy `VarDCT` (0) or lossless effort 2 (1);
/// - bits 3–4: the profile policy, as in [`run_case`];
/// - bits 5–7: geometry class: 0 small (1–16 per axis, from the input
///   length), 1 8192x1, 2 1x8192, 3 64x64, 4 inside 64x64 without
///   enlargement (keeps a small input's alpha), 5 inside 320x320 without
///   enlargement (crosses the 256-pixel group boundary), 6 and 7 64x64 at
///   the smallest admitted lossy distance (0.05) and the largest below 3.0;
///   lossless ignores the distance. Every other lossy class uses d1.0.
///
/// Extended framing (`[0xFF, c0, c1]` followed by unchanged image bytes) adds
/// a second control byte `c1`:
///
/// - bits 0–1: `transform_threads` (`1..=4`);
/// - bit 2: `encoder_threads` (`1` or `2`);
/// - bit 3: `AvifDecoder::Libaom` when AVIF input;
/// - bits 4–5: `HdrPolicy` (`Refuse`, `ToneMapToSdr(Bt2408Eetf)`, `Preserve`,
///   `ToneMapToSdr(Reinhard)`);
/// - bit 6: `DecodeScaling::JpegHalf`;
/// - bit 7: `Some(Crop::new(2, 2, 16, 16))`.
pub fn run_jxl_out_case(bytes: &[u8]) -> Option<(JxlOutRequest, Result<Output, ProcessingError>)> {
    let (&first, rest) = bytes.split_first()?;
    let (control, c1, encoded) = if first == EXTENDED_FRAME_TAG && rest.len() >= 3 {
        (rest[0], Some(rest[1]), &rest[2..])
    } else {
        (first, None, rest)
    };
    if encoded.is_empty() || encoded.len() > MAX_INPUT_BYTES {
        return None;
    }
    let kind = image_format_from_bits(control);
    let lossless = control & 4 != 0;
    let profile_policy = profile_policy_from_bits(kind, control >> 3);
    let class = control >> 5;
    // Mutations change the length, so the small class covers all sizes.
    let small = u32::try_from(encoded.len() % 256).unwrap_or(0);
    let geometry = match class {
        0 => JxlOutGeometry::Exact(1 + small % 16, 1 + small / 16),
        1 => JxlOutGeometry::Exact(8192, 1),
        2 => JxlOutGeometry::Exact(1, 8192),
        4 => JxlOutGeometry::Inside(64),
        5 => JxlOutGeometry::Inside(320),
        _ => JxlOutGeometry::Exact(64, 64),
    };
    let distance = match class {
        6 => JpegXlOptions::MIN_LOSSY_DISTANCE,
        7 => 2.999,
        _ => 1.0,
    };
    let output_geometry = match geometry {
        JxlOutGeometry::Exact(width, height) => OutputGeometry::Exact { width, height },
        JxlOutGeometry::Inside(edge) => OutputGeometry::Resize(
            ResizeOptions::default()
                .with_width(edge)
                .with_height(edge)
                .with_fit(ResizeFit::Inside)
                .with_without_enlargement(true),
        ),
    };
    let (transform_threads, encoder_threads, avif_decoder, hdr_policy, decode_scaling, crop) =
        match c1 {
            Some(ext) => (
                transform_threads_from_bits(ext),
                encoder_threads_from_bit(ext & 4 != 0),
                if kind == ImageFormat::Avif && (ext & 8 != 0) {
                    AvifDecoder::Libaom
                } else {
                    AvifDecoder::Dav1d
                },
                hdr_policy_from_bits(ext >> 4),
                if ext & 64 != 0 {
                    DecodeScaling::JpegHalf
                } else {
                    DecodeScaling::FullResolution
                },
                if ext & 128 != 0 {
                    Some(Crop::new(2, 2, 16, 16))
                } else {
                    None
                },
            ),
            None => (
                threads_count(2),
                Threads::ONE,
                AvifDecoder::Dav1d,
                HdrPolicy::Refuse,
                DecodeScaling::FullResolution,
                None,
            ),
        };
    let options = TransformOptions::new(output_geometry)
        .with_output(OutputSettings::JpegXl(if lossless {
            JpegXlOptions::Lossless(JpegXlLossless::default())
        } else {
            JpegXlOptions::Lossy(JpegXlLossy::default().with_distance(distance))
        }))
        .with_profile_policy(profile_policy)
        .with_hdr_policy(hdr_policy)
        .with_avif_decoder(avif_decoder)
        .with_decode_scaling(decode_scaling)
        .with_crop(crop)
        .with_transform_threads(transform_threads)
        .with_encoder_threads(encoder_threads)
        .with_max_input_bytes(MAX_INPUT_BYTES)
        .with_max_input_pixels(MAX_INPUT_PIXELS)
        .with_max_output_bytes(MAX_OUTPUT_BYTES)
        .with_max_managed_bytes(JXL_OUT_MAX_MANAGED_BYTES);
    let result = transcode(encoded, kind, &options);
    Some((JxlOutRequest { lossless, geometry }, result))
}

/// Runs the full `transcode_jxl_out` fuzz target body on `bytes`, asserting
/// output invariants on `Ok` and `!= ProcessingErrorKind::Internal` on `Err`.
///
/// # Panics
/// On `ProcessingErrorKind::Internal` or any violated JPEG XL output invariant.
pub fn fuzz_jxl_out(bytes: &[u8]) {
    match run_jxl_out_case(bytes) {
        Some((request, Ok(output))) => assert_jxl_output(&request, &output),
        Some((_, Err(error))) => assert_not_internal(&error),
        None => {}
    }
}

/// The JPEG XL codestream signature and the container's signature box.
const JXL_CODESTREAM: [u8; 2] = [0xff, 0x0a];
const JXL_CONTAINER: [u8; 12] = [
    0, 0, 0, 0x0c, b'J', b'X', b'L', b' ', 0x0d, 0x0a, 0x87, 0x0a,
];

/// Cheap invariants of a successful JPEG XL output; panics on a violation,
/// which libFuzzer reports as a crash. The output is decoded back with the
/// workspace decoder and its dimensions (not its pixels) are compared.
///
/// # Panics
/// When the output is not JPEG XL, exceeds the output limit, has other
/// dimensions than requested, or does not decode.
pub fn assert_jxl_output(request: &JxlOutRequest, output: &Output) {
    assert_eq!(output.format, OutputFormat::JpegXl);
    assert!(
        output.bytes.starts_with(&JXL_CODESTREAM) || output.bytes.starts_with(&JXL_CONTAINER),
        "output lacks a JPEG XL signature"
    );
    assert!(output.bytes.len() <= MAX_OUTPUT_BYTES);
    match request.geometry {
        JxlOutGeometry::Exact(width, height) => {
            assert_eq!((output.width, output.height), (width, height));
        }
        JxlOutGeometry::Inside(edge) => {
            assert!((1..=edge).contains(&output.width) && (1..=edge).contains(&output.height));
        }
    }
    let pixels = u64::from(output.width) * u64::from(output.height);
    let info = ferrisma_jxl_decoder::inspect(&output.bytes, pixels)
        .unwrap_or_else(|error| panic!("the engine's JPEG XL output does not parse: {error:?}"));
    assert_eq!((info.width, info.height), (output.width, output.height));
    assert!(matches!(info.channels, 3 | 4), "{} channels", info.channels);
    let mut samples = vec![0.0; info.sample_count().expect("checked size")];
    ferrisma_jxl_decoder::decode_into(&output.bytes, &info, &mut samples, pixels)
        .unwrap_or_else(|error| panic!("the engine's JPEG XL output does not decode: {error:?}"));
}

/// Direct fuzz driver for the recipe XMP focus parser (issue #489).
///
/// Accepts raw XMP bytes (valid UTF-8 directly, invalid byte sequences via
/// lossy UTF-8 decoding with 3-byte `U+FFFD` replacements so multi-byte
/// boundaries are stressed on arbitrary mutations). Exercises identity and
/// input-derived EXIF orientations and asserts normalized coordinate invariants
/// on every parsed region.
pub fn run_xmp_focus_case(bytes: &[u8]) -> Option<(f32, f32, f32, f32)> {
    if bytes.len() > MAX_INPUT_BYTES {
        return None;
    }
    let text = String::from_utf8_lossy(bytes);
    let identity = ferrisma::recipe::__fuzz_parse_xmp_focus(&text, 1000, 500, 1);
    if let Some(region) = identity {
        assert_xmp_focus_invariants(region);
    }
    let orientation = 1 + u16::from(bytes.first().copied().unwrap_or(0) % 8);
    let alt_w = if bytes.len() & 1 == 0 { 4000 } else { 1 };
    let alt_h = if bytes.len() & 2 == 0 { 3000 } else { 1 };
    if let Some(region) = ferrisma::recipe::__fuzz_parse_xmp_focus(&text, alt_w, alt_h, orientation)
    {
        assert_xmp_focus_invariants(region);
    }
    identity
}

fn assert_xmp_focus_invariants((x, y, w, h): (f32, f32, f32, f32)) {
    assert!(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite());
    assert!((0.0..=1.0).contains(&x), "focus x out of [0, 1]: {x}");
    assert!((0.0..=1.0).contains(&y), "focus y out of [0, 1]: {y}");
    assert!(w > 0.0 && w <= 1.0, "focus width out of (0, 1]: {w}");
    assert!(h > 0.0 && h <= 1.0, "focus height out of (0, 1]: {h}");
    assert!(x + w <= 1.0002, "focus x + w out of bounds: {x} + {w}");
    assert!(y + h <= 1.0002, "focus y + h out of bounds: {y} + {h}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrisma::pipeline::{ExecutionPath, MetadataPolicy};

    const JPEG: &[u8] = include_bytes!("../../tests/fixtures/sample.jpg");
    const JXL: &[u8] = include_bytes!("../../tests/fixtures/sample.jxl");
    const AVIF: &[u8] = include_bytes!("../../tests/fixtures/orientation/avif-1.avif");
    const WEBP: &[u8] = include_bytes!("../../tests/fixtures/webp/reference-lossy.webp");
    const RGBA_JXL: &[u8] = include_bytes!("../../tests/fixtures/jxl-lossless/rgba-37x19.jxl");
    const MULTI_GROUP_JXL: &[u8] =
        include_bytes!("../../tests/fixtures/jxl-lossless/rgb-300x260.jxl");
    const HDR_AVIF_HLG: &[u8] = include_bytes!("../../tests/fixtures/avif-color/cicp-hlg.avif");
    const HDR_AVIF_PQ: &[u8] =
        include_bytes!("../../tests/fixtures/avif-color/cicp-pq-identity.avif");
    const HDR_JXL_PQ: &[u8] = include_bytes!("../../tests/fixtures/jxl-color/lossless-pq.jxl");
    const HDR_JXL_HLG: &[u8] = include_bytes!("../../tests/fixtures/jxl-color/lossless-hlg.jxl");
    const AVIF_420_10BIT_ALPHA: &[u8] =
        include_bytes!("../../tests/fixtures/avif-deep/d10-420-alpha-q60.avif");

    /// Minimal valid even-sized 256x256 sequential YUV420 JPEG for `JpegHalf` tests.
    fn synth_even_jpeg_256x256() -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8];
        out.extend_from_slice(&[0xFF, 0xDB, 0x00, 67, 0x00]);
        out.extend_from_slice(&[16u8; 64]);
        out.extend_from_slice(&[0xFF, 0xC4, 0x00, 20, 0x00, 1]);
        out.extend_from_slice(&[0u8; 15]);
        out.push(0x00);
        out.extend_from_slice(&[0xFF, 0xC4, 0x00, 20, 0x10, 1]);
        out.extend_from_slice(&[0u8; 15]);
        out.push(0x00);
        out.extend_from_slice(&[0xFF, 0xC0, 0x00, 17, 8]);
        out.extend_from_slice(&256_u16.to_be_bytes());
        out.extend_from_slice(&256_u16.to_be_bytes());
        out.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0]);
        out.extend_from_slice(&[0xFF, 0xDA, 0x00, 12, 3, 1, 0, 2, 0, 3, 0, 0, 63, 0]);
        // 16x16 = 256 MCUs * 12 zero bits = 384 zero bytes.
        out.extend(std::iter::repeat_n(0u8, 384));
        out.extend_from_slice(&[0xFF, 0xD9]);
        out
    }

    fn framed(selector: u8, image: &[u8]) -> Vec<u8> {
        let mut bytes = vec![selector];
        bytes.extend_from_slice(image);
        bytes
    }

    fn framed_ext(c0: u8, c1: u8, c2: u8, image: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(4 + image.len());
        bytes.extend_from_slice(&[EXTENDED_FRAME_TAG, c0, c1, c2]);
        bytes.extend_from_slice(image);
        bytes
    }

    fn framed_jxl_ext(c0: u8, c1: u8, image: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(3 + image.len());
        bytes.extend_from_slice(&[EXTENDED_FRAME_TAG, c0, c1]);
        bytes.extend_from_slice(image);
        bytes
    }

    #[test]
    fn framed_seeds_reach_the_transform_and_both_encoders() {
        for (selector, image) in [(0, JPEG), (1, JXL), (2, AVIF), (3, WEBP)] {
            for (flag, format) in [(0, OutputFormat::Avif), (4, OutputFormat::WebP)] {
                let data = framed(selector | flag, image);
                fuzz_transcode(&data);
                let output = run_case(&data)
                    .expect("input admitted by the driver")
                    .unwrap_or_else(|error| panic!("selector {}: {error}", selector | flag));
                assert_eq!(output.format, format);
                assert_eq!(output.report.decoder_requests, 1);
                assert!(output.width > 0 && output.height > 0);
                assert!(!output.bytes.is_empty());
                match format {
                    OutputFormat::Avif => assert_eq!(&output.bytes[4..8], b"ftyp"),
                    OutputFormat::WebP => assert_eq!(&output.bytes[..4], b"RIFF"),
                    // `OutputFormat` is non-exhaustive (ADR-0040).
                    other => panic!("unexpected output format {other:?}"),
                }
            }
        }
    }

    /// Runs one framed seed through the JPEG XL output lane and checks the
    /// target's invariants on success and `!= Internal` on error.
    fn jxl_out(selector: u8, image: &[u8]) -> Result<Output, ProcessingError> {
        let data = framed(selector, image);
        let (request, result) = run_jxl_out_case(&data).expect("input admitted by the driver");
        match &result {
            Ok(output) => assert_jxl_output(&request, output),
            Err(error) => assert_not_internal(error),
        }
        result
    }

    #[test]
    fn jxl_output_lane_writes_both_profiles_from_every_input_format() {
        for (selector, image) in [(0, JPEG), (1, JXL), (2, AVIF), (3, WEBP)] {
            // Geometry class 3 (64x64), lossy then lossless, default policy.
            for profile in [0, 4] {
                let control = selector | profile | 3 << 5;
                let output = jxl_out(control, image)
                    .unwrap_or_else(|error| panic!("selector {control:#04x}: {error}"));
                assert_eq!((output.width, output.height), (64, 64));
                assert_eq!(output.report.decoder_requests, 1);
            }
        }
        // The small class 0, the extreme aspect classes (1, 2) and the
        // distance bounds (6, 7) reach the encoder within the lane's budget.
        for class in [0_u8, 1, 2, 6, 7] {
            for profile in [0, 4] {
                let control = profile | class << 5;
                jxl_out(control, JPEG)
                    .unwrap_or_else(|error| panic!("selector {control:#04x}: {error}"));
            }
        }
    }

    #[test]
    fn jxl_output_lane_keeps_alpha_in_both_profiles() {
        for profile in [0, 4] {
            let output = jxl_out(1 | profile | 4 << 5, RGBA_JXL).expect("alpha seed must encode");
            assert_eq!((output.width, output.height), (37, 19));
            let info = ferrisma_jxl_decoder::inspect(&output.bytes, 37 * 19).unwrap();
            assert_eq!(info.channels, 4, "alpha survives the round trip");
        }
        assert!(run_jxl_out_case(&[4]).is_none());
        // Strict policy still rejects the untagged JPEG before encoding.
        let error = jxl_out(4 | 1 << 3, JPEG).unwrap_err();
        assert_eq!(error.kind(), ProcessingErrorKind::UnsupportedColor);
    }

    #[test]
    fn workspace_avif_writer_reaches_both_depths_from_every_input_format() {
        for depth in [8, 10] {
            for (selector, image) in [(0, JPEG), (1, JXL), (2, AVIF), (3, WEBP)] {
                let output = run_case_at_depth(&framed(selector, image), depth)
                    .expect("input admitted by the driver")
                    .expect("fixture must reach the workspace AVIF writer");
                assert_eq!(output.format, OutputFormat::Avif);
                assert_eq!(output.report.encoder_backend, "libavif/aom");
                assert!(!output.bytes.is_empty());
            }
        }
        assert_eq!(avif_depths(&framed(4, JPEG)), &[10]);
        assert_eq!(avif_depths(&framed(0, JPEG)), &[10, 8]);
    }

    /// Issue #499: extended control bytes reach Libaom, native YUV crop
    /// passthrough and planar resize, HDR tone-map and preserve, JpegHalf,
    /// multi-threaded JXL region callbacks, inspect, and Engine::run recipes.
    #[test]
    fn extended_driver_reaches_multithreaded_and_opt_in_engine_paths() {
        // 1. AvifDecoder::Libaom + 4 transform threads + 2 encoder threads.
        let libaom_input = framed_ext(2 | (3 << 6), 3 | 4 | 8, 0, AVIF);
        fuzz_transcode(&libaom_input);
        let libaom_out = run_case(&libaom_input)
            .expect("admitted")
            .expect("Libaom AVIF decode must succeed");
        assert!(
            libaom_out.report.decoder_backend.contains("aom"),
            "expected libaom backend, got {}",
            libaom_out.report.decoder_backend
        );
        assert!(libaom_out.report.transform_threads >= 1);

        // 2. NativeYuvPolicy::GammaDomainStrict crop-only passthrough (even origin, 1:1 output)
        //    on both 8-bit 4:2:0 (`AVIF`) and 10-bit 4:2:0+alpha (`AVIF_420_10BIT_ALPHA`).
        let yuv_crop = framed_ext(2, 1 | (2 << 6), (1 << 1) | 8, AVIF);
        fuzz_transcode(&yuv_crop);
        let yuv_crop_out = run_case(&yuv_crop)
            .expect("admitted")
            .expect("aligned AVIF 8-bit 4:2:0 native YUV crop passthrough must succeed");
        assert_eq!(
            yuv_crop_out.report.execution_path,
            ExecutionPath::NativeYuvCropPassthrough
        );
        assert_eq!((yuv_crop_out.width, yuv_crop_out.height), (4, 4));

        let yuv_420_crop = framed_ext(2, 1 | (2 << 6), (1 << 1) | 8, AVIF_420_10BIT_ALPHA);
        fuzz_transcode(&yuv_420_crop);
        let yuv_420_crop_out = run_case(&yuv_420_crop)
            .expect("admitted")
            .expect("aligned AVIF 10-bit 4:2:0+alpha native YUV crop passthrough must succeed");
        assert_eq!(
            yuv_420_crop_out.report.execution_path,
            ExecutionPath::NativeYuvCropPassthrough
        );

        // 3. NativeYuvPolicy::GammaDomainStrict planar resize + Libaom.
        let yuv_resize = framed_ext(2 | (3 << 6), 2 | 8 | (2 << 6), 0, AVIF);
        fuzz_transcode(&yuv_resize);
        let yuv_resize_out = run_case(&yuv_resize)
            .expect("admitted")
            .expect("AVIF native YUV planar resize must succeed");
        assert_eq!(
            yuv_resize_out.report.execution_path,
            ExecutionPath::NativeYuvPlanarResize
        );

        // 4. NativeYuvPolicy::GammaDomainOrFallback with odd-origin 4:2:0 crop falls back cleanly.
        let yuv_fallback = framed_ext(2, 1 | (1 << 6), (3 << 1) | 8, AVIF_420_10BIT_ALPHA);
        fuzz_transcode(&yuv_fallback);
        let yuv_fallback_out = run_case(&yuv_fallback)
            .expect("admitted")
            .expect("GammaDomainOrFallback must succeed on odd-origin 4:2:0 crop");
        assert_eq!(
            yuv_fallback_out.report.execution_path,
            ExecutionPath::LinearRgb
        );

        // 5. HDR ToneMapToSdr (BT.2408 and Reinhard) and Preserve across AVIF & JXL.
        let hdr_tonemap_avif = framed_ext(2 | 4 | (3 << 6), 3 | (1 << 4), 0, HDR_AVIF_HLG);
        fuzz_transcode(&hdr_tonemap_avif);
        let hdr_tm_out = run_case(&hdr_tonemap_avif)
            .expect("admitted")
            .expect("HDR HLG tone-map to WebP must succeed");
        assert!(hdr_tm_out.report.hdr_tone_mapping.is_some());

        let hdr_reinhard_jxl = framed_ext(1 | 4 | (3 << 6), 2 | (3 << 4), 0, HDR_JXL_PQ);
        fuzz_transcode(&hdr_reinhard_jxl);
        let hdr_r_out = run_case(&hdr_reinhard_jxl)
            .expect("admitted")
            .expect("HDR PQ Reinhard tone-map must succeed");
        assert!(hdr_r_out.report.hdr_tone_mapping.is_some());

        let hdr_preserve_avif = framed_ext(2 | (3 << 6), 3 | (2 << 4), 0, HDR_AVIF_PQ);
        fuzz_transcode(&hdr_preserve_avif);
        let hdr_p_out = run_case(&hdr_preserve_avif)
            .expect("admitted")
            .expect("HDR PQ preserve to 10-bit AVIF must succeed");
        assert!(hdr_p_out.report.hdr_output.is_some());

        // HDR preserve on transcode_jxl_out (lossy + lossless).
        let hdr_jxl_out_input = framed_jxl_ext(1 | (3 << 5), 3 | (2 << 4), HDR_JXL_HLG);
        fuzz_jxl_out(&hdr_jxl_out_input);
        let (req, res) = run_jxl_out_case(&hdr_jxl_out_input).expect("admitted");
        let hdr_jxl_out = res.expect("HDR HLG preserve to JXL must succeed");
        assert_jxl_output(&req, &hdr_jxl_out);
        assert!(hdr_jxl_out.report.hdr_output.is_some());

        // 6. DecodeScaling::JpegHalf on an even-sized sequential JPEG with >= 4x
        //    total downscale (so >= 2x linear-light resize remains after 1/2 IDCT).
        let jpeg_half_input = framed_ext(4 | (3 << 6), 3, 1, &synth_even_jpeg_256x256());
        fuzz_transcode(&jpeg_half_input);
        let jpeg_half_out = run_case(&jpeg_half_input)
            .expect("admitted")
            .expect("JpegHalf must succeed");
        assert_eq!(
            jpeg_half_out.report.decoder_work.decode_scaling_achieved,
            DecodeScaling::JpegHalf
        );

        // 7. Multi-threaded JXL multi-group decode with interior crop (exercises
        //    concurrent unsafe region callback in ferrisma-jxl-decoder).
        let jxl_mt_crop = framed_ext(1 | 4 | (3 << 6), 3, 2 << 1, MULTI_GROUP_JXL);
        fuzz_transcode(&jxl_mt_crop);
        let jxl_mt_out = run_case(&jxl_mt_crop)
            .expect("admitted")
            .expect("multi-threaded JXL region crop must succeed");
        assert!(jxl_mt_out.report.transform_threads >= 1);

        // 8. pipeline::inspect on JPEG and WebP.
        let inspect_jpeg = run_inspect_case(&framed_ext(0, 0, 1 << 4, JPEG))
            .expect("admitted")
            .expect("JPEG inspect must succeed");
        assert_inspect_output(&inspect_jpeg);
        let inspect_webp = run_inspect_case(&framed_ext(3, 0, 1 << 4, WEBP))
            .expect("admitted")
            .expect("WebP inspect must succeed");
        assert_inspect_output(&inspect_webp);

        // 9. Engine::run recipe path across all four input formats + HDR preserve.
        for (fmt_bits, img) in [(0, JPEG), (1, JXL), (2, AVIF), (3, WEBP)] {
            let recipe_bytes = framed_ext(fmt_bits, 3, 2 << 4, img);
            assert!(is_recipe_case(&recipe_bytes));
            fuzz_transcode(&recipe_bytes);
            let out = run_recipe_case(&recipe_bytes)
                .expect("admitted")
                .unwrap_or_else(|e| panic!("recipe failed for format {fmt_bits}: {e}"));
            assert_recipe_output(&out);
        }
        let recipe_hdr = framed_ext(2, 2 | (2 << 4), 2 << 4, HDR_AVIF_PQ);
        fuzz_transcode(&recipe_hdr);
        let recipe_hdr_out = run_recipe_case(&recipe_hdr)
            .expect("admitted")
            .expect("HDR preserve recipe must succeed");
        assert_recipe_output(&recipe_hdr_out);
    }

    #[test]
    #[should_panic(expected = "ProcessingErrorKind::Internal")]
    fn assert_not_internal_panics_on_internal_error() {
        assert_kind_not_internal(ProcessingErrorKind::Internal, "synthetic defect");
    }

    // The workflow supplies its generated corpus here, so these results cover
    // the exact seed bytes that are passed to libFuzzer, including rejections.
    #[test]
    fn campaign_seeds_report_reachability() {
        let Some(root) = std::env::var_os("FERRISMA_FUZZ_SEEDS") else {
            return;
        };

        // 1. `transcode` lane: run every seed through `fuzz_transcode` (which
        //    asserts `!= Internal` and output invariants) and verify specific
        //    reachability / hostile classifications.
        let mut transcode_paths: Vec<_> =
            std::fs::read_dir(std::path::Path::new(&root).join("transcode"))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect();
        transcode_paths.sort();
        assert!(!transcode_paths.is_empty());
        for path in transcode_paths {
            let data = std::fs::read(&path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            fuzz_transcode(&data);
            if is_recipe_case(&data) {
                let result = run_recipe_case(&data).expect("recipe seed admitted");
                match &result {
                    Ok(output) => {
                        assert_recipe_output(output);
                        eprintln!(
                            "transcode/{name} (recipe): {} targets",
                            output.targets.len()
                        );
                    }
                    Err(error) => {
                        assert_not_internal(error);
                        eprintln!("transcode/{name} (recipe): rejected {:?}", error.kind());
                    }
                }
                if name.starts_with("recipe-valid-") {
                    assert!(
                        result.is_ok(),
                        "transcode/{name}: valid recipe seed must encode: {:?}",
                        result.as_ref().err()
                    );
                }
                continue;
            }
            for &depth in avif_depths(&data) {
                let result =
                    run_case_at_depth(&data, depth).expect("campaign seed must be admitted");
                classify_seed_result("transcode", &name, &format!("depth={depth}"), result);
            }
        }

        // 2. `transcode_jxl_out` lane.
        let mut jxl_out_paths: Vec<_> =
            std::fs::read_dir(std::path::Path::new(&root).join("transcode_jxl_out"))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect();
        jxl_out_paths.sort();
        assert!(!jxl_out_paths.is_empty());
        for path in jxl_out_paths {
            let data = std::fs::read(&path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            let (request, result) =
                run_jxl_out_case(&data).expect("campaign seed must be admitted");
            if let Ok(output) = &result {
                assert_jxl_output(&request, output);
            }
            classify_seed_result("transcode_jxl_out", &name, "jxl-out", result);
        }

        // 3. `parse_xmp_focus` lane.
        let xmp_dir = std::path::Path::new(&root).join("parse_xmp_focus");
        let mut xmp_paths: Vec<_> = std::fs::read_dir(&xmp_dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        xmp_paths.sort();
        assert!(!xmp_paths.is_empty());
        let mut parsed_count = 0usize;
        for path in xmp_paths {
            let data = std::fs::read(&path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            let region = run_xmp_focus_case(&data);
            if region.is_some() {
                parsed_count += 1;
            }
            eprintln!("parse_xmp_focus/{name}: {region:?}");
        }
        assert!(
            parsed_count >= 3,
            "expected valid IPTC and MWG seeds to parse focus regions"
        );

        // 4. `png_decode` lane: a `valid-` seed decodes and matches the oracle.
        for (name, data) in lane_seeds(&root, "png_decode") {
            let result = run_png_decode_case(&data).expect("campaign seed must be admitted");
            if name.starts_with("valid-") {
                assert_eq!(result, Ok(PngOracle::Matched), "png_decode/{name}");
            }
            eprintln!("png_decode/{name}: {result:?}");
        }

        // 5. `transcode_png` lane: a `valid-` seed is encoded.
        for (name, data) in lane_seeds(&root, "transcode_png") {
            fuzz_transcode_png(&data);
            let (request, result) = run_png_case(&data).expect("campaign seed must be admitted");
            match result {
                Ok(output) => eprintln!(
                    "transcode_png/{name}: encoded {:?}, {:?}",
                    output.format, output.report.preserved_metadata
                ),
                Err(error) => {
                    assert!(!name.starts_with("valid-"), "transcode_png/{name}: {error}");
                    eprintln!(
                        "transcode_png/{name}: {:?} rejected {:?}",
                        request.output_format,
                        error.kind()
                    );
                }
            }
        }

        // 6. `sanitize_metadata` lane: a `valid-` seed keeps something under
        //    both policies.
        for (name, data) in lane_seeds(&root, "sanitize_metadata") {
            fuzz_sanitize_metadata(&data);
            let raw = split_metadata_case(&data).expect("campaign seed must be admitted");
            for policy in [MetadataPolicy::RightsOnly, MetadataPolicy::KeepSafe] {
                let result = sanitize(raw, policy);
                if name.starts_with("valid-") {
                    let case = result.as_ref().unwrap_or_else(|error| {
                        panic!("sanitize_metadata/{name} ({policy:?}): {error}")
                    });
                    assert!(case.exif.is_some() || case.xmp.is_some());
                }
                eprintln!(
                    "sanitize_metadata/{name} ({policy:?}): {:?}",
                    result
                        .map(|case| (case.exif.map(|e| e.len()), case.xmp.map(|x| x.len())))
                        .map_err(|error| error.kind())
                );
            }
        }
    }

    /// The seeds of one lane in name order; panics when there are none.
    fn lane_seeds(root: &std::ffi::OsStr, lane: &str) -> Vec<(String, Vec<u8>)> {
        let mut seeds: Vec<_> = std::fs::read_dir(std::path::Path::new(root).join(lane))
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, std::fs::read(path).unwrap())
            })
            .collect();
        seeds.sort();
        assert!(!seeds.is_empty(), "no seeds for {lane}");
        seeds
    }

    fn classify_seed_result(
        lane: &str,
        name: &str,
        variant: &str,
        result: Result<Output, ProcessingError>,
    ) {
        if let Err(error) = &result {
            assert_not_internal(error);
        }
        if name == "icc-valid"
            || name == "avif-alpha"
            || name.starts_with("opt-")
            || name.starts_with("mt-")
        {
            assert!(
                result.is_ok(),
                "{lane}/{name} ({variant}): expected seed to reach encoding: {:?}",
                result.as_ref().err()
            );
        } else if name.starts_with("jxl-gray-") {
            // Gray and gray+alpha JPEG XL are expanded to RGB(A) since
            // 2026-11-15 (owner decision, ADR-0043).
            assert!(
                result.is_ok(),
                "{lane}/{name}: gray JPEG XL must reach encoding: {:?}",
                result.as_ref().err()
            );
        } else if name.starts_with("jxl-oversized-toc-section")
            || name.starts_with("jxl-unknown-colour-space")
            || name.starts_with("avif-frame-size-override")
        {
            assert!(
                matches!(&result, Err(error) if error.kind() == ProcessingErrorKind::MalformedInput),
                "{lane}/{name}: got {:?}",
                result.as_ref().err().map(ProcessingError::kind)
            );
        } else if name.starts_with("avif-oversized-alpha-")
            || name.starts_with("jxl-oversized-regular-frame")
            || name.starts_with("jxl-oversized-reference-frame")
            || name.starts_with("jxl-zero-duration-layer-flood")
        {
            assert!(
                matches!(&result, Err(error) if error.kind() == ProcessingErrorKind::InputLimitExceeded),
                "{lane}/{name}: got {:?}",
                result.as_ref().err().map(ProcessingError::kind)
            );
        } else if name.starts_with("jxl-skinny-allocator-cap") {
            assert!(
                matches!(
                    &result,
                    Err(error)
                        if matches!(
                            error.kind(),
                            ProcessingErrorKind::InputLimitExceeded
                                | ProcessingErrorKind::ResourceExhausted
                        )
                ),
                "{lane}/{name}: got {:?}",
                result.as_ref().err().map(ProcessingError::kind)
            );
        } else if name.starts_with("icc-tag-") {
            assert!(
                matches!(&result, Err(error) if error.kind() == ProcessingErrorKind::UnsupportedColor),
                "{lane}/{name}"
            );
        }
        match result {
            Ok(output) => {
                assert!(output.report.decoder_requests > 0);
                assert!(!output.bytes.is_empty());
                if output.format == OutputFormat::Avif {
                    assert_eq!(output.report.encoder_backend, "libavif/aom");
                }
                eprintln!(
                    "{lane}/{name} ({variant}): encoded {:?} via {}",
                    output.format, output.report.encoder_backend
                );
            }
            Err(error) => {
                eprintln!("{lane}/{name} ({variant}): rejected {:?}", error.kind());
            }
        }
    }

    #[test]
    fn xmp_focus_lane_parses_valid_and_survives_multibyte_caps() {
        let iptc = br#"<x:xmpmeta><rdf:RDF><rdf:Description><Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" Iptc4xmpExt:rbUnit="relative" Iptc4xmpExt:rbX="0.2" Iptc4xmpExt:rbY="0.1" Iptc4xmpExt:rbW="0.3" Iptc4xmpExt:rbH="0.4"/></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        assert!(run_xmp_focus_case(iptc).is_some());

        let mwg = br#"<x:xmpmeta><mwg-rs:RegionList><rdf:Bag><rdf:li><mwg-rs:Type>Face</mwg-rs:Type><mwg-rs:Area stArea:x="0.5" stArea:y="0.5" stArea:w="0.2" stArea:h="0.2"/></rdf:li></rdf:Bag></mwg-rs:RegionList></x:xmpmeta>"#;
        assert!(run_xmp_focus_case(mwg).is_some());

        // Multi-byte UTF-8 straddling 2048, 4096, and 65536 byte caps.
        let iptc_cap = format!(
            "<Iptc4xmpExt:RegionBoundary>{}日</Iptc4xmpExt:RegionBoundary>",
            "a".repeat(2048 - 1 - "RegionBoundary>".len())
        );
        assert_eq!(run_xmp_focus_case(iptc_cap.as_bytes()), None);

        let li_cap = format!(
            "<mwg-rs:RegionList><rdf:li>{}日</rdf:li></mwg-rs:RegionList>",
            "a".repeat(4096 - 1 - "<rdf:li>".len())
        );
        assert_eq!(run_xmp_focus_case(li_cap.as_bytes()), None);

        let list_cap = format!(
            "<mwg-rs:RegionList>{}日",
            "a".repeat(65536 - 1 - "RegionList>".len())
        );
        assert_eq!(run_xmp_focus_case(list_cap.as_bytes()), None);

        // Invalid UTF-8 bytes are decoded lossily without panicking.
        let mut invalid = b"<mwg-rs:RegionList><rdf:li>".to_vec();
        invalid.extend(std::iter::repeat_n(0xFF, 5000));
        assert_eq!(run_xmp_focus_case(&invalid), None);
    }

    /// Smoke run 43690971661 (`docs/fuzzing.md`): one TOC section declaring
    /// 4,211,712 + 2^30 - 1 bytes in an 11-byte codestream, found on the
    /// former jxl-oxide reader. The only JPEG XL reader reserves nothing for
    /// it and, like libjxl, reports the file truncated, in every lane.
    #[test]
    fn oversized_jxl_toc_section_is_a_controlled_error() {
        const HOSTILE: &[u8] =
            include_bytes!("../../tests/fixtures/hostile/jxl-oversized-toc-section.jxl");
        for selector in [1, 1 | 4] {
            let error = run_case(&framed(selector, HOSTILE)).unwrap().unwrap_err();
            assert_eq!(error.kind(), ProcessingErrorKind::MalformedInput);
        }
        let error = run_case_at_depth(&framed(1, HOSTILE), 8)
            .unwrap()
            .unwrap_err();
        assert_eq!(error.kind(), ProcessingErrorKind::MalformedInput);
        let (_, result) = run_jxl_out_case(&framed(1 | 3 << 5, HOSTILE)).unwrap();
        assert_eq!(
            result.unwrap_err().kind(),
            ProcessingErrorKind::MalformedInput
        );
    }

    #[test]
    fn strict_policy_and_input_caps_remain_enforced() {
        let strict_jpeg = run_case(&framed(8, JPEG)).unwrap().unwrap_err();
        assert_eq!(strict_jpeg.kind(), ProcessingErrorKind::UnsupportedColor);
        // An embedded ICC is not replaced by the assume-if-missing policy.
        // (Until 2026-11-15 `sample.jxl`, whose enum sRGB is now a typed
        // signal; owner decision, #222.)
        const ICC_JXL: &[u8] = include_bytes!("../../tests/fixtures/parity/rgb-p3-icc.jxl");
        let tagged_jxl = run_case(&framed(1 | 0x10, ICC_JXL)).unwrap().unwrap_err();
        assert_eq!(tagged_jxl.kind(), ProcessingErrorKind::UnsupportedColor);
        assert!(run_case(&[]).is_none());
        assert!(run_case(&[0]).is_none());
        assert!(run_case(&vec![0; MAX_INPUT_BYTES + 2]).is_none());

        // Only the JPEG SOF dimensions change; admission must reject the
        // declared geometry before attempting to render the truncated data.
        let mut oversized = JPEG.to_vec();
        let sof = oversized
            .windows(2)
            .position(|pair| pair == [0xff, 0xc0])
            .unwrap();
        oversized[sof + 5..sof + 7].copy_from_slice(&1001_u16.to_be_bytes());
        oversized[sof + 7..sof + 9].copy_from_slice(&1001_u16.to_be_bytes());
        let error = run_case(&framed(0, &oversized)).unwrap().unwrap_err();
        assert_eq!(error.kind(), ProcessingErrorKind::InputLimitExceeded);

        // The 8192x1 output lane is admitted by the driver but should not
        // bypass the 2 MiB engine budget while building its filter plan.
        let error = run_case(&framed(0x40, JPEG)).unwrap().unwrap_err();
        assert_eq!(error.kind(), ProcessingErrorKind::ResourceExhausted);
    }

    /// Issue #485: crafted AVIF alpha `ispe`, alpha AV1 sequence headers, and
    /// `frame_size_override_flag` key frames must fail promptly in every fuzz
    /// lane (both Dav1d and Libaom, multi-threaded, and recipe) without
    /// allocating 65535x65535 frames.
    #[test]
    fn hostile_avif_pixel_limit_bypasses_are_controlled_errors() {
        let cases: &[(&str, &[u8], ProcessingErrorKind)] = &[
            (
                "avif-oversized-alpha-ispe",
                include_bytes!("../../tests/fixtures/hostile/avif-oversized-alpha-ispe.avif"),
                ProcessingErrorKind::InputLimitExceeded,
            ),
            (
                "avif-oversized-alpha-seqhdr",
                include_bytes!("../../tests/fixtures/hostile/avif-oversized-alpha-seqhdr.avif"),
                ProcessingErrorKind::InputLimitExceeded,
            ),
            (
                "avif-frame-size-override",
                include_bytes!("../../tests/fixtures/hostile/avif-frame-size-override.avif"),
                ProcessingErrorKind::MalformedInput,
            ),
        ];
        for (name, bytes, expected) in cases {
            for selector in [2, 2 | 4] {
                let error = run_case(&framed(selector, bytes)).unwrap().unwrap_err();
                assert_eq!(error.kind(), *expected, "{name} selector={selector}");
            }
            // Libaom + 4 threads.
            let libaom_err = run_case(&framed_ext(2, 3 | 8, 0, bytes))
                .unwrap()
                .unwrap_err();
            assert_eq!(libaom_err.kind(), *expected, "{name} libaom");
            // Native YUV strict + Libaom (precondition check may refuse as
            // UnsupportedInput before bitstream decode; never Internal).
            let yuv_err = run_case(&framed_ext(2, 3 | 8 | (2 << 6), 0, bytes))
                .unwrap()
                .unwrap_err();
            assert_not_internal(&yuv_err);
            assert!(
                yuv_err.kind() == *expected
                    || yuv_err.kind() == ProcessingErrorKind::UnsupportedInput,
                "{name} native-yuv: got {:?}",
                yuv_err.kind()
            );
            // Recipe path.
            let recipe_err = run_recipe_case(&framed_ext(2, 3, 2 << 4, bytes))
                .unwrap()
                .unwrap_err();
            assert_eq!(recipe_err.kind(), *expected, "{name} recipe");
            let error = run_case_at_depth(&framed(2, bytes), 8)
                .unwrap()
                .unwrap_err();
            assert_eq!(error.kind(), *expected, "{name} depth=8");
            let (_, result) = run_jxl_out_case(&framed(2 | 3 << 5, bytes)).unwrap();
            assert_eq!(result.unwrap_err().kind(), *expected, "{name} jxl_out");
        }
    }

    /// Issue #488: crafted JPEG XL oversized regular/reference frames,
    /// zero-duration layer floods, and skinny-allocator-cap bombs must fail
    /// promptly with their true error kinds in every fuzz lane (including
    /// multi-threaded, cropped, recipe, and JXL output).
    #[test]
    fn hostile_jxl_frame_and_memory_limit_regressions_are_controlled_errors() {
        let cases: &[(&str, &[u8], ProcessingErrorKind)] = &[
            (
                "jxl-oversized-regular-frame",
                include_bytes!("../../tests/fixtures/hostile/jxl-oversized-regular-frame.jxl"),
                ProcessingErrorKind::InputLimitExceeded,
            ),
            (
                "jxl-oversized-reference-frame",
                include_bytes!("../../tests/fixtures/hostile/jxl-oversized-reference-frame.jxl"),
                ProcessingErrorKind::InputLimitExceeded,
            ),
            (
                "jxl-zero-duration-layer-flood",
                include_bytes!("../../tests/fixtures/hostile/jxl-zero-duration-layer-flood.jxl"),
                ProcessingErrorKind::InputLimitExceeded,
            ),
            (
                "jxl-skinny-allocator-cap",
                include_bytes!("../../tests/fixtures/hostile/jxl-skinny-allocator-cap.jxl"),
                // Under the fuzz driver's 1 MP pixel cap this is caught early
                // as InputLimitExceeded (under the 100 MP engine default it
                // hits ResourceExhausted).
                ProcessingErrorKind::InputLimitExceeded,
            ),
        ];
        for (name, bytes, expected) in cases {
            for selector in [1, 1 | 4] {
                let error = run_case(&framed(selector, bytes)).unwrap().unwrap_err();
                assert_eq!(error.kind(), *expected, "{name} selector={selector}");
            }
            // Multi-threaded extended mode.
            let mt_err = run_case(&framed_ext(1 | 4, 3, 0, bytes))
                .unwrap()
                .unwrap_err();
            assert_eq!(mt_err.kind(), *expected, "{name} mt");
            // Recipe mode.
            let recipe_err = run_recipe_case(&framed_ext(1, 3, 2 << 4, bytes))
                .unwrap()
                .unwrap_err();
            assert_eq!(recipe_err.kind(), *expected, "{name} recipe");
            // JXL output lane.
            let (_, result) = run_jxl_out_case(&framed(1 | 3 << 5, bytes)).unwrap();
            assert_eq!(result.unwrap_err().kind(), *expected, "{name} jxl_out");
        }
    }
}
