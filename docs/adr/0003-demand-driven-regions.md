# ADR-0003: Model demand as regions with explicit dependencies

- **Status:** Accepted
- **Date:** 2026-10-31
- **Last reviewed:** 2026-12-03
- **Supersedes:** None
- **Related:** [0002](0002-semantic-graph-and-planner.md), [0004](0004-buffer-ownership-and-budget.md)

## Context

Decoders and operations expose different natural units: scanlines, rectangular regions, group- or cell-aligned blocks, and sometimes full frames. A fixed tile size or universal scanline abstraction can accidentally force wasted work. Resampling and blur also require input footprints larger than their requested output regions.

## Decision

Investigate output-driven **rectangular regions** with operators able to map an output request to source footprints, including halos, alignment, orientation and filter boundary behavior. Use logical regions in the graph; choose **physical** work units (scanline windows, codec groups, larger CPU regions or device workloads) in the planner/executor.

Important distinctions:

- *Cropped output* is not synonymous with *partial decode*.
- *Progressive preview* is not synonymous with *final-quality downsample*.
- A format's theoretical region support is not the same as the decoder API's usable capability.
- Some transforms or encoders require full-image state. Expose an **explicit materialization/fallback** instead of claiming universal streaming.

Cache only when reuse justifies its cost. Respect an overall work/memory budget to avoid multiplying halos or redundant decode work under concurrent consumers.

## Consequences

+ Enables codec-specific granularity while retaining a codec-neutral semantic contract.
+ Avoids unnecessary pixel reconstruction when an adapter can honor region requests.
- Requires careful source-coordinate math, edge policies and dependency tracking.
- Overlapping regions can increase work without appropriate scheduling or reuse.

## Alternatives considered

- **Fixed 256x256 tiles:** convenient but binds the engine to one physical geometry.
- **Only forward scanlines:** ideal for simple operations but obstructs general ROI and repeated consumers.
- **Always materialize:** greatly simplifies dependencies at prohibitive memory-traffic costs for some workloads.

## Validation

Synthetic tests for noninteger scaling, filter halos, edge handling, orientation and intersecting output requests. Track requested vs. actually decoded pixels, copies and cached regions. Use a decoder whose API demonstrably supports ROI to validate avoided work rather than just cropped output.

## Review when

Dependency mapping or overlap bookkeeping consistently dominates simple pipelines, or decoder APIs make region selection impractical across targeted formats.

## Experiment: scanline-shaped work units (2026-10-31)

The current scheduler requests **one output row at a time**, then performs backward region mapping for that row. A crop translates coordinates without copying. Bilinear resize computes the exact bounding rectangle of its two horizontal and vertical sample neighbors, with clamping at source edges. A separate upstream footprint is calculated for each row. This prevents an extreme vertical downscale from inadvertently requesting all intervening source rows, which would happen if an entire output frame were mapped to one source bounding rectangle.

This is deliberately **not** a fixed scanline architecture contract: the logical primitive remains a rectangle, and future workers may choose larger work units or multiple disjoint input spans. Horizontally sparse accesses are currently represented by one conservative bounding rectangle; they occur only in this bilinear experiment, not with the pipeline's filters (see [2026-12-03](#2026-12-03-sparse-horizontal-footprints-save-no-work-issue-46)). Full-frame fallback (`DecodeAccess::FullFrameFallback`) and the Lanczos3 and Area filters are implemented; rotation is applied source-side (ADR-0019) and JPEG group alignment happens inside the codec adapter. Not implemented: repeated-ROI caching and multiple disjoint input spans per row.

**New tests:** very tall synthetic input and a severe vertical downscale request at most two source rows per output row for a single bilinear resize.

## Amendment log

