# ADR-0029: Read still WebP through the workspace reference port

- **Status:** Accepted
- **Date:** 2026-11-11
- **Last reviewed:** 2026-12-09
- **Supersedes:** The unimplemented `webp-read` target in [0018](0018-optional-codec-and-cms-dependencies.md); no prior implemented behavior
- **Related:** [0012](0012-codec-source-contract.md), [0015](0015-typed-output-color-signals.md), [0018](0018-optional-codec-and-cms-dependencies.md), [0019](0019-source-side-orientation.md), [0025](0025-codec-selection-reference-conformance-and-image-scope.md), [0026](0026-codecs-in-one-repository-and-workspace.md), [WebP port plan](https://github.com/sebastian-software/ferrisma/blob/8e88105c5d9d8bde22ae779688687ac01117c0be/docs/research/2026-11-05-libwebp-port-plan.md) (removed 2026-12-03, last commit)

## Context

Before this decision Ferrisma had no WebP input. The workspace contains `libwebp-rs`, a BSD-3-Clause port of the libwebp reference implementation. Its safe API exposes image features, a still-image crop decoder, and container ICC and EXIF. The prior plan required a pinnable external revision (issue #86); ADR-0026's committed monorepo path and compatible package version now provide the same reproducible dependency identity through the shared lockfile. The old external-tag gate is therefore obsolete for this workspace adoption, while independent publication of the port is not decided.

## Decision

Add optional `webp-read` and enable it in the CLI. `ImageFormat::WebP` binds a private still-image source. `Features::parse` checks canvas size and animation before container parsing or output allocation. Animated WebP is explicitly unsupported. A complete still image must expose a lossy or lossless bitstream format; `format: None` alone never identifies animation.

The source emits unsigned 8-bit RGB or straight-alpha RGBA using the port's non-premultiplied modes. Its ICC, if present, describes those emitted RGB samples; no CICP is invented from the coded YUV matrix. Without ICC, the output color is unspecified and the existing explicit `--assume-srgb` policy applies. EXIF orientation is reported to the source-side wrapper, so public crops use upright coordinates. Malformed EXIF and unsupported orientation values fail closed.

When it reduces the total managed output storage, the lossy source calls libwebp's [packed-row callback](../../codecs/libwebp-rs/docs/adr/0007-safe-decoder-api.md#2026-11-30-packed-rows-for-still-vp8) from the top of the frame through the requested bottom, with up to eight trailing rows for filter context. The codec reconstructs and converts full-width RGB or straight RGBA rows so horizontal filtering, fancy chroma upsampling, and alpha prediction preserve their reference output. The engine budgets both the requested pixel buffer and the 26-row scratch, then releases the scratch before lending rows to its sink. Holding the requested pixels until the codec succeeds prevents an error from delivering a partial image to the engine sink. A full request and a crop whose contiguous window is no larger use `decode_into` to avoid extra copying or a higher peak. Lossless still requests an even-expanded decoder crop directly into a budgeted buffer and reports `FullFrameFallback` because VP8L builds a full ARGB image internally. For both paths, the report counts a caller-owned buffer equal to the entire frame as a known full-frame buffer. The codec's own allocations, including the lossy alpha plane, remain outside the engine budget.

## Consequences

- Still lossy and lossless WebP can feed the existing AVIF pipeline without changing its output contract.
- Alpha is described accurately; the current facade's alpha compatibility gates still decide which transforms can consume it.
- A crop bounds the caller-owned sample buffer, but does not imply whole-process memory bounds or general region decode savings.
- The engine remains `unsafe`-free; the port's implementation has its own audited boundary and validation tiers.

## Alternatives

- `image-webp`: an additional interim implementation without this port's documented crop behavior; it would duplicate maintenance.
- A universal full-frame RGBA buffer: simpler but forces alpha and hides avoidable lossy output allocation.
- An incremental decoder for in-memory input: useful for streamed compressed input, but this facade already owns the whole compressed slice and `decode_into` supplies the crop and budget boundary.
- WebP output or animation in this change: each needs separate output semantics, budget and validation decisions.

## Validation

Focused adapter tests compare odd and interior crops with a full decode for lossy RGB and lossless RGB/RGBA, and compare a retained lossy fixture exactly with C libwebp 1.6.0 `dwebp` RGB output; cover managed-buffer budget exhaustion and release, cancellation, malformed input, animation, canvas pixel limits, ICC, and EXIF orientation. A WebP-to-AVIF roundtrip through the independent AVIF reader confirms straight alpha survives with a gradient. The feature-only build, default build, CLI combination, relevant engine tests, formatting, and strict Clippy are the local gate. The port's existing scoped codec-oracle and provenance gates remain its own validation and are not replaced by adapter tests. This adoption makes no new speed or peak-RSS claim.

## Review when

Review if the port changes crop memory or row-work behavior, its color conversion or metadata semantics change, alpha formats or association rules change, animation enters scope, or measured crop cost justifies incremental compressed-input streaming.

## Open questions

- Incremental compressed-input streaming remains open.

## Amendment log

- 2026-11-11 — Adopted still-image input through the safe, local `libwebp-rs` API under the existing private source contract; retained explicit color, orientation, budget and opaque-memory gates.
- 2026-11-12 — Recorded the measured row work of lossy and lossless crops (issue #19).
- 2026-11-30 — Bound the managed RGB output for low opaque VP8 crops with the
  existing libwebp crop API. See [the intermediate measurement](#2026-11-30-opaque-vp8-crop-memory-198).
- 2026-11-30 — Adopted the packed-row callback for RGB and RGBA. The callback
  replaces the intermediate opaque-only output window.
- 2026-12-03 — Reworded the first sentence of the Context, which still said in the present tense that Ferrisma has no WebP input. The port plan is removed (issue #52); the Related line links its last commit. Why WebP comes from this port, and the correction that lossy WebP is limited-range BT.601, are in [ADR-0018](0018-optional-codec-and-cms-dependencies.md#2026-12-03-rationale-moved-from-the-research-notes). No decision changes.
- 2026-12-09 — Recorded end-to-end 12.19 MP per-stage costs and managed-versus-opaque process peak RSS boundaries for lossy VP8 and lossless VP8L across full, crop, crop+downscale, and downscale workloads ([decoder-work-measurement-2026-12-09.md](../benchmarks/decoder-work-measurement-2026-12-09.md), closing issue #19); confirms the 2026-11-30 packed-row callback bounds real process RSS on low/interior lossy crops while lossless crops retain VP8L's opaque full-frame ARGB canvas. See [the 2026-12-09 section](#2026-12-09-stage-costs-and-managed-vs-opaque-rss-boundaries-issue-19).


## 2026-11-12: measured crop row work

Both WebP bitstreams decode from the first row at full width: VP8 needs intra
prediction and loop-filter context, VP8L its predictors and backward
references. The adapter's reports now state this (ADR-0012). For lossy input it
asks the codec for full-width rows from the top to eight rows below the
request; that whole buffer is engine-managed. For lossless input it asks for an
even-aligned crop, but VP8L still reconstructs every row above it internally at
full width, outside the budget.

Measured counts: a 30×40 display crop of a 96×72 orientation-5 lossy file
(stored request 40×30 at (21, 11)) produced a 96×49 codec output, 3,504 pixels
of overfetch; the lossless file produced a 41×31 output (71 pixels of
overfetch) and at least 96 × 41 reconstructed pixels. On a generated 6000×4000
lossy file with orientation 6, a 2000×1500 display crop requested 1500×2000
stored pixels at (1000, 1000) and the codec wrote 6000×3008 pixels, 15,048,000
pixels of overfetch held as 54,144,000 managed bytes. A full read reports one
known full frame. The previous text says only that crop output is budgeted; it
did not say how large the lossy crop buffer becomes for a low crop. A
row-callback decode that keeps only the requested rows would remove most of that
buffer; it is not implemented.
- 2026-11-26 — Finalized as a living record, owner decision: status Accepted; stale passages corrected in place, dropped decisions marked, open questions limited to open issues.
- 2026-11-26 — Wired `DecodeSource::set_decode_threads` on `WebpSource` to enable `libwebp-rs`'s `Config::multithreaded(threads > 1)` (`use_threads`, issue #280) and mapped `DecodeError::OutOfMemory` (which also covers libwebp worker thread spawn failure) to `Error::AllocationFailed` (`ResourceExhausted`, ADR-0042 D3). `threads <= 1` (including `Engine::transcode_batch` workers and `F64Reference`) stays single-threaded; lossless bitstreams ignore `use_threads`. Regression tests verify bit-identical samples across thread counts for wide (545×81) lossy RGB/RGBA and lossless RGB/RGBA frames and crops; reproducible benchmark below.

## 2026-11-26: multithreaded lossy decode measurement (#280)

Build both the baseline (`1d26db83`, saved as `/tmp/ferrisma-before`) and the candidate (saved as `/tmp/ferrisma-after`) with:

```sh
cargo build --release -p ferrisma --example cli_subset \
  --no-default-features --features jpeg-read,webp-read,webp-write,icc
```

Generate the two lossy WebP inputs from the committed photograph `codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg`:

```sh
# 12 Mpx (3024×4032, 1,036,646 bytes)
/tmp/ferrisma-before codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg \
  /tmp/dog-3024x4032-q80.webp 3024 4032 --use-rendered-icc --webp-quality=80 --webp-method=4

# 24 Mpx (6000×4000, 1,856,856 bytes)
/tmp/ferrisma-before codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg \
  /tmp/dog-6000x4000-q80.webp 6000 4000 --use-rendered-icc --webp-quality=80 --webp-method=0
```

Measure decode/total wall time from `report: decode_us=… total_us=…` and peak RSS from `/usr/bin/time -l` (`maximum resident set size`) across 1 warmup plus 7 interleaved repetitions of baseline (`auto`), candidate (`auto`), and candidate (`--transform-threads=1`):

```sh
# 12 Mpx
/usr/bin/time -l /tmp/ferrisma-before /tmp/dog-3024x4032-q80.webp /tmp/out-bench.webp 1200 1600 --use-rendered-icc --webp-method=0
/usr/bin/time -l /tmp/ferrisma-after  /tmp/dog-3024x4032-q80.webp /tmp/out-bench.webp 1200 1600 --use-rendered-icc --webp-method=0
/usr/bin/time -l /tmp/ferrisma-after  /tmp/dog-3024x4032-q80.webp /tmp/out-bench.webp 1200 1600 --use-rendered-icc --webp-method=0 --transform-threads=1

# 24 Mpx
/usr/bin/time -l /tmp/ferrisma-before /tmp/dog-6000x4000-q80.webp /tmp/out-bench.webp 1600 1067 --use-rendered-icc --webp-method=0
/usr/bin/time -l /tmp/ferrisma-after  /tmp/dog-6000x4000-q80.webp /tmp/out-bench.webp 1600 1067 --use-rendered-icc --webp-method=0
/usr/bin/time -l /tmp/ferrisma-after  /tmp/dog-6000x4000-q80.webp /tmp/out-bench.webp 1600 1067 --use-rendered-icc --webp-method=0 --transform-threads=1
```

Results (**indicative; loaded host**, Apple M1 Ultra, `arm64`, 20 cores, load averages 4.30 / 4.63 / 4.04; output SHA-256 identical across all runs for each workload):

| Workload | Configuration | Decode median (min) | Total median | Peak RSS median (max) | Managed peak | Output SHA-256 |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| 12 Mpx (`3024×4032` → `1200×1600`) | baseline (`1d26db83`, auto) | 102.65 ms (101.37 ms) | 174.16 ms | 64.22 MiB (64.83 MiB) | 64.90 MiB | `ebe4b66295619574…` |
| 12 Mpx (`3024×4032` → `1200×1600`) | candidate (auto) | 66.60 ms (65.92 ms) | 137.03 ms | 65.09 MiB (66.33 MiB) | 66.31 MiB | `ebe4b66295619574…` |
| 12 Mpx (`3024×4032` → `1200×1600`) | candidate (`--transform-threads=1`) | 102.24 ms (99.77 ms) | 239.77 ms | 58.92 MiB (59.17 MiB) | 60.88 MiB | `ebe4b66295619574…` |
| 24 Mpx (`6000×4000` → `1600×1067`) | baseline (`1d26db83`, auto) | 173.85 ms (172.29 ms) | 239.26 ms | 101.66 MiB (103.27 MiB) | 106.07 MiB | `85b41be8f93e35ef…` |
| 24 Mpx (`6000×4000` → `1600×1067`) | candidate (auto) | 110.35 ms (108.82 ms) | 175.19 ms | 102.08 MiB (104.50 MiB) | 105.74 MiB | `85b41be8f93e35ef…` |
| 24 Mpx (`6000×4000` → `1600×1067`) | candidate (`--transform-threads=1`) | 172.75 ms (171.69 ms) | 353.88 ms | 92.03 MiB (93.00 MiB) | 98.08 MiB | `85b41be8f93e35ef…` |

## 2026-11-30: opaque VP8 crop memory (#198)

Measured on macOS ARM64 with Rust 1.100.0-nightly (`5a2be9f5f`). Build the CLI
subset from the baseline `68b07997` and the candidate with the same release
command used above. Generate the 6000×4000 quality-80 WebP from the committed
dog photograph using the baseline binary and `--transform-threads=1`. Keep
the VP8 payload, remove the embedded ICC, and add TIFF orientation 6 in the
WebP EXIF chunk. For example, with `webpmux`:

```sh
python3 -c 'from pathlib import Path; Path("/tmp/orientation6.exif").write_bytes(bytes.fromhex("49492a0008000000010012010300010000000600000000000000"))'
webpmux -strip icc /tmp/dog-6000x4000-q80.webp -o /tmp/dog-6000x4000-untagged.webp
webpmux -set exif /tmp/orientation6.exif /tmp/dog-6000x4000-untagged.webp -o /tmp/dog-6000x4000-o6.webp
```

Run each binary with the 2000×1500 upright crop, then compare the encoded
lossless files:

```sh
for version in baseline candidate; do
  "/tmp/$version" /tmp/dog-6000x4000-o6.webp "/tmp/$version-output.webp" 1000 750 \
    --crop=1000,1000,2000,1500 --assume-srgb --webp-lossless \
    --budget-mb=512 --transform-threads=1
done
cmp /tmp/baseline-output.webp /tmp/candidate-output.webp
```

| Observation | Baseline | Candidate |
| --- | ---: | ---: |
| Codec output in stored coordinates | 6000×3008 at (0, 0) | 6000×2016 at (0, 992) |
| Managed decoder RGB bytes | 54,144,000 | 36,288,000 |
| Peak engine-managed bytes | 74,886,112 | 57,030,112 |
| Lower bound on reconstructed pixels | 18,048,000 | 18,048,000 |
| Lower bound on entropy rows | 3,008 | 3,008 |

The 736,976-byte lossless outputs were byte-identical with SHA-256
`635a09d3170bf255e5b6f20e14b3f9f1143a8be96479ab3edfa1a93fd2fbbe25`.
The candidate produced the same output with `--budget-mb=60`. The baseline
reported `ResourceExhausted` with that budget. The focused adapter test also
checks exact samples against a full decode with no filter, the simple filter,
and the strong filter on one and two decoder threads.

## 2026-11-30: RGB and RGBA packed-row measurement (#198)

The packed callback used the same CLI and baseline as the opaque-window
measurement above. For the alpha case, resize the same dog photograph to
1600×1200 with Pillow Lanczos, attach an 8-bit vertical alpha gradient with
`Image.linear_gradient("L").resize(image.size)`, and encode it as WebP with
Pillow and C libwebp 1.6.0 at quality 80, method 4. The alpha command used a
700×400 crop at (300, 500) and a 350×200 lossless output:

```sh
for version in baseline packed; do
  "/tmp/$version" /tmp/dog-1600x1200-rgba.webp "/tmp/$version-alpha.webp" 350 200 \
    --crop=300,500,700,400 --assume-srgb --webp-lossless \
    --budget-mb=512 --transform-threads=1
done
cmp /tmp/baseline-alpha.webp /tmp/packed-alpha.webp
```

| Workload | Baseline peak managed bytes | Packed peak managed bytes | Packed crop + scratch bytes |
| --- | ---: | ---: | ---: |
| 24 MP RGB, orientation 6 | 74,886,112 | 30,210,112 | 9,000,000 + 468,000 |
| 1600×1200 RGBA | 8,847,512 | 4,322,712 | 1,120,000 + 166,400 |

Both encoded outputs are byte-identical to their baselines. The RGB output
also fits with `--budget-mb=32`. The RGBA output SHA-256 is
`ab8a28751b158c6455cdc87089521dd567ccf03ce9d67cbf4c224ff11ea44e53`.
The decoder work lower bounds and access class are the same as the original
baseline for these two requests. The callback also matched all 72,000,000
RGB and 7,680,000 RGBA full-frame output bytes against the independent C
libwebp 1.6.0 decoder used by Pillow. The engine includes callback scratch
in its budget and reports the separate opaque codec allocations as before.

## 2026-12-09: stage costs and managed vs opaque RSS boundaries (issue #19)

The closing remark in the [2026-11-12 section](#2026-11-12-measured-crop-row-work)
("A row-callback decode that keeps only the requested rows would remove most of
that buffer; it is not implemented") was resolved by the 2026-11-30 packed-row
callback above. The [2026-12-09 measurement record](../benchmarks/decoder-work-measurement-2026-12-09.md)
adds per-stage timings and `/usr/bin/time -l` process peak RSS boundaries on a
native Apple M1 Ultra (`ferrisma-libwebp 0.2.0` / `libwebp v1.6.0`, 12.19 MP
`3024×4032` lossy VP8 and lossless VP8L inputs; timings indicative under host
1-minute load `30.1–32.3`):

| Workload (`3024×4032` → `756×1008`, `t=1`) | Decode ms | Managed peak | Decoder internal est. (`basis`) | Process peak RSS med (max) | `RSS − managed` |
| --- | ---: | ---: | ---: | ---: | ---: |
| Lossy VP8 downscale (full decode) | 102.32 | 52.37 MiB | 0.25 MiB (`webp-lossy-vp8-strip`) | 48.02 MiB (48.89) | −4.35 MiB |
| Lossy VP8 crop+downscale (`1512×2016` at `+756+1008`) | 79.60 | 20.21 MiB | 0.25 MiB (`webp-lossy-vp8-strip`) | 22.23 MiB (22.58) | +2.02 MiB |
| Lossless VP8L downscale (full decode) | 213.57 | 52.37 MiB | 58.39 MiB (`webp-lossless-vp8l-frame`) | 104.39 MiB (104.69) | +52.03 MiB |
| Lossless VP8L crop+downscale (`1512×2016` at `+756+1008`) | 162.13 | 19.98 MiB | 58.39 MiB (`webp-lossless-vp8l-frame`) | 76.81 MiB (76.89) | +56.83 MiB |

On the interior crop reaching row 3,024 of 4,032, lossy VP8 decodes rows
`0..3032` at full width (`>=9,168,768` reconstructed pixels, `6,120,576` pixels
of codec-output overfetch), yet the packed-row callback cuts managed peak by
61% and real process peak RSS by 54% (`48.02 → 22.23 MiB`). Lossless VP8L
reports an almost identical managed peak (`19.98 MiB`) on the same crop but
retains a `76.81 MiB` process peak RSS (3.45× the lossy crop RSS), confirming
that `FullFrameFallback` and the `webp-lossless-vp8l-frame` internal estimate
accurately reflect VP8L's opaque full-frame ARGB canvas. At `t=4`, lossy
downscale drops decode from `102.32` to `65.32 ms` at `51.80 MiB` RSS; lossless
VP8L remains single-threaded (`218.84 ms`, `106.69 MiB` RSS).
