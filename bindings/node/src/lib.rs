#![deny(clippy::all)]

use std::num::NonZeroUsize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use ferrisma::pipeline::{
    AvifOptions, BatchItem, BitDepth, ChromaSubsampling, Engine, ImageFormat, InputProfilePolicy,
    InspectionLimits, JpegXlLossy, JpegXlOptions, Output, OutputFormat, OutputGeometry,
    OutputSettings, ProcessingError, ProcessingErrorKind, ResizeFilter, ResizeFit, ResizeOptions,
    SharpenOptions, Threads, TransformOptions, WebpLossy, WebpOptions, inspect as ferrisma_inspect,
    transcode as ferrisma_transcode,
};
use ferrisma::recipe::{Crop, Focus, Quality, Recipe, RecipeBatchItem, Source};
use napi::bindgen_prelude::{AsyncTask, Buffer, Either, Error, Result, Status, Task};
use napi_derive::napi;

/// The name of an error kind in JavaScript, the same as on the `failure:` line
/// of the `ferrisma` command.
fn kind_name(kind: ProcessingErrorKind) -> &'static str {
    match kind {
        ProcessingErrorKind::InvalidOptions => "invalid-options",
        ProcessingErrorKind::InputLimitExceeded => "input-limit-exceeded",
        ProcessingErrorKind::FeatureDisabled => "feature-disabled",
        ProcessingErrorKind::MalformedInput => "malformed-input",
        ProcessingErrorKind::UnsupportedInput => "unsupported-input",
        ProcessingErrorKind::UnsupportedColor => "unsupported-color",
        ProcessingErrorKind::ResourceExhausted => "resource-exhausted",
        ProcessingErrorKind::OutputLimitExceeded => "output-limit-exceeded",
        ProcessingErrorKind::Cancelled => "cancelled",
        ProcessingErrorKind::EncodeFailed => "encode-failed",
        ProcessingErrorKind::Io => "io",
        ProcessingErrorKind::Internal => "internal",
        // The engine may add kinds; do not report one under another's name.
        _ => "unknown",
    }
}

/// Why one input failed. A single call rejects with it, and a batch returns it
/// in the place of the input, so both give the same code and message.
#[derive(Debug)]
struct InputFailure {
    code: Status,
    kind: &'static str,
    message: String,
}

impl From<ProcessingError> for InputFailure {
    fn from(error: ProcessingError) -> Self {
        Self {
            code: Status::GenericFailure,
            kind: kind_name(error.kind()),
            message: error.to_string(),
        }
    }
}

impl From<InputFailure> for Error {
    fn from(failure: InputFailure) -> Self {
        Self::new(failure.code, failure.message)
    }
}

fn parse_input_format(name: &str) -> Result<ImageFormat> {
    match name.to_ascii_lowercase().as_str() {
        "jpeg" | "jpg" => Ok(ImageFormat::Jpeg),
        "webp" => Ok(ImageFormat::WebP),
        "avif" => Ok(ImageFormat::Avif),
        "jxl" | "jpeg-xl" | "jpegxl" => Ok(ImageFormat::JpegXl),
        other => Err(Error::new(
            Status::InvalidArg,
            format!("unsupported input format '{other}'"),
        )),
    }
}

/// Magic-byte format detection for JPEG, WebP, AVIF, and JPEG XL buffers.
fn detect_format(bytes: &[u8]) -> std::result::Result<ImageFormat, InputFailure> {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Ok(ImageFormat::Jpeg);
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok(ImageFormat::WebP);
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return Ok(ImageFormat::Avif);
    }
    if (bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0x0A)
        || (bytes.len() >= 12
            && bytes[0..12]
                == [
                    0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87, 0x0A,
                ])
    {
        return Ok(ImageFormat::JpegXl);
    }
    Err(InputFailure {
        code: Status::InvalidArg,
        // Not "malformed": the bytes may be a valid file of another format.
        kind: kind_name(ProcessingErrorKind::UnsupportedInput),
        message: "could not detect image format from buffer header (pass explicit format)"
            .to_owned(),
    })
}

/// The options that say how to read an input. They hold for every input of a
/// call, so a wrong name rejects the call before any input is read.
#[derive(Clone, Copy)]
struct InputOptions {
    /// `None` detects the format of each input.
    format: Option<ImageFormat>,
    /// `None` is "auto": the policy depends on the color profile of each input.
    policy: Option<InputProfilePolicy>,
}

impl InputOptions {
    fn parse(format: Option<&str>, policy: Option<&str>) -> Result<Self> {
        let policy = match policy.unwrap_or("auto") {
            "auto" => None,
            "strict" => Some(InputProfilePolicy::Strict),
            "assume-srgb" => Some(InputProfilePolicy::AssumeSrgbIfMissing),
            "rendered-icc" => Some(InputProfilePolicy::UseRenderedIcc),
            other => {
                return Err(Error::new(
                    Status::InvalidArg,
                    format!(
                        "invalid profilePolicy '{other}' (expected auto, strict, assume-srgb, rendered-icc)"
                    ),
                ));
            }
        };
        Ok(Self {
            format: format.map(parse_input_format).transpose()?,
            policy,
        })
    }

