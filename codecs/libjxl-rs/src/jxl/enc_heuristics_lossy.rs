// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! LossyFrameHeuristics and FindBestDequantMatrices from
//! lib/jxl/enc_heuristics.cc. They live beside `enc_heuristics.rs`
//! (FindBestBlockEntropyModel) so that the decoder-in-the-loop units of the
//! same source file (ComputeARHeuristics, ReconstructImage) can be translated
//! there independently.
//!
//! Reached branches: FindSplines returns no splines at the pinned revision,
//! so InitializeDrawCache and SubtractFrom draw nothing. FindBestPatchDictionary
//! runs FindTextLikePatches, packs patches into a reference frame via
//! RoundtripPatchFrame, and subtracts them via PatchDictionaryEncoder::SubtractFrom;
//! dot detection (`dots` at distances from kMinButteraugliForDots) remains an
//! admission result (step 7). FindBestQuantizer has no
//! effect at kSquirrel and faster without `max_error_mode` (it optimizes only
//! with a linear image at kKitten and slower); `max_error_mode` and the
//! kKitten branch are admission results. The tile loop runs through
//! RunOnPool: one thread and tiles in index order without a runner. Under a
//! runner its tiles run concurrently on the runner's threads, each with its
//! thread's own scratch memory and working copies of the images it writes
//! ([`TileShared`]; port ADR 0003, "Concurrent encoder tasks").
//!
//! Contraction: the front-end fmuladd sites of enc_heuristics.cc are in
//! FindBestBlockEntropyModel's caller-independent code and the unported
//! downsampling and AR units; this file's arithmetic (`0.39 / distance`,
//! `0.79 / distance`, `1 / (q + 0.001)`, `distance * 0.62`) has none.

use super::ac_strategy::AcStrategyImage;
use super::base::data_parallel::{
    ExclusiveSection, ThreadPool, run_on_pool_exclusive, run_on_pool_shared,
};
use super::base::override_option::apply_override;
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode};
use super::chroma_from_luma::{COLOR_TILE_DIM_IN_BLOCKS, ColorCorrelationMap};
use super::cms_interface::JxlCmsInterface;
use super::common::SpeedTier;
use super::enc_ac_strategy::{AcStrategyHeuristics, AcsConfigScalars, AcsPlanes};
use super::enc_adaptive_quantization::{
    find_best_quantizer, initial_quant_dc, initial_quant_field,
};
use super::enc_aux_out::AuxOut;
use super::enc_cache::PassesEncoderState;
use super::enc_chroma_from_luma::{CfLHeuristics, compute_tile, init_dc_storage};
use super::enc_frame_vardct::FrameResult;
use super::enc_gaborish::gaborish_inverse;
use super::enc_heuristics::find_best_block_entropy_model;
use super::enc_modular::ModularFrameEncoder;
use super::enc_params::{CompressParams, ENC_TILE_DIM_IN_BLOCKS};
use super::enc_patch_dictionary::{PatchDictionaryEncoder, find_best_patch_dictionary};
use super::enc_quant_weights::{dequant_matrices_set_custom, dequant_matrices_set_custom_dc_in};
use super::enc_splines::find_splines;
use super::frame_dimensions::BLOCK_DIM;
use super::frame_header::FrameHeader;
use super::image::{Image3F, ImageF, ImageI, Plane, Sample};
use super::image_ops::{fill_image, fill_plane};
use super::memory_manager_internal::{AlignedMemory, MemoryManagerPtr};
use super::quant_weights::{
    DctQuantWeightParams, DequantMatrices, NUM_QUANT_TABLES, QuantEncoding,
};
use super::quantizer::Quantizer;
use std::sync::{Mutex, OnceLock, PoisonError};

