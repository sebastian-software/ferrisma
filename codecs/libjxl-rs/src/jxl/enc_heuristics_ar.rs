// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! ReconstructImage, ComputeBlockL2Distance and ComputeARHeuristics from
//! lib/jxl/enc_heuristics.cc: the adaptive-reconstruction (EPF sharpness)
//! control field chosen with the decoder in the loop. The rest of that file
//! is in `enc_heuristics.rs`.
//!
//! Language-required deviations:
//! - ReconstructImage's group tasks run through RunOnPool: without a runner
//!   the init function gets one thread and the groups run in index order on
//!   thread 0; under a runner they run concurrently on its threads, with the
//!   pipeline's per-thread storage and the group caches sized by its thread
//!   count (port ADR 0003, "Encoder schedules under a runner").
//! - ReconstructImage's `dec_state->shared = &shared` is a scoped move of the
//!   encoder's PassesSharedState into the decoder state's storage slot and
//!   back, because the decoder state's shared pointer type ties the borrowed
//!   state's lifetime to its own (ADR 0003). The reached decoder paths
//!   (Init, ComputeSigma, PreparePipeline, DecodeGroupImpl) only read it.
//!   The decoder's own storage is read in the source only for a DC-level
//!   output writer (`dc_level != 0`), which a VarDCT frame never has: the
//!   encoder writes DC frames as modular frames. ReconstructImage therefore
//!   returns an admission result for `dc_level != 0`.
//!
//! Floating-point contraction (tools/encoder_coefficients_contraction.json):
//! ComputeBlockL2Distance's `err2[i] += mask2 * diff * diff` (f32) and the
//! two double sums of its weighted result use `mul_add_f32`/`mul_add_f64`,
//! fused on AArch64 and separate on x86-64. ComputeARHeuristics has no
//! contracted expression: its multiplier divides before adding.
use super::base::data_parallel::{ThreadPool, run_on_pool_parts, run_on_pool_parts_no_init};
use super::base::float::{max_f32, min_f32, mul_add_f32, mul_add_f64};
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode, StatusOr};
use super::base::sync_cell::SyncRefCell;
use super::color_encoding_internal::ColorEncoding;
use super::common::SpeedTier;
use super::dct_util::{AcImage, GroupCoefficients};
use super::dec_cache::{GroupDecCache, PassesDecoderState, PipelineOptions};
use super::dec_group::{GroupDecoderShared, decode_group_for_roundtrip_shared};
use super::enc_cache::PassesEncoderState;
use super::enc_params::MIN_BUTTERAUGLI_FOR_DYNAMIC_AR;
use super::frame_dimensions::BLOCK_DIM;
use super::frame_header::{ColorTransform, FLAG_NOISE, FLAG_PATCHES, FLAG_SPLINES, FrameHeader};
use super::image::{Image3F, ImageF, Plane};
use super::image_bundle::ImageBundle;
use super::image_ops::fill_plane;
use super::memory_manager_internal::AlignedArray;
use super::passes_state::PassesSharedState;
use super::render_pipeline::low_memory_render_pipeline::{ConcurrentRender, ConcurrentStorage};
use super::render_pipeline::simple_render_pipeline::RenderPipelineInput;
use std::sync::{Mutex, PoisonError};

/// FrameHeader::UpdateFlag.
fn update_flag(frame_header: &mut FrameHeader<'_>, condition: bool, flag: u64) {
    if condition {
        frame_header.flags |= flag;
    } else {
        frame_header.flags &= !flag;
    }
}

