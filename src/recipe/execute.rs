//! Single-decode multi-target recipe execution (ADR-0045 decision 2).

use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::cancellation::ProcessingControl;
use crate::codecs::memory::{
    CodecMemoryEstimate, DecoderMemoryContext, estimate_decoder_internal_memory,
};
use crate::color::ColorEncoding;
use crate::composite::{
    CompositeLayer, DecodedOverlayCache, OverlayDecodeContext, any_layer_is_avif,
    refuse_hdr_preserve_composite, union_discarded,
};
use crate::decoder::{
    CodecWork, DecodeReport, DecodeSource, DecodedRow, DecoderInfo, EncodeSrgbRow, RowConversion,
    SampleType, WorkCount,
};
use crate::error::Error;
use crate::fast_execute::{
    LinearFastOutcome, execute_fast_linear, execute_fast_with_transfer, quantize_linear_row,
    reads_linear_rows,
};
use crate::geometry::{Rect, Size};
use crate::graph::Graph;
#[cfg(feature = "jpeg-xl-write")]
use crate::jxl_sink::JxlSink;
use crate::memory::{ManagedBuffer, MemoryBudget};
use crate::output_depth::{EIGHT, OutputBuffer, OutputRow};
use crate::pipeline::{
    AvifDecoder, ColorSignal, DecodeScaling, DecoderWork, DiscardedSet, EncoderBackend,
    FinishSinkParams, HdrToneMappingReport, ImageFormat, KernelLevel, KernelLevelReason,
    LinearProcessingReportParams, OutputFormat, OutputGeometry, OutputSettings, OutputSinkRequest,
    PreparedSource, ProcessingError, ProcessingErrorKind, ResizeOptions, SourceStackOptions,
    StageTimings, Threads, TransformOptions, WorkingPrecision, admitted_output_depths,
    attribute_stage_timings, build_decoder_work, build_linear_processing_report, contain_panic,
    decoder_backend, encoder_backend_name, finalize_target_discarded, finish_output_sink,
    open_output_sink, open_source, prepare_source_stack, public_rect, resolve_output_depth_for_hdr,
};
use crate::quality_execute::execute_quality_with_transfer;

use super::{
    CropKind, Focus, Recipe, RecipeBatchItem, RecipeHash, RecipeOutput, RecipeReport,
    ResolvedFocus, Sink, Source, TargetOutput, infer_input_format, resolve_variant_crop, xmp_focus,
};

/// Execute `recipe` against `source`, returning all target outputs in memory.
pub(crate) fn run_recipe(
    engine_threads: usize,
    source: Source<'_>,
    recipe: &Recipe,
    sinks: Option<&mut [Sink<'_>]>,
) -> Result<RecipeOutput, ProcessingError> {
    contain_panic(|| {
        run_recipe_inner(
            engine_threads,
            source,
            recipe,
            sinks,
            #[cfg(feature = "icc")]
            None,
        )
    })
}

#[cfg(feature = "icc")]
fn recipe_batch_icc_cache(
    icc_cache_bytes: Option<usize>,
    items: &[RecipeBatchItem<'_>],
) -> crate::cms::IccTableCache {
    let limit = if items.len() < 2 {
        0
    } else if let Some(explicit) = icc_cache_bytes {
        explicit
    } else {
        let min_budget = items
            .iter()
            .map(|item| item.recipe().limits.max_managed_bytes())
            .min()
            .unwrap_or(0);
        (min_budget / 16).min(crate::cms::MAX_CACHE_BYTES)
    };
    crate::cms::IccTableCache::with_max_bytes(limit)
}

fn recipe_item_size_hint(source: &Source<'_>) -> u64 {
    match source {
        Source::Bytes { data, .. } => data.len() as u64,
        Source::Path { path, .. } => std::fs::metadata(path).map_or(0, |m| m.len()),
    }
}

fn recipe_batch_work_order(items: &[RecipeBatchItem<'_>]) -> VecDeque<usize> {
    let mut order: Vec<(u64, usize, usize)> = items
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            (
                recipe_item_size_hint(item.source()),
                item.recipe().target_count(),
                idx,
            )
        })
        .collect();
    order.sort_by_key(|&(bytes, targets, idx)| {
        (std::cmp::Reverse(bytes), std::cmp::Reverse(targets), idx)
    });
    order.into_iter().map(|(_, _, idx)| idx).collect()
}

fn format_priority_weight(format: OutputFormat) -> u8 {
    match format {
        OutputFormat::WebP | OutputFormat::Png | OutputFormat::Jpeg => 1,
        OutputFormat::JpegXl => 2,
        OutputFormat::Avif => 3,
    }
}

struct ActiveRecipe<'a> {
    recipe: &'a Recipe,
    started: Instant,
    recipe_hash: RecipeHash,
    size: Size,
    transparent: bool,
    input_depth: u8,
    union_rect: Rect,
    budget: MemoryBudget,
    color_signal: ColorSignal,
    hdr_tone_mapping: Option<HdrToneMappingReport>,
    dec_backend: &'static str,
    decoder_internal_memory: CodecMemoryEstimate,
    base_discarded: DiscardedSet,
    sanitized_metadata: Option<Arc<crate::metadata::SanitizedMetadata>>,
    hidden_color: Arc<AtomicBool>,
    target_hidden_color: Vec<bool>,
    open_duration: Duration,
    decode_duration: Duration,
    source_buffer_bytes: usize,
    decoder_work: DecoderWork,
    planned: Vec<PlannedTarget>,
    groups: Vec<GeometryGroup>,
    overlays: Option<Arc<DecodedOverlayCache>>,
    tracker: Arc<SharedIntermediateTracker>,
    slots: Vec<Mutex<Option<TargetOutput>>>,
}

impl ActiveRecipe<'_> {
    fn into_output(self) -> Result<RecipeOutput, ProcessingError> {
        let mut outputs = Vec::with_capacity(self.planned.len());
        for slot in self.slots {
            let item = slot.into_inner().ok().flatten().ok_or_else(|| {
                ProcessingError::new(
                    ProcessingErrorKind::Internal,
                    "a recipe batch worker stopped before finishing its target",
                )
            })?;
            outputs.push(item);
        }
        let overlay_decoder_requests = self
            .overlays
            .as_ref()
            .map_or(0, |c| c.overlay_decoder_requests());
        let overlay_buffer_bytes = self.overlays.as_ref().map_or(0, |c| c.total_buffer_bytes());
        drop(self.overlays);
        let stats = DagStats {
            source_buffer_bytes: self.source_buffer_bytes,
            resize_executions: self.tracker.resize_executions.load(Ordering::Acquire),
            shared_intermediates_materialized: self.tracker.materialized.load(Ordering::Acquire),
            shared_intermediate_reuses: self.tracker.reuses.load(Ordering::Acquire),
            shared_intermediate_peak_bytes: self.tracker.peak_bytes.load(Ordering::Acquire),
        };
        debug_assert_eq!(self.tracker.live_bytes.load(Ordering::Acquire), 0);
        debug_assert_eq!(
            usize::try_from(stats.resize_executions + stats.shared_intermediate_reuses).ok(),
            Some(outputs.len())
        );
        debug_assert_eq!(self.budget.snapshot().live, 0);
        let peak_managed_bytes = self.budget.snapshot().peak;
        let report = RecipeReport {
            decoder_requests: 1,
            decoder_work: self.decoder_work,
            union_crop: public_rect(self.union_rect),
            peak_managed_bytes,
            source_buffer_bytes: stats.source_buffer_bytes,
            resize_executions: stats.resize_executions,
            shared_intermediates_materialized: stats.shared_intermediates_materialized,
            shared_intermediate_reuses: stats.shared_intermediate_reuses,
            shared_intermediate_peak_bytes: stats.shared_intermediate_peak_bytes,
            overlay_decoder_requests,
            overlay_buffer_bytes,
            decoder_internal_memory: self.decoder_internal_memory,
            recipe_hash: self.recipe_hash,
            total_duration: self.started.elapsed(),
        };
        Ok(RecipeOutput {
            targets: outputs,
            report,
        })
    }
}

enum DecodeBatchItemOutcome<'a> {
    Completed(Box<RecipeOutput>),
    MultiTarget {
        active: Arc<ActiveRecipe<'a>>,
        cached: Arc<CachedRegion>,
    },
}

enum BatchWork<'a> {
    DecodeItem(usize),
    MaterializeGroup {
        item_idx: usize,
        group_idx: usize,
        active: Arc<ActiveRecipe<'a>>,
        cached: Arc<CachedRegion>,
    },
    EncodeFromShared {
        item_idx: usize,
        target_idx: usize,
        active: Arc<ActiveRecipe<'a>>,
        frame: Arc<SharedResizedFrame>,
        is_reused: bool,
        priority: (u8, u64),
    },
    DirectTarget {
        item_idx: usize,
        target_idx: usize,
        active: Arc<ActiveRecipe<'a>>,
        cached: Arc<CachedRegion>,
    },
    DirectGroupSerial {
        item_idx: usize,
        group_idx: usize,
        active: Arc<ActiveRecipe<'a>>,
        cached: Arc<CachedRegion>,
    },
    RunItemSequential {
        item_idx: usize,
        active: Arc<ActiveRecipe<'a>>,
        cached: Arc<CachedRegion>,
    },
}

struct BatchItemTrack<'a> {
    active: Option<Arc<ActiveRecipe<'a>>>,
    remaining_tasks: usize,
    remaining_cached_users: usize,
    decode_slot_released: bool,
    aborted: bool,
    first_error: Option<ProcessingError>,
}

impl Default for BatchItemTrack<'_> {
    fn default() -> Self {
        Self {
            active: None,
            remaining_tasks: 0,
            remaining_cached_users: 0,
            decode_slot_released: true,
            aborted: false,
            first_error: None,
        }
    }
}

struct BatchPoolState<'a> {
    pending_items: VecDeque<usize>,
    resize_queue: VecDeque<BatchWork<'a>>,
    encode_queue: Vec<BatchWork<'a>>,
    active_decodes: usize,
    max_active_decodes: usize,
    unfinished_items: usize,
    item_tracks: Vec<BatchItemTrack<'a>>,
    results: Vec<Option<Result<RecipeOutput, ProcessingError>>>,
}

impl<'a> BatchPoolState<'a> {
    fn release_decode_slot(&mut self, item_idx: usize) {
        let track = &mut self.item_tracks[item_idx];
        if !track.decode_slot_released {
            track.decode_slot_released = true;
            self.active_decodes -= 1;
        }
    }

    fn complete_item_result(
        &mut self,
        item_idx: usize,
        result: Result<RecipeOutput, ProcessingError>,
    ) {
        self.release_decode_slot(item_idx);
        self.item_tracks[item_idx].active = None;
        self.results[item_idx] = Some(result);
        self.unfinished_items -= 1;
    }

    fn record_item_error(&mut self, item_idx: usize, err: ProcessingError) {
        let track = &mut self.item_tracks[item_idx];
        if track.first_error.is_none() {
            track.first_error = Some(err);
        }
        track.aborted = true;
        self.release_decode_slot(item_idx);
    }

    fn finish_task_for_item(&mut self, item_idx: usize) -> Option<Arc<ActiveRecipe<'a>>> {
        let track = &mut self.item_tracks[item_idx];
        track.remaining_tasks -= 1;
        if track.remaining_tasks > 0 {
            return None;
        }
        let aborted = track.aborted;
        let err = track.first_error.take();
        let active = track.active.take();
        self.release_decode_slot(item_idx);
        if aborted {
            self.results[item_idx] = Some(Err(err.unwrap_or_else(|| {
                ProcessingError::new(ProcessingErrorKind::Internal, "recipe batch item aborted")
            })));
            self.unfinished_items -= 1;
            None
        } else {
            active
        }
    }

    fn pop_next_work(&mut self) -> Option<BatchWork<'a>> {
        if !self.encode_queue.is_empty() {
            let best_pos = self
                .encode_queue
                .iter()
                .enumerate()
                .max_by_key(|&(pos, work)| match work {
                    BatchWork::EncodeFromShared {
                        priority,
                        item_idx,
                        target_idx,
                        ..
                    } => (
                        *priority,
                        std::cmp::Reverse(*item_idx),
                        std::cmp::Reverse(*target_idx),
                        std::cmp::Reverse(pos),
                    ),
                    _ => (
                        (0, 0),
                        std::cmp::Reverse(0),
                        std::cmp::Reverse(0),
                        std::cmp::Reverse(pos),
                    ),
                })
                .map(|(pos, _)| pos);
            if let Some(pos) = best_pos {
                return Some(self.encode_queue.swap_remove(pos));
            }
        }
        if let Some(work) = self.resize_queue.pop_front() {
            return Some(work);
        }
        if self.active_decodes < self.max_active_decodes
            && let Some(item_idx) = self.pending_items.pop_front()
        {
            self.active_decodes += 1;
            self.item_tracks[item_idx].decode_slot_released = false;
            return Some(BatchWork::DecodeItem(item_idx));
        }
        None
    }
}

#[cfg(test)]
type BatchRowHook = dyn Fn(usize, u32) + Send + Sync;