/// `FindBestDequantMatrices` from `lib/jxl/enc_heuristics.cc`.
fn find_best_dequant_matrices(
    cparams: &CompressParams<'_>,
    modular_frame_encoder: &mut ModularFrameEncoder<'_>,
    dequant_matrices: &mut DequantMatrices,
) -> FrameResult {
    *dequant_matrices = DequantMatrices::default();
    if cparams.max_error_mode || cparams.disable_perceptual_optimizations {
        const MSE_WEIGHTS: [f32; 3] = [0.001, 0.001, 0.001];
        let wp = if cparams.disable_perceptual_optimizations {
            MSE_WEIGHTS
        } else {
            cparams.max_error
        };
        let weights = [[1.0f32 / wp[0]], [1.0f32 / wp[1]], [1.0f32 / wp[2]]];
        let dct_params = DctQuantWeightParams::from_bands(&weights);
        let encodings = vec![QuantEncoding::dct(&dct_params); NUM_QUANT_TABLES as usize];
        dequant_matrices_set_custom(dequant_matrices, &encodings, modular_frame_encoder)?;
        let dc_weights = [1.0f32 / wp[0], 1.0f32 / wp[1], 1.0f32 / wp[2]];
        dequant_matrices_set_custom_dc_in(
            modular_frame_encoder.memory_manager(),
            dequant_matrices,
            &dc_weights,
        )?;
    }
    Ok(())
}

// Concurrent tile tasks (port ADR 0003, "Concurrent encoder tasks").

/// What every tile task reads at once: the inputs of the tile loop that no
/// task writes, and the per-thread owners.
struct TileShared<'a> {
    memory_manager: MemoryManagerPtr,
    opsin: &'a Image3F,
    rect: Rect,
    xsize_blocks: usize,
    ysize_blocks: usize,
    /// The three CompressParams fields the tile bodies read. The parameters
    /// themselves cannot be shared between threads (their CMS interface
    /// holds raw pointers), so each task builds its own from these.
    speed_tier: SpeedTier,
    decoding_speed_tier: usize,
    butteraugli_distance: f32,
    acs_config: AcsConfigScalars,
    mask: &'a ImageF,
    mask1x1: &'a ImageF,
    matrices: &'a DequantMatrices,
    quantizer: &'a Quantizer,
    /// One slot per runner thread, made by the init function; a thread id
    /// locks only its own slot, so the locks are uncontended.
    threads: OnceLock<Vec<Mutex<TileThread>>>,
}

/// The images of the frame that the tile tasks write, each task its own
/// tile: entered only in exclusive sections.
struct TileOutputs<'a> {
    ac_strategy: &'a mut AcStrategyImage,
    cmap: &'a mut ColorCorrelationMap,
    quant_field: &'a mut ImageF,
    raw_quant_field: &'a mut ImageI,
}

/// One runner thread's owners: the scratch memory of
/// AcStrategyHeuristics::PrepareForThreads and CfLHeuristics::PrepareForThreads
/// (the source's `mem + thread * mem_per_thread`), CfLHeuristics' write-only
/// DC storage, and working copies of the frame's images in which a task
/// reads and writes its tile at the frame's coordinates.
struct TileThread {
    acs_memory: AlignedMemory,
    acs_quantized: AlignedMemory,
    cfl_scratch: AlignedMemory,
    cfl_dc_values: ImageF,
    ac_strategy: AcStrategyImage,
    cmap: ColorCorrelationMap,
    quant_field: ImageF,
    raw_quant_field: ImageI,
}