/// ReconstructImage: decode the encoder's quantized coefficients `coeffs`
/// with the shared state's current control fields through the low-memory
/// render pipeline (Gaborish, EPF, noise as the header selects), without the
/// color transform, and return the reconstructed XYB image of
/// `frame_dim.xsize` x `frame_dim.ysize`. `shared` is lent to the decoder
/// state for the call and returned unchanged.
///
/// Preconditions as in the source: `shared` has metadata, frame dimensions,
/// quantizer, matrices, strategy, quant fields, EPF sharpness, color
/// correlation map, DC and image features of the frame; `coeffs` holds one
/// 32-bit AC image per pass; the header's metadata is set.
pub fn reconstruct_image<'a>(
    orig_frame_header: &FrameHeader<'_>,
    shared: &mut PassesSharedState<'a>,
    coeffs: &[Option<Box<AcImage>>],
    pool: Option<&ThreadPool>,
) -> StatusOr<Image3F> {
    let memory_manager = shared.memory_manager();
    let shared_metadata = shared
        .metadata
        .expect("source requires the shared metadata");

    let has_patches = shared.image_features.patches.borrow().has_any();
    let has_splines = shared.image_features.splines.borrow().has_any();
    let mut metadata = orig_frame_header
        .nonserialized_metadata
        .expect("source requires the frame header metadata")
        .clone();
    super::base::libcpp_vector::clear(&mut metadata.m.extra_channel_info);
    metadata.m.num_extra_channels = metadata.m.extra_channel_info.len() as u32;
    let mut frame_header = orig_frame_header.clone();
    update_flag(&mut frame_header, has_patches, FLAG_PATCHES);
    update_flag(&mut frame_header, has_splines, FLAG_SPLINES);
    frame_header.color_transform = ColorTransform::NONE;
    frame_header.nonserialized_metadata = Some(&metadata);
    frame_header.extra_channel_upsampling.clear();

    let is_gray = shared_metadata.m.color_encoding.is_gray();
    // The decoded bundle precedes the decoder state so that the state's
    // pipeline, which borrows it, is dropped first.
    let decoded = SyncRefCell::new(ImageBundle::new_in(
        memory_manager,
        Some(&shared_metadata.m),
    ));
    let mut dec_state: PassesDecoderState<'a, '_> = PassesDecoderState::new_in(memory_manager);
    dec_state
        .output_encoding_info
        .set_from_metadata(shared_metadata)?;
    dec_state
        .output_encoding_info
        .maybe_set_color_encoding(ColorEncoding::linear_srgb(is_gray))?;
    // dec_state->shared = &shared, keeping dec_state's own dc_frames storage
    // isolated if frame_header.dc_level != 0.
    let saved_dc_frames = std::mem::replace(
        &mut shared.dc_frames,
        dec_state.shared_storage.dc_frames.clone(),
    );
    std::mem::swap(&mut dec_state.shared_storage, shared);
    let result = reconstruct_with_state(
        &frame_header,
        shared_metadata,
        &decoded,
        &mut dec_state,
        coeffs,
        pool,
    );
    dec_state.render_pipeline = None;
    std::mem::swap(&mut dec_state.shared_storage, shared);
    shared.dc_frames = saved_dc_frames;
    drop(dec_state);
    result?;
    let mut decoded = decoded.into_inner();
    Ok(std::mem::take(decoded.color_mut()))
}

fn reconstruct_with_state<'a, 'p>(
    frame_header: &'p FrameHeader<'_>,
    shared_metadata: &'a super::image_metadata::CodecMetadata,
    decoded: &'p SyncRefCell<ImageBundle<'a>>,
    dec_state: &mut PassesDecoderState<'a, 'p>,
    coeffs: &[Option<Box<AcImage>>],
    pool: Option<&ThreadPool>,
) -> Status
where
    'a: 'p,
{
    dec_state.init(frame_header)?;
    let memory_manager = dec_state.memory_manager();
    let frame_dim = dec_state.shared().frame_dim;
    {
        let mut decoded = decoded.borrow_mut();
        decoded.origin = frame_header.frame_origin;
        let mut tmp = Some(Image3F::create_in(
            frame_dim.xsize,
            frame_dim.ysize,
            memory_manager,
        )?);
        decoded.set_from_image(&mut tmp, &dec_state.output_encoding_info.color_encoding)?;
    }

    let dec_state_frame_index = (
        dec_state.visible_frame_index,
        dec_state.nonvisible_frame_index,
    );
    let options = PipelineOptions {
        use_slow_render_pipeline: false,
        coalescing: false,
        render_spotcolors: false,
        render_noise: true,
    };
    // SAFETY: Init cleared the main and extra outputs, and SetFromMetadata
    // and MaybeSetColorEncoding never set a CMS, so neither the CMS nor the
    // output-descriptor contract is reached.
    unsafe { dec_state.prepare_pipeline(frame_header, &shared_metadata.m, decoded, options) }?;

    let noise_input = |group_index: usize, input: &mut RenderPipelineInput<'_, '_>| {
        if (frame_header.flags & FLAG_NOISE) != 0 {
            super::dec_noise::prepare_noise_input(
                dec_state_frame_index.0,
                dec_state_frame_index.1,
                &frame_dim,
                frame_header,
                group_index,
                input,
            );
        }
    };
    run_roundtrip_groups(
        frame_header,
        coeffs,
        dec_state,
        frame_dim.num_groups,
        pool,
        &noise_input,
    )
}