/// Execute a batch of `(source, recipe)` items across a shared worker pool.
pub(crate) fn run_recipe_batch(
    engine_threads: usize,
    icc_cache_bytes: Option<usize>,
    items: &[RecipeBatchItem<'_>],
) -> Vec<Result<RecipeOutput, ProcessingError>> {
    run_recipe_batch_inner(
        engine_threads,
        icc_cache_bytes,
        items,
        #[cfg(test)]
        None,
    )
}

#[allow(clippy::too_many_lines)]
fn run_recipe_batch_inner(
    engine_threads: usize,
    icc_cache_bytes: Option<usize>,
    items: &[RecipeBatchItem<'_>],
    #[cfg(test)] on_row: Option<&BatchRowHook>,
) -> Vec<Result<RecipeOutput, ProcessingError>> {
    if items.is_empty() {
        return Vec::new();
    }

    #[cfg(feature = "icc")]
    let icc_cache = recipe_batch_icc_cache(icc_cache_bytes, items);
    #[cfg(not(feature = "icc"))]
    let _ = icc_cache_bytes;

    let workers = engine_threads.max(1);
    if items.len() == 1 || workers <= 1 {
        return items
            .iter()
            .map(|item| {
                contain_panic(|| {
                    run_recipe_inner(
                        workers,
                        item.source().clone(),
                        item.recipe(),
                        None,
                        #[cfg(feature = "icc")]
                        Some(&icc_cache),
                    )
                })
            })
            .collect();
    }

    let max_active_decodes = if workers >= 4 { 2 } else { 1 }.min(items.len());
    let pending_items = recipe_batch_work_order(items);
    let item_count = items.len();

    let pool = (
        Mutex::new(BatchPoolState {
            pending_items,
            resize_queue: VecDeque::new(),
            encode_queue: Vec::new(),
            active_decodes: 0,
            max_active_decodes,
            unfinished_items: item_count,
            item_tracks: (0..item_count).map(|_| BatchItemTrack::default()).collect(),
            results: (0..item_count).map(|_| None).collect(),
        }),
        Condvar::new(),
    );

    let (start_tx, start_rx) = std::sync::mpsc::channel::<()>();
    let start_rx = Mutex::new(start_rx);

    let spawned_ok = std::thread::scope(|scope| {
        for _ in 0..workers {
            let start_rx = &start_rx;
            let pool = &pool;
            #[cfg(feature = "icc")]
            let icc_cache_ref = &icc_cache;
            if crate::thread_spawn::spawn(scope, move || {
                if start_rx.lock().ok().and_then(|rx| rx.recv().ok()).is_none() {
                    return;
                }
                let (lock, cv) = pool;
                loop {
                    let work = {
                        let Ok(mut state) = lock.lock() else {
                            return;
                        };
                        loop {
                            if let Some(work) = state.pop_next_work() {
                                break Some(work);
                            }
                            if state.unfinished_items == 0 {
                                break None;
                            }
                            let Ok(guard) = cv.wait(state) else {
                                return;
                            };
                            state = guard;
                        }
                    };
                    let Some(work) = work else {
                        break;
                    };

                    match work {
                        BatchWork::DecodeItem(item_idx) => {
                            let item = &items[item_idx];
                            let result = contain_panic(|| {
                                decode_recipe_batch_item(
                                    item.source().clone(),
                                    item.recipe(),
                                    #[cfg(feature = "icc")]
                                    Some(icc_cache_ref),
                                    #[cfg(test)]
                                    item_idx,
                                    #[cfg(test)]
                                    on_row,
                                )
                            });
                            match result {
                                Ok(DecodeBatchItemOutcome::Completed(output)) => {
                                    if let Ok(mut state) = lock.lock() {
                                        state.complete_item_result(item_idx, Ok(*output));
                                        cv.notify_all();
                                    }
                                }
                                Ok(DecodeBatchItemOutcome::MultiTarget { active, cached }) => {
                                    let item_workers = match effective_dag_workers(
                                        &active.groups,
                                        &active.planned,
                                        active.transparent,
                                        active.recipe,
                                        &cached,
                                        active.budget.available(),
                                        workers,
                                    ) {
                                        Ok(w) => w,
                                        Err(err) => {
                                            drop(cached);
                                            drop(active);
                                            if let Ok(mut state) = lock.lock() {
                                                state.complete_item_result(item_idx, Err(err.into()));
                                                cv.notify_all();
                                            }
                                            continue;
                                        }
                                    };
                                    let max_item_parallelism =
                                        workers.min(active.planned.len()).max(1);
                                    if item_workers < max_item_parallelism {
                                        if let Ok(mut state) = lock.lock() {
                                            let track = &mut state.item_tracks[item_idx];
                                            track.active = Some(Arc::clone(&active));
                                            track.remaining_tasks = 1;
                                            track.remaining_cached_users = 1;
                                            state.resize_queue.push_back(
                                                BatchWork::RunItemSequential {
                                                    item_idx,
                                                    active,
                                                    cached,
                                                },
                                            );
                                            cv.notify_all();
                                        }
                                    } else {
                                        let mut order: Vec<usize> =
                                            (0..active.groups.len()).collect();
                                        let actual_alpha =
                                            active.transparent && cached.has_non_opaque_alpha();
                                        order.sort_by_key(|&idx| {
                                            let (peak, ext_px, inner_px) = group_schedule_weight(
                                                &active.groups[idx],
                                                &active.planned,
                                                active.transparent,
                                                actual_alpha,
                                            );
                                            (
                                                std::cmp::Reverse(peak),
                                                std::cmp::Reverse(ext_px),
                                                std::cmp::Reverse(inner_px),
                                                idx,
                                            )
                                        });
                                        let group_count = order.len();
                                        if let Ok(mut state) = lock.lock() {
                                            let track = &mut state.item_tracks[item_idx];
                                            track.active = Some(Arc::clone(&active));
                                            track.remaining_tasks = group_count;
                                            track.remaining_cached_users = group_count;
                                            for group_idx in order {
                                                let group = &active.groups[group_idx];
                                                match group.mode {
                                                    GroupMode::Direct => {
                                                        state.resize_queue.push_back(
                                                            BatchWork::DirectTarget {
                                                                item_idx,
                                                                target_idx: group.target_indices[0],
                                                                active: Arc::clone(&active),
                                                                cached: Arc::clone(&cached),
                                                            },
                                                        );
                                                    }
                                                    GroupMode::SharedQuantized { .. }
                                                    | GroupMode::SharedLinearF32 => {
                                                        state.resize_queue.push_back(
                                                            BatchWork::MaterializeGroup {
                                                                item_idx,
                                                                group_idx,
                                                                active: Arc::clone(&active),
                                                                cached: Arc::clone(&cached),
                                                            },
                                                        );
                                                    }
                                                }
                                            }
                                            drop(cached);
                                            drop(active);
                                            cv.notify_all();
                                        }
                                    }
                                }
                                Err(err) => {
                                    if let Ok(mut state) = lock.lock() {
                                        state.complete_item_result(item_idx, Err(err));
                                        cv.notify_all();
                                    }
                                }
                            }
                        }
                        BatchWork::MaterializeGroup {
                            item_idx,
                            group_idx,
                            active,
                            cached,
                        } => {
                            let aborted = lock
                                .lock()
                                .map_or(true, |state| state.item_tracks[item_idx].aborted);
                            if aborted {
                                drop(cached);
                                drop(active);
                                if let Ok(mut state) = lock.lock() {
                                    state.finish_task_for_item(item_idx);
                                    cv.notify_all();
                                }
                                continue;
                            }
                            let control = ProcessingControl {
                                token: active.recipe.cancellation_token(),
                                deadline: active.recipe.deadline(),
                            };
                            let group = &active.groups[group_idx];
                            let freed_source_after_resize = if active.groups.len() == 1 {
                                cached.buffer_bytes()
                            } else {
                                0
                            };
                            let max_concurrent_consumers =
                                workers.min(group.target_indices.len()).max(1);
                            let result = contain_panic(|| {
                                materialize_shared_frame(
                                    group,
                                    &active.planned,
                                    &cached,
                                    freed_source_after_resize,
                                    max_concurrent_consumers,
                                    active.size,
                                    active.transparent,
                                    active.recipe,
                                    active.overlays.as_deref(),
                                    &active.budget,
                                    &control,
                                    &active.tracker,
                                    1,
                                )
                            });
                            match result {
                                Ok(MaterializeOutcome::Materialized(frame)) => {
                                    drop(cached);
                                    let count = group.target_indices.len();
                                    if let Ok(mut state) = lock.lock() {
                                        let track = &mut state.item_tracks[item_idx];
                                        if track.remaining_cached_users > 0 {
                                            track.remaining_cached_users -= 1;
                                        }
                                        let release_decode = track.remaining_cached_users == 0;
                                        if release_decode {
                                            state.release_decode_slot(item_idx);
                                        }
                                        if state.item_tracks[item_idx].aborted {
                                            drop(frame);
                                            drop(active);
                                            state.finish_task_for_item(item_idx);
                                        } else {
                                            let mut frame_opt = Some(frame);
                                            for (pos, &target_idx) in
                                                group.target_indices.iter().enumerate()
                                            {
                                                let consumer_frame = if pos + 1 == count {
                                                    frame_opt.take().expect("shared frame present")
                                                } else {
                                                    Arc::clone(
                                                        frame_opt
                                                            .as_ref()
                                                            .expect("shared frame present"),
                                                    )
                                                };
                                                let target = &active.planned[target_idx];
                                                let priority = (
                                                    format_priority_weight(target.format),
                                                    u64::from(target.output_size.width)
                                                        * u64::from(target.output_size.height),
                                                );
                                                state.encode_queue.push(
                                                    BatchWork::EncodeFromShared {
                                                        item_idx,
                                                        target_idx,
                                                        active: Arc::clone(&active),
                                                        frame: consumer_frame,
                                                        is_reused: pos > 0,
                                                        priority,
                                                    },
                                                );
                                            }
                                            state.item_tracks[item_idx].remaining_tasks =
                                                state.item_tracks[item_idx].remaining_tasks - 1
                                                    + count;
                                            drop(active);
                                        }
                                        cv.notify_all();
                                    }
                                }
                                Ok(MaterializeOutcome::FallbackDirect) => {
                                    if let Ok(mut state) = lock.lock() {
                                        if state.item_tracks[item_idx].aborted {
                                            drop(cached);
                                            drop(active);
                                            state.finish_task_for_item(item_idx);
                                        } else {
                                            // Materialization declined due to tight budget;
                                            // serialize this group's direct encodes so concurrent
                                            // sinks cannot race for the item's remaining budget.
                                            state.resize_queue.push_front(
                                                BatchWork::DirectGroupSerial {
                                                    item_idx,
                                                    group_idx,
                                                    active,
                                                    cached,
                                                },
                                            );
                                        }
                                        cv.notify_all();
                                    }
                                }
                                Err(err) => {
                                    drop(cached);
                                    drop(active);
                                    if let Ok(mut state) = lock.lock() {
                                        state.record_item_error(item_idx, err);
                                        state.finish_task_for_item(item_idx);
                                        cv.notify_all();
                                    }
                                }
                            }
                        }
                        BatchWork::EncodeFromShared {
                            item_idx,
                            target_idx,
                            active,
                            frame,
                            is_reused,
                            ..
                        } => {
                            let aborted = lock
                                .lock()
                                .map_or(true, |state| state.item_tracks[item_idx].aborted);
                            if aborted {
                                drop(frame);
                                drop(active);
                                if let Ok(mut state) = lock.lock() {
                                    state.finish_task_for_item(item_idx);
                                    cv.notify_all();
                                }
                                continue;
                            }
                            let control = ProcessingControl {
                                token: active.recipe.cancellation_token(),
                                deadline: active.recipe.deadline(),
                            };
                            let target = &active.planned[target_idx];
                            let result = contain_panic(|| {
                                encode_from_shared(
                                    target,
                                    frame,
                                    active.transparent,
                                    active.input_depth,
                                    active.recipe,
                                    &active.budget,
                                    &control,
                                    active.color_signal,
                                    active.hdr_tone_mapping,
                                    active.dec_backend,
                                    active.decoder_internal_memory,
                                    active.base_discarded,
                                    active.sanitized_metadata.as_ref(),
                                    active.target_hidden_color[target_idx],
                                    active.open_duration,
                                    active.decode_duration,
                                )
                            });
                            match result {
                                Ok(output) => {
                                    if is_reused {
                                        active.tracker.reuses.fetch_add(1, Ordering::Relaxed);
                                    }
                                    if let Ok(mut slot) = active.slots[target_idx].lock() {
                                        *slot = Some(output);
                                    }
                                    drop(active);
                                    let ready = lock
                                        .lock()
                                        .ok()
                                        .and_then(|mut state| state.finish_task_for_item(item_idx));
                                    if let Some(finished_arc) = ready {
                                        let built = match Arc::try_unwrap(finished_arc) {
                                            Ok(owned) => owned.into_output(),
                                            Err(_) => Err(ProcessingError::new(
                                                ProcessingErrorKind::Internal,
                                                "recipe batch state remained referenced after final target",
                                            )),
                                        };
                                        if let Ok(mut state) = lock.lock() {
                                            state.complete_item_result(item_idx, built);
                                            cv.notify_all();
                                        }
                                    } else {
                                        cv.notify_all();
                                    }
                                }
                                Err(err) => {
                                    drop(active);
                                    if let Ok(mut state) = lock.lock() {
                                        state.record_item_error(item_idx, err);
                                        state.finish_task_for_item(item_idx);
                                        cv.notify_all();
                                    }
                                }
                            }
                        }
                        BatchWork::DirectTarget {
                            item_idx,
                            target_idx,
                            active,
                            cached,
                        } => {
                            let aborted = lock
                                .lock()
                                .map_or(true, |state| state.item_tracks[item_idx].aborted);
                            if aborted {
                                drop(cached);
                                drop(active);
                                if let Ok(mut state) = lock.lock() {
                                    state.finish_task_for_item(item_idx);
                                    cv.notify_all();
                                }
                                continue;
                            }
                            let control = ProcessingControl {
                                token: active.recipe.cancellation_token(),
                                deadline: active.recipe.deadline(),
                            };
                            let target = &active.planned[target_idx];
                            let result = contain_panic(|| {
                                let mut view = CachedRegionView::new(&cached);
                                execute_single_target(
                                    target,
                                    &mut view,
                                    active.size,
                                    active.transparent,
                                    active.input_depth,
                                    active.recipe,
                                    active.overlays.clone(),
                                    &active.budget,
                                    &control,
                                    active.color_signal,
                                    active.hdr_tone_mapping,
                                    active.dec_backend,
                                    active.decoder_internal_memory,
                                    active.base_discarded,
                                    active.sanitized_metadata.as_ref(),
                                    &active.hidden_color,
                                    Some(active.target_hidden_color[target_idx]),
                                    active.open_duration,
                                    1,
                                    Some(active.decode_duration),
                                )
                            });
                            drop(cached);
                            match result {
                                Ok(output) => {
                                    active
                                        .tracker
                                        .resize_executions
                                        .fetch_add(1, Ordering::Relaxed);
                                    if let Ok(mut slot) = active.slots[target_idx].lock() {
                                        *slot = Some(output);
                                    }
                                    drop(active);
                                    let ready = lock.lock().ok().and_then(|mut state| {
                                        let track = &mut state.item_tracks[item_idx];
                                        if track.remaining_cached_users > 0 {
                                            track.remaining_cached_users -= 1;
                                        }
                                        if track.remaining_cached_users == 0 {
                                            state.release_decode_slot(item_idx);
                                        }
                                        state.finish_task_for_item(item_idx)
                                    });
                                    if let Some(finished_arc) = ready {
                                        let built = match Arc::try_unwrap(finished_arc) {
                                            Ok(owned) => owned.into_output(),
                                            Err(_) => Err(ProcessingError::new(
                                                ProcessingErrorKind::Internal,
                                                "recipe batch state remained referenced after final target",
                                            )),
                                        };
                                        if let Ok(mut state) = lock.lock() {
                                            state.complete_item_result(item_idx, built);
                                            cv.notify_all();
                                        }
                                    } else {
                                        cv.notify_all();
                                    }
                                }
                                Err(err) => {
                                    drop(active);
                                    if let Ok(mut state) = lock.lock() {
                                        state.record_item_error(item_idx, err);
                                        state.finish_task_for_item(item_idx);
                                        cv.notify_all();
                                    }
                                }
                            }
                        }
                        BatchWork::DirectGroupSerial {
                            item_idx,
                            group_idx,
                            active,
                            cached,
                        } => {
                            let aborted = lock
                                .lock()
                                .map_or(true, |state| state.item_tracks[item_idx].aborted);
                            if aborted {
                                drop(cached);
                                drop(active);
                                if let Ok(mut state) = lock.lock() {
                                    state.finish_task_for_item(item_idx);
                                    cv.notify_all();
                                }
                                continue;
                            }
                            let control = ProcessingControl {
                                token: active.recipe.cancellation_token(),
                                deadline: active.recipe.deadline(),
                            };
                            let group = &active.groups[group_idx];
                            let result = contain_panic(|| {
                                for &target_idx in &group.target_indices {
                                    control.check()?;
                                    let target = &active.planned[target_idx];
                                    let mut view = CachedRegionView::new(&cached);
                                    let output = execute_single_target(
                                        target,
                                        &mut view,
                                        active.size,
                                        active.transparent,
                                        active.input_depth,
                                        active.recipe,
                                        active.overlays.clone(),
                                        &active.budget,
                                        &control,
                                        active.color_signal,
                                        active.hdr_tone_mapping,
                                        active.dec_backend,
                                        active.decoder_internal_memory,
                                        active.base_discarded,
                                        active.sanitized_metadata.as_ref(),
                                        &active.hidden_color,
                                        Some(active.target_hidden_color[target_idx]),
                                        active.open_duration,
                                        1,
                                        Some(active.decode_duration),
                                    )?;
                                    active
                                        .tracker
                                        .resize_executions
                                        .fetch_add(1, Ordering::Relaxed);
                                    if let Ok(mut slot) = active.slots[target_idx].lock() {
                                        *slot = Some(output);
                                    }
                                }
                                Ok(())
                            });
                            drop(cached);
                            match result {
                                Ok(()) => {
                                    drop(active);
                                    let ready = lock.lock().ok().and_then(|mut state| {
                                        let track = &mut state.item_tracks[item_idx];
                                        if track.remaining_cached_users > 0 {
                                            track.remaining_cached_users -= 1;
                                        }
                                        if track.remaining_cached_users == 0 {
                                            state.release_decode_slot(item_idx);
                                        }
                                        state.finish_task_for_item(item_idx)
                                    });
                                    if let Some(finished_arc) = ready {
                                        let built = match Arc::try_unwrap(finished_arc) {
                                            Ok(owned) => owned.into_output(),
                                            Err(_) => Err(ProcessingError::new(
                                                ProcessingErrorKind::Internal,
                                                "recipe batch state remained referenced after final target",
                                            )),
                                        };
                                        if let Ok(mut state) = lock.lock() {
                                            state.complete_item_result(item_idx, built);
                                            cv.notify_all();
                                        }
                                    } else {
                                        cv.notify_all();
                                    }
                                }
                                Err(err) => {
                                    drop(active);
                                    if let Ok(mut state) = lock.lock() {
                                        state.record_item_error(item_idx, err);
                                        state.finish_task_for_item(item_idx);
                                        cv.notify_all();
                                    }
                                }
                            }
                        }
                        BatchWork::RunItemSequential {
                            item_idx,
                            active,
                            cached,
                        } => {
                            let aborted = lock
                                .lock()
                                .map_or(true, |state| state.item_tracks[item_idx].aborted);
                            if aborted {
                                drop(cached);
                                drop(active);
                                if let Ok(mut state) = lock.lock() {
                                    state.finish_task_for_item(item_idx);
                                    cv.notify_all();
                                }
                                continue;
                            }
                            let control = ProcessingControl {
                                token: active.recipe.cancellation_token(),
                                deadline: active.recipe.deadline(),
                            };
                            let mut order: Vec<usize> = (0..active.groups.len()).collect();
                            let actual_alpha =
                                active.transparent && cached.has_non_opaque_alpha();
                            order.sort_by_key(|&idx| {
                                (
                                    group_schedule_weight(
                                        &active.groups[idx],
                                        &active.planned,
                                        active.transparent,
                                        actual_alpha,
                                    ),
                                    idx,
                                )
                            });
                            let mut cached_opt = Some(cached);
                            let release_cached = |cached_slot: &mut Option<Arc<CachedRegion>>| {
                                if cached_slot.take().is_some()
                                    && let Ok(mut state) = lock.lock()
                                {
                                    let track = &mut state.item_tracks[item_idx];
                                    track.remaining_cached_users = 0;
                                    state.release_decode_slot(item_idx);
                                    cv.notify_all();
                                }
                            };
                            let result = contain_panic(|| -> Result<(), ProcessingError> {
                                for (pos, group_idx) in order.into_iter().enumerate() {
                                    control.check()?;
                                    let group = &active.groups[group_idx];
                                    let is_last_group = pos + 1 == active.groups.len();
                                    match group.mode {
                                        GroupMode::Direct => {
                                            let target_idx = group.target_indices[0];
                                            let target = &active.planned[target_idx];
                                            let cached_ref = cached_opt
                                                .as_ref()
                                                .expect("cached region still live for pending group");
                                            let mut view = CachedRegionView::new(cached_ref);
                                            let output = execute_single_target(
                                                target,
                                                &mut view,
                                                active.size,
                                                active.transparent,
                                                active.input_depth,
                                                active.recipe,
                                                active.overlays.clone(),
                                                &active.budget,
                                                &control,
                                                active.color_signal,
                                                active.hdr_tone_mapping,
                                                active.dec_backend,
                                                active.decoder_internal_memory,
                                                active.base_discarded,
                                                active.sanitized_metadata.as_ref(),
                                                &active.hidden_color,
                                                Some(active.target_hidden_color[target_idx]),
                                                active.open_duration,
                                                1,
                                                Some(active.decode_duration),
                                            )?;
                                            active
                                                .tracker
                                                .resize_executions
                                                .fetch_add(1, Ordering::Relaxed);
                                            if let Ok(mut slot) = active.slots[target_idx].lock() {
                                                *slot = Some(output);
                                            }
                                            if is_last_group {
                                                release_cached(&mut cached_opt);
                                            }
                                        }
                                        GroupMode::SharedQuantized { .. }
                                        | GroupMode::SharedLinearF32 => {
                                            let outcome = {
                                                let cached_ref = cached_opt.as_ref().expect(
                                                    "cached region still live for pending group",
                                                );
                                                materialize_shared_frame(
                                                    group,
                                                    &active.planned,
                                                    cached_ref,
                                                    if is_last_group {
                                                        cached_ref.buffer_bytes()
                                                    } else {
                                                        0
                                                    },
                                                    1,
                                                    active.size,
                                                    active.transparent,
                                                    active.recipe,
                                                    active.overlays.as_deref(),
                                                    &active.budget,
                                                    &control,
                                                    &active.tracker,
                                                    1,
                                                )?
                                            };
                                            match outcome {
                                                MaterializeOutcome::Materialized(frame) => {
                                                    let emitted_alpha = frame.emitted_alpha;
                                                    if is_last_group {
                                                        release_cached(&mut cached_opt);
                                                    }
                                                    let ordered_targets =
                                                        ordered_sequential_consumers(
                                                            group,
                                                            &active.planned,
                                                            active.transparent,
                                                            emitted_alpha,
                                                        )?;
                                                    let count = ordered_targets.len();
                                                    let mut frame_opt = Some(frame);
                                                    for (consumer_pos, target_idx) in
                                                        ordered_targets.into_iter().enumerate()
                                                    {
                                                        control.check()?;
                                                        let target = &active.planned[target_idx];
                                                        let consumer_frame = if consumer_pos + 1
                                                            == count
                                                        {
                                                            frame_opt
                                                                .take()
                                                                .expect("shared frame present")
                                                        } else {
                                                            Arc::clone(
                                                                frame_opt
                                                                    .as_ref()
                                                                    .expect("shared frame present"),
                                                            )
                                                        };
                                                        let output = encode_from_shared(
                                                            target,
                                                            consumer_frame,
                                                            active.transparent,
                                                            active.input_depth,
                                                            active.recipe,
                                                            &active.budget,
                                                            &control,
                                                            active.color_signal,
                                                            active.hdr_tone_mapping,
                                                            active.dec_backend,
                                                            active.decoder_internal_memory,
                                                            active.base_discarded,
                                                            active.sanitized_metadata.as_ref(),
                                                            active.target_hidden_color[target_idx],
                                                            active.open_duration,
                                                            active.decode_duration,
                                                        )?;
                                                        if consumer_pos > 0 {
                                                            active
                                                                .tracker
                                                                .reuses
                                                                .fetch_add(1, Ordering::Relaxed);
                                                        }
                                                        if let Ok(mut slot) =
                                                            active.slots[target_idx].lock()
                                                        {
                                                            *slot = Some(output);
                                                        }
                                                    }
                                                }
                                                MaterializeOutcome::FallbackDirect => {
                                                    for &target_idx in &group.target_indices {
                                                        control.check()?;
                                                        let target = &active.planned[target_idx];
                                                        let cached_ref = cached_opt.as_ref().expect(
                                                            "cached region still live for pending group",
                                                        );
                                                        let mut view =
                                                            CachedRegionView::new(cached_ref);
                                                        let output = execute_single_target(
                                                            target,
                                                            &mut view,
                                                            active.size,
                                                            active.transparent,
                                                            active.input_depth,
                                                            active.recipe,
                                                            active.overlays.clone(),
                                                            &active.budget,
                                                            &control,
                                                            active.color_signal,
                                                            active.hdr_tone_mapping,
                                                            active.dec_backend,
                                                            active.decoder_internal_memory,
                                                            active.base_discarded,
                                                            active.sanitized_metadata.as_ref(),
                                                            &active.hidden_color,
                                                            Some(
                                                                active.target_hidden_color
                                                                    [target_idx],
                                                            ),
                                                            active.open_duration,
                                                            1,
                                                            Some(active.decode_duration),
                                                        )?;
                                                        active
                                                            .tracker
                                                            .resize_executions
                                                            .fetch_add(1, Ordering::Relaxed);
                                                        if let Ok(mut slot) =
                                                            active.slots[target_idx].lock()
                                                        {
                                                            *slot = Some(output);
                                                        }
                                                    }
                                                    if is_last_group {
                                                        release_cached(&mut cached_opt);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                Ok(())
                            });
                            release_cached(&mut cached_opt);
                            match result {
                                Ok(()) => {
                                    drop(active);
                                    let ready = lock
                                        .lock()
                                        .ok()
                                        .and_then(|mut state| state.finish_task_for_item(item_idx));
                                    if let Some(finished_arc) = ready {
                                        let built = match Arc::try_unwrap(finished_arc) {
                                            Ok(owned) => owned.into_output(),
                                            Err(_) => Err(ProcessingError::new(
                                                ProcessingErrorKind::Internal,
                                                "recipe batch state remained referenced after final target",
                                            )),
                                        };
                                        if let Ok(mut state) = lock.lock() {
                                            state.complete_item_result(item_idx, built);
                                            cv.notify_all();
                                        }
                                    } else {
                                        cv.notify_all();
                                    }
                                }
                                Err(err) => {
                                    drop(active);
                                    if let Ok(mut state) = lock.lock() {
                                        state.record_item_error(item_idx, err);
                                        state.finish_task_for_item(item_idx);
                                        cv.notify_all();
                                    }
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
        return (0..item_count)
            .map(|_| {
                Err(ProcessingError::new(
                    ProcessingErrorKind::ResourceExhausted,
                    "could not start a recipe batch worker",
                ))
            })
            .collect();
    }

    let Ok(state) = pool.0.into_inner() else {
        return (0..item_count)
            .map(|_| {
                Err(ProcessingError::new(
                    ProcessingErrorKind::Internal,
                    "recipe batch state lock was poisoned",
                ))
            })
            .collect();
    };
    state
        .results
        .into_iter()
        .map(|slot| {
            slot.unwrap_or_else(|| {
                Err(ProcessingError::new(
                    ProcessingErrorKind::Internal,
                    "a recipe batch worker stopped before finishing its item",
                ))
            })
        })
        .collect()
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
    /// Post-resize, pre-extend inner dimensions.
    target_size: Size,
    /// Post-extend output dimensions (equals `target_size` when `extend` is `None`).
    output_size: Size,
    /// Active non-zero canvas padding for this target.
    extend: Option<crate::extend::ExtendOptions>,
    density: u8,
    format: OutputFormat,
    output_settings: OutputSettings,
    output_depth: u8,
    hdr_output: Option<crate::hdr::HdrOutputSignal>,
    discard_hdr_metadata: bool,
    composite_group_id: usize,
    composite_layers: usize,
    overlay_discarded: DiscardedSet,
    overlay_max_depth: u8,
    overlay_decoder_requests: u32,
    overlay_buffer_bytes: usize,
    flatten: Option<crate::flatten::FlattenOptions>,
    output_transparent: bool,
    output_grayscale: bool,
}

fn effective_layers_for_variant(recipe: &Recipe, variant_index: usize) -> Vec<CompositeLayer> {
    let variant_layers = &recipe.variants[variant_index].composites;
    let mut combined = Vec::with_capacity(recipe.composites.len() + variant_layers.len());
    combined.extend(recipe.composites.iter().cloned());
    combined.extend(variant_layers.iter().cloned());
    combined
}

fn recipe_has_any_composites(recipe: &Recipe) -> bool {
    !recipe.composites.is_empty() || recipe.variants.iter().any(|v| !v.composites.is_empty())
}

fn recipe_any_overlay_is_avif(recipe: &Recipe) -> bool {
    any_layer_is_avif(&recipe.composites)
        || recipe
            .variants
            .iter()
            .any(|v| any_layer_is_avif(&v.composites))
}

fn variant_composite_group_ids(recipe: &Recipe) -> Vec<usize> {
    let mut unique: Vec<Vec<CompositeLayer>> = Vec::new();
    let mut ids = Vec::with_capacity(recipe.variants.len());
    for variant_index in 0..recipe.variants.len() {
        let layers = effective_layers_for_variant(recipe, variant_index);
        if let Some(pos) = unique.iter().position(|existing| existing == &layers) {
            ids.push(pos);
        } else {
            let pos = unique.len();
            unique.push(layers);
            ids.push(pos);
        }
    }
    ids
}

fn decode_recipe_overlays(
    recipe: &Recipe,
    planned: &[PlannedTarget],
    has_extended_linear: bool,
    budget: &MemoryBudget,
    control: ProcessingControl<'_>,
    #[cfg(feature = "icc")] icc_cache: Option<&crate::cms::IccTableCache>,
) -> Result<Option<Arc<DecodedOverlayCache>>, ProcessingError> {
    if !recipe_has_any_composites(recipe) {
        return Ok(None);
    }
    let mut source_precisions: Vec<(&crate::pipeline::CompositeSource, bool, bool)> = Vec::new();
    for target in planned {
        if target.composite_layers == 0 {
            continue;
        }
        let eff = crate::sharpen::effective_working_precision(
            recipe.precision,
            target.output_depth,
            Size {
                width: target.crop.width,
                height: target.crop.height,
            },
            target.target_size,
            recipe.filter,
            recipe.sharpen,
            true,
            target.flatten,
            has_extended_linear,
        );
        let need_f32 = eff == WorkingPrecision::F32;
        let need_f64 = eff == WorkingPrecision::F64Reference;
        for layer in recipe
            .composites
            .iter()
            .chain(recipe.variants[target.variant_index].composites.iter())
        {
            let src = layer.source();
            if let Some((_, f32_flag, f64_flag)) = source_precisions
                .iter_mut()
                .find(|(existing, _, _)| *existing == src)
            {
                *f32_flag |= need_f32;
                *f64_flag |= need_f64;
            } else {
                source_precisions.push((src, need_f32, need_f64));
            }
        }
    }
    if source_precisions.is_empty() {
        return Ok(None);
    }
    let kernels = match recipe.kernel_level_ceiling {
        Some(ceiling) => ferrisma_kernels::Kernels::with_ceiling(ceiling.to_kernels()),
        None => ferrisma_kernels::Kernels::best(),
    };
    let cache = DecodedOverlayCache::decode_unique_with_precisions(
        source_precisions,
        OverlayDecodeContext {
            max_input_bytes: recipe.limits.max_input_bytes(),
            max_input_pixels: recipe.limits.max_input_pixels(),
            profile_policy: recipe.profile_policy,
            hdr_policy: recipe.hdr_policy,
            avif_decoder: recipe.avif_decoder,
            kernels: &kernels,
            budget,
            control,
            #[cfg(feature = "icc")]
            icc_cache,
        },
    )?;
    Ok(Some(Arc::new(cache)))
}

fn populate_planned_overlay_metadata(
    recipe: &Recipe,
    planned: &mut [PlannedTarget],
    has_extended_linear: bool,
    overlays: Option<&DecodedOverlayCache>,
) -> Result<(), ProcessingError> {
    let Some(cache) = overlays else {
        return Ok(());
    };
    let mut variant_layers: Vec<Vec<CompositeLayer>> = Vec::with_capacity(recipe.variants.len());
    let mut variant_meta: Vec<(DiscardedSet, u8)> = Vec::with_capacity(recipe.variants.len());
    for variant_index in 0..recipe.variants.len() {
        let layers = effective_layers_for_variant(recipe, variant_index);
        variant_meta.push(cache.metadata_for_layers(&layers)?);
        variant_layers.push(layers);
    }
    for target in planned {
        let (discarded, max_depth) = variant_meta[target.variant_index];
        target.overlay_discarded = discarded;
        target.overlay_max_depth = max_depth;
        if target.composite_layers > 0 {
            let eff = crate::sharpen::effective_working_precision(
                recipe.precision,
                target.output_depth,
                Size {
                    width: target.crop.width,
                    height: target.crop.height,
                },
                target.target_size,
                recipe.filter,
                recipe.sharpen,
                true,
                target.flatten,
                has_extended_linear,
            );
            let (reqs, bytes) =
                cache.target_overlay_stats(&variant_layers[target.variant_index], eff)?;
            target.overlay_decoder_requests = reqs;
            target.overlay_buffer_bytes = bytes;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
fn decode_recipe_batch_item<'a>(
    source: Source<'_>,
    recipe: &'a Recipe,
    #[cfg(feature = "icc")] icc_cache: Option<&crate::cms::IccTableCache>,
    #[cfg(test)] item_idx: usize,
    #[cfg(test)] on_row: Option<&BatchRowHook>,
) -> Result<DecodeBatchItemOutcome<'a>, ProcessingError> {
    let started = Instant::now();
    recipe.validate()?;
    let control = ProcessingControl {
        token: recipe.cancellation_token(),
        deadline: recipe.deadline(),
    };
    control.check()?;

    let recipe_hash = recipe.hash();
    let (input_data, input_format) = load_source(source, recipe.limits.max_input_bytes())?;
    let encoded = input_data.as_slice();

    if input_format != ImageFormat::Avif
        && !recipe_any_overlay_is_avif(recipe)
        && recipe.avif_decoder != AvifDecoder::default()
    {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "avif_decoder applies to AVIF input only",
        ));
    }
    control.check()?;

    let raw_source = open_source(
        encoded,
        input_format,
        recipe.limits.max_input_pixels(),
        recipe.avif_decoder,
        recipe.hdr_policy.allows_hdr_input(),
    )?;
    control.check()?;
    let budget = MemoryBudget::new(recipe.limits.max_managed_bytes());
    let stored_size = raw_source.info().size;
    let source_orientation = raw_source.orientation();
    let metadata_stored_size = raw_source.metadata_stored_size();
    let metadata_orientation = raw_source.metadata_orientation();
    let user_orientation = recipe.user_orientation();
    let effective_orientation = source_orientation.compose(user_orientation);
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
        raw_source.xmp_packet(&budget)?.and_then(|xmp| {
            xmp_focus::extract_focus_from_xmp(
                &xmp,
                metadata_stored_size,
                metadata_orientation,
                user_orientation,
            )
        })
    } else {
        None
    };
    let decode_threads = 1_usize;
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

    let dec_backend = decoder_backend(input_format, recipe.avif_decoder);
    let PreparedSource {
        source: mut actual,
        source_is_gray,
        color_signal,
        base_discarded,
        hidden_color,
        hidden_color_crops,
        hdr_tone_mapping,
        hdr,
        sanitized_metadata,
    } = prepare_source_stack(
        raw_source,
        SourceStackOptions {
            decode_threads,
            max_input_pixels: recipe.limits.max_input_pixels(),
            pixel_count_override: None,
            user_orientation,
            profile_policy: recipe.profile_policy,
            hdr_policy: recipe.hdr_policy,
            metadata_policy: recipe.metadata_policy,
            budget: &budget,
            control,
            #[cfg(feature = "icc")]
            icc_cache,
        },
    )?;
    let size = actual.info().size;
    let input_depth = actual.info().depth;
    let transparent = actual.info().layout == crate::decoder::ChannelLayout::Rgba;
    if recipe_has_any_composites(recipe) && hdr.is_preserving() {
        return Err(refuse_hdr_preserve_composite("HDR images"));
    }

    let variant_comp_ids = variant_composite_group_ids(recipe);
    let mut planned: Vec<PlannedTarget> = Vec::with_capacity(recipe.target_count());
    let mut total_output_pixels = 0_u64;
    let mut union_rect: Option<Rect> = None;

    for (variant_index, variant) in recipe.variants.iter().enumerate() {
        let requested_flatten = variant.effective_flatten(recipe.flatten);
        if hdr.is_preserving() && requested_flatten.is_some() {
            return Err(ProcessingError::refused(
                ProcessingErrorKind::UnsupportedColor,
                Some(crate::pipeline::RefusalReason::HdrTransfer),
                "alpha flattening with an sRGB background cannot be combined with HdrPolicy::Preserve on an HDR input; use HdrPolicy::ToneMapToSdr to flatten into SDR",
            ));
        }
        let effective_flatten = if transparent { requested_flatten } else { None };
        let (crop, focus_used) = resolve_variant_crop(variant.crop, size, metadata_focus)?;
        let effective_extend = recipe.effective_extend(variant);
        union_rect = Some(match union_rect {
            None => crop,
            Some(existing) => rect_union(existing, crop)?,
        });

        let widths = variant.layout.expand()?;
        let composite_layers = recipe.composites.len() + variant.composites.len();
        let composite_group_id = variant_comp_ids[variant_index];
        let output_transparent = (transparent && effective_flatten.is_none())
            || effective_extend.is_some_and(crate::extend::ExtendOptions::adds_alpha);
        let output_grayscale = source_is_gray
            && effective_flatten.is_some_and(crate::flatten::FlattenOptions::is_achromatic)
            && !output_transparent
            && composite_layers == 0
            && effective_extend.is_none_or(|ext| ext.background().preserves_grayscale());
        for (width, density) in widths {
            let resize_opts = ResizeOptions::default()
                .with_width(width)
                .with_without_enlargement(variant.without_enlargement);
            let (resolved_crop, target_size) = crate::resize_geometry::resolve(crop, &resize_opts)?;
            let output_size = match effective_extend {
                Some(ext) => ext.extended_size(target_size)?,
                None => target_size,
            };
            let target_pixels = u64::from(output_size.width) * u64::from(output_size.height);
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
                let output_settings = effective_quality.resolve_settings(
                    format,
                    density,
                    &recipe.encoder_overrides,
                )?;
                if let Some(ext) = effective_extend {
                    ext.validate_output_alpha(format, false)?;
                }
                let output_depth = validate_target_encoder(
                    format,
                    &output_settings,
                    output_size,
                    input_depth,
                    recipe.limits.max_output_bytes(),
                    hdr.is_preserving(),
                )?;
                if let Some(ext) = effective_extend {
                    ext.validate_hdr_preserve(hdr.is_preserving())?;
                }
                let (hdr_output, discard_hdr_metadata) = hdr.resolve_target_output(format);
                let planned_target = PlannedTarget {
                    variant_index,
                    crop: resolved_crop,
                    focus_used,
                    target_size,
                    output_size,
                    extend: effective_extend,
                    density,
                    format,
                    output_settings,
                    output_depth,
                    hdr_output,
                    discard_hdr_metadata,
                    composite_group_id,
                    composite_layers,
                    overlay_discarded: DiscardedSet::default(),
                    overlay_max_depth: 0,
                    overlay_decoder_requests: 0,
                    overlay_buffer_bytes: 0,
                    flatten: effective_flatten,
                    output_transparent,
                    output_grayscale,
                };
                let min_target_bytes =
                    target_sink_reservation_split(&planned_target, transparent, false, false)?.1;
                if min_target_bytes > recipe.limits.max_managed_bytes() {
                    return Err(Error::BudgetExceeded {
                        requested: min_target_bytes,
                        available: recipe.limits.max_managed_bytes(),
                    }
                    .into());
                }
                planned.push(planned_target);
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

    let has_extended_linear = crate::sharpen::source_may_have_extended_linear(actual.info());
    let overlays = decode_recipe_overlays(
        recipe,
        &planned,
        has_extended_linear,
        &budget,
        control,
        #[cfg(feature = "icc")]
        icc_cache,
    )?;
    populate_planned_overlay_metadata(
        recipe,
        &mut planned,
        has_extended_linear,
        overlays.as_deref(),
    )?;
    control.check()?;

    let union_pixels = u64::from(union_rect.width).saturating_mul(u64::from(union_rect.height));
    actual.prepare_conversion(union_pixels, &budget)?;
    control.check()?;

    let open_duration = started.elapsed();

    if planned.len() == 1 {
        let target = &planned[0];
        let overlay_decoder_requests = overlays
            .as_ref()
            .map_or(0, |c| c.overlay_decoder_requests());
        let overlay_buffer_bytes = overlays.as_ref().map_or(0, |c| c.total_buffer_bytes());
        let output = execute_single_target(
            target,
            &mut *actual,
            size,
            transparent,
            input_depth,
            recipe,
            overlays,
            &budget,
            &control,
            color_signal,
            hdr_tone_mapping,
            dec_backend,
            decoder_internal_memory,
            base_discarded,
            sanitized_metadata.as_ref(),
            &hidden_color,
            None,
            open_duration,
            1,
            None,
        )?;
        let decoder_work = output.report.decoder_work.clone();
        drop(actual);
        debug_assert_eq!(budget.snapshot().live, 0);
        let peak_managed_bytes = budget.snapshot().peak;
        return Ok(DecodeBatchItemOutcome::Completed(Box::new(RecipeOutput {
            targets: vec![output],
            report: RecipeReport {
                decoder_requests: 1,
                decoder_work,
                union_crop: public_rect(union_rect),
                peak_managed_bytes,
                source_buffer_bytes: 0,
                resize_executions: 1,
                shared_intermediates_materialized: 0,
                shared_intermediate_reuses: 0,
                shared_intermediate_peak_bytes: 0,
                overlay_decoder_requests,
                overlay_buffer_bytes,
                decoder_internal_memory,
                recipe_hash,
                total_duration: started.elapsed(),
            },
        })));
    }

    let mut unique_crops: Vec<Rect> = Vec::new();
    let mut target_crop_probe_index: Vec<usize> = Vec::with_capacity(planned.len());
    for target in &planned {
        let idx = if let Some(pos) = unique_crops.iter().position(|&c| c == target.crop) {
            pos
        } else {
            unique_crops.push(target.crop);
            unique_crops.len() - 1
        };
        target_crop_probe_index.push(idx);
    }
    let stored_probes = unique_crops
        .iter()
        .map(|&crop| {
            let stored_crop = effective_orientation.stored_rect(crop, stored_size)?;
            Ok((stored_crop, AtomicBool::new(false)))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let _ = hidden_color_crops.set(stored_probes);

    let decode_started = Instant::now();
    let cache_rows = CacheRows::plan(&planned, recipe, actual.info());
    let cached = CachedRegion::decode_once(
        &mut *actual,
        union_rect,
        cache_rows,
        &budget,
        control,
        #[cfg(test)]
        on_row.map(|hook| (item_idx, hook)),
    )?;
    let decode_duration = decode_started.elapsed();
    drop(actual);
    control.check()?;

    let target_hidden_color: Vec<bool> = hidden_color_crops.get().map_or_else(
        || vec![false; planned.len()],
        |probes| {
            target_crop_probe_index
                .iter()
                .map(|&idx| probes[idx].1.load(Ordering::Relaxed))
                .collect()
        },
    );

    let source_buffer_bytes = cached.buffer_bytes();
    let decoder_work = build_decoder_work(
        union_rect,
        &cached.decode_report,
        DecodeScaling::FullResolution,
        DecodeScaling::FullResolution,
    );

    if recipe.precision == WorkingPrecision::F64Reference {
        let (target_outputs, tracker) = execute_cached_targets(
            &planned,
            cached,
            size,
            transparent,
            input_depth,
            recipe,
            overlays.as_ref(),
            &budget,
            &control,
            color_signal,
            hdr_tone_mapping,
            dec_backend,
            decoder_internal_memory,
            base_discarded,
            sanitized_metadata.as_ref(),
            &hidden_color,
            &target_hidden_color,
            open_duration,
            decode_duration,
            1,
            1,
        )?;
        let overlay_decoder_requests = overlays
            .as_ref()
            .map_or(0, |c| c.overlay_decoder_requests());
        let overlay_buffer_bytes = overlays.as_ref().map_or(0, |c| c.total_buffer_bytes());
        drop(overlays);
        let stats = DagStats {
            source_buffer_bytes,
            resize_executions: tracker.resize_executions.load(Ordering::Acquire),
            shared_intermediates_materialized: tracker.materialized.load(Ordering::Acquire),
            shared_intermediate_reuses: tracker.reuses.load(Ordering::Acquire),
            shared_intermediate_peak_bytes: tracker.peak_bytes.load(Ordering::Acquire),
        };
        debug_assert_eq!(tracker.live_bytes.load(Ordering::Acquire), 0);
        debug_assert_eq!(budget.snapshot().live, 0);
        let peak_managed_bytes = budget.snapshot().peak;
        return Ok(DecodeBatchItemOutcome::Completed(Box::new(RecipeOutput {
            targets: target_outputs,
            report: RecipeReport {
                decoder_requests: 1,
                decoder_work,
                union_crop: public_rect(union_rect),
                peak_managed_bytes,
                source_buffer_bytes: stats.source_buffer_bytes,
                resize_executions: stats.resize_executions,
                shared_intermediates_materialized: stats.shared_intermediates_materialized,
                shared_intermediate_reuses: stats.shared_intermediate_reuses,
                shared_intermediate_peak_bytes: stats.shared_intermediate_peak_bytes,
                overlay_decoder_requests,
                overlay_buffer_bytes,
                decoder_internal_memory,
                recipe_hash,
                total_duration: started.elapsed(),
            },
        })));
    }

    let groups = build_geometry_groups(&planned, &cached, recipe);
    let slots = planned.iter().map(|_| Mutex::new(None)).collect();
    let active = Arc::new(ActiveRecipe {
        recipe,
        started,
        recipe_hash,
        size,
        transparent,
        input_depth,
        union_rect,
        budget,
        color_signal,
        hdr_tone_mapping,
        dec_backend,
        decoder_internal_memory,
        base_discarded,
        sanitized_metadata,
        hidden_color,
        target_hidden_color,
        open_duration,
        decode_duration,
        source_buffer_bytes,
        decoder_work,
        planned,
        groups,
        overlays,
        tracker: Arc::new(SharedIntermediateTracker::new()),
        slots,
    });
    Ok(DecodeBatchItemOutcome::MultiTarget {
        active,
        cached: Arc::new(cached),
    })
}

#[allow(clippy::too_many_lines)]
fn run_recipe_inner(
    engine_threads: usize,
    source: Source<'_>,
    recipe: &Recipe,
    sinks: Option<&mut [Sink<'_>]>,
    #[cfg(feature = "icc")] icc_cache: Option<&crate::cms::IccTableCache>,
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

    if input_format != ImageFormat::Avif
        && !recipe_any_overlay_is_avif(recipe)
        && recipe.avif_decoder != AvifDecoder::default()
    {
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
    let budget = MemoryBudget::new(recipe.limits.max_managed_bytes());
    let stored_size = raw_source.info().size;
    let source_orientation = raw_source.orientation();
    let metadata_stored_size = raw_source.metadata_stored_size();
    let metadata_orientation = raw_source.metadata_orientation();
    let user_orientation = recipe.user_orientation();
    let effective_orientation = source_orientation.compose(user_orientation);
    // Extract XMP focus from the adapter's single metadata walk only if at
    // least one variant requests `Focus::Metadata` (#546). Any owned
    // decompression buffer (such as JXL `brob`) is accounted against `budget`,
    // and allocation or budget exhaustion fails closed instead of silently
    // changing the crop (ADR-0042 D3).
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
        raw_source.xmp_packet(&budget)?.and_then(|xmp| {
            xmp_focus::extract_focus_from_xmp(
                &xmp,
                metadata_stored_size,
                metadata_orientation,
                user_orientation,
            )
        })
    } else {
        None
    };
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

    let dec_backend = decoder_backend(input_format, recipe.avif_decoder);
    let PreparedSource {
        source: mut actual,
        source_is_gray,
        color_signal,
        base_discarded,
        hidden_color,
        hidden_color_crops,
        hdr_tone_mapping,
        hdr,
        sanitized_metadata,
    } = prepare_source_stack(
        raw_source,
        SourceStackOptions {
            decode_threads,
            max_input_pixels: recipe.limits.max_input_pixels(),
            pixel_count_override: None,
            user_orientation,
            profile_policy: recipe.profile_policy,
            hdr_policy: recipe.hdr_policy,
            metadata_policy: recipe.metadata_policy,
            budget: &budget,
            control,
            #[cfg(feature = "icc")]
            icc_cache,
        },
    )?;
    let size = actual.info().size;
    let input_depth = actual.info().depth;
    let transparent = actual.info().layout == crate::decoder::ChannelLayout::Rgba;
    if recipe_has_any_composites(recipe) && hdr.is_preserving() {
        return Err(refuse_hdr_preserve_composite("HDR images"));
    }

    // 4. Plan all variants and targets, validating output pixel limits, depths,
    //    and compiled encoder features BEFORE decoding any pixels.
    let variant_comp_ids = variant_composite_group_ids(recipe);
    let mut planned: Vec<PlannedTarget> = Vec::with_capacity(recipe.target_count());
    let mut total_output_pixels = 0_u64;
    let mut union_rect: Option<Rect> = None;

    for (variant_index, variant) in recipe.variants.iter().enumerate() {
        let requested_flatten = variant.effective_flatten(recipe.flatten);
        if hdr.is_preserving() && requested_flatten.is_some() {
            return Err(ProcessingError::refused(
                ProcessingErrorKind::UnsupportedColor,
                Some(crate::pipeline::RefusalReason::HdrTransfer),
                "alpha flattening with an sRGB background cannot be combined with HdrPolicy::Preserve on an HDR input; use HdrPolicy::ToneMapToSdr to flatten into SDR",
            ));
        }
        let effective_flatten = if transparent { requested_flatten } else { None };
        let (crop, focus_used) = resolve_variant_crop(variant.crop, size, metadata_focus)?;
        let effective_extend = recipe.effective_extend(variant);
        union_rect = Some(match union_rect {
            None => crop,
            Some(existing) => rect_union(existing, crop)?,
        });

        let widths = variant.layout.expand()?;
        let composite_layers = recipe.composites.len() + variant.composites.len();
        let composite_group_id = variant_comp_ids[variant_index];
        let output_transparent = (transparent && effective_flatten.is_none())
            || effective_extend.is_some_and(crate::extend::ExtendOptions::adds_alpha);
        let output_grayscale = source_is_gray
            && effective_flatten.is_some_and(crate::flatten::FlattenOptions::is_achromatic)
            && !output_transparent
            && composite_layers == 0
            && effective_extend.is_none_or(|ext| ext.background().preserves_grayscale());
        for (width, density) in widths {
            let resize_opts = ResizeOptions::default()
                .with_width(width)
                .with_without_enlargement(variant.without_enlargement);
            let (resolved_crop, target_size) = crate::resize_geometry::resolve(crop, &resize_opts)?;
            let output_size = match effective_extend {
                Some(ext) => ext.extended_size(target_size)?,
                None => target_size,
            };
            let target_pixels = u64::from(output_size.width) * u64::from(output_size.height);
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
                let output_settings = effective_quality.resolve_settings(
                    format,
                    density,
                    &recipe.encoder_overrides,
                )?;
                if let Some(ext) = effective_extend {
                    ext.validate_output_alpha(format, false)?;
                }
                let output_depth = validate_target_encoder(
                    format,
                    &output_settings,
                    output_size,
                    input_depth,
                    recipe.limits.max_output_bytes(),
                    hdr.is_preserving(),
                )?;
                if let Some(ext) = effective_extend {
                    ext.validate_hdr_preserve(hdr.is_preserving())?;
                }
                let (hdr_output, discard_hdr_metadata) = hdr.resolve_target_output(format);
                let planned_target = PlannedTarget {
                    variant_index,
                    crop: resolved_crop,
                    focus_used,
                    target_size,
                    output_size,
                    extend: effective_extend,
                    density,
                    format,
                    output_settings,
                    output_depth,
                    hdr_output,
                    discard_hdr_metadata,
                    composite_group_id,
                    composite_layers,
                    overlay_discarded: DiscardedSet::default(),
                    overlay_max_depth: 0,
                    overlay_decoder_requests: 0,
                    overlay_buffer_bytes: 0,
                    flatten: effective_flatten,
                    output_transparent,
                    output_grayscale,
                };
                let min_target_bytes =
                    target_sink_reservation_split(&planned_target, transparent, false, false)?.1;
                if min_target_bytes > recipe.limits.max_managed_bytes() {
                    return Err(Error::BudgetExceeded {
                        requested: min_target_bytes,
                        available: recipe.limits.max_managed_bytes(),
                    }
                    .into());
                }
                planned.push(planned_target);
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

    // Decode every unique overlay once before executing targets (ADR-0057).
    let has_extended_linear = crate::sharpen::source_may_have_extended_linear(actual.info());
    let mut overlays = decode_recipe_overlays(
        recipe,
        &planned,
        has_extended_linear,
        &budget,
        control,
        #[cfg(feature = "icc")]
        icc_cache,
    )?;
    populate_planned_overlay_metadata(
        recipe,
        &mut planned,
        has_extended_linear,
        overlays.as_deref(),
    )?;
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
    let overlay_decoder_requests = overlays
        .as_ref()
        .map_or(0, |c| c.overlay_decoder_requests());
    let overlay_buffer_bytes = overlays.as_ref().map_or(0, |c| c.total_buffer_bytes());

    let (mut outputs, decoder_work, dag_stats) = if planned.len() == 1 {
        let target = &planned[0];
        let output = execute_single_target(
            target,
            &mut *actual,
            size,
            transparent,
            input_depth,
            recipe,
            overlays.take(),
            &budget,
            &control,
            color_signal,
            hdr_tone_mapping,
            dec_backend,
            decoder_internal_memory,
            base_discarded,
            sanitized_metadata.as_ref(),
            &hidden_color,
            None,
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
        // Issue #516: register each unique target crop in stored coordinates on
        // the pre-conversion `HiddenColorProbe` before decoding the union
        // rectangle, so `Discarded::HiddenColor` is observed on raw decoder
        // samples per crop under both `F32` and `F64Reference`.
        let mut unique_crops: Vec<Rect> = Vec::new();
        let mut target_crop_probe_index: Vec<usize> = Vec::with_capacity(planned.len());
        for target in &planned {
            let idx = if let Some(pos) = unique_crops.iter().position(|&c| c == target.crop) {
                pos
            } else {
                unique_crops.push(target.crop);
                unique_crops.len() - 1
            };
            target_crop_probe_index.push(idx);
        }
        let stored_probes = unique_crops
            .iter()
            .map(|&crop| {
                let stored_crop = effective_orientation.stored_rect(crop, stored_size)?;
                Ok((stored_crop, AtomicBool::new(false)))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let _ = hidden_color_crops.set(stored_probes);

        let decode_started = Instant::now();
        let cache_rows = CacheRows::plan(&planned, recipe, actual.info());
        let cached = CachedRegion::decode_once(
            &mut *actual,
            union_rect,
            cache_rows,
            &budget,
            control,
            #[cfg(test)]
            None,
        )?;
        let decode_duration = decode_started.elapsed();
        control.check()?;

        let target_hidden_color: Vec<bool> = hidden_color_crops.get().map_or_else(
            || vec![false; planned.len()],
            |probes| {
                target_crop_probe_index
                    .iter()
                    .map(|&idx| probes[idx].1.load(Ordering::Relaxed))
                    .collect()
            },
        );

        let source_buffer_bytes = cached.buffer_bytes();
        let decoder_work = build_decoder_work(
            union_rect,
            &cached.decode_report,
            DecodeScaling::FullResolution,
            DecodeScaling::FullResolution,
        );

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
            overlays.as_ref(),
            &budget,
            &control,
            color_signal,
            hdr_tone_mapping,
            dec_backend,
            decoder_internal_memory,
            base_discarded,
            sanitized_metadata.as_ref(),
            &hidden_color,
            &target_hidden_color,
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

    // 6. Deliver outputs to caller-provided sinks when using `run_into` (issue #513).
    // Stage and sync all `Sink::File` outputs before writing writers or publishing
    // any destination file, so an unwritable directory, missing parent, disk-full
    // write, or failing writer leaves existing file destinations untouched and
    // cleans up temporary staging directories automatically on drop.
    if let Some(sinks) = sinks {
        let mut staged_files = Vec::new();
        for (target, sink) in outputs.iter_mut().zip(sinks.iter_mut()) {
            if let Sink::File(path) = sink {
                let staged = crate::cli::destination::StagedReplacement::stage(path, |file| {
                    std::io::Write::write_all(file, &target.bytes)
                })
                .map_err(|error| {
                    ProcessingError::io(format!("cannot write {}: {error}", path.display()), error)
                })?;
                target.bytes.clear();
                staged_files.push((path.clone(), staged));
            }
        }
        for (target, sink) in outputs.iter_mut().zip(sinks.iter_mut()) {
            if let Sink::Writer(writer) = sink {
                writer
                    .write_all(&target.bytes)
                    .and_then(|()| writer.flush())
                    .map_err(|error| {
                        ProcessingError::io(format!("cannot write to output sink: {error}"), error)
                    })?;
                target.bytes.clear();
            }
        }
        for (path, staged) in staged_files {
            staged.publish().map_err(|error| {
                ProcessingError::io(format!("cannot write {}: {error}", path.display()), error)
            })?;
        }
    }

    drop(overlays);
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
        overlay_decoder_requests,
        overlay_buffer_bytes,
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

#[allow(
    clippy::unnecessary_wraps,
    reason = "returns Err(FeatureDisabled) when individual write Cargo features are off"
)]
fn check_output_feature_enabled(format: OutputFormat) -> Result<(), ProcessingError> {
    match format {
        #[cfg(feature = "avif-write")]
        OutputFormat::Avif => Ok(()),
        #[cfg(not(feature = "avif-write"))]
        OutputFormat::Avif => Err(ProcessingError::new(
            ProcessingErrorKind::FeatureDisabled,
            "enable the avif-write Cargo feature",
        )),
        #[cfg(feature = "webp-write")]
        OutputFormat::WebP => Ok(()),
        #[cfg(not(feature = "webp-write"))]
        OutputFormat::WebP => Err(ProcessingError::new(
            ProcessingErrorKind::FeatureDisabled,
            "enable the webp-write Cargo feature",
        )),
        #[cfg(feature = "png-write")]
        OutputFormat::Png => Ok(()),
        #[cfg(not(feature = "png-write"))]
        OutputFormat::Png => Err(ProcessingError::new(
            ProcessingErrorKind::FeatureDisabled,
            "enable the png-write Cargo feature",
        )),
        #[cfg(feature = "jpeg-write")]
        OutputFormat::Jpeg => Ok(()),
        #[cfg(not(feature = "jpeg-write"))]
        OutputFormat::Jpeg => Err(ProcessingError::new(
            ProcessingErrorKind::FeatureDisabled,
            "enable the jpeg-write Cargo feature",
        )),
        #[cfg(feature = "jpeg-xl-write")]
        OutputFormat::JpegXl => Ok(()),
        #[cfg(not(feature = "jpeg-xl-write"))]
        OutputFormat::JpegXl => Err(ProcessingError::new(
            ProcessingErrorKind::FeatureDisabled,
            "enable the jpeg-xl-write Cargo feature",
        )),
    }
}

fn validate_target_encoder(
    format: OutputFormat,
    output_settings: &OutputSettings,
    target_size: Size,
    input_depth: u8,
    max_output_bytes: usize,
    hdr_preserve: bool,
) -> Result<u8, ProcessingError> {
    check_output_feature_enabled(format)?;
    crate::pipeline::validate_builtin_output_dimensions(format, target_size)?;
    #[cfg(feature = "jpeg-xl-write")]
    if format == OutputFormat::JpegXl {
        let tmp = TransformOptions::new(OutputGeometry::Exact {
            width: target_size.width,
            height: target_size.height,
        })
        .with_output(output_settings.clone())
        .with_max_output_bytes(max_output_bytes);
        JxlSink::validate(&tmp)?;
    }
    #[cfg(feature = "png-write")]
    if format == OutputFormat::Png
        && let OutputSettings::Png(png) = output_settings
    {
        crate::png_sink::PngSink::validate_options(png)?;
    }
    #[cfg(feature = "jpeg-write")]
    if format == OutputFormat::Jpeg
        && let OutputSettings::Jpeg(jpeg) = output_settings
    {
        crate::jpeg_sink::JpegSink::validate_options(jpeg)?;
    }
    #[cfg(not(feature = "jpeg-xl-write"))]
    let _ = max_output_bytes;

    #[cfg(feature = "avif-write")]
    let own_avif = (format == OutputFormat::Avif).then(crate::pipeline::LibavifBackend::new);
    #[cfg(feature = "avif-write")]
    let backend: Option<&dyn EncoderBackend> = own_avif
        .as_ref()
        .map(|encoder| encoder as &dyn EncoderBackend);
    #[cfg(not(feature = "avif-write"))]
    let backend: Option<&dyn EncoderBackend> = None;

    let admitted = admitted_output_depths(backend, format);
    let output_depth = resolve_output_depth_for_hdr(
        output_settings.requested_depth(),
        input_depth,
        admitted,
        format,
        backend,
        hdr_preserve,
    )?;
    #[cfg(feature = "avif-write")]
    if let Some(backend) = backend {
        let req = crate::encoder_backend::EncodeRequest {
            output: output_settings.clone(),
            width: target_size.width,
            height: target_size.height,
            has_alpha: false,
            depth: output_depth,
            threads: 1,
            max_output_bytes,
            concurrent_row_producer: false,
            hdr_output: None,
            metadata: None,
        };
        backend.required_frame_bytes(&req)?;
    }
    Ok(output_depth)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct GeometryKey {
    crop_x: u32,
    crop_y: u32,
    crop_w: u32,
    crop_h: u32,
    target_w: u32,
    target_h: u32,
    composite_group_id: usize,
    flatten: Option<crate::flatten::FlattenOptions>,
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
    flatten: Option<crate::flatten::FlattenOptions>,
    mode: GroupMode,
    target_indices: Vec<usize>,
}

impl GeometryGroup {
    fn output_pixels(&self) -> u64 {
        u64::from(self.target_size.width) * u64::from(self.target_size.height)
    }
}

/// Compute `(peak_managed_bytes, max_extended_pixels, inner_pixels)` for
/// ordering geometry groups across both tight-budget sequential schedules
/// (ascending: smallest memory footprint first so `CachedRegion` is released
/// before the heaviest extended sink opens) and parallel LPT schedules
/// (descending by extended output size and sink footprint).
fn group_schedule_weight(
    group: &GeometryGroup,
    planned: &[PlannedTarget],
    transparent: bool,
    actual_alpha: bool,
) -> (usize, u64, u64) {
    let max_ext_pixels = group
        .target_indices
        .iter()
        .map(|&idx| {
            let out = planned[idx].output_size;
            u64::from(out.width).saturating_mul(u64::from(out.height))
        })
        .max()
        .unwrap_or_else(|| group.output_pixels());
    let peak_bytes = match group.mode {
        GroupMode::Direct => group
            .target_indices
            .first()
            .and_then(|&idx| {
                target_sink_reservation_bytes(&planned[idx], transparent, actual_alpha, false).ok()
            })
            .unwrap_or(usize::MAX),
        GroupMode::SharedQuantized { .. } | GroupMode::SharedLinearF32 => {
            let shared = shared_frame_bytes(group).unwrap_or(usize::MAX);
            let alpha = if actual_alpha {
                EmittedAlpha::NonOpaque
            } else {
                EmittedAlpha::Opaque
            };
            shared_encode_peak_bytes(group, planned, transparent, alpha, shared, 1)
                .unwrap_or(usize::MAX)
        }
    };
    (peak_bytes, max_ext_pixels, group.output_pixels())
}

fn group_targets_stay_f32(
    planned: &[PlannedTarget],
    indices: &[usize],
    crop: Rect,
    target_size: Size,
    recipe: &Recipe,
    flatten: Option<crate::flatten::FlattenOptions>,
    has_extended_linear: bool,
) -> bool {
    recipe.precision == WorkingPrecision::F32
        && indices.iter().all(|&idx| {
            crate::sharpen::effective_working_precision(
                recipe.precision,
                planned[idx].output_depth,
                Size {
                    width: crop.width,
                    height: crop.height,
                },
                target_size,
                recipe.filter,
                recipe.sharpen,
                planned[idx].composite_layers > 0,
                flatten,
                has_extended_linear,
            ) == WorkingPrecision::F32
        })
}

#[allow(clippy::too_many_lines)]
fn build_geometry_groups(
    planned: &[PlannedTarget],
    cached: &CachedRegion,
    recipe: &Recipe,
) -> Vec<GeometryGroup> {
    let mut bucket_index: BTreeMap<GeometryKey, usize> = BTreeMap::new();
    let mut raw_buckets: Vec<(
        Rect,
        Size,
        Option<crate::flatten::FlattenOptions>,
        Vec<usize>,
    )> = Vec::new();
    for (idx, target) in planned.iter().enumerate() {
        let key = GeometryKey {
            crop_x: target.crop.x,
            crop_y: target.crop.y,
            crop_w: target.crop.width,
            crop_h: target.crop.height,
            target_w: target.target_size.width,
            target_h: target.target_size.height,
            composite_group_id: target.composite_group_id,
            flatten: target.flatten,
        };
        if let Some(&pos) = bucket_index.get(&key) {
            raw_buckets[pos].3.push(idx);
        } else {
            let pos = raw_buckets.len();
            bucket_index.insert(key, pos);
            raw_buckets.push((target.crop, target.target_size, target.flatten, vec![idx]));
        }
    }

    let plain_srgb_no_deferred = cached.deferred.is_none()
        && cached.info.semantics().color == ColorEncoding::Cicp([1, 13, 0, 1]);

    let mut groups = Vec::with_capacity(raw_buckets.len());
    for (crop, target_size, flatten, indices) in raw_buckets {
        if indices.len() <= 1 {
            groups.push(GeometryGroup {
                crop,
                target_size,
                flatten,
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
                flatten,
                mode: GroupMode::SharedQuantized { depth: first_depth },
                target_indices: indices,
            });
            continue;
        }
        let has_composites = planned[indices[0]].composite_layers > 0;
        let is_identity = plain_srgb_no_deferred
            && !has_composites
            && flatten.is_none()
            && crop.width == target_size.width
            && crop.height == target_size.height;
        let all_f32 = group_targets_stay_f32(
            planned,
            &indices,
            crop,
            target_size,
            recipe,
            flatten,
            cached.may_have_extended_linear(),
        );
        // Targets on both sides of the depth limit of linear rows read
        // different rows, as their transcodes would.
        let same_rows = cached.linear.is_none()
            || indices.iter().all(|&idx| {
                cached.serves_linear(planned[idx].output_depth)
                    == cached.serves_linear(planned[indices[0]].output_depth)
            });
        if all_f32 && same_rows && !is_identity && recipe.sharpen.is_none() && !has_composites {
            groups.push(GeometryGroup {
                crop,
                target_size,
                flatten,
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
                    flatten,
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
    working_precision: WorkingPrecision,
    kernel_level: KernelLevel,
    kernel_level_reason: KernelLevelReason,
    transform_time: Duration,
}

#[derive(Clone, Copy)]
enum EmittedAlpha {
    /// Emitted frame is opaque at every target bit depth.
    Opaque,
    /// Emitted frame has non-opaque alpha (quantized frame or non-finite linear alpha).
    NonOpaque,
    /// Linear `f32` shared frame with its minimum finite alpha in `0..=1`,
    /// evaluated per target bit depth using the exact quantization rule.
    LinearMin(f32),
}

impl EmittedAlpha {
    fn for_depth(self, depth: u8) -> bool {
        match self {
            Self::Opaque => false,
            Self::NonOpaque => true,
            Self::LinearMin(min_alpha) => {
                let max = crate::output_depth::max_code(depth);
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "clamped alpha in 0..=1 scaled by u16 max_code fits in u16"
                )]
                let quantized = (min_alpha.clamp(0.0, 1.0) * f32::from(max)).round() as u16;
                quantized != max
            }
        }
    }

    fn may_have_alpha(self) -> bool {
        !matches!(self, Self::Opaque)
    }
}

struct SharedResizedFrame {
    tracked: TrackedSharedPixels,
    meta: ResizeMeta,
    emitted_alpha: EmittedAlpha,
}

enum MaterializeOutcome {
    Materialized(Arc<SharedResizedFrame>),
    FallbackDirect,
}

fn resolve_kernels_and_level(
    recipe: &Recipe,
    precision: WorkingPrecision,
) -> Result<(ferrisma_kernels::Kernels, KernelLevel, KernelLevelReason), ProcessingError> {
    let kernels = match recipe.kernel_level_ceiling {
        Some(ceiling) => ferrisma_kernels::Kernels::with_ceiling(ceiling.to_kernels()),
        None => ferrisma_kernels::Kernels::best(),
    };
    let (kernel_level, kernel_level_reason) = match precision {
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

/// Return `(intake_bytes, total_bytes)` reserved by a target's encoder sink:
/// `intake_bytes` is held while reading rows (alongside any shared frame and
/// linear quantization row), and `total_bytes` is the target's overall peak
/// (the max of `intake_bytes` and the `finish()` reservation after the
/// linear quantization row is dropped and, for the final consumer, after the
/// last `Arc<SharedResizedFrame>` is dropped).
#[allow(clippy::too_many_lines)]
fn target_sink_reservation_split(
    target: &PlannedTarget,
    transparent: bool,
    actual_alpha: bool,
    is_linear_shared: bool,
) -> Result<(usize, usize), Error> {
    let adds_alpha = target
        .extend
        .is_some_and(crate::extend::ExtendOptions::adds_alpha);
    let target_transparent = (transparent && target.flatten.is_none()) || adds_alpha;
    let target_actual_alpha = (actual_alpha && target.flatten.is_none()) || adds_alpha;
    let width = usize::try_from(target.output_size.width).map_err(|_| Error::GeometryOverflow)?;
    let height = usize::try_from(target.output_size.height).map_err(|_| Error::GeometryOverflow)?;
    let inner_width =
        usize::try_from(target.target_size.width).map_err(|_| Error::GeometryOverflow)?;
    let pixels = width.checked_mul(height).ok_or(Error::GeometryOverflow)?;
    let sample_bytes = if target.output_depth > EIGHT {
        std::mem::size_of::<u16>()
    } else {
        1
    };
    let linear_row_bytes = if is_linear_shared {
        inner_width
            .checked_mul(4)
            .and_then(|s| s.checked_mul(sample_bytes))
            .ok_or(Error::GeometryOverflow)?
    } else {
        0
    };
    let extend_row_bytes = target.extend.map_or(Ok(0), |ext| {
        ext.stream_buffer_bytes(target.target_size.width, target.output_depth)
    })?;
    let (intake_bytes, finish_extra_bytes) = match &target.output_settings {
        OutputSettings::Jpeg(jpeg) => {
            let (_, total) = crate::codecs::memory::jpeg_sink_reservation_bytes(
                target.output_size,
                jpeg.chroma(),
            )?;
            (total, 0)
        }
        #[cfg(feature = "jpeg-xl-write")]
        OutputSettings::JpegXl(jxl) => {
            let stored_channels = if target_transparent { 4 } else { 3 };
            let sink_frame_bytes = pixels
                .checked_mul(stored_channels)
                .and_then(|samples| samples.checked_mul(sample_bytes))
                .ok_or(Error::GeometryOverflow)?;
            let codec_bytes = match jxl {
                crate::pipeline::JpegXlOptions::Lossless(_) => {
                    crate::jxl_sink::lossless_codec_reservation_bytes_for_frame(
                        width,
                        height,
                        target_actual_alpha,
                        target.output_depth,
                        sink_frame_bytes,
                    )?
                }
                crate::pipeline::JpegXlOptions::Lossy(_) => {
                    crate::jxl_sink::lossy_codec_reservation_bytes_for_frame(
                        width,
                        height,
                        target_actual_alpha,
                        target.output_depth,
                        sink_frame_bytes,
                    )?
                }
            };
            (sink_frame_bytes, codec_bytes)
        }
        #[cfg(feature = "avif-write")]
        OutputSettings::Avif(_) => {
            let backend = crate::pipeline::LibavifBackend::new();
            let req = crate::encoder_backend::EncodeRequest {
                output: target.output_settings.clone(),
                width: target.output_size.width,
                height: target.output_size.height,
                has_alpha: target_transparent,
                depth: target.output_depth,
                threads: 1,
                max_output_bytes: usize::MAX,
                concurrent_row_producer: false,
                hdr_output: target.hdr_output,
                metadata: None,
            };
            let bytes = if let Ok(bytes) = backend.required_frame_bytes(&req) {
                bytes
            } else {
                pixels
                    .checked_mul(4)
                    .and_then(|samples| samples.checked_mul(sample_bytes))
                    .ok_or(Error::GeometryOverflow)?
            };
            (bytes, 0)
        }
        OutputSettings::Png(_) => (0, 0),
        OutputSettings::WebP(crate::pipeline::WebpOptions::Lossy(_)) => {
            let stored_channels = if target_transparent { 4 } else { 3 };
            let frame_bytes = pixels
                .checked_mul(stored_channels)
                .ok_or(Error::GeometryOverflow)?;
            // `WebpSink::finish` reserves YUV420(A) planes alongside its intake frame.
            let chroma = width
                .div_ceil(2)
                .checked_mul(height.div_ceil(2))
                .and_then(|c| c.checked_mul(2))
                .ok_or(Error::GeometryOverflow)?;
            let extra = pixels
                .checked_add(chroma)
                .and_then(|n| n.checked_add(if target_actual_alpha { pixels } else { 0 }))
                .ok_or(Error::GeometryOverflow)?;
            (frame_bytes, extra)
        }
        _ => {
            let frame_bytes = pixels
                .checked_mul(4)
                .and_then(|samples| samples.checked_mul(sample_bytes))
                .ok_or(Error::GeometryOverflow)?;
            (frame_bytes, 0)
        }
    };
    let intake = intake_bytes
        .checked_add(linear_row_bytes)
        .and_then(|b| b.checked_add(extend_row_bytes))
        .ok_or(Error::GeometryOverflow)?;
    // `encode_from_shared` releases both the linear quantization row (`out_row`)
    // and the `ExtendStream` work row before `finish_output_sink`, so they are
    // never live simultaneously with `finish_extra_bytes`.
    let finish_peak = intake_bytes
        .checked_add(finish_extra_bytes)
        .ok_or(Error::GeometryOverflow)?;
    Ok((intake, intake.max(finish_peak)))
}

fn target_sink_reservation_bytes(
    target: &PlannedTarget,
    transparent: bool,
    actual_alpha: bool,
    is_linear_shared: bool,
) -> Result<usize, Error> {
    Ok(target_sink_reservation_split(target, transparent, actual_alpha, is_linear_shared)?.1)
}

/// Order sequential consumers lightest-first so the consumer with the largest
/// `finish()` reservation runs last, after `encode_from_shared` drops the final
/// `Arc<SharedResizedFrame>`.
fn ordered_sequential_consumers(
    group: &GeometryGroup,
    planned: &[PlannedTarget],
    transparent: bool,
    emitted_alpha: EmittedAlpha,
) -> Result<Vec<usize>, Error> {
    let is_linear_shared = matches!(group.mode, GroupMode::SharedLinearF32);
    let mut keyed = Vec::with_capacity(group.target_indices.len());
    for (pos, &idx) in group.target_indices.iter().enumerate() {
        let target = &planned[idx];
        let total = target_sink_reservation_bytes(
            target,
            transparent,
            emitted_alpha.for_depth(target.output_depth),
            is_linear_shared,
        )?;
        keyed.push((total, pos, idx));
    }
    keyed.sort_unstable_by_key(|&(total, pos, _)| (total, pos));
    Ok(keyed.into_iter().map(|(_, _, idx)| idx).collect())
}

/// Exact peak managed memory required to encode `group`'s consumers from a
/// `shared_bytes` intermediate under `max_concurrent_consumers`.
fn shared_encode_peak_bytes(
    group: &GeometryGroup,
    planned: &[PlannedTarget],
    transparent: bool,
    emitted_alpha: EmittedAlpha,
    shared_bytes: usize,
    max_concurrent_consumers: usize,
) -> Result<usize, Error> {
    let is_linear_shared = matches!(group.mode, GroupMode::SharedLinearF32);
    let mut entries = Vec::with_capacity(group.target_indices.len());
    for &idx in &group.target_indices {
        let target = &planned[idx];
        entries.push(target_sink_reservation_split(
            target,
            transparent,
            emitted_alpha.for_depth(target.output_depth),
            is_linear_shared,
        )?);
    }
    entries.sort_unstable_by_key(|a| std::cmp::Reverse(a.1));
    if max_concurrent_consumers <= 1 {
        let (largest_intake, largest_total) = entries.first().copied().unwrap_or((0, 0));
        let second_total = entries.get(1).map_or(0, |e| e.1);
        Ok(shared_bytes
            .saturating_add(second_total)
            .max(shared_bytes.saturating_add(largest_intake))
            .max(largest_total))
    } else {
        let count = max_concurrent_consumers.min(entries.len());
        let mut sum_totals = 0_usize;
        for &(_, total) in &entries[..count] {
            sum_totals = sum_totals
                .checked_add(total)
                .ok_or(Error::GeometryOverflow)?;
        }
        Ok(shared_bytes.saturating_add(sum_totals))
    }
}

#[allow(clippy::too_many_lines)]
fn group_resize_reservation_bytes(
    group: &GeometryGroup,
    planned: &[PlannedTarget],
    recipe: &Recipe,
    cached: &CachedRegion,
) -> Result<usize, Error> {
    let supports_identity_bypass = cached.supports_identity_bypass();
    let has_extended_linear = cached.may_have_extended_linear();
    let crop_size = Size {
        width: group.crop.width,
        height: group.crop.height,
    };
    let out_size = group.target_size;
    let first_target = &planned[group.target_indices[0]];
    let group_depth = match group.mode {
        GroupMode::SharedQuantized { depth } => depth,
        GroupMode::SharedLinearF32 => group
            .target_indices
            .iter()
            .map(|&idx| planned[idx].output_depth)
            .max()
            .unwrap_or(EIGHT),
        GroupMode::Direct => first_target.output_depth,
    };
    let output_transfer = first_target.hdr_output.map_or(
        crate::hdr::OutputTransfer::Srgb,
        crate::hdr::HdrOutputSignal::output_transfer,
    );
    let effective_precision = crate::sharpen::effective_working_precision(
        recipe.precision,
        group_depth,
        crop_size,
        out_size,
        recipe.filter,
        recipe.sharpen,
        first_target.composite_layers > 0,
        group.flatten,
        has_extended_linear,
    );
    let out_w = usize::try_from(out_size.width).map_err(|_| Error::GeometryOverflow)?;
    let sample_bytes = if group_depth > EIGHT {
        std::mem::size_of::<u16>()
    } else {
        1
    };
    let out_row_bytes = out_w
        .checked_mul(4)
        .and_then(|s| s.checked_mul(sample_bytes))
        .ok_or(Error::GeometryOverflow)?;
    if supports_identity_bypass
        && !matches!(group.mode, GroupMode::SharedLinearF32)
        && crop_size == out_size
        && recipe.sharpen.is_none()
        && first_target.composite_layers == 0
        && group.flatten.is_none()
        && effective_precision == WorkingPrecision::F32
        && output_transfer == crate::hdr::OutputTransfer::Srgb
    {
        return out_row_bytes
            .checked_add(cached.encoded_row_bytes())
            .ok_or(Error::GeometryOverflow);
    }

    let plan_bytes = crate::quality_execute::resize_plan_reservation_bytes(
        crop_size,
        out_size,
        out_size.width,
        out_size.height,
        recipe.filter,
    )?;
    let elem_bytes = match effective_precision {
        WorkingPrecision::F32 => std::mem::size_of::<f32>(),
        WorkingPrecision::F64Reference => std::mem::size_of::<f64>(),
    };
    let in_w = usize::try_from(crop_size.width).map_err(|_| Error::GeometryOverflow)?;
    let linear_bytes = in_w
        .checked_mul(4)
        .and_then(|s| s.checked_mul(elem_bytes))
        .ok_or(Error::GeometryOverflow)?;
    let ratio_y = u64::from(crop_size.height)
        .div_ceil(u64::from(out_size.height))
        .max(1);
    let taps_y = match recipe.filter {
        crate::quality::Filter::Area => 1_u64,
        crate::quality::Filter::Lanczos3 => 6_u64,
    };
    let ring_rows = usize::try_from(
        ratio_y
            .saturating_mul(taps_y)
            .saturating_add(5)
            .min(u64::from(crop_size.height))
            .saturating_add(1),
    )
    .map_err(|_| Error::GeometryOverflow)?;
    let ring_and_acc_bytes = ring_rows
        .checked_add(1)
        .and_then(|rows| rows.checked_mul(out_w))
        .and_then(|px| px.checked_mul(4))
        .and_then(|s| s.checked_mul(elem_bytes))
        .ok_or(Error::GeometryOverflow)?;
    let sharpen_bytes = if let Some(sharpen) = recipe.sharpen {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "validated positive sigma produces a bounded integer kernel radius"
        )]
        let radius = (3.0_f64 * f64::from(sharpen.sigma())).ceil().max(1.0) as usize;
        let rows = radius.saturating_mul(4).saturating_add(4);
        rows.checked_mul(out_w)
            .and_then(|px| px.checked_mul(4))
            .and_then(|s| s.checked_mul(elem_bytes))
            .ok_or(Error::GeometryOverflow)?
    } else {
        0
    };
    let composite_scratch_bytes = if first_target.composite_layers > 0
        && (recipe.sharpen.is_some() || effective_precision == WorkingPrecision::F64Reference)
    {
        out_w
            .checked_mul(4)
            .and_then(|s| s.checked_mul(elem_bytes))
            .ok_or(Error::GeometryOverflow)?
    } else {
        0
    };
    let conversion_bytes = if supports_identity_bypass {
        if effective_precision == WorkingPrecision::F32 && cached.serves_linear(group_depth) {
            0
        } else {
            cached.encoded_row_bytes()
        }
    } else {
        // Conservative scratch + converted buffers for deferred ICC conversion.
        in_w.checked_mul(8)
            .and_then(|s| s.checked_mul(std::mem::size_of::<f32>()))
            .ok_or(Error::GeometryOverflow)?
    };

    plan_bytes
        .checked_add(linear_bytes)
        .and_then(|b| b.checked_add(ring_and_acc_bytes))
        .and_then(|b| b.checked_add(out_row_bytes))
        .and_then(|b| b.checked_add(sharpen_bytes))
        .and_then(|b| b.checked_add(composite_scratch_bytes))
        .and_then(|b| b.checked_add(conversion_bytes))
        .ok_or(Error::GeometryOverflow)
}

fn top_k_consumer_sink_bytes(
    group: &GeometryGroup,
    planned: &[PlannedTarget],
    transparent: bool,
    actual_alpha: bool,
    max_concurrent: usize,
) -> Result<usize, Error> {
    let is_linear_shared = matches!(group.mode, GroupMode::SharedLinearF32);
    let mut sinks = Vec::with_capacity(group.target_indices.len());
    for &idx in &group.target_indices {
        sinks.push(target_sink_reservation_bytes(
            &planned[idx],
            transparent,
            actual_alpha,
            is_linear_shared,
        )?);
    }
    sinks.sort_unstable_by(|a, b| b.cmp(a));
    let count = max_concurrent.max(1).min(sinks.len());
    let mut total = 0_usize;
    for &bytes in &sinks[..count] {
        total = total.checked_add(bytes).ok_or(Error::GeometryOverflow)?;
    }
    Ok(total)
}

fn shared_frame_bytes(group: &GeometryGroup) -> Result<usize, Error> {
    let width = usize::try_from(group.target_size.width).map_err(|_| Error::GeometryOverflow)?;
    let height = usize::try_from(group.target_size.height).map_err(|_| Error::GeometryOverflow)?;
    let total_samples = width
        .checked_mul(4)
        .and_then(|row| row.checked_mul(height))
        .ok_or(Error::GeometryOverflow)?;
    match group.mode {
        GroupMode::Direct => Ok(0),
        GroupMode::SharedQuantized { depth } => {
            if depth > EIGHT {
                total_samples
                    .checked_mul(std::mem::size_of::<u16>())
                    .ok_or(Error::GeometryOverflow)
            } else {
                Ok(total_samples)
            }
        }
        GroupMode::SharedLinearF32 => total_samples
            .checked_mul(std::mem::size_of::<f32>())
            .ok_or(Error::GeometryOverflow),
    }
}

#[allow(clippy::too_many_arguments)]
fn effective_dag_workers(
    groups: &[GeometryGroup],
    planned: &[PlannedTarget],
    transparent: bool,
    recipe: &Recipe,
    cached: &CachedRegion,
    available_bytes: usize,
    requested_workers: usize,
) -> Result<usize, Error> {
    let actual_alpha = transparent && cached.has_non_opaque_alpha();
    let cached_bytes = cached.buffer_bytes();
    if requested_workers <= 1 || groups.is_empty() {
        return Ok(requested_workers);
    }
    if groups.len() == 1 {
        let group = &groups[0];
        if group.target_indices.len() <= 1 {
            return Ok(1);
        }
        let shared = shared_frame_bytes(group)?;
        let resize_bytes = group_resize_reservation_bytes(group, planned, recipe, cached)?;
        // For a single group, `CachedRegion` is dropped immediately after the
        // shared intermediate is materialized, so concurrent consumer sinks
        // compete only against `available_bytes + cached_bytes - shared`.
        let shared_headroom = available_bytes.saturating_add(cached_bytes);
        let max_k = requested_workers.min(group.target_indices.len());
        for k in (2..=max_k).rev() {
            let concurrent_sinks =
                top_k_consumer_sink_bytes(group, planned, transparent, actual_alpha, k)?;
            let fits_shared = shared > 0
                && shared.saturating_add(resize_bytes) <= available_bytes
                && shared.saturating_add(concurrent_sinks) <= shared_headroom;
            let fits_direct = shared == 0
                && concurrent_sinks.saturating_add(resize_bytes.saturating_mul(k))
                    <= available_bytes;
            if fits_shared || fits_direct {
                return Ok(k);
            }
        }
        return Ok(1);
    }

    // Multiple geometry groups can retain materialized frames, resize plans,
    // and active consumer sinks simultaneously while `CachedRegion` stays
    // alive. Scale down concurrency when needed, falling back to the
    // smallest-first sequential schedule under budget pressure.
    let mut total_shared = 0_usize;
    let mut all_sinks = Vec::with_capacity(planned.len());
    let mut all_resizes = Vec::with_capacity(groups.len());
    for group in groups {
        total_shared = total_shared
            .checked_add(shared_frame_bytes(group)?)
            .ok_or(Error::GeometryOverflow)?;
        all_resizes.push(group_resize_reservation_bytes(
            group, planned, recipe, cached,
        )?);
        let is_linear_shared = matches!(group.mode, GroupMode::SharedLinearF32);
        for &idx in &group.target_indices {
            all_sinks.push(target_sink_reservation_bytes(
                &planned[idx],
                transparent,
                actual_alpha,
                is_linear_shared,
            )?);
        }
    }
    all_sinks.sort_unstable_by(|a, b| b.cmp(a));
    all_resizes.sort_unstable_by(|a, b| b.cmp(a));
    let max_k = requested_workers.min(all_sinks.len());
    for k in (2..=max_k).rev() {
        let concurrent_sinks = all_sinks[..k]
            .iter()
            .try_fold(0_usize, |acc, &b| acc.checked_add(b))
            .ok_or(Error::GeometryOverflow)?;
        let concurrent_resizes = all_resizes[..k.min(all_resizes.len())]
            .iter()
            .try_fold(0_usize, |acc, &b| acc.checked_add(b))
            .ok_or(Error::GeometryOverflow)?;
        if total_shared
            .saturating_add(concurrent_sinks)
            .saturating_add(concurrent_resizes)
            <= available_bytes
        {
            return Ok(k);
        }
    }
    Ok(1)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn materialize_shared_frame(
    group: &GeometryGroup,
    planned: &[PlannedTarget],
    cached: &CachedRegion,
    freed_source_after_resize: usize,
    max_concurrent_consumers: usize,
    size: Size,
    transparent: bool,
    recipe: &Recipe,
    overlays: Option<&DecodedOverlayCache>,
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

    let mut view = CachedRegionView::new(cached);
    let mut graph = Graph::new();
    let input = graph.decoded_source(size, view.info().pixel_format(), view.info().semantics())?;
    let cropped = graph.crop(input, group.crop)?;
    let linear = graph.add_linear_srgb(cropped)?;
    let resized = graph.resize_working(linear, group.target_size, recipe.filter)?;
    let finished = graph.add_srgb8(resized)?;
    let request_rect = Rect::new(0, 0, group.target_size.width, group.target_size.height)?;

    let group_transparent = transparent && group.flatten.is_none();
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
            // Pre-check against the optimistic opaque finish peak first:
            // resampling can quantize a near-opaque RGBA source to fully
            // opaque output, so final alpha-dependent admission happens once
            // emitted alpha is observed below.
            let encode_headroom = budget.available().saturating_add(freed_source_after_resize);
            let min_required_encode_bytes = shared_encode_peak_bytes(
                group,
                planned,
                group_transparent,
                EmittedAlpha::Opaque,
                bytes,
                max_concurrent_consumers,
            )?;
            if min_required_encode_bytes > encode_headroom {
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
            let first_target = &planned[group.target_indices[0]];
            let effective_precision = crate::sharpen::effective_working_precision(
                recipe.precision,
                depth,
                Size {
                    width: group.crop.width,
                    height: group.crop.height,
                },
                group.target_size,
                recipe.filter,
                recipe.sharpen,
                first_target.composite_layers > 0,
                group.flatten,
                cached.may_have_extended_linear(),
            );
            let (kernels, kernel_level, kernel_level_reason) =
                resolve_kernels_and_level(recipe, effective_precision)?;
            let effective_layers = if first_target.composite_layers > 0 {
                effective_layers_for_variant(recipe, first_target.variant_index)
            } else {
                Vec::new()
            };
            let composite_f32 =
                if !effective_layers.is_empty() && effective_precision == WorkingPrecision::F32 {
                    overlays
                        .ok_or_else(|| {
                            ProcessingError::new(
                                ProcessingErrorKind::Internal,
                                "composite overlay cache missing",
                            )
                        })?
                        .plan_f32(group.target_size, &effective_layers)?
                } else {
                    None
                };
            let composite_f64 = if !effective_layers.is_empty()
                && effective_precision == WorkingPrecision::F64Reference
            {
                overlays
                    .ok_or_else(|| {
                        ProcessingError::new(
                            ProcessingErrorKind::Internal,
                            "composite overlay cache missing",
                        )
                    })?
                    .plan_f64(group.target_size, &effective_layers)?
            } else {
                None
            };
            let max_alpha_u16 = crate::output_depth::max_code(depth);
            let run_f32_resize = |threads: usize,
                                  shared_buf: &mut TrackedSharedPixels,
                                  emitted_alpha: &mut bool| {
                *emitted_alpha = false;
                let mut resize_view = CachedRegionView::new(cached);
                execute_fast_with_transfer(
                    &graph,
                    finished,
                    input,
                    &mut resize_view,
                    request_rect,
                    budget,
                    &kernels,
                    threads,
                    depth,
                    output_transfer,
                    recipe.sharpen,
                    composite_f32.clone(),
                    group.flatten,
                    |y, row| {
                        control.check()?;
                        let row_idx = usize::try_from(y).map_err(|_| Error::GeometryOverflow)?;
                        let start = row_idx * row_samples;
                        let end = start + row_samples;
                        match (&mut shared_buf.pixels, row) {
                            (SharedPixels::U8(buf), OutputRow::U8(src)) => {
                                if group_transparent
                                    && !*emitted_alpha
                                    && src.as_chunks::<4>().0.iter().any(|px| px[3] != 255)
                                {
                                    *emitted_alpha = true;
                                }
                                buf.as_mut_slice()[start..end].copy_from_slice(src);
                            }
                            (SharedPixels::U16(buf), OutputRow::U16(src)) => {
                                if group_transparent
                                    && !*emitted_alpha
                                    && src
                                        .as_chunks::<4>()
                                        .0
                                        .iter()
                                        .any(|px| px[3] != max_alpha_u16)
                                {
                                    *emitted_alpha = true;
                                }
                                buf.as_mut_slice()[start..end].copy_from_slice(src);
                            }
                            _ => return Err(Error::IncompleteOutput),
                        }
                        Ok(())
                    },
                )
            };
            let mut emitted_has_alpha = false;
            let processed = match effective_precision {
                WorkingPrecision::F32 => {
                    match run_f32_resize(resize_threads, &mut shared_buf, &mut emitted_has_alpha) {
                        // Parallel resize allocates per-worker scratch buffers; if
                        // that pushes past a tight budget, retry sequentially on
                        // the already-allocated shared frame before falling back.
                        Err(Error::BudgetExceeded { .. }) if resize_threads > 1 => {
                            run_f32_resize(1, &mut shared_buf, &mut emitted_has_alpha)
                        }
                        other => other,
                    }
                }
                WorkingPrecision::F64Reference => execute_quality_with_transfer(
                    &graph,
                    finished,
                    input,
                    &mut view,
                    request_rect,
                    budget,
                    depth,
                    output_transfer,
                    recipe.sharpen,
                    composite_f64.as_ref(),
                    group.flatten,
                    |y, row| {
                        control.check()?;
                        let row_idx = usize::try_from(y).map_err(|_| Error::GeometryOverflow)?;
                        let start = row_idx * row_samples;
                        let end = start + row_samples;
                        match (&mut shared_buf.pixels, row) {
                            (SharedPixels::U8(buf), OutputRow::U8(src)) => {
                                if group_transparent
                                    && !emitted_has_alpha
                                    && src.as_chunks::<4>().0.iter().any(|px| px[3] != 255)
                                {
                                    emitted_has_alpha = true;
                                }
                                buf.as_mut_slice()[start..end].copy_from_slice(src);
                            }
                            (SharedPixels::U16(buf), OutputRow::U16(src)) => {
                                if group_transparent
                                    && !emitted_has_alpha
                                    && src
                                        .as_chunks::<4>()
                                        .0
                                        .iter()
                                        .any(|px| px[3] != max_alpha_u16)
                                {
                                    emitted_has_alpha = true;
                                }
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
            let emitted_alpha = if emitted_has_alpha {
                EmittedAlpha::NonOpaque
            } else {
                EmittedAlpha::Opaque
            };
            if emitted_alpha.may_have_alpha() {
                let required_actual = shared_encode_peak_bytes(
                    group,
                    planned,
                    group_transparent,
                    emitted_alpha,
                    bytes,
                    max_concurrent_consumers,
                )?;
                let post_resize_headroom = budget
                    .available()
                    .saturating_add(bytes)
                    .saturating_add(freed_source_after_resize);
                if required_actual > post_resize_headroom {
                    drop(shared_buf);
                    return Ok(MaterializeOutcome::FallbackDirect);
                }
            }
            let (kernel_level, kernel_level_reason) =
                if effective_precision == WorkingPrecision::F32 && !processed.used_kernels {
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
                        working_precision: effective_precision,
                        kernel_level,
                        kernel_level_reason,
                        transform_time: processed.transform_time,
                    },
                    emitted_alpha,
                },
            )))
        }
        GroupMode::SharedLinearF32 => {
            let (kernels, kernel_level, kernel_level_reason) =
                resolve_kernels_and_level(recipe, recipe.precision)?;
            let bytes = total_samples
                .checked_mul(std::mem::size_of::<f32>())
                .ok_or(Error::GeometryOverflow)?;
            let encode_headroom = budget.available().saturating_add(freed_source_after_resize);
            let min_required_encode_bytes = shared_encode_peak_bytes(
                group,
                planned,
                group_transparent,
                EmittedAlpha::Opaque,
                bytes,
                max_concurrent_consumers,
            )?;
            if min_required_encode_bytes > encode_headroom {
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
            let mut min_alpha = 1.0_f32;
            let mut non_finite_alpha = false;
            let first_target = &planned[group.target_indices[0]];
            let composite_f32 = if first_target.composite_layers > 0 {
                let effective_layers =
                    effective_layers_for_variant(recipe, first_target.variant_index);
                overlays
                    .ok_or_else(|| {
                        ProcessingError::new(
                            ProcessingErrorKind::Internal,
                            "composite overlay cache missing",
                        )
                    })?
                    .plan_f32(group.target_size, &effective_layers)?
            } else {
                None
            };
            let max_depth = group
                .target_indices
                .iter()
                .map(|&idx| planned[idx].output_depth)
                .max()
                .unwrap_or(EIGHT);
            let outcome = execute_fast_linear(
                &graph,
                finished,
                input,
                &mut view,
                request_rect,
                budget,
                &kernels,
                max_depth,
                recipe.sharpen,
                composite_f32,
                group.flatten,
                |y, acc| {
                    control.check()?;
                    let row_idx = usize::try_from(y).map_err(|_| Error::GeometryOverflow)?;
                    let start = row_idx * row_samples;
                    let end = start + row_samples;
                    if group_transparent {
                        for px in acc.as_chunks::<4>().0 {
                            let a = px[3];
                            if !a.is_finite() {
                                non_finite_alpha = true;
                            } else if a < min_alpha {
                                min_alpha = a;
                            }
                        }
                    }
                    if let SharedPixels::LinearF32(buf) = &mut shared_buf.pixels {
                        let dst = &mut buf.as_mut_slice()[start..end];
                        dst.copy_from_slice(acc);
                        if let Some(flatten) = group.flatten {
                            crate::flatten::flatten_linear_row_f32_in_place(dst, flatten)?;
                        }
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
            let emitted_alpha = if !group_transparent {
                EmittedAlpha::Opaque
            } else if non_finite_alpha {
                EmittedAlpha::NonOpaque
            } else {
                EmittedAlpha::LinearMin(min_alpha)
            };
            if emitted_alpha.may_have_alpha() {
                let required_actual = shared_encode_peak_bytes(
                    group,
                    planned,
                    group_transparent,
                    emitted_alpha,
                    bytes,
                    max_concurrent_consumers,
                )?;
                let post_resize_headroom = budget
                    .available()
                    .saturating_add(bytes)
                    .saturating_add(freed_source_after_resize);
                if required_actual > post_resize_headroom {
                    drop(shared_buf);
                    return Ok(MaterializeOutcome::FallbackDirect);
                }
            }
            tracker.materialized.fetch_add(1, Ordering::Relaxed);
            tracker.resize_executions.fetch_add(1, Ordering::Relaxed);
            Ok(MaterializeOutcome::Materialized(Arc::new(
                SharedResizedFrame {
                    tracked: shared_buf,
                    meta: ResizeMeta {
                        decoder: processed.decoder,
                        decoder_requests: processed.decoder_requests,
                        transform_threads: processed.transform_threads,
                        working_precision: recipe.precision,
                        kernel_level,
                        kernel_level_reason,
                        transform_time: processed.transform_time,
                    },
                    emitted_alpha,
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
    sanitized_metadata: Option<&Arc<crate::metadata::SanitizedMetadata>>,
    has_hidden_color: bool,
    open_duration: Duration,
    decode_duration: Duration,
) -> Result<TargetOutput, ProcessingError> {
    let target_started = Instant::now();
    control.check()?;

    let encoder_threads = 1_usize;
    let inner_transparent = transparent && target.flatten.is_none();
    let target_transparent = target.output_transparent;
    let transform_options = TransformOptions::new(OutputGeometry::Exact {
        width: target.output_size.width,
        height: target.output_size.height,
    })
    .with_output(target.output_settings.clone())
    .with_filter(recipe.filter)
    .with_sharpen(recipe.sharpen)
    .with_flatten(target.flatten)
    .with_extend(target.extend)
    .with_precision(frame.meta.working_precision)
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

    let supports_metadata = backend.is_none_or(EncoderBackend::supports_metadata);
    // Reserve the budgeted `ExtendStream` row BEFORE opening the output sink so
    // tight managed budgets fail closed prior to any encoder-internal scanline
    // allocation (such as `ferrisma-png`'s working scanlines).
    let mut extend_stream = target
        .extend
        .map(|ext| {
            crate::extend::ExtendStream::new(target.target_size, ext, target.output_depth, budget)
        })
        .transpose()?;
    let mut output_sink = open_output_sink(OutputSinkRequest {
        options: &transform_options,
        target_size: target.output_size,
        output_depth: target.output_depth,
        transparent: target_transparent,
        grayscale: target.output_grayscale,
        encoder_threads,
        concurrent_row_producer: false,
        hdr_output: target.hdr_output,
        metadata: sanitized_metadata,
        backend,
        budget,
    })?;
    let enc_backend = encoder_backend_name(target.format, backend);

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
                let row = OutputRow::U8(&slice[start..start + row_samples]);
                if let Some(ext) = extend_stream.as_mut() {
                    let sink_before = sink_time;
                    let ext_started = Instant::now();
                    ext.push_row(y, row, |out_y, out_row| {
                        control.check()?;
                        let row_started = Instant::now();
                        let res = output_sink.write_row(out_y, out_row);
                        sink_time += row_started.elapsed();
                        res
                    })
                    .map_err(|error| output_sink.explain(error))?;
                    let sink_delta = sink_time.saturating_sub(sink_before);
                    quantize_time += ext_started.elapsed().saturating_sub(sink_delta);
                } else {
                    let row_started = Instant::now();
                    output_sink
                        .write_row(y, row)
                        .map_err(|error| output_sink.explain(error))?;
                    sink_time += row_started.elapsed();
                }
            }
        }
        SharedPixels::U16(buf) => {
            let slice = buf.as_slice();
            for y in 0..target.target_size.height {
                control.check()?;
                let row_idx = usize::try_from(y).map_err(|_| Error::GeometryOverflow)?;
                let start = row_idx * row_samples;
                let row = OutputRow::U16(&slice[start..start + row_samples]);
                if let Some(ext) = extend_stream.as_mut() {
                    let sink_before = sink_time;
                    let ext_started = Instant::now();
                    ext.push_row(y, row, |out_y, out_row| {
                        control.check()?;
                        let row_started = Instant::now();
                        let res = output_sink.write_row(out_y, out_row);
                        sink_time += row_started.elapsed();
                        res
                    })
                    .map_err(|error| output_sink.explain(error))?;
                    let sink_delta = sink_time.saturating_sub(sink_before);
                    quantize_time += ext_started.elapsed().saturating_sub(sink_delta);
                } else {
                    let row_started = Instant::now();
                    output_sink
                        .write_row(y, row)
                        .map_err(|error| output_sink.explain(error))?;
                    sink_time += row_started.elapsed();
                }
            }
        }
        SharedPixels::LinearF32(buf) => {
            let (kernels, _, _) = resolve_kernels_and_level(recipe, frame.meta.working_precision)?;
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
                    inner_transparent,
                    &slice[start..start + row_samples],
                    &mut out_row,
                    target.output_depth,
                    output_transfer,
                    &kernels,
                )?;
                quantize_time += q_started.elapsed();
                if let Some(ext) = extend_stream.as_mut() {
                    let sink_before = sink_time;
                    let ext_started = Instant::now();
                    ext.push_row(y, out_row.row(), |out_y, padded_row| {
                        control.check()?;
                        let row_started = Instant::now();
                        let res = output_sink.write_row(out_y, padded_row);
                        sink_time += row_started.elapsed();
                        res
                    })
                    .map_err(|error| output_sink.explain(error))?;
                    let sink_delta = sink_time.saturating_sub(sink_before);
                    quantize_time += ext_started.elapsed().saturating_sub(sink_delta);
                } else {
                    let row_started = Instant::now();
                    output_sink
                        .write_row(y, out_row.row())
                        .map_err(|error| output_sink.explain(error))?;
                    sink_time += row_started.elapsed();
                }
            }
        }
    }
    if let Some(ext) = extend_stream {
        let sink_before = sink_time;
        let ext_started = Instant::now();
        ext.finish(|out_y, out_row| {
            control.check()?;
            let row_started = Instant::now();
            let res = output_sink.write_row(out_y, out_row);
            sink_time += row_started.elapsed();
            res
        })
        .map_err(|error| output_sink.explain(error))?;
        let sink_delta = sink_time.saturating_sub(sink_before);
        quantize_time += ext_started.elapsed().saturating_sub(sink_delta);
    }

    let meta = frame.meta.clone();
    // Release the shared intermediate reference before `finish` so the last
    // consumer returns the intermediate buffer to `MemoryBudget` immediately.
    drop(frame);
    control.check()?;

    let completed = finish_output_sink(
        output_sink,
        FinishSinkParams {
            output: &target.output_settings,
            encoder_backend: enc_backend,
            target_size: target.output_size,
            transparent: target_transparent,
            output_depth: target.output_depth,
            encoder_threads,
            max_output_bytes: recipe.limits.max_output_bytes(),
            control,
        },
    )?;

    let (transform, encode) = attribute_stage_timings(
        meta.transform_time + quantize_time + sink_time,
        sink_time,
        completed.encode_elapsed,
    );
    let (mut discarded, preserved_metadata) = finalize_target_discarded(
        base_discarded,
        target.discard_hdr_metadata,
        input_depth,
        target.output_depth,
        has_hidden_color,
        sanitized_metadata.map(Arc::as_ref),
        supports_metadata,
        completed.metadata_written_override,
    );
    discarded = union_discarded(discarded, target.overlay_discarded);
    discarded.insert_if(
        target.output_depth < target.overlay_max_depth,
        crate::pipeline::Discarded::PrecisionReduced,
    );

    let report = build_linear_processing_report(LinearProcessingReportParams {
        crop: target.crop,
        decoder: &meta.decoder,
        decoder_requests: meta.decoder_requests,
        engine_full_frame_intermediates: 1,
        completed: &completed,
        peak_managed_bytes: budget.snapshot().peak,
        decoder_internal_memory,
        decode_scaling_requested: DecodeScaling::FullResolution,
        decode_scaling_achieved: DecodeScaling::FullResolution,
        color_signal,
        working_precision: meta.working_precision,
        kernel_level: meta.kernel_level,
        kernel_level_reason: meta.kernel_level_reason,
        transform_threads: meta.transform_threads,
        decoder_backend: dec_backend,
        encoder_backend: enc_backend,
        input_depth,
        output_depth: target.output_depth,
        native_yuv_policy: crate::pipeline::NativeYuvPolicy::Disabled,
        hdr_policy: recipe.hdr_policy,
        hdr_tone_mapping,
        hdr_output: target.hdr_output,
        metadata_policy: recipe.metadata_policy,
        preserved_metadata,
        sharpen: recipe.sharpen,
        flatten: target.flatten,
        composite_layers: target.composite_layers,
        overlay_decoder_requests: target.overlay_decoder_requests,
        overlay_buffer_bytes: target.overlay_buffer_bytes,
        extend: target.extend,
        discarded,
        timings: StageTimings {
            open: open_duration,
            decode: decode_duration,
            transform,
            encode,
            total: target_started.elapsed(),
        },
    });

    Ok(TargetOutput {
        variant_index: target.variant_index,
        format: target.format,
        width: target.output_size.width,
        height: target.output_size.height,
        density: target.density,
        crop: public_rect(target.crop),
        focus_used: target.focus_used,
        bytes: completed.image.bytes,
        report,
    })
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
    DirectGroupSerial {
        group_idx: usize,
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
    overlays: Option<&Arc<DecodedOverlayCache>>,
    budget: &MemoryBudget,
    control: &ProcessingControl<'_>,
    color_signal: ColorSignal,
    hdr_tone_mapping: Option<HdrToneMappingReport>,
    dec_backend: &'static str,
    decoder_internal_memory: CodecMemoryEstimate,
    base_discarded: DiscardedSet,
    sanitized_metadata: Option<&Arc<crate::metadata::SanitizedMetadata>>,
    hidden_color: &AtomicBool,
    target_hidden_color: &[bool],
    open_duration: Duration,
    decode_duration: Duration,
    workers: usize,
    engine_threads: usize,
) -> Result<(Vec<TargetOutput>, Arc<SharedIntermediateTracker>), ProcessingError> {
    let groups = build_geometry_groups(planned, &cached, recipe);
    let actual_alpha = transparent && cached.has_non_opaque_alpha();
    let tracker = Arc::new(SharedIntermediateTracker::new());
    let workers = effective_dag_workers(
        &groups,
        planned,
        transparent,
        recipe,
        &cached,
        budget.available(),
        workers,
    )?;

    if workers <= 1 {
        // Order groups smallest-memory-first so the heaviest extended target
        // group resizes last, releasing `CachedRegion` immediately before the
        // largest encoder frame reservations run.
        let mut order: Vec<usize> = (0..groups.len()).collect();
        order.sort_by_key(|&idx| {
            (
                group_schedule_weight(&groups[idx], planned, transparent, actual_alpha),
                idx,
            )
        });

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
                        overlays.cloned(),
                        budget,
                        control,
                        color_signal,
                        hdr_tone_mapping,
                        dec_backend,
                        decoder_internal_memory,
                        base_discarded,
                        sanitized_metadata,
                        hidden_color,
                        Some(target_hidden_color[target_idx]),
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
                            1,
                            size,
                            transparent,
                            recipe,
                            overlays.map(Arc::as_ref),
                            budget,
                            control,
                            &tracker,
                            1,
                        )?
                    };
                    match outcome {
                        MaterializeOutcome::Materialized(frame) => {
                            let emitted_alpha = frame.emitted_alpha;
                            if is_last_group {
                                // Every resize is finished: free `CachedRegion`
                                // before encoding the largest group's targets.
                                cached_opt = None;
                            }
                            let ordered_targets = ordered_sequential_consumers(
                                group,
                                planned,
                                transparent,
                                emitted_alpha,
                            )?;
                            let count = ordered_targets.len();
                            let mut frame_opt = Some(frame);
                            for (consumer_pos, target_idx) in
                                ordered_targets.into_iter().enumerate()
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
                                    sanitized_metadata,
                                    target_hidden_color[target_idx],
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
                                    overlays.cloned(),
                                    budget,
                                    control,
                                    color_signal,
                                    hdr_tone_mapping,
                                    dec_backend,
                                    decoder_internal_memory,
                                    base_discarded,
                                    sanitized_metadata,
                                    hidden_color,
                                    Some(target_hidden_color[target_idx]),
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
    order.sort_by_key(|&idx| {
        let (peak, ext_px, inner_px) =
            group_schedule_weight(&groups[idx], planned, transparent, actual_alpha);
        (
            std::cmp::Reverse(peak),
            std::cmp::Reverse(ext_px),
            std::cmp::Reverse(inner_px),
            idx,
        )
    });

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
                            let freed_source_after_resize = if groups.len() == 1 {
                                cached.buffer_bytes()
                            } else {
                                0
                            };
                            let max_concurrent_consumers =
                                workers.min(group.target_indices.len()).max(1);
                            let result = contain_panic(|| {
                                materialize_shared_frame(
                                    group,
                                    planned,
                                    &cached,
                                    freed_source_after_resize,
                                    max_concurrent_consumers,
                                    size,
                                    transparent,
                                    recipe,
                                    overlays.map(Arc::as_ref),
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
                                        // Order consumers lightest-first when pushing onto the
                                        // front so the heaviest format (AVIF > JXL > WebP) pops
                                        // first while all consumers run ahead of pending resizes.
                                        let mut ordered: Vec<(usize, usize)> = group
                                            .target_indices
                                            .iter()
                                            .copied()
                                            .enumerate()
                                            .collect();
                                        ordered.sort_by_key(|&(pos, target_idx)| {
                                            let weight: u8 = match planned[target_idx].format {
                                                OutputFormat::WebP
                                                | OutputFormat::Png
                                                | OutputFormat::Jpeg => 1,
                                                OutputFormat::JpegXl => 2,
                                                OutputFormat::Avif => 3,
                                            };
                                            (weight, std::cmp::Reverse(pos))
                                        });
                                        for (i, (pos, target_idx)) in
                                            ordered.into_iter().enumerate()
                                        {
                                            let consumer_frame = if i + 1 == count {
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
                                        // Materialization declined due to tight budget; serialize
                                        // this group's direct encodes so concurrent sinks cannot
                                        // race for the remaining managed headroom.
                                        state.queue.push_front(DagTask::DirectGroupSerial {
                                            group_idx,
                                            cached,
                                        });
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
                                    sanitized_metadata,
                                    target_hidden_color[target_idx],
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
                                    overlays.cloned(),
                                    budget,
                                    control,
                                    color_signal,
                                    hdr_tone_mapping,
                                    dec_backend,
                                    decoder_internal_memory,
                                    base_discarded,
                                    sanitized_metadata,
                                    hidden_color,
                                    Some(target_hidden_color[target_idx]),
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
                        DagTask::DirectGroupSerial { group_idx, cached } => {
                            let group = &groups[group_idx];
                            let result = contain_panic(|| {
                                for &target_idx in &group.target_indices {
                                    control.check()?;
                                    let target = &planned[target_idx];
                                    let mut view = CachedRegionView::new(&cached);
                                    let output = execute_single_target(
                                        target,
                                        &mut view,
                                        size,
                                        transparent,
                                        input_depth,
                                        recipe,
                                        overlays.cloned(),
                                        budget,
                                        control,
                                        color_signal,
                                        hdr_tone_mapping,
                                        dec_backend,
                                        decoder_internal_memory,
                                        base_discarded,
                                        sanitized_metadata,
                                        hidden_color,
                                        Some(target_hidden_color[target_idx]),
                                        open_duration,
                                        1,
                                        Some(decode_duration),
                                    )?;
                                    tracker.resize_executions.fetch_add(1, Ordering::Relaxed);
                                    if let Ok(mut slot) = slots[target_idx].lock() {
                                        *slot = Some(output);
                                    }
                                }
                                Ok(())
                            });
                            drop(cached);
                            match result {
                                Ok(()) => {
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
    _transparent: bool,
    input_depth: u8,
    recipe: &Recipe,
    overlays: Option<Arc<DecodedOverlayCache>>,
    budget: &MemoryBudget,
    control: &ProcessingControl<'_>,
    color_signal: ColorSignal,
    hdr_tone_mapping: Option<HdrToneMappingReport>,
    dec_backend: &'static str,
    decoder_internal_memory: CodecMemoryEstimate,
    base_discarded: DiscardedSet,
    sanitized_metadata: Option<&Arc<crate::metadata::SanitizedMetadata>>,
    hidden_color: &AtomicBool,
    hidden_color_override: Option<bool>,
    open_duration: Duration,
    transform_threads: usize,
    shared_decode_duration: Option<Duration>,
) -> Result<TargetOutput, ProcessingError> {
    let target_started = Instant::now();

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
    let effective_precision = crate::sharpen::effective_working_precision(
        recipe.precision,
        target.output_depth,
        Size {
            width: target.crop.width,
            height: target.crop.height,
        },
        target.target_size,
        recipe.filter,
        recipe.sharpen,
        target.composite_layers > 0,
        target.flatten,
        crate::sharpen::source_may_have_extended_linear(source.info()),
    );
    let transform_threads = match effective_precision {
        WorkingPrecision::F64Reference => 1,
        WorkingPrecision::F32 => transform_threads,
    };
    let target_transparent = target.output_transparent;
    let transform_options = TransformOptions::new(OutputGeometry::Exact {
        width: target.output_size.width,
        height: target.output_size.height,
    })
    .with_output(target.output_settings.clone())
    .with_filter(recipe.filter)
    .with_sharpen(recipe.sharpen)
    .with_flatten(target.flatten)
    .with_extend(target.extend)
    .with_precision(effective_precision)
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
            recipe.sharpen.is_some(),
            target.composite_layers > 0,
            target.flatten.is_some(),
            effective_precision == WorkingPrecision::F32,
            source.has_transposing_orientation(),
            transform_threads,
        )?
    } else {
        false
    };

    let supports_metadata = backend.is_none_or(EncoderBackend::supports_metadata);
    // Reserve the budgeted `ExtendStream` row BEFORE opening the output sink so
    // tight managed budgets fail closed prior to any encoder-internal scanline
    // allocation (such as `ferrisma-png`'s working scanlines).
    let mut extend_stream = target
        .extend
        .map(|ext| {
            crate::extend::ExtendStream::new(target.target_size, ext, target.output_depth, budget)
        })
        .transpose()?;
    let mut output_sink = open_output_sink(OutputSinkRequest {
        options: &transform_options,
        target_size: target.output_size,
        output_depth: target.output_depth,
        transparent: target_transparent,
        grayscale: target.output_grayscale,
        encoder_threads,
        concurrent_row_producer,
        hdr_output: target.hdr_output,
        metadata: sanitized_metadata,
        backend,
        budget,
    })?;

    let enc_backend = encoder_backend_name(target.format, backend);

    let (kernels, kernel_level, kernel_level_reason) =
        resolve_kernels_and_level(recipe, effective_precision)?;

    let output_transfer = target.hdr_output.map_or(
        crate::hdr::OutputTransfer::Srgb,
        crate::hdr::HdrOutputSignal::output_transfer,
    );
    let effective_layers = if target.composite_layers > 0 {
        effective_layers_for_variant(recipe, target.variant_index)
    } else {
        Vec::new()
    };
    let composite_f32 =
        if !effective_layers.is_empty() && effective_precision == WorkingPrecision::F32 {
            overlays
                .as_deref()
                .ok_or_else(|| {
                    ProcessingError::new(
                        ProcessingErrorKind::Internal,
                        "composite overlay cache missing",
                    )
                })?
                .plan_f32(target.target_size, &effective_layers)?
        } else {
            None
        };
    let composite_f64 =
        if !effective_layers.is_empty() && effective_precision == WorkingPrecision::F64Reference {
            overlays
                .as_deref()
                .ok_or_else(|| {
                    ProcessingError::new(
                        ProcessingErrorKind::Internal,
                        "composite overlay cache missing",
                    )
                })?
                .plan_f64(target.target_size, &effective_layers)?
        } else {
            None
        };
    drop(overlays);
    let mut sink_time = Duration::ZERO;
    let processed = match effective_precision {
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
            recipe.sharpen,
            composite_f32,
            target.flatten,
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
            source,
            request_rect,
            budget,
            target.output_depth,
            output_transfer,
            recipe.sharpen,
            composite_f64.as_ref(),
            target.flatten,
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
            output: &target.output_settings,
            encoder_backend: enc_backend,
            target_size: target.output_size,
            transparent: target_transparent,
            output_depth: target.output_depth,
            encoder_threads,
            max_output_bytes: recipe.limits.max_output_bytes(),
            control,
        },
    )?;

    let (transform, encode) = attribute_stage_timings(
        processed.transform_time + extend_finish_time,
        sink_time,
        completed.encode_elapsed,
    );
    let (mut discarded, preserved_metadata) = finalize_target_discarded(
        base_discarded,
        target.discard_hdr_metadata,
        input_depth,
        target.output_depth,
        hidden_color_override.unwrap_or_else(|| hidden_color.load(Ordering::Relaxed)),
        sanitized_metadata.map(Arc::as_ref),
        supports_metadata,
        completed.metadata_written_override,
    );
    discarded = union_discarded(discarded, target.overlay_discarded);
    discarded.insert_if(
        target.output_depth < target.overlay_max_depth,
        crate::pipeline::Discarded::PrecisionReduced,
    );

    let report = build_linear_processing_report(LinearProcessingReportParams {
        crop: target.crop,
        decoder: &processed.decoder,
        decoder_requests: processed.decoder_requests,
        engine_full_frame_intermediates: processed.explicit_full_frame_intermediates,
        completed: &completed,
        peak_managed_bytes: budget.snapshot().peak,
        decoder_internal_memory,
        decode_scaling_requested: DecodeScaling::FullResolution,
        decode_scaling_achieved: DecodeScaling::FullResolution,
        color_signal,
        working_precision: effective_precision,
        kernel_level,
        kernel_level_reason,
        transform_threads: processed.transform_threads,
        decoder_backend: dec_backend,
        encoder_backend: enc_backend,
        input_depth,
        output_depth: target.output_depth,
        native_yuv_policy: crate::pipeline::NativeYuvPolicy::Disabled,
        hdr_policy: recipe.hdr_policy,
        hdr_tone_mapping,
        hdr_output: target.hdr_output,
        metadata_policy: recipe.metadata_policy,
        preserved_metadata,
        sharpen: recipe.sharpen,
        flatten: target.flatten,
        composite_layers: target.composite_layers,
        overlay_decoder_requests: target.overlay_decoder_requests,
        overlay_buffer_bytes: target.overlay_buffer_bytes,
        extend: target.extend,
        discarded,
        timings: StageTimings {
            open: open_duration,
            decode: shared_decode_duration.unwrap_or(processed.source_time),
            transform,
            encode,
            total: target_started.elapsed(),
        },
    });

    Ok(TargetOutput {
        variant_index: target.variant_index,
        format: target.format,
        width: target.output_size.width,
        height: target.output_size.height,
        density: target.density,
        crop: public_rect(target.crop),
        focus_used: target.focus_used,
        bytes: completed.image.bytes,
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

/// The rows that the one decode of a recipe stores.
#[derive(Clone, Copy)]
struct CacheRows {
    /// `F64Reference` keeps a source conversion out of the executors.
    precision: WorkingPrecision,
    /// Ask for linear rows, because some target reads them. Targets that do
    /// not get them encoded from a view.
    linear: bool,
}

impl CacheRows {
    /// Each target reads what its own transcode would: linear rows exactly
    /// where the `f32` executor resamples to a depth that admits them.
    fn plan(planned: &[PlannedTarget], recipe: &Recipe, info: &DecoderInfo) -> Self {
        let mut rows = Self {
            precision: recipe.precision,
            linear: false,
        };
        for target in planned {
            let crop = Size {
                width: target.crop.width,
                height: target.crop.height,
            };
            let precision = crate::sharpen::effective_working_precision(
                recipe.precision,
                target.output_depth,
                crop,
                target.target_size,
                recipe.filter,
                recipe.sharpen,
                target.composite_layers > 0,
                target.flatten,
                crate::sharpen::source_may_have_extended_linear(info),
            );
            let is_identity = crop == target.target_size
                && recipe.sharpen.is_none()
                && target.composite_layers == 0
                && target.flatten.is_none();
            match precision {
                WorkingPrecision::F64Reference => rows.precision = precision,
                WorkingPrecision::F32 => {
                    rows.linear |= !is_identity
                        && reads_linear_rows(target.output_depth, info.layout.has_alpha());
                }
            }
        }
        rows
    }
}

struct CachedRegion {
    info: DecoderInfo,
    region: Rect,
    channels: usize,
    row_stride: usize,
    pixels: CachedPixels,
    deferred: Option<Arc<dyn RowConversion>>,
    /// The rows are linear sRGB although `info` says sRGB; the step that
    /// encodes them for targets that need encoded rows (deep, 1:1 and `f64`
    /// ones), so that each target reads the rows a transcode would.
    linear: Option<EncodeSrgbRow>,
    decode_report: DecodeReport,
    has_non_opaque_alpha: bool,
}

impl CachedRegion {
    fn buffer_bytes(&self) -> usize {
        match &self.pixels {
            CachedPixels::U8(buf) => buf.as_slice().len(),
            CachedPixels::F32(buf) => std::mem::size_of_val(buf.as_slice()),
        }
    }

    /// The row a view needs to encode linear rows for one target.
    fn encoded_row_bytes(&self) -> usize {
        self.linear.map_or(0, |_| {
            self.row_stride.saturating_mul(std::mem::size_of::<f32>())
        })
    }

    /// Whether an `f32` resize to `depth` reads the cache's linear rows.
    fn serves_linear(&self, depth: u8) -> bool {
        self.linear.is_some() && reads_linear_rows(depth, self.info.layout.has_alpha())
    }

    fn supports_identity_bypass(&self) -> bool {
        self.deferred.is_none()
            && self.info.semantics().color == crate::color::ColorEncoding::Cicp([1, 13, 0, 1])
    }

    fn may_have_extended_linear(&self) -> bool {
        crate::sharpen::source_may_have_extended_linear(&self.info)
    }

    fn has_non_opaque_alpha(&self) -> bool {
        self.has_non_opaque_alpha
    }

    fn decode_once(
        source: &mut dyn DecodeSource,
        region: Rect,
        rows: CacheRows,
        budget: &MemoryBudget,
        control: ProcessingControl<'_>,
        #[cfg(test)] on_row: Option<(usize, &BatchRowHook)>,
    ) -> Result<Self, Error> {
        control.check()?;
        let info = source.info().clone();
        let deferred = match rows.precision {
            WorkingPrecision::F32 => source.defer_conversion(),
            WorkingPrecision::F64Reference => None,
        };
        let linear = if rows.linear
            && deferred.is_none()
            && info.semantics().color == ColorEncoding::Cicp([1, 13, 0, 1])
        {
            source.emit_linear_srgb()?
        } else {
            None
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
        let mut has_non_opaque_alpha = info.layout.has_alpha() && channels != 4;
        let decode_report = source.read_region(region, budget, &mut |y, row| {
            control.check()?;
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
                    if !has_non_opaque_alpha
                        && channels == 4
                        && src.as_chunks::<4>().0.iter().any(|px| px[3] != 255)
                    {
                        has_non_opaque_alpha = true;
                    }
                    buf.as_mut_slice()[start..end].copy_from_slice(src);
                }
                (CachedPixels::F32(buf), DecodedRow::F32(src)) => {
                    if src.len() != row_stride {
                        return Err(Error::IncompleteDecoderOutput);
                    }
                    if !has_non_opaque_alpha
                        && channels == 4
                        && src
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .any(|px| px[3].to_bits() != 1.0_f32.to_bits())
                    {
                        has_non_opaque_alpha = true;
                    }
                    buf.as_mut_slice()[start..end].copy_from_slice(src);
                }
                _ => return Err(Error::PixelFormatMismatch),
            }
            #[cfg(test)]
            if let Some((item_idx, hook)) = on_row {
                hook(item_idx, y);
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
            linear,
            decode_report,
            has_non_opaque_alpha,
        })
    }
}

struct CachedRegionView<'a> {
    cached: &'a CachedRegion,
    /// The encoding step to apply before a row leaves the cache.
    encode: Option<EncodeSrgbRow>,
}

impl<'a> CachedRegionView<'a> {
    fn new(cached: &'a CachedRegion) -> Self {
        Self {
            cached,
            encode: cached.linear,
        }
    }
}

impl DecodeSource for CachedRegionView<'_> {
    fn info(&self) -> &DecoderInfo {
        &self.cached.info
    }

    fn defer_conversion(&mut self) -> Option<Arc<dyn RowConversion>> {
        self.cached.deferred.clone()
    }

    fn emit_linear_srgb(&mut self) -> Result<Option<EncodeSrgbRow>, Error> {
        self.encode = None;
        Ok(self.cached.linear)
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

        let mut encoded = match self.encode {
            Some(_) => budget.allocate_typed::<f32>(col_len)?,
            None => budget.allocate_empty::<f32>(),
        };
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
                    let mut row = &buf.as_slice()[start..end];
                    if let Some(encode) = self.encode {
                        encoded.as_mut_slice().copy_from_slice(row);
                        encode(encoded.as_mut_slice(), self.cached.channels);
                        row = encoded.as_slice();
                    }
                    sink(decoder_y, DecodedRow::F32(row))?;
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

    struct CancelOnLastStoredRowSource {
        info: crate::decoder::DecoderInfo,
        token: crate::cancellation::CancellationToken,
    }

    impl crate::decoder::DecodeSource for CancelOnLastStoredRowSource {
        fn info(&self) -> &crate::decoder::DecoderInfo {
            &self.info
        }

        fn read_region(
            &mut self,
            region: Rect,
            _budget: &MemoryBudget,
            sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
        ) -> Result<DecodeReport, Error> {
            let row = vec![128_u8; region.width as usize * 3];
            for y in region.y..region.bottom() {
                sink(y, DecodedRow::U8(&row))?;
                if y + 1 == region.bottom() {
                    // Cancel immediately after the last stored row is accepted,
                    // right before `OrientedSource` gathers display rows.
                    self.token.cancel();
                }
            }
            Ok(DecodeReport {
                requested: region,
                access: crate::decoder::DecodeAccess::FullFrameFallback,
                rows: u64::from(region.height),
                output_sample_bytes: 0,
                known_full_frame_buffers: 0,
                peak_engine_managed_bytes: 0,
                opaque_codec_memory_unbounded: false,
                engine_buffer_bytes: 0,
                engine_copied_bytes: 0,
                work: crate::decoder::CodecWork::region_at_least(region),
            })
        }
    }

    /// The cache holds linear rows only if some target reads them.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn the_cache_asks_for_linear_rows_only_where_a_target_reads_them() {
        use crate::color::AlphaMode;
        use crate::decoder::{ChannelLayout, DecodeAccess};
        use WorkingPrecision::{F32, F64Reference};

        let source = Size::new(64, 48).unwrap();
        let (same, half) = (source, Size::new(32, 24).unwrap());
        let target = |target_size: Size, output_depth: u8| PlannedTarget {
            variant_index: 0,
            crop: Rect::new(0, 0, source.width, source.height).unwrap(),
            focus_used: ResolvedFocus::Center,
            target_size,
            output_size: target_size,
            extend: None,
            density: 1,
            format: OutputFormat::WebP,
            output_settings: OutputSettings::default_for(OutputFormat::WebP),
            output_depth,
            hdr_output: None,
            discard_hdr_metadata: false,
            composite_group_id: 0,
            composite_layers: 0,
            overlay_discarded: DiscardedSet::default(),
            overlay_max_depth: 0,
            overlay_decoder_requests: 0,
            overlay_buffer_bytes: 0,
            flatten: None,
            output_transparent: false,
            output_grayscale: false,
        };
        let composited = |mut target: PlannedTarget| {
            target.composite_layers = 1;
            target
        };
        let plain = Recipe::new();
        let sharp = Recipe::new().with_sharpen(Some(crate::sharpen::SharpenOptions::default()));
        let reference = Recipe::new().with_precision(F64Reference);
        for (name, recipe, alpha, targets, precision, linear) in [
            ("identity", &plain, false, vec![target(same, 8)], F32, false),
            ("16-bit", &plain, false, vec![target(half, 16)], F32, false),
            ("8-bit", &plain, false, vec![target(half, 8)], F32, true),
            ("12-bit", &plain, false, vec![target(half, 12)], F32, true),
            (
                "8-bit alpha",
                &plain,
                true,
                vec![target(half, 8)],
                F32,
                false,
            ),
            (
                "deep alpha",
                &plain,
                true,
                vec![target(half, 10)],
                F32,
                false,
            ),
            (
                "resize next to identity and 16-bit",
                &plain,
                false,
                vec![target(same, 8), target(half, 16), target(half, 8)],
                F32,
                true,
            ),
            (
                "sharpened 8-bit next to sharpened deep",
                &sharp,
                false,
                vec![target(half, 10), target(half, 8)],
                F64Reference,
                true,
            ),
            (
                "sharpened deep only",
                &sharp,
                false,
                vec![target(half, 10)],
                F64Reference,
                false,
            ),
            (
                "deep composite next to an 8-bit resize",
                &plain,
                false,
                vec![composited(target(half, 12)), target(half, 8)],
                F64Reference,
                true,
            ),
            (
                "reference recipe",
                &reference,
                false,
                vec![target(half, 8)],
                F64Reference,
                false,
            ),
        ] {
            let info = DecoderInfo {
                depth: 16,
                size: source,
                layout: if alpha {
                    ChannelLayout::Rgba
                } else {
                    ChannelLayout::Rgb
                },
                sample: SampleType::F32,
                access: DecodeAccess::FullFrameFallback,
                alpha: if alpha {
                    AlphaMode::Straight
                } else {
                    AlphaMode::Opaque
                },
                rendered_icc: None,
                rendered_cicp: Some([1, 13, 0, 1]),
            };
            let rows = CacheRows::plan(&targets, recipe, &info);
            assert_eq!((rows.precision, rows.linear), (precision, linear), "{name}");
        }
    }

    #[test]
    fn cached_region_aborts_mid_orientation_gather_after_cancellation() {
        use std::sync::Arc;
        use std::sync::atomic::AtomicUsize;

        use crate::cancellation::CancellationToken;
        use crate::color::AlphaMode;
        use crate::decoder::{ChannelLayout, DecodeAccess, DecodeSource, DecoderInfo};
        use crate::orientation::{Orientation, OrientedSource};
        use crate::pipeline::Rotation;

        // Stored 256×16 rotated 90° CW -> display 16×256 (8 blocks of 32 rows).
        // With `threads == 2`, `emit_parallel` pre-submits at most `threads + 1 = 3`
        // blocks before waiting on block 0's row delivery; aborting on row 0
        // guarantees blocks 3..8 are never submitted (`gathered_blocks <= 3 < 8`).
        let stored_size = Size::new(256, 16).unwrap();
        let display_rect = Rect::new(0, 0, 16, 256).unwrap();
        let info = DecoderInfo {
            depth: 8,
            size: stored_size,
            layout: ChannelLayout::Rgb,
            sample: SampleType::U8,
            access: DecodeAccess::FullFrameFallback,
            alpha: AlphaMode::Opaque,
            rendered_icc: None,
            rendered_cicp: Some([1, 13, 0, 1]),
        };

        for (threads, wrap_outer) in [(1_usize, true), (2_usize, true), (2_usize, false)] {
            let token = CancellationToken::new();
            let control = ProcessingControl {
                token: Some(&token),
                deadline: None,
            };
            let raw = CancelOnLastStoredRowSource {
                info: info.clone(),
                token: token.clone(),
            };
            let gathered_blocks = Arc::new(AtomicUsize::new(0));
            let gathered_clone = gathered_blocks.clone();
            let oriented = OrientedSource::new_with_orientation(
                control.wrap_source(Box::new(raw)),
                Orientation::from_rotation(Rotation::Deg90),
            )
            .unwrap()
            .with_threads(threads)
            .with_gather_block_hook(Arc::new(move |_| {
                gathered_clone.fetch_add(1, Ordering::Relaxed);
            }));
            let mut source: Box<dyn DecodeSource> = if wrap_outer {
                control.wrap_source(Box::new(oriented))
            } else {
                Box::new(oriented)
            };
            let budget = MemoryBudget::new(4 * 1024 * 1024);
            let err = CachedRegion::decode_once(
                &mut *source,
                display_rect,
                CacheRows {
                    precision: WorkingPrecision::F32,
                    linear: true,
                },
                &budget,
                control,
                None,
            )
            .err()
            .expect("mid-gather cancellation must abort CachedRegion::decode_once");
            assert_eq!(err, Error::CallerCancelled);
            assert_eq!(
                budget.snapshot().live,
                0,
                "aborted orientation gather must release all managed buffers (threads={threads}, wrap_outer={wrap_outer})"
            );
            assert!(
                gathered_blocks.load(Ordering::Relaxed) <= 3,
                "expected mid-gather abort before remaining blocks were submitted (got {} of 8)",
                gathered_blocks.load(Ordering::Relaxed)
            );
        }
    }

    #[cfg(all(feature = "jpeg-read", feature = "webp-write"))]
    #[test]
    fn two_worker_rotated_batch_aborts_in_flight_gather_and_isolates_uncancelled() {
        use std::sync::Arc;
        use std::sync::atomic::AtomicUsize;

        use crate::cancellation::CancellationToken;
        use crate::pipeline::{InputProfilePolicy, OutputFormat, Rotation};
        use crate::recipe::{Crop as RecipeCrop, Recipe, RecipeBatchItem, Source};

        // 24×16 JPEG rotated Deg90 -> 16×24 display rows (24 gathered rows per item).
        let jpeg = include_bytes!("../../tests/fixtures/orientation/jpeg-1.jpg");
        let token = CancellationToken::new();
        let cancel_recipe = Recipe::new()
            .with_rotation(Rotation::Deg90)
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
            .with_cancellation_token(Some(token.clone()))
            .variant(RecipeCrop::full())
            .widths([8, 16])
            .formats([OutputFormat::WebP]);
        let ok_recipe = Recipe::new()
            .with_rotation(Rotation::Deg90)
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
            .variant(RecipeCrop::full())
            .widths([8, 16])
            .formats([OutputFormat::WebP]);
        let items = [
            RecipeBatchItem::new(Source::bytes(jpeg, ImageFormat::Jpeg), &cancel_recipe),
            RecipeBatchItem::new(Source::bytes(jpeg, ImageFormat::Jpeg), &cancel_recipe),
            RecipeBatchItem::new(Source::bytes(jpeg, ImageFormat::Jpeg), &ok_recipe),
        ];
        let rows_item0 = Arc::new(AtomicUsize::new(0));
        let rows_item0_hook = rows_item0.clone();
        let token_hook = token.clone();
        let hook = move |item_idx: usize, y: u32| {
            if item_idx == 0 {
                rows_item0_hook.fetch_add(1, Ordering::Relaxed);
                if y == 0 {
                    token_hook.cancel();
                }
            }
        };
        let results = run_recipe_batch_inner(2, None, &items, Some(&hook));
        assert_eq!(results.len(), 3);
        assert_eq!(
            results[0]
                .as_ref()
                .expect_err("item 0 must abort mid-gather")
                .kind(),
            ProcessingErrorKind::Cancelled
        );
        assert_eq!(
            rows_item0.load(Ordering::Relaxed),
            1,
            "item 0 must stop right after row 0 instead of completing all 24 gathered rows"
        );
        assert_eq!(
            results[1]
                .as_ref()
                .expect_err("item 1 sharing token must fail Cancelled")
                .kind(),
            ProcessingErrorKind::Cancelled
        );
        let ok_out = results[2]
            .as_ref()
            .expect("uncancelled item 2 must still succeed");
        assert_eq!(ok_out.targets.len(), 2);
        assert_eq!((ok_out.targets[0].width, ok_out.targets[0].height), (8, 12));
        assert_eq!(
            (ok_out.targets[1].width, ok_out.targets[1].height),
            (16, 24)
        );
    }

    #[cfg(all(feature = "jpeg-read", feature = "webp-write"))]
    #[test]
    fn four_worker_rotated_batch_aborts_concurrent_in_flight_workers_at_barrier() {
        use std::sync::atomic::AtomicUsize;
        use std::sync::{Arc, Barrier};

        use crate::cancellation::CancellationToken;
        use crate::pipeline::{InputProfilePolicy, OutputFormat, Rotation};
        use crate::recipe::{Crop as RecipeCrop, Recipe, RecipeBatchItem, Source};

        // Four-worker batch (`max_active_decodes == 2`) with a Barrier
        // synchronizing two concurrently active decode workers on row 0 before
        // signalling cancellation: BOTH in-flight workers must abort mid-gather.
        let jpeg = include_bytes!("../../tests/fixtures/orientation/jpeg-1.jpg");
        let token = CancellationToken::new();
        let recipe = Recipe::new()
            .with_rotation(Rotation::Deg90)
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
            .with_cancellation_token(Some(token.clone()))
            .variant(RecipeCrop::full())
            .widths([8, 16])
            .formats([OutputFormat::WebP]);
        let items = [
            RecipeBatchItem::new(Source::bytes(jpeg, ImageFormat::Jpeg), &recipe),
            RecipeBatchItem::new(Source::bytes(jpeg, ImageFormat::Jpeg), &recipe),
        ];
        let barrier = Arc::new(Barrier::new(2));
        let concurrent_rows = Arc::new(AtomicUsize::new(0));
        let barrier_hook = barrier.clone();
        let concurrent_rows_hook = concurrent_rows.clone();
        let token_hook = token.clone();
        let hook = move |_item_idx: usize, y: u32| {
            concurrent_rows_hook.fetch_add(1, Ordering::Relaxed);
            if y == 0 {
                if barrier_hook.wait().is_leader() {
                    token_hook.cancel();
                }
                // Second barrier guarantees both active workers observe
                // `cancel()` before either proceeds to row 1.
                barrier_hook.wait();
            }
        };
        let results = run_recipe_batch_inner(4, None, &items, Some(&hook));
        assert_eq!(results.len(), 2);
        for (idx, res) in results.iter().enumerate() {
            assert_eq!(
                res.as_ref()
                    .expect_err("concurrent in-flight worker must abort mid-gather")
                    .kind(),
                ProcessingErrorKind::Cancelled,
                "item {idx} did not abort with Cancelled"
            );
        }
        assert_eq!(
            concurrent_rows.load(Ordering::Relaxed),
            2,
            "each of the 2 concurrently active workers must stop after row 0"
        );
    }
}
