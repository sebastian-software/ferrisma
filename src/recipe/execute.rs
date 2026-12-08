//! Single-decode multi-target recipe execution (ADR-0045 decision 2).

use std::fs::File;
use std::io::Read;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::cancellation::ProcessingControl;
use crate::color::ColorEncoding;
use crate::decoder::{
    CodecWork, DecodeAccess, DecodeReport, DecodeSource, DecodedRow, DecoderInfo, RowConversion,
    SampleType, WorkCount,
};
use crate::error::Error;
use crate::fast_execute::execute_fast;
use crate::geometry::{Rect, Size};
use crate::graph::Graph;
#[cfg(feature = "jpeg-xl-write")]
use crate::jxl_sink::JxlSink;
use crate::memory::{ManagedBuffer, MemoryBudget};
use crate::orientation::OrientedSource;
#[cfg(any(
    feature = "avif-write",
    feature = "webp-write",
    feature = "jpeg-xl-write"
))]
use crate::pipeline::admitted_output_depths;
use crate::pipeline::{
    AvifDecoder, ColorSignal, DecodeScaling, DecoderWork, Discarded, DiscardedSet, EncodeRequest,
    EncoderBackend, ExplicitSrgb, ImageFormat, InputProfilePolicy, KernelLevel, KernelLevelReason,
    OutputFormat, OutputGeometry, OutputSettings, ProcessingError, ProcessingErrorKind,
    ProcessingReport, RefusalReason, ResizeOptions, Sink as PipelineSink, SourceAccess,
    StageTimings, Threads, TransformOptions, WorkingPrecision, attribute_stage_timings,
    contain_panic, decoder_backend, open_source, public_rect,
};
use crate::quality_execute::execute_quality;
#[cfg(feature = "webp-write")]
use crate::webp_sink::WebpSink;

use super::{
    CropKind, Focus, Recipe, RecipeOutput, RecipeReport, ResolvedFocus, Sink, Source, TargetOutput,
    infer_input_format, resolve_variant_crop, xmp_focus,
};

/// Execute `recipe` against `source`, returning all target outputs in memory.
pub(crate) fn run_recipe(
    engine_threads: usize,
    source: Source<'_>,
    recipe: &Recipe,
    sinks: Option<&mut [Sink<'_>]>,
) -> Result<RecipeOutput, ProcessingError> {
    contain_panic(|| run_recipe_inner(engine_threads, source, recipe, sinks))
}

enum InputData<'a> {
    Borrowed(&'a [u8]),
    Owned(Vec<u8>),
}

impl InputData<'_> {
    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Borrowed(bytes) => bytes,
            Self::Owned(bytes) => bytes.as_slice(),
        }
    }
}

fn load_source(
    source: Source<'_>,
    max_input_bytes: usize,
) -> Result<(InputData<'_>, ImageFormat), ProcessingError> {
    match source {
        Source::Bytes { data, format } => {
            if data.len() > max_input_bytes {
                return Err(ProcessingError::new(
                    ProcessingErrorKind::InputLimitExceeded,
                    "compressed image exceeds max_input_bytes",
                ));
            }
            Ok((InputData::Borrowed(data), format))
        }
        Source::Path { path, format } => {
            let format = match format {
                Some(fmt) => fmt,
                None => infer_input_format(&path)?,
            };
            let mut file = File::open(&path).map_err(|error| {
                ProcessingError::new(
                    ProcessingErrorKind::InvalidOptions,
                    format!("cannot read {}: {error}", path.display()),
                )
            })?;
            let mut data = Vec::new();
            file.by_ref()
                .take(max_input_bytes as u64)
                .read_to_end(&mut data)
                .map_err(|error| {
                    ProcessingError::new(
                        ProcessingErrorKind::MalformedInput,
                        format!("cannot read {}: {error}", path.display()),
                    )
                })?;
            let mut sentinel = [0_u8; 1];
            match file.read_exact(&mut sentinel) {
                Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                    Ok((InputData::Owned(data), format))
                }
                Ok(()) => Err(ProcessingError::new(
                    ProcessingErrorKind::InputLimitExceeded,
                    "compressed image exceeds max_input_bytes",
                )),
                Err(error) => Err(ProcessingError::new(
                    ProcessingErrorKind::MalformedInput,
                    format!("cannot read {}: {error}", path.display()),
                )),
            }
        }
    }
}

struct PlannedTarget {
    variant_index: usize,
    crop: Rect,
    focus_used: ResolvedFocus,
    target_size: Size,
    density: u8,
    format: OutputFormat,
    output_settings: OutputSettings,
    output_depth: u8,
}

