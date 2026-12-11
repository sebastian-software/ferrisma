//! Single-decode multi-target recipe execution (ADR-0045 decision 2).

use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::cancellation::ProcessingControl;
use crate::codecs::memory::{
    CodecMemoryEstimate, DecoderMemoryContext, EncoderMemoryContext,
    estimate_decoder_internal_memory, estimate_encoder_internal_memory,
};
use crate::color::ColorEncoding;
use crate::decoder::{
    CodecWork, DecodeAccess, DecodeReport, DecodeSource, DecodedRow, DecoderInfo, RowConversion,
    SampleType, WorkCount,
};
use crate::error::Error;
use crate::fast_execute::{
    LinearFastOutcome, execute_fast_linear, execute_fast_with_transfer, quantize_linear_row,
};
use crate::geometry::{Rect, Size};
use crate::graph::Graph;
#[cfg(feature = "jpeg-xl-write")]
use crate::jxl_sink::JxlSink;
use crate::memory::{ManagedBuffer, MemoryBudget};
use crate::orientation::OrientedSource;
use crate::output_depth::{EIGHT, OutputBuffer, OutputRow};
use crate::pipeline::{
    AvifDecoder, ColorSignal, DecodeScaling, DecoderWork, Discarded, DiscardedSet, EncodeRequest,
    EncoderBackend, ExplicitSrgb, HdrPolicy, HdrToneMappingReport, ImageFormat, InputProfilePolicy,
    KernelLevel, KernelLevelReason, OutputFormat, OutputGeometry, OutputSettings, ProcessingError,
    ProcessingErrorKind, ProcessingReport, RefusalReason, ResizeOptions, Sink as PipelineSink,
    SourceAccess, StageTimings, Threads, TransformOptions, WorkingPrecision,
    attribute_stage_timings, contain_panic, decoder_backend, open_source, public_rect,
};
#[cfg(any(
    feature = "avif-write",
    feature = "webp-write",
    feature = "jpeg-xl-write"
))]
use crate::pipeline::{admitted_output_depths, resolve_output_depth_for_hdr};
use crate::quality_execute::execute_quality_with_transfer;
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

fn read_bounded(
    reader: &mut impl Read,
    max_input_bytes: usize,
    display_label: &str,
) -> Result<Vec<u8>, ProcessingError> {
    let mut data = Vec::new();
    reader
        .by_ref()
        .take(max_input_bytes as u64)
        .read_to_end(&mut data)
        .map_err(|error| {
            ProcessingError::io(format!("cannot read {display_label}: {error}"), error)
        })?;
    let mut sentinel = [0_u8; 1];
    match reader.read_exact(&mut sentinel) {
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(data),
        Ok(()) => Err(ProcessingError::new(
            ProcessingErrorKind::InputLimitExceeded,
            "compressed image exceeds max_input_bytes",
        )),
        Err(error) => Err(ProcessingError::io(
            format!("cannot read {display_label}: {error}"),
            error,
        )),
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
            let label = path.display().to_string();
            let mut file = File::open(&path).map_err(|error| {
                ProcessingError::io(format!("cannot read {label}: {error}"), error)
            })?;
            let data = read_bounded(&mut file, max_input_bytes, &label)?;
            Ok((InputData::Owned(data), format))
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
    hdr_output: Option<crate::hdr::HdrOutputSignal>,
    discard_hdr_metadata: bool,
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
        recipe.hdr_policy.allows_hdr_input(),
    )?;
    control.check()?;
    let stored_size = raw_source.info().size;
    let orientation = raw_source.orientation();
    let decode_threads = match recipe.precision {
        WorkingPrecision::F64Reference => 1,
        WorkingPrecision::F32 => engine_threads.max(1),
    };
    let decoder_internal_memory = estimate_decoder_internal_memory(DecoderMemoryContext {
        format: input_format,
        avif_decoder: recipe.avif_decoder,
        stored_size,
        layout: raw_source.info().layout,
        depth: raw_source.info().depth,
        access: raw_source.info().access,
        decode_threads,
        jpeg_progressive: raw_source.is_progressive_jpeg(),
    });

    let mut source = control.wrap_source(raw_source);
    if matches!(
        source.info().layout,
        crate::decoder::ChannelLayout::Rgba | crate::decoder::ChannelLayout::GrayAlpha
    ) && source.info().alpha != crate::color::AlphaMode::Straight
    {
        return Err(Error::UnsupportedAlphaMode.into());
    }
    let dec_backend = decoder_backend(input_format, recipe.avif_decoder);
    source.set_decode_threads(decode_threads);

    let mut base_discarded = source.discarded();
    let hdr_metadata = source.hdr_metadata();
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
    let mut hdr_tone_mapping = None;
    let mut hdr_preserve_pair: Option<(crate::hdr::HdrPrimaries, crate::hdr::HdrTransfer)> = None;
    let mut hdr_input_transfer: Option<crate::hdr::HdrTransfer> = None;
    let hdr_classified = if source.info().rendered_icc.is_none()
        && let Some(cicp) = source.info().rendered_cicp
    {
        crate::hdr::classify_hdr_cicp(cicp)
    } else {
        None
    };
    let source: Box<dyn DecodeSource + '_> = match (recipe.hdr_policy, hdr_classified) {
        (HdrPolicy::ToneMapToSdr(hdr_opts), Some((primaries, transfer))) => {
            let (wrapped, hdr_report) =
                crate::hdr::HdrToneMapSource::new(source, primaries, transfer, hdr_opts)?;
            hdr_tone_mapping = Some(hdr_report);
            hdr_input_transfer = Some(transfer);
            base_discarded.insert(Discarded::HdrDynamicRange);
            Box::new(wrapped)
        }
        (HdrPolicy::Preserve, Some((primaries, transfer))) => {
            let wrapped = crate::hdr::HdrLinearSource::new(source, transfer)?;
            hdr_preserve_pair = Some((primaries, transfer));
            hdr_input_transfer = Some(transfer);
            Box::new(wrapped)
        }
        _ => source,
    };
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
                    hdr_preserve_pair.is_some(),
                )?;
                let (hdr_output, discard_hdr_metadata) =
                    if let Some((primaries, transfer)) = hdr_preserve_pair {
                        let (signal, drops_meta) = crate::hdr::resolve_hdr_preserve_output(
                            primaries,
                            transfer,
                            hdr_metadata,
                            format,
                        );
                        (Some(signal), drops_meta)
                    } else {
                        (
                            None,
                            crate::hdr::sdr_drops_hdr_metadata(hdr_metadata, hdr_input_transfer),
                        )
                    };
                planned.push(PlannedTarget {
                    variant_index,
                    crop: resolved_crop,
                    focus_used,
                    target_size,
                    density,
                    format,
                    output_settings,
                    output_depth,
                    hdr_output,
                    discard_hdr_metadata,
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
    //      immutable `CachedRegion`, group targets sharing identical
    //      `(crop, target_size)` geometry to materialize and reuse resized
    //      intermediates once per geometry, and drop each buffer as soon as
    //      its last consumer finishes reading it.
    let (mut outputs, decoder_work, dag_stats) = if planned.len() == 1 {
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
            hdr_tone_mapping,
            dec_backend,
            decoder_internal_memory,
            base_discarded,
            &hidden_color,
            open_duration,
            decode_threads,
            None,
        )?;
        let work = output.report.decoder_work.clone();
        let stats = DagStats {
            source_buffer_bytes: 0,
            resize_executions: 1,
            shared_intermediates_materialized: 0,
            shared_intermediate_reuses: 0,
            shared_intermediate_peak_bytes: 0,
        };
        (vec![output], work, stats)
    } else {
        let decode_started = Instant::now();
        let cached =
            CachedRegion::decode_once(&mut *actual, union_rect, recipe.precision, &budget)?;
        let decode_duration = decode_started.elapsed();
        control.check()?;

        let source_buffer_bytes = cached.buffer_bytes();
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
        let (target_outputs, tracker) = execute_cached_targets(
            &planned,
            cached,
            size,
            transparent,
            input_depth,
            recipe,
            &budget,
            &control,
            color_signal,
            hdr_tone_mapping,
            dec_backend,
            decoder_internal_memory,
            base_discarded,
            &hidden_color,
            open_duration,
            decode_duration,
            workers,
            engine_threads,
        )?;
        let stats = DagStats {
            source_buffer_bytes,
            resize_executions: tracker.resize_executions.load(Ordering::Acquire),
            shared_intermediates_materialized: tracker.materialized.load(Ordering::Acquire),
            shared_intermediate_reuses: tracker.reuses.load(Ordering::Acquire),
            shared_intermediate_peak_bytes: tracker.peak_bytes.load(Ordering::Acquire),
        };
        debug_assert_eq!(tracker.live_bytes.load(Ordering::Acquire), 0);
        debug_assert_eq!(
            usize::try_from(stats.resize_executions + stats.shared_intermediate_reuses).ok(),
            Some(target_outputs.len())
        );
        (target_outputs, decoder_work, stats)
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
                        ProcessingError::io(
                            format!("cannot write {}: {error}", path.display()),
                            error,
                        )
                    })?;
                    target.bytes.clear();
                }
                Sink::Writer(writer) => {
                    writer
                        .write_all(&target.bytes)
                        .and_then(|()| writer.flush())
                        .map_err(|error| {
                            ProcessingError::io(
                                format!("cannot write to output sink: {error}"),
                                error,
                            )
                        })?;
                    target.bytes.clear();
                }
            }
        }
    }

    drop(actual);
    debug_assert_eq!(budget.snapshot().live, 0);

    let peak_managed_bytes = budget.snapshot().peak;
    let report = RecipeReport {
        decoder_requests: 1,
        decoder_work,
        union_crop: public_rect(union_rect),
        peak_managed_bytes,
        source_buffer_bytes: dag_stats.source_buffer_bytes,
        resize_executions: dag_stats.resize_executions,
        shared_intermediates_materialized: dag_stats.shared_intermediates_materialized,
        shared_intermediate_reuses: dag_stats.shared_intermediate_reuses,
        shared_intermediate_peak_bytes: dag_stats.shared_intermediate_peak_bytes,
        decoder_internal_memory,
        recipe_hash,
        total_duration: started.elapsed(),
    };

    Ok(RecipeOutput {
        targets: outputs,
        report,
    })
}