    /// Resolve the format and the profile policy of one input.
    fn resolve(
        self,
        bytes: &[u8],
    ) -> std::result::Result<(ImageFormat, InputProfilePolicy), InputFailure> {
        let format = match self.format {
            Some(format) => format,
            None => detect_format(bytes)?,
        };
        let policy = match self.policy {
            Some(policy) => policy,
            None if matches!(format, ImageFormat::Jpeg | ImageFormat::WebP) => {
                let meta = ferrisma_inspect(bytes, format, &InspectionLimits::default())?;
                if meta.rendered_icc.is_some() {
                    InputProfilePolicy::UseRenderedIcc
                } else {
                    InputProfilePolicy::AssumeSrgbIfMissing
                }
            }
            None => InputProfilePolicy::UseRenderedIcc,
        };
        Ok((format, policy))
    }
}

/// One entry per input, in input order: the engine ran only the inputs that
/// were prepared, so its results go back between the ones that were not.
fn merge_results<P, O, T>(
    prepared: Vec<std::result::Result<P, InputFailure>>,
    results: Vec<std::result::Result<O, ProcessingError>>,
    convert: impl Fn(O) -> T,
) -> Vec<std::result::Result<T, InputFailure>> {
    let mut results = results.into_iter();
    prepared
        .into_iter()
        .map(|input| {
            input?;
            let result = results.next().expect("one result per prepared input");
            Ok(convert(result?))
        })
        .collect()
}

fn format_name(fmt: OutputFormat) -> String {
    match fmt {
        OutputFormat::Avif => "avif".to_owned(),
        OutputFormat::WebP => "webp".to_owned(),
        OutputFormat::JpegXl => "jxl".to_owned(),
        _ => "unknown".to_owned(),
    }
}

fn parse_output_format(name: &str) -> Result<OutputFormat> {
    match name.to_ascii_lowercase().as_str() {
        "webp" => Ok(OutputFormat::WebP),
        "avif" => Ok(OutputFormat::Avif),
        "jxl" | "jpeg-xl" | "jpegxl" => Ok(OutputFormat::JpegXl),
        other => Err(Error::new(
            Status::InvalidArg,
            format!("unsupported output format '{other}' (expected webp, avif, or jxl)"),
        )),
    }
}

fn resolve_threads(count: Option<u32>) -> Result<Threads> {
    match count.unwrap_or(0) {
        0 => Ok(Threads::Automatic),
        n => {
            let nz = NonZeroUsize::new(n as usize)
                .ok_or_else(|| Error::new(Status::InvalidArg, "threads must be non-negative"))?;
            Ok(Threads::Count(nz))
        }
    }
}

#[napi(object)]
pub struct JsCapabilities {
    pub version: String,
    pub arch: String,
    pub os: String,
    pub jpeg_read: bool,
    pub webp_read: bool,
    pub webp_write: bool,
    pub jxl_read: bool,
    pub jxl_write: bool,
    pub avif_read: bool,
    pub avif_write: bool,
    pub icc: bool,
}

#[napi]
pub fn capabilities() -> JsCapabilities {
    JsCapabilities {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        os: std::env::consts::OS.to_owned(),
        jpeg_read: true,
        webp_read: true,
        webp_write: true,
        jxl_read: true,
        jxl_write: true,
        avif_read: cfg!(feature = "full"),
        avif_write: cfg!(feature = "full"),
        icc: true,
    }
}

#[napi(object)]
pub struct JsImageMetadata {
    pub stored_width: u32,
    pub stored_height: u32,
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    pub has_icc: bool,
    pub has_cicp: bool,
}

#[napi]
pub fn inspect(input: Buffer, format: Option<String>) -> Result<JsImageMetadata> {
    let fmt = match format {
        Some(name) => parse_input_format(&name)?,
        None => detect_format(input.as_ref())?,
    };
    let meta = ferrisma_inspect(input.as_ref(), fmt, &InspectionLimits::default())
        .map_err(|e| Error::new(Status::GenericFailure, e.to_string()))?;
    Ok(JsImageMetadata {
        stored_width: meta.stored_width,
        stored_height: meta.stored_height,
        width: meta.width,
        height: meta.height,
        has_alpha: meta.has_alpha,
        has_icc: meta.rendered_icc.is_some(),
        has_cicp: meta.rendered_cicp.is_some(),
    })
}

#[napi(object)]
#[derive(Clone, Copy)]
pub struct JsSharpenOptions {
    /// Gaussian blur radius sigma in `[0.3, 10.0]` (default `1.0`).
    pub sigma: Option<f64>,
    /// Unsharp-mask strength in `(0.0, 5.0]` (default `0.5`).
    pub amount: Option<f64>,
    /// Linear-light difference threshold in `[0.0, 1.0]` (default `0.0`).
    pub threshold: Option<f64>,
}