#[allow(clippy::too_many_lines)]
fn run_recipe_inner(
    engine_threads: usize,
    source: Source<'_>,
    recipe: &Recipe,
    sinks: Option<&mut [Sink<'_>]>,
) -> Result<RecipeOutput, ProcessingError> {
    let started = Instant::now();
    // 1. Validate recipe parameters and limits before touching any input bytes.
    recipe.validate()?;
    if let Some(sinks) = &sinks
        && sinks.len() != recipe.target_count()
    {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            format!(
                "sink count ({}) must match recipe target count ({})",
                sinks.len(),
                recipe.target_count()
            ),
        ));
    }

    let control = ProcessingControl {
        token: recipe.cancellation_token(),
        deadline: recipe.deadline(),
    };
    control.check()?;

    let recipe_hash = recipe.hash();
    let (input_data, input_format) = load_source(source, recipe.limits.max_input_bytes())?;
    let encoded = input_data.as_slice();

    if input_format != ImageFormat::Avif && recipe.avif_decoder != AvifDecoder::default() {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "avif_decoder applies to AVIF input only",
        ));
    }
    control.check()?;

    // 2. Open the source ONCE and build the validated color/orientation stack.
    let raw_source = open_source(
        encoded,
        input_format,
        recipe.limits.max_input_pixels(),
        recipe.avif_decoder,
    )?;
    control.check()?;
    let stored_size = raw_source.info().size;
    let orientation = raw_source.orientation();

    let mut source = control.wrap_source(raw_source);
    if matches!(
        source.info().layout,
        crate::decoder::ChannelLayout::Rgba | crate::decoder::ChannelLayout::GrayAlpha
    ) && source.info().alpha != crate::color::AlphaMode::Straight
    {
        return Err(Error::UnsupportedAlphaMode.into());
    }
    let dec_backend = decoder_backend(input_format, recipe.avif_decoder);
    let decode_threads = match recipe.precision {
        WorkingPrecision::F64Reference => 1,
        WorkingPrecision::F32 => engine_threads.max(1),
    };
    source.set_decode_threads(decode_threads);

    let base_discarded = source.discarded();
    let hidden_color = Arc::new(AtomicBool::new(false));
    let source: Box<dyn DecodeSource + '_> = if matches!(
        source.info().layout,
        crate::decoder::ChannelLayout::Rgba | crate::decoder::ChannelLayout::GrayAlpha
    ) {
        Box::new(crate::discarded::HiddenColorProbe::new(
            source,
            hidden_color.clone(),
        ))
    } else {
        source
    };
    let source: Box<dyn DecodeSource + '_> = if orientation.is_identity() {
        source
    } else {
        Box::new(OrientedSource::new(source)?.with_threads(decode_threads))
    };

    let upright_size = source.info().size;
    let input_pixels = u64::from(upright_size.width) * u64::from(upright_size.height);
    if input_pixels > recipe.limits.max_input_pixels() {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InputLimitExceeded,
            format!(
                "image has {input_pixels} pixels; configured limit is {}",
                recipe.limits.max_input_pixels()
            ),
        ));
    }

    let budget = MemoryBudget::new(recipe.limits.max_managed_bytes());
    let mut color_signal = ColorSignal::Cicp;
    let typed = source.info().rendered_icc.is_none()
        && source
            .info()
            .rendered_cicp
            .is_some_and(crate::color_contract::is_typed_working_family);
    let source: Box<dyn DecodeSource + '_> =
        if recipe.profile_policy == InputProfilePolicy::UseRenderedIcc && !typed {
            #[cfg(feature = "icc")]
            {
                color_signal = if source.info().rendered_cicp.is_some() {
                    ColorSignal::RenderedIccWithAgreeingCicp
                } else {
                    ColorSignal::RenderedIcc
                };
                Box::new(crate::cms::IccSrgbSource::new_deferred(source, None)?)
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

    let actual: Box<dyn DecodeSource + '_> = if source.info().rendered_icc.is_none()
        && source.info().rendered_cicp.is_none()
        && recipe.profile_policy == InputProfilePolicy::AssumeSrgbIfMissing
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
        let reason = match color {
            ColorEncoding::Unspecified => Some(RefusalReason::ColorSignalMissing),
            ColorEncoding::Icc(_) | ColorEncoding::IccAndCicp { .. } => {
                Some(RefusalReason::RenderedIccRequiresOptIn)
            }
            ColorEncoding::Cicp([_, 16 | 18, ..]) => Some(RefusalReason::HdrTransfer),
            ColorEncoding::Cicp(_) => Some(RefusalReason::UnsupportedColorEncoding),
        };
        return Err(ProcessingError::refused(
            ProcessingErrorKind::UnsupportedColor,
            reason,
            "unsupported or ambiguous rendered color profile; a color-management transform is required",
        ));
    }

    let mut actual = crate::gray::GrayToRgb::wrap(actual);
    let size = actual.info().size;
    let input_depth = actual.info().depth;
    let transparent = actual.info().layout == crate::decoder::ChannelLayout::Rgba;

    // 3. Extract XMP focus metadata only if at least one variant requests it.
    let needs_metadata_focus = recipe.variants.iter().any(|v| {
        matches!(
            v.crop.kind,
            CropKind::Aspect {
                focus: Focus::Metadata,
                ..
            }
        )
    });
    let metadata_focus = if needs_metadata_focus {
        xmp_focus::extract_focus(encoded, input_format, stored_size, orientation)
    } else {
        None
    };

    // 4. Plan all variants and targets, validating output pixel limits, depths,
    //    and compiled encoder features BEFORE decoding any pixels.
    let mut planned: Vec<PlannedTarget> = Vec::with_capacity(recipe.target_count());
    let mut total_output_pixels = 0_u64;
    let mut union_rect: Option<Rect> = None;

    for (variant_index, variant) in recipe.variants.iter().enumerate() {
        let (crop, focus_used) = resolve_variant_crop(variant.crop, size, metadata_focus)?;
        union_rect = Some(match union_rect {
            None => crop,
            Some(existing) => rect_union(existing, crop)?,
        });

        let widths = variant.layout.expand()?;
        for (width, density) in widths {
            let resize_opts = ResizeOptions::default()
                .with_width(width)
                .with_without_enlargement(variant.without_enlargement);
            let (resolved_crop, target_size) = crate::resize_geometry::resolve(crop, &resize_opts)?;
            let target_pixels = u64::from(target_size.width) * u64::from(target_size.height);
            let effective_quality = variant.quality_for(width);

            for &format in &variant.formats {
                total_output_pixels = total_output_pixels.saturating_add(target_pixels);
                if total_output_pixels > recipe.limits.max_output_pixels() {
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::ResourceExhausted,
                        format!(
                            "recipe total output pixels ({total_output_pixels}) exceed configured max_output_pixels ({})",
                            recipe.limits.max_output_pixels()
                        ),
                    ));
                }
                let output_settings =
                    effective_quality.resolve_settings(format, density, &recipe.encoder_overrides);
                let output_depth = validate_target_encoder(
                    format,
                    &output_settings,
                    target_size,
                    input_depth,
                    recipe.limits.max_output_bytes(),
                )?;
                planned.push(PlannedTarget {
                    variant_index,
                    crop: resolved_crop,
                    focus_used,
                    target_size,
                    density,
                    format,
                    output_settings,
                    output_depth,
                });
            }
        }
    }

    let union_rect = union_rect.ok_or_else(|| {
        ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "recipe produced no targets",
        )
    })?;
    control.check()?;

    // Prepare deferred ICC lookup tables once for the union region.
    let union_pixels = u64::from(union_rect.width).saturating_mul(u64::from(union_rect.height));
    actual.prepare_conversion(union_pixels, &budget)?;
    control.check()?;

    let open_duration = started.elapsed();

    // 5. Decode ONCE:
    //    - Single-target recipes stream directly from `actual` without an
    //      extra intermediate region copy.
    //    - Multi-target recipes decode `union_rect` ONCE into a budgeted
    //      immutable `CachedRegion`, then run all targets from it directly
    //      (no cascading) and in parallel across `engine_threads` workers.
    let (mut outputs, decoder_work) = if planned.len() == 1 {
        let target = &planned[0];
        let output = execute_single_target(
            target,
            &mut *actual,
            size,
            transparent,
            input_depth,
            recipe,
            &budget,
            &control,
            color_signal,
            dec_backend,
            base_discarded,
            &hidden_color,
            open_duration,
            decode_threads,
            None,
        )?;
        let work = output.report.decoder_work.clone();
        (vec![output], work)
    } else {
        let decode_started = Instant::now();
        let cached =
            CachedRegion::decode_once(&mut *actual, union_rect, recipe.precision, &budget)?;
        let decode_duration = decode_started.elapsed();
        control.check()?;

        let decoder_work = DecoderWork {
            crop: public_rect(union_rect),
            requested: public_rect(cached.decode_report.requested),
            codec_request: public_rect(cached.decode_report.work.request),
            codec_output: public_rect(cached.decode_report.work.codec_output),
            overfetch_pixels: cached.decode_report.work.overfetch_pixels(),
            reconstructed_pixels: cached.decode_report.work.reconstructed_pixels,
            entropy_rows: cached.decode_report.work.entropy_rows,
            delivered_rows: cached.decode_report.rows,
            wrapper_copied_bytes: cached.decode_report.engine_copied_bytes,
            decode_scaling_requested: DecodeScaling::FullResolution,
            decode_scaling_achieved: DecodeScaling::FullResolution,
        };

        let workers = match recipe.precision {
            WorkingPrecision::F64Reference => 1,
            WorkingPrecision::F32 => engine_threads.min(planned.len()).max(1),
        };
        let target_outputs = execute_cached_targets(
            &planned,
            &cached,
            size,
            transparent,
            input_depth,
            recipe,
            &budget,
            &control,
            color_signal,
            dec_backend,
            base_discarded,
            &hidden_color,
            open_duration,
            decode_duration,
            workers,
        )?;
        (target_outputs, decoder_work)
    };

    // 6. Deliver outputs to caller-provided sinks when using `run_into`.
    if let Some(sinks) = sinks {
        for (target, sink) in outputs.iter_mut().zip(sinks.iter_mut()) {
            match sink {
                Sink::Memory => {}
                Sink::File(path) => {
                    crate::cli::destination::replace(path, |file| {
                        std::io::Write::write_all(file, &target.bytes)
                    })
                    .map_err(|error| {
                        ProcessingError::new(
                            ProcessingErrorKind::EncodeFailed,
                            format!("cannot write {}: {error}", path.display()),
                        )
                    })?;
                    target.bytes.clear();
                }
                Sink::Writer(writer) => {
                    writer.write_all(&target.bytes).map_err(|error| {
                        ProcessingError::new(
                            ProcessingErrorKind::EncodeFailed,
                            format!("cannot write to output sink: {error}"),
                        )
                    })?;
                    target.bytes.clear();
                }
            }
        }
    }

    let peak_managed_bytes = budget.snapshot().peak;
    let report = RecipeReport {
        decoder_requests: 1,
        decoder_work,
        union_crop: public_rect(union_rect),
        peak_managed_bytes,
        recipe_hash,
        total_duration: started.elapsed(),
    };

    Ok(RecipeOutput {
        targets: outputs,
        report,
    })
}

