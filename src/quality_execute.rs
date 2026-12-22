//! M1 reference executor: decoder -> color transform -> antialiased
//! separable resampling -> explicit SDR output quantization.
//! A single source region is decoded only once, including JPEG's codec-level
//! ROI request. The reusable output buffer and cached *horizontal* source rows
//! are charged to the shared managed-memory budget. The final encoder may
//! separately require an entire output frame; this executor does not.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::color::{AlphaMode, ColorEncoding};
use crate::composite::CompositePlanF64;
use crate::decoder::{ChannelLayout, DecodeReport, DecodeSource, DecodedRow, SampleType};
use crate::error::Error;
use crate::flatten::{FlattenOptions, composite_premultiplied_f64};
use crate::geometry::Rect;
use crate::graph::{Graph, NodeId, NodeKind, ResizeDomain};
use crate::memory::{ExternalReservation, ManagedBuffer, MemoryBudget, try_filled_vec, try_vec};
use crate::output_depth::{EIGHT, MAX_DEPTH, OutputBuffer, OutputRow, max_code};
use crate::quality::{Filter, Tap, taps};
use crate::sharpen::{QualitySharpenStream, SharpenOptions};
use crate::surface::PixelFormat;
use crate::working_color::{
    decode_straight_to_premultiplied_linear_srgb, decode_to_linear_srgb, encode_linear_srgb,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct QualityReport {
    pub decoder: DecodeReport,
    pub output_rows: u64,
    pub decoder_requests: u32,
    pub peak_engine_managed_bytes: usize,
    pub explicit_full_frame_intermediates: u32,
    /// Transform pipeline threads actually used by the executor (`1` for the
    /// sequential, identity and `f64` reference paths).
    pub transform_threads: usize,
    /// True when the executor dispatched the resample kernels (`false` on the
    /// 1:1 sRGB identity pass-through and the `f64` reference executor).
    pub used_kernels: bool,
    /// Wall-clock time inside the source's region reader, excluding the
    /// per-row transform callback: codec decode plus any source wrapper work
    /// such as reorientation or ICC conversion.
    pub source_time: Duration,
    /// Wall-clock time spent in the per-row transform callback: transfer
    /// decode, resampling, quantization and the caller's row sink.
    pub transform_time: Duration,
}

struct CachedRow {
    y: u32,
    samples: ManagedBuffer<f64>,
}

// Charge all components together although the f64 and f32 executors do
// not run concurrently. Flat tables reserve at most the entry bound and
// contiguous SIMD weights reserve their exact span, so neither grows while
// populated. The extra tap copy covers footprint/construction scratch.
const TAP_STORAGE: usize = 2 * std::mem::size_of::<Tap>();
const FLAT_AND_SIMD: usize =
    2 * (std::mem::size_of::<u32>() + std::mem::size_of::<f32>()) + std::mem::size_of::<f32>();
const RANK_AND_NEEDED: usize = 2 * std::mem::size_of::<usize>() + 2 * std::mem::size_of::<u32>();
// Leave a second descriptor per needed row for queue capacity rounding.
const REFERENCE_CACHE: usize = 2 * std::mem::size_of::<CachedRow>();
// Allow a second descriptor-sized margin for Arc bookkeeping. Rust does
// not promise Arc's layout; allocator and runtime internals remain outside
// this charge, as do the separately budgeted pixel payloads.
const SHARED_ROW: usize =
    2 * (std::mem::size_of::<ManagedBuffer<f32>>() + 2 * std::mem::size_of::<usize>());
// `Driver::ready` stores `Option<Row>` and `Job::Vertical` holds `Vec<Row>`
// (weights come directly from `plan.vertical_taps(row)` and the vertical
// kernels chunk rows through a fixed-size stack slice buffer).
const PARALLEL_REFERENCES: usize =
    std::mem::size_of::<Option<std::sync::Arc<ManagedBuffer<f32>>>>()
        + std::mem::size_of::<std::sync::Arc<ManagedBuffer<f32>>>();
const ENTRY_BYTES: usize = TAP_STORAGE
    + FLAT_AND_SIMD
    + RANK_AND_NEEDED
    + REFERENCE_CACHE
    + SHARED_ROW
    + PARALLEL_REFERENCES;
// Outer f64 tap vectors, f32 table offsets, SIMD offsets and
// ready/future-min arrays are bounded by output positions.
const POSITION_BYTES: usize = std::mem::size_of::<Vec<Tap>>()
    + 2 * std::mem::size_of::<usize>()
    + 4 * std::mem::size_of::<u32>();

/// The validated chain shared by the `f64` reference executor and the fast
/// executor (`fast_execute`): decoder region, resize input footprint, resize
/// output region, resize input/output sizes and filter.
#[derive(Clone, Copy)]
pub(crate) struct Prepared {
    pub source: Rect,
    pub footprint: Rect,
    pub resize: Rect,
    pub input: crate::geometry::Size,
    pub output: crate::geometry::Size,
    pub filter: Filter,
}

pub(crate) fn prepare(
    graph: &Graph,
    target: NodeId,
    source_node: NodeId,
    decoder: &dyn DecodeSource,
    request: Rect,
) -> Result<Prepared, Error> {
    let stages = crate::plan::plan_region(graph, target, request)?;
    let first = stages.first().ok_or(Error::UnknownNode)?;
    let source = graph.node(first.node)?;
    let info = decoder.info();
    if first.node != source_node
        || source.kind != NodeKind::DecoderSource
        || source.size != info.size
        || source.format != info.pixel_format()
        || source.semantics != info.semantics()
    {
        return Err(Error::SourceBindingMismatch);
    }
    if !matches!(info.layout, ChannelLayout::Rgb | ChannelLayout::Rgba) {
        return Err(Error::UnsupportedPixelOperation);
    }
    if !matches!(info.sample, SampleType::U8 | SampleType::F32) {
        return Err(Error::UnsupportedPixelOperation);
    }

    let mut linearized = false;
    let mut resized = None;
    let mut quantized = false;
    for (index, step) in stages.iter().enumerate().skip(1) {
        match graph.node(step.node)?.kind {
            NodeKind::Crop { .. } => {}
            NodeKind::ToLinearSrgb { .. } if !linearized && resized.is_none() => {
                linearized = true;
            }
            NodeKind::Resize {
                domain: ResizeDomain::WorkingLinear(filter),
                ..
            } if linearized && resized.is_none() => {
                resized = Some((index, filter));
            }
            NodeKind::ToSrgb8 { .. } if resized.is_some() && !quantized => {
                quantized = true;
            }
            _ => return Err(Error::UnsupportedPixelOperation),
        }
    }
    let (index, filter) = resized.ok_or(Error::UnsupportedPixelOperation)?;
    if !linearized || !quantized {
        return Err(Error::UnsupportedPixelOperation);
    }
    if graph.node(target)?.format != PixelFormat::InterleavedU8(info.layout)
        || graph.node(target)?.semantics.color != ColorEncoding::Cicp([1, 13, 0, 1])
    {
        return Err(Error::PixelFormatMismatch);
    }
    let resize = stages[index];
    let foot = stages[index - 1];
    Ok(Prepared {
        source: first.region,
        footprint: foot.region,
        resize: resize.region,
        input: graph.node(foot.node)?.size,
        output: graph.node(resize.node)?.size,
        filter,
    })
}

/// Reserve a conservative upper bound for resize tap and scheduling storage
/// before `plan_region` constructs even its first temporary tap vector.
/// Retaining the reservation through execution also covers the row-plan
/// metadata that lives alongside the pixel buffers. Allocator overhead,
/// thread stacks, graph nodes, channels and codec memory are excluded.
pub(crate) fn reserve_resize_plan(
    graph: &Graph,
    target: NodeId,
    request: Rect,
    budget: &MemoryBudget,
) -> Result<ExternalReservation, Error> {
    if !request.fits(graph.node(target)?.size) {
        return Err(Error::OutOfBounds);
    }
    let mut current = target;
    let mut resize = None;
    loop {
        let node = graph.node(current)?;
        current = match node.kind {
            NodeKind::ToLinearSrgb { input }
            | NodeKind::ToSrgb8 { input }
            | NodeKind::Crop { input, .. } => input,
            NodeKind::Resize {
                input,
                domain: ResizeDomain::WorkingLinear(filter),
            } => {
                if resize.is_some() {
                    return Err(Error::UnsupportedPixelOperation);
                }
                resize = Some((graph.node(input)?.size, node.size, filter));
                input
            }
            NodeKind::Resize { .. } => return Err(Error::UnsupportedPixelOperation),
            NodeKind::Synthetic | NodeKind::Planar10Source | NodeKind::DecoderSource => break,
        };
    }
    let (input, output, filter) = resize.ok_or(Error::UnsupportedPixelOperation)?;
    let bytes =
        resize_plan_reservation_bytes(input, output, request.width, request.height, filter)?;
    budget.reserve_external(bytes)
}

/// Conservative upper bound reserved by [`reserve_resize_plan`] for resize tap
/// and scheduling storage.
pub(crate) fn resize_plan_reservation_bytes(
    input: crate::geometry::Size,
    output: crate::geometry::Size,
    request_width: u32,
    request_height: u32,
    filter: Filter,
) -> Result<usize, Error> {
    let x = tap_entry_bound(input.width, output.width, request_width, filter)?;
    let y = tap_entry_bound(input.height, output.height, request_height, filter)?;
    let positions = usize::try_from(u64::from(request_width) + u64::from(request_height) + 2)
        .map_err(|_| Error::GeometryOverflow)?;
    x.checked_add(y)
        .and_then(|entries| entries.checked_mul(ENTRY_BYTES))
        .and_then(|entries| {
            positions
                .checked_mul(POSITION_BYTES)
                .and_then(|slots| entries.checked_add(slots))
        })
        .ok_or(Error::GeometryOverflow)
}

pub(crate) fn tap_entry_bound(
    input: u32,
    output: u32,
    count: u32,
    filter: Filter,
) -> Result<usize, Error> {
    let ratio = u64::from(input).div_ceil(u64::from(output)).max(1);
    let span = ratio
        .checked_mul(match filter {
            Filter::Area => 1,
            Filter::Lanczos3 => 6,
        })
        .and_then(|value| value.checked_add(4))
        .ok_or(Error::GeometryOverflow)?
        .min(u64::from(input));
    let total = span
        .checked_mul(u64::from(count))
        .ok_or(Error::GeometryOverflow)?;
    usize::try_from(total).map_err(|_| Error::GeometryOverflow)
}

fn sample_rgba(
    source: DecodedRow<'_>,
    pixel: usize,
    channels: usize,
    color: &ColorEncoding,
) -> Result<[f64; 4], Error> {
    let index = pixel.checked_mul(channels).ok_or(Error::GeometryOverflow)?;
    let component = |channel: usize| match source {
        DecodedRow::U8(row) => f64::from(row[index + channel]) / 255.0,
        DecodedRow::F32(row) => f64::from(row[index + channel]),
    };
    let rgb = [component(0), component(1), component(2)];
    if channels == 4 {
        let premultiplied = decode_straight_to_premultiplied_linear_srgb(color, rgb, component(3))?;
        Ok([
            premultiplied.rgb[0],
            premultiplied.rgb[1],
            premultiplied.rgb[2],
            premultiplied.alpha,
        ])
    } else {
        let linear = decode_to_linear_srgb(color, rgb)?;
        Ok([linear.rgb[0], linear.rgb[1], linear.rgb[2], 1.0])
    }
}

/// The oracle's final quantization at any depth (`max = 2^depth - 1`; 255
/// for sRGB8, where every value is the former 8-bit code bit for bit).
fn final_rgba(
    acc: [f64; 4],
    opaque: bool,
    max: u16,
    output_transfer: crate::hdr::OutputTransfer,
    flatten_bg: Option<[f64; 3]>,
) -> Result<[u16; 4], Error> {
    if acc.iter().any(|sample| !sample.is_finite()) {
        return Err(Error::NonFinitePixelSample);
    }
    if !opaque && let Some(bg) = flatten_bg {
        if output_transfer != crate::hdr::OutputTransfer::Srgb {
            return Err(Error::HdrTransfer);
        }
        let rgb = composite_premultiplied_f64(acc, bg)?;
        return Ok([
            encode_linear_srgb(rgb[0], max)?,
            encode_linear_srgb(rgb[1], max)?,
            encode_linear_srgb(rgb[2], max)?,
            max,
        ]);
    }
    let alpha = if opaque { 1.0 } else { acc[3].clamp(0.0, 1.0) };
    let mut rgba = [0_u16; 4];
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        rgba[3] = (alpha * f64::from(max)).round() as u16;
    }
    // ADR-0014: an output pixel whose alpha *code* is zero is transparent
    // black. Dividing by a tiny but nonzero alpha would emit arbitrary RGB
    // behind an invisible pixel and make fast paths disagree at random.
    if rgba[3] != 0 {
        for channel in 0..3 {
            let linear = acc[channel] / alpha;
            rgba[channel] = match output_transfer {
                crate::hdr::OutputTransfer::Srgb => encode_linear_srgb(linear, max)?,
                crate::hdr::OutputTransfer::Pq => {
                    crate::hdr::encode_linear_hdr(linear, crate::hdr::HdrTransfer::Pq, max)?
                }
                crate::hdr::OutputTransfer::Hlg => {
                    crate::hdr::encode_linear_hdr(linear, crate::hdr::HdrTransfer::Hlg, max)?
                }
            };
        }
    }
    Ok(rgba)
}

