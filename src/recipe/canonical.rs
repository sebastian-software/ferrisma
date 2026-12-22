//! Canonical JSON serialization and deterministic SHA-256 hashing for
//! [`super::Recipe`] (ADR-0045 decision 8).
//!
//! Zero external dependencies and `#![forbid(unsafe_code)]`. Two recipes with
//! equivalent parameters—even constructed in different builder method or
//! `quality_for` insertion orders, or with equivalent GCD aspect ratios—produce
//! identical canonical JSON and identical [`RecipeHash`] digests across
//! platforms. List order and multiplicity (`variants`, `widths`, `densities`,
//! `formats`) are preserved because execution preserves them.

use std::fmt::{self, Write as _};

use crate::pipeline::{
    AvifDecoder, AvifOptions, BitDepth, ChromaSubsampling, CompositeLayer, CompositeSource,
    ExtendBackground, ExtendOptions, FlattenOptions, HdrPolicy, HlgReferenceMode, ImageFormat,
    InputProfilePolicy, JpegOptions, JpegScanMode, JpegXlOptions, KernelLevel, MetadataPolicy,
    OutputFormat, PngCompression, PngFilter, PngOptions, ResizeFilter, ToneMapOperator,
    WebpOptions, WorkingPrecision,
};

use super::{CropKind, Focus, Layout, Quality, Recipe, Variant};

/// Stable 256-bit (SHA-256) cache key for a [`Recipe`].
///
/// Computed from [`Recipe::canonical_json`] (schema version `2`) so identical
/// recipes produce the exact same hash across platforms regardless of builder
/// method order, while changes to target order or multiplicity (`variants`,
/// `widths`, `densities`, `formats`) change the hash to match execution order
/// and positional sink assignment.
///
/// # Scope
///
/// `RecipeHash` identifies the recipe parameters only; it does **not** include
/// input image bytes, file-backed overlay contents
/// ([`CompositeSource::Path`], which hashes only the overlay path—unlike
/// [`CompositeSource::Bytes`], which embeds the overlay's SHA-256 content
/// digest), the Ferrisma crate version, or encoder/quality-table revisions.
/// Caches storing encoded output bytes should key on
/// `(input_digest, overlay_content_digests, recipe_hash, ferrisma_version)` so
/// overlay file edits, quality recalibrations, or codec upgrades invalidate
/// stale entries.
///
/// ```
/// use ferrisma::pipeline::OutputFormat;
/// use ferrisma::recipe::{Crop, Quality, Recipe};
///
/// let a = Recipe::new()
///     .variant(Crop::aspect(16, 9))
///     .widths([320, 640])
///     .formats([OutputFormat::Avif, OutputFormat::WebP])
///     .quality(Quality::High);
/// let b = Recipe::new()
///     .variant(Crop::aspect(32, 18))
///     .quality(Quality::High)
///     .formats([OutputFormat::Avif, OutputFormat::WebP])
///     .widths([320, 640]);
/// assert_eq!(a.hash(), b.hash());
/// assert_eq!(a.hash().to_string().len(), 64);
///
/// // Reordering widths changes target execution order and therefore the hash.
/// let reordered = Recipe::new()
///     .variant(Crop::aspect(16, 9))
///     .widths([640, 320])
///     .formats([OutputFormat::Avif, OutputFormat::WebP])
///     .quality(Quality::High);
/// assert_ne!(a.hash(), reordered.hash());
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RecipeHash([u8; 32]);

impl RecipeHash {
    /// Compute the SHA-256 digest of `bytes`.
    pub(crate) fn sha256(bytes: &[u8]) -> Self {
        Self(sha256_digest(bytes))
    }

    /// Raw 32-byte SHA-256 digest.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for RecipeHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for RecipeHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RecipeHash(\"{self}\")")
    }
}