fn rect_union(a: Rect, b: Rect) -> Result<Rect, ProcessingError> {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    let right = a.right().max(b.right());
    let bottom = a.bottom().max(b.bottom());
    Ok(Rect::new(x, y, right - x, bottom - y)?)
}

fn validate_target_encoder(
    format: OutputFormat,
    output_settings: &OutputSettings,
    target_size: Size,
    input_depth: u8,
    max_output_bytes: usize,
) -> Result<u8, ProcessingError> {
    #[cfg(not(feature = "jpeg-xl-write"))]
    let _ = (target_size, max_output_bytes);

    match format {
        OutputFormat::Avif => {
            #[cfg(feature = "avif-write")]
            {
                let backend = crate::pipeline::LibavifBackend::new();
                let admitted = admitted_output_depths(Some(&backend), format);
                crate::output_depth::resolve(
                    output_settings.requested_depth(),
                    input_depth,
                    admitted,
                )
                .map_err(|_| {
                    ProcessingError::new(
                        ProcessingErrorKind::InvalidOptions,
                        "the requested output depth is not one this encoder writes",
                    )
                })
            }
            #[cfg(not(feature = "avif-write"))]
            {
                let _ = (output_settings, input_depth);
                Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the avif-write Cargo feature",
                ))
            }
        }
        OutputFormat::WebP => {
            #[cfg(feature = "webp-write")]
            {
                let admitted = admitted_output_depths(None, format);
                crate::output_depth::resolve(
                    output_settings.requested_depth(),
                    input_depth,
                    admitted,
                )
                .map_err(|_| {
                    ProcessingError::new(
                        ProcessingErrorKind::InvalidOptions,
                        "the requested output depth is not one this encoder writes",
                    )
                })
            }
            #[cfg(not(feature = "webp-write"))]
            {
                let _ = (output_settings, input_depth);
                Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the webp-write Cargo feature",
                ))
            }
        }
        OutputFormat::JpegXl => {
            #[cfg(feature = "jpeg-xl-write")]
            {
                let tmp = TransformOptions::new(OutputGeometry::Exact {
                    width: target_size.width,
                    height: target_size.height,
                })
                .with_output(output_settings.clone())
                .with_max_output_bytes(max_output_bytes);
                JxlSink::validate(&tmp)?;
                let admitted = admitted_output_depths(None, format);
                crate::output_depth::resolve(
                    output_settings.requested_depth(),
                    input_depth,
                    admitted,
                )
                .map_err(|_| {
                    ProcessingError::new(
                        ProcessingErrorKind::InvalidOptions,
                        "the requested output depth is not one this encoder writes",
                    )
                })
            }
            #[cfg(not(feature = "jpeg-xl-write"))]
            {
                let _ = (output_settings, input_depth);
                Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the jpeg-xl-write Cargo feature",
                ))
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn execute_cached_targets(
    planned: &[PlannedTarget],
    cached: &CachedRegion,
    size: Size,
    transparent: bool,
    input_depth: u8,
    recipe: &Recipe,
    budget: &MemoryBudget,
    control: &ProcessingControl<'_>,
    color_signal: ColorSignal,
    dec_backend: &'static str,
    base_discarded: DiscardedSet,
    hidden_color: &AtomicBool,
    open_duration: Duration,
    decode_duration: Duration,
    workers: usize,
) -> Result<Vec<TargetOutput>, ProcessingError> {
    if workers <= 1 {
        let mut results = Vec::with_capacity(planned.len());
        for target in planned {
            control.check()?;
            let mut view = CachedRegionView::new(cached);
            let output = execute_single_target(
                target,
                &mut view,
                size,
                transparent,
                input_depth,
                recipe,
                budget,
                control,
                color_signal,
                dec_backend,
                base_discarded,
                hidden_color,
                open_duration,
                1,
                Some(decode_duration),
            )?;
            results.push(output);
        }
        return Ok(results);
    }

    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<Result<TargetOutput, ProcessingError>>>> =
        planned.iter().map(|_| Mutex::new(None)).collect();
    let (start_tx, start_rx) = std::sync::mpsc::channel::<()>();
    let start_rx = Mutex::new(start_rx);

    let spawned_ok = std::thread::scope(|scope| {
        for _ in 0..workers {
            let start_rx = &start_rx;
            let next = &next;
            let slots = &slots;
            if crate::thread_spawn::spawn(scope, || {
                if start_rx.lock().ok().and_then(|rx| rx.recv().ok()).is_none() {
                    return;
                }
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(target) = planned.get(index) else {
                        break;
                    };
                    let result = contain_panic(|| {
                        let mut view = CachedRegionView::new(cached);
                        execute_single_target(
                            target,
                            &mut view,
                            size,
                            transparent,
                            input_depth,
                            recipe,
                            budget,
                            control,
                            color_signal,
                            dec_backend,
                            base_discarded,
                            hidden_color,
                            open_duration,
                            1,
                            Some(decode_duration),
                        )
                    });
                    if let Ok(mut slot) = slots[index].lock() {
                        *slot = Some(result);
                    }
                }
            })
            .is_err()
            {
                drop(start_tx);
                return false;
            }
        }
        for _ in 0..workers {
            if start_tx.send(()).is_err() {
                return false;
            }
        }
        true
    });

    if !spawned_ok {
        return Err(ProcessingError::new(
            ProcessingErrorKind::ResourceExhausted,
            "could not start a recipe worker",
        ));
    }

    let mut out = Vec::with_capacity(planned.len());
    for slot in slots {
        let item = slot.into_inner().ok().flatten().unwrap_or_else(|| {
            Err(ProcessingError::new(
                ProcessingErrorKind::Internal,
                "a recipe worker stopped before finishing its target",
            ))
        })?;
        out.push(item);
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn execute_single_target(
    target: &PlannedTarget,
    source: &mut dyn DecodeSource,
    size: Size,
    transparent: bool,
    input_depth: u8,
    recipe: &Recipe,
    budget: &MemoryBudget,
    control: &ProcessingControl<'_>,
    color_signal: ColorSignal,
    dec_backend: &'static str,
    base_discarded: DiscardedSet,
    hidden_color: &AtomicBool,
    open_duration: Duration,
    transform_threads: usize,
    shared_decode_duration: Option<Duration>,
) -> Result<TargetOutput, ProcessingError> {
    let target_started = Instant::now();
    let mut discarded = base_discarded;
    discarded.insert_if(
        target.output_depth < input_depth,
        Discarded::PrecisionReduced,
    );

    let mut graph = Graph::new();
    let input = graph.decoded_source(
        size,
        source.info().pixel_format(),
        source.info().semantics(),
    )?;
    let cropped = graph.crop(input, target.crop)?;
    let linear = graph.add_linear_srgb(cropped)?;
    let resized = graph.resize_working(linear, target.target_size, recipe.filter)?;
    let finished = graph.add_srgb8(resized)?;

    let request_rect = Rect::new(0, 0, target.target_size.width, target.target_size.height)?;
    control.check()?;

    // Single encoder thread per target guarantees bit-identity with standalone
    // `transcode` (whose default is `Threads::ONE`) for every format including AVIF.
    let encoder_threads = 1_usize;
    let transform_options = TransformOptions::new(OutputGeometry::Exact {
        width: target.target_size.width,
        height: target.target_size.height,
    })
    .with_output(target.output_settings.clone())
    .with_filter(recipe.filter)
    .with_precision(recipe.precision)
    .with_kernel_level_ceiling(recipe.kernel_level_ceiling)
    .with_encoder_threads(Threads::ONE)
    .with_max_output_bytes(recipe.limits.max_output_bytes())
    .with_max_managed_bytes(recipe.limits.max_managed_bytes());

    #[cfg(feature = "avif-write")]
    let own_avif = (target.format == OutputFormat::Avif).then(crate::pipeline::LibavifBackend::new);
    #[cfg(feature = "avif-write")]
    let backend: Option<&dyn EncoderBackend> = own_avif
        .as_ref()
        .map(|encoder| encoder as &dyn EncoderBackend);
    #[cfg(not(feature = "avif-write"))]
    let backend: Option<&dyn EncoderBackend> = None;

    let mut output_sink = match backend {
        None => match target.format {
            OutputFormat::Avif => {
                return Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the avif-write Cargo feature",
                ));
            }
            OutputFormat::WebP => {
                #[cfg(feature = "webp-write")]
                {
                    PipelineSink::WebP(Box::new(WebpSink::new(
                        target.target_size,
                        &transform_options,
                        encoder_threads,
                        budget,
                    )?))
                }
                #[cfg(not(feature = "webp-write"))]
                {
                    let _ = &transform_options;
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::FeatureDisabled,
                        "enable the webp-write Cargo feature",
                    ));
                }
            }
            OutputFormat::JpegXl => {
                #[cfg(feature = "jpeg-xl-write")]
                {
                    PipelineSink::JpegXl(Box::new(
                        JxlSink::with_depth(
                            target.target_size,
                            &transform_options,
                            budget,
                            target.output_depth,
                            transparent,
                        )?
                        .with_encoder_threads(encoder_threads),
                    ))
                }
                #[cfg(not(feature = "jpeg-xl-write"))]
                {
                    let _ = &transform_options;
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::FeatureDisabled,
                        "enable the jpeg-xl-write Cargo feature",
                    ));
                }
            }
        },
        Some(backend) => {
            let has_deferred_conversion = matches!(
                color_signal,
                ColorSignal::RenderedIcc | ColorSignal::RenderedIccWithAgreeingCicp
            );
            let concurrent_row_producer = crate::fast_execute::has_concurrent_row_producer(
                &graph,
                finished,
                input,
                source,
                request_rect,
                has_deferred_conversion,
                recipe.precision == WorkingPrecision::F32,
                source.has_transposing_orientation(),
                transform_threads,
            )?;
            let request = EncodeRequest {
                output: target.output_settings.clone(),
                width: target.target_size.width,
                height: target.target_size.height,
                has_alpha: transparent,
                depth: target.output_depth,
                threads: encoder_threads,
                max_output_bytes: recipe.limits.max_output_bytes(),
                concurrent_row_producer,
            };
            let frame_reservation =
                budget.reserve_external(backend.required_frame_bytes(&request)?)?;
            PipelineSink::Backend {
                encoder: backend.begin(&request)?,
                failure: None,
                frame_reservation,
            }
        }
    };

    let enc_backend = backend.map_or(
        match target.format {
            OutputFormat::Avif => "libavif/aom",
            OutputFormat::WebP => "libwebp",
            OutputFormat::JpegXl => "libjxl",
        },
        EncoderBackend::name,
    );

    let kernels = match recipe.kernel_level_ceiling {
        Some(ceiling) => ferrisma_kernels::Kernels::with_ceiling(ceiling.to_kernels()),
        None => ferrisma_kernels::Kernels::best(),
    };
    let (kernel_level, kernel_level_reason) = match recipe.precision {
        WorkingPrecision::F32 => (
            KernelLevel::from_kernels(kernels.level()),
            KernelLevelReason::from_kernels(kernels.reason()),
        ),
        WorkingPrecision::F64Reference => {
            (Some(KernelLevel::Scalar), Some(KernelLevelReason::Ceiling))
        }
    };
    let (Some(kernel_level), Some(kernel_level_reason)) = (kernel_level, kernel_level_reason)
    else {
        return Err(ProcessingError::new(
            ProcessingErrorKind::Internal,
            "the kernels selected a level or reason this release does not name",
        ));
    };

    let mut sink_time = Duration::ZERO;
    let processed = match recipe.precision {
        WorkingPrecision::F32 => execute_fast(
            &graph,
            finished,
            input,
            source,
            request_rect,
            budget,
            &kernels,
            transform_threads,
            target.output_depth,
            |y, row| {
                control.check()?;
                let row_started = Instant::now();
                let result = output_sink.write_row(y, row);
                sink_time += row_started.elapsed();
                result
            },
        ),
        WorkingPrecision::F64Reference => execute_quality(
            &graph,
            finished,
            input,
            source,
            request_rect,
            budget,
            target.output_depth,
            |y, row| {
                control.check()?;
                let row_started = Instant::now();
                let result = output_sink.write_row(y, row);
                sink_time += row_started.elapsed();
                result
            },
        ),
    };
    let processed = processed.map_err(|error| output_sink.explain(error))?;
    control.check()?;

    let (kernel_level, kernel_level_reason) =
        if recipe.precision == WorkingPrecision::F32 && !processed.used_kernels {
            (KernelLevel::Scalar, KernelLevelReason::Bypassed)
        } else {
            (kernel_level, kernel_level_reason)
        };

    let encode_started = Instant::now();
    let (encoded_image, actual_encoder_threads) = output_sink.finish(encoder_threads)?;
    control.check()?;

    if encoded_image.bytes.len() > recipe.limits.max_output_bytes() {
        return Err(Error::OutputLimitExceeded {
            needed: encoded_image.bytes.len(),
            limit: recipe.limits.max_output_bytes(),
        }
        .into());
    }

    let (transform, encode) = attribute_stage_timings(
        processed.transform_time,
        sink_time,
        encode_started.elapsed(),
    );
    let input_access = match processed.decoder.access {
        DecodeAccess::FullFrameFallback => SourceAccess::FullFrameFallback,
        DecodeAccess::CodecRegionRequest => SourceAccess::CodecRegionRequest,
    };
    discarded.insert_if(hidden_color.load(Ordering::Relaxed), Discarded::HiddenColor);

    let report = ProcessingReport {
        input_access,
        decoder_requests: processed.decoder_requests,
        decoder_full_frame_buffers: processed.decoder.known_full_frame_buffers,
        engine_full_frame_intermediates: processed.explicit_full_frame_intermediates,
        orientation_buffer_bytes: processed.decoder.engine_buffer_bytes,
        encoder_output_frame_bytes: encoded_image.frame_materialization_bytes,
        peak_managed_bytes: budget.snapshot().peak,
        batch_icc_cache_peak_bytes: 0,
        opaque_decoder_memory: processed.decoder.opaque_codec_memory_unbounded,
        opaque_encoder_memory: encoded_image.opaque_memory,
        decoder_work: DecoderWork {
            crop: public_rect(target.crop),
            requested: public_rect(processed.decoder.requested),
            codec_request: public_rect(processed.decoder.work.request),
            codec_output: public_rect(processed.decoder.work.codec_output),
            overfetch_pixels: processed.decoder.work.overfetch_pixels(),
            reconstructed_pixels: processed.decoder.work.reconstructed_pixels,
            entropy_rows: processed.decoder.work.entropy_rows,
            delivered_rows: processed.decoder.rows,
            wrapper_copied_bytes: processed.decoder.engine_copied_bytes,
            decode_scaling_requested: DecodeScaling::FullResolution,
            decode_scaling_achieved: DecodeScaling::FullResolution,
        },
        color_signal,
        working_precision: recipe.precision,
        kernel_level,
        kernel_level_reason,
        encoder_threads: actual_encoder_threads,
        transform_threads: processed.transform_threads,
        decoder_backend: dec_backend,
        encoder_backend: enc_backend,
        input_depth,
        output_depth: target.output_depth,
        discarded,
        timings: StageTimings {
            open: open_duration,
            decode: shared_decode_duration.unwrap_or(processed.source_time),
            transform,
            encode,
            total: target_started.elapsed(),
        },
    };

    Ok(TargetOutput {
        variant_index: target.variant_index,
        format: target.format,
        width: target.target_size.width,
        height: target.target_size.height,
        density: target.density,
        crop: public_rect(target.crop),
        focus_used: target.focus_used,
        bytes: encoded_image.bytes,
        report,
    })
}

