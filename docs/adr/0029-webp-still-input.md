# ADR-0029: Read still WebP through the workspace reference port

- **Status:** Accepted
- **Date:** 2026-11-11
- **Last reviewed:** 2026-11-30
- **Supersedes:** The unimplemented `webp-read` target in [0018](0018-optional-codec-and-cms-dependencies.md); no prior implemented behavior
- **Related:** [0012](0012-codec-source-contract.md), [0015](0015-typed-output-color-signals.md), [0018](0018-optional-codec-and-cms-dependencies.md), [0019](0019-source-side-orientation.md), [0025](0025-codec-selection-reference-conformance-and-image-scope.md), [0026](0026-codecs-in-one-repository-and-workspace.md), [WebP port plan](../research/2026-11-05-libwebp-port-plan.md)

## Context

Ferrisma has no WebP input. The workspace now contains `libwebp-rs`, a BSD-3-Clause port of the libwebp reference implementation. Its safe API exposes image features, a still-image crop decoder, and container ICC and EXIF. The prior plan required a pinnable external revision (issue #86); ADR-0026's committed monorepo path and compatible package version now provide the same reproducible dependency identity through the shared lockfile. The old external-tag gate is therefore obsolete for this workspace adoption, while independent publication of the port is not decided.

## Decision

Add optional `webp-read` and enable it in the CLI. `ImageFormat::WebP` binds a private still-image source. `Features::parse` checks canvas size and animation before container parsing or output allocation. Animated WebP is explicitly unsupported. A complete still image must expose a lossy or lossless bitstream format; `format: None` alone never identifies animation.

The source emits unsigned 8-bit RGB or straight-alpha RGBA using the port's non-premultiplied modes. Its ICC, if present, describes those emitted RGB samples; no CICP is invented from the coded YUV matrix. Without ICC, the output color is unspecified and the existing explicit `--assume-srgb` policy applies. EXIF orientation is reported to the source-side wrapper, so public crops use upright coordinates. Malformed EXIF and unsupported orientation values fail closed.

The adapter requests a decoder crop into an engine-budgeted buffer. Lossless crops expand odd origins to the preceding even coordinate. Lossy output keeps the full width and up to eight rows after the requested bottom for filtering and fancy chroma upsampling. For opaque VP8, the output starts eight rows before the requested top, rounded down to a macroblock boundary and clamped to the image. This keeps the leading context out of the delivered crop and avoids retaining the earlier RGB rows. VP8 with alpha keeps the output origin at the top because libwebp's paletted alpha filtering uses the crop origin to decide which rows to reconstruct. `Config::output_size` validates the expanded request before allocation. The source lends each requested row to the sink; cancellation stops subsequent delivery. Lossy input reports `CodecRegionRequest` because it can avoid rows below the expanded bottom. It still reconstructs full-width rows from the top. Lossless input reports `FullFrameFallback` because its internal decoder builds a full ARGB image. A caller-owned buffer equal to the entire frame is counted as a known full-frame buffer. The budget covers the decoded output buffer, including expansion. Libwebp's scratch and lossless full-frame allocation remain outside it.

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

- [Issue #198](https://github.com/sebastian-software/ferrisma/issues/198) tracks whether a row callback can shrink the buffer further, including for VP8 with alpha. Incremental compressed-input streaming is also open.

## Amendment log

- 2026-11-11 — Adopted still-image input through the safe, local `libwebp-rs` API under the existing private source contract; retained explicit color, orientation, budget and opaque-memory gates.
- 2026-11-12 — Recorded the measured row work of lossy and lossless crops (issue #19).
- 2026-11-30 — Bound the managed RGB output for low opaque VP8 crops with the
  existing libwebp crop API. See [the measurement](#2026-11-30-opaque-vp8-crop-memory-198).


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