fn build_sharpen_options(opts: Option<JsSharpenOptions>) -> Result<Option<SharpenOptions>> {
    let Some(raw) = opts else {
        return Ok(None);
    };
    let mut sharpen = SharpenOptions::default();
    if let Some(sigma) = raw.sigma {
        if !sigma.is_finite() || !(0.3_f64..=10.0_f64).contains(&sigma) {
            return Err(Error::new(
                Status::InvalidArg,
                format!(
                    "sharpen.sigma must be a finite value in {}..={}",
                    SharpenOptions::MIN_SIGMA,
                    SharpenOptions::MAX_SIGMA
                ),
            ));
        }
        let sigma_f32 = sigma as f32;
        if !sigma_f32.is_finite()
            || !(SharpenOptions::MIN_SIGMA..=SharpenOptions::MAX_SIGMA).contains(&sigma_f32)
        {
            return Err(Error::new(
                Status::InvalidArg,
                format!(
                    "sharpen.sigma must be a finite value in {}..={}",
                    SharpenOptions::MIN_SIGMA,
                    SharpenOptions::MAX_SIGMA
                ),
            ));
        }
        sharpen = sharpen.with_sigma(sigma_f32);
    }
    if let Some(amount) = raw.amount {
        if !amount.is_finite() || amount <= 0.0_f64 || amount > 5.0_f64 {
            return Err(Error::new(
                Status::InvalidArg,
                format!(
                    "sharpen.amount must be a finite value in (0.0, {}]",
                    SharpenOptions::MAX_AMOUNT
                ),
            ));
        }
        let amount_f32 = amount as f32;
        if !amount_f32.is_finite() || amount_f32 <= 0.0 || amount_f32 > SharpenOptions::MAX_AMOUNT {
            return Err(Error::new(
                Status::InvalidArg,
                format!(
                    "sharpen.amount must be a finite value in (0.0, {}]",
                    SharpenOptions::MAX_AMOUNT
                ),
            ));
        }
        sharpen = sharpen.with_amount(amount_f32);
    }
    if let Some(threshold) = raw.threshold {
        if !threshold.is_finite() || !(0.0_f64..=1.0_f64).contains(&threshold) {
            return Err(Error::new(
                Status::InvalidArg,
                format!(
                    "sharpen.threshold must be a finite value in {}..={}",
                    SharpenOptions::MIN_THRESHOLD,
                    SharpenOptions::MAX_THRESHOLD
                ),
            ));
        }
        let threshold_f32 = threshold as f32;
        if !threshold_f32.is_finite()
            || !(SharpenOptions::MIN_THRESHOLD..=SharpenOptions::MAX_THRESHOLD)
                .contains(&threshold_f32)
        {
            return Err(Error::new(
                Status::InvalidArg,
                format!(
                    "sharpen.threshold must be a finite value in {}..={}",
                    SharpenOptions::MIN_THRESHOLD,
                    SharpenOptions::MAX_THRESHOLD
                ),
            ));
        }
        sharpen = sharpen.with_threshold(threshold_f32);
    }
    Ok(Some(sharpen))
}

#[napi(object)]
#[derive(Clone)]
pub struct JsTransformOptions {
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// "inside" (default), "cover", or "fill"
    pub fit: Option<String>,
    pub without_enlargement: Option<bool>,
    /// "webp", "avif", or "jxl"
    pub format: String,
    /// "auto" (default), "strict", "assume-srgb", or "rendered-icc"
    pub profile_policy: Option<String>,
    pub webp_quality: Option<f64>,
    pub webp_method: Option<u32>,
    pub avif_quality: Option<u32>,
    pub avif_speed: Option<u32>,
    /// "420" (default) or "444"
    pub avif_chroma: Option<String>,
    /// 8 (default) or 10
    pub avif_depth: Option<u32>,
    pub jxl_distance: Option<f64>,
    /// Explicit input format override
    pub input_format: Option<String>,
    /// Optional post-downscale unsharp-mask sharpening (ADR-0051).
    pub sharpen: Option<JsSharpenOptions>,
    pub threads: Option<u32>,
}

fn narrow_u8(name: &str, value: u32) -> Result<u8> {
    u8::try_from(value).map_err(|_| Error::new(Status::InvalidArg, format!("{name} out of range")))
}

fn build_webp_options(quality: Option<f64>, method: Option<u32>) -> Result<WebpOptions> {
    Ok(WebpOptions::Lossy(
        WebpLossy::default()
            .with_quality(quality.unwrap_or(80.0) as f32)
            .with_method(narrow_u8("webpMethod", method.unwrap_or(4))?),
    ))
}

fn build_avif_options(
    quality: Option<u32>,
    speed: Option<u32>,
    chroma: Option<&str>,
    depth: Option<u32>,
) -> Result<AvifOptions> {
    let chroma = match chroma.unwrap_or("420") {
        "420" => ChromaSubsampling::Yuv420,
        "444" => ChromaSubsampling::Yuv444,
        other => {
            return Err(Error::new(
                Status::InvalidArg,
                format!("invalid avifChroma '{other}' (expected 420 or 444)"),
            ));
        }
    };
    Ok(AvifOptions::default()
        .with_quality(narrow_u8("avifQuality", quality.unwrap_or(60))?)
        .with_speed(narrow_u8("avifSpeed", speed.unwrap_or(6))?)
        .with_chroma(chroma)
        .with_depth(BitDepth::Exact(narrow_u8("avifDepth", depth.unwrap_or(8))?)))
}