/// Produce the canonical JSON representation of `recipe`, preserving target
/// list order and multiplicity while normalizing object key order, aspect-ratio
/// GCDs, and `-0.0`.
#[allow(clippy::too_many_lines)]
pub(crate) fn canonical_json(recipe: &Recipe) -> String {
    let variants: Vec<String> = recipe
        .variants
        .iter()
        .map(|variant| canonical_variant(variant, recipe.flatten))
        .collect();

    let mut out = String::with_capacity(256);
    out.push('{');
    let _ = write!(out, "\"v\":2");
    let _ = write!(
        out,
        ",\"avif_decoder\":\"{}\"",
        avif_decoder_name(recipe.avif_decoder)
    );
    if !recipe.composites.is_empty() {
        out.push_str(",\"composites\":");
        write_composites(&mut out, &recipe.composites);
    }
    out.push_str(",\"encoder_overrides\":{");
    let mut first_override = true;
    if let Some(avif) = &recipe.encoder_overrides.avif {
        first_override = false;
        out.push_str("\"avif\":");
        write_avif_options(&mut out, avif);
    }
    if let Some(jpeg) = &recipe.encoder_overrides.jpeg {
        if !first_override {
            out.push(',');
        }
        first_override = false;
        out.push_str("\"jpeg\":");
        write_jpeg_options(&mut out, jpeg);
    }
    if let Some(jxl) = &recipe.encoder_overrides.jpeg_xl {
        if !first_override {
            out.push(',');
        }
        first_override = false;
        out.push_str("\"jxl\":");
        write_jxl_options(&mut out, jxl);
    }
    if let Some(png) = &recipe.encoder_overrides.png {
        if !first_override {
            out.push(',');
        }
        first_override = false;
        out.push_str("\"png\":");
        write_png_options(&mut out, png);
    }
    if let Some(webp) = &recipe.encoder_overrides.webp {
        if !first_override {
            out.push(',');
        }
        out.push_str("\"webp\":");
        write_webp_options(&mut out, webp);
    }
    out.push('}');
    if let Some(extend) = recipe.extend {
        out.push_str(",\"extend\":");
        write_extend_options(&mut out, extend);
    }
    let _ = write!(out, ",\"filter\":\"{}\"", filter_name(recipe.filter));
    if let Some(transform) = recipe.user_orientation().canonical_transform_name() {
        let _ = write!(out, ",\"geometry_transform\":\"{transform}\"");
    }
    out.push_str(",\"hdr_policy\":");
    write_hdr_policy(&mut out, recipe.hdr_policy);
    if let Some(ceiling) = recipe.kernel_level_ceiling {
        let _ = write!(out, ",\"kernel_level\":\"{}\"", kernel_level_name(ceiling));
    }
    if recipe.metadata_policy != MetadataPolicy::DropAll {
        let _ = write!(
            out,
            ",\"metadata_policy\":\"{}\"",
            metadata_policy_name(recipe.metadata_policy)
        );
    }
    let _ = write!(
        out,
        ",\"precision\":\"{}\"",
        precision_name(recipe.precision)
    );
    let _ = write!(
        out,
        ",\"profile_policy\":\"{}\"",
        profile_policy_name(recipe.profile_policy)
    );
    if let Some(sharpen) = recipe.sharpen {
        let _ = write!(
            out,
            ",\"sharpen\":{{\"amount\":{},\"sigma\":{},\"threshold\":{}}}",
            canonical_f32(sharpen.amount()),
            canonical_f32(sharpen.sigma()),
            canonical_f32(sharpen.threshold()),
        );
    }
    out.push_str(",\"variants\":[");
    for (idx, variant) in variants.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(variant);
    }
    out.push_str("]}");
    out
}