// ---------------------------------------------------------------------------
// Budgeted single-decode shared region buffer (Sync, zero per-target copies)
// ---------------------------------------------------------------------------

enum CachedPixels {
    U8(ManagedBuffer<u8>),
    F32(ManagedBuffer<f32>),
}

struct CachedRegion {
    info: DecoderInfo,
    region: Rect,
    channels: usize,
    row_stride: usize,
    pixels: CachedPixels,
    deferred: Option<Arc<dyn RowConversion>>,
    decode_report: DecodeReport,
}

impl CachedRegion {
    fn decode_once(
        source: &mut dyn DecodeSource,
        region: Rect,
        precision: WorkingPrecision,
        budget: &MemoryBudget,
    ) -> Result<Self, Error> {
        let info = source.info().clone();
        let deferred = match precision {
            WorkingPrecision::F32 => source.defer_conversion(),
            WorkingPrecision::F64Reference => None,
        };
        let (sample_type, channels) = match &deferred {
            Some(conv) => (conv.input_sample(), conv.input_channels()),
            None => (info.sample, usize::from(info.layout.channels())),
        };

        let width = usize::try_from(region.width).map_err(|_| Error::GeometryOverflow)?;
        let height = usize::try_from(region.height).map_err(|_| Error::GeometryOverflow)?;
        let row_stride = width.checked_mul(channels).ok_or(Error::GeometryOverflow)?;
        let total_samples = row_stride
            .checked_mul(height)
            .ok_or(Error::GeometryOverflow)?;

        let mut pixels = match sample_type {
            SampleType::U8 => CachedPixels::U8(budget.allocate_typed::<u8>(total_samples)?),
            SampleType::F32 => CachedPixels::F32(budget.allocate_typed::<f32>(total_samples)?),
        };

        let mut expected_y = region.y;
        let decode_report = source.read_region(region, budget, &mut |y, row| {
            if y != expected_y || y >= region.bottom() {
                return Err(Error::IncompleteDecoderOutput);
            }
            let row_index = usize::try_from(y - region.y).map_err(|_| Error::GeometryOverflow)?;
            expected_y = expected_y.checked_add(1).ok_or(Error::GeometryOverflow)?;
            let start = row_index * row_stride;
            let end = start + row_stride;
            match (&mut pixels, row) {
                (CachedPixels::U8(buf), DecodedRow::U8(src)) => {
                    if src.len() != row_stride {
                        return Err(Error::IncompleteDecoderOutput);
                    }
                    buf.as_mut_slice()[start..end].copy_from_slice(src);
                }
                (CachedPixels::F32(buf), DecodedRow::F32(src)) => {
                    if src.len() != row_stride {
                        return Err(Error::IncompleteDecoderOutput);
                    }
                    buf.as_mut_slice()[start..end].copy_from_slice(src);
                }
                _ => return Err(Error::PixelFormatMismatch),
            }
            Ok(())
        })?;

        if expected_y != region.bottom() {
            return Err(Error::IncompleteDecoderOutput);
        }

        Ok(Self {
            info,
            region,
            channels,
            row_stride,
            pixels,
            deferred,
            decode_report,
        })
    }
}