/// [`execute_quality`] at 8 bits, the M1 sRGB8 contract.
#[cfg(test)] // The 8-bit contract of the executor tests.
pub(crate) fn execute_quality_srgb8(
    graph: &Graph,
    target: NodeId,
    bound_source: NodeId,
    source: &mut dyn DecodeSource,
    requested: Rect,
    budget: &MemoryBudget,
    sink: impl FnMut(u32, &[u8]) -> Result<(), Error>,
) -> Result<QualityReport, Error> {
    execute_quality(
        graph,
        target,
        bound_source,
        source,
        requested,
        budget,
        EIGHT,
        crate::output_depth::eight_bit_sink(sink),
    )
}

/// Exact peak bytes of horizontal `f64` rows `execute_quality` will hold
/// simultaneously in `cache` during `DecodeSource::read_region`.
fn peak_quality_cache_bytes(
    needed: &[u32],
    lines: &[Vec<Tap>],
    future_min_source: &[u32],
    width_components: usize,
) -> Result<usize, Error> {
    let mut peak_cached_rows = 0_usize;
    let mut cached_start = 0_usize;
    let mut cached_end = 0_usize;
    let mut sim_out = 0_usize;
    for &semantic_y in needed {
        cached_end += 1;
        peak_cached_rows = peak_cached_rows.max(cached_end - cached_start);
        while sim_out < lines.len()
            && lines[sim_out]
                .last()
                .is_some_and(|tap| tap.index <= semantic_y)
        {
            sim_out += 1;
            let earliest_future = future_min_source[sim_out];
            while cached_start < cached_end && needed[cached_start] < earliest_future {
                cached_start += 1;
            }
        }
    }
    width_components
        .checked_mul(std::mem::size_of::<f64>())
        .and_then(|row_bytes| peak_cached_rows.checked_mul(row_bytes))
        .ok_or(Error::GeometryOverflow)
}