fn canonical_variant(variant: &Variant, recipe_flatten: Option<FlattenOptions>) -> String {
    let mut out = String::with_capacity(128);
    out.push('{');
    if !variant.composites.is_empty() {
        out.push_str("\"composites\":");
        write_composites(&mut out, &variant.composites);
        out.push(',');
    }
    out.push_str("\"crop\":");
    write_crop(&mut out, variant);

    if let Some(extend) = variant.extend {
        out.push_str(",\"extend\":");
        write_extend_options(&mut out, extend);
    }

    if let Some(flatten) = variant.effective_flatten(recipe_flatten) {
        let _ = write!(out, ",\"flatten\":\"{flatten}\"");
    }

    // Preserve caller format order and multiplicity to match target execution.
    out.push_str(",\"formats\":[");
    for (idx, fmt) in variant.formats.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(out, "\"{}\"", format_name(*fmt));
    }
    out.push(']');

    // Preserve caller layout order and multiplicity to match target execution.
    out.push_str(",\"layout\":");
    match &variant.layout {
        Layout::Widths(widths) => {
            out.push_str("{\"kind\":\"widths\",\"widths\":[");
            for (idx, w) in widths.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{w}");
            }
            out.push_str("]}");
        }
        Layout::WidthsWithIgnoredDensities { widths, densities } => {
            out.push_str("{\"densities\":[");
            for (idx, d) in densities.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{d}");
            }
            out.push_str("],\"kind\":\"widths\",\"widths\":[");
            for (idx, w) in widths.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{w}");
            }
            out.push_str("]}");
        }
        Layout::Css { width, densities } => {
            let _ = write!(out, "{{\"css_width\":{width},\"densities\":[");
            for (idx, d) in densities.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{d}");
            }
            out.push_str("],\"kind\":\"css\"}");
        }
    }

    let _ = write!(out, ",\"quality\":\"{}\"", quality_name(variant.quality));

    if !variant.quality_overrides.is_empty() {
        out.push_str(",\"quality_for\":{");
        for (idx, (width, quality)) in variant.quality_overrides.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            let _ = write!(out, "\"{width}\":\"{}\"", quality_name(*quality));
        }
        out.push('}');
    }

    let _ = write!(
        out,
        ",\"without_enlargement\":{}",
        variant.without_enlargement
    );
    out.push('}');
    out
}

fn write_crop(out: &mut String, variant: &Variant) {
    match variant.crop.kind {
        CropKind::Full { focus } => {
            if let Some(focus) = focus {
                out.push_str("{\"focus\":");
                write_focus(out, focus);
                out.push_str(",\"kind\":\"full\"}");
            } else {
                out.push_str("{\"kind\":\"full\"}");
            }
        }
        CropKind::Rect {
            x,
            y,
            width,
            height,
            focus,
        } => {
            if let Some(focus) = focus {
                out.push_str("{\"focus\":");
                write_focus(out, focus);
                let _ = write!(
                    out,
                    ",\"height\":{height},\"kind\":\"rect\",\"width\":{width},\"x\":{x},\"y\":{y}}}"
                );
            } else {
                let _ = write!(
                    out,
                    "{{\"height\":{height},\"kind\":\"rect\",\"width\":{width},\"x\":{x},\"y\":{y}}}"
                );
            }
        }
        CropKind::Aspect {
            width,
            height,
            focus,
        } => {
            // Normalize aspect ratio by GCD so 16:9 and 32:18 canonicalize identically.
            let g = gcd(width, height).max(1);
            let aw = width / g;
            let ah = height / g;
            let _ = write!(out, "{{\"aspect\":[{aw},{ah}],\"focus\":");
            write_focus(out, focus);
            out.push_str(",\"kind\":\"aspect\"}");
        }
    }
}

fn write_focus(out: &mut String, focus: Focus) {
    match focus {
        Focus::Center => out.push_str("\"center\""),
        Focus::Metadata => out.push_str("\"metadata\""),
        Focus::Point { x, y } => {
            let _ = write!(
                out,
                "{{\"kind\":\"point\",\"x\":{},\"y\":{}}}",
                canonical_f32(x),
                canonical_f32(y)
            );
        }
        Focus::Region {
            x,
            y,
            width,
            height,
        } => {
            let _ = write!(
                out,
                "{{\"height\":{},\"kind\":\"region\",\"width\":{},\"x\":{},\"y\":{}}}",
                canonical_f32(height),
                canonical_f32(width),
                canonical_f32(x),
                canonical_f32(y)
            );
        }
    }
}

fn write_extend_options(out: &mut String, opts: ExtendOptions) {
    out.push_str("{\"background\":");
    match opts.background() {
        ExtendBackground::Edge => out.push_str("\"edge\""),
        ExtendBackground::Solid { r, g, b, a } => {
            let [r, g, b, a] = crate::extend::solid_pixel_u8(r, g, b, a);
            let _ = write!(
                out,
                "{{\"a\":{a},\"b\":{b},\"g\":{g},\"kind\":\"solid\",\"r\":{r}}}"
            );
        }
    }
    let _ = write!(
        out,
        ",\"bottom\":{},\"left\":{},\"right\":{},\"top\":{}}}",
        opts.bottom(),
        opts.left(),
        opts.right(),
        opts.top(),
    );
}