fn build_output_settings(opts: &JsTransformOptions) -> Result<OutputSettings> {
    match parse_output_format(&opts.format)? {
        OutputFormat::WebP => Ok(OutputSettings::WebP(build_webp_options(
            opts.webp_quality,
            opts.webp_method,
        )?)),
        OutputFormat::Avif => Ok(OutputSettings::Avif(build_avif_options(
            opts.avif_quality,
            opts.avif_speed,
            opts.avif_chroma.as_deref(),
            opts.avif_depth,
        )?)),
        OutputFormat::JpegXl => {
            let d = opts.jxl_distance.unwrap_or(1.0) as f32;
            Ok(OutputSettings::JpegXl(JpegXlOptions::Lossy(
                JpegXlLossy::default().with_distance(d),
            )))
        }
        _ => Err(Error::new(Status::InvalidArg, "unsupported output format")),
    }
}

fn build_transform_options(
    opts: &JsTransformOptions,
    policy: InputProfilePolicy,
) -> Result<TransformOptions> {
    let mut resize = ResizeOptions::default();
    if let Some(w) = opts.width {
        resize = resize.with_width(w);
    }
    if let Some(h) = opts.height {
        resize = resize.with_height(h);
    }
    let fit = match opts.fit.as_deref().unwrap_or("inside") {
        "inside" => ResizeFit::Inside,
        "cover" => ResizeFit::Cover,
        "fill" => ResizeFit::Fill,
        other => {
            return Err(Error::new(
                Status::InvalidArg,
                format!("invalid fit '{other}' (expected inside, cover, or fill)"),
            ));
        }
    };
    resize = resize
        .with_fit(fit)
        .with_without_enlargement(opts.without_enlargement.unwrap_or(false));

    let mut tx = TransformOptions::new(OutputGeometry::Resize(resize))
        .with_filter(ResizeFilter::Lanczos3)
        .with_sharpen(build_sharpen_options(opts.sharpen)?)
        .with_output(build_output_settings(opts)?)
        .with_profile_policy(policy);
    if let Some(t) = opts.threads {
        let th = resolve_threads(Some(t))?;
        tx = tx.with_transform_threads(th).with_encoder_threads(th);
    }
    Ok(tx)
}

#[napi(object)]
pub struct JsTranscodeOutput {
    pub data: Buffer,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub duration_ms: f64,
    pub peak_managed_bytes: f64,
}

impl From<TranscodeRawResult> for JsTranscodeOutput {
    fn from(raw: TranscodeRawResult) -> Self {
        Self {
            data: Buffer::from(raw.bytes),
            format: raw.format,
            width: raw.width,
            height: raw.height,
            duration_ms: raw.duration_ms,
            peak_managed_bytes: raw.peak_managed_bytes as f64,
        }
    }
}

pub struct TranscodeTask {
    input: Vec<u8>,
    options: JsTransformOptions,
}

pub struct TranscodeRawResult {
    bytes: Vec<u8>,
    format: String,
    width: u32,
    height: u32,
    duration_ms: f64,
    peak_managed_bytes: usize,
}

impl From<Output> for TranscodeRawResult {
    fn from(out: Output) -> Self {
        Self {
            bytes: out.bytes,
            format: format_name(out.format),
            width: out.width,
            height: out.height,
            duration_ms: out.report.timings.total.as_secs_f64() * 1e3,
            peak_managed_bytes: out.report.peak_managed_bytes,
        }
    }
}

impl Task for TranscodeTask {
    type Output = TranscodeRawResult;
    type JsValue = JsTranscodeOutput;

    fn compute(&mut self) -> Result<Self::Output> {
        let input_options = InputOptions::parse(
            self.options.input_format.as_deref(),
            self.options.profile_policy.as_deref(),
        )?;
        let base_tx = build_transform_options(&self.options, InputProfilePolicy::Strict)?;
        let (fmt, policy) = input_options.resolve(&self.input)?;
        let tx = base_tx.with_profile_policy(policy);
        let out = ferrisma_transcode(&self.input, fmt, &tx).map_err(InputFailure::from)?;
        Ok(out.into())
    }

    fn resolve(&mut self, _env: napi::Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output.into())
    }
}

#[napi]
pub fn transcode(input: Buffer, options: JsTransformOptions) -> AsyncTask<TranscodeTask> {
    AsyncTask::new(TranscodeTask {
        input: input.to_vec(),
        options,
    })
}

/// Why one input of a batch failed.
#[napi(object)]
pub struct JsBatchItemError {
    /// The `code` of the error a single call rejects with.
    pub code: String,
    /// The engine's error kind, as the `ferrisma` command names it.
    pub kind: String,
    pub message: String,
}

/// Takes the place of the output of an input that failed. It has none of the
/// output's fields, so it cannot pass for one.
#[napi(object)]
pub struct JsFailedBatchItem {
    pub error: JsBatchItemError,
}

impl From<InputFailure> for JsFailedBatchItem {
    fn from(failure: InputFailure) -> Self {
        Self {
            error: JsBatchItemError {
                code: failure.code.as_ref().to_owned(),
                kind: failure.kind.to_owned(),
                message: failure.message,
            },
        }
    }
}

type RawBatchItems<T> = Vec<std::result::Result<T, InputFailure>>;

