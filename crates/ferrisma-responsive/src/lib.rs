//! Build-time responsive image preparation. See the crate README for wire format and limits.

mod cache;
mod framing;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ferrisma::pipeline::{
    self, ImageFormat, InputProfilePolicy, InspectionLimits, OutputFormat, OutputGeometry,
    OutputSettings, TransformOptions, WebpLossy, WebpOptions,
};
pub use framing::{Core, Crop, Frame};
use serde::{Deserialize, Serialize};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_INPUT: usize = 32 << 20;
const MAX_INPUT_PIXELS: u64 = 24_000_000;
const MAX_VARIANT: usize = 16 << 20;
const MAX_TOTAL: usize = 32 << 20;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Webp,
    Jpeg,
    #[default]
    Avif,
}

fn default_formats() -> Vec<Format> {
    vec![Format::default()]
}

/// Lossy WebP controls on the encoder's own integer scales.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct WebpSettings {
    /// 0 through 6, default 4.
    pub method: u8,
    /// 1 through 100, default 75.
    pub quality: u8,
}

impl Default for WebpSettings {
    fn default() -> Self {
        Self {
            method: WebpOptions::DEFAULT_METHOD,
            quality: 75,
        }
    }
}

// A missing field uses the default. Reject explicit null and positional
// arrays, which Option and derived struct deserializers otherwise accept.
fn webp_object<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<WebpSettings>, D::Error> {
    struct Object;
    impl<'de> serde::de::Visitor<'de> for Object {
        type Value = Option<WebpSettings>;

        fn expecting(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            fmt.write_str("a webp settings object")
        }

        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            map: M,
        ) -> std::result::Result<Self::Value, M::Error> {
            WebpSettings::deserialize(serde::de::value::MapAccessDeserializer::new(map)).map(Some)
        }
    }
    deserializer.deserialize_map(Object)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u8,
    /// Standard base64 for a local JPEG, still WebP or PNG.
    pub image: String,
    pub widths: Vec<u32>,
    /// Omit this field on the wire for AVIF only. An explicit empty list is invalid.
    #[serde(default = "default_formats")]
    pub formats: Vec<Format>,
    /// Optional lossy settings shared by all explicitly requested WebP widths.
    #[serde(default, deserialize_with = "webp_object")]
    pub webp: Option<WebpSettings>,
    pub crop: Option<Crop>,
    pub ratio: Option<[u32; 2]>,
    pub core: Option<Core>,
    pub frame: Option<Frame>,
    pub margin: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Variant {
    pub width: u32,
    pub height: u32,
    pub format: Format,
    pub data: String,
    pub cached: bool,
    pub discarded: Vec<String>,
    /// Accounting for the original transcode. This excludes the JSON buffers.
    #[serde(default)]
    pub report: Option<Report>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub decoder_full_frame_buffers: u32,
    pub engine_full_frame_intermediates: u32,
    pub orientation_buffer_bytes: usize,
    pub encoder_output_frame_bytes: usize,
    pub peak_managed_bytes: usize,
    pub input_depth: u8,
    pub output_depth: u8,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Response {
    pub version: u8,
    pub crop: Crop,
    pub variants: Vec<Variant>,
}

#[derive(Clone, Copy)]
struct Input {
    format: ImageFormat,
    profile: InputProfilePolicy,
}

/// Prepare every requested variant or fail the whole request. Inputs with no
/// rendered color information are assumed to be SDR sRGB. Engine errors keep
/// their original type and rejection reason for Rust callers.
pub fn render(request: Request) -> Result<Response> {
    render_inner(request, None)
}

/// Use a private, persistent output cache at an absolute path. Callers control
/// retention. Fail a misconfigured directory before returning any variants.
pub fn render_cached(request: Request, directory: &std::path::Path) -> Result<Response> {
    render_inner(request, Some(directory))
}

fn render_inner(mut request: Request, directory: Option<&std::path::Path>) -> Result<Response> {
    if request.version != 1 {
        return Err("unsupported responsive protocol version".into());
    }
    if !(1..=12).contains(&request.widths.len()) || request.widths.contains(&0) {
        return Err("expected 1 to 12 positive widths".into());
    }
    if !(1..=3).contains(&request.formats.len())
        || request
            .formats
            .iter()
            .enumerate()
            .any(|(i, format)| request.formats[..i].contains(format))
    {
        return Err("expected 1 to 3 distinct output formats".into());
    }
    if let Some(webp) = request.webp {
        if !request.formats.contains(&Format::Webp) {
            return Err("webp settings require webp in formats".into());
        }
        if webp.method > WebpOptions::MAX_METHOD || !(1..=100).contains(&webp.quality) {
            return Err("expected webp method 0..6 and quality 1..100".into());
        }
    }
    if !cfg!(feature = "avif") && request.formats.contains(&Format::Avif) {
        return Err("AVIF output requires the avif feature".into());
    }
    if request.image.len() > MAX_INPUT.div_ceil(3) * 4 {
        return Err("image exceeds 32 MiB".into());
    }
    let source = STANDARD.decode(std::mem::take(&mut request.image))?;
    if source.len() > MAX_INPUT {
        return Err("image exceeds 32 MiB".into());
    }
    let format = match source.as_slice() {
        [0xff, 0xd8, ..] => ImageFormat::Jpeg,
        [137, 80, 78, 71, 13, 10, 26, 10, ..] => ImageFormat::Png,
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => ImageFormat::WebP,
        _ => return Err("expected JPEG, PNG or WebP input".into()),
    };
    let limits = InspectionLimits::default()
        .with_max_input_bytes(MAX_INPUT)
        .with_max_input_pixels(MAX_INPUT_PIXELS);
    let meta = pipeline::inspect(&source, format, &limits)?;
    let input = Input {
        format,
        profile: match (meta.rendered_icc, meta.rendered_cicp) {
            (Some(_), None) => InputProfilePolicy::UseRenderedIcc,
            (None, None) => InputProfilePolicy::AssumeSrgbIfMissing,
            _ => InputProfilePolicy::Strict,
        },
    };
    let crop = request.resolve_crop(meta.width, meta.height)?;
    let sizes = sizes(crop, request.widths, request.formats.len())?;
    let mut variants = Vec::new();
    let cache = directory
        .map(|dir| cache::Cache::new(dir, &source, crop))
        .transpose()?;
    let mut total = 0;
    let webp = request.webp.unwrap_or_default();
    for format in request.formats {
        for &(width, height) in &sizes {
            let render_one = || encode(&source, input, crop, width, height, format, webp);
            let variant = match &cache {
                Some(cache) => cache.variant(width, height, format, webp, render_one)?,
                None => render_one()?,
            };
            // Each base64 string can include up to two padding characters.
            total += variant.data.len() / 4 * 3
                - variant.data.chars().rev().take_while(|c| *c == '=').count();
            if total > MAX_TOTAL {
                return Err("encoded variants exceed 32 MiB".into());
            }
            variants.push(variant);
        }
    }
    Ok(Response {
        version: 1,
        crop,
        variants,
    })
}

fn sizes(crop: Crop, mut widths: Vec<u32>, formats: usize) -> Result<Vec<(u32, u32)>> {
    for width in &mut widths {
        *width = (*width).min(crop.width);
    }
    widths.sort_unstable();
    widths.dedup();
    let mut pixels = 0;
    let mut sizes = Vec::new();
    for width in widths {
        let height = ((u64::from(crop.height) * u64::from(width) + u64::from(crop.width) / 2)
            / u64::from(crop.width))
        .max(1);
        pixels += u64::from(width) * height * formats as u64;
        if pixels > 64_000_000 {
            return Err("requested renditions exceed 64 million pixels".into());
        }
        sizes.push((width, u32::try_from(height)?));
    }
    Ok(sizes)
}

fn encode(
    source: &[u8],
    input: Input,
    crop: Crop,
    width: u32,
    height: u32,
    format: Format,
    webp: WebpSettings,
) -> Result<Variant> {
    let output = match format {
        Format::Webp => OutputSettings::WebP(WebpOptions::Lossy(
            WebpLossy::default()
                .with_method(webp.method)
                .with_quality(f32::from(webp.quality)),
        )),
        Format::Jpeg => OutputSettings::default_for(OutputFormat::Jpeg),
        Format::Avif => OutputSettings::default_for(OutputFormat::Avif),
    };
    let options = TransformOptions::new(OutputGeometry::Exact { width, height })
        .with_crop(Some(pipeline::Crop::new(
            crop.left,
            crop.top,
            crop.width,
            crop.height,
        )))
        .with_profile_policy(input.profile)
        .with_output(output)
        .with_max_input_bytes(MAX_INPUT)
        .with_max_input_pixels(MAX_INPUT_PIXELS)
        .with_max_managed_bytes(512 << 20)
        .with_max_output_bytes(MAX_VARIANT);
    let out = pipeline::transcode(source, input.format, &options)?;
    Ok(Variant {
        width: out.width,
        height: out.height,
        format,
        data: STANDARD.encode(&out.bytes),
        cached: false,
        discarded: out
            .report
            .discarded
            .iter()
            .map(|d| format!("{d:?}"))
            .collect(),
        report: Some(Report {
            decoder_full_frame_buffers: out.report.decoder_full_frame_buffers,
            engine_full_frame_intermediates: out.report.engine_full_frame_intermediates,
            orientation_buffer_bytes: out.report.orientation_buffer_bytes,
            encoder_output_frame_bytes: out.report.encoder_output_frame_bytes,
            peak_managed_bytes: out.report.peak_managed_bytes,
            input_depth: out.report.input_depth,
            output_depth: out.report.output_depth,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_pixel_budget_applies_after_deduplication_across_formats() {
        let crop = Crop {
            left: 0,
            top: 0,
            width: 6000,
            height: 4000,
        };
        assert_eq!(
            sizes(crop, vec![640, 6000, 8000], 2).unwrap(),
            [(640, 427), (6000, 4000)]
        );
        assert!(sizes(crop, vec![5000, 6000], 2).is_err());
        assert!(sizes(crop, vec![6000], 3).is_err());
    }
}