fn write_avif_options(out: &mut String, opts: &AvifOptions) {
    let chroma = match opts.chroma() {
        ChromaSubsampling::Yuv444 => "444",
        ChromaSubsampling::Yuv422 => "422",
        ChromaSubsampling::Yuv420 => "420",
    };
    let _ = write!(
        out,
        "{{\"alpha_quality\":{},\"chroma\":\"{chroma}\",\"depth\":{},\"quality\":{},\"speed\":{}}}",
        opts.alpha_quality(),
        bit_depth_json(opts.depth()),
        opts.quality(),
        opts.speed(),
    );
}

fn write_webp_options(out: &mut String, opts: &WebpOptions) {
    match opts {
        WebpOptions::Lossy(lossy) => {
            let _ = write!(
                out,
                "{{\"method\":{},\"mode\":\"lossy\",\"quality\":{}}}",
                lossy.method(),
                canonical_f32(lossy.quality()),
            );
        }
        WebpOptions::Lossless(lossless) => {
            let _ = write!(
                out,
                "{{\"level\":{},\"mode\":\"lossless\"}}",
                lossless.level()
            );
        }
    }
}

fn write_jpeg_options(out: &mut String, opts: &JpegOptions) {
    let chroma = match opts.chroma() {
        ChromaSubsampling::Yuv444 => "444",
        ChromaSubsampling::Yuv422 => "422",
        ChromaSubsampling::Yuv420 => "420",
    };
    let scan_mode = match opts.scan_mode() {
        JpegScanMode::Baseline => "baseline",
        JpegScanMode::Progressive => "progressive",
    };
    let _ = write!(
        out,
        "{{\"chroma\":\"{chroma}\",\"quality\":{},\"scan_mode\":\"{scan_mode}\"}}",
        opts.quality(),
    );
}

fn write_png_options(out: &mut String, opts: &PngOptions) {
    let comp = match opts.compression() {
        PngCompression::Fastest => "\"fastest\"".to_owned(),
        PngCompression::Fast => "\"fast\"".to_owned(),
        PngCompression::Balanced => "\"balanced\"".to_owned(),
        PngCompression::Best => "\"best\"".to_owned(),
        PngCompression::Level(n) => format!("\"level-{n}\""),
    };
    let filter = match opts.filter() {
        PngFilter::Adaptive => "adaptive",
        PngFilter::None => "none",
        PngFilter::Sub => "sub",
        PngFilter::Up => "up",
        PngFilter::Average => "average",
        PngFilter::Paeth => "paeth",
    };
    let _ = write!(
        out,
        "{{\"compression\":{comp},\"depth\":{},\"filter\":\"{filter}\"}}",
        bit_depth_json(opts.depth()),
    );
}

fn write_jxl_options(out: &mut String, opts: &JpegXlOptions) {
    match opts {
        JpegXlOptions::Lossy(lossy) => {
            let _ = write!(
                out,
                "{{\"depth\":{},\"distance\":{},\"mode\":\"lossy\"}}",
                bit_depth_json(lossy.depth()),
                canonical_f32(lossy.distance()),
            );
        }
        JpegXlOptions::Lossless(lossless) => {
            let _ = write!(
                out,
                "{{\"depth\":{},\"effort\":{},\"mode\":\"lossless\"}}",
                bit_depth_json(lossless.depth()),
                lossless.effort(),
            );
        }
    }
}

fn write_hdr_policy(out: &mut String, policy: HdrPolicy) {
    match policy {
        HdrPolicy::Refuse => out.push_str("\"refuse\""),
        HdrPolicy::Preserve => out.push_str("\"preserve\""),
        HdrPolicy::ToneMapToSdr(opts) => {
            let op = match opts.operator() {
                ToneMapOperator::Bt2408Eetf => "bt2408",
                ToneMapOperator::Reinhard => "reinhard",
                ToneMapOperator::Hable => "hable",
            };
            out.push('{');
            if opts.hlg_mode() == HlgReferenceMode::SceneReferred {
                out.push_str("\"hlg_mode\":\"scene\",");
            }
            let _ = write!(
                out,
                "\"mode\":\"tonemap\",\"operator\":\"{op}\",\"reference_white_nits\":{}",
                canonical_f32(opts.reference_white_nits())
            );
            if let Some(peak) = opts.source_peak_nits() {
                let _ = write!(out, ",\"source_peak_nits\":{}", canonical_f32(peak));
            }
            out.push('}');
        }
    }
}