/// A scanline sink is borrowed and non-retaining. Cancelling the sink
/// propagates out immediately and releases all managed row reservations.
/// The output has `depth` bits per sample (8 to 16): 8-bit rows are `u8`,
/// deeper rows `u16` scaled to `0..=2^depth - 1` (ADR-0021, amendment of
/// 2026-11-15).
#[cfg(test)]
#[allow(clippy::too_many_arguments)] // The graph binding, budget, depth and sink.
pub(crate) fn execute_quality(
    graph: &Graph,
    target: NodeId,
    bound_source: NodeId,
    source: &mut dyn DecodeSource,
    requested: Rect,
    budget: &MemoryBudget,
    depth: u8,
    sink: impl FnMut(u32, OutputRow<'_>) -> Result<(), Error>,
) -> Result<QualityReport, Error> {
    execute_quality_with_transfer(
        graph,
        target,
        bound_source,
        source,
        requested,
        budget,
        depth,
        crate::hdr::OutputTransfer::Srgb,
        None,
        None,
        None,
        sink,
    )
}

#[allow(clippy::too_many_lines)] // Separate planning and sink lifetime are explicit here.
#[allow(clippy::too_many_arguments)] // The graph binding, budget, depth, transfer, sharpen, composite, flatten and sink.
pub(crate) fn execute_quality_with_transfer(
    graph: &Graph,
    target: NodeId,
    bound_source: NodeId,
    source: &mut dyn DecodeSource,
    requested: Rect,
    budget: &MemoryBudget,
    depth: u8,
    output_transfer: crate::hdr::OutputTransfer,
    sharpen: Option<SharpenOptions>,
    composite: Option<&CompositePlanF64>,
    flatten: Option<FlattenOptions>,
    mut sink: impl FnMut(u32, OutputRow<'_>) -> Result<(), Error>,
) -> Result<QualityReport, Error> {
    if !(EIGHT..=MAX_DEPTH).contains(&depth) {
        return Err(Error::InvalidEncodeOptions);
    }
    if flatten.is_some() && output_transfer != crate::hdr::OutputTransfer::Srgb {
        return Err(Error::HdrTransfer);
    }
    let flatten_bg = flatten.map(FlattenOptions::linear_rgb_f64);
    let max = max_code(depth);
    let info = source.info().clone();
    let _plan_reservation = reserve_resize_plan(graph, target, requested, budget)?;
    let plan = prepare(graph, target, bound_source, source, requested)?;
    if info.layout == ChannelLayout::Rgba && info.alpha != AlphaMode::Straight {
        return Err(Error::UnsupportedAlphaMode);
    }
    if info.layout == ChannelLayout::Rgb && info.alpha != AlphaMode::Opaque {
        return Err(Error::UnsupportedAlphaMode);
    }
    let channels = usize::from(info.layout.channels());
    let output_width = usize::try_from(requested.width).map_err(|_| Error::GeometryOverflow)?;
    let width_components = output_width.checked_mul(4).ok_or(Error::GeometryOverflow)?;
    let source_width = usize::try_from(plan.source.width).map_err(|_| Error::GeometryOverflow)?;
    let source_components = source_width
        .checked_mul(channels)
        .ok_or(Error::GeometryOverflow)?;

    let mut columns =
        try_vec(usize::try_from(requested.width).map_err(|_| Error::GeometryOverflow)?)?;
    for offset in 0..requested.width {
        let x = plan
            .resize
            .x
            .checked_add(offset)
            .ok_or(Error::GeometryOverflow)?;
        columns.push(taps(plan.input.width, plan.output.width, x, plan.filter)?);
    }
    let mut lines =
        try_vec(usize::try_from(requested.height).map_err(|_| Error::GeometryOverflow)?)?;
    for offset in 0..requested.height {
        let y = plan
            .resize
            .y
            .checked_add(offset)
            .ok_or(Error::GeometryOverflow)?;
        lines.push(taps(plan.input.height, plan.output.height, y, plan.filter)?);
    }
    let needed_capacity = lines.iter().try_fold(0_usize, |sum, row| {
        sum.checked_add(row.len()).ok_or(Error::GeometryOverflow)
    })?;
    let mut needed: Vec<u32> = try_vec(needed_capacity)?;
    needed.extend(lines.iter().flat_map(|row| row.iter().map(|tap| tap.index)));
    needed.sort_unstable();
    needed.dedup();

    // Lanczos can have exact zero crossings: the smallest *nonzero* source
    // tap need not increase monotonically with the destination row. Retain
    // each row until no remaining output row can reference it, rather than
    // only checking the immediately following row.
    let mut future_min_source = try_filled_vec(
        lines.len().checked_add(1).ok_or(Error::GeometryOverflow)?,
        u32::MAX,
    )?;
    for index in (0..lines.len()).rev() {
        let earliest = lines[index].first().ok_or(Error::PlanInvariant)?.index;
        future_min_source[index] = earliest.min(future_min_source[index + 1]);
    }

    let mut output = OutputBuffer::allocate(depth, width_components, budget)?;
    let mut sharpen_state = if let Some(sharpen_opts) = sharpen {
        let stream = QualitySharpenStream::new(
            width_components,
            lines.len(),
            requested.y,
            sharpen_opts,
            info.layout == ChannelLayout::Rgba,
            budget,
        )?;
        let resized_row = budget.allocate_typed::<f64>(width_components)?;
        Some((stream, resized_row))
    } else {
        None
    };
    let mut composite_row = if composite.is_some() {
        Some(budget.allocate_typed::<f64>(width_components)?)
    } else {
        None
    };
    let downstream_headroom =
        peak_quality_cache_bytes(&needed, &lines, &future_min_source, width_components)?;
    let mut cache: VecDeque<CachedRow> = VecDeque::new();
    cache
        .try_reserve_exact(needed.len())
        .map_err(|_| Error::AllocationFailed)?;
    let mut output_rows = 0_usize;
    let mut decoded_rows = 0_u32;
    let mut expected_y = plan.source.y;
    let mut transform_time = Duration::ZERO;
    let read_started = Instant::now();
    source.set_downstream_headroom(downstream_headroom);
    let report = source.read_region(plan.source, budget, &mut |decoder_y, row| {
        let row_started = Instant::now();
        if decoder_y != expected_y
            || row.len() != source_components
            || row.sample_type() != info.sample
        {
            return Err(Error::IncompleteDecoderOutput);
        }
        decoded_rows += 1;
        expected_y = expected_y.checked_add(1).ok_or(Error::GeometryOverflow)?;
        let semantic_y = decoder_y
            .checked_sub(plan.source.y)
            .and_then(|n| n.checked_add(plan.footprint.y))
            .ok_or(Error::GeometryOverflow)?;
        if needed.binary_search(&semantic_y).is_ok() {
            let mut horizontal = budget.allocate_typed::<f64>(width_components)?;
            for (col, weights) in columns.iter().enumerate() {
                for tap in weights {
                    let source_x = usize::try_from(
                        tap.index
                            .checked_sub(plan.footprint.x)
                            .ok_or(Error::PlanInvariant)?,
                    )
                    .map_err(|_| Error::GeometryOverflow)?;
                    let pixel = sample_rgba(row, source_x, channels, &info.semantics().color)?;
                    for (channel, sample) in pixel.iter().enumerate() {
                        horizontal.as_mut_slice()[col * 4 + channel] += sample * tap.weight;
                    }
                }
            }
            cache.push_back(CachedRow {
                y: semantic_y,
                samples: horizontal,
            });
        }

        while output_rows < lines.len()
            && lines[output_rows]
                .last()
                .is_some_and(|tap| tap.index <= semantic_y)
        {
            let taps_y = &lines[output_rows];
            if let Some((ref mut sharpen_stream, ref mut resized_row)) = sharpen_state {
                let row_buf = resized_row.as_mut_slice();
                for col in 0..output_width {
                    let mut acc = [0.0_f64; 4];
                    for tap in taps_y {
                        let data = cache
                            .iter()
                            .find(|row| row.y == tap.index)
                            .ok_or(Error::PlanInvariant)?;
                        for (channel, value) in acc.iter_mut().enumerate() {
                            *value += data.samples.as_slice()[col * 4 + channel] * tap.weight;
                        }
                    }
                    row_buf[col * 4..col * 4 + 4].copy_from_slice(&acc);
                }
                let opaque = info.layout == ChannelLayout::Rgb;
                sharpen_stream.push_row(
                    output_rows,
                    resized_row.as_slice(),
                    |out_y, sharp_row| {
                        let row_to_quantize = if let Some(comp) = composite
                            && comp.row_has_overlap(out_y)
                        {
                            let Some(buf) = &mut composite_row else {
                                return Err(Error::PlanInvariant);
                            };
                            buf.as_mut_slice().copy_from_slice(sharp_row);
                            comp.blend_row(out_y, opaque, buf.as_mut_slice())?;
                            buf.as_slice()
                        } else {
                            sharp_row
                        };
                        for (col, acc) in row_to_quantize.as_chunks::<4>().0.iter().enumerate() {
                            let pixel = final_rgba(*acc, opaque, max, output_transfer, flatten_bg)?;
                            match &mut output {
                                OutputBuffer::U8(bytes) => {
                                    for (out, code) in bytes.as_mut_slice()[col * 4..col * 4 + 4]
                                        .iter_mut()
                                        .zip(pixel)
                                    {
                                        *out = u8::try_from(code)
                                            .map_err(|_| Error::IncompleteOutput)?;
                                    }
                                }
                                OutputBuffer::U16(samples) => {
                                    samples.as_mut_slice()[col * 4..col * 4 + 4]
                                        .copy_from_slice(&pixel);
                                }
                            }
                        }
                        sink(out_y, output.row())
                    },
                )?;
            } else {
                let out_y = requested.y
                    + u32::try_from(output_rows).map_err(|_| Error::GeometryOverflow)?;
                let opaque = info.layout == ChannelLayout::Rgb;
                if let Some(comp) = composite
                    && comp.row_has_overlap(out_y)
                {
                    let Some(buf) = &mut composite_row else {
                        return Err(Error::PlanInvariant);
                    };
                    let row_buf = buf.as_mut_slice();
                    for col in 0..output_width {
                        let mut acc = [0.0_f64; 4];
                        for tap in taps_y {
                            let data = cache
                                .iter()
                                .find(|row| row.y == tap.index)
                                .ok_or(Error::PlanInvariant)?;
                            for (channel, value) in acc.iter_mut().enumerate() {
                                *value += data.samples.as_slice()[col * 4 + channel] * tap.weight;
                            }
                        }
                        row_buf[col * 4..col * 4 + 4].copy_from_slice(&acc);
                    }
                    comp.blend_row(out_y, opaque, row_buf)?;
                    for (col, acc) in row_buf.as_chunks::<4>().0.iter().enumerate() {
                        let pixel = final_rgba(*acc, opaque, max, output_transfer, flatten_bg)?;
                        match &mut output {
                            OutputBuffer::U8(bytes) => {
                                for (out, code) in bytes.as_mut_slice()[col * 4..col * 4 + 4]
                                    .iter_mut()
                                    .zip(pixel)
                                {
                                    *out =
                                        u8::try_from(code).map_err(|_| Error::IncompleteOutput)?;
                                }
                            }
                            OutputBuffer::U16(samples) => {
                                samples.as_mut_slice()[col * 4..col * 4 + 4]
                                    .copy_from_slice(&pixel);
                            }
                        }
                    }
                } else {
                    for col in 0..output_width {
                        let mut acc = [0.0_f64; 4];
                        for tap in taps_y {
                            let data = cache
                                .iter()
                                .find(|row| row.y == tap.index)
                                .ok_or(Error::PlanInvariant)?;
                            for (channel, value) in acc.iter_mut().enumerate() {
                                *value += data.samples.as_slice()[col * 4 + channel] * tap.weight;
                            }
                        }
                        let pixel = final_rgba(acc, opaque, max, output_transfer, flatten_bg)?;
                        match &mut output {
                            OutputBuffer::U8(bytes) => {
                                for (out, code) in bytes.as_mut_slice()[col * 4..col * 4 + 4]
                                    .iter_mut()
                                    .zip(pixel)
                                {
                                    *out =
                                        u8::try_from(code).map_err(|_| Error::IncompleteOutput)?;
                                }
                            }
                            OutputBuffer::U16(samples) => {
                                samples.as_mut_slice()[col * 4..col * 4 + 4]
                                    .copy_from_slice(&pixel);
                            }
                        }
                    }
                }
                sink(out_y, output.row())?;
            }
            output_rows += 1;
            let earliest_future = future_min_source[output_rows];
            while cache.front().is_some_and(|row| row.y < earliest_future) {
                cache.pop_front();
            }
        }
        // Errors abort the whole run, so only the successful path is timed.
        transform_time += row_started.elapsed();
        Ok(())
    });
    source.set_downstream_headroom(0);
    let report = report?;
    let source_time = read_started.elapsed().saturating_sub(transform_time);

    if decoded_rows != plan.source.height
        || output_rows != lines.len()
        || report.rows != u64::from(decoded_rows)
        || sharpen_state
            .as_ref()
            .is_some_and(|(stream, _)| stream.emitted() != lines.len())
    {
        return Err(Error::IncompleteDecoderOutput);
    }
    Ok(QualityReport {
        decoder: report,
        output_rows: u64::try_from(output_rows).map_err(|_| Error::GeometryOverflow)?,
        decoder_requests: 1,
        peak_engine_managed_bytes: budget.snapshot().peak,
        explicit_full_frame_intermediates: 0,
        transform_threads: 1,
        used_kernels: false,
        source_time,
        transform_time,
    })
}

#[cfg(test)]
mod plan_bound_tests {
    use super::*;

    #[test]
    fn tap_bound_covers_real_spans_for_both_filters() {
        for filter in [Filter::Area, Filter::Lanczos3] {
            for input in 1..=32 {
                for output in 1..=32 {
                    let actual: usize = (0..output)
                        .map(|at| {
                            let taps = taps(input, output, at, filter).unwrap();
                            usize::try_from(
                                taps.last().unwrap().index - taps.first().unwrap().index + 1,
                            )
                            .unwrap()
                        })
                        .sum();
                    assert!(
                        actual <= tap_entry_bound(input, output, output, filter).unwrap(),
                        "input={input} output={output} filter={filter:?}"
                    );
                }
            }
        }
    }
}