- 2026-10-31 — Initial proposal.
- 2026-10-31 — Added a bounded scalar vertical-slice experiment; unresolved contracts remain explicitly provisional.
- 2026-11-12 — Requested versus decoded regions, overfetch and the absence of a filter halo beyond the crop are now reported and tested (ADR-0012).
- 2026-11-26 — Finalized as a living record, owner decision: status Accepted; stale passages corrected in place, dropped decisions marked, open questions limited to open issues.
- 2026-12-03 — Sparse horizontal footprints measured (issue #46): Area and Lanczos3 weight every column of the crop at any downscale, so the pipeline keeps one contiguous span per row; the gap exists only in the bilinear experiment (section below).


## 2026-11-12: requested versus decoded regions are reported

The validation asked to track requested versus actually decoded pixels. Every
transcode now reports the executor's request, the codec request in stored
coordinates, the codec's output rectangle and lower bounds of its work
(`ProcessingReport::decoder_work`; [ADR-0012](0012-codec-source-contract.md)).
Facade tests across JPEG, WebP, both JPEG XL backends and AVIF show that a
cropped Lanczos3 resize requests exactly the crop (the filters clamp at its
edges, so there is no halo beyond it) in one decoder request that delivers each
row once. Halo duplication therefore does not occur in the current executors;
the overfetch that does occur is codec-side and is now visible. Bands with
duplicated halos remain rejected (ADR-0022).

## 2026-12-03: sparse horizontal footprints save no work (issue #46)

The region experiment noted that a horizontal footprint is one bounding
rectangle and that a sparse sampler would need fewer pixels. Issue #46 asked
for such a sparse footprint for extreme downscales. Measured on the current
code, the gap exists only in the bilinear experiment. The pipeline has no
column to skip:

- **Pipeline filters (Area, Lanczos3).** Both widen their support with the
  downscale ratio (`quality::TapGeometry`: a radius of 0.5 or 3 times the
  ratio), so the supports of neighboring output pixels meet (Area) or overlap
  (Lanczos3). The facade always requests full output rows, and for a full row
  the taps weight every column of the resize input:

  | Input → output columns | Columns in the footprint | Columns with a nonzero weight (Area, Lanczos3) |
  | --- | ---: | ---: |
  | 65,535 → 1 | 65,535 | 65,535, 65,535 |
  | 65,535 → 7 | 65,535 | 65,535, 65,535 |
  | 12,000 → 100 | 12,000 | 12,000, 12,000 |
  | 6,561 → 81 | 6,561 | 6,561, 6,561 |
  | 6,000 → 16 | 6,000 | 6,000, 6,000 |
  | 4,000 → 3 | 4,000 | 4,000, 4,000 |

  The contiguous footprint is therefore the exact set of columns read, and it
  is the crop. A 3,001-column crop reduced to 5 columns issues one decoder
  request for exactly the crop in both executors, with no overfetch at the
  source boundary. Through a transposing orientation those columns are stored
  rows, and the stored request covers all 3,001 of them. A partial output
  span, which the facade never requests, leaves at most four footprint
  columns unweighted with Lanczos3 (zero crossings that fall on whole
  columns, at most two on each side of the span; checked for every span of
  inputs up to 96 and outputs up to 12 columns) and none with Area.
- **Bilinear experiment (`execute` with `plan::bilinear_footprint`, test-only).**
  Its two-tap filter does not widen. Reducing 2,048 columns to 8 samples 16
  columns of each source row, while the bounding rectangle spans 1,794: the
  synthetic source generates 28,704 pixels for 256 sampled ones, 112 times
  as many. This Gray8 executor (ADR-0008) and the bilinear baselines of
  ADR-0013 and ADR-0014 are compiled for tests only; the facade cannot reach
  them.
- **Decoders.** The source contract takes one rectangle per request
  (ADR-0012), and no adapter can skip columns inside a row: JPEG returns an
  iMCU-aligned column span, WebP reconstructs full-width rows, JPEG XL and
  AVIF the full frame (ADR-0023, measured decoder work). A sparse request
  could only save work between decode and the horizontal resample, and those
  stages need every column.

**Decision.** Keep one contiguous horizontal span per row. Multiple disjoint
input spans per row stay unimplemented, because no pipeline stage would do
less work with them. Reducing the work of an extreme downscale is the separate
question of decoder-side scaling (ADR-0023 decision 3, issue #56).

**Evidence.** Column and pixel counts only, which do not depend on load; no
timing was taken. The counts are pinned by
`quality_tests::full_row_taps_weight_every_source_column_at_extreme_downscale`,
`quality_tests::partial_span_footprints_leave_at_most_four_columns_unweighted`,
`fast_execute_tests::extreme_downscale_requests_the_crop_and_weights_every_column_of_it`
and `tests::bilinear_experiment_generates_the_columns_between_its_samples`.

**Review when** the facade offers a resize whose filter support does not grow
with the ratio (nearest neighbor, or bilinear or bicubic without
antialiasing), or a decoder adapter can skip columns inside a row.