impl TileThread {
    fn create(shared: &TileShared<'_>, outputs: &TileOutputs<'_>) -> Result<Self, StatusCode> {
        let memory_manager = shared.memory_manager;
        let (floats, words) = AcStrategyHeuristics::thread_memory_sizes();
        let acs_memory = AlignedMemory::create(memory_manager, floats * size_of::<f32>(), 0)?;
        let acs_quantized = AlignedMemory::create(memory_manager, words * size_of::<u32>(), 0)?;
        let cfl_scratch = AlignedMemory::create(
            memory_manager,
            CfLHeuristics::items_per_thread() * size_of::<f32>(),
            0,
        )?;
        let mut cfl_dc_values = ImageF::default();
        init_dc_storage(
            memory_manager,
            (shared.rect.xsize() / BLOCK_DIM) * (shared.rect.ysize() / BLOCK_DIM),
            &mut cfl_dc_values,
        )?;
        Ok(Self {
            acs_memory,
            acs_quantized,
            cfl_scratch,
            cfl_dc_values,
            ac_strategy: AcStrategyImage::create_in(
                memory_manager,
                outputs.ac_strategy.xsize(),
                outputs.ac_strategy.ysize(),
            )?,
            cmap: outputs.cmap.working_copy_in(memory_manager)?,
            quant_field: Plane::create_in(
                outputs.quant_field.xsize(),
                outputs.quant_field.ysize(),
                0,
                memory_manager,
            )?,
            raw_quant_field: Plane::create_in(
                outputs.raw_quant_field.xsize(),
                outputs.raw_quant_field.ysize(),
                0,
                memory_manager,
            )?,
        })
    }
}

/// Copies `rect` of `from` into the same rect of `to`.
fn copy_plane_rect<T: Sample>(from: &Plane<T>, to: &mut Plane<T>, rect: Rect) {
    for y in rect.y0()..rect.y0() + rect.ysize() {
        to.row_mut(y)[rect.x0()..rect.x0() + rect.xsize()]
            .copy_from_slice(&from.row(y)[rect.x0()..rect.x0() + rect.xsize()]);
    }
}

/// The color tiles of a block rect that starts at a tile boundary.
fn color_tile_rect(r: Rect) -> Rect {
    Rect::new(
        r.x0() / COLOR_TILE_DIM_IN_BLOCKS,
        r.y0() / COLOR_TILE_DIM_IN_BLOCKS,
        r.xsize().div_ceil(COLOR_TILE_DIM_IN_BLOCKS),
        r.ysize().div_ceil(COLOR_TILE_DIM_IN_BLOCKS),
    )
}