/// What the group tasks of `run_roundtrip_groups` write and share: the split
/// pipeline's storage and the per-thread group caches, entered for the short
/// steps that lend a group its buffers, copy borders and return them.
struct RoundtripStorage<'s> {
    pipeline: ConcurrentStorage<'s>,
    group_dec_caches: AlignedArray<GroupDecCache>,
}

/// The RunOnPool over the groups of ReconstructImage and RoundtripImage:
/// DecodeGroupForRoundtrip of every group into the prepared pipeline, which
/// renders it. `fill_input` fills the channels behind the three colors before
/// the group is done.
///
/// As in the decoder (port ADR 0003, "Concurrent decoder tasks"), the groups
/// decode and render concurrently when every stage of the pipeline allows it.
/// The source computes a group's sigma at the start of its task; here all of
/// them precede the tasks, because the EPF stages read the sigma image while
/// other groups render. A rectangle renders only after every group it touches
/// has its sigma, so the stages read the same values either way.
pub(super) fn run_roundtrip_groups(
    frame_header: &FrameHeader<'_>,
    coeffs: &[Option<Box<AcImage>>],
    dec_state: &mut PassesDecoderState<'_, '_>,
    num_groups: usize,
    pool: Option<&ThreadPool>,
    fill_input: &(dyn Fn(usize, &mut RenderPipelineInput<'_, '_>) + Sync),
) -> Status {
    let memory_manager = dec_state.memory_manager();
    let frame_dim = dec_state.shared().frame_dim;
    if frame_header.loop_filter.epf_iters > 0 {
        for group_index in 0..num_groups {
            super::epf::compute_sigma(
                &frame_header.loop_filter,
                frame_dim.block_group_rect(group_index),
                dec_state,
            )?;
        }
    }
    let PassesDecoderState {
        shared_storage,
        x_dm_multiplier,
        b_dm_multiplier,
        coefficients,
        render_pipeline,
        output_encoding_info,
        ..
    } = dec_state;
    let (x_dm_multiplier, b_dm_multiplier) = (*x_dm_multiplier, *b_dm_multiplier);
    let quant_biases = &output_encoding_info.opsin_params.quant_biases;
    let coefficients = coefficients.as_deref_mut().expect("Init allocates them");
    let coefficient_type = coefficients.image_type();
    let pipeline = render_pipeline
        .as_deref_mut()
        .expect("PreparePipeline built the pipeline");
    // Both callers' pipelines hold only stages that render concurrently: the
    // spot-color, tone-mapping and CMS stages, which do not, need options, a
    // target intensity or a CMS that neither caller sets.
    let ConcurrentRender {
        cx: render,
        storage,
    } = pipeline
        .split_concurrent()
        .ok_or(StatusCode::GenericError)?;
    // The guards stay borrowed for the call; the tasks read through the view.
    let dc = shared_storage.dc();
    let cmap_base = shared_storage.cmap.base();
    let shared = GroupDecoderShared::new(shared_storage, Some(&dc), &cmap_base);

    // Each group owns its row of the decoder's coefficients, if it has any.
    let mut parts: Vec<GroupCoefficients<'_>> = coefficients
        .split_group_rows()
        .into_iter()
        .take(num_groups)
        .map(GroupCoefficients::Rows)
        .collect();
    parts.resize_with(num_groups, || GroupCoefficients::Empty(coefficient_type));
    let storage = Mutex::new(RoundtripStorage {
        pipeline: storage,
        group_dec_caches: AlignedArray::default(),
    });
    let lock = || storage.lock().unwrap_or_else(PoisonError::into_inner);

    let allocate_storage = |num_threads: usize| -> Status {
        let mut storage = lock();
        render.prepare_for_threads(num_threads, false, storage.pipeline.s)?;
        storage.group_dec_caches = AlignedArray::create(memory_manager, num_threads)?;
        Ok(())
    };
    let process_group =
        |coefficients: GroupCoefficients<'_>, group_index: u32, thread: usize| -> Status {
            let group_index = group_index as usize;
            let (mut input, mut cache) = {
                let mut storage = lock();
                storage.pipeline.check_group(group_index);
                let buffers = render.prepare_buffers_impl(group_index, thread, false);
                let set = buffers.first().map_or(0, |b| b.0);
                let planes = storage.pipeline.s.take_input_planes(set);
                (
                    RenderPipelineInput::lent(group_index, thread, buffers, set, planes),
                    std::mem::take(&mut storage.group_dec_caches[thread]),
                )
            };
            let decoded = decode_group_for_roundtrip_shared(
                frame_header,
                coeffs,
                group_index,
                &shared,
                coefficients,
                (x_dm_multiplier, b_dm_multiplier),
                quant_biases,
                &mut cache,
                &mut input,
            );
            if decoded.is_ok() {
                fill_input(group_index, &mut input);
            }
            let (_, _, set, mut planes) = input.into_lent();
            // RenderPipelineInput::Done: InputReady's count, then
            // ProcessBuffers.
            let ready = {
                let mut storage = lock();
                storage.group_dec_caches[thread] = cache;
                decoded.and_then(|()| storage.pipeline.input_ready(group_index))
            };
            let status = ready.and_then(|()| {
                render.process_buffers_with(group_index, thread, &mut planes, &mut |f| {
                    f(lock().pipeline.s)
                })
            });
            lock().pipeline.s.restore_input_planes(set, planes);
            status
        };
    run_on_pool_parts(pool, parts, &allocate_storage, &process_group)
}