/// The `items` of a batch and the number of failures among them.
fn js_batch_items<T, J: From<T>>(
    items: RawBatchItems<T>,
) -> (Vec<Either<J, JsFailedBatchItem>>, u32) {
    let failed = items.iter().filter(|item| item.is_err()).count() as u32;
    let items = items
        .into_iter()
        .map(|item| match item {
            Ok(output) => Either::A(output.into()),
            Err(failure) => Either::B(failure.into()),
        })
        .collect();
    (items, failed)
}

#[napi(object)]
pub struct JsBatchResult {
    pub items: Vec<Either<JsTranscodeOutput, JsFailedBatchItem>>,
    pub wall_ms: f64,
    pub failed: u32,
    pub peak_managed_bytes: f64,
    pub threads: u32,
}

pub struct BatchTask {
    inputs: Vec<Vec<u8>>,
    options: JsTransformOptions,
    threads: Option<u32>,
}

pub struct BatchRawResult {
    items: RawBatchItems<TranscodeRawResult>,
    wall_ms: f64,
    peak_managed_bytes: usize,
    threads: u32,
}

impl Task for BatchTask {
    type Output = BatchRawResult;
    type JsValue = JsBatchResult;

    fn compute(&mut self) -> Result<Self::Output> {
        let input_options = InputOptions::parse(
            self.options.input_format.as_deref(),
            self.options.profile_policy.as_deref(),
        )?;
        let mut batch_opts = self.options.clone();
        batch_opts.threads = None; // Engine::transcode_batch schedules 1 thread per image across workers.
        let base_tx = build_transform_options(&batch_opts, InputProfilePolicy::Strict)?;
        let engine = Engine::new(resolve_threads(self.threads)?)
            .map_err(|e| Error::new(Status::GenericFailure, e.to_string()))?;
        let started = Instant::now();

        let prepared: Vec<_> = self
            .inputs
            .iter()
            .map(|bytes| {
                let (fmt, policy) = input_options.resolve(bytes)?;
                let tx = base_tx.clone().with_profile_policy(policy);
                Ok(BatchItem::new(bytes, fmt, tx))
            })
            .collect();
        let batch_items: Vec<BatchItem<'_>> = prepared.iter().flatten().cloned().collect();
        let results = engine.transcode_batch(&batch_items);
        let items = merge_results(prepared, results, TranscodeRawResult::from);
        let wall_ms = started.elapsed().as_secs_f64() * 1e3;

        let peak_managed_bytes = items
            .iter()
            .flatten()
            .map(|item| item.peak_managed_bytes)
            .max()
            .unwrap_or(0);
        Ok(BatchRawResult {
            items,
            wall_ms,
            peak_managed_bytes,
            threads: engine.threads() as u32,
        })
    }

    fn resolve(&mut self, _env: napi::Env, output: Self::Output) -> Result<Self::JsValue> {
        let (items, failed) = js_batch_items(output.items);
        Ok(JsBatchResult {
            items,
            wall_ms: output.wall_ms,
            failed,
            peak_managed_bytes: output.peak_managed_bytes as f64,
            threads: output.threads,
        })
    }
}

#[napi]
pub fn transcode_batch(
    inputs: Vec<Buffer>,
    options: JsTransformOptions,
    threads: Option<u32>,
) -> AsyncTask<BatchTask> {
    let copied: Vec<Vec<u8>> = inputs.into_iter().map(|b| b.to_vec()).collect();
    AsyncTask::new(BatchTask {
        inputs: copied,
        options,
        threads,
    })
}

#[napi(object)]
#[derive(Clone)]
pub struct JsRecipeVariant {
    /// Optional `[aspectW, aspectH]` centered aspect crop; omit for full frame.
    pub aspect: Option<Vec<u32>>,
    pub widths: Vec<u32>,
    pub formats: Vec<String>,
}

#[napi(object)]
#[derive(Clone)]
pub struct JsRecipeOptions {
    pub variants: Vec<JsRecipeVariant>,
    pub profile_policy: Option<String>,
    pub webp_quality: Option<f64>,
    pub webp_method: Option<u32>,
    pub avif_quality: Option<u32>,
    pub avif_speed: Option<u32>,
    pub avif_chroma: Option<String>,
    pub avif_depth: Option<u32>,
    pub input_format: Option<String>,
    /// Optional post-downscale unsharp-mask sharpening (ADR-0051).
    pub sharpen: Option<JsSharpenOptions>,
}

#[napi(object)]
pub struct JsRecipeTarget {
    pub variant_index: u32,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub data: Buffer,
}

#[napi(object)]
pub struct JsRecipeResult {
    pub targets: Vec<JsRecipeTarget>,
    pub decoder_requests: u32,
    pub resize_executions: u32,
    pub shared_intermediate_reuses: u32,
    pub peak_managed_bytes: f64,
    pub duration_ms: f64,
}