fn bit_depth_json(depth: BitDepth) -> String {
    match depth {
        BitDepth::FollowInput => "\"follow-input\"".to_owned(),
        BitDepth::Exact(bits) => bits.to_string(),
    }
}

/// Canonical float token: normalizes `-0.0` to `0`, finite floats use exact
/// Rust `Display` (Ryū shortest round-trip decimal), and non-finite values
/// (which validation rejects before execution) are encoded as quoted strings.
fn canonical_f32(value: f32) -> String {
    if !value.is_finite() {
        return format!("\"{value}\"");
    }
    let normalized = if value == 0.0 { 0.0_f32 } else { value };
    format!("{normalized}")
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn format_name(format: OutputFormat) -> &'static str {
    match format {
        OutputFormat::Avif => "avif",
        OutputFormat::WebP => "webp",
        OutputFormat::Png => "png",
        OutputFormat::Jpeg => "jpeg",
        OutputFormat::JpegXl => "jxl",
    }
}

fn quality_name(quality: Quality) -> &'static str {
    match quality {
        Quality::Low => "low",
        Quality::Medium => "medium",
        Quality::High => "high",
        Quality::Lossless => "lossless",
    }
}

fn filter_name(filter: ResizeFilter) -> &'static str {
    match filter {
        ResizeFilter::Area => "area",
        ResizeFilter::Lanczos3 => "lanczos3",
    }
}

fn precision_name(precision: WorkingPrecision) -> &'static str {
    match precision {
        WorkingPrecision::F32 => "f32",
        WorkingPrecision::F64Reference => "f64-reference",
    }
}

fn profile_policy_name(policy: InputProfilePolicy) -> &'static str {
    match policy {
        InputProfilePolicy::Strict => "strict",
        InputProfilePolicy::AssumeSrgbIfMissing => "assume-srgb",
        InputProfilePolicy::UseRenderedIcc => "use-rendered-icc",
    }
}

fn avif_decoder_name(decoder: AvifDecoder) -> &'static str {
    match decoder {
        AvifDecoder::Dav1d => "dav1d",
        AvifDecoder::Libaom => "libaom",
    }
}

fn kernel_level_name(level: KernelLevel) -> &'static str {
    match level {
        KernelLevel::Scalar => "scalar",
        KernelLevel::Neon => "neon",
        KernelLevel::Avx2 => "avx2",
        KernelLevel::Avx512 => "avx512",
    }
}

fn metadata_policy_name(policy: MetadataPolicy) -> &'static str {
    match policy {
        MetadataPolicy::DropAll => "drop",
        MetadataPolicy::RightsOnly => "rights",
        MetadataPolicy::KeepSafe => "safe",
    }
}

fn image_format_name(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Jpeg => "jpeg",
        ImageFormat::WebP => "webp",
        ImageFormat::Png => "png",
        ImageFormat::JpegXl => "jxl",
        ImageFormat::Avif => "avif",
    }
}

fn write_json_escaped_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_composites(out: &mut String, layers: &[CompositeLayer]) {
    out.push('[');
    for (idx, layer) in layers.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"blend_mode\":\"{}\",\"gravity\":\"{}\",\"offset\":[{},{}],\"opacity\":{},\"source\":",
            layer.blend_mode().as_str(),
            layer.gravity().as_str(),
            layer.offset_x(),
            layer.offset_y(),
            canonical_f32(layer.opacity()),
        );
        match layer.source() {
            CompositeSource::Bytes { data, format } => {
                let digest = RecipeHash::sha256(data);
                let _ = write!(
                    out,
                    "{{\"format\":\"{}\",\"kind\":\"bytes\",\"sha256\":\"{digest}\"}}",
                    image_format_name(*format)
                );
            }
            CompositeSource::Path { path, format } => {
                out.push('{');
                if let Some(fmt) = format {
                    let _ = write!(out, "\"format\":\"{}\",", image_format_name(*fmt));
                }
                if let Some(utf8) = path.to_str() {
                    out.push_str("\"kind\":\"path\",\"path\":");
                    write_json_escaped_str(out, utf8);
                } else {
                    write_non_utf8_path(out, path);
                }
                out.push('}');
            }
        }
        out.push('}');
    }
    out.push(']');
}