/// ComputeBlockL2Distance: the mask-weighted squared error of block
/// (`bx`, `by`) between `a` and `b`, with the source's per-channel weights.
pub fn compute_block_l2_distance(
    a: &Image3F,
    b: &Image3F,
    mask1x1: &ImageF,
    by: usize,
    bx: usize,
) -> f32 {
    let mut distance = [0.0f32];
    compute_block_l2_distances(a, b, mask1x1, by, bx, &mut distance);
    distance[0]
}

/// ComputeBlockL2Distance of the blocks from (`bx0`, `by`) on, one per
/// element of `distances`.
///
/// The samples of a block are summed one after the other, so each addition
/// waits for the one before. Going through a row of samples across several
/// blocks keeps the order within every block and leaves the processor other
/// sums to work on meanwhile.
fn compute_block_l2_distances(
    a: &Image3F,
    b: &Image3F,
    mask1x1: &ImageF,
    by: usize,
    bx0: usize,
    distances: &mut [f32],
) {
    const BLOCKS: usize = 16;
    for (i, distances) in distances.chunks_mut(BLOCKS).enumerate() {
        let rect = Rect::new_clamped(
            (bx0 + i * BLOCKS) * BLOCK_DIM,
            by * BLOCK_DIM,
            distances.len() * BLOCK_DIM,
            BLOCK_DIM,
            a.xsize(),
            a.ysize(),
        );
        let mut err2 = [[0.0f32; 3]; BLOCKS];
        // Each row is sliced to the rect's width once, so the pixel loop needs
        // no per-sample bounds checks; same samples in the same order.
        let xs = rect.xsize();
        for y in 0..rect.ysize() {
            let row_a: [&[f32]; 3] =
                std::array::from_fn(|c| &a.plane(c).row(rect.y0() + y)[rect.x0()..][..xs]);
            let row_b: [&[f32]; 3] =
                std::array::from_fn(|c| &b.plane(c).row(rect.y0() + y)[rect.x0()..][..xs]);
            let row_mask = &mask1x1.row(rect.y0() + y)[rect.x0()..][..xs];
            for (block, err2) in err2[..xs.div_ceil(BLOCK_DIM)].iter_mut().enumerate() {
                let samples = |row: &[f32]| -> [f32; BLOCK_DIM] {
                    let row = &row[block * BLOCK_DIM..];
                    match row.first_chunk() {
                        Some(samples) => *samples,
                        // Zeros behind the image's edge add nothing.
                        None => std::array::from_fn(|x| row.get(x).copied().unwrap_or(0.0)),
                    }
                };
                let mask2 = samples(row_mask).map(|mask| mask * mask);
                for c in 0..3 {
                    let (a, b) = (samples(row_a[c]), samples(row_b[c]));
                    let diff: [f32; BLOCK_DIM] = std::array::from_fn(|x| a[x] - b[x]);
                    let weighted: [f32; BLOCK_DIM] = std::array::from_fn(|x| mask2[x] * diff[x]);
                    let mut sum = err2[c];
                    for x in 0..BLOCK_DIM {
                        // err2[c] += mask2 * diff * diff (contracted).
                        sum = mul_add_f32(weighted[x], diff[x], sum);
                    }
                    err2[c] = sum;
                }
            }
        }
        const W: [f64; 3] = [12.339445295782363, 1.0, 0.2];
        for (distance, err2) in distances.iter_mut().zip(&err2) {
            // kW[0] * err2[0] + kW[1] * err2[1] + kW[2] * err2[2] in double,
            // both additions contracted with their left product, then narrowed.
            let sum01 = mul_add_f64(W[0], f64::from(err2[0]), W[1] * f64::from(err2[1]));
            *distance = mul_add_f64(W[2], f64::from(err2[2]), sum01) as f32;
        }
    }
}

