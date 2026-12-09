# ADR-0023: Decode-side work, shrink-on-load and native layouts

- **Status:** Accepted (decisions 1–4 implemented; JPEG half-scale opt-in under decision 3, opt-in native AVIF YUV policy under decision 4 and [ADR-0046](0046-chroma-aware-native-avif-yuv-pipeline.md))
- **Date:** 2026-11-06
- **Last reviewed:** 2026-12-09
- **Supersedes:** None
- **Related:** [0011](0011-borrowed-planar-surface-contract.md), [0012](0012-codec-source-contract.md), [0014](0014-linear-srgb-straight-alpha.md), [0015](0015-typed-output-color-signals.md), [0016](0016-working-color-space-and-transform-boundaries.md), [0018](0018-optional-codec-and-cms-dependencies.md), [0019](0019-source-side-orientation.md), [0021](0021-working-precision-policy.md), [0022](0022-parallel-row-pipeline-and-engine.md), [0046](0046-chroma-aware-native-avif-yuv-pipeline.md), [codec capability audit](https://github.com/sebastian-software/ferrisma/blob/ca3c3b721b5889edfa06906e180bc39e853771ae/docs/research/2026-11-05-decode-scaling-and-encoder-capabilities.md), [M2 milestone](https://github.com/sebastian-software/ferrisma/blob/ca3c3b721b5889edfa06906e180bc39e853771ae/docs/milestones/M2-performance-architecture.md) work package 5

## Context

After work package 4 the transform takes 20 ms for a 24 Mpx JPEG on 20 cores; the decode stage is the largest stage that Ferrisma controls. The work-package-0 harness measured it on synthetic plasma images only (88 ms at 24 Mpx, 173 ms at 48 Mpx). The first real photograph in the measurements, a 4032×3024 phone JPEG with an ICC profile and EXIF orientation 6 (a quarter turn) (libavif test data), showed 154 ms for its decode stage at 12 Mpx, and a profile placed most of that outside the JPEG decoder: in the ICC adapter's `f32` output being decoded again per sample through the `f64` reference transfer function, in the moxcms transform itself, and in the orientation wrapper's full-region buffer and copies. Camera JPEGs nearly always carry an ICC profile, so this is the common case, not an edge case.

Verified facts from the [codec capability audit](https://github.com/sebastian-software/ferrisma/blob/ca3c3b721b5889edfa06906e180bc39e853771ae/docs/research/2026-11-05-decode-scaling-and-encoder-capabilities.md) and the code:

- **`zune-jpeg` 0.5.15** has runtime-detected AVX2 and NEON paths for IDCT, upsampling and color conversion behind its `x86` and `neon` features, which Ferrisma's `default-features = false` had turned off. It has no scaled (DCT-domain) decode, no region decode and no row-streaming output; adding scaled IDCT touches six places upstream, and entropy decoding is never saved.
- **libvips' shrink-on-load** sets `scale_denom` on libjpeg, but returns a shrink of 1 in linear mode because "libjpeg shrinks in Y (of YCbCr), not linear space" (`libvips/resample/thumbnail.c:547-575`). DCT-domain scaling is a gamma-domain low-pass; it does not satisfy Ferrisma's linear-light reference (ADR-0014, ADR-0021).
- **`jxl-oxide`** skips entropy decoding and transforms outside a region for VarDCT and plain modular frames, has no reduced-resolution render, and runs single-threaded without its `rayon` feature.
- **`avif-decode`/`rav1d`** decode with up to 32 threads and convert to a full RGB frame; AV1 has no reduced-resolution decode.
- **moxcms** (the `icc` feature) produced sRGB-encoded `f32`, which the executor then linearized again per sample. Its matrix-shaper path clamps to `[0, 1]`, so wide-gamut colors outside sRGB are clipped before resampling; that predates this ADR and is recorded here as a limitation.

## Decision

1. **The default path keeps full-resolution decode.** Linear-light resampling from full-resolution samples remains the default and the oracle's definition of the image, as in libvips' linear mode.
2. **Make the decode stage cheaper without changing what it means.**
   - JPEG decoding uses the workspace libjpeg-turbo port with its SIMD paths (the first reader, `zune-jpeg`, was dropped on 2026-11-11).
   - The ICC adapter converts to **linear-light sRGB** directly (sRGB primaries, identity transfer; reported as CICP `[1, 8, 0, 1]`, which is already the graph's working-space signal). The color contract treats that signal as transfer-ready, the reference executor decodes it with the identity, and the fast executor copies it. This removes an encode and a decode of the transfer curve per sample and their rounding.
   - Measure the orientation wrapper on real photographs before changing ADR-0019; a streaming path is possible for mirror-only orientations but not for rotations.
   - Take the per-row work of source wrappers off the thread that drives the decoder. A wrapper may hand its stateless per-row conversion to the executor (`DecodeSource::defer_conversion`, a `RowConversion`), which runs it where it linearizes the row, on the row-pipeline workers when parallel; the ICC adapter does this, and the reference executor keeps converting inside the adapter with the same function. The orientation wrapper gathers upright rows from its stored-order buffer in blocks on the transform threads and emits them in order. Both produce the same values as before for every thread count.
3. **Shrink-on-load requires an explicit quality policy.** `DecodeScaling::JpegHalf` (`--jpeg-shrink-on-load` in the CLI) permits half-size IDCT in the workspace libjpeg-turbo port (ADR-0025). It applies to even-sized sequential JPEGs with no explicit crop and a resolved whole-frame crop. Both upright axes must still downsample by at least 2× after the JPEG decode. The original upright frame determines output geometry, and the original size applies to the input pixel limit. The report distinguishes requested and achieved decode resolution for every adapter. Other cases decode at full resolution. The [2026-12-04 amendment](#2026-12-04-jpeg-half-scale-policy) records the evidence for offering only half-scale.
4. **JPEG XL threads and AVIF native layouts are measured before they are enabled.** The `jxl-oxide` threading half is moot (jxl-oxide left the runtime; `libjxl-rs` decode threading landed 2026-11-27 under issue #100). The opt-in native AVIF YUV policy is defined, implemented, and measured in [ADR-0046](0046-chroma-aware-native-avif-yuv-pipeline.md) (issue #57, 2026-12-08); the default path remains full-resolution linear-light RGB.

## Consequences

+ The common real-photo case (ICC-tagged JPEG) loses a full per-sample `powf` pass and a rounding step.
+ Linear-light sRGB becomes a first-class rendered signal, so a JPEG XL decoder that emits linear sRGB is now accepted too.
- The JPEG decoder runs the port's SIMD code; its output may differ from the scalar decoder by rounding (JPEG decoding is not bit-exact across implementations).
- The JPEG half-scale opt-in reduces the number of reconstructed samples before color conversion and orientation. It still parses the original JPEG entropy data. Comparisons must say which decode policy each side ran.
- The ICC matrix-shaper path now retains out-of-sRGB-gamut linear samples until final output quantization. LUT-profile behavior remains unchanged and has no extended-range guarantee.

## Alternatives considered

- **Shrink-on-load by default.** Rejected: it changes the image (gamma-domain low-pass before the linear-light filter) and would break the oracle contract silently.
- **libjpeg-turbo through FFI** for its scaled decode. Rejected under ADR-0018's dependency and `unsafe` policy for the core build.
- **Ask moxcms for sRGB-encoded 8-bit or 16-bit output** and use the 256-entry decode table. Cheaper than `f32` `powf`, but it quantizes before resampling; linear `f32` output avoids both costs.
- **Parallelize JPEG decode by restart intervals.** Possible only for files with restart markers, which most camera files lack; deferred.

## Validation

- The ICC adapter, fed a Display P3 profile written by moxcms, must match Ferrisma's own CSS Color 4 P3 to sRGB matrix within `2e-3` linear for both in-gamut and out-of-gamut values (test `cms::tests`). Independent LittleCMS profile and numeric fixtures also check signed and above-one output from the matrix-shaper path.
- All existing differential tests (ADR-0021) and orientation fixtures (ADR-0019) stay green.
- The deferred ICC conversion gives bit-identical rows to the adapter's own conversion, and the executor gives byte-identical output with the conversion deferred or not, on 1, 2 and 8 threads. The parallel gather matches the independent reference for all eight EXIF orientations, `u8` and `f32` rows, three crops and 1, 2, 3 and 8 threads, and cancels and fails with `live == 0`.
- Decode and total time of real photographs before and after, at low machine load, recorded in the M2 baseline. The decision is falsified if enabling the decoder's SIMD or the linear ICC output makes any measured case slower.

## Review when

A broader photo corpus supports quarter- or eighth-scale, or tests establish the pixel mapping and failure behavior for cropped, odd-sized or progressive JPEGs. Review again when moxcms changes its extended-range matrix-shaper or LUT behavior, or a real-photo corpus shows the orientation buffer as a dominant cost. The port replacements triggered earlier reviews on 2026-11-11 and 2026-11-15 (ADR-0018).

## Amendment log

- 2026-11-06 — Initial proposal: full-resolution decode stays the default; decoder SIMD and linear ICC output as meaning-preserving speedups; shrink-on-load only as an explicit, measured quality policy.
- 2026-11-06 — Decision 2 implemented and measured. `zune-jpeg` runs with `neon`/`x86`; the ICC adapter emits linear sRGB (`[1, 8, 0, 1]`), recognized by the color contract and both executors and checked against the reference P3 matrix (in-gamut worst `1.36e-4` linear; out-of-gamut values clamped by moxcms, as before); the orientation gather copies fixed-size pixels instead of calling `memmove` per pixel (ADR-0019). Before (`0612ccf`) and after, Apple M1 Ultra, best of five, all encoder and transform cores, speed 6, 1600 wide, machine load 5.3–5.6 from unrelated work:
- 2026-11-12 — The ICC adapter checks CICP beside the profile and the bounded ICC header; real-photograph LittleCMS evidence (#17, ADR-0016).

| image | decode ms before | decode ms after | total ms before | total ms after |
| --- | ---: | ---: | ---: | ---: |
| phone photo 4032×3024, ICC, EXIF orientation 6 (libavif test data), to 1600×1200 | 150 | 111 | 341 | 296 |
| flower photo 2268×1512 (libjxl test data) | 14 | 12 | 206 | 202 |
| synthetic 24 Mpx | 83 | 68 | 234 | 225 |
| synthetic 48 Mpx | 170 | 133 | 347 | 310 |

The real photo's decode stage still splits roughly into a third JPEG decoding, a quarter moxcms and the rest the orientation buffer (full-region copy); moxcms and the orientation run serially on the driver thread in front of the row pipeline, which is the next lever for real photographs. No measured case got slower. Decisions 3 (shrink-on-load as an opt-in policy, which needs a scaled IDCT in `zune-jpeg` through an upstream contribution or a fork) and 4 (`jxl-oxide` threads, native AVIF YUV) are open.
- 2026-11-06 — Corrected the test photo's orientation: `dog_exif_extended_xmp_icc.jpg` carries EXIF orientation 6 (a quarter turn), not 2, and the table above resized it to 1600×1200 rather than to its upright aspect.
- 2026-11-06 — Decision 2 extended and implemented: the ICC conversion runs on the row-pipeline workers (`RowConversion`, deferred by the fast executor), and the orientation gather runs in blocks of 16 rows on the transform threads with at most twice the thread count of blocks in flight. A timing split of the old build on the dog photo, under load, put its decode stage at about 63 ms for `zune-jpeg`, 18 ms for the rotation gather, 34 ms for moxcms and 30 ms for the driver's row handoff, all on one thread. AVIF output is byte-identical to `526e752` for the dog photo (full frame and a crop, 1, 3 and all transform threads, and `--reference`) and for the flower photo. Before (`526e752`) and after, Apple M1 Ultra, best of five, all encoder and transform cores, speed 6:

| image | decode ms before | decode ms after | total ms before | total ms after | load |
| --- | ---: | ---: | ---: | ---: | ---: |
| phone photo 4032×3024, ICC, EXIF orientation 6, to 1600×2133 | 113 | 66 | 407 | 356 | 3.95 |
| flower photo 2268×1512 (no ICC, no orientation) | 12 | 12 | 193 | 198 | 5.79 |
| synthetic 24 Mpx | 70 | 68 | 220 | 216 | 5.79 |
| synthetic 48 Mpx | 135 | 134 | 309 | 308 | 7.17 |

The real photo's decode stage is now about the `zune-jpeg` decode itself, which is single-threaded. Inputs without ICC or orientation take the unchanged path; their differences are within the noise of the higher load during their runs (the flower's 5 ms are in the encoder, which this step does not touch).
- 2026-11-06 — Decision 3's scaled IDCT comes from a JPEG decoder port under ADR-0025 (libjpeg-turbo or jpegli, both with libjpeg's `scale_num`/`scale_denom`), not from a `zune-jpeg` contribution or fork; the fork stays only as a fallback. The policy itself (opt-in, reported, quality measured) is unchanged.
- 2026-11-10 — Corrected decision 2's ICC gamut limitation: enable moxcms 0.9.1's `extended_range` feature and `allow_extended_range_rgb_xyz` only for matrix-shaper RGB/XYZ sources without device-to-PCS LUT tags. The previous default clipped P3 blue at 1.0 instead of retaining approximately 1.098 linear; the changed regression failed before the option was set and now passes. Selected samples from CC0 Display P3 and Adobe-compatible ICC files and two independently generated variants agree with a LittleCMS 2.19 relative-colorimetric float transform within `8e-4` linear; the observed maximum was `6.54e-4`. U8 codes around the sRGB transfer knee agree within `1e-5` (observed maximum `1.12e-6`; fixture provenance and hashes in `tests/fixtures/icc/README.md`). LittleCMS reopens the exact ICC bytes consumed by the Rust test. The adapter's U8 and F32 row conversion, f32/f64 executor comparison, and deferred conversion on 1, 2, and 8 workers pass. This choice preserves moxcms's existing LUT/intent selection and adds no native CMS dependency; broader #17 real-image, arbitrary-LUT, and HDR evidence remains open. Re-evaluate if moxcms changes either branch or if the larger corpus exposes a mismatch.
- 2026-11-11 — The JPEG adapter now uses the workspace libjpeg-turbo-rs decoder's safe scanlines (ADR-0012). The earlier zune SIMD and timing evidence remains historical. Full-resolution decoding stays the default; the port's scaled-IDCT capability is not enabled in the engine, and no shrink-on-load quality policy has been accepted. The adapter requests horizontal crop and leading-row skip without claiming skipped entropy work. Re-evaluate with measured image quality, wall time, and process memory before using scaled decode.
- 2026-11-12 — Measured decoder work replaces inferred ROI savings: per-adapter counts, jxl-oxide group-skipping probes and corrected statements (issue #19).
- 2026-11-12 — Decode-side threads: `DecodeSource::set_decode_threads` lets a source use the resolved transform thread count where its samples do not depend on it; the AVIF source uses it for libavif's row-split YUV-to-RGB conversion (ADR-0031). Profiles, port-versus-C ratios and ranked decode-side fixes (JPEG Huffman inlining, ICC per-channel table, tiled orientation gather) are in the [engine performance analysis](../benchmarks/v1.0-engine-performance-analysis-2026-11-12.md); none of those proposals is adopted here.
- 2026-11-12 — **Confirmed by the owner on 2026-11-15** (amendment below; until then pending owner confirmation, to be reverted through the commit `perf(icc): evaluate 8-bit matrix-shaper profiles through a channel table` if rejected). The rendered-ICC conversion of 8-bit matrix-shaper input uses a 768-entry per-channel table built from moxcms's own single-channel outputs and checked against moxcms when built (issue #219; mechanism, scope and the exhaustive bound of 1.19e-7 linear over all 2^24 triplets for five profiles in ADR-0016). This is decision 2's meaning-preserving class only within that bound: a final rounding can flip (1 and 6 of 5,121,600 samples by one code in two 8-bit lossless checks), so the output bytes of this path may change. Interleaved A/B, synthetic 6000×4000 JPEG with an embedded profile to WebP 1600×1067, 7 repetitions, **indicative; loaded host** (load 13.6–14.9): transform stage on one thread 610.9 → 135.7 ms (sRGB v4 profile) and 611.4 → 136.0 ms (Display P3 v4); with all cores, where the conversion runs on the row workers, 16.8 → 11.1 ms of transform and 338.8 → 332.5 ms total. Managed peaks unchanged. Float input, LUT-based profiles and other paths stay on moxcms. Evidence: the [performance analysis](../benchmarks/v1.0-engine-performance-analysis-2026-11-12.md#applied-fixes-2026-11-12-evening).
- 2026-11-15 — Owner decision: the per-channel table for 8-bit matrix-shaper input (#219) is confirmed and stays; moxcms stays the CMS. The decision and the post-1.0 idea of a 10- and 12-bit table are recorded in [ADR-0016](0016-working-color-space-and-transform-boundaries.md) (section of 2026-11-12).

## 2026-11-12: measured decoder work (issue #19)

The decoder work of each transcode is now reported as requested, codec-output
and lower-bound work counts (ADR-0012). The measurements change or qualify
earlier statements in this ADR:

- **JPEG.** Every row is entropy-decoded for any request: whole skipped iMCU rows
  call the entropy decoder with discarded coefficients, and a progressive file
  decodes every scan at start. Reconstruction (IDCT, upsampling, color
  conversion) covers the requested rows of libjpeg's column crop plus partial
  iMCU and context rows that the API does not expose, and since 2026-11-12 one
  final iMCU row for tail validation (ADR-0012). Crop/skip therefore saves
  reconstruction, not entropy work. Scaled IDCT (shrink-on-load, #56) stays
  unselected.
- **jxl-oxide 0.12.6.** The Context said that jxl-oxide skips entropy decoding
  outside a region for VarDCT and modular frames. Byte-inversion probes on
  multi-group files support this in part. When every byte of pass group 1 of
  two 257×129 multi-group VarDCT files is inverted, a 200×129 crop away from
  that group renders identically, while the full frame and a crop over it change
  or fail. A single-TOC frame stores everything in one group, so a 4×4 crop
  still reads its bytes. Patches copy from a reference-only frame, and any crop
  reads that frame. Crops of files with noise and splines equal the full render
  pixel for pixel. These are probes on small libjxl test files, not a general
  guarantee, so the adapter reports only `AtLeast` the returned rectangle.
- **libjxl-rs, AVIF.** Full-frame reconstruction for every request, as declared.
  On a 6000×4000 AVIF the managed peak was 93.4 MB while maximum RSS was
  415–508 MB (indicative, loaded host): most AVIF decode memory is opaque to the
  budget.
- **WebP.** Both bitstreams reconstruct every row above the request at full
  width (ADR-0029). A low lossy crop can hold most of the frame in managed
  memory.

No filter halo is requested beyond the crop and no row is decoded twice
(ADR-0003). Timing and representative RSS on an unloaded host are deferred;
the counts above do not depend on load.

## 2026-11-12: ICC adapter limits observed (#17)

The ICC adapter (`src/cms.rs`) now runs ADR-0015's bounded header check before moxcms (moxcms 0.9.1 accepted a declared size beyond the data), and rejects HDR, unknown or contradicting CICP beside the profile (ADR-0016, 2026-11-12). Hostile inputs (empty, truncated, oversized declared size, overflowing tag count, out-of-range tag offsets, over 4 MiB) are controlled `UnsupportedColorEncoding` errors in `cms::tests`. A real photograph with a compact sRGB ICC v4 profile, and the same crop as Display P3 with 103 out-of-sRGB samples, match LittleCMS 2.19 within `8e-4` linear (`tests/icc_photo.rs`). Observed limits: matrix-shaper RGB profiles only; LUT-based profiles keep moxcms' default path with no extended-range or LittleCMS evidence; only relative colorimetric is compared; ICC-signalled alpha input is rejected (`UnsupportedInput`); one photograph, not a corpus.
- 2026-11-26 — Finalized as a living record, owner decision: status Accepted (decision 3 partly superseded by ADR-0025); stale passages corrected in place, dropped decisions marked, open questions limited to open issues.
- 2026-11-26 — `WebpSource` now implements `DecodeSource::set_decode_threads`, enabling `libwebp-rs`'s bit-identical multithreaded lossy decode (`Config::multithreaded(threads > 1)`) while keeping `threads <= 1` and batch workers single-threaded (issue #280; evidence in [ADR-0029](0029-webp-still-input.md)).
- 2026-11-27 — Remaining ICC `ChannelTable`/`GrayTable` optimizations (#219, [ADR-0016](0016-working-color-space-and-transform-boundaries.md)) and `OrientedSource` streaming/gather/thread-partitioning optimizations (#68, [ADR-0019](0019-source-side-orientation.md)). Interleaved A/B (5 repetitions, median, Apple M1 Ultra, macOS 27.2.1, load 9–11, `--webp-method=0`, all outputs byte-identical `EQ`) comparing `503007eb` vs `perf/epic-287-icc-and-orientation`:

| ICC case | open ms (B → A) | decode ms (B → A) | transform ms (B → A) | total ms (B → A) | managed MB (B → A) | max RSS MB (B → A) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 24 MP sRGB ICC (`paris-srgb.icc`), t=1 | 0.77 → 0.77 | 70.45 → 70.73 | 112.26 → 93.94 | 221.08 → 203.96 | 30.26 → 30.12 | 27.95 → 28.28 |
| 24 MP Display P3 ICC (`DisplayP3-v4.icc`), t=1 | 0.80 → 0.83 | 71.68 → 71.26 | 113.33 → 94.20 | 223.68 → 206.13 | 30.26 → 30.12 | 29.75 → 28.11 |
| 24 MP sRGB ICC, t=8 | 0.79 → 0.78 | 73.56 → 73.76 | 13.73 → 14.05 | 126.56 → 128.96 | 32.95 → 31.81 | 31.72 → 30.87 |
| 24 MP Gray ICC (`gray-gamma22.icc`), t=1 | 0.97 → 0.97 | 159.54 → 54.53 | 80.84 → 66.18 | 277.34 → 159.28 | 30.20 → 30.10 | 29.05 → 27.84 |
| 24 MP Gray ICC, t=8 | 0.97 → 0.93 | 158.10 → 54.60 | 28.77 → 9.38 | 224.77 → 102.53 | 31.47 → 31.43 | 30.39 → 29.95 |
| 64×64 Display P3 ICC, t=1 | 0.26 → 0.07 | 0.08 → 0.09 | 0.04 → 0.12 | 1.08 → 0.99 | 0.32 → 0.32 | 4.95 → 4.72 |
| 64×64 Gray ICC, t=1 | 0.38 → 0.38 | 0.07 → 0.05 | 0.03 → 0.03 | 1.11 → 1.13 | 0.32 → 0.32 | 4.77 → 4.78 |

In 10-image `Engine::transcode_batch` runs sharing one ICC profile (`examples/icc_orientation_bench.rs`, byte-identical to single-image `transcode`, batch-scoped `MemoryBudget`-backed cache accounting for `Vec` capacity, `Arc` headers, profile keys and lookup tables — never `moxcms` executors or ineligible LUT profiles — bounded by `batch_icc_cache_allowance` defaulting to `min(512 KiB, smallest_item_budget / 16)` on multi-item batches, observable via `ProcessingReport::batch_icc_cache_peak_bytes`, and dropped before returning so `Engine` retains 0 bytes between calls): `paris-420` + Display P3 (`403×302`, `t=1`) dropped aggregate `open` time from 1.76 ms (10 uncached calls) to 0.36 ms (batch); `1600×1200` + Display P3 (`t=1`) dropped `open` from 1.87 ms to 0.42 ms; `gray-gray-icc` (`t=1`) dropped `open` from 3.27 ms to 0.47 ms, total batch time 4.48 → 1.57 ms. Orientation 24–48 MP results are recorded in [ADR-0019](0019-source-side-orientation.md).
- 2026-11-27 — `JxlSource` now implements `DecodeSource::set_decode_threads`, wiring `ferrisma-jxl-decoder` to `libjxl-rs`'s `JxlThreadParallelRunner` when `threads > 1` (no runner is created for `threads <= 1`) with an atomic `RegionSink` for concurrent region callbacks, a ThreadSanitizer CI gate, and bit-identical output across thread counts (issue #100; benchmarks and RSS evidence in [ADR-0032](0032-jpeg-xl-workspace-decoder-input.md)).
- 2026-12-09 — Measured per-stage costs, decoder versions, and managed-versus-opaque process peak RSS boundaries across JPEG, WebP (lossy and lossless), AVIF (`dav1d` default and `libaom` reference), and JPEG XL (`libjxl-rs` default plus standalone `jxl-oxide 0.12.6` comparison) on native Apple M1 Ultra ([decoder-work-measurement-2026-12-09.md](../benchmarks/decoder-work-measurement-2026-12-09.md), closing issue #19). Supersedes stale 2026-11-12 statements on lossy WebP crop memory, AVIF default-decoder RSS, JPEG XL reader status/performance vs `jxl-oxide`, and JPEG decode threading; see [the 2026-12-09 section](#2026-12-09-native-decoder-stage-costs-and-managed-vs-opaque-rss-boundaries-issue-19).

## 2026-12-04: JPEG half-scale policy

The [JPEG thumbnail experiment](../benchmarks/jpeg-shrink-on-load-2026-12-02.md)
compared 1/2, 1/4 and 1/8 IDCT against full-resolution decode on two camera
photographs. Half-scale reduced pipeline time by 10–42% and scored 92.6 or
higher on SSIMULACRA2 across six thumbnails. The quarter- and eighth-scale
outputs lost more detail. At 1/8, the 24 MP landscape's 240×160 thumbnail
scored 80.9, and peak RSS stayed about 17 MiB despite the reduction in
Ferrisma's managed buffers. These scores describe the sampled photographs.

The initial opt-in uses half-scale. DCT scaling filters gamma-encoded samples
before color conversion, so its output can differ from the linear-light
reference. The two photographs cover an ICC-tagged camera image rotated
by EXIF and an untagged landscape, both at even dimensions. Crops, odd sizes
and progressive files keep full-resolution decode pending quality evidence
for those cases. A codec error uses the existing failure path.

`DecoderWork.crop` describes the original upright crop. `requested`,
`codec_request` and `codec_output` describe the achieved decode grid in
their respective coordinate frames. `entropy_rows` counts original stored
rows. The same managed budget covers the smaller scanline and orientation
buffers. `tests/jpeg_shrink.rs` exercises the admission boundary, orientation
and sizing, fallback, input limits and malformed input.

## 2026-12-08: opt-in native AVIF YUV policy (issue #57)

Decision 4's AVIF native-layout question is resolved by
[ADR-0046](0046-chroma-aware-native-avif-yuv-pipeline.md) and its
[benchmark record](../benchmarks/native-avif-yuv-2026-12-08.md). The default
pipeline stays linear-light RGB (`NativeYuvPolicy::Disabled`). Callers may
explicitly opt into `NativeYuvPolicy::GammaDomainStrict` or
`NativeYuvPolicy::GammaDomainOrFallback` (`--native-yuv=strict|fallback`) for
AVIF-to-AVIF crop-only passthrough and chroma-siting-aligned gamma-domain
planar resize, with `ProcessingReport::{native_yuv_policy, execution_path,
avoided_rgb_materialization_bytes}` reporting what actually ran.

## 2026-12-09: native decoder stage costs and managed vs opaque RSS boundaries (issue #19)

The [2026-12-09 decoder work and RSS record](../benchmarks/decoder-work-measurement-2026-12-09.md)
measures all workspace decoders at `ferrisma 0.2.0` (`ff17c197`) on a native
Apple M1 Ultra (`Mac13,2`, 20 cores, macOS 27.2.1 `arm64`, Rust
`1.100.0-nightly 5a2be9f5f`) across 12.19 MP full-frame, interior-crop,
crop+downscale, and downscale workloads derived from the committed camera
photograph. Timings were taken under concurrent background host load (1-minute
load `25.5–44.4`) and are indicative; work counts, managed peaks, and process
peak RSS boundaries are load-insensitive.

These measurements update four statements in the [2026-11-12 section](#2026-11-12-measured-decoder-work-issue-19)
and historical notes while leaving the 2026-11-12 historical text intact:

- **Lossy WebP crop memory (supersedes 2026-11-12 remark).** The 2026-11-12
  section noted that a low lossy WebP crop "can hold most of the frame in
  managed memory." Since 2026-11-30 ([ADR-0029](0029-webp-still-input.md)),
  `WebpSource` uses `decode_lossy_rows` (packed-row callback): on a 12.19 MP
  quarter-area interior crop (`y = 1008..3024` → `756×1008`), managed peak
  drops from `52.37` to `20.21 MiB` and process peak RSS drops from `48.02` to
  `22.23 MiB` (−54%), while `decoder_work` still honestly reports full-width
  reconstruction (`0..3032`). Lossless VP8L crops still carry an opaque
  full-frame ARGB canvas (`19.98 MiB` managed vs `76.81 MiB` RSS;
  `webp-lossless-vp8l-frame` estimate `58.39 MiB`).
- **AVIF default-decoder opaque RSS (supersedes 2026-11-12 `libaom`-only
  note).** Since 2026-11-22 the default AVIF decoder is `ferrisma-dav1d 0.2.0`
  (`dav1d 1.5.4`), with `ferrisma-libaom 0.2.0` (`libaom 3.15.2`) selectable
  via `--avif-decoder=libaom`. Both report identical `FullFrameFallback` work
  counts, byte-identical output, and flat RSS across full and crop, but `dav1d`
  reduces 12.19 MP 8-bit 4:2:0 process RSS from `213.19 MiB` (`+160.83 MiB`
  opaque gap) to `73.44 MiB` (`+21.08 MiB` opaque gap) and scales `286.9 →
  128.0 ms` at `t=4`.
- **JPEG XL reader status and `libjxl-rs` vs `jxl-oxide` (updates 2026-11-12
  and issue #19 context).** `jxl-oxide 0.12.6` left the runtime on 2026-11-15
  (dev-dependency only); workspace `libjxl-rs` (`ferrisma-jxl-decoder` /
  `ferrisma-libjxl 0.2.0`) is the sole engine reader ([ADR-0032](0032-jpeg-xl-workspace-decoder-input.md),
  [ADR-0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md)).
  With NEON SIMD dispatch, streaming region callbacks, and
  `JxlThreadParallelRunner`, `libjxl-rs` is now faster and lower-RSS than
  `jxl-oxide 0.12.6` on single-threaded full frames (`340.8 vs 559.2 ms` and
  `172.5 vs 300.0 MiB` VarDCT; `697.4 vs 1,031.2 ms` and `159.4 vs 166.1 MiB`
  lossless). Single-threaded `jxl-oxide` remains faster on quarter crops via
  256×256 group skipping (`203.9 vs 317.4 ms` VarDCT; `276.7 vs 518.1 ms`
  lossless), while `libjxl-rs` uses 54–68% less RSS (`69.4` / `53.2 MiB`) and
  beats single-threaded `jxl-oxide` in both time and RSS at `t=4` (`146.1 ms /
  72.6 MiB` VarDCT; `173.8 ms / 62.8 MiB` lossless). Through the CLI, crop
  retention reduces process RSS by 57–61% (`183.5 → 78.9 MiB` VarDCT; `167.4 →
  64.8 MiB` lossless) while still reporting full-frame reconstruction.
- **JPEG opaque floor, shrink-on-load, and parallel decode.** Baseline
  `ferrisma-libjpeg-turbo 0.2.0` (`libjpeg-turbo 3.2.1`) has near-zero opaque
  decoder RSS (`17.61 MiB` managed and `17.61 MiB` RSS for 12.19 MP o1
  downscale; `jpeg-baseline-imcu-strip` = `0.64 MiB`). EXIF o6 adds the exact
  `34.88 MiB` orientation buffer (`52.50 MiB` managed, `52.30 MiB` RSS), which
  both quarter-area crop and opt-in `--jpeg-shrink-on-load` quarter to
  `8.72 MiB` (`26.50` / `26.31 MiB` RSS) while keeping `entropy_rows = 3024`.
  Parallel JPEG decode (landed 2026-12-08, [jpeg-parallel-decode-2026-12-08.md](../benchmarks/jpeg-parallel-decode-2026-12-08.md))
  reduced non-DRI 12.19 MP decode at `t=4` (`41.7 → 33.8 ms` o1; `56.2 →
  48.2 ms` o6) at `+7.4–8.0 MiB` RSS for bounded iMCU-row slots.