struct CachedRegionView<'a> {
    cached: &'a CachedRegion,
}

impl<'a> CachedRegionView<'a> {
    fn new(cached: &'a CachedRegion) -> Self {
        Self { cached }
    }
}

impl DecodeSource for CachedRegionView<'_> {
    fn info(&self) -> &DecoderInfo {
        &self.cached.info
    }

    fn defer_conversion(&mut self) -> Option<Arc<dyn RowConversion>> {
        self.cached.deferred.clone()
    }

    fn streams_rows(&self) -> bool {
        true
    }

    fn read_region(
        &mut self,
        rect: Rect,
        budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        let region = self.cached.region;
        if rect.x < region.x
            || rect.y < region.y
            || rect.right() > region.right()
            || rect.bottom() > region.bottom()
        {
            return Err(Error::OutOfBounds);
        }

        let x_off = usize::try_from(rect.x - region.x).map_err(|_| Error::GeometryOverflow)?;
        let y_off = usize::try_from(rect.y - region.y).map_err(|_| Error::GeometryOverflow)?;
        let col_start = x_off * self.cached.channels;
        let col_len = usize::try_from(rect.width).map_err(|_| Error::GeometryOverflow)?
            * self.cached.channels;

        for row_idx in 0..rect.height {
            let src_row = y_off + usize::try_from(row_idx).map_err(|_| Error::GeometryOverflow)?;
            let start = src_row * self.cached.row_stride + col_start;
            let end = start + col_len;
            let decoder_y = rect.y.checked_add(row_idx).ok_or(Error::GeometryOverflow)?;
            match &self.cached.pixels {
                CachedPixels::U8(buf) => {
                    sink(decoder_y, DecodedRow::U8(&buf.as_slice()[start..end]))?;
                }
                CachedPixels::F32(buf) => {
                    sink(decoder_y, DecodedRow::F32(&buf.as_slice()[start..end]))?;
                }
            }
        }

        let sample_bytes = match &self.cached.pixels {
            CachedPixels::U8(_) => 1_u64,
            CachedPixels::F32(_) => 4_u64,
        };
        let output_sample_bytes = u64::from(rect.width)
            * u64::from(rect.height)
            * (self.cached.channels as u64)
            * sample_bytes;

        Ok(DecodeReport {
            requested: rect,
            access: self.cached.decode_report.access,
            rows: u64::from(rect.height),
            output_sample_bytes,
            known_full_frame_buffers: self.cached.decode_report.known_full_frame_buffers,
            peak_engine_managed_bytes: budget.snapshot().peak,
            opaque_codec_memory_unbounded: self.cached.decode_report.opaque_codec_memory_unbounded,
            engine_buffer_bytes: self.cached.decode_report.engine_buffer_bytes,
            engine_copied_bytes: self.cached.decode_report.engine_copied_bytes,
            work: CodecWork {
                request: rect,
                codec_output: rect,
                reconstructed_pixels: WorkCount::Exact(
                    u64::from(rect.width) * u64::from(rect.height),
                ),
                entropy_rows: WorkCount::Exact(u64::from(rect.height)),
            },
        })
    }
}
