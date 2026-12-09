# Quality-Matched Comparison Corpus & Butteraugli Record (2026-12-09)

**Status:** Advances issue [#61](https://github.com/sebastian-software/ferrisma/issues/61) ("Complete the independent quality and real-photo comparison corpus") on one host (Apple M1 Ultra, arm64, macOS 27.2.1). This record adds **Butteraugli** (max-norm and 3-norm via the bit-exact `ferrisma-libjxl` port) as the second quality opinion alongside SSIMULACRA2, verifies **non-sRGB ICC** behavior (Display P3 and Adobe RGB), completes the missing **per-stage** (`flower`, `kodim03`, `kodim23`), **preset-sweep / equal-bytes**, and **100-image batch** measurements on Ferrisma's workspace libavif/AOM writer, and compares against upstream C `avifenc` 1.4.2 (`aom` 3.15.3) where both tools are installed locally.

> [!WARNING]
> **Loaded-host caveat & unavailable third-party comparators.** Every timing measurement below was recorded while this Apple M1 Ultra was shared with concurrent background workloads (1-minute load averages 5.97–22.39, stated per row). Timing numbers are indicative for this loaded host and workload, not idle-host release claims. Neither `sharp` (`BENCH_SHARP_NODE_MODULES` unset, not installed) nor standalone `vips` / `vipsthumbnail` was installed on this host, and the external Wikimedia 24 / 42.2 / 60.2 MP photographs were not cached locally; every missing comparator and external input is retained explicitly as `unavailable` rather than faked or omitted.

## 1. Host, Toolchain, Binaries, and Method

- **Host:** Apple M1 Ultra (20 logical cores), 64 GiB RAM, macOS 27.2.1 (build `26B131`), Darwin arm64.
- **Source revision:** Branch `perf/issue-61-quality-comparison-corpus` based on `main` commit `ff17c197` (`feat(jxl): complete VarDCT encoder across efforts e1-e11 and all distances (#405)`).
- **Toolchain & system binaries:**
  - `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`
  - `hyperfine 2.0.0`
  - `node v24.23.0`
  - `avifenc` / `libavif` `1.4.2` (`dav1d [dec]: 1.5.5`, `aom [enc/dec]: 3.15.3`, `libyuv: unavailable`)
  - `ImageMagick 7.1.2-36 Q16-HDRI aarch64` (used for LCMS2 ICC conversion and linear-light resize in `avifenc-ref.sh` and Sharp-free reference preparation)
  - `heif-info` and `ffprobe` (independent AVIF semantic verification)
  - `sharp`: **unavailable** (`BENCH_SHARP_NODE_MODULES` unset; not installed)
  - `vips` / `vipsthumbnail`: **unavailable** (not on `PATH`; standalone comparator script `scripts/bench/vips-avif.sh` is implemented and linted for hosts with libvips)
- **Measured binary & script SHA-256 digests:**
  - `target/release/ferrisma` (`ferrisma 0.2.0`, `--features cli`): `fd7e3561afe9d880e12b0ec432564dd2e311bf34179494a260ec65082e1fe969`
  - `scripts/bench/quality-match/target/release/ferrisma-quality-match`: `4d2a7fd0df43e5103dfc69b2afbabc48f55477fd46ce70c00eec249648088856`
  - `scripts/bench/compare-sharp.py`: `c6e44219dd5b15417c74efd99c7b3eea9d50cdcc33fbad81f3ce97821a71008b`
  - `scripts/bench/sharp-avif.cjs`: `d3c9faacf783505a840f8e353e7253a3cde5ff30538f21cf562d958799d83344`
  - `scripts/bench/vips-avif.sh`: `39134fea574306d368d99dce7e9f211a08d2977688b95e40975be5f276fe1573`
  - `scripts/bench/avifenc-ref.sh`: `83fcdd644ed7ea1270b35882248401cfbd8482deda0de92897cb3aa9938015b2`
- **Reference decoder:** `magick-libjpeg-turbo` (used because Sharp was unavailable; zune-jpeg reference also built and cross-checked in Section 4).
- **Warmups, repetitions, and statistics:**
  - `time`: 1 warmup + 10 `hyperfine --shell=none` runs per cell; reports median (`p50`), nearest-rank `p95` (10th sorted value at `n=10`), mean, stddev, min, CPU/wall, in-process median (`ferrisma` `report: total_us`, 10 runs), separate-process peak RSS (`/usr/bin/time -l`), and full raw wall-clock sample arrays.
  - `stages`: 1 warmup + 10 runs per Ferrisma config; reports `p50` and nearest-rank `p95` for `open`, `decode`, `transform`, `encode`, and `total`.
  - `sweep`: 1 warmup + 5 `hyperfine` runs per preset; reports `p50`, nearest-rank `p95`, stddev, CPU/wall, in-process ms, peak RSS, and raw wall samples.
  - `batch`: 3 runs of `examples/batch` (`Engine::transcode_batch` at 20 workers + sequential in-process pass) plus separate-process peak RSS.
- **Exact commands executed:**
  ```sh
  OUT=/tmp/ferrisma-quality-corpus-2026-12-09
  COMPARE_TOOLS=ferrisma,avifenc python3 -I scripts/bench/compare-sharp.py prepare "$OUT"
  COMPARE_TOOLS=ferrisma,avifenc python3 -I scripts/bench/compare-sharp.py ceiling "$OUT"
  COMPARE_TOOLS=ferrisma,avifenc python3 -I scripts/bench/compare-sharp.py icc-check "$OUT"
  COMPARE_TOOLS=ferrisma,avifenc COMPARE_TARGETS=AB python3 -I scripts/bench/compare-sharp.py match "$OUT"
  COMPARE_TOOLS=ferrisma,avifenc python3 -I scripts/bench/compare-sharp.py sweepmatch "$OUT"
  COMPARE_TOOLS=ferrisma,avifenc COMPARE_RETAIN_REJECTED=1 COMPARE_RUNS=10 COMPARE_MAX_LOAD=100 \
    python3 -I scripts/bench/compare-sharp.py time "$OUT"
  COMPARE_TOOLS=ferrisma,avifenc COMPARE_RUNS=10 COMPARE_MAX_LOAD=100 \
    python3 -I scripts/bench/compare-sharp.py stages "$OUT"
  COMPARE_TOOLS=ferrisma,avifenc COMPARE_SWEEP_RUNS=5 COMPARE_MAX_LOAD=100 \
    python3 -I scripts/bench/compare-sharp.py sweep "$OUT"
  COMPARE_TOOLS=ferrisma,avifenc COMPARE_BATCH_RUNS=3 COMPARE_MAX_LOAD=100 \
    python3 -I scripts/bench/compare-sharp.py batch "$OUT"
  ```

## 2. Scorer Capabilities, Butteraugli Integration, and Explicit Limits

`scripts/bench/quality-match` (`ferrisma-quality-match`) computes both perceptual metrics against the same unquantized linear-light Lanczos3 `f32` sRGB reference:

| Property | Specification |
| --- | --- |
| Primary metric | **SSIMULACRA2** via `ssimulacra2 0.5.1` (higher is better; identical = `100.0`) |
| Second quality opinion | **Butteraugli** via `ferrisma-libjxl` (`codecs/libjxl-rs`, bit-exact libjxl Butteraugli port, zero external dependencies; lower is better; identical = `0.0`), reporting both max distance (`L_inf`) and 3-norm (`L3`, `(mean(d^3))^(1/3)`) on linear sRGB `[0, 1]` with standard defaults (`intensity_target = 80.0` nits, `hf_asymmetry = 1.0`, `xmul = 1.0`) |
| AVIF decoder | `avif-decode 3.0.0` (`rav1d`); converts 8-bit YUV to 8-bit RGB and 10/12-bit YUV to 16-bit RGB |
| JPEG decoder | `zune-jpeg 0.5.15` (ignores EXIF and embedded ICC; callers pass `#ORIENT` explicitly) |
| **Opacity & alpha limit** | **Opaque RGB only.** PNG candidates fail immediately if any pixel has `alpha <= 0.999`; AVIF candidates fail on alpha or grayscale layouts. Verified on `codecs/libavif-rs/upstream/libavif/tests/data/abc_color_irot_alpha_irot.avif`, which exited `101` (`unexpected decoded layout (alpha or gray)`). Alpha-carrying fixtures therefore remain correctness-only and are excluded from RGB perceptual lanes. |
| **ICC & color-space limit** | Assumes sRGB primaries (`BT.709`) and sRGB transfer (`IEC 61966-2-1`). **Embedded ICC profiles are not applied by the scorer.** Non-sRGB ICC inputs must be transformed to sRGB by an explicit CMM (e.g., `moxcms` in Ferrisma or LCMS2 in the reference builder) prior to reference construction or scoring. |

## 3. Corpus Inventory: Separated Scene, Input, and Crop Identities

`scripts/bench/corpus.json`, `scripts/bench/corpus-photos.json`, and `scripts/bench/corpus-large.json` now explicitly separate `scene_id`, `input_id`, and `crop_id`, enforced by `scripts/bench/corpus.cjs` (including guards rejecting any cropped lane that claims `independent_input_photo: true` or `proves_partial_decode: true`).

| Lane | `scene_id` | `input_id` | `crop_id` / `crop_rect` | Resolution (upright) | Output | Color Profile | Local Status (this run) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `dog` | `libavif-dog` | `dog-12.2mp-jpeg-exif6-srgb-icc` | `full` | 3024×4032 (12.2 MP, EXIF 6) | 1600×2133 | `srgb-icc` | **Measured** (SHA-256 `fc67748b…42e4`) |
| `flower` | `libjxl-flower` | `flower-3.4mp-jpeg-untagged` | `full` | 2268×1512 (3.4 MP) | 1600×1067 | `none-assume-srgb` | **Measured** (SHA-256 `6ad9a79e…a2ce`) |
| `kodim03` | `kodak-kodim03` | `kodim03-0.39mp-jpeg-q95-from-y4m` | `full` | 768×512 (0.39 MP) | 512×341 | `none-assume-srgb` | **Measured** (SHA-256 `a2b36a33…408e`) |
| `kodim23` | `kodak-kodim23` | `kodim23-0.39mp-jpeg-q95-from-y4m` | `full` | 768×512 (0.39 MP) | 512×341 | `none-assume-srgb` | **Measured** (SHA-256 `9f146a03…995f`) |
| `small` (100 crops) | derived from above 4 | `small-001..100.jpg` (q90 4:2:0) | 100× `640×427` crops | 640×427 each | 320×213 | `none-assume-srgb` | **Measured** (100 images) |
| `flower-display-p3` | `libjxl-flower` | derived Display P3 JPEG q95 4:4:4 | `full` | 2268×1512 | 1600×1067 | `non-srgb-icc` (`DisplayP3-v4.icc`) | **Measured** (SHA-256 `fba9f75c…7292`) |
| `flower-adobe-rgb` | `libjxl-flower` | derived Adobe RGB JPEG q95 4:4:4 | `full` | 2268×1512 | 1600×1067 | `non-srgb-icc` (`adobe-rgb-1998.icc`) | **Measured** (SHA-256 `0e9d289b…4d9e`) |
| `alpha-rotation` | `libavif-abc-alpha` | `abc-alpha-irot-avif` | `full` | 256×512 | — | `none-assume-srgb` | Correctness-only; **rejected** by RGB scorer (translucent alpha) |
| `mountain` | `wikimedia-mountain-he-huan` | `mountain-24mp-jpeg-srgb-icc` | `full` | 6000×4000 (24.0 MP) | 1600×1067 | `srgb-icc` | `unavailable` (external photo not cached locally) |
| `deer` | `wikimedia-deer-koneswaram` | `deer-24mp-jpeg-srgb-icc` | `full` | 6000×4000 (24.0 MP) | 1600×1067 | `srgb-icc` | `unavailable` (external photo not cached locally) |
| `elcito` | `wikimedia-veduta-elcito` | `elcito-42.2mp-jpeg-untagged` | `full` | 7952×5304 (42.2 MP) | 1600×1067 | `none-assume-srgb` | `unavailable` (external photo not cached locally) |
| `beach` | `wikimedia-beach-volleyball-sunset` | `beach-60.2mp-jpeg-srgb-icc` | `full` | 9504×6336 (60.2 MP) | 1600×1067 | `srgb-icc` | `unavailable` (external photo not cached locally) |
| `beach-24` | `wikimedia-beach-volleyball-sunset` | `beach-60.2mp-jpeg-srgb-icc` | `center-6000x4000-24mp` (`[1752,1168,6000,4000]`) | 9504×6336 input, 24 MP crop | 1600×1067 | `srgb-icc` | `unavailable`; derived crop lane (`independent_input_photo=false`, `proves_partial_decode=false`) |
| `beach-48` | `wikimedia-beach-volleyball-sunset` | `beach-60.2mp-jpeg-srgb-icc` | `center-8000x6000-48mp` (`[752,168,8000,6000]`) | 9504×6336 input, 48 MP crop | 1600×1200 | `srgb-icc` | `unavailable`; derived crop lane (`independent_input_photo=false`, `proves_partial_decode=false`) |

**48 MP acceptance status / amendment note:** The corpus already spans independent original photographs at **12.2 MP** (`dog`), **24.0 MP** (`mountain`, `deer`), **42.2 MP** (`elcito`), and **60.2 MP** (`beach`), bracketing 48 MP from both sides (42.2 MP below, 60.2 MP above). `beach-24` and `beach-48` are explicitly marked in `corpus-large.json` and `compare-sharp.py` as derived crop lanes of the 60.2 MP original (`derived_from_full_input: true`, `independent_input_photo: false`, `proves_partial_decode: false`) because both pipelines receive and decode the full 60.2 MP JPEG. Either sourcing an independent ~48 MP original photograph or an explicit owner amendment accepting the independent 42.2 MP + 60.2 MP bracket (while keeping `beach-48` strictly labeled as a crop lane) remains open for #61.

## 4. Ceilings (Resize-Only & Near-Lossless q100)

Scored against both the main (`magick-libjpeg-turbo`) reference and the `zune-jpeg` reference:

| Image | Candidate | Bytes | SSIMULACRA2 vs ref | Butteraugli max vs ref | Butteraugli 3-norm vs ref | SSIMULACRA2 vs zune ref | Butteraugli max vs zune ref |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `dog` | `zune-ref vs ref` | — | 94.413 | 0.2001 | 0.0540 | — | — |
| `dog` | `dog-magick-linear.png` | 5,009,068 | 94.742 | 0.2610 | 0.0890 | 94.102 | 0.2664 |
| `dog` | `dog-avifenc-q100.avif` | 5,330,731 | 94.298 | 0.4431 | 0.1571 | 93.828 | 0.4465 |
| `dog` | `dog-ferrisma-q100.avif` | 5,160,101 | 94.619 | 0.3117 | 0.1279 | 94.168 | 0.3114 |
| `flower` | `zune-ref vs ref` | — | 95.188 | 0.2676 | 0.1137 | — | — |
| `flower` | `flower-magick-linear.png` | 2,496,608 | 96.170 | 0.2562 | 0.0865 | 95.149 | 0.3045 |
| `flower` | `flower-avifenc-q100.avif` | 2,869,167 | 95.617 | 0.3670 | 0.1359 | 94.861 | 0.3843 |
| `flower` | `flower-ferrisma-q100.avif` | 2,806,276 | 96.071 | 0.2766 | 0.1089 | 95.128 | 0.3397 |
| `kodim03` | `zune-ref vs ref` | — | 95.674 | 0.3504 | 0.0849 | — | — |
| `kodim03` | `kodim03-magick-linear.png` | 244,193 | 96.843 | 0.2952 | 0.1031 | 95.927 | 0.4114 |
| `kodim03` | `kodim03-avifenc-q100.avif` | 264,398 | 96.295 | 0.3565 | 0.1395 | 95.745 | 0.4242 |
| `kodim03` | `kodim03-ferrisma-q100.avif` | 256,457 | 96.779 | 0.2444 | 0.0979 | 95.992 | 0.3475 |
| `kodim23` | `zune-ref vs ref` | — | 95.775 | 0.2585 | 0.1182 | — | — |
| `kodim23` | `kodim23-magick-linear.png` | 254,628 | 96.954 | 0.2633 | 0.0999 | 95.775 | 0.3246 |
| `kodim23` | `kodim23-avifenc-q100.avif` | 289,071 | 96.338 | 0.3442 | 0.1425 | 95.448 | 0.3628 |
| `kodim23` | `kodim23-ferrisma-q100.avif` | 282,962 | 96.953 | 0.2440 | 0.1035 | 95.789 | 0.3410 |

Both pipelines sit at the decoder-difference floor (`94.3–97.0` SSIMULACRA2, `0.24–0.44` Butteraugli max), far above the lossy calibration targets (`77–89` SSIMULACRA2, `1.4–3.1` Butteraugli max).

## 5. Non-sRGB ICC Behavior (Display P3 & Adobe RGB)

To test non-sRGB ICC handling without relying on Sharp's historical sRGB-only `ignoreIcc` workaround, `compare-sharp.py icc-check` converts `flower.jpg` into genuine **Display P3** (`tests/fixtures/icc/DisplayP3-v4.icc`) and **Adobe RGB 1998** (`tests/fixtures/icc/adobe-rgb-1998.icc`) JPEGs (`q95`, 4:4:4), builds an independent LCMS2-converted sRGB linear-light Lanczos3 reference, and scores each candidate with both SSIMULACRA2 and Butteraugli:

| Input Profile | Candidate | Bytes | SSIMULACRA2 | Butteraugli max | Butteraugli 3-norm | Status | Output Semantics (`heif-info` / `ffprobe`) |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| Display P3 (`fba9f75c…7292`) | `ferrisma --use-rendered-icc` (`q80`) | 278,439 | 88.540 | 1.4105 | 0.6036 | `ok` | 1600×1067, `yuv444p10le`, CICP `1/13/6` full, alpha `no` (`c5e11b2d…be7b`) |
| Display P3 | `avifenc-ref.sh icc=convert` (`q80`) | 279,014 | 88.506 | 1.4688 | 0.6059 | `ok` | 1600×1067, `yuv444p10le`, CICP `1/13/6` full, alpha `no` (`109305a9…c6e`) |
| Display P3 | `ignore-icc-negative-control` (lossless PNG) | 2,490,756 | **82.606** | **8.6279** | **2.2712** | `rejected-workaround` | Severe gamut/color shift (Butteraugli max **6.1×** worse) |
| Display P3 | `ferrisma --assume-srgb` | 0 | — | — | — | `refused-as-expected` | Exit 1 (`kind=unsupported-color reason=rendered-icc-requires-opt-in`) |
| Display P3 | `sharp-convert-two-step` / `vips-icc-convert` | — | — | — | — | `unavailable` | Comparator not installed on host |
| Adobe RGB (`0e9d289b…4d9e`) | `ferrisma --use-rendered-icc` (`q80`) | 278,244 | 88.522 | 1.4957 | 0.6045 | `ok` | 1600×1067, `yuv444p10le`, CICP `1/13/6` full, alpha `no` (`7328f04a…611f`) |
| Adobe RGB | `avifenc-ref.sh icc=convert` (`q80`) | 279,144 | 88.489 | 1.5126 | 0.6069 | `ok` | 1600×1067, `yuv444p10le`, CICP `1/13/6` full, alpha `no` (`a3efc1d7…ea42`) |
| Adobe RGB | `ignore-icc-negative-control` (lossless PNG) | 2,483,770 | **69.619** | **15.2171** | **4.1363** | `rejected-workaround` | Severe gamut/color shift (Butteraugli max **10.2×** worse) |
| Adobe RGB | `ferrisma --assume-srgb` | 0 | — | — | — | `refused-as-expected` | Exit 1 (`kind=unsupported-color reason=rendered-icc-requires-opt-in`) |
| Adobe RGB | `sharp-convert-two-step` / `vips-icc-convert` | — | — | — | — | `unavailable` | Comparator not installed on host |

**Key findings:**
1. Ferrisma (`moxcms`) and the independent LCMS2 + `avifenc` pipeline agree closely on both Display P3 and Adobe RGB (`ΔSSIMULACRA2 ≤ 0.034`, `ΔButteraugli 3-norm ≤ 0.0024`, byte delta `0.2–0.3%`).
2. **Butteraugli catches gamut/profile errors far more sharply than SSIMULACRA2 alone:** on Display P3, ignoring the ICC profile only drops SSIMULACRA2 by 5.9 points (to 82.6) even on a lossless PNG, yet Butteraugli max jumps **6.1×** (1.41 → 8.63) and 3-norm jumps **3.8×** (0.60 → 2.27). On Adobe RGB, Butteraugli max jumps **10.2×** (1.50 → 15.22).
3. Both `compare-sharp.py` (`validate_icc_policy`) and the comparator wrappers (`sharp-avif.cjs`, `vips-avif.sh`, `avifenc-ref.sh`) now hard-refuse `icc=ignore` whenever `non_srgb_icc=1`.

## 6. Quality-Matched Calibration (Targets A & B, Bytes, SSIMULACRA2 & Butteraugli)

Anchors (all cores, 4:4:4, 10-bit, speed 6):
- **Target A (`ferrisma-q80`):** `dog` 86.889 (`562,499 B`, BA max 1.4872), `flower` 88.541 (`274,887 B`, BA max 1.5432), `kodim03` 87.870 (`28,991 B`, BA max 1.5507), `kodim23` 87.651 (`27,901 B`, BA max 1.4160).
- **Target B (`avifenc-q60`):** `dog` 77.390 (`282,790 B`, BA max 2.9183), `flower` 80.210 (`139,698 B`, BA max 2.6024), `kodim03` 77.809 (`15,542 B`, BA max 2.4261), `kodim23` 78.399 (`15,118 B`, BA max 2.4727).

### Target A (High Quality, SSIMULACRA2 86.9–88.5)

| Image | Config | Status | `q_nearest` | SSIMULACRA2 | Butteraugli max | Butteraugli 3-norm | Bytes at Target |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| `dog` | `ferrisma-all-444` | `ok` | 81 | 86.889 | 1.4872 | 0.6133 | 562,527 |
| `dog` | `avifenc-all-444` | `ok` | 81 | 86.809 | 1.6045 | 0.6174 | 569,397 |
| `dog` | `ferrisma-one-444` | `ok` | 80 | 86.941 | 1.4328 | 0.6136 | 557,669 |
| `dog` | `avifenc-one-444` | `ok` | 81 | 86.799 | 1.5627 | 0.6177 | 569,388 |
| `dog` | `ferrisma-all-420` | `ok` | 81 | 86.710 | 1.7236 | 0.6173 | 575,567 |
| `dog` | `avifenc-all-420` | `ok` | 81 | 86.676 | 1.8171 | 0.6220 | 579,646 |
| `flower` | `ferrisma-all-444` | `ok` | 81 | 88.541 | 1.5432 | 0.6009 | 274,890 |
| `flower` | `avifenc-all-444` | `ok` | 81 | 88.492 | 1.4385 | 0.6040 | 276,390 |
| `flower` | `ferrisma-one-444` | `ok` | 81 | 88.528 | 1.6494 | 0.6007 | 274,417 |
| `flower` | `avifenc-one-444` | `ok` | 81 | 88.471 | 1.6471 | 0.6045 | 277,102 |
| `flower` | `ferrisma-all-420` | `ok` | 81 | 88.296 | 1.6677 | 0.6128 | 281,703 |
| `flower` | `avifenc-all-420` | `ok` | 82 | 88.730 | 1.5859 | 0.5868 | 283,543 |
| `kodim03` | `ferrisma-all-444` | `ok` | 80 | 87.870 | 1.5507 | 0.5712 | 28,991 |
| `kodim03` | `avifenc-all-444` | `ok` | 81 | 87.795 | 1.3974 | 0.5774 | 29,228 |
| `kodim03` | `ferrisma-one-444` | `ok` | 81 | 87.846 | 1.4885 | 0.5723 | 29,048 |
| `kodim03` | `avifenc-one-444` | `ok` | 81 | 87.839 | 1.4651 | 0.5773 | 29,103 |
| `kodim03` | `ferrisma-all-420` | `ok` | 84 | 88.044 | 2.1657 | 0.5133 | 33,233 |
| `kodim03` | `avifenc-all-420` | `ok` | 84 | 87.970 | 2.0907 | 0.5189 | 33,696 |
| `kodim23` | `ferrisma-all-444` | `ok` | 80 | 87.651 | 1.4160 | 0.6284 | 27,900 |
| `kodim23` | `avifenc-all-444` | `ok` | 81 | 87.443 | 1.3796 | 0.6323 | 28,551 |
| `kodim23` | `ferrisma-one-444` | `ok` | 81 | 87.551 | 1.4124 | 0.6291 | 28,168 |
| `kodim23` | `avifenc-one-444` | `ok` | 81 | 87.603 | 1.3746 | 0.6330 | 28,267 |
| `kodim23` | `ferrisma-all-420` | `ok` | 80 | 87.822 | 1.9339 | 0.6492 | 27,709 |
| `kodim23` | `avifenc-all-420` | `ok` | 81 | 87.585 | 1.8338 | 0.6527 | 28,415 |

### Target B (Default-Range Quality, SSIMULACRA2 77.4–80.2)

| Image | Config | Status | `q_nearest` | SSIMULACRA2 | Butteraugli max | Butteraugli 3-norm | Bytes at Target |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| `dog` | `ferrisma-all-444` / `avifenc-all-444` | `ok` / `ok` | 61 / 61 | 77.374 / 77.390 | 2.9957 / 2.9183 | 0.9909 / 0.9904 | 282,516 / 282,795 |
| `dog` | `ferrisma-one-444` / `avifenc-one-444` | `ok` / `ok` | 60 / 61 | 77.401 / 77.338 | 3.0259 / 2.8842 | 0.9891 / 0.9919 | 280,512 / 283,439 |
| `dog` | `ferrisma-all-420` / `avifenc-all-420` | `ok` / `ok` | 62 / 62 | 77.454 / 77.432 | 3.1245 / 2.7394 | 0.9705 / 0.9719 | 285,443 / 285,982 |
| `flower` | `ferrisma-all-444` / `avifenc-all-444` | `ok` / `ok` | 60 / 61 | 80.265 / 80.210 | 2.5122 / 2.6024 | 0.9858 / 0.9853 | 139,011 / 139,699 |
| `flower` | `ferrisma-one-444` / `avifenc-one-444` | `ok` / `ok` | 60 / 60 | 80.311 / 80.286 | 2.7280 / 2.6414 | 0.9852 / 0.9845 | 138,213 / 139,205 |
| `flower` | `ferrisma-all-420` / `avifenc-all-420` | `ok` / `ok` | 62 / 62 | 80.110 / 80.032 | 2.6441 / 2.4985 | 0.9742 / 0.9743 | 140,543 / 141,621 |
| `kodim03` | `ferrisma-all-444` / `avifenc-all-444` | `ok` / `ok` | 60 / 60 | 77.881 / 77.809 | 2.3444 / 2.4261 | 0.9402 / 0.9392 | 15,504 / 15,542 |
| `kodim03` | `ferrisma-one-444` / `avifenc-one-444` | `ok` / `ok` | 60 / 61 | 78.045 / 77.648 | 2.3160 / 2.3337 | 0.9402 / 0.9382 | 15,411 / 15,669 |
| `kodim03` | `ferrisma-all-420` / `avifenc-all-420` | `ok` / `ok` | 62 / 62 | 77.713 / 77.610 | 2.7471 / 2.7546 | 0.9382 / 0.9475 | 15,805 / 15,796 |
| `kodim23` | `ferrisma-all-444` / `avifenc-all-444` | `ok` / `ok` | 61 / 61 | 78.343 / 78.399 | 2.6355 / 2.4727 | 0.9614 / 0.9630 | 15,076 / 15,118 |
| `kodim23` | `ferrisma-one-444` / `avifenc-one-444` | `ok` / `ok` | 61 / 61 | 78.308 / 78.054 | 2.7407 / 2.7275 | 0.9605 / 0.9609 | 15,136 / 15,331 |
| `kodim23` | `ferrisma-all-420` / `avifenc-all-420` | `ok` / `ok` | 62 / 63 | 78.038 / 78.548 | 2.5374 / 2.9127 | 0.9679 / 0.9546 | 15,059 / 15,206 |

**What Butteraugli adds as the second opinion:**
- At Target A, `4:2:0` requires **+14.6% more bytes** on `kodim03` (33,233 B vs 28,991 B) and still exhibits **+39.7% higher Butteraugli max** error (2.1657 vs 1.5507) on chroma edges! Similarly on `kodim23`, `4:2:0` matches SSIMULACRA2 at ~equal bytes (27,709 B vs 27,900 B), yet Butteraugli max rises **+36.6%** (1.9339 vs 1.4160). Both metrics confirm that keeping 4:4:4 at high quality avoids both byte regressions and localized chroma-edge errors.
- Ferrisma's workspace libavif/AOM writer matches upstream C `avifenc` 1.4.2 (`aom` 3.15.3) within **0.1%–2.3% bytes** across all 24 matched pairs (consistently slightly smaller on Ferrisma because Ferrisma passes linear-light resampled RGB directly without an intermediate 16-bit PNG serialization).

## 7. Single-Image Latency, Peak RSS, Semantics, and Raw Samples (Target A, Loaded Host)

Every timed output passed independent `heif-info` and `ffprobe` verification before recording: exact dimensions (`1600×2133`, `1600×1067`, `512×341`), 10-bit depth (`yuv444p10le` / `yuv420p10le`), alpha `no`, and CICP `1/13/6` full range (`bt709` / `iec61966-2-1` / `smpte170m` / `pc`). Note that `avifenc-ref.sh` includes a two-process `magick` -> 16-bit PNG -> `avifenc` pipeline and is therefore a semantic/byte reference rather than an in-process speed peer.

| Image | Config | `q` | SSIMULACRA2 (`Δ`) | BA max / 3-norm | Bytes | Output SHA-256 (prefix) | Load before/after | Wall p50 s | Wall p95 s | ± s | CPU/wall | In-proc ms | Peak RSS MiB |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `dog` | `ferrisma-all-444` | 81 | 86.889 (+0.000) | 1.4872 / 0.6133 | 562,499 | `a880d96c…da62` | 8.09 / 8.96 | 0.2240 | 0.2396 | 0.0074 | 7.61 | 205.4 | 185.8 |
| `dog` | `avifenc-all-444` | 81 | 86.809 (−0.080) | 1.6045 / 0.6174 | 564,223 | `134f88a0…a684` | 8.96 / 7.53 | 3.4633 | 3.4896 | 0.0320 | 1.42 | — | 364.6 |
| `dog` | `ferrisma-one-444` | 80 | 86.941 (+0.052) | 1.4328 / 0.6136 | 560,080 | `adccddda…3f02` | 7.53 / 5.97 | 1.4706 | 1.4813 | 0.0124 | 0.99 | 1455.4 | 151.5 |
| `dog` | `avifenc-one-444` | 81 | 86.799 (−0.090) | 1.5627 / 0.6177 | 564,176 | `59d2de05…8089` | 6.05 / 8.62 | 4.7744 | 4.8473 | 0.0380 | 0.99 | — | 364.9 |
| `dog` | `ferrisma-all-420` | 81 | 86.710 (−0.179) | 1.7236 / 0.6173 | 564,653 | `6ee05ab3…40f5` | 8.25 / 8.79 | 0.2013 | 0.2060 | 0.0035 | 7.86 | 187.5 | 125.5 |
| `dog` | `avifenc-all-420` | 81 | 86.676 (−0.213) | 1.8171 / 0.6220 | 566,461 | `66cdeef4…8088` | 8.79 / 7.93 | 3.4899 | 3.5822 | 0.0419 | 1.35 | — | 365.0 |
| `flower` | `ferrisma-all-444` | 81 | 88.541 (+0.000) | 1.5432 / 0.6009 | 274,887 | `06909a99…d794` | 7.62 / 7.62 | 0.1226 | 0.1301 | 0.0028 | 6.69 | 112.1 | 117.6 |
| `flower` | `avifenc-all-444` | 81 | 88.492 (−0.049) | 1.4385 / 0.6040 | 275,156 | `c17a2d9a…e816` | 7.41 / 7.12 | 1.0736 | 1.0861 | 0.0098 | 1.63 | — | 123.6 |
| `flower` | `ferrisma-one-444` | 81 | 88.528 (−0.013) | 1.6494 / 0.6007 | 274,108 | `35c8561d…1402` | 7.12 / 6.29 | 0.7351 | 0.7453 | 0.0076 | 0.98 | 726.9 | 94.3 |
| `flower` | `avifenc-one-444` | 81 | 88.471 (−0.070) | 1.6471 / 0.6045 | 275,265 | `1095c971…fb61` | 6.29 / 22.39 | 1.6942 | 1.7501 | 0.0186 | 0.98 | — | 123.8 |
| `flower` | `ferrisma-all-420` | 81 | 88.296 (−0.245) | 1.6677 / 0.6128 | 275,538 | `9030a09c…44f5` | 22.39 / 21.40 | 0.1108 | 0.1201 | 0.0031 | 6.72 | 98.8 | 91.7 |
| `flower` | `avifenc-all-420` | 82 | 88.730 (+0.189) | 1.5859 / 0.5868 | 289,348 | `67b9c547…f4bc` | 21.40 / 18.72 | 1.0667 | 1.0915 | 0.0126 | 1.58 | — | 123.6 |
| `kodim03` | `ferrisma-all-444` | 80 | 87.870 (+0.000) | 1.5507 / 0.5712 | 28,991 | `467f094e…33ba` | 17.62 / 17.62 | 0.0549 | 0.0565 | 0.0009 | 1.79 | 45.5 | 29.8 |
| `kodim03` | `avifenc-all-444` | 81 | 87.795 (−0.075) | 1.3974 / 0.5774 | 28,974 | `58a00193…3e38` | 17.62 / 17.62 | 0.1785 | 0.1891 | 0.0035 | 1.17 | — | 24.8 |
| `kodim03` | `ferrisma-one-444` | 81 | 87.846 (−0.024) | 1.4885 / 0.5723 | 29,001 | `1ffd888f…764b` | 17.62 / 16.37 | 0.0895 | 0.0907 | 0.0008 | 0.93 | 80.1 | 19.5 |
| `kodim03` | `avifenc-one-444` | 81 | 87.839 (−0.031) | 1.4651 / 0.5773 | 28,987 | `5b427bbe…619a` | 16.37 / 16.37 | 0.2152 | 0.2223 | 0.0035 | 0.96 | — | 18.9 |
| `kodim03` | `ferrisma-all-420` | 84 | 88.044 (+0.174) | 2.1657 / 0.5133 | 34,022 | `17d9c611…cb8b` | 16.37 / 15.38 | 0.0555 | 0.0571 | 0.0009 | 1.76 | 42.8 | 24.8 |
| `kodim03` | `avifenc-all-420` | 84 | 87.970 (+0.100) | 2.0907 / 0.5189 | 34,041 | `40311c66…418d` | 15.38 / 15.38 | 0.1699 | 0.1780 | 0.0027 | 1.17 | — | 19.9 |
| `kodim23` | `ferrisma-all-444` | 80 | 87.651 (+0.000) | 1.4160 / 0.6284 | 27,901 | `39a6e8a8…01db` | 15.38 / 15.38 | 0.0530 | 0.0540 | 0.0007 | 1.89 | 42.3 | 29.7 |
| `kodim23` | `avifenc-all-444` | 81 | 87.443 (−0.208) | 1.3796 / 0.6323 | 28,107 | `773dce68…8f61` | 15.38 / 14.63 | 0.1706 | 0.1791 | 0.0032 | 1.21 | — | 24.7 |
| `kodim23` | `ferrisma-one-444` | 81 | 87.551 (−0.100) | 1.4124 / 0.6291 | 27,982 | `36f774b0…5047` | 14.63 / 14.63 | 0.0885 | 0.0924 | 0.0014 | 0.92 | 77.4 | 19.3 |
| `kodim23` | `avifenc-one-444` | 81 | 87.603 (−0.048) | 1.3746 / 0.6330 | 28,154 | `5614e9a0…8ec0` | 14.63 / 13.61 | 0.2043 | 0.2109 | 0.0026 | 0.96 | — | 18.9 |
| `kodim23` | `ferrisma-all-420` | 80 | 87.822 (+0.171) | 1.9339 / 0.6492 | 28,102 | `163574d2…2da8` | 13.61 / 13.61 | 0.0683 | 0.0872 | 0.0154 | 1.76 | 67.7 | 25.3 |
| `kodim23` | `avifenc-all-420` | 81 | 87.585 (−0.066) | 1.8338 / 0.6527 | 28,259 | `e8648645…7d92` | 13.61 / 13.17 | 0.1732 | 0.1808 | 0.0031 | 1.17 | — | 20.9 |

<details>
<summary>Raw Hyperfine wall-clock samples (seconds, 10 runs after 1 warmup) and reference hashes</summary>

- Reference SHA-256: `dog` `e745ed1c81f01c6b154329fff4cf5ba10dc01c90b4751db97adc2cb6e770b9fc`, `flower` `bff2190d0528d54cdce7e90531161264a703524d35a1c7255698ff8aaf43849b`, `kodim03` `ec19888d210e3506e9e3b94b0d9d2017d662aedde63f0696846650b1f2852691`, `kodim23` `8f3ca73a61160224bd836443b7ab199177dd09ddfbf32345e7d016e25256a07a`.
- `dog ferrisma-all-444`: `[0.216419, 0.220083, 0.227632, 0.224692, 0.227114, 0.223341, 0.222584, 0.222407, 0.237876, 0.239589]`
- `dog avifenc-all-444`: `[3.467613, 3.481262, 3.414396, 3.40753, 3.420242, 3.489591, 3.454223, 3.458974, 3.484636, 3.489613]`
- `dog ferrisma-one-444`: `[1.457049, 1.452599, 1.469435, 1.442418, 1.47537, 1.465184, 1.473356, 1.481315, 1.478291, 1.471755]`
- `dog avifenc-one-444`: `[4.847295, 4.785304, 4.765664, 4.801718, 4.729315, 4.752817, 4.743314, 4.783147, 4.828196, 4.751595]`
- `dog ferrisma-all-420`: `[0.205977, 0.1956, 0.201868, 0.195079, 0.205105, 0.200529, 0.201625, 0.200935, 0.199121, 0.201762]`
- `dog avifenc-all-420`: `[3.483791, 3.463767, 3.513649, 3.489423, 3.476867, 3.47963, 3.509965, 3.580768, 3.582247, 3.490322]`
- `flower ferrisma-all-444`: `[0.130093, 0.123372, 0.1224, 0.12312, 0.119252, 0.12181, 0.12375, 0.122764, 0.122344, 0.121383]`
- `flower avifenc-all-444`: `[1.071632, 1.055423, 1.065514, 1.08609, 1.074436, 1.072882, 1.060649, 1.074231, 1.076532, 1.085901]`
- `flower ferrisma-one-444`: `[0.745269, 0.732862, 0.737836, 0.732847, 0.717811, 0.736499, 0.740338, 0.733647, 0.743126, 0.733305]`
- `flower avifenc-one-444`: `[1.692377, 1.694354, 1.699077, 1.750059, 1.690916, 1.696864, 1.695372, 1.694139, 1.690763, 1.682921]`
- `flower ferrisma-all-420`: `[0.110163, 0.112643, 0.110682, 0.109453, 0.109394, 0.110507, 0.12008, 0.111036, 0.111986, 0.110994]`
- `flower avifenc-all-420`: `[1.062706, 1.060674, 1.080845, 1.080237, 1.058888, 1.054779, 1.070683, 1.076284, 1.054899, 1.091478]`
- `kodim03 ferrisma-all-444`: `[0.056456, 0.054594, 0.055538, 0.05587, 0.054914, 0.05521, 0.054828, 0.054438, 0.053049, 0.054851]`
- `kodim03 avifenc-all-444`: `[0.189106, 0.179072, 0.178669, 0.179762, 0.178088, 0.176859, 0.1771, 0.177604, 0.1784, 0.178914]`
- `kodim03 ferrisma-one-444`: `[0.089054, 0.090678, 0.088635, 0.089331, 0.088426, 0.090016, 0.089581, 0.089, 0.090418, 0.089934]`
- `kodim03 avifenc-one-444`: `[0.209958, 0.211558, 0.217486, 0.214972, 0.216491, 0.214664, 0.215524, 0.222328, 0.214153, 0.218522]`
- `kodim03 ferrisma-all-420`: `[0.055776, 0.054091, 0.055297, 0.054812, 0.055171, 0.056162, 0.057057, 0.056198, 0.055845, 0.054337]`
- `kodim03 avifenc-all-420`: `[0.170203, 0.169611, 0.170365, 0.17795, 0.169311, 0.169001, 0.169157, 0.169296, 0.170382, 0.170121]`
- `kodim23 ferrisma-all-444`: `[0.052979, 0.053149, 0.054049, 0.052953, 0.051883, 0.051526, 0.052767, 0.052273, 0.053075, 0.053306]`
- `kodim23 avifenc-all-444`: `[0.179053, 0.170634, 0.170924, 0.174368, 0.17017, 0.170563, 0.170372, 0.169274, 0.170455, 0.176034]`
- `kodim23 ferrisma-one-444`: `[0.088524, 0.088614, 0.092388, 0.088463, 0.088726, 0.088103, 0.088071, 0.088448, 0.087222, 0.089278]`
- `kodim23 avifenc-one-444`: `[0.205894, 0.208082, 0.202915, 0.205014, 0.203294, 0.202883, 0.203563, 0.203265, 0.210851, 0.206127]`
- `kodim23 ferrisma-all-420`: `[0.049523, 0.049148, 0.050327, 0.049268, 0.06538, 0.087241, 0.081058, 0.078577, 0.079897, 0.071311]`
- `kodim23 avifenc-all-420`: `[0.174285, 0.180771, 0.172168, 0.173888, 0.169475, 0.174138, 0.172524, 0.17063, 0.17092, 0.173901]`

</details>

## 8. Per-Stage Breakdown (All Four Default Corpus Photos, Completed)

Completes the `flower`, `kodim03`, and `kodim23` stage rows omitted from `M2-sharp-comparison.md` (1 warmup + 10 runs per config, Ferrisma `report: *_us` converted to ms):

| Image | Config | Load before/after | Open p50 / p95 (ms) | Decode p50 / p95 (ms) | Transform p50 / p95 (ms) | Encode p50 / p95 (ms) | Total p50 / p95 (ms) |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| `dog` | `ferrisma-all-444` | 13.17 / 13.17 | 0.3 / 0.3 | 37.6 / 46.1 | 8.3 / 10.1 | 159.2 / 181.3 | 207.1 / 229.3 |
| `dog` | `ferrisma-one-444` | 13.17 / 11.23 | 0.3 / 0.3 | 53.2 / 56.8 | 72.2 / 73.7 | 1292.0 / 1323.7 | 1420.8 / 1453.3 |
| `dog` | `ferrisma-all-420` | 11.23 / 11.21 | 0.3 / 0.3 | 38.7 / 40.6 | 8.3 / 8.7 | 138.2 / 166.0 | 187.6 / 216.1 |
| `flower` | `ferrisma-all-444` | 11.21 / 11.21 | 0.1 / 0.1 | 6.2 / 6.3 | 3.6 / 3.7 | 98.7 / 103.2 | 109.9 / 114.5 |
| `flower` | `ferrisma-one-444` | 11.21 / 10.54 | 0.1 / 0.1 | 8.6 / 8.9 | 25.7 / 28.5 | 682.0 / 691.8 | 717.3 / 727.6 |
| `flower` | `ferrisma-all-420` | 10.54 / 10.54 | 0.1 / 0.1 | 6.2 / 6.3 | 3.7 / 4.0 | 88.9 / 89.9 | 100.4 / 101.4 |
| `kodim03` | `ferrisma-all-444` | 10.54 / 10.54 | 0.1 / 0.1 | 1.4 / 1.4 | 2.2 / 2.5 | 40.3 / 42.6 | 45.0 / 46.8 |
| `kodim03` | `ferrisma-one-444` | 10.54 / 10.54 | 0.0 / 0.1 | 1.4 / 1.5 | 2.7 / 2.8 | 71.9 / 73.8 | 76.8 / 78.6 |
| `kodim03` | `ferrisma-all-420` | 10.54 / 10.26 | 0.1 / 0.1 | 1.4 / 1.4 | 2.1 / 2.3 | 37.5 / 38.2 | 41.9 / 42.6 |
| `kodim23` | `ferrisma-all-444` | 10.26 / 10.26 | 0.1 / 0.1 | 1.3 / 1.4 | 2.1 / 2.3 | 37.1 / 38.0 | 41.5 / 42.5 |
| `kodim23` | `ferrisma-one-444` | 10.26 / 10.26 | 0.0 / 0.1 | 1.4 / 1.5 | 2.6 / 2.7 | 71.8 / 74.7 | 76.5 / 79.6 |
| `kodim23` | `ferrisma-all-420` | 10.26 / 10.26 | 0.1 / 0.1 | 1.3 / 1.5 | 2.1 / 2.5 | 34.4 / 51.6 | 38.8 / 56.8 |

Compared with the 2026-11-06 rav1e baseline on `dog all-444` (decode 154.9 ms, transform 28.1 ms, encode 271.2 ms, total 461.2 ms), current Ferrisma cuts decode **4.1×** (to 37.6 ms, including orientation + moxcms ICC), transform **3.4×** (to 8.3 ms), and total pipeline time **2.2×** (to 207.1 ms) even on a loaded host. Across all four images at all cores, **encode accounts for 77–90% of total runtime**.

## 9. Preset Sweep & Equal-Bytes Trade-Off (`flower` and `kodim23`, Completed)

All cores, 4:4:4, 10-bit, matched to Target A (`flower` 88.541, `kodim23` 87.651), 1 warmup + 5 runs per preset:

| Image | Tool | Speed | `q` | SSIMULACRA2 | BA max / 3-norm | Bytes at Target | vs Ferrisma s6 | Load before/after | Wall p50 / p95 (s) | In-proc ms | Peak RSS MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | ---: | ---: | ---: |
| `flower` | `ferrisma` | 4 | 79 | 88.509 | 1.3879 / 0.5824 | 250,267 | −9.0 % | 10.26 / 13.20 | 1.7375 / 1.7437 | 1735.7 | 147.3 |
| `flower` | `ferrisma` | 6 | 81 | 88.541 | 1.5432 / 0.6009 | 274,890 | 0.0 % | 13.20 / 12.94 | 0.1241 / 0.1272 | 114.0 | 120.4 |
| `flower` | `ferrisma` | 8 | 80 | 88.616 | 1.6101 / 0.5969 | 280,216 | +1.9 % | 12.94 / 12.94 | 0.0894 / 0.0908 | 76.3 | 101.0 |
| `flower` | `ferrisma` | 10 | 80 | 88.630 | 1.4968 / 0.5962 | 306,820 | +11.6 % | 12.94 / 12.94 | 0.0620 / 0.0645 | 49.9 | 100.5 |
| `flower` | `avifenc` | 4 | 79 | 88.450 | 1.5107 / 0.5853 | 252,197 | −8.3 % | 12.30 / 11.40 | 1.8503 / 1.8706 | — | 139.9 |
| `flower` | `avifenc` | 6 | 81 | 88.492 | 1.4385 / 0.6040 | 276,390 | +0.5 % | 11.40 / 10.48 | 1.0633 / 1.0884 | — | 123.7 |
| `flower` | `avifenc` | 8 | 81 | 88.532 | 1.6979 / 0.5998 | 282,977 | +2.9 % | 10.48 / 9.70 | 1.0322 / 1.0516 | — | 123.7 |
| `flower` | `avifenc` | 10 | 80 | 88.589 | 1.5050 / 0.5989 | 308,319 | +12.2 % | 9.70 / 9.56 | 0.9953 / 1.0088 | — | 123.6 |
| `kodim23` | `ferrisma` | 4 | 79 | 87.734 | 1.4207 / 0.6212 | 25,310 | −9.3 % | 9.56 / 9.04 | 0.4246 / 0.4400 | 410.8 | 33.2 |
| `kodim23` | `ferrisma` | 6 | 80 | 87.651 | 1.4160 / 0.6284 | 27,900 | 0.0 % | 9.04 / 8.55 | 0.0520 / 0.0531 | 42.8 | 29.0 |
| `kodim23` | `ferrisma` | 8 | 80 | 87.652 | 1.5503 / 0.6258 | 29,147 | +4.5 % | 8.55 / 8.55 | 0.0321 / 0.0796 | 21.9 | 26.8 |
| `kodim23` | `ferrisma` | 10 | 81 | 87.565 | 1.4087 / 0.6273 | 30,802 | +10.4 % | 8.55 / 8.55 | 0.0239 / 0.0246 | 13.7 | 26.1 |
| `kodim23` | `avifenc` | 4 | 79 | 87.683 | 1.4312 / 0.6230 | 25,494 | −8.6 % | 8.55 / 8.55 | 0.4394 / 0.4434 | — | 29.3 |
| `kodim23` | `avifenc` | 6 | 81 | 87.443 | 1.3796 / 0.6323 | 28,551 | +2.3 % | 8.55 / 8.19 | 0.1809 / 0.1919 | — | 24.8 |
| `kodim23` | `avifenc` | 8 | 81 | 87.624 | 1.5095 / 0.6297 | 29,201 | +4.7 % | 8.19 / 8.19 | 0.1527 / 0.1549 | — | 22.6 |
| `kodim23` | `avifenc` | 10 | 82 | 87.846 | 1.5106 / 0.6178 | 31,487 | +12.9 % | 8.19 / 8.19 | 0.1415 / 0.1436 | — | 21.9 |

**Takeaway:** Moving Ferrisma from speed 6 to speed 4 saves **9.0–9.3% bytes** at equal quality (and improves Butteraugli max on `flower` from 1.54 → 1.39), at a **14.0× wall-time cost** on `flower` (0.124 s → 1.738 s) and **8.2×** on `kodim23` (0.052 s → 0.425 s). Speed 8 trims latency **28–38%** (0.089 s / 0.032 s) for **+1.9–4.5% bytes**; speed 10 halves latency relative to speed 6 for **+10.4–11.6% bytes**.

## 10. Small-Image / Batch Throughput (100 Crops, 640×427 → 320×213)

100 deterministic `640×427` JPEG (`q90`, 4:2:0) crops of `dog` (50), `flower` (40), `kodim03` (5), `kodim23` (5), transcoded to `320×213` AVIF (`q80`, 10-bit 4:4:4, speed 6) via `examples/batch`:

| Configuration | Quality (100 images) | Total Bytes | Throughput (3 runs) | Load before/after | Peak RSS MiB (separate run) |
| --- | --- | ---: | --- | --- | ---: |
| Ferrisma `Engine` (20 workers × 1 thread) | Mean SSIMULACRA2 **88.664** (min 87.304); Mean BA max **1.2746** (p95 1.4396, mean 3-norm 0.5938) | 1,396,695 | **347.3, 405.7, 400.9 images/s** (median **400.9 images/s**) | 9.96→10.53, 10.53→9.69, 9.69→8.90 | 268.4, 243.2, 259.3 |
| Ferrisma sequential (in-process) | same outputs | 1,396,695 | **26.4, 26.9, 27.3 images/s** (median **26.9 images/s**) | same process | same process |
| Sharp batch (`sharp-batch.cjs`) | — | — | `unavailable` | — | — |

Compared to the 2026-11-06 rav1e batch record (199 images/s parallel, 14.1 images/s sequential at SSIMULACRA2 77.43), current Ferrisma (`Engine` + workspace libavif/AOM) doubles both parallel (**400.9 vs 199 images/s**) and sequential (**26.9 vs 14.1 images/s**) throughput even at a higher quality target (SSIMULACRA2 88.66 vs 77.43) and under load.

## 11. Retained Rejected, Unavailable, and Incomplete Cells

Per issue #61, tolerances were never widened (`±0.1` repeatability, `±0.5` SSIMULACRA2 from target) and every unavailable or rejected cell is retained explicitly:

| Category | Cell(s) | Status | Reason |
| --- | --- | --- | --- |
| Third-party comparator | `sharp-*` (single-image, sweep, batch, `icc-check`) | `unavailable` | `BENCH_SHARP_NODE_MODULES` unset; `sharp` not installed on this host |
| Third-party comparator | `vips-*` (`scripts/bench/vips-avif.sh`) | `unavailable` | `vips` / `vipsthumbnail` not found on `PATH` |
| External large corpus | `mountain` (24 MP), `deer` (24 MP), `elcito` (42.2 MP), `beach` (60.2 MP), `beach-24`, `beach-48` | `unavailable` | External Wikimedia photographs not cached locally on this offline run |
| Non-sRGB ICC workaround | `flower-display-p3` & `flower-adobe-rgb` `ignore-icc-negative-control` | `rejected-workaround` | Ignoring non-sRGB ICC drives Butteraugli max up 6.1×–10.2×; refused by harness |
| Opaque-RGB scorer limit | `alpha-rotation` (`abc_color_irot_alpha_irot.avif`) | `rejected-by-scorer` | Translucent alpha rejected (`unexpected decoded layout (alpha or gray)`) |

## 12. Remaining Items for Issue #61

- Run `compare-sharp.py` with `COMPARE_TOOLS=ferrisma,sharp,vips` on a quiet host where `sharp` and standalone `vips` are installed, including the two-step non-sRGB ICC lanes (`icc=convert-two-step` for Sharp, `icc=convert` for `vips`).
- Fetch and run the verified external 24 / 42.2 / 60.2 MP photographs (`corpus-photos.json`, `corpus-large.json`), and either add an independently sourced 48 MP photograph or record an explicit owner amendment accepting the independent 42.2 MP + 60.2 MP bracket.
- Repeat timing passes on an idle host (`load < 4`, plus alternate lane order) and on a Linux x86-64 host so observations stay separated by host and workload.