impl TileShared<'_> {
    /// PrepareForThreads of both heuristics for the concurrent tasks: each
    /// thread gets its own allocations instead of a part of one.
    fn prepare(&self, outputs: &mut TileOutputs<'_>, num_threads: usize) -> Status {
        let mut threads = Vec::with_capacity(num_threads);
        for _ in 0..num_threads {
            threads.push(Mutex::new(TileThread::create(self, outputs)?));
        }
        self.threads
            .set(threads)
            .map_err(|_| StatusCode::GenericError)
    }

    /// One tile of LossyFrameHeuristics' process_tile, with the source's
    /// steps in the source's order. The task takes its tile of the frame's
    /// images into its thread's working copies in a first exclusive section,
    /// runs every step on them outside the sections, and returns the tile in
    /// a last one. Tiles are disjoint, so the frame's images do not depend on
    /// the order of the sections; a step that read another tile of an image
    /// that the tasks write would read the working copy's stale samples and
    /// change the output with the runner, which the runner gate compares.
    fn process_tile(
        &self,
        outputs: &ExclusiveSection<'_, TileOutputs<'_>>,
        tid: u32,
        thread: usize,
    ) -> Status {
        let threads = self.threads.get().ok_or(StatusCode::GenericError)?;
        let mut owner = threads[thread]
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let owner = &mut *owner;
        let tid = tid as usize;
        let n_enc_tiles = self.xsize_blocks.div_ceil(ENC_TILE_DIM_IN_BLOCKS);
        let tx = tid % n_enc_tiles;
        let ty = tid / n_enc_tiles;
        let by0 = ty * ENC_TILE_DIM_IN_BLOCKS;
        let by1 = ((ty + 1) * ENC_TILE_DIM_IN_BLOCKS).min(self.ysize_blocks);
        let bx0 = tx * ENC_TILE_DIM_IN_BLOCKS;
        let bx1 = ((tx + 1) * ENC_TILE_DIM_IN_BLOCKS).min(self.xsize_blocks);
        let r = Rect::new(bx0, by0, bx1 - bx0, by1 - by0);
        let color_tiles = color_tile_rect(r);
        outputs.with(|frame| {
            owner.ac_strategy.copy_rect_from(frame.ac_strategy, r);
            copy_plane_rect(&frame.cmap.ytox_map, &mut owner.cmap.ytox_map, color_tiles);
            copy_plane_rect(&frame.cmap.ytob_map, &mut owner.cmap.ytob_map, color_tiles);
            copy_plane_rect(frame.quant_field, &mut owner.quant_field, r);
            copy_plane_rect(frame.raw_quant_field, &mut owner.raw_quant_field, r);
        });
        // The task's own parameters; see `TileShared`.
        let cparams = CompressParams {
            speed_tier: self.speed_tier,
            decoding_speed_tier: self.decoding_speed_tier,
            butteraugli_distance: self.butteraugli_distance,
            ..CompressParams::default()
        };

        // For speeds up to Wombat, we only compute the color correlation map
        // once we know the transform type and the quantization map.
        if cparams.speed_tier <= SpeedTier::Squirrel {
            compute_tile(
                self.opsin,
                self.rect,
                self.matrices,
                None,
                None,
                None,
                r,
                false,
                true,
                &mut owner.cmap.ytox_map,
                &mut owner.cmap.ytob_map,
                &mut owner.cfl_dc_values,
                owner.cfl_scratch.f32s_mut(),
            )?;
        }

        // Choose block sizes.
        let planes = AcsPlanes {
            src: self.opsin,
            rect_in: self.rect,
            quant_field: &owner.quant_field,
            mask: self.mask,
            mask1x1: self.mask1x1,
            dequant: self.matrices,
        };
        AcStrategyHeuristics::process_rect_with(
            &cparams,
            &self.acs_config,
            r,
            &owner.cmap,
            &mut owner.ac_strategy,
            owner.acs_memory.f32s_mut(),
            owner.acs_quantized.u32s_mut(),
            &planes,
            false,
        )?;

        // Always set the initial quant field, so we can compute the CfL map
        // with more accuracy.
        super::enc_adaptive_quantization::adjust_quant_field(
            &owner.ac_strategy,
            r,
            cparams.butteraugli_distance,
            &mut owner.quant_field,
        )?;
        self.quantizer
            .set_quant_field_rect(&owner.quant_field, r, &mut owner.raw_quant_field);

        // Compute a non-default CfL map if we are at Hare speed, or slower.
        if cparams.speed_tier <= SpeedTier::Hare {
            compute_tile(
                self.opsin,
                self.rect,
                self.matrices,
                Some(&owner.ac_strategy),
                Some(&owner.raw_quant_field),
                Some(self.quantizer),
                r,
                cparams.speed_tier >= SpeedTier::Wombat,
                false,
                &mut owner.cmap.ytox_map,
                &mut owner.cmap.ytob_map,
                &mut owner.cfl_dc_values,
                owner.cfl_scratch.f32s_mut(),
            )?;
        }
        outputs.with(|frame| {
            frame.ac_strategy.copy_rect_from(&owner.ac_strategy, r);
            copy_plane_rect(&owner.cmap.ytox_map, &mut frame.cmap.ytox_map, color_tiles);
            copy_plane_rect(&owner.cmap.ytob_map, &mut frame.cmap.ytob_map, color_tiles);
            copy_plane_rect(&owner.quant_field, frame.quant_field, r);
            copy_plane_rect(&owner.raw_quant_field, frame.raw_quant_field, r);
        });
        Ok(())
    }
}