fn build_recipe(opts: &JsRecipeOptions, policy: InputProfilePolicy) -> Result<Recipe> {
    if opts.variants.is_empty() {
        return Err(Error::new(
            Status::InvalidArg,
            "recipe requires at least one variant",
        ));
    }
    let mut recipe = Recipe::new();
    let mut emits_webp = false;
    let mut emits_avif = false;
    for v in &opts.variants {
        let crop = match &v.aspect {
            Some(pair) if pair.len() == 2 => Crop::aspect(pair[0], pair[1]).focus(Focus::Center),
            Some(_) => {
                return Err(Error::new(
                    Status::InvalidArg,
                    "variant.aspect must have exactly 2 elements [w, h]",
                ));
            }
            None => Crop::full(),
        };
        let fmts: Vec<OutputFormat> = v
            .formats
            .iter()
            .map(|f| parse_output_format(f))
            .collect::<Result<_>>()?;
        emits_webp |= fmts.contains(&OutputFormat::WebP);
        emits_avif |= fmts.contains(&OutputFormat::Avif);
        recipe = recipe
            .variant(crop)
            .widths(v.widths.clone())
            .formats(fmts)
            .quality(Quality::High);
    }

    // The engine refuses encoder options for a format that no variant emits
    // (ADR-0042). So the defaults of this binding go only to emitted formats,
    // but options the caller set always go to the engine, which refuses them if
    // they have no effect.
    if emits_webp || opts.webp_quality.is_some() || opts.webp_method.is_some() {
        recipe = recipe.with_webp_options(build_webp_options(opts.webp_quality, opts.webp_method)?);
    }
    if emits_avif
        || opts.avif_quality.is_some()
        || opts.avif_speed.is_some()
        || opts.avif_chroma.is_some()
        || opts.avif_depth.is_some()
    {
        recipe = recipe.with_avif_options(build_avif_options(
            opts.avif_quality,
            opts.avif_speed,
            opts.avif_chroma.as_deref(),
            opts.avif_depth,
        )?);
    }

    Ok(recipe
        .with_filter(ResizeFilter::Lanczos3)
        .with_sharpen(build_sharpen_options(opts.sharpen)?)
        .with_profile_policy(policy))
}

struct RecipeTargetRaw {
    variant_index: u32,
    format: String,
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}

pub struct RecipeRawResult {
    targets: Vec<RecipeTargetRaw>,
    decoder_requests: u32,
    resize_executions: u32,
    shared_intermediate_reuses: u32,
    peak_managed_bytes: usize,
    duration_ms: f64,
}

impl From<RecipeRawResult> for JsRecipeResult {
    fn from(raw: RecipeRawResult) -> Self {
        Self {
            targets: raw
                .targets
                .into_iter()
                .map(|t| JsRecipeTarget {
                    variant_index: t.variant_index,
                    format: t.format,
                    width: t.width,
                    height: t.height,
                    data: Buffer::from(t.bytes),
                })
                .collect(),
            decoder_requests: raw.decoder_requests,
            resize_executions: raw.resize_executions,
            shared_intermediate_reuses: raw.shared_intermediate_reuses,
            peak_managed_bytes: raw.peak_managed_bytes as f64,
            duration_ms: raw.duration_ms,
        }
    }
}

fn recipe_output_to_raw(out: ferrisma::recipe::RecipeOutput) -> RecipeRawResult {
    let targets = out
        .targets
        .into_iter()
        .map(|t| RecipeTargetRaw {
            variant_index: t.variant_index as u32,
            format: format_name(t.format),
            width: t.width,
            height: t.height,
            bytes: t.bytes,
        })
        .collect();
    RecipeRawResult {
        targets,
        decoder_requests: out.report.decoder_requests,
        resize_executions: out.report.resize_executions,
        shared_intermediate_reuses: out.report.shared_intermediate_reuses,
        peak_managed_bytes: out.report.peak_managed_bytes,
        duration_ms: out.report.total_duration.as_secs_f64() * 1e3,
    }
}

/// Run `base_recipe` for one input with the profile policy that fits it.
fn run_recipe_for_input(
    engine: &Engine,
    bytes: &[u8],
    input_options: InputOptions,
    base_recipe: &Recipe,
) -> std::result::Result<RecipeRawResult, InputFailure> {
    let (fmt, policy) = input_options.resolve(bytes)?;
    let recipe = base_recipe.clone().with_profile_policy(policy);
    let out = engine.run(Source::bytes(bytes, fmt), &recipe)?;
    Ok(recipe_output_to_raw(out))
}

pub struct RunRecipeTask {
    input: Vec<u8>,
    recipe: JsRecipeOptions,
    threads: Option<u32>,
}

impl Task for RunRecipeTask {
    type Output = RecipeRawResult;
    type JsValue = JsRecipeResult;

    fn compute(&mut self) -> Result<Self::Output> {
        let engine = Engine::new(resolve_threads(self.threads)?)
            .map_err(|e| Error::new(Status::GenericFailure, e.to_string()))?;
        let input_options = InputOptions::parse(
            self.recipe.input_format.as_deref(),
            self.recipe.profile_policy.as_deref(),
        )?;
        let base_recipe = build_recipe(&self.recipe, InputProfilePolicy::Strict)?;
        Ok(run_recipe_for_input(
            &engine,
            &self.input,
            input_options,
            &base_recipe,
        )?)
    }

    fn resolve(&mut self, _env: napi::Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output.into())
    }
}