struct DagStats {
    source_buffer_bytes: usize,
    resize_executions: u32,
    shared_intermediates_materialized: u32,
    shared_intermediate_reuses: u32,
    shared_intermediate_peak_bytes: usize,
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
    hdr_preserve: bool,
) -> Result<u8, ProcessingError> {
    #[cfg(not(feature = "jpeg-xl-write"))]
    let _ = (target_size, max_output_bytes);

    match format {
        OutputFormat::Avif => {
            #[cfg(feature = "avif-write")]
            {
                let backend = crate::pipeline::LibavifBackend::new();
                let admitted = admitted_output_depths(Some(&backend), format);
                resolve_output_depth_for_hdr(
                    output_settings.requested_depth(),
                    input_depth,
                    admitted,
                    format,
                    Some(&backend),
                    hdr_preserve,
                )
            }
            #[cfg(not(feature = "avif-write"))]
            {
                let _ = (output_settings, input_depth, hdr_preserve);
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
                resolve_output_depth_for_hdr(
                    output_settings.requested_depth(),
                    input_depth,
                    admitted,
                    format,
                    None,
                    hdr_preserve,
                )
            }
            #[cfg(not(feature = "webp-write"))]
            {
                let _ = (output_settings, input_depth, hdr_preserve);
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
                resolve_output_depth_for_hdr(
                    output_settings.requested_depth(),
                    input_depth,
                    admitted,
                    format,
                    None,
                    hdr_preserve,
                )
            }
            #[cfg(not(feature = "jpeg-xl-write"))]
            {
                let _ = (output_settings, input_depth, hdr_preserve);
                Err(ProcessingError::new(
                    ProcessingErrorKind::FeatureDisabled,
                    "enable the jpeg-xl-write Cargo feature",
                ))
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct GeometryKey {
    crop_x: u32,
    crop_y: u32,
    crop_w: u32,
    crop_h: u32,
    target_w: u32,
    target_h: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GroupMode {
    /// Single consumer: stream directly from `CachedRegion` without
    /// materializing a resized intermediate frame.
    Direct,
    /// All consumers share the same output bit depth: materialize quantized
    /// RGBA8 (`u8`, 4 B/px) or RGBA16 (`u16`, 8 B/px) once.
    SharedQuantized { depth: u8 },
    /// Consumers require different output bit depths under `F32` precision:
    /// materialize premultiplied linear-light `f32` RGBA (16 B/px) once and
    /// quantize per consumer depth.
    SharedLinearF32,
}

struct GeometryGroup {
    crop: Rect,
    target_size: Size,
    mode: GroupMode,
    target_indices: Vec<usize>,
}

impl GeometryGroup {
    fn output_pixels(&self) -> u64 {
        u64::from(self.target_size.width) * u64::from(self.target_size.height)
    }
}

fn build_geometry_groups(
    planned: &[PlannedTarget],
    cached: &CachedRegion,
    precision: WorkingPrecision,
) -> Vec<GeometryGroup> {
    let mut bucket_index: BTreeMap<GeometryKey, usize> = BTreeMap::new();
    let mut raw_buckets: Vec<(Rect, Size, Vec<usize>)> = Vec::new();
    for (idx, target) in planned.iter().enumerate() {
        let key = GeometryKey {
            crop_x: target.crop.x,
            crop_y: target.crop.y,
            crop_w: target.crop.width,
            crop_h: target.crop.height,
            target_w: target.target_size.width,
            target_h: target.target_size.height,
        };
        if let Some(&pos) = bucket_index.get(&key) {
            raw_buckets[pos].2.push(idx);
        } else {
            let pos = raw_buckets.len();
            bucket_index.insert(key, pos);
            raw_buckets.push((target.crop, target.target_size, vec![idx]));
        }
    }

    let plain_srgb_no_deferred = cached.deferred.is_none()
        && cached.info.semantics().color == ColorEncoding::Cicp([1, 13, 0, 1]);

    let mut groups = Vec::with_capacity(raw_buckets.len());
    for (crop, target_size, indices) in raw_buckets {
        if indices.len() <= 1 {
            groups.push(GeometryGroup {
                crop,
                target_size,
                mode: GroupMode::Direct,
                target_indices: indices,
            });
            continue;
        }
        let first_depth = planned[indices[0]].output_depth;
        let same_depth = indices
            .iter()
            .all(|&idx| planned[idx].output_depth == first_depth);
        if same_depth {
            groups.push(GeometryGroup {
                crop,
                target_size,
                mode: GroupMode::SharedQuantized { depth: first_depth },
                target_indices: indices,
            });
            continue;
        }
        let is_identity = plain_srgb_no_deferred
            && crop.width == target_size.width
            && crop.height == target_size.height;
        if precision == WorkingPrecision::F32 && !is_identity {
            groups.push(GeometryGroup {
                crop,
                target_size,
                mode: GroupMode::SharedLinearF32,
                target_indices: indices,
            });
        } else {
            // Mixed output depths on 1:1 identity pass-through or f64 reference:
            // share within each matching depth and stream singletons directly.
            let mut by_depth: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
            for idx in indices {
                by_depth
                    .entry(planned[idx].output_depth)
                    .or_default()
                    .push(idx);
            }
            for (depth, depth_indices) in by_depth {
                let mode = if depth_indices.len() > 1 {
                    GroupMode::SharedQuantized { depth }
                } else {
                    GroupMode::Direct
                };
                groups.push(GeometryGroup {
                    crop,
                    target_size,
                    mode,
                    target_indices: depth_indices,
                });
            }
        }
    }
    groups
}

struct SharedIntermediateTracker {
    live_bytes: AtomicUsize,
    peak_bytes: AtomicUsize,
    materialized: AtomicU32,
    reuses: AtomicU32,
    resize_executions: AtomicU32,
}

impl SharedIntermediateTracker {
    fn new() -> Self {
        Self {
            live_bytes: AtomicUsize::new(0),
            peak_bytes: AtomicUsize::new(0),
            materialized: AtomicU32::new(0),
            reuses: AtomicU32::new(0),
            resize_executions: AtomicU32::new(0),
        }
    }

    fn record_alloc(&self, bytes: usize) {
        let next = self.live_bytes.fetch_add(bytes, Ordering::AcqRel) + bytes;
        self.peak_bytes.fetch_max(next, Ordering::AcqRel);
    }

    fn record_free(&self, bytes: usize) {
        self.live_bytes.fetch_sub(bytes, Ordering::AcqRel);
    }
}

enum SharedPixels {
    U8(ManagedBuffer<u8>),
    U16(ManagedBuffer<u16>),
    LinearF32(ManagedBuffer<f32>),
}

/// RAII wrapper keeping `SharedIntermediateTracker::live_bytes` synchronized
/// with the underlying `ManagedBuffer` across normal completion, budget
/// fallback, errors, and cancellation.
struct TrackedSharedPixels {
    pixels: SharedPixels,
    bytes: usize,
    tracker: Arc<SharedIntermediateTracker>,
}

impl TrackedSharedPixels {
    fn new(pixels: SharedPixels, bytes: usize, tracker: Arc<SharedIntermediateTracker>) -> Self {
        tracker.record_alloc(bytes);
        Self {
            pixels,
            bytes,
            tracker,
        }
    }
}

impl Drop for TrackedSharedPixels {
    fn drop(&mut self) {
        self.tracker.record_free(self.bytes);
    }
}

#[derive(Clone)]
struct ResizeMeta {
    decoder: DecodeReport,
    decoder_requests: u32,
    transform_threads: usize,
    kernel_level: KernelLevel,
    kernel_level_reason: KernelLevelReason,
    transform_time: Duration,
}

struct SharedResizedFrame {
    tracked: TrackedSharedPixels,
    meta: ResizeMeta,
}

enum MaterializeOutcome {
    Materialized(Arc<SharedResizedFrame>),
    FallbackDirect,
}

fn resolve_kernels_and_level(
    recipe: &Recipe,
) -> Result<(ferrisma_kernels::Kernels, KernelLevel, KernelLevelReason), ProcessingError> {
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
    Ok((kernels, kernel_level, kernel_level_reason))
}

fn max_consumer_sink_bytes(
    group: &GeometryGroup,
    planned: &[PlannedTarget],
    transparent: bool,
) -> Result<usize, Error> {
    let width = usize::try_from(group.target_size.width).map_err(|_| Error::GeometryOverflow)?;
    let height = usize::try_from(group.target_size.height).map_err(|_| Error::GeometryOverflow)?;
    let pixels = width.checked_mul(height).ok_or(Error::GeometryOverflow)?;
    let mut max_bytes = 0_usize;
    for &idx in &group.target_indices {
        let target = &planned[idx];
        let sample_bytes = if target.output_depth > EIGHT {
            std::mem::size_of::<u16>()
        } else {
            1
        };
        let frame_bytes = pixels
            .checked_mul(4)
            .and_then(|samples| samples.checked_mul(sample_bytes))
            .ok_or(Error::GeometryOverflow)?;
        let extra = match &target.output_settings {
            OutputSettings::WebP(crate::pipeline::WebpOptions::Lossy(_)) => {
                // `WebpSink::finish` reserves YUV420(A) planes alongside its ARGB frame.
                let chroma = width
                    .div_ceil(2)
                    .checked_mul(height.div_ceil(2))
                    .and_then(|c| c.checked_mul(2))
                    .ok_or(Error::GeometryOverflow)?;
                pixels
                    .checked_add(chroma)
                    .and_then(|n| n.checked_add(if transparent { pixels } else { 0 }))
                    .ok_or(Error::GeometryOverflow)?
            }
            _ => 0,
        };
        let total = frame_bytes
            .checked_add(extra)
            .ok_or(Error::GeometryOverflow)?;
        max_bytes = max_bytes.max(total);
    }
    Ok(max_bytes)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn materialize_shared_frame(
    group: &GeometryGroup,
    planned: &[PlannedTarget],
    cached: &CachedRegion,
    freed_source_after_resize: usize,
    size: Size,
    transparent: bool,
    recipe: &Recipe,
    budget: &MemoryBudget,
    control: &ProcessingControl<'_>,
    tracker: &Arc<SharedIntermediateTracker>,
    resize_threads: usize,
) -> Result<MaterializeOutcome, ProcessingError> {
    control.check()?;
    let width = usize::try_from(group.target_size.width).map_err(|_| Error::GeometryOverflow)?;
    let height = usize::try_from(group.target_size.height).map_err(|_| Error::GeometryOverflow)?;
    let row_samples = width.checked_mul(4).ok_or(Error::GeometryOverflow)?;
    let total_samples = row_samples
        .checked_mul(height)
        .ok_or(Error::GeometryOverflow)?;
    let consumer_frame_bytes = max_consumer_sink_bytes(group, planned, transparent)?;

    let (kernels, kernel_level, kernel_level_reason) = resolve_kernels_and_level(recipe)?;

    let mut view = CachedRegionView::new(cached);
    let mut graph = Graph::new();
    let input = graph.decoded_source(size, view.info().pixel_format(), view.info().semantics())?;
    let cropped = graph.crop(input, group.crop)?;
    let linear = graph.add_linear_srgb(cropped)?;
    let resized = graph.resize_working(linear, group.target_size, recipe.filter)?;
    let finished = graph.add_srgb8(resized)?;
    let request_rect = Rect::new(0, 0, group.target_size.width, group.target_size.height)?;

    match group.mode {
        GroupMode::Direct => Ok(MaterializeOutcome::FallbackDirect),
        GroupMode::SharedQuantized { depth } => {
            let bytes = if depth > EIGHT {
                total_samples
                    .checked_mul(std::mem::size_of::<u16>())
                    .ok_or(Error::GeometryOverflow)?
            } else {
                total_samples
            };
            // Ensure the shared frame plus at least one consumer sink frame fit
            // within the remaining budget (accounting for `CachedRegion` release
            // if this is the final resize), otherwise degrade cleanly to direct
            // streaming instead of starving downstream encoders.
            let encode_headroom = budget.available().saturating_add(freed_source_after_resize);
            if bytes.saturating_add(consumer_frame_bytes) > encode_headroom {
                return Ok(MaterializeOutcome::FallbackDirect);
            }
            let alloc = if depth > EIGHT {
                budget
                    .allocate_typed::<u16>(total_samples)
                    .map(|buf| (SharedPixels::U16(buf), bytes))
            } else {
                budget
                    .allocate_typed::<u8>(total_samples)
                    .map(|buf| (SharedPixels::U8(buf), bytes))
            };
            let (pixels, bytes) = match alloc {
                Ok(pair) => pair,
                Err(Error::BudgetExceeded { .. }) => {
                    return Ok(MaterializeOutcome::FallbackDirect);
                }
                Err(err) => return Err(err.into()),
            };
            let mut shared_buf = TrackedSharedPixels::new(pixels, bytes, Arc::clone(tracker));
            let output_transfer = planned[group.target_indices[0]].hdr_output.map_or(
                crate::hdr::OutputTransfer::Srgb,
                crate::hdr::HdrOutputSignal::output_transfer,
            );
            let processed = match recipe.precision {
                WorkingPrecision::F32 => execute_fast_with_transfer(
                    &graph,
                    finished,
                    input,
                    &mut view,
                    request_rect,
                    budget,
                    &kernels,
                    resize_threads,
                    depth,
                    output_transfer,
                    |y, row| {
                        control.check()?;
                        let row_idx = usize::try_from(y).map_err(|_| Error::GeometryOverflow)?;
                        let start = row_idx * row_samples;
                        let end = start + row_samples;
                        match (&mut shared_buf.pixels, row) {
                            (SharedPixels::U8(buf), OutputRow::U8(src)) => {
                                buf.as_mut_slice()[start..end].copy_from_slice(src);
                            }
                            (SharedPixels::U16(buf), OutputRow::U16(src)) => {
                                buf.as_mut_slice()[start..end].copy_from_slice(src);
                            }
                            _ => return Err(Error::IncompleteOutput),
                        }
                        Ok(())
                    },
                ),
                WorkingPrecision::F64Reference => execute_quality_with_transfer(
                    &graph,
                    finished,
                    input,
                    &mut view,
                    request_rect,
                    budget,
                    depth,
                    output_transfer,
                    |y, row| {
                        control.check()?;
                        let row_idx = usize::try_from(y).map_err(|_| Error::GeometryOverflow)?;
                        let start = row_idx * row_samples;
                        let end = start + row_samples;
                        match (&mut shared_buf.pixels, row) {
                            (SharedPixels::U8(buf), OutputRow::U8(src)) => {
                                buf.as_mut_slice()[start..end].copy_from_slice(src);
                            }
                            (SharedPixels::U16(buf), OutputRow::U16(src)) => {
                                buf.as_mut_slice()[start..end].copy_from_slice(src);
                            }
                            _ => return Err(Error::IncompleteOutput),
                        }
                        Ok(())
                    },
                ),
            };
            let processed = match processed {
                Ok(report) => report,
                Err(Error::BudgetExceeded { .. }) => {
                    drop(shared_buf);
                    return Ok(MaterializeOutcome::FallbackDirect);
                }
                Err(err) => return Err(err.into()),
            };
            let (kernel_level, kernel_level_reason) =
                if recipe.precision == WorkingPrecision::F32 && !processed.used_kernels {
                    (KernelLevel::Scalar, KernelLevelReason::Bypassed)
                } else {
                    (kernel_level, kernel_level_reason)
                };
            tracker.materialized.fetch_add(1, Ordering::Relaxed);
            tracker.resize_executions.fetch_add(1, Ordering::Relaxed);
            Ok(MaterializeOutcome::Materialized(Arc::new(
                SharedResizedFrame {
                    tracked: shared_buf,
                    meta: ResizeMeta {
                        decoder: processed.decoder,
                        decoder_requests: processed.decoder_requests,
                        transform_threads: processed.transform_threads,
                        kernel_level,
                        kernel_level_reason,
                        transform_time: processed.transform_time,
                    },
                },
            )))
        }
        GroupMode::SharedLinearF32 => {
            let bytes = total_samples
                .checked_mul(std::mem::size_of::<f32>())
                .ok_or(Error::GeometryOverflow)?;
            let encode_headroom = budget.available().saturating_add(freed_source_after_resize);
            if bytes.saturating_add(consumer_frame_bytes) > encode_headroom {
                return Ok(MaterializeOutcome::FallbackDirect);
            }
            let buf = match budget.allocate_typed::<f32>(total_samples) {
                Ok(buf) => buf,
                Err(Error::BudgetExceeded { .. }) => {
                    return Ok(MaterializeOutcome::FallbackDirect);
                }
                Err(err) => return Err(err.into()),
            };
            let mut shared_buf =
                TrackedSharedPixels::new(SharedPixels::LinearF32(buf), bytes, Arc::clone(tracker));
            let outcome = execute_fast_linear(
                &graph,
                finished,
                input,
                &mut view,
                request_rect,
                budget,
                &kernels,
                |y, acc| {
                    control.check()?;
                    let row_idx = usize::try_from(y).map_err(|_| Error::GeometryOverflow)?;
                    let start = row_idx * row_samples;
                    let end = start + row_samples;
                    if let SharedPixels::LinearF32(buf) = &mut shared_buf.pixels {
                        buf.as_mut_slice()[start..end].copy_from_slice(acc);
                    }
                    Ok(())
                },
            );
            let processed = match outcome {
                Ok(LinearFastOutcome::Executed(report)) => report,
                Ok(LinearFastOutcome::IdentityEligible) | Err(Error::BudgetExceeded { .. }) => {
                    drop(shared_buf);
                    return Ok(MaterializeOutcome::FallbackDirect);
                }
                Err(err) => return Err(err.into()),
            };
            tracker.materialized.fetch_add(1, Ordering::Relaxed);
            tracker.resize_executions.fetch_add(1, Ordering::Relaxed);
            Ok(MaterializeOutcome::Materialized(Arc::new(
                SharedResizedFrame {
                    tracked: shared_buf,
                    meta: ResizeMeta {
                        decoder: processed.decoder,
                        decoder_requests: processed.decoder_requests,
                        transform_threads: processed.transform_threads,
                        kernel_level,
                        kernel_level_reason,
                        transform_time: processed.transform_time,
                    },
                },
            )))
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn encode_from_shared(
    target: &PlannedTarget,
    frame: Arc<SharedResizedFrame>,
    transparent: bool,
    input_depth: u8,
    recipe: &Recipe,
    budget: &MemoryBudget,
    control: &ProcessingControl<'_>,
    color_signal: ColorSignal,
    hdr_tone_mapping: Option<HdrToneMappingReport>,
    dec_backend: &'static str,
    decoder_internal_memory: CodecMemoryEstimate,
    base_discarded: DiscardedSet,
    hidden_color: &AtomicBool,
    open_duration: Duration,
    decode_duration: Duration,
) -> Result<TargetOutput, ProcessingError> {
    let target_started = Instant::now();
    let mut discarded = base_discarded;
    discarded.insert_if(target.discard_hdr_metadata, Discarded::HdrMetadata);
    discarded.insert_if(
        target.output_depth < input_depth,
        Discarded::PrecisionReduced,
    );
    control.check()?;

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

    let mut output_sink = open_target_sink(
        target,
        transparent,
        recipe,
        &transform_options,
        backend,
        budget,
        encoder_threads,
        false,
    )?;
    let enc_backend = backend.map_or(
        match target.format {
            OutputFormat::Avif => "libavif/aom",
            OutputFormat::WebP => "libwebp",
            OutputFormat::JpegXl => "libjxl",
        },
        EncoderBackend::name,
    );

    let row_samples = usize::try_from(target.target_size.width)
        .map_err(|_| Error::GeometryOverflow)?
        .checked_mul(4)
        .ok_or(Error::GeometryOverflow)?;
    let mut sink_time = Duration::ZERO;
    let mut quantize_time = Duration::ZERO;

    match &frame.tracked.pixels {
        SharedPixels::U8(buf) => {
            let slice = buf.as_slice();
            for y in 0..target.target_size.height {
                control.check()?;
                let row_idx = usize::try_from(y).map_err(|_| Error::GeometryOverflow)?;
                let start = row_idx * row_samples;
                let row_started = Instant::now();
                output_sink
                    .write_row(y, OutputRow::U8(&slice[start..start + row_samples]))
                    .map_err(|error| output_sink.explain(error))?;
                sink_time += row_started.elapsed();
            }
        }
        SharedPixels::U16(buf) => {
            let slice = buf.as_slice();
            for y in 0..target.target_size.height {
                control.check()?;
                let row_idx = usize::try_from(y).map_err(|_| Error::GeometryOverflow)?;
                let start = row_idx * row_samples;
                let row_started = Instant::now();
                output_sink
                    .write_row(y, OutputRow::U16(&slice[start..start + row_samples]))
                    .map_err(|error| output_sink.explain(error))?;
                sink_time += row_started.elapsed();
            }
        }
        SharedPixels::LinearF32(buf) => {
            let (kernels, _, _) = resolve_kernels_and_level(recipe)?;
            let output_transfer = target.hdr_output.map_or(
                crate::hdr::OutputTransfer::Srgb,
                crate::hdr::HdrOutputSignal::output_transfer,
            );
            let mut out_row = OutputBuffer::allocate(target.output_depth, row_samples, budget)?;
            let slice = buf.as_slice();
            for y in 0..target.target_size.height {
                control.check()?;
                let row_idx = usize::try_from(y).map_err(|_| Error::GeometryOverflow)?;
                let start = row_idx * row_samples;
                let q_started = Instant::now();
                quantize_linear_row(
                    transparent,
                    &slice[start..start + row_samples],
                    &mut out_row,
                    target.output_depth,
                    output_transfer,
                    &kernels,
                )?;
                quantize_time += q_started.elapsed();
                let row_started = Instant::now();
                output_sink
                    .write_row(y, out_row.row())
                    .map_err(|error| output_sink.explain(error))?;
                sink_time += row_started.elapsed();
            }
        }
    }

    let meta = frame.meta.clone();
    // Release the shared intermediate reference before `finish` so the last
    // consumer returns the intermediate buffer to `MemoryBudget` immediately.
    drop(frame);
    control.check()?;

    let encode_started = Instant::now();
    let finished_encode = output_sink.finish(encoder_threads)?;
    let encoder_internal_memory = estimate_encoder_internal_memory(EncoderMemoryContext {
        output: &target.output_settings,
        encoder_backend: enc_backend,
        is_builtin: finished_encode.is_builtin,
        width: target.target_size.width,
        height: target.target_size.height,
        has_alpha: finished_encode.actual_has_alpha.unwrap_or(transparent),
        depth: target.output_depth,
        encoder_threads: finished_encode.encoder_threads,
        jxl_codec_internal_bytes: finished_encode.jxl_codec_internal_bytes,
    });
    let encoded_image = finished_encode.image;
    let actual_encoder_threads = finished_encode.encoder_threads;
    control.check()?;

    if encoded_image.bytes.len() > recipe.limits.max_output_bytes() {
        return Err(Error::OutputLimitExceeded {
            needed: encoded_image.bytes.len(),
            limit: recipe.limits.max_output_bytes(),
        }
        .into());
    }

    let (transform, encode) = attribute_stage_timings(
        meta.transform_time + quantize_time + sink_time,
        sink_time,
        encode_started.elapsed(),
    );
    let input_access = match meta.decoder.access {
        DecodeAccess::FullFrameFallback => SourceAccess::FullFrameFallback,
        DecodeAccess::CodecRegionRequest => SourceAccess::CodecRegionRequest,
    };
    discarded.insert_if(hidden_color.load(Ordering::Relaxed), Discarded::HiddenColor);

    let report = ProcessingReport {
        input_access,
        decoder_requests: meta.decoder_requests,
        decoder_full_frame_buffers: meta.decoder.known_full_frame_buffers,
        engine_full_frame_intermediates: 1,
        orientation_buffer_bytes: meta.decoder.engine_buffer_bytes,
        encoder_output_frame_bytes: encoded_image.frame_materialization_bytes,
        peak_managed_bytes: budget.snapshot().peak,
        batch_icc_cache_peak_bytes: 0,
        opaque_decoder_memory: meta.decoder.opaque_codec_memory_unbounded,
        opaque_encoder_memory: encoded_image.opaque_memory,
        decoder_internal_memory,
        encoder_internal_memory,
        decoder_work: DecoderWork {
            crop: public_rect(target.crop),
            requested: public_rect(meta.decoder.requested),
            codec_request: public_rect(meta.decoder.work.request),
            codec_output: public_rect(meta.decoder.work.codec_output),
            overfetch_pixels: meta.decoder.work.overfetch_pixels(),
            reconstructed_pixels: meta.decoder.work.reconstructed_pixels,
            entropy_rows: meta.decoder.work.entropy_rows,
            delivered_rows: meta.decoder.rows,
            wrapper_copied_bytes: meta.decoder.engine_copied_bytes,
            decode_scaling_requested: DecodeScaling::FullResolution,
            decode_scaling_achieved: DecodeScaling::FullResolution,
        },
        color_signal,
        working_precision: recipe.precision,
        kernel_level: meta.kernel_level,
        kernel_level_reason: meta.kernel_level_reason,
        encoder_threads: actual_encoder_threads,
        transform_threads: meta.transform_threads,
        decoder_backend: dec_backend,
        encoder_backend: enc_backend,
        input_depth,
        output_depth: target.output_depth,
        native_yuv_policy: crate::pipeline::NativeYuvPolicy::Disabled,
        execution_path: crate::pipeline::ExecutionPath::LinearRgb,
        avoided_rgb_materialization_bytes: 0,
        hdr_policy: recipe.hdr_policy,
        hdr_tone_mapping,
        hdr_output: target
            .hdr_output
            .map(crate::hdr::HdrOutputSignal::to_report),
        discarded,
        timings: StageTimings {
            open: open_duration,
            decode: decode_duration,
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

#[allow(clippy::too_many_arguments)]
fn open_target_sink<'a>(
    target: &PlannedTarget,
    transparent: bool,
    recipe: &Recipe,
    transform_options: &TransformOptions,
    backend: Option<&'a dyn EncoderBackend>,
    budget: &MemoryBudget,
    encoder_threads: usize,
    concurrent_row_producer: bool,
) -> Result<PipelineSink<'a>, ProcessingError> {
    match backend {
        None => match target.format {
            OutputFormat::Avif => Err(ProcessingError::new(
                ProcessingErrorKind::FeatureDisabled,
                "enable the avif-write Cargo feature",
            )),
            OutputFormat::WebP => {
                #[cfg(feature = "webp-write")]
                {
                    Ok(PipelineSink::WebP(Box::new(WebpSink::new(
                        target.target_size,
                        transform_options,
                        encoder_threads,
                        budget,
                    )?)))
                }
                #[cfg(not(feature = "webp-write"))]
                {
                    let _ = transform_options;
                    Err(ProcessingError::new(
                        ProcessingErrorKind::FeatureDisabled,
                        "enable the webp-write Cargo feature",
                    ))
                }
            }
            OutputFormat::JpegXl => {
                #[cfg(feature = "jpeg-xl-write")]
                {
                    Ok(PipelineSink::JpegXl(Box::new(
                        JxlSink::with_depth(
                            target.target_size,
                            transform_options,
                            budget,
                            target.output_depth,
                            transparent,
                        )?
                        .with_encoder_threads(encoder_threads)
                        .with_hdr_output(target.hdr_output),
                    )))
                }
                #[cfg(not(feature = "jpeg-xl-write"))]
                {
                    let _ = transform_options;
                    Err(ProcessingError::new(
                        ProcessingErrorKind::FeatureDisabled,
                        "enable the jpeg-xl-write Cargo feature",
                    ))
                }
            }
        },
        Some(backend) => {
            let request = EncodeRequest {
                output: target.output_settings.clone(),
                width: target.target_size.width,
                height: target.target_size.height,
                has_alpha: transparent,
                depth: target.output_depth,
                threads: encoder_threads,
                max_output_bytes: recipe.limits.max_output_bytes(),
                concurrent_row_producer,
                hdr_output: target.hdr_output,
            };
            let frame_reservation =
                budget.reserve_external(backend.required_frame_bytes(&request)?)?;
            Ok(PipelineSink::Backend {
                encoder: backend.begin(&request)?,
                failure: None,
                frame_reservation,
            })
        }
    }
}

enum DagTask {
    MaterializeGroup {
        group_idx: usize,
        cached: Arc<CachedRegion>,
    },
    EncodeFromShared {
        target_idx: usize,
        frame: Arc<SharedResizedFrame>,
        is_reused: bool,
    },
    DirectTarget {
        target_idx: usize,
        cached: Arc<CachedRegion>,
    },
}

struct DagQueueState {
    queue: VecDeque<DagTask>,
    remaining_tasks: usize,
    aborted: bool,
    first_error: Option<ProcessingError>,
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn execute_cached_targets(
    planned: &[PlannedTarget],
    cached: CachedRegion,
    size: Size,
    transparent: bool,
    input_depth: u8,
    recipe: &Recipe,
    budget: &MemoryBudget,
    control: &ProcessingControl<'_>,
    color_signal: ColorSignal,
    hdr_tone_mapping: Option<HdrToneMappingReport>,
    dec_backend: &'static str,
    decoder_internal_memory: CodecMemoryEstimate,
    base_discarded: DiscardedSet,
    hidden_color: &AtomicBool,
    open_duration: Duration,
    decode_duration: Duration,
    workers: usize,
    engine_threads: usize,
) -> Result<(Vec<TargetOutput>, Arc<SharedIntermediateTracker>), ProcessingError> {
    let groups = build_geometry_groups(planned, &cached, recipe.precision);
    let tracker = Arc::new(SharedIntermediateTracker::new());

    if workers <= 1 {
        // Order groups smallest-first so the largest target group resizes last,
        // releasing `CachedRegion` immediately before the largest encoder frame
        // reservations run.
        let mut order: Vec<usize> = (0..groups.len()).collect();
        order.sort_by_key(|&idx| (groups[idx].output_pixels(), idx));

        let mut cached_opt = Some(Arc::new(cached));
        let mut slots: Vec<Option<TargetOutput>> = (0..planned.len()).map(|_| None).collect();

        for (pos, group_idx) in order.into_iter().enumerate() {
            control.check()?;
            let group = &groups[group_idx];
            let is_last_group = pos + 1 == groups.len();
            match group.mode {
                GroupMode::Direct => {
                    let target_idx = group.target_indices[0];
                    let target = &planned[target_idx];
                    let cached_ref = cached_opt
                        .as_ref()
                        .expect("cached region still live for pending group");
                    let mut view = CachedRegionView::new(cached_ref);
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
                        hdr_tone_mapping,
                        dec_backend,
                        decoder_internal_memory,
                        base_discarded,
                        hidden_color,
                        open_duration,
                        1,
                        Some(decode_duration),
                    )?;
                    tracker.resize_executions.fetch_add(1, Ordering::Relaxed);
                    slots[target_idx] = Some(output);
                    if is_last_group {
                        cached_opt = None;
                    }
                }
                GroupMode::SharedQuantized { .. } | GroupMode::SharedLinearF32 => {
                    let outcome = {
                        let cached_ref = cached_opt
                            .as_ref()
                            .expect("cached region still live for pending group");
                        materialize_shared_frame(
                            group,
                            planned,
                            cached_ref,
                            if is_last_group {
                                cached_ref.buffer_bytes()
                            } else {
                                0
                            },
                            size,
                            transparent,
                            recipe,
                            budget,
                            control,
                            &tracker,
                            1,
                        )?
                    };
                    match outcome {
                        MaterializeOutcome::Materialized(frame) => {
                            if is_last_group {
                                // Every resize is finished: free `CachedRegion`
                                // before encoding the largest group's targets.
                                cached_opt = None;
                            }
                            let count = group.target_indices.len();
                            let mut frame_opt = Some(frame);
                            for (consumer_pos, &target_idx) in
                                group.target_indices.iter().enumerate()
                            {
                                control.check()?;
                                let target = &planned[target_idx];
                                let consumer_frame = if consumer_pos + 1 == count {
                                    frame_opt.take().expect("shared frame present")
                                } else {
                                    Arc::clone(frame_opt.as_ref().expect("shared frame present"))
                                };
                                let output = encode_from_shared(
                                    target,
                                    consumer_frame,
                                    transparent,
                                    input_depth,
                                    recipe,
                                    budget,
                                    control,
                                    color_signal,
                                    hdr_tone_mapping,
                                    dec_backend,
                                    decoder_internal_memory,
                                    base_discarded,
                                    hidden_color,
                                    open_duration,
                                    decode_duration,
                                )?;
                                if consumer_pos > 0 {
                                    tracker.reuses.fetch_add(1, Ordering::Relaxed);
                                }
                                slots[target_idx] = Some(output);
                            }
                        }
                        MaterializeOutcome::FallbackDirect => {
                            for &target_idx in &group.target_indices {
                                control.check()?;
                                let target = &planned[target_idx];
                                let cached_ref = cached_opt
                                    .as_ref()
                                    .expect("cached region still live for pending group");
                                let mut view = CachedRegionView::new(cached_ref);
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
                                    hdr_tone_mapping,
                                    dec_backend,
                                    decoder_internal_memory,
                                    base_discarded,
                                    hidden_color,
                                    open_duration,
                                    1,
                                    Some(decode_duration),
                                )?;
                                tracker.resize_executions.fetch_add(1, Ordering::Relaxed);
                                slots[target_idx] = Some(output);
                            }
                            if is_last_group {
                                cached_opt = None;
                            }
                        }
                    }
                }
            }
        }

        let mut out = Vec::with_capacity(planned.len());
        for slot in slots {
            out.push(slot.ok_or_else(|| {
                ProcessingError::new(
                    ProcessingErrorKind::Internal,
                    "a recipe target produced no output",
                )
            })?);
        }
        return Ok((out, tracker));
    }

    // Parallel DAG execution: schedule largest groups first (LPT) so slow
    // high-resolution encodes start earliest, and push `EncodeFromShared` tasks
    // to the front so materialized intermediates drain and release promptly.
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by_key(|&idx| (std::cmp::Reverse(groups[idx].output_pixels()), idx));

    let cached = Arc::new(cached);
    let mut initial_queue = VecDeque::with_capacity(groups.len());
    for group_idx in order {
        let group = &groups[group_idx];
        match group.mode {
            GroupMode::Direct => {
                initial_queue.push_back(DagTask::DirectTarget {
                    target_idx: group.target_indices[0],
                    cached: Arc::clone(&cached),
                });
            }
            GroupMode::SharedQuantized { .. } | GroupMode::SharedLinearF32 => {
                initial_queue.push_back(DagTask::MaterializeGroup {
                    group_idx,
                    cached: Arc::clone(&cached),
                });
            }
        }
    }
    // Only queued/active resize tasks retain `CachedRegion`, so it drops as
    // soon as the last resize completes.
    drop(cached);

    let initial_tasks = initial_queue.len();
    let shared_queue = (
        Mutex::new(DagQueueState {
            queue: initial_queue,
            remaining_tasks: initial_tasks,
            aborted: false,
            first_error: None,
        }),
        Condvar::new(),
    );

    let resize_threads = match recipe.precision {
        WorkingPrecision::F64Reference => 1,
        WorkingPrecision::F32 => {
            let cap = if groups.len() == 1 { 8 } else { 4 };
            (engine_threads / groups.len().max(1)).clamp(1, cap)
        }
    };

    let slots: Vec<Mutex<Option<TargetOutput>>> =
        planned.iter().map(|_| Mutex::new(None)).collect();
    let (start_tx, start_rx) = std::sync::mpsc::channel::<()>();
    let start_rx = Mutex::new(start_rx);

    let spawned_ok = std::thread::scope(|scope| {
        for _ in 0..workers {
            let start_rx = &start_rx;
            let shared_queue = &shared_queue;
            let groups = &groups;
            let slots = &slots;
            let tracker = &tracker;
            if crate::thread_spawn::spawn(scope, || {
                if start_rx.lock().ok().and_then(|rx| rx.recv().ok()).is_none() {
                    return;
                }
                let (lock, cv) = shared_queue;
                loop {
                    let task = {
                        let Ok(mut state) = lock.lock() else {
                            return;
                        };
                        loop {
                            if state.aborted {
                                return;
                            }
                            if let Some(task) = state.queue.pop_front() {
                                break Some(task);
                            }
                            if state.remaining_tasks == 0 {
                                break None;
                            }
                            let Ok(guard) = cv.wait(state) else {
                                return;
                            };
                            state = guard;
                        }
                    };
                    let Some(task) = task else {
                        break;
                    };
                    let fail = |err: ProcessingError| {
                        if let Ok(mut state) = lock.lock() {
                            if state.first_error.is_none() {
                                state.first_error = Some(err);
                            }
                            state.aborted = true;
                            state.queue.clear();
                            cv.notify_all();
                        }
                    };

                    match task {
                        DagTask::MaterializeGroup { group_idx, cached } => {
                            let group = &groups[group_idx];
                            let result = contain_panic(|| {
                                materialize_shared_frame(
                                    group,
                                    planned,
                                    &cached,
                                    0,
                                    size,
                                    transparent,
                                    recipe,
                                    budget,
                                    control,
                                    tracker,
                                    resize_threads,
                                )
                            });
                            match result {
                                Ok(MaterializeOutcome::Materialized(frame)) => {
                                    // Drop this group's `CachedRegion` handle
                                    // before enqueueing encodes.
                                    drop(cached);
                                    if let Ok(mut state) = lock.lock() {
                                        if state.aborted {
                                            drop(frame);
                                            return;
                                        }
                                        let count = group.target_indices.len();
                                        let mut frame_opt = Some(frame);
                                        // Push in reverse onto front so consumer 0
                                        // pops first while all consumers run ahead
                                        // of pending `MaterializeGroup` tasks.
                                        for (pos, &target_idx) in
                                            group.target_indices.iter().enumerate().rev()
                                        {
                                            let consumer_frame = if pos == 0 {
                                                frame_opt.take().expect("shared frame present")
                                            } else {
                                                Arc::clone(
                                                    frame_opt
                                                        .as_ref()
                                                        .expect("shared frame present"),
                                                )
                                            };
                                            state.queue.push_front(DagTask::EncodeFromShared {
                                                target_idx,
                                                frame: consumer_frame,
                                                is_reused: pos > 0,
                                            });
                                        }
                                        state.remaining_tasks = state.remaining_tasks - 1 + count;
                                        cv.notify_all();
                                    }
                                }
                                Ok(MaterializeOutcome::FallbackDirect) => {
                                    if let Ok(mut state) = lock.lock() {
                                        if state.aborted {
                                            return;
                                        }
                                        let count = group.target_indices.len();
                                        for &target_idx in group.target_indices.iter().rev() {
                                            state.queue.push_front(DagTask::DirectTarget {
                                                target_idx,
                                                cached: Arc::clone(&cached),
                                            });
                                        }
                                        state.remaining_tasks = state.remaining_tasks - 1 + count;
                                        cv.notify_all();
                                    }
                                }
                                Err(err) => {
                                    drop(cached);
                                    fail(err);
                                    return;
                                }
                            }
                        }
                        DagTask::EncodeFromShared {
                            target_idx,
                            frame,
                            is_reused,
                        } => {
                            let target = &planned[target_idx];
                            let result = contain_panic(|| {
                                encode_from_shared(
                                    target,
                                    frame,
                                    transparent,
                                    input_depth,
                                    recipe,
                                    budget,
                                    control,
                                    color_signal,
                                    hdr_tone_mapping,
                                    dec_backend,
                                    decoder_internal_memory,
                                    base_discarded,
                                    hidden_color,
                                    open_duration,
                                    decode_duration,
                                )
                            });
                            match result {
                                Ok(output) => {
                                    if is_reused {
                                        tracker.reuses.fetch_add(1, Ordering::Relaxed);
                                    }
                                    if let Ok(mut slot) = slots[target_idx].lock() {
                                        *slot = Some(output);
                                    }
                                    if let Ok(mut state) = lock.lock() {
                                        state.remaining_tasks -= 1;
                                        if state.remaining_tasks == 0 {
                                            cv.notify_all();
                                        }
                                    }
                                }
                                Err(err) => {
                                    fail(err);
                                    return;
                                }
                            }
                        }
                        DagTask::DirectTarget { target_idx, cached } => {
                            let target = &planned[target_idx];
                            let result = contain_panic(|| {
                                let mut view = CachedRegionView::new(&cached);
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
                                    hdr_tone_mapping,
                                    dec_backend,
                                    decoder_internal_memory,
                                    base_discarded,
                                    hidden_color,
                                    open_duration,
                                    1,
                                    Some(decode_duration),
                                )
                            });
                            drop(cached);
                            match result {
                                Ok(output) => {
                                    tracker.resize_executions.fetch_add(1, Ordering::Relaxed);
                                    if let Ok(mut slot) = slots[target_idx].lock() {
                                        *slot = Some(output);
                                    }
                                    if let Ok(mut state) = lock.lock() {
                                        state.remaining_tasks -= 1;
                                        if state.remaining_tasks == 0 {
                                            cv.notify_all();
                                        }
                                    }
                                }
                                Err(err) => {
                                    fail(err);
                                    return;
                                }
                            }
                        }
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

    if let Ok(mut state) = shared_queue.0.lock()
        && let Some(err) = state.first_error.take()
    {
        return Err(err);
    }

    let mut out = Vec::with_capacity(planned.len());
    for slot in slots {
        let item = slot.into_inner().ok().flatten().ok_or_else(|| {
            ProcessingError::new(
                ProcessingErrorKind::Internal,
                "a recipe worker stopped before finishing its target",
            )
        })?;
        out.push(item);
    }
    Ok((out, tracker))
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
    hdr_tone_mapping: Option<HdrToneMappingReport>,
    dec_backend: &'static str,
    decoder_internal_memory: CodecMemoryEstimate,
    base_discarded: DiscardedSet,
    hidden_color: &AtomicBool,
    open_duration: Duration,
    transform_threads: usize,
    shared_decode_duration: Option<Duration>,
) -> Result<TargetOutput, ProcessingError> {
    let target_started = Instant::now();
    let mut discarded = base_discarded;
    discarded.insert_if(target.discard_hdr_metadata, Discarded::HdrMetadata);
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

    let concurrent_row_producer = if backend.is_some() {
        let has_deferred_conversion = matches!(
            color_signal,
            ColorSignal::RenderedIcc | ColorSignal::RenderedIccWithAgreeingCicp
        ) || hdr_tone_mapping.is_some()
            || target.hdr_output.is_some();
        crate::fast_execute::has_concurrent_row_producer(
            &graph,
            finished,
            input,
            source,
            request_rect,
            has_deferred_conversion,
            recipe.precision == WorkingPrecision::F32,
            source.has_transposing_orientation(),
            transform_threads,
        )?
    } else {
        false
    };

    let mut output_sink = open_target_sink(
        target,
        transparent,
        recipe,
        &transform_options,
        backend,
        budget,
        encoder_threads,
        concurrent_row_producer,
    )?;

    let enc_backend = backend.map_or(
        match target.format {
            OutputFormat::Avif => "libavif/aom",
            OutputFormat::WebP => "libwebp",
            OutputFormat::JpegXl => "libjxl",
        },
        EncoderBackend::name,
    );

    let (kernels, kernel_level, kernel_level_reason) = resolve_kernels_and_level(recipe)?;

    let output_transfer = target.hdr_output.map_or(
        crate::hdr::OutputTransfer::Srgb,
        crate::hdr::HdrOutputSignal::output_transfer,
    );
    let mut sink_time = Duration::ZERO;
    let processed = match recipe.precision {
        WorkingPrecision::F32 => execute_fast_with_transfer(
            &graph,
            finished,
            input,
            source,
            request_rect,
            budget,
            &kernels,
            transform_threads,
            target.output_depth,
            output_transfer,
            |y, row| {
                control.check()?;
                let row_started = Instant::now();
                let result = output_sink.write_row(y, row);
                sink_time += row_started.elapsed();
                result
            },
        ),
        WorkingPrecision::F64Reference => execute_quality_with_transfer(
            &graph,
            finished,
            input,
            source,
            request_rect,
            budget,
            target.output_depth,
            output_transfer,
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
    let finished_encode = output_sink.finish(encoder_threads)?;
    let encoder_internal_memory = estimate_encoder_internal_memory(EncoderMemoryContext {
        output: &target.output_settings,
        encoder_backend: enc_backend,
        is_builtin: finished_encode.is_builtin,
        width: target.target_size.width,
        height: target.target_size.height,
        has_alpha: finished_encode.actual_has_alpha.unwrap_or(transparent),
        depth: target.output_depth,
        encoder_threads: finished_encode.encoder_threads,
        jxl_codec_internal_bytes: finished_encode.jxl_codec_internal_bytes,
    });
    let encoded_image = finished_encode.image;
    let actual_encoder_threads = finished_encode.encoder_threads;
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
        decoder_internal_memory,
        encoder_internal_memory,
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
        native_yuv_policy: crate::pipeline::NativeYuvPolicy::Disabled,
        execution_path: crate::pipeline::ExecutionPath::LinearRgb,
        avoided_rgb_materialization_bytes: 0,
        hdr_policy: recipe.hdr_policy,
        hdr_tone_mapping,
        hdr_output: target
            .hdr_output
            .map(crate::hdr::HdrOutputSignal::to_report),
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
    fn buffer_bytes(&self) -> usize {
        match &self.pixels {
            CachedPixels::U8(buf) => buf.as_slice().len(),
            CachedPixels::F32(buf) => std::mem::size_of_val(buf.as_slice()),
        }
    }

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

#[cfg(test)]
mod tests {
    use std::error::Error as _;
    use std::io;

    use super::*;

    struct FailingReader {
        prefix: Vec<u8>,
        offset: usize,
        kind: io::ErrorKind,
        message: &'static str,
    }

    impl Read for FailingReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.offset < self.prefix.len() {
                let remaining = &self.prefix[self.offset..];
                let count = remaining.len().min(buf.len());
                buf[..count].copy_from_slice(&remaining[..count]);
                self.offset += count;
                return Ok(count);
            }
            Err(io::Error::new(self.kind, self.message))
        }
    }

    #[test]
    fn read_bounded_maps_read_errors_to_io_with_source() {
        // Error during read_to_end.
        let mut failing = FailingReader {
            prefix: vec![1, 2, 3],
            offset: 0,
            kind: io::ErrorKind::PermissionDenied,
            message: "simulated read failure",
        };
        let err = read_bounded(&mut failing, 16, "broken.jpg").unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::Io);
        assert_eq!(err.refusal_reason(), None);
        assert!(err.to_string().contains("broken.jpg"));
        let io_err = err
            .source()
            .and_then(|source| source.downcast_ref::<io::Error>())
            .expect("read_to_end failure must preserve io::Error source");
        assert_eq!(io_err.kind(), io::ErrorKind::PermissionDenied);
        assert!(io_err.to_string().contains("simulated read failure"));

        // Error during sentinel read_exact after exactly max_input_bytes bytes.
        let mut sentinel_failing = FailingReader {
            prefix: vec![0xAA; 8],
            offset: 0,
            kind: io::ErrorKind::BrokenPipe,
            message: "simulated sentinel failure",
        };
        let err = read_bounded(&mut sentinel_failing, 8, "sentinel.jpg").unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::Io);
        assert_eq!(err.refusal_reason(), None);
        let io_err = err
            .source()
            .and_then(|source| source.downcast_ref::<io::Error>())
            .expect("sentinel read failure must preserve io::Error source");
        assert_eq!(io_err.kind(), io::ErrorKind::BrokenPipe);
        assert!(io_err.to_string().contains("simulated sentinel failure"));
    }

    #[test]
    fn read_bounded_enforces_max_input_bytes_without_io_source() {
        let mut exact = io::Cursor::new(vec![1_u8, 2, 3, 4]);
        assert_eq!(
            read_bounded(&mut exact, 4, "exact.jpg").unwrap(),
            vec![1, 2, 3, 4]
        );

        let mut oversized = io::Cursor::new(vec![1_u8, 2, 3, 4, 5]);
        let err = read_bounded(&mut oversized, 4, "big.jpg").unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::InputLimitExceeded);
        assert!(err.source().is_none());
    }
}