/// LossyFrameHeuristics.
///
/// # Safety
/// `cms` callbacks and opaque pointers must satisfy `cms_interface.h` for the
/// duration of this call.
#[allow(clippy::too_many_arguments, reason = "Matches C++ signature.")]
pub unsafe fn lossy_frame_heuristics(
    frame_header: &FrameHeader<'_>,
    enc_state: &mut PassesEncoderState<'_>,
    modular_frame_encoder: &mut ModularFrameEncoder<'_>,
    linear: Option<&Image3F>,
    opsin: &mut Image3F,
    rect: Rect,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    mut aux_out: Option<&mut AuxOut>,
) -> FrameResult {
    let cparams = enc_state.cparams.clone();
    let streaming_mode = enc_state.streaming_mode;
    let initialize_global_state = enc_state.initialize_global_state;
    let frame_dim = enc_state.shared.frame_dim;
    let memory_manager = enc_state.shared.memory_manager();

    // Find and subtract splines.
    let override_splines = cparams.custom_splines.has_any();
    if override_splines {
        enc_state
            .shared
            .image_features
            .splines
            .borrow_mut()
            .set_data(cparams.custom_splines);
    }
    if !streaming_mode && cparams.speed_tier <= SpeedTier::Squirrel {
        if !override_splines {
            *enc_state.shared.image_features.splines.borrow_mut() = find_splines(opsin);
        }
        let correlation = enc_state.shared.cmap.base();
        let mut splines = enc_state.shared.image_features.splines.borrow_mut();
        splines.initialize_draw_cache(opsin.xsize(), opsin.ysize(), &correlation)?;
        splines.subtract_from(opsin);
    }

    // Find and subtract patches/dots.
    if !streaming_mode && apply_override(cparams.patches, cparams.speed_tier <= SpeedTier::Squirrel)
    {
        // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
        unsafe {
            find_best_patch_dictionary(opsin, enc_state, cms, pool, aux_out.as_deref_mut(), true)
        }?;
        let patches = enc_state.shared.image_features.patches.borrow();
        let references = enc_state.shared.reference_frames.borrow();
        PatchDictionaryEncoder::subtract_from(&patches, &references, opsin)?;
    }

    let quant_dc = initial_quant_dc(cparams.butteraugli_distance);

    let mut acs_heuristics = AcStrategyHeuristics::new(memory_manager, &cparams);
    let mut cfl_heuristics = CfLHeuristics::new(memory_manager);
    let mut initial_quant_field_image: ImageF;
    let mut initial_quant_masking = ImageF::default();

    // Compute an initial estimate of the quantization field.
    if cparams.speed_tier > SpeedTier::Hare || cparams.disable_perceptual_optimizations {
        initial_quant_field_image = Plane::create_in(
            frame_dim.xsize_blocks,
            frame_dim.ysize_blocks,
            0,
            memory_manager,
        )?;
        initial_quant_masking = Plane::create_in(
            frame_dim.xsize_blocks,
            frame_dim.ysize_blocks,
            0,
            memory_manager,
        )?;
        let q = (0.79 / f64::from(cparams.butteraugli_distance)) as f32;
        fill_image(q, &mut initial_quant_field_image);
        let masking = 1.0f32 / (q + 0.001f32);
        fill_image(masking, &mut initial_quant_masking);
        if cparams.disable_perceptual_optimizations {
            enc_state.initial_quant_masking1x1 =
                Plane::create_in(frame_dim.xsize, frame_dim.ysize, 0, memory_manager)?;
            fill_image(masking, &mut enc_state.initial_quant_masking1x1);
        }
        let shared = &mut enc_state.shared;
        shared
            .quantizer
            .compute_global_scale_and_quant(&shared.matrices, quant_dc, q, 0.0);
    } else {
        // Call this here, as it relies on pre-gaborish values.
        let mut butteraugli_distance_for_iqf = cparams.butteraugli_distance;
        if !frame_header.loop_filter.gab {
            butteraugli_distance_for_iqf *= 0.62f32;
        }
        initial_quant_field_image = initial_quant_field(
            butteraugli_distance_for_iqf,
            opsin,
            rect,
            pool,
            1.0,
            &mut initial_quant_masking,
            &mut enc_state.initial_quant_masking1x1,
        )?;
        let q = (0.39 / f64::from(cparams.butteraugli_distance)) as f32;
        let shared = &mut enc_state.shared;
        shared
            .quantizer
            .compute_global_scale_and_quant(&shared.matrices, quant_dc, q, 0.0);
    }

    // Apply inverse-gaborish.
    if frame_header.loop_filter.gab {
        let weight = [1.0f32, 1.0, 1.0];
        gaborish_inverse(opsin, rect, &weight, pool)?;
    }

    if initialize_global_state {
        let mut matrices = std::mem::take(&mut enc_state.shared.matrices);
        let result = find_best_dequant_matrices(&cparams, modular_frame_encoder, &mut matrices);
        enc_state.shared.matrices = matrices;
        result?;
    }

    cfl_heuristics.init(rect)?;
    acs_heuristics.init(
        opsin,
        rect,
        &initial_quant_field_image,
        &initial_quant_masking,
        &enc_state.initial_quant_masking1x1,
        &mut enc_state.shared.matrices,
    )?;

    let n_enc_tiles = frame_dim.xsize_blocks.div_ceil(ENC_TILE_DIM_IN_BLOCKS);
    let num_tiles = n_enc_tiles * frame_dim.ysize_blocks.div_ceil(ENC_TILE_DIM_IN_BLOCKS);
    // The owners a tile task writes: both heuristics with their per-thread
    // scratch, the encoder state and the initial quant field.
    type State<'s, 'c, 'p, 'e> = (
        &'s mut AcStrategyHeuristics<'c, 'p>,
        &'s mut CfLHeuristics,
        &'s mut PassesEncoderState<'e>,
        &'s mut ImageF,
    );
    let opsin: &Image3F = opsin;
    let prepare = |state: &mut State<'_, '_, '_, '_>, num_threads: usize| -> Status {
        state.0.prepare_for_threads(num_threads)?;
        state.1.prepare_for_threads(num_threads)?;
        Ok(())
    };
    let process_tile = |state: &mut State<'_, '_, '_, '_>, tid: u32, thread: usize| -> Status {
        let acs_heuristics = &mut *state.0;
        let cfl_heuristics = &mut *state.1;
        let enc_state = &mut *state.2;
        let initial_quant_field_image = &mut *state.3;
        let tid = tid as usize;
        let tx = tid % n_enc_tiles;
        let ty = tid / n_enc_tiles;
        let by0 = ty * ENC_TILE_DIM_IN_BLOCKS;
        let by1 = ((ty + 1) * ENC_TILE_DIM_IN_BLOCKS).min(frame_dim.ysize_blocks);
        let bx0 = tx * ENC_TILE_DIM_IN_BLOCKS;
        let bx1 = ((tx + 1) * ENC_TILE_DIM_IN_BLOCKS).min(frame_dim.xsize_blocks);
        let r = Rect::new(bx0, by0, bx1 - bx0, by1 - by0);
        let shared = &mut enc_state.shared;

        // For speeds up to Wombat, we only compute the color correlation map
        // once we know the transform type and the quantization map.
        if cparams.speed_tier <= SpeedTier::Squirrel {
            cfl_heuristics.compute_tile(
                r,
                opsin,
                rect,
                &shared.matrices,
                None,
                None,
                None,
                false,
                thread,
                &mut shared.cmap,
            )?;
        }

        // Choose block sizes.
        let planes = AcsPlanes {
            src: opsin,
            rect_in: rect,
            quant_field: &*initial_quant_field_image,
            mask: &initial_quant_masking,
            mask1x1: &enc_state.initial_quant_masking1x1,
            dequant: &shared.matrices,
        };
        acs_heuristics.process_rect_with_shortcuts(
            r,
            &shared.cmap,
            &mut shared.ac_strategy,
            thread,
            &planes,
        )?;

        // Always set the initial quant field, so we can compute the CfL map
        // with more accuracy.
        super::enc_adaptive_quantization::adjust_quant_field(
            &shared.ac_strategy,
            r,
            cparams.butteraugli_distance,
            initial_quant_field_image,
        )?;
        shared.quantizer.set_quant_field_rect(
            &*initial_quant_field_image,
            r,
            &mut shared.raw_quant_field,
        );

        // Compute a non-default CfL map if we are at Hare speed, or slower.
        if cparams.speed_tier <= SpeedTier::Hare {
            cfl_heuristics.compute_tile(
                r,
                opsin,
                rect,
                &shared.matrices,
                Some(&shared.ac_strategy),
                Some(&shared.raw_quant_field),
                Some(&shared.quantizer),
                cparams.speed_tier >= SpeedTier::Wombat,
                thread,
                &mut shared.cmap,
            )?;
        }
        Ok(())
    };
    if pool.is_some_and(|pool| pool.runner().is_some()) {
        // Under a runner the tiles run concurrently (port ADR 0003,
        // "Concurrent encoder tasks"): the frame's images that the tasks
        // write are the exclusive part, everything else is shared.
        let frame = &mut enc_state.shared;
        let tiles = TileShared {
            memory_manager,
            opsin,
            rect,
            xsize_blocks: frame_dim.xsize_blocks,
            ysize_blocks: frame_dim.ysize_blocks,
            speed_tier: cparams.speed_tier,
            decoding_speed_tier: cparams.decoding_speed_tier,
            butteraugli_distance: cparams.butteraugli_distance,
            acs_config: acs_heuristics.config,
            mask: &initial_quant_masking,
            mask1x1: &enc_state.initial_quant_masking1x1,
            matrices: &frame.matrices,
            quantizer: &frame.quantizer,
            threads: OnceLock::new(),
        };
        let mut outputs = TileOutputs {
            ac_strategy: &mut frame.ac_strategy,
            cmap: &mut frame.cmap,
            quant_field: &mut initial_quant_field_image,
            raw_quant_field: &mut frame.raw_quant_field,
        };
        // SAFETY: The exclusive part borrows four images of this frame, which
        // hold no thread-affine value and which nothing else uses until the
        // call returns; the tasks move nothing out of it (they copy samples
        // in exclusive sections).
        unsafe {
            run_on_pool_shared(
                pool,
                0,
                num_tiles as u32,
                &tiles,
                &mut outputs,
                |tiles: &TileShared<'_>, outputs: &mut TileOutputs<'_>, num_threads: usize| {
                    tiles.prepare(outputs, num_threads)
                },
                |tiles: &TileShared<'_>,
                 outputs: &ExclusiveSection<'_, TileOutputs<'_>>,
                 tid: u32,
                 thread: usize| tiles.process_tile(outputs, tid, thread),
            )
        }?;
    } else {
        let mut state: State<'_, '_, '_, '_> = (
            &mut acs_heuristics,
            &mut cfl_heuristics,
            &mut *enc_state,
            &mut initial_quant_field_image,
        );
        // SAFETY: The tasks write only the exclusively borrowed heuristics,
        // encoder state and quant field and read the opsin image, the mask
        // and the parameters through shared borrows; none of them holds a
        // thread-affine value, and nothing else uses these owners until the
        // call returns.
        unsafe {
            run_on_pool_exclusive(pool, 0, num_tiles as u32, &mut state, prepare, process_tile)
        }?;
    }

    acs_heuristics.finalize(
        &frame_dim,
        &enc_state.shared.ac_strategy,
        aux_out.as_deref_mut(),
    )?;

    // Refine quantization levels.
    if !streaming_mode && !cparams.disable_perceptual_optimizations {
        let epf_sharpness = &mut enc_state.shared.epf_sharpness;
        let full = Rect::new(0, 0, epf_sharpness.xsize(), epf_sharpness.ysize());
        fill_plane(4u8, epf_sharpness, full);
        // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
        unsafe {
            find_best_quantizer(
                frame_header,
                linear,
                opsin,
                &mut initial_quant_field_image,
                enc_state,
                cms,
                pool,
                aux_out,
                1.0,
            )?;
        }
    }

    // Choose a context model that depends on the amount of quantization for AC.
    if cparams.speed_tier < SpeedTier::Falcon && initialize_global_state {
        let shared = &mut enc_state.shared;
        find_best_block_entropy_model(
            &cparams,
            &shared.raw_quant_field,
            &shared.ac_strategy,
            &mut shared.block_ctx_map,
        );
    }
    Ok(())
}