#[napi]
pub fn run_recipe(
    input: Buffer,
    recipe: JsRecipeOptions,
    threads: Option<u32>,
) -> AsyncTask<RunRecipeTask> {
    AsyncTask::new(RunRecipeTask {
        input: input.to_vec(),
        recipe,
        threads,
    })
}

#[napi(object)]
pub struct JsRecipeBatchResult {
    pub items: Vec<Either<JsRecipeResult, JsFailedBatchItem>>,
    pub wall_ms: f64,
    pub failed: u32,
    pub total_threads: u32,
    pub parallel: u32,
}

pub struct RunRecipeBatchTask {
    inputs: Vec<Vec<u8>>,
    recipe: JsRecipeOptions,
    threads: Option<u32>,
    parallel: Option<u32>,
}

pub struct RecipeBatchRawResult {
    items: RawBatchItems<RecipeRawResult>,
    wall_ms: f64,
    total_threads: u32,
    parallel: u32,
}

/// Run the batch on one engine, which shares its workers between the images.
fn run_recipes_on_engine(
    engine: &Engine,
    inputs: &[Vec<u8>],
    input_options: InputOptions,
    base_recipe: &Recipe,
) -> RawBatchItems<RecipeRawResult> {
    let prepared: Vec<_> = inputs
        .iter()
        .map(|bytes| {
            let (fmt, policy) = input_options.resolve(bytes)?;
            let recipe = base_recipe.clone().with_profile_policy(policy);
            Ok((Source::bytes(bytes, fmt), recipe))
        })
        .collect();
    let batch_items: Vec<RecipeBatchItem<'_>> = prepared
        .iter()
        .flatten()
        .map(|(source, recipe)| RecipeBatchItem::new(source.clone(), recipe))
        .collect();
    let results = engine.run_batch(&batch_items);
    merge_results(prepared, results, recipe_output_to_raw)
}

/// Run the batch on `workers` engines, each with one image at a time.
fn run_recipes_on_workers(
    workers: usize,
    worker_threads: Threads,
    inputs: &[Vec<u8>],
    input_options: InputOptions,
    base_recipe: &Recipe,
) -> Result<RawBatchItems<RecipeRawResult>> {
    let new_engine = || {
        Engine::new(worker_threads).map_err(|e| Error::new(Status::GenericFailure, e.to_string()))
    };
    if workers == 1 {
        let engine = new_engine()?;
        return Ok(inputs
            .iter()
            .map(|bytes| run_recipe_for_input(&engine, bytes, input_options, base_recipe))
            .collect());
    }

    let next_idx = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<_>>> = inputs.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| -> Result<()> {
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let engine = new_engine()?;
            let next_ref = &next_idx;
            let slots_ref = &slots;
            handles.push(scope.spawn(move || {
                loop {
                    let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    if idx >= inputs.len() {
                        break;
                    }
                    let res =
                        run_recipe_for_input(&engine, &inputs[idx], input_options, base_recipe);
                    *slots_ref[idx].lock().expect("slot lock") = Some(res);
                }
            }));
        }
        for h in handles {
            h.join()
                .map_err(|_| Error::new(Status::GenericFailure, "recipe batch worker panicked"))?;
        }
        Ok(())
    })?;
    Ok(slots
        .into_iter()
        .map(|slot| slot.into_inner().expect("slot lock").expect("slot filled"))
        .collect())
}

impl Task for RunRecipeBatchTask {
    type Output = RecipeBatchRawResult;
    type JsValue = JsRecipeBatchResult;

    fn compute(&mut self) -> Result<Self::Output> {
        let input_options = InputOptions::parse(
            self.recipe.input_format.as_deref(),
            self.recipe.profile_policy.as_deref(),
        )?;
        let base_recipe = build_recipe(&self.recipe, InputProfilePolicy::Strict)?;
        let total_engine = Engine::new(resolve_threads(self.threads)?)
            .map_err(|e| Error::new(Status::GenericFailure, e.to_string()))?;
        let total_threads = total_engine.threads();
        let requested_parallel = self.parallel.unwrap_or(0);

        let started = Instant::now();
        let (items, parallel) = if requested_parallel == 0 {
            let items =
                run_recipes_on_engine(&total_engine, &self.inputs, input_options, &base_recipe);
            (items, 0)
        } else {
            let workers = (requested_parallel as usize).min(self.inputs.len()).max(1);
            let worker_threads = NonZeroUsize::new((total_threads / workers).max(1))
                .map_or(Threads::ONE, Threads::Count);
            let items = run_recipes_on_workers(
                workers,
                worker_threads,
                &self.inputs,
                input_options,
                &base_recipe,
            )?;
            (items, workers as u32)
        };

        Ok(RecipeBatchRawResult {
            items,
            wall_ms: started.elapsed().as_secs_f64() * 1e3,
            total_threads: total_threads as u32,
            parallel,
        })
    }

    fn resolve(&mut self, _env: napi::Env, output: Self::Output) -> Result<Self::JsValue> {
        let (items, failed) = js_batch_items(output.items);
        Ok(JsRecipeBatchResult {
            items,
            wall_ms: output.wall_ms,
            failed,
            total_threads: output.total_threads,
            parallel: output.parallel,
        })
    }
}