/// ComputeARHeuristics: choose the per-block EPF sharpness (the adaptive
/// reconstruction control field `shared.epf_sharpness`) by reconstructing
/// the frame for each candidate value and comparing each block with the
/// pre-Gaborish `orig_opsin` under `initial_quant_masking1x1`.
///
/// This is the single entry the frame encoder calls after
/// InitializePassesEncoder and before ComputeACMetadata, as
/// ComputeVarDCTEncodingData does. Preconditions: `enc_state.coeffs` holds the
/// quantized coefficients of every pass, the shared state carries the
/// frame's heuristics results and DC, `enc_state.initial_quant_masking1x1`
/// is the InitialQuantField mask, and `orig_opsin` is the padded XYB image
/// before Gaborish, shrunk to the frame size. `rect` is unused, as in the
/// source.
pub fn compute_ar_heuristics(
    frame_header: &FrameHeader<'_>,
    enc_state: &mut PassesEncoderState<'_>,
    orig_opsin: &Image3F,
    _rect: Rect,
    pool: Option<&ThreadPool>,
) -> Status {
    let butteraugli_distance = enc_state.cparams.butteraugli_distance;
    let speed_tier = enc_state.cparams.speed_tier;
    let frame_dim = enc_state.shared.frame_dim;
    let memory_manager = enc_state.shared.memory_manager();

    // std::min(5.0f, distance).
    let clamped_butteraugli = min_f32(5.0f32, butteraugli_distance);
    if butteraugli_distance < MIN_BUTTERAUGLI_FOR_DYNAMIC_AR
        || (speed_tier as i32) > (SpeedTier::Wombat as i32)
        || frame_header.loop_filter.epf_iters == 0
    {
        let epf_sharpness = &mut enc_state.shared.epf_sharpness;
        let full = Rect::new(0, 0, epf_sharpness.xsize(), epf_sharpness.ysize());
        fill_plane(4u8, epf_sharpness, full);
        return Ok(());
    }

    let epf_steps: Vec<u8> = if butteraugli_distance > 4.5f32 {
        vec![0, 4]
    } else {
        vec![0, 2, 7]
    };
    const NUM_EPF_VALS: usize = 8;
    let mut epf_steps_lut = [0usize; NUM_EPF_VALS];
    for (i, &step) in epf_steps.iter().enumerate() {
        epf_steps_lut[usize::from(step)] = i;
    }
    // Reverse-dropping vector matching C++'s `ImageF error_images[kNumEpfVals]`
    // array destruction order (last element to first).
    let mut error_images =
        super::base::libcpp_vector::Vector((0..NUM_EPF_VALS).map(|_| Plane::default()).collect());
    for &val in &epf_steps {
        {
            let epf_sharpness = &mut enc_state.shared.epf_sharpness;
            let full = Rect::new(0, 0, epf_sharpness.xsize(), epf_sharpness.ysize());
            fill_plane(val, epf_sharpness, full);
        }
        let decoded =
            reconstruct_image(frame_header, &mut enc_state.shared, &enc_state.coeffs, pool)?;
        let image = &mut error_images[usize::from(val)];
        *image = Plane::create_in(
            frame_dim.xsize_blocks,
            frame_dim.ysize_blocks,
            0,
            memory_manager,
        )?;
        // The source computes the blocks in one loop; each depends only on
        // its own samples, so the block rows run through the pool.
        let mask1x1 = &enc_state.initial_quant_masking1x1;
        let error_row = |row: &mut [f32], by: u32, _thread: usize| -> Status {
            let errors = &mut row[..frame_dim.xsize_blocks];
            compute_block_l2_distances(orig_opsin, &decoded, mask1x1, by as usize, 0, errors);
            Ok(())
        };
        let rows = image.split_rows_mut(0, frame_dim.ysize_blocks);
        run_on_pool_parts_no_init(pool, rows, &error_row)?;
    }
    let mut histo = [[0usize; NUM_EPF_VALS]; 9];
    let mut totals = [1usize; 9];
    // Double literals narrowed to the source's float constants.
    const FAVOR_NO_SMOOTHING: f32 = 0.99f64 as f32;
    let epf_sharpness = &mut enc_state.shared.epf_sharpness;
    for by in 0..frame_dim.ysize_blocks {
        for bx in 0..frame_dim.xsize_blocks {
            let mut best_val = 0u8;
            let mut best_error = f32::MAX;
            let top_val = if by > 0 {
                epf_sharpness.row(by - 1)[bx]
            } else {
                0
            };
            let left_val = if bx > 0 {
                epf_sharpness.row(by)[bx - 1]
            } else {
                0
            };
            let top_error = error_images[usize::from(top_val)].row(by)[bx];
            let left_error = error_images[usize::from(left_val)].row(by)[bx];
            for &val in &epf_steps {
                let mut error = error_images[usize::from(val)].row(by)[bx];
                if val == 0 {
                    error *= FAVOR_NO_SMOOTHING;
                }
                if error < best_error {
                    best_val = val;
                    best_error = error;
                }
            }
            let out = if best_error < min_f32(top_error, left_error) {
                best_val
            } else if top_error < left_error {
                top_val
            } else {
                left_val
            };
            epf_sharpness.row_mut(by)[bx] = out;
            let context =
                epf_steps_lut[usize::from(top_val)] * 3 + epf_steps_lut[usize::from(left_val)];
            histo[context][usize::from(out)] += 1;
            totals[context] += 1;
        }
    }
    const C3BASE: f32 = 0.980_171_988_241_482_9_f64 as f32;
    const C3CLAMP: f32 = 0.859_703_389_199_282_9_f64 as f32;
    // std::pow(float, float) is powf.
    let c3 = max_f32(C3CLAMP, C3BASE.powf(clamped_butteraugli));
    const C5: f32 = 0.108_769_035_955_580_3_f64 as f32;
    let mut mul = [0.0f32; 3 * 3 * 3];
    for &top_val in &epf_steps {
        for &left_val in &epf_steps {
            for &val in &epf_steps {
                let context =
                    epf_steps_lut[usize::from(top_val)] * 3 + epf_steps_lut[usize::from(left_val)];
                let ctx_histo = &histo[context];
                let mulix = epf_steps_lut[usize::from(val)] + 3 * context;
                // size_t division, then the double std::log1p overload.
                let ratio = (ctx_histo[usize::from(val)] / totals[context]) as f64;
                mul[mulix] = (1.0
                    / (1.0 + f64::from(C5) * ratio.ln_1p() / f64::from(clamped_butteraugli)))
                    as f32;
                if val == 0 {
                    mul[mulix] *= c3;
                }
            }
        }
    }
    for by in 0..frame_dim.ysize_blocks {
        for bx in 0..frame_dim.xsize_blocks {
            let mut best_val = 0u8;
            let mut best_error = f32::MAX;
            let top_val = if by > 0 {
                epf_sharpness.row(by - 1)[bx]
            } else {
                0
            };
            let left_val = if bx > 0 {
                epf_sharpness.row(by)[bx - 1]
            } else {
                0
            };
            let context =
                epf_steps_lut[usize::from(top_val)] * 3 + epf_steps_lut[usize::from(left_val)];
            for &val in &epf_steps {
                let mulix = epf_steps_lut[usize::from(val)] + 3 * context;
                let error = error_images[usize::from(val)].row(by)[bx] * mul[mulix];
                if error < best_error {
                    best_val = val;
                    best_error = error;
                }
            }
            epf_sharpness.row_mut(by)[bx] = best_val;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_distances_equal_the_source_loop() {
        // More blocks than one step takes, and a partial one at both edges.
        // Miri takes a smaller image.
        let (columns, rows) = if cfg!(miri) { (17, 1) } else { (21, 2) };
        let (xsize, ysize) = (8 * columns + 3, 8 * rows + 5);
        let mut seed = 7u32;
        let mut unit = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        let mut a = Image3F::create(xsize, ysize).unwrap();
        let mut b = Image3F::create(xsize, ysize).unwrap();
        let mut mask = ImageF::create(xsize, ysize).unwrap();
        for y in 0..ysize {
            for x in 0..xsize {
                for c in 0..3 {
                    a.plane_row_mut(c, y)[x] = unit();
                    b.plane_row_mut(c, y)[x] = unit();
                }
                mask.row_mut(y)[x] = unit();
            }
        }
        for by in 0..ysize.div_ceil(BLOCK_DIM) {
            let mut distances = vec![0.0f32; xsize.div_ceil(BLOCK_DIM)];
            compute_block_l2_distances(&a, &b, &mask, by, 0, &mut distances);
            for (bx, distance) in distances.into_iter().enumerate() {
                let mut err2 = [0.0f32; 3];
                for y in by * 8..(by * 8 + 8).min(ysize) {
                    for x in bx * 8..(bx * 8 + 8).min(xsize) {
                        let mask2 = mask.row(y)[x] * mask.row(y)[x];
                        for (c, err2) in err2.iter_mut().enumerate() {
                            let diff = a.plane(c).row(y)[x] - b.plane(c).row(y)[x];
                            *err2 = mul_add_f32(mask2 * diff, diff, *err2);
                        }
                    }
                }
                let sum = mul_add_f64(12.339445295782363, f64::from(err2[0]), f64::from(err2[1]));
                let expected = mul_add_f64(0.2, f64::from(err2[2]), sum) as f32;
                assert_eq!(distance.to_bits(), expected.to_bits(), "block {bx}, {by}");
                let single = compute_block_l2_distance(&a, &b, &mask, by, bx);
                assert_eq!(single.to_bits(), expected.to_bits(), "block {bx}, {by}");
            }
        }
    }
}
