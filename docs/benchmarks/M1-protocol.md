# M1 quality and performance baseline protocol

**Status: provisional harness, not a completed comparative benchmark.** [M1 milestone](https://github.com/sebastian-software/ferrisma/blob/ca3c3b721b5889edfa06906e180bc39e853771ae/docs/milestones/M1-complete-image-pipeline.md).

**rav1e-only results.** Every Ferrisma AVIF time, RSS and byte count recorded on this page (the smoke of 2026-10-31 and the Sharp observations) encoded with rav1e through `ravif`, before rav1e left the engine on 2026-11-15. They are rav1e-only: kept as recorded, not comparable with a run of the scripts today, which encode with the workspace libavif/AOM writer and decode AVIF input with the dav1d port (the default since 2026-11-22, [ADR-0031](../adr/0031-workspace-libavif-input-experiment.md)). No AOM-era record of these scripts exists yet ([#277](https://github.com/sebastian-software/ferrisma/issues/277)).

## What is measured

The engine's own reported peak *managed* allocation does not cover decoder/encoder scratch or operating system buffers. Measure **process peak RSS** and wall time externally in addition to the internal plan report. Compare peak allocations, output size, dimensions, image content and results across equal output quality.

The benchmark script `scripts/bench-m1.sh` builds a `--release` CLI and runs a real encode repeatedly. It prints CSV `iteration,elapsed_seconds,peak_rss_kib,output_bytes` and records the commit, the codec defaults, the compiler and the host in stderr; peak RSS comes from GNU `time` on Linux and BSD `time -l` on macOS. `FERRISMA_AVIF_DECODER=dav1d|libaom` selects the AVIF input decoder (AVIF input only; the default is dav1d). This is a first single-image measurement harness, **not a completed assessment against libvips/Sharp**.

```sh
FERRISMA_PROFILE=assume-srgb FERRISMA_FILTER=area \
  scripts/bench-m1.sh photos/untagged.jpg 1600 900 5 > m1-ferrisma.csv
# For ICC-tagged RGB input, use FERRISMA_PROFILE=rendered-icc.
```

Collect multiple realistic images: small photos (hundreds of pixels), 12/24/48-Mpx images, transparent overlays, odd dimensions, P3, ICC-tagged JPEG, JPEG XL, AVIF, and adversarial extreme downscales. Record orientation. The tiny committed `sample.jpg` is a correctness fixture, **not** representative of throughput.

## Codec ports: report against the original in three columns (2026-11-13)

[ADR-0041](../adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md)
(owner decision D2, D3) sets how codec port performance is reported for v1.0.
It is reported, not gated. For each codec and operation, report the port's
time and the ratio port ÷ original against three builds of the pinned
original, measured in the same job on the same host, interleaved:

| Column | Original | Threads | Port |
| --- | --- | --- | --- |
| (a) translation loss | scalar reference build | one | scalar path |
| (b) | release build with SIMD at the v1.0 levels | one | SIMD path |
| (c) | release build with SIMD | all | SIMD path, all threads |

Optimize top-down: close (a) first, then (b), then (c). Name the SIMD level
detected and selected on both sides; AVX-512, SVE and NEON DotProd/I8MM are
outside the v1.0 levels and are disabled in the original's build for
columns (b) and (c), so that the columns compare like with like; a run of the
original at its full default level may be added as labeled context. Third-party libraries (jxl-oxide, rav1e, Sharp, libvips)
may appear only as a separate, labeled context column. Every other
requirement of this protocol and of [ADR-0007](../adr/0007-correctness-and-performance-evidence.md)
still applies. The [quality gate guide](../quality-gate.md) has a table template.

## Comparative fairness requirements

1. Verify **the same crop, resize geometry and orientation**, including border modes and antialiasing footprint.
2. Use consistent SDR output profiles, alpha association and an independent quality oracle. For lossy AVIF, **do not compare elapsed time at different quality** simply because both libraries use a value labeled `80`.
3. Tune codecs to comparable SSIMULACRA2/Butteraugli and document actual output bytes and metadata. JPEG XL input should preserve the same source frame/color semantics.
4. Report setup/cold vs warm latency, p50/p95, peak RSS, memory budget failures, total throughput under multiple requests, and materialization count (codec-owned versus engine-owned).
5. Execute `vips`/Sharp separately with explicit, documented equivalent settings, then independently decode outputs and compare. The script **does not** claim those comparisons until verified.
6. Record CPU model, core count, architecture, OS, rustc version, native assembler availability, codec crate versions, full command line and number of repetitions.

## M1 scorecard

| Check | Status |
| --- | --- |
| Scalar color/resampling reference tests | In progress |
| Real JPEG → AVIF end-to-end roundtrip | In progress |
| JPEG XL → AVIF with opt-in rendered ICC | In progress |
| AVIF → AVIF and high-bit-depth paths | In progress |
| Peak RSS across a realistic corpus | Not measured |
| Quality-matched Sharp/libvips comparison | Not measured |
| Multiple concurrent images and backpressure | Not measured |
| Robustness/fuzz corpus | In progress |

Do not mark M1 release-ready based only on a small set of passing unit tests.

## Codec ports against their originals (decision D2)

Per codec operation, each workspace port's single-thread time is reported
against three references from the same CI job: the original built scalar on
one thread, its SIMD release build at the v1.0 SIMD level on one thread, and
that build with all threads. The method, the build switches per codec, and
the first complete table per platform are in the
[three-column record of 2026-11-13](v1.0-three-column-2026-11-13.md);
`scripts/bench/ci-perf/three_column.py` regenerates the table from the
workflow artifacts. These are same-machine ratios, not throughput claims and
not a gate (decision D3).

### Recording the next run

The latest record is the [one of 2026-11-17](v1.0-three-column-2026-11-17.md).
A new one at current `main` runs the workflow's codec matrix from a
throwaway branch, as that record did:

```sh
git switch -c bench/main-$(date +%m%d) origin/main
git commit --allow-empty -m "bench: three-column record [bench codecs-only]"
git push origin HEAD                      # starts "v1.0 CI performance"
gh run download <run-id> -p 'codec-*' -D artifacts
python3 -I scripts/bench/ci-perf/three_column.py artifacts            # per-platform tables
python3 -I scripts/bench/ci-perf/three_column.py --compact artifacts  # summary table
```

The AVIF decode row times the AOM decoder port against C libaom, as before;
the engine's default decoder since 2026-11-22, the dav1d port, appears in
the context column `port-dav1d:t1` next to `c-dav1d-v1:t1`. The AOM encoder's
SSE4.1 against AVX2 timing on x86-64 is a separate, interleaved measurement
of one binary with three RTCD selections (detected, `AOM_SIMD_CAPS` up to
SSE4.2, every `_c` path), at speeds 6 and 7:

```sh
gh workflow run avif-aom-simd-linux.yml --ref main -f measure=true   # artifact aom-simd-identity-linux
# or on a quiet x86-64 GNU Linux host:
cd codecs/libavif-rs && python3 tools/measure_aom_simd_speed.py --speeds 7 --output build/aom-x86-speed7.json
```

A local smoke of one codec job (one 12 MP input, one repetition, no
warm-up; the numbers mean nothing):
`INPUTS=target/ci-perf/inputs SIZES=12 bash scripts/bench/ci-perf/make_masters.sh`,
then `INPUTS=target/ci-perf/inputs SIZES=12 REPS=1 WARMUPS=0 bash scripts/bench/ci-perf/codec_<codec>.sh`.

## CI synthetic feasibility comparison (not parity)

The separate [M1 Synthetic Performance Smoke](../../.github/workflows/m1-performance-smoke.yml) generates a deterministic 1280×853 JPEG, transcodes it to 640×427 AVIF with Ferrisma, and tries an analogous `vipsthumbnail --linear` libvips operation. It records two wall-time/peak-RSS/output-size observations per backend and captures environment details in downloadable workflow artifacts.

**Interpretation:** output `Q=80` is not equal fidelity between `ravif` and libvips' AV1 encoder; libvips may use a different filter, chroma mode and internal parallelism. Results prove a runnable tool and provide resource *smoke data*, not a speedup/quality claim. The mandatory fair Sharp/libvips corpus comparison, matching image quality through SSIMULACRA2/Butteraugli, remains an open M1-RC gate.

## 2026-10-31 first measured smoke, not quality parity (rav1e-only)

GitHub Actions [run 41234019887](https://github.com/sebastian-software/ferrisma/actions/runs/41234019887) measured a fixed synthetic 1280×853 JPEG to 640×427 AVIF (quality label 80, speed 10) on a hosted Linux runner. In two repetitions, Ferrisma's end-to-end wall time was **0.69 seconds** each; observed peak RSS was **24,908 KiB** and **24,680 KiB**, with **159,086 output bytes**. These values are narrow *smoke observations* on transient CI hardware, not portable throughput claims. The runner's libvips/libheif reported **`heifsave: Unsupported compression`**, so no end-to-end libvips AVIF comparator was obtained. A subsequent workflow revision captures an explicitly labeled PNG resize-only fallback; it still cannot establish AVIF or quality parity.

## Sharp AVIF feasibility baseline

The smoke workflow optionally installs a **pinned Sharp 0.34.5** only on the GitHub runner and records its `JPEG → Lanczos3 resize → AVIF` end-to-end wall time, peak process RSS and encoded file size. It has an independent embedded libvips/libheif build, which may provide AVIF even when the OS libvips package does not. Values are labeled `comparable_quality=no`: Sharp's `quality=80` does **not** represent the same compression/distortion as `ravif quality=80`, and Sharp's default transfer, resampler and threading behavior differs. The method is a **feasibility baseline only**. Do not infer performance leadership until output fidelity has been matched with independent decoders and a perceptual quality metric.

## Sharp AVIF observations (smoke only, rav1e-only)

GitHub Actions [run 41235323253](https://github.com/sebastian-software/ferrisma/actions/runs/41235323253) extended the reproducible synthetic 1280×853 JPEG → 640×427 experiment to pinned **Sharp 0.34.5** with its own libvips binary. Two repeats on that run recorded:

| Backend | Time (s) | Peak RSS (KiB) | Output (bytes) |
| --- | ---: | ---: | ---: |
| Ferrisma, AVIF (ravif; rav1e-only) | 0.69, 0.69 | 24,916; 24,868 | 159,086 |
| Sharp 0.34.5, AVIF | 0.11, 0.11 | 85,940; 85,732 | 254,757 |
| OS libvips, PNG resize-only | 0.06, 0.06 | 62,428; 62,224 | 795,223 |

Both AVIF paths used a nominal quality setting of 80 but **not an independently verified equivalent perceptual quality**, encoder speed, chroma mode, transfer curve, threading policy or output profile. In this run Sharp was faster, while Ferrisma's reported process RSS was lower; **neither observation establishes a quality-matched advantage**. The OS libvips package still could not encode AVIF, so that PNG result is not an AVIF competitor.

The benchmark remains a runner-specific feasibility smoke. Its reference input is synthetic and cannot replace a real-image corpus or SSIMULACRA2/Butteraugli quality matching. Artifacts contain the CSV and environment for reproducibility.