#[cfg(unix)]
fn write_non_utf8_path(out: &mut String, path: &std::path::Path) {
    use std::os::unix::ffi::OsStrExt;
    out.push_str("\"kind\":\"path\",\"path_bytes_hex\":\"");
    for &byte in path.as_os_str().as_bytes() {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('"');
}

#[cfg(windows)]
fn write_non_utf8_path(out: &mut String, path: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    out.push_str("\"kind\":\"path\",\"path_utf16_hex\":\"");
    for unit in path.as_os_str().encode_wide() {
        let _ = write!(out, "{unit:04x}");
    }
    out.push('"');
}

#[cfg(not(any(unix, windows)))]
fn write_non_utf8_path(out: &mut String, path: &std::path::Path) {
    out.push_str("\"kind\":\"path\",\"path_encoded_hex\":\"");
    for &byte in path.as_os_str().as_encoded_bytes() {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('"');
}

// ---------------------------------------------------------------------------
// Pure-Rust FIPS 180-4 SHA-256 (zero external dependencies, forbid(unsafe_code))
// ---------------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

#[allow(clippy::many_single_char_names)] // Standard FIPS 180-4 SHA-256 register names a..h.
fn sha256_compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0_u32; 64];
    for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
        w[i] = u32::from_be_bytes(*chunk);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

fn sha256_digest(input: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let (blocks, rem) = input.as_chunks::<64>();
    for block in blocks {
        sha256_compress(&mut state, block);
    }

    let mut pad = [0_u8; 64];
    pad[..rem.len()].copy_from_slice(rem);
    pad[rem.len()] = 0x80;
    if rem.len() >= 56 {
        sha256_compress(&mut state, &pad);
        pad = [0_u8; 64];
    }
    let bit_len = (input.len() as u64).wrapping_mul(8);
    pad[56..64].copy_from_slice(&bit_len.to_be_bytes());
    sha256_compress(&mut state, &pad);

    let mut digest = [0_u8; 32];
    for (i, word) in state.iter().enumerate() {
        digest[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

#[cfg(test)]
mod tests {
    use super::RecipeHash;

    /// Verify FIPS 180-4 SHA-256 test vectors.
    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            RecipeHash::sha256(b"").to_string(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            RecipeHash::sha256(b"abc").to_string(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            RecipeHash::sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")
                .to_string(),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_overlay_paths_keep_distinct_canonical_json_and_hashes() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        use crate::pipeline::{CompositeLayer, CompositeSource, OutputFormat};
        use crate::recipe::{Crop, Recipe};

        let p1 = OsStr::from_bytes(b"mark-\x80.png");
        let p2 = OsStr::from_bytes(b"mark-\x81.png");
        let p_replacement = "mark-\u{FFFD}.png";

        let make = |src: CompositeSource| {
            Recipe::new()
                .variant(Crop::full())
                .widths([64])
                .formats([OutputFormat::Png])
                .with_composite(CompositeLayer::new(src))
        };

        let r1 = make(CompositeSource::path(p1));
        let r2 = make(CompositeSource::path(p2));
        let r3 = make(CompositeSource::path(p_replacement));

        assert_ne!(r1.canonical_json(), r2.canonical_json());
        assert_ne!(r1.hash(), r2.hash());
        assert_ne!(r1.hash(), r3.hash());
        assert_ne!(r2.hash(), r3.hash());
        assert!(
            r1.canonical_json()
                .contains("\"path_bytes_hex\":\"6d61726b2d802e706e67\"")
        );
        assert!(
            r2.canonical_json()
                .contains("\"path_bytes_hex\":\"6d61726b2d812e706e67\"")
        );
        assert!(
            r3.canonical_json()
                .contains("\"path\":\"mark-\u{FFFD}.png\"")
        );
    }
}