#[napi]
pub fn run_recipe_batch(
    inputs: Vec<Buffer>,
    recipe: JsRecipeOptions,
    threads: Option<u32>,
    parallel: Option<u32>,
) -> AsyncTask<RunRecipeBatchTask> {
    let copied: Vec<Vec<u8>> = inputs.into_iter().map(|b| b.to_vec()).collect();
    AsyncTask::new(RunRecipeBatchTask {
        inputs: copied,
        recipe,
        threads,
        parallel,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_transform_options(sharpen: Option<JsSharpenOptions>) -> JsTransformOptions {
        JsTransformOptions {
            width: Some(64),
            height: Some(64),
            fit: None,
            without_enlargement: None,
            format: "webp".to_owned(),
            profile_policy: None,
            webp_quality: None,
            webp_method: None,
            avif_quality: None,
            avif_speed: None,
            avif_chroma: None,
            avif_depth: None,
            jxl_distance: None,
            input_format: None,
            sharpen,
            threads: None,
        }
    }

    fn sample_recipe_options(sharpen: Option<JsSharpenOptions>) -> JsRecipeOptions {
        JsRecipeOptions {
            variants: vec![JsRecipeVariant {
                aspect: None,
                widths: vec![64],
                formats: vec!["webp".to_owned()],
            }],
            profile_policy: None,
            webp_quality: None,
            webp_method: None,
            avif_quality: None,
            avif_speed: None,
            avif_chroma: None,
            avif_depth: None,
            input_format: None,
            sharpen,
        }
    }

    #[test]
    fn sharpen_options_validate_f64_before_narrowing_to_f32() {
        // Values outside the f64 domain that would round back into bounds in f32
        // (or underflow to 0.0_f32) must be rejected with Status::InvalidArg.
        let invalid_cases = [
            JsSharpenOptions {
                sigma: Some(0.299_999_99_f64),
                amount: None,
                threshold: None,
            },
            JsSharpenOptions {
                sigma: Some(10.000_000_1_f64),
                amount: None,
                threshold: None,
            },
            JsSharpenOptions {
                sigma: Some(f64::NAN),
                amount: None,
                threshold: None,
            },
            JsSharpenOptions {
                sigma: None,
                amount: Some(5.000_000_01_f64),
                threshold: None,
            },
            JsSharpenOptions {
                sigma: None,
                amount: Some(0.0),
                threshold: None,
            },
            JsSharpenOptions {
                sigma: None,
                amount: Some(1.0e-50_f64),
                threshold: None,
            },
            JsSharpenOptions {
                sigma: None,
                amount: None,
                threshold: Some(1.000_000_01_f64),
            },
            JsSharpenOptions {
                sigma: None,
                amount: None,
                threshold: Some(-1.0e-12_f64),
            },
        ];

        for bad in invalid_cases {
            let err = build_sharpen_options(Some(bad)).unwrap_err();
            assert_eq!(err.status, Status::InvalidArg);
        }

        // Exact JS boundary values must succeed.
        let ok = build_sharpen_options(Some(JsSharpenOptions {
            sigma: Some(0.3_f64),
            amount: Some(5.0_f64),
            threshold: Some(1.0_f64),
        }))
        .unwrap()
        .unwrap();
        assert_eq!(ok.sigma(), SharpenOptions::MIN_SIGMA);
        assert_eq!(ok.amount(), SharpenOptions::MAX_AMOUNT);
        assert_eq!(ok.threshold(), SharpenOptions::MAX_THRESHOLD);
    }

    #[test]
    fn invalid_sharpen_fails_before_input_inspection_across_all_tasks() {
        let bad = Some(JsSharpenOptions {
            sigma: None,
            amount: Some(5.000_000_01_f64),
            threshold: None,
        });
        let malformed = b"not-an-image".to_vec();

        let mut single = TranscodeTask {
            input: malformed.clone(),
            options: sample_transform_options(bad),
        };
        let single_err = single.compute().err().expect("must fail");
        assert_eq!(single_err.status, Status::InvalidArg);
        assert!(single_err.reason.contains("sharpen.amount"));

        let mut batch = BatchTask {
            inputs: vec![malformed.clone()],
            options: sample_transform_options(bad),
            threads: Some(1),
        };
        let batch_err = batch.compute().err().expect("must fail");
        assert_eq!(batch_err.status, Status::InvalidArg);
        assert!(batch_err.reason.contains("sharpen.amount"));

        let mut recipe_single = RunRecipeTask {
            input: malformed.clone(),
            recipe: sample_recipe_options(bad),
            threads: Some(1),
        };
        let recipe_err = recipe_single.compute().err().expect("must fail");
        assert_eq!(recipe_err.status, Status::InvalidArg);
        assert!(recipe_err.reason.contains("sharpen.amount"));

        let mut recipe_batch = RunRecipeBatchTask {
            inputs: vec![malformed],
            recipe: sample_recipe_options(bad),
            threads: Some(1),
            parallel: Some(0),
        };
        let recipe_batch_err = recipe_batch.compute().err().expect("must fail");
        assert_eq!(recipe_batch_err.status, Status::InvalidArg);
        assert!(recipe_batch_err.reason.contains("sharpen.amount"));
    }
}
